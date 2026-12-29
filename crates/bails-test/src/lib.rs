//! A headless tester for Bails applications, in the spirit of Wicket's `WicketTester` (#8).
//!
//! A [`Tester`] drives an [`App`] the way a browser does, in memory: each step sends its requests through the same
//! `tower` service a server mounts, with no network. It keeps the cookies the application sets, so the session and
//! the pages' states live on between steps, follows redirects, and keeps the current page, the last one a step
//! arrived at.
//!
//! It finds a page's components by their path, `form:name`, through the `bails:path` attributes that
//! [`Mode::Development`] keeps in the HTML, so the application under test runs in that mode.
//!
//! ```
//! use bails::{App, Component, Label, Link, Mode, Page, PageContext, Result, template};
//! use bails_test::Tester;
//! use serde::{Deserialize, Serialize};
//!
//! #[template("tests/templates/counter.html")]
//! struct CounterView;
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct Counter {
//!     count: u32,
//! }
//!
//! struct CounterPage;
//!
//! impl Page for CounterPage {
//!     type Params = ();
//!     type State = Counter;
//!
//!     async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
//!         Ok(Counter::default())
//!     }
//!
//!     fn build(_state: &Counter) -> Box<dyn Component<Counter>> {
//!         Box::new(CounterView {
//!             count: Label::new(|counter: &Counter| counter.count),
//!             increment: Link::new(|counter: &mut Counter, _| counter.count += 1),
//!         })
//!     }
//! }
//!
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() {
//! let app = App::builder().mount::<CounterPage>("/counter").mode(Mode::Development).build();
//! let mut tester = Tester::new(app);
//!
//! tester.start::<CounterPage>(()).await;
//! tester.click("increment").await;
//!
//! tester.assert_page::<CounterPage>().assert_text("count", "1");
//! # }
//! ```
//!
//! Wherever a step or an assertion takes a path, it takes a [`Handle`] as well (#1376), which finds the component that
//! carries it wherever the page has it: `tester.click(&SAVE)`. So a test goes on when a component moves where no user
//! sees a difference. The page declares the handle as a constant, which the test shares,
//! `pub const SAVE: Handle = Handle::new();`, and gives it to the component with
//! [`handle`](bails::ComponentExt::handle). The page must show one component alone that carries it, and a
//! [`FormTester`] its form: the rows of a list are named by their paths.
//!
//! A resource (#26), such as a download, an image or JSON, is fetched with [`fetch`](Tester::fetch), as a link or an
//! `<img>` fetches it: its answer, a [`Fetched`], is returned, and the current page stays.
//!
//! A download an event orders (#179) is fetched as the client fetches it, from the one-time URL its Ajax answer gives,
//! and the component that ordered it hears how it went, as the client tells it: its `downloaded` event, or its
//! `download-failed` event with the status and the text. [`downloaded`](Tester::downloaded) gives the file, or the
//! failure. Without JavaScript the event's answer is the file, which the tester keeps there too, and the current page
//! stays, as a browser saves the file and stays on the page.
//!
//! The steps that send requests ([`start`](Tester::start), [`get`](Tester::get), [`click`](Tester::click),
//! [`fire`](Tester::fire), [`fetch`](Tester::fetch)) are `async`, as the application is, and run on the test's own
//! runtime, such as `#[tokio::test]`'s. The assertions are not; like `assert!`, they panic at the test's line, with the
//! page's HTML.
//!
//! An event goes the way the JavaScript client sends it: by `POST` to the URL of the component's
//! `data-bails-on-<event>` attribute, with the page's state token and the session's request token in the body, and
//! the header `Bails-Ajax: 1`. So the tester sends an event only to a component the page shows and lets take it, as a
//! user could; a test that needs to send what no page offers builds its requests itself.
//!
//! The Ajax answer (#10) is applied as the client applies it: the components it updates take the place of their
//! elements in the current page's HTML, which keeps the rest as it was, and the page's state token and URL become the
//! new version's. An answer that sends the browser to a URL, or reloads the page, is followed.
//! [`assert_updated`](Tester::assert_updated) asserts what the answer updated. The scripts and style sheets the
//! answer brings (#60) join the page's `<head>` when it lacks them, as the client adds them; [`head`](Tester::head)
//! lists the page's, and the answer's are in its [`head`](AjaxResponse::head). The links and forms that work without
//! the client keep the page's version, as the client keeps them (#131).
//!
//! A browser without JavaScript, or whose client's script did not load, follows a link's `href` and posts a form to its
//! `action` with the fields it holds, its hidden tokens among them, and loads the page the answer sends it to:
//! [`set_javascript`](Tester::set_javascript) tests that (#131). It sends only what the page carries, so a test passes
//! without JavaScript only when a real browser would: a click on what is no `<a href>`, or an event only the client
//! sends, fails the test.
//!
//! Each page is checked against its `Content-Security-Policy` (#183), and each Ajax update against the page's, as the
//! browser would hold them: an inline handler (`onclick="…"`), a `style="…"` attribute, a `javascript:` URL, or an
//! inline `<script>` or `<style>` without the page's nonce, that its policy refuses, or only reports, fails the test
//! with what to do instead. The page's HTML shows its nonces as `nonce=""`, as a browser does once the page has
//! loaded, so it is the same on every request; [`nonce`](Tester::nonce) gives the nonce.
//!
//! A page writes a component's markup id, `bails-<path>`, only where it is needed (#140). Each page, and each page an
//! Ajax answer updated, is checked for the attributes that point at a component by that id, a `<label>`'s `for` or an
//! `aria-controls`, `aria-labelledby` or `aria-describedby`: one whose element carries no id fails the test. So does
//! [`assert_updated`](Tester::assert_updated) of an update that names an element the page does not have.
//!
//! A form (#9) is filled and submitted through a [`FormTester`], which [`form`](Tester::form) gives: it collects the
//! form's fields as the browser does, with the values the page shows, changes those the test fills, and submits the
//! form with the button the test chooses, or none:
//!
//! ```
//! # use bails::form::FeedbackPanel;
//! # use bails::{App, Button, CheckBox, Component, DropDownChoice, Form, Mode, Page, PageContext, Result};
//! # use bails::{TextField, lens, template};
//! # use bails_test::Tester;
//! # use serde::{Deserialize, Serialize};
//! #
//! # #[template("tests/templates/signup.html")]
//! # struct SignupView;
//! #
//! # #[derive(Default, Serialize, Deserialize)]
//! # struct Signup {
//! #     name: String,
//! #     terms: bool,
//! #     country: String,
//! # }
//! #
//! # struct SignupPage;
//! #
//! # impl Page for SignupPage {
//! #     type Params = ();
//! #     type State = Signup;
//! #
//! #     async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Signup> {
//! #         Ok(Signup::default())
//! #     }
//! #
//! #     fn build(_state: &Signup) -> Box<dyn Component<Signup>> {
//! #         Box::new(SignupView {
//! #             feedback: FeedbackPanel::new(),
//! #             form: Form::new(signup_view::Form {
//! #                 name: TextField::new(lens!(Signup => name)).required(),
//! #                 terms: CheckBox::new(lens!(Signup => terms)).required(),
//! #                 country: DropDownChoice::new(lens!(Signup => country), |_: &Signup| {
//! #                     vec![String::new(), "CO".to_owned(), "PA".to_owned()]
//! #                 }),
//! #                 save: Button::new(|_: &mut Signup, cx| cx.success("Saved.")),
//! #             }),
//! #         })
//! #     }
//! # }
//! #
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() {
//! # let app = App::builder().mount::<SignupPage>("/signup").mode(Mode::Development).build();
//! # let mut tester = Tester::new(app);
//! # tester.start::<SignupPage>(()).await;
//! tester
//!     .form("form")
//!     .fill("name", "Ana")
//!     .check("terms", true)
//!     .select("country", "PA")
//!     .submit_with("save")
//!     .await
//!     .assert_feedback("feedback", &["Saved."])
//!     .assert_value("form:name", "Ana")
//!     .assert_value("form:country", "PA");
//! # }
//! ```
//!
//! A lazy panel (#1816) shows its placeholder until the test loads its content, with [`load_lazy`](Tester::load_lazy), or
//! that of all the page's panels with [`load_all_lazy`](Tester::load_all_lazy).
//!
//! A file is attached to a form's file input with [`attach`](FormTester::attach), as a user who chooses it: the
//! form's submit then goes as `multipart/form-data`, as the client sends it (#66), and its files reach the
//! application's [`FileParts`](bails::form::FileParts).
//!
//! The session (#1610) is read with [`session`](Tester::session) and changed with
//! [`change_session`](Tester::change_session), as a handler changes it: a test signs its user in before it starts the
//! page, without the application's sign-in page, and checks what the page left in the session.
//!
//! What the server pushes to the current page (#13) comes once the tester [connects](Tester::connect) it, as the client
//! connects it, and is applied as the client applies it, one push at each [`receive`](Tester::receive). In an
//! application that takes WebSockets (#14) the connection is a socket, unless [`set_websocket`](Tester::set_websocket)
//! says otherwise: the page's events go over it then, and the cookies their answers set reach the tester as they reach a
//! browser, sealed, through the cookie path.
//!
//! A [`StateStore`](bails::state::StateStore) is checked with the [`stores`] suite (#15), which every store passes.
//!
//! A component that wraps another one and is a form part of its own, as [`InState`](bails::InState) is, is checked with
//! a [`Probe`] (#384): it forwards every answer the form, and the page, ask of what it wraps (#393).

use std::any::type_name;
use std::fmt;
use std::future::{Future, poll_fn};

use bails::ajax::{
    AJAX_HEADER, BASE_META, CALLS_META, Call, DOWNLOAD_COOKIE_PREFIX, DOWNLOAD_FAILED_EVENT, DOWNLOAD_PATH,
    DOWNLOADED_EVENT, DownloadMode, DownloadOrder, ERROR_PAGE_HEADER, EVENT_ATTRIBUTE_PREFIX, HEAD_ATTRIBUTE,
    LINK_KEY_SEPARATOR, PAGE_SUBMIT_ATTRIBUTE, PROTOCOL_VERSION, STATE_FIELD, STATUS_FIELD, TEXT_FIELD, TOKEN_FIELD,
    link_event_url,
};
use bails::form::{DEFAULT_BUTTON_CLASS, Level};
use bails::handle::Address;
use bails::head::{CrossOrigin, LinkRel, Preload};
use bails::inspect::{Inspector, ProvidedUrl};
use bails::push::MARK_META;
use bails::socket::SOCKET_HEADER;
use bails::state::SessionId;
use bails::{AjaxResponse, App, Body, ComponentPath, DataPage, Handle, HeadItem, HeadKind, Mode, NamedRef, Resource};
use bytes::Bytes;
use http::header::HeaderName;
use http::header::{
    CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN, REFERER, SET_COOKIE,
};
use http::{Extensions, HeaderMap, HeaderValue, Method, Request, Response, Uri};
use http_body_util::BodyExt;
use percent_encoding::{AsciiSet, CONTROLS, percent_decode_str, utf8_percent_encode};
use scraper::{ElementRef, Html};
use serde::de::DeserializeOwned;
use tower_service::Service;

pub use http::StatusCode;
pub use probe::Probe;
pub use session::SessionChange;

pub mod backings;
mod component;
mod csp;
mod lazy;
mod markup;
mod probe;
mod push;
mod references;
mod session;
mod socket;
pub mod stores;
mod tree;

/// The host the tester's requests are sent to: their `Host` header.
pub const HOST_NAME: &str = "bails.test";

/// `text` without the renders' ids that the state tokens of a page's events carry (#176), `<state token>~<render>`:
/// two renders of one version of a page differ in them alone, so a test that compares them, or reads the version a
/// page's events bring, takes them out. A link's key, `~` and 19 characters, stays: [`without_answer_bytes`] takes
/// it out too.
///
/// ```
/// let page = "<meta name=\"bails-state\" content=\"7.3~AAAAAAAAAAAqH1Mb6pXvR8F5vCdTk0xZ\">";
/// assert_eq!(bails_test::without_renders(page), "<meta name=\"bails-state\" content=\"7.3\">");
/// let link = "?e=more.click~8A3K_gEC95CPAD1ftkA";
/// assert_eq!(bails_test::without_renders(link), link);
/// ```
pub fn without_renders(text: &str) -> String {
    const RENDER: usize = 32;
    let url_safe = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_';
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    let mut at = 0;
    while let Some(found) = text[at..].find('~') {
        let tilde = at + found;
        let end = tilde + 1 + RENDER;
        let render = end <= bytes.len()
            && bytes[tilde + 1..end].iter().all(|&byte| url_safe(byte))
            && bytes.get(end).is_none_or(|&byte| !url_safe(byte));
        if render {
            out.push_str(&text[from..tilde]);
            from = end;
            at = end;
        } else {
            at = tilde + 1;
        }
    }
    out.push_str(&text[from..]);
    out
}

/// `text` without what each answer of a page draws anew, so that two answers of one version of a page read alike: the
/// renders' ids (#176), as [`without_renders`] takes them out; the request token, masked with the answer's pad (#210),
/// in the `bails-token` meta element and the forms' hidden fields, whose values it empties; and the links' keys, made
/// with the answer's nonce (#210), `~` and 19 characters, of which it keeps the `~`.
///
/// ```
/// let page = "<meta name=\"bails-token\" content=\"pbSHluHww9ItPA8eaXhLWo0XEDI7eg1jzIb654JFBY4\">\
///             <input type=\"hidden\" name=\"bails-token\" value=\"pbSHluHww9ItPA8eaXhLWo0XEDI7eg1jzIb654JFBY4\">\
///             <a href=\"/?s=7.3~AAAAAAAAAAAqH1Mb6pXvR8F5vCdTk0xZ&amp;e=more.click~8A3K_gEC95CPAD1ftkA\">";
/// assert_eq!(
///     bails_test::without_answer_bytes(page),
///     "<meta name=\"bails-token\" content=\"\"><input type=\"hidden\" name=\"bails-token\" value=\"\">\
///      <a href=\"/?s=7.3&amp;e=more.click~\">"
/// );
/// ```
pub fn without_answer_bytes(text: &str) -> String {
    const KEY: usize = 19;
    let text = without_renders(text);
    let url_safe = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_';
    let bytes = text.as_bytes();
    let mut keyless = String::with_capacity(text.len());
    let (mut from, mut at) = (0, 0);
    while let Some(found) = text[at..].find('~') {
        let tilde = at + found;
        let end = tilde + 1 + KEY;
        // A push token's parts, separated by `~` too, are no link's key.
        let key = end <= bytes.len()
            && bytes[tilde + 1..end].iter().all(|&byte| url_safe(byte))
            && bytes
                .get(end)
                .is_none_or(|&byte| !url_safe(byte) && byte != b'~' && byte != b'.');
        if key {
            keyless.push_str(&text[from..=tilde]);
            from = end;
            at = end;
        } else {
            at = tilde + 1;
        }
    }
    keyless.push_str(&text[from..]);

    let mut out = String::with_capacity(keyless.len());
    let mut rest = keyless.as_str();
    while let Some(at) = rest.find("\"bails-token\"") {
        let start = rest[..at].rfind('<').unwrap_or(0);
        let end = rest[at..].find('>').map_or(rest.len(), |end| at + end);
        out.push_str(&rest[..start]);
        let mut tag = rest[start..end].to_owned();
        for attribute in ["content=\"", "value=\""] {
            if let Some(value) = tag.find(attribute).map(|found| found + attribute.len())
                && let Some(len) = tag[value..].find('"')
            {
                tag.replace_range(value..value + len, "");
            }
        }
        out.push_str(&tag);
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// The origin of the tester's events: their `Origin` header, the host's own.
const ORIGIN_URL: &str = "http://bails.test";

/// How many redirects in a row a step follows before it gives up.
const MAX_REDIRECTS: usize = 10;

/// The elements a user fills or presses in a form.
const CONTROLS_OF_FORMS: [&str; 4] = ["input", "select", "textarea", "button"];

/// The attribute that [`Mode::Development`] writes with each component's path.
const PATH_ATTRIBUTE: &str = "bails:path";

/// The attribute that [`Mode::Development`] writes with the names of the handles a component carries (#1376).
const HANDLE_ATTRIBUTE: &str = "bails:handle";

/// `address` as a failure tells it.
fn shown_as(address: &Address) -> String {
    match address {
        Address::Path(path) => format!("`{path}`"),
        Address::Handle(handle) => format!("{handle:?}"),
    }
}

/// Drives an application the way a browser does, in memory.
///
/// See the [crate's documentation](crate) for an example.
pub struct Tester {
    app: App,
    cookies: Vec<(String, String)>,
    headers: HeaderMap,
    extensions: Vec<AddExtension>,
    javascript: bool,
    current: Option<Answer>,
    /// The Ajax answer of the last step, when it sent an event by Ajax and the answer was one.
    ajax: Option<AjaxResponse>,
    /// The bytes of the last answer's body as the application sent it, compressed or not (#768).
    sent_bytes: usize,
    /// The own URL of the page the last answer's URL had a provider choose (#1811).
    provided: Option<String>,
    /// The current page's connection, through which the server pushes to it (#13).
    push: Option<push::Connection>,
    /// The id of the last push the current page got, which it tells the server when it connects again.
    push_last: Option<String>,
    /// The last push received.
    pushed: Option<bails::push::Push>,
    /// Whether the page connects by WebSocket when it offers one (#14).
    websocket: bool,
    /// The file the last step downloaded, or how its download failed (#179).
    downloaded: Option<Fetched>,
    /// The URL of the other site the last step sent the browser to (#372), which the tester does not follow.
    left: Option<String>,
    /// Where the redirects of the last step sent the browser, in order (#1142).
    redirects: Vec<String>,
    follow_redirects: bool,
    /// The `Set-Cookie` headers of the answers since the test last asked for them (#239).
    set_cookies: Vec<String>,
    /// The ids of the last Ajax answer's updates that the page had no element with (#140): a browser shows none of
    /// them.
    unmatched: Vec<String>,
    /// What the application renders for the tester's requests, in the extensions of each (#1599).
    inspector: Inspector,
    /// The components the pages seen so far can have (#1737).
    known: tree::Known,
}

/// Puts a value into a request's extensions.
type AddExtension = Box<dyn Fn(&mut Extensions) + Send + Sync>;

/// An answer of the application: the current page.
struct Answer {
    url: String,
    /// The page's own URL, when a page provider at `url` chose it (#1811).
    provided: Option<String>,
    status: StatusCode,
    headers: HeaderMap,
    body: String,
    /// Its Content Security Policy (#183), which its updates are checked against.
    policies: csp::Policies,
    /// The nonce its policy names, which the tester hides in its HTML as a browser does.
    nonce: Option<String>,
    /// The page's state and components, when a page of the application rendered it (#1599).
    tree: Option<tree::Tree>,
}

impl Answer {
    /// The answer to `url` with `status`, `headers` and `body`. An HTML page is checked against its Content Security
    /// Policy, as a browser enforces it (#183), and its nonces are hidden, as a browser hides them: `nonce=""`.
    ///
    /// # Panics
    ///
    /// When the page holds what its policy refuses, or points at a component's id that no element of it has (#140).
    fn new(url: String, status: StatusCode, headers: HeaderMap, body: String) -> Self {
        let mut answer = Self {
            url,
            provided: None,
            status,
            headers,
            body,
            policies: csp::Policies::default(),
            nonce: None,
            tree: None,
        };
        if answer.is_html() {
            answer.policies = csp::Policies::of(&answer.headers);
            answer.nonce = answer.policies.nonce().map(str::to_owned);
            let place = format!("the page at `{}`", answer.url);
            answer
                .policies
                .check_page(&answer.body, answer.nonce.as_deref(), &place);
            references::check(&answer.body, &place);
            if let Some(nonce) = &answer.nonce {
                answer.body = answer.body.replace(&format!("nonce=\"{nonce}\""), "nonce=\"\"");
            }
        }
        answer
    }

    /// Whether the answer is HTML.
    fn is_html(&self) -> bool {
        self.headers
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("text/html"))
    }
}

/// What a component's path finds on the current page.
enum Found {
    Element(Element),
    /// The placeholder of a hidden component.
    Placeholder,
    Missing,
}

impl fmt::Debug for Tester {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tester")
            .field("app", &self.app)
            .field(
                "cookies",
                &self.cookies.iter().map(|(name, _)| name).collect::<Vec<_>>(),
            )
            .field("url", &self.current.as_ref().map(|page| &page.url))
            .field("status", &self.current.as_ref().map(|page| page.status))
            .finish_non_exhaustive()
    }
}

impl Tester {
    /// A tester for `app`, which runs in [`Mode::Development`] so the tester can find its components. A test of what
    /// [`Mode::Production`] does can still send requests and assert statuses and HTML, but not find components.
    pub fn new(app: App) -> Self {
        Self {
            app,
            cookies: Vec::new(),
            headers: HeaderMap::new(),
            extensions: Vec::new(),
            javascript: true,
            current: None,
            ajax: None,
            sent_bytes: 0,
            provided: None,
            push: None,
            push_last: None,
            pushed: None,
            websocket: true,
            set_cookies: Vec::new(),
            downloaded: None,
            left: None,
            redirects: Vec::new(),
            follow_redirects: true,
            unmatched: Vec::new(),
            inspector: Inspector::default(),
            known: tree::Known::default(),
        }
    }

    /// Puts `value` into every request's extensions, as a `tower` layer in front of a server would: a database pool
    /// that the pages read with [`PageContext::extension`](bails::PageContext::extension).
    pub fn with_extension<T: Clone + Send + Sync + 'static>(mut self, value: T) -> Self {
        self.extensions.push(Box::new(move |extensions: &mut Extensions| {
            extensions.insert(value.clone());
        }));
        self
    }

    /// Sends the header `name` with `value` in every request from now on, as a browser sends its `Accept-Language`;
    /// in place of the value it had.
    ///
    /// # Panics
    ///
    /// When `value` cannot be a header's value.
    pub fn set_header(&mut self, name: HeaderName, value: &str) -> &mut Self {
        let value = HeaderValue::from_str(value).unwrap_or_else(|_| panic!("`{value}` cannot be a header's value"));
        self.headers.insert(name, value);
        self
    }

    /// Sends the events by Ajax, as a browser with JavaScript does, or, with `false`, as a browser without it, or whose
    /// client's script did not load (#131): a click follows the link's `href`, a form's submit posts the form to its
    /// `action` with only the fields it holds, as its `enctype` says, and the answer sends the browser to the page's
    /// new version. Other events, which only the client sends, fail the test. By Ajax at first.
    pub fn set_javascript(&mut self, on: bool) -> &mut Self {
        self.javascript = on;
        self
    }

    /// Follows the redirects within the application, as a browser does, or, with `false`, stops at each (#1142), which
    /// [`redirects`](Self::redirects) then gives: after a redirect, the current page is the redirect's answer, the
    /// `303 See Other`; after an Ajax answer or a push, it stays the page it came to. Followed at first.
    pub fn set_follow_redirects(&mut self, on: bool) -> &mut Self {
        self.follow_redirects = on;
        self
    }

    /// Connects the pages that offer a WebSocket by socket (#14), as the client does, or, with `false`, by server-sent
    /// events, with their events by Ajax, as a client configured with `websocket: false` or a browser whose socket does
    /// not open: from the next [`connect`](Self::connect). By socket at first.
    pub fn set_websocket(&mut self, on: bool) -> &mut Self {
        self.websocket = on;
        self
    }

    /// Sends the cookie `name` with `value` from now on, in place of the value the application set: as a user could
    /// change it, or someone who kept another's session cookie could send it, such as after a logout (#28).
    ///
    /// # Panics
    ///
    /// When `name` or `value` cannot be a cookie's.
    pub fn set_cookie(&mut self, name: &str, value: &str) -> &mut Self {
        let fits = |text: &str| {
            text.bytes()
                .all(|byte| byte.is_ascii_graphic() && !matches!(byte, b'"' | b',' | b';' | b'\\'))
        };
        if name.is_empty() || name.contains('=') || !fits(name) || !fits(value) {
            panic!("`{name}={value}` cannot be a cookie");
        }
        self.cookies.retain(|(n, _)| n != name);
        self.cookies.push((name.to_owned(), value.to_owned()));
        self
    }

    /// The application under test.
    pub fn app(&self) -> &App {
        &self.app
    }

    // The steps.

    /// Opens page `P` with `params`, as a bookmark would: a fresh visit to its bookmarkable URL.
    ///
    /// # Panics
    ///
    /// When `P` is not mounted or `params` do not fit its path.
    #[track_caller]
    pub fn start<P: DataPage>(&mut self, params: P::Params) -> impl Future<Output = &mut Self> {
        match self.app.url_of::<P>(&params) {
            Ok(url) => self.go(url),
            Err(error) => panic!("cannot start {}: {error}", type_name::<P>()),
        }
    }

    /// Goes to `url`, a path with its query, as one typed into the address bar: a `GET`, whose redirects are
    /// followed. The answer, an error page too, becomes the current page.
    pub fn get(&mut self, url: &str) -> impl Future<Output = &mut Self> {
        self.go(url.to_owned())
    }

    /// Loads the current page's URL again: the same version of its state, as the browser's reload button does.
    ///
    /// # Panics
    ///
    /// When there is no current page yet.
    #[track_caller]
    pub fn reload(&mut self) -> impl Future<Output = &mut Self> {
        let url = self.current().url.clone();
        self.go(url)
    }

    /// Clicks the component at `path`: sends it a `click` event, as [`fire`](Self::fire) does, or follows the `href` of
    /// an `<a>` that takes none, as a [`PageLink`](bails::PageLink)'s, to a page of the application (#159).
    ///
    /// # Panics
    ///
    /// When the current page shows no such component, or does not let it be clicked, as a disabled link.
    #[track_caller]
    pub fn click(&mut self, path: &(impl NamedRef + ?Sized)) -> impl Future<Output = &mut Self> {
        self.fire(path, "click")
    }

    /// Sends `event` to the component at `path`, as the JavaScript client does: by `POST` to the URL of the
    /// element's `data-bails-on-<event>` attribute, with the page's tokens and the `Bails-Ajax` header (#10).
    ///
    /// The answer is applied as the client applies it. When it updates components, they take the place of their
    /// elements in the current page, whose state token and URL become the new version's. When it sends the browser to
    /// a URL, or reloads the page, the tester goes there, and the page it arrives at becomes the current one. An
    /// answer that is an error becomes the current page, so the test sees its status and, in [`Mode::Development`],
    /// its details, where a browser would keep the page and show a message.
    ///
    /// Without JavaScript ([`set_javascript`](Self::set_javascript)) only a click goes, as a browser follows a link:
    /// a `GET` of the element's `href`, and the page its answer sends the browser to becomes the current one (#131).
    ///
    /// # Panics
    ///
    /// When the current page shows no such component, or the component's element has no attribute for `event`: it
    /// takes no such events, or it is disabled. Without JavaScript, when the event is no click, or the element is no
    /// `<a href>`: a browser without the client sends nothing.
    #[track_caller]
    pub fn fire(&mut self, path: &(impl NamedRef + ?Sized), event: &str) -> impl Future<Output = &mut Self> {
        self.fire_with(path, event, &[])
    }

    /// Sends `event` to the component at `path` with `fields` in the body after the page's tokens, as
    /// [`fire`](Self::fire) does: what a widget's script sends, such as a data table's row action with its `action`
    /// and `key` (#62). The handler reads them in [`Event::form`](bails::Event::form).
    ///
    /// The form controls of the component hold what is sent of them from then on (#1891), as in a browser, where the user
    /// filled them in before it sent the event: a [`form`](Self::form) filled next has it, unless the answer updates the
    /// component. The `change` or `input` of a check box without its field leaves it unchecked, as a browser sends none
    /// then.
    ///
    /// # Panics
    ///
    /// As [`fire`](Self::fire).
    #[track_caller]
    pub fn fire_with(
        &mut self,
        path: &(impl NamedRef + ?Sized),
        event: &str,
        fields: &[(&str, &str)],
    ) -> impl Future<Output = &mut Self> {
        let path = &self.named(path);
        let mut sent = match self.tokens() {
            Ok(tokens) => tokens,
            Err(why) => self.fail(format_args!("cannot send `{event}` to `{path}`: {why}")),
        };
        let mut link = (!self.javascript).then(|| match self.link_href(path, event, fields) {
            Ok(href) => resolve(&self.current().url, &href),
            Err(why) => self.fail(format_args!(
                "cannot send `{event}` to `{path}` without JavaScript: {why}"
            )),
        });
        sent.extend(
            fields
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
        );
        let url = match &link {
            Some(_) => String::new(),
            None => match self.try_event_url(path, event) {
                Ok(url) => url,
                Err(why) => match self.plain_href(path, event, fields) {
                    Some(href) => {
                        link = Some(href);
                        String::new()
                    }
                    None => self.fail(format_args!("cannot send `{event}` to `{path}`: {why}")),
                },
            },
        };
        if link.is_none()
            && let Some(page) = &mut self.current
        {
            let whole = ["change", "input"].contains(&event);
            markup::fill(&mut page.body, (PATH_ATTRIBUTE, path), fields, whole);
        }
        async move {
            match link {
                Some(link) => {
                    self.ajax = None;
                    self.downloaded = None;
                    self.redirects.clear();
                    let page = self.current.as_mut().expect("a link is followed from a current page");
                    if link.contains('#') && without_fragment(&link) == without_fragment(&page.url) {
                        // A place within the page (#1385): the browser goes there without a request.
                        page.url = link;
                    } else {
                        self.navigate(Method::GET, link, None).await;
                    }
                }
                None => self.post_event(url, Posted::form(&sent)).await,
            }
            self
        }
    }

    /// The `href` a click on the component at `path` follows, with the client too: that of an `<a>` that takes no event,
    /// to a path of the application (#159) or a place within the page (#1385).
    #[track_caller]
    fn plain_href(&self, path: &str, event: &str, fields: &[(&str, &str)]) -> Option<String> {
        let href = self.link_href(path, event, fields).ok()?;
        let Found::Element(element) = self.find_preferring(path, |element| element.name() == "a") else {
            return None;
        };
        let takes_clicks = element.attribute(&format!("{EVENT_ATTRIBUTE_PREFIX}click")).is_some();
        let within = href.len() > 1 && href.starts_with('#');
        (!takes_clicks && (within || href.starts_with('/') && !href.starts_with("//")))
            .then(|| resolve(&self.current().url, &href))
    }

    /// The `href` a browser without JavaScript follows for a click on the component at `path` (#131): its element is
    /// a link, `<a href>`; why there is none, as for any other event, which only the client sends.
    #[track_caller]
    fn link_href(&self, path: &str, event: &str, fields: &[(&str, &str)]) -> Result<String, String> {
        if event != "click" || !fields.is_empty() {
            return Err(
                "only the JavaScript client sends it; a browser without it follows links and submits forms".into(),
            );
        }
        let element = match self.find_preferring(path, |element| element.name() == "a") {
            Found::Element(element) => element,
            Found::Placeholder => return Err("it is hidden".into()),
            Found::Missing => return Err(format!("the page shows no such component{}", self.components_told())),
        };
        match element.attribute("href") {
            Some(href) if element.name() == "a" => Ok(href.to_owned()),
            _ if element.attribute("aria-disabled") == Some("true") || element.attribute("disabled").is_some() => {
                Err("it is disabled".into())
            }
            _ => Err(format!(
                "its element, <{}>, is no link with an href, so a click on it sends nothing",
                element.name()
            )),
        }
    }

    /// Fetches resource `R` with `params` by `GET`, as a link to a download or an `<img>` does (#26). Its answer is
    /// returned as it is, an error or a redirect too, and the current page stays.
    ///
    /// # Panics
    ///
    /// When `R` is not mounted or `params` do not fit its path.
    #[track_caller]
    pub fn fetch<R: Resource>(&mut self, params: R::Params) -> impl Future<Output = Fetched> {
        let url = match self.app.url_of_resource::<R>(&params) {
            Ok(url) => url,
            Err(error) => panic!("cannot fetch {}: {error}", type_name::<R>()),
        };
        self.fetch_url(url)
    }

    /// Fetches `url`, a path with its query, by `GET`, as [`fetch`](Self::fetch) does: the `href` of a link or the
    /// `src` of an image the current page shows. The state a link to a component's resource leaves blank is the
    /// page's, as the client fills it in.
    pub fn fetch_url(&mut self, url: impl Into<String>) -> impl Future<Output = Fetched> {
        let mut url = url.into();
        if self.javascript
            && url.ends_with("&s=")
            && (url.contains("?r=") || url.contains("&r="))
            && let Some(state) = self.current.is_some().then(|| self.meta(STATE_FIELD)).flatten()
        {
            let version = state.split_once('~').map_or(state.as_str(), |(version, _)| version);
            url.extend(utf8_percent_encode(version, QUERY_VALUE));
        }
        async move {
            let (status, headers, body) = self.send(&Method::GET, &url, None, false).await;
            Fetched {
                url,
                status,
                headers,
                body,
            }
        }
    }

    /// Starts a `POST` to resource `R` with `params` (#178), as the application's JavaScript sends one: from the page's
    /// own site, with the session's request token of the current page, if there is one, in the `Bails-Token` header.
    /// Its body, its method and its headers are the [`ResourcePost`]'s to set; [`send`](ResourcePost::send) gives the
    /// answer as it is, and the current page stays.
    ///
    /// # Panics
    ///
    /// When `R` is not mounted or `params` do not fit its path.
    #[track_caller]
    pub fn post_resource<R: Resource>(&mut self, params: R::Params) -> ResourcePost<'_> {
        let url = match self.app.url_of_resource::<R>(&params) {
            Ok(url) => url,
            Err(error) => panic!("cannot post to {}: {error}", type_name::<R>()),
        };
        let token = self.current.as_ref().and_then(|_| self.meta(TOKEN_FIELD));
        ResourcePost::new(self, url, token)
    }

    /// Starts a `POST` to the resource `name` of the component at `path` on the current page (#27, #178), as its
    /// JavaScript sends one: to the page's URL with the version of its state in the query, from the page's own site,
    /// with the session's request token in the `Bails-Token` header, so the component is asked how it takes the body
    /// only once all of it was checked. See [`ResourcePost`].
    ///
    /// # Panics
    ///
    /// When there is no current page, or it is no page of the application.
    #[track_caller]
    pub fn post_component_resource(&mut self, path: &(impl NamedRef + ?Sized), name: &str) -> ResourcePost<'_> {
        let path = &self.named(path);
        let state = self.meta(STATE_FIELD).unwrap_or_else(|| {
            panic!("the current page has no <meta name=\"{STATE_FIELD}\">, so it is no page of the application")
        });
        // The resource's URL names the page's version, not the render of its events (#176).
        let state = state.split_once('~').map_or(state.as_str(), |(version, _)| version);
        let page = &self.current().url;
        let (base, query) = page.split_once('?').unwrap_or((page.as_str(), ""));
        let mut pairs: Vec<&str> = query
            .split('&')
            .filter(|pair| !pair.is_empty())
            .filter(|pair| !["s", "e", "r"].contains(&pair.split('=').next().unwrap_or_default()))
            .collect();
        let state = format!("s={}", utf8_percent_encode(state, QUERY_VALUE));
        let resource = format!("r={}", utf8_percent_encode(&format!("{path}.{name}"), QUERY_VALUE));
        pairs.push(&state);
        pairs.push(&resource);
        let url = format!("{base}?{}", pairs.join("&"));
        let token = self.meta(TOKEN_FIELD);
        ResourcePost::new(self, url, token)
    }

    /// The base path the current page tells the client (#199), its `<meta name="bails-base">`, which the client's own
    /// requests, to the pushes, the socket, its cookies and the downloads, begin with: empty without one, or without a
    /// current page.
    pub(crate) fn base(&self) -> String {
        match self.current {
            Some(_) => self.meta(BASE_META).unwrap_or_default(),
            None => String::new(),
        }
    }

    /// The `content` of the current page's `<meta name="{name}">`.
    fn meta(&self, name: &str) -> Option<String> {
        let document = Html::parse_document(&self.current().body);
        document
            .tree
            .nodes()
            .filter_map(ElementRef::wrap)
            .find(|element| element.value().name() == "meta" && element.value().attr("name") == Some(name))
            .and_then(|meta| meta.value().attr("content"))
            .map(str::to_owned)
    }

    /// Starts filling the form at `path` on the current page, as a user would: see [`FormTester`].
    ///
    /// # Panics
    ///
    /// When the current page shows no such form, or the form is disabled: it takes no submit.
    #[track_caller]
    pub fn form(&mut self, path: &(impl NamedRef + ?Sized)) -> FormTester<'_> {
        let path = &self.named(path);
        let url = match self.try_event_url(path, "submit") {
            Ok(url) => url,
            Err(why) => self.fail(format_args!("cannot fill the form `{path}`: {why}")),
        };
        let document = Html::parse_document(self.html());
        let at_path = || {
            document
                .tree
                .nodes()
                .filter_map(ElementRef::wrap)
                .filter(|element| element.value().attr(PATH_ATTRIBUTE) == Some(path))
        };
        let submitting = |element: &ElementRef<'_>| element.value().attr("data-bails-on-submit").is_some();
        let Some(element) = at_path().find(submitting).or_else(|| at_path().next()) else {
            self.fail(format_args!("the page shows no form at `{path}`"))
        };
        // A form inside another is a `<div>`, whose fields the browser posts with the `<form>` around it (#142).
        let form = std::iter::once(element)
            .chain(element.ancestors().filter_map(ElementRef::wrap))
            .find(|element| element.value().name() == "form")
            .unwrap_or(element);
        let controls = form
            .descendants()
            .filter_map(ElementRef::wrap)
            .filter_map(Control::of)
            .collect();
        let action = form.value().attr("action").map(str::to_owned);
        // A validating form's element sends the `input` of its fields to its event `validate` (#186).
        let validating = element.value().attr("data-bails-on-input").map(str::to_owned);
        let multipart = form
            .value()
            .attr("enctype")
            .is_some_and(|enctype| enctype.trim().eq_ignore_ascii_case("multipart/form-data"));
        FormTester {
            tester: self,
            path: path.to_owned(),
            url,
            action,
            validating,
            multipart,
            controls,
        }
    }

    // What the current page shows.

    /// The current page's URL, after the redirects that led to it: `/counter?s=7f3a.4`.
    #[track_caller]
    pub fn url(&self) -> &str {
        &self.current().url
    }

    /// The status of the current page's answer.
    #[track_caller]
    pub fn status(&self) -> StatusCode {
        self.current().status
    }

    /// The headers of the current page's answer.
    #[track_caller]
    pub fn headers(&self) -> &HeaderMap {
        &self.current().headers
    }

    /// The current page's HTML, or whatever else its answer holds, as text.
    ///
    /// Its `nonce` attributes are empty, `nonce=""`, as a browser hides them once the page is loaded: the nonce of its
    /// Content Security Policy (#183) is [`nonce`](Self::nonce).
    #[track_caller]
    pub fn html(&self) -> &str {
        &self.current().body
    }

    /// The nonce of the current page's Content Security Policy (#183), which the `nonce` attributes of its `<script>` and
    /// `<style>` elements carried; `None` when the page has no policy with one.
    #[track_caller]
    pub fn nonce(&self) -> Option<&str> {
        self.current().nonce.as_deref()
    }

    /// The head items of the current page (#60, #182): the elements with a `data-bails-head` attribute, in order, the
    /// application's and its components', those at the end of the `<body>` too, with those an Ajax answer added. A
    /// component that asked for a URL twice, or two that asked for the same one, show here once.
    #[track_caller]
    pub fn head(&self) -> Vec<HeadItem> {
        let document = Html::parse_document(self.html());
        document
            .tree
            .nodes()
            .filter_map(ElementRef::wrap)
            .filter(|element| element.value().attr(HEAD_ATTRIBUTE).is_some())
            .map(head_item)
            .collect()
    }

    /// The Ajax answer of the last step, as the application wrote it (#10); `None` when the last step sent no event by
    /// Ajax, or its answer was an error. Its [`head`](AjaxResponse::head) lists the scripts and style sheets of the
    /// components it updates (#60).
    pub fn ajax_answer(&self) -> Option<&AjaxResponse> {
        self.ajax.as_ref()
    }

    /// The functions the last step calls in the browser (#10, #63): those its Ajax answer calls when it keeps the page,
    /// or else those the page it loaded calls once loaded, which the events before kept for the next page the browser
    /// shows ([`EventContext::call_on_next_page`](bails::EventContext::call_on_next_page)). Empty when there are none.
    #[track_caller]
    pub fn calls(&self) -> Vec<Call> {
        if let Some(ajax) = self
            .ajax
            .as_ref()
            .filter(|ajax| ajax.redirect.is_none() && !ajax.reload)
        {
            return ajax.append.clone();
        }
        let document = Html::parse_document(self.html());
        let content = document
            .tree
            .nodes()
            .filter_map(ElementRef::wrap)
            .find(|element| element.value().name() == "meta" && element.value().attr("name") == Some(CALLS_META))
            .and_then(|meta| meta.value().attr("content"));
        content.map_or_else(Vec::new, |json| {
            serde_json::from_str(json).unwrap_or_else(|error| {
                panic!("the page's <meta name=\"{CALLS_META}\"> holds no calls: {error}\n{json}")
            })
        })
    }

    /// The functions the last step's Ajax answer calls before it applies its updates (#186,
    /// [`EventContext::prepend_call`](bails::EventContext::prepend_call)), in order. Empty when there are none, or the
    /// last step sent no event by Ajax or left the page.
    pub fn prepended(&self) -> Vec<Call> {
        self.ajax
            .as_ref()
            .filter(|ajax| ajax.redirect.is_none() && !ajax.reload)
            .map(|ajax| ajax.prepend.clone())
            .unwrap_or_default()
    }

    /// The file the last step downloaded without leaving the page (#179), as the browser got it; or, when the download
    /// failed, its status and its text, as the client tells the component that ordered it. `None` when the last step
    /// downloaded nothing.
    ///
    /// The download of an event's Ajax answer is fetched as the client fetches it, and without JavaScript the event's
    /// answer is the file: a browser saves an attachment that a link or a form's post brings, and stays on the page.
    pub fn downloaded(&self) -> Option<&Fetched> {
        self.downloaded.as_ref()
    }

    /// The URL of the other site the last step sent the browser to (#372), as the application wrote it,
    /// `https://pay.example/checkout/7`: with a redirect, as [`EventContext::redirect_to_site`] and
    /// [`PageContext::redirect_to_site`] answer, with an Ajax answer, or with a push. The tester does not follow it, as
    /// it answers only for the application. `None` when the browser stayed in the application.
    ///
    /// After a redirect, the current page is the redirect's answer, the `303 See Other`, whose headers the test reads;
    /// after an Ajax answer or a push, the page it came to stays the current one, where the browser would be gone.
    ///
    /// [`EventContext::redirect_to_site`]: bails::EventContext::redirect_to_site
    /// [`PageContext::redirect_to_site`]: bails::PageContext::redirect_to_site
    pub fn left_for(&self) -> Option<&str> {
        self.left.as_deref()
    }

    /// The URLs the last step's redirects sent the browser to, in order (#1142): those of the answers, of an Ajax answer
    /// or of a push, with the path and the query, or as the application wrote it for [another site](Self::left_for).
    /// Empty when the step was not redirected.
    pub fn redirects(&self) -> &[String] {
        &self.redirects
    }

    /// Asserts that the last redirect of the last step sent the browser to `url`, as [`redirects`](Self::redirects)
    /// gives it (#1142).
    #[track_caller]
    pub fn assert_redirect(&self, url: &str) -> &Self {
        if self.redirects.last().is_none_or(|last| last != url) {
            self.fail(format_args!(
                "expected the last step to redirect to {url:?}, but its redirects are {:?}",
                self.redirects
            ));
        }
        self
    }

    /// The `Set-Cookie` headers of the answers the tester got since the test last asked for them, in order and as the
    /// application wrote them: to check a cookie's path, domain and flags, which [`cookie`](Self::cookie) leaves out
    /// (#239). Those of the answers to an event, of the redirects it led to, and of the cookie path that sets an
    /// event's cookies over a socket, as the step's answers come.
    pub fn take_set_cookies(&mut self) -> Vec<String> {
        std::mem::take(&mut self.set_cookies)
    }

    /// The value of the cookie `name` the application has set; `None` when it has set none, or removed it.
    pub fn cookie(&self, name: &str) -> Option<&str> {
        self.cookies
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, value)| value.as_str())
    }

    /// The id of the session whose cookie the application has set (#236), read from the cookie without checking its
    /// signature, as a test that looks into the session store needs it; `None` when it has set none.
    pub fn session_id(&self) -> Option<SessionId> {
        // Its name is the application's: `__Host-bails-session` in production, with its base path (#199).
        let value = self.cookie(self.app.session_cookie_name())?;
        value.split_once('.').map(|(id, _)| SessionId::new(id))
    }

    /// The parameters of the current page, which must be a `P`.
    ///
    /// # Panics
    ///
    /// As [`assert_page`](Self::assert_page).
    #[track_caller]
    pub fn params<P: DataPage>(&self) -> P::Params {
        let page = self.current();
        if !page.status.is_success() {
            self.fail(format_args!(
                "expected the page {}, but the answer is a {}",
                type_name::<P>(),
                page.status
            ));
        }
        match self.app.params_of::<P>(page.provided.as_ref().unwrap_or(&page.url)) {
            Ok(params) => params,
            Err(error) => self.fail(format_args!("expected the page {}: {error}", type_name::<P>())),
        }
    }

    /// The element of the component at `path` on the current page; `None` when the page does not show it.
    ///
    /// A component whose markup writes no element of its own, as a `<bails:container>`, cannot be found; its
    /// children can.
    ///
    /// # Panics
    ///
    /// When there is no current page, `path` is not a component's path, or the application does not run in
    /// [`Mode::Development`].
    #[track_caller]
    pub fn element(&self, path: &(impl NamedRef + ?Sized)) -> Option<Element> {
        let path = &self.try_named(path)?;
        match self.find(path) {
            Found::Element(element) => Some(element),
            Found::Placeholder | Found::Missing => None,
        }
    }

    // The assertions.

    /// Asserts that the current page's answer has `status`.
    #[track_caller]
    pub fn assert_status(&self, status: StatusCode) -> &Self {
        let actual = self.current().status;
        if actual != status {
            self.fail(format_args!("expected the status {status}, but it is {actual}"));
        }
        self
    }

    /// Asserts that the current page is a `P`: its answer is a success, and its URL one of `P`'s, or that of a
    /// [`PageProvider`](bails::PageProvider) that chose it (#1811).
    #[track_caller]
    pub fn assert_page<P: DataPage>(&self) -> &Self {
        self.params::<P>();
        self
    }

    /// Asserts that the component at `path` shows `text`: its element's text, with each run of white space made one
    /// space and none at the ends, as [`Element::text`] gives it.
    #[track_caller]
    pub fn assert_text(&self, path: &(impl NamedRef + ?Sized), text: &str) -> &Self {
        let path = &self.named(path);
        let element = self.shown(path);
        if element.text() != text {
            self.fail(format_args!(
                "expected `{path}` to show {text:?}, but it shows {:?}",
                element.text()
            ));
        }
        self
    }

    /// Asserts that the current page shows the component at `path`.
    #[track_caller]
    pub fn assert_visible(&self, path: &(impl NamedRef + ?Sized)) -> &Self {
        let path = &self.named(path);
        self.shown(path);
        self
    }

    /// Asserts that the current page does not show the component at `path`: it has no element there, or only the
    /// placeholder of a hidden component.
    ///
    /// A component the state leaves out, a row that is not there, one of an earlier state of the page this tester saw,
    /// and whatever is inside a component that is not rendered count as hidden. A path that no component of the page
    /// can have does not, as one with a typo (#1737): it is told by [`Component::child_ids`](bails::Component::child_ids)
    /// of the components around it, so one inside a component that does not know its children's ids passes.
    ///
    /// # Panics
    ///
    /// When the page shows the component, or can have none at `path`, or the current answer is of no page of the
    /// application.
    #[track_caller]
    pub fn assert_invisible(&self, path: &(impl NamedRef + ?Sized)) -> &Self {
        if let Some(path) = &self.try_named(path) {
            if let Found::Element(_) = self.find(path) {
                self.fail(format_args!("expected `{path}` to be hidden, but the page shows it"));
            }
            self.assert_possible(path);
        }
        self
    }

    /// Asserts that the element of the component at `path` has the attribute `name` with `value`. A flag without a
    /// value, as `disabled`, has the empty value. Of a widget around a form control, as a drop-down's `<div>` around its
    /// `<select>`, an attribute the element does not have is the control's (#1843), as `aria-invalid`.
    #[track_caller]
    pub fn assert_attribute(&self, path: &(impl NamedRef + ?Sized), name: &str, value: &str) -> &Self {
        let path = &self.named(path);
        match self.attribute_of(path, name).as_deref() {
            Some(actual) if actual == value => {}
            Some(actual) => self.fail(format_args!(
                "expected `{path}` to have {name}={value:?}, but it has {name}={actual:?}"
            )),
            None => self.fail(format_args!(
                "expected `{path}` to have {name}={value:?}, but it has no {name}"
            )),
        }
        self
    }

    /// Asserts that the element of the component at `path` has no attribute `name`, nor the form control a widget has
    /// inside it (#1843).
    #[track_caller]
    pub fn assert_no_attribute(&self, path: &(impl NamedRef + ?Sized), name: &str) -> &Self {
        let path = &self.named(path);
        if let Some(actual) = self.attribute_of(path, name) {
            self.fail(format_args!(
                "expected `{path}` to have no {name}, but it has {name}={actual:?}"
            ));
        }
        self
    }

    /// Asserts that the user can use the component at `path` (#1142): that it is not disabled, as
    /// [`assert_disabled`](Self::assert_disabled) tells.
    #[track_caller]
    pub fn assert_enabled(&self, path: &(impl NamedRef + ?Sized)) -> &Self {
        let path = &self.named(path);
        if self.is_disabled(path) {
            self.fail(format_args!("expected `{path}` to be enabled, but it is disabled"));
        }
        self
    }

    /// Asserts that the component at `path` is disabled on the current page (#1142): its element is `disabled`, or
    /// `aria-disabled="true"` as a link, or stands in a disabled `<fieldset>`; or it is a group whose every control
    /// is disabled.
    #[track_caller]
    pub fn assert_disabled(&self, path: &(impl NamedRef + ?Sized)) -> &Self {
        let path = &self.named(path);
        if !self.is_disabled(path) {
            self.fail(format_args!("expected `{path}` to be disabled, but it is enabled"));
        }
        self
    }

    /// Asserts that the field at `path` is marked required (#1142): its element, or the form control a widget has inside
    /// it (#1843), has `aria-required="true"` or `required`.
    #[track_caller]
    pub fn assert_required(&self, path: &(impl NamedRef + ?Sized)) -> &Self {
        let path = &self.named(path);
        let of = |name: &str| self.attribute_of(path, name);
        if of("required").is_none() && of("aria-required").as_deref() != Some("true") {
            self.fail(format_args!(
                "expected `{path}` to be required, but its element is not marked so"
            ));
        }
        self
    }

    /// The URL the client sends `event` of the component at `path` to: its element's attribute `data-bails-on-<event>`,
    /// or, for a link of a page, whose attribute has no value, the event's URL its `href` holds (#140). For a test that
    /// sends the event itself, as over a socket.
    ///
    /// # Panics
    ///
    /// When the page does not show the component, or its element sends no such event, as when it is disabled.
    #[track_caller]
    pub fn event_url(&self, path: &(impl NamedRef + ?Sized), event: &str) -> String {
        let path = &self.named(path);
        self.try_event_url(path, event)
            .unwrap_or_else(|why| self.fail(format_args!("`{path}` sends no `{event}`: {why}")))
    }

    /// Asserts that the client sends `event` of the component at `path` to `url`: the URL of its element's attribute
    /// `data-bails-on-<event>`, or, for a link of a page, whose attribute has no value, the event's URL its `href`
    /// holds (#140).
    #[track_caller]
    pub fn assert_event_url(&self, path: &(impl NamedRef + ?Sized), event: &str, url: &str) -> &Self {
        let path = &self.named(path);
        match self.try_event_url(path, event) {
            Ok(actual) if actual == url => {}
            Ok(actual) => self.fail(format_args!(
                "expected `{path}` to send `{event}` to {url:?}, but it sends it to {actual:?}"
            )),
            Err(why) => self.fail(format_args!(
                "expected `{path}` to send `{event}` to {url:?}, but it sends none: {why}"
            )),
        }
        self
    }

    /// Asserts that the last step's Ajax answer updated the component at `path` (#10): it renders the component
    /// again, alone or within a component around it.
    ///
    /// # Panics
    ///
    /// Besides when it was not updated: when the last step got no Ajax answer that updates the page, as a step
    /// without JavaScript, or an answer that loaded the page whole; and when the update that renders it has the id
    /// of no element of the page, which a browser leaves out (#140).
    #[track_caller]
    pub fn assert_updated(&self, path: &(impl NamedRef + ?Sized)) -> &Self {
        let path = &self.named(path);
        let answer = self.kept_page();
        let Some(update) = answer
            .updates
            .iter()
            .find(|update| markup::has_attribute(&update.html, PATH_ATTRIBUTE, path))
        else {
            self.fail(format_args!(
                "expected the Ajax answer to update `{path}`, but it updates {:?}",
                updated(answer)
            ))
        };
        if self.unmatched.contains(&update.id) {
            self.fail(format_args!(
                "the Ajax answer updates `{path}` in the element `{}`, but the page had no element with that id, so \
                 a browser would not show it",
                update.id
            ));
        }
        self
    }

    /// Asserts that the form control of the component at `path` holds `value`, as the browser would send it: an
    /// `<input>`'s value, a `<textarea>`'s text, a `<select>`'s chosen option's value. After a form refused its input,
    /// the input it was sent.
    ///
    /// The control is the component's element, or the element inside it with the component's path, as the control a
    /// widget draws over, which sits in the widget's own element (#64).
    ///
    /// # Panics
    ///
    /// When the page does not show the component, or it has no `<input>`, `<textarea>` or `<select>`.
    #[track_caller]
    pub fn assert_value(&self, path: &(impl NamedRef + ?Sized), value: &str) -> &Self {
        let path = &self.named(path);
        let actual = self.values(path).into_iter().next().unwrap_or_default();
        if actual != value {
            self.fail(format_args!(
                "expected `{path}` to hold {value:?}, but it holds {actual:?}"
            ));
        }
        self
    }

    /// Asserts that the form control of the component at `path` holds `values`, in their order, as the browser would
    /// send them: the chosen options of a `<select multiple>`, the value of another control. The control is found as
    /// [`assert_value`](Self::assert_value) finds it.
    ///
    /// # Panics
    ///
    /// Besides when it holds other values: as [`assert_value`](Self::assert_value).
    #[track_caller]
    pub fn assert_values(&self, path: &(impl NamedRef + ?Sized), values: &[&str]) -> &Self {
        let path = &self.named(path);
        let actual = self.values(path);
        if actual != values {
            self.fail(format_args!(
                "expected `{path}` to hold {values:?}, but it holds {actual:?}"
            ));
        }
        self
    }

    /// The values the form control of the component at `path` sends: see [`assert_value`](Self::assert_value).
    #[track_caller]
    fn values(&self, path: &str) -> Vec<String> {
        self.shown(path);
        let document = Html::parse_document(self.html());
        let control = document
            .tree
            .nodes()
            .filter_map(ElementRef::wrap)
            .filter(|element| element.value().attr(PATH_ATTRIBUTE) == Some(path))
            .find_map(Control::of);
        match control {
            Some(Control {
                kind: ControlKind::Text | ControlKind::Select { .. },
                values,
                ..
            }) => values,
            _ => self.fail(format_args!(
                "`{path}` is no text field, text area or drop-down choice with a name"
            )),
        }
    }

    /// Asserts that the last step's Ajax answer did not update the component at `path` (#10): neither alone nor
    /// within a component around it.
    ///
    /// # Panics
    ///
    /// Besides when it was updated: as [`assert_updated`](Self::assert_updated).
    #[track_caller]
    pub fn assert_not_updated(&self, path: &(impl NamedRef + ?Sized)) -> &Self {
        let answer = self.kept_page();
        let Some(path) = &self.try_named(path) else {
            return self;
        };
        if let Some(update) = answer
            .updates
            .iter()
            .find(|update| markup::has_attribute(&update.html, PATH_ATTRIBUTE, path))
        {
            self.fail(format_args!(
                "expected the Ajax answer not to update `{path}`, but its update of `{}` holds it",
                update.id
            ));
        }
        self
    }

    /// Asserts that the last step's Ajax answer moves the focus to the element of the component at `path` (#10), or, of a
    /// widget around a form control, to the control (#1843): the browser gives the focus to no `<div>`.
    #[track_caller]
    pub fn assert_focus(&self, path: &(impl NamedRef + ?Sized)) -> &Self {
        let path = &self.named(path);
        let focus = self.kept_page().focus.clone();
        let element = self.shown(path);
        let element = self.control_at(path).unwrap_or(element);
        let id = element.attribute("id");
        if focus.is_none() || focus.as_deref() != id {
            self.fail(format_args!(
                "expected the Ajax answer to focus `{path}`, whose element has the id {id:?}, but it focuses {focus:?}"
            ));
        }
        self
    }

    /// Asserts that the feedback panel at `path` shows the messages `texts`, in order: the texts of its items, as
    /// [`Element::text`] gives them. `&[]` asserts that it shows none. [`assert_messages`](Self::assert_messages) checks
    /// their level too.
    #[track_caller]
    pub fn assert_feedback(&self, path: &(impl NamedRef + ?Sized), texts: &[&str]) -> &Self {
        let path = &self.named(path);
        let shown: Vec<String> = self.messages(path).into_iter().map(|(_, text)| text).collect();
        if shown != texts {
            self.fail(format_args!(
                "expected the feedback panel `{path}` to show {texts:?}, but it shows {shown:?}"
            ));
        }
        self
    }

    /// Asserts that the messages of `level` the feedback panel at `path` shows are `texts`, in order (#1142), whatever
    /// it shows of other levels. `&[]` asserts that it shows none of `level`.
    #[track_caller]
    pub fn assert_messages(&self, path: &(impl NamedRef + ?Sized), level: Level, texts: &[&str]) -> &Self {
        let path = &self.named(path);
        let shown = self.messages(path);
        let of_level = shown
            .iter()
            .filter(|(of, _)| of == level.name())
            .map(|(_, text)| text.as_str());
        if !of_level.eq(texts.iter().copied()) {
            self.fail(format_args!(
                "expected the feedback panel `{path}` to show the {} messages {texts:?}, but it shows {shown:?}",
                level.name()
            ));
        }
        self
    }

    /// Asserts that the current page's HTML holds `html`, as the application wrote it, escaped.
    #[track_caller]
    pub fn assert_contains(&self, html: &str) -> &Self {
        if !self.current().body.contains(html) {
            self.fail(format_args!("expected the page to contain {html:?}"));
        }
        self
    }

    /// Asserts that the current page's HTML does not hold `html`.
    #[track_caller]
    pub fn assert_not_contains(&self, html: &str) -> &Self {
        if self.current().body.contains(html) {
            self.fail(format_args!("expected the page not to contain {html:?}"));
        }
        self
    }

    // How it works.

    /// The path `component` names, its own or that of the component of the page that carries the handle (#1376).
    #[track_caller]
    fn named(&self, component: &(impl NamedRef + ?Sized)) -> String {
        let address = component.to_address();
        self.try_named(&address).unwrap_or_else(|| {
            self.fail(format_args!(
                "the page shows no component that carries {}{}",
                shown_as(&address),
                self.components_told()
            ))
        })
    }

    /// [`named`](Self::named); `None` when the page shows no component that carries the handle.
    #[track_caller]
    fn try_named(&self, component: &(impl NamedRef + ?Sized)) -> Option<String> {
        match component.to_address() {
            Address::Path(path) => Some(path),
            Address::Handle(handle) => {
                let mut paths = self.carriers(handle);
                let last = paths.pop()?;
                if !paths.is_empty() {
                    paths.push(last);
                    self.fail(format_args!(
                        "{} components of the page carry {handle:?}, at {paths:?}: name one by its path",
                        paths.len()
                    ));
                }
                Some(last)
            }
        }
    }

    /// The paths of the components of the current page whose elements say they carry `handle`.
    #[track_caller]
    fn carriers(&self, handle: Handle) -> Vec<String> {
        self.mode_with_paths();
        let (name, document) = (handle.name(), Html::parse_document(&self.current().body));
        let mut paths: Vec<String> = Vec::new();
        for element in document.tree.nodes().filter_map(ElementRef::wrap) {
            let carried = element.value().attr(HANDLE_ATTRIBUTE).unwrap_or_default();
            if carried.split(' ').any(|carried| carried == name)
                && let Some(path) = element.value().attr(PATH_ATTRIBUTE)
                && !paths.iter().any(|known| known == path)
            {
                paths.push(path.to_owned());
            }
        }
        paths
    }

    /// The messages of the feedback panel at `path`, each with the name of its level, empty when its class has none. A
    /// list an item holds (#1582) is part of its message.
    #[track_caller]
    fn messages(&self, path: &str) -> Vec<(String, String)> {
        let panel = self.shown(path);
        Html::parse_fragment(panel.html())
            .tree
            .nodes()
            .filter_map(ElementRef::wrap)
            .filter(|item| {
                let is_item = |element: &ElementRef<'_>| {
                    let inside = element.parent().and_then(ElementRef::wrap);
                    element.value().name() == "li" && inside.is_some_and(|parent| parent.value().name() != "html")
                };
                is_item(item)
                    && !item
                        .ancestors()
                        .filter_map(ElementRef::wrap)
                        .any(|outer| is_item(&outer))
            })
            .map(|item| {
                let level = item
                    .value()
                    .classes()
                    .find_map(|class| class.strip_prefix("bails-feedback-"));
                (level.unwrap_or_default().to_owned(), Element::of(item).text)
            })
            .collect()
    }

    /// Whether the element of the component at `path`, which the page must show, is disabled (#1142).
    #[track_caller]
    fn is_disabled(&self, path: &str) -> bool {
        self.shown(path);
        let document = Html::parse_document(&self.current().body);
        let elements: Vec<ElementRef<'_>> = document
            .tree
            .nodes()
            .filter_map(ElementRef::wrap)
            .filter(|element| {
                element.value().attr(PATH_ATTRIBUTE) == Some(path) && element.value().name() != "template"
            })
            .collect();
        elements.iter().any(|element| disabled(*element)) || {
            let mut controls = elements
                .iter()
                .flat_map(|element| element.descendent_elements())
                .filter(|element| CONTROLS_OF_FORMS.contains(&element.value().name()))
                .peekable();
            controls.peek().is_some() && controls.all(disabled)
        }
    }

    #[track_caller]
    fn current(&self) -> &Answer {
        match &self.current {
            Some(page) => page,
            None => panic!("there is no current page yet: open one with `start` or `get`"),
        }
    }

    /// Panics with `message` and the current page.
    #[track_caller]
    fn fail(&self, message: fmt::Arguments<'_>) -> ! {
        match &self.current {
            Some(page) => panic!(
                "{message}\n\nThe current page, `{}`, answered {}:\n{}",
                page.url, page.status, page.body
            ),
            None => panic!("{message}"),
        }
    }

    /// The last step's Ajax answer, which updates the page.
    #[track_caller]
    fn kept_page(&self) -> &AjaxResponse {
        self.mode_with_paths();
        match &self.ajax {
            Some(answer) if answer.redirect.is_some() || answer.reload => self.fail(format_args!(
                "the last step's Ajax answer loaded the page whole: {}",
                serde_json::to_string(answer).unwrap_or_default()
            )),
            Some(answer) => answer,
            None => self.fail(format_args!(
                "the last step got no Ajax answer: it sent no event, sent it without JavaScript, or the answer was an \
                 error"
            )),
        }
    }

    /// Panics unless the application runs in [`Mode::Development`], which writes the components' paths.
    #[track_caller]
    fn mode_with_paths(&self) {
        if self.app.mode() != Mode::Development {
            panic!(
                "the tester finds components by the `{PATH_ATTRIBUTE}` attributes that only Mode::Development \
                 writes: build the application with `.mode(Mode::Development)`"
            );
        }
    }

    /// The element of the component at `path`, which the page must show.
    #[track_caller]
    fn shown(&self, path: &str) -> Element {
        match self.find(path) {
            Found::Element(element) => element,
            Found::Placeholder => self.fail(format_args!(
                "expected `{path}` to be shown, but it is hidden: the page has only its placeholder"
            )),
            Found::Missing => self.fail(format_args!(
                "the page shows no component at `{path}`{}",
                self.components_told()
            )),
        }
    }

    /// The form control of the component at `path`: its element, or the one inside it with the component's path, as the
    /// control a widget draws over (#64).
    #[track_caller]
    fn control_at(&self, path: &str) -> Option<Element> {
        let is_control = |element: &Element| CONTROLS_OF_FORMS.contains(&element.name());
        match self.find_preferring(path, is_control) {
            Found::Element(element) => Some(element).filter(is_control),
            Found::Placeholder | Found::Missing => None,
        }
    }

    /// The attribute `name` of the element of the component at `path`, which the page must show, or else that of its
    /// form control.
    #[track_caller]
    fn attribute_of(&self, path: &str, name: &str) -> Option<String> {
        let element = self.shown(path);
        let own = element.attribute(name).map(str::to_owned);
        own.or_else(|| self.control_at(path)?.attribute(name).map(str::to_owned))
    }

    #[track_caller]
    fn find(&self, path: &str) -> Found {
        self.find_preferring(path, |_| true)
    }

    /// The element of the component at `path`: of several, as a component writes around its content's element at
    /// the same path (#545), the first that `preferred` takes, or else the first.
    #[track_caller]
    fn find_preferring(&self, path: &str, preferred: impl Fn(&Element) -> bool) -> Found {
        let page = self.current();
        if let Err(error) = ComponentPath::parse(path) {
            panic!("`{path}` is not a component's path: {error}");
        }
        self.mode_with_paths();
        let document = Html::parse_document(&page.body);
        let mut found = Found::Missing;
        for element in document.tree.nodes().filter_map(ElementRef::wrap) {
            if element.value().attr(PATH_ATTRIBUTE) != Some(path) {
                continue;
            }
            if element.value().name() == "template" && element.value().attr("data-bails-placeholder").is_some() {
                if matches!(found, Found::Missing) {
                    found = Found::Placeholder;
                }
                continue;
            }
            let element = Element::of(element);
            if preferred(&element) {
                return Found::Element(element);
            }
            if !matches!(found, Found::Element(_)) {
                found = Found::Element(element);
            }
        }
        found
    }

    /// The URL that sends `event` to the component at `path`, from its element's attribute, as the client reads it; why
    /// there is none. An `<a>` whose attribute has no value, a [`Link`](bails::Link) of a page, sends it to the event's
    /// URL its `href` holds (#140).
    #[track_caller]
    fn try_event_url(&self, path: &str, event: &str) -> Result<String, String> {
        let attribute = format!("{EVENT_ATTRIBUTE_PREFIX}{event}");
        let element = match self.find_preferring(path, |element| element.attribute(&attribute).is_some()) {
            Found::Element(element) => element,
            Found::Placeholder => return Err("it is hidden".into()),
            Found::Missing => return Err(format!("the page shows no such component{}", self.components_told())),
        };
        match element.attribute(&attribute) {
            Some("") if element.name() == "a" => element
                .attribute("href")
                .and_then(link_event_url)
                .ok_or_else(|| format!("its {attribute} has no URL, and its href holds no event with a key")),
            Some("") => Err(format!("its {attribute} has no URL")),
            Some(url) => Ok(url.to_owned()),
            None if element.attribute("aria-disabled") == Some("true") || element.attribute("disabled").is_some() => {
                Err("it is disabled".into())
            }
            None => Err(format!("it takes no such events: its element has no {attribute}")),
        }
    }

    /// The fields every event sends: the page's state token and the session's request token, from the page's
    /// `<meta>` elements; why there are none.
    #[track_caller]
    fn tokens(&self) -> Result<Vec<(String, String)>, String> {
        let document = Html::parse_document(&self.current().body);
        let meta = |name: &str| {
            document
                .tree
                .nodes()
                .filter_map(ElementRef::wrap)
                .find(|element| element.value().name() == "meta" && element.value().attr("name") == Some(name))
                .and_then(|meta| meta.value().attr("content"))
                .map(|content| (name.to_owned(), content.to_owned()))
                .ok_or_else(|| {
                    format!("the current page has no <meta name=\"{name}\">, so it is no page of the application")
                })
        };
        let state = meta(STATE_FIELD)?;
        // A page that takes events without a session has no request token, and the client sends an empty one (#1611).
        let token = match is_stateless(&state.1) {
            true => (TOKEN_FIELD.to_owned(), String::new()),
            false => meta(TOKEN_FIELD)?,
        };
        Ok(vec![state, token])
    }

    /// Goes to `url` with a `GET`, and keeps where it arrives.
    async fn go(&mut self, url: String) -> &mut Self {
        self.ajax = None;
        self.downloaded = None;
        self.redirects.clear();
        self.navigate(Method::GET, url, None).await;
        self
    }

    /// Posts an event to `url` with `body`, whose fields start with the page's tokens: by Ajax, or over the page's
    /// socket when it has one that takes its events (#14), and applies the answer to the current page, or without
    /// JavaScript, and keeps where the answer sends the browser. A form's submit (#9) brings its fields here, and its
    /// files (#66), which go by Ajax.
    ///
    /// A download the answer orders (#179) is fetched then, and the event that tells how it went is posted as the
    /// client posts it, with its answer applied in its turn.
    async fn post_event(&mut self, url: String, body: Posted) {
        self.downloaded = None;
        self.redirects.clear();
        let mut next = Some((url, body));
        while let Some((url, body)) = next.take() {
            let Some(download) = self.post_one_event(url, body).await else {
                return;
            };
            next = self.download(download).await;
        }
    }

    /// Posts one event, as [`post_event`](Self::post_event) does, and gives the download its answer orders.
    async fn post_one_event(&mut self, url: String, body: Posted) -> Option<DownloadOrder> {
        self.ajax = None;
        if !self.javascript {
            self.navigate(Method::POST, url, Some(body)).await;
            return None;
        }
        self.inspector.take();
        let ajax: AjaxResponse = match self.send_by_socket(&url, &body).await {
            Some(socket::Reply::Answer(answer, _)) => serde_json::from_value(answer).unwrap_or_else(|error| {
                panic!("the socket's answer to `{url}` is no answer of the Ajax protocol: {error}")
            }),
            Some(socket::Reply::Error(status, text, page)) => {
                self.current = Some(Answer::new(url, status, HeaderMap::new(), text));
                self.show_error_page(page).await;
                return None;
            }
            None => {
                let answer = self.send(&Method::POST, &url, Some(body), true).await;
                self.ajax_answer_of(&url, answer).await?
            }
        };
        // The client fetches a download only for an answer that keeps the page.
        let download = ajax
            .download
            .clone()
            .filter(|_| ajax.redirect.is_none() && !ajax.reload);
        self.answered(&url, ajax).await;
        download
    }

    /// The Ajax answer that a request to `url` was answered with; `None` when it is an error, which becomes the current
    /// page, or the error page it names.
    async fn ajax_answer_of(
        &mut self,
        url: &str,
        (status, headers, body): (StatusCode, HeaderMap, Vec<u8>),
    ) -> Option<AjaxResponse> {
        let answer = Answer::new(
            url.to_owned(),
            status,
            headers,
            String::from_utf8_lossy(&body).into_owned(),
        );
        let is_json = answer
            .headers
            .get(CONTENT_TYPE)
            .is_some_and(|value| value.as_bytes().starts_with(b"application/json"));
        if answer.status != StatusCode::OK || !is_json {
            let page = answer.headers.get(ERROR_PAGE_HEADER);
            let page = page.and_then(|url| url.to_str().ok()).map(str::to_owned);
            self.current = Some(answer);
            self.show_error_page(page).await;
            return None;
        }
        Some(serde_json::from_str(&answer.body).unwrap_or_else(|error| {
            panic!(
                "the answer to `{url}` is no answer of the Ajax protocol: {error}\n{}",
                answer.body
            )
        }))
    }

    /// Goes to `page`, the error page a failed event names, as the client does (#1138); stays without one.
    async fn show_error_page(&mut self, page: Option<String>) {
        if let Some(page) = page {
            self.navigate(Method::GET, page, None).await;
        }
    }

    /// Fetches the download `order` as the client does (#179), and keeps the file, or how it failed: from its URL, which
    /// must be under `/_bails/download`, below the page's base path (#199); as a blob, or else reading how it went from the cookie of its key, which it
    /// removes. It gives the event that tells the component that ordered it how it went, when the component takes it.
    async fn download(&mut self, order: DownloadOrder) -> Option<(String, Posted)> {
        let downloads = format!("{}{DOWNLOAD_PATH}", self.base());
        if !order
            .url
            .strip_prefix(downloads.as_str())
            .is_some_and(|query| query.starts_with('?'))
        {
            panic!(
                "the answer orders a download from `{}`, which the client does not fetch: not under {downloads}",
                order.url
            );
        }
        let (status, headers, body) = self.send(&Method::GET, &order.url, None, false).await;
        let cookie = match (order.mode, &order.key) {
            (DownloadMode::Blob, _) => None,
            (_, Some(key)) => {
                let name = format!("{DOWNLOAD_COOKIE_PREFIX}{key}");
                let value = self.cookie(&name).map(str::to_owned);
                self.cookies.retain(|(n, _)| *n != name);
                Some(value.unwrap_or_else(|| {
                    panic!(
                        "the download from `{}` was answered with {status}, without the cookie that tells how it went",
                        order.url
                    )
                }))
            }
            (mode, None) => panic!("the answer orders a download in mode {mode:?} without the key of its cookie"),
        };
        let (status, body) = match cookie.as_deref() {
            None | Some("200") => (status, body),
            Some(outcome) => {
                let (code, text) = outcome.split_once(':').unwrap_or((outcome, ""));
                let code = code
                    .parse()
                    .ok()
                    .and_then(|code| StatusCode::from_u16(code).ok())
                    .unwrap_or_else(|| panic!("the cookie of the download from `{}` holds `{outcome}`", order.url));
                (code, percent_decode_str(text).decode_utf8_lossy().as_bytes().to_vec())
            }
        };
        let succeeded = status.is_success();
        let failure = (!succeeded).then(|| String::from_utf8_lossy(&body).into_owned());
        self.downloaded = Some(Fetched {
            url: order.url,
            status,
            headers,
            body,
        });

        let element = self.element_by_id(order.id.as_deref()?)?;
        let tokens = self.tokens().ok()?;
        let (event, fields) = match failure {
            None => (DOWNLOADED_EVENT, Vec::new()),
            Some(text) => (
                DOWNLOAD_FAILED_EVENT,
                vec![
                    (STATUS_FIELD.to_owned(), status.as_u16().to_string()),
                    (TEXT_FIELD.to_owned(), text),
                ],
            ),
        };
        let url = element
            .attribute(&format!("{EVENT_ATTRIBUTE_PREFIX}{event}"))?
            .to_owned();
        let mut sent = tokens;
        sent.extend(fields);
        Some((url, Posted::form(&sent)))
    }

    /// The element of the current page whose `id` is `id`.
    fn element_by_id(&self, id: &str) -> Option<Element> {
        let document = Html::parse_document(&self.current().body);
        document
            .tree
            .nodes()
            .filter_map(ElementRef::wrap)
            .find(|element| element.value().attr("id") == Some(id))
            .map(Element::of)
    }

    /// Follows the Ajax answer `ajax` to the event sent to `url`: where it sends the browser, or the page it reloads, or
    /// the updates it brings to the current page.
    async fn answered(&mut self, url: &str, ajax: AjaxResponse) {
        if ajax.version != PROTOCOL_VERSION {
            panic!(
                "the answer to `{url}` is of version {} of the Ajax protocol, not {PROTOCOL_VERSION}",
                ajax.version
            );
        }
        let page = self.current().url.clone();
        self.left = None;
        if let Some(location) = ajax.redirect.as_ref().filter(|location| leaves(location)) {
            self.left = Some(location.clone());
            self.redirects.push(location.clone());
        } else if let Some(location) = &ajax.redirect {
            self.redirected(resolve(&page, location)).await;
        } else if ajax.reload {
            self.navigate(Method::GET, page, None).await;
        } else {
            let changes = self.changes(&ajax);
            self.apply(&ajax);
            self.update_tree(&ajax, changes);
        }
        self.ajax = Some(ajax);
    }

    /// Goes to `url`, where an Ajax answer or a push sends the browser, unless the test follows no redirects (#1142).
    async fn redirected(&mut self, url: String) {
        self.redirects.push(url.clone());
        if self.follow_redirects {
            self.navigate(Method::GET, url, None).await;
        }
    }

    /// Applies an Ajax answer that updates the current page, as the client does: the state token and the URL, then
    /// the scripts and style sheets the page lacks, at the end of its `<head>`, then the updates, each in place of the
    /// element with its id; an id that is not on the page is skipped.
    fn apply(&mut self, ajax: &AjaxResponse) {
        let page = self.current.as_mut().expect("an event goes from a current page");
        if let Some(state) = &ajax.state
            && let Some(at) = markup::meta(&page.body, STATE_FIELD)
        {
            let meta = format!("<meta name=\"{STATE_FIELD}\" content=\"{}\">", markup::escape(state));
            page.body.replace_range(at, &meta);
            // The links and forms that work without the client follow the page's version, as the client keeps them.
            for (at, kind) in markup::versioned(&page.body).into_iter().rev() {
                let value = match kind {
                    markup::Versioned::Link => with_state(&markup::unescape(&page.body[at.clone()]), state),
                    markup::Versioned::Field => Some(state.clone()),
                };
                if let Some(value) = value {
                    page.body.replace_range(at, &markup::escape(&value));
                }
            }
        }
        // A page that subscribes only now takes the answer's push mark; one that had a mark keeps it (#139).
        if let Some(mark) = &ajax.mark
            && markup::meta(&page.body, MARK_META).is_none()
            && let Some(at) = markup::head_end(&page.body)
        {
            let meta = format!("<meta name=\"{MARK_META}\" content=\"{}\">", markup::escape(mark));
            page.body.insert_str(at, &meta);
        }
        if let Some(url) = &ajax.url {
            page.url = resolve(&page.url, url);
            page.provided = None;
        } else if let (Some(base), Some(state)) = (&ajax.base, &ajax.state) {
            let token = state.rsplit_once('~').map_or(state.as_str(), |(token, _)| token);
            let query = if base.contains('?') { '&' } else { '?' };
            let url = format!("{base}{query}s={}", utf8_percent_encode(token, QUERY_VALUE));
            page.url = resolve(&page.url, &url);
            page.provided = None;
        }
        for item in &ajax.head {
            // The page's modules have started: the client adds no import map (#1386).
            if item.kind == HeadKind::ImportMap {
                continue;
            }
            let changed = match item.kind {
                HeadKind::Meta => "content",
                _ => "href",
            };
            if let Some((tag, value)) = markup::with_attribute(&page.body, HEAD_ATTRIBUTE, &item.key(), changed) {
                // As the client, it changes a `<meta>` and swaps a named style sheet, of another URL (#1606).
                match item.kind {
                    _ if item.is_kept() => {}
                    HeadKind::Meta if !is_own_meta(item) => {
                        let content = markup::escape(item.content().unwrap_or_default());
                        page.body.replace_range(value, &content);
                    }
                    HeadKind::Style
                        if item.name().is_some() && markup::unescape(&page.body[value.clone()]) != item.url =>
                    {
                        page.body.replace_range(tag, &item.html());
                    }
                    _ => {}
                }
                continue;
            }
            let at = if item.is_at_body_end() {
                Some(markup::body_end(&page.body))
            } else {
                markup::head_end(&page.body)
            };
            if let Some(at) = at {
                page.body.insert_str(at, &item.html());
            }
        }
        self.unmatched.clear();
        if let Some(html) = &ajax.page {
            page.policies
                .check_update(html, &format!("the page at `{}`, sent by Ajax,", page.url));
            page.body.clone_from(html);
        }
        for update in &ajax.updates {
            page.policies
                .check_update(&update.html, &format!("the update of `{}`", update.id));
            if let Some(at) = markup::element(&page.body, &update.id) {
                page.body.replace_range(at, &update.html);
            } else if let Some(at) = update.place.as_ref().and_then(|place| placed(&page.body, place)) {
                // An element the page lacks goes where the answer says (#409), as the client puts it.
                page.body.insert_str(at, &update.html);
            } else {
                self.unmatched.push(update.id.clone());
            }
        }
        for id in &ajax.removals {
            // An element the page lacks is skipped (#1393), as the client does.
            if let Some(at) = markup::element(&page.body, id) {
                page.body.replace_range(at, "");
            }
        }
        markup::sync_labels(&mut page.body, &ajax.labels);
        if ajax.page.is_some() || !ajax.updates.is_empty() || !ajax.removals.is_empty() {
            references::check(&page.body, &format!("the page at `{}`, updated by Ajax,", page.url));
        }
    }

    /// Sends a request and follows its redirects; where it arrives becomes the current page.
    async fn navigate(&mut self, mut method: Method, mut url: String, mut form: Option<Posted>) {
        // The page goes, and its connection with it (#13).
        self.push = None;
        self.push_last = None;
        self.left = None;
        for _ in 0..=MAX_REDIRECTS {
            self.inspector.take();
            let (status, headers, body) = self.send(&method, &url, form.clone(), false).await;
            if self.current.is_some() && status.is_success() && is_attachment(&headers) {
                // A download (#179): the browser saves the file, and stays on the page.
                self.downloaded = Some(Fetched {
                    url,
                    status,
                    headers,
                    body,
                });
                return;
            }
            let mut answer = Answer::new(
                url.clone(),
                status,
                headers,
                String::from_utf8_lossy(&body).into_owned(),
            );
            answer.tree = self.inspected().map(tree::Tree::from);
            answer.provided = self.provided.take();
            let location = answer.headers.get(LOCATION).filter(|_| answer.status.is_redirection());
            let refresh = (!self.javascript && answer.is_html())
                .then(|| noscript_refresh(&answer.body))
                .flatten();
            let location = match (location, &refresh) {
                (Some(location), _) => location
                    .to_str()
                    .unwrap_or_else(|_| panic!("the redirect from `{url}` goes to a URL that is not text")),
                (None, Some(refresh)) => refresh,
                (None, None) => {
                    self.current = Some(answer);
                    return;
                }
            };
            if leaves(location) {
                // Another site's page (#372): the tester stops at the redirect.
                self.left = Some(location.to_owned());
                self.redirects.push(location.to_owned());
                self.current = Some(answer);
                return;
            }
            url = resolve(&url, location);
            self.redirects.push(url.clone());
            if !self.follow_redirects {
                self.current = Some(answer);
                return;
            }
            if answer.status != StatusCode::TEMPORARY_REDIRECT && answer.status != StatusCode::PERMANENT_REDIRECT {
                method = Method::GET;
                form = None;
            }
        }
        panic!("more than {MAX_REDIRECTS} redirects in a row, the last to `{url}`");
    }

    /// Sends one request through the application, with the cookies, and keeps the cookies of its answer: its status,
    /// headers and body. An `ajax` request has the `Bails-Ajax` header.
    async fn send(
        &mut self,
        method: &Method,
        url: &str,
        form: Option<Posted>,
        ajax: bool,
    ) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut request = self.request(method.clone(), url);
        if ajax {
            request = request.header(AJAX_HEADER, "1");
            if let Some(push::Connection::Socket(socket)) = &mut self.push {
                socket.read_now();
                if socket.open() {
                    request = request.header(SOCKET_HEADER, "1");
                }
            }
        }
        let body = match form {
            Some(form) => {
                request = request
                    .header(CONTENT_TYPE, form.content_type)
                    .header(ORIGIN, ORIGIN_URL);
                Body::from(form.bytes)
            }
            None => {
                // What a page that takes events without a session has the browser ask for says where it comes from (#1611),
                // its downloads too (#1652).
                let (path, query) = url.split_once('?').unwrap_or((url, ""));
                if path.ends_with(DOWNLOAD_PATH)
                    || form_urlencoded::parse(query.as_bytes()).any(|(name, value)| name == "s" && is_stateless(&value))
                {
                    request = request.header(REFERER, format!("{ORIGIN_URL}/"));
                }
                Body::empty()
            }
        };
        let request = request
            .body(body)
            .unwrap_or_else(|error| panic!("cannot send a request to `{url}`: {error}"));
        let (parts, body) = self.call(request).await;
        self.provided = parts.extensions.get::<ProvidedUrl>().map(|url| url.0.clone());
        let body = match body.collect().await {
            Ok(collected) => collected.to_bytes(),
            Err(never) => match never {},
        };
        self.sent_bytes = body.len();
        let body = decoded(&parts.headers, &body).unwrap_or_else(|| panic!("the answer to `{url}` does not decode"));
        (parts.status, parts.headers, body)
    }

    /// The bytes of the body of the last answer to a page's request or event, as the application sent it: compressed,
    /// when it compressed it for the `Accept-Encoding` the test [set](Self::set_header) (#768).
    pub fn sent_bytes(&self) -> usize {
        self.sent_bytes
    }

    /// A request to `url`, as the browser sends it: to the tester's host, with the headers the test set and the
    /// cookies.
    pub(crate) fn request(&self, method: Method, url: &str) -> http::request::Builder {
        let mut request = Request::builder().method(method).uri(url).header(HOST, HOST_NAME);
        for (name, value) in &self.headers {
            request = request.header(name, value);
        }
        if !self.cookies.is_empty() {
            let cookies: Vec<String> = self
                .cookies
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect();
            request = request.header(COOKIE, cookies.join("; "));
        }
        request
    }

    /// Sends `request` through the application, with the extensions the test puts into every request, and keeps the
    /// cookies of its answer: the answer's head and body.
    pub(crate) async fn call(&mut self, request: Request<Body>) -> (http::response::Parts, Body) {
        self.call_with(request).await
    }

    /// [`call`](Self::call), with a body of any type. For an application whose requests come
    /// [without its base path](App::base_path_stripped), it is the proxy that removes it too: it answers a request
    /// outside the base path with a `404` of its own.
    async fn call_with<B>(&mut self, mut request: Request<B>) -> (http::response::Parts, Body)
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<bails::BoxError>,
    {
        for extend in &self.extensions {
            extend(request.extensions_mut());
        }
        request.extensions_mut().insert(self.inspector.clone());
        if self.app.base_path_stripped() {
            match stripped(request.uri(), self.app.base_path().unwrap_or_default()) {
                Some(uri) => *request.uri_mut() = uri,
                None => {
                    let mut outside = Response::new(Body::empty());
                    *outside.status_mut() = StatusCode::NOT_FOUND;
                    return outside.into_parts();
                }
            }
        }
        let app = &mut self.app;
        let response = match poll_fn(|cx| <App as Service<Request<B>>>::poll_ready(app, cx)).await {
            Ok(()) => app.call(request).await,
            Err(never) => match never {},
        };
        let (parts, body) = match response {
            Ok(response) => response.into_parts(),
            Err(never) => match never {},
        };
        self.keep_cookies(&parts.headers);
        (parts, body)
    }

    /// Keeps the cookies the `Set-Cookie` headers of an answer's `headers` set.
    fn keep_cookies(&mut self, headers: &HeaderMap) {
        for cookie in headers.get_all(SET_COOKIE) {
            self.keep_cookie(cookie);
            self.set_cookies
                .push(String::from_utf8_lossy(cookie.as_bytes()).into_owned());
        }
    }

    /// Keeps the cookie a `Set-Cookie` header sets, or forgets it when the header removes it (`Max-Age=0`). The
    /// tester is one site, so the cookie's path, domain and flags do not matter.
    fn keep_cookie(&mut self, header: &HeaderValue) {
        let Ok(text) = header.to_str() else {
            return;
        };
        let mut parts = text.split(';');
        let Some((name, value)) = parts.next().and_then(|pair| pair.split_once('=')) else {
            return;
        };
        let (name, value) = (name.trim(), value.trim());
        let removed = parts.any(|attribute| {
            attribute.split_once('=').is_some_and(|(key, age)| {
                key.trim().eq_ignore_ascii_case("max-age") && age.trim().parse::<i64>().is_ok_and(|age| age <= 0)
            })
        });
        self.cookies.retain(|(n, _)| n != name);
        if !removed {
            self.cookies.push((name.to_owned(), value.to_owned()));
        }
    }
}

