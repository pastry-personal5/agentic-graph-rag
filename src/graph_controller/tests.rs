use super::*;
use agr_domain::graph::{
    Direction, EntityNode, MAX_NODES, MAX_RELATIONSHIPS, Page, RelationDetails, RelationKind,
};

const GROUP: Group = (RelationKind::Claim, Direction::Outgoing);

fn entity(id: usize) -> Node {
    Node::Entity(EntityNode {
        key: format!("node-{id:03}"),
        kind: if id.is_multiple_of(2) {
            "place"
        } else {
            "event"
        }
        .into(),
        text: "Same label".into(),
        identity_context: None,
        owner_name: false,
    })
}

fn relation(id: usize, from: usize, to: usize) -> Relationship {
    Relationship {
        id: RelationId::Claim(format!("claim-{id:03}")),
        from: entity(from).id(),
        to: entity(to).id(),
        details: RelationDetails::Claim {
            owner: "support".into(),
            predicate: "taken_at".into(),
            origin: "ai".into(),
            provisional: false,
            competing: 0,
        },
    }
}

fn root_scene() -> Scene {
    let mut scene = Scene::default();
    let root = entity(0);
    let id = root.id();
    scene.root = Some(id.clone());
    scene.nodes.insert(id, root);
    scene
}

#[test]
fn filters_restore_shared_branches_and_positions() {
    let mut scene = root_scene();
    let root = entity(0).id();
    let first = entity(1).id();
    let shared = entity(2).id();
    let root_edge = relation(1, 0, 1);
    let shared_edge = relation(2, 1, 2);
    let alternate = relation(3, 0, 2);
    assert!(scene.insert(&root, &root_edge, &[entity(1)]));
    assert!(scene.insert(&root, &alternate, &[entity(2)]));
    assert!(scene.insert(&first, &shared_edge, &[]));
    assert!(scene.insert(&shared, &shared_edge, &[]));
    scene.arrange(0, &Filters::default());
    let positions = scene.positions[0].clone();
    let mut filters = Filters::default();
    filters.categories.insert("place".into());
    let (visible, _) = scene.visible(&filters);
    assert_eq!(visible, [root.clone(), first.clone()].into());
    assert_eq!(scene.nodes.len(), 3);
    scene.arrange(0, &filters);
    scene.arrange(0, &Filters::default());
    assert_eq!(scene.positions[0], positions);
    scene.collapse(&first);
    assert!(scene.edges.contains_key(&shared_edge.id));
    scene.collapse(&shared);
    assert!(!scene.edges.contains_key(&shared_edge.id));
    assert!(scene.nodes.contains_key(&shared));
}

#[test]
fn node_limit_keeps_partial_page_and_accepts_an_edge_between_held_nodes() {
    let mut scene = root_scene();
    let root = entity(0).id();
    for id in 1..MAX_NODES {
        let owner = if id < MAX_NODES - 1 {
            root.clone()
        } else {
            entity(1).id()
        };
        assert!(scene.insert(&owner, &relation(id, 0, id), &[entity(id)]));
    }
    let holds = relation(100, 0, 3);
    let blocked = relation(101, 0, MAX_NODES);
    let cursor = Cursor {
        request: agr_domain::graph::Request {
            focus: root.clone(),
            kind: GROUP.0,
            direction: GROUP.1,
            size: 2,
            filters: Filters::default(),
            root: Some(root.clone()),
        },
        library: "library".into(),
        session: 1,
        revision: 1,
        similarity: None,
        after: agr_domain::graph::PagePosition {
            namespace: "entity".into(),
            neighbor: "node-003".into(),
            key: "claim-100".into(),
            other_key: String::new(),
        },
    };
    let mut branches = Expansion::default();
    branches.accept(vec![(
        GROUP,
        Page {
            similarity: None,
            focus: Some(entity(0)),
            neighbors: vec![entity(3), entity(MAX_NODES)],
            relationships: vec![blocked.clone(), holds.clone()],
            next: Some(cursor.clone()),
            revision: 1,
        },
    )]);
    branches.consume(&root, &mut scene);
    assert!(scene.edges.contains_key(&holds.id));
    assert!(!scene.edges.contains_key(&blocked.id));
    assert!(branches.paused);
    assert!(branches.has_more());
    assert!(branches.fetch().is_empty());
    scene.collapse(&entity(1).id());
    branches.consume(&root, &mut scene);
    assert!(scene.edges.contains_key(&blocked.id));
    assert!(!branches.paused);
    assert_eq!(branches.fetch(), [(GROUP, cursor.clone())]);
    assert_eq!(scene.nodes.len(), MAX_NODES);
    let mut focus = Focus::default();
    focus.expansions.insert(root.clone(), branches);
    let mut filters = Filters::default();
    filters.categories.insert("place".into());
    focus.change_expansion_filters(&filters);
    assert!(focus.expansions.is_empty());
    focus.change_expansion_filters(&Filters::default());
    assert_eq!(focus.expansions[&root].fetch(), [(GROUP, cursor)]);
}

