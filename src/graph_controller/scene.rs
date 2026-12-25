use agr_domain::graph::{
    Filters, Group, MAX_NODES, MAX_RELATIONSHIPS, Node, NodeId, RelationDetails, RelationId,
    Relationship,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default)]
pub(super) struct Scene {
    pub root: Option<NodeId>,
    pub nodes: BTreeMap<NodeId, Node>,
    pub edges: BTreeMap<RelationId, Relationship>,
    pub owners: BTreeMap<RelationId, BTreeSet<NodeId>>,
    pub positions: [BTreeMap<NodeId, Point>; 2],
    /// Nodes that the owner dragged.
    pub moved: BTreeSet<NodeId>,
}

pub(super) type Point = [f64; 2];

impl Scene {
    pub fn insert(&mut self, owner: &NodeId, edge: &Relationship, nodes: &[Node]) -> bool {
        let missing = [&edge.from, &edge.to]
            .into_iter()
            .filter(|id| !self.nodes.contains_key(*id))
            .collect::<BTreeSet<_>>();
        if self.nodes.len() + missing.len() > MAX_NODES
            || self.edges.len() >= MAX_RELATIONSHIPS && !self.edges.contains_key(&edge.id)
        {
            return false;
        }
        for node in nodes {
            let id = node.id();
            if missing.contains(&id) {
                self.nodes.insert(id, node.clone());
            }
        }
        if !self.nodes.contains_key(&edge.from) || !self.nodes.contains_key(&edge.to) {
            return true;
        }
        self.edges
            .entry(edge.id.clone())
            .or_insert_with(|| edge.clone());
        self.owners
            .entry(edge.id.clone())
            .or_default()
            .insert(owner.clone());
        true
    }

    pub fn has_expansion(&self, node: &NodeId) -> bool {
        self.owners.values().any(|owners| owners.contains(node))
    }

    pub fn collapse(&mut self, owner: &NodeId) {
        for owners in self.owners.values_mut() {
            owners.remove(owner);
        }
        self.prune();
    }

    /// Remove lines that nobody owns, and what they connected to the root.
    fn prune(&mut self) {
        loop {
            self.owners.retain(|_, owners| !owners.is_empty());
            self.edges.retain(|id, _| self.owners.contains_key(id));
            let (reachable, _) = self.visible(&Filters::default());
            self.nodes.retain(|id, _| reachable.contains(id));
            for positions in &mut self.positions {
                positions.retain(|id, _| reachable.contains(id));
            }
            self.moved.retain(|id| reachable.contains(id));
            let previous = self.edges.len();
            self.owners.retain(|id, owners| {
                let edge = &self.edges[id];
                owners.retain(|owner| reachable.contains(owner));
                !owners.is_empty() && reachable.contains(&edge.from) && reachable.contains(&edge.to)
            });
            if self.owners.len() == previous {
                break;
            }
        }
    }

    /// Close expansions until the `needed` lines fit, and return the closed ones.
    /// `open` lists the expansions, the least recently used first. An expansion
    /// on the way from the root to a node in `keep` stays open.
    pub fn make_room(
        &mut self,
        needed: &[&Relationship],
        open: &[NodeId],
        keep: &[NodeId],
        filters: &Filters,
    ) -> Vec<NodeId> {
        let mut open = open.to_vec();
        let mut closed = Vec::new();
        if self.fits(needed) {
            return closed;
        }
        let parents = self.parents(filters);
        let path = |mut id: NodeId| {
            let mut path = Vec::new();
            while let Some((edge, parent)) = parents.get(&id) {
                path.push((edge.clone(), std::mem::replace(&mut id, parent.clone())));
            }
            path
        };
        let mut protected: BTreeSet<_> = self.root.iter().chain(keep).cloned().collect();
        for id in keep {
            protected.extend(path(id.clone()).into_iter().map(|(_, id)| id));
        }
        while !self.fits(needed) {
            let Some(index) = open.iter().position(|id| !protected.contains(id)) else {
                break;
            };
            closed.push(open.remove(index));
            // A moved node and an open expansion stay connected to the root.
            let held: BTreeSet<_> = open
                .iter()
                .chain(keep)
                .chain(&self.moved)
                .flat_map(|id| path(id.clone()))
                .map(|(edge, _)| edge)
                .collect();
            self.owners.retain(|id, owners| {
                if held.contains(id) {
                    return true;
                }
                owners.retain(|owner| open.contains(owner));
                !owners.is_empty()
            });
            self.prune();
        }
        closed
    }