/// Whether `state` is the state token of a page that takes events without a session (#1611).
fn is_stateless(state: &str) -> bool {
    state.starts_with("stateless.")
}

/// `uri` as a proxy that removes `base` from its path passes it on (#330); `None` when it is not below `base`.
fn stripped(uri: &Uri, base: &str) -> Option<Uri> {
    let rest = uri.path_and_query()?.as_str().strip_prefix(base)?;
    match rest.as_bytes().first() {
        None => Some(Uri::from_static("/")),
        Some(b'/') => rest.parse().ok(),
        Some(b'?') => format!("/{rest}").parse().ok(),
        Some(_) => None,
    }
}

/// Whether `item` has a name of Bails' own `<meta>` elements, which no answer changes (#1606).
fn is_own_meta(item: &HeadItem) -> bool {
    item.name()
        .is_some_and(|name| name.to_ascii_lowercase().starts_with("bails-"))
}

/// The head item an element with a `data-bails-head` attribute is, as the page wrote it (#60, #182).
#[track_caller]
fn head_item(element: ElementRef<'_>) -> HeadItem {
    let value = element.value();
    let attr = |name: &str| value.attr(name).unwrap_or_default();
    let mut item = match value.name() {
        "script" if value.attr("type") == Some("module") => HeadItem::script(attr("src")),
        "script" if value.attr("src").is_none() => {
            data_item(attr("type"), attr(HEAD_ATTRIBUTE), element.text().collect())
        }
        "script" => HeadItem::script(attr("src")).classic(),
        "link" if attr("rel").eq_ignore_ascii_case("stylesheet") => {
            let style = HeadItem::style(attr("href"));
            match attr(HEAD_ATTRIBUTE).strip_prefix("style ") {
                Some(name) => style.named(name),
                None => style,
            }
        }
        "link" => match (LinkRel::parse(attr("rel")), Preload::parse(attr("as"))) {
            (Some(LinkRel::Preload), Some(what)) => HeadItem::preload(what, attr("href")),
            (Some(rel), _) => HeadItem::link(rel, attr("href")),
            (None, _) => panic!("the page has a <link rel={:?}> with {HEAD_ATTRIBUTE}", attr("rel")),
        },
        "meta" => match value.attr("property") {
            Some(property) => HeadItem::meta_property(property, attr("content")),
            None => HeadItem::meta(attr("name"), attr("content")),
        },
        other => panic!("the page has a <{other}> with {HEAD_ATTRIBUTE}: no head item"),
    };
    if value.attr("defer").is_some() {
        item = item.defer();
    }
    if value.attr("async").is_some() {
        item = item.asynchronous();
    }
    if let Some(media) = value.attr("media") {
        item = item.media(media);
    }
    if item.kind == HeadKind::Related {
        if let Some(language) = value.attr("hreflang") {
            item = item.hreflang(language);
        }
        if let Some(content_type) = value.attr("type") {
            item = item.content_type(content_type);
        }
        if let Some(title) = value.attr("title") {
            item = item.title(title);
        }
        if let Some(sizes) = value.attr("sizes") {
            item = item.sizes(sizes);
        }
    }
    if let Some(integrity) = value.attr("integrity") {
        item = item.integrity(integrity);
    }
    item = item.crossorigin(value.attr("crossorigin").and_then(CrossOrigin::parse));
    let in_body = element
        .ancestors()
        .filter_map(ElementRef::wrap)
        .any(|ancestor| ancestor.value().name() == "body");
    if in_body {
        item = item.at_body_end();
    }
    item
}

