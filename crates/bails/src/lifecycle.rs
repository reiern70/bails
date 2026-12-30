//! The application's hooks into the life of its requests, its pages, its components' rendering, its sessions and
//! itself (#181), as Wicket's `IRequestCycleListener`s, `IExceptionMapper`, `IOnComponentTagListener`s,
//! `ISessionListener`s and `IApplicationListener`s: what runs around every request Bails answers, with what Bails made
//! of it, which a `tower` layer in front of the application cannot see, as the page, the event or the resource it
//! reached, or a message over a page's socket (#14); what guards and hears the pages made, their events and their
//! versions; what hears each component rendered and changes its element's start tag; what runs as a session starts
//! and ends; and what runs as the application starts and stops.
//!
//! A [`RequestListener`] is added with [`AppBuilder::request_listener`](crate::AppBuilder::request_listener), a
//! [`UrlListener`] with [`AppBuilder::url_listener`](crate::AppBuilder::url_listener), a [`PageListener`] with
//! [`AppBuilder::page_listener`](crate::AppBuilder::page_listener), a [`ComponentListener`] with
//! [`AppBuilder::component_listener`](crate::AppBuilder::component_listener), a [`ConfigureListener`] with
//! [`AppBuilder::configure_listener`](crate::AppBuilder::configure_listener), a [`SessionListener`] with
//! [`AppBuilder::session_listener`](crate::AppBuilder::session_listener), a [`ConnectionListener`] with
//! [`AppBuilder::connection_listener`](crate::AppBuilder::connection_listener) and an [`ApplicationListener`] with
//! [`AppBuilder::application_listener`](crate::AppBuilder::application_listener). Each has a default for every
//! method, which does nothing; several may be added, and they run in the order they were added. An application that
//! adds none pays nothing for them. The example `examples/lifecycle` is each of them at once, and its page shows what
//! it heard.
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
//!    its route, the component and the event, a resource, an asset, the pushes' stream or the socket. Its session is
//!    open, for [`current::request`](crate::current::request) to read, and its body not read yet. An error answers the
//!    request as that error, as Wicket's `onRequestHandlerResolved` aborting it (#1469): the `resolved` of the
//!    listeners after it do not run, nor its page or resource; `failed`, `map_failure` and `ended` do.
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
//! [`Mode::Development`], so a mapped answer never shows internals in production. A
//! request that failed keeps nothing of what it did, however it is answered, but the destination an
//! [intercept](#intercepts) remembers. A listener that panics while mapping is answered as a panic, with the error
//! page.
//!
//! # Intercepts
//!
//! An intercept sends the browser to a page and remembers where it was going, so the page sends it on there once it
//! is done with it (#270), as Wicket's `RestartResponseAtInterceptPageException` and `continueToOriginalDestination`
//! do: a page the visitor may not see sends them to sign in, and the login form's handler sends them back. A refusal
//! is mapped to one with [`RequestInfo::intercept`] ([`Mapped::Intercept`]), and a handler intercepts with
//! [`EventContext::intercept`](crate::EventContext::intercept). The login page sends the browser on with
//! [`EventContext::continue_to_destination`](crate::EventContext::continue_to_destination) once the user signed in,
//! after [`renew_session`](crate::EventContext::renew_session) gave the session a new id against its fixation (#28),
//! or from its `init` with [`PageContext::continue_to_destination`](crate::PageContext::continue_to_destination), for
//! a user who signed in already, as a page [sends the browser elsewhere](#a-page-sends-the-browser-elsewhere); [`clear_destination`](crate::EventContext::clear_destination) forgets it, for a login
//! page the user left.
//!
//! ```
//! use bails::{EventContext, Result};
//! # #[derive(Default, serde::Serialize, serde::Deserialize)]
//! # struct Visit { user: Option<String> }
//! # struct HomePage;
//! # impl bails::Page for HomePage {
//! #     type Params = ();
//! #     type State = ();
//! #     async fn init(_: (), _: &bails::PageContext<'_>) -> Result<()> { Ok(()) }
//! #     fn build(_: &()) -> Box<dyn bails::Component<()>> { unimplemented!() }
//! # }
//!
//! /// The login form's handler, once the password is checked: a new id, the user, then where they were going.
//! fn signed_in(cx: &mut EventContext<'_>, user: &str) -> Result<()> {
//!     cx.renew_session();
//!     cx.session::<Visit>()?.user = Some(user.to_owned());
//!     if !cx.continue_to_destination() {
//!         cx.redirect::<HomePage>(())?;
//!     }
//!     Ok(())
//! }
//! ```
//!
//! With the application's [home page](crate::AppBuilder::home) named (#184), the handler goes there with
//! [`EventContext::redirect_home`](crate::EventContext::redirect_home) instead.
//!
//! What is remembered is what Bails made of the request, never a URL a request or the application gives:
//!
//! - for a page asked by `GET` or `HEAD`, a fresh visit or a version shown again, its URL without Bails' own
//!   parameters, the state token among them, as the [URL listeners](#urls) map it;
//! - for an event, whether by Ajax, by a link without the client, over the page's socket or by a timer, the URL of
//!   its page likewise, never the event's: an Ajax answer sends the browser to the intercept's page, which the client
//!   follows;
//! - for a component's resource, a mounted resource, a download, a request for nothing mounted, a page asked with
//!   another method, and a browser's prefetch or prerender: nothing, as there is no page to go back to. The browser
//!   still goes to the intercept's page.
//!
//! The session keeps it, never a query parameter, and it is a path of the application's alone: it starts with one
//! `/`, holds only printable ASCII, no backslash and no control character, encoded or not, and is at most 2 KiB long,
//! checked when it is remembered and again when it is followed. One that fails is not remembered, nor followed. The
//! intercept's page itself is never remembered, and a page that would send the browser on to itself drops the
//! destination instead, so an intercept never loops. A session keeps one destination, the newest; a request that
//! failed keeps the one its intercept remembered, never the older one. Following it takes it out of the session; a
//! logout and the session's end drop it; a login that renews the session keeps it. A session that keeps nothing else
//! is kept for it, with its id's cookie, as it is once anything is in it. While the application pins its sessions'
//! records to a format before 3 for a rolling deploy ([`SESSION_FORMAT`](crate::session::SESSION_FORMAT)), nothing is
//! remembered.
//!
//! # A page sends the browser elsewhere
//!
//! A page about to be shown may send the browser to another page instead (#296), as Wicket's
//! `RestartResponseException` thrown from a page's constructor or its `onConfigure` does:
//! [`PageContext::redirect`](crate::PageContext::redirect) to a page by its type and parameters,
//! [`PageContext::redirect_home`](crate::PageContext::redirect_home) to the [home page](crate::AppBuilder::home), and
//! [`PageContext::continue_to_destination`](crate::PageContext::continue_to_destination) on to where an
//! [intercept](#intercepts) found it going. Bails answers with a `303 See Other`, which no cache keeps, or, by Ajax, the
//! answer that sends the browser there. The URL is written as every URL Bails writes: the [URL listeners](#urls) map it,
//! and the language and the base path go in front.
//!
//! ```
//! use bails::{Error, ErrorKind, PageContext, Result};
//! # #[derive(serde::Serialize, serde::Deserialize)]
//! # struct Order { id: u32 }
//! # async fn find(_id: u32) -> Result<Option<Order>> { Ok(None) }
//! # struct OrdersPage;
//! # impl bails::Page for OrdersPage {
//! #     type Params = ();
//! #     type State = ();
//! #     async fn init(_: (), _: &PageContext<'_>) -> Result<()> { Ok(()) }
//! #     fn build(_: &()) -> Box<dyn bails::Component<()>> { unimplemented!() }
//! # }
//!
//! /// The data of an order's page: the order, or, when it was deleted since, the list of orders, from a reload or the
//! /// back button too. Before an event's handler, which goes nowhere, "not found".
//! async fn load(id: &u32, cx: &PageContext<'_>) -> Result<Order> {
//!     match find(*id).await? {
//!         Some(order) => Ok(order),
//!         None if cx.redirect::<OrdersPage>(())? => Ok(Order { id: *id }),
//!         None => Err(Error::new(ErrorKind::NotFound, "the order was deleted")),
//!     }
//! }
//! ```
//!
//! Where it goes from, and what is left of the page:
//!
//! - a fresh visit's [`init`](crate::DataPage::init): nothing of the page is loaded, kept or rendered, as no instance,
//!   no version and no render of it are made; the [page listeners](#pages) heard `making`, and hear nothing more of it;
//!   a page started again as its version had expired ([`ExpiredPages::Recreate`](crate::ExpiredPages::Recreate)) shows
//!   no warning then, as it is not shown;
//! - [`load`](crate::DataPage::load) on a fresh visit: the state `init` made is not kept either;
//! - `load` on a version shown again, by a reload, the back button or a page without the client: the version stays
//!   stored as it was, neither saved again nor kept longer, and is not rendered; the page listeners heard `reopening`.
//!
//! Elsewhere, in `load` before an event's handler, a component's resource or the parts of a page an Ajax answer renders
//! again, and in a context made outside a request, it does nothing, and says so with `false`; an event's handler sends
//! the browser elsewhere with [`EventContext::redirect`](crate::EventContext::redirect). A page that does not look at
//! the `false` renders as it would have.
//!
//! What the page changed in the session, and the cookies it set, are kept, and the request listeners commit the
//! request's work, as for an event's redirect; an error the page gives after the call wins over it. Of several calls,
//! the last that sends the browser somewhere wins.
//!
//! A redirect to the page itself, with parameters that write the URL of its fresh visit, is dropped with `false`, so a
//! page never sends the browser to itself over and over. The parameters compare by the URL they write, before the URL
//! listeners, so a query in another order, or with parameters the page does not take, is the same; with other
//! parameters, as a wizard's next step or an order's canonical address, it goes. From a version shown again, a redirect
//! to the page itself starts the page again, a fresh visit, where the same redirect is dropped.
//!
//! Two pages that send the browser to each other loop: Bails answers one request at a time, keeps no count of them, and
//! the browser stops after some twenty redirects. A page redirects on a condition the page it sends the browser to never
//! reverses. Each redirect is logged at the `debug` level with the paths the two pages are mounted at, never their
//! parameters, so a loop shows in the log.
//!
//! ## Another site
//!
//! A page about to be shown, and an event's handler, send the browser to another site's URL (#372), as Wicket's
//! `RedirectToUrlException` does: [`PageContext::redirect_to_site`](crate::PageContext::redirect_to_site), from where
//! `redirect` goes, and [`EventContext::redirect_to_site`](crate::EventContext::redirect_to_site), to a payment
//! provider's hosted form or an identity provider's sign-in. Only to an origin the application allows with
//! [`AppBuilder::redirect_origins`](crate::AppBuilder::redirect_origins), so a URL taken from the request, a `?return=`
//! parameter, never sends the browser to a site the application did not name: no open redirect.
//!
//! ```
//! use bails::App;
//!
//! let app = App::builder().redirect_origins(["https://pay.example"]).build();
//! ```
//!
//! The URL is parsed as the browser parses it, by the URL Standard, never matched as text, and goes as it was parsed,
//! written anew: written whole, `https://…`, `http://…` too in [development](crate::Mode::Development), its origin,
//! scheme, host in its ASCII form and port, equal to an allowed one, whole, with no subdomain and no wildcard, without
//! credentials, and of at most 8 KiB. Any other is an error of kind [`Internal`](crate::ErrorKind::Internal), a mistake
//! of the code's, and the browser goes nowhere: a relative URL, `//…` or `/\…`, one of another scheme, `javascript:`,
//! one with credentials, one of another origin, one that only looks like an allowed one, `pay.example.evil` or a
//! Cyrillic `а` for a Latin `a`. The URL listeners do not map it, and it gets no language and no base path: it is not a
//! URL Bails writes.
//!
//! Bails answers as for a page of the application's: a `303 See Other`, which no cache keeps, or, by Ajax, the answer
//! that says so; a double submit of the event goes there too (#176). The other site gets no `Referer`: the `303` carries
//! `Referrer-Policy: no-referrer`, and the client makes the page send none as it leaves, whatever the application's
//! policy, so the page's URL, with its state token, stays with the application. The calls an event's handler kept for
//! the next page are dropped, as the browser leaves the application. A Content Security Policy with `form-action`
//! gets the allowed origins, so a form posted without the client whose answer sends the browser there is not held:
//! see [`headers`](crate::headers#content-security-policy).
//!
//! Every redirect Bails answers with is checked so (#374), whichever code wrote it and however it wrote it, at the last
//! moment, as it becomes the answer: a request listener's [`Mapped::Redirect`], [`Mapped::Intercept`] and
//! [`Mapped::Answer`], the [fallback](crate::AppBuilder::fallback)'s, a resource's or a component's resource's
//! [`Answer`], a `3xx` whose `Location` it set with [`header`](crate::Answer::header) too, what an Ajax listener put
//! into an answer ([`on_after_respond`](crate::AjaxRequestListener::on_after_respond)), the URL a double submit goes to
//! again, and a push's, [`Push::redirect`](crate::push::Push::redirect) or one written by hand. A path of the
//! application's goes as it is, never one a browser takes for another host's without a scheme (#339), nor one of what
//! is not a page, `javascript:` or `data:` (#372); another site's goes only to an allowed origin, as it was parsed, and
//! without a `Referer`. So Bails never sends the browser to an origin the application did not list, but for the HTTPS
//! host it is configured to move plain requests to ([`https`](crate::https)), and a value of the request passed to any
//! of them is no open redirect.
//!
//! What is refused never reaches the browser, and the error, of kind [`Internal`](crate::ErrorKind::Internal), is
//! logged with the URL's origin alone, never its path or query, which may hold a key: a request listener's mapping is
//! logged and the failure's own answer goes; the fallback's, a resource's and an Ajax listener's answer is the error's;
//! a push is dropped whole, on each server it reaches, before any page gets it or it is kept for one that connects
//! again. A push goes through the bus to every server, each of which checks it against its own origins: while a
//! [rolling deploy](crate::session#rolling-deploys) adds an origin, the servers that do not list it yet drop the pushes
//! to it, so a page connected to one of them stays where it is.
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
//! # Pages
//!
//! A [`PageListener`] guards the pages and hears what is done with them, with a [`PageInfo`]: the page's type, its
//! route, its instance and version, the request's extensions, and its state only to a listener that names the page's
//! type ([`PageInfo::state`]).
//!
//! Its guards run before the work they guard, so a refusal leaves nothing done: [`making`](PageListener::making),
//! before a fresh visit's `init`, with the URL's parameters to a listener that names the page's type;
//! [`reopening`](PageListener::reopening), before a stored version is shown again, by a reload, the back button or the
//! redirect after an event, and before its data load (#266); and [`handling`](PageListener::handling), before an
//! event's handler or a component's resource runs, on every way an event comes: by Ajax, by a link without the client
//! (#131), over the page's socket (#14), by a timer's tick, and a component's resource by `GET` and by `POST`. An error
//! refuses the request as its kind says, [`Error::forbidden`](crate::Error::forbidden) as a rule, or
//! [`NotFound`](crate::ErrorKind::NotFound) for what the user may not know is there: no `init`, handler or resource
//! runs, nothing is kept, and an event spends no render, so the same click runs once the listener lets it (#176). A
//! request listener's [`map_failure`](RequestListener::map_failure) may answer the refusal, as with a redirect to the
//! login page. A panic in a guard fails the request, with a `500`, and keeps nothing.
//!
//! The rest hear, in this order, and cannot refuse: [`made`](PageListener::made), after a fresh visit's `init` and
//! `load`; [`loaded`](PageListener::loaded), when a stored version is opened, for a reload, an event or a component's
//! resource; [`event_handled`](PageListener::event_handled), after the handler and the listeners of what it announced
//! (#185), with whether the state changed, before [`completing`](RequestListener::completing) and the save;
//! [`saved`](PageListener::saved); [`render_started`](PageListener::render_started) and
//! [`render_finished`](PageListener::render_finished), for the whole page or an Ajax answer; and
//! [`expired`](PageListener::expired), when the version a request names is gone. A panic in one of them is caught and
//! logged, and the listeners after it still hear.
//!
//! # Rendering
//!
//! A [`ComponentListener`] hears each visible component start and finish rendering, in a whole page and in an Ajax
//! answer, as Wicket's listeners before and after a component's render do, with a [`ComponentInfo`]: its path, its
//! type and the application's mode, never its state. A hidden component is not heard, and a list's rows are, each in
//! the container the list puts it in. The page's own render is a [`PageListener`]'s.
//!
//! Its [`tag`](ComponentListener::tag) changes the start tag of each component's element, as Wicket's
//! `IOnComponentTagListener`, through a [`ComponentTag`]: after the markup's attributes, the component's and its
//! behaviors', and the Ajax attributes (#186), before the `id`. It adds a `data-testid`, a class or a `data-*` for
//! analytics, or a debug attribute in [`Mode::Development`]. Bails keeps what it wrote on the tag to wire the element:
//! the event URLs, as a form's `action` and a link's `href`, a form's `method` and `enctype`, a form control's `name`;
//! it keeps `id`, `nonce`, `style`, `srcdoc`, the event handlers `on…` and its own names, `data-bails-…` and
//! `bails:…`; it keeps what drives another attribute, sends the page elsewhere or opens a frame, as an SVG animation's
//! `to` or `attributeName`, a `<meta>`'s `http-equiv` and `content`, a `<base>`'s `href` and an `<iframe>`'s `sandbox`
//! and `allow` ([`ComponentTag`]); and a URL written into an attribute that holds one is of the web, `mailto:` or `tel:`, or an image's
//! `data:`, so a listener never turns an attribute into code. A change it may not make fails the render in
//! [`Mode::Development`], with an error that names the listener and the attribute, and is left out in
//! [`Mode::Production`], with a warning that names them; neither has the value.
//!
//! ```
//! use bails::lifecycle::{ComponentInfo, ComponentListener, ComponentTag};
//! use bails::{App, Mode};
//!
//! /// Gives each component's element the `data-testid` of its path, while developing.
//! struct TestIds;
//!
//! impl ComponentListener for TestIds {
//!     fn tag(&self, component: &ComponentInfo<'_>, tag: &mut ComponentTag<'_>) {
//!         if component.mode() == Mode::Development {
//!             tag.set("data-testid", component.path().as_str());
//!         }
//!     }
//! }
//!
//! let app = App::builder().component_listener(TestIds).build();
//! # let _ = app;
//! ```
//!
//! A panic in a listener is caught and logged, the changes the panicking `tag` made are left out, and the listeners
//! after it still hear. With none, a render checks one empty list per component and per start tag.
//!
//! # Configuring
//!
//! A [`ConfigureListener`] hears the configure step of each component (#1589), as Wicket's
//! `IComponentOnConfigureListener`, the page's root among them, after what the component says of itself and its
//! [`on_configure`](crate::ComponentExt::on_configure), with its [`ComponentInfo`], and may
//! [hide](Configuring::hide) or [disable](Configuring::disable) it: a read-only mode of the whole application, or a
//! feature switched off, in one place. It never shows or enables what the page hid or disabled. A component it hid or
//! disabled refuses its events and its resources, as do those inside it. The components inside a hidden one are not
//! configured, unless something asks for them.
//!
//! ```
//! use bails::App;
//! use bails::lifecycle::{ComponentInfo, ConfigureListener, Configuring};
//!
//! /// Shows the application's forms, and takes no input.
//! struct ReadOnly;
//!
//! impl ConfigureListener for ReadOnly {
//!     fn configuring(&self, component: &ComponentInfo<'_>, step: &mut Configuring<'_>) {
//!         if component.component().starts_with("bails::form::") {
//!             step.disable();
//!         }
//!     }
//! }
//!
//! let app = App::builder().configure_listener(ReadOnly).build();
//! # let _ = app;
//! ```
//!
//! It is asked once for each component of each tree a request builds, and again after an event's handler, which may
//! have changed what it hangs on; it reads the request, its session among it, with
//! [`current::request`](crate::current::request). A panic in it is the request's, answered with a `500`, so that no
//! component is shown for a listener that failed. It is not asked outside a request, as for markup made for a
//! [`Push`](crate::push::Push) by a background task.
//!
//! # Sessions
//!
//! A [`SessionListener`] hears what the store did with the application's [sessions](crate::session), each with a
//! [`SessionEvent`]: the session's [key](SessionEvent::key), never its id, which is the cookie's secret; the language
//! and the data it keeps; and the extensions of the request that did it.
//!
//! - [`created`](SessionListener::created): the store kept the session for the first time. A session is kept only
//!   once it holds something (see [Where it is kept](crate::session#where-it-is-kept)): a visitor who keeps nothing in
//!   it has no session to tell of, at its start or at its end. A login of a visitor who kept nothing is a session
//!   created, with its new id.
//! - [`renewed`](SessionListener::renewed): a login moved a kept session to a new id.
//! - [`language_changed`](SessionListener::language_changed): the session keeps another language.
//! - [`ended`](SessionListener::ended), once per session, with its [`SessionEnd`]: a logout, in the request that took
//!   the session's record from the store ([`SessionStore::take`](crate::SessionStore::take)), so that of two logouts
//!   at once one alone tells; a record a request finds expired by the application's clock, or that no longer reads,
//!   in the request that takes it; and the sessions the store forgot on its own, whose time ran out or which it let go
//!   to keep within its limit, in the [sweep](crate::App::sweep_sessions) of the sessions, which takes them from the
//!   store ([`SessionStore::take_expired`](crate::SessionStore::take_expired)) on whichever server sweeps first, and
//!   removes the states of their pages.
//!
//! They hear what the store did, once the request wrote the session, whatever its answer: a request that failed
//! keeps nothing it did to the session, so there is nothing to tell, but the download ticket it spent (#179). The
//! sweep runs every [`session_sweep`](crate::AppBuilder::session_sweep), a minute by default, on a task the server's
//! adapter starts at the first request when the application has session listeners (`bails-axum`), until the
//! application [stops](crate::App::stop); an application served otherwise calls
//! [`App::sweep_sessions`](crate::App::sweep_sessions) itself.
//!
//! What each store can tell: [`MemorySessionStore`](crate::MemorySessionStore), the SQL stores of `bails-sqlx` and
//! the Redis store of `bails-redis` tell of every session's end, on one server or several. A
//! [`SealedSessionStore`](crate::SealedSessionStore) keeps the session in the browser, which the server sees only
//! when it brings it: it tells of a logout, and of a session a request finds expired by the application's clock
//! before its cookie did, but a cookie that expired loads as no session, and the server never learns of one the
//! browser dropped. And as a sealed session lives in each request that brings it, a logout sent by two requests at
//! once ends it twice.
//!
//! # Connections
//!
//! A [`ConnectionListener`] hears which pages have a connection for [pushes](crate::push) open to this server (#1596),
//! over server-sent events and WebSockets alike, as Wicket's `onConnect` and `onClose` of a `WebSocketBehavior`: a chat
//! shows who is there, a document who has it open, a lock is freed when its page goes. Only a page that subscribes to a
//! topic has a connection. Each comes with its [`PageConnection`]: the session's key and its
//! [data](PageConnection::session_data), so who it is; the page's type, route, key and
//! [parameters](PageConnection::params), so which room; its topics, the client's address, and since when.
//!
//! - [`opened`](ConnectionListener::opened): a page connected that was not connected before.
//! - [`topics_changed`](ConnectionListener::topics_changed): a page connected again with other topics, as the client
//!   does when an event showed or hid a component that subscribes.
//! - [`ended`](ConnectionListener::ended), once for each `opened`, with its [`ConnectionEnd`].
//!
//! They hear pages, not single connections. One that breaks and comes back within the application's
//! [`push_grace`](crate::AppBuilder::push_grace), 15 seconds by default, is not told of at all. A page the browser
//! left, for another or as it was closed, says so as it goes (#1881), and has 2 seconds to come back, so a reload of the
//! page's stored version is not told of either; one the server knows will not come back is told gone at once. The server
//! finds a connection that broke without a word, as of a computer that lost its network, when a heartbeat fails, so
//! within about the [`push_heartbeat`](crate::AppBuilder::push_heartbeat) more. A login renews the
//! session and its key, so its pages are heard anew under the new one, and end under the old one.
//!
//! The time is watched by the task the server's adapter runs ([`App::sweeping`]); an application served otherwise calls
//! [`App::sweep_connections`]. The listeners hear a page's changes in order, one at a time. A panic in one is caught and
//! logged, and the listeners after it still hear.
//!
//! [`Pusher::connection_count`](crate::push::Pusher::connection_count) and
//! [`Pusher::connections`](crate::push::Pusher::connections) tell the connections of a topic, a session or a page open
//! now.
//!
//! ## Connections on several servers
//!
//! What is heard and counted is this server's: each server behind a load balancer hears the pages connected to it, and
//! a page whose connection comes back to another server is opened there, and left here once its time is up. For the
//! whole application, each server's listener writes what it hears into a store the servers share, a row for each server
//! and [page key](PageConnection::page_key), with a time it renews, so the rows of a server that crashed, which tells
//! nothing, run out. A shared [`PushBus`](crate::push::PushBus) carries only pushes: it could carry each server's counts
//! to the others too, but it keeps nothing for a server that starts later, and does not say which servers are there, so
//! Bails does not add them up.
//!
//! # The application
//!
//! An [`ApplicationListener`] hears the application start, at the end of
//! [`AppBuilder::build`](crate::AppBuilder::build), and stop, when the server calls [`App::stop`] once it answers no
//! more requests: `bails-axum` shows it after Axum's graceful shutdown. Its
//! [`stopping`](ApplicationListener::stopping) flushes what the application keeps for later and closes its pools,
//! within the application's [`stop_timeout`](crate::AppBuilder::stop_timeout), 30 seconds by default, past which it
//! is logged and left, so a server never hangs as it stops. A listener's panic, there or in a session listener, is
//! caught and logged with the listener's type, and the listeners after it still run.
//!
//! [`Answer`]: crate::Answer

