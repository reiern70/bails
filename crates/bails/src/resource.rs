//! Resources: files, images, downloads and JSON at URLs of their own, mounted like pages (#26), as Wicket's
//! `mountResource` mounts them.
//!
//! A [`Resource`] is mounted at a path with [`AppBuilder::mount_resource`](crate::AppBuilder::mount_resource), in the
//! same table as the pages and by the same rules: `/files/{name}`, where a literal segment wins over a `{…}` one, and a
//! path is a page's or a resource's, never both. Its typed [`Params`](Resource::Params) come from the path and the
//! query, as a page's do, and its URL from them with [`App::url_of_resource`](crate::App::url_of_resource), or from a
//! handler or a component with the contexts' `url_of_resource`.
//!
//! Its [`respond`](Resource::respond) gives an [`Answer`]: bytes with their content type, text, JSON through `serde`,
//! or a [download](Answer::download), with the caching the resource chooses. Errors are answered with their status:
//! with the error pages to a request that accepts HTML, a browser's, and with plain text to the others.
//!
//! A resource makes no session: it reads and changes the one the request brings, if any
//! ([`ResourceContext::session`]), and can renew it at login or end it at logout, as a handler can (#28), such as at
//! the end of a login through another site. What it puts into a session the request did not bring is not kept.
//!
//! A component answers requests at its page's URL in the same way, reading the page's state:
//! [`Component::on_resource`](crate::Component::on_resource) gives an [`Answer`] too, with a [`ResourceContext`] (#27).
//!
//! # Caching
//!
//! An answer with an [entity tag](Answer::etag) or a [time of last change](Answer::last_modified) is answered with
//! `304 Not Modified` and no body to a conditional `GET` (`If-None-Match`, `If-Modified-Since`) that names the same
//! version. Its `Cache-Control` is the resource's choice ([`Answer::cache_control`]); by default `private, no-cache`
//! when the answer has such a validator, so the browser keeps its copy and asks each time whether it is still the
//! current one, and `no-store` when it has none.
//!
//! # URLs that change with the content
//!
//! A resource whose content its parameters alone decide, as an image compiled in or a file of a
//! [`Folder`](crate::folder::Folder), can say its hash with [`Resource::content_hash`] (#1576). The URLs Bails writes for
//! it then hold the hash, `/logo.png?bails-v=9f86d081884c7d65`, so a changed content has a new URL, and its answer at that
//! URL is kept for a year without asking again, as an [asset](mod@crate::asset)'s: `public, max-age=31536000, immutable`,
//! in place of the resource's own `Cache-Control`. Of that one, `private` stays, which a resource whose
//! [`access`](Resource::access) is not everyone's sets to keep its content out of the proxies' caches, and one with
//! `no-store` or `no-cache` is left as it is.
//!
//! Bails compares the bytes it answers with the hash the URL holds. When they are not that content, as at the URL of an
//! earlier version, or on a server not updated yet, the resource's own `max-age` does not hold: the answer has the
//! default `Cache-Control` above. A [stream](Answer::stream) and a [temporary file](Answer::temporary_file) are never
//! compared, so they are answered so too. A URL written by hand, without the hash, keeps the resource's own.
//!
//! ```
//! use std::sync::LazyLock;
//!
//! use bails::{Answer, ContentHash, Resource, ResourceContext, Result};
//!
//! const LOGO: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>";
//! static LOGO_HASH: LazyLock<ContentHash> = LazyLock::new(|| ContentHash::of(LOGO));
//!
//! struct Logo;
//!
//! impl Resource for Logo {
//!     type Params = ();
//!
//!     fn content_hash(_params: &()) -> Option<ContentHash> {
//!         Some(*LOGO_HASH)
//!     }
//!
//!     async fn respond(_params: (), _cx: &ResourceContext<'_>) -> Result<Answer> {
//!         Ok(Answer::bytes("image/svg+xml", LOGO))
//!     }
//! }
//!
//! let app = bails::App::builder().mount_resource::<Logo>("/logo.svg").build();
//! assert_eq!(app.url_of_resource::<Logo>(&()).unwrap(), format!("/logo.svg?bails-v={}", *LOGO_HASH));
//! ```
//!
//! # Ranges
//!
//! An answer of bytes or of a [file](Answer::file) takes a `GET` of a part of it (`Range: bytes=100-199`), as a video's
//! player and a resumed download send (#1123): `206 Partial Content` with that part alone, or `416` past the end. An
//! `If-Range` that names another version gets the whole answer, so give the answer a validator when its content changes.
//! Several ranges at once get the whole answer, as do a [temporary file](Answer::temporary_file) and a
//! [stream](Answer::stream), which are made anew for each request.
//!
//! # Methods
//!
//! A resource takes `GET` and `HEAD` by default; [`Resource::METHODS`] adds others, such as `POST`, `PUT` or `DELETE`,
//! and a request of any other method is answered with `405` and the `Allow` header. Requests of other methods than
//! `GET` and `HEAD` change things, so by default they must come from the application's own pages, as events do: from
//! the page's own site (`Origin`), with the session's request token in the [`TOKEN_HEADER`] header, or, in a form's
//! body, in the `bails-token` field. A resource for other clients, such as a webhook or an API with its own
//! credentials, takes them from anyone instead ([`Callers::Anyone`]) and checks the credentials itself.
//!
//! # Bodies
//!
//! The body of a request is read whole, up to the application's [body limit](crate::AppBuilder::body_limit), and
//! given as [`ResourceContext::body`]; a resource that takes uploads streams it instead, with a limit of its own
//! ([`Resource::BODY`], #178): see [`request_body`], and for a `multipart/form-data` body with files,
//! [`ResourceContext::multipart`]. Nothing of a body is read before the method,
//! the resource's [`access`](Resource::access), the application's rule and, for the application's pages, the request
//! token in the [`TOKEN_HEADER`] header were checked; a token in a form's body is checked once the body was read. The
//! body of a `GET` or a `HEAD` is never read.
//!
//! ```
//! use bails::{Answer, ErrorKind, Error, Resource, ResourceContext, Result};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize)]
//! struct Year {
//!     year: u16,
//! }
//!
//! /// The sales of a year as a spreadsheet, at `/reports/{year}`.
//! struct SalesReport;
//!
//! impl Resource for SalesReport {
//!     type Params = Year;
//!
//!     async fn respond(params: Year, _cx: &ResourceContext<'_>) -> Result<Answer> {
//!         if params.year < 2000 {
//!             return Err(Error::new(ErrorKind::NotFound, format!("no sales in {}", params.year)));
//!         }
//!         let csv = format!("month,sales\n1,{}\n", params.year);
//!         Ok(Answer::bytes("text/csv; charset=utf-8", csv)
//!             .download(&format!("sales-{}.csv", params.year))
//!             .etag(format!("sales-{}-v1", params.year)))
//!     }
//! }
//!
//! let app = bails::App::builder().mount_resource::<SalesReport>("/reports/{year}").build();
//! assert_eq!(app.url_of_resource::<SalesReport>(&Year { year: 2026 }).unwrap(), "/reports/2026");
//! ```

use std::fmt;
use std::fs::File;
use std::future::Future;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use bytes::Bytes;
use futures_util::{Stream, StreamExt};
use http::header::{
    ACCEPT_RANGES, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ETAG,
    IF_MODIFIED_SINCE, IF_NONE_MATCH, IF_RANGE, LAST_MODIFIED, LOCATION, RANGE, REFERRER_POLICY,
};
use http::request::Parts;
use http::{HeaderMap, HeaderName, HeaderValue, Method, Response, StatusCode};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::access::{Access, AccessContext};
use crate::app::document::Outside;
use crate::app::routes::Routes;
use crate::app::sites::Sites;
use crate::body::{AnswerStream, FileBody, StreamBody};
use crate::content_hash::Stamp;
use crate::form::TempStore;
use crate::given::{self, Gifts};
use crate::multipart::{Files, Multipart, MultipartLimits};
use crate::request_body::{self, BodyStream, ResourceBody, Taken, Unread};
use crate::session::SessionCell;
use crate::text::Scope;
use crate::{
    Args, Body, ComponentPath, ContentHash, DataPage, Error, ErrorKind, InstanceId, Language, PageContext, Result,
    SessionData, SessionGuard, SessionId, Texts,
};

/// The request header that brings the session's request token to a resource, for the requests that change things:
/// `Bails-Token: <request token>`, the content of the page's `<meta name="bails-token">`.
pub const TOKEN_HEADER: &str = "Bails-Token";

/// The response header that brings the token of the page's next version to the client, after a `POST` to a
/// component's resource changed the page's state (#27): `Bails-State: <state token>`, with a new render's id (#176).
pub const STATE_HEADER: &str = "Bails-State";

