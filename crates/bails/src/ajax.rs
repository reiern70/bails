//! The Ajax protocol between the JavaScript client (#18) and the server (#10), as `docs/ajax-protocol.md` describes
//! it: the names both sides use, the answer to an Ajax request, and where the application serves the client.
//!
//! The examples in `docs/ajax/` are the protocol's fixtures: the tests read them into [`AjaxResponse`], and the
//! client's tests can use them as fake answers.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use crate::head::{HeadItem, HeadKind};
pub use attributes::{AjaxAttributes, Channel, ChannelKind, EventPropagation, Throttle, VEILS_LIMIT};
pub use filter::Filter;
pub(crate) use timer::timer_number;
pub use timer::{SHORTEST_TIMER_INTERVAL, Timer, timer_event, timer_token};
pub use veil::{PageVeil, Veil};

mod attributes;
mod filter;
mod timer;
mod veil;

/// The version of the protocol, the `v` of every answer.
pub const PROTOCOL_VERSION: u32 = 1;

/// The request header that marks an Ajax request, with the value `1`.
pub const AJAX_HEADER: &str = "Bails-Ajax";

/// The prefix of the attributes that send events: `data-bails-on-click="<url>"`.
pub const EVENT_ATTRIBUTE_PREFIX: &str = "data-bails-on-";

/// The name of the `<meta>` element, and of the request's form field, that hold the page's state token.
pub const STATE_FIELD: &str = "bails-state";

/// The name of the `<meta>` element, and of the request's form field, that hold the session's request token, which
/// each answer masks with a pad of its own (#210).
pub const TOKEN_FIELD: &str = "bails-token";

/// What parts the event of a link's URL from its key (#131): `/counter?s=7f3a.4&e=more.click~<key>`, the URL a link
/// follows without the client ([`RenderContext::link_url`](crate::RenderContext::link_url)). Neither a component's path
/// nor an event's name holds it, nor does the URL-safe base64 of the key, and a URL keeps it as it is. The client keeps
/// the `s` of such a link's URL at the page's version.
pub const LINK_KEY_SEPARATOR: char = '~';

/// The URL of the event of a link with a key (#140): its `href`, `/counter?s=7f3a.4~<render>&e=more.click~<key>`,
/// without its `s` and with its `e` cut at the key's [`LINK_KEY_SEPARATOR`], `/counter?e=more.click`, byte for byte
/// the URL of the event ([`RenderContext::event_url`](crate::RenderContext::event_url)).
///
/// A [`Link`](crate::Link) on an `<a>` of a page writes its event's attribute, `data-bails-on-click`, without a value,
/// so the page holds each link's URL once, and the client posts the event to the URL this gives. The page's other query
/// parameters stay as they are, in their order: the page's URL never holds Bails' own, so the link's `s` and `e` are
/// the only ones of those names. `None` when `href` has no query, no `e`, more than one, or one without a key.
pub fn link_event_url(href: &str) -> Option<String> {
    let (path, query) = href.split_once('?')?;
    let mut url = String::with_capacity(href.len());
    url.push_str(path);
    let mut first = true;
    let mut events = 0;
    for pair in query.split('&') {
        let name = pair.split_once('=').map_or(pair, |(name, _)| name);
        let kept = match name {
            "s" => continue,
            "e" => {
                events += 1;
                pair.split_once(LINK_KEY_SEPARATOR)?.0
            }
            _ => pair,
        };
        url.push(if first { '?' } else { '&' });
        url.push_str(kept);
        first = false;
    }
    (events == 1).then_some(url)
}

/// The name of the `<meta>` element that holds the calls a page makes once it has loaded, as JSON: those kept for the
/// next page the browser shows ([`EventContext::call_on_next_page`](crate::EventContext::call_on_next_page), #63),
/// `<meta name="bails-calls" content="[{&quot;name&quot;:...}]">`. A page without such calls has none.
pub const CALLS_META: &str = "bails-calls";

/// The name of the `<meta>` element that holds the page instance's public id (#180), the same over its versions, which
/// the client keeps in the browser tab's `sessionStorage` to tell a page the tab opened from one a second tab shows.
/// A page whose duplicates stay ([`DuplicateTabs::Allow`](crate::DuplicateTabs::Allow)) has none.
pub const PAGE_META: &str = "bails-page";

