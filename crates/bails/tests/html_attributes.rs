//! A component sets attributes of the page's `<html>` while it renders (#262): written escaped into the start tag of a
//! whole page, after the template's own, and only there; an Ajax answer leaves `<html>` alone, and a page loaded anew
//! shows the change; one page's attributes never reach another; refused names are an error in development, and left
//! out in production; `lang` and `dir` are still Bails' own (#252).

use bails::{
    App, AppBuilder, Component, ComponentExt, Handle, Label, Link, Markup, Mode, Page, PageContext, RenderContext,
    Result, Texts, template,
};
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

const SAID: Handle = Handle::new();
const STYLER: Handle = Handle::new();

#[template("templates/html_attributes.html")]
struct HomeView;

#[template("templates/html_attributes_plain.html")]
struct PlainView;

/// The page's state: whether it is dark, and a text written into an attribute of its `<html>`.
#[derive(Default, Serialize, Deserialize)]
struct Home {
    dark: bool,
    said: String,
}

/// Puts the page in its scheme, from the state, through the page's `<html>`, then renders the component it wraps.
struct Styler(Box<dyn Component<Home>>);

impl Component<Home> for Styler {
    fn render(&self, markup: &Markup, home: &Home, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.append_html_attribute("class", if home.dark { "dark scheme" } else { "light scheme" }, " ")?;
        cx.append_html_attribute("class", "page", " ")?;
        cx.html_attribute("data-said", &home.said)?;
        self.0.render(markup, home, cx)
    }
}

struct HomePage;

impl Page for HomePage {
    type Params = ();
    type State = Home;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Home> {
        Ok(Home {
            dark: false,
            said: "a \"quote\" <b> & 'more'".into(),
        })
    }

    fn build(_home: &Home) -> Box<dyn Component<Home>> {
        Box::new(HomeView {
            styler: Styler(Box::new(Label::new(
                |home: &Home| {
                    if home.dark { "dark" } else { "light" }
                },
            )))
            .handle(STYLER),
            said: Label::new(|home: &Home| home.said.clone()).handle(SAID),
            // By Ajax: the answer updates the text alone, the page's `<html>` stays as it is.
            darker: Link::new(|home: &mut Home, cx| {
                home.dark = true;
                cx.add(&SAID);
            }),
            // The styler updated by Ajax: its calls do nothing.
            again: Link::new(|home: &mut Home, cx| {
                home.dark = !home.dark;
                cx.add(&STYLER);
            }),
            // The page loaded anew, whose `<html>` shows the change.
            anew: Link::new(|_: &mut Home, cx| cx.add_page()),
        })
    }
}

/// A component that gives the page's `<html>` attributes it may not take, between two it may.
struct Refused;

impl Component<Home> for Refused {
    fn render(&self, _markup: &Markup, _home: &Home, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.html_attribute("data-before", "1")?;
        for name in ["onclick", "lang", "dir", "xmlns", "Class", "data theme"] {
            cx.html_attribute(name, "x")?;
            cx.append_html_attribute(name, "y", " ")?;
        }
        cx.html_attribute("data-after", "2")
    }
}

struct RefusedPage;

impl Page for RefusedPage {
    type Params = ();
    type State = Home;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Home> {
        Ok(Home::default())
    }

    fn build(_home: &Home) -> Box<dyn Component<Home>> {
        Box::new(PlainView { styler: Refused })
    }
}

/// Appends words after a separator that would end the attribute's value.
struct BadSeparator;

impl Component<Home> for BadSeparator {
    fn render(&self, _markup: &Markup, _home: &Home, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.append_html_attribute("class", "x", "\" onload=\"")?;
        cx.append_html_attribute("data-list", "a", "&")?;
        cx.html_attribute("data-after", "2")
    }
}

struct SeparatorPage;

impl Page for SeparatorPage {
    type Params = ();
    type State = Home;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Home> {
        Ok(Home::default())
    }

    fn build(_home: &Home) -> Box<dyn Component<Home>> {
        Box::new(PlainView { styler: BadSeparator })
    }
}