/// What a browser keeps a resource for when its URL changes with its content: a year, without asking again.
const CACHE_FOREVER: &str = "public, max-age=31536000, immutable";

/// The same, for the browser alone.
const CACHE_FOREVER_PRIVATE: &str = "private, max-age=31536000, immutable";

/// What a file name's `filename*` percent-encodes: all but the characters RFC 8187 lets stand.
const ATTR_CHAR: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'!')
    .remove(b'#')
    .remove(b'$')
    .remove(b'&')
    .remove(b'+')
    .remove(b'-')
    .remove(b'.')
    .remove(b'^')
    .remove(b'_')
    .remove(b'`')
    .remove(b'|')
    .remove(b'~');

/// A file, an image, a download or JSON at a URL of its own, mounted with
/// [`AppBuilder::mount_resource`](crate::AppBuilder::mount_resource); see the [module](self) for an example.
///
/// Each request for its URL converts the path's `{…}` segments and the query into its [`Params`](Self::Params) and
/// asks [`respond`](Self::respond) for the answer. Nothing is kept between requests.
pub trait Resource: Send + Sync + 'static {
    /// The typed parameters of the resource's URL, from its path (`/files/{name}`) and query, through `serde`, as a
    /// page's; `()` for a resource without any.
    type Params: Serialize + DeserializeOwned + Send + 'static;

    /// The methods the resource takes: `GET` by default. `HEAD` is taken wherever `GET` is. Requests of other methods
    /// are answered with `405 Method Not Allowed`.
    const METHODS: &'static [Method] = &[Method::GET];

    /// Who may send the requests of other methods than `GET` and `HEAD`, which change things: the application's own
    /// pages by default.
    const CALLERS: Callers = Callers::Pages;

    /// How the resource takes the body of a request (#178): whole, up to the application's
    /// [body limit](crate::AppBuilder::body_limit), by default; or [streamed](ResourceBody::streamed), with a limit of
    /// its own, for uploads. See [`request_body`].
    const BODY: ResourceBody = ResourceBody::whole();

    /// The query parameters a request may bring in the clear when the resource's URLs are sealed
    /// ([`AppBuilder::seal_resource_urls`](crate::AppBuilder::seal_resource_urls), #1308), such as the window of rows a
    /// script adds to the URL it was given: none by default. Any other is answered with `404`, and so is one of these
    /// that the URL seals already, so nothing sealed is changed from outside.
    const CLEAR_QUERY: &'static [&'static str] = &[];

    /// Whether the resource's URLs may be sealed (#1308): `false` for one whose URLs are written by hand, kept, or read
    /// by a script or another site, which [`AppBuilder::seal_resource_urls`](crate::AppBuilder::seal_resource_urls)
    /// then leaves in the clear.
    const SEALABLE: bool = true;

    /// The answer to a request with `params`. An error of kind [`NotFound`](ErrorKind::NotFound) when they point at
    /// nothing, as for a page; every error is answered with its status.
    fn respond(params: Self::Params, cx: &ResourceContext<'_>) -> impl Future<Output = Result<Answer>> + Send;

    /// The hash of the content [`respond`](Self::respond) answers `params` with, which the URLs Bails writes for them
    /// then hold (#1576): `None`, the default, for a content that depends on more than the parameters, as the user or
    /// the language, or is not known before it is asked for. Asked each time a URL is written, and for a request whose
    /// URL holds a hash. See [the module](self#urls-that-change-with-the-content).
    fn content_hash(params: &Self::Params) -> Option<ContentHash> {
        let _ = params;
        None
    }

    /// Whether the request with `params` may reach the resource (#160): asked once its method is taken, before its body
    /// is read, and before the application's [rule](crate::access::AccessRule::resource), which a
    /// [`Deny`](Access::Deny) here keeps from being asked. [`Allow`](Access::Allow) by default. See
    /// [`access`](crate::access): a [`SignIn`](Access::SignIn) sends the browser's navigation to the sign-in page,
    /// and refuses any other request with `403`.
    fn access(params: &Self::Params, cx: &AccessContext<'_>) -> Access {
        let _ = (params, cx);
        Access::Allow
    }
}

/// Who may send a [`Resource`] the requests of other methods than `GET` and `HEAD`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Callers {
    /// The application's own pages, as events: the request comes from the page's own site (`Origin`), with the
    /// request's session and its request token, in the [`TOKEN_HEADER`] header or the `bails-token` field of a form's
    /// body; a [streamed](ResourceBody::streamed) body only in the header, which is checked before any of the body is
    /// read. Others are answered with `403 Forbidden`.
    #[default]
    Pages,
    /// Any client, such as a webhook or an API's: Bails checks neither its origin, nor its session, nor a request
    /// token, and the resource checks the credentials the request brings, such as a signature. The opt-out of a
    /// resource that the application's pages do not call.
    Anyone,
}

/// What a [`Resource`], or a component's resource ([`Component::on_resource`](crate::Component::on_resource), #27),
/// can see of the request it answers.
pub struct ResourceContext<'r> {
    parts: &'r Parts,
    session: &'r SessionCell,
    /// The id of the session the request brings.
    id: Option<SessionId>,
    body: Taken,
    /// The body of a component's resource as it arrived, with the application's limit, until the component says how it
    /// takes it (#178); in a mutex, as the body is no `Sync`.
    arrived: Mutex<Option<(Arrived, u64)>>,
    language: &'r Language,
    locale: &'r Language,
    routes: &'r Routes,
    /// Whether the URLs begin with the language.
    language_prefix: bool,
    texts: &'r Texts,
    /// Where the files of a multipart body are kept (#178).
    uploads: &'r TempStore,
    /// The component whose resource is asked for; the root for a mounted resource.
    path: ComponentPath,
    /// The page whose component's resource is asked for (#1861); none for a mounted resource.
    instance: Option<InstanceId>,
    /// The templates the component sits in, found on the way down to it.
    scope: Scope,
    /// The values the components on the way down to it give, its own included, the nearest last (#230).
    given: Gifts,
}

impl<'r> ResourceContext<'r> {
    pub(crate) fn new(
        parts: &'r Parts,
        session: &'r SessionCell,
        body: Taken,
        (language, locale): (&'r Language, &'r Language),
        routes: &'r Routes,
        texts: &'r Texts,
        uploads: &'r TempStore,
    ) -> Self {
        let id = {
            let session = session.lock();
            session.brought().then(|| session.id().clone())
        };
        Self {
            parts,
            session,
            id,
            body,
            arrived: Mutex::new(None),
            language,
            locale,
            routes,
            language_prefix: false,
            texts,
            uploads,
            path: ComponentPath::root(),
            instance: None,
            scope: Scope::default(),
            given: Gifts::new(),
        }
    }

    /// The same context, in an application whose URLs begin with the language when `prefix` says so.
    pub(crate) fn with_language_prefix(mut self, prefix: bool) -> Self {
        self.language_prefix = prefix;
        self
    }

    /// The same context, for the resource of the component at `path` (#27).
    pub(crate) fn at(mut self, path: ComponentPath) -> Self {
        self.path = path;
        self
    }

    /// The same context, for the resource of a component of the page `instance`.
    pub(crate) fn of_page(mut self, instance: InstanceId) -> Self {
        self.instance = Some(instance);
        self
    }

    /// The templates the component sits in, which the dispatch finds on its way down.
    pub(crate) fn scope_mut(&mut self) -> &mut Scope {
        &mut self.scope
    }

    /// Where the dispatch keeps the values the components on its way down give (#230).
    pub(crate) fn given_mut(&mut self) -> &mut Gifts {
        &mut self.given
    }

    /// For a component's resource (#27), the value of type `T` the nearest component around the component gives, or
    /// the component itself gives, in [`Component::provide`](crate::Component::provide), as it read it while it
    /// rendered (#230): asked on the way down to it, from the state as the request came. `None` when none does, and
    /// always for a mounted [`Resource`], which no component is around. See the
    /// [`given`](crate::given#in-handlers) module.
    pub fn given<T: std::any::Any>(&self) -> Option<&T> {
        given::nearest(&self.given)
    }

    /// The same context, whose body `arrived` so far, for a component's resource (#178), within the application's
    /// `limit` unless the component has its own: the component it is for says how it takes it once it is found
    /// ([`take_body`](Self::take_body)).
    pub(crate) fn arrived(mut self, arrived: Arrived, limit: u64) -> Self {
        self.arrived = Mutex::new(Some((arrived, limit)));
        self
    }

