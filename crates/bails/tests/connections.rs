//! The application hears the pages' connections for pushes open and end, over server-sent events and WebSockets, once
//! for each page while a break is within its grace period, and asks who is connected (#1596).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use bails::access::{Access, AccessContext, AccessRule, Requested};
use bails::lifecycle::{ConnectionEnd, ConnectionListener, PageConnection};
use bails::push::{Audience, MemoryPushBus, Push, Pusher, Timer, Topic, TopicOf};
use bails::state::SESSION_COOKIE;
use bails::{
    App, AppBuilder, Component, ComponentExt, Container, Link, MemorySessionStore, Mode, Page, PageContext, Result,
    SessionStore, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};
use serde_json::json;

const CHAT: TopicOf<()> = TopicOf::new("chat");
const TYPING: TopicOf<()> = TopicOf::new("typing");

#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

#[template("templates/connections.html")]
struct RoomView;

struct RoomPage;

impl Page for RoomPage {
    type Params = ();
    type State = bool;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<bool> {
        Ok(false)
    }

    fn build(_writing: &bool) -> Box<dyn Component<bool>> {
        Box::new(RoomView {
            chat: Container::empty().subscribe_to(CHAT),
            typing: Container::empty()
                .subscribe_to(TYPING)
                .visible_when(|writing: &bool| *writing),
            write: Link::new(|writing: &mut bool, _cx| *writing = true),
            login: Link::new(|_: &mut bool, cx| {
                cx.session::<Visit>().expect("the session").user = Some("ana".into());
            }),
            logout: Link::new(|_: &mut bool, cx| cx.end_session()),
        })
    }
}

/// What the listener heard, in order.
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<String>>>);

impl Heard {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }

    fn add(&self, line: String) {
        self.0.lock().unwrap().push(line);
    }
}

fn names(topics: &[Topic]) -> String {
    topics.iter().map(Topic::as_str).collect::<Vec<_>>().join(",")
}

impl ConnectionListener for Heard {
    fn opened(&self, page: &PageConnection) {
        assert!(page.is::<RoomPage>());
        assert!(page.page().ends_with("RoomPage"));
        let by = if page.over_socket() { "socket" } else { "events" };
        self.add(format!("opened {} {} {by}", page.route(), names(page.topics())));
    }

    fn topics_changed(&self, page: &PageConnection, previous: &[Topic]) {
        self.add(format!("topics {} to {}", names(previous), names(page.topics())));
    }

    fn ended(&self, _page: &PageConnection, end: ConnectionEnd) {
        self.add(format!("ended {end:?}"));
    }
}

/// Refuses the pages' connections once it is closed.
#[derive(Clone, Default)]
struct Gate(Arc<AtomicBool>);

impl AccessRule for Gate {
    type Need = ();

    fn page(&self, cx: &AccessContext<'_>) -> Access {
        if cx.requested() == Requested::Push && self.0.load(Ordering::Relaxed) {
            Access::Deny
        } else {
            Access::Allow
        }
    }
}

fn builder(heard: &Heard) -> AppBuilder {
    App::builder()
        .mount::<RoomPage>("/room")
        .mode(Mode::Development)
        .session::<Visit>()
        .connection_listener(heard.clone())
}

fn timer() -> Timer {
    Timer::new(|duration| Box::pin(tokio::time::sleep(duration)))
}

async fn opened(app: &App) -> Tester {
    let mut tester = Tester::new(app.clone());
    tester.start::<RoomPage>(()).await;
    tester
}

/// Another tab of `tester`'s browser.
async fn tab(app: &App, tester: &Tester) -> Tester {
    let mut tab = Tester::new(app.clone());
    tab.set_cookie(SESSION_COOKIE, tester.cookie(SESSION_COOKIE).unwrap());
    tab.start::<RoomPage>(()).await;
    tab
}

const OPENED: &str = "opened /room chat events";

