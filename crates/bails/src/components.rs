//! The built-in components (#3): [`Label`], [`TrustedLabel`], [`Container`], [`Link`], [`PageLink`], [`ListView`] and
//! [`RepeatingView`] (#31), and [`ComponentExt`], which adds visibility, enabling, placeholders, attribute behaviors and
//! Ajax behaviors (#10) to any component.
//!
//! A panel, a reusable component with its own template, is a struct written by the `#[template]` macro (#2): see
//! [`Template`](crate::Template).

use std::any::TypeId;
use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt::Display;
use std::future::ready;

use bails_template::template::{CAPTION_TYPES, DEFAULT_CURRENT_CLASS, caption_types, takes_no_text, where_texts_go};

use crate::access::{Need, Needed, Shown};
use crate::ajax::{
    AjaxAttributes, CALL_LISTENERS_ATTRIBUTE, DOWNLOAD_FAILED_EVENT, DOWNLOADED_EVENT, EVENT_ATTRIBUTE_PREFIX,
    TIMER_ATTRIBUTE, TYPING_DEBOUNCE, Timer, timer_event, timer_number, timer_token,
};
use crate::behavior::{Behavior, Tag};
use crate::client_info::CLIENT_INFO_EVENT;
use crate::component::{ChangeKind, child_ids_of, child_of, for_each_child_of, no_such_event};
use crate::configure::Configure;
use crate::form::{FeedbackPanel, FormPart, MessageText};
use crate::format::{Date, DateTime, Month, Number};
use crate::handle::{Address, Named};
use crate::handler::{Awaited, EventHandler, KeepsClientInfo};
use crate::hooks::{HookContext, Presence, Stage};
use crate::html::escape_owned;
use crate::load::{Loader, Loads};
use crate::path::{find_each, key_search};
use crate::popup::{POPUP_ATTRIBUTE, POPUP_CLOSE_ATTRIBUTE, POPUP_CLOSED_ATTRIBUTE, Popup};
use crate::push::{DATA_FIELD, PUSH_ATTRIBUTE, PUSH_EVENT, TOPIC_FIELD, Topic, TopicOf};
use crate::{
    Announcement, Answer, Args, BoxFuture, Child, Children, Component, ComponentPath, Constant, DataPage,
    DownloadFailure, Error, ErrorKind, Event, EventContext, Head, Markup, Model, Params, RenderContext,
    ResourceContext, Result, Text, TrustedHtml, WithChildren,
};

pub(crate) fn needs_body(markup: &Markup, what: &str) -> Result<()> {
    if markup.has_body() {
        Ok(())
    } else {
        let name = markup.element().map_or("", |element| element.name());
        Err(Error::new(
            ErrorKind::Internal,
            format!(
                "{what} needs an element with a body, but <{name}> at {} has none",
                markup.location()
            ),
        ))
    }
}

/// Shows a model's value as text, escaped, in place of its element's body: a value with [`Display`]; a [`Text`] of the
/// bundles, in the page's language (#243); or a [`Number`], a [`Date`] or a [`DateTime`], in the page's locale (#244):
/// `Label::new(|order: &Order| Number::from(order.total).currency("USD"))`.
pub struct Label<M> {
    model: M,
    multi_line: bool,
    links: bool,
}

impl<M> Label<M> {
    /// A label showing `model`'s value: a closure over the state, a lens, or a [`Constant`].
    pub fn new(model: M) -> Self {
        Self {
            model,
            multi_line: false,
            links: false,
        }
    }

    /// Writes the lines of the text as they were typed (#494): each run of lines between blank lines a `<p>`, each line
    /// break inside one a `<br>`, every line escaped; `\r\n` and `\r` count as line breaks. A text without line
    /// breaks is one `<p>`, an empty one nothing.
    pub fn multi_line(mut self) -> Self {
        self.multi_line = true;
        self
    }

    /// Writes the `http` and `https` URLs and the email addresses of the text as links (#1135), as Wicket's
    /// `SmartLinkLabel`, everything escaped: for a text its users typed. The punctuation after one stays out of it, and
    /// a link to a site gets `rel="nofollow noopener noreferrer"`. The label's element is no `<a>` nor `<button>`,
    /// which hold no link.
    ///
    /// ```
    /// # use bails::Label;
    /// # struct Note { text: String }
    /// let text = Label::new(|note: &Note| note.text.clone()).multi_line().links();
    /// ```
    pub fn links(mut self) -> Self {
        self.links = true;
        self
    }

    fn write(&self, out: &mut crate::HtmlWriter, text: &str) {
        if self.links {
            crate::links::write(out, text);
        } else {
            out.text(text);
        }
    }
}

/// `text`'s paragraphs, each its lines: blank lines part paragraphs, and lines of blanks alone count as blank.
fn paragraphs(text: &str) -> Vec<Vec<&str>> {
    let mut paragraphs = Vec::new();
    let mut lines = Vec::new();
    for line in text.split("\r\n").flat_map(|line| line.split(['\r', '\n'])) {
        if line.trim().is_empty() {
            if !lines.is_empty() {
                paragraphs.push(std::mem::take(&mut lines));
            }
        } else {
            lines.push(line);
        }
    }
    if !lines.is_empty() {
        paragraphs.push(lines);
    }
    paragraphs
}

impl Label<()> {
    /// A label showing the text `key` of its component, with the arguments `args` reads from the state, in the
    /// language of each render (#243): `Label::text("count", |book: &Book| Args::new().with("count", book.len()))` for
    /// `{ $count } entries`. The same as a model that gives a [`Text`]: see there how it is looked up, and what fails.
    pub fn text<S, F>(key: impl Into<Cow<'static, str>>, args: F) -> Label<impl Fn(&S) -> Text + Send + Sync>
    where
        F: Fn(&S) -> Args + Send + Sync,
    {
        let key = key.into();
        Label::new(move |state: &S| Text::new(key.clone()).with_args(args(state)))
    }
}

impl<S, M> Component<S> for Label<M>
where
    M: Model<S>,
    M::Value: LabelValue,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        needs_body(markup, "a Label")?;
        if self.links
            && let Some(element) = markup
                .element()
                .filter(|element| element.is("a") || element.is("button"))
        {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "a Label with links cannot go into the <{}> at {}",
                    element.name(),
                    markup.location()
                ),
            ));
        }
        let text = self
            .model
            .get(state)
            .into_label(cx)
            .map_err(|error| at(markup, "the label's text", error))?;
        cx.open_tag(markup);
        if self.multi_line {
            for paragraph in paragraphs(&text) {
                cx.out().markup("<p>");
                for (index, line) in paragraph.iter().enumerate() {
                    if index > 0 {
                        cx.out().markup("<br>");
                    }
                    self.write(cx.out(), line);
                }
                cx.out().markup("</p>");
            }
        } else {
            self.write(cx.out(), &text);
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

impl Label<()> {
    /// A label of a value that may be missing (#1853): `None` shows nothing, and `Some` what [`new`](Self::new) shows
    /// for the value, any [`LabelValue`].
    ///
    /// ```
    /// # use bails::{Label, format::DateTime};
    /// # struct Setting { updated: Option<DateTime> }
    /// let updated = Label::optional(|setting: &Setting| setting.updated.clone());
    /// ```
    pub fn optional<S, M, T>(model: M) -> Label<impl Model<S, Value = impl LabelValue>>
    where
        M: Model<S, Value = Option<T>>,
        T: LabelValue,
    {
        Label::new(move |state: &S| Optional(model.get(state)))
    }
}

/// The value of a [`Label::optional`]: `Option` itself cannot be a [`LabelValue`] beside every type with [`Display`].
struct Optional<T>(Option<T>);

impl<T: LabelValue> LabelValue for Optional<T> {
    fn into_label(self, cx: &RenderContext<'_>) -> Result<String> {
        self.0.map_or_else(|| Ok(String::new()), |value| value.into_label(cx))
    }
}

/// What a [`Label`] shows: a value with [`Display`], as it writes itself; a [`Text`], in the page's language (#243);
/// or a [`Number`], a [`Date`] or a [`DateTime`], in the page's locale (#244).
#[diagnostic::on_unimplemented(
    message = "a label cannot show a `{Self}`",
    note = "a label shows a value with `Display`, a `Text`, or a number, date or time of `format`",
    note = "for an `Option` of one of them, use `Label::optional`"
)]
pub trait LabelValue {
    /// The text to show, not yet escaped; an error when it is a [`Text`] that cannot be found or formatted.
    fn into_label(self, cx: &RenderContext<'_>) -> Result<String>;
}

impl<T: Display> LabelValue for T {
    fn into_label(self, _cx: &RenderContext<'_>) -> Result<String> {
        Ok(self.to_string())
    }
}

impl LabelValue for Text {
    fn into_label(self, cx: &RenderContext<'_>) -> Result<String> {
        cx.text_with(self.key(), self.args())
    }
}

impl LabelValue for crate::form::MessageText {
    fn into_label(self, cx: &RenderContext<'_>) -> Result<String> {
        match self {
            Self::Plain(text) => Ok(text),
            Self::Text(text) => text.into_label(cx),
        }
    }
}

/// A number written in the page's locale (#244).
impl LabelValue for Number {
    fn into_label(self, cx: &RenderContext<'_>) -> Result<String> {
        self.format(cx.locale())
    }
}

/// A date written in the page's locale (#244).
impl LabelValue for Date {
    fn into_label(self, cx: &RenderContext<'_>) -> Result<String> {
        self.format(cx.locale())
    }
}

/// A month and its year written in the page's locale (#1872).
impl LabelValue for Month {
    fn into_label(self, cx: &RenderContext<'_>) -> Result<String> {
        self.format(cx.locale())
    }
}

/// A date and a time written in the page's locale (#244).
impl LabelValue for DateTime {
    fn into_label(self, cx: &RenderContext<'_>) -> Result<String> {
        self.format(cx.locale())
    }
}

/// `error`, of the text of `what` at `markup`, with where the template has it.
fn at(markup: &Markup, what: &str, error: Error) -> Error {
    Error::new(
        error.kind(),
        format!("at {}: {what}: {}", markup.location(), error.message()),
    )
}

/// Shows a model's HTML as it is, in place of its element's body. The model gives [`TrustedHtml`], so the code
/// vouches for it holding nothing a user typed.
pub struct TrustedLabel<M> {
    model: M,
}

impl<M> TrustedLabel<M> {
    /// A label showing `model`'s HTML.
    pub fn new(model: M) -> Self {
        Self { model }
    }
}

impl<S, M> Component<S> for TrustedLabel<M>
where
    M: Model<S, Value = TrustedHtml>,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        needs_body(markup, "a TrustedLabel")?;
        let html = self.model.get(state);
        cx.open_tag(markup);
        cx.out().trusted(&html);
        cx.close_tag(markup);
        Ok(())
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

/// Renders its element and its body, with the nested ids filled from its children: the struct the `#[template]` macro
/// wrote for the element, or `()` when the element has none. On a void element, such as `<input>`, it renders the
/// element alone.
///
/// With [`ComponentExt`] it shows or hides a part of a page, or changes its attributes.
pub struct Container<C = ()> {
    children: C,
}

impl Container<()> {
    /// A container without nested components.
    pub fn empty() -> Self {
        Self { children: () }
    }
}

impl<C> Container<C> {
    /// A container of `children`.
    pub fn new(children: C) -> Self {
        Self { children }
    }
}

impl<C> WithChildren for Container<C> {
    type Children = C;
}

impl<S, C: Children<S>> Component<S> for Container<C> {
    fn deaf() -> bool {
        <C as Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <C as Children<S>>::are_deaf(&self.children)
    }

    fn loadless() -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn is_loadless(&self) -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn is_handleless(&self) -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &self.children, state)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(markup, &self.children, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.children, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }
}

/// Runs a handler when it is clicked.
///
/// It sets the element's `data-bails-on-click` to the event's URL, for the JavaScript client (#18), and an `<a>`'s
/// `href` to the [link URL](RenderContext::link_url), which a browser without the client follows (#131): a `GET` of the
/// page's version with the event and a key that lets it go for this session alone. That URL holds the event's, so in a
/// page an `<a>`'s `data-bails-on-click` has no value, and the client posts the click to the event's URL its `href`
/// gives ([`link_event_url`](crate::ajax::link_event_url), #140). Disabled, it has neither, and gets
/// `aria-disabled="true"`. Its body may hold other components, with [`with_children`](Self::with_children).
///
/// The client sends the click by Ajax. A handler that [adds](EventContext::add) components updates just them; one that
/// adds none sends the browser to the page's new version, which it loads whole, as the answer to the link's `GET`
/// without the client does (#10). Only an `<a>` works without the client: another element has no URL to follow.
pub struct Link<F, C = ()> {
    handler: F,
    children: C,
}

impl<F> Link<F> {
    /// A link that runs `handler` with the page state and the event's context when it is clicked.
    pub fn new<S>(handler: F) -> Self
    where
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync,
    {
        Self { handler, children: () }
    }
}

impl<F> Link<Awaited<F>> {
    /// [`new`](Link::new) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    pub fn new_async<S>(handler: F) -> Self
    where
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync,
    {
        Self {
            handler: Awaited(handler),
            children: (),
        }
    }
}

impl<F, C> Link<F, C> {
    /// The same link, with `children` for the nested ids of its element.
    pub fn with_children<D>(self, children: D) -> Link<F, D> {
        Link {
            handler: self.handler,
            children,
        }
    }
}

impl<F, C> WithChildren for Link<F, C> {
    type Children = C;
}

impl<S, F, C> Component<S> for Link<F, C>
where
    F: EventHandler<S>,
    C: Children<S>,
{
    fn deaf() -> bool {
        <C as Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <C as Children<S>>::all_deaf()
    }

    fn loadless() -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn is_loadless(&self) -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn is_handleless(&self) -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        set_click(markup, cx);
        cx.render_element(markup, &self.children, state)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(markup, &self.children, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.children, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        if event.name() != "click" {
            return Box::pin(ready(Err(no_such_event(event))));
        }
        handled(self.handler.handle(state, cx))
    }
}

/// Has the next element opened, that of `markup`, send its click to the component being rendered, as [`Link`] says.
pub(crate) fn set_click(markup: &Markup, cx: &mut RenderContext<'_>) {
    if cx.is_enabled() {
        let url = cx.event_url("click");
        let link = cx.writes_element(markup, "a").then(|| cx.link_url("click"));
        match link {
            // In a page the link's URL holds the event's, with a key (#131): the client takes it from there, so
            // the page holds it once (#140).
            Some(link) if link != url => {
                debug_assert_eq!(
                    crate::ajax::link_event_url(&link).as_deref(),
                    Some(url.as_str()),
                    "a link's URL holds its event's"
                );
                cx.set_bails_attribute("href", &link);
                cx.set_bails_flag("data-bails-on-click");
            }
            Some(link) => {
                cx.set_bails_attribute("href", &link);
                cx.set_bails_attribute("data-bails-on-click", &url);
            }
            None => cx.set_bails_attribute("data-bails-on-click", &url),
        }
    } else {
        cx.remove_bails_attribute("href");
        cx.set_attribute("aria-disabled", "true");
    }
}

/// Links to a page by its type and parameters (#159), as Wicket's `BookmarkablePageLink`.
///
/// ```
/// use bails::PageLink;
/// # #[derive(serde::Serialize, serde::Deserialize)]
/// # struct OrderId { id: u32 }
/// # struct OrderPage;
/// # impl bails::Page for OrderPage {
/// #     type Params = OrderId;
/// #     type State = ();
/// #     async fn init(_: OrderId, _: &bails::PageContext<'_>) -> bails::Result<()> { Ok(()) }
/// #     fn build(_: &()) -> Box<dyn bails::Component<()>> { unimplemented!() }
/// # }
/// struct Order {
///     id: u32,
/// }
///
/// let link = PageLink::to::<OrderPage>(|order: &Order| OrderId { id: order.id });
/// # let _: PageLink<Order> = link;
/// ```
///
/// It writes the page's URL into the `href` of its `<a>`: a plain `GET`, which works without the client, opens in a new
/// tab and can be bookmarked. The link to the page shown ([`RenderContext::shows`]) gets `aria-current="page"` and the
/// class `current`. Disabled, it has no `href`, and gets `aria-disabled="true"`. A page that is not mounted, or whose
/// path its parameters do not fit, is an error that names the link's path when it renders.
///
/// A template links to a page without a component with `<a bails:page="orders">`: see
/// [`AppBuilder::mount_named`](crate::AppBuilder::mount_named).
pub struct PageLink<S, C = ()> {
    target: Box<dyn LinkTarget<S>>,
    fragment: Option<Box<Fragment<S>>>,
    children: C,
    current_class: Cow<'static, str>,
    any_params: bool,
    disabled_when_current: bool,
    closes_popup: bool,
}

/// The place within its page a link goes to, for the state (#1385).
type Fragment<S> = dyn Fn(&S) -> Cow<'static, str> + Send + Sync;

