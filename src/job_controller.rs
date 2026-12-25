//! Turns QML calls into queue commands and queue updates into rows. It makes no
//! decision about jobs.

use crate::{
    browse_images, import_photos,
    job_worker::{Act, Command, DUPLICATE_PAGE, HISTORY_PAGE, ISSUE_PAGE, ItemRead, Update},
};
use agr_ai::{exchanges::figures::Conversion, preferences::RecentFolderChange};
use agr_domain::{
    ai,
    browse::{Duplicates, Position, ThumbnailRef},
    import::{Account, Interruption, Original},
    jobs::{
        Job, Kind, Notice, Payload, Reason, Request, Selection, Snapshot, State, UpdateCheckpoint,
        View,
    },
};
use agr_library::{self, ImportItem, IssueRow, Step, ViewerIssue};
use agr_workflows::statistics::{Speed, Statistics};
mod concepts;
mod presentation;
mod review;
use presentation::{job_row, names, trouble_row, view_row};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char, c_void},
    path::{Path, PathBuf},
    pin::Pin,
    sync::mpsc::Sender,
};

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        /// Every view is a JSON document.
        #[qobject]
        #[qml_element]
        #[qproperty(QString, queue, READ = queue, NOTIFY = queue_changed)]
        #[qproperty(QString, active, READ = active, NOTIFY = active_changed)]
        #[qproperty(QString, history, READ = history, NOTIFY = history_changed)]
        #[qproperty(QString, opened, READ = opened, NOTIFY = opened_changed)]
        #[qproperty(QString, statistics, READ = statistics, NOTIFY = statistics_changed)]
        #[qproperty(QString, importItem, READ = import_item, NOTIFY = import_item_changed)]
        #[qproperty(QString, updateHistory, READ = update_history, NOTIFY = update_history_changed)]
        #[qproperty(QString, slideshow, READ = slideshow, NOTIFY = slideshow_changed)]
        #[qproperty(QString, openedUpdate, READ = opened_update, NOTIFY = opened_update_changed)]
        #[qproperty(QString, issues, READ = issues, NOTIFY = issues_changed)]
        #[qproperty(QString, duplicates, READ = duplicates, NOTIFY = duplicates_changed)]
        #[qproperty(QString, setup, READ = setup, NOTIFY = setup_changed)]
        #[qproperty(QString, analysisHistory, READ = analysis_history, NOTIFY = analysis_history_changed)]
        #[qproperty(QString, conceptsHistory, READ = concepts_history, NOTIFY = concepts_history_changed)]
        #[qproperty(QString, conceptsSetup, READ = concepts_setup, NOTIFY = concepts_setup_changed)]
        #[qproperty(QString, reviewHistory, READ = review_history, NOTIFY = review_history_changed)]
        #[qproperty(QString, reviewSetup, READ = review_setup, NOTIFY = review_setup_changed)]
        #[qproperty(QString, reviewChanges, READ = review_changes, NOTIFY = review_changes_changed)]
        #[qproperty(QString, analysisSetup, READ = analysis_setup, NOTIFY = analysis_setup_changed)]
        #[qproperty(QString, indexHistory, READ = index_history, NOTIFY = index_history_changed)]
        #[qproperty(QString, indexSetup, READ = index_setup, NOTIFY = index_setup_changed)]
        type JobController = super::JobControllerRust;

        fn index_history(self: &JobController) -> QString;
        fn index_setup(self: &JobController) -> QString;
        #[qinvokable]
        #[cxx_name = "estimateIndex"]
        fn estimate_index(self: Pin<&mut JobController>, account: &QString);
        #[qinvokable]
        #[cxx_name = "startIndex"]
        fn start_index(self: Pin<&mut JobController>, account: &QString);
        #[qinvokable]
        #[cxx_name = "moreIndexHistory"]
        fn more_index_history(self: &JobController);
        #[qsignal]
        #[cxx_name = "indexHistoryChanged"]
        fn index_history_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "indexSetupChanged"]
        fn index_setup_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "startedIndex"]
        fn started_index(self: Pin<&mut JobController>, id: QString);

        fn analysis_history(self: &JobController) -> QString;
        fn analysis_setup(self: &JobController) -> QString;
        fn concepts_history(self: &JobController) -> QString;
        fn concepts_setup(self: &JobController) -> QString;
        #[qinvokable]
        #[cxx_name = "estimateConcepts"]
        fn estimate_concepts(self: Pin<&mut JobController>);
        #[qinvokable]
        #[cxx_name = "startConcepts"]
        fn start_concepts(self: Pin<&mut JobController>, all: bool, limit: &QString);
        #[qinvokable]
        #[cxx_name = "moreConceptsHistory"]
        fn more_concepts_history(self: &JobController);
        #[qsignal]
        #[cxx_name = "conceptsHistoryChanged"]
        fn concepts_history_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "conceptsSetupChanged"]
        fn concepts_setup_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "startedConcepts"]
        fn started_concepts(self: Pin<&mut JobController>, id: QString);
        fn review_history(self: &JobController) -> QString;
        fn review_setup(self: &JobController) -> QString;
        fn review_changes(self: &JobController) -> QString;
        /// `scope` is `{all, account, from, to}`, or `{items}` for exact items.
        #[qinvokable]
        #[cxx_name = "estimateReview"]
        fn estimate_review(self: Pin<&mut JobController>, scope: &QString);
        #[qinvokable]
        #[cxx_name = "startReview"]
        fn start_review(self: Pin<&mut JobController>, scope: &QString, limit: &QString);
        #[qinvokable]
        #[cxx_name = "moreReviewHistory"]
        fn more_review_history(self: &JobController);
        #[qinvokable]
        #[cxx_name = "openReviewChanges"]
        fn open_review_changes(self: Pin<&mut JobController>, job: &QString, kind: &QString);
        #[qinvokable]
        #[cxx_name = "moreReviewChanges"]
        fn more_review_changes(self: Pin<&mut JobController>);
        #[qinvokable]
        #[cxx_name = "showReviewChange"]
        fn show_review_change(self: Pin<&mut JobController>, id: &QString);
        /// An empty `change` undoes the whole review.
        #[qinvokable]
        #[cxx_name = "undoReview"]
        fn undo_review(self: Pin<&mut JobController>, job: &QString, change: &QString);
        #[qsignal]
        #[cxx_name = "reviewHistoryChanged"]
        fn review_history_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "reviewSetupChanged"]
        fn review_setup_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "reviewChangesChanged"]
        fn review_changes_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "startedReview"]
        fn started_review(self: Pin<&mut JobController>, id: QString);
        #[qinvokable]
        #[cxx_name = "estimateAnalysis"]
        fn estimate_analysis(self: Pin<&mut JobController>, account: &QString);
        #[qinvokable]
        #[cxx_name = "startAnalysis"]
        fn start_analysis(
            self: Pin<&mut JobController>,
            account: &QString,
            all: bool,
            limit: &QString,
            follow_up: &QString,
        );
        #[qinvokable]
        #[cxx_name = "moreAnalysisHistory"]
        fn more_analysis_history(self: &JobController);
        #[qsignal]
        #[cxx_name = "analysisHistoryChanged"]
        fn analysis_history_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "analysisSetupChanged"]
        fn analysis_setup_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "startedAnalysis"]
        fn started_analysis(self: Pin<&mut JobController>, id: QString);

        fn queue(self: &JobController) -> QString;
        fn active(self: &JobController) -> QString;
        fn history(self: &JobController) -> QString;
        fn opened(self: &JobController) -> QString;
        fn statistics(self: &JobController) -> QString;
        fn import_item(self: &JobController) -> QString;
        fn update_history(self: &JobController) -> QString;
        fn opened_update(self: &JobController) -> QString;
        fn slideshow(self: &JobController) -> QString;
        fn issues(self: &JobController) -> QString;
        fn duplicates(self: &JobController) -> QString;
        fn setup(self: &JobController) -> QString;

        #[qinvokable]
        fn attach(self: Pin<&mut JobController>);
        #[qinvokable]
        fn close(self: Pin<&mut JobController>);
        #[qinvokable]
        #[cxx_name = "validAccount"]
        fn valid_account(self: &JobController, address: &QString) -> bool;
        /// Check the export that an open panel returned for a new import.
        #[qinvokable]
        #[cxx_name = "chooseExport"]
        fn choose_export(self: Pin<&mut JobController>, paths: &QString);
        #[qinvokable]
        #[cxx_name = "removeRecentAccount"]
        fn remove_recent_account(self: Pin<&mut JobController>, address: &QString);
        #[qinvokable]
        #[cxx_name = "removeRecentFolder"]
        fn remove_recent_folder(self: Pin<&mut JobController>, path: &QString);
        #[qinvokable]
        #[cxx_name = "refreshRecentFolders"]
        fn refresh_recent_folders(self: Pin<&mut JobController>);
        /// Check it for a stopped job, then store it on that job.
        #[qinvokable]
        #[cxx_name = "replaceExport"]
        fn replace_export(
            self: Pin<&mut JobController>,
            id: &QString,
            generation: i32,
            paths: &QString,
        );
        #[qinvokable]
        fn start(
            self: Pin<&mut JobController>,
            address: &QString,
            limit: &QString,
            reimport: bool,
            follow_up: &QString,
        );
        /// Change a queued or stopped job's call limit.
        #[qinvokable]
        #[cxx_name = "setLimit"]
        fn set_limit(self: Pin<&mut JobController>, id: &QString, generation: i32, limit: &QString);
        #[qinvokable]
        fn stop(self: Pin<&mut JobController>, id: &QString, generation: i32);
        #[qinvokable]
        fn resume(self: Pin<&mut JobController>, id: &QString, generation: i32);
        #[qinvokable]
        #[cxx_name = "continueWithoutCapturePlaces"]
        fn continue_without_capture_places(
            self: Pin<&mut JobController>,
            id: &QString,
            generation: i32,
        );

        #[qinvokable]
        #[cxx_name = "geoapifyUsage"]
        fn geoapify_usage(self: &JobController) -> QString;
        #[qinvokable]
        #[cxx_name = "refreshPlaceJobs"]
        fn refresh_place_jobs(self: &JobController);
        #[qinvokable]
        fn cancel(self: Pin<&mut JobController>, id: &QString, generation: i32);
        #[qinvokable]
        fn open(self: Pin<&mut JobController>, id: &QString);
        #[qinvokable]
        #[cxx_name = "openUpdate"]
        fn open_update(self: Pin<&mut JobController>, id: &QString);
        #[qinvokable]
        #[cxx_name = "moreUpdateHistory"]
        fn more_update_history(self: Pin<&mut JobController>);
        #[qinvokable]
        #[cxx_name = "moreUpdateCopies"]
        fn more_update_copies(self: &JobController, likely: bool);
        #[qinvokable]
        #[cxx_name = "moreViewerIssues"]
        fn more_viewer_issues(self: &JobController, failed: bool);
        /// The card now shows the latest activity, so its preview must stay.
        #[qinvokable]
        #[cxx_name = "holdRecentActivity"]
        fn hold_recent_activity(self: Pin<&mut JobController>);
        /// Show an item in Activity Details: `open` with the item's text ID,
        /// `previous`, `next` or `latest`.
        #[qinvokable]
        #[cxx_name = "showImportItem"]
        fn show_import_item(self: Pin<&mut JobController>, step: &QString, id: &QString);
        /// Stay on the current item when newer ones arrive.
        #[qinvokable]
        #[cxx_name = "pauseImportItem"]
        fn pause_import_item(self: Pin<&mut JobController>);
        /// Load the shown photo from its export. `side` is the longest side in
        /// pixels, or 0 for actual size. Without `originals`, the size is
        /// limited to what Describe uses.
        #[qinvokable]
        #[cxx_name = "loadImportPhoto"]
        fn load_import_photo(self: Pin<&mut JobController>, side: i32, originals: bool);
        #[qinvokable]
        #[cxx_name = "closeImportItem"]
        fn close_import_item(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "importItemChanged"]
        fn import_item_changed(self: Pin<&mut JobController>);
        /// Refresh the open import's figures.
        #[qinvokable]
        #[cxx_name = "loadStatistics"]
        fn load_statistics(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "statisticsChanged"]
        fn statistics_changed(self: Pin<&mut JobController>);
        #[qinvokable]
        #[cxx_name = "refreshReports"]
        fn refresh_reports(self: Pin<&mut JobController>);
        #[qinvokable]
        #[cxx_name = "moreHistory"]
        fn more_history(self: Pin<&mut JobController>);
        #[qinvokable]
        #[cxx_name = "deleteImportHistory"]
        fn delete_import_history(self: &JobController, id: &QString);
        #[qinvokable]
        #[cxx_name = "moreIssues"]
        fn more_issues(self: Pin<&mut JobController>, failed: bool);

        #[qinvokable]
        #[cxx_name = "moreDuplicates"]
        fn more_duplicates(self: Pin<&mut JobController>);
        #[qinvokable]
        fn upgrade(self: Pin<&mut JobController>, paths: &QString);

        #[qsignal]
        #[cxx_name = "queueChanged"]
        fn queue_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "activeChanged"]
        fn active_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "historyChanged"]
        fn history_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "importHistoryDeleted"]
        fn import_history_deleted(self: Pin<&mut JobController>, id: QString);
        #[qsignal]
        #[cxx_name = "openedChanged"]
        fn opened_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "updateHistoryChanged"]
        fn update_history_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "slideshowChanged"]
        fn slideshow_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "openedUpdateChanged"]
        fn opened_update_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "issuesChanged"]
        fn issues_changed(self: Pin<&mut JobController>);

        #[qsignal]
        #[cxx_name = "duplicatesChanged"]
        fn duplicates_changed(self: Pin<&mut JobController>);
        #[qsignal]
        #[cxx_name = "setupChanged"]
        fn setup_changed(self: Pin<&mut JobController>);
        /// A committed change to one job.
        #[qsignal]
        #[cxx_name = "jobChanged"]
        fn job_changed(self: Pin<&mut JobController>, job: QString);
        #[qsignal]
        fn started(self: Pin<&mut JobController>, id: QString);
        #[qsignal]
        #[cxx_name = "startedUpdate"]
        fn started_update(self: Pin<&mut JobController>, id: QString);
        /// A command did nothing, or its result is unknown.
        #[qsignal]
        fn refused(self: Pin<&mut JobController>, code: QString);

        /// The system open panel. It holds no state, because its event loop can
        /// deliver updates to the job controller while it is open.
        #[qobject]
        #[qml_element]
        type OpenPanel = super::OpenPanelRust;

        /// Returns a JSON list of paths, which is empty after Cancel.
        #[qinvokable]
        fn choose(self: &OpenPanel, one_file: bool, message: &QString, prompt: &QString)
        -> QString;

        /// Returns a JSON list with at most one folder.
        #[qinvokable]
        #[cxx_name = "chooseFolder"]
        fn choose_folder(self: &OpenPanel, message: &QString, prompt: &QString) -> QString;
    }

    impl cxx_qt::Threading for JobController {}
}

