//! The data the application's modules keep in the session, each in a type of its own (#1875).

use std::sync::{Arc, Mutex};

use bails::lifecycle::{SessionEvent, SessionListener};
use bails::{
    App, AppBuilder, Component, ErrorKind, EventContext, Link, MemorySessionStore, Mode, Page, PageContext, Result,
    SessionStore, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

/// The application's own.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Visit {
    clicks: u32,
}

/// A module's: who still owes a code.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Owed {
    user: Option<String>,
}

/// Another module's.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Basket {
    lines: Vec<u32>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Unknown;

#[template("templates/module_session.html")]
struct HomeView;

struct HomePage;

fn change(cx: &mut EventContext<'_>) -> Result<()> {
    cx.session::<Owed>()?.user = Some("ana".to_owned());
    cx.session::<Basket>()?.lines.push(7);
    cx.session::<Visit>()?.clicks += 1;
    let error = cx.session::<Unknown>().map(drop).expect_err("nobody keeps it");
    assert_eq!(error.kind(), ErrorKind::Internal);
    Ok(())
}

impl Page for HomePage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(HomeView {
            change: Link::new(|_: &mut (), cx| {
                if let Err(error) = change(cx) {
                    cx.fail(error);
                }
            }),
            pay: Link::new(|_: &mut (), cx| *cx.session::<Owed>().expect("the module's data") = Owed::default()),
            login: Link::new(|_: &mut (), cx| cx.renew_session()),
            logout: Link::new(|_: &mut (), cx| cx.end_session()),
        })
    }
}

fn app() -> AppBuilder {
    App::builder()
        .mode(Mode::Development)
        .secret([3; 32])
        .mount::<HomePage>("/")
        .module_session::<Owed>("two-factor")
        .session::<Visit>()
        .module_session::<Basket>("basket")
}

fn ana() -> Owed {
    Owed {
        user: Some("ana".to_owned()),
    }
}

#[tokio::test]
async fn each_module_keeps_its_own_data_until_the_session_ends() {
    let mut tester = Tester::new(app().build());
    tester.get("/").await;
    assert_eq!(tester.session::<Owed>().await, Owed::default());

    tester.click("change").await;
    tester.click("change").await;
    tester.click("login").await;
    assert_eq!(tester.session::<Visit>().await, Visit { clicks: 2 });
    assert_eq!(tester.session::<Owed>().await, ana());
    assert_eq!(tester.session::<Basket>().await.lines, [7, 7]);

    tester.click("pay").await;
    assert_eq!(tester.session::<Owed>().await, Owed::default());
    assert_eq!(tester.session::<Basket>().await.lines, [7, 7]);

    tester.click("logout").await;
    assert_eq!(tester.session::<Visit>().await, Visit::default());
    assert_eq!(tester.session::<Basket>().await, Basket::default());
}

#[tokio::test]
async fn an_application_without_data_of_its_own_has_its_modules() {
    let app = App::builder().module_session::<Owed>("two-factor").build();
    let mut tester = Tester::new(app);
    tester
        .change_session(|session| session.data::<Owed>().user = Some("ana".to_owned()))
        .await;
    assert_eq!(tester.session::<Owed>().await, ana());
}

#[tokio::test]
async fn a_server_without_a_module_leaves_its_data_and_one_pinned_to_an_older_format_drops_them() {
    let store = Arc::new(MemorySessionStore::new());
    let mut with = Tester::new(app().session_store(Arc::clone(&store)).build());
    with.get("/").await;
    with.click("change").await;

    let without = App::builder()
        .secret([3; 32])
        .mode(Mode::Development)
        .session::<Visit>()
        .session_store(Arc::clone(&store));
    let mut without = Tester::new(without.build());
    let cookie = bails::state::SESSION_COOKIE;
    without.set_cookie(cookie, with.cookie(cookie).unwrap());
    without
        .change_session(|session| session.data::<Visit>().clicks = 9)
        .await;
    assert_eq!(with.session::<Visit>().await, Visit { clicks: 9 });
    assert_eq!(with.session::<Owed>().await, ana());

    let mut pinned = Tester::new(app().session_format(6).session_store(Arc::clone(&store)).build());
    pinned.set_cookie(cookie, with.cookie(cookie).unwrap());
    pinned.get("/").await;
    pinned.click("change").await;
    assert_eq!(
        store.load(&with.session_id().unwrap(), None).await.unwrap().unwrap()[0],
        6
    );
    assert_eq!(with.session::<Visit>().await, Visit { clicks: 10 });
    assert_eq!(with.session::<Owed>().await, Owed::default());
}

#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<Option<Owed>>>>);

impl SessionListener for Heard {
    fn created(&self, session: &SessionEvent<'_>) {
        assert!(session.data::<Unknown>().is_none());
        self.0.lock().unwrap().push(session.data::<Owed>());
    }
}

#[tokio::test]
async fn a_session_listener_reads_a_module_s_data() {
    let heard = Heard::default();
    let mut tester = Tester::new(app().session_listener(heard.clone()).build());
    tester.get("/").await;
    tester.click("change").await;
    assert_eq!(*heard.0.lock().unwrap(), [Some(ana())]);
}

#[test]
fn the_same_module_added_twice_is_one() {
    let _ = app().module_session::<Owed>("two-factor").build();
}

#[test]
#[should_panic(expected = "two modules keep session data under the name `two-factor`")]
fn two_modules_of_one_name_are_refused() {
    let _ = app().module_session::<Unknown>("two-factor").build();
}

#[test]
#[should_panic(expected = "is the application's or another module's too")]
fn a_module_with_the_application_s_type_is_refused() {
    let _ = app().module_session::<Visit>("visits").build();
}