/// The data block of `data_type` with `key` and `text`.
#[track_caller]
fn data_item(data_type: &str, key: &str, text: String) -> HeadItem {
    let name = key.rsplit_once(' ').map(|(_, name)| name);
    let item = match data_type {
        "importmap" => serde_json::json!({ "kind": "importmap", "content": text }),
        "speculationrules" => serde_json::json!({ "kind": "speculationrules", "name": name, "content": text }),
        _ => serde_json::json!({ "kind": "json", "type": data_type, "name": name, "content": text }),
    };
    serde_json::from_value(item).expect("a data block is a head item")
}

/// The ids of the elements an Ajax answer updates.
fn updated(answer: &AjaxResponse) -> Vec<&str> {
    answer.updates.iter().map(|update| update.id.as_str()).collect()
}

/// Whether an answer with `headers` is a file the browser saves: `Content-Disposition: attachment`.
fn is_attachment(headers: &HeaderMap) -> bool {
    headers
        .get(CONTENT_DISPOSITION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("attachment"))
}

/// Fills a form on the current page and submits it, as a user does; [`Tester::form`] gives it.
///
/// It starts with the form's controls as the browser would send them: each named `<input>`, `<textarea>` and
/// `<select>` in the `<form>` that is not disabled, with the value the page shows, a check box only when it is
/// checked, a file input only with the files the test [attaches](Self::attach) to it. The fields are named by their
/// paths from the form, `name` for `form:name`, as the [`Form`](bails::Form) names them. A form inside another is a
/// `<div>` in the `<form>` around it (#142): it starts with that `<form>`'s controls, which the browser sends with its
/// own, and its own are named from the outermost form, `inner:note` for `form:inner:note`. Submitting sends the form's
/// `submit` event with those fields, and the chosen button's name and value, as the JavaScript client does; then the
/// tester follows the answer, and its page becomes the current one.
///
/// A submit with a file goes as `multipart/form-data` (#66), as the client sends it (`docs/ajax-protocol.md`): the
/// page's state and request tokens first, then the form's fields in their order, each file a part with its file name
/// and type in its input's place, then the button. A submit without files goes as `application/x-www-form-urlencoded`.
///
/// Without JavaScript ([`Tester::set_javascript`]) it posts the form as a browser does (#131): to its `action`, or the
/// button's `formaction`, which a button of a form inside another has (#142), with only the fields it holds, its
/// hidden tokens among them, and the button in its place among them. The form's
/// `enctype` says how (#124): `multipart/form-data` sends the files so, and a file input that holds none as a part
/// without a file name or bytes; any other sends the fields as `application/x-www-form-urlencoded`, each file input with
/// its files' names only, or an empty name when it holds none, and so loses the files.
///
/// It sends only what a browser could: a field it fills must be shown, enabled and of the right kind, and a choice
/// one of the options. A test that needs to send what no page offers builds its request itself.
pub struct FormTester<'t> {
    tester: &'t mut Tester,
    path: String,
    /// The URL the client posts the submit to, the form's `data-bails-on-submit`.
    url: String,
    /// The URL a browser without JavaScript posts the form to, its `action` (#131): the `<form>`'s around it, for a form
    /// inside another (#142).
    action: Option<String>,
    /// The URL the client sends the `input` of its fields to when it [validates](bails::Form::validating) them as the
    /// user types (#186), the form's `data-bails-on-input`.
    validating: Option<String>,
    controls: Vec<Control>,
    /// Whether the form's `enctype` is `multipart/form-data`, how a browser without JavaScript sends it (#124).
    multipart: bool,
}

