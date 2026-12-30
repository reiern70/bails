use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::components::LabelValue;
use bails::form::{FormPart, MessageText};
use bails::html::HtmlWriter;
use bails::markup::ElementKind;
use bails::{
    Announcement, Answer, BoxFuture, Child, Children, Component, Error, ErrorKind, Event, EventContext, Head, Markup,
    Model, Params, RenderContext, ResourceContext, Result, WithChildren,
};

use crate::look::{Look, Part};
use crate::{Icon, assets, modules};

/// A `<button>` or an `<a>` drawn as Advanced Widgets' button, with an icon, a label, or both.
///
/// ```
/// use antilia_widgets::{Button, ButtonOptions, Icon, ButtonVariant};
///
/// struct Form;
///
/// let save = Button::labelled(|_: &Form| "Save".to_owned());
/// let delete = Button::new(|_: &Form| {
///     ButtonOptions::new("Delete").icon(Icon::font("fas fa-trash")).variant(ButtonVariant::Danger).icon_only()
/// });
/// # let _ = (save, delete);
/// ```
pub struct Button<M, C = ()> {
    options: M,
    children: C,
}

impl Button<()> {
    /// A secondary button of the label `label` reads from the page state.
    pub fn labelled<S, M>(label: M) -> Button<impl Model<S, Value = ButtonOptions>>
    where
        M: Model<S, Value = String>,
    {
        Button::new(move |state: &S| ButtonOptions::new(label.get(state)))
    }

    /// A button as the options `options` reads from the page state say.
    pub fn new<M>(options: M) -> Button<M> {
        Button { options, children: () }
    }
}

impl<M, C> Button<M, C> {
    /// The same button, whose element holds the components of `children` where it has no label nor icon.
    pub fn with_children<D>(self, children: D) -> Button<M, D> {
        Button {
            options: self.options,
            children,
        }
    }
}

impl<M, C> WithChildren for Button<M, C> {
    type Children = C;
}

impl<S, M, C> Component<S> for Button<M, C>
where
    M: Model<S, Value = ButtonOptions>,
    C: Children<S>,
{
    fn deaf() -> bool {
        <C as bails::Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <C as bails::Children<S>>::all_deaf()
    }

    fn loadless() -> bool {
        <C as bails::Children<S>>::all_loadless()
    }

    fn is_loadless(&self) -> bool {
        <C as bails::Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <C as bails::Children<S>>::all_handleless()
    }

    fn is_handleless(&self) -> bool {
        <C as bails::Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let element = markup
            .element()
            .filter(|element| element.kind() == ElementKind::Normal && (element.is("button") || element.is("a")));
        let Some(element) = element else {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("{}: a Button is a <button> or an <a>", markup.location()),
            ));
        };
        let options = self.options.get(state).in_language(cx)?;
        options.write_attributes(cx);
        let button = element.is("button");
        if button && element.attribute("type").is_none() {
            cx.set_attribute("type", "button");
        }
        if !cx.is_enabled() {
            if button {
                cx.set_attribute("disabled", "disabled");
            } else {
                cx.remove_attribute("href");
                cx.set_attribute("aria-disabled", "true");
            }
        }
        cx.open_tag(markup);
        if options.icon.is_none() && options.label.is_none() {
            cx.render_body(markup, &self.children, state)?;
        } else {
            let look = Look::around(cx);
            options.write_content(&look, cx.out());
        }
        cx.close_tag(markup);
        Ok(())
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

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        let options = self.options.get(state);
        options.styles(head);
        Ok(())
    }
}

impl<M, C> std::fmt::Debug for Button<M, C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Button").finish_non_exhaustive()
    }
}

/// Draws a component as a [`Button`], which keeps what it does: a form's submit button, a [`Link`](bails::Link), a link
/// to a resource or to another page.
pub trait ButtonExt<S>: Component<S> + Sized {
    /// The component, whose `<button>` or `<a>` is drawn as the options `options` reads from the page state say: their
    /// icon and label come first in it, before what it holds, so a template's text stays when they have no label. An
    /// `<input>` takes neither. On a `<button>` that submits no form it sets `type="button"`, unless the template has a
    /// type.
    ///
    /// ```
    /// use antilia_widgets::{ButtonExt, ButtonOptions, ButtonVariant, font_awesome};
    /// use bails::Link;
    ///
    /// struct Report;
    ///
    /// let download = Link::new(|_: &mut Report, _| {}).drawn_as_button(|_: &Report| {
    ///     ButtonOptions::new("Download").icon(font_awesome::DOWNLOAD).variant(ButtonVariant::Primary)
    /// });
    /// # let _ = download;
    /// ```
    fn drawn_as_button<M>(self, options: M) -> DrawnAsButton<Self, M>
    where
        M: Model<S, Value = ButtonOptions>,
    {
        DrawnAsButton { inner: self, options }
    }
}

