//! The application as a `tower` service over the `http` crate's types, so the core depends on no particular server
//! (#6). `bails-axum` mounts it in Axum (#7), and `bails-test` drives it in memory (#8).
//!
//! # URLs
//!
//! A page is mounted at a path such as `/customers/{id}`; its `{…}` segments and its query are its typed
//! [`Params`](crate::Page::Params). A fresh visit to that URL, the page's bookmarkable URL, makes a new instance of
//! the page with [`Page::init`](crate::Page::init), stores its state and renders it. A [`DataPage`] loads its data for
//! each request, after the state is there, and never stores it (#29).
//!
//! The query parameters `s`, `e` and `r` are Bails' own, so a page's parameters cannot be named so:
//!
//! - `s` holds the token of a stored version of the page's state: `/customers/42?s=7f3a.4`. Such a URL shows that
//!   version again, so reloading and the back button show what the user saw. The page's events bring it with the id of
//!   the page's render, `7f3a.4~<render>` (see [Renders](#renders)).
//! - `e` names a component and an event: `/customers/42?e=form:save.submit`. Events come by `POST`, from the
//!   page's own site (`Origin`), with the session's request token (`bails-token`) and the token of the page's state
//!   (`bails-state`) in the form body: the client's requests, and a form's post without it, whose hidden fields hold
//!   the tokens. The handler changes the state, which is stored as a new version of the page, and the answer sends the
//!   browser there with a `303` (post/redirect/get), or to the page the handler chose. A link's click comes by `GET`
//!   too, without the client (#131): `/customers/42?s=7f3a.4~<render>&e=next.click~<key>`, the URL of its `href`, whose key, made
//!   for the session, the page and the event, stands for the request token, from the page's own site and never from a
//!   prefetch. `docs/ajax-protocol.md` says how pages work without the client.
//! - `r` names a component and one of its resources (#27): `/customers/42?s=7f3a.4&r=orders.rows`, the URL that
//!   [`RenderContext::resource_url`](crate::RenderContext::resource_url) writes, which
//!   [`Component::on_resource`](crate::Component::on_resource) answers, as a mounted resource answers. The request
//!   must bring the page's session, and the component and its parents must be visible and enabled. By `GET` it reads
//!   the version of the state that `s` names and changes nothing. By `POST`, as an upload, it comes from the page's
//!   own site with the session's request token, as an event does (in the `Bails-Token` header or the form's
//!   `bails-token`); the state it changes is stored as a new version of the page, whose token, with a new render's
//!   id, the answer carries in the `Bails-State` header. It makes no session, and its errors are answered as a mounted
//!   resource's.
//!
//! # Renders
//!
//! Each render of a page has an id (#176), when it was made and random bits, signed for the session with the
//! application's secret, which the page's events bring with the version's token: the page's `bails-state`, its forms'
//! hidden fields, its links' `s` and each Ajax answer's `state`. The address bar and the resources' URLs hold the
//! version's token alone. Before an event's handler runs, once the id, the request token or the link's key, and the
//! event's component were checked, the application spends the render, with the [store](crate::StateStore::spend) or,
//! for a store that does not spend renders, as a [`SealedStore`](crate::SealedStore), in this server's memory, or in
//! the [`SpentSet`] the servers share ([`AppBuilder::spent_set`], #198):
//!
//! - The render's first event runs, and its version takes a number higher than every one of the page's, so the
//!   versions two renders of one version make, after the back button or in two tabs, never overwrite each other.
//! - A later event of the render, a double submit, a link followed twice, an Ajax event sent again, runs no handler: it
//!   waits for what the first made, for up to the [stale wait](AppBuilder::stale_wait), and the browser goes there, or
//!   to where the first's handler sent it, another site included. Should the first take longer, the browser goes to a
//!   copy of the page as it was, with a warning that the earlier request is still being processed (the text
//!   `still-processing`, which the application's [texts](AppBuilder::texts) may give in each language). A link
//!   followed again later, while its render is kept, goes where it went the first time; and without the client, the
//!   next click on a page that stayed for a download (#179) goes to the version the download's event made.
//! - A failed event runs again only when nothing of its handler was saved. Should the first fail before it saved its
//!   version, in its handler or before it, with an error, a panic or a refused input, the page as it was is saved as
//!   its version, marked as failed, which a later event of the render finds at once: it runs, as a try again, and its
//!   version takes that one's place, so the page goes on after the error as before, by Ajax too. Only a submit with
//!   files sent again, which stopped before its files, goes to the page as it was. Should the first fail after it saved
//!   its version, as while its Ajax answer is made, its handler's work is done, its side effects too: the render stays
//!   spent, and its next event goes to that version, which the browser loads whole.
//! - An event whose handler left the page's state as it was and told nothing, on a page that shows no message, saves
//!   no version (#218): the store [keeps](crate::StateStore::keep) the one it came from, as if it had just been saved,
//!   so a page whose timer ticks on a state that does not change neither fills the store nor sees its version expire;
//!   the answer goes on with that version's token and a render of its own, and the render's later events go to that
//!   version, as to what its first event made. After a login, a logout or a change of the language, or an event that
//!   sends the browser elsewhere, a version is saved as for any other.
//! - A render's id that is missing, forged or of another session has expired (`410`, or `reload` to the client), as a
//!   page whose session a login in another tab renewed. So has a render that may have been forgotten (#218): one made
//!   longer than the [state's time to live](AppBuilder::state_ttl) ago, or later than that from now, or one not
//!   remembered made no later than the newest render forgotten for their number, of its page in the store; or, in this
//!   server's memory, of its page, of a page of its session the server no longer remembers, or, past 10 000 sessions
//!   forgotten whole, of any. A version an event left as it was may be kept longer than its renders are remembered:
//!   none of them runs again.
//!
//! This guards against double submits, not against replays: the spent renders kept are bounded, a page's last 64 in
//! the stores, and with a store that does not spend them, each session's last 16 and 10 000 in all, in each server's
//! memory, where another server does not find them, unless the servers share a [`SpentSet`], which
//! keeps each for the state's time to live. Requests from other sites are refused by the request token, the links'
//! keys, the checks of `Origin` and `Sec-Fetch-Site`, and the session cookie's `SameSite`.
//!
//! With a [`SpentSet`] (#198), the first event of a render marks it there, in one step all the
//! servers see, and notes there the token of the version it made, or else the address its handler sent the browser
//! to, when it is no larger than 2 KiB; a later event of the render, on any server, looks there for it, a few times a
//! second, up to the stale wait, as at most 64 requests of each server do at once; the others look once. The set gets
//! the render's mark, derived from the render, its page and its session with the application's secret, and the note
//! sealed with a key derived from it: no session, no page, no state. A note that does not open is ignored, and
//! logged. A set that cannot spend refuses the event, whose handler does not run, with the error page, which in
//! [`Mode::Production`] tells nothing of the set; one that cannot note is logged, and the render's later events go to
//! the page as it was. The numbers of the versions stay each server's, so two servers may give two versions of one
//! page the same number: a store in the page keeps each in its own token, never under its number, so neither takes the
//! other's place.
//!
//! # Ajax
//!
//! The JavaScript client sends the events with the header `Bails-Ajax: 1`, and the answers are JSON
//! ([`AjaxResponse`], `docs/ajax-protocol.md`). When the handler [adds](crate::EventContext::add) components, or
//! otherwise keeps the page, the answer holds the new version's state token and URL and the components added, each
//! rendered alone from the changed state, with the data of a [`DataPage`] loaded again for it (#10). Otherwise it
//! sends the browser to the new version, as the `303` does. An Ajax event for a state that is gone is answered with
//! `reload`, and other errors with their status and a line of text, which in [`Mode::Development`] holds the details.
//!
//! A page whose state is gone, expired or evicted, answers with the "page expired" page, which links to the page's
//! bookmarkable URL to start again; or, with [`AppBuilder::expired_pages`], starts again from its URL's parameters
//! (#184), as [`ExpiredPages::Recreate`] says. Its events never run. Every error page links to the application's
//! [home page](AppBuilder::home) too, when it has one (#184). The error pages can be replaced with
//! [`AppBuilder::error_pages`].
//!
//! Files, images, downloads and JSON are [resources](crate::resource) mounted at paths of their own, in the same
//! table as the pages, with [`AppBuilder::mount_resource`] (#26). A resource makes no session, and its errors are
//! answered with the error pages to a request that accepts HTML, and with plain text to the others.
//!
//! Each request has its session (#28): its id, in the `bails-session` cookie, binds the pages' states and the request
//! token to the browser, and what the session keeps is read from its store before the request is handled, and
//! written after a successful answer, when it changed.
//!
//! Code a request runs that is given no context reads the request with [`bails::current`](mod@crate::current) (#187).
//!
//! # Panics
//!
//! A panic while a request is answered (#156), in a page's `init`, `load` or `build`, in rendering, in a handler, an
//! [`on_topic`](crate::ComponentExt::on_topic) handler included, in an [Ajax request listener](crate::listener), or in a
//! resource, mounted or a component's, is answered as an internal error: a `500` with the
//! [error page](AppBuilder::error_pages), with plain text to an Ajax request, which the client turns into
//! `bails:error`, and as a resource's errors to a resource's request. Over a page's socket (#14), the event gets the
//! frame of a failed call, and the socket stays open for the next. In [`Mode::Development`] the error page and the Ajax
//! text show the panic's message and location, escaped as any text; in production, never.
//!
//! Nothing of a request that panicked leaves the server but that answer: the page's state it changed is not stored,
//! so the page goes on from the version it had, as after a refused event, and its next event runs (#176); the session
//! it changed is not kept; and what its handler [pushed](crate::EventContext::push) is not sent. Only a panic while the
//! Ajax answer of a page that stays is made, after its handler, comes after the new version was stored and its pushes
//! were sent: in its data loaded again, in an Ajax request listener or in the components it renders. The page never
//! gets that version's token, but its next event goes to that version (#176), which the browser loads whole.
//!
//! The panic is logged once, with `tracing::error!`: the page's type, the path it is mounted at, the component and
//! the event or the resource, the panic's message and location, and its backtrace when `RUST_BACKTRACE` asks for one;
//! never the request's URL, its session, its state, its cookies or its form's values. For the location, the first
//! application built installs a panic hook, once per process, before the one it finds: for a panic Bails catches, it
//! calls the hook before it only when the application asks with [`AppBuilder::forward_panics`], as an error
//! reporter's hook needs; for any other, it calls the hook before it alone. A panic in a task the request spawned is
//! not the request's: Bails does not catch it.
//!
//! A program built with `panic = "abort"` catches no panic: it ends at the first.
//!
//! The paths under `/_bails/` are Bails' own, for its [assets](mod@crate::asset), each at a URL with a hash of its content,
//! kept by browsers for a year: the JavaScript client, at [`client_url`](crate::ajax::client_url),
//! `/_bails/client-<hash>.js`, which every page's `<head>` loads after the meta elements of its tokens, and those that
//! crates built on Bails add with [`AppBuilder::asset`], such as the scripts and style sheets of their components.

pub(crate) mod base;
pub(crate) mod client;
mod connections;
mod csp_reports;
mod debug;
mod detach;
mod development;
pub(crate) mod document;
mod downloads;
mod errors;
pub(crate) mod expired;
mod hooks;
mod host;
mod leaving;
pub(crate) mod live_reload;
mod multipart;
mod noscript;
pub(crate) mod pages;
pub(crate) mod panics;
pub(crate) mod prefix;
pub(crate) mod provider;
pub(crate) mod push;
mod renders;
pub(crate) mod resources;
pub(crate) mod routes;
mod running;
pub(crate) mod sealed_urls;
pub(crate) mod security;
mod session_change;
mod session_end;
pub(crate) mod sites;
pub(crate) mod socket;
mod stateless;
mod tabs;
pub(crate) mod updates;
mod upload_status;
mod url_params;

use std::any::TypeId;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use crate::clock::Instant;

use bytes::Bytes;
use http::header::{
    ACCEPT, ACCEPT_LANGUAGE, ALLOW, CACHE_CONTROL, CONTENT_TYPE, LOCATION, REFERRER_POLICY, RETRY_AFTER, SET_COOKIE,
};
use http::request::Parts;
use http::{HeaderMap, HeaderValue, Method, Request, Response, StatusCode};
use http_body_util::LengthLimitError;
use tower_service::Service;

pub use detach::Detach;
pub use development::{ClientAddress, PeerAddress};
pub use document::Document;
pub(crate) use errors::ShownError;
pub use errors::{AjaxErrors, DefaultErrorPages, ErrorPage, ErrorPages};
pub use expired::ExpiredPages;
use expired::Restarted;
pub use host::PageHost;
use pages::PageType;
use panics::Panic;
#[doc(hidden)]
pub use provider::ProvidedUrl;
use provider::{AskedAt, Provided, ProviderType};
pub use provider::{PageProvider, ProvidedPage};
use resources::ResourceType;
use routes::{EVENT_PARAM, MountId, RESOURCE_PARAM, Route, Routes, STATE_PARAM, Target};
#[doc(hidden)]
pub use session_change::SessionChange;
pub use tabs::DuplicateTabs;
use tabs::Tabs;

use crate::access::{self, AccessRule, Requested, SignInPage};
use crate::ajax::{
    AJAX_HEADER, BESIDE_FIELD, DOWNLOAD_PATH, ERROR_PATH, FORK_FIELD, LEAVING_FIELD, LEAVING_ID_FIELD,
    LINK_KEY_SEPARATOR, STATE_FIELD, TAB_FIELD, TOKEN_FIELD, UPLOAD_PATH,
};
use crate::announce::AppListener;
use crate::asset::{Asset, AssetNeeds, Assets, Bundle, Minifier};
use crate::cookie::{self, AnswerCookies, LanguageCookie};
use crate::current::{self, Answering, Scope};
use crate::form::room::{Room, UploadRoom};
use crate::form::{Brought, FileParts, FormLimits, TempStore};
use crate::head::{GlobalHeadItem, HeadDecorator, PageHead};
use crate::headers::{AnsweredPages, Csp, CspNonce, PagePolicy, REPORT_PATH, SecurityHeaders};
use crate::https::{self, Https, OverHttps};
use crate::lifecycle::{
    ApplicationListener, Begun, ComponentListener, ConfigureListener, ConnectionListener, Mapped, Named, OverSocket,
    PageListener, RequestListener, Resolved, SessionListener, Tracked, Unmatched, UrlListener,
};
use crate::listener::AjaxRequestListener;
use crate::push::{MemoryPushBus, PUSH_PATH, Push, PushBus, Pushed, Pusher};
use crate::request_body;
use crate::session::{
    Answered, RequestSession, SESSION_FORMAT, SESSION_PATH, SessionCell, SessionCookies, SessionType, SessionTypes,
    Sessions, SignInStore, SignIns,
};
use crate::socket::{COOKIE_PATH, SOCKET_PATH};
use crate::state::{PAGE_STATE_FORMAT, SPENT_MARK_FORMAT};
use crate::text::{SharedTexts, Shelf};
use crate::{
    AjaxResponse, Body, BoxError, BoxFuture, ComponentPath, DataPage, Error, ErrorKind, Event, EventContext,
    InstanceId, Language, MemorySessionStore, MemoryStore, Mode, Params, ReadSession, Resource, Result, SessionData,
    SessionId, SessionKey, SessionRenewal, SessionStore, SpentSet, StateKey, StateStore, StateToken, StoredState,
    TabId, Texts,
};
use base::BasePath;
use csp_reports::CspReports;
use live_reload::LiveReload;
pub use session_end::SessionEndGuard;
use session_end::{SessionEndPage, SessionEndPush};
use url_params::Written;

use crate::stats::{Counting, RequestStats, StatsSnapshot};
use push::Hub;

/// How many seconds a request refused with 503 ([`ErrorKind::Unavailable`]) is told to wait before it tries again.
const RETRY_AFTER_SECONDS: u16 = 5;

/// A Bails application: its pages, its state and session stores and its mode, served as a `tower::Service`.
///
/// It answers every request it gets: pages, events, mounted resources, its own resources such as the JavaScript
/// client, and its error pages. It never fails as a service: errors become error pages. Clones are cheap and share
/// everything, as servers need.
#[derive(Clone)]
pub struct App {
    inner: Arc<Inner>,
}

impl App {
    pub(crate) fn of(inner: Arc<Inner>) -> Self {
        Self { inner }
    }

    /// Starts building an application.
    pub fn builder() -> AppBuilder {
        AppBuilder::default()
    }

    /// How the application runs.
    pub fn mode(&self) -> Mode {
        self.inner.mode
    }

    /// The base path the application is served under (#199), as [`AppBuilder::base_path`] gave it: `/shop`; `None` at
    /// the site's root.
    pub fn base_path(&self) -> Option<&str> {
        self.inner.base.as_ref().map(BasePath::as_str)
    }

    /// How long a request's body may stop coming, as [`AppBuilder::body_idle_timeout`] said; [`Duration::ZERO`] for as
    /// long as the server lets the connection live. For a server's adapter whose server reads some of a body first.
    pub fn body_idle_timeout(&self) -> Duration {
        self.inner.body_idle_timeout
    }

    /// Whether the requests come without the [base path](Self::base_path), which a proxy removed (#330), as
    /// [`AppBuilder::base_path_stripped`] said; `false` without a base path.
    pub fn base_path_stripped(&self) -> bool {
        self.inner.base.is_some() && self.inner.base_stripped
    }

    /// The path within the application of `path`, the path of a request as the application gets it: `/orders` for
    /// `/shop/orders` under the [base path](Self::base_path) `/shop`, and `None` when it is not below it; `path` itself
    /// without a base path, or when the requests [come without it](Self::base_path_stripped). For what serves the
    /// application, to tell Bails' own paths, as
    /// [`SOCKET_PATH`].
    pub fn path_within<'p>(&self, path: &'p str) -> Option<&'p str> {
        self.inner.path_within(path)
    }

    /// The name of the cookie of the session's id (#236): `__Host-bails-session` in production and `bails-session` in
    /// development, with the [base path](AppBuilder::base_path) after a `.` (#199): `__Host-bails-session.shop`. For
    /// tools and tests, such as the tester, that read or send it.
    pub fn session_cookie_name(&self) -> &str {
        self.inner.sessions.id_cookie()
    }

    /// The session of a request the application does not answer, from its `headers` (#1392): for the routes and the
    /// middleware beside it, which learn from it who is signed in. `None` for a request with no session the store keeps
    /// data of, an expired one, or a cookie the application did not sign.
    ///
    /// `renewal` says whether the read keeps the session from its
    /// [idle timeout](AppBuilder::session_idle_timeout), as a request of a page does.
    ///
    /// The data is a copy: a change to it is not kept. A route that changes something on the strength of the session
    /// must check itself that the request comes from the application's own origin, by its `Origin` header or a token of
    /// its own: the browser may send the session's cookie with a request another site made, and only the events of
    /// Bails' pages are checked by their token.
    ///
    /// An error when the store fails, which says nothing of who is signed in, and one of kind
    /// [`Internal`](ErrorKind::Internal) when `S` is not the application's [session data](AppBuilder::session).
    pub async fn read_session<S: SessionData>(
        &self,
        headers: &HeaderMap,
        renewal: SessionRenewal,
    ) -> Result<Option<ReadSession<S>>> {
        self.inner.sessions.read(headers, renewal).await
    }

    /// What the application is made of, for the tests of what reads it.
    #[cfg(test)]
    pub(crate) fn inner(&self) -> &Arc<Inner> {
        &self.inner
    }

    /// The bookmarkable URL of page `P` with `params`, a path with its query: `/customers/42?tab=orders`, and
    /// `/shop/customers/42?tab=orders` under the [base path](AppBuilder::base_path) `/shop` (#199). For tests and
    /// tools, such as the tester (#8); a handler sends the browser to another page with
    /// [`EventContext::redirect`](crate::EventContext::redirect).
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when `P` is not mounted or `params` do not fit its path.
    pub fn url_of<P: DataPage>(&self, params: &P::Params) -> Result<String> {
        self.inner.routes.url_of::<P>(params)
    }

    /// Checks every `bails:page` of the program's templates (#159), so a test finds a link the pages' renders would
    /// fail at: an error of kind [`Internal`](ErrorKind::Internal) with each whose name no page of the application has
    /// ([`AppBuilder::mount_named`]), or whose parameters do not fit the page. The templates are those of the program
    /// the check runs in, such as the test's.
    pub fn check_page_links(&self) -> Result<()> {
        match self.inner.routes.broken_links() {
            broken if broken.is_empty() => Ok(()),
            broken => Err(Error::new(ErrorKind::Internal, broken.join("\n"))),
        }
    }

    /// The URL of resource `R` with `params`, a path with its query: `/files/report.pdf?version=2` (#26). Handlers and
    /// components have it too: [`EventContext::url_of_resource`](crate::EventContext::url_of_resource) and
    /// [`RenderContext::url_of_resource`](crate::RenderContext::url_of_resource).
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when `R` is not mounted or `params` do not fit its path.
    pub fn url_of_resource<R: Resource>(&self, params: &R::Params) -> Result<String> {
        self.inner.routes.url_of_resource::<R>(params)
    }

    /// The parameters of page `P` that `url`, a path with its query and below the [base path](AppBuilder::base_path)
    /// (#199), carries, as a request for `url` would give them to `P`: Bails' own query parameters (`s`, `e`, `r`) and
    /// the query's values of the path's names are left out. The tester (#8) reads the current page's parameters with
    /// it.
    ///
    /// An error of kind [`NotFound`](ErrorKind::NotFound) when a request for `url` would not go to `P`, and of kind
    /// [`BadRequest`](ErrorKind::BadRequest) when its parameters do not fit [`P::Params`](DataPage::Params).
    pub fn params_of<P: DataPage>(&self, url: &str) -> Result<P::Params> {
        // A URL of the application's begins with its base path (#199).
        let stripped;
        let url = match &self.inner.base {
            None => url,
            Some(base) => {
                let (path, query) = url
                    .split_once('?')
                    .map_or((url, None), |(path, query)| (path, Some(query)));
                let Some(path) = base.strip(path) else {
                    return Err(Error::new(
                        ErrorKind::NotFound,
                        format!("`{url}` is not below the application's base path, `{}`", base.as_str()),
                    ));
                };
                stripped = match query {
                    Some(query) => format!("{path}?{query}"),
                    None => path.to_owned(),
                };
                &stripped
            }
        };
        match url.split_once('?') {
            _ if !self.inner.language_prefix => self.inner.routes.params_of::<P>(url),
            Some((path, query)) => match self.inner.url_language(path) {
                Some((_, path)) => self.inner.routes.params_of::<P>(&format!("{path}?{query}")),
                None => self.inner.routes.params_of::<P>(url),
            },
            None => match self.inner.url_language(url) {
                Some((_, path)) => self.inner.routes.params_of::<P>(&path),
                None => self.inner.routes.params_of::<P>(url),
            },
        }
    }

    /// The URL of the application's [home page](AppBuilder::home) (#184), as the URL listeners map it (#181): `/`, or
    /// `None` when the application has none.
    ///
    /// An error when a URL listener fails.
    pub fn home_url(&self) -> Result<Option<String>> {
        self.inner.routes.home_url()
    }

    /// A copy of the statistics of the application's requests on this server (#184), when it counts them
    /// ([`AppBuilder::request_stats`]); `None` when it does not.
    pub fn request_stats(&self) -> Option<StatsSnapshot> {
        self.inner.request_stats.as_ref().map(RequestStats::snapshot)
    }

    /// What the uploaded files Bails keeps take now of the room the application gives them (#307): the bytes kept, the
    /// limits, the sessions keeping files and the refusals so far; `None` when the application gives them no
    /// [room](AppBuilder::upload_room) or [share per session](AppBuilder::upload_room_per_session).
    pub fn upload_room(&self) -> Option<UploadRoom> {
        self.inner.uploads.room().map(Room::snapshot)
    }

    /// What sends pushes to the pages (#13), from anywhere: a background task, or a request's code, whose extensions
    /// hold it too. A handler pushes with [`EventContext::push`](crate::EventContext::push) instead.
    pub fn pusher(&self) -> Pusher {
        self.inner.pusher.clone()
    }

    /// The application's texts as they are now (#11): those [`AppBuilder::texts`] gave it, or those
    /// [`reload_texts`](Self::reload_texts) read since.
    pub fn texts(&self) -> Arc<Texts> {
        self.inner.texts.texts()
    }

    /// Reads the application's texts again from their sources (#246, #255): the directories of
    /// [`TextsBuilder::dir`](crate::TextsBuilder::dir) as they are now, and the sources added to the builder as they
    /// were. A request answers with the texts it started with to its end; those that start after get the new ones.
    ///
    /// In [`Mode::Development`], a request reads them again by itself when a `.ftl` file of their directories was added,
    /// removed or changed since it looked last, once per [`AppBuilder::poll_interval`] at most.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal), and the texts stay as they were, when the new ones cannot be
    /// read, as [`TextsBuilder::build`](crate::TextsBuilder::build) reports, or when [`Texts::check`] finds a problem
    /// in them that the texts before did not have: a key one language lacks, or a text a template uses that is
    /// missing. An application whose texts are not complete yet still takes changes that make nothing worse.
    ///
    /// It waits for nothing: the texts of an [`AsyncTextSource`](crate::AsyncTextSource) stay as they were last read,
    /// until [`SharedTexts::reload`] reads them again.
    pub fn reload_texts(&self) -> Result<()> {
        self.inner.texts.reload()
    }

    /// The application's texts for a task, which reads them again with [`SharedTexts::reload`] (#1870). A handler finds
    /// it in its request's extensions.
    pub fn shared_texts(&self) -> SharedTexts {
        SharedTexts(Arc::clone(&self.inner.texts))
    }
}

impl fmt::Debug for App {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("App")
            .field("pages", &self.inner.routes)
            .field("mode", &self.inner.mode)
            .finish_non_exhaustive()
    }
}