/// The name of the `<meta>` element that holds where the client sends the page when a second tab shows it (#180): the
/// application's home page or the page's bookmarkable URL, as [`DuplicateTabs`](crate::DuplicateTabs) says. Written with
/// [`PAGE_META`], and only with it.
pub const AWAY_META: &str = "bails-away";

/// The name of the `<meta>` element, with the content `1`, of a page a second tab gets a copy of (#318), as
/// [`DuplicateTabs::Fork`](crate::DuplicateTabs::Fork) says: the client posts [`FORK_FIELD`] to the URL of
/// [`AWAY_META`], and goes there when the server makes none.
pub const FORK_META: &str = "bails-fork";

/// The field, with the value `1`, of the request for a copy of the page (#318), beside [`STATE_FIELD`] and
/// [`TOKEN_FIELD`]: it names no event.
pub const FORK_FIELD: &str = "bails-fork";

/// The name of the `<meta>` element of the page's veil (#462): the milliseconds before it shows while a request waits,
/// or `none`, as [`Veil`] says. A page without one veils after the client's `veilDelay`.
pub const VEIL_META: &str = "bails-veil";

/// The name of the `<meta>` element, with the content `1`, of a page whose Ajax updates replace their elements whole
/// instead of morphing them (#852): [`AppBuilder::replace_updates`](crate::AppBuilder::replace_updates). An element's
/// [`REPLACE_ATTRIBUTE`] chooses for itself.
pub const REPLACE_META: &str = "bails-replace";

/// The name of the `<meta>` element, with the content `1`, of a page whose events bring the browser tab's id (#576), in
/// [`TAB_FIELD`]: the application keeps state [per tab](crate::AppBuilder::state_per_tab). Other pages have none.
pub const TAB_STATE_META: &str = "bails-tab-state";

/// The field of an event that holds the id of the browser tab it comes from (#576), the one the client keeps in the
/// tab's `sessionStorage` (#180), on a page with [`TAB_STATE_META`].
pub const TAB_FIELD: &str = "bails-tab";

/// The field of an Ajax call that holds the id of the element that had the focus as it went (#1164): the client's own,
/// read by [`EventContext::focused`](crate::EventContext::focused).
pub const FOCUS_FIELD: &str = "bails-focus";

/// The most bytes of an id in [`FOCUS_FIELD`]: the client sends no longer one, and the server reads none.
pub const FOCUS_ID_LIMIT: usize = 1024;

/// The field, with the value `1`, of a call the client sends beside an Ajax submit's upload on its way (#811), as
/// [`AjaxAttributes::beside_upload`](crate::ajax::AjaxAttributes::beside_upload) asks: it spends no render and makes no
/// version, so the upload's answer, which does, keeps all of the page's state.
pub const BESIDE_FIELD: &str = "bails-beside";

/// The field, with the value `1`, of an event the client sends as the page is left (#1219): it spends no render, and
/// what it changes is saved over the version the page's URL names, as nothing hears the URL of a new one.
pub const LEAVING_FIELD: &str = "bails-leaving";

/// The field of such an event that holds its random id (#1704), which [`LEAVING_COOKIE`] names until it is answered: 1 to
/// 64 ASCII letters, digits, `-` and `_`. An event without one is as one the cookie does not name.
pub const LEAVING_ID_FIELD: &str = "bails-leaving-id";

/// The cookie the client names the events it sent as the page is left in (#1704), until each is answered: their ids, 16
/// at most, with a `.` between them, for 10 seconds. The page, asked for again, may reach the server before them, and so
/// waits for those that did not come yet, for up to a second.
pub const LEAVING_COOKIE: &str = "bails-leaving";

/// The attribute of a form that says what becomes of a submit made while another of it waits or is on its way (#1043),
/// as [`Form::sent_twice`](crate::Form::sent_twice) asks: `refuse` or `run`. Without it, the client drops it.
pub const SENT_TWICE_ATTRIBUTE: &str = "data-bails-sent-twice";

/// The field, with the value `1`, of a submit its form refuses as sent twice (#1043).
pub const SENT_TWICE_FIELD: &str = "bails-sent-twice";

/// The attribute of a form's button whose submit the JavaScript client leaves to the browser (#471), which posts the
/// page whole: [`Button::posts_page`](crate::Button::posts_page).
pub const PAGE_SUBMIT_ATTRIBUTE: &str = "data-bails-page-submit";

