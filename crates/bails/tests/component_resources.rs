//! Component resources (#27): URLs that answer for one component of a page, reading the page's state.
//!
//! What a user's browser does, fetching a table's rows or an export from the URLs the page writes, is driven with the
//! tester. What the protocol says, the uploads with their tokens and origins and the Ajax answers, goes through
//! requests built by hand.

use bails::ajax::AJAX_HEADER;
use bails::{
    Answer, App, BoxFuture, Component, ComponentExt, DataPage, Error, ErrorKind, Handle, Label, Link, Loaded, Markup,
    Mode, PageContext, Params, RenderContext, ResourceContext, Result, Texts, template,
};
use bails_test::{Tester, without_renders};
use bytes::Bytes;
use http::header::{ALLOW, CONTENT_TYPE, COOKIE, HOST, ORIGIN, SET_COOKIE};
use http::{HeaderMap, Method, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tower_service::Service;

const ARCHIVE: Handle = Handle::new();
const ORDERS: Handle = Handle::new();

// The page.

#[template("templates/orders.html")]
struct OrdersView;

#[derive(Serialize, Deserialize)]
struct CustomerId {
    id: u32,
}

#[derive(Serialize, Deserialize)]
struct Shown {
    customer: u32,
    archived: bool,
    locked: bool,
    notes: Vec<String>,
}

/// An order, as the database has it.
struct Order {
    number: u32,
    total: u32,
}

type View = Loaded<Shown, Vec<Order>>;

/// A component whose element gets the URL of one of its resources in `attribute`.
struct WithUrl {
    attribute: &'static str,
    resource: &'static str,
}

impl<S> Component<S> for WithUrl {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.resource_url(self.resource);
        cx.set_attribute(self.attribute, &url);
        cx.render_element(markup, &(), state)
    }
}

/// Notes added by `POST`, from a form's `note` or the body; a `GET` lists them, and what it changes is dropped.
struct Notes;

impl Component<View> for Notes {
    fn render(&self, markup: &Markup, state: &View, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.resource_url("notes");
        cx.set_attribute("data-notes-url", &url);
        cx.render_element(markup, &(), state)
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        page: &'a mut View,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        Box::pin(async move {
            if name != "notes" {
                return Err(Error::new(ErrorKind::NotFound, format!("no resource {name}")));
            }
            assert_eq!(cx.path().as_str(), "notes");
            assert!(cx.session_id().is_some());
            if cx.method() == Method::POST {
                let note = params
                    .get("note")
                    .map(str::to_owned)
                    .unwrap_or_else(|| String::from_utf8_lossy(cx.body()).into_owned());
                page.notes.push(note);
                return Answer::json(&json!({ "notes": page.notes.len() }));
            }
            page.notes.push("seen".into());
            Answer::json(&page.notes)
        })
    }
}

struct OrdersPage;

impl DataPage for OrdersPage {
    type Params = CustomerId;
    type State = Shown;
    type Data = Vec<Order>;

