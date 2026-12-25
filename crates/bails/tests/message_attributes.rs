//! Texts in a template's attributes (#242): `bails:message-placeholder="search-hint"` writes the attribute
//! `placeholder` with a text, in the page's language, looked up as a `<bails:message>`'s: on a plain element or an
//! enclosure's, a text of the component whose markup holds it; on a component's element, one of that component. An
//! Ajax update writes it again in the request's language, the code that writes the attribute wins, and `Texts::check`
//! finds the texts these attributes use.

mod capture;

use std::fmt;
use std::sync::{Arc, Mutex};

use bails::{
    App, Component, ComponentExt, Container, Handle, Label, Language, Link, Markup, Mode, Page, PageContext,
    RenderContext, Result, Texts, template,
};
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Metadata, span};

const FORM: Handle = Handle::new();

const TEXTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/message_attributes");

fn texts() -> Texts {
    Texts::builder()
        .dir(TEXTS)
        .default_language("en")
        .build()
        .expect("the texts read")
}

#[template("templates/message_search.html")]
struct SearchView;

#[template("templates/message_filters.html")]
struct FiltersPanel;

#[derive(Default, Serialize, Deserialize)]
struct Search;

/// A component that writes the `title` of its element itself.
struct OwnTitle;

impl<S> Component<S> for OwnTitle {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.set_attribute("title", "Own");
        cx.open_tag(markup);
        cx.out().text("Own");
        cx.close_tag(markup);
        Ok(())
    }
}

struct SearchPage;

impl Page for SearchPage {
    type Params = ();
    type State = Search;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Search> {
        Ok(Search)
    }

    fn build(_state: &Search) -> Box<dyn Component<Search>> {
        Box::new(SearchView {
            form: Container::new(search_view::Form {
                query: Container::empty(),
                go: Container::empty(),
            })
            .handle(FORM),
            count: Label::new(|_: &Search| "3".to_owned()),
            filters: FiltersPanel {
                kind: Container::empty(),
            },
            mine: Container::empty().set_attribute("title", |_: &Search| "Mine".to_owned()),
            own: OwnTitle,
            refresh: Link::new(|_: &mut Search, cx| cx.add(&FORM)),
            english: Link::new(|_: &mut Search, cx| cx.set_language(Language::parse("en"))),
        })
    }
}

#[template("templates/message_value.html")]
struct ValueView;

/// A component that makes the `<input type="submit">` of its element a field.
struct AsField;

impl<S> Component<S> for AsField {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.set_attribute("type", "text");
        cx.open_tag(markup);
        Ok(())
    }
}

struct ValuePage;

impl Page for ValuePage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(ValueView { go: AsField })
    }
}

#[template("templates/message_own.html")]
struct OwnView;

/// A page whose one component writes, itself, the attribute its template gives a text.
struct OwnPage;

impl Page for OwnPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(OwnView { own: OwnTitle })
    }
}

fn app(mode: Mode, texts: Texts) -> App {
    App::builder()
        .mount::<SearchPage>("/search")
        .mount::<ValuePage>("/value")
        .mount::<OwnPage>("/own")
        .mode(mode)
        .texts(texts)
        .build()
}

/// A tester whose browser asks for `language`.
fn browser(language: &str) -> Tester {
    let mut tester = Tester::new(app(Mode::Development, texts()));
    tester.set_header(ACCEPT_LANGUAGE, language);
    tester
}

/// The warnings this thread logs while the test runs, each with its message.
#[derive(Clone, Default)]
struct Warnings(Arc<Mutex<Vec<String>>>);

impl tracing::Subscriber for Warnings {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        *metadata.level() == Level::WARN
    }

    fn new_span(&self, _span: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _span: &span::Id, _values: &span::Record<'_>) {}

    fn record_follows_from(&self, _span: &span::Id, _follows: &span::Id) {}

    fn event(&self, event: &Event<'_>) {
        struct Message(String);
        impl Visit for Message {
            fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                }
            }
        }
        let mut message = Message(String::new());
        event.record(&mut message);
        self.0.lock().unwrap().push(message.0);
    }

    fn enter(&self, _span: &span::Id) {}

    fn exit(&self, _span: &span::Id) {}
}

// The tests.

