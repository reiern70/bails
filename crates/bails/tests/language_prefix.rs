//! The language in the first segment of a path (#184): `/es/orders/7` is the page at `/orders/7` in Spanish, only for
//! the texts' languages; the URLs Bails writes in answer keep it, or take the one an event chooses; and the path's
//! language becomes the user's choice only by a navigation from the application's own pages or the user's own, never
//! by another site's link.

use bails::cookie::LanguageCookie;
use bails::https::{Https, Tls};
use bails::push::TopicOf;
use bails::{
    App, AppBuilder, Component, ComponentExt, Container, Handle, Label, Language, Link, Mode, Page, PageContext,
    Result, Texts, template,
};
use bails_test::{StatusCode, Tester};
use bytes::Bytes;
use http::header::{ACCEPT_LANGUAGE, LOCATION};
use http::{HeaderName, Request};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

const SAID: Handle = Handle::new();

const ORDERS: TopicOf<()> = TopicOf::new("orders");

#[template("templates/language_prefix.html")]
struct OrderView;

#[derive(Default, Serialize, Deserialize)]
struct Order {
    id: u32,
}

#[derive(Serialize, Deserialize)]
struct OrderParams {
    id: u32,
}

struct OrderPage;

impl Page for OrderPage {
    type Params = OrderParams;
    type State = Order;

    async fn init(params: OrderParams, _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order { id: params.id })
    }

    fn params(order: &Order) -> Option<OrderParams> {
        Some(OrderParams { id: order.id })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            said: Container::new(order_view::Said {
                language: Label::new(|_: &Order| bails::current::language().map(|l| l.to_string()).unwrap_or_default()),
            })
            .on_topic(ORDERS, |_: &mut Order, cx, ()| cx.add(&SAID))
            .handle(SAID),
            // The URL of the next order, as the current request writes it.
            next: Label::new(|order: &Order| {
                bails::current::request()
                    .and_then(|request| request.url_of::<OrderPage>(&OrderParams { id: order.id + 1 }).ok())
                    .unwrap_or_default()
            }),
            again: Link::new(|_: &mut Order, cx| cx.add(&SAID)),
            following: Link::new(|order: &mut Order, cx| {
                cx.redirect::<OrderPage>(OrderParams { id: order.id + 1 })
                    .expect("the page is mounted");
            }),
            french: Link::new(|_: &mut Order, cx| cx.set_language(Language::parse("fr"))),
        })
    }
}

fn texts() -> Texts {
    Texts::builder()
        .add("en", "greeting = Hello")
        .add("es", "greeting = Hola")
        .add("fr", "greeting = Bonjour")
        .add("pt-BR", "greeting = Olá")
        .default_language("en")
        .build()
        .expect("the texts read")
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<OrderPage>("/orders/{id}")
        .mode(Mode::Development)
        .texts(texts())
        .language_prefix(true)
}

const SEC_FETCH_SITE: HeaderName = HeaderName::from_static("sec-fetch-site");

/// A tester whose browser asks for English, and whose requests come from where `site` says.
fn browser(app: App, site: &str) -> Tester {
    let mut tester = Tester::new(app);
    tester.set_header(ACCEPT_LANGUAGE, "en");
    tester.set_header(SEC_FETCH_SITE, site);
    tester
}

#[tokio::test]
async fn a_path_is_answered_in_the_language_it_begins_with_and_its_urls_keep_it() {
    let mut tester = browser(builder().build(), "none");
    tester.get("/es/orders/7").await;
    assert_eq!(tester.status(), StatusCode::OK);
    tester.assert_text("said", "es: Hola");
    tester.assert_text("next", "/es/orders/8");
    // The events' URLs begin with it too, and so does the version an event makes.
    assert!(tester.html().contains("href=\"/es/orders/7?"), "{}", tester.html());
    tester.click("again").await;
    tester.assert_text("said", "es: Hola");
    tester.click("following").await;
    assert!(tester.url().starts_with("/es/orders/8"), "{}", tester.url());
    tester.assert_text("said", "es: Hola");

    tester.get("/pt-BR/orders/7").await;
    tester.assert_text("said", "pt-BR: Olá");
    tester.assert_text("next", "/pt-BR/orders/8");
    // Without a language in the path, the URLs have none.
    tester.get("/orders/7").await;
    tester.assert_text("next", "/orders/8");
}

