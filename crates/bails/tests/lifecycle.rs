//! The application's request listeners (#181): what runs around each of its requests, in the order they were added,
//! with what Bails made of the request; a `begun` that gives the request values and refuses it, a `completing` that
//! commits the request's work before anything of it is written, and whose failure keeps nothing, so the render's next
//! event runs again (#176), failures mapped to answers of the application's own that keep nothing either, and the URLs
//! of the pages mapped before anything is signed onto them.

mod capture;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use bails::lifecycle::{
    FailureInfo, Mapped, MappedUrl, RequestBegun, RequestEnd, RequestInfo, RequestListener, Resolved,
};
use bails::push::TopicOf;
use bails::{
    Answer, App, AppBuilder, BoxFuture, Button, Component, ComponentExt, Error, ErrorKind, Form, Handle, Label, Link,
    Mode, Page, PageContext, Resource, ResourceContext, Result, template,
};
use bails_test::Tester;
use http::{HeaderName, StatusCode};
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();
const PUSHED: Handle = Handle::new();

const NEWS: TopicOf<()> = TopicOf::new("news");

/// What the listeners heard, in order.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<String>>>);

impl Seen {
    fn note(&self, line: String) {
        self.0.lock().unwrap().push(line);
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

/// How many times the counter's handler ran.
#[derive(Clone, Default)]
struct Runs(Arc<AtomicUsize>);

impl Runs {
    fn count(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

/// The tenant a listener's `begun` gives each request.
#[derive(Clone)]
struct Tenant(&'static str);

/// What the session keeps: how often a member's page was tried.
#[derive(Default, Serialize, Deserialize)]
struct Visit {
    tries: u32,
}

// The pages.

#[derive(Default, Serialize, Deserialize)]
struct Tally {
    tenant: Option<String>,
    count: u32,
    pushed: u32,
}

#[template("templates/lifecycle.html")]
struct CounterView;

struct CounterPage;

impl Page for CounterPage {
    type Params = ();
    type State = Tally;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Tally> {
        Ok(Tally {
            tenant: cx.extension::<Tenant>().map(|tenant| tenant.0.to_owned()),
            ..Tally::default()
        })
    }

    fn build(_state: &Tally) -> Box<dyn Component<Tally>> {
        Box::new(CounterView {
            tenant: Label::new(|tally: &Tally| tally.tenant.clone().unwrap_or_else(|| "-".to_owned())),
            count: Label::new(|tally: &Tally| tally.count).handle(COUNT),
            add: Link::new(|tally: &mut Tally, cx| {
                cx.extension::<Runs>()
                    .expect("the runs")
                    .0
                    .fetch_add(1, Ordering::SeqCst);
                tally.count += 1;
                cx.add(&COUNT);
            }),
            boom: Link::new(|_: &mut Tally, _cx| panic!("the handler panics")),
            refuse: Link::new(|_: &mut Tally, cx| cx.fail(Error::new(ErrorKind::Forbidden, "not yours"))),
            form: Form::new(counter_view::Form {
                save: Button::new(|tally: &mut Tally, cx| {
                    tally.count += 10;
                    cx.add(&COUNT);
                }),
            }),
            pushed: Label::new(|tally: &Tally| tally.pushed)
                .on_topic(NEWS, |tally: &mut Tally, cx, ()| {
                    tally.pushed += 1;
                    cx.add(&PUSHED);
                })
                .handle(PUSHED),
        })
    }
}

/// A page for members only: it counts the try in the session, and refuses.
struct SecretPage;

impl Page for SecretPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<()> {
        cx.session::<Visit>()?.tries += 1;
        Err(Error::new(ErrorKind::Forbidden, "only for members"))
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        unreachable!("the page refuses every visit")
    }
}

#[template("templates/lifecycle_login.html")]
struct LoginView;

/// Where a refused visit goes: it shows the tries the session kept.
struct LoginPage;

impl Page for LoginPage {
    type Params = ();
    type State = u32;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<u32> {
        Ok(cx.session::<Visit>()?.tries)
    }

    fn build(_state: &u32) -> Box<dyn Component<u32>> {
        Box::new(LoginView {
            tries: Label::new(|tries: &u32| *tries),
        })
    }
}

/// The sales of a year.
struct Report;

#[derive(Serialize, Deserialize)]
struct Year {
    year: u16,
}

impl Resource for Report {
    type Params = Year;

    async fn respond(params: Year, _cx: &ResourceContext<'_>) -> Result<Answer> {
        match params.year {
            0 => panic!("there was no year 0"),
            1 => Err(Error::new(ErrorKind::Forbidden, "the archive is closed")),
            year => Ok(Answer::text(year.to_string())),
        }
    }
}

// The listeners.

/// Notes each hook it hears as a line, under its name; the first gives each request its tenant.
struct Notes {
    name: &'static str,
    seen: Seen,
}

fn short(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

fn describe(resolved: &Resolved) -> String {
    match resolved {
        Resolved::Page { page, route } => format!("page {} {route}", short(page)),
        Resolved::Event {
            page,
            route,
            component,
            event,
        } => format!("event {} {route} {component}.{event}", short(page)),
        Resolved::ComponentResource {
            page,
            route,
            component,
            resource,
        } => format!("component resource {} {route} {component}.{resource}", short(page)),
        Resolved::Resource { resource, route } => format!("resource {} {route}", short(resource)),
        other => format!("{other:?}"),
    }
}

impl RequestListener for Notes {
    fn begun<'a>(&'a self, request: &'a mut RequestBegun<'_>) -> BoxFuture<'a, Result<()>> {
        self.seen.note(format!("{} begun", self.name));
        if self.name == "a" {
            request.insert_extension(Tenant("acme"));
        }
        Box::pin(async { Ok(()) })
    }

    fn resolved(&self, request: &RequestInfo<'_>) -> Result<()> {
        let socket = if request.over_socket() { " over the socket" } else { "" };
        self.seen.note(format!(
            "{} resolved {}{socket}",
            self.name,
            describe(request.resolved())
        ));
        Ok(())
    }

    fn completing<'a>(&'a self, _request: &'a RequestInfo<'_>) -> BoxFuture<'a, Result<()>> {
        self.seen.note(format!("{} completing", self.name));
        Box::pin(async { Ok(()) })
    }

    fn failed(&self, _request: &RequestInfo<'_>, failure: &FailureInfo<'_>) {
        self.seen.note(format!(
            "{} failed {} panic {} details {}",
            self.name,
            failure.status().as_u16(),
            failure.is_panic(),
            failure.details().is_some()
        ));
    }

    fn ended<'a>(&'a self, _request: &'a RequestInfo<'_>, end: &'a RequestEnd) -> BoxFuture<'a, ()> {
        self.seen.note(format!(
            "{} ended {} {:?}",
            self.name,
            end.status().as_u16(),
            end.outcome()
        ));
        Box::pin(async {})
    }
}

/// Refuses the requests that bring the header `x-blocked`, as they begin.
struct Gate;

impl RequestListener for Gate {
    fn begun<'a>(&'a self, request: &'a mut RequestBegun<'_>) -> BoxFuture<'a, Result<()>> {
        let blocked = request.header("x-blocked").is_some();
        Box::pin(async move {
            match blocked {
                true => Err(Error::new(ErrorKind::Forbidden, "blocked")),
                false => Ok(()),
            }
        })
    }
}

