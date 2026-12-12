use std::{
    cell::RefCell,
    io,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Sender},
    },
    thread::{self, JoinHandle},
};

use agentic_graph_rag_core::search::{
    MediaId, PhotoQuery, SearchCursor, SearchError, SearchPage, SearchRow, search_photos,
};
use cxx_qt::{CxxQtThread, CxxQtType, Threading, ThreadingQueueError};
use cxx_qt_lib::{QString, QStringList};

const PAGE_SIZE: usize = 3;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QStringList, labels, READ, NOTIFY)]
        #[qproperty(i32, selected_index, cxx_name = "selectedIndex", READ = selected_index, NOTIFY = view_changed)]
        #[qproperty(bool, has_next, cxx_name = "hasNext", READ = has_next, NOTIFY = view_changed)]
        #[qproperty(QString, status, READ = status, NOTIFY = view_changed)]
        type SearchController = super::SearchControllerRust;

        #[cxx_name = "selectedIndex"]
        fn selected_index(self: &SearchController) -> i32;

        #[cxx_name = "hasNext"]
        fn has_next(self: &SearchController) -> bool;

        fn status(self: &SearchController) -> QString;

        #[qinvokable]
        fn submit(self: Pin<&mut SearchController>, query: &QString);

        #[qinvokable]
        #[cxx_name = "loadNext"]
        fn load_next(self: Pin<&mut SearchController>);

        #[qinvokable]
        #[cxx_name = "selectRow"]
        fn select_row(self: Pin<&mut SearchController>, index: i32);

        #[qinvokable]
        fn close(self: Pin<&mut SearchController>);

        #[qsignal]
        #[cxx_name = "viewChanged"]
        fn view_changed(self: Pin<&mut SearchController>);
    }

    impl cxx_qt::Threading for SearchController {}
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Status {
    #[default]
    Idle,
    Loading,
    Ready,
    Empty,
    Failed,
}

#[derive(Default)]
pub struct SearchControllerRust {
    sender: Option<Sender<Request>>,
    labels: QStringList,
    rows: Vec<SearchRow>,
    selection: Option<MediaId>,
    query: String,
    cursor: Option<SearchCursor>,
    request_id: Arc<AtomicU64>,
    status: Status,
    closed: bool,
}

impl ffi::SearchController {
    fn selected_index(&self) -> i32 {
        self.rows
            .iter()
            .position(|row| Some(row.id) == self.selection)
            .and_then(|index| i32::try_from(index).ok())
            .unwrap_or(-1)
    }

    fn has_next(&self) -> bool {
        self.cursor.is_some()
    }

    fn status(&self) -> QString {
        QString::from(match self.rust().status {
            Status::Idle => "idle",
            Status::Loading => "loading",
            Status::Ready => "ready",
            Status::Empty => "empty",
            Status::Failed => "failed",
        })
    }

    fn submit(mut self: Pin<&mut Self>, query: &QString) {
        if self.closed {
            return;
        }
        {
            let mut state = self.as_mut().rust_mut();
            state.query = query.to_string();
            state.cursor = None;
            state.selection = None;
            state.rows.clear();
        }
        self.as_mut().publish_labels(QStringList::default());
        self.request_page(None);
    }

    fn load_next(self: Pin<&mut Self>) {
        if self.closed || self.rust().status == Status::Loading {
            return;
        }
        if let Some(cursor) = self.cursor.clone() {
            self.request_page(Some(cursor));
        }
    }

    fn select_row(mut self: Pin<&mut Self>, index: i32) {
        let Some(row) = usize::try_from(index)
            .ok()
            .and_then(|index| self.rows.get(index))
        else {
            return;
        };
        let id = row.id;
        if self.closed || self.selection == Some(id) {
            return;
        }

        let mut state = self.as_mut().rust_mut();
        state.selection = Some(id);
        if state.status == Status::Loading {
            state.request_id.fetch_add(1, Ordering::Relaxed);
            state.status = Status::Ready;
        }
        self.view_changed();
    }

