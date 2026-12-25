//! Lazy panels (#771), as Wicket's `AjaxLazyLoadPanel`: a component whose content the browser loads by Ajax once the
//! page shows, with a spinner and a veil over its place meanwhile.
//!
//! A [`LazyPanel`] wraps a component at its own path. Whenever it renders, in the whole page or in an Ajax answer, it
//! writes the component's element with a placeholder inside: a spinner, a veil and a status text, the element
//! `aria-busy`, and the URL of its content in [`LAZY_ATTRIBUTE`]. The client asks for each placeholder's content as it
//! finds it, all of a page's at once: a `GET` of the page's URL with the version of the state it shows and
//! `r=<path>.bails-lazy`, which makes no version and spends no render (#176), so it never waits for the page's queue of
//! events nor holds it. The answer is the component rendered whole, as an Ajax update, which takes the placeholder's
//! place. When the page's version changed meanwhile, the client asks again for the new one. When the load fails, the
//! placeholder shows the failure text and a button that tries again.
//!
//! The component's data loads only for its content: what it reads while it renders is read by the request of its
//! content alone. Its events, its children and its resources are its own, as if it were not wrapped.
//!
//! A content that takes long, as a report computed in the background, is not worth a request that waits for it (#1588):
//! [`ready_when`](LazyPanel::ready_when) says whether it is ready, and while it is not, the placeholder stays and the
//! client asks again after an [interval](LazyPanel::ask_every). All the waiting panels of a page ask in one `GET`, at
//! the shortest of their intervals, which makes no version and does not renew the session; the content of each loads
//! once it is ready. It stops when the panel or the page goes, waits while the browser hides the page, and when the
//! asking fails, as once the session ended, the placeholders show the failure.
//! [`on_content_loaded`](LazyPanel::on_content_loaded) hears that a content came.
//!
//! The client styles the placeholder through the CSSOM: no inline style or script is written. The spinner turns
//! unless the user prefers reduced motion. A page restyles it with `!important` on the classes `bails-lazy`,
//! `bails-lazy-veil`, `bails-lazy-spinner` and `bails-lazy-status`.
//!
//! ```
//! use bails::{Container, LazyPanel, Spinner};
//!
//! // `<div bails:id="report">` shows a spinner, then the report.
//! let report: LazyPanel<Container<()>> = LazyPanel::new(Container::empty())
//!     .spinner(Spinner::Dots)
//!     .loading_text("Loading the report…");
//! ```
//!
//! Without the JavaScript client, the placeholder stays.

use std::borrow::Cow;
use std::time::Duration;

use crate::ajax::SHORTEST_TIMER_INTERVAL;
use crate::asset::Asset;
use crate::component::Child;
use crate::form::{FeedbackPanel, FormPart};
use crate::{
    Announcement, Answer, BoxFuture, Component, ComponentExt, Decorated, Event, EventContext, Given, Head, Markup,
    PageContext, Params, RenderContext, ResourceBody, ResourceContext, Result,
};

/// The attribute of a lazy panel's placeholder that holds the URL of its content: `data-bails-lazy`.
pub const LAZY_ATTRIBUTE: &str = "data-bails-lazy";

/// The hidden input of a placeholder in a form, which names the panel whose fields a submit leaves as they are (#779).
pub const LAZY_FIELD: &str = "bails-lazy";

/// The name of the resource of a lazy panel's content, Bails' own: `bails-lazy`.
pub const LAZY_RESOURCE: &str = "bails-lazy";

/// The attribute of a placeholder that holds the text it shows when its content failed to load.
pub const LAZY_FAILURE_ATTRIBUTE: &str = "data-bails-lazy-failure";

/// The attribute of a placeholder that holds the text of the button that tries again.
pub const LAZY_RETRY_ATTRIBUTE: &str = "data-bails-lazy-retry";

/// The attribute of a placeholder that names its [`Spinner`].
pub const LAZY_SPINNER_ATTRIBUTE: &str = "data-bails-lazy-spinner";

/// The attribute of a placeholder that holds the milliseconds before its veil and spinner show (#800); without it,
/// 300.
pub const LAZY_DELAY_ATTRIBUTE: &str = "data-bails-lazy-delay";

/// The attribute of a placeholder whose content is not ready yet (#1588): the milliseconds after which the client asks
/// again whether it is.
pub const LAZY_WAIT_ATTRIBUTE: &str = "data-bails-lazy-wait";

/// The name of the resource that says which of a page's lazy panels have their content ready (#1588), Bails' own.
pub const LAZY_READY_RESOURCE: &str = "bails-lazy-ready";

