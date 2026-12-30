//! Which pages have a connection for pushes open to this server (#1596), and what tells the application's connection
//! listeners of them: [the connections](crate::lifecycle#connections).

use std::collections::hash_map::Entry;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::Waker;
use std::time::Duration;

use super::panics;
use crate::clock::Instant;
use crate::lifecycle::{ConnectionEnd, ConnectionListener, Named, PageConnection};
use crate::push::{PageKey, Topic};

/// How long a page the browser said it left may take to connect again (#1881), at most the application's grace: a reload
/// takes that long, and the page a user goes to next should not count beside it for longer.
const LEFT_GRACE: Duration = Duration::from_secs(2);

/// The most pages waited for at once: past it, the one that has waited longest is told gone before its time.
const MAX_AWAY: usize = 10_000;

/// The pages connected to this server, as its connection listeners hear them. Without a listener it keeps nothing.
///
/// The hub changes it under its own lock, so the changes come in the order of the connections, and tells the listeners
/// with [`tell`](Self::tell) once it let go of the lock, as a listener may push.
#[derive(Default)]
pub(crate) struct Connections {
    listeners: Vec<Named<dyn ConnectionListener>>,
    forward: bool,
    grace: Duration,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    pages: HashMap<PageKey, Connected>,
    /// The pages whose last connection broke, the first whose time is up first; one that came back since, or left again,
    /// stays until its time, and is known by its number.
    away: VecDeque<Away>,
    /// The number of the last page that went away.
    departures: u64,
    /// What the listeners were not told yet, in order.
    untold: VecDeque<Change>,
    /// Whether a caller tells the listeners now: it also tells what is added meanwhile.
    telling: bool,
    stopped: bool,
    /// What waits for the next page to go away, or for its time.
    waker: Option<Waker>,
}

struct Connected {
    about: PageConnection,
    /// The hub's ids of its connections: two for a while, when it connects again before the server finds the first
    /// broken.
    ids: Vec<u64>,
    /// The number it went away with, while it has no connection.
    away: Option<u64>,
    /// Whether the browser said it left the page (#1881), and its connection is not closed yet.
    leaving: bool,
}

struct Away {
    departure: u64,
    until: Instant,
    page: PageKey,
}

enum Change {
    Opened(PageConnection),
    Topics(PageConnection, Arc<[Topic]>),
    Ended(PageConnection, ConnectionEnd),
}

