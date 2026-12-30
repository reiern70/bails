//! Authorization in one place (#160): what a page or a resource needs, a rule for the whole application, and a sign-in
//! page that sends the user on to where they were going, as Wicket's `IAuthorizationStrategy`, wicket-auth-roles'
//! `@AuthorizeInstantiation` and `continueToOriginalDestination` do.
//!
//! ```
//! use bails::access::{Access, AccessContext, AccessRule, Shown};
//! use bails::{App, Component, ComponentExt, Label, Page, PageContext, Result};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct Visit {
//!     user: Option<String>,
//!     roles: Vec<Role>,
//! }
//!
//! #[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
//! enum Role {
//!     Admin,
//! }
//!
//! /// The application's rule: the pages under `/admin` need an administrator, and so do the components that say so.
//! struct Roles;
//!
//! impl AccessRule for Roles {
//!     type Need = Role;
//!
//!     fn page(&self, cx: &AccessContext<'_>) -> Access {
//!         if !cx.route().starts_with("/admin") {
//!             return Access::Allow;
//!         }
//!         let Ok(visit) = cx.session::<Visit>() else {
//!             return Access::Deny;
//!         };
//!         Access::for_user(visit.user.is_some(), || visit.roles.contains(&Role::Admin))
//!     }
//!
//!     fn component(&self, need: &Role, cx: &AccessContext<'_>) -> Shown {
//!         match cx.session::<Visit>() {
//!             Ok(visit) if visit.roles.contains(need) => Shown::Visible,
//!             _ => Shown::Hidden,
//!         }
//!     }
//! }
//!
//! struct AdminPage;
//!
//! impl Page for AdminPage {
//!     type Params = ();
//!     type State = ();
//!
//!     async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
//!         Ok(())
//!     }
//!
//!     fn build(_state: &()) -> Box<dyn Component<()>> {
//!         // Seen only by an administrator, on any page.
//!         Box::new(Label::new(|_: &()| "Delete everything").needs(Role::Admin))
//!     }
//! }
//! # struct SignInPage;
//! # impl Page for SignInPage {
//! #     type Params = ();
//! #     type State = ();
//! #     async fn init(_: (), _: &PageContext<'_>) -> Result<()> { Ok(()) }
//! #     fn build(_: &()) -> Box<dyn Component<()>> { unimplemented!() }
//! # }
//!
//! let app = App::builder()
//!     .session::<Visit>()
//!     .mount::<AdminPage>("/admin")
//!     .mount::<SignInPage>("/sign-in")
//!     .access_rule(Roles)
//!     .sign_in_page::<SignInPage>(())
//!     .build();
//! ```
//!
//! # Who answers
//!
//! Two sides answer whether a request may reach a page, each with an [`Access`]:
//!
//! - the page itself, with [`DataPage::access`](crate::DataPage::access): what it needs, given its parameters when
//!   Bails has them, such as the order of `/orders/{id}` being the user's own;
//! - the application's [`AccessRule`], set with [`AppBuilder::access_rule`](crate::AppBuilder::access_rule): a rule
//!   for all the pages, such as "the pages under `/admin` need an administrator", told which page it is.
//!
//! A mounted resource answers with [`Resource::access`](crate::Resource::access), then the rule's
//! [`resource`](AccessRule::resource). The rule's [`component`](AccessRule::component) hides or disables the
//! components that [need](crate::ComponentExt::needs) something.
//!
//! # Not signed in, or not allowed
//!
//! [`SignIn`](Access::SignIn) and [`Deny`](Access::Deny) mean two things, and every side keeps to them:
//!
//! - `SignIn`: nobody is signed in, and signing in could allow the request. Only an anonymous visitor gets it.
//! - `Deny`: someone is signed in and lacks the right; or no user at all may have it, such as a feature turned off.
//!
//! Bails does not know who is signed in: the application's session data does. [`Access::for_user`] keeps to the
//! contract: `SignIn` when nobody is signed in, else `Allow` or `Deny` by the user's rights.
//!
//! # The order
//!
//! The page's own access is asked first, then the rule; a `Deny` of the first ends it, and the rule is not asked. Of
//! the two answers a `Deny` wins over a `SignIn`, and a `SignIn` over an `Allow`. So a signed-in user who lacks the
//! right is refused, and never sent to sign in again; and since no side denies an anonymous visitor what signing in
//! could allow, an anonymous visitor is sent to sign in. A mounted resource's own access and the rule's `resource` go
//! in the same order.
//!
//! # When it is asked
//!
//! On every request for a page, before anything of the page runs and before the page listeners' guards (#181):
//!
//! - a fresh visit, with the URL's parameters, before [`init`](crate::DataPage::init);
//! - a version shown again, after its stored state is read and before [`load`](crate::DataPage::load);
//! - an event, whichever way it came (Ajax, a form without JavaScript, a link, the page's socket, a timer, a push's
//!   topic), after its stored state is read: before `load`, before the component it is for is looked for, so a refused
//!   request learns nothing of the page's components, and before its render is spent, so the same click runs once
//!   allowed (but a submit with files, which spends it as its files come, #177);
//! - a component's resource, and a download, which is one, as an event.
//!
//! A mounted resource is asked once its method is taken, before its body is read. A page's connection for pushes is
//! asked as it opens and at each of its checks (see [Pushes](#pushes)). Not asked: Bails' assets, which are public, the
//! reports of the Content Security Policy, and the error pages, which are not pages.
//!
//! # The answers
//!
//! - `Deny`: `403` with the [forbidden](crate::ErrorKind::Forbidden) error page, the same bytes whichever side refused,
//!   which names neither the page, nor the rule, nor what was needed. The [request
//!   listeners](crate::lifecycle::RequestListener) hear it as any other refusal.
//! - `SignIn` for a page: the browser goes to the [sign-in page](crate::AppBuilder::sign_in_page), by a `303`, or the
//!   Ajax answer that says so, and the session remembers where it was going, as an intercept does (#270): the page's
//!   bookmarkable URL, never an event's, a path of the application's own site alone, of at most 2048 bytes, kept in the
//!   session and never in a URL. A prefetch is sent on and remembers nothing.
//! - `SignIn` for a resource, mounted or a component's: a navigation of the browser (`Sec-Fetch-Mode: navigate`) goes
//!   to the sign-in page and remembers nothing; any other request, a script's `fetch` or an image, gets the `403` of a
//!   `Deny`. Not a `401`, which must name a way to authenticate (`WWW-Authenticate`), and a form to sign in is none.
//! - `SignIn` without a sign-in page, and on the sign-in page itself, gets the `403` of a `Deny`: never a loop.
//!
//! # The sign-in page
//!
//! The sign-in page is asked as any other, so a `Deny` of the rule refuses it too. Once its handler signed the user in,
//! it renews the session (#28), so the id an attacker may have planted before the login is worth nothing, and sends
//! the browser on to where it was going, or, with nowhere to go back to, to the application's
//! [home page](crate::AppBuilder::home) (#184):
//!
//! ```
//! # use bails::EventContext;
//! # #[derive(Default, serde::Serialize, serde::Deserialize)]
//! # struct Visit { user: Option<String> }
//! fn signed_in(user: String, cx: &mut EventContext<'_>) -> bails::Result<()> {
//!     cx.session::<Visit>()?.user = Some(user);
//!     cx.renew_session();
//!     if !cx.continue_to_destination() {
//!         cx.redirect_home()?;
//!     }
//!     Ok(())
//! }
//! ```
//!
//! # Components
//!
//! A component that [needs](crate::ComponentExt::needs) something is shown, disabled or hidden as the rule's
//! [`component`](AccessRule::component) answers, without a `visible_when` on each: a hidden or disabled one refuses its
//! events and its resources, as any. The answers are kept for the request alone, where its render and the search for
//! an event's component share them, and asked again after the event's handler, which may have changed the session;
//! never in the page's state or the session, so a right taken away takes effect on the next request, Ajax ones too.
//!
//! The rule is asked through the request being answered ([`current`](crate::current)). Without one, the component is
//! hidden: when it renders outside a request, as by [`RenderContext::new`](crate::RenderContext::new) in a test of
//! the component, or markup made for a [`Push`](crate::push::Push) by a background task; and in a task a request
//! spawned without [`current::scope`](crate::current::scope). A component that needs a value of another type than the
//! rule's [`Need`](AccessRule::Need), or needs something in an application without a rule, is hidden too, and its
//! render panics in a build with debug assertions, so a test finds the mistake.
//!
//! # Pushes
//!
//! A [`Push`](crate::push::Push) carries what its sender made, markup and data, to the pages open at the time,
//! without a request of theirs: it goes through the page's connection, which is asked instead (#297), with
//! [`Requested::Push`]:
//!
//! - as it opens, and as it opens again after a break, from the last push the page got: a refusal, `SignIn` or
//!   `Deny`, answers it with the same `403` as a subscription token that is not the session's, and the page reloads,
//!   which is asked as any request;
//! - at each of its checks, at the [heartbeat's](crate::AppBuilder::push_heartbeat) interval, 30 seconds by default,
//!   whatever was pushed meanwhile, the first at a random moment within the first interval: a refusal ends the
//!   connection with a push that reloads the page, and what waited for it is dropped. So a right taken away stops the
//!   pushes within an interval, whatever the session's lifetime. [`Pusher::end_session`](crate::push::Pusher::end_session)
//!   asks at once: the session's connections close, on every server, and each page opens its own again, asked as it
//!   opens; one still allowed gets first what was pushed to it meanwhile.
//!
//! The page's own [access](crate::DataPage::access) is asked first, then the rule, about the page the subscription
//! tokens were made for: [`AccessContext::page`] and [`route`](AccessContext::route) name it. As for an event, the
//! page's access is given the parameters [`params`](crate::DataPage::params) gave for the state the page rendered,
//! which the tokens carry, signed, and `None` when it gave none; never the request's. A page whose parameters changed
//! since it opened has tokens of more than one version: each set of parameters is asked, and the connection is allowed
//! when each is. A page whose parameters take more than 2 KiB in a token gets no token, and so no pushes; a debug
//! build logs an error when it renders. The page listeners' guards (#181), and [`load`](crate::DataPage::load), are
//! not asked, as they are given a version of the page's state: a page that checks its object there, and gives no
//! parameters, guards it by what goes to it: by [`fire_of`](crate::push::Push::fire_of), whose event is asked with the
//! page's state, or by the object's own topic, which the application stops pushing to when it takes the right away,
//! with `end_session` for the connections open.
//!
//! What a check reads:
//!
//! - The session as the store keeps it at that moment, read anew at each check: a session the store keeps
//!   ([`MemorySessionStore`](crate::MemorySessionStore), a database, Redis) shows each check what later
//!   requests changed. A session the browser carries in its cookie
//!   ([`SealedSessionStore`](crate::SealedSessionStore)) is the cookie the connection opened with: a
//!   connection's request keeps its headers, so a right a later request took away in a new cookie is not seen until
//!   the page connects again. With such sessions, keep the rights on the server, in the application's own data the
//!   rule reads, or end the connections with `end_session` when they change.
//! - The headers and the extensions of the request that opened the connection, but the credentials, as for any
//!   request: what a `tower` layer put there, such as the user an API's token names, stays as it was when the
//!   connection opened. The rights a check asks about come from the session or the application's own data, never
//!   from the extensions.
//!
//! It fails closed: a session the store cannot read, and a rule that panics, close the connection, and the page opens
//! it again, which asks anew; a token whose page is no longer mounted, as after a deploy that moved it, or whose
//! parameters no longer fit the page's, is refused. A
//! login or a logout, which renews the session, ends the old session's connections, as before. A push that
//! [fires](crate::push::Push::fire_of) a topic sends an event of the page, which is asked as any.
//!
//! # Checks of the page's object
//!
//! A right often depends on the page's parameters: `/orders/7` is one user's. The page's own access is given them:
//! on a fresh visit, the URL's; on a version, an event or a resource, those its stored state gives
//! ([`DataPage::params`](crate::DataPage::params)), when the page gives them. Never the URL's there: the browser can
//! change a URL and keep the state token in it. A page that does not give its parameters from its state gets `None`
//! there, and checks its object in [`load`](crate::DataPage::load) instead, which runs again on every request of the
//! page, with an error of kind [`Forbidden`](crate::ErrorKind::Forbidden): [`init`](crate::DataPage::init) runs on a
//! fresh visit alone.

