//! Local diagnostic inspection, with removal reconciliation under the library lock.
use agr_ai::exchanges::{Filter, Store};
use agr_library::Connection;
use serde_json::{Value, json};
use std::{
    io::{self, Read},
    path::PathBuf,
    sync::Arc,
};

pub fn run(args: &[String]) -> Result<(), String> {
    let [action, options @ ..] = args else {
        return Err("Usage: --ai-exchanges health|list|examples|labels|feedback [options]".into());
    };
    let directory = std::env::home_dir()
        .ok_or("Home directory unavailable")?
        .join("Library/Application Support/Agentic Graph RAG");
    let config = std::path::absolute("config/global_config.yaml")
        .map_err(|_| "Configuration unavailable")?;
    let (directory, config, libraries) =
        match std::env::var_os("AGENTIC_GRAPH_RAG_LIBRARY_SETTINGS") {
            Some(fixture) => {
                let directory = PathBuf::from(fixture);
                let config = directory.join("global_config.yaml");
                let libraries = directory.parent().map(|parent| parent.join("libraries"));
                (directory, config, libraries)
            }
            None => (directory, config, None),
        };
    let store = Arc::new(Store::local(directory.clone()));
    if action == "health" {
        if !options.is_empty() {
            return Err("Health takes no options".into());
        }
        let health = store.health().map_err(|_| "Exchange storage unavailable")?;
        println!(
            "{}",
            serde_json::to_string_pretty(&health).map_err(|_| "Serialization failed")?
        );
        return Ok(());
    }
    let mut connection = Connection::new(directory, config).with_exchanges(store.clone());
    if let Some(libraries) = libraries {
        connection = connection.with_libraries(libraries);
    }
    let browse = connection
        .open_bound_for_browse(0)
        .map_err(|_| "Library unavailable")?;
    let library = browse.library_id();
    let mut filter = Filter::default();
    let mut alternative = None;
    let mut i = 0;
    while i < options.len() {
        let flag = options[i].as_str();
        if flag == "--payloads" {
            filter.payloads = true;
            i += 1;
            continue;
        }
        let value = options.get(i + 1).ok_or("Missing option value")?.as_str();
        match flag {
            "--id" => filter.identity = Some(value),
            "--stage" => filter.stage = Some(value),
            "--kind" => filter.kind = Some(value),
            "--backend" => filter.backend = Some(value),
            "--outcome" => filter.outcome = Some(value),
            "--since" => filter.since = Some(value.parse().map_err(|_| "Invalid time")?),
            "--until" => filter.until = Some(value.parse().map_err(|_| "Invalid time")?),
            "--after" => {
                let (time, id) = value
                    .split_once(',')
                    .ok_or("Use --after UTC_MILLISECONDS,ID")?;
                filter.after = Some((time.parse().map_err(|_| "Invalid cursor")?, id));
            }
            "--alternative" => alternative = Some(value),
            _ => return Err("Unknown option".into()),
        }
        i += 2;
    }
    let feedback = if action == "feedback" {
        let mut input = String::new();
        io::stdin()
            .read_to_string(&mut input)
            .map_err(|_| "Feedback unavailable")?;
        Some(serde_json::from_str::<Value>(&input).map_err(|_| "Invalid feedback JSON")?)
    } else {
        None
    };
    let response = browse
        .with_exchange_removals(|| -> Result<Value, String> {
            match action.as_str() {
                "list" => store
                    .inspect_filtered(library, &filter)
                    .map(|rows| json!(rows)),
                "examples" => store
                    .examples(library, filter.identity, filter.after)
                    .map(|rows| json!(rows)),
                "labels" => store
                    .labels(library, filter.identity.ok_or("--id required")?)
                    .map(|rows| json!(rows)),
                "feedback" => store
                    .feedback(
                        library,
                        filter.identity.ok_or("--id required")?,
                        alternative,
                        feedback.as_ref().ok_or("Feedback required")?,
                    )
                    .map(|id| json!({"id":id})),
                _ => return Err("Unknown action".into()),
            }
            .map_err(|_| "Exchange storage unavailable or target invalid".into())
        })
        .map_err(|_| "Removal state unavailable")??;
    println!(
        "{}",
        serde_json::to_string_pretty(&response).map_err(|_| "Serialization failed")?
    );
    Ok(())
}
