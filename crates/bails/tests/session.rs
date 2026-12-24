//! Session data (#28): what a user's visit keeps across its pages, read and changed by pages and handlers, kept only
//! when there is something to keep and written only when it changed; a new id at login, nothing left at logout; its
//! timeouts; the session sealed into a cookie that cannot be changed; the language the user chose (#11); and the
//! listeners of the sessions and of the application's start and stop (#181); and the formats of their records, which
//! servers of two versions read and leave alone in a rolling deploy (#233).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::lifecycle::{ApplicationListener, SessionEnd, SessionEvent, SessionListener};
use bails::push::Timer;
use bails::session::{
    Forgotten, HOST_SESSION_DATA_COOKIE, SESSION_DATA_COOKIE, SESSION_FORMAT, SessionRenewal, Updated,
};
use bails::state::{HOST_SESSION_COOKIE, SESSION_COOKIE};
use bails::{
    Answer, App, AppBuilder, BoxFuture, Component, ComponentExt, DataPage, Label, Language, Link, Loaded,
    MemorySessionStore, Mode, PageContext, Resource, ResourceContext, Result, SealedSessionStore, SealingKey,
    SessionId, SessionKey, SessionStore, Texts, template,
};
use bails_test::{StatusCode, Tester};
use bytes::Bytes;
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use tower_service::Service;

// The page: who is logged in, how many visits, in which language.

#[template("templates/session.html")]
struct HomeView;

/// What the application keeps in each session.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
    visits: u32,
}

#[derive(Default, Serialize, Deserialize)]
struct Home {
    /// What a handler said, in the language of the request.
    said: String,
}

/// What the page shows of the session, which its `load` reads.
struct Seen {
    user: Option<String>,
    visits: u32,
    language: String,
}

type View = Loaded<Home, Seen>;

struct HomePage;

impl DataPage for HomePage {
    type Params = ();
    type State = Home;
    type Data = Seen;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Home> {
        Ok(Home::default())
    }

    async fn load(_state: &Home, cx: &PageContext<'_>) -> Result<Seen> {
        let (user, visits) = {
            let visit = cx.session::<Visit>()?;
            (visit.user.clone(), visit.visits)
        };
        Ok(Seen {
            user,
            visits,
            language: cx.language().to_string(),
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(HomeView {
            user: Label::new(|page: &View| page.data().user.clone().unwrap_or_else(|| "nobody".into())),
            visits: Label::new(|page: &View| page.data().visits).with_markup_id(),
            language: Label::new(|page: &View| page.data().language.clone()),
            said: Label::new(|page: &View| page.said.clone()).with_markup_id(),
            visit: Link::new(|_page: &mut View, cx| {
                cx.session::<Visit>().expect("the session").visits += 1;
                cx.add("visits");
            }),
            login: Link::new(|_page: &mut View, cx| {
                cx.renew_session();
                cx.session::<Visit>().expect("the session").user = Some("ana".into());
                cx.add("user");
            }),
            logout: Link::new(|_page: &mut View, cx| {
                cx.end_session();
                cx.redirect::<HomePage>(()).expect("the page is mounted");
            }),
            spanish: Link::new(|page: &mut View, cx| {
                cx.set_language(Language::parse("es"));
                page.said = cx.text("greeting").expect("the text");
                cx.add("said");
            }),
            browser: Link::new(|page: &mut View, cx| {
                cx.set_language(None);
                page.said = cx.text("greeting").expect("the text");
            }),
        })
    }
}

/// The end of a login through another site: a `GET` that logs the user in, and goes on to the home page.
struct Welcome;

impl Resource for Welcome {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        cx.renew_session()?;
        cx.session::<Visit>()?.user = Some("luis".into());
        Ok(Answer::redirect(&cx.url_of::<HomePage>(&())?))
    }
}

/// Holds a request of [`Slow`]: it tells when it began, and goes on once it is let.
#[derive(Clone, Default)]
struct Held {
    begun: Arc<Notify>,
    go_on: Arc<Notify>,
}

/// Counts a visit, and answers once it is let.
struct Slow;

impl Resource for Slow {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let held = cx
            .page_context()
            .extension::<Held>()
            .expect("the test holds it")
            .clone();
        cx.session::<Visit>()?.visits += 1;
        held.begun.notify_one();
        held.go_on.notified().await;
        Ok(Answer::text("done"))
    }
}

/// The key of the request's session, as a resource and a page's load see it.
struct KeyOf;

impl Resource for KeyOf {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let key = cx.session_key();
        assert_eq!(key, cx.page_context().session_key());
        Ok(Answer::text(
            key.map_or_else(|| "none".to_owned(), |key| key.to_string()),
        ))
    }
}

#[template("templates/keyed.html")]
struct KeyedView;

/// What the application puts into the requests' extensions, which a component reads as it renders.
#[derive(Clone)]
struct Shop(&'static str);

/// Writes the key of the request's session and the shop as it renders, from the request's context.
struct KeyLabel;

impl Component<()> for KeyLabel {
    fn render(&self, markup: &bails::Markup, _state: &(), cx: &mut bails::RenderContext<'_>) -> Result<()> {
        let page = cx.page_context().expect("a page renders for a request");
        let key = page
            .session_key()
            .map_or_else(|| "none".to_owned(), |key| key.to_string());
        let shop = page.extension::<Shop>().map_or("none", |shop| shop.0);
        cx.open_tag(markup);
        cx.out().text(&format!("{shop} {key}"));
        cx.close_tag(markup);
        Ok(())
    }
}

struct KeyedPage;

impl bails::Page for KeyedPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(KeyedView {
            key: KeyLabel.with_markup_id(),
            again: Link::new(|_: &mut (), cx| cx.add("key")),
        })
    }
}

fn texts() -> Texts {
    Texts::builder()
        .add("en", "greeting = Hello")
        .add("es", "greeting = Hola")
        .default_language("en")
        .build()
        .expect("the texts read")
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<HomePage>("/home")
        .mount_resource::<Welcome>("/welcome")
        .mount_resource::<Slow>("/slow")
        .mount_resource::<KeyOf>("/key")
        .mount::<KeyedPage>("/keyed")
        .extension(Shop("corner"))
        .session::<Visit>()
        .texts(texts())
        .mode(Mode::Development)
}

/// A store that counts how often a session is written.
#[derive(Default)]
struct Counting {
    store: MemorySessionStore,
    saves: AtomicUsize,
}

impl Counting {
    fn saves(&self) -> usize {
        self.saves.load(Ordering::Relaxed)
    }
}

impl SessionStore for Counting {
    fn save<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Option<String>>> {
        self.saves.fetch_add(1, Ordering::Relaxed);
        self.store.save(id, session, ttl)
    }

    fn update<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Updated>> {
        self.saves.fetch_add(1, Ordering::Relaxed);
        self.store.update(id, session, ttl)
    }

