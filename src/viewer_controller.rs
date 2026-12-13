//! Tracks which account and item the Google Photos page shows.

use crate::{
    app_log::{AppLog, Level},
    webengine::BrowserHome,
};
use agentic_graph_rag_core::{
    browse::AccountOption,
    viewer::{Finding, Kind, Page, Reply, assess, classify},
};
use cxx_qt::CxxQtType;
use cxx_qt_lib::{QString, QUrl};
use serde_json::{Value, json};
use std::{cell::RefCell, pin::Pin, sync::Arc};

/// Attempts 250 ms apart, so a page has 15 seconds to show its item.
const ATTEMPTS: u32 = 60;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, view, READ = view, NOTIFY = view_changed)]
        #[qproperty(bool, probing, READ = probing, NOTIFY = view_changed)]
        #[qproperty(QString, profilePath, READ = profile_path, CONSTANT)]
        #[qproperty(QString, cachePath, READ = cache_path, CONSTANT)]
        #[qproperty(QString, script, READ = script, CONSTANT)]
        type ViewerController = super::ViewerControllerRust;

        fn view(self: &ViewerController) -> QString;
        fn probing(self: &ViewerController) -> bool;
        fn profile_path(self: &ViewerController) -> QString;
        fn cache_path(self: &ViewerController) -> QString;
        fn script(self: &ViewerController) -> QString;

        /// Whether the page may navigate to this address.
        #[qinvokable]
        fn allows(self: &ViewerController, url: &QUrl) -> bool;
        /// Whether this refused address means that sign-in is complete.
        #[qinvokable]
        #[cxx_name = "finishesSignIn"]
        fn finishes_sign_in(self: &ViewerController, url: &QUrl) -> bool;
        #[qinvokable]
        #[cxx_name = "setLibrary"]
        fn set_library(self: Pin<&mut ViewerController>, library: &QString, accounts: &QString);
        #[qinvokable]
        #[cxx_name = "loadStarted"]
        fn load_started(self: Pin<&mut ViewerController>);
        #[qinvokable]
        #[cxx_name = "loadSucceeded"]
        fn load_succeeded(self: Pin<&mut ViewerController>, url: &QUrl);
        /// The navigation was refused or became a download, so the previous page remains.
        #[qinvokable]
        #[cxx_name = "loadStopped"]
        fn load_stopped(self: Pin<&mut ViewerController>);
        /// The page could not be shown, or its process ended.
        #[qinvokable]
        #[cxx_name = "pageLost"]
        fn page_lost(self: Pin<&mut ViewerController>);
        #[qinvokable]
        #[cxx_name = "routeChanged"]
        fn route_changed(self: Pin<&mut ViewerController>, url: &QUrl);
        /// The browser profile could not be created.
        #[qinvokable]
        #[cxx_name = "profileFailed"]
        fn profile_failed(self: Pin<&mut ViewerController>);
        /// Identifies one run of the script, or is empty once the page has settled.
        #[qinvokable]
        #[cxx_name = "nextProbe"]
        fn next_probe(self: Pin<&mut ViewerController>) -> QString;
        #[qinvokable]
        #[cxx_name = "probed"]
        fn probed(self: Pin<&mut ViewerController>, ticket: &QString, reply: &QString);

        #[qsignal]
        #[cxx_name = "viewChanged"]
        fn view_changed(self: Pin<&mut ViewerController>);
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Document {
    #[default]
    Loading,
    Open,
    Failed,
}

/// An observation holds for one document and one route inside it.
#[derive(Default)]
struct Tracker {
    document: u64,
    route: u64,
    state: Document,
    /// Whether a page stays open if the load in progress is refused.
    previous: bool,
    page: Page,
    host: String,
    library: String,
    accounts: Vec<AccountOption>,
    attempts: u32,
    last: Option<Reply>,
    /// An item page that answered without an account, kept until time runs out.
    unclear: bool,
    finding: Option<Finding>,
}

