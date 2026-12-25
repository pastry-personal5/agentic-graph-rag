//! Read-only Traverse contracts over canonical media and saved claims.

use crate::browse::{AccountOption, Position, ThumbnailRef};
use std::collections::BTreeSet;

pub const PAGE_SIZE: usize = 12;
pub const MAX_PAGE_SIZE: usize = 24;
pub const MAX_NODES: usize = 60;
pub const MAX_RELATIONSHIPS: usize = 120;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NodeId {
    Media(String),
    Entity(String),
    /// A listed concept, by its ID.
    Concept(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnalysisState {
    AwaitingDescription,
    AwaitingAnalysis,
    Analyzed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaNode {
    pub position: Position,
    pub kind: String,
    pub title: Option<String>,
    pub local_time: Option<String>,
    pub accounts: Vec<AccountOption>,
    pub thumbnail: Option<ThumbnailRef>,
    pub analysis: AnalysisState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntityNode {
    pub key: String,
    pub kind: String,
    pub text: String,
    pub identity_context: Option<String>,
    pub owner_name: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Media(MediaNode),
    Entity(EntityNode),
    Concept(&'static crate::concepts::Concept),
}

impl Node {
    pub fn id(&self) -> NodeId {
        match self {
            Self::Media(media) => NodeId::Media(media.position.id.clone()),
            Self::Entity(entity) => NodeId::Entity(entity.key.clone()),
            Self::Concept(concept) => NodeId::Concept(concept.id.into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RelationKind {
    Claim,
    ObservedNext,
    Similarity,
    /// From something to a concept that includes it.
    Concept,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Direction {
    Incoming,
    Outgoing,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RelationId {
    Claim(String),
    Similarity {
        first: String,
        second: String,
        profile: String,
    },
    ObservedNext {
        account: String,
        from_source: String,
        to_source: String,
    },
    Concept {
        from: NodeId,
        concept: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RelationDetails {
    Similarity {
        score_millionths: i64,
        profile: String,
        first_thumbnail: String,
        second_thumbnail: String,
        recipe: u64,
    },
    Claim {
        owner: String,
        predicate: String,
        origin: String,
        provisional: bool,
        competing: u64,
    },
    ObservedNext {
        job: Option<String>,
        step: Option<u64>,
        seen_ms: Option<i64>,
    },
    Concept {
        /// For a photo or video, the label that puts it here. If several do,
        /// this is the first.
        label: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relationship {
    pub id: RelationId,
    pub from: NodeId,
    pub to: NodeId,
    pub details: RelationDetails,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub focus: NodeId,
    pub kind: RelationKind,
    pub direction: Direction,
    pub size: usize,
    pub filters: Filters,
    pub root: Option<NodeId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filters {
    pub predicates: BTreeSet<String>,
    pub categories: BTreeSet<String>,
    pub hide_next: bool,
    pub hide_similarity: bool,
    pub hide_concepts: bool,
}

impl Filters {
    pub fn is_empty(&self) -> bool {
        self.predicates.is_empty()
            && self.categories.is_empty()
            && !self.hide_next
            && !self.hide_similarity
            && !self.hide_concepts
    }

    pub fn normalized(mut self) -> Self {
        self.predicates.retain(|value| {
            crate::evidence::PREDICATES
                .iter()
                .any(|(key, _)| key == value)
        });
        self.categories.retain(|value| {
            crate::evidence::PREDICATES
                .iter()
                .any(|(_, key)| key == value)
        });
        self
    }
}

pub type Group = (RelationKind, Direction);

pub const GROUPS: [Group; 7] = [
    (RelationKind::ObservedNext, Direction::Incoming),
    (RelationKind::ObservedNext, Direction::Outgoing),
    (RelationKind::Claim, Direction::Incoming),
    (RelationKind::Claim, Direction::Outgoing),
    (RelationKind::Similarity, Direction::Outgoing),
    (RelationKind::Concept, Direction::Outgoing),
    (RelationKind::Concept, Direction::Incoming),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimilarityStatus {
    Ready,
    ExactEmpty,
    ApproximateEmpty,
    Unindexed,
    Populating,
    Unavailable,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Availability {
    pub node: Option<Node>,
    pub groups: Vec<(Group, usize)>,
    pub hidden_relationships: bool,
    pub similarity: Option<SimilarityStatus>,
    pub unfiltered_claims: bool,
    pub rejected_decisions: Vec<ClaimRecord>,
    pub more_rejected_decisions: bool,
    pub revision: u64,
}

impl Request {
    pub fn bounded(mut self) -> Self {
        self.size = self.size.clamp(1, MAX_PAGE_SIZE);
        self.filters = self.filters.normalized();
        self
    }
}

/// Sort key for one group, including both occurrence keys for observed Next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagePosition {
    pub namespace: String,
    pub neighbor: String,
    pub key: String,
    pub other_key: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub request: Request,
    pub library: String,
    pub epoch: u64,
    pub revision: u64,
    pub after: PagePosition,
    pub similarity: Option<crate::similarity::Continuation>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub focus: Option<Node>,
    pub neighbors: Vec<Node>,
    pub relationships: Vec<Relationship>,
    pub next: Option<Cursor>,
    pub similarity: Option<SimilarityStatus>,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coverage {
    pub total: u64,
    pub described: u64,
    pub waiting: u64,
    /// Indexed photos and total canonical photos, independently of analysis.
    pub photo_index_coverage: Option<(u64, u64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvidenceGroup {
    Citations,
    History,
    Competition,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvidenceCursor {
    pub relation: RelationId,
    pub group: EvidenceGroup,
    pub library: String,
    pub epoch: u64,
    pub revision: u64,
    pub after: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimRecord {
    pub id: String,
    pub predicate: String,
    pub value: Option<String>,
    pub origin: String,
    pub effective: bool,
    pub rejected: bool,
    /// An undo brought this value back.
    pub restored: bool,
    /// The review change that wrote this version.
    pub change: Option<String>,
    pub provisional: bool,
    pub job: Option<String>,
    pub attempt: Option<String>,
    pub model: Option<String>,
    pub prompt_version: Option<String>,
    pub created_ms: Option<i64>,
    pub support: Vec<String>,
    pub unresolved: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Citation {
    pub media: Node,
    pub version: String,
    pub field: String,
    pub start: usize,
    pub end: usize,
    pub quote: String,
    /// Excerpt before and after the verified quote, when the saved version resolves.
    pub context: Option<(String, String)>,
    pub frame_time: Option<(i64, u64)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvidenceItems {
    Citations(Vec<Citation>),
    Claims(Vec<ClaimRecord>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvidencePage {
    pub relationship: Relationship,
    pub endpoints: Vec<Node>,
    pub claim: Option<ClaimRecord>,
    pub items: EvidenceItems,
    /// Web passages, sent with the first page of citations.
    pub web: Vec<crate::web::Cited>,
    pub next: Option<EvidenceCursor>,
    pub revision: u64,
}