/// The URL of a link's page for the state, and whether the page shown is that one; with any parameters when the flag
/// says so.
trait LinkTarget<S>: Fn(&S, bool, &RenderContext<'_>) -> Result<(String, bool)> + Send + Sync {}

impl<S, F> LinkTarget<S> for F where F: Fn(&S, bool, &RenderContext<'_>) -> Result<(String, bool)> + Send + Sync {}

impl<S> PageLink<S> {
    /// A link to page `P` with the parameters `params` gives for the state.
    pub fn to<P: DataPage>(params: impl Model<S, Value = P::Params> + 'static) -> Self {
        Self {
            target: Box::new(move |state: &S, any_params: bool, cx: &RenderContext<'_>| {
                cx.link_to::<P>(&params.get(state), any_params)
            }),
            fragment: None,
            children: (),
            current_class: Cow::Borrowed(DEFAULT_CURRENT_CLASS),
            any_params: false,
            disabled_when_current: false,
            closes_popup: false,
        }
    }

    /// A link to the component of the same page that carries `handle` (#1385), as Wicket's `Link.setAnchor`: the
    /// browser goes to its element without a request. Of several, the one nearest to the link is meant, so a row's link
    /// reaches its own row.
    ///
    /// ```
    /// # use bails::{ComponentExt, Container, Handle, PageLink};
    /// let comments = Handle::new();
    /// let section = ComponentExt::<()>::handle(Container::empty(), comments);
    /// let link = PageLink::<()>::to_component(comments);
    /// ```
    ///
    /// No component carrying it, or two equally near, is an error when the link renders. The link never counts as the
    /// one to the page shown.
    pub fn to_component(handle: crate::Handle) -> Self {
        Self {
            target: Box::new(move |_: &S, _: bool, cx: &RenderContext<'_>| {
                cx.url_of_component(handle).map(|url| (url, false))
            }),
            fragment: None,
            children: (),
            current_class: Cow::Borrowed(DEFAULT_CURRENT_CLASS),
            any_params: false,
            disabled_when_current: false,
            closes_popup: false,
        }
    }
}

impl<S, C> PageLink<S, C> {
    /// The same link, with `children` for the nested ids of its element.
    pub fn with_children<D>(self, children: D) -> PageLink<S, D> {
        PageLink {
            target: self.target,
            fragment: self.fragment,
            children,
            current_class: self.current_class,
            any_params: self.any_params,
            disabled_when_current: self.disabled_when_current,
            closes_popup: self.closes_popup,
        }
    }

    /// Links to the place within the page that `fragment` gives for the state (#1385), as the `id` of an element:
    /// `payment` for `/orders/7#payment`. It is percent-encoded here; an empty one is none. Whether the link is the one
    /// to the page shown does not depend on it.
    ///
    /// ```
    /// # use bails::PageLink;
    /// # struct OrderPage;
    /// # impl bails::Page for OrderPage {
    /// #     type Params = ();
    /// #     type State = ();
    /// #     async fn init(_: (), _: &bails::PageContext<'_>) -> bails::Result<()> { Ok(()) }
    /// #     fn build(_: &()) -> Box<dyn bails::Component<()>> { unimplemented!() }
    /// # }
    /// let link = PageLink::to::<OrderPage>(|_: &()| ()).with_fragment(|_: &()| "payment");
    /// ```
    pub fn with_fragment<T: Into<Cow<'static, str>>>(mut self, fragment: impl Model<S, Value = T> + 'static) -> Self {
        self.fragment = Some(Box::new(move |state| fragment.get(state).into()));
        self
    }

    /// The class the link gets while it links to the page shown, in place of `current`.
    pub fn current_class(mut self, class: impl Into<Cow<'static, str>>) -> Self {
        self.current_class = class.into();
        self
    }

    /// Takes the link for the one to the page shown whatever that page's parameters are, as a menu's link to the
    /// orders while any order is shown.
    pub fn current_for_any_params(mut self) -> Self {
        self.any_params = true;
        self
    }

    /// Disables the link while it links to the page shown, as Wicket's automatic links are.
    pub fn disabled_when_current(mut self) -> Self {
        self.disabled_when_current = true;
        self
    }

    /// Closes the popup window the link is in (#1395), as Wicket's `PopupCloseLink`. The browser goes to the link's page
    /// instead when no script opened the window, and without the client. A link or a button that does something first
    /// closes it from its handler, with [`EventContext::close_popup`](crate::EventContext::close_popup).
    ///
    /// ```
    /// # use bails::PageLink;
    /// # struct OrdersPage;
    /// # impl bails::Page for OrdersPage {
    /// #     type Params = ();
    /// #     type State = ();
    /// #     async fn init(_: (), _: &bails::PageContext<'_>) -> bails::Result<()> { Ok(()) }
    /// #     fn build(_: &()) -> Box<dyn bails::Component<()>> { unimplemented!() }
    /// # }
    /// let close = PageLink::to::<OrdersPage>(|_: &()| ()).closes_popup();
    /// ```
    pub fn closes_popup(mut self) -> Self {
        self.closes_popup = true;
        self
    }
}

impl<S, C> WithChildren for PageLink<S, C> {
    type Children = C;
}

impl<S, C: Children<S>> Component<S> for PageLink<S, C> {
    fn deaf() -> bool {
        <C as Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <C as Children<S>>::all_deaf()
    }

    fn loadless() -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn is_loadless(&self) -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn is_handleless(&self) -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        // In XML any element may have the link, as the `<link>` of an Atom feed (#1591).
        if !cx.is_xml() && !markup.element().is_some_and(|element| element.is("a")) {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("the page link `{}` at {} needs an <a>", cx.path(), markup.location()),
            ));
        }
        let (mut url, current) = (self.target)(state, self.any_params, cx).map_err(|error| {
            Error::new(
                error.kind(),
                format!(
                    "the page link `{}` at {}: {}",
                    cx.path(),
                    markup.location(),
                    error.message()
                ),
            )
        })?;
        if let Some(fragment) = &self.fragment {
            url = crate::app::routes::with_fragment(url, &fragment(state));
        }
        if cx.is_enabled() && !(current && self.disabled_when_current) {
            cx.set_attribute("href", &url);
            if self.closes_popup {
                cx.set_attribute(POPUP_CLOSE_ATTRIBUTE, "");
            }
        } else {
            cx.remove_attribute("href");
            cx.set_attribute("aria-disabled", "true");
        }
        if current {
            cx.set_attribute("aria-current", "page");
            cx.append_attribute("class", &self.current_class, " ");
        }
        cx.render_element(markup, &self.children, state)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(markup, &self.children, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.children, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }
}

/// Repeats its element once per item of a list, each time with the components a function builds for the item.
///
/// The model gives the items' keys; each row's id is its key, so a row keeps its path, `rows:42:name`, when items
/// come and go. Keys must therefore show as path segments: numbers, or ids of letters, digits, `_` and `-`.
///
/// The list itself writes no element, only its rows: to update a list by Ajax (#10), update a [`Container`] around it.
/// Each row's element writes its markup id, `bails-rows:42`, so an update keeps what the user typed with its row (#857),
/// and [`focus_path`](EventContext::focus_path) finds the row, whose element needs a `tabindex` for it (#1856).
pub struct ListView<S, K, R> {
    keys: Box<dyn Model<S, Value = Vec<K>>>,
    row: R,
}

impl<S, K, R> ListView<S, K, R> {
    /// A list of the items whose keys `keys` gives, with `row` building each item's components from its key.
    pub fn new(keys: impl Model<S, Value = Vec<K>> + 'static, row: R) -> Self {
        Self {
            keys: Box::new(keys),
            row,
        }
    }
}

impl<S, K, R, C> WithChildren for ListView<S, K, R>
where
    R: Fn(K) -> C,
{
    type Children = C;
}

impl<S, K, R, C> Component<S> for ListView<S, K, R>
where
    K: Display + Send + Sync + 'static,
    R: Fn(K) -> C + Send + Sync,
    C: Children<S> + 'static,
{
    fn deaf() -> bool {
        <C as Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <C as Children<S>>::all_deaf()
    }

    fn loadless() -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn is_loadless(&self) -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn is_handleless(&self) -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        needs_body(markup, "a ListView")?;
        for key in self.keys.get(state) {
            let id = key.to_string();
            let row = Container::new((self.row)(key));
            cx.render_child(&id, &row, markup, state)?;
        }
        Ok(())
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        let finds = key_search::<K>(id);
        let key = self.keys.get(state).into_iter().find(|key| finds(key))?;
        Some(Child::owned(Box::new(Container::new((self.row)(key))), markup))
    }

    fn find_children<'a>(&'a self, markup: &'a Markup, state: &S, ids: &[&str]) -> Vec<Option<Child<'a, S>>> {
        if let [id] = ids {
            return vec![self.child(markup, state, id)];
        }
        find_each(ids, self.keys.get(state), K::to_string)
            .into_iter()
            .map(|key| Some(Child::owned(Box::new(Container::new((self.row)(key?))), markup)))
            .collect()
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for key in self.keys.get(state) {
            let id = key.to_string();
            let row = Container::new((self.row)(key));
            visit(&id, Child::borrowed(&row, markup))?;
        }
        Ok(())
    }
}

/// Repeats its element once per child, with children built in code, each of its own type: a menu from configuration,
/// the fields of a form that the state chooses, a row of mixed labels, links and panels.
///
/// Each child comes under a key of its own, which is the segment of its path: the child `edit` of the view `details`
/// is `details:edit`, and events and Ajax updates find it by that path, as they find a list's rows. The children
/// render in the order they were added, each into the view's element as the template wrote it, with its own id, and
/// each element writes its markup id, `bails-details:edit` (#857).
///
/// The element holds no `bails:id`s of its own: a child that needs inner components is a panel, whose template brings
/// them, and a view at an element with nested ids does not compile. Like a [`ListView`], the view writes no element of
/// its own, only its children's: to update it as a whole by Ajax (#10), update a [`Container`] around it.
///
/// The view is built with the rest of the tree, from the state, for every request, so it holds the children the state
/// asks for at that moment. A key that is not a path segment (letters, digits, `_` and `-`), or that comes twice, is an
/// internal error when the page renders, or when the tree is walked through the view.
///
/// ```
/// use bails::{Label, Link, RepeatingView};
///
/// struct Cart {
///     items: u32,
/// }
///
/// fn actions(show_clear: bool) -> RepeatingView<Cart> {
///     let mut actions = RepeatingView::new()
///         .child("count", Label::new(|cart: &Cart| cart.items))
///         .child("add", Link::new(|cart: &mut Cart, _| cart.items += 1));
///     if show_clear {
///         actions.push("clear", Link::new(|cart: &mut Cart, _| cart.items = 0));
///     }
///     actions
/// }
/// ```
pub struct RepeatingView<S> {
    children: Vec<(String, Box<dyn Component<S>>)>,
}

impl<S> RepeatingView<S> {
    /// A view without children.
    pub fn new() -> Self {
        Self { children: Vec::new() }
    }

    /// The same view, with `component` added after the children it has, under `key`.
    ///
    /// On a view held by value, it hides [`Component::child`], which is still there as `Component::child(&view, …)`.
    pub fn child(mut self, key: impl Into<String>, component: impl Component<S> + 'static) -> Self {
        self.push(key, component);
        self
    }

    /// Adds `component` after the children the view has, under `key`.
    pub fn push(&mut self, key: impl Into<String>, component: impl Component<S> + 'static) {
        self.children.push((key.into(), Box::new(component)));
    }

    /// Refuses a key that is no path segment or comes twice, before a child is rendered or visited.
    fn check_keys(&self, markup: &Markup) -> Result<()> {
        let mut seen = HashSet::with_capacity(self.children.len());
        for (key, _) in &self.children {
            let problem = if !ComponentPath::is_valid_segment(key) {
                "is no path segment (ASCII letters, digits, `_` and `-`)"
            } else if !seen.insert(key.as_str()) {
                "comes twice"
            } else {
                continue;
            };
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the key `{key}` of the RepeatingView at {} {problem}",
                    markup.location()
                ),
            ));
        }
        Ok(())
    }
}

impl<S> Default for RepeatingView<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S> Component<S> for RepeatingView<S> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        self.check_keys(markup)?;
        for (key, component) in &self.children {
            cx.render_child(key, component.as_ref(), markup, state)?;
        }
        Ok(())
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        self.children
            .iter()
            .find(|(key, _)| key == id)
            .map(|(_, component)| Child::borrowed(component.as_ref(), markup))
    }

    fn find_children<'a>(&'a self, markup: &'a Markup, _state: &S, ids: &[&str]) -> Vec<Option<Child<'a, S>>> {
        find_each(ids, &self.children, |(key, _)| key.clone())
            .into_iter()
            .map(|child| child.map(|(_, component)| Child::borrowed(component.as_ref(), markup)))
            .collect()
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.check_keys(markup)?;
        for (key, component) in &self.children {
            visit(key, Child::borrowed(component.as_ref(), markup))?;
        }
        Ok(())
    }
}

/// A value an attribute behavior can set: text, an integer's digits or a `bool` (#1139), which writes the attribute
/// without a value or leaves it out, a [`Text`] in the page's language (#243), a [`Number`], a [`Date`] or a
/// [`DateTime`] in the page's locale (#244), the URL of a page, a resource or an asset ([`UrlOf`](crate::UrlOf),
/// [`SrcSet`](crate::SrcSet), #1125), or `None` for no attribute.
pub trait AttributeValue {
    /// Whether the value is a [`Text`] of the bundles, which goes only into an attribute people read or hear (#243).
    const TEXT: bool = false;

    /// Whether the value is a `bool`, which writes the attribute without a value, as `hidden` (#1139).
    const FLAG: bool = false;

    /// The value, not yet escaped, for the component being rendered; `None` removes the attribute, or adds nothing. An
    /// error when it is a [`Text`] that cannot be found or formatted.
    fn into_attribute(self, cx: &RenderContext<'_>) -> Result<Option<String>>;
}

impl AttributeValue for String {
    fn into_attribute(self, _cx: &RenderContext<'_>) -> Result<Option<String>> {
        Ok(Some(self))
    }
}

impl AttributeValue for &str {
    fn into_attribute(self, _cx: &RenderContext<'_>) -> Result<Option<String>> {
        Ok(Some(self.to_owned()))
    }
}

/// Writes the attribute without a value while it is true, as `hidden`, `open` or `inert`, and leaves it out while it is
/// not (#1139).
impl AttributeValue for bool {
    const FLAG: bool = true;

    fn into_attribute(self, _cx: &RenderContext<'_>) -> Result<Option<String>> {
        Ok(self.then(String::new))
    }
}

macro_rules! integer_attributes {
    ($($integer:ty)*) => {$(
        /// Its digits, as `colspan` or `aria-valuenow` takes them, whatever the page's locale (#1139).
        impl AttributeValue for $integer {
            fn into_attribute(self, _cx: &RenderContext<'_>) -> Result<Option<String>> {
                Ok(Some(self.to_string()))
            }
        }
    )*};
}

integer_attributes!(u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize);

impl AttributeValue for Text {
    const TEXT: bool = true;

    fn into_attribute(self, cx: &RenderContext<'_>) -> Result<Option<String>> {
        cx.text_with(self.key(), self.args()).map(Some)
    }
}

/// A number written in the page's locale (#244).
impl AttributeValue for Number {
    fn into_attribute(self, cx: &RenderContext<'_>) -> Result<Option<String>> {
        self.format(cx.locale()).map(Some)
    }
}

/// A date written in the page's locale (#244).
impl AttributeValue for Date {
    fn into_attribute(self, cx: &RenderContext<'_>) -> Result<Option<String>> {
        self.format(cx.locale()).map(Some)
    }
}

/// A month and its year written in the page's locale (#1872).
impl AttributeValue for Month {
    fn into_attribute(self, cx: &RenderContext<'_>) -> Result<Option<String>> {
        self.format(cx.locale()).map(Some)
    }
}

/// A date and a time written in the page's locale (#244).
impl AttributeValue for DateTime {
    fn into_attribute(self, cx: &RenderContext<'_>) -> Result<Option<String>> {
        self.format(cx.locale()).map(Some)
    }
}

impl<T: AttributeValue> AttributeValue for Option<T> {
    const TEXT: bool = T::TEXT;
    const FLAG: bool = T::FLAG;

    fn into_attribute(self, cx: &RenderContext<'_>) -> Result<Option<String>> {
        match self {
            Some(value) => value.into_attribute(cx),
            None => Ok(None),
        }
    }
}

/// Adds visibility, enabling, a placeholder, attribute behaviors and Ajax behaviors to any component.
///
/// ```no_run
/// # use bails::{ComponentExt, Constant, Label};
/// # struct State { count: u32, warn: bool }
/// let count = Label::new(|state: &State| state.count)
///     .visible_when(|state: &State| state.count > 0)
///     .with_placeholder()
///     .append_attribute("class", |state: &State| state.warn.then_some("warning"), " ")
///     .on("dblclick", |state: &mut State, cx| {
///         state.count = 0;
///         cx.add_self();
///     });
/// ```
pub trait ComponentExt<S>: Component<S> + Sized {
    /// Shown only while `visible` gives `true`. With more than one, it is shown while all of them do.
    fn visible_when(self, visible: impl Model<S, Value = bool> + 'static) -> Decorated<S, Self> {
        Decorated::new(self).visible_when(visible)
    }

    /// Takes events only while `enabled` gives `true`; its children neither. With more than one, it takes them while all
    /// of them do.
    fn enabled_when(self, enabled: impl Model<S, Value = bool> + 'static) -> Decorated<S, Self> {
        Decorated::new(self).enabled_when(enabled)
    }

    /// Required only while `required` gives `true` (#1155), besides a field's own `required()`, as Wicket's `setRequired`
    /// in `onConfigure`: any field, an input, a choice or one of files.
    ///
    /// The rule is read at the render, for `aria-required`, and when the field's form reads its input: once every field
    /// of the form wrote its own, so a rule about another field of the form reads the value sent, wherever the markup
    /// has it. A field's Ajax behavior reads it once the field wrote its value, with the others as the state has them.
    /// The field then converts and checks its input once more.
    ///
    /// ```
    /// use bails::{ComponentExt, TextField, lens};
    /// # struct Customer { company: bool, tax_number: String }
    ///
    /// let tax_number = TextField::new(lens!(Customer => tax_number)).required_when(|customer: &Customer| customer.company);
    /// # fn of<C: bails::Component<Customer>>(_: C) {}
    /// # of(tax_number);
    /// ```
    fn required_when(self, required: impl Model<S, Value = bool> + 'static) -> Decorated<S, Self> {
        Decorated::new(self).required_when(required)
    }

