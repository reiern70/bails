//! A URL with a slash at its end goes to the page mounted without it (#1147).

use bails::lifecycle::Mapped;
use bails::resource::{Answer, ResourceContext};
use bails::{App, AppBuilder, Component, Container, Page, PageContext, Resource, Result, Texts};
use bytes::Bytes;
use http::header::LOCATION;
use http::{Method, Request, StatusCode};
use http_body_util::Full;
use serde::{Deserialize, Serialize};
use tower_service::Service;

#[derive(Serialize, Deserialize)]
struct Slug {
    slug: Option<String>,
}

struct OrdersPage;

impl Page for OrdersPage {
    type Params = Slug;
    type State = ();

    async fn init(_params: Slug, _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(Container::empty())
    }
}

struct Feed;

impl Resource for Feed {
    type Params = ();

    async fn respond(_params: (), _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::text("feed"))
    }
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<OrdersPage>("/orders")
        .mount_resource::<Feed>("/feed.txt")
}

/// The status `app` answers `url` with, and where it sends the browser.
async fn ask(app: &mut App, method: Method, url: &str) -> (StatusCode, Option<String>) {
    let request = Request::builder().method(method).uri(url).header("host", "app.test");
    let response = app.call(request.body(Full::new(Bytes::new())).unwrap()).await.unwrap();
    let location = response.headers().get(LOCATION);
    let location = location.map(|location| location.to_str().unwrap().to_owned());
    (response.status(), location)
}

#[tokio::test]
async fn a_get_goes_to_the_path_without_its_last_slash() {
    let mut app = builder().build();
    for (url, to) in [
        ("/orders/", "/orders"),
        ("/orders/?tab=2&q=a%20b", "/orders?tab=2&q=a%20b"),
        ("/feed.txt/", "/feed.txt"),
    ] {
        for method in [Method::GET, Method::HEAD] {
            let answer = ask(&mut app, method, url).await;
            assert_eq!(answer, (StatusCode::PERMANENT_REDIRECT, Some(to.to_owned())), "{url}");
        }
    }
    for url in ["/orders//", "/other/", "/", "/_bails/"] {
        assert_eq!(
            ask(&mut app, Method::GET, url).await,
            (StatusCode::NOT_FOUND, None),
            "{url}"
        );
    }
    let posted = ask(&mut app, Method::POST, "/orders/").await;
    assert_eq!(posted, (StatusCode::NOT_FOUND, None));
}

#[tokio::test]
async fn it_never_goes_to_another_host() {
    let mut app = App::builder().mount::<OrdersPage>("/{slug}").build();
    assert_eq!(
        ask(&mut app, Method::GET, "/evil.example/").await.1.as_deref(),
        Some("/evil.example")
    );
    for url in ["//evil.example/", "///evil.example/"] {
        assert_eq!(
            ask(&mut app, Method::GET, url).await,
            (StatusCode::NOT_FOUND, None),
            "{url}"
        );
    }
    let mut rest = App::builder().mount::<OrdersPage>("/{slug*}").build();
    for url in ["//evil.example/", "/%5Cevil.example/", "/orders/"] {
        let (_, location) = ask(&mut rest, Method::GET, url).await;
        assert!(
            location
                .as_deref()
                .is_none_or(|to| !to.starts_with("//") && !to.starts_with("/\\")),
            "{url}: {location:?}"
        );
    }
}

#[tokio::test]
async fn under_the_rest_of_a_path_it_goes_to_a_page_and_not_to_a_resource() {
    let mut app = App::builder()
        .mount::<OrdersPage>("/orders/{slug*}")
        .mount_resource::<Feed>("/files/{path*}")
        .build();
    assert_eq!(
        ask(&mut app, Method::GET, "/orders/a/b/").await,
        (StatusCode::PERMANENT_REDIRECT, Some("/orders/a/b".to_owned()))
    );
    for url in ["/files/", "/files/guide/"] {
        assert_eq!(
            ask(&mut app, Method::GET, url).await,
            (StatusCode::NOT_FOUND, None),
            "{url}"
        );
    }
}

#[tokio::test]
async fn it_keeps_the_base_path_and_the_language() {
    let texts = Texts::builder()
        .add("en", "a = A")
        .add("es", "a = A")
        .default_language("en")
        .build()
        .unwrap();
    let mut app = builder().base_path("/shop").language_prefix(true).texts(texts).build();
    let moved = |to: &str| (StatusCode::PERMANENT_REDIRECT, Some(to.to_owned()));
    assert_eq!(ask(&mut app, Method::GET, "/shop/orders/").await, moved("/shop/orders"));
    assert_eq!(
        ask(&mut app, Method::GET, "/shop/es/orders/?q=1").await,
        moved("/shop/es/orders?q=1")
    );
}

#[tokio::test]
async fn the_application_s_fallback_answers_first() {
    let mut app = builder()
        .fallback(|request| {
            let own = request.path() == "/orders/";
            async move { own.then(|| Mapped::Redirect("/feed.txt".into())) }
        })
        .build();
    assert_eq!(
        ask(&mut app, Method::GET, "/orders/").await,
        (StatusCode::SEE_OTHER, Some("/feed.txt".to_owned()))
    );
    assert_eq!(
        ask(&mut app, Method::GET, "/feed.txt/").await.1.as_deref(),
        Some("/feed.txt")
    );
}
