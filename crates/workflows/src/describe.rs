//! Runs photo and video Describe through the shared task dispatcher.
//! Photos return a text pair in one request; videos assemble frame observations.

use crate::services::Services;
use agr_ai::{Service, accept_photo, decode, encode};
use agr_domain::media::{Frame, Sampled};
use agr_domain::{
    ai::{self, Profile, Unknown, WaitReason},
    import::{Digest, Interruption},
    jobs::{
        Cancel, Claim, Outcome, StoreError,
        tasks::{Call, Dispatcher, Lease, Preparation, SystemClock},
    },
    media::{MediaDecoder, PhotoFormat},
};
use agr_library::{Failure, FramePreview, Jobs, PlannedFrame, Staged, VideoWork, Writable};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

pub fn run(
    service: &Service,
    library: &Arc<Writable>,
    claim: &Claim,
    cancel: &Cancel,
    original: impl Fn(&Lease, &Profile, &[PhotoFormat]) -> Result<Preparation, StoreError> + Sync,
    settled: impl Fn(),
) -> Option<Outcome> {
    let store = Jobs(library.clone());
    match store.pending_photos(claim) {
        Ok(false) => return None,
        Ok(true) => {}
        Err(StoreError::Rejected) => {
            return Some(Outcome::Interrupted(Interruption::NotRunning));
        }
        Err(StoreError::Unavailable) => return Some(Outcome::LibraryLost),
    }
    let preferences = service.preferences();
    let unavailable = WaitReason::Unknown(Unknown::ObservationFailed);
    let evidence = std::sync::Mutex::new(std::collections::BTreeMap::new());
    let support = |profile: &Profile| {
        let observed = service.support(profile);
        let result = observed.support;
        evidence.lock().unwrap().insert(profile.task, observed);
        result
    };
    let resolver = |task| {
        let frozen = store
            .task_profile(claim, task, None)
            .map_err(|_| unavailable)?;
        if let Some(frozen) = frozen {
            let profile = decode(&frozen).ok_or(unavailable)?;
            return ai::dispatch_profile(
                Some(&profile),
                &preferences,
                task,
                support,
                ai::ENABLED_TASKS,
            );
        }
        let profile = ai::dispatch_profile(None, &preferences, task, support, ai::ENABLED_TASKS)?;
        let saved = store
            .task_profile(claim, task, Some(&encode(&profile)))
            .map_err(|_| unavailable)?;
        let saved = saved.as_deref().and_then(decode).ok_or(unavailable)?;
        if saved == profile {
            Ok(saved)
        } else {
            ai::dispatch_profile(Some(&saved), &preferences, task, support, ai::ENABLED_TASKS)
        }
    };
    Dispatcher {
        store: &store,
        provider: &service.provider(&library.library_id, cancel),
        clock: &SystemClock,
        profile: &resolver,
        default_limit: preferences.call_limit,
        throttle: preferences.throttle,
        workers: preferences.parallel_requests as usize,
        cancel,
    }
    .run_reporting_each(
        claim,
        |lease, profile| {
            let (formats, version) = evidence
                .lock()
                .unwrap()
                .get(&profile.task)
                .map(|entry| (entry.formats.clone(), entry.version.clone()))
                .ok_or(StoreError::Unavailable)?;
            let mut prepared = original(lease, &profile, &formats)?;
            if let Preparation::Send(call) = &mut prepared
                && let Call::Photo {
                    provider_version, ..
                }
                | Call::Frame {
                    provider_version, ..
                } = &mut **call
            {
                *provider_version = version;
            }
            Ok(prepared)
        },
        settled,
    )
}

/// Sampled frames kept for the current run, by item and window.
type FrameKey = (String, String, u64, u32, u32);
pub type FrameCache = Mutex<HashMap<FrameKey, Frame>>;