    fn load<'a>(&'a self, id: &'a SessionId, carried: Option<&'a str>) -> BoxFuture<'a, Result<Option<Bytes>>> {
        self.store.load(id, carried)
    }

    fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        self.store.remove(id)
    }
}

/// The content of the page's `<meta name="…">` element.
fn meta(tester: &Tester, name: &str) -> String {
    let start = format!("<meta name=\"{name}\" content=\"");
    let html = tester.html();
    let from = html.find(&start).unwrap_or_else(|| panic!("no meta {name} in {html}")) + start.len();
    html[from..].split('"').next().unwrap().to_owned()
}

/// Sleeps on the test's thread, the only one its runtime has, so the session's time passes.
fn wait(millis: u64) {
    std::thread::sleep(Duration::from_millis(millis));
}

// The tests.

#[tokio::test]
async fn the_session_keeps_its_data_across_requests_and_pages() {
    let store = Arc::new(MemorySessionStore::new());
    let mut tester = Tester::new(builder().session_store(Arc::clone(&store)).build());

    tester
        .start::<HomePage>(())
        .await
        .assert_text("user", "nobody")
        .assert_text("visits", "0");
    assert!(store.is_empty(), "a visit with nothing to keep keeps no session");

    tester.click("visit").await.assert_text("visits", "1");
    tester.click("visit").await.assert_text("visits", "2");

    assert_eq!(store.len(), 1);
    tester.start::<HomePage>(()).await.assert_text("visits", "2");
    tester.reload().await.assert_text("visits", "2");
}

#[tokio::test]
async fn a_session_is_written_only_when_it_changed() {
    let store = Arc::new(Counting::default());
    let mut tester = Tester::new(builder().session_store(Arc::clone(&store)).build());

    tester.start::<HomePage>(()).await;
    assert_eq!(store.saves(), 0);

    tester.click("visit").await;
    assert_eq!(store.saves(), 1);

    tester.reload().await;
    tester.start::<HomePage>(()).await.assert_text("visits", "1");
    assert_eq!(store.saves(), 1, "reading it writes nothing");

    tester.click("visit").await;
    assert_eq!(store.saves(), 2);
}

#[tokio::test]
async fn an_ajax_answer_shows_the_changed_session_and_a_login_or_a_language_loads_the_page_whole() {
    let mut tester = Tester::new(builder().build());
    tester.start::<HomePage>(()).await;
    let token = meta(&tester, "bails-token");

    tester
        .click("visit")
        .await
        .assert_updated("visits")
        .assert_text("visits", "1");

    tester.click("login").await.assert_text("user", "ana");
    assert!(tester.ajax_answer().is_none_or(|answer| answer.updates.is_empty()));
    assert_ne!(
        meta(&tester, "bails-token"),
        token,
        "the page has the new session's token"
    );

    tester
        .click("spanish")
        .await
        .assert_text("said", "Hola")
        .assert_text("language", "es");
    assert!(tester.ajax_answer().is_none_or(|answer| answer.updates.is_empty()));
}

#[tokio::test]
async fn a_login_renews_the_id_and_keeps_the_data() {
    let mut tester = Tester::new(builder().build());
    tester.start::<HomePage>(()).await;
    tester.click("visit").await;
    let before = tester.url().to_owned();
    let (old_id, old_token) = (
        tester.cookie(SESSION_COOKIE).unwrap().to_owned(),
        meta(&tester, "bails-token"),
    );

    tester
        .click("login")
        .await
        .assert_page::<HomePage>()
        .assert_text("user", "ana")
        .assert_text("visits", "1");

    let id = tester.cookie(SESSION_COOKIE).unwrap().to_owned();
    assert_ne!(id, old_id, "a new id");
    assert_ne!(meta(&tester, "bails-token"), old_token, "a new request token");
    tester.click("visit").await.assert_text("visits", "2");
    tester.get(&before).await.assert_status(StatusCode::GONE);

    // The old id's cookie finds nothing: neither the session nor its pages.
    let mut kept = Tester::new(tester.app().clone());
    kept.set_cookie(SESSION_COOKIE, &old_id);
    kept.get(&before).await.assert_status(StatusCode::GONE);
    kept.start::<HomePage>(())
        .await
        .assert_text("user", "nobody")
        .assert_text("visits", "0");
}

#[tokio::test]
async fn after_a_login_by_a_link_the_pages_links_have_the_new_sessions_keys() {
    let mut tester = Tester::new(builder().build());
    tester.set_javascript(false);
    tester.start::<HomePage>(()).await;
    let old_id = tester.cookie(SESSION_COOKIE).unwrap().to_owned();
    let old_visit = tester.element("visit").unwrap().attribute("href").unwrap().to_owned();

    // Without the client, the login's link renews the id, and the browser goes on to the page, rendered under it.
    tester.click("login").await.assert_text("user", "ana");
    let id = tester.cookie(SESSION_COOKIE).unwrap().to_owned();
    assert_ne!(id, old_id, "a new id");
    let visit = tester.element("visit").unwrap().attribute("href").unwrap().to_owned();
    let key = |href: &str| href.rsplit('~').next().unwrap().to_owned();
    assert_ne!(key(&visit), key(&old_visit), "the link's key is the new session's");

    // The new session's link goes with its cookie, the next versions' too; followed again later, its render spent, it
    // goes to what it made the first time, and counts no visit (#176).
    tester.click("visit").await.assert_text("visits", "1");
    tester.click("visit").await.assert_text("visits", "2");
    tester.get(&visit).await.assert_text("visits", "2");

    // The old id's cookie sends nothing, with either link, and the new one nothing with the old page's.
    let mut kept = Tester::new(tester.app().clone());
    kept.set_cookie(SESSION_COOKIE, &old_id);
    kept.get(&visit).await.assert_status(StatusCode::GONE);
    kept.get(&old_visit).await.assert_status(StatusCode::GONE);
    tester.get(&old_visit).await.assert_status(StatusCode::GONE);
    tester.start::<HomePage>(()).await.assert_text("visits", "2");
}

#[tokio::test]
async fn the_session_key_names_the_session_without_its_id_and_a_login_changes_it() {
    let mut tester = Tester::new(builder().build());
    assert_eq!(tester.fetch_url("/key").await.text(), "none", "no session yet");
    tester.start::<HomePage>(()).await;
    let id = tester.cookie(SESSION_COOKIE).unwrap().to_owned();

    let key = tester.fetch_url("/key").await.text().to_owned();
    assert_eq!(key.len(), 43, "{key}");
    assert!(!key.contains(&id) && key != meta(&tester, "bails-token"));
    assert_eq!(tester.fetch_url("/key").await.text(), key, "the same for the session");

    tester.click("login").await;
    assert_ne!(tester.fetch_url("/key").await.text(), key, "another after a login");
    let mut other = Tester::new(tester.app().clone());
    other.start::<HomePage>(()).await;
    assert_ne!(other.fetch_url("/key").await.text(), key, "another session's");
}

