//! The application's hooks into the life of its requests (#181), as Wicket's `IRequestCycleListener`s and
//! `IExceptionMapper`: what runs around every request Bails answers, with what Bails made of it, which a `tower` layer
//! in front of the application cannot see, as the page, the event or the resource it reached, or a message over a
//! page's socket (#14).
//!
//! A [`RequestListener`] is added with [`AppBuilder::request_listener`](crate::AppBuilder::request_listener), a
//! [`UrlListener`] with [`AppBuilder::url_listener`](crate::AppBuilder::url_listener). Each has a default for every
//! method, which does nothing; several may be added, and they run in the order they were added. An application that
//! adds none pays nothing for them.
//!
//! ```
//! use std::time::Duration;
//!
//! use bails::lifecycle::{RequestEnd, RequestInfo, RequestListener};
//! use bails::{App, BoxFuture};
//!
//! /// Logs a line for each request: what it reached, how it went and how long it took.
//! struct Summary;
//!
//! impl RequestListener for Summary {
//!     fn ended<'a>(&'a self, request: &'a RequestInfo<'_>, end: &'a RequestEnd) -> BoxFuture<'a, ()> {
//!         tracing::info!(
//!             resolved = ?request.resolved(),
//!             status = end.status().as_u16(),
//!             outcome = ?end.outcome(),
//!             millis = end.duration().as_millis(),
//!             "answered"
//!         );
//!         Box::pin(std::future::ready(()))
//!     }
//! }
//!
//! let app = App::builder().request_listener(Summary).build();
//! ```
//!
//! # When they run
//!
//! For each request, HTTP or a message over a page's socket, in this order:
//!
//! 1. [`begun`](RequestListener::begun), before Bails reads the request: a listener may put values into its
//!    extensions, which the pages, handlers and resources read, such as a database transaction, and give a
//!    `tracing` span the rest of the request runs in. An error answers the request as that error, without reaching its
//!    page or resource: the `begun` of the listeners after it and every `resolved` do not run; `failed`, `map_failure`
//!    and `ended` do, for every listener, so `ended` may find nothing a `begun` would have added.
//! 2. [`resolved`](RequestListener::resolved), once Bails knows what the request is for: a [`Resolved`], the page and
//!    its route, the component and the event, a resource, an asset, the pushes' stream or the socket.
//! 3. [`completing`](RequestListener::completing), once the request's work succeeded, after the event's handler and the
//!    listeners of its announcements (#185), and before Bails writes anything of it: the page's new version, the
//!    session, the pushes the handler sent. The place to commit a transaction: an error there is answered as a
//!    handler's error, and nothing of the request is kept; an event that spent its page's render leaves the page as
//!    it was, marked as failed, so the render's next event runs again (#176). It runs once, for a request that is
//!    answered with a success or a redirect, and not for one that failed or was refused.
//! 4. [`failed`](RequestListener::failed) and [`map_failure`](RequestListener::map_failure), when the request failed:
//!    an error of its page, handler or resource, a refusal, a panic (#156), or an error of `completing`. The first
//!    listener whose `map_failure` gives a [`Mapped`] answers in place of the error page.
//! 5. [`ended`](RequestListener::ended), once the answer is made and the session written: with the status, the time
//!    the request took and its [`Outcome`], for logs and metrics, and to roll back what `completing` did not commit.
//!
//! The pushes' stream and the socket's upgrade have `begun`, `resolved` and `ended`, which runs once the stream or the
//! socket is answered, not when it closes; Bails' assets and the reports of the Content Security Policy too. A
//! download's URL (#179) has them all but `map_failure`: its failures are answered as the page that waits for them
//! reads them. What `begun` adds to the upgrade of a socket stays out of the requests of its messages. A panic of
//! Bails itself, of the session store or of a listener's `failed`, `map_failure` or `ended`, is answered with a `500`
//! without the hooks that would follow: a value `begun` put into the extensions is dropped with the request.
//!
//! A page's state is written before its page renders: a version saved, its answer made. So `completing` runs before
//! the render of a new page or version, and an error while rendering comes after it committed.
//!
//! # A transaction per request
//!
//! ```
//! use std::sync::{Arc, Mutex};
//!
//! use bails::lifecycle::{Outcome, RequestBegun, RequestEnd, RequestInfo, RequestListener};
//! use bails::{BoxFuture, Result};
//!
//! /// The request's transaction, which handlers find in the request's extensions.
//! #[derive(Clone, Default)]
//! struct Transaction(Arc<Mutex<Vec<&'static str>>>);
//!
//! struct Transactions;
//!
//! impl RequestListener for Transactions {
//!     fn begun<'a>(&'a self, request: &'a mut RequestBegun<'_>) -> BoxFuture<'a, Result<()>> {
//!         request.insert_extension(Transaction::default()); // pool.begin().await?
//!         Box::pin(std::future::ready(Ok(())))
//!     }
//!
//!     fn completing<'a>(&'a self, request: &'a RequestInfo<'_>) -> BoxFuture<'a, Result<()>> {
//!         if let Some(transaction) = request.extension::<Transaction>() {
//!             transaction.0.lock().unwrap().push("commit"); // transaction.commit().await?
//!         }
//!         Box::pin(std::future::ready(Ok(())))
//!     }
//!
//!     fn ended<'a>(&'a self, request: &'a RequestInfo<'_>, end: &'a RequestEnd) -> BoxFuture<'a, ()> {
//!         if end.outcome() != Outcome::Kept
//!             && let Some(transaction) = request.extension::<Transaction>()
//!         {
//!             transaction.0.lock().unwrap().push("rollback"); // transaction.rollback().await
//!         }
//!         Box::pin(std::future::ready(()))
//!     }
//! }
//! ```
//!
//! # Mapping failures
//!
//! [`map_failure`](RequestListener::map_failure) answers a failed request in place of the error page, as Wicket's
//! `IExceptionMapper`: it sends the browser to a page of the application's ([`Mapped::Redirect`]), by a `303` or, to
//! an Ajax request, by its answer, or answers with an [`Answer`] of its own ([`Mapped::Answer`]), whose status it sets.
//! It sees the failure's kind and status; its details, the error's message and causes or the panic's, only in
//! [`Mode::Development`](crate::Mode::Development), so a mapped answer never shows internals in production. A
//! request that failed keeps nothing of what it did, however it is answered. A listener that panics while mapping is
//! answered as a panic, with the error page.
//!
//! # URLs
//!
//! A [`UrlListener`] sees each URL Bails writes for a page or a mounted resource, by its type
//! ([`EventContext::redirect`](crate::EventContext::redirect),
//! [`RenderContext::url_of_resource`](crate::RenderContext::url_of_resource), [`App::url_of`](crate::App::url_of)),
//! and the URL of the page being shown, which its events, links and resources are written from: it may add, change or
//! remove the parameters of its query, but not Bails' own (`s`, `e` and `r`). What Bails signs or seals
//! comes after: the state token, the keys of the links without JavaScript (#131), the URLs of a component's resources
//! and the tickets of downloads (#179) are written onto the URL it mapped, and are never shown to it, as they cannot
//! change once signed.
//!
//! [`Answer`]: crate::Answer

