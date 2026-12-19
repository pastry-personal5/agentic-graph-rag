use super::scene::Scene;
use agr_domain::graph::{Cursor, Group, Node, NodeId, PAGE_SIZE, Page, Relationship};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Default)]
pub(super) struct Expansion {
    groups: BTreeMap<Group, Branch>,
    rotation: usize,
    pub paused: bool,
}

#[derive(Clone, Default)]
struct Branch {
    next: Option<Cursor>,
    pending: VecDeque<(Relationship, Vec<Node>)>,
}

impl Expansion {
    pub fn accept(&mut self, pages: Vec<(Group, Page)>) {
        for (group, page) in pages {
            let branch = self.groups.entry(group).or_default();
            debug_assert!(branch.pending.is_empty());
            let mut nodes: BTreeMap<_, _> = page
                .neighbors
                .into_iter()
                .map(|node| (node.id(), node))
                .collect();
            if let Some(focus) = page.focus {
                nodes.insert(focus.id(), focus);
            }
            branch
                .pending
                .extend(page.relationships.into_iter().map(|edge| {
                    let summaries = [&edge.from, &edge.to]
                        .into_iter()
                        .filter_map(|id| nodes.get(id).cloned())
                        .collect();
                    (edge, summaries)
                }));
            branch.next = page.next;
        }
    }

    pub fn fetch(&self) -> Vec<(Group, Cursor)> {
        self.groups
            .iter()
            .filter_map(|(&group, branch)| {
                branch
                    .next
                    .as_ref()
                    .filter(|_| branch.pending.is_empty())
                    .map(|next| (group, next.clone()))
            })
            .collect()
    }

    pub fn has_more(&self) -> bool {
        self.groups
            .values()
            .any(|branch| branch.next.is_some() || !branch.pending.is_empty())
    }

    pub fn consume(&mut self, owner: &NodeId, scene: &mut Scene) {
        let mut used = 0;
        let mut blocked = BTreeMap::<Group, VecDeque<_>>::new();
        let mut keys: Vec<_> = self.groups.keys().copied().collect();
        if !keys.is_empty() {
            let len = keys.len();
            keys.rotate_left(self.rotation % len);
            self.rotation = (self.rotation + 1) % len;
        }
        let mut sizes: Vec<_> = keys
            .iter()
            .map(|key| self.groups[key].pending.len())
            .collect();
        let mut remaining = sizes.iter().sum::<usize>();
        while used < PAGE_SIZE && remaining > 0 {
            for (index, key) in keys.iter().enumerate() {
                if sizes[index] == 0 {
                    continue;
                }
                sizes[index] -= 1;
                let branch = self.groups.get_mut(key).expect("known expansion group");
                if let Some((edge, nodes)) = branch.pending.pop_front() {
                    remaining -= 1;
                    used += 1;
                    if !scene.insert(owner, &edge, &nodes) {
                        blocked.entry(*key).or_default().push_back((edge, nodes));
                    }
                    if used == PAGE_SIZE || remaining == 0 {
                        break;
                    }
                }
            }
        }
        self.paused = !blocked.is_empty();
        for (group, mut remainder) in blocked {
            let branch = self.groups.get_mut(&group).expect("known expansion group");
            remainder.append(&mut branch.pending);
            branch.pending = remainder;
        }
    }
}