#[tokio::test]
async fn a_component_renders_with_the_requests_context() {
    let mut tester = Tester::new(builder().build());
    tester.start::<KeyedPage>(()).await;
    let key = tester.fetch_url("/key").await.text().to_owned();
    tester.assert_text("key", &format!("corner {key}"));

    tester.set_javascript(true);
    tester.click("again").await.assert_updated("key");
    tester.assert_text("key", &format!("corner {key}"));
}

#[tokio::test]
async fn a_logout_ends_the_session_with_its_data_and_its_pages() {
    let store = Arc::new(MemorySessionStore::new());
    let mut tester = Tester::new(builder().session_store(Arc::clone(&store)).build());
    tester.start::<HomePage>(()).await;
    tester.click("login").await;
    tester.click("spanish").await.assert_text("language", "es");
    let page = tester.url().to_owned();
    let id = tester.cookie(SESSION_COOKIE).unwrap().to_owned();

    tester
        .click("logout")
        .await
        .assert_page::<HomePage>()
        .assert_text("user", "nobody")
        .assert_text("visits", "0")
        .assert_text("language", "en");

    assert_ne!(tester.cookie(SESSION_COOKIE).unwrap(), id, "a new id");
    assert!(store.is_empty());
    tester.get(&page).await.assert_status(StatusCode::GONE);

    let mut kept = Tester::new(tester.app().clone());
    kept.set_cookie(SESSION_COOKIE, &id);
    kept.get(&page).await.assert_status(StatusCode::GONE);
    kept.start::<HomePage>(()).await.assert_text("user", "nobody");
}

/// Clicks `link` while another request of the same session, which changes it, is being answered: gives the application's
/// store, the cookie both requests brought, and the tester of the other request.
async fn click_during_a_request(link: &'static str, heard: &Heard) -> (Arc<MemorySessionStore>, String, Tester) {
    let store = Arc::new(MemorySessionStore::new());
    let app = heard_by(builder().session_store(Arc::clone(&store)), heard);
    let mut tester = Tester::new(app.clone());
    tester.start::<HomePage>(()).await;
    tester.click("login").await.assert_text("user", "ana");
    let cookie = tester.cookie(SESSION_COOKIE).unwrap().to_owned();
    heard.take();

    let held = Held::default();
    let mut other = Tester::new(app).with_extension(held.clone());
    other.set_cookie(SESSION_COOKIE, &cookie);
    let (slow, ()) = tokio::join!(other.fetch::<Slow>(()), async {
        held.begun.notified().await;
        tester.click(link).await;
        held.go_on.notify_one();
    });
    assert_eq!(slow.status(), StatusCode::OK);
    assert_eq!(slow.text(), "done");
    assert_eq!(
        slow.header("set-cookie"),
        None,
        "its session ended, so it gets no cookie"
    );
    (store, cookie, other)
}

#[tokio::test]
async fn a_request_in_flight_during_a_logout_does_not_bring_the_session_back() {
    let heard = Heard::default();
    let (store, cookie, other) = click_during_a_request("logout", &heard).await;

    assert!(store.is_empty(), "the request in flight wrote the session again");
    let mut kept = Tester::new(other.app().clone());
    kept.set_cookie(SESSION_COOKIE, &cookie);
    kept.start::<HomePage>(())
        .await
        .assert_text("user", "nobody")
        .assert_text("visits", "0");
    assert_eq!(heard.take().len(), 2, "each listener hears the logout alone");
}

#[tokio::test]
async fn a_request_in_flight_during_a_login_does_not_bring_the_old_id_back() {
    let heard = Heard::default();
    let (store, cookie, other) = click_during_a_request("login", &heard).await;

    assert_eq!(store.len(), 1, "the session is kept under its new id alone");
    let mut kept = Tester::new(other.app().clone());
    kept.set_cookie(SESSION_COOKIE, &cookie);
    kept.start::<HomePage>(()).await.assert_text("user", "nobody");
}

/// A store whose sessions end right after they are read, once the test says so, as another request's logout does.
#[derive(Default)]
struct EndsOnceRead {
    store: MemorySessionStore,
    ends: AtomicBool,
}

impl SessionStore for EndsOnceRead {
    fn save<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Option<String>>> {
        self.store.save(id, session, ttl)
    }

    fn update<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Updated>> {
        self.store.update(id, session, ttl)
    }

    fn load<'a>(&'a self, id: &'a SessionId, carried: Option<&'a str>) -> BoxFuture<'a, Result<Option<Bytes>>> {
        Box::pin(async move {
            let found = self.store.load(id, carried).await;
            if self.ends.load(Ordering::Relaxed) {
                self.store.remove(id).await?;
            }
            found
        })
    }

    fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        self.store.remove(id)
    }
}