use std::any::{Any, TypeId, type_name};
use std::fmt;
use std::sync::{Mutex, PoisonError};

use http::{HeaderName, HeaderValue, Method, Response};

use crate::app::{Exchange, Inner, security};
use crate::current::{SessionView, is_credential};
use crate::{Body, Error, ErrorKind, Language, Result, SessionData};

/// What a side answers a request (#160): see the [module](self) for what each means and how two answers make one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Access {
    /// The request may go on.
    #[default]
    Allow,
    /// Nobody is signed in, and signing in could allow the request: the browser goes to the sign-in page.
    SignIn,
    /// Someone is signed in and lacks the right, or no user may have it: `403`.
    Deny,
}

impl Access {
    /// The answer for a user who is `signed_in`, or nobody, and whom `allowed` allows, so that a side keeps to the
    /// contract of the [module](self): [`SignIn`](Self::SignIn) when nobody is signed in, without asking `allowed`;
    /// else [`Allow`](Self::Allow) or [`Deny`](Self::Deny).
    ///
    /// ```
    /// # use bails::access::Access;
    /// assert_eq!(Access::for_user(false, || unreachable!()), Access::SignIn);
    /// assert_eq!(Access::for_user(true, || true), Access::Allow);
    /// assert_eq!(Access::for_user(true, || false), Access::Deny);
    /// ```
    pub fn for_user(signed_in: bool, allowed: impl FnOnce() -> bool) -> Self {
        if !signed_in {
            Self::SignIn
        } else if allowed() {
            Self::Allow
        } else {
            Self::Deny
        }
    }