/// Refuses the requests that bring the header `x-closed` once they are resolved, their sessions open and their bodies
/// unread (#1469).
struct Closed;

impl RequestListener for Closed {
    fn resolved(&self, request: &RequestInfo<'_>) -> Result<()> {
        let session = bails::current::request().is_some_and(|current| current.session::<Visit>().is_ok());
        match request.header("x-closed") {
            Some(_) if session => Err(Error::new(ErrorKind::Forbidden, "closed")),
            Some(_) => Err(Error::new(ErrorKind::Internal, "no session to read")),
            None => Ok(()),
        }
    }
}

/// Commits each request's work, and fails the next commit once armed.
#[derive(Clone, Default)]
struct Commit(Arc<AtomicBool>);

impl Commit {
    fn fail_next(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl RequestListener for Commit {
    fn completing<'a>(&'a self, _request: &'a RequestInfo<'_>) -> BoxFuture<'a, Result<()>> {
        let failed = self.0.swap(false, Ordering::SeqCst);
        Box::pin(async move {
            match failed {
                true => Err(Error::new(ErrorKind::Internal, "the commit failed")),
                false => Ok(()),
            }
        })
    }
}

/// Sends a refused request to the login page, and answers a panic with `503`.
struct Mapper;

impl RequestListener for Mapper {
    fn map_failure(&self, request: &RequestInfo<'_>, failure: &FailureInfo<'_>) -> Option<Mapped> {
        if failure.is_panic() {
            return Some(Mapped::Answer(
                Answer::text("Sorry, try again soon").with_status(StatusCode::SERVICE_UNAVAILABLE),
            ));
        }
        match failure.kind() {
            ErrorKind::Forbidden => Some(Mapped::Redirect(request.url_of::<LoginPage>(&()).ok()?)),
            _ => None,
        }
    }
}

