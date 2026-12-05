//! The application as a router's fallback, and below a prefix.

use axum::Router;
use axum::http::StatusCode;
use axum::http::header::{CONTENT_TYPE, SET_COOKIE};
use axum::routing::get;
use bails_axum::RouterExt;

use crate::browser::Browser;
use crate::pages::app;

#[tokio::test]
async fn the_router_s_own_routes_come_first_and_the_application_answers_the_rest() {
    let router = Router::new().route("/health", get(|| async { "ok" })).bails(app(""));
    let mut browser = Browser::new(router);

    let health = browser.get("/health").await;
    assert_eq!((health.status, health.text()), (StatusCode::OK, "ok"));

    let page = browser.get("/counter").await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(page.headers[CONTENT_TYPE], "text/html; charset=utf-8");
    assert!(page.headers.contains_key(SET_COOKIE), "a new session");
    assert!(page.text().contains(">0</span>"), "{}", page.text());

    let nowhere = browser.get("/nowhere").await;
    assert_eq!(nowhere.status, StatusCode::NOT_FOUND);
    assert_eq!(
        nowhere.headers[CONTENT_TYPE], "text/html; charset=utf-8",
        "the application's own error page"
    );
}

#[tokio::test]
async fn a_click_goes_through_the_router_and_back() {
    let mut browser = Browser::new(Router::new().bails(app("")));
    let page = browser.get("/counter").await;

    let answer = browser.click(&page, "/counter", "increment").await;

    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    let page = browser.get(answer.location()).await;
    assert!(page.text().contains(">1</span>"), "{}", page.text());
}

/// Checks that the application, with its pages below `/admin`, answers there and keeps the prefix in its URLs.
async fn serves_below_admin(router: Router) {
    let mut browser = Browser::new(router);

    let home = browser.get("/admin").await;
    assert!(home.text().contains(">100</span>"), "{}", home.text());

    let page = browser.get("/admin/counter").await;
    assert!(
        page.text()
            .contains("data-bails-on-click=\"/admin/counter?e=increment.click\"")
            && page.text().contains("href=\"/admin/counter?s="),
        "{}",
        page.text()
    );
    let answer = browser.click(&page, "/admin/counter", "increment").await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert!(
        answer.location().starts_with("/admin/counter?s="),
        "{}",
        answer.location()
    );
    let page = browser.get(answer.location()).await;
    assert!(page.text().contains(">1</span>"), "{}", page.text());

    assert_eq!(browser.get("/admin/nowhere").await.status, StatusCode::NOT_FOUND);

    let client = browser.get(bails::ajax::client_url()).await;
    assert_eq!(client.status, StatusCode::OK, "the page's script, at the site's root");
    assert_eq!(client.headers[CONTENT_TYPE], "text/javascript; charset=utf-8");
}

#[tokio::test]
async fn an_application_below_a_prefix_as_the_fallback() {
    serves_below_admin(Router::new().bails(app("/admin"))).await;
}

#[tokio::test]
async fn an_application_below_a_prefix_beside_another_fallback() {
    let admin = app("/admin");
    let router = Router::new()
        .route_service("/admin", admin.clone())
        .route_service("/admin/{*rest}", admin.clone())
        .route_service("/_bails/{*rest}", admin)
        .fallback(|| async { "the rest of the site" });

    serves_below_admin(router.clone()).await;

    let mut browser = Browser::new(router);
    assert_eq!(browser.get("/counter").await.text(), "the rest of the site");
    assert_eq!(browser.get("/administration").await.text(), "the rest of the site");
}
