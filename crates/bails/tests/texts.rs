//! Texts and languages (#11): Fluent bundles read from a directory at startup, looked up by component path from the
//! page down through its panels to the application's bundle, in the language the request's `Accept-Language` asks
//! for; for components while they render and for handlers while they handle an event.

use bails::{
    App, Args, Component, Container, EventContext, Label, Link, ListView, Markup, Mode, Page, PageContext,
    RenderContext, Result, Texts, template,
};
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

const TEXTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/texts");

fn texts() -> Texts {
    Texts::builder()
        .dir(TEXTS)
        .default_language("en")
        .build()
        .expect("the texts read")
}

// The page: a shop, with a panel for the delivery and a list of items.

#[template("templates/shop.html")]
struct ShopView;

#[template("templates/parcel.html")]
struct ParcelPanel;

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    items: Vec<String>,
    message: String,
}

/// A text of the page's language.
struct Text(&'static str);

impl<S> Component<S> for Text {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let text = cx.text(self.0)?;
        cx.open_tag(markup);
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }
}

/// A text with the argument `name`.
struct Named(&'static str, String);

impl<S> Component<S> for Named {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let text = cx.text_with(self.0, &Args::new().with("name", &self.1))?;
        cx.open_tag(markup);
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }
}

/// How many items there are, a text with a plural.
struct Count;

impl Component<Shop> for Count {
    fn render(&self, markup: &Markup, state: &Shop, cx: &mut RenderContext<'_>) -> Result<()> {
        let text = cx.text_with("items", &Args::new().with("count", state.items.len()))?;
        cx.open_tag(markup);
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }
}

struct ShopPage;

impl Page for ShopPage {
    type Params = ();
    type State = Shop;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop {
            items: vec!["pen".to_owned(), "ink".to_owned()],
            message: String::new(),
        })
    }

    fn build(_state: &Shop) -> Box<dyn Component<Shop>> {
        Box::new(ShopView {
            title: Text("label"),
            form: Container::new(shop_view::Form { name: Text("label") }),
            delivery: ParcelPanel {
                street: Text("label"),
                note: Text("label"),
                confirm: Link::new(|shop: &mut Shop, cx: &mut EventContext<'_>| {
                    shop.message = cx.text("done").expect("the panel's text");
                }),
            },
            items: ListView::new(
                |shop: &Shop| shop.items.clone(),
                |item: String| shop_view::Items {
                    name: Named("label", item),
                },
            ),
            count: Count,
            message: Label::new(|shop: &Shop| shop.message.clone()),
        })
    }
}

/// A page that asks for a text there is not.
struct BrokenPage;

impl Page for BrokenPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(Text("nowhere"))
    }
}

fn app() -> App {
    App::builder()
        .mount::<ShopPage>("/shop")
        .mount::<BrokenPage>("/broken")
        .mode(Mode::Development)
        .texts(texts())
        .build()
}

/// A tester whose browser asks for `languages`, or for none.
fn browser(languages: Option<&str>) -> Tester {
    let mut tester = Tester::new(app());
    if let Some(languages) = languages {
        tester.set_header(ACCEPT_LANGUAGE, languages);
    }
    tester
}

// The tests.

#[test]
fn every_language_has_the_same_keys() {
    texts().check().unwrap();

    let languages: Vec<String> = texts().languages().map(ToString::to_string).collect();
    assert_eq!(languages, ["en", "es"]);
}

#[tokio::test]
async fn a_text_comes_from_the_page_then_its_panels_then_the_application() {
    let mut tester = browser(Some("en"));

    tester.start::<ShopPage>(()).await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text("title", "A text of Bails")
        .assert_text("form:name", "Your name")
        .assert_text("delivery:street", "Deliver to")
        .assert_text("delivery:note", "A note for the courier")
        .assert_text("items:pen:name", "Item pen")
        .assert_text("items:ink:name", "Item ink")
        .assert_text("count", "2 items");
}

#[tokio::test]
async fn the_page_is_rendered_in_the_language_the_browser_asks_for() {
    let mut tester = browser(Some("es-PA,es;q=0.9,en;q=0.5"));

    tester.start::<ShopPage>(()).await;

    tester
        .assert_text("title", "Un texto de Bails")
        .assert_text("form:name", "Su nombre")
        .assert_text("delivery:street", "Entregar en")
        .assert_text("delivery:note", "Una nota para el mensajero")
        .assert_text("items:pen:name", "Artículo pen")
        .assert_text("count", "2 artículos");
}

#[tokio::test]
async fn without_a_language_of_the_application_the_page_is_in_the_default_one() {
    for languages in [Some("fr-FR, de;q=0.5"), None] {
        let mut tester = browser(languages);

        tester.start::<ShopPage>(()).await;

        tester.assert_text("form:name", "Your name");
    }
}

#[tokio::test]
async fn a_handler_finds_its_texts_where_its_component_sits() {
    let mut tester = browser(Some("es"));
    tester.start::<ShopPage>(()).await;

    tester.click("delivery:confirm").await;
    tester.assert_text("message", "La entrega de Bails está confirmada");

    tester.set_header(ACCEPT_LANGUAGE, "en").click("delivery:confirm").await;
    tester.assert_text("message", "The delivery of Bails is confirmed");
}

#[tokio::test]
async fn a_missing_text_is_an_error_that_names_it() {
    let mut tester = browser(Some("es"));

    tester.start::<BrokenPage>(()).await;

    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("no text `nowhere` for the component at `` in es or en");
}

#[test]
fn a_directory_that_is_not_there_is_a_problem() {
    let error = Texts::builder()
        .dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/no-such-texts"))
        .build()
        .unwrap_err();

    assert!(
        error.message().starts_with("cannot read the texts:\ncannot read "),
        "{error}"
    );
}