/// A form control, as the browser sends it.
#[derive(Debug)]
struct Control {
    /// Its component's path, when it is one.
    path: Option<String>,
    /// The path of the component whose element holds it, its own when it is one: the file input an upload field
    /// writes in its element (#66) is the field's.
    within: Option<String>,
    name: String,
    kind: ControlKind,
    /// What it sends now, in order.
    values: Vec<String>,
    disabled: bool,
}

#[derive(Debug)]
enum ControlKind {
    /// A text field or a text area.
    Text,
    /// A check box or a radio button, which sends `value` when it is checked.
    Check { value: String, radio: bool },
    /// A drop-down choice, with the values of the options the user can choose, those of the disabled ones (#335), which
    /// the browser shows chosen but never sends, and whether several can be chosen.
    Select {
        options: Vec<String>,
        disabled: Vec<String>,
        multiple: bool,
    },
    /// A file input, with the files attached to it, and whether it holds several.
    File { files: Vec<Attached>, multiple: bool },
    /// A button that submits the form, which sends `value` when it does, to its `formaction` without JavaScript, when
    /// it has one, as a button of a form inside another does (#142); one that posts the page whole (#471) is sent so
    /// with JavaScript too. A `default` one is the hidden button Enter presses (#947).
    Button {
        value: String,
        action: Option<String>,
        whole: bool,
        default: bool,
    },
}

