//! Bails: a server-side component framework for Rust, after the ideas of [Apache Wicket](https://wicket.apache.org).
//!
//! A page is a type: its state is a plain `serde` struct, kept between requests, and its components are built from
//! that state for each request, bound to a plain HTML template that [`template`] reads when the crate compiles. A
//! handler changes the state and names the components an Ajax answer re-renders:
//!
//! ```
//! use bails::{App, Component, ComponentExt, Handle, Label, Link, Page, PageContext, Result, template};
//! use serde::{Deserialize, Serialize};
//!
//! // <p>Clicked <span class="count" bails:id="count">0</span> times.</p>
//! // <a href="#" bails:id="increment">More</a>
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
//!         let count = Handle::new();
//!         Box::new(CounterView {
//!             count: Label::new(|counter: &Counter| counter.count).handle(count),
//!             increment: Link::new(move |counter: &mut Counter, cx| {
//!                 counter.count += 1;
//!                 cx.add(&count);
//!             }),
//!         })
//!     }
//! }
//!
//! let app = App::builder().mount::<CounterPage>("/").build();
//! ```
//!
//! The application is a `tower` service; `bails-axum` mounts it in Axum, and `bails-test` drives it in tests. The
//! [repository](https://github.com/reiern70/bails) has the examples, the guide for Wicket developers, the comparison
//! with other frameworks, the Ajax protocol and the benchmarks. Bails is young: 0.x versions may change interfaces in
//! a minor version, and the changelog says what changed.
//!
//! # Serving it without an adapter
//!
//! Any server that calls a `tower` service can serve the application; Hyper with `hyper-util` serves it without an
//! adapter crate (#678), as the example `examples/plain-hyper` does. Calling the application answers each request, and
//! these few things are the server's, which `bails-axum` does for Axum:
//!
//! - Give it the runtime's [timer](push::Timer) with [`App::set_timer`], and put the timer into each request's
//!   extensions: the heartbeats of the pages' connections (#13) and the idle timeout of request bodies (#178) need it.
//! - Run [`App::sweeping`] on a task of its own, when the application has session listeners (#181), and call
//!   [`App::stop`] once the server answers no more requests.
//! - Put the connection's peer into each request's extensions as an [`app::PeerAddress`]: an application in
//!   [development mode](Mode::Development) answers only near peers (#272).
//! - Run each request that may send an event, a `POST` or a `GET` with `e=` in its query, on a task of its own with an
//!   [`app::Detach`] in its extensions, and cancel the task when its answer is no longer awaited unless the application
//!   detached it (#176). Served without, an event ends with its connection.
//! - For [WebSockets](AppBuilder::websockets) (#14), a request to [`socket::SOCKET_PATH`] that the server can upgrade
//!   gets [`socket::Upgrades`] in its extensions. When the application answers it with `101 Switching Protocols`, the
//!   server takes the [`socket::Socket`] from its [`socket::Accepted`], completes the handshake with the application's
//!   headers on its answer, and passes the text frames both ways until either side closes, frames past
//!   [`Socket::max_frame`](socket::Socket::max_frame) refused. Without it, pages keep to server-sent events.
//!
//! The modules, each with the issues that made it:
//!
//! - [`component`]: the [`Component`] trait, the [`Markup`] it renders into and the [`RenderContext`] (#2, #3).
//! - [`markup`]: the [`Markup`] of templates, which the [`template`] macro writes at compile time (#2).
//! - [`components`]: the built-in components, [`Label`], [`Container`], [`Link`], [`PageLink`], [`ListView`], [`RepeatingView`]
//!   (#31), and [`ComponentExt`] for visibility, attribute behaviors (#3) and Ajax behaviors (#10).
//! - [`head`]: the scripts and style sheets components need in the page's `<head>`, which they ask the [`Head`] for
//!   (#60).
//! - [`html`]: the [`HtmlWriter`], which escapes by default, and [`TrustedHtml`] (#3).
//! - [`path`]: the [`ComponentPath`] that addresses a component, `form:name`, for callbacks, feedback and texts.
//! - [`model`]: the [`Model`] and [`Lens`] traits, the [`lens!`] macro and [`Keyed`] list items (#4).
//! - [`state`]: the [`StateStore`] trait and the [`StateKey`] (#5).
//! - [`page`]: the [`Page`] trait, and [`DataPage`] for pages with data loaded for each request and never stored, whose
//!   tree reads it with the state in [`Loaded`] (#5, #6, #29).
//! - [`data`]: the [`DataProvider`](data::DataProvider) of tables, which reads their rows a page at a time, sorted
//!   and filtered, for each request (#62, #32), and the [`CrudProvider`](data::CrudProvider) a screen also writes, at the
//!   version it read them at, which [`InRequest`](data::InRequest) finds in each request's extensions (#155).
//! - [`table`]: the [`DataTable`](table::DataTable), the rows of a provider rendered on the server a page at a time,
//!   with headers that sort them, a navigator and a filter row, by Ajax or without JavaScript (#32).
//! - [`event`]: an [`Event`] and the [`EventContext`] of its handler, which adds the components an Ajax answer updates
//!   (#6, #9, #10).
//! - [`announce`]: announcements between the components of a page, as Wicket's events: a component announces a
//!   payload of a type of the application's with [`EventContext::announce`], and those that listen for that type,
//!   with [`ComponentExt::on_announce`], hear it in the same request and update themselves (#185).
//! - [`lifecycle`]: the application's listeners of its requests, [`RequestListener`](lifecycle::RequestListener)s, which
//!   run as each request begins, is resolved, completes, fails and ends, and map its failures to answers of their own,
//!   and its [`UrlListener`](lifecycle::UrlListener)s, which map the URLs of its pages, as Wicket's
//!   `IRequestCycleListener`, `IExceptionMapper` and request mappers (#181).
//! - [`stats`]: the statistics of the application's requests on this server, as Wicket's request logger (#184).
//! - [`listener`]: the application's listeners of its Ajax answers, [`AjaxRequestListener`]s, which see and add to
//!   every answer that updates a page, as Wicket's `AjaxRequestTarget.IListener` (#152).
//! - [`form`]: forms, with Wicket's processing order (#9): a [`Form`], its fields bound through lenses ([`TextField`],
//!   [`TextArea`], [`PasswordField`], [`CheckBox`], [`DropDownChoice`], [`RadioChoice`], [`CheckBoxMultipleChoice`],
//!   [`ListChoice`], [`ListMultipleChoice`]), its [`Button`]s, conversion, validation, and the [`FeedbackPanel`] that
//!   shows the messages.
//! - [`session`]: what a user's visit keeps across its pages, of the application's [`SessionData`] type, and the
//!   [`SessionStore`]s it is kept in: [`MemorySessionStore`] and [`SealedSessionStore`]; login and logout (#28).
//! - [`client_info`]: what the browser tells of itself, its time zone, languages and screen, a
//!   [`ClientInfo`](client_info::ClientInfo) kept in the session once a page asks with
//!   [`ComponentExt::on_client_info`] (#186).
//! - [`current`]: the request being answered, read from code that is given no context, as Wicket's
//!   `RequestCycle.get()` and `Session.get()`: its language, its session, what it reached (#187).
//! - [`text`]: the application's [`Texts`], Fluent bundles read by a [`TextsBuilder`] and looked up by component path,
//!   in a [`Language`], by components and by the templates' `<bails:message>`s (#11).
//! - [`format`](mod@format): numbers, amounts and dates written in the request's locale, its language and region, by
//!   Fluent's `NUMBER` and `DATETIME` and by a [`Label`] of a [`format::Number`] or a [`format::Date`] (#244), as
//!   Wicket's converters per locale.
//! - [`app`]: the application, [`App`], as a `tower` service over the `http` crate's types: pages mounted at URLs,
//!   events by `POST`, post/redirect/get, Ajax answers that update single components (#10), expired pages and error
//!   pages (#6).
//! - [`resource`]: files, images, downloads and JSON at URLs of their own: a [`Resource`] mounted like a page, and the
//!   [`Answer`] it gives (#26).
//! - [`ajax`]: the [`AjaxResponse`], as `docs/ajax-protocol.md` describes it, and the URL of the JavaScript client,
//!   which the application serves (#10, #18).
//! - [`push`]: server push over server-sent events (#13): what is pushed, a [`Push`](push::Push), to whom, an
//!   [`Audience`](push::Audience), the [`Pusher`](push::Pusher) that sends it and the [`PushBus`](push::PushBus) that
//!   brings it to every server.
//! - [`socket`]: WebSockets (#14), the two-way connection over which a page gets its pushes and sends its events,
//!   for applications that take them: the [`Socket`](socket::Socket) a server's adapter upgrades a request to.
//! - [`asset`](mod@asset): the scripts, style sheets and images of Bails and of the crates built on it, served under
//!   `/_bails/` at URLs with a hash of their content, kept by browsers for a year (#61).
//! - [`cookie`]: the [`Cookie`](cookie::Cookie)s an event's handler, a page and a resource set on their answers, safe
//!   by default, and those the request brings (#239).
//! - [`headers`]: the [`SecurityHeaders`] every answer carries, `X-Content-Type-Options`, `Referrer-Policy`, framing
//!   and the opener's policy by default, and HSTS when asked (#188); and the strict `Content-Security-Policy` of the
//!   pages, with a nonce per answer, and the reports of what it refused (#183).
//! - [`https`]: the pages served over HTTPS only, and the proxies trusted to say a request came over it, as Wicket's
//!   `HttpsMapper` (#184).
//!
//! Bails never sends the browser to an origin the application did not list (#372, #374), except the HTTPS host it is
//! configured to move plain requests to ([`https`]): every redirect it answers with, a `303` or the `redirect` of an
//! Ajax answer or of a push, goes to a path of the application's, or to another site's URL of an origin
//! [`AppBuilder::redirect_origins`] lists, as it was parsed and without a `Referer`, whichever code wrote it: a page,
//! an event's handler, a request listener, the fallback, a resource's [`Answer`], an Ajax listener or a push. Any other
//! is an error, and the browser goes nowhere. See [another site](lifecycle#another-site).
//!
//! The issues are those of the [repository](https://github.com/reiern70/bails/issues).