#[tokio::test]
async fn only_the_texts_languages_are_taken_from_a_path() {
    let mut tester = browser(builder().build(), "none");
    for path in [
        "/de/orders/7",
        "/ES/orders/7",
        "/pt-br/orders/7",
        "/es/_bails/client.js",
        "/es/es/orders/7",
    ] {
        tester.get(path).await;
        assert_eq!(tester.status(), StatusCode::NOT_FOUND, "{path}");
    }
    // Off by default.
    let mut plain = browser(
        App::builder()
            .mount::<OrderPage>("/orders/{id}")
            .mode(Mode::Development)
            .texts(texts())
            .build(),
        "none",
    );
    plain.get("/es/orders/7").await;
    assert_eq!(plain.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_event_that_chooses_a_language_moves_the_urls_to_it() {
    let mut tester = browser(builder().build(), "same-origin");
    tester.get("/es/orders/7").await;
    tester.click("french").await;
    assert!(tester.url().starts_with("/fr/orders/7?"), "{}", tester.url());
    tester.assert_text("said", "fr: Bonjour");
    tester.assert_text("next", "/fr/orders/8");
}

#[tokio::test]
async fn another_sites_link_shows_the_language_but_keeps_nothing() {
    let cookie = || LanguageCookie::new("lang");
    let mut tester = browser(builder().language_cookie(cookie()).build(), "cross-site");
    tester.get("/es/orders/7").await;
    tester.assert_text("said", "es: Hola");
    // Its events are still answered in it, from the URLs the page wrote.
    tester.click("again").await;
    tester.assert_text("said", "es: Hola");
    assert!(
        tester
            .take_set_cookies()
            .iter()
            .all(|cookie| !cookie.starts_with("lang="))
    );
    tester.get("/orders/7").await;
    tester.assert_text("said", "en: Hello");

    // A request that does not say where it comes from keeps nothing either.
    let mut unknown = Tester::new(builder().language_cookie(cookie()).build());
    unknown.set_header(ACCEPT_LANGUAGE, "en");
    unknown.get("/es/orders/7").await;
    unknown.get("/orders/7").await;
    unknown.assert_text("said", "en: Hello");

    // The user's own navigation keeps it, in the session and the cookie.
    for site in ["none", "same-origin"] {
        let mut tester = browser(builder().language_cookie(cookie()).build(), site);
        tester.get("/es/orders/7").await;
        let set: Vec<String> = tester
            .take_set_cookies()
            .into_iter()
            .filter(|cookie| cookie.starts_with("lang="))
            .collect();
        assert_eq!(set.len(), 1, "{site}: {set:?}");
        assert!(set[0].starts_with("lang=es;"), "{site}: {set:?}");
        tester.get("/orders/7").await;
        tester.assert_text("said", "es: Hola");
    }
}

#[tokio::test]
async fn the_parameters_of_a_url_with_a_language_are_read() {
    let app = builder().build();
    assert_eq!(app.params_of::<OrderPage>("/es/orders/7").unwrap().id, 7);
    assert_eq!(app.params_of::<OrderPage>("/es/orders/7?s=1.2").unwrap().id, 7);
    assert_eq!(app.params_of::<OrderPage>("/orders/7").unwrap().id, 7);
    assert!(app.params_of::<OrderPage>("/de/orders/7").is_err());
}

#[test]
#[should_panic(expected = "a page or a resource is mounted under `/es`")]
fn a_page_under_a_language_is_refused_at_startup() {
    App::builder()
        .mount::<OrderPage>("/es/orders/{id}")
        .texts(texts())
        .language_prefix(true)
        .build();
}

#[tokio::test]
async fn an_event_over_the_socket_is_answered_in_the_language_of_the_page() {
    // Another site's link: the session keeps no language, so only the event's URL carries it.
    let mut tester = browser(builder().websockets().build(), "cross-site");
    tester.get("/es/orders/7").await;
    tester.set_header(SEC_FETCH_SITE, "same-origin");
    tester.connect().await;
    assert!(tester.events_by_socket());
    tester.click("again").await;
    tester.assert_text("said", "es: Hola");
    tester.get("/orders/7").await;
    tester.assert_text("said", "en: Hello");
}

#[tokio::test]
async fn a_page_that_requires_https_goes_there_with_its_language() {
    let app = builder()
        .https(Https::host("app.example"))
        .require_https::<OrderPage>()
        .build();
    let plain = Request::get("/es/orders/7?tab=lines")
        .body(Full::new(Bytes::new()))
        .unwrap();
    let response = app.clone().call(plain).await.unwrap();
    assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(
        response.headers()[LOCATION],
        "https://app.example/es/orders/7?tab=lines"
    );
    let secure = Request::get("/es/orders/7")
        .extension(Tls)
        .body(Full::new(Bytes::new()))
        .unwrap();
    let response = app.clone().call(secure).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8_lossy(&body);
    assert!(html.contains("<html lang=\"es\">") && html.contains("Hola"), "{html}");
}
