use super::{Issue, Observation, Origin, Place};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Sidecar {
    pub title: String,
    pub viewer_item: Option<String>,
    pub observation: Observation,
    pub trashed: bool,
    pub locked: bool,
    /// A field was present but unusable. The other fields still apply.
    pub invalid_field: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Malformed,
    /// Valid JSON that describes something else, such as an album.
    NotMedia,
}

pub fn parse_sidecar(bytes: &[u8]) -> Result<Sidecar, Problem> {
    let value: Value = serde_json::from_slice(bytes).map_err(|_| Problem::Malformed)?;
    let taken = value.get("photoTakenTime").ok_or(Problem::NotMedia)?;
    let title = value
        .get("title")
        .and_then(Value::as_str)
        .filter(|title| !title.is_empty())
        .ok_or(Problem::Malformed)?;
    let mut observation = Observation::new(Origin::Sidecar);
    observation.instant_ms = taken
        .get("timestamp")
        .and_then(Value::as_str)
        .and_then(|text| text.parse::<i64>().ok())
        // Years 1 through 9999.
        .filter(|seconds| (-62_135_596_800..=253_402_300_799).contains(seconds))
        .map(|seconds| seconds * 1000);
    let mut invalid_field = observation.instant_ms.is_none();
    observation.caption = value
        .get("description")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    let mut place = |name| {
        let geo = value.get(name)?;
        let fields = [
            "latitude",
            "longitude",
            "altitude",
            "latitudeSpan",
            "longitudeSpan",
        ]
        .map(|field| geo.get(field).and_then(Value::as_f64));
        // Takeout writes zero in all five fields when it has no location.
        if fields == [Some(0.0); 5] {
            return None;
        }
        let place = fields[0]
            .zip(fields[1])
            .and_then(|(latitude, longitude)| Place::new(latitude, longitude, fields[2]));
        invalid_field |= place.is_none();
        place
    };
    observation.place = place("geoData");
    observation.camera_place = place("geoDataExif");
    let flag = |name| value.get(name).and_then(Value::as_bool).unwrap_or(false);
    Ok(Sidecar {
        title: title.into(),
        viewer_item: value
            .get("url")
            .and_then(Value::as_str)
            .and_then(|url| url.strip_prefix("https://photos.google.com/photo/"))
            .filter(|id| crate::viewer::valid_item(id))
            .map(str::to_owned),
        observation,
        trashed: flag("trashed"),
        locked: flag("inLockedFolder"),
        invalid_field,
    })
}

const SUFFIX: &str = ".supplemental-metadata";
/// Older exports cut the name before `.json` to this many characters.
const TRUNCATED: usize = 46;
const EDITED: [&str; 2] = ["-edited", "-수정됨"];

/// Rank a sidecar filename for media with the given name. Higher is stronger.
/// Every rule also needs the sidecar's title to agree.
fn rank(sidecar: &str, title: &str, media: &str) -> Option<u8> {
    let stem = sidecar.strip_suffix(".json")?;
    if title == media {
        let full = format!("{media}{SUFFIX}");
        if stem == full {
            return Some(5);
        }
        if stem == media {
            return Some(4);
        }
        if stem.chars().count() == TRUNCATED && full.starts_with(stem) {
            return Some(3);
        }
    }
    // Takeout moves a duplicate's number: photo(1).jpg has photo.jpg(1).json.
    if let Some((base, number)) = numbered(media)
        && base == title
        && (stem == format!("{title}{SUFFIX}{number}") || stem == format!("{title}{number}"))
    {
        return Some(2);
    }
    (unedited(media).as_deref() == Some(title)
        && (stem == format!("{title}{SUFFIX}") || stem == title))
        .then_some(1)
}

/// Split `photo(1).jpg` into `photo.jpg` and `(1)`.
fn numbered(media: &str) -> Option<(String, &str)> {
    let (stem, extension) = media.rsplit_once('.')?;
    let open = stem.strip_suffix(')')?.rfind('(')?;
    let digits = &stem[open + 1..stem.len() - 1];
    (!digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| (format!("{}.{extension}", &stem[..open]), &stem[open..]))
}

fn unedited(media: &str) -> Option<String> {
    let (stem, extension) = media.rsplit_once('.')?;
    EDITED
        .iter()
        .find_map(|suffix| stem.strip_suffix(suffix))
        .map(|stem| format!("{stem}.{extension}"))
}

