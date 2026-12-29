//! The page that answers a path, chosen at each request (#1811), as Wicket's `getHomePage()`: a home page that depends
//! on the user, shown at the provider's URL without a redirect, with everything said of the page chosen, its access,
//! its HTTPS and its policy, as at its own URL.

use std::sync::{Arc, Mutex};

use bails::access::{Access, AccessContext};
use bails::headers::{Csp, Directive, PagePolicy, SecurityHeaders};
use bails::https::{Https, Tls};
use bails::lifecycle::{MappedUrl, RequestInfo, RequestListener, Resolved};
use bails::{
    App, AppBuilder, Component, Error, ErrorKind, EventContext, Label, Link, Mode, Page, PageContext, PageProvider,
    ProvidedPage, Result, Texts, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, LOCATION};
use http::{HeaderValue, Method, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
enum Role {
    #[default]
    Guest,
    Seller,
    Admin,
}

#[derive(Default, Serialize, Deserialize)]
struct Visit {
    role: Role,
}

fn role(cx: &PageContext<'_>) -> Result<Role> {
    Ok(cx.session::<Visit>()?.role)
}

/// What a query asks the provider for, besides the page of the user's role.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
enum Asks {
    #[default]
    ByRole,
    /// The administrators' page, whoever the user is.
    Admin,
    /// A page that caches may share.
    About,
    /// A page over HTTPS only.
    Account,
    /// A page no path has.
    Unmounted,
    /// No page: an error, a panic, or the way to another page.
    Nothing,
    Panics,
    Elsewhere,
}

#[derive(Default, Serialize, Deserialize)]
struct Wanted {
    #[serde(default)]
    ask: Asks,
}

struct Home;

impl PageProvider for Home {
    type Params = Wanted;

    async fn page(wanted: Wanted, cx: &PageContext<'_>) -> Result<ProvidedPage> {
        // The request is the current one, and its own code may wait.
        tokio::task::yield_now().await;
        assert!(bails::current::request().is_some());
        Ok(match wanted.ask {
            Asks::ByRole => match role(cx)? {
                Role::Guest => ProvidedPage::of::<Welcome>(()),
                Role::Seller => ProvidedPage::of::<Sales>(Region { region: "north".into() }),
                Role::Admin => ProvidedPage::of::<Admin>(()),
            },
            Asks::Admin => ProvidedPage::of::<Admin>(()),
            Asks::About => ProvidedPage::of::<About>(()),
            Asks::Account => ProvidedPage::of::<Account>(()),
            Asks::Unmounted => ProvidedPage::of::<Unmounted>(()),
            Asks::Nothing => return Err(Error::new(ErrorKind::NotFound, "nothing is there")),
            Asks::Panics => panic!("the provider fell"),
            Asks::Elsewhere => {
                assert!(cx.redirect::<Sales>(Region { region: "south".into() })?);
                ProvidedPage::of::<Welcome>(())
            }
        })
    }
}

/// The page of a draft, or that of an invoice.
struct Document;

#[derive(Serialize, Deserialize)]
struct DocumentId {
    id: u32,
    #[serde(default)]
    tab: Option<String>,
}

impl PageProvider for Document {
    type Params = DocumentId;

    async fn page(params: DocumentId, _cx: &PageContext<'_>) -> Result<ProvidedPage> {
        let region = format!("{}/{}", params.id, params.tab.unwrap_or_default());
        Ok(ProvidedPage::of::<Sales>(Region { region }))
    }
}

#[template("templates/init_redirect_plain.html")]
struct PlainView;

macro_rules! plain_page {
    ($(#[$doc:meta])* $name:ident, $title:literal $(, $item:item)*) => {
        $(#[$doc])*
        struct $name;

        impl Page for $name {
            type Params = ();
            type State = ();

            async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
                Ok(())
            }

            fn build(_state: &()) -> Box<dyn Component<()>> {
                Box::new(PlainView {
                    title: Label::new(|_: &()| $title),
                })
            }

            $($item)*
        }
    };
}

plain_page!(
    /// A page over HTTPS only.
    Account,
    "Account"
);
plain_page!(
    /// A page no path has.
    Unmounted,
    "Unmounted"
);
plain_page!(
    /// The page of the administrators alone, with a policy of its own.
    Admin,
    "Admin",
    fn access(_params: Option<&()>, cx: &AccessContext<'_>) -> Access {
        match cx.session::<Visit>().map(|visit| visit.role) {
            Ok(Role::Admin) => Access::Allow,
            Ok(Role::Guest) => Access::SignIn,
            _ => Access::Deny,
        }
    },
    fn policy() -> PagePolicy {
        PagePolicy::new().allow(Directive::ImgSrc, "https://maps.example")
    }
);

/// A page that caches may share, at its own URL.
struct About;

impl Page for About {
    type Params = ();
    type State = ();

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<()> {
        cx.set_header(CACHE_CONTROL, HeaderValue::from_static("public, max-age=60"))
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(PlainView {
            title: Label::new(|_: &()| "About"),
        })
    }

    fn stateless() -> bool {
        true
    }
}

#[template("templates/init_redirect_order.html")]
struct CountView;

/// Counts the clicks, by Ajax and without; signs a seller in with the first page.
macro_rules! count_page {
    ($name:ident, $params:ty, $title:expr) => {
        struct $name;

        impl Page for $name {
            type Params = $params;
            type State = (String, u32);

            async fn init(params: $params, _cx: &PageContext<'_>) -> Result<(String, u32)> {
                let title: fn($params) -> String = $title;
                Ok((title(params), 0))
            }

            fn build(_state: &(String, u32)) -> Box<dyn Component<(String, u32)>> {
                Box::new(CountView {
                    id: Label::new(|state: &(String, u32)| state.0.clone()),
                    count: Label::new(|state: &(String, u32)| state.1),
                    add: Link::new(|state: &mut (String, u32), _cx| state.1 += 1),
                    keep: Link::new(|_: &mut (String, u32), cx: &mut EventContext<'_>| {
                        sign_in(cx, Role::Seller).expect("the session is there");
                    }),
                })
            }
        }
    };
}

fn sign_in(cx: &mut EventContext<'_>, role: Role) -> Result<()> {
    cx.renew_session();
    cx.session::<Visit>()?.role = role;
    if !cx.continue_to_destination() {
        cx.redirect_home()?;
    }
    Ok(())
}

count_page!(Welcome, (), |_| "Welcome".to_owned());

#[derive(Serialize, Deserialize)]
struct Region {
    region: String,
}

count_page!(Sales, Region, |params| format!("Sales {}", params.region));

/// Signs in as an administrator, and goes on to where the browser was going.
struct SignIn;

impl Page for SignIn {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(CountView {
            id: Label::new(|_: &()| "Sign in".to_owned()),
            count: Label::new(|_: &()| 0),
            add: Link::new(|_: &mut (), cx| sign_in(cx, Role::Admin).expect("the session is there")),
            keep: Link::new(|_: &mut (), _cx| {}),
        })
    }
}

