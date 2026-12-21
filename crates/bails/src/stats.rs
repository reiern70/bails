//! What the application's requests take, counted on this server (#184), as Wicket's request logger and its
//! `RequestLoggerSettings`: the sessions it started that live, the requests of each second of the last minute, how
//! long each route's requests took on average and at most, the slowest requests, and the largest states of the pages.
//!
//! ```
//! use bails::stats::RequestStats;
//! use bails::App;
//!
//! let stats = RequestStats::new();
//! let app = App::builder().request_stats(stats.clone()).build();
//!
//! let snapshot = app.request_stats().expect("the application counts its requests");
//! assert_eq!(snapshot.requests(), 0);
//! assert_eq!(stats.snapshot().live_sessions(), 0);
//! ```
//!
//! The statistics name what a request was for as Bails resolved it, a page's or a resource's route as it is mounted
//! (`/customers/{id}`), and its kind, never the request's URL, its query, its session's id, its tokens or anything of
//! its state: what a request listener sees ([`Resolved`]). Their memory is bounded: one entry per route and kind, 60
//! counters for the last minute, and ten slowest requests and ten largest states. Reading them takes a copy, a
//! [`StatsSnapshot`], under a lock held for no longer than the copy, never across an `.await`.
//!
//! They are made of a [request listener](crate::lifecycle::RequestListener) and a
//! [session listener](crate::lifecycle::SessionListener) of Bails' own, which [`AppBuilder::request_stats`] adds
//! after the application's, so the server's adapter sweeps the sessions that ended on their own (see
//! [`App::sweep_sessions`]), and the sizes of the versions of the pages' states as they are written.
//!
//! [`AppBuilder::request_stats`]: crate::AppBuilder::request_stats
//! [`App::sweep_sessions`]: crate::App::sweep_sessions

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use crate::clock::Instant;

use http::StatusCode;

use crate::BoxFuture;
use crate::lifecycle::{RequestEnd, RequestInfo, RequestListener, Resolved, SessionEnd, SessionEvent, SessionListener};

/// How many seconds of requests the statistics keep: the last minute.
pub const SECONDS: usize = 60;

/// How many of the slowest requests, and of the largest states, the statistics keep.
pub const TOP: usize = 10;

/// What a request was for, as the statistics count it: [`Resolved`] without the names of its component, its event or
/// its resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum RequestKind {
    /// A visit to a page, or a version of its state shown again.
    Page,
    /// An event sent to a page's component.
    Event,
    /// A component's resource.
    ComponentResource,
    /// A mounted resource.
    Resource,
    /// A download's one-time URL.
    Download,
    /// One of Bails' assets.
    Asset,
    /// The error page of a failed Ajax request (#1138).
    AjaxError,
    /// How much of an upload the server read (#1347).
    UploadStatus,
    /// A page's stream of pushes.
    Push,
    /// A page's socket.
    Socket,
    /// The cookies a socket's answer set.
    SocketCookies,
    /// A page's check of how long its session has left.
    SessionCheck,
    /// A report of the Content Security Policy.
    CspReport,
    /// A path nothing is mounted at, which the application's fallback was asked to answer (#184); its path is not
    /// kept.
    Fallback,
    /// Nothing is mounted at the request's path.
    NotFound,
}

impl RequestKind {
    /// The kind of `resolved`, and its route, for those of a page or a resource.
    fn of(resolved: &Resolved) -> (Self, Option<Arc<str>>) {
        match resolved {
            Resolved::Page { route, .. } => (Self::Page, Some(Arc::clone(route))),
            Resolved::Event { route, .. } => (Self::Event, Some(Arc::clone(route))),
            Resolved::ComponentResource { route, .. } => (Self::ComponentResource, Some(Arc::clone(route))),
            Resolved::Resource { route, .. } => (Self::Resource, Some(Arc::clone(route))),
            Resolved::Download => (Self::Download, None),
            Resolved::Asset => (Self::Asset, None),
            Resolved::AjaxError => (Self::AjaxError, None),
            Resolved::UploadStatus => (Self::UploadStatus, None),
            Resolved::Push => (Self::Push, None),
            Resolved::Socket => (Self::Socket, None),
            Resolved::SocketCookies => (Self::SocketCookies, None),
            Resolved::SessionCheck => (Self::SessionCheck, None),
            Resolved::CspReport => (Self::CspReport, None),
            Resolved::Fallback => (Self::Fallback, None),
            Resolved::NotFound => (Self::NotFound, None),
        }
    }
}

