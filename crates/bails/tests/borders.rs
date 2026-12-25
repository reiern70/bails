//! Borders (#943): a component whose template surrounds the markup the using template writes inside its element, whose
//! components are the using template's; its body hidden alone, in forms, Ajax answers, variations and languages.

use bails::form::FeedbackPanel;
use bails::{
    Answer, App, Border, BorderTemplate, Button, Component, ComponentExt, Form, Handle, Label, Link, Mode, Page,
    PageContext, Result, TextField, Texts, Variation, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

const ORDER: Handle = Handle::new();
const SAVED: Handle = Handle::new();

#[template("templates/borders/frame.html")]
struct FrameView;

#[template("templates/borders/order.html")]
struct OrderView;

#[derive(Serialize, Deserialize)]
struct Order {
    open: bool,
    name: String,
    mail: Option<String>,
    cleared: u32,
    saved: u32,
}

/// What `ping` announces.
struct Ping;

struct OrderPage;

impl Page for OrderPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            open: true,
            name: "Ana".into(),
            mail: None,
            cleared: 0,
            saved: 0,
        })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            saved: Label::new(|order: &Order| format!("{} {} {}", order.name, order.saved, order.cleared))
                .handle(SAVED),
            order: Form::new(order_view::Order {
                frame: Border::new(FrameView {
                    toggle: Link::new(|order: &mut Order, cx| {
                        order.open = !order.open;
                        // With the label outside the border, which names a field of its body.
                        cx.add(&ORDER);
                    }),
                    title: Label::new(|_: &Order| "Who & where"),
                    note: FeedbackPanel::new(),
                })
                .with_children(order_view::order::Frame {
                    name: TextField::new(lens!(Order => name)).required(),
                    mail: Label::new(|order: &Order| order.mail.clone().unwrap_or_default())
                        .visible_when(|order: &Order| order.mail.is_some()),
                    clear: Link::new(|order: &mut Order, cx| {
                        order.cleared += 1;
                        cx.add(&SAVED);
                    })
                    .with_resource("count", |_, order: &mut Order, _| Answer::json(&order.cleared))
                    .on_announce(|_: &Ping, order: &mut Order, cx| {
                        order.cleared += 1;
                        cx.add(&SAVED);
                    }),
                })
                .body_visible_when(|order: &Order| order.open)
                .with_markup_id(),
                save: Button::new(|order: &mut Order, _| order.saved += 1),
            })
            .handle(ORDER),
            ping: Link::new(|_: &mut Order, cx| cx.announce(Ping)),
            plain: Border::new(FrameView {
                toggle: Link::new(|_: &mut Order, _| {}),
                title: Label::new(|_: &Order| "Plain"),
                note: Label::new(|_: &Order| ""),
            }),
        })
    }
}

fn texts() -> Texts {
    Texts::builder()
        .add_template("frame", "en", "toggle = Show or hide")
        .add_template("order", "en", "hint = Your name")
        .default_language("en")
        .build()
        .unwrap()
}

async fn order() -> Tester {
    let mut tester = Tester::new(
        App::builder()
            .mount::<OrderPage>("/order")
            .texts(texts())
            .mode(Mode::Development)
            .build(),
    );
    tester.start::<OrderPage>(()).await;
    tester
}

#[tokio::test]
async fn a_border_surrounds_what_its_element_holds_and_brings_its_head() {
    let tester = order().await;

    tester
        .assert_contains("<div class=\"body\">Only <i>text</i></div>")
        .assert_contains("href=\"/frame.css\"")
        .assert_not_contains("Preview")
        .assert_not_contains("bails:body")
        .assert_text("order:frame:title", "Who & where")
        .assert_text("order:frame:toggle", "Show or hide")
        .assert_value("order:frame:name", "Ana")
        .assert_invisible("order:frame:mail");
    let html = tester.html();
    let at = |part: &str| html.find(part).unwrap_or_else(|| panic!("{part}: {html}"));
    assert!(at("Who &amp; where") < at("<div class=\"body\">Your name"), "{html}");
    assert!(at("name=\"frame:name\"") < at("<footer"), "{html}");
    // A label outside names a component of the body.
    let label = html.split("<label ").nth(1).expect("the label");
    assert!(label.contains("for=\"bails-order:frame:name\""), "{label}");
}

#[tokio::test]
async fn the_fields_links_and_feedback_inside_and_around_work_with_and_without_javascript() {
    for javascript in [true, false] {
        let mut tester = order().await;
        tester.set_javascript(javascript);

        tester.form("order").fill("frame:name", "Eva").submit_with("save").await;
        tester.assert_text("saved", "Eva 1 0");
        tester.click("order:frame:clear").await;
        tester.assert_text("saved", "Eva 1 1");

        tester.form("order").fill("frame:name", "").submit_with("save").await;
        tester
            .assert_feedback("order:frame:note", &["name is required."])
            .assert_attribute("order:frame:name", "aria-invalid", "true");
    }
}

