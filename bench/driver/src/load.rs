//! The open-model load (#38): requests that come at their own times, not when the one before them ends.

use std::io::Write as _;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::{
    Options, Result, Scenario, Target, User, busy_jiffies, cpu_of, cpu_ticks, drive, load, percentile, rss_of,
    server_stats,
};

/// The users a closed loop has, to warm the server up and to find where its limit is.
const CLOSED_USERS: usize = 16;

/// How long the open load runs before what it measures.
const SETTLE: Duration = Duration::from_secs(2);

/// How long the requests still waiting when the load ends may take.
const DRAIN: Duration = Duration::from_secs(5);

/// The highest p99 that `limit` takes, in µs.
const LIMIT: f64 = 50_000.0;

/// A request: when it was due, was sent and ended. One that did not end in time has `ended` at when it was given up.
struct Sample {
    due: Instant,
    sent: Instant,
    ended: Instant,
    error: Option<String>,
}

/// When the requests of `rate` a second come, over `length`: the times of a Poisson process, the same each time.
fn schedule(rate: f64, length: Duration) -> Vec<Duration> {
    let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut at = 0.0;
    let mut times = Vec::new();
    loop {
        // SplitMix64, whose top bits make the uniform number of an exponential gap.
        seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = (seed ^ (seed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        let uniform = ((mixed ^ (mixed >> 31)) >> 11) as f64 / (1_u64 << 53) as f64;
        at -= (1.0 - uniform).ln() / rate;
        if at >= length.as_secs_f64() {
            return times;
        }
        times.push(Duration::from_secs_f64(at));
    }
}

/// Sends `users` through `scenario` at the times of `schedule` from `start` on.
async fn arrivals(
    users: Vec<User>,
    scenario: Scenario,
    start: Instant,
    schedule: Vec<Duration>,
    length: Duration,
) -> (Vec<Sample>, Vec<User>) {
    let (send, receive) = async_channel::unbounded::<Instant>();
    let give_up = start + length + DRAIN;
    // A thread of its own, as its sleeps are finer than the runtime's timer, of a millisecond.
    let clock = std::thread::spawn(move || {
        for at in schedule {
            let due = start + at;
            let now = Instant::now();
            if due > now {
                std::thread::sleep(due - now);
            }
            if send.send_blocking(due).is_err() {
                return;
            }
        }
    });
    let tasks: Vec<_> = users
        .into_iter()
        .map(|mut user| {
            let receive = receive.clone();
            user.first_requests.clear();
            tokio::spawn(async move {
                let mut samples = Vec::new();
                while let Ok(due) = receive.recv().await {
                    let sent = Instant::now();
                    if sent >= give_up {
                        samples.push(Sample {
                            due,
                            sent,
                            ended: sent,
                            error: Some("given up: the server is behind".into()),
                        });
                        continue;
                    }
                    let error = user.once(scenario).await.err();
                    let ended = Instant::now();
                    if error.is_some() {
                        let _ = user.prepare(scenario).await;
                    }
                    samples.push(Sample {
                        due,
                        sent,
                        ended,
                        error,
                    });
                }
                (samples, user)
            })
        })
        .collect();
    let mut all = Vec::new();
    let mut users = Vec::new();
    for task in tasks {
        let (samples, user) = task.await.expect("a user's task ends");
        all.extend(samples);
        users.push(user);
    }
    clock.join().expect("the clock ends");
    (all, users)
}

async fn users(target: Target, scenario: Scenario, options: &Options) -> Result<Vec<User>> {
    let mut users = Vec::new();
    for n in 0..options.users {
        let mut user = User::new(target, &options.bases, n as u64 + 1);
        user.prepare(scenario).await?;
        users.push(user);
    }
    Ok(users)
}

/// Warms the server up with a closed loop of some of `users`.
async fn warm(mut users: Vec<User>, scenario: Scenario, secs: u64) -> Vec<User> {
    let rest = users.split_off(CLOSED_USERS.min(users.len()));
    let (.., mut warm) = drive(users, scenario, Instant::now() + Duration::from_secs(secs)).await;
    warm.extend(rest);
    warm
}

/// The open load of `rate` over `options.secs`, after it settled, and what it measured.
async fn measure(
    users: Vec<User>,
    scenario: Scenario,
    rate: f64,
    options: &Options,
) -> Result<(Value, Vec<Sample>, Vec<User>)> {
    let (_, users) = arrivals(users, scenario, Instant::now(), schedule(rate, SETTLE), SETTLE).await;
    let load_before = load();
    for base in &options.bases {
        server_stats(base, "reset").await;
    }
    let cpu_before = cpu_of(&options.pids)?;
    let busy_before = busy_jiffies();
    let own_before = cpu_ticks(std::process::id())?;
    let length = Duration::from_secs(options.secs);
    let start = Instant::now();
    let (mut samples, users) = arrivals(users, scenario, start, schedule(rate, length), length).await;
    let elapsed = start.elapsed().as_secs_f64();
    let cpu_ms = cpu_before
        .zip(cpu_of(&options.pids)?)
        .map(|(before, after)| (after - before) as f64 * 10.0);
    let busy = busy_jiffies() - busy_before;
    let own = cpu_ticks(std::process::id())? - own_before;
    let server = server_stats(&options.bases[0], "stats").await;
    samples.sort_by_key(|sample| sample.due);

    let us = |from: Instant, to: Instant| to.duration_since(from).as_secs_f64() * 1e6;
    let mut latencies: Vec<f64> = samples.iter().map(|sample| us(sample.due, sample.ended)).collect();
    let mut services: Vec<f64> = samples.iter().map(|sample| us(sample.sent, sample.ended)).collect();
    latencies.sort_by(f64::total_cmp);
    services.sort_by(f64::total_cmp);
    let mut first: Vec<f64> = users
        .iter()
        .flat_map(|user| user.first_requests.iter().copied())
        .collect();
    first.sort_by(f64::total_cmp);
    let within = samples
        .iter()
        .filter(|sample| sample.error.is_none() && sample.ended <= start + length)
        .count();
    let failed: Vec<&String> = samples.iter().filter_map(|sample| sample.error.as_ref()).collect();
    let times = |sorted: &[f64]| {
        json!({
            "mean": sorted.iter().sum::<f64>() / sorted.len().max(1) as f64,
            "p50": percentile(sorted, 50.0),
            "p95": percentile(sorted, 95.0),
            "p99": percentile(sorted, 99.0),
            "p999": percentile(sorted, 99.9),
            "max": sorted.last().copied().unwrap_or(0.0),
        })
    };
    let server_cpu = cpu_ms.map(|ms| ms / 1000.0 / elapsed);
    let result = json!({
        "scenario": scenario.name(),
        "rate": rate,
        "users": options.users,
        "secs": elapsed,
        "requests": samples.len(),
        "errors": failed.len(),
        "last_error": failed.last(),
        // Those answered while the load ran: fewer than the rate when the server falls behind.
        "throughput": within as f64 / length.as_secs_f64(),
        // From when each request was due.
        "latency_us": times(&latencies),
        // From when a user was free to send it, as a closed loop would tell it.
        "service_us": times(&services),
        "first_request_latency_us": scenario.redirects().then(|| times(&first)),
        "cpu_ms_per_request": cpu_ms.map(|ms| ms / samples.len().max(1) as f64),
        "server_cpus": server_cpu,
        "driver_cpus": own as f64 / 100.0 / elapsed,
        "rss_kib": rss_of(&options.pids),
        "server": server,
        // The database's CPUs are among them, when there is one.
        "other_cpus": busy as f64 / 100.0 / elapsed - own as f64 / 100.0 / elapsed - server_cpu.unwrap_or(0.0),
        "cpus": std::env::var("BENCH_CPUS").ok(),
        "other_cpus_before": std::env::var("BENCH_OTHER_BUSY").ok().and_then(|v| v.parse::<f64>().ok()),
        "load_before": load_before,
        "load_after": load(),
    });
    Ok((result, samples, users))
}

pub async fn open(target: Target, scenario: Scenario, options: Options) -> Result<Value> {
    let users = users(target, scenario, &options).await?;
    let users = warm(users, scenario, options.warmup).await;
    let (result, samples, _) = measure(users, scenario, options.rate, &options).await?;
    if let Some(path) = &options.trace {
        write_trace(path, &samples).map_err(|e| format!("{path}: {e}"))?;
    }
    Ok(result)
}

/// The requests, a line each: when it was due, was sent and ended, in ns since the Unix epoch.
fn write_trace(path: &str, samples: &[Sample]) -> std::io::Result<()> {
    let (now, clock) = (Instant::now(), SystemTime::now());
    let unix = |at: Instant| {
        (clock - now.duration_since(at))
            .duration_since(UNIX_EPOCH)
            .expect("the clock is after 1970")
            .as_nanos()
    };
    let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
    for sample in samples {
        writeln!(
            file,
            "{} {} {}",
            unix(sample.due),
            unix(sample.sent),
            unix(sample.ended)
        )?;
    }
    file.flush()
}

/// The highest rate with a p99 under 50 ms and no errors: a closed loop tells where to look, and each run halves the
/// interval the limit is in, until it is within 3% of the closed loop's.
pub async fn limit(target: Target, scenario: Scenario, options: Options) -> Result<Value> {
    let users = users(target, scenario, &options).await?;
    let mut users = warm(users, scenario, options.warmup).await;
    let rest = users.split_off(CLOSED_USERS.min(users.len()));
    let cpu_before = cpu_of(&options.pids)?;
    let started = Instant::now();
    let (times, .., mut users) = drive(users, scenario, started + Duration::from_secs(options.secs)).await;
    let elapsed = started.elapsed().as_secs_f64();
    let cpu_ms = cpu_before
        .zip(cpu_of(&options.pids)?)
        .map(|(before, after)| (after - before) as f64 * 10.0);
    users.extend(rest);
    let closed = times.len() as f64 / elapsed;

    let (mut low, mut high) = (0.0, closed * 1.15);
    let mut best = Value::Null;
    let mut tried = Vec::new();
    let mut top = high;
    loop {
        if high - low <= closed * 0.03 {
            // No rate tried was too high, as the closed loop ran before the JIT compiled it all: look above.
            if high < top {
                break;
            }
            top *= 1.4;
            high = top;
        }
        let rate = (low + high) / 2.0;
        let (result, _, back) = measure(users, scenario, rate, &options).await?;
        users = back;
        let p99 = result["latency_us"]["p99"].as_f64().unwrap_or(f64::MAX);
        let errors = result["errors"].as_u64().unwrap_or(u64::MAX);
        tried.push(json!({ "rate": rate, "p99_us": p99, "errors": errors }));
        if p99 < LIMIT && errors == 0 {
            low = rate;
            best = result;
        } else {
            high = rate;
        }
    }
    Ok(json!({
        "target": format!("{target:?}").to_lowercase(),
        "scenario": scenario.name(),
        "limit": low,
        "closed": {
            "users": CLOSED_USERS,
            "throughput": closed,
            "cpu_ms_per_request": cpu_ms.map(|ms| ms / times.len().max(1) as f64),
            "server_cpus": cpu_ms.map(|ms| ms / 1000.0 / elapsed),
        },
        "tried": tried,
        "at_limit": best,
    }))
}
