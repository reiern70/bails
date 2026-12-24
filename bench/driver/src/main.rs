//! The driver of the benchmarks (#38): follows the stateful flows of the big page, in Bails and in Wicket, as a
//! browser would, and measures them.
//!
//! ```text
//! bench-driver run <bails|wicket> <scenario> [--base URL] [--users N] [--warmup SECS] [--secs SECS] [--pid PID]
//! bench-driver open <bails|wicket> <scenario> --rate RATE [--trace FILE] [the options of run]
//! bench-driver limit <bails|wicket> <scenario> [the options of run]
//! bench-driver times <bails|wicket> <scenario> <count> [--base URL]
//! bench-driver sessions <bails|wicket> <count> [--pages 3] [--base URL]
//! bench-driver ready <bails|wicket> --since-ns <unix ns> [--path /big] [--base URL]
//! bench-driver check <bails|wicket> [--base URL]
//! bench-driver quiet [--secs SECS]
//! ```
//!
//! `--base` is, by default, `BENCH_BAILS_URL` or `http://127.0.0.1:8081` for Bails, and `BENCH_WICKET_URL` or
//! `http://127.0.0.1:8082` for Wicket.
//!
//! The scenarios, each a closed loop of `--users` users, each with its own session (cookie) and connection:
//!
//! - `new`: the first `GET` of the page, a new page instance each time; for Wicket the redirect to the page's
//!   instance (`/big` → `/big?0`) is followed and counted, as a browser follows it.
//! - `row`: an Ajax click on one row, which updates that row's count alone.
//! - `list`: an Ajax click that reverses the rows' order, which updates the whole table.
//! - `get`: the page again after an action, from its stored state: the `GET` after the redirect of post/redirect/get.
//!
//! The flows of the showcase's pages (#38), `table`, `page`, `sort`, `search`, `edit`, `save`, `refused`, `button`,
//! `fifty` and `journey`, are in `showcase.rs`.
//!
//! `open` measures a scenario under an open-model load: the requests come at the times of a Poisson process of `--rate`
//! a second, whether the server keeps up or not, the same times for every server, and each latency counts from when
//! its request was due, so the wait of those behind a slow one is counted, which a closed loop misses. `--users`
//! sessions take them, each one request at a time. `limit` looks for the highest rate a server takes with its p99 under
//! 50 ms: it measures a closed loop first, for where to look, then halves the interval, with a run of `--secs` seconds
//! each. With `--trace FILE`, `open` writes when each request was due, was sent and ended, for `gc.py` to set beside
//! the collector's pauses.
//!
//! `run` warms up for `--warmup` seconds (not counted), resets the server's counts, measures for `--secs` seconds, and
//! prints one JSON object: the latencies the users saw, the throughput, the server's CPU time per request (from
//! `/proc/<pid>/stat`, all its threads), the CPUs the server and the driver kept busy, the server's own times and
//! store counts (`/bench/stats`), and the load of the machine; it fails when no request of the measured ones succeeded.
//! `sessions` opens `count` sessions, each holding the page after one Ajax click, or with `--pages 3` three pages of the
//! showcase, each after one event, and keeps them. `ready` waits for the page's first answer and prints the time
//! since `--since-ns`. `check` follows each scenario once and fails, with why, when the page no longer answers as the
//! driver expects, so that `run.sh` stops before it measures anything (#348). `quiet` prints how many CPUs the machine
//! used, on average, over `--secs` seconds (3), for the script to measure only when nothing else is running.
//!
//! Bails' events go as the client sends them (`docs/ajax-protocol.md`): each link's event URL is read from its `href`,
//! as the client reads it (#140), and posted by Ajax with the page's state and request tokens from its `meta`
//! elements, the state of each answer for the next.

mod load;
mod showcase;

use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use regex::Regex;
use reqwest::header::{COOKIE, HeaderMap, HeaderValue, LOCATION, SET_COOKIE};
use reqwest::{Client, Response, StatusCode};
use serde_json::{Value, json};

