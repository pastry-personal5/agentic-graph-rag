//! JSON projection of Browse rows and item details.
use crate::browse_images;
use agr_domain::{
    browse::{AccountOption, Details, Located, Row, ViewerPosition},
    import::Origin,
    transfers::{Side, Transfer},
};
use serde_json::{Value, json};

/// Why a requested item isn't in the view.
pub(super) fn located_notice<T>(located: &Located<T>) -> &'static str {
    match located {
        Located::Found(_) => "",
        Located::Hidden => "hidden",
        Located::OutsideAccount => "outside",
        Located::Missing => "missing",
    }
}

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
        "historical": row.historical,
        "historicalAccounts": row.accounts.iter().filter(|account| account.historical)
            .map(|account| &account.address).collect::<Vec<_>>(),
        "hiddenCount": row.viewer.as_ref().and_then(|viewer| viewer.gap.as_ref()).map(|gap| gap.count),
        "title": row.title,
        "accounts": row.accounts.iter().map(|account| &account.address).collect::<Vec<_>>(),
        "image": browse_images::source(image_epoch, row.thumbnail.as_ref()),
    })
}

/// One decision as the record on either of its sides shows it.
fn transfer_json(known: &Transfer, media: &str, accounts: &[AccountOption]) -> Value {
    let address = |side: &Side| {
        let known = accounts.iter().find(|account| account.id == side.account);
        known
            .map_or("", |account| account.address.as_str())
            .to_owned()
    };
    let (source, destination) = (&known.source, &known.destination);
    let link = [source, destination]
        .into_iter()
        .find(|side| side.media != media);
    json!({
        "key": known.key, "decision": known.decision, "time": known.decided_ms,
        "ended": known.ended_ms, "seenAgain": known.seen_again,
        "source": address(source), "destination": address(destination),
        // Identical files share one record, so there is nothing to open.
        "link": link.map(|side| &side.media), "outgoing": source.media == media,
    })
}

pub(crate) fn details_json(
    details: &Details,
    accounts: &[AccountOption],
    image_epoch: u64,
) -> Value {
    let media = details.row.media_id();
    json!({
        "row": row_json(&details.row, image_epoch),
        "returns": details.returns,
        "transfers": details.transfers.iter().map(|known| transfer_json(known, media, accounts)).collect::<Vec<_>>(),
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
            json!({"predicate": finding.predicate, "value": finding.value, "subject": finding.subject, "web": finding.web, "timestamps": timestamps,
                "owner":finding.owner, "rejected":finding.rejected, "restored":finding.restored, "change":finding.change, "competing":finding.competing, "unresolved":finding.unresolved})
        }).collect::<Vec<_>>(),
    })
}
