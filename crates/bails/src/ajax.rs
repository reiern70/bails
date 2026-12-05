//! The Ajax protocol between the JavaScript client (#18) and the server (#10), as `docs/ajax-protocol.md` describes
//! it: the names both sides use, the answer to an Ajax request, and where the application serves the client.
//!
//! The examples in `docs/ajax/` are the protocol's fixtures: the tests read them into [`AjaxResponse`], and the
//! client's tests can use them as fake answers.

use serde::{Deserialize, Serialize};

pub use crate::head::{HeadItem, HeadKind};

/// The version of the protocol, the `v` of every answer.
pub const PROTOCOL_VERSION: u32 = 1;

/// The request header that marks an Ajax request, with the value `1`.
pub const AJAX_HEADER: &str = "Bails-Ajax";

/// The prefix of the attributes that send events: `data-bails-on-click="<url>"`.
pub const EVENT_ATTRIBUTE_PREFIX: &str = "data-bails-on-";

/// The name of the `<meta>` element, and of the request's form field, that hold the page's state token.
pub const STATE_FIELD: &str = "bails-state";

/// The name of the `<meta>` element, and of the request's form field, that hold the session's request token.
pub const TOKEN_FIELD: &str = "bails-token";

/// What parts the event of a link's URL from its key (#131): `/counter?s=7f3a.4&e=more.click~<key>`, the URL a link
/// follows without the client ([`RenderContext::link_url`](crate::RenderContext::link_url)). Neither a component's path
/// nor an event's name holds it, nor does the URL-safe base64 of the key, and a URL keeps it as it is. The client keeps
/// the `s` of such a link's URL at the page's version.
pub const LINK_KEY_SEPARATOR: char = '~';

/// The name of the `<meta>` element that holds the calls a page makes once it has loaded, as JSON: those kept for the
/// next page the browser shows ([`EventContext::call_on_next_page`](crate::EventContext::call_on_next_page), #63),
/// `<meta name="bails-calls" content="[{&quot;name&quot;:...}]">`. A page without such calls has none.
pub const CALLS_META: &str = "bails-calls";

/// The attribute of an element whose content a component draws itself in the browser (#23):
/// `data-bails-widget="<version>"`. An update leaves the element alone while the version stays the same, and replaces it
/// whole when the version changes; it never morphs it.
pub const WIDGET_ATTRIBUTE: &str = "data-bails-widget";

/// The attribute of an element that names the Ajax call listeners of its calls (#152), separated by spaces:
/// `data-bails-call-listeners="confirm-delete audit"`, written by
/// [`ComponentExt::ajax_call_listener`](crate::ComponentExt::ajax_call_listener). The client runs the handlers the page's
/// scripts registered under each name with `Bails.ajaxCallListener` around every Ajax call of the element.
pub const CALL_LISTENERS_ATTRIBUTE: &str = "data-bails-call-listeners";

/// The attribute of a form's `<progress>` elements that show how much of the files of its Ajax submit went (#177),
/// written by [`UploadProgress`](crate::form::UploadProgress): `data-bails-upload-progress`. The client shows them while
/// the files go, fills them as their bytes go, and hides them again.
pub const UPLOAD_PROGRESS_ATTRIBUTE: &str = "data-bails-upload-progress";

/// The attribute of the elements of a page's `<head>` that its components asked for (#60), a script or a style sheet:
/// `data-bails-head="<key>"`, the item's key, its URL. The client adds an answer's [`head`](AjaxResponse::head) items
/// that no element of the page names.
pub const HEAD_ATTRIBUTE: &str = "data-bails-head";

/// The path under which the application serves its own resources, such as the JavaScript client: no page is mounted
/// there.
pub const RESOURCES_PATH: &str = "/_bails/";

/// The URL of the JavaScript client, `/_bails/client-<hash>.js`, with a hash of its content; every page's `<head>` has
/// its `<script>`. The application serves it there, with long cache headers.
pub fn client_url() -> &'static str {
    crate::app::client::url()
}

/// The answer to an Ajax request, sent as JSON with `Content-Type: application/json`.
///
/// The client applies it in this order: `redirect` or `reload`, which end it; then `state` and `url`; then `head`,
/// whose items it waits for; then `updates`, `focus` and `calls`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AjaxResponse {
    /// The protocol version, [`PROTOCOL_VERSION`].
    #[serde(rename = "v")]
    pub version: u32,

    /// The page's new state token, which the next request sends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,

    /// The page's new URL, which replaces the current entry of the browser's history.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,

    /// The page's push mark (#139), when the components the answer updates subscribe the page to topics: a page that
    /// rendered without subscriptions, and so without a mark, takes it, and its connection catches up from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,

    /// The scripts and style sheets of the components the answer updates (#60), each URL once: the client adds those
    /// the page lacks and waits for them to load before it applies the updates and the calls.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub head: Vec<HeadItem>,

    /// The components to replace, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub updates: Vec<Update>,

    /// The markup id of the element to focus once the updates are applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,

    /// The functions to call once the updates are applied, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calls: Vec<Call>,

    /// A URL to go to instead of applying anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect: Option<String>,

    /// Whether to reload the page instead of applying anything, as when its state has expired.
    #[serde(default, skip_serializing_if = "is_false")]
    pub reload: bool,
}

impl Default for AjaxResponse {
    fn default() -> Self {
        Self {
            version: PROTOCOL_VERSION,
            state: None,
            url: None,
            mark: None,
            head: Vec::new(),
            updates: Vec::new(),
            focus: None,
            calls: Vec::new(),
            redirect: None,
            reload: false,
        }
    }
}

/// A component's new HTML.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Update {
    /// The markup id of the element to replace ([`ComponentPath::markup_id`](crate::ComponentPath::markup_id)).
    pub id: String,
    /// The element's new outer HTML, with the same id.
    pub html: String,
}

/// A call of a function the application registered with the JavaScript client.
///
/// The server sends no JavaScript to run, which a strict Content Security Policy would block: the application's own
/// script files register functions with the client, and the server names them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Call {
    /// The name the function was registered under.
    pub name: String,
    /// Its arguments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<serde_json::Value>,
}

fn is_false(value: &bool) -> bool {
    !*value
}
