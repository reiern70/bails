//! Templates and assets in other languages (#245).

use bails::asset::Asset;
use bails::{
    App, AppBuilder, Component, ComponentExt, Handle, Label, Language, Link, Markup, Mode, Page, PageContext,
    RenderContext, Result, Template, Texts, template,
};
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();
const NOTE: Handle = Handle::new();
const OFFER: Handle = Handle::new();
const TOTAL: Handle = Handle::new();

#[template("templates/languages/layout.html")]
struct Layout;

#[template("templates/languages/shop.html")]
struct ShopView;

#[template("templates/languages/card.html")]
struct Card;

#[template("templates/languages/plain.html")]
struct Plain;

/// A flag, with its Spanish form `flag.es.svg` and that one's minified form; `flag.old.svg` is no form.
static FLAG: Asset = bails::asset!("assets/flag.svg");

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    count: u32,
}

struct ShopPage;

impl Page for ShopPage {
    type Params = ();
    type State = Shop;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    fn build(_shop: &Shop) -> Box<dyn Component<Shop>> {
        Box::new(ShopView {
            layout: Layout {
                user: Label::new(|_: &Shop| "Ana"),
            },
            count: Label::new(|shop: &Shop| shop.count.to_string()).handle(COUNT),
            more: Link::new(|shop: &mut Shop, cx| {
                shop.count += 1;
                cx.add(&COUNT);
            }),
            spanish: Link::new(|shop: &mut Shop, cx| {
                shop.count += 1;
                cx.set_language(Language::parse("es"));
                cx.add(&COUNT);
            }),
            card: Card { label: Flag },
            pick: shop_view::Item {
                name: Label::new(|_: &Shop| "tea"),
            },
        })
    }
}

/// A component that writes the URL of the flag, in the page's language.
struct Flag;

impl Component<Shop> for Flag {
    fn render(&self, markup: &Markup, _shop: &Shop, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.open_tag(markup);
        let url = cx.url_of_asset(&FLAG);
        cx.out().text(&url);
        cx.close_tag(markup);
        Ok(())
    }
}

#[template("templates/languages/quote.html")]
struct QuoteView;

#[template("templates/languages/offer.html")]
struct Offer;

#[template("templates/languages/tally.html")]
struct Tally;

/// An offer in the customer's language, and the same in the page's (#954).
#[derive(Serialize, Deserialize)]
struct Quote {
    customer: Option<String>,
    count: u32,
}

struct QuotePage;

/// An offer whose link updates its note and its total.
fn offer() -> impl Component<Quote> + 'static {
    Offer {
        note: Label::new(|quote: &Quote| quote.count.to_string()).handle(NOTE),
        more: Link::new(|quote: &mut Quote, cx| {
            quote.count += 1;
            cx.add(&NOTE);
            cx.add(&TOTAL);
        }),
        tally: Tally {
            total: Label::new(|quote: &Quote| quote.count.to_string()).handle(TOTAL),
        },
    }
}

impl Page for QuotePage {
    type Params = ();
    type State = Quote;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Quote> {
        Ok(Quote {
            customer: Some("es-PA".to_owned()),
            count: 0,
        })
    }

    fn build(_quote: &Quote) -> Box<dyn Component<Quote>> {
        Box::new(QuoteView {
            offer: offer()
                .language(|quote: &Quote| quote.customer.as_deref().and_then(Language::parse))
                .handle(OFFER),
            plain: offer(),
            reset: Link::new(|quote: &mut Quote, cx| {
                quote.customer = Some("en".to_owned());
                cx.add_inside(&OFFER, "tally:total");
            }),
        })
    }
}

/// The texts, with `promo`, which only `shop.es.html` uses, when `promo` says so.
fn texts_with(promo: bool) -> Texts {
    let promo = |text: &str| {
        if promo {
            format!("\npromo = {text}")
        } else {
            String::new()
        }
    };
    Texts::builder()
        .add("en", "title = Shop")
        .add("es", "title = Tienda")
        .add("fr", "title = Boutique")
        .add_template("shop", "en", format!("heading = The shop{}", promo("Offers")))
        .add_template("shop", "es", format!("heading = La tienda{}", promo("Ofertas")))
        .add_template("shop", "fr", format!("heading = La boutique{}", promo("Promotions")))
        .add_template("card", "en", "note = A card")
        .add_template("card", "es", "note = Una tarjeta")
        .add_template("card", "fr", "note = Une carte")
        .default_language("en")
        .build()
        .expect("the texts read")
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<ShopPage>("/")
        .mount::<QuotePage>("/quote")
        .texts(texts_with(true))
        .asset(&FLAG)
        .mode(Mode::Development)
}

/// A tester whose browser asks for `accept_language`.
fn tester(accept_language: &str) -> Tester {
    let mut tester = Tester::new(builder().build());
    tester.set_header(ACCEPT_LANGUAGE, accept_language);
    tester
}