/// A page whose components give its `<html>` nothing.
struct PlainPage;

impl Page for PlainPage {
    type Params = ();
    type State = Home;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Home> {
        Ok(Home::default())
    }

    fn build(_home: &Home) -> Box<dyn Component<Home>> {
        Box::new(PlainView {
            styler: Label::new(|_: &Home| "plain"),
        })
    }
}

fn builder(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<HomePage>("/")
        .mount::<RefusedPage>("/refused")
        .mount::<SeparatorPage>("/separator")
        .mount::<PlainPage>("/plain")
        .mode(mode)
}

/// The start tag of the home page's `<html>` while it is light, or dark.
fn home_tag(dark: bool) -> String {
    let scheme = if dark { "dark" } else { "light" };
    format!("<html data-said=\"a &quot;quote&quot; &lt;b&gt; &amp; &#39;more&#39;\" class=\"page {scheme} scheme\">")
}

#[tokio::test]
async fn a_page_s_html_takes_the_attributes_its_components_give_it_escaped() {
    let mut tester = Tester::new(builder(Mode::Development).build());
    tester.start::<HomePage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains(&home_tag(false));
    assert_eq!(tester.html().matches("<html").count(), 1, "{}", tester.html());
}

#[tokio::test]
async fn an_ajax_answer_leaves_the_html_alone_and_a_page_loaded_anew_shows_the_change() {
    let mut tester = Tester::new(builder(Mode::Development).build());
    tester.start::<HomePage>(()).await;

    tester.click("darker").await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.updates.len(), 1);
    assert!(!answer.updates[0].html.contains("scheme"), "{}", answer.updates[0].html);
    tester.assert_contains(&home_tag(false));

    // The component that gives the attributes, updated by Ajax: its element changes, `<html>` does not.
    tester.click("again").await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.updates.len(), 1);
    let html = &answer.updates[0].html;
    assert!(html.ends_with(">light</p>") && !html.contains("scheme"), "{html}");
    tester.assert_contains(&home_tag(false));

    tester.click("darker").await;
    tester.click("anew").await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains(&home_tag(true));
}

#[tokio::test]
async fn one_page_s_attributes_never_reach_another() {
    let mut tester = Tester::new(builder(Mode::Development).build());
    tester.start::<HomePage>(()).await;
    tester.assert_contains(&home_tag(false));
    tester.start::<PlainPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains("<html class=\"page\">");
    tester.assert_not_contains("scheme");
    tester.assert_not_contains("data-said");
}

#[tokio::test]
async fn a_refused_name_or_separator_is_an_error_in_development_and_left_out_in_production() {
    let mut development = Tester::new(builder(Mode::Development).build());
    development.start::<RefusedPage>(()).await;
    development.assert_status(StatusCode::INTERNAL_SERVER_ERROR);

    let mut production = Tester::new(builder(Mode::Production).build());
    production.start::<RefusedPage>(()).await;
    production.assert_status(StatusCode::OK);
    production.assert_contains("<html data-before=\"1\" data-after=\"2\" class=\"page\">");
    for name in ["onclick", "lang", "dir", "xmlns", "Class=\"x", "data theme"] {
        production.assert_not_contains(name);
    }

    // A separator of other than spaces, commas and semicolons, refused alike.
    development.start::<SeparatorPage>(()).await;
    development.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    production.start::<SeparatorPage>(()).await;
    production.assert_status(StatusCode::OK);
    production.assert_contains("<html data-after=\"2\" class=\"page\">");
    production.assert_not_contains("onload");
    production.assert_not_contains("data-list");
}

#[tokio::test]
async fn lang_and_dir_are_still_bails_own() {
    let texts = Texts::builder()
        .add("en", "title = Attributes")
        .add("ar", "title = السمات")
        .default_language("en")
        .build()
        .expect("the texts read");
    let mut tester = Tester::new(builder(Mode::Development).texts(texts).build());
    tester.set_header(ACCEPT_LANGUAGE, "ar");
    tester.start::<HomePage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains(&home_tag(false).replace("<html ", "<html lang=\"ar\" dir=\"rtl\" "));
}
