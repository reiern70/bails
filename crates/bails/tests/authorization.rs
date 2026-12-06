//! Authorization in one place (#160): what a page and a resource need, the application's rule, the components that
//! need something, and the sign-in page, which sends the user on to where they were going.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bails::access::{Access, AccessContext, AccessRule, Requested, Shown};
use bails::state::SESSION_COOKIE;
use bails::{
    Answer, App, AppBuilder, BoxFuture, Callers, Component, ComponentExt, DataPage, Error, EventContext, Label, Link,
    Loaded, Markup, Mode, Page, PageContext, Params, RenderContext, Resource, ResourceContext, Result, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN};
use http::{HeaderName, Method, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

/// What the session keeps: who signed in, their roles, and the orders and notes that are theirs.
#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
    roles: Vec<String>,
    orders: Vec<u32>,
    notes: Vec<u32>,
}

/// How often the pages loaded their data, and the rule was asked for the components.
#[derive(Clone, Default)]
struct Counts {
    loads: Arc<AtomicUsize>,
    components: Arc<AtomicUsize>,
}

impl Counts {
    fn loads(&self) -> usize {
        self.loads.load(Ordering::SeqCst)
    }

    fn components(&self) -> usize {
        self.components.load(Ordering::SeqCst)
    }
}

// The application's rule.

struct Rule {
    counts: Counts,
    /// Whether it sends every anonymous visitor to sign in, on every page, the sign-in page among them.
    everywhere: bool,
}

impl AccessRule for Rule {
    type Need = &'static str;

    fn page(&self, cx: &AccessContext<'_>) -> Access {
        // No user may come from a network the application blocks.
        if cx.header("x-blocked").is_some() {
            return Access::Deny;
        }
        assert!(cx.header("cookie").is_none(), "the rule never reads the cookies");
        let Ok(visit) = cx.session::<Visit>() else {
            return Access::Deny;
        };
        let signed_in = visit.user.is_some();
        if self.everywhere {
            return Access::for_user(signed_in, || true);
        }
        match cx.route() {
            "/admin" => Access::for_user(signed_in, || visit.roles.iter().any(|role| role == "admin")),
            route if route.starts_with("/members") => Access::for_user(signed_in, || true),
            _ => Access::Allow,
        }
    }

    fn resource(&self, cx: &AccessContext<'_>) -> Access {
        assert_eq!(cx.requested(), Requested::Resource);
        let Ok(visit) = cx.session::<Visit>() else {
            return Access::Deny;
        };
        match cx.is_resource::<Report>() {
            true => Access::for_user(visit.user.is_some(), || visit.roles.iter().any(|role| role == "admin")),
            false => Access::Allow,
        }
    }

    fn component(&self, need: &&'static str, cx: &AccessContext<'_>) -> Shown {
        self.counts.components.fetch_add(1, Ordering::SeqCst);
        let Ok(visit) = cx.session::<Visit>() else {
            return Shown::Hidden;
        };
        match (visit.roles.iter().any(|role| role == need), *need) {
            (true, _) => Shown::Visible,
            (false, "editor") => Shown::Disabled,
            (false, _) => Shown::Hidden,
        }
    }
}

// An order: its owner's alone, by its id, which the page's own access checks.

#[derive(Serialize, Deserialize)]
struct OrderId {
    id: u32,
    tab: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Order {
    id: u32,
    tab: Option<String>,
    count: u32,
}

#[template("templates/authz_order.html")]
struct OrderView;

struct OrderPage;

impl DataPage for OrderPage {
    type Params = OrderId;
    type State = Order;
    type Data = ();

    fn access(params: Option<&OrderId>, cx: &AccessContext<'_>) -> Access {
        // Its parameters come from the stored state on every request but a fresh visit.
        let Some(order) = params else {
            return Access::Deny;
        };
        let Ok(visit) = cx.session::<Visit>() else {
            return Access::Deny;
        };
        Access::for_user(visit.user.is_some(), || visit.orders.contains(&order.id))
    }