impl<S, C: Component<S>> ButtonExt<S> for C {}

/// A component drawn as a button: see [`ButtonExt::drawn_as_button`].
pub struct DrawnAsButton<C, M> {
    inner: C,
    options: M,
}

impl<S, C, M> Component<S> for DrawnAsButton<C, M>
where
    S: Send + Sync,
    C: Component<S>,
    M: Model<S, Value = ButtonOptions>,
{
    fn deaf() -> bool {
        <C as Component<S>>::deaf()
    }

    fn is_deaf(&self) -> bool {
        self.inner.is_deaf()
    }

    fn loadless() -> bool {
        <C as Component<S>>::loadless()
    }

    fn is_loadless(&self) -> bool {
        self.inner.is_loadless()
    }

    fn handleless() -> bool {
        <C as Component<S>>::handleless()
    }

    fn is_handleless(&self) -> bool {
        self.inner.is_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let element = markup
            .element()
            .filter(|element| markup.has_tag() && ["button", "a", "input"].iter().any(|name| element.is(name)));
        let Some(element) = element else {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "{}: a component drawn as a button is a <button>, an <a> or an <input>",
                    markup.location()
                ),
            ));
        };
        let options = self.options.get(state).in_language(cx)?;
        if element.is("input") && (options.icon.is_some() || options.label.is_some()) {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "{}: an <input> drawn as a button shows its value, no icon nor label",
                    markup.location()
                ),
            ));
        }
        options.write_attributes(cx);
        if element.is("button") {
            let submits = matches!(self.inner.form_part(), Some(FormPart::Button(_)));
            if !submits && element.attribute("type").is_none() {
                cx.set_attribute("type", "button");
            }
            if !submits && !cx.is_enabled() {
                cx.set_attribute("disabled", "disabled");
            }
        } else if !cx.is_enabled() {
            cx.set_attribute("aria-disabled", "true");
        }
        let look = Look::around(cx);
        cx.before_body(|out| options.write_content(&look, out));
        self.inner.render(markup, state, cx)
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

    fn field_label(&self, state: &S) -> Option<bails::form::MessageText> {
        self.inner.field_label(state)
    }

    fn form_submitter(&self, event: &str) -> Option<bails::form::FormSubmitter<'_, S>> {
        self.inner.form_submitter(event)
    }

    fn loaders(&self, state: &S, loads: &mut bails::load::Loads<'_>) {
        self.inner.loaders(state, loads);
    }

    fn configure(&self, state: &S, configure: &mut bails::configure::Configure) {
        self.inner.configure(state, configure);
    }

    fn hears_presence(&self) -> bool {
        self.inner.hears_presence()
    }

    fn row_presence(&self) -> Option<&dyn bails::hooks::RowPresence<S>> {
        self.inner.row_presence()
    }

    fn presence(&self, state: &S, presence: bails::hooks::Presence, cx: &mut bails::hooks::HookContext<'_>) {
        self.inner.presence(state, presence, cx);
    }

    fn rendering(&self, state: &S, stage: bails::hooks::Stage, cx: &mut bails::RenderContext<'_>) {
        self.inner.rendering(state, stage, cx);
    }

    fn placeholder(&self) -> bool {
        self.inner.placeholder()
    }

    fn is_lazy(&self) -> bool {
        self.inner.is_lazy()
    }

    fn has_markup_id(&self) -> bool {
        self.inner.has_markup_id()
    }

    fn carries(&self, handle: bails::Handle) -> bool {
        self.inner.carries(handle)
    }

    fn timers(&self) -> usize {
        self.inner.timers()
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        self.inner.child(markup, state, id)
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

    fn resource_body(&self, name: &str) -> bails::ResourceBody {
        self.inner.resource_body(name)
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.inner.head(state, head)?;
        self.options.get(state).styles(head);
        Ok(())
    }

    fn control_id(&self, id: String) -> String {
        self.inner.control_id(id)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        self.inner.form_part()
    }

    fn feedback_panel(&self) -> Option<&bails::form::FeedbackPanel> {
        self.inner.feedback_panel()
    }

    fn type_name(&self) -> &'static str {
        self.inner.type_name()
    }

    fn provide(&self, state: &S, given: &mut bails::Given<'_>) {
        self.inner.provide(state, given);
    }
}

impl<C: WithChildren, M> WithChildren for DrawnAsButton<C, M> {
    type Children = C::Children;
}

impl<C, M> std::fmt::Debug for DrawnAsButton<C, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DrawnAsButton").finish_non_exhaustive()
    }
}