/// A file attached to a file input.
#[derive(Clone)]
struct Attached {
    name: String,
    content_type: String,
    bytes: Bytes,
}

impl Attached {
    /// What a file input that holds no file sends without JavaScript: a file without a name, type or bytes (#131).
    fn none() -> Self {
        Self {
            name: String::new(),
            content_type: "application/octet-stream".to_owned(),
            bytes: Bytes::new(),
        }
    }
}

impl fmt::Debug for Attached {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Attached")
            .field("name", &self.name)
            .field("content_type", &self.content_type)
            .field("length", &self.bytes.len())
            .finish()
    }
}

/// A field a form sends: a control's name with its value, or with a file.
enum Entry {
    Text(String, String),
    File(String, Attached),
}

impl Control {
    /// The control `element` is; `None` when it is none the browser sends with a form, or it has no name.
    fn of(element: ElementRef<'_>) -> Option<Self> {
        let attr = |name: &str| element.value().attr(name);
        let name = attr("name")?.to_owned();
        let is_default = element.value().classes().any(|class| class == DEFAULT_BUTTON_CLASS);
        let (kind, values) = match element.value().name() {
            "input" => match attr("type").unwrap_or("text").to_ascii_lowercase().as_str() {
                kind @ ("checkbox" | "radio") => {
                    let value = attr("value").unwrap_or("on").to_owned();
                    let values = attr("checked").map(|_| value.clone()).into_iter().collect();
                    let radio = kind == "radio";
                    (ControlKind::Check { value, radio }, values)
                }
                "submit" | "image" => (
                    ControlKind::Button {
                        value: attr("value").unwrap_or_default().to_owned(),
                        action: attr("formaction").map(str::to_owned),
                        whole: attr(PAGE_SUBMIT_ATTRIBUTE).is_some(),
                        default: is_default,
                    },
                    Vec::new(),
                ),
                "file" => (
                    ControlKind::File {
                        files: Vec::new(),
                        multiple: attr("multiple").is_some(),
                    },
                    Vec::new(),
                ),
                "button" | "reset" => return None,
                _ => (ControlKind::Text, vec![attr("value").unwrap_or_default().to_owned()]),
            },
            "textarea" => (ControlKind::Text, vec![element.text().collect()]),
            "select" => {
                let options: Vec<(String, bool, bool)> = element
                    .descendants()
                    .filter_map(ElementRef::wrap)
                    .filter(|option| option.value().name() == "option")
                    .map(|option| {
                        let value = option.value().attr("value").map_or_else(
                            || {
                                option
                                    .text()
                                    .collect::<String>()
                                    .split_whitespace()
                                    .collect::<Vec<_>>()
                                    .join(" ")
                            },
                            str::to_owned,
                        );
                        (
                            value,
                            option.value().attr("selected").is_some(),
                            option.value().attr("disabled").is_some(),
                        )
                    })
                    .collect();
                let mut values: Vec<String> = options
                    .iter()
                    .filter(|(_, selected, _)| *selected)
                    .map(|(value, ..)| value.clone())
                    .collect();
                if attr("multiple").is_none() {
                    values.truncate(1);
                    // A list box, of several rows, chooses none by itself.
                    let rows = attr("size").and_then(|size| size.trim().parse::<u32>().ok());
                    if values.is_empty() && rows.is_none_or(|rows| rows <= 1) {
                        let first = options.iter().find(|(_, _, disabled)| !disabled);
                        values.extend(first.map(|(value, ..)| value.clone()));
                    }
                }
                let (disabled, options): (Vec<_>, Vec<_>) = options.into_iter().partition(|(_, _, disabled)| *disabled);
                let values_of =
                    |options: Vec<(String, bool, bool)>| options.into_iter().map(|(value, ..)| value).collect();
                let kind = ControlKind::Select {
                    options: values_of(options),
                    disabled: values_of(disabled),
                    multiple: attr("multiple").is_some(),
                };
                (kind, values)
            }
            "button" => match attr("type").unwrap_or("submit").to_ascii_lowercase().as_str() {
                "submit" => (
                    ControlKind::Button {
                        value: attr("value").unwrap_or_default().to_owned(),
                        action: attr("formaction").map(str::to_owned),
                        whole: attr(PAGE_SUBMIT_ATTRIBUTE).is_some(),
                        default: is_default,
                    },
                    Vec::new(),
                ),
                _ => return None,
            },
            _ => return None,
        };
        let within = std::iter::once(element)
            .chain(element.ancestors().filter_map(ElementRef::wrap))
            .find_map(|holder| holder.value().attr(PATH_ATTRIBUTE))
            .map(str::to_owned);
        Some(Self {
            path: attr(PATH_ATTRIBUTE).map(str::to_owned),
            within,
            name,
            kind,
            values,
            disabled: attr("disabled").is_some(),
        })
    }
}

