//! Traverse session state and queued delivery to the native workspace.

mod expansion;
mod projection;
mod scene;
#[cfg(test)]
mod tests;
mod worker;

pub use worker::GraphWorker;

use agr_domain::graph::{
    Availability, Coverage, Cursor, EvidenceCursor, EvidenceGroup, EvidencePage, Filters, Group,
    Node, NodeId, RelationId, Relationship,
};
use agr_library::Failure;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use expansion::Expansion;
use scene::{Scene, group_key};
use std::{collections::BTreeMap, path::PathBuf, pin::Pin};
use worker::{Action, Data, Job, Reply, SENDER};

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, view, READ = view, NOTIFY = view_changed)]
        type GraphController = super::GraphControllerRust;

        fn view(self: &GraphController) -> QString;

        #[qinvokable]
        fn bind(self: Pin<&mut GraphController>, library: &QString);

        #[qinvokable]
        fn enter(self: Pin<&mut GraphController>, revision: &QString);

        #[qinvokable]
        #[cxx_name = "setHistorical"]
        fn set_historical(self: Pin<&mut GraphController>, shown: bool);

        #[qinvokable]
        fn open(self: Pin<&mut GraphController>, media: &QString, account: &QString);

        #[qinvokable]
        #[cxx_name = "setFilters"]
        fn set_filters(self: Pin<&mut GraphController>, filters: &QString);

        #[qinvokable]
        #[cxx_name = "setLayout"]
        fn set_layout(self: Pin<&mut GraphController>, force: bool);

        #[qinvokable]
        fn select(self: Pin<&mut GraphController>, node: &QString);

        #[qinvokable]
        #[cxx_name = "selectRelationship"]
        fn select_relationship(self: Pin<&mut GraphController>, edge: &QString);

        #[qinvokable]
        fn expand(self: Pin<&mut GraphController>, node: &QString);

        #[qinvokable]
        fn collapse(self: Pin<&mut GraphController>, node: &QString);

        #[qinvokable]
        fn refocus(self: Pin<&mut GraphController>);

        #[qinvokable]
        fn back(self: Pin<&mut GraphController>);

        #[qinvokable]
        fn rearrange(self: Pin<&mut GraphController>);

        /// Reopen the expansions that the last one closed.
        #[qinvokable]
        fn undo(self: Pin<&mut GraphController>);

        #[qinvokable]
        #[cxx_name = "moveNode"]
        fn move_node(self: Pin<&mut GraphController>, node: &QString, x: f64, y: f64);

        #[qinvokable]
        #[cxx_name = "loadMore"]
        fn load_more(self: Pin<&mut GraphController>, group: &QString);

        #[qinvokable]
        #[cxx_name = "loadEvidence"]
        fn load_evidence(self: Pin<&mut GraphController>, group: &QString);

        #[qinvokable]
        fn retry(self: Pin<&mut GraphController>, lane: &QString);

        #[qinvokable]
        #[cxx_name = "savePresentation"]
        fn save_presentation(self: Pin<&mut GraphController>, snapshot: &QString);

        #[qsignal]
        #[cxx_name = "viewChanged"]
        fn view_changed(self: Pin<&mut GraphController>);
    }

    impl cxx_qt::Threading for GraphController {}
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Lane {
    Root,
    List,
    Coverage,
    Evidence(EvidenceLane),
    Expand(NodeId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum EvidenceLane {
    Citations,
    History,
    Competition,
}

impl EvidenceLane {
    fn key(self) -> &'static str {
        match self {
            Self::Citations => "citations",
            Self::History => "history",
            Self::Competition => "competition",
        }
    }

    fn group(self) -> EvidenceGroup {
        match self {
            Self::Citations => EvidenceGroup::Citations,
            Self::History => EvidenceGroup::History,
            Self::Competition => EvidenceGroup::Competition,
        }
    }
}

#[derive(Clone)]
struct Pending {
    generation: u64,
    action: Action,
    failed: bool,
}

#[derive(Clone, Default)]
struct Focus {
    scene: Scene,
    expansions: BTreeMap<NodeId, Expansion>,
    expansion_filters: Filters,
    saved_expansions: Vec<(Filters, BTreeMap<NodeId, Expansion>)>,
    selected: Option<NodeId>,
    selected_edge: Option<Relationship>,
    presentation: String,
    account: String,
    /// Nodes with an expansion in the scene, the least recently used first.
    used: Vec<NodeId>,
}

impl Focus {
    fn choose(&mut self, node: NodeId) {
        if self.used.contains(&node) {
            self.touch(&node);
        }
        self.selected = Some(node);
        // The earlier selection no longer keeps its expansions open.
        self.unpause();
    }

    /// Make this the most recently used expansion.
    fn touch(&mut self, node: &NodeId) {
        self.used.retain(|id| id != node);
        self.used.push(node.clone());
    }

    fn unpause(&mut self) {
        for expansion in self.expansions.values_mut() {
            expansion.paused = false;
        }
    }

    fn change_expansion_filters(&mut self, filters: &Filters) {
        if &self.expansion_filters == filters {
            return;
        }
        let restored = self
            .saved_expansions
            .iter()
            .position(|(scope, _)| scope == filters)
            .map(|index| self.saved_expansions.remove(index).1)
            .unwrap_or_default();
        let previous = std::mem::replace(&mut self.expansions, restored);
        let scope = std::mem::replace(&mut self.expansion_filters, filters.clone());
        if !previous.is_empty() {
            self.saved_expansions.push((scope, previous));
            if self.saved_expansions.len() > 6 {
                self.saved_expansions.remove(0);
            }
        }
    }
}

#[derive(Clone, Default)]
struct Rows {
    nodes: BTreeMap<NodeId, Node>,
    groups: BTreeMap<Group, ListGroup>,
    availability: Option<Availability>,
}

#[derive(Clone, Default)]
struct ListGroup {
    relationships: Vec<Relationship>,
    next: Option<Cursor>,
}

#[derive(Clone, Default)]
struct Evidence {
    pages: Vec<EvidencePage>,
    next: Option<EvidenceCursor>,
}

/// The graph from before an expansion that closed others.
struct Undo {
    focus: Focus,
    closed: usize,
}

struct Snapshot {
    focus: Focus,
    rows: Rows,
    evidence: BTreeMap<EvidenceLane, Evidence>,
    filters: Filters,
    evidence_missing: bool,
}

#[derive(Default)]
pub struct GraphControllerRust {
    library: String,
    /// Whether reads include historical records.
    historical: bool,
    session: u64,
    revision: Option<u64>,
    generation: u64,
    history: Vec<Snapshot>,
    undo: Option<Undo>,
    focus: Focus,
    target: Option<NodeId>,
    target_account: String,
    restore_selection: Option<(NodeId, Option<RelationId>)>,
    coverage: Option<Coverage>,
    filters: Filters,
    mode: usize,
    rows: Rows,
    evidence: BTreeMap<EvidenceLane, Evidence>,
    pending: BTreeMap<Lane, Pending>,
    assets_root: Option<PathBuf>,
    assets_epoch: Option<u64>,
    missing: bool,
    evidence_missing: bool,
    list_node: Option<NodeId>,
    presentation_epoch: u64,
}

impl Drop for GraphControllerRust {
    fn drop(&mut self) {
        if let Some(epoch) = self.assets_epoch {
            crate::browse_images::release(epoch);
        }
    }
}

impl ffi::GraphController {
    fn view(&self) -> QString {
        self.rust().project()
    }

    fn bind(mut self: Pin<&mut Self>, library: &QString) {
        let library = library.to_string();
        if self.library == library {
            return;
        }
        let session = self.session + 1;
        let mode = self.mode;
        let filters = self.filters.clone();
        let historical = self.historical;
        let mut state = GraphControllerRust::default();
        state.historical = historical;
        state.library = library;
        state.session = session;
        state.mode = mode;
        state.filters = filters;
        *self.as_mut().rust_mut() = state;
        self.view_changed();
    }

    /// Show or hide the records that confirmed moves left behind.
    fn set_historical(mut self: Pin<&mut Self>, shown: bool) {
        if self.historical == shown {
            return;
        }
        self.as_mut().rust_mut().historical = shown;
        // Until the first read there is nothing to read again.
        if let Some(revision) = self.revision {
            self.restart(revision);
        }
    }

    fn enter(mut self: Pin<&mut Self>, revision: &QString) {
        if self.library.is_empty() {
            return;
        }
        if let Ok(revision) = revision.to_string().parse::<u64>()
            && self.revision.is_some_and(|old| revision > old)
        {
            self.as_mut().restart(revision);
        }
        if self.coverage.is_none() && !self.pending.contains_key(&Lane::Coverage) {
            self.as_mut().dispatch(Lane::Coverage, Action::Coverage);
        }
    }

    fn open(mut self: Pin<&mut Self>, media: &QString, account: &QString) {
        let id = media.to_string();
        if self.library.is_empty() || id.is_empty() {
            return;
        }
        let node = NodeId::Media(id);
        self.as_mut().rust_mut().target_account = account.to_string();
        if self.focus.scene.root.as_ref() == Some(&node) {
            let changed = self.focus.selected.as_ref() != Some(&node);
            {
                let mut state = self.as_mut().rust_mut();
                state.focus.account = account.to_string();
                state.target = Some(node.clone());
                state.focus.selected = Some(node);
                state.focus.selected_edge = None;
                state.restore_selection = None;
                state.clear_evidence();
                state.missing = false;
                state.pending.remove(&Lane::Root);
            }
            if changed {
                self.as_mut().read_list();
            }
            self.publish();
        } else {
            self.new_focus(node);
        }
    }

    fn new_focus(mut self: Pin<&mut Self>, node: NodeId) {
        if self.focus.scene.root.as_ref() == Some(&node) {
            return;
        }
        {
            let mut state = self.as_mut().rust_mut();
            if state.target.as_ref() != Some(&node) {
                state.restore_selection = None;
            }
            state.target = Some(node.clone());
            state.missing = false;
        }
        let filters = self.filters.clone();
        self.dispatch(
            Lane::Root,
            Action::Initial {
                node: node.clone(),
                root: node,
                filters,
            },
        );
    }

    fn set_filters(mut self: Pin<&mut Self>, filters: &QString) {
        let value: serde_json::Value =
            serde_json::from_str(&filters.to_string()).unwrap_or_default();
        let keys = |key: &str| {
            value[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|value| value.as_str().map(str::to_owned))
                .collect()
        };
        let filters = Filters {
            predicates: keys("predicates"),
            categories: keys("categories"),
            hide_next: value["next"].as_bool().unwrap_or(false),
            hide_similarity: value["similarity"].as_bool().unwrap_or(false),
            hide_concepts: value["concepts"].as_bool().unwrap_or(false),
        }
        .normalized();
        if filters == self.filters {
            return;
        }
        {
            let mut state = self.as_mut().rust_mut();
            state.undo = None;
            state.filters = filters.clone();
            state.pending.retain(|lane, _| *lane == Lane::Coverage);
            state.focus.change_expansion_filters(&filters);
            for focus in &mut state.history {
                focus.focus.change_expansion_filters(&filters);
            }
            state.reconcile();
            state.arrange();
        }
        if let Some(target) = self
            .target
            .clone()
            .filter(|target| Some(target) != self.focus.scene.root.as_ref())
        {
            self.as_mut().new_focus(target);
        } else {
            self.as_mut().read_list();
            self.as_mut().read_selected_evidence();
        }
        self.publish();
    }

    fn set_layout(mut self: Pin<&mut Self>, force: bool) {
        let mode = usize::from(force);
        if self.mode == mode {
            return;
        }
        self.as_mut().rust_mut().mode = mode;
        self.as_mut().rust_mut().arrange();
        self.publish();
    }

    fn select(mut self: Pin<&mut Self>, node: &QString) {
        let Some(node) = self.rust().visible_node(&node.to_string()) else {
            return;
        };
        if self.focus.selected.as_ref() == Some(&node) {
            return;
        }
        {
            let mut state = self.as_mut().rust_mut();
            state.focus.choose(node);
            state.focus.selected_edge = None;
            state.clear_evidence();
        }
        self.as_mut().read_list();
        self.publish();
    }

    fn select_relationship(mut self: Pin<&mut Self>, key: &QString) {
        let key = key.to_string();
        let edge = self
            .rows
            .groups
            .values()
            .flat_map(|group| &group.relationships)
            .chain(self.focus.scene.edges.values())
            .find(|edge| projection::edge_key(&edge.id) == key)
            .cloned();
        let Some(edge) = edge else {
            return;
        };
        if self.focus.selected_edge.as_ref().map(|edge| &edge.id) == Some(&edge.id) {
            return;
        }
        let selected = self.focus.selected.as_ref();
        let change = selected != Some(&edge.from) && selected != Some(&edge.to);
        {
            let mut state = self.as_mut().rust_mut();
            if change {
                state.focus.choose(edge.from.clone());
            }
            state.focus.selected_edge = Some(edge);
        }
        if change {
            self.as_mut().read_list();
        }
        self.as_mut().read_selected_evidence();
        self.publish();
    }

    fn expand(mut self: Pin<&mut Self>, node: &QString) {
        let Some(node) = self.rust().visible_node(&node.to_string()) else {
            return;
        };
        let Some(root) = self.focus.scene.root.clone() else {
            return;
        };
        let lane = Lane::Expand(node.clone());
        if self.pending.contains_key(&lane) {
            return;
        }
        let action = match self.focus.expansions.get(&node) {
            None => Action::Initial {
                node,
                root,
                filters: self.filters.clone(),
            },
            Some(expansion) => {
                if expansion.paused {
                    return;
                }
                let groups = expansion.fetch();
                if groups.is_empty() {
                    self.as_mut().rust_mut().apply_expansion(&node, vec![]);
                    self.publish();
                    return;
                }
                Action::Pages {
                    node,
                    root,
                    filters: self.filters.clone(),
                    groups,
                }
            }
        };
        self.dispatch(lane, action);
    }

    fn collapse(mut self: Pin<&mut Self>, node: &QString) {
        let Some(node) = self.rust().visible_node(&node.to_string()) else {
            return;
        };
        self.as_mut().rust_mut().collapse_node(&node);
        if self.focus.selected != self.list_node {
            self.as_mut().read_list();
        }
        self.publish();
    }

    fn refocus(mut self: Pin<&mut Self>) {
        if let Some(selected) = self.focus.selected.clone() {
            let account = self.focus.account.clone();
            self.as_mut().rust_mut().target_account = account;
            self.new_focus(selected);
        }
    }

    fn back(mut self: Pin<&mut Self>) {
        if self.rust().can_cancel_focus_change() {
            {
                let mut state = self.as_mut().rust_mut();
                state.target = state.focus.scene.root.clone();
                state.target_account = state.focus.account.clone();
                state.restore_selection = None;
                state.pending.remove(&Lane::Root);
                state.missing = false;
            }
            self.publish();
            return;
        }
        if self.history.is_empty() {
            return;
        }
        let reuse;
        {
            reuse = self.as_mut().rust_mut().restore_previous();
        }
        if !reuse || self.rows.availability.is_none() || self.focus.selected != self.list_node {
            self.as_mut().read_list();
        }
        if !reuse
            || (self.focus.selected_edge.is_some()
                && !self.evidence.contains_key(&EvidenceLane::Citations)
                && !self.evidence_missing)
        {
            self.as_mut().read_selected_evidence();
        }
        self.publish();
    }

    fn undo(mut self: Pin<&mut Self>) {
        if self.undo.is_none() {
            return;
        }
        let edge = self
            .focus
            .selected_edge
            .as_ref()
            .map(|edge| edge.id.clone());
        self.as_mut().rust_mut().undo_expansion();
        if self.focus.selected != self.list_node {
            self.as_mut().read_list();
        }
        if self.focus.selected_edge.as_ref().map(|edge| &edge.id) != edge.as_ref() {
            self.as_mut().read_selected_evidence();
        }
        self.publish();
    }

    fn rearrange(mut self: Pin<&mut Self>) {
        if self.mode != 1 {
            return;
        }
        {
            self.as_mut().rust_mut().rearrange_nodes();
        }
        self.publish();
    }

    fn move_node(mut self: Pin<&mut Self>, node: &QString, x: f64, y: f64) {
        if self.mode != 1 || !x.is_finite() || !y.is_finite() {
            return;
        }
        if let Some(node) = self.rust().visible_node(&node.to_string()) {
            self.as_mut().rust_mut().put_node(node, [x, y]);
            self.publish();
        }
    }

    fn load_more(self: Pin<&mut Self>, group: &QString) {
        if self.pending.contains_key(&Lane::List) {
            return;
        }
        let Some((group, cursor)) = self.rows.groups.iter().find_map(|(&key, value)| {
            value
                .next
                .as_ref()
                .filter(|_| group_key(key) == group.to_string())
                .map(|cursor| (key, cursor.clone()))
        }) else {
            return;
        };
        let (Some(node), Some(root)) = (self.focus.selected.clone(), self.focus.scene.root.clone())
        else {
            return;
        };
        let filters = self.filters.clone();
        self.dispatch(
            Lane::List,
            Action::Pages {
                node,
                root,
                filters,
                groups: vec![(group, cursor)],
            },
        );
    }

    fn load_evidence(self: Pin<&mut Self>, group: &QString) {
        let Some(group) = [
            EvidenceLane::Citations,
            EvidenceLane::History,
            EvidenceLane::Competition,
        ]
        .into_iter()
        .find(|lane| lane.key() == group.to_string()) else {
            return;
        };
        let lane = Lane::Evidence(group);
        if self.pending.contains_key(&lane) {
            return;
        }
        let cursor = self
            .evidence
            .get(&group)
            .and_then(|value| value.next.clone());
        if self.evidence.contains_key(&group) && cursor.is_none() {
            return;
        }
        if let Some(relation) = self
            .focus
            .selected_edge
            .as_ref()
            .map(|edge| edge.id.clone())
        {
            self.dispatch(
                lane,
                Action::Evidence {
                    relation,
                    group: group.group(),
                    cursor,
                },
            );
        }
    }

    fn retry(self: Pin<&mut Self>, lane: &QString) {
        let name = lane.to_string();
        if name == "similarity" {
            self.read_list();
            return;
        }
        let request = self
            .pending
            .iter()
            .find(|(lane, pending)| pending.failed && projection::lane_key(lane) == name)
            .map(|(lane, pending)| (lane.clone(), pending.action.clone()));
        if let Some((lane, action)) = request {
            self.dispatch(lane, action);
        }
    }

    fn save_presentation(mut self: Pin<&mut Self>, snapshot: &QString) {
        let value = snapshot.to_string();
        if value.len() <= 1024 {
            self.as_mut().rust_mut().focus.presentation = value;
        }
    }

    fn read_list(mut self: Pin<&mut Self>) {
        let selected = self.focus.selected.clone();
        let root = self.focus.scene.root.clone();
        {
            let mut state = self.as_mut().rust_mut();
            state.pending.remove(&Lane::List);
            state.rows = Rows::default();
            state.list_node = selected.clone();
        }
        if let (Some(node), Some(root)) = (selected, root) {
            let filters = self.filters.clone();
            self.dispatch(
                Lane::List,
                Action::Initial {
                    node,
                    root,
                    filters,
                },
            );
        }
    }

    fn read_selected_evidence(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().clear_evidence();
        self.load_evidence(&QString::from("citations"));
    }

    fn dispatch(mut self: Pin<&mut Self>, lane: Lane, action: Action) {
        if self.library.is_empty() {
            return;
        }
        let receiver = self.qt_thread();
        {
            let mut state = self.as_mut().rust_mut();
            state.generation += 1;
            let generation = state.generation;
            let session = state.session;
            let historical = state.historical;
            let library = state.library.clone();
            let sent = SENDER.with(|sender| {
                sender.borrow().as_ref().is_some_and(|sender| {
                    sender
                        .send(Job {
                            library,
                            session,
                            historical,
                            receiver,
                            generation,
                            lane: lane.clone(),
                            action: action.clone(),
                        })
                        .is_ok()
                })
            });
            state.pending.insert(
                lane,
                Pending {
                    generation,
                    action,
                    failed: !sent,
                },
            );
        }
        self.view_changed();
    }

    fn restart(mut self: Pin<&mut Self>, revision: u64) {
        let target = self
            .target
            .clone()
            .or_else(|| self.focus.scene.root.clone());
        {
            let mut state = self.as_mut().rust_mut();
            state.revision = Some(revision);
            if state.target == state.focus.scene.root {
                state.restore_selection = state.focus.selected.clone().map(|id| {
                    (
                        id,
                        state
                            .focus
                            .selected_edge
                            .as_ref()
                            .map(|edge| edge.id.clone()),
                    )
                });
            }
            state.forget_graph();
            state.register_assets();
        }
        if let Some(target) = target {
            self.as_mut().new_focus(target);
        }
        self.dispatch(Lane::Coverage, Action::Coverage);
    }

    fn complete(
        mut self: Pin<&mut Self>,
        session: u64,
        lane: Lane,
        generation: u64,
        action: Action,
        result: Result<Reply, Failure>,
    ) {
        if !self.rust().awaits(session, &lane, generation) {
            return;
        }
        let Ok(reply) = result else {
            if let Some(pending) = self.as_mut().rust_mut().pending.get_mut(&lane) {
                pending.failed = true;
            }
            self.view_changed();
            return;
        };
        if self
            .revision
            .is_some_and(|revision| reply.revision < revision)
        {
            return;
        }
        if self
            .revision
            .is_some_and(|revision| reply.revision > revision)
        {
            self.restart(reply.revision);
            return;
        }
        let Some(data) = reply.data else {
            if let Some(pending) = self.as_mut().rust_mut().pending.get_mut(&lane) {
                pending.failed = true;
            }
            self.view_changed();
            return;
        };
        if matches!(data, Data::RestartSimilarity) {
            self.as_mut().restart(reply.revision);
            self.view_changed();
            return;
        }
        let installed_root = lane == Lane::Root;
        {
            let mut state = self.as_mut().rust_mut();
            state.pending.remove(&lane);
            state.revision = Some(reply.revision);
            state.assets_root = Some(reply.root);
            match (lane, action, data) {
                (Lane::Coverage, _, Data::Coverage(coverage)) => state.coverage = Some(coverage),
                (
                    Lane::Root,
                    _,
                    Data::Pages {
                        availability: Some(result),
                        pages,
                    },
                ) => state.install_root(*result, pages),
                (
                    Lane::List,
                    _,
                    Data::Pages {
                        availability,
                        pages,
                    },
                ) => {
                    if availability.is_some() {
                        state.rows.availability = availability.map(|result| *result);
                    }
                    state.append_rows(pages);
                }
                (Lane::Expand(node), _, Data::Pages { pages, .. }) => {
                    state.apply_expansion(&node, pages)
                }
                (Lane::Evidence(group), _, Data::Evidence(page)) => {
                    state.evidence_missing = page.is_none();
                    if let Some(page) = page {
                        let evidence = state.evidence.entry(group).or_default();
                        evidence.next = page.next.clone();
                        evidence.pages.push(*page);
                    }
                }
                _ => {}
            }
        }
        if self.focus.selected != self.list_node && self.focus.scene.root.is_some() {
            self.as_mut().read_list();
            self.as_mut().read_selected_evidence();
        } else if installed_root && self.focus.selected_edge.is_some() {
            self.as_mut().read_selected_evidence();
        }
        self.publish();
    }

    fn publish(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().register_assets();
        self.view_changed();
    }
}

impl GraphControllerRust {
    fn awaits(&self, session: u64, lane: &Lane, generation: u64) -> bool {
        session == self.session
            && self
                .pending
                .get(lane)
                .is_some_and(|pending| pending.generation == generation)
    }

    /// Clear everything that was read at an earlier library revision.
    fn forget_graph(&mut self) {
        self.undo = None;
        self.focus = Focus {
            account: std::mem::take(&mut self.focus.account),
            expansion_filters: std::mem::take(&mut self.focus.expansion_filters),
            ..Focus::default()
        };
        self.rows = Rows::default();
        self.clear_evidence();
        self.history.clear();
        self.pending.clear();
        self.coverage = None;
    }

    fn collapse_node(&mut self, node: &NodeId) {
        self.undo = None;
        self.focus.scene.collapse(node);
        self.focus.expansions.remove(node);
        self.pending.remove(&Lane::Expand(node.clone()));
        self.release_closed();
        self.reconcile();
    }

    /// Drop the reads and paging state of expansions that left the scene.
    fn release_closed(&mut self) {
        let focus = &mut self.focus;
        focus.saved_expansions.clear();
        focus.unpause();
        focus.used.retain(|id| focus.scene.has_expansion(id));
        focus
            .expansions
            .retain(|key, _| focus.scene.nodes.contains_key(key));
        self.pending.retain(
            |lane, _| !matches!(lane, Lane::Expand(id) if !focus.scene.nodes.contains_key(id)),
        );
    }

    fn put_node(&mut self, node: NodeId, point: scene::Point) {
        self.undo = None;
        self.focus.scene.moved.insert(node.clone());
        self.focus.scene.positions[1].insert(node, point);
    }

    fn rearrange_nodes(&mut self) {
        self.undo = None;
        self.focus.scene.moved.clear();
        self.focus.scene.positions[1].clear();
        self.arrange();
    }

    /// Go back to the previous graph. Its rows can be reused if the filters are the same.
    fn restore_previous(&mut self) -> bool {
        let snapshot = self.history.pop().expect("nonempty history");
        self.undo = None;
        self.focus = snapshot.focus;
        self.rows = snapshot.rows;
        self.evidence = snapshot.evidence;
        self.evidence_missing = snapshot.evidence_missing;
        self.list_node = self.focus.selected.clone();
        self.target = self.focus.scene.root.clone();
        self.target_account = self.focus.account.clone();
        self.pending.retain(|lane, _| *lane == Lane::Coverage);
        self.missing = false;
        self.presentation_epoch += 1;
        self.reconcile();
        self.arrange();
        snapshot.filters == self.filters
    }

    /// Restore the graph from before the expansion that closed others.
    fn undo_expansion(&mut self) {
        let Some(undo) = self.undo.take() else {
            return;
        };
        let later = std::mem::replace(&mut self.focus, undo.focus);
        self.focus.presentation = later.presentation;
        self.focus.account = later.account;
        let (visible, _) = self.focus.scene.visible(&self.filters);
        if later
            .selected
            .as_ref()
            .is_some_and(|id| visible.contains(id))
        {
            self.focus.selected = later.selected;
            self.focus.selected_edge = later.selected_edge;
        }
        self.pending
            .retain(|lane, _| !matches!(lane, Lane::Expand(_)));
        self.reconcile();
        self.arrange();
    }

    fn arrange(&mut self) {
        self.focus.scene.arrange(self.mode, &self.filters);
    }

    fn can_cancel_focus_change(&self) -> bool {
        self.focus.scene.root.is_some() && self.target != self.focus.scene.root
    }

    fn visible_node(&self, key: &str) -> Option<NodeId> {
        self.focus
            .scene
            .visible(&self.filters)
            .0
            .into_iter()
            .find(|id| projection::node_key(id) == key)
    }

    fn clear_evidence(&mut self) {
        self.evidence.clear();
        self.evidence_missing = false;
        self.pending
            .retain(|lane, _| !matches!(lane, Lane::Evidence(_)));
    }

    fn reconcile(&mut self) {
        let (visible, edges) = self.focus.scene.visible(&self.filters);
        if self
            .focus
            .selected
            .as_ref()
            .is_some_and(|id| !visible.contains(id))
        {
            self.focus.selected = self.focus.scene.root.clone();
        }
        let eligible = |id: &NodeId| {
            self.focus.scene.root.as_ref() == Some(id)
                || !matches!(
                    self.focus.scene.nodes.get(id).or_else(|| self.rows.nodes.get(id)),
                    Some(Node::Entity(entity)) if self.filters.categories.contains(&entity.kind)
                )
        };
        if self.focus.selected_edge.as_ref().is_some_and(|edge| {
            !eligible(&edge.from)
                || !eligible(&edge.to)
                || !scene::relation_allowed(edge, &self.filters)
                || self.focus.scene.edges.contains_key(&edge.id) && !edges.contains(&edge.id)
                || self
                    .focus
                    .selected
                    .as_ref()
                    .is_none_or(|node| node != &edge.from && node != &edge.to)
        }) {
            self.focus.selected_edge = None;
            self.clear_evidence();
        }
    }

    fn install_root(
        &mut self,
        availability: Availability,
        pages: Vec<(Group, agr_domain::graph::Page)>,
    ) {
        let Some(node) = availability.node.clone() else {
            self.missing = true;
            return;
        };
        let id = node.id();
        let previous = std::mem::take(&mut self.focus);
        self.focus.account = self.target_account.clone();
        self.focus.expansion_filters = self.filters.clone();
        if previous.scene.root.is_some() {
            if self.history.len() == 12 {
                self.history.remove(0);
            }
            self.history.push(Snapshot {
                focus: previous,
                rows: std::mem::take(&mut self.rows),
                evidence: std::mem::take(&mut self.evidence),
                filters: self.filters.clone(),
                evidence_missing: self.evidence_missing,
            });
        }
        self.pending.retain(|lane, _| *lane == Lane::Coverage);
        self.focus.scene.root = Some(id.clone());
        self.focus.scene.nodes.insert(id.clone(), node);
        self.focus.selected = Some(id.clone());
        self.list_node = Some(id.clone());
        self.rows = Rows::default();
        self.clear_evidence();
        self.rows.availability = Some(availability);
        self.append_rows(pages.clone());
        self.apply_expansion(&id, pages);
        if let Some((selected, edge)) = self.restore_selection.take() {
            if self
                .focus
                .scene
                .visible(&self.filters)
                .0
                .contains(&selected)
            {
                self.focus.selected = Some(selected);
            }
            self.focus.selected_edge = edge.and_then(|id| self.focus.scene.edges.get(&id).cloned());
            self.reconcile();
        }
        self.missing = false;
        self.presentation_epoch += 1;
    }

    fn append_rows(&mut self, pages: Vec<(Group, agr_domain::graph::Page)>) {
        for (group, page) in pages {
            self.rows
                .nodes
                .extend(page.neighbors.into_iter().map(|node| (node.id(), node)));
            let rows = self.rows.groups.entry(group).or_default();
            rows.relationships.extend(page.relationships);
            rows.next = page.next;
        }
    }

    fn apply_expansion(&mut self, id: &NodeId, pages: Vec<(Group, agr_domain::graph::Page)>) {
        let before = self.focus.clone();
        self.focus.unpause();
        let expansion = self.focus.expansions.entry(id.clone()).or_default();
        expansion.accept(pages);
        let lines = expansion.take();
        let needed: Vec<_> = lines.iter().map(|(_, (edge, _))| edge).collect();
        // A node whose lines are still being read stays open too.
        let running = self
            .pending
            .iter()
            .filter_map(|(lane, pending)| match lane {
                Lane::Expand(id) if !pending.failed => Some(id),
                _ => None,
            });
        let keep: Vec<_> = std::iter::once(id)
            .chain(&self.focus.selected)
            .chain(running)
            .cloned()
            .collect();
        let closed = self
            .focus
            .scene
            .make_room(&needed, &self.focus.used, &keep, &self.filters);
        if !closed.is_empty() {
            self.focus.expansions.retain(|id, _| !closed.contains(id));
            self.focus.used.retain(|id| !closed.contains(id));
            self.release_closed();
        }
        if let Some(expansion) = self.focus.expansions.get_mut(id) {
            expansion.place(id, &mut self.focus.scene, lines);
        }
        // A node that this expansion shares with a closed one stays where it was.
        for (positions, before) in self
            .focus
            .scene
            .positions
            .iter_mut()
            .zip(&before.scene.positions)
        {
            for (id, point) in before {
                if self.focus.scene.nodes.contains_key(id) {
                    positions.entry(id.clone()).or_insert(*point);
                }
            }
        }
        self.focus.touch(id);
        self.undo = (!closed.is_empty()).then_some(Undo {
            focus: before,
            closed: closed.len(),
        });
        self.arrange();
    }
}