    /// Takes the body of a component's resource as the component says, `body` (#178): reads it whole, within its limit
    /// or else the application's, or opens its stream. The fields of a form's body read now, which the component's
    /// parameters get too; none when the body is streamed, or was read before.
    ///
    /// A body read before the component was found, as its request brought its tokens in it, cannot be streamed: an
    /// error of kind [`BadRequest`](ErrorKind::BadRequest).
    pub(crate) async fn take_body(&mut self, body: ResourceBody) -> Result<Vec<(String, String)>> {
        let taken = self.arrived.get_mut().unwrap_or_else(PoisonError::into_inner).take();
        let Some((arrived, limit)) = taken else {
            return Ok(Vec::new());
        };
        let limit = body.max_bytes().unwrap_or(limit);
        match arrived {
            Arrived::Nothing => {
                if body.is_streamed() {
                    self.body = Taken::streamed(BodyStream::empty());
                }
                Ok(Vec::new())
            }
            Arrived::Read(bytes) => {
                if body.is_streamed() {
                    return Err(Error::new(
                        ErrorKind::BadRequest,
                        "a resource that streams its body takes the request token in the `Bails-Token` header and the \
                         page's state in the query",
                    ));
                }
                if bytes.len() as u64 > limit {
                    return Err(Error::new(
                        ErrorKind::TooLarge,
                        format!("the body is larger than its limit of {limit} bytes"),
                    ));
                }
                self.body = Taken::whole(bytes);
                Ok(Vec::new())
            }
            Arrived::Unread(unread) => {
                request_body::check_encoding(&self.parts.headers, body)?;
                if body.is_streamed() {
                    self.body = Taken::streamed(unread.stream(limit)?);
                    return Ok(Vec::new());
                }
                let bytes = unread.whole(limit).await?;
                let form = if crate::app::is_form(self.parts) {
                    form_urlencoded::parse(&bytes).into_owned().collect()
                } else {
                    Vec::new()
                };
                self.body = Taken::whole(bytes);
                Ok(form)
            }
        }
    }

    /// The path of the component whose resource is asked for (#27); the root for a mounted [`Resource`].
    pub fn path(&self) -> &ComponentPath {
        &self.path
    }

    /// The text `key` in the request's language (#11): for a component's resource, the component's, as
    /// [`RenderContext::text`](crate::RenderContext::text) finds it; for a mounted [`Resource`], the application's.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when there is no such text, or it needs arguments.
    pub fn text(&self, key: &str) -> Result<String> {
        self.find_text(key, None)
    }

    /// The text `key` with its arguments, `{ $count }` in Fluent; see [`text`](Self::text).
    pub fn text_with(&self, key: &str, args: &Args) -> Result<String> {
        self.find_text(key, Some(args))
    }

    fn find_text(&self, key: &str, args: Option<&Args>) -> Result<String> {
        let (language, locale) = self.texts.of_component(self.given(), self.language, self.locale);
        self.texts.find(&language, locale, &self.scope, &self.path, key, args)
    }

    /// The request's method: `GET`, or one of [`Resource::METHODS`].
    pub fn method(&self) -> &'r Method {
        &self.parts.method
    }

    /// Sets `cookie` on the answer, should the request succeed or redirect (#239); in place of one of the same name,
    /// domain and path the request set before. See [`cookie`](crate::cookie) for its defaults and its rules.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) when the cookie breaks one of the rules, or the answer
    /// sets [`MAX_COOKIES`](crate::cookie::MAX_COOKIES) already.
    pub fn set_cookie(&self, cookie: crate::cookie::Cookie) -> Result<()> {
        self.session.cookies().set(&cookie)
    }

    /// Removes the cookie `name` of the whole site, or of the application's base path (#199), the host's own;
    /// [`set_cookie`](Self::set_cookie) with a [`Cookie::removal`](crate::cookie::Cookie::removal) removes one set with
    /// a path or a domain.
    pub fn remove_cookie(&self, name: &str) -> Result<()> {
        self.set_cookie(crate::cookie::Cookie::removal(name))
    }

    /// The value of the cookie `name` the request brings; the first, when it brings several
    /// ([`cookie::values`](crate::cookie::values)).
    pub fn cookie(&self, name: &str) -> Option<&'r str> {
        crate::cookie::value(&self.parts.headers, name)
    }

    /// The request's headers.
    pub fn headers(&self) -> &'r HeaderMap {
        &self.parts.headers
    }

    /// A value the application put into the request's extensions, such as a database pool added with a `tower`
    /// layer; `None` when there is none of type `T`.
    pub fn extension<T: Send + Sync + 'static>(&self) -> Option<&'r T> {
        self.parts.extensions.get::<T>()
    }

    /// The id of the session the request brings in its cookie; `None` when it brings none. A resource makes none.
    pub fn session_id(&self) -> Option<&SessionId> {
        self.id.as_ref()
    }

    /// The key of the session the request brings (#66), which names it without being its id: see
    /// [`SessionKey`](crate::SessionKey). `None` when it brings none: a resource makes none.
    pub fn session_key(&self) -> Option<crate::SessionKey> {
        self.session.key()
    }

    /// The session's data, to read and to change, as [`PageContext::session`](crate::PageContext::session) gives it
    /// (#28). A request that brings no session has the default, and what the resource puts into it is not kept.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when the application's session data is not an `S`, or the
    /// guard of an earlier call lives still.
    pub fn session<S: SessionData>(&self) -> Result<SessionGuard<'_, S>> {
        self.session.data()
    }

    /// Gives the session a new id, keeping its data, as
    /// [`EventContext::renew_session`](crate::EventContext::renew_session) does at login (#28). An error of kind
    /// [`Internal`](ErrorKind::Internal) while a guard of the session lives.
    pub fn renew_session(&self) -> Result<()> {
        self.session.borrow()?.renew();
        Ok(())
    }

    /// Gives the session a new id, keeping its data, at the login of `user`, as
    /// [`EventContext::renew_session_for`](crate::EventContext::renew_session_for) does (#578). An error of kind
    /// [`Internal`](ErrorKind::Internal) while a guard of the session lives.
    pub fn renew_session_for(&self, user: &str) -> Result<()> {
        self.session.borrow()?.renew_for(user);
        Ok(())
    }

    /// Keeps `user` signed in after the session ends, as
    /// [`EventContext::stay_signed_in`](crate::EventContext::stay_signed_in) does (#1127). An error of kind
    /// [`Internal`](ErrorKind::Internal) while a guard of the session lives.
    pub fn stay_signed_in(&self, user: &str) -> Result<()> {
        self.session.borrow()?.stay_signed_in(user);
        Ok(())
    }

    /// Ends the session, as [`EventContext::end_session`](crate::EventContext::end_session) does at logout (#28). An
    /// error of kind [`Internal`](ErrorKind::Internal) while a guard of the session lives.
    pub fn end_session(&self) -> Result<()> {
        self.session.borrow()?.end();
        Ok(())
    }

    /// The request's body, read whole up to the resource's [limit](ResourceBody::limit), or else the application's
    /// ([`body_limit`](crate::AppBuilder::body_limit)); empty for a `GET` or a `HEAD`, and for a resource that
    /// [streams](ResourceBody::streamed) its body, which takes it with [`body_stream`](Self::body_stream).
    pub fn body(&self) -> &Bytes {
        &self.body.whole
    }

    /// The request's body as it comes (#178), for a resource that [streams](ResourceBody::streamed) it: see
    /// [`request_body`]. It is taken once; it ends at once for a `GET` or a `HEAD`.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when the resource takes its body whole, or the stream was
    /// taken already.
    pub fn body_stream(&self) -> Result<BodyStream> {
        self.body.take_stream()
    }

    /// The request's `multipart/form-data` body (#178): its fields, and its files, which Bails keeps or gives to the
    /// application's [`FileParts`](crate::form::FileParts) as `files` says, as their bytes come, within `limits`; see
    /// [`multipart`](crate::multipart). It reads the body's [stream](Self::body_stream) when the resource
    /// [streams](ResourceBody::streamed) it, as one that takes files should, so its bytes are never held whole; else the
    /// body read whole.
    ///
    /// An error of kind [`Unsupported`](ErrorKind::Unsupported) when the body is no `multipart/form-data`; of kind
    /// [`TooLarge`](ErrorKind::TooLarge) past a bound, [`BadRequest`](ErrorKind::BadRequest) for a body that breaks
    /// off or is no multipart body, and [`TimedOut`](ErrorKind::TimedOut) for one that stops coming, as
    /// [`BodyStream`] says, with no file kept; of kind [`Internal`](ErrorKind::Internal) when the stream was taken
    /// already, or a file could not be kept.
    pub async fn multipart(&self, limits: &MultipartLimits, files: Files<'_>) -> Result<Multipart> {
        let boundary = crate::multipart::boundary(&self.parts.headers)?
            .ok_or_else(|| Error::new(ErrorKind::Unsupported, "the body is no `multipart/form-data`"))?;
        let body = self.body.any_stream()?;
        let session = self.session_key();
        crate::multipart::read(
            body,
            boundary,
            limits,
            files,
            self.uploads,
            session.as_ref(),
            &self.parts.extensions,
        )
        .await
    }

    /// The language the request is answered in: the one the user chose, kept in the session, or else the one its
    /// `Accept-Language` asks for among the application's texts (#11, #28).
    pub fn language(&self) -> &'r Language {
        self.language
    }

    /// The locale the request writes its numbers and dates in (#244): its [language](Self::language), with the region
    /// the user chose or the browser asks for, `es-PA` where the language is `es`. See [`format`](crate::format).
    pub fn locale(&self) -> &'r Language {
        self.locale
    }

    /// What a page's [`load`](DataPage::load) can see of this request, the same request: its headers and extensions,
    /// its language and its session. For a [`DataProvider`](crate::data::DataProvider) that reads a component's rows
    /// (#62).
    pub fn page_context(&self) -> PageContext<'r> {
        PageContext::of(self.parts, self.session, (self.language, self.locale))
            .with_routes(self.routes)
            .with_texts(self.texts, None)
            .of_page(self.instance)
    }

    /// The full URL of `url` (#475), a path such as `url_of` and `url_of_resource` write, with the scheme, the host and
    /// the port the browsers reach the application at, [`AppBuilder::public_origin`](crate::AppBuilder::public_origin)
    /// or the request's: `https://example.com/files/countries.json`, as Wicket's `UrlRenderer.renderFullUrl`. A full
    /// URL already, or anything that is no path, is given as it is; so is a path when the request has no host.
    pub fn full_url(&self, url: &str) -> String {
        crate::origin::full_url(&self.parts.extensions, url)
    }

    /// The bookmarkable URL of page `P` with `params`, as [`App::url_of`](crate::App::url_of) gives it.
    pub fn url_of<P: DataPage>(&self, params: &P::Params) -> Result<String> {
        self.routes.url_of::<P>(params)
    }

    /// The URL of resource `R` with `params`, as [`App::url_of_resource`](crate::App::url_of_resource) gives it.
    pub fn url_of_resource<R: Resource>(&self, params: &R::Params) -> Result<String> {
        self.routes.url_of_resource::<R>(params)
    }

    /// The XML of `component` over `state` as an answer of `content_type` (#1591), as Wicket's pages with a markup type
    /// of their own: a feed, `application/rss+xml`, a site map, `application/xml`, or an image, `image/svg+xml`.
    ///
    /// The component is one of a page, a struct of `#[template("feed.xml")]` with labels and lists for its ids, and its
    /// templates are read by the rules of XML; see [`Document::render_xml`](crate::Document::render_xml) for what it
    /// may write. Its texts are in the request's language. The URLs it writes are full, with the
    /// [public origin](crate::AppBuilder::public_origin) or else the request's; the state holds one that is a text,
    /// as the `<link>` of an RSS feed, made with [`full_url`](Self::full_url).
    ///
    /// The session and the user are out of the component's reach, and the answer has no script, event or token.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when `content_type` is not one of XML: `text/xml`,
    /// `application/xml`, or one that ends in `+xml`.
    pub fn xml<S>(&self, content_type: &str, component: &dyn crate::Component<S>, state: &S) -> Result<Answer> {
        let kind = content_type.split(';').next().unwrap_or_default().trim();
        let is_xml = ["text/xml", "application/xml"]
            .iter()
            .any(|xml| kind.eq_ignore_ascii_case(xml))
            || kind.to_ascii_lowercase().ends_with("+xml");
        if !is_xml {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("`{content_type}` is no content type of XML, as `application/rss+xml` is"),
            ));
        }
        let origin = self.parts.extensions.get::<crate::origin::Origin>();
        let outside = Outside::new(
            origin.map(|origin| origin.url.as_str()),
            self.routes.base(),
            self.language_prefix.then_some(self.language),
            self.locale.clone(),
        );
        let texts = (self.texts, self.language);
        let (xml, _) = outside.render(component, state, texts, self.routes, None, true)?;
        Ok(Answer::bytes(content_type, xml))
    }
}

