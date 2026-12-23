use super::ffi;
use agr_domain::graph::{
    Availability, Coverage, Cursor, EvidenceCursor, EvidenceGroup, EvidencePage, Filters, Group,
    NodeId, PAGE_SIZE, Page, RelationId, Request as PageRequest,
};
use agr_library::{Connection, Failure, browse::Browse};
use cxx_qt::CxxQtThread;
use std::{
    cell::RefCell,
    io,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError, mpsc},
    thread::{self, JoinHandle},
};

#[derive(Clone)]
pub(super) enum Action {
    Coverage,
    Initial {
        node: NodeId,
        root: NodeId,
        filters: Filters,
    },
    Pages {
        node: NodeId,
        root: NodeId,
        filters: Filters,
        groups: Vec<(Group, Cursor)>,
    },
    Evidence {
        relation: RelationId,
        group: EvidenceGroup,
        cursor: Option<EvidenceCursor>,
    },
}

pub(super) enum Data {
    Coverage(Coverage),
    Pages {
        availability: Option<Box<Availability>>,
        pages: Vec<(Group, Page)>,
    },
    Evidence(Option<Box<EvidencePage>>),
    RestartSimilarity,
}

pub(super) struct Reply {
    pub data: Option<Data>,
    pub revision: u64,
    pub root: PathBuf,
}

impl Action {
    fn read(&self, db: &Browse) -> Result<Reply, Failure> {
        let revision = db.revision()?;
        let data = self.read_data(db, revision)?;
        let observed = db.revision()?;
        Ok(Reply {
            data: if observed == revision { data } else { None },
            revision: observed,
            root: db.root().to_owned(),
        })
    }

    fn read_data(&self, db: &Browse, revision: u64) -> Result<Option<Data>, Failure> {
        match self {
            Self::Coverage => {
                let read = db.graph_coverage()?;
                Ok(read
                    .value
                    .filter(|_| read.observed == revision)
                    .map(Data::Coverage))
            }
            Self::Initial {
                node,
                root,
                filters,
            } => {
                let Some(mut availability) = db
                    .graph_availability(node.clone(), filters.clone(), Some(root.clone()))?
                    .value
                    .filter(|value| value.revision == revision)
                else {
                    return Ok(None);
                };
                let mut pages = Vec::new();
                for (group, size) in initial_sizes(&availability.groups) {
                    let request = request(node, root, filters, group, size);
                    let Some(page) = db
                        .graph_page(request, None)?
                        .value
                        .filter(|page| page.revision == revision)
                    else {
                        return Ok(None);
                    };
                    if page.similarity.is_some() {
                        availability.similarity = page.similarity;
                    }
                    pages.push((group, page));
                }
                Ok(Some(Data::Pages {
                    availability: Some(Box::new(availability)),
                    pages,
                }))
            }
            Self::Pages {
                node,
                root,
                filters,
                groups,
            } => {
                let mut pages = Vec::new();
                for (group, cursor) in groups {
                    let request = request(node, root, filters, *group, cursor.request.size);
                    let Some(page) = db
                        .graph_page(request, Some(cursor))?
                        .value
                        .filter(|page| page.revision == revision)
                    else {
                        return Ok((group.0 == agr_domain::graph::RelationKind::Similarity)
                            .then_some(Data::RestartSimilarity));
                    };
                    if page.similarity == Some(agr_domain::graph::SimilarityStatus::Failed) {
                        return Err(Failure::Query);
                    }
                    pages.push((*group, page));
                }
                Ok(Some(Data::Pages {
                    availability: None,
                    pages,
                }))
            }
            Self::Evidence {
                relation,
                group,
                cursor,
            } => {
                let read = db.graph_evidence(relation, *group, cursor.as_ref())?;
                Ok(read
                    .value
                    .filter(|_| read.observed == revision)
                    .map(|page| Data::Evidence(page.map(Box::new))))
            }
        }
    }
}

pub(super) fn initial_sizes(groups: &[(Group, usize)]) -> Vec<(Group, usize)> {
    let mut sizes = vec![0; groups.len()];
    let mut remaining = PAGE_SIZE;
    while remaining > 0 {
        let start = remaining;
        for (index, &(_, available)) in groups.iter().enumerate() {
            if sizes[index] < available {
                sizes[index] += 1;
                remaining -= 1;
                if remaining == 0 {
                    break;
                }
            }
        }
        if remaining == start {
            break;
        }
    }
    groups
        .iter()
        .zip(sizes)
        .map(|(&(group, _), size)| (group, size))
        .collect()
}

fn request(
    node: &NodeId,
    root: &NodeId,
    filters: &Filters,
    group: Group,
    size: usize,
) -> PageRequest {
    PageRequest {
        focus: node.clone(),
        kind: group.0,
        direction: group.1,
        size,
        filters: filters.clone(),
        root: Some(root.clone()),
    }
}

pub(super) struct Job {
    pub library: String,
    pub session: u64,
    pub historical: bool,
    pub receiver: CxxQtThread<ffi::GraphController>,
    pub lane: super::Lane,
    pub generation: u64,
    pub action: Action,
}

thread_local! {
    pub(super) static SENDER: RefCell<Option<mpsc::Sender<Job>>> = const { RefCell::new(None) };
}

pub struct GraphWorker(Option<JoinHandle<()>>);

impl GraphWorker {
    pub fn start(connection: Arc<Mutex<Connection>>) -> io::Result<Self> {
        let (send, receive) = mpsc::channel::<Job>();
        let worker = thread::Builder::new()
            .name("traverse".into())
            .spawn(move || {
                let mut epoch = None;
                let mut db = None;
                for job in receive {
                    if job.receiver.is_destroyed() {
                        continue;
                    }
                    let binding = (job.library, job.session);
                    if epoch.as_ref() != Some(&binding) {
                        db = None;
                        epoch = Some(binding.clone());
                    }
                    let result = (|| {
                        if db.is_none() {
                            db = Some(
                                connection
                                    .lock()
                                    .unwrap_or_else(PoisonError::into_inner)
                                    .open_for_browse(&binding.0, binding.1)?,
                            );
                        }
                        let db = db.as_mut().ok_or(Failure::Unavailable)?;
                        db.historical = job.historical;
                        job.action.read(db)
                    })();
                    if result.is_err() {
                        db = None;
                    }
                    let _ = job.receiver.queue(move |controller| {
                        controller.complete(
                            job.session,
                            job.lane,
                            job.generation,
                            job.action,
                            result,
                        )
                    });
                }
            })?;
        SENDER.with(|cell| cell.replace(Some(send)));
        Ok(Self(Some(worker)))
    }
}

impl Drop for GraphWorker {
    fn drop(&mut self) {
        SENDER.with(|cell| cell.replace(None));
        if let Some(worker) = self.0.take() {
            let _ = worker.join();
        }
    }
}
