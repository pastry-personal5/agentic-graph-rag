//! What a Google Photos address and a bounded page reply establish.

use crate::{browse::AccountOption, import::Account};
use serde_json::Value;

/// Hosts that Google uses for sign-in, account switching and sign-out.
/// After a password, Google can also redirect through a country domain.
// shortcut: only Korea's domain is allowed, add another once live sign-in shows it blocked.
const SIGN_IN_HOSTS: [&str; 2] = ["accounts.google.com", "accounts.google.co.kr"];
const REPLY_BYTES: usize = 4 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Page {
    /// Navigation to this address is refused.
    #[default]
    Outside,
    SignIn,
    Timeline,
    /// An item opened from the main timeline.
    Item(String),
    /// An album, search, shared or other page, which may show an item.
    Other {
        item: bool,
    },
}

/// `port` is the explicit port, if the address has one.
pub fn classify(scheme: &str, user_info: &str, host: &str, port: Option<u16>, path: &str) -> Page {
    if scheme != "https" || !user_info.is_empty() || !matches!(port, None | Some(443)) {
        return Page::Outside;
    }
    // Google Photos sends signed-out visitors to this page. The rest of the site stays blocked.
    let landing = host == "www.google.com" && matches!(path, "/photos/about" | "/photos/about/");
    // Google sets its YouTube session here after accepting a password, then returns.
    let hand_off = host == "accounts.youtube.com" && path == "/accounts/SetSID";
    if landing || hand_off || SIGN_IN_HOSTS.contains(&host) {
        return Page::SignIn;
    }
    if host != "photos.google.com" {
        return Page::Outside;
    }
    let route = path
        .strip_prefix("/u/")
        .and_then(|rest| {
            let (slot, route) = rest.split_once('/').unwrap_or((rest, ""));
            (!slot.is_empty() && slot.bytes().all(|byte| byte.is_ascii_digit())).then_some(route)
        })
        .unwrap_or_else(|| path.strip_prefix('/').unwrap_or(path));
    let route = route.strip_suffix('/').unwrap_or(route);
    if route.is_empty() {
        return Page::Timeline;
    }
    match route.strip_prefix("photo/") {
        Some(id) if valid_item(id) => Page::Item(id.into()),
        _ => Page::Other {
            item: route.split('/').any(|part| part == "photo"),
        },
    }
}

pub(crate) fn valid_item(id: &str) -> bool {
    (1..=256).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Photo,
    Video,
}

/// The page script's answer. Every field is untrusted until it is parsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub account: Option<Account>,
    pub item: Option<String>,
    pub kind: Option<Kind>,
}

