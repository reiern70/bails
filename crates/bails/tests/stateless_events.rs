//! Pages that take events without a session or a stored state (#1611): an event makes the page again from its URL, runs
//! its handler on it, and what it leaves goes to the URL, or is shown once and lost. With and without the client.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

use bails::access::{Access, AccessContext};
use bails::form::{FeedbackPanel, Level, UploadedFile};
use bails::lifecycle::{PageInfo, PageListener};
use bails::{
    Answer as Body, App, AppBuilder, Button, Component, ComponentExt, Download, EventContext, FileField, Form, Label,
    Link, Mode, Page, PageContext, Resource, ResourceContext, Result, SealedStore, SealingKey, StatelessEvents,
    TextField, lens, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{CACHE_CONTROL, CONTENT_TYPE, COOKIE, HOST, HeaderValue, LOCATION, ORIGIN, REFERER, SET_COOKIE};
use http::{HeaderMap, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

const SITE: &str = "Sec-Fetch-Site";

#[template("templates/stateless_events.html")]
struct BoardView;

#[template("templates/stateless_events_file.html")]
struct FileView;

/// What a [`Board`] holds besides its links and its form.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
enum Holds {
    #[default]
    Nothing,
    File,
    Topic,
}

#[derive(Default, Serialize, Deserialize)]
struct Asked {
    #[serde(default)]
    count: u32,
    #[serde(default)]
    holds: Holds,
}

#[derive(Default, Serialize, Deserialize)]
struct Tally {
    count: u32,
    holds: Holds,
    name: String,
    file: Option<UploadedFile>,
}

struct Report;

impl Resource for Report {
    type Params = ();

    async fn respond(_: (), _: &ResourceContext<'_>) -> Result<Body> {
        Ok(Body::bytes("text/plain", "report"))
    }
}

/// Who signed in.
#[derive(Default, Serialize, Deserialize)]
struct Visitor {
    name: String,
}

#[derive(Clone, Default)]
struct Seen {
    runs: Arc<AtomicUsize>,
    saved: Arc<AtomicUsize>,
    handled: Arc<AtomicUsize>,
    closed: Arc<AtomicBool>,
}

impl PageListener for Seen {
    fn saved(&self, _page: &PageInfo<'_>) {
        self.saved.fetch_add(1, SeqCst);
    }

    fn event_handled(&self, _page: &PageInfo<'_>, _event: &bails::lifecycle::EventInfo<'_>, _changed: bool) {
        self.handled.fetch_add(1, SeqCst);
    }
}

fn ran(cx: &EventContext<'_>) {
    cx.extension::<Seen>()
        .expect("it is in the extensions")
        .runs
        .fetch_add(1, SeqCst);
}

/// A page that keeps what its events leave in its URL, or says that it is lost.
struct Board<const KEPT: bool>;

impl<const KEPT: bool> Page for Board<KEPT> {
    type Params = Asked;
    type State = Tally;

    async fn init(asked: Asked, cx: &PageContext<'_>) -> Result<Tally> {
        cx.set_header(CACHE_CONTROL, HeaderValue::from_static("public, max-age=60"))?;
        Ok(Tally {
            count: asked.count,
            holds: asked.holds,
            ..Tally::default()
        })
    }

    fn params(tally: &Tally) -> Option<Asked> {
        KEPT.then_some(Asked {
            count: tally.count,
            holds: tally.holds,
        })
    }

    fn access(_: Option<&Asked>, cx: &AccessContext<'_>) -> Access {
        match cx.extension::<Seen>().is_some_and(|seen| seen.closed.load(SeqCst)) {
            true => Access::Deny,
            false => Access::Allow,
        }
    }

    fn stateless_events() -> StatelessEvents {
        match KEPT {
            true => StatelessEvents::KeptInUrl,
            false => StatelessEvents::Lost,
        }
    }

    fn build(tally: &Tally) -> Box<dyn Component<Tally>> {
        let extra: Box<dyn Component<Tally>> = match tally.holds {
            Holds::Nothing => Box::new(Label::new(|_: &Tally| "nothing")),
            Holds::File => Box::new(FileView {
                form: Form::new(file_view::Form {
                    file: FileField::new(lens!(Tally => file)),
                }),
            }),
            Holds::Topic => Box::new(Label::new(|_: &Tally| "news").subscribe("news")),
        };
        Box::new(BoardView {
            messages: FeedbackPanel::new(),
            count: Label::new(|tally: &Tally| tally.count).with_markup_id(),
            shown: Label::new(|tally: &Tally| tally.name.clone()),
            add: Link::new(|tally: &mut Tally, cx| {
                ran(cx);
                tally.count += 1;
            }),
            bump: Link::new(|tally: &mut Tally, cx| {
                ran(cx);
                tally.count += 1;
                cx.add("count");
            }),
            say: Link::new(|_: &mut Tally, cx| {
                ran(cx);
                cx.info("said");
            }),
            enter: Link::new(|_: &mut Tally, cx| {
                ran(cx);
                cx.renew_session();
                cx.session::<Visitor>().expect("it is registered").name = "ann".to_owned();
            }),
            away: Link::new(|_: &mut Tally, cx| {
                ran(cx);
                cx.redirect::<Board<false>>(Asked::default()).expect("it is mounted");
            }),
            fail: Link::new(|_: &mut Tally, cx| {
                ran(cx);
                panic!("the handler fails");
            }),
            order: Link::new(|_: &mut Tally, cx| {
                cx.download(Download::mounted::<Report>(())).expect("it is mounted");
            }),
            form: Form::new(board_view::Form {
                name: TextField::new(lens!(Tally => name)).required(),
                save: Button::new(|tally: &mut Tally, cx| {
                    ran(cx);
                    tally.count += 10;
                }),
            }),
            extra,
        })
    }
}

fn builder(seen: &Seen, mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<Board<true>>("/kept")
        .mount::<Board<false>>("/lost")
        .mount_resource::<Report>("/report")
        .session::<Visitor>()
        .extension(seen.clone())
        .page_listener(seen.clone())
        .secret([7; 32])
        .mode(mode)
}

async fn opened(url: &str, script: bool) -> (Tester, Seen) {
    let seen = Seen::default();
    let mut tester = Tester::new(builder(&seen, Mode::Development).build());
    tester.set_javascript(script);
    tester.get(url).await;
    tester.assert_status(StatusCode::OK);
    (tester, seen)
}

/// Checks that nothing was stored and no cookie was set.
fn assert_sessionless(tester: &mut Tester, seen: &Seen) {
    assert_eq!(seen.saved.load(SeqCst), 0);
    assert_eq!(tester.take_set_cookies(), Vec::<String>::new());
}

// What an event does.

#[tokio::test]
async fn an_event_runs_and_its_state_goes_to_the_url_without_a_session() {
    for script in [false, true] {
        let (mut tester, seen) = opened("/kept?count=3", script).await;
        assert_eq!(tester.headers()[CACHE_CONTROL], "no-store");

        tester.click("add").await;
        tester.assert_status(StatusCode::OK).assert_text("count", "4");
        assert!(tester.url().contains("count=4"), "{}", tester.url());
        tester.click("add").await;
        tester.assert_text("count", "5");
        tester.reload().await;

        tester.assert_text("count", "5");
        assert_eq!(seen.runs.load(SeqCst), 2);
        assert_eq!(seen.handled.load(SeqCst), 2);
        assert_sessionless(&mut tester, &seen);
    }
}

#[tokio::test]
async fn an_ajax_event_updates_the_components_it_adds_and_the_next_goes_on_from_there() {
    let (mut tester, seen) = opened("/kept", true).await;

    tester.click("bump").await;
    tester.assert_updated("count").assert_text("count", "1");
    assert!(tester.url().contains("count=1"), "{}", tester.url());
    tester.click("bump").await;

    tester.assert_updated("count").assert_text("count", "2");
    assert_sessionless(&mut tester, &seen);
}

#[tokio::test]
async fn what_a_page_says_is_lost_is_shown_once() {
    for script in [false, true] {
        let (mut tester, seen) = opened("/lost?count=3", script).await;

        tester.click("add").await;
        tester.assert_status(StatusCode::OK).assert_text("count", "4");
        tester.click("add").await;
        tester.assert_text("count", "4");
        tester.reload().await;

        tester.assert_text("count", "3");
        assert_eq!(seen.runs.load(SeqCst), 2);
        assert_sessionless(&mut tester, &seen);
    }
}

#[tokio::test]
async fn a_message_is_shown_once() {
    for (url, script) in [("/kept", false), ("/kept", true), ("/lost", false), ("/lost", true)] {
        let (mut tester, seen) = opened(url, script).await;

        tester.click("say").await;
        tester.assert_messages("messages", Level::Info, &["said"]);
        tester.reload().await;

        tester.assert_messages("messages", Level::Info, &[]);
        assert_sessionless(&mut tester, &seen);
    }
}

#[tokio::test]
async fn a_form_that_refuses_shows_why_and_what_was_typed_and_one_that_takes_runs() {
    for script in [false, true] {
        let (mut tester, seen) = opened("/kept", script).await;

        tester.form("form").fill("name", "").submit_with("save").await;
        assert_eq!(seen.runs.load(SeqCst), 0);
        tester.assert_contains("bails-invalid");
        tester.form("form").fill("name", "ann").submit_with("save").await;

        tester.assert_text("count", "10");
        assert_eq!(seen.runs.load(SeqCst), 1);
        assert_sessionless(&mut tester, &seen);
    }
}

#[tokio::test]
async fn a_handler_may_send_the_browser_elsewhere() {
    for script in [false, true] {
        let (mut tester, seen) = opened("/kept", script).await;
        tester.click("away").await;
        assert!(tester.url().starts_with("/lost"), "{}", tester.url());
        assert_sessionless(&mut tester, &seen);
    }
}

#[tokio::test]
async fn a_handler_that_writes_to_the_session_starts_one_and_the_page_goes_on() {
    for script in [false, true] {
        let (mut tester, seen) = opened("/kept", script).await;

        tester.click("enter").await;
        tester.assert_status(StatusCode::OK);
        assert_eq!(tester.take_set_cookies().len(), 1);
        assert!(tester.session_id().is_some());

        tester.click("add").await;
        tester.assert_text("count", "1");
        assert_eq!(seen.runs.load(SeqCst), 2);
        assert_eq!(seen.saved.load(SeqCst), 0);
    }
}

#[tokio::test]
async fn the_access_rule_guards_the_events() {
    for script in [false, true] {
        let (mut tester, seen) = opened("/kept", script).await;
        seen.closed.store(true, SeqCst);
        tester.click("add").await;
        assert_eq!(seen.runs.load(SeqCst), 0);
        tester.assert_status(StatusCode::FORBIDDEN);
    }
}

#[tokio::test]
async fn sealed_urls_keep_the_state_too() {
    for script in [false, true] {
        let seen = Seen::default();
        let app = builder(&seen, Mode::Development).seal_urls(true).build();
        let mut tester = Tester::new(app);
        tester.set_javascript(script);
        tester.start::<Board<true>>(Asked::default()).await;

        tester.click("bump").await;
        tester.click("add").await;

        tester.assert_text("count", "2");
        assert!(!tester.html().contains("count=1"));
        assert_sessionless(&mut tester, &seen);
    }
}

// What needs a stored page.

#[tokio::test]
async fn a_component_that_needs_a_stored_page_fails_the_render_and_names_itself() {
    for holds in ["File", "Topic"] {
        let seen = Seen::default();
        let mut tester = Tester::new(builder(&seen, Mode::Development).build());
        tester.get(&format!("/kept?holds={holds}")).await;
        tester
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
            .assert_contains("the component `extra")
            .assert_contains("says it is stateless");
        assert_eq!(seen.saved.load(SeqCst), 0);

        let mut tester = Tester::new(builder(&seen, Mode::Production).build());
        tester.get(&format!("/kept?holds={holds}")).await;
        tester.assert_status(StatusCode::OK);
        assert_eq!(seen.saved.load(SeqCst), 1);
        assert_eq!(tester.take_set_cookies().len(), 1);
        tester.assert_contains("name=\"bails-token\"");
    }
}

#[tokio::test]
async fn a_download_a_handler_orders_fails_and_says_why() {
    let (mut tester, _) = opened("/kept", false).await;
    tester.click("order").await;
    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("orders a download, which needs a session");
}

// Who may send an event, and how often.

struct Browser {
    app: App,
    cookie: Option<String>,
}

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

impl Answer {
    fn state(&self) -> String {
        let start = "<meta name=\"bails-state\" content=\"";
        let from = self.body.find(start).expect("a state token") + start.len();
        self.body[from..].split('"').next().unwrap().replace("&amp;", "&")
    }

    fn link(&self, name: &str) -> String {
        self.body
            .split("href=\"")
            .map(|rest| rest.split('"').next().unwrap().replace("&amp;", "&"))
            .find(|href| href.contains(&format!("e={name}.click~")))
            .expect("the link")
    }

    fn location(&self) -> &str {
        self.headers[LOCATION].to_str().unwrap()
    }

    fn count(&self) -> u32 {
        let from = self.body.find("Count: <span").expect("a count");
        let shown = self.body[from..].split_once('>').unwrap().1;
        shown.split('<').next().unwrap().parse().unwrap()
    }
}

/// What a browser sends with a form or a link of the page itself.
const OWN: &[(&str, &str)] = &[(SITE, "same-origin"), ("Origin", "http://app.test")];

impl Browser {
    fn new(app: AppBuilder) -> Self {
        Self {
            app: app.build(),
            cookie: None,
        }
    }

    async fn send(&mut self, mut request: http::request::Builder, headers: &[(&str, &str)], body: String) -> Answer {
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie);
        }
        let request = request.header(HOST, "app.test").body(Full::new(Bytes::from(body)));
        let response = self.app.clone().call(request.unwrap()).await.unwrap();
        let (parts, body) = response.into_parts();
        if let Some(cookie) = parts.headers.get(SET_COOKIE) {
            self.cookie = Some(cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        let body = body.collect().await.unwrap().to_bytes().to_vec();
        Answer {
            status: parts.status,
            headers: parts.headers,
            body: String::from_utf8(body).unwrap(),
        }
    }

    async fn get(&mut self, url: &str, headers: &[(&str, &str)]) -> Answer {
        self.send(Request::get(url), headers, String::new()).await
    }

    async fn post(&mut self, url: &str, state: &str, headers: &[(&str, &str)]) -> Answer {
        let request = Request::post(url).header(CONTENT_TYPE, "application/x-www-form-urlencoded");
        let body = form_urlencoded::Serializer::new(String::new())
            .append_pair("bails-state", state)
            .append_pair("name", "ann")
            .append_pair("save", "")
            .finish();
        self.send(request, headers, body).await
    }
}

const SUBMIT: &str = "/kept?e=form.submit";

fn browser(seen: &Seen) -> Browser {
    Browser::new(builder(seen, Mode::Development))
}

#[tokio::test]
async fn an_event_no_page_of_the_application_sent_runs_nothing() {
    let refused: [&[(&str, &str)]; 6] = [
        &[],
        &[(SITE, "cross-site"), ("Origin", "http://evil.test")],
        &[(SITE, "same-site"), ("Origin", "http://other.app.test")],
        &[(SITE, "none")],
        &[("Origin", "null")],
        &[("Referer", "http://evil.test/kept")],
    ];
    for headers in refused {
        let seen = Seen::default();
        let mut browser = browser(&seen);
        let page = browser.get("/kept", &[]).await;

        let answer = browser.post(SUBMIT, &page.state(), headers).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{headers:?}");
        assert_eq!(browser.cookie, None, "after the submit {headers:?}: {}", answer.body);
        let answer = browser.get(&page.link("enter"), headers).await;
        match answer.status {
            StatusCode::SEE_OTHER => assert_eq!(answer.location(), "/kept?count=0&holds=Nothing"),
            status => assert_eq!(status, StatusCode::FORBIDDEN, "{headers:?}"),
        }

        assert_eq!(seen.runs.load(SeqCst), 0, "{headers:?}");
        assert_eq!(browser.cookie, None);
    }
}

#[tokio::test]
async fn an_event_of_an_older_browser_runs_by_its_origin_or_its_referer() {
    for (name, value) in [(ORIGIN, "http://app.test"), (REFERER, "http://app.test/kept")] {
        let seen = Seen::default();
        let mut browser = browser(&seen);
        let page = browser.get("/kept", &[]).await;
        let answer = browser.post(SUBMIT, &page.state(), &[(name.as_str(), value)]).await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{name}: {}", answer.body);
        assert_eq!(seen.runs.load(SeqCst), 1);
    }
}

#[tokio::test]
async fn a_token_of_another_page_or_changed_or_expired_runs_nothing() {
    let seen = Seen::default();
    let mut other = browser(&seen);
    let foreign = other.get("/lost", &[]).await.state();
    let own = other.get("/kept", &[]).await.state();
    let counted = other.get("/kept?count=7", &[]).await.state();
    let mixed = format!(
        "{}.{}",
        own.rsplit_once('.').unwrap().0,
        counted.rsplit_once('.').unwrap().1
    );
    for state in [foreign, mixed, "stateless.".to_owned(), "stateless.AAAA.n".to_owned()] {
        let answer = other.post(SUBMIT, &state, OWN).await;
        assert!(!answer.status.is_success(), "{state}");
    }

    let mut late = Browser::new(builder(&seen, Mode::Development).stateless_events_ttl(Duration::ZERO));
    let page = late.get("/kept", &[]).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    late.post(SUBMIT, &page.state(), OWN).await;
    late.get(&page.link("add"), OWN).await;

    assert_eq!(seen.runs.load(SeqCst), 0);
}

#[tokio::test]
async fn a_link_is_of_the_session_it_was_written_in() {
    let seen = Seen::default();
    let mut browser = browser(&seen);
    let before = browser.get("/kept", &[]).await;
    browser.get(&before.link("enter"), OWN).await;
    assert!(browser.cookie.is_some());
    assert_eq!(seen.runs.load(SeqCst), 1);

    // One written without a session, which anyone could have been given, runs in none.
    let answer = browser.get(&before.link("add"), OWN).await;
    assert_eq!(answer.location(), "/kept?count=0&holds=Nothing");
    assert_eq!(seen.runs.load(SeqCst), 1);

    let after = browser.get("/kept", &[]).await;
    let answer = browser.get(&after.link("add"), OWN).await;
    assert!(answer.location().contains("count=1"));

    // Nor does one of the session run without it.
    browser.cookie = None;
    let again = after.link("say");
    assert_eq!(browser.get(&again, OWN).await.status, StatusCode::SEE_OTHER);
    assert_eq!(seen.runs.load(SeqCst), 2);
}

#[tokio::test]
async fn an_event_sent_twice_runs_once() {
    let sealed = || SealedStore::signed(vec![SealingKey::generate(1)]);
    for is_sealed in [false, true] {
        let seen = Seen::default();
        let app = builder(&seen, Mode::Development);
        let mut browser = Browser::new(match is_sealed {
            true => app.store(sealed()),
            false => app,
        });

        let page = browser.get("/kept", &[]).await;
        let first = browser.post(SUBMIT, &page.state(), OWN).await;
        let second = browser.post(SUBMIT, &page.state(), OWN).await;
        assert!(first.location().contains("count=10"), "{}", first.location());
        assert_eq!(first.location(), second.location());
        assert_eq!(seen.runs.load(SeqCst), 1);

        let page = browser.get("/lost?count=1", &[]).await;
        let first = browser.get(&page.link("add"), OWN).await;
        let second = browser.get(&page.link("add"), OWN).await;
        assert_eq!((first.status, first.count()), (StatusCode::OK, 2));
        assert_eq!((second.status, second.count()), (StatusCode::OK, 1));
        assert!(second.body.contains("This was sent already"), "{}", second.body);
        assert_eq!(seen.runs.load(SeqCst), 2);

        let ajax = [OWN, &[("bails-ajax", "1")]].concat();
        let page = browser.get("/lost?count=1", &[]).await;
        browser.post("/lost?e=add.click", &page.state(), &ajax).await;
        let second = browser.post("/lost?e=add.click", &page.state(), &ajax).await;
        let answer: bails::AjaxResponse = serde_json::from_str(&second.body).unwrap();
        assert!(answer.page.unwrap().contains("This was sent already"));
        assert_eq!(seen.runs.load(SeqCst), 3);
    }
}

#[tokio::test]
async fn an_event_that_failed_runs_again() {
    let seen = Seen::default();
    let mut browser = browser(&seen);
    let page = browser.get("/kept", &[]).await;
    for runs in 1..3 {
        let answer = browser.get(&page.link("fail"), OWN).await;
        assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(seen.runs.load(SeqCst), runs);
    }
}

// The page's parameters.

/// Says that its URL keeps its state, and gives none.
struct Forgetful;

impl Page for Forgetful {
    type Params = ();
    type State = u32;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<u32> {
        Ok(0)
    }

    fn build(_: &u32) -> Box<dyn Component<u32>> {
        Box::new(Link::new(|count: &mut u32, _| *count += 1))
    }

    fn stateless_events() -> StatelessEvents {
        StatelessEvents::KeptInUrl
    }
}

#[tokio::test]
async fn a_page_that_keeps_its_state_in_the_url_must_give_its_parameters() {
    let mut tester = Tester::new(App::builder().mount::<Forgetful>("/").mode(Mode::Development).build());
    tester.get("/").await;
    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("its `params` gives none");
}
