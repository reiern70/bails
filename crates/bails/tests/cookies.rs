//! Cookies an application sets on its answers (#239): from an event's handler, by Ajax, without JavaScript, over the
//! socket and with a redirect; from a page's `init` and a resource; none from a request that fails; safe by default,
//! with a domain only one the application named, and never one of Bails' own.

use std::time::Duration;

use bails::cookie::{Cookie, SameSite};
use bails::push::TopicOf;
use bails::{
    Answer, App, AppBuilder, Component, ComponentExt, Container, ErrorKind, Handle, Label, Link, Mode, Page,
    PageContext, Resource, ResourceContext, Result, template,
};
use bails_test::{StatusCode, Tester};
use http::HeaderMap;
use http::header::SET_COOKIE;
use serde::{Deserialize, Serialize};

const PANEL: Handle = Handle::new();

const PREFS: TopicOf<()> = TopicOf::new("prefs");

#[template("templates/cookies.html")]
struct PrefsView;

#[derive(Default, Serialize, Deserialize)]
struct Prefs {
    /// The units the request brought in its cookie.
    units: Option<String>,
}

struct PrefsPage;

impl Page for PrefsPage {
    type Params = ();
    type State = Prefs;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Prefs> {
        cx.set_cookie(Cookie::new("seen", "1"))?;
        Ok(Prefs {
            units: cx.cookie("units").map(str::to_owned),
        })
    }

    fn build(_prefs: &Prefs) -> Box<dyn Component<Prefs>> {
        Box::new(PrefsView {
            panel: Container::new(prefs_view::Panel {
                units: Label::new(|prefs: &Prefs| prefs.units.clone().unwrap_or_else(|| "none".into())),
            })
            .on_topic(PREFS, |_: &mut Prefs, cx, ()| cx.add(&PANEL))
            .handle(PANEL),
            remember: Link::new(|prefs: &mut Prefs, cx| {
                cx.set_cookie(Cookie::new("units", "metric").max_age(Duration::from_secs(86_400)))
                    .expect("the cookie keeps the rules");
                prefs.units = cx.cookie("units").map(str::to_owned);
                cx.add(&PANEL);
            }),
            forget: Link::new(|_: &mut Prefs, cx| cx.remove_cookie("units").expect("a removal keeps the rules")),
            away: Link::new(|_: &mut Prefs, cx| {
                cx.set_cookie(Cookie::new("units", "imperial"))
                    .expect("the cookie keeps the rules");
                cx.redirect::<PrefsPage>(()).expect("the page is mounted");
            }),
            fail: Link::new(|_: &mut Prefs, cx| {
                cx.set_cookie(Cookie::new("units", "lost"))
                    .expect("the cookie keeps the rules");
                cx.fail(bails::Error::new(ErrorKind::BadRequest, "no"));
            }),
            shared: Link::new(|_: &mut Prefs, cx| {
                cx.set_cookie(
                    Cookie::new("units", "metric")
                        .domain("bails.test")
                        .same_site(SameSite::Strict),
                )
                .expect("the domain is the application's");
            }),
            elsewhere: Link::new(|_: &mut Prefs, cx| {
                let refused = cx.set_cookie(Cookie::new("units", "metric").domain("evil.test"));
                let error = refused.expect_err("the domain is not the application's");
                assert_eq!(error.kind(), ErrorKind::Internal);
                cx.fail(error);
            }),
            own: Link::new(|_: &mut Prefs, cx| {
                let refused = cx.set_cookie(Cookie::new("bails-session", "0123456789abcdef0123456789abcdef"));
                cx.fail(refused.expect_err("the name is Bails' own"));
            }),
        })
    }
}

/// A resource that keeps that it was asked in a cookie of its path.
struct Keep;

impl Resource for Keep {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        cx.set_cookie(Cookie::new("kept", "yes").path("/keep"))?;
        Ok(Answer::text("kept"))
    }
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<PrefsPage>("/prefs")
        .mount_resource::<Keep>("/keep")
        .mode(Mode::Development)
        .cookie_domain(".Bails.test")
}

/// The `Set-Cookie` headers of `headers` that set `name`.
fn set_cookies(headers: &HeaderMap, name: &str) -> Vec<String> {
    headers
        .get_all(SET_COOKIE)
        .iter()
        .map(|value| value.to_str().expect("ASCII").to_owned())
        .filter(|value| value.starts_with(&format!("{name}=")))
        .collect()
}

