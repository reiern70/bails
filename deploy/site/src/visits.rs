//! How many people visit the site (#1370): each day's page views and unique visitors, counted on the server, in UTC.
//!
//! A unique visitor is a browser at an address within a day, told apart by a hash of both with a salt made anew each
//! day. The salt and the hashes stay in memory; the file holds each day's two numbers alone. A restart makes a new
//! salt too, so whoever comes both before and after it counts twice that day.
//!
//! No route serves the numbers: `bails-site visits` prints them, on the server.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write as _};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, SystemTime};

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;
use chrono::{DateTime, NaiveDate, Utc};
use http::header::{CONTENT_TYPE, USER_AGENT};
use http::{HeaderMap, Method, StatusCode};
use sha2::{Digest, Sha256};

use crate::limits::ClientAddress;

/// The file of the numbers, in the folder of the site's files: a line a day, `<day> <views> <visitors>`.
const FILE: &str = "visits";

/// The most unique visitors a day counts, which bounds the hashes kept in memory.
const DAILY_VISITORS: usize = 100_000;

/// How often the numbers are written, when they changed.
const SAVE_EVERY: Duration = Duration::from_secs(60);

/// What the `User-Agent` of a robot or a tool holds, in lowercase.
const ROBOTS: [&str; 9] = [
    "bot", "crawl", "spider", "http", "curl", "wget", "python", "headless", "preview",
];

/// A day's numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Day {
    /// Pages shown.
    pub views: u64,
    /// Browsers that asked for any.
    pub visitors: u64,
}

/// The numbers of every day, and what tells today's visitors apart.
#[derive(Debug)]
pub struct Visits {
    file: PathBuf,
    counts: Mutex<Counts>,
    /// Held while the file is written, so that an older write never replaces a newer one.
    saving: Mutex<()>,
}

#[derive(Debug)]
struct Counts {
    days: BTreeMap<NaiveDate, Day>,
    today: NaiveDate,
    salt: [u8; 32],
    seen: HashSet<u64>,
    changed: bool,
}

impl Visits {
    /// The numbers kept in `folder`, none when it has none yet; an error when they cannot be read.
    pub fn open(folder: &Path) -> io::Result<Self> {
        Ok(Self {
            file: folder.join(FILE),
            counts: Mutex::new(Counts {
                days: read(folder)?,
                today: NaiveDate::MIN,
                salt: [0; 32],
                seen: HashSet::new(),
                changed: false,
            }),
            saving: Mutex::new(()),
        })
    }

    /// Counts a page shown on `day` to the browser `agent` at `address`.
    pub fn count(&self, day: NaiveDate, address: IpAddr, agent: &[u8]) {
        let mut counts = self.counts.lock().unwrap_or_else(PoisonError::into_inner);
        let counts = &mut *counts;
        if counts.today != day {
            getrandom::fill(&mut counts.salt).expect("the operating system gives random bytes");
            counts.seen = HashSet::new();
            counts.today = day;
        }
        let today = counts.days.entry(day).or_default();
        today.views += 1;
        if counts.seen.len() < DAILY_VISITORS && counts.seen.insert(hash(&counts.salt, address, agent)) {
            today.visitors += 1;
        }
        counts.changed = true;
    }

    /// Writes the numbers to their file, when they changed since the last time.
    pub fn save(&self) -> io::Result<()> {
        let _saving = self.saving.lock().unwrap_or_else(PoisonError::into_inner);
        let mut text = String::new();
        {
            let mut counts = self.counts.lock().unwrap_or_else(PoisonError::into_inner);
            if !counts.changed {
                return Ok(());
            }
            for (day, Day { views, visitors }) in &counts.days {
                let _ = writeln!(text, "{day} {views} {visitors}");
            }
            counts.changed = false;
        }
        let saved = self.replace(&text);
        if saved.is_err() {
            self.counts.lock().unwrap_or_else(PoisonError::into_inner).changed = true;
        }
        saved
    }

    /// Replaces the file whole, so that a crash leaves the one before.
    fn replace(&self, text: &str) -> io::Result<()> {
        let new = self.file.with_extension("new");
        let mut file = fs::File::create(&new)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&new, &self.file)
    }
}

/// Saves `visits` every minute on a thread of its own, until the site is gone.
pub(crate) fn keep_saving(visits: &Arc<Visits>) -> io::Result<()> {
    let visits: Weak<Visits> = Arc::downgrade(visits);
    std::thread::Builder::new().name("site-visits".into()).spawn(move || {
        loop {
            std::thread::sleep(SAVE_EVERY);
            let Some(visits) = visits.upgrade() else { return };
            if let Err(error) = visits.save() {
                eprintln!("bails-site: the visits were not saved: {error}");
            }
        }
    })?;
    Ok(())
}

/// The first 64 bits of the salted hash of a browser at an address.
fn hash(salt: &[u8; 32], address: IpAddr, agent: &[u8]) -> u64 {
    let address = match address {
        IpAddr::V4(v4) => v4.to_ipv6_mapped(),
        IpAddr::V6(v6) => v6,
    };
    let digest = Sha256::new()
        .chain_update(salt)
        .chain_update(address.octets())
        .chain_update(agent)
        .finalize();
    digest.iter().take(8).fold(0, |hash, byte| hash << 8 | u64::from(*byte))
}

