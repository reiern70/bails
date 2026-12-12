//! A page served and clicked on a real socket.

use bails::Mode;
use http::StatusCode;
use http::header::CONTENT_TYPE;

use crate::browser::{Browser, serve};
use crate::pages::app_in;

#[tokio::test]
async fn a_page_is_served_and_clicked_on_a_real_socket() {
    let (address, server) = serve(app_in("", Mode::Development)).await;
    let mut browser = Browser::open(address).await;

    let page = browser.get("/counter").await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(page.headers[CONTENT_TYPE], "text/html; charset=utf-8");
    assert!(page.text().contains(">0</span>"), "{}", page.text());

    let answer = browser.click(&page, "/counter", "increment").await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.text());
    let page = browser.get(answer.location()).await;
    assert!(page.text().contains(">1</span>"), "{}", page.text());

    server.abort();
}