fn builder(seen: &Seen, runs: &Runs) -> AppBuilder {
    App::builder()
        .mount::<CounterPage>("/counter")
        .mount::<SecretPage>("/secret")
        .mount::<LoginPage>("/login")
        .mount_resource::<Report>("/reports/{year}")
        .session::<Visit>()
        .mode(Mode::Development)
        .extension(runs.clone())
        .request_listener(Notes {
            name: "a",
            seen: seen.clone(),
        })
}

#[tokio::test]
async fn the_listeners_hear_each_request_in_the_order_they_were_added() {
    let (seen, runs) = (Seen::default(), Runs::default());
    let app = builder(&seen, &runs)
        .request_listener(Notes {
            name: "b",
            seen: seen.clone(),
        })
        .build();
    let mut tester = Tester::new(app);

    tester.start::<CounterPage>(()).await;
    tester.assert_text("tenant", "acme");
    let both = |lines: &[&str]| -> Vec<String> {
        lines
            .iter()
            .flat_map(|line| [format!("a {line}"), format!("b {line}")])
            .collect()
    };
    assert_eq!(
        seen.take(),
        both(&[
            "begun",
            "resolved page CounterPage /counter",
            "completing",
            "ended 200 Kept"
        ])
    );

    tester.click("add").await;
    tester.assert_text("count", "1");
    assert_eq!(
        seen.take(),
        both(&[
            "begun",
            "resolved event CounterPage /counter add.click",
            "completing",
            "ended 200 Kept"
        ])
    );

    tester.fetch::<Report>(Year { year: 2026 }).await;
    assert_eq!(
        seen.take(),
        both(&[
            "begun",
            "resolved resource Report /reports/{year}",
            "completing",
            "ended 200 Kept"
        ])
    );

    tester.get("/nowhere").await;
    tester.assert_status(StatusCode::NOT_FOUND);
    assert_eq!(
        seen.take(),
        both(&[
            "begun",
            "resolved NotFound",
            "failed 404 panic false details true",
            "ended 404 Refused"
        ])
    );

    // One of Bails' own assets: nothing of it is written, nothing to commit.
    let fetched = tester.fetch_url(bails::ajax::client_url()).await;
    assert_eq!(fetched.status(), StatusCode::OK);
    assert_eq!(seen.take(), both(&["begun", "resolved Asset", "ended 200 Kept"]));
}

/// The spans entered on the thread, outermost first, by name: a subscriber of `tracing` that keeps no more.
#[derive(Default)]
struct Spans {
    names: Mutex<Vec<&'static str>>,
    entered: Mutex<Vec<u64>>,
}

impl Spans {
    fn entered(&self) -> Vec<&'static str> {
        let names = self.names.lock().unwrap();
        self.entered
            .lock()
            .unwrap()
            .iter()
            .map(|id| names[*id as usize - 1])
            .collect()
    }
}

impl tracing::Subscriber for Spans {
    fn enabled(&self, _metadata: &tracing::Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        let mut names = self.names.lock().unwrap();
        names.push(span.metadata().name());
        tracing::span::Id::from_u64(names.len() as u64)
    }

    fn record(&self, _span: &tracing::span::Id, _values: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _span: &tracing::span::Id, _follows: &tracing::span::Id) {}

    fn event(&self, _event: &tracing::Event<'_>) {}

    fn enter(&self, span: &tracing::span::Id) {
        self.entered.lock().unwrap().push(span.into_u64());
    }

    fn exit(&self, span: &tracing::span::Id) {
        let mut entered = self.entered.lock().unwrap();
        assert_eq!(
            entered.pop(),
            Some(span.into_u64()),
            "spans are left in the order they were entered"
        );
    }
}

/// Runs the rest of each request in a span of its name.
struct Spanned(&'static str);

impl RequestListener for Spanned {
    fn begun<'a>(&'a self, request: &'a mut RequestBegun<'_>) -> BoxFuture<'a, Result<()>> {
        let span = match self.0 {
            "outer" => tracing::info_span!("outer"),
            _ => tracing::info_span!("inner"),
        };
        request.instrument(span);
        Box::pin(async { Ok(()) })
    }

    fn ended<'a>(&'a self, _request: &'a RequestInfo<'_>, _end: &'a RequestEnd) -> BoxFuture<'a, ()> {
        let spans = tracing::dispatcher::get_default(|dispatch| {
            dispatch
                .downcast_ref::<Spans>()
                .expect("the test's subscriber")
                .entered()
        });
        assert_eq!(spans, ["outer", "inner"], "{}", self.0);
        Box::pin(async {})
    }
}

