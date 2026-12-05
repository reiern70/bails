//! Pages without the client (#131): with the client's script refused, as when it fails to load, or with every script
//! blocked by the page's `Content-Security-Policy`, a real browser sends the links' clicks and the forms' submits itself, and the server
//! answers each with a `303` to the page's new version, which the browser loads whole: the counter's links, the
//! guestbook's form with an error and with its entry (post/redirect/get), and the people's table rendered on the
//! server (#32), whose navigation, headers, filter and rows' links are links and a form, and a form that posts a file
//! (#124).

use std::sync::{Arc, Mutex, PoisonError};

use axum::extract::Request;
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Router};
use bails::ajax::client_url;
use bails::form::{FeedbackPanel, FilePart, FileParts, FileSink, ValidationError};
use bails::{App, Button, Component, Form, Label, Mode, Page, PageContext, TextField, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Exchange, Server, Tab, by_id};
use guestbook::Guestbook;
use http::header::CONTENT_TYPE;
use http::{HeaderValue, Method, StatusCode};
use serde::{Deserialize, Serialize};

/// `router`, whose client's script is answered `404`, as when it does not load.
pub(crate) fn without_client(router: Router) -> Router {
    router.layer(from_fn(|request: Request, next: Next| async move {
        if request.uri().path() == client_url() {
            return StatusCode::NOT_FOUND.into_response();
        }
        let response: Response = next.run(request).await;
        response
    }))
}

/// The JavaScript expression of the text of the element with the markup id `id`.
pub(crate) fn text_of(id: &str) -> String {
    format!("document.getElementById('{id}')?.textContent")
}

/// Opens `path` of `server` in a new browser, once its page has loaded without the client.
pub(crate) async fn open(server: &Server, path: &str) -> (Browser, Tab) {
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url(path)).await;
    assert!(
        tab.eval::<bool>("window.Bails === undefined").await,
        "the page runs without the client"
    );
    (browser, tab)
}

/// Takes the violations of a policy that lets no script run, `script-src 'none'`: the scripts it refused to load, as
/// it was meant to, and nothing else.
pub(crate) fn take_refused_scripts(browser: &Browser) {
    let violations = browser.take_violations();
    assert!(
        violations.iter().any(|violation| violation.contains("/_bails/client-")),
        "the client was refused: {violations:?}"
    );
    for violation in violations {
        assert!(violation.starts_with("enforce script-src-elem: "), "{violation}");
    }
}

/// The requests that sent events, in order: a link's `GET` or a form's `POST`, with `e` in the query.
pub(crate) fn events(server: &Server) -> Vec<Exchange> {
    server
        .exchanges()
        .into_iter()
        .filter(|exchange| exchange.event().is_some())
        .collect()
}