    /// This answer, the one asked first, and `then`'s, asked only when this is not a `Deny`: a `Deny` wins over a
    /// `SignIn`, and a `SignIn` over an `Allow`.
    pub(crate) fn then(self, then: impl FnOnce() -> Self) -> Self {
        match self {
            Self::Deny => Self::Deny,
            Self::Allow => then(),
            Self::SignIn if then() == Self::Deny => Self::Deny,
            Self::SignIn => Self::SignIn,
        }
    }
}

/// How a component that [needs](crate::ComponentExt::needs) something is shown, as the rule's
/// [`component`](AccessRule::component) answers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Shown {
    /// As it would be without the need.
    #[default]
    Visible,
    /// Rendered, but it and its children take no events, as with
    /// [`enabled_when`](crate::ComponentExt::enabled_when).
    Disabled,
    /// Not rendered, and it takes no events, as with [`visible_when`](crate::ComponentExt::visible_when).
    Hidden,
}

/// What kind of request a side is asked about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Requested {
    /// A fresh visit of a page's URL, without a state token.
    Visit,
    /// A stored version of a page's state, shown again: a reload, the back button, the redirect after an event.
    Version,
    /// An event of a page's component.
    Event,
    /// A resource of a page's component, or a download.
    ComponentResource,
    /// A mounted resource.
    Resource,
    /// A page's connection for pushes (#297), as it opens, or opens again, and at each of its checks: what is pushed
    /// to the page goes through it.
    Push,
}