#[test]
fn every_language_has_the_texts_the_attributes_use() {
    texts().check().unwrap();
}

#[tokio::test]
async fn an_attribute_s_text_is_one_of_the_component_its_element_belongs_to() {
    let mut tester = browser("en");

    tester.start::<SearchPage>(()).await;

    tester
        .assert_status(StatusCode::OK)
        // On a plain element at the root, a text of the page; with a term of the application's.
        .assert_contains(r#"<img src="logo.png" alt="The logo of Bails">"#)
        // On a component's element, the component's: `form-label`, `label`, then the application's `label`.
        .assert_attribute("form", "aria-label", "Search Bails")
        // `form-query-hint`, and an attribute of it.
        .assert_attribute("form:query", "placeholder", "Name or code")
        .assert_attribute("form:query", "title", "At least two letters")
        .assert_attribute("form:query", "type", "search")
        .assert_attribute("form:go", "value", "Search")
        // On an enclosure's element, a text of the component that holds the enclosure, not its child's.
        .assert_contains(r#"id="found" title="What was found">"#)
        // On a plain element of a panel, a text of the panel; the page's bundle overrides the panel's own.
        .assert_contains(r#"<input type="checkbox" class="new" aria-label="Only new ones">"#)
        .assert_attribute("filters:kind", "title", "Kind of item")
        .assert_not_contains("bails:message");
}

#[tokio::test]
async fn an_attribute_s_text_is_escaped() {
    let mut tester = browser("en");

    tester.start::<SearchPage>(()).await;

    tester.assert_contains(r#"<button type="button" class="help" title="Help &amp; &quot;tips&quot; &lt;here&gt;">"#);
    assert_eq!(
        tester.element("form").unwrap().html().matches("title=").count(),
        2,
        "the field's and the button's"
    );
}

#[tokio::test]
async fn the_attributes_are_in_the_language_the_browser_asks_for() {
    let mut tester = browser("es-PA,es;q=0.9");

    tester.start::<SearchPage>(()).await;

    tester
        .assert_contains(r#"<img src="logo.png" alt="El logo de Bails">"#)
        .assert_attribute("form", "aria-label", "Buscar en Bails")
        .assert_attribute("form:query", "placeholder", "Nombre o código")
        .assert_attribute("form:query", "title", "Al menos dos letras")
        .assert_attribute("form:go", "value", "Buscar")
        .assert_contains(r#"id="found" title="Lo encontrado">"#)
        .assert_contains(r#"aria-label="Solo los nuevos""#)
        .assert_attribute("filters:kind", "title", "Tipo de artículo");
}

#[tokio::test]
async fn an_ajax_update_writes_the_attributes_again_in_the_request_s_language() {
    let mut tester = browser("es");
    tester.start::<SearchPage>(()).await;
    tester.assert_attribute("form:query", "placeholder", "Nombre o código");

    tester.set_header(ACCEPT_LANGUAGE, "en").click("refresh").await;

    tester
        .assert_updated("form")
        .assert_attribute("form", "aria-label", "Search Bails")
        .assert_attribute("form:query", "placeholder", "Name or code")
        .assert_attribute("form:go", "value", "Search");
    let html = tester.element("form").unwrap().html().to_owned();
    assert!(
        html.contains(r#"title="Help &amp; &quot;tips&quot; &lt;here&gt;""#),
        "{html}"
    );
}

#[tokio::test]
async fn a_change_of_the_language_writes_every_attribute_in_the_new_one() {
    for javascript in [true, false] {
        let mut tester = browser("es");
        tester.set_javascript(javascript);
        tester.start::<SearchPage>(()).await;

        tester.click("english").await;

        tester
            .assert_status(StatusCode::OK)
            .assert_contains(r#"<img src="logo.png" alt="The logo of Bails">"#)
            .assert_attribute("form:query", "placeholder", "Name or code")
            .assert_contains(r#"id="found" title="What was found">"#)
            .assert_attribute("filters:kind", "title", "Kind of item");
    }
}

#[tokio::test]
async fn the_code_that_writes_the_attribute_wins() {
    let mut tester = browser("en");

    tester.start::<SearchPage>(()).await;

    // A behavior's value, and the component's own, over the template's text, as over a value the template wrote.
    tester
        .assert_attribute("mine", "title", "Mine")
        .assert_attribute("own", "title", "Own");
}

#[tokio::test]
async fn development_warns_once_when_a_component_writes_over_its_template_s_text() {
    let warnings = Warnings::default();
    let _guard = capture::set_default(warnings.clone());

    for _ in 0..2 {
        let mut tester = Tester::new(app(Mode::Development, texts()));
        tester.start::<OwnPage>(()).await;
        tester
            .assert_status(StatusCode::OK)
            .assert_attribute("own", "title", "Own");
    }

    let warned: Vec<String> = warnings
        .0
        .lock()
        .unwrap()
        .iter()
        .filter(|warning| warning.starts_with("the component"))
        .cloned()
        .collect();
    assert_eq!(
        warned,
        [
            "the component `own` writes `title` itself, over the text the template gives it at \
          templates/message_own.html:1:22"
        ]
    );
}

#[tokio::test]
async fn a_missing_text_of_an_attribute_is_an_error_that_names_where_it_is_used() {
    for mode in [Mode::Development, Mode::Production] {
        let texts = Texts::builder()
            .add(
                "en",
                "heading = Search\nlogo = Logo\nlabel = Search\ngo = Go\nhelp = Help\nfound = Found\nnew = New\n\
                 kind = Kind",
            )
            .build()
            .unwrap();
        let mut tester = Tester::new(app(mode, texts));

        tester.start::<SearchPage>(()).await;

        tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
        if mode == Mode::Development {
            tester.assert_contains(
                "at templates/message_search.html:7:39: the text of `placeholder`: no text `hint` for the component \
                 at `form:query` in en",
            );
        }
    }
}

#[tokio::test]
async fn a_value_stays_a_caption_when_the_code_makes_the_input_a_field() {
    let mut tester = Tester::new(app(Mode::Development, texts()));
    tester.start::<ValuePage>(()).await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR).assert_contains(
        "the text of `bails:message-value` at templates/message_value.html:1:39 is left out: `go`&#39;s &lt;input&gt; \
         has the type `text`, whose value is not its caption",
    );

    let mut tester = Tester::new(app(Mode::Production, texts()));
    tester.start::<ValuePage>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains(r#"<p><input type="text"></p>"#);
}

#[test]
fn the_check_finds_the_texts_the_attributes_use_that_are_missing() {
    let texts = Texts::builder()
        .add("en", "heading = Search")
        .add("es", "heading = Búsqueda")
        .default_language("en")
        .build()
        .unwrap();

    let error = texts.check().unwrap_err();

    let message = error.message();
    for line in [
        "templates/message_filters.html:1:36 uses the text `new`, missing in en, es; looked for `new` in \
         `message_filters`, `new` in the application's texts",
        "templates/message_filters.html:1:90 uses the text `kind`, missing in en, es; looked for `kind-kind` in \
         `message_filters`, `kind` in `message_filters`, `kind` in the application's texts",
        "templates/message_search.html:5:21 uses the text `logo`, missing in en, es; looked for `logo` in \
         `message_search`, `logo` in the application's texts",
        "templates/message_search.html:6:23 uses the text `label`, missing in en, es; looked for `form-label` in \
         `message_search`, `label` in `message_search`, `label` in the application's texts",
        "templates/message_search.html:7:39 uses the text `hint`, missing in en, es; looked for `form-query-hint` in \
         `message_search`, `hint` in `message_search`, `hint` in the application's texts",
        "templates/message_search.html:7:72 uses the text `hint.title`, missing in en, es; looked for \
         `form-query-hint.title` in `message_search`",
        "templates/message_search.html:9:36 uses the text `help`, missing in en, es; looked for `form-help` in \
         `message_search`",
        "templates/message_search.html:11:39 uses the text `found`, missing in en, es; looked for `found` in \
         `message_search`, `found` in the application's texts",
        "templates/message_search.html:13:20 uses the text `help`, missing in en, es; looked for `mine-help` in \
         `message_search`",
        "templates/message_value.html:1:39 uses the text `go`, missing in en, es; looked for `go-go` in \
         `message_value`",
    ] {
        assert!(message.contains(line), "{line}\nnot in:\n{message}");
    }
}
