//! Each render's events count once (#176): the state token of a render's events carries its id, signed for the
//! session, and the application spends it before the event's handler runs. A link followed twice, a form sent twice,
//! an Ajax event sent again, or several sent at once, run their handler once, and every one of them goes to what the
//! first made; two renders of one version, after the back button or in two tabs, make versions that never overwrite
//! each other. After an event that failed before its version was saved, the next of its render runs, as a try again;
//! after one that failed later, it goes to that version.
//!
//! An event that changed nothing and told nothing, on a page that shows no message, saves no version (#218): the store
//! keeps the one it came from, and its render's later events go there, as to what it made. A render made longer than
//! the state's time to live ago has expired, as a version may live longer than its render is remembered, and so has one
//! a store, or the application's memory, forgot for their number.
//!
//! The tests run with each kind of store: one that spends renders itself, a [`SealedStore`], and one on the server that
//! does not, whose renders the application spends in its memory; and a [`SealedStore`] whose renders the application
//! spends in a [`SpentSet`] (#198), which two servers share, so a double submit whose requests reach both runs once.

mod capture;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bails::form::{FeedbackPanel, SentTwice};
use bails::push::Timer;
use bails::{
    App, BoxFuture, Button, Component, ComponentExt, EventContext, Form, Handle, InstanceId, Label, Link, MemoryStore,
    Mode, Page, PageContext, RenderKey, Result, SealedStore, SealingKey, SessionId, Spend, SpentId, SpentSet, StateKey,
    StateStore, StateToken, StoredState, template,
};
use bails_test::without_renders;
use bytes::Bytes;
use http::header::{CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE};
use http::{HeaderMap, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

const COUNT: Handle = Handle::new();

// The pages.

#[template("templates/renders.html")]
struct RendersView;

#[derive(Default, Serialize, Deserialize)]
struct Tally {
    count: u32,
    /// Makes the state's token larger than what the application notes of a version (#198).
    padding: String,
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
            count: Label::new(|tally: &Tally| tally.count).handle(COUNT),
            add: Link::new(|tally: &mut Tally, cx| {
                ran(cx);
                tally.count += 1;
            }),
            // Adds one and updates the count by Ajax, as the benchmark's rows do (#388).
            bump: Link::new(|tally: &mut Tally, cx| {
                ran(cx);
                tally.count += 1;
                cx.add(&COUNT);
            }),
            grow: Link::new(|tally: &mut Tally, cx| {
                ran(cx);
                tally.count += 1;
                tally.padding = "x".repeat(4096);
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
                cx.add_path("nowhere");
            }),
            // The handlers that leave the page as it was (#218): one that changes nothing, one whose answer fails
            // as `lost`'s; and those that make a version all the same: one that tells something, one that renews the
            // session, one that sends the browser away.
            same: Link::new(|_: &mut Tally, cx| {
                ran(cx);
                cx.add(&COUNT);
            }),
            stray: Link::new(|_: &mut Tally, cx| {
                ran(cx);
                cx.add_path("nowhere");
            }),
            note: Link::new(|_: &mut Tally, cx| {
                ran(cx);
                cx.info("Noted.");
            }),
            renew: Link::new(|_: &mut Tally, cx| {
                ran(cx);
                cx.renew_session();
            }),
            leave: Link::new(|_: &mut Tally, cx| {
                ran(cx);
                cx.redirect::<DonePage>(()).expect("the page is mounted");
            }),
            form: Form::new(renders_view::Form {
                save: Button::new(|tally: &mut Tally, cx| {
                    ran(cx);
                    tally.count += 10;
                }),
            }),
            refusing: Form::new(renders_view::Refusing {
                save: Button::new(|tally: &mut Tally, cx| {
                    ran(cx);
                    tally.count += 10;
                }),
            })
            .sent_twice(SentTwice::Refused),
            running: Form::new(renders_view::Running {
                save: Button::new(|tally: &mut Tally, cx| {
                    ran(cx);
                    tally.count += 10;
                }),
            })
            .sent_twice(SentTwice::Runs),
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
    /// A store that keeps the state in the page, whose renders the application spends in a [`SpentSet`].
    Shared,
}

const KINDS: [Kind; 4] = [Kind::Spending, Kind::Sealed, Kind::Forgetful, Kind::Shared];

/// A store whose next save or keep (#218), once armed, waits until it is released: an event that takes long. It counts
/// its saves.
struct Gate {
    store: Box<dyn StateStore>,
    spends: bool,
    lights: Lights,
}

#[derive(Clone, Default)]
struct Lights {
    armed: Arc<AtomicBool>,
    holding: Arc<AtomicBool>,
    released: Arc<AtomicBool>,
    saves: Arc<AtomicUsize>,
    versions: Arc<Mutex<Versions>>,
}

/// The tokens a [`Gate`] answered with, and those of them that expired when the test said, not by the clock (#1570).
#[derive(Default)]
struct Versions {
    live: HashSet<StateToken>,
    expired: HashSet<StateToken>,
}

impl Lights {
    /// How many versions the store saved.
    fn saves(&self) -> usize {
        self.saves.load(Ordering::SeqCst)
    }

    /// Expires every version saved or kept so far.
    fn expire(&self) {
        let mut versions = self.versions.lock().unwrap();
        let live = std::mem::take(&mut versions.live);
        versions.expired.extend(live);
    }

    fn has_expired(&self, token: &StateToken) -> bool {
        self.versions.lock().unwrap().expired.contains(token)
    }

    /// Notes `token` as one of a live version.
    fn made(&self, token: &StateToken) {
        self.versions.lock().unwrap().live.insert(token.clone());
    }

    /// Holds a save or a keep while armed, until released.
    async fn hold(&self) {
        if self.armed.swap(false, Ordering::SeqCst) {
            self.holding.store(true, Ordering::SeqCst);
            while !self.released.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        }
    }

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
    fn instance_of(&self, session: &SessionId, token: &StateToken) -> Option<InstanceId> {
        self.store.instance_of(session, token)
    }

    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        Box::pin(async move {
            self.lights.hold().await;
            self.lights.saves.fetch_add(1, Ordering::SeqCst);
            let token = self.store.save(key, state, ttl).await?;
            self.lights.made(&token);
            Ok(token)
        })
    }

    fn keep<'a>(
        &'a self,
        render: &'a RenderKey,
        token: &'a StateToken,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<StateToken>>> {
        Box::pin(async move {
            self.lights.hold().await;
            if self.lights.has_expired(token) {
                return Ok(None);
            }
            let kept = self.store.keep(render, token, ttl).await?;
            if let Some(token) = &kept {
                self.lights.made(token);
            }
            Ok(kept)
        })
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        Box::pin(async move {
            if self.lights.has_expired(token) {
                return Ok(None);
            }
            self.store.load(session, token).await
        })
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
    app_with(kind, stale_wait, |builder| builder)
}

/// As [`app`], with what `set` sets on its builder.
fn app_with(
    kind: Kind,
    stale_wait: Duration,
    set: impl FnOnce(bails::AppBuilder) -> bails::AppBuilder,
) -> (Browser, Runs, Lights) {
    let runs = Runs::default();
    let lights = Lights::default();
    let gate = |store: Box<dyn StateStore>, spends| Gate {
        store,
        spends,
        lights: lights.clone(),
    };
    let builder = set(builder(&runs, stale_wait, Mode::Development));
    let app = match kind {
        Kind::Spending => builder.store(gate(Box::new(MemoryStore::new()), true)),
        Kind::Sealed => builder.store(gate(Box::new(sealed(&SealingKey::generate(1))), false)),
        Kind::Forgetful => builder.store(gate(Box::new(MemoryStore::new()), false)),
        Kind::Shared => builder
            .store(gate(Box::new(sealed(&SealingKey::generate(1))), false))
            .spent_set(Set::default()),
    }
    .build();
    (Browser::new(app), runs, lights)
}

