use super::{
    Failure, SCHEMA_VERSION,
    native::{Password, Transport},
    settings::Target,
};
use agentic_graph_rag_core::library::{Constraint, Graph, Inspection, Record, SERVER_VERSION};
use serde_json::{Value, json};
use std::{
    thread,
    time::{Duration, Instant},
};

const CONSTRAINTS: [(&str, &str, &str); 2] = [
    (
        "agr_library_key",
        "key",
        "CREATE CONSTRAINT agr_library_key IF NOT EXISTS FOR (l:AGRLibrary) REQUIRE l.key IS UNIQUE",
    ),
    (
        "agr_library_id",
        "id",
        "CREATE CONSTRAINT agr_library_id IF NOT EXISTS FOR (l:AGRLibrary) REQUIRE l.id IS UNIQUE",
    ),
];

pub struct Store<'a> {
    target: &'a Target,
    transport: &'a Transport,
    password: &'a Password,
}

pub fn verify_authentication(target: &Target, transport: &Transport) -> Result<(), Failure> {
    let (status, response) = transport.post(
        &target.database,
        r#"{"statement":"RETURN 1 AS probe"}"#,
        None,
    )?;
    match status {
        401 => {
            let value: Value = serde_json::from_slice(&response).map_err(|_| Failure::Protocol)?;
            if value.pointer("/errors/0/code").and_then(Value::as_str)
                == Some("Neo.ClientError.Security.Unauthorized")
            {
                Ok(())
            } else {
                Err(Failure::Protocol)
            }
        }
        202 if parse_response(status, &response).is_ok() => Err(Failure::AuthenticationDisabled),
        _ => Err(Failure::Protocol),
    }
}

impl<'a> Store<'a> {
    pub fn new(target: &'a Target, transport: &'a Transport, password: &'a Password) -> Self {
        Self {
            target,
            transport,
            password,
        }
    }

    pub fn identify(&self) -> Result<String, Failure> {
        let version = self.query(
            "system",
            "CALL dbms.components() YIELD name, versions, edition WHERE name = 'Neo4j Kernel' RETURN versions[0], edition",
            json!({}),
        )?;
        verify_server_version(&version)?;
        let databases = self.query("system",
            "SHOW DATABASES YIELD name, type, currentStatus WHERE type = 'standard' RETURN name, currentStatus",
            json!({}))?;
        if databases.as_slice() != [vec![json!(self.target.database), json!("online")]] {
            return Err(Failure::Database);
        }
        let identity = self.read("CALL db.info() YIELD id, name RETURN id, name")?;
        match identity.as_slice() {
            [row] if row.len() == 2 && row[1] == self.target.database => row[0]
                .as_str()
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .ok_or(Failure::Protocol),
            _ => Err(Failure::Database),
        }
    }

    pub fn inspect(&self) -> Result<Inspection, Failure> {
        let constraints = self.read(
            "SHOW CONSTRAINTS YIELD name, type, entityType, labelsOrTypes, properties, ownedIndex RETURN name, type, entityType, labelsOrTypes, properties, ownedIndex")?;
        let indexes = self.read(
            "SHOW INDEXES YIELD name, type, entityType, labelsOrTypes, properties, owningConstraint, state RETURN name, type, entityType, labelsOrTypes, properties, owningConstraint, state")?;
        let records = self.read(
            "MATCH (l:AGRLibrary) RETURN labels(l), l.key, l.id, l.schema, l.revision, size(keys(l)) LIMIT 2",
        )?;
        let occupation = self
            .read("RETURN EXISTS { MATCH (n) WHERE NOT n:AGRLibrary }, EXISTS { MATCH ()-->() }")?;
        let other_graph_data = match occupation.as_slice() {
            [row] if row.len() == 2 => {
                row[0].as_bool().ok_or(Failure::Protocol)?
                    || row[1].as_bool().ok_or(Failure::Protocol)?
            }
            _ => return Err(Failure::Protocol),
        };
        let graph = match records.as_slice() {
            [] if !other_graph_data => Graph::Empty,
            [row]
                if row.len() == 6
                    && row[0] == json!(["AGRLibrary"])
                    && row[1] == "library"
                    && row[5] == 4 =>
            {
                match (row[2].as_str(), row[3].as_u64(), row[4].as_u64()) {
                    (Some(id), Some(schema), Some(revision)) if valid_library_id(id) => {
                        Graph::Library(Record {
                            id: id.into(),
                            schema,
                            revision,
                        })
                    }
                    _ => Graph::Foreign,
                }
            }
            _ => Graph::Foreign,
        };
        let foreign_schema = constraints.iter().any(|row| !named_constraint(row))
            || indexes
                .iter()
                .any(|row| !named_constraint(row) && !default_lookup(row));
        let mut states = [Constraint::Missing; 2];
        for (slot, (name, property, _)) in states.iter_mut().zip(CONSTRAINTS) {
            let constraint = constraints
                .iter()
                .find(|row| row.first().is_some_and(|v| v == name));
            let index = indexes
                .iter()
                .find(|row| row.first().is_some_and(|v| v == name));
            *slot = match (constraint, index) {
                (None, None) => Constraint::Missing,
                (Some(constraint), Some(index))
                    if constraint.len() == 6
                        && (constraint[1] == "UNIQUENESS"
                            || constraint[1] == "NODE_PROPERTY_UNIQUENESS")
                        && constraint[2] == "NODE"
                        && constraint[3] == json!(["AGRLibrary"])
                        && constraint[4] == json!([property])
                        && constraint[5] == name
                        && index.len() == 7
                        && index[1] == "RANGE"
                        && index[2] == "NODE"
                        && index[3] == json!(["AGRLibrary"])
                        && index[4] == json!([property])
                        && index[5] == name =>
                {
                    match index[6].as_str() {
                        Some("ONLINE") => Constraint::Online,
                        Some("POPULATING") => Constraint::Building,
                        _ => Constraint::Invalid,
                    }
                }
                _ => Constraint::Invalid,
            };
        }
        Ok(Inspection {
            graph,
            constraints: states,
            foreign_schema,
            other_graph_data,
            vector_ready: false,
        })
    }