    /// Names the field by what `label` gives, a string or a [`Text`] (#1382), as Wicket's `setLabel`: the `$label` of its
    /// messages, what another field's message names it by, and what an empty `bails:for` that points at it writes.
    /// Without it, that is its text `label`, else the text of its label in the template, in a `<bails:label>` (#1583). A
    /// `Text` is looked up as one of the field.
    ///
    /// On a component with a `label` of its own, as a code editor's, it is `ComponentExt::label(editor, …)`.
    ///
    /// ```
    /// use bails::{ComponentExt, TextField, lens};
    /// # struct Question { text: String, answer: String }
    ///
    /// // «How old are you? is required.»
    /// let answer = TextField::new(lens!(Question => answer)).required().label(|question: &Question| question.text.clone());
    /// # fn of<C: bails::Component<Question>>(_: C) {}
    /// # of(answer);
    /// ```
    fn label<M>(self, label: M) -> Decorated<S, Self>
    where
        M: Model<S> + 'static,
        M::Value: Into<MessageText>,
    {
        Decorated::new(self).label(label)
    }

    /// Runs `configure` once per request tree (#765), as Wicket's `onConfigure`; what it sets holds for every check.
    fn on_configure(self, configure: impl Fn(&S, &mut Configure) + Send + Sync + 'static) -> Decorated<S, Self> {
        Decorated::new(self).on_configure(configure)
    }

    /// Loads what `loader` loads, for each request it renders in, before the render (#769): read it with a
    /// [`Load`](crate::load::Load) model.
    fn loads(self, loader: impl Loader<S>) -> Decorated<S, Self> {
        Decorated::new(self).loads(loader)
    }

    /// Runs `hook` when the component is first in the page (#766), as Wicket's `onInitialize`: as the page is made,
    /// or after the event that brought it. See [`hooks`](crate::hooks).
    fn on_initialize(
        self,
        hook: impl Fn(&S, &mut HookContext<'_>) + Send + Sync + 'static,
    ) -> Decorated<S, Self, true> {
        Decorated::new(self).on_initialize(hook)
    }

    /// Runs `hook` when an event took the component out of the page (#766), as Wicket's `onRemove`, with the state
    /// before the event: a script's object made for it can go with it.
    fn on_remove(self, hook: impl Fn(&S, &mut HookContext<'_>) + Send + Sync + 'static) -> Decorated<S, Self, true> {
        Decorated::new(self).on_remove(hook)
    }

    /// Runs `hook` when an event brought the component back after an earlier one took it out (#766).
    fn on_readded(self, hook: impl Fn(&S, &mut HookContext<'_>) + Send + Sync + 'static) -> Decorated<S, Self, true> {
        Decorated::new(self).on_readded(hook)
    }

    /// Asks for the head items `head` adds (#1128), after the component's own, in the page and in an Ajax answer that
    /// renders it.
    ///
    /// ```
    /// # use bails::{ComponentExt, Container, Decorated};
    /// let chart: Decorated<(), Container<()>> = Container::empty().with_head(|_, head| {
    ///     head.script("/chart.js");
    /// });
    /// ```
    fn with_head(self, head: impl Fn(&S, &mut Head<'_>) + Send + Sync + 'static) -> Decorated<S, Self> {
        Decorated::new(self).with_head(head)
    }

    /// Attaches `behavior` (#1128), after those attached before: see [`Behavior`].
    ///
    /// # Panics
    ///
    /// When one of its events has characters other than ASCII letters, digits, `-`, `_`, `.` and `:`: a mistake of the
    /// code.
    fn with_behavior(self, behavior: impl Behavior<S> + 'static) -> Decorated<S, Self, true> {
        Decorated::new(self).with_behavior(behavior)
    }

    /// Runs `hook` before each render of the component while it is visible (#766), as Wicket's `onBeforeRender`.
    fn on_before_render(self, hook: impl Fn(&S, &mut RenderContext<'_>) + Send + Sync + 'static) -> Decorated<S, Self> {
        Decorated::new(self).on_before_render(hook)
    }

    /// Runs `hook` after each render of the component while it is visible (#766), as Wicket's `onAfterRender`.
    fn on_after_render(self, hook: impl Fn(&S, &mut RenderContext<'_>) + Send + Sync + 'static) -> Decorated<S, Self> {
        Decorated::new(self).on_after_render(hook)
    }

    /// Shown, disabled or hidden as the application's [access rule](crate::access::AccessRule::component) answers for
    /// `need` (#160), besides what shows it already: a role of the application's, say. Hidden or disabled, it refuses
    /// its events and its resources, as with [`visible_when`](Self::visible_when) and
    /// [`enabled_when`](Self::enabled_when). The rule is asked once a request for each need, through the request
    /// being answered; outside a request the component is hidden. See [Components](crate::access#components).
    ///
    /// `need` is of the rule's [`Need`](crate::access::AccessRule::Need) type: one of another type, or in an
    /// application without a rule, hides the component, and panics in a build with debug assertions.
    fn needs<N: PartialEq + Clone + Send + Sync + 'static>(self, need: N) -> Decorated<S, Self> {
        Decorated::new(self).needs(need)
    }

    /// Renders a placeholder with its id while invisible, so an Ajax update can show it (#10).
    fn with_placeholder(self) -> Decorated<S, Self> {
        Decorated::new(self).with_placeholder()
    }

    /// Renders in the language `language` gives (#247), with the components inside it: their texts, and the numbers
    /// and dates they format, and the forms of their templates (#954); its element gets `lang`. `None` keeps the language around it.
    fn language(self, language: impl Model<S, Value = Option<crate::Language>> + 'static) -> Decorated<S, Self> {
        Decorated::new(self).language(language)
    }

    /// Writes its markup id, `id="bails-<path>"`, on its element (#140), so a handler can
    /// [add](crate::EventContext::add_self) it to an Ajax answer without a handle, or another element can point at it,
    /// as with `aria-controls`: as Wicket's `setOutputMarkupId(true)`. A page writes only the ids it needs: those of the
    /// components that render a [placeholder](Self::with_placeholder), of forms and fields, and of the components
    /// declared with this. See [`Component::has_markup_id`].
    ///
    /// ```no_run
    /// # use bails::{ComponentExt, Label};
    /// # #[derive(Default)] struct Counter { clicks: u32 }
    /// let clicks = Label::new(|counter: &Counter| counter.clicks.to_string()).with_markup_id();
    /// ```
    ///
    /// A component that a handler names gets its id with the [`handle`](Self::handle) it is named by.
    fn with_markup_id(self) -> Decorated<S, Self> {
        Decorated::new(self).with_markup_id()
    }

    /// Carries `handle` (#1373), so a handler can [add](crate::EventContext::add) or
    /// [focus](crate::EventContext::focus) it without its path, and [writes its markup id](Self::with_markup_id). See
    /// [`Handle`](crate::Handle).
    fn handle(self, handle: crate::Handle) -> Decorated<S, Self, false, true> {
        Decorated::new(self).handle(handle)
    }

    /// Sets the attribute `name` to `value`'s value, escaped, or removes it when that is `None`.
    ///
    /// The value may be a [`Text`] of the bundles, which shows in the language of each render (#243), looked up as a
    /// text of this component: `.set_attribute("title", |row: &Row| Text::new("remove.title").with("name", …))`. A
    /// text goes only into an attribute people read or hear, those a template's `bails:message-…` takes (#242):
    /// `title`, `alt`, `placeholder`, `label`, `abbr`, the `aria-` labels and descriptions, and `value` on an
    /// `<input>` whose `type`, in the template, is `submit`, `button` or `reset`, else the render fails. A plain string
    /// goes into any attribute, as it always did.
    ///
    /// A URL that runs code, as a `javascript:` one, is refused, in development with an error: see
    /// [`RenderContext::set_attribute`](crate::RenderContext::set_attribute).
    ///
    /// # Panics
    ///
    /// When `value` gives a [`Text`] and `name` is not an attribute people read or hear, as `onclick` or `href`: a
    /// text is never code, nor a URL. When it gives a `bool` and `name` is an attribute whose value is `true` or `false`,
    /// as `aria-expanded` or `draggable`. A mistake of the code.
    fn set_attribute<M>(self, name: impl Into<Cow<'static, str>>, value: M) -> Decorated<S, Self>
    where
        S: 'static,
        M: Model<S> + 'static,
        M::Value: AttributeValue,
    {
        Decorated::new(self).set_attribute(name, value)
    }

    /// Appends `value`'s value, escaped, to the attribute `name`, after `separator`; adds nothing when that is `None`.
    /// A [`Text`] goes only where [`set_attribute`](Self::set_attribute) takes one.
    ///
    /// # Panics
    ///
    /// When `value` gives a [`Text`] and `name` is not an attribute people read or hear.
    fn append_attribute<M>(
        self,
        name: impl Into<Cow<'static, str>>,
        value: M,
        separator: &'static str,
    ) -> Decorated<S, Self>
    where
        S: 'static,
        M: Model<S> + 'static,
        M::Value: AttributeValue,
    {
        Decorated::new(self).append_attribute(name, value, separator)
    }

    /// Opens the page of the component's `<a>`, as a [`PageLink`]'s, in the window `popup`, as Wicket's
    /// `PopupSettings` (#1143). A second click shows it in the same window, in front of the others.
    ///
    /// The client opens only a page of the application's own origin so. Any other URL, a click without the client, one
    /// with Ctrl, Shift or Cmd, and a popup the browser blocks are the browser's, which opens the link in a tab: the
    /// link's `target` is the window's name. A disabled link opens nothing, and rendering fails on an element other than
    /// `<a>`.
    ///
    /// ```
    /// # use bails::{ComponentExt, Container, popup::Popup};
    /// # fn of<C: bails::Component<()>>(_: C) {}
    /// // <a bails:id="terms" href="/terms">Terms</a>
    /// let terms = Container::empty().opens_popup(Popup::new("terms").size(640, 480));
    /// # of(terms);
    /// ```
    fn opens_popup(self, popup: Popup) -> Decorated<S, Self> {
        Decorated::new(self).opens_popup(popup)
    }

    /// Names the component's element `name`'s value in place of the template's name, which `None` keeps, as Wicket's
    /// `ComponentTag.setName` (#1141): a heading's level, or a `<span>` in place of an `<a>` with nowhere to go, which
    /// loses its link's attributes, as `href`. Its other attributes and its body stay.
    ///
    /// Rendering fails when either name is a void element's, as `img`, or one whose body is read in another way, as
    /// `script`, `textarea`, `select` or `svg`, a `form`, or a part of the page's structure, as `body`.
    ///
    /// ```
    /// # use bails::{ComponentExt, Label};
    /// # struct Section { title: String, level: u8 }
    /// let title = Label::new(|section: &Section| section.title.clone())
    ///     .element_name(|section: &Section| if section.level > 1 { "h3" } else { "h2" });
    /// ```
    fn element_name<M>(self, name: M) -> Decorated<S, Self>
    where
        M: Model<S> + 'static,
        M::Value: Into<Option<&'static str>>,
    {
        Decorated::new(self).element_name(name)
    }

    /// Writes the component's body without its element while `body_only` is true, as Wicket's `setRenderBodyOnly`
    /// (#1141). Rendering fails when it then has Ajax behaviors or needs its markup id, as with
    /// [`with_markup_id`](Self::with_markup_id) or a field, or when its element is one
    /// [`element_name`](Self::element_name) refuses.
    fn body_only_when(self, body_only: impl Model<S, Value = bool> + 'static) -> Decorated<S, Self> {
        Decorated::new(self).body_only_when(body_only)
    }

    /// Adds the class `name`, or several separated by spaces, while `on` is true, and takes it out while it is not, the
    /// template's too, as Wicket's `ClassAttributeModifier` (#1139). The other classes stay as they are.
    ///
    /// ```
    /// # use bails::{ComponentExt, Container};
    /// # struct Order { paid: bool }
    /// let badge = Container::empty().class_when("badge-due", |order: &Order| !order.paid);
    /// ```
    fn class_when(
        self,
        name: impl Into<Cow<'static, str>>,
        on: impl Model<S, Value = bool> + 'static,
    ) -> Decorated<S, Self>
    where
        S: 'static,
    {
        Decorated::new(self).class_when(name, on)
    }

    /// Removes the attribute `name`.
    fn remove_attribute(self, name: impl Into<Cow<'static, str>>) -> Decorated<S, Self> {
        Decorated::new(self).remove_attribute(name)
    }

    /// Runs `handler` when the browser sends `event` to the component's element, by Ajax: an Ajax behavior (#10).
    ///
    /// The element gets `data-bails-on-<event>` with the event's URL while the component and its ancestors are
    /// enabled, and the JavaScript client sends the event there (#18). It hears `click`, `dblclick`, `change`, `input`,
    /// `submit`, `reset`, `keydown`, `keyup`, `focusin`, `focusout`, `mousedown`, `mouseup`, `mouseover`, `mouseout`,
    /// `contextmenu`, `copy`, `cut` and `paste` from the element and the elements inside it, and `focus`, `blur`,
    /// `mouseenter` and `mouseleave`, which do not bubble, from the element itself (#186).
    ///
    /// It hears an event of any other name too (#1605), as `toggle`, `ended`, `drop` or one a script sends with
    /// `dispatchEvent`, such as `shown.bs.modal` (#1632): from the elements inside it when the event bubbles, and even when a script prevented its default
    /// action, as one that accepts a `drop` does. A frequent one, as `scroll`, `wheel` or `pointermove`, is held for
    /// [`FREQUENT_THROTTLE`](crate::ajax::FREQUENT_THROTTLE) unless its attributes have a throttle of their own. A
    /// script may also fire an event with `Bails.fire`; when the browser has one of the same name,
    /// [`AjaxAttributes::fired_by_script`] leaves that one out, as does a component that writes the event's attribute
    /// itself, a widget.
    ///
    /// The handler changes the state and [adds](EventContext::add) the components to
    /// render again; the page is [kept](EventContext::keep_page), so the answer updates no others. A `change` or
    /// `input` of a form control brings its name and value in [`EventContext::params`], and a `keydown` or a `keyup` its
    /// key and the modifiers held, in [`EventContext::key`]. Without JavaScript the event is
    /// not sent: what must work without it belongs to a [`Link`] or a form (#9).
    ///
    /// `event` may name several events, separated by spaces, as Wicket's `AjaxEventBehavior("click keyup")`: the
    /// handler answers each, and [`EventContext::event`] tells which came. [`ajax_attributes`](Self::ajax_attributes)
    /// tunes how the client sends them: a throttle, a channel, a timeout.
    ///
    /// The behavior answers its events in the component's place; the component's own events of other names still
    /// reach it. The component must write an element of its own.
    ///
    /// # Panics
    ///
    /// When `event` names no event, or one with characters other than ASCII letters, digits, `-`, `_`, `.` and `:`: a
    /// mistake of the code.
    fn on<F>(self, event: impl Into<Cow<'static, str>>, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        Decorated::new(self).on(event, handler)
    }

    /// [`on`](Self::on) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    ///
    /// # Panics
    ///
    /// As [`on`](Self::on).
    fn on_async<F>(self, event: impl Into<Cow<'static, str>>, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        Decorated::new(self).on_async(event, handler)
    }

    /// Sends `event` of a field (#9), as `change`, by Ajax with its input, which the field takes before `handler`
    /// runs, as Wicket's `AjaxFormComponentUpdatingBehavior` (#64): an Ajax behavior, as [`on`](Self::on), for a
    /// field whose value the page shows elsewhere at once, such as a quantity whose total it updates.
    ///
    /// The field reads the values the event brings under its name ([`EventContext::field_name`]) and converts, checks
    /// and writes them into the state, as its form would on a submit ([`Field::update`](crate::form::Field::update));
    /// then `handler` runs, which [adds](EventContext::add) the components to render again. When the field refuses
    /// the input, the state stays as it was, the field gets its error message and keeps the input, which it shows
    /// again, and `handler` does not run: [`on_update_error`](Self::on_update_error)'s handler does, which adds the
    /// components that show the message, as the field and a feedback panel. Without one, the browser loads the
    /// page's new version whole, as after a refused submit.
    ///
    /// ```no_run
    /// # use bails::{ComponentExt, Handle, TextField, lens};
    /// # struct Order { quantity: u32, price: u32 }
    /// // Given to the label of the total and the feedback panel.
    /// let (total, feedback) = (Handle::new(), Handle::new());
    /// let quantity = TextField::new(lens!(Order => quantity))
    ///     .on_update("change", move |_: &mut Order, cx| cx.add(&total))
    ///     .on_update_error(move |_: &mut Order, cx| {
    ///         cx.add_self();
    ///         cx.add(&feedback);
    ///     });
    /// ```
    ///
    /// # Panics
    ///
    /// As [`on`](Self::on). An event for a component that is no field is answered with an error of kind
    /// [`Internal`](ErrorKind::Internal).
    fn on_update<F>(self, event: impl Into<Cow<'static, str>>, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        Decorated::new(self).on_update(event, handler)
    }

    /// [`on_update`](Self::on_update) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    ///
    /// # Panics
    ///
    /// As [`on_update`](Self::on_update).
    fn on_update_async<F>(self, event: impl Into<Cow<'static, str>>, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        Decorated::new(self).on_update_async(event, handler)
    }

    /// Runs `handler` when the field refused the input an [`on_update`](Self::on_update) event brought, once its
    /// error message was added, as Wicket's `onError`: it adds the components that show the message. What it changes
    /// in the state is dropped with the input.
    fn on_update_error<F>(self, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        Decorated::new(self).on_update_error(handler)
    }

    /// [`on_update_error`](Self::on_update_error) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    fn on_update_error_async<F>(self, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        Decorated::new(self).on_update_error_async(handler)
    }

    /// Submits the form around the component, or the component itself when it is one, when the browser sends `event`,
    /// or one of the events it names, separated by spaces, by Ajax (#1154): a filter form that applies as soon as a
    /// choice changes. The form is processed as with a [button](crate::Button) of its own, whose handler is `handler`:
    /// it runs once the form took its input, before the forms' own, and [`on_submit_error`](Self::on_submit_error)'s
    /// when it refused it. The event is then the form's `submit`, whichever fired it.
    ///
    /// [`ajax_attributes`](Self::ajax_attributes) tunes the calls: a debounce, a channel, a veil. Without the
    /// JavaScript client nothing is sent: give the form a button too.
    ///
    /// ```no_run
    /// # use bails::{ComponentExt, Handle, TextField, lens};
    /// # struct Search { term: String }
    /// let found = Handle::new(); // Given to the list of what was found.
    /// let term = TextField::new(lens!(Search => term)).submit_on("change", move |_: &mut Search, cx| cx.add(&found));
    /// ```
    ///
    /// # Panics
    ///
    /// As [`on`](Self::on).
    fn submit_on<F>(self, event: impl Into<Cow<'static, str>>, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        Decorated::new(self).submit_on(event, handler)
    }

    /// [`submit_on`](Self::submit_on) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    ///
    /// # Panics
    ///
    /// As [`submit_on`](Self::submit_on).
    fn submit_on_async<F>(self, event: impl Into<Cow<'static, str>>, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        Decorated::new(self).submit_on_async(event, handler)
    }

    /// [`submit_on`](Self::submit_on) for the form at `form`, a path from the page's root, wherever the component is. A
    /// [`Handle`](crate::Handle) in place of the path names the form that carries it (#1375), as for
    /// [`Button::submits`](crate::Button::submits).
    ///
    /// # Panics
    ///
    /// As [`on`](Self::on).
    fn submit_form_on<F>(self, form: impl Named, event: impl Into<Cow<'static, str>>, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        Decorated::new(self).submit_form_on(form, event, handler)
    }

    /// [`submit_form_on`](Self::submit_form_on) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    ///
    /// # Panics
    ///
    /// As [`submit_form_on`](Self::submit_form_on).
    fn submit_form_on_async<F>(
        self,
        form: impl Named,
        event: impl Into<Cow<'static, str>>,
        handler: F,
    ) -> Decorated<S, Self>
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        Decorated::new(self).submit_form_on_async(form, event, handler)
    }

    /// Runs `handler` when the form a [`submit_on`](Self::submit_on) event submitted refused its input, once its
    /// messages were added and before the forms' own `on_error`: it adds the components that show them. What it changes
    /// in the state is dropped with the input.
    fn on_submit_error<F>(self, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        Decorated::new(self).on_submit_error(handler)
    }

    /// [`on_submit_error`](Self::on_submit_error) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    fn on_submit_error_async<F>(self, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        Decorated::new(self).on_submit_error_async(handler)
    }

    /// Sends the field's input by Ajax each time the user changes it, which the field takes before `handler` runs, as
    /// Wicket's `OnChangeAjaxBehavior` (#186): [`on_update`](Self::on_update) of the event `input`, which the browser
    /// fires as the user types into a text field or a text area, picks an option, or checks a box or a radio button,
    /// a group's too ([`RadioChoice`](crate::RadioChoice), [`CheckBoxMultipleChoice`](crate::CheckBoxMultipleChoice)).
    ///
    /// From a control one types into, an `<input>` that takes text or a `<textarea>`, the client sends the input once
    /// the user stopped typing for [`TYPING_DEBOUNCE`], the newest in place of what
    /// waits; from the others at once. [`ajax_attributes`](Self::ajax_attributes) for `input` replace that debounce. A
    /// refused input runs [`on_update_error`](Self::on_update_error)'s handler, as `on_update`'s.
    ///
    /// ```no_run
    /// # use bails::{ComponentExt, Handle, TextArea, lens};
    /// # struct Note { text: String }
    /// // How many characters are left, as the user types: the handle is given to the label that tells.
    /// let left = Handle::new();
    /// let text = TextArea::new(lens!(Note => text)).on_change(move |_: &mut Note, cx| cx.add(&left));
    /// ```
    ///
    /// # Panics
    ///
    /// As [`on`](Self::on).
    fn on_change<F>(self, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        Decorated::new(self).on_change(handler)
    }

    /// [`on_change`](Self::on_change) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    fn on_change_async<F>(self, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        Decorated::new(self).on_change_async(handler)
    }

    /// Sets the attributes of the Ajax calls of `events` of the component's element (#186), as Wicket's
    /// `updateAjaxAttributes`: how the client sends them, with a [channel](crate::ajax::Channel), a
    /// [throttle](crate::ajax::Throttle), a timeout, a child selector. `events` names one event or several, separated
    /// by spaces, whatever sends them: the component's own, as a [`Link`]'s `click` or a form's `submit`, or a
    /// behavior's ([`on`](Self::on)). Attributes set again for an event add to those before, each set one winning; the
    /// application's listeners change them after
    /// ([`AjaxRequestListener::update_ajax_attributes`](crate::AjaxRequestListener::update_ajax_attributes)).
    ///
    /// ```no_run
    /// # use std::time::Duration;
    /// # use bails::ajax::{AjaxAttributes, Channel};
    /// # use bails::{ComponentExt, Handle, TextField, lens};
    /// # struct Search { text: String }
    /// # let results = Handle::new();
    /// // One search once the user stopped typing for 300 ms; a newer one takes the place of the one that waits.
    /// let text = TextField::new(lens!(Search => text))
    ///     .on_update("input", move |_: &mut Search, cx| cx.add(&results))
    ///     .ajax_attributes(
    ///         "input",
    ///         AjaxAttributes::new().debounce(Duration::from_millis(300)).channel(Channel::drop("search")),
    ///     );
    /// ```
    ///
    /// The element gets them in [`AJAX_ATTRIBUTE`](crate::ajax::AJAX_ATTRIBUTE) while it sends the events: not while the
    /// component is disabled. Without JavaScript they mean nothing.
    ///
    /// # Panics
    ///
    /// As [`on`](Self::on).
    fn ajax_attributes(self, events: &str, attributes: AjaxAttributes) -> Decorated<S, Self> {
        Decorated::new(self).ajax_attributes(events, attributes)
    }

    /// Veils the component's element alone while the calls of its own and of the components inside it wait or are on
    /// their way (#784), in place of the page's veil, as Advanced Widgets' `LocalVeilBehavior`: nothing for the page's
    /// delay, then a veil with a spinner over the element, which takes the clicks and keys meant for it. The element
    /// gets its markup id and [`LOCAL_VEIL_ATTRIBUTE`](crate::ajax::LOCAL_VEIL_ATTRIBUTE). The calls of another
    /// element veil it with [`AjaxAttributes::veil`].
    ///
    /// ```
    /// # use bails::{ComponentExt, Container, Decorated};
    /// let panel: Decorated<(), Container<()>> = Container::empty().local_veil();
    /// ```
    fn local_veil(self) -> Decorated<S, Self>
    where
        S: 'static,
    {
        Decorated::new(self).local_veil()
    }

    /// Has an Ajax update replace the component's element whole, `true`, as Wicket does, or morph it, `false`, whatever
    /// the application's default, [`AppBuilder::replace_updates`](crate::AppBuilder::replace_updates), says (#852). A
    /// replaced element loses what the user typed into it and what the page's scripts changed in it, the widgets in it
    /// start again, and the focus returns to the element with the id of the one that had it. Its element gets
    /// [`REPLACE_ATTRIBUTE`](crate::ajax::REPLACE_ATTRIBUTE): markup a script or a library changes, or whose structure
    /// changes whole on each update, is better replaced.
    ///
    /// ```
    /// # use bails::{ComponentExt, Container, Decorated};
    /// let chart: Decorated<(), Container<()>> = Container::empty().with_markup_id().replaced_on_update(true);
    /// ```
    fn replaced_on_update(self, on: bool) -> Decorated<S, Self>
    where
        S: 'static,
    {
        Decorated::new(self).replaced_on_update(on)
    }

    /// Sends the field's input by Ajax as `filter` says, which the field takes before `handler` runs, as Advanced
    /// Widgets' `FilterBehavior` (#784): once the user paused, without the page's veil, veiling the elements
    /// `filter` names while the field stays usable. `handler` [adds](EventContext::add) what the filter fills. As
    /// [`on_update`](Self::on_update) otherwise.
    ///
    /// ```no_run
    /// # use bails::{ComponentExt, Handle, TextField, lens};
    /// # use bails::ajax::Filter;
    /// # struct Search { text: String }
    /// # let rows = Handle::new();
    /// let field = TextField::new(lens!(Search => text))
    ///     .on_filter(&Filter::new().veil(&rows), move |_: &mut Search, cx| cx.add(&rows));
    /// ```
    ///
    /// # Panics
    ///
    /// As [`on_update`](Self::on_update).
    fn on_filter<F>(self, filter: &crate::ajax::Filter, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        Decorated::new(self).on_filter(filter, handler)
    }

    /// [`on_filter`](Self::on_filter) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    ///
    /// # Panics
    ///
    /// As [`on_filter`](Self::on_filter).
    fn on_filter_async<F>(self, filter: &crate::ajax::Filter, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        Decorated::new(self).on_filter_async(filter, handler)
    }

    /// Runs `handler` at each tick of `timer` (#186), as Wicket's `AbstractAjaxTimerBehavior`: the client sends the
    /// event [`TIMER_EVENT`](crate::ajax::TIMER_EVENT) from the component's element every [interval](Timer::every),
    /// while the page shows the element, the browser shows the page, the component is enabled and the timer
    /// [runs](Timer::when). Each tick is an event as the others: it waits its turn in the page's queue, with the state
    /// token of the answer before it, and shows no veil; the next tick is counted from its answer, so ticks never pile
    /// up behind a slow server. A tick that fails stops the timer until the page renders the element anew.
    ///
    /// ```no_run
    /// # use std::time::Duration;
    /// # use bails::ajax::Timer;
    /// # use bails::{ComponentExt, Label};
    /// # struct Job { progress: u32 }
    /// // The job's progress, asked for every second until it is done.
    /// let progress = Label::new(|job: &Job| job.progress)
    ///     .on_timer(Timer::every(Duration::from_secs(1)).when(|job: &Job| job.progress < 100), |job: &mut Job, cx| {
    ///         job.progress = (job.progress + 10).min(100);
    ///         cx.add_self();
    ///     });
    /// ```
    ///
    /// A tick is a request with the session's cookie, so a page that shows a timer keeps its session alive while the
    /// browser shows it, however long nobody touches it; hidden, it sends none, and the session ends after its timeout
    /// as any other. Without JavaScript there is no tick: the page shows what it rendered until it is loaded again.
    ///
    /// The server does not hold the client to the interval: a script can send the event as often as any other, so what
    /// limits the application's requests limits the ticks too. Each tick saves a version of the page's state, as every
    /// event does, within the store's limit of versions a page.
    ///
    /// A component takes any number of timers (#1442), its own and its behaviors', each with its interval and its
    /// condition: they tick on their own, the second with the event `timer-2`, as [`timer_event`] names it.
    fn on_timer<F>(self, timer: Timer<S>, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        Decorated::new(self).on_timer(timer, handler)
    }

    /// [`on_timer`](Self::on_timer) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    fn on_timer_async<F>(self, timer: Timer<S>, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        Decorated::new(self).on_timer_async(timer, handler)
    }

    /// Renders the component again at each tick of `timer` (#186), as Wicket's `AjaxSelfUpdatingTimerBehavior`: a
    /// clock, a job's progress, what another user changed, read again from the state as it loads. See
    /// [`on_timer`](Self::on_timer).
    ///
    /// ```no_run
    /// # use std::time::Duration;
    /// # use bails::ajax::Timer;
    /// # use bails::{ComponentExt, Label};
    /// # #[derive(Default)] struct Board;
    /// # fn now() -> String { String::new() }
    /// let clock = Label::new(|_: &Board| now()).self_updating(Timer::every(Duration::from_secs(1)));
    /// ```
    fn self_updating(self, timer: Timer<S>) -> Decorated<S, Self>
    where
        S: 'static,
    {
        Decorated::new(self).self_updating(timer)
    }

    /// Names the Ajax call listener `name` for the Ajax calls of the component's element (#152), as Wicket's
    /// `AjaxCallListener`: the client runs the handlers a page's script registered under `name` around each of them,
    /// `init`, `queued` when it waits its turn, `dropped` when it will never go (#1608), `before`, `precondition`, which
    /// cancels the call by returning `false`, `beforeSend`, `after`, `success`, `failure`, `complete` and `done`
    /// (`docs/ajax-protocol.md`). The page has no inline JavaScript: the element gets
    /// the name in [`CALL_LISTENERS_ATTRIBUTE`], after those named before.
    ///
    /// ```no_run
    /// # use bails::{ComponentExt, Handle, Link};
    /// # struct Order;
    /// # let orders = Handle::new();
    /// // With `Bails.ajaxCallListener('confirm-delete', { precondition: () => confirm('Delete it?') })` in a script.
    /// let delete = Link::new(move |_: &mut Order, cx| cx.add(&orders)).ajax_call_listener("confirm-delete");
    /// ```
    ///
    /// # Panics
    ///
    /// When `name` is empty or holds characters other than ASCII letters, digits, `-`, `_` and `.`: a mistake of the
    /// code.
    fn ajax_call_listener(self, name: impl Into<Cow<'static, str>>) -> Decorated<S, Self>
    where
        S: 'static,
    {
        Decorated::new(self).ajax_call_listener(name)
    }

    /// Subscribes the page to the pushes to `topic` while the component is on it (#13): its element gets the topic's
    /// token in [`PUSH_ATTRIBUTE`], signed for the page and its session, and the page opens its connection to the
    /// server, which brings it the pushes to the topic, to its session and to itself (see [`push`](crate::push)). For a
    /// component whose element gets what is pushed by itself, as a widget that reads the messages of
    /// `Bails.onMessage`; [`on_topic`](Self::on_topic) runs a handler on the server.
    ///
    /// The topic is a [`TopicOf`], declared once with the type of its data, or a [`Topic`] whose name is known only at
    /// run time. The component must write an element of its own.
    ///
    /// ```
    /// # use bails::{ComponentExt, Container};
    /// # use bails::push::TopicOf;
    /// # struct Board;
    /// const NEWS: TopicOf<()> = TopicOf::new("news");
    ///
    /// let news = Container::empty().subscribe_to(NEWS);
    /// # let _: &dyn bails::Component<Board> = &news;
    /// ```
    fn subscribe_to(self, topic: impl Into<Topic>) -> Decorated<S, Self> {
        Decorated::new(self).subscribe_to(topic)
    }

    /// [`subscribe_to`](Self::subscribe_to) for a topic given as text.
    ///
    /// # Panics
    ///
    /// When `topic` is no topic's name ([`Topic::new`]): a mistake of the code.
    #[deprecated(
        since = "0.2.0",
        note = "declare the topic, `const NOTES: TopicOf<Note> = TopicOf::new(\"notes\")`, and write `.subscribe_to(NOTES)`; \
                for a name known only at run time, `.subscribe_to(Topic::parse(name)?)`"
    )]
    fn subscribe(self, topic: impl Into<Cow<'static, str>>) -> Decorated<S, Self> {
        Decorated::new(self).subscribe_to(Topic::new(topic))
    }

