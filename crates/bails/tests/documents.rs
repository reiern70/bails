//! Components rendered to HTML outside a page (#1124): an email in its reader's language, with whole URLs, from a
//! background job or a handler.

use bails::format::Number;
use bails::{
    App, AppBuilder, Component, EventContext, Label, Language, Link, Mode, Page, PageContext, PageLink, Result, Texts,
    template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/document_mail.html")]
struct MailView;

#[derive(Clone, Serialize, Deserialize)]
struct OrderId {
    id: u32,
}

/// The mail of an order, whose state is its number.
fn mail() -> impl Component<u32> {
    MailView {
        total: Label::new(|_: &u32| Number::from(1234.5)),
        order: PageLink::to::<OrderPage>(|id: &u32| OrderId { id: *id }),
    }
}

#[template("templates/document_page.html")]
struct OrderView;

#[derive(Serialize, Deserialize)]
struct Order {
    id: u32,
    mail: String,
}

struct OrderPage;

impl Page for OrderPage {
    type Params = OrderId;
    type State = Order;

    async fn init(params: OrderId, _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            id: params.id,
            mail: String::new(),
        })
    }

    fn build(_state: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            send: Link::new(|order: &mut Order, cx: &mut EventContext<'_>| {
                let app = cx.extension::<App>().expect("the test gives the application").clone();
                match app.document(&language("es")).render(&mail(), &order.id) {
                    Ok(html) => order.mail = html,
                    Err(error) => cx.fail(error),
                }
            }),
            mail: Label::new(|order: &Order| order.mail.clone()),
        })
    }
}

fn language(tag: &str) -> Language {
    Language::parse(tag).unwrap()
}

fn builder() -> AppBuilder {
    let texts = Texts::builder()
        .add("en", "title = Your order")
        .add("es", "title = Su pedido")
        .default_language("en")
        .build()
        .unwrap();
    App::builder()
        .mount::<OrderPage>("/orders/{id}")
        .texts(texts)
        .mode(Mode::Development)
}

#[test]
fn a_document_speaks_its_language_with_whole_urls_and_no_request() {
    let app = builder()
        .public_origin("https://shop.example")
        .base_path("/shop")
        .language_prefix(true)
        .build();

    let html = app.document(&language("es-ES")).render(&mail(), &7).unwrap();

    for part in [
        r#"<html lang="es">"#,
        "<h1>Su pedido</h1>",
        "<p>1234,5</p>",
        r#"href="https://shop.example/shop/es/orders/7""#,
        r#"href="https://shop.example/shop/terms""#,
    ] {
        assert!(html.contains(part), "no {part} in {html}");
    }
    assert!(!html.contains("bails"), "{html}");
}

#[test]
fn a_language_the_application_lacks_falls_back_and_no_origin_leaves_paths() {
    let html = builder().build().document(&language("fi")).render(&mail(), &7).unwrap();

    assert!(html.contains("<h1>Your order</h1>"), "{html}");
    assert!(html.contains(r#"href="/orders/7""#), "{html}");
}

#[test]
fn a_component_that_takes_events_is_refused() {
    let app = builder().build();
    let order = Order {
        id: 7,
        mail: String::new(),
    };

    let error = app
        .document(&language("en"))
        .render(&*OrderPage::build(&order), &order)
        .unwrap_err();

    assert!(
        error.message().contains("`send` writes the URL of its event `click`"),
        "{error}"
    );
}

#[tokio::test]
async fn a_handler_s_document_takes_nothing_of_its_request() {
    let app = builder().build();
    let mut tester = Tester::new(app.clone()).with_extension(app);

    tester.start::<OrderPage>(OrderId { id: 7 }).await;
    tester.click("send").await;

    let mail = tester.element("mail").unwrap();
    assert!(mail.text().contains("<h1>Su pedido</h1>"), "{}", mail.text());
    assert!(!mail.text().contains("aria-current"), "{}", mail.text());
    tester.assert_visible("send");
}