/// The statistics of an application's requests, which [`AppBuilder::request_stats`](crate::AppBuilder::request_stats)
/// gives it to count. A clone counts into the same statistics, so an application's page or resource may read them, as
/// [`App::request_stats`](crate::App::request_stats) does.
#[derive(Clone, Default)]
pub struct RequestStats {
    counted: Arc<Mutex<Counted>>,
}

impl std::fmt::Debug for RequestStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RequestStats")
            .field("requests", &self.lock().requests)
            .finish_non_exhaustive()
    }
}

impl RequestStats {
    /// Statistics that have counted nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// A copy of the statistics as they are now.
    pub fn snapshot(&self) -> StatsSnapshot {
        self.snapshot_at(Instant::now(), crate::clock::system_now())
    }

    fn snapshot_at(&self, now: Instant, wall: SystemTime) -> StatsSnapshot {
        self.lock().snapshot(now, wall)
    }

    /// Counts a request that `resolved`, answered with `status` after `duration`, now.
    pub(crate) fn request(&self, resolved: &Resolved, status: StatusCode, duration: Duration) {
        self.request_at(resolved, status, duration, Instant::now(), crate::clock::system_now());
    }

    fn request_at(&self, resolved: &Resolved, status: StatusCode, duration: Duration, now: Instant, wall: SystemTime) {
        let (kind, route) = RequestKind::of(resolved);
        self.lock().request(kind, route, status, duration, now, wall);
    }

    /// Counts a version of the state of the page of `route` written in `bytes`.
    pub(crate) fn state(&self, route: &Arc<str>, bytes: usize) {
        self.lock().state(route, bytes, crate::clock::system_now());
    }

    fn lock(&self) -> MutexGuard<'_, Counted> {
        // Each change is whole before anything can panic, so a poisoned lock still holds whole statistics.
        self.counted.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The listeners that count, for the application.
    pub(crate) fn listeners(&self) -> (Counting, Counting) {
        (Counting(self.clone()), Counting(self.clone()))
    }
}

/// The request and session listener that counts into statistics.
pub(crate) struct Counting(RequestStats);

impl RequestListener for Counting {
    fn ended<'a>(&'a self, request: &'a RequestInfo<'_>, end: &'a RequestEnd) -> BoxFuture<'a, ()> {
        self.0.request(request.resolved(), end.status(), end.duration());
        Box::pin(std::future::ready(()))
    }
}

impl SessionListener for Counting {
    fn created(&self, _session: &SessionEvent<'_>) {
        self.0.lock().created += 1;
    }

    fn ended(&self, _session: &SessionEvent<'_>, _end: SessionEnd) {
        self.0.lock().ended += 1;
    }
}

/// What the statistics counted.
struct Counted {
    /// When the first request came, which the seconds are counted from.
    start: Option<Instant>,
    requests: u64,
    /// The requests of each of the last [`SECONDS`] seconds: the second, counted from `start`, and its requests.
    seconds: [(u64, u32); SECONDS],
    routes: HashMap<(RequestKind, Option<Arc<str>>), Route>,
    /// The slowest requests, the slowest first.
    slowest: Vec<SlowRequest>,
    /// The largest states, one for each route, the largest first.
    largest: Vec<LargeState>,
    created: u64,
    ended: u64,
}

impl Default for Counted {
    fn default() -> Self {
        Self {
            start: None,
            requests: 0,
            seconds: [(0, 0); SECONDS],
            routes: HashMap::new(),
            slowest: Vec::with_capacity(TOP),
            largest: Vec::with_capacity(TOP),
            created: 0,
            ended: 0,
        }
    }
}