#[tokio::test]
async fn a_read_or_a_keep_alive_in_flight_during_a_logout_does_not_bring_the_session_back() {
    for keep_alive in [false, true] {
        let store = Arc::new(EndsOnceRead::default());
        let app = builder()
            .session_store(Arc::clone(&store))
            .session_idle_timeout(Duration::from_secs(1))
            .session_end_page("/home")
            .build();
        let mut tester = Tester::new(app.clone());
        tester.start::<HomePage>(()).await;
        tester.click("login").await;
        let cookie = format!("{SESSION_COOKIE}={}", tester.cookie(SESSION_COOKIE).unwrap());
        wait(300);
        store.ends.store(true, Ordering::Relaxed);

        if keep_alive {
            let request = http::Request::post("http://localhost/_bails/session")
                .header("host", "localhost")
                .header("origin", "http://localhost")
                .header("sec-fetch-site", "same-origin")
                .header("cookie", &cookie)
                .body(bails::Body::empty())
                .unwrap();
            let answer = app.clone().call(request).await.unwrap();
            assert_eq!(answer.status(), StatusCode::OK);
            assert!(answer.headers().get("set-cookie").is_none());
            let body = http_body_util::BodyExt::collect(answer.into_body())
                .await
                .unwrap()
                .to_bytes();
            assert_eq!(&body[..], br#"{"redirect":"/home"}"#);
        } else {
            let mut headers = http::HeaderMap::new();
            headers.insert("cookie", cookie.parse().unwrap());
            let read = app
                .read_session::<Visit>(&headers, SessionRenewal::Renew)
                .await
                .unwrap();
            assert!(read.is_none(), "the session ended as it was read");
        }
        assert!(store.store.is_empty(), "keep-alive {keep_alive}: the session came back");
    }
}

#[tokio::test]
async fn a_resource_logs_in_with_a_new_id_but_makes_no_session() {
    let mut tester = Tester::new(builder().build());
    tester.start::<HomePage>(()).await;
    tester.click("visit").await;
    let old_id = tester.cookie(SESSION_COOKIE).unwrap().to_owned();

    tester
        .get("/welcome")
        .await
        .assert_page::<HomePage>()
        .assert_text("user", "luis")
        .assert_text("visits", "1");
    assert_ne!(tester.cookie(SESSION_COOKIE).unwrap(), old_id);

    let mut stranger = Tester::new(tester.app().clone());
    let fetched = stranger.fetch::<Welcome>(()).await;
    assert_eq!(fetched.status(), StatusCode::SEE_OTHER);
    assert_eq!(stranger.cookie(SESSION_COOKIE), None, "a resource makes no session");
    stranger.get("/welcome").await.assert_text("user", "nobody");
}

#[tokio::test]
async fn a_session_expires_when_idle_and_each_request_renews_it() {
    let mut tester = Tester::new(builder().session_idle_timeout(Duration::from_millis(600)).build());
    tester.start::<HomePage>(()).await;
    tester.click("visit").await;

    for _ in 0..4 {
        wait(300);
        tester.start::<HomePage>(()).await.assert_text("visits", "1");
    }
    wait(700);

    tester.start::<HomePage>(()).await.assert_text("visits", "0");
}

#[tokio::test]
async fn a_session_expires_at_its_absolute_timeout_however_busy() {
    let mut tester = Tester::new(
        builder()
            .session_idle_timeout(Duration::from_secs(3600))
            .session_absolute_timeout(Duration::from_millis(500))
            .build(),
    );
    tester.start::<HomePage>(()).await;
    tester.click("visit").await;

    wait(300);
    tester.start::<HomePage>(()).await.assert_text("visits", "1");
    wait(300);
    tester.start::<HomePage>(()).await.assert_text("visits", "0");
}

#[tokio::test]
async fn the_session_can_be_sealed_into_a_cookie() {
    let store = SealedSessionStore::encrypted(vec![SealingKey::generate(1)]);
    let mut tester = Tester::new(builder().session_store(store).build());

    tester.start::<HomePage>(()).await;
    assert_eq!(tester.cookie(SESSION_DATA_COOKIE), None, "nothing to keep");

    tester.click("visit").await.assert_text("visits", "1");
    let visited = tester
        .cookie(SESSION_DATA_COOKIE)
        .expect("the session's cookie")
        .to_owned();
    tester.start::<HomePage>(()).await.assert_text("visits", "1");

    tester
        .click("login")
        .await
        .assert_text("user", "ana")
        .assert_text("visits", "1");
    assert_ne!(tester.cookie(SESSION_DATA_COOKIE).unwrap(), visited);

    tester.click("logout").await.assert_text("user", "nobody");
    assert_eq!(tester.cookie(SESSION_DATA_COOKIE), None, "the cookie is removed");
}

#[tokio::test]
async fn a_changed_session_cookie_is_refused_and_removed() {
    let store = SealedSessionStore::signed(vec![SealingKey::generate(1)]);
    let mut tester = Tester::new(builder().session_store(store).build());
    tester.start::<HomePage>(()).await;
    tester.click("visit").await;
    let mut cookie: Vec<char> = tester.cookie(SESSION_DATA_COOKIE).unwrap().chars().collect();
    let middle = cookie.len() / 2;
    cookie[middle] = if cookie[middle] == 'A' { 'B' } else { 'A' };
    tester.set_cookie(SESSION_DATA_COOKIE, &cookie.into_iter().collect::<String>());

    tester.start::<HomePage>(()).await.assert_status(StatusCode::FORBIDDEN);

    assert_eq!(tester.cookie(SESSION_DATA_COOKIE), None);
    tester
        .start::<HomePage>(())
        .await
        .assert_status(StatusCode::OK)
        .assert_text("visits", "0");
}

// Strict session ids (#236).

/// The id the tester's cookie holds, and whether it says the store keeps the session.
fn id_cookie(tester: &Tester, name: &str) -> (String, bool) {
    let value = tester.cookie(name).expect("a session id's cookie");
    let mut parts = value.split('.');
    let id = parts.next().unwrap().to_owned();
    (id, parts.next() == Some("k"))
}

#[tokio::test]
async fn an_id_the_application_did_not_sign_is_never_adopted() {
    let store = Arc::new(MemorySessionStore::new());
    let app = builder().session_store(Arc::clone(&store)).build();
    let mut ana = Tester::new(app.clone());
    ana.start::<HomePage>(()).await;
    ana.click("visit").await;
    let signed = ana.cookie(SESSION_COOKIE).unwrap().to_owned();
    let (id, kept) = id_cookie(&ana, SESSION_COOKIE);
    assert!(kept);
    let tag = signed.rsplit('.').next().unwrap();
    let chosen = "0123456789abcdef0123456789abcdef";

    for forged in [
        chosen.to_owned(),
        id.clone(),
        format!("{chosen}.n.{tag}"),
        format!("{id}.n.{tag}"),
        format!("{id}.k.{}", "A".repeat(22)),
        format!("{signed}.k"),
    ] {
        let mut eve = Tester::new(app.clone());
        eve.set_cookie(SESSION_COOKIE, &forged);
        eve.start::<HomePage>(()).await.assert_text("visits", "0");
        let (given, kept) = id_cookie(&eve, SESSION_COOKIE);
        assert!(given != id && given != chosen && !kept, "{forged} got {given}");
        eve.click("visit").await.assert_text("visits", "1");
        assert_eq!(id_cookie(&eve, SESSION_COOKIE).0, given);
    }
    assert_eq!(store.load(&SessionId::new(chosen), None).await.unwrap(), None);
    ana.start::<HomePage>(()).await.assert_text("visits", "1");
}

#[tokio::test]
async fn a_visitor_who_keeps_nothing_keeps_the_id_and_its_pages_and_the_cookie_says_when_the_store_keeps_it() {
    let store = Arc::new(MemorySessionStore::new());
    let mut tester = Tester::new(builder().session_store(Arc::clone(&store)).build());
    tester.start::<KeyedPage>(()).await;
    let first = tester.cookie(SESSION_COOKIE).unwrap().to_owned();
    let (id, kept) = id_cookie(&tester, SESSION_COOKIE);
    assert!(!kept, "nothing kept yet");

    tester.click("again").await.assert_updated("key");
    tester.start::<HomePage>(()).await;
    assert_eq!(
        tester.cookie(SESSION_COOKIE).unwrap(),
        first,
        "the same id, and the same cookie"
    );
    assert!(store.is_empty());

    tester.click("visit").await.assert_text("visits", "1");
    assert_eq!(
        id_cookie(&tester, SESSION_COOKIE),
        (id.clone(), true),
        "the same id, now kept"
    );
    let kept = tester.cookie(SESSION_COOKIE).unwrap().to_owned();
    tester.click("visit").await.assert_text("visits", "2");
    assert_eq!(tester.cookie(SESSION_COOKIE).unwrap(), kept, "not sent again");
}

#[tokio::test]
async fn a_session_whose_time_ran_out_starts_anew_under_a_new_id_and_its_pages_go() {
    let store = Arc::new(MemorySessionStore::new());
    let mut tester = Tester::new(
        builder()
            .session_store(Arc::clone(&store))
            .session_idle_timeout(Duration::from_millis(300))
            .build(),
    );
    tester.start::<HomePage>(()).await;
    tester.click("visit").await;
    let page = tester.url().to_owned();
    let (old, _) = id_cookie(&tester, SESSION_COOKIE);
    let old = SessionId::new(old);
    wait(400);

    tester.get(&page).await.assert_status(StatusCode::GONE);
    tester.start::<HomePage>(()).await.assert_text("visits", "0");
    let (id, kept) = id_cookie(&tester, SESSION_COOKIE);
    assert!(id != old.as_str() && !kept, "a new id");
    tester.click("visit").await.assert_text("visits", "1");

    assert_eq!(
        store.take_expired(10).await.unwrap(),
        [(old.clone(), Forgotten::Expired)],
        "the old session is told of once"
    );
    assert_eq!(store.load(&old, None).await.unwrap(), None, "its id is not used again");

    // A session the store forgot otherwise, as another server took it, starts anew too.
    let id = SessionId::new(id);
    assert!(store.take(&id).await.unwrap());
    tester.start::<HomePage>(()).await.assert_text("visits", "0");
    assert_ne!(id_cookie(&tester, SESSION_COOKIE).0, id.as_str());
}

#[tokio::test]
async fn a_cookie_signed_with_a_secret_used_before_is_taken_and_signed_again() {
    let store = Arc::new(MemorySessionStore::new());
    let (old, new) = ([1; 32], [2; 32]);
    let mut tester = Tester::new(builder().session_store(Arc::clone(&store)).secret(old).build());
    tester.start::<HomePage>(()).await;
    tester.click("visit").await;
    let signed = tester.cookie(SESSION_COOKIE).unwrap().to_owned();
    let (id, _) = id_cookie(&tester, SESSION_COOKIE);

    let rotated = builder()
        .session_store(Arc::clone(&store))
        .secret(new)
        .previous_secrets([old])
        .build();
    let mut after = Tester::new(rotated);
    after.set_cookie(SESSION_COOKIE, &signed);
    after.start::<HomePage>(()).await.assert_text("visits", "1");
    let resigned = after.cookie(SESSION_COOKIE).unwrap().to_owned();
    assert_ne!(resigned, signed, "signed again");
    assert_eq!(
        id_cookie(&after, SESSION_COOKIE),
        (id.clone(), true),
        "the same session"
    );
    after.start::<HomePage>(()).await;
    assert_eq!(after.cookie(SESSION_COOKIE).unwrap(), resigned, "once");

    let mut dropped = Tester::new(builder().session_store(Arc::clone(&store)).secret(new).build());
    dropped.set_cookie(SESSION_COOKIE, &signed);
    dropped.start::<HomePage>(()).await.assert_text("visits", "0");
    assert_ne!(
        id_cookie(&dropped, SESSION_COOKIE).0,
        id,
        "a secret dropped signs nothing"
    );
}

#[tokio::test]
async fn in_production_the_cookies_have_the_host_prefix_and_a_bare_one_is_ignored() {
    let store = Arc::new(MemorySessionStore::new());
    let app = builder()
        .session_store(Arc::clone(&store))
        .mode(Mode::Production)
        .build();
    let mut tester = Tester::new(app.clone());
    tester.start::<HomePage>(()).await.assert_status(StatusCode::OK);
    assert_eq!(tester.cookie(SESSION_COOKIE), None);
    let value = tester
        .cookie(HOST_SESSION_COOKIE)
        .expect("the prefixed cookie")
        .to_owned();

    // A cookie of the bare name, as another site of the domain could set, is ignored, even one the application signed.
    let mut tossed = Tester::new(app.clone());
    tossed.set_cookie(SESSION_COOKIE, &value);
    tossed.start::<HomePage>(()).await.assert_status(StatusCode::OK);
    assert_ne!(tossed.cookie(HOST_SESSION_COOKIE).unwrap(), value);
    assert_eq!(tossed.session_id().unwrap(), {
        let given = tossed.cookie(HOST_SESSION_COOKIE).unwrap();
        SessionId::new(given.split('.').next().unwrap())
    });

    let request = http::Request::get("/home")
        .header(http::header::HOST, "bails.test")
        .body(bails::Body::empty())
        .unwrap();
    let response = app.clone().call(request).await.unwrap();
    let set: Vec<&str> = response
        .headers()
        .get_all(http::header::SET_COOKIE)
        .iter()
        .map(|value| value.to_str().unwrap())
        .collect();
    assert!(
        set.iter().any(|cookie| cookie.starts_with("__Host-bails-session=")
            && cookie.ends_with("; Path=/; Secure; HttpOnly; SameSite=Lax")
            && !cookie.contains("Domain")),
        "{set:?}"
    );

    let sealed = builder()
        .session_store(SealedSessionStore::signed(vec![SealingKey::generate(1)]))
        .mode(Mode::Production)
        .build();
    let mut tester = Tester::new(sealed);
    tester.start::<HomePage>(()).await;
    tester.get("/welcome").await.assert_status(StatusCode::OK);
    assert!(tester.cookie(HOST_SESSION_DATA_COOKIE).is_some());
    assert_eq!(tester.cookie(SESSION_DATA_COOKIE), None);
}

#[tokio::test]
async fn the_language_the_user_chose_is_kept_in_the_session() {
    let mut tester = Tester::new(builder().build());
    tester.set_header(ACCEPT_LANGUAGE, "en-US,en;q=0.9");
    tester.start::<HomePage>(()).await.assert_text("language", "en");

    tester
        .click("spanish")
        .await
        .assert_text("language", "es")
        .assert_text("said", "Hola");
    tester.start::<HomePage>(()).await.assert_text("language", "es");

    tester
        .click("browser")
        .await
        .assert_text("language", "en")
        .assert_text("said", "Hello");
}

#[tokio::test]
async fn a_chosen_language_the_application_does_not_speak_counts_as_none() {
    let mut tester = Tester::new(
        builder()
            .texts(Texts::builder().add("en", "greeting = Hello").build().unwrap())
            .build(),
    );
    tester.set_header(ACCEPT_LANGUAGE, "en");
    tester.start::<HomePage>(()).await;

    tester
        .click("spanish")
        .await
        .assert_text("language", "en")
        .assert_text("said", "Hello");
}

#[tokio::test]
async fn a_session_of_another_type_or_none_is_an_internal_error() {
    let mut tester = Tester::new(
        App::builder()
            .mount::<HomePage>("/home")
            .mode(Mode::Development)
            .build(),
    );

    tester
        .start::<HomePage>(())
        .await
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("AppBuilder::session");

    let mut tester = Tester::new(
        App::builder()
            .mount::<HomePage>("/home")
            .session::<String>()
            .mode(Mode::Development)
            .build(),
    );
    tester
        .start::<HomePage>(())
        .await
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("is `alloc::string::String`, not `session::Visit`");
}

// The session listeners (#181).

/// What the session listeners heard, in order, each line prefixed with the listener's name.
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<String>>>);