/// Sample each pending video's opening before any profile is resolved, so an
/// unusable opening settles locally with no provider attempt. Writes the frame
/// manifest of a new video, and samples a resumed one again when a frame
/// still needs input. `original` stages the verified rendition.
pub fn sample_videos(
    library: &Arc<Writable>,
    media: &dyn MediaDecoder,
    claim: &Claim,
    cancel: &Cancel,
    cache: &FrameCache,
    mut original: impl FnMut(&VideoWork) -> Result<Arc<Staged>, Outcome>,
) -> Option<Outcome> {
    let store = Jobs(library.clone());
    let ended = |error| match error {
        StoreError::Unavailable => Some(Outcome::LibraryLost),
        StoreError::Rejected => Some(Outcome::Interrupted(Interruption::NotRunning)),
    };
    let work = match store.video_work(claim) {
        Ok(work) => work,
        Err(error) => return ended(error),
    };
    for video in work {
        let recipe = if video.frames.is_empty() {
            Some(agr_domain::video_text::PREPARATION_VERSION)
        } else if video.sampling_version == Some(agr_domain::media::SAMPLING_VERSION) {
            video.preparation_version
        } else {
            None
        };
        let key = |ordinal| {
            (
                video.item.clone(),
                video.revision.clone(),
                recipe.unwrap_or(0),
                agr_domain::media::SAMPLING_VERSION,
                ordinal,
            )
        };
        let cached = {
            let cache = cache.lock().unwrap();
            !video.frames.is_empty()
                && video.frames.iter().all(|frame| {
                    cache
                        .get(&key(frame.ordinal))
                        .is_some_and(|cached| planned(cached) == *frame)
                })
        };
        if cached {
            continue;
        }
        if cancel.is_set() {
            return Some(Outcome::Interrupted(Interruption::NotRunning));
        }
        let staged = match original(&video) {
            Ok(staged) => staged,
            Err(outcome) => return Some(outcome),
        };
        let accept = |png: &[u8]| accept_photo(PhotoFormat::Png, png.to_vec()).is_some();
        let frames = match recipe
            .map(|recipe| media.sample_frames(staged.path(), recipe, &|| cancel.is_set(), &accept))
            .unwrap_or(Sampled::Unusable)
        {
            Sampled::Stopped => return Some(Outcome::Interrupted(Interruption::NotRunning)),
            Sampled::Unusable => None,
            Sampled::Frames(frames) => Some(frames),
        };
        let manifest: Option<Vec<_>> = frames
            .as_ref()
            .map(|frames| frames.iter().map(planned).collect());
        let result = match &manifest {
            Some(manifest) if video.frames.is_empty() => store.plan_frames(claim, &video, manifest),
            // A resumed manifest must match its frames exactly.
            Some(manifest) if *manifest == video.frames => Ok(()),
            _ => store.video_unusable(claim, &video),
        };
        if let Err(error) = result {
            return ended(error);
        }
        if let Some(frames) = frames {
            let previews = match frame_previews(library, media, &frames) {
                Ok(previews) => previews,
                Err(_) => return Some(Outcome::Storage),
            };
            if let Err(error) = store.save_frame_previews(claim, &video.item, &previews) {
                return ended(error);
            }
            let mut cache = cache.lock().unwrap();
            for frame in frames {
                cache.insert(key(frame.ordinal), frame);
            }
        }
    }
    None
}

/// The library thumbnail of each frame. A frame that cannot be read back has
/// no preview: the video keeps its description, and Review reports it.
pub(crate) fn frame_previews(
    library: &Writable,
    media: &dyn MediaDecoder,
    frames: &[Frame],
) -> Result<Vec<FramePreview>, Failure> {
    let mut previews = Vec::with_capacity(frames.len());
    for frame in frames {
        let file = write_original(library, &frame.png)?;
        if let Ok(read) = media.read(file.path())
            && let Some(thumbnail) = read.thumbnail
        {
            previews.push(FramePreview {
                ordinal: frame.ordinal,
                jpeg: thumbnail.jpeg,
            });
        }
    }
    Ok(previews)
}

pub(crate) fn planned(frame: &Frame) -> PlannedFrame {
    PlannedFrame {
        ordinal: frame.ordinal,
        offset: frame.offset,
        digest: Digest::of(&frame.png).to_string(),
        dimensions: frame.dimensions,
    }
}

/// The request for a leased frame from the run's sampled set. A frame that
/// is no longer the one in the manifest fails its video.
pub fn prepare_frame(
    jobs: &Jobs,
    cache: &FrameCache,
    lease: &Lease,
    profile: &Profile,
) -> Result<Preparation, StoreError> {
    let Some((_, manifest, preparation_version, sampling_version)) = jobs.leased_frame(lease)?
    else {
        return Ok(Preparation::Fail);
    };
    let cache = cache.lock().unwrap();
    let Some(frame) = cache
        .get(&(
            lease.task.item.clone(),
            lease.revision.clone(),
            preparation_version,
            sampling_version,
            manifest.ordinal,
        ))
        .filter(|frame| planned(frame) == manifest)
    else {
        return Ok(Preparation::Fail);
    };
    let schema = (profile.kind == ai::Kind::Codex).then(agr_domain::video_text::schema);
    if !agr_domain::media::describe_request_fits(
        profile.kind,
        profile.task,
        frame.png.len(),
        &agr_domain::video_text::prompt(frame.offset),
        schema.as_ref(),
    ) {
        return Ok(Preparation::Stop(Outcome::Waiting(
            WaitReason::Unsupported(ai::Unsupported::Incompatible),
        )));
    }
    Ok(Preparation::Send(Box::new(Call::Frame {
        profile: profile.clone(),
        png: frame.png.clone(),
        dimensions: frame.dimensions,
        ordinal: frame.ordinal,
        offset: frame.offset,
        preparation_version,
        sampling_version,
        provider_version: None,
    })))
}