/// Builds an [`App`].
pub struct AppBuilder {
    routes: Routes,
    /// The home page the application names (#184), found once every page is mounted.
    home: Option<fn(&Routes) -> Result<routes::Home>>,
    store: Option<Box<dyn StateStore>>,
    spent_set: Option<Box<dyn SpentSet>>,
    spent_mark_format: u8,
    mode: Mode,
    development_from_anywhere: bool,
    poll_interval: Duration,
    live_reload: bool,
    /// Whether the client logs the Ajax calls in the browser's console, in development (#184).
    client_log: bool,
    /// Whether the pages show the debug bar, in development (#184).
    debug_bar: bool,
    debug_figures: Vec<debug::Figure>,
    secret: Option<[u8; 32]>,
    previous_secrets: Vec<[u8; 32]>,
    state_ttl: Duration,
    stateless_events_ttl: Duration,
    state_limit: usize,
    page_state_format: u8,
    stale_wait: Duration,
    detached_events: usize,
    body_limit: usize,
    /// How long a request's body may stop coming (#178).
    body_idle_timeout: Duration,
    origins: Vec<String>,
    /// The origins of the other sites the browser may be sent to (#372).
    redirect_origins: Vec<url::Origin>,
    cookie_domains: Vec<String>,
    language_cookie: Option<LanguageCookie>,
    /// Whether a path may begin with one of the texts' languages, `/es/…` (#184).
    language_prefix: bool,
    /// The base path the application is served under (#199), as given, checked at build.
    base_path: Option<String>,
    /// Whether a proxy removes the base path from the requests' paths (#330).
    base_path_stripped: bool,
    error_pages: Option<Box<dyn ErrorPages>>,
    /// The mounted pages for the errors of each kind (#1029), found at build.
    mounted_error_pages: Vec<(ErrorKind, ErrorPageOf)>,
    ajax_errors: AjaxErrors,
    expired_pages: ExpiredPages,
    /// Where the application is reached over HTTPS, and whether every request must come that way (#184).
    https: Option<Https>,
    public_origin: Option<String>,
    /// The pages that must be asked for over HTTPS (#184).
    https_pages: HashSet<TypeId>,
    /// What answers a request for a path nothing is mounted at, before the page not found (#184).
    fallback: Option<Fallback>,
    /// Where a page a second tab shows goes (#180), in the application and for each page that says otherwise.
    duplicate_tabs: DuplicateTabs,
    page_duplicate_tabs: Vec<(TypeId, &'static str, DuplicateTabs)>,
    /// Whether the URLs of every page are sealed (#1145), and the pages whose are.
    seal_urls: bool,
    sealed_pages: Vec<(TypeId, &'static str)>,
    /// Whether the URLs of every resource are sealed (#1308), and the resources whose are.
    seal_resource_urls: bool,
    sealed_resources: Vec<(TypeId, &'static str)>,
    compression: crate::Compression,
    page_compression: Vec<(TypeId, crate::Compression)>,
    /// The pages whose events run on the page started again when its version expired (#1126).
    expired_events: Vec<(TypeId, &'static str)>,
    page_hosts: Vec<TypeId>,
    kept_pages: usize,
    state_per_tab: bool,
    /// Whether the pages tell the user, when JavaScript is off, that they may not work (#835).
    noscript_notice: bool,
    replace_updates: bool,
    veil: Option<crate::ajax::Veil>,
    texts: Texts,
    session_store: Option<Box<dyn SessionStore>>,
    session_type: Option<SessionType>,
    module_sessions: Vec<(&'static str, SessionType)>,
    sign_ins: Option<SignIns>,
    session_idle: Duration,
    session_absolute: Duration,
    session_format: u8,
    assets: Assets,
    extensions: Vec<AddExtension>,
    file_parts: Option<Box<dyn FileParts>>,
    file_limit: u64,
    file_count_limit: usize,
    upload_dir: Option<std::path::PathBuf>,
    upload_memory_limit: usize,
    upload_room: Option<u64>,
    upload_room_per_session: Option<u64>,
    push: PushOptions,
    ajax_listeners: Vec<Box<dyn AjaxRequestListener>>,
    hears: Vec<AppListener>,
    request_listeners: Vec<Box<dyn RequestListener>>,
    session_listeners: Vec<Named<dyn SessionListener>>,
    /// The statistics of the requests, when the application counts them (#184).
    request_stats: Option<RequestStats>,
    application_listeners: Vec<Named<dyn ApplicationListener>>,
    page_listeners: Vec<Named<dyn PageListener>>,
    component_listeners: Vec<Named<dyn ComponentListener>>,
    configure_listeners: Vec<Named<dyn ConfigureListener>>,
    connection_listeners: Vec<Named<dyn ConnectionListener>>,
    session_sweep: Duration,
    /// How long the pages of a session that ended on its own are set aside for its user's next login (#578).
    resumable_pages: Option<Duration>,
    /// The page the browsers of a session that ended on its own go to (#577).
    session_guard: Option<SessionEndGuard>,
    stop_timeout: Duration,
    forward_panics: bool,
    /// Whether each Ajax answer that updates components is announced (#1404).
    announce_ajax_answers: bool,
    security_headers: SecurityHeaders,
    /// What the pages of these types add to the policy for themselves (#1592).
    page_policies: HashMap<TypeId, PagePolicy>,
    head: PageHead,
    bundling: Option<bool>,
    /// Whether head items take their assets' minified forms (#323); by default in production.
    minifying: Option<bool>,
    /// What makes the minified forms of the assets that have none (#323).
    minifier: Option<Box<dyn Minifier>>,
    asset_integrity: bool,
    access_rule: Option<Box<dyn access::Rule>>,
    sign_in_page: Option<SignInUrl>,
}

/// The sign-in page's type, and what writes its URL once every page is mounted (#160).
type SignInUrl = (TypeId, Box<dyn FnOnce(&Routes) -> Result<String> + Send + Sync>);

/// What finds a page for an error once every page is mounted (#1029).
type ErrorPageOf = Box<dyn FnOnce(&Routes) -> Result<routes::Home> + Send + Sync>;

/// What answers a request for a path nothing is mounted at (#184): [`AppBuilder::fallback`].
type Fallback = Box<dyn Fn(Unmatched) -> BoxFuture<'static, Option<Mapped>> + Send + Sync>;

/// How the application pushes to pages (#13).
pub(crate) struct PushOptions {
    pub(crate) bus: Option<Arc<dyn PushBus>>,
    pub(crate) heartbeat: Duration,
    pub(crate) per_session: usize,
    pub(crate) per_server: usize,
    pub(crate) replay: usize,
    /// Whether the pages connect by WebSocket (#14).
    pub(crate) sockets: bool,
    /// How long a page whose connection broke may take to come back before it is told gone (#1596).
    pub(crate) grace: Duration,
}

impl Default for PushOptions {
    fn default() -> Self {
        Self {
            bus: None,
            heartbeat: Duration::from_secs(30),
            per_session: 8,
            per_server: 10_000,
            replay: 256,
            sockets: false,
            grace: Duration::from_secs(15),
        }
    }
}

/// Puts a value into a request's extensions.
type AddExtension = Box<dyn Fn(&mut http::Extensions) + Send + Sync>;

impl Default for AppBuilder {
    fn default() -> Self {
        Self {
            routes: Routes::default(),
            home: None,
            store: None,
            spent_set: None,
            spent_mark_format: SPENT_MARK_FORMAT,
            mode: Mode::default(),
            development_from_anywhere: false,
            poll_interval: crate::reread::POLL_INTERVAL,
            live_reload: false,
            client_log: false,
            debug_bar: false,
            debug_figures: Vec::new(),
            secret: None,
            previous_secrets: Vec::new(),
            state_ttl: Duration::from_secs(30 * 60),
            stateless_events_ttl: Duration::from_secs(24 * 60 * 60),
            state_limit: 64 * 1024,
            page_state_format: PAGE_STATE_FORMAT,
            stale_wait: Duration::from_secs(10),
            detached_events: 256,
            body_limit: 1024 * 1024,
            body_idle_timeout: Duration::from_secs(30),
            origins: Vec::new(),
            redirect_origins: Vec::new(),
            cookie_domains: Vec::new(),
            language_cookie: None,
            language_prefix: false,
            base_path: None,
            base_path_stripped: false,
            error_pages: None,
            mounted_error_pages: Vec::new(),
            ajax_errors: AjaxErrors::default(),
            expired_pages: ExpiredPages::default(),
            https: None,
            public_origin: None,
            https_pages: HashSet::new(),
            fallback: None,
            duplicate_tabs: DuplicateTabs::default(),
            page_duplicate_tabs: Vec::new(),
            seal_urls: false,
            sealed_pages: Vec::new(),
            seal_resource_urls: false,
            sealed_resources: Vec::new(),
            compression: crate::Compression::off(),
            page_compression: Vec::new(),
            expired_events: Vec::new(),
            page_hosts: Vec::new(),
            kept_pages: 1000,
            state_per_tab: false,
            noscript_notice: true,
            replace_updates: false,
            veil: None,
            texts: Texts::default(),
            session_store: None,
            session_type: None,
            module_sessions: Vec::new(),
            sign_ins: None,
            session_idle: Duration::from_secs(30 * 60),
            session_absolute: Duration::from_secs(12 * 60 * 60),
            session_format: SESSION_FORMAT,
            assets: Assets::new(),
            extensions: Vec::new(),
            file_parts: None,
            file_limit: 100 * 1024 * 1024,
            file_count_limit: 100,
            upload_dir: None,
            upload_memory_limit: 64 * 1024,
            upload_room: None,
            upload_room_per_session: None,
            push: PushOptions::default(),
            ajax_listeners: Vec::new(),
            hears: Vec::new(),
            request_listeners: Vec::new(),
            session_listeners: Vec::new(),
            request_stats: None,
            application_listeners: Vec::new(),
            page_listeners: Vec::new(),
            connection_listeners: Vec::new(),
            component_listeners: Vec::new(),
            configure_listeners: Vec::new(),
            session_sweep: Duration::from_secs(60),
            resumable_pages: None,
            session_guard: None,
            stop_timeout: Duration::from_secs(30),
            forward_panics: false,
            announce_ajax_answers: false,
            security_headers: SecurityHeaders::default(),
            page_policies: HashMap::new(),
            head: PageHead::default(),
            bundling: None,
            minifying: None,
            minifier: None,
            asset_integrity: false,
            access_rule: None,
            sign_in_page: None,
        }
    }
}

impl fmt::Debug for AppBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppBuilder")
            .field("pages", &self.routes)
            .field("mode", &self.mode)
            .finish_non_exhaustive()
    }
}

impl AppBuilder {
    /// Mounts page `P` at `path`, such as `/customers/{id}`: a [`Page`](crate::Page), or a [`DataPage`]. The `{…}`
    /// segments and the query become [`P::Params`](DataPage::Params). A literal segment wins over a `{…}` one:
    /// `/customers/new` over `/customers/{id}`.
    ///
    /// The last segments may be optional (#1120): `/search/{term?}` answers `/search` too, with `term` left out, so an
    /// `Option` in the parameters. `/docs/{path*}` takes the rest of the path, or none, as one text, `guide/forms`:
    /// never an empty segment, `.`, `..`, nor one holding a `/` or a `\`. The closest pattern wins: a literal, then
    /// `{id}`, `{id?}` and `{id*}`.
    ///
    /// # Panics
    ///
    /// When the path is malformed (it starts with `/`, has no empty segments and no `/` at its end, and names each
    /// parameter once, but not `s`, `e` or `r`), when it is under `/_bails/`, where Bails serves its own resources, when
    /// another page or a resource is mounted at the same path, or when `P` is mounted already: mistakes of the code,
    /// found at startup.
    pub fn mount<P: DataPage>(mut self, path: &str) -> Self {
        self.routes
            .mount::<P>(path, Target::Page(Box::new(PageType::<P>::new())));
        let policy = P::policy();
        if !policy.is_empty() {
            self.page_policies.insert(TypeId::of::<P>(), policy);
        }
        self
    }

    /// Mounts page `P`, mounted already, at `path` too (#1121), as an old URL kept after a rename. The page answers there
    /// as at its first path, which stays the one every URL Bails writes for it names.
    ///
    /// # Panics
    ///
    /// When `P` is not mounted yet, and as [`mount`](Self::mount) for `path`.
    pub fn mount_also<P: DataPage>(mut self, path: &str) -> Self {
        self.routes
            .mount_also::<P>(path, Target::Page(Box::new(PageType::<P>::new())));
        self
    }

    /// Mounts page `P` at `path`, as [`mount`](Self::mount), under `name`, which templates link to it by (#159):
    /// `mount_named::<OrdersPage>("orders", "/orders")` and `<a bails:page="orders">Orders</a>`, or
    /// `<a bails:page="orders?tab=open">` with parameters. The link to the page shown has `aria-current="page"` and the
    /// class `current`, or that of its `bails:current-class`. A component links with a [`PageLink`](crate::PageLink),
    /// by the page's type.
    ///
    /// A name no page has is an error when its template renders. [`build`](Self::build) logs a warning for each such
    /// link of the program's templates, and [`App::check_page_links`] gives them to a test.
    ///
    /// # Panics
    ///
    /// As [`mount`](Self::mount), and when `name` does not start with a letter, holds more than ASCII letters, digits,
    /// `_` and `-`, or is another page's.
    pub fn mount_named<P: DataPage>(self, name: &str, path: &str) -> Self {
        let mut app = self.mount::<P>(path);
        app.routes.name::<P>(name);
        app
    }

    /// Mounts resource `R` at `path`, such as `/files/{name}` (#26): its `{…}` segments and its query become
    /// [`R::Params`](Resource::Params). Pages and resources share the paths, by the same rules: a literal segment wins
    /// over a `{…}` one, and a path is a page's or a resource's, never both.
    ///
    /// # Panics
    ///
    /// As [`mount`](Self::mount): when the path is malformed or under `/_bails/`, when a page or another resource is
    /// mounted at the same path, or when `R` is mounted already.
    pub fn mount_resource<R: Resource>(mut self, path: &str) -> Self {
        self.routes
            .mount::<R>(path, Target::Resource(Box::new(ResourceType::<R>::new())));
        self
    }

    /// Mounts provider `P` at `path` (#1811), such as `/` or `/orders/{id}`: it chooses, at each request, the mounted
    /// page that answers there, without a redirect, as a home page that depends on who is signed in. The `{…}` segments
    /// and the query become [`P::Params`](PageProvider::Params). At `/`, it is the application's [home
    /// page](Self::home) when none is named. See [`PageProvider`].
    ///
    /// # Panics
    ///
    /// As [`mount`](Self::mount): when the path is malformed or under `/_bails/`, when a page, a resource or another
    /// provider is mounted at the same path, or when `P` is mounted already.
    pub fn mount_provider<P: PageProvider>(mut self, path: &str) -> Self {
        self.routes
            .mount::<P>(path, Target::Provider(Box::new(ProviderType::<P>::new())));
        self
    }

    /// Makes page `P`, with its default parameters, the application's home page (#184), as Wicket's `getHomePage`: where
    /// the error pages' link goes, where a handler sends the browser with
    /// [`EventContext::redirect_home`](crate::EventContext::redirect_home), as a sign-in page does when nothing was
    /// remembered of where the user was going, and what components link to with
    /// [`RenderContext::home_url`](crate::RenderContext::home_url). `P` may be mounted before or after.
    ///
    /// Without it, the home page is the page mounted at `/`, if one is, or the page a [`PageProvider`] there chooses for
    /// each request (#1811); else the application has none.
    ///
    /// # Panics
    ///
    /// In [`build`](Self::build), when `P` is not mounted as a page, or its default parameters do not fit its path: a
    /// mistake of the code, found at startup.
    pub fn home<P>(mut self) -> Self
    where
        P: DataPage,
        P::Params: Default,
    {
        let home: fn(&Routes) -> Result<routes::Home> = |routes| routes.home_of::<P>(&P::Params::default());
        self.home = Some(home);
        self
    }

    /// Serves `asset` under `/_bails/`, at its [URL](Asset::url), with a hash of its content, kept by browsers for a
    /// year (#61): a script, a style sheet, an image or a font of a crate built on Bails, which its components write
    /// into their pages. Adding the same asset again changes nothing.
    ///
    /// # Panics
    ///
    /// When the asset's name is malformed, or another asset has its URL: mistakes of the code, found at startup.
    pub fn asset(mut self, asset: &'static Asset) -> Self {
        self.assets.add(asset);
        self
    }

    /// Serves each of `assets`, as [`asset`](Self::asset) does.
    ///
    /// # Panics
    ///
    /// As [`asset`](Self::asset).
    pub fn assets(mut self, assets: impl IntoIterator<Item = &'static Asset>) -> Self {
        for asset in assets {
            self.assets.add(asset);
        }
        self
    }

    /// Puts `value` into every request's extensions, as a `tower` layer in front of the application would: a database
    /// pool, or the store of a crate built on Bails (#66), which pages, handlers and resources read with
    /// [`PageContext::extension`](crate::PageContext::extension) and its kin. A value the request brings of the same
    /// type, put there by a layer, gives way to it.
    pub fn extension<T: Clone + Send + Sync + 'static>(mut self, value: T) -> Self {
        self.extensions.push(Box::new(move |extensions: &mut http::Extensions| {
            if extensions.get::<T>().is_none() {
                extensions.insert(value.clone());
            }
        }));
        self
    }

    /// Keeps the pages' states in `store`. By default they are kept in memory, in a [`MemoryStore`] (#5).
    pub fn store(mut self, store: impl StateStore + 'static) -> Self {
        self.store = Some(Box::new(store));
        self
    }

    /// Spends the renders of the pages (#176) in `set`, which the servers share (#198), when the
    /// [store](Self::store) keeps the states in the page, as a [`SealedStore`](crate::SealedStore) does, and so does
    /// not [spend them](StateStore::spends_renders) itself: so a double submit whose two requests reach two servers,
    /// without sticky sessions, runs once. See [Renders](crate::app#renders).
    ///
    /// The set gets a mark for each render spent, and a note of the version its first event made, both for the
    /// [state's time to live](Self::state_ttl): the mark derived from the render, its page and its session with the
    /// application's [secret](Self::secret), and the note sealed with a key derived from it, so the set learns none of
    /// them, nor reads the state, and nothing it writes is taken as a note. The servers need the same secret; a new
    /// secret makes new marks, so an event sent twice while the servers change it may run twice.
    ///
    /// A store that spends the renders itself leaves the set unused.
    pub fn spent_set(mut self, set: impl SpentSet + 'static) -> Self {
        self.spent_set = Some(Box::new(set));
        self
    }

    /// Spends the renders in the [spent set](Self::spent_set) with marks of `format` (#398), an older one than
    /// [`SPENT_MARK_FORMAT`], the newest, which is spent by default: for the first step of a
    /// [rolling deploy](crate::session#rolling-deploys) of a version of Bails that brings a new format. Pinned to
    /// format 1, a render's first event spends its mark of format 2, then, only when that was new, its mark of format
    /// 1, and notes what it made under both; a render is spent when either was. So the servers of the version before,
    /// which spend the marks of format 1, the pinned ones and those of format 2 each see the others' spends, for one
    /// round trip more to the set for each first event. [`build`](Self::build) refuses a format Bails does not know.
    pub fn spent_mark_format(mut self, format: u8) -> Self {
        self.spent_mark_format = format;
        self
    }

    /// Runs in `mode`; [`Mode::Production`] by default.
    pub fn mode(mut self, mode: Mode) -> Self {
        self.mode = mode;
        self
    }

    /// Whether an application in [`Mode::Development`] answers requests from anywhere (#272); by default it answers
    /// only loopback, private and link-local peers, and refuses the rest with `403 Forbidden`, since its error pages
    /// show the details of what failed. For a development server reached on purpose through a tunnel or from a public
    /// test host. The peer is the [`PeerAddress`] a server's adapter puts into each request's extensions; a request
    /// without one is answered, with a warning logged once. [`Mode::Production`] answers anyone either way.
    pub fn development_from_anywhere(mut self, from_anywhere: bool) -> Self {
        self.development_from_anywhere = from_anywhere;
        self
    }

    /// How often, at most, an application in [`Mode::Development`] looks at the files of a template that renders, of an
    /// [`asset!`](crate::asset!) a page or a browser asks for, or of its texts' [directories](crate::TextsBuilder::dir)
    /// when a request starts, to read them again when they changed (#255); 250 milliseconds by default, and every time
    /// with [`Duration::ZERO`]. As Wicket's resource poll frequency. In [`Mode::Production`] the files are never looked
    /// at.
    pub fn poll_interval(mut self, interval: Duration) -> Self {
        self.poll_interval = interval;
        self
    }

    /// Whether the pages of an application in [`Mode::Development`] reload by themselves when a file development reads
    /// again changes (#255): a template a page rendered, an asset a page or a browser asked for, or a `.ftl` file of
    /// the texts' [directories](crate::TextsBuilder::dir). Off by default; [`Mode::Production`] never reloads its pages.
    ///
    /// Each page subscribes to the application's own topic of development, and its connection, as any page's that
    /// subscribes to topics (#13), looks at the files at the [poll interval](Self::poll_interval), at least 100 ms
    /// apart; when one changed, the application pushes a reload to its pages. So it needs the runtime's
    /// [`Timer`](crate::push::Timer) in the requests' extensions, which `bails-axum` gives, and a page with an
    /// `<html>`. The error page of a request for a page reloads too (#291), when the browser keeps the request's
    /// session.
    pub fn live_reload(mut self, live: bool) -> Self {
        self.live_reload = live;
        self
    }

    /// Whether the client of an application in [`Mode::Development`] logs its Ajax calls in the browser's console
    /// (#184), as Wicket's Ajax debug mode: each call's event, element, URL and fields as it goes, then its answer, or
    /// how it failed, each in a group of its own. Off by default.
    ///
    /// The state tokens, the request token, the link keys and the download tickets are cut to their first 4
    /// characters, the values of password fields hidden, and the markup of the updates told by its size alone. The
    /// log comes from a script of Bails' own, served only to an application in development mode that asks for an aid,
    /// and so only to the machines near it (#272). [`Mode::Production`] never writes it, even when asked: the build
    /// logs a warning.
    pub fn client_log(mut self, log: bool) -> Self {
        self.client_log = log;
        self
    }

    /// Whether the pages of an application in [`Mode::Development`] show the debug bar (#184), as Wicket's: at the
    /// bottom of the page, the size of the page's state as the store keeps it, the size of the session's data, and
    /// the page's version, after every event too. Off by default.
    ///
    /// Its panel shows the components rendered: their paths, types and places in the templates, whether they are
    /// visible and enabled, and the time each took, the slowest first when asked; it marks a component's element in the
    /// page, and finds the component of an element picked there (#1394).
    ///
    /// It never shows a token, or what the state, the session or the components hold. Its script and style
    /// sheet are Bails' own, served only to an application in development mode that asks for an aid, and so only to
    /// the machines near it (#272); the bar keeps to the default Content Security Policy (#183). The sizes come in a
    /// `<meta>` of the page, and in the [`debug`](crate::ajax::AjaxResponse::debug) of each event's answer.
    /// [`Mode::Production`] never writes them, even when asked: the build logs a warning.
    pub fn debug_bar(mut self, bar: bool) -> Self {
        self.debug_bar = bar;
        self
    }

    /// Shows the figure `name` in the [debug bar](Self::debug_bar) after Bails' own (#1149), with what `value` gives for
    /// the request that renders the page, and for each event answered by Ajax: as text, at most 200 characters, in the
    /// order they were added. A figure whose name was added already takes its place. `value` runs only where the bar
    /// shows, never in [`Mode::Production`].
    ///
    /// ```
    /// use std::sync::Arc;
    /// use std::sync::atomic::{AtomicU32, Ordering};
    /// use bails::App;
    ///
    /// /// The queries of a request, put into its extensions by a layer in front of the application.
    /// #[derive(Clone)]
    /// struct Queries(Arc<AtomicU32>);
    ///
    /// let app = App::builder().debug_bar(true).debug_figure("queries", |request| {
    ///     let queries = request.extension::<Queries>();
    ///     queries.map_or(0, |Queries(count)| count.load(Ordering::Relaxed))
    /// });
    /// # drop(app);
    /// ```
    ///
    /// # Panics
    ///
    /// When `name` is empty or longer than 40 characters, or there are 20 figures already.
    pub fn debug_figure<V: fmt::Display>(
        mut self,
        name: impl Into<String>,
        value: impl Fn(&crate::current::CurrentRequest) -> V + Send + Sync + 'static,
    ) -> Self {
        let name = name.into();
        assert!(
            (1..=40).contains(&name.chars().count()),
            "`{}` cannot name a figure of the debug bar: 1 to 40 characters",
            name.escape_debug()
        );
        let figure = debug::Figure {
            name,
            value: Box::new(move |request| value(request).to_string()),
        };
        match self.debug_figures.iter_mut().find(|other| other.name == figure.name) {
            Some(other) => *other = figure,
            None => {
                assert!(
                    self.debug_figures.len() < debug::MAX_FIGURES,
                    "the debug bar shows {} figures of the application's at most",
                    debug::MAX_FIGURES
                );
                self.debug_figures.push(figure);
            }
        }
        self
    }

    /// The secret the session's id cookie is signed with (#236), and its request tokens and the keys of its pages made
    /// with: 32 bytes kept out of the code and the repository. By default a random one, which suits one server;
    /// servers behind a load balancer need the same secret.
    pub fn secret(mut self, secret: [u8; 32]) -> Self {
        self.secret = Some(secret);
        self
    }

    /// Secrets the application used before the current [`secret`](Self::secret), the most recent first (#236): a
    /// session id's cookie signed with one of them is still taken, and signed again with the current secret, so a new
    /// secret ends no session. The pages open when the secret changed expire all the same, as their keys and tokens
    /// are made with the current secret alone. Drop an old secret once the sessions it signed have timed out.
    pub fn previous_secrets(mut self, secrets: impl IntoIterator<Item = [u8; 32]>) -> Self {
        self.previous_secrets = secrets.into_iter().collect();
        self
    }

    /// How long a version of a page's state is kept after it was made; 30 minutes by default.
    pub fn state_ttl(mut self, ttl: Duration) -> Self {
        self.state_ttl = ttl;
        self
    }

    /// How long after a page that takes [events without a session](crate::StatelessEvents) was rendered its events still
    /// run (#1611), and how long the store remembers that one ran, so that it does not run twice; 24 hours by default. An
    /// event of a page open for longer is answered as [`expired_pages`](Self::expired_pages) says.
    /// The resources of its components and the content of its lazy panels are good for as long (#1652).
    pub fn stateless_events_ttl(mut self, ttl: Duration) -> Self {
        self.stateless_events_ttl = ttl;
        self
    }

    /// The largest a page's encoded state may be, in bytes; 64 KiB by default. A larger one is an internal error; a
    /// refused form keeps its fields' input only within the room the state leaves (#379): see
    /// [Input size](crate::form#input-size).
    pub fn state_limit(mut self, bytes: usize) -> Self {
        self.state_limit = bytes;
        self
    }

    /// Writes the versions of the pages' states in `format` (#233), an older one than
    /// [`PAGE_STATE_FORMAT`], the newest, which is written by default: for the first
    /// step of a [rolling deploy](crate::session#rolling-deploys) of a version of Bails that brings a new format, so
    /// the servers of the version before read what the new ones write. The application reads every format it knows,
    /// whatever it writes. [`build`](Self::build) refuses a format Bails does not know.
    pub fn page_state_format(mut self, format: u8) -> Self {
        self.page_state_format = format;
        self
    }

    /// How long an event whose page's render was spent before (#176), a double submit, waits for the version the
    /// render's first event makes, to send the browser there; 10 seconds by default. It holds no lock and no
    /// connection to the store while it waits, and looks again after 10 milliseconds, then twice as long each time, up
    /// to a quarter of a second. Should the first event take longer, the browser goes to a copy of the page as it was,
    /// with a warning that the earlier request is still being processed, and the user may send the event again from
    /// there: a shorter wait answers a double submit sooner, but more often with that copy, and the user may then do
    /// twice what the first event is still doing.
    ///
    /// The wait needs the runtime's [`Timer`](crate::push::Timer), which the server's adapter gives (`bails-axum`
    /// gives Tokio's); without one, the event looks once and goes to the copy at once.
    pub fn stale_wait(mut self, wait: Duration) -> Self {
        self.stale_wait = wait;
        self
    }

    /// How many events may run at once detached from their connections (#176); 256 by default. A browser that sends a
    /// form again drops the first request, and a server cancels what a dropped request does: an event that spent its
    /// page's render would never save the version the second request waits for. So the server's adapter runs each
    /// request that may send an event on a task of its own ([`Detach`]), and the application detaches the event once
    /// its render's id was checked and the render spent: it runs to its end, also when its browser stopped waiting for
    /// it. A detached event no longer stops when its connection drops, so their number is bounded: past it, an event
    /// runs as any request, cancelled with its connection, and a double submit of it may wait the
    /// [stale wait](Self::stale_wait) for nothing.
    pub fn detached_events(mut self, count: usize) -> Self {
        self.detached_events = count;
        self
    }

    /// The largest a request's body may be, in bytes; 1 MiB by default. A larger one is answered with 413, before it
    /// is read when its `Content-Length` says so. In a submit that brings files (`multipart/form-data`, #66), its fields
    /// together; the files have their [own limit](Self::file_limit), and a form may have others
    /// ([`Form::body_limit`](crate::Form::body_limit), #1584). A resource may have a limit of its own
    /// ([`ResourceBody::limit`](crate::ResourceBody::limit), #178); one that streams its body keeps this one unless it
    /// names another.
    pub fn body_limit(mut self, bytes: usize) -> Self {
        self.body_limit = bytes;
        self
    }

    /// How long a request's body may stop coming before the request is answered with `408` (#178); 30 seconds by
    /// default, and [`Duration::ZERO`] waits as long as the server lets the connection live. Each piece that comes
    /// starts the wait again, so a client that sends a byte now and then keeps its body open: the time a whole request
    /// may take is the server's to bound, with a timeout layer or its read timeouts, as
    /// [`request_body`] says.
    ///
    /// The wait needs the runtime's [`Timer`](crate::push::Timer), which the server's adapter gives (`bails-axum`
    /// gives Tokio's); without one, Bails waits as long as the server lets the connection live.
    pub fn body_idle_timeout(mut self, timeout: Duration) -> Self {
        self.body_idle_timeout = timeout;
        self
    }

    /// Takes the files the forms' submits bring with `file_parts` (#66): see [`FileParts`]. Bails' own file fields
    /// ([`FileField`](crate::form::FileField), #177) keep theirs without it; without it, a submit that brings a file
    /// for another control is a bad request.
    ///
    /// # Panics
    ///
    /// When the application takes its files with other `FileParts` already: it has one.
    pub fn file_parts(mut self, file_parts: impl FileParts) -> Self {
        assert!(
            self.file_parts.is_none(),
            "the application takes the files of its forms with other `FileParts` already"
        );
        self.file_parts = Some(Box::new(file_parts));
        self
    }

    /// The largest the files a submit brings may be together, in bytes, those the application refuses too; 100 MiB by
    /// default (#66). A larger body is answered with 413, and the files it brought are dropped.
    pub fn file_limit(mut self, bytes: u64) -> Self {
        self.file_limit = bytes;
        self
    }

    /// The most files a submit may bring, those refused too; 100 by default (#177). A body with more is answered with
    /// 413, and the files it brought are dropped.
    pub fn file_count_limit(mut self, count: usize) -> Self {
        self.file_count_limit = count;
        self
    }

    /// Where Bails keeps the files of its file fields ([`FileField`](crate::form::FileField), #177) and of resources'
    /// multipart bodies ([`Files::Kept`](crate::multipart::Files::Kept), #178) while their requests are handled, when
    /// they are larger than the [memory limit](Self::upload_memory_limit); the system's temporary directory by default.
    /// Bails makes a directory of its own inside it at the first file, readable by the server's user alone on Unix
    /// (`0700`, its files `0600`; elsewhere what the system gives a new file there, as the access list Windows inherits),
    /// named `bails-uploads-` and random letters, and deletes it with the application; then it
    /// deletes the directories of that name an application of the same user left behind more than a day ago, and
    /// nothing else. Another application, or another server of this one, sharing the directory deletes this one too
    /// when it took no file for a day: the next file then makes a new one. Each file is deleted when its request ends,
    /// unless a handler persists it.
    ///
    /// Many uploads at once can fill it: each keeps its file until its request ends, up to its body's limit. Bound them
    /// all with the [room](Self::upload_room) they may take at once, and each session's with its
    /// [share](Self::upload_room_per_session), or with the limits and the server's number of connections; and give it a
    /// file system with room to spare. A full disk refuses the file (`file-no-room`), not the application.
    pub fn upload_dir(mut self, dir: impl Into<std::path::PathBuf>) -> Self {
        self.upload_dir = Some(dir.into());
        self
    }

    /// The largest a file of Bails' file fields is kept in memory, in bytes, while its request is handled; a larger one
    /// goes into the [upload directory](Self::upload_dir). 64 KiB by default; 0 keeps every file on disk.
    pub fn upload_memory_limit(mut self, bytes: usize) -> Self {
        self.upload_memory_limit = bytes;
        self
    }

    /// The most bytes the uploaded files Bails keeps may take at once, across requests (#307): the files of its file
    /// fields ([`FileField`](crate::form::FileField)) and of resources' multipart bodies
    /// ([`Files::Kept`](crate::multipart::Files::Kept)), in memory and on disk, from their first bytes until their
    /// requests end or they are [persisted](crate::UploadedFile::persist). No limit by default: each body is bounded
    /// by its own limits, many at once by nothing.
    ///
    /// The bytes are counted as they come, before they are kept, so neither a body without a `Content-Length` nor one
    /// that says less than it sends gets past it; and a body whose `Content-Length` says its files cannot fit in what is
    /// left, past what its fields and its parts' headers may take, is refused before any of its files is kept. Past it:
    ///
    /// - a file of a form is refused alone, as when the disk is full (`file-no-room`): the form shows its error, with
    ///   the rest of what the user typed, and the other files of the body that fit are kept;
    /// - a resource's multipart body is refused whole, with `503 Service Unavailable` and `Retry-After`
    ///   ([`ErrorKind::Unavailable`]), its files deleted, so its client sends it again later.
    ///
    /// Files given to the application's own [`FileParts`] and [`FileSink`](crate::form::FileSink)s are the
    /// application's to bound, and not counted. Refusals are counted in [`App::upload_room`] and logged as a warning, at
    /// most once a minute, with the numbers of the room alone.
    ///
    /// It bounds bytes, not how many uploads run at once: for that, a limit of concurrent requests in front of the
    /// application, as `tower`'s `ConcurrencyLimit`.
    pub fn upload_room(mut self, bytes: u64) -> Self {
        self.upload_room = Some(bytes);
        self
    }

    /// The most bytes of the [room](Self::upload_room) of the uploaded files that the requests of one session may take
    /// at once (#307), so that one client cannot take it all: past it, its files are refused as past the room. The
    /// requests without a session, as a resource's for other clients, share one such share together. No limit by
    /// default; alone, without a room, it bounds each session and not all.
    ///
    /// Each upload counts against the session it began in, until it goes, even if a login gives the session a new id
    /// meanwhile. It is no defense against a client that opens many sessions: the room is.
    pub fn upload_room_per_session(mut self, bytes: u64) -> Self {
        self.upload_room_per_session = Some(bytes);
        self
    }

    /// Takes events from pages served at `origin` too, such as `https://shop.example`: for a server behind a proxy
    /// that changes the `Host` header. By default only the request's own `Host` is.
    pub fn allow_origin(mut self, origin: impl Into<String>) -> Self {
        self.origins.push(origin.into());
        self
    }

    /// Lets the cookies the application sets name `domain`, such as `example.com`, so the hosts under it share them
    /// (#239): a [`Cookie::domain`](crate::cookie::Cookie::domain) must be one of the domains named so, never one a
    /// request brings. By default there are none, and every cookie is its host's own.
    ///
    /// # Panics
    ///
    /// When `domain` is not a host name: letters, digits and hyphens, with a dot between its labels. A leading dot is
    /// left out.
    pub fn cookie_domain(mut self, domain: impl Into<String>) -> Self {
        let domain = domain.into();
        let domain = domain.trim_start_matches('.').to_ascii_lowercase();
        assert!(cookie::is_domain(&domain), "`{domain}` cannot be a cookie's domain");
        if !self.cookie_domains.contains(&domain) {
            self.cookie_domains.push(domain);
        }
        self
    }

    /// Lets the application send the browser to the sites of `origins` (#372): an event's handler and a page with
    /// [`EventContext::redirect_to_site`](crate::EventContext::redirect_to_site) and
    /// [`PageContext::redirect_to_site`](crate::PageContext::redirect_to_site), to a payment provider's hosted form or
    /// an identity provider's sign-in, and every other redirect too (#374): a request listener's [`Mapped`], the
    /// fallback's, a resource's [`Answer`](crate::Answer), an Ajax listener's and a
    /// [push](crate::push::Push::redirect)'s. Each origin is a scheme, a host and maybe a port, `https://pay.example`
    /// or `https://login.example:8443`, and a URL goes only when its origin is one of them, whole: no subdomain of it
    /// and no wildcard. `http://`, such as `http://localhost:8107`, only when the application runs in
    /// [development](Mode::Development). By default there are none, and the browser goes to the application's own pages
    /// alone, by their paths; each call adds to them. A redirect to the application's own origin written whole,
    /// `https://shop.example/orders`, is one to another site's too, which goes when that origin is listed: Bails writes
    /// its own URLs as paths. So Bails never sends the browser to an origin the application did not list, but for the
    /// HTTPS host it is configured to move plain requests to, [`https`](Self::https): see [another
    /// site](crate::lifecycle#another-site).
    ///
    /// ```
    /// use bails::App;
    ///
    /// let app = App::builder()
    ///     .redirect_origins(["https://pay.example", "https://login.example:8443"])
    ///     .build();
    /// ```
    ///
    /// A Content Security Policy with `form-action` gets them too, so the browser does not hold a form posted without the
    /// client whose answer sends it there: see [`headers`](crate::headers#content-security-policy).
    ///
    /// # Panics
    ///
    /// When an origin is not one: not a URL written whole, of another scheme than `https` or `http`, with credentials,
    /// a path, a query, a fragment, or a `*`; and at [`build`](Self::build), when one is `http://` and the application
    /// does not run in development. A mistake of the code, found at startup.
    #[track_caller]
    pub fn redirect_origins<I>(mut self, origins: I) -> Self
    where
        I: IntoIterator,
        I::Item: AsRef<str>,
    {
        for text in origins {
            let text = text.as_ref();
            let origin = match sites::origin(text) {
                Ok(origin) => origin,
                Err(problem) => panic!("`{}` cannot be a redirect origin: {problem}", text.escape_debug()),
            };
            if !self.redirect_origins.contains(&origin) {
                self.redirect_origins.push(origin);
            }
        }
        self
    }

    /// Keeps the language a user chooses with [`EventContext::set_language`](crate::EventContext::set_language) in
    /// `cookie` too (#224), across sessions and, with its domain, which is added to the
    /// [cookie domains](Self::cookie_domain), across the hosts under it. A request's language is then the cookie's,
    /// when it names one of the application's languages exactly, before the session's and the `Accept-Language`'s. See
    /// [`LanguageCookie`]. By default the choice is kept in the session alone.
    ///
    /// # Panics
    ///
    /// When the cookie's name cannot be a cookie's, or is one of Bails' own, or its domain is no host name.
    pub fn language_cookie(mut self, cookie: LanguageCookie) -> Self {
        let probe = Language::parse("en").expect("a language");
        if let Err(error) = cookie.cookie(&probe).check() {
            panic!("the language cookie cannot be kept: {error}");
        }
        if let Some(domain) = cookie.domain_name() {
            self = self.cookie_domain(domain);
        }
        self.language_cookie = Some(cookie);
        self
    }

    /// Lets a path begin with one of the [texts'](Self::texts) languages, as they are written, `es` or `pt-BR` (#184):
    /// `/es/orders/7` is then the page mounted at `/orders/7`, answered in Spanish whatever the user chose before, and
    /// `/es` the one at `/`. A first segment that names no language of the texts is a path as any other. Off by
    /// default.
    ///
    /// The URLs of the pages and the resources Bails writes in answer to such a request begin with its language too,
    /// links, forms, events and redirects, and with the language an event's handler chooses with
    /// [`EventContext::set_language`](crate::EventContext::set_language), so the browser stays in it; Bails' own paths,
    /// under `/_bails/`, never do. A request without a language in its path is answered as before: in the language of
    /// the [cookie](Self::language_cookie), the session or `Accept-Language`, and its URLs have none.
    ///
    /// Such a request keeps its language as the user's choice, in the session and in the language cookie, only when it
    /// is the browser's navigation from the application's own pages or one the user made, typing the URL or choosing a
    /// bookmark: a `GET` whose `Sec-Fetch-Site` is `same-origin` or `none`. A link of another site to `/es/…` shows the
    /// page in Spanish, but changes nothing of what the user chose.
    ///
    /// # Panics
    ///
    /// In [`build`](Self::build), when a page or a resource is mounted under one of the texts' languages, `/es/…`,
    /// which no request could reach.
    pub fn language_prefix(mut self, prefix: bool) -> Self {
        self.language_prefix = prefix;
        self
    }

    /// Serves the application under `path` (#199), a path of the site rather than its root, as
    /// `https://example.com/shop/` behind a reverse proxy or next to other applications on one host, as a Java web
    /// application runs under its context path and its filter's. `path` comes from the configuration only, never from a
    /// request: no header such as `X-Forwarded-Prefix` changes it.
    ///
    /// The application then answers only the requests for `path` and below it, `/shop` and `/shop/` for the page at
    /// `/`, `/shop/orders` for the one at `/orders`, with the same bytes of the path: `/shopping`, `/shop%2Forders` and
    /// `/SHOP` are not below `/shop`. Any other request gets a bare `404 Not Found`, which opens no session, sets no
    /// cookie, runs no listener and no [fallback](Self::fallback), and renders no page. Pages and resources are
    /// mounted, found, listened to and mapped (#181) by their paths within the application, which the request listeners
    /// and the fallback see too; [`RequestInfo::base_path`](crate::lifecycle::RequestInfo::base_path) gives them the
    /// base path, to write the request's public URL. With [`https`](Self::https), the answer to a request over plain
    /// HTTP comes first, wherever it points.
    ///
    /// Every URL Bails writes begins with `path`, before the [language](Self::language_prefix) of the request's path:
    /// links, forms, events and redirects, [`App::url_of`] and [`App::home_url`], the sign-in page and where it sends
    /// the user on (#270), the "page expired" page's link, `/shop/es/orders/7`; and Bails' own, its JavaScript client,
    /// the assets and the head items under `/_bails/`, the pushes' connection, the socket and its cookies, the
    /// downloads, and the reports of the Content Security Policy, `/shop/_bails/…`. The page's `<meta
    /// name="bails-base">` tells the client (`docs/ajax-protocol.md`, "Under a base path").
    /// [`Asset::url`](crate::asset::Asset::url) stays the path within the application: a component that writes one into
    /// its markup itself writes [`RenderContext::url_of_asset`](crate::RenderContext::url_of_asset). A URL the
    /// application writes by hand is written as it is, unless it says it is a path within the application (#331):
    /// `bails:href="/favicon.svg"` in a template, [`HeadItem::in_app`](crate::HeadItem::in_app), or
    /// [`RenderContext::url_of_path`](crate::RenderContext::url_of_path).
    ///
    /// The cookies of the session keep the path `/`, which the `__Host-` prefix needs in production, and take the base
    /// path in their names, one per application of the host: `__Host-bails-session.shop` and
    /// `__Host-bails-session-data.shop`, with `.` for `/` (`shop.admin` for `/shop/admin`), and `bails-session.shop` in
    /// development. Every other cookie, the application's and Bails' own, has the base path as its path: a
    /// [`Cookie`](crate::cookie::Cookie)'s path is a path within the application, `/shop` for `/`. A cookie's path is
    /// no boundary between applications of one site: see [cookies](crate::cookie#under-a-base-path).
    ///
    /// A reverse proxy passes the whole path on, base path included (`proxy_pass http://app;` in nginx), unless
    /// [`base_path_stripped`](Self::base_path_stripped) says it removes it.
    ///
    /// # Panics
    ///
    /// In [`build`](Self::build), when `path` does not start with `/`, is `/` alone, ends with `/`, has an empty
    /// segment or a segment of anything but ASCII letters, digits, `-` and `_`, so any `.`, `..`, `%`, `\` or `~`, is
    /// `/_bails` or below it, or is longer than 256 bytes.
    pub fn base_path(mut self, path: impl Into<String>) -> Self {
        self.base_path = Some(path.into());
        self
    }

    /// Whether the requests come without the [base path](Self::base_path) (#330), `/orders` for the browser's
    /// `/shop/orders`, because a reverse proxy removes it (`location /shop/ { proxy_pass http://app/; }` in nginx), or
    /// the router the application is nested in; `false` by default. It changes nothing without a base path, and comes
    /// from the configuration only, never from a request.
    ///
    /// The application then answers every request by its path as it comes, and writes the base path in front of its
    /// URLs, and into its cookies, as ever. A request whose path has the base path is for a page mounted there, which
    /// is most often none: the application answers the proxy only, or the browsers, not both.
    pub fn base_path_stripped(mut self, stripped: bool) -> Self {
        self.base_path_stripped = stripped;
        self
    }

    /// Writes the error pages with `pages`; [`DefaultErrorPages`] by default.
    pub fn error_pages(mut self, pages: impl ErrorPages) -> Self {
        self.error_pages = Some(Box::new(pages));
        self
    }

    /// Answers the errors of `kind` with page `P`, mounted, with `params` (#1029): at the address asked for, with the
    /// error's status. [`PageContext::error_page`](crate::PageContext::error_page) gives the page its error. The page's
    /// events go to its own URL. The [`error_pages`](Self::error_pages) answer when the page fails, refuses the visitor
    /// or sends the browser elsewhere, and for what shows no page, as a picture not found.
    ///
    /// # Panics
    ///
    /// When `params` cannot be written into a URL, and at [`build`](Self::build), when `P` is not mounted or its URL
    /// does not lead to it.
    pub fn error_page<P: DataPage>(mut self, kind: ErrorKind, params: P::Params) -> Self {
        let params = Written::of(&params)
            .unwrap_or_else(|error| panic!("the error page's parameters cannot be written: {error}"));
        let page = move |routes: &Routes| routes.error_page_of::<P>(&params);
        self.mounted_error_pages.push((kind, Box::new(page)));
        self
    }

    /// What the client shows when an Ajax request fails (#1138): a message by default.
    pub fn ajax_errors(mut self, errors: AjaxErrors) -> Self {
        self.ajax_errors = errors;
        self
    }

    /// What a request for a version of a page whose state is gone is answered with (#184): by default the "page
    /// expired" error page, [`ExpiredPages::ErrorPage`]; or the page started again from its URL,
    /// [`ExpiredPages::Recreate`], as Wicket's `recreateBookmarkablePagesAfterExpiry`, whose default differs. An event
    /// of such a page never runs.
    pub fn expired_pages(mut self, pages: ExpiredPages) -> Self {
        self.expired_pages = pages;
        self
    }

    /// Runs an event of page `P` whose version expired on the page started again (#1126), as Wicket's stateless forms
    /// and `setCallListenerAfterExpiry` do: a form left open past the [state's time to live](Self::state_ttl), or past
    /// a restart of the server, still submits what the user typed. By default no such event runs, as
    /// [`expired_pages`](Self::expired_pages) says. `P` may be mounted before or after.
    ///
    /// The page starts as a fresh visit to the event's URL does: the [access rules](crate::access) and the page
    /// listeners' [`making`](crate::lifecycle::PageListener::making) guard it, and [`init`](crate::Page::init) makes its
    /// state from the URL's parameters alone, so what earlier events did to the state is lost. The event then runs on
    /// it, and the browser goes to the version it made, by Ajax too, without what the handler asked to update or
    /// download there. An event whose component the page started again does not show is answered as one that expired.
    ///
    /// The session must live on: an event without it, or with a wrong request token or link key, is refused as ever.
    /// Sent twice, the event runs once, for as long as the new version is kept. The server no longer knows whether an
    /// event of the same render ran before the state was gone, so turn this on for pages whose events may run again,
    /// such as a sign-in or a search.
    ///
    /// A submit with a file field still expires, as does a link when the store does not tell
    /// [the page of its token](crate::StateStore::instance_of).
    ///
    /// # Panics
    ///
    /// In [`build`](Self::build), when `P` is not mounted as a page: a mistake of the code, found at startup.
    pub fn run_expired_events_of<P: DataPage>(mut self) -> Self {
        self.expired_events
            .push((TypeId::of::<P>(), std::any::type_name::<P>()));
        self
    }

    /// Reaches the application over HTTPS at the host and port of `https` (#184), as Wicket's `HttpsConfig`: a request
    /// that came over plain HTTP for a page that [requires HTTPS](Self::require_https), or for anything with
    /// [`Https::everywhere`], is sent there with a `308` when it is a `GET` or a `HEAD`, and refused with a `403`
    /// otherwise. See [`bails::https`](crate::https), and which requests came over HTTPS, the judgment
    /// `Strict-Transport-Security` follows then too.
    pub fn https(mut self, https: Https) -> Self {
        self.https = Some(https);
        self
    }

    /// The origin the browsers reach the application at (#475), `https://example.com` or `http://127.0.0.1:9080`: the
    /// one the contexts' `full_url` writes before a path, as Wicket's `UrlRenderer.renderFullUrl`, for a link to share,
    /// an email or a QR code. Without it, each request's own: `https` when it came over HTTPS, as the application's
    /// [`https`](Self::https) judges it, or else over TLS, with the host and port a proxy it trusts forwards in `X-Forwarded-Host` or
    /// `Forwarded: host=`, or else the request's `Host`, which a browser chooses: set it in production.
    ///
    /// # Panics
    ///
    /// When `origin` is not `http://` or `https://`, a host and maybe a port, without a user, a path, a query or a
    /// fragment: a mistake of the code or of its configuration, found at startup.
    pub fn public_origin(mut self, origin: &str) -> Self {
        self.public_origin = Some(crate::origin::public(origin));
        self
    }

    /// Page `P` must be asked for over HTTPS (#184), as Wicket's `@RequireHttps`: its visits, its events and its
    /// components' resources that come over plain HTTP are answered as [`https`](Self::https) says. `P` may be mounted
    /// before or after.
    ///
    /// # Panics
    ///
    /// In [`build`](Self::build), when the application has no [`https`](Self::https), which names where to send them.
    pub fn require_https<P: DataPage>(mut self) -> Self {
        self.https_pages.insert(TypeId::of::<P>());
        self
    }

    /// Answers the requests for paths no page or resource is mounted at with `fallback` (#184), as a request mapper of
    /// Wicket's own added after the mounted ones: before the page not found, which answers when it gives `None`. It is
    /// never asked about Bails' own paths, under `/_bails/`. It gets the request's method, path and query and its
    /// headers but those that carry credentials, as an [`Unmatched`], and answers as a request listener maps a failure:
    /// a [`Mapped::Redirect`] sends the browser elsewhere with a `303`, or, to an Ajax request, with its answer; a
    /// [`Mapped::Answer`] answers with its own status and body. A [`Mapped::Intercept`] redirects as
    /// [`Mapped::Redirect`] does, but remembers nothing, since there was no page there to go on to.
    ///
    /// ```
    /// use bails::lifecycle::Mapped;
    /// use bails::App;
    ///
    /// let app = App::builder()
    ///     // The pages of the site this one replaced go to its home page.
    ///     .fallback(|request| async move {
    ///         if request.path().ends_with(".php") {
    ///             return request.home_url().ok().flatten().map(Mapped::Redirect);
    ///         }
    ///         None
    ///     })
    ///     .build();
    /// # drop(app);
    /// ```
    ///
    /// Its requests are [`Resolved::Fallback`] to the request listeners, whatever it answers.
    pub fn fallback<F, A>(mut self, fallback: F) -> Self
    where
        F: Fn(Unmatched) -> A + Send + Sync + 'static,
        A: Future<Output = Option<Mapped>> + Send + 'static,
    {
        self.fallback = Some(Box::new(move |request| Box::pin(fallback(request))));
        self
    }

    /// Where the JavaScript client sends a page instance that a second browser tab shows (#180), a duplicated tab or the
    /// page's `?s=` URL opened in a new tab or window: by default the application's [home page](Self::home),
    /// [`DuplicateTabs::Home`]; or a fresh visit of the page, [`DuplicateTabs::Recreate`]; or a copy of the page
    /// it shows, [`DuplicateTabs::Fork`]; or nowhere, [`DuplicateTabs::Allow`], so both tabs act on the instance. A page
    /// may say otherwise with [`duplicate_tabs_of`](Self::duplicate_tabs_of). [`DuplicateTabs`] says how a duplicate is
    /// told from a reload.
    pub fn duplicate_tabs(mut self, tabs: DuplicateTabs) -> Self {
        self.duplicate_tabs = tabs;
        self
    }

    /// Where the client sends an instance of page `P` that a second browser tab shows (#180), in place of what
    /// [`duplicate_tabs`](Self::duplicate_tabs) says for the application. `P` may be mounted before or after; set
    /// again, the last one counts.
    ///
    /// # Panics
    ///
    /// In [`build`](Self::build), when `P` is not mounted as a page: a mistake of the code, found at startup.
    pub fn duplicate_tabs_of<P: DataPage>(mut self, tabs: DuplicateTabs) -> Self {
        let type_id = TypeId::of::<P>();
        self.page_duplicate_tabs.retain(|(other, _, _)| *other != type_id);
        self.page_duplicate_tabs
            .push((type_id, std::any::type_name::<P>(), tabs));
        self
    }

    /// Whether the URLs of every page are sealed (#1145), as Wicket's `CryptoMapper`: `/orders/~<sealed>` for
    /// `/orders/7?tab=lines`, so an id is neither read nor guessed. By default they are not; a page alone may ask for it
    /// with [`seal_urls_of`](Self::seal_urls_of).
    ///
    /// Bails encrypts what follows the literal segments the page's path begins with, the query too, with a key made
    /// from the [`secret`](Self::secret), and opens what [`previous_secrets`](Self::previous_secrets) sealed, so
    /// bookmarks last as long as the secrets. One page with the same parameters always has the same URL. What an
    /// application reads, a [URL listener](Self::url_listener) as a page, is the URL in the clear. The URLs of
    /// mounted resources are sealed with [`seal_resource_urls`](Self::seal_resource_urls).
    ///
    /// A sealed URL that does not open is answered with `404`, and so is a URL with parameters in the clear, in its path
    /// or its query: code that writes a page's URL by hand does not reach it, so it takes it from
    /// [`url_of`](crate::RenderContext::url_of) and [`page_url_with`](crate::RenderContext::page_url_with). A URL without
    /// any parameter stays as it is.
    ///
    /// It hides ids, and replaces no access rule: who has a URL may open it or give it away. See
    /// [`access_rule`](Self::access_rule).
    pub fn seal_urls(mut self, seal: bool) -> Self {
        self.seal_urls = seal;
        self
    }

    /// Seals the URLs of page `P`, as [`seal_urls`](Self::seal_urls) those of every page (#1145). `P` may be mounted
    /// before or after.
    ///
    /// # Panics
    ///
    /// In [`build`](Self::build), when `P` is not mounted as a page: a mistake of the code, found at startup.
    pub fn seal_urls_of<P: DataPage>(mut self) -> Self {
        self.sealed_pages.push((TypeId::of::<P>(), std::any::type_name::<P>()));
        self
    }

    /// Whether the URLs of every mounted resource are sealed (#1308), as [`seal_urls`](Self::seal_urls) those of the
    /// pages: `/photos/~<sealed>` for `/photos/42`. By default they are not; a resource alone may ask for it with
    /// [`seal_resource_urls_of`](Self::seal_resource_urls_of).
    ///
    /// The URL comes from [`url_of_resource`](crate::RenderContext::url_of_resource), and one with parameters in the
    /// clear is answered with `404`, but for those of the query the resource takes so
    /// ([`Resource::CLEAR_QUERY`]). A resource that is not [`SEALABLE`](Resource::SEALABLE) stays in the clear.
    pub fn seal_resource_urls(mut self, seal: bool) -> Self {
        self.seal_resource_urls = seal;
        self
    }

    /// Seals the URLs of resource `R`, as [`seal_resource_urls`](Self::seal_resource_urls) those of every resource
    /// (#1308). `R` may be mounted before or after.
    ///
    /// # Panics
    ///
    /// In [`build`](Self::build), when `R` is not mounted as a resource, or is not [`SEALABLE`](Resource::SEALABLE): a
    /// mistake of the code, found at startup.
    pub fn seal_resource_urls_of<R: Resource>(mut self) -> Self {
        self.sealed_resources
            .push((TypeId::of::<R>(), std::any::type_name::<R>()));
        self
    }

    /// How the Ajax answers are compressed (#768), unless a page or a handler says otherwise: by default not at all.
    /// See [`compression`](crate::compression) before turning it on.
    pub fn compression(mut self, compression: crate::Compression) -> Self {
        self.compression = compression;
        self
    }

    /// How the Ajax answers of page `P` are compressed, in place of what [`compression`](Self::compression) says for
    /// the application; set again, the last one counts.
    pub fn compression_of<P: DataPage>(mut self, compression: crate::Compression) -> Self {
        let type_id = TypeId::of::<P>();
        self.page_compression.retain(|(other, _)| *other != type_id);
        self.page_compression.push((type_id, compression));
        self
    }

    /// Where the requests of page `P` get its component tree (#767): by default, built anew for each.
    pub fn host_of<P: DataPage>(mut self, host: PageHost) -> Self {
        let type_id = TypeId::of::<P>();
        self.page_hosts.retain(|other| *other != type_id);
        if host == PageHost::Kept {
            self.page_hosts.push(type_id);
        }
        self
    }

    /// How many trees of [kept](PageHost::Kept) pages the application keeps at most, for all sessions (#767): 1000
    /// by default.
    pub fn kept_pages(mut self, limit: usize) -> Self {
        self.kept_pages = limit;
        self
    }

    /// Whether the pages' events bring the id of the browser tab they come from (#576), the one the JavaScript client
    /// keeps for each tab (#180), and the application gives it to the state store with each version they make
    /// ([`StateKey::tab`](crate::StateKey::tab)): a store with limits per tab, as
    /// [`MemoryStoreLimits::pages_per_tab`](crate::state::MemoryStoreLimits::pages_per_tab) and
    /// [`FileLimits`](crate::state::FileLimits) have, counts each page in the tab whose event wrote it last, so one
    /// tab's pages and events push out none of another's while the session's limits hold. A page no event of a tab
    /// wrote yet, opened by a link or without the client, is counted with the others of no tab. Off by default.
    pub fn state_per_tab(mut self, on: bool) -> Self {
        self.state_per_tab = on;
        self
    }

    /// Whether each page tells the user, when the browser runs no JavaScript, that it is off and parts of the page may
    /// not work (#835): a `<noscript>` at the start of the page's `<body>`, whose text is the application's text
    /// `bails-noscript`, else Bails' own in the page's language, English, German, Spanish or French, else in English.
    /// On by default; an application built on page loads alone, whose pages lose nothing without the client, turns it
    /// off.
    pub fn noscript_notice(mut self, on: bool) -> Self {
        self.noscript_notice = on;
        self
    }

    /// Whether the pages' Ajax updates replace their elements whole, as Wicket does, instead of morphing them (#852):
    /// off by default, so an update keeps the nodes that stay, with the focus, the caret and what the user typed. A
    /// component chooses for itself with [`ComponentExt::replaced_on_update`](crate::ComponentExt::replaced_on_update).
    pub fn replace_updates(mut self, on: bool) -> Self {
        self.replace_updates = on;
        self
    }

    /// The pages' veil while their requests wait or are on their way (#462): after how long it shows, or none; a page's
    /// render chooses its own with [`RenderContext::page_veil`](crate::RenderContext::page_veil). By default, the
    /// JavaScript client's `veilDelay`, 300 milliseconds, which a page's script may configure.
    pub fn veil(mut self, veil: crate::ajax::Veil) -> Self {
        self.veil = Some(veil);
        self
    }

    /// Looks the texts of pages and handlers up in `texts`, in each request's language, which its `Accept-Language`
    /// header chooses among the texts' languages ([`Texts::negotiate`]) (#11). By default there are none.
    ///
    /// The texts can be read again while the application runs, [`App::reload_texts`], and in [`Mode::Development`]
    /// those of a [directory](crate::TextsBuilder::dir) are when one of its files changes (#255).
    pub fn texts(mut self, texts: Texts) -> Self {
        self.texts = texts;
        self
    }

    /// Keeps `S` in each user's session: a `serde` struct with `Default`, which pages and handlers read and change
    /// with [`PageContext::session`](crate::PageContext::session) and
    /// [`EventContext::session`](crate::EventContext::session) (#28). By default the sessions keep no data of the
    /// application's, only the language the user chose.
    pub fn session<S: SessionData>(mut self) -> Self {
        self.session_type = Some(SessionType::of::<S>());
        self
    }

    /// Keeps `S` in each user's session for a module of the application, beside its own data and that of the other
    /// modules (#1875): read and changed as [`session`](Self::session) says, by its type. The session's record names it
    /// `name`, which stays the same from one release to the next. Given twice, with the same name and type, it is one.
    /// See [the sessions](crate::session).
    ///
    /// The [building](Self::build) panics when two modules share a name, or when `S` is the application's data or
    /// another module's.
    pub fn module_session<S: SessionData>(mut self, name: &'static str) -> Self {
        self.module_sessions.push((name, SessionType::of::<S>()));
        self
    }

    /// Keeps the sessions in `store`. By default they are kept in memory, in a [`MemorySessionStore`].
    pub fn session_store(mut self, store: impl SessionStore + 'static) -> Self {
        self.session_store = Some(Box::new(store));
        self
    }

    /// How long a session lives without a request, which renews it; 30 minutes by default.
    pub fn session_idle_timeout(mut self, timeout: Duration) -> Self {
        self.session_idle = timeout;
        self
    }

    /// How long a session lives at most, however often requests renew it; 12 hours by default.
    pub fn session_absolute_timeout(mut self, timeout: Duration) -> Self {
        self.session_absolute = timeout;
        self
    }

    /// Keeps the pages of a session that ended on its own, its time ran out or the session store let it go, for `ttl`
    /// more, so the user it was the session of goes on where they were once they log in again (#578). Off by default:
    /// the pages go with the session.
    ///
    /// A login names its user with [`EventContext::renew_session_for`](crate::EventContext::renew_session_for), or
    /// [`ResourceContext::renew_session_for`](crate::ResourceContext::renew_session_for): the state store then
    /// [claims](StateStore::claim) the session's new id for the user, which moves to it the pages that user's sessions
    /// [set aside](StateStore::set_aside) as they ended, and its own are set aside for them in turn. The browser finds
    /// them under the URLs they had: the address it was on, a bookmark, the back button, or the destination an
    /// [intercept](crate::lifecycle#intercepts) remembered. A logout,
    /// [`EventContext::end_session`](crate::EventContext::end_session), removes the session's pages as always, and so
    /// does a session whose login named no user. See [the sessions](crate::session#resumable-pages).
    ///
    /// The [sweep of the sessions](Self::session_sweep) runs, so the pages of a session that ended on its own are set
    /// aside before they expire; and a version of a page is kept at least the session's idle timeout and two of the
    /// sweep's periods after it was made, longer than the [state's time to live](Self::state_ttl) when that is shorter,
    /// so the sweep finds the pages a session's last request saved. A session the sweep does not see end, as one kept
    /// in the browser by a [`SealedSessionStore`](crate::SealedSessionStore), has its pages set aside by the next
    /// request of its browser, which finds it ended, while they last.
    ///
    /// # Panics
    ///
    /// In [`build`](Self::build), when the [state store](Self::store) [sets nothing aside](StateStore::sets_aside):
    /// [`MemoryStore`] does, and [`BackedStore`](crate::state::BackedStore) does with Bails' backings, on disk, in SQL
    /// and in Redis.
    pub fn resumable_pages(mut self, ttl: Duration) -> Self {
        self.resumable_pages = Some(ttl);
        self
    }

    /// Signs a visitor in again after their session ended (#1127), with the sign-in
    /// [`EventContext::stay_signed_in`](crate::EventContext::stay_signed_in) kept in `store`: at a `GET` of a page or a
    /// resource, before the access rule is asked. A sign-in lasts `ttl` from its last use.
    ///
    /// # Panics
    ///
    /// When `ttl` is less than a second, and in [`build`](Self::build), when the store's session data is not the
    /// [application's](Self::session).
    pub fn sign_in_store(mut self, store: impl SignInStore, ttl: Duration) -> Self {
        self.sign_ins = Some(SignIns::new(store, ttl));
        self
    }

    /// Writes the sessions' records in `format` (#233), an older one than
    /// [`SESSION_FORMAT`], the newest, which is written by default: for the first
    /// step of a [rolling deploy](crate::session#rolling-deploys) of a version of Bails that brings a new format, so
    /// the servers of the version before read what the new ones write. What came in a newer format is not written,
    /// and a session that kept it loses it. The application reads every format it knows, whatever it writes.
    /// [`build`](Self::build) refuses a format Bails does not know.
    pub fn session_format(mut self, format: u8) -> Self {
        self.session_format = format;
        self
    }

    /// Brings the pushes to the pages (#13) through `bus`, which the servers behind one load balancer share, so a push
    /// any of them sends reaches the pages that have their connections open to the others: Redis' publish and
    /// subscribe in `bails-redis`, or a bus of the application's own. By default a [`MemoryPushBus`], which suits one
    /// server.
    pub fn push_bus(mut self, bus: impl PushBus) -> Self {
        self.push.bus = Some(Arc::new(bus));
        self
    }

    /// How often a page's connection gets a heartbeat when nothing is pushed (#13), so proxies keep it open and the
    /// server finds those that broke; and how often, whatever was pushed, the server checks that the page's session
    /// lives still and asks the [access rule](crate::access#pushes) about the connection (#297), each connection's
    /// first check at a random moment within the first interval. 30 seconds by default: a right taken away stops the
    /// pushes within it. Each check reads the session from the store once, so 10 000 connections at 30 seconds read
    /// about 330 sessions a second. The heartbeats and the checks need the runtime's [`Timer`](crate::push::Timer),
    /// which the server's adapter puts into the requests' extensions, as `bails-axum` does: without it, a connection
    /// is asked as it opens alone.
    ///
    /// # Panics
    ///
    /// When `interval` is zero.
    pub fn push_heartbeat(mut self, interval: Duration) -> Self {
        assert!(!interval.is_zero(), "a heartbeat needs an interval");
        self.push.heartbeat = interval;
        self
    }

    /// The most connections of the pages a session may have open to this server at once (#13), 8 by default: a new one
    /// past it ends the session's oldest. And the most this server holds of all sessions, 10 000 by default: past it,
    /// a new one is answered with `503 Service Unavailable`, and the page tries again later.
    ///
    /// # Panics
    ///
    /// When either is 0.
    pub fn push_limits(mut self, per_session: usize, per_server: usize) -> Self {
        assert!(per_session > 0 && per_server > 0, "a page must be able to connect");
        self.push.per_session = per_session;
        self.push.per_server = per_server;
        self
    }

    /// How many of the last pushes this server keeps (#13), 256 by default, so a page whose connection broke gets those
    /// it missed when it connects again, to this server or to another, and a page that loaded gets those pushed to it
    /// while it loaded (#139). A page that missed an older one reloads: a server that sends many pushes while its pages
    /// load keeps more. With 0, every page that missed a push reloads.
    pub fn push_replay(mut self, pushes: usize) -> Self {
        self.push.replay = pushes;
        self
    }

    /// How long a page whose connection broke may take to connect again before the
    /// [connection listeners](Self::connection_listener) hear that it left (#1596), 15 seconds by default: a page that
    /// changes its topics, or whose network fails for a moment, is not told gone. The client tries again after about a
    /// second, and waits longer after each failure. A page the browser left says so as it goes (#1881), and has 2
    /// seconds, or this time when it is shorter, so one that reloads is not told gone either. With zero, every break is
    /// told at once.
    pub fn push_grace(mut self, grace: Duration) -> Self {
        self.push.grace = grace;
        self
    }

    /// Lets the pages connect by WebSocket (#14), for two-way, quick pages such as a chat: a page that subscribes to
    /// topics gets its pushes over a socket rather than over server-sent events, and sends its events over it rather
    /// than by Ajax, with the same answers ([`bails::socket`](crate::socket)). The socket needs a server's adapter that
    /// upgrades it, as `bails-axum`'s; a page whose socket cannot open, refused by a proxy or the server, keeps to
    /// server-sent events and Ajax, as do the pages of an application that does not call this.
    pub fn websockets(mut self) -> Self {
        self.push.sockets = true;
        self
    }

    /// Adds `listener` to the listeners of the application's Ajax answers (#152), after those added before: it sees,
    /// and adds to, every answer that updates a page, as Wicket's `AjaxRequestTarget.IListener`
    /// ([`listener`](crate::listener)).
    pub fn ajax_request_listener(mut self, listener: impl AjaxRequestListener) -> Self {
        self.ajax_listeners.push(Box::new(listener));
        self
    }

    /// Adds `listener` to the listeners of the application's requests (#181), after those added before: it runs as each
    /// request begins, once Bails resolved it, as its work completes, when it fails, mapping the failure to an answer of
    /// its own, and as it ends, as Wicket's `IRequestCycleListener` and `IExceptionMapper`
    /// ([`lifecycle`](crate::lifecycle)). An application without one pays nothing for them.
    pub fn request_listener(mut self, listener: impl RequestListener) -> Self {
        self.request_listeners.push(Box::new(listener));
        self
    }

    /// Adds `listener` to the listeners of the URLs Bails writes for the pages and the mounted resources (#181), after
    /// those added before: it may change their query, before anything is signed onto them, as Wicket's request mappers
    /// encode a page's URL ([URLs](crate::lifecycle#urls)).
    pub fn url_listener(mut self, listener: impl UrlListener) -> Self {
        self.routes.listen(Box::new(listener));
        self
    }

    /// Adds `listener` to the listeners of the application's sessions (#181), after those added before: it hears a
    /// session created, renewed by a login, its language changed, and its end ([Sessions](crate::lifecycle#sessions)).
    pub fn session_listener<L: SessionListener>(mut self, listener: L) -> Self {
        self.session_listeners.push(Named::new::<L>(Box::new(listener)));
        self
    }

    /// Counts the application's requests into `stats` on this server (#184), as Wicket's request logger: the sessions
    /// it started that live, the requests of each second of the last minute, how long each route's requests took, the
    /// slowest requests and the largest states of the pages ([`stats`](crate::stats)), which
    /// [`App::request_stats`] reads, as does any clone of `stats`. Nothing is counted by default.
    ///
    /// It names routes as they are mounted and kinds of requests, never a URL, a query, a session's id, a token or
    /// what a state holds, and its memory is bounded. It counts with a request listener and a session listener of its
    /// own, after the application's, so the server's adapter [sweeps](App::sweep_sessions) the sessions that ended on
    /// their own.
    pub fn request_stats(mut self, stats: RequestStats) -> Self {
        self.request_stats = Some(stats);
        self
    }

    /// Adds `listener` to the listeners of the application's pages (#181), after those added before: its guards may
    /// refuse a page before it is made, a stored version before it shows again (#266), or an event before its handler
    /// runs, and it hears a page made, loaded, its
    /// event handled, its version saved, its render, and its state gone ([Pages](crate::lifecycle#pages)).
    pub fn page_listener<L: PageListener>(mut self, listener: L) -> Self {
        self.page_listeners.push(Named::new::<L>(Box::new(listener)));
        self
    }

    /// Adds `listener` to the listeners of the pages' connections for pushes (#1596), after those added before: it
    /// hears a page connect to this server, change its topics, and go
    /// ([Connections](crate::lifecycle#connections)).
    pub fn connection_listener<L: ConnectionListener>(mut self, listener: L) -> Self {
        self.connection_listeners.push(Named::new::<L>(Box::new(listener)));
        self
    }

    /// The application's access rule (#160): asked for every page, after the page's own
    /// [access](DataPage::access), for every mounted resource, after the resource's own, and for every component that
    /// [needs](crate::ComponentExt::needs) something. See [`access`]. The last one given stands.
    pub fn access_rule<R: AccessRule>(mut self, rule: R) -> Self {
        self.access_rule = Some(Box::new(rule));
        self
    }

    /// The page an anonymous visitor goes to, at its URL with `params`, when a page or a resource answers
    /// [`SignIn`](crate::access::Access::SignIn) (#160): the session remembers where the browser was going, and the
    /// sign-in page's handler sends it on there after the login, with
    /// [`EventContext::continue_to_destination`]. Without one, a `SignIn` is refused with `403`, as on the sign-in
    /// page itself. See [`access`].
    ///
    /// # Panics
    ///
    /// When `params` cannot be written into a URL, and at [`build`](Self::build), when `P` is not mounted, or its URL
    /// cannot be written with them: mistakes of the code, found at startup.
    pub fn sign_in_page<P: DataPage>(mut self, params: P::Params) -> Self {
        let params = Written::of(&params)
            .unwrap_or_else(|error| panic!("the sign-in page's parameters cannot be written: {error}"));
        let url = move |routes: &Routes| routes.url_of_written::<P>(&params);
        self.sign_in_page = Some((TypeId::of::<P>(), Box::new(url)));
        self
    }

    /// Adds `listener` to the listeners of the rendering of the application's components (#181), after those added
    /// before: it hears each visible component start and finish rendering, and may change the start tag of its
    /// element, but what Bails keeps ([Rendering](crate::lifecycle#rendering)).
    pub fn component_listener<L: ComponentListener>(mut self, listener: L) -> Self {
        self.component_listeners.push(Named::new::<L>(Box::new(listener)));
        self
    }

    /// Adds `listener` to the listeners of the configure step of the application's components (#1589), after those
    /// added before: it hears each component configured, and may hide or disable it, for its events too
    /// ([Configuring](crate::lifecycle#configuring)).
    pub fn configure_listener<L: ConfigureListener>(mut self, listener: L) -> Self {
        self.configure_listeners.push(Named::new::<L>(Box::new(listener)));
        self
    }

    /// Adds `listener` to the listeners of the application's start and stop (#181), after those added before
    /// ([The application](crate::lifecycle#the-application)).
    pub fn application_listener<L: ApplicationListener>(mut self, listener: L) -> Self {
        self.application_listeners.push(Named::new::<L>(Box::new(listener)));
        self
    }

    /// How often the sessions that ended on their own are swept (#181), so the session listeners hear of their end:
    /// every minute by default. The sweep runs only when the application has session listeners, a
    /// [`session_end_page`](Self::session_end_page), or [`resumable_pages`](Self::resumable_pages)
    /// ([`App::sweep_sessions`]).
    ///
    /// # Panics
    ///
    /// When `every` is zero.
    pub fn session_sweep(mut self, every: Duration) -> Self {
        assert!(!every.is_zero(), "the sessions cannot be swept every 0 seconds");
        self.session_sweep = every;
        self
    }

    /// Sends the browsers showing a session's pages to `page`, a path of the application's such as `/logged-out`,
    /// once the session ends on its own, its time ran out or the store let it go (#577). The sweep of the sessions
    /// pushes it to the pages with a connection on every server; every page asks [`SESSION_PATH`] once the idle
    /// timeout passed since its last request. Neither renews the session.
    ///
    /// # Panics
    ///
    /// When `page` is not a path of the application's.
    pub fn session_end_page(self, page: impl Into<String>) -> Self {
        self.session_guard(SessionEndGuard::new(page).warning(Duration::ZERO))
    }

    /// Guards the sessions of every page of the application (#793), in place of
    /// [`session_end_page`](Self::session_end_page): the browser goes to the guard's page once the session ended on its
    /// own, and before, the page warns with a count-down and a button that keeps the session. Work that must not be
    /// cut off, as a form's files on their way, holds the session meanwhile: the page keeps it, and does not warn.
    /// See [`SessionEndGuard`].
    pub fn session_guard(mut self, guard: SessionEndGuard) -> Self {
        self.session_guard = Some(guard);
        self
    }

    /// How long each application listener's [`stopping`](crate::lifecycle::ApplicationListener::stopping) may take
    /// when the application stops (#181), 30 seconds by default: past it, it is logged and left, so the server does
    /// not hang as it stops. The wait needs the runtime's [`Timer`](crate::push::Timer), which the server's adapter
    /// gives (`bails-axum`); without one, the application waits for each to end.
    pub fn stop_timeout(mut self, timeout: Duration) -> Self {
        self.stop_timeout = timeout;
        self
    }

    /// Adds `item` to the head of every page, or of those it names, and of their Ajax answers (#182), as Wicket's
    /// header contributor listeners: a style sheet, a script, an icon or a `<meta>` that no page then writes itself.
    /// A [`HeadItem`](crate::HeadItem) goes to every page, before the items its components ask for; a
    /// [`GlobalHeadItem`] may go after them, or only to the pages of a type or mounted
    /// under a path. The items come in the order added. The pages of the [`ErrorPages`] get none. See
    /// [`head`](crate::head).
    ///
    /// ```
    /// use bails::head::{CrossOrigin, HeadItem, LinkRel};
    ///
    /// let app = bails::App::builder()
    ///     .head(HeadItem::meta("viewport", "width=device-width, initial-scale=1"))
    ///     .head(HeadItem::link(LinkRel::Icon, "/favicon.svg"))
    ///     .head(HeadItem::style("/assets/site-5d41402a.css"))
    ///     .head(
    ///         HeadItem::script("https://cdn.example.com/stats.js")
    ///             .classic()
    ///             .asynchronous()
    ///             .integrity("sha384-oqVuAfXRKap7fdgcCY5uykM6+R9GqQ8K/uxy9rx7HNQlGYl1kPzQho1wx4JwY8wC")
    ///             .crossorigin(CrossOrigin::Anonymous),
    ///     )
    ///     .build();
    /// ```
    ///
    /// # Panics
    ///
    /// When the item would not be written: a script, a style sheet or a link whose URL has another scheme than
    /// `http` and `https`, a user name, a backslash or a space, a malformed integrity, a `<meta>` named `http-equiv`
    /// or `charset`, or another item it [needs](crate::HeadItem::needs); or when a path it goes under is malformed or
    /// has a `{…}` segment: mistakes of the code, found at startup.
    pub fn head(mut self, item: impl Into<GlobalHeadItem>) -> Self {
        self.head.add(item.into());
        self
    }

    /// Adds `decorator`, after those added before: it sees, and changes, the head items of every page and of every
    /// Ajax answer before they are written (#182), as Wicket's header response decorators: it reorders them, drops,
    /// replaces or adds items, defers scripts or moves them to the end of the `<body>`. See
    /// [`HeadDecorator`].
    pub fn head_decorator(mut self, decorator: impl HeadDecorator) -> Self {
        self.head.decorate(Box::new(decorator));
        self
    }

    /// Serves `bundle`, several assets as one file, and writes it for each head item that asks for one of its parts, once
    /// (#182), as Wicket's resource bundles: in [`Mode::Production`], unless [`bundling`](Self::bundling) says
    /// otherwise. Its parts are served too. See [`Bundle`].
    ///
    /// A bundle of style sheets is joined here, once, and each sheet reads as on its own: its relative `url()`s, and
    /// the strings of its `image-set()`s, are written relative to the bundle's folder, without `.` and `..` segments,
    /// so they hold below a [base path](Self::base_path) too (#199); a leading `@charset "utf-8"` and the comments that
    /// name a source map go.
    ///
    /// # Panics
    ///
    /// When the bundle has no parts, a part is the bundle itself, another bundle or a part of another, a part is not of
    /// the bundle's content type, or a name is malformed; and for a style sheet with an `@import`, an `@namespace`
    /// past the first sheet, another `@charset` than UTF-8, a URL that climbs above `/_bails/` or holds a backslash or
    /// a control character, a function or at-rule named with an escape, or a comment, string, block or parenthesis it
    /// does not close: mistakes of the code, found at startup.
    pub fn bundle(mut self, bundle: Bundle) -> Self {
        self.head.bundles.add(bundle, &mut self.assets);
        self
    }

    /// Writes the [bundles](Self::bundle) for their parts' head items when `bundling`, and the parts themselves when
    /// not: by default in [`Mode::Production`] and not in [`Mode::Development`], where each part keeps its own name,
    /// content and source map.
    pub fn bundling(mut self, bundling: bool) -> Self {
        self.bundling = Some(bundling);
        self
    }

    /// Writes the head items of the application's [assets](mod@crate::asset) with their minified forms when
    /// `minifying` (#323), and with the assets as written when not: by default in [`Mode::Production`] and not in
    /// [`Mode::Development`], where each asset is read again from its file. An asset's minified form is its own, as
    /// `cart.min.js` next to `cart.js` gives it ([`Asset::minified`]), or what the [`minifier`](Self::minifier) makes
    /// of it; each is served at the URL of its own content, with its own `integrity`. The [bundles](Self::bundle) of
    /// style sheets are joined from their parts' minified forms. See [Minified](mod@crate::asset#minified).
    pub fn minifying(mut self, minifying: bool) -> Self {
        self.minifying = Some(minifying);
        self
    }

    /// Makes the minified form of each of the application's [assets](mod@crate::asset) that has none of its own (#323),
    /// as a JavaScript or CSS compressor: run once for each, when the application is built, and kept for its life. Its
    /// forms are served in both modes, so their URLs answer with them in both, and its head items take them when it
    /// [minifies](Self::minifying). None by default; Bails brings none, and the application one of a crate of its
    /// choice, or gives it only in production. See [`Minifier`].
    ///
    /// # Panics
    ///
    /// [`build`](Self::build) panics when the minifier fails on an asset, naming the asset and the error: the
    /// application is not built with an asset whose head items would ask for what it does not serve.
    pub fn minifier(mut self, minifier: impl Minifier + 'static) -> Self {
        self.minifier = Some(Box::new(minifier));
        self
    }

    /// Gives every head item of one of the application's [assets](mod@crate::asset) or bundles that has no `integrity` the
    /// hash of the file it asks for (#182, [`Asset::integrity`]): its scripts, style sheets and preload links, which the
    /// browser then refuses if what it fetched differs, as a proxy that changed it. Off by default; the assets are of
    /// the site's own origin, so the items need no `crossorigin`.
    pub fn asset_integrity(mut self, give: bool) -> Self {
        self.asset_integrity = give;
        self
    }

    /// Runs `handler` when a component of any page announces a payload of type `T` to the whole page, or to the
    /// components around it, as Wicket's `Application.onEvent` (#185, [`announce`](crate::announce)): after those
    /// added before, and, for an announcement to the whole page, before its components hear it. The context acts for
    /// the page's root; the application's listeners see no page's state.
    ///
    /// ```
    /// use bails::App;
    ///
    /// struct Saved {
    ///     id: u64,
    /// }
    ///
    /// let app = App::builder()
    ///     .on_announce(|saved: &Saved, _cx| tracing::info!(id = saved.id, "saved"))
    ///     .build();
    /// ```
    pub fn on_announce<T, F>(mut self, handler: F) -> Self
    where
        T: Send + Sync + 'static,
        F: Fn(&T, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.hears.push(AppListener::new(handler));
        self
    }

    /// Announces an [`AjaxAnswer`](crate::AjaxAnswer) to the page as each Ajax answer that updates components is made,
    /// when `announce` (#1404): a component that listens for it adds itself to every such answer, as Wicket's
    /// components hear its `AjaxRequestTarget` in their `onEvent`. Off by default, so that an Ajax request does not
    /// walk the page to find the listeners. See [Every Ajax answer](crate::announce#every-ajax-answer).
    pub fn announce_ajax_answers(mut self, announce: bool) -> Self {
        self.announce_ajax_answers = announce;
        self
    }

    /// Hands the panics the application answers with a `500` (#156) to the panic hook it found too, when `forward`:
    /// the hook of an error reporter, or Rust's own, which prints them. By default Bails logs each once, with
    /// `tracing::error!`, and the hook before it does not see it, so it is not printed twice. See
    /// [Panics](crate::app#panics).
    pub fn forward_panics(mut self, forward: bool) -> Self {
        self.forward_panics = forward;
        self
    }

    /// Sends `headers` on the answers (#188): by default, [`SecurityHeaders::default`], `X-Content-Type-Options`
    /// and `Referrer-Policy` on every answer, `X-Frame-Options` and `Cross-Origin-Opener-Policy` on HTML and XML
    /// answers, and no HSTS. A header the answer has already, the application's own, is left as it is. See
    /// [`headers`](crate::headers).
    pub fn security_headers(mut self, headers: SecurityHeaders) -> Self {
        self.security_headers = headers;
        self
    }

    /// The application.
    ///
    /// # Panics
    ///
    /// When the [session format](Self::session_format), the [page state format](Self::page_state_format) or the
    /// [spent mark format](Self::spent_mark_format) it is given is one Bails does not know (#233, #398), and when a
    /// [redirect origin](Self::redirect_origins) is `http://` and the application does not run in development (#372).
    pub fn build(mut self) -> App {
        assert!(
            (1..=SESSION_FORMAT).contains(&self.session_format),
            "Bails writes the session formats 1 to {SESSION_FORMAT}, not {}",
            self.session_format
        );
        assert!(
            (1..=PAGE_STATE_FORMAT).contains(&self.page_state_format),
            "Bails writes the page state formats 1 to {PAGE_STATE_FORMAT}, not {}",
            self.page_state_format
        );
        assert!(
            (1..=SPENT_MARK_FORMAT).contains(&self.spent_mark_format),
            "Bails spends the spent mark formats 1 to {SPENT_MARK_FORMAT}, not {}",
            self.spent_mark_format
        );
        assert!(
            self.https_pages.is_empty() || self.https.is_some(),
            "pages require HTTPS, but the application has no `AppBuilder::https` that names where to send them"
        );
        for (type_id, name) in &self.expired_events {
            assert!(
                self.routes.mounts_page(*type_id),
                "run_expired_events_of names {name}, which is not mounted as a page"
            );
        }
        if self.language_prefix {
            for language in self.texts.languages() {
                let tag = language.to_string();
                assert!(
                    !self.routes.any_under(std::slice::from_ref(&tag)),
                    "a page or a resource is mounted under `/{tag}`, which the language prefix takes for the language \
                     `{tag}`"
                );
            }
        }
        let base = self.base_path.as_deref().map(|path| {
            BasePath::new(path).unwrap_or_else(|problem| {
                panic!(
                    "cannot serve the application under `{}`: {problem}",
                    path.escape_debug()
                )
            })
        });
        panics::install();
        let may_commit = !self.request_listeners.is_empty();
        // The statistics count with listeners of their own, after the application's (#184).
        if let Some(stats) = &self.request_stats {
            let (requests, sessions) = stats.listeners();
            self.request_listeners.push(Box::new(requests));
            self.session_listeners.push(Named::new::<Counting>(Box::new(sessions)));
        }
        let home = match self.home {
            Some(home) => Some(home(&self.routes).unwrap_or_else(|error| panic!("cannot make the home page: {error}"))),
            None => self.routes.root_home(),
        };
        self.routes.set_home(home);
        // A warning, not a panic: a program may hold templates another of its applications renders.
        for broken in self.routes.broken_links() {
            tracing::warn!("a template links to no page of the application: {broken}");
        }
        // The development aids, never in production (#184).
        let debug = debug::DebugAids::new(self.mode, self.client_log, self.debug_bar);
        for asset in debug.iter().flat_map(debug::DebugAids::assets) {
            self.assets.add(asset);
        }
        let bundling = self.bundling.unwrap_or(self.mode == Mode::Production);
        // The minified forms (#323), made once the application has all its assets, whatever the order it was given
        // them, its bundles and its minifier in; then the bundles, of the forms their parts' items take.
        let minifying = self.minifying.unwrap_or(self.mode == Mode::Production);
        self.assets.minify(minifying, self.minifier.take().as_deref());
        self.head.bundles.minify(&mut self.assets);
        let integrity = self.asset_integrity.then(|| self.assets.integrities());
        self.head
            .bundles
            .finish(bundling, self.assets.minified_forms(), integrity);
        self.head.needs = AssetNeeds::new(&self.assets, &mut self.head.bundles);
        self.head.check_needs();
        if self.mode == Mode::Development && self.assets.unsourced() {
            tracing::warn!(
                "the application runs in development mode, but assets of `asset!` were built without debug assertions, \
                 as by `--release`, so they carry no files to read again: they are served as they were compiled"
            );
        }
        let secret = self.secret.unwrap_or_else(|| {
            let mut secret = [0; 32];
            getrandom::fill(&mut secret).expect("the operating system gives random bytes");
            secret
        });
        for (type_id, name) in &self.sealed_pages {
            assert!(
                self.routes.mounts_page(*type_id),
                "seal_urls_of names {name}, which is not mounted as a page"
            );
        }
        for (type_id, name) in &self.sealed_resources {
            match self.routes.seals_resource(*type_id) {
                Some(true) => {}
                Some(false) => panic!("seal_resource_urls_of names {name}, whose URLs may not be sealed"),
                None => panic!("seal_resource_urls_of names {name}, which is not mounted as a resource"),
            }
        }
        let secrets: Vec<[u8; 32]> = std::iter::once(secret).chain(self.previous_secrets).collect();
        // Before any URL is written, as the sign-in page's below.
        let sealed: Vec<TypeId> = self
            .sealed_pages
            .iter()
            .chain(&self.sealed_resources)
            .map(|(type_id, _)| *type_id)
            .collect();
        self.routes
            .seal_urls(self.seal_urls, self.seal_resource_urls, &sealed, &secrets);
        let bus = self.push.bus.clone().unwrap_or_else(|| Arc::new(MemoryPushBus::new()));
        let heard = connections::Connections::new(self.connection_listeners, self.forward_panics, self.push.grace);
        let hub = Hub::new(self.push.per_session, self.push.per_server, self.push.replay).heard_by(heard);
        let hub = Arc::new(hub);
        let store = self.store.unwrap_or_else(|| Box::new(MemoryStore::new()));
        assert!(
            self.resumable_pages.is_none() || store.sets_aside(),
            "the pages are resumable, but the state store sets no pages aside for their user's next login: see \
             `AppBuilder::resumable_pages`"
        );
        let renders = match self.spent_set {
            _ if store.spends_renders() => {
                if self.spent_set.is_some() {
                    tracing::info!("the state store spends the renders itself (#176): the spent set is not used");
                }
                renders::Renders::Store
            }
            Some(set) => renders::Renders::Shared(renders::SharedRenders::new(set, &secret, self.spent_mark_format)),
            None => {
                tracing::info!(
                    "the state store does not spend renders (#176): this server keeps the spent renders in its \
                     memory, so an event sent again to another server runs again; a spent set the servers share \
                     keeps them for all (#198)"
                );
                renders::Renders::Memory(renders::MemoryRenders::new())
            }
        };
        let duplicate_tabs = Tabs::new(self.duplicate_tabs, &self.routes, self.page_duplicate_tabs);
        let sign_in = self.sign_in_page.map(|(type_id, url)| SignInPage {
            type_id,
            url: url(&self.routes).unwrap_or_else(|error| panic!("the sign-in page has no URL: {error}")),
        });
        let mounted_error_pages = self
            .mounted_error_pages
            .into_iter()
            .map(|(kind, page)| {
                let page = page(&self.routes)
                    .unwrap_or_else(|error| panic!("cannot make the page for the errors of kind {kind:?}: {error}"));
                (kind, page)
            })
            .collect();
        // The URLs kept as paths within the application are made: those written from now on, outside a request, begin
        // with the base path (#199), as those of a request do.
        self.routes.set_base(base.clone());
        // The other sites the browser may be sent to (#372), which a policy's `form-action` lets the forms reach.
        let sites = sites::Sites::new(std::mem::take(&mut self.redirect_origins), self.mode);
        self.security_headers.allow_form_targets(&sites.sources());
        self.routes.set_sites(sites);
        let session_cookies = SessionCookies::new(self.mode == Mode::Production, base.as_ref());
        let sign_ins = self
            .sign_ins
            .map(|sign_ins| sign_ins.built(self.session_type, self.mode == Mode::Production, base.as_ref()));
        self.head.base = base.clone();
        if let Some(base) = &base {
            self.security_headers.under(base);
        }
        let delivered = Arc::downgrade(&hub);
        // Every push the bus brings, from this server or another, is checked before the hub takes it (#374).
        let sites = Arc::clone(self.routes.sites());
        bus.listen(Arc::new(move |pushed| {
            if let Some(hub) = delivered.upgrade()
                && let Some(pushed) = push::sent_to_sites(pushed, &sites)
            {
                hub.deliver(pushed);
            }
        }));
        // The page of a session that ended on its own is pushed by a session listener of its own (#577).
        let session_end = self.session_guard.map(|guard| {
            let page = SessionEndPage::new(&guard, base.as_ref(), self.session_idle);
            self.session_listeners
                .push(Named::new::<SessionEndPush>(Box::new(SessionEndPush {
                    pusher: Pusher::new(bus.clone(), Arc::downgrade(&hub)),
                    url: Arc::clone(&page.url),
                })));
            page
        });
        let texts = Arc::new(Shelf::new(self.texts.warning_of_hidden(self.mode == Mode::Development)));
        let live_reload = (self.mode == Mode::Development && self.live_reload).then(|| LiveReload::new(&texts));
        let app = App {
            inner: Arc::new(Inner {
                session_end,
                pusher: Pusher::new(bus, Arc::downgrade(&hub)),
                hub,
                push: self.push,
                routes: self.routes,
                store,
                renders,
                mode: self.mode,
                development: development::Guard::new(self.mode == Mode::Development, self.development_from_anywhere),
                poll_interval: self.poll_interval,
                live_reload,
                debug,
                debug_figures: self.debug_figures,
                secret,
                state_ttl: match self.resumable_pages {
                    // The sweep finds the pages of a session that ended on its own before they expire (#578).
                    Some(_) => self
                        .state_ttl
                        .max(self.session_idle.saturating_add(self.session_sweep.saturating_mul(2))),
                    None => self.state_ttl,
                },
                stateless_events_ttl: self.stateless_events_ttl,
                state_limit: self.state_limit,
                page_state_format: self.page_state_format,
                newer_page_found: AtomicBool::new(false),
                stale_wait: self.stale_wait,
                detached_events: self.detached_events,
                detached: Arc::new(AtomicUsize::new(0)),
                leavings: leaving::Leavings::default(),
                left_versions: leaving::LeftVersions::default(),
                body_limit: self.body_limit,
                body_idle_timeout: self.body_idle_timeout,
                slowed: Arc::default(),
                uploads_read: Arc::default(),
                origins: self.origins,
                cookie_domains: self.cookie_domains.into(),
                language_cookie: self.language_cookie.map(Arc::new),
                language_prefix: self.language_prefix,
                base,
                base_stripped: self.base_path_stripped,
                mounted_error_pages,
                ajax_errors: self.ajax_errors,
                error_pages: self.error_pages.unwrap_or_else(|| Box::new(DefaultErrorPages)),
                expired_pages: self.expired_pages,
                https: self.https.map(|https| https::Guard::new(https, self.https_pages)),
                public_origin: self.public_origin,
                fallback: self.fallback,
                duplicate_tabs,
                compression: self.compression,
                page_compression: self.page_compression.into_iter().collect(),
                expired_events: self.expired_events.into_iter().map(|(type_id, _)| type_id).collect(),
                kept: self.page_hosts.into_iter().collect(),
                kept_trees: host::KeptTrees::new(self.kept_pages),
                state_per_tab: self.state_per_tab,
                noscript_notice: self.noscript_notice,
                replace_updates: self.replace_updates,
                veil: self.veil,
                texts,
                assets: self.assets,
                extensions: self.extensions,
                file_parts: self.file_parts,
                file_limit: self.file_limit,
                file_count_limit: self.file_count_limit,
                uploads: TempStore::new(
                    self.upload_dir.unwrap_or_else(default_upload_dir),
                    self.upload_memory_limit,
                )
                .with_room(
                    (self.upload_room.is_some() || self.upload_room_per_session.is_some())
                        .then(|| Room::new(self.upload_room, self.upload_room_per_session)),
                ),
                ajax_listeners: self.ajax_listeners,
                hears: self.hears,
                request_listeners: self.request_listeners,
                may_commit,
                session_listeners: self.session_listeners,
                request_stats: self.request_stats,
                application_listeners: self.application_listeners,
                page_listeners: self.page_listeners,
                component_listeners: self.component_listeners,
                configure_listeners: self.configure_listeners,
                running: running::Running::new(self.session_sweep, self.stop_timeout),
                forward_panics: self.forward_panics,
                announce_ajax_answers: self.announce_ajax_answers,
                security_headers: self.security_headers,
                page_policies: self.page_policies,
                head: self.head,
                csp_reports: CspReports::default(),
                access: access::Guard::new(self.access_rule, sign_in),
                sign_ins,
                sessions: Sessions {
                    store: self
                        .session_store
                        .unwrap_or_else(|| Box::new(MemorySessionStore::new())),
                    types: SessionTypes::new(self.session_type, self.module_sessions),
                    idle: self.session_idle,
                    absolute: self.session_absolute,
                    secrets,
                    cookies: session_cookies,
                    format: self.session_format,
                    newer_found: AtomicBool::new(false),
                    resume: self.resumable_pages,
                },
            }),
        };
        app.started();
        app
    }
}

/// The system's temporary directory; on `wasm32-unknown-unknown`, which has no file system and panics when asked for
/// it, none, so that uploads larger than the memory limit fail there (#752).
fn default_upload_dir() -> std::path::PathBuf {
    if cfg!(all(target_arch = "wasm32", target_os = "unknown")) {
        std::path::PathBuf::new()
    } else {
        std::env::temp_dir()
    }
}

impl<B> Service<Request<B>> for App
where
    B: http_body::Body<Data = Bytes> + Send + 'static,
    B::Error: Into<BoxError>,
{
    type Response = Response<Body>;
    type Error = Infallible;
    type Future = BoxFuture<'static, Result<Response<Body>, Infallible>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, mut request: Request<B>) -> Self::Future {
        let inner = Arc::clone(&self.inner);
        Box::pin(async move {
            // Read before the request is answered: whether it came over HTTPS, for HSTS, as the application's HTTPS judges
            // it when it has one (#184), which the cookies and the downloads read then too.
            let over_https = inner.https.as_ref().map(|guard| guard.https().over_https(&request));
            let transport = match (over_https, &inner.https) {
                (Some(secure), Some(guard)) => {
                    request.extensions_mut().insert(OverHttps(secure));
                    inner.security_headers.transport_if(secure && guard.https().hsts_host())
                }
                _ => inner.security_headers.transport(&request),
            };
            // And as the cookies and the downloads judge it, for the policy's reports over the Reporting API (#202).
            let secure = crate::headers::over_https(request.extensions(), request.uri(), request.headers());
            // The address the request came from, past the proxies the application trusts (#1130).
            let guard = inner.https.as_ref().map(https::Guard::https);
            request.extensions_mut().remove::<ClientAddress>();
            if let Some(client) = https::client_address(&request, guard) {
                request.extensions_mut().insert(ClientAddress(client));
            }
            // The origin the request came to, which makes the full URLs its contexts write (#475): over HTTPS as the
            // application's HTTPS judges it, else only by its own scheme or TLS, never by a header anyone may send.
            let tls = over_https.unwrap_or_else(|| {
                request.uri().scheme() == Some(&http::uri::Scheme::HTTPS)
                    || request.extensions().get::<https::Tls>().is_some()
            });
            if let Some(origin) = crate::origin::of(&request, inner.public_origin.as_deref(), guard, tls) {
                request.extensions_mut().insert(origin);
            }
            // The answer's nonce, which its HTML and its Content-Security-Policy share (#183), made when first read.
            let nonce = inner.security_headers.policies().next().map(|_| CspNonce::default());
            if let Some(nonce) = &nonce {
                request.extensions_mut().insert(nonce.clone());
            }
            // The pages whose own policies the answer follows (#1592).
            let pages = (!inner.page_policies.is_empty()).then(AnsweredPages::default);
            request.extensions_mut().remove::<AnsweredPages>();
            if let Some(pages) = &pages {
                request.extensions_mut().insert(pages.clone());
            }
            // An application in development mode answers only the machines near it (#272).
            let mut response = match inner.development.check(request.extensions()) {
                Some(refused) => refused,
                None => match inner.plain_http(&request, over_https) {
                    Some(refused) => refused,
                    // A request outside the base path is not the application's (#199).
                    None => match inner.within_base(request) {
                        Ok(request) => inner.respond(request).await,
                        Err(outside) => outside,
                    },
                },
            };
            pages
                .and_then(|pages| inner.headers_of(&pages))
                .as_ref()
                .unwrap_or(&inner.security_headers)
                .apply(response.headers_mut(), transport, nonce.as_ref(), secure);
            Ok(response)
        })
    }
}

/// What the application is made of, shared by its clones.
pub(crate) struct Inner {
    pub(crate) routes: Routes,
    store: Box<dyn StateStore>,
    /// Where the renders are spent (#176).
    renders: renders::Renders,
    pub(crate) mode: Mode,
    /// What refuses the public peers of an application in development mode (#272).
    development: development::Guard,
    /// How often, at most, the files of a template are looked at in development mode (#255).
    pub(crate) poll_interval: Duration,
    /// The pages' live reload, in development mode when asked for (#255).
    pub(crate) live_reload: Option<LiveReload>,
    /// The development aids it turned on (#184), never in production.
    pub(crate) debug: Option<debug::DebugAids>,
    /// The application's own figures in the debug bar (#1149).
    pub(crate) debug_figures: Vec<debug::Figure>,
    pub(crate) secret: [u8; 32],
    state_ttl: Duration,
    /// How long the events of a page that takes them without a session run (#1611).
    stateless_events_ttl: Duration,
    pub(crate) state_limit: usize,
    /// The format the versions of the pages' states are written in (#233).
    pub(crate) page_state_format: u8,
    /// Whether a version of a page's state of a newer format was found, which is logged once (#233).
    pub(crate) newer_page_found: AtomicBool,
    stale_wait: Duration,
    /// How many events may run detached from their connections at once (#176).
    detached_events: usize,
    /// How many run so.
    detached: Arc<AtomicUsize>,
    /// The events sent as their page is left (#1219), which run or wait for their turn.
    leavings: leaving::Leavings,
    /// What such events saved under other tokens (#1289).
    left_versions: leaving::LeftVersions,
    body_limit: usize,
    /// How long a request's body may stop coming (#178).
    body_idle_timeout: Duration,
    /// The requests of each session its slowdown slows down now (#419).
    slowed: Arc<crate::slowdown::Slowed>,
    /// How much of each session's uploads was read (#1347).
    uploads_read: Arc<upload_status::UploadsRead>,
    origins: Vec<String>,
    /// The domains the application's cookies may name (#239).
    pub(crate) cookie_domains: Arc<[String]>,
    /// The cookie the language a user chose is kept in, besides the session (#224).
    language_cookie: Option<Arc<LanguageCookie>>,
    /// Whether a path may begin with one of the texts' languages (#184).
    language_prefix: bool,
    /// The base path the application is served under (#199).
    pub(crate) base: Option<BasePath>,
    /// Whether the requests come without the base path (#330).
    base_stripped: bool,
    error_pages: Box<dyn ErrorPages>,
    /// The mounted pages for the errors of each kind (#1029).
    mounted_error_pages: HashMap<ErrorKind, routes::Home>,
    /// What the client shows when an Ajax request fails (#1138).
    ajax_errors: AjaxErrors,
    /// What a request for a page whose version expired is answered with (#184).
    expired_pages: ExpiredPages,
    /// What sends the requests over plain HTTP to HTTPS (#184).
    https: Option<https::Guard>,
    /// The origin the browsers reach the application at, when the builder said (#475).
    public_origin: Option<String>,
    /// What answers a request for a path nothing is mounted at (#184).
    fallback: Option<Fallback>,
    /// Where a page a second tab shows goes (#180).
    duplicate_tabs: Tabs,
    /// How the Ajax answers are compressed (#768), and how those of the pages that say otherwise.
    pub(crate) compression: crate::Compression,
    pub(crate) page_compression: HashMap<TypeId, crate::Compression>,
    /// The pages whose events run on the page started again when its version expired (#1126).
    expired_events: HashSet<TypeId>,
    /// The pages whose trees are kept between requests (#767), and the trees.
    pub(crate) kept: HashSet<TypeId>,
    pub(crate) kept_trees: host::KeptTrees,
    /// Whether the events bring their tab's id, for the store (#576).
    pub(crate) state_per_tab: bool,
    /// Whether the pages show a notice when JavaScript is off (#835).
    pub(crate) noscript_notice: bool,
    pub(crate) replace_updates: bool,
    /// The pages' veil, unless a page's render chose its own (#462); none for the client's `veilDelay`.
    pub(crate) veil: Option<crate::ajax::Veil>,
    /// The application's texts, which can be read again while it runs (#255); each request answers with those of its
    /// start, [`Exchange::texts`].
    texts: Arc<Shelf>,
    sessions: Sessions,
    /// The sign-ins that outlast the session (#1127).
    sign_ins: Option<SignIns>,
    /// The assets served under `/_bails/` (#61), the JavaScript client among them.
    assets: Assets,
    /// What [`AppBuilder::extension`] puts into every request's extensions.
    extensions: Vec<AddExtension>,
    /// What takes the files of the forms' submits (#66).
    file_parts: Option<Box<dyn FileParts>>,
    file_limit: u64,
    file_count_limit: usize,
    /// Where Bails' file fields keep their files while their requests are handled (#177).
    uploads: TempStore,
    /// The page the browsers of a session that ended on its own go to (#577).
    session_end: Option<SessionEndPage>,
    /// What sends pushes to the pages, through the application's bus (#13).
    pusher: Pusher,
    /// This server's connections of the pages (#13).
    hub: Arc<Hub>,
    push: PushOptions,
    /// The listeners of the Ajax answers (#152), in order.
    pub(crate) ajax_listeners: Vec<Box<dyn AjaxRequestListener>>,
    /// The application's listeners of the announcements of the pages' components (#185), in order.
    pub(crate) hears: Vec<AppListener>,
    /// The listeners of the application's requests (#181), in order.
    request_listeners: Vec<Box<dyn RequestListener>>,
    /// The listeners of the application's sessions (#181), in order.
    session_listeners: Vec<Named<dyn SessionListener>>,
    /// The statistics of its requests, when it counts them (#184).
    pub(crate) request_stats: Option<RequestStats>,
    /// The listeners of the application's start and stop (#181), in order.
    application_listeners: Vec<Named<dyn ApplicationListener>>,
    /// The listeners of the application's pages (#181), in order.
    page_listeners: Vec<Named<dyn PageListener>>,
    /// The listeners of the rendering of the application's components (#181), in order.
    component_listeners: Vec<Named<dyn ComponentListener>>,
    /// The listeners of the configure step of the application's components (#1589), in order.
    pub(crate) configure_listeners: Vec<Named<dyn ConfigureListener>>,
    /// Whether the application stops, and what sweeps its sessions (#181).
    running: running::Running,
    /// Whether the panics answered go to the panic hook before Bails' too (#156).
    pub(crate) forward_panics: bool,
    /// Whether each Ajax answer that updates components is announced (#1404).
    pub(crate) announce_ajax_answers: bool,
    /// Whether the application has request listeners, whose `completing` may commit what an event wrote (#1697).
    may_commit: bool,
    /// The security headers of every answer (#188).
    security_headers: SecurityHeaders,
    /// What the pages of these types add to the policy for themselves (#1592).
    page_policies: HashMap<TypeId, PagePolicy>,
    /// The application's head items and decorators (#182).
    pub(crate) head: PageHead,
    /// The reports of violations of the Content Security Policy taken, when the policy asks for them (#183).
    csp_reports: CspReports,
    /// The access rule and the sign-in page (#160).
    pub(crate) access: access::Guard,
}

/// A request being answered.
pub(crate) struct Exchange {
    pub(crate) parts: Parts,
    /// The request's session (#28), which its contexts read and change, and which a download's resource shares (#179).
    pub(crate) session: Arc<SessionCell>,
    pub(crate) ajax: bool,
    /// The page's URL without Bails' own parameters.
    pub(crate) base: String,
    /// Whether the request is for a resource (#26), which makes no session and answers errors by what it accepts.
    pub(crate) resource: bool,
    /// The language the request is answered in: the one the user chose, or the one its `Accept-Language` asks for
    /// (#11, #28).
    pub(crate) language: Language,
    /// The locale its numbers and dates are written in (#244): its language, with the region the user chose or the
    /// browser asks for.
    pub(crate) locale: Language,
    /// The application's texts as they were when the request started, which it answers with to its end, should they be
    /// read again meanwhile (#255).
    pub(crate) texts: Arc<Texts>,
    /// The page instance a download's ticket names (#179), whose state alone the component's resource it reads may be
    /// of.
    instance: Option<InstanceId>,
    /// The version the request spent a render for (#176), until it saves what its event made: should it fail before,
    /// the page as it was is saved as that version, marked as failed.
    unsaved: std::sync::Mutex<Option<renders::Unsaved>>,
    /// The page without a session the request makes again from its URL (#1864).
    remade: std::sync::Mutex<Option<stateless::Remade>>,
    /// Whether the state of its event's page was gone, so the event runs on the page started again (#1126).
    restarted: AtomicBool,
    /// The place for detached events the request holds, once its event was detached (#176).
    detached: std::sync::Mutex<Option<detach::Place>>,
    /// The browser tab its event came from (#576), with [`AppBuilder::state_per_tab`].
    tab: std::sync::OnceLock<TabId>,
    /// What the request listeners follow of the request (#181); none without listeners.
    pub(crate) tracked: Option<Tracked>,
    /// Where the pushes stood when the request started, with live reload, from which its error page catches up (#291).
    started: Option<push::Mark>,
    /// The language the URLs it writes begin with, when its path began with one (#184).
    pub(crate) prefix: Option<prefix::UrlPrefix>,
    /// The base path the URLs it writes begin with, before the language (#199).
    pub(crate) base_path: Option<BasePath>,
    /// The URL of the provider that chose its page (#1811); none for a page asked for by its own URL.
    pub(crate) asked_at: Option<AskedAt>,
}

impl Exchange {
    /// Whether the event runs on the page started again, as its version was gone (#1126).
    pub(crate) fn is_restarted(&self) -> bool {
        self.restarted.load(Ordering::Relaxed)
    }

