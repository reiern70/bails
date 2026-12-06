//! A page sends the browser to another page in a browser (#296): an order paid already goes from its `init` to its
//! receipt, and an order deleted since goes from its `load` to the list, also when a reload shows a version of it again,
//! which stays as it was.

use std::sync::atomic::{AtomicBool, Ordering};

use axum::Router;
use bails::{App, Component, DataPage, Label, Link, Loaded, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path};
use serde::{Deserialize, Serialize};

/// Whether the order was deleted, for the one test of this module.
static DELETED: AtomicBool = AtomicBool::new(false);

/// The order paid already.
const PAID: u32 = 8;

#[derive(Serialize, Deserialize)]
struct OrderId {
    id: u32,
}

#[derive(Serialize, Deserialize)]
struct Order {
    id: u32,
    count: u32,
}

#[template("init_redirect_order.html")]
struct OrderView;

struct OrderPage;

impl DataPage for OrderPage {
    type Params = OrderId;
    type State = Order;
    type Data = ();

    async fn init(params: OrderId, cx: &PageContext<'_>) -> Result<Order> {
        if params.id == PAID {
            cx.redirect::<ReceiptPage>(OrderId { id: params.id })?;
        }
        Ok(Order {
            id: params.id,
            count: 0,
        })
    }

    async fn load(_order: &Order, cx: &PageContext<'_>) -> Result<()> {
        if DELETED.load(Ordering::Relaxed) {
            cx.redirect::<ListPage>(())?;
        }
        Ok(())
    }

    fn build(_page: &Loaded<Order, ()>) -> Box<dyn Component<Loaded<Order, ()>>> {
        Box::new(OrderView {
            id: Label::new(|page: &Loaded<Order, ()>| page.id),
            count: Label::new(|page: &Loaded<Order, ()>| page.count),
            add: Link::new(|page: &mut Loaded<Order, ()>, _cx| page.count += 1),
        })
    }
}

#[template("init_redirect_plain.html")]
struct PlainView;

fn plain() -> Box<dyn Component<String>> {
    Box::new(PlainView {
        title: Label::new(|title: &String| title.clone()),
    })
}

struct ReceiptPage;

impl Page for ReceiptPage {
    type Params = OrderId;
    type State = String;

    async fn init(params: OrderId, _cx: &PageContext<'_>) -> Result<String> {
        Ok(format!("Receipt {}", params.id))
    }

    fn build(_title: &String) -> Box<dyn Component<String>> {
        plain()
    }
}

struct ListPage;

impl Page for ListPage {
    type Params = ();
    type State = String;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<String> {
        Ok("Orders".to_owned())
    }

    fn build(_title: &String) -> Box<dyn Component<String>> {
        plain()
    }
}

async fn address(tab: &Tab) -> String {
    tab.eval("location.pathname + location.search").await
}

/// Waits for the page titled `title`, loaded with the client.
async fn on(tab: &Tab, title: &str) {
    tab.wait_for(&format!(
        "document.title === '{title}' && document.readyState === 'complete' && window.Bails !== undefined"
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_order_goes_to_its_receipt_or_to_the_list_and_its_version_stays() {
    let app = App::builder()
        .mount::<OrderPage>("/orders/{id}")
        .mount::<ReceiptPage>("/receipts/{id}")
        .mount::<ListPage>("/orders")
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;

    // An order paid already: its `init` sends the browser to the receipt.
    let tab = browser.open(&server.url(&format!("/orders/{PAID}"))).await;
    on(&tab, "Plain").await;
    assert_eq!(address(&tab).await, format!("/receipts/{PAID}"));
    assert_eq!(tab.text(&by_path("title")).await, format!("Receipt {PAID}"));

    // An order, changed by a click: a version of its own.
    tab.run(&format!("location.href = '{}'", server.url("/orders/7"))).await;
    on(&tab, "Order").await;
    tab.click(&by_path("add")).await;
    tab.wait_for(
        "document.querySelector('p').textContent === 'Order 7: 1' && location.search.includes('s=') \
         && document.readyState === 'complete' && window.Bails !== undefined",
    )
    .await;
    let version = address(&tab).await;

    // Deleted since: a reload of its version goes to the list.
    DELETED.store(true, Ordering::Relaxed);
    tab.run("location.reload()").await;
    on(&tab, "Plain").await;
    assert_eq!(address(&tab).await, "/orders");
    assert_eq!(tab.text(&by_path("title")).await, "Orders");

    // The version stays as it was.
    DELETED.store(false, Ordering::Relaxed);
    tab.run(&format!("location.href = '{}'", server.url(&version))).await;
    on(&tab, "Order").await;
    assert_eq!(tab.text(&by_path("count")).await, "1");
    browser.close().await;
}
