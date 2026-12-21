//! What the application's listeners heard (#181): a [`Journal`] is all of them at once, a request, page, component,
//! session and application listener, which counts what it hears, keeps the last requests' summaries, and gives each
//! request a [`Trace`] of what was heard of it, in order.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bails::lifecycle::{
    ApplicationListener, ComponentInfo, ComponentListener, ComponentTag, EventInfo, FailureInfo, Outcome, PageInfo,
    PageListener, PageStart, Rendered, RequestBegun, RequestEnd, RequestInfo, RequestListener, Resolved, SessionEnd,
    SessionEvent, SessionListener,
};
use bails::{App, BoxFuture, Error, Mode, Result, SessionKey, current};

/// How many requests' summaries the journal keeps: the last ones, the newest first.
pub const KEPT: usize = 8;

/// The last segment of the path of the link whose events the journal refuses, as a rule of the application would: a
/// tenant's, or a role's.
pub const REFUSED: &str = "refused";

/// What the application's listeners heard: one value, which the application adds as each of its listeners and puts
/// into every request's extensions, where the page reads it. Clones share it.
#[derive(Clone, Default)]
pub struct Journal(Arc<Inner>);

#[derive(Default)]
struct Inner {
    /// Whether each request's summary, and the application's start and stop, are printed: the log of `main.rs`.
    print: bool,
    counts: Mutex<Counts>,
    requests: Mutex<VecDeque<Summary>>,
}

/// What the journal counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Whether the application started.
    pub started: bool,
    /// Whether the application stopped.
    pub stopped: bool,
    /// The requests answered since it started.
    pub answered: u64,
    /// The sessions.
    pub sessions: Sessions,
    /// The pages.
    pub pages: Pages,
}

/// What the journal counted of the sessions. A session is kept, and so heard of, once it holds something: a user
/// signed in, a language chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sessions {
    /// The sessions created.
    pub created: u64,
    /// The sessions given a new id, at a sign-in.
    pub renewed: u64,
    /// The times a session's language changed.
    pub languages: u64,
    /// The sessions ended by a sign-out.
    pub logouts: u64,
    /// The sessions that ended otherwise: their time ran out, the store let them go, or their record no longer reads.
    pub otherwise: u64,
}

impl Sessions {
    /// The sessions that ended.
    pub fn ended(&self) -> u64 {
        self.logouts + self.otherwise
    }

    /// The sessions kept now: those created that did not end.
    pub fn live(&self) -> u64 {
        self.created.saturating_sub(self.ended())
    }
}

/// What the journal counted of the pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pages {
    /// The pages made, by fresh visits.
    pub made: u64,
    /// The stored versions shown again, by a reload, the back button or the redirect after an event.
    pub shown_again: u64,
    /// The events handled.
    pub events: u64,
    /// The events handled that changed their page's state.
    pub changed: u64,
    /// The events refused.
    pub refused: u64,
    /// The versions saved.
    pub saved: u64,
    /// The requests for a version that was gone.
    pub expired: u64,
}

/// A request's summary, once it was answered.
#[derive(Clone, Debug)]
pub struct Summary {
    /// Its method: `GET`.
    pub method: String,
    /// What it was for.
    pub resolved: Resolved,
    /// Its answer's status: `200`.
    pub status: u16,
    /// Whether what it did was kept.
    pub outcome: Outcome,
    /// How long it took.
    pub duration: Duration,
    /// How many components it rendered.
    pub components: usize,
}

impl Summary {
    /// The line the log prints for it, in English: `GET the page LifecyclePage at /: 200, kept, in 840 µs, 41
    /// components rendered`.
    pub fn line(&self) -> String {
        format!(
            "{} {}: {}, {}, in {} µs, {} components rendered",
            self.method,
            describe(&self.resolved),
            self.status,
            outcome_key(self.outcome).trim_start_matches("outcome-"),
            self.duration.as_micros(),
            self.components
        )
    }
}

/// What was heard of one request, in order: the request listener puts it into the request's extensions as it begins,
/// and every listener that hears of the request adds to it. Clones share it.
#[derive(Clone, Default)]
pub struct Trace(Arc<Mutex<Traced>>);

#[derive(Default)]
struct Traced {
    heard: Vec<Heard>,
    components: usize,
}

impl Trace {
    fn push(&self, heard: Heard) {
        lock(&self.0).heard.push(heard);
    }

    /// What was heard of the request so far, in order.
    pub fn heard(&self) -> Vec<Heard> {
        lock(&self.0).heard.clone()
    }

    /// How many components the request rendered so far.
    pub fn components(&self) -> usize {
        lock(&self.0).components
    }
}