    pub fn initialize(&self, id: &str) -> Result<(), Failure> {
        for (index, (_, _, statement)) in CONSTRAINTS.iter().enumerate() {
            let inspection = self.inspect()?;
            if inspection.decide(None, Some(id))
                != Ok(agentic_graph_rag_core::library::Decision::Resume)
            {
                return Err(Failure::Occupied);
            }
            if inspection.constraints[index] == Constraint::Missing {
                self.query(&self.target.database, statement, json!({}))?;
            }
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let inspection = self.inspect()?;
            if inspection.decide(None, Some(id))
                != Ok(agentic_graph_rag_core::library::Decision::Resume)
            {
                return Err(Failure::Occupied);
            }
            if inspection.constraints == [Constraint::Online; 2] {
                break;
            }
            if Instant::now() >= deadline {
                return Err(Failure::RequiredIndex);
            }
            thread::sleep(Duration::from_millis(100));
        }
        let rows = self.query(&self.target.database,
            "WITH 1 AS guard WHERE NOT EXISTS { MATCH (n) } CREATE (l:AGRLibrary {key: 'library', id: $id, schema: $schema, revision: 0}) RETURN l.id",
            json!({"id": id, "schema": SCHEMA_VERSION}))?;
        if rows.as_slice() == [vec![json!(id)]] {
            Ok(())
        } else {
            Err(Failure::Occupied)
        }
    }

    #[cfg(test)]
    pub fn fixture_query(&self, statement: &str) -> Result<Vec<Vec<Value>>, Failure> {
        self.read(statement)
    }

    #[cfg(test)]
    pub fn install_first_fixture_constraint(&self) -> Result<(), Failure> {
        self.read(CONSTRAINTS[0].2).map(|_| ())
    }

    fn read(&self, statement: &str) -> Result<Vec<Vec<Value>>, Failure> {
        self.query(&self.target.database, statement, json!({}))
    }

    fn query(
        &self,
        database: &str,
        statement: &str,
        parameters: Value,
    ) -> Result<Vec<Vec<Value>>, Failure> {
        let body = json!({ "statement": statement, "parameters": parameters }).to_string();
        let (status, response) = self.transport.post(database, &body, Some(self.password))?;
        parse_response(status, &response)
    }
}

fn verify_server_version(rows: &[Vec<Value>]) -> Result<(), Failure> {
    match rows {
        [row] if row.as_slice() == [SERVER_VERSION, "community"] => Ok(()),
        _ => Err(Failure::ServerVersion),
    }
}

fn parse_response(status: u16, response: &[u8]) -> Result<Vec<Vec<Value>>, Failure> {
    if status == 401 {
        return Err(Failure::Credentials);
    }
    if status != 202 {
        return Err(Failure::Protocol);
    }
    let value: Value = serde_json::from_slice(response).map_err(|_| Failure::Protocol)?;
    if let Some(errors) = value.get("errors")
        && !errors.as_array().is_some_and(Vec::is_empty)
    {
        return Err(Failure::Query);
    }
    let fields = value
        .pointer("/data/fields")
        .and_then(Value::as_array)
        .ok_or(Failure::Protocol)?;
    if !fields.iter().all(Value::is_string) {
        return Err(Failure::Protocol);
    }
    value
        .pointer("/data/values")
        .and_then(Value::as_array)
        .ok_or(Failure::Protocol)?
        .iter()
        .map(|row| {
            row.as_array()
                .filter(|row| row.len() == fields.len())
                .cloned()
                .ok_or(Failure::Protocol)
        })
        .collect()
}

fn default_lookup(row: &[Value]) -> bool {
    row.len() == 7
        && row[1] == "LOOKUP"
        && row[3].is_null()
        && row[4].is_null()
        && row[5].is_null()
        && row[6] == "ONLINE"
        && ((row[0] == "index_460996c0" && row[2] == "NODE")
            || (row[0] == "index_1b9dcc97" && row[2] == "RELATIONSHIP"))
}

fn named_constraint(row: &[Value]) -> bool {
    row.first()
        .is_some_and(|value| CONSTRAINTS.iter().any(|(name, _, _)| value == *name))
}

fn valid_library_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_the_qualified_community_kernel() {
        assert_eq!(
            verify_server_version(&[vec![json!(SERVER_VERSION), json!("community")]]),
            Ok(())
        );
        assert_eq!(
            verify_server_version(&[vec![json!("2026.10.0"), json!("community")]]),
            Err(Failure::ServerVersion)
        );
        assert_eq!(
            verify_server_version(&[vec![json!(SERVER_VERSION), json!("enterprise")]]),
            Err(Failure::ServerVersion)
        );
    }

    #[test]
    fn validates_status_response_errors_and_row_shape() {
        let response = br#"{"data":{"fields":["id"],"values":[[1]]}}"#;
        assert_eq!(parse_response(202, response), Ok(vec![vec![json!(1)]]));
        assert_eq!(parse_response(302, response), Err(Failure::Protocol));
        assert_eq!(parse_response(401, response), Err(Failure::Credentials));
        assert_eq!(
            parse_response(202, br#"{"errors":[{"message":"private"}]}"#),
            Err(Failure::Query)
        );
        assert_eq!(
            parse_response(202, br#"{"data":{"fields":["id"],"values":[[]]}}"#),
            Err(Failure::Protocol)
        );
    }
}