/// Waits until the tab shows a version of its page, `?s=` in its address, other than `before`, and gives it.
pub(crate) async fn next_version(tab: &Tab, before: &str) -> String {
    tab.wait_for(&format!(
        "document.readyState === 'complete' && location.search.startsWith('?s=') && location.href !== '{before}'"
    ))
    .await;
    tab.eval("location.href").await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_the_client_a_link_sends_its_click_and_the_browser_loads_the_new_version() {
    let server = Server::start(without_client(Router::new().bails(counter::app(Mode::Development)))).await;
    let (browser, tab) = open(&server, "/").await;
    let first = tab.eval::<String>("location.href").await;

    // The plain link, and the one whose click updates its panel by Ajax with the client: both load the page.
    tab.click(&by_id("bails-plain:increment")).await;
    let once = next_version(&tab, &first).await;
    tab.wait_for(&format!("{} === '1'", text_of("bails-plain:count"))).await;
    tab.click(&by_id("bails-ajax:increment")).await;
    let twice = next_version(&tab, &once).await;
    tab.wait_for(&format!(
        "{} === '1' && {} === '1'",
        text_of("bails-ajax:count"),
        text_of("bails-plain:count")
    ))
    .await;

    let sent = events(&server);
    assert_eq!(sent.len(), 2, "{sent:?}");
    for (exchange, event) in sent.iter().zip(["plain:increment.click", "ajax:increment.click"]) {
        assert_eq!(exchange.method, Method::GET);
        assert!(!exchange.is_ajax());
        assert!(
            exchange.event().unwrap().starts_with(&format!("{event}~")),
            "{exchange:?}"
        );
        assert_eq!(exchange.status, Some(StatusCode::SEE_OTHER));
        assert_eq!(exchange.answered_headers["cache-control"], "no-store");
    }

    // Back, then forward: the browser shows the versions again, and sends no event.
    tab.run("history.back()").await;
    tab.wait_for(&format!(
        "location.href === '{once}' && document.readyState === 'complete' && {} === '0'",
        text_of("bails-ajax:count")
    ))
    .await;
    tab.run("history.forward()").await;
    tab.wait_for(&format!(
        "location.href === '{twice}' && document.readyState === 'complete' && {} === '1'",
        text_of("bails-ajax:count")
    ))
    .await;
    assert_eq!(events(&server).len(), 2, "no event was sent again");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn with_every_script_blocked_a_link_sends_its_click() {
    // A policy that lets no script run, as a browser or a proxy that blocks them all.
    let router = Router::new().bails(counter::app(Mode::Development)).layer(from_fn(
        |request: Request, next: Next| async move {
            let mut response: Response = next.run(request).await;
            response
                .headers_mut()
                .insert("content-security-policy", HeaderValue::from_static("script-src 'none'"));
            response
        },
    ));
    let server = Server::start(router).await;
    let (browser, tab) = open(&server, "/").await;
    let first = tab.eval::<String>("location.href").await;

    tab.click(&by_id("bails-plain:increment")).await;
    next_version(&tab, &first).await;
    tab.wait_for(&format!("{} === '1'", text_of("bails-plain:count"))).await;
    assert!(server.ajax().is_empty());
    assert_eq!(events(&server).len(), 1);
    take_refused_scripts(&browser);
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_the_client_a_form_is_posted_refused_and_taken_with_post_redirect_get() {
    let book = Guestbook::new();
    book.add("Visitor 1".to_owned(), "Message 1".to_owned());
    let router = Router::new()
        .bails(guestbook::app(Mode::Development))
        .layer(Extension(book.clone()));
    let server = Server::start(without_client(router)).await;
    let (browser, tab) = open(&server, "/").await;
    let first = tab.eval::<String>("location.href").await;

    // Without a message, the form refuses the input: the page's new version shows why, and keeps the name.
    tab.type_into("input[name=name]", "Zoe").await;
    tab.click(&by_id("bails-form:sign")).await;
    let refused = next_version(&tab, &first).await;
    tab.wait_for(&format!(
        "{}.includes('Please write a message.')",
        text_of("bails-feedback")
    ))
    .await;
    assert_eq!(tab.value("input[name=name]").await, "Zoe");
    assert_eq!(book.page(0, 10).total, 1);

    // With it, the form takes the input: the entry is added, and the browser lands on the version that thanks Zoe.
    tab.type_into("textarea[name=message]", "Hello").await;
    tab.click(&by_id("bails-form:sign")).await;
    let taken = next_version(&tab, &refused).await;
    tab.wait_for(&format!(
        "{}.includes('Thank you for writing, Zoe!')",
        text_of("bails-feedback")
    ))
    .await;
    assert_eq!(book.page(0, 10).total, 2);

    let posts = events(&server);
    assert_eq!(posts.len(), 2, "{posts:?}");
    for post in &posts {
        assert_eq!(post.method, Method::POST);
        assert!(!post.is_ajax());
        assert_eq!(post.event().as_deref(), Some("form.submit"));
        assert_eq!(post.status, Some(StatusCode::SEE_OTHER));
        let names: Vec<&str> = post.fields.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names[..2], ["bails-state", "bails-token"], "the tokens first: {post:?}");
    }
    assert_eq!(posts[1].field("message"), Some("Hello"));

    // Reloading shows the version again: nothing is posted twice.
    tab.run("location.reload()").await;
    tab.wait_for(&format!(
        "location.href === '{taken}' && document.readyState === 'complete' && {}.includes('Thank you')",
        text_of("bails-feedback")
    ))
    .await;
    assert_eq!(events(&server).len(), 2);
    assert_eq!(book.page(0, 10).total, 2);
    browser.close().await;
}

/// The selector of the element of the people's table's component at `path`, below the table.
fn at(path: &str) -> String {
    by_id(&format!("bails-form:people:{path}"))
}

/// The JavaScript expression of the text of the navigation's label at the people's table's top.
const LABEL: &str = "document.getElementById('bails-form:people:top:navigation:label')?.textContent";

/// The JavaScript expression of the keys of the rows the people's table shows, in order.
const KEYS: &str = "Array.from(document.querySelectorAll('[id=\"bails-form:people\"] > tbody > tr'), (row) => \
                    row.id.slice('bails-form:people:rows:'.length))";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_the_client_the_table_rendered_on_the_server_pages_sorts_filters_and_greets() {
    let server = Server::start(without_client(Router::new().bails(people::app(Mode::Development)))).await;
    let (browser, tab) = open(&server, "/table").await;
    tab.wait_for(&format!("{LABEL} === 'Showing 1 to 20 of 1000'")).await;

    // The navigation's links.
    tab.click(&at("top:navigation:next")).await;
    tab.wait_for(&format!("{LABEL} === 'Showing 21 to 40 of 1000'")).await;

    // The name's header sorts the people by name, from the first page.
    tab.click(&at("top:headers:name")).await;
    tab.wait_for(&format!("{LABEL} === 'Showing 1 to 20 of 1000' && {KEYS}[0] === '460'"))
        .await;

    // The filter, a form: Enter in its field posts it.
    tab.type_into(&at("top:filters:name:field"), "Lima").await;
    tab.press("Enter").await;
    tab.wait_for(&format!("{LABEL} === 'Showing 1 to 20 of 91'")).await;
    assert_eq!(tab.value(&at("top:filters:name:field")).await, "Lima");

    // A row's link greets its person.
    let third = tab.eval::<Vec<String>>(KEYS).await[2].clone();
    tab.click(&at(&format!("rows:{third}:greet:link"))).await;
    let person = people::person(third.parse().unwrap());
    tab.wait_for(&format!(
        "document.getElementById('bails-greeted')?.textContent === 'Hello, {}!'",
        person.name
    ))
    .await;

    // The filter's other button clears it.
    tab.click(&at("top:filters:greet:clear")).await;
    tab.wait_for(&format!("{LABEL} === 'Showing 1 to 20 of 1000'")).await;

    let sent = events(&server);
    assert_eq!(sent.len(), 5, "{sent:?}");
    assert!(
        sent.iter()
            .all(|exchange| !exchange.is_ajax() && exchange.status == Some(StatusCode::SEE_OTHER))
    );
    let methods: Vec<&Method> = sent.iter().map(|exchange| &exchange.method).collect();
    assert_eq!(
        methods,
        [&Method::GET, &Method::GET, &Method::POST, &Method::GET, &Method::POST]
    );
    browser.close().await;
}

#[template("attach.html")]
struct AttachView;

/// The state of the page that takes a photo with its title.
#[derive(Default, Serialize, Deserialize)]
struct Attach {
    title: String,
    photo: String,
    got: String,
}

struct AttachPage;

impl Page for AttachPage {
    type Params = ();
    type State = Attach;

    async fn init(_params: (), _cx: &PageContext<'_>) -> bails::Result<Attach> {
        Ok(Attach::default())
    }

    fn build(_state: &Attach) -> Box<dyn Component<Attach>> {
        Box::new(AttachView {
            got: Label::new(|attach: &Attach| attach.got.clone()),
            messages: FeedbackPanel::new(),
            form: Form::new(attach_view::Form {
                title: TextField::new(lens!(Attach => title)).required(),
                photo: TextField::new(lens!(Attach => photo)),
                save: Button::new(|attach: &mut Attach, _| {
                    attach.got = format!("{} | {}", attach.title, attach.photo);
                }),
            }),
        })
    }
}

/// What the files did: the fields sent before each, and what was kept.
type Log = Arc<Mutex<Vec<String>>>;

/// Keeps the files in memory.
struct Files {
    log: Log,
}

struct Kept {
    log: Log,
    name: String,
    bytes: Vec<u8>,
}

impl FileParts for Files {
    fn start(&self, part: &FilePart<'_>) -> std::result::Result<Box<dyn FileSink>, ValidationError> {
        let before: Vec<&str> = part.fields().iter().map(|(name, _)| name.as_str()).collect();
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        log.push(format!("{} after {}", part.file_name(), before.join(",")));
        Ok(Box::new(Kept {
            log: self.log.clone(),
            name: part.file_name().to_owned(),
            bytes: Vec::new(),
        }))
    }
}

impl FileSink for Kept {
    fn write(&mut self, bytes: &[u8]) -> std::result::Result<(), ValidationError> {
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }

    fn end(&mut self) -> std::result::Result<(), ValidationError> {
        Ok(())
    }

    fn finish(self: Box<Self>) -> std::io::Result<String> {
        let kept = format!("kept {} ({} bytes)", self.name, self.bytes.len());
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(kept.clone());
        Ok(kept)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_the_client_a_form_posts_its_file_and_the_tokens_before_it() {
    let log = Log::default();
    let app = App::builder()
        .mount::<AttachPage>("/")
        .file_parts(Files { log: log.clone() })
        .mode(Mode::Development)
        .build();
    let server = Server::start(without_client(Router::new().bails(app))).await;
    let (browser, tab) = open(&server, "/").await;
    let first = tab.eval::<String>("location.href").await;

    // The user types the title and chooses the photo, as in the file dialog, then saves.
    tab.type_into("input[name=title]", "Trip").await;
    tab.run(
        "(() => {
            const files = new DataTransfer();
            files.items.add(new File([new Uint8Array([137, 80, 78, 71, 13, 10])], 'beach.png', { type: 'image/png' }));
            document.querySelector('input[type=file]').files = files.files;
        })()",
    )
    .await;
    tab.click(&by_id("bails-form:save")).await;
    next_version(&tab, &first).await;
    tab.wait_for(&format!(
        "{} === 'Trip | kept beach.png (6 bytes)'",
        text_of("bails-got")
    ))
    .await;

    let posts = events(&server);
    assert_eq!(posts.len(), 1, "{posts:?}");
    let post = &posts[0];
    assert_eq!(post.method, Method::POST);
    assert!(!post.is_ajax());
    assert_eq!(post.event().as_deref(), Some("form.submit"));
    assert_eq!(post.status, Some(StatusCode::SEE_OTHER));
    let kind = post.headers[CONTENT_TYPE].to_str().unwrap();
    assert!(kind.starts_with("multipart/form-data;"), "{kind}");
    assert_eq!(
        *log.lock().unwrap_or_else(PoisonError::into_inner),
        [
            "beach.png after bails-state,bails-token,title",
            "kept beach.png (6 bytes)"
        ]
    );
    browser.close().await;
}
