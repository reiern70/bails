//! An application under a base path (#199): it answers `/shop` and the paths below it alone, as the pages mounted at
//! their paths within it, and gives any other request a bare `404` that runs nothing of it; every URL it writes begins
//! with the base path, Bails' own under `/shop/_bails/` too; its session's cookies are named for it, and every other
//! cookie of its has the base path as its path.

use std::sync::{Arc, Mutex};

use bails::access::{Access, AccessContext};
use bails::ajax::{BASE_META, DownloadMode};
use bails::asset::Asset;
use bails::cookie::{Cookie, LanguageCookie};
use bails::headers::{Csp, SecurityHeaders};
use bails::https::{Https, Tls};
use bails::lifecycle::{FailureInfo, Mapped, RequestBegun, RequestEnd, RequestInfo, RequestListener};
use bails::push::TopicOf;
use bails::{
    Answer, App, AppBuilder, BoxFuture, Component, ComponentExt, Container, Download, Error, ErrorKind, EventContext,
    Handle, Label, Language, Link, Markup, Mode, Page, PageContext, RenderContext, Result, Texts, template,
};
use bails_test::{StatusCode, Tester};
use bytes::Bytes;
use http::header::{ACCEPT_LANGUAGE, CONTENT_SECURITY_POLICY, COOKIE, LOCATION, SET_COOKIE};
use http::{HeaderName, Method, Request, Response};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

const SAID: Handle = Handle::new();

const ORDERS: TopicOf<()> = TopicOf::new("orders");

/// What the session keeps: who signed in.
#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

/// The shop's logo, which a component writes into its markup.
static LOGO: Asset = Asset::new(
    "shop/logo.svg",
    "image/svg+xml",
    b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
);

// An order.

#[template("templates/base_path_order.html")]
struct OrderView;

#[derive(Default, Serialize, Deserialize)]
struct Order {
    id: u32,
}

#[derive(Serialize, Deserialize)]
struct OrderId {
    id: u32,
}

struct OrderPage;

impl Page for OrderPage {
    type Params = OrderId;
    type State = Order;

    async fn init(params: OrderId, _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order { id: params.id })
    }

    fn params(order: &Order) -> Option<OrderId> {
        Some(OrderId { id: order.id })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            said: Container::new(order_view::Said {
                language: Label::new(|_: &Order| bails::current::language().map(|l| l.to_string()).unwrap_or_default()),
            })
            .handle(SAID)
            .on_topic(ORDERS, |_: &mut Order, cx, ()| cx.add(&SAID)),
            // The URL of the next order, as the current request writes it.
            next: Label::new(|order: &Order| {
                bails::current::request()
                    .and_then(|request| request.url_of::<OrderPage>(&OrderId { id: order.id + 1 }).ok())
                    .unwrap_or_default()
            }),
            logo: Logo,
            manual: Container::empty(),
            note: Label::new(|_: &Order| "Terms"),
            table: Container::empty().with_resource("csv", |_params, order: &mut Order, _cx| {
                Ok(Answer::bytes("text/csv; charset=utf-8", format!("order,{}", order.id)).download("order.csv"))
            }),
            again: Link::new(|_: &mut Order, cx| cx.add(&SAID)),
            following: Link::new(|order: &mut Order, cx| {
                cx.redirect::<OrderPage>(OrderId { id: order.id + 1 })
                    .expect("the page is mounted");
            }),
            units: Link::new(|_: &mut Order, cx| {
                if let Err(error) = cx.set_cookie(Cookie::new("units", "metric")) {
                    cx.fail(error);
                }
                cx.add(&SAID);
            }),
            french: Link::new(|_: &mut Order, cx| cx.set_language(Language::parse("fr"))),
            export: Link::new(|_: &mut Order, cx| {
                cx.download(Download::resource("table", "csv"))
                    .expect("the table has a resource");
            }),
            framed: Link::new(|_: &mut Order, cx| {
                cx.download(Download::resource("table", "csv").mode(DownloadMode::Frame))
                    .expect("the table has a resource");
            }),
        })
    }
}

/// The logo, at the URL of its asset below the base path.
struct Logo;

