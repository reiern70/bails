//! The fields of Bails drawn in the theme and the look (#1081): a text, a password, a check box, a text of some lines.

use bails::asset::Asset;
use bails::form::FormPart;
use bails::{
    Announcement, Answer, BoxFuture, Child, Component, Error, ErrorKind, Event, EventContext, Head, Markup, Params,
    RenderContext, ResourceContext, Result, WithChildren,
};

use crate::assets;
use crate::look::{Aspect, Look};

/// The fields, `field.css`, this crate's own.
pub(crate) static FIELD_CSS: Asset = Asset::new(
    "widgets/field.css",
    "text/css; charset=utf-8",
    include_bytes!("field.css"),
);

/// The types of `<input>` that are no text nor check box.
const OTHER_INPUTS: [&str; 9] = [
    "button", "color", "file", "hidden", "image", "radio", "range", "reset", "submit",
];

/// Draws a field of Bails, as a [`TextField`](bails::TextField), a [`PasswordField`](bails::PasswordField), a
/// [`CheckBox`](bails::CheckBox) or a [`TextArea`](bails::TextArea), in the colors of the theme and the classes of the
/// look; it keeps what it does.
pub trait FieldExt<S>: Component<S> + Sized {
    /// The field, whose `<input>` or `<textarea>` is drawn as the widgets' own.
    ///
    /// ```
    /// use antilia_widgets::FieldExt;
    /// use bails::{TextField, lens};
    ///
    /// #[derive(Default)]
    /// struct Person {
    ///     name: String,
    /// }
    ///
    /// let name = TextField::new(lens!(Person => name)).required().drawn_as_field();
    /// # fn check<C: bails::Component<Person>>(_: C) {}
    /// # check(name);
    /// ```
    fn drawn_as_field(self) -> DrawnAsField<Self> {
        DrawnAsField { inner: self }
    }
}

impl<S, C: Component<S>> FieldExt<S> for C {}

/// A field drawn in the theme and the look: see [`FieldExt::drawn_as_field`].
pub struct DrawnAsField<C> {
    inner: C,
}

/// The kinds of fields, in the order of [`Look::own_fields`].
#[derive(Clone, Copy)]
enum Kind {
    Text,
    Area,
    Check,
}

impl Kind {
    /// The kind of the element of `markup`, unless it is no field's.
    fn of(markup: &Markup) -> Option<Kind> {
        let element = markup.element().filter(|_| markup.has_tag())?;
        if element.is("textarea") {
            return Some(Kind::Area);
        }
        let kind = element.attribute("type").unwrap_or("text").trim().to_ascii_lowercase();
        match kind.as_str() {
            _ if !element.is("input") => None,
            "checkbox" => Some(Kind::Check),
            other => (!OTHER_INPUTS.contains(&other)).then_some(Kind::Text),
        }
    }

    /// The field's own class, then those of the framework of `look`.
    fn classes(self, look: &Look) -> &'static str {
        let base = look.of(Aspect::Base);
        match self {
            Kind::Text if base == Look::BOOTSTRAP => "antilia-input form-control",
            Kind::Text if base == Look::DAISYUI => "antilia-input input",
            Kind::Text => "antilia-input",
            Kind::Area if base == Look::BOOTSTRAP => "antilia-textarea form-control",
            Kind::Area if base == Look::DAISYUI => "antilia-textarea textarea",
            Kind::Area => "antilia-textarea",
            Kind::Check if base == Look::BOOTSTRAP => "antilia-checkbox form-check-input",
            Kind::Check if base == Look::DAISYUI => "antilia-checkbox checkbox checkbox-sm",
            Kind::Check => "antilia-checkbox",
        }
    }
}

impl<S, C> Component<S> for DrawnAsField<C>
where
    S: Send + Sync,
    C: Component<S>,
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
        let Some(kind) = Kind::of(markup) else {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "{}: a component drawn as a field is an <input> of text, a check box or a <textarea>",
                    markup.location()
                ),
            ));
        };
        let look = Look::around(cx);
        cx.append_attribute("class", kind.classes(&look), " ");
        if let Some(own) = look.own_fields().map(|fields| &fields[kind as usize])
            && !own.is_empty()
        {
            cx.append_attribute("class", own, " ");
        }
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
        for style in [&assets::THEMES_CSS, &assets::LOOK_CSS, &FIELD_CSS] {
            head.style(style.url());
        }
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

impl<C: WithChildren> WithChildren for DrawnAsField<C> {
    type Children = C::Children;
}

impl<C> std::fmt::Debug for DrawnAsField<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DrawnAsField").finish_non_exhaustive()
    }
}
