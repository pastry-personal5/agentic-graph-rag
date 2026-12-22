use super::*;

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_deletes_import_history_entries() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let library = Arc::new(fixture.open("app").unwrap());
    let inputs = TempDirectory::new();
    // Each export names its own account; the metadata check stops an account
    // from importing an export that belongs to another.
    let folder = export(&inputs.0, "history", "first@gmail.com", 1..2);
    let second_folder = export(&inputs.0, "history-second", "second@example.invalid", 1..2);
    let first = request("history-first", "first@gmail.com", &folder);
    let second = request("history-second", "second@example.invalid", &second_folder);
    let queue = open(&library, true);
    let store = queue.store();
    let queued = queue.start(&first).unwrap();
    queue.start(&second).unwrap();
    assert_eq!(queue.history(Kind::Import, None, 10).unwrap().len(), 2);
    assert_eq!(
        store.import_accounts().unwrap(),
        ["second@example.invalid", "first@gmail.com"]
    );
    let repeated = request("history-third", "First@GMAIL.COM", &folder);
    let repeated_job = queue.start(&repeated).unwrap();
    assert_eq!(
        store.import_accounts().unwrap(),
        ["First@GMAIL.COM", "second@example.invalid"]
    );
    store.hide_import(&first.id).unwrap();
    store.hide_import(&first.id).unwrap();
    assert_eq!(
        store.import_accounts().unwrap(),
        ["First@GMAIL.COM", "second@example.invalid"]
    );
    store.hide_import(&repeated.id).unwrap();
    queue.cancel(&repeated.id, repeated_job.generation).unwrap();
    assert_eq!(store.import_accounts().unwrap(), ["second@example.invalid"]);
    assert_eq!(store.job(&first.id), Ok(Some(queued)));
    assert!(queue.run_next().unwrap());
    assert_eq!(job(&queue, &first.id).state, State::Done);
    assert_eq!(job(&queue, &first.id).progress.unwrap().totals.created, 1);
    assert!(queue.run_next().unwrap());
    drop(queue);

    let queue = open(&library, true);
    let history = queue.history(Kind::Import, None, 10).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].id, second.id);
    assert_eq!(
        queue.store().import_accounts().unwrap(),
        ["second@example.invalid"]
    );
    assert_eq!(
        queue.store().hidden_import_ids().unwrap(),
        [first.id, repeated.id].into()
    );

    let store = queue.store();
    store
        .remove_recent_import_accounts(Some("second@example.invalid"))
        .unwrap();
    assert!(store.import_accounts().unwrap().is_empty());
    assert_eq!(queue.history(Kind::Import, None, 10).unwrap().len(), 1);
    queue.start(&second).unwrap();
    assert!(store.import_accounts().unwrap().is_empty());

    let newest = request("history-fourth", "Second@example.invalid", &second_folder);
    queue.start(&newest).unwrap();
    assert_eq!(store.import_accounts().unwrap(), ["Second@example.invalid"]);
    store.remove_recent_import_accounts(None).unwrap();
    drop(queue);

    let queue = open(&library, true);
    assert!(queue.store().import_accounts().unwrap().is_empty());
    assert_eq!(queue.history(Kind::Import, None, 10).unwrap().len(), 2);
}