    async fn init(params: CustomerId, _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            customer: params.id,
            archived: false,
            locked: true,
            notes: Vec::new(),
        })
    }

    async fn load(state: &Shown, _cx: &PageContext<'_>) -> Result<Vec<Order>> {
        Ok((1..=5)
            .map(|n| Order {
                number: state.customer * 100 + n,
                total: n * 10,
            })
            .collect())
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(OrdersView {
            orders: WithUrl {
                attribute: "data-rows-url",
                resource: "rows",
            }
            .with_resource("rows", |params, page: &mut View, _cx| {
                let number: usize = params.get("page").and_then(|page| page.parse().ok()).unwrap_or(1);
                let rows: Vec<Value> = page
                    .data()
                    .iter()
                    .skip((number - 1) * 2)
                    .take(2)
                    .map(|order| json!({ "number": order.number, "total": order.total }))
                    .collect();
                Answer::json(&json!({ "customer": page.customer, "page": number, "rows": rows }))
            })
            .with_resource_async(
                "total",
                |_params: &Params, page: &mut View, cx: &ResourceContext<'_>| {
                    Box::pin(async move {
                        tokio::task::yield_now().await;
                        let total: u32 = page.data().iter().map(|order| order.total).sum();
                        Answer::json(&json!({ "of": cx.path().as_str(), "total": total }))
                    })
                },
            )
            .handle(ORDERS),
            export: WithUrl {
                attribute: "href",
                resource: "csv",
            }
            .with_resource("csv", |_params, page: &mut View, cx| {
                let mut csv = cx.text("csv-header")? + "\n";
                for order in page.data() {
                    csv.push_str(&format!("{},{}\n", order.number, order.total));
                }
                Ok(Answer::bytes("text/csv; charset=utf-8", csv).download(&format!("orders-{}.csv", page.customer)))
            }),
            archive: WithUrl {
                attribute: "data-url",
                resource: "data",
            }
            .with_resource("data", |_params, _page: &mut View, _cx| Answer::json(&"archived"))
            .visible_when(|page: &View| page.archived)
            .with_placeholder()
            .handle(ARCHIVE),
            locked: WithUrl {
                attribute: "data-url",
                resource: "data",
            }
            .with_resource("data", |_params, _page: &mut View, _cx| Answer::json(&"locked"))
            .enabled_when(|page: &View| !page.locked),
            notes: Notes,
            count: Label::new(|page: &View| page.notes.len()),
            show: Link::new(|page: &mut View, cx| {
                page.archived = true;
                cx.add(&ORDERS);
                cx.add(&ARCHIVE);
            }),
        })
    }
}

fn app(mode: Mode) -> App {
    let texts = Texts::builder()
        .add("en", "csv-header = Order,Total")
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<OrdersPage>("/customers/{id}")
        .texts(texts)
        .mode(mode)
        .build()
}

/// The value of the attribute `name` of the component at `path` on the tester's current page.
fn attribute(tester: &Tester, path: &str, name: &str) -> String {
    let element = tester
        .element(path)
        .unwrap_or_else(|| panic!("no `{path}` on the page"));
    element
        .attribute(name)
        .unwrap_or_else(|| panic!("`{path}` has no {name}"))
        .to_owned()
}

// What a user's browser does.

#[tokio::test]
async fn a_component_answers_json_from_its_pages_state_and_data() {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<OrdersPage>(CustomerId { id: 42 }).await;

    let url = attribute(&tester, "orders", "data-rows-url");
    assert!(
        url.starts_with("/customers/42?s=") && url.ends_with("&r=orders.rows"),
        "{url}"
    );

    let rows = tester.fetch_url(format!("{url}&page=2")).await;
    assert_eq!(rows.status(), StatusCode::OK);
    assert_eq!(rows.content_type(), Some("application/json"));
    assert_eq!(
        rows.json::<Value>(),
        json!({ "customer": 42, "page": 2, "rows": [
            { "number": 4203, "total": 30 },
            { "number": 4204, "total": 40 },
        ] })
    );
    assert!(rows.header(SET_COOKIE).is_none());
}

#[tokio::test]
async fn a_component_answers_with_what_its_handler_waited_for() {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<OrdersPage>(CustomerId { id: 42 }).await;

    let url = attribute(&tester, "orders", "data-rows-url").replace("orders.rows", "orders.total");
    let total = tester.fetch_url(url).await;
    assert_eq!(total.status(), StatusCode::OK);
    assert_eq!(total.json::<Value>(), json!({ "of": "orders", "total": 150 }));
}

#[tokio::test]
async fn a_component_answers_a_download_with_its_texts() {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<OrdersPage>(CustomerId { id: 7 }).await;

    let export = tester.fetch_url(attribute(&tester, "export", "href")).await;

    assert_eq!(export.status(), StatusCode::OK);
    assert_eq!(export.content_type(), Some("text/csv; charset=utf-8"));
    assert_eq!(export.file_name().as_deref(), Some("orders-7.csv"));
    assert_eq!(export.text(), "Order,Total\n701,10\n702,20\n703,30\n704,40\n705,50\n");
    tester.assert_page::<OrdersPage>();
}