pub mod access;
pub mod ajax;
pub mod announce;
pub mod app;
pub mod asset;
pub mod behavior;
pub mod body;
mod border;
mod class_rules;
pub mod client_info;
mod clock;
mod code_urls;
pub mod component;
pub mod components;
pub mod compression;
pub mod configure;
mod content_hash;
pub mod cookie;
pub mod current;
pub mod data;
pub mod dom;
pub mod download;
pub mod error;
pub mod event;
#[cfg(test)]
mod fixtures;
pub mod folder;
pub mod form;
pub mod format;
pub mod given;
pub mod handle;
pub mod handler;
pub mod head;
pub mod headers;
pub mod hooks;
pub mod html;
mod html_attributes;
pub mod https;
#[doc(hidden)]
pub mod inspect;
pub mod lazy;
pub mod lifecycle;
mod links;
pub mod listener;
pub mod load;
pub mod markup;
pub mod model;
pub mod multipart;
mod origin;
pub mod page;
mod page_answer;
pub mod path;
pub mod popup;
pub mod push;
mod recording;
pub mod request_body;
mod reread;
pub mod resource;
pub mod session;
pub mod sign_in;
pub mod slowdown;
pub mod socket;
pub mod state;
pub mod stats;
pub mod style;
pub mod table;
mod tag_attributes;
pub mod text;
mod transformed;
mod url_of;
pub mod visit;

