//! Each render's events count once (#176): the state token of a render's events carries its id, signed for the
//! session, and the application spends it before the event's handler runs. A link followed twice, a form sent twice,
//! an Ajax event sent again, or several sent at once, run their handler once, and every one of them goes to what the
//! first made; two renders of one version, after the back button or in two tabs, make versions that never overwrite
//! each other. After an event that failed before its version was saved, the next of its render runs, as a try again;
//! after one that failed later, it goes to that version.
//!
//! The tests run with each kind of store: one that spends renders itself, a [`SealedStore`], and one on the server that
//! does not, whose renders the application spends in its memory.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::form::FeedbackPanel;
use bails::push::Timer;
use bails::{
    App, BoxFuture, Button, Component, EventContext, Form, Label, Link, MemoryStore, Mode, Page, PageContext,
    RenderKey, Result, SealedStore, SealingKey, SessionId, Spend, StateKey, StateStore, StateToken, StoredState,
    template,
};
use bails_test::without_renders;
use bytes::Bytes;
use http::header::{CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE};
use http::{HeaderMap, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

// The pages.

#[template("templates/renders.html")]
struct RendersView;

#[derive(Default, Serialize, Deserialize)]
struct Tally {
    count: u32,
}

/// How many times the handlers ran, in every request's extensions.
#[derive(Clone, Default)]
struct Runs(Arc<AtomicUsize>);

impl Runs {
    fn count(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

fn ran(cx: &EventContext<'_>) {
    cx.extension::<Runs>()
        .expect("the application puts the runs into the extensions")
        .0
        .fetch_add(1, Ordering::SeqCst);
}

struct RendersPage;

impl Page for RendersPage {
    type Params = ();
    type State = Tally;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Tally> {
        Ok(Tally::default())
    }

    fn build(_state: &Tally) -> Box<dyn Component<Tally>> {
        Box::new(RendersView {
            messages: FeedbackPanel::new(),
            count: Label::new(|tally: &Tally| tally.count),
            add: Link::new(|tally: &mut Tally, cx| {
                ran(cx);
                tally.count += 1;
            }),
            away: Link::new(|tally: &mut Tally, cx| {
                ran(cx);
                tally.count += 1000;
                cx.redirect::<DonePage>(()).expect("the page is mounted");
            }),
            fail: Link::new(|_: &mut Tally, cx| {
                ran(cx);
                panic!("the handler fails");
            }),
            // Its Ajax answer fails, after its version was saved: it adds a component that is not there.
            lost: Link::new(|tally: &mut Tally, cx| {
                ran(cx);
                tally.count += 1000;
                cx.add("nowhere");
            }),
            form: Form::new(renders_view::Form {
                save: Button::new(|tally: &mut Tally, cx| {
                    ran(cx);
                    tally.count += 10;
                }),
            }),
        })
    }
}

#[template("templates/done.html")]
struct DoneView;

struct DonePage;

impl Page for DonePage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(DoneView)
    }
}

// The stores.

/// The kinds of store the tests run with.
#[derive(Clone, Copy, Debug)]
enum Kind {
    /// A store that spends renders itself.
    Spending,
    /// A store that keeps the state in the page.
    Sealed,
    /// A store on the server that does not spend renders, so the application does, in its memory.
    Forgetful,
}

const KINDS: [Kind; 3] = [Kind::Spending, Kind::Sealed, Kind::Forgetful];

/// A store in memory whose next save, once armed, waits until it is released: an event that takes long.
struct Gate {
    store: MemoryStore,
    spends: bool,
    lights: Lights,
}

#[derive(Clone, Default)]
struct Lights {
    armed: Arc<AtomicBool>,
    holding: Arc<AtomicBool>,
    released: Arc<AtomicBool>,
}

impl Lights {
    /// Holds the next save until [`release`](Self::release).
    fn arm(&self) {
        self.armed.store(true, Ordering::SeqCst);
    }

    fn release(&self) {
        self.released.store(true, Ordering::SeqCst);
    }

    /// Waits until a save is held.
    async fn holding(&self) {
        while !self.holding.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }
}

impl StateStore for Gate {
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        Box::pin(async move {
            if self.lights.armed.swap(false, Ordering::SeqCst) {
                self.lights.holding.store(true, Ordering::SeqCst);
                while !self.lights.released.load(Ordering::SeqCst) {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            }
            self.store.save(key, state, ttl).await
        })
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        self.store.load(session, token)
    }

    fn spends_renders(&self) -> bool {
        self.spends
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        assert!(self.spends, "the application spends the renders itself");
        self.store.spend(render, ttl)
    }
}

/// An application with a store of `kind`, whose double submits wait up to `stale_wait`; with its runs, and the lights
/// of its store, which hold a save of a store on the server.
fn app(kind: Kind, stale_wait: Duration) -> (Browser, Runs, Lights) {
    let runs = Runs::default();
    let lights = Lights::default();
    let builder = App::builder()
        .mount::<RendersPage>("/renders")
        .mount::<DonePage>("/done")
        .extension(runs.clone())
        .extension(Timer::new(|duration| Box::pin(tokio::time::sleep(duration))))
        .stale_wait(stale_wait)
        .mode(Mode::Development);
    let gate = |spends| Gate {
        store: MemoryStore::new(),
        spends,
        lights: lights.clone(),
    };
    let app = match kind {
        Kind::Spending => builder.store(gate(true)),
        Kind::Sealed => builder.store(SealedStore::signed(vec![SealingKey::generate(1)])),
        Kind::Forgetful => builder.store(gate(false)),
    }
    .build();
    (Browser::new(app), runs, lights)
}

/// The default wait of a double submit.
const WAIT: Duration = Duration::from_secs(10);

// A browser, in memory, that builds its requests by hand and may send several at once.

struct Browser {
    app: App,
    cookie: Mutex<Option<String>>,
}

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

impl Answer {
    fn location(&self) -> &str {
        self.headers
            .get(LOCATION)
            .unwrap_or_else(|| panic!("no redirect but {}: {}", self.status, self.body))
            .to_str()
            .unwrap()
    }

    /// The content of the `<meta name="…">` element.
    fn meta(&self, name: &str) -> String {
        let start = format!("<meta name=\"{name}\" content=\"");
        let from = self
            .body
            .find(&start)
            .unwrap_or_else(|| panic!("no meta {name} in {}", self.body))
            + start.len();
        self.body[from..].split('"').next().unwrap().replace("&amp;", "&")
    }

    /// The `href` of the link that sends `event` without the client.
    fn link(&self, event: &str) -> String {
        let key = format!("e={event}~");
        self.body
            .split("href=\"")
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap().replace("&amp;", "&"))
            .find(|href| href.contains(&key))
            .unwrap_or_else(|| panic!("no link sends {event} in {}", self.body))
    }

    /// The `action` of the page's form.
    fn action(&self) -> String {
        let form = &self.body[self.body.find("<form").expect("a form")..];
        let from = form.find("action=\"").expect("an action") + "action=\"".len();
        form[from..].split('"').next().unwrap().replace("&amp;", "&")
    }

    /// The count the page shows.
    fn count(&self) -> u32 {
        let from = self.body.find("Count: <span").expect("a count");
        let shown = &self.body[from..];
        let shown = &shown[shown.find('>').unwrap() + 1..];
        shown[..shown.find('<').unwrap()].parse().unwrap()
    }

    /// The Ajax answer's redirect.
    fn ajax_redirect(&self) -> String {
        let answer: serde_json::Value = serde_json::from_str(&self.body).expect("JSON");
        answer["redirect"]
            .as_str()
            .unwrap_or_else(|| panic!("no redirect in {}", self.body))
            .to_owned()
    }
}