    fn fits(&self, needed: &[&Relationship]) -> bool {
        let nodes: BTreeSet<_> = needed
            .iter()
            .flat_map(|edge| [&edge.from, &edge.to])
            .filter(|id| !self.nodes.contains_key(*id))
            .collect();
        let edges: BTreeSet<_> = needed
            .iter()
            .map(|edge| &edge.id)
            .filter(|id| !self.edges.contains_key(*id))
            .collect();
        self.nodes.len() + nodes.len() <= MAX_NODES
            && self.edges.len() + edges.len() <= MAX_RELATIONSHIPS
    }

    /// The line and the node that lead to each node on a shortest way from the
    /// root, through visible lines where there are any.
    fn parents(&self, filters: &Filters) -> BTreeMap<NodeId, (RelationId, NodeId)> {
        let mut parents = BTreeMap::new();
        let mut reached: Vec<_> = self.root.iter().cloned().collect();
        for filters in [filters, &Filters::default()] {
            let (_, edges) = self.visible(filters);
            let mut next = 0;
            while let Some(from) = reached.get(next).cloned() {
                next += 1;
                for id in &edges {
                    let edge = &self.edges[id];
                    let to = if edge.from == from {
                        &edge.to
                    } else if edge.to == from {
                        &edge.from
                    } else {
                        continue;
                    };
                    if !reached.contains(to) {
                        reached.push(to.clone());
                        parents.insert(to.clone(), (id.clone(), from.clone()));
                    }
                }
            }
        }
        parents
    }

    pub fn visible(&self, filters: &Filters) -> (BTreeSet<NodeId>, BTreeSet<RelationId>) {
        let Some(root) = &self.root else {
            return (BTreeSet::new(), BTreeSet::new());
        };
        let allowed = |id: &NodeId| {
            id == root
                || !matches!(self.nodes.get(id), Some(Node::Entity(entity)) if filters.categories.contains(&entity.kind))
        };
        let candidates: Vec<_> = self
            .edges
            .values()
            .filter(|edge| {
                allowed(&edge.from) && allowed(&edge.to) && relation_allowed(edge, filters)
            })
            .collect();
        let mut nodes = BTreeSet::from([root.clone()]);
        let mut edges = BTreeSet::new();
        loop {
            let previous = nodes.len();
            for edge in &candidates {
                if nodes.contains(&edge.from) || nodes.contains(&edge.to) {
                    nodes.insert(edge.from.clone());
                    nodes.insert(edge.to.clone());
                    edges.insert(edge.id.clone());
                }
            }
            if previous == nodes.len() {
                return (nodes, edges);
            }
        }
    }

    pub fn arrange(&mut self, mode: usize, filters: &Filters) {
        let (visible, edges) = self.visible(filters);
        let positions = &mut self.positions[mode];
        let Some(root) = &self.root else { return };
        positions.entry(root.clone()).or_insert([0.0, 0.0]);
        let mut pending: BTreeSet<_> = visible
            .into_iter()
            .filter(|id| !positions.contains_key(id))
            .collect();
        let movable = pending.clone();
        while let Some(id) = pending
            .iter()
            .find(|&id| {
                edges.iter().any(|edge| {
                    let edge = &self.edges[edge];
                    (&edge.from == id && positions.contains_key(&edge.to))
                        || (&edge.to == id && positions.contains_key(&edge.from))
                })
            })
            .cloned()
        {
            let anchor = edges
                .iter()
                .filter_map(|edge| {
                    let edge = &self.edges[edge];
                    if edge.from == id {
                        positions.get(&edge.to)
                    } else if edge.to == id {
                        positions.get(&edge.from)
                    } else {
                        None
                    }
                })
                .next()
                .copied()
                .unwrap_or([0.0, 0.0]);
            let point = radial_slot(positions, anchor);
            pending.remove(&id);
            positions.insert(id, point);
        }
        if mode == 1 && !movable.is_empty() {
            force(
                positions,
                &movable,
                edges.iter().map(|id| &self.edges[id]).collect(),
            );
        }
    }
}

