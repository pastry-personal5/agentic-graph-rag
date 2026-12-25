/// The qualified Neo4j Community release.
pub const SERVER_VERSION: &str = "2026.11.0";
/// The current graph schema. Version 1 held only the library's identity,
/// versions 2 to 5 added imports, jobs, Browse and shared account copies.
/// Version 6 adds viewer occurrences, version 7 adds removal markers and
/// version 8 adds AI tasks and attempts.
/// Version 13 adds photo embeddings and frozen Index work.
/// Version 14 adds owner corrections and merge decisions.
/// Version 15 adds question attempts and answer cache entries.
/// Version 16 adds the owner's decisions about moves and copies.
/// Version 17 adds frame previews, frozen Review work and Review changes.
/// Version 18 adds saved web lookups and their findings.
/// Version 19 adds a label to each finding's value, and concept placements.
pub const SCHEMA_VERSION: u64 = 19;
/// How many leading definitions each version has, starting with version 1.
const DEFINITIONS: [usize; SCHEMA_VERSION as usize] = [
    2, 15, 18, 20, 25, 33, 40, 45, 46, 52, 55, 57, 60, 63, 65, 68, 76, 79, 84,
];

/// How many leading definitions a known schema version has.
pub fn definitions_in(version: u64) -> Option<usize> {
    let index = usize::try_from(version.checked_sub(1)?).ok()?;
    DEFINITIONS.get(index).copied()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    pub id: String,
    pub revision: u64,
    pub vector_ready: bool,
    /// The library opens, but imports wait for a backed-up schema upgrade.
    pub upgrade_required: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub id: String,
    pub schema: u64,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Constraint {
    Missing,
    Building,
    Online,
    Invalid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Graph {
    Empty,
    Library(Record),
    Foreign,
}

#[derive(Clone, Debug)]
pub struct Inspection {
    pub graph: Graph,
    /// Every planned constraint and index, in the order versions added them.
    pub definitions: Vec<Constraint>,
    pub foreign_schema: bool,
    /// Data that the recorded schema version does not include.
    pub other_graph_data: bool,
    /// Data that no version up to the current one includes.
    pub upgrade_graph_data: bool,
    pub vector_ready: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Initialize,
    Resume,
    ConfirmLibrary(Library),
    Open(Library),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocked {
    Occupied,
    WrongLibrary,
    UnsupportedSchema,
    RequiredIndex,
}

impl Inspection {
    pub fn decide(
        &self,
        expected_id: Option<&str>,
        pending_id: Option<&str>,
    ) -> Result<Decision, Blocked> {
        match &self.graph {
            Graph::Foreign => Err(Blocked::Occupied),
            Graph::Empty if expected_id.is_some() => Err(Blocked::WrongLibrary),
            Graph::Empty if self.foreign_schema => Err(Blocked::Occupied),
            Graph::Empty if self.definitions.contains(&Constraint::Invalid) => {
                Err(Blocked::RequiredIndex)
            }
            Graph::Empty if pending_id.is_some() => Ok(Decision::Resume),
            Graph::Empty if self.all(Constraint::Missing) => Ok(Decision::Initialize),
            Graph::Empty => Err(Blocked::Occupied),
            Graph::Library(record) => {
                if expected_id.or(pending_id).is_some_and(|id| id != record.id) {
                    return Err(Blocked::WrongLibrary);
                }
                let planned = definitions_in(record.schema).ok_or(Blocked::UnsupportedSchema)?;
                let upgrade_required = record.schema < SCHEMA_VERSION;
                if !self.online(planned) {
                    return Err(Blocked::RequiredIndex);
                }
                if pending_id.is_some() && (self.foreign_schema || self.other_graph_data) {
                    return Err(Blocked::Occupied);
                }
                let library = Library {
                    id: record.id.clone(),
                    revision: record.revision,
                    vector_ready: self.vector_ready,
                    upgrade_required,
                };
                if expected_id.or(pending_id).is_some() {
                    Ok(Decision::Open(library))
                } else {
                    Ok(Decision::ConfirmLibrary(library))
                }
            }
        }
    }

    /// Check that the store is exactly an earlier version of the library, and
    /// return that version. Only a recorded intent explains definitions left by
    /// an interrupted upgrade.
    pub fn check_upgrade(&self, expected_id: &str, intent: bool) -> Result<u64, Blocked> {
        let Graph::Library(record) = &self.graph else {
            return Err(Blocked::WrongLibrary);
        };
        if record.id != expected_id {
            return Err(Blocked::WrongLibrary);
        }
        let planned = definitions_in(record.schema)
            .filter(|_| record.schema < SCHEMA_VERSION)
            .ok_or(Blocked::UnsupportedSchema)?;
        if !self.online(planned) || self.definitions.contains(&Constraint::Invalid) {
            return Err(Blocked::RequiredIndex);
        }
        let started = self.definitions[planned..]
            .iter()
            .any(|state| *state != Constraint::Missing);
        // An interrupted upgrade can already hold records of the new version.
        let foreign_data = if intent {
            self.upgrade_graph_data
        } else {
            self.other_graph_data
        };
        if self.foreign_schema || foreign_data || (started && !intent) {
            return Err(Blocked::Occupied);
        }
        Ok(record.schema)
    }

    pub fn all(&self, expected: Constraint) -> bool {
        self.definitions.iter().all(|state| *state == expected)
    }

    fn online(&self, planned: usize) -> bool {
        self.definitions
            .get(..planned)
            .is_some_and(|found| found.iter().all(|state| *state == Constraint::Online))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> Inspection {
        Inspection {
            graph: Graph::Empty,
            definitions: vec![Constraint::Missing; definitions_in(SCHEMA_VERSION).unwrap()],
            foreign_schema: false,
            other_graph_data: false,
            upgrade_graph_data: false,
            vector_ready: false,
        }
    }

    #[test]
    fn setup_is_eligible_only_for_an_empty_store_or_its_recorded_partial_schema() {
        let mut store = empty();
        assert_eq!(store.decide(None, None), Ok(Decision::Initialize));
        assert_eq!(store.decide(Some("old"), None), Err(Blocked::WrongLibrary));
        store.definitions[0] = Constraint::Building;
        assert_eq!(store.decide(None, None), Err(Blocked::Occupied));
        assert_eq!(store.decide(None, Some("new")), Ok(Decision::Resume));
        store.foreign_schema = true;
        assert_eq!(store.decide(None, Some("new")), Err(Blocked::Occupied));
        store.graph = Graph::Foreign;
        assert_eq!(store.decide(None, Some("new")), Err(Blocked::Occupied));
    }

    #[test]
    fn opens_only_a_matching_versioned_library_with_online_required_indexes() {
        let mut store = empty();
        store.graph = Graph::Library(Record {
            id: "new".into(),
            schema: SCHEMA_VERSION,
            revision: 0,
        });
        store.definitions.fill(Constraint::Online);
        let library = Library {
            id: "new".into(),
            revision: 0,
            vector_ready: false,
            upgrade_required: false,
        };
        assert_eq!(
            store.decide(None, None),
            Ok(Decision::ConfirmLibrary(library.clone()))
        );
        assert_eq!(
            store.decide(None, Some("new")),
            Ok(Decision::Open(library.clone()))
        );
        assert_eq!(store.decide(Some("new"), None), Ok(Decision::Open(library)));
        assert_eq!(store.decide(Some("old"), None), Err(Blocked::WrongLibrary));
        store.definitions[1] = Constraint::Invalid;
        assert_eq!(store.decide(Some("new"), None), Err(Blocked::RequiredIndex));
        store.definitions[1] = Constraint::Online;
        if let Graph::Library(record) = &mut store.graph {
            record.schema += 1;
        }
        assert_eq!(
            store.decide(Some("new"), None),
            Err(Blocked::UnsupportedSchema)
        );
    }

    #[test]
    fn upgrades_only_the_exact_previous_library_or_its_recorded_partial_schema() {
        let mut store = empty();
        store.graph = Graph::Library(Record {
            id: "old".into(),
            schema: 1,
            revision: 0,
        });
        store.definitions[..2].fill(Constraint::Online);
        assert!(matches!(
            store.decide(Some("old"), None),
            Ok(Decision::Open(Library {
                upgrade_required: true,
                ..
            }))
        ));
        assert_eq!(store.check_upgrade("old", false), Ok(1));
        assert_eq!(
            store.check_upgrade("new", false),
            Err(Blocked::WrongLibrary)
        );
        store.definitions[2] = Constraint::Online;
        assert_eq!(store.check_upgrade("old", false), Err(Blocked::Occupied));
        assert_eq!(store.check_upgrade("old", true), Ok(1));
        store.definitions[3] = Constraint::Invalid;
        assert_eq!(
            store.check_upgrade("old", true),
            Err(Blocked::RequiredIndex)
        );
        store.definitions[3] = Constraint::Missing;
        // An interrupted upgrade leaves records that only its target version
        // has. Anything beyond those is foreign.
        store.other_graph_data = true;
        assert_eq!(store.check_upgrade("old", true), Ok(1));
        store.definitions[2] = Constraint::Missing;
        assert_eq!(store.check_upgrade("old", false), Err(Blocked::Occupied));
        store.upgrade_graph_data = true;
        assert_eq!(store.check_upgrade("old", true), Err(Blocked::Occupied));
        store.other_graph_data = false;
        store.upgrade_graph_data = false;
        store.foreign_schema = true;
        assert_eq!(store.check_upgrade("old", true), Err(Blocked::Occupied));
    }

    #[test]
    fn upgrades_the_import_schema_without_its_job_definitions() {
        let mut store = empty();
        store.graph = Graph::Library(Record {
            id: "old".into(),
            schema: 2,
            revision: 7,
        });
        store.definitions[..14].fill(Constraint::Online);
        assert_eq!(store.decide(Some("old"), None), Err(Blocked::RequiredIndex));
        assert_eq!(
            store.check_upgrade("old", true),
            Err(Blocked::RequiredIndex)
        );
        store.definitions[14] = Constraint::Online;
        assert!(matches!(
            store.decide(Some("old"), None),
            Ok(Decision::Open(Library {
                upgrade_required: true,
                ..
            }))
        ));
        assert_eq!(store.check_upgrade("old", false), Ok(2));
        store.definitions[15] = Constraint::Building;
        assert_eq!(store.check_upgrade("old", false), Err(Blocked::Occupied));
        assert_eq!(store.check_upgrade("old", true), Ok(2));
    }
}