#[tokio::test]
async fn a_hidden_or_disabled_component_answers_nothing() {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<OrdersPage>(CustomerId { id: 42 }).await;
    let rows = attribute(&tester, "orders", "data-rows-url");
    let other = |resource: &str| rows.replace("r=orders.rows", &format!("r={resource}"));

    for (resource, status) in [
        ("archive.data", StatusCode::FORBIDDEN),
        ("locked.data", StatusCode::FORBIDDEN),
        ("nowhere.data", StatusCode::NOT_FOUND),
        ("orders.nothing", StatusCode::NOT_FOUND),
        ("orders", StatusCode::BAD_REQUEST),
    ] {
        let answer = tester.fetch_url(other(resource)).await;
        assert_eq!(answer.status(), status, "{resource}: {}", answer.text());
        assert_eq!(answer.content_type(), Some("text/plain; charset=utf-8"));
    }

    tester.click("show").await;
    let archive = tester.fetch_url(attribute(&tester, "archive", "data-url")).await;
    assert_eq!(archive.status(), StatusCode::OK);
    assert_eq!(archive.json::<String>(), "archived");
}

#[tokio::test]
async fn another_session_cannot_read_a_pages_resources() {
    let mut owner = Tester::new(app(Mode::Development));
    owner.start::<OrdersPage>(CustomerId { id: 42 }).await;
    let url = attribute(&owner, "orders", "data-rows-url");

    let mut stranger = Tester::new(owner.app().clone());
    let without = stranger.fetch_url(url.clone()).await;
    assert_eq!(without.status(), StatusCode::FORBIDDEN, "no session");
    assert!(without.header(SET_COOKIE).is_none());

    stranger.start::<OrdersPage>(CustomerId { id: 9 }).await;
    let with_another = stranger.fetch_url(url).await;
    assert_eq!(
        with_another.status(),
        StatusCode::GONE,
        "another session's state is not found"
    );
    assert!(!with_another.text().contains("4201"));
}

#[tokio::test]
async fn a_get_changes_nothing() {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<OrdersPage>(CustomerId { id: 42 }).await;
    let url = attribute(&tester, "notes", "data-notes-url");

    for _ in 0..2 {
        let notes = tester.fetch_url(url.clone()).await;
        assert_eq!(notes.json::<Vec<String>>(), ["seen"]);
        assert!(notes.header("bails-state").is_none());
    }
}

// What the protocol says.

struct Browser {
    app: App,
    cookie: Option<String>,
}

struct Answered {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

impl Answered {
    /// The content of the `<meta name="…">` element.
    fn meta(&self, name: &str) -> String {
        self.after(&format!("<meta name=\"{name}\" content=\""))
    }

    /// The value of the first attribute `name`.
    fn attribute(&self, name: &str) -> String {
        self.after(&format!(" {name}=\""))
    }

    fn after(&self, start: &str) -> String {
        let from = self
            .body
            .find(start)
            .unwrap_or_else(|| panic!("no {start} in {}", self.body))
            + start.len();
        self.body[from..].split('"').next().unwrap().replace("&amp;", "&")
    }
}

impl Browser {
    fn new() -> Self {
        Self {
            app: app(Mode::Production),
            cookie: None,
        }
    }