/// The attribute of the control of an open [`EditableLabel`](crate::EditableLabel) (#1133): the client sends its value
/// with [`SAVE_EVENT`] once it is left or Enter is pressed, and [`CANCEL_EVENT`] at Escape.
pub const EDITOR_ATTRIBUTE: &str = "data-bails-editor";

/// The event with the value of an open [`EditableLabel`](crate::EditableLabel)'s editor (#1133).
pub const SAVE_EVENT: &str = "save";

/// The event that closes an [`EditableLabel`](crate::EditableLabel) without taking its editor's value (#1133).
pub const CANCEL_EVENT: &str = "cancel";

/// The attribute of an element whose content a component draws itself in the browser (#23):
/// `data-bails-widget="<version>"`. An update leaves the element alone while the version stays the same, and replaces it
/// whole when the version changes; it never morphs it.
pub const WIDGET_ATTRIBUTE: &str = "data-bails-widget";

/// The attribute of an element that an Ajax update replaces whole, `1`, or morphs, `0`, whatever the page's
/// [`REPLACE_META`] says (#852): [`ComponentExt::replaced_on_update`](crate::ComponentExt::replaced_on_update). A
/// replaced element loses what the user typed into it and what a script changed in it; its focus comes back by its id.
pub const REPLACE_ATTRIBUTE: &str = "data-bails-replace";

/// The attribute of an element that names the Ajax call listeners of its calls (#152), separated by spaces:
/// `data-bails-call-listeners="confirm-delete audit"`, written by
/// [`ComponentExt::ajax_call_listener`](crate::ComponentExt::ajax_call_listener). The client runs the handlers the page's
/// scripts registered under each name with `Bails.ajaxCallListener` around every Ajax call of the element.
pub const CALL_LISTENERS_ATTRIBUTE: &str = "data-bails-call-listeners";

/// The attribute of an element whose Ajax calls have attributes (#186): JSON of an object that holds, under each event's
/// name, the [`AjaxAttributes`] of its calls, those not at the client's default, with the short names of the client's
/// `attrs`: `data-bails-ajax="{&quot;input&quot;:{&quot;tr&quot;:{&quot;d&quot;:300,&quot;p&quot;:true}}}"`. It is
/// data the client reads, never code. The page writes it for an element that has an event's attribute
/// ([`EVENT_ATTRIBUTE_PREFIX`]) whose calls have attributes: a component's
/// ([`ComponentExt::ajax_attributes`](crate::ComponentExt::ajax_attributes)), and the application's
/// ([`AjaxRequestListener::update_ajax_attributes`](crate::AjaxRequestListener::update_ajax_attributes)).
pub const AJAX_ATTRIBUTE: &str = "data-bails-ajax";

/// The attribute of an element that names the events of [`EVENT_ATTRIBUTE_PREFIX`] the client listens for besides those
/// it always does (#1605), separated by spaces: `data-bails-listens="toggle scroll"`. An element with an event's
/// attribute alone, as a widget's, leaves the event to its script, which fires it with `Bails.fire`.
pub const LISTENS_ATTRIBUTE: &str = "data-bails-listens";

/// The events the client always listens for, which [`LISTENS_ATTRIBUTE`] does not name, and those it sends itself.
const ALWAYS_HEARD: [&str; 25] = [
    "click",
    "dblclick",
    "change",
    "input",
    "submit",
    "reset",
    "keydown",
    "keyup",
    "focusin",
    "focusout",
    "mousedown",
    "mouseup",
    "mouseover",
    "mouseout",
    "contextmenu",
    "copy",
    "cut",
    "paste",
    "focus",
    "blur",
    "mouseenter",
    "mouseleave",
    crate::client_info::CLIENT_INFO_EVENT,
    DOWNLOADED_EVENT,
    DOWNLOAD_FAILED_EVENT,
];

/// The events a browser sends many times a second, held for [`FREQUENT_THROTTLE`] by default.
const FREQUENT: [&str; 12] = [
    "drag",
    "dragover",
    "mousemove",
    "pointermove",
    "pointerrawupdate",
    "progress",
    "resize",
    "scroll",
    "selectionchange",
    "timeupdate",
    "touchmove",
    "wheel",
];

