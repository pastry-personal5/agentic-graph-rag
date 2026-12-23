//! Ask's chat session and worker. Model and database work never runs on Qt's
//! thread, and delivery is fenced by the library session and turn generation.

use agr_ai::Service;
use agr_domain::{
    ask::{Answer, Citation, Media, Scope},
    browse::ThumbnailRef,
    jobs::Cancel,
};
use agr_library::{Connection, Failure};
use agr_workflows::ask::{Question, Update};
use cxx_qt::{CxxQtThread, CxxQtType, Threading};
use cxx_qt_lib::{QDate, QString, QTimeZone};
use serde_json::{Value, json};
use std::{
    io,
    path::PathBuf,
    pin::Pin,
    sync::{
        Arc, Mutex,
        mpsc::{self, Sender},
    },
    thread::{self, JoinHandle},
};

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, view, READ = view, NOTIFY = view_changed)]
        type AskController = super::AskControllerRust;
        fn view(self: &AskController) -> QString;
        #[qinvokable]
        fn bind(self: Pin<&mut AskController>, library: &QString);
        #[qinvokable]
        #[cxx_name = "setHistorical"]
        fn set_historical(self: Pin<&mut AskController>, shown: bool);
        #[qinvokable]
        fn submit(
            self: Pin<&mut AskController>,
            question: &QString,
            account: &QString,
            anchor: &QString,
        );
        #[qinvokable]
        fn stop(self: Pin<&mut AskController>);
        #[qinvokable]
        #[cxx_name = "newChat"]
        fn new_chat(self: Pin<&mut AskController>);
        #[qinvokable]
        fn retry(self: Pin<&mut AskController>, turn: &QString);
        #[qinvokable]
        fn observe(self: Pin<&mut AskController>, revision: &QString);
        #[qinvokable]
        #[cxx_name = "loadMore"]
        fn load_more(self: Pin<&mut AskController>, turn: &QString);
        #[qinvokable]
        #[cxx_name = "openCitation"]
        fn open_citation(self: Pin<&mut AskController>, turn: &QString, block: i32, citation: i32);
        #[qinvokable]
        #[cxx_name = "closeCitation"]
        fn close_citation(self: Pin<&mut AskController>);
        #[qsignal]
        #[cxx_name = "viewChanged"]
        fn view_changed(self: Pin<&mut AskController>);
    }
    impl cxx_qt::Threading for AskController {}
}

struct Turn {
    id: String,
    question: String,
    scope: Scope,
    account_label: Option<String>,
    context: Option<agr_domain::ask::Plan>,
    answer: Answer,
    pending: bool,
    loading_more: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct CitationTarget {
    turn: String,
    block: usize,
    index: usize,
    revision: u64,
    evidence: Citation,
}

impl Turn {
    fn citation(&self, block: usize, index: usize) -> Option<Citation> {
        if block == usize::MAX {
            Some(Citation {
                media: self.answer.evidence.rows.get(index)?.clone(),
                version: String::new(),
                field: "query match".into(),
                quote: "Recorded matching item under the question’s interpreted scope.".into(),
                start: None,
                end: None,
                frame_ms: None,
                frame_key: None,
            })
        } else {
            self.answer.blocks.get(block)?.citations.get(index).cloned()
        }
    }
}

impl CitationTarget {
    fn current(&self, turns: &[Turn]) -> bool {
        turns.iter().any(|turn| {
            turn.id == self.turn
                && turn.answer.revision == self.revision
                && turn.citation(self.block, self.index).as_ref() == Some(&self.evidence)
        })
    }
}

#[derive(Default)]
pub struct AskControllerRust {
    library: String,
    /// Whether new questions cover historical records.
    historical: bool,
    session: u64,
    generation: u64,
    turns: Vec<Turn>,
    active: Option<Cancel>,
    observed: Option<u64>,
    root: Option<PathBuf>,
    assets: Option<u64>,
    accounts: Vec<agr_domain::browse::AccountOption>,
    accounts_revision: Option<u64>,
    citation: Option<CitationTarget>,
    pending_citation: Option<CitationTarget>,
    error: String,
    exchange_store: Option<Arc<agr_ai::exchanges::Store>>,
}

impl Drop for AskControllerRust {
    fn drop(&mut self) {
        if let Some(cancel) = self.active.take() {
            cancel.set();
        }
        if let Some(epoch) = self.assets.take() {
            crate::browse_images::release(epoch);
        }
    }
}

impl AskControllerRust {
    fn accepts_delivery(&self, session: u64, generation: u64, event: &Delivery) -> bool {
        session == self.session
            && (generation == self.generation || matches!(event, Delivery::Bound { .. }))
    }