    async fn send(&mut self, request: http::request::Builder, body: &str) -> Answered {
        let mut request = request.header(HOST, "app.test");
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie);
        }
        let response = self
            .app
            .call(request.body(Full::new(Bytes::from(body.to_owned()))).unwrap())
            .await
            .unwrap();
        let (parts, body) = response.into_parts();
        if let Some(cookie) = parts.headers.get(SET_COOKIE) {
            self.cookie = Some(cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        Answered {
            status: parts.status,
            headers: parts.headers,
            body: String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap(),
        }
    }

    async fn get(&mut self, url: &str) -> Answered {
        self.send(Request::get(url), "").await
    }
}

/// A `POST` to `url` from the page's own site, with `headers`.
fn post(url: &str, headers: &[(&str, &str)]) -> http::request::Builder {
    let mut request = Request::post(url).header(ORIGIN, "http://app.test");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    request
}

#[tokio::test]
async fn a_post_changes_the_state_and_gives_the_new_token() {
    let mut browser = Browser::new();
    let page = browser.get("/customers/42").await;
    let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
    let url = page.attribute("data-notes-url");
    // A resource's URL names the version; the page's events bring its render too (#176).
    assert_eq!(
        url,
        format!("/customers/42?s={}&r=notes.notes", without_renders(&state))
    );

    let noted = browser.send(post(&url, &[("bails-token", &token)]), "buy milk").await;
    assert_eq!(noted.status, StatusCode::OK, "{}", noted.body);
    assert_eq!(
        serde_json::from_str::<Value>(&noted.body).unwrap(),
        json!({ "notes": 1 })
    );
    let next = noted.headers["bails-state"].to_str().unwrap().to_owned();
    assert_ne!(next, state);
    // The same post again makes a version of its own, which overwrites none (#176).
    let twice = browser.send(post(&url, &[("bails-token", &token)]), "buy milk").await;
    assert_eq!(twice.status, StatusCode::OK, "{}", twice.body);
    let other = twice.headers["bails-state"].to_str().unwrap().to_owned();
    assert_ne!(without_renders(&other), without_renders(&next));
    for made in [&next, &other] {
        let shown = browser.get(&format!("/customers/42?s={}", without_renders(made))).await;
        assert!(shown.body.contains(">1</span>"), "{}", shown.body);
    }

    let form = format!("bails-token={token}&bails-state={next}&note=eggs");
    let again = browser
        .send(
            post(&url, &[(CONTENT_TYPE.as_str(), "application/x-www-form-urlencoded")]),
            &form,
        )
        .await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    assert_eq!(
        serde_json::from_str::<Value>(&again.body).unwrap(),
        json!({ "notes": 2 })
    );
    let last = again.headers["bails-state"].to_str().unwrap().to_owned();

    let shown = browser.get(&format!("/customers/42?s={last}")).await;
    assert!(shown.body.contains(">2</span>"), "{}", shown.body);
    let before = browser.get(&format!("/customers/42?s={state}")).await;
    assert!(
        before.body.contains(">0</span>"),
        "the version the upload read stays as it was"
    );
}

#[tokio::test]
async fn a_post_needs_the_pages_site_and_the_request_token() {
    let mut browser = Browser::new();
    let page = browser.get("/customers/42").await;
    let token = page.meta("bails-token");
    let url = page.attribute("data-notes-url");

    for (request, why) in [
        (post(&url, &[]), "no token"),
        (post(&url, &[("bails-token", "forged")]), "a wrong token"),
        (
            Request::post(&url)
                .header(ORIGIN, "https://evil.example")
                .header("bails-token", &token),
            "another site",
        ),
    ] {
        let refused = browser.send(request, "buy milk").await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{why}");
        assert!(refused.headers.get("bails-state").is_none());
    }

    let put = browser.send(Request::put(&url), "").await;
    assert_eq!(put.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(put.headers[ALLOW], "GET, HEAD, POST");

    let mut stranger = Browser::new();
    let refused = stranger.send(post(&url, &[("bails-token", &token)]), "buy milk").await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "no session");
}

#[tokio::test]
async fn an_ajax_update_writes_the_new_versions_resource_urls() {
    let mut browser = Browser::new();
    let page = browser.get("/customers/42").await;
    let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
    let form = format!("bails-state={state}&bails-token={token}");

    let answer = browser
        .send(
            post(
                "/customers/42?e=show.click",
                &[
                    (CONTENT_TYPE.as_str(), "application/x-www-form-urlencoded"),
                    (AJAX_HEADER, "1"),
                ],
            ),
            &form,
        )
        .await;

    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    let answer: Value = serde_json::from_str(&answer.body).unwrap();
    let next = without_renders(answer["state"].as_str().unwrap());
    let html = answer["updates"][0]["html"].as_str().unwrap();
    assert!(
        html.contains(&format!("data-rows-url=\"/customers/42?s={next}&amp;r=orders.rows\"")),
        "{html}"
    );
}

#[test]
#[should_panic(expected = "the parameter `r` is Bails' own")]
fn r_is_bails_own_parameter() {
    App::builder().mount::<OrdersPage>("/customers/{r}");
}
