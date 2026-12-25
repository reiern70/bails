//! The progress of the users the JSON and Bean grids show, advanced on a timer and pushed to the sessions that show them, as in
//! Advanced Widgets' demo (#413): every tenth of a second a few of the users shown advance, and every three seconds
//! each session gets the keys of those of its users that changed, which its grids render again.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

use antilia_widgets::NotifyExt;
use antilia_widgets::table::RowsPush;
use bails::form::Level;
use bails::push::{Pusher, TopicOf};
use bails::{EventContext, PageContext, SessionKey};
use tokio::time::Instant;

use crate::frame::text;
use crate::users::UserRecords;

/// The topic of the grids' pushes.
pub const TOPIC: TopicOf<RowsPush> = TopicOf::new("grid-users");

/// How often users advance.
const TICK: Duration = Duration::from_millis(100);

/// How often the sessions get what changed.
pub const FLUSH: Duration = Duration::from_secs(3);

/// How many of the users shown advance at each tick.
const PER_TICK: usize = 3;

/// How long a session is remembered after its grid last showed its users.
const FORGOTTEN: Duration = Duration::from_secs(30);

/// The most sessions remembered at once.
const MOST_SESSIONS: usize = 1000;

static SIMULATOR: LazyLock<Mutex<Simulator>> = LazyLock::new(Mutex::default);

#[derive(Default)]
struct Simulator {
    sessions: HashMap<SessionKey, Watching>,
    changed: HashSet<u32>,
    /// Whether the timer runs.
    running: bool,
    seed: u64,
}

struct Watching {
    pusher: Pusher,
    users: Vec<u32>,
    seen: Instant,
}

impl Simulator {
    fn next(&mut self, below: usize) -> usize {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        usize::try_from(self.seed % below.max(1) as u64).unwrap_or_default()
    }

    fn advance(&mut self, records: &UserRecords) {
        let shown: Vec<u32> = self
            .sessions
            .values()
            .flat_map(|watching| watching.users.iter().copied())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        if shown.is_empty() {
            return;
        }
        for _ in 0..PER_TICK {
            let id = shown[self.next(shown.len())];
            let by = u8::try_from(1 + self.next(7)).unwrap_or(1);
            if records.advance(id, by) {
                self.changed.insert(id);
            }
        }
    }

    /// Sends each session the keys of its users that changed; forgets those not seen for a while.
    fn flush(&mut self, now: Instant) {
        let changed = std::mem::take(&mut self.changed);
        self.sessions
            .retain(|_, watching| now.duration_since(watching.seen) < FORGOTTEN);
        for (session, watching) in &self.sessions {
            let keys: Vec<u32> = watching
                .users
                .iter()
                .copied()
                .filter(|id| changed.contains(id))
                .collect();
            if !keys.is_empty() {
                watching
                    .pusher
                    .send(session.clone(), RowsPush::changed(keys).fire_of(TOPIC));
            }
        }
    }
}

fn locked() -> std::sync::MutexGuard<'static, Simulator> {
    SIMULATOR.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Remembers that the grid of the request's session shows `users`, which advance from now on, and starts the timer if it
/// does not run, on a thread of its own. A request without a session, or of an application that does not push, changes nothing.
pub fn shown(users: impl IntoIterator<Item = u32>, cx: &PageContext<'_>) {
    let (Some(session), Some(pusher)) = (cx.session_key(), cx.extension::<Pusher>()) else {
        return;
    };
    let now = Instant::now();
    let mut simulator = locked();
    if simulator.sessions.len() >= MOST_SESSIONS && !simulator.sessions.contains_key(&session) {
        return;
    }
    simulator.sessions.insert(
        session,
        Watching {
            pusher: pusher.clone(),
            users: users.into_iter().collect(),
            seen: now,
        },
    );
    if !simulator.running {
        simulator.running = true;
        if simulator.seed == 0 {
            simulator.seed = 0x9e37_79b9_7f4a_7c15;
        }
        // A thread of its own, which outlives the runtime of the request that started it.
        let started = std::thread::Builder::new().name("grid-progress".into()).spawn(|| {
            match tokio::runtime::Builder::new_current_thread().enable_time().build() {
                Ok(runtime) => runtime.block_on(run()),
                Err(_) => locked().running = false,
            }
        });
        if started.is_err() {
            simulator.running = false;
        }
    }
}

/// Pushes to the request's page the rows of `users` in reverse order, and tells so; without an open socket it warns.
pub fn push_reversed(users: impl DoubleEndedIterator<Item = u32>, cx: &mut EventContext<'_>) {
    cx.keep_page();
    if !cx.has_open_socket() {
        cx.notify(Level::Warning, text("grid-no-connection"));
        return;
    }
    cx.push(cx.page_key(), RowsPush::order(users.rev()).fire_of(TOPIC));
    cx.notify(Level::Info, text("grid-pushed"));
}

/// Advances and flushes while some session shows users.
async fn run() {
    let records = UserRecords::shared();
    let mut ticks = tokio::time::interval(TICK);
    let mut flushed = Instant::now();
    loop {
        ticks.tick().await;
        let now = Instant::now();
        let mut simulator = locked();
        simulator.advance(&records);
        if now.duration_since(flushed) >= FLUSH {
            flushed = now;
            simulator.flush(now);
            if simulator.sessions.is_empty() {
                simulator.running = false;
                return;
            }
        }
    }
}