/// What the statistics counted of a route's requests of a kind.
#[derive(Default)]
struct Route {
    count: u64,
    total: Duration,
    slowest: Duration,
    server_errors: u64,
}

impl Counted {
    fn request(
        &mut self,
        kind: RequestKind,
        route: Option<Arc<str>>,
        status: StatusCode,
        duration: Duration,
        now: Instant,
        wall: SystemTime,
    ) {
        self.requests += 1;
        let start = *self.start.get_or_insert(now);
        let second = now.saturating_duration_since(start).as_secs();
        let slot = &mut self.seconds[(second % SECONDS as u64) as usize];
        if slot.0 != second || slot.1 == 0 {
            *slot = (second, 0);
        }
        slot.1 = slot.1.saturating_add(1);
        let counted = self.routes.entry((kind, route.clone())).or_default();
        counted.count += 1;
        counted.total = counted.total.saturating_add(duration);
        counted.slowest = counted.slowest.max(duration);
        if status.is_server_error() {
            counted.server_errors += 1;
        }
        if self.slowest.len() < TOP || self.slowest.last().is_some_and(|last| duration > last.duration) {
            let at = self.slowest.partition_point(|other| other.duration >= duration);
            self.slowest.insert(
                at,
                SlowRequest {
                    kind,
                    route,
                    status,
                    duration,
                    at: wall,
                },
            );
            self.slowest.truncate(TOP);
        }
    }

    fn state(&mut self, route: &Arc<str>, bytes: usize, wall: SystemTime) {
        if let Some(at) = self.largest.iter().position(|state| &state.route == route) {
            if self.largest[at].bytes >= bytes {
                return;
            }
            self.largest.remove(at);
        } else if self.largest.len() >= TOP && self.largest.last().is_some_and(|last| last.bytes >= bytes) {
            return;
        }
        let at = self.largest.partition_point(|other| other.bytes >= bytes);
        self.largest.insert(
            at,
            LargeState {
                route: Arc::clone(route),
                bytes,
                at: wall,
            },
        );
        self.largest.truncate(TOP);
    }

    fn snapshot(&self, now: Instant, wall: SystemTime) -> StatsSnapshot {
        let mut per_second = [0; SECONDS];
        if let Some(start) = self.start {
            let current = now.saturating_duration_since(start).as_secs();
            for (back, count) in per_second.iter_mut().rev().enumerate() {
                let Some(second) = current.checked_sub(back as u64) else {
                    break;
                };
                let (counted, requests) = self.seconds[(second % SECONDS as u64) as usize];
                if counted == second {
                    *count = requests;
                }
            }
        }
        let mut routes: Vec<RouteStats> = self
            .routes
            .iter()
            .map(|((kind, route), counted)| RouteStats {
                kind: *kind,
                route: route.clone(),
                count: counted.count,
                average: counted.total / u32::try_from(counted.count).unwrap_or(u32::MAX).max(1),
                slowest: counted.slowest,
                server_errors: counted.server_errors,
            })
            .collect();
        routes.sort_by(|a, b| (a.kind, &a.route).cmp(&(b.kind, &b.route)));
        StatsSnapshot {
            taken: wall,
            requests: self.requests,
            per_second,
            routes,
            slowest: self.slowest.clone(),
            largest_states: self.largest.clone(),
            live_sessions: self.created.saturating_sub(self.ended),
        }
    }
}

/// A copy of the statistics of an application's requests, as they were when it was taken.
#[derive(Clone, Debug)]
pub struct StatsSnapshot {
    taken: SystemTime,
    requests: u64,
    per_second: [u32; SECONDS],
    routes: Vec<RouteStats>,
    slowest: Vec<SlowRequest>,
    largest_states: Vec<LargeState>,
    live_sessions: u64,
}

impl StatsSnapshot {
    /// When it was taken.
    pub fn taken(&self) -> SystemTime {
        self.taken
    }