    fn account_label(&self, id: Option<&str>) -> Option<String> {
        id.map(|id| {
            self.accounts
                .iter()
                .find(|account| account.id == id)
                .map(|account| account.address.clone())
                .unwrap_or_else(|| "Unavailable account".into())
        })
    }
}

enum Command {
    Bind,
    RefreshAccounts,
    Ask {
        question: Question,
        cancel: Cancel,
    },
    Page {
        turn: String,
        plan: agr_domain::ask::Plan,
        scope: Scope,
        after: String,
        revision: u64,
    },
    Citation(Box<CitationTarget>),
}

struct Work {
    receiver: CxxQtThread<ffi::AskController>,
    library: String,
    session: u64,
    generation: u64,
    command: Command,
}

enum Delivery {
    Bound {
        root: PathBuf,
        accounts: Vec<agr_domain::browse::AccountOption>,
        revision: u64,
    },
    Progress(Update),
    Answer(Box<Answer>),
    Page {
        turn: String,
        result: agr_domain::ask::Evidence,
    },
    Citation(Box<CitationTarget>),
    Failed(Failure),
    EvidenceFailed {
        turn: Option<String>,
        error: Failure,
    },
    Revision(u64),
}

struct Workers {
    questions: Sender<Work>,
    evidence: Sender<Work>,
}

static SENDER: Mutex<Option<Workers>> = Mutex::new(None);

pub struct AskWorker(Vec<JoinHandle<()>>);

impl AskWorker {
    pub fn start(connection: Arc<Mutex<Connection>>, ai: Arc<Service>) -> io::Result<Self> {
        let (questions, ask) = Self::lane("ask", connection.clone(), ai.clone(), true)?;
        let (evidence, read) = Self::lane("ask-evidence", connection, ai, false)?;
        *SENDER
            .lock()
            .map_err(|_| io::Error::other("Ask worker unavailable"))? = Some(Workers {
            questions,
            evidence,
        });
        Ok(Self(vec![ask, read]))
    }

