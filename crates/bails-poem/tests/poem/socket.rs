//! A smoke test: the application served by Poem on a real socket, and a browser that talks HTTP/1.1 to it.

use http::StatusCode;
use http::header::CONTENT_TYPE;

use bails_poem::RouteExt;
use poem::Route;

use crate::browser::{Browser, serve};
use crate::pages::app;

#[tokio::test]
async fn a_page_is_served_and_clicked_on_a_real_socket() {
    let bails = app("");
    let (address, server) = serve(Route::new().bails(bails)).await;
    let mut browser = Browser::new(address).await;

    let page = browser.get("/counter").await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(page.headers[CONTENT_TYPE], "text/html; charset=utf-8");
    assert!(page.text().contains(">0</span>"), "{}", page.text());

    let answer = browser.click(&page, "/counter", "increment").await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.text());
    let page = browser.get(answer.location()).await;
    assert!(page.text().contains(">1</span>"), "{}", page.text());

    server.stop().await;
}
