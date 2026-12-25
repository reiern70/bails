//! Pages that take no events (#1381): they store no state, start no session, and let caches share their answer.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use bails::access::{Access, AccessContext};
use bails::lifecycle::{PageInfo, PageListener};
use bails::push::TopicOf;
use bails::{App, AppBuilder, Component, ComponentExt, Label, Link, Mode, Page, PageContext, Result};
use bails_test::Tester;
use http::StatusCode;
use http::header::{AUTHORIZATION, CACHE_CONTROL, HeaderValue, SET_COOKIE, VARY};
use serde::{Deserialize, Serialize};

const NEWS: TopicOf<()> = TopicOf::new("news");

const PUBLIC: &str = "public, max-age=60";

#[derive(Default, Serialize, Deserialize)]
struct Visit {
    seen: u32,
}

/// What an [`About`] does besides showing its text.
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
enum Does {
    #[default]
    Nothing,
    ReadsSession,
    AsksAccess,
    ChangesSession,
    KeepsKey,
    SetsCookie,
    Links,
    Subscribes,
}

#[derive(Default, Serialize, Deserialize)]
struct Asked {
    #[serde(default)]
    does: Does,
}

struct About;

impl Page for About {
    type Params = Asked;
    type State = Does;

    async fn init(params: Asked, cx: &PageContext<'_>) -> Result<Does> {
        cx.set_header(CACHE_CONTROL, HeaderValue::from_static(PUBLIC))?;
        match params.does {
            Does::ReadsSession => assert_eq!(cx.session::<Visit>()?.seen, 0),
            Does::ChangesSession => cx.session::<Visit>()?.seen += 1,
            Does::KeepsKey => assert!(cx.session_key().is_some()),
            Does::SetsCookie => cx.set_cookie(bails::cookie::Cookie::new("seen", "yes"))?,
            _ => {}
        }
        Ok(params.does)
    }

    fn build(does: &Does) -> Box<dyn Component<Does>> {
        match does {
            Does::Links => Box::new(Link::new(|_: &mut Does, _: &mut bails::EventContext<'_>| {})),
            Does::Subscribes => Box::new(Label::new(|_: &Does| "news".to_owned()).subscribe_to(NEWS)),
            _ => Box::new(Label::new(|_: &Does| "about us".to_owned())),
        }
    }

    fn access(params: Option<&Asked>, cx: &AccessContext<'_>) -> Access {
        if params.is_some_and(|params| params.does == Does::AsksAccess) {
            assert!(cx.session::<Visit>().is_ok());
        }
        Access::Allow
    }

    fn stateless() -> bool {
        true
    }
}

#[derive(Clone, Default)]
struct Saved(Arc<AtomicUsize>);

impl PageListener for Saved {
    fn saved(&self, _page: &PageInfo<'_>) {
        self.0.fetch_add(1, Relaxed);
    }
}

fn app(mode: Mode) -> (AppBuilder, Saved) {
    let saved = Saved::default();
    let app = App::builder()
        .mount::<About>("/about")
        .session::<Visit>()
        .page_listener(saved.clone())
        .mode(mode);
    (app, saved)
}

async fn visit(tester: &mut Tester, does: Does) {
    tester.start::<About>(Asked { does }).await;
}

#[tokio::test]
async fn a_visit_stores_no_state_and_writes_no_token_nor_cookie() {
    let (app, saved) = app(Mode::Development);
    let mut tester = Tester::new(app.build());

    visit(&mut tester, Does::Nothing).await;

    tester.assert_status(StatusCode::OK).assert_contains("about us");
    for name in ["bails-state", "bails-token", "bails-page"] {
        tester.assert_not_contains(&format!("name=\"{name}\""));
    }
    assert!(tester.take_set_cookies().is_empty());
    assert_eq!(tester.headers()[CACHE_CONTROL], PUBLIC);
    assert_eq!(tester.headers()[VARY], "accept-language, cookie");
    assert_eq!(saved.0.load(Relaxed), 0);
}

#[tokio::test]
async fn a_page_or_an_access_rule_that_reads_the_session_keeps_the_answer_private() {
    for does in [Does::ReadsSession, Does::AsksAccess] {
        let mut tester = Tester::new(app(Mode::Development).0.build());

        visit(&mut tester, does).await;

        tester.assert_status(StatusCode::OK);
        assert_eq!(tester.headers()[CACHE_CONTROL], "no-store");
        assert!(tester.headers().get(VARY).is_none());
        assert!(tester.take_set_cookies().is_empty());
    }
}

#[tokio::test]
async fn a_page_that_changes_the_session_or_sets_a_cookie_keeps_it_and_the_answer_private() {
    for does in [Does::ChangesSession, Does::KeepsKey, Does::SetsCookie] {
        let mut tester = Tester::new(app(Mode::Development).0.build());

        visit(&mut tester, does).await;

        assert_eq!(tester.headers()[CACHE_CONTROL], "no-store");
        assert_eq!(tester.take_set_cookies().len(), 1);
    }
}

#[tokio::test]
async fn a_browser_with_a_kept_session_or_credentials_gets_a_private_answer() {
    let mut tester = Tester::new(app(Mode::Development).0.build());
    visit(&mut tester, Does::ChangesSession).await;
    visit(&mut tester, Does::Nothing).await;
    assert_eq!(tester.headers()[CACHE_CONTROL], "no-store");

    let mut tester = Tester::new(app(Mode::Development).0.build());
    tester.set_header(AUTHORIZATION, "Basic YTpi");
    visit(&mut tester, Does::Nothing).await;
    assert_eq!(tester.headers()[CACHE_CONTROL], "no-store");
}

#[tokio::test]
async fn an_event_in_a_stateless_page_fails_in_development_naming_it() {
    for (does, says) in [(Does::Links, "event `click`"), (Does::Subscribes, "news")] {
        let (app, saved) = app(Mode::Development);
        let mut tester = Tester::new(app.build());

        visit(&mut tester, does).await;

        tester
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
            .assert_contains(says)
            .assert_contains("says it is stateless");
        assert_eq!(saved.0.load(Relaxed), 0);
    }
}

#[tokio::test]
async fn an_event_in_a_stateless_page_stores_it_in_production() {
    let (app, saved) = app(Mode::Production);
    let mut tester = Tester::new(app.secret([7; 32]).build());

    visit(&mut tester, Does::Links).await;

    tester
        .assert_status(StatusCode::OK)
        .assert_contains("name=\"bails-state\"");
    assert_eq!(tester.headers()[CACHE_CONTROL], "no-store");
    assert!(tester.headers().get(SET_COOKIE).is_some());
    assert_eq!(saved.0.load(Relaxed), 1);
}

#[tokio::test]
async fn an_error_s_page_is_never_shared() {
    let (app, _) = app(Mode::Development);
    let app = app.error_page::<About>(bails::ErrorKind::NotFound, Asked::default());
    let mut tester = Tester::new(app.build());

    tester.get("/nowhere").await;

    tester.assert_status(StatusCode::NOT_FOUND).assert_contains("about us");
    assert_eq!(tester.headers()[CACHE_CONTROL], "no-store");
}
