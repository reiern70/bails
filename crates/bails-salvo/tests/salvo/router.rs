//! The application as the router of every path, after the site's own routes, below a prefix, and under a base path
//! (#199).

use http::StatusCode;
use http::header::{CONTENT_TYPE, SET_COOKIE};

use salvo_core::{Router, handler};

use crate::browser::{Browser, serve, serve_router};
use crate::pages::app;

#[handler]
async fn healthy() -> &'static str {
    "ok"
}

#[handler]
async fn the_rest() -> &'static str {
    "the rest of the site"
}

#[tokio::test]
async fn the_site_s_own_routes_come_first_and_bails_answers_the_rest() {
    let routes = Router::new()
        .push(Router::with_path("health").get(healthy))
        .push(bails_salvo::router(app("")));
    let (address, server) = serve_router(routes).await;
    let mut browser = Browser::open(address).await;

    let health = browser.get("/health").await;
    assert_eq!((health.status, health.text()), (StatusCode::OK, "ok"));

    let page = browser.get("/counter").await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(page.headers[CONTENT_TYPE], "text/html; charset=utf-8");
    assert!(page.headers.contains_key(SET_COOKIE), "a new session");
    assert!(page.text().contains(">0</span>"), "{}", page.text());

    let answer = browser.click(&page, "/counter", "increment").await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    let page = browser.get(answer.location()).await;
    assert!(page.text().contains(">1</span>"), "{}", page.text());

    let nowhere = browser.get("/nowhere").await;
    assert_eq!(nowhere.status, StatusCode::NOT_FOUND);
    assert_eq!(
        nowhere.headers[CONTENT_TYPE], "text/html; charset=utf-8",
        "the application's own error page"
    );
    server.abort();
}

#[tokio::test]
async fn an_application_below_a_prefix_as_the_router_of_every_path() {
    let (address, server) = serve(app("/admin")).await;
    let mut browser = Browser::open(address).await;

    let home = browser.get("/admin").await;
    assert!(home.text().contains(">100</span>"), "{}", home.text());

    let page = browser.get("/admin/counter").await;
    assert!(
        page.text().contains("href=\"/admin/counter?s=") && page.text().contains("&amp;e=increment.click~"),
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
    server.abort();
}

/// The application of [`app`] under the base path `base` (#199), its pages at their paths within it.
fn under(base: &str) -> bails::App {
    use bails::{App, Mode};
    App::builder()
        .base_path(base)
        .mount::<crate::pages::HomePage>("/")
        .mount::<crate::pages::CounterPage>("/counter")
        .mode(Mode::Development)
        .build()
}

#[tokio::test]
async fn applications_under_base_paths_beside_each_other_and_the_rest_of_the_site() {
    let routes = Router::new()
        .push(bails_salvo::at_base_path(under("/admin")))
        .push(bails_salvo::at_base_path(under("/shop")))
        .push(Router::with_path("{**}").get(the_rest));
    let (address, server) = serve_router(routes).await;
    let mut browser = Browser::open(address).await;

    for (base, other) in [("/admin", "/shop"), ("/shop", "/admin")] {
        for home in [base.to_owned(), format!("{base}/")] {
            let page = browser.get(&home).await;
            assert_eq!(page.status, StatusCode::OK, "{home}");
            assert!(page.text().contains(">100</span>"), "{home}: {}", page.text());
        }
        let page = browser.get(&format!("{base}/counter")).await;
        let text = page.text();
        assert!(text.contains(&format!("href=\"{base}/counter?s=")), "{text}");
        assert!(
            text.contains(&format!("src=\"{base}{}\"", bails::ajax::client_url())),
            "{text}"
        );
        assert!(!text.contains(&format!("\"{other}/")), "{text}");
        let answer = browser.click(&page, &format!("{base}/counter"), "increment").await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER);
        assert!(
            answer.location().starts_with(&format!("{base}/counter?s=")),
            "{}",
            answer.location()
        );
        let page = browser.get(answer.location()).await;
        assert!(page.text().contains(">1</span>"), "{}", page.text());

        let client = browser.get(&format!("{base}{}", bails::ajax::client_url())).await;
        assert_eq!(client.status, StatusCode::OK, "the page's script, below the base path");
        assert_eq!(
            browser.get(&format!("{base}/nowhere")).await.status,
            StatusCode::NOT_FOUND
        );
    }
    for rest in [
        "/",
        "/counter",
        "/administration",
        "/shopping",
        bails::ajax::client_url(),
    ] {
        assert_eq!(browser.get(rest).await.text(), "the rest of the site", "{rest}");
    }
    server.abort();
}

#[tokio::test]
async fn an_application_under_a_base_path_as_the_router_of_every_path() {
    let (address, server) = serve(under("/admin")).await;
    let mut browser = Browser::open(address).await;
    assert_eq!(browser.get("/admin/").await.status, StatusCode::OK);
    let outside = browser.get("/counter").await;
    assert_eq!((outside.status, outside.text()), (StatusCode::NOT_FOUND, "Not Found"));
    server.abort();
}

#[test]
#[should_panic(expected = "the application has no base path")]
fn an_application_without_a_base_path_has_no_routes_under_one() {
    let _ = bails_salvo::at_base_path(app(""));
}