    /// A request of `parts` with a new session, for the tests of what reads it.
    #[cfg(test)]
    pub(crate) fn for_tests<S: SessionData>(parts: Parts) -> Self {
        Self {
            base: routes::base_url(&parts.uri),
            parts,
            session: Arc::new(crate::session::for_tests::<S>()),
            ajax: false,
            language: Language::parse("en").expect("a language"),
            locale: Language::parse("en").expect("a language"),
            texts: Arc::new(Texts::default()),
            resource: false,
            instance: None,
            unsaved: std::sync::Mutex::new(None),
            remade: std::sync::Mutex::new(None),
            restarted: AtomicBool::new(false),
            detached: std::sync::Mutex::new(None),
            tab: std::sync::OnceLock::new(),
            tracked: None,
            started: None,
            prefix: None,
            base_path: None,
            asked_at: None,
        }
    }

    /// The request of a page's connection for pushes (#297), whose `session` the store keeps as `parts` bring it, as
    /// its check gives it to the access rule: never answered, so it holds nothing of an answer.
    pub(crate) fn for_connection(
        parts: Parts,
        session: SessionCell,
        (language, locale): (Language, Language),
        texts: Arc<Texts>,
    ) -> Self {
        Self {
            base: String::new(),
            parts,
            session: Arc::new(session),
            ajax: false,
            language,
            locale,
            texts,
            resource: false,
            instance: None,
            unsaved: std::sync::Mutex::new(None),
            remade: std::sync::Mutex::new(None),
            restarted: AtomicBool::new(false),
            detached: std::sync::Mutex::new(None),
            tab: std::sync::OnceLock::new(),
            tracked: None,
            started: None,
            prefix: None,
            base_path: None,
            asked_at: None,
        }
    }