#[tokio::test(start_paused = true)]
async fn a_page_is_told_gone_only_once_it_did_not_come_back_within_the_grace_period() {
    let heard = Heard::default();
    let app = builder(&heard).push_grace(Duration::from_secs(10)).build();
    assert!(app.sweeping().is_none(), "no timer yet");
    app.set_timer(timer());
    let sweeping = tokio::spawn(app.sweeping().expect("the listeners need it"));

    let mut ana = opened(&app).await;
    assert_eq!(
        heard.take(),
        Vec::<String>::new(),
        "a page without a connection is not heard"
    );
    ana.connect().await;
    assert_eq!(heard.take(), [OPENED]);

    // It breaks and comes back, twice.
    for _ in 0..2 {
        ana.disconnect();
        tokio::time::sleep(Duration::from_secs(9)).await;
        ana.connect().await;
        tokio::time::sleep(Duration::from_secs(9)).await;
        assert_eq!(heard.take(), Vec::<String>::new());
    }

    ana.disconnect();
    tokio::time::sleep(Duration::from_secs(9)).await;
    assert_eq!(heard.take(), Vec::<String>::new());
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(heard.take(), ["ended Left"]);

    // One that comes back later is opened anew.
    ana.connect().await;
    assert_eq!(heard.take(), [OPENED]);

    app.stop().await;
    assert_eq!(heard.take(), ["ended Stopped"]);
    sweeping.await.unwrap();
    drop(ana);
    assert_eq!(app.sweep_connections(), 0);
    assert_eq!(heard.take(), Vec::<String>::new(), "each ends once");
}

#[tokio::test(start_paused = true)]
async fn the_sweep_ends_with_the_application() {
    let app = builder(&Heard::default()).build();
    app.set_timer(timer());
    let sweeping = tokio::spawn(app.sweeping().unwrap());
    tokio::task::yield_now().await;
    drop(app);
    tokio::time::timeout(Duration::from_secs(1), sweeping)
        .await
        .expect("the sweep ends")
        .unwrap();
}

#[tokio::test]
async fn an_application_served_without_the_sweep_tells_of_the_pages_gone_itself() {
    let heard = Heard::default();
    let app = builder(&heard).push_grace(Duration::from_millis(1)).build();
    let mut ana = opened(&app).await;
    ana.connect().await;
    assert_eq!(app.sweep_connections(), 0);
    ana.disconnect();
    std::thread::sleep(Duration::from_millis(5));
    assert_eq!(app.sweep_connections(), 1);
    assert_eq!(heard.take(), [OPENED, "ended Left"]);
}

#[tokio::test]
async fn a_test_does_not_wait_for_the_grace_period_of_an_application_built_elsewhere() {
    let heard = Heard::default();
    let app = builder(&heard).build();
    let mut ana = opened(&app).await;
    let mut bea = opened(&app).await;
    ana.connect().await;
    bea.connect().await;
    ana.disconnect();
    assert_eq!(ana.app().sweep_connections_after(Duration::from_secs(14)), 0);
    assert_eq!(heard.take(), [OPENED, OPENED]);
    assert_eq!(ana.app().sweep_connections_after(Duration::from_secs(15)), 1);
    assert_eq!(heard.take(), ["ended Left"], "the one still connected stays");
    assert_eq!(app.pusher().connection_count(Audience::from(CHAT)), 1);
}

#[tokio::test]
async fn sockets_are_heard_alike_and_the_pusher_tells_who_is_connected() {
    let heard = Heard::default();
    let app = builder(&heard).websockets().push_grace(Duration::ZERO).build();
    let pusher = app.pusher();
    let chat = || Audience::from(CHAT);
    assert_eq!(pusher.connection_count(chat()), 0);

    let mut ana = opened(&app).await;
    ana.connect().await;
    let mut second = tab(&app, &ana).await;
    second.set_websocket(false).connect().await;
    let mut bea = opened(&app).await;
    bea.connect().await;
    assert_eq!(
        heard.take(),
        ["opened /room chat socket", OPENED, "opened /room chat socket"]
    );

    assert_eq!(pusher.connection_count(chat()), 3);
    assert_eq!(pusher.connection_count(TYPING), 0);
    let connected = pusher.connections(chat());
    let sockets: Vec<bool> = connected.iter().map(PageConnection::over_socket).collect();
    assert_eq!(sockets, [true, false, true]);
    assert_eq!(connected[0].session_key(), connected[1].session_key());
    assert_ne!(connected[0].session_key(), connected[2].session_key());
    assert_ne!(connected[0].page_key(), connected[1].page_key());
    assert_eq!(pusher.connection_count(connected[0].session_key().clone()), 2);
    assert_eq!(pusher.connection_count(connected[0].page_key().clone()), 1);

    ana.disconnect();
    assert_eq!(heard.take(), ["ended Left"], "at once without a grace period");
    assert_eq!(pusher.connection_count(chat()), 2);
}

#[tokio::test]
async fn a_page_that_connects_again_with_other_topics_tells_them() {
    let heard = Heard::default();
    let app = builder(&heard).build();
    let mut ana = opened(&app).await;
    ana.connect().await;
    ana.click("write").await;
    ana.connect().await;
    assert_eq!(heard.take(), [OPENED, "topics chat to chat,typing"]);
    assert_eq!(app.pusher().connection_count(TYPING), 1);
}