impl Tracker {
    /// Drops the observation. Replies issued before this are obsolete.
    fn advance(&mut self) {
        self.route += 1;
        self.attempts = 0;
        self.last = None;
        self.unclear = false;
        self.finding = None;
    }

    fn advance_document(&mut self) {
        self.document += 1;
        self.advance();
    }

    fn set_library(&mut self, library: String, accounts: Vec<AccountOption>) -> bool {
        if self.library != library {
            self.advance_document();
        } else if self.accounts != accounts {
            self.advance();
        } else {
            return false;
        }
        self.library = library;
        self.accounts = accounts;
        true
    }

    fn load_started(&mut self) {
        self.previous = match self.state {
            Document::Loading => self.previous,
            state => state == Document::Open,
        };
        self.state = Document::Loading;
        self.advance_document();
    }

    fn load_succeeded(&mut self, page: Page, host: String) {
        self.state = Document::Open;
        self.show(page, host);
    }

    fn load_stopped(&mut self) {
        self.state = if self.previous {
            Document::Open
        } else {
            Document::Failed
        };
        self.advance();
    }

    fn page_lost(&mut self) {
        self.state = Document::Failed;
        self.previous = false;
        self.advance_document();
    }

    fn show(&mut self, page: Page, host: String) {
        self.page = page;
        self.host = host;
        self.advance();
    }

    /// Without a return address, Google ends a sign-in on its account page.
    fn finishes_sign_in(&self, url: &QUrl) -> bool {
        self.page == Page::SignIn
            && (self.state == Document::Open || (self.state == Document::Loading && self.previous))
            && url
                .scheme()
                .is_some_and(|scheme| scheme.to_string() == "https")
            && url.user_info_or_default().is_empty()
            && url.host_or_default().to_string() == "myaccount.google.com"
            && matches!(url.port_or(-1), -1 | 443)
    }

    fn probing(&self) -> bool {
        self.state == Document::Open
            && !matches!(self.page, Page::SignIn | Page::Outside)
            && self.finding.is_none()
            && self.attempts <= ATTEMPTS
    }

    fn ticket(&self) -> String {
        format!("{}:{}", self.document, self.route)
    }

    fn next_probe(&mut self) -> Option<String> {
        if !self.probing() {
            return None;
        }
        self.attempts += 1;
        if self.attempts <= ATTEMPTS {
            return Some(self.ticket());
        }
        if self.unclear {
            self.finding = Some(Finding::AccountUnclear);
        }
        None
    }

    fn probed(&mut self, ticket: &str, reply: &str) {
        if !self.probing() || ticket != self.ticket() {
            return;
        }
        let reply = Reply::parse(reply);
        let finding = reply
            .as_ref()
            .map(|reply| assess(&self.page, reply, &self.accounts));
        self.unclear = finding == Some(Finding::AccountUnclear);
        match finding {
            // The account can appear after the item, so wait for it.
            None | Some(Finding::Unsettled | Finding::AccountUnclear) => self.last = None,
            finding if self.last == reply => self.finding = finding,
            _ => self.last = reply,
        }
    }

    fn code(&self) -> &'static str {
        match (self.state, &self.page, &self.finding) {
            (Document::Failed, ..) => "load_failed",
            (Document::Loading, ..) => "checking",
            (_, Page::SignIn, _) => "signed_out",
            (_, Page::Outside, _) => "unsupported",
            (.., None | Some(Finding::Unsettled)) if self.attempts > ATTEMPTS => "unsupported",
            (.., None | Some(Finding::Unsettled)) => "checking",
            (.., Some(Finding::AccountUnclear)) => "account_unclear",
            (.., Some(Finding::AccountNotInLibrary { .. })) => "account_not_in_library",
            (.., Some(Finding::NoItem { .. })) => "no_item",
            (.., Some(Finding::WrongContext { .. })) => "wrong_context",
            (.., Some(Finding::Verified { .. })) => "verified",
        }
    }

    fn view(&self) -> Value {
        let mut view = json!({"state": self.code(), "host": self.host});
        match &self.finding {
            Some(Finding::AccountUnclear) => {
                // Only an item in the main timeline can be confirmed by the owner.
                if let Page::Item(id) = &self.page {
                    view["item"] = json!(id);
                }
            }
            Some(
                Finding::AccountNotInLibrary { address }
                | Finding::NoItem { address }
                | Finding::WrongContext { address },
            ) => view["address"] = json!(address),
            Some(Finding::Verified {
                account,
                item,
                kind,
            }) => {
                view["address"] = json!(account.address);
                view["account"] = json!(account.id);
                view["item"] = json!(item);
                view["kind"] = json!(kind.map(|kind| match kind {
                    Kind::Photo => "photo",
                    Kind::Video => "video",
                }));
            }
            _ => {}
        }
        view["document"] = json!(self.document);
        view["route"] = json!(self.route);
        view
    }
}