    fn lane(
        name: &str,
        connection: Arc<Mutex<Connection>>,
        ai: Arc<Service>,
        reconcile: bool,
    ) -> io::Result<(Sender<Work>, JoinHandle<()>)> {
        let (send, receive) = mpsc::channel::<Work>();
        let thread = thread::Builder::new().name(name.into()).spawn(move || {
            let mut reconciled = None;
            while let Ok(work) = receive.recv() {
                let deliver = |event| {
                    let session = work.session;
                    let generation = work.generation;
                    let trace = ai.exchanges.clone();
                    let context = match &work.command {
                        Command::Ask { question, .. } => {
                            let mut context = agr_domain::exchanges::Context::question(&work.library,&question.id);
                            context.media.extend(question.scope.anchor.iter().cloned());
                            Some(context)
                        }
                        Command::Page {turn,..} => Some(agr_domain::exchanges::Context::question(&work.library,turn)),
                        _ => None,
                    };
                    let _ = work.receiver.queue(move |mut controller| {
                        controller.as_mut().rust_mut().exchange_store=Some(trace.clone());
                        let capture = context.and_then(|mut context| {
                            let accepted=controller.accepts_delivery(session,generation,&event);
                            let (kind, data) = match &event {
                                Delivery::Answer(answer) => {
                                    context.media.extend(agr_workflows::ask::evidence_media(&answer.evidence));
                                    ("delivery",serde_json::json!({"accepted":accepted,"answer":answer,"session":session,"generation":generation}))
                                }
                                Delivery::Page { result,.. } => {
                                    context.media.extend(agr_workflows::ask::evidence_media(result));
                                    ("evidence_page",serde_json::json!({"accepted":accepted,"result":result}))
                                }
                                Delivery::Progress(Update::Withdraw) => ("withdrawal",serde_json::json!({"accepted":accepted})),
                                Delivery::Failed(error) => ("delivery_failure",serde_json::json!({"accepted":accepted,"error":format!("{error:?}")})),
                                _ => return None,
                            };
                            Some((context,kind,data))
                        });
                        controller.as_mut().deliver(session, generation, event);
                        if let Some((context,kind,mut data))=capture {
                            if kind == "delivery" && data["accepted"] == true
                                && let Some(turn) = controller.turns.iter().find(|turn| turn.id == context.run)
                            {
                                data["displayed_answer"] = serde_json::json!(turn.answer);
                            }
                            trace.record_async(context,agr_platform::new_id().unwrap_or_else(|_|format!("{session}:{generation}:{kind}")),kind,data);
                        }
                    });
                };
                let result = (|| {
                    let mut db = connection
                        .lock()
                        .map_err(|_| Failure::Unavailable)?
                        .open_for_browse(&work.library, work.session)?;
                    db.historical = match &work.command {
                        Command::Ask { question, .. } => question.scope.historical,
                        Command::Page { scope, .. } => scope.historical,
                        _ => false,
                    };
                    let binding = (&work.library, work.session);
                    if reconcile
                        && reconciled
                            .as_ref()
                            .map(|(library, session)| (library, *session))
                            != Some(binding)
                    {
                        db.reconcile_questions()?;
                        reconciled = Some((work.library.clone(), work.session));
                    }
                    match &work.command {
                        Command::Bind | Command::RefreshAccounts => {
                            let accounts = db.consistent(|db| db.accounts())?;
                            if accounts.started != accounts.observed {
                                return Err(Failure::Unavailable);
                            }
                            deliver(Delivery::Bound {
                                root: db.root().to_owned(),
                                accounts: accounts.value,
                                revision: accounts.observed,
                            });
                        }
                        Command::Ask { question, cancel } => {
                            let mut answer =
                                agr_workflows::ask::run(&db, &ai, question, cancel, |event| {
                                    deliver(Delivery::Progress(event))
                                })?;
                            if (!answer.evidence.rows.is_empty()
                                || !answer.blocks.is_empty()
                                || answer.status == "complete")
                                && db.revision()? != answer.revision
                            {
                                answer.blocks.clear();
                                answer.evidence = Default::default();
                                answer.status = "changed".into();
                                answer.text = "The library changed. Run the question again.".into();
                            }
                            deliver(Delivery::Answer(Box::new(answer)));
                        }
                        Command::Page {
                            turn,
                            plan,
                            scope,
                            after,
                            revision,
                        } => {
                            let page = db.ask_page(plan, scope, Some(after))?;
                            if page.started != page.observed || page.observed != *revision {
                                deliver(Delivery::Revision(page.observed));
                                return Ok(());
                            }
                            deliver(Delivery::Page {
                                turn: turn.clone(),
                                result: page.value,
                            });
                        }
                        Command::Citation(target) => {
                            let current = db.revision()?;
                            if current != target.revision {
                                deliver(Delivery::Revision(current));
                                return Ok(());
                            }
                            deliver(Delivery::Citation(target.clone()));
                        }
                    }
                    Ok::<(), Failure>(())
                })();
                if let Err(error) = result {
                    match &work.command {
                        Command::Page { turn, .. } => deliver(Delivery::EvidenceFailed {
                            turn: Some(turn.clone()),
                            error,
                        }),
                        Command::Citation(_) | Command::RefreshAccounts => {
                            deliver(Delivery::EvidenceFailed { turn: None, error })
                        }
                        _ => deliver(Delivery::Failed(error)),
                    }
                }
            }
        })?;
        Ok((send, thread))
    }
}

impl Drop for AskWorker {
    fn drop(&mut self) {
        if let Ok(mut sender) = SENDER.lock() {
            sender.take();
        }
        for thread in self.0.drain(..) {
            let _ = thread.join();
        }
    }
}

fn optional(value: &QString) -> Option<String> {
    let value = value.to_string();
    (!value.is_empty()).then_some(value)
}

fn scope(account: &QString, anchor: &QString) -> Scope {
    let id = QTimeZone::system_time_zone_id();
    let zone = std::str::from_utf8(id.as_slice())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or("UTC")
        .to_owned();
    let date = QDate::current_date();
    let reference_date = format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day());
    Scope {
        account: optional(account),
        anchor: optional(anchor),
        zone,
        reference_date,
        historical: false,
    }
}

