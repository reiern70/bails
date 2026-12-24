//! Downloads an event orders without leaving the page (#179), as Wicket's `AjaxDownloadBehavior` makes them: a button
//! of a table that exports its rows, a wizard's last step.
//!
//! An event's handler names, with [`EventContext::download`](crate::EventContext::download), the resource that answers
//! with the file: a component's, [`Download::resource`] (#27), or a mounted one, [`Download::mounted`] (#26). Its
//! answer gives the browser a one-time URL for it, and the JavaScript client fetches the file there without leaving
//! the page, in one of the ways of [`DownloadMode`]: as a blob by default, in a hidden frame, in a new window or in the
//! page's own window. The veil stays while it comes, and the component whose handler ordered it hears how it went:
//! [`ComponentExt::on_downloaded`](crate::ComponentExt::on_downloaded) and
//! [`on_download_failed`](crate::ComponentExt::on_download_failed) run as its Ajax behaviors, so they update the
//! page, such as a button enabled again or a notification.
//!
//! ```no_run
//! use bails::{Answer, ComponentExt, Container, Download, DownloadMode, Handle, Link};
//! # #[derive(Default)]
//! # struct Orders { rows: Vec<String>, exporting: bool }
//!
//! // The second is given to the feedback panel.
//! let (orders_table, feedback) = (Handle::new(), Handle::new());
//! let table = Container::empty().handle(orders_table).with_resource("csv", |_params, orders: &mut Orders, _cx| {
//!     Ok(Answer::bytes("text/csv; charset=utf-8", orders.rows.join("\n")).download("orders.csv"))
//! });
//! let export = Link::new(move |orders: &mut Orders, cx| {
//!     orders.exporting = true;
//!     cx.add_self();
//!     cx.download(Download::resource(&orders_table, "csv").mode(DownloadMode::Frame))
//!         .expect("the table's resource has a path");
//! })
//! .on_downloaded(|orders: &mut Orders, cx| {
//!     orders.exporting = false;
//!     cx.add_self();
//! })
//! .on_download_failed(move |orders: &mut Orders, cx, failure| {
//!     orders.exporting = false;
//!     cx.error(format!("The export failed: {}", failure.text()));
//!     cx.add_self();
//!     cx.add(&feedback);
//! });
//! ```
//!
//! # The URL
//!
//! The one-time URL, `/_bails/download?t=<ticket>`, is good for 60 seconds and for one request, by the session the
//! ticket was sealed for; it is answered as the resource's own URL is, through the same checks. Its ticket is sealed
//! with a key made from the application's [secret](crate::AppBuilder::secret) for this purpose alone, and holds the
//! resource's URL with its parameters, so they are neither read nor changed on the way. Another session's request, or
//! one from another site, is answered `403`; one that comes once the ticket was spent, or expired, `410`. The session's
//! record keeps the spent ticket until it expires: two requests of the session that write its record at the same moment
//! keep the last one's, which may lose the mark, so that the same session alone could fetch the URL again until it
//! expires; and with a session the browser carries in a cookie, [`SealedSessionStore`](crate::SealedSessionStore), a
//! browser that sent the cookie it had before could too. The mark may move onto the atomic spending of the stores that
//! [#176](https://github.com/reiern70/bails/issues/176) brings.
//!
//! A component's resource is read from the version of the page's state the event made, and only for the page instance
//! whose event ordered it; a mounted resource is answered as at its own path. The answer at the URL is never kept in a
//! cache.
//!
//! The client saves a blob whatever the answer, but in the other modes the resource's answer keeps its own
//! `Content-Disposition`: one without `attachment` shows in the new window, or in the page's own, at the application's
//! origin, as a PDF does. So a resource that serves files the users uploaded answers them as attachments itself, with
//! [`Answer::download`](crate::Answer::download), or with a `Content-Security-Policy` that sandboxes them, as it would
//! at its own URL.
//!
//! A failed resource is never saved as the file: its answer carries no `Content-Disposition`, and the client hears its
//! status and text, the generic text of its status in [`Mode::Production`](crate::Mode::Production). The
//! `docs/ajax-protocol.md` of the repository says the rest, how each mode fetches the file, and where the URL goes.
//!
//! # Without JavaScript
//!
//! A [`Link`](crate::Link) or a form's button whose handler orders a download works without the client: the event's
//! answer is the resource's own, as an attachment, so the browser saves the file and stays on the page. Its component
//! hears nothing of how it went.

use std::borrow::Cow;
use std::fmt;