    fn close(mut self: Pin<&mut Self>) {
        let mut state = self.as_mut().rust_mut();
        state.closed = true;
        state.request_id.fetch_add(1, Ordering::Relaxed);
        state.sender = None;
    }

    fn request_page(mut self: Pin<&mut Self>, cursor: Option<SearchCursor>) {
        let receiver = self.qt_thread();
        let mut state = self.as_mut().rust_mut();
        let id = state.request_id.fetch_add(1, Ordering::Relaxed) + 1;
        state.status = Status::Loading;
        if state.sender.is_none() {
            state.sender = WORKER.with(|worker| worker.borrow().clone());
        }
        let request = Request {
            id,
            current_id: Arc::clone(&state.request_id),
            receiver,
            query: state.query.clone(),
            cursor,
        };
        if !state
            .sender
            .as_ref()
            .is_some_and(|sender| sender.send(request).is_ok())
        {
            state.status = Status::Failed;
        }
        self.view_changed();
    }

    fn publish_labels(mut self: Pin<&mut Self>, labels: QStringList) {
        if self.labels != labels {
            self.as_mut().rust_mut().labels = labels;
            self.labels_changed();
        }
    }

    fn complete(mut self: Pin<&mut Self>, id: u64, result: Result<SearchPage, SearchError>) {
        if self.closed || self.request_id.load(Ordering::Relaxed) != id {
            return;
        }
        match result {
            Ok(page) => {
                let mut state = self.as_mut().rust_mut();
                state.rows.extend(page.rows);
                state.cursor = page.next;
                state.status = if state.rows.is_empty() {
                    Status::Empty
                } else {
                    Status::Ready
                };
                let labels = state
                    .rows
                    .iter()
                    .map(|row| QString::from(row.label.as_str()))
                    .collect();
                self.as_mut().publish_labels(labels);
            }
            Err(_) => self.as_mut().rust_mut().status = Status::Failed,
        }
        self.view_changed();
    }
}

struct Request {
    id: u64,
    current_id: Arc<AtomicU64>,
    receiver: CxxQtThread<ffi::SearchController>,
    query: String,
    cursor: Option<SearchCursor>,
}

impl Request {
    fn is_current(&self) -> bool {
        self.current_id.load(Ordering::Relaxed) == self.id && !self.receiver.is_destroyed()
    }

    fn deliver(self, result: Result<SearchPage, SearchError>) -> Result<(), ThreadingQueueError> {
        let id = self.id;
        self.receiver
            .queue(move |controller| controller.complete(id, result))
    }
}

thread_local! {
    // QML creates the controller on the same thread that starts the app worker.
    static WORKER: RefCell<Option<Sender<Request>>> = const { RefCell::new(None) };
}

pub struct SearchWorker(Option<JoinHandle<()>>);

impl SearchWorker {
    pub fn start(source: impl PhotoQuery + Send + 'static) -> io::Result<Self> {
        let (sender, receiver) = mpsc::channel::<Request>();
        let worker = thread::Builder::new()
            .name("photo-search".into())
            .spawn(move || {
                while let Ok(request) = receiver.recv() {
                    // Requests supersede only work from the same controller.
                    if !request.is_current() {
                        continue;
                    }
                    let result =
                        search_photos(&source, &request.query, PAGE_SIZE, request.cursor.as_ref());
                    // The receiver can be destroyed between the check and delivery.
                    let _ = request.deliver(result);
                }
            })?;
        WORKER.with(|worker| worker.replace(Some(sender)));
        Ok(Self(Some(worker)))
    }
}

impl Drop for SearchWorker {
    fn drop(&mut self) {
        // The engine must already be gone, so its controllers hold no senders.
        WORKER.with(|worker| worker.replace(None));
        if let Some(worker) = self.0.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
#[path = "search_controller_tests.rs"]
mod tests;