impl fmt::Debug for FormTester<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FormTester")
            .field("path", &self.path)
            .field("url", &self.url)
            .field("action", &self.action)
            .field("controls", &self.controls)
            .field("multipart", &self.multipart)
            .finish_non_exhaustive()
    }
}

impl<'t> FormTester<'t> {
    /// Types `value` into the text field or text area at `field`, a path from the form: `name`, `address:street`.
    ///
    /// # Panics
    ///
    /// When the form has no such field, it is disabled, or it is no text field or text area.
    #[track_caller]
    pub fn fill(mut self, field: &(impl NamedRef + ?Sized), value: &str) -> Self {
        let field = &self.field(field);
        let control = self.control(field, "fill");
        match control.kind {
            ControlKind::Text => control.values = vec![value.to_owned()],
            _ => self.fail(format_args!("cannot fill `{field}`: it is no text field or text area")),
        }
        self
    }

    /// Checks the check box or the radio button (#946) at `field`, a path from the form, or unchecks it.
    ///
    /// # Panics
    ///
    /// When the form has no such field, it is disabled, or it is no check box.
    #[track_caller]
    pub fn check(mut self, field: &(impl NamedRef + ?Sized), checked: bool) -> Self {
        let field = &self.field(field);
        let control = self.control(field, "check");
        let mut chosen = None;
        match &control.kind {
            ControlKind::Check { value, radio } => {
                control.values = checked.then(|| value.clone()).into_iter().collect();
                if *radio && checked {
                    chosen = Some((control.name.clone(), control.path.clone()));
                }
            }
            _ => self.fail(format_args!("cannot check `{field}`: it is no check box")),
        }
        // The browser keeps one radio button of a name checked (#946).
        if let Some((name, path)) = chosen {
            for other in &mut self.controls {
                if matches!(other.kind, ControlKind::Check { radio: true, .. })
                    && other.name == name
                    && other.path != path
                {
                    other.values.clear();
                }
            }
        }
        self
    }

    /// Chooses the option of value `value` in the drop-down choice at `field`, a path from the form; or the radio
    /// button, or the check box, of that value, and no other, in the group of a [`RadioChoice`](bails::RadioChoice)
    /// or a [`CheckBoxMultipleChoice`](bails::CheckBoxMultipleChoice) at `field` (#211).
    ///
    /// # Panics
    ///
    /// When the form has no such field, it is disabled, it is no drop-down choice or group, or it has no such option, or
    /// only a disabled one.
    #[track_caller]
    pub fn select(mut self, field: &(impl NamedRef + ?Sized), value: &str) -> Self {
        let field = &self.field(field);
        if self.choose_in_group(field, &[value], true) {
            return self;
        }
        let control = self.control(field, "select");
        match &control.kind {
            ControlKind::Select { options, .. } if options.iter().any(|option| option == value) => {
                control.values = vec![value.to_owned()];
            }
            ControlKind::Select { options, .. } => {
                let options = options.clone();
                self.fail(format_args!(
                    "cannot choose {value:?} in `{field}`: its options are {options:?}"
                ))
            }
            _ => self.fail(format_args!("cannot choose in `{field}`: it is no drop-down choice")),
        }
        self
    }

    /// Chooses the options of values `values` in the drop-down choice of several choices, a `<select multiple>`, at
    /// `field`, a path from the form, and no others: none when `values` is empty. In the group of check boxes of a
    /// [`CheckBoxMultipleChoice`](bails::CheckBoxMultipleChoice) at `field`, checks those of `values` and unchecks the
    /// others (#211).
    ///
    /// # Panics
    ///
    /// When the form has no such field, it is disabled, it is no `<select multiple>` or group of check boxes, or it
    /// lacks one of the options.
    #[track_caller]
    pub fn select_many(mut self, field: &(impl NamedRef + ?Sized), values: &[&str]) -> Self {
        let field = &self.field(field);
        if self.choose_in_group(field, values, false) {
            return self;
        }
        let control = self.control(field, "select");
        match &control.kind {
            ControlKind::Select {
                options,
                multiple: true,
                ..
            } => {
                if let Some(missing) = values
                    .iter()
                    .find(|value| !options.iter().any(|option| option == *value))
                {
                    let options = options.clone();
                    self.fail(format_args!(
                        "cannot choose {missing:?} in `{field}`: its options are {options:?}"
                    ))
                }
                control.values = values.iter().map(|value| (*value).to_owned()).collect();
            }
            _ => self.fail(format_args!(
                "cannot choose several options in `{field}`: it is no drop-down choice of several choices"
            )),
        }
        self
    }

    /// Attaches the file `file_name` of type `content_type`, `image/png`, with `bytes`, to the file input at `field`, a
    /// path from the form, as a user who chooses it does (#111): the component's own `<input type="file">`, or the one
    /// in its element, as an upload field writes it. A file input of several files, `<input type="file" multiple>`,
    /// takes each file attached to it, in order. An empty type is sent as `application/octet-stream`, as browsers do
    /// for a file of a type they do not know. The input's `accept` is not checked: a user can choose any file.
    ///
    /// The form's submit then goes as `multipart/form-data`, each file in its input's place; without JavaScript, as the
    /// form's `enctype` says (#124).
    ///
    /// # Panics
    ///
    /// When the form has no such file input, it is disabled, it holds a file already and takes only one,
    /// `file_name` is empty, as a chosen file has a name, or `content_type` holds a control character.
    #[track_caller]
    pub fn attach(
        mut self,
        field: &(impl NamedRef + ?Sized),
        file_name: &str,
        content_type: &str,
        bytes: impl AsRef<[u8]>,
    ) -> Self {
        let field = &self.field(field);
        if file_name.is_empty() {
            self.fail(format_args!("cannot attach a file without a name to `{field}`"));
        }
        if content_type.chars().any(char::is_control) {
            self.fail(format_args!(
                "cannot attach `{file_name}` to `{field}`: its type {content_type:?} holds a control character"
            ));
        }
        let path = format!("{}:{field}", self.path);
        let Some(at) = self.controls.iter().position(|control| {
            matches!(control.kind, ControlKind::File { .. }) && control.within.as_deref() == Some(path.as_str())
        }) else {
            self.fail(format_args!(
                "cannot attach a file to `{field}`: the form `{}` has no file input at `{path}`, nor in its element",
                self.path
            ))
        };
        if self.controls[at].disabled {
            self.fail(format_args!("cannot attach a file to `{field}`: it is disabled"));
        }
        let ControlKind::File { files, multiple } = &mut self.controls[at].kind else {
            unreachable!("the control found is a file input")
        };
        if !*multiple && !files.is_empty() {
            self.fail(format_args!(
                "cannot attach a second file to `{field}`: it holds one, as it is no <input type=\"file\" multiple>"
            ));
        }
        let content_type = if content_type.is_empty() {
            "application/octet-stream"
        } else {
            content_type
        };
        files.push(Attached {
            name: file_name.to_owned(),
            content_type: content_type.to_owned(),
            bytes: Bytes::copy_from_slice(bytes.as_ref()),
        });
        self
    }