use std::fmt;
use std::future::ready;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::time::{Duration, Instant};

use http::request::Parts;
use http::{HeaderName, HeaderValue, Method, StatusCode};

use crate::ajax::AJAX_HEADER;
use crate::app::routes::{Routes, is_reserved};
use crate::current::is_credential;
use crate::{Answer, BoxFuture, ComponentPath, DataPage, Error, ErrorKind, Resource, Result};

/// A listener of the application's requests: see [the module](self).
pub trait RequestListener: Send + Sync + 'static {
    /// Runs as the request begins, before Bails reads it: `request` takes values for its extensions and spans for the
    /// rest of it. An error answers the request as that error. Does nothing by default.
    fn begun<'a>(&'a self, request: &'a mut RequestBegun<'_>) -> BoxFuture<'a, Result<()>> {
        let _ = request;
        Box::pin(ready(Ok(())))
    }

    /// Runs once Bails knows what the request is for, [`request.resolved()`](RequestInfo::resolved). Does nothing by
    /// default.
    fn resolved(&self, request: &RequestInfo<'_>) {
        let _ = request;
    }

    /// Runs once the request's work succeeded, before Bails writes the page's new version, the session and the pushes:
    /// an error is answered as a handler's, and nothing of the request is kept. Does nothing by default.
    fn completing<'a>(&'a self, request: &'a RequestInfo<'_>) -> BoxFuture<'a, Result<()>> {
        let _ = request;
        Box::pin(ready(Ok(())))
    }

    /// Runs when the request failed, before it is answered. Does nothing by default.
    fn failed(&self, request: &RequestInfo<'_>, failure: &FailureInfo<'_>) {
        let _ = (request, failure);
    }

    /// The answer to the failed request in place of the error page; `None`, the default, leaves it to the next
    /// listener, and at last to the error pages.
    fn map_failure(&self, request: &RequestInfo<'_>, failure: &FailureInfo<'_>) -> Option<Mapped> {
        let _ = (request, failure);
        None
    }

    /// Runs once the request is answered and its session written. Does nothing by default.
    fn ended<'a>(&'a self, request: &'a RequestInfo<'_>, end: &'a RequestEnd) -> BoxFuture<'a, ()> {
        let _ = (request, end);
        Box::pin(ready(()))
    }
}

