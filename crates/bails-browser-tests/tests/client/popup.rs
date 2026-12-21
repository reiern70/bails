//! A link that opens a popup window (#1143): of the size asked, which the next click shows again; and what closes it
//! (#1395).

use axum::Router;
use bails::headers::{Csp, SecurityHeaders};
use bails::popup::Popup;
use bails::{
    App, Button, Component, ComponentExt, Constant, Form, Mode, Page, PageContext, PageLink, Result, TextField,
    template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path};
use serde::{Deserialize, Serialize};

#[template("popup.html")]
struct LinkView;

struct LinkPage;

impl Page for LinkPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(LinkView {
            link: PageLink::to::<LinkPage>(Constant(())).opens_popup(Popup::new("help").size(500, 400)),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_link_opens_its_window_once_with_its_size() {
    let app = App::builder()
        .mount::<LinkPage>("/links")
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch_unsized().await;
    let tab = browser.open(&server.url("/links")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    // Each window the page opens, as the browser gives it.
    tab.run("window.opened = []; const open = window.open; window.open = (...how) => { const one = open.apply(window, how); window.opened.push(one); return one; };")
        .await;
    tab.click(&by_path("link")).await;
    tab.wait_for("window.opened.length === 1 && window.opened[0].location.pathname === '/links'")
        .await;
    // The window's frame comes on top of the height, and the bar of a driven browser takes some of it.
    tab.wait_for("window.opened[0].outerWidth === 500 && window.opened[0].outerHeight >= 400 && window.opened[0].outerHeight < 480")
        .await;
    assert_eq!(tab.eval::<String>("window.opened[0].name").await, "help");
    tab.run(&format!("document.querySelector({:?}).click()", by_path("link")))
        .await;
    tab.wait_for("window.opened.length === 2 && window.opened[0] === window.opened[1]")
        .await;
    browser.close().await;
}

#[template("popup_order.html")]
struct OrderView;

#[derive(Default, Serialize, Deserialize)]
struct Order {
    name: String,
}

struct OrderPage;

impl Page for OrderPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order::default())
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            close: PageLink::to::<OpenerPage>(Constant(())).closes_popup(),
            form: Form::new(order_view::Form {
                name: TextField::new(bails::lens!(Order => name)).required(),
                save: Button::new(|_: &mut Order, cx| cx.close_popup::<OpenerPage>(()).unwrap()),
            }),
        })
    }
}

struct OpenerPage;

impl Page for OpenerPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(LinkView {
            link: PageLink::to::<OrderPage>(Constant(()))
                .opens_popup(Popup::new("order").publishes_closed("/orders/closed")),
        })
    }
}

const READY: &str = "window.Bails !== undefined && document.readyState === 'complete'";

/// Opens the order's window from `opener`, which counts its closings in `window.closings`.
async fn order(browser: &Browser, opener: &Tab) -> Tab {
    let popup = browser
        .opened_by(
            opener,
            &format!("document.querySelector({:?}).click()", by_path("link")),
        )
        .await;
    popup.wait_for(READY).await;
    popup
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_link_and_a_saved_form_close_their_window_and_its_opener_hears() {
    let app = App::builder()
        .mount::<OpenerPage>("/orders")
        .mount::<OrderPage>("/order")
        .security_headers(SecurityHeaders::default().csp(Csp::strict()))
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let opener = browser.open(&server.url("/orders")).await;
    opener.wait_for(READY).await;
    opener
        .run("window.closings = []; Bails.Event.subscribe('/orders/closed', (event, name) => { window.closings.push(name); });")
        .await;

    let popup = order(&browser, &opener).await;
    popup
        .run(&format!(
            "setTimeout(() => document.querySelector({:?}).click())",
            by_path("close")
        ))
        .await;
    opener.wait_for("window.closings.join() === 'order'").await;

    // Refused, the form stays; saved, its window goes.
    let popup = order(&browser, &opener).await;
    popup.click(&by_path("form:save")).await;
    // The refusal loads the page again: what is typed before that goes with the page it was typed in (#1441).
    popup
        .wait_for(&format!(
            "{READY} && document.querySelector({:?}).ariaInvalid === 'true'",
            by_path("form:name")
        ))
        .await;
    popup.type_into(&by_path("form:name"), "Ana").await;
    assert_eq!(opener.eval::<usize>("window.closings.length").await, 1);
    popup
        .run(&format!(
            "setTimeout(() => document.querySelector({:?}).click())",
            by_path("form:save")
        ))
        .await;
    opener.wait_for("window.closings.join() === 'order,order'").await;

    // A tab of the user's goes to the page named.
    let tab = browser.open(&server.url("/order")).await;
    tab.wait_for(READY).await;
    tab.click(&by_path("close")).await;
    tab.wait_for("location.pathname === '/orders'").await;
    let tab = browser.open(&server.url("/order")).await;
    tab.wait_for(READY).await;
    tab.type_into(&by_path("form:name"), "Ana").await;
    tab.click(&by_path("form:save")).await;
    tab.wait_for("location.pathname === '/orders'").await;
    browser.close().await;
}