#[derive(Default)]
pub struct ViewerControllerRust {
    tracker: Tracker,
    profile_failed: bool,
    logged: &'static str,
}

struct Shared {
    profile: String,
    cache: String,
    log: Option<Arc<AppLog>>,
}

thread_local! {
    static SHARED: RefCell<Option<Shared>> = const { RefCell::new(None) };
}

/// Without a home the browser reports that it is unavailable.
pub fn connect(home: Option<&BrowserHome>, log: Option<Arc<AppLog>>) {
    let paths = home.and_then(|home| {
        Some((
            home.profile.to_str()?.to_owned(),
            home.cache.to_str()?.to_owned(),
        ))
    });
    if paths.is_none()
        && let Some(log) = &log
    {
        log.record(Level::Warn, "viewer", "unavailable");
    }
    let shared = paths.map(|(profile, cache)| Shared {
        profile,
        cache,
        log,
    });
    SHARED.with(|held| held.replace(shared));
}

fn shared(read: impl Fn(&Shared) -> &str) -> QString {
    SHARED.with(|held| QString::from(held.borrow().as_ref().map_or("", read)))
}

fn page(url: &QUrl) -> Page {
    let port = match url.port_or(-1) {
        -1 => None,
        port => Some(u16::try_from(port).unwrap_or(0)),
    };
    classify(
        &url.scheme().unwrap_or_default().to_string(),
        &url.user_info_or_default().to_string(),
        &url.host_or_default().to_string(),
        port,
        &url.path().to_string(),
    )
}

impl ffi::ViewerController {
    fn view(&self) -> QString {
        let view = if self.unavailable() {
            json!({"state": "unavailable", "host": ""})
        } else {
            self.tracker.view()
        };
        QString::from(view.to_string().as_str())
    }

    fn unavailable(&self) -> bool {
        self.profile_failed || SHARED.with(|held| held.borrow().is_none())
    }

    fn probing(&self) -> bool {
        self.tracker.probing()
    }

    fn profile_path(&self) -> QString {
        shared(|shared| &shared.profile)
    }

    fn cache_path(&self) -> QString {
        shared(|shared| &shared.cache)
    }

    fn script(&self) -> QString {
        QString::from(include_str!("viewer-probe.js"))
    }

    fn allows(&self, url: &QUrl) -> bool {
        page(url) != Page::Outside
    }

    fn finishes_sign_in(&self, url: &QUrl) -> bool {
        self.tracker.finishes_sign_in(url)
    }

    fn set_library(self: Pin<&mut Self>, library: &QString, accounts: &QString) {
        let accounts = serde_json::from_str::<Vec<Value>>(&accounts.to_string())
            .unwrap_or_default()
            .iter()
            .filter_map(|account| {
                Some(AccountOption {
                    id: account["id"].as_str()?.into(),
                    address: account["address"].as_str()?.into(),
                })
            })
            .collect();
        let library = library.to_string();
        self.update(|tracker| tracker.set_library(library, accounts));
    }

    fn load_started(self: Pin<&mut Self>) {
        self.change(Tracker::load_started);
    }

    fn load_succeeded(self: Pin<&mut Self>, url: &QUrl) {
        let (page, host) = (page(url), url.host_or_default().to_string());
        self.change(|tracker| tracker.load_succeeded(page, host));
    }

