//! The language a user chose, kept in a cookie as well as in the session (#224): across sessions and, with a domain,
//! across the hosts under it; the cookie's language first, when it is one of the application's exactly, then the
//! session's, then `Accept-Language`'s; a value that is no such language counts as none and is never shown.

use bails::cookie::LanguageCookie;
use bails::push::TopicOf;
use bails::{
    App, AppBuilder, Component, ComponentExt, Container, Handle, Label, Language, Link, Mode, Page, PageContext,
    Result, Texts, template,
};
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

const SAID: Handle = Handle::new();

const HOME: TopicOf<()> = TopicOf::new("home");

#[template("templates/language_cookie.html")]
struct HomeView;

#[derive(Default, Serialize, Deserialize)]
struct Home;

struct HomePage;

impl Page for HomePage {
    type Params = ();
    type State = Home;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Home> {
        Ok(Home)
    }

    fn build(_home: &Home) -> Box<dyn Component<Home>> {
        Box::new(HomeView {
            said: Container::new(home_view::Said {
                language: Label::new(|_: &Home| bails::current::language().map(|l| l.to_string()).unwrap_or_default()),
            })
            .on_topic(HOME, |_: &mut Home, cx, ()| cx.add(&SAID))
            .handle(SAID),
            spanish: Link::new(|_: &mut Home, cx| {
                cx.set_language(Language::parse("es-PA"));
                cx.add(&SAID);
            }),
            french: Link::new(|_: &mut Home, cx| {
                cx.set_language(Language::parse("fr"));
                cx.add(&SAID);
            }),
            portuguese: Link::new(|_: &mut Home, cx| {
                cx.set_language(Language::parse("pt"));
                cx.add(&SAID);
            }),
            forget: Link::new(|_: &mut Home, cx| {
                cx.set_language(None);
                cx.add(&SAID);
            }),
            logout: Link::new(|_: &mut Home, cx| {
                cx.end_session();
                cx.redirect::<HomePage>(()).expect("the page is mounted");
            }),
        })
    }
}

fn texts() -> Texts {
    Texts::builder()
        .add("en", "greeting = Hello")
        .add("es", "greeting = Hola")
        .add("fr", "greeting = Bonjour")
        .default_language("en")
        .build()
        .expect("the texts read")
}

fn builder(cookie: LanguageCookie) -> AppBuilder {
    App::builder()
        .mount::<HomePage>("/")
        .mode(Mode::Development)
        .texts(texts())
        .language_cookie(cookie)
}

/// A tester whose browser asks for English.
fn tester(cookie: LanguageCookie) -> Tester {
    let mut tester = Tester::new(builder(cookie).build());
    tester.set_header(ACCEPT_LANGUAGE, "en");
    tester
}

/// The `Set-Cookie` headers of the answers since the last call that set `lang`.
fn set(tester: &mut Tester) -> Vec<String> {
    tester
        .take_set_cookies()
        .into_iter()
        .filter(|value| value.starts_with("lang="))
        .collect()
}

#[tokio::test]
async fn a_choice_is_kept_in_the_cookie_of_the_domain_and_read_back() {
    let mut tester = tester(LanguageCookie::new("lang").domain("bails.test"));
    tester.start::<HomePage>(()).await;
    tester.assert_text("said", "en: Hello");
    assert!(set(&mut tester).is_empty());

    // es-PA is kept as the application's es; the host's own cookie, should there be one, goes.
    tester.click("spanish").await;
    tester.assert_text("said", "es: Hola");
    assert_eq!(
        set(&mut tester),
        [
            "lang=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax",
            "lang=es; Path=/; Domain=bails.test; Max-Age=15552000; Secure; HttpOnly; SameSite=Lax",
        ]
    );
    assert_eq!(tester.cookie("lang"), Some("es"));

    // A new session of the same browser keeps the choice.
    tester.set_cookie(bails::state::SESSION_COOKIE, "0123456789abcdef0123456789abcdef");
    tester.start::<HomePage>(()).await;
    tester.assert_text("said", "es: Hola");
}

