//! A session closed while another of its requests is still answered stays closed (#1660), whatever that request did to
//! it, on the server that closed it or on another that shares the store; and the logins that renew it go on.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::lifecycle::{SessionEnd, SessionEvent, SessionListener};
use bails::session::{Replaced, SESSION_DATA_COOKIE, SESSION_PATH, SIGN_IN_COOKIE};
use bails::state::SESSION_COOKIE;
use bails::{
    Answer, App, AppBuilder, Body, BoxFuture, Component, Container, Link, MemorySessionStore, Mode, Page, PageContext,
    Resource, ResourceContext, Result, SealedSessionStore, SealingKey, SessionId, SessionKey, SessionRenewal,
    SessionStore, SignInStore, SignedIn, TokenHash, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::Request;
use http::header::{COOKIE, HOST, ORIGIN, SET_COOKIE};
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;
use tower_service::Service;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
    visits: u32,
}

/// Holds the slow requests: each says it came, and waits until it may go on.
#[derive(Clone)]
struct Gate {
    came: Arc<Semaphore>,
    goes: Arc<Semaphore>,
}

impl Gate {
    fn new() -> Self {
        Self {
            came: Arc::new(Semaphore::new(0)),
            goes: Arc::new(Semaphore::new(0)),
        }
    }

    async fn hold(&self) {
        self.came.add_permits(1);
        self.goes.acquire().await.unwrap().forget();
    }

    /// Runs `meanwhile` while `requests` slow requests are held, then lets them go.
    async fn during<T>(&self, requests: u32, meanwhile: impl Future<Output = T>) -> T {
        self.came.acquire_many(requests).await.unwrap().forget();
        let done = meanwhile.await;
        self.goes.add_permits(requests as usize);
        done
    }
}

/// What a slow request does with the session it found, once it goes on.
#[derive(Serialize, Deserialize)]
struct Doing {
    what: String,
}

struct Slow;

impl Resource for Slow {
    type Params = Doing;

    async fn respond(doing: Doing, cx: &ResourceContext<'_>) -> Result<Answer> {
        let found = cx.session::<Visit>()?.user.clone();
        let gate = bails::current::extension::<Gate>().expect("the gate");
        gate.hold().await;
        match doing.what.as_str() {
            "visit" => cx.session::<Visit>()?.visits += 1,
            "renew" => cx.renew_session()?,
            "login" => {
                cx.renew_session_for("ana")?;
                cx.session::<Visit>()?.user = Some("ana".into());
            }
            "stay" => {
                cx.renew_session_for("ana")?;
                cx.stay_signed_in("ana")?;
            }
            "logout" => cx.end_session()?,
            other => panic!("a slow request does not {other}"),
        }
        Ok(Answer::text(found.unwrap_or_else(|| "nobody".into())))
    }
}

struct Login;

impl Resource for Login {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        cx.renew_session()?;
        cx.session::<Visit>()?.user = Some("ana".into());
        Ok(Answer::text("in"))
    }
}

struct Logout;

impl Resource for Logout {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        cx.end_session()?;
        Ok(Answer::text("out"))
    }
}

/// Keeps a visit, signed in or not.
struct Look;

impl Resource for Look {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let mut visit = cx.session::<Visit>()?;
        visit.visits += 1;
        Ok(Answer::text(visit.user.clone().unwrap_or_else(|| "nobody".into())))
    }
}

struct Who;

impl Resource for Who {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::text(
            cx.session::<Visit>()?.user.clone().unwrap_or_else(|| "nobody".into()),
        ))
    }
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<DeskPage>("/desk")
        .mount_resource::<Slow>("/slow/{what}")
        .mount_resource::<Login>("/login")
        .mount_resource::<Logout>("/logout")
        .mount_resource::<Look>("/look")
        .mount_resource::<Who>("/who")
        .mode(Mode::Development)
        .secret([7; 32])
        .session::<Visit>()
}

#[template("templates/session_end.html")]
struct DeskView;

/// A page, whose visit gives the browser its session's id: a resource starts no session.
struct DeskPage;