use serde::Serialize;

use crate::ajax::{FAILURE_TEXT_LIMIT, STATUS_FIELD, TEXT_FIELD};
use crate::app::routes::{self, RESOURCE_PARAM, Routes, STATE_PARAM, push_param, with_param};
use crate::event::Sought;
use crate::handle::{Address, Handle, Named};
use crate::{ComponentPath, Error, ErrorKind, Params, Resource, Result};

pub use crate::ajax::DownloadMode;

/// What an event's handler has the browser download without leaving the page (#179), with
/// [`EventContext::download`](crate::EventContext::download): a component's resource or a mounted one, with its
/// parameters, and how the client fetches it. See the [module](self).
pub struct Download {
    target: Target,
    params: Vec<(String, String)>,
    mode: DownloadMode,
}

enum Target {
    /// The resource `name` of `component` of the page.
    Component { component: Address, name: String },
    /// A mounted resource, whose URL the application's routes give.
    Mounted(Box<MountedUrl>),
}

/// What gives a mounted resource's URL, from the application's routes.
type MountedUrl = dyn FnOnce(&Routes) -> Result<String> + Send;

impl Download {
    /// The resource `name` of `component` of the page the event is sent to (#27): its
    /// [`on_resource`](crate::Component::on_resource), or what
    /// [`ComponentExt::with_resource`](crate::ComponentExt::with_resource) gave it. It answers from the page's state as
    /// the handler leaves it, read by `GET`, as at its resource URL; the component must be visible and enabled then.
    ///
    /// The component is named by its path, as `table` or `list:3:rows`, or by its [`Handle`] (#1376), wherever it is:
    /// of several that carry it, the one nearest to the component whose event runs. The name is a string, or a
    /// [`ResourceName`] declared once, so neither can be mistyped or left behind:
    ///
    /// ```
    /// use bails::{Answer, ComponentExt, Container, Download, Handle, Link, ResourceName};
    ///
    /// # struct Orders { rows: Vec<String> }
    /// const CSV: ResourceName = ResourceName::new("csv");
    ///
    /// let table = Handle::new();
    /// let orders = Container::empty().handle(table).with_resource(CSV, |_params, orders: &mut Orders, _cx| {
    ///     Ok(Answer::bytes("text/csv; charset=utf-8", orders.rows.join("\n")).download("orders.csv"))
    /// });
    /// let export = Link::new(move |_: &mut Orders, cx| {
    ///     cx.download(Download::resource(&table, CSV)).expect("the table's resource");
    /// });
    /// # fn of<C: bails::Component<Orders>>(_: C) {}
    /// # of(orders);
    /// # of(export);
    /// ```
    ///
    /// A handle no component carries, or several as near, fails the event with an error of kind
    /// [`Internal`](ErrorKind::Internal).
    pub fn resource(component: impl Named, name: impl Into<String>) -> Self {
        Self {
            target: Target::Component {
                component: component.address(),
                name: name.into(),
            },
            params: Vec::new(),
            mode: DownloadMode::default(),
        }
    }

    /// The mounted resource `R` with `params` (#26), at the URL
    /// [`App::url_of_resource`](crate::App::url_of_resource) gives it.
    pub fn mounted<R: Resource>(params: R::Params) -> Self {
        Self {
            target: Target::Mounted(Box::new(move |routes: &Routes| routes.url_of_resource::<R>(&params))),
            params: Vec::new(),
            mode: DownloadMode::default(),
        }
    }

    /// The same download, with the parameter `name` set to `value` in the resource's query, after those given before:
    /// what a component's resource reads in its `params`. Bails' own names, `s`, `e` and `r`, are not taken.
    pub fn param(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.params.push((name.into(), value.into()));
        self
    }

    /// The same download, fetched by the client as `mode` says, in place of a [`Blob`](DownloadMode::Blob).
    pub fn mode(mut self, mode: DownloadMode) -> Self {
        self.mode = mode;
        self
    }

