//! Tracks which account and item the Google Photos page shows.

use crate::{viewer_playback::Driver, webengine::BrowserHome};
use agr_domain::{
    browse::AccountOption,
    jobs::UpdateReason,
    update::{Stop, VerifiedItem, ViewerPort},
    viewer::{Finding, Kind, Page, Reply, assess, classify},
};
use agr_platform::app_log::{AppLog, Level};
use cxx_qt::CxxQtType;
use cxx_qt_lib::{QString, QUrl};
use serde_json::{Value, json};
use std::{cell::RefCell, path::PathBuf, pin::Pin, sync::Arc};

/// Attempts 250 ms apart, so a page has 15 seconds to show its item.
const ATTEMPTS: u32 = 60;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("keep_drawing.h");
        /// `window` is null or a live window on the main thread.
        #[namespace = "agr"]
        unsafe fn keep_drawing(window: *mut QObject);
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
        #[qinvokable]
        #[cxx_name = "startUpdate"]
        fn start_update(
            self: &ViewerController,
            observation: &QString,
            seconds: &QString,
            resume: &QString,
            limit: &QString,
            follow_up: &QString,
        );
        #[qinvokable]
        #[cxx_name = "controlUpdate"]
        fn control_update(self: &ViewerController, action: &QString);
        #[qinvokable]
        #[cxx_name = "attachPlayback"]
        fn attach_playback(self: Pin<&mut ViewerController>, visible: bool);
        #[qinvokable]
        #[cxx_name = "keepDrawing"]
        unsafe fn keep_drawing_window(self: &ViewerController, window: *mut QObject);
        #[qinvokable]
        #[cxx_name = "playbackCommand"]
        fn playback_command(self: Pin<&mut ViewerController>) -> QString;
        #[qinvokable]
        #[cxx_name = "playbackReply"]
        fn playback_reply(self: Pin<&mut ViewerController>, ticket: &QString, reply: &QString);
        #[qinvokable]
        #[cxx_name = "acceptPhotoDownload"]
        fn accept_photo_download(self: Pin<&mut ViewerController>, url: &QUrl) -> QString;
        #[qinvokable]
        #[cxx_name = "photoDownloadActive"]
        fn photo_download_active(self: &ViewerController) -> bool;
        #[qinvokable]
        #[cxx_name = "expectsPhotoDownload"]
        fn expects_photo_download(self: &ViewerController, url: &QUrl) -> bool;
        #[qinvokable]
        #[cxx_name = "awaitingDownloadNavigation"]
        fn awaiting_download_navigation(self: Pin<&mut ViewerController>) -> bool;
        #[qinvokable]
        #[cxx_name = "photoDownloadFinished"]
        fn photo_download_finished(self: Pin<&mut ViewerController>, succeeded: bool);
        #[qinvokable]
        #[cxx_name = "savedItemUrl"]
        fn saved_item_url(
            self: &ViewerController,
            current: &QUrl,
            account: &QString,
            item: &QString,
            ticket: &QString,
            reply: &QString,
        ) -> QString;

        /// Whether the page may navigate to this address.
        #[qinvokable]
        fn allows(self: &ViewerController, url: &QUrl) -> bool;
        /// Whether the account page marks the end of a sign-in.
        #[qinvokable]
        #[cxx_name = "finishesSignIn"]
        fn finishes_sign_in(self: &ViewerController, url: &QUrl) -> bool;
        #[qinvokable]
        #[cxx_name = "setLibrary"]
        fn set_library(self: Pin<&mut ViewerController>, library: &QString, accounts: &QString);
        #[qinvokable]
        #[cxx_name = "confirmAccount"]
        fn confirm_account(self: Pin<&mut ViewerController>, account: &QString, document: &QString);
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
    account_slot: Option<String>,
    library: String,
    accounts: Vec<AccountOption>,
    attempts: u32,
    last: Option<Reply>,
    /// An item page that answered without an account, kept until time runs out.
    unclear: Option<Reply>,
    finding: Option<Finding>,
    confirmation: Option<String>,
}