    /// `url`, a URL Bails wrote for the request as a path within the application, with the language its URLs begin
    /// with, when its path began with one (#184), and the base path in front of it (#199): `/shop/es/orders`. Never one
    /// a browser takes for another host's, with a base path or without (#339): see [`base::join`].
    pub(crate) fn prefixed(&self, url: &str) -> String {
        match &self.prefix {
            Some(prefix) => base::join(self.base_path.as_ref(), &prefix.add(url)),
            None => base::join(self.base_path.as_ref(), url),
        }
    }

    /// `url`, a path within the application Bails wrote for the request that never takes a language, as its own under
    /// `/_bails/`, with the base path in front (#199).
    pub(crate) fn based(&self, url: &str) -> String {
        base::join(self.base_path.as_ref(), url)
    }

    /// The page's URL without Bails' own parameters, as the browser is to ask for it: with the base path (#199) and the
    /// language its URLs begin with (#184).
    pub(crate) fn page_url(&self) -> String {
        self.prefixed(&self.base)
    }

    /// The URL the browser asked for, without Bails' own parameters: the page's, or that of the provider that chose it
    /// (#1811), which chooses again when the browser comes back.
    pub(crate) fn asked_url(&self) -> String {
        match &self.asked_at {
            Some(asked) => asked.url.clone(),
            None => self.page_url(),
        }
    }