#[test]
fn edge_limit_accepts_duplicate_ownership_for_cycles_and_parallel_edges() {
    let mut scene = root_scene();
    let root = entity(0).id();
    let neighbor = entity(1).id();
    for id in 0..MAX_RELATIONSHIPS {
        let (from, to) = if id.is_multiple_of(2) { (0, 1) } else { (1, 0) };
        assert!(scene.insert(&root, &relation(id, from, to), &[entity(1)]));
    }
    let shared = relation(2, 0, 1);
    assert!(scene.insert(&neighbor, &shared, &[]));
    assert!(!scene.insert(&neighbor, &relation(MAX_RELATIONSHIPS, 1, 0), &[]));
    scene.collapse(&root);
    assert_eq!(scene.edges.len(), 1);
    assert_eq!(scene.owners[&shared.id], [neighbor].into());
}

#[test]
fn each_layout_is_deterministic_and_preserves_existing_positions() {
    let mut scene = root_scene();
    let root = entity(0).id();
    for id in 1..13 {
        assert!(scene.insert(&root, &relation(id, 0, id), &[entity(id)]));
    }
    let mut repeat = scene.clone();
    for layout in 0..=1 {
        scene.arrange(layout, &Filters::default());
        repeat.arrange(layout, &Filters::default());
        assert_eq!(scene.positions[layout], repeat.positions[layout]);
        let positions: Vec<_> = scene.positions[layout].values().collect();
        for (index, point) in positions.iter().enumerate() {
            for other in &positions[..index] {
                assert!(
                    (point[0] - other[0]).abs() >= 144.0 || (point[1] - other[1]).abs() >= 104.0
                );
            }
        }
    }
    assert_ne!(scene.positions[0], scene.positions[1]);
    let moved = entity(2).id();
    scene.positions[1].insert(moved.clone(), [350.0, 350.0]);
    let previous = scene.positions.clone();
    let owner = entity(4).id();
    assert!(scene.insert(&owner, &relation(13, 4, 13), &[entity(13)]));
    for (layout, previous) in previous.iter().enumerate() {
        scene.arrange(layout, &Filters::default());
        for (node, position) in previous {
            assert_eq!(scene.positions[layout][node], *position);
        }
    }
    scene.positions[1].clear();
    scene.arrange(1, &Filters::default());
    assert_ne!(scene.positions[1][&moved], [350.0, 350.0]);
    assert_eq!(scene.positions[1][&root], [0.0, 0.0]);
}

#[test]
fn initial_neighborhood_allocates_unused_slots_to_larger_groups() {
    use agr_domain::graph::GROUPS;
    let groups = [(GROUPS[0], 1), (GROUPS[1], 2), (GROUPS[3], 12)];
    assert_eq!(
        worker::initial_sizes(&groups),
        [(GROUPS[0], 1), (GROUPS[1], 2), (GROUPS[3], 9)]
    );
    assert!(worker::initial_sizes(&[]).is_empty());
}