fn builder() -> AppBuilder {
    App::builder()
        .session::<Visit>()
        .mount_provider::<Home>("/")
        .mount_provider::<Document>("/documents/{id}")
        .mount::<Welcome>("/welcome")
        .mount::<Sales>("/sales/{region}")
        .mount::<Admin>("/admin")
        .mount::<About>("/about")
        .mount::<Account>("/account")
        .mount::<SignIn>("/sign-in")
        .sign_in_page::<SignIn>(())
        .mode(Mode::Development)
}

/// `app`'s answer to `method` of `url`, over HTTPS when `tls`.
async fn send(app: &App, method: Method, url: &str, tls: bool) -> http::Response<bails::Body> {
    let mut request = Request::builder().method(method).uri(url);
    if tls {
        request = request.extension(Tls);
    }
    let request = request.body(Full::new(Bytes::new())).unwrap();
    app.clone().call(request).await.unwrap()
}

#[tokio::test]
async fn the_page_at_the_url_is_the_one_chosen_for_the_user_at_each_request() {
    let app = builder().build();
    assert_eq!(app.home_url().unwrap().as_deref(), Some("/"));
    let mut tester = Tester::new(app);

    tester.get("/").await;
    tester.assert_page::<Welcome>().assert_text("id", "Welcome");
    assert_eq!(tester.url(), "/");

    // Signed in, the browser goes home, where the provider chooses again.
    tester.click("keep").await;
    assert_eq!(tester.params::<Sales>().region, "north");
    tester.assert_text("id", "Sales north");
    assert_eq!(tester.url(), "/");
    assert_eq!(tester.redirects(), ["/"]);

    tester.reload().await;
    tester.assert_text("id", "Sales north");
}

