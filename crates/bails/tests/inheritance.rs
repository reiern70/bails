//! Markup inheritance (#36): a page's template that extends a layout, which extends another, merged at compile time;
//! the layouts' components in the field `layout`, typed by the layouts' own structs; what the `<bails:head>`s of the
//! layouts, the page and its panels add to the page's head; and the texts of each, the page's first.

mod common;

use bails::{
    App, Component, ComponentExt, ComponentPath, EventContext, Handle, HeadItem, Label, Language, Link, Markup, Mode,
    Page, PageContext, RenderContext, Result, Template, Texts, template,
};
use bails_test::Tester;
use common::render;
use serde::{Deserialize, Serialize};

const FIRST: Handle = Handle::new();

#[template("templates/inheritance/base.html")]
struct Base;

#[template("templates/inheritance/admin.html")]
struct Admin;

#[template("templates/inheritance/orders.html")]
struct OrdersView;

#[template("templates/inheritance/badge.html")]
struct Badge;

#[derive(Serialize, Deserialize)]
struct Orders {
    user: String,
    count: u32,
    /// What the layout's link found as the text `title`.
    said: Option<String>,
}

/// The components of the admin's layouts, which every page that extends `admin.html` builds alike. They carry ids,
/// as the page's heading and the badge's count do, to show the level of their paths.
fn admin() -> Admin<Base<impl Component<Orders>>, impl Component<Orders>> {
    Admin {
        layout: Base {
            user: Label::new(|orders: &Orders| orders.user.clone()).with_markup_id(),
        },
        back: Link::new(|orders: &mut Orders, cx: &mut EventContext<'_>| {
            orders.said = Some(cx.text("title").unwrap_or_else(|error| error.to_string()));
        })
        .with_markup_id(),
    }
}

fn badge() -> impl Component<Orders> {
    Badge {
        count: Label::new(|orders: &Orders| orders.count).with_markup_id(),
    }
}

struct OrdersPage;

impl Page for OrdersPage {
    type Params = ();
    type State = Orders;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Orders> {
        // The page's own texts, then its layouts' (#1867).
        assert_eq!(cx.text("title")?, "Orders");
        assert_eq!(cx.text("back")?, "Back to the shop");
        Ok(Orders {
            user: "Ana".into(),
            count: 2,
            said: None,
        })
    }

    fn template() -> Option<&'static Markup> {
        Some(<OrdersView<Admin<Base<()>, ()>, (), (), (), ()> as Template>::markup())
    }

    fn build(_orders: &Orders) -> Box<dyn Component<Orders>> {
        Box::new(OrdersView {
            layout: admin(),
            heading: Label::new(|orders: &Orders| match &orders.said {
                Some(said) => said.clone(),
                None => format!("{} orders", orders.count),
            })
            .with_markup_id(),
            first: badge().handle(FIRST),
            second: badge(),
            more: Link::new(|orders: &mut Orders, cx: &mut EventContext<'_>| {
                orders.count += 1;
                cx.add(&FIRST);
            }),
        })
    }
}

/// The texts: the page's title overrides the base's.
fn texts() -> Texts {
    Texts::builder()
        .add("en", "brand = Shop")
        .add_template("base", "en", "title = A shop\nfooter = Thanks for shopping")
        .add_template("admin", "en", "back = Back to the shop")
        .add_template("orders", "en", "title = Orders")
        .default_language("en")
        .build()
        .unwrap()
}

fn app(mode: Mode) -> App {
    App::builder()
        .mount::<OrdersPage>("/orders")
        .texts(texts())
        .mode(mode)
        // The tests compare the whole body, without the notice a page shows when JavaScript is off (#835).
        .noscript_notice(false)
        .build()
}

/// The page, in production, which writes no `bails:` attributes, or in development, where the tester finds the
/// components.
async fn orders(mode: Mode) -> Tester {
    let mut tester = Tester::new(app(mode));
    tester.start::<OrdersPage>(()).await;
    tester
}