#[test]
fn late_replies_cannot_replace_a_newer_request_or_library() {
    let mut state = GraphControllerRust::default();
    let request = Pending {
        generation: 10,
        action: Action::Coverage,
        failed: false,
    };
    state.pending.insert(Lane::Coverage, request.clone());
    state.pending.insert(
        Lane::List,
        Pending {
            generation: 9,
            ..request
        },
    );
    assert!(state.awaits(0, &Lane::Coverage, 10));
    assert!(state.awaits(0, &Lane::List, 9));
    assert!(!state.awaits(0, &Lane::List, 10));
    assert!(!state.awaits(1, &Lane::Coverage, 10));
    state.pending.remove(&Lane::List);
    assert!(!state.awaits(0, &Lane::List, 9));
}

#[test]
fn lay_out_the_full_bounded_scene() {
    let mut scene = root_scene();
    let root = entity(0).id();
    for id in 1..MAX_NODES {
        assert!(scene.insert(&root, &relation(id, 0, id), &[entity(id)]));
    }
    for id in MAX_NODES..=MAX_RELATIONSHIPS {
        let from = id % MAX_NODES;
        let to = (from + 3) % MAX_NODES;
        assert!(scene.insert(&root, &relation(id, from, to), &[]));
    }
    assert_eq!(scene.nodes.len(), MAX_NODES);
    assert_eq!(scene.edges.len(), MAX_RELATIONSHIPS);
    for layout in 0..=1 {
        let start = std::time::Instant::now();
        scene.arrange(layout, &Filters::default());
        eprintln!(
            "graph layout {layout}, 60 nodes and 120 edges: {:?}",
            start.elapsed()
        );
        assert_eq!(scene.positions[layout].len(), MAX_NODES);
    }
}

#[test]
fn similarity_pair_shares_expansion_ownership_with_distinct_parallel_edges() {
    use agr_domain::{
        browse::Position,
        graph::{AnalysisState, MediaNode},
        similarity::PROFILE,
    };
    let photo = |id: &str| {
        Node::Media(MediaNode {
            position: Position {
                id: id.into(),
                instant_ms: None,
            },
            kind: "photo".into(),
            title: None,
            local_time: None,
            accounts: vec![],
            thumbnail: None,
            analysis: AnalysisState::AwaitingDescription,
        })
    };
    let root = photo("a");
    let other = photo("b");
    let from = root.id();
    let to = other.id();
    let mut scene = Scene {
        root: Some(from.clone()),
        ..Scene::default()
    };
    scene.nodes.insert(from.clone(), root);
    let similarity = Relationship {
        id: RelationId::Similarity {
            first: "a".into(),
            second: "b".into(),
            profile: PROFILE.into(),
        },
        from: from.clone(),
        to: to.clone(),
        details: RelationDetails::Similarity {
            score_millionths: 800_000,
            profile: PROFILE.into(),
            first_thumbnail: "a".into(),
            second_thumbnail: "b".into(),
            recipe: 1,
        },
    };
    let next = Relationship {
        id: RelationId::ObservedNext {
            account: "account".into(),
            from_source: "first".into(),
            to_source: "second".into(),
        },
        from: from.clone(),
        to: to.clone(),
        details: RelationDetails::ObservedNext {
            job: None,
            step: None,
            seen_ms: None,
        },
    };
    let claim = Relationship {
        from: from.clone(),
        to: to.clone(),
        ..relation(1, 0, 1)
    };
    assert!(scene.insert(&from, &similarity, &[other]));
    assert!(scene.insert(&to, &similarity, &[]));
    assert!(scene.insert(&from, &next, &[]));
    assert!(scene.insert(&from, &claim, &[]));
    assert_eq!(scene.nodes.len(), 2);
    assert_eq!(scene.edges.len(), 3);
    let filters = Filters {
        hide_similarity: true,
        ..Filters::default()
    };
    let (_, visible) = scene.visible(&filters);
    assert_eq!(visible, [next.id, claim.id].into());
    scene.collapse(&from);
    assert_eq!(scene.edges.len(), 1);
    assert_eq!(scene.owners[&similarity.id], [to.clone()].into());
    scene.collapse(&to);
    assert!(scene.edges.is_empty());
    assert_eq!(scene.nodes.len(), 1);
}