/// What a button stands for, which sets its colors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    /// The main action of a place.
    Primary,
    /// Any other action.
    #[default]
    Secondary,
    /// A minor action.
    Ghost,
    /// An action that destroys something.
    Danger,
}

impl ButtonVariant {
    pub(crate) fn part(self) -> Part {
        match self {
            Self::Primary => Part::BUTTON_PRIMARY,
            Self::Secondary => Part::BUTTON_SECONDARY,
            Self::Ghost => Part::BUTTON_GHOST,
            Self::Danger => Part::BUTTON_DANGER,
        }
    }
}

/// How big a button is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    /// For toolbars and dense places.
    Small,
    /// The usual size.
    #[default]
    Medium,
    /// For the one action a page is about.
    Large,
}

impl ButtonSize {
    pub(crate) fn part(self) -> Part {
        match self {
            Self::Small => Part::BUTTON_SMALL,
            Self::Medium => Part::BUTTON_MEDIUM,
            Self::Large => Part::BUTTON_LARGE,
        }
    }
}

/// What a [`Button`] shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ButtonOptions {
    /// Its label, a string or a [`Text`](bails::Text) in the page's language (#1854); its title and accessible name
    /// when it shows its icon only.
    pub label: Option<MessageText>,
    /// Its icon.
    pub icon: Option<Icon>,
    /// Its variant.
    pub variant: ButtonVariant,
    /// Its size.
    pub size: ButtonSize,
    /// Whether it shows its icon only, and is square.
    pub icon_only: bool,
    /// Whether it is busy, ignoring clicks, while its calls run, and the download one orders.
    pub busy_while_calling: bool,
    /// Whether it is busy, ignoring clicks, as while a download it started runs.
    pub busy: bool,
}

impl ButtonOptions {
    /// These options, with the label looked up in the language of the render of `cx`.
    fn in_language(mut self, cx: &RenderContext<'_>) -> Result<Self> {
        self.label = match self.label {
            Some(label) => Some(label.into_label(cx)?.into()),
            None => None,
        };
        Ok(self)
    }

    /// The label once it is [in a language](Self::in_language).
    fn label(&self) -> Option<&str> {
        self.label.as_ref().and_then(MessageText::plain)
    }

    /// Writes the attributes these options give the element opened next, in the look around it.
    fn write_attributes(&self, cx: &mut RenderContext<'_>) {
        let look = Look::around(cx);
        let mut parts = vec![Part::BUTTON, self.variant.part(), self.size.part()];
        if self.icon_only {
            parts.push(Part::BUTTON_ICON_ONLY);
            let label = self.label().unwrap_or("");
            cx.set_attribute("title", label);
            cx.set_attribute("aria-label", label);
        }
        cx.append_attribute("class", &look.classes(&parts), " ");
        if self.busy {
            cx.append_attribute("class", "ant-button--busy", " ");
            cx.set_attribute("aria-busy", "true");
        }
        if self.busy_while_calling {
            cx.set_attribute("data-antilia-busy", "call");
        }
    }

    /// Writes the icon, then the label unless the icon stands alone.
    fn write_content(&self, look: &Look, out: &mut HtmlWriter) {
        if let Some(icon) = self.icon {
            out.markup("<span");
            out.attribute("class", &look.classes(&[Part::BUTTON_ICON]));
            out.markup(r#" aria-hidden="true">"#);
            icon.write(out);
            out.markup("</span>");
        }
        if let Some(label) = self.label().filter(|_| !self.icon_only) {
            out.markup("<span");
            out.attribute("class", &look.classes(&[Part::BUTTON_LABEL]));
            out.markup(">");
            out.text(label);
            out.markup("</span>");
        }
    }

    /// Asks for the style sheets of the buttons, and for their module when one is busy.
    fn styles(&self, head: &mut Head<'_>) {
        if self.busy || self.busy_while_calling {
            head.script(modules::BUTTON_JS.url());
        }
        for style in [&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::BUTTON_CSS] {
            head.style(style.url());
        }
    }

    /// A secondary button of medium size labelled `label`; an empty one is no label, so the template's content stays
    /// (#1855). The label is a string, or a [`Text`](bails::Text) in the page's language (#1854).
    pub fn new(label: impl Into<MessageText>) -> Self {
        Self {
            label: Some(label.into()).filter(|label| label.plain() != Some("")),
            ..Self::default()
        }
    }

    /// The same button, with `icon`.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The same button, of `variant`.
    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    /// The same button, of `size`.
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    /// The same button, showing its icon only.
    pub fn icon_only(mut self) -> Self {
        self.icon_only = true;
        self
    }

    /// The same button, busy while its calls run, and the download one orders (#1172).
    pub fn busy_while_calling(mut self) -> Self {
        self.busy_while_calling = true;
        self
    }

    /// The same button, busy when `busy` is.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }
}