fn asset(media: &Media) -> Option<ThumbnailRef> {
    Some(ThumbnailRef {
        digest: media.thumbnail.clone()?,
        recipe: media.recipe?,
        bytes: media.bytes?,
    })
}

fn media_value(media: &Media, epoch: u64) -> Value {
    let mut value = serde_json::to_value(media).unwrap_or(Value::Null);
    value["image"] = json!(crate::browse_images::source(epoch, asset(media).as_ref()));
    value
}

impl ffi::AskController {
    fn view(&self) -> QString {
        let epoch = self.assets.unwrap_or(0);
        let turns: Vec<_> =
            self.turns
                .iter()
                .map(|turn| {
                    let mut answer = serde_json::to_value(&turn.answer).unwrap_or(Value::Null);
                    answer["account_choices"] = json!(turn.answer.account_choices.iter()
                        .filter_map(|id| self.accounts.iter().find(|a| &a.id == id))
                        .map(|a| json!({"id": a.id, "address": a.address}))
                        .collect::<Vec<_>>());
                    answer["evidence"]["rows"] = json!(
                        turn.answer
                            .evidence
                            .rows
                            .iter()
                            .map(|m| media_value(m, epoch))
                            .collect::<Vec<_>>()
                    );
                    answer["blocks"] = json!(turn.answer.blocks.iter().map(|block|{
                json!({"text":block.text,"citations":block.citations.iter().map(|cite|{
                    let mut value=serde_json::to_value(cite).unwrap_or(Value::Null);
                    value["media"]=media_value(&cite.media,epoch);
                    value
                }).collect::<Vec<_>>()})
            }).collect::<Vec<_>>());
                    let account = turn.account_label.as_deref();
                    let mut supporting=Vec::new();
                    let mut seen=std::collections::BTreeSet::new();
                    if turn.answer.blocks.is_empty(){
                        for (index,media) in turn.answer.evidence.rows.iter().enumerate(){if seen.insert(&media.id){supporting.push(json!({"media":media_value(media,epoch),"block":-1,"citation":index}));}}
                    }else{
                        for (block_index,block) in turn.answer.blocks.iter().enumerate(){for (citation_index,cite) in block.citations.iter().enumerate(){
                            if seen.insert(&cite.media.id){supporting.push(json!({"media":media_value(&cite.media,epoch),"block":block_index,"citation":citation_index,"frame_ms":cite.frame_ms}));}
                        }}
                    }
                    let reference=turn.scope.anchor.as_ref().map(|id|turn.answer.evidence.rows.iter().find(|m|&m.id==id)
                        .and_then(|m|m.title.as_deref().or(m.date.as_deref())).unwrap_or("Selected item"));
                    json!({"id":turn.id,"question":turn.question,"account":account,"answer":answer,
                        "reference":reference,"supporting":supporting,"pending":turn.pending,"loadingMore":turn.loading_more})
                })
                .collect();
        let citation = self.citation.as_ref().map(|target| {
            let mut value = serde_json::to_value(&target.evidence).unwrap_or(Value::Null);
            value["media"] = media_value(&target.evidence.media, epoch);
            value
        });
        QString::from(json!({"turns":turns,"busy":self.active.is_some(),
            "accounts":self.accounts.iter().map(|a|json!({"id":a.id,"address":a.address})).collect::<Vec<_>>(),
            "citation":citation,"error":self.error}).to_string().as_str())
    }