    /// The download, ordered by the component at `from`, with its resource's URL worked out: an error of kind
    /// [`Internal`](ErrorKind::Internal) when the component's path is malformed, its resource's name is not one, a
    /// parameter has one of Bails' own names, or `R` is not mounted or its parameters do not fit its path.
    pub(crate) fn order(self, routes: &Routes, from: ComponentPath) -> Result<Ordered> {
        if let Some((name, _)) = self.params.iter().find(|(name, _)| routes::is_reserved(name)) {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("a download's parameter cannot be named `{name}`, one of Bails' own"),
            ));
        }
        let resource = match self.target {
            Target::Component { component, name } => {
                let (path, handle) = match component {
                    Address::Path(path) => {
                        let path = ComponentPath::parse(&path).map_err(|error| {
                            Error::new(
                                ErrorKind::Internal,
                                format!("the download names no component's path, `{path}`: {error}"),
                            )
                        })?;
                        (Some(path), None)
                    }
                    Address::Handle(handle) => (None, Some(handle)),
                };
                if !is_name(&name) {
                    return Err(Error::new(
                        ErrorKind::Internal,
                        format!("`{name}` is no resource's name: ASCII letters, digits and `-`"),
                    ));
                }
                Resolved::Component { path, handle, name }
            }
            Target::Mounted(url) => Resolved::Mounted { url: url(routes)? },
        };
        Ok(Ordered {
            resource,
            params: self.params,
            mode: self.mode,
            from,
        })
    }
}

impl fmt::Debug for Download {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut debug = f.debug_struct("Download");
        match &self.target {
            Target::Component { component, name } => match component {
                Address::Path(path) => debug.field("path", path),
                Address::Handle(handle) => debug.field("handle", handle),
            }
            .field("name", name),
            Target::Mounted(_) => debug.field("mounted", &true),
        };
        debug.field("params", &self.params).field("mode", &self.mode).finish()
    }
}

/// A download a handler ordered, with its resource's URL worked out.
pub(crate) struct Ordered {
    pub(crate) resource: Resolved,
    pub(crate) params: Vec<(String, String)>,
    pub(crate) mode: DownloadMode,
    /// The component whose handler ordered it, which hears how it went.
    pub(crate) from: ComponentPath,
}

impl Ordered {
    /// Whether it is of a component's resource, not of a mounted one.
    pub(crate) fn is_of_component(&self) -> bool {
        matches!(self.resource, Resolved::Component { .. })
    }

    /// What names the component whose resource it is, when a handle does and the component is not found yet, and where
    /// its path goes.
    pub(crate) fn unfound(&mut self) -> Option<(Sought, &mut Option<ComponentPath>)> {
        match &mut self.resource {
            Resolved::Component {
                path: path @ None,
                handle: Some(handle),
                ..
            } => {
                let sought = Sought {
                    handle: *handle,
                    from: self.from.clone(),
                };
                Some((sought, path))
            }
            _ => None,
        }
    }

    /// The URL of the download's resource, a path with its query: a component's at the page's URL `base`, read from the
    /// version of its state `state`; a mounted one's own. Its parameters follow.
    pub(crate) fn url(&self, base: &str, state: &str) -> String {
        let mut url = match &self.resource {
            Resolved::Component { path, name, .. } => {
                let path = path.as_ref().map_or("", ComponentPath::as_str);
                let mut url = with_param(base, STATE_PARAM, state);
                push_param(&mut url, RESOURCE_PARAM, &[path, ".", name]);
                url
            }
            Resolved::Mounted { url } => url.clone(),
        };
        for (name, value) in &self.params {
            url.push(if url.contains('?') { '&' } else { '?' });
            url.push_str(
                &form_urlencoded::Serializer::new(String::new())
                    .append_pair(name, value)
                    .finish(),
            );
        }
        url
    }
}

/// The resource of a download.
pub(crate) enum Resolved {
    /// The resource `name` of the component at `path` of the page, or that carries `handle`, whose path is not found
    /// yet.
    Component {
        path: Option<ComponentPath>,
        handle: Option<Handle>,
        name: String,
    },
    /// A mounted resource at `url`, its path with its query.
    Mounted { url: String },
}

/// The name of a resource of a component (#1376), declared once, for what gives the component the resource and for
/// what asks for it:
///
/// ```
/// use bails::ResourceName;
///
/// const CSV: ResourceName = ResourceName::new("csv");
/// assert_eq!(CSV.as_str(), "csv");
/// ```
///
/// It goes wherever a resource's name does: [`ComponentExt::with_resource`](crate::ComponentExt::with_resource),
/// [`Download::resource`], and, as [`as_str`](Self::as_str),
/// [`RenderContext::resource_url`](crate::RenderContext::resource_url).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ResourceName(&'static str);