#[derive(Debug, PartialEq, Eq)]
pub struct Attachment {
    /// The sidecar for each media entry, or why it has none.
    pub media: Vec<Result<usize, Issue>>,
    /// Why each sidecar was left unattached.
    pub sidecars: Vec<Option<Issue>>,
}

#[derive(Clone, Copy)]
enum Best {
    None,
    One(u8, usize),
    Tie(u8),
}

impl Best {
    fn offer(&mut self, rank: u8, index: usize) {
        let current = match *self {
            Self::None => 0,
            Self::One(rank, _) | Self::Tie(rank) => rank,
        };
        if rank > current {
            *self = Self::One(rank, index);
        } else if rank == current {
            *self = Self::Tie(rank);
        }
    }

    /// Accept the choice at `index` only when it is chosen back.
    fn pair(self, index: usize, others: &[Self], none: Issue) -> Result<usize, Issue> {
        match self {
            Self::None => Err(none),
            Self::Tie(_) => Err(Issue::SidecarAmbiguous),
            Self::One(rank, other) => match others[other] {
                Self::One(_, back) if back == index => Ok(other),
                Self::Tie(tied) if tied == rank => Err(Issue::SidecarAmbiguous),
                _ => Err(none),
            },
        }
    }
}

/// Pair sidecars and media from one logical directory. A pair attaches only
/// when each is the other's unique strongest match. A tie never falls back to
/// a weaker match. Names must be unique within each list.
pub fn associate(media: &[&str], sidecars: &[(&str, &str)]) -> Attachment {
    // Index by the title each rule expects to avoid comparing every pair.
    let mut by_title: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, name) in media.iter().enumerate() {
        let base = numbered(name).map(|(base, _)| base);
        for title in [Some((*name).to_owned()), base, unedited(name)]
            .into_iter()
            .flatten()
        {
            by_title.entry(title).or_default().push(index);
        }
    }
    let mut best_sidecar = vec![Best::None; media.len()];
    let mut best_media = vec![Best::None; sidecars.len()];
    for (sidecar, (name, title)) in sidecars.iter().enumerate() {
        for &index in by_title.get(*title).into_iter().flatten() {
            if let Some(rank) = rank(name, title, media[index]) {
                best_sidecar[index].offer(rank, sidecar);
                best_media[sidecar].offer(rank, index);
            }
        }
    }
    Attachment {
        media: best_sidecar
            .iter()
            .enumerate()
            .map(|(index, best)| best.pair(index, &best_media, Issue::SidecarMissing))
            .collect(),
        sidecars: best_media
            .iter()
            .enumerate()
            .map(|(index, best)| {
                best.pair(index, &best_sidecar, Issue::SidecarUnmatched)
                    .err()
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(media: &str, sidecar: &str, title: &str) -> Result<usize, Issue> {
        associate(&[media], &[(sidecar, title)]).media[0]
    }

    #[test]
    fn matches_each_qualified_name_variant_with_its_title() {
        let long = "a-very-long-photo-name-from-a-camera-0001.jpg";
        let cut: String = format!("{long}.supplemental-metadata")
            .chars()
            .take(46)
            .collect();
        for (media, sidecar, title) in [
            ("a.HEIC", "a.HEIC.supplemental-metadata.json", "a.HEIC"),
            ("사진.jpg", "사진.jpg.json", "사진.jpg"),
            (long, &format!("{cut}.json"), long),
            ("a(1).jpg", "a.jpg.supplemental-metadata(1).json", "a.jpg"),
            ("a(1).jpg", "a.jpg(1).json", "a.jpg"),
            (
                "a(1).jpg",
                "a(1).jpg.supplemental-metadata.json",
                "a(1).jpg",
            ),
            ("a-edited.jpg", "a.jpg.supplemental-metadata.json", "a.jpg"),
        ] {
            assert_eq!(one(media, sidecar, title), Ok(0), "{media} {sidecar}");
            assert_eq!(
                one(media, sidecar, "other.jpg"),
                Err(Issue::SidecarMissing),
                "{sidecar} needs its title"
            );
        }
        for sidecar in ["a.jpg.supple.json", "a.jpg(1).json"] {
            assert_eq!(one("a.jpg", sidecar, "a.jpg"), Err(Issue::SidecarMissing));
        }
    }

    #[test]
    fn resolves_competition_without_falling_back() {
        let full = ("a.jpg.supplemental-metadata.json", "a.jpg");
        let legacy = ("a.jpg.json", "a.jpg");
        // The stronger name wins and the weaker sidecar stays unattached.
        assert_eq!(
            associate(&["a.jpg"], &[legacy, full]),
            Attachment {
                media: vec![Ok(1)],
                sidecars: vec![Some(Issue::SidecarUnmatched), None],
            }
        );
        // An edited copy does not take the original's sidecar.
        assert_eq!(
            associate(&["a-edited.jpg", "a.jpg"], &[full]),
            Attachment {
                media: vec![Err(Issue::SidecarMissing), Ok(0)],
                sidecars: vec![None],
            }
        );
        // Two equal media matches for one sidecar.
        assert_eq!(
            associate(&["a-edited.jpg", "a-수정됨.jpg"], &[full]),
            Attachment {
                media: vec![Err(Issue::SidecarAmbiguous); 2],
                sidecars: vec![Some(Issue::SidecarAmbiguous)],
            }
        );
        // Two equal sidecars for one media entry.
        let numbered = [
            ("a.jpg(1).json", "a.jpg"),
            ("a.jpg.supplemental-metadata(1).json", "a.jpg"),
        ];
        assert_eq!(
            associate(&["a(1).jpg"], &numbered),
            Attachment {
                media: vec![Err(Issue::SidecarAmbiguous)],
                sidecars: vec![Some(Issue::SidecarAmbiguous); 2],
            }
        );
    }

    #[test]
    fn reads_sidecar_fields_and_the_missing_location_pattern() {
        let parsed = parse_sidecar(
            r#"{"title":"a.jpg","description":"","trashed":true,
            "photoTakenTime":{"timestamp":"-5","formatted":"오전"},
            "creationTime":{"timestamp":"99"},"url":"https://photos.google.com/photo/fixture-ID_1",
            "geoData":{"latitude":0.0,"longitude":0.0,"altitude":0.0,"latitudeSpan":0.0,"longitudeSpan":0.0},
            "geoDataExif":{"latitude":0.0,"longitude":12.5,"altitude":3.0,"latitudeSpan":0.0,"longitudeSpan":0.0}}"#
                .as_bytes(),
        )
        .unwrap();
        assert_eq!(parsed.observation.instant_ms, Some(-5000));
        assert_eq!(parsed.viewer_item.as_deref(), Some("fixture-ID_1"));
        assert_eq!(parsed.observation.caption, None);
        assert_eq!(parsed.observation.place, None);
        assert_eq!(
            parsed.observation.camera_place,
            Place::new(0.0, 12.5, Some(3.0))
        );
        assert!(parsed.trashed && !parsed.locked && !parsed.invalid_field);

        let invalid = parse_sidecar(
            br#"{"title":"a.jpg","description":"kept","photoTakenTime":{"timestamp":"soon"},"geoData":{"latitude":91,"longitude":0}}"#,
        )
        .unwrap();
        assert!(invalid.invalid_field);
        assert_eq!(invalid.observation.caption.as_deref(), Some("kept"));
        assert_eq!(invalid.observation.instant_ms, None);
        assert_eq!(invalid.observation.place, None);
        assert_eq!(invalid.viewer_item, None);

        for url in [
            "http://photos.google.com/photo/fixture",
            "https://photos.google.com.example.invalid/photo/fixture",
            "https://photos.google.com/u/1/photo/fixture",
            "https://photos.google.com/share/fixture",
            "https://photos.google.com/photo/fixture?key=anything",
            "https://photos.google.com/photo/fixture/extra",
        ] {
            let sidecar = serde_json::json!({
                "title": "a.jpg",
                "photoTakenTime": {"timestamp": "0"},
                "url": url,
            });
            assert_eq!(
                parse_sidecar(sidecar.to_string().as_bytes())
                    .unwrap()
                    .viewer_item,
                None
            );
        }

        assert_eq!(parse_sidecar(b"{"), Err(Problem::Malformed));
        assert_eq!(
            parse_sidecar(br#"{"photoTakenTime":{}}"#),
            Err(Problem::Malformed)
        );
        assert_eq!(
            parse_sidecar(br#"{"title":"Album","date":{}}"#),
            Err(Problem::NotMedia)
        );
    }
}
