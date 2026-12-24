use super::{
    Failure,
    native::{Password, REQUEST_TIMEOUT, RESPONSE_LIMIT, Transport},
    settings::Target,
};
use agr_domain::library::{SCHEMA_VERSION, SERVER_VERSION};
use serde_json::{Value, json};
use std::time::Duration;

mod schema;
pub(crate) use schema::VectorIndexState;

/// A lock waiter can follow a transaction abandoned for the server's 60-second
/// idle limit.
const LOCK_TIMEOUT: Duration = Duration::from_secs(75);
const STATEMENT_TIMEOUT: Duration = Duration::from_secs(30);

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
            REQUEST_TIMEOUT,
        )?;
        verify_server_version(&version)?;
        let databases = self.query("system",
            "SHOW DATABASES YIELD name, type, currentStatus WHERE type = 'standard' RETURN name, currentStatus",
            json!({}), REQUEST_TIMEOUT)?;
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

    pub fn lock(&self, id: &str) -> Result<Transaction<'_>, Failure> {
        self.lock_version(id, SCHEMA_VERSION)
    }

    /// Lock a library that an upgrade has not published yet.
    pub fn lock_version(&self, id: &str, version: u64) -> Result<Transaction<'_>, Failure> {
        let path = format!("/db/{}/query/v2/tx", self.target.database);
        let (status, response) =
            self.transport
                .request(c"POST", &path, "{}", Some(self.password), REQUEST_TIMEOUT)?;
        let value = accepted(status, &response)?;
        let transaction_id = value
            .pointer("/transaction/id")
            .and_then(Value::as_str)
            .filter(|id| {
                !id.is_empty()
                    && id.len() <= 128
                    && id
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            })
            .ok_or(Failure::Protocol)?;
        let transaction = Transaction {
            store: self,
            path: format!("{path}/{transaction_id}"),
            finished: false,
        };
        // Writing the node takes its lock even when the value stays the same.
        let rows = transaction.run_for(
            "MATCH (l:AGRLibrary {key: 'library'}) SET l.revision = l.revision RETURN l.id, l.schema",
            json!({}),
            LOCK_TIMEOUT,
        )?;
        match rows.as_slice() {
            [row] if row[0] != json!(id) => Err(Failure::WrongLibrary),
            [row] if row[1] == json!(version) => Ok(transaction),
            [_] => Err(Failure::UpgradeRequired),
            _ => Err(Failure::WrongLibrary),
        }
    }

    pub fn select(&self, statement: &str, parameters: Value) -> Result<Vec<Vec<Value>>, Failure> {
        self.query(
            &self.target.database,
            statement,
            parameters,
            STATEMENT_TIMEOUT,
        )
    }

    pub(super) fn select_with_timeout(
        &self,
        statement: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Vec<Vec<Value>>, Failure> {
        self.query(&self.target.database, statement, params, timeout)
    }

    /// `select_with_timeout` for a response of at most `limit` bytes. The
    /// server also stops the statement, which it otherwise finishes after the
    /// app has stopped waiting.
    pub(super) fn select_up_to(
        &self,
        limit: usize,
        statement: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Vec<Vec<Value>>, Failure> {
        let seconds = timeout.as_millis().div_ceil(1000) as u64;
        let body =
            json!({"statement": statement, "parameters": params, "maxExecutionTime": seconds});
        self.send(limit, &self.target.database, statement, &body, timeout)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture_query(&self, statement: &str) -> Result<Vec<Vec<Value>>, Failure> {
        self.read(statement)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn profile_fixture(&self, statement: &str, parameters: Value) -> Value {
        let request = json!({
            "statement": format!("PROFILE {statement}"),
            "parameters": parameters,
        });
        let (status, response) = self
            .transport
            .request(
                c"POST",
                &format!("/db/{}/query/v2", self.target.database),
                &request.to_string(),
                Some(self.password),
                STATEMENT_TIMEOUT,
            )
            .unwrap();
        let mut response = accepted(status, &response).unwrap();
        response["profiledQueryPlan"].take()
    }

    fn read(&self, statement: &str) -> Result<Vec<Vec<Value>>, Failure> {
        self.query(&self.target.database, statement, json!({}), REQUEST_TIMEOUT)
    }

    fn query(
        &self,
        database: &str,
        statement: &str,
        parameters: Value,
        timeout: Duration,
    ) -> Result<Vec<Vec<Value>>, Failure> {
        let body = json!({ "statement": statement, "parameters": parameters });
        self.send(RESPONSE_LIMIT, database, statement, &body, timeout)
    }

    fn send(
        &self,
        limit: usize,
        database: &str,
        statement: &str,
        body: &Value,
        timeout: Duration,
    ) -> Result<Vec<Vec<Value>>, Failure> {
        let path = format!("/db/{database}/query/v2");
        let (status, response) = self.transport.request_up_to(
            limit,
            c"POST",
            &path,
            &body.to_string(),
            Some(self.password),
            timeout,
        )?;
        #[cfg(feature = "test-support")]
        if std::env::var_os("AGR_FIXTURE_SETTINGS").is_some()
            && let Ok(value) = serde_json::from_slice::<Value>(&response)
            && let Some(error) = value.pointer("/errors/0/message")
        {
            eprintln!("fixture query error: {error}\n{statement}");
        }
        parse_response(status, &response)
    }
}

/// An open graph transaction that holds the library's write lock. Dropping it
/// rolls it back.
pub struct Transaction<'a> {
    store: &'a Store<'a>,
    path: String,
    finished: bool,
}

impl Transaction<'_> {
    pub fn run(&self, statement: &str, parameters: Value) -> Result<Vec<Vec<Value>>, Failure> {
        self.run_for(statement, parameters, STATEMENT_TIMEOUT)
    }

    fn run_for(
        &self,
        statement: &str,
        parameters: Value,
        timeout: Duration,
    ) -> Result<Vec<Vec<Value>>, Failure> {
        let body = json!({ "statement": statement, "parameters": parameters }).to_string();
        let (status, response) = self.store.transport.request(
            c"POST",
            &self.path,
            &body,
            Some(self.store.password),
            timeout,
        )?;
        #[cfg(feature = "test-support")]
        if std::env::var_os("AGR_FIXTURE_SETTINGS").is_some()
            && let Ok(value) = serde_json::from_slice::<Value>(&response)
            && let Some(error) = value.pointer("/errors/0/message")
        {
            eprintln!("fixture query error: {error}\n{statement}");
        }
        parse_response(status, &response)
    }

    /// An error leaves the outcome unknown. Resolve it through a receipt. The
    /// acknowledgment has no rows.
    pub fn commit(mut self) -> Result<(), Failure> {
        self.finished = true;
        let path = format!("{}/commit", self.path);
        let (status, response) = self.store.transport.request(
            c"POST",
            &path,
            "{}",
            Some(self.store.password),
            STATEMENT_TIMEOUT,
        )?;
        accepted(status, &response).map(|_| ())
    }
}

impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        if !self.finished {
            // The server also rolls back an idle transaction by itself.
            let _ = self.store.transport.request(
                c"DELETE",
                &self.path,
                "",
                Some(self.store.password),
                REQUEST_TIMEOUT,
            );
        }
    }
}

fn verify_server_version(rows: &[Vec<Value>]) -> Result<(), Failure> {
    match rows {
        [row] if row.as_slice() == [SERVER_VERSION, "community"] => Ok(()),
        _ => Err(Failure::ServerVersion),
    }
}

/// Check the status and the errors that an accepted response can still carry.
fn accepted(status: u16, response: &[u8]) -> Result<Value, Failure> {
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
    Ok(value)
}

fn parse_response(status: u16, response: &[u8]) -> Result<Vec<Vec<Value>>, Failure> {
    let value = accepted(status, response)?;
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