/// What a request is for, as Bails resolved it: names only, never the values of its URL, its form or its state.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Resolved {
    /// A visit to a page, or a version of its state shown again.
    Page {
        /// The page's type, as Rust names it.
        page: &'static str,
        /// The path the page is mounted at, as written: `/customers/{id}`.
        route: Arc<str>,
    },
    /// An event sent to a page's component, by Ajax, over the socket, or without JavaScript.
    Event {
        /// The page's type.
        page: &'static str,
        /// The path the page is mounted at.
        route: Arc<str>,
        /// The component: `form:save`.
        component: ComponentPath,
        /// The event: `submit`.
        event: String,
    },
    /// A component's resource (#27).
    ComponentResource {
        /// The page's type.
        page: &'static str,
        /// The path the page is mounted at.
        route: Arc<str>,
        /// The component.
        component: ComponentPath,
        /// The resource's name.
        resource: String,
    },
    /// A mounted resource (#26).
    Resource {
        /// The resource's type.
        resource: &'static str,
        /// The path it is mounted at.
        route: Arc<str>,
    },
    /// A download's one-time URL (#179), which a resource answers.
    Download,
    /// One of Bails' assets, as the JavaScript client (#61).
    Asset,
    /// A page's stream of pushes (#13).
    Push,
    /// A page's socket (#14).
    Socket,
    /// The cookies a socket's answer set, as the page sets them (#14).
    SocketCookies,
    /// A report of the Content Security Policy (#183).
    CspReport,
    /// Nothing is mounted at the request's path.
    NotFound,
}

/// What a [`RequestListener`] sees of a request: what it is for, its method, its headers but those that carry
/// credentials, and its extensions.
pub struct RequestInfo<'r> {
    parts: &'r Parts,
    resolved: &'r Resolved,
    socket: bool,
    routes: &'r Routes,
}

impl<'r> RequestInfo<'r> {
    pub(crate) fn new(parts: &'r Parts, resolved: &'r Resolved, socket: bool, routes: &'r Routes) -> Self {
        Self {
            parts,
            resolved,
            socket,
            routes,
        }
    }