#[tokio::test]
async fn a_request_takes_the_form_of_its_language() {
    let mut english = tester("en");
    english.start::<ShopPage>(()).await;
    english.assert_status(StatusCode::OK);
    english.assert_contains("<h1 class=\"shop-en\">The shop</h1>");
    english.assert_contains(&format!(
        "<p id=\"count-en\" bails:id=\"count\" bails:path=\"count\" bails:handle=\"{}\">0</p>",
        COUNT.name()
    ));
    english.assert_contains("<nav class=\"menu\" bails:id=\"user\" bails:path=\"user\">Ana</nav>");
    english.assert_contains("<p class=\"card-en\">A card");
    english.assert_contains("<b class=\"item-en\" bails:id=\"name\" bails:path=\"pick:name\">tea</b>");

    // Spanish takes `shop.es.html`, with the texts of the template's own bundle, `shop`, and the card's and the
    // fragment's forms.
    let mut spanish = tester("es");
    spanish.start::<ShopPage>(()).await;
    spanish.assert_contains("<h1 class=\"shop-es\">La tienda</h1>");
    spanish.assert_contains("<small>Ofertas</small>");
    spanish.assert_contains(&format!(
        "<span id=\"count-es\" bails:id=\"count\" bails:path=\"count\" bails:handle=\"{}\">0</span>",
        COUNT.name()
    ));
    spanish.assert_contains("<button type=\"button\"");
    spanish.assert_contains("<nav class=\"menu\" bails:id=\"user\"");
    spanish.assert_contains("<p class=\"card-es\">Una tarjeta");
    spanish.assert_contains("<i class=\"item-es\" bails:id=\"name\" bails:path=\"pick:name\">tea</i>");
    spanish.assert_not_contains("-en\"");

    // Spanish of Panama takes `shop.es-PA.html`, and the card's Spanish form, as it has none for Panama.
    let mut panama = tester("es-PA");
    panama.start::<ShopPage>(()).await;
    panama.assert_contains("<h1 class=\"shop-es-PA\">La tienda</h1>");
    panama.assert_contains("<span id=\"count-es-PA\" bails:id=\"count\"");
    panama.assert_contains("<p class=\"card-es\">Una tarjeta");
    panama.assert_contains("<i class=\"item-es-PA\" bails:id=\"name\"");

    // French takes the layout's form, and the template's own file, which has none.
    let mut french = tester("fr");
    french.start::<ShopPage>(()).await;
    french.assert_contains("<nav class=\"menu-fr\" bails:id=\"user\"");
    french.assert_contains("<h1 class=\"shop-en\">La boutique</h1>");
    french.assert_contains("<title>Boutique</title>");

    // A language the application does not speak is answered in its default one, with its own files.
    let mut german = tester("de");
    german.start::<ShopPage>(()).await;
    german.assert_contains("<h1 class=\"shop-en\">The shop</h1>");
}

#[tokio::test]
async fn an_ajax_update_renders_the_form_the_page_shows() {
    let mut panama = tester("es-PA");
    panama.start::<ShopPage>(()).await;
    panama.click("more").await;
    let answer = panama.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.updates.len(), 1);
    let html = &answer.updates[0].html;
    assert_eq!(answer.updates[0].id, "count-es-PA", "{html}");
    assert!(
        html.starts_with("<span id=\"count-es-PA\"") && html.ends_with(">1</span>"),
        "{html}"
    );
}

#[tokio::test]
async fn an_ajax_update_after_a_change_of_the_language_renders_the_new_ones_form() {
    let mut tester = tester("en");
    tester.start::<ShopPage>(()).await;
    tester.assert_contains("<p id=\"count-en\" bails:id=\"count\"");

    // A change of the language renders the whole page anew, in the form of the new language.
    tester.click("spanish").await;
    tester.assert_contains("<h1 class=\"shop-es\">La tienda</h1>");
    tester.assert_contains("<span id=\"count-es\" bails:id=\"count\"");

    // And the Ajax updates that follow render the components of that form.
    tester.click("more").await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    let html = &answer.updates[0].html;
    assert_eq!(answer.updates[0].id, "count-es", "{html}");
    assert!(
        html.starts_with("<span id=\"count-es\"") && html.ends_with(">2</span>"),
        "{html}"
    );
}

#[tokio::test]
async fn a_component_in_a_language_of_its_own_takes_the_forms_of_it_with_those_inside_it() {
    let mut english = tester("en");
    english.start::<QuotePage>(()).await;
    english.assert_status(StatusCode::OK);
    english.assert_contains("<h2 class=\"offer-es\">Oferta</h2>");
    english.assert_contains("<i class=\"tally-es\">Total</i>");
    english.assert_contains(&format!(
        "<span id=\"total-es\" bails:id=\"total\" bails:path=\"offer:tally:total\" bails:handle=\"{}\">0</span>",
        TOTAL.name()
    ));
    english.assert_contains("<h2 class=\"offer-en\">Offer</h2>");
    english.assert_contains(&format!(
        "<p id=\"total-en\" bails:id=\"total\" bails:path=\"plain:tally:total\" bails:handle=\"{}\">0</p>",
        TOTAL.name()
    ));
}