    fn send(&self, command: Command) -> bool {
        let Ok(sender) = SENDER.lock() else {
            return false;
        };
        sender.as_ref().is_some_and(|workers| {
            let sender = if matches!(
                &command,
                Command::Page { .. } | Command::Citation(_) | Command::RefreshAccounts
            ) {
                &workers.evidence
            } else {
                &workers.questions
            };
            sender
                .send(Work {
                    receiver: self.qt_thread(),
                    library: self.library.clone(),
                    session: self.session,
                    generation: self.generation,
                    command,
                })
                .is_ok()
        })
    }

    fn bind(mut self: Pin<&mut Self>, library: &QString) {
        let library = library.to_string();
        if self.library == library {
            return;
        }
        self.as_mut().new_chat();
        let mut state = self.as_mut().rust_mut();
        state.library = library;
        state.session += 1;
        state.observed = None;
        state.accounts.clear();
        state.accounts_revision = None;
        state.root = None;
        state.error.clear();
        if !self.library.is_empty() {
            self.send(Command::Bind);
        }
        self.as_mut().notify();
    }

    fn submit(mut self: Pin<&mut Self>, question: &QString, account: &QString, anchor: &QString) {
        let mut scope = scope(account, anchor);
        scope.historical = self.historical;
        self.as_mut().start(question.to_string(), scope);
    }

    /// Answers so far keep the scope they were asked with.
    fn set_historical(mut self: Pin<&mut Self>, shown: bool) {
        self.as_mut().rust_mut().historical = shown;
    }

    fn start(mut self: Pin<&mut Self>, question: String, mut scope: Scope) {
        if self.active.is_some() || self.library.is_empty() || question.trim().is_empty() {
            return;
        }
        let context = self
            .turns
            .last()
            .filter(|turn| {
                turn.answer
                    .scope
                    .as_ref()
                    .is_some_and(|accepted| accepted.account == scope.account)
                    && self
                        .observed
                        .is_none_or(|revision| revision <= turn.answer.revision)
                    && scope
                        .anchor
                        .as_ref()
                        .is_none_or(|anchor| turn.scope.anchor.as_ref() == Some(anchor))
                    && (turn.answer.status == "complete"
                        || turn.answer.status == "clarify" && turn.answer.plan.is_some()
                        || turn.answer.status == "partial" && !turn.answer.blocks.is_empty())
            })
            .and_then(|turn| {
                if scope.anchor.is_none() {
                    scope.anchor = turn.scope.anchor.clone().or_else(|| {
                        (turn.answer.evidence.rows.len() == 1)
                            .then(|| turn.answer.evidence.rows[0].id.clone())
                    });
                }
                turn.answer.plan.clone()
            });
        self.as_mut().start_with_context(question, scope, context);
    }

    fn start_with_context(
        mut self: Pin<&mut Self>,
        question: String,
        scope: Scope,
        context: Option<agr_domain::ask::Plan>,
    ) {
        if self.active.is_some() || self.library.is_empty() || question.trim().is_empty() {
            return;
        }
        let Ok(id) = agr_library::new_id() else {
            return;
        };
        let cancel = Cancel::default();
        let request = Question {
            id: id.clone(),
            text: question.clone(),
            scope: scope.clone(),
            context: context.clone(),
        };
        let account_label = self.account_label(scope.account.as_deref());
        let mut state = self.as_mut().rust_mut();
        state.generation += 1;
        for turn in &mut state.turns {
            turn.loading_more = false;
        }
        state.active = Some(cancel.clone());
        state.citation = None;
        state.pending_citation = None;
        state.error.clear();
        state.turns.push(Turn {
            id,
            question,
            scope,
            account_label,
            context,
            answer: Answer::default(),
            pending: true,
            loading_more: false,
        });
        if !self.send(Command::Ask {
            question: request,
            cancel,
        }) {
            let (session, generation) = (self.session, self.generation);
            self.as_mut()
                .deliver(session, generation, Delivery::Failed(Failure::Unavailable));
        } else {
            self.as_mut().notify();
        }
    }