/// The application's rule (#160), set with [`AppBuilder::access_rule`](crate::AppBuilder::access_rule): asked for
/// every page, every mounted resource and every component that [needs](crate::ComponentExt::needs) something, after
/// what each says of itself. See the [module](self) for when, and for what its answers mean.
///
/// It reads the request through its [`AccessContext`], its session among it, and changes nothing.
pub trait AccessRule: Send + Sync + 'static {
    /// What a component may [need](crate::ComponentExt::needs): the application's roles, say; `()` when no component
    /// needs anything.
    type Need: PartialEq + Clone + Send + Sync + 'static;

    /// Whether the request may reach the page `cx` names, after the page's own [access](crate::DataPage::access) did
    /// not deny it; [`Allow`](Access::Allow) by default.
    fn page(&self, cx: &AccessContext<'_>) -> Access {
        let _ = cx;
        Access::Allow
    }

    /// Whether the request may reach the mounted resource `cx` names, after its own
    /// [access](crate::Resource::access) did not deny it; [`Allow`](Access::Allow) by default.
    fn resource(&self, cx: &AccessContext<'_>) -> Access {
        let _ = cx;
        Access::Allow
    }

    /// How a component that needs `need` is shown in the request of `cx`; [`Visible`](Shown::Visible) by default.
    /// Asked once a request for each need: the answer stands for the rest of it, until an event's handler ran.
    fn component(&self, need: &Self::Need, cx: &AccessContext<'_>) -> Shown {
        let _ = (need, cx);
        Shown::Visible
    }
}