/// How the body of a request for a component's resource arrived (#27, #178), before the component says how it takes it.
pub(crate) enum Arrived {
    /// None to read: a `GET`.
    Nothing,
    /// Read whole, within the application's limit, as the request brought its tokens in it.
    Read(Bytes),
    /// Not read yet: the request brought its tokens in its header and query, which were checked.
    Unread(Unread),
}

/// The answer of a [`Resource`]: a status, a body with its content type, and the headers that say how to keep it.
///
/// ```
/// # use bails::Answer;
/// # use std::time::{Duration, UNIX_EPOCH};
/// let logo = Answer::bytes("image/png", vec![0x89, b'P', b'N', b'G'])
///     .etag("logo-3")
///     .last_modified(UNIX_EPOCH + Duration::from_secs(1_700_000_000))
///     .cache_control("public, max-age=3600");
/// ```
#[derive(Debug)]
pub struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: Content,
    etag: Option<String>,
    last_modified: Option<SystemTime>,
    cache_control: Option<HeaderValue>,
    /// What a builder method was given that cannot be a header's value; the answer is then an internal error.
    fault: Option<String>,
    asked: Asked,
}

/// The version of its content the URL of a resource's request names (#1576).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Asked {
    /// None.
    Any,
    /// One that is not the resource's now.
    Other,
    /// The one of this hash.
    Hash(ContentHash),
}

impl Answer {
    /// `bytes`, of `content_type`: `image/png`, `text/csv; charset=utf-8`.
    pub fn bytes(content_type: &str, bytes: impl Into<Bytes>) -> Self {
        Self::typed(content_type, Content::Bytes(bytes.into()))
    }

    /// The file at `path`, of `content_type`, read from disk in parts as the browser takes them (#470), never whole
    /// into memory, with its length in `Content-Length`. A file that cannot be opened when the answer goes is an error
    /// of kind [`Internal`](ErrorKind::Internal). The parts are read as the server polls the body, a few kilobytes at a
    /// time, on its thread.
    pub fn file(content_type: &str, path: impl Into<PathBuf>) -> Self {
        Self::typed(
            content_type,
            Content::File {
                path: path.into(),
                temporary: false,
            },
        )
    }

    /// The temporary file at `path`, sent as [`file`](Self::file) sends one, and deleted once the answer is done with
    /// it (#470): sent, cut short, not sent as the browser's copy is current, or failed. As Wicket's `DownloadLink`
    /// with `setDeleteAfterDownload(true)`, for a report written to a file when the user asks for it.
    pub fn temporary_file(content_type: &str, path: impl Into<PathBuf>) -> Self {
        Self::typed(
            content_type,
            Content::File {
                path: path.into(),
                temporary: true,
            },
        )
    }

