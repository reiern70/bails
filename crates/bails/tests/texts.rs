//! Texts and languages (#11): Fluent bundles read from a directory at startup, looked up by component path from the
//! page down through its panels to the application's bundle, in the language the request's `Accept-Language` asks
//! for; for components while they render, alone in an Ajax update too (#10), for handlers while they handle an event,
//! and for the templates' `<bails:message>`s.

use bails::{
    App, Args, Component, ComponentExt, Container, EventContext, Handle, Label, Language, Link, ListView, Markup, Mode,
    Page, PageContext, RenderContext, Result, Texts, template,
};
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

const DELIVERY_NOTE: Handle = Handle::new();
const FORM_NAME: Handle = Handle::new();
const INK: Handle = Handle::new();
const PEN: Handle = Handle::new();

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
            title: Text("label").on("click", |_shop: &mut Shop, cx| {
                for component in [&FORM_NAME, &DELIVERY_NOTE, &PEN] {
                    cx.add(component);
                }
                cx.add_beside("count");
            }),
            form: Container::new(shop_view::Form {
                name: Text("label").handle(FORM_NAME),
            }),
            delivery: ParcelPanel {
                street: Text("label"),
                note: Text("label").handle(DELIVERY_NOTE),
                confirm: Link::new(|shop: &mut Shop, cx: &mut EventContext<'_>| {
                    shop.message = cx.text("done").expect("the panel's text");
                }),
            },
            items: ListView::new(
                |shop: &Shop| shop.items.clone(),
                |item: String| {
                    let handle = if item == "pen" { PEN } else { INK };
                    shop_view::Items {
                        name: Named("label", item).handle(handle),
                    }
                },
            ),
            count: Count.with_markup_id(),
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

/// The shop, whose state keeps texts of the page's template and of the application as it starts (#261).
struct WelcomePage;

impl Page for WelcomePage {
    type Params = ();
    type State = Shop;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Shop> {
        let heading = cx.text("heading")?;
        let count = cx.text_with("items", &Args::new().with("count", 3))?;
        Ok(Shop {
            items: Vec::new(),
            message: format!("{heading}: {count}"),
        })
    }

    fn template() -> Option<&'static Markup> {
        Some(shop_view_markup())
    }

    fn build(state: &Shop) -> Box<dyn Component<Shop>> {
        ShopPage::build(state)
    }
}

/// A page without a template of its own, which keeps the application's text `key` as it starts.
struct PlainPage;

#[derive(Serialize, Deserialize)]
struct Key {
    key: String,
}

impl Page for PlainPage {
    type Params = Key;
    type State = String;

    async fn init(params: Key, cx: &PageContext<'_>) -> Result<String> {
        cx.text(&params.key)
    }

    fn build(_state: &String) -> Box<dyn Component<String>> {
        Box::new(Label::new(|text: &String| text.clone()))
    }
}

/// A quote: the shop in the request's language, its form in Spanish, and its delivery in the customer's (#247).
struct QuotePage;

#[derive(Default, Serialize, Deserialize)]
struct Quote {
    customer: Option<String>,
    items: Vec<String>,
    message: String,
}

fn customer(quote: &Quote) -> Option<Language> {
    quote.customer.as_deref().and_then(Language::parse)
}

impl Page for QuotePage {
    type Params = ();
    type State = Quote;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Quote> {
        Ok(Quote {
            customer: Some("es-PA".to_owned()),
            items: vec!["pen".to_owned()],
            message: String::new(),
        })
    }

    fn build(_state: &Quote) -> Box<dyn Component<Quote>> {
        Box::new(ShopView {
            title: Text("label").on("click", |quote: &mut Quote, cx| {
                cx.add(&FORM_NAME);
                cx.add(&DELIVERY_NOTE);
                quote.customer = None;
            }),
            form: Container::new(shop_view::Form {
                name: Text("label").handle(FORM_NAME),
            })
            .language(|_quote: &Quote| Language::parse("es")),
            delivery: ParcelPanel {
                street: Text("label"),
                note: Text("label").handle(DELIVERY_NOTE),
                confirm: Link::new(|quote: &mut Quote, cx: &mut EventContext<'_>| {
                    quote.message = cx.text("done").expect("the panel's text");
                }),
            }
            .language(customer),
            items: ListView::new(
                |quote: &Quote| quote.items.clone(),
                |item: String| shop_view::Items {
                    name: Named("label", item).with_markup_id(),
                },
            ),
            count: Label::new(|_quote: &Quote| String::new()),
            message: Label::new(|quote: &Quote| quote.message.clone()),
        })
    }
}

