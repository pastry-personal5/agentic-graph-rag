mod native;
mod neo4j;
mod settings;

pub(crate) use native::{no_allow_acl, uid};

use agentic_graph_rag_core::library::{Blocked, Decision, Library, SCHEMA_VERSION};
use native::{Password, Transport};
use neo4j::Store;
use settings::{Binding, LocalState, Saved, Target};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    AuthenticationDisabled,
    Busy,
    Certificate,
    Credentials,
    Database,
    Endpoint,
    Keychain,
    Occupied,
    Peer,
    Permissions,
    Protocol,
    Query,
    RequiredIndex,
    ServerVersion,
    Settings,
    UnsupportedSchema,
    Unavailable,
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

impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Self::AuthenticationDisabled => "authentication_disabled",
            Self::Busy => "busy",
            Self::Certificate => "certificate",
            Self::Credentials => "credentials",
            Self::Database => "database",
            Self::Endpoint => "endpoint",
            Self::Keychain => "keychain",
            Self::Occupied => "occupied",
            Self::Peer => "peer",
            Self::Permissions => "permissions",
            Self::Protocol => "protocol",
            Self::Query => "query",
            Self::RequiredIndex => "required_index",
            Self::ServerVersion => "server_version",
            Self::Settings => "settings",
            Self::UnsupportedSchema => "unsupported_schema",
            Self::Unavailable => "unavailable",
            Self::WrongLibrary => "wrong_library",
        }
    }
}

trait Credentials {
    fn read(&self, target: &Target) -> Result<Option<Password>, Failure>;
    fn save(&self, target: &Target, password: &Password) -> Result<(), Failure>;
}

struct Keychain;

impl Credentials for Keychain {
    fn read(&self, target: &Target) -> Result<Option<Password>, Failure> {
        native::read_password(target)
    }

    fn save(&self, target: &Target, password: &Password) -> Result<(), Failure> {
        native::save_password(target, password)
    }
}

pub enum Action {
    Check,
    Credentials(Password),
    Confirm,
    Cancel,
}

impl Action {
    pub fn credentials(password: String) -> Self {
        Self::Credentials(Password::from_input(password))
    }
}

pub enum Status {
    PasswordRequired { target: String },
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
    confirmation: Option<Confirmation>,
}

impl Connection {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            confirmation: None,
        }
    }

    pub fn perform(&mut self, action: Action) -> Status {
        self.perform_with(action, &Keychain)
    }

    fn perform_with(&mut self, action: Action, credentials: &impl Credentials) -> Status {
        if matches!(action, Action::Cancel) {
            self.confirmation = None;
            return Status::Canceled;
        }
        let previous = self.confirmation.take();
        let result = self.inspect(action, previous, credentials);
        result.unwrap_or_else(Status::Failed)
    }

    fn inspect(
        &mut self,
        action: Action,
        previous: Option<Confirmation>,
        credentials: &impl Credentials,
    ) -> Result<Status, Failure> {
        let local = LocalState::open(&self.directory)?;
        let target = local.target()?;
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
        let supplied = matches!(action, Action::Credentials(_));
        let confirmed = matches!(action, Action::Confirm);
        let mut password = match action {
            Action::Credentials(password) => password,
            _ => match credentials.read(&target)? {
                Some(password) => password,
                None => {
                    return Ok(Status::PasswordRequired {
                        target: target.description(),
                    });
                }
            },
        };
        password.validate()?;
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
        if supplied {
            credentials.save(&target, &password)?;
        }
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
        let _lock = settings::lock_file(&target.data.join(".agentic-graph-rag-init.lock"))?;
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