    /// The parts `stream` gives, of `content_type`, sent as they come (#470), with no `Content-Length`: a body the
    /// resource writes as it goes, such as rows read from a database, never whole in memory. The error of a part ends
    /// the body there, logged, and the browser gets what came before it: send what can fail before the answer.
    pub fn stream<S, E>(content_type: &str, stream: S) -> Self
    where
        S: Stream<Item = std::result::Result<Bytes, E>> + Send + 'static,
        E: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        let stream: AnswerStream = Box::pin(stream.map(|part| part.map_err(Into::into)));
        Self::typed(content_type, Content::Stream(stream))
    }

    fn typed(content_type: &str, body: Content) -> Self {
        let mut answer = Self::with_body(StatusCode::OK, body);
        answer.set(CONTENT_TYPE, "content type", content_type);
        answer
    }

    /// Plain text, `text/plain; charset=utf-8`.
    pub fn text(text: impl Into<String>) -> Self {
        Self::bytes("text/plain; charset=utf-8", text.into())
    }

    /// `value` as JSON, `application/json`. An error of kind [`Internal`](ErrorKind::Internal) when `serde` cannot
    /// write it, as a map whose keys are not text.
    pub fn json<T: Serialize + ?Sized>(value: &T) -> Result<Self> {
        let json =
            serde_json::to_vec(value).map_err(|error| Error::internal("cannot write the answer as JSON", error))?;
        Ok(Self::bytes("application/json", json))
    }

    /// No content: `204`, for a request that changed something and has nothing to say.
    pub fn no_content() -> Self {
        Self::with_body(StatusCode::NO_CONTENT, Content::Bytes(Bytes::new()))
    }

    /// Sends the browser to `url` with a `303 See Other`, as after a form's `POST`: a page of the application's, or
    /// another site's, written whole, `https://other.example/`, of an origin the application allows with
    /// [`AppBuilder::redirect_origins`](crate::AppBuilder::redirect_origins) (#374), which then gets no `Referer`
    /// (#372) and the URL as it was parsed. An error of kind [`Internal`](ErrorKind::Internal) when the answer is made,
    /// for a URL a browser takes for another host's without naming a scheme, `//other.example/` or `/\other.example/`
    /// (#339), for one of what is not a page, `javascript:` or `data:` (#372), and for another site's of an origin the
    /// application does not allow (#374).
    ///
    /// The same holds for any answer of a status `3xx` with a `Location`, whichever way it was set, with
    /// [`header`](Self::header) or [`with_status`](Self::with_status): its `Location` is checked when the answer is
    /// made, so Bails never sends the browser to an origin the application did not list.
    pub fn redirect(url: &str) -> Self {
        let mut answer = Self::with_body(StatusCode::SEE_OTHER, Content::Bytes(Bytes::new()));
        answer.set(LOCATION, "redirect URL", url);
        answer
    }

    /// The same answer with `status` in place of its own.
    pub fn with_status(mut self, status: StatusCode) -> Self {
        self.status = status;
        self
    }

    /// The same answer, saved by the browser as a file named `file_name` instead of shown: `Content-Disposition:
    /// attachment`. A name of any language is kept (`filename*`), with a plain ASCII one for old browsers.
    ///
    /// The name may come from the user, so it is made safe to save first (#179): `/`, `\\` and the characters Windows
    /// refuses, `<>:|?*`, become `_`; control characters, the invisible ones that turn text around, and quotes are
    /// dropped; dots and spaces at its start and its end too, so it names no hidden file and no folder above; and it is
    /// cut at 200 bytes, keeping its extension. A name left empty becomes `download`.
    pub fn download(mut self, file_name: &str) -> Self {
        let value = content_disposition(file_name);
        self.headers.insert(
            CONTENT_DISPOSITION,
            HeaderValue::from_str(&value).expect("a content disposition is written in ASCII"),
        );
        self
    }

    /// The same answer with the header `name` set to `value`, in place of the value it had. A security header it
    /// sets wins over the application's default ([`headers`](crate::headers)).
    pub fn header(mut self, name: HeaderName, value: HeaderValue) -> Self {
        self.headers.insert(name, value);
        self
    }

    /// The same answer, with `tag` naming its version: a hash of its content, or a version number. A conditional
    /// `GET` whose `If-None-Match` names it is answered with `304 Not Modified`. Written as a strong entity tag, in
    /// quotes; it holds no quotes, spaces or control characters.
    pub fn etag(mut self, tag: impl Into<String>) -> Self {
        let tag = tag.into();
        if tag.bytes().all(|byte| byte == 0x21 || (0x23..=0x7e).contains(&byte)) {
            self.etag = Some(format!("\"{tag}\""));
        } else {
            self.fault = Some(format!("`{tag}` cannot be an entity tag"));
        }
        self
    }

    /// The same answer, last changed at `time`. A conditional `GET` whose `If-Modified-Since` is that time or later,
    /// and that has no `If-None-Match`, is answered with `304 Not Modified`. HTTP keeps whole seconds.
    pub fn last_modified(mut self, time: SystemTime) -> Self {
        self.last_modified = Some(time);
        self
    }

    /// The same answer with `Cache-Control: value`, such as `public, max-age=3600`, in place of the default the
    /// [module](self) describes.
    pub fn cache_control(mut self, value: &str) -> Self {
        match HeaderValue::from_str(value) {
            Ok(value) => self.cache_control = Some(value),
            Err(_) => self.fault = Some(format!("`{value}` cannot be a Cache-Control header")),
        }
        self
    }

    /// The same answer, kept by browsers and proxies for a year without asking again: for a URL that changes with
    /// the content, such as one with a hash of it, as the JavaScript client's.
    pub fn cache_forever(mut self) -> Self {
        self.cache_control = Some(HeaderValue::from_static(CACHE_FOREVER));
        self
    }

    fn with_body(status: StatusCode, body: Content) -> Self {
        Self {
            status,
            headers: HeaderMap::new(),
            body,
            etag: None,
            last_modified: None,
            cache_control: None,
            fault: None,
            asked: Asked::Any,
        }
    }

    /// The same answer, to a request whose URL names the version `asked` of its content (#1576).
    pub(crate) fn asked(mut self, asked: Asked) -> Self {
        self.asked = asked;
        self
    }

    /// Keeps the answer for a year when `body` is the version its URL names, and not for a time the resource chose when
    /// it is another (#1576).
    fn keep_version(&mut self, body: &Opened) {
        let is_asked = match self.asked {
            Asked::Any => return,
            Asked::Other => false,
            Asked::Hash(asked) => self.status == StatusCode::OK && body.content_hash() == Some(asked),
        };
        // The resource may have set the header itself.
        let given = self.cache_control.take().or_else(|| self.headers.remove(CACHE_CONTROL));
        let says = |wanted: &str| {
            let given = given.as_ref().and_then(|value| value.to_str().ok()).unwrap_or_default();
            given.split(',').any(|part| {
                let name = part.split('=').next().unwrap_or_default();
                name.trim().eq_ignore_ascii_case(wanted)
            })
        };
        self.cache_control = if says("no-store") || says("no-cache") {
            given
        } else if !is_asked {
            None
        } else if says("private") {
            Some(HeaderValue::from_static(CACHE_FOREVER_PRIVATE))
        } else {
            Some(HeaderValue::from_static(CACHE_FOREVER))
        };
        if let Asked::Hash(hash) = self.asked
            && is_asked
            && self.etag.is_none()
        {
            self.etag = Some(format!("\"{hash}\""));
        }
    }

    /// Sets the header `name` to `value`, or notes that `value` cannot be one, as the `what` it is.
    fn set(&mut self, name: HeaderName, what: &str, value: &str) {
        match HeaderValue::from_str(value) {
            Ok(value) => {
                self.headers.insert(name, value);
            }
            Err(_) => self.fault = Some(format!("`{value}` cannot be a {what}")),
        }
    }

    /// The response to the request of `parts`: `304 Not Modified`, without the body, when it is a conditional `GET`
    /// that names this version. An error of kind [`Internal`](ErrorKind::Internal) when a builder method was given what
    /// cannot be a header's value, and when the answer is a redirect, a `3xx` with a `Location`, that `sites` does not
    /// let go (#374): see [`Sites::fit`]. Another site's `Location` goes as it was parsed, with
    /// `Referrer-Policy: no-referrer` (#372).
    pub(crate) fn into_response(mut self, parts: &Parts, sites: &Sites) -> Result<Response<Body>> {
        if let Some(fault) = self.fault {
            return Err(Error::new(ErrorKind::Internal, fault));
        }
        // Opened first, so a temporary file goes with the body whatever is answered.
        let body = std::mem::replace(&mut self.body, Content::Bytes(Bytes::new())).open()?;
        self.keep_version(&body);
        let mut headers = self.headers;
        if self.status.is_redirection() {
            redirect_to_sites(&mut headers, sites)?;
        }
        if let Some(etag) = &self.etag {
            headers.insert(ETAG, HeaderValue::from_str(etag).expect("an entity tag was checked"));
        }
        if let Some(time) = self.last_modified {
            let date = httpdate::fmt_http_date(time);
            headers.insert(LAST_MODIFIED, HeaderValue::from_str(&date).expect("a date is ASCII"));
        }
        let validated = self.etag.is_some() || self.last_modified.is_some();
        let cache = self
            .cache_control
            .unwrap_or_else(|| HeaderValue::from_static(if validated { "private, no-cache" } else { "no-store" }));
        headers.insert(CACHE_CONTROL, cache);

        let reads = parts.method == Method::GET || parts.method == Method::HEAD;
        let not_modified = reads
            && self.status == StatusCode::OK
            && is_not_modified(&parts.headers, self.etag.as_deref(), self.last_modified);
        let (status, body) = if not_modified {
            headers.remove(CONTENT_DISPOSITION);
            (StatusCode::NOT_MODIFIED, Body::empty())
        } else {
            let part = match body.ranged_length() {
                Some(length)
                    if reads
                        && self.status == StatusCode::OK
                        && !headers.contains_key(ACCEPT_RANGES)
                        && !headers.contains_key(CONTENT_RANGE) =>
                {
                    headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                    let asked = parts.method == Method::GET
                        && is_same_version(&parts.headers, self.etag.as_deref(), self.last_modified);
                    let part = if asked {
                        part_of(&parts.headers, length)
                    } else {
                        Part::Whole
                    };
                    match &part {
                        Part::Whole => {}
                        Part::Of(range) => {
                            let value = format!("bytes {}-{}/{length}", range.start, range.end - 1);
                            headers.insert(CONTENT_RANGE, ascii(&value));
                        }
                        Part::Outside => {
                            headers.insert(CONTENT_RANGE, ascii(&format!("bytes */{length}")));
                        }
                    }
                    part
                }
                _ => Part::Whole,
            };
            match part {
                Part::Whole => {
                    if let Some(length) = body.file_length() {
                        headers.insert(CONTENT_LENGTH, HeaderValue::from(length));
                    }
                    (self.status, body.whole())
                }
                Part::Of(range) => {
                    headers.insert(CONTENT_LENGTH, HeaderValue::from(range.end - range.start));
                    (StatusCode::PARTIAL_CONTENT, body.part(range)?)
                }
                Part::Outside => {
                    headers.remove(CONTENT_DISPOSITION);
                    headers.remove(CONTENT_TYPE);
                    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
                    (StatusCode::RANGE_NOT_SATISFIABLE, Body::empty())
                }
            }
        };
        let mut response = Response::new(body);
        *response.status_mut() = status;
        *response.headers_mut() = headers;
        Ok(response)
    }
}