    /// Whether the request asks for a page whose links hold its state token however long it is (#999).
    pub(crate) fn stateful_links(&self) -> bool {
        let query = self.parts.uri.query().unwrap_or_default();
        form_urlencoded::parse(query.as_bytes()).any(|(name, _)| name == routes::STATEFUL_LINKS_PARAM)
    }

    /// The nonce of the answer's Content-Security-Policy (#183), which the `<script>` and `<style>` elements of its HTML
    /// carry; none when the application sends no policy.
    pub(crate) fn nonce(&self) -> Option<&str> {
        self.parts.extensions.get::<CspNonce>().map(CspNonce::value)
    }

    /// The session's id now: a login or a logout gives it a new one.
    pub(crate) fn session_id(&self) -> SessionId {
        self.session.lock().id().clone()
    }

    /// The browser tab its event came from (#576), with [`AppBuilder::state_per_tab`].
    pub(crate) fn tab(&self) -> Option<TabId> {
        self.tab.get().cloned()
    }

    /// Whether the request brought no session, so a new one was made.
    fn new_session(&self) -> bool {
        !self.session.lock().brought()
    }
}

/// A request that failed, and how to answer it.
struct Failure {
    error: Error,
    status: StatusCode,
    allow: Option<Cow<'static, str>>,
    /// Whether it was logged already: a panic is, where it was caught (#156).
    logged: bool,
    /// Whether the request panicked (#156).
    panic: bool,
    /// The state token an event brought, for the URL that starts its page again should it have expired (#184).
    brought: Option<String>,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        let status = match error.kind() {
            ErrorKind::NotFound => StatusCode::NOT_FOUND,
            ErrorKind::BadRequest => StatusCode::BAD_REQUEST,
            ErrorKind::Forbidden => StatusCode::FORBIDDEN,
            ErrorKind::Expired => StatusCode::GONE,
            ErrorKind::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            ErrorKind::TimedOut => StatusCode::REQUEST_TIMEOUT,
            ErrorKind::Unsupported => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            ErrorKind::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self {
            error,
            status,
            allow: None,
            logged: false,
            panic: false,
            brought: None,
        }
    }
}

impl Failure {
    /// The failure of an event that brought the state token `token` (#184).
    fn brought(mut self, token: Option<&str>) -> Self {
        self.brought = token.map(str::to_owned);
        self
    }