/// How long the client holds an event a browser sends many times a second, as `scroll` or `pointermove`, before it sends
/// the newest (#1605): the throttle of [`ComponentExt::on`](crate::ComponentExt::on) for them, which their own
/// [`AjaxAttributes`] replace.
pub const FREQUENT_THROTTLE: std::time::Duration = std::time::Duration::from_millis(200);

/// Whether the client listens for `event` only where [`LISTENS_ATTRIBUTE`] names it.
pub(crate) fn is_heard_by_name(event: &str) -> bool {
    !ALWAYS_HEARD.contains(&event)
}

/// Whether a browser sends `event` many times a second.
pub(crate) fn is_frequent(event: &str) -> bool {
    FREQUENT.contains(&event)
}

/// The attribute of an element whose own calls, and those of the elements inside it, veil it in place of the page
/// (#601, #784): empty for itself, or the id of the element they veil. See
/// [`ComponentExt::local_veil`](crate::ComponentExt::local_veil).
pub const LOCAL_VEIL_ATTRIBUTE: &str = "data-bails-veil";

/// The field of an Ajax call that holds the id of the child whose event an element took through its
/// [child selector](AjaxAttributes::child_selector) (#186): the client's own, read by
/// [`EventContext::child`](crate::EventContext::child).
pub const CHILD_FIELD: &str = "bails-child";

/// The field of the key of a `keydown`, `keyup` or `keypress` (#1857), its `KeyboardEvent.key`: the client's own, read
/// by [`EventContext::key`](crate::EventContext::key).
pub const KEY_FIELD: &str = "bails-key";

/// The field of the modifiers held with the key of [`KEY_FIELD`] (#1857): `ctrl`, `shift`, `alt` and `meta`, those
/// held, separated by spaces.
pub const MODIFIERS_FIELD: &str = "bails-modifiers";

/// The most bytes of a key in [`KEY_FIELD`] the server reads.
pub const KEY_LIMIT: usize = 32;

/// The event a component's first timer sends, the others' being [`timer_event`]'s (#186, [`ComponentExt::on_timer`](crate::ComponentExt::on_timer)): the client
/// sends it from an element with `data-bails-on-timer="<url>"` and [`TIMER_ATTRIBUTE`] at the element's interval,
/// never from the browser's own events.
pub const TIMER_EVENT: &str = "timer";

/// The attribute of an element whose component has timers (#186, #1442): the [`timer_token`] of each that runs, separated
/// by spaces, as `data-bails-timer="1000 timer-2:5000"`, each written with its event's attribute, `data-bails-on-timer`.
pub const TIMER_ATTRIBUTE: &str = "data-bails-timer";

/// The event of a [validating](crate::Form::validating) form (#186): the form's element has `data-bails-on-input` with
/// this event's URL, so the client sends the `input` of each of its fields there, with the form's fields
/// ([`AjaxAttributes::form_fields`]), and the form checks them without writing them.
pub const VALIDATE_EVENT: &str = "validate";

/// How long the client waits for the user to stop typing before it sends the input (#186): the debounce of
/// [`on_change`](crate::ComponentExt::on_change) on a control one types into and of a
/// [validating](crate::Form::validating) form's input, which their own [`AjaxAttributes`] replace.
pub const TYPING_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(300);

/// The most bytes of a value of a call's parameter (#186): one an element's attributes give
/// ([`AjaxAttributes::param`]), which panics at a longer one, and one a function of the page's script gives
/// ([`AjaxAttributes::dynamic_params`]), which the client leaves out when it is longer.
/// [`EventContext::param`](crate::EventContext::param) refuses a longer one as a bad request.
pub const PARAM_VALUE_LIMIT: usize = 4096;

/// The most values the functions of the page's script add to one call (#186,
/// [`AjaxAttributes::dynamic_params`]): the client leaves out those after them.
pub const DYNAMIC_PARAMS_LIMIT: usize = 32;

/// Whether `name` is no name for a call's parameter (#186) because Bails' own fields and parameters have it, or may: it
/// starts with `bails-` (the page's tokens, [`STATE_FIELD`] and [`TOKEN_FIELD`], and [`CHILD_FIELD`]), it is one of
/// the URL's and the socket's own, `e`, `s`, `k`, `r`, `t` and `c`, or it holds the `~` of a file field's grant (#177).
/// [`AjaxAttributes::param`] panics at one, the client leaves out one a function gives, and
/// [`EventContext::param`](crate::EventContext::param) reads none: Bails reads its fields from their places alone.
pub fn is_reserved_param(name: &str) -> bool {
    name.starts_with("bails-") || matches!(name, "e" | "s" | "k" | "r" | "t" | "c") || name.contains(LINK_KEY_SEPARATOR)
}