    /// Submits the form with its [default button](bails::Form::default_button), as Enter in a field does (#947); else
    /// without a button, as the browser does when the user presses Enter in a form without one: only the form's own
    /// handler runs. Without JavaScript, a form inside another is no `<form>` (#142): the browser
    /// posts the `<form>` around it, to that form's `action`, which processes it.
    #[track_caller]
    pub fn submit(self) -> impl Future<Output = &'t mut Tester> {
        let default = self.controls.iter().position(|control| {
            matches!(control.kind, ControlKind::Button { default: true, .. })
                && control.within.as_deref() == Some(self.path.as_str())
        });
        self.press(default)
    }

    /// Submits the form with the button at `button`, a path from the form, as a click on it does.
    ///
    /// # Panics
    ///
    /// When the form has no such button, or it is disabled.
    #[track_caller]
    pub fn submit_with(mut self, button: &(impl NamedRef + ?Sized)) -> impl Future<Output = &'t mut Tester> {
        let button = &self.field(button);
        let control = self.control(button, "submit with");
        if !matches!(control.kind, ControlKind::Button { .. }) {
            self.fail(format_args!("cannot submit with `{button}`: it is no button"));
        }
        let path = format!("{}:{button}", self.path);
        let at = self
            .controls
            .iter()
            .position(|control| control.path.as_deref() == Some(path.as_str()));
        self.press(at)
    }

    /// Submits the form with the button at `button`, a path from the page's root, which is outside the form and
    /// [submits](bails::Button::submits) it (#1153), as a click on it does.
    ///
    /// # Panics
    ///
    /// When the page has no such button, it is disabled, or it submits another form.
    #[track_caller]
    pub fn submit_from(mut self, button: &(impl NamedRef + ?Sized)) -> impl Future<Output = &'t mut Tester> {
        let button = &self.tester.named(button);
        let control = {
            let document = Html::parse_document(self.tester.html());
            let at = |path: &str| {
                document
                    .tree
                    .nodes()
                    .filter_map(ElementRef::wrap)
                    .find(|element| element.value().attr(PATH_ATTRIBUTE) == Some(path))
            };
            let form = at(&self.path).and_then(|form| {
                std::iter::once(form)
                    .chain(form.ancestors().filter_map(ElementRef::wrap))
                    .find(|element| element.value().name() == "form")
            });
            let id = form.and_then(|form| form.value().attr("id"));
            at(button)
                .filter(|button| id.is_some() && button.value().attr("form") == id)
                .and_then(Control::of)
        };
        match control {
            Some(control) if matches!(control.kind, ControlKind::Button { .. }) => {
                if control.disabled {
                    self.fail(format_args!("cannot submit from `{button}`: it is disabled"));
                }
                self.controls.push(control);
            }
            _ => self.fail(format_args!(
                "cannot submit from `{button}`: it is no button that submits the form `{}`",
                self.path
            )),
        }
        let at = self.controls.len() - 1;
        self.press(Some(at))
    }

    /// Submits the form as `event` of the component at `path`, from the page's root, which
    /// [submits](bails::ComponentExt::submit_on) it (#1154), does by Ajax.
    ///
    /// # Panics
    ///
    /// When the page has no such component, or its `event` submits another form.
    #[track_caller]
    pub fn submit_by(self, path: &(impl NamedRef + ?Sized), event: &str) -> impl Future<Output = &'t mut Tester> {
        let path = &self.tester.named(path);
        match self.tester.try_event_url(path, event) {
            Ok(url) if url == self.url => {}
            Ok(_) => self.fail(format_args!("`{event}` of `{path}` submits another form")),
            Err(why) => self.fail(format_args!("cannot send `{event}` to `{path}`: {why}")),
        }
        let mut fields = self.fields(None);
        fields.push(Entry::Text(format!("~{path}"), event.to_owned()));
        self.send(fields, None)
    }

    /// Submits the form with the button at `at` among the controls, or with none.
    #[track_caller]
    fn press(self, at: Option<usize>) -> impl Future<Output = &'t mut Tester> {
        let (action, whole) = at.map_or((None, false), |at| match &self.controls[at].kind {
            ControlKind::Button { action, whole, .. } => (action.clone(), *whole),
            _ => (None, false),
        });
        // A button that posts the page whole (#471): the browser posts it, as without JavaScript.
        let javascript = self.tester.javascript;
        if whole {
            self.tester.javascript = false;
        }
        let fields = self.fields(at);
        let tester = self.send(fields, action);
        async move {
            let tester = tester.await;
            tester.javascript = javascript;
            tester
        }
    }

    /// The fields the form sends, its files in their inputs' places, and the name and value of the button at `button`,
    /// among the controls: as the JavaScript client sends them, after the others, without the hidden inputs of the
    /// page's tokens, which the client sends from the page's meta elements, and without the file inputs that hold no
    /// file; as a browser without it sends them, all in the order of the form (#131).
    fn fields(&self, button: Option<usize>) -> Vec<Entry> {
        let javascript = self.tester.javascript;
        let mut fields: Vec<Entry> = Vec::new();
        let mut pressed = None;
        for (at, control) in self
            .controls
            .iter()
            .enumerate()
            .filter(|(_, control)| !control.disabled)
        {
            match &control.kind {
                ControlKind::Button { value, .. } if Some(at) == button => {
                    let entry = Entry::Text(control.name.clone(), value.clone());
                    if javascript {
                        pressed = Some(entry);
                    } else {
                        fields.push(entry);
                    }
                }
                ControlKind::Button { .. } => {}
                ControlKind::File { files, .. } if files.is_empty() && !javascript => {
                    fields.push(Entry::File(control.name.clone(), Attached::none()));
                }
                ControlKind::File { files, .. } => {
                    fields.extend(files.iter().map(|file| Entry::File(control.name.clone(), file.clone())))
                }
                _ if javascript && [STATE_FIELD, TOKEN_FIELD].contains(&control.name.as_str()) => {}
                kind => fields.extend(
                    control
                        .values
                        .iter()
                        .filter(
                            |value| !matches!(kind, ControlKind::Select { disabled, .. } if disabled.contains(value)),
                        )
                        .map(|value| Entry::Text(control.name.clone(), value.clone())),
                ),
            }
        }
        fields.extend(pressed);
        fields
    }

    /// Sends the form's `submit` with `fields`: as the JavaScript client does, to the form's `data-bails-on-submit`
    /// with the page's tokens first, as `multipart/form-data` when they hold a file; or as a browser without it does,
    /// to the button's `formaction`, else the form's `action`, with only its own fields, as its `enctype` says, where a
    /// file is only its name unless the form says `multipart/form-data` (#131).
    #[track_caller]
    fn send(self, fields: Vec<Entry>, formaction: Option<String>) -> impl Future<Output = &'t mut Tester> {
        let javascript = self.tester.javascript;
        let mut all: Vec<Entry> = if javascript {
            match self.tester.tokens() {
                Ok(tokens) => tokens
                    .into_iter()
                    .map(|(name, value)| Entry::Text(name, value))
                    .collect(),
                Err(why) => self.fail(format_args!("cannot submit the form `{}`: {why}", self.path)),
            }
        } else {
            Vec::new()
        };
        all.extend(fields);
        let url = if javascript {
            self.url.clone()
        } else {
            match formaction.as_ref().or(self.action.as_ref()) {
                Some(action) => resolve(&self.tester.current().url, action),
                None => self.fail(format_args!(
                    "cannot submit the form `{}` without JavaScript: it has no action",
                    self.path
                )),
            }
        };
        let multipart = if javascript {
            all.iter().any(|entry| matches!(entry, Entry::File(..)))
        } else {
            self.multipart
        };
        let body = if multipart {
            Posted::multipart(&all)
        } else {
            let pairs: Vec<(String, String)> = all
                .into_iter()
                .map(|entry| match entry {
                    Entry::Text(name, value) => (name, value),
                    // A form posted as a urlencoded one sends a file's name in its place, as browsers do.
                    Entry::File(name, file) => (name, file.name),
                })
                .collect();
            Posted::form(&pairs)
        };
        let FormTester { tester, .. } = self;
        async move {
            tester.post_event(url, body).await;
            tester
        }
    }

    /// Checks the boxes of `values`, and unchecks the others, in the group at `field`, from the form: the radio buttons
    /// or the check boxes a [`RadioChoice`](bails::RadioChoice) or a
    /// [`CheckBoxMultipleChoice`](bails::CheckBoxMultipleChoice) writes in its element, which are no components (#211), or those inside a [`RadioGroup`](bails::RadioGroup) or a
    /// [`CheckGroup`](bails::CheckGroup), each of the value of its path from the group (#946).
    /// `false` when there is no such group; `one` asks for one box, as radio buttons take.
    #[track_caller]
    fn choose_in_group(&mut self, field: &str, values: &[&str], one: bool) -> bool {
        let path = format!("{}:{field}", self.path);
        let boxes: Vec<usize> = self
            .controls
            .iter()
            .enumerate()
            .filter(|(_, control)| {
                let ControlKind::Check { value, .. } = &control.kind else {
                    return false;
                };
                match control.path.as_deref() {
                    None => control.within.as_deref() == Some(path.as_str()),
                    // An input of a group placed freely sends its path from the group (#946).
                    Some(own) => own
                        .strip_prefix(path.as_str())
                        .and_then(|rest| rest.strip_prefix(':'))
                        .is_some_and(|rest| rest == value),
                }
            })
            .map(|(at, _)| at)
            .collect();
        if boxes.is_empty() {
            return false;
        }
        let radio = boxes
            .iter()
            .any(|&at| matches!(self.controls[at].kind, ControlKind::Check { radio: true, .. }));
        if radio && !one {
            self.fail(format_args!(
                "cannot choose several options in `{field}`: its radio buttons take one"
            ));
        }
        if boxes.iter().all(|&at| self.controls[at].disabled) {
            self.fail(format_args!("cannot choose in `{field}`: it is disabled"));
        }
        // A disabled box (#335) stays as it is: the user changes the others.
        let boxes: Vec<usize> = boxes.into_iter().filter(|&at| !self.controls[at].disabled).collect();
        let offered: Vec<String> = boxes
            .iter()
            .filter_map(|&at| match &self.controls[at].kind {
                ControlKind::Check { value, .. } => Some(value.clone()),
                _ => None,
            })
            .collect();
        if let Some(missing) = values.iter().find(|value| !offered.iter().any(|own| own == *value)) {
            self.fail(format_args!(
                "cannot choose {missing:?} in `{field}`: its options are {offered:?}"
            ));
        }
        for at in boxes {
            let control = &mut self.controls[at];
            let ControlKind::Check { value, .. } = &control.kind else {
                unreachable!("the group holds boxes alone")
            };
            control.values = values
                .iter()
                .any(|chosen| chosen == value)
                .then(|| value.clone())
                .into_iter()
                .collect();
        }
        true
    }

    /// Sends the form's `input` as the JavaScript client does for a form that [validates](bails::Form::validating) its
    /// input as the user types (#186): to the form's `data-bails-on-input`, with the page's tokens and every field of
    /// the form as it is filled now, but its files. The form checks them without taking them; the tester follows the
    /// answer, as for any other event.
    ///
    /// # Panics
    ///
    /// When the form does not validate as the user types, or without JavaScript, which sends nothing then.
    #[track_caller]
    pub fn validate(self) -> impl Future<Output = &'t mut Tester> {
        let Some(url) = self.validating.clone() else {
            self.fail(format_args!(
                "cannot validate the form `{}`: it does not validate as the user types, so its element has no \
                 data-bails-on-input",
                self.path
            ))
        };
        if !self.tester.javascript {
            self.fail(format_args!(
                "cannot validate the form `{}` without JavaScript: only the client sends its input",
                self.path
            ));
        }
        let mut sent = match self.tester.tokens() {
            Ok(tokens) => tokens,
            Err(why) => self.fail(format_args!("cannot validate the form `{}`: {why}", self.path)),
        };
        sent.extend(self.fields(None).into_iter().filter_map(|entry| match entry {
            Entry::Text(name, value) => Some((name, value)),
            Entry::File(..) => None,
        }));
        let FormTester { tester, .. } = self;
        async move {
            tester.post_event(url, Posted::form(&sent)).await;
            tester
        }
    }

    /// The path from the form that `field` names: its own, or that of the component in the form that carries the
    /// handle (#1376).
    #[track_caller]
    fn field(&self, field: &(impl NamedRef + ?Sized)) -> String {
        let handle = match field.to_address() {
            Address::Path(path) => return path,
            Address::Handle(handle) => handle,
        };
        let mut fields: Vec<String> = self
            .tester
            .carriers(handle)
            .iter()
            .filter_map(|path| path.strip_prefix(self.path.as_str())?.strip_prefix(':'))
            .map(str::to_owned)
            .collect();
        match fields.pop() {
            Some(field) if fields.is_empty() => field,
            Some(field) => {
                fields.push(field);
                self.fail(format_args!(
                    "{} components in the form `{}` carry {handle:?}, at {fields:?}: name one by its path",
                    fields.len(),
                    self.path
                ))
            }
            None => self.fail(format_args!(
                "the form `{}` shows no component that carries {handle:?}",
                self.path
            )),
        }
    }

    /// The enabled control of the component at `field`, from the form.
    #[track_caller]
    fn control(&mut self, field: &str, what: &str) -> &mut Control {
        let path = format!("{}:{field}", self.path);
        let Some(at) = self
            .controls
            .iter()
            .position(|control| control.path.as_deref() == Some(path.as_str()))
        else {
            self.fail(format_args!(
                "cannot {what} `{field}`: the form `{}` has no form control at `{path}`{}",
                self.path,
                self.tester.components_told()
            ))
        };
        if self.controls[at].disabled {
            self.fail(format_args!("cannot {what} `{field}`: it is disabled"));
        }
        &mut self.controls[at]
    }

    #[track_caller]
    fn fail(&self, message: fmt::Arguments<'_>) -> ! {
        self.tester.fail(message)
    }
}

/// The body of a request, with its `Content-Type`.
#[derive(Clone)]
struct Posted {
    content_type: String,
    bytes: Bytes,
}

impl Posted {
    /// `fields` as `application/x-www-form-urlencoded`.
    fn form(fields: &[(String, String)]) -> Self {
        let form = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(fields)
            .finish();
        Self {
            content_type: "application/x-www-form-urlencoded".to_owned(),
            bytes: Bytes::from(form),
        }
    }

    /// `fields` as `multipart/form-data`, as a browser writes it: each a part with its name, a file's with its file
    /// name and type too, and in the names `"`, CR and LF as `%22`, `%0D` and `%0A`. The boundary is one that no field
    /// holds.
    fn multipart(fields: &[Entry]) -> Self {
        let holds = |boundary: &str| {
            fields.iter().any(|entry| {
                let (name, content): (&str, &[u8]) = match entry {
                    Entry::Text(name, value) => (name, value.as_bytes()),
                    Entry::File(name, file) => (name, &file.bytes),
                };
                [name.as_bytes(), content]
                    .iter()
                    .any(|text| text.windows(boundary.len()).any(|window| window == boundary.as_bytes()))
            })
        };
        let boundary = (0u32..)
            .map(|n| format!("----BailsTesterBoundary{n:08x}"))
            .find(|boundary| !holds(boundary))
            .expect("a boundary that no field holds");
        let mut body = Vec::new();
        for entry in fields {
            body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
            match entry {
                Entry::Text(name, value) => {
                    body.extend_from_slice(
                        format!("Content-Disposition: form-data; name=\"{}\"\r\n\r\n", part_name(name)).as_bytes(),
                    );
                    body.extend_from_slice(value.as_bytes());
                }
                Entry::File(name, file) => {
                    body.extend_from_slice(
                        format!(
                            "Content-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
                            part_name(name),
                            part_name(&file.name),
                            file.content_type
                        )
                        .as_bytes(),
                    );
                    body.extend_from_slice(&file.bytes);
                }
            }
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
        Self {
            content_type: format!("multipart/form-data; boundary={boundary}"),
            bytes: Bytes::from(body),
        }
    }
}

/// A name in a part's `Content-Disposition`, as browsers write it: `"`, CR and LF as `%22`, `%0D` and `%0A`.
fn part_name(name: &str) -> String {
    name.replace('"', "%22").replace('\r', "%0D").replace('\n', "%0A")
}

/// What a value of Bails' own query parameters percent-encodes, as the application writes them.
const QUERY_VALUE: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'&')
    .add(b'+')
    .add(b'<')
    .add(b'=')
    .add(b'>')
    .add(b'`');

/// The URL of a link with a key, `href`, at the page's version `state`, as the client keeps it (#131); `None` when it
/// is no such URL: its event has no key, or it has no `s`.
fn with_state(href: &str, state: &str) -> Option<String> {
    let query_at = href.find('?')?;
    let end = href.find('#').unwrap_or(href.len());
    let query = &href[query_at + 1..end];
    let pairs: Vec<&str> = query.split('&').collect();
    let keyed = pairs.iter().any(|pair| {
        pair.strip_prefix("e=")
            .is_some_and(|event| event.contains(LINK_KEY_SEPARATOR))
    });
    let at = pairs.iter().position(|pair| pair.starts_with("s="))?;
    if !keyed {
        return None;
    }
    let mut pairs: Vec<String> = pairs.into_iter().map(str::to_owned).collect();
    pairs[at] = format!("s={}", utf8_percent_encode(state, QUERY_VALUE));
    Some(format!("{}?{}{}", &href[..query_at], pairs.join("&"), &href[end..]))
}

/// Where a browser without JavaScript goes from the page `html` at once (#999): the URL of the `<meta
/// http-equiv="refresh">` in a `<noscript>` of its head, which Bails writes when the page's links leave its state out.
fn noscript_refresh(html: &str) -> Option<String> {
    let (_, rest) = html.split_once("<noscript><meta http-equiv=\"refresh\" content=\"0;url=")?;
    rest.split_once('"').map(|(url, _)| markup::unescape(url))
}

/// Where in `html` an element goes that an update puts at `place` (#409): before the element `before` inside the
/// element `into`, or before the end tag of `into`; `None` when the page has no element `into`.
fn placed(html: &str, place: &bails::ajax::Place) -> Option<usize> {
    let into = markup::element(html, &place.into)?;
    if let Some(before) = place.before.as_deref().and_then(|before| markup::element(html, before))
        && before.start > into.start
        && before.end <= into.end
    {
        return Some(before.start);
    }
    html[..into.end].rfind("</").filter(|end| *end > into.start)
}

/// Where a redirect from `from` to `location` goes: a path with its query. The tester follows only the
/// application's own URLs.
/// Whether a redirect to `location` leaves the application for another site (#372): a URL written whole, `https://…` or
/// `http://…`, of another host than the tester's.
fn leaves(location: &str) -> bool {
    ["https://", "http://"].iter().any(|scheme| {
        location.strip_prefix(scheme).is_some_and(|rest| {
            let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
            host != HOST_NAME
        })
    })
}