/// `html` with the version and the key of each link's URL as `…`: `/orders?s=…&amp;e=more.click~…`.
fn links_without_keys(html: &str) -> String {
    let mut out = String::new();
    for (at, part) in html.split("href=\"").enumerate() {
        if at > 0 {
            out.push_str("href=\"");
        }
        let (url, rest) = part.split_at(part.find('"').unwrap_or(0));
        let key = url.find("&amp;e=").and_then(|e| url[e..].find('~').map(|key| e + key));
        match (url.find("?s="), url.find("&amp;e="), key) {
            (Some(s), Some(e), Some(key)) if at > 0 => {
                out.push_str(&url[..s]);
                out.push_str("?s=…");
                out.push_str(&url[e..=key]);
                out.push('…');
            }
            _ => out.push_str(url),
        }
        out.push_str(rest);
    }
    out
}

#[tokio::test]
async fn a_page_renders_through_two_levels_of_layout() {
    let tester = orders(Mode::Production).await;

    let html = tester.html();
    // A link's URL without the client holds the version and a key of the session's (#131): left out here.
    let body = links_without_keys(&html[html.find("<body>").unwrap()..]);
    assert_eq!(
        body,
        "<body>\n<header>Signed in as <span id=\"bails-user\">Ana</span></header>\n\n\
         <nav><a href=\"/orders?s=…&amp;e=back.click~…\" data-bails-on-click id=\"bails-back\">Back to the shop</a></nav>\n\
         <main>\n<h1 id=\"bails-heading\">2 orders</h1>\n<div id=\"bails-first\"><b id=\"bails-first:count\">2</b></div>\n\
         <div><b id=\"bails-second:count\">2</b></div>\n\
         <a href=\"/orders?s=…&amp;e=more.click~…\" data-bails-on-click>One more</a>\n</main>\n\n\
         <footer>Thanks for shopping</footer>\n</body>\n</html>\n",
        "the layouts' ids, the page's and the panels' at the page's level, the texts of each"
    );
    assert!(
        html.starts_with("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n"),
        "{html}"
    );
}

#[tokio::test]
async fn the_heads_of_the_layouts_the_page_and_its_panels_go_into_the_page_s_head_once_each() {
    let tester = orders(Mode::Production).await;

    let html = tester.html();
    let client = format!("<script src=\"{}\" nonce=\"\"></script>", bails::ajax::client_url());
    let head = &html[html.find(&client).unwrap() + client.len()..html.find("</head>").unwrap()];
    assert_eq!(
        head,
        "<title>Orders</title>\
         <link rel=\"stylesheet\" href=\"/base.css\" data-bails-head=\"/base.css\" nonce=\"\">\
         <link rel=\"stylesheet\" href=\"/admin.css\" data-bails-head=\"/admin.css\" nonce=\"\">\
         <meta name=\"robots\" content=\"noindex\">\
         <script type=\"module\" src=\"/orders.js\" data-bails-head=\"/orders.js\" nonce=\"\"></script>\
         <link rel=\"stylesheet\" href=\"/badge.css\" data-bails-head=\"/badge.css\" nonce=\"\">\
         <meta name=\"badges\" content=\"yes\">",
        "from the outermost layout in, then the panels, the badge's once for two badges; the title is the page's text"
    );
    assert_eq!(
        tester.head(),
        [
            HeadItem::style("/base.css"),
            HeadItem::style("/admin.css"),
            HeadItem::script("/orders.js"),
            HeadItem::style("/badge.css"),
        ]
    );
}

#[tokio::test]
async fn an_ajax_answer_brings_the_style_sheets_of_the_panels_it_renders_but_not_their_markup() {
    let mut tester = orders(Mode::Development).await;

    tester.click("more").await;

    tester.assert_updated("first").assert_text("first:count", "3");
    assert_eq!(tester.ajax_answer().unwrap().head, [HeadItem::style("/badge.css")]);
}

#[tokio::test]
async fn a_layout_s_components_take_events_and_find_the_page_s_texts_first() {
    let mut tester = orders(Mode::Development).await;

    tester.set_javascript(false).click("back").await;

    tester.assert_text("heading", "Orders");
}