    fn method_not_allowed(allow: impl Into<Cow<'static, str>>) -> Self {
        let allow = allow.into();
        Self {
            error: Error::new(ErrorKind::BadRequest, format!("this URL takes only {allow}")),
            status: StatusCode::METHOD_NOT_ALLOWED,
            allow: Some(allow),
            logged: false,
            panic: false,
            brought: None,
        }
    }

    /// A panic while answering at `at` (#156), logged once here: an internal error, whose details, in
    /// [`Mode::Development`], are the panic's message and location. Nothing is reached when a request listener panics
    /// for a request at a path where nothing is mounted (#181).
    fn panicked(at: Option<&Answering>, panic: &Panic) -> Self {
        tracing::error!(
            page = at.and_then(|at| at.page),
            route = at.map(|at| &*at.route),
            component = at.and_then(|at| at.component.as_ref()).map(tracing::field::display),
            event = at.and_then(|at| at.event.as_deref()),
            resource = at.and_then(|at| at.resource.as_deref()),
            location = panic.location.as_deref(),
            backtrace = panic.backtrace.as_deref(),
            "a panic was answered with 500: {}",
            panic.message
        );
        Self {
            error: Error::new(ErrorKind::Internal, panic.to_string()),
            status: StatusCode::INTERNAL_SERVER_ERROR,
            allow: None,
            logged: true,
            panic: true,
            brought: None,
        }
    }
}

/// In the extensions of a request whose URL is not one a page with sealed URLs answers (#1145).
#[derive(Clone, Copy, Debug)]
struct RefusedUrl;

/// Where a link that left a long state token to the client goes when the client did not load (#999): to its page, whose
/// links then hold the token, at the version the `Referer`, the address the link was followed from, names.
fn stateful_page(exchange: &Exchange) -> String {
    let token = exchange
        .parts
        .headers
        .get(http::header::REFERER)
        .and_then(|referer| referer.to_str().ok()?.parse::<http::Uri>().ok())
        .filter(|from| from.path().ends_with(security::path_of(&exchange.base)))
        .and_then(|from| {
            form_urlencoded::parse(from.query()?.as_bytes())
                .find(|(name, _)| name == STATE_PARAM)
                .map(|(_, token)| token.into_owned())
        })
        // However long: the browser had it in its address already.
        .filter(|token| expired::is_token_text(token));
    let mut url = exchange.page_url();
    if let Some(token) = token {
        routes::push_param(&mut url, STATE_PARAM, &[&token]);
    }
    routes::push_param(&mut url, routes::STATEFUL_LINKS_PARAM, &["1"]);
    url
}

/// What the request of `parts`, for the page or resource at `route`, reaches: for the log of a panic (#156) and the
/// current request (#187), never its session, its state, its cookies or the values of its query and form, only the
/// names of what it reached.
fn answering(route: &Route, parts: &Parts) -> Answering {
    let resource = route.is_resource();
    let mut answering = Answering {
        page: (!resource).then(|| route.name()),
        target: Some(access::Target {
            name: route.name(),
            type_id: route.type_id(),
            resource,
        }),
        requested: Some(if resource {
            Requested::Resource
        } else {
            Requested::Visit
        }),
        route: Arc::clone(route.shared_pattern()),
        component: None,
        event: None,
        resource: resource.then(|| route.name().to_owned()),
    };
    for (name, value) in form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes()) {
        if name == STATE_PARAM && !resource && answering.requested == Some(Requested::Visit) {
            answering.requested = Some(Requested::Version);
        }
        if name == EVENT_PARAM {
            // A link's key stands for the request token: it stays out of the log.
            let target = value
                .split_once(LINK_KEY_SEPARATOR)
                .map_or(&*value, |(target, _)| target);
            if let Ok((path, event)) = parse_event_target(target) {
                answering.component = Some(path);
                answering.event = Some(event.to_owned());
                answering.requested = Some(Requested::Event);
            }
        } else if name == RESOURCE_PARAM
            && let Ok((path, resource)) = parse_resource_target(&value)
        {
            answering.component = Some(path);
            answering.resource = Some(resource.to_owned());
            answering.requested = Some(Requested::ComponentResource);
        }
    }
    answering
}

/// Keeps `language`, the one the path of the request of `exchange` began with, as the user's choice (#184): in the
/// session, and in the language cookie when the application keeps one, each only when it holds another.
fn keep_url_language(exchange: &Exchange, language: &Language) {
    {
        let mut session = exchange.session.lock();
        if session.language() != Some(language) {
            session.set_language(Some(language.clone()));
        }
    }
    let cookies = exchange.session.cookies();
    if cookies.chosen_language().as_ref() != Some(language)
        && let Err(error) = cookies.keep_language(Some(language))
    {
        tracing::warn!(
            "the language of the path cannot be kept in the language cookie: {}",
            describe(&error)
        );
    }
}

/// What a request asks of its answer, read before it is answered, for the answer to a panic outside a page or a
/// resource (#156).
#[derive(Clone)]
struct Asks {
    ajax: bool,
    html: bool,
    /// The answer's nonce, for the error page (#183).
    nonce: Option<CspNonce>,
    /// The page the request reached, for the page of its Ajax error (#1592).
    pages: Option<AnsweredPages>,
}

impl Asks {
    fn of<B>(request: &Request<B>) -> Self {
        Self::read(request.headers(), request.extensions())
    }

    fn of_parts(parts: &Parts) -> Self {
        Self::read(&parts.headers, &parts.extensions)
    }

    fn read(headers: &http::HeaderMap, extensions: &http::Extensions) -> Self {
        Self {
            ajax: headers.get(AJAX_HEADER).is_some_and(|value| value == "1"),
            html: accepts_html(headers),
            nonce: extensions.get::<CspNonce>().cloned(),
            pages: extensions.get::<AnsweredPages>().cloned(),
        }
    }
}

impl Inner {
    /// The security headers of an answer that follows the policies of `pages` (#1592): the sources of each, and the
    /// framing of the page reached; `None` when they add nothing to the application's.
    fn headers_of(&self, pages: &AnsweredPages) -> Option<SecurityHeaders> {
        let policy = |mount| self.page_policies.get(&self.routes.page_by_mount(mount)?.type_id());
        let reached = pages.reached();
        let own = reached.and_then(policy);
        let error = pages.error().and_then(policy);
        if own.is_none() && error.is_none() {
            return None;
        }
        let mut headers = self.security_headers.clone();
        if let Some(own) = own {
            headers = headers.with_page(own, true);
        }
        if let Some(error) = error {
            headers = headers.with_page(error, reached.is_none());
        }
        Some(headers)
    }

    /// How often the files of templates and assets are looked at, in development (#255); `None` in production.
    /// The language `path` begins with, one of the texts' as they are written, and the path without it, when the
    /// application takes a language prefix (#184); `None` otherwise.
    pub(crate) fn url_language(&self, path: &str) -> Option<(Language, String)> {
        if !self.language_prefix {
            return None;
        }
        let texts = self.texts.current(self.development_poll());
        prefix::strip(path, texts.languages())
    }

    /// The page or resource a request for `uri` goes to, whose path may begin with a language (#184) and be sealed
    /// (#1145).
    pub(crate) fn route_at(&self, uri: &http::Uri) -> Option<&Route> {
        let path = match self.url_language(uri.path()) {
            Some((_, path)) => Cow::Owned(path),
            None => Cow::Borrowed(uri.path()),
        };
        let path = match self.routes.open(&path, uri.query()) {
            routes::Opening::Plain => path,
            routes::Opening::Opened(url) => Cow::Owned(security::path_of(&url).to_owned()),
            routes::Opening::Refused => return None,
        };
        self.routes.find(&path).map(|(route, _)| route)
    }

    /// The path of the cookies that are the whole application's: its base path (#199), or `/` without one.
    pub(crate) fn cookie_root(&self) -> &str {
        self.base.as_ref().map_or("/", BasePath::as_str)
    }

    pub(crate) fn development_poll(&self) -> Option<Duration> {
        (self.mode == Mode::Development).then_some(self.poll_interval)
    }

    /// Pushes a reload to the application's pages when a file development reads again changed since the live reload
    /// looked last (#255); what each page's connection does at the poll interval.
    pub(crate) fn look_for_changes(&self) {
        let Some(live) = &self.live_reload else {
            return;
        };
        if live.changed(&self.texts, self.poll_interval) {
            live_reload::look_again(&self.texts);
            self.pusher.send(live.topic.clone(), Push::reload());
            tracing::info!("a file the pages use changed: they reload");
        }
    }

    /// The answer to `request`, which came over plain HTTP, `over_https` says, when it must come over HTTPS (#184): a
    /// redirect there, or a refusal; `None` when it may be answered.
    fn plain_http<B>(&self, request: &Request<B>, over_https: Option<bool>) -> Option<Response<Body>> {
        let guard = self.https.as_ref()?;
        if over_https != Some(false) {
            return None;
        }
        // The page is found by its path within the application (#199), which may begin with a language (#184); the
        // redirect goes to the whole path, with the base path a proxy removed (#330).
        let path = request.uri().path();
        let public = match &self.base {
            Some(base) if self.base_stripped && path.starts_with('/') => {
                Cow::Owned(prefix::with_path(request.uri(), &format!("{}{path}", base.as_str())))
            }
            _ => Cow::Borrowed(request.uri()),
        };
        let mounted = self
            .path_within(path)
            .and_then(|path| self.route_at(&prefix::with_path(request.uri(), path)))
            .map(Route::type_id);
        guard.requires(mounted).then(|| guard.refuse(request.method(), &public))
    }