impl Heard {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }

    fn push(&self, line: String) {
        self.0.lock().unwrap().push(line);
    }
}

/// A session listener that writes what it hears into `heard`, named `name`: the session's key, the user and visits
/// it keeps, its language and the request's shop.
struct Hearing {
    name: &'static str,
    heard: Heard,
}

impl Hearing {
    fn line(&self, what: &str, session: &SessionEvent<'_>) -> String {
        let kept = session
            .data::<Visit>()
            .map_or_else(|| "-".to_owned(), |visit| format!("{:?}/{}", visit.user, visit.visits));
        let language = session.language().map_or_else(|| "-".to_owned(), ToString::to_string);
        let shop = session.extension::<Shop>().map_or("-", |shop| shop.0);
        format!("{} {what} {} {kept} {language} {shop}", self.name, session.key())
    }
}

impl SessionListener for Hearing {
    fn created(&self, session: &SessionEvent<'_>) {
        self.heard.push(self.line("created", session));
    }

    fn renewed(&self, session: &SessionEvent<'_>, previous: &SessionKey) {
        self.heard.push(self.line(&format!("renewed from {previous}"), session));
    }

    fn language_changed(&self, session: &SessionEvent<'_>) {
        self.heard.push(self.line("language", session));
    }

    fn ended(&self, session: &SessionEvent<'_>, end: SessionEnd) {
        self.heard.push(self.line(&format!("ended {end:?}"), session));
    }
}