use showcase::{Flow, Visit};

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Target {
    Bails,
    Wicket,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Scenario {
    New,
    Row,
    List,
    Get,
    Showcase(Flow),
}

impl Scenario {
    fn named(name: &str) -> Option<Self> {
        let big = [Self::New, Self::Row, Self::List, Self::Get];
        big.into_iter()
            .chain(Flow::ALL.map(Self::Showcase))
            .find(|scenario| scenario.name() == name)
    }

    fn name(self) -> String {
        match self {
            Self::Showcase(flow) => flow.name(),
            other => format!("{other:?}").to_lowercase(),
        }
    }

    /// Whether the first request of the scenario is told apart from the redirect after it.
    fn redirects(self) -> bool {
        match self {
            Self::Showcase(flow) => flow.redirects(),
            other => other == Self::New,
        }
    }
}

/// One user: a session and a connection of its own, and where the page it holds is.
struct User {
    target: Target,
    /// The servers, which take the requests in turn, as a load balancer without sticky sessions gives them.
    bases: Vec<String>,
    turn: usize,
    client: Client,
    cookie: Option<String>,
    /// Bails: the state token of the page's last version. Wicket: the page's instance, `<id>-<render count>`.
    state: String,
    /// Bails: the session's request token. Wicket: the page id.
    token: String,
    /// Bails: the event URL of each link of the page, by its component's path, as the client reads it from the
    /// link's `href`.
    links: HashMap<String, String>,
    seed: u64,
    rows: usize,
    /// The clicks on each row of this page, which each answer must show: a server that read an old state shows fewer.
    clicked: HashMap<usize, u32>,
    sequence: u64,
    /// The latencies, in µs, of the first request of each `open`: for Wicket the page's render, which answers with
    /// the redirect to the page's instance, without that redirect.
    first_requests: Vec<f64>,
    /// Where the user is on the showcase's pages.
    visit: Visit,
}

fn client() -> Client {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .pool_max_idle_per_host(1)
        .tcp_nodelay(true)
        .build()
        .expect("the HTTP client builds")
}

fn meta<'a>(page: &'a str, name: &str) -> Option<&'a str> {
    let pattern = format!("name=\"{name}\" content=\"");
    let start = page.find(&pattern)? + pattern.len();
    let end = page[start..].find('"')? + start;
    Some(&page[start..end])
}