/// The query parameter that names each further panel a request for [`LAZY_READY_RESOURCE`] asks for.
pub const LAZY_READY_FIELD: &str = "bails-lazy";

/// How many panels a request for [`LAZY_READY_RESOURCE`] asks for at most; the client asks for the others next.
pub const LAZY_READY_PANELS: usize = 100;

/// How often the client asks whether a content is ready, unless [`LazyPanel::ask_every`] says otherwise.
pub const DEFAULT_LAZY_INTERVAL: Duration = Duration::from_secs(1);

/// The event the client sends from a lazy panel's element once its content came (#1588).
pub const CONTENT_LOADED_EVENT: &str = "content-loaded";

/// The answer to a request for [`LAZY_READY_RESOURCE`]: the paths of the panels whose content is ready.
#[derive(serde::Serialize)]
pub(crate) struct ReadyPanels<'a> {
    pub(crate) ready: Vec<&'a str>,
}

/// Whether the content of a [`LazyPanel`] is ready (#1588): a function of the state and the request, or
/// [`AlwaysReady`].
pub trait ContentReady<S>: Send + Sync {
    /// Whether the content can be rendered now.
    fn is_ready(&self, state: &S, cx: &PageContext<'_>) -> bool;
}

/// The content of a [`LazyPanel`] that was given no [`ready_when`](LazyPanel::ready_when).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AlwaysReady;

impl<S> ContentReady<S> for AlwaysReady {
    fn is_ready(&self, _state: &S, _cx: &PageContext<'_>) -> bool {
        true
    }
}

impl<S, F> ContentReady<S> for F
where
    F: Fn(&S, &PageContext<'_>) -> bool + Send + Sync,
{
    fn is_ready(&self, state: &S, cx: &PageContext<'_>) -> bool {
        self(state, cx)
    }
}

/// The spinner of a [`LazyPanel`]'s placeholder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spinner {
    /// A turning ring. The default.
    #[default]
    Ring,
    /// Three dots that fade in turn.
    Dots,
    /// A bar that runs across.
    Bar,
}

impl Spinner {
    /// Its name, in [`LAZY_SPINNER_ATTRIBUTE`].
    pub fn name(self) -> &'static str {
        match self {
            Self::Ring => "ring",
            Self::Dots => "dots",
            Self::Bar => "bar",
        }
    }
}

/// The longest wait a browser's timer takes, in milliseconds.
const LONGEST_WAIT: u128 = 2_147_483_647;

/// A component whose content loads by Ajax once the page shows (#771): see the [module](self).
pub struct LazyPanel<C, R = AlwaysReady> {
    inner: C,
    ready: R,
    interval: Duration,
    spinner: Spinner,
    loading: Cow<'static, str>,
    failure: Cow<'static, str>,
    retry: Cow<'static, str>,
    styles: Vec<&'static Asset>,
    delay: Option<Duration>,
}

impl<C> LazyPanel<C> {
    /// `inner`, loaded lazily, with a [ring](Spinner::Ring) and English texts.
    pub fn new(inner: C) -> Self {
        Self {
            inner,
            ready: AlwaysReady,
            interval: DEFAULT_LAZY_INTERVAL,
            spinner: Spinner::default(),
            loading: Cow::Borrowed("Loading…"),
            failure: Cow::Borrowed("The content could not be loaded."),
            retry: Cow::Borrowed("Try again"),
            styles: Vec::new(),
            delay: None,
        }
    }
}

