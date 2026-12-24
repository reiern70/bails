//! The session of the tester's browser, read and changed without a page (#1610).

use std::sync::{Arc, Mutex};

use bails::lifecycle::{SessionEnd, SessionEvent, SessionListener};
use bails::{
    App, AppBuilder, Component, DataPage, EventContext, Label, Language, Link, Loaded, Mode, PageContext, Result,
    SealedSessionStore, SessionKey, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[template("tests/templates/session.html")]
struct HomeView;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
    visits: u32,
}

type View = Loaded<(), Option<String>>;

struct HomePage;

impl DataPage for HomePage {
    type Params = ();
    type State = ();
    type Data = Option<String>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    async fn load(_state: &(), cx: &PageContext<'_>) -> Result<Option<String>> {
        Ok(cx.session::<Visit>()?.user.clone())
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(HomeView {
            user: Label::new(|page: &View| page.data().clone().unwrap_or_else(|| "nobody".into())),
            visit: Link::new(|_: &mut View, cx: &mut EventContext<'_>| {
                cx.session::<Visit>().expect("the session").visits += 1;
            }),
        })
    }
}

/// What the session listeners heard.
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<String>>>);

impl Heard {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }

    fn hear(&self, what: String) {
        self.0.lock().unwrap().push(what);
    }
}

impl SessionListener for Heard {
    fn created(&self, session: &SessionEvent<'_>) {
        let visit = session.data::<Visit>().unwrap_or_default();
        self.hear(format!("created {}", visit.user.unwrap_or_default()));
    }

    fn renewed(&self, session: &SessionEvent<'_>, previous: &SessionKey) {
        assert_ne!(session.key(), previous);
        self.hear("renewed".to_owned());
    }

    fn language_changed(&self, _session: &SessionEvent<'_>) {
        self.hear("language".to_owned());
    }

    fn ended(&self, _session: &SessionEvent<'_>, end: SessionEnd) {
        self.hear(format!("ended {end:?}"));
    }
}

fn app() -> AppBuilder {
    App::builder()
        .session::<Visit>()
        .mount::<HomePage>("/")
        .mode(Mode::Development)
}

async fn sign_in(tester: &mut Tester, user: &str) {
    tester
        .change_session(|session| {
            session.renew();
            session.data::<Visit>().user = Some(user.to_owned());
        })
        .await;
}

#[tokio::test]
async fn a_page_finds_the_user_a_test_signed_in_and_the_test_what_the_page_left() {
    let mut tester = Tester::new(app().build());
    assert_eq!(tester.session::<Visit>().await, Visit::default());
    assert!(tester.session_id().is_none(), "reading starts no session");

    sign_in(&mut tester, "ana").await;
    tester.start::<HomePage>(()).await.assert_text("user", "ana");
    let before = tester.session::<Visit>().await;
    tester.click("visit").await;
    let after = tester.session::<Visit>().await;
    assert_eq!(
        after,
        Visit {
            visits: 1,
            ..before.clone()
        }
    );
    assert_eq!(before.user.as_deref(), Some("ana"));
}

#[tokio::test]
async fn signing_in_renews_the_id_and_the_old_ones_pages_are_gone() {
    let mut tester = Tester::new(app().build());
    tester.start::<HomePage>(()).await.click("visit").await;
    let (old, url) = (tester.session_id().unwrap(), tester.url().to_owned());

    // A change alone keeps the id, and the page.
    let visits = tester
        .change_session(|session| {
            session.data::<Visit>().visits += 1;
            session.data::<Visit>().visits
        })
        .await;
    assert_eq!(visits, 2);
    assert_eq!(tester.session_id().as_ref(), Some(&old));
    tester.reload().await.assert_status(StatusCode::OK);

    sign_in(&mut tester, "ana").await;
    assert_ne!(tester.session_id().as_ref(), Some(&old));
    let visit = tester.session::<Visit>().await;
    assert_eq!((visit.user.as_deref(), visit.visits), (Some("ana"), 2));
    assert_eq!(tester.get(&url).await.status(), StatusCode::GONE);

    tester.change_session(|session| session.end()).await;
    assert_eq!(tester.session::<Visit>().await, Visit::default());
}

#[tokio::test]
async fn the_session_listeners_hear_it_as_in_a_request() {
    let heard = Heard::default();
    let mut tester = Tester::new(app().session_listener(heard.clone()).build());
    tester
        .change_session(|session| session.data::<Visit>().user = Some("ana".to_owned()))
        .await;
    assert_eq!(heard.take(), ["created ana"]);
    tester.change_session(|session| session.renew()).await;
    assert_eq!(heard.take(), ["renewed"]);
    let spanish = Language::parse("es").unwrap();
    tester
        .change_session(|session| session.set_language(Some(spanish.clone())))
        .await;
    assert_eq!(heard.take(), ["language"]);
    let kept = tester.change_session(|session| session.language()).await;
    assert_eq!(kept, Some(spanish));
    assert!(heard.take().is_empty(), "nothing changed");
    tester.change_session(|session| session.end()).await;
    assert_eq!(heard.take(), ["ended Logout"]);
}

#[tokio::test]
async fn a_session_kept_in_the_browser_is_read_and_changed_too() {
    for mode in [Mode::Development, Mode::Production] {
        let store = SealedSessionStore::encrypted(vec![bails::state::SealingKey::new(1, [7; 32])]);
        let mut tester = Tester::new(app().session_store(store).secret([9; 32]).mode(mode).build());
        sign_in(&mut tester, "ana").await;
        assert_eq!(tester.session::<Visit>().await.user.as_deref(), Some("ana"));
        tester.get("/").await.assert_contains("ana");
    }
}

#[tokio::test]
#[should_panic(expected = "cannot change the session")]
async fn keeping_a_user_signed_in_needs_a_store_for_it() {
    let mut tester = Tester::new(app().build());
    tester.change_session(|session| session.stay_signed_in("ana")).await;
}

#[tokio::test]
#[should_panic(expected = "cannot read the session")]
async fn a_session_of_another_type_fails_the_test() {
    Tester::new(app().build()).session::<u32>().await;
}
