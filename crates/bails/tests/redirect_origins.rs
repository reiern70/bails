//! Every redirect Bails answers with sends the browser to another site only when its origin is one the application
//! lists with `AppBuilder::redirect_origins` (#374), wherever the URL came from: a request listener's
//! `Mapped::Redirect`, `Mapped::Intercept` and `Mapped::Answer`, the fallback's, a mounted resource's and a component's
//! resource's `Answer`, whichever way its `Location` was set, a push, whoever made it, and what an Ajax listener put
//! into an answer. The URL of a listed origin goes as it was parsed, and the site gets no `Referer`; any other is
//! refused, and the browser goes nowhere: the failure's own answer, an internal error, or the push dropped, with an
//! error in the log that names the origin alone. A path of the application's goes as before.

mod capture;

use std::fmt;
use std::sync::{Arc, Mutex};

use bails::ajax::AJAX_HEADER;
use bails::lifecycle::{FailureInfo, Mapped, RequestInfo, RequestListener};
use bails::push::{MemoryPushBus, Push, Topic};
use bails::{
    AjaxAnswerContext, AjaxRequestListener, AjaxResponse, Answer, App, AppBuilder, BoxFuture, Component, ComponentExt,
    Container, Label, Link, Markup, Mode, Page, PageContext, Params, RenderContext, Resource, ResourceContext, Result,
    template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{LOCATION, REFERRER_POLICY};
use http::{HeaderValue, Request, Response, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tower_service::Service;
use tracing::field::{self, Field};
use tracing::{Event, Level, Metadata, span};

/// The one origin the application lists.
const PAY: &str = "https://pay.example";

/// A URL of the listed origin, as the application writes it.
const LISTED: &str = "HTTPS://Pay.Example:443/checkout?order=7";

/// [`LISTED`], as Bails sends it: as it was parsed.
const SENT: &str = "https://pay.example/checkout?order=7";

/// URLs of origins the application does not list, which only look like the listed one; each holds a key in its query,
/// which no log may show.
const UNLISTED: [&str; 5] = [
    "https://evil.example/steal?key=secret",
    "https://pay.example.evil/?key=secret",
    "https://sub.pay.example/?key=secret",
    "https://pay.example:444/?key=secret",
    "http://pay.example/?key=secret",
];

/// The topic the shop's page subscribes to.
const ORDERS: &str = "orders";

/// Where the page's handler pushes the browser to, and where the Ajax listener sends it.
#[derive(Clone, Default)]
struct World(Arc<Mutex<Plan>>);

#[derive(Default)]
struct Plan {
    push: String,
    listener: Option<String>,
}

impl World {
    fn push(&self, to: &str) {
        self.0.lock().unwrap().push = to.to_owned();
    }

    fn listener(&self, to: Option<&str>) {
        self.0.lock().unwrap().listener = to.map(str::to_owned);
    }
}

// The answers that send the browser somewhere.

/// An answer that sends the browser to `to`, the way `how` names: `answer`, with `Answer::redirect`; `header`, with a
/// redirect to a path whose `Location` is then set again; `status`, with a `302` and the `Location` set by hand.
fn answer(how: &str, to: &str) -> Answer {
    let location = || HeaderValue::from_str(to).expect("a header's value");
    match how {
        "answer" => Answer::redirect(to),
        "header" => Answer::redirect("/shop").header(LOCATION, location()),
        "status" => Answer::text("")
            .with_status(StatusCode::FOUND)
            .header(LOCATION, location()),
        other => panic!("no answer `{other}`"),
    }
}

/// The ways of [`answer`].
const ANSWERS: [&str; 3] = ["answer", "header", "status"];

#[derive(Serialize, Deserialize)]
struct Way {
    how: String,
    to: String,
}

/// A mounted resource that sends the browser where its query says.
struct Go;

impl Resource for Go {
    type Params = Way;

    async fn respond(way: Way, _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(answer(&way.how, &way.to))
    }
}

/// Maps a failure to where the request's `away` header says, the way its `how` header names: `redirect`, `intercept`,
/// or one of [`ANSWERS`].
struct Away;

impl RequestListener for Away {
    fn map_failure(&self, request: &RequestInfo<'_>, _failure: &FailureInfo<'_>) -> Option<Mapped> {
        let to = request.header("away")?.to_str().ok()?.to_owned();
        let how = request.header("how")?.to_str().ok()?;
        Some(match how {
            "redirect" => Mapped::Redirect(to),
            "intercept" => Mapped::Intercept(to),
            how => Mapped::Answer(answer(how, &to)),
        })
    }
}

/// Sends the browser where the world says, from every Ajax answer.
struct Sender(World);

impl AjaxRequestListener for Sender {
    fn on_after_respond(&self, _cx: &AjaxAnswerContext<'_>, answer: &mut AjaxResponse) {
        if let Some(to) = self.0.0.lock().unwrap().listener.clone() {
            answer.redirect = Some(to);
        }
    }
}

// The page.

#[template("templates/redirect_origins.html")]
struct ShopView;

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    count: u32,
}

/// A component whose resource `go` sends the browser where its query says, and whose element names the resource's URL.
struct Export;

impl Component<Shop> for Export {
    fn render(&self, markup: &Markup, state: &Shop, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.resource_url("go");
        cx.set_attribute("data-url", &url);
        cx.render_element(markup, &(), state)
    }

    fn on_resource<'a>(
        &'a self,
        _name: &'a str,
        params: &'a Params,
        _page: &'a mut Shop,
        _cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        Box::pin(async move {
            Ok(answer(
                params.get("how").unwrap_or_default(),
                params.get("to").unwrap_or_default(),
            ))
        })
    }
}

