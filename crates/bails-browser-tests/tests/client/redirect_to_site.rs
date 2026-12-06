//! An event's handler sends the browser to another site in a browser (#372): the payment provider's page, on a second
//! origin the application allows. A form posted without the client gets a `303` there, which the page's
//! `form-action 'self'` lets through, as Bails adds the allowed origins to it; a link's click with the client gets the
//! Ajax answer that says so. The other site gets no `Referer` either way, so the page's URL, with its state token,
//! stays with the application.

use axum::Router;
use axum::response::Html;
use axum::routing::get;
use bails::headers::{Csp, Directive, SecurityHeaders};
use bails::{App, Button, Component, Form, Link, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Exchange, Server, Tab, by_path};
use http::header::{LOCATION, REFERER, REFERRER_POLICY};
use http::{Method, StatusCode};

use crate::no_client::without_client;

/// Where the payment provider's page is, which the page's handlers send the browser to.
#[derive(Clone)]
struct Provider(String);

#[template("redirect_to_site.html")]
struct CheckoutView;

struct CheckoutPage;

impl Page for CheckoutPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(CheckoutView {
            pay: Link::new(|_: &mut (), cx| pay(cx, "by-ajax")),
            go: Form::new(checkout_view::Go {
                send: Button::new(|_: &mut (), cx| pay(cx, "without-client")),
            }),
        })
    }
}

/// Sends the browser to the provider's page for the payment `order`.
fn pay(cx: &mut bails::EventContext<'_>, order: &str) {
    let provider = cx.extension::<Provider>().expect("the provider").0.clone();
    if let Err(error) = cx.redirect_to_site(&format!("{provider}/pay?order={order}")) {
        cx.fail(error);
    }
}

/// The payment provider: a page of its own on a second origin, and the application, which allows it, under a policy
/// whose forms post only to the application itself.
async fn servers() -> (Server, String, Router) {
    let provider = Server::start(Router::new().route(
        "/pay",
        get(|| async { Html("<!DOCTYPE html><html><head><title>Paid</title></head><body>Paid</body></html>") }),
    ))
    .await;
    let origin = provider.url("").trim_end_matches('/').to_owned();
    let app = App::builder()
        .mount::<CheckoutPage>("/checkout")
        .redirect_origins([origin.as_str()])
        .security_headers(SecurityHeaders::default().csp(Csp::strict().set(Directive::FormAction, ["'self'"])))
        .mode(Mode::Development)
        .build();
    let router = Router::new()
        .bails(app)
        .layer(axum::Extension(Provider(origin.clone())));
    (provider, origin, router)
}

/// Waits for the provider's page, at `order`, and gives the request the browser made for it.
async fn arrived(tab: &Tab, provider: &Server, origin: &str, order: &str) -> Exchange {
    tab.wait_for(&format!(
        "document.title === 'Paid' && location.origin === '{origin}' && location.search === '?order={order}'"
    ))
    .await;
    let exchanges = provider.exchanges();
    let request = exchanges
        .iter()
        .find(|exchange| exchange.uri == format!("/pay?order={order}"))
        .unwrap_or_else(|| panic!("the provider got no request for {order}: {exchanges:?}"))
        .clone();
    assert_eq!(request.method, Method::GET);
    request
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_form_posted_without_the_client_goes_to_the_allowed_site_and_tells_it_nothing() {
    let (provider, origin, router) = servers().await;
    let server = Server::start(without_client(router)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/checkout")).await;
    tab.wait_for("document.title === 'Checkout' && document.readyState === 'complete'")
        .await;
    assert!(
        tab.eval::<bool>("window.Bails === undefined").await,
        "the page runs without the client"
    );

    tab.click(&by_path("go:send")).await;

    let request = arrived(&tab, &provider, &origin, "without-client").await;
    assert!(request.headers.get(REFERER).is_none(), "{:?}", request.headers);
    let posted = server
        .exchanges()
        .into_iter()
        .find(|exchange| exchange.method == Method::POST)
        .expect("the form's post");
    assert_eq!(posted.status, Some(StatusCode::SEE_OTHER));
    assert_eq!(
        posted.answered_headers[LOCATION],
        format!("{origin}/pay?order=without-client").as_str()
    );
    assert_eq!(posted.answered_headers[REFERRER_POLICY], "no-referrer");
    // The policy's `form-action` held nothing: the browser reported no violation, which would fail the test.
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_click_with_the_client_goes_to_the_allowed_site_and_tells_it_nothing() {
    let (provider, origin, router) = servers().await;
    let server = Server::start(router).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/checkout")).await;
    tab.wait_for("document.title === 'Checkout' && document.readyState === 'complete' && window.Bails !== undefined")
        .await;

    tab.click(&by_path("pay")).await;

    let request = arrived(&tab, &provider, &origin, "by-ajax").await;
    assert!(request.headers.get(REFERER).is_none(), "{:?}", request.headers);
    let ajax = server.wait_for_ajax(1).await;
    assert_eq!(
        ajax[0].answered("redirect"),
        Some(format!("{origin}/pay?order=by-ajax").as_str())
    );
    browser.close().await;
}