impl Page for DeskPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(DeskView {
            news: Container::empty(),
            login: Link::new(|_: &mut (), cx| cx.renew_session()),
            logout: Link::new(|_: &mut (), cx| cx.end_session()),
        })
    }
}

/// A browser on `app`, whose requests carry `gate`.
fn on(app: &App, gate: &Gate) -> Tester {
    Tester::new(app.clone()).with_extension(gate.clone())
}

/// A browser on `app` that visited the page, and keeps nothing yet.
async fn browser(app: &App, gate: &Gate) -> Tester {
    let mut tester = on(app, gate);
    tester.start::<DeskPage>(()).await;
    tester
}

/// Another tab of the browser of `tester`, on `app`: a server of its own, or the same.
fn tab(tester: &Tester, app: &App, gate: &Gate) -> Tester {
    let mut tab = on(app, gate);
    for name in [SESSION_COOKIE, SESSION_DATA_COOKIE, SIGN_IN_COOKIE] {
        if let Some(value) = tester.cookie(name) {
            tab.set_cookie(name, value);
        }
    }
    tab
}

async fn who(tester: &mut Tester) -> String {
    tester.fetch_url("/who").await.text().to_owned()
}

/// Two servers that share a store.
fn servers(store: &Arc<MemorySessionStore>) -> [App; 2] {
    [(); 2].map(|()| builder().session_store(Arc::clone(store)).build())
}

#[tokio::test]
async fn a_logout_ends_the_session_though_a_request_that_found_it_ends_later() {
    for what in ["visit", "renew", "login", "logout"] {
        let store = Arc::new(MemorySessionStore::new());
        let [here, there] = servers(&store);
        for other in [&here, &there] {
            let gate = Gate::new();
            let mut ana = browser(&here, &gate).await;
            ana.fetch_url("/login").await;
            let mut slow = tab(&ana, other, &gate);
            let stolen = tab(&ana, &here, &gate);

            let path = format!("/slow/{what}");
            let (answer, _) = tokio::join!(slow.fetch_url(&path), gate.during(1, ana.fetch_url("/logout")));

            assert_eq!(answer.text(), "ana", "{what}: the request found the session");
            assert_eq!(store.len(), 0, "{what}: the store keeps a session after the logout");
            let mut stolen = tab(&stolen, &here, &gate);
            assert_eq!(who(&mut stolen).await, "nobody", "{what}: the old cookie");
            assert_eq!(who(&mut slow).await, "nobody", "{what}: the late answer's cookie");
        }
    }
}

#[tokio::test]
async fn a_late_answer_leaves_the_browser_the_cookie_of_the_logout() {
    for what in ["visit", "renew", "login"] {
        let gate = Gate::new();
        let app = builder().build();
        let mut ana = browser(&app, &gate).await;
        ana.fetch_url("/login").await;
        let mut slow = tab(&ana, &app, &gate);
        let before = slow.cookie(SESSION_COOKIE).unwrap().to_owned();

        let path = format!("/slow/{what}");
        tokio::join!(slow.fetch_url(&path), gate.during(1, ana.fetch_url("/logout")));

        assert_eq!(
            slow.cookie(SESSION_COOKIE),
            Some(before.as_str()),
            "{what}: the late answer set a cookie of the session"
        );
    }
}