impl Reply {
    pub fn parse(text: &str) -> Option<Self> {
        if text.len() > REPLY_BYTES {
            return None;
        }
        let value: Value = serde_json::from_str(text).ok()?;
        let fields = value.as_object().filter(|fields| fields.len() == 3)?;
        let field = |name| match fields.get(name)? {
            Value::Null => Some(None),
            Value::String(text) => Some(Some(text.as_str())),
            _ => None,
        };
        Some(Self {
            account: match field("address")? {
                Some(address) => Some(Account::new(address).ok()?),
                None => None,
            },
            item: match field("item")? {
                Some(id) => Some(valid_item(id).then(|| id.to_owned())?),
                None => None,
            },
            kind: match field("kind")? {
                Some("photo") => Some(Kind::Photo),
                Some("video") => Some(Kind::Video),
                Some(_) => return None,
                None => None,
            },
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Finding {
    /// The page has not shown the item in its address.
    Unsettled,
    AccountUnclear,
    AccountNotInLibrary {
        address: String,
    },
    NoItem {
        address: String,
    },
    WrongContext {
        address: String,
    },
    Verified {
        account: AccountOption,
        item: String,
        kind: Option<Kind>,
    },
}

/// `accounts` are the accounts with committed items in the open library.
pub fn assess(page: &Page, reply: &Reply, accounts: &[AccountOption]) -> Finding {
    if let Page::Item(id) = page
        && reply.item.as_ref() != Some(id)
    {
        return Finding::Unsettled;
    }
    let Some(signed_in) = &reply.account else {
        return Finding::AccountUnclear;
    };
    let address = signed_in.address.clone();
    let Some(account) = accounts.iter().find(|account| {
        Account::new(&account.address).is_ok_and(|known| known.key == signed_in.key)
    }) else {
        return Finding::AccountNotInLibrary { address };
    };
    match page {
        Page::Item(id) => Finding::Verified {
            account: account.clone(),
            item: id.clone(),
            kind: reply.kind,
        },
        Page::Timeline | Page::Other { item: false } => Finding::NoItem { address },
        Page::Other { item: true } => Finding::WrongContext { address },
        Page::SignIn | Page::Outside => Finding::Unsettled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(host: &str, path: &str) -> Page {
        classify("https", "", host, None, path)
    }

    fn reply(address: Option<&str>, item: Option<&str>) -> Reply {
        Reply {
            account: address.map(|address| Account::new(address).unwrap()),
            item: item.map(Into::into),
            kind: Some(Kind::Video),
        }
    }

    #[test]
    fn classifies_exact_origins_and_routes() {
        let photos = |path: &str| page("photos.google.com", path);
        for path in ["", "/", "/u/0", "/u/12/"] {
            assert_eq!(photos(path), Page::Timeline, "{path}");
        }
        for path in [
            "/photo/AF1Qip_a-9",
            "/u/1/photo/AF1Qip_a-9",
            "/photo/AF1Qip_a-9/",
        ] {
            assert_eq!(photos(path), Page::Item("AF1Qip_a-9".into()), "{path}");
        }
        for path in [
            "/album/a/photo/b",
            "/u/1/search/x/photo/b",
            "/share/a/photo/b",
            "/archive/photo/b",
            "/photo/a/b",
            "/photo/a%2Fb",
            "/u/x/photo/b",
            "/photo",
        ] {
            assert_eq!(photos(path), Page::Other { item: true }, "{path}");
        }
        assert_eq!(photos("/albums"), Page::Other { item: false });
        assert_eq!(
            photos(&format!("/photo/{}", "a".repeat(257))),
            Page::Other { item: true }
        );
        assert_eq!(page("accounts.google.com", "/signin"), Page::SignIn);
        assert_eq!(
            page("accounts.google.co.kr", "/accounts/SetSID"),
            Page::SignIn
        );
        assert_eq!(page("www.google.com", "/photos/about/"), Page::SignIn);
        assert_eq!(
            page("accounts.youtube.com", "/accounts/SetSID"),
            Page::SignIn
        );
        for path in ["/", "/accounts/", "/accounts/SetSID/x", "/watch"] {
            assert_eq!(page("accounts.youtube.com", path), Page::Outside, "{path}");
        }
        assert_eq!(page("www.youtube.com", "/accounts/SetSID"), Page::Outside);
        for path in ["/", "/search", "/photos/about/x", "/url"] {
            assert_eq!(page("www.google.com", path), Page::Outside, "{path}");
        }
    }

    #[test]
    fn refuses_lookalike_addresses() {
        for host in [
            "photos.google.com.example",
            "evil-photos.google.com",
            "accounts.google.com.",
            "accounts.google.co.kr.example",
            "google.com",
            "",
        ] {
            assert_eq!(page(host, "/"), Page::Outside, "{host}");
        }
        let host = "photos.google.com";
        assert_eq!(classify("http", "", host, None, "/"), Page::Outside);
        assert_eq!(classify("data", "", "", None, "text"), Page::Outside);
        assert_eq!(classify("https", "", host, Some(8443), "/"), Page::Outside);
        assert_eq!(classify("https", "a:b", host, None, "/"), Page::Outside);
        assert_eq!(classify("https", "", host, Some(443), "/"), Page::Timeline);
    }

    #[test]
    fn parses_only_bounded_exact_replies() {
        let parsed =
            Reply::parse(r#"{"address":"Owner@Example.com","item":"AF1","kind":"video"}"#).unwrap();
        assert_eq!(parsed, reply(Some("Owner@Example.com"), Some("AF1")));
        let empty = r#"{"address":null,"item":null,"kind":null}"#;
        assert_eq!(
            Reply::parse(empty),
            Some(Reply {
                account: None,
                item: None,
                kind: None
            })
        );
        for malformed in [
            "",
            "null",
            "[]",
            r#"{"address":null,"item":null}"#,
            r#"{"address":null,"item":null,"kind":null,"url":"x"}"#,
            r#"{"address":["a@b"],"item":null,"kind":null}"#,
            r#"{"address":"nobody","item":null,"kind":null}"#,
            r#"{"address":null,"item":"a/b","kind":null}"#,
            r#"{"address":null,"item":1,"kind":null}"#,
            r#"{"address":null,"item":null,"kind":"album"}"#,
        ] {
            assert_eq!(Reply::parse(malformed), None, "{malformed}");
        }
        assert_eq!(
            Reply::parse(&format!("{empty}{}", " ".repeat(REPLY_BYTES))),
            None
        );
    }

    #[test]
    fn requires_the_account_and_the_displayed_item_to_match() {
        let accounts = [AccountOption {
            id: "one".into(),
            address: " First.Last@Example.com ".into(),
            imported: true,
        }];
        let item = Page::Item("AF1".into());
        let known = "first.last@example.com";
        let check = |page: &Page, address, shown| assess(page, &reply(address, shown), &accounts);
        assert_eq!(
            check(&item, Some(known), Some("AF1")),
            Finding::Verified {
                account: accounts[0].clone(),
                item: "AF1".into(),
                kind: Some(Kind::Video)
            }
        );
        for shown in [None, Some("AF2")] {
            assert_eq!(check(&item, Some(known), shown), Finding::Unsettled);
        }
        assert_eq!(check(&item, None, Some("AF1")), Finding::AccountUnclear);
        let other = "firstlast@example.com";
        assert_eq!(
            check(&item, Some(other), Some("AF1")),
            Finding::AccountNotInLibrary {
                address: other.into()
            }
        );
        for page in [Page::Timeline, Page::Other { item: false }] {
            assert_eq!(
                check(&page, Some(known), None),
                Finding::NoItem {
                    address: known.into()
                }
            );
        }
        assert_eq!(
            check(&Page::Other { item: true }, Some(known), Some("AF1")),
            Finding::WrongContext {
                address: known.into()
            }
        );
    }
}
