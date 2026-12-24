//! Text search for Analyze through Tavily, and through Wikipedia when Tavily
//! can't be used. [`agr_domain::web`] chooses the service and the query.

use crate::{configured_key, escaped, https_send};
use agr_domain::web::{Page, Problem, Question, Search, Source};
use serde_json::{Value, json};
use std::{ffi::CString, path::PathBuf, time::Duration};

const REPLY_BYTES: usize = 64 * 1024;
const EXCERPT_BYTES: usize = 2 * 1024;
const TIMEOUT_MS: i64 = 15_000;
/// Wikipedia requires a contact. The owner approved the repository address.
const AGENT: &str = concat!(
    "User-Agent: AgenticGraphRAG/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/pastry-personal5/agentic-graph-rag)"
);

/// One HTTPS request. It has no `Debug`, because a header can hold the key.
#[derive(Clone, Default)]
pub struct Request {
    pub url: String,
    pub headers: Vec<String>,
    pub post: Option<String>,
}

/// `status` is 0 for a request without a usable reply and -1 when nothing was
/// sent.
pub struct Response {
    pub status: i64,
    pub retry: Option<Duration>,
    pub body: Vec<u8>,
}

/// A Tavily key that can only be compared. It has no `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Key(String);

type Transport = Box<dyn Fn(&Request) -> Response + Send + Sync>;

pub struct Client {
    config: PathBuf,
    environment: Option<String>,
    transport: Transport,
}