/// The event URLs of the links of a Bails page, by their components' paths: an `<a>` whose `data-bails-on-click` has
/// no value posts to the URL its `href` holds without its `s`, and with its `e` cut at the key's `~` (#140).
fn links(page: &str) -> HashMap<String, String> {
    let anchors =
        Regex::new(r#"<a\s[^>]*?\bhref="([^"]*)"[^>]*?\sdata-bails-on-click[\s>/]"#).expect("the pattern compiles");
    anchors
        .captures_iter(page)
        .filter_map(|found| event_url(&found[1]))
        .collect()
}

/// The path of the component a link's `href` sends its event to, and the event's URL: see [`links`].
fn event_url(href: &str) -> Option<(String, String)> {
    let href = href.replace("&amp;", "&");
    let (path, query) = href.split_once('?')?;
    let mut event = None;
    let mut params = Vec::new();
    for param in query.split('&') {
        if param.starts_with("s=") {
            continue;
        }
        match param.strip_prefix("e=") {
            Some(keyed) => {
                let (e, _key) = keyed.split_once('~')?;
                event = Some(e.rsplit_once('.')?.0.to_owned());
                params.push(format!("e={e}"));
            }
            None => params.push(param.to_owned()),
        }
    }
    Some((event?, format!("{path}?{}", params.join("&"))))
}

impl User {
    fn new(target: Target, bases: &[String], seed: u64) -> Self {
        Self {
            target,
            bases: bases.to_vec(),
            turn: 0,
            client: client(),
            cookie: None,
            state: String::new(),
            token: String::new(),
            links: HashMap::new(),
            seed: seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407),
            rows: 0,
            clicked: HashMap::new(),
            sequence: 0,
            first_requests: Vec::new(),
            visit: Visit::default(),
        }
    }

    /// The server the next request goes to.
    fn base(&mut self) -> String {
        self.turn += 1;
        self.bases[(self.turn - 1) % self.bases.len()].clone()
    }

    fn headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if let Some(cookie) = &self.cookie {
            headers.insert(
                COOKIE,
                HeaderValue::from_str(cookie).expect("a cookie is a header value"),
            );
        }
        headers
    }

    fn keep_cookie(&mut self, response: &Response) {
        for value in response.headers().get_all(SET_COOKIE) {
            if let Some(pair) = value.to_str().ok().and_then(|value| value.split(';').next()) {
                self.cookie = Some(pair.trim().to_owned());
            }
        }
    }

    async fn get(&mut self, url: &str) -> Result<(StatusCode, String, Option<String>)> {
        let response = self
            .client
            .get(url)
            .headers(self.headers())
            .send()
            .await
            .map_err(|e| format!("GET {url}: {e}"))?;
        self.keep_cookie(&response);
        let status = response.status();
        let location = response
            .headers()
            .get(LOCATION)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let body = response.bytes().await.map_err(|e| format!("GET {url}: {e}"))?;
        let body = String::from_utf8(body.to_vec()).map_err(|e| format!("GET {url}: {e}"))?;
        Ok((status, body, location))
    }

    /// Opens the page anew, following Wicket's redirect to the page's instance, and keeps what its events need.
    async fn open(&mut self) -> Result<String> {
        let url = format!("{}/big", self.base());
        let start = Instant::now();
        let (mut status, mut body, location) = self.get(&url).await?;
        self.first_requests.push(start.elapsed().as_secs_f64() * 1e6);
        if status == StatusCode::FOUND {
            let location = location.ok_or("a redirect without a location")?;
            let location = if location.starts_with('/') {
                format!("{}{location}", self.base())
            } else if let Some(relative) = location.strip_prefix("./") {
                // Wicket's own, which Jetty makes absolute and Tomcat leaves as it is.
                format!("{}/{relative}", self.base())
            } else {
                location
            };
            (status, body, _) = self.get(&location).await?;
        }
        if status != StatusCode::OK {
            return Err(format!("the page answered {status}"));
        }
        Ok(body)
    }

    /// Opens the page and reads its tokens (Bails) or its instance (Wicket).
    async fn start(&mut self) -> Result<()> {
        let page = self.open().await?;
        self.read(&page)
    }

    fn read(&mut self, page: &str) -> Result<()> {
        self.clicked.clear();
        match self.target {
            Target::Bails => {
                self.state = meta(page, "bails-state")
                    .ok_or("the page has no state token")?
                    .to_owned();
                self.token = meta(page, "bails-token")
                    .ok_or("the page has no request token")?
                    .to_owned();
                self.links = links(page);
                self.rows = (0..)
                    .take_while(|row| self.links.contains_key(&format!("table:rows:{row}:click")))
                    .count();
            }
            Target::Wicket => {
                let urls = Regex::new(r"\?(\d+)-(\d+)\.0-table-rows-\d+-click").expect("the pattern compiles");
                let found = urls.captures(page).ok_or("the page has no Ajax links")?;
                self.token = found[1].to_owned();
                self.state = format!("{}-{}", &found[1], &found[2]);
                self.rows = urls.find_iter(page).count();
            }
        }
        if self.rows == 0 {
            return Err("the page has no rows".into());
        }
        Ok(())
    }

    fn next_row(&mut self) -> usize {
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.seed >> 33) as usize) % self.rows
    }

    /// Sends the click of the component at `path`, by Ajax, and checks the answer updates something.
    async fn click(&mut self, path: &str) -> Result<usize> {
        self.send(path, "").await
    }

    /// Clicks on the row `row`, and checks the answer shows all the clicks it had on this page.
    async fn click_row(&mut self, row: usize) -> Result<usize> {
        let clicks = self.clicked.get(&row).copied().unwrap_or(0) + 1;
        let updates = self
            .send(&format!("table:rows:{row}:click"), &format!(">{clicks}<"))
            .await?;
        self.clicked.insert(row, clicks);
        Ok(updates)
    }

    /// Sends the click of the component at `path`, and checks its answer holds `expected`.
    async fn send(&mut self, path: &str, expected: &str) -> Result<usize> {
        self.sequence += 1;
        let base = self.base();
        match self.target {
            Target::Bails => {
                let link = self
                    .links
                    .get(path)
                    .ok_or_else(|| format!("the page has no link to `{path}`"))?;
                let url = format!("{base}{link}");
                let body = format!("bails-state={}&bails-token={}", self.state, self.token);
                let response = self
                    .client
                    .post(&url)
                    .headers(self.headers())
                    .header("Bails-Ajax", "1")
                    .header("Content-Type", "application/x-www-form-urlencoded")
                    .body(body)
                    .send()
                    .await
                    .map_err(|e| format!("POST {url}: {e}"))?;
                self.keep_cookie(&response);
                let status = response.status();
                let answer = response.bytes().await.map_err(|e| format!("POST {url}: {e}"))?;
                let answer = String::from_utf8_lossy(&answer);
                if status != StatusCode::OK {
                    return Err(format!("the click answered {status}: {answer}"));
                }
                let answer: Value = serde_json::from_str(&answer).map_err(|e| format!("not JSON: {e}"))?;
                let updates = answer["updates"].as_array().map_or(0, Vec::len);
                if updates == 0 {
                    // The state token it came from names the version and the render the click was of (#388).
                    return Err(format!("the click from {} updated nothing: {answer}", self.state));
                }
                if !answer["updates"].to_string().contains(expected) {
                    return Err(format!("the answer does not show `{expected}`: {answer}"));
                }
                self.state = answer["state"].as_str().ok_or("the answer has no state")?.to_owned();
                Ok(updates)
            }
            Target::Wicket => {
                let path = path.replace(':', "-");
                let url = format!("{base}/big?{}.0-{path}&_={}", self.state, self.sequence);
                let response = self
                    .client
                    .get(&url)
                    .headers(self.headers())
                    .header("Wicket-Ajax", "true")
                    .header("Wicket-Ajax-BaseURL", format!("big?{}", self.token))
                    .header("X-Requested-With", "XMLHttpRequest")
                    .send()
                    .await
                    .map_err(|e| format!("GET {url}: {e}"))?;
                self.keep_cookie(&response);
                let status = response.status();
                let answer = response.bytes().await.map_err(|e| format!("GET {url}: {e}"))?;
                let answer = String::from_utf8_lossy(&answer);
                let updates = answer.matches("<component ").count();
                if status != StatusCode::OK || updates == 0 {
                    return Err(format!(
                        "the click answered {status}: {}",
                        &answer[..answer.len().min(300)]
                    ));
                }
                if !answer.contains(expected) {
                    return Err(format!("the answer does not show `{expected}`: {answer}"));
                }
                Ok(updates)
            }
        }
    }

    /// The page again, from its stored state.
    async fn again(&mut self) -> Result<usize> {
        let base = self.base();
        let url = match self.target {
            Target::Bails => format!("{base}/big?s={}", self.state),
            Target::Wicket => format!("{base}/big?{}", self.token),
        };
        let (status, body, _) = self.get(&url).await?;
        if status != StatusCode::OK || !body.contains("Customer 02000") && !body.contains("Customer 00001") {
            return Err(format!("the page again answered {status}"));
        }
        Ok(body.len())
    }

    /// Prepares the user for `scenario`: a page to click on, or to show again after a click.
    async fn prepare(&mut self, scenario: Scenario) -> Result<()> {
        if let Scenario::Showcase(flow) = scenario {
            return self.prepare_flow(flow).await;
        }
        self.start().await?;
        if scenario == Scenario::Get {
            let row = self.next_row();
            self.click_row(row).await?;
            if self.target == Target::Wicket {
                // The render count goes up with each full render; Wicket's Ajax URLs carry it, `?<id>` does not.
                self.again().await?;
            }
        }
        Ok(())
    }

    async fn once(&mut self, scenario: Scenario) -> Result<usize> {
        match scenario {
            Scenario::New => {
                let page = self.open().await?;
                if !page.contains("Customer 02000") {
                    return Err("the page misses rows".into());
                }
                Ok(page.len())
            }
            Scenario::Row => {
                let row = self.next_row();
                self.click_row(row).await
            }
            Scenario::List => self.click("reverse").await,
            Scenario::Get => self.again().await,
            Scenario::Showcase(flow) => self.once_flow(flow).await.map(|()| 1),
        }
    }
}

