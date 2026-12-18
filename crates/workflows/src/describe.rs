//! Runs the original-photo title and description task through the shared dispatcher.
//! One request returns both texts; `agr_domain::photo_text` holds the contract.

use crate::services::Services;
use agr_ai::{Service, accept_photo, decode, encode};
use agr_domain::{
    ai::{self, Profile, Unknown, WaitReason},
    import::{Digest, Interruption},
    jobs::{
        Cancel, Claim, Outcome, StoreError,
        tasks::{Call, Dispatcher, Lease, Preparation, SystemClock},
    },
    media::{MediaDecoder, PhotoFormat},
};
use agr_library::{Failure, Jobs, Writable};
use std::sync::Arc;

pub fn run(
    service: &Service,
    library: &Arc<Writable>,
    claim: &Claim,
    cancel: &Cancel,
    original: impl Fn(&Lease, &Profile, &[PhotoFormat]) -> Result<Preparation, StoreError> + Sync,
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
        provider: &service.provider(cancel),
        clock: &SystemClock,
        profile: &resolver,
        default_limit: preferences.call_limit,
        throttle: preferences.throttle,
        cancel,
    }
    .run_prepared(claim, |lease, profile| {
        let (formats, version) = evidence
            .lock()
            .unwrap()
            .get(&profile.task)
            .map(|entry| (entry.formats.clone(), entry.version.clone()))
            .ok_or(StoreError::Unavailable)?;
        let mut prepared = original(lease, &profile, &formats)?;
        if let Preparation::Send(Call::Photo {
            provider_version, ..
        }) = &mut prepared
        {
            *provider_version = version;
        }
        Ok(prepared)
    })
}

pub fn prepare(
    media: &dyn MediaDecoder,
    path: &std::path::Path,
    profile: &Profile,
    formats: &[PhotoFormat],
) -> Preparation {
    let photo = media.render_original(path, formats, profile.kind, &accept_photo);
    photo.map_or(Preparation::Fail, |photo| {
        Preparation::Send(Call::Photo {
            profile: profile.clone(),
            bytes: photo.bytes,
            media_type: photo.format.mime(),
            dimensions: photo.dimensions,
            metadata: Box::new(photo.metadata),
            provider_version: None,
        })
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
        Some(Outcome::Interrupted(_)) => Err(Stop::NotRunning),
        Some(Outcome::UpdateInterrupted(reason)) => Err(Stop::Viewer(reason)),
        // Only a removal job reports a changing library.
        Some(Outcome::Storage | Outcome::LibraryChanged) => Err(Stop::Storage),
        Some(Outcome::LibraryLost) => Err(Stop::LibraryLost),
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
        let Preparation::Send(Call::Photo {
            bytes,
            media_type,
            dimensions,
            ..
        }) = prepared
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
