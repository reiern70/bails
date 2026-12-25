//! A page's `<html lang>` says the language it is answered in (#252): one of the application's, never what the request
//! asked for, with `dir="rtl"` for a language written right to left; it follows a change of the language, by Ajax and
//! without JavaScript; an Ajax answer updates its components only; a template's own `lang` stays, and an application
//! without texts gets none.

use bails::{
    App, AppBuilder, Component, ComponentExt, Handle, Label, Language, Link, Mode, Page, PageContext, Result, Texts,
    template,
};
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

const SAID: Handle = Handle::new();

#[template("templates/html_lang.html")]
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
            said: Label::new(|_: &Home| bails::current::language().map(|l| l.to_string()).unwrap_or_default())
                .handle(SAID),
            again: Link::new(|_: &mut Home, cx| cx.add(&SAID)),
            spanish: Link::new(|_: &mut Home, cx| cx.set_language(Language::parse("es-PA"))),
            arabic: Link::new(|_: &mut Home, cx| cx.set_language(Language::parse("ar"))),
        })
    }
}

#[template("templates/html_lang_own.html")]
struct EnglishView;

struct EnglishPage;

impl Page for EnglishPage {
    type Params = ();
    type State = Home;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Home> {
        Ok(Home)
    }

    fn build(_home: &Home) -> Box<dyn Component<Home>> {
        Box::new(EnglishView {})
    }
}

#[template("templates/html_lang_plain.html")]
struct PlainView;

struct PlainPage;

impl Page for PlainPage {
    type Params = ();
    type State = Home;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Home> {
        Ok(Home)
    }

    fn build(_home: &Home) -> Box<dyn Component<Home>> {
        Box::new(PlainView {})
    }
}

fn texts() -> Texts {
    Texts::builder()
        .add("en", "title = Languages")
        .add("es", "title = Idiomas")
        .add("ar", "title = اللغات")
        .default_language("en")
        .build()
        .expect("the texts read")
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<HomePage>("/")
        .mount::<EnglishPage>("/english")
        .mount::<PlainPage>("/plain")
        .mode(Mode::Development)
}

/// A tester of an application with texts, whose browser asks for `accept_language`.
fn tester(accept_language: &str) -> Tester {
    let mut tester = Tester::new(builder().texts(texts()).build());
    tester.set_header(ACCEPT_LANGUAGE, accept_language);
    tester
}

#[tokio::test]
async fn a_page_says_the_language_it_is_answered_in() {
    let mut spanish = tester("es-PA,es;q=0.9");
    spanish.start::<HomePage>(()).await;
    spanish.assert_status(StatusCode::OK);
    spanish.assert_contains("<html lang=\"es\" class=\"page\">");
    spanish.assert_contains("<title>Idiomas</title>");

    // The language is one of the application's: what the request asked for is never written.
    let mut other = tester("\"><script>alert(1)</script>, x-klingon");
    other.start::<HomePage>(()).await;
    other.assert_contains("<html lang=\"en\" class=\"page\">");
    other.assert_not_contains("klingon");
}

#[tokio::test]
async fn a_page_written_right_to_left_says_so() {
    let mut tester = tester("ar");
    tester.start::<HomePage>(()).await;
    tester.assert_contains("<html lang=\"ar\" dir=\"rtl\" class=\"page\">");
}

#[tokio::test]
async fn the_lang_follows_a_change_of_the_language() {
    for javascript in [true, false] {
        let mut tester = tester("en");
        tester.set_javascript(javascript);
        tester.start::<HomePage>(()).await;
        tester.assert_contains("<html lang=\"en\" class=\"page\">");

        tester.click("spanish").await;
        tester.assert_status(StatusCode::OK);
        tester.assert_contains("<html lang=\"es\" class=\"page\">");
        tester.assert_contains("<title>Idiomas</title>");

        tester.click("arabic").await;
        tester.assert_contains("<html lang=\"ar\" dir=\"rtl\" class=\"page\">");
    }
}

#[tokio::test]
async fn an_ajax_answer_updates_only_its_components() {
    let mut tester = tester("es");
    tester.start::<HomePage>(()).await;
    tester.click("again").await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.updates.len(), 1);
    let html = &answer.updates[0].html;
    assert!(html.starts_with("<p ") && html.ends_with(">es</p>"), "{html}");
    assert!(!html.contains("lang="), "{html}");
    tester.assert_contains("<html lang=\"es\" class=\"page\">");
}

#[tokio::test]
async fn a_template_with_its_own_lang_keeps_it() {
    let mut tester = tester("es");
    tester.start::<EnglishPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains("<html lang=\"en\">");
    tester.assert_not_contains("lang=\"es\"");
}

#[tokio::test]
async fn an_application_without_texts_writes_no_lang() {
    let mut tester = Tester::new(builder().build());
    tester.set_header(ACCEPT_LANGUAGE, "es");
    tester.start::<PlainPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains("<html class=\"page\">");
    tester.assert_not_contains("lang=");
}