#[tokio::test]
async fn the_rest_of_a_request_runs_in_the_spans_its_listeners_gave_the_first_outermost() {
    let _subscriber = capture::set_default(Spans::default());
    let (seen, runs) = (Seen::default(), Runs::default());
    let app = builder(&seen, &runs)
        .request_listener(Spanned("outer"))
        .request_listener(Spanned("inner"))
        .build();
    let mut tester = Tester::new(app);

    tester.start::<CounterPage>(()).await;
    tester.click("add").await;
    tester.assert_text("count", "1");
    let spans = tracing::dispatcher::get_default(|dispatch| dispatch.downcast_ref::<Spans>().unwrap().entered());
    assert!(spans.is_empty(), "{spans:?}");
}

#[tokio::test]
async fn a_request_a_listener_refuses_as_it_begins_reaches_nothing() {
    let (seen, runs) = (Seen::default(), Runs::default());
    let app = builder(&seen, &runs).request_listener(Gate).build();
    let mut tester = Tester::new(app);

    tester.start::<CounterPage>(()).await;
    seen.take();
    tester.set_header(HeaderName::from_static("x-blocked"), "1");
    tester.click("add").await;
    tester.assert_status(StatusCode::FORBIDDEN);

    assert_eq!(runs.count(), 0);
    assert_eq!(
        seen.take(),
        [
            "a begun",
            "a failed 403 panic false details true",
            "a ended 403 Refused"
        ]
    );
}

#[tokio::test]
async fn a_request_a_listener_refuses_once_resolved_reaches_nothing_and_its_body_is_not_read() {
    let (seen, runs) = (Seen::default(), Runs::default());
    let app = builder(&seen, &runs).request_listener(Closed).build();
    let mut tester = Tester::new(app);

    tester.start::<CounterPage>(()).await;
    seen.take();
    tester.set_header(HeaderName::from_static("x-closed"), "1");
    tester.click("add").await;
    tester.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(runs.count(), 0);
    assert_eq!(
        seen.take(),
        [
            "a begun",
            "a resolved event CounterPage /counter add.click",
            "a failed 403 panic false details true",
            "a ended 403 Refused"
        ]
    );

    let read = Arc::new(AtomicUsize::new(0));
    let reading = read.clone();
    let pieces = (0..4).map(|_| bytes::Bytes::from_static(b"file")).inspect(move |_| {
        reading.fetch_add(1, Ordering::SeqCst);
    });
    let answer = tester
        .post_resource::<Report>(Year { year: 2026 })
        .pieces("application/octet-stream", pieces)
        .send()
        .await;
    assert_eq!(answer.status(), StatusCode::FORBIDDEN);
    assert_eq!(read.load(Ordering::SeqCst), 0, "none of the body was read");
}

#[tokio::test]
async fn a_commit_that_fails_keeps_nothing_and_the_next_click_runs_again() {
    let (seen, runs, commit) = (Seen::default(), Runs::default(), Commit::default());
    let app = builder(&seen, &runs).request_listener(commit.clone()).build();
    let mut tester = Tester::new(app);
    tester.set_javascript(false);
    tester.start::<CounterPage>(()).await;
    let link = tester
        .element("add")
        .expect("the link")
        .attribute("href")
        .expect("its URL")
        .to_owned();
    seen.take();

    commit.fail_next();
    tester.get(&link).await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(runs.count(), 1);
    assert_eq!(
        seen.take(),
        [
            "a begun",
            "a resolved event CounterPage /counter add.click",
            "a completing",
            "a failed 500 panic false details true",
            "a ended 500 Failed"
        ]
    );

    // The same link again, as the next click on the page the browser kept: its version was not written, so it runs
    // again, from the page as it was.
    tester.get(&link).await;
    tester.assert_status(StatusCode::OK).assert_text("count", "1");
    assert_eq!(runs.count(), 2, "it ran again");
}

#[tokio::test]
async fn a_failure_a_listener_maps_is_answered_its_way_and_keeps_nothing() {
    let (seen, runs) = (Seen::default(), Runs::default());
    let app = builder(&seen, &runs).request_listener(Mapper).build();
    let mut tester = Tester::new(app);

    // A refused visit goes to the login page, and what it did to the session is not kept.
    tester.start::<CounterPage>(()).await;
    tester.get("/secret").await;
    tester.assert_page::<LoginPage>().assert_text("tries", "0");
    let lines = seen.take();
    assert!(
        lines.contains(&"a failed 403 panic false details true".to_owned()),
        "{lines:#?}"
    );
    assert!(lines.contains(&"a ended 303 Refused".to_owned()), "{lines:#?}");

    // An Ajax event a handler refused goes there too.
    tester.start::<CounterPage>(()).await;
    tester.click("refuse").await;
    tester.assert_page::<LoginPage>();

    // A panic is answered with the listener's answer.
    tester.start::<CounterPage>(()).await;
    seen.take();
    tester.click("boom").await;
    tester
        .assert_status(StatusCode::SERVICE_UNAVAILABLE)
        .assert_contains("Sorry, try again soon");
    assert_eq!(
        seen.take(),
        [
            "a begun",
            "a resolved event CounterPage /counter boom.click",
            "a failed 500 panic true details true",
            "a ended 503 Panicked"
        ]
    );
}