/// One thing heard of a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    /// The request began, before Bails read it.
    Begun,
    /// Bails knows what the request is for.
    Resolved(Resolved),
    /// A fresh visit is about to make a page.
    Making {
        /// The page's type, without its module.
        page: &'static str,
    },
    /// A fresh visit made a page.
    Made {
        /// The version it made.
        version: u32,
    },
    /// A stored version is about to be shown again.
    Reopening {
        /// The version.
        version: u32,
    },
    /// A stored version was opened, and its data loaded.
    Loaded {
        /// The version.
        version: u32,
    },
    /// An event is about to run its handler.
    Handling {
        /// The component's path.
        component: String,
        /// The event: `click`.
        event: String,
    },
    /// The journal refused an event, before its handler.
    Refused {
        /// The component's path.
        component: String,
    },
    /// An event's handler ran.
    Handled {
        /// Whether it changed the page's state.
        changed: bool,
    },
    /// A version was saved.
    Saved {
        /// The version.
        version: u32,
    },
    /// The page starts to render.
    RenderStarted(Rendered),
    /// The page rendered.
    RenderFinished(Rendered),
    /// The version asked for was gone.
    Expired,
    /// The request's work succeeded, and is about to be kept.
    Completing,
    /// The request failed.
    Failed {
        /// The status it is answered with.
        status: u16,
    },
}

impl Journal {
    /// A journal that also prints each request's summary, and the application's start and stop, as the log of
    /// `main.rs`.
    pub fn printing() -> Self {
        Self(Arc::new(Inner {
            print: true,
            ..Inner::default()
        }))
    }

    /// What it counted so far.
    pub fn counts(&self) -> Counts {
        *lock(&self.0.counts)
    }

    /// The summaries of the last [`KEPT`] requests answered, the newest first.
    pub fn requests(&self) -> Vec<Summary> {
        lock(&self.0.requests).iter().cloned().collect()
    }

    fn count(&self, count: impl FnOnce(&mut Counts)) {
        count(&mut lock(&self.0.counts));
    }

    fn print(&self, line: impl FnOnce() -> String) {
        if self.0.print {
            println!("{}", line());
        }
    }
}

impl RequestListener for Journal {
    fn begun<'a>(&'a self, request: &'a mut RequestBegun<'_>) -> BoxFuture<'a, Result<()>> {
        let trace = Trace::default();
        trace.push(Heard::Begun);
        request.insert_extension(trace);
        Box::pin(std::future::ready(Ok(())))
    }

    fn resolved(&self, request: &RequestInfo<'_>) -> Result<()> {
        if let Some(trace) = request.extension::<Trace>() {
            trace.push(Heard::Resolved(request.resolved().clone()));
        }
        Ok(())
    }

    fn completing<'a>(&'a self, request: &'a RequestInfo<'_>) -> BoxFuture<'a, Result<()>> {
        if let Some(trace) = request.extension::<Trace>() {
            trace.push(Heard::Completing);
        }
        Box::pin(std::future::ready(Ok(())))
    }

    fn failed(&self, request: &RequestInfo<'_>, failure: &FailureInfo<'_>) {
        if let Some(trace) = request.extension::<Trace>() {
            trace.push(Heard::Failed {
                status: failure.status().as_u16(),
            });
        }
    }

    fn ended<'a>(&'a self, request: &'a RequestInfo<'_>, end: &'a RequestEnd) -> BoxFuture<'a, ()> {
        let summary = Summary {
            method: request.method().to_string(),
            resolved: request.resolved().clone(),
            status: end.status().as_u16(),
            outcome: end.outcome(),
            duration: end.duration(),
            components: request.extension::<Trace>().map_or(0, Trace::components),
        };
        self.print(|| summary.line());
        self.count(|counts| counts.answered += 1);
        let mut requests = lock(&self.0.requests);
        requests.push_front(summary);
        requests.truncate(KEPT);
        Box::pin(std::future::ready(()))
    }
}

impl PageListener for Journal {
    fn making(&self, page: &PageStart<'_>) -> Result<()> {
        trace(
            page.extension(),
            Heard::Making {
                page: short(page.page()),
            },
        );
        Ok(())
    }

    fn made(&self, page: &PageInfo<'_>) {
        self.count(|counts| counts.pages.made += 1);
        let version = page.version();
        trace(page.extension(), Heard::Made { version });
    }

    fn reopening(&self, page: &PageInfo<'_>) -> Result<()> {
        self.count(|counts| counts.pages.shown_again += 1);
        let version = page.version();
        trace(page.extension(), Heard::Reopening { version });
        Ok(())
    }

    fn loaded(&self, page: &PageInfo<'_>) {
        let version = page.version();
        trace(page.extension(), Heard::Loaded { version });
    }