    /// How many requests this server answered since the statistics started counting.
    pub fn requests(&self) -> u64 {
        self.requests
    }

    /// The requests of each of the last [`SECONDS`] seconds, the oldest first, the current second last.
    pub fn per_second(&self) -> &[u32; SECONDS] {
        &self.per_second
    }

    /// How many requests came each second, on average, over the last [`SECONDS`] seconds.
    pub fn requests_per_second(&self) -> f64 {
        f64::from(self.per_second.iter().sum::<u32>()) / SECONDS as f64
    }

    /// What each route's requests of each kind took, by kind and route.
    pub fn routes(&self) -> &[RouteStats] {
        &self.routes
    }

    /// The [`TOP`] slowest requests, the slowest first.
    pub fn slowest(&self) -> &[SlowRequest] {
        &self.slowest
    }

    /// The [`TOP`] largest versions of the pages' states as their store keeps them, each page's route once, the
    /// largest first.
    pub fn largest_states(&self) -> &[LargeState] {
        &self.largest_states
    }

    /// The sessions this server started and has not heard end, by a logout or on their own: an estimate, as Wicket's
    /// live sessions. With several servers sharing a session store, each counts those it started, and a sweep on one
    /// server may hear the end of a session another started; the count never goes below 0.
    pub fn live_sessions(&self) -> u64 {
        self.live_sessions
    }
}

/// What a route's requests of a kind took.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteStats {
    kind: RequestKind,
    route: Option<Arc<str>>,
    count: u64,
    average: Duration,
    slowest: Duration,
    server_errors: u64,
}

impl RouteStats {
    /// The requests' kind.
    pub fn kind(&self) -> RequestKind {
        self.kind
    }

    /// The route of the page or resource, as it is mounted: `/customers/{id}`; `None` for the kinds without one.
    pub fn route(&self) -> Option<&str> {
        self.route.as_deref()
    }

    /// How many requests it counted.
    pub fn count(&self) -> u64 {
        self.count
    }

    /// How long they took on average.
    pub fn average(&self) -> Duration {
        self.average
    }

    /// How long the slowest took.
    pub fn slowest(&self) -> Duration {
        self.slowest
    }

    /// How many were answered with a status of 500 or more.
    pub fn server_errors(&self) -> u64 {
        self.server_errors
    }
}

/// One of the slowest requests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlowRequest {
    kind: RequestKind,
    route: Option<Arc<str>>,
    status: StatusCode,
    duration: Duration,
    at: SystemTime,
}

impl SlowRequest {
    /// Its kind.
    pub fn kind(&self) -> RequestKind {
        self.kind
    }

    /// The route of its page or resource, as it is mounted; `None` for the kinds without one.
    pub fn route(&self) -> Option<&str> {
        self.route.as_deref()
    }

    /// The status it was answered with.
    pub fn status(&self) -> StatusCode {
        self.status
    }

    /// How long it took.
    pub fn duration(&self) -> Duration {
        self.duration
    }

    /// When it was answered.
    pub fn at(&self) -> SystemTime {
        self.at
    }
}

/// One of the largest versions of the pages' states.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LargeState {
    route: Arc<str>,
    bytes: usize,
    at: SystemTime,
}

impl LargeState {
    /// The route of its page, as it is mounted.
    pub fn route(&self) -> &str {
        &self.route
    }

