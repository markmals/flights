//! Runs the real `flights` binary against a fake SerpAPI.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use serde_json::{Value, json};
use tempfile::TempDir;

/// The SerpAPI key every fixture with a fake SerpAPI sets. No output may contain it.
pub(crate) const KEY: &str = "test-key-7f3a9c";

/// A temporary working directory and the environment `flights` runs with. Without a fake
/// SerpAPI, no key is set and the endpoint refuses connections, so nothing reaches SerpAPI.
pub(crate) struct Fixture {
    dir: TempDir,
    env: Vec<(String, String)>,
    serpapi: Option<FakeSerpApi>,
}

/// What one run of `flights` produced.
#[derive(Debug)]
pub(crate) struct Outcome {
    pub(crate) status: i32,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

impl Outcome {
    /// Waits for a run that [`Fixture::start`] began.
    pub(crate) fn of(child: Child) -> Outcome {
        let output = child.wait_with_output().expect("flights finishes");
        let outcome = Outcome {
            status: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        };
        assert!(
            !outcome.stdout.contains(KEY) && !outcome.stderr.contains(KEY),
            "the SerpAPI key leaked into the output: {outcome:?}"
        );
        outcome
    }

    /// The result on stdout, which must be one JSON document.
    pub(crate) fn json(&self) -> Value {
        serde_json::from_str(&self.stdout).unwrap_or_else(|error| {
            panic!("stdout is not JSON ({error}):\n{}\nstderr:\n{}", self.stdout, self.stderr)
        })
    }

    /// The `error` object on stderr, after checking the whole document against its schema.
    pub(crate) fn error(&self) -> Value {
        let document: Value = serde_json::from_str(self.stderr.trim()).unwrap_or_else(|error| {
            panic!("stderr is not one JSON document ({error}):\n{}", self.stderr)
        });
        assert_matches_schema(&error_schema(), &document, "the error document");
        document["error"].clone()
    }

    /// Asserts a failure: the exit status, the code, and nothing on stdout.
    pub(crate) fn assert_failed(&self, status: i32, code: &str) -> Value {
        assert_eq!(self.status, status, "stdout: {}\nstderr: {}", self.stdout, self.stderr);
        assert!(self.stdout.is_empty(), "a failure wrote to stdout: {}", self.stdout);
        let error = self.error();
        assert_eq!(error["code"], code, "{error}");
        error
    }

    /// Asserts success with one JSON document on stdout and nothing on stderr.
    pub(crate) fn success(&self) -> Value {
        assert_eq!(self.status, 0, "stdout: {}\nstderr: {}", self.stdout, self.stderr);
        assert!(self.stderr.is_empty(), "a success wrote to stderr: {}", self.stderr);
        self.json()
    }
}

impl Fixture {
    /// No key, and an endpoint that refuses connections.
    pub(crate) fn new() -> Fixture {
        let dir = tempfile::Builder::new().prefix("flights-test-").tempdir().expect("a temp dir");
        Fixture {
            dir,
            env: vec![("FLIGHTS_SERPAPI_URL".into(), "http://127.0.0.1:9".into())],
            serpapi: None,
        }
    }

    /// A key, and a fake SerpAPI that answers like the real one: see [`serpapi_answer`].
    pub(crate) fn serpapi() -> Fixture {
        Fixture::answering(serpapi_answer)
    }

    /// A key, and a fake SerpAPI that answers every request with `answer`.
    pub(crate) fn answering(
        answer: impl Fn(&Request) -> Answer + Send + Sync + 'static,
    ) -> Fixture {
        let mut fixture = Fixture::new();
        let serpapi = FakeSerpApi::start(answer);
        fixture.set_env("FLIGHTS_SERPAPI_URL", Some(&serpapi.url()));
        fixture.set_env("SERPAPI_API_KEY", Some(KEY));
        fixture.serpapi = Some(serpapi);
        fixture
    }

    /// Every request the fake SerpAPI has received, in order.
    pub(crate) fn requests(&self) -> Vec<Request> {
        self.serpapi.as_ref().map(FakeSerpApi::requests).unwrap_or_default()
    }