/// The attribute of a form's `<progress>` elements that show how much of the files of its Ajax submit went (#177),
/// written by [`UploadProgress`](crate::form::UploadProgress): `data-bails-upload-progress`. The client shows them while
/// the files go, fills them as their bytes go, and hides them again.
pub const UPLOAD_PROGRESS_ATTRIBUTE: &str = "data-bails-upload-progress";

/// The attribute of the elements of a page's `<head>` that its components asked for (#60), a script or a style sheet:
/// `data-bails-head="<key>"`, the item's [key](HeadItem::key). The client adds an answer's [`head`](AjaxResponse::head)
/// items that no element of the page names, and changes a `<meta>` or a named style sheet that one does (#1606).
pub const HEAD_ATTRIBUTE: &str = "data-bails-head";

/// The path under which the application serves its own resources, such as the JavaScript client: no page is mounted
/// there.
pub const RESOURCES_PATH: &str = "/_bails/";

/// The name of the `<meta>` element that holds the base path an application is served under (#199):
/// `<meta name="bails-base" content="/shop">`, written only when it has one. The client's own paths, as
/// [`PUSH_PATH`](crate::push::PUSH_PATH), [`COOKIE_PATH`](crate::socket::COOKIE_PATH) and [`DOWNLOAD_PATH`], are below
/// it, and the page's scripts read it as `Bails.base`.
pub const BASE_META: &str = "bails-base";

/// The path of a download's one-time URL (#179), `/_bails/download?t=<ticket>`, which an answer's
/// [`download`](AjaxResponse::download) gives the client: a `GET` of it, by the session the ticket was made for,
/// answers as the resource the ticket names, once and for a short while.
pub const DOWNLOAD_PATH: &str = "/_bails/download";

/// The path that tells how much of a submit with files, posted without Ajax, the server read (#1347),
/// `/_bails/upload?u=<id>`: `{"loaded":1024,"total":4096}`, to the session that sends it alone, while this server reads
/// and handles it; `{}` otherwise.
pub const UPLOAD_PATH: &str = "/_bails/upload";

/// The query parameter of [`UPLOAD_PATH`] that holds the upload's id.
pub const UPLOAD_PARAM: &str = "u";

/// The field of a submit with files, before them, that holds the id the page chose for the upload (#1347): up to 64
/// letters, digits and `-`.
pub const UPLOAD_FIELD: &str = "bails-upload";

/// The path of the error page of a failed Ajax request (#1138), `/_bails/error?e=<error>`, with the error sealed.
pub const ERROR_PATH: &str = "/_bails/error";

/// The header of a failed Ajax answer that gives the URL of its error page (#1138), in an application with
/// [`AjaxErrors::Page`](crate::app::AjaxErrors::Page).
pub const ERROR_PAGE_HEADER: &str = "bails-error-page";

/// The query parameter of a download's URL that holds its ticket: `/_bails/download?t=<ticket>` (#179).
pub const TICKET_PARAM: &str = "t";

/// The query parameter of the URL of a download in a frame or a window that holds its [`key`](DownloadOrder::key),
/// after the ticket: `/_bails/download?t=<ticket>&k=<key>` (#179). It names the cookie of the download's outcome, so
/// the server answers with the cookie even when it cannot open the ticket, as when the session ended meanwhile.
pub const KEY_PARAM: &str = "k";

/// The prefix of the name of the cookie that tells a page how a download in a frame or a window went (#179):
/// `bails-download-<key>`, the [`key`](DownloadOrder::key) of the answer's download. Its value is the status of the
/// download's answer, and for a failure `:` and the failure's text, percent-encoded: `200`, `404:Not%20Found`.
pub const DOWNLOAD_COOKIE_PREFIX: &str = "bails-download-";

/// The event the client sends from the element of the component that ordered a download, once the file came (#179),
/// when the element has its attribute, `data-bails-on-downloaded`.
pub const DOWNLOADED_EVENT: &str = "downloaded";

/// The event the client sends from the element of the component that ordered a download, when it failed (#179), with
/// the fields [`STATUS_FIELD`] and [`TEXT_FIELD`], when the element has its attribute, `data-bails-on-download-failed`.
pub const DOWNLOAD_FAILED_EVENT: &str = "download-failed";