use std::any::{Any, TypeId, type_name};
use std::borrow::Cow;
use std::fmt;
use std::future::ready;
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::time::{Duration, SystemTime};

use crate::clock::{Instant, system_now};

use http::request::Parts;
use http::{Extensions, HeaderName, HeaderValue, Method, StatusCode};

use crate::ajax::AJAX_HEADER;
use crate::app::base::BasePath;
use crate::app::panics;
use crate::app::routes::{Routes, encoded_params_at, is_reserved};
use crate::component::{ChangeKind, unescape};
use crate::configure::Configure;
use crate::current::is_credential;
use crate::head::check_attribute_url;
use crate::html::escape;
use crate::push::{PageKey, Topic};
use crate::session::{self, KeptData, SessionTypes};
use crate::{
    Answer, App, BoxFuture, ComponentPath, DataPage, Error, ErrorKind, Forgotten, InstanceId, Language, Mode, Resource,
    Result, SessionData, SessionKey,
};

/// A listener of the application's requests: see [the module](self).
pub trait RequestListener: Send + Sync + 'static {
    /// Runs as the request begins, before Bails reads it: `request` takes values for its extensions and spans for the
    /// rest of it. An error answers the request as that error. Does nothing by default.
    fn begun<'a>(&'a self, request: &'a mut RequestBegun<'_>) -> BoxFuture<'a, Result<()>> {
        let _ = request;
        Box::pin(ready(Ok(())))
    }

    /// Runs once Bails knows what the request is for, [`request.resolved()`](RequestInfo::resolved), before it reads
    /// the request's body. An error answers the request as that error (#1469). Does nothing by default.
    fn resolved(&self, request: &RequestInfo<'_>) -> Result<()> {
        let _ = request;
        Ok(())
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
    /// The error page of a failed Ajax request (#1138).
    AjaxError,
    /// How much of an upload the server read (#1347).
    UploadStatus,
    /// A page's stream of pushes (#13).
    Push,
    /// A page's socket (#14).
    Socket,
    /// The cookies a socket's answer set, as the page sets them (#14).
    SocketCookies,
    /// A page's check of how long its session has left (#577).
    SessionCheck,
    /// A report of the Content Security Policy (#183).
    CspReport,
    /// Nothing is mounted at the request's path, and the application's [fallback](crate::AppBuilder::fallback) is
    /// asked for its answer (#184): what it answers with, or a page not found when it gives none.
    Fallback,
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

    /// The base path the application is served under (#199), [`AppBuilder::base_path`](crate::AppBuilder::base_path),
    /// `/shop`, which the request's path began with: with it, a log writes the request's public URL. `None` at the
    /// site's root.
    pub fn base_path(&self) -> Option<&'r str> {
        self.routes.base().map(BasePath::as_str)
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

    /// Sends the browser to page `P` with `params`, as [`Mapped::Redirect`] does, and remembers where it was going, for
    /// the page to send it on there with
    /// [`EventContext::continue_to_destination`](crate::EventContext::continue_to_destination) (#270): see
    /// [intercepts](self#intercepts).
    ///
    /// ```
    /// use bails::lifecycle::{FailureInfo, Mapped, RequestInfo, RequestListener};
    /// use bails::ErrorKind;
    /// # struct LoginPage;
    /// # impl bails::Page for LoginPage {
    /// #     type Params = ();
    /// #     type State = ();
    /// #     async fn init(_: (), _: &bails::PageContext<'_>) -> bails::Result<()> { Ok(()) }
    /// #     fn build(_: &()) -> Box<dyn bails::Component<()>> { unimplemented!() }
    /// # }
    ///
    /// /// A page the visitor may not see sends them to sign in, and back once they did.
    /// struct SignIn;
    ///
    /// impl RequestListener for SignIn {
    ///     fn map_failure(&self, request: &RequestInfo<'_>, failure: &FailureInfo<'_>) -> Option<Mapped> {
    ///         match failure.kind() {
    ///             ErrorKind::Forbidden => request.intercept::<LoginPage>(&()).ok(),
    ///             _ => None,
    ///         }
    ///     }
    /// }
    /// ```
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when `P` is not mounted or `params` do not fit its path.
    pub fn intercept<P: DataPage>(&self, params: &P::Params) -> Result<Mapped> {
        Ok(Mapped::Intercept(self.url_of::<P>(params)?))
    }

    /// The URL of resource `R` with `params`.
    pub fn url_of_resource<R: Resource>(&self, params: &R::Params) -> Result<String> {
        self.routes.url_of_resource::<R>(params)
    }

    /// The URL of the application's [home page](crate::AppBuilder::home) (#184), as the URL listeners map it, for a
    /// [`Mapped::Redirect`]: `None` when the application has none. An error when a URL listener fails.
    pub fn home_url(&self) -> Result<Option<String>> {
        self.routes.home_url()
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

/// A request for a path no page or resource is mounted at, which the application's
/// [fallback](crate::AppBuilder::fallback) may answer (#184): its method, its path and query, its headers but those
/// that carry credentials, and its extensions.
pub struct Unmatched {
    parts: Parts,
    app: App,
}

impl Unmatched {
    /// The request of `parts`, without the headers that carry credentials, to `app`.
    pub(crate) fn new(parts: &Parts, app: App) -> Self {
        let mut parts = parts.clone();
        let mut headers = http::HeaderMap::with_capacity(parts.headers.len());
        for (name, value) in &parts.headers {
            if !is_credential(name) {
                headers.append(name.clone(), value.clone());
            }
        }
        parts.headers = headers;
        Self { parts, app }
    }

    /// The request's method.
    pub fn method(&self) -> &Method {
        &self.parts.method
    }

    /// The request's path, as the browser sent it, percent-encoded: `/old/news.php`; without the
    /// [base path](Self::base_path) it began with (#199), and without the language after it, in an application with
    /// [`AppBuilder::language_prefix`](crate::AppBuilder::language_prefix) (#184).
    pub fn path(&self) -> &str {
        self.parts.uri.path()
    }

    /// The base path the application is served under (#199), [`AppBuilder::base_path`](crate::AppBuilder::base_path),
    /// `/shop`, which the request's path began with, and [`path`](Self::path) is without. `None` at the site's root.
    pub fn base_path(&self) -> Option<&str> {
        self.app.base_path()
    }

    /// The request's query, as the browser sent it, without its `?`: `id=7`.
    pub fn query(&self) -> Option<&str> {
        self.parts.uri.query()
    }

    /// Whether the request is an Ajax one, from the client.
    pub fn is_ajax(&self) -> bool {
        is_ajax(&self.parts)
    }

    /// The request's header `name`, but never those that carry credentials: `Cookie`, `Authorization`,
    /// `Proxy-Authorization`, `Bails-Token` and `Bails-State`.
    pub fn header(&self, name: &str) -> Option<&HeaderValue> {
        header(&self.parts, name)
    }

    /// The request's headers, but those that carry credentials.
    pub fn headers(&self) -> impl Iterator<Item = (&HeaderName, &HeaderValue)> {
        self.parts.headers.iter()
    }

    /// The value of type `T` in the request's extensions: what a layer,
    /// [`AppBuilder::extension`](crate::AppBuilder::extension) or a listener's [`begun`](RequestListener::begun) put
    /// there.
    pub fn extension<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.parts.extensions.get::<T>()
    }

    /// The bookmarkable URL of page `P` with `params`, for a [`Mapped::Redirect`].
    pub fn url_of<P: DataPage>(&self, params: &P::Params) -> Result<String> {
        self.app.url_of::<P>(params)
    }

    /// The URL of resource `R` with `params`.
    pub fn url_of_resource<R: Resource>(&self, params: &R::Params) -> Result<String> {
        self.app.url_of_resource::<R>(params)
    }

    /// The URL of the application's [home page](crate::AppBuilder::home), as the URL listeners map it: `None` when the
    /// application has none. An error when a URL listener fails.
    pub fn home_url(&self) -> Result<Option<String>> {
        self.app.home_url()
    }
}

impl fmt::Debug for Unmatched {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Unmatched")
            .field("method", self.method())
            .field("path", &self.path())
            .finish_non_exhaustive()
    }
}

