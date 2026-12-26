//! App actions and their keyboard shortcuts.
//! `docs/ux-actions.md` specifies the actions, and a test compares the two.
//! A binding is Qt portable text, such as `Ctrl+Shift+F`. On macOS `Ctrl` is
//! Command and `Meta` is Control.
use std::collections::{BTreeMap, BTreeSet};

/// The owner's lists by action ID. An empty list means no shortcut.
pub type Overrides = BTreeMap<String, Vec<String>>;

pub struct Action {
    /// Overrides are saved by this ID, so never rename or reuse one.
    pub id: &'static str,
    pub name: &'static str,
    pub context: &'static str,
    pub factory: &'static [&'static str],
    pub explanation: &'static str,
}

const fn action(
    id: &'static str,
    name: &'static str,
    context: &'static str,
    factory: &'static [&'static str],
    explanation: &'static str,
) -> Action {
    Action {
        id,
        name,
        context,
        factory,
        explanation,
    }
}

#[rustfmt::skip]
pub const ACTIONS: &[Action] = &[
    action("open_settings", "Open Settings", "App", &["Ctrl+,"], "Open or raise the Settings window."),
    action("open_search", "Open Search", "Main window", &[], "Open the Search destination."),
    action("find_photos", "Find photos", "Main window", &["Ctrl+F"], "Open Basic Search in the Search destination and focus the search field."),
    action("ask_a_question", "Ask a question", "Main window", &[], "Open the Ask view in the Search destination and focus the chat composer."),
    action("ask_about_item", "Ask about this item", "Basic Search item details", &[], "Open Ask with the selected photo or video as a visible composer reference, subject to the Ask account scope."),
    action("open_browse", "Open Browse", "Main window", &[], "Open the library timeline."),
    action("open_graph", "Open Traverse", "Main window", &[], "Open the graph destination."),
    action("show_in_graph", "Show in Graph", "Item details", &[], "Focus the selected photo or video in Traverse."),
    action("show_in_browse", "Show in Browse", "Graph details", &[], "Reveal the selected or explicitly invoked supporting media in Browse."),
    action("graph_back", "Back to previous root", "Traverse", &[], "Restore the previous graph scene."),
    action("graph_refocus", "Focus here", "Traverse", &[], "Make the selected node the root."),
    action("graph_expand", "Expand", "Traverse", &[], "Expand the selected or explicitly invoked node across enabled relationship groups."),
    action("graph_collapse", "Collapse", "Traverse", &[], "Collapse that node's expansions while retaining shared branches."),
    action("graph_rearrange", "Rearrange", "Traverse", &[], "Recalculate the current force-directed layout."),
    action("graph_undo", "Reopen closed expansions", "Traverse", &[], "Restore the graph from before the last expansion, if that expansion closed others."),
    action("graph_zoom_in", "Zoom in", "Traverse", &[], "Enlarge the graph view."),
    action("graph_zoom_out", "Zoom out", "Traverse", &[], "Reduce the graph view scale."),
    action("graph_fit", "Fit graph", "Traverse", &[], "Frame the visible graph in the canvas."),
    action("graph_filters", "Graph filters", "Traverse", &[], "Open the shared relationship and entity-category filters."),
    action("graph_layout_radial", "Radial layout", "Traverse", &[], "Switch to the Radial layout."),
    action("graph_layout_force_directed", "Force-directed layout", "Traverse", &[], "Switch to the Force-directed layout."),
    action("open_import", "Open Import", "Main window", &[], "Open the Takeout import destination."),
    action("open_update_library", "Open Update", "Main window", &[], "Open the library update destination."),
    action("open_index", "Open Index", "Main window", &[], "Open the photo indexing destination."),
    action("open_analyze", "Open Analyze", "Main window", &[], "Open the analysis destination."),
    action("open_review", "Open Review", "Main window", &[], "Open Review."),
    action("open_status", "Open Status", "Main window", &[], "Open the account coverage dashboard."),
    action("open_google_photos", "Open Google Photos", "Main window", &[], "Open the embedded Google Photos browser."),
    action("open_update_item", "Open Item", "Update progress", &[], "Open the stopped update’s last saved item, or its starting item if no step was saved, in the embedded browser."),
    action("close_google_photos", "Close Google Photos", "Google Photos browser", &[], "Return to the previous destination while retaining the browser session."),
    action("show_activity", "Show Activity", "Main window", &[], "Expand the bottom pane and show the activity log."),
    action("show_jobs", "Show Jobs", "Main window", &[], "Expand the bottom pane and show running, queued and stopped jobs."),
    action("show_problems", "Show Problems", "Main window", &[], "Expand the bottom pane and show unresolved problems."),
    action("collapse_bottom_pane", "Collapse bottom pane", "Expanded bottom pane", &[], "Collapse the bottom pane to its tab strip."),
    action("resolve_correction_merge", "Resolve corrections…", "Problems", &[], "Choose which owner corrections an interrupted import will carry into the merged record."),
    action("view_progress", "View progress", "Activity, Jobs or Problems entry", &[], "Open the referenced job or update session in its destination."),
    action("find_similar_photos", "Find similar photos", "Item details", &[], "Search for photos similar to the single selected photo, with indexing guidance when its vector is unavailable."),
    action("correct_details", "Correct details…", "Item details or Graph details for a media item or claim", &[], "Open the correction sheet for one photo or video and its findings."),
    action("review_items", "Review…", "Item details or multiple selection", &[], "Open the review setup with the selected items."),
    action("view_review_change", "View change", "Finding in Item details or Graph details", &[], "Open the review change behind a finding."),
    action("remove_from_library", "Remove from library…", "Item details", &[], "Open the confirmation sheet for removing the selected item from the local library."),
    action("remove_selected_from_library", "Remove selected from library…", "Browse or Search selection", &[], "Open the confirmation sheet for removing items from the selected date groups or list results in one job."),
    action("browse_by_theme", "Browse by theme", "Browse", &[], "Show the themes and the items of the selected theme."),
    action("search_for_theme", "Search for this theme", "Browse by theme", &[], "Open Basic Search with the theme's name and account."),
    action("change_concept", "Change concept…", "Browse by theme", &[], "Choose the concept of the selected theme's labels, or none. For a concept, move a label that joined its row."),
    action("organize_labels", "Organize…", "Browse by theme", &[], "Open the setup, progress and history of the job that places labels in concepts."),
    action("start_concepts", "Start organizing labels", "Browse by theme", &[], "Start placing the waiting labels or all labels."),
    action("open_removed_items", "Open Removed items", "Browse", &[], "Show the items removed from the local library."),
    action("allow_reimport", "Allow reimport", "Removed items", &[], "Make the selected removed item eligible for a future import or update."),
    action("new_import", "New import", "Import", &[], "Open the setup for a Takeout import."),
    action("start_import", "Start Import", "Import Photos", &[], "Start importing the selected Takeout export for its source account using the reimport choice from setup."),
    action("continue_without_capture_places", "Continue without capture places…", "Import progress", &[], "Confirm skipping pending and remaining capture-place lookups and requeue the stopped import."),
    action("new_update", "New update", "Update", &[], "Open the setup for a library update."),
    action("start_update", "Start slideshow", "Google Photos browser", &[], "Start app-controlled playback and save the open starting photo first."),
    action("pause_update", "Pause slideshow", "Running foreground update", &[], "Pause playback and settle any operation already dispatched."),
    action("resume_update", "Resume slideshow", "Paused or stopped update in the Google Photos browser", &[], "Recheck the account and visible slide before continuing ingestion."),
    action("new_index", "New index", "Index", &[], "Open the setup for a photo indexing job."),
    action("start_indexing", "Start indexing", "Index setup", &[], "Start indexing eligible photos in the chosen account scope."),
    action("new_analysis", "New analysis", "Analyze", &[], "Open the setup for an analysis."),
    action("start_analysis", "Start analysis", "Analysis setup", &[], "Start analyzing the selected items."),
    action("new_review", "New review", "Review", &[], "Open the setup for a review."),
    action("start_review", "Start review", "Review setup", &[], "Start reviewing the matching items."),
    action("undo_review_change", "Undo", "Review change", &[], "Reverse one change and record that as the owner's decision."),
    action("undo_review", "Undo all changes…", "Selected review", &[], "Open the confirmation sheet for undoing the review's changes."),
    action("stop_update", "Stop slideshow", "Active foreground update", &[], "Stop playback and keep the committed photos."),
    action("stop_job", "Stop", "Selected job", &[], "Stop the running job so it can be resumed later."),
    action("replace_export", "Choose Export…", "Job stopped by an export problem", &[], "Choose the export again for the stopped job."),
    action("resume_job", "Resume", "Selected job", &[], "Put the stopped job at the front of the queue."),
    action("cancel_job", "Cancel job…", "Selected job", &[], "Open the confirmation sheet for ending the job permanently."),
    action("confirm_moves_and_copies", "Confirm moves and copies", "Finished import or update", &[], "Open the possible moves and copies for the job's items."),
    action("confirm_clear_transfers", "Confirm all clear matches…", "Confirm moves and copies", &[], "Open the confirmation sheet for recording every clear match as a move or a copy."),
    action("undo_transfer", "Undo", "Item details or decided moves and copies", &[], "Undo the selected decisions and make their sources current again."),
    action("show_historical_records", "Show historical records", "Main window", &[], "Show or hide records that confirmed moves left behind, in every view."),
];