#[tokio::test]
async fn a_page_that_will_not_come_back_is_told_gone_at_once() {
    let heard = Heard::default();
    let app = builder(&heard).push_limits(1, 100).build();
    let mut ana = opened(&app).await;
    ana.connect().await;
    let mut second = tab(&app, &ana).await;
    second.connect().await;
    assert_eq!(heard.take(), [OPENED, "ended Limit", OPENED]);

    let end = Push {
        end: true,
        ..Push::new()
    };
    app.pusher().send(CHAT, end);
    assert_eq!(heard.take(), ["ended Pushed"]);
}

#[tokio::test(start_paused = true)]
async fn a_page_the_checks_end_is_told_gone_at_once_with_why() {
    let (heard, gate) = (Heard::default(), Gate::default());
    let sessions = Arc::new(MemorySessionStore::new());
    let app = builder(&heard)
        .access_rule(gate.clone())
        .session_store(Arc::clone(&sessions))
        .build();
    let connect = async || {
        let mut tester = Tester::new(app.clone()).with_extension(timer());
        tester.start::<RoomPage>(()).await;
        tester.click("login").await;
        tester.start::<RoomPage>(()).await;
        tester.connect().await;
        tester
    };

    let mut ana = connect().await;
    gate.0.store(true, Ordering::Relaxed);
    tokio::time::sleep(Duration::from_secs(31)).await;
    ana.is_connected();
    assert_eq!(heard.take(), [OPENED, "ended Refused"]);

    // Refused as it comes back.
    gate.0.store(false, Ordering::Relaxed);
    let mut bea = connect().await;
    let key = app.pusher().connections(CHAT)[0].session_key().clone();
    app.pusher().end_session(&key);
    assert_eq!(heard.take(), [OPENED], "the page opens it again");
    bea.connect().await;
    assert_eq!(heard.take(), Vec::<String>::new());

    let mut other = tab(&app, &bea).await;
    other.click("logout").await;
    assert_eq!(heard.take(), ["ended SessionEnded"]);

    // The check finds a session the store lost.
    let mut cy = connect().await;
    assert_eq!(heard.take(), [OPENED]);
    sessions.remove(&cy.session_id().unwrap()).await.unwrap();
    tokio::time::sleep(Duration::from_secs(31)).await;
    cy.is_connected();
    assert_eq!(heard.take(), ["ended SessionEnded"]);
}

/// Pushes to the chat as each page comes and goes, and panics.
struct Greeter(Arc<OnceLock<Pusher>>);

impl ConnectionListener for Greeter {
    fn opened(&self, page: &PageConnection) {
        let pusher = self.0.get().unwrap();
        assert_eq!(pusher.connection_count(page.page_key().clone()), 1);
        pusher.send(CHAT, Push::new().message(json!("came")));
        panic!("the greeter failed");
    }
}

#[tokio::test]
async fn a_listener_may_push_and_one_that_panics_stops_no_other() {
    let heard = Heard::default();
    let pusher = Arc::new(OnceLock::new());
    let app = App::builder()
        .mount::<RoomPage>("/room")
        .connection_listener(Greeter(Arc::clone(&pusher)))
        .connection_listener(heard.clone())
        .build();
    assert!(pusher.set(app.pusher()).is_ok());
    let mut ana = opened(&app).await;
    ana.connect().await;
    ana.receive().await;
    assert_eq!(ana.pushed().unwrap().messages, [json!("came")]);
    assert_eq!(heard.take(), [OPENED]);
}

#[tokio::test]
async fn each_server_tells_its_own_connections() {
    let (bus, sessions) = (Arc::new(MemoryPushBus::new()), Arc::new(MemorySessionStore::new()));
    let (one, two) = (Heard::default(), Heard::default());
    let server = |heard: &Heard| {
        builder(heard)
            .secret([7; 32])
            .push_bus(Arc::clone(&bus))
            .session_store(Arc::clone(&sessions))
            .build()
    };
    let (first, second) = (server(&one), server(&two));
    let mut ana = opened(&first).await;
    ana.connect().await;
    assert_eq!(one.take(), [OPENED]);
    assert_eq!(two.take(), Vec::<String>::new());
    assert_eq!(first.pusher().connection_count(CHAT), 1);
    assert_eq!(second.pusher().connection_count(CHAT), 0);
}