/// What a [`RequestListener`] gets as a request begins: its method and headers to read, its extensions to add to, and
/// the spans the rest of the request runs in.
pub struct RequestBegun<'r> {
    parts: &'r mut Parts,
    socket: bool,
    spans: &'r mut Vec<tracing::Span>,
    base: Option<&'r str>,
}

impl<'r> RequestBegun<'r> {
    pub(crate) fn new(
        parts: &'r mut Parts,
        socket: bool,
        spans: &'r mut Vec<tracing::Span>,
        base: Option<&'r str>,
    ) -> Self {
        Self {
            parts,
            socket,
            spans,
            base,
        }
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

    /// The base path the application is served under (#199), [`AppBuilder::base_path`](crate::AppBuilder::base_path),
    /// `/shop`, which the request's path began with: with it, a log writes the request's public URL. `None` at the
    /// site's root.
    pub fn base_path(&self) -> Option<&'r str> {
        self.base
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
    /// [`Mode::Development`], never in production.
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
    /// [`RequestInfo::url_of`]; another site's is written whole, `https://other.example/`, of an origin the application
    /// lists with [`AppBuilder::redirect_origins`](crate::AppBuilder::redirect_origins) (#374), and goes as it was
    /// parsed, without a `Referer` (#372). A URL a browser takes for another host's without naming a scheme,
    /// `//other.example/` or `/\other.example/` (#339), one of what is not a page, `javascript:` or `data:` (#372), and
    /// another site's of an origin the application does not list (#374), are refused, as an error of kind
    /// [`Internal`](crate::ErrorKind::Internal) that is logged, and the failure's own answer goes. See
    /// [another site](self#another-site).
    Redirect(String),
    /// Sends the browser to this URL, a page of the application's, as [`Redirect`](Self::Redirect) does, and
    /// remembers in the session where it was going, so the page sends it on there once it is done with it, as a login
    /// page does once the user signed in (#270). Made with [`RequestInfo::intercept`]. See
    /// [intercepts](self#intercepts).
    Intercept(String),
    /// Answers with this, with its own status, which [`Answer::with_status`] sets. A redirect it makes, a `3xx` with a
    /// `Location`, is checked as [`Redirect`](Self::Redirect)'s URL is (#374): refused, it is logged, and the failure's
    /// own answer goes.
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

/// A listener of the application's sessions: see [Sessions](self#sessions).
///
/// Its methods run in the request that did what they tell, once the session was written, or in the
/// [sweep](crate::App::sweep_sessions) of the sessions that ended on their own. They are not `async`, and a request
/// waits for them: they should be short, and leave what takes time, such as a write to a database, to a task of its
/// own, in [`current::scope`](crate::current::scope) when it reads the request. A panic is caught and logged, and the
/// other listeners still hear.
///
/// ```
/// use std::sync::Arc;
/// use std::sync::atomic::{AtomicI64, Ordering};
///
/// use bails::App;
/// use bails::lifecycle::{SessionEnd, SessionEvent, SessionListener};
///
/// /// How many sessions the store keeps.
/// #[derive(Clone, Default)]
/// struct Live(Arc<AtomicI64>);
///
/// impl SessionListener for Live {
///     fn created(&self, _session: &SessionEvent<'_>) {
///         self.0.fetch_add(1, Ordering::Relaxed);
///     }
///
///     fn ended(&self, session: &SessionEvent<'_>, end: SessionEnd) {
///         self.0.fetch_sub(1, Ordering::Relaxed);
///         tracing::info!(session = %session.key(), ?end, "session ended");
///     }
/// }
///
/// let live = Live::default();
/// let app = App::builder().session_listener(live.clone()).build();
/// ```
pub trait SessionListener: Send + Sync + 'static {
    /// The store kept the session for the first time: it holds something other than its default, as a login's user,
    /// a language the user chose or the calls kept for the next page. A visitor who keeps nothing in the session is
    /// never told of, nor is their session's end.
    fn created(&self, session: &SessionEvent<'_>) {
        let _ = session;
    }

    /// A login gave the session a new id, with what it keeps
    /// ([`EventContext::renew_session`](crate::EventContext::renew_session)): `previous` is the key of its id before,
    /// and [`SessionEvent::key`] the new one.
    fn renewed(&self, session: &SessionEvent<'_>, previous: &SessionKey) {
        let _ = (session, previous);
    }

    /// The session keeps another language than it did, as the user chose
    /// ([`EventContext::set_language`](crate::EventContext::set_language)), or none.
    fn language_changed(&self, session: &SessionEvent<'_>) {
        let _ = session;
    }

    /// The session ended, as `end` says: once per session, on the server that ended it.
    fn ended(&self, session: &SessionEvent<'_>, end: SessionEnd) {
        let _ = (session, end);
    }
}

/// Why a session ended: see [`SessionListener::ended`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SessionEnd {
    /// A logout ended it ([`EventContext::end_session`](crate::EventContext::end_session)).
    Logout,
    /// Its time ran out: it was idle for longer than its idle timeout, or lived for longer than its absolute one.
    Expired,
    /// The store let it go before its time, to keep within a limit of its own, as a full
    /// [`MemorySessionStore`](crate::MemorySessionStore) does.
    Evicted,
    /// The application ended it, from outside the session ([`App::end_session`], #1876), as an administrator does.
    Revoked,
    /// Its record no longer reads, as after a change of the application's type of session data: the browser's next
    /// request starts a new session.
    Unreadable,
}

