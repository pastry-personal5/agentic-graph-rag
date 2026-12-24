//! Loads the photo shown in Activity Details from its export. One worker keeps
//! one verified file at a time.

use agr_domain::{import::Original, jobs::Cancel};
use agr_library::Staged;
use agr_takeout::source::{Limits, Selection, read_original};
use std::{
    collections::{BTreeMap, HashMap},
    io::Write,
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};

/// The JPEG files that the image provider may read.
static IMAGES: Mutex<BTreeMap<u64, Arc<[u8]>>> = Mutex::new(BTreeMap::new());
static NEXT: AtomicU64 = AtomicU64::new(1);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn image_bytes(id: u64) -> Vec<u8> {
    let image = lock(&IMAGES).get(&id).cloned();
    image.map_or_else(Vec::new, |image| image.to_vec())
}

/// A rendered photo that the image provider can read until this is dropped.
pub struct Image {
    id: u64,
    pub dimensions: [usize; 2],
}

impl Image {
    pub fn new(jpeg: Vec<u8>, dimensions: [usize; 2]) -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        lock(&IMAGES).insert(id, jpeg.into());
        Self { id, dimensions }
    }

    pub fn source(&self) -> String {
        format!("image://import/{}", self.id)
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        lock(&IMAGES).remove(&self.id);
    }
}

pub struct Load {
    /// The open library's private folder.
    pub root: PathBuf,
    pub selection: Selection,
    pub original: Original,
    /// The longest side to render, in pixels.
    pub side: usize,
    /// Called unless another photo is wanted first. `None` means unavailable.
    pub done: Box<dyn FnOnce(Option<Image>) + Send>,
}

#[derive(Default)]
struct State {
    next: Option<Load>,
    /// The photo being loaded, and what ends its read.
    running: Option<(Original, Cancel)>,
    clear: bool,
    closed: bool,
}

pub struct Loader(Arc<(Mutex<State>, Condvar)>);

impl Loader {
    pub fn start() -> Self {
        let shared = Arc::new((Mutex::new(State::default()), Condvar::new()));
        let worker = shared.clone();
        thread::spawn(move || run(&worker));
        Self(shared)
    }

    /// Load this photo next, in place of any other.
    pub fn load(&self, load: Load) {
        self.change(|state| {
            if let Some((original, cancel)) = &state.running
                && *original != load.original
            {
                cancel.set();
            }
            state.next = Some(load);
        });
    }

    /// Stop loading and delete the private copy.
    pub fn clear(&self) {
        self.change(|state| {
            state.next = None;
            state.clear = true;
            if let Some((_, cancel)) = &state.running {
                cancel.set();
            }
        });
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut lock(&self.0.0));
        self.0.1.notify_one();
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.clear();
        self.change(|state| state.closed = true);
    }
}

fn run((state, changed): &(Mutex<State>, Condvar)) {
    let mut held: Option<(Original, Staged)> = None;
    // Which file holds which part, so later photos open the right one first.
    let mut parts = HashMap::new();
    loop {
        let (load, cancel) = {
            let mut state = changed
                .wait_while(lock(state), |state| {
                    state.next.is_none() && !state.clear && !state.closed
                })
                .unwrap_or_else(PoisonError::into_inner);
            if std::mem::take(&mut state.clear) {
                held = None;
            }
            if state.closed {
                return;
            }
            let Some(load) = state.next.take() else {
                continue;
            };
            let cancel = Cancel::default();
            state.running = Some((load.original.clone(), cancel.clone()));
            (load, cancel)
        };
        if held.as_ref().is_none_or(|(held, _)| *held != load.original) {
            // Delete the earlier copy before another one is read.
            drop(held.take());
            let limits = Limits {
                cancel: cancel.clone(),
                ..Limits::default()
            };
            held = read_original(&load.selection, &load.original, &mut parts, &limits)
                .ok()
                .and_then(|bytes| {
                    let mut file = agr_library::stage(&load.root, "image").ok()?;
                    file.write_all(&bytes).ok()?;
                    Some((load.original.clone(), file))
                });
        }
        let image = held
            .as_ref()
            .filter(|_| !cancel.is_set())
            .and_then(|(_, file)| agr_media::render_display(file.path(), load.side))
            .map(|photo| Image::new(photo.bytes, photo.dimensions));
        lock(state).running = None;
        if !cancel.is_set() {
            (load.done)(image);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agr_domain::import::Digest;
    use agr_takeout::testing::{ENGLISH, Files, OFFSET_JPEG, TempDirectory, jpeg, write_folder};
    use std::{fs, sync::mpsc, time::Duration};

    #[test]
    fn one_photo_is_held_until_another_is_wanted() {
        let root = TempDirectory::new();
        let staging = root.0.join("staging");
        fs::create_dir(&staging).unwrap();
        let files: Files = (0..2)
            .map(|i| (format!("{ENGLISH}/{i}.jpg"), jpeg(i)))
            .collect();
        write_folder(&root.0.join("export"), &files);
        let loader = Loader::start();
        let load = |index: usize, side: usize| {
            let (path, bytes) = &files[index];
            let (sender, receiver) = mpsc::channel();
            loader.load(Load {
                root: root.0.clone(),
                selection: Selection::Folder(root.0.join("export")),
                original: Original {
                    path: path.clone(),
                    locator: path.clone(),
                    bytes: bytes.len() as u64,
                    digest: Digest::of(bytes),
                },
                side,
                done: Box::new(move |image| sender.send(image).unwrap()),
            });
            receiver.recv_timeout(Duration::from_secs(20)).unwrap()
        };
        let staged = || fs::read_dir(&staging).unwrap().count();

        let small = load(0, 1).unwrap();
        assert_eq!(small.dimensions.into_iter().max(), Some(1));
        let full = load(0, usize::MAX >> 1).unwrap();
        assert!(full.dimensions[0] > 1);
        assert_eq!(staged(), 1);
        assert!(!image_bytes(full.id).is_empty());
        let id = small.id;
        drop(small);
        assert!(image_bytes(id).is_empty(), "a dropped image cannot be read");

        assert!(load(1, 100).is_some());
        assert_eq!(staged(), 1, "the earlier photo's copy is deleted");
        fs::write(root.0.join("export").join(&files[0].0), OFFSET_JPEG).unwrap();
        assert!(load(0, 100).is_none(), "a changed photo is not shown");
        assert_eq!(staged(), 0);
        assert!(load(1, 100).is_some());
        loader.clear();
        for _ in 0..200 {
            if staged() == 0 {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("the private copy was not deleted");
    }
}