impl Tracker {
    /// Drops the observation. Replies issued before this are obsolete.
    fn advance(&mut self) {
        self.route += 1;
        self.attempts = 0;
        self.last = None;
        self.unclear = None;
        self.finding = None;
    }

    fn advance_document(&mut self) {
        self.document += 1;
        self.confirmation = None;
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

    fn load_succeeded(&mut self, page: Page, host: String, slot: Option<String>) {
        self.state = Document::Open;
        self.show(page, host, slot);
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

    fn show(&mut self, page: Page, host: String, slot: Option<String>) {
        self.page = page;
        self.host = host;
        if self.account_slot == slot {
            self.advance();
        } else {
            self.account_slot = slot;
            self.advance_document();
        }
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
        if self.unclear.is_some() {
            self.finding = Some(Finding::AccountUnclear);
        }
        None
    }

    fn probed(&mut self, ticket: &str, reply: &str) {
        if !self.probing() || ticket != self.ticket() {
            return;
        }
        let reply = Reply::parse(reply);
        if reply.as_ref().is_some_and(|reply| reply.account.is_some()) {
            self.confirmation = None;
        }
        let finding = reply
            .as_ref()
            .map(|reply| assess(&self.page, reply, &self.accounts));
        match finding {
            Some(Finding::AccountUnclear) => {
                // The account can appear after the item. Keep a settled item as a fallback.
                self.unclear = reply
                    .clone()
                    .filter(|reply| self.last.as_ref() == Some(reply));
                self.last = reply;
            }
            None | Some(Finding::Unsettled) => {
                self.last = None;
                self.unclear = None;
            }
            finding => {
                self.unclear = None;
                if self.last == reply {
                    self.finding = finding;
                }
                self.last = reply;
            }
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
                    view["kind"] = json!(kind_code(
                        self.unclear.as_ref().and_then(|reply| reply.kind)
                    ));
                    if let Some(account) = self.accounts.iter().find(|account| {
                        account.imported && Some(&account.id) == self.confirmation.as_ref()
                    }) {
                        view["confirmedAccount"] = json!(account.id);
                        view["confirmedAddress"] = json!(account.address);
                    }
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
                view["imported"] = json!(account.imported);
                view["item"] = json!(item);
                view["kind"] = json!(kind_code(*kind));
            }
            _ => {}
        }
        view["document"] = json!(self.document);
        view["route"] = json!(self.route);
        view
    }

    fn confirm_account(&mut self, account: &str, document: Option<u64>) -> bool {
        if document != Some(self.document)
            || self.code() != "account_unclear"
            || !matches!(self.page, Page::Item(_))
            || !self
                .accounts
                .iter()
                .any(|option| option.imported && option.id == account)
        {
            return false;
        }
        self.confirmation = Some(account.into());
        true
    }

    fn verified_playback(&self, value: &Value) -> Result<VerifiedItem, Stop> {
        if self.state != Document::Open || !matches!(self.page, Page::Item(_)) {
            let reason = if self.page == Page::SignIn {
                UpdateReason::SignedOut
            } else {
                UpdateReason::ViewerMoved
            };
            return Err(reason.into());
        }
        let parsed = Reply::parse(&value.to_string()).ok_or(UpdateReason::ViewerUnavailable)?;
        let (account, item, kind) = match assess(&self.page, &parsed, &self.accounts) {
            Finding::Verified {
                account,
                item,
                kind,
            } => (account.id, item, kind),
            Finding::AccountUnclear if parsed.item.is_some() && self.confirmation.is_some() => (
                self.confirmation
                    .clone()
                    .ok_or(UpdateReason::AccountUnclear)?,
                parsed.item.ok_or(UpdateReason::ViewerMoved)?,
                parsed.kind,
            ),
            Finding::AccountUnclear => return Err(UpdateReason::AccountUnclear.into()),
            Finding::AccountNotInLibrary { .. } => return Err(UpdateReason::ViewerAccount.into()),
            _ => return Err(UpdateReason::ViewerMoved.into()),
        };
        Ok(VerifiedItem {
            account_id: account,
            item_id: item,
            kind,
            document: self.document,
            route: self.route,
        })
    }

    fn update_request(&self, observation: &Value) -> Option<agr_domain::jobs::Request> {
        use agr_domain::{
            import::Account,
            jobs::{Payload, Request},
        };
        let current = self.view();
        for key in [
            "document",
            "route",
            "item",
            "kind",
            "account",
            "confirmedAccount",
        ] {
            if observation[key] != current[key] {
                return None;
            }
        }
        let start_item = current["item"].as_str()?.to_owned();
        let id = if current["state"] == "verified" {
            current["account"].as_str()?
        } else if current["state"] == "account_unclear" {
            current["confirmedAccount"].as_str()?
        } else {
            return None;
        };
        let account = self
            .accounts
            .iter()
            .find(|account| account.imported && account.id == id)?;
        Some(Request {
            id: agr_library::new_id().ok()?,
            account: Account::new(&account.address).ok()?,
            payload: Payload::Update {
                account_id: id.into(),
                start_item,
                follow_up: None,
            },
            limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
        })
    }
}

fn kind_code(kind: Option<Kind>) -> Option<&'static str> {
    kind.map(|kind| match kind {
        Kind::Photo => "photo",
        Kind::Video => "video",
    })
}