impl Client {
    pub fn new(config: PathBuf) -> Self {
        Self {
            config,
            environment: std::env::var("TAVILY_API_KEY").ok(),
            transport: Box::new(https),
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn scripted(
        key: Option<&str>,
        transport: impl Fn(&Request) -> Response + Send + Sync + 'static,
    ) -> Self {
        Self {
            config: PathBuf::new(),
            environment: key.map(Into::into),
            transport: Box::new(transport),
        }
    }

    pub fn has_key(&self) -> bool {
        self.key().is_some()
    }

    /// The key, unless it can't be sent as one header line.
    pub fn key(&self) -> Option<Key> {
        configured_key(self.environment.clone(), &self.config, "tavily")
            .filter(|key| !key.chars().any(char::is_control))
            .map(Key)
    }

    /// Send one fixed public search. Returns `ok` or the code of the problem.
    pub fn test(&self, source: Source) -> &'static str {
        let search = Search {
            term: "Musée d'Orsay".into(),
            context: None,
            question: Question::Place,
        };
        self.search(source, &search)
            .map_or_else(Problem::code, |_| "ok")
    }

    /// Send one request. The caller accounts for it and decides what follows.
    pub fn search(&self, source: Source, search: &Search) -> Result<Vec<Page>, Problem> {
        let query = search.query(source);
        let request = match source {
            Source::Tavily => {
                let Key(key) = self.key().ok_or(Problem::NoKey)?;
                Request {
                    url: "https://api.tavily.com/search".into(),
                    headers: vec![
                        format!("Authorization: Bearer {key}"),
                        "Content-Type: application/json".into(),
                    ],
                    post: Some(
                        json!({"query": query, "topic": "general", "search_depth": "basic",
                            "max_results": 5, "chunks_per_source": 1, "auto_parameters": false,
                            "include_answer": false, "include_raw_content": false,
                            "include_images": false, "include_usage": true})
                        .to_string(),
                    ),
                }
            }
            Source::Wikipedia => Request {
                url: format!(
                    "https://{}.wikipedia.org/w/api.php?action=query&format=json&utf8=1\
                     &generator=search&gsrnamespace=0&gsrlimit=5\
                     &prop=extracts%7Cinfo%7Cpageprops&exintro=1&explaintext=1&exlimit=5\
                     &inprop=url&ppprop=disambiguation&gsrsearch={}",
                    search.edition(),
                    escaped(&query)
                ),
                headers: vec![AGENT.into()],
                post: None,
            },
        };
        let response = (self.transport)(&request);
        let pages = match (source, response.status) {
            (_, 200) if response.body.len() <= REPLY_BYTES => pages(source, &response.body),
            (_, -1) => return Err(Problem::Unsent),
            (_, 429) => return Err(Problem::Busy(response.retry)),
            // The reply is too large, and would be again. The service is up, so
            // this lookup has no answer and the job goes on.
            (Source::Wikipedia, 413) => return Ok(vec![]),
            (Source::Wikipedia, 503) if response.retry.is_some() => {
                return Err(Problem::Busy(response.retry));
            }
            (Source::Tavily, 401) | (Source::Wikipedia, 400..=499) => {
                return Err(Problem::Refused);
            }
            (Source::Tavily, 432 | 433) => return Err(Problem::Exhausted),
            _ => None,
        };
        let mut pages = pages.ok_or(Problem::Unavailable)?;
        if source == Source::Wikipedia && several_meanings(&search.term, &pages) {
            pages.clear();
        }
        Ok(pages)
    }
}

/// Wikipedia qualifies a title, as in "Springfield, Ohio" or "Mercury (planet)",
/// when the plain name could mean something else. Then a search can't tell which
/// one the photo shows, unless a name of several words has a page of its own.
fn several_meanings(term: &str, pages: &[Page]) -> bool {
    let fold = |text: &str| text.replace('’', "'").to_lowercase();
    let term = fold(term);
    let titles: Vec<_> = pages.iter().map(|page| fold(&page.title)).collect();
    let qualified = titles.iter().any(|title| {
        title
            .strip_prefix(&term)
            .is_some_and(|rest| rest.starts_with(" (") || rest.starts_with(", "))
    });
    qualified && !(term.contains(' ') && titles.contains(&term))
}

/// The usable results of a reply, or `None` when it can't be read.
fn pages(source: Source, body: &[u8]) -> Option<Vec<Page>> {
    let reply: Value = serde_json::from_slice(body).ok()?;
    let rows: Vec<&Value> = match source {
        Source::Tavily => reply["results"].as_array()?.iter().collect(),
        Source::Wikipedia => {
            reply.get("batchcomplete").or(reply.get("query"))?;
            let mut rows: Vec<_> = match reply["query"].get("pages") {
                Some(pages) => pages.as_object()?.values().collect(),
                None => vec![],
            };
            rows.retain(|row| row["pageprops"].get("disambiguation").is_none());
            rows.sort_by_key(|row| row["index"].as_i64());
            rows
        }
    };
    let (address, excerpt) = match source {
        Source::Tavily => ("url", "content"),
        Source::Wikipedia => ("fullurl", "extract"),
    };
    Some(
        rows.into_iter()
            .filter_map(|row| {
                let title = row["title"].as_str()?.trim();
                let address = row[address].as_str()?;
                // Tavily joins separate passages with this mark. One is kept, so
                // an excerpt is always continuous text from its page.
                let excerpt = row[excerpt].as_str()?.split("[...]").next()?.trim();
                let excerpt = excerpt[..excerpt.floor_char_boundary(EXCERPT_BYTES)].trim_end();
                (!title.is_empty()
                    && title.len() <= 512
                    && !excerpt.is_empty()
                    && address.len() <= 2048
                    && address.starts_with("https://")
                    && !address.contains(|c: char| c.is_whitespace() || c.is_control()))
                .then(|| Page {
                    title: title.into(),
                    address: address.into(),
                    excerpt: excerpt.into(),
                })
            })
            .collect(),
    )
}

fn https(request: &Request) -> Response {
    let mut response = Response {
        status: -1,
        retry: None,
        body: vec![0; REPLY_BYTES],
    };
    let (Ok(url), Ok(headers), Ok(post)) = (
        CString::new(request.url.as_str()),
        CString::new(request.headers.join("\n")),
        request.post.as_deref().map(CString::new).transpose(),
    ) else {
        return response;
    };
    let (mut length, mut retry, mut sent) = (0, -1, 0);
    // Every buffer outlives the synchronous request.
    let status = unsafe {
        https_send(
            url.as_ptr(),
            headers.as_ptr(),
            post.as_ref().map_or(std::ptr::null(), |post| post.as_ptr()),
            TIMEOUT_MS,
            response.body.as_mut_ptr(),
            REPLY_BYTES,
            &mut length,
            &mut retry,
            &mut sent,
        )
    };
    response.body.truncate(length);
    response.status = if status == 0 && sent == 0 { -1 } else { status };
    response.retry = u64::try_from(retry).ok().map(Duration::from_secs);
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use agr_domain::web::Question;
    use agr_platform::testing::TempDirectory;
    use serde_json::json;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::{Arc, Mutex},
        time::Duration,
    };