impl ResourceName {
    /// The name `name`, of ASCII letters, digits and `-`.
    ///
    /// # Panics
    ///
    /// When `name` is empty or holds anything else: a mistake of the code, which a constant's declaration tells as the
    /// crate compiles.
    ///
    /// ```compile_fail
    /// const ROWS: bails::ResourceName = bails::ResourceName::new("all rows");
    /// # let _ = ROWS;
    /// ```
    pub const fn new(name: &'static str) -> Self {
        assert!(
            is_name(name),
            "a resource's name is of ASCII letters, digits and `-`, one at least"
        );
        Self(name)
    }

    /// The name.
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for ResourceName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl From<ResourceName> for Cow<'static, str> {
    fn from(name: ResourceName) -> Self {
        Cow::Borrowed(name.0)
    }
}

impl From<ResourceName> for String {
    fn from(name: ResourceName) -> Self {
        name.0.to_owned()
    }
}

/// Whether `name` is a resource's: ASCII letters, digits and `-`, one at least.
pub(crate) const fn is_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if !bytes[at].is_ascii_alphanumeric() && bytes[at] != b'-' {
            return false;
        }
        at += 1;
    }
    !bytes.is_empty()
}

/// How a download failed (#179), as the client tells the component that ordered it: what
/// [`ComponentExt::on_download_failed`](crate::ComponentExt::on_download_failed)'s handler gets.
///
/// It comes back from the browser, which could change it: take it as the user's input, as an event's parameters, not
/// as what the server answered. Bails checks that the status is a number up to 999, and cuts the text at
/// [`FAILURE_TEXT_LIMIT`] bytes, without its control characters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DownloadFailure {
    status: u16,
    text: String,
}

impl DownloadFailure {
    /// The failure the fields of a [`DOWNLOAD_FAILED_EVENT`](crate::ajax::DOWNLOAD_FAILED_EVENT) tell: an error of kind
    /// [`BadRequest`](ErrorKind::BadRequest) when its status is missing or is no number from 0 to 999.
    pub fn of(params: &Params) -> Result<Self> {
        let status = params
            .get(STATUS_FIELD)
            .filter(|status| !status.is_empty() && status.len() <= 3 && status.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|status| status.parse().ok())
            .ok_or_else(|| {
                Error::new(
                    ErrorKind::BadRequest,
                    "a failed download's status is no number from 0 to 999",
                )
            })?;
        let text = failure_text(params.get(TEXT_FIELD).unwrap_or_default());
        Ok(Self { status, text })
    }

    /// The status of the download's answer, as `404`; `0` when none came, as when the network failed or the client
    /// gave up waiting.
    pub fn status(&self) -> u16 {
        self.status
    }

    /// The failure's text, at most [`FAILURE_TEXT_LIMIT`] bytes: the generic text of its status in
    /// [`Mode::Production`](crate::Mode::Production), as `Not Found`, and the error's own in development.
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// `text` without its control characters, cut at [`FAILURE_TEXT_LIMIT`] bytes on a character's boundary, trimmed.
pub(crate) fn failure_text(text: &str) -> String {
    let mut kept = String::with_capacity(text.len().min(FAILURE_TEXT_LIMIT));
    for c in text.chars().filter(|c| !c.is_control()) {
        if kept.len() + c.len_utf8() > FAILURE_TEXT_LIMIT {
            break;
        }
        kept.push(c);
    }
    kept.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(fields: &[(&str, &str)]) -> Result<DownloadFailure> {
        DownloadFailure::of(&fields.iter().copied().collect())
    }

    #[test]
    fn a_failure_takes_a_status_up_to_999_and_its_text() {
        let failed = failure(&[("status", "404"), ("text", "Not Found")]).unwrap();
        assert_eq!((failed.status(), failed.text()), (404, "Not Found"));
        assert_eq!(failure(&[("status", "0")]).unwrap().text(), "");

        for status in ["", "1000", "-1", "+1", "4o4", "２００", "99999999999999999999"] {
            let error = failure(&[("status", status)]).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::BadRequest, "{status:?}");
        }
        assert_eq!(failure(&[]).unwrap_err().kind(), ErrorKind::BadRequest);
    }

    #[test]
    fn a_failure_text_loses_its_control_characters_and_is_cut_at_a_character() {
        assert_eq!(failure_text(" Not\u{0}\r\n Found\u{7f}\u{9b} "), "Not Found");
        let long = "é".repeat(FAILURE_TEXT_LIMIT);
        let cut = failure_text(&long);
        assert_eq!(cut.len(), FAILURE_TEXT_LIMIT);
        assert!(cut.chars().all(|c| c == 'é'));
        let odd = format!("a{long}");
        assert_eq!(failure_text(&odd).len(), FAILURE_TEXT_LIMIT - 1);
    }
}