struct ShopPage;

impl Page for ShopPage {
    type Params = ();
    type State = Shop;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    fn build(_shop: &Shop) -> Box<dyn Component<Shop>> {
        Box::new(ShopView {
            count: Label::new(|shop: &Shop| shop.count).with_markup_id(),
            add: Link::new(|shop: &mut Shop, cx| {
                shop.count += 1;
                cx.add("count");
            }),
            push: Link::new(|_: &mut Shop, cx| {
                let world = cx.extension::<World>().expect("the tests give the world");
                let to = world.0.lock().unwrap().push.clone();
                cx.push(Topic::new(ORDERS), Push::redirect(to));
            }),
            feed: Container::empty().subscribe(ORDERS),
            export: Export,
        })
    }
}

fn builder(world: &World) -> AppBuilder {
    App::builder()
        .mount::<ShopPage>("/shop")
        .mount_resource::<Go>("/go")
        .request_listener(Away)
        .ajax_request_listener(Sender(world.clone()))
        .fallback(|request| async move {
            if request.path() != "/elsewhere" {
                return None;
            }
            let (mut how, mut to) = (String::new(), String::new());
            for (name, value) in form_urlencoded::parse(request.query()?.as_bytes()) {
                match &*name {
                    "how" => how = value.into_owned(),
                    "to" => to = value.into_owned(),
                    _ => {}
                }
            }
            Some(match how.as_str() {
                "redirect" => Mapped::Redirect(to),
                "intercept" => Mapped::Intercept(to),
                how => Mapped::Answer(answer(how, &to)),
            })
        })
        .redirect_origins([PAY])
        .mode(Mode::Development)
}

fn tester(world: &World) -> Tester {
    Tester::new(builder(world).build()).with_extension(world.clone())
}

/// `how` and `to` as a query.
fn query(how: &str, to: &str) -> String {
    form_urlencoded::Serializer::new(String::new())
        .append_pair("how", how)
        .append_pair("to", to)
        .finish()
}