impl From<Forgotten> for SessionEnd {
    fn from(forgotten: Forgotten) -> Self {
        match forgotten {
            Forgotten::Evicted => Self::Evicted,
            _ => Self::Expired,
        }
    }
}

/// A session a [`SessionListener`] hears of: its key, never its id, and what it keeps.
pub struct SessionEvent<'a> {
    key: SessionKey,
    language: Option<Language>,
    /// The encoded data; `None` for a session that ended.
    data: Option<KeptData>,
    types: &'a SessionTypes,
    extensions: Option<&'a Extensions>,
}

impl<'a> SessionEvent<'a> {
    pub(crate) fn new(key: SessionKey, types: &'a SessionTypes, extensions: Option<&'a Extensions>) -> Self {
        Self {
            key,
            language: None,
            data: None,
            types,
            extensions,
        }
    }

    /// The session as its store keeps it now, from its record `saved`.
    pub(crate) fn saved(mut self, saved: Option<&[u8]>) -> Self {
        if let Some((language, data)) = saved.and_then(session::saved_parts) {
            self.language = language;
            self.data = Some(data);
        }
        self
    }

    /// The session's key, as [`PageContext::session_key`](crate::PageContext::session_key) gives it (#66): a keyed
    /// hash of its id, the same for the whole session and another once a login renews it, or the application's
    /// [secret](crate::AppBuilder::secret) changes. It names the session in logs and counts; unlike the id, it does
    /// not let anyone act as the session.
    pub fn key(&self) -> &SessionKey {
        &self.key
    }