/// The body of an [`Answer`]: in memory, a file on disk, or a stream (#470).
enum Content {
    Bytes(Bytes),
    File { path: PathBuf, temporary: bool },
    Stream(AnswerStream),
}

impl Content {
    /// The body ready to send, its file open: an error of kind [`Internal`](ErrorKind::Internal) for a file that cannot
    /// be opened, deleted then when it is a temporary one.
    fn open(self) -> Result<Opened> {
        match self {
            Self::Bytes(bytes) => Ok(Opened::Bytes(bytes)),
            Self::Stream(stream) => Ok(Opened::Stream(stream)),
            Self::File { path, temporary } => {
                let opened = File::open(&path).and_then(|file| Ok((file.metadata()?, file)));
                match opened {
                    Ok((found, file)) => Ok(Opened::File {
                        stamp: Stamp::of(&found),
                        path: path.clone(),
                        body: FileBody::new(file, path, found.len(), temporary),
                        length: found.len(),
                        temporary,
                    }),
                    Err(error) => {
                        if temporary {
                            let _ = std::fs::remove_file(&path);
                        }
                        Err(Error::internal(
                            format!("cannot open the file `{}` to answer", path.display()),
                            error,
                        ))
                    }
                }
            }
        }
    }
}

/// The body of an [`Answer`] about to go.
enum Opened {
    Bytes(Bytes),
    File {
        body: FileBody,
        path: PathBuf,
        /// What the file opened was.
        stamp: Stamp,
        length: u64,
        temporary: bool,
    },
    Stream(AnswerStream),
}

impl Opened {
    /// The hash of its bytes, when they are kept to be compared (#1576); `None` for a file replaced since it was opened.
    fn content_hash(&self) -> Option<ContentHash> {
        match self {
            Self::Bytes(bytes) => Some(ContentHash::of(bytes)),
            Self::File {
                path,
                stamp,
                temporary: false,
                ..
            } => ContentHash::of_file_at(path, stamp).ok().flatten(),
            Self::File { .. } | Self::Stream(_) => None,
        }
    }

    /// Its length when a request may ask for a part of it (#1123).
    fn ranged_length(&self) -> Option<u64> {
        match self {
            Self::Bytes(bytes) => Some(bytes.len() as u64),
            Self::File { length, temporary, .. } => (!temporary).then_some(*length),
            Self::Stream(_) => None,
        }
    }

    /// The length of a file.
    fn file_length(&self) -> Option<u64> {
        match self {
            Self::File { length, .. } => Some(*length),
            _ => None,
        }
    }

    fn whole(self) -> Body {
        match self {
            Self::Bytes(bytes) => Body::from(bytes),
            Self::File { body, .. } => Body::stream(body),
            Self::Stream(stream) => Body::stream(StreamBody::new(stream)),
        }
    }

    /// The bytes of `range`, which lies inside its length.
    fn part(self, range: Range<u64>) -> Result<Body> {
        match self {
            Self::Bytes(bytes) => {
                let place = |at: u64| usize::try_from(at).expect("a place in memory");
                Ok(Body::from(bytes.slice(place(range.start)..place(range.end))))
            }
            Self::File { body, .. } => body
                .part(range)
                .map(Body::stream)
                .map_err(|error| Error::internal("cannot read a part of the file to answer", error)),
            Self::Stream(_) => unreachable!("a stream has no parts"),
        }
    }
}

/// What a request asks of an answer's bytes (#1123).
#[derive(Debug, PartialEq, Eq)]
enum Part {
    Whole,
    Of(Range<u64>),
    /// A range that starts past the end.
    Outside,
}

/// The part the request's `Range` asks of `length` bytes: the whole for none, a malformed one, another unit and several
/// ranges, as HTTP lets a server do.
fn part_of(request: &HeaderMap, length: u64) -> Part {
    let mut values = request.get_all(RANGE).iter();
    let (Some(value), None) = (values.next(), values.next()) else {
        return Part::Whole;
    };
    let Some((first, last)) = value
        .to_str()
        .ok()
        .and_then(|value| value.split_once('='))
        .filter(|(unit, _)| unit.trim().eq_ignore_ascii_case("bytes"))
        .and_then(|(_, range)| range.trim().split_once('-'))
    else {
        return Part::Whole;
    };
    let number = |text: &str| {
        text.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| text.parse::<u64>().ok())
            .flatten()
    };
    let range = match (number(first), number(last)) {
        (Some(first), Some(last)) if first <= last => first..last.saturating_add(1).min(length),
        (Some(first), None) if last.is_empty() => first..length,
        (None, Some(count)) if first.is_empty() => length.saturating_sub(count)..length,
        _ => return Part::Whole,
    };
    if length == 0 {
        Part::Whole
    } else if range.start >= range.end {
        Part::Outside
    } else {
        Part::Of(range)
    }
}

/// Whether the request's `If-Range`, if any, names the version of `etag` and `last_modified`: compared strongly, the
/// date as it was written.
fn is_same_version(request: &HeaderMap, etag: Option<&str>, last_modified: Option<SystemTime>) -> bool {
    let Some(value) = request.get(IF_RANGE) else {
        return true;
    };
    let Ok(value) = value.to_str() else {
        return false;
    };
    etag == Some(value) || last_modified.is_some_and(|time| httpdate::fmt_http_date(time) == value)
}

/// `value`, ASCII written by Bails, as a header's.
fn ascii(value: &str) -> HeaderValue {
    HeaderValue::from_str(value).expect("the value is ASCII")
}

impl fmt::Debug for Content {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bytes(bytes) => f.debug_tuple("Bytes").field(bytes).finish(),
            Self::File { path, temporary } => f
                .debug_struct("File")
                .field("path", path)
                .field("temporary", temporary)
                .finish(),
            Self::Stream(_) => f.write_str("Stream"),
        }
    }
}

/// Checks the `Location` of a redirect's `headers`, if it has one, against `sites` (#374), whichever way the answer set
/// it, and writes it as it was parsed; another site's gets `Referrer-Policy: no-referrer` (#372), whatever the answer
/// set. An error of kind [`Internal`](ErrorKind::Internal) for one `sites` does not let go, and for one that is not
/// text.
fn redirect_to_sites(headers: &mut HeaderMap, sites: &Sites) -> Result<()> {
    let Some(location) = headers.get(LOCATION) else {
        return Ok(());
    };
    let Ok(url) = location.to_str() else {
        return Err(Error::new(
            ErrorKind::Internal,
            "cannot redirect to a `Location` that is not text",
        ));
    };
    let sent = sites.fit(url)?;
    if sent != url {
        let value = HeaderValue::from_str(&sent)
            .map_err(|error| Error::internal(format!("cannot redirect to `{}`", sent.escape_debug()), error))?;
        headers.insert(LOCATION, value);
    }
    if crate::app::sites::is_absolute(&sent) {
        headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    }
    Ok(())
}

/// Whether the browser's copy, which the request's conditional headers describe, is the version of `etag` and
/// `last_modified`. `If-None-Match` decides when the request has it; `If-Modified-Since` only when it has not.
fn is_not_modified(request: &HeaderMap, etag: Option<&str>, last_modified: Option<SystemTime>) -> bool {
    if request.contains_key(IF_NONE_MATCH) {
        return etag.is_some_and(|etag| is_fresh(request, etag));
    }
    let since = request
        .get(IF_MODIFIED_SINCE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| httpdate::parse_http_date(value).ok());
    match (since, last_modified) {
        (Some(since), Some(modified)) => whole_seconds(modified) <= whole_seconds(since),
        _ => false,
    }
}

/// Whether the request's `If-None-Match` names `etag`, so the browser's copy is the current one. It compares weakly,
/// as `If-None-Match` does: `W/"a"` names `"a"`.
pub(crate) fn is_fresh(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get_all(IF_NONE_MATCH)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .any(|tag| tag == "*" || tag.strip_prefix("W/").unwrap_or(tag) == etag)
}

/// The seconds since 1970 of `time`, as an HTTP date keeps it; 0 before.
fn whole_seconds(time: SystemTime) -> u64 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