/// What a side can read of the request it is asked about (#160): which page or resource, its route, the kind of
/// request, its headers but those that carry credentials, its session, and its extensions. Never the page's state
/// token, its version, the component or the event, which a decision must not hang on.
pub struct AccessContext<'r> {
    exchange: &'r Exchange,
    target: Option<Target>,
    route: &'r str,
    requested: Requested,
    sign_in: bool,
}

/// The page or the resource a request is for.
#[derive(Clone, Copy)]
pub(crate) struct Target {
    pub(crate) name: &'static str,
    pub(crate) type_id: TypeId,
    pub(crate) resource: bool,
}

impl<'r> AccessContext<'r> {
    pub(crate) fn new(
        exchange: &'r Exchange,
        target: Option<Target>,
        route: &'r str,
        requested: Requested,
        sign_in: bool,
    ) -> Self {
        Self {
            exchange,
            target,
            route,
            requested,
            sign_in,
        }
    }

    /// Whether the request is for page `P`.
    pub fn is<P: 'static>(&self) -> bool {
        self.target
            .is_some_and(|target| !target.resource && target.type_id == TypeId::of::<P>())
    }

    /// Whether the request is for mounted resource `R`.
    pub fn is_resource<R: 'static>(&self) -> bool {
        self.target
            .is_some_and(|target| target.resource && target.type_id == TypeId::of::<R>())
    }

    /// The type of the page the request is for, as Rust names it; `None` for a resource.
    pub fn page(&self) -> Option<&'static str> {
        self.target.filter(|target| !target.resource).map(|target| target.name)
    }

    /// The type of the mounted resource the request is for, as Rust names it; `None` for a page.
    pub fn resource(&self) -> Option<&'static str> {
        self.target.filter(|target| target.resource).map(|target| target.name)
    }

    /// The path the page or the resource is mounted at, as written: `/orders/{id}`, never with the request's values.
    pub fn route(&self) -> &str {
        self.route
    }

    /// The kind of request.
    pub fn requested(&self) -> Requested {
        self.requested
    }

    /// Whether the request is for the application's [sign-in page](crate::AppBuilder::sign_in_page), whose
    /// [`SignIn`](Access::SignIn) answers `403`.
    pub fn is_sign_in_page(&self) -> bool {
        self.sign_in
    }

    /// The request's method.
    pub fn method(&self) -> &Method {
        &self.exchange.parts.method
    }

    /// Whether the request is an Ajax one, from the client or over a page's socket.
    pub fn is_ajax(&self) -> bool {
        self.exchange.ajax
    }

    /// The language the request is answered in.
    pub fn language(&self) -> &Language {
        &self.exchange.language
    }

    /// The request's header `name`: the first, when it has several. Never those that carry credentials, `Cookie`,
    /// `Authorization`, `Proxy-Authorization`, and Bails' own tokens: the session is read with
    /// [`session`](Self::session), and what a `tower` layer found in a credential, with
    /// [`extension`](Self::extension).
    pub fn header(&self, name: &str) -> Option<&HeaderValue> {
        let name = HeaderName::from_bytes(name.as_bytes()).ok()?;
        if is_credential(&name) {
            return None;
        }
        self.exchange.parts.headers.get(name)
    }

    /// The request's headers, but those that carry credentials, as [`header`](Self::header) gives them.
    pub fn headers(&self) -> impl Iterator<Item = (&HeaderName, &HeaderValue)> {
        self.exchange
            .parts
            .headers
            .iter()
            .filter(|(name, _)| !is_credential(name))
    }

    /// The session's data, to read: `S` is the type given with
    /// [`AppBuilder::session`](crate::AppBuilder::session). A new session's, for a request that brought none.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when the application's session data is not an `S`, or a
    /// guard of it lives still: a side that cannot read the session answers [`Deny`](Access::Deny).
    pub fn session<S: SessionData>(&self) -> Result<SessionView<'_, S>> {
        self.exchange.session.data().map(SessionView::new)
    }

    /// The key of the request's session, as [`PageContext::session_key`](crate::PageContext::session_key) gives it
    /// (#1876): `None` when the request brings no session and makes none.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) while a view of the [session](Self::session) lives: let it go
    /// first.
    pub fn session_key(&self) -> Result<Option<crate::SessionKey>> {
        self.exchange.session.key_beside_guards()
    }

    /// The value of type `T` in the request's extensions: what
    /// [`AppBuilder::extension`](crate::AppBuilder::extension) puts into every request, or what a `tower` layer put
    /// there, such as the user an API's token names.
    pub fn extension<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.exchange.parts.extensions.get::<T>()
    }
}

