//! An application ends the session of another by its key (#1876), as an administrator does, and reads a session's key in
//! the access rule and from the current request.

use std::sync::{Arc, Mutex};

use bails::access::{Access, AccessContext, AccessRule};
use bails::lifecycle::{ConnectionEnd, ConnectionListener, PageConnection, SessionEnd, SessionEvent, SessionListener};
use bails::push::{MemoryPushBus, TopicOf};
use bails::{
    App, AppBuilder, BoxFuture, Component, ComponentExt, Container, ErrorKind, EventContext, Link, MemorySessionStore,
    Mode, Page, PageContext, Result, SealedSessionStore, SealingKey, SessionEndGuard, SessionKey, current, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const CHAT: TopicOf<()> = TopicOf::new("chat");

#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

#[template("templates/connections.html")]
struct RoomView;

struct RoomPage;

/// The keys the pages' `init` read, and the one an administrator's link ends.
#[derive(Clone, Default)]
struct Keys(Arc<Mutex<Vec<SessionKey>>>);

impl Keys {
    fn last(&self) -> SessionKey {
        self.0.lock().unwrap().last().cloned().expect("a page was opened")
    }
}

/// Ends the session that opened a page first, and checks the key the request gives.
fn sign_out<'a>(_: &'a mut bool, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
    Box::pin(async move {
        let request = current::request().expect("a handler's request");
        let own = request.session_key().expect("no guard lives");
        assert!(own.is_some());
        {
            let _visit = cx.session::<Visit>().expect("the session");
            let error = request.session_key().expect_err("a guard lives");
            assert_eq!(error.kind(), ErrorKind::Internal);
        }
        let first = cx.extension::<Keys>().expect("the keys").0.lock().unwrap()[0].clone();
        assert_ne!(Some(&first), own.as_ref());
        let ended = request.app().end_session(&first).await;
        assert!(ended.expect("the store finds it"));
    })
}

impl Page for RoomPage {
    type Params = ();
    type State = bool;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<bool> {
        let key = cx.session_key().expect("a page's session");
        cx.extension::<Keys>().expect("the keys").0.lock().unwrap().push(key);
        Ok(false)
    }

    fn build(_state: &bool) -> Box<dyn Component<bool>> {
        Box::new(RoomView {
            chat: Container::empty().subscribe_to(CHAT),
            typing: Container::empty(),
            write: Link::new_async(sign_out),
            login: Link::new(|_: &mut bool, cx| {
                cx.session::<Visit>().expect("the session").user = Some("ana".into());
            }),
            logout: Link::new(|_: &mut bool, cx| cx.end_session()),
        })
    }
}

#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<String>>>);

impl Heard {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

impl SessionListener for Heard {
    fn ended(&self, session: &SessionEvent<'_>, end: SessionEnd) {
        self.0
            .lock()
            .unwrap()
            .push(format!("session {} {end:?}", session.key()));
    }
}

impl ConnectionListener for Heard {
    fn ended(&self, _page: &PageConnection, end: ConnectionEnd) {
        self.0.lock().unwrap().push(format!("page {end:?}"));
    }
}

fn builder(keys: &Keys) -> AppBuilder {
    App::builder()
        .mount::<RoomPage>("/room")
        .mode(Mode::Development)
        .session::<Visit>()
        .extension(keys.clone())
}

/// A browser signed in on its page, with its connection open.
async fn signed_in(app: &App) -> Tester {
    let mut tester = Tester::new(app.clone());
    tester.start::<RoomPage>(()).await;
    tester.click("login").await;
    tester.connect().await;
    tester
}

async fn user(tester: &Tester) -> Option<String> {
    tester.session::<Visit>().await.user
}

#[tokio::test]
async fn an_administrator_s_handler_ends_another_s_session_and_its_pages_on_every_server() {
    let (keys, heard) = (Keys::default(), Heard::default());
    let sessions = Arc::new(MemorySessionStore::new());
    let bus = Arc::new(MemoryPushBus::new());
    let server = || {
        builder(&keys)
            .secret([5; 32])
            .session_store(Arc::clone(&sessions))
            .push_bus(Arc::clone(&bus))
            .session_listener(heard.clone())
            .connection_listener(heard.clone())
            .build()
    };
    let (one, two) = (server(), server());
    let mut ana = signed_in(&one).await;
    let key = keys.last();
    let mut admin = signed_in(&two).await;

    admin.click("write").await;

    assert_eq!(
        heard.take(),
        [format!("session {key} Revoked"), "page SessionEnded".to_owned()]
    );
    ana.receive().await;
    let push = ana.pushed().cloned().expect("a push");
    assert!(push.end && push.answer.reload, "{push:?}");
    assert!(!ana.is_connected());
    assert_eq!(user(&ana).await, None);
    assert_eq!(user(&admin).await.as_deref(), Some("ana"), "the others stay");

    assert!(!one.end_session(&key).await.unwrap(), "it ended already");
}

#[tokio::test]
async fn a_session_that_a_login_renewed_or_a_logout_ended_is_not_found_by_its_old_key() {
    let keys = Keys::default();
    let app = builder(&keys).build();
    let mut ana = signed_in(&app).await;
    let key = keys.last();
    ana.click("logout").await;
    assert!(!app.end_session(&key).await.unwrap());
}

#[tokio::test]
async fn with_a_session_guard_the_pages_go_to_its_page() {
    let keys = Keys::default();
    let app = builder(&keys)
        .session_guard(SessionEndGuard::new("/room?ended"))
        .build();
    let mut ana = signed_in(&app).await;
    let first = app.pusher().connections(CHAT);
    assert!(app.end_session(first[0].session_key()).await.unwrap());
    ana.receive().await;
    let push = ana.pushed().expect("a push");
    assert_eq!(push.answer.redirect.as_deref(), Some("/room?ended"));
    assert!(push.session_end);
    assert_eq!(ana.url(), "/room?ended");
}

#[tokio::test]
async fn a_store_in_the_browser_cannot_end_a_session() {
    let keys = Keys::default();
    let store = SealedSessionStore::signed(vec![SealingKey::generate(1)]);
    let app = builder(&keys).session_store(store).build();
    signed_in(&app).await;
    let error = app.end_session(&keys.last()).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Internal);
    assert!(error.message().contains("cannot find a session by its key"), "{error}");
}

/// Refuses the sessions of a list, by their keys.
#[derive(Clone, Default)]
struct Banned(Arc<Mutex<Vec<SessionKey>>>);

impl AccessRule for Banned {
    type Need = ();

    fn page(&self, cx: &AccessContext<'_>) -> Access {
        {
            let _visit = cx.session::<Visit>().expect("the session");
            assert!(cx.session_key().is_err(), "a view lives");
        }
        match cx.session_key() {
            Ok(Some(key)) if !self.0.lock().unwrap().contains(&key) => Access::Allow,
            _ => Access::Deny,
        }
    }
}

#[tokio::test]
async fn the_access_rule_knows_the_session_by_its_key() {
    let (keys, banned) = (Keys::default(), Banned::default());
    let app = builder(&keys).access_rule(banned.clone()).build();
    let mut ana = signed_in(&app).await;
    ana.get("/room").await.assert_status(http::StatusCode::OK);
    banned.0.lock().unwrap().push(keys.last());
    ana.get("/room").await.assert_status(http::StatusCode::FORBIDDEN);
}