pub fn prepare(
    media: &dyn MediaDecoder,
    path: &std::path::Path,
    profile: &Profile,
    formats: &[PhotoFormat],
) -> Preparation {
    let schema = matches!(
        profile.task.shape(profile.kind),
        Some(ai::Shape::Image { schema: true, .. })
    )
    .then(agr_domain::photo_text::schema);
    let accept = |format, bytes| {
        let bytes = accept_photo(format, bytes)?;
        // Reserve space for the optional capture-date clause before metadata
        // is returned by the native decoder.
        let prompt =
            agr_domain::photo_text::prompt(&agr_domain::jobs::tasks::OriginalPhotoMetadata {
                capture_date: Some("2000-01-01".into()),
                ..Default::default()
            });
        agr_domain::media::describe_request_fits(
            profile.kind,
            profile.task,
            bytes.len(),
            &prompt,
            schema.as_ref(),
        )
        .then_some(bytes)
    };
    let started = std::time::Instant::now();
    let photo = media.render_original(path, formats, profile.kind, &accept);
    let elapsed = started.elapsed();
    photo.map_or(Preparation::Fail, |photo| {
        if !agr_domain::media::describe_request_fits(
            profile.kind,
            profile.task,
            photo.bytes.len(),
            &agr_domain::photo_text::prompt(&photo.metadata),
            schema.as_ref(),
        ) {
            return Preparation::Fail;
        }
        Preparation::Send(Box::new(Call::Photo {
            profile: profile.clone(),
            bytes: photo.bytes,
            media_type: photo.format.mime(),
            dimensions: photo.dimensions,
            metadata: Box::new(photo.metadata),
            conversion: (!photo.reused_original).then_some(elapsed),
            preparation_version: agr_domain::photo_text::PREPARATION_VERSION,
            provider_version: None,
        }))
    })
}

pub fn write_original(library: &Writable, bytes: &[u8]) -> Result<agr_library::Staged, Failure> {
    use std::io::Write;
    let mut staged = library.stage("image")?;
    staged.write_all(bytes).map_err(|_| Failure::Storage)?;
    Ok(staged)
}