/// An application whose two session listeners, `a` then `b`, write into `heard`.
fn heard_by(builder: AppBuilder, heard: &Heard) -> App {
    builder
        .session_listener(Hearing {
            name: "a",
            heard: heard.clone(),
        })
        .session_listener(Hearing {
            name: "b",
            heard: heard.clone(),
        })
        .build()
}

/// The key of the tester's session, as the application gives it.
async fn key(tester: &mut Tester) -> String {
    tester.fetch::<KeyOf>(()).await.text().to_owned()
}

#[tokio::test]
async fn the_session_listeners_hear_a_session_created_renewed_its_language_changed_and_ended_by_a_logout() {
    let heard = Heard::default();
    let mut tester = Tester::new(heard_by(builder(), &heard));

    tester.start::<HomePage>(()).await;
    tester.click("visit").await.assert_text("visits", "1");
    let first = key(&mut tester).await;
    assert_eq!(
        heard.take(),
        [
            format!("a created {first} None/1 - corner"),
            format!("b created {first} None/1 - corner"),
        ],
        "a visit that keeps something creates the session, which each listener hears in turn"
    );

    tester.click("visit").await.assert_text("visits", "2");
    assert_eq!(heard.take(), Vec::<String>::new(), "a change is no news");

    tester.click("login").await.assert_text("user", "ana");
    let second = key(&mut tester).await;
    assert_ne!(first, second);
    assert_eq!(
        heard.take(),
        [
            format!("a renewed from {first} {second} Some(\"ana\")/2 - corner"),
            format!("b renewed from {first} {second} Some(\"ana\")/2 - corner"),
        ]
    );

    tester.click("spanish").await.assert_text("language", "es");
    tester.click("spanish").await;
    assert_eq!(
        heard.take(),
        [
            format!("a language {second} Some(\"ana\")/2 es corner"),
            format!("b language {second} Some(\"ana\")/2 es corner"),
        ],
        "the same language again is no change"
    );

    tester.click("logout").await.assert_text("user", "nobody");
    assert_eq!(
        heard.take(),
        [
            format!("a ended Logout {second} - - corner"),
            format!("b ended Logout {second} - - corner"),
        ],
        "a session that ended keeps nothing to show"
    );
    tester.start::<HomePage>(()).await;
    assert_eq!(heard.take(), Vec::<String>::new());
}

#[tokio::test]
async fn a_visitor_who_keeps_nothing_is_never_heard_of_and_a_login_creates_their_session() {
    let heard = Heard::default();
    let mut tester = Tester::new(heard_by(builder(), &heard));

    tester.start::<HomePage>(()).await;
    tester.reload().await;
    tester.click("browser").await;
    tester.click("logout").await;
    assert_eq!(heard.take(), Vec::<String>::new());

    tester.click("login").await.assert_text("user", "ana");
    let session = key(&mut tester).await;
    assert_eq!(
        heard.take(),
        [
            format!("a created {session} Some(\"ana\")/0 - corner"),
            format!("b created {session} Some(\"ana\")/0 - corner"),
        ],
        "a login with nothing kept before is a session created, not renewed"
    );
}

#[tokio::test]
async fn a_session_ends_once_though_two_requests_log_out() {
    let heard = Heard::default();
    let mut tester = Tester::new(heard_by(builder(), &heard));
    tester.start::<HomePage>(()).await;
    tester.click("visit").await;
    let session = key(&mut tester).await;
    let cookie = tester.cookie(SESSION_COOKIE).unwrap().to_owned();
    heard.take();

    // A second browser window, with the same cookie, logs out after the first: the session is no longer there.
    let mut other = Tester::new(tester.app().clone());
    other.set_cookie(SESSION_COOKIE, &cookie);
    other.start::<HomePage>(()).await.assert_text("visits", "1");
    tester.click("logout").await;
    other.click("logout").await;

    assert_eq!(
        heard.take(),
        [
            format!("a ended Logout {session} - - corner"),
            format!("b ended Logout {session} - - corner"),
        ]
    );
}

#[tokio::test]
async fn the_sweep_tells_of_the_sessions_whose_time_ran_out_once_and_removes_their_pages() {
    let heard = Heard::default();
    let app = heard_by(builder().session_idle_timeout(Duration::from_secs(1)), &heard);
    let mut tester = Tester::new(app.clone());
    tester.start::<HomePage>(()).await;
    tester.click("visit").await;
    let page = tester.url().to_owned();
    let session = key(&mut tester).await;
    heard.take();

    assert_eq!(app.sweep_sessions().await.unwrap(), 0, "nothing ended yet");
    wait(1_500);
    assert_eq!(app.sweep_sessions().await.unwrap(), 1);
    assert_eq!(
        heard.take(),
        [
            format!("a ended Expired {session} - - -"),
            format!("b ended Expired {session} - - -"),
        ],
        "the sweep runs in no request"
    );
    assert_eq!(app.sweep_sessions().await.unwrap(), 0);

    let mut back = Tester::new(app);
    back.set_cookie(SESSION_COOKIE, tester.cookie(SESSION_COOKIE).unwrap());
    back.get(&page).await.assert_status(StatusCode::GONE);
    back.start::<HomePage>(()).await.assert_text("visits", "0");
    assert_eq!(
        heard.take(),
        Vec::<String>::new(),
        "the browser that comes back starts anew"
    );
}

