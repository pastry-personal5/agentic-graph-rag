use super::Interruption;
use sha2::{Digest as _, Sha256};
use std::{collections::BTreeSet, fmt};

/// An imported file as the library recorded it, enough to find it again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Original {
    pub path: String,
    pub locator: String,
    pub bytes: u64,
    pub digest: Digest,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Digest(pub [u8; 32]);

impl Digest {
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }

    /// Reads the text form that `Display` writes.
    pub fn parse(text: &str) -> Option<Self> {
        let mut digest = [0; 32];
        if text.len() != 64 || !text.is_ascii() {
            return None;
        }
        for (index, byte) in digest.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).ok()?;
        }
        Some(Self(digest))
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl fmt::Debug for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}

/// Hash fields with their lengths so adjacent values cannot run together.
pub struct Hasher(Sha256);

impl Hasher {
    pub fn new(purpose: &str) -> Self {
        Self(Sha256::new()).field(purpose.as_bytes())
    }

    pub fn field(mut self, bytes: &[u8]) -> Self {
        self.0.update((bytes.len() as u64).to_be_bytes());
        self.0.update(bytes);
        self
    }

    pub fn finish(self) -> Digest {
        Digest(self.0.finalize().into())
    }
}

/// Identify an export by kind and content. Entries are raw part digests with
/// an empty name, or exact relative paths with file digests.
pub fn fingerprint(kind: &str, entries: &mut [(String, Digest)]) -> Digest {
    entries.sort();
    let mut hasher = Hasher::new("agr-export-v1").field(kind.as_bytes());
    for (name, digest) in entries {
        hasher = hasher.field(name.as_bytes()).field(&digest.0);
    }
    hasher.finish()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    /// The address as the owner entered it.
    pub address: String,
    /// Version 1 lookup: trimmed, ASCII letters folded, dots and plus tags kept.
    pub key: String,
}

impl Account {
    pub const LOOKUP_VERSION: u64 = 1;

    /// The import form accepts a Gmail name or a full Google account address.
    pub fn from_google_input(input: &str) -> Result<Self, Interruption> {
        let input = input.trim();
        if input.contains('@') {
            Self::new(input)
        } else {
            Self::new(&format!("{input}@gmail.com"))
        }
    }

    pub fn new(address: &str) -> Result<Self, Interruption> {
        let key = address.trim().to_ascii_lowercase();
        let valid = key.len() <= 320
            && !key.chars().any(|ch| ch.is_control() || ch.is_whitespace())
            && key
                .split_once('@')
                .is_some_and(|(user, host)| !user.is_empty() && !host.is_empty())
            && key.matches('@').count() == 1;
        valid
            .then(|| Self {
                address: address.into(),
                key,
            })
            .ok_or(Interruption::InvalidAccount)
    }

    /// Key used when comparing a GUI account with Takeout account metadata.
    /// Gmail's suffix is optional in both inputs, so ignore it on either side.
    pub fn account_match_key(&self) -> &str {
        self.key.strip_suffix("@gmail.com").unwrap_or(&self.key)
    }

    /// Only an address that explicitly names the exporting account can conflict.
    pub fn check_exporter(&self, stated: Option<&str>) -> Result<(), Interruption> {
        match stated.map(Self::new) {
            Some(Ok(exporter)) if exporter.key != self.key => Err(Interruption::AccountConflict),
            _ => Ok(()),
        }
    }
}

/// `takeout-<export>-<part>.<extension>`. The part number is the last group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartName {
    pub export: String,
    pub number: u32,
}

impl PartName {
    pub fn parse(file_name: &str) -> Option<Self> {
        let stem = [".tar.gz", ".tgz", ".zip"]
            .iter()
            .find_map(|suffix| file_name.strip_suffix(suffix))?;
        let (export, number) = stem.strip_prefix("takeout-")?.rsplit_once('-')?;
        (number.len() == 3)
            .then(|| number.parse().ok())
            .flatten()
            .filter(|number| *number > 0 && !export.is_empty())
            .map(|number| Self {
                export: export.into(),
                number,
            })
    }
}