/// The numbers kept in `folder`, by day; none when it has none yet.
pub fn read(folder: &Path) -> io::Result<BTreeMap<NaiveDate, Day>> {
    let text = match fs::read_to_string(folder.join(FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(error) => return Err(error),
    };
    text.lines()
        .map(|line| {
            let mut parts = line.split(' ');
            let day = parts.next()?.parse().ok()?;
            let views = parts.next()?.parse().ok()?;
            let visitors = parts.next()?.parse().ok()?;
            parts.next().is_none().then_some((day, Day { views, visitors }))
        })
        .collect::<Option<_>>()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "the file of the visits is damaged"))
}

/// The numbers as `bails-site visits` prints them: a line a day, the newest last, and their sums.
pub fn report(days: &BTreeMap<NaiveDate, Day>) -> String {
    let mut text = format!("{:<10} {:>10} {:>10}\n", "day (UTC)", "views", "visitors");
    let mut sum = Day::default();
    for (day, Day { views, visitors }) in days {
        let _ = writeln!(text, "{:<10} {views:>10} {visitors:>10}", day.to_string());
        sum.views += views;
        sum.visitors += visitors;
    }
    let _ = writeln!(text, "{:<10} {:>10} {:>10}", "sum", sum.views, sum.visitors);
    text.push_str("Visitors are unique within a day: the sum counts whoever came on two days twice.\n");
    text
}

/// The middleware that counts the pages shown to people.
pub(crate) async fn count(State(visits): State<Arc<Visits>>, request: Request, next: Next) -> Response {
    let visitor = (request.method() == Method::GET && is_person(request.headers())).then(|| {
        let agent = request.headers().get(USER_AGENT).cloned();
        (ClientAddress::of(&request).0, agent)
    });
    let response = next.run(request).await;
    if let Some((address, agent)) = visitor
        && is_page(&response)
    {
        let today = DateTime::<Utc>::from(SystemTime::now()).date_naive();
        visits.count(today, address, agent.as_ref().map_or(b"", |agent| agent.as_bytes()));
    }
    response
}

/// Whether a person's browser opens the page: no robot that says so, no page fetched ahead or by a script.
fn is_person(headers: &HeaderMap) -> bool {
    let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
    let agent = header("user-agent").unwrap_or_default().to_ascii_lowercase();
    !agent.is_empty()
        && !ROBOTS.iter().any(|robot| agent.contains(robot))
        && header("sec-fetch-dest").is_none_or(|dest| dest == "document")
        && header("sec-purpose").is_none_or(|purpose| !purpose.contains("prefetch"))
}

fn is_page(response: &Response) -> bool {
    response.status() == StatusCode::OK
        && response
            .headers()
            .get(CONTENT_TYPE)
            .is_some_and(|kind| kind.as_bytes().starts_with(b"text/html"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::Root;

    const FIREFOX: &[u8] = b"Mozilla/5.0 Firefox/140.0";

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn a_visitor_counts_once_a_day_and_every_view_counts() {
        let root = Root::temporary().unwrap();
        let visits = Visits::open(root.path()).unwrap();
        let (ana, ben) = ("203.0.113.7".parse().unwrap(), "203.0.113.8".parse().unwrap());
        let (first, second) = (day("2026-12-20"), day("2026-12-21"));
        visits.count(first, ana, FIREFOX);
        visits.count(first, ana, FIREFOX);
        visits.count(first, ana, b"Mozilla/5.0 Chrome/150.0");
        visits.count(first, ben, FIREFOX);
        visits.count(second, ana, FIREFOX);
        visits.save().unwrap();
        let days = read(root.path()).unwrap();
        assert_eq!(days[&first], Day { views: 4, visitors: 3 });
        assert_eq!(days[&second], Day { views: 1, visitors: 1 });
        let report = report(&days);
        assert!(report.contains("2026-12-20          4          3\n"), "{report}");
        assert!(report.contains("sum                 5          4\n"), "{report}");
    }

    #[test]
    fn the_numbers_go_on_after_a_restart_and_the_file_holds_nothing_else() {
        let root = Root::temporary().unwrap();
        let today = day("2026-12-20");
        for _ in 0..2 {
            let visits = Visits::open(root.path()).unwrap();
            visits.count(today, "203.0.113.7".parse().unwrap(), FIREFOX);
            visits.save().unwrap();
        }
        assert_eq!(fs::read_to_string(root.path().join(FILE)).unwrap(), "2026-12-20 2 2\n");
    }

    #[test]
    fn a_damaged_file_is_an_error_and_stays() {
        let root = Root::temporary().unwrap();
        let file = root.path().join(FILE);
        for damaged in ["2026-12-20 1\n", "2026-12-20 1 1 1\n", "today 1 1\n"] {
            fs::write(&file, damaged).unwrap();
            assert_eq!(
                Visits::open(root.path()).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
            assert_eq!(fs::read_to_string(&file).unwrap(), damaged);
        }
    }

    #[test]
    fn the_hash_changes_with_the_salt() {
        let ana = "203.0.113.7".parse().unwrap();
        assert_eq!(hash(&[1; 32], ana, FIREFOX), hash(&[1; 32], ana, FIREFOX));
        assert_ne!(hash(&[1; 32], ana, FIREFOX), hash(&[2; 32], ana, FIREFOX));
    }
}
