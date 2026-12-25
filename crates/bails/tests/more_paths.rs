//! One page at several paths (#1121): its URLs stay those of the first, and its events, its link in a menu, its pushes
//! and its access work at each.

use bails::access::{Access, AccessContext, AccessRule};
use bails::https::Https;
use bails::push::{Push, TopicOf};
use bails::state::SESSION_COOKIE;
use bails::{
    App, AppBuilder, Body, Component, ComponentExt, Constant, Handle, Label, Link, Mode, Page, PageContext, PageLink,
    Result, template,
};
use bails_test::{StatusCode, Tester};
use http::Request;
use http::header::LOCATION;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tower_service::Service;

const CLICKS: Handle = Handle::new();

const ORDERS: TopicOf<()> = TopicOf::new("orders");

#[template("templates/more_paths.html")]
struct OrderView;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct OrderId {
    id: u32,
}

#[derive(Serialize, Deserialize)]
struct Order {
    id: u32,
    clicks: u32,
}

struct OrderPage;

impl Page for OrderPage {
    type Params = OrderId;
    type State = Order;

    async fn init(params: OrderId, _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            id: params.id,
            clicks: 0,
        })
    }

    fn build(_: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            id: Label::new(|order: &Order| order.id),
            clicks: Label::new(|order: &Order| order.clicks)
                .handle(CLICKS)
                .subscribe_to(ORDERS),
            add: Link::new(|order: &mut Order, cx| {
                order.clicks += 1;
                cx.add(&CLICKS);
            }),
            seven: PageLink::to::<OrderPage>(Constant(OrderId { id: 7 })),
            eight: PageLink::to::<OrderPage>(Constant(OrderId { id: 8 })),
        })
    }
}

fn app() -> AppBuilder {
    App::builder()
        .mode(Mode::Development)
        .mount::<OrderPage>("/orders/{id}")
        .mount_also::<OrderPage>("/old/{id}/order")
        .mount_also::<OrderPage>("/bestellungen")
}

#[tokio::test]
async fn the_page_answers_at_each_path_and_its_urls_name_the_first() {
    let app = app().build();
    assert_eq!(app.url_of::<OrderPage>(&OrderId { id: 7 }).unwrap(), "/orders/7");
    for url in ["/orders/7", "/old/7/order", "/bestellungen?id=7"] {
        assert_eq!(app.params_of::<OrderPage>(url).unwrap(), OrderId { id: 7 });
        let mut tester = Tester::new(app.clone());
        tester
            .get(url)
            .await
            .assert_page::<OrderPage>()
            .assert_text("id", "7")
            .assert_attribute("eight", "href", "/orders/8");
        tester
            .click("add")
            .await
            .assert_updated("clicks")
            .assert_text("clicks", "1");
        tester.reload().await.assert_text("clicks", "1");
        let path = url.split('?').next().unwrap();
        assert!(tester.url().starts_with(path), "{} stays at {path}", tester.url());
    }
}

#[tokio::test]
async fn without_the_client_the_events_stay_at_the_path_too() {
    let mut tester = Tester::new(app().build());
    tester.set_javascript(false);
    tester.get("/old/7/order").await;
    tester.click("add").await.assert_text("clicks", "1");
    assert!(tester.url().starts_with("/old/7/order"), "{}", tester.url());
}

#[tokio::test]
async fn the_link_to_the_page_shown_is_the_current_one_at_each_path() {
    let mut tester = Tester::new(app().build());
    for url in ["/orders/7", "/old/7/order", "/bestellungen?id=7"] {
        tester
            .get(url)
            .await
            .assert_attribute("seven", "aria-current", "page")
            .assert_no_attribute("eight", "aria-current");
    }
}

#[tokio::test]
async fn the_pushes_reach_the_page_at_each_path() {
    let app = app().build();
    for url in ["/orders/7", "/old/7/order"] {
        let mut tester = Tester::new(app.clone());
        tester.get(url).await;
        assert!(tester.cookie(SESSION_COOKIE).is_some());
        tester.connect().await;
        assert!(tester.is_connected(), "{url}");
        app.pusher().send(ORDERS, Push::new().message(json!("new")));
        tester.receive().await;
    }
}

struct Closed;

impl AccessRule for Closed {
    type Need = ();

    fn page(&self, cx: &AccessContext<'_>) -> Access {
        assert!(cx.is::<OrderPage>());
        Access::Deny
    }
}

#[tokio::test]
async fn the_access_rule_is_asked_at_each_path() {
    let mut tester = Tester::new(app().access_rule(Closed).build());
    for url in ["/orders/7", "/old/7/order", "/bestellungen?id=7"] {
        tester.get(url).await.assert_status(StatusCode::FORBIDDEN);
    }
}

#[test]
#[should_panic(expected = "is not mounted as a page yet")]
fn a_page_is_mounted_before_its_further_paths() {
    App::builder().mount_also::<OrderPage>("/old/{id}").build();
}

#[test]
#[should_panic(expected = "a page is mounted at `/orders/{id}` already")]
fn a_further_path_is_free() {
    app().mount_also::<OrderPage>("/orders/{number}").build();
}

#[tokio::test]
async fn a_page_that_requires_https_does_at_each_path() {
    let app = app()
        .https(Https::host("shop.example"))
        .require_https::<OrderPage>()
        .build();
    for url in ["/orders/7", "/old/7/order", "/bestellungen?id=7"] {
        let request = Request::builder().uri(url).body(Body::empty()).unwrap();
        let answer = app.clone().call(request).await.unwrap();
        assert_eq!(answer.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(answer.headers()[LOCATION], format!("https://shop.example{url}"));
    }
}