impl Component<Order> for Logo {
    fn render(&self, markup: &Markup, order: &Order, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.url_of_asset(&LOGO);
        cx.set_attribute("src", &url);
        cx.render_element(markup, &(), order)
    }
}

// The home page, the members' page, and the login page that sends the browser on.

#[template("templates/base_path_home.html")]
struct HomeView;

struct HomePage;

impl Page for HomePage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(HomeView {
            title: Label::new(|_: &()| "The shop"),
        })
    }
}

#[template("templates/base_path_members.html")]
struct MembersView;

struct MembersPage;

impl Page for MembersPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn access(_params: Option<&()>, cx: &AccessContext<'_>) -> Access {
        let signed_in = cx.session::<Visit>().is_ok_and(|visit| visit.user.is_some());
        Access::for_user(signed_in, || true)
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(MembersView {
            title: Label::new(|_: &()| "Members only"),
        })
    }
}

#[template("templates/base_path_login.html")]
struct LoginView;

struct LoginPage;

impl Page for LoginPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(LoginView {
            sign_in: Link::new(|_: &mut (), cx| {
                cx.renew_session();
                set_user(cx, Some("ana"));
                if !cx.continue_to_destination()
                    && let Err(error) = cx.redirect::<HomePage>(())
                {
                    cx.fail(error);
                }
            }),
        })
    }
}

fn set_user(cx: &mut EventContext<'_>, user: Option<&str>) {
    let set = cx
        .session::<Visit>()
        .map(|mut visit| visit.user = user.map(str::to_owned));
    if let Err(error) = set {
        cx.fail(error);
    }
}

/// A page whose failure the listener maps to an intercept, to the login page.
#[template("templates/base_path_members.html")]
struct VaultView;

struct VaultPage;

impl Page for VaultPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<()> {
        match cx.session::<Visit>()?.user.is_some() {
            true => Ok(()),
            false => Err(Error::forbidden("members only")),
        }
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(VaultView {
            title: Label::new(|_: &()| "The vault"),
        })
    }
}

/// What the request listeners heard: the base path of each request, as `begun` and `ended` saw it.
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<String>>>);

impl Heard {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

impl RequestListener for Heard {
    fn begun<'a>(&'a self, request: &'a mut RequestBegun<'_>) -> BoxFuture<'a, Result<()>> {
        let heard = format!("begun {:?}", request.base_path());
        self.0.lock().unwrap().push(heard);
        Box::pin(async { Ok(()) })
    }

    fn map_failure(&self, request: &RequestInfo<'_>, failure: &FailureInfo<'_>) -> Option<Mapped> {
        match failure.kind() {
            ErrorKind::Forbidden => request.intercept::<LoginPage>(&()).ok(),
            _ => None,
        }
    }

    fn ended<'a>(&'a self, request: &'a RequestInfo<'_>, _end: &'a RequestEnd) -> BoxFuture<'a, ()> {
        let heard = format!("ended {:?}", request.base_path());
        self.0.lock().unwrap().push(heard);
        Box::pin(async {})
    }
}

fn texts() -> Texts {
    Texts::builder()
        .add("en", "greeting = Hello")
        .add("es", "greeting = Hola")
        .add("fr", "greeting = Bonjour")
        .default_language("en")
        .build()
        .expect("the texts read")
}

fn builder(heard: &Heard) -> AppBuilder {
    App::builder()
        .base_path("/shop")
        .mount::<HomePage>("/")
        .mount::<OrderPage>("/orders/{id}")
        .mount::<MembersPage>("/members")
        .mount::<VaultPage>("/vault")
        .mount::<LoginPage>("/login")
        .sign_in_page::<LoginPage>(())
        .home::<HomePage>()
        .session::<Visit>()
        .asset(&LOGO)
        .texts(texts())
        .language_prefix(true)
        .language_cookie(LanguageCookie::new("lang"))
        .mode(Mode::Development)
        .request_listener(heard.clone())
}

const SEC_FETCH_SITE: HeaderName = HeaderName::from_static("sec-fetch-site");