#[tokio::test]
async fn the_events_and_the_versions_of_the_page_are_of_its_own_url() {
    for javascript in [true, false] {
        let mut tester = Tester::new(builder().build());
        tester.set_javascript(javascript);
        tester.get("/").await.click("add").await;
        tester.assert_page::<Welcome>().assert_text("count", "1");
        assert!(tester.url().starts_with("/welcome?s="), "{}", tester.url());
        tester.click("add").await.assert_text("count", "2");
        tester.reload().await.assert_text("count", "2");

        // A version in the provider's URL, as of a page mounted there before, is not shown: the page is chosen anew.
        let version = tester.url().replace("/welcome", "/");
        tester
            .get(&version)
            .await
            .assert_page::<Welcome>()
            .assert_text("count", "0");
    }
}

#[tokio::test]
async fn the_url_brings_the_providers_parameters() {
    let mut tester = Tester::new(builder().build());
    tester.get("/documents/7?tab=lines").await;
    assert_eq!(tester.params::<Sales>().region, "7/lines");
    tester
        .get("/documents/seven")
        .await
        .assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_page_chosen_is_refused_as_at_its_own_url() {
    let mut tester = Tester::new(builder().build());
    // A guest signs in, and goes on to the provider's URL, which chooses again.
    tester.get("/?ask=Admin").await.assert_page::<SignIn>();
    tester.click("add").await;
    tester.assert_page::<Admin>().assert_text("title", "Admin");
    assert_eq!(tester.url(), "/?ask=Admin");

    let mut tester = Tester::new(builder().build());
    tester.get("/").await.click("keep").await;
    tester.get("/?ask=Admin").await.assert_status(StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_page_chosen_has_its_own_policy_and_https() {
    let app = builder()
        .security_headers(SecurityHeaders::default().csp(Csp::strict()))
        .https(Https::host("app.example"))
        .require_https::<Account>()
        .build();
    let plain = send(&app, Method::GET, "/?ask=Account", false).await;
    assert_eq!(plain.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(plain.headers()[LOCATION], "https://app.example/?ask=Account");
    assert_eq!(
        send(&app, Method::GET, "/?ask=Account", true).await.status(),
        StatusCode::OK
    );
    assert_eq!(send(&app, Method::GET, "/", false).await.status(), StatusCode::OK);

    let mut tester = Tester::new(
        builder()
            .security_headers(SecurityHeaders::default().csp(Csp::strict()))
            .build(),
    );
    let policy = |tester: &Tester| tester.headers()[CONTENT_SECURITY_POLICY].to_str().unwrap().to_owned();
    tester.get("/").await;
    assert!(!policy(&tester).contains("maps.example"), "{}", policy(&tester));
    tester.get("/sign-in").await.click("add").await;
    tester.assert_page::<Admin>();
    assert_eq!(tester.url(), "/");
    assert!(policy(&tester).contains("maps.example"), "{}", policy(&tester));
}

/// A page that sends the browser home, whose provider chooses it again.
struct Homesick;

impl Page for Homesick {
    type Params = ();
    type State = bool;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<bool> {
        cx.redirect_home()
    }

    fn build(_state: &bool) -> Box<dyn Component<bool>> {
        Box::new(PlainView {
            title: Label::new(|sent: &bool| if *sent { "sent" } else { "stays" }),
        })
    }
}

/// Chooses the page that sends the browser to it.
struct Always;

impl PageProvider for Always {
    type Params = ();

    async fn page(_params: (), _cx: &PageContext<'_>) -> Result<ProvidedPage> {
        Ok(ProvidedPage::of::<Homesick>(()))
    }
}

#[tokio::test]
async fn a_page_never_sends_the_browser_to_the_provider_that_chose_it() {
    let app = App::builder()
        .mount_provider::<Always>("/")
        .mount::<Homesick>("/homesick")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.get("/homesick").await.assert_text("title", "stays");
    assert_eq!(tester.redirects(), ["/"]);
}

#[tokio::test]
async fn no_cache_shares_what_a_provider_chose() {
    let app = builder().build();
    let own = send(&app, Method::GET, "/about", false).await;
    assert_eq!(own.headers()[CACHE_CONTROL], "public, max-age=60");
    let chosen = send(&app, Method::GET, "/?ask=About", false).await;
    assert_eq!(chosen.status(), StatusCode::OK);
    assert_eq!(chosen.headers()[CACHE_CONTROL], "no-store");
}

#[tokio::test]
async fn a_provider_may_give_no_page() {
    let mut tester = Tester::new(builder().build());
    for (url, status) in [
        ("/?ask=Nothing", StatusCode::NOT_FOUND),
        ("/?ask=Unmounted", StatusCode::INTERNAL_SERVER_ERROR),
        ("/?ask=Panics", StatusCode::INTERNAL_SERVER_ERROR),
        // It has no component whose resource could be asked for.
        ("/?r=chart.png", StatusCode::NOT_FOUND),
    ] {
        tester.get(url).await.assert_status(status);
    }
    tester.get("/?ask=Elsewhere").await;
    assert_eq!(tester.url(), "/sales/south");

    let app = builder().build();
    // An Ajax request is told where to go in its answer.
    let request = Request::get("/?ask=Elsewhere").header("Bails-Ajax", "1");
    let request = request.body(Full::new(Bytes::new())).unwrap();
    let answer = app.clone().call(request).await.unwrap();
    assert_eq!(answer.status(), StatusCode::OK);
    let answer = answer.into_body().collect().await.unwrap().to_bytes();
    assert!(String::from_utf8_lossy(&answer).contains("\"redirect\":\"/sales/south\""));

    let posted = send(&app, Method::POST, "/", false).await;
    assert_eq!(posted.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(send(&app, Method::HEAD, "/", false).await.status(), StatusCode::OK);
}

/// Notes what each request is for, and refuses the page of the sellers.
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<String>>>);

impl RequestListener for Heard {
    fn resolved(&self, request: &RequestInfo<'_>) -> Result<()> {
        if let Resolved::Page { page, route } = request.resolved() {
            let page = page.rsplit("::").next().unwrap();
            self.0.lock().unwrap().push(format!("{page} {route}"));
            if page == "Sales" {
                return Err(Error::new(ErrorKind::Forbidden, "not today"));
            }
        }
        Ok(())
    }
}

#[tokio::test]
async fn the_request_listeners_hear_of_the_page_chosen_and_may_refuse_it() {
    let heard = Heard::default();
    let mut tester = Tester::new(builder().request_listener(heard.clone()).build());
    tester.get("/").await.assert_page::<Welcome>();
    tester.get("/documents/7").await.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(*heard.0.lock().unwrap(), ["Welcome /welcome", "Sales /sales/{region}"]);
}

#[tokio::test]
async fn it_answers_under_a_base_path_a_language_a_seal_and_mapped_urls() {
    let texts = Texts::builder()
        .default_language("en")
        .add("en", "hello = Hello")
        .add("es", "hello = Hola")
        .build()
        .unwrap();
    let app = builder()
        .base_path("/shop")
        .texts(texts)
        .language_prefix(true)
        .seal_urls(true)
        .url_listener(|url: &mut MappedUrl<'_>| url.set("tenant", "acme"))
        .build();
    let mut tester = Tester::new(app);
    tester.get("/shop/es/documents/7?tab=lines").await;
    assert_eq!(tester.params::<Sales>().region, "7/lines");
    tester.click("add").await.assert_text("count", "1");
    assert!(tester.url().starts_with("/shop/es/sales/~"), "{}", tester.url());

    tester.get("/shop/es/").await.assert_page::<Welcome>();
    tester.click("keep").await.assert_text("id", "Sales north");
    assert_eq!(tester.url(), "/shop/es/?tenant=acme");
}

#[test]
#[should_panic(expected = "a page provider is mounted at `/` already")]
fn a_path_has_one_page_or_provider() {
    let _ = builder().mount::<Unmounted>("/");
}