    fn params(order: &Order) -> Option<OrderId> {
        Some(OrderId {
            id: order.id,
            tab: order.tab.clone(),
        })
    }

    async fn init(params: OrderId, _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            id: params.id,
            tab: params.tab,
            count: 0,
        })
    }

    async fn load(_order: &Order, cx: &PageContext<'_>) -> Result<()> {
        if let Some(counts) = cx.extension::<Counts>() {
            counts.loads.fetch_add(1, Ordering::SeqCst);
        }
        Ok(())
    }

    fn build(_page: &Loaded<Order, ()>) -> Box<dyn Component<Loaded<Order, ()>>> {
        Box::new(OrderView {
            id: Label::new(|order: &Loaded<Order, ()>| order.id),
            tab: Label::new(|order: &Loaded<Order, ()>| order.tab.clone().unwrap_or_else(|| "-".to_owned())),
            count: Label::new(|order: &Loaded<Order, ()>| order.count),
            // A page with a push has a socket (#14).
            news: Label::new(|_: &Loaded<Order, ()>| 0).on_push("news", |_: &mut Loaded<Order, ()>, _cx, _data| {}),
            export: Export,
            add: Link::new(|order: &mut Loaded<Order, ()>, cx| {
                order.count += 1;
                cx.add("count");
            }),
            // Two components that need the same: the rule is asked once a request for it.
            purge: Link::new(|order: &mut Loaded<Order, ()>, cx| {
                order.count = 0;
                cx.add("count");
            })
            .needs("admin"),
            archive: Label::new(|_: &Loaded<Order, ()>| "Archive").needs("admin"),
            edit: Link::new(|order: &mut Loaded<Order, ()>, cx| {
                order.count += 10;
                cx.add("count");
            })
            .needs("editor"),
            drop: Link::new(|order: &mut Loaded<Order, ()>, cx| {
                let id = order.id;
                change(cx, |visit| visit.orders.retain(|order| *order != id));
                cx.keep_page();
            }),
            drop_note: Link::new(|_: &mut Loaded<Order, ()>, cx| {
                change(cx, |visit| visit.notes.clear());
                cx.keep_page();
            }),
            demote: Link::new(|_: &mut Loaded<Order, ()>, cx| {
                change(cx, |visit| visit.roles.retain(|role| role != "admin"));
                cx.keep_page();
            }),
            // The user signs out, and the session and the page stay: the page's next request asks to sign in.
            forget: Link::new(|_: &mut Loaded<Order, ()>, cx| {
                change(cx, |visit| *visit = Visit::default());
                cx.keep_page();
            }),
        })
    }
}

/// The order's lines as a component's resource (#27).
struct Export;

impl Component<Loaded<Order, ()>> for Export {
    fn render(&self, markup: &Markup, order: &Loaded<Order, ()>, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.resource_url("csv");
        cx.set_attribute("data-url", &url);
        cx.render_element(markup, &(), order)
    }

    fn on_resource<'a>(
        &'a self,
        _name: &'a str,
        _params: &'a Params,
        order: &'a mut Loaded<Order, ()>,
        _cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        Box::pin(async move { Ok(Answer::text(format!("order {}", order.id))) })
    }
}

// A note: its owner's alone too, but its state does not give its parameters, so `load` checks it.

#[derive(Serialize, Deserialize)]
struct NoteId {
    id: u32,
}

#[derive(Serialize, Deserialize)]
struct Note {
    id: u32,
    count: u32,
}

#[template("templates/authz_note.html")]
struct NoteView;

struct NotePage;

impl DataPage for NotePage {
    type Params = NoteId;
    type State = Note;
    type Data = ();

    fn access(params: Option<&NoteId>, cx: &AccessContext<'_>) -> Access {
        let Ok(visit) = cx.session::<Visit>() else {
            return Access::Deny;
        };
        match params {
            Some(note) => Access::for_user(visit.user.is_some(), || visit.notes.contains(&note.id)),
            // Not the URL's, which the browser can change: `load` checks the note of the stored state.
            None => Access::Allow,
        }
    }