#[tokio::test]
async fn the_sweep_tells_of_the_sessions_a_full_memory_store_let_go() {
    let heard = Heard::default();
    let app = heard_by(builder().session_store(MemorySessionStore::with_limit(1)), &heard);
    let mut first = Tester::new(app.clone());
    first.start::<HomePage>(()).await;
    first.click("visit").await;
    let session = key(&mut first).await;
    let mut second = Tester::new(app.clone());
    second.start::<HomePage>(()).await;
    second.click("visit").await;
    heard.take();

    assert_eq!(app.sweep_sessions().await.unwrap(), 1);
    assert_eq!(
        heard.take(),
        [
            format!("a ended Evicted {session} - - -"),
            format!("b ended Evicted {session} - - -"),
        ]
    );
}

/// A store that keeps its sessions ten times longer than it is asked to, as one whose clock runs behind the
/// application's.
struct Lenient(MemorySessionStore);

impl SessionStore for Lenient {
    fn save<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Option<String>>> {
        self.0.save(id, session, ttl * 10)
    }

    fn update<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Updated>> {
        self.0.update(id, session, ttl * 10)
    }

    fn load<'a>(&'a self, id: &'a SessionId, carried: Option<&'a str>) -> BoxFuture<'a, Result<Option<Bytes>>> {
        self.0.load(id, carried)
    }

    fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        self.0.remove(id)
    }

    fn take<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<bool>> {
        self.0.take(id)
    }
}

#[tokio::test]
async fn a_request_that_finds_its_session_expired_by_the_applications_clock_or_unreadable_tells_of_its_end() {
    let heard = Heard::default();
    let app = heard_by(
        builder()
            .session_store(Lenient(MemorySessionStore::new()))
            .session_idle_timeout(Duration::from_secs(1)),
        &heard,
    );
    let mut tester = Tester::new(app.clone());
    tester.start::<HomePage>(()).await;
    tester.click("visit").await;
    let session = key(&mut tester).await;
    heard.take();

    wait(1_500);
    tester.start::<HomePage>(()).await.assert_text("visits", "0");
    assert_eq!(
        heard.take(),
        [
            format!("a ended Expired {session} - - corner"),
            format!("b ended Expired {session} - - corner"),
        ],
        "the request that took the record tells, in its own context"
    );
    assert_eq!(app.sweep_sessions().await.unwrap(), 0, "taken, it is not swept again");

    let store = Arc::new(MemorySessionStore::new());
    let app = heard_by(builder().session_store(Arc::clone(&store)), &heard);
    let mut tester = Tester::new(app);
    tester.start::<HomePage>(()).await;
    tester.click("visit").await;
    let session = key(&mut tester).await;
    heard.take();
    store
        .save(
            &tester.session_id().unwrap(),
            // Of the newest format, with fields that do not fit it (#233).
            Bytes::from_static(&[bails::session::SESSION_FORMAT, 0xff, 0xff]),
            Duration::from_secs(60),
        )
        .await
        .unwrap();
    tester.start::<HomePage>(()).await.assert_text("visits", "0");
    assert_eq!(
        heard.take(),
        [
            format!("a ended Unreadable {session} - - corner"),
            format!("b ended Unreadable {session} - - corner"),
        ]
    );
}

/// A session listener that panics at whatever it hears.
struct Panicking;

impl SessionListener for Panicking {
    fn created(&self, _session: &SessionEvent<'_>) {
        panic!("a listener's bug");
    }
}

#[tokio::test]
async fn a_session_listener_that_panics_fails_nothing_and_the_others_still_hear() {
    let heard = Heard::default();
    let mut tester = Tester::new(
        builder()
            .session_listener(Panicking)
            .session_listener(Hearing {
                name: "after",
                heard: heard.clone(),
            })
            .build(),
    );
    tester.start::<HomePage>(()).await;
    tester.click("visit").await.assert_text("visits", "1");
    let session = key(&mut tester).await;

    assert_eq!(heard.take(), [format!("after created {session} None/1 - corner")]);
    tester.reload().await.assert_text("visits", "1");
}

#[tokio::test]
async fn a_session_kept_in_the_browser_tells_of_its_creation_and_its_logout() {
    let heard = Heard::default();
    let mut tester = Tester::new(heard_by(
        builder().session_store(SealedSessionStore::encrypted(vec![SealingKey::generate(1)])),
        &heard,
    ));
    tester.start::<HomePage>(()).await;
    tester.click("visit").await;
    let session = key(&mut tester).await;
    tester.click("logout").await;

    assert_eq!(
        heard.take(),
        [
            format!("a created {session} None/1 - corner"),
            format!("b created {session} None/1 - corner"),
            format!("a ended Logout {session} - - corner"),
            format!("b ended Logout {session} - - corner"),
        ]
    );
}

// The application listeners (#181).

/// An application listener that writes into `heard` what it hears, and stops as `stop` says.
struct Running {
    name: &'static str,
    heard: Heard,
    stop: Stop,
}

#[derive(Clone, Copy)]
enum Stop {
    Done,
    Fails,
    Panics,
    Never,
}

impl ApplicationListener for Running {
    fn started(&self, app: &App) {
        self.heard.push(format!("{} started {:?}", self.name, app.mode()));
    }

    fn stopping<'a>(&'a self, _app: &'a App) -> BoxFuture<'a, Result<()>> {
        self.heard.push(format!("{} stopping", self.name));
        Box::pin(async move {
            match self.stop {
                Stop::Done => Ok(()),
                Stop::Fails => Err(bails::Error::new(
                    bails::ErrorKind::Internal,
                    "the pool would not close",
                )),
                Stop::Panics => panic!("a listener's bug"),
                Stop::Never => std::future::pending().await,
            }
        })
    }
}

fn running(name: &'static str, heard: &Heard, stop: Stop) -> Running {
    Running {
        name,
        heard: heard.clone(),
        stop,
    }
}

#[tokio::test]
async fn the_application_listeners_hear_the_start_and_the_stop_once_whatever_the_others_do() {
    let heard = Heard::default();
    let app = builder()
        .application_listener(running("a", &heard, Stop::Fails))
        .application_listener(running("b", &heard, Stop::Panics))
        .application_listener(running("c", &heard, Stop::Done))
        .build();
    assert_eq!(
        heard.take(),
        [
            "a started Development",
            "b started Development",
            "c started Development"
        ]
    );

    app.stop().await;
    assert_eq!(heard.take(), ["a stopping", "b stopping", "c stopping"]);
    app.stop().await;
    assert_eq!(heard.take(), Vec::<String>::new(), "stopped once");
}

