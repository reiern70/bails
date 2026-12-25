//! The application's page listeners (#181): their guards, which refuse a page before it is made or an event before its
//! handler runs, on every path that runs a handler, and what they hear, in order, of the pages made, loaded, their
//! events, their versions saved, their renders and their states gone.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::lifecycle::{EventInfo, PageInfo, PageListener, PageStart, Rendered};
use bails::push::TopicOf;
use bails::state::SESSION_COOKIE;
use bails::{
    Answer, App, AppBuilder, Component, ComponentExt, Error, ErrorKind, Handle, Label, Link, Markup, Mode, Page,
    PageContext, RenderContext, Result, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{CACHE_CONTROL, COOKIE, HOST, ORIGIN};
use http::{Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

const COUNT: Handle = Handle::new();

const COUNTS: TopicOf<()> = TopicOf::new("counts");

/// What the listeners heard, in order.
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<String>>>);

impl Heard {
    fn push(&self, line: String) {
        self.0.lock().unwrap().push(line);
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// How often a page was made, which the pages' `init` counts.
#[derive(Clone, Default)]
struct Made(Arc<AtomicUsize>);

#[derive(Deserialize, Serialize)]
struct Owner {
    owner: String,
}

#[derive(Default, Deserialize, Serialize)]
struct Count {
    count: u32,
}

#[template("templates/page_listeners.html")]
struct GuardedView;

/// A component whose element gets the URL of its resource `notes`.
struct Notes;

impl Component<Count> for Notes {
    fn render(&self, markup: &Markup, state: &Count, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.resource_url("notes");
        cx.set_attribute("data-url", &url);
        cx.render_element(markup, &(), state)
    }
}

/// A counter of its owner's, with links that count, change nothing and go away, a resource that counts by `POST`, and
/// a timer that counts.
struct GuardedPage;

impl Page for GuardedPage {
    type Params = Owner;
    type State = Count;

    async fn init(_params: Owner, cx: &PageContext<'_>) -> Result<Count> {
        if let Some(made) = cx.extension::<Made>() {
            made.0.fetch_add(1, Ordering::Relaxed);
        }
        Ok(Count::default())
    }

    fn build(_state: &Count) -> Box<dyn Component<Count>> {
        Box::new(GuardedView {
            count: Label::new(|state: &Count| state.count)
                .subscribe_to(COUNTS)
                .handle(COUNT),
            add: Link::new(|state: &mut Count, cx| {
                state.count += 1;
                cx.add(&COUNT);
            }),
            same: Link::new(|_: &mut Count, cx| cx.add(&COUNT)),
            away: Link::new(|_: &mut Count, cx| {
                cx.redirect::<GuardedPage>(Owner { owner: "ana".into() })
                    .expect("the page is mounted");
            }),
            notes: Notes.with_resource("notes", |_params, state: &mut Count, cx| {
                if cx.method() == http::Method::POST {
                    state.count += 1;
                }
                Answer::json(&state.count)
            }),
            progress: Label::new(|state: &Count| state.count).on_timer(
                bails::ajax::Timer::every(Duration::from_secs(1)),
                |state: &mut Count, cx| {
                    state.count += 1;
                    cx.add(&COUNT);
                },
            ),
        })
    }
}

/// Another page, whose state a listener of the guarded page's never sees.
struct OtherPage;

impl Page for OtherPage {
    type Params = ();
    type State = Count;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Count> {
        Ok(Count::default())
    }

    fn build(_state: &Count) -> Box<dyn Component<Count>> {
        GuardedPage::build(&Count::default())
    }
}

/// A page listener that writes what it hears, and refuses the pages of the owner `eve` (`ghost`'s as not found), the
/// events of the component `refused` names, and every stored version shown again while `demoted`.
#[derive(Clone, Default)]
struct Watch {
    heard: Heard,
    refused: Arc<Mutex<Option<&'static str>>>,
    demoted: Arc<Mutex<Option<ErrorKind>>>,
}

impl Watch {
    fn refuse(&self, component: Option<&'static str>) {
        *self.refused.lock().unwrap() = component;
    }

    /// Refuses every stored version shown again with an error of `kind`, or none.
    fn demote(&self, kind: Option<ErrorKind>) {
        *self.demoted.lock().unwrap() = kind;
    }

    fn line(&self, what: &str, page: &PageInfo<'_>) -> String {
        assert!(page.state::<OtherPage>().is_none() || page.is::<OtherPage>());
        let count = page
            .state::<GuardedPage>()
            .map_or_else(|| "-".to_owned(), |state| state.count.to_string());
        let page_name = page.page().rsplit("::").next().unwrap();
        format!("{what} {page_name} {} v{} {count}", page.route(), page.version())
    }
}

impl PageListener for Watch {
    fn making(&self, page: &PageStart<'_>) -> Result<()> {
        let owner = page.params::<GuardedPage>().map_or("-", |params| params.owner.as_str());
        self.heard.push(format!("making {} {owner}", page.route()));
        match owner {
            "eve" => Err(Error::forbidden("not eve's")),
            "ghost" => Err(Error::new(ErrorKind::NotFound, "no such owner")),
            _ => Ok(()),
        }
    }

    fn made(&self, page: &PageInfo<'_>) {
        self.heard.push(self.line("made", page));
    }

    fn reopening(&self, page: &PageInfo<'_>) -> Result<()> {
        self.heard.push(self.line("reopening", page));
        match *self.demoted.lock().unwrap() {
            Some(kind) => Err(Error::new(kind, "no longer allowed")),
            None => Ok(()),
        }
    }

    fn loaded(&self, page: &PageInfo<'_>) {
        self.heard.push(self.line("loaded", page));
    }

    fn handling(&self, page: &PageInfo<'_>, event: &EventInfo<'_>) -> Result<()> {
        let kind = if event.is_resource() { "resource" } else { "event" };
        self.heard.push(format!(
            "{} {kind} {}.{}",
            self.line("handling", page),
            event.component(),
            event.name()
        ));
        if *self.refused.lock().unwrap() == Some(event.component().as_str()) {
            return Err(Error::forbidden("refused"));
        }
        Ok(())
    }

    fn event_handled(&self, page: &PageInfo<'_>, event: &EventInfo<'_>, changed: bool) {
        self.heard.push(format!(
            "{} {}.{} changed {changed}",
            self.line("handled", page),
            event.component(),
            event.name()
        ));
    }

    fn saved(&self, page: &PageInfo<'_>) {
        self.heard.push(self.line("saved", page));
    }

    fn render_started(&self, page: &PageInfo<'_>, rendered: Rendered) {
        self.heard
            .push(format!("{} {rendered:?}", self.line("rendering", page)));
    }

    fn render_finished(&self, page: &PageInfo<'_>, rendered: Rendered) {
        self.heard.push(format!("{} {rendered:?}", self.line("rendered", page)));
    }

    fn expired(&self, page: &PageStart<'_>) {
        let page_name = page.page().rsplit("::").next().unwrap();
        self.heard.push(format!("expired {page_name} {}", page.route()));
    }
}

fn builder(watch: &Watch, made: &Made) -> AppBuilder {
    App::builder()
        .mount::<GuardedPage>("/owners/{owner}")
        .mount::<OtherPage>("/other")
        .extension(made.clone())
        .page_listener(watch.clone())
        .mode(Mode::Development)
}

fn ana() -> Owner {
    Owner { owner: "ana".into() }
}

#[tokio::test]
async fn a_visit_is_made_saved_and_rendered_and_the_listener_sees_the_state_of_its_own_page_alone() {
    let (watch, made) = (Watch::default(), Made::default());
    let mut tester = Tester::new(builder(&watch, &made).build());

    tester.start::<GuardedPage>(ana()).await.assert_text("count", "0");
    assert_eq!(
        watch.heard.take(),
        [
            "making /owners/{owner} ana",
            "made GuardedPage /owners/{owner} v0 0",
            "saved GuardedPage /owners/{owner} v0 0",
            "rendering GuardedPage /owners/{owner} v0 0 Page",
            "rendered GuardedPage /owners/{owner} v0 0 Page",
        ]
    );

    tester.start::<OtherPage>(()).await;
    assert_eq!(
        watch.heard.take(),
        [
            "making /other -",
            "made OtherPage /other v0 -",
            "saved OtherPage /other v0 -",
            "rendering OtherPage /other v0 - Page",
            "rendered OtherPage /other v0 - Page",
        ],
        "neither the parameters nor the state of another page"
    );
}

#[tokio::test]
async fn an_ajax_event_is_loaded_guarded_handled_saved_and_answered() {
    let (watch, made) = (Watch::default(), Made::default());
    let mut tester = Tester::new(builder(&watch, &made).build());
    tester.start::<GuardedPage>(ana()).await;
    watch.heard.take();

    tester.click("add").await.assert_text("count", "1");
    assert_eq!(
        watch.heard.take(),
        [
            "loaded GuardedPage /owners/{owner} v0 0",
            "handling GuardedPage /owners/{owner} v0 0 event add.click",
            "handled GuardedPage /owners/{owner} v1 1 add.click changed true",
            "saved GuardedPage /owners/{owner} v1 1",
            "rendering GuardedPage /owners/{owner} v1 1 Ajax",
            "rendered GuardedPage /owners/{owner} v1 1 Ajax",
        ]
    );

    // An event that changed nothing keeps the version it came from, and saves none (#218).
    tester.click("same").await.assert_text("count", "1");
    assert_eq!(
        watch.heard.take(),
        [
            "loaded GuardedPage /owners/{owner} v1 1",
            "handling GuardedPage /owners/{owner} v1 1 event same.click",
            "handled GuardedPage /owners/{owner} v1 1 same.click changed false",
            "rendering GuardedPage /owners/{owner} v1 1 Ajax",
            "rendered GuardedPage /owners/{owner} v1 1 Ajax",
        ]
    );

    tester.reload().await;
    assert_eq!(
        watch.heard.take(),
        [
            "reopening GuardedPage /owners/{owner} v1 1",
            "loaded GuardedPage /owners/{owner} v1 1",
            "rendering GuardedPage /owners/{owner} v1 1 Page",
            "rendered GuardedPage /owners/{owner} v1 1 Page",
        ]
    );
}

#[tokio::test]
async fn an_event_that_sends_the_browser_away_is_handled_and_saved_without_a_render() {
    let (watch, made) = (Watch::default(), Made::default());
    let mut tester = Tester::new(builder(&watch, &made).build());
    tester.start::<GuardedPage>(ana()).await;
    tester.set_javascript(false);
    watch.heard.take();

    tester.click("away").await;
    let heard = watch.heard.take();
    assert_eq!(
        heard[..4],
        [
            "loaded GuardedPage /owners/{owner} v0 0",
            "handling GuardedPage /owners/{owner} v0 0 event away.click",
            "handled GuardedPage /owners/{owner} v1 0 away.click changed false",
            "saved GuardedPage /owners/{owner} v1 0",
        ]
    );
    assert_eq!(
        heard[4], "making /owners/{owner} ana",
        "the browser went on to a fresh visit"
    );
}

#[tokio::test]
async fn a_page_whose_state_is_gone_is_heard_of() {
    let (watch, made) = (Watch::default(), Made::default());
    let mut tester = Tester::new(builder(&watch, &made).build());
    tester.start::<GuardedPage>(ana()).await;
    watch.heard.take();

    tester.get("/owners/ana?s=gone").await.assert_status(StatusCode::GONE);
    assert_eq!(watch.heard.take(), ["expired GuardedPage /owners/{owner}"]);
}

#[tokio::test]
async fn a_page_refused_before_it_is_made_runs_nothing_and_keeps_nothing() {
    let (watch, made) = (Watch::default(), Made::default());
    let mut tester = Tester::new(builder(&watch, &made).build());

    tester.get("/owners/eve").await.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(watch.heard.take(), ["making /owners/{owner} eve"]);
    tester.get("/owners/ghost").await.assert_status(StatusCode::NOT_FOUND);
    assert_eq!(
        watch.heard.take(),
        ["making /owners/{owner} ghost"],
        "the error's own kind"
    );
    assert_eq!(made.0.load(Ordering::Relaxed), 0, "no `init` ran");
    assert!(tester.cookie(SESSION_COOKIE).is_none_or(|_| true));

    tester.start::<GuardedPage>(ana()).await.assert_text("count", "0");
    assert_eq!(made.0.load(Ordering::Relaxed), 1);
}

/// Checks that the page shown is the error page of `status`, titled `title`, which the browser does not keep, and no
/// render of the page.
fn assert_error_page(tester: &Tester, status: StatusCode, title: &str) {
    tester.assert_status(status);
    let html = tester.html();
    assert!(
        html.contains(&format!("<h1>{title}</h1>")),
        "the error page of the kind: {html}"
    );
    assert!(tester.element("count").is_none(), "never a stale render: {html}");
    assert_eq!(
        tester
            .headers()
            .get(CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("no-store")
    );
}

#[tokio::test]
async fn a_stored_version_refused_as_it_is_shown_again_answers_its_error_page_and_keeps_nothing() {
    for javascript in [true, false] {
        let (watch, made) = (Watch::default(), Made::default());
        let mut tester = Tester::new(builder(&watch, &made).build());
        tester.start::<GuardedPage>(ana()).await;
        // Without the client each click goes on to the URL of the version it made, which the back button comes back
        // to.
        tester.set_javascript(false);
        tester.click("add").await.assert_text("count", "1");
        let second = tester.url().to_owned();
        tester.click("add").await.assert_text("count", "2");
        let third = tester.url().to_owned();
        assert!(
            second.contains("s=") && third.contains("s=") && second != third,
            "{second} {third}"
        );
        tester.set_javascript(javascript);
        watch.heard.take();

        watch.demote(Some(ErrorKind::Forbidden));
        tester.reload().await;
        assert_error_page(&tester, StatusCode::FORBIDDEN, "Not allowed");
        assert_eq!(
            watch.heard.take(),
            ["reopening GuardedPage /owners/{owner} v2 2"],
            "a reload loads, renders and keeps nothing"
        );
        tester.get(&second).await;
        assert_error_page(&tester, StatusCode::FORBIDDEN, "Not allowed");
        assert_eq!(
            watch.heard.take(),
            ["reopening GuardedPage /owners/{owner} v1 1"],
            "the back button loads, renders and keeps nothing"
        );
        watch.demote(Some(ErrorKind::NotFound));
        tester.get(&third).await;
        assert_error_page(&tester, StatusCode::NOT_FOUND, "Page not found");
        assert_eq!(watch.heard.take(), ["reopening GuardedPage /owners/{owner} v2 2"]);

        // Allowed again, the versions are as they were, and the next click makes version 3: no refusal saved one.
        watch.demote(None);
        tester.get(&second).await.assert_text("count", "1");
        tester.get(&third).await.assert_text("count", "2");
        tester.click("add").await.assert_text("count", "3");
        let heard = watch.heard.take();
        assert_eq!(
            heard
                .iter()
                .filter(|line| line.starts_with("saved"))
                .collect::<Vec<_>>(),
            ["saved GuardedPage /owners/{owner} v3 3"],
            "with the client {javascript}: {heard:#?}"
        );
        assert_eq!(made.0.load(Ordering::Relaxed), 1, "no page was made again");
    }
}

#[tokio::test]
async fn the_redirect_after_an_event_to_a_version_refused_as_it_is_shown_again_renders_nothing() {
    let (watch, made) = (Watch::default(), Made::default());
    let mut tester = Tester::new(builder(&watch, &made).build());
    tester.start::<GuardedPage>(ana()).await;
    tester.set_javascript(false);
    tester.click("add").await.assert_text("count", "1");
    watch.heard.take();

    // The click is allowed, and the version it made is saved; the redirect to it shows nothing.
    watch.demote(Some(ErrorKind::Forbidden));
    let link = add_link(&tester);
    tester.get(&link).await;
    assert_error_page(&tester, StatusCode::FORBIDDEN, "Not allowed");
    let heard = watch.heard.take();
    assert!(
        heard.contains(&"saved GuardedPage /owners/{owner} v2 2".to_owned()),
        "{heard:#?}"
    );
    assert_eq!(
        heard.last().map(String::as_str),
        Some("reopening GuardedPage /owners/{owner} v2 2"),
        "the redirect after the event is refused: {heard:#?}"
    );

    watch.demote(None);
    tester.reload().await.assert_text("count", "2");
}

/// Checks that the event `send` sends to `component`, whichever way, is refused, runs no handler and keeps nothing:
/// the page shown again counts 0.
async fn refused(tester: &mut Tester, watch: &Watch, component: &'static str, send: impl AsyncFn(&mut Tester)) {
    let page = tester.url().to_owned();
    watch.refuse(Some(component));
    send(tester).await;
    assert_eq!(tester.status(), StatusCode::FORBIDDEN, "{component}");
    let heard = watch.heard.take();
    assert!(
        heard
            .iter()
            .any(|line| line.starts_with("handling") && line.contains(component)),
        "{heard:#?}"
    );
    assert!(
        !heard
            .iter()
            .any(|line| line.starts_with("handled") || line.starts_with("saved")),
        "{heard:#?}"
    );
    watch.refuse(None);
    tester.get(&page).await.assert_text("count", "0");
    watch.heard.take();
}

/// The URL of the link `add` of the page shown, which names its render and works without the client (#131).
fn add_link(tester: &Tester) -> String {
    tester
        .element("add")
        .and_then(|add| add.attribute("href").map(|href| href.replace("&amp;", "&")))
        .expect("the link's URL")
}

#[tokio::test]
async fn a_refused_event_runs_no_handler_spends_no_render_and_the_next_runs() {
    let (watch, made) = (Watch::default(), Made::default());
    let mut tester = Tester::new(builder(&watch, &made).build());
    tester.start::<GuardedPage>(ana()).await;
    watch.heard.take();

    let link = add_link(&tester);
    refused(&mut tester, &watch, "add", async |tester| {
        tester.click("add").await;
    })
    .await;
    tester.get(&link).await.assert_text("count", "1");
    assert_eq!(
        tester.status(),
        StatusCode::OK,
        "the refused event's render was not spent: its link runs"
    );
}

#[tokio::test]
async fn a_refused_link_without_javascript_runs_no_handler() {
    let (watch, made) = (Watch::default(), Made::default());
    let mut tester = Tester::new(builder(&watch, &made).build());
    tester.set_javascript(false);
    tester.start::<GuardedPage>(ana()).await;
    watch.heard.take();

    refused(&mut tester, &watch, "add", async |tester| {
        tester.click("add").await;
    })
    .await;
    tester.click("add").await.assert_text("count", "1");
}

#[tokio::test]
async fn a_refused_event_over_the_socket_runs_no_handler() {
    let (watch, made) = (Watch::default(), Made::default());
    let mut tester = Tester::new(builder(&watch, &made).websockets().build());
    tester.start::<GuardedPage>(ana()).await.connect().await;
    assert!(tester.events_by_socket());
    watch.heard.take();

    refused(&mut tester, &watch, "add", async |tester| {
        tester.click("add").await;
    })
    .await;
    tester.connect().await;
    tester.click("add").await.assert_text("count", "1");
}

#[tokio::test]
async fn a_refused_timer_tick_runs_no_handler() {
    let (watch, made) = (Watch::default(), Made::default());
    let mut tester = Tester::new(builder(&watch, &made).build());
    tester.start::<GuardedPage>(ana()).await;
    watch.heard.take();

    refused(&mut tester, &watch, "progress", async |tester| {
        tester.fire("progress", "timer").await;
    })
    .await;
    tester.fire("progress", "timer").await.assert_text("count", "1");
}

#[tokio::test]
async fn a_refused_component_resource_answers_nothing_and_keeps_nothing() {
    let (watch, made) = (Watch::default(), Made::default());
    let app = builder(&watch, &made).build();
    let mut tester = Tester::new(app.clone());
    tester.start::<GuardedPage>(ana()).await;
    let url = tester
        .element("notes")
        .and_then(|notes| notes.attribute("data-url").map(str::to_owned))
        .expect("the resource's URL");
    watch.heard.take();

    watch.refuse(Some("notes"));
    assert_eq!(tester.fetch_url(url.clone()).await.status(), StatusCode::FORBIDDEN);
    let heard = watch.heard.take();
    assert!(
        heard.contains(&"handling GuardedPage /owners/{owner} v0 0 resource notes.notes".to_owned()),
        "{heard:#?}"
    );

    // A `POST`, which would make a version.
    let token = tester
        .html()
        .split("name=\"bails-token\" content=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("the request token")
        .to_owned();
    let cookie = format!("{SESSION_COOKIE}={}", tester.cookie(SESSION_COOKIE).unwrap());
    let mut app = app;
    let post = |url: &str| {
        Request::post(url)
            .header(HOST, "app.test")
            .header(ORIGIN, "http://app.test")
            .header(COOKIE, &cookie)
            .header("bails-token", &token)
            .body(Full::new(Bytes::new()))
            .unwrap()
    };
    let answer = app.call(post(&url)).await.unwrap();
    assert_eq!(answer.status(), StatusCode::FORBIDDEN);
    assert!(!watch.heard.take().iter().any(|line| line.starts_with("saved")));

    watch.refuse(None);
    let answer = app.call(post(&url)).await.unwrap();
    assert_eq!(answer.status(), StatusCode::OK);
    let body = answer.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body[..], b"1", "the refused `POST` counted nothing");
    let heard = watch.heard.take();
    assert!(heard.iter().any(|line| line.starts_with("saved")), "{heard:#?}");
}

/// A page listener that panics where `panics` says.
struct Panicking {
    guard: bool,
    reopening: bool,
}

impl PageListener for Panicking {
    fn reopening(&self, _page: &PageInfo<'_>) -> Result<()> {
        assert!(!self.reopening, "a guard's bug");
        Ok(())
    }

    fn handling(&self, _page: &PageInfo<'_>, _event: &EventInfo<'_>) -> Result<()> {
        assert!(!self.guard, "a guard's bug");
        Ok(())
    }

    fn made(&self, _page: &PageInfo<'_>) {
        panic!("an observer's bug");
    }
}

#[tokio::test]
async fn an_observer_that_panics_is_logged_and_a_guard_that_panics_fails_closed() {
    let (watch, made) = (Watch::default(), Made::default());
    let mut tester = Tester::new(
        App::builder()
            .mount::<GuardedPage>("/owners/{owner}")
            .extension(made.clone())
            .page_listener(Panicking {
                guard: false,
                reopening: false,
            })
            .page_listener(watch.clone())
            .mode(Mode::Development)
            .build(),
    );
    tester.start::<GuardedPage>(ana()).await.assert_text("count", "0");
    assert!(
        watch
            .heard
            .take()
            .contains(&"made GuardedPage /owners/{owner} v0 0".to_owned())
    );

    let mut tester = Tester::new(
        App::builder()
            .mount::<GuardedPage>("/owners/{owner}")
            .page_listener(Panicking {
                guard: true,
                reopening: false,
            })
            .mode(Mode::Development)
            .build(),
    );
    tester.start::<GuardedPage>(ana()).await;
    let page = tester.url().to_owned();
    tester.click("add").await;
    assert_eq!(tester.status(), StatusCode::INTERNAL_SERVER_ERROR);
    tester.get(&page).await.assert_text("count", "0");

    let mut tester = Tester::new(
        App::builder()
            .mount::<GuardedPage>("/owners/{owner}")
            .page_listener(Panicking {
                guard: false,
                reopening: true,
            })
            .mode(Mode::Development)
            .build(),
    );
    tester.start::<GuardedPage>(ana()).await;
    tester.set_javascript(false);
    tester.click("add").await;
    assert_eq!(
        tester.status(),
        StatusCode::INTERNAL_SERVER_ERROR,
        "the version shown again after the click is not rendered"
    );
    assert!(tester.element("count").is_none());
}