pub(super) fn relation_allowed(edge: &Relationship, filters: &Filters) -> bool {
    match &edge.details {
        RelationDetails::Claim { predicate, .. } => !filters.predicates.contains(predicate),
        RelationDetails::ObservedNext { .. } => !filters.hide_next,
        RelationDetails::Similarity { .. } => !filters.hide_similarity,
        RelationDetails::Concept { .. } => !filters.hide_concepts,
    }
}

fn radial_slot(positions: &BTreeMap<NodeId, Point>, anchor: Point) -> Point {
    for ring in 1..=MAX_NODES {
        let slots = ring * 6;
        for index in 0..slots {
            let angle = std::f64::consts::TAU * index as f64 / slots as f64;
            let radius = 180.0 * ring as f64;
            let location = [
                anchor[0] + angle.cos() * radius,
                anchor[1] + angle.sin() * radius,
            ];
            if positions.values().all(|other| separate(*other, location)) {
                return location;
            }
        }
    }
    anchor
}

fn separate(a: Point, b: Point) -> bool {
    (a[0] - b[0]).abs() >= 152.0 || (a[1] - b[1]).abs() >= 112.0
}

fn force(
    positions: &mut BTreeMap<NodeId, Point>,
    movable: &BTreeSet<NodeId>,
    edges: Vec<&Relationship>,
) {
    let connected: BTreeSet<_> = edges
        .iter()
        .flat_map(|edge| [(&edge.from, &edge.to), (&edge.to, &edge.from)])
        .collect();
    for _ in 0..36 {
        let next: Vec<_> = movable
            .iter()
            .filter_map(|id| {
                let point = *positions.get(id)?;
                let mut delta = [0.0, 0.0];
                for (other, p) in positions.iter().filter(|(other, _)| *other != id) {
                    let mut dx = point[0] - p[0];
                    let dy = point[1] - p[1];
                    if dx.abs() + dy.abs() < 1.0 {
                        dx = if id < other { -1.0 } else { 1.0 };
                    }
                    let distance = dx.hypot(dy).max(1.0);
                    let pull = if connected.contains(&(id, other)) {
                        (distance - 205.0) * 0.023
                    } else {
                        0.0
                    };
                    let weight = (21000.0 / distance.powi(2) - pull) / distance;
                    delta[0] += dx * weight;
                    delta[1] += dy * weight;
                }
                Some((
                    id.clone(),
                    [
                        point[0] + delta[0].clamp(-12.0, 12.0),
                        point[1] + delta[1].clamp(-12.0, 12.0),
                    ],
                ))
            })
            .collect();
        positions.extend(next);
    }
    let mut placed: BTreeMap<_, _> = positions
        .iter()
        .filter(|(id, _)| !movable.contains(*id))
        .map(|(id, point)| (id.clone(), *point))
        .collect();
    for id in movable {
        let Some(&point) = positions.get(id) else {
            continue;
        };
        let point = if placed.values().all(|other| separate(*other, point)) {
            point
        } else {
            radial_slot(&placed, point)
        };
        placed.insert(id.clone(), point);
    }
    *positions = placed;
}

pub(super) fn group_key(group: Group) -> &'static str {
    use agr_domain::graph::{Direction::*, RelationKind::*};
    match group {
        (Similarity, _) => "similarity",
        (ObservedNext, Incoming) => "previous",
        (ObservedNext, Outgoing) => "next",
        (Claim, Incoming) => "incoming",
        (Claim, Outgoing) => "outgoing",
        (Concept, Incoming) => "narrower",
        (Concept, Outgoing) => "broader",
    }
}