pub fn find(id: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|action| action.id == id)
}

// Views the owner can be in, one bit each. Two actions overlap when they share
// a view. A running job or a selection never makes a shared shortcut safe.
const SETTINGS: u32 = 1;
const OTHER_WINDOW: u32 = 1 << 1;
const SEARCH: u32 = 1 << 2;
const ASK: u32 = 1 << 3;
const TIMELINE: u32 = 1 << 4;
const THEMES: u32 = 1 << 5;
const REMOVED: u32 = 1 << 6;
const TRAVERSE: u32 = 1 << 7;
const IMPORT_SETUP: u32 = 1 << 8;
const IMPORT_JOB: u32 = 1 << 9;
const UPDATE_SETUP: u32 = 1 << 10;
const UPDATE_JOB: u32 = 1 << 11;
const INDEX_SETUP: u32 = 1 << 12;
const INDEX_JOB: u32 = 1 << 13;
const ANALYZE_SETUP: u32 = 1 << 14;
const ANALYZE_JOB: u32 = 1 << 15;
const REVIEW_SETUP: u32 = 1 << 16;
const REVIEW_JOB: u32 = 1 << 17;
/// Confirm moves and copies, which opens inside Import or Update.
const TRANSFERS: u32 = 1 << 18;
const STATUS: u32 = 1 << 19;
const GOOGLE_PHOTOS: u32 = 1 << 20;