    pub(crate) fn root(&self) -> &Path {
        self.dir.path()
    }

    pub(crate) fn path(&self, relative: &str) -> PathBuf {
        self.root().join(relative)
    }

    /// Sets an environment variable for later runs; `None` removes it.
    pub(crate) fn set_env(&mut self, key: &str, value: Option<&str>) {
        self.env.retain(|(name, _)| name != key);
        if let Some(value) = value {
            self.env.push((key.to_string(), value.to_string()));
        }
    }

    pub(crate) fn run(&self, args: &[&str]) -> Outcome {
        let mut child = self.start(args);
        drop(child.stdin.take());
        Outcome::of(child)
    }

    /// Starts `flights` with piped standard streams and returns while it runs.
    pub(crate) fn start(&self, args: &[&str]) -> Child {
        let mut command = Command::new(env!("CARGO_BIN_EXE_flights"));
        command
            .args(args)
            .current_dir(self.root())
            .env_remove("SERPAPI_API_KEY")
            .env_remove("FLIGHTS_SERPAPI_URL")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in &self.env {
            command.env(key, value);
        }
        command.spawn().expect("flights runs")
    }
}

/// One request the fake SerpAPI received.
#[derive(Clone, Debug)]
pub(crate) struct Request {
    pub(crate) path: String,
    pub(crate) query: BTreeMap<String, String>,
}

impl Request {
    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        self.query.get(name).map(String::as_str)
    }
}

/// What the fake SerpAPI answers.
pub(crate) struct Answer {
    pub(crate) status: u16,
    pub(crate) body: String,
}

impl Answer {
    pub(crate) fn json(status: u16, body: &Value) -> Answer {
        Answer { status, body: body.to_string() }
    }
}

/// Answers like SerpAPI: two itineraries for any search, a stored search for any archive ID,
/// and an account.
pub(crate) fn serpapi_answer(request: &Request) -> Answer {
    if request.path == "/account.json" {
        return Answer::json(200, &account());
    }
    if let Some(id) =
        request.path.strip_prefix("/searches/").and_then(|path| path.strip_suffix(".json"))
    {
        return Answer::json(200, &flights(id, "Success", &BTreeMap::new()));
    }
    Answer::json(200, &flights("fake0001", "Success", &request.query))
}

/// A Google Flights response with one best and one other itinerary.
pub(crate) fn flights(id: &str, status: &str, parameters: &BTreeMap<String, String>) -> Value {
    let mut parameters: serde_json::Map<String, Value> =
        parameters.iter().map(|(name, value)| (name.clone(), json!(value))).collect();
    parameters.remove("api_key");
    parameters.insert("engine".into(), json!("google_flights"));
    json!({
        "search_metadata": { "id": id, "status": status },
        "search_parameters": parameters,
        "best_flights": [{
            "flights": [
                { "departure_airport": { "id": "AUS", "name": "Austin", "time": "2027-03-10 07:00" },
                  "arrival_airport": { "id": "IAH", "time": "2027-03-10 08:10" },
                  "duration": 70, "airline": "United", "airline_logo": "https://example/ua.png",
                  "flight_number": "UA 1", "travel_class": "Economy" },
                { "departure_airport": { "id": "IAH", "time": "2027-03-10 09:40" },
                  "arrival_airport": { "id": "LHR", "time": "2027-03-11 01:00" },
                  "duration": 560, "airline": "United", "flight_number": "UA 2",
                  "overnight": true }
            ],
            "layovers": [{ "id": "IAH", "name": "Houston", "duration": 90 }],
            "total_duration": 720,
            "price": 742,
            "type": "Round trip",
            "departure_token": "dep-1",
            "booking_token": "book-1"
        }],
        "other_flights": [{
            "flights": [
                { "departure_airport": { "id": "AUS" }, "arrival_airport": { "id": "LHR" },
                  "duration": 600, "airline": "British Airways", "flight_number": "BA 190" }
            ],
            "layovers": [],
            "total_duration": 600,
            "price": 999,
            "departure_token": "dep-2"
        }],
        "price_insights": { "lowest_price": 742, "price_level": "low", "typical_price_range": [700, 1200] }
    })
}