/// The `Set-Cookie` headers that set `name`, of the answers the tester got since it was last asked.
fn taken(tester: &mut Tester, name: &str) -> Vec<String> {
    tester
        .take_set_cookies()
        .into_iter()
        .filter(|value| value.starts_with(&format!("{name}=")))
        .collect()
}

#[tokio::test]
async fn a_page_sets_a_cookie_as_it_starts() {
    let mut tester = Tester::new(builder().build());
    tester.start::<PrefsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(
        set_cookies(tester.headers(), "seen"),
        ["seen=1; Path=/; Secure; HttpOnly; SameSite=Lax"]
    );
    assert_eq!(tester.cookie("seen"), Some("1"));
}

#[tokio::test]
async fn a_handler_sets_and_removes_a_cookie_by_ajax_and_reads_it_back() {
    let mut tester = Tester::new(builder().build());
    tester.start::<PrefsPage>(()).await;
    tester.assert_text("panel:units", "none");

    tester.click("remember").await;
    assert!(tester.ajax_answer().is_some());
    assert_eq!(
        taken(&mut tester, "units"),
        ["units=metric; Path=/; Max-Age=86400; Secure; HttpOnly; SameSite=Lax"]
    );
    assert_eq!(tester.cookie("units"), Some("metric"));
    // The handler reads what the request brought, not what it set: the next request brings it.
    tester.assert_text("panel:units", "none");
    tester.click("remember").await;
    tester.assert_text("panel:units", "metric");
    tester.take_set_cookies();

    tester.click("forget").await;
    assert_eq!(
        taken(&mut tester, "units"),
        ["units=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax"]
    );
    assert_eq!(tester.cookie("units"), None);
}

#[tokio::test]
async fn a_handler_sets_a_cookie_without_javascript_and_with_a_redirect() {
    let mut tester = Tester::new(builder().build());
    tester.set_javascript(false);
    tester.start::<PrefsPage>(()).await;

    tester.click("remember").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(tester.cookie("units"), Some("metric"));

    tester.click("away").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(tester.cookie("units"), Some("imperial"));
    tester.assert_text("panel:units", "imperial");
}

#[tokio::test]
async fn a_request_that_fails_sets_no_cookie() {
    let mut tester = Tester::new(builder().build());
    tester.start::<PrefsPage>(()).await;

    tester.click("fail").await;
    assert!(taken(&mut tester, "units").is_empty());
    assert_eq!(tester.cookie("units"), None);
}

#[tokio::test]
async fn a_domain_is_one_the_application_named() {
    let mut tester = Tester::new(builder().build());
    tester.start::<PrefsPage>(()).await;

    tester.click("shared").await;
    assert_eq!(
        taken(&mut tester, "units"),
        ["units=metric; Path=/; Domain=bails.test; Secure; HttpOnly; SameSite=Strict"]
    );

    tester.click("elsewhere").await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(taken(&mut tester, "units").is_empty());
    tester.start::<PrefsPage>(()).await;
    tester.click("own").await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(taken(&mut tester, "bails-session").is_empty());
}

#[tokio::test]
async fn a_resource_sets_a_cookie() {
    let mut tester = Tester::new(builder().build());
    let fetched = tester.fetch_url("/keep").await;
    assert_eq!(fetched.status(), StatusCode::OK);
    assert_eq!(
        set_cookies(fetched.headers(), "kept"),
        ["kept=yes; Path=/keep; Secure; HttpOnly; SameSite=Lax"]
    );
    assert_eq!(tester.cookie("kept"), Some("yes"));
}

#[tokio::test]
async fn a_handler_sets_a_cookie_over_the_socket() {
    let mut tester = Tester::new(builder().websockets().build());
    tester.start::<PrefsPage>(()).await.connect().await;
    assert!(tester.events_by_socket());

    tester.click("remember").await;
    assert_eq!(
        taken(&mut tester, "units"),
        ["units=metric; Path=/; Max-Age=86400; Secure; HttpOnly; SameSite=Lax"]
    );
    assert_eq!(tester.cookie("units"), Some("metric"));
    tester.click("remember").await;
    tester.assert_text("panel:units", "metric");
    tester.take_set_cookies();

    tester.click("fail").await;
    assert!(taken(&mut tester, "units").is_empty());
    assert_eq!(tester.cookie("units"), Some("metric"));
}

#[test]
#[should_panic(expected = "cannot be a cookie's domain")]
fn a_cookie_domain_is_a_host_name() {
    let _ = App::builder().cookie_domain("bails.test;evil");
}