    /// [`on_topic`](Self::on_topic) for a topic given as text, whose handler gets its data as any JSON, `null` for none.
    ///
    /// # Panics
    ///
    /// When `topic` is no topic's name ([`Topic::new`]): a mistake of the code.
    #[deprecated(
        since = "0.2.0",
        note = "declare the topic, `const NOTES: TopicOf<Note> = TopicOf::new(\"notes\")`, and write \
                `.on_topic(NOTES, |state, cx, note| …)`, whose handler gets the `Note`; for a name known only at run time, \
                `.on_topic(Topic::parse(name)?, |state, cx, data: serde_json::Value| …)`"
    )]
    fn on_push<F>(self, topic: impl Into<Cow<'static, str>>, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>, &serde_json::Value) + Send + Sync + 'static,
    {
        #[allow(deprecated)]
        Decorated::new(self).on_push(topic, handler)
    }

    /// Subscribes the page to the pushes to `topic`, as [`subscribe_to`](Self::subscribe_to), and runs `handler` when a
    /// push that reaches the page fires the topic ([`Push::fire_of`](crate::push::Push::fire_of)), with the data the push
    /// gave it, as the topic's type, as [`on`](Self::on) runs its handler: the element sends the event [`PUSH_EVENT`] by Ajax, in
    /// order with the page's other events, and the handler changes the state and [adds](EventContext::add) the
    /// components to render again, in a request of the page's own session, with its current state and data. So a page
    /// shows what changed for its own user, whoever pushed:
    ///
    /// ```no_run
    /// # use bails::{ComponentExt, Container};
    /// # use bails::push::TopicOf;
    /// # struct Board { last: String }
    /// #[derive(serde::Serialize, serde::Deserialize)]
    /// struct Note {
    ///     from: String,
    /// }
    ///
    /// const NOTES: TopicOf<Note> = TopicOf::new("notes");
    ///
    /// let notes = Container::empty().on_topic(NOTES, |board: &mut Board, cx, note| {
    ///     board.last = note.from;
    ///     cx.add_self();
    /// });
    /// ```
    ///
    /// The topic is a [`TopicOf`], declared once with the type of its data, or a [`Topic`] whose name is known only at
    /// run time, whose data is of the type the handler says, such as [`serde_json::Value`] for any.
    ///
    /// The data comes back from the browser, which could change it: take it as the user's input, as an event's
    /// parameters, not as what the server sent. Data that is no `T` is refused as a bad request, and `handler` does not
    /// run. While the component or one around it is disabled, the element sends no
    /// event. Without JavaScript nothing is pushed.
    ///
    /// The element gets an id, as with [`with_markup_id`](Self::with_markup_id), so the handler can render it again
    /// (#1877).
    fn on_topic<T, F>(self, topic: impl Into<TopicOf<T>>, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        T: serde::de::DeserializeOwned + 'static,
        F: Fn(&mut S, &mut EventContext<'_>, T) + Send + Sync + 'static,
    {
        Decorated::new(self).on_topic(topic, handler)
    }

    /// [`on_topic`](Self::on_topic) with a handler that gives a future (#1878), as one that asks the database: see
    /// [`handler`](crate::handler).
    ///
    /// ```no_run
    /// # use bails::{ComponentExt, Container};
    /// # use bails::push::TopicOf;
    /// # struct Board { last: String }
    /// # async fn text_of(id: u64) -> bails::Result<String> { Ok(String::new()) }
    /// const NOTES: TopicOf<u64> = TopicOf::new("notes");
    ///
    /// let notes = Container::empty().on_topic_async(NOTES, |board: &mut Board, cx, id| {
    ///     Box::pin(async move {
    ///         match text_of(id).await {
    ///             Ok(text) => board.last = text,
    ///             Err(error) => cx.fail(error),
    ///         }
    ///         cx.add_self();
    ///     })
    /// });
    /// ```
    fn on_topic_async<T, F>(self, topic: impl Into<TopicOf<T>>, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        T: serde::de::DeserializeOwned + 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>, T) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        Decorated::new(self).on_topic_async(topic, handler)
    }

    /// Runs `handler` once the file of a download the component's handler ordered came (#179,
    /// [`EventContext::download`]): saved, or taken by the browser. The client sends the event [`DOWNLOADED_EVENT`]
    /// from the component's element by Ajax, as [`on`](Self::on) sends its events, and the handler changes the state
    /// and [adds](EventContext::add) the components to render again, such as a button enabled again. Without the
    /// client it does not run.
    ///
    /// ```no_run
    /// # use bails::{ComponentExt, Download, Handle, Link};
    /// # struct Orders { exporting: bool }
    /// let table = Handle::new(); // Given to the table that has the resource.
    /// let export = Link::new(move |orders: &mut Orders, cx| {
    ///     orders.exporting = true;
    ///     cx.download(Download::resource(&table, "csv")).expect("a component's resource");
    /// })
    /// .on_downloaded(|orders: &mut Orders, cx| {
    ///     orders.exporting = false;
    ///     cx.add_self();
    /// });
    /// ```
    ///
    /// The component must write an element of its own.
    fn on_downloaded<F>(self, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        Decorated::new(self).on_downloaded(handler)
    }

    /// [`on_downloaded`](Self::on_downloaded) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    fn on_downloaded_async<F>(self, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        Decorated::new(self).on_downloaded_async(handler)
    }

    /// Asks the browser what it tells of itself, its time zone, languages and screen, as Wicket's
    /// `AjaxClientInfoBehavior` (#186): once the page shows the component's element, when it loads or when an Ajax
    /// answer adds it, the client sends the event [`CLIENT_INFO_EVENT`] from it by Ajax, without the veil. The server
    /// keeps what it brings in the session, a [`ClientInfo`](crate::client_info::ClientInfo) in place of the one before,
    /// and runs `handler`, which reads it with [`EventContext::client_info`] and [adds](EventContext::add) the
    /// components that show it; every request of the session reads it from then on. What is kept, and what is not
    /// trusted: see [`client_info`](crate::client_info).
    ///
    /// The time zone, the languages, the screen's size and the rest tell browsers apart, as fingerprints do: an
    /// application that asks for them says so in its privacy notice. Bails keeps them in the session alone, and drops
    /// them with it, at a logout and when it expires.
    ///
    /// ```
    /// # use bails::{ComponentExt, Label};
    /// # #[derive(Default)]
    /// # struct Visit;
    /// let zone = Label::new(|_: &Visit| "").on_client_info(|_: &mut Visit, cx| cx.add_self());
    /// ```
    ///
    /// It asks each time the element comes into the page, at every load of a page that shows it, and each answer
    /// replaces what the session kept, so the window's size is the latest. Without the client nothing is sent, and
    /// the session keeps none. The component must write an element of its own.
    fn on_client_info<F>(self, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        Decorated::new(self).on_client_info(handler)
    }

    /// [`on_client_info`](Self::on_client_info) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    fn on_client_info_async<F>(self, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        Decorated::new(self).on_client_info_async(handler)
    }

    /// Runs `handler` when a download the component's handler ordered failed (#179, [`EventContext::download`]), with
    /// how it failed: the status of its answer and its text, which come back from the browser (see
    /// [`DownloadFailure`]). Nothing was saved. The client sends the event [`DOWNLOAD_FAILED_EVENT`] from the
    /// component's element by Ajax, as [`on`](Self::on) sends its events; without such a handler, it shows its error
    /// message. Without the client it does not run: the browser shows the error page.
    ///
    /// The component must write an element of its own.
    fn on_download_failed<F>(self, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>, &DownloadFailure) + Send + Sync + 'static,
    {
        Decorated::new(self).on_download_failed(handler)
    }

    /// Runs `handler` when another component announces a payload of type `T` that reaches this one (#185,
    /// [`announce`](crate::announce)), as Wicket's `onEvent`: in the same request, once the event's handler is done.
    /// `handler` gets the payload, the state and the context, which acts for this component, as an Ajax behavior's
    /// handler does: it changes the state and [adds](EventContext::add) the components to render again, itself among
    /// them.
    ///
    /// ```no_run
    /// # use bails::{ComponentExt, Container};
    /// # struct Shop { saved: u32 }
    /// struct Saved {
    ///     name: String,
    /// }
    ///
    /// let summary = Container::empty().on_announce(|_saved: &Saved, shop: &mut Shop, cx| {
    ///     shop.saved += 1;
    ///     cx.add_self();
    /// });
    /// ```
    ///
    /// While the component or one around it is hidden or disabled, it hears nothing. A second handler for the same `T`
    /// replaces the first; handlers for other types, and the component's own listeners
    /// ([`Component::on_announcement`]), stay.
    fn on_announce<T, F>(self, handler: F) -> Decorated<S, Self>
    where
        S: 'static,
        T: Send + Sync + 'static,
        F: Fn(&T, &mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        Decorated::new(self).on_announce(handler)
    }

    /// Answers requests for the resource `name` with `handler` (#27), at the URL [`RenderContext::resource_url`]
    /// writes for it: `handler` gets the request's parameters, the state and the request's context, and gives the
    /// answer, as [`Component::on_resource`] does. The component's other resources stay its own.
    ///
    /// ```no_run
    /// # use bails::{Answer, ComponentExt, Container};
    /// # struct Orders { ids: Vec<u32> }
    /// let orders = Container::empty().with_resource("rows", |_params, orders: &mut Orders, _cx| {
    ///     Answer::json(&orders.ids)
    /// });
    /// ```
    ///
    /// # Panics
    ///
    /// When `name` starts with `behavior-`, as those of a [`Behavior`]'s resources do.
    fn with_resource<F>(self, name: impl Into<Cow<'static, str>>, handler: F) -> Decorated<S, Self>
    where
        F: Fn(&Params, &mut S, &ResourceContext<'_>) -> Result<Answer> + Send + Sync + 'static,
    {
        Decorated::new(self).with_resource(name, handler)
    }

    /// As [`with_resource`](Self::with_resource), for a handler that waits for a database or a service (#1860): it
    /// gives a boxed future. A file kept in the database is read only when it is asked for, by a user the page is
    /// shown to:
    ///
    /// ```no_run
    /// # use bails::{Answer, ComponentExt, Container, Params, ResourceContext, Result};
    /// # struct Order { id: u32 }
    /// # async fn invoice(_id: u32) -> Result<Vec<u8>> { Ok(Vec::new()) }
    /// let order = Container::empty().with_resource_async(
    ///     "invoice",
    ///     |_params: &Params, order: &mut Order, _cx: &ResourceContext<'_>| {
    ///         Box::pin(async move { Ok(Answer::bytes("application/pdf", invoice(order.id).await?)) })
    ///     },
    /// );
    /// ```
    ///
    /// # Panics
    ///
    /// As [`with_resource`](Self::with_resource).
    fn with_resource_async<F>(self, name: impl Into<Cow<'static, str>>, handler: F) -> Decorated<S, Self>
    where
        F: for<'a> Fn(&'a Params, &'a mut S, &'a ResourceContext<'_>) -> BoxFuture<'a, Result<Answer>>
            + Send
            + Sync
            + 'static,
    {
        Decorated::new(self).with_resource_async(name, handler)
    }
}

impl<S, C: Component<S>> ComponentExt<S> for C {}

/// A component with the additions of [`ComponentExt`]. Its own methods of the same names add to it, rather than
/// wrapping it again.
///
/// `PRESENCE` says whether it holds presence hooks ([`on_initialize`](ComponentExt::on_initialize),
/// [`on_remove`](ComponentExt::on_remove), [`on_readded`](ComponentExt::on_readded)) or a [`Behavior`], which may hear
/// its removal: they give it as `true`. One without them, around a component of a [deaf](Component::deaf) type, is of a deaf type too (#842), so a list of such
/// rows is not walked for the presence hooks.
///
/// `HANDLED` says whether it carries a [handle](ComponentExt::handle), which gives it as `true`. One without, around a
/// component of a [handleless](Component::handleless) type, is of a handleless type too (#1747), so a list of such rows
/// is not walked to find the components that carry one.
pub struct Decorated<S, C, const PRESENCE: bool = false, const HANDLED: bool = false> {
    inner: C,
    own: Decorations<S>,
}

/// What a [`Decorated`] adds to its component, whose type it does not depend on, so that a program compiles it once for
/// the state rather than for each component decorated (#1256).
struct Decorations<S> {
    /// It is shown while all of these say so (#1718).
    visible: Vec<Box<dyn Model<S, Value = bool>>>,
    /// It takes events while all of these say so.
    enabled: Vec<Box<dyn Model<S, Value = bool>>>,
    /// The name of its element in place of the template's (#1141).
    element_name: Option<Box<NameFn<S>>>,
    /// Whether its body renders without its element (#1141).
    body_only: Option<Box<dyn Model<S, Value = bool>>>,
    /// It is required while any of these says so.
    required: Vec<Box<dyn Model<S, Value = bool>>>,
    /// What names it, a field (#1382).
    label: Option<Box<LabelFn<S>>>,
    configures: Vec<Box<ConfigureFn<S>>>,
    loaders: Vec<Box<LoadersFn<S>>>,
    /// Its presence hooks (#766), each with the presence it runs for.
    presences: Vec<(Presence, Box<PresenceFn<S>>)>,
    /// Its render hooks (#766), each with the stage it runs at.
    stages: Vec<(Stage, Box<StageFn<S>>)>,
    /// What it needs of the access rule (#160).
    needs: Vec<Box<dyn Needed>>,
    /// The window its link opens (#1143).
    popup: Option<Popup>,
    placeholder: bool,
    /// Whether its element writes its markup id (#140).
    markup_id: bool,
    /// The handles it carries (#1373).
    handles: Vec<crate::Handle>,
    /// The language it renders in (#247).
    language: Option<Box<dyn Model<S, Value = Option<crate::Language>>>>,
    behaviors: Vec<AttributeBehavior<S>>,
    /// What it asks of the head (#1128).
    heads: Vec<Box<HeadFn<S>>>,
    /// The behaviors attached to it, each with the events it answers (#1128).
    attached: Vec<Attached<S>>,
    handlers: Vec<Handler<S>>,
    /// What runs when the field refused the input of an event that updates it.
    update_error: Option<Box<HandlerFn<S>>>,
    /// What runs when the form a `submit_on` event submitted refused its input.
    submit_error: Option<Box<HandlerFn<S>>>,
    resources: Vec<(Cow<'static, str>, Box<ResourceHandler<S>>)>,
    /// The topics the page subscribes to while the component is on it, each with the handler of its pushes (#13).
    topics: Vec<(Topic, Option<Box<PushHandler<S>>>)>,
    /// What runs when a download the component ordered failed (#179).
    download_failed: Option<Box<FailedHandler<S>>>,
    /// The types of payloads the component hears, each with its handler (#185).
    hears: Vec<(TypeId, Box<HearHandler<S>>)>,
    /// The attributes of the Ajax calls of its element's events, each event's in the order they came (#186).
    ajax: Vec<(Cow<'static, str>, AjaxAttributes)>,
    /// Its timers, each with what runs at its ticks (#186).
    timers: Vec<(Timer<S>, Box<HandlerFn<S>>)>,
}

/// What [`ComponentExt::on_configure`] runs.
type ConfigureFn<S> = dyn Fn(&S, &mut Configure) + Send + Sync;

/// What [`ComponentExt::loads`] declares.
type LoadersFn<S> = dyn Fn(&S, &mut Loads<'_>) + Send + Sync;
/// What [`ComponentExt::on_initialize`], [`ComponentExt::on_remove`] and [`ComponentExt::on_readded`] run.
type PresenceFn<S> = dyn Fn(&S, &mut HookContext<'_>) + Send + Sync;

/// What [`ComponentExt::element_name`] reads the name with.
type LabelFn<S> = dyn Fn(&S) -> MessageText + Send + Sync;
type NameFn<S> = dyn Fn(&S) -> Option<&'static str> + Send + Sync;

/// What [`ComponentExt::on_before_render`] and [`ComponentExt::on_after_render`] run.
type StageFn<S> = dyn Fn(&S, &mut RenderContext<'_>) + Send + Sync;

/// What [`ComponentExt::on_download_failed`] runs when a download failed.
type FailedHandler<S> = dyn Fn(&mut S, &mut EventContext<'_>, &DownloadFailure) + Send + Sync;

/// What [`ComponentExt::on_announce`] runs when an announcement reaches the component: its handler, for the payloads of
/// its type.
type HearHandler<S> = dyn Fn(&mut Announcement<'_, S>) + Send + Sync;

/// What [`ComponentExt::on_push`] runs when a push fires its topic.
type PushHandler<S> =
    dyn for<'a> Fn(&'a mut S, &'a mut EventContext<'_>, &serde_json::Value) -> BoxFuture<'a, ()> + Send + Sync;

/// An Ajax behavior: the events it answers, its handler, and whether the field takes the event's input first.
struct Handler<S> {
    events: Vec<Cow<'static, str>>,
    run: Box<HandlerFn<S>>,
    updates: bool,
    /// Whether the client waits for the user to stop typing into the element before it sends its `input` (#186).
    debounced: bool,
    /// The form the events submit (#1154), by its path or its handle (#1375), or `None` for the one around the component.
    submits: Option<Option<Address>>,
}

/// A behavior that submits a form (#1154), as a button of it.
struct Submitting<'a, S> {
    form: Option<&'a Address>,
    run: &'a HandlerFn<S>,
    refused: Option<&'a HandlerFn<S>>,
}

impl<S> crate::form::Submitter<S> for Submitting<'_, S> {
    fn form(&self) -> Option<String> {
        self.form?.path().map(str::to_owned)
    }

    fn form_handle(&self) -> Option<crate::Handle> {
        self.form?.handle()
    }

    fn submit<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        cx.keep_page();
        self.run.handle(state, cx)
    }

    fn refuse<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        match self.refused {
            Some(refused) => {
                cx.keep_page();
                refused.handle(state, cx)
            }
            None => Box::pin(ready(())),
        }
    }
}

/// What `handler` answers its event with.
fn handled(handler: BoxFuture<'_, ()>) -> BoxFuture<'_, Result<()>> {
    Box::pin(async move {
        handler.await;
        Ok(())
    })
}

/// The handler of an Ajax behavior, as [`Link`]'s.
type HandlerFn<S> = dyn EventHandler<S>;

/// What [`ComponentExt::with_resource`] answers a resource's requests with.
type ResourceHandler<S> =
    dyn for<'a> Fn(&'a Params, &'a mut S, &'a ResourceContext<'_>) -> BoxFuture<'a, Result<Answer>> + Send + Sync;

/// What [`ComponentExt::with_head`] runs.
type HeadFn<S> = dyn Fn(&S, &mut Head<'_>) + Send + Sync;

/// What [`ComponentExt::with_behavior`] attached.
struct Attached<S> {
    behavior: Box<dyn Behavior<S>>,
    events: Vec<Cow<'static, str>>,
    topics: Vec<Topic>,
    timer: Option<Timer<S>>,
    /// What the names of its resources start with in the component's.
    resources: String,
}

/// What the names of the behaviors' resources start with.
const BEHAVIOR_RESOURCES: &str = "behavior-";

struct AttributeBehavior<S> {
    name: Cow<'static, str>,
    kind: BehaviorKind,
    value: Option<Box<AttributeFn<S>>>,
    /// Whether the value is a [`Text`] (#243), whose attribute is checked at render.
    text: bool,
    /// Whether the value is a `bool`, whose attribute has no value (#1139).
    flag: bool,
}

/// What an attribute behavior reads its value with, for the component being rendered.
type AttributeFn<S> = dyn Fn(&S, &RenderContext<'_>) -> Result<Option<String>> + Send + Sync;

enum BehaviorKind {
    Set,
    Append(&'static str),
    /// The classes its value says whether the element has.
    Class(Cow<'static, str>),
    Remove,
}

impl<S> Decorations<S> {
    fn new() -> Self {
        Self {
            visible: Vec::new(),
            enabled: Vec::new(),
            element_name: None,
            body_only: None,
            required: Vec::new(),
            label: None,
            configures: Vec::new(),
            loaders: Vec::new(),
            presences: Vec::new(),
            stages: Vec::new(),
            needs: Vec::new(),
            popup: None,
            placeholder: false,
            markup_id: false,
            handles: Vec::new(),
            language: None,
            behaviors: Vec::new(),
            heads: Vec::new(),
            attached: Vec::new(),
            handlers: Vec::new(),
            update_error: None,
            submit_error: None,
            resources: Vec::new(),
            topics: Vec::new(),
            download_failed: None,
            hears: Vec::new(),
            ajax: Vec::new(),
            timers: Vec::new(),
        }
    }
}

impl<S, C> Decorated<S, C> {
    fn new(inner: C) -> Self {
        Self {
            inner,
            own: Decorations::new(),
        }
    }
}

impl<S, C, const PRESENCE: bool, const HANDLED: bool> Decorated<S, C, PRESENCE, HANDLED> {
    /// The same, with presence hooks (#842).
    fn heard(self) -> Decorated<S, C, true, HANDLED> {
        Decorated {
            inner: self.inner,
            own: self.own,
        }
    }

    /// Shown only while `visible` gives `true`, and while each `visible_when` before it does (#1718).
    pub fn visible_when(mut self, visible: impl Model<S, Value = bool> + 'static) -> Self {
        self.own.visible.push(Box::new(visible));
        self
    }

    /// Takes events only while `enabled` gives `true`, besides what lets it take them already.
    pub fn enabled_when(mut self, enabled: impl Model<S, Value = bool> + 'static) -> Self {
        self.own.enabled.push(Box::new(enabled));
        self
    }

    /// Required only while `required` gives `true`, besides what required it already: see
    /// [`ComponentExt::required_when`].
    pub fn required_when(mut self, required: impl Model<S, Value = bool> + 'static) -> Self {
        self.own.required.push(Box::new(required));
        self
    }

    /// Names the field by what `label` gives, in place of what named it: see [`ComponentExt::label`].
    pub fn label<M>(mut self, label: M) -> Self
    where
        M: Model<S> + 'static,
        M::Value: Into<MessageText>,
    {
        self.own.label = Some(Box::new(move |state: &S| label.get(state).into()));
        self
    }

    /// Runs `configure` in its configure step, after those given before: see [`ComponentExt::on_configure`].
    pub fn on_configure(mut self, configure: impl Fn(&S, &mut Configure) + Send + Sync + 'static) -> Self {
        self.own.configures.push(Box::new(configure));
        self
    }

    /// Loads what `loader` loads for each request it renders in, besides the loaders given before (#769).
    pub fn loads(mut self, loader: impl Loader<S>) -> Self {
        self.own.loaders.push(Box::new(move |state: &S, loads: &mut Loads<'_>| {
            loads.load(&loader, state)
        }));
        self
    }

    /// Runs `hook` when it is initialized, after those given before: see [`ComponentExt::on_initialize`].
    pub fn on_initialize(
        self,
        hook: impl Fn(&S, &mut HookContext<'_>) + Send + Sync + 'static,
    ) -> Decorated<S, C, true, HANDLED> {
        let mut heard = self.heard();
        heard.own.presences.push((Presence::Initialized, Box::new(hook)));
        heard
    }

    /// Runs `hook` when it is removed, after those given before: see [`ComponentExt::on_remove`].
    pub fn on_remove(
        self,
        hook: impl Fn(&S, &mut HookContext<'_>) + Send + Sync + 'static,
    ) -> Decorated<S, C, true, HANDLED> {
        let mut heard = self.heard();
        heard.own.presences.push((Presence::Removed, Box::new(hook)));
        heard
    }

    /// Runs `hook` when it is readded, after those given before: see [`ComponentExt::on_readded`].
    pub fn on_readded(
        self,
        hook: impl Fn(&S, &mut HookContext<'_>) + Send + Sync + 'static,
    ) -> Decorated<S, C, true, HANDLED> {
        let mut heard = self.heard();
        heard.own.presences.push((Presence::Readded, Box::new(hook)));
        heard
    }

    /// Asks for the head items `head` adds, after those given before: see [`ComponentExt::with_head`].
    pub fn with_head(mut self, head: impl Fn(&S, &mut Head<'_>) + Send + Sync + 'static) -> Self {
        self.own.heads.push(Box::new(head));
        self
    }

    /// Attaches `behavior`, after those attached before: see [`ComponentExt::with_behavior`].
    ///
    /// # Panics
    ///
    /// As [`ComponentExt::with_behavior`].
    pub fn with_behavior<B: Behavior<S> + 'static>(self, behavior: B) -> Decorated<S, C, true, HANDLED> {
        let mut heard = self.heard();
        let events = behavior.events();
        let events = if events.trim().is_empty() {
            Vec::new()
        } else {
            event_names(events)
        };
        // By its type, so that one attached inside a wrapper of the component, which counts its own, does not clash.
        let kind = format!(
            "{BEHAVIOR_RESOURCES}{:016x}-",
            crate::hooks::hash(std::any::type_name::<B>())
        );
        let same = heard
            .own
            .attached
            .iter()
            .filter(|attached| attached.resources.starts_with(&kind))
            .count();
        heard.own.attached.push(Attached {
            topics: behavior.topics(),
            timer: behavior.timer(),
            resources: format!("{kind}{same}-"),
            behavior: Box::new(behavior),
            events,
        });
        heard
    }

    /// Runs `hook` before it renders, after those given before: see [`ComponentExt::on_before_render`].
    pub fn on_before_render(mut self, hook: impl Fn(&S, &mut RenderContext<'_>) + Send + Sync + 'static) -> Self {
        self.own.stages.push((Stage::Before, Box::new(hook)));
        self
    }

    /// Runs `hook` after it renders, after those given before: see [`ComponentExt::on_after_render`].
    pub fn on_after_render(mut self, hook: impl Fn(&S, &mut RenderContext<'_>) + Send + Sync + 'static) -> Self {
        self.own.stages.push((Stage::After, Box::new(hook)));
        self
    }

    /// Shown, disabled or hidden as the application's access rule answers for `need` (#160), besides the needs given
    /// before: see [`ComponentExt::needs`].
    pub fn needs<N: PartialEq + Clone + Send + Sync + 'static>(mut self, need: N) -> Self {
        self.own.needs.push(Box::new(Need(need)));
        self
    }

    /// Renders a placeholder with its id while invisible.
    pub fn with_placeholder(mut self) -> Self {
        self.own.placeholder = true;
        self
    }

    /// Renders in the language `language` gives (#247): see [`ComponentExt::language`].
    pub fn language(mut self, language: impl Model<S, Value = Option<crate::Language>> + 'static) -> Self {
        self.own.language = Some(Box::new(language));
        self
    }

    /// Carries `handle`, besides those it carried: see [`ComponentExt::handle`].
    pub fn handle(self, handle: crate::Handle) -> Decorated<S, C, PRESENCE, true> {
        let mut handled = Decorated {
            inner: self.inner,
            own: self.own,
        };
        handled.own.handles.push(handle);
        handled.with_markup_id()
    }

    /// Writes its markup id on its element: see [`ComponentExt::with_markup_id`].
    pub fn with_markup_id(mut self) -> Self {
        self.own.markup_id = true;
        self
    }

    /// Sets the attribute `name` to `value`'s value, or removes it when that is `None`; a [`Text`] only into an
    /// attribute people read or hear: see [`ComponentExt::set_attribute`].
    ///
    /// # Panics
    ///
    /// When `value` gives a [`Text`] and `name` is not an attribute people read or hear.
    pub fn set_attribute<M>(self, name: impl Into<Cow<'static, str>>, value: M) -> Self
    where
        S: 'static,
        M: Model<S> + 'static,
        M::Value: AttributeValue,
    {
        self.attribute(name, BehaviorKind::Set, Some(value))
    }

    /// Appends `value`'s value to the attribute `name`, after `separator`; adds nothing when that is `None`. A
    /// [`Text`] goes only where [`set_attribute`](Self::set_attribute) takes one.
    ///
    /// # Panics
    ///
    /// When `value` gives a [`Text`] and `name` is not an attribute people read or hear.
    pub fn append_attribute<M>(self, name: impl Into<Cow<'static, str>>, value: M, separator: &'static str) -> Self
    where
        S: 'static,
        M: Model<S> + 'static,
        M::Value: AttributeValue,
    {
        self.attribute(name, BehaviorKind::Append(separator), Some(value))
    }

    /// Opens the page of the `<a>` in the window `popup`: see [`ComponentExt::opens_popup`].
    pub fn opens_popup(mut self, popup: Popup) -> Self {
        self.own.popup = Some(popup);
        self
    }

    /// Names the element `name`'s value in place of the template's name: see [`ComponentExt::element_name`].
    pub fn element_name<M>(mut self, name: M) -> Self
    where
        M: Model<S> + 'static,
        M::Value: Into<Option<&'static str>>,
    {
        self.own.element_name = Some(Box::new(move |state| name.get(state).into()));
        self
    }

    /// Writes the body without the element while `body_only` is true: see [`ComponentExt::body_only_when`].
    pub fn body_only_when(mut self, body_only: impl Model<S, Value = bool> + 'static) -> Self {
        self.own.body_only = Some(Box::new(body_only));
        self
    }

    /// Adds the class `name` while `on` is true, and takes it out while it is not: see [`ComponentExt::class_when`].
    pub fn class_when(mut self, name: impl Into<Cow<'static, str>>, on: impl Model<S, Value = bool> + 'static) -> Self
    where
        S: 'static,
    {
        self.own.behaviors.push(AttributeBehavior {
            name: Cow::Borrowed("class"),
            kind: BehaviorKind::Class(name.into()),
            value: Some(Box::new(move |state, _| Ok(on.get(state).then(String::new)))),
            text: false,
            flag: false,
        });
        self
    }

    /// Removes the attribute `name`.
    pub fn remove_attribute(mut self, name: impl Into<Cow<'static, str>>) -> Self {
        self.own.behaviors.push(AttributeBehavior {
            name: name.into(),
            kind: BehaviorKind::Remove,
            value: None,
            text: false,
            flag: false,
        });
        self
    }

    /// Runs `handler` when the browser sends `event`, or one of the events it names, separated by spaces, to the
    /// component's element, by Ajax: see [`ComponentExt::on`].
    ///
    /// # Panics
    ///
    /// When `event` names no event, or one with characters other than ASCII letters, digits, `-`, `_`, `.` and `:`.
    pub fn on<F>(self, event: impl Into<Cow<'static, str>>, handler: F) -> Self
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.handler(event.into(), Box::new(handler), false)
    }

    /// [`on`](Self::on) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    ///
    /// # Panics
    ///
    /// As [`on`](Self::on).
    pub fn on_async<F>(self, event: impl Into<Cow<'static, str>>, handler: F) -> Self
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        self.handler(event.into(), Box::new(Awaited(handler)), false)
    }

    /// Sends `event` of the field by Ajax with its input, which the field takes before `handler` runs: see
    /// [`ComponentExt::on_update`].
    ///
    /// # Panics
    ///
    /// When `event` is empty or holds characters other than ASCII letters, digits, `-`, `_`, `.` and `:`.
    pub fn on_update<F>(self, event: impl Into<Cow<'static, str>>, handler: F) -> Self
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.handler(event.into(), Box::new(handler), true)
    }

    /// [`on_update`](Self::on_update) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    ///
    /// # Panics
    ///
    /// As [`on_update`](Self::on_update).
    pub fn on_update_async<F>(self, event: impl Into<Cow<'static, str>>, handler: F) -> Self
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        self.handler(event.into(), Box::new(Awaited(handler)), true)
    }

    /// Submits the form around the component on `event`: see [`ComponentExt::submit_on`].
    ///
    /// # Panics
    ///
    /// When `event` names no event, or one with characters other than ASCII letters, digits, `-`, `_`, `.` and `:`.
    pub fn submit_on<F>(self, event: impl Into<Cow<'static, str>>, handler: F) -> Self
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.submitting(event.into(), None, Box::new(handler))
    }

    /// [`submit_on`](Self::submit_on) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    ///
    /// # Panics
    ///
    /// As [`submit_on`](Self::submit_on).
    pub fn submit_on_async<F>(self, event: impl Into<Cow<'static, str>>, handler: F) -> Self
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        self.submitting(event.into(), None, Box::new(Awaited(handler)))
    }

    /// Submits the form at `form` on `event`: see [`ComponentExt::submit_form_on`].
    ///
    /// # Panics
    ///
    /// When `event` names no event, or one with characters other than ASCII letters, digits, `-`, `_`, `.` and `:`.
    pub fn submit_form_on<F>(self, form: impl Named, event: impl Into<Cow<'static, str>>, handler: F) -> Self
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.submitting(event.into(), Some(form.address()), Box::new(handler))
    }

    /// [`submit_form_on`](Self::submit_form_on) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    ///
    /// # Panics
    ///
    /// As [`submit_form_on`](Self::submit_form_on).
    pub fn submit_form_on_async<F>(self, form: impl Named, event: impl Into<Cow<'static, str>>, handler: F) -> Self
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        self.submitting(event.into(), Some(form.address()), Box::new(Awaited(handler)))
    }

    /// Runs `handler` when the form refused its input: see [`ComponentExt::on_submit_error`].
    pub fn on_submit_error<F>(mut self, handler: F) -> Self
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.own.submit_error = Some(Box::new(handler));
        self
    }

    /// [`on_submit_error`](Self::on_submit_error) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    pub fn on_submit_error_async<F>(mut self, handler: F) -> Self
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        self.own.submit_error = Some(Box::new(Awaited(handler)));
        self
    }

    /// Sends the field's input by Ajax each time the user changes it, which the field takes before `handler` runs: see
    /// [`ComponentExt::on_change`].
    pub fn on_change<F>(self, handler: F) -> Self
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        let mut decorated = self.handler(Cow::Borrowed("input"), Box::new(handler), true);
        if let Some(handler) = decorated.own.handlers.last_mut() {
            handler.debounced = true;
        }
        decorated
    }

    /// [`on_change`](Self::on_change) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    pub fn on_change_async<F>(self, handler: F) -> Self
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        let mut decorated = self.handler(Cow::Borrowed("input"), Box::new(Awaited(handler)), true);
        if let Some(handler) = decorated.own.handlers.last_mut() {
            handler.debounced = true;
        }
        decorated
    }

    /// Runs `handler` once the file of a download the component ordered came: see [`ComponentExt::on_downloaded`].
    pub fn on_downloaded<F>(self, handler: F) -> Self
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.handler(Cow::Borrowed(DOWNLOADED_EVENT), Box::new(handler), false)
    }

    /// [`on_downloaded`](Self::on_downloaded) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    pub fn on_downloaded_async<F>(self, handler: F) -> Self
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        self.handler(Cow::Borrowed(DOWNLOADED_EVENT), Box::new(Awaited(handler)), false)
    }

    /// Asks the browser what it tells of itself, which the session keeps before `handler` runs: see
    /// [`ComponentExt::on_client_info`].
    pub fn on_client_info<F>(self, handler: F) -> Self
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        let run = KeepsClientInfo(handler);
        self.handler(Cow::Borrowed(CLIENT_INFO_EVENT), Box::new(run), false)
    }

    /// [`on_client_info`](Self::on_client_info) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    pub fn on_client_info_async<F>(self, handler: F) -> Self
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        let run = KeepsClientInfo(Awaited(handler));
        self.handler(Cow::Borrowed(CLIENT_INFO_EVENT), Box::new(run), false)
    }

    /// Runs `handler` when a download the component ordered failed: see [`ComponentExt::on_download_failed`].
    pub fn on_download_failed<F>(mut self, handler: F) -> Self
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>, &DownloadFailure) + Send + Sync + 'static,
    {
        self.own.download_failed = Some(Box::new(handler));
        self
    }

    /// Runs `handler` when the field refused the input of an event that updates it: see
    /// [`ComponentExt::on_update_error`].
    pub fn on_update_error<F>(mut self, handler: F) -> Self
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.own.update_error = Some(Box::new(handler));
        self
    }

    /// [`on_update_error`](Self::on_update_error) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    pub fn on_update_error_async<F>(mut self, handler: F) -> Self
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        self.own.update_error = Some(Box::new(Awaited(handler)));
        self
    }

    fn submitting(self, event: Cow<'static, str>, form: Option<Address>, run: Box<HandlerFn<S>>) -> Self {
        let mut decorated = self.handler(event, run, false);
        if let Some(handler) = decorated.own.handlers.last_mut() {
            handler.submits = Some(form);
        }
        decorated
    }

    fn handler(mut self, event: Cow<'static, str>, run: Box<HandlerFn<S>>, updates: bool) -> Self {
        self.own.handler(event, run, updates);
        self
    }

    /// Veils the component's element alone while its calls wait: see [`ComponentExt::local_veil`].
    pub fn local_veil(self) -> Self
    where
        S: 'static,
    {
        self.with_markup_id()
            .set_attribute(crate::ajax::LOCAL_VEIL_ATTRIBUTE, crate::Constant(String::new()))
    }

    /// Has an Ajax update replace the element whole or morph it: see [`ComponentExt::replaced_on_update`].
    pub fn replaced_on_update(self, on: bool) -> Self
    where
        S: 'static,
    {
        self.set_attribute(
            crate::ajax::REPLACE_ATTRIBUTE,
            crate::Constant(if on { "1" } else { "0" }),
        )
    }

    /// Sends the field's input as `filter` says, which the field takes before `handler` runs: see
    /// [`ComponentExt::on_filter`].
    pub fn on_filter<F>(self, filter: &crate::ajax::Filter, handler: F) -> Self
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        let event = filter.event().to_owned();
        self.on_update(event.clone(), handler)
            .ajax_attributes(&event, filter.attributes())
    }

    /// [`on_filter`](Self::on_filter) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    ///
    /// # Panics
    ///
    /// As [`on_filter`](Self::on_filter).
    pub fn on_filter_async<F>(self, filter: &crate::ajax::Filter, handler: F) -> Self
    where
        S: 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        let event = filter.event().to_owned();
        self.on_update_async(event.clone(), handler)
            .ajax_attributes(&event, filter.attributes())
    }

    /// Sets the attributes of the Ajax calls of `events` of the component's element: see
    /// [`ComponentExt::ajax_attributes`].
    ///
    /// # Panics
    ///
    /// When `events` names no event, or one with characters other than ASCII letters, digits, `-`, `_`, `.` and `:`.
    pub fn ajax_attributes(mut self, events: &str, attributes: AjaxAttributes) -> Self {
        for event in event_names(Cow::Owned(events.to_owned())) {
            self.own.ajax.push((event, attributes.clone()));
        }
        self
    }

    /// Runs `handler` at each tick of `timer`: see [`ComponentExt::on_timer`].
    pub fn on_timer<F>(mut self, timer: Timer<S>, handler: F) -> Self
    where
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.own.timers.push((timer, Box::new(handler)));
        self
    }

    /// [`on_timer`](Self::on_timer) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    pub fn on_timer_async<F>(mut self, timer: Timer<S>, handler: F) -> Self
    where
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        self.own.timers.push((timer, Box::new(Awaited(handler))));
        self
    }

    /// Renders the component again at each tick of `timer`: see [`ComponentExt::self_updating`].
    pub fn self_updating(self, timer: Timer<S>) -> Self {
        self.with_markup_id().on_timer(timer, |_: &mut S, cx| {
            cx.add_self();
        })
    }

    /// Names the Ajax call listener `name` for the Ajax calls of the component's element: see
    /// [`ComponentExt::ajax_call_listener`].
    ///
    /// # Panics
    ///
    /// When `name` is empty or holds characters other than ASCII letters, digits, `-`, `_` and `.`.
    pub fn ajax_call_listener(self, name: impl Into<Cow<'static, str>>) -> Self
    where
        S: 'static,
    {
        let name = name.into();
        assert!(
            !name.is_empty()
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')),
            "`{name}` is no Ajax call listener's name: ASCII letters, digits, `-`, `_` and `.`"
        );
        self.append_attribute(CALL_LISTENERS_ATTRIBUTE, Constant(name.into_owned()), " ")
    }

    /// Subscribes the page to the pushes to `topic` while the component is on it: see
    /// [`ComponentExt::subscribe_to`].
    pub fn subscribe_to(self, topic: impl Into<Topic>) -> Self {
        self.topic(topic.into(), None)
    }

    /// [`subscribe_to`](Self::subscribe_to) for a topic given as text: see [`ComponentExt::subscribe`].
    ///
    /// # Panics
    ///
    /// When `topic` is no topic's name.
    #[deprecated(
        since = "0.2.0",
        note = "declare the topic, `const NOTES: TopicOf<Note> = TopicOf::new(\"notes\")`, and write `.subscribe_to(NOTES)`; \
                for a name known only at run time, `.subscribe_to(Topic::parse(name)?)`"
    )]
    pub fn subscribe(self, topic: impl Into<Cow<'static, str>>) -> Self {
        self.subscribe_to(Topic::new(topic))
    }

    /// [`on_topic`](Self::on_topic) for a topic given as text, whose data is any JSON: see [`ComponentExt::on_push`].
    ///
    /// # Panics
    ///
    /// When `topic` is no topic's name.
    #[deprecated(
        since = "0.2.0",
        note = "declare the topic, `const NOTES: TopicOf<Note> = TopicOf::new(\"notes\")`, and write \
                `.on_topic(NOTES, |state, cx, note| …)`, whose handler gets the `Note`; for a name known only at run time, \
                `.on_topic(Topic::parse(name)?, |state, cx, data: serde_json::Value| …)`"
    )]
    pub fn on_push<F>(self, topic: impl Into<Cow<'static, str>>, handler: F) -> Self
    where
        S: 'static,
        F: Fn(&mut S, &mut EventContext<'_>, &serde_json::Value) + Send + Sync + 'static,
    {
        let run: Box<PushHandler<S>> = Box::new(move |state, cx, data| {
            handler(state, cx, data);
            Box::pin(ready(()))
        });
        self.topic(Topic::new(topic), Some(run))
    }

    /// [`on_topic`](Self::on_topic) with a handler that gives a future (#1878): see [`ComponentExt::on_topic_async`].
    pub fn on_topic_async<T, F>(self, topic: impl Into<TopicOf<T>>, handler: F) -> Self
    where
        S: 'static,
        T: serde::de::DeserializeOwned + 'static,
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>, T) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        let topic = topic.into();
        let read = topic.clone();
        let run: Box<PushHandler<S>> = Box::new(move |state, cx, data| match crate::push::read(&read, data) {
            Ok(data) => handler(state, cx, data),
            Err(error) => {
                cx.fail(error);
                Box::pin(ready(()))
            }
        });
        self.topic(topic.into(), Some(run))
    }

    /// Subscribes the page to the pushes to `topic`, and runs `handler` when one fires it, with its data: see
    /// [`ComponentExt::on_topic`].
    pub fn on_topic<T, F>(self, topic: impl Into<TopicOf<T>>, handler: F) -> Self
    where
        S: 'static,
        T: serde::de::DeserializeOwned + 'static,
        F: Fn(&mut S, &mut EventContext<'_>, T) + Send + Sync + 'static,
    {
        let topic = topic.into();
        let read = topic.clone();
        self.topic(
            topic.into(),
            Some(Box::new(move |state, cx, data| {
                match crate::push::read(&read, data) {
                    Ok(data) => handler(state, cx, data),
                    Err(error) => cx.fail(error),
                }
                Box::pin(ready(()))
            })),
        )
    }

    /// Subscribes to `topic`, with `handler` in place of what the component had for it.
    fn topic(mut self, topic: Topic, handler: Option<Box<PushHandler<S>>>) -> Self {
        self.own.topic(topic, handler);
        self
    }

    /// Runs `handler` when an announcement of a `T` reaches the component, in place of a handler it had for `T`: see
    /// [`ComponentExt::on_announce`].
    pub fn on_announce<T, F>(mut self, handler: F) -> Self
    where
        S: 'static,
        T: Send + Sync + 'static,
        F: Fn(&T, &mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        let kind = TypeId::of::<T>();
        self.own.hears.retain(|(other, _)| *other != kind);
        self.own.hears.push((
            kind,
            Box::new(move |announcement: &mut Announcement<'_, S>| {
                announcement.hear(|payload: &T, state: &mut S, cx: &mut EventContext<'_>| {
                    handler(payload, state, cx);
                    Ok(())
                });
            }),
        ));
        self
    }

    /// Answers requests for the resource `name` with `handler`, in place of a handler it had for it.
    ///
    /// # Panics
    ///
    /// As [`ComponentExt::with_resource`].
    pub fn with_resource<F>(self, name: impl Into<Cow<'static, str>>, handler: F) -> Self
    where
        F: Fn(&Params, &mut S, &ResourceContext<'_>) -> Result<Answer> + Send + Sync + 'static,
    {
        self.with_resource_async(name, move |params: &Params, state: &mut S, cx: &ResourceContext<'_>| {
            Box::pin(ready(handler(params, state, cx)))
        })
    }

    /// As [`with_resource`](Self::with_resource), for a handler that waits: see [`ComponentExt::with_resource_async`].
    ///
    /// # Panics
    ///
    /// As [`ComponentExt::with_resource`].
    pub fn with_resource_async<F>(mut self, name: impl Into<Cow<'static, str>>, handler: F) -> Self
    where
        F: for<'a> Fn(&'a Params, &'a mut S, &'a ResourceContext<'_>) -> BoxFuture<'a, Result<Answer>>
            + Send
            + Sync
            + 'static,
    {
        let name = name.into();
        assert!(
            !name.starts_with(BEHAVIOR_RESOURCES),
            "`{name}` is no component's resource: `{BEHAVIOR_RESOURCES}` starts the names of the behaviors' own"
        );
        self.own.resources.retain(|(other, _)| *other != name);
        self.own.resources.push((name, Box::new(handler)));
        self
    }

    fn attribute<M>(mut self, name: impl Into<Cow<'static, str>>, kind: BehaviorKind, value: Option<M>) -> Self
    where
        S: 'static,
        M: Model<S> + 'static,
        M::Value: AttributeValue,
    {
        let name = name.into();
        let text = <M::Value as AttributeValue>::TEXT;
        if text && let Some(why) = takes_no_text(&name.to_ascii_lowercase()) {
            panic!(
                "a text cannot go into the attribute `{name}`: {why}. {}",
                where_texts_go()
            );
        }
        let flag = <M::Value as AttributeValue>::FLAG;
        assert!(
            !(flag && is_worded(&name)),
            "a `bool` writes `{name}` without a value, or not at all, but its value is a word, `true` or `false`: give \
             it as a text"
        );
        let value = value.map(|model| -> Box<AttributeFn<S>> {
            Box::new(move |state: &S, cx: &RenderContext<'_>| model.get(state).into_attribute(cx))
        });
        self.own.behaviors.push(AttributeBehavior {
            name,
            kind,
            value,
            text,
            flag,
        });
        self
    }
}

/// Has the next element opened, `markup`'s, open its page in the window `popup` (#1143).
fn write_popup(popup: &Popup, markup: &Markup, cx: &mut RenderContext<'_>) -> Result<()> {
    let Some(link) = markup.element().filter(|element| element.is("a")) else {
        return Err(Error::new(
            ErrorKind::Internal,
            format!(
                "`{}` at {} opens a popup, which needs an <a>",
                cx.path(),
                markup.location()
            ),
        ));
    };
    if !cx.is_enabled() {
        return Ok(());
    }
    let set = |value: &str| ChangeKind::Set(Some(RenderContext::escape(value)));
    cx.change(Cow::Borrowed(POPUP_ATTRIBUTE), set(popup.features()), true);
    cx.change(Cow::Borrowed("target"), set(popup.name()), true);
    if let Some(topic) = popup.closed() {
        cx.change(Cow::Borrowed(POPUP_CLOSED_ATTRIBUTE), set(topic), true);
    }
    // A tab the browser opens itself, which may show another site, cannot reach the page.
    let rel = link.attribute("rel").unwrap_or_default();
    if !rel
        .split_ascii_whitespace()
        .any(|word| word.eq_ignore_ascii_case("noopener"))
    {
        cx.change(
            Cow::Borrowed("rel"),
            ChangeKind::Append("noopener".to_owned(), " "),
            true,
        );
    }
    Ok(())
}

/// Whether the attribute `name` says yes or no with a word, so it means nothing without a value.
fn is_worded(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("aria-") || matches!(name.as_str(), "contenteditable" | "draggable" | "spellcheck")
}

/// Refuses a [`Text`] in the `value` of `markup`'s element unless it is an `<input>` whose `type`, in the template, makes
/// its value its caption (#243), as a template's `bails:message-value` (#242): a field's value is what it holds, never
/// a text.
fn caption(markup: &Markup, cx: &RenderContext<'_>) -> Result<()> {
    let element = markup.element();
    let is_caption = element.is_some_and(|element| {
        element.name().eq_ignore_ascii_case("input")
            && element
                .attribute("type")
                .is_some_and(|kind| CAPTION_TYPES.iter().any(|caption| kind.eq_ignore_ascii_case(caption)))
    });
    if is_caption {
        return Ok(());
    }
    Err(Error::new(
        ErrorKind::Internal,
        format!(
            "at {}: a text goes into the `value` of `{}`'s <{}> only when it is an <input> whose `type` is {}, \
             written in the template: its value is its caption; a field's value is what it holds, never a text",
            markup.location(),
            cx.path(),
            element.map_or("", |element| element.name()),
            caption_types()
        ),
    ))
}

/// The names of the events `events` names, separated by spaces, each once.
///
/// # Panics
///
/// When it names none, or one with characters other than ASCII letters, digits, `-`, `_`, `.` and `:`: a mistake of the
/// code.
fn event_names(events: Cow<'static, str>) -> Vec<Cow<'static, str>> {
    let names: Vec<Cow<'static, str>> = match &events {
        Cow::Borrowed(one) if !one.is_empty() && !one.contains(char::is_whitespace) => vec![Cow::Borrowed(*one)],
        _ => events
            .split_whitespace()
            .map(|name| Cow::Owned(name.to_owned()))
            .collect(),
    };
    assert!(!names.is_empty(), "`{events}` names no event");
    let mut unique: Vec<Cow<'static, str>> = Vec::with_capacity(names.len());
    for name in names {
        assert!(
            crate::event::is_event_name(&name),
            "`{name}` is no event's name: ASCII letters, digits, `-`, `_`, `.` and `:`"
        );
        if !unique.contains(&name) {
            unique.push(name);
        }
    }
    unique
}

/// The types of `<input>` one does not type into, as the client's.
const NOT_TYPED: [&str; 10] = [
    "checkbox", "radio", "file", "hidden", "submit", "button", "reset", "image", "range", "color",
];

/// Whether `markup`'s element is a control one types into: a `<textarea>`, or an `<input>` that takes text.
fn is_typed(markup: &Markup) -> bool {
    markup.element().filter(|_| markup.has_tag()).is_some_and(|element| {
        element.is("textarea")
            || (element.is("input")
                && !element
                    .attribute("type")
                    .is_some_and(|kind| NOT_TYPED.iter().any(|not| kind.eq_ignore_ascii_case(not))))
    })
}

impl<S> Decorations<S> {
    /// The behaviors with a timer, in the order of their numbers.
    fn attached_timers(&self) -> impl Iterator<Item = (&Attached<S>, &Timer<S>)> {
        self.attached
            .iter()
            .filter_map(|attached| Some((attached, attached.timer.as_ref()?)))
    }

    /// The timers that run in `state`, each with its number (#1442), after the `inner` ones of the component decorated:
    /// its own, then those of the behaviors that act in it.
    fn running_timers(&self, inner: usize, state: &S) -> impl Iterator<Item = (usize, &Timer<S>)> {
        let own = self.timers.iter().map(|(timer, _)| (true, timer));
        let behaviors = self
            .attached_timers()
            .map(|(attached, timer)| (attached.behavior.is_enabled(state), timer));
        (inner + 1..)
            .zip(own.chain(behaviors))
            .filter(|(_, (acts, timer))| *acts && timer.runs(state))
            .map(|(number, (_, timer))| (number, timer))
    }

    /// The behavior whose resource `name` is, with the resource's own name.
    fn resource_of<'n>(&self, name: &'n str) -> Option<(&Attached<S>, &'n str)> {
        self.attached
            .iter()
            .find_map(|attached| Some((attached, name.strip_prefix(attached.resources.as_str())?)))
    }

    /// The behaviors attached that act in `state`.
    fn acting<'a, 's>(&'a self, state: &'s S) -> impl Iterator<Item = &'a Attached<S>> + use<'a, 's, S> {
        self.attached
            .iter()
            .filter(move |attached| attached.behavior.is_enabled(state))
    }

    fn handler(&mut self, event: Cow<'static, str>, run: Box<HandlerFn<S>>, updates: bool) {
        let events = event_names(event);
        // An event answered before goes to the new handler; a handler left with none goes.
        for handler in &mut self.handlers {
            handler.events.retain(|own| !events.contains(own));
        }
        self.handlers.retain(|handler| !handler.events.is_empty());
        self.handlers.push(Handler {
            events,
            run,
            updates,
            debounced: false,
            submits: None,
        });
    }

    fn topic(&mut self, topic: Topic, handler: Option<Box<PushHandler<S>>>) {
        // Its handler renders the component again as a rule, and nothing says that it cannot before a push came (#1877).
        self.markup_id |= handler.is_some();
        match self.topics.iter_mut().find(|(own, _)| *own == topic) {
            Some((_, own)) => *own = handler.or(own.take()),
            None => self.topics.push((topic, handler)),
        }
    }

    /// Runs the handler of the topic a push fired (#13), with its data; a topic the component subscribes to without one
    /// asks for nothing. The page is kept either way.
    async fn pushed(&self, event: &Event, state: &mut S, cx: &mut EventContext<'_>) -> Result<()>
    where
        S: Send,
    {
        let params = event.params();
        let topic = Topic::parse(params.get(TOPIC_FIELD).unwrap_or_default())?;
        let data = match params.get(DATA_FIELD) {
            Some(json) => serde_json::from_str(json).map_err(|error| {
                Error::new(ErrorKind::BadRequest, "the data of a push is not JSON").with_source(error)
            })?,
            None => serde_json::Value::Null,
        };
        cx.keep_page();
        let own = self.topics.iter().find(|(own, _)| *own == topic);
        let subscribed = |attached: &&Attached<S>| attached.topics.contains(&topic);
        if own.is_none() && !self.attached.iter().any(|attached| subscribed(&attached)) {
            return Err(Error::new(
                ErrorKind::NotFound,
                format!("the component at `{}` subscribes to no topic `{topic}`", cx.path()),
            ));
        }
        if let Some((_, Some(handler))) = own {
            handler(state, cx, &data).await;
        }
        for attached in self.attached.iter().filter(subscribed) {
            if attached.behavior.is_enabled(state) {
                attached.behavior.on_push(&topic, &data, state, cx);
            }
        }
        Ok(())
    }

    /// Whether it answers the event of a push, as it subscribes to topics.
    fn takes_pushes(&self) -> bool {
        !self.topics.is_empty() || self.attached.iter().any(|attached| !attached.topics.is_empty())
    }

    /// The language of its own it is in with `state` (#247).
    fn spoken(&self, state: &S) -> Option<crate::Language> {
        self.language.as_ref().and_then(|language| language.get(state))
    }
}

impl<S, C: WithChildren, const PRESENCE: bool, const HANDLED: bool> WithChildren
    for Decorated<S, C, PRESENCE, HANDLED>
{
    type Children = C::Children;
}

impl<S: Send> Decorations<S> {
    fn render(&self, inner: &dyn Component<S>, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let language = self.spoken(state);
        let _chosen = language.as_ref().map(crate::markup::speaking);
        if let Some(language) = &language {
            let lang = RenderContext::escape(&language.to_string());
            cx.change(Cow::Borrowed("lang"), ChangeKind::Set(Some(lang)), true);
        }
        cx.carry(&self.handles);
        for behavior in &self.behaviors {
            if behavior.text && behavior.name.eq_ignore_ascii_case("value") {
                caption(markup, cx)?;
            }
            let value = match &behavior.value {
                Some(value) => {
                    value(state, cx).map_err(|error| at(markup, &format!("the text of `{}`", behavior.name), error))?
                }
                None => None,
            };
            let change = match (&behavior.kind, value) {
                (BehaviorKind::Set, Some(_)) if behavior.flag => ChangeKind::Set(None),
                (BehaviorKind::Class(name), on) => ChangeKind::Class(name.clone(), on.is_some()),
                (BehaviorKind::Set, Some(value)) => ChangeKind::Set(Some(RenderContext::escape(&value))),
                (BehaviorKind::Set, None) | (BehaviorKind::Remove, _) => ChangeKind::Remove,
                (BehaviorKind::Append(separator), Some(value)) => {
                    ChangeKind::Append(RenderContext::escape(&value), separator)
                }
                (BehaviorKind::Append(_), None) => continue,
            };
            cx.change(behavior.name.clone(), change, true);
        }
        for attached in self.acting(state) {
            attached
                .behavior
                .tag(state, &mut Tag::new(markup, cx, &attached.resources))?;
        }
        if cx.is_enabled() {
            for handler in &self.handlers {
                if let Some(form) = &handler.submits {
                    let own = matches!(inner.form_part(), Some(FormPart::Form(_)));
                    crate::form::write_submits(form.as_ref(), own, &handler.events, markup, cx)?;
                }
            }
            let own = self.handlers.iter().filter(|handler| handler.submits.is_none());
            let own = own.flat_map(|handler| &handler.events);
            for event in own.chain(self.acting(state).flat_map(|attached| &attached.events)) {
                let url = escape_owned(cx.event_url(event));
                let name = format!("{EVENT_ATTRIBUTE_PREFIX}{event}");
                cx.change(Cow::Owned(name), ChangeKind::Set(Some(url)), true);
                cx.listen(event.clone());
            }
            for (number, timer) in self.running_timers(inner.timers(), state) {
                let event = timer_event(number);
                let url = escape_owned(cx.event_url(&event));
                let name = format!("{EVENT_ATTRIBUTE_PREFIX}{event}");
                cx.change(Cow::Owned(name), ChangeKind::Set(Some(url)), true);
                let token = timer_token(number, timer.interval());
                cx.change(Cow::Borrowed(TIMER_ATTRIBUTE), ChangeKind::Append(token, " "), true);
            }
            // A field one types into sends its changes once the user stopped typing (#186).
            if self.handlers.iter().any(|handler| handler.debounced) && is_typed(markup) {
                cx.default_ajax_attributes("input", AjaxAttributes::new().debounce(TYPING_DEBOUNCE));
            }
            // Each event's are those of the behavior it goes to.
            let mut answered: Vec<&str> = Vec::new();
            for attached in self.acting(state) {
                for event in &attached.events {
                    let own = self.handlers.iter().any(|handler| handler.events.contains(event));
                    if own || answered.contains(&event.as_ref()) {
                        continue;
                    }
                    answered.push(event);
                    if let Some(attributes) = attached.behavior.ajax_attributes(event) {
                        cx.set_ajax_attributes(event.clone(), attributes);
                    }
                }
            }
            for (event, attributes) in &self.ajax {
                cx.set_ajax_attributes(event.clone(), attributes.clone());
            }
            if self.download_failed.is_some() {
                let url = escape_owned(cx.event_url(DOWNLOAD_FAILED_EVENT));
                let name = format!("{EVENT_ATTRIBUTE_PREFIX}{DOWNLOAD_FAILED_EVENT}");
                cx.change(Cow::Owned(name), ChangeKind::Set(Some(url)), true);
            }
        }
        // Its topics answer the event of a push, so a handler of that event never runs (#1878).
        if self.takes_pushes() && cx.mode() == crate::Mode::Development {
            let mut events = self.handlers.iter().flat_map(|handler| &handler.events);
            if events.any(|event| event == PUSH_EVENT) {
                crate::component::warn_once("push handler", markup.location(), || {
                    format!(
                        "the component `{}` subscribes to topics, so its handler of the event `{PUSH_EVENT}` never runs: \
                         give the handler to the topic, with `on_topic` or `on_topic_async`",
                        cx.path()
                    )
                });
            }
        }
        // The page subscribes to the component's topics (#13), and its element sends their pushes' events while it is
        // enabled.
        let mut topics: Vec<&Topic> = self.topics.iter().map(|(topic, _)| topic).collect();
        let mut answers = self.topics.iter().any(|(_, handler)| handler.is_some());
        for topic in self.acting(state).flat_map(|attached| &attached.topics) {
            answers = true;
            if !topics.contains(&topic) {
                topics.push(topic);
            }
        }
        let tokens: Vec<String> = topics.into_iter().filter_map(|topic| cx.push_token(topic)).collect();
        if !tokens.is_empty() {
            let tokens = escape_owned(tokens.join(" "));
            cx.change(Cow::Borrowed(PUSH_ATTRIBUTE), ChangeKind::Append(tokens, " "), true);
            if cx.is_enabled() && answers {
                let url = escape_owned(cx.event_url(PUSH_EVENT));
                let name = format!("{EVENT_ATTRIBUTE_PREFIX}{PUSH_EVENT}");
                cx.change(Cow::Owned(name), ChangeKind::Set(Some(url)), true);
            }
        }
        if let Some(popup) = &self.popup {
            write_popup(popup, markup, cx)?;
        }
        if let Some(name) = self.element_name.as_ref().and_then(|name| name(state)) {
            cx.name_element(name);
        }
        if self.body_only.as_ref().is_some_and(|body_only| body_only.get(state)) {
            cx.leave_out_element();
        }
        inner.render(markup, state, cx)
    }

    fn is_visible(&self, state: &S) -> bool {
        self.visible.iter().all(|visible| visible.get(state))
            && self.needs.iter().all(|need| need.shown() != Shown::Hidden)
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.enabled.iter().all(|enabled| enabled.get(state))
            && self.needs.iter().all(|need| need.shown() == Shown::Visible)
    }

    fn form_submitter<'a>(
        &'a self,
        inner: &'a dyn Component<S>,
        event: &str,
    ) -> Option<crate::form::FormSubmitter<'a, S>> {
        let own = self
            .handlers
            .iter()
            .find(|handler| handler.events.iter().any(|own| own == event));
        match own {
            Some(handler) => handler.submits.as_ref().map(|form| {
                crate::form::FormSubmitter::new(Submitting {
                    form: form.as_ref(),
                    run: &*handler.run,
                    refused: self.submit_error.as_deref(),
                })
            }),
            None => inner.form_submitter(event),
        }
    }

    fn configure(&self, state: &S, configure: &mut Configure) {
        configure.refused |= self.needs.iter().any(|need| need.shown() != Shown::Visible);
        for own in &self.configures {
            own(state, configure);
        }
        for attached in self.acting(state) {
            attached.behavior.on_configure(state, configure);
        }
    }

    fn loaders(&self, state: &S, loads: &mut Loads<'_>) {
        for own in &self.loaders {
            own(state, loads);
        }
    }

    fn hears_presence(&self) -> bool {
        !self.presences.is_empty() || self.attached.iter().any(|attached| attached.behavior.hears_removal())
    }

    fn presence(&self, state: &S, presence: Presence, cx: &mut HookContext<'_>) {
        for (when, own) in &self.presences {
            if *when == presence {
                own(state, cx);
            }
        }
        if presence == Presence::Removed {
            for attached in self.acting(state).filter(|attached| attached.behavior.hears_removal()) {
                attached.behavior.on_remove(state, cx);
            }
        }
    }

    fn rendering(&self, state: &S, stage: Stage, cx: &mut RenderContext<'_>) {
        for (when, own) in &self.stages {
            if *when == stage {
                own(state, cx);
            }
        }
        for attached in self.acting(state) {
            match stage {
                Stage::Before => attached.behavior.before_render(state, cx),
                Stage::After => attached.behavior.after_render(state, cx),
            }
        }
    }

    fn has_markup_id(&self) -> bool {
        self.markup_id
            || self.placeholder
            || self.download_failed.is_some()
            || self.attached.iter().any(|attached| attached.behavior.needs_markup_id())
            || self.handlers.iter().any(|handler| {
                handler
                    .events
                    .iter()
                    .any(|event| event == DOWNLOADED_EVENT || event == CLIENT_INFO_EVENT)
            })
    }

    fn find_children<'a>(
        &self,
        inner: &'a dyn Component<S>,
        markup: &'a Markup,
        state: &S,
        ids: &[&str],
    ) -> Vec<Option<Child<'a, S>>> {
        let Some(language) = self.spoken(state) else {
            return inner.find_children(markup, state, ids);
        };
        let _chosen = crate::markup::speaking(&language);
        inner
            .find_children(markup, state, ids)
            .into_iter()
            .map(|child| Some(crate::page::Held::speaking(child?, language.clone())))
            .collect()
    }

    fn child<'a>(&self, inner: &'a dyn Component<S>, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        let Some(language) = self.spoken(state) else {
            return inner.child(markup, state, id);
        };
        let _chosen = crate::markup::speaking(&language);
        let child = inner.child(markup, state, id)?;
        Some(crate::page::Held::speaking(child, language))
    }

    fn on_event<'a>(
        &'a self,
        inner: &'a dyn Component<S>,
        whole: &'a dyn Component<S>,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        if event.name() == PUSH_EVENT && self.takes_pushes() {
            return Box::pin(self.pushed(event, state, cx));
        }
        // Those of the wrapped component go on to it.
        let timer = timer_number(event.name()).and_then(|number| number.checked_sub(inner.timers() + 1));
        // A tick that comes once the timer stopped, sent before the answer that stopped it, changes nothing.
        if let Some((timer, handler)) = timer.and_then(|at| self.timers.get(at)) {
            cx.keep_page();
            if !timer.runs(state) {
                return Box::pin(ready(Ok(())));
            }
            return handled(handler.handle(state, cx));
        }
        let behaviors = timer.and_then(|at| at.checked_sub(self.timers.len()));
        if let Some((attached, timer)) = behaviors.and_then(|at| self.attached_timers().nth(at)) {
            cx.keep_page();
            if attached.behavior.is_enabled(state) && timer.runs(state) {
                attached.behavior.on_timer(state, cx);
            }
            return Box::pin(ready(Ok(())));
        }
        if event.name() == DOWNLOAD_FAILED_EVENT
            && let Some(handler) = &self.download_failed
        {
            return Box::pin(ready(DownloadFailure::of(event.form()).map(|failure| {
                cx.keep_page();
                handler(state, cx, &failure);
            })));
        }
        match self
            .handlers
            .iter()
            .find(|handler| handler.events.iter().any(|own| own == event.name()))
        {
            Some(handler) if handler.updates => Box::pin(async move {
                let Some(FormPart::Field(field)) = inner.form_part() else {
                    return Err(Error::new(
                        ErrorKind::Internal,
                        format!(
                            "the component at `{}` takes its input on `{}`, but it is no field",
                            cx.path(),
                            event.name()
                        ),
                    ));
                };
                if crate::form::update_field(whole, field, event, state, cx).await? {
                    cx.keep_page();
                    handler.run.handle(state, cx).await;
                } else if let Some(refused) = &self.update_error {
                    cx.keep_page();
                    refused.handle(state, cx).await;
                }
                Ok(())
            }),
            Some(handler) if handler.submits.is_some() => Box::pin(ready(Err(Error::new(
                ErrorKind::BadRequest,
                format!("`{}` of the component at `{}` submits a form", event.name(), cx.path()),
            )))),
            Some(handler) => {
                cx.keep_page();
                handled(handler.run.handle(state, cx))
            }
            None => {
                let answers = self
                    .acting(state)
                    .find(|attached| attached.events.iter().any(|own| own == event.name()));
                let Some(attached) = answers else {
                    let Some(refused) = &self.update_error else {
                        return inner.on_event(event, state, cx);
                    };
                    // An event of the field's own that it refused, as one of a widget that updates it (#1171).
                    return Box::pin(async move {
                        inner.on_event(event, state, cx).await?;
                        if cx.is_rejected() && !cx.keeps_page() {
                            cx.keep_page();
                            refused.handle(state, cx).await;
                        }
                        Ok(())
                    });
                };
                cx.keep_page();
                attached.behavior.on_event(event, state, cx);
                Box::pin(ready(Ok(())))
            }
        }
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        for (_, hear) in &self.hears {
            hear(announcement);
        }
        for attached in &self.attached {
            let behavior = &*attached.behavior;
            announcement.hear_when(|state| behavior.is_enabled(state), |own| behavior.on_announcement(own));
        }
    }

    fn on_resource<'a>(
        &'a self,
        inner: &'a dyn Component<S>,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        if let Some((attached, own)) = self.resource_of(name) {
            return Box::pin(ready(if attached.behavior.is_enabled(state) {
                attached.behavior.on_resource(own, params, state, cx)
            } else {
                Err(Error::new(
                    ErrorKind::Forbidden,
                    "the behavior of the resource is disabled",
                ))
            }));
        }
        match self.resources.iter().find(|(own, _)| own == name) {
            Some((_, handler)) => handler(params, state, cx),
            None => inner.on_resource(name, params, state, cx),
        }
    }

    /// Whether it answers the resource `name`, whose body its own handlers take whole.
    fn has_resource(&self, name: &str) -> bool {
        self.resources.iter().any(|(own, _)| own == name) || self.resource_of(name).is_some()
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        for own in &self.heads {
            own(state, head);
        }
        for attached in self.acting(state) {
            attached.behavior.head(state, head)?;
        }
        Ok(())
    }
}