fn app() -> App {
    App::builder()
        .mount::<ShopPage>("/shop")
        .mount::<QuotePage>("/quote")
        .mount::<WelcomePage>("/welcome")
        .mount::<PlainPage>("/plain")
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
async fn a_component_updated_by_ajax_finds_its_texts_where_it_sits() {
    for language in ["es", "en"] {
        let mut tester = browser(Some(language));
        tester.start::<ShopPage>(()).await;
        let paths = ["form:name", "delivery:note", "items:pen:name", "count"];
        let before: Vec<String> = paths
            .iter()
            .map(|path| tester.element(path).expect("the page shows it").html().to_owned())
            .collect();

        tester.click("title").await;

        for (path, html) in paths.iter().zip(&before) {
            tester.assert_updated(path);
            assert_eq!(tester.element(path).unwrap().html(), html, "`{path}` in {language}");
        }
    }
    let mut tester = browser(Some("en"));
    tester.start::<ShopPage>(()).await;
    tester.click("title").await;
    tester
        .assert_text("form:name", "Your name")
        .assert_text("delivery:note", "A note for the courier")
        .assert_text("items:pen:name", "Item pen")
        .assert_text("count", "2 items");
}

#[tokio::test]
async fn a_missing_text_is_an_error_that_names_it() {
    let mut tester = browser(Some("es"));

    tester.start::<BrokenPage>(()).await;

    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("no text `nowhere` for the component at `` in es or en");
}

#[tokio::test]
async fn a_template_writes_its_texts_with_bails_message() {
    let mut tester = browser(Some("en"));

    tester.start::<ShopPage>(()).await;

    tester
        .assert_status(StatusCode::OK)
        .assert_contains("<title>The shop</title>")
        .assert_contains("<h2>The shop</h2>")
        .assert_contains(r#"<p class="intro">Tell us who you are</p>"#)
        .assert_contains("<h3>Delivery</h3>")
        .assert_contains(r#"<p class="hint">Ring twice</p>"#)
        .assert_contains("<footer>Terms &amp; conditions of Bails</footer>")
        .assert_not_contains("bails:message")
        .assert_not_contains("Fill it in");
    assert_eq!(
        tester.html().matches("<i>One of the items</i> ").count(),
        2,
        "every row's message"
    );
}

#[tokio::test]
async fn a_template_s_texts_are_in_the_language_the_browser_asks_for() {
    let mut tester = browser(Some("es-PA"));

    tester.start::<ShopPage>(()).await;

    tester
        .assert_contains("<title>La tienda</title>")
        .assert_contains("<h2>La tienda</h2>")
        .assert_contains(r#"<p class="intro">Díganos quién es</p>"#)
        .assert_contains("<h3>Entrega</h3>")
        .assert_contains(r#"<p class="hint">Toque dos veces</p>"#)
        .assert_contains("<i>Uno de los artículos</i>")
        .assert_contains("<footer>Términos &amp; condiciones de Bails</footer>");
}

#[tokio::test]
async fn a_missing_text_of_a_template_is_an_error_that_names_where_it_is_used() {
    let texts = Texts::builder().add("en", "label = A text").build().unwrap();
    let app = App::builder()
        .mount::<ShopPage>("/shop")
        .mode(Mode::Development)
        .texts(texts)
        .build();
    let mut tester = Tester::new(app);

    tester.start::<ShopPage>(()).await;

    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("at templates/shop.html:3:14: no text `heading` for the component at `` in en");
}

#[test]
fn the_check_finds_the_texts_the_templates_use_that_are_missing() {
    let texts = Texts::builder()
        .add("en", "heading = The shop")
        .add("es", "heading = La tienda\ntitle = Entrega")
        .default_language("en")
        .build()
        .unwrap();

    let error = texts.check().unwrap_err();

    let message = error.message();
    assert!(
        message.starts_with(
            "the languages have different texts:\n\
             en lacks, of the application's texts: `title`\n\
             the templates use texts that are missing:\n\
             templates/parcel.html:1:5 uses the text `title`, missing in en; looked for `title` in `parcel`, `title` \
             in the application's texts\n\
             templates/parcel.html:2:17 uses the text `hint`, missing in en, es; "
        ),
        "{message}"
    );
    assert!(
        message.contains(
            "\ntemplates/shop.html:7:40 uses the text `intro`, missing in en, es; looked for `form-intro` in `shop`, \
             `intro` in `shop`, `intro` in the application's texts\n"
        ),
        "{message}"
    );
    assert!(
        message.contains("\ntemplates/shop.html:9:29 uses the text `each`, missing in en, es; looked for `items-each`"),
        "{message}"
    );
    assert!(!message.contains("`heading`,"), "{message}");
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

#[tokio::test]
async fn a_page_keeps_texts_of_its_template_and_of_the_application_as_it_starts() {
    for (language, message) in [("es", "La tienda: 3 artículos"), ("en", "The shop: 3 items")] {
        let mut tester = browser(Some(language));

        tester.start::<WelcomePage>(()).await;

        tester.assert_status(StatusCode::OK).assert_text("message", message);
    }
}

#[tokio::test]
async fn a_page_without_a_template_finds_the_application_s_texts_as_it_starts() {
    let mut tester = browser(Some("en"));

    tester
        .start::<PlainPage>(Key {
            key: "footer".to_owned(),
        })
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("Terms &amp; conditions of");

    tester
        .start::<PlainPage>(Key {
            key: "heading".to_owned(),
        })
        .await;
    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("no text `heading` for the component at `` in en")
        .assert_contains("when the page implements `DataPage::template`");
}

#[tokio::test]
async fn a_component_renders_in_a_language_of_its_own_with_those_inside_it() {
    let mut tester = browser(Some("en"));

    tester.start::<QuotePage>(()).await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text("form:name", "Su nombre")
        .assert_attribute("form", "lang", "es")
        .assert_text("delivery:street", "Entregar en")
        .assert_attribute("delivery", "lang", "es-PA")
        .assert_contains("<h3>Entrega</h3>")
        .assert_contains("<h2>The shop</h2>")
        .assert_text("items:pen:name", "Item pen");
}

#[tokio::test]
async fn a_handler_and_an_ajax_update_follow_the_language_of_the_component() {
    let mut tester = browser(Some("en"));
    tester.start::<QuotePage>(()).await;

    tester.click("delivery:confirm").await;
    tester.assert_text("message", "La entrega de Bails está confirmada");

    tester.click("title").await;
    tester
        .assert_updated("form:name")
        .assert_text("form:name", "Su nombre")
        .assert_updated("delivery:note")
        .assert_text("delivery:note", "A note for the courier");
}