/// `Content-Disposition: attachment` with `file_name`: a plain ASCII `filename`, and, when it is not the same, the
/// whole name in UTF-8 as `filename*`. Neither has a path separator in it.
fn content_disposition(file_name: &str) -> String {
    let name = safe_file_name(file_name);
    let ascii: String = name
        .chars()
        .map(|c| {
            if c == ' ' || (c.is_ascii_graphic() && c != '"') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut value = format!("attachment; filename=\"{ascii}\"");
    if ascii != name {
        value.push_str("; filename*=UTF-8''");
        value.extend(utf8_percent_encode(&name, ATTR_CHAR));
    }
    value
}

/// The longest name a file is saved with, in bytes (#179): file systems take 255, and a browser adds ` (1)` to a name
/// it saved before.
const FILE_NAME_LIMIT: usize = 200;

/// The longest extension kept whole when a name is cut, with its dot.
const EXTENSION_LIMIT: usize = 16;

/// `name`, safe to save as a file's name (#179): see [`Answer::download`].
fn safe_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| !c.is_control() && !is_invisible(*c) && !matches!(c, '"' | '\'' | '`'))
        .map(|c| {
            if matches!(c, '/' | '\\' | '<' | '>' | ':' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = trim_name(&cleaned);
    let name = if trimmed.len() <= FILE_NAME_LIMIT {
        trimmed.to_owned()
    } else {
        let extension = trimmed
            .rfind('.')
            .map(|dot| &trimmed[dot..])
            .filter(|extension| extension.len() <= EXTENSION_LIMIT && !extension.contains(' '))
            .unwrap_or_default();
        let stem = &trimmed[..trimmed.len() - extension.len()];
        let mut cut = FILE_NAME_LIMIT - extension.len();
        while !stem.is_char_boundary(cut) {
            cut -= 1;
        }
        let stem = trim_name(&stem[..cut]);
        format!("{stem}{extension}")
    };
    if trim_name(&name).is_empty() {
        "download".to_owned()
    } else {
        name
    }
}

/// `name` without the dots and the spaces at its start and its end.
fn trim_name(name: &str) -> &str {
    name.trim_matches(|c: char| c == '.' || c.is_whitespace())
}

/// Whether `c` is one of the invisible characters that turn text around or hide in it, as a name `invoice\u{202E}fdp.exe`
/// that shows as `invoiceexe.pdf`.
fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}'
    )
}

#[cfg(test)]
mod tests {
    use http::Request;

    use super::*;
    use crate::app::sites::{self, NONE};

    fn get(headers: &[(&str, &str)]) -> Parts {
        let mut request = Request::get("/logo");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        request.body(()).unwrap().into_parts().0
    }

    #[test]
    fn a_file_name_is_kept_whole_with_a_plain_one_for_old_browsers() {
        assert_eq!(
            content_disposition("sales 2026.csv"),
            "attachment; filename=\"sales 2026.csv\""
        );
        assert_eq!(
            content_disposition("Año \"2026\".csv"),
            "attachment; filename=\"A_o 2026.csv\"; filename*=UTF-8''A%C3%B1o%202026.csv"
        );
        assert_eq!(
            content_disposition("../etc/passwd"),
            "attachment; filename=\"_etc_passwd\""
        );
    }

    #[test]
    fn a_hostile_file_name_is_made_safe_to_save() {
        for (hostile, safe) in [
            ("../../.ssh/authorized_keys", "_.._.ssh_authorized_keys"),
            ("..\\..\\Windows\\win.ini", "_.._Windows_win.ini"),
            ("C:\\boot.ini", "C__boot.ini"),
            ("/etc/passwd", "_etc_passwd"),
            (".bashrc", "bashrc"),
            ("report.csv.", "report.csv"),
            ("  report.csv  ", "report.csv"),
            ("a<b>c:d|e?f*g.txt", "a_b_c_d_e_f_g.txt"),
            ("line\r\nSet-Cookie: x=1.csv", "lineSet-Cookie_ x=1.csv"),
            ("tab\there\0.csv", "tabhere.csv"),
            ("\"quoted\" 'name'.csv", "quoted name.csv"),
            ("invoice\u{202E}fdp.exe", "invoicefdp.exe"),
            ("zero\u{200B}width\u{FEFF}.csv", "zerowidth.csv"),
            ("", "download"),
            ("...", "download"),
            ("\u{202E}\u{202E}", "download"),
            ("\"\"", "download"),
            ("Año 2026 — résumé.csv", "Año 2026 — résumé.csv"),
        ] {
            assert_eq!(safe_file_name(hostile), safe, "{hostile:?}");
        }
    }

    #[test]
    fn a_long_file_name_is_cut_keeping_its_extension() {
        let long = format!("{}.csv", "a".repeat(300));
        let cut = safe_file_name(&long);
        assert_eq!(cut.len(), FILE_NAME_LIMIT);
        assert!(cut.ends_with("a.csv"), "{cut}");

        // On a character's boundary: `ñ` takes two bytes.
        let cut = safe_file_name(&format!("{}.pdf", "ñ".repeat(150)));
        assert!(cut.len() <= FILE_NAME_LIMIT && cut.ends_with("ñ.pdf"), "{cut}");

        // An extension too long to be one is cut as the rest is.
        let cut = safe_file_name(&format!("{}.{}", "a".repeat(190), "b".repeat(40)));
        assert_eq!(cut.len(), FILE_NAME_LIMIT);
        assert!(cut.ends_with('b'));

        // What a cut leaves at the end is trimmed as the name's end is.
        let cut = safe_file_name(&format!("{}{}.csv", "a".repeat(195), " .".repeat(20)));
        assert_eq!(cut, format!("{}.csv", "a".repeat(195)));

        let header = content_disposition(&"é".repeat(500));
        assert!(header.len() < 2_000, "{}", header.len());
    }

    #[test]
    fn a_range_is_one_part_inside_the_length() {
        let part = |value: &str, length: u64| part_of(&get(&[("range", value)]).headers, length);

        assert_eq!(part("bytes=0-0", 10), Part::Of(0..1));
        assert_eq!(part("bytes=2-5", 10), Part::Of(2..6));
        assert_eq!(part("Bytes=4-", 10), Part::Of(4..10));
        assert_eq!(part("bytes=8-99", 10), Part::Of(8..10));
        assert_eq!(part("bytes=8-18446744073709551615", 10), Part::Of(8..10));
        assert_eq!(part("bytes=-3", 10), Part::Of(7..10));
        assert_eq!(part("bytes=-99", 10), Part::Of(0..10));
        for outside in ["bytes=10-", "bytes=10-12", "bytes=-0"] {
            assert_eq!(part(outside, 10), Part::Outside, "{outside}");
        }
        for whole in [
            "bytes=5-2",
            "bytes=-",
            "bytes=",
            "bytes",
            "bytes=a-b",
            "bytes=+1-2",
            "bytes=0-1,4-5",
            "rows=0-1",
            "bytes=99999999999999999999-",
        ] {
            assert_eq!(part(whole, 10), Part::Whole, "{whole}");
        }
        assert_eq!(part("bytes=0-", 0), Part::Whole);
        assert_eq!(part_of(&HeaderMap::new(), 10), Part::Whole);
        let twice = get(&[("range", "bytes=0-1"), ("range", "bytes=2-3")]);
        assert_eq!(part_of(&twice.headers, 10), Part::Whole);
    }

    #[test]
    fn if_range_names_the_version_strongly() {
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let date = httpdate::fmt_http_date(time);
        let same = |value: &str| is_same_version(&get(&[("if-range", value)]).headers, Some("\"v1\""), Some(time));

        assert!(same("\"v1\""));
        assert!(same(&date));
        assert!(!same("W/\"v1\""));
        assert!(!same("\"v2\""));
        assert!(!same(&httpdate::fmt_http_date(time + Duration::from_secs(1))));
        assert!(is_same_version(&HeaderMap::new(), None, None));
    }

    #[test]
    fn if_none_match_is_read_as_a_list_of_tags() {
        let fresh = |value: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(IF_NONE_MATCH, HeaderValue::from_str(value).unwrap());
            is_fresh(&headers, "\"abc\"")
        };

