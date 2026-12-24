//! The backings of the backed store on disk (#575): a file per page (`FileBacking`, #1679) and a file per session
//! (`SessionFileBacking`), each written in the request and behind a `Queued`, by users clicking through pages.
//!
//! Each session visits `BENCH_PAGES` pages (10) with `BENCH_EVENTS` events each (30), of `BENCH_STATE` bytes of state
//! (8192); `BENCH_AJAX` percent of the events (80) are Ajax events, whose version replaces the last in the address bar,
//! the others links, each a new entry of the browser's history. After each page the back button reads a version of an
//! entry of the history. `BENCH_SESSIONS` sessions (200) run on `BENCH_TASKS` tasks (16), in files under `BENCH_DIR`
//! (`target/bench-backings`), each session bounded to `BENCH_SESSION_BYTES` bytes (1 MiB). A user waits `BENCH_PAUSE`
//! milliseconds between clicks (0).
//!
//! Each backing runs twice: keeping every version, and forgetting the one an Ajax event replaced in the address bar
//! once it wrote the event's, as the backed store does (#591); the write's time counts both. The reach is the share of
//! the history's entries the backing still finds once the queue wrote what was pending. The CPU
//! time is the whole process's, in microseconds for each write.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bails::state::{
    Backing, FileBacking, FileLimits, InstanceId, Queued, Record, SessionFileBacking, SessionId, Spending, SpentRender,
    StateKey,
};
use bytes::Bytes;

#[derive(Clone, Copy, Debug)]
struct Load {
    sessions: usize,
    pages: u64,
    events: u32,
    state: usize,
    ajax: u64,
    tasks: usize,
    session_bytes: u64,
    pause: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    File,
    SessionFile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Policy {
    Keep,
    Forget,
}

/// What the sessions measured, and the entries of their histories.
#[derive(Debug, Default)]
struct Measured {
    writes: Vec<u64>,
    reads: Vec<u64>,
    history: Vec<(SessionId, u64, u32)>,
}

fn env<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn now_millis() -> u64 {
    u64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after the epoch")
            .as_millis(),
    )
    .expect("a time in milliseconds")
}

/// A generator of the session's clicks, the same for each backing.
struct Clicks(u64);

