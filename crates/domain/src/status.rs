//! Typed local-library coverage snapshots.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Counts {
    pub total: u64,
    #[serde(default)]
    pub next_transitions: u64,
    pub photos: u64,
    pub waiting: u64,
    pub described: u64,
    pub analyzed: u64,
    pub analysis_triples: u64,
    /// Analyze triples that cite a web page.
    pub web_search_triples: u64,
    pub indexed: u64,
    pub missing_text: u64,
    pub saved_place: u64,
    pub unavailable_place: u64,
    pub skipped_place: u64,
    pub pending_place: u64,
    pub unknown_place: u64,
    pub analysis_eligible: u64,
    pub zero_triples: u64,
    pub index_eligible: u64,
    pub import_only: u64,
    pub update_only: u64,
    pub both: u64,
    pub unknown_source: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AccountCoverage {
    pub id: String,
    pub address: String,
    pub imported: bool,
    pub counts: Counts,
    #[serde(default)]
    pub takeout: Option<crate::import::TakeoutScan>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Snapshot {
    pub unique: Counts,
    pub accounts: Vec<AccountCoverage>,
}

#[derive(Deserialize)]
pub struct AggregateRow {
    pub account: Option<String>,
    pub counts: Counts,
}
