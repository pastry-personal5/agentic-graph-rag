//! Read-only Traverse contracts over canonical media and saved claims.

use crate::browse::{AccountOption, Position, ThumbnailRef};

pub const PAGE_SIZE: usize = 12;
pub const MAX_PAGE_SIZE: usize = 24;
pub const MAX_NODES: usize = 60;
pub const MAX_RELATIONSHIPS: usize = 120;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NodeId {
    Media(String),
    Entity(String),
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Media(MediaNode),
    Entity(EntityNode),
}

impl Node {
    pub fn id(&self) -> NodeId {
        match self {
            Self::Media(media) => NodeId::Media(media.position.id.clone()),
            Self::Entity(entity) => NodeId::Entity(entity.key.clone()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationKind {
    Claim,
    ObservedNext,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Incoming,
    Outgoing,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RelationId {
    Claim(String),
    ObservedNext {
        account: String,
        from_source: String,
        to_source: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RelationDetails {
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
}

impl Request {
    pub fn bounded(mut self) -> Self {
        self.size = self.size.clamp(1, MAX_PAGE_SIZE);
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
    pub session: u64,
    pub revision: u64,
    pub after: PagePosition,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub focus: Option<Node>,
    pub neighbors: Vec<Node>,
    pub relationships: Vec<Relationship>,
    pub next: Option<Cursor>,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coverage {
    pub total: u64,
    pub described: u64,
    pub waiting: u64,
}