    /// See [`App::path_within`].
    fn path_within<'p>(&self, path: &'p str) -> Option<&'p str> {
        match &self.base {
            Some(base) if !self.base_stripped => base.strip(path),
            _ => Some(path),
        }
    }

    /// `request` with the path within the application in place of its path, when it is below the base path (#199), or
    /// itself without one, or when a proxy removed it (#330); else the bare `404 Not Found` it gets, which opens no session, sets no cookie, runs no
    /// listener and no fallback, and renders no page.
    fn within_base<B>(&self, mut request: Request<B>) -> Result<Request<B>, Response<Body>> {
        let Some(base) = self.base.as_ref().filter(|_| !self.base_stripped) else {
            return Ok(request);
        };
        match base.strip_uri(request.uri()) {
            Some(uri) => {
                *request.uri_mut() = uri;
                Ok(request)
            }
            None => Err(push::plain(StatusCode::NOT_FOUND, "Not Found")),
        }
    }

    /// Answers `request`, whatever it asks for: Bails' own paths of the pushes, the sockets and their cookies, and the
    /// session's check (#577), and otherwise as [`answer`](Self::answer) does. Every answer of the application comes
    /// from here, and gets its security headers (#188).
    async fn respond<B>(self: &Arc<Self>, request: Request<B>) -> Response<Body>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        let path = request.uri().path();
        if ![PUSH_PATH, SOCKET_PATH, COOKIE_PATH, SESSION_PATH, UPLOAD_PATH].contains(&path) {
            return self.answer(request).await;
        }
        let asks = Asks::of(&request);
        let (mut parts, body) = request.into_parts();
        for extend in &self.extensions {
            extend(&mut parts.extensions);
        }
        if !self.listens() {
            return self.respond_own(parts, body, &asks, None).await;
        }
        // The request listeners (#181) follow a copy of the request: what their `begun` adds stays out of the requests
        // of a socket's messages, which take the upgrade's extensions.
        let started = Instant::now();
        let mut seen = parts.clone();
        let (spans, begun) = self.begun(&mut seen, false).await;
        let resolved = match parts.uri.path() {
            PUSH_PATH => Resolved::Push,
            SOCKET_PATH => Resolved::Socket,
            SESSION_PATH => Resolved::SessionCheck,
            UPLOAD_PATH => Resolved::UploadStatus,
            _ => Resolved::SocketCookies,
        };
        let (tracked, begun) = Begun::new(started, false, begun).tracked(resolved);
        let answered = async {
            let response = match begun {
                Ok(()) => self.respond_own(parts, body, &asks, Some((&seen, &tracked))).await,
                Err(error) => self.refused(&asks, &seen, error),
            };
            tracked.ended_with(response.status());
            self.ended(&seen, &tracked, response.status()).await;
            response
        };
        hooks::in_spans(spans, answered).await
    }

    /// Answers a request at Bails' own paths of the pushes, the sockets and their cookies; with a `500` when it panics
    /// (#156). The request listeners, when `tracked`, hear that Bails resolved it, in the request as they saw it.
    async fn respond_own<B>(
        self: &Arc<Self>,
        parts: Parts,
        body: B,
        asks: &Asks,
        tracked: Option<(&Parts, &Tracked)>,
    ) -> Response<Body>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        let answered = panics::catch(
            async {
                // A listener's `resolved` that refuses the request answers it as its `begun` would (#1469).
                if let Some((seen, tracked)) = tracked
                    && let Err(error) = self.resolved(seen, tracked)
                {
                    return self.refused(asks, seen, error);
                }
                match parts.uri.path() {
                    PUSH_PATH => self.push(&parts).await,
                    SOCKET_PATH => self.socket(parts).await,
                    SESSION_PATH => self.session_check(&parts).await,
                    UPLOAD_PATH => self.upload_status(&parts),
                    _ => self.cookies(&parts, body).await,
                }
            },
            self.forward_panics,
        );
        match answered.await {
            Ok(response) => response,
            Err(panic) => {
                if let Some((_, tracked)) = tracked {
                    tracked.panicked.store(true, Ordering::Relaxed);
                }
                self.panicked(asks, &panic)
            }
        }
    }

    /// Answers `request`: with a `500` when it panics (#156), as when the store of the sessions panics, where the
    /// panic of a page or a resource is answered as its errors are.
    pub(crate) async fn answer<B>(self: &Arc<Self>, request: Request<B>) -> Response<Body>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        let asks = Asks::of(&request);
        match panics::catch(self.answer_caught(request), self.forward_panics).await {
            Ok(response) => response,
            Err(panic) => self.panicked(&asks, &panic),
        }
    }

    async fn answer_caught<B>(self: &Arc<Self>, request: Request<B>) -> Response<Body>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        let (mut parts, body) = request.into_parts();
        for extend in &self.extensions {
            extend(&mut parts.extensions);
        }
        parts.extensions.insert(self.pusher.clone());
        parts.extensions.insert(SharedTexts(Arc::clone(&self.texts)));
        // A path that begins with a language is the rest of it, in that language (#184).
        if let Some((language, path)) = self.url_language(parts.uri.path()) {
            parts.uri = prefix::with_path(&parts.uri, &path);
            parts.extensions.insert(prefix::UrlLanguage(language));
        }
        // A sealed URL is the one it seals (#1145).
        match self.routes.open(parts.uri.path(), parts.uri.query()) {
            routes::Opening::Plain => {}
            routes::Opening::Opened(url) => match url.parse() {
                Ok(uri) => parts.uri = uri,
                Err(_) => {
                    parts.extensions.insert(RefusedUrl);
                }
            },
            routes::Opening::Refused => {
                parts.extensions.insert(RefusedUrl);
            }
        }
        if !self.listens() {
            return self.dispatch(parts, body, None).await;
        }
        // The request listeners (#181): their `begun` runs before Bails reads the request, and the rest in their spans.
        let started = Instant::now();
        let socket = parts.extensions.get::<OverSocket>().is_some();
        let (spans, begun) = self.begun(&mut parts, socket).await;
        let begun = Begun::new(started, socket, begun);
        hooks::in_spans(spans, self.dispatch(parts, body, Some(begun))).await
    }

    /// Answers the request of `parts`, which `begun` when the request listeners follow it (#181): a download's URL, a
    /// report of the Content Security Policy, an asset, or a page or resource mounted at its path.
    async fn dispatch<B>(self: &Arc<Self>, mut parts: Parts, body: B, begun: Option<Begun>) -> Response<Body>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        if parts.uri.path() == DOWNLOAD_PATH {
            return self.download(parts, body, begun).await;
        }
        let report = parts.uri.path() == REPORT_PATH && self.security_headers.policies().any(Csp::logs_reports);
        let error = parts.uri.path() == ERROR_PATH && self.ajax_errors == AjaxErrors::Page;
        if report || routes::is_bails_path(parts.uri.path()) {
            let Some(begun) = begun else {
                return match report {
                    true => self.csp_reports.answer(&parts, body).await,
                    false if error => self.asked_error(&parts).await,
                    false => self.assets.answer(&parts, self.development_poll()),
                };
            };
            let resolved = match (report, error) {
                (true, _) => Resolved::CspReport,
                (_, true) => Resolved::AjaxError,
                _ => Resolved::Asset,
            };
            let (tracked, begun) = begun.tracked(resolved);
            let response = match begun.and_then(|()| self.resolved(&parts, &tracked)) {
                Ok(()) => match report {
                    true => self.csp_reports.answer(&parts, body).await,
                    false if error => self.asked_error(&parts).await,
                    false => self.assets.answer(&parts, self.development_poll()),
                },
                Err(error) => self.refused(&Asks::of_parts(&parts), &parts, error),
            };
            tracked.ended_with(response.status());
            self.ended(&parts, &tracked, response.status()).await;
            return response;
        }
        let refused = parts.extensions.get::<RefusedUrl>().is_some();
        let mut mounted = match refused {
            true => None,
            false => self.routes.find(parts.uri.path()),
        };
        if let Some((route, _)) = &mounted
            // The page a provider chooses is not known yet (#1811).
            && !matches!(route.target, Target::Provider(_))
            && let Some(pages) = parts.extensions.get::<AnsweredPages>()
        {
            pages.reach(route.mount_id());
        }
        let resource = mounted.as_ref().is_some_and(|(route, _)| {
            route.is_resource()
                || form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes())
                    .any(|(name, _)| name == RESOURCE_PARAM)
        });
        let started = self.live_reload.as_ref().map(|_| self.hub.mark());
        let (mut session, opened) = self.sessions.open(&parts.headers).await;
        let ajax = parts.headers.get(AJAX_HEADER).is_some_and(|value| value == "1");
        let texts = self.texts.current(self.development_poll());
        let (language, locale, cookies) = self.language_and_cookies(&parts, &session, &texts);
        // A request a listener's `begun` refused is answered as its error, whatever its session.
        let mut begun = begun;
        let opened = match &mut begun {
            Some(begun) => std::mem::replace(&mut begun.result, Ok(())).and(opened),
            None => opened,
        };
        // A visitor whose session ended is signed in again before anything asks who they are (#1127).
        let (signed_in, opened) = match (&self.sign_ins, opened) {
            (Some(sign_ins), Ok(())) if mounted.is_some() && parts.method == http::Method::GET => {
                match sign_ins.open(&parts.headers, &mut session).await {
                    Ok(signed_in) => (signed_in, Ok(())),
                    Err(error) => (Answered::default(), Err(error)),
                }
            }
            (_, opened) => (Answered::default(), opened),
        };
        let session = Arc::new(
            SessionCell::new(session)
                .keyed(self.secret, !resource)
                .answering(cookies)
                .signed_in(signed_in),
        );
        let mut opened = opened.map(|()| None).map_err(Failure::from);
        // A provider chooses the page, which the request is for from here on (#1811).
        let mut asked_at = None;
        if opened.is_ok()
            && let Some((route, params)) = &mounted
            && let Target::Provider(provider) = &route.target
        {
            let mounted_at = (*route, params.clone());
            let provided = self
                .provide(
                    provider.as_ref(),
                    mounted_at,
                    &parts,
                    &session,
                    (&language, &locale),
                    &texts,
                )
                .await;
            opened = match provided {
                Ok(Provided::Page(route, params, url, asked)) => {
                    provider::parse(&url).map_err(Failure::from).map(|uri| {
                        parts.uri = uri;
                        if let Some(pages) = parts.extensions.get::<AnsweredPages>() {
                            pages.reach(route.mount_id());
                        }
                        mounted = Some((route, params));
                        asked_at = Some(asked);
                        None
                    })
                }
                Ok(Provided::Answered(response)) => Ok(Some(response)),
                Err(failure) => Err(failure),
            };
        }
        let mut base = routes::base_url(&parts.uri);
        let answering = mounted.as_ref().map(|(route, _)| answering(route, &parts));
        let tracked = begun.map(|begun| {
            let resolved = match (&mounted, &self.fallback) {
                (None, Some(_)) if !refused => Resolved::Fallback,
                _ => hooks::resolve(mounted.as_ref().map(|(route, _)| *route), answering.as_ref()),
            };
            // Its `begun`'s error was taken already.
            begun.tracked(resolved).0
        });
        // The URL listeners map the page's URL, which its events, links and resources are written from (#181).
        if opened.is_ok()
            && let Some((route, _)) = &mounted
            && !route.is_resource()
        {
            match self.routes.page_url(route, base.clone()) {
                Ok(mapped) => base = mapped,
                Err(error) => opened = Err(error.into()),
            }
        }
        let url_language = parts.extensions.get::<prefix::UrlLanguage>().map(|url| url.0.clone());
        let exchange = Exchange {
            parts,
            session,
            ajax,
            base,
            language,
            locale,
            texts,
            resource,
            instance: None,
            unsaved: std::sync::Mutex::new(None),
            remade: std::sync::Mutex::new(None),
            restarted: AtomicBool::new(false),
            detached: std::sync::Mutex::new(None),
            tab: std::sync::OnceLock::new(),
            tracked,
            started,
            prefix: url_language.clone().map(prefix::UrlPrefix::new),
            base_path: self.base.clone(),
            asked_at,
        };
        // The language of the path is the user's choice once they navigate to it from the application's pages, or type
        // it, never by another site's link (#184).
        if let Some(language) = &url_language
            && opened.is_ok()
            && !resource
            && prefix::is_own_navigation(&exchange.parts, ajax)
            // A stateless page starts no session to keep it in (#1381).
            && !(exchange.new_session() && mounted.as_ref().is_some_and(|(route, _)| route.is_stateless()))
        {
            keep_url_language(&exchange, language);
        }
        // The request is the current one while it is answered, for the code it runs (#187).
        let scope = Scope::new(Arc::clone(self), exchange, answering);
        let answered = async {
            let mut response = self.answer_exchange(&scope, mounted, opened, body).await;
            if scope.exchange.asked_at.is_some() {
                response.extensions_mut().insert(ProvidedUrl(scope.exchange.page_url()));
            }
            if let Some(tracked) = &scope.exchange.tracked {
                self.ended(&scope.exchange.parts, tracked, response.status()).await;
            }
            response
        };
        current::scoped(Some(Arc::clone(&scope)), answered).await
    }

    /// Answers the request of `scope`, whose session `opened` or failed to, with the page or resource `mounted` at its
    /// path, or with the answer it has already, of the provider at its path (#1811).
    async fn answer_exchange<B>(
        self: &Arc<Self>,
        scope: &Scope,
        mounted: Option<(&Route, Vec<(String, String)>)>,
        opened: Result<Option<Response<Body>>, Failure>,
        body: B,
    ) -> Response<Body>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        let exchange = &scope.exchange;
        let answered = match opened {
            Ok(Some(response)) => Ok(response),
            Ok(None) => {
                let routed = async {
                    if let Some(tracked) = &exchange.tracked {
                        self.resolved(&exchange.parts, tracked)?;
                    }
                    self.route(exchange, mounted, body).await
                };
                // A panic ends the request: the state it changed is not stored, the session it changed is not kept,
                // and what its handler pushed is not sent, as after an error.
                match panics::catch(routed, self.forward_panics).await {
                    Ok(answered) => answered,
                    Err(panic) => Err(Failure::panicked(scope.answering.as_ref(), &panic)),
                }
            }
            Err(failure) => Err(failure),
        };
        // An event that orders a download without the client is answered with the file (#179).
        let answered = match answered {
            Ok(mut response) => match response.extensions_mut().remove::<downloads::ScriptlessDownload>() {
                Some(download) => self.scriptless_download(exchange, download).await,
                None => Ok(response),
            },
            Err(failure) => Err(failure),
        };
        // The request listeners commit what a request answered with a success or a redirect did, when no state of it
        // was written to call them before (#181); should they fail, it failed.
        let answered = match answered {
            Ok(response) if is_kept(&response) => {
                match panics::catch(self.completing(exchange), self.forward_panics).await {
                    Ok(Ok(())) => Ok(response),
                    Ok(Err(error)) => Err(error.into()),
                    Err(panic) => Err(Failure::panicked(scope.answering.as_ref(), &panic)),
                }
            }
            answered => answered,
        };
        // An event that spent its render and failed before it saved its version leaves the page as it was there, marked
        // as failed, so the render's next event, a double submit or the next click after the error, runs again (#176).
        if answered.is_err() {
            self.save_unsaved(exchange).await;
        }
        let mut shown = None;
        let (response, kept) = match answered {
            Ok(response) => {
                let kept = is_kept(&response);
                if let Some(tracked) = &exchange.tracked {
                    tracked.kept.store(kept, Ordering::Relaxed);
                }
                (response, kept)
            }
            // A failure a request listener mapped to an answer of its own keeps nothing either (#181), and a failed
            // request sets no cookie its handlers set (#239).
            Err(failure) => {
                exchange.session.cookies().clear();
                let error = self.shown_error(exchange, &failure);
                match self.failure_mapped(exchange, failure, true) {
                    (response, true) => (response, false),
                    // The answer to an Ajax request for a page whose state is gone, `reload`, keeps the session it
                    // made.
                    (response, false) => {
                        shown = error;
                        let kept = is_kept(&response);
                        (response, kept)
                    }
                }
            }
        };
        let response = self.finish(exchange, response, kept).await;
        match shown {
            Some(shown) => Box::pin(self.show_error(&exchange.parts, shown, response)).await,
            None => response,
        }
    }

    /// The language the request of `parts`, whose session is `session`, is answered in with `texts`, its locale, and the
    /// cookies its answer will set: the language the application's language cookie holds, when it is one of the
    /// application's (#224); else the session's choice (#28); else the one its `Accept-Language` asks for (#11). The
    /// locale is the language with the region of the choice, or of `Accept-Language` (#244).
    pub(crate) fn language_and_cookies(
        &self,
        parts: &Parts,
        session: &RequestSession,
        texts: &Texts,
    ) -> (Language, Language, AnswerCookies) {
        let chosen = self
            .language_cookie
            .as_ref()
            .and_then(|cookie| cookie.read(&parts.headers, texts.languages()));
        // A language the path began with comes first (#184).
        let url_language = parts.extensions.get::<prefix::UrlLanguage>().map(|url| &url.0);
        let choice = url_language.or(chosen.as_ref()).or(session.language());
        let language = texts.choose(choice, accept_language(parts));
        let locale = language.locale(choice, accept_language(parts));
        let cookies = AnswerCookies::new(Arc::clone(&self.cookie_domains), parts)
            .with_language(self.language_cookie.clone(), chosen)
            .under(self.base.clone());
        (language, locale, cookies)
    }

    /// Ends the request of `exchange`, answered with `response`: its session is written or removed, and the answer gets
    /// its cookies. Only a `kept` answer, a success or a redirect, keeps what the request did to the session, but the
    /// download ticket it spent (#179), and gets the cookies its handlers set (#239); a resource makes no session, so
    /// what it did to one the request did not bring is not kept.
    async fn finish(&self, exchange: &Exchange, mut response: Response<Body>, kept: bool) -> Response<Body> {
        let signed_in = exchange.session.sign_in().signed_in();
        let set = if kept {
            exchange.session.cookies().take()
        } else {
            exchange.session.cookies().clear();
            Vec::new()
        };
        let keeps_sign_in = kept;
        let kept = kept && !(exchange.resource && exchange.new_session() && !signed_in);
        // The session listeners (#181) hear of a record the request found ended and took, whatever its answer.
        if !self.session_listeners.is_empty() {
            let found_ended = exchange.session.lock().take_found_ended();
            if let Some((id, end)) = found_ended {
                self.tell_ended(&id, end, Some(&exchange.parts.extensions));
            }
        }
        let closing = self.sessions.closing(&exchange.session.lock(), kept);
        let ended = closing.as_ref().ok().and_then(|closing| closing.ended().cloned());
        let closed = match closing {
            Ok(closing) => self.sessions.close(closing, self.store.as_ref()).await,
            Err(error) => Err(error),
        };
        let closed = match (closed, &self.sign_ins) {
            // A sign-in kept for a session that ended meanwhile would outlast the logout (#1660).
            (Ok(closed), Some(sign_ins)) if closed.too_late => {
                sign_ins.take_back(exchange.session.sign_in()).await.map(|()| closed)
            }
            (closed, _) => closed,
        };
        let sign_in = self
            .sign_ins
            .as_ref()
            .and_then(|sign_ins| sign_ins.header(exchange.session.sign_in(), keeps_sign_in));
        let cookies = closed.map(|closed| {
            self.tell_closed(&closed.told, &exchange.parts.extensions);
            closed.cookies
        });
        if let (Some(ended), Ok(_)) = (ended, &cookies) {
            // A login or a logout ends the connections of the pages of the session's old id, on every server (#13).
            let key = SessionKey::new(security::session_key(&self.secret, &ended));
            self.pusher.send(key, Push::end());
        }
        match cookies {
            Ok(cookies) => {
                for cookie in cookies.into_iter().chain(set) {
                    response.headers_mut().append(SET_COOKIE, cookie);
                }
            }
            Err(error) => {
                if let Some(tracked) = &exchange.tracked {
                    tracked.kept.store(false, Ordering::Relaxed);
                }
                response = self.failure(exchange, error.into());
            }
        }
        // No cache keeps an answer that carries a token.
        if let Some(cookie) = sign_in {
            response
                .headers_mut()
                .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
            response.headers_mut().append(SET_COOKIE, cookie);
        }
        // Caches share an answer that is nobody's alone (#1381).
        if response
            .extensions_mut()
            .remove::<crate::page_answer::Shared>()
            .is_some()
        {
            let personal = exchange.session.is_personal()
                || exchange.session.cookies().chosen_language().is_some()
                || exchange.parts.headers.contains_key(http::header::AUTHORIZATION)
                || response.headers().contains_key(SET_COOKIE);
            let headers = response.headers_mut();
            if personal {
                headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
            } else {
                headers.append(http::header::VARY, HeaderValue::from_static("accept-language, cookie"));
            }
        }
        response
    }

    /// Answers the request with the page or resource `mounted` at its path.
    async fn route<B>(
        self: &Arc<Self>,
        exchange: &Exchange,
        mounted: Option<(&Route, Vec<(String, String)>)>,
        body: B,
    ) -> Result<Response<Body>, Failure>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        let Some((route, path_params)) = mounted else {
            // The application's fallback answers before the page not found (#184).
            if let Some(fallback) = &self.fallback
                && exchange.parts.extensions.get::<RefusedUrl>().is_none()
            {
                let app = App {
                    inner: Arc::clone(self),
                };
                if let Some(mapped) = fallback(Unmatched::new(&exchange.parts, app)).await {
                    return Ok(match mapped {
                        Mapped::Redirect(url) | Mapped::Intercept(url) => self.redirect(exchange, &url)?,
                        Mapped::Answer(answer) => answer.into_response(&exchange.parts, self.routes.sites())?,
                    });
                }
            }
            if matches!(exchange.parts.method, Method::GET | Method::HEAD)
                && let Some(url) = self.routes.without_last_slash(&exchange.parts.uri)
            {
                let mut response = self.redirect(exchange, &exchange.prefixed(&url))?;
                if !exchange.ajax {
                    *response.status_mut() = StatusCode::PERMANENT_REDIRECT;
                }
                return Ok(response);
            }
            let path = exchange.parts.uri.path();
            return Err(Error::new(ErrorKind::NotFound, format!("no page at `{path}`")).into());
        };
        let query: Vec<(String, String)> =
            form_urlencoded::parse(exchange.parts.uri.query().unwrap_or_default().as_bytes())
                .into_owned()
                .collect();
        let page = match &route.target {
            Target::Page(page) => page.as_ref(),
            Target::Resource(resource) => {
                return self
                    .resource(resource.as_ref(), route, exchange, body, path_params, &query)
                    .await;
            }
            // The page it chose is what is mounted by now, or the request is answered.
            Target::Provider(_) => {
                return Err(Error::new(ErrorKind::Internal, "a page provider was not asked for its page").into());
            }
        };
        // The path's parameters, for a page started again should its version have expired (#184).
        let recreating = match self.expired_pages {
            ExpiredPages::Recreate { notice } => Some((path_params.clone(), notice)),
            ExpiredPages::ErrorPage => None,
        };
        let answered = self.page(page, route, exchange, body, path_params, &query).await;
        // The page listeners hear of a page whose state is gone (#181).
        if let Err(failure) = &answered
            && failure.error.kind() == ErrorKind::Expired
            && !exchange.is_restarted()
        {
            self.tell_expired(page, route, exchange);
        }
        match (answered, recreating) {
            (Err(failure), Some((path_params, notice))) if failure.error.kind() == ErrorKind::Expired => {
                self.recreate(page, route, exchange, failure, path_params, &query, notice)
                    .await
            }
            (answered, _) => answered,
        }
    }

    /// Starts again the page whose version a request asked for, which `failure` found expired (#184), as
    /// [`ExpiredPages::Recreate`] says: a version asked for by `GET` or `HEAD` renders the page anew from the URL's
    /// parameters, and an event without the client goes to the URL that does, never running its handler. An Ajax
    /// event, a component's resource, and a fresh visit that failed so, are answered with the failure.
    #[allow(clippy::too_many_arguments)]
    async fn recreate(
        &self,
        page: &dyn pages::PageHandler,
        route: &Route,
        exchange: &Exchange,
        failure: Failure,
        path_params: Vec<(String, String)>,
        query: &[(String, String)],
        notice: bool,
    ) -> Result<Response<Body>, Failure> {
        let has = |name: &str| query.iter().any(|(n, _)| n == name);
        if exchange.ajax || has(RESOURCE_PARAM) {
            return Err(failure);
        }
        if has(EVENT_PARAM) {
            // What the event did before it expired, should it have spent its render, stays as a failed version (#176).
            self.save_unsaved(exchange).await;
            let mut url = exchange.page_url();
            if let Some(token) = failure.brought.as_deref().map(security::without_render)
                && expired::is_token_like(token)
            {
                routes::push_param(&mut url, STATE_PARAM, &[token]);
            }
            tracing::debug!(
                path = exchange.parts.uri.path(),
                "an event of a page whose version expired goes to the page started again: {}",
                describe(&failure.error)
            );
            return Ok(self.redirect(exchange, &url)?);
        }
        if !has(STATE_PARAM) {
            return Err(failure);
        }
        tracing::debug!(
            path = exchange.parts.uri.path(),
            "a page whose version expired is started again: {}",
            describe(&failure.error)
        );
        Ok(page.fresh(self, route, exchange, path_params, query, notice).await?)
    }

    /// Answers the request with `page`, mounted at `route`: a fresh visit, a version shown again, an event, or a
    /// component's resource.
    async fn page<B>(
        &self,
        page: &dyn pages::PageHandler,
        route: &Route,
        exchange: &Exchange,
        body: B,
        path_params: Vec<(String, String)>,
        query: &[(String, String)],
    ) -> Result<Response<Body>, Failure>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        let param = |name: &str| query.iter().find(|(n, _)| n == name).map(|(_, value)| value.as_str());
        let method = &exchange.parts.method;

        if let Some(resource) = param(RESOURCE_PARAM) {
            return self
                .component_resource(page, route, exchange, body, (path_params, query), resource)
                .await;
        }
        match param(EVENT_PARAM) {
            None if method == Method::GET || method == Method::HEAD => match param(STATE_PARAM) {
                None => Ok(page.fresh(self, route, exchange, path_params, query, false).await?),
                // The page keeps no version to show again (#1611).
                Some(token) if page.takes_stateless_events() && security::is_stateless_token(token) => {
                    Ok(page.fresh(self, route, exchange, path_params, query, false).await?)
                }
                Some(token) => {
                    // The URL of a link that works without the client names a render (#176), which a page shown
                    // again does not spend: it renders anew.
                    let token = StateToken::new(security::without_render(token));
                    let token = self.left(exchange, &token).await;
                    let stored = self.load(exchange, &token).await?;
                    Ok(page.show(self, route, exchange, stored, token).await?)
                }
            },
            None if method == Method::POST && self.duplicate_tabs.of(page.page_type().1) == DuplicateTabs::Fork => {
                self.fork(page, route, exchange, body).await
            }
            None => Err(Failure::method_not_allowed("GET, HEAD")),
            Some(event) if method == Method::POST => {
                // A link's URL posted by the client, or by hand: the request token guards it, not the link's key.
                let event = event.split_once(LINK_KEY_SEPARATOR).map_or(event, |(event, _)| event);
                self.event(page, route, exchange, body, (path_params, query), event)
                    .await
            }
            Some(event) if method == Method::GET && event.contains(LINK_KEY_SEPARATOR) => {
                self.link(page, route, exchange, (path_params, query), event).await
            }
            Some(event) if event.contains(LINK_KEY_SEPARATOR) => Err(Failure::method_not_allowed("GET, POST")),
            Some(_) => Err(Failure::method_not_allowed("POST")),
        }
    }

    /// A link's event, followed by a browser without the client (#131): a `GET` of the page's URL with the version of
    /// its state and its render's id in `s` and the event with its key in `e`, `?s=7f3a.4~<render>&e=more.click~<key>`. The key, made for the
    /// session, the page instance and the event, stands for the request token, which never goes into a URL. The request must
    /// not come from another site, and no prefetch runs an event. The answer is the event's: a `303` to the page's new
    /// version, or to where the handler sends the browser.
    async fn link(
        &self,
        page: &dyn pages::PageHandler,
        route: &Route,
        exchange: &Exchange,
        (path_params, query): routes::UrlParams<'_>,
        event: &str,
    ) -> Result<Response<Body>, Failure> {
        if !security::is_same_origin(&exchange.parts, &self.origins) {
            return Err(Error::new(ErrorKind::Forbidden, "the request comes from another site").into());
        }
        if security::is_prefetch(&exchange.parts) {
            return Err(Error::new(ErrorKind::Forbidden, "a prefetch sends no event").into());
        }
        let (target, key) = event
            .split_once(LINK_KEY_SEPARATOR)
            .expect("a link's event holds its key");
        let (path, name) = parse_event_target(target)?;
        let Some(token) = query
            .iter()
            .find(|(n, _)| n == STATE_PARAM)
            .map(|(_, value)| value.as_str())
        else {
            return Ok(self.redirect(exchange, &stateful_page(exchange))?);
        };
        if page.takes_stateless_events() && security::is_stateless_token(token) {
            exchange.session.lock().set_unstarted(true);
            let read = self.read_stateless(route, token)?;
            // A link written for another session, or none, may come from anyone; one opened by hand is no click.
            if !security::is_own_page(&exchange.parts, &self.origins)
                || !self.stateless_link_keys(exchange, read.instance).is_key(target, key)
            {
                return Ok(self.redirect(exchange, &exchange.page_url())?);
            }
            let token = StateToken::new(token);
            let event = Event::new(name, query.iter().cloned().collect());
            return Ok(page
                .stateless_event(self, route, exchange, (path_params, query), (read, token), path, event)
                .await?);
        }
        let answered = async {
            if exchange.new_session() {
                return Err(Error::new(ErrorKind::Expired, "the request brought no session").into());
            }
            let (token, render) = self.open_render(exchange, token)?;
            let is_key = |instance| match exchange.session.link_keys(instance).is_key(target, key) {
                true => Ok(()),
                false => Err(Error::new(ErrorKind::Forbidden, "the link's key is wrong")),
            };
            let stored = match self.load(exchange, &token).await {
                Err(error) if self.restarts(page, &error) => {
                    // The key is of the instance that is gone, which the token still names.
                    let Some(instance) = self.store.instance_of(&exchange.session_id(), &token) else {
                        return Err(error.into());
                    };
                    is_key(instance)?;
                    match self
                        .restart(page, route, exchange, (path_params, query), (&token, render))
                        .await?
                    {
                        Restarted::Made(stored) => stored,
                        Restarted::Answered(response) => return Ok(response),
                    }
                }
                loaded => {
                    let stored = loaded?;
                    is_key(stored.key.instance)?;
                    stored
                }
            };
            let event = Event::new(name, query.iter().cloned().collect());
            let render = pages::EventRender::Unspent(render, token);
            Ok(page.event(self, route, exchange, stored, path, event, render).await?)
        };
        answered.await.map_err(|failure: Failure| failure.brought(Some(token)))
    }

    /// A copy of the page for a second tab that shows it (#318), guarded as its events are: the answer sends the
    /// browser to the copy. It spends no render, so the first tab's events go on.
    async fn fork<B>(
        &self,
        page: &dyn pages::PageHandler,
        route: &Route,
        exchange: &Exchange,
        body: B,
    ) -> Result<Response<Body>, Failure>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        if !security::is_same_origin(&exchange.parts, &self.origins) {
            return Err(Error::new(ErrorKind::Forbidden, "the request comes from another site").into());
        }
        // Only what the copy needs, whatever else the body holds (#1674).
        let body = self.read_form_within(&exchange.parts, body, self.body_limit).await?;
        let form = first_fields(&body, &[FORK_FIELD, TAB_FIELD, TOKEN_FIELD, STATE_FIELD]);
        let field = |name: &str| form.iter().find(|(n, _)| n == name).map(|(_, value)| value.as_str());
        if field(FORK_FIELD) != Some("1") {
            return Err(Failure::method_not_allowed("GET, HEAD"));
        }
        if self.state_per_tab
            && let Some(tab) = field(TAB_FIELD).and_then(TabId::parse)
        {
            let _ = exchange.tab.set(tab);
        }
        if exchange.new_session() {
            return Err(Error::new(ErrorKind::Expired, "the request brought no session").into());
        }
        let session = exchange.session_id();
        if !field(TOKEN_FIELD).is_some_and(|token| security::is_request_token(&self.secret, &session, token)) {
            return Err(Error::new(ErrorKind::Forbidden, "the request token is missing or wrong").into());
        }
        let token = field(STATE_FIELD)
            .ok_or_else(|| Error::new(ErrorKind::BadRequest, "the request brought no state token"))?;
        let (token, _) = self.open_render(exchange, token)?;
        let stored = self.load(exchange, &token).await?;
        Ok(page.fork(self, route, exchange, stored).await?)
    }

    async fn event<B>(
        &self,
        page: &dyn pages::PageHandler,
        route: &Route,
        exchange: &Exchange,
        body: B,
        (path_params, query): routes::UrlParams<'_>,
        event: &str,
    ) -> Result<Response<Body>, Failure>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        if !security::is_same_origin(&exchange.parts, &self.origins) {
            return Err(Error::new(ErrorKind::Forbidden, "the request comes from another site").into());
        }
        let (target, name) = parse_event_target(event)?;
        let ceilings = self.ceilings(route, exchange, &target, query);
        let submitted = match multipart::boundary(&exchange.parts)? {
            Some(boundary) => self.read_multipart(exchange, body, boundary, &ceilings).await?,
            None => {
                let body = self.read_form_within(&exchange.parts, body, ceilings.body).await?;
                let fields = if self.is_proven(page, route, exchange, query, &body) {
                    form_urlencoded::parse(&body).into_owned().collect()
                } else {
                    // What the refusal below reads, and nothing of the other fields (#1674).
                    first_fields(&body, &[TAB_FIELD, STATE_FIELD, TOKEN_FIELD])
                };
                multipart::Submitted {
                    brought: Brought {
                        body: body.len(),
                        ..Brought::default()
                    },
                    ..multipart::Submitted::form(fields)
                }
            }
        };
        let multipart::Submitted {
            fields: form,
            refused,
            files,
            pending,
            instances,
            spent,
            counted: _counted,
            brought: size,
        } = submitted;
        let field = |name: &str| form.iter().find(|(n, _)| n == name).map(|(_, value)| value.as_str());
        if self.state_per_tab
            && let Some(tab) = field(TAB_FIELD).and_then(TabId::parse)
        {
            let _ = exchange.tab.set(tab);
        }
        let brought = field(STATE_FIELD)
            .or_else(|| {
                query
                    .iter()
                    .find(|(n, _)| n == STATE_PARAM)
                    .map(|(_, value)| value.as_str())
            })
            .map(str::to_owned);
        if let Some(token) = brought.as_deref().filter(|token| security::is_stateless_token(token))
            && page.takes_stateless_events()
        {
            exchange.session.lock().set_unstarted(true);
            if !security::is_own_page(&exchange.parts, &self.origins) {
                return Err(Error::new(ErrorKind::Forbidden, stateless::NOT_OWN_PAGE).into());
            }
            let read = self.read_stateless(route, token)?;
            if exchange.ajax && field(crate::slowdown::EXEMPT_PARAM).is_none() {
                self.slow_down(exchange).await;
            }
            let token = StateToken::new(token);
            let params: Params = query.iter().chain(&form).cloned().collect();
            let event = Event::new(name, params)
                .with_form(form.into_iter().collect())
                .with_pending_files(pending)
                .with_brought(size);
            return Ok(page
                .stateless_event(
                    self,
                    route,
                    exchange,
                    (path_params, query),
                    (read, token),
                    target,
                    event,
                )
                .await?);
        }
        let answered = async {
            if exchange.new_session() {
                return Err(Error::new(ErrorKind::Expired, "the request brought no session").into());
            }
            let field = |name: &str| form.iter().find(|(n, _)| n == name).map(|(_, value)| value.as_str());
            let session = exchange.session_id();
            if !field(TOKEN_FIELD).is_some_and(|token| security::is_request_token(&self.secret, &session, token)) {
                return Err(Error::new(ErrorKind::Forbidden, "the request token is missing or wrong").into());
            }
            // Until the event is answered, the others of its page wait, and so does the page asked for again.
            let _leaving = match brought.as_deref() {
                Some(token) if exchange.ajax && field(LEAVING_FIELD) == Some("1") => {
                    let token = StateToken::new(security::without_render(token));
                    Some(self.leave(exchange, &token, field(LEAVING_ID_FIELD)).await)
                }
                _ => None,
            };
            if exchange.ajax && field(crate::slowdown::EXEMPT_PARAM).is_none() {
                self.slow_down(exchange).await;
            }
            let (stored, render) = match spent {
                Some(spent) => (spent.stored, pages::EventRender::Spent(spent.spent, spent.token)),
                None => {
                    let token = brought
                        .as_deref()
                        .ok_or_else(|| Error::new(ErrorKind::BadRequest, "the request brought no state token"))?;
                    let (token, render) = self.open_render(exchange, token)?;
                    // A call beside an upload spends nothing: the upload spent the render, or will (#811).
                    let beside = exchange.ajax && field(BESIDE_FIELD) == Some("1");
                    let stored = match self.load(exchange, &token).await {
                        // A file field's grant is of the instance that is gone.
                        Err(error) if !beside && instances.is_empty() && self.restarts(page, &error) => {
                            match self
                                .restart(page, route, exchange, (path_params, query), (&token, render))
                                .await?
                            {
                                Restarted::Made(stored) => stored,
                                Restarted::Answered(response) => return Ok(response),
                            }
                        }
                        loaded => loaded?,
                    };
                    let render = if beside {
                        pages::EventRender::Beside(token)
                    } else if exchange.ajax && field(LEAVING_FIELD) == Some("1") {
                        pages::EventRender::Leaving(self.left_versions.now(&session, &token))
                    } else {
                        pages::EventRender::Unspent(render, token)
                    };
                    (stored, render)
                }
            };
            if instances.iter().any(|instance| *instance != stored.key.instance) {
                return Err(Error::new(ErrorKind::Forbidden, "a file field's grant is of another page").into());
            }
            let params: Params = query.iter().chain(&form).cloned().collect();
            let event = Event::new(name, params)
                .with_form(form.into_iter().collect())
                .with_refused_files(refused)
                .with_files(files)
                .with_pending_files(pending)
                .with_brought(size);
            Ok(page.event(self, route, exchange, stored, target, event, render).await?)
        };
        let answered: Result<Response<Body>, Failure> = answered.await;
        answered.map_err(|failure| failure.brought(brought.as_deref()))
    }

    /// Whether the event whose form is `body` brings what [`event`](Self::event) asks before it runs: the session's
    /// request token, or the state token of a page that takes events without a session. Asked of the bytes, before their
    /// fields are taken apart, as many short ones take some forty times the memory of the body (#1674).
    fn is_proven(
        &self,
        page: &dyn pages::PageHandler,
        route: &Route,
        exchange: &Exchange,
        query: &[(String, String)],
        body: &[u8],
    ) -> bool {
        let fields = first_fields(body, &[STATE_FIELD, TOKEN_FIELD]);
        let field = |name: &str| find_field(&fields, name);
        let state = field(STATE_FIELD).or_else(|| find_field(query, STATE_PARAM));
        if let Some(token) = state.filter(|token| security::is_stateless_token(token))
            && page.takes_stateless_events()
        {
            return security::is_own_page(&exchange.parts, &self.origins) && self.read_stateless(route, token).is_ok();
        }
        !exchange.new_session()
            && field(TOKEN_FIELD)
                .is_some_and(|token| security::is_request_token(&self.secret, &exchange.session_id(), token))
    }

    /// The bytes of a form body of at most `limit` bytes; none when the body is not a form.
    async fn read_form_within<B>(&self, parts: &Parts, body: B, limit: usize) -> Result<Bytes, Failure>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        if !is_form(parts) {
            return Ok(Bytes::new());
        }
        Ok(self.unread(parts, body).whole(limit as u64).await?)
    }

    /// The most the request of an event for `target` may bring, before its body is read (#1584): the application's
    /// limits, raised by the grant in its URL to those of the form `target` is in, when the server signed it for this
    /// page and session. A smaller limit is the form's to check, as a request may leave its grant out.
    fn ceilings(
        &self,
        route: &Route,
        exchange: &Exchange,
        target: &ComponentPath,
        query: &[(String, String)],
    ) -> multipart::Ceilings {
        let grant = query.iter().find(|(name, _)| name == routes::LIMITS_PARAM);
        let open = |grant: &str, key: &SessionKey| {
            let limits = security::open_form_grant(&self.secret, key, route.mount_id(), target, grant)?;
            FormLimits::decode(limits)
        };
        let granted = grant
            .and_then(|(_, grant)| {
                let own = exchange
                    .session
                    .key()
                    .filter(|_| !exchange.new_session())
                    .and_then(|key| open(grant, &key));
                // The grant of a page that takes events without a session is of none (#1611).
                own.or_else(|| {
                    route
                        .takes_stateless_events()
                        .then(|| open(grant, &stateless::no_session()))
                        .flatten()
                })
            })
            .unwrap_or_default();
        multipart::Ceilings {
            body: self.body_limit.max(granted.body.unwrap_or(0)),
            files: self.file_limit.max(granted.files.unwrap_or(0)),
            file_count: self.file_count_limit.max(granted.file_count.unwrap_or(0)),
        }
    }

    /// The whole body, up to [`body_limit`](AppBuilder::body_limit) bytes; a larger one is answered with 413, before it
    /// is read when its `Content-Length` says so.
    async fn read_body<B>(&self, parts: &Parts, body: B) -> Result<Bytes, Failure>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        Ok(self.unread(parts, body).whole(self.body_limit as u64).await?)
    }

    /// The body of the request of `parts`, not read yet (#178).
    fn unread<B>(&self, parts: &Parts, body: B) -> request_body::Unread
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        request_body::Unread::new(parts, body, self.body_idle_timeout)
    }

    /// The body of the request, read at the speed of its session's slowdown when it sends files (#419).
    fn unread_slowed<B>(&self, exchange: &Exchange, body: B) -> request_body::Unread
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        let pace = || {
            if !crate::slowdown::is_upload(&exchange.parts) {
                return None;
            }
            let speed = exchange.session.lock().slowdown().upload.bytes_per_second()?;
            let timer = exchange.parts.extensions.get::<crate::push::Timer>()?.clone();
            let permit = self.slowed.permit(&exchange.session_id())?;
            Some(crate::slowdown::Pace::new(speed, timer, permit))
        };
        self.unread(&exchange.parts, body).paced(pace())
    }

    /// Waits as the slowdown of the request's session says before its Ajax event is answered (#419), unless as many of
    /// its requests as it slows down at once wait already.
    async fn slow_down(&self, exchange: &Exchange) {
        let delay = exchange.session.lock().slowdown().delay.duration();
        if delay.is_zero() {
            return;
        }
        let Some(timer) = exchange.parts.extensions.get::<crate::push::Timer>() else {
            return;
        };
        let Some(_permit) = self.slowed.permit(&exchange.session_id()) else {
            return;
        };
        timer.sleep(delay).await;
    }

    /// The version of the page's state that `token` names; the token of a render's events names its version too
    /// (#176).
    async fn load(&self, exchange: &Exchange, token: &StateToken) -> Result<StoredState> {
        if exchange.new_session() {
            return Err(Error::new(ErrorKind::Expired, "the request brought no session"));
        }
        let token = match security::without_render(token.as_str()) {
            version if version.len() == token.as_str().len() => token.clone(),
            version => StateToken::new(version),
        };
        let session = exchange.session_id();
        let token = self.left_versions.now(&session, &token);
        self.store
            .load(&session, &token)
            .await?
            .ok_or_else(|| Error::new(ErrorKind::Expired, "the page's state is gone"))
    }

    /// The version's state token and the render's id that the state token of an event, `token`, carries (#176),
    /// checked before anything else of the event. A token without a render, or with one that is not the session's, is
    /// refused as a page whose state is gone: the page of a session a login or a logout renewed in another tab, whose
    /// renders are the old session's, reloads, and a forged render runs no event either.
    pub(crate) fn open_render(&self, exchange: &Exchange, token: &str) -> Result<(StateToken, u64)> {
        if exchange.new_session() {
            return Err(Error::new(ErrorKind::Expired, "the request brought no session"));
        }
        match exchange.session.render_keys().open(token) {
            Some((token, render)) => Ok((StateToken::new(token), render)),
            None => Err(Error::new(
                ErrorKind::Expired,
                "the state token names no render of the session's, so the page's state is gone for it",
            )),
        }
    }

    /// The compression of the answers of page `P`: its own, or the application's.
    fn compression_of<P: DataPage>(&self) -> crate::Compression {
        self.page_compression
            .get(&TypeId::of::<P>())
            .copied()
            .unwrap_or(self.compression)
    }

    pub(crate) async fn save(&self, key: &StateKey, state: Bytes) -> Result<StateToken> {
        self.store.save(key, state, self.state_ttl).await
    }

    /// Lets the store go of `key`, the version an Ajax answer replaced in the address bar (#591); the answer goes on
    /// should the store fail.
    pub(crate) async fn replaced(&self, key: &StateKey) {
        if let Err(error) = self.store.replaced(key).await {
            tracing::warn!(error = %error, "the version an Ajax answer replaced could not be let go of");
        }
    }

    /// Sends what a handler pushed, once its event is handled (#13).
    pub(crate) fn push_all(&self, pushes: Vec<Pushed>) {
        for pushed in pushes {
            self.pusher.publish(pushed);
        }
    }

    /// Sends the browser to `url`: a `303 See Other`, or the Ajax answer that says so. Every redirect of a page, an
    /// event, an intercept, the sign-in, a request listener and the fallback goes through here, and its URL is checked
    /// here, last, wherever it came from (#374), as [`Sites::fit`](sites::Sites::fit) says: an error of kind
    /// [`Internal`](ErrorKind::Internal) for a URL a browser takes for another host's, `//…` or `/\…` (#339), for one
    /// of what is not a page, `javascript:` (#372), and for another site's of an origin the application does not allow
    /// (#374); another site's goes as it was parsed. The `303` to another site's sends it no `Referer` (#372).
    pub(crate) fn redirect(&self, exchange: &Exchange, url: &str) -> Result<Response<Body>> {
        self.send_away(exchange, url, false)
    }

    /// Closes the popup window the page is in, or sends the browser to `url`, as [`redirect`](Self::redirect) does, when
    /// no script opened it (#1395).
    pub(crate) fn close_popup(&self, exchange: &Exchange, url: &str) -> Result<Response<Body>> {
        self.send_away(exchange, url, true)
    }

    fn send_away(&self, exchange: &Exchange, url: &str, close: bool) -> Result<Response<Body>> {
        let url = self.routes.sites().fit(url)?;
        let url = url.as_str();
        if exchange.ajax {
            return Ok(json_response(&AjaxResponse {
                redirect: Some(url.to_owned()),
                close,
                ..AjaxResponse::default()
            }));
        }
        let location = HeaderValue::from_str(url)
            .map_err(|error| Error::internal(format!("cannot redirect to `{}`", url.escape_debug()), error))?;
        let mut response = Response::new(Body::empty());
        *response.status_mut() = StatusCode::SEE_OTHER;
        let headers = response.headers_mut();
        headers.insert(LOCATION, location);
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        // Another site gets no `Referer` (#372): the browser follows the policy of the redirect for the request it
        // makes next, so the page's URL, with its state token, stays here, whatever the application's policy.
        if sites::is_absolute(url) {
            headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
        }
        Ok(response)
    }

    /// The answer to the request of `exchange` that failed with `failure`, which the request listeners hear (#181):
    /// when `map`, the first answer their `map_failure` gives, and whether it was theirs; else the error's answer.
    fn failure_mapped(&self, exchange: &Exchange, mut failure: Failure, map: bool) -> (Response<Body>, bool) {
        if exchange.tracked.is_some() {
            let details = self.logged(exchange, &failure);
            failure.logged = true;
            if let Some(response) = self.failed(exchange, &failure, &details, map) {
                return (response, true);
            }
        }
        (self.failure(exchange, failure), false)
    }

    fn failure(&self, exchange: &Exchange, failure: Failure) -> Response<Body> {
        let details = self.logged(exchange, &failure);
        let Failure {
            error,
            status,
            allow,
            logged: _,
            panic: _,
            brought: _,
        } = failure;

        let plain = if exchange.resource {
            !accepts_html(&exchange.parts.headers)
        } else {
            exchange.ajax
        };
        let mut response = if exchange.ajax && !exchange.resource && error.kind() == ErrorKind::Expired {
            json_response(&AjaxResponse {
                reload: true,
                ..AjaxResponse::default()
            })
        } else if plain {
            let reason = status.canonical_reason().unwrap_or("Error");
            let text = if exchange.ajax && !exchange.resource && self.mode == Mode::Development {
                format!("{reason}: {details}")
            } else {
                reason.to_owned()
            };
            let mut response = Response::new(Body::from(text));
            *response.status_mut() = status;
            let headers = response.headers_mut();
            headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
            headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
            if exchange.ajax && !exchange.resource {
                let language = exchange.parts.extensions.get::<prefix::UrlLanguage>();
                let page = self
                    .routes
                    .find(exchange.parts.uri.path())
                    .map(|(route, _)| route.mount_id());
                self.with_error_page(&mut response, error.kind(), &details, language, page);
            }
            response
        } else {
            let home = self.error_home();
            let restart = (error.kind() == ErrorKind::Expired && !exchange.resource).then(|| exchange.page_url());
            let page = ErrorPage {
                status,
                kind: error.kind(),
                details: (self.mode == Mode::Development).then_some(details.as_str()),
                restart: restart.as_deref(),
                home: home.as_deref(),
                nonce: exchange.nonce(),
            };
            html_response(status, self.reloading(exchange, self.error_page(&page)))
        };
        if let Some(allow) = allow {
            let allow = HeaderValue::from_str(&allow).expect("the allowed methods are ASCII");
            response.headers_mut().insert(ALLOW, allow);
        }
        if error.kind() == ErrorKind::Unavailable {
            response
                .headers_mut()
                .insert(RETRY_AFTER, HeaderValue::from(RETRY_AFTER_SECONDS));
        }
        response
    }
}