    /// The language the session keeps, as the user chose it; `None` when the user chose none, and for a session that
    /// ended.
    pub fn language(&self) -> Option<&Language> {
        self.language.as_ref()
    }

    /// What the session keeps, of the type `S` of the application ([`AppBuilder::session`](crate::AppBuilder::session)) or
    /// of a module ([`AppBuilder::module_session`](crate::AppBuilder::module_session)), decoded when asked; `None` for a
    /// session that ended, which keeps nothing any longer, and for any other type.
    pub fn data<S: SessionData>(&self) -> Option<S> {
        let owner = self.types.owner::<S>().ok()?;
        session::decode_data(self.data.as_ref()?.of(owner))
    }

    /// The value of type `T` in the extensions of the request that did what the listener hears, as a request
    /// listener's `begun` or a `tower` layer put it there; `None` in the [sweep](crate::App::sweep_sessions), which
    /// no request runs.
    pub fn extension<T: Send + Sync + 'static>(&self) -> Option<&'a T> {
        self.extensions?.get()
    }
}

impl fmt::Debug for SessionEvent<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionEvent")
            .field("key", &self.key)
            .field("language", &self.language)
            .finish_non_exhaustive()
    }
}

/// A listener of the pages' connections for pushes to this server: see [Connections](self#connections).
///
/// Its methods run as the server takes or loses a connection, which waits for them: they are not `async`, and should be
/// short. They may push, with the application's [`Pusher`](crate::push::Pusher).
///
/// ```
/// use std::collections::HashMap;
/// use std::sync::{Arc, Mutex};
///
/// use bails::App;
/// use bails::lifecycle::{ConnectionEnd, ConnectionListener, PageConnection};
/// use bails::push::PageKey;
///
/// /// The pages that show the chat, on this server.
/// #[derive(Clone, Default)]
/// struct Present(Arc<Mutex<HashMap<PageKey, PageConnection>>>);
///
/// impl ConnectionListener for Present {
///     fn opened(&self, page: &PageConnection) {
///         if page.topics().iter().any(|topic| topic.as_str() == "chat") {
///             self.0.lock().unwrap().insert(page.page_key().clone(), page.clone());
///         }
///     }
///
///     fn ended(&self, page: &PageConnection, _end: ConnectionEnd) {
///         self.0.lock().unwrap().remove(page.page_key());
///     }
/// }
///
/// let present = Present::default();
/// let app = App::builder().connection_listener(present.clone()).build();
/// ```
pub trait ConnectionListener: Send + Sync + 'static {
    /// A page connected to this server, once the [access rule](crate::access#pushes) allowed it.
    fn opened(&self, page: &PageConnection) {
        let _ = page;
    }

    /// The page connected again with other topics than `previous`, those it had; [`PageConnection::topics`] are the new
    /// ones.
    fn topics_changed(&self, page: &PageConnection, previous: &[Topic]) {
        let _ = (page, previous);
    }

    /// The page is connected no longer, as `end` says: once for each [`opened`](Self::opened).
    fn ended(&self, page: &PageConnection, end: ConnectionEnd) {
        let _ = (page, end);
    }
}

/// Why a page is connected no longer: see [`ConnectionListener::ended`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ConnectionEnd {
    /// The browser closed the page or went to another, or its connection broke, and it did not connect again within the
    /// application's [`push_grace`](crate::AppBuilder::push_grace), or within 2 seconds where the browser said that it left
    /// the page.
    Left,
    /// Its session ended, or a login gave it a new key, under which its pages connect again.
    SessionEnded,
    /// The [access rule](crate::access#pushes) no longer allows it.
    Refused,
    /// The session has more pages connected than its [limit](crate::AppBuilder::push_limits), and this was the oldest.
    Limit,
    /// The application sent it a push that ends its connection ([`Push::end`](field@crate::push::Push::end)).
    Pushed,
    /// The application [stopped](App::stop); the page may connect to another server.
    Stopped,
}

/// A page's connection for pushes, as a [`ConnectionListener`] hears it and
/// [`Pusher::connections`](crate::push::Pusher::connections) gives it. A clone is cheap.
#[derive(Clone)]
pub struct PageConnection {
    session: SessionKey,
    page: PageKey,
    type_id: TypeId,
    name: &'static str,
    route: Arc<str>,
    topics: Arc<[Topic]>,
    socket: bool,
    since: SystemTime,
    opening: Arc<Opening>,
}

/// What a page's connection was opened with (#1880).
pub(crate) struct Opening {
    /// The page's parameters, URL-encoded, of the state its subscriptions were rendered with.
    params: Option<String>,
    types: SessionTypes,
    data: KeptData,
    client: Option<IpAddr>,
}

impl Opening {
    pub(crate) fn new(params: Option<String>, (types, data): (SessionTypes, KeptData), client: Option<IpAddr>) -> Self {
        Self {
            params,
            types,
            data,
            client,
        }
    }
}

impl PageConnection {
    /// Of the page `page` of `session`, of the type and the route of `mounted`; its `topics` are sorted.
    pub(crate) fn new(
        session: SessionKey,
        page: PageKey,
        mounted: (TypeId, &'static str, Arc<str>),
        topics: Arc<[Topic]>,
        socket: bool,
        opening: Opening,
    ) -> Self {
        let (type_id, name, route) = mounted;
        Self {
            session,
            page,
            type_id,
            name,
            route,
            topics,
            socket,
            since: system_now(),
            opening: Arc::new(opening),
        }
    }

    /// The key of the page's session, as [`PageContext::session_key`](crate::PageContext::session_key) gives it.
    pub fn session_key(&self) -> &SessionKey {
        &self.session
    }

    /// The key of the page, one tab's, which a [`Pusher`](crate::push::Pusher) pushes to it by.
    pub fn page_key(&self) -> &PageKey {
        &self.page
    }

    /// The name of the page's type: `shop::OrderPage`.
    pub fn page(&self) -> &'static str {
        self.name
    }

    /// Whether the page is a `P`.
    pub fn is<P: DataPage>(&self) -> bool {
        self.type_id == TypeId::of::<P>()
    }

    /// The path the page is mounted at, as written: `/orders/{id}`.
    pub fn route(&self) -> &str {
        &self.route
    }

    /// The page's parameters, those [`DataPage::params`] gives for its state: which room `/room/{id}` is. `None` when the
    /// page is no `P`, or gives none, as one does by default whose parameters it needs only in its `init`.
    ///
    /// They are those of the state its subscriptions were rendered with: an event that changes the parameters and renders
    /// no subscription again leaves them as they were.
    pub fn params<P: DataPage>(&self) -> Option<P::Params> {
        let params = self.opening.params.as_deref().filter(|_| self.is::<P>())?;
        encoded_params_at(&self.route, params).ok()
    }