unsafe extern "C" {
    fn open_panel_choose(
        one_file: bool,
        one_folder: bool,
        message: *const c_char,
        prompt: *const c_char,
        context: *mut c_void,
        accept: unsafe extern "C" fn(*mut c_void, *const c_char),
    );
}

#[derive(Default)]
pub struct OpenPanelRust;

impl ffi::OpenPanel {
    fn choose(&self, one_file: bool, message: &QString, prompt: &QString) -> QString {
        open_panel(one_file, false, message, prompt)
    }

    fn choose_folder(&self, message: &QString, prompt: &QString) -> QString {
        open_panel(false, true, message, prompt)
    }
}

fn open_panel(one_file: bool, one_folder: bool, message: &QString, prompt: &QString) -> QString {
    unsafe extern "C" fn accept(context: *mut c_void, path: *const c_char) {
        // The panel calls back before `open_panel_choose` returns, with the
        // vector below and a valid string.
        let (paths, path) = unsafe { (&mut *context.cast::<Vec<String>>(), CStr::from_ptr(path)) };
        paths.push(path.to_string_lossy().into_owned());
    }
    let mut paths: Vec<String> = vec![];
    let text = |value: &QString| CString::new(value.to_string()).unwrap_or_default();
    let (message, prompt) = (text(message), text(prompt));
    unsafe {
        open_panel_choose(
            one_file,
            one_folder,
            message.as_ptr(),
            prompt.as_ptr(),
            (&raw mut paths).cast(),
            accept,
        );
    }
    QString::from(json!(paths).to_string().as_str())
}

#[derive(Default)]
struct Issues {
    rows: Vec<IssueRow>,
    more: bool,
    loading: bool,
    error: bool,
    analysis_total: Option<u64>,
    requested_total: Option<u64>,
}

#[derive(Default)]
struct ViewerIssues {
    pages: [Vec<ViewerIssue>; 2],
    more: [bool; 2],
    images: u64,
}

impl Drop for ViewerIssues {
    fn drop(&mut self) {
        if self.images != 0 {
            browse_images::release(self.images);
        }
    }
}

impl ViewerIssues {
    fn json(&self, failed: bool) -> Value {
        let index = usize::from(failed);
        json!({"more": self.more[index], "rows": self.pages[index].iter().map(|issue| json!({
            "id": issue.key, "code": issue.code, "kind": issue.item.kind, "title": issue.item.title,
            "instant": issue.item.position.instant_ms, "localTime": issue.item.local_time,
            "image": browse_images::source(self.images, issue.item.thumbnail.as_ref()),
        })).collect::<Vec<_>>()})
    }

    fn show(
        &mut self,
        index: usize,
        root: &Path,
        after: Option<(i64, String)>,
        rows: Vec<ViewerIssue>,
    ) -> bool {
        let page = &mut self.pages[index];
        if let Some((position, key)) = &after
            && page
                .last()
                .is_none_or(|row| row.position != *position || &row.key != key)
        {
            return false;
        }
        self.more[index] = rows.len() == ISSUE_PAGE;
        if after.is_none() {
            *page = rows;
        } else {
            page.extend(rows);
        }
        if self.images == 0 {
            self.images = browse_images::next_epoch();
        }
        browse_images::register(
            self.images,
            Some(root),
            self.pages
                .iter()
                .flatten()
                .filter_map(|issue| issue.item.thumbnail.as_ref()),
        );
        true
    }
}

/// The copies that the open import found in other accounts.
#[derive(Default)]
struct Copies {
    /// The loaded pages, with the totals of the newest one.
    page: Option<Duplicates>,
    more: bool,
    images: u64,
}

impl Copies {
    fn last(&self) -> Option<&Position> {
        Some(&self.page.as_ref()?.rows.last()?.row.position)
    }
}

/// What an export check was for.
struct Target {
    id: String,
    generation: u64,
}

#[derive(Default)]
pub struct JobControllerRust {
    sender: Option<Sender<Command>>,
    epoch: u64,
    library_id: String,
    state: &'static str,
    upgrade_error: &'static str,
    snapshot: Snapshot,
    history: Vec<Job>,
    more_history: bool,
    import_accounts: Vec<String>,
    recent_accounts_pending: bool,
    recent_accounts_error: bool,
    recent_folders: Vec<String>,
    recent_folders_pending: usize,
    recent_folders_error: bool,
    slideshow: (&'static str, u32),
    active_update: Option<Job>,
    update_history: Vec<Job>,
    more_update_history: bool,
    index_history: Vec<Job>,
    more_index_history: bool,
    index_estimate: Value,
    index_request: u64,
    index_pending: Option<(String, Option<String>)>,
    analysis_history: Vec<Job>,
    more_analysis_history: bool,
    analysis_estimate: Value,
    analysis_estimate_failed: bool,
    analysis_account: String,
    analysis_request: u64,
    analysis_pending: Option<AnalysisStart>,
    review: review::Review,
    concepts: concepts::Concepts,
    open_id: String,
    open: Option<View>,
    import_activity: RecentImport,
    activity_request: u64,
    activity_pending: bool,
    activity_dirty: bool,
    item: ItemView,
    statistics: Option<Statistics>,
    statistics_request: u64,
    statistics_pending: bool,
    statistics_dirty: bool,
    update_open_id: String,
    update_open: Option<View>,
    update_copies: [Copies; 2],
    update_copies_request: u64,
    viewer_issues: ViewerIssues,
    viewer_issues_request: u64,
    issues_request: u64,
    failed: Issues,
    notices: Issues,
    copies: Copies,
    copies_request: u64,
    /// The setup's checked export.
    selection: Option<Selection>,
    selection_error: Option<Interruption>,
    checking: bool,
    /// Why the export chosen for the open job was not stored.
    replace_error: Option<Interruption>,
    request: u64,
    checked_paths: Vec<String>,
    remember_folder: bool,
    replacing: Option<Target>,
    /// Sent but not confirmed. Repeating it finds the job it may have created.
    pending: Option<Request>,
}

#[derive(Default)]
struct RecentImport {
    data: agr_library::ImportActivity,
    /// The preview the card shows, which can be older than `data`.
    held: Option<ThumbnailRef>,
    images: u64,
}

impl Drop for RecentImport {
    fn drop(&mut self) {
        if self.images != 0 {
            browse_images::release(self.images);
        }
    }
}

impl RecentImport {
    fn show(&mut self, root: &Path, data: agr_library::ImportActivity) {
        if self.images == 0 {
            self.images = browse_images::next_epoch();
        }
        browse_images::register(
            self.images,
            Some(root),
            data.photo
                .iter()
                .filter_map(|row| row.thumbnail.as_ref())
                .chain(&self.held),
        );
        self.data = data;
    }

    /// Keep the current preview loadable while newer results arrive.
    fn hold(&mut self) {
        self.held = self
            .data
            .photo
            .as_ref()
            .and_then(|row| row.thumbnail.clone());
    }

    fn json(&self) -> Value {
        activity_json(&self.data, self.images)
    }
}

fn activity_json(data: &agr_library::ImportActivity, images: u64) -> Value {
    json!({
        "photo": data.photo.as_ref().map(|row| json!({
            "id": row.position.id, "kind": row.kind, "instant": row.position.instant_ms,
            "localTime": row.local_time, "image": browse_images::source(images, row.thumbnail.as_ref()),
        })),
        "text": data.text.as_ref().map(|text| json!({
            "id": text.id, "title": text.title, "description": text.description,
        })),
    })
}

/// The longest side the graphics card can show.
const TEXTURE_SIDE: usize = 16_384;

/// The photo of the shown item, once it is read from the export.
#[derive(Default)]
struct ShownPhoto {
    of: Option<Original>,
    originals: bool,
    /// The largest side asked for. A failed photo is not read again.
    asked: usize,
    image: Option<import_photos::Image>,
    /// Actual size: the longest side of the photo, or its limit.
    actual: usize,
    ticket: u64,
}

impl ShownPhoto {
    /// Forget the photo and any reply on its way.
    fn reset(&mut self, of: Option<Original>) {
        *self = Self {
            of,
            ticket: self.ticket + 1,
            ..Self::default()
        };
    }

    /// The side to render, or `None` if a larger or equal one is on its way.
    fn want(&mut self, side: usize, originals: bool, longest: usize) -> Option<usize> {
        let original = self.of.clone()?;
        if self.originals != originals {
            self.reset(Some(original));
            self.originals = originals;
        }
        let limit = if originals {
            TEXTURE_SIDE
        } else {
            agr_domain::media::DESCRIBE_SIDE
        };
        self.actual = longest.min(limit);
        let side = if side == 0 {
            self.actual
        } else {
            side.min(self.actual)
        };
        if side <= self.asked {
            return None;
        }
        self.asked = side;
        self.ticket += 1;
        Some(side)
    }

    fn json(&self) -> Value {
        let Some(image) = &self.image else {
            return Value::Null;
        };
        let [width, height] = image.dimensions;
        // Scale the rendered size up to the photo's own.
        let scale = self.actual as f64 / width.max(height).max(1) as f64;
        json!({
            "source": image.source(),
            "width": (width as f64 * scale).round(), "height": (height as f64 * scale).round(),
        })
    }
}

/// What Activity Details shows. It has its own place in the import, apart from
/// Recent Activity.
#[derive(Default)]
struct ItemView {
    open: bool,
    /// Move on when a newer item arrives.
    following: bool,
    /// The first read decides whether to follow.
    opening: bool,
    /// The item that was asked for by name.
    asked: Option<String>,
    shown: Option<Box<ItemRead>>,
    /// The open library's private folder.
    root: PathBuf,
    photo: ShownPhoto,
    loader: Option<import_photos::Loader>,
    images: u64,
    request: u64,
    pending: bool,
    dirty: bool,
}

impl Drop for ItemView {
    fn drop(&mut self) {
        if self.images != 0 {
            browse_images::release(self.images);
        }
    }
}

impl ItemView {
    /// The saved description that names the shown item.
    fn text(&self) -> Option<&str> {
        let text = self.shown.as_ref()?.item.activity.text.as_ref()?;
        Some(&text.id)
    }

    /// Forget the shown item and any reply on its way.
    fn clear(&mut self) {
        self.shown = None;
        self.photo.reset(None);
        if let Some(loader) = &self.loader {
            loader.clear();
        }
        self.drop_reply();
        self.following = true;
        self.opening = false;
        self.asked = None;
    }

    fn drop_reply(&mut self) {
        self.request += 1;
        self.pending = false;
        self.dirty = false;
    }

    /// What to read when the import has moved on.
    fn refresh(&self) -> Option<Step> {
        match (self.following, self.text()) {
            (false, Some(id)) => {
                let last = self.shown.as_ref().is_some_and(|read| !read.item.next);
                last.then(|| Step::At(id.to_owned()))
            }
            _ => Some(Step::Latest),
        }
    }

    fn show(&mut self, root: &Path, read: Box<ItemRead>) {
        let text = |read: &ItemRead| {
            let text = read.item.activity.text.as_ref();
            text.map(|text| text.id.clone())
        };
        let gone = self.asked.take().is_some_and(|id| text(&read) != Some(id));
        if gone || self.opening {
            // The newest item takes the place of a removed one.
            self.following = gone || !read.item.next;
            self.opening = false;
        }
        if self.images == 0 {
            self.images = browse_images::next_epoch();
        }
        let photo = read.item.activity.photo.as_ref();
        browse_images::register(
            self.images,
            Some(root),
            photo.and_then(|row| row.thumbnail.as_ref()).into_iter(),
        );
        if text(&read).is_none() {
            self.following = true;
        }
        if self.photo.of != read.item.original {
            self.photo.reset(read.item.original.clone());
            if let Some(loader) = &self.loader {
                loader.clear();
            }
        }
        self.root = root.to_owned();
        self.shown = Some(read);
    }