#[test]
fn the_merged_markup_knows_the_template_it_belongs_to_and_its_layouts() {
    let markup = <OrdersView<Admin<Base<()>, ()>, (), (), (), ()> as Template>::markup();

    let ids: Vec<&str> = markup.children().map(|child| child.id()).collect();
    assert_eq!(ids, ["user", "back", "heading", "first", "second", "more"]);
    assert_eq!(markup.location(), "templates/inheritance/orders.html");
    assert_eq!(
        markup.find("user").unwrap().location(),
        "templates/inheritance/base.html:11:22"
    );
    assert_eq!(
        markup.find("back").unwrap().location(),
        "templates/inheritance/admin.html:11:6"
    );
    let template = markup.find("user").unwrap().template().unwrap();
    assert_eq!(template.location(), "templates/inheritance/orders.html");
    assert_eq!(
        template.layouts(),
        ["templates/inheritance/admin.html", "templates/inheritance/base.html"]
    );
    assert_eq!(
        markup.find("user").unwrap().template_file(),
        "templates/inheritance/orders.html"
    );
}

#[test]
fn a_layout_renders_alone_with_nothing_where_its_child_goes() {
    let base = Base {
        user: Label::new(|orders: &Orders| orders.user.clone()).with_markup_id(),
    };
    let orders = Orders {
        user: "Luis".into(),
        count: 0,
        said: None,
    };
    let texts = texts();
    let mut cx = RenderContext::new(ComponentPath::root(), Mode::Production, &common::Urls)
        .with_texts(&texts, Language::parse("en").unwrap());

    base.render(Markup::empty(), &orders, &mut cx).unwrap();

    assert_eq!(
        cx.head(),
        [HeadItem::style("/base.css")],
        "its own head, its title a text of its own"
    );
    let html = cx.finish();
    assert!(
        html.contains("<span id=\"bails-user\">Luis</span></header>\n\n<footer>Thanks for shopping</footer>"),
        "{html}"
    );
}

#[test]
fn the_check_looks_a_text_up_in_the_page_s_bundle_then_in_its_layouts() {
    texts().check().unwrap();

    let without = Texts::builder()
        .add_template("orders", "en", "title = Orders\nback = Back")
        .default_language("en")
        .build()
        .unwrap();
    let report = without.check().unwrap_err().to_string();

    assert!(
        report.contains(
            "templates/inheritance/base.html:13:9 uses the text `footer`, missing in en; looked for `footer` in \
             `orders`, `footer` in `admin`, `footer` in `base`, `footer` in the application's texts"
        ),
        "{report}"
    );
    assert!(
        report.contains(
            "templates/inheritance/base.html:6:8 uses the text `title`, missing in en; looked for `title` in `base`, \
             `title` in the application's texts"
        ),
        "the layout's own template is checked without the pages: {report}"
    );
    assert!(
        !report.contains("orders.html"),
        "the page's texts are its own: {report}"
    );
}

// A layout without ids: the templates that extend it have no field `layout`.

#[template("templates/inheritance/about.html")]
struct About;

#[test]
fn a_template_that_extends_a_layout_without_ids_has_only_its_own() {
    let about = About {
        note: Label::new(|_: &()| "Since 2026"),
    };

    assert_eq!(
        render(&about, &(), Mode::Production),
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"></head>\n\
         <body><div class=\"frame\"><p>Since 2026</p></div></body>\n</html>\n"
    );
}

// A panel that extends a base panel.

#[template("templates/inheritance/card.html")]
struct Card;

#[template("templates/inheritance/note_card.html")]
struct NoteCard;

#[template("templates/inheritance/notes.html")]
struct Notes;

fn note(text: &'static str) -> impl Component<()> {
    // Ids, to show that the base panel's components are at the panel's level.
    NoteCard {
        layout: Card {
            caption: Label::new(|_: &()| "Note").with_markup_id(),
        },
        text: Label::new(move |_: &()| text).with_markup_id(),
    }
}

#[test]
fn a_panel_extends_a_base_panel() {
    let notes = Notes {
        first: note("Call Ana").with_markup_id(),
        second: note("Pay rent"),
    };

    assert_eq!(
        render(&notes, &(), Mode::Production),
        "<section id=\"bails-first\"><div class=\"card\"><h2 id=\"bails-first:caption\">Note</h2>\
         <p id=\"bails-first:text\">Call Ana</p></div></section>\
         <section><div class=\"card\"><h2 id=\"bails-second:caption\">Note</h2>\
         <p id=\"bails-second:text\">Pay rent</p></div></section>\n"
    );
}