impl Clicks {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn limits(load: &Load) -> FileLimits {
    FileLimits {
        bytes_per_session: load.session_bytes,
        bytes: 64 * 1024 * 1024 * 1024,
        ..FileLimits::default()
    }
}

fn open(kind: Kind, folder: &Path, load: &Load) -> Arc<dyn Backing> {
    match kind {
        Kind::File => Arc::new(FileBacking::with_limits(folder, limits(load)).expect("the folder opens")),
        Kind::SessionFile => Arc::new(SessionFileBacking::with_limits(folder, limits(load)).expect("the folder opens")),
    }
}

/// A user's visit: the pages, their events, and the back button after each page.
async fn visit(backing: Arc<dyn Backing>, load: Load, policy: Policy, seed: u64) -> Measured {
    let session = SessionId::generate();
    let mut clicks = Clicks(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut measured = Measured::default();
    let mut history: Vec<(u64, u32)> = Vec::new();
    let expires = now_millis() + 3_600_000;
    for page in 1..=load.pages {
        let mut spending = Spending::default();
        let mut current = 1;
        for version in 1..=load.events + 1 {
            if version > 1 && load.pause > 0 {
                tokio::time::sleep(Duration::from_millis(load.pause)).await;
            }
            let ajax = version > 1 && clicks.next() % 100 < load.ajax;
            if version > 1 && !ajax {
                history.push((page, current));
            }
            let replaced = (ajax && policy == Policy::Forget).then_some(current);
            current = version;
            spending.stamp += 1;
            spending.next = version;
            spending.renders.push(SpentRender {
                render: clicks.next(),
                of: version.saturating_sub(1),
                version,
                expires,
            });
            if spending.renders.len() > 8 {
                spending.renders.remove(0);
            }
            let mut state = vec![0u8; load.state];
            let fill = clicks.next().to_le_bytes();
            for (at, byte) in state.iter_mut().enumerate() {
                *byte = fill[at % 8] ^ (at as u8);
            }
            let record = Record {
                key: StateKey {
                    session: session.clone(),
                    instance: InstanceId(page),
                    version,
                    tab: None,
                },
                state: Bytes::from(state),
                expires,
                spending: spending.clone(),
            };
            let started = Instant::now();
            backing.write(record).await.expect("a version is written");
            if let Some(replaced) = replaced {
                let key = StateKey {
                    session: session.clone(),
                    instance: InstanceId(page),
                    version: replaced,
                    tab: None,
                };
                backing.forget(&key).await.expect("a version is forgotten");
            }
            measured.writes.push(nanos(started));
        }
        history.push((page, current));
        let (instance, version) = history[usize::try_from(clicks.next()).unwrap_or(0) % history.len()];
        let started = Instant::now();
        backing
            .read(&StateKey {
                session: session.clone(),
                instance: InstanceId(instance),
                version,
                tab: None,
            })
            .await
            .expect("a version is read");
        measured.reads.push(nanos(started));
    }
    measured.history = history
        .into_iter()
        .map(|(instance, version)| (session.clone(), instance, version))
        .collect();
    measured
}

fn nanos(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

fn percentile(sorted: &[u64], percent: usize) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    sorted[(sorted.len() - 1) * percent / 100] as f64 / 1000.0
}

/// The bytes and the files in `folder`.
fn usage(folder: &Path) -> (u64, usize) {
    let mut bytes = 0;
    let mut files = 0;
    for entry in std::fs::read_dir(folder).expect("the folder is read") {
        let entry = entry.expect("an entry is read");
        let metadata = entry.metadata().expect("an entry's metadata is read");
        if metadata.is_dir() {
            let (more, count) = usage(&entry.path());
            bytes += more;
            files += count;
        } else {
            bytes += metadata.len();
            files += 1;
        }
    }
    (bytes, files)
}

async fn run(kind: Kind, queued: bool, policy: Policy, load: Load, root: &Path) {
    let folder: PathBuf = root.join(format!("{kind:?}-{queued}-{policy:?}"));
    let _ = std::fs::remove_dir_all(&folder);
    let direct = open(kind, &folder, &load);
    let queue = queued.then(|| Queued::new(Arc::clone(&direct), 1024));
    let writer = queue
        .as_ref()
        .map(|queue| tokio::spawn(queue.writer().expect("a new queue gives its writer")));
    let backing: Arc<dyn Backing> = match &queue {
        Some(queue) => Arc::new(queue.clone()),
        None => Arc::clone(&direct),
    };

    let ticks = cpu_ticks();
    let started = Instant::now();
    let mut tasks = Vec::new();
    for task in 0..load.tasks {
        let backing = Arc::clone(&backing);
        tasks.push(tokio::spawn(async move {
            let mut all = Vec::new();
            for seed in (task..load.sessions).step_by(load.tasks) {
                all.push(visit(Arc::clone(&backing), load, policy, seed as u64 + 1).await);
            }
            all
        }));
    }
    let mut measured = Measured::default();
    for task in tasks {
        for one in task.await.expect("a task ends") {
            measured.writes.extend(one.writes);
            measured.reads.extend(one.reads);
            measured.history.extend(one.history);
        }
    }
    let elapsed = started.elapsed();
    if let (Some(queue), Some(writer)) = (queue, writer) {
        queue.close().await;
        writer.await.expect("the queue's writer ends");
    }
    let drained = started.elapsed();
    let cpu = (cpu_ticks() - ticks) as f64 * 10_000.0;
    let mut found = 0;
    for (session, instance, version) in &measured.history {
        let key = StateKey {
            session: session.clone(),
            instance: InstanceId(*instance),
            version: *version,
            tab: None,
        };
        if direct.read(&key).await.expect("a version is read").version.is_some() {
            found += 1;
        }
    }
    drop(backing);
    drop(direct);

    let (bytes, files) = usage(&folder);
    let opening = Instant::now();
    drop(open(kind, &folder, &load));
    let opened = opening.elapsed();
    let _ = std::fs::remove_dir_all(&folder);

    measured.writes.sort_unstable();
    measured.reads.sort_unstable();
    let writes = measured.writes.len() as f64;
    println!(
        "{:<12} {:<6} {:<6} {:>9.0} {:>9.0} {:>8.1} {:>8.1} {:>8.1} {:>8.1} {:>8.1} {:>7} {:>6.1} {:>8.0} {:>7.1}",
        match kind {
            Kind::File => "file",
            Kind::SessionFile => "session-file",
        },
        if queued { "queued" } else { "direct" },
        match policy {
            Policy::Keep => "keep",
            Policy::Forget => "forget",
        },
        writes / elapsed.as_secs_f64(),
        writes / drained.as_secs_f64(),
        percentile(&measured.writes, 50),
        percentile(&measured.writes, 99),
        percentile(&measured.reads, 50),
        percentile(&measured.reads, 99),
        bytes as f64 / 1024.0 / 1024.0,
        files,
        100.0 * found as f64 / measured.history.len().max(1) as f64,
        millis(opened),
        cpu / writes,
    );
}

/// The CPU time this process took so far, in ticks of 10 ms, as Linux counts them.
fn cpu_ticks() -> u64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let fields = stat.rsplit(')').next().unwrap_or_default().split_whitespace();
    fields
        .skip(11)
        .take(2)
        .filter_map(|ticks| ticks.parse::<u64>().ok())
        .sum()
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

#[tokio::main]
async fn main() {
    let load = Load {
        sessions: env("BENCH_SESSIONS", 200),
        pages: env("BENCH_PAGES", 10),
        events: env("BENCH_EVENTS", 30),
        state: env("BENCH_STATE", 8192),
        ajax: env("BENCH_AJAX", 80),
        tasks: env("BENCH_TASKS", 16).max(1),
        session_bytes: env("BENCH_SESSION_BYTES", 1024 * 1024),
        pause: env("BENCH_PAUSE", 0),
    };
    let root = PathBuf::from(env("BENCH_DIR", "target/bench-backings".to_owned()));
    std::fs::create_dir_all(&root).expect("the folder is made");
    println!("{load:?}");
    println!(
        "{:<12} {:<6} {:<6} {:>9} {:>9} {:>8} {:>8} {:>8} {:>8} {:>8} {:>7} {:>6} {:>8} {:>7}",
        "backing",
        "writes",
        "ajax",
        "writes/s",
        "drained/s",
        "write50",
        "write99",
        "read50",
        "read99",
        "MiB",
        "files",
        "reach%",
        "open ms",
        "cpu us"
    );
    for kind in [Kind::File, Kind::SessionFile] {
        for queued in [false, true] {
            for policy in [Policy::Keep, Policy::Forget] {
                run(kind, queued, policy, load, &root).await;
            }
        }
    }
}