    fn stop(mut self: Pin<&mut Self>) {
        let mut state = self.as_mut().rust_mut();
        if let Some(cancel) = state.active.take() {
            cancel.set();
            state.generation += 1;
            let stopped = state.turns.last_mut().map(|turn| {
                turn.pending = false;
                turn.answer.blocks.clear();
                turn.answer.status = "stopped".into();
                turn.answer.text = "The question was stopped.".into();
                turn.id.clone()
            });
            if state
                .citation
                .as_ref()
                .is_some_and(|target| Some(&target.turn) == stopped.as_ref())
            {
                state.citation = None;
            }
        }
        self.as_mut().notify();
    }

    fn new_chat(mut self: Pin<&mut Self>) {
        let mut state = self.as_mut().rust_mut();
        if let Some(cancel) = state.active.take() {
            cancel.set();
        }
        state.generation += 1;
        state.turns.clear();
        state.citation = None;
        state.pending_citation = None;
        state.error.clear();
        self.as_mut().notify();
    }

    fn retry(mut self: Pin<&mut Self>, turn: &QString) {
        let turn = turn.to_string();
        if let Some(found) = self.turns.iter().find(|t| t.id == turn) {
            let question = found.question.clone();
            let scope = found.scope.clone();
            let context = found.context.clone();
            self.as_mut().start_with_context(question, scope, context);
        }
    }

    fn observe(mut self: Pin<&mut Self>, revision: &QString) {
        let Ok(revision) = revision.to_string().parse::<u64>() else {
            return;
        };
        self.as_mut().observe_revision(revision);
    }

    fn observe_revision(mut self: Pin<&mut Self>, revision: u64) {
        if self.observed.is_some_and(|observed| observed >= revision) {
            return;
        }
        let mut state = self.as_mut().rust_mut();
        state.observed = Some(revision);
        let trace = state.exchange_store.clone();
        let library = state.library.clone();
        let mut changed = false;
        for turn in &mut state.turns {
            turn.loading_more = false;
            let withdrawn = if turn.pending {
                !turn.answer.blocks.is_empty() && turn.answer.revision < revision
            } else {
                turn.answer.revision != revision
                    && (!turn.answer.blocks.is_empty()
                        || !turn.answer.evidence.rows.is_empty()
                        || turn.answer.status == "complete")
            };
            if !withdrawn {
                continue;
            }
            if let Some(trace) = &trace {
                let mut context = agr_domain::exchanges::Context::question(&library, &turn.id);
                context
                    .media
                    .extend(agr_workflows::ask::evidence_media(&turn.answer.evidence));
                context.media.extend(
                    turn.answer
                        .blocks
                        .iter()
                        .flat_map(|block| block.citations.iter().map(|cite| cite.media.id.clone())),
                );
                trace.record_async(context,format!("revision:{revision}"),"revision_withdrawal",
                    json!({"prior_revision":turn.answer.revision,"observed_revision":revision,"pending":turn.pending}));
            }
            turn.answer.blocks.clear();
            if !turn.pending {
                turn.answer.evidence = Default::default();
                turn.answer.status = "changed".into();
                turn.answer.text = "The library changed. Run this question again.".into();
            }
            changed = true;
        }
        if changed {
            state.citation = None;
            state.pending_citation = None;
        }
        if changed {
            self.as_mut().notify();
        }
        if !self.library.is_empty()
            && self
                .accounts_revision
                .is_none_or(|current| current < revision)
        {
            self.send(Command::RefreshAccounts);
        }
    }

    fn load_more(mut self: Pin<&mut Self>, turn: &QString) {
        if self.active.is_some() {
            return;
        }
        let id = turn.to_string();
        let Some(found) = self.turns.iter().find(|t| t.id == id) else {
            return;
        };
        if found.loading_more || !found.answer.evidence.more {
            return;
        }
        let (Some(plan), Some(scope), Some(last)) = (
            &found.answer.plan,
            &found.answer.scope,
            found.answer.evidence.rows.last(),
        ) else {
            return;
        };
        let work = Command::Page {
            turn: id.clone(),
            plan: plan.clone(),
            scope: scope.clone(),
            after: last.id.clone(),
            revision: found.answer.revision,
        };
        if self.send(work) {
            if let Some(t) = self
                .as_mut()
                .rust_mut()
                .turns
                .iter_mut()
                .find(|t| t.id == id)
            {
                t.loading_more = true;
            }
            self.as_mut().notify();
        }
    }