/// An application's builder with the pages, whose handlers count their runs in `runs`.
fn builder(runs: &Runs, stale_wait: Duration, mode: Mode) -> bails::AppBuilder {
    App::builder()
        .mount::<RendersPage>("/renders")
        .mount::<DonePage>("/done")
        .extension(runs.clone())
        .extension(Timer::new(|duration| Box::pin(tokio::time::sleep(duration))))
        .stale_wait(stale_wait)
        .mode(mode)
}

fn sealed(key: &SealingKey) -> SealedStore {
    SealedStore::signed(vec![key.clone()])
}

/// A [`SpentSet`] in memory, which its clones share, as servers share one in Redis or a database.
#[derive(Clone, Default)]
struct Set {
    marks: Arc<Mutex<HashMap<SpentId, Option<Bytes>>>>,
    /// Whether it fails, as when its server is down.
    down: Arc<AtomicBool>,
}

impl Set {
    fn check(&self) -> Result<()> {
        if self.down.load(Ordering::SeqCst) {
            return Err(bails::Error::new(
                bails::ErrorKind::Internal,
                "connection refused by spent-set.internal:6379",
            ));
        }
        Ok(())
    }
}

impl SpentSet for Set {
    fn spend<'a>(&'a self, id: &'a SpentId, _ttl: Duration) -> BoxFuture<'a, Result<bool>> {
        Box::pin(async move {
            self.check()?;
            let mut marks = self.marks.lock().unwrap();
            let first = !marks.contains_key(id);
            marks.entry(id.clone()).or_insert(None);
            Ok(first)
        })
    }

    fn note<'a>(&'a self, id: &'a SpentId, note: Bytes, _ttl: Duration) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            self.check()?;
            if let Some(kept) = self.marks.lock().unwrap().get_mut(id) {
                *kept = Some(note);
            }
            Ok(())
        })
    }

    fn noted<'a>(&'a self, id: &'a SpentId) -> BoxFuture<'a, Result<Option<Bytes>>> {
        Box::pin(async move {
            self.check()?;
            Ok(self.marks.lock().unwrap().get(id).cloned().flatten())
        })
    }
}