// The code the macros write names `::bails`, which inside this crate is the crate itself.
extern crate self as bails;

use std::future::Future;
use std::pin::Pin;

pub use ajax::AjaxResponse;
pub use announce::{AjaxAnswer, Announcement, Reach};
pub use app::{
    App, AppBuilder, DefaultErrorPages, Document, DuplicateTabs, ErrorPage, ErrorPages, ExpiredPages, PageHost,
    PageProvider, ProvidedPage, SessionEndGuard,
};
pub use bails_macros::{asset, lens, template};
pub use behavior::Behavior;
pub use body::Body;
pub use border::Border;
pub use class_rules::ClassRules;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub use clock::set_clock;
pub use component::{
    BorderTemplate, Child, Children, ChildrenOf, Component, EachChild, EventUrls, Markup, RenderContext, Template,
    Varied, WithChildren,
};
pub use components::{
    ComponentExt, Container, Decorated, Label, Link, ListView, PageLink, RepeatingView, TrustedLabel,
};
pub use compression::{Compression, Level as CompressionLevel};
pub use content_hash::ContentHash;
pub use download::{Download, DownloadFailure, DownloadMode, ResourceName};
pub use error::{Error, ErrorKind, Result};
pub use event::{Event, EventContext, KeyPress, PageReference, Params};
pub use form::{
    Button, Check, CheckBox, CheckBoxMultipleChoice, CheckGroup, CheckGroupSelector, DropDownChoice, EditableLabel,
    FeedbackPanel, FieldPanel, FileField, FilesField, Form, ListChoice, ListMultipleChoice, PasswordField, Radio,
    RadioChoice, RadioGroup, TextArea, TextField, UploadProgress, UploadedFile,
};
pub use given::Given;
pub use handle::{Handle, Named, NamedRef};
pub use head::{Head, HeadItem, HeadKind};
pub use headers::SecurityHeaders;
pub use html::{HtmlWriter, TrustedHtml};
pub use lazy::{AlwaysReady, ContentReady, LazyPanel, Spinner};
pub use listener::{AjaxAnswerContext, AjaxAttributesContext, AjaxRequestListener};
pub use model::{Binding, Computed, Constant, FnBinding, FnLens, Keyed, Lens, Model, Place, Whole, binding, keys};
pub use multipart::{Files, Multipart, MultipartLimits};
pub use page::{DataPage, InState, Loaded, Page, PageContext, StatelessEvents};
pub use path::{ComponentPath, PathError};
pub use request_body::{BodyStream, ResourceBody};
pub use resource::{Answer, Callers, Resource, ResourceContext};
pub use session::{
    Forgotten, MemorySessionStore, ReadSession, Replaced, SealedSessionStore, SessionData, SessionGuard, SessionKey,
    SessionRenewal, SessionStore, SignInStore, SignedIn, SpillLimits, TokenHash,
};
pub use state::{
    InstanceId, MemoryStore, RenderKey, SealedStore, SealingKey, SessionId, Spend, SpentId, SpentSet, StateKey,
    StateStore, StateToken, StoredState, TabId,
};
pub use style::{InvalidName, Style, Variation};
pub use text::{
    Arg, Args, AsyncTextSource, Language, SharedTexts, SourceText, Text, TextEntry, TextSource, Texts, TextsBuilder,
};
pub use transformed::Transformed;
pub use url_of::{SrcSet, UrlOf};
pub use visit::{AnswerVisit, Visit, Visited, visit_children};

/// A boxed future that can move between threads, as `tower` services and object-safe async traits need.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A boxed error that can move between threads.
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// How the application runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    /// For users: the `bails:` attributes are stripped from the output and error pages show no details.
    #[default]
    Production,
    /// For development and tests: the `bails:` attributes stay in the output, each component's element also gets a
    /// `bails:path` attribute with its [`ComponentPath`], which the tester (#8) finds components by, and a
    /// `bails:handle` one with the names of the [handles](Handle) it carries, if any (#1376), and error pages show
    /// details.
    ///
    /// So that those details never face the internet, the application answers only loopback, private and link-local
    /// peers (#272), read from the [`PeerAddress`](crate::app::PeerAddress) a server's adapter puts into each request,
    /// unless [`AppBuilder::development_from_anywhere`](crate::AppBuilder::development_from_anywhere) says otherwise.
    Development,
}