    fn open_citation(mut self: Pin<&mut Self>, turn: &QString, block: i32, citation: i32) {
        let id = turn.to_string();
        let block = if block == -1 {
            usize::MAX
        } else if let Ok(value) = usize::try_from(block) {
            value
        } else {
            return;
        };
        let Ok(citation) = usize::try_from(citation) else {
            return;
        };
        let Some(found) = self.turns.iter().find(|t| t.id == id) else {
            return;
        };
        let Some(evidence) = found.citation(block, citation) else {
            return;
        };
        let target = CitationTarget {
            turn: id,
            block,
            index: citation,
            revision: found.answer.revision,
            evidence,
        };
        if self.send(Command::Citation(Box::new(target.clone()))) {
            self.as_mut().rust_mut().pending_citation = Some(target);
        }
    }

    fn close_citation(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().citation = None;
        self.as_mut().rust_mut().pending_citation = None;
        self.as_mut().notify();
    }

    fn notify(mut self: Pin<&mut Self>) {
        let mut state = self.as_mut().rust_mut();
        if state
            .citation
            .as_ref()
            .is_some_and(|target| !target.current(&state.turns))
        {
            state.citation = None;
        }
        if state
            .pending_citation
            .as_ref()
            .is_some_and(|target| !target.current(&state.turns))
        {
            state.pending_citation = None;
        }
        if let Some(root) = state.root.clone() {
            let epoch = *state
                .assets
                .get_or_insert_with(crate::browse_images::next_epoch);
            let assets: Vec<_> = state
                .turns
                .iter()
                .flat_map(|t| {
                    t.answer.evidence.rows.iter().chain(
                        t.answer
                            .blocks
                            .iter()
                            .flat_map(|b| b.citations.iter().map(|c| &c.media)),
                    )
                })
                .filter_map(asset)
                .collect();
            crate::browse_images::register(epoch, Some(&root), assets.iter());
        } else if let Some(epoch) = state.assets.take() {
            crate::browse_images::release(epoch);
        }
        self.as_mut().view_changed();
    }

