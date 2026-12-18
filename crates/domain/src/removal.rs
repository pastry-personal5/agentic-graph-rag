//! Local removal and reimport commands bound to a verified library.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remove {
    pub command_id: String,
    pub library_id: String,
    pub media_id: String,
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AllowReimport {
    pub command_id: String,
    pub library_id: String,
    pub group_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Position {
    pub removed_ms: u64,
    pub group_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub address: String,
    pub takeout: bool,
    pub viewer: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removed {
    pub position: Position,
    pub accounts: Vec<Account>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Stale,
    Missing,
    WrongLibrary,
    Unavailable,
}

pub trait RemovalStore {
    fn remove(&self, request: &Remove) -> Result<Position, Problem>;
    fn allow_reimport(&self, request: &AllowReimport) -> Result<(), Problem>;
    fn removed(&self, after: Option<&Position>, limit: usize) -> Result<Vec<Removed>, Problem>;
}