#[tokio::test]
async fn a_login_goes_on_whatever_ends_beside_it() {
    let store = Arc::new(MemorySessionStore::new());
    let [here, there] = servers(&store);
    // A request that changes the session ends after a login renewed it: the login's session lives, and only it.
    let gate = Gate::new();
    let mut ana = browser(&here, &gate).await;
    ana.fetch_url("/look").await;
    let mut slow = tab(&ana, &there, &gate);
    tokio::join!(slow.fetch_url("/slow/visit"), gate.during(1, ana.fetch_url("/login")));
    assert_eq!(who(&mut ana).await, "ana");
    assert_eq!(who(&mut slow).await, "nobody", "the old id finds nothing");
    assert_eq!(store.len(), 1);

    // A login that ends after others changed the session.
    let mut ana = browser(&here, &gate).await;
    ana.fetch_url("/look").await;
    let mut slow = tab(&ana, &there, &gate);
    tokio::join!(slow.fetch_url("/slow/login"), gate.during(1, ana.fetch_url("/look")));
    assert_eq!(who(&mut slow).await, "ana");
    assert_eq!(who(&mut ana).await, "nobody");

    // Two logins at once from one session: one of them renews it.
    let mut ana = browser(&here, &gate).await;
    ana.fetch_url("/look").await;
    let mut first = tab(&ana, &here, &gate);
    let mut second = tab(&ana, &there, &gate);
    tokio::join!(
        first.fetch_url("/slow/login"),
        second.fetch_url("/slow/login"),
        gate.during(2, async {})
    );
    let users = [who(&mut first).await, who(&mut second).await];
    assert_eq!(users.iter().filter(|user| *user == "ana").count(), 1, "{users:?}");

    // One of a visitor who kept nothing yet, beside a logout.
    let mut ana = browser(&here, &gate).await;
    ana.fetch_url("/who").await;
    let mut slow = tab(&ana, &there, &gate);
    tokio::join!(slow.fetch_url("/slow/login"), gate.during(1, ana.fetch_url("/logout")));
    assert_eq!(who(&mut slow).await, "ana");
}

/// The tokens of the sign-ins an application keeps.
#[derive(Clone, Default)]
struct Tokens(Arc<Mutex<HashSet<TokenHash>>>);

impl SignInStore for Tokens {
    type Session = Visit;

    fn keep<'a>(&'a self, token: &'a TokenHash, _user: &'a str, _ttl: Duration) -> BoxFuture<'a, Result<()>> {
        self.0.lock().unwrap().insert(*token);
        Box::pin(async { Ok(()) })
    }

    fn sign_in<'a>(
        &'a self,
        _token: &'a TokenHash,
        _next: &'a TokenHash,
        _ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<SignedIn<Visit>>>> {
        Box::pin(async { Ok(None) })
    }

    fn forget<'a>(&'a self, token: &'a TokenHash) -> BoxFuture<'a, Result<()>> {
        self.0.lock().unwrap().remove(token);
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test]
async fn a_renewal_that_comes_after_the_logout_keeps_no_sign_in_that_outlasts_the_session() {
    let tokens = Tokens::default();
    let gate = Gate::new();
    let app = builder()
        .sign_in_store(tokens.clone(), Duration::from_secs(3600))
        .build();
    let mut ana = browser(&app, &gate).await;
    ana.fetch_url("/login").await;
    let mut slow = tab(&ana, &app, &gate);

    tokio::join!(slow.fetch_url("/slow/stay"), gate.during(1, ana.fetch_url("/logout")));

    assert_eq!(slow.cookie(SIGN_IN_COOKIE), None);
    assert!(tokens.0.lock().unwrap().is_empty(), "a token was kept");

    // Beside nothing, it is kept.
    let mut ana = browser(&app, &gate).await;
    tokio::join!(ana.fetch_url("/slow/stay"), gate.during(1, async {}));
    assert!(ana.cookie(SIGN_IN_COOKIE).is_some());
    assert_eq!(tokens.0.lock().unwrap().len(), 1);
}

/// Counts what the listeners hear.
#[derive(Clone, Default)]
struct Heard(Arc<[AtomicUsize; 3]>);

impl Heard {
    fn counts(&self) -> [usize; 3] {
        [0, 1, 2].map(|n| self.0[n].load(Ordering::Relaxed))
    }
}

impl SessionListener for Heard {
    fn created(&self, _session: &SessionEvent<'_>) {
        self.0[0].fetch_add(1, Ordering::Relaxed);
    }

    fn renewed(&self, _session: &SessionEvent<'_>, _previous: &SessionKey) {
        self.0[1].fetch_add(1, Ordering::Relaxed);
    }