    fn deliver(mut self: Pin<&mut Self>, session: u64, generation: u64, event: Delivery) {
        if !self.accepts_delivery(session, generation, &event) {
            return;
        }
        if let Delivery::Revision(revision) = event {
            self.as_mut().observe_revision(revision);
            return;
        }
        let mut state = self.as_mut().rust_mut();
        match event {
            Delivery::Bound {
                root,
                accounts,
                revision,
            } => {
                state.root = Some(root);
                if state
                    .accounts_revision
                    .is_none_or(|current| revision >= current)
                {
                    state.accounts = accounts;
                    state.accounts_revision = Some(revision);
                }
                self.as_mut().observe_revision(revision);
                self.as_mut().notify();
                return;
            }
            Delivery::Progress(update) => {
                let observed = state.observed;
                let mut withdrawn = None;
                if let Some(turn) = state.turns.last_mut().filter(|t| t.pending) {
                    match update {
                        Update::Reasoning(text) => turn.answer.reasoning.push(text),
                        Update::Block { block, revision } => {
                            if observed.is_none_or(|r| r <= revision) {
                                turn.answer.revision = revision;
                                turn.answer.blocks.push(block);
                            }
                        }
                        Update::Withdraw => {
                            turn.answer.blocks.clear();
                            withdrawn = Some(turn.id.clone());
                        }
                    }
                }
                if state
                    .citation
                    .as_ref()
                    .is_some_and(|target| Some(&target.turn) == withdrawn.as_ref())
                {
                    state.citation = None;
                }
            }
            Delivery::Answer(answer) => {
                state.active = None;
                let observed = state.observed;
                let account_label = answer
                    .scope
                    .as_ref()
                    .and_then(|scope| state.account_label(scope.account.as_deref()));
                if let Some(turn) = state.turns.last_mut().filter(|t| t.pending) {
                    turn.pending = false;
                    turn.answer = *answer;
                    if let Some(scope) = &turn.answer.scope
                        && scope.account != turn.scope.account
                    {
                        turn.account_label = account_label;
                    }
                    if observed.is_some_and(|rev| rev > turn.answer.revision)
                        && (turn.answer.status == "complete"
                            || !turn.answer.blocks.is_empty()
                            || !turn.answer.evidence.rows.is_empty())
                    {
                        turn.answer.blocks.clear();
                        turn.answer.evidence = Default::default();
                        turn.answer.status = "changed".into();
                        turn.answer.text = "The library changed. Run this question again.".into();
                    }
                }
            }
            Delivery::Page { turn, result } => {
                let observed = state.observed;
                if let Some(turn) = state.turns.iter_mut().find(|t| t.id == turn) {
                    turn.loading_more = false;
                    if result.revision == turn.answer.revision
                        && observed.is_none_or(|rev| rev <= result.revision)
                    {
                        turn.answer.evidence.rows.extend(result.rows);
                        turn.answer.evidence.facts.extend(result.facts);
                        turn.answer.evidence.more = result.more;
                    }
                }
            }
            Delivery::Citation(target) => {
                if state.pending_citation.as_ref() == Some(target.as_ref()) {
                    state.pending_citation = None;
                    if state.observed.is_none_or(|r| r <= target.revision)
                        && target.current(&state.turns)
                    {
                        state.citation = Some(*target);
                    }
                }
            }
            Delivery::Failed(error) => {
                state.active = None;
                state.error = format!("Ask could not read the library ({}).", error.code());
                let error = state.error.clone();
                for turn in &mut state.turns {
                    turn.loading_more = false;
                    if turn.pending {
                        turn.pending = false;
                        turn.answer.blocks.clear();
                        turn.answer.status = "failed".into();
                        turn.answer.text = error.clone();
                    }
                }
            }
            Delivery::EvidenceFailed { turn, error } => {
                state.error = format!("Ask could not open the evidence ({}).", error.code());
                if let Some(turn) = state
                    .turns
                    .iter_mut()
                    .find(|t| Some(&t.id) == turn.as_ref())
                {
                    turn.loading_more = false;
                }
            }
            Delivery::Revision(_) => unreachable!(),
        }
        self.as_mut().notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_requests_stop_and_reconnect_fence_queued_delivery() {
        let mut state = AskControllerRust::default();
        state.session += 1;
        state.generation += 1;
        let event = Delivery::Progress(Update::Reasoning("Checking evidence".into()));
        assert!(state.accepts_delivery(1, 1, &event));
        state.generation += 1;
        assert!(!state.accepts_delivery(1, 1, &event));
        assert!(state.accepts_delivery(1, 2, &event));
        state.session += 1;
        assert!(!state.accepts_delivery(1, 2, &event));
        assert!(state.accepts_delivery(2, 2, &event));
    }

    #[test]
    fn citation_target_cannot_resolve_to_replaced_streamed_evidence() {
        let first: Citation = serde_json::from_value(json!({
            "media": {"id":"photo", "kind":"photo"},
            "version":"first", "field":"description", "quote":"Kayak",
            "start":0,"end":5
        }))
        .unwrap();
        let mut turn = Turn {
            id: "turn".into(),
            question: "What is shown?".into(),
            scope: Scope {
                account: None,
                anchor: None,
                zone: "UTC".into(),
                reference_date: "2026-12-21".into(),
                historical: false,
            },
            account_label: None,
            context: None,
            answer: Answer {
                revision: 1,
                blocks: vec![agr_domain::ask::Block {
                    text: "Kayak".into(),
                    citations: vec![first.clone()],
                }],
                ..Answer::default()
            },
            pending: true,
            loading_more: false,
        };
        let target = CitationTarget {
            turn: turn.id.clone(),
            block: 0,
            index: 0,
            revision: 1,
            evidence: first,
        };
        assert!(target.current(std::slice::from_ref(&turn)));
        turn.answer.blocks[0].citations[0].version = "second".into();
        assert!(!target.current(std::slice::from_ref(&turn)));
        turn.answer.blocks[0].citations[0] = target.evidence.clone();
        turn.answer.revision = 2;
        assert!(!target.current(std::slice::from_ref(&turn)));
    }
}