/// Reject a selection whose part names show it is mixed, repeated or has a gap.
/// Success leaves completeness unknown because names cannot rule out a later part.
pub fn check_parts(names: &[Option<PartName>]) -> Result<(), Interruption> {
    let known: Vec<_> = names.iter().flatten().collect();
    if known
        .windows(2)
        .any(|pair| pair[0].export != pair[1].export)
    {
        return Err(Interruption::MixedExport);
    }
    let numbers: BTreeSet<_> = known.iter().map(|name| name.number).collect();
    if numbers.len() != known.len() {
        return Err(Interruption::RepeatedPart);
    }
    // A renamed part could fill a gap, so only a fully named set proves one.
    if known.len() == names.len()
        && numbers
            .last()
            .is_some_and(|last| *last as usize != numbers.len())
    {
        return Err(Interruption::MissingPart);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_lookup_folds_case_and_keeps_dots_and_tags() {
        let account = Account::new("  First.Last+Tag@Example.COM ").unwrap();
        assert_eq!(account.key, "first.last+tag@example.com");
        assert_eq!(account.address, "  First.Last+Tag@Example.COM ");
        for invalid in ["", "user", "@example.com", "a@", "a b@example.com", "a@b@c"] {
            assert_eq!(Account::new(invalid), Err(Interruption::InvalidAccount));
        }
        assert_eq!(
            account.check_exporter(Some("FIRST.last+tag@example.com")),
            Ok(())
        );
        assert_eq!(account.check_exporter(None), Ok(()));
        assert_eq!(account.check_exporter(Some("someone")), Ok(()));
        assert_eq!(
            account.check_exporter(Some("firstlast@example.com")),
            Err(Interruption::AccountConflict)
        );
        let gmail = Account::from_google_input("  First.Last+Tag  ").unwrap();
        assert_eq!(gmail.address, "First.Last+Tag@gmail.com");
        assert_eq!(gmail.key, "first.last+tag@gmail.com");
        assert_eq!(
            gmail.key,
            Account::from_google_input("first.last+tag@GMAIL.COM")
                .unwrap()
                .key
        );
        assert_eq!(
            Account::from_google_input("owner@example.com").unwrap().key,
            "owner@example.com"
        );
        for invalid in ["", "a b", "a@", "@gmail.com", "a@b@c"] {
            assert_eq!(
                Account::from_google_input(invalid),
                Err(Interruption::InvalidAccount)
            );
        }
    }

    #[test]
    fn fingerprints_ignore_selection_order_and_keep_multiplicity() {
        let (a, b) = (Digest::of(b"a"), Digest::of(b"b"));
        let of = |kind, digests: &[Digest]| {
            fingerprint(
                kind,
                &mut digests
                    .iter()
                    .map(|digest| (String::new(), *digest))
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(of("zip", &[a, b]), of("zip", &[b, a]));
        assert_ne!(of("zip", &[a, b]), of("zip", &[a, b, b]));
        assert_ne!(of("zip", &[a, b]), of("tgz", &[a, b]));
        let path = |name: &str| fingerprint("folder", &mut [(name.into(), a)]);
        assert_ne!(path("x/y"), path("x/z"));
    }

    #[test]
    fn part_names_reveal_mixed_repeated_and_missing_parts() {
        let part = |name: &str| PartName::parse(name);
        let named = part("takeout-20261212T101948Z-1-002.tgz");
        assert_eq!(
            named,
            Some(PartName {
                export: "20261212T101948Z-1".into(),
                number: 2
            })
        );
        assert_eq!(part("photos.zip"), None);
        let first = part("takeout-20261212T101948Z-1-001.tgz");
        let third = part("takeout-20261212T101948Z-1-003.tgz");
        assert!(check_parts(&[named.clone(), first.clone()]).is_ok());
        assert_eq!(
            check_parts(&[first.clone(), third.clone()]),
            Err(Interruption::MissingPart)
        );
        assert_eq!(
            check_parts(std::slice::from_ref(&named)),
            Err(Interruption::MissingPart)
        );
        assert!(check_parts(&[first.clone(), None, third]).is_ok());
        assert_eq!(
            check_parts(&[first.clone(), first.clone()]),
            Err(Interruption::RepeatedPart)
        );
        assert_eq!(
            check_parts(&[first, part("takeout-20250101T000000Z-1-002.tgz")]),
            Err(Interruption::MixedExport)
        );
    }
}