    /// What the request is for.
    pub fn resolved(&self) -> &'r Resolved {
        self.resolved
    }

    /// The request's method; `POST` for an event over the socket.
    pub fn method(&self) -> &'r Method {
        &self.parts.method
    }

    /// Whether the request is an Ajax one, from the client or over a page's socket.
    pub fn is_ajax(&self) -> bool {
        is_ajax(self.parts)
    }

    /// Whether the request is a message over a page's socket (#14).
    pub fn over_socket(&self) -> bool {
        self.socket
    }

    /// The request's header `name`, but never those that carry credentials: `Cookie`, `Authorization`,
    /// `Proxy-Authorization`, `Bails-Token` and `Bails-State`, as
    /// [`CurrentRequest::header`](crate::current::CurrentRequest::header).
    pub fn header(&self, name: &str) -> Option<&'r HeaderValue> {
        header(self.parts, name)
    }

    /// The request's headers, but those that carry credentials.
    pub fn headers(&self) -> impl Iterator<Item = (&'r HeaderName, &'r HeaderValue)> {
        self.parts.headers.iter().filter(|(name, _)| !is_credential(name))
    }

    /// The value of type `T` in the request's extensions: what a layer,
    /// [`AppBuilder::extension`](crate::AppBuilder::extension) or a listener's [`begun`](RequestListener::begun) put
    /// there.
    pub fn extension<T: Send + Sync + 'static>(&self) -> Option<&'r T> {
        self.parts.extensions.get::<T>()
    }

    /// The bookmarkable URL of page `P` with `params`, for a [`Mapped::Redirect`].
    pub fn url_of<P: DataPage>(&self, params: &P::Params) -> Result<String> {
        self.routes.url_of::<P>(params)
    }

    /// The URL of resource `R` with `params`.
    pub fn url_of_resource<R: Resource>(&self, params: &R::Params) -> Result<String> {
        self.routes.url_of_resource::<R>(params)
    }
}

impl fmt::Debug for RequestInfo<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RequestInfo")
            .field("method", self.method())
            .field("resolved", self.resolved)
            .field("ajax", &self.is_ajax())
            .field("socket", &self.socket)
            .finish_non_exhaustive()
    }
}

/// What a [`RequestListener`] gets as a request begins: its method and headers to read, its extensions to add to, and
/// the spans the rest of the request runs in.
pub struct RequestBegun<'r> {
    parts: &'r mut Parts,
    socket: bool,
    spans: &'r mut Vec<tracing::Span>,
}

impl<'r> RequestBegun<'r> {
    pub(crate) fn new(parts: &'r mut Parts, socket: bool, spans: &'r mut Vec<tracing::Span>) -> Self {
        Self { parts, socket, spans }
    }

    /// The request's method.
    pub fn method(&self) -> &Method {
        &self.parts.method
    }

    /// Whether the request is an Ajax one.
    pub fn is_ajax(&self) -> bool {
        is_ajax(self.parts)
    }

    /// Whether the request is a message over a page's socket (#14).
    pub fn over_socket(&self) -> bool {
        self.socket
    }

    /// The request's header `name`, but never those that carry credentials, as [`RequestInfo::header`].
    pub fn header(&self, name: &str) -> Option<&HeaderValue> {
        header(self.parts, name)
    }

    /// The value of type `T` in the request's extensions.
    pub fn extension<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.parts.extensions.get::<T>()
    }

    /// Puts `value` into the request's extensions, where pages, handlers, resources and the listeners find it, in place
    /// of one of the same type.
    pub fn insert_extension<T: Clone + Send + Sync + 'static>(&mut self, value: T) {
        self.parts.extensions.insert(value);
    }

    /// Runs the rest of the request in `span`: inside the spans of the listeners added before, outside those of the
    /// listeners added after.
    pub fn instrument(&mut self, span: tracing::Span) {
        self.spans.push(span);
    }
}

/// How a request failed, as [`RequestListener::failed`] and [`RequestListener::map_failure`] see it.
#[derive(Debug)]
pub struct FailureInfo<'r> {
    pub(crate) kind: ErrorKind,
    pub(crate) status: StatusCode,
    pub(crate) details: Option<&'r str>,
    pub(crate) panic: bool,
}

impl FailureInfo<'_> {
    /// The kind of the error.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The status the error page would have.
    pub fn status(&self) -> StatusCode {
        self.status
    }

    /// The error's message and causes, or the panic's message and location: only in
    /// [`Mode::Development`](crate::Mode::Development), never in production.
    pub fn details(&self) -> Option<&str> {
        self.details
    }

    /// Whether the request panicked (#156).
    pub fn is_panic(&self) -> bool {
        self.panic
    }
}

/// How a [`RequestListener::map_failure`] answers a failed request.
#[derive(Debug)]
#[non_exhaustive]
pub enum Mapped {
    /// Sends the browser to this URL: with a `303`, or, to an Ajax request, with its answer. A page's URL is
    /// [`RequestInfo::url_of`].
    Redirect(String),
    /// Answers with this, with its own status, which [`Answer::with_status`] sets.
    Answer(Answer),
}