    async fn init(params: NoteId, _cx: &PageContext<'_>) -> Result<Note> {
        Ok(Note {
            id: params.id,
            count: 0,
        })
    }

    async fn load(note: &Note, cx: &PageContext<'_>) -> Result<()> {
        if !cx.session::<Visit>()?.notes.contains(&note.id) {
            return Err(Error::forbidden("not the user's note"));
        }
        Ok(())
    }

    fn build(_page: &Loaded<Note, ()>) -> Box<dyn Component<Loaded<Note, ()>>> {
        Box::new(NoteView {
            id: Label::new(|note: &Loaded<Note, ()>| note.id),
            count: Label::new(|note: &Loaded<Note, ()>| note.count),
            add: Link::new(|note: &mut Loaded<Note, ()>, cx| {
                note.count += 1;
                cx.add("count");
            }),
        })
    }
}

// The plain pages: the home page, the administrator's, one closed to everyone, and one whose component needs a value of
// another type than the rule's.

#[template("templates/authz_plain.html")]
struct PlainView;

fn plain<S: Send + Sync + 'static>(title: &'static str) -> Box<dyn Component<S>> {
    Box::new(PlainView {
        title: Label::new(move |_: &S| title),
    })
}

macro_rules! plain_page {
    ($page:ident, $title:literal) => {
        struct $page;

        impl Page for $page {
            type Params = ();
            type State = ();

            async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
                Ok(())
            }

            fn build(_state: &()) -> Box<dyn Component<()>> {
                plain($title)
            }
        }
    };
}

plain_page!(HomePage, "Home");
plain_page!(AdminPage, "Admin");

/// Under `/members`, whose rule sends an anonymous visitor to sign in, but closed to everyone by itself.
struct ClosedPage;

impl Page for ClosedPage {
    type Params = ();
    type State = ();

    fn access(_params: Option<&()>, _cx: &AccessContext<'_>) -> Access {
        Access::Deny
    }

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        plain("Closed")
    }
}

/// A page whose component needs a number, while the rule's need is a role's name.
struct OddPage;

impl Page for OddPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(PlainView {
            title: Label::new(|_: &()| "Odd").needs(42_u32),
        })
    }
}

// The sign-in page, which sends the browser on.

#[template("templates/authz_sign_in.html")]
struct SignInView;

struct SignInPage;

impl Page for SignInPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(SignInView {
            ana: Link::new(|_: &mut (), cx| {
                sign_in(cx, "ana", &[], &[7, 8]);
            }),
            root: Link::new(|_: &mut (), cx| {
                sign_in(cx, "root", &["admin", "editor"], &[7]);
            }),
        })
    }
}

/// Signs `user` in with `roles` and `orders`, renews the session, and sends the browser on to where it was going, or
/// home.
fn sign_in(cx: &mut EventContext<'_>, user: &str, roles: &[&str], orders: &[u32]) {
    change(cx, |visit| {
        visit.user = Some(user.to_owned());
        visit.roles = roles.iter().map(|role| (*role).to_owned()).collect();
        visit.orders = orders.to_vec();
        visit.notes = vec![3];
    });
    cx.renew_session();
    if !cx.continue_to_destination()
        && let Err(error) = cx.redirect::<HomePage>(())
    {
        cx.fail(error);
    }
}

fn change(cx: &mut EventContext<'_>, change: impl FnOnce(&mut Visit)) {
    let changed = cx.session::<Visit>().map(|mut visit| change(&mut visit));
    if let Err(error) = changed {
        cx.fail(error);
    }
}

/// The sales of a year: the administrator's, and of no year before 2000, which the resource refuses by itself.
struct Report;

#[derive(Serialize, Deserialize)]
struct Year {
    year: u16,
}

impl Resource for Report {
    type Params = Year;

    const METHODS: &'static [Method] = &[Method::GET, Method::POST];
    const CALLERS: Callers = Callers::Anyone;