/// The answer of `app` to `request`, and its body.
async fn call(app: &App, request: Request<Full<Bytes>>) -> (Response<()>, String) {
    let response = app.clone().call(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = body.collect().await.unwrap().to_bytes();
    (
        Response::from_parts(parts, ()),
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

/// A request for a path nothing answers, whose failure [`Away`] maps to `to`, the way `how` names; by Ajax when `ajax`.
fn away(to: &str, how: &str, ajax: bool) -> Request<Full<Bytes>> {
    let mut request = Request::get("/nothing/here").header("away", to).header("how", how);
    if ajax {
        request = request.header(AJAX_HEADER, "1");
    }
    request.body(Full::new(Bytes::new())).unwrap()
}

/// Asserts that `status` and `location` send the browser to [`SENT`], with no `Referer`.
#[track_caller]
fn assert_sent(what: &str, status: StatusCode, location: Option<&str>, policy: Option<&str>) {
    assert!(status.is_redirection(), "{what}: {status}");
    assert_eq!(location, Some(SENT), "{what}");
    assert_eq!(policy, Some("no-referrer"), "{what}");
}

/// Asserts that the log has an error for each refusal since it was last asked, which names the origin it refused, and
/// none that shows a URL's path or query.
#[track_caller]
fn assert_refused(logs: &Logs, what: &str) {
    let errors = logs.errors();
    assert!(!errors.is_empty(), "{what}: no error logged: {}", logs.text());
    for error in &errors {
        assert!(
            error.message().contains("is not one the application allows"),
            "{what}: {error:?}"
        );
        assert!(!format!("{error:?}").contains("secret"), "{what}: {error:?}");
    }
}

// The tests.

#[tokio::test]
async fn a_request_listener_sends_the_browser_only_to_a_listed_origin() {
    let (logs, _guard) = Logs::capture();
    let app = builder(&World::default()).build();
    for ajax in [false, true] {
        for how in ["redirect", "intercept"].into_iter().chain(ANSWERS) {
            let what = format!("{how}, by Ajax: {ajax}");
            let (response, body) = call(&app, away(LISTED, how, ajax)).await;
            if ajax && matches!(how, "redirect" | "intercept") {
                let answer: AjaxResponse = serde_json::from_str(&body).unwrap();
                assert_eq!(answer.redirect.as_deref(), Some(SENT), "{what}");
            } else {
                let headers = response.headers();
                assert_sent(
                    &what,
                    response.status(),
                    headers.get(LOCATION).map(|value| value.to_str().unwrap()),
                    headers.get(REFERRER_POLICY).map(|value| value.to_str().unwrap()),
                );
            }
            assert!(logs.errors().is_empty(), "{what}");

            for to in UNLISTED {
                let (response, body) = call(&app, away(to, how, ajax)).await;
                // The failure's own answer goes.
                assert_eq!(response.status(), StatusCode::NOT_FOUND, "{what}: {to}");
                assert!(response.headers().get(LOCATION).is_none(), "{what}: {to}");
                assert!(!body.contains("secret"), "{what}: {to}: {body}");
                assert_refused(&logs, &format!("{what}: {to}"));
            }
        }
    }

    // A path of the application's goes as before, with the application's own policy.
    let (response, _) = call(&app, away("/shop", "redirect", false)).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[LOCATION], "/shop");
    assert_ne!(response.headers()[REFERRER_POLICY], "no-referrer");
}

#[tokio::test]
async fn the_fallback_sends_the_browser_only_to_a_listed_origin() {
    let (logs, _guard) = Logs::capture();
    let app = builder(&World::default()).build();
    for how in ["redirect", "intercept"].into_iter().chain(ANSWERS) {
        let get = |to: &str| {
            Request::get(format!("/elsewhere?{}", query(how, to)))
                .body(Full::new(Bytes::new()))
                .unwrap()
        };
        let (response, _) = call(&app, get(LISTED)).await;
        let headers = response.headers();
        assert_sent(
            how,
            response.status(),
            headers.get(LOCATION).map(|value| value.to_str().unwrap()),
            headers.get(REFERRER_POLICY).map(|value| value.to_str().unwrap()),
        );

        for to in UNLISTED {
            let (response, body) = call(&app, get(to)).await;
            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR, "{how}: {to}");
            assert!(response.headers().get(LOCATION).is_none(), "{how}: {to}");
            assert!(!body.contains("secret"), "{how}: {to}: {body}");
            assert_refused(&logs, &format!("{how}: {to}"));
        }
    }
}

#[tokio::test]
async fn a_mounted_resource_sends_the_browser_only_to_a_listed_origin_whichever_way_it_set_the_location() {
    let (logs, _guard) = Logs::capture();
    let mut tester = tester(&World::default());
    for how in ANSWERS {
        let fetched = tester.fetch_url(format!("/go?{}", query(how, LISTED))).await;
        assert_sent(
            how,
            fetched.status(),
            fetched.header(LOCATION),
            fetched.header(REFERRER_POLICY),
        );

        for to in UNLISTED {
            let fetched = tester.fetch_url(format!("/go?{}", query(how, to))).await;
            assert_eq!(fetched.status(), StatusCode::INTERNAL_SERVER_ERROR, "{how}: {to}");
            assert_eq!(fetched.header(LOCATION), None, "{how}: {to}");
            assert_refused(&logs, &format!("{how}: {to}"));
        }
    }
}

#[tokio::test]
async fn a_component_s_resource_sends_the_browser_only_to_a_listed_origin_whichever_way_it_set_the_location() {
    let (logs, _guard) = Logs::capture();
    let mut tester = tester(&World::default());
    tester.get("/shop").await;
    let url = tester
        .element("export")
        .and_then(|export| export.attribute("data-url").map(str::to_owned))
        .expect("the resource's URL");
    let with = |how: &str, to: &str| {
        let separator = if url.contains('?') { '&' } else { '?' };
        format!("{url}{separator}{}", query(how, to))
    };
    for how in ANSWERS {
        let fetched = tester.fetch_url(with(how, LISTED)).await;
        assert_sent(
            how,
            fetched.status(),
            fetched.header(LOCATION),
            fetched.header(REFERRER_POLICY),
        );

        // A `302` whose `Location` the resource set by hand too.
        for to in UNLISTED {
            let fetched = tester.fetch_url(with(how, to)).await;
            assert_eq!(fetched.status(), StatusCode::INTERNAL_SERVER_ERROR, "{how}: {to}");
            assert_eq!(fetched.header(LOCATION), None, "{how}: {to}");
            assert_refused(&logs, &format!("{how}: {to}"));
        }
    }
}

/// A tester on `app`'s shop page, connected for its pushes.
async fn connected(app: App, world: &World) -> Tester {
    let mut tester = Tester::new(app).with_extension(world.clone());
    tester.get("/shop").await;
    tester.connect().await;
    tester
}

/// A push that sends the browser to `to` as an Ajax answer written by hand would.
fn by_hand(to: &str) -> Push {
    Push::answer(AjaxResponse {
        redirect: Some(to.to_owned()),
        ..AjaxResponse::default()
    })
}

/// What makes a push that sends the browser to a URL.
type Pushing = fn(&str) -> Push;

#[tokio::test]
async fn a_push_sends_the_browser_only_to_a_listed_origin_and_any_other_is_dropped() {
    let (logs, _guard) = Logs::capture();
    let world = World::default();
    let app = builder(&world).build();
    let pushes: [(&str, Pushing); 2] = [("Push::redirect", |to| Push::redirect(to)), ("by hand", by_hand)];
    for (what, push) in pushes {
        let mut tester = connected(app.clone(), &world).await;
        app.pusher().send(Topic::new(ORDERS), push(LISTED));
        tester.receive().await;
        assert_eq!(tester.left_for(), Some(SENT), "{what}");
        assert_eq!(
            tester.pushed().unwrap().answer.redirect.as_deref(),
            Some(SENT),
            "{what}"
        );
        assert!(logs.errors().is_empty(), "{what}");

        let mut tester = connected(app.clone(), &world).await;
        for to in UNLISTED {
            app.pusher().send(Topic::new(ORDERS), push(to));
            assert_refused(&logs, &format!("{what}: {to}"));
        }
        // Nor what a browser takes for another host's, nor what is not a page, which the client refused already.
        for to in ["//evil.example/?key=secret", "javascript:alert('secret')"] {
            app.pusher().send(Topic::new(ORDERS), push(to));
            let errors = logs.errors();
            assert_eq!(errors.len(), 1, "{what}: {to}");
            assert!(!format!("{errors:?}").contains("secret"), "{what}: {errors:?}");
        }
        tester.assert_no_push();
        app.pusher()
            .send(Topic::new(ORDERS), Push::new().message(json!("after")));
        tester.receive().await;
        assert_eq!(tester.pushed().unwrap().messages, [json!("after")], "{what}");
        assert_eq!(tester.left_for(), None, "{what}");
        tester.assert_no_push();
    }

    // A path of the application's goes as before.
    let mut tester = connected(app.clone(), &world).await;
    app.pusher().send(Topic::new(ORDERS), Push::redirect("/shop"));
    tester.receive().await;
    assert_eq!(tester.left_for(), None);
    tester.assert_page::<ShopPage>();
}

#[tokio::test]
async fn a_handler_s_push_sends_the_browser_only_to_a_listed_origin() {
    let (logs, _guard) = Logs::capture();
    let world = World::default();
    let app = builder(&world).build();
    let mut ana = connected(app.clone(), &world).await;
    let mut bea = connected(app.clone(), &world).await;

    world.push(LISTED);
    ana.click("push").await;
    bea.receive().await;
    assert_eq!(bea.left_for(), Some(SENT));

    let mut bea = connected(app.clone(), &world).await;
    for to in UNLISTED {
        world.push(to);
        ana.click("push").await;
        assert_refused(&logs, to);
    }
    bea.assert_no_push();
}

#[tokio::test]
async fn a_server_drops_a_push_to_an_origin_it_does_not_list_whoever_sent_it() {
    // Two servers on one bus, as during a deploy that lists a new origin: the push of the one that lists it reaches the
    // pages of that one alone.
    let (logs, _guard) = Logs::capture();
    let bus = Arc::new(MemoryPushBus::new());
    let world = World::default();
    let listing = builder(&world).push_bus(Arc::clone(&bus)).build();
    let other = App::builder()
        .mount::<ShopPage>("/shop")
        .push_bus(bus)
        .mode(Mode::Development)
        .build();
    let mut ana = connected(listing.clone(), &world).await;
    let mut bea = connected(other, &world).await;

    listing.pusher().send(Topic::new(ORDERS), Push::redirect(LISTED));

    ana.receive().await;
    assert_eq!(ana.left_for(), Some(SENT));
    assert_refused(&logs, "the server that does not list it");
    bea.assert_no_push();
    listing
        .pusher()
        .send(Topic::new(ORDERS), Push::new().message(json!("after")));
    bea.receive().await;
    assert_eq!(bea.pushed().unwrap().messages, [json!("after")]);
    assert_eq!(bea.left_for(), None);
}

#[tokio::test]
async fn an_ajax_listener_sends_the_browser_only_to_a_listed_origin() {
    let (logs, _guard) = Logs::capture();
    let world = World::default();
    let mut tester = tester(&world);
    tester.get("/shop").await;

    world.listener(Some(LISTED));
    tester.click("add").await;
    assert_eq!(tester.left_for(), Some(SENT));
    let redirect = tester.ajax_answer().and_then(|answer| answer.redirect.clone());
    assert_eq!(redirect.as_deref(), Some(SENT));

    for to in UNLISTED {
        world.listener(Some(to));
        tester.get("/shop").await;
        tester.click("add").await;
        assert_eq!(tester.status(), StatusCode::INTERNAL_SERVER_ERROR, "{to}");
        assert_eq!(tester.left_for(), None, "{to}");
        assert_refused(&logs, to);
    }

    world.listener(None);
    tester.get("/shop").await;
    tester.click("add").await;
    tester.assert_text("count", "1");
}

// The log.

/// An event logged: its level and its fields, the message among them.
#[derive(Debug)]
struct Logged {
    level: Level,
    fields: Vec<(String, String)>,
}

impl Logged {
    fn message(&self) -> &str {
        self.fields
            .iter()
            .find(|(name, _)| name == "message")
            .map(|(_, value)| value.as_str())
            .unwrap_or_default()
    }
}

impl field::Visit for Logged {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.fields.push((field.name().to_owned(), value.to_owned()));
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.fields.push((field.name().to_owned(), format!("{value:?}")));
    }
}

/// What this thread logs while the test runs, as a subscriber of `tracing` keeps it.
#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<Logged>>>);

impl Logs {
    /// Keeps what this thread logs until the guard goes.
    fn capture() -> (Self, tracing::subscriber::DefaultGuard) {
        let logs = Self::default();
        let guard = capture::set_default(logs.clone());
        (logs, guard)
    }

    /// The errors logged since it was last asked, which it forgets, with everything else logged meanwhile.
    fn errors(&self) -> Vec<Logged> {
        let mut all = self.0.lock().unwrap();
        all.drain(..).filter(|logged| logged.level == Level::ERROR).collect()
    }

    /// Everything logged since the errors were last asked for, as text.
    fn text(&self) -> String {
        format!("{:?}", self.0.lock().unwrap())
    }
}

impl tracing::Subscriber for Logs {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _span: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _span: &span::Id, _values: &span::Record<'_>) {}

    fn record_follows_from(&self, _span: &span::Id, _follows: &span::Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut logged = Logged {
            level: *event.metadata().level(),
            fields: Vec::new(),
        };
        event.record(&mut logged);
        self.0.lock().unwrap().push(logged);
    }

    fn enter(&self, _span: &span::Id) {}

    fn exit(&self, _span: &span::Id) {}
}