    fn handling(&self, page: &PageInfo<'_>, event: &EventInfo<'_>) -> Result<()> {
        let component = event.component().to_string();
        // The rule the journal enforces in one place, for every page: no event of a component named `refused` runs.
        if component.rsplit(':').next() == Some(REFUSED) {
            self.count(|counts| counts.pages.refused += 1);
            trace(page.extension(), Heard::Refused { component });
            return Err(Error::forbidden(
                "the journal refuses the events of a component named `refused`",
            ));
        }
        let event = event.name().to_owned();
        trace(page.extension(), Heard::Handling { component, event });
        Ok(())
    }

    fn event_handled(&self, page: &PageInfo<'_>, _event: &EventInfo<'_>, changed: bool) {
        self.count(|counts| {
            counts.pages.events += 1;
            counts.pages.changed += u64::from(changed);
        });
        trace(page.extension(), Heard::Handled { changed });
    }

    fn saved(&self, page: &PageInfo<'_>) {
        self.count(|counts| counts.pages.saved += 1);
        let version = page.version();
        trace(page.extension(), Heard::Saved { version });
    }

    fn render_started(&self, page: &PageInfo<'_>, rendered: Rendered) {
        trace(page.extension(), Heard::RenderStarted(rendered));
    }

    fn render_finished(&self, page: &PageInfo<'_>, rendered: Rendered) {
        trace(page.extension(), Heard::RenderFinished(rendered));
    }

    fn expired(&self, page: &PageStart<'_>) {
        self.count(|counts| counts.pages.expired += 1);
        trace(page.extension(), Heard::Expired);
    }
}

impl ComponentListener for Journal {
    fn render_started(&self, _component: &ComponentInfo<'_>) {
        // The request being rendered, which the component's listener reads without a context (#243).
        if let Some(trace) = current::extension::<Trace>() {
            lock(&trace.0).components += 1;
        }
    }

    fn tag(&self, component: &ComponentInfo<'_>, tag: &mut ComponentTag<'_>) {
        // An id for the tests of the browser in every component's element, in development only.
        if component.mode() == Mode::Development {
            tag.set("data-testid", &component.markup_id());
        }
    }
}

impl SessionListener for Journal {
    fn created(&self, _session: &SessionEvent<'_>) {
        self.count(|counts| counts.sessions.created += 1);
    }

    fn renewed(&self, _session: &SessionEvent<'_>, _previous: &SessionKey) {
        self.count(|counts| counts.sessions.renewed += 1);
    }

    fn language_changed(&self, _session: &SessionEvent<'_>) {
        self.count(|counts| counts.sessions.languages += 1);
    }

    fn ended(&self, _session: &SessionEvent<'_>, end: SessionEnd) {
        self.count(|counts| match end {
            SessionEnd::Logout => counts.sessions.logouts += 1,
            _ => counts.sessions.otherwise += 1,
        });
    }
}

impl ApplicationListener for Journal {
    fn started(&self, _app: &App) {
        self.count(|counts| counts.started = true);
        self.print(|| "The application started.".to_owned());
    }

    fn stopping<'a>(&'a self, _app: &'a App) -> BoxFuture<'a, Result<()>> {
        self.count(|counts| counts.stopped = true);
        let counts = self.counts();
        self.print(|| {
            format!(
                "The application stops, after {} requests; {} sessions are still kept.",
                counts.answered,
                counts.sessions.live()
            )
        });
        Box::pin(std::future::ready(Ok(())))
    }
}

/// Adds `heard` to `trace`, the request's, when it has one.
fn trace(trace: Option<&Trace>, heard: Heard) {
    if let Some(trace) = trace {
        trace.push(heard);
    }
}

/// The name of a type without its module: `LifecyclePage` for `lifecycle::LifecyclePage`.
pub fn short(name: &'static str) -> &'static str {
    name.rsplit("::").next().unwrap_or(name)
}

/// What a request was for, in English, for the log.
fn describe(resolved: &Resolved) -> String {
    match resolved {
        Resolved::Page { page, route } => format!("the page {} at {route}", short(page)),
        Resolved::Event {
            page, component, event, ..
        } => format!("the event {event} of {component} on {}", short(page)),
        Resolved::ComponentResource {
            page,
            component,
            resource,
            ..
        } => format!("the resource {resource} of {component} on {}", short(page)),
        Resolved::Resource { resource, route } => format!("the resource {} at {route}", short(resource)),
        Resolved::Asset => "one of Bails' assets".to_owned(),
        Resolved::NotFound => "nothing".to_owned(),
        other => format!("{other:?}"),
    }
}

/// The key of the text of `outcome`: `outcome-kept`.
pub fn outcome_key(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Kept => "outcome-kept",
        Outcome::Refused => "outcome-refused",
        Outcome::Failed => "outcome-failed",
        _ => "outcome-panicked",
    }
}

/// Locks `mutex`, whose values a panic cannot leave half changed: counts and lists.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