    fn ended(&self, _session: &SessionEvent<'_>, _end: SessionEnd) {
        self.0[2].fetch_add(1, Ordering::Relaxed);
    }
}

#[tokio::test]
async fn the_session_listeners_hear_nothing_of_what_a_late_request_did_to_a_closed_session() {
    let heard = Heard::default();
    let gate = Gate::new();
    let app = builder().session_listener(heard.clone()).build();
    for what in ["visit", "renew"] {
        let before = heard.counts();
        let mut ana = browser(&app, &gate).await;
        ana.fetch_url("/login").await;
        let mut slow = tab(&ana, &app, &gate);
        let path = format!("/slow/{what}");
        tokio::join!(slow.fetch_url(&path), gate.during(1, ana.fetch_url("/logout")));
        let after = heard.counts();
        assert_eq!(
            [0, 1, 2].map(|n| after[n] - before[n]),
            [1, 0, 1],
            "{what}: created, renewed, ended"
        );
    }
}

#[tokio::test]
async fn a_session_kept_in_the_browser_is_written_and_renewed_as_before() {
    let gate = Gate::new();
    let store = SealedSessionStore::encrypted(vec![SealingKey::new(1, [9; 32])]);
    let app = builder().session_store(store).build();
    let mut ana = browser(&app, &gate).await;
    ana.fetch_url("/look").await;
    ana.fetch_url("/login").await;
    ana.fetch_url("/look").await;
    assert_eq!(who(&mut ana).await, "ana");
    ana.fetch_url("/logout").await;
    assert_eq!(who(&mut ana).await, "nobody");
}

/// A store whose session is closed as soon as a request loaded it, once the test says so, as by a logout beside it.
#[derive(Default)]
struct ClosedOnceRead {
    store: MemorySessionStore,
    closes: AtomicBool,
}

impl SessionStore for ClosedOnceRead {
    fn save<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Option<String>>> {
        self.store.save(id, session, ttl)
    }

    fn replace<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Replaced>> {
        self.store.replace(id, session, ttl)
    }

    fn load<'a>(&'a self, id: &'a SessionId, carried: Option<&'a str>) -> BoxFuture<'a, Result<Option<Bytes>>> {
        Box::pin(async move {
            let loaded = self.store.load(id, carried).await?;
            if self.closes.load(Ordering::Relaxed) {
                self.store.take(id).await?;
            }
            Ok(loaded)
        })
    }

    fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        self.store.remove(id)
    }
}

#[tokio::test]
async fn neither_a_read_beside_the_application_nor_the_guards_keep_alive_brings_a_closed_session_back() {
    for keeps_alive in [false, true] {
        let store = Arc::new(ClosedOnceRead::default());
        let app = builder()
            .session_store(Arc::clone(&store))
            // A read renews a session a quarter of its timeout after it was written.
            .session_idle_timeout(Duration::from_secs(1))
            .session_end_page("/desk")
            .build();
        let mut ana = browser(&app, &Gate::new()).await;
        ana.fetch_url("/login").await;
        let cookie = format!("{SESSION_COOKIE}={}", ana.cookie(SESSION_COOKIE).unwrap());
        std::thread::sleep(Duration::from_millis(300));
        store.closes.store(true, Ordering::Relaxed);

        let request = Request::post(SESSION_PATH)
            .header(HOST, "bails.test")
            .header(ORIGIN, "http://bails.test")
            .header(COOKIE, &cookie)
            .body(Body::empty())
            .unwrap();
        if keeps_alive {
            let answer = app.clone().call(request).await.unwrap();
            assert!(!answer.headers().contains_key(SET_COOKIE));
            let body = answer.into_body().collect().await.unwrap().to_bytes();
            assert_eq!(
                body, r#"{"redirect":"/desk"}"#,
                "the page goes where an ended session's do"
            );
        } else {
            let read = app
                .read_session::<Visit>(request.headers(), SessionRenewal::Renew)
                .await;
            assert!(read.unwrap().is_none(), "it ended as it was read");
        }
        assert!(store.store.is_empty(), "keeps alive: {keeps_alive}");
    }
}