    fn json(&self) -> Value {
        let Some(read) = &self.shown else {
            return json!({"following": self.following, "previous": false, "next": false});
        };
        let ImportItem {
            activity,
            details,
            origin,
            previous,
            next,
            original: _,
        } = &read.item;
        let mut value = activity_json(activity, self.images);
        value["following"] = json!(self.following);
        value["original"] = self.photo.json();
        value["previous"] = json!(previous);
        value["next"] = json!(next);
        value["details"] = details.as_ref().map_or(Value::Null, |details| {
            crate::browse_controller::details_json(details, &[], self.images)
        });
        value["origin"] = json!(origin.as_ref().map(|origin| json!({
            "created": origin.created_ms, "model": origin.model,
            "backend": ai::Kind::parse(&origin.backend).map_or(origin.backend.as_str(), |kind| kind.spec().label),
        })));
        value["requests"] = json!(read.requests.as_ref().map(|requests| json!({
            "count": requests.count, "responseTime": requests.response_ms,
            "conversion": requests.conversion.map(|conversion| match conversion {
                Conversion::NotNeeded => json!({"needed": false}),
                Conversion::Took(time) => json!({"needed": true, "time": time.as_secs_f64() * 1000.0}),
            }),
            "effort": requests.effort, "size": requests.dimensions,
            "inputTokens": requests.input_tokens, "outputTokens": requests.output_tokens,
            "promptBytes": requests.prompt_bytes, "imageBytes": requests.image_bytes,
            "outputBytes": requests.output_bytes,
        })));
        value
    }
}

fn accept_checkpoint(job: &mut Job, checkpoint: &UpdateCheckpoint) -> bool {
    if job.state != State::Running
        || job
            .checkpoint
            .as_ref()
            .is_some_and(|saved| saved.step >= checkpoint.step)
    {
        return false;
    }
    job.checkpoint = Some(Box::new(checkpoint.clone()));
    true
}

fn retain_update_checkpoint(incoming: &mut Job, shown: &Job) {
    if incoming.id == shown.id
        && incoming.generation == shown.generation
        && let Some(checkpoint) = &shown.checkpoint
    {
        accept_checkpoint(incoming, checkpoint);
    }
}

fn stale_job(incoming: &Job, shown: &Job) -> bool {
    incoming.generation < shown.generation
        || (incoming.generation == shown.generation
            && incoming.state == State::Running
            && (matches!(
                shown.state,
                State::Done | State::Canceled | State::Failed | State::Stopped
            ) || incoming.progress.map_or(0, |progress| progress.cursor)
                < shown.progress.map_or(0, |progress| progress.cursor)
                || incoming.calls.described < shown.calls.described
                || incoming.calls.used < shown.calls.used
                || incoming.calls.failed < shown.calls.failed))
}

impl JobControllerRust {
    fn clear_activity(&mut self) {
        self.import_activity = RecentImport::default();
        self.activity_request += 1;
        self.activity_pending = false;
        self.activity_dirty = false;
        self.item.clear();
        self.statistics = None;
        self.statistics_request += 1;
        self.statistics_pending = false;
        self.statistics_dirty = false;
    }
}

struct AnalysisStart {
    id: String,
    account: String,
    all: bool,
    limit: u32,
    follow_up: Option<u32>,
}

/// The limit of the job to add, or none when the option is off.
pub fn follow_up_limit(text: &QString) -> Result<Option<u32>, ai::CallLimitError> {
    (!text.is_empty())
        .then(|| ai::call_limit(&text.to_string()))
        .transpose()
}

thread_local! {
    static WORKER: RefCell<Option<Sender<Command>>> = const { RefCell::new(None) };
}

/// Where a controller that attaches on this thread sends its commands.
pub fn connect(commands: Option<Sender<Command>>) {
    WORKER.with(|worker| worker.replace(commands));
}

pub(crate) fn send_update_command(command: Command) {
    WORKER.with(|worker| {
        if let Some(sender) = worker.borrow().as_ref() {
            let _ = sender.send(command);
        }
    });
}

fn text(value: &Value) -> QString {
    QString::from(value.to_string().as_str())
}

fn copies_json(copies: &Copies) -> Value {
    let page = copies.page.as_ref();
    let rows = page.map_or(&[][..], |page| &page.rows);
    json!({
        "ready": page.is_some(), "total": page.map_or(0, |page| page.total),
        "otherAccounts": page.map_or(0, |page| page.other_accounts), "more": copies.more,
        "rows": rows.iter().map(|item| json!({
            "id": item.row.position.id, "kind": item.row.kind, "title": item.row.title, "instant": item.row.position.instant_ms,
            "localTime": item.row.local_time, "image": browse_images::source(copies.images, item.row.thumbnail.as_ref()),
            "accounts": item.row.accounts.iter().map(|account| &account.address).collect::<Vec<_>>(), "differs": item.differs,
        })).collect::<Vec<_>>(),
    })
}

fn paths(list: &QString) -> Vec<String> {
    serde_json::from_str::<Value>(&list.to_string())
        .ok()
        .and_then(|list| {
            list.as_array()?
                .iter()
                .map(|path| path.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

impl JobControllerRust {
    fn clear_copies(&mut self) {
        self.copies = Copies::default();
    }
}

impl Drop for Copies {
    fn drop(&mut self) {
        if self.images != 0 {
            browse_images::release(self.images);
        }
    }
}

impl Copies {
    fn show(&mut self, root: &Path, page: Option<Duplicates>, first: bool) {
        let copies = self;
        let full = page
            .as_ref()
            .is_some_and(|page| page.rows.len() == DUPLICATE_PAGE);
        let previous_len = copies.page.as_ref().map_or(0, |page| page.rows.len());
        match (&mut copies.page, page) {
            (Some(shown), Some(page)) if !first => {
                shown.total = page.total;
                shown.other_accounts = page.other_accounts;
                // A repeated request can return a page already shown.
                for item in page.rows {
                    let id = &item.row.position.id;
                    if shown.rows.iter().all(|row| row.row.position.id != *id) {
                        shown.rows.push(item);
                    }
                }
            }
            (shown, page) => *shown = page,
        }
        copies.more = full
            && copies.page.as_ref().is_some_and(|page| {
                (first || page.rows.len() > previous_len) && (page.rows.len() as u64) < page.total
            });
        if copies.images == 0 {
            copies.images = browse_images::next_epoch();
        }
        browse_images::register(
            copies.images,
            Some(root),
            copies
                .page
                .iter()
                .flat_map(|page| &page.rows)
                .filter_map(|item| item.row.thumbnail.as_ref()),
        );
    }
}

impl ffi::JobController {
    fn queue(&self) -> QString {
        text(&json!({ "state": self.rust().state, "upgradeError": self.upgrade_error }))
    }

    fn active(&self) -> QString {
        text(&json!({
            "jobs": self.snapshot.jobs.iter().map(view_row).collect::<Vec<_>>(),
            "problems": self.snapshot.troubles.iter().map(trouble_row).collect::<Vec<_>>(),
        }))
    }

    fn history(&self) -> QString {
        text(&json!({
            "rows": self.rust().history.iter().map(job_row).collect::<Vec<_>>(),
            "more": self.more_history,
        }))
    }

    fn opened(&self) -> QString {
        text(&json!({
            "id": self.open_id,
            "job": self.rust().open.as_ref().map(view_row),
            "chooseError": self.replace_error.map(Interruption::code),
            "recent": self.import_activity.json(),
        }))
    }

    fn import_item(&self) -> QString {
        text(&self.item.json())
    }

    fn statistics(&self) -> QString {
        let Some(statistics) = &self.rust().statistics else {
            return text(&json!({"id": self.open_id, "ready": false}));
        };
        let requests = &statistics.requests;
        let speed = |speed: Speed| {
            json!({
                "entriesPerSecond": speed.entries_per_second, "itemsPerSecond": speed.items_per_second,
            })
        };
        text(&json!({
            "id": self.open_id, "ready": requests.complete,
            "speeds": statistics.speeds.map(speed),
            "speedsWithoutSleep": statistics.speeds_without_sleep.map(speed),
            "sleepTime": requests.sleep_per_item_ms,
            "paces": statistics.paces.map(|pace| json!({
                "entryTime": pace.entry_ms, "itemTime": pace.item_ms,
                "outputTokensPerSecond": pace.output_tokens_per_second, "responseTime": pace.response_ms,
            })),
            "remaining": statistics.remaining_ms,
            "inputTokens": requests.input_tokens, "outputTokens": requests.output_tokens,
            "promptBytes": requests.prompt_bytes, "imageBytes": requests.image_bytes,
            "outputBytes": requests.output_bytes,
            "backend": requests.backend.as_ref().map(|backend| json!({
                "name": backend.kind, "model": backend.model, "effort": backend.effort,
            })),
            "working": requests.working,
        }))
    }

    fn update_history(&self) -> QString {
        text(
            &json!({"rows": self.rust().update_history.iter().map(job_row).collect::<Vec<_>>(),
            "more": self.more_update_history}),
        )
    }

    fn index_history(&self) -> QString {
        text(
            &json!({"rows":self.rust().index_history.iter().map(job_row).collect::<Vec<_>>(),
            "more":self.more_index_history}),
        )
    }

    fn index_setup(&self) -> QString {
        let mut estimate = self.index_estimate.clone();
        if !estimate.is_object() {
            estimate = json!({});
        }
        estimate["pending"] = self
            .index_pending
            .as_ref()
            .map(|(_, account)| {
                json!({
                    "account": account.as_deref().unwrap_or("")
                })
            })
            .unwrap_or(serde_json::Value::Null);
        text(&estimate)
    }

    fn estimate_index(mut self: Pin<&mut Self>, account: &QString) {
        let account = self.index_pending.as_ref().map_or_else(
            || account.to_string(),
            |(_, account)| account.clone().unwrap_or_default(),
        );
        let request = self.index_request + 1;
        {
            let mut state = self.as_mut().rust_mut();
            state.index_request = request;
            if let Some(estimate) = state.index_estimate.as_object_mut() {
                estimate.remove("eligible");
            }
        }
        self.as_mut().index_setup_changed();
        self.send(Command::EstimateIndex {
            request,
            account: (!account.is_empty()).then_some(account),
        });
    }

    fn start_index(mut self: Pin<&mut Self>, account: &QString) {
        if self.index_pending.is_none() {
            let Ok(id) = agr_library::new_id() else {
                return self.refused(QString::from("unavailable"));
            };
            let account = account.to_string();
            self.as_mut().rust_mut().index_pending =
                Some((id, (!account.is_empty()).then_some(account)));
            self.as_mut().index_setup_changed();
        }
        if let Some((id, account)) = &self.index_pending {
            self.send(Command::StartIndex {
                id: id.clone(),
                account: account.clone(),
            });
        }
    }

    fn more_index_history(&self) {
        if let Some(last) = self
            .rust()
            .index_history
            .last()
            .filter(|_| self.more_index_history)
        {
            self.send(Command::History(
                Kind::Index,
                Some((last.created_ms, last.id.clone())),
            ));
        }
    }

    fn analysis_history(&self) -> QString {
        text(
            &json!({"rows": self.rust().analysis_history.iter().map(job_row).collect::<Vec<_>>(),
            "more": self.more_analysis_history}),
        )
    }

    fn analysis_setup(&self) -> QString {
        let pending = self.analysis_pending.as_ref().map(|start| {
            json!({"account": start.account, "all": start.all, "limit": start.limit,
                "followUp": start.follow_up})
        });
        text(
            &json!({"estimate": self.analysis_estimate, "account": self.analysis_account,
            "pending": pending, "estimateFailed": self.analysis_estimate_failed,
            "reviewMetered": crate::settings_controller::follow_up_estimate(ai::Task::ReviewTriples, None).is_none(),
            "webSearch": crate::settings_controller::searches_web()}),
        )
    }

    fn estimate_analysis(mut self: Pin<&mut Self>, account: &QString) {
        let account = self
            .analysis_pending
            .as_ref()
            .map_or_else(|| account.to_string(), |start| start.account.clone());
        {
            let mut state = self.as_mut().rust_mut();
            state.analysis_request += 1;
            state.analysis_estimate_failed = false;
            state.analysis_account = account.clone();
            // Preserve the list of choices while a new estimate is loading.
            for key in ["photos", "all", "waiting", "metered"] {
                if let Some(estimate) = state.analysis_estimate.as_object_mut() {
                    estimate.remove(key);
                }
            }
        }
        self.send(Command::EstimateAnalysis {
            request: self.analysis_request,
            account: (!account.is_empty()).then_some(account),
        });
        self.analysis_setup_changed();
    }

    fn start_analysis(
        mut self: Pin<&mut Self>,
        account: &QString,
        all: bool,
        limit: &QString,
        follow_up: &QString,
    ) {
        if self.analysis_pending.is_none() {
            let (Ok(limit), Ok(follow_up)) = (
                ai::call_limit(&limit.to_string()),
                follow_up_limit(follow_up),
            ) else {
                return self.refused(QString::from("call_limit"));
            };
            let Ok(id) = agr_library::new_id() else {
                return self.refused(QString::from("unavailable"));
            };
            self.as_mut().rust_mut().analysis_pending = Some(AnalysisStart {
                id,
                account: account.to_string(),
                all,
                limit,
                follow_up,
            });
        }
        if let Some(start) = &self.analysis_pending {
            self.send(Command::StartAnalysis {
                id: start.id.clone(),
                account: (!start.account.is_empty()).then(|| start.account.clone()),
                all: start.all,
                limit: start.limit,
                follow_up: start.follow_up,
            });
        }
        self.analysis_setup_changed();
    }

    fn more_analysis_history(&self) {
        if let Some(last) = self
            .rust()
            .analysis_history
            .last()
            .filter(|_| self.more_analysis_history)
        {
            self.send(Command::History(
                Kind::Analyze,
                Some((last.created_ms, last.id.clone())),
            ));
        }
    }

    fn slideshow(&self) -> QString {
        let (state, seconds) = self.slideshow;
        text(&json!({"state": state, "seconds": seconds,
            "session": self.active_update.as_ref().map(job_row)}))
    }

    fn opened_update(&self) -> QString {
        text(
            &json!({"id": self.update_open_id, "job": self.update_open.as_ref().map(view_row),
            "confirmed": copies_json(&self.update_copies[0]), "likely": copies_json(&self.update_copies[1]),
            "failed": self.viewer_issues.json(true), "notices": self.viewer_issues.json(false)}),
        )
    }

    fn open_update(mut self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        if id == self.update_open_id {
            return;
        }
        {
            let mut state = self.as_mut().rust_mut();
            state.update_open_id = id.clone();
            state.update_open = state
                .active_update
                .as_ref()
                .filter(|job| job.id == id && job.state == State::Running)
                .map(|job| View {
                    job: job.clone(),
                    position: None,
                    phase: None,
                    actions: Default::default(),
                });
            state.update_copies = Default::default();
            state.viewer_issues = ViewerIssues::default();
        }
        if !id.is_empty() {
            self.send(Command::View(id));
            self.as_mut().load_update_copies();
            self.as_mut().load_viewer_issues();
        }
        self.opened_update_changed();
    }

    fn load_update_copies(mut self: Pin<&mut Self>) {
        if self.update_open_id.is_empty() {
            return;
        }
        self.as_mut().rust_mut().update_copies_request += 1;
        for likely in [false, true] {
            self.send(Command::UpdateCopies {
                id: self.update_open_id.clone(),
                request: self.update_copies_request,
                likely,
                after: None,
            });
        }
    }

    fn more_update_copies(&self, likely: bool) {
        let copies = &self.update_copies[usize::from(likely)];
        if copies.more
            && let Some(last) = copies.last()
        {
            self.send(Command::UpdateCopies {
                id: self.update_open_id.clone(),
                request: self.update_copies_request,
                likely,
                after: Some(last.clone()),
            });
        }
    }

    fn hold_recent_activity(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().import_activity.hold();
    }

    fn show_import_item(mut self: Pin<&mut Self>, step: &QString, id: &QString) {
        let current = self.item.text().map(str::to_owned);
        let step = match (step.to_string().as_str(), current) {
            ("open", _) if !id.is_empty() => Step::At(id.to_string()),
            ("open" | "latest", _) => Step::Latest,
            ("previous", Some(current)) => Step::Previous(current),
            ("next", Some(current)) => Step::Next(current),
            _ => return,
        };
        {
            let item = &mut self.as_mut().rust_mut().item;
            item.opening = matches!(step, Step::At(_));
            item.following = step == Step::Latest;
            item.open = true;
        }
        self.request_import_item(step);
    }

    fn pause_import_item(mut self: Pin<&mut Self>) {
        if self.item.following && self.item.text().is_some() {
            let newer = self.item.pending;
            {
                let item = &mut self.as_mut().rust_mut().item;
                item.following = false;
                item.drop_reply();
            }
            if newer {
                // The dropped reply may have been the only sign that Next has an item.
                self.as_mut().refresh_import_item();
            }
            self.import_item_changed();
        }
    }

    fn load_import_photo(mut self: Pin<&mut Self>, side: i32, originals: bool) {
        let receiver = self.qt_thread();
        let view = &mut self.as_mut().rust_mut().item;
        let Some(read) = &view.shown else { return };
        let (Some(original), Some(selection)) = (&read.item.original, &read.selection) else {
            return;
        };
        let dimensions = read
            .item
            .details
            .as_ref()
            .and_then(|details| details.dimensions);
        let longest = dimensions.map_or(0, |(width, height)| width.max(height)) as usize;
        let changed = view.photo.originals != originals && view.photo.image.is_some();
        if let Some(side) = view.photo.want(side.max(0) as usize, originals, longest) {
            let ticket = view.photo.ticket;
            let load = import_photos::Load {
                root: view.root.clone(),
                selection: selection.into(),
                original: original.clone(),
                side,
                done: Box::new(move |image| {
                    let _ = receiver.queue(move |controller| controller.show_photo(ticket, image));
                }),
            };
            view.loader
                .get_or_insert_with(import_photos::Loader::start)
                .load(load);
        }
        if changed {
            self.import_item_changed();
        }
    }

    fn show_photo(mut self: Pin<&mut Self>, ticket: u64, image: Option<import_photos::Image>) {
        let photo = &mut self.as_mut().rust_mut().item.photo;
        // A late photo belongs to an item that is no longer shown.
        if photo.ticket == ticket && image.is_some() {
            photo.image = image;
            self.import_item_changed();
        }
    }

    fn close_import_item(mut self: Pin<&mut Self>) {
        let item = &mut self.as_mut().rust_mut().item;
        item.clear();
        item.open = false;
        self.import_item_changed();
    }

    fn request_import_item(mut self: Pin<&mut Self>, step: Step) {
        if !self
            .open
            .as_ref()
            .is_some_and(|view| view.job.payload.kind() == Kind::Import)
        {
            return;
        }
        let request = self.item.request + 1;
        let asked = match &step {
            Step::At(id) => Some(id.clone()),
            _ => None,
        };
        let sent = self.send(Command::ImportItem {
            id: self.open_id.clone(),
            request,
            step,
        });
        let item = &mut self.as_mut().rust_mut().item;
        item.request = request;
        item.asked = asked;
        item.pending = sent;
        item.dirty = false;
    }

    fn refresh_import_item(mut self: Pin<&mut Self>) {
        if !self.item.open {
            return;
        }
        if self.item.pending {
            self.as_mut().rust_mut().item.dirty = true;
        } else if let Some(step) = self.item.refresh() {
            self.request_import_item(step);
        }
    }

    fn load_statistics(mut self: Pin<&mut Self>) {
        if !self
            .open
            .as_ref()
            .is_some_and(|view| view.job.payload.kind() == Kind::Import)
        {
            return;
        }
        if self.statistics_pending {
            // The import can have ended after that read began.
            self.as_mut().rust_mut().statistics_dirty = true;
            return;
        }
        let request = self.statistics_request + 1;
        let sent = self.send(Command::Statistics {
            id: self.open_id.clone(),
            request,
            throttle: crate::settings_controller::throttle(),
        });
        let mut state = self.as_mut().rust_mut();
        state.statistics_request = request;
        state.statistics_pending = sent;
        state.statistics_dirty = false;
    }

    fn refresh_reports(mut self: Pin<&mut Self>) {
        // Removal invalidates private paths and thumbnails immediately, even
        // if a replacement page fails to load.
        if !self.open_id.is_empty() {
            let mut state = self.as_mut().rust_mut();
            state.failed = Issues::default();
            state.notices = Issues::default();
            state.clear_copies();
            let counted = state.statistics.is_some() || state.statistics_pending;
            let paused = (!state.item.following)
                .then(|| state.item.text().map(str::to_owned))
                .flatten();
            state.clear_activity();
            if state.item.open {
                state.item.following = paused.is_none();
                self.as_mut().import_item_changed();
                self.as_mut()
                    .request_import_item(paused.map_or(Step::Latest, Step::At));
            }
            if counted {
                self.as_mut().statistics_changed();
                self.as_mut().load_statistics();
            }
            self.as_mut().opened_changed();
            self.as_mut().load_open();
            self.as_mut().issues_changed();
            self.as_mut().duplicates_changed();
        }
        if !self.update_open_id.is_empty() {
            let mut state = self.as_mut().rust_mut();
            state.update_copies = Default::default();
            state.viewer_issues = ViewerIssues::default();
            self.as_mut().load_update_copies();
            self.as_mut().load_viewer_issues();
            self.opened_update_changed();
        }
    }

    fn load_viewer_issues(mut self: Pin<&mut Self>) {
        if self.update_open_id.is_empty() {
            return;
        }
        self.as_mut().rust_mut().viewer_issues_request += 1;
        for failed in [false, true] {
            self.send(Command::ViewerIssues {
                id: self.update_open_id.clone(),
                request: self.viewer_issues_request,
                failed,
                after: None,
            });
        }
    }

    fn more_viewer_issues(&self, failed: bool) {
        let index = usize::from(failed);
        if self.viewer_issues.more[index]
            && let Some(last) = self.viewer_issues.pages[index].last()
        {
            self.send(Command::ViewerIssues {
                id: self.update_open_id.clone(),
                request: self.viewer_issues_request,
                failed,
                after: Some((last.position, last.key.clone())),
            });
        }
    }

    fn more_update_history(self: Pin<&mut Self>) {
        if let Some(last) = self.rust().update_history.last() {
            self.send(Command::History(
                Kind::Update,
                Some((last.created_ms, last.id.clone())),
            ));
        }
    }

    fn issues(&self) -> QString {
        let list = |issues: &Issues| {
            json!({
                "rows": issues.rows.iter()
                    .map(|row| json!({ "id": row.key, "code": row.code, "path": row.path, "cause": row.analysis_cause }))
                    .collect::<Vec<_>>(),
                "more": issues.more,
                "loading": issues.loading,
                "error": issues.error,
            })
        };
        text(&json!({ "failed": list(&self.failed), "notices": list(&self.notices) }))
    }

    fn duplicates(&self) -> QString {
        text(&copies_json(&self.copies))
    }

    fn setup(&self) -> QString {
        let selection = self.selection.as_ref();
        let (limit, estimate) = crate::settings_controller::call_setup();
        text(&json!({
            "callLimit": limit,
            "estimate": estimate,
            "checking": self.checking,
            "error": self.selection_error.map(Interruption::code),
            "folder": matches!(selection, Some(Selection::Folder(_))),
            "names": selection.map(names).unwrap_or_default(),
            "pendingLimit": self.pending.as_ref().map(|request| request.limit),
            "pendingFollowUp": self.pending.as_ref().and_then(|request| request.payload.follow_up()),
            "followUp": {
                "estimate": crate::settings_controller::follow_up_estimate(ai::Task::BuildTriples, None),
                "webSearch": crate::settings_controller::searches_web(),
            },
            "pendingReimport": self.pending.as_ref().map(|request| request.payload.reimports_removed_photos()),
            "accountHistory": self.import_accounts,
            "accountHistoryPending": self.recent_accounts_pending,
            "accountHistoryError": self.recent_accounts_error,
            "folderHistory": self.recent_folders,
            "folderHistoryPending": self.recent_folders_pending > 0,
            "folderHistoryError": self.recent_folders_error,
        }))
    }

    fn attach(mut self: Pin<&mut Self>) {
        let receiver = self.qt_thread();
        self.as_mut().rust_mut().sender = WORKER.with(|worker| worker.borrow().clone());
        self.send(Command::Attach(Box::new(move |update| {
            let _ = receiver.queue(move |controller| controller.apply(update));
        })));
    }

    fn close(mut self: Pin<&mut Self>) {
        crate::viewer_controller::close_app();
        let mut state = self.as_mut().rust_mut();
        state.sender = None;
        state.clear_copies();
        state.clear_activity();
    }

    fn send(&self, command: Command) -> bool {
        self.sender
            .as_ref()
            .is_some_and(|sender| sender.send(command).is_ok())
    }

    fn valid_account(&self, address: &QString) -> bool {
        Account::from_google_input(&address.to_string()).is_ok()
    }

    fn check(mut self: Pin<&mut Self>, list: &QString, target: Option<Target>) -> bool {
        let paths = paths(list);
        // Canceling the panel keeps the previous selection.
        if paths.is_empty() {
            return false;
        }
        let request = {
            let mut state = self.as_mut().rust_mut();
            state.request += 1;
            state.remember_folder = target.is_none();
            state.checked_paths = paths.clone();
            state.replacing = target;
            state.request
        };
        self.send(Command::Check { request, paths })
    }

    fn choose_export(mut self: Pin<&mut Self>, paths: &QString) {
        if self.pending.is_none() && self.as_mut().check(paths, None) {
            self.as_mut().rust_mut().checking = true;
            self.setup_changed();
        }
    }

    fn remove_recent_account(mut self: Pin<&mut Self>, address: &QString) {
        if self.pending.is_some() || self.recent_accounts_pending || self.state != "ready" {
            return;
        }
        let address = address.to_string();
        let key = if address.is_empty() {
            None
        } else {
            let Ok(account) = Account::new(&address) else {
                return;
            };
            Some(account.key)
        };
        let sent = self.send(Command::RemoveRecentAccount {
            epoch: self.epoch,
            key,
        });
        let mut state = self.as_mut().rust_mut();
        state.recent_accounts_pending = sent;
        state.recent_accounts_error = !sent;
        self.setup_changed();
    }

    fn update_recent_folders(mut self: Pin<&mut Self>, change: RecentFolderChange) {
        let sent = self.send(Command::RecentFolders(change));
        let mut state = self.as_mut().rust_mut();
        state.recent_folders_pending += usize::from(sent);
        state.recent_folders_error = !sent;
        self.setup_changed();
    }

    fn remove_recent_folder(mut self: Pin<&mut Self>, path: &QString) {
        if self.pending.is_some() || self.recent_folders_pending > 0 || self.state != "ready" {
            return;
        }
        let path = path.to_string();
        if path.is_empty() || self.checked_paths.contains(&path) {
            self.as_mut().rust_mut().remember_folder = false;
        }
        self.update_recent_folders(if path.is_empty() {
            RecentFolderChange::Clear
        } else {
            RecentFolderChange::Remove(path)
        });
    }

    fn refresh_recent_folders(self: Pin<&mut Self>) {
        if self.pending.is_none() && self.recent_folders_pending == 0 {
            self.update_recent_folders(RecentFolderChange::Read);
        }
    }

    fn replace_export(mut self: Pin<&mut Self>, id: &QString, generation: i32, paths: &QString) {
        let target = Target {
            id: id.to_string(),
            generation: generation as u64,
        };
        if self.as_mut().check(paths, Some(target)) {
            self.as_mut().rust_mut().checking = false;
            self.setup_changed();
        }
    }

    fn start(
        mut self: Pin<&mut Self>,
        address: &QString,
        limit: &QString,
        reimport: bool,
        follow_up: &QString,
    ) {
        // A retry must use the original request even if the first reply was lost.
        if let Some(request) = &self.pending {
            self.send(Command::Start(request.clone()));
            return;
        }
        if self.checking {
            return;
        }
        let (Ok(limit), Ok(follow_up)) = (
            ai::call_limit(&limit.to_string()),
            follow_up_limit(follow_up),
        ) else {
            return self.refused(QString::from("call_limit"));
        };
        let (Ok(account), Some(selection)) = (
            Account::from_google_input(&address.to_string()),
            self.selection.clone(),
        ) else {
            return;
        };
        let request = match agr_library::new_id() {
            Ok(id) => Request {
                id,
                account,
                payload: Payload::Import {
                    selection,
                    reimport,
                    look_up_capture_places: crate::settings_controller::look_up_capture_places(),
                    follow_up,
                },
                limit,
            },
            Err(_) => return self.refused(QString::from("unavailable")),
        };
        self.as_mut().rust_mut().pending = Some(request.clone());
        self.as_mut().setup_changed();
        self.send(Command::Start(request));
    }

    fn act(&self, id: &QString, generation: i32, act: Act) {
        self.send(Command::Act {
            id: id.to_string(),
            generation: generation as u64,
            act,
        });
    }

    fn set_limit(self: Pin<&mut Self>, id: &QString, generation: i32, limit: &QString) {
        match ai::call_limit(&limit.to_string()) {
            Ok(limit) => self.act(id, generation, Act::Limit(limit)),
            Err(_) => self.refused(QString::from("call_limit")),
        }
    }

    fn stop(self: Pin<&mut Self>, id: &QString, generation: i32) {
        self.act(id, generation, Act::Stop);
    }

    fn geoapify_usage(&self) -> QString {
        crate::settings_controller::geoapify_usage()
    }

    fn refresh_place_jobs(&self) {
        self.send(Command::RefreshPlaceJobs);
        if self
            .update_open
            .as_ref()
            .is_some_and(|view| matches!(view.job.reason, Some(Reason::Place(_))))
        {
            self.send(Command::View(self.update_open_id.clone()));
        }
    }

    fn resume(self: Pin<&mut Self>, id: &QString, generation: i32) {
        // It would add changes while they are being undone.
        if !self.review.undoes(&id.to_string()) {
            self.act(id, generation, Act::Resume);
        }
    }

    fn continue_without_capture_places(self: Pin<&mut Self>, id: &QString, generation: i32) {
        self.act(id, generation, Act::ContinueWithoutCapturePlaces);
    }

    fn cancel(self: Pin<&mut Self>, id: &QString, generation: i32) {
        self.act(id, generation, Act::Cancel);
    }

    /// Show one job, or the setup when the ID is empty.
    fn open(mut self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        {
            let mut state = self.as_mut().rust_mut();
            state.open = state
                .snapshot
                .jobs
                .iter()
                .find(|view| view.job.id == id)
                .cloned();
            state.open_id = id;
            state.replace_error = None;
            state.clear_activity();
            state.failed = Issues::default();
            state.notices = Issues::default();
            state.clear_copies();
        }
        self.as_mut().load_open();
        // Activity Details must not show the previous import's item for this one.
        self.as_mut().import_item_changed();
        self.as_mut().opened_changed();
        self.as_mut().duplicates_changed();
        self.issues_changed();
    }

    fn load_open(mut self: Pin<&mut Self>) {
        if !self.open_id.is_empty() {
            self.send(Command::View(self.open_id.clone()));
            self.as_mut().load_duplicates();
            self.as_mut().rust_mut().issues_request += 1;
            for failed in [true, false] {
                self.as_mut().request_issues(failed, None);
            }
        }
    }

    fn load_import_activity(mut self: Pin<&mut Self>) {
        if !self
            .open
            .as_ref()
            .is_some_and(|view| view.job.payload.kind() == Kind::Import)
        {
            return;
        }
        self.as_mut().refresh_import_item();
        if self.activity_pending {
            self.as_mut().rust_mut().activity_dirty = true;
            return;
        }
        let request = self.activity_request + 1;
        let sent = self.send(Command::ImportActivity {
            id: self.open_id.clone(),
            request,
        });
        let mut state = self.as_mut().rust_mut();
        state.activity_request = request;
        state.activity_pending = sent;
        state.activity_dirty = false;
    }

    fn more_history(self: Pin<&mut Self>) {
        if let Some(last) = self.rust().history.last() {
            self.send(Command::History(
                Kind::Import,
                Some((last.created_ms, last.id.clone())),
            ));
        }
    }

    fn delete_import_history(&self, id: &QString) {
        self.send(Command::DeleteImportHistory(id.to_string()));
    }

    fn request_issues(mut self: Pin<&mut Self>, failed: bool, after: Option<IssueRow>) {
        let sent = self.send(Command::Issues {
            id: self.open_id.clone(),
            request: self.issues_request,
            failed,
            after,
        });
        let mut state = self.as_mut().rust_mut();
        let state = &mut *state;
        let issues = if failed {
            &mut state.failed
        } else {
            &mut state.notices
        };
        issues.loading = sent;
        issues.error = !sent;
        issues.requested_total = issues.analysis_total;
        self.issues_changed();
    }

    fn update_analysis_issue_total(mut self: Pin<&mut Self>, failed: u64) {
        if self
            .failed
            .analysis_total
            .is_some_and(|total| total >= failed)
        {
            return;
        }
        let has_new_rows = failed > self.failed.rows.len() as u64;
        {
            let mut state = self.as_mut().rust_mut();
            state.failed.analysis_total = Some(failed);
            state.failed.more = has_new_rows;
        }
        if has_new_rows
            && self.failed.rows.len() < ISSUE_PAGE
            && !self.failed.loading
            && !self.failed.error
        {
            self.more_issues(true);
        } else {
            self.issues_changed();
        }
    }

    fn more_issues(self: Pin<&mut Self>, failed: bool) {
        let issues = if failed { &self.failed } else { &self.notices };
        if !issues.loading && (issues.more || issues.error) {
            let after = issues.rows.last().cloned();
            self.request_issues(failed, after);
        }
    }

    fn load_duplicates(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().copies_request += 1;
        self.send(Command::Duplicates {
            id: self.open_id.clone(),
            request: self.copies_request,
            after: None,
        });
    }

    fn more_duplicates(self: Pin<&mut Self>) {
        if self.copies.more
            && let Some(last) = self.copies.last()
        {
            self.send(Command::Duplicates {
                id: self.open_id.clone(),
                request: self.copies_request,
                after: Some(last.clone()),
            });
        }
    }

    fn upgrade(self: Pin<&mut Self>, list: &QString) {
        if let Some(backup) = paths(list).into_iter().next() {
            self.send(Command::Upgrade(backup.into()));
        }
    }

    fn apply(mut self: Pin<&mut Self>, update: Update) {
        if self.sender.is_none() {
            return;
        }
        let current = self.epoch;
        match update {
            Update::State {
                epoch,
                library_id,
                state,
            } => self.set_state(epoch, library_id, state),
            Update::Notice {
                epoch,
                notice,
                hidden_from_history,
            } if epoch == current => self.notice(notice, hidden_from_history),
            Update::ImportHistoryDeleted { epoch, id } if epoch == current => {
                self.as_mut().rust_mut().history.retain(|row| row.id != id);
                if self.history.is_empty() && self.more_history {
                    self.send(Command::History(Kind::Import, None));
                }
                if id == self.open_id {
                    self.as_mut().open(&QString::default());
                }
                self.as_mut().history_changed();
                self.import_history_deleted(QString::from(id.as_str()));
            }
            Update::ImportAccounts { epoch, addresses } if epoch == current => {
                self.as_mut().rust_mut().import_accounts = addresses;
                self.setup_changed();
            }
            Update::RecentAccountChanged { epoch, addresses } if epoch == current => {
                let mut state = self.as_mut().rust_mut();
                state.recent_accounts_pending = false;
                state.recent_accounts_error = addresses.is_none();
                if let Some(addresses) = addresses {
                    state.import_accounts = addresses;
                }
                self.setup_changed();
            }
            Update::RecentFolders(folders) => {
                let mut state = self.as_mut().rust_mut();
                state.recent_folders_pending = state.recent_folders_pending.saturating_sub(1);
                state.recent_folders_error = folders.is_none();
                if let Some(folders) = folders {
                    state.recent_folders = folders;
                }
                self.setup_changed();
            }
            Update::History {
                epoch,
                kind,
                mut rows,
                first,
            } if epoch == current => {
                if kind == Kind::Update
                    && let Some(active) = &self.active_update
                {
                    for row in rows.iter_mut().filter(|row| row.id == active.id) {
                        if stale_job(row, active) {
                            *row = active.clone();
                        } else {
                            retain_update_checkpoint(row, active);
                        }
                    }
                }
                // Removal jobs have no history list of their own.
                if kind == Kind::Remove {
                    return;
                }
                if kind == Kind::Review {
                    return self.review_history_page(rows, first);
                }
                {
                    let mut state = self.as_mut().rust_mut();
                    let history = match kind {
                        Kind::Import => {
                            state.more_history = rows.len() == HISTORY_PAGE;
                            &mut state.history
                        }
                        Kind::Update => {
                            state.more_update_history = rows.len() == HISTORY_PAGE;
                            &mut state.update_history
                        }
                        Kind::Index => {
                            state.more_index_history = rows.len() == HISTORY_PAGE;
                            &mut state.index_history
                        }
                        Kind::Concepts => {
                            state.concepts.more_history = rows.len() == HISTORY_PAGE;
                            &mut state.concepts.history
                        }
                        Kind::Analyze | Kind::Remove | Kind::Review => {
                            state.more_analysis_history = rows.len() == HISTORY_PAGE;
                            &mut state.analysis_history
                        }
                    };
                    if first {
                        *history = rows;
                    } else {
                        // A repeated request can return a page already shown.
                        for row in rows {
                            if history.iter().all(|shown| shown.id != row.id) {
                                history.push(row);
                            }
                        }
                    }
                }
                match kind {
                    Kind::Import => self.history_changed(),
                    Kind::Update => self.update_history_changed(),
                    Kind::Index => self.index_history_changed(),
                    Kind::Concepts => self.concepts_history_changed(),
                    Kind::Analyze | Kind::Remove | Kind::Review => self.analysis_history_changed(),
                }
            }
            Update::View { epoch, id, view } if epoch == current && id == self.open_id => {
                let analysis_total = view
                    .as_ref()
                    .filter(|view| {
                        let kind = view.job.payload.kind();
                        matches!(kind, Kind::Analyze | Kind::Review | Kind::Concepts)
                    })
                    .map(|view| view.job.calls.failed);
                let supports_activity = view
                    .as_ref()
                    .is_some_and(|view| view.job.payload.kind() == Kind::Import);
                if let (Some(shown), Some(incoming)) = (&self.open, &view)
                    && shown.job.id == incoming.job.id
                    && stale_job(&incoming.job, &shown.job)
                {
                    return;
                }
                self.as_mut().rust_mut().open = view;
                self.as_mut().opened_changed();
                if supports_activity {
                    self.as_mut().load_import_activity();
                }
                if let Some(total) = analysis_total {
                    self.update_analysis_issue_total(total);
                }
            }
            Update::View {
                epoch,
                id,
                mut view,
            } if epoch == current && id == self.update_open_id => {
                if let Some(incoming) = &mut view {
                    if let Some(active) = &self.active_update {
                        if incoming.job.id == active.id && stale_job(&incoming.job, active) {
                            return;
                        }
                        retain_update_checkpoint(&mut incoming.job, active);
                    }
                    if let Some(shown) = &self.update_open
                        && stale_job(&incoming.job, &shown.job)
                    {
                        return;
                    }
                }
                self.as_mut().rust_mut().update_open = view;
                self.opened_update_changed();
            }
            Update::ImportActivity {
                epoch,
                id,
                request,
                root,
                activity,
            } if epoch == current && id == self.open_id && request == self.activity_request => {
                let dirty = self.activity_dirty;
                {
                    let mut state = self.as_mut().rust_mut();
                    state.activity_pending = false;
                    if let Some(activity) = activity {
                        state.import_activity.show(&root, activity);
                    }
                }
                self.as_mut().opened_changed();
                if dirty {
                    self.load_import_activity();
                }
            }
            Update::ImportItem {
                epoch,
                id,
                request,
                root,
                item,
            } if epoch == current && id == self.open_id && request == self.item.request => {
                let dirty = self.item.dirty;
                {
                    let view = &mut self.as_mut().rust_mut().item;
                    view.pending = false;
                    if let Some(item) = item {
                        view.show(&root, item);
                    }
                }
                self.as_mut().import_item_changed();
                if dirty {
                    self.refresh_import_item();
                }
            }
            Update::Statistics {
                epoch,
                id,
                request,
                statistics,
            } if epoch == current && id == self.open_id && request == self.statistics_request => {
                let mut state = self.as_mut().rust_mut();
                state.statistics_pending = false;
                let mut again = state.statistics_dirty;
                if let Some(statistics) = statistics {
                    let complete = statistics.requests.complete;
                    again |= !complete;
                    // Keep the last figures while a long log is read again.
                    if complete || state.statistics.is_none() {
                        state.statistics = Some(*statistics);
                        self.as_mut().statistics_changed();
                    }
                }
                if again {
                    self.load_statistics();
                }
            }
            Update::Issues {
                epoch,
                id,
                request,
                failed,
                rows,
                first,
            } if epoch == current && id == self.open_id && request == self.issues_request => {
                let refresh = {
                    let mut state = self.as_mut().rust_mut();
                    let state = &mut *state;
                    let issues = if failed {
                        &mut state.failed
                    } else {
                        &mut state.notices
                    };
                    issues.loading = false;
                    issues.error = rows.is_none();
                    let mut refresh = false;
                    if let Some(rows) = rows {
                        issues.more = rows.len() == ISSUE_PAGE;
                        if first {
                            issues.rows = rows;
                        } else {
                            for row in rows {
                                if issues.rows.iter().all(|shown| shown.key != row.key) {
                                    issues.rows.push(row);
                                }
                            }
                        }
                        if let Some(total) = issues.analysis_total {
                            let missing = total > issues.rows.len() as u64;
                            let arrived_during_request =
                                total > issues.requested_total.unwrap_or(0);
                            issues.more = missing && (issues.more || arrived_during_request);
                            refresh = issues.more
                                && arrived_during_request
                                && issues.rows.len() < ISSUE_PAGE;
                        }
                    }
                    refresh
                };
                if refresh {
                    self.more_issues(failed);
                } else {
                    self.issues_changed();
                }
            }
            Update::Duplicates {
                epoch,
                id,
                request,
                after,
                root,
                page,
            } if epoch == current
                && id == self.open_id
                && request == self.copies_request
                && (after.is_none() || after.as_ref() == self.copies.last()) =>
            {
                self.as_mut()
                    .rust_mut()
                    .copies
                    .show(&root, page, after.is_none());
                self.duplicates_changed();
            }
            Update::ViewerCopies {
                epoch,
                id,
                request,
                likely,
                after,
                root,
                page,
            } if epoch == current
                && id == self.update_open_id
                && request == self.update_copies_request =>
            {
                let index = usize::from(likely);
                if after.is_none() || after.as_ref() == self.update_copies[index].last() {
                    self.as_mut().rust_mut().update_copies[index].show(
                        &root,
                        page,
                        after.is_none(),
                    );
                    self.opened_update_changed();
                }
            }
            Update::ViewerIssues {
                epoch,
                id,
                request,
                failed,
                after,
                root,
                rows,
            } if epoch == current
                && id == self.update_open_id
                && request == self.viewer_issues_request =>
            {
                if self.as_mut().rust_mut().viewer_issues.show(
                    usize::from(failed),
                    &root,
                    after,
                    rows,
                ) {
                    self.opened_update_changed();
                }
            }
            Update::Checked { request, result } if request == self.request => self.checked(result),
            Update::AnalysisEstimate {
                epoch,
                request,
                value,
            } if epoch == current && request == self.analysis_request => {
                {
                    let mut state = self.as_mut().rust_mut();
                    state.analysis_estimate_failed = value.is_none();
                    if let Some(value) = value {
                        state.analysis_estimate = value;
                    }
                }
                self.analysis_setup_changed();
            }
            Update::ConceptsEstimate {
                epoch,
                request,
                value,
            } if epoch == current => self.concepts_estimated(request, value),
            Update::ReviewEstimate { epoch, .. }
            | Update::ReviewChanges { epoch, .. }
            | Update::ReviewChange { epoch, .. }
            | Update::ReviewUndone { epoch, .. }
                if epoch == current =>
            {
                self.review_update(update)
            }
            Update::IndexEstimate {
                epoch,
                request,
                value,
            } if epoch == current && request == self.index_request => {
                self.as_mut().rust_mut().index_estimate =
                    value.unwrap_or_else(|| json!({"failed":true}));
                self.index_setup_changed();
            }
            Update::Started(job) => {
                if job.payload.kind() == Kind::Index {
                    if self
                        .index_pending
                        .as_ref()
                        .is_some_and(|(id, _)| id == &job.id)
                    {
                        self.as_mut().rust_mut().index_pending = None;
                        self.as_mut().index_setup_changed();
                        self.started_index(QString::from(job.id.as_str()));
                    }
                    return;
                }
                // Browse queued it. The Jobs tab shows it from the queue.
                if job.payload.kind() == Kind::Remove {
                    return;
                }
                if job.payload.kind() == Kind::Review {
                    return self.review_started(&job);
                }
                if job.payload.kind() == Kind::Concepts {
                    return self.concepts_started(&job);
                }
                if job.payload.kind() == Kind::Analyze {
                    if self
                        .analysis_pending
                        .as_ref()
                        .is_none_or(|start| start.id != job.id)
                    {
                        return;
                    }
                    self.as_mut().rust_mut().analysis_pending = None;
                    self.as_mut().analysis_setup_changed();
                    self.started_analysis(QString::from(job.id.as_str()));
                    return;
                }
                if job.payload.kind() == Kind::Update {
                    let id = QString::from(job.id.as_str());
                    self.as_mut().rust_mut().active_update = Some(job);
                    self.as_mut().slideshow_changed();
                    self.started_update(id);
                    return;
                }
                if self.pending.as_ref().is_none_or(|start| start.id != job.id) {
                    return;
                }
                {
                    let mut state = self.as_mut().rust_mut();
                    state.pending = None;
                    state.selection = None;
                    state.selection_error = None;
                }
                self.as_mut().setup_changed();
                self.started(QString::from(job.id.as_str()));
            }
            Update::Checkpoint {
                epoch,
                id,
                generation,
                checkpoint,
            } if epoch == current => {
                self.checkpoint(&id, generation, &checkpoint);
            }
            Update::Playback {
                run,
                state,
                seconds,
            } if run.as_ref().is_none_or(|(epoch, id, generation)| {
                *epoch == current
                    && self.active_update.as_ref().is_some_and(|job| {
                        job.id == *id
                            && job.generation == *generation
                            && job.state == State::Running
                    })
            }) =>
            {
                self.as_mut().rust_mut().slideshow = (state, seconds);
                self.slideshow_changed();
            }
            Update::Refused(code) => self.refused(QString::from(code)),
            Update::UpgradeFailed(code) => {
                self.as_mut().rust_mut().upgrade_error = code;
                self.queue_changed();
            }
            _ => {}
        }
    }

    fn checkpoint(
        mut self: Pin<&mut Self>,
        id: &str,
        generation: u64,
        checkpoint: &UpdateCheckpoint,
    ) {
        let (shown, issues_changed) = {
            let mut state = self.as_mut().rust_mut();
            let Some(active) = state
                .active_update
                .as_mut()
                .filter(|job| job.id == id && job.generation == generation)
            else {
                return;
            };
            let issues_changed = active
                .checkpoint
                .as_ref()
                .map_or((0, 0), |saved| (saved.failed, saved.suppressed))
                != (checkpoint.failed, checkpoint.suppressed);
            if !accept_checkpoint(active, checkpoint) {
                return;
            }
            if let Some(row) = state
                .update_history
                .iter_mut()
                .find(|row| row.id == id && row.generation == generation)
            {
                accept_checkpoint(row, checkpoint);
            }
            let shown = state
                .update_open
                .as_mut()
                .filter(|view| view.job.id == id && view.job.generation == generation)
                .is_some_and(|view| accept_checkpoint(&mut view.job, checkpoint));
            (shown, issues_changed)
        };
        self.as_mut().slideshow_changed();
        self.as_mut().update_history_changed();
        if shown {
            self.as_mut().opened_update_changed();
            if issues_changed
                && self
                    .viewer_issues
                    .pages
                    .iter()
                    .all(|page| page.len() < ISSUE_PAGE)
            {
                self.load_viewer_issues();
            }
        }
    }

    fn set_state(mut self: Pin<&mut Self>, epoch: u64, library_id: String, state: &'static str) {
        // A failed check names no library, and the same one can return.
        let other = !library_id.is_empty() && library_id != self.library_id;
        {
            let mut current = self.as_mut().rust_mut();
            if current.epoch != epoch {
                current.active_update = None;
                current.slideshow = ("", 0);
                current.clear_activity();
                current.recent_accounts_pending = false;
                current.recent_accounts_error = false;
            }
            current.epoch = epoch;
            // Readiness checks repeat the state and keep its explanation.
            if current.state != state {
                current.state = state;
                current.upgrade_error = "";
            }
            if other {
                current.library_id = library_id;
                current.snapshot = Snapshot::default();
                current.history.clear();
                current.more_history = false;
                current.import_accounts.clear();
                current.update_history.clear();
                current.more_update_history = false;
                current.index_history.clear();
                current.more_index_history = false;
                current.index_estimate = Value::Null;
                current.index_pending = None;
                current.index_request += 1;
                current.analysis_history.clear();
                current.more_analysis_history = false;
                current.analysis_estimate = Value::Null;
                current.analysis_estimate_failed = false;
                current.analysis_pending = None;
                current.analysis_request += 1;
                current.update_open_id.clear();
                current.update_open = None;
                current.update_copies = Default::default();
                current.viewer_issues = ViewerIssues::default();
                current.open_id.clear();
                current.open = None;
                current.clear_activity();
                current.failed = Issues::default();
                current.notices = Issues::default();
                current.clear_copies();
                current.pending = None;
            }
        }
        self.as_mut().queue_changed();
        self.as_mut().slideshow_changed();
        if other {
            self.as_mut().active_changed();
            self.as_mut().history_changed();
            self.as_mut().setup_changed();
            self.as_mut().update_history_changed();
            self.as_mut().index_history_changed();
            self.as_mut().index_setup_changed();
            self.as_mut().analysis_history_changed();
            self.as_mut().analysis_setup_changed();
            self.as_mut().forget_review();
            self.as_mut().forget_concepts();
            self.as_mut().opened_update_changed();
            self.as_mut().opened_changed();
            self.as_mut().duplicates_changed();
            self.issues_changed();
        } else if state == "ready" {
            self.as_mut().load_open();
            if !self.update_open_id.is_empty() {
                self.send(Command::View(self.update_open_id.clone()));
            }
        }
    }

    fn notice(mut self: Pin<&mut Self>, notice: Notice, hidden_from_history: bool) {
        match notice {
            Notice::Changed(job) => {
                let mut job = *job;
                let kind = job.payload.kind();
                if kind == Kind::Update {
                    let mut active = false;
                    let mut opened = false;
                    {
                        let mut state = self.as_mut().rust_mut();
                        if let Some(current) =
                            state.active_update.as_mut().filter(|run| run.id == job.id)
                        {
                            if stale_job(&job, current) {
                                return;
                            }
                            retain_update_checkpoint(&mut job, current);
                            *current = job.clone();
                            active = true;
                        }
                        if let Some(view) = state
                            .update_open
                            .as_mut()
                            .filter(|view| view.job.id == job.id)
                        {
                            retain_update_checkpoint(&mut job, &view.job);
                            if !stale_job(&job, &view.job) {
                                if view.job.state != job.state {
                                    view.phase = None;
                                    view.actions = Default::default();
                                }
                                view.job = job.clone();
                                opened = true;
                            }
                        }
                    }
                    if active {
                        self.as_mut().slideshow_changed();
                    }
                    if opened {
                        self.as_mut().opened_update_changed();
                    }
                }
                if !hidden_from_history && kind != Kind::Remove {
                    let mut state = self.as_mut().rust_mut();
                    let rows = match kind {
                        Kind::Import => &mut state.history,
                        Kind::Update => &mut state.update_history,
                        Kind::Index => &mut state.index_history,
                        Kind::Review => &mut state.review.history,
                        Kind::Concepts => &mut state.concepts.history,
                        Kind::Analyze | Kind::Remove => &mut state.analysis_history,
                    };
                    // Older jobs that are not loaded stay on their page.
                    let newest = rows.first().is_none_or(|first| {
                        (job.created_ms, &job.id) > (first.created_ms, &first.id)
                    });
                    if let Some(row) = rows.iter_mut().find(|row| row.id == job.id) {
                        *row = job.clone();
                    } else if newest {
                        rows.insert(0, job.clone());
                    }
                    match kind {
                        Kind::Import => self.as_mut().history_changed(),
                        Kind::Update => self.as_mut().update_history_changed(),
                        Kind::Index => self.as_mut().index_history_changed(),
                        Kind::Review => {
                            self.as_mut().review_history_changed();
                            self.as_mut().review_job_changed(&job);
                        }
                        Kind::Concepts => self.as_mut().concepts_history_changed(),
                        Kind::Analyze | Kind::Remove => self.as_mut().analysis_history_changed(),
                    }
                }
                if kind == Kind::Analyze && job.state == State::Done {
                    if !self.update_open_id.is_empty() {
                        self.send(Command::View(self.update_open_id.clone()));
                    }
                    if self.open.as_ref().is_some_and(|view| {
                        view.job.payload.kind() == Kind::Import && view.job.state == State::Done
                    }) {
                        self.send(Command::View(self.open_id.clone()));
                    }
                }
                if job.id == self.update_open_id && job.state != State::Running {
                    self.send(Command::View(job.id.clone()));
                    self.as_mut().load_update_copies();
                    if self
                        .viewer_issues
                        .pages
                        .iter()
                        .all(|page| page.len() < ISSUE_PAGE)
                    {
                        self.as_mut().load_viewer_issues();
                    }
                }
                if job.id == self.open_id {
                    if matches!(kind, Kind::Analyze | Kind::Review | Kind::Concepts) {
                        self.send(Command::View(job.id.clone()));
                        self.as_mut().update_analysis_issue_total(job.calls.failed);
                    } else if job.payload.kind() == Kind::Import
                        && job.state == State::Running
                        && self.open.as_ref().is_some_and(|view| {
                            view.job.state == State::Running
                                && view.job.generation == job.generation
                        })
                    {
                        let current = &self.open.as_ref().unwrap().job;
                        if !stale_job(&job, current) {
                            let failed = job.calls.failed != current.calls.failed;
                            let activity = job.calls.described != current.calls.described
                                || job.progress != current.progress;
                            self.as_mut().rust_mut().open.as_mut().unwrap().job = job.clone();
                            self.as_mut().opened_changed();
                            if activity {
                                self.as_mut().load_import_activity();
                            }
                            if failed && self.failed.rows.len() < ISSUE_PAGE {
                                self.as_mut().request_issues(true, None);
                            }
                        }
                    } else if kind == Kind::Import && self.open.is_some() {
                        if let Some(view) = self.as_mut().rust_mut().open.as_mut()
                            && !stale_job(&job, &view.job)
                        {
                            if view.job.state != job.state {
                                view.phase = None;
                                view.actions = Default::default();
                            }
                            view.job = job.clone();
                        }
                        self.as_mut().opened_changed();
                        self.send(Command::View(job.id.clone()));
                        if job.state == State::Done {
                            self.as_mut().load_duplicates();
                        }
                        if self.failed.rows.len() < ISSUE_PAGE {
                            self.as_mut().request_issues(true, None);
                        }
                        if self.notices.rows.len() < ISSUE_PAGE {
                            self.as_mut().request_issues(false, None);
                        }
                    } else {
                        self.as_mut().load_open();
                    }
                } else if job.state == State::Done && !self.open_id.is_empty() {
                    // Another import can add copies of these items.
                    self.as_mut().load_duplicates();
                }
                let row = text(&job_row(&job));
                self.job_changed(row);
            }
            Notice::Progress {
                job_id,
                generation,
                phase,
                progress,
            } => {
                let mut failed_before = None;
                let mut import_advanced = false;
                {
                    let mut state = self.as_mut().rust_mut();
                    let state = &mut *state;
                    for view in state.snapshot.jobs.iter_mut().chain(&mut state.open) {
                        if view.job.id == job_id
                            && view.job.generation == generation
                            && view.job.state == State::Running
                        {
                            view.phase = Some(phase);
                            if let Some(progress) = progress
                                && view
                                    .job
                                    .progress
                                    .is_none_or(|shown| progress.cursor >= shown.cursor)
                            {
                                import_advanced |= view.job.payload.kind() == Kind::Import
                                    && view.job.progress != Some(progress);
                                failed_before =
                                    Some(view.job.progress.map_or(0, |progress| progress.failed));
                                view.job.progress = Some(progress);
                            }
                        }
                    }
                }
                self.as_mut().active_changed();
                if phase.code() == "updating" && job_id == self.update_open_id {
                    self.send(Command::View(job_id.clone()));
                }
                if job_id == self.open_id {
                    self.as_mut().opened_changed();
                    if import_advanced {
                        self.as_mut().load_import_activity();
                    }
                    // Later pages load when the owner asks for them.
                    if progress.is_some()
                        && failed_before != progress.map(|progress| progress.failed)
                        && self.failed.rows.len() < ISSUE_PAGE
                        && self.open.as_ref().is_some_and(|view| {
                            !matches!(
                                view.job.payload.kind(),
                                Kind::Analyze | Kind::Review | Kind::Concepts
                            )
                        })
                    {
                        self.as_mut().request_issues(true, None);
                    }
                }
            }
            Notice::Snapshot(snapshot) => {
                let open = snapshot
                    .jobs
                    .iter()
                    .find(|view| view.job.id == self.open_id)
                    .cloned();
                let opened = open.as_ref().is_some_and(|incoming| {
                    self.open
                        .as_ref()
                        .is_none_or(|shown| !stale_job(&incoming.job, &shown.job))
                });
                {
                    let mut state = self.as_mut().rust_mut();
                    state.snapshot = snapshot;
                    if opened {
                        state.open = open;
                    }
                }
                self.as_mut().active_changed();
                if opened {
                    self.opened_changed();
                }
            }
        }
    }

    fn checked(mut self: Pin<&mut Self>, result: Result<Selection, Interruption>) {
        let target = self.as_mut().rust_mut().replacing.take();
        if let Some(target) = target {
            let error = result.as_ref().err().copied();
            if let Ok(selection) = result {
                self.send(Command::Act {
                    id: target.id.clone(),
                    generation: target.generation,
                    act: Act::Choose(selection),
                });
            }
            if target.id == self.open_id {
                self.as_mut().rust_mut().replace_error = error;
                self.opened_changed();
            }
            return;
        }
        let remember = match &result {
            Ok(Selection::Folder(path)) if self.remember_folder => Some(path.clone()),
            _ => None,
        };
        {
            let mut state = self.as_mut().rust_mut();
            state.checking = false;
            match result {
                Ok(selection) => {
                    state.selection = Some(selection);
                    state.selection_error = None;
                }
                Err(reason) => {
                    state.selection = None;
                    state.selection_error = Some(reason);
                }
            }
        }
        if let Some(path) = remember {
            self.update_recent_folders(RecentFolderChange::Remember(path));
        } else {
            self.setup_changed();
        }
    }
}

#[cfg(test)]
pub(crate) fn verify_queued_delivery(app: &cxx_qt_lib::QCoreApplication) {
    use crate::job_worker::Sink;
    use agr_domain::browse::{Duplicate, Position, Row};
    use cxx_qt::casting::Downcast;
    use cxx_qt_lib::{QByteArray, QQmlApplicationEngine, QUrl};
    use std::{
        ptr::{self, NonNull},
        sync::{
            Arc,
            atomic::{AtomicPtr, AtomicU64, Ordering},
            mpsc,
        },
        thread,
        time::Duration,
    };

    let mut engine = QQmlApplicationEngine::new();
    let created = Arc::new(AtomicPtr::new(ptr::null_mut()));
    let capture = Arc::clone(&created);
    let _connection = engine.pin_mut().on_object_created(move |_, object, _| {
        capture.store(object, Ordering::Relaxed);
    });
    engine.pin_mut().load_data(
        &QByteArray::from("import AgenticGraphRag\nJobController {}"),
        &QUrl::default(),
    );
    let mut object = NonNull::new(created.load(Ordering::Relaxed)).expect("job controller");
    let mut with_controller = |f: &mut dyn FnMut(Pin<&mut ffi::JobController>)| {
        // The engine owns this object. Access stays on its Qt thread.
        let object = unsafe { Pin::new_unchecked(object.as_mut()) };
        f(object.downcast_pin().expect("JobController"));
    };
    let (sender, commands) = mpsc::channel();
    connect(Some(sender));
    let receive = || {
        commands
            .recv_timeout(Duration::from_secs(2))
            .expect("job command")
    };
    with_controller(&mut |controller| controller.attach());
    let Command::Attach(sink) = receive() else {
        panic!("expected a receiver");
    };
    let sink: Arc<Sink> = Arc::new(sink);
    let deliver = |update: Update| {
        let sink = sink.clone();
        thread::spawn(move || sink(update)).join().expect("deliver");
        app.process_events();
    };
    let parse = |value: QString| serde_json::from_str::<Value>(&value.to_string()).unwrap();
    let state = |epoch, library: &str, state| Update::State {
        epoch,
        library_id: library.into(),
        state,
    };
    let job = |id: &str, created: u64| {
        let request = Request {
            id: id.into(),
            account: Account::new("owner@example.com").unwrap(),
            payload: Payload::import(Selection::Folder("/private/export".into())),
            limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
        };
        Job::new(request, None, created)
    };
    let changed = |epoch, job: Job| Update::Notice {
        epoch,
        notice: Notice::Changed(Box::new(job)),
        hidden_from_history: false,
    };
    let ids = |controller: Pin<&mut ffi::JobController>| {
        parse(controller.history())["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };

    deliver(state(1, "one", "ready"));
    deliver(Update::ImportAccounts {
        epoch: 1,
        addresses: vec!["owner@gmail.com".into(), "other@example.com".into()],
    });
    deliver(Update::ImportAccounts {
        epoch: 0,
        addresses: vec![],
    });
    with_controller(&mut |controller| {
        assert_eq!(
            parse(controller.setup())["accountHistory"],
            json!(["owner@gmail.com", "other@example.com"])
        );
    });
    with_controller(&mut |controller| {
        controller.remove_recent_account(&QString::from("OWNER@GMAIL.COM"));
    });
    let Command::RemoveRecentAccount { epoch, key } = receive() else {
        panic!("expected recent account removal");
    };
    assert_eq!(epoch, 1);
    assert_eq!(key.as_deref(), Some("owner@gmail.com"));
    deliver(Update::RecentAccountChanged {
        epoch: 0,
        addresses: Some(vec![]),
    });
    with_controller(&mut |controller| {
        assert_eq!(parse(controller.setup())["accountHistoryPending"], true);
    });
    deliver(Update::RecentAccountChanged {
        epoch: 1,
        addresses: None,
    });
    with_controller(&mut |mut controller| {
        let setup = parse(controller.setup());
        assert_eq!(
            setup["accountHistory"],
            json!(["owner@gmail.com", "other@example.com"])
        );
        assert_eq!(setup["accountHistoryError"], true);
        controller
            .as_mut()
            .remove_recent_account(&QString::from("OWNER@GMAIL.COM"));
    });
    assert!(matches!(
        receive(),
        Command::RemoveRecentAccount { epoch: 1, .. }
    ));
    deliver(Update::RecentAccountChanged {
        epoch: 1,
        addresses: Some(vec!["other@example.com".into()]),
    });
    with_controller(&mut |controller| {
        assert_eq!(
            parse(controller.setup())["accountHistory"],
            json!(["other@example.com"])
        );
    });
    deliver(Update::History {
        kind: Kind::Import,
        epoch: 1,
        rows: vec![job("b", 2)],
        first: true,
    });
    deliver(changed(1, job("c", 3)));
    // This job belongs to a page that is not loaded.
    deliver(changed(1, job("a", 1)));
    // An update from an earlier opening of the library.
    deliver(changed(0, job("d", 4)));
    with_controller(&mut |controller| assert_eq!(ids(controller), ["c", "b"]));

    // Only the newest selection check counts, and Cancel keeps the old one.
    let paths = |path: &str| text(&json!([path]));
    with_controller(&mut |mut controller| {
        controller.as_mut().choose_export(&paths("/private/old"));
        controller.as_mut().choose_export(&paths("/private/new"));
        controller.as_mut().choose_export(&text(&json!([])));
    });
    let mut requests = vec![];
    for _ in 0..2 {
        let Command::Check { request, .. } = receive() else {
            panic!("expected a check");
        };
        requests.push(request);
    }
    deliver(Update::Checked {
        request: requests[1],
        result: Ok(Selection::Folder("/private/new".into())),
    });
    deliver(Update::Checked {
        request: requests[0],
        result: Err(Interruption::MissingPart),
    });
    let Command::RecentFolders(RecentFolderChange::Remember(folder)) = receive() else {
        panic!("expected a recent folder write");
    };
    assert_eq!(folder, "/private/new");
    deliver(Update::RecentFolders(Some(vec![folder])));
    with_controller(&mut |controller| {
        controller.remove_recent_folder(&QString::from("/private/new"));
    });
    assert!(matches!(
        receive(),
        Command::RecentFolders(RecentFolderChange::Remove(_))
    ));
    deliver(Update::RecentFolders(None));
    with_controller(&mut |mut controller| {
        let setup = parse(controller.setup());
        assert_eq!(setup["folderHistory"], json!(["/private/new"]));
        assert_eq!(setup["folderHistoryError"], true);
        controller.as_mut().choose_export(&paths("/private/new"));
        controller.remove_recent_folder(&QString::default());
    });
    let Command::Check { request, .. } = receive() else {
        panic!("expected selection check");
    };
    assert!(matches!(
        receive(),
        Command::RecentFolders(RecentFolderChange::Clear)
    ));
    deliver(Update::Checked {
        request,
        result: Ok(Selection::Folder("/private/new".into())),
    });
    deliver(Update::RecentFolders(Some(vec![])));
    assert!(commands.try_recv().is_err());
    let owner = QString::from("owner");
    with_controller(&mut |mut controller| {
        let setup = parse(controller.setup());
        assert_eq!(setup["names"], json!(["new"]));
        assert_eq!(setup["folderHistory"], json!([]));
        assert_eq!(setup["error"], Value::Null);
        // No AI task is enabled yet, so a job needs no calls.
        assert_eq!(setup["callLimit"], json!(10_000));
        assert_eq!(setup["estimate"], Value::Null);
        let limit = QString::from("25");
        let off = QString::default();
        controller
            .as_mut()
            .start(&owner, &QString::from("0"), false, &off);
        // Each limit is checked before anything is sent.
        for refused in ["0", "x", "10000001"] {
            let refused = QString::from(refused);
            controller.as_mut().start(&owner, &limit, true, &refused);
        }
        assert_eq!(parse(controller.setup())["pendingLimit"], Value::Null);
        assert_eq!(
            parse(controller.setup())["followUp"],
            json!({"estimate": null, "webSearch": false})
        );
        let follow_up = QString::from("7");
        controller.as_mut().start(&owner, &limit, true, &follow_up);
        assert_eq!(parse(controller.setup())["pendingFollowUp"], json!(7));
        assert_eq!(parse(controller.setup())["pendingLimit"], json!(25));
        assert_eq!(parse(controller.setup())["pendingReimport"], json!(true));
        controller.as_mut().start(&owner, &limit, false, &off);
        // A delayed reply must leave the original import request intact.
        controller
            .as_mut()
            .choose_export(&paths("/private/another"));
        controller.start(
            &QString::from("another@example.com"),
            &QString::from("500"),
            false,
            &off,
        );
    });
    // Repeating an unconfirmed start names the same job.
    let mut started = vec![];
    for _ in 0..3 {
        let Command::Start(request) = receive() else {
            panic!("expected a start");
        };
        assert_eq!(request.limit, 25);
        assert!(request.payload.reimports_removed_photos());
        assert_eq!(request.payload.follow_up(), Some(7));
        assert_eq!(request.account.address, "owner@gmail.com");
        assert_eq!(
            request.payload.export(),
            Some(&Selection::Folder("/private/new".into()))
        );
        started.push(request.id);
    }
    assert!(started.iter().all(|id| *id == started[0]));
    deliver(Update::Started(job("older", 4)));
    with_controller(&mut |controller| {
        assert_eq!(parse(controller.setup())["pendingLimit"], json!(25));
    });
    deliver(Update::Started(job(&started[0], 5)));
    with_controller(&mut |controller| {
        assert_eq!(parse(controller.setup())["names"], json!([]));
        assert_eq!(parse(controller.setup())["pendingLimit"], Value::Null);
    });

    // Rows hold names, never the paths behind them. The export folder is
    // exposed on purpose as sourcePath so account messages can name it.
    with_controller(&mut |controller| {
        let history = parse(controller.history());
        let rows = history["rows"].as_array().unwrap();
        for row in rows {
            for name in row["names"].as_array().unwrap() {
                assert!(!name.as_str().unwrap().contains('/'));
            }
        }
    });
    // A repeated readiness check keeps the upgrade explanation.
    let explained = |controller: Pin<&mut ffi::JobController>| {
        parse(controller.queue())["upgradeError"] == "backup_required"
    };
    deliver(state(1, "one", "upgrade_required"));
    deliver(Update::UpgradeFailed("backup_required"));
    deliver(state(1, "one", "upgrade_required"));
    with_controller(&mut |controller| assert!(explained(controller)));
    deliver(state(1, "one", "upgrading"));
    with_controller(&mut |controller| assert!(!explained(controller)));

    // Only the open import's copies show, and opening another one drops them.
    let copies = |id: &str, request, media: &[&str], after, total| Update::Duplicates {
        epoch: 1,
        id: id.into(),
        request,
        after,
        root: "/private/library".into(),
        page: Some(Duplicates {
            rows: media
                .iter()
                .map(|media| Duplicate {
                    row: Row {
                        viewer: None,
                        position: Position {
                            id: (*media).into(),
                            instant_ms: None,
                        },
                        kind: "photo".into(),
                        title: None,
                        filename: "/private/name.jpg".into(),
                        local_time: None,
                        thumbnail: None,
                        historical: false,
                        accounts: vec![],
                    },
                    differs: false,
                })
                .collect(),
            total,
            other_accounts: 1,
        }),
    };
    let shown = |controller: &ffi::JobController| {
        let page = parse(controller.duplicates());
        let rows = page["rows"].as_array().unwrap();
        let ids: Vec<_> = rows.iter().map(|row| row["id"].as_str().unwrap()).collect();
        (page["ready"] == true, ids.join(" "))
    };
    with_controller(&mut |controller| controller.open(&QString::from("c")));
    let request = |id| loop {
        if let Command::Duplicates {
            id: opened,
            request,
            after: None,
        } = receive()
        {
            assert_eq!(opened, id);
            break request;
        }
    };
    let first = request("c");
    deliver(copies("b", first, &["other"], None, 1));
    with_controller(&mut |controller| assert_eq!(shown(&controller), (false, String::new())));
    deliver(copies("c", first, &["z", "y"], None, 3));
    let after = |id: &str| {
        Some(Position {
            id: id.into(),
            instant_ms: None,
        })
    };
    deliver(copies("c", first, &["y", "x"], after("y"), 3));
    deliver(copies("c", first, &["repeated"], after("y"), 4));
    with_controller(&mut |controller| {
        assert_eq!(shown(&controller), (true, "z y x".into()));
        assert!(!controller.duplicates().to_string().contains("/private"));
        controller.open(&QString::from("b"));
    });
    request("b");
    with_controller(&mut |controller| assert_eq!(shown(&controller), (false, String::new())));
    with_controller(&mut |controller| controller.open(&QString::from("c")));
    let reopened = request("c");
    deliver(copies("c", first, &["old"], None, 1));
    with_controller(&mut |controller| assert_eq!(shown(&controller), (false, String::new())));

    let ids_on_page: Vec<_> = (0..DUPLICATE_PAGE).map(|i| i.to_string()).collect();
    let ids_on_page: Vec<_> = ids_on_page.iter().map(String::as_str).collect();
    deliver(copies(
        "c",
        reopened,
        &ids_on_page,
        None,
        DUPLICATE_PAGE as u64,
    ));
    with_controller(&mut |controller| {
        let page = parse(controller.duplicates());
        assert_eq!(page["rows"].as_array().unwrap().len(), DUPLICATE_PAGE);
        assert_eq!(page["more"], false);
    });

    // A late issue page must not put a removed item's private path back.
    let issue_page = |request| Update::Issues {
        epoch: 1,
        id: "c".into(),
        request,
        failed: true,
        first: true,
        rows: Some(vec![IssueRow {
            key: "private".into(),
            position: 1,
            code: "unreadable".into(),
            path: Some("removed.jpg".into()),
            analysis_cause: None,
        }]),
    };
    let mut old = 0;
    with_controller(&mut |controller| old = controller.issues_request);
    deliver(issue_page(old));
    with_controller(&mut |mut controller| {
        assert!(controller.issues().to_string().contains("removed.jpg"));
        controller.as_mut().refresh_reports();
        assert_eq!(shown(&controller), (false, String::new()));
        assert!(controller.failed.rows.is_empty());
    });
    deliver(issue_page(old));
    deliver(copies("c", reopened, &["removed"], None, 1));
    with_controller(&mut |controller| {
        assert!(controller.failed.rows.is_empty());
        assert_eq!(shown(&controller), (false, String::new()));
    });

    // Activity Details and Statistics follow the open import.
    let view = |id: &str| Update::View {
        epoch: 1,
        id: id.into(),
        view: Some(View {
            job: job(id, 3),
            position: None,
            phase: None,
            actions: Default::default(),
        }),
    };
    let item_request = || loop {
        if let Command::ImportItem { request, step, .. } = receive() {
            break (request, step);
        }
    };
    let item = |request, id: &str| Update::ImportItem {
        epoch: 1,
        id: "c".into(),
        request,
        root: "/private/library".into(),
        item: Some(Box::new(ItemRead {
            item: ImportItem {
                activity: agr_library::ImportActivity {
                    text: Some(agr_library::ImportText {
                        id: id.into(),
                        title: String::new(),
                        description: String::new(),
                    }),
                    ..Default::default()
                },
                ..Default::default()
            },
            requests: None,
            selection: None,
        })),
    };
    deliver(view("c"));
    with_controller(&mut |controller| {
        controller.show_import_item(&QString::from("open"), &QString::default());
    });
    deliver(item(item_request().0, "first"));
    // A newer item is on its way when the owner stops on this one.
    deliver(view("c"));
    let (late, step) = item_request();
    assert_eq!(step, Step::Latest);
    with_controller(&mut |controller| controller.pause_import_item());
    let (_, step) = item_request();
    assert_eq!(step, Step::At("first".into()), "only to enable Next");
    deliver(item(late, "second"));
    with_controller(&mut |controller| {
        assert_eq!(parse(controller.import_item())["text"]["id"], "first");
    });

    let statistics_request = || loop {
        if let Command::Statistics { request, .. } = receive() {
            break request;
        }
    };
    let figures = |request| Update::Statistics {
        epoch: 1,
        id: "c".into(),
        request,
        statistics: Some(Box::new(Statistics {
            requests: agr_ai::exchanges::figures::Figures {
                complete: true,
                ..Default::default()
            },
            ..Default::default()
        })),
    };
    with_controller(&mut |mut controller| {
        controller.as_mut().load_statistics();
        // The import ended after the first read began.
        controller.load_statistics();
    });
    deliver(figures(statistics_request()));
    let last = statistics_request();
    // A removal drops the reply on its way, so the figures are read again.
    with_controller(&mut |mut controller| {
        controller.as_mut().rust_mut().statistics = None;
        controller.refresh_reports();
    });
    let again = statistics_request();
    assert!(again > last);
    deliver(figures(again));
    with_controller(&mut |mut controller| {
        let shown = parse(controller.statistics());
        assert_eq!(shown["ready"], true);
        assert_eq!(shown["speeds"].as_array().unwrap().len(), 4);
        assert_eq!(shown["speedsWithoutSleep"].as_array().unwrap().len(), 4);
        assert_eq!(shown["paces"].as_array().unwrap().len(), 2);
        assert!(!controller.statistics_pending);
        let changes = Arc::new(AtomicU64::new(0));
        let counted = changes.clone();
        let _connection = controller.as_mut().on_import_item_changed(move |_| {
            counted.fetch_add(1, Ordering::Relaxed);
        });
        controller.as_mut().open(&QString::from("b"));
        assert_eq!(
            changes.load(Ordering::Relaxed),
            1,
            "the window drops the other import's item"
        );
        assert_eq!(parse(controller.import_item())["text"], Value::Null);
        controller.close_import_item();
    });

    // An analysis can record another failure while a page is in flight.
    let mut analysis = job("analysis", 10);
    analysis.payload = Payload::Analyze {
        account_id: None,
        all: false,
        estimated_items: 150,
        follow_up: None,
    };
    analysis.calls.failed = ISSUE_PAGE as u64;
    with_controller(&mut |controller| controller.open(&QString::from("analysis")));
    let page_request = |position| loop {
        if let Command::Issues {
            id,
            request,
            failed: true,
            after,
        } = receive()
            && id == "analysis"
        {
            assert_eq!(after.map(|row| row.position), position);
            break request;
        }
    };
    let initial = page_request(None);
    deliver(changed(1, analysis.clone()));
    let analysis_issue = |position| IssueRow {
        key: format!("issue-{position}"),
        position,
        code: "analysis_failed".into(),
        path: None,
        analysis_cause: Some("request_failed".into()),
    };
    let analysis_page = |request, first, rows| Update::Issues {
        epoch: 1,
        id: "analysis".into(),
        request,
        failed: true,
        first,
        rows,
    };
    let end = ISSUE_PAGE as i64;
    deliver(analysis_page(
        initial,
        true,
        Some((1..=end).map(analysis_issue).collect()),
    ));
    with_controller(&mut |controller| {
        assert_eq!(controller.failed.rows.len(), ISSUE_PAGE);
        assert!(!controller.failed.more);
    });
    analysis.calls.failed += 1;
    deliver(changed(1, analysis.clone()));
    with_controller(&mut |controller| controller.more_issues(true));
    let next = page_request(Some(end));
    analysis.calls.failed += 1;
    deliver(changed(1, analysis));
    deliver(analysis_page(next, false, None));
    with_controller(&mut |controller| {
        assert_eq!(controller.failed.rows.len(), ISSUE_PAGE);
        assert!(controller.failed.error);
        controller.more_issues(true);
    });
    let retry = page_request(Some(end));
    deliver(analysis_page(
        retry,
        false,
        Some(vec![analysis_issue(end + 1), analysis_issue(end + 2)]),
    ));
    with_controller(&mut |controller| {
        assert_eq!(controller.failed.rows.len(), ISSUE_PAGE + 2);
        assert!(!controller.failed.more);
        assert!(!controller.failed.error);
    });

    // Live checkpoints do not follow the selection or wait for a View reply.
    let mut foreground = job("foreground", 11);
    foreground.payload = Payload::Update {
        account_id: "owner".into(),
        start_item: "start".into(),
        follow_up: None,
    };
    foreground.state = State::Running;
    deliver(Update::Started(foreground.clone()));
    with_controller(&mut |controller| controller.open_update(&QString::from("old-session")));
    let checkpoint = |epoch, generation, step| Update::Checkpoint {
        epoch,
        id: foreground.id.clone(),
        generation,
        checkpoint: UpdateCheckpoint {
            step,
            anchor: format!("slide-{step}"),
            occurrence: None,
            added: step,
            matched: 0,
            suppressed: 0,
            failed: 0,
        },
    };
    deliver(checkpoint(1, 0, 3));
    deliver(checkpoint(1, 0, 1));
    deliver(checkpoint(1, 1, 5));
    deliver(checkpoint(0, 0, 6));
    with_controller(&mut |controller| {
        assert_eq!(
            parse(controller.slideshow())["session"]["updateProgress"]["processed"],
            3
        );
        assert_eq!(parse(controller.opened_update())["id"], "old-session");
        controller.open_update(&QString::from("foreground"));
    });
    deliver(Update::View {
        epoch: 1,
        id: foreground.id.clone(),
        view: Some(View {
            job: foreground.clone(),
            position: None,
            phase: None,
            actions: Default::default(),
        }),
    });
    with_controller(&mut |controller| {
        assert_eq!(
            parse(controller.opened_update())["job"]["updateProgress"]["processed"],
            3
        );
    });
    let Update::Checkpoint {
        checkpoint: saved, ..
    } = checkpoint(1, 0, 3)
    else {
        unreachable!();
    };
    foreground.checkpoint = Some(Box::new(saved));
    foreground.state = State::Done;
    deliver(changed(1, foreground.clone()));
    deliver(Update::Checkpoint {
        epoch: 1,
        id: foreground.id.clone(),
        generation: 0,
        checkpoint: UpdateCheckpoint {
            step: 4,
            ..*foreground.checkpoint.unwrap()
        },
    });
    with_controller(&mut |controller| {
        let active = &parse(controller.slideshow())["session"];
        assert_eq!(active["state"], "done");
        assert_eq!(active["updateProgress"]["processed"], 3);
    });

    // Organizing labels keeps its start, counts labels again, and has a history.
    with_controller(&mut |mut controller| {
        controller.as_mut().estimate_concepts();
        controller.as_mut().estimate_concepts();
        controller.as_mut().start_concepts(true, &"30".into());
        controller.start_concepts(false, &"9".into());
    });
    let (mut requests, mut starts) = (vec![], vec![]);
    while let Ok(command) = commands.recv_timeout(Duration::from_millis(100)) {
        match command {
            Command::EstimateConcepts(request) => requests.push(request),
            Command::StartConcepts { id, all, limit } => starts.push((id, all, limit)),
            _ => {}
        }
    }
    assert_eq!(starts.len(), 2);
    assert_eq!(starts[0], starts[1]);
    assert_eq!((starts[0].1, starts[0].2), (true, 30));
    let estimate = |request, value| Update::ConceptsEstimate {
        epoch: 1,
        request,
        value,
    };
    deliver(estimate(requests[0], Some(json!({"late": true}))));
    with_controller(&mut |controller| {
        let setup = parse(controller.concepts_setup());
        assert!(setup["estimate"].is_null());
        assert_eq!(setup["pending"], json!({"all": true, "limit": 30}));
    });
    deliver(estimate(requests[1], None));
    with_controller(&mut |controller| {
        assert_eq!(parse(controller.concepts_setup())["estimateFailed"], true);
    });
    deliver(estimate(
        requests[1],
        Some(json!({"waiting": {"labels": 3}})),
    ));
    let mut concepts = job(&starts[0].0, 11);
    concepts.payload = Payload::Concepts {
        all: true,
        estimated_labels: 3,
        estimated_calls: 1,
    };
    deliver(Update::Started(concepts.clone()));
    deliver(changed(1, concepts));
    with_controller(&mut |controller| {
        let setup = parse(controller.concepts_setup());
        assert_eq!(setup["estimate"]["waiting"]["labels"], 3);
        assert!(setup["pending"].is_null());
        let history = parse(controller.concepts_history());
        assert_eq!(history["rows"][0]["kind"], "concepts");
        assert_eq!(history["rows"][0]["conceptsAll"], true);
        assert_eq!(
            parse(controller.analysis_history())["rows"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|row| row["kind"] == "concepts")
                .count(),
            0
        );
    });
    while commands.try_recv().is_ok() {}

    // A review keeps its start until the queue confirms it, and undoes in batches.
    let scope = r#"{"account":"","all":true,"from":"2026-01-01","to":""}"#;
    with_controller(&mut |mut controller| {
        controller
            .as_mut()
            .start_review(&scope.into(), &"40".into());
        controller.start_review(&"{}".into(), &"9".into());
    });
    let mut starts = Vec::new();
    while let Ok(command) = commands.recv_timeout(Duration::from_millis(100)) {
        if let Command::StartReview { id, scope, limit } = command {
            starts.push((id, scope, limit));
        }
    }
    assert_eq!(starts.len(), 2);
    assert_eq!((&starts[0].0, starts[0].2), (&starts[1].0, 40));
    assert_eq!(starts[0].1, starts[1].1);
    let mut review = job(&starts[0].0, 12);
    review.payload = Payload::Review {
        scope: starts.remove(0).1,
        estimated_items: 1,
        estimated_calls: 1,
    };
    let id = QString::from(review.id.as_str());
    deliver(Update::Started(review.clone()));
    with_controller(&mut |mut controller| {
        assert!(parse(controller.review_setup())["pending"].is_null());
        controller
            .as_mut()
            .open_review_changes(&id, &QString::default());
    });
    let Command::ReviewChanges { request, .. } = receive() else {
        panic!("expected a page of changes");
    };
    // Rows that change during a read are read again, once.
    review.state = State::Running;
    deliver(changed(1, review.clone()));
    deliver(changed(1, review.clone()));
    let page = |request, epoch| Update::ReviewChanges {
        epoch,
        request,
        before: None,
        page: Some(json!({"rows": [{"id": "x", "sequence": 1}], "counts": [["added", 1]]})),
    };
    deliver(page(request, 0));
    assert!(commands.try_recv().is_err());
    deliver(page(request, 1));
    let Command::ReviewChanges { request, .. } = receive() else {
        panic!("expected a newer page of changes");
    };
    deliver(page(request, 1));
    assert!(commands.try_recv().is_err());
    with_controller(&mut |mut controller| {
        assert_eq!(parse(controller.review_changes())["rows"][0]["id"], "x");
        controller.as_mut().undo_review(&id, &QString::default());
    });
    let undone = |key: &str, next| Update::ReviewUndone {
        epoch: 1,
        key: key.into(),
        result: Some(agr_library::Undone {
            changes: 2,
            restored: 2,
            skipped: 1,
            next,
        }),
    };
    let Command::UndoReview {
        key, before: None, ..
    } = receive()
    else {
        panic!("expected the first batch");
    };
    deliver(undone(&key, Some(5)));
    let Command::UndoReview {
        before: Some(5), ..
    } = receive()
    else {
        panic!("expected the next batch");
    };
    // The review cannot resume between two batches.
    with_controller(&mut |controller| controller.resume(&id, 0));
    assert!(commands.try_recv().is_err());
    // A lost reply repeats the same batch under the same key.
    deliver(Update::ReviewUndone {
        epoch: 1,
        key: key.clone(),
        result: None,
    });
    with_controller(&mut |controller| controller.undo_review(&id, &QString::default()));
    let Command::ReviewChanges { .. } = receive() else {
        panic!("expected the changes again");
    };
    let Command::UndoReview {
        key: again,
        before: Some(5),
        ..
    } = receive()
    else {
        panic!("expected the same batch");
    };
    assert_eq!(again, key);
    deliver(undone(&key, None));
    with_controller(&mut |controller| {
        let undo = &parse(controller.review_changes())["undo"];
        assert_eq!(
            (&undo["state"], &undo["undone"], &undo["skipped"]),
            (&json!("done"), &json!(4), &json!(2))
        );
    });

    // Another library drops every row.
    deliver(state(2, "two", "ready"));
    with_controller(&mut |mut controller| {
        assert!(ids(controller.as_mut()).is_empty());
        controller.close();
    });
    deliver(changed(2, job("late", 9)));
    with_controller(&mut |controller| assert!(ids(controller).is_empty()));
    drop(engine);
    sink(changed(2, job("after", 10)));
    connect(None);
}

#[cfg(test)]
#[test]
fn activity_details_asks_for_a_photo_once_per_size() {
    let original = |path: &str| Original {
        path: path.into(),
        locator: path.into(),
        bytes: 1,
        digest: agr_domain::import::Digest::of(path.as_bytes()),
    };
    let mut photo = ShownPhoto::default();
    assert_eq!(photo.want(0, true, 6000), None, "nothing is shown");
    photo.reset(Some(original("a")));
    assert_eq!(photo.want(1200, true, 6000), Some(1200));
    assert_eq!(photo.want(1000, true, 6000), None);
    assert_eq!(photo.want(0, true, 6000), Some(6000));
    assert_eq!(
        photo.want(9000, true, 6000),
        None,
        "never larger than the photo"
    );
    photo.image = Some(import_photos::Image::new(vec![1], [3000, 1500]));
    let size = |photo: &ShownPhoto| {
        let json = photo.json();
        (json["width"].as_f64(), json["height"].as_f64())
    };
    assert_eq!(size(&photo), (Some(6000.0), Some(3000.0)));
    // Turned off, the full size is never rendered and the original goes away.
    let ticket = photo.ticket;
    let limit = agr_domain::media::DESCRIBE_SIDE;
    assert_eq!(photo.want(0, false, 6000), Some(limit));
    assert!(photo.image.is_none() && photo.ticket > ticket);
    assert_eq!(photo.want(0, true, 6000), Some(6000));
    photo.reset(Some(original("b")));
    assert_eq!(photo.want(0, true, 30_000), Some(TEXTURE_SIDE));
    photo.reset(Some(original("c")));
    assert_eq!(photo.want(1200, true, 300), Some(300), "a small photo");
}

#[test]
fn activity_details_stays_on_a_paused_item() {
    let read = |id: &str, next: bool| {
        Box::new(ItemRead {
            item: ImportItem {
                activity: agr_library::ImportActivity {
                    text: Some(agr_library::ImportText {
                        id: id.into(),
                        title: String::new(),
                        description: String::new(),
                    }),
                    ..Default::default()
                },
                next,
                ..Default::default()
            },
            requests: None,
            selection: None,
        })
    };
    let at = |id: &str| Some(Step::At(id.into()));
    let root = Path::new("/library");
    // Opened on the newest item, it follows. Opened on an older one, it stays.
    for (next, refresh) in [(false, Some(Step::Latest)), (true, None)] {
        let mut view = ItemView::default();
        view.opening = true;
        view.asked = Some("a".into());
        view.show(root, read("a", next));
        assert_eq!((view.following, view.refresh()), (!next, refresh));
    }
    let mut view = ItemView::default();
    view.show(root, read("a", false));
    assert_eq!(view.refresh(), at("a"), "only to enable Next");
    view.asked = Some("a".into());
    view.show(root, read("a", false));
    assert!(!view.following, "a refresh keeps the pause");
    view.asked = Some("a".into());
    view.show(root, read("b", false));
    assert!(view.following, "a removed item gives way to the newest");
    let request = view.request;
    view.clear();
    assert!(view.request > request && view.shown.is_none() && view.following);
}

#[test]
fn held_preview_stays_registered_until_the_card_moves_on() {
    use agr_domain::browse::Row;

    let asset = |digest: &str| ThumbnailRef {
        digest: digest.into(),
        recipe: 1,
        bytes: 1,
    };
    let activity = |digest: &str| agr_library::ImportActivity {
        photo: Some(Row {
            position: Position {
                id: digest.into(),
                instant_ms: None,
            },
            viewer: None,
            accounts: vec![],
            filename: "photo.jpg".into(),
            title: None,
            kind: "photo".into(),
            local_time: None,
            thumbnail: Some(asset(digest)),
            historical: false,
        }),
        text: None,
        source_key: None,
    };
    let mut recent = RecentImport::default();
    let loads = |recent: &RecentImport| {
        ["a", "b", "c"].map(|digest| {
            let version = browse_images::version(&asset(digest));
            browse_images::browse_thumbnail_registered(recent.images, &version)
        })
    };
    recent.show(Path::new("/library"), activity("a"));
    recent.hold();
    recent.show(Path::new("/library"), activity("b"));
    recent.show(Path::new("/library"), activity("c"));
    assert_eq!(loads(&recent), [true, false, true]);
    recent.hold();
    recent.show(Path::new("/library"), activity("c"));
    assert_eq!(loads(&recent), [false, false, true]);
}
