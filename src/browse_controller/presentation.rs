//! JSON projection of Browse rows and item details.
use crate::browse_images;
use agr_domain::{
    browse::{Details, Row, ViewerPosition},
    import::Origin,
};
use serde_json::{Value, json};

pub(super) fn row_json(row: &Row, image_epoch: u64) -> Value {
    let group = row.viewer.as_ref().map(|viewer| match &viewer.position {
        ViewerPosition::Linked { head, .. } => head.as_str(),
        _ => "unverified",
    });
    json!({
        "id": row.position.id,
        "group": group,
        "instant": row.position.instant_ms,
        "localTime": row.local_time,
        "kind": row.kind,
        "title": row.title,
        "accounts": row.accounts.iter().map(|account| &account.address).collect::<Vec<_>>(),
        "image": browse_images::source(image_epoch, row.thumbnail.as_ref()),
    })
}

pub(super) fn details_json(details: &Details, image_epoch: u64) -> Value {
    json!({
        "row": row_json(&details.row, image_epoch),
        "origin": details.capture_origin.map(Origin::code),
        "ownerCapture": details.owner_capture,
        "ownerTitle": details.owner_title,
        "ownerDescription": details.owner_description,
        "ownerPlace": details.owner_place,
        "accountValues": details.account_values.iter().map(|seen| json!({
            "account": seen.address, "instant": seen.instant_ms,
            "localTime": seen.local_time, "caption": seen.caption,
        })).collect::<Vec<_>>(),
        "caption": details.caption,
        "description": details.description,
        "descriptionRevision": details.description_revision,
        "capturePlace": details.capture_place,
        "capturePlaceAttribution": details.capture_place_attribution,
        "location": details.location.map(|p| json!({
            "lat": p.latitude, "lon": p.longitude, "alt": p.altitude, "fromViewer": details.location_from_viewer
        })),
        "format": details.format,
        "size": details.dimensions,
        "duration": details.duration_ms,
        "poster": details.poster_ms,
        "findings": details.findings.iter().map(|finding| {
            let mut timestamps: Vec<_> = finding.offsets.iter().map(|o| o.label()).collect();
            // Exact offsets on either side of a window edge can round to
            // the same displayed millisecond.
            timestamps.dedup();
            json!({"predicate": finding.predicate, "value": finding.value, "timestamps": timestamps,
                "owner":finding.owner, "rejected":finding.rejected, "competing":finding.competing, "unresolved":finding.unresolved})
        }).collect::<Vec<_>>(),
    })
}