/// How a request ended, as [`RequestListener::ended`] sees it.
#[derive(Clone, Debug)]
pub struct RequestEnd {
    pub(crate) status: StatusCode,
    pub(crate) duration: Duration,
    pub(crate) outcome: Outcome,
}

impl RequestEnd {
    /// The answer's status.
    pub fn status(&self) -> StatusCode {
        self.status
    }

    /// How long the request took, from before its `begun` to its answer, its body aside.
    pub fn duration(&self) -> Duration {
        self.duration
    }

    /// Whether what the request did was kept.
    pub fn outcome(&self) -> Outcome {
        self.outcome
    }
}

/// Whether what a request did was kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Outcome {
    /// Answered with a success or a redirect: what it did is kept.
    Kept,
    /// Refused: a bad request, a page or resource not found, a page expired, a request forbidden, or answered by its
    /// resource with such a status. Nothing it did is kept.
    Refused,
    /// Failed with an error, `completing`'s among them. Nothing it did is kept.
    Failed,
    /// Panicked (#156). Nothing it did is kept.
    Panicked,
}

impl Outcome {
    /// The outcome of a request that failed with `status`, or was answered with it, `kept` or not, after a `panic`.
    fn of(status: StatusCode, kept: bool, panic: bool) -> Self {
        if kept {
            Self::Kept
        } else if panic {
            Self::Panicked
        } else if status.is_client_error() {
            Self::Refused
        } else {
            Self::Failed
        }
    }
}

/// A listener of the URLs Bails writes for pages and mounted resources: see [URLs](self#urls).
///
/// A closure `Fn(&mut MappedUrl<'_>) -> Result<()>` is one. An error fails what writes the URL, as an error of the
/// application's code.
///
/// ```
/// use bails::App;
///
/// // Every page's URL carries the tenant, so a bookmark, a link and the address bar keep it.
/// let app = App::builder()
///     .url_listener(|url: &mut bails::lifecycle::MappedUrl<'_>| {
///         if url.page().is_some() {
///             url.set("tenant", "acme")?;
///         }
///         Ok(())
///     })
///     .build();
/// ```
pub trait UrlListener: Send + Sync + 'static {
    /// Sees `url`, and may change its query.
    fn url_mapped(&self, url: &mut MappedUrl<'_>) -> Result<()>;
}

impl<F> UrlListener for F
where
    F: Fn(&mut MappedUrl<'_>) -> Result<()> + Send + Sync + 'static,
{
    fn url_mapped(&self, url: &mut MappedUrl<'_>) -> Result<()> {
        self(url)
    }
}

/// A URL Bails writes for a page or a mounted resource, which a [`UrlListener`] sees: its path, fixed, and its query,
/// which it may change but for Bails' own parameters.
#[derive(Debug)]
pub struct MappedUrl<'a> {
    page: Option<&'static str>,
    resource: Option<&'static str>,
    route: &'a str,
    path: &'a str,
    query: Vec<(String, String)>,
}

impl<'a> MappedUrl<'a> {
    pub(crate) fn new(
        target: (Option<&'static str>, Option<&'static str>),
        route: &'a str,
        path: &'a str,
        query: Vec<(String, String)>,
    ) -> Self {
        Self {
            page: target.0,
            resource: target.1,
            route,
            path,
            query,
        }
    }