impl Inner {
    /// The error page `html`, subscribed to the application's topic of development with live reload (#291): only when
    /// the request asked for a page, not for an event a reload would run again, and the browser keeps its session.
    fn reloading(&self, exchange: &Exchange, html: String) -> String {
        let Some(started) = &exchange.started else {
            return html;
        };
        let parts = &exchange.parts;
        let asks_page = matches!(parts.method, Method::GET | Method::HEAD)
            && !exchange.resource
            && !form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes())
                .any(|(name, _)| name == EVENT_PARAM);
        if !asks_page {
            return html;
        }
        match self.live_tokens(exchange, started) {
            Some((token, mark)) => pages::with_live_reload(html, &token, &mark, exchange.nonce(), self.base.as_ref()),
            None => html,
        }
    }

    /// The push token and the mark, `started`, with which an answer without a stored page reloads as a file changes
    /// (#291): only with live reload, when the browser keeps its session.
    pub(super) fn live_tokens(&self, exchange: &Exchange, started: &push::Mark) -> Option<(String, String)> {
        let live = self.live_reload.as_ref()?;
        if !exchange.session.lock().outlives_failure() {
            return None;
        }
        let instance = InstanceId::generate();
        let params = security::push_params(None).expect("no parameters fit a token");
        let token = exchange
            .session
            .push_token(instance, MountId::ERROR_PAGE, &params, &live.topic);
        let session = SessionKey::new(security::session_key(&self.secret, &exchange.session_id()));
        let mark = security::push_mark(&self.secret, &session, instance, &started.to_string());
        Some((token, mark))
    }

    /// Logs `failure` of the request of `exchange`, unless it was logged where it was caught, as a panic is (#156), and
    /// gives its details: the error and its causes.
    fn logged(&self, exchange: &Exchange, failure: &Failure) -> String {
        let details = describe(&failure.error);
        let (status, path) = (failure.status, exchange.parts.uri.path());
        if !failure.logged {
            if failure.error.kind() == ErrorKind::Internal {
                tracing::error!(%status, path, "{details}");
            } else {
                tracing::debug!(%status, path, "{details}");
            }
        }
        details
    }

    /// The answer to a panic outside a page or a resource (#156): in the store of the sessions, or in Bails. Logged
    /// here, it is answered with a `500`: with plain text to an Ajax request, and to one that does not take HTML, and
    /// with the error page to the others.
    fn panicked(&self, asks: &Asks, panic: &Panic) -> Response<Body> {
        tracing::error!(
            location = panic.location.as_deref(),
            backtrace = panic.backtrace.as_deref(),
            "a panic was answered with 500: {}",
            panic.message
        );
        self.plain_failure(
            asks,
            StatusCode::INTERNAL_SERVER_ERROR,
            ErrorKind::Internal,
            &panic.to_string(),
        )
    }

    /// The answer to a request at one of Bails' own paths that a request listener's `begun` refused with `error`
    /// (#181), logged as a page's errors are.
    fn refused(&self, asks: &Asks, parts: &Parts, error: Error) -> Response<Body> {
        let failure = Failure::from(error);
        let details = describe(&failure.error);
        let (status, path) = (failure.status, parts.uri.path());
        if failure.error.kind() == ErrorKind::Internal {
            tracing::error!(%status, path, "{details}");
        } else {
            tracing::debug!(%status, path, "{details}");
        }
        self.plain_failure(asks, status, failure.error.kind(), &details)
    }

    /// The answer of `status` for an error of `kind` with `details` outside a page or a resource: with plain text to an
    /// Ajax request, and to one that does not take HTML, and with the error page to the others; the details only in
    /// [`Mode::Development`].
    fn plain_failure(&self, asks: &Asks, status: StatusCode, kind: ErrorKind, details: &str) -> Response<Body> {
        let development = self.mode == Mode::Development;
        if asks.ajax || !asks.html {
            let reason = status.canonical_reason().unwrap_or("Error");
            let text = if asks.ajax && development {
                format!("{reason}: {details}")
            } else {
                reason.to_owned()
            };
            let mut response = Response::new(Body::from(text));
            *response.status_mut() = status;
            let headers = response.headers_mut();
            headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
            headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
            if asks.ajax {
                let page = asks.pages.as_ref().and_then(AnsweredPages::reached);
                self.with_error_page(&mut response, kind, details, None, page);
            }
            return response;
        }
        let home = self.error_home();
        let page = ErrorPage {
            status,
            kind,
            details: development.then_some(details),
            restart: None,
            home: home.as_deref(),
            nonce: asks.nonce.as_ref().map(CspNonce::value),
        };
        html_response(status, self.error_page(&page))
    }

    /// The URL of the home page for an error page (#184): none when a URL listener fails or panics while it maps it,
    /// which is logged, so an error page is always answered.
    fn error_home(&self) -> Option<String> {
        match panics::catch_now(|| self.routes.home_url(), self.forward_panics) {
            Ok(Ok(home)) => home,
            Ok(Err(error)) => {
                tracing::error!("the error page links to no home page, as its URL could not be written: {error}");
                None
            }
            Err(panic) => {
                tracing::error!(
                    location = panic.location.as_deref(),
                    "the error page links to no home page, as a URL listener panicked while writing its URL: {}",
                    panic.message
                );
                None
            }
        }
    }

    /// The application's error page for `page`; the default one when the application's panics (#156).
    fn error_page(&self, page: &ErrorPage<'_>) -> String {
        match panics::catch_now(|| self.error_pages.render(page), self.forward_panics) {
            Ok(html) => html,
            Err(panic) => {
                tracing::error!(
                    location = panic.location.as_deref(),
                    backtrace = panic.backtrace.as_deref(),
                    "the application's error page panicked, so the default one was answered: {}",
                    panic.message
                );
                DefaultErrorPages.render(page)
            }
        }
    }
}

/// Whether `response`, a success, a redirect or a page of a status it chose (#1122), keeps what its request did.
fn is_kept(response: &Response<Body>) -> bool {
    let status = response.status();
    response.extensions().get::<crate::page_answer::Chosen>().is_some()
        || status.is_success()
        || status.is_redirection()
}

/// Whether the request's body is a form, `application/x-www-form-urlencoded`.
pub(crate) fn is_form(parts: &Parts) -> bool {
    parts
        .headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/x-www-form-urlencoded"))
}

/// The first field of each of `names` in the form `body`, and nothing of the others.
fn first_fields(body: &[u8], names: &[&str]) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::with_capacity(names.len());
    for (name, value) in form_urlencoded::parse(body) {
        if names.contains(&&*name) && find_field(&found, &name).is_none() {
            found.push((name.into_owned(), value.into_owned()));
            if found.len() == names.len() {
                break;
            }
        }
    }
    found
}

/// The value of the first of `fields` named `name`.
fn find_field<'f>(fields: &'f [(String, String)], name: &str) -> Option<&'f str> {
    fields.iter().find(|(n, _)| n == name).map(|(_, value)| value.as_str())
}

/// Whether the request's `Accept` takes HTML, as a browser's navigation does; `*/*` alone, as `fetch` sends, does not.
fn accepts_html(headers: &http::HeaderMap) -> bool {
    headers
        .get_all(ACCEPT)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|range| {
            let mut parts = range.split(';').map(str::trim);
            let kind = parts.next().unwrap_or_default();
            let refused = parts.any(|param| {
                param
                    .strip_prefix("q=")
                    .and_then(|q| q.parse::<f32>().ok())
                    .is_some_and(|q| q <= 0.0)
            });
            !refused && (kind.eq_ignore_ascii_case("text/html") || kind.eq_ignore_ascii_case("application/xhtml+xml"))
        })
}

/// The request's `Accept-Language` header; empty without one.
pub(crate) fn accept_language(parts: &Parts) -> &str {
    parts
        .headers
        .get(ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
}

/// Reads `e=<path>.<event>`: `form:save.submit`, or `.click` for the page's root.
fn parse_event_target(text: &str) -> Result<(ComponentPath, &str)> {
    parse_target(text, "event", crate::event::is_event_name)
}

/// Reads `r=<path>.<resource>`.
fn parse_resource_target(text: &str) -> Result<(ComponentPath, &str)> {
    parse_target(text, "resource", crate::download::is_name)
}

/// Splits at the first dot: a path has none, an event's name may (#1632).
fn parse_target<'t>(text: &'t str, what: &str, is_name: fn(&str) -> bool) -> Result<(ComponentPath, &'t str)> {
    let bad = || Error::new(ErrorKind::BadRequest, format!("`{text}` names no component and {what}"));
    let (path, name) = text.split_once('.').ok_or_else(bad)?;
    let path = ComponentPath::parse(path).map_err(|_| bad())?;
    if !is_name(name) {
        return Err(bad());
    }
    Ok((path, name))
}

/// Whether reading a body failed because the server waited too long for it.
pub(crate) fn is_timed_out(error: &(dyn std::error::Error + 'static)) -> bool {
    std::iter::successors(Some(error), |error| error.source()).any(|error| {
        error
            .downcast_ref::<std::io::Error>()
            .is_some_and(|error| error.kind() == std::io::ErrorKind::TimedOut)
    })
}

/// Whether reading a body failed because it is larger than a limit: the application's own, or one a middleware set
/// before, such as `tower-http`'s `RequestBodyLimitLayer`, whose error a server may wrap in its own (Axum does).
pub(crate) fn is_too_large(error: &(dyn std::error::Error + 'static)) -> bool {
    let mut cause = Some(error);
    while let Some(error) = cause {
        if error.is::<LengthLimitError>() {
            return true;
        }
        cause = error.source();
    }
    false
}

/// The error and its causes, for the log and the developer.
fn describe(error: &Error) -> String {
    let mut text = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

pub(crate) fn html_response(status: StatusCode, html: String) -> Response<Body> {
    let mut response = Response::new(Body::from(html));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

pub(crate) fn json_response(answer: &AjaxResponse) -> Response<Body> {
    compressed_json(answer, crate::Compression::off(), &HeaderMap::new())
}

/// The Ajax answer `answer`, compressed as `compression` says for a request with `headers` (#768).
pub(crate) fn compressed_json(
    answer: &impl serde::Serialize,
    compression: crate::Compression,
    headers: &HeaderMap,
) -> Response<Body> {
    let json = serde_json::to_vec(answer).expect("an Ajax answer is JSON");
    let mut response = Response::new(Body::empty());
    let answered = response.headers_mut();
    answered.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    answered.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    let json = compression.apply(headers, answered, json);
    *response.body_mut() = Body::from(json);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_names_a_component_and_an_event() {
        let (path, name) = parse_event_target("form:save.submit").unwrap();
        assert_eq!((path.as_str(), name), ("form:save", "submit"));

        let (path, name) = parse_event_target(".click").unwrap();
        assert!(path.is_root());
        assert_eq!(name, "click");

        let (path, name) = parse_event_target("form:save.shown.bs.modal").unwrap();
        assert_eq!((path.as_str(), name), ("form:save", "shown.bs.modal"));
        let (path, name) = parse_event_target(".item:moved_on").unwrap();
        assert_eq!((path.as_str(), name), ("", "item:moved_on"));

        for bad in ["click", "form:save.", "form::save.click", "a b.click", "form.sub mit"] {
            assert_eq!(
                parse_event_target(bad).unwrap_err().kind(),
                ErrorKind::BadRequest,
                "{bad}"
            );
        }
    }

    #[test]
    fn the_first_field_of_a_name_is_found_among_many() {
        let body = b"a&a&_ta%62=one&_tab=two&b=3&_token=t+1";
        assert_eq!(
            first_fields(body, &["_tab", "_token", "_state"]),
            [("_tab".into(), "one".into()), ("_token".into(), "t 1".into())]
        );
        assert!(first_fields(body, &["_state"]).is_empty());
        assert!(first_fields(b"", &["_state"]).is_empty());
    }

    #[test]
    fn a_resource_s_name_has_no_dot() {
        let (path, name) = parse_resource_target("form:save.report").unwrap();
        assert_eq!((path.as_str(), name), ("form:save", "report"));
        for bad in ["form.save.report", "form:save.", "form:save.a_b", "form:save.a:b"] {
            assert!(parse_resource_target(bad).is_err(), "{bad}");
        }
    }

    #[tokio::test]
    async fn a_body_over_a_limit_is_found_among_the_causes() {
        use http_body_util::BodyExt;

        let over = || async {
            http_body_util::Limited::new(http_body_util::Full::new(Bytes::from("too long")), 4)
                .collect()
                .await
                .unwrap_err()
        };
        let wrapped = Error::new(ErrorKind::BadRequest, "cannot read").with_source(over().await);

        assert!(is_too_large(&*over().await));
        assert!(is_too_large(&wrapped));
        assert!(!is_too_large(&std::io::Error::other("connection reset")));
    }

    #[test]
    fn html_is_accepted_when_the_request_says_so() {
        let accepts = |value: &str| {
            let mut headers = http::HeaderMap::new();
            headers.insert(ACCEPT, HeaderValue::from_str(value).unwrap());
            accepts_html(&headers)
        };

        assert!(accepts(
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8"
        ));
        assert!(accepts("application/json, TEXT/HTML; q=0.5"));
        assert!(!accepts("*/*"));
        assert!(!accepts("application/json"));
        assert!(!accepts("text/html;q=0, */*"));
        assert!(!accepts_html(&http::HeaderMap::new()));
    }

    #[test]
    fn an_error_is_described_with_its_causes() {
        let error = Error::internal("cannot save", std::io::Error::other("disk full"));

        assert_eq!(describe(&error), "cannot save: disk full");
    }
}