    /// What the page's session kept as the page connected, of the type `S` of the application
    /// ([`AppBuilder::session`](crate::AppBuilder::session)) or of a module
    /// ([`AppBuilder::module_session`](crate::AppBuilder::module_session)), decoded when asked; `None` for any other
    /// type. What a request changes in the session later is not in it until the page connects again.
    pub fn session_data<S: SessionData>(&self) -> Option<S> {
        let owner = self.opening.types.owner::<S>().ok()?;
        session::decode_data(self.opening.data.of(owner))
    }

    /// The address of the client, its [`ClientAddress`](crate::app::ClientAddress), as the page last connected; `None`
    /// when the server's adapter gives none.
    pub fn client_address(&self) -> Option<IpAddr> {
        self.opening.client
    }

    /// When the page connected. Where a [`ConnectionListener`] hears the connections, one that comes back within the
    /// application's [`push_grace`](crate::AppBuilder::push_grace) keeps the time it first did.
    pub fn since(&self) -> SystemTime {
        self.since
    }

    /// Takes the time of `before`, the same page's connection until now.
    pub(crate) fn keep_since(&mut self, before: &Self) {
        self.since = before.since;
    }

    /// The topics the page subscribes to, sorted.
    pub fn topics(&self) -> &[Topic] {
        &self.topics
    }

    pub(crate) fn shared_topics(&self) -> Arc<[Topic]> {
        Arc::clone(&self.topics)
    }

    /// Whether it is connected by [WebSocket](crate::socket), not by server-sent events; as it ends, whether it last
    /// was.
    pub fn over_socket(&self) -> bool {
        self.socket
    }
}

impl fmt::Debug for PageConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PageConnection")
            .field("session", &self.session)
            .field("page", &self.name)
            .field("route", &self.route)
            .field("topics", &self.topics)
            .field("over_socket", &self.socket)
            .field("since", &self.since)
            .finish_non_exhaustive()
    }
}

/// A listener of the application's start and stop: see [The application](self#the-application).
pub trait ApplicationListener: Send + Sync + 'static {
    /// The application was built: it runs at the end of [`AppBuilder::build`](crate::AppBuilder::build), before the
    /// application answers anything.
    fn started(&self, app: &App) {
        let _ = app;
    }

    /// The application stops ([`App::stop`]), once the server answers no more requests: the place to flush queues
    /// and close pools. It runs once, within the application's
    /// [`stop_timeout`](crate::AppBuilder::stop_timeout); an error is logged, and the listeners after it still run.
    fn stopping<'a>(&'a self, app: &'a App) -> BoxFuture<'a, Result<()>> {
        let _ = app;
        Box::pin(ready(Ok(())))
    }
}

/// A listener of the application's pages: see [Pages](self#pages).
///
/// Its guards, [`making`](Self::making), [`reopening`](Self::reopening) and [`handling`](Self::handling), run before
/// the work they guard, and may refuse it; the rest hear what was done, and cannot. Its methods are not `async`, and
/// the request waits for them.
pub trait PageListener: Send + Sync + 'static {
    /// A fresh visit is about to make a page, before its [`init`](crate::DataPage::init) runs. An error refuses it,
    /// answered as the error's kind, [`Error::forbidden`] as a rule: nothing runs, and nothing is kept.
    fn making(&self, page: &PageStart<'_>) -> Result<()> {
        let _ = page;
        Ok(())
    }

    /// A fresh visit made a page: after its `init` and its `load`, before its first version is saved.
    fn made(&self, page: &PageInfo<'_>) {
        let _ = page;
    }

    /// A stored version of a page is about to be shown again, as by a reload, the back button or the redirect after an
    /// event (#266), before its data are loaded: `page` is the version, with its state as it was stored. An error
    /// refuses it, answered as the error's kind, [`Error::forbidden`] as a rule: nothing is loaded or rendered. So a
    /// page made while its user was allowed shows nothing once the application stops allowing them, as after a role
    /// was taken away. Renewing the session when the user's rights change, with
    /// [`EventContext::renew_session`](crate::EventContext::renew_session), leaves its pages behind too, and is the
    /// usual way.
    /// Events and component resources have [`handling`](Self::handling).
    fn reopening(&self, page: &PageInfo<'_>) -> Result<()> {
        let _ = page;
        Ok(())
    }

    /// A stored version of a page was opened, and its data loaded: shown again, as by a reload or the back button, or
    /// for an event or a component's resource.
    fn loaded(&self, page: &PageInfo<'_>) {
        let _ = page;
    }

    /// An event is about to run its handler, or a component its resource, on `page`: once the component was found,
    /// shown and enabled, before the event spends its render (#176). An error refuses it, answered as the error's
    /// kind, [`Error::forbidden`] as a rule: no handler runs, nothing is kept, and a render the event had not spent
    /// stays for the next.
    fn handling(&self, page: &PageInfo<'_>, event: &EventInfo<'_>) -> Result<()> {
        let _ = (page, event);
        Ok(())
    }

    /// An event's handler ran, and the listeners of what it announced (#185), before its version is saved: `page` is
    /// the version it made, and `changed` whether its state differs from the version it came from. An event that left
    /// the page's state as it was and told nothing, on a page that shows no message, makes no version when the store
    /// keeps the one it came from (#218): it is told once that one is kept, `page` is that version, and
    /// [`saved`](Self::saved) is not told.
    fn event_handled(&self, page: &PageInfo<'_>, event: &EventInfo<'_>, changed: bool) {
        let _ = (page, event, changed);
    }

    /// A version of a page was saved: a fresh visit's, an event's, or a component resource's `POST`'s; not the version
    /// an event left as it was, which the store keeps (#218).
    fn saved(&self, page: &PageInfo<'_>) {
        let _ = page;
    }

    /// A page starts to render, whole or in an Ajax answer.
    fn render_started(&self, page: &PageInfo<'_>, rendered: Rendered) {
        let _ = (page, rendered);
    }

    /// A page rendered, whole or in an Ajax answer.
    fn render_finished(&self, page: &PageInfo<'_>, rendered: Rendered) {
        let _ = (page, rendered);
    }

    /// A request for a version of a page found it gone: expired, evicted, or of a session that ended. The browser gets
    /// the "page expired" page, or reloads.
    fn expired(&self, page: &PageStart<'_>) {
        let _ = page;
    }
}

/// What a page renders: see [`PageListener::render_started`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Rendered {
    /// The whole page.
    Page,
    /// The components an Ajax answer updates.
    Ajax,
}

/// A page that is not made yet, or whose state is gone, as a [`PageListener`] sees it: its type, its route and the
/// request.
pub struct PageStart<'a> {
    page: &'static str,
    type_id: TypeId,
    route: &'a str,
    params: Option<&'a (dyn Any + Send)>,
    extensions: &'a Extensions,
}

impl<'a> PageStart<'a> {
    pub(crate) fn new(
        page: (&'static str, TypeId),
        route: &'a str,
        params: Option<&'a (dyn Any + Send)>,
        extensions: &'a Extensions,
    ) -> Self {
        Self {
            page: page.0,
            type_id: page.1,
            route,
            params,
            extensions,
        }
    }

    /// The name of the page's type, for logs.
    pub fn page(&self) -> &'static str {
        self.page
    }

    /// Whether the page is a `P`.
    pub fn is<P: DataPage>(&self) -> bool {
        self.type_id == TypeId::of::<P>()
    }

    /// The path the page is mounted at, as written: `/customers/{id}`.
    pub fn route(&self) -> &'a str {
        self.route
    }

    /// The parameters of the URL of a page of type `P`, as its `init` gets them; `None` for a page of another type,
    /// and for a page whose state is gone.
    pub fn params<P: DataPage>(&self) -> Option<&'a P::Params> {
        self.params.filter(|_| self.is::<P>())?.downcast_ref()
    }

    /// The value of type `T` in the request's extensions.
    pub fn extension<T: Send + Sync + 'static>(&self) -> Option<&'a T> {
        self.extensions.get()
    }
}

impl fmt::Debug for PageStart<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PageStart")
            .field("page", &self.page)
            .field("route", &self.route)
            .finish_non_exhaustive()
    }
}

/// A page as a [`PageListener`] sees it: its type, its route, its instance and version, the request, and its state
/// only to a listener that names the page's type.
pub struct PageInfo<'a> {
    start: PageStart<'a>,
    instance: InstanceId,
    version: u32,
    state: &'a (dyn Any + Send + Sync),
}

impl<'a> PageInfo<'a> {
    pub(crate) fn new<P: DataPage>(
        route: &'a str,
        key: (InstanceId, u32),
        state: &'a P::State,
        extensions: &'a Extensions,
    ) -> Self {
        Self {
            start: PageStart::new((type_name::<P>(), TypeId::of::<P>()), route, None, extensions),
            instance: key.0,
            version: key.1,
            state,
        }
    }

    /// The name of the page's type, for logs.
    pub fn page(&self) -> &'static str {
        self.start.page()
    }

    /// Whether the page is a `P`.
    pub fn is<P: DataPage>(&self) -> bool {
        self.start.is::<P>()
    }

    /// The path the page is mounted at, as written: `/customers/{id}`.
    pub fn route(&self) -> &'a str {
        self.start.route()
    }

    /// The page's instance: one for each fresh visit, kept by its versions.
    pub fn instance(&self) -> InstanceId {
        self.instance
    }

    /// The number of the version of the page's state: 0 for a fresh visit's. With a store that keeps the state in the
    /// page, as a [`SealedStore`](crate::SealedStore), two versions of one instance may share a number, as when two
    /// servers make them (#198): it names no version alone.
    pub fn version(&self) -> u32 {
        self.version
    }

    /// The state of a page of type `P`; `None` for a page of another type, so a listener sees the state only of the
    /// pages it knows.
    pub fn state<P: DataPage>(&self) -> Option<&'a P::State> {
        if !self.is::<P>() {
            return None;
        }
        self.state.downcast_ref()
    }

    /// The value of type `T` in the request's extensions.
    pub fn extension<T: Send + Sync + 'static>(&self) -> Option<&'a T> {
        self.start.extension()
    }
}