    fn poster() -> Search {
        Search {
            term: "Musée d’Orsay".into(),
            context: Some("poster".into()),
            question: Question::Place,
        }
    }

    fn answered(status: i64, retry: Option<u64>, body: impl Into<Vec<u8>>) -> Client {
        let body = body.into();
        Client::scripted(Some("Synthetic-Tavily"), move |_| Response {
            status,
            retry: retry.map(Duration::from_secs),
            body: body.clone(),
        })
    }

    #[test]
    fn sends_exactly_one_request_to_each_service() {
        let sent = Arc::new(Mutex::new(vec![]));
        let seen = sent.clone();
        let client = Client::scripted(Some("Synthetic-Tavily"), move |request| {
            seen.lock().unwrap().push(request.clone());
            Response {
                status: 200,
                retry: None,
                body: b"{\"results\":[],\"batchcomplete\":\"\"}".to_vec(),
            }
        });
        assert_eq!(client.search(Source::Tavily, &poster()), Ok(vec![]));
        assert_eq!(client.search(Source::Wikipedia, &poster()), Ok(vec![]));
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0].url, "https://api.tavily.com/search");
        assert_eq!(
            sent[0].headers,
            [
                "Authorization: Bearer Synthetic-Tavily",
                "Content-Type: application/json"
            ]
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(sent[0].post.as_deref().unwrap()).unwrap(),
            json!({"query": "Musée d’Orsay poster location", "topic": "general", "search_depth": "basic",
                "max_results": 5, "chunks_per_source": 1, "auto_parameters": false, "include_answer": false,
                "include_raw_content": false, "include_images": false, "include_usage": true})
        );
        assert_eq!(
            sent[1].url,
            "https://en.wikipedia.org/w/api.php?action=query&format=json&utf8=1&generator=search\
             &gsrnamespace=0&gsrlimit=5&prop=extracts%7Cinfo%7Cpageprops&exintro=1&explaintext=1\
             &exlimit=5&inprop=url&ppprop=disambiguation&gsrsearch=%22Mus%C3%A9e%20d%E2%80%99Orsay%22"
        );
        let agent = concat!(
            "User-Agent: AgenticGraphRAG/",
            env!("CARGO_PKG_VERSION"),
            " (https://github.com/pastry-personal5/agentic-graph-rag)"
        );
        assert_eq!(sent[1].headers, [agent]);
        assert_eq!(sent[1].post, None);
    }

    #[test]
    fn keeps_usable_tavily_results() {
        let long = "가".repeat(1000);
        let body = json!({"usage": {"credits": 1}, "results": [
            {"title": " Musée d'Orsay ", "url": "https://example.org/a", "content": " In Paris. [...] Elsewhere."},
            {"title": "Plain", "url": "http://example.org/b", "content": "text"},
            {"title": "", "url": "https://example.org/c", "content": "text"},
            {"title": "No text", "url": "https://example.org/d", "content": null},
            {"title": "Bad address", "url": "https://example.org/a b", "content": "text"},
            {"title": "Long", "url": "https://example.org/e", "content": long},
        ]});
        let pages = answered(200, None, body.to_string())
            .search(Source::Tavily, &poster())
            .unwrap();
        assert_eq!(pages.len(), 2);
        assert_eq!(
            pages[0],
            Page {
                title: "Musée d'Orsay".into(),
                address: "https://example.org/a".into(),
                excerpt: "In Paris.".into(),
            }
        );
        assert_eq!(pages[1].excerpt, "가".repeat(EXCERPT_BYTES / 3));
    }

    #[test]
    fn keeps_wikipedia_introductions_in_rank_order() {
        let body = json!({"batchcomplete": "", "query": {"pages": {
            "7": {"index": 2, "title": "Second", "extract": "Two.", "fullurl": "https://en.wikipedia.org/wiki/Second"},
            "9": {"index": 1, "title": "First", "extract": "One.\n", "fullurl": "https://en.wikipedia.org/wiki/First"},
            "5": {"index": 3, "title": "Orsay", "extract": "Orsay may refer to:", "fullurl": "https://en.wikipedia.org/wiki/Orsay",
                "pageprops": {"disambiguation": ""}},
            "6": {"index": 4, "title": "No text", "extract": "", "fullurl": "https://en.wikipedia.org/wiki/No_text"},
        }}});
        let pages = answered(200, None, body.to_string())
            .search(Source::Wikipedia, &poster())
            .unwrap();
        let titles: Vec<_> = pages
            .iter()
            .map(|page| (page.title.as_str(), page.excerpt.as_str()))
            .collect();
        assert_eq!(titles, [("First", "One."), ("Second", "Two.")]);
        let none = answered(200, None, r#"{"batchcomplete":""}"#);
        assert_eq!(none.search(Source::Wikipedia, &poster()), Ok(vec![]));
    }

    #[test]
    fn a_name_that_wikipedia_must_qualify_has_no_answer() {
        let ask = |term: &str, titles: &[&str]| {
            let pages: serde_json::Map<_, _> = titles
                .iter()
                .enumerate()
                .map(|(i, title)| {
                    let page = json!({"index": i, "title": title, "extract": "Text.",
                        "fullurl": "https://en.wikipedia.org/wiki/Page"});
                    (i.to_string(), page)
                })
                .collect();
            let body = json!({"batchcomplete": "", "query": {"pages": pages}}).to_string();
            let search = Search {
                term: term.into(),
                context: None,
                question: Question::Place,
            };
            let client = answered(200, None, body);
            client.search(Source::Wikipedia, &search).unwrap().len()
        };
        let stations = [
            "Union Station",
            "Quay station (Illinois)",
            "Eugene station (Amtrak)",
        ];
        assert_eq!(ask("Quay station", &stations), 0);
        assert_eq!(ask("quay", &["Quay, Ohio", "Dusty Quay"]), 0);
        // A single word is often shared, even when one meaning has the plain title.
        let orsay = ["Musée d'Orsay", "Orsay", "Orsay, Inner Hebrides"];
        assert_eq!(ask("Orsay", &orsay), 0);
        assert_eq!(ask("Orsay", &orsay[..2]), 2);
        assert_eq!(ask("CN Tower", &["CN Tower", "CN Tower (Edmonton)"]), 2);
        assert_eq!(
            ask(
                "Musée d’Orsay",
                &["Musée d'Orsay", "Musée d'Orsay (Paris RER)"]
            ),
            2
        );
        // Found under another title.
        assert_eq!(ask("DMG-01", &["Game Boy", "Game Boy (series)"]), 2);
    }

    #[test]
    fn maps_every_failure() {
        let busy = |seconds| Problem::Busy(Some(Duration::from_secs(seconds)));
        for (source, status, retry, expected) in [
            (Source::Tavily, 401, None, Problem::Refused),
            (Source::Tavily, 432, None, Problem::Exhausted),
            (Source::Tavily, 433, None, Problem::Exhausted),
            (Source::Tavily, 429, Some(9), busy(9)),
            (Source::Tavily, 429, None, Problem::Busy(None)),
            (Source::Tavily, 400, None, Problem::Unavailable),
            (Source::Tavily, 503, Some(9), Problem::Unavailable),
            (Source::Wikipedia, 429, Some(9), busy(9)),
            (Source::Wikipedia, 503, Some(9), busy(9)),
            (Source::Wikipedia, 500, None, Problem::Unavailable),
            (Source::Wikipedia, 403, None, Problem::Refused),
        ] {
            let reply = answered(status, retry, "").search(source, &poster());
            assert_eq!(reply, Err(expected), "{source:?} {status}");
        }
        // Asking again can't shorten the reply. Wikipedia is up, so the job goes on.
        assert_eq!(
            answered(413, None, "").search(Source::Tavily, &poster()),
            Err(Problem::Unavailable)
        );
        assert_eq!(
            answered(413, None, "").search(Source::Wikipedia, &poster()),
            Ok(vec![])
        );
        for source in [Source::Tavily, Source::Wikipedia] {
            // A redirect, a timeout, and a request that never left.
            assert_eq!(
                answered(302, None, "").search(source, &poster()),
                Err(Problem::Unavailable)
            );
            assert_eq!(
                answered(0, None, "").search(source, &poster()),
                Err(Problem::Unavailable)
            );
            assert_eq!(
                answered(-1, None, "").search(source, &poster()),
                Err(Problem::Unsent)
            );
            let huge = " ".repeat(REPLY_BYTES) + r#"{"results":[],"batchcomplete":""}"#;
            for body in [
                "",
                "[]",
                "{",
                r#"{"results":{}}"#,
                r#"{"error":{"code":"x"}}"#,
                r#"{"query":{"pages":[]}}"#,
                &huge,
            ] {
                let reply = answered(200, None, body).search(source, &poster());
                assert_eq!(reply, Err(Problem::Unavailable), "{source:?} {:.40}", body);
            }
        }
    }

    #[test]
    fn tavily_needs_a_key_and_wikipedia_does_not() {
        let client = Client::scripted(None, |request| {
            assert!(!request.url.contains("tavily"));
            Response {
                status: 200,
                retry: None,
                body: b"{\"batchcomplete\":\"\"}".to_vec(),
            }
        });
        assert!(!client.has_key());
        assert_eq!(
            client.search(Source::Tavily, &poster()),
            Err(Problem::NoKey)
        );
        assert_eq!(client.search(Source::Wikipedia, &poster()), Ok(vec![]));
        assert_eq!(client.test(Source::Tavily), "no_key");
        assert_eq!(client.test(Source::Wikipedia), "ok");
        // A key that can't be one header line is never sent.
        let client = Client::scripted(Some("Synthetic\nX-Other: 1"), |_| panic!("sent"));
        assert!(client.key().is_none());
        assert_eq!(client.test(Source::Tavily), "no_key");
        let root = TempDirectory::new();
        agr_platform::files::write_private(
            &root.0,
            "global_config.yaml",
            b"config: {backend: {tavily: {api_key: 'Synthetic-YAML'}}}",
        )
        .unwrap();
        assert!(Client::new(root.0.join("global_config.yaml")).has_key());
    }

    /// Serve one scripted reply on loopback and return what was received.
    fn exchange(reply: &'static str, post: Option<&str>) -> (Response, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/search", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_millis(200)))
                .unwrap();
            let mut received = vec![];
            let _ = stream.read_to_end(&mut received);
            let _ = stream.write_all(reply.as_bytes());
            String::from_utf8(received).unwrap()
        });
        let response = https(&Request {
            url,
            headers: vec![
                "Authorization: Bearer Synthetic".into(),
                "X-Second: 2".into(),
            ],
            post: post.map(Into::into),
        });
        (response, server.join().unwrap())
    }

    #[test]
    fn the_transport_posts_follows_no_redirect_and_bounds_the_reply() {
        let ok = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}";
        let (response, received) = exchange(ok, Some("{\"query\":\"x\"}"));
        assert_eq!(
            (response.status, response.body.as_slice()),
            (200, b"{}".as_slice())
        );
        assert!(received.starts_with("POST /search HTTP/1.1\r\n"));
        assert!(received.contains("\r\nAuthorization: Bearer Synthetic\r\nX-Second: 2\r\n"));
        assert!(received.ends_with("\r\n\r\n{\"query\":\"x\"}"));
        assert!(exchange(ok, None).1.starts_with("GET /search HTTP/1.1\r\n"));
        let (response, _) = exchange(
            "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\n\r\n",
            None,
        );
        assert_eq!(response.status, 302);
        let (response, _) = exchange(
            "HTTP/1.1 429 Busy\r\nRetry-After: 7\r\nContent-Length: 0\r\n\r\n",
            None,
        );
        assert_eq!(
            (response.status, response.retry),
            (429, Some(Duration::from_secs(7)))
        );
        // The connection closes before a reply, so the request counts as sent.
        assert_eq!(exchange("", None).0.status, 0);
        let oversized = format!("HTTP/1.1 200 OK\r\n\r\n{}", "x".repeat(REPLY_BYTES + 1));
        assert_eq!(exchange(oversized.leak(), None).0.status, 413);
        // Nothing listens here, so nothing was sent.
        let closed = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let refused = https(&Request {
            url: format!("http://{closed}/"),
            ..Request::default()
        });
        assert_eq!(refused.status, -1);
    }

    /// The public and invented cases of the provider research. The last two are
    /// invented, so nothing on the web may contain them.
    fn pilot() -> Vec<Search> {
        [
            ("수원 화성", None, Question::Place),
            ("DMG-01", Some("handheld"), Question::Identify),
            ("Game Boy", None, Question::Maker),
            ("五粮液", None, Question::Maker),
            ("Musée d’Orsay", None, Question::Place),
            ("Musée d’Orsay", None, Question::Background),
            ("Musée d'Orsay", None, Question::Place),
            ("Orsay", None, Question::Place),
            ("Springfield", Some("station"), Question::Place),
            ("Renvix-701Q", None, Question::Identify),
            ("Quartz Ferry Museum of Renvix", None, Question::Place),
        ]
        .into_iter()
        .map(
            |(term, context, question): (&str, Option<&str>, _)| Search {
                term: term.into(),
                context: context.map(Into::into),
                question,
            },
        )
        .collect()
    }

    /// Prints each result for the private suite log. The repository is public
    /// and must not hold a service's results or speed.
    fn run_pilot(client: &Client, source: Source) {
        for search in pilot() {
            let started = std::time::Instant::now();
            let pages = client.search(source, &search).expect("the service answers");
            println!(
                "PILOT {}",
                json!({"source": source.id(), "term": search.term, "context": search.context,
                    "question": search.question.id(), "query": search.query(source),
                    "ms": started.elapsed().as_millis() as u64,
                    "pages": pages.iter().map(|page| json!({"title": page.title,
                        "address": page.address, "excerpt": page.excerpt})).collect::<Vec<_>>()})
            );
            assert!(
                !search.term.contains("Renvix")
                    || pages
                        .iter()
                        .all(|page| !page.excerpt.contains(&search.term))
            );
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    #[test]
    #[ignore = "requires HTTPS access to Wikipedia"]
    fn wikipedia_answers_the_public_pilot() {
        run_pilot(&Client::new(PathBuf::new()), Source::Wikipedia);
    }

    #[test]
    #[ignore = "requires a Tavily key with free searches left, and HTTPS access"]
    fn tavily_answers_the_public_pilot() {
        let client = Client::new(
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../config/global_config.yaml"
            )
            .into(),
        );
        let Key(key) = client.key().expect("Tavily key is unavailable");
        // Reading the usage costs nothing. Paid searches need the owner's approval.
        let usage = https(&Request {
            url: "https://api.tavily.com/usage".into(),
            headers: vec![format!("Authorization: Bearer {key}")],
            post: None,
        });
        assert_eq!(
            usage.status, 200,
            "Tavily refuses the key or doesn't answer"
        );
        let usage: Value = serde_json::from_slice(&usage.body).expect("Tavily usage");
        let count = |name: &str| usage["account"][name].as_u64().expect("Tavily plan usage");
        let left = count("plan_limit").saturating_sub(count("plan_usage"));
        println!("PILOT_USAGE used={} left={left}", count("plan_usage"));
        assert!(
            left >= pilot().len() as u64,
            "the free monthly searches would run out"
        );
        run_pilot(&client, Source::Tavily);
    }
}