fn cpu_ticks(pid: u32) -> Result<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).map_err(|e| format!("no process {pid}: {e}"))?;
    let after = &stat[stat.rfind(')').ok_or("a malformed stat")? + 2..];
    let fields: Vec<&str> = after.split_whitespace().collect();
    // utime and stime, the 14th and 15th fields, the 12th and 13th after the name.
    let user: u64 = fields[11].parse().map_err(|_| "a malformed utime")?;
    let system: u64 = fields[12].parse().map_err(|_| "a malformed stime")?;
    Ok(user + system)
}

fn rss_kib(pid: u32) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|value| value.split_whitespace().next()?.parse().ok())
}

/// The CPU ticks of `pids` together, or none without them.
fn cpu_of(pids: &[u32]) -> Result<Option<u64>> {
    let ticks = pids.iter().map(|pid| cpu_ticks(*pid)).collect::<Result<Vec<_>>>()?;
    Ok((!ticks.is_empty()).then(|| ticks.iter().sum()))
}

fn rss_of(pids: &[u32]) -> Option<u64> {
    let sizes: Vec<u64> = pids.iter().filter_map(|pid| rss_kib(*pid)).collect();
    (!sizes.is_empty()).then(|| sizes.iter().sum())
}

/// The bytes each connection to `ports` carried so far, both ways, as the kernel counts them for the end that
/// listens (`ss -i`): what TCP carried, without its own headers.
fn wire(ports: &[u16]) -> Result<HashMap<String, u64>> {
    let mut connections = HashMap::new();
    for port in ports {
        let output = std::process::Command::new("ss")
            .args(["-tinHO", "state", "established", &format!("( sport = :{port} )")])
            .output()
            .map_err(|e| format!("ss: {e}"))?;
        if !output.status.success() {
            return Err(format!("ss: {}", String::from_utf8_lossy(&output.stderr)));
        }
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let count = |name: &str| -> u64 {
                fields
                    .iter()
                    .find_map(|field| field.strip_prefix(name)?.parse().ok())
                    .unwrap_or(0)
            };
            let (Some(local), Some(peer)) = (fields.get(2), fields.get(3)) else {
                return Err(format!("not a line of ss: {line}"));
            };
            connections.insert(
                format!("{local} {peer}"),
                count("bytes_sent:") + count("bytes_received:"),
            );
        }
    }
    Ok(connections)
}