const DETAILS: u32 = SEARCH | TIMELINE | THEMES;
const BROWSE: u32 = TIMELINE | THEMES | REMOVED;
const JOBS: u32 = IMPORT_JOB | UPDATE_JOB | INDEX_JOB | ANALYZE_JOB | REVIEW_JOB | TRANSFERS;
const MAIN: u32 = DETAILS
    | ASK
    | BROWSE
    | TRAVERSE
    | JOBS
    | IMPORT_SETUP
    | UPDATE_SETUP
    | INDEX_SETUP
    | ANALYZE_SETUP
    | REVIEW_SETUP
    | STATUS
    | GOOGLE_PHOTOS;

/// The views of a catalog context, or 0 for a context this list lacks.
fn views(context: &str) -> u32 {
    match context {
        "App" => MAIN | SETTINGS | OTHER_WINDOW,
        "Main window"
        | "Expanded bottom pane"
        | "Problems"
        | "Activity, Jobs or Problems entry"
        | "Job stopped by an export problem" => MAIN,
        "Basic Search item details" => SEARCH,
        "Item details" | "Item details or multiple selection" | "Browse or Search selection" => {
            DETAILS
        }
        "Item details or Graph details for a media item or claim"
        | "Finding in Item details or Graph details" => DETAILS | TRAVERSE,
        "Item details or decided moves and copies" => DETAILS | TRANSFERS,
        "Graph details" | "Traverse" => TRAVERSE,
        "Browse" => BROWSE,
        "Browse by theme" => THEMES,
        "Removed items" => REMOVED,
        "Import" => IMPORT_SETUP | IMPORT_JOB | TRANSFERS,
        "Import Photos" => IMPORT_SETUP,
        "Import progress" => IMPORT_JOB,
        "Update" => UPDATE_SETUP | UPDATE_JOB | TRANSFERS,
        "Update progress" => UPDATE_JOB,
        "Finished import or update" => IMPORT_JOB | UPDATE_JOB,
        "Confirm moves and copies" => TRANSFERS,
        "Index" => INDEX_SETUP | INDEX_JOB,
        "Index setup" => INDEX_SETUP,
        "Analyze" => ANALYZE_SETUP | ANALYZE_JOB,
        "Analysis setup" => ANALYZE_SETUP,
        "Review" => REVIEW_SETUP | REVIEW_JOB,
        "Review setup" => REVIEW_SETUP,
        "Review change" | "Selected review" => REVIEW_JOB,
        // Organize labels runs its jobs in Browse by theme.
        "Selected job" => JOBS | THEMES,
        "Google Photos browser"
        | "Running foreground update"
        | "Active foreground update"
        | "Paused or stopped update in the Google Photos browser" => GOOGLE_PHOTOS,
        _ => 0,
    }
}

