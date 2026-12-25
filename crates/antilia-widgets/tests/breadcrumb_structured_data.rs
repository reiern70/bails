//! The breadcrumb's trail as structured data for search engines (#1530), in the head of stateless and stored pages.

use antilia_widgets::{Breadcrumb, Crumb, WidgetTextsExt, WidgetsExt};
use bails::head::HeadItem;
use bails::{App, AppBuilder, Component, ComponentExt, Handle, Mode, Page, PageContext, Result, Texts, template};
use bails_test::Tester;
use http::StatusCode;
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const TRAIL: Handle = Handle::new();

const OPENING: &str = r#"<script type="application/ld+json""#;

#[template("templates/breadcrumb_structured_data.html")]
struct TrailView;

#[derive(Default, Serialize, Deserialize)]
struct Trail {
    #[serde(default)]
    kind: String,
}

fn crumbs(trail: &Trail) -> Vec<Crumb> {
    match trail.kind.as_str() {
        "links" => vec![Crumb::link("home", "/"), Crumb::link("shop", "?kind=shop")],
        "events" => vec![Crumb::event("home"), Crumb::event("shop"), Crumb::text("home")],
        "empty" => Vec::new(),
        _ => vec![
            Crumb::link("home", "/"),
            Crumb::link("shop", "/shop?a=1&b=2"),
            Crumb::link("home", "/secret").enabled(false),
            Crumb::text("home").labelled("Nowhere"),
            Crumb::link("home", "/shop/sale").labelled("</script><b>"),
            Crumb::text("shop"),
        ],
    }
}

/// The page of a trail; stateless when `STATELESS`.
struct TrailPage<const STATELESS: bool>;

impl<const STATELESS: bool> Page for TrailPage<STATELESS> {
    type Params = Trail;
    type State = Trail;

    async fn init(params: Trail, _cx: &PageContext<'_>) -> Result<Trail> {
        Ok(params)
    }

    fn build(_trail: &Trail) -> Box<dyn Component<Trail>> {
        let trail = Breadcrumb::new(crumbs).max_items(2).structured_data();
        Box::new(TrailView {
            trail: if STATELESS {
                Box::new(trail.handle(TRAIL)) as Box<dyn Component<Trail>>
            } else {
                Box::new(
                    trail
                        .on_crumb(|trail: &mut Trail, _, cx| {
                            trail.kind = "links".to_owned();
                            cx.add(&TRAIL);
                        })
                        .handle(TRAIL),
                )
            },
            plain: Breadcrumb::new(crumbs).enabled_when(|_: &Trail| false),
        })
    }

    fn stateless() -> bool {
        STATELESS
    }
}

fn builder() -> AppBuilder {
    let texts = Texts::builder()
        .add("en", "home = Home\nshop = Shop\n")
        .add("es", "home = Inicio\nshop = Tienda\n")
        .widget_texts(&["en", "es"])
        .default_language("en")
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<TrailPage<true>>("/trail")
        .mount::<TrailPage<false>>("/kept")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
}

fn configured() -> App {
    builder().public_origin("https://shop.example").build()
}

async fn page(app: App, url: &str, language: &str) -> Tester {
    let mut tester = Tester::new(app);
    tester.set_header(ACCEPT_LANGUAGE, language);
    tester.get(url).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The structured data of the page, one value for each block.
fn data(html: &str) -> Vec<Value> {
    html.split(OPENING)
        .skip(1)
        .map(|rest| {
            let text = rest.split_once('>').expect("the tag ends").1;
            let text = text.split_once("</script>").expect("the element ends").0;
            serde_json::from_str(text).expect("it is JSON")
        })
        .collect()
}

fn list(items: &Value) -> Vec<Value> {
    vec![json!({ "@context": "https://schema.org", "@type": "BreadcrumbList", "itemListElement": items })]
}

#[tokio::test]
async fn the_head_of_a_stateless_page_has_every_crumb_that_leads_to_a_page_and_the_last() {
    let tester = page(configured(), "/trail", "es").await;
    let html = tester.html();

    assert_eq!(
        data(html),
        list(&json!([
            { "@type": "ListItem", "position": 1, "name": "Inicio", "item": "https://shop.example/" },
            { "@type": "ListItem", "position": 2, "name": "Tienda", "item": "https://shop.example/shop?a=1&b=2" },
            { "@type": "ListItem", "position": 3, "name": "</script><b>", "item": "https://shop.example/shop/sale" },
            { "@type": "ListItem", "position": 4, "name": "Tienda" },
        ]))
    );
    let head = html.split_once("</head>").expect("the page has a head").0;
    assert!(head.contains(OPENING), "{html}");
}

#[tokio::test]
async fn the_last_crumb_has_its_address_when_it_links_to_a_page() {
    let tester = page(configured(), "/trail?kind=links", "en").await;

    assert_eq!(
        data(tester.html()),
        list(&json!([
            { "@type": "ListItem", "position": 1, "name": "Home", "item": "https://shop.example/" },
            { "@type": "ListItem", "position": 2, "name": "Shop", "item": "https://shop.example/trail?kind=shop" },
        ]))
    );
}

#[tokio::test]
async fn an_empty_trail_or_an_application_without_an_origin_adds_nothing() {
    let empty = page(configured(), "/trail?kind=empty", "en").await;
    assert_eq!(data(empty.html()), Vec::<Value>::new());

    let unknown = page(builder().build(), "/trail", "en").await;
    assert_eq!(data(unknown.html()), Vec::<Value>::new());
}

#[tokio::test]
async fn event_crumbs_are_left_out_and_an_ajax_update_adds_nothing() {
    let mut tester = page(configured(), "/kept?kind=events", "en").await;
    assert_eq!(
        data(tester.html()),
        list(&json!([{ "@type": "ListItem", "position": 1, "name": "Home" }]))
    );

    tester.click("trail:0").await;
    tester.assert_updated("trail");
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert!(!answer.head.iter().any(HeadItem::is_data), "{:?}", answer.head);
}