/// What the connections carried between two counts. One that closed took its count with it, which is an error.
fn wire_between(before: &HashMap<String, u64>, after: &HashMap<String, u64>) -> Result<u64> {
    if let Some(closed) = before.keys().find(|connection| !after.contains_key(*connection)) {
        return Err(format!("the connection {closed} closed while its bytes were counted"));
    }
    Ok(after
        .iter()
        .map(|(connection, bytes)| bytes - before.get(connection).copied().unwrap_or(0))
        .sum())
}

/// The jiffies (hundredths of a second) all CPUs were busy since the machine started, from `/proc/stat`.
fn busy_jiffies() -> u64 {
    let stat = std::fs::read_to_string("/proc/stat").unwrap_or_default();
    let fields: Vec<u64> = stat
        .lines()
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .skip(1)
        .filter_map(|v| v.parse().ok())
        .collect();
    // user, nice, system, idle, iowait, irq, softirq, steal: all but idle and iowait.
    fields.iter().take(8).sum::<u64>() - fields.get(3).copied().unwrap_or(0) - fields.get(4).copied().unwrap_or(0)
}

fn load() -> Value {
    let loadavg = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let values: Vec<f64> = loadavg
        .split_whitespace()
        .take(3)
        .filter_map(|v| v.parse().ok())
        .collect();
    json!(values)
}

fn percentile(sorted: &[f64], percent: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let index = ((percent / 100.0 * sorted.len() as f64).ceil() as usize).max(1) - 1;
    sorted[index.min(sorted.len() - 1)]
}

async fn server_stats(base: &str, action: &str) -> Value {
    let url = format!("{}/bench/{action}", base.trim_end_matches('/'));
    let response = if action == "reset" {
        client().post(&url).send().await
    } else {
        client().get(&url).send().await
    };
    match response {
        Ok(response) => response
            .text()
            .await
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null),
        Err(_) => Value::Null,
    }
}

struct Options {
    /// The servers, separated by commas in `--base`.
    bases: Vec<String>,
    users: usize,
    warmup: u64,
    secs: u64,
    /// The processes whose CPU time and memory are counted together, separated by commas in `--pid`.
    pids: Vec<u32>,
    /// The ports between the servers, or between them and their shared store, whose bytes are counted.
    wire_ports: Vec<u16>,
    since_ns: Option<u128>,
    /// The requests a second of an open-model load.
    rate: f64,
    trace: Option<String>,
    /// How many pages each of the `sessions` holds.
    pages: usize,
    /// The page whose first answer `ready` waits for.
    path: String,
}

/// The values of `text`, separated by commas.
fn list(text: &str) -> Vec<String> {
    text.split(',')
        .filter(|value| !value.is_empty())
        .map(|value| value.trim_end_matches('/').to_owned())
        .collect()
}