    /// The type of the page the URL is for; `None` for a resource.
    pub fn page(&self) -> Option<&'static str> {
        self.page
    }

    /// The type of the resource the URL is for; `None` for a page.
    pub fn resource(&self) -> Option<&'static str> {
        self.resource
    }

    /// The path the page or resource is mounted at, as written: `/customers/{id}`.
    pub fn route(&self) -> &str {
        self.route
    }

    /// The URL's path: `/customers/42`.
    pub fn path(&self) -> &str {
        self.path
    }

    /// The URL's query, its parameters in order.
    pub fn query(&self) -> &[(String, String)] {
        &self.query
    }

    /// The value of the query's parameter `name`, its first.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, value)| value.as_str())
    }

    /// Sets the query's parameter `name` to `value`, in place of those it had. An error of kind
    /// [`Internal`](ErrorKind::Internal) for Bails' own parameters, `s`, `e` and `r`, which the URL does not have yet.
    pub fn set(&mut self, name: &str, value: impl Into<String>) -> Result<()> {
        refuse_reserved(name)?;
        let value = value.into();
        match self.query.iter().position(|(n, _)| n == name) {
            Some(first) => {
                self.query[first].1 = value;
                let mut index = 0;
                self.query.retain(|(n, _)| {
                    index += 1;
                    index - 1 == first || n != name
                });
            }
            None => self.query.push((name.to_owned(), value)),
        }
        Ok(())
    }

    /// Removes the query's parameter `name`. An error for Bails' own parameters, as [`set`](Self::set).
    pub fn remove(&mut self, name: &str) -> Result<()> {
        refuse_reserved(name)?;
        self.query.retain(|(n, _)| n != name);
        Ok(())
    }

    /// The URL, its path and its query.
    pub(crate) fn url(&self) -> String {
        if self.query.is_empty() {
            return self.path.to_owned();
        }
        let query = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(&self.query)
            .finish();
        format!("{}?{query}", self.path)
    }
}

fn refuse_reserved(name: &str) -> Result<()> {
    if is_reserved(name) {
        return Err(Error::new(
            ErrorKind::Internal,
            format!("the parameter `{name}` is Bails' own: a URL listener cannot change it"),
        ));
    }
    Ok(())
}

fn is_ajax(parts: &Parts) -> bool {
    parts.headers.get(AJAX_HEADER).is_some_and(|value| value == "1")
}

fn header<'p>(parts: &'p Parts, name: &str) -> Option<&'p HeaderValue> {
    let name = HeaderName::from_bytes(name.as_bytes()).ok()?;
    if is_credential(&name) {
        return None;
    }
    parts.headers.get(name)
}

/// When a request began, and whether over a page's socket, for the listeners that follow it, and whether their
/// `begun` let it go on.
pub(crate) struct Begun {
    started: Instant,
    socket: bool,
    pub(crate) result: Result<()>,
}

impl Begun {
    pub(crate) fn new(started: Instant, socket: bool, result: Result<()>) -> Self {
        Self {
            started,
            socket,
            result,
        }
    }

    /// What the listeners follow of the request, which Bails resolved to `resolved`, and their `begun`'s error.
    pub(crate) fn tracked(self, resolved: Resolved) -> (Tracked, Result<()>) {
        let tracked = Tracked {
            resolved,
            started: self.started,
            socket: self.socket,
            completed: AtomicBool::new(false),
            kept: AtomicBool::new(false),
            panicked: AtomicBool::new(false),
            failure: AtomicU16::new(0),
        };
        (tracked, self.result)
    }
}

/// What an application's request listeners follow of a request, kept with it.
pub(crate) struct Tracked {
    pub(crate) resolved: Resolved,
    started: Instant,
    pub(crate) socket: bool,
    /// Whether the listeners' `completing` ran.
    pub(crate) completed: AtomicBool,
    /// Whether what the request did is kept, as its session.
    pub(crate) kept: AtomicBool,
    /// Whether it panicked (#156).
    pub(crate) panicked: AtomicBool,
    /// The status of its failure, 0 when it did not fail: an Ajax request for a page whose state is gone fails with
    /// `410`, and is answered with `200` and `reload`.
    pub(crate) failure: AtomicU16,
}

impl Tracked {
    /// Takes the answer with `status` of a request at one of Bails' own paths, which has no failure but its status:
    /// kept when it is no error.
    pub(crate) fn ended_with(&self, status: StatusCode) {
        self.kept.store(status.as_u16() < 400, Ordering::Relaxed);
    }

    /// How the request answered with `status` ended.
    pub(crate) fn end(&self, status: StatusCode) -> RequestEnd {
        let failed = StatusCode::from_u16(self.failure.load(Ordering::Relaxed)).unwrap_or(status);
        RequestEnd {
            status,
            duration: self.started.elapsed(),
            outcome: Outcome::of(
                failed,
                self.kept.load(Ordering::Relaxed),
                self.panicked.load(Ordering::Relaxed),
            ),
        }
    }
}

/// Marks a request made of a message over a page's socket (#14).
#[derive(Clone, Copy, Debug)]
pub(crate) struct OverSocket;