    fn load_stopped(self: Pin<&mut Self>) {
        self.change(Tracker::load_stopped);
    }

    fn page_lost(self: Pin<&mut Self>) {
        self.change(Tracker::page_lost);
    }

    fn route_changed(self: Pin<&mut Self>, url: &QUrl) {
        let (page, host) = (page(url), url.host_or_default().to_string());
        self.change(|tracker| tracker.show(page, host));
    }

    fn profile_failed(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().profile_failed = true;
        SHARED.with(|held| {
            if let Some(log) = held
                .borrow()
                .as_ref()
                .and_then(|shared| shared.log.as_ref())
            {
                log.record(Level::Warn, "viewer", "unavailable");
            }
        });
        self.view_changed();
    }

    fn next_probe(mut self: Pin<&mut Self>) -> QString {
        let ticket = self.as_mut().rust_mut().tracker.next_probe();
        if ticket.is_none() {
            self.change(|_| ());
        }
        QString::from(ticket.unwrap_or_default().as_str())
    }

    fn probed(self: Pin<&mut Self>, ticket: &QString, reply: &QString) {
        let (ticket, reply) = (ticket.to_string(), reply.to_string());
        self.update(|tracker| {
            tracker.probed(&ticket, &reply);
            tracker.finding.is_some()
        });
    }

    fn change(self: Pin<&mut Self>, change: impl FnOnce(&mut Tracker)) {
        self.update(|tracker| {
            change(tracker);
            true
        });
    }

