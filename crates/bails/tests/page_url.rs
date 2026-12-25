//! URLs that follow a page's state (#65): the parameters a page gives for its state ([`Page::params`]) make the URL of
//! each version, which Ajax answers put into the address bar and the browser is sent to after an event, and which the
//! URLs of the page's events start with, so an event from an element rendered with an older URL keeps it; the page's
//! URL a component writes links to (`RenderContext::page_url`); and the input a component shows in its fields in place
//! of their values (`RenderContext::show_input`), after the input a form refused.

use bails::{
    App, Button, Child, Children, Component, ComponentExt, ComponentPath, EventContext, Form, Handle, Label, Link,
    Markup, Mode, Page, PageContext, RenderContext, Result, Template, TextField, form::FormPart, lens, template,
};
use bails_test::{Tester, without_renders};
use serde::{Deserialize, Serialize};

const CLICKS: Handle = Handle::new();
const FORM: Handle = Handle::new();
const HERE: Handle = Handle::new();
const NEXT: Handle = Handle::new();
const SHOWN: Handle = Handle::new();

// The page.

#[template("templates/finder.html")]
struct FinderView;

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Search {
    q: Option<String>,
    page: Option<u32>,
}

#[derive(Serialize, Deserialize)]
struct Finder {
    q: String,
    page: u32,
    clicks: u32,
    note: String,
    /// What the field `note` shows in place of its value, while there is something.
    kept: Option<String>,
}

/// A link to the page's URL.
struct Here;

impl Component<Finder> for Here {
    fn render(&self, markup: &Markup, finder: &Finder, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.page_url().to_owned();
        cx.set_attribute("href", &url);
        cx.render_element(markup, &() as &dyn Children<Finder>, finder)
    }
}

/// A form whose field `note` shows what the state keeps of it, as a wizard shows a step left with Back.
struct Keeping<F>(F);

impl<F: bails::WithChildren> bails::WithChildren for Keeping<F> {
    type Children = F::Children;
}

impl<F: Component<Finder>> Component<Finder> for Keeping<F> {
    fn render(&self, markup: &Markup, finder: &Finder, cx: &mut RenderContext<'_>) -> Result<()> {
        if let Some(kept) = &finder.kept {
            let note = cx.path().child("note").expect("a path");
            cx.show_input(note, vec![kept.clone()]);
        }
        self.0.render(markup, finder, cx)
    }

    fn child<'a>(&'a self, markup: &'a Markup, finder: &Finder, id: &str) -> Option<Child<'a, Finder>> {
        self.0.child(markup, finder, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        finder: &Finder,
        visit: &mut dyn FnMut(&str, Child<'_, Finder>) -> Result<()>,
    ) -> Result<()> {
        self.0.for_each_child(markup, finder, visit)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a bails::Event,
        finder: &'a mut Finder,
        cx: &'a mut EventContext<'_>,
    ) -> bails::BoxFuture<'a, Result<()>> {
        self.0.on_event(event, finder, cx)
    }

    fn form_part(&self) -> Option<FormPart<'_, Finder>> {
        self.0.form_part()
    }
}

struct FinderPage;

impl Page for FinderPage {
    type Params = Search;
    type State = Finder;

    async fn init(search: Search, _cx: &PageContext<'_>) -> Result<Finder> {
        Ok(Finder {
            q: search.q.unwrap_or_default(),
            page: search.page.unwrap_or(1),
            clicks: 0,
            note: "first".into(),
            kept: None,
        })
    }

    fn build(_finder: &Finder) -> Box<dyn Component<Finder>> {
        Box::new(FinderView {
            shown: Label::new(|finder: &Finder| format!("{} {}", finder.q, finder.page)).handle(SHOWN),
            next: Link::new(|finder: &mut Finder, cx: &mut EventContext<'_>| {
                finder.page += 1;
                cx.add(&SHOWN);
                cx.add(&NEXT);
                cx.add(&HERE);
            })
            .handle(NEXT),
            count: Link::new(|finder: &mut Finder, cx: &mut EventContext<'_>| {
                finder.clicks += 1;
                cx.add(&CLICKS);
            }),
            keep: Link::new(|finder: &mut Finder, cx: &mut EventContext<'_>| {
                finder.kept = Some("typed".into());
                cx.add(&FORM);
            }),
            clicks: Label::new(|finder: &Finder| finder.clicks).handle(CLICKS),
            here: Here.handle(HERE),
            form: Keeping(Form::new(finder_view::Form {
                q: TextField::new(lens!(Finder => q)).required(),
                note: TextField::new(lens!(Finder => note)),
                go: Button::new(|finder: &mut Finder, _: &mut EventContext<'_>| {
                    finder.page = 1;
                    finder.kept = None;
                }),
            }))
            .handle(FORM),
        })
    }

    fn params(finder: &Finder) -> Option<Search> {
        Some(Search {
            q: Some(finder.q.clone()),
            page: Some(finder.page),
        })
    }
}

/// The same page, whose URL stays the one it was opened with.
struct PlainPage;

impl Page for PlainPage {
    type Params = Search;
    type State = Finder;

    async fn init(search: Search, cx: &PageContext<'_>) -> Result<Finder> {
        FinderPage::init(search, cx).await
    }

    fn build(finder: &Finder) -> Box<dyn Component<Finder>> {
        FinderPage::build(finder)
    }
}

fn app() -> App {
    App::builder()
        .mount::<FinderPage>("/finder")
        .mount::<PlainPage>("/plain")
        .mode(Mode::Development)
        .build()
}

async fn finder() -> Tester {
    let mut tester = Tester::new(app());
    tester
        .start::<FinderPage>(Search {
            q: Some("shoes".into()),
            page: None,
        })
        .await;
    tester
}