impl Connections {
    pub(crate) fn new(listeners: Vec<Named<dyn ConnectionListener>>, forward: bool, grace: Duration) -> Self {
        Self {
            listeners,
            forward,
            grace,
            state: Mutex::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether a listener hears the connections.
    pub(crate) fn heard(&self) -> bool {
        !self.listeners.is_empty()
    }

    /// Gives `about`, a new connection of a page heard already, the time the page first connected at.
    pub(crate) fn keep_since(&self, about: &mut PageConnection) {
        if let Some(connected) = self.lock().pages.get(about.page_key()) {
            about.keep_since(&connected.about);
        }
    }

    /// The hub took the connection `id`, of the page `about`.
    pub(crate) fn opened(&self, id: u64, about: &PageConnection) {
        if !self.heard() {
            return;
        }
        let mut state = self.lock();
        let state = &mut *state;
        if state.stopped {
            return;
        }
        match state.pages.entry(about.page_key().clone()) {
            Entry::Vacant(free) => {
                free.insert(Connected {
                    about: about.clone(),
                    ids: vec![id],
                    away: None,
                    leaving: false,
                });
                state.untold.push_back(Change::Opened(about.clone()));
            }
            Entry::Occupied(mut page) => {
                let page = page.get_mut();
                page.ids.push(id);
                page.away = None;
                page.leaving = false;
                let before = std::mem::replace(&mut page.about, about.clone());
                if before.topics() != about.topics() {
                    let change = Change::Topics(about.clone(), before.shared_topics());
                    state.untold.push_back(change);
                }
            }
        }
    }

    /// The hub let go of the connection `id` of `page`: for good, as `end` says, or, with `None`, the page may come
    /// back.
    pub(crate) fn closed(&self, id: u64, page: &PageKey, end: Option<ConnectionEnd>) {
        if !self.heard() {
            return;
        }
        let mut state = self.lock();
        let state = &mut *state;
        let Some(connected) = state.pages.get_mut(page) else {
            return;
        };
        let Some(at) = connected.ids.iter().position(|own| *own == id) else {
            return;
        };
        connected.ids.swap_remove(at);
        if !connected.ids.is_empty() {
            return;
        }
        let end = end.or(self.grace.is_zero().then_some(ConnectionEnd::Left));
        if let Some(end) = end {
            state.end(page, end);
            return;
        }
        let left = std::mem::take(&mut connected.leaving);
        state.go_away(page, if left { self.grace.min(LEFT_GRACE) } else { self.grace });
    }

    /// Whether the pages are asked to say when they are left (#1881): where a listener hears it sooner for it.
    pub(crate) fn asks_to_leave(&self) -> bool {
        self.heard() && self.grace > LEFT_GRACE
    }

    /// The browser said that it left `page` (#1881), before or after the server found its connection closed: it has less
    /// time to come back, as by a reload.
    pub(crate) fn left(&self, page: &PageKey) {
        if !self.asks_to_leave() {
            return;
        }
        let mut state = self.lock();
        let Some(connected) = state.pages.get_mut(page) else {
            return;
        };
        if connected.ids.is_empty() {
            state.go_away(page, LEFT_GRACE);
        } else {
            connected.leaving = true;
        }
    }

    /// The server refused `page` a new connection, as `end` says: gone, unless it has another.
    pub(crate) fn refused(&self, page: &PageKey, end: ConnectionEnd) {
        if !self.heard() {
            return;
        }
        let mut state = self.lock();
        if state.pages.get(page).is_some_and(|connected| connected.ids.is_empty()) {
            state.end(page, end);
        }
    }

    /// Ends the pages that did not come back by `now`, and gives how many.
    pub(crate) fn end_due(&self, now: Instant) -> usize {
        let mut state = self.lock();
        let mut ended = 0;
        while state.away.front().is_some_and(|away| away.until <= now) {
            ended += usize::from(state.end_first());
        }
        ended
    }

    /// When the first time of a page that is away is up; `waker` is woken once one goes away whose time is up sooner.
    pub(crate) fn next_due(&self, waker: &Waker) -> Option<Instant> {
        let mut state = self.lock();
        let next = state.away.front().map(|away| away.until);
        state.waker = Some(waker.clone());
        next
    }

    /// The application stops: every page ends, and none is heard any more.
    pub(crate) fn stop(&self) {
        let mut state = self.lock();
        let state = &mut *state;
        state.stopped = true;
        state.away.clear();
        for (_, connected) in state.pages.drain() {
            let change = Change::Ended(connected.about, ConnectionEnd::Stopped);
            state.untold.push_back(change);
        }
    }

    /// Tells the listeners what they were not told yet, in order, one caller at a time. The hub's lock is not held.
    pub(crate) fn tell(&self) {
        if !self.heard() {
            return;
        }
        let mut state = self.lock();
        if state.telling {
            return;
        }
        state.telling = true;
        while let Some(change) = state.untold.pop_front() {
            drop(state);
            for named in &self.listeners {
                let told = panics::catch_now(
                    || match &change {
                        Change::Opened(page) => named.listener.opened(page),
                        Change::Topics(page, before) => named.listener.topics_changed(page, before),
                        Change::Ended(page, end) => named.listener.ended(page, *end),
                    },
                    self.forward,
                );
                if let Err(panic) = told {
                    tracing::error!(listener = named.name, "a connection listener {panic}");
                }
            }
            state = self.lock();
        }
        state.telling = false;
    }
}

impl Drop for Connections {
    /// Wakes what waits for a page to go away, which finds the application gone.
    fn drop(&mut self) {
        if let Some(waker) = self.lock().waker.take() {
            waker.wake();
        }
    }
}

impl State {
    /// `page` has no connection: it ends unless it comes back within `grace`.
    fn go_away(&mut self, page: &PageKey, grace: Duration) {
        let Some(connected) = self.pages.get_mut(page) else {
            return;
        };
        self.departures += 1;
        connected.away = Some(self.departures);
        let until = Instant::now() + grace;
        let place = self.away.partition_point(|away| away.until <= until);
        let away = Away {
            departure: self.departures,
            until,
            page: page.clone(),
        };
        self.away.insert(place, away);
        if self.away.len() > MAX_AWAY {
            self.end_first();
        }
        if place == 0
            && let Some(waker) = self.waker.take()
        {
            waker.wake();
        }
    }

    fn end(&mut self, page: &PageKey, end: ConnectionEnd) {
        if let Some(connected) = self.pages.remove(page) {
            self.untold.push_back(Change::Ended(connected.about, end));
        }
    }

    /// Ends the page whose time is up first; `false` when it came back since.
    fn end_first(&mut self) -> bool {
        let Some(away) = self.away.pop_front() else {
            return false;
        };
        let gone = self
            .pages
            .get(&away.page)
            .is_some_and(|connected| connected.away == Some(away.departure));
        if gone {
            self.end(&away.page, ConnectionEnd::Left);
        }
        gone
    }
}
