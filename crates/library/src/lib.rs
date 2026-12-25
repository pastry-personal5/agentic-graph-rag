//! The verified Neo4j library: connection and setup, schema, jobs, imports,
//! Update, removal, Browse and capture places. Workflows reach it through the
//! domain ports it implements.

mod analysis;
pub mod ask;
pub use analysis::{Input as AnalysisInput, Step as AnalysisStep};
pub mod browse;
mod concepts;
pub mod corrections;
mod describe;
mod duplicates;
mod follow_up;
pub mod graph;
mod imports;
mod jobs;
mod merge;
mod native;
mod neo4j;
mod places;
mod previews;
mod removal;
mod review;
pub mod search;
mod sessions;
mod settings;
pub mod similarity;
pub mod status;
mod tasks;
pub mod themes;
pub mod transfers;
mod updates;
mod viewer_browse;
mod web;
mod writable;
mod writes;

pub use concepts::job::Batch as ConceptBatch;
pub use describe::{PlannedFrame, VideoWork};
pub use imports::item::{ImportItem, Step, TextOrigin};
pub use imports::{
    Batch, ImportActivity, ImportError, ImportText, IssueRow, Outcome, Prepared, Session,
};
pub use jobs::Jobs;
pub use previews::{FramePreview, MissingPreviews};
pub use review::{CHANGES_PAGE, Check as ReviewCheck, Undone};
pub use updates::{UpdateWriter, ViewerIssue};
pub use writable::Writable;
pub use writable::{Staged, stage};

pub use native::new_id;

use agr_domain::library::{Blocked, Decision, Library};
use native::Transport;
use neo4j::Store;
pub use settings::Target;
use settings::{Binding, LocalState, Saved};
pub use settings::{lock_file, private_directory};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    AuthenticationDisabled,
    BackupRequired,
    Busy,
    Certificate,
    Credentials,
    CorrectionConflict,
    Database,
    Endpoint,
    ImportIncomplete,
    /// Another process runs this library's jobs.
    InUse,
    Occupied,
    PasswordMissing,
    Peer,
    Permissions,
    Protocol,
    Query,
    RequiredIndex,
    ServerVersion,
    Settings,
    Storage,
    UnsupportedSchema,
    Unavailable,
    UpgradeRequired,
    WrongLibrary,
}

impl From<Blocked> for Failure {
    fn from(reason: Blocked) -> Self {
        match reason {
            Blocked::Occupied => Self::Occupied,
            Blocked::RequiredIndex => Self::RequiredIndex,
            Blocked::UnsupportedSchema => Self::UnsupportedSchema,
            Blocked::WrongLibrary => Self::WrongLibrary,
        }
    }
}

impl From<agr_platform::Error> for Failure {
    fn from(error: agr_platform::Error) -> Self {
        match error {
            agr_platform::Error::Settings => Self::Settings,
            agr_platform::Error::Permissions => Self::Permissions,
            agr_platform::Error::Busy => Self::Busy,
        }
    }
}

impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Self::AuthenticationDisabled => "authentication_disabled",
            Self::BackupRequired => "backup_required",
            Self::Busy => "busy",
            Self::Certificate => "certificate",
            Self::Credentials => "credentials",
            Self::CorrectionConflict => "correction_conflict",
            Self::Database => "database",
            Self::Endpoint => "endpoint",
            Self::ImportIncomplete => "import_incomplete",
            Self::InUse => "in_use",
            Self::Occupied => "occupied",
            Self::PasswordMissing => "password",
            Self::Peer => "peer",
            Self::Permissions => "permissions",
            Self::Protocol => "protocol",
            Self::Query => "query",
            Self::RequiredIndex => "required_index",
            Self::ServerVersion => "server_version",
            Self::Settings => "settings",
            Self::Storage => "storage",
            Self::UnsupportedSchema => "unsupported_schema",
            Self::Unavailable => "unavailable",
            Self::UpgradeRequired => "upgrade_required",
            Self::WrongLibrary => "wrong_library",
        }
    }
}

/// Points where integration tests stop work to prove recovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    PartialSchema,
    CaptureBackfill,
    ViewerCountBackfill,
    PlaceInputBackfill,
    LabelBackfill,
    CopiesCreated,
    DuplicatesMerged,
    SchemaPublished,
    ThumbnailsPublished,
    BeforeCommit,
    CommitReplyLost,
    StoppedAfterCommit,
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    pub static FAULT: std::cell::Cell<Option<Fault>> = const { std::cell::Cell::new(None) };
}

/// Fail once at a point that a test selected. Other builds always continue.
pub fn interrupt(point: Fault) -> Result<(), Failure> {
    #[cfg(any(test, feature = "test-support"))]
    if FAULT.get() == Some(point) {
        FAULT.set(None);
        return Err(Failure::Unavailable);
    }
    let _ = point;
    Ok(())
}

pub enum Action {
    Check,
    Confirm,
    Cancel,
}

#[derive(Debug)]
pub enum Status {
    Confirmation { target: String, initialize: bool },
    Open { target: String, library: Library },
    Canceled,
    Failed(Failure),
}

#[derive(PartialEq, Eq)]
struct Confirmation {
    target: Target,
    database_id: String,
    existing_id: Option<String>,
}

pub struct Connection {
    directory: PathBuf,
    /// Holds the Neo4j service settings and password.
    config: PathBuf,
    /// Holds thumbnails and upgrade state by library ID, shared by every
    /// settings directory that opens the library.
    libraries: Option<PathBuf>,
    confirmation: Option<Confirmation>,
    exchanges: Option<std::sync::Arc<dyn agr_domain::exchanges::Sink>>,
}

