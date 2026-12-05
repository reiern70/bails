//! Session data (#28): what a user's visit keeps across its pages, read and changed by pages and handlers, kept only
//! when there is something to keep and written only when it changed; a new id at login, nothing left at logout; its
//! timeouts; the session sealed into a cookie that cannot be changed; and the language the user chose (#11).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bails::session::{Forgotten, HOST_SESSION_DATA_COOKIE, SESSION_DATA_COOKIE};
use bails::state::{HOST_SESSION_COOKIE, SESSION_COOKIE};
use bails::{
    Answer, App, AppBuilder, BoxFuture, Component, DataPage, Label, Language, Link, Loaded, MemorySessionStore, Mode,
    PageContext, Resource, ResourceContext, Result, SealedSessionStore, SealingKey, SessionId, SessionStore, Texts,
    template,
};
use bails_test::{StatusCode, Tester};
use bytes::Bytes;
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};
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
            visits: Label::new(|page: &View| page.data().visits),
            language: Label::new(|page: &View| page.data().language.clone()),
            said: Label::new(|page: &View| page.said.clone()),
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
            key: KeyLabel,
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