impl fmt::Debug for AccessContext<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccessContext")
            .field("page", &self.page())
            .field("resource", &self.resource())
            .field("route", &self.route)
            .field("requested", &self.requested)
            .finish_non_exhaustive()
    }
}

/// An [`AccessRule`] with its need's type erased.
pub(crate) trait Rule: Send + Sync {
    fn page(&self, cx: &AccessContext<'_>) -> Access;
    fn resource(&self, cx: &AccessContext<'_>) -> Access;
    /// The answer for `need`; `None` when it is not a need of the rule's type.
    fn component(&self, need: &dyn Any, cx: &AccessContext<'_>) -> Option<Shown>;
    fn need(&self) -> &'static str;
}

impl<R: AccessRule> Rule for R {
    fn page(&self, cx: &AccessContext<'_>) -> Access {
        AccessRule::page(self, cx)
    }

    fn resource(&self, cx: &AccessContext<'_>) -> Access {
        AccessRule::resource(self, cx)
    }

    fn component(&self, need: &dyn Any, cx: &AccessContext<'_>) -> Option<Shown> {
        need.downcast_ref::<R::Need>()
            .map(|need| AccessRule::component(self, need, cx))
    }

    fn need(&self) -> &'static str {
        type_name::<R::Need>()
    }
}

/// The application's rule and sign-in page (#160).
#[derive(Default)]
pub(crate) struct Guard {
    rule: Option<Box<dyn Rule>>,
    sign_in: Option<SignInPage>,
}

/// The sign-in page: its type and its URL.
pub(crate) struct SignInPage {
    pub(crate) type_id: TypeId,
    pub(crate) url: String,
}

/// The error of every refusal, the same whichever side refused, so its answer is the same bytes.
fn denied() -> Error {
    Error::new(ErrorKind::Forbidden, "access denied")
}

impl Guard {
    pub(crate) fn new(rule: Option<Box<dyn Rule>>, sign_in: Option<SignInPage>) -> Self {
        Self { rule, sign_in }
    }

    /// Whether the page of `type_id` is the sign-in page.
    pub(crate) fn is_sign_in_page(&self, type_id: TypeId) -> bool {
        self.sign_in.as_ref().is_some_and(|page| page.type_id == type_id)
    }

    /// The rule's answer for the page of `cx`, after the page's own `own`.
    pub(crate) fn page(&self, own: Access, cx: &AccessContext<'_>) -> Access {
        let decided = own.then(|| self.rule.as_ref().map_or(Access::Allow, |rule| rule.page(cx)));
        if decided != Access::Allow {
            tracing::debug!(
                page = cx.page(),
                route = cx.route(),
                own = ?own,
                ?decided,
                "a page's request was refused"
            );
        }
        decided
    }

    /// The rule's answer for the mounted resource of `cx`, after the resource's own `own`.
    pub(crate) fn resource(&self, own: Access, cx: &AccessContext<'_>) -> Access {
        let decided = own.then(|| self.rule.as_ref().map_or(Access::Allow, |rule| rule.resource(cx)));
        if decided != Access::Allow {
            tracing::debug!(
                resource = cx.resource(),
                route = cx.route(),
                own = ?own,
                ?decided,
                "a resource's request was refused"
            );
        }
        decided
    }

    /// What the request of `exchange` for a page gets for `access`: nothing when allowed, else the redirect to the
    /// sign-in page, which remembers where the browser was going, or the error of a refusal.
    pub(crate) fn answer_page(
        &self,
        app: &Inner,
        exchange: &Exchange,
        access: Access,
        cx: &AccessContext<'_>,
    ) -> Result<Option<Response<Body>>> {
        match access {
            Access::Allow => Ok(None),
            Access::Deny => Err(denied()),
            Access::SignIn => {
                let Some(sign_in) = self.sign_in.as_ref().filter(|_| !cx.sign_in) else {
                    return Err(denied());
                };
                // The sign-in page in the language of the request's URLs, when its path began with one (#184).
                let sign_in_url = exchange.prefixed(&sign_in.url);
                if !exchange.resource && !security::is_prefetch(&exchange.parts) {
                    let destination = security::destination(&exchange.asked_url(), &sign_in_url);
                    if let Some(destination) = destination {
                        exchange
                            .session
                            .lock()
                            .remember(destination, false, exchange.base_path.as_ref());
                    }
                }
                app.redirect(exchange, &sign_in_url).map(Some)
            }
        }
    }

    /// What the request of `exchange` for a resource, mounted or a component's, gets for `access`: nothing when
    /// allowed; else a navigation goes to the sign-in page, remembering nothing, and any other request is refused.
    pub(crate) fn answer_resource(
        &self,
        app: &Inner,
        exchange: &Exchange,
        access: Access,
        cx: &AccessContext<'_>,
    ) -> Result<Option<Response<Body>>> {
        match (access, &self.sign_in) {
            (Access::Allow, _) => Ok(None),
            (Access::SignIn, Some(sign_in)) if !cx.sign_in && is_navigation(exchange) => {
                app.redirect(exchange, &exchange.prefixed(&sign_in.url)).map(Some)
            }
            _ => Err(denied()),
        }
    }

    /// The rule's answer for a component that needs `need`, in the request of `cx`; `None` when `need` is not of the
    /// rule's type, or there is no rule.
    fn component(&self, need: &dyn Any, cx: &AccessContext<'_>) -> Option<Shown> {
        self.rule.as_ref()?.component(need, cx)
    }

    /// The type of the rule's need, for the error of a component that needs another.
    fn need(&self) -> &'static str {
        self.rule.as_ref().map_or("none, as no rule is set", |rule| rule.need())
    }
}

/// Whether the request of `exchange` is the browser's navigation, by its `Sec-Fetch-Mode`; a request without it is not.
fn is_navigation(exchange: &Exchange) -> bool {
    !exchange.ajax
        && exchange
            .parts
            .headers
            .get("sec-fetch-mode")
            .is_some_and(|mode| mode.as_bytes().eq_ignore_ascii_case(b"navigate"))
}

/// The answers of a request's components (#160), kept for that request alone.
#[derive(Default)]
pub(crate) struct Answers(Mutex<Vec<(Box<dyn Any + Send + Sync>, Shown)>>);

impl Answers {
    /// Forgets them: an event's handler may have changed what they hang on.
    pub(crate) fn forget(&self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }

    fn find<N: PartialEq + 'static>(&self, need: &N) -> Option<Shown> {
        let answers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        answers
            .iter()
            .find(|(kept, _)| kept.downcast_ref::<N>() == Some(need))
            .map(|(_, shown)| *shown)
    }

    fn keep<N: Send + Sync + 'static>(&self, need: N, shown: Shown) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((Box::new(need), shown));
    }
}

/// How a component that needs `need` is shown in the current request: as the rule answers, asked once a request for
/// each need; hidden outside a request, and when `need` is not of the rule's type.
pub(crate) fn shown<N: PartialEq + Clone + Send + Sync + 'static>(need: &N) -> Shown {
    let Some(scope) = crate::current::answered() else {
        return Shown::Hidden;
    };
    let answers = scope.answers();
    if let Some(shown) = answers.find(need) {
        return shown;
    }
    let (app, cx) = scope.access_context();
    let shown = match app.access.component(need, &cx) {
        Some(shown) => shown,
        None => {
            let message = format!(
                "a component needs a `{}`, but the access rule's need is {}: it is hidden",
                type_name::<N>(),
                app.access.need()
            );
            tracing::error!("{message}");
            if cfg!(debug_assertions) {
                panic!("{message}");
            }
            Shown::Hidden
        }
    };
    answers.keep(need.clone(), shown);
    shown
}