#[tokio::test]
async fn the_cookie_comes_before_the_sessions_choice_and_the_browsers_language() {
    let mut tester = tester(LanguageCookie::new("lang").domain("bails.test"));
    tester.start::<HomePage>(()).await;
    tester.click("spanish").await;

    // The user chose French at another host of the domain, whose cookie the browser now brings.
    tester.set_cookie("lang", "fr");
    tester.reload().await;
    tester.assert_text("said", "fr: Bonjour");
}

#[tokio::test]
async fn a_cookie_that_holds_no_language_of_the_applications_counts_as_none() {
    for value in [
        "pt",
        "es-PA",
        "zz",
        "%3Cscript%3E",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "<b>",
    ] {
        let mut tester = tester(LanguageCookie::new("lang"));
        tester.set_cookie("lang", value);
        tester.start::<HomePage>(()).await;
        tester.assert_status(StatusCode::OK);
        tester.assert_text("said", "en: Hello");
        if value.len() > 2 {
            tester.assert_not_contains(value);
        }
    }
}

#[tokio::test]
async fn a_choice_the_application_does_not_speak_or_forgotten_removes_the_cookie() {
    let mut tester = tester(LanguageCookie::new("lang").domain("bails.test"));
    tester.start::<HomePage>(()).await;
    tester.click("french").await;
    assert_eq!(tester.cookie("lang"), Some("fr"));
    set(&mut tester);

    tester.click("portuguese").await;
    tester.assert_text("said", "en: Hello");
    assert_eq!(
        set(&mut tester),
        [
            "lang=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax",
            "lang=; Path=/; Domain=bails.test; Max-Age=0; Secure; HttpOnly; SameSite=Lax",
        ]
    );
    assert_eq!(tester.cookie("lang"), None);

    tester.click("french").await;
    tester.click("forget").await;
    tester.assert_text("said", "en: Hello");
    assert_eq!(tester.cookie("lang"), None);
    tester.reload().await;
    tester.assert_text("said", "en: Hello");
}

#[tokio::test]
async fn a_logout_keeps_the_browsers_language() {
    let mut tester = tester(LanguageCookie::new("lang"));
    tester.start::<HomePage>(()).await;
    tester.click("french").await;
    assert_eq!(
        set(&mut tester),
        ["lang=fr; Path=/; Max-Age=15552000; Secure; HttpOnly; SameSite=Lax"]
    );

    tester.click("logout").await;
    tester.assert_status(StatusCode::OK);
    tester.assert_text("said", "fr: Bonjour");
    assert_eq!(tester.cookie("lang"), Some("fr"));
}

#[tokio::test]
async fn a_choice_over_the_socket_reaches_the_cookie() {
    let mut tester = Tester::new(
        builder(LanguageCookie::new("lang").domain("bails.test"))
            .websockets()
            .build(),
    );
    tester.set_header(ACCEPT_LANGUAGE, "en");
    tester.start::<HomePage>(()).await.connect().await;
    assert!(tester.events_by_socket());
    tester.click("spanish").await;
    tester.assert_text("said", "es: Hola");
    assert_eq!(tester.cookie("lang"), Some("es"));
    tester.start::<HomePage>(()).await;
    tester.assert_text("said", "es: Hola");
}

#[test]
#[should_panic(expected = "the language cookie cannot be kept")]
fn the_language_cookie_cannot_take_a_name_of_bails_own() {
    let _ = App::builder().language_cookie(LanguageCookie::new("bails-session"));
}

#[test]
#[should_panic(expected = "cannot be a cookie's domain")]
fn the_language_cookies_domain_is_a_host_name() {
    let _ = App::builder().language_cookie(LanguageCookie::new("lang").domain("bails.test/x"));
}