impl<C, R> LazyPanel<C, R> {
    /// The content loads only once `ready` gives `true` (#1588), as Wicket's `AjaxLazyLoadPanel.isContentReady`: until
    /// then the placeholder stays, and the client asks again [every so often](Self::ask_every). `ready` gets the
    /// page's state and what the page sees of the request.
    ///
    /// It runs whenever the panel renders or is asked for, after the page's own data loaded, so it answers at once
    /// from what is known: it does not wait for the content. Asking stores no change of the state, so the work that
    /// makes the content ready leaves its mark elsewhere, as in a cache or a table of jobs.
    ///
    /// ```
    /// use std::sync::atomic::{AtomicBool, Ordering};
    /// use std::time::Duration;
    ///
    /// use bails::{Label, LazyPanel, PageContext};
    ///
    /// static DONE: AtomicBool = AtomicBool::new(false);
    ///
    /// struct Report;
    ///
    /// let report = LazyPanel::new(Label::new(|_: &Report| "The report"))
    ///     .ready_when(|_: &Report, _: &PageContext<'_>| DONE.load(Ordering::Relaxed))
    ///     .ask_every(Duration::from_secs(5));
    /// ```
    pub fn ready_when<S, F>(self, ready: F) -> LazyPanel<C, F>
    where
        F: Fn(&S, &PageContext<'_>) -> bool + Send + Sync,
    {
        LazyPanel {
            inner: self.inner,
            ready,
            interval: self.interval,
            spinner: self.spinner,
            loading: self.loading,
            failure: self.failure,
            retry: self.retry,
            styles: self.styles,
            delay: self.delay,
        }
    }

    /// How often the client asks whether the content is [ready](Self::ready_when), [`DEFAULT_LAZY_INTERVAL`] unless
    /// set. The waiting panels of a page ask together, at the shortest of their intervals.
    ///
    /// # Panics
    ///
    /// When `interval` is shorter than [`SHORTEST_TIMER_INTERVAL`], as a [timer](crate::ajax::Timer)'s.
    pub fn ask_every(mut self, interval: Duration) -> Self {
        assert!(
            interval >= SHORTEST_TIMER_INTERVAL,
            "a lazy panel asks every {} ms at least, not every {} ms: each time is a request to the server",
            SHORTEST_TIMER_INTERVAL.as_millis(),
            interval.as_millis()
        );
        self.interval = interval;
        self
    }

    /// Runs `handler` once the content came and the page shows it (#1588), as Wicket's
    /// `AjaxLazyLoadPanel.onContentLoaded`: the client sends the event [`CONTENT_LOADED_EVENT`] from the panel's
    /// element, by Ajax as any other but without the veil, so the handler may change the state and
    /// [add](EventContext::add) components. It runs each time the content loads, as when the panel renders again: a
    /// handler that adds the panel itself loads it without end.
    ///
    /// ```
    /// use bails::{Handle, Label, LazyPanel};
    ///
    /// struct Page {
    ///     shown: bool,
    /// }
    ///
    /// let status = Handle::new(); // Given to the label of the status.
    /// let report = LazyPanel::new(Label::new(|_: &Page| "The report")).on_content_loaded(move |page: &mut Page, cx| {
    ///     page.shown = true;
    ///     cx.add(&status);
    /// });
    /// ```
    pub fn on_content_loaded<S, F>(self, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        Self: Component<S>,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.on(CONTENT_LOADED_EVENT, handler)
    }

    /// [`on_content_loaded`](Self::on_content_loaded) with a handler that gives a future: see
    /// [`handler`](crate::handler).
    pub fn on_content_loaded_async<S, F>(self, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        Self: Component<S>,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        self.on_async(CONTENT_LOADED_EVENT, handler)
    }

    /// Shows `spinner` while the content loads.
    pub fn spinner(mut self, spinner: Spinner) -> Self {
        self.spinner = spinner;
        self
    }

    /// Shows the veil and the spinner once the content took `delay` to load (#800), as the page's veil, so that a quick
    /// load flashes nothing: [`Veil::DEFAULT_DELAY`](crate::ajax::Veil::DEFAULT_DELAY) unless set, at most 999 999
    /// milliseconds, zero for at once.
    pub fn veil_delay(mut self, delay: Duration) -> Self {
        self.delay = Some(delay);
        self
    }

    /// The status text while the content loads, which assistive technologies read.
    pub fn loading_text(mut self, text: impl Into<Cow<'static, str>>) -> Self {
        self.loading = text.into();
        self
    }

    /// The text shown when the content failed to load.
    pub fn failure_text(mut self, text: impl Into<Cow<'static, str>>) -> Self {
        self.failure = text.into();
        self
    }

    /// The text of the button that tries again after a failure.
    pub fn retry_text(mut self, text: impl Into<Cow<'static, str>>) -> Self {
        self.retry = text.into();
        self
    }

    /// Asks for the style sheet `style`, which restyles the placeholder, as a theme does.
    pub fn style(mut self, style: &'static Asset) -> Self {
        self.styles.push(style);
        self
    }

    /// The component it loads.
    pub fn inner(&self) -> &C {
        &self.inner
    }
}

impl<C: crate::WithChildren, R> crate::WithChildren for LazyPanel<C, R> {
    type Children = C::Children;
}

impl<S, C: Component<S>, R: ContentReady<S>> Component<S> for LazyPanel<C, R> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if cx.loads_lazily() {
            return self.inner.render(markup, state, cx);
        }
        let url = cx.client_resource_url(LAZY_RESOURCE);
        cx.set_attribute(LAZY_ATTRIBUTE, &url);
        cx.set_attribute(LAZY_SPINNER_ATTRIBUTE, self.spinner.name());
        cx.set_attribute(LAZY_FAILURE_ATTRIBUTE, &self.failure);
        cx.set_attribute(LAZY_RETRY_ATTRIBUTE, &self.retry);
        if let Some(delay) = self.delay {
            cx.set_attribute(LAZY_DELAY_ATTRIBUTE, &delay.as_millis().min(999_999).to_string());
        }
        if cx.page_context().is_some_and(|page| !self.ready.is_ready(state, page)) {
            let wait = self.interval.as_millis().min(LONGEST_WAIT);
            cx.set_attribute(LAZY_WAIT_ATTRIBUTE, &wait.to_string());
        }
        cx.set_attribute("aria-busy", "true");
        cx.append_attribute("class", "bails-lazy", " ");
        cx.open_tag(markup);
        let out = cx.out();
        out.markup(r#"<span class="bails-lazy-veil" aria-hidden="true"><span class="bails-lazy-spinner">"#);
        if self.spinner == Spinner::Dots {
            out.markup("<span></span><span></span><span></span>");
        }
        out.markup(r#"</span></span><span class="bails-lazy-status" role="status">"#);
        out.text(&self.loading);
        out.markup("</span>");
        if cx.within_form() {
            let name = cx.field_name();
            let out = cx.out();
            out.markup(r#"<input type="hidden""#);
            out.attribute("name", LAZY_FIELD);
            out.attribute("value", &name);
            out.markup(">");
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn is_visible(&self, state: &S) -> bool {
        self.inner.is_visible(state)
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.inner.is_enabled(state)
    }

    fn is_required(&self, state: &S) -> bool {
        self.inner.is_required(state)
    }

    fn field_label(&self, state: &S) -> Option<crate::form::MessageText> {
        self.inner.field_label(state)
    }

    fn form_submitter(&self, event: &str) -> Option<crate::form::FormSubmitter<'_, S>> {
        self.inner.form_submitter(event)
    }

    /// Its content loads with it, in its own request.
    fn loaders(&self, state: &S, loads: &mut crate::load::Loads<'_>) {
        if loads.lazily() && loads.takes_content(|cx| self.ready.is_ready(state, cx)) {
            self.inner.loaders(state, loads);
        } else {
            loads.skip_children();
        }
    }

    fn hears_presence(&self) -> bool {
        self.inner.hears_presence()
    }

    fn row_presence(&self) -> Option<&dyn crate::hooks::RowPresence<S>> {
        self.inner.row_presence()
    }

    fn deaf() -> bool {
        C::deaf()
    }

    fn is_deaf(&self) -> bool {
        self.inner.is_deaf()
    }

    fn handleless() -> bool {
        C::handleless()
    }

    fn is_handleless(&self) -> bool {
        self.inner.is_handleless()
    }

    fn carries(&self, handle: crate::Handle) -> bool {
        self.inner.carries(handle)
    }

    fn timers(&self) -> usize {
        self.inner.timers()
    }

    fn presence(&self, state: &S, presence: crate::hooks::Presence, cx: &mut crate::hooks::HookContext<'_>) {
        self.inner.presence(state, presence, cx);
    }

    fn placeholder(&self) -> bool {
        self.inner.placeholder()
    }

    fn is_lazy(&self) -> bool {
        true
    }

    /// Its content takes its place by its id.
    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        self.inner.child(markup, state, id)
    }

    fn find_children<'a>(&'a self, markup: &'a Markup, state: &S, ids: &[&str]) -> Vec<Option<Child<'a, S>>> {
        self.inner.find_children(markup, state, ids)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.inner.for_each_child(markup, state, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.inner.child_ids(markup)
    }

    fn for_each_closed_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.inner.for_each_closed_child(markup, state, visit)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        self.inner.on_event(event, state, cx)
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        self.inner.on_announcement(announcement);
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        self.inner.on_resource(name, params, state, cx)
    }

    fn resource_body(&self, name: &str) -> ResourceBody {
        self.inner.resource_body(name)
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        for style in &self.styles {
            head.style(style.url());
        }
        self.inner.head(state, head)
    }

    fn control_id(&self, id: String) -> String {
        self.inner.control_id(id)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        self.inner.form_part()
    }

    fn feedback_panel(&self) -> Option<&FeedbackPanel> {
        self.inner.feedback_panel()
    }

    fn type_name(&self) -> &'static str {
        self.inner.type_name()
    }

    fn provide(&self, state: &S, given: &mut Given<'_>) {
        self.inner.provide(state, given);
    }
}