/// Two servers of one application, with a [`SealedStore`] each, of the same key, and the same secret; sharing `set`,
/// when given. Their handlers count their runs in the same [`Runs`].
fn servers(set: Option<&Set>, stale_wait: Duration) -> (App, App, Runs, SealingKey) {
    let runs = Runs::default();
    let key = SealingKey::generate(1);
    let secret = [7; 32];
    let server = || {
        let builder = builder(&runs, stale_wait, Mode::Development)
            .secret(secret)
            .store(sealed(&key));
        match set {
            Some(set) => builder.spent_set(set.clone()),
            None => builder,
        }
        .build()
    };
    let (one, two) = (server(), server());
    (one, two, runs, key)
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
    /// Where the answer sends the browser: the version, without what asks for links that hold a long token (#999).
    fn location(&self) -> &str {
        let location = self
            .headers
            .get(LOCATION)
            .unwrap_or_else(|| panic!("no redirect but {}: {}", self.status, self.body))
            .to_str()
            .unwrap();
        location.strip_suffix("&bails-links=1").unwrap_or(location)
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

    /// The same browser, with its cookies, sending its requests to another server, `app`.
    fn to(&self, app: &App) -> Self {
        Self {
            app: app.clone(),
            cookie: Mutex::new(self.cookie.lock().unwrap().clone()),
        }
    }

    /// The same browser, which brings the cookie `pair` too.
    fn with_cookie(&self, pair: &str) -> Self {
        let mine = self.cookie.lock().unwrap().clone().expect("a session");
        Self {
            app: self.app.clone(),
            cookie: Mutex::new(Some(format!("{mine}; {pair}"))),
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

    /// The answer to `url`, or the page with links that hold its long token, where a browser without the client goes
    /// from there at once (#999).
    async fn get(&self, url: &str) -> Answer {
        let answer = self.send(Request::get(url), String::new()).await;
        match answer
            .body
            .split_once("<noscript><meta http-equiv=\"refresh\" content=\"0;url=")
        {
            Some((_, rest)) => {
                let url = rest.split('"').next().unwrap().replace("&amp;", "&");
                self.send(Request::get(url), String::new()).await
            }
            None => answer,
        }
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

    /// Sends the form at `form` of `page` with its button, as a browser does without the client.
    async fn submit_to(&self, page: &Answer, form: &str) -> Answer {
        let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
        self.post(
            &format!("/renders?e={form}.submit"),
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
async fn an_event_sent_as_the_page_is_left_saves_over_its_version_and_spends_no_render() {
    for kind in KINDS {
        let (browser, runs, _) = app(kind, WAIT);
        let page = browser.get("/renders").await;
        let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
        let url = format!("/renders?s={}", without_renders(&state));
        let form = [
            ("bails-state", state.as_str()),
            ("bails-token", token.as_str()),
            ("bails-leaving", "1"),
        ];
        let ajax = [("bails-ajax", "1")];

        let left = browser.post("/renders?e=bump.click", &form, &ajax).await;
        assert_eq!(left.status, StatusCode::OK, "{kind:?}: {}", left.body);
        assert_eq!(browser.count(&url).await, 1, "{kind:?}");

        // The page stayed after all: its render is not spent.
        let added = browser.fire(&page, "add.click").await;
        assert_eq!(browser.count(added.location()).await, 2, "{kind:?}");
        assert_eq!(runs.count(), 2, "{kind:?}");

        // The call on its way as the page was left spent the render: what goes after it is kept all the same.
        browser.post("/renders?e=bump.click", &form, &ajax).await;
        assert_eq!(browser.count(&url).await, 2, "{kind:?}");

        let forged = [
            ("bails-state", state.as_str()),
            ("bails-token", "no"),
            ("bails-leaving", "1"),
        ];
        let refused = browser.post("/renders?e=bump.click", &forged, &ajax).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{kind:?}");

        // Where its handler sends the browser is nobody's to follow, and the page stays what its URL shows.
        let away = browser.post("/renders?e=away.click", &form, &ajax).await;
        assert_eq!(away.status, StatusCode::OK, "{kind:?}: {}", away.body);
        assert_eq!(browser.count(&url).await, 1002, "{kind:?}");
    }
}

#[tokio::test]
async fn a_page_asked_for_again_waits_for_the_event_sent_as_it_was_left() {
    for kind in KINDS {
        let (browser, _, lights) = app(kind, WAIT);
        let page = browser.get("/renders").await;
        let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
        let url = format!("/renders?s={}", without_renders(&state));
        let form = [
            ("bails-state", state.as_str()),
            ("bails-token", token.as_str()),
            ("bails-leaving", "1"),
        ];
        lights.arm();

        let (left, count, ()) = tokio::join!(
            browser.post("/renders?e=bump.click", &form, &[("bails-ajax", "1")]),
            async {
                lights.holding().await;
                browser.count(&url).await
            },
            async {
                lights.holding().await;
                tokio::time::sleep(Duration::from_millis(50)).await;
                lights.release();
            },
        );

        assert_eq!(left.status, StatusCode::OK, "{kind:?}: {}", left.body);
        assert_eq!(count, 1, "{kind:?}");
    }
}

#[tokio::test]
async fn the_events_a_page_sends_at_once_as_it_is_left_are_all_kept() {
    const EVENTS: u32 = 4;
    for kind in KINDS {
        let (browser, runs, lights) = app(kind, WAIT);
        let page = browser.get("/renders").await;
        let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
        let url = format!("/renders?s={}", without_renders(&state));
        let form = [
            ("bails-state", state.as_str()),
            ("bails-token", token.as_str()),
            ("bails-leaving", "1"),
        ];
        // The first is held as it saves, so the others come while it runs, and the page is asked for again.
        lights.arm();

        let (left, count, ()) = tokio::join!(
            futures_util::future::join_all((0..EVENTS).map(|_| browser.post(
                "/renders?e=bump.click",
                &form,
                &[("bails-ajax", "1")]
            ))),
            async {
                lights.holding().await;
                browser.count(&url).await
            },
            async {
                lights.holding().await;
                tokio::time::sleep(Duration::from_millis(50)).await;
                lights.release();
            },
        );

        for left in left {
            assert_eq!(left.status, StatusCode::OK, "{kind:?}: {}", left.body);
        }
        assert_eq!(count, EVENTS, "{kind:?}");
        assert_eq!(runs.count(), EVENTS as usize, "{kind:?}");
    }
}

#[tokio::test]
async fn a_page_asked_for_again_before_the_events_sent_as_it_was_left_come_waits_for_those_its_cookie_names() {
    for kind in KINDS {
        let (browser, _, _) = app(kind, WAIT);
        let page = browser.get("/renders").await;
        let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
        let url = format!("/renders?s={}", without_renders(&state));
        let form = |id| {
            [
                ("bails-state", state.as_str()),
                ("bails-token", token.as_str()),
                ("bails-leaving", "1"),
                ("bails-leaving-id", id),
            ]
        };
        let ajax = [("bails-ajax", "1")];
        let again = browser.with_cookie("bails-leaving=one.two");
        let (one, two) = (form("one"), form("two"));

        let (count, ()) = tokio::join!(again.count(&url), async {
            tokio::time::sleep(Duration::from_millis(30)).await;
            browser.post("/renders?e=bump.click", &one, &ajax).await;
            tokio::time::sleep(Duration::from_millis(30)).await;
            browser.post("/renders?e=bump.click", &two, &ajax).await;
        });
        assert_eq!(count, 2, "{kind:?}");

        // Those that came hold nothing any more, and one that never comes holds the page a moment only.
        let asked = Instant::now();
        assert_eq!(again.count(&url).await, 2, "{kind:?}");
        assert!(asked.elapsed() < Duration::from_millis(500), "{kind:?}");
        assert_eq!(
            browser.with_cookie("bails-leaving=lost").count(&url).await,
            2,
            "{kind:?}"
        );
        assert!(asked.elapsed() < Duration::from_secs(5), "{kind:?}");
    }
}

#[tokio::test]
async fn a_page_left_again_and_again_shows_the_last_of_it_under_each_of_its_urls() {
    for kind in KINDS {
        let (browser, _, _) = app(kind, WAIT);
        let ajax = [("bails-ajax", "1")];
        let state = browser.get("/renders").await.meta("bails-state");
        let url = format!("/renders?s={}", without_renders(&state));
        let mut urls = vec![url.clone()];
        // More than the versions left that a session keeps, each from the page as the reload before showed it.
        for count in 1..=20 {
            let page = browser.get(urls.last().unwrap()).await;
            let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
            let form = [
                ("bails-state", state.as_str()),
                ("bails-token", token.as_str()),
                ("bails-leaving", "1"),
            ];
            let left = browser.post("/renders?e=bump.click", &form, &ajax).await;
            assert_eq!(left.status, StatusCode::OK, "{kind:?}: {}", left.body);
            if count <= 10 {
                assert_eq!(browser.count(&url).await, count, "{kind:?}");
            }
            let shown = browser.get(urls.last().unwrap()).await;
            assert_eq!(shown.count(), count, "{kind:?}");
            urls.push(format!("/renders?s={}", without_renders(&shown.meta("bails-state"))));
        }
        for url in &urls[10..] {
            assert_eq!(browser.count(url).await, 20, "{kind:?}");
        }
    }
}

/// The id of the render the state token of an event carries: the first 8 bytes of the base64url after its `~`.
fn render_id(state: &str) -> u64 {
    let (_, render) = state.rsplit_once('~').expect("the state token carries the render");
    let bits = render.bytes().take(11).fold(0u128, |bits, byte| {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => panic!("not base64url: {render}"),
        };
        (bits << 6) | u128::from(value)
    });
    (bits >> 2) as u64
}

#[tokio::test]
async fn ajax_events_one_after_the_other_each_update_the_page_from_the_version_they_came_from() {
    // Several renders of the page in each millisecond, each from the answer before: two that shared an id took the
    // second's event for a double submit of the first, which sent the browser to what the first made (#388).
    const EVENTS: u32 = 300;
    for kind in KINDS {
        let (browser, runs, _) = app(kind, WAIT);
        let page = browser.get("/renders").await;
        let mut state = page.meta("bails-state");
        let mut renders = std::collections::HashSet::from([render_id(&state)]);
        for count in 1..=EVENTS {
            let bumped = browser.fire_with(&page, &state, "bump.click", true).await;
            assert_eq!(bumped.status, StatusCode::OK, "{kind:?}: {}", bumped.body);
            let answer: serde_json::Value = serde_json::from_str(&bumped.body).expect("JSON");
            let updates = answer["updates"].as_array();
            assert!(
                updates.is_some_and(|updates| updates.len() == 1
                    && updates[0]["html"]
                        .as_str()
                        .is_some_and(|html| html.contains(&format!(">{count}<")))),
                "{kind:?}: event {count} from {state}: {answer}"
            );
            state = answer["state"].as_str().expect("the events' state token").to_owned();
            assert!(
                renders.insert(render_id(&state)),
                "{kind:?}: event {count} was answered with the id of a render made before: {state}"
            );
        }
        assert_eq!(runs.count(), EVENTS as usize, "{kind:?}");
        assert_eq!(
            browser.count(&format!("/renders?s={}", without_renders(&state))).await,
            EVENTS,
            "{kind:?}"
        );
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

/// A store that keeps every version for an hour, whatever time to live it is given: as a version an event left as it
/// was is kept on and on (#218).
struct Lasting(Box<dyn StateStore>);

impl StateStore for Lasting {
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, _ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        self.0.save(key, state, Duration::from_secs(3600))
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        self.0.load(session, token)
    }

    fn spends_renders(&self) -> bool {
        self.0.spends_renders()
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, _ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        self.0.spend(render, Duration::from_secs(3600))
    }

    fn keep<'a>(
        &'a self,
        render: &'a RenderKey,
        token: &'a StateToken,
        _ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<StateToken>>> {
        self.0.keep(render, token, Duration::from_secs(3600))
    }
}

#[tokio::test]
async fn a_render_made_longer_than_the_states_time_to_live_ago_has_expired_while_its_version_lives_on() {
    for kind in KINDS {
        let runs = Runs::default();
        let ttl = Duration::from_millis(300);
        let builder = builder(&runs, WAIT, Mode::Development).state_ttl(ttl);
        let lasting = |store: Box<dyn StateStore>| Lasting(store);
        let app = match kind {
            Kind::Spending => builder.store(lasting(Box::new(MemoryStore::new()))),
            Kind::Sealed => builder.store(lasting(Box::new(sealed(&SealingKey::generate(1))))),
            Kind::Forgetful => builder.store(Lasting(Box::new(Gate {
                store: Box::new(MemoryStore::new()),
                spends: false,
                lights: Lights::default(),
            }))),
            Kind::Shared => builder
                .store(lasting(Box::new(sealed(&SealingKey::generate(1)))))
                .spent_set(Set::default()),
        }
        .build();
        let browser = Browser::new(app);
        let page = browser.get("/renders").await;
        let state = page.meta("bails-state");
        tokio::time::sleep(ttl + Duration::from_millis(100)).await;

        let answer = browser.fire_with(&page, &state, "add.click", false).await;
        assert_eq!(answer.status, StatusCode::GONE, "{kind:?}: {}", answer.body);
        let answer = browser.fire_with(&page, &state, "add.click", true).await;
        assert_eq!(answer.body, r#"{"v":1,"reload":true}"#, "{kind:?}");
        assert_eq!(runs.count(), 0, "{kind:?}");

        // The same version, rendered anew, takes events: it was not its version that expired.
        let version = without_renders(&state);
        let added = loop {
            let asked = Instant::now();
            let again = browser.get(&format!("/renders?s={version}")).await;
            assert_eq!(again.status, StatusCode::OK, "{kind:?}");
            let added = browser.fire(&again, "add.click").await;
            // A stalled machine let this render expire too: rendered once more (#1570).
            if added.status != StatusCode::GONE || asked.elapsed() < ttl {
                break added;
            }
        };
        assert_eq!(browser.count(added.location()).await, 1, "{kind:?}");
        assert_eq!(runs.count(), 1, "{kind:?}");
    }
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
    for kind in KINDS {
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
    for kind in KINDS {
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

// A form's submit sent twice (#1043).

const ALREADY_SENT: &str = "This form was already sent. Check it before you send it again.";

#[tokio::test]
async fn a_form_that_refuses_a_submit_sent_twice_runs_once_and_says_so() {
    for kind in KINDS {
        let (browser, runs, _) = app(kind, WAIT);
        let page = browser.get("/renders").await;

        let first = browser.submit_to(&page, "refusing").await;
        let second = browser.submit_to(&page, "refusing").await;
        let third = browser.submit_to(&page, "refusing").await;

        let made = browser.get(first.location()).await;
        assert_eq!(made.count(), 10, "{kind:?}");
        assert!(!made.body.contains(ALREADY_SENT), "{kind:?}: {}", made.body);
        for answer in [&second, &third] {
            assert_eq!(answer.status, StatusCode::SEE_OTHER, "{kind:?}: {}", answer.body);
            let refused = browser.get(answer.location()).await;
            assert_eq!(refused.count(), 10, "{kind:?}");
            assert_eq!(
                refused.body.matches(ALREADY_SENT).count(),
                1,
                "{kind:?}: {}",
                refused.body
            );
        }
        assert_eq!(runs.count(), 1, "{kind:?}");

        // From the page that says so, the form goes again.
        let page = browser.get(third.location()).await;
        let again = browser.submit_to(&page, "refusing").await;
        let again = browser.get(again.location()).await;
        assert_eq!(again.count(), 20, "{kind:?}");
        assert!(!again.body.contains(ALREADY_SENT), "{kind:?}");
    }
}

#[tokio::test]
async fn a_form_refuses_the_submit_its_page_says_is_sent_twice_and_one_that_does_not_ignores_it() {
    let (browser, runs, _) = app(Kind::Spending, WAIT);
    let page = browser.get("/renders").await;
    let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
    let fields = [
        ("bails-state", state.as_str()),
        ("bails-token", &token),
        ("save", ""),
        (bails::ajax::SENT_TWICE_FIELD, "1"),
    ];

    let refused = browser.post("/renders?e=refusing.submit", &fields, &[]).await;
    let refused = browser.get(refused.location()).await;
    assert!(refused.body.contains(ALREADY_SENT), "{}", refused.body);
    assert_eq!(runs.count(), 0);

    let page = browser.get("/renders").await;
    let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
    let fields = [
        ("bails-state", state.as_str()),
        ("bails-token", &token),
        ("save", ""),
        (bails::ajax::SENT_TWICE_FIELD, "1"),
    ];
    let taken = browser.post(&page.action(), &fields, &[]).await;
    assert_eq!(browser.count(taken.location()).await, 10);
    assert_eq!(runs.count(), 1);
}

#[tokio::test]
async fn a_form_that_runs_each_submit_runs_one_sent_again_on_what_the_one_before_made() {
    for kind in KINDS {
        let (browser, runs, _) = app(kind, WAIT);
        let page = browser.get("/renders").await;
        let send = || browser.submit_to(&page, "running");

        let (a, b, c) = tokio::join!(send(), send(), send());

        let mut counts = Vec::new();
        for answer in [&a, &b, &c] {
            assert_eq!(answer.status, StatusCode::SEE_OTHER, "{kind:?}: {}", answer.body);
            counts.push(browser.count(answer.location()).await);
        }
        counts.sort_unstable();
        assert_eq!(counts, [10, 20, 30], "{kind:?}");
        assert_eq!(runs.count(), 3, "{kind:?}");

        // Another form's submit of that render is answered as the first.
        let other = browser.submit(&page).await;
        assert_eq!(browser.count(other.location()).await, 10, "{kind:?}");
        assert_eq!(runs.count(), 3, "{kind:?}");
    }
}

#[tokio::test]
async fn a_submit_sent_more_often_than_its_form_takes_runs_no_more() {
    let (browser, runs, _) = app(Kind::Shared, WAIT);
    let page = browser.get("/renders").await;

    for _ in 0..20 {
        let answer = browser.submit_to(&page, "running").await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    }

    assert_eq!(runs.count(), 17);
}

// Events that change nothing (#218).

/// The page after `times` clicks of `add`, each from the version the last made, with the answer of the last.
async fn added(browser: &Browser, times: u32) -> (Answer, Answer) {
    let mut page = browser.get("/renders").await;
    let mut added = None;
    for _ in 0..times {
        let answer = browser.fire(&page, "add.click").await;
        page = browser.get(answer.location()).await;
        added = Some(answer);
    }
    (added.expect("a click"), page)
}

#[tokio::test]
async fn an_event_that_changed_nothing_saves_no_version_and_its_render_goes_on_to_the_one_it_came_from() {
    for kind in KINDS {
        let (browser, runs, lights) = app(kind, WAIT);
        let (added, page) = added(&browser, 1).await;
        let saves = lights.saves();

        let same = browser.fire(&page, "same.click").await;
        assert_eq!(same.location(), added.location(), "{kind:?}: the version it came from");
        assert_eq!(lights.saves(), saves, "{kind:?}: nothing saved");

        // Its render was spent: sent again, by a form, a link or Ajax, it goes there without running.
        let again = browser.fire(&page, "same.click").await;
        let link = browser.get(&page.link("same.click")).await;
        let ajax = browser
            .fire_with(&page, &page.meta("bails-state"), "same.click", true)
            .await;
        assert_eq!(again.location(), added.location(), "{kind:?}");
        assert_eq!(link.location(), added.location(), "{kind:?}");
        assert_eq!(ajax.ajax_redirect(), added.location(), "{kind:?}");
        assert_eq!(runs.count(), 2, "{kind:?}: add, then same once");
        assert_eq!(lights.saves(), saves, "{kind:?}");

        // Shown again, the version renders anew, and its events run.
        let shown = browser.get(same.location()).await;
        assert_ne!(
            shown.meta("bails-state"),
            page.meta("bails-state"),
            "{kind:?}: a render of its own"
        );
        let more = browser.fire(&shown, "add.click").await;
        assert_eq!(browser.count(more.location()).await, 2, "{kind:?}");
        assert_eq!(runs.count(), 3, "{kind:?}");
    }
}

#[tokio::test]
async fn an_ajax_event_that_changed_nothing_answers_with_the_version_it_came_from_and_a_new_render() {
    for kind in KINDS {
        let (browser, runs, lights) = app(kind, WAIT);
        let (added, page) = added(&browser, 1).await;
        let (state, saves) = (page.meta("bails-state"), lights.saves());

        let same = browser.fire_with(&page, &state, "same.click", true).await;
        let answer: serde_json::Value = serde_json::from_str(&same.body).expect("JSON");
        let next = answer["state"].as_str().expect("the events' state token");
        let url = match answer["base"].as_str() {
            // A long token comes once, in the state (#999).
            Some(base) => format!("{base}?s={}", next.rsplit_once('~').unwrap().0),
            None => answer["url"].as_str().expect("a URL").to_owned(),
        };
        assert_eq!(url, added.location(), "{kind:?}: {}", same.body);
        assert_ne!(next, state, "{kind:?}: the answer's render is new");
        assert_eq!(
            without_renders(next),
            without_renders(&state),
            "{kind:?}: of the same version"
        );
        assert_eq!(lights.saves(), saves, "{kind:?}");

        // The answer's render takes the next event.
        let more = browser.fire_with(&page, next, "add.click", false).await;
        assert_eq!(browser.count(more.location()).await, 2, "{kind:?}");
        assert_eq!(runs.count(), 3, "{kind:?}");
    }
}

#[tokio::test]
async fn an_event_that_tells_something_renews_the_session_or_sends_the_browser_away_saves_a_version() {
    for kind in KINDS {
        let (browser, runs, lights) = app(kind, WAIT);
        let (added, page) = added(&browser, 1).await;
        let saves = lights.saves();

        let noted = browser.fire(&page, "note.click").await;
        assert_ne!(noted.location(), added.location(), "{kind:?}");
        let shown = browser.get(noted.location()).await;
        assert!(shown.body.contains("Noted."), "{kind:?}: {}", shown.body);
        assert_eq!(lights.saves(), saves + 1, "{kind:?}: its feedback is in the version");

        // The next event shows the message no more: the page is not as it was.
        let cleared = browser.fire(&shown, "same.click").await;
        assert_ne!(cleared.location(), noted.location(), "{kind:?}");
        assert_eq!(lights.saves(), saves + 2, "{kind:?}");
        let cleared = browser.get(cleared.location()).await;
        assert!(!cleared.body.contains("Noted."), "{kind:?}");
        let kept = browser.fire(&cleared, "same.click").await;
        assert_eq!(lights.saves(), saves + 2, "{kind:?}: then as it was");
        let cleared = browser.get(kept.location()).await;

        let left = browser.fire(&cleared, "leave.click").await;
        assert_eq!(left.location(), "/done", "{kind:?}");
        assert_eq!(lights.saves(), saves + 3, "{kind:?}: where it went is in the version");
        assert_eq!(
            browser.fire(&cleared, "leave.click").await.location(),
            "/done",
            "{kind:?}: sent again, it goes there too"
        );

        let shown = browser.get(kept.location()).await;
        let renewed = browser.fire(&shown, "renew.click").await;
        assert_eq!(renewed.status, StatusCode::SEE_OTHER, "{kind:?}: {}", renewed.body);
        assert_eq!(lights.saves(), saves + 4, "{kind:?}: under the session's new id");
        assert_eq!(browser.count(renewed.location()).await, 1, "{kind:?}");
        assert_eq!(runs.count(), 6, "{kind:?}: add, note, same twice, leave once and renew");
    }
}

#[tokio::test]
async fn an_event_sent_again_while_the_first_keeps_its_version_waits_for_it() {
    for kind in KINDS {
        let (browser, runs, lights) = app(kind, WAIT);
        let (added, page) = added(&browser, 1).await;
        lights.arm();

        let (first, second) = tokio::join!(browser.fire(&page, "same.click"), async {
            lights.holding().await;
            let (second, ()) = tokio::join!(browser.fire(&page, "same.click"), async {
                tokio::time::sleep(Duration::from_millis(100)).await;
                lights.release();
            });
            second
        });

        assert_eq!(first.location(), added.location(), "{kind:?}");
        assert_eq!(second.location(), added.location(), "{kind:?}");
        assert_eq!(runs.count(), 2, "{kind:?}: add, then same once");
    }
}

#[tokio::test]
async fn after_the_ajax_answer_of_an_event_that_changed_nothing_failed_its_render_goes_to_the_version_kept() {
    for kind in KINDS {
        let (browser, runs, _) = app(kind, WAIT);
        let (added, page) = added(&browser, 1).await;
        let state = page.meta("bails-state");

        let stray = browser.fire_with(&page, &state, "stray.click", true).await;
        assert!(
            stray.status.is_server_error() || stray.status.is_client_error(),
            "{kind:?}: {}",
            stray.status
        );
        let again = browser.fire_with(&page, &state, "add.click", true).await;

        assert_eq!(again.ajax_redirect(), added.location(), "{kind:?}");
        assert_eq!(runs.count(), 2, "{kind:?}: add, then stray once");
    }
}

#[tokio::test]
async fn a_render_whose_event_changed_the_page_runs_no_more_once_forgotten_behind_events_that_changed_nothing() {
    for kind in KINDS {
        let (browser, runs, lights) = app(kind, WAIT);
        // Version 5, and the render whose event makes version 6.
        let (_, five) = added(&browser, 5).await;
        let state = five.meta("bails-state");
        let six = browser.fire(&five, "add.click").await;
        let mut page = browser.get(six.location()).await;
        let saves = lights.saves();

        // Version 6 is kept by event after event that changes nothing, past what a page's renders are remembered,
        // and version 5 with it, as no new one takes its place.
        for _ in 0..70 {
            let same = browser.fire(&page, "same.click").await;
            assert_eq!(same.location(), six.location(), "{kind:?}");
            page = browser.get(same.location()).await;
        }
        assert_eq!(lights.saves(), saves, "{kind:?}");
        let before = runs.count();

        // The render of version 5 is sent again: it does not run.
        let again = browser.fire_with(&page, &state, "add.click", false).await;
        let ajax = browser.fire_with(&page, &state, "add.click", true).await;
        match kind {
            // A set remembers a render for the state's time to live: it goes to what it made.
            Kind::Shared => {
                assert_eq!(again.location(), six.location(), "{kind:?}");
                assert_eq!(ajax.ajax_redirect(), six.location(), "{kind:?}");
            }
            // The store, or the application's memory, forgot it: it has expired.
            _ => {
                assert_eq!(again.status, StatusCode::GONE, "{kind:?}: {}", again.body);
                assert_eq!(ajax.body, r#"{"v":1,"reload":true}"#, "{kind:?}");
            }
        }
        assert_eq!(runs.count(), before, "{kind:?}");
        assert_eq!(browser.count(six.location()).await, 6, "{kind:?}");
    }
}

#[tokio::test]
async fn a_render_forgotten_with_its_page_behind_sixteen_pages_more_of_its_session_runs_no_more() {
    for kind in KINDS {
        let (browser, runs, _) = app(kind, WAIT);
        let first = browser.get("/renders").await;
        let state = first.meta("bails-state");
        let added = browser.fire(&first, "add.click").await;
        // Sixteen pages more, each with an event: the application's memory forgets the first page, and its render.
        for _ in 0..16 {
            let page = browser.get("/renders").await;
            let more = browser.fire(&page, "add.click").await;
            assert_eq!(more.status, StatusCode::SEE_OTHER, "{kind:?}");
        }
        let before = runs.count();

        let again = browser.fire_with(&first, &state, "add.click", false).await;
        match kind {
            // The store, or the set, remembers it: it goes to what it made.
            Kind::Spending | Kind::Shared => assert_eq!(again.location(), added.location(), "{kind:?}"),
            // The application's memory forgot it, and its page: it has expired all the same.
            Kind::Sealed | Kind::Forgetful => {
                assert_eq!(again.status, StatusCode::GONE, "{kind:?}: {}", again.body);
            }
        }
        assert_eq!(runs.count(), before, "{kind:?}");
    }
}

#[tokio::test]
async fn a_version_kept_by_events_that_changed_nothing_lives_on_past_its_time_to_live() {
    for kind in KINDS {
        let mut ttl = Duration::from_millis(400);
        while !lives_on(kind, ttl).await {
            ttl *= 2;
        }
    }
}

/// Checks that a version lives on for twice its `ttl` while events that change nothing keep it; `false`, with nothing
/// told, when the machine stalled for so long that the version may have expired between two events (#1570).
async fn lives_on(kind: Kind, ttl: Duration) -> bool {
    // A sealed token is kept while more than half of its time to live is left.
    let stalled = |since: Instant| since.elapsed() >= ttl / 2;
    let (browser, _, lights) = app_with(kind, WAIT, |builder| builder.state_ttl(ttl));
    let mut last = Instant::now();
    let first = browser.get("/renders").await;
    let added = browser.fire(&first, "add.click").await;
    if stalled(last) {
        return false;
    }
    let mut page = browser.get(added.location()).await;
    if stalled(last) {
        return false;
    }
    assert_eq!(page.count(), 1, "{kind:?}");
    let saves = lights.saves();

    for _ in 0..8 {
        tokio::time::sleep(ttl / 4).await;
        let sent = Instant::now();
        let same = browser.fire(&page, "same.click").await;
        if stalled(last) {
            return false;
        }
        last = sent;
        assert_eq!(same.status, StatusCode::SEE_OTHER, "{kind:?}: {}", same.body);
        page = browser.get(same.location()).await;
        if stalled(last) {
            return false;
        }
        assert_eq!(page.status, StatusCode::OK, "{kind:?}: {}", page.body);
        assert_eq!(page.count(), 1, "{kind:?}");
        if matches!(kind, Kind::Spending | Kind::Forgetful) {
            assert_eq!(same.location(), added.location(), "{kind:?}");
        }
    }
    if matches!(kind, Kind::Spending | Kind::Forgetful) {
        assert_eq!(
            lights.saves(),
            saves,
            "{kind:?}: one version, kept for twice its time to live"
        );
    }
    true
}

// Two servers, without sticky sessions (#198).

/// The version of the state token the `s` of `url` carries, opened with `key`.
async fn version(key: &SealingKey, browser: &Browser, url: &str) -> u32 {
    let token = url
        .split("s=")
        .nth(1)
        .expect("a state token")
        .split('&')
        .next()
        .unwrap();
    let cookie = browser.cookie.lock().unwrap().clone().expect("a session cookie");
    // `<name>=<id>.<signature>`.
    let (_, value) = cookie.split_once('=').expect("a cookie");
    let session = SessionId::new(value.split_once('.').expect("a signed id").0);
    sealed(key)
        .load(&session, &StateToken::new(token))
        .await
        .unwrap()
        .expect("the version")
        .key
        .version
}

#[tokio::test]
async fn a_double_submit_whose_requests_reach_two_servers_runs_once_with_a_spent_set() {
    let set = Set::default();
    let (one, two, runs, _) = servers(Some(&set), WAIT);
    let here = Browser::new(one);
    let page = here.get("/renders").await;
    let there = here.to(&two);

    let first = here.submit(&page).await;
    let second = there.submit(&page).await;
    let link = there.get(&page.link("add.click")).await;
    let ajax = there
        .fire_with(&page, &page.meta("bails-state"), "add.click", true)
        .await;
    let again = here.get(&page.link("add.click")).await;

    // Each, on either server, goes where the first event of the render went.
    for location in [
        second.location(),
        link.location(),
        &ajax.ajax_redirect(),
        again.location(),
    ] {
        assert_eq!(location, first.location());
    }
    assert_eq!(there.count(first.location()).await, 10);
    assert_eq!(here.count(first.location()).await, 10);
    assert_eq!(runs.count(), 1);
    assert!(
        set.marks.lock().unwrap().keys().all(|mark| mark.as_str().len() == 32),
        "the set got its marks"
    );

    // At once, on both.
    let page = here.get("/renders").await;
    let (a, b, c, d) = tokio::join!(
        here.fire(&page, "add.click"),
        there.fire(&page, "add.click"),
        here.fire(&page, "add.click"),
        there.fire(&page, "add.click"),
    );
    for answer in [&a, &b, &c, &d] {
        assert_eq!(answer.location(), a.location(), "{}", answer.body);
    }
    assert_eq!(runs.count(), 2);
}

#[tokio::test]
async fn a_double_submit_whose_requests_reach_a_server_pinned_to_the_marks_before_and_one_that_is_not_runs_once() {
    // The two steps of a rolling deploy that brings the marks of format 2 (#398): the pinned servers spend both marks.
    let set = Set::default();
    let runs = Runs::default();
    let key = SealingKey::generate(1);
    let server = |format| {
        builder(&runs, WAIT, Mode::Development)
            .secret([7; 32])
            .store(sealed(&key))
            .spent_set(set.clone())
            .spent_mark_format(format)
            .build()
    };
    let (pinned, unpinned) = (server(1), server(bails::state::SPENT_MARK_FORMAT));
    for (one, two) in [(&pinned, &unpinned), (&unpinned, &pinned), (&pinned, &pinned)] {
        let here = Browser::new(one.clone());
        let page = here.get("/renders").await;

        let first = here.submit(&page).await;
        let second = here.to(two).submit(&page).await;

        assert_eq!(second.location(), first.location());
        assert_eq!(here.to(two).count(first.location()).await, 10);
    }
    assert_eq!(runs.count(), 3);
}

#[tokio::test]
async fn without_a_spent_set_a_double_submit_whose_requests_reach_two_servers_runs_twice() {
    let (one, two, runs, _) = servers(None, WAIT);
    let here = Browser::new(one);
    let page = here.get("/renders").await;

    here.submit(&page).await;
    here.to(&two).submit(&page).await;

    assert_eq!(runs.count(), 2);
}

#[tokio::test]
async fn versions_two_servers_give_one_number_never_take_each_others_place() {
    let set = Set::default();
    let (one, two, runs, key) = servers(Some(&set), WAIT);
    let here = Browser::new(one);
    let page = here.get("/renders").await;
    let there = here.to(&two);
    // The same version in a second tab, rendered by the other server.
    let tab = there
        .get(&format!("/renders?s={}", without_renders(&page.meta("bails-state"))))
        .await;

    let added = here.fire(&page, "add.click").await;
    let saved = there.submit(&tab).await;

    assert_eq!(version(&key, &here, added.location()).await, 1);
    assert_eq!(
        version(&key, &here, saved.location()).await,
        1,
        "each server gave its version the number 1"
    );
    for browser in [&here, &there] {
        assert_eq!(browser.count(added.location()).await, 1);
        assert_eq!(browser.count(saved.location()).await, 10);
    }
    // Each tab's double submit, on the other server, goes to its own version.
    assert_eq!(there.fire(&page, "add.click").await.location(), added.location());
    assert_eq!(here.submit(&tab).await.location(), saved.location());
    assert_eq!(runs.count(), 2);
}

#[tokio::test]
async fn a_version_too_large_to_note_sends_a_double_submit_on_another_server_to_a_copy_with_a_warning() {
    let set = Set::default();
    let (one, two, runs, _) = servers(Some(&set), Duration::from_millis(200));
    let here = Browser::new(one);
    let page = here.get("/renders").await;

    let first = here.fire(&page, "grow.click").await;
    let second = here.to(&two).fire(&page, "grow.click").await;

    assert!(first.location().len() > 4096);
    assert_ne!(second.location(), first.location());
    let copy = here.get(second.location()).await;
    assert_eq!(copy.count(), 0, "the page as it was");
    assert!(
        copy.body.contains("Your earlier request is still being processed."),
        "{}",
        copy.body
    );
    assert_eq!(here.count(first.location()).await, 1);
    assert_eq!(runs.count(), 1);
}

#[tokio::test]
async fn an_event_whose_render_the_spent_set_cannot_spend_runs_no_handler_and_tells_nothing_of_the_set() {
    let set = Set::default();
    let runs = Runs::default();
    let app = builder(&runs, WAIT, Mode::Production)
        .store(sealed(&SealingKey::generate(1)))
        .spent_set(set.clone())
        .build();
    let browser = Browser::new(app);
    let page = browser.get("/renders").await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    set.down.store(true, Ordering::SeqCst);

    let submitted = browser.submit(&page).await;
    let ajax = browser
        .fire_with(&page, &page.meta("bails-state"), "add.click", true)
        .await;
    let link = browser.get(&page.link("add.click")).await;

    for answer in [&submitted, &ajax, &link] {
        assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR, "{}", answer.body);
        assert!(!answer.body.contains("spent"), "{}", answer.body);
        assert!(!answer.body.contains("6379"), "{}", answer.body);
    }
    assert_eq!(runs.count(), 0);

    // Back up, the render is still unspent.
    set.down.store(false, Ordering::SeqCst);
    let added = browser.fire(&page, "add.click").await;
    assert_eq!(browser.count(added.location()).await, 1);
    assert_eq!(runs.count(), 1);
}

// Renders of two versions of a page that share an id, as two servers may make in one millisecond (#390).

/// A store that spends renders itself, in a [`MemoryStore`], and takes some renders for others: as a store that
/// matches spent renders by their id alone takes a render whose id a render of another version spent first; or finds
/// every slot of a render's id held by renders of other versions.
#[derive(Clone, Default)]
struct Twins {
    store: Arc<MemoryStore>,
    /// For a render's id, the render it is taken for: its id and its version.
    taken: Arc<Mutex<HashMap<u64, (u64, u32)>>>,
    /// The ids of the renders whose every slot is held.
    clashed: Arc<Mutex<Vec<u64>>>,
}

impl Twins {
    /// Takes the render of `page` for the render of `other`, of `version`.
    fn take(&self, page: &Answer, other: &Answer, version: u32) {
        let (id, other) = (
            render_id(&page.meta("bails-state")),
            render_id(&other.meta("bails-state")),
        );
        self.taken.lock().unwrap().insert(id, (other, version));
    }

    /// Finds every slot of the id of the render of `page` held.
    fn clash(&self, page: &Answer) {
        self.clashed.lock().unwrap().push(render_id(&page.meta("bails-state")));
    }

    fn taken(&self, render: &RenderKey) -> RenderKey {
        let mut taken = render.clone();
        if let Some(&(id, version)) = self.taken.lock().unwrap().get(&render.render) {
            (taken.render, taken.version) = (id, version);
        }
        taken
    }
}

impl StateStore for Twins {
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        self.store.save(key, state, ttl)
    }

    fn keep<'a>(
        &'a self,
        render: &'a RenderKey,
        token: &'a StateToken,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<StateToken>>> {
        Box::pin(async move { self.store.keep(&self.taken(render), token, ttl).await })
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        self.store.load(session, token)
    }

    fn spends_renders(&self) -> bool {
        true
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        Box::pin(async move {
            if self.clashed.lock().unwrap().contains(&render.render) {
                return Ok(Spend::Clashed);
            }
            self.store.spend(&self.taken(render), ttl).await
        })
    }
}

fn twins() -> (Browser, Runs, Twins) {
    let runs = Runs::default();
    let twins = Twins::default();
    let app = builder(&runs, WAIT, Mode::Development).store(twins.clone()).build();
    (Browser::new(app), runs, twins)
}

/// The warnings of `tracing`'s events.
#[derive(Clone, Default)]
struct Warnings(Arc<Mutex<Vec<String>>>);

impl Warnings {
    fn any(&self, start: &str) -> bool {
        self.0.lock().unwrap().iter().any(|warning| warning.starts_with(start))
    }
}

impl tracing::Subscriber for Warnings {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        *metadata.level() == tracing::Level::WARN
    }

    fn new_span(&self, _span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _span: &tracing::span::Id, _values: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _span: &tracing::span::Id, _follows: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        struct Message(String);
        impl tracing::field::Visit for Message {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                }
            }
        }
        let mut message = Message(String::new());
        event.record(&mut message);
        self.0.lock().unwrap().push(message.0);
    }

    fn enter(&self, _span: &tracing::span::Id) {}

    fn exit(&self, _span: &tracing::span::Id) {}
}

#[tokio::test]
async fn an_ajax_event_whose_render_shares_its_id_with_a_spent_render_of_another_version_runs_from_its_own() {
    let (browser, runs, twins) = twins();
    let page = browser.get("/renders").await;
    let first = browser.fire(&page, "add.click").await;
    let next = browser.get(first.location()).await;
    let state = next.meta("bails-state");
    // The render of version 1 shares its id with the render of version 0, which is spent.
    twins.take(&next, &page, 1);

    let bumped = browser.fire_with(&next, &state, "bump.click", true).await;
    let again = browser.fire_with(&next, &state, "bump.click", true).await;

    assert_eq!(bumped.status, StatusCode::OK, "{}", bumped.body);
    let answer: serde_json::Value = serde_json::from_str(&bumped.body).expect("JSON");
    assert!(
        answer["updates"][0]["html"]
            .as_str()
            .is_some_and(|html| html.contains(">2<")),
        "{answer}"
    );
    let made = format!(
        "/renders?s={}",
        without_renders(answer["state"].as_str().expect("a state token"))
    );
    assert_eq!(browser.count(&made).await, 2);
    assert_eq!(browser.count(&again.ajax_redirect()).await, 2);
    assert_eq!(runs.count(), 2);
}

#[tokio::test]
async fn an_event_whose_render_a_store_takes_for_a_spent_render_of_an_older_version_runs_nothing_and_goes_to_its_own() {
    // What the older render's event made, whether it ran or failed, is never the newer's: the newer is not sent there,
    // nor run as the try again of the failed one.
    for event in ["add.click", "fail.click"] {
        let warnings = Warnings::default();
        let _guard = capture::set_default(warnings.clone());
        let (browser, runs, twins) = twins();
        let page = browser.get("/renders").await;
        browser.get(&page.link(event)).await;
        let version = without_renders(&page.meta("bails-state"));
        let tab = browser.get(&format!("/renders?s={version}")).await;
        let added = browser.fire(&tab, "add.click").await;
        let newer = browser.get(added.location()).await;
        let own = without_renders(&newer.meta("bails-state"));
        // A store that matches spent renders by their id alone takes the render of version 2 for that of version 0.
        twins.take(&newer, &page, 0);

        let link = browser.fire(&newer, "add.click").await;
        let ajax = browser
            .fire_with(&newer, &newer.meta("bails-state"), "add.click", true)
            .await;

        assert_eq!(link.status, StatusCode::SEE_OTHER, "{event}: {}", link.body);
        assert!(
            link.location().ends_with(&format!("s={own}")),
            "{event}: {}",
            link.location()
        );
        assert!(
            ajax.ajax_redirect().ends_with(&format!("s={own}")),
            "{event}: {}",
            ajax.body
        );
        assert_eq!(browser.count(link.location()).await, 1, "{event}");
        assert_eq!(runs.count(), 2, "{event}: the older's event and the tab's");
        assert!(
            warnings.any("an event's render was found spent with what a render of an older version made"),
            "{event}: {:?}",
            warnings.0.lock().unwrap()
        );
    }
}

#[tokio::test]
async fn an_event_whose_render_finds_every_slot_of_its_id_held_runs_nothing_and_goes_to_its_own_version() {
    let warnings = Warnings::default();
    let _guard = capture::set_default(warnings.clone());
    let (browser, runs, twins) = twins();
    let page = browser.get("/renders").await;
    let own = without_renders(&page.meta("bails-state"));
    twins.clash(&page);

    let link = browser.fire(&page, "add.click").await;
    let ajax = browser
        .fire_with(&page, &page.meta("bails-state"), "bump.click", true)
        .await;

    assert_eq!(link.status, StatusCode::SEE_OTHER, "{}", link.body);
    assert!(link.location().ends_with(&format!("s={own}")), "{}", link.location());
    assert!(ajax.ajax_redirect().ends_with(&format!("s={own}")), "{}", ajax.body);
    assert_eq!(browser.count(link.location()).await, 0);
    assert_eq!(runs.count(), 0);
    assert!(
        warnings.any("a render's id, in each of its slots, is held by spent renders of other versions"),
        "{:?}",
        warnings.0.lock().unwrap()
    );
}

// An event whose version expired, on a page whose expired events run (#1126).

/// An application of each kind whose expired events run, with a page whose count was 1 and whose version expired.
async fn late() -> Vec<(Kind, Browser, Runs, Answer)> {
    let mut late = Vec::new();
    for kind in KINDS {
        let (browser, runs, lights) = app_with(kind, WAIT, |builder| builder.run_expired_events_of::<RendersPage>());
        let page = browser.get("/renders").await;
        let added = browser.fire(&page, "add.click").await;
        let page = browser.get(added.location()).await;
        assert_eq!(page.count(), 1);
        lights.expire();
        late.push((kind, browser, runs, page));
    }
    late
}

#[tokio::test]
async fn expired_events_sent_at_once_run_once_on_the_page_started_again() {
    for (kind, browser, runs, page) in late().await {
        let (a, b, c) = tokio::join!(browser.submit(&page), browser.submit(&page), browser.submit(&page));

        for answer in [&a, &b, &c] {
            assert_eq!(answer.status, StatusCode::SEE_OTHER, "{kind:?}: {}", answer.body);
            assert_eq!(answer.location(), a.location(), "{kind:?}");
        }
        assert_eq!(
            browser.count(a.location()).await,
            10,
            "{kind:?}: the state is a fresh one"
        );
        assert_eq!(runs.count(), 2, "{kind:?}: before it expired, and once after");
    }
}

#[tokio::test]
async fn an_expired_link_without_the_client_runs_once_and_only_with_its_key() {
    for (kind, browser, runs, page) in late().await {
        let link = page.link("add.click");
        let forged = link.replace("e=add.click~", "e=away.click~");

        assert_eq!(browser.get(&forged).await.status, StatusCode::FORBIDDEN, "{kind:?}");
        let first = browser.get(&link).await;
        let second = browser.get(&link).await;

        assert_eq!(second.location(), first.location(), "{kind:?}");
        assert_eq!(browser.count(first.location()).await, 1, "{kind:?}");
        assert_eq!(runs.count(), 2, "{kind:?}");
    }
}

#[tokio::test]
async fn an_expired_ajax_event_sends_the_browser_to_the_page_started_again() {
    for (kind, browser, runs, page) in late().await {
        let state = page.meta("bails-state");

        let bumped = browser.fire_with(&page, &state, "bump.click", true).await;

        assert_eq!(browser.count(&bumped.ajax_redirect()).await, 1, "{kind:?}");
        assert_eq!(runs.count(), 2, "{kind:?}");
    }
}

#[tokio::test]
async fn an_expired_event_that_fails_runs_again_when_sent_again() {
    for (kind, browser, runs, page) in late().await {
        for _ in 0..2 {
            let failed = browser.fire(&page, "fail.click").await;
            assert_eq!(failed.status, StatusCode::INTERNAL_SERVER_ERROR, "{kind:?}");
        }
        assert_eq!(runs.count(), 3, "{kind:?}");
    }
}

#[tokio::test]
async fn an_expired_event_without_its_session_or_its_request_token_never_runs() {
    for (kind, browser, runs, page) in late().await {
        let state = page.meta("bails-state");
        let stranger = Browser::new(browser.app.clone());
        let theirs = stranger.get("/renders").await;

        let forged = browser.fire_with(&theirs, &state, "add.click", false).await;
        let stolen = stranger.fire_with(&theirs, &state, "add.click", false).await;
        let anonymous = Browser::new(browser.app.clone()).fire(&page, "add.click").await;

        assert_eq!(forged.status, StatusCode::FORBIDDEN, "{kind:?}");
        assert_eq!(stolen.status, StatusCode::GONE, "{kind:?}");
        assert_eq!(anonymous.status, StatusCode::GONE, "{kind:?}");
        assert_eq!(runs.count(), 1, "{kind:?}");
    }
}

#[tokio::test]
async fn an_expired_event_of_a_component_the_page_started_again_lacks_stays_expired() {
    for (kind, browser, runs, page) in late().await {
        let gone = browser.fire(&page, "nowhere.click").await;

        assert_eq!(gone.status, StatusCode::GONE, "{kind:?}");
        assert_eq!(runs.count(), 1, "{kind:?}");
    }
}