impl fmt::Debug for PageInfo<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PageInfo")
            .field("page", &self.start.page)
            .field("route", &self.start.route)
            .field("instance", &self.instance)
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

/// An event, or a request for a component's resource, as a [`PageListener`] sees it.
#[derive(Debug)]
pub struct EventInfo<'a> {
    component: &'a ComponentPath,
    name: &'a str,
    resource: bool,
}

impl<'a> EventInfo<'a> {
    pub(crate) fn new(component: &'a ComponentPath, name: &'a str, resource: bool) -> Self {
        Self {
            component,
            name,
            resource,
        }
    }

    /// The path of the component the event is for.
    pub fn component(&self) -> &'a ComponentPath {
        self.component
    }

    /// The event's name, `click`, or the resource's (#27).
    pub fn name(&self) -> &'a str {
        self.name
    }

    /// Whether it is a request for the component's resource rather than an event.
    pub fn is_resource(&self) -> bool {
        self.resource
    }
}

/// A listener of the rendering of the application's components: see [Rendering](self#rendering).
///
/// It hears each component start and finish rendering, and may change the start tag of each component's element, as
/// Wicket's `IOnComponentTagListener` does. Its methods are not `async`, and the render waits for them: a few
/// comparisons and a write, as a `data-testid` from the component's path, cost little; what takes longer goes to a
/// task of its own.
pub trait ComponentListener: Send + Sync + 'static {
    /// A visible component starts to render, in a whole page or an Ajax answer, before its head items and its
    /// element.
    fn render_started(&self, component: &ComponentInfo<'_>) {
        let _ = component;
    }

    /// A visible component rendered, or failed to: its element and the components in it are written.
    fn render_finished(&self, component: &ComponentInfo<'_>) {
        let _ = component;
    }

    /// The start tag of `component`'s element is about to be written, with its attributes from the markup, the
    /// component and its behaviors, which `tag` reads and changes. Bails keeps some of them: see
    /// [`ComponentTag`].
    fn tag(&self, component: &ComponentInfo<'_>, tag: &mut ComponentTag<'_>) {
        let _ = (component, tag);
    }
}

/// A listener of the configure step of the application's components (#1589): see [Configuring](self#configuring).
///
/// Its method is not `async`, and the request waits for it, for every component: a few comparisons cost little.
pub trait ConfigureListener: Send + Sync + 'static {
    /// `component` was configured, and `step` may hide or disable it.
    fn configuring(&self, component: &ComponentInfo<'_>, step: &mut Configuring<'_>);
}

/// A component's configure step, as a [`ConfigureListener`] reads and restricts it (#1589).
#[derive(Debug)]
pub struct Configuring<'a>(&'a mut Configure);

impl<'a> Configuring<'a> {
    pub(crate) fn new(configure: &'a mut Configure) -> Self {
        Self(configure)
    }

    /// Whether the component is visible, by itself and the listeners before.
    pub fn is_visible(&self) -> bool {
        self.0.is_visible()
    }

    /// Whether the component is enabled, by itself and the listeners before.
    pub fn is_enabled(&self) -> bool {
        self.0.is_enabled()
    }

    /// Hides the component, and those inside it: they do not render, and take no events.
    pub fn hide(&mut self) {
        self.0.set_visible(false);
    }

    /// Disables the component, and those inside it: they render, and take no events.
    pub fn disable(&mut self) {
        self.0.set_enabled(false);
    }
}

/// A component being rendered or configured, as a [`ComponentListener`] or a [`ConfigureListener`] sees it: its path,
/// its type and the application's mode, never its state.
#[derive(Debug)]
pub struct ComponentInfo<'a> {
    path: &'a ComponentPath,
    component: &'static str,
    mode: Mode,
}

impl<'a> ComponentInfo<'a> {
    pub(crate) fn new(path: &'a ComponentPath, component: &'static str, mode: Mode) -> Self {
        Self { path, component, mode }
    }

    /// The component's path in its page.
    pub fn path(&self) -> &'a ComponentPath {
        self.path
    }

    /// The `id` Bails gives the component's element, unless its markup gives one of its own. The element carries it
    /// only when it needs one (#140), as [`ComponentExt::with_markup_id`](crate::ComponentExt::with_markup_id) says.
    pub fn markup_id(&self) -> String {
        self.path.markup_id()
    }

    /// The name of the component's type, as [`Component::type_name`](crate::Component::type_name) gives it:
    /// `bails::components::Label<…>`. For a component with behaviors, the type it decorates.
    pub fn component(&self) -> &'static str {
        self.component
    }

    /// The application's mode: [`Mode::Development`] for a debug attribute that users never see.
    pub fn mode(&self) -> Mode {
        self.mode
    }
}

/// The start tag of a component's element, as a [`ComponentListener`] reads and changes it (#181).
///
/// It reads every attribute. It changes those of the markup, of the component and of its behaviors, but not:
///
/// - those Bails writes itself on the tag: the event URLs, as a form's `action` and `data-bails-on-submit` or a
///   link's `href`, a form's `method` and `enctype`, a form control's `name`, a button's `formaction`, and the Ajax
///   attributes (#186);
/// - `id`, `nonce`, `style`, `srcdoc`, the event handlers `on…`, and the names of Bails, `data-bails-…` and
///   `bails:…`;
/// - what drives another attribute, sends the page elsewhere or opens a frame: `to`, `from`, `values`, `by` and
///   `attributeName` of an SVG `<animate>`, `<set>`, `<animateMotion>` or `<animateTransform>`, a `<meta>`'s `content`
///   and `http-equiv`, a `<base>`'s `href`, and an `<iframe>`'s `sandbox` and `allow`.
///
/// A URL it writes into `href`, `src`, `action`, `formaction`, `poster`, `xlink:href`, `cite`, `data`, `background`,
/// `srcset`, `imagesrcset` or `ping` has a scheme of `http` or `https`, with a host and no user name, of `mailto` or
/// `tel`, or none, and no space, control character or backslash; a `data:` URL only of an `image/` type, for an
/// image's `src` or `srcset` or a video's `poster`. So a listener never turns an attribute into code.
///
/// A change it may not make fails the render in [`Mode::Development`], with an error that names the listener and the
/// attribute, and is left out in [`Mode::Production`], with a warning that names them; neither has the value.
pub struct ComponentTag<'a> {
    element: &'a str,
    attributes: &'a [(Cow<'static, str>, Option<Cow<'static, str>>)],
    /// The attributes Bails wrote on the tag.
    owned: &'a [Cow<'static, str>],
    changes: Vec<(Cow<'static, str>, ChangeKind)>,
    refused: Vec<(Cow<'static, str>, &'static str)>,
}