impl Browser {
    fn new(app: App) -> Self {
        Self {
            app,
            cookie: Mutex::new(None),
        }
    }

    async fn send(&self, request: http::request::Builder, body: String) -> Answer {
        let mut request = request.header(HOST, "app.test");
        let cookie = self.cookie.lock().unwrap().clone();
        if let Some(cookie) = cookie {
            request = request.header(COOKIE, cookie);
        }
        let response = self
            .app
            .clone()
            .call(request.body(Full::new(Bytes::from(body))).unwrap())
            .await
            .unwrap();
        let (parts, body) = response.into_parts();
        if let Some(cookie) = parts.headers.get(SET_COOKIE) {
            *self.cookie.lock().unwrap() = Some(cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        let body = String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap();
        Answer {
            status: parts.status,
            headers: parts.headers,
            body,
        }
    }

    async fn get(&self, url: &str) -> Answer {
        self.send(Request::get(url), String::new()).await
    }

    async fn post(&self, url: &str, form: &[(&str, &str)], headers: &[(&str, &str)]) -> Answer {
        let mut request = Request::post(url)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(ORIGIN, "http://app.test");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let body = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(form)
            .finish();
        self.send(request, body).await
    }

    /// Sends `event` from `page` the way the client does, with the state token `state`.
    async fn fire_with(&self, page: &Answer, state: &str, event: &str, ajax: bool) -> Answer {
        let token = page.meta("bails-token");
        let headers: &[(&str, &str)] = if ajax { &[("bails-ajax", "1")] } else { &[] };
        self.post(
            &format!("/renders?e={event}"),
            &[("bails-state", state), ("bails-token", &token)],
            headers,
        )
        .await
    }

    /// Sends `event` from `page` the way the client does.
    async fn fire(&self, page: &Answer, event: &str) -> Answer {
        self.fire_with(page, &page.meta("bails-state"), event, false).await
    }

    /// Sends the form of `page` with its button, as a browser does without the client.
    async fn submit(&self, page: &Answer) -> Answer {
        let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
        self.post(
            &page.action(),
            &[("bails-state", &state), ("bails-token", &token), ("save", "")],
            &[],
        )
        .await
    }

    /// The count of the page the answer `to` sends the browser to.
    async fn count(&self, to: &str) -> u32 {
        let page = self.get(to).await;
        assert_eq!(page.status, StatusCode::OK, "{to}: {}", page.body);
        page.count()
    }
}

// The tests.

#[tokio::test]
async fn a_link_followed_twice_without_the_client_runs_once_and_goes_to_what_it_made() {
    for kind in KINDS {
        let (browser, runs, _) = app(kind, WAIT);
        let page = browser.get("/renders").await;
        let link = page.link("add.click");

        let first = browser.get(&link).await;
        let second = browser.get(&link).await;

        assert_eq!(
            (first.status, second.status),
            (StatusCode::SEE_OTHER, StatusCode::SEE_OTHER)
        );
        assert_eq!(second.location(), first.location(), "{kind:?}");
        assert_eq!(browser.count(first.location()).await, 1, "{kind:?}");
        assert_eq!(runs.count(), 1, "{kind:?}");
    }
}

#[tokio::test]
async fn a_form_sent_twice_runs_once_and_both_go_to_what_it_made() {
    for kind in KINDS {
        let (browser, runs, _) = app(kind, WAIT);
        let page = browser.get("/renders").await;

        let first = browser.submit(&page).await;
        let second = browser.submit(&page).await;
        // As the client sends it, by Ajax.
        let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
        let form = [("bails-state", state.as_str()), ("bails-token", &token), ("save", "")];
        let third = browser.post(&page.action(), &form, &[("bails-ajax", "1")]).await;

        for answer in [&first, &second] {
            assert_eq!(answer.status, StatusCode::SEE_OTHER, "{kind:?}: {}", answer.body);
            assert_eq!(answer.location(), first.location(), "{kind:?}");
        }
        assert_eq!(third.ajax_redirect(), first.location(), "{kind:?}");
        assert_eq!(browser.count(first.location()).await, 10, "{kind:?}");
        assert_eq!(runs.count(), 1, "{kind:?}");
    }
}

#[tokio::test]
async fn an_ajax_event_sent_again_runs_once_and_goes_to_what_it_made() {
    for kind in KINDS {
        let (browser, runs, _) = app(kind, WAIT);
        let page = browser.get("/renders").await;
        let state = page.meta("bails-state");

        let first = browser.fire_with(&page, &state, "add.click", true).await;
        let second = browser.fire_with(&page, &state, "add.click", true).await;

        assert_eq!((first.status, second.status), (StatusCode::OK, StatusCode::OK));
        assert_eq!(second.ajax_redirect(), first.ajax_redirect(), "{kind:?}");
        assert_eq!(browser.count(&first.ajax_redirect()).await, 1, "{kind:?}");
        assert_eq!(runs.count(), 1, "{kind:?}");
    }
}

#[tokio::test]
async fn events_sent_at_once_from_one_render_run_once() {
    for kind in KINDS {
        let (browser, runs, _) = app(kind, WAIT);
        let page = browser.get("/renders").await;

        let (a, b, c, d) = tokio::join!(
            browser.fire(&page, "add.click"),
            browser.fire(&page, "add.click"),
            browser.fire(&page, "add.click"),
            browser.fire(&page, "add.click"),
        );

        for answer in [&a, &b, &c, &d] {
            assert_eq!(answer.status, StatusCode::SEE_OTHER, "{kind:?}: {}", answer.body);
            assert_eq!(answer.location(), a.location(), "{kind:?}");
        }
        assert_eq!(browser.count(a.location()).await, 1, "{kind:?}");
        assert_eq!(runs.count(), 1, "{kind:?}");
    }
}

#[tokio::test]
async fn two_renders_of_one_version_make_versions_that_never_overwrite_each_other() {
    for kind in KINDS {
        let (browser, runs, _) = app(kind, WAIT);
        let page = browser.get("/renders").await;
        let version = without_renders(&page.meta("bails-state"));
        // The same version again, as after the back button, a reload or in a duplicated tab: a render of its own.
        let tab = browser.get(&format!("/renders?s={version}")).await;
        assert_ne!(tab.meta("bails-state"), page.meta("bails-state"), "{kind:?}");
        assert_eq!(without_renders(&tab.meta("bails-state")), version, "{kind:?}");

        let added = browser.fire(&page, "add.click").await;
        let saved = browser.submit(&tab).await;

        assert_ne!(added.location(), saved.location(), "{kind:?}");
        assert_eq!(browser.count(added.location()).await, 1, "{kind:?}");
        assert_eq!(browser.count(saved.location()).await, 10, "{kind:?}");
        assert_eq!(browser.count(&format!("/renders?s={version}")).await, 0, "{kind:?}");
        assert_eq!(runs.count(), 2, "{kind:?}");
    }
}

#[tokio::test]
async fn an_event_without_a_render_of_the_sessions_has_expired() {
    let (browser, runs, _) = app(Kind::Spending, WAIT);
    let page = browser.get("/renders").await;
    let state = page.meta("bails-state");
    let (version, render) = state.split_once('~').expect("the state token carries the render");
    let stranger = Browser::new(browser.app.clone());
    let theirs = stranger.get("/renders").await.meta("bails-state");
    let (_, their_render) = theirs.split_once('~').unwrap();

    for (state, why) in [
        (version.to_owned(), "no render"),
        (format!("{version}~"), "an empty render"),
        (format!("{version}~{}", "A".repeat(32)), "a forged render"),
        (format!("{version}~{render}A"), "a longer render"),
        (format!("{version}~{their_render}"), "another session's render"),
    ] {
        let answer = browser.fire_with(&page, &state, "add.click", false).await;
        assert_eq!(answer.status, StatusCode::GONE, "{why}");
        let answer = browser.fire_with(&page, &state, "add.click", true).await;
        assert_eq!(answer.body, r#"{"v":1,"reload":true}"#, "{why}");
    }
    let link = page.link("add.click").replace(&state, version);
    assert_eq!(
        browser.get(&link).await.status,
        StatusCode::GONE,
        "a link without its render"
    );
    assert_eq!(runs.count(), 0);

    // The page's own render is still unspent.
    let answer = browser.fire(&page, "add.click").await;
    assert_eq!(browser.count(answer.location()).await, 1);
    assert_eq!(runs.count(), 1);
}

#[tokio::test]
async fn an_event_sent_again_goes_where_the_first_sent_the_browser() {
    for kind in KINDS {
        let (browser, runs, _) = app(kind, WAIT);
        let page = browser.get("/renders").await;
        let state = page.meta("bails-state");

        let first = browser.fire(&page, "away.click").await;
        let second = browser.get(&page.link("away.click")).await;
        let third = browser.fire_with(&page, &state, "away.click", true).await;

        assert_eq!(first.location(), "/done", "{kind:?}");
        assert_eq!(second.location(), "/done", "{kind:?}");
        assert_eq!(third.ajax_redirect(), "/done", "{kind:?}");
        assert_eq!(runs.count(), 1, "{kind:?}");
    }
}

#[tokio::test]
async fn after_an_event_failed_the_next_of_its_render_runs_as_a_try_again() {
    for kind in KINDS {
        let (browser, runs, _) = app(kind, WAIT);
        let page = browser.get("/renders").await;
        let first = browser.fire(&page, "add.click").await;
        let page = browser.get(first.location()).await;

        let failed = browser.get(&page.link("fail.click")).await;
        let again = browser.get(&page.link("fail.click")).await;
        assert_eq!(failed.status, StatusCode::INTERNAL_SERVER_ERROR, "{kind:?}");
        assert_eq!(
            again.status,
            StatusCode::INTERNAL_SERVER_ERROR,
            "{kind:?}: it ran again"
        );

        // Another event of the page, as the next click after the error, runs from the page as it was.
        let added = browser.fire(&page, "add.click").await;
        assert_eq!(added.status, StatusCode::SEE_OTHER, "{kind:?}: {}", added.body);
        assert_eq!(browser.count(added.location()).await, 2, "{kind:?}");
        // Once one ran, the render's next events go where it went.
        let twice = browser.fire(&page, "add.click").await;
        assert_eq!(twice.location(), added.location(), "{kind:?}");
        let ajax = browser
            .fire_with(&page, &page.meta("bails-state"), "add.click", true)
            .await;
        assert_eq!(ajax.ajax_redirect(), added.location(), "{kind:?}");
        assert_eq!(runs.count(), 4, "{kind:?}: add, fail, fail and add");
    }
}

#[tokio::test]
async fn after_an_ajax_answer_failed_the_next_event_of_its_render_goes_to_the_version_its_handler_made() {
    for kind in KINDS {
        let (browser, runs, _) = app(kind, WAIT);
        let page = browser.get("/renders").await;
        let state = page.meta("bails-state");

        // The handler ran and its version was saved, then its answer failed: it does not run again.
        let lost = browser.fire_with(&page, &state, "lost.click", true).await;
        assert!(
            lost.status.is_server_error() || lost.status.is_client_error(),
            "{kind:?}: {}",
            lost.status
        );
        let added = browser.fire_with(&page, &state, "add.click", true).await;

        assert_eq!(browser.count(&added.ajax_redirect()).await, 1000, "{kind:?}");
        assert_eq!(runs.count(), 1, "{kind:?}");
    }
}

#[tokio::test]
async fn an_event_sent_again_while_the_first_is_still_saving_waits_for_it() {
    for kind in [Kind::Spending, Kind::Forgetful] {
        let (browser, runs, lights) = app(kind, WAIT);
        let page = browser.get("/renders").await;
        lights.arm();

        let (first, second) = tokio::join!(browser.fire(&page, "add.click"), async {
            lights.holding().await;
            let (second, ()) = tokio::join!(browser.fire(&page, "add.click"), async {
                tokio::time::sleep(Duration::from_millis(100)).await;
                lights.release();
            });
            second
        });

        assert_eq!(second.location(), first.location(), "{kind:?}");
        assert_eq!(browser.count(first.location()).await, 1, "{kind:?}");
        assert_eq!(runs.count(), 1, "{kind:?}");
    }
}

#[tokio::test]
async fn an_event_sent_again_while_the_first_takes_too_long_goes_to_a_copy_with_a_warning() {
    for kind in [Kind::Spending, Kind::Forgetful] {
        let (browser, runs, lights) = app(kind, Duration::from_millis(200));
        let page = browser.get("/renders").await;
        lights.arm();

        let (first, second) = tokio::join!(browser.fire(&page, "add.click"), async {
            lights.holding().await;
            let second = browser.fire(&page, "add.click").await;
            lights.release();
            second
        });

        assert_eq!(
            (first.status, second.status),
            (StatusCode::SEE_OTHER, StatusCode::SEE_OTHER)
        );
        assert_ne!(second.location(), first.location(), "{kind:?}");
        let copy = browser.get(second.location()).await;
        assert_eq!(copy.count(), 0, "{kind:?}: the page as it was");
        assert!(
            copy.body.contains("Your earlier request is still being processed."),
            "{kind:?}: {}",
            copy.body
        );
        let made = browser.get(first.location()).await;
        assert_eq!(made.count(), 1, "{kind:?}");
        assert!(!made.body.contains("still being processed"), "{kind:?}");
        assert_eq!(runs.count(), 1, "{kind:?}");

        // From the copy, the event runs.
        let from_copy = browser.fire(&copy, "add.click").await;
        assert_eq!(browser.count(from_copy.location()).await, 1, "{kind:?}");
        assert_eq!(runs.count(), 2, "{kind:?}");
    }
}
