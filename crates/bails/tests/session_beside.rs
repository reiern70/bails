//! The session read by the routes beside the application (#1392): the data of one that lives and nothing of any other,
//! and its idle timeout renewed only when the caller says so.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::lifecycle::{SessionEnd, SessionEvent, SessionListener};
use bails::session::SESSION_DATA_COOKIE;
use bails::state::SESSION_COOKIE;
use bails::{
    App, AppBuilder, Component, Container, ErrorKind, Link, Mode, Page, PageContext, Result, SealedSessionStore,
    SealingKey, SessionRenewal, template,
};
use bails_test::Tester;
use http::header::COOKIE;
use http::{HeaderMap, HeaderValue};
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

#[template("templates/session_end.html")]
struct DeskView;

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
            login: Link::new(|_: &mut (), cx| {
                cx.session::<Visit>().expect("the session").user = Some("ada".into());
            }),
            logout: Link::new(|_: &mut (), cx| cx.end_session()),
        })
    }
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<DeskPage>("/desk")
        .mode(Mode::Development)
        .secret([7; 32])
        .session::<Visit>()
}

/// The sessions kept in the browser.
fn sealed() -> SealedSessionStore {
    SealedSessionStore::encrypted(vec![SealingKey::new(1, [9; 32])])
}

async fn logged_in(app: &App) -> Tester {
    let mut tester = Tester::new(app.clone());
    tester.start::<DeskPage>(()).await;
    tester.click("login").await;
    tester
}

/// The headers of a request with the cookies `tester` keeps.
fn headers(tester: &Tester) -> HeaderMap {
    let cookies: Vec<String> = [SESSION_COOKIE, SESSION_DATA_COOKIE]
        .iter()
        .filter_map(|name| tester.cookie(name).map(|value| format!("{name}={value}")))
        .collect();
    with_cookie(&cookies.join("; "))
}

fn with_cookie(cookie: &str) -> HeaderMap {
    HeaderMap::from_iter([(COOKIE, HeaderValue::from_str(cookie).unwrap())])
}

/// The user of the session `headers` bring; `None` without a session.
async fn user(app: &App, headers: &HeaderMap, renewal: SessionRenewal) -> Option<String> {
    let read = app.read_session::<Visit>(headers, renewal).await.unwrap();
    read.map(|session| session.user.clone().expect("a session kept has its user"))
}

/// Sleeps on the test's thread, so the session's time passes.
fn wait(millis: u64) {
    std::thread::sleep(Duration::from_millis(millis));
}

#[tokio::test]
async fn a_session_that_lives_is_read_and_no_other() {
    for app in [builder().build(), builder().session_store(sealed()).build()] {
        let leave = SessionRenewal::Leave;
        assert_eq!(user(&app, &HeaderMap::new(), leave).await, None, "no cookie");
        let mut visitor = Tester::new(app.clone());
        visitor.start::<DeskPage>(()).await;
        assert_eq!(user(&app, &headers(&visitor), leave).await, None, "nothing kept");

        let mut ada = logged_in(&app).await;
        let kept = headers(&ada);
        assert_eq!(user(&app, &kept, leave).await.as_deref(), Some("ada"));

        let id = ada.cookie(SESSION_COOKIE).unwrap();
        let other = if id.starts_with('0') { "1" } else { "0" };
        let forged = with_cookie(&format!("{SESSION_COOKIE}={other}{}", &id[1..]));
        assert_eq!(user(&app, &forged, leave).await, None, "not signed by the application");
        let stranger = App::builder()
            .mode(Mode::Development)
            .secret([8; 32])
            .session::<Visit>()
            .build();
        assert_eq!(user(&stranger, &kept, leave).await, None, "another application's");

        ada.click("logout").await;
        assert_eq!(user(&app, &headers(&ada), leave).await, None, "logged out");
    }
}

#[tokio::test]
async fn a_changed_or_borrowed_data_cookie_is_no_session() {
    let app = builder().session_store(sealed()).build();
    let (ada, bea) = (logged_in(&app).await, logged_in(&app).await);
    let id = ada.cookie(SESSION_COOKIE).unwrap();
    for data in [bea.cookie(SESSION_DATA_COOKIE).unwrap(), "changed"] {
        let cookies = with_cookie(&format!("{SESSION_COOKIE}={id}; {SESSION_DATA_COOKIE}={data}"));
        assert_eq!(user(&app, &cookies, SessionRenewal::Renew).await, None, "{data}");
    }
}