fn account() -> Value {
    json!({
        "account_id": "acc1",
        "api_key": KEY,
        "account_email": "traveler@example.com",
        "account_status": "Active",
        "plan_name": "Free Plan",
        "plan_renewal_date": "2027-01-07",
        "searches_per_month": 250,
        "plan_searches_left": 180,
        "extra_credits": 0,
        "total_searches_left": 180,
        "this_month_usage": 70,
        "this_hour_searches": 3,
        "last_hour_searches": 5,
        "account_rate_limit_per_hour": 50
    })
}

/// An HTTP server on a free local port that records every request and answers it.
pub(crate) struct FakeSerpApi {
    address: SocketAddr,
    requests: Arc<Mutex<Vec<Request>>>,
    stopped: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl FakeSerpApi {
    fn start(answer: impl Fn(&Request) -> Answer + Send + Sync + 'static) -> FakeSerpApi {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free local port");
        let address = listener.local_addr().expect("a bound address");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stopped = Arc::new(AtomicBool::new(false));
        let thread = {
            let (requests, stopped) = (Arc::clone(&requests), Arc::clone(&stopped));
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    if stopped.load(Ordering::SeqCst) {
                        return;
                    }
                    if let Ok(stream) = stream {
                        serve(stream, &answer, &requests);
                    }
                }
            })
        };
        FakeSerpApi { address, requests, stopped, thread: Some(thread) }
    }

    fn url(&self) -> String {
        format!("http://{}", self.address)
    }

    fn requests(&self) -> Vec<Request> {
        self.requests.lock().expect("an unpoisoned request log").clone()
    }
}

impl Drop for FakeSerpApi {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        // Wakes the accept loop so it sees the flag.
        let _ = TcpStream::connect(self.address);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve(stream: TcpStream, answer: &impl Fn(&Request) -> Answer, requests: &Mutex<Vec<Request>>) {
    let mut reader = BufReader::new(&stream);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() {
        return;
    }
    let mut header = String::new();
    while reader.read_line(&mut header).is_ok_and(|read| read > 2) {
        header.clear();
    }
    let target = request_line.split_whitespace().nth(1).unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let request = Request {
        path: path.to_string(),
        query: query
            .split('&')
            .filter(|pair| !pair.is_empty())
            .map(|pair| {
                let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
                (decode(name), decode(value))
            })
            .collect(),
    };
    let reply = answer(&request);
    requests.lock().expect("an unpoisoned request log").push(request);
    let mut stream = stream;
    let _ = write!(
        stream,
        "HTTP/1.1 {} Fake\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: \
         close\r\n\r\n{}",
        reply.status,
        reply.body.len(),
        reply.body
    );
}

/// Percent-decoding of a query component.
fn decode(component: &str) -> String {
    let bytes = component.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => decoded.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                decoded.push(u8::from_str_radix(hex, 16).unwrap_or(b'?'));
                index += 2;
            }
            byte => decoded.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// Fails the test when `result` does not match the output schema `flights schema` declares for
/// the command at `path`.
pub(crate) fn assert_matches_output_schema(path: &[&str], result: &Value) {
    let mut args = vec!["schema"];
    args.extend_from_slice(path);
    let description = Fixture::new().run(&args).success();
    assert_matches_schema(&description["output"], result, &format!("flights {}", path.join(" ")));
}

fn error_schema() -> Value {
    schemars::schema_for!(flights::failure::ErrorDocument).to_value()
}

fn assert_matches_schema(schema: &Value, instance: &Value, what: &str) {
    let validator = jsonschema::validator_for(schema)
        .unwrap_or_else(|error| panic!("{what} has an invalid schema: {error}"));
    let problems: Vec<String> = validator
        .iter_errors(instance)
        .map(|error| format!("{error} at {}", error.instance_path()))
        .collect();
    assert!(
        problems.is_empty(),
        "{what} does not match its schema:\n{}\n{}",
        problems.join("\n"),
        serde_json::to_string_pretty(instance).unwrap_or_default()
    );
}
