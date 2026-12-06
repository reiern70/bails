//! The home page (#184): the page the application names, or the one mounted at `/`; where a sign-in sends the browser
//! when nothing was remembered of where it was going, what the error pages and the components link to, and what a
//! request listener sends a failed request to, its URL mapped by the URL listeners as every URL Bails writes.

use bails::lifecycle::{FailureInfo, Mapped, MappedUrl, RequestInfo, RequestListener};
use bails::{
    App, AppBuilder, Component, Error, ErrorKind, Link, Markup, Mode, Page, PageContext, RenderContext, Result,
    template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

/// A link to the home page, as a site's logo is: it keeps its `href` when the application has none.
struct Logo;

impl<S> Component<S> for Logo {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if let Some(home) = cx.home_url()? {
            cx.set_attribute("href", &home);
        }
        cx.render_element(markup, &(), state)
    }
}

#[template("templates/home_start.html")]
struct StartView;

/// Where the visitor starts: the home page with its default parameters, `/start` with no query.
#[derive(Default, Serialize, Deserialize)]
struct Welcome {
    from: Option<String>,
}

struct StartPage;

impl Page for StartPage {
    type Params = Welcome;
    type State = ();

    async fn init(_params: Welcome, _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(StartView { logo: Logo })
    }
}

/// The page mounted at `/`.
struct RootPage;

impl Page for RootPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(StartView { logo: Logo })
    }
}

#[template("templates/home_login.html")]
struct LoginView;

/// A sign-in page that goes home once the user signed in, as nothing was remembered of where they were going.
struct LoginPage;

impl Page for LoginPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(LoginView {
            logo: Logo,
            sign_in: Link::new(|_: &mut (), cx| {
                cx.renew_session();
                if !cx.continue_to_destination()
                    && let Err(error) = cx.redirect_home()
                {
                    cx.fail(error);
                }
            }),
        })
    }
}

fn builder() -> AppBuilder {
    App::builder()
        // Named before it is mounted.
        .home::<StartPage>()
        .mount::<StartPage>("/start")
        .mount::<LoginPage>("/login")
        .mode(Mode::Development)
}

#[tokio::test]
async fn a_sign_in_with_nowhere_to_go_back_to_goes_to_the_home_page() {
    let app = builder().build();
    assert_eq!(app.home_url().unwrap().as_deref(), Some("/start"));
    let mut tester = Tester::new(app);

    tester.get("/login").await;
    tester.assert_attribute("logo", "href", "/start");
    tester.click("sign_in").await;

    tester.assert_page::<StartPage>();
    assert!(tester.url().starts_with("/start"), "{}", tester.url());
}

#[tokio::test]
async fn without_one_named_the_home_page_is_the_page_mounted_at_the_root() {
    let app = App::builder()
        .mount::<LoginPage>("/login")
        .mount::<RootPage>("/")
        .mode(Mode::Development)
        .build();
    assert_eq!(app.home_url().unwrap().as_deref(), Some("/"));
    let mut tester = Tester::new(app);

    tester.get("/login").await;
    tester.click("sign_in").await;

    tester.assert_page::<RootPage>();
    tester.assert_attribute("logo", "href", "/");
}

#[tokio::test]
async fn an_application_without_a_home_page_stays_where_it_is() {
    let app = App::builder()
        .mount::<StartPage>("/start")
        .mount::<LoginPage>("/login")
        .mode(Mode::Development)
        .build();
    assert_eq!(app.home_url().unwrap(), None);
    let mut tester = Tester::new(app);

    tester.get("/login").await;
    tester.assert_attribute("logo", "href", "#");
    tester.click("sign_in").await;

    tester.assert_page::<LoginPage>();

    tester.get("/nowhere").await;
    tester.assert_status(StatusCode::NOT_FOUND);
    assert!(!tester.html().contains("home page"), "{}", tester.html());
}

#[tokio::test]
async fn the_error_pages_link_to_the_home_page() {
    let mut tester = Tester::new(builder().build());

    tester.get("/nowhere").await;
    tester.assert_status(StatusCode::NOT_FOUND);
    assert!(
        tester.html().contains("<a href=\"/start\">Go to the home page</a>"),
        "{}",
        tester.html()
    );

    // An expired page links to its own start, and home.
    tester.get("/login?s=gone").await;
    tester.assert_status(StatusCode::GONE);
    assert!(
        tester.html().contains("<a href=\"/login\">Start the page again</a>"),
        "{}",
        tester.html()
    );
    assert!(
        tester.html().contains("<a href=\"/start\">Go to the home page</a>"),
        "{}",
        tester.html()
    );
}

#[tokio::test]
async fn the_url_listeners_map_the_home_page_s_url() {
    let app = builder()
        .url_listener(|url: &mut MappedUrl<'_>| {
            if url.page().is_some() {
                url.set("tenant", "acme")?;
            }
            Ok(())
        })
        .build();
    assert_eq!(app.home_url().unwrap().as_deref(), Some("/start?tenant=acme"));
    let mut tester = Tester::new(app);

    tester.get("/login").await;
    tester.assert_attribute("logo", "href", "/start?tenant=acme");

    tester.get("/nowhere").await;
    assert!(
        tester
            .html()
            .contains("<a href=\"/start?tenant=acme\">Go to the home page</a>"),
        "{}",
        tester.html()
    );

    tester.get("/login").await;
    tester.click("sign_in").await;
    tester.assert_page::<StartPage>();
    assert!(tester.url().starts_with("/start?tenant=acme"), "{}", tester.url());
}

#[tokio::test]
async fn an_error_page_is_answered_without_its_link_when_the_home_page_s_url_fails() {
    let app = builder()
        .url_listener(|url: &mut MappedUrl<'_>| match url.path() {
            "/start" => Err(Error::new(ErrorKind::Internal, "no tenant")),
            _ => Ok(()),
        })
        .build();
    assert_eq!(app.home_url().unwrap_err().kind(), ErrorKind::Internal);
    let mut tester = Tester::new(app);

    tester.get("/nowhere").await;

    tester.assert_status(StatusCode::NOT_FOUND);
    assert!(tester.html().contains("Page not found"), "{}", tester.html());
    assert!(!tester.html().contains("home page"), "{}", tester.html());
}

/// Sends a request for a path where nothing is mounted to the home page.
struct LostGoHome;

impl RequestListener for LostGoHome {
    fn map_failure(&self, request: &RequestInfo<'_>, failure: &FailureInfo<'_>) -> Option<Mapped> {
        match failure.kind() {
            ErrorKind::NotFound => request.home_url().ok().flatten().map(Mapped::Redirect),
            _ => None,
        }
    }
}

#[tokio::test]
async fn a_request_listener_sends_a_failed_request_home() {
    let mut tester = Tester::new(builder().request_listener(LostGoHome).build());

    tester.get("/nowhere").await;

    tester.assert_page::<StartPage>();
}

#[test]
#[should_panic(expected = "cannot make the home page")]
fn a_home_page_that_is_not_mounted_is_a_mistake_found_at_startup() {
    let _ = App::builder().home::<StartPage>().mount::<LoginPage>("/login").build();
}