#[tokio::test]
async fn only_a_read_that_renews_keeps_the_session_from_its_idle_timeout() {
    for (renewal, lives) in [(SessionRenewal::Leave, false), (SessionRenewal::Renew, true)] {
        let app = builder().session_idle_timeout(Duration::from_secs(2)).build();
        let cookies = headers(&logged_in(&app).await);
        wait(1_200);
        assert!(user(&app, &cookies, renewal).await.is_some(), "{renewal:?}");
        wait(1_200);
        assert_eq!(user(&app, &cookies, renewal).await.is_some(), lives, "{renewal:?}");
    }
}

#[tokio::test]
async fn a_read_that_renews_goes_no_further_than_the_absolute_timeout() {
    let app = builder()
        .session_idle_timeout(Duration::from_secs(2))
        .session_absolute_timeout(Duration::from_secs(2))
        .build();
    let cookies = headers(&logged_in(&app).await);
    wait(1_200);
    assert!(user(&app, &cookies, SessionRenewal::Renew).await.is_some());
    wait(1_200);
    assert_eq!(user(&app, &cookies, SessionRenewal::Renew).await, None);
}

#[tokio::test]
async fn a_session_kept_in_the_browser_is_renewed_by_the_cookie_the_answer_carries() {
    let app = builder()
        .session_store(sealed())
        .session_idle_timeout(Duration::from_secs(2))
        .build();
    let tester = logged_in(&app).await;
    let cookies = headers(&tester);
    let read = app
        .read_session::<Visit>(&cookies, SessionRenewal::Renew)
        .await
        .unwrap();
    assert!(read.unwrap().renewal_cookie().is_none(), "written just now");
    wait(1_200);
    let read = app
        .read_session::<Visit>(&cookies, SessionRenewal::Leave)
        .await
        .unwrap();
    assert!(read.unwrap().renewal_cookie().is_none(), "left as it is");
    let read = app
        .read_session::<Visit>(&cookies, SessionRenewal::Renew)
        .await
        .unwrap();
    let read = read.expect("the session lives");
    let cookie = read.renewal_cookie().expect("a cookie").to_str().unwrap();
    assert!(cookie.ends_with("; Path=/; Secure; HttpOnly; SameSite=Lax"), "{cookie}");
    let data = cookie.split(';').next().unwrap();
    let id = tester.cookie(SESSION_COOKIE).unwrap();
    let renewed = with_cookie(&format!("{SESSION_COOKIE}={id}; {data}"));

    wait(1_200);
    assert_eq!(user(&app, &cookies, SessionRenewal::Leave).await, None);
    let user = user(&app, &renewed, SessionRenewal::Leave).await;
    assert_eq!(user.as_deref(), Some("ada"));
}

/// How the sessions ended.
#[derive(Clone, Default)]
struct Ends(Arc<Mutex<Vec<SessionEnd>>>);

impl SessionListener for Ends {
    fn ended(&self, _session: &SessionEvent<'_>, end: SessionEnd) {
        self.0.lock().unwrap().push(end);
    }
}

#[tokio::test]
async fn an_expired_session_is_left_for_the_sweep_to_tell_of() {
    let ends = Ends::default();
    let app = builder()
        .session_idle_timeout(Duration::from_secs(1))
        .session_listener(ends.clone())
        .build();
    let cookies = headers(&logged_in(&app).await);
    wait(1_100);
    assert_eq!(user(&app, &cookies, SessionRenewal::Renew).await, None);
    assert!(ends.0.lock().unwrap().is_empty());
    assert_eq!(app.sweep_sessions().await.unwrap(), 1);
    assert_eq!(*ends.0.lock().unwrap(), [SessionEnd::Expired]);
}

#[tokio::test]
async fn another_type_than_the_applications_is_an_error() {
    let read = builder()
        .build()
        .read_session::<u32>(&HeaderMap::new(), SessionRenewal::Leave)
        .await;
    assert_eq!(read.unwrap_err().kind(), ErrorKind::Internal);
}