    fn update(mut self: Pin<&mut Self>, change: impl FnOnce(&mut Tracker) -> bool) {
        let changed = {
            let mut state = self.as_mut().rust_mut();
            let changed = change(&mut state.tracker);
            let code = state.tracker.code();
            if changed && state.logged != code {
                state.logged = code;
                SHARED.with(|held| {
                    if let Some(log) = held.borrow().as_ref().and_then(|held| held.log.as_ref()) {
                        log.record(Level::Debug, "viewer", code);
                    }
                });
            }
            changed
        };
        if changed {
            self.view_changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPLY: &str = r#"{"address":"one@example.com","item":"A","kind":"photo"}"#;

    fn item(id: &str) -> Page {
        Page::Item(id.into())
    }

    fn open(page: Page) -> Tracker {
        let mut tracker = Tracker::default();
        tracker.set_library(
            "library".into(),
            vec![AccountOption {
                id: "one".into(),
                address: "one@example.com".into(),
            }],
        );
        tracker.load_started();
        tracker.load_succeeded(page, "photos.google.com".into());
        tracker
    }

    fn settle(tracker: &mut Tracker) {
        for _ in 0..2 {
            let ticket = tracker.next_probe().expect("probe");
            tracker.probed(&ticket, REPLY);
        }
    }

    #[test]
    fn verifies_after_two_equal_replies() {
        let mut tracker = open(item("A"));
        let ticket = tracker.next_probe().unwrap();
        tracker.probed(&ticket, REPLY);
        assert_eq!(tracker.code(), "checking");
        tracker.probed(&ticket, &REPLY.replace("photo", "video"));
        assert_eq!(tracker.code(), "checking");
        settle(&mut tracker);
        assert_eq!(tracker.code(), "verified");
        assert_eq!(tracker.next_probe(), None);
        let view = tracker.view();
        assert_eq!(view["account"], "one");
        assert_eq!(view["item"], "A");
        assert_eq!(view["kind"], "photo");
    }

    #[test]
    fn every_context_change_drops_the_observation_and_its_replies() {
        type Change = fn(&mut Tracker);
        let changes: [(&str, Change); 6] = [
            ("load", |t| {
                t.load_started();
                t.load_succeeded(item("A"), String::new());
            }),
            ("route", |t| t.show(item("A"), String::new())),
            ("process", |t| {
                t.page_lost();
                t.load_succeeded(item("A"), String::new());
            }),
            ("library", |t| {
                let accounts = t.accounts.clone();
                t.set_library("other".into(), accounts);
            }),
            ("accounts", |t| {
                let library = t.library.clone();
                let mut accounts = t.accounts.clone();
                accounts.push(AccountOption {
                    id: "two".into(),
                    address: "two@example.com".into(),
                });
                t.set_library(library, accounts);
            }),
            ("refused", |t| {
                t.load_started();
                t.load_stopped();
            }),
        ];
        for (name, change) in changes {
            let mut tracker = open(item("A"));
            let stale = tracker.next_probe().unwrap();
            settle(&mut tracker);
            assert_eq!(tracker.code(), "verified", "{name}");
            change(&mut tracker);
            assert_eq!(tracker.code(), "checking", "{name}");
            tracker.probed(&stale, REPLY);
            tracker.probed(&stale, REPLY);
            assert_eq!(tracker.code(), "checking", "{name}");
            settle(&mut tracker);
            assert_eq!(tracker.code(), "verified", "{name}");
        }
    }

    #[test]
    fn an_unchanged_library_keeps_the_observation() {
        let mut tracker = open(item("A"));
        settle(&mut tracker);
        let (library, accounts) = (tracker.library.clone(), tracker.accounts.clone());
        assert!(!tracker.set_library(library, accounts));
        assert_eq!(tracker.code(), "verified");
    }

    #[test]
    fn gives_up_with_the_reason_it_saw() {
        for (reply, code) in [
            ("not a reply", "unsupported"),
            (
                r#"{"address":"one@example.com","item":"B","kind":null}"#,
                "unsupported",
            ),
            (
                r#"{"address":null,"item":"A","kind":null}"#,
                "account_unclear",
            ),
        ] {
            let mut tracker = open(item("A"));
            for _ in 0..ATTEMPTS {
                let ticket = tracker.next_probe().unwrap();
                tracker.probed(&ticket, reply);
                assert_eq!(tracker.code(), "checking");
            }
            assert_eq!(tracker.next_probe(), None);
            assert!(!tracker.probing());
            assert_eq!(tracker.code(), code);
        }
    }

    #[test]
    fn an_unclear_account_keeps_only_a_main_timeline_item() {
        let reply = r#"{"address":null,"item":"A","kind":null}"#;
        for (page, kept) in [
            (item("A"), json!("A")),
            (Page::Other { item: true }, Value::Null),
        ] {
            let mut tracker = open(page);
            while let Some(ticket) = tracker.next_probe() {
                tracker.probed(&ticket, reply);
            }
            assert_eq!(tracker.code(), "account_unclear");
            assert_eq!(tracker.view()["item"], kept);
        }
    }

    #[test]
    fn sign_in_ends_at_the_account_page() {
        let account = QUrl::from("https://myaccount.google.com/");
        let mut tracker = open(Page::SignIn);
        assert!(tracker.finishes_sign_in(&account));
        for address in [
            "https://myaccount.google.com.example/",
            "http://myaccount.google.com/",
            "https://myaccount.google.com:8443/",
            "https://user@myaccount.google.com/",
        ] {
            assert!(!tracker.finishes_sign_in(&QUrl::from(address)));
        }
        tracker.load_started();
        assert!(tracker.finishes_sign_in(&account));
        tracker.page_lost();
        assert!(!tracker.finishes_sign_in(&account));
        assert!(!open(Page::Timeline).finishes_sign_in(&account));
    }

    #[test]
    fn sign_in_and_failed_pages_are_never_probed() {
        let mut tracker = open(Page::SignIn);
        assert_eq!(tracker.code(), "signed_out");
        assert_eq!(tracker.next_probe(), None);
        tracker.page_lost();
        assert_eq!(tracker.code(), "load_failed");
        assert_eq!(tracker.next_probe(), None);
        tracker.load_started();
        tracker.load_stopped();
        assert_eq!(tracker.code(), "load_failed");
        let mut first = Tracker::default();
        first.load_started();
        first.load_stopped();
        assert_eq!(first.code(), "load_failed");
    }
}