fn overlap(one: &Action, other: &Action) -> bool {
    views(one.context) & views(other.context) != 0
}

/// What macOS or a standard command already does with a shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reserved {
    Editing,
    Window,
    System,
}

impl Reserved {
    pub fn code(self) -> &'static str {
        match self {
            Self::Editing => "editing",
            Self::Window => "window",
            Self::System => "system",
        }
    }
}

const EDITING: &[&str] = &[
    "Ctrl+Z",
    "Ctrl+Shift+Z",
    "Ctrl+X",
    "Ctrl+C",
    "Ctrl+V",
    "Ctrl+A",
    "Ctrl+Left",
    "Ctrl+Right",
    "Ctrl+Up",
    "Ctrl+Down",
    "Ctrl+Shift+Left",
    "Ctrl+Shift+Right",
    "Ctrl+Shift+Up",
    "Ctrl+Shift+Down",
    "Ctrl+Backspace",
    "Meta+A",
    "Meta+B",
    "Meta+D",
    "Meta+E",
    "Meta+F",
    "Meta+H",
    "Meta+K",
    "Meta+L",
    "Meta+N",
    "Meta+O",
    "Meta+P",
    "Meta+T",
    "Meta+V",
    "Meta+Y",
];
const WINDOW: &[&str] = &[
    "Ctrl+W",
    "Ctrl+Alt+W",
    "Ctrl+M",
    "Ctrl+Alt+M",
    "Ctrl+Q",
    "Ctrl+H",
    "Ctrl+Alt+H",
    "Ctrl+`",
    "Ctrl+Shift+`",
    "Meta+Ctrl+F",
    "Ctrl+.",
    "Ctrl+Shift+/",
];
const SYSTEM: &[&str] = &[
    "Ctrl+Space",
    "Ctrl+Alt+Space",
    "Meta+Ctrl+Space",
    "Meta+Space",
    "Meta+Alt+Space",
    "Ctrl+Tab",
    "Ctrl+Shift+Tab",
    "Meta+Tab",
    "Meta+Shift+Tab",
    "Ctrl+Shift+3",
    "Ctrl+Shift+4",
    "Ctrl+Shift+5",
    "Meta+Ctrl+Shift+3",
    "Meta+Ctrl+Shift+4",
    "Ctrl+Alt+Esc",
    "Ctrl+Shift+Q",
    "Ctrl+Alt+Shift+Q",
    "Meta+Ctrl+Q",
    "Ctrl+Alt+D",
    "Meta+Ctrl+D",
    "Meta+Up",
    "Meta+Down",
    "Meta+Left",
    "Meta+Right",
    "Ctrl+F5",
    "Ctrl+Alt+F5",
    "Meta+F1",
    "Meta+F2",
    "Meta+F3",
    "Meta+F4",
    "Meta+F5",
    "Meta+F6",
    "Meta+F7",
    "Meta+F8",
];