        assert!(fresh("\"abc\""));
        assert!(fresh("\"x\", W/\"abc\""));
        assert!(fresh("*"));
        assert!(!fresh("\"abd\""));
        assert!(!is_fresh(&HeaderMap::new(), "\"abc\""));
    }

    #[test]
    fn if_none_match_decides_before_if_modified_since() {
        let time = SystemTime::UNIX_EPOCH + Duration::from_millis(1_700_000_000_500);
        let date = httpdate::fmt_http_date(time);
        let earlier = httpdate::fmt_http_date(time - Duration::from_secs(1));
        let modified = |headers: &[(&str, &str)]| is_not_modified(&get(headers).headers, Some("\"v1\""), Some(time));

        assert!(modified(&[("if-modified-since", &date)]), "the same second");
        assert!(!modified(&[("if-modified-since", &earlier)]));
        assert!(!modified(&[("if-modified-since", "yesterday")]));
        assert!(!modified(&[("if-none-match", "\"v0\""), ("if-modified-since", &date)]));
        assert!(modified(&[
            ("if-none-match", "\"v1\""),
            ("if-modified-since", &earlier)
        ]));
        assert!(!modified(&[]));
        assert!(!is_not_modified(&get(&[("if-none-match", "*")]).headers, None, None));
    }

    #[test]
    fn an_answer_is_kept_as_its_validators_say() {
        let headers = |answer: Answer| answer.into_response(&get(&[]), &NONE).unwrap().headers().clone();

        let plain = headers(Answer::text("hi"));
        assert_eq!(plain[CACHE_CONTROL], "no-store");
        assert_eq!(plain[CONTENT_TYPE], "text/plain; charset=utf-8");

        let tagged = headers(Answer::text("hi").etag("v1"));
        assert_eq!(tagged[CACHE_CONTROL], "private, no-cache");
        assert_eq!(tagged[ETAG], "\"v1\"");

        let dated = headers(Answer::text("hi").last_modified(SystemTime::UNIX_EPOCH));
        assert_eq!(dated[LAST_MODIFIED], "Thu, 01 Jan 1970 00:00:00 GMT");

        assert_eq!(
            headers(Answer::text("hi").etag("v1").cache_forever())[CACHE_CONTROL],
            CACHE_FOREVER
        );
    }

    fn sites(origins: &[&str]) -> Sites {
        let origins = origins.iter().map(|text| sites::origin(text).unwrap()).collect();
        Sites::new(origins, crate::Mode::Production)
    }

    #[test]
    fn a_redirect_to_an_allowed_site_goes_as_it_was_parsed_and_sends_it_no_referer() {
        let sites = sites(&["https://other.example"]);
        let away = Answer::redirect("HTTPS://Other.Example:443/a b")
            .into_response(&get(&[]), &sites)
            .unwrap();
        assert_eq!(away.status(), StatusCode::SEE_OTHER);
        assert_eq!(away.headers()[LOCATION], "https://other.example/a%20b");
        assert_eq!(away.headers()[REFERRER_POLICY], "no-referrer");

        let own = Answer::redirect("/orders").into_response(&get(&[]), &sites).unwrap();
        assert_eq!(own.headers()[LOCATION], "/orders");
        assert!(own.headers().get(REFERRER_POLICY).is_none());

        // Whichever way the `Location` was set, and whatever policy the answer set (#374).
        let allowed = HeaderValue::from_static("https://other.example/b");
        for answer in [
            Answer::redirect("/orders").header(LOCATION, allowed.clone()),
            Answer::text("")
                .with_status(StatusCode::FOUND)
                .header(LOCATION, allowed.clone()),
            Answer::redirect("https://other.example/b").header(REFERRER_POLICY, HeaderValue::from_static("unsafe-url")),
        ] {
            let response = answer.into_response(&get(&[]), &sites).unwrap();
            assert_eq!(response.headers()[LOCATION], "https://other.example/b");
            assert_eq!(response.headers()[REFERRER_POLICY], "no-referrer");
        }
    }

    #[test]
    fn a_redirect_to_an_origin_not_allowed_is_an_internal_error_whichever_way_it_was_set() {
        let sites = sites(&["https://other.example"]);
        let evil = HeaderValue::from_static("https://evil.example/a?key=secret");
        for (answer, sites) in [
            (Answer::redirect("https://evil.example/a?key=secret"), &sites),
            (Answer::redirect("https://other.example/a"), &NONE),
            (Answer::redirect("/orders").header(LOCATION, evil.clone()), &sites),
            (
                Answer::text("")
                    .with_status(StatusCode::FOUND)
                    .header(LOCATION, evil.clone()),
                &sites,
            ),
            (
                Answer::text("")
                    .with_status(StatusCode::TEMPORARY_REDIRECT)
                    .header(LOCATION, HeaderValue::from_static("//evil.example/")),
                &sites,
            ),
            (
                Answer::text("")
                    .with_status(StatusCode::MOVED_PERMANENTLY)
                    .header(LOCATION, HeaderValue::from_static("javascript:alert(1)")),
                &sites,
            ),
            (
                Answer::redirect("/orders").header(LOCATION, HeaderValue::from_bytes(b"/caf\xe9").unwrap()),
                &sites,
            ),
        ] {
            let error = answer.into_response(&get(&[]), sites).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Internal, "{error}");
            assert!(!error.to_string().contains("secret"), "{error}");
        }

        // A `Location` that is not a redirect's, as a `201 Created`'s, sends the browser nowhere.
        let created = Answer::text("")
            .with_status(StatusCode::CREATED)
            .header(LOCATION, evil)
            .into_response(&get(&[]), &sites)
            .unwrap();
        assert_eq!(created.headers()[LOCATION], "https://evil.example/a?key=secret");
    }

    #[test]
    fn what_cannot_be_a_header_is_an_internal_error() {
        for answer in [
            Answer::text("hi").etag("a \"b\""),
            Answer::bytes("text/plain\n", "hi"),
            Answer::redirect("/a\nb"),
            Answer::redirect("//evil.example/"),
            Answer::redirect("/\\evil.example/"),
            Answer::redirect("javascript:alert(1)"),
            Answer::redirect("data:text/html,x"),
            Answer::text("hi").cache_control("max-age=1\r\n"),
        ] {
            let error = answer.into_response(&get(&[]), &NONE).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Internal, "{error}");
        }
    }

    /// A new file of `bytes` in the temporary directory, its name made of `name` and the process's id.
    fn written(name: &str, bytes: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("bails-answer-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    async fn body_of(response: Response<Body>) -> Vec<u8> {
        use http_body_util::BodyExt;
        response.into_body().collect().await.unwrap().to_bytes().to_vec()
    }

    #[tokio::test]
    async fn a_file_is_sent_with_its_length_and_kept() {
        let bytes: Vec<u8> = (0..200_000u32).map(|n| (n % 251) as u8).collect();
        let path = written("kept", &bytes);
        let response = Answer::file("application/octet-stream", &path)
            .into_response(&get(&[]), &NONE)
            .unwrap();
        assert_eq!(response.headers()[CONTENT_LENGTH], "200000");
        assert_eq!(body_of(response).await, bytes);
        assert!(path.exists());
        std::fs::remove_file(path).unwrap();
    }

    #[tokio::test]
    async fn a_temporary_file_is_deleted_once_sent_or_not_sent() {
        let path = written("sent", b"report");
        let response = Answer::temporary_file("text/plain", &path)
            .into_response(&get(&[]), &NONE)
            .unwrap();
        assert!(path.exists(), "while it goes");
        assert_eq!(body_of(response).await, b"report");
        assert!(!path.exists());

        let path = written("dropped", b"report");
        drop(
            Answer::temporary_file("text/plain", &path)
                .into_response(&get(&[]), &NONE)
                .unwrap(),
        );
        assert!(!path.exists(), "a browser that went away");

        let path = written("current", b"report");
        let response = Answer::temporary_file("text/plain", &path)
            .etag("r1")
            .into_response(&get(&[("if-none-match", "\"r1\"")]), &NONE)
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
        assert!(response.headers().get(CONTENT_LENGTH).is_none());
        drop(response);
        assert!(!path.exists(), "the browser's copy is current");
    }

    #[test]
    fn a_file_that_cannot_be_opened_is_an_error() {
        let missing = std::env::temp_dir().join(format!("bails-answer-{}-missing", std::process::id()));
        let error = Answer::file("text/plain", &missing)
            .into_response(&get(&[]), &NONE)
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Internal, "{error}");
    }

    #[tokio::test]
    async fn a_stream_is_sent_as_it_comes_and_ends_at_its_first_error() {
        let parts =
            futures_util::stream::iter(["a,b\n", "1,2\n"].map(|part| Ok::<_, std::io::Error>(Bytes::from(part))));
        let response = Answer::stream("text/csv", parts)
            .into_response(&get(&[]), &NONE)
            .unwrap();
        assert!(response.headers().get(CONTENT_LENGTH).is_none());
        assert_eq!(body_of(response).await, b"a,b\n1,2\n");

        let failing = futures_util::stream::iter([
            Ok(Bytes::from_static(b"a,b\n")),
            Err(std::io::Error::other("the database went away")),
            Ok(Bytes::from_static(b"never")),
        ]);
        let response = Answer::stream("text/csv", failing)
            .into_response(&get(&[]), &NONE)
            .unwrap();
        assert_eq!(body_of(response).await, b"a,b\n");
    }
}