/// The field of a [`DOWNLOAD_FAILED_EVENT`] that holds the status of the download's answer, `0` for none (#179).
pub const STATUS_FIELD: &str = "status";

/// The field of a [`DOWNLOAD_FAILED_EVENT`] that holds the text of the download's failure (#179).
pub const TEXT_FIELD: &str = "text";

/// The most bytes of a download's failure text, in its answer, its cookie and its event (#179).
pub const FAILURE_TEXT_LIMIT: usize = 1024;

/// The URL of the JavaScript client, `/_bails/client-<hash>.js`, with a hash of its content; every page's `<head>` has
/// its `<script>`. The application serves it there, with long cache headers.
pub fn client_url() -> &'static str {
    crate::app::client::url()
}

/// The answer to an Ajax request, sent as JSON with `Content-Type: application/json`.
///
/// The client applies it in this order: `redirect` or `reload`, which end it; then `state` and `url` or `base`; then `head`,
/// whose items it waits for; then `prepend`, `updates`, `removals`, `focus` and `append`; then `download`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AjaxResponse {
    /// The protocol version, [`PROTOCOL_VERSION`].
    #[serde(rename = "v")]
    pub version: u32,

    /// The page's new state token, with the id of the answer's render (#176), which the next request sends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,

    /// The page's new URL, which replaces the current entry of the browser's history.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,

    /// In place of `url`, when the state's token is long, as one that holds the state itself (#999): the page's URL
    /// without it, to which the client adds the token of `state`, without the render's id, in `s`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,

    /// The page's push mark (#139), when the components the answer updates subscribe the page to topics: a page that
    /// rendered without subscriptions, and so without a mark, takes it, and its connection catches up from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,

    /// The scripts and style sheets of the components the answer updates (#60), each URL once: the client adds those
    /// the page lacks, changes a `<meta>` or a [named](HeadItem::named) style sheet the page has (#1606), and waits for
    /// them to load before it applies the updates and the appended calls.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub head: Vec<HeadItem>,

    /// The functions to call before the updates are applied, once the head's items have loaded, in order (#186), as
    /// Wicket's `prependJavaScript` runs: the elements the updates replace are still in the page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prepend: Vec<Call>,

    /// The HTML of the whole page, whose `<body>` the browser's becomes before the updates, with its title: only for a
    /// page that takes events [without a session](crate::DataPage::stateless_events) (#1611).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,

    /// The components to replace, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub updates: Vec<Update>,

    /// The markup ids of the elements to take out of the page once the updates are applied, in order (#1393); one the
    /// page lacks is skipped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removals: Vec<String>,

    /// The classes the `<label>`s of the controls in the updates have (#1158), by the id of the control, their `for`:
    /// `bails-required bails-invalid`, or none. The client gives them these, and takes those of them they lack away.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: BTreeMap<String, String>,

    /// The markup id of the element to focus once the updates are applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,

    /// The functions to call once the updates are applied, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub append: Vec<Call>,

    /// The file the browser downloads once the calls are made, without leaving the page (#179). A push brings none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download: Option<DownloadOrder>,

    /// A URL to go to instead of applying anything: a path of the application's, or another site's of an origin the
    /// application lists with [`AppBuilder::redirect_origins`](crate::AppBuilder::redirect_origins), as it was parsed
    /// (#374). Whoever set it, an answer with another is not sent, and a push with another is dropped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect: Option<String>,

    /// Whether to close the window in place of going to `redirect`, when a script opened it (#1395).
    #[serde(default, skip_serializing_if = "is_false")]
    pub close: bool,

    /// Whether to reload the page instead of applying anything, as when its state has expired.
    #[serde(default, skip_serializing_if = "is_false")]
    pub reload: bool,

    /// What the debug bar shows of the page after the event (#184): only from an application in
    /// [`Mode::Development`](crate::Mode::Development) that asks for the bar with
    /// [`AppBuilder::debug_bar`](crate::AppBuilder::debug_bar), never in production.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debug: Option<DebugSizes>,

    /// The application's own figures in the debug bar after the event (#1149), in order: the ones of
    /// [`AppBuilder::debug_figure`](crate::AppBuilder::debug_figure), with `debug` alone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub figures: Vec<DebugFigure>,

    /// The components the answer rendered, for the debug bar's panel (#1394): only with the bar, as `debug`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rendered: Option<DebugRender>,
}

