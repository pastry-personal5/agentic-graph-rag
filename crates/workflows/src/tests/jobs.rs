//! Runs the job queue with real imports against a disposable Neo4j instance.

use super::IntoServices;
use crate::import::*;
use crate::{Runner, Services};
use agr_domain::import::{Account, Digest, Hasher, Interruption};
use agr_domain::{
    ai::{self, Profile, Task, WaitReason},
    import::Counts,
    jobs::{
        self, Event, Job, JobQueue, JobStore, Kind, Notice, Payload, Phase, Reason, Request, State,
        StoreError, Trouble,
        tasks::{Attempt, Call, Clock, Dispatcher, Provider, Reply, TaskStore, Wait},
    },
};
use agr_library::{Batch, ImportError, Writable};
use agr_library::{FAULT, Failure, Fault, Jobs, import_fixture::FixtureLibrary};
use agr_takeout::source::{Limits, Selection};
use agr_takeout::testing::*;
use serde_json::json;
use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

type Queue = JobQueue<Jobs, Runner>;

fn open(services: impl IntoServices, app_closed: bool) -> Queue {
    watch(services, app_closed, Box::new(|_| {}))
}

fn watch(
    services: impl IntoServices,
    app_closed: bool,
    notify: Box<dyn Fn(Notice) + Send + Sync>,
) -> Queue {
    let services = services.into_services();
    JobQueue::open(
        Jobs(services.library.clone()),
        Runner(services),
        app_closed,
        notify,
    )
    .unwrap()
}

fn request(id: &str, owner: &str, folder: &Path) -> Request {
    Request {
        id: id.into(),
        account: Account::new(owner).unwrap(),
        payload: Payload::import(selection(folder)),
        limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
    }
}

fn selection(folder: &Path) -> jobs::Selection {
    jobs::Selection::Folder(folder.to_str().unwrap().into())
}

fn export(
    root: &Path,
    name: &str,
    account: &str,
    numbers: std::ops::Range<u64>,
) -> std::path::PathBuf {
    let mut files = vec![];
    for number in numbers {
        pair(&mut files, ENGLISH, &format!("{number}.jpg"), jpeg(number));
    }
    let path = root.join(name);
    write_folder(&path, &files);
    // The account check reads the export root, but the work inventory only
    // covers the service folders, so this file changes no counts.
    fs::write(path.join("account.yaml"), format!("account: {account}\n")).unwrap();
    path
}

fn job(queue: &Queue, id: &str) -> Job {
    queue.store().job(id).unwrap().unwrap()
}

fn state(queue: &Queue, id: &str) -> (State, Option<Reason>) {
    let job = job(queue, id);
    (job.state, job.reason)
}

fn troubles(queue: &Queue) -> Vec<Trouble> {
    queue.snapshot().unwrap().troubles
}

struct PhotoViewer {
    item: agr_domain::update::VerifiedItem,
    original: &'static [u8],
    downloads: std::sync::atomic::AtomicUsize,
    advances: std::sync::atomic::AtomicUsize,
}

impl agr_domain::update::ViewerSource for PhotoViewer {
    fn open(
        &self,
        _: &agr_domain::update::Request<'_>,
        account: &str,
        id: &str,
    ) -> Result<agr_domain::update::VerifiedItem, agr_domain::update::Stop> {
        assert_eq!(
            (account, id),
            (self.item.account_id.as_str(), self.item.item_id.as_str())
        );
        Ok(self.item.clone())
    }

    fn current(
        &self,
        request: &agr_domain::update::Request<'_>,
        account: &str,
        id: &str,
    ) -> Result<agr_domain::update::VerifiedItem, agr_domain::update::Stop> {
        self.open(request, account, id)
    }

    fn verify(
        &self,
        _: &agr_domain::update::Request<'_>,
        expected: &agr_domain::update::VerifiedItem,
    ) -> Result<agr_domain::update::VerifiedItem, agr_domain::update::Stop> {
        assert_eq!(*expected, self.item);
        Ok(self.item.clone())
    }

    fn read(
        &self,
        _: &agr_domain::update::Request<'_>,
        _: &agr_domain::update::VerifiedItem,
    ) -> Result<Option<agr_domain::update::Details>, agr_domain::update::Stop> {
        Ok(None)
    }

    fn download(
        &self,
        _: &agr_domain::update::Request<'_>,
        _: &agr_domain::update::VerifiedItem,
    ) -> Result<Vec<u8>, agr_domain::update::Stop> {
        self.downloads
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(self.original.to_vec())
    }

    fn fetch(
        &self,
        _: &agr_domain::update::Request<'_>,
        _: &agr_domain::update::VerifiedItem,
    ) -> Result<Option<Vec<u8>>, agr_domain::update::Stop> {
        panic!("description work requires the stored photo")
    }

    fn next(
        &self,
        _: &agr_domain::update::Request<'_>,
        _: &agr_domain::update::VerifiedItem,
    ) -> Result<agr_domain::update::Next, agr_domain::update::Stop> {
        self.advances
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(agr_domain::update::Next::End(self.item.clone()))
    }
}

mod accounting;
mod analysis;
mod concepts;
mod describe;
mod follow_up;
mod history;
mod places;
mod queue;
mod reimport;
mod review;
mod videos;
mod web;