    fn access(year: &Year, _cx: &AccessContext<'_>) -> Access {
        match year.year < 2000 {
            true => Access::Deny,
            false => Access::Allow,
        }
    }

    async fn respond(year: Year, _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::text(format!("sales of {}", year.year)))
    }
}

fn builder(counts: &Counts, everywhere: bool) -> AppBuilder {
    App::builder()
        .mount::<HomePage>("/home")
        .mount::<AdminPage>("/admin")
        .mount::<ClosedPage>("/members/closed")
        .mount::<OrderPage>("/orders/{id}")
        .mount::<NotePage>("/notes/{id}")
        .mount::<OddPage>("/odd")
        .mount::<SignInPage>("/sign-in")
        .mount_resource::<Report>("/reports/{year}")
        .session::<Visit>()
        .mode(Mode::Development)
        .extension(counts.clone())
        .access_rule(Rule {
            counts: counts.clone(),
            everywhere,
        })
        .sign_in_page::<SignInPage>(())
}

fn tester_and_counts() -> (Tester, Counts) {
    let counts = Counts::default();
    (Tester::new(builder(&counts, false).build()), counts)
}

/// A tester signed in by `link` on the sign-in page, on order 7's lines.
async fn on_the_order(link: &str) -> (Tester, Counts) {
    let (mut tester, counts) = tester_and_counts();
    tester.get("/sign-in").await.click(link).await;
    tester.assert_page::<HomePage>();
    tester.get("/orders/7?tab=lines").await;
    tester.assert_page::<OrderPage>();
    (tester, counts)
}