#[tokio::test]
async fn in_production_the_listeners_never_read_why_a_request_failed() {
    let (seen, runs) = (Seen::default(), Runs::default());
    let app = builder(&seen, &runs)
        .mode(Mode::Production)
        .request_listener(Mapper)
        .build();
    let mut tester = Tester::new(app);

    tester.get("/secret").await;
    tester.assert_page::<LoginPage>();
    let fetched = tester.fetch::<Report>(Year { year: 1 }).await;
    assert_eq!(fetched.status(), StatusCode::SEE_OTHER);
    let fetched = tester.fetch::<Report>(Year { year: 0 }).await;
    assert_eq!(fetched.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(fetched.text(), "Sorry, try again soon");
    let failed: Vec<String> = seen
        .take()
        .into_iter()
        .filter(|line| line.starts_with("a failed"))
        .collect();
    assert_eq!(
        failed,
        [
            "a failed 403 panic false details false",
            "a failed 403 panic false details false",
            "a failed 500 panic true details false"
        ]
    );
}

#[tokio::test]
async fn events_over_the_socket_are_heard_as_such() {
    let (seen, runs) = (Seen::default(), Runs::default());
    let app = builder(&seen, &runs).websockets().build();
    let mut tester = Tester::new(app);
    tester.start::<CounterPage>(()).await.connect().await;
    assert!(tester.events_by_socket());
    seen.take();

    tester.click("add").await;
    tester.assert_text("count", "1");
    let lines = seen.take();
    assert!(
        lines.contains(&"a resolved event CounterPage /counter add.click over the socket".to_owned()),
        "{lines:#?}"
    );
    assert!(lines.contains(&"a ended 200 Kept".to_owned()), "{lines:#?}");
}

/// Adds the tenant to the URL of every page.
fn tenant(url: &mut MappedUrl<'_>) -> Result<()> {
    if url.page().is_some() {
        url.set("tenant", "acme")?;
    }
    Ok(())
}

#[tokio::test]
async fn a_url_listener_maps_every_page_url_and_the_page_s_events_still_verify() {
    let (seen, runs) = (Seen::default(), Runs::default());
    let app = builder(&seen, &runs).url_listener(tenant).build();
    assert_eq!(app.url_of::<CounterPage>(&()).unwrap(), "/counter?tenant=acme");
    assert_eq!(
        app.url_of_resource::<Report>(&Year { year: 2026 }).unwrap(),
        "/reports/2026"
    );
    let mut tester = Tester::new(app);

    // A visit without it: the page's events, links and resources are written from its mapped URL.
    tester.get("/counter").await;
    let event_url = tester.event_url("add", "click");
    assert!(event_url.starts_with("/counter?tenant=acme&"), "{event_url}");

    // By Ajax.
    tester.click("add").await;
    tester.assert_text("count", "1");
    assert!(tester.url().starts_with("/counter?tenant=acme&s="), "{}", tester.url());
    // A form's submit.
    tester.form("form").submit_with("save").await;
    tester.assert_text("count", "11");
    // A link without the client, whose key is the session's, not the URL's.
    tester.set_javascript(false);
    tester.click("add").await;
    tester.assert_status(StatusCode::OK).assert_text("count", "12");
    assert!(tester.url().starts_with("/counter?tenant=acme&s="), "{}", tester.url());
    assert_eq!(runs.count(), 2);
}

#[tokio::test]
async fn a_url_listener_cannot_change_bails_own_parameters() {
    for name in ["s", "e", "r"] {
        let app = App::builder()
            .mount::<CounterPage>("/counter")
            .url_listener(move |url: &mut MappedUrl<'_>| url.set(name, "1"))
            .build();
        let error = app.url_of::<CounterPage>(&()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Internal, "{name}");

        let app = App::builder()
            .mount::<CounterPage>("/counter")
            .url_listener(move |url: &mut MappedUrl<'_>| url.remove(name))
            .build();
        assert!(app.url_of::<CounterPage>(&()).is_err(), "{name}");
    }
}