/// The components a page or an answer rendered, as the debug bar's panel shows them (#1394).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugRender {
    /// The components, each after the one it is in.
    pub components: Vec<DebugComponent>,
    /// How many more there were, which took the least time.
    pub left_out: usize,
}

/// A component in the debug bar's panel (#1394): where it is and what it cost, never what it shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugComponent {
    /// Its path, `form:name`; empty for the page's root.
    pub path: String,
    /// Its [type's name](crate::Component::type_name), cut to 300 characters.
    #[serde(rename = "type")]
    pub type_name: String,
    /// The [place](crate::Markup::location) of its element, `counter.html:3:5`; the page's template for its root.
    pub location: String,
    /// Whether it is visible, and the enclosure around it.
    pub visible: bool,
    /// Whether it and those around it are enabled; for one in a hidden enclosure, those around it alone.
    pub enabled: bool,
    /// The microseconds it took, its rules and the components inside it included.
    pub time: u64,
    /// The microseconds it took without the components inside it.
    pub own: u64,
}

/// A figure of the application's own in the debug bar (#1149), both shown as text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugFigure {
    /// What it is: `queries`.
    pub name: String,
    /// Its value: `12`.
    pub value: String,
}

/// What the debug bar of an application in development shows of a page (#184): sizes and its version, never an id, a
/// token or what the session holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugSizes {
    /// The bytes of the page's version as the store keeps it: its state and its feedback, sealed.
    pub state: usize,
    /// The bytes of the application's data of the session, encoded as the store keeps it; 0 without any.
    pub session: usize,
    /// The page's version: 0 when it was made, one more after each event.
    pub version: u32,
}

impl Default for AjaxResponse {
    fn default() -> Self {
        Self {
            version: PROTOCOL_VERSION,
            state: None,
            url: None,
            base: None,
            mark: None,
            head: Vec::new(),
            prepend: Vec::new(),
            page: None,
            updates: Vec::new(),
            removals: Vec::new(),
            labels: BTreeMap::new(),
            focus: None,
            append: Vec::new(),
            download: None,
            redirect: None,
            close: false,
            reload: false,
            debug: None,
            figures: Vec::new(),
            rendered: None,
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
    /// Where the element goes when the page has none with its id yet (#409); without it, such an update is dropped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
}

/// Where an update puts an element the page lacks (#409): into the element `into`, before its child `before`, or at
/// its end when `before` is absent or is not its child.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    /// The markup id of the element it goes into.
    pub into: String,
    /// The markup id of the element it goes before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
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

/// A file an answer has the browser download without leaving the page (#179): its one-time URL, how the client fetches
/// it, and the element whose component hears how it went.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadOrder {
    /// The download's one-time URL, `/_bails/download?t=<ticket>` ([`DOWNLOAD_PATH`]), with `&k=<key>`
    /// ([`KEY_PARAM`]) for a download in a frame or a window.
    pub url: String,

    /// How the client fetches it.
    #[serde(default)]
    pub mode: DownloadMode,

    /// The markup id of the element of the component that ordered the download, which sends the events
    /// [`DOWNLOADED_EVENT`] and [`DOWNLOAD_FAILED_EVENT`] when it has their attributes; absent for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,

    /// What names the cookie that tells how a download in a frame or a window went, after [`DOWNLOAD_COOKIE_PREFIX`]:
    /// 16 hexadecimal digits; absent for a [`Blob`](DownloadMode::Blob), whose answer the client reads itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// How the client fetches a download (#179), as Wicket's `AjaxDownloadBehavior` offers it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DownloadMode {
    /// By `fetch`, whole in memory, then saved with a link's `download`: the client reads the answer, so it knows its
    /// status and its error's text, and saves no failure. The default.
    #[default]
    Blob,
    /// In a hidden `<iframe>`, for a large file, which the browser saves as it comes, never whole in memory; a cookie
    /// tells the page how it went.
    Frame,
    /// In a new window, as for a file the browser shows, such as a PDF; a cookie tells the page how it went.
    NewWindow,
    /// In the page's own window, which stays where it is while the answer is a file the browser saves; a cookie tells
    /// the page how it went.
    SameWindow,
}

fn is_false(value: &bool) -> bool {
    !*value
}