impl Connection {
    pub fn new(directory: PathBuf, config: PathBuf) -> Self {
        Self {
            directory,
            config,
            libraries: std::env::home_dir()
                .map(|home| home.join("Library/Application Support/Agentic Graph RAG Libraries")),
            confirmation: None,
            exchanges: None,
        }
    }

    /// Bind the connection to a separate library asset directory, for an
    /// isolated fixture app and its disposable library.
    pub fn with_exchanges(
        mut self,
        exchanges: std::sync::Arc<dyn agr_domain::exchanges::Sink>,
    ) -> Self {
        self.exchanges = Some(exchanges);
        self
    }

    pub fn with_libraries(mut self, libraries: PathBuf) -> Self {
        self.libraries = Some(libraries);
        self
    }

    pub fn perform(&mut self, action: Action) -> Status {
        if matches!(action, Action::Cancel) {
            self.confirmation = None;
            return Status::Canceled;
        }
        let previous = self.confirmation.take();
        let result = self.inspect(action, previous);
        result.unwrap_or_else(Status::Failed)
    }

    fn inspect(
        &mut self,
        action: Action,
        previous: Option<Confirmation>,
    ) -> Result<Status, Failure> {
        let local = LocalState::open(&self.directory)?;
        let (target, password) = settings::configured(&self.config)?;
        let saved = local.saved()?;
        let binding = match &saved {
            Saved::New => None,
            Saved::Initializing(binding) | Saved::Bound(binding) => Some(binding),
        };
        if binding.is_some_and(|binding| {
            binding.endpoint != target.endpoint() || binding.database != target.database
        }) {
            return Err(Failure::WrongLibrary);
        }
        let transport = Transport::connect(&target)?;
        neo4j::verify_authentication(&target, &transport)?;
        let confirmed = matches!(action, Action::Confirm);
        let store = Store::new(&target, &transport, &password);
        let database_id = store.identify()?;
        if binding.is_some_and(|binding| binding.database_id != database_id) {
            return Err(Failure::WrongLibrary);
        }
        let description = target.description();
        let inspection = store.inspect()?;
        let decision = match &saved {
            Saved::New => inspection.decide(None, None),
            Saved::Bound(binding) => inspection.decide(Some(&binding.library_id), None),
            Saved::Initializing(binding) => inspection.decide(None, Some(&binding.library_id)),
        }?;
        let bound = match decision {
            Decision::Open(library) => {
                if matches!(saved, Saved::Initializing(_)) {
                    local.save(binding.ok_or(Failure::Settings)?, false)?;
                }
                return Ok(Status::Open {
                    target: description,
                    library,
                });
            }
            Decision::Resume => binding.ok_or(Failure::Settings)?.clone(),
            Decision::Initialize | Decision::ConfirmLibrary(_) => {
                let existing = match decision {
                    Decision::ConfirmLibrary(library) => Some(library),
                    _ => None,
                };
                let confirmation = Confirmation {
                    target: target.clone(),
                    database_id: database_id.clone(),
                    existing_id: existing.as_ref().map(|library| library.id.clone()),
                };
                if !confirmed || previous.as_ref() != Some(&confirmation) {
                    self.confirmation = Some(confirmation);
                    return Ok(Status::Confirmation {
                        target: description,
                        initialize: existing.is_none(),
                    });
                }
                if let Some(library) = existing {
                    local.save(
                        &Binding {
                            endpoint: target.endpoint(),
                            database: target.database,
                            database_id,
                            library_id: library.id.clone(),
                        },
                        false,
                    )?;
                    return Ok(Status::Open {
                        target: description,
                        library,
                    });
                }
                Binding {
                    endpoint: target.endpoint(),
                    database: target.database.clone(),
                    database_id,
                    library_id: native::new_id()?,
                }
            }
        };
        // Also serialize across private settings folders pointed at the same store.
        let _lock = target.lock_library()?;
        if store.identify()? != bound.database_id {
            return Err(Failure::WrongLibrary);
        }
        let inspection = store.inspect()?;
        if matches!(saved, Saved::New) {
            if inspection.decide(None, None)? != Decision::Initialize {
                return Err(Failure::Occupied);
            }
            local.save(&bound, true)?;
        } else if let Decision::Open(library) = inspection.decide(None, Some(&bound.library_id))? {
            local.save(&bound, false)?;
            return Ok(Status::Open {
                target: description,
                library,
            });
        }
        store.initialize(&bound.library_id)?;
        let _ = store.ensure_photo_vector_index(false);
        let Decision::Open(library) = store.inspect()?.decide(None, Some(&bound.library_id))?
        else {
            return Err(Failure::RequiredIndex);
        };
        local.save(&bound, false)?;
        Ok(Status::Open {
            target: description,
            library,
        })
    }
}

#[cfg(test)]
mod fixture_tests;

#[cfg(any(test, feature = "test-support"))]
pub mod import_fixture;

/// Internals that the desktop's integration tests drive directly.
#[cfg(any(test, feature = "test-support"))]
pub mod testing {
    use super::{Failure, Writable};
    use agr_domain::jobs::Claim;
    use std::fs::File;

    pub use super::removal::Next;
    pub use super::updates::testing::STEP_COMMIT;

    pub fn lock_files(library: &Writable) -> Result<File, Failure> {
        library.lock_files()
    }

    pub fn publish_thumbnail(library: &Writable, digest: &str, jpeg: &[u8]) -> Result<(), Failure> {
        library.publish_thumbnail(digest, jpeg)
    }

    pub fn next_removal(library: &Writable, claim: &Claim) -> Result<Next, Failure> {
        library.next_removal(claim)
    }

    pub fn settle_removal(
        library: &Writable,
        claim: &Claim,
        task: &str,
        removed: Option<bool>,
    ) -> Result<bool, Failure> {
        library.settle_removal(claim, task, removed)
    }
}