/// The answer of a request of the tester's session by hand: `method` to `url`, with `headers`, and a body.
async fn send(
    tester: &Tester,
    method: Method,
    url: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> (StatusCode, Bytes) {
    let mut request = Request::builder()
        .method(method)
        .uri(url)
        .header(HOST, "app.test")
        .header(ORIGIN, "http://app.test");
    if let Some(cookie) = tester.cookie(SESSION_COOKIE) {
        request = request.header(COOKIE, format!("{SESSION_COOKIE}={cookie}"));
    }
    for (name, value) in headers {
        request = request.header(HeaderName::from_bytes(name.as_bytes()).unwrap(), *value);
    }
    let request = request.body(Full::new(Bytes::copy_from_slice(body))).unwrap();
    let mut app = tester.app().clone();
    let answer = app.call(request).await.unwrap();
    let status = answer.status();
    (status, answer.into_body().collect().await.unwrap().to_bytes())
}

/// The request token of the tester's page.
fn request_token(tester: &Tester) -> String {
    tester
        .html()
        .split("name=\"bails-token\" content=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("the request token")
        .to_owned()
}

/// Sends the event at `url` by Ajax, by hand, with the page's state token `state`.
async fn post_event(tester: &Tester, url: &str, token: &str, state: &str) -> StatusCode {
    let form = format!("bails-token={token}&bails-state={state}");
    let headers = [
        ("bails-ajax", "1"),
        (CONTENT_TYPE.as_str(), "application/x-www-form-urlencoded"),
    ];
    send(tester, Method::POST, url, &headers, form.as_bytes()).await.0
}

/// The state token of the page as the last Ajax answer left it.
fn state(tester: &Tester) -> String {
    tester
        .ajax_answer()
        .and_then(|answer| answer.state.clone())
        .expect("the state the Ajax answer gave")
}

/// The URL of the event `event` of the component at `path` on the tester's page.
fn event_url(tester: &Tester, path: &str, event: &str) -> String {
    tester
        .element(path)
        .and_then(|element| element.attribute(&format!("data-bails-on-{event}")).map(str::to_owned))
        .unwrap_or_else(|| panic!("the URL of {path}'s {event}"))
}

#[tokio::test]
async fn an_anonymous_visitor_signs_in_and_comes_back_to_the_page_with_its_parameters() {
    let (mut tester, _) = tester_and_counts();

    tester.get("/orders/7?tab=lines").await;

    tester.assert_page::<SignInPage>();
    let before = tester.session_id().expect("the session is kept for the destination");
    tester.click("ana").await;
    tester
        .assert_page::<OrderPage>()
        .assert_text("id", "7")
        .assert_text("tab", "lines");
    assert!(tester.url().starts_with("/orders/7?tab=lines"), "{}", tester.url());
    assert_ne!(tester.session_id(), Some(before), "the login renewed the session");
}

#[tokio::test]
async fn a_signed_in_user_who_lacks_the_right_is_refused_and_not_sent_to_sign_in() {
    let (mut tester, _) = on_the_order("ana").await;

    // The rule's.
    tester.get("/admin").await;
    tester.assert_status(StatusCode::FORBIDDEN);
    // The page's own, by the order the URL names.
    tester.get("/orders/9").await;
    tester.assert_status(StatusCode::FORBIDDEN);
    tester.get("/orders/8").await;
    tester.assert_page::<OrderPage>().assert_text("id", "8");

    // The administrator may.
    let (mut tester, _) = on_the_order("root").await;
    tester.get("/admin").await;
    tester.assert_page::<AdminPage>();
}

#[tokio::test]
async fn a_deny_wins_over_a_sign_in_whichever_side_says_it() {
    let (mut tester, _) = tester_and_counts();

    // The rule asks an anonymous visitor to sign in under `/members`, and the page denies.
    tester.get("/members/closed").await;
    tester.assert_status(StatusCode::FORBIDDEN);

    // The page asks to sign in, and the rule denies every user from a blocked network.
    tester.set_header(HeaderName::from_static("x-blocked"), "1");
    tester.get("/orders/7").await;
    tester.assert_status(StatusCode::FORBIDDEN);

    // Neither denies: to sign in.
    let (mut anonymous, _) = tester_and_counts();
    anonymous.get("/orders/7").await;
    anonymous.assert_page::<SignInPage>();
}

#[tokio::test]
async fn every_refusal_answers_the_same_bytes() {
    for mode in [Mode::Development, Mode::Production] {
        let counts = Counts::default();
        let mut refused = Vec::new();
        let mut anonymous = Tester::new(builder(&counts, false).mode(mode).build());
        // The page's own Deny, over the rule's sign-in.
        anonymous.get("/members/closed").await;
        anonymous.assert_status(StatusCode::FORBIDDEN);
        refused.push(anonymous.html().to_owned());
        // The rule's Deny, over the page's sign-in.
        anonymous.set_header(HeaderName::from_static("x-blocked"), "1");
        anonymous.get("/orders/9").await;
        anonymous.assert_status(StatusCode::FORBIDDEN);
        refused.push(anonymous.html().to_owned());
        // A sign-in on the sign-in page itself, in an application whose rule asks every anonymous visitor to sign in.
        let mut everywhere = Tester::new(builder(&counts, true).mode(mode).build());
        everywhere.get("/sign-in").await;
        everywhere.assert_status(StatusCode::FORBIDDEN);
        refused.push(everywhere.html().to_owned());
        if mode == Mode::Development {
            // A user who signed in: the rule's Deny, and the page's own.
            let (mut ana, _) = on_the_order("ana").await;
            for url in ["/admin", "/orders/9"] {
                ana.get(url).await;
                ana.assert_status(StatusCode::FORBIDDEN);
                refused.push(ana.html().to_owned());
            }
        }

        let first = &refused[0];
        assert!(refused.iter().all(|body| body == first), "{mode:?}: {refused:#?}");
        assert!(
            !first.contains("dmin") && !first.contains("rder") && !first.contains("losed"),
            "{first}"
        );
    }
}

#[tokio::test]
async fn a_sign_in_without_a_sign_in_page_or_on_it_is_refused() {
    let counts = Counts::default();
    let rule = Rule {
        counts: counts.clone(),
        everywhere: false,
    };
    let app = App::builder()
        .mount::<OrderPage>("/orders/{id}")
        .session::<Visit>()
        .access_rule(rule)
        .build();
    let mut tester = Tester::new(app);
    tester.get("/orders/7").await;
    tester.assert_status(StatusCode::FORBIDDEN);

    let mut tester = Tester::new(builder(&counts, true).build());
    tester.get("/home").await;
    assert_eq!(tester.url(), "/sign-in", "sent to sign in, once");
    tester.assert_status(StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_version_of_a_page_the_session_may_no_longer_open_is_refused_before_its_data_loads() {
    let (mut tester, counts) = on_the_order("ana").await;
    tester.click("add").await;
    tester.assert_text("count", "1");
    tester.click("drop").await;
    let loads = counts.loads();

    tester.reload().await;

    tester.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(counts.loads(), loads, "no load");
}

#[tokio::test]
async fn an_event_and_a_component_resource_of_a_page_no_longer_allowed_are_refused_before_its_data_loads() {
    let (mut tester, counts) = on_the_order("ana").await;
    let export = tester
        .element("export")
        .and_then(|export| export.attribute("data-url").map(str::to_owned))
        .expect("the export's URL");
    assert_eq!(tester.fetch_url(&export).await.text(), "order 7");
    tester.click("drop").await;
    let loads = counts.loads();

    tester.click("add").await;
    tester.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(counts.loads(), loads, "no load");

    let fetched = tester.fetch_url(&export).await;
    assert_eq!(fetched.status(), StatusCode::FORBIDDEN);
    assert_eq!(counts.loads(), loads, "no load");
}

#[tokio::test]
async fn an_event_of_a_page_its_url_was_changed_for_is_asked_about_the_stored_states_order() {
    let (mut tester, counts) = on_the_order("ana").await;
    let url = event_url(&tester, "add", "click");
    let token = request_token(&tester);
    tester.click("drop").await;
    let state = state(&tester);
    let loads = counts.loads();

    // Order 8 is Ana's, but the state token is order 7's.
    let changed = url.replace("/orders/7", "/orders/8");
    assert_ne!(changed, url);
    assert_eq!(
        post_event(&tester, &changed, &token, &state).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(counts.loads(), loads, "no load");
}

#[tokio::test]
async fn a_page_whose_state_gives_no_parameters_checks_its_object_in_load() {
    let (mut tester, counts) = on_the_order("ana").await;
    tester.get("/notes/4").await;
    tester.assert_status(StatusCode::FORBIDDEN);
    tester.get("/notes/3").await;
    tester.assert_page::<NotePage>();
    tester.click("add").await;
    tester.assert_text("count", "1");
    let url = event_url(&tester, "add", "click");
    let token = request_token(&tester);
    let state = state(&tester);
    let version = tester.url().to_owned();

    // The note is taken away, on another page.
    tester.get("/orders/7").await.click("drop_note").await;
    let loads = counts.loads();

    // Its page's version and event are refused by its `load`.
    assert_eq!(post_event(&tester, &url, &token, &state).await, StatusCode::FORBIDDEN);
    tester.get(&version).await;
    tester.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(
        counts.loads(),
        loads,
        "the order's page counts its loads, the note's does not"
    );
}

#[tokio::test]
async fn an_ajax_event_of_an_anonymous_visitor_goes_to_sign_in_and_back_to_the_page() {
    let (mut tester, _) = on_the_order("ana").await;
    tester.click("forget").await;

    tester.click("add").await;

    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.redirect.as_deref(), Some("/sign-in"));
    tester.assert_page::<SignInPage>();
    tester.click("ana").await;
    tester.assert_page::<OrderPage>().assert_text("count", "0");
    assert!(tester.url().starts_with("/orders/7?tab=lines"), "{}", tester.url());
    assert!(!tester.url().contains("e="), "not the event's URL: {}", tester.url());
}

#[tokio::test]
async fn an_event_without_the_client_or_over_the_socket_goes_back_to_the_page_too() {
    let (mut tester, _) = on_the_order("ana").await;
    tester.click("forget").await;
    tester.set_javascript(false);
    tester.click("add").await;
    tester.assert_page::<SignInPage>();
    tester.click("ana").await;
    tester.assert_page::<OrderPage>();
    assert!(tester.url().starts_with("/orders/7?tab=lines"), "{}", tester.url());

    let counts = Counts::default();
    let mut tester = Tester::new(builder(&counts, false).websockets().build());
    tester.get("/sign-in").await.click("ana").await;
    tester.get("/orders/7?tab=lines").await;
    tester.connect().await;
    assert!(tester.events_by_socket());
    tester.click("forget").await;
    tester.click("add").await;
    tester.assert_page::<SignInPage>();
    tester.click("ana").await;
    tester.assert_page::<OrderPage>();
    assert!(tester.url().starts_with("/orders/7?tab=lines"), "{}", tester.url());
}

#[tokio::test]
async fn a_resource_asked_to_sign_in_sends_a_navigation_there_and_refuses_the_rest() {
    let (mut tester, _) = on_the_order("ana").await;
    let export = tester
        .element("export")
        .and_then(|export| export.attribute("data-url").map(str::to_owned))
        .expect("the export's URL");
    tester.click("forget").await;

    // A component's resource.
    assert_eq!(tester.fetch_url(&export).await.status(), StatusCode::FORBIDDEN);
    let (status, _) = send(&tester, Method::GET, &export, &[("sec-fetch-mode", "cors")], b"").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    tester.set_header(HeaderName::from_static("sec-fetch-mode"), "navigate");
    let fetched = tester.fetch_url(&export).await;
    assert_eq!(fetched.status(), StatusCode::SEE_OTHER);
    assert_eq!(fetched.header(LOCATION), Some("/sign-in"));

    // A mounted resource.
    let fetched = tester.fetch::<Report>(Year { year: 2026 }).await;
    assert_eq!(fetched.status(), StatusCode::SEE_OTHER);
    assert_eq!(fetched.header(LOCATION), Some("/sign-in"));

    // Neither is remembered.
    tester.get("/sign-in").await.click("ana").await;
    tester.assert_page::<HomePage>();

    // The resource's own Deny, and the rule's for a user who is no administrator.
    assert_eq!(
        tester.fetch::<Report>(Year { year: 1999 }).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        tester.fetch::<Report>(Year { year: 2026 }).await.status(),
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn a_refused_resource_reads_no_body() {
    let counts = Counts::default();
    // Enough for the events' forms, not for the body sent.
    let app = builder(&counts, false).body_limit(1024).build();
    let mut tester = Tester::new(app);
    tester.get("/home").await;
    let body = vec![b'x'; 4096];

    let (status, _) = send(&tester, Method::POST, "/reports/2026", &[], &body).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "refused before the body was read");
    let (status, _) = send(&tester, Method::POST, "/reports/1999", &[], &body).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Allowed, the body is read, and is too large.
    tester.get("/sign-in").await.click("root").await;
    let (status, _) = send(&tester, Method::POST, "/reports/2026", &[], &body).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let (status, sales) = send(&tester, Method::POST, "/reports/2026", &[], b"").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(&sales[..], b"sales of 2026");
}

#[tokio::test]
async fn a_prefetch_goes_to_sign_in_and_remembers_nothing() {
    let (mut tester, _) = tester_and_counts();
    tester.set_header(HeaderName::from_static("sec-purpose"), "prefetch");
    tester.get("/orders/7").await;
    tester.assert_page::<SignInPage>();

    tester.click("ana").await;

    tester.assert_page::<HomePage>();
}

#[tokio::test]
async fn components_are_shown_disabled_or_hidden_by_the_rule_and_refuse_their_events() {
    let (mut tester, _) = on_the_order("ana").await;
    tester.assert_invisible("purge").assert_invisible("archive");
    tester.assert_visible("edit");
    assert!(
        tester
            .element("edit")
            .is_some_and(|edit| edit.attribute("data-bails-on-click").is_none()),
        "disabled: no event"
    );
    // Their events, sent by hand, are refused.
    let add = event_url(&tester, "add", "click");
    let token = request_token(&tester);
    tester.click("add").await;
    for event in ["purge.click", "edit.click"] {
        let url = add.replace("add.click", event);
        let state = state(&tester);
        assert_eq!(
            post_event(&tester, &url, &token, &state).await,
            StatusCode::FORBIDDEN,
            "{event}"
        );
    }

    let (mut tester, _) = on_the_order("root").await;
    tester.assert_visible("purge").assert_visible("archive");
    tester.click("edit").await;
    tester.assert_text("count", "10");
    tester.click("purge").await;
    tester.assert_text("count", "0");
}

#[tokio::test]
async fn a_right_taken_away_takes_effect_on_the_next_request() {
    let (mut tester, _) = on_the_order("root").await;
    tester.assert_visible("purge");
    let url = event_url(&tester, "purge", "click");
    let token = request_token(&tester);

    tester.click("demote").await;

    // The page the browser still shows has the purge's link: its event is refused, by Ajax too.
    let state = state(&tester);
    assert_eq!(post_event(&tester, &url, &token, &state).await, StatusCode::FORBIDDEN);
    tester.reload().await;
    tester.assert_invisible("purge");
    tester.assert_visible("edit");
}

#[tokio::test]
async fn the_rule_is_asked_once_a_request_for_each_need() {
    let (mut tester, counts) = on_the_order("root").await;
    let before = counts.components();

    tester.reload().await;

    // `admin`, which two components need, and `editor`.
    assert_eq!(counts.components() - before, 2);

    // An event asks before its handler, for the components on the way to its own, and again after it, for those
    // the answer renders.
    let before = counts.components();
    tester.click("purge").await;
    let asked = counts.components() - before;
    assert!((1..=4).contains(&asked), "{asked}");
}

#[tokio::test]
async fn a_need_of_another_type_than_the_rules_fails_in_a_debug_build() {
    let (mut tester, _) = tester_and_counts();

    tester.get("/odd").await;

    if cfg!(debug_assertions) {
        tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    } else {
        tester.assert_page::<OddPage>().assert_invisible("title");
    }
}

#[tokio::test]
async fn the_rule_sees_the_kind_of_request_and_the_page() {
    struct Seen(Arc<std::sync::Mutex<Vec<String>>>);

    impl AccessRule for Seen {
        type Need = &'static str;

        fn page(&self, cx: &AccessContext<'_>) -> Access {
            let line = format!(
                "{:?} {} {} {}",
                cx.requested(),
                cx.page().unwrap_or("-").rsplit("::").next().unwrap_or("-"),
                cx.route(),
                cx.is::<OrderPage>()
            );
            self.0.lock().unwrap().push(line);
            Access::Allow
        }
    }

    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let app = App::builder()
        .mount::<HomePage>("/home")
        .mount::<OrderPage>("/orders/{id}")
        .mount::<SignInPage>("/sign-in")
        .session::<Visit>()
        .mode(Mode::Development)
        .access_rule(Seen(Arc::clone(&seen)))
        .build();
    let mut tester = Tester::new(app);
    tester.get("/sign-in").await.click("ana").await;
    tester.get("/orders/7").await;
    tester.click("add").await;
    let export = tester
        .element("export")
        .and_then(|export| export.attribute("data-url").map(str::to_owned))
        .expect("the export's URL");
    tester.fetch_url(&export).await;
    tester.reload().await;

    let seen = seen.lock().unwrap().clone();
    assert_eq!(
        seen,
        [
            "Visit SignInPage /sign-in false",
            "Event SignInPage /sign-in false",
            "Visit HomePage /home false",
            "Visit OrderPage /orders/{id} true",
            "Event OrderPage /orders/{id} true",
            "ComponentResource OrderPage /orders/{id} true",
            "Version OrderPage /orders/{id} true",
        ]
    );
}
