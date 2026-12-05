//! Bails: a server-side component framework for Rust, after the ideas of [Apache Wicket](https://wicket.apache.org).
//!
//! The milestone 0.1 is being built: the shared interfaces are in place as signatures and documentation, and each
//! issue fills in the bodies it owns. Each item names its issue; what is still to come is `todo!()`.
//!
//! - [`component`]: the [`Component`] trait, the [`Markup`] it renders into and the [`RenderContext`] (#2, #3).
//! - [`markup`]: the [`Markup`] of templates, which the [`template`] macro writes at compile time (#2).
//! - [`components`]: the built-in components, [`Label`], [`Container`], [`Link`], [`ListView`], [`RepeatingView`]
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
//!   and filtered, for each request (#62, #32).
//! - [`table`]: the [`DataTable`](table::DataTable), the rows of a provider rendered on the server a page at a time,
//!   with headers that sort them, a navigator and a filter row, by Ajax or without JavaScript (#32).
//! - [`event`]: an [`Event`] and the [`EventContext`] of its handler, which adds the components an Ajax answer updates
//!   (#6, #9, #10).
//! - [`form`]: forms, with Wicket's processing order (#9): a [`Form`], its fields bound through lenses ([`TextField`],
//!   [`TextArea`], [`CheckBox`], [`DropDownChoice`]), its [`Button`]s, conversion, validation, and the
//!   [`FeedbackPanel`] that shows the messages.
//! - [`session`]: what a user's visit keeps across its pages, of the application's [`SessionData`] type, and the
//!   [`SessionStore`]s it is kept in: [`MemorySessionStore`] and [`SealedSessionStore`]; login and logout (#28).
//! - [`text`]: the application's [`Texts`], Fluent bundles read by a [`TextsBuilder`] and looked up by component path,
//!   in a [`Language`], by components and by the templates' `<bails:message>`s (#11).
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
//! - [`asset`]: the scripts, style sheets and images of Bails and of the crates built on it, served under `/_bails/`
//!   at URLs with a hash of their content, kept by browsers for a year (#61).
//!
//! The shared interfaces change only through a pull request of their own, merged before the lanes that need the
//! change go on (#19).

pub mod ajax;
pub mod app;
pub mod asset;
pub mod body;
pub mod component;
pub mod components;
pub mod data;
pub mod error;
pub mod event;
pub mod form;
pub mod head;
pub mod html;
pub mod listener;
pub mod markup;
pub mod model;
pub mod page;
pub mod path;
pub mod push;
pub mod resource;
pub mod session;
pub mod socket;
pub mod state;
pub mod table;
pub mod text;

// The code the macros write names `::bails`, which inside this crate is the crate itself.
extern crate self as bails;

use std::future::Future;
use std::pin::Pin;

pub use ajax::AjaxResponse;
pub use app::{App, AppBuilder, DefaultErrorPages, ErrorPage, ErrorPages};
pub use bails_macros::{lens, template};
pub use body::Body;
pub use component::{Child, Children, Component, EventUrls, Markup, RenderContext, Template, WithChildren};
pub use components::{ComponentExt, Container, Decorated, Label, Link, ListView, RepeatingView, TrustedLabel};
pub use error::{Error, ErrorKind, Result};
pub use event::{Event, EventContext, Params};
pub use form::{Button, CheckBox, DropDownChoice, FeedbackPanel, Form, TextArea, TextField};
pub use head::{Head, HeadItem, HeadKind};
pub use html::{HtmlWriter, TrustedHtml};
pub use listener::{AjaxAnswerContext, AjaxRequestListener};
pub use model::{Constant, FnLens, Keyed, Lens, Model, keys};
pub use page::{DataPage, InState, Loaded, Page, PageContext};
pub use path::{ComponentPath, PathError};
pub use resource::{Answer, Callers, Resource, ResourceContext};
pub use session::{MemorySessionStore, SealedSessionStore, SessionData, SessionGuard, SessionKey, SessionStore};
pub use state::{
    InstanceId, MemoryStore, SealedStore, SealingKey, SessionId, StateKey, StateStore, StateToken, StoredState,
};
pub use text::{Arg, Args, Language, Texts, TextsBuilder};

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
    /// `bails:path` attribute with its [`ComponentPath`], which the tester (#8) finds components by, and error pages
    /// show details.
    Development,
}
