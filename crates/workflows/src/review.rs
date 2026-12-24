//! Recoverable Review runs: check saved images against an item's findings.

use crate::{analyze, services::Services};
use agr_domain::{
    ai::{Grants, Unknown, WaitReason},
    import::Interruption,
    jobs::{
        Cancel, Job, Outcome, Phase, Report, StoreError,
        tasks::{Call, Preparation},
    },
    media::THUMBNAIL_SIDE,
};
use agr_library::{Jobs, browse::thumbnail_bytes};

pub fn run(services: &Services, job: &Job, cancel: &Cancel, report: Report<'_>) -> Outcome {
    let store = Jobs(services.library.clone());
    let claim = job.claim();
    let finished = || match store.finish_analysis(&claim) {
        Ok(()) => Outcome::Finished,
        Err(StoreError::Rejected) => Outcome::Interrupted(Interruption::NotRunning),
        Err(StoreError::Unavailable) => Outcome::LibraryLost,
    };
    report(Phase::Reviewing, None);
    if job.analysis.is_some_and(|p| p.settled() == p.total) {
        return finished();
    }
    let Some(service) = &services.ai else {
        return Outcome::Waiting(WaitReason::Unknown(Unknown::InvalidProfile));
    };
    analyze::workflow::dispatch(
        service,
        &analyze::web::Web::default(),
        &store,
        &claim,
        cancel,
        |lease, mut profile, provider_version| {
            // Review needs no files or commands, and the request can hold text from the web.
            profile.grants = Grants::default();
            // Input that moved is settled by the store, so nothing is sent.
            let Some(check) = store.review_input(lease)? else {
                return Ok(Preparation::Fail);
            };
            let Some(jpeg) = thumbnail_bytes(services.library.browse_assets(), &check.image) else {
                return Ok(Preparation::Fail);
            };
            let mut request = check.request;
            request.dimensions = dimensions(&jpeg).unwrap_or([THUMBNAIL_SIDE as usize; 2]);
            Ok(Preparation::Send(Box::new(Call::Review {
                profile,
                jpeg,
                request: Box::new(request),
                feedback: check.feedback,
                signature: check.signature,
                provider_version,
            })))
        },
        || report(Phase::Reviewing, None),
    )
    .unwrap_or_else(|| {
        report(Phase::Reviewing, None);
        finished()
    })
}

/// The width and height in a JPEG's frame header.
fn dimensions(jpeg: &[u8]) -> Option<[usize; 2]> {
    let mut rest = jpeg.strip_prefix(&[0xff, 0xd8])?;
    loop {
        let (&[0xff, marker, high, low], _) = rest.split_first_chunk::<4>()? else {
            return None;
        };
        let length = usize::from(u16::from_be_bytes([high, low]));
        // Baseline to lossless frames. C4, C8 and CC are tables.
        if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            let side = |at: usize| {
                Some(usize::from(u16::from_be_bytes([
                    *rest.get(at)?,
                    *rest.get(at + 1)?,
                ])))
            };
            return Some([side(7)?, side(5)?]);
        }
        rest = rest.get(2 + length..)?;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_dimensions_after_other_segments() {
        let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 2, 0xff, 0xc4, 0, 3, 9];
        jpeg.extend([0xff, 0xc0, 0, 11, 8, 1, 128, 2, 0]);
        assert_eq!(super::dimensions(&jpeg), Some([512, 384]));
        assert_eq!(super::dimensions(&jpeg[..14]), None);
        assert_eq!(super::dimensions(b"not a jpeg"), None);
    }
}