    /// Its size as the store keeps it: the page's state and its feedback, sealed.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// When it was written.
    pub fn at(&self) -> SystemTime {
        self.at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(route: &str) -> Resolved {
        Resolved::Page {
            page: "Page",
            route: Arc::from(route),
        }
    }

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn each_route_and_kind_has_its_count_average_and_slowest() {
        let stats = RequestStats::new();
        let (start, wall) = (Instant::now(), crate::clock::system_now());

        stats.request_at(&page("/a/{id}"), StatusCode::OK, 10 * MS, start, wall);
        stats.request_at(
            &page("/a/{id}"),
            StatusCode::INTERNAL_SERVER_ERROR,
            30 * MS,
            start,
            wall,
        );
        stats.request_at(&Resolved::Asset, StatusCode::OK, MS, start, wall);
        stats.request_at(&Resolved::NotFound, StatusCode::NOT_FOUND, 2 * MS, start, wall);

        let snapshot = stats.snapshot_at(start, wall);
        assert_eq!(snapshot.requests(), 4);
        let routes: Vec<_> = snapshot
            .routes()
            .iter()
            .map(|route| {
                (
                    route.kind(),
                    route.route(),
                    route.count(),
                    route.average(),
                    route.slowest(),
                    route.server_errors(),
                )
            })
            .collect();
        assert_eq!(
            routes,
            [
                (RequestKind::Page, Some("/a/{id}"), 2, 20 * MS, 30 * MS, 1),
                (RequestKind::Asset, None, 1, MS, MS, 0),
                (RequestKind::NotFound, None, 1, 2 * MS, 2 * MS, 0),
            ]
        );
    }

    #[test]
    fn the_seconds_of_the_last_minute_are_counted_and_the_older_forgotten() {
        let stats = RequestStats::new();
        let (start, wall) = (Instant::now(), crate::clock::system_now());
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        for second in [0, 0, 0, 1, 59, 60, 60] {
            stats.request_at(&Resolved::Asset, StatusCode::OK, MS, at(second), wall);
        }

        let snapshot = stats.snapshot_at(at(60), wall);

        // Second 0 is out of the last minute, and second 60 took its slot.
        let per_second = snapshot.per_second();
        assert_eq!(per_second[SECONDS - 1], 2, "second 60");
        assert_eq!(per_second[SECONDS - 2], 1, "second 59");
        assert_eq!(per_second[0], 1, "second 1");
        assert_eq!(per_second.iter().sum::<u32>(), 4);
        assert!((snapshot.requests_per_second() - 4.0 / 60.0).abs() < 1e-9);
        assert_eq!(snapshot.requests(), 7);

        // Two minutes later, nothing of the last minute.
        assert_eq!(stats.snapshot_at(at(180), wall).per_second(), &[0; SECONDS]);
    }

    #[test]
    fn the_ten_slowest_requests_are_kept_the_slowest_first() {
        let stats = RequestStats::new();
        let (now, wall) = (Instant::now(), crate::clock::system_now());
        for millis in [5, 50, 1, 40, 30, 20, 10, 60, 70, 80, 90, 100, 2] {
            stats.request_at(&page("/p"), StatusCode::OK, millis * MS, now, wall);
        }

        let slowest: Vec<u128> = stats
            .snapshot_at(now, wall)
            .slowest()
            .iter()
            .map(|request| request.duration().as_millis())
            .collect();

        assert_eq!(slowest, [100, 90, 80, 70, 60, 50, 40, 30, 20, 10]);
    }

    #[test]
    fn the_ten_largest_states_are_kept_once_for_each_route() {
        let stats = RequestStats::new();
        let route = |n: usize| Arc::<str>::from(format!("/p{n}"));
        for n in 0..12 {
            stats.state(&route(n), 100 + n);
        }
        stats.state(&route(11), 50);
        stats.state(&route(3), 500);

        let largest: Vec<(String, usize)> = stats
            .snapshot()
            .largest_states()
            .iter()
            .map(|state| (state.route().to_owned(), state.bytes()))
            .collect();

        assert_eq!(largest.len(), TOP);
        assert_eq!(largest[0], ("/p3".to_owned(), 500));
        assert_eq!(largest[1], ("/p11".to_owned(), 111));
        assert_eq!(largest.last().unwrap(), &("/p2".to_owned(), 102));
        assert!(!largest.iter().any(|(route, _)| route == "/p0" || route == "/p1"));
    }

    #[test]
    fn the_live_sessions_never_go_below_none() {
        let stats = RequestStats::new();
        let mut counted = stats.lock();
        counted.created = 2;
        counted.ended = 3;
        drop(counted);

        assert_eq!(stats.snapshot().live_sessions(), 0);
    }
}