fn options(args: &[String], target: Target) -> Options {
    let mut options = Options {
        bases: list(&match target {
            Target::Bails => std::env::var("BENCH_BAILS_URL").unwrap_or_else(|_| "http://127.0.0.1:8081".into()),
            Target::Wicket => std::env::var("BENCH_WICKET_URL").unwrap_or_else(|_| "http://127.0.0.1:8082".into()),
        }),
        users: 1,
        warmup: 10,
        secs: 20,
        pids: Vec::new(),
        wire_ports: Vec::new(),
        since_ns: None,
        rate: 100.0,
        trace: None,
        pages: 1,
        path: "/big".into(),
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let value = args.next().unwrap_or_else(|| panic!("{arg} needs a value"));
        match arg.as_str() {
            "--base" => options.bases = list(value),
            "--users" => options.users = value.parse().expect("--users is a number"),
            "--warmup" => options.warmup = value.parse().expect("--warmup is a number"),
            "--secs" => options.secs = value.parse().expect("--secs is a number"),
            "--pid" => {
                options.pids = list(value)
                    .iter()
                    .map(|v| v.parse().expect("--pid is numbers"))
                    .collect()
            }
            "--wire-ports" => {
                options.wire_ports = list(value)
                    .iter()
                    .map(|v| v.parse().expect("--wire-ports is ports"))
                    .collect();
            }
            "--rate" => options.rate = value.parse().expect("--rate is a number"),
            "--trace" => options.trace = Some(value.clone()),
            "--pages" => options.pages = value.parse().expect("--pages is a number"),
            "--path" => options.path = value.clone(),
            "--since-ns" => options.since_ns = Some(value.parse().expect("--since-ns is a number")),
            other => panic!("unknown option {other}"),
        }
    }
    options
}

/// Runs `users` users through `scenario` until `until`, each keeping its latencies (in µs) and errors.
async fn drive(users: Vec<User>, scenario: Scenario, until: Instant) -> (Vec<f64>, u64, Option<String>, Vec<User>) {
    let tasks: Vec<_> = users
        .into_iter()
        .map(|mut user| {
            user.first_requests.clear();
            tokio::spawn(async move {
                let mut times = Vec::new();
                let mut errors = 0;
                let mut last_error = None;
                while Instant::now() < until {
                    let start = Instant::now();
                    match user.once(scenario).await {
                        Ok(_) => times.push(start.elapsed().as_secs_f64() * 1e6),
                        Err(error) => {
                            errors += 1;
                            last_error = Some(error);
                            // The page may have expired from its store: open it again.
                            let _ = user.prepare(scenario).await;
                        }
                    }
                }
                (times, errors, last_error, user)
            })
        })
        .collect();
    let mut all = Vec::new();
    let mut errors = 0;
    let mut last_error = None;
    let mut users = Vec::new();
    for task in tasks {
        let (times, user_errors, error, user) = task.await.expect("a user's task ends");
        all.extend(times);
        errors += user_errors;
        last_error = last_error.or(error);
        users.push(user);
    }
    (all, errors, last_error, users)
}