fn reserved(binding: &str) -> Option<Reserved> {
    [
        (EDITING, Reserved::Editing),
        (WINDOW, Reserved::Window),
        (SYSTEM, Reserved::System),
    ]
    .into_iter()
    .find_map(|(list, kind)| list.contains(&binding).then_some(kind))
}

/// Why a binding cannot be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// It would block typing, or has no key.
    Unsafe,
    Reserved(Reserved),
    Repeated,
    Used(&'static str),
}

/// Splits a binding into modifiers and key, if it has Qt's modifier order.
fn parts(binding: &str) -> Option<(Vec<&str>, &str)> {
    let mut rest = binding;
    let mut modifiers = vec![];
    for modifier in ["Meta", "Ctrl", "Alt", "Shift"] {
        if let Some(next) = rest
            .strip_prefix(modifier)
            .and_then(|next| next.strip_prefix('+'))
        {
            modifiers.push(modifier);
            rest = next;
        }
    }
    // Only the plus key itself may contain a plus. A comma joins key steps.
    let one_key = !rest.is_empty()
        && (rest.chars().count() == 1 || !rest.contains(['+', ',']))
        && !["Meta", "Ctrl", "Control", "Alt", "Shift"].contains(&rest);
    one_key.then_some((modifiers, rest))
}

fn safe(binding: &str) -> bool {
    parts(binding).is_some_and(|(modifiers, key)| {
        modifiers.contains(&"Ctrl")
            || modifiers.contains(&"Meta")
            || key
                .strip_prefix('F')
                .is_some_and(|number| number.parse::<u8>().is_ok_and(|n| (1..=35).contains(&n)))
    })
}

/// A problem with the binding itself, whatever the other actions use.
fn problem(binding: &str) -> Option<Problem> {
    if !safe(binding) {
        return Some(Problem::Unsafe);
    }
    reserved(binding).map(Problem::Reserved)
}

/// The list the owner sees: the saved one, or the factory list.
pub fn current(action: &Action, overrides: &Overrides) -> Vec<String> {
    overrides.get(action.id).cloned().unwrap_or_else(|| {
        action
            .factory
            .iter()
            .map(|&binding| binding.into())
            .collect()
    })
}

/// Checks a new list for one action. Bindings the action already has are not
/// checked again, so the owner can always remove one of several bad ones.
pub fn check(
    action: &Action,
    bindings: &[String],
    overrides: &Overrides,
) -> Result<(), (String, Problem)> {
    let mut seen = BTreeSet::new();
    let had = current(action, overrides);
    for binding in bindings {
        let found = if !seen.insert(binding) {
            Some(Problem::Repeated)
        } else if had.contains(binding) {
            None
        } else {
            problem(binding).or_else(|| {
                ACTIONS
                    .iter()
                    .find(|other| {
                        other.id != action.id
                            && overlap(action, other)
                            && current(other, overrides).contains(binding)
                    })
                    .map(|other| Problem::Used(other.id))
            })
        };
        if let Some(found) = found {
            return Err((binding.clone(), found));
        }
    }
    Ok(())
}

/// Why a saved or factory binding is switched off, or `None` when it works.
/// A later version can add an action or reserve a key, so a list that was
/// valid when saved can collide. A saved binding wins over a factory one, and
/// two saved ones switch each other off.
pub fn inactive(action: &Action, binding: &str, overrides: &Overrides) -> Option<Problem> {
    let saved = overrides.contains_key(action.id);
    problem(binding).or_else(|| {
        ACTIONS
            .iter()
            .find(|other| {
                other.id != action.id
                    && overlap(action, other)
                    && (!saved || overrides.contains_key(other.id))
                    && current(other, overrides).iter().any(|used| used == binding)
            })
            .map(|other| Problem::Used(other.id))
    })
}