#[tokio::test]
async fn an_ajax_update_inside_a_component_in_its_own_language_renders_the_form_the_page_shows() {
    let mut tester = tester("en");
    tester.start::<QuotePage>(()).await;

    tester.click("offer:more").await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    let html: Vec<&str> = answer.updates.iter().map(|update| update.html.as_str()).collect();
    assert!(html[0].starts_with("<em ") && html[0].ends_with(">1</em>"), "{html:?}");
    assert_eq!(answer.updates[1].id, "total-es", "{html:?}");
    assert!(
        html[1].starts_with("<span ") && html[1].ends_with(">1</span>"),
        "{html:?}"
    );

    // The same panel without a language keeps the page's.
    tester.click("plain:more").await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert!(answer.updates[0].html.starts_with("<p "), "{}", answer.updates[0].html);
    assert_eq!(answer.updates[1].id, "total-en");

    // And the form follows the language the state gives.
    tester.click("reset").await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.updates[0].id, "total-en");
}

#[tokio::test]
async fn a_component_in_the_default_language_takes_its_own_form_on_a_page_in_another() {
    let mut spanish = tester("es");
    spanish.start::<QuotePage>(()).await;
    spanish.click("reset").await;
    let answer = spanish.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.updates[0].id, "total-en");

    spanish.click("plain:more").await;
    let answer = spanish.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.updates[1].id, "total-es");
}

#[tokio::test]
async fn a_heads_asset_and_a_components_asset_take_their_form_in_the_language() {
    let english = Language::parse("en").unwrap();
    let panama = Language::parse("es-PA").unwrap();
    let es = FLAG.in_language(&panama);
    assert_ne!(es.url(), FLAG.url());
    assert!(es.name().ends_with("/assets/flag.es.svg"), "{}", es.name());
    assert_ne!(es.integrity(), FLAG.integrity());
    assert!(std::ptr::eq(FLAG.in_language(&english), &FLAG));
    let forms: Vec<&str> = FLAG.forms().map(|(_, tag, _)| tag).collect();
    assert_eq!(forms, ["es"], "neither flag.old.svg nor flag.es.min.svg is a form");

    let mut tester = tester("es");
    tester.start::<ShopPage>(()).await;
    tester.assert_contains(es.url());
    tester.assert_not_contains(FLAG.url());
    // The head's `bails:asset="shop.css"` takes `shop.es.css`, served as an asset of its own.
    let page = tester.html().to_owned();
    let href = page
        .split("href=\"")
        .filter_map(|rest| rest.split('"').next())
        .find(|href| href.contains("/shop.es-"))
        .unwrap_or_else(|| panic!("the Spanish style sheet in {page}"))
        .to_owned();
    assert!(!page.contains("/shop-"), "{page}");
    tester.get(&href).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains("crimson");

    // In production, the form is written and served as its minified form.
    let mut tester = Tester::new(builder().mode(Mode::Production).build());
    tester.set_header(ACCEPT_LANGUAGE, "es");
    tester.start::<ShopPage>(()).await;
    tester.assert_contains(es.url());
    tester.get(es.url()).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains("<text>Tienda</text></svg>\n");
}

#[test]
fn the_texts_the_forms_use_are_checked() {
    texts_with(true)
        .check()
        .expect("every text a template or its forms use is there");
    let error = texts_with(false).check().unwrap_err().to_string();
    assert!(error.contains("promo"), "the key only shop.es.html uses: {error}");
}

#[test]
fn a_template_without_forms_costs_nothing_more() {
    // No table of forms, and its struct gives the markup the macro wrote, without looking at any language.
    let markup = <Plain<()> as Template>::markup();
    assert!(markup.template().unwrap().forms().is_none());
    assert!(std::ptr::eq(markup, <Plain<()> as Template>::markup()));
    let forms = <ShopView<Layout<()>, (), (), (), (), ()> as Template>::markup()
        .template()
        .unwrap()
        .forms()
        .unwrap();
    assert_eq!(forms.keys().collect::<Vec<_>>(), ["es", "es-PA", "fr"]);
    // The card's form in Spanish, and the shop's fragment's forms, `shop.old.html` and `shop.bak.html` none of them.
    let card = <Card<()> as Template>::markup().template().unwrap().forms().unwrap();
    assert_eq!(card.keys().collect::<Vec<_>>(), ["es"]);
    let item = <shop_view::Item<()> as Template>::markup()
        .template()
        .unwrap()
        .forms()
        .unwrap();
    assert_eq!(item.keys().collect::<Vec<_>>(), ["es", "es-PA", "fr"]);
}