impl<S: Send, C: Component<S>, const PRESENCE: bool, const HANDLED: bool> Component<S>
    for Decorated<S, C, PRESENCE, HANDLED>
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        self.own.render(&self.inner, markup, state, cx)
    }

    fn is_visible(&self, state: &S) -> bool {
        self.own.is_visible(state) && self.inner.is_visible(state)
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.own.is_enabled(state) && self.inner.is_enabled(state)
    }

    fn is_required(&self, state: &S) -> bool {
        self.own.required.iter().any(|required| required.get(state)) || self.inner.is_required(state)
    }

    fn field_label(&self, state: &S) -> Option<crate::form::MessageText> {
        match &self.own.label {
            Some(label) => Some(label(state)),
            None => self.inner.field_label(state),
        }
    }

    fn form_submitter(&self, event: &str) -> Option<crate::form::FormSubmitter<'_, S>> {
        self.own.form_submitter(&self.inner, event)
    }

    fn configure(&self, state: &S, configure: &mut Configure) {
        self.inner.configure(state, configure);
        self.own.configure(state, configure);
    }

    fn loaders(&self, state: &S, loads: &mut Loads<'_>) {
        self.inner.loaders(state, loads);
        self.own.loaders(state, loads);
    }

    fn hears_presence(&self) -> bool {
        self.own.hears_presence() || self.inner.hears_presence()
    }

    fn row_presence(&self) -> Option<&dyn crate::hooks::RowPresence<S>> {
        self.inner.row_presence()
    }

    fn deaf() -> bool {
        !PRESENCE && C::deaf()
    }

    fn is_deaf(&self) -> bool {
        !self.own.hears_presence() && self.inner.is_deaf()
    }

    /// Its loaders are known only when it is built: [`is_loadless`](Component::is_loadless) asks it.
    fn loadless() -> bool {
        false
    }

    fn is_loadless(&self) -> bool {
        self.own.loaders.is_empty() && self.inner.is_loadless()
    }

    fn handleless() -> bool {
        !HANDLED && C::handleless()
    }

    fn is_handleless(&self) -> bool {
        self.own.handles.is_empty() && self.inner.is_handleless()
    }

    fn presence(&self, state: &S, presence: Presence, cx: &mut HookContext<'_>) {
        self.inner.presence(state, presence, cx);
        self.own.presence(state, presence, cx);
    }

    fn rendering(&self, state: &S, stage: Stage, cx: &mut RenderContext<'_>) {
        self.inner.rendering(state, stage, cx);
        self.own.rendering(state, stage, cx);
    }

    fn placeholder(&self) -> bool {
        self.own.placeholder || Component::placeholder(&self.inner)
    }

    fn is_lazy(&self) -> bool {
        Component::is_lazy(&self.inner)
    }

    /// Declared with [`with_markup_id`](Self::with_markup_id), or by [`self_updating`](Self::self_updating), or with
    /// a placeholder, or with a handler of an event that finds its element by its id: a download's outcome (#179) or
    /// the client's information (#186); or as the wrapped one says.
    fn has_markup_id(&self) -> bool {
        self.own.has_markup_id() || Component::has_markup_id(&self.inner)
    }

    fn carries(&self, handle: crate::Handle) -> bool {
        self.own.handles.contains(&handle) || Component::carries(&self.inner, handle)
    }

    fn timers(&self) -> usize {
        Component::timers(&self.inner) + self.own.timers.len() + self.own.attached_timers().count()
    }

    fn control_id(&self, id: String) -> String {
        Component::control_id(&self.inner, id)
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        self.own.child(&self.inner, markup, state, id)
    }

    fn find_children<'a>(&'a self, markup: &'a Markup, state: &S, ids: &[&str]) -> Vec<Option<Child<'a, S>>> {
        self.own.find_children(&self.inner, markup, state, ids)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let language = self.own.spoken(state);
        let _chosen = language.as_ref().map(crate::markup::speaking);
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
        let language = self.own.spoken(state);
        let _chosen = language.as_ref().map(crate::markup::speaking);
        self.inner.for_each_closed_child(markup, state, visit)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        self.own.on_event(&self.inner, self, event, state, cx)
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        self.inner.on_announcement(announcement);
        self.own.on_announcement(announcement);
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        self.own.on_resource(&self.inner, name, params, state, cx)
    }

    fn resource_body(&self, name: &str) -> crate::ResourceBody {
        if self.own.has_resource(name) {
            crate::ResourceBody::whole()
        } else {
            self.inner.resource_body(name)
        }
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.inner.head(state, head)?;
        self.own.head(state, head)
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

    fn provide(&self, state: &S, given: &mut crate::Given<'_>) {
        if let Some(language) = self.own.spoken(state) {
            given.give(crate::text::ComponentLanguage(language));
        }
        self.inner.provide(state, given);
    }
}