#[tokio::test]
async fn a_listener_that_does_not_stop_in_time_is_left() {
    let heard = Heard::default();
    let app = builder()
        .stop_timeout(Duration::from_millis(50))
        .application_listener(running("a", &heard, Stop::Never))
        .application_listener(running("b", &heard, Stop::Done))
        .build();
    app.set_timer(Timer::new(|duration| Box::pin(tokio::time::sleep(duration))));
    heard.take();

    tokio::time::timeout(Duration::from_secs(5), app.stop())
        .await
        .expect("the stop does not hang");
    assert_eq!(heard.take(), ["a stopping", "b stopping"]);
}

#[tokio::test]
async fn the_sweep_runs_with_a_timer_until_the_application_stops() {
    let heard = Heard::default();
    assert!(builder().build().sweeping().is_none(), "no session listeners, no sweep");
    let app = heard_by(
        builder()
            .session_idle_timeout(Duration::from_secs(1))
            .session_sweep(Duration::from_millis(50)),
        &heard,
    );
    assert!(app.sweeping().is_none(), "no timer yet");
    app.set_timer(Timer::new(|duration| Box::pin(tokio::time::sleep(duration))));
    let sweeping = tokio::spawn(app.sweeping().expect("the sweep"));
    assert!(app.sweeping().is_none(), "given once");

    let mut tester = Tester::new(app.clone());
    tester.start::<HomePage>(()).await;
    tester.click("visit").await;
    let session = key(&mut tester).await;
    heard.take();
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert_eq!(
        heard.take(),
        [
            format!("a ended Expired {session} - - -"),
            format!("b ended Expired {session} - - -"),
        ]
    );

    app.stop().await;
    tokio::time::timeout(Duration::from_secs(5), sweeping)
        .await
        .expect("the sweep ends as the application stops")
        .unwrap();
}

// The formats of the records (#233).

/// Two servers of one application that share `store` and its secret, which write the formats `formats`.
fn servers(store: &Arc<MemorySessionStore>, formats: [u8; 2]) -> [Tester; 2] {
    formats.map(|format| {
        Tester::new(
            builder()
                .session_store(Arc::clone(store))
                .secret([3; 32])
                .session_format(format)
                .build(),
        )
    })
}

#[tokio::test]
async fn servers_that_share_a_store_read_the_sessions_each_writes_and_one_pinned_writes_the_older_format() {
    let store = Arc::new(MemorySessionStore::new());
    let [mut pinned, mut newest] = servers(&store, [1, SESSION_FORMAT]);

    pinned.start::<HomePage>(()).await;
    pinned.click("visit").await.assert_text("visits", "1");
    let id = pinned.session_id().unwrap();
    assert_eq!(
        store.load(&id, None).await.unwrap().unwrap()[0],
        1,
        "the pinned server writes format 1"
    );

    // The same browser, sent to the other server: it reads format 1, and writes the record again in the newest.
    newest.set_cookie(SESSION_COOKIE, pinned.cookie(SESSION_COOKIE).unwrap());
    newest.start::<HomePage>(()).await.assert_text("visits", "1");
    assert_eq!(newest.session_id().unwrap(), id);
    assert_eq!(
        store.load(&id, None).await.unwrap().unwrap()[0],
        SESSION_FORMAT,
        "though nothing changed"
    );
    newest.click("visit").await.assert_text("visits", "2");

    // The pinned server reads every format it knows, and writes its own again only when the session changes.
    pinned.start::<HomePage>(()).await.assert_text("visits", "2");
    assert_eq!(store.load(&id, None).await.unwrap().unwrap()[0], SESSION_FORMAT);
    pinned.click("visit").await.assert_text("visits", "3");
    assert_eq!(store.load(&id, None).await.unwrap().unwrap()[0], 1);
    assert_eq!(pinned.session_id().unwrap(), id, "the same session all along");
}

#[tokio::test]
async fn a_session_of_a_newer_format_is_left_alone_and_the_request_gets_a_new_one() {
    let heard = Heard::default();
    let store = Arc::new(MemorySessionStore::new());
    let app = heard_by(builder().session_store(Arc::clone(&store)), &heard);
    let mut tester = Tester::new(app.clone());
    tester.start::<HomePage>(()).await;
    tester.click("visit").await;
    let id = tester.session_id().unwrap();
    let cookie = tester.cookie(SESSION_COOKIE).unwrap().to_owned();
    // As a server of a newer version writes it.
    let newer = Bytes::from_static(&[SESSION_FORMAT + 1, 0xff, 0xff]);
    store.save(&id, newer.clone(), Duration::from_secs(60)).await.unwrap();
    heard.take();

    tester.start::<HomePage>(()).await.assert_text("visits", "0");
    assert_ne!(tester.session_id().unwrap(), id, "a new session");
    tester.click("visit").await.assert_text("visits", "1");
    tester.click("login").await.assert_text("user", "ana");
    assert_eq!(
        store.load(&id, None).await.unwrap(),
        Some(newer.clone()),
        "left as it was"
    );
    assert!(
        heard.take().iter().all(|told| !told.contains("ended")),
        "nobody hears it ended"
    );

    // The browser that brings its cookie again, as to a server of the newer version, finds it there still.
    let mut back = Tester::new(app);
    back.set_cookie(SESSION_COOKIE, &cookie);
    back.start::<HomePage>(()).await.assert_text("visits", "0");
    assert_eq!(store.load(&id, None).await.unwrap(), Some(newer));
    assert_eq!(
        back.app().sweep_sessions().await.unwrap(),
        0,
        "nor is it taken as expired"
    );
}

#[test]
#[should_panic(expected = "Bails writes the session formats 1 to")]
fn a_session_format_bails_does_not_know_is_refused() {
    let _ = App::builder().session_format(SESSION_FORMAT + 1).build();
}

#[test]
#[should_panic(expected = "Bails writes the session formats 1 to")]
fn session_format_0_is_refused() {
    let _ = App::builder().session_format(0).build();
}

#[test]
#[should_panic(expected = "Bails writes the page state formats 1 to")]
fn a_page_state_format_bails_does_not_know_is_refused() {
    let _ = App::builder()
        .page_state_format(bails::state::PAGE_STATE_FORMAT + 1)
        .build();
}

#[test]
#[should_panic(expected = "Bails spends the spent mark formats 1 to")]
fn a_spent_mark_format_bails_does_not_know_is_refused() {
    let _ = App::builder()
        .spent_mark_format(bails::state::SPENT_MARK_FORMAT + 1)
        .build();
}

#[test]
#[should_panic(expected = "Bails spends the spent mark formats 1 to")]
fn spent_mark_format_0_is_refused() {
    let _ = App::builder().spent_mark_format(0).build();
}
