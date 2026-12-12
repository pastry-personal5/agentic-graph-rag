/// P1-M4 supports the qualified Neo4j Community release and library schema.
pub const SERVER_VERSION: &str = "2026.11.0";
pub const SCHEMA_VERSION: u64 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    pub id: String,
    pub revision: u64,
    pub vector_ready: bool,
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
    pub constraints: [Constraint; 2],
    pub foreign_schema: bool,
    pub other_graph_data: bool,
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
            Graph::Empty if self.constraints.contains(&Constraint::Invalid) => {
                Err(Blocked::RequiredIndex)
            }
            Graph::Empty if pending_id.is_some() => Ok(Decision::Resume),
            Graph::Empty if self.constraints == [Constraint::Missing; 2] => {
                Ok(Decision::Initialize)
            }
            Graph::Empty => Err(Blocked::Occupied),
            Graph::Library(record) => {
                if expected_id.or(pending_id).is_some_and(|id| id != record.id) {
                    return Err(Blocked::WrongLibrary);
                }
                if record.schema != SCHEMA_VERSION {
                    return Err(Blocked::UnsupportedSchema);
                }
                if self.constraints != [Constraint::Online; 2] {
                    return Err(Blocked::RequiredIndex);
                }
                if pending_id.is_some()
                    && (self.foreign_schema || self.other_graph_data || record.revision != 0)
                {
                    return Err(Blocked::Occupied);
                }
                let library = Library {
                    id: record.id.clone(),
                    revision: record.revision,
                    vector_ready: self.vector_ready,
                };
                if expected_id.or(pending_id).is_some() {
                    Ok(Decision::Open(library))
                } else {
                    Ok(Decision::ConfirmLibrary(library))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> Inspection {
        Inspection {
            graph: Graph::Empty,
            constraints: [Constraint::Missing; 2],
            foreign_schema: false,
            other_graph_data: false,
            vector_ready: false,
        }
    }

    #[test]
    fn setup_is_eligible_only_for_an_empty_store_or_its_recorded_partial_schema() {
        let mut store = empty();
        assert_eq!(store.decide(None, None), Ok(Decision::Initialize));
        assert_eq!(store.decide(Some("old"), None), Err(Blocked::WrongLibrary));
        store.constraints[0] = Constraint::Building;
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
        store.constraints = [Constraint::Online; 2];
        let library = Library {
            id: "new".into(),
            revision: 0,
            vector_ready: false,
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
        store.constraints[1] = Constraint::Invalid;
        assert_eq!(store.decide(Some("new"), None), Err(Blocked::RequiredIndex));
        store.constraints[1] = Constraint::Online;
        if let Graph::Library(record) = &mut store.graph {
            record.schema += 1;
        }
        assert_eq!(
            store.decide(Some("new"), None),
            Err(Blocked::UnsupportedSchema)
        );
    }
}