/// Whether another action has the same name, so its context must be shown.
pub fn shares_name(action: &Action) -> bool {
    ACTIONS
        .iter()
        .any(|other| other.id != action.id && other.name == action.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(id: &str) -> &'static Action {
        find(id).unwrap()
    }

    fn list(bindings: &[&str]) -> Vec<String> {
        bindings.iter().map(|&binding| binding.into()).collect()
    }

    fn saved(entries: &[(&str, &[&str])]) -> Overrides {
        entries
            .iter()
            .map(|(id, bindings)| ((*id).into(), list(bindings)))
            .collect()
    }

    #[test]
    fn matches_the_action_catalog() {
        let catalog = include_str!("../../../docs/ux-actions.md");
        let rows: Vec<Vec<String>> = catalog
            .lines()
            .filter_map(|line| line.strip_prefix("| ")?.strip_suffix(" |"))
            .map(|line| line.split(" | ").map(String::from).collect::<Vec<_>>())
            .filter(|cells| cells.len() == 5 && cells[1].starts_with('`'))
            .collect();
        let registry: Vec<Vec<String>> = ACTIONS
            .iter()
            .map(|action| {
                let factory = action
                    .factory
                    .iter()
                    .map(|binding| binding.replace("Ctrl+", "⌘"))
                    .collect::<Vec<_>>()
                    .join(", ");
                vec![
                    action.name.into(),
                    format!("`{}`", action.id),
                    action.context.into(),
                    if factory.is_empty() {
                        "None".into()
                    } else {
                        factory
                    },
                    action.explanation.into(),
                ]
            })
            .collect();
        assert_eq!(rows.len(), registry.len());
        for (mut row, entry) in rows.into_iter().zip(registry) {
            // The catalog may link to a plan after the explanation.
            if let Some(link) = row[4].find(" [") {
                row[4].truncate(link);
            }
            assert_eq!(row, entry);
        }
    }

    #[test]
    fn every_action_has_a_view_and_the_factory_lists_are_valid() {
        let ids: BTreeSet<_> = ACTIONS.iter().map(|action| action.id).collect();
        assert_eq!(ids.len(), ACTIONS.len());
        for action in ACTIONS {
            assert_ne!(views(action.context), 0, "{}", action.context);
            for binding in action.factory {
                assert_eq!(inactive(action, binding, &Overrides::new()), None);
            }
        }
    }

    #[test]
    fn overlap_follows_shared_views() {
        for one in ACTIONS {
            assert!(overlap(one, one));
            assert!(overlap(named("open_settings"), one));
            for other in ACTIONS {
                assert_eq!(overlap(one, other), overlap(other, one));
            }
        }
        // Stop and Resume need different job states but share their view.
        assert!(overlap(named("stop_job"), named("resume_job")));
        assert!(overlap(
            named("show_activity"),
            named("remove_from_library")
        ));
        assert!(overlap(named("find_photos"), named("close_google_photos")));
        assert!(!overlap(named("graph_expand"), named("start_import")));
        assert!(!overlap(
            named("graph_expand"),
            named("close_google_photos")
        ));
    }

    #[test]
    fn accepts_only_bindings_that_leave_typing_and_macos_alone() {
        let action = named("open_browse");
        let check = |binding: &str| {
            check(action, &list(&[binding]), &Overrides::new()).map_err(|(_, problem)| problem)
        };
        for binding in [
            "Ctrl+B",
            "Meta+Shift+B",
            "Meta+Ctrl+B",
            "F5",
            "Shift+F5",
            "Ctrl++",
            "Ctrl+,",
        ] {
            assert_ne!(check(binding), Err(Problem::Unsafe), "{binding}");
        }
        for binding in [
            "",
            "B",
            "Shift+B",
            "Alt+B",
            "Space",
            "Left",
            "F",
            "F0",
            "Ctrl+",
            "Ctrl+Shift",
            "Ctrl+K, Ctrl+S",
            "Shift+Ctrl+B",
        ] {
            assert_eq!(check(binding), Err(Problem::Unsafe), "{binding}");
        }
        assert_eq!(check("Ctrl+C"), Err(Problem::Reserved(Reserved::Editing)));
        assert_eq!(check("Meta+K"), Err(Problem::Reserved(Reserved::Editing)));
        assert_eq!(check("Ctrl+Q"), Err(Problem::Reserved(Reserved::Window)));
        assert_eq!(
            check("Ctrl+Space"),
            Err(Problem::Reserved(Reserved::System))
        );
        for binding in [EDITING, WINDOW, SYSTEM].concat() {
            assert!(
                safe(binding),
                "{binding} is written in another order than Qt's"
            );
        }
    }

    #[test]
    fn rejects_repeats_and_overlapping_actions() {
        let none = Overrides::new();
        let browse = named("open_browse");
        assert_eq!(
            check(browse, &list(&["Ctrl+B", "Ctrl+B"]), &none),
            Err(("Ctrl+B".into(), Problem::Repeated))
        );
        assert_eq!(
            check(browse, &list(&["Ctrl+B", "Ctrl+F"]), &none),
            Err(("Ctrl+F".into(), Problem::Used("find_photos")))
        );
        // Actions that never share a view can share a binding.
        let expand = saved(&[("graph_expand", &["Ctrl+E"])]);
        assert_eq!(
            check(named("start_import"), &list(&["Ctrl+E"]), &expand),
            Ok(())
        );
        assert_eq!(
            check(named("graph_fit"), &list(&["Ctrl+E"]), &expand),
            Err(("Ctrl+E".into(), Problem::Used("graph_expand")))
        );
        // Clearing the factory list frees its binding, and then a reset conflicts.
        let moved = saved(&[("find_photos", &[]), ("open_browse", &["Ctrl+F"])]);
        assert_eq!(
            check(browse, &list(&["Ctrl+F"]), &saved(&[("find_photos", &[])])),
            Ok(())
        );
        assert_eq!(
            check(named("find_photos"), &list(&["Ctrl+F"]), &moved),
            Err(("Ctrl+F".into(), Problem::Used("open_browse")))
        );
    }

    #[test]
    fn a_saved_binding_wins_over_a_factory_one_and_never_becomes_ambiguous() {
        let taken = saved(&[("open_browse", &["Ctrl+F"])]);
        assert_eq!(inactive(named("open_browse"), "Ctrl+F", &taken), None);
        assert_eq!(
            inactive(named("find_photos"), "Ctrl+F", &taken),
            Some(Problem::Used("open_browse"))
        );
        let both = saved(&[
            ("open_browse", &["Ctrl+B", "Ctrl+C"]),
            ("open_status", &["Ctrl+B"]),
        ]);
        assert_eq!(
            inactive(named("open_browse"), "Ctrl+B", &both),
            Some(Problem::Used("open_status"))
        );
        assert_eq!(
            inactive(named("open_status"), "Ctrl+B", &both),
            Some(Problem::Used("open_browse"))
        );
        assert_eq!(
            inactive(named("open_browse"), "Ctrl+C", &both),
            Some(Problem::Reserved(Reserved::Editing))
        );
        // Removing one of two bad bindings is allowed.
        assert_eq!(
            check(named("open_browse"), &list(&["Ctrl+B"]), &both),
            Ok(())
        );
        // An action this version does not know changes nothing.
        let unknown = saved(&[("later_action", &["Ctrl+F"])]);
        assert_eq!(inactive(named("find_photos"), "Ctrl+F", &unknown), None);
    }

    #[test]
    fn only_undo_needs_its_context() {
        let shared: Vec<_> = ACTIONS
            .iter()
            .filter(|action| shares_name(action))
            .map(|action| action.id)
            .collect();
        assert_eq!(shared, ["undo_review_change", "undo_transfer"]);
    }
}