async fn run(target: Target, scenario: Scenario, options: Options) -> Result<Value> {
    let mut users = Vec::new();
    for n in 0..options.users {
        let mut user = User::new(target, &options.bases, n as u64 + 1);
        user.prepare(scenario).await?;
        users.push(user);
    }
    let (_, warm_errors, warm_error, warm) =
        drive(users, scenario, Instant::now() + Duration::from_secs(options.warmup)).await;

    let load_before = load();
    for base in &options.bases {
        server_stats(base, "reset").await;
    }
    let wire_before = wire(&options.wire_ports)?;
    let cpu_before = cpu_of(&options.pids)?;
    let busy_before = busy_jiffies();
    let own_before = cpu_ticks(std::process::id())?;
    let started = Instant::now();
    let (mut times, errors, last_error, users) =
        drive(warm, scenario, started + Duration::from_secs(options.secs)).await;
    if times.is_empty() {
        return Err(format!(
            "no request succeeded, {errors} failed; the last: {}",
            last_error.unwrap_or_default()
        ));
    }
    let mut first: Vec<f64> = users
        .iter()
        .flat_map(|user| user.first_requests.iter().copied())
        .collect();
    first.sort_by(f64::total_cmp);
    let elapsed = started.elapsed().as_secs_f64();
    let cpu_after = cpu_of(&options.pids)?;
    let wire_bytes = wire_between(&wire_before, &wire(&options.wire_ports)?)?;
    let busy = busy_jiffies() - busy_before;
    let own = cpu_ticks(std::process::id())? - own_before;
    let server = server_stats(&options.bases[0], "stats").await;
    let mut other_servers = Vec::new();
    for base in &options.bases[1..] {
        other_servers.push(server_stats(base, "stats").await);
    }
    let load_after = load();

    times.sort_by(f64::total_cmp);
    let requests = times.len();
    // Clock ticks are hundredths of a second on Linux.
    let cpu_ms = cpu_before
        .zip(cpu_after)
        .map(|(before, after)| (after - before) as f64 * 10.0);
    Ok(json!({
        "target": format!("{target:?}").to_lowercase(),
        "scenario": scenario.name(),
        "users": options.users,
        "secs": elapsed,
        "requests": requests,
        "errors": errors,
        "last_error": last_error,
        "warmup_errors": warm_errors,
        "warmup_last_error": warm_error,
        "throughput": requests as f64 / elapsed,
        "latency_us": {
            "mean": times.iter().sum::<f64>() / requests.max(1) as f64,
            "p50": percentile(&times, 50.0),
            "p95": percentile(&times, 95.0),
            "p99": percentile(&times, 99.0),
            "max": times.last().copied().unwrap_or(0.0),
        },
        "first_request_latency_us": scenario.redirects().then(|| json!({
            "p50": percentile(&first, 50.0),
            "p95": percentile(&first, 95.0),
            "p99": percentile(&first, 99.0),
        })),
        "cpu_ms": cpu_ms,
        "cpu_ms_per_request": cpu_ms.map(|ms| ms / requests.max(1) as f64),
        // The CPUs the server and the driver kept busy, on average: a server short of its CPUs while the driver is
        // not short of its own waits on something other than them (#821).
        "server_cpus": cpu_ms.map(|ms| ms / 1000.0 / elapsed),
        "driver_cpus": own as f64 / 100.0 / elapsed,
        "rss_kib": rss_of(&options.pids),
        "server": server,
        "other_servers": other_servers,
        // The bytes TCP carried, both ways, over `--wire-ports`: between the servers, or to their shared store.
        "wire_bytes": (!options.wire_ports.is_empty()).then_some(wire_bytes),
        "wire_bytes_per_request": (!options.wire_ports.is_empty()).then(|| wire_bytes as f64 / requests.max(1) as f64),
        // What else used the machine's CPUs during the run, in CPUs: all of them busy, less the server and the driver.
        "other_cpus": (busy as f64 - own as f64 - cpu_before.zip(cpu_after).map_or(0.0, |(b, a)| (a - b) as f64))
            / 100.0
            / elapsed,
        "cpus": std::env::var("BENCH_CPUS").ok(),
        "other_cpus_before": std::env::var("BENCH_OTHER_BUSY").ok().and_then(|v| v.parse::<f64>().ok()),
        "load_before": load_before,
        "load_after": load_after,
    }))
}

/// Opens `count` sessions, each holding the page after one Ajax click, eight at a time.
async fn sessions(target: Target, count: usize, options: Options) -> Result<Value> {
    let started = Instant::now();
    let pages = options.pages;
    let mut opened = 0;
    let mut kept = Vec::new();
    let mut oldest = None;
    while opened < count {
        let batch = (count - opened).min(8);
        let tasks: Vec<_> = (0..batch)
            .map(|n| {
                let mut user = User::new(target, &options.bases, (opened + n) as u64 + 1);
                tokio::spawn(async move {
                    if pages == 3 {
                        user.three_pages().await?;
                    } else {
                        user.prepare(Scenario::Row).await?;
                        user.once(Scenario::Row).await?;
                    }
                    Ok::<_, String>(user)
                })
            })
            .collect();
        for task in tasks {
            let user = task.await.expect("a session's task ends")?;
            kept.push(user.cookie.clone());
            oldest.get_or_insert(user);
        }
        opened += batch;
    }
    // The server still has the first one's page: it did not make room for the others with it.
    if let Some(user) = &mut oldest {
        let last = if pages == 3 {
            Scenario::Showcase(Flow::Button)
        } else {
            Scenario::Row
        };
        user.once(last).await?;
    }
    Ok(json!({ "sessions": kept.len(), "secs": started.elapsed().as_secs_f64(), "rss_kib": rss_of(&options.pids) }))
}