fn browser(app: App) -> Tester {
    let mut tester = Tester::new(app);
    tester.set_header(ACCEPT_LANGUAGE, "en");
    tester.set_header(SEC_FETCH_SITE, "same-origin");
    tester
}

/// The answer of `app` to `request`, and its body.
async fn call(app: &App, request: Request<Full<Bytes>>) -> (Response<bails::Body>, String) {
    let response = app.clone().call(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = body.collect().await.unwrap().to_bytes();
    (
        Response::from_parts(parts, bails::Body::empty()),
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

fn get(uri: &str) -> Request<Full<Bytes>> {
    Request::get(uri).body(Full::new(Bytes::new())).unwrap()
}

#[tokio::test]
async fn a_request_outside_the_base_path_gets_a_bare_not_found_that_runs_nothing() {
    let heard = Heard::default();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let fallen = Arc::clone(&asked);
    let app = builder(&heard)
        .fallback(move |request| {
            fallen
                .lock()
                .unwrap()
                .push(format!("{} {:?}", request.path(), request.base_path()));
            async { None }
        })
        .build();
    let client = bails::ajax::client_url();
    for uri in [
        "/",
        "/orders/7",
        "/shopping",
        "/shopping/orders/7",
        "/shop%2Forders/7",
        "/shop%2forders/7",
        "/SHOP/orders/7",
        "/Shop",
        "/x/shop/orders/7",
        client,
        "/_bails/push",
        "/_bails/socket",
        "/_bails/cookie",
        "/_bails/download?t=x",
        "/_bails/csp-report",
    ] {
        let (response, body) = call(&app, get(uri)).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(body, "Not Found", "{uri}");
        assert!(
            response.headers().get(SET_COOKIE).is_none(),
            "{uri}: no session, no cookie"
        );
        let post = Request::post(uri)
            .body(Full::new(Bytes::from_static(b"e=again.click")))
            .unwrap();
        assert_eq!(call(&app, post).await.0.status(), StatusCode::NOT_FOUND, "{uri}");
    }
    assert_eq!(heard.take(), Vec::<String>::new(), "no listener runs");
    assert_eq!(asked.lock().unwrap().clone(), Vec::<String>::new(), "no fallback runs");

    // Below the base path, a path no page is mounted at is the application's: its listeners and its fallback hear it
    // by its path within the application.
    let (response, _) = call(&app, get("/shop/nothing")).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(asked.lock().unwrap().clone(), ["/nothing Some(\"/shop\")"]);
    let heard = heard.take();
    assert_eq!(
        heard.first().map(String::as_str),
        Some("begun Some(\"/shop\")"),
        "{heard:?}"
    );
    assert_eq!(
        heard.last().map(String::as_str),
        Some("ended Some(\"/shop\")"),
        "{heard:?}"
    );
}

#[tokio::test]
async fn the_base_path_and_the_paths_below_it_reach_the_pages_mounted_within_it() {
    let app = builder(&Heard::default()).build();
    for uri in ["/shop", "/shop/", "/shop?tab=2", "/shop/?tab=2"] {
        let (response, body) = call(&app, get(uri)).await;
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        assert!(body.contains("The shop"), "{uri}: {body}");
    }
    let (response, body) = call(&app, get("/shop/orders/7")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(body.contains(">/shop/orders/8</p>"), "{body}");
    // What follows the base path is matched as it is written: none of these is a page of the application's.
    for uri in [
        "/shop/../shop/orders/7",
        "/shop/%2e%2e/shop/orders/7",
        "/shop//orders/7",
        "/shop/./orders/7",
    ] {
        assert_eq!(call(&app, get(uri)).await.0.status(), StatusCode::NOT_FOUND, "{uri}");
    }
}

#[tokio::test]
async fn every_url_the_application_writes_begins_with_the_base_path() {
    let mut tester = browser(builder(&Heard::default()).build());
    tester.get("/shop/orders/7").await;
    assert_eq!(tester.status(), StatusCode::OK);
    let html = tester.html().to_owned();
    assert!(
        html.contains(&format!("<meta name=\"{BASE_META}\" content=\"/shop\">")),
        "{html}"
    );
    let client = format!("src=\"/shop{}\"", bails::ajax::client_url());
    assert!(html.contains(&client), "{html}");
    assert!(html.contains("href=\"/shop/orders/7?"), "{html}");
    assert!(!html.contains("\"/_bails/"), "{html}");
    let logo = format!("src=\"/shop{}\"", LOGO.url());
    assert!(html.contains(&logo), "{html}");
    tester.assert_text("next", "/shop/orders/8");

    // The paths within the application the template writes by hand (#331).
    for written in [
        "<link rel=\"icon\" href=\"/shop/favicon.svg\">",
        "<a href=\"/shop/files?a=1&amp;b=2\">",
        "<a href=\"/elsewhere\">",
        "href=\"/shop/site.css\"",
        "src=\"/shop/site.js\"",
        "imagesrcset=\"/shop/a.png 1x, /shop/a2.png 2x\"",
        " srcset=\"/shop/a.png?b&amp;c 480w, /shop/a2.png 960w\"",
        " srcset=\"/plain.png 1x\"",
    ] {
        assert!(html.contains(written), "{written}: {html}");
    }
    assert_eq!(
        tester.element("manual").unwrap().attribute("href"),
        Some("/shop/manual.pdf")
    );
    assert!(html.contains("href=\"/shop/terms\" id="), "{html}");
    assert!(!html.contains("bails:href"), "{html}");

    // The asset, under the base path.
    let fetched = tester.fetch_url(format!("/shop{}", LOGO.url())).await;
    assert_eq!(fetched.status(), StatusCode::OK);

    // An event, and a redirect, by Ajax and without the client.
    tester.click("again").await;
    tester.assert_text("said", "en: Hello");
    tester.click("following").await;
    assert!(tester.url().starts_with("/shop/orders/8"), "{}", tester.url());
    tester.set_javascript(false);
    tester.click("following").await;
    assert!(tester.url().starts_with("/shop/orders/9"), "{}", tester.url());
    tester.assert_text("next", "/shop/orders/10");
    assert_eq!(tester.params::<OrderPage>().id, 9);
}

#[tokio::test]
async fn the_language_follows_the_base_path() {
    let mut tester = browser(builder(&Heard::default()).build());
    tester.get("/shop/es/orders/7").await;
    tester.assert_text("said", "es: Hola");
    tester.assert_text("next", "/shop/es/orders/8");
    assert!(tester.html().contains("href=\"/shop/es/orders/7?"), "{}", tester.html());
    tester.click("following").await;
    assert!(tester.url().starts_with("/shop/es/orders/8"), "{}", tester.url());
    // `/es/shop` is not below the base path.
    tester.get("/es/shop/orders/7").await;
    assert_eq!(tester.status(), StatusCode::NOT_FOUND);

    // An event that chooses a language moves the URLs to it, and keeps it in the language cookie of the base path.
    tester.get("/shop/es/orders/7").await;
    tester.take_set_cookies();
    tester.click("french").await;
    assert!(tester.url().starts_with("/shop/fr/orders/7?"), "{}", tester.url());
    tester.assert_text("said", "fr: Bonjour");
    tester.assert_text("next", "/shop/fr/orders/8");
    let set = tester.take_set_cookies();
    assert!(
        set.iter().any(|cookie| cookie.starts_with("lang=fr; Path=/shop;")),
        "{set:?}"
    );
}

#[tokio::test]
async fn the_urls_of_the_application_and_of_its_requests_have_the_base_path() {
    let app = builder(&Heard::default()).build();
    assert_eq!(app.base_path(), Some("/shop"));
    assert_eq!(app.url_of::<OrderPage>(&OrderId { id: 7 }).unwrap(), "/shop/orders/7");
    assert_eq!(app.home_url().unwrap().as_deref(), Some("/shop/"));
    assert_eq!(app.params_of::<OrderPage>("/shop/orders/7").unwrap().id, 7);
    assert_eq!(app.params_of::<OrderPage>("/shop/es/orders/7?s=1.2").unwrap().id, 7);
    for outside in ["/orders/7", "/shopping/orders/7", "/shop%2Forders/7"] {
        let Err(error) = app.params_of::<OrderPage>(outside) else {
            panic!("{outside} is not below the base path");
        };
        assert_eq!(error.kind(), ErrorKind::NotFound, "{outside}");
    }

    // Without a base path, nothing changes.
    let root = App::builder().mount::<OrderPage>("/orders/{id}").build();
    assert_eq!(root.base_path(), None);
    assert_eq!(root.url_of::<OrderPage>(&OrderId { id: 7 }).unwrap(), "/orders/7");
}

#[tokio::test]
async fn the_sign_in_page_and_where_it_sends_the_user_on_are_below_the_base_path() {
    let mut tester = browser(builder(&Heard::default()).build());
    tester.set_javascript(false);
    tester.get("/shop/members").await;
    tester.assert_page::<LoginPage>();
    assert_eq!(tester.url(), "/shop/login");
    tester.click("sign_in").await;
    tester.assert_page::<MembersPage>();
    assert_eq!(tester.url(), "/shop/members");

    // A failure mapped to an intercept, by the request listener.
    let mut tester = browser(builder(&Heard::default()).build());
    tester.get("/shop/vault").await;
    tester.assert_page::<LoginPage>();
    tester.click("sign_in").await;
    tester.assert_page::<VaultPage>();
    assert_eq!(tester.url(), "/shop/vault");

    // The redirect to the sign-in page, as the browser gets it.
    let app = builder(&Heard::default()).build();
    let (response, _) = call(&app, get("/shop/members?tab=2")).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[LOCATION], "/shop/login");
}

#[tokio::test]
async fn the_expired_page_links_below_the_base_path() {
    let mut tester = browser(builder(&Heard::default()).build());
    tester
        .get("/shop/orders/7?s=gone.1")
        .await
        .assert_status(StatusCode::GONE)
        .assert_contains("<a href=\"/shop/orders/7\">");
}

#[tokio::test]
async fn https_answers_before_the_base_path_is_looked_at() {
    // Everywhere: every plain request goes to HTTPS, below the base path or not.
    let app = builder(&Heard::default())
        .https(Https::host("app.example").everywhere())
        .build();
    for uri in ["/shop/orders/7?tab=2", "/shopping", "/"] {
        let (response, _) = call(&app, get(uri)).await;
        assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT, "{uri}");
        assert_eq!(
            response.headers()[LOCATION],
            format!("https://app.example{uri}"),
            "{uri}"
        );
    }

    // A page that requires HTTPS is found by its path within the application.
    let app = builder(&Heard::default())
        .https(Https::host("app.example"))
        .require_https::<OrderPage>()
        .build();
    let (response, _) = call(&app, get("/shop/es/orders/7")).await;
    assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(response.headers()[LOCATION], "https://app.example/shop/es/orders/7");
    let post = Request::post("/shop/orders/7").body(Full::new(Bytes::new())).unwrap();
    assert_eq!(call(&app, post).await.0.status(), StatusCode::FORBIDDEN);
    // Another page, and a path outside the base path, are answered over HTTP as ever.
    assert_eq!(call(&app, get("/shop/")).await.0.status(), StatusCode::OK);
    assert_eq!(call(&app, get("/orders/7")).await.0.status(), StatusCode::NOT_FOUND);
    let secure = Request::get("/shop/orders/7")
        .extension(Tls)
        .body(Full::new(Bytes::new()))
        .unwrap();
    assert_eq!(call(&app, secure).await.0.status(), StatusCode::OK);
}

#[tokio::test]
async fn the_csp_reports_go_below_the_base_path() {
    let app = builder(&Heard::default())
        .security_headers(SecurityHeaders::default().csp(Csp::strict().log_reports()))
        .build();
    let (response, _) = call(&app, get("/shop/orders/7")).await;
    let policy = response.headers()[CONTENT_SECURITY_POLICY].to_str().unwrap().to_owned();
    assert!(policy.ends_with("; report-uri /shop/_bails/csp-report"), "{policy}");
    assert_eq!(response.headers().get("reporting-endpoints"), None);
    // Over HTTPS the Reporting API's endpoint (#202) is below the base path too.
    let (response, _) = call(&app, get("https://app.test/shop/orders/7")).await;
    let policy = response.headers()[CONTENT_SECURITY_POLICY].to_str().unwrap();
    assert!(
        policy.ends_with("; report-uri /shop/_bails/csp-report; report-to bails-csp"),
        "{policy}"
    );
    assert_eq!(
        response.headers()["reporting-endpoints"],
        "bails-csp=\"/shop/_bails/csp-report\""
    );
    let report = Request::post("/shop/_bails/csp-report")
        .header("content-type", "application/csp-report")
        .body(Full::new(Bytes::from_static(
            br#"{"csp-report": {"document-uri": "http://app.test/shop/", "violated-directive": "img-src"}}"#,
        )))
        .unwrap();
    assert_eq!(call(&app, report).await.0.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn the_sessions_cookies_are_named_for_the_base_path_and_the_others_have_it_as_their_path() {
    let names = |mode: Mode, base: &str| {
        App::builder()
            .base_path(base)
            .mode(mode)
            .build()
            .session_cookie_name()
            .to_owned()
    };
    assert_eq!(names(Mode::Production, "/shop"), "__Host-bails-session.shop");
    assert_eq!(names(Mode::Development, "/shop"), "bails-session.shop");
    assert_eq!(
        names(Mode::Production, "/shop/admin"),
        "__Host-bails-session.shop.admin"
    );
    assert_ne!(
        names(Mode::Production, "/shop/admin"),
        names(Mode::Production, "/shop-admin")
    );
    assert_eq!(
        App::builder().mode(Mode::Production).build().session_cookie_name(),
        "__Host-bails-session"
    );

    // In development, the tester's: the session's cookie has the path `/`, and an application's own cookie, whose
    // path `/` is the base path, has `/shop`.
    let mut tester = browser(builder(&Heard::default()).build());
    tester.get("/shop/orders/7").await;
    let set = tester.take_set_cookies();
    let session = set
        .iter()
        .find(|cookie| cookie.starts_with("bails-session.shop="))
        .unwrap_or_else(|| panic!("{set:?}"));
    assert!(session.contains("; Path=/;"), "{session}");
    let id = tester.session_id().expect("a session");
    tester.click("units").await;
    let set = tester.take_set_cookies();
    assert!(
        set.iter().any(|cookie| cookie.starts_with("units=metric; Path=/shop;")),
        "{set:?}"
    );
    assert_eq!(tester.session_id(), Some(id));

    // In production, `__Host-` with the path `/`.
    let app = builder(&Heard::default()).mode(Mode::Production).build();
    let (response, _) = call(&app, get("/shop/orders/7")).await;
    let (real, header) = session_cookie(&response).expect("a session");
    assert!(header.contains("; Path=/;") && header.contains("; Secure"), "{header}");
    let id_of = |value: &str| value.split_once('.').map(|(id, _)| id.to_owned()).unwrap();
    let real_id = id_of(&real);

    // The real one is the request's session.
    let kept = Request::get("/shop/orders/7")
        .header(COOKIE, format!("__Host-bails-session.shop={real}"))
        .body(Full::new(Bytes::new()))
        .unwrap();
    let (response, _) = call(&app, kept).await;
    if let Some((again, _)) = session_cookie(&response) {
        assert_eq!(id_of(&again), real_id);
    }

    // A cookie of the session's name without the prefix, as another application of the host or a host of the domain
    // could plant with the path `/shop`, and the name of an application at the site's root, are not the session's: a
    // browser that brings them alone gets a session of its own.
    let planted = Request::get("/shop/orders/7")
        .header(
            COOKIE,
            format!("bails-session.shop={real}; __Host-bails-session={real}"),
        )
        .body(Full::new(Bytes::new()))
        .unwrap();
    let (response, _) = call(&app, planted).await;
    let (fresh, _) = session_cookie(&response).expect("a session of its own");
    assert_ne!(id_of(&fresh), real_id);
}

/// The value and the whole `Set-Cookie` header of the production session's cookie `response` sets, when it sets it.
fn session_cookie(response: &Response<bails::Body>) -> Option<(String, String)> {
    response
        .headers()
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .find_map(|header| {
            let value = header.strip_prefix("__Host-bails-session.shop=")?;
            let value = value.split(';').next()?.to_owned();
            Some((value, header.to_owned()))
        })
}

#[tokio::test]
async fn a_download_and_its_outcome_cookie_are_below_the_base_path() {
    let mut tester = browser(builder(&Heard::default()).build());
    tester.get("/shop/orders/7").await;
    tester.click("export").await;
    let file = tester.downloaded().expect("a download").clone();
    assert_eq!(file.status(), StatusCode::OK, "{}", file.text());
    assert!(file.url().starts_with("/shop/_bails/download?t="), "{}", file.url());
    assert_eq!(file.text(), "order,7");

    tester.take_set_cookies();
    tester.click("framed").await;
    let file = tester.downloaded().expect("a download").clone();
    assert_eq!(file.status(), StatusCode::OK, "{}", file.text());
    let set = tester.take_set_cookies();
    assert!(
        set.iter()
            .any(|cookie| cookie.starts_with("bails-download-") && cookie.contains("; Path=/shop;")),
        "{set:?}"
    );
}

#[tokio::test]
async fn the_pushes_and_the_socket_are_below_the_base_path() {
    // Over server-sent events.
    let mut tester = browser(builder(&Heard::default()).build());
    tester.get("/shop/orders/7").await;
    tester.connect().await;
    tester.click("again").await;
    tester.assert_text("said", "en: Hello");

    // Over a socket, with an event's cookies set through the socket's cookie path.
    let app = builder(&Heard::default()).websockets().build();
    let mut tester = browser(app.clone());
    tester.get("/shop/orders/7").await;
    let html = tester.html().to_owned();
    assert!(html.contains("content=\"/shop/_bails/socket\""), "{html}");
    tester.connect().await;
    assert!(tester.events_by_socket());
    tester.take_set_cookies();
    tester.click("units").await;
    assert_eq!(tester.cookie("units"), Some("metric"));
    let set = tester.take_set_cookies();
    assert!(
        set.iter().any(|cookie| cookie.starts_with("units=metric; Path=/shop;")),
        "{set:?}"
    );

    // Bails' own paths at the site's root are not the application's.
    for (method, uri) in [
        (Method::GET, "/_bails/push?t=x"),
        (Method::GET, "/_bails/socket?t=x"),
        (Method::POST, "/_bails/cookie"),
    ] {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .body(Full::new(Bytes::new()))
            .unwrap();
        assert_eq!(call(&app, request).await.0.status(), StatusCode::NOT_FOUND, "{uri}");
    }
}

#[tokio::test]
async fn behind_a_proxy_that_removes_the_base_path_the_requests_come_without_it_and_the_urls_have_it() {
    let heard = Heard::default();
    let app = builder(&heard).base_path_stripped(true).build();
    assert_eq!((app.base_path(), app.base_path_stripped()), (Some("/shop"), true));
    assert_eq!(app.path_within("/orders/7"), Some("/orders/7"));

    // As the proxy passes them on: `/shop/orders/7` is no page of the application's.
    let (response, html) = call(&app, get("/orders/7")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        html.contains(&format!("src=\"/shop{}\"", bails::ajax::client_url())),
        "{html}"
    );
    assert!(!html.contains("\"/_bails/"), "{html}");
    assert_eq!(call(&app, get("/")).await.0.status(), StatusCode::OK);
    for uri in [bails::ajax::client_url(), LOGO.url()] {
        assert_eq!(call(&app, get(uri)).await.0.status(), StatusCode::OK, "{uri}");
    }
    assert_eq!(
        call(&app, get("/shop/orders/7")).await.0.status(),
        StatusCode::NOT_FOUND
    );
    // No header of a request changes the base path.
    let forged = Request::get("/orders/7")
        .header("x-forwarded-prefix", "/evil")
        .body(Full::new(Bytes::new()))
        .unwrap();
    assert!(!call(&app, forged).await.1.contains("/evil"));

    // Through the proxy, as a browser: events, redirects, the language, cookies and a download.
    let mut tester = browser(app);
    tester.get("/elsewhere").await.assert_status(StatusCode::NOT_FOUND);
    tester.get("/shopping").await.assert_status(StatusCode::NOT_FOUND);
    tester.get("/shop?x=1").await.assert_status(StatusCode::OK);
    tester.get("/shop/es/orders/7").await;
    tester.assert_text("next", "/shop/es/orders/8");
    tester.get("/shop/orders/7").await;
    tester.take_set_cookies();
    tester.click("units").await;
    let set = tester.take_set_cookies();
    assert!(
        set.iter().any(|cookie| cookie.starts_with("units=metric; Path=/shop;")),
        "{set:?}"
    );
    tester.click("following").await;
    assert!(tester.url().starts_with("/shop/"), "{}", tester.url());
    assert_eq!(tester.params::<OrderPage>().id, 8);
    tester.set_javascript(false);
    tester.click("following").await;
    assert_eq!(tester.params::<OrderPage>().id, 9);
    tester.set_javascript(true);
    tester.click("export").await;
    assert_eq!(tester.downloaded().expect("a download").text(), "order,9");

    // A sign-in, which sends the browser on to where it was going.
    tester.get("/shop/members").await;
    assert!(tester.url().contains("/login"), "{}", tester.url());
    assert!(tester.url().starts_with("/shop/"), "{}", tester.url());
}

#[tokio::test]
async fn behind_a_proxy_that_removes_the_base_path_events_go_over_the_socket() {
    let app = builder(&Heard::default()).base_path_stripped(true).websockets().build();
    let mut tester = browser(app);
    tester.get("/shop/orders/7").await;
    tester.connect().await;
    assert!(tester.events_by_socket());
    tester.click("again").await;
    tester.assert_text("said", "en: Hello");
    tester.click("units").await;
    assert_eq!(tester.cookie("units"), Some("metric"));
}

#[tokio::test]
async fn https_redirects_to_the_path_with_the_base_path_the_proxy_removed() {
    let app = builder(&Heard::default())
        .base_path_stripped(true)
        .https(Https::host("app.example"))
        .require_https::<OrderPage>()
        .build();
    for (uri, location) in [
        ("/orders/7?tab=2", "https://app.example/shop/orders/7?tab=2"),
        ("/es/orders/7", "https://app.example/shop/es/orders/7"),
    ] {
        let (response, _) = call(&app, get(uri)).await;
        assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT, "{uri}");
        assert_eq!(response.headers()[LOCATION], location);
    }
    let app = builder(&Heard::default())
        .base_path_stripped(true)
        .https(Https::host("app.example").everywhere())
        .build();
    let (response, _) = call(&app, get("//evil.example/")).await;
    assert_eq!(response.headers()[LOCATION], "https://app.example/shop//evil.example/");
}

#[test]
fn without_a_base_path_there_is_none_to_remove() {
    let app = App::builder()
        .base_path_stripped(true)
        .mount::<HomePage>("/")
        .mode(Mode::Development)
        .build();
    assert!(!app.base_path_stripped());
    assert_eq!(app.path_within("/shop"), Some("/shop"));
}

#[test]
fn a_base_path_is_checked_at_startup() {
    for (path, problem) in [
        ("shop", "does not start with `/`"),
        ("/", "the site's root"),
        ("/shop/", "empty segment"),
        ("/shop//admin", "empty segment"),
        ("/shop.admin", "`.`"),
        ("/sh%6Fp", "`%`"),
        ("/_bails", "Bails' own"),
        ("/_bails/shop", "Bails' own"),
    ] {
        let panic = std::panic::catch_unwind(|| App::builder().base_path(path).build())
            .err()
            .unwrap_or_else(|| panic!("{path} is refused"));
        let message = panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()))
            .unwrap_or_default();
        assert!(message.contains(problem), "{path}: {message}");
        assert!(
            message.contains("cannot serve the application under"),
            "{path}: {message}"
        );
    }
}