/// `url` without its fragment.
fn without_fragment(url: &str) -> &str {
    url.split('#').next().unwrap_or_default()
}

fn resolve(from: &str, location: &str) -> String {
    if location.len() > 1 && location.starts_with('#') {
        return format!("{}{location}", without_fragment(from));
    }
    if location.starts_with('/') && !location.starts_with("//") {
        return location.to_owned();
    }
    if location.starts_with('?') {
        let path = from.split(['?', '#']).next().unwrap_or_default();
        return format!("{path}{location}");
    }
    for scheme in ["http://", "https://"] {
        if let Some(rest) = location.strip_prefix(scheme)
            && let Some(path) = rest.strip_prefix(HOST_NAME)
            && (path.is_empty() || path.starts_with('/') || path.starts_with('?'))
        {
            return if path.starts_with('/') {
                path.to_owned()
            } else {
                format!("/{path}")
            };
        }
    }
    panic!("the application sends the browser from `{from}` to `{location}`: the tester follows only its own URLs")
}

/// A request to a resource being made (#178), which [`Tester::post_resource`] and [`Tester::post_component_resource`]
/// start: a `POST` from the page's own site with the session's request token in the `Bails-Token` header, and no body,
/// until its methods say otherwise.
///
/// ```
/// # use bails::{Answer, Resource, ResourceBody, ResourceContext, Result};
/// # use bytes::Bytes;
/// # struct Uploads;
/// # impl Resource for Uploads {
/// #     type Params = ();
/// #     const METHODS: &'static [http::Method] = &[http::Method::POST];
/// #     const BODY: ResourceBody = ResourceBody::streamed().limit(1 << 30);
/// #     async fn respond(_: (), cx: &ResourceContext<'_>) -> Result<Answer> {
/// #         let mut body = cx.body_stream()?;
/// #         while body.chunk().await?.is_some() {}
/// #         Ok(Answer::text(body.read().to_string()))
/// #     }
/// # }
/// # async fn test(tester: &mut bails_test::Tester) {
/// // A body of 64 MiB, made piece by piece as the application asks for it.
/// let pieces = (0..1024).map(|_| Bytes::from(vec![7u8; 64 * 1024]));
/// let answer = tester
///     .post_resource::<Uploads>(())
///     .pieces("application/octet-stream", pieces)
///     .send()
///     .await;
/// assert_eq!(answer.text(), (64 * 1024 * 1024).to_string());
/// # }
/// ```
#[must_use = "a request does nothing until it is sent"]
pub struct ResourcePost<'t> {
    tester: &'t mut Tester,
    method: Method,
    url: String,
    token: Option<String>,
    headers: Vec<(HeaderName, HeaderValue)>,
    body: Sending,
    /// The fields and files of a `multipart/form-data` body.
    parts: Vec<Entry>,
}

/// The body a [`ResourcePost`] sends.
enum Sending {
    Nothing,
    Whole(Bytes),
    Pieces {
        pieces: Box<dyn Iterator<Item = Bytes> + Send>,
        breaks: bool,
    },
}

impl<'t> ResourcePost<'t> {
    fn new(tester: &'t mut Tester, url: String, token: Option<String>) -> Self {
        Self {
            tester,
            method: Method::POST,
            url,
            token,
            headers: Vec::new(),
            body: Sending::Nothing,
            parts: Vec::new(),
        }
    }

    /// The same request with the field `name` of `value` in a `multipart/form-data` body, after the fields and files
    /// given before, as a browser's form sends it (#178). The body has its `Content-Length`.
    pub fn field(mut self, name: &str, value: &str) -> Self {
        self.parts.push(Entry::Text(name.to_owned(), value.to_owned()));
        self
    }

    /// The same request with a file of the field `name` in a `multipart/form-data` body, after the fields and files
    /// given before, as a browser sends it: named `file_name`, of `content_type`, with `bytes` (#178).
    pub fn attach(mut self, name: &str, file_name: &str, content_type: &str, bytes: impl AsRef<[u8]>) -> Self {
        let file = Attached {
            name: file_name.to_owned(),
            content_type: content_type.to_owned(),
            bytes: Bytes::copy_from_slice(bytes.as_ref()),
        };
        self.parts.push(Entry::File(name.to_owned(), file));
        self
    }

    /// The same request with `method`, such as `PUT`, in place of `POST`.
    pub fn method(mut self, method: Method) -> Self {
        self.method = method;
        self
    }

    /// The same request with the header `name` set to `value` too, such as `Content-Encoding`, after the ones it sets
    /// itself.
    ///
    /// # Panics
    ///
    /// When `value` cannot be a header's value.
    #[track_caller]
    pub fn header(mut self, name: HeaderName, value: &str) -> Self {
        let value = HeaderValue::from_str(value).unwrap_or_else(|_| panic!("`{value}` cannot be a header's value"));
        self.headers.push((name, value));
        self
    }

    /// The same request with `token` as its request token, in place of the session's, as a forged request has.
    pub fn token(mut self, token: &str) -> Self {
        self.token = Some(token.to_owned());
        self
    }

    /// The same request without a request token, as one from another site has.
    pub fn without_token(mut self) -> Self {
        self.token = None;
        self
    }

    /// The same request with `bytes` as its body, of `content_type`, and its `Content-Length`, as a browser sends it.
    pub fn body(mut self, content_type: &str, bytes: impl Into<Bytes>) -> Self {
        let bytes = bytes.into();
        self = self
            .header(CONTENT_TYPE, content_type)
            .header(CONTENT_LENGTH, &bytes.len().to_string());
        self.body = Sending::Whole(bytes);
        self
    }

    /// The same request with a body of `content_type` streamed piece by piece, with no `Content-Length`: each piece is
    /// made only when the application asks for it, so a test can send a body larger than it could hold, and see that
    /// the application never holds it whole.
    pub fn pieces<I>(mut self, content_type: &str, pieces: I) -> Self
    where
        I: IntoIterator<Item = Bytes>,
        I::IntoIter: Send + 'static,
    {
        self = self.header(CONTENT_TYPE, content_type);
        self.body = Sending::Pieces {
            pieces: Box::new(pieces.into_iter()),
            breaks: false,
        };
        self
    }

    /// The same request, whose body breaks off after its [pieces](Self::pieces), as when the connection drops, in place
    /// of ending.
    ///
    /// # Panics
    ///
    /// When the request has no pieces.
    #[track_caller]
    pub fn breaks_off(mut self) -> Self {
        match &mut self.body {
            Sending::Pieces { breaks, .. } => *breaks = true,
            _ => panic!("only a body sent in pieces breaks off: give it `pieces` first"),
        }
        self
    }

    /// Sends the request through the application, with the cookies, and keeps the cookies of its answer: the answer, as
    /// it is, an error or a redirect too. The current page stays.
    ///
    /// # Panics
    ///
    /// When the request has both a body and [fields](Self::field) or [files](Self::attach).
    pub async fn send(mut self) -> Fetched {
        if !self.parts.is_empty() {
            assert!(
                matches!(self.body, Sending::Nothing),
                "a request has a body, or fields and files, not both"
            );
            let posted = Posted::multipart(&std::mem::take(&mut self.parts));
            self = self.body(&posted.content_type, posted.bytes);
        }
        let Self {
            tester,
            method,
            url,
            token,
            headers,
            body,
            parts: _,
        } = self;
        let mut request = tester.request(method, &url).header(ORIGIN, ORIGIN_URL);
        if let Some(token) = &token {
            request = request.header(bails::resource::TOKEN_HEADER, token.as_str());
        }
        for (name, value) in headers {
            request = request.header(name, value);
        }
        let body = match body {
            Sending::Nothing => Pieces::new(Box::new(std::iter::empty()), false),
            Sending::Whole(bytes) => Pieces::new(Box::new(std::iter::once(bytes)), false),
            Sending::Pieces { pieces, breaks } => Pieces::new(pieces, breaks),
        };
        let request = request
            .body(body)
            .unwrap_or_else(|error| panic!("cannot send a request to `{url}`: {error}"));
        let (parts, body) = tester.call_with(request).await;
        let body = match body.collect().await {
            Ok(collected) => collected.to_bytes(),
            Err(never) => match never {},
        };
        Fetched {
            url,
            status: parts.status,
            headers: parts.headers,
            body: body.to_vec(),
        }
    }
}

impl fmt::Debug for ResourcePost<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResourcePost")
            .field("method", &self.method)
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

/// The body of a [`ResourcePost`]: its pieces, each made when the application asks for it, then its end, or an error
/// when it breaks off.
struct Pieces {
    pieces: Box<dyn Iterator<Item = Bytes> + Send>,
    breaks: bool,
}

impl Pieces {
    fn new(pieces: Box<dyn Iterator<Item = Bytes> + Send>, breaks: bool) -> Self {
        Self { pieces, breaks }
    }
}

impl http_body::Body for Pieces {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<http_body::Frame<Bytes>, Self::Error>>> {
        let next = match self.pieces.next() {
            Some(piece) => Some(Ok(http_body::Frame::data(piece))),
            None if self.breaks => {
                self.breaks = false;
                Some(Err(std::io::Error::new(
                    std::io::ErrorKind::ConnectionReset,
                    "the connection broke off",
                )))
            }
            None => None,
        };
        std::task::Poll::Ready(next)
    }
}

/// The answer to a [`fetch`](Tester::fetch): a resource's file, image or JSON, or the error it was answered with.
#[derive(Clone, Debug)]
pub struct Fetched {
    url: String,
    status: StatusCode,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Fetched {
    /// The URL fetched.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The answer's status.
    pub fn status(&self) -> StatusCode {
        self.status
    }

    /// The answer's headers.
    pub fn headers(&self) -> &HeaderMap {
        &self.headers
    }

    /// The value of the answer's header `name`; `None` when it has none, or it is not text.
    pub fn header(&self, name: impl http::header::AsHeaderName) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    /// The answer's `Content-Type`: `text/csv; charset=utf-8`.
    pub fn content_type(&self) -> Option<&str> {
        self.header(CONTENT_TYPE)
    }

    /// The name of the file a browser saves a download as: from the `Content-Disposition` header's `filename*`, in
    /// UTF-8, or else its `filename`. `None` when the answer is no download.
    pub fn file_name(&self) -> Option<String> {
        let disposition = self.header(CONTENT_DISPOSITION)?;
        let params: Vec<(&str, &str)> = disposition
            .split(';')
            .skip(1)
            .filter_map(|param| param.trim().split_once('='))
            .collect();
        let param = |name: &str| {
            params
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, value)| *value)
        };
        if let Some(encoded) = param("filename*").and_then(|value| value.strip_prefix("UTF-8''")) {
            return percent_decode_str(encoded)
                .decode_utf8()
                .ok()
                .map(|name| name.into_owned());
        }
        param("filename").map(|value| value.trim_matches('"').to_owned())
    }

    /// The answer's body.
    pub fn bytes(&self) -> &[u8] {
        &self.body
    }

    /// The answer's body as text.
    ///
    /// # Panics
    ///
    /// When it is not UTF-8.
    #[track_caller]
    pub fn text(&self) -> &str {
        std::str::from_utf8(&self.body)
            .unwrap_or_else(|error| panic!("the answer from `{}` is not UTF-8 text: {error}", self.url))
    }

    /// The answer's body read from JSON into a `T`.
    ///
    /// # Panics
    ///
    /// When it is not JSON that fits `T`.
    #[track_caller]
    pub fn json<T: DeserializeOwned>(&self) -> T {
        serde_json::from_slice(&self.body).unwrap_or_else(|error| {
            panic!(
                "the answer from `{}` is not JSON of {}: {error}\n{}",
                self.url,
                type_name::<T>(),
                String::from_utf8_lossy(&self.body)
            )
        })
    }
}

/// A component's element on the current page, as a browser read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    name: String,
    attributes: Vec<(String, String)>,
    text: String,
    html: String,
}

impl Element {
    fn of(element: ElementRef<'_>) -> Self {
        let text: String = element.text().collect();
        Self {
            name: element.value().name().to_owned(),
            attributes: element
                .value()
                .attrs()
                .map(|(name, value)| (name.to_owned(), value.to_owned()))
                .collect(),
            text: text.split_whitespace().collect::<Vec<_>>().join(" "),
            html: element.html(),
        }
    }

    /// The element's name, in lower case: `span`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The value of the attribute `name`, unescaped; the empty value for a flag without one, as `disabled`. `None`
    /// when the element has no such attribute.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The element's attributes, in order.
    pub fn attributes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.attributes
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// The element's text, its own and its descendants', unescaped, with each run of white space made one space and
    /// none at the ends: what a reader sees.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The element's outer HTML, as the browser would write it back.
    pub fn html(&self) -> &str {
        &self.html
    }
}

/// Whether `element` is disabled, itself or by a `<fieldset>` around it, whose first `<legend>` stays enabled.
fn disabled(element: ElementRef<'_>) -> bool {
    let own = element.value();
    if own.attr("disabled").is_some() || own.attr("aria-disabled") == Some("true") {
        return true;
    }
    let mut inside = element;
    for around in element.ancestors().filter_map(ElementRef::wrap) {
        if around.value().name() == "fieldset" && around.value().attr("disabled").is_some() {
            let legend = around.child_elements().find(|child| child.value().name() == "legend");
            if legend != Some(inside) {
                return true;
            }
        }
        inside = around;
    }
    false
}

/// `body` decoded as its answer's `Content-Encoding` says, as a browser does (#768): gzip or brotli; `None` when it does
/// not decode, or with another coding.
fn decoded(headers: &HeaderMap, body: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read;

    let mut read = Vec::new();
    match headers.get(http::header::CONTENT_ENCODING).map(HeaderValue::as_bytes) {
        None => return Some(body.to_vec()),
        Some(b"gzip") => flate2::read::GzDecoder::new(body).read_to_end(&mut read).ok()?,
        Some(b"br") => brotli::Decompressor::new(body, 4096).read_to_end(&mut read).ok()?,
        Some(_) => return None,
    };
    Some(read)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirects_go_to_the_applications_own_urls() {
        assert_eq!(resolve("/counter?e=x.click", "/counter?s=1.1"), "/counter?s=1.1");
        assert_eq!(resolve("/counter?e=x.click", "?s=1.1"), "/counter?s=1.1");
        assert_eq!(resolve("/a", "http://bails.test/b?c=d"), "/b?c=d");
        assert_eq!(resolve("/a", "https://bails.test"), "/");
        assert_eq!(resolve("/a", "https://bails.test?x=1"), "/?x=1");
    }

    #[test]
    fn a_redirect_to_another_hosts_url_written_whole_leaves_the_application() {
        for location in [
            "https://pay.example/checkout",
            "https://bails.test.evil/b",
            "http://localhost:8107/",
            "https://pay.example?a=b",
            "https://bails.test:8443/a",
        ] {
            assert!(leaves(location), "{location}");
        }
        for location in [
            "/a",
            "?s=1",
            "https://bails.test/a",
            "http://bails.test",
            "//pay.example/",
            "/\\pay.example/",
        ] {
            assert!(!leaves(location), "{location}");
        }
    }

    #[test]
    #[should_panic(expected = "the tester follows only its own URLs")]
    fn a_redirect_out_of_the_application_is_not_followed() {
        resolve("/a", "https://bails.test.evil/b");
    }

    #[test]
    #[should_panic(expected = "the tester follows only its own URLs")]
    fn a_redirect_to_another_host_without_a_scheme_is_not_followed() {
        resolve("/a", "//elsewhere.test/b");
    }

    #[test]
    fn cookies_are_kept_replaced_and_removed() {
        let mut tester = Tester::new(App::builder().build());

        tester.keep_cookie(&HeaderValue::from_static("a=1; Path=/; HttpOnly"));
        tester.keep_cookie(&HeaderValue::from_static("b = 2"));
        tester.keep_cookie(&HeaderValue::from_static("a=3"));
        assert_eq!((tester.cookie("a"), tester.cookie("b")), (Some("3"), Some("2")));

        tester.keep_cookie(&HeaderValue::from_static("a=; Max-Age=0; Path=/"));
        assert_eq!(tester.cookie("a"), None);
        tester.keep_cookie(&HeaderValue::from_static("no pair"));
        assert_eq!(tester.cookies.len(), 1);
    }

    #[test]
    fn a_multipart_body_is_written_as_a_browser_writes_it() {
        let file = |name: &str, bytes: &'static [u8]| Attached {
            name: name.to_owned(),
            content_type: "image/png".to_owned(),
            bytes: Bytes::from_static(bytes),
        };
        let posted = Posted::multipart(&[
            Entry::Text("bails-token".to_owned(), "t".to_owned()),
            Entry::File("photo".to_owned(), file("a \"b\"\r\n.png", b"PNG!")),
            Entry::Text("save".to_owned(), String::new()),
        ]);

        assert_eq!(
            posted.content_type,
            "multipart/form-data; boundary=----BailsTesterBoundary00000000"
        );
        assert_eq!(
            std::str::from_utf8(&posted.bytes).unwrap(),
            "------BailsTesterBoundary00000000\r\nContent-Disposition: form-data; name=\"bails-token\"\r\n\r\nt\r\n\
             ------BailsTesterBoundary00000000\r\nContent-Disposition: form-data; name=\"photo\"; \
             filename=\"a %22b%22%0D%0A.png\"\r\nContent-Type: image/png\r\n\r\nPNG!\r\n\
             ------BailsTesterBoundary00000000\r\nContent-Disposition: form-data; name=\"save\"\r\n\r\n\r\n\
             ------BailsTesterBoundary00000000--\r\n"
        );
    }

    #[test]
    fn a_multipart_boundary_is_one_no_field_holds() {
        let posted = Posted::multipart(&[Entry::File(
            "photo".to_owned(),
            Attached {
                name: "a.txt".to_owned(),
                content_type: "text/plain".to_owned(),
                bytes: Bytes::from_static(b"----BailsTesterBoundary00000000 and ----BailsTesterBoundary00000001"),
            },
        )]);

        assert_eq!(
            posted.content_type,
            "multipart/form-data; boundary=----BailsTesterBoundary00000002"
        );
    }

    #[test]
    fn steps_can_move_between_threads() {
        fn is_send<T: Send>(_: &T) {}
        let mut tester = Tester::new(App::builder().build()).with_extension(42_u32);

        is_send(&tester.get("/"));
        is_send(&tester);
    }
}