async fn ready(target: Target, options: Options) -> Result<Value> {
    let since = options.since_ns.ok_or("ready needs --since-ns")?;
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut user = User::new(target, &options.bases, 1);
    loop {
        let base = user.base();
        let answered = user.get(&format!("{base}{}", options.path)).await;
        if answered.is_ok_and(|(status, ..)| status == StatusCode::OK || status.is_redirection()) {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("the clock is after 1970")
                .as_nanos();
            return Ok(json!({ "startup_ms": (now - since) as f64 / 1e6, "rss_kib": rss_of(&options.pids) }));
        }
        if Instant::now() > deadline {
            return Err("the page never answered".into());
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

/// Follows a scenario `times` times, one after another, for what it costs the database.
async fn follow(target: Target, scenario: Scenario, times: usize, options: Options) -> Result<Value> {
    let mut user = User::new(target, &options.bases, 1);
    user.prepare(scenario).await?;
    for _ in 0..times {
        user.once(scenario).await?;
    }
    Ok(json!({ "times": times }))
}

/// Follows each scenario once, as `run` does, and says which it followed: an error when the page no longer answers as
/// the driver expects (#348).
async fn check(target: Target, options: Options) -> Result<Value> {
    let mut checked = Vec::new();
    let mut rows = 0;
    for scenario in [Scenario::New, Scenario::Row, Scenario::List, Scenario::Get] {
        let mut user = User::new(target, &options.bases, 1);
        let name = format!("{scenario:?}").to_lowercase();
        user.prepare(scenario)
            .await
            .map_err(|error| format!("{name}: {error}"))?;
        user.once(scenario).await.map_err(|error| format!("{name}: {error}"))?;
        if scenario == Scenario::Row {
            // The same row twice: with several servers, the second click finds the first one's count on another.
            for _ in 0..2 {
                user.click_row(0).await.map_err(|error| format!("{name}: {error}"))?;
            }
        }
        // Again, as `run` follows a scenario more than once: a row and the whole list after their first update too.
        user.once(scenario)
            .await
            .map_err(|error| format!("{name}, again: {error}"))?;
        checked.push(name);
        rows = user.rows;
    }
    for flow in Flow::ALL {
        let mut user = User::new(target, &options.bases, 1);
        let name = flow.name();
        user.prepare_flow(flow)
            .await
            .map_err(|error| format!("{name}: {error}"))?;
        for n in 1..=12 {
            user.once_flow(flow)
                .await
                .map_err(|error| format!("{name}, time {n}: {error}"))?;
        }
        checked.push(name);
    }
    Ok(json!({ "target": format!("{target:?}").to_lowercase(), "checked": checked, "rows": rows }))
}

fn scenario(args: &[String]) -> Scenario {
    args.get(2)
        .and_then(|name| Scenario::named(name))
        .expect("the scenarios are new, row, list, get and the showcase's flows")
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("quiet") {
        let secs: f64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3.0);
        let before = busy_jiffies();
        tokio::time::sleep(Duration::from_secs_f64(secs)).await;
        println!("{:.2}", (busy_jiffies() - before) as f64 / 100.0 / secs);
        return;
    }
    let usage = "bench-driver run|open|limit|times|sessions|ready|check bails|wicket ...";
    let target = match args.get(1).map(String::as_str) {
        Some("bails") => Target::Bails,
        Some("wicket") => Target::Wicket,
        _ => panic!("{usage}"),
    };
    let result = match args.first().map(String::as_str) {
        Some("run") => {
            let scenario = scenario(&args);
            run(target, scenario, options(&args[3..], target)).await
        }
        Some("times") => {
            let times = args.get(3).and_then(|n| n.parse().ok()).expect("times needs how many");
            follow(target, scenario(&args), times, options(&args[4..], target)).await
        }
        Some("open") => load::open(target, scenario(&args), options(&args[3..], target)).await,
        Some("limit") => load::limit(target, scenario(&args), options(&args[3..], target)).await,
        Some("sessions") => {
            let count = args
                .get(2)
                .and_then(|c| c.parse().ok())
                .expect("sessions needs a count");
            sessions(target, count, options(&args[3..], target)).await
        }
        Some("ready") => ready(target, options(&args[2..], target)).await,
        Some("check") => check(target, options(&args[2..], target)).await,
        _ => panic!("{usage}"),
    };
    match result {
        Ok(value) => println!("{value}"),
        Err(error) => {
            eprintln!("bench-driver: {error}");
            std::process::exit(1);
        }
    }
}