impl<'a> ComponentTag<'a> {
    pub(crate) fn new(
        element: &'a str,
        attributes: &'a [(Cow<'static, str>, Option<Cow<'static, str>>)],
        owned: &'a [Cow<'static, str>],
    ) -> Self {
        Self {
            element,
            attributes,
            owned,
            changes: Vec::new(),
            refused: Vec::new(),
        }
    }

    /// The element's name: `a`, `input`; `div` for a form inside another one (#142).
    pub fn element(&self) -> &str {
        self.element
    }

    /// The value of the attribute `name`, as the browser reads it, with the changes of the listeners before and this
    /// one's: empty for an attribute without a value, as `disabled`; `None` when the tag has no such attribute.
    pub fn attribute(&self, name: &str) -> Option<String> {
        self.escaped(name)
            .map(|value| value.as_deref().map(unescape).unwrap_or_default())
    }

    /// Sets the attribute `name` to `value`, which Bails escapes.
    pub fn set(&mut self, name: impl Into<Cow<'static, str>>, value: &str) -> &mut Self {
        self.change(name.into(), ChangeKind::Set(Some(escape(value))))
    }

    /// Sets the attribute `name` without a value: `hidden`.
    pub fn set_flag(&mut self, name: impl Into<Cow<'static, str>>) -> &mut Self {
        self.change(name.into(), ChangeKind::Set(None))
    }

    /// Appends `value`, which Bails escapes, to the attribute `name`, after `separator`; sets it when the tag has no
    /// such attribute. For classes: `append("class", "tracked", " ")`.
    pub fn append(&mut self, name: impl Into<Cow<'static, str>>, value: &str, separator: &'static str) -> &mut Self {
        self.change(name.into(), ChangeKind::Append(escape(value), separator))
    }

    /// Removes the attribute `name`.
    pub fn remove(&mut self, name: impl Into<Cow<'static, str>>) -> &mut Self {
        self.change(name.into(), ChangeKind::Remove)
    }

    /// The changes made, and those refused with why.
    #[expect(clippy::type_complexity, reason = "a pair of lists, read once")]
    pub(crate) fn into_parts(
        self,
    ) -> (
        Vec<(Cow<'static, str>, ChangeKind)>,
        Vec<(Cow<'static, str>, &'static str)>,
    ) {
        (self.changes, self.refused)
    }

    fn change(&mut self, name: Cow<'static, str>, kind: ChangeKind) -> &mut Self {
        match self.check(&name, &kind) {
            Ok(()) => self.changes.push((name, kind)),
            Err(reason) => self.refused.push((name, reason)),
        }
        self
    }

    /// The value of the attribute `name`, escaped, with the changes made: `Some(None)` for one without a value.
    fn escaped(&self, name: &str) -> Option<Option<Cow<'_, str>>> {
        let mut value = self
            .attributes
            .iter()
            .find(|(own, _)| own.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_deref().map(Cow::Borrowed));
        for (_, kind) in self.changes.iter().filter(|(own, _)| own.eq_ignore_ascii_case(name)) {
            value = match kind {
                ChangeKind::Set(set) => Some(set.as_deref().map(Cow::Borrowed)),
                ChangeKind::Append(appended, separator) => Some(Some(match value.flatten() {
                    Some(old) if !old.is_empty() => Cow::Owned(format!("{old}{separator}{appended}")),
                    _ => Cow::Borrowed(appended.as_str()),
                })),
                ChangeKind::Class(names, on) => {
                    let classes = crate::component::with_classes(value.flatten().as_deref(), names, *on);
                    classes.map(|classes| Some(Cow::Owned(classes)))
                }
                ChangeKind::Remove => None,
            };
        }
        value
    }

    /// Whether the listener may make the change `kind` to the attribute `name`: why not when it may not.
    fn check(&self, name: &str, kind: &ChangeKind) -> std::result::Result<(), &'static str> {
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':' | b'.'))
        {
            return Err("it is not the name of an attribute");
        }
        let is = |other: &str| name.eq_ignore_ascii_case(other);
        let starts = |prefix: &str| name.len() >= prefix.len() && name[..prefix.len()].eq_ignore_ascii_case(prefix);
        if starts("on") {
            return Err("an event handler is code");
        }
        if is("style") || is("srcdoc") {
            return Err("it is code, which the page's policy refuses");
        }
        if is("id") || is("nonce") || starts("data-bails") || starts("bails:") {
            return Err("Bails writes it");
        }
        if self.owned.iter().any(|owned| is(owned)) || (is("enctype") && self.element.eq_ignore_ascii_case("form")) {
            return Err("Bails wrote it on this tag");
        }
        if let Some(reason) = element_kept(self.element, name) {
            return Err(reason);
        }
        if url_attribute(self.element, name).is_none() {
            return Ok(());
        }
        let value = match kind {
            ChangeKind::Set(Some(value)) => unescape(value),
            ChangeKind::Append(appended, separator) => match self.escaped(name).flatten() {
                Some(old) if !old.is_empty() => unescape(&format!("{old}{separator}{appended}")),
                _ => unescape(appended),
            },
            ChangeKind::Set(None) | ChangeKind::Class(..) | ChangeKind::Remove => return Ok(()),
        };
        check_url_attribute(self.element, name, &value)
    }
}

impl fmt::Debug for ComponentTag<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ComponentTag")
            .field("element", &self.element)
            .finish_non_exhaustive()
    }
}

/// Checks the URLs in `value`, not escaped, when the attribute `name` of an `element` holds any: why not when one may be
/// code.
pub(crate) fn check_url_attribute(element: &str, name: &str, value: &str) -> std::result::Result<(), &'static str> {
    let Some((list, image)) = url_attribute(element, name) else {
        return Ok(());
    };
    match list {
        UrlList::One => check_attribute_url(value, image),
        UrlList::Spaces => value
            .split_ascii_whitespace()
            .try_for_each(|url| check_attribute_url(url, image)),
        UrlList::Srcset => srcset_urls(value)
            .into_iter()
            .try_for_each(|url| check_attribute_url(url, image)),
    }
}

/// How an attribute holds URLs.
enum UrlList {
    One,
    /// Separated by spaces, as `ping`.
    Spaces,
    /// A `srcset`'s candidates.
    Srcset,
}

/// Why the attribute `name` of an `element` is kept whatever its value: what drives another attribute, sends the page
/// elsewhere or opens a frame, as a URL that is not in an attribute of URLs could.
fn element_kept(element: &str, name: &str) -> Option<&'static str> {
    let is = |other: &str| name.eq_ignore_ascii_case(other);
    let element_is = |names: &[&str]| names.iter().any(|other| element.eq_ignore_ascii_case(other));
    if element_is(&["animate", "set", "animatemotion", "animatetransform"])
        && (is("to") || is("from") || is("values") || is("by") || is("attributename"))
    {
        Some("on an SVG animation it can turn a link into code")
    } else if element_is(&["meta"]) && (is("content") || is("http-equiv")) {
        Some("on a `<meta>` it can send the page elsewhere")
    } else if element_is(&["base"]) && is("href") {
        Some("on a `<base>` it moves every relative URL of the page")
    } else if element_is(&["iframe"]) && (is("sandbox") || is("allow")) {
        Some("on an `<iframe>` it changes what the frame may do")
    } else {
        None
    }
}

/// Whether the attribute `name` of an `element` holds URLs, how, and whether they are an image's.
fn url_attribute(element: &str, name: &str) -> Option<(UrlList, bool)> {
    let name = name.to_ascii_lowercase();
    let list = match name.as_str() {
        "href" | "src" | "action" | "formaction" | "poster" | "xlink:href" | "cite" | "data" | "background" => {
            UrlList::One
        }
        "srcset" | "imagesrcset" => UrlList::Srcset,
        "ping" => UrlList::Spaces,
        _ => return None,
    };
    let element = element.to_ascii_lowercase();
    let image = matches!(
        (element.as_str(), name.as_str()),
        ("img" | "source", "src" | "srcset") | ("video", "poster") | ("input", "src") | ("link", "imagesrcset")
    );
    Some((list, image))
}

/// The URLs of the candidates of a `srcset`, as the browser reads them: each a run without spaces, its trailing
/// commas left out, followed by its descriptors up to the next comma.
fn srcset_urls(value: &str) -> Vec<&str> {
    let mut urls = Vec::new();
    let mut rest = value;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ',');
        if rest.is_empty() {
            return urls;
        }
        let end = rest.find(|c: char| c.is_ascii_whitespace()).unwrap_or(rest.len());
        let (url, after) = rest.split_at(end);
        rest = after;
        let trimmed = url.trim_end_matches(',');
        urls.push(trimmed);
        if trimmed.len() < url.len() {
            continue;
        }
        let mut depth = 0_usize;
        let mut cut = rest.len();
        for (at, c) in rest.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => {
                    cut = at + 1;
                    break;
                }
                _ => {}
            }
        }
        rest = &rest[cut..];
    }
}

/// Tells each of `listeners`, in order, with `tell`, about `component`: a panic is caught and logged, and the
/// listeners after it still hear. `forward` when the application forwards panics to the hook before Bails' (#156).
pub(crate) fn tell_components(
    listeners: &[Named<dyn ComponentListener>],
    forward: bool,
    component: &ComponentInfo<'_>,
    tell: impl Fn(&dyn ComponentListener, &ComponentInfo<'_>),
) {
    each_component_told(listeners, forward, component, &tell);
}

/// [`tell_components`], compiled once for every `tell` (#1256).
fn each_component_told(
    listeners: &[Named<dyn ComponentListener>],
    forward: bool,
    component: &ComponentInfo<'_>,
    tell: &dyn Fn(&dyn ComponentListener, &ComponentInfo<'_>),
) {
    for named in listeners {
        if let Err(panic) = panics::catch_now(|| tell(&*named.listener, component), forward) {
            tracing::error!(listener = named.name, "a component listener {panic}");
        }
    }
}

/// Tells each of `listeners`, in order, with `tell`, which hears what was done: a panic is caught and logged, and the
/// listeners after it still hear. `forward` when the application forwards panics to the hook before Bails' (#156).
pub(crate) fn tell_pages(listeners: &[Named<dyn PageListener>], forward: bool, tell: impl Fn(&dyn PageListener)) {
    each_page_told(listeners, forward, &tell);
}

/// [`tell_pages`], compiled once for every `tell` (#1256).
fn each_page_told(listeners: &[Named<dyn PageListener>], forward: bool, tell: &dyn Fn(&dyn PageListener)) {
    for named in listeners {
        if let Err(panic) = panics::catch_now(|| tell(&*named.listener), forward) {
            tracing::error!(listener = named.name, "a page listener {panic}");
        }
    }
}

/// Asks each of `listeners`, in order, with `ask`, a guard: the first error refuses, and the listeners after it are not
/// asked. A panic is the request's, answered with a `500`.
pub(crate) fn ask_pages(
    listeners: &[Named<dyn PageListener>],
    ask: impl Fn(&dyn PageListener) -> Result<()>,
) -> Result<()> {
    listeners.iter().try_for_each(|named| ask(&*named.listener))
}

/// A listener, with the name of its type, which the logs of its panics give.
pub(crate) struct Named<L: ?Sized> {
    pub(crate) name: &'static str,
    pub(crate) listener: Box<L>,
}

impl<L: ?Sized> Named<L> {
    pub(crate) fn new<T>(listener: Box<L>) -> Self {
        Self {
            name: type_name::<T>(),
            listener,
        }
    }
}

/// Tells each of `listeners`, in order, with `tell`: a panic is caught and logged, and the listeners after it still
/// hear. `forward` when the application forwards panics to the hook before Bails' (#156).
pub(crate) fn tell_sessions(
    listeners: &[Named<dyn SessionListener>],
    forward: bool,
    tell: impl Fn(&dyn SessionListener),
) {
    for named in listeners {
        if let Err(panic) = panics::catch_now(|| tell(&*named.listener), forward) {
            tracing::error!(listener = named.name, "a session listener {panic}");
        }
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