/// A need of a component's, with its type erased, as [`Decorated`](crate::Decorated) keeps it.
pub(crate) trait Needed: Send + Sync {
    fn shown(&self) -> Shown;
}

/// A need of type `N`.
pub(crate) struct Need<N>(pub(crate) N);

impl<N: PartialEq + Clone + Send + Sync + 'static> Needed for Need<N> {
    fn shown(&self) -> Shown {
        shown(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deny_wins_over_a_sign_in_and_a_sign_in_over_an_allow() {
        use Access::{Allow, Deny, SignIn};
        let asked = std::cell::Cell::new(false);
        let rule = |answer: Access| {
            asked.set(true);
            answer
        };
        assert_eq!(Deny.then(|| rule(Allow)), Deny);
        assert!(!asked.get(), "the rule is not asked after a Deny");
        assert_eq!(Allow.then(|| Allow), Allow);
        assert_eq!(Allow.then(|| SignIn), SignIn);
        assert_eq!(Allow.then(|| Deny), Deny);
        assert_eq!(SignIn.then(|| Allow), SignIn);
        assert_eq!(SignIn.then(|| SignIn), SignIn);
        assert_eq!(SignIn.then(|| Deny), Deny);
    }

    #[test]
    fn for_user_asks_for_sign_in_only_when_nobody_is_signed_in() {
        assert_eq!(Access::for_user(false, || true), Access::SignIn);
        assert_eq!(Access::for_user(false, || false), Access::SignIn);
        assert_eq!(Access::for_user(true, || true), Access::Allow);
        assert_eq!(Access::for_user(true, || false), Access::Deny);
    }

    #[test]
    fn a_component_outside_a_request_is_hidden() {
        assert_eq!(shown(&"admin"), Shown::Hidden);
        assert_eq!(Need(7_u8).shown(), Shown::Hidden);
    }

    #[test]
    fn answers_are_found_by_type_and_value() {
        let answers = Answers::default();
        answers.keep("admin", Shown::Visible);
        answers.keep(1_u8, Shown::Disabled);
        assert_eq!(answers.find(&"admin"), Some(Shown::Visible));
        assert_eq!(answers.find(&"clerk"), None);
        assert_eq!(answers.find(&1_u8), Some(Shown::Disabled));
        assert_eq!(answers.find(&1_u16), None);
        answers.forget();
        assert_eq!(answers.find(&"admin"), None);
    }

    #[test]
    fn a_rule_answers_needs_of_its_own_type_alone() {
        struct Roles;
        impl AccessRule for Roles {
            type Need = &'static str;
        }
        let guard = Guard::new(Some(Box::new(Roles)), None);
        assert_eq!(guard.need(), "&str");
        let none = Guard::default();
        assert!(none.need().contains("no rule"));
    }
}