pub fn describe_slide(
    services: &Services,
    viewer: &(impl agr_domain::update::ViewerSource + Sync + ?Sized),
    request: &agr_domain::update::Request<'_>,
    item: &agr_domain::update::VerifiedItem,
    original: Option<&[u8]>,
) -> Result<(), agr_domain::update::Stop> {
    use agr_domain::update::{STORED_PHOTO_LIMIT, Stop};

    let Some(service) = &services.ai else {
        return Ok(());
    };
    let library = &services.library;
    let reacquired = std::sync::OnceLock::new();
    let jobs = Jobs(library.clone());
    let outcome = library
        .retry_blocked_place(request.claim, request.cancel)
        .or_else(|| {
            run(
                service,
                library,
                request.claim,
                request.cancel,
                |lease, profile, formats| {
                    if jobs.photo_position(lease)? != Some(request.step) {
                        return Ok(Preparation::Fail);
                    }
                    let bytes = original.map_or_else(
                        || {
                            reacquired
                                .get_or_init(|| {
                                    viewer.verify(request, item)?.require_page(item)?;
                                    let bytes = viewer.download(request, item)?;
                                    viewer.verify(request, item)?.require_page(item)?;
                                    Ok(bytes)
                                })
                                .as_ref()
                                .map(Vec::as_slice)
                                .map_err(|reason: &Stop| *reason)
                        },
                        Ok,
                    );
                    let bytes = match bytes {
                        Ok(bytes) => bytes,
                        Err(Stop::Viewer(reason)) => {
                            return Ok(Preparation::Stop(Outcome::UpdateInterrupted(reason)));
                        }
                        Err(Stop::NotRunning) => {
                            return Ok(Preparation::Stop(Outcome::Interrupted(
                                Interruption::NotRunning,
                            )));
                        }
                        Err(Stop::Storage) => return Ok(Preparation::Stop(Outcome::Storage)),
                        Err(_) => return Ok(Preparation::Stop(Outcome::LibraryLost)),
                    };
                    if bytes.is_empty()
                        || bytes.len() > STORED_PHOTO_LIMIT
                        || Digest::of(bytes).to_string() != lease.revision
                    {
                        return Ok(Preparation::Fail);
                    }
                    let file = match write_original(library, bytes) {
                        Ok(file) => file,
                        Err(_) => return Ok(Preparation::Stop(Outcome::Storage)),
                    };
                    Ok(prepare(&*services.media, file.path(), profile, formats))
                },
                || {},
            )
        });
    let outcome = match outcome {
        None | Some(Outcome::Finished) | Some(Outcome::Waiting(_) | Outcome::CallLimit) => library
            .settle_places(request.claim, request.cancel)
            .or(outcome),
        _ => outcome,
    };
    match outcome {
        None | Some(Outcome::Finished) => Ok(()),
        Some(Outcome::Interrupted(_) | Outcome::AccountConflict(_)) => Err(Stop::NotRunning),
        Some(Outcome::UpdateInterrupted(reason)) => Err(Stop::Viewer(reason)),
        // Only a removal job reports a changing library.
        Some(Outcome::Storage | Outcome::LibraryChanged | Outcome::IndexModelUnavailable) => {
            Err(Stop::Storage)
        }
        Some(Outcome::LibraryLost | Outcome::CorrectionConflict) => Err(Stop::LibraryLost),
        Some(Outcome::CallLimit) => Err(Stop::CallLimit),
        Some(Outcome::Waiting(reason)) => Err(Stop::Waiting(reason)),
        Some(Outcome::Place(reason)) => Err(Stop::Place(reason)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agr_domain::{
        ai::{Grants, Kind, Task},
        import::Issue,
        jobs::tasks::OriginalPhotoMetadata,
        media::{AcceptPhoto, Media, PreparedPhoto},
    };
    use std::{path::Path, sync::Mutex};

    /// Returns a fixed photo, or none, and records the formats it was offered.
    struct Stub {
        photo: Option<(PhotoFormat, Vec<u8>)>,
        offered: Mutex<Vec<PhotoFormat>>,
    }

    impl MediaDecoder for Stub {
        fn read(&self, _: &Path) -> Result<Media, Issue> {
            unreachable!("Describe only renders originals")
        }

        fn sample_frames(
            &self,
            _: &Path,
            _: u64,
            _: &(dyn Fn() -> bool + Sync),
            _: &dyn Fn(&[u8]) -> bool,
        ) -> agr_domain::media::Sampled {
            unreachable!("photo Describe samples no frames")
        }

        fn render_original(
            &self,
            _: &Path,
            formats: &[PhotoFormat],
            _: Kind,
            accept: AcceptPhoto<'_>,
        ) -> Option<PreparedPhoto> {
            *self.offered.lock().unwrap() = formats.to_vec();
            let (format, bytes) = self.photo.clone()?;
            Some(PreparedPhoto {
                bytes: accept(format, bytes)?,
                dimensions: [2, 1],
                metadata: OriginalPhotoMetadata::default(),
                format,
                reused_original: true,
            })
        }
    }

    fn profile() -> Profile {
        Profile {
            task: Task::PhotoDescription,
            backend: "fixture".into(),
            revision: 1,
            kind: Kind::Ollama,
            profile_home: String::new(),
            endpoint: String::new(),
            think: false,
            model: "fixture-model".into(),
            effort: None,
            effort_explicit: None,
            grants: Grants::default(),
        }
    }

    #[test]
    fn prepares_a_photo_call_from_the_decoder() {
        let jpeg = include_bytes!("../../../tests/fixtures/offset.jpg").to_vec();
        let stub = Stub {
            photo: Some((PhotoFormat::Jpeg, jpeg.clone())),
            offered: Mutex::default(),
        };
        let prepared = prepare(
            &stub,
            Path::new("original"),
            &profile(),
            &[PhotoFormat::Jpeg],
        );
        let Preparation::Send(call) = prepared else {
            panic!("expected a photo call");
        };
        let Call::Photo {
            bytes,
            media_type,
            dimensions,
            ..
        } = *call
        else {
            panic!("expected a photo call");
        };
        assert_eq!(
            (bytes, media_type, dimensions),
            (jpeg, "image/jpeg", [2, 1])
        );
        assert_eq!(*stub.offered.lock().unwrap(), [PhotoFormat::Jpeg]);
    }

    #[test]
    fn fails_the_attempt_when_no_photo_renders() {
        let stub = Stub {
            photo: None,
            offered: Mutex::default(),
        };
        let prepared = prepare(&stub, Path::new("original"), &profile(), &PhotoFormat::ALL);
        assert!(matches!(prepared, Preparation::Fail));
    }
}