/// The URL `url` without its state token, and whether it has one.
fn without_token(url: &str) -> (&str, bool) {
    match url.split_once("&s=") {
        Some((base, token)) => {
            assert!(!token.is_empty() && !token.contains('&'), "{url}");
            (base, true)
        }
        None => (url, false),
    }
}

// The tests.

#[tokio::test]
async fn an_ajax_answer_puts_the_url_of_the_new_state_into_the_address_bar() {
    let mut tester = finder().await;
    tester.assert_text("shown", "shoes 1");
    assert_eq!(tester.url(), "/finder?q=shoes");

    tester.click("next").await;

    tester.assert_text("shown", "shoes 2");
    let answer = tester.ajax_answer().expect("an Ajax answer").clone();
    let url = answer.url.expect("the new version's URL");
    assert_eq!(without_token(&url), ("/finder?q=shoes&page=2", true));
    assert_eq!(tester.url(), url);
    assert_eq!(
        answer.state.as_deref().map(without_renders).as_deref(),
        url.split_once("&s=").map(|(_, token)| token)
    );
    // What the answer renders starts its URLs with the new version's.
    tester
        .assert_event_url("next", "click", "/finder?q=shoes&page=2&e=next.click")
        .assert_attribute("here", "href", "/finder?q=shoes&page=2");

    // The version is loaded again at its URL.
    tester.reload().await.assert_text("shown", "shoes 2");
    tester.assert_event_url("next", "click", "/finder?q=shoes&page=2&e=next.click");
}

#[tokio::test]
async fn an_event_from_an_element_rendered_with_an_older_url_keeps_the_url_of_the_state() {
    let mut tester = finder().await;
    tester.click("next").await;
    // `count` was rendered at the first version, and its event's URL has the parameters of then.
    tester.assert_event_url("count", "click", "/finder?q=shoes&page=1&e=count.click");

    tester.click("count").await;

    tester.assert_text("clicks", "1").assert_updated("clicks");
    let url = tester
        .ajax_answer()
        .and_then(|answer| answer.url.clone())
        .expect("a URL");
    assert_eq!(without_token(&url), ("/finder?q=shoes&page=2", true));
}

#[tokio::test]
async fn without_javascript_the_browser_goes_to_the_url_of_the_new_state() {
    let mut tester = finder().await;

    tester.set_javascript(false).click("next").await;

    tester.assert_text("shown", "shoes 2");
    assert_eq!(without_token(tester.url()), ("/finder?q=shoes&page=2", true));
    tester.assert_attribute("here", "href", "/finder?q=shoes&page=2");
}

#[tokio::test]
async fn a_link_to_the_url_opens_the_page_as_it_says() {
    let mut tester = finder().await;
    tester.click("next").await.click("next").await;
    let here = tester
        .element("here")
        .and_then(|here| here.attribute("href").map(str::to_owned));
    assert_eq!(here.as_deref(), Some("/finder?q=shoes&page=3"));

    tester.get("/finder?q=shoes&page=3").await;

    tester.assert_text("shown", "shoes 3").assert_text("clicks", "0");
    assert_eq!(
        tester.params::<FinderPage>(),
        Search {
            q: Some("shoes".into()),
            page: Some(3)
        }
    );
}

#[tokio::test]
async fn a_page_without_parameters_of_its_state_keeps_the_url_it_was_opened_with() {
    let mut tester = Tester::new(app());
    tester.get("/plain?q=boots&utm_source=mail").await;
    tester.assert_attribute("here", "href", "/plain?q=boots&utm_source=mail");

    tester.click("next").await;

    tester.assert_text("shown", "boots 2");
    let url = tester
        .ajax_answer()
        .and_then(|answer| answer.url.clone())
        .expect("a URL");
    assert_eq!(without_token(&url), ("/plain?q=boots&utm_source=mail", true));
    tester.assert_attribute("here", "href", "/plain?q=boots&utm_source=mail");
}

#[tokio::test]
async fn outside_a_page_the_page_url_is_empty() {
    struct Urls;

    impl bails::EventUrls for Urls {
        fn event_url(&self, path: &ComponentPath, event: &str) -> String {
            format!("?e={path}.{event}")
        }
    }

    let finder = Finder {
        q: String::new(),
        page: 1,
        clicks: 0,
        note: String::new(),
        kept: None,
    };
    let markup = FinderView::<(), (), (), (), (), (), ()>::markup()
        .find("here")
        .expect("the link's markup");
    let mut cx = RenderContext::new(ComponentPath::root(), Mode::Production, &Urls);
    cx.render_child("here", &Here, markup, &finder).unwrap();
    assert_eq!(cx.finish(), "<a href=\"\">This page</a>");
}

#[tokio::test]
async fn a_field_shows_the_input_a_component_keeps_after_the_input_its_form_refused() {
    let mut tester = finder().await;
    tester.assert_value("form:note", "first");

    // The state keeps what was typed into `note`, which it does not write into its value.
    tester.click("keep").await;
    tester.assert_updated("form").assert_value("form:note", "typed");

    // A form that refuses its input shows it, in place of what the state keeps, with the version it made.
    tester
        .form("form")
        .fill("q", "")
        .fill("note", "refused")
        .submit_with("go")
        .await;
    tester
        .assert_value("form:note", "refused")
        .assert_attribute("form:q", "aria-invalid", "true");
    tester.reload().await.assert_value("form:note", "refused");

    // The next version shows what the state keeps again, until it keeps nothing.
    tester.click("count").await.reload().await;
    tester
        .assert_value("form:note", "typed")
        .assert_value("form:q", "shoes");
    tester
        .form("form")
        .fill("q", "boots")
        .fill("note", "third")
        .submit_with("go")
        .await;
    tester
        .assert_value("form:note", "third")
        .assert_text("shown", "boots 1");
}
