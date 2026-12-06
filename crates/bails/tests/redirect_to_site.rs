//! An event's handler or a page sends the browser to another site (#372), as Wicket's `RedirectToUrlException`: only to
//! an origin the application allows with `AppBuilder::redirect_origins`, with the URL as it was parsed, by a `303` that
//! sends the site no `Referer` or by the Ajax answer that says so. Any other URL, one taken from the request too, is an
//! error of kind `Internal`, and the browser goes nowhere: no open redirect.

use std::sync::{Arc, Mutex};

use bails::headers::{Csp, Directive, SecurityHeaders};
use bails::{
    App, AppBuilder, Button, Component, DataPage, Form, Label, Link, Loaded, Mode, Page, PageContext, Result,
    TextField, lens, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, LOCATION, REFERRER_POLICY};
use http::{Method, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tower_service::Service;

/// Where the tests have the checkout send the browser: from its `init`, from its `load`, and from its link's handler.
#[derive(Clone, Default)]
struct World(Arc<Mutex<Plan>>);

#[derive(Default)]
struct Plan {
    init: Option<String>,
    load: Option<String>,
    pay: String,
    /// What each redirect of the page answered, in order.
    answers: Vec<bool>,
}

impl World {
    fn new(pay: &str) -> Self {
        let world = Self::default();
        world.0.lock().unwrap().pay = pay.to_owned();
        world
    }

    fn init(&self, url: &str) -> &Self {
        self.0.lock().unwrap().init = Some(url.to_owned());
        self
    }

    fn load(&self, url: &str) -> &Self {
        self.0.lock().unwrap().load = Some(url.to_owned());
        self
    }

    fn answers(&self) -> Vec<bool> {
        std::mem::take(&mut self.0.lock().unwrap().answers)
    }
}

#[template("templates/redirect_to_site.html")]
struct CheckoutView;

#[derive(Default, Serialize, Deserialize)]
struct Checkout {
    /// Where the form sends the browser: what the user typed, a value of the request's.
    to: String,
    count: u32,
}

/// Sends the browser to `url`, as the page's `init` or `load` does.
fn go(cx: &PageContext<'_>, url: Option<String>) -> Result<()> {
    if let Some(url) = url {
        let answer = cx.redirect_to_site(&url)?;
        let world = cx.extension::<World>().expect("the tests give the world");
        world.0.lock().unwrap().answers.push(answer);
    }
    Ok(())
}

struct CheckoutPage;

impl DataPage for CheckoutPage {
    type Params = ();
    type State = Checkout;
    type Data = ();

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Checkout> {
        let world = cx.extension::<World>().expect("the tests give the world");
        let url = world.0.lock().unwrap().init.clone();
        go(cx, url)?;
        Ok(Checkout::default())
    }

    async fn load(_checkout: &Checkout, cx: &PageContext<'_>) -> Result<()> {
        let world = cx.extension::<World>().expect("the tests give the world");
        let url = world.0.lock().unwrap().load.clone();
        go(cx, url)
    }

    fn build(_page: &Loaded<Checkout, ()>) -> Box<dyn Component<Loaded<Checkout, ()>>> {
        Box::new(CheckoutView {
            count: Label::new(|page: &Loaded<Checkout, ()>| page.count),
            pay: Link::new(|_: &mut Loaded<Checkout, ()>, cx| {
                let url = cx
                    .extension::<World>()
                    .expect("the world")
                    .0
                    .lock()
                    .unwrap()
                    .pay
                    .clone();
                cx.call_on_next_page("notify", vec![json!("Paying.")]);
                if let Err(error) = cx.redirect_to_site(&url) {
                    cx.fail(error);
                }
            }),
            add: Link::new(|page: &mut Loaded<Checkout, ()>, _cx| page.count += 1),
            go: Form::new(checkout_view::Go {
                to: TextField::new(lens!(Loaded<Checkout, ()> => to)),
                send: Button::new(|page: &mut Loaded<Checkout, ()>, cx| {
                    let to = page.to.clone();
                    if let Err(error) = cx.redirect_to_site(&to) {
                        cx.fail(error);
                    }
                }),
            }),
        })
    }
}

/// Another page of the application's, where the user comes back to.
struct ShopPage;

#[template("templates/init_redirect_plain.html")]
struct PlainView;

impl Page for ShopPage {
    type Params = ();
    type State = String;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<String> {
        Ok("Shop".to_owned())
    }

    fn build(_title: &String) -> Box<dyn Component<String>> {
        Box::new(PlainView {
            title: Label::new(|title: &String| title.clone()),
        })
    }
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<CheckoutPage>("/checkout")
        .mount::<ShopPage>("/shop")
        .redirect_origins(["https://pay.example", "http://127.0.0.1:8107"])
        .redirect_origins(["https://login.example:8443"])
        .mode(Mode::Development)
}

fn tester(world: &World) -> Tester {
    Tester::new(builder().build()).with_extension(world.clone())
}

/// The answer of `app` to a `method` of `url`, by Ajax when `ajax`, in `world`, and its body.
async fn call(app: &App, method: Method, url: &str, ajax: bool, world: &World) -> (http::Response<()>, String) {
    let mut request = Request::builder().method(method).uri(url).extension(world.clone());
    if ajax {
        request = request.header(bails::ajax::AJAX_HEADER, "1");
    }
    let response = app
        .clone()
        .call(request.body(Full::new(Bytes::new())).unwrap())
        .await
        .unwrap();
    let (parts, body) = response.into_parts();
    let body = String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap();
    (http::Response::from_parts(parts, ()), body)
}

/// Asserts that the tester stopped at a `303` to `url`, which sends the site no `Referer` and is never cached.
#[track_caller]
fn assert_left_by_redirect(tester: &Tester, url: &str) {
    assert_eq!(tester.left_for(), Some(url));
    assert_eq!(tester.status(), StatusCode::SEE_OTHER);
    let headers = tester.headers();
    assert_eq!(headers[LOCATION], url);
    assert_eq!(headers[REFERRER_POLICY], "no-referrer");
    assert_eq!(headers[CACHE_CONTROL], "no-store");
}

#[tokio::test]
async fn a_handler_sends_the_browser_to_an_allowed_site_as_its_url_was_parsed() {
    let world = World::new("HTTPS://Pay.Example:443/checkout?order=7#summary");
    let mut tester = tester(&world);
    tester.set_javascript(false);
    tester.get("/checkout").await;
    assert_eq!(tester.left_for(), None);

    tester.click("pay").await;

    assert_left_by_redirect(&tester, "https://pay.example/checkout?order=7#summary");
}

#[tokio::test]
async fn by_ajax_the_answer_says_where_the_browser_goes() {
    let world = World::new("https://login.example:8443/authorize?client=shop");
    let mut tester = tester(&world);
    tester.get("/checkout").await;

    tester.click("pay").await;

    let redirect = tester.ajax_answer().and_then(|answer| answer.redirect.clone());
    assert_eq!(
        redirect.as_deref(),
        Some("https://login.example:8443/authorize?client=shop")
    );
    assert_eq!(
        tester.left_for(),
        Some("https://login.example:8443/authorize?client=shop")
    );
}

#[tokio::test]
async fn the_calls_kept_for_the_next_page_are_dropped_as_the_browser_leaves() {
    let world = World::new("https://pay.example/checkout");
    let mut tester = tester(&world);
    tester.get("/checkout").await;
    tester.click("pay").await;
    assert_eq!(tester.left_for(), Some("https://pay.example/checkout"));

    // Back from the payment, later: the page shown makes no call of the handler's.
    tester.get("/shop").await;
    assert_eq!(tester.left_for(), None);
    assert_eq!(tester.calls(), []);
}

#[tokio::test]
async fn a_url_taken_from_the_request_goes_only_to_an_allowed_site() {
    for javascript in [false, true] {
        let world = World::new("");
        let mut tester = tester(&world);
        tester.set_javascript(javascript);
        for to in [
            "https://evil.example/",
            "https://pay.example.evil/",
            "https://evilpay.example/",
            "https://sub.pay.example/",
            "https://pay.example:444/",
            "https://pay.example@evil.example/",
            "https://evil.example\\@pay.example/",
            "https://user:secret@pay.example/",
            "http://pay.example/",
            "/shop",
            "shop",
            "//pay.example/",
            "/\\pay.example/",
            "javascript:alert(1)",
            "data:text/html,x",
            "",
        ] {
            tester.get("/checkout").await;
            tester.form("go").fill("to", to).submit_with("send").await;
            assert_eq!(
                tester.status(),
                StatusCode::INTERNAL_SERVER_ERROR,
                "{to} (javascript: {javascript})"
            );
            assert_eq!(tester.left_for(), None, "{to}");
            assert!(tester.headers().get(LOCATION).is_none(), "{to}");
        }

        tester.get("/checkout").await;
        tester
            .form("go")
            .fill("to", "https://pay.example/checkout?return=/shop")
            .submit_with("send")
            .await;
        assert_eq!(tester.left_for(), Some("https://pay.example/checkout?return=/shop"));
    }
}

#[tokio::test]
async fn http_goes_in_development_to_an_allowed_origin() {
    let world = World::new("http://127.0.0.1:8107/back?order=7");
    let mut tester = tester(&world);
    tester.set_javascript(false);
    tester.get("/checkout").await;

    tester.click("pay").await;

    assert_left_by_redirect(&tester, "http://127.0.0.1:8107/back?order=7");
}

#[tokio::test]
async fn a_double_submit_goes_to_the_same_site() {
    let world = World::new("https://pay.example/checkout/7");
    let mut tester = tester(&world);
    tester.set_javascript(false);
    tester.get("/checkout").await;
    let href = tester
        .element("pay")
        .and_then(|pay| pay.attribute("href").map(str::to_owned))
        .expect("the link's href");

    for _ in 0..2 {
        let fetched = tester.fetch_url(href.clone()).await;
        assert_eq!(fetched.status(), StatusCode::SEE_OTHER);
        assert_eq!(fetched.header(LOCATION), Some("https://pay.example/checkout/7"));
        assert_eq!(fetched.header(REFERRER_POLICY), Some("no-referrer"));
    }
}

#[tokio::test]
async fn an_init_sends_the_browser_to_another_site_and_nothing_of_the_page_is_kept() {
    let world = World::new("");
    world.init("https://pay.example/checkout/7");
    let mut tester = tester(&world);

    tester.get("/checkout").await;

    assert_left_by_redirect(&tester, "https://pay.example/checkout/7");
    assert_eq!(tester.html(), "");
    assert_eq!(world.answers(), [true]);
}

#[tokio::test]
async fn a_head_request_and_an_ajax_one_get_the_same_redirect() {
    let world = World::new("");
    world.init("https://pay.example/checkout/7");
    let app = builder().build();

    let (head, body) = call(&app, Method::HEAD, "/checkout", false, &world).await;
    assert_eq!(head.status(), StatusCode::SEE_OTHER);
    assert_eq!(head.headers()[LOCATION], "https://pay.example/checkout/7");
    assert_eq!(head.headers()[REFERRER_POLICY], "no-referrer");
    assert_eq!(body, "");

    let (ajax, body) = call(&app, Method::GET, "/checkout", true, &world).await;
    assert_eq!(ajax.status(), StatusCode::OK);
    let answer: bails::ajax::AjaxResponse = serde_json::from_str(&body).unwrap();
    assert_eq!(answer.redirect.as_deref(), Some("https://pay.example/checkout/7"));
}

#[tokio::test]
async fn an_init_that_names_a_site_not_allowed_fails_and_the_browser_stays() {
    let world = World::new("");
    world.init("https://evil.example/");
    let mut tester = tester(&world);

    tester.get("/checkout").await;

    assert_eq!(tester.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(tester.left_for(), None);
    assert!(tester.headers().get(LOCATION).is_none());
    tester.assert_contains("is not one the application allows");
    assert!(world.answers().is_empty());
}

#[tokio::test]
async fn a_version_shown_again_sends_the_browser_to_another_site() {
    let world = World::new("");
    let mut tester = tester(&world);
    tester.set_javascript(false);
    tester.get("/checkout").await;
    tester.click("add").await;
    let shown = tester.url().to_owned();
    assert!(shown.contains("s="), "{shown}");

    world.load("https://pay.example/checkout/7");
    tester.get(&shown).await;

    assert_left_by_redirect(&tester, "https://pay.example/checkout/7");
    assert_eq!(world.answers(), [true]);
}

#[tokio::test]
async fn the_sites_join_form_action_when_the_policy_has_it() {
    let world = World::new("");
    let policy = Csp::strict().set(Directive::FormAction, ["'self'"]);
    let app = builder()
        .security_headers(SecurityHeaders::default().csp(policy))
        .build();
    let mut tester = Tester::new(app).with_extension(world);

    tester.get("/checkout").await;

    let csp = tester.headers()[CONTENT_SECURITY_POLICY].to_str().unwrap().to_owned();
    assert!(
        csp.contains("form-action 'self' https://pay.example http://127.0.0.1:8107 https://login.example:8443;"),
        "{csp}"
    );
}

#[test]
#[should_panic(expected = "`https://*.pay.example` cannot be a redirect origin: it holds `*`")]
fn a_wildcard_is_no_origin() {
    let _ = App::builder().redirect_origins(["https://*.pay.example"]);
}

#[test]
#[should_panic(expected = "`https://pay.example/checkout` cannot be a redirect origin")]
fn a_url_with_a_path_is_no_origin() {
    let _ = App::builder().redirect_origins(["https://pay.example/checkout"]);
}

#[test]
#[should_panic(expected = "the redirect origin `http://127.0.0.1:8107` is `http://`, which goes only in development")]
fn an_http_origin_fails_the_build_in_production() {
    let _ = App::builder().redirect_origins(["http://127.0.0.1:8107"]).build();
}