#[tokio::test]
async fn a_hidden_body_renders_nothing_and_takes_no_events_nor_input() {
    let mut tester = order().await;
    let count = |tester: &Tester| format!("{}&r=order:frame:clear.count", tester.url());
    tester.click("ping").await.assert_text("saved", "Ana 0 1");
    let fetched = tester.fetch_url(count(&tester)).await;
    assert_eq!(fetched.json::<u32>(), 1);

    tester.click("order:frame:toggle").await;
    tester
        .assert_updated("order:frame")
        .assert_invisible("order:frame:name")
        .assert_visible("order:frame:title")
        .assert_contains("<div class=\"body\"></div>")
        .assert_not_contains("Your name")
        .assert_not_contains("for=\"bails-order:frame:name\"");

    // A resource asked for anyway is refused, and an announcement is not heard.
    let refused = tester.fetch_url(count(&tester)).await;
    assert_eq!(refused.status(), StatusCode::FORBIDDEN, "{}", refused.text());
    tester.click("ping").await.assert_text("saved", "Ana 0 1");

    // The required field is not asked for, and what is sent for it is left alone.
    let mut tester = order().await;
    tester.click("order:frame:toggle").await;
    tester
        .fire_with("order", "submit", &[("frame:name", "Mallory"), ("save", "")])
        .await;
    tester.assert_text("saved", "Ana 1 0");

    tester.click("order:frame:toggle").await;
    tester.assert_visible("order:frame:name");
}

#[template("templates/borders/box.html")]
struct BoxView;

#[template("templates/borders/tag.html")]
struct Tag;

#[template("templates/borders/boxes.html")]
struct BoxesView;

struct BoxesPage;

impl Page for BoxesPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(BoxesView {
            r#box: Border::new(BoxView {
                title: Label::new(|(): &()| "T"),
            })
            .with_children(boxes_view::Box {
                tag: Tag {
                    text: Label::new(|(): &()| "one"),
                },
            }),
            wide: Border::new(BoxView {
                title: Tag {
                    text: Label::new(|(): &()| "T"),
                },
            })
            .variation(Variation::new("wide").unwrap())
            .with_children(boxes_view::Wide {
                tag: Tag {
                    text: Label::new(|(): &()| "two"),
                },
            }),
        })
    }
}

#[tokio::test]
async fn a_border_takes_its_form_in_a_language_and_in_a_variation_which_is_not_its_bodys() {
    let app = || {
        App::builder()
            .mount::<BoxesPage>("/")
            .texts(
                Texts::builder()
                    .add("en", "a = A")
                    .add("es", "a = A")
                    .default_language("en")
                    .build()
                    .unwrap(),
            )
            .build()
    };
    let wide = "<p><span><em>two</em></span> (<b><strong>T</strong></b>)</p>";

    let mut tester = Tester::new(app());
    tester.start::<BoxesPage>(()).await;
    tester
        .assert_contains("<p><b>T</b>: <span><em>one</em></span></p>")
        .assert_contains(wide);

    let mut tester = Tester::new(app());
    tester.set_header(ACCEPT_LANGUAGE, "es");
    tester.start::<BoxesPage>(()).await;
    tester
        .assert_contains("<p><i>T</i>: <span><em>one</em></span></p>")
        .assert_contains(wide);
}

#[template("templates/borders/clash.html")]
struct ClashView;

struct ClashPage;

impl Page for ClashPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(ClashView {
            r#box: Border::new(BoxView {
                title: Label::new(|(): &()| "border"),
            })
            .with_children(clash_view::Box {
                title: Label::new(|(): &()| "page"),
            }),
        })
    }
}

#[tokio::test]
async fn an_id_of_the_border_inside_its_element_is_an_error_that_names_both() {
    let mut tester = Tester::new(App::builder().mount::<ClashPage>("/").mode(Mode::Development).build());
    tester.start::<ClashPage>(()).await;
    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("bails:id `title` at templates/borders/clash.html:1:25 is the border")
        .assert_contains("templates/borders/box.html:1:15");
}

#[test]
fn the_markup_of_a_border_knows_its_template() {
    let markup = <FrameView<(), (), ()> as BorderTemplate>::markup();
    assert_eq!(markup.template_file(), "templates/borders/frame.html");
    assert_eq!(
        markup.children().map(|child| child.id()).collect::<Vec<_>>(),
        ["toggle", "title", "note"]
    );
}