#[derive(Default)]
pub struct ViewerControllerRust {
    tracker: Tracker,
    playback: Driver,
    profile_failed: bool,
    logged: &'static str,
}

struct Shared {
    viewer: ViewerPort,
    downloads: PathBuf,
    profile: String,
    cache: String,
    log: Option<Arc<AppLog>>,
}

thread_local! {
    static SHARED: RefCell<Option<Shared>> = const { RefCell::new(None) };
}

/// Without a home the browser reports that it is unavailable.
pub fn connect(home: Option<&BrowserHome>, log: Option<Arc<AppLog>>, viewer: ViewerPort) {
    let paths = home.and_then(|home| {
        Some((
            home.profile.to_str()?.to_owned(),
            home.cache.to_str()?.to_owned(),
            home.downloads.clone(),
        ))
    });
    if paths.is_none()
        && let Some(log) = &log
    {
        log.record(Level::Warn, "viewer", "unavailable");
    }
    let shared = paths.map(|(profile, cache, downloads)| Shared {
        downloads,
        viewer,
        profile,
        cache,
        log,
    });
    SHARED.with(|held| held.replace(shared));
}

pub fn close_app() {
    SHARED.with(|held| {
        if let Some(shared) = held.borrow().as_ref() {
            shared.viewer.close_app();
        }
    });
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

fn download_origin(url: &QUrl) -> bool {
    url.scheme()
        .is_some_and(|scheme| scheme.to_string() == "https")
        && url.user_info_or_default().is_empty()
        && matches!(url.port_or(-1), -1 | 443)
        && matches!(
            url.host_or_default().to_string().as_str(),
            "photos.google.com"
                | "lh3.googleusercontent.com"
                | "photos.fife.usercontent.google.com"
        )
}

fn saved_address(current: &QUrl, item: &str) -> Option<String> {
    if matches!(page(current), Page::SignIn | Page::Outside) {
        return None;
    }
    let path = current.path().to_string();
    let prefix = account_slot(&path).map_or_else(String::new, |slot| format!("/u/{slot}"));
    let destination = format!("https://photos.google.com{prefix}/photo/{item}");
    matches!(page(&QUrl::from(destination.as_str())), Page::Item(id) if id == item)
        .then_some(destination)
}

fn account_slot(path: &str) -> Option<&str> {
    path.strip_prefix("/u/")
        .and_then(|rest| rest.split('/').next())
        .filter(|slot| !slot.is_empty() && slot.bytes().all(|byte| byte.is_ascii_digit()))
}

impl ffi::ViewerController {
    fn view(&self) -> QString {
        let mut view = if self.unavailable() {
            json!({"state": "unavailable", "host": ""})
        } else {
            self.tracker.view()
        };
        view["playbackNavigation"] = json!(self.playback.navigation_state());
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

    fn start_update(
        &self,
        observation: &QString,
        seconds: &QString,
        resume: &QString,
        limit: &QString,
        follow_up: &QString,
    ) {
        use crate::job_worker::Command;
        let resume = resume.to_string();
        if !self.unavailable()
            && self.playback.ready()
            && let Ok(observation) = serde_json::from_str(&observation.to_string())
            && let Some(mut request) = self.tracker.update_request(&observation)
            // A resumed session keeps the limits it was saved with.
            && let Ok(limit) = agr_domain::ai::call_limit(&limit.to_string())
            && let Ok(follow_up) = crate::job_controller::follow_up_limit(follow_up)
            && let Ok(seconds) = seconds.to_string().parse::<u32>()
            && seconds > 0
            && (resume.is_empty() && observation["kind"] == "photo" || !resume.is_empty())
        {
            request.limit = limit;
            request.payload = request.payload.with_follow_up(follow_up);
            crate::job_controller::send_update_command(Command::StartUpdate {
                request,
                seconds,
                resume: (!resume.is_empty()).then_some(resume),
            });
        }
    }

    fn control_update(&self, action: &QString) {
        use crate::job_worker::Command;
        let command = match action.to_string().as_str() {
            "pause" => Command::PauseUpdate,
            "resume" if self.playback.navigation_state().is_empty() => Command::ContinueUpdate,
            "stop" => Command::StopUpdate,
            _ => return,
        };
        crate::job_controller::send_update_command(command);
    }

    fn attach_playback(mut self: Pin<&mut Self>, visible: bool) {
        let navigation = self.playback.navigation_state();
        if visible && !self.unavailable() {
            let receiver =
                SHARED.with(|held| held.borrow().as_ref().map(|shared| shared.viewer.attach()));
            if let Some(receiver) = receiver {
                self.as_mut().rust_mut().playback.attach(receiver);
            }
        } else {
            self.as_mut().rust_mut().playback.detach();
        }
        if self.playback.navigation_state() != navigation {
            self.view_changed();
        }
    }

    unsafe fn keep_drawing_window(&self, window: *mut ffi::QObject) {
        // QML passes null or a live window, and calls on the main thread.
        unsafe { ffi::keep_drawing(window) };
    }

    fn playback_command(mut self: Pin<&mut Self>) -> QString {
        let navigation = self.playback.navigation_state();
        let mut state = self.as_mut().rust_mut();
        let command = if state.tracker.state == Document::Open && state.tracker.page == Page::SignIn
        {
            state.playback.signed_out();
            None
        } else {
            state.playback.command()
        };
        if state.playback.navigation_state() != navigation {
            self.as_mut().view_changed();
        }
        QString::from(
            command
                .map_or_else(String::new, |value| value.to_string())
                .as_str(),
        )
    }

    fn playback_reply(mut self: Pin<&mut Self>, ticket: &QString, reply: &QString) {
        let staging = SHARED.with(|held| {
            held.borrow()
                .as_ref()
                .map(|shared| shared.downloads.clone())
        });
        let mut state = self.as_mut().rust_mut();
        let state = &mut *state;
        let navigation = state.playback.navigation_state();
        state.playback.answer(
            &ticket.to_string(),
            &reply.to_string(),
            |value| state.tracker.verified_playback(value),
            staging.as_deref(),
        );
        if state.playback.navigation_state() != navigation {
            self.view_changed();
        }
    }

    fn accept_photo_download(mut self: Pin<&mut Self>, url: &QUrl) -> QString {
        if !download_origin(url) {
            return QString::default();
        }
        let directory = self
            .as_mut()
            .rust_mut()
            .playback
            .accept_download()
            .map(PathBuf::from);
        QString::from(
            directory
                .as_deref()
                .and_then(std::path::Path::to_str)
                .unwrap_or_default(),
        )
    }

    fn photo_download_active(&self) -> bool {
        self.playback.download_directory().is_some()
    }

    fn expects_photo_download(&self, url: &QUrl) -> bool {
        download_origin(url) && self.photo_download_active()
    }

    fn awaiting_download_navigation(mut self: Pin<&mut Self>) -> bool {
        self.as_mut()
            .rust_mut()
            .playback
            .awaiting_download_navigation()
    }

    fn photo_download_finished(mut self: Pin<&mut Self>, succeeded: bool) {
        self.as_mut()
            .rust_mut()
            .playback
            .download_finished(succeeded);
    }

    fn saved_item_url(
        &self,
        current: &QUrl,
        account: &QString,
        item: &QString,
        ticket: &QString,
        reply: &QString,
    ) -> QString {
        let tracker = &self.tracker;
        if tracker.state != Document::Open
            || ticket.to_string() != tracker.ticket()
            || page(current) != tracker.page
        {
            return QString::default();
        }
        let id = account.to_string();
        let Some(reply) = Reply::parse(&reply.to_string()).and_then(|reply| reply.account) else {
            return QString::default();
        };
        if !tracker.accounts.iter().any(|account| {
            account.id == id
                && agr_domain::import::Account::new(&account.address)
                    .is_ok_and(|account| account.key == reply.key)
        }) {
            return QString::default();
        }
        QString::from(
            saved_address(current, &item.to_string())
                .unwrap_or_default()
                .as_str(),
        )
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
                    imported: account["imported"].as_bool().unwrap_or_default(),
                    historical: false,
                })
            })
            .collect();
        let library = library.to_string();
        self.update(|tracker| tracker.set_library(library, accounts));
    }

    fn confirm_account(self: Pin<&mut Self>, account: &QString, document: &QString) {
        self.update(|tracker| {
            tracker.confirm_account(&account.to_string(), document.to_string().parse().ok())
        });
    }

    fn load_started(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().playback.invalidate();
        self.change(Tracker::load_started);
    }

    fn load_succeeded(mut self: Pin<&mut Self>, url: &QUrl) {
        let (page, host) = (page(url), url.host_or_default().to_string());
        let slot = account_slot(&url.path().to_string()).map(str::to_owned);
        self.as_mut().rust_mut().playback.loaded_document();
        self.change(|tracker| tracker.load_succeeded(page, host, slot));
    }

    fn load_stopped(self: Pin<&mut Self>) {
        self.change(Tracker::load_stopped);
    }

    fn page_lost(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().playback.invalidate();
        self.change(Tracker::page_lost);
    }

    fn route_changed(self: Pin<&mut Self>, url: &QUrl) {
        let (page, host) = (page(url), url.host_or_default().to_string());
        let slot = account_slot(&url.path().to_string()).map(str::to_owned);
        self.change(|tracker| tracker.show(page, host, slot));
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
                imported: true,
                historical: false,
            }],
        );
        tracker.load_started();
        tracker.load_succeeded(page, "photos.google.com".into(), None);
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
                t.load_succeeded(item("A"), String::new(), None);
            }),
            ("route", |t| t.show(item("A"), String::new(), None)),
            ("process", |t| {
                t.page_lost();
                t.load_succeeded(item("A"), String::new(), None);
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
                    imported: true,
                    historical: false,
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
    fn update_requires_a_current_observation_and_a_completed_import() {
        let mut tracker = open(item("A"));
        tracker.accounts[0].imported = false;
        settle(&mut tracker);
        let previous = tracker.view();
        assert!(tracker.update_request(&previous).is_none());

        let mut accounts = tracker.accounts.clone();
        accounts[0].imported = true;
        tracker.set_library(tracker.library.clone(), accounts);
        settle(&mut tracker);
        assert!(tracker.update_request(&previous).is_none());
        let proposed = tracker.view();
        assert!(tracker.update_request(&proposed).is_some());
        tracker.show(Page::Timeline, "photos.google.com".into(), None);
        assert!(tracker.update_request(&proposed).is_none());
    }

    #[test]
    fn confirmation_expires_on_load_and_yields_to_the_page_account() {
        let mut tracker = open(item("A"));
        let unclear = r#"{"address":null,"item":"A","kind":"photo"}"#;
        while let Some(ticket) = tracker.next_probe() {
            tracker.probed(&ticket, unclear);
        }
        let epoch = tracker.document;
        assert!(tracker.confirm_account("one", Some(epoch)));
        assert!(tracker.update_request(&tracker.view()).is_some());
        tracker.load_started();
        tracker.load_succeeded(item("A"), "photos.google.com".into(), None);
        while let Some(ticket) = tracker.next_probe() {
            tracker.probed(&ticket, unclear);
        }
        assert!(!tracker.confirm_account("one", Some(epoch)));
        assert!(tracker.confirm_account("one", Some(tracker.document)));
        tracker.show(item("B"), "photos.google.com".into(), None);
        for _ in 0..2 {
            let ticket = tracker.next_probe().unwrap();
            tracker.probed(
                &ticket,
                r#"{"address":"other@example.invalid","item":"B","kind":"photo"}"#,
            );
        }
        assert!(tracker.confirmation.is_none());
        assert_eq!(tracker.code(), "account_not_in_library");
        assert!(tracker.update_request(&tracker.view()).is_none());
    }

    #[test]
    fn account_confirmation_follows_only_the_confirmed_slot() {
        let mut tracker = open(item("A"));
        let show = |tracker: &mut Tracker, path: &str| {
            let url = QUrl::from(format!("https://photos.google.com{path}").as_str());
            let slot = account_slot(&url.path().to_string()).map(str::to_owned);
            tracker.show(page(&url), "photos.google.com".into(), slot);
            let Page::Item(item) = &tracker.page else {
                panic!("expected a photo route");
            };
            let reply = json!({"address": null, "item": item, "kind": "photo"});
            while let Some(ticket) = tracker.next_probe() {
                tracker.probed(&ticket, &reply.to_string());
            }
        };
        show(&mut tracker, "/u/1/photo/A");
        let epoch = tracker.document;
        assert!(tracker.confirm_account("one", Some(epoch)));
        show(&mut tracker, "/u/1/photo/B");
        assert_eq!(tracker.document, epoch);
        assert_eq!(tracker.view()["confirmedAccount"], "one");
        let verified = tracker
            .verified_playback(&json!({"address": null, "item": "B", "kind": "photo"}))
            .unwrap();
        assert_eq!(verified.account_id, "one");
        assert_eq!(verified.item_id, "B");
        assert_eq!(verified.document, epoch);
        show(&mut tracker, "/u/2/photo/B");
        assert_ne!(tracker.document, epoch);
        assert!(tracker.view()["confirmedAccount"].is_null());
        assert!(!tracker.confirm_account("one", Some(epoch)));
        assert_eq!(
            tracker.verified_playback(&json!({"address": null, "item": "B", "kind": "photo"})),
            Err(UpdateReason::AccountUnclear.into())
        );
    }

    #[test]
    fn saved_item_address_preserves_the_current_slot() {
        let current = QUrl::from("https://photos.google.com/u/1/photo/previous?hl=en");
        assert_eq!(
            saved_address(&current, "saved_A").as_deref(),
            Some("https://photos.google.com/u/1/photo/saved_A")
        );
        assert_eq!(saved_address(&current, "../saved"), None);
        assert_eq!(saved_address(&current, "saved?next=1"), None);
        assert_eq!(
            saved_address(&QUrl::from("https://accounts.google.com/"), "saved"),
            None
        );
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
