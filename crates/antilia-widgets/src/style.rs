//! A theme and a look on an element (#223), as Advanced Widgets' `ThemeBehavior`: [`ThemeExt::theme`] and
//! [`LookExt::look`] put them on any component's element, from the page's state, so an Ajax update of the element
//! switches them.

use bails::asset::Asset;
use bails::form::FormPart;
use bails::{
    Announcement, Answer, BoxFuture, Child, Component, Event, EventContext, Head, Markup, Model, Params, RenderContext,
    ResourceContext, Result, WithChildren,
};

use crate::look::{LOOK_ATTRIBUTE, Look};
use crate::theme::{BOOTSTRAP_MODE_ATTRIBUTE, Theme};

/// What a [`Styled`] component reads of the page's state for its theme or its look: [`Unset`], or a model
/// ([`Chosen`]).
pub trait StyleModel<S, V>: Send + Sync {
    /// The theme or look the element is in, if any.
    fn read(&self, state: &S) -> Option<V>;
}

/// No theme, or no look: the element is not in one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unset;

impl<S, V> StyleModel<S, V> for Unset {
    fn read(&self, _state: &S) -> Option<V> {
        None
    }
}

/// A theme or a look the model `M` gives from the page's state.
#[derive(Clone, Copy, Debug)]
pub struct Chosen<M>(M);

impl<S, V, M: Model<S, Value = V>> StyleModel<S, V> for Chosen<M> {
    fn read(&self, state: &S) -> Option<V> {
        Some(self.0.get(state))
    }
}

/// The style sheets an application brings for a theme and a look, which this crate does not serve, such as Bootstrap's
/// or daisyUI's own: see [`Styled::brings`].
pub type Brought = fn(Option<&Theme>, Option<&Look>) -> Vec<&'static Asset>;

/// Puts a theme on any component's element, from the page's state, with [`theme`](ThemeExt::theme).
pub trait ThemeExt<S>: Component<S> + Sized {
    /// The component, whose element gets the classes of the theme `theme` gives ([`Theme::classes`]) and, for a
    /// theme of Bootstrap's colors, its [`BOOTSTRAP_MODE_ATTRIBUTE`], read at each render, so an Ajax update of the
    /// element switches them; it asks for the themes' [style sheets](Theme::styles). [`Styled::look`] puts it in a
    /// look too.
    ///
    /// ```
    /// use antilia_widgets::{Theme, ThemeExt};
    /// use bails::Container;
    ///
    /// struct Settings {
    ///     theme: Theme,
    /// }
    ///
    /// let body = Container::empty().theme(|settings: &Settings| settings.theme.clone());
    /// # let _ = body;
    /// ```
    fn theme<M>(self, theme: M) -> Styled<Self, Chosen<M>, Unset>
    where
        M: Model<S, Value = Theme>,
    {
        Styled::new(self).theme(theme)
    }
}

impl<S, C: Component<S>> ThemeExt<S> for C {}

/// Puts a look on any component's element, from the page's state, with [`look`](LookExt::look).
pub trait LookExt<S>: Component<S> + Sized {
    /// The component, whose element gets the classes of the look `look` gives ([`Look::element_classes`]) and the
    /// attribute [`LOOK_ATTRIBUTE`], by which the widgets the browser draws inside it draw their parts in the look; it
    /// gives the look to the components inside it, so the parts of the widgets the server writes take it too
    /// ([`Look::around`], #301). It is read at each render, so an Ajax update of the element switches them all (#104);
    /// it asks for the style sheets that bridge the look's framework to the widgets ([`Look::styles`]).
    /// [`Styled::theme`] puts it under a theme too.
    ///
    /// ```
    /// use antilia_widgets::{Look, LookExt, Theme};
    /// use bails::Container;
    ///
    /// struct Settings {
    ///     theme: Theme,
    ///     look: Look,
    /// }
    ///
    /// let body = Container::empty()
    ///     .look(|settings: &Settings| settings.look)
    ///     .theme(|settings: &Settings| settings.theme.clone());
    /// # let _ = body;
    /// ```
    fn look<M>(self, look: M) -> Styled<Self, Unset, Chosen<M>>
    where
        M: Model<S, Value = Look>,
    {
        Styled::new(self).look(look)
    }
}

impl<S, C: Component<S>> LookExt<S> for C {}

/// A component whose element is under a theme, in a look, or both: see [`ThemeExt::theme`] and [`LookExt::look`].
///
/// Its element gets:
///
/// - the theme's classes, `antilia-theme antilia-theme-<name>`;
/// - the look's, `antilia-look-<name>` of each look it is made of, and [`LOOK_ATTRIBUTE`], the look's
///   [name](Look::name);
/// - Bootstrap's color mode, [`BOOTSTRAP_MODE_ATTRIBUTE`], `light` or `dark`: a theme of Bootstrap's colors gives its
///   own, and in a look made of Bootstrap's the theme's darkness gives it, as Advanced Widgets does; none under
///   [`Theme::BROWSER`], whose darkness only the browser knows;
/// - the color modes of the application's own looks ([`Look::modes`]).
///
/// It asks for the style sheets the application [brings](Self::brings), first, so the widgets' and the page's win
/// over them; then the themes' and the look's.
pub struct Styled<C, T = Unset, L = Unset> {
    inner: C,
    theme: T,
    look: L,
    brings: Option<Brought>,
}

impl<C> Styled<C> {
    fn new(inner: C) -> Self {
        Styled {
            inner,
            theme: Unset,
            look: Unset,
            brings: None,
        }
    }
}

impl<C, L> Styled<C, Unset, L> {
    /// Puts the element under the theme `theme` gives too: see [`ThemeExt::theme`].
    pub fn theme<M>(self, theme: M) -> Styled<C, Chosen<M>, L> {
        Styled {
            inner: self.inner,
            theme: Chosen(theme),
            look: self.look,
            brings: self.brings,
        }
    }
}

impl<C, T> Styled<C, T, Unset> {
    /// Puts the element in the look `look` gives too: see [`LookExt::look`].
    pub fn look<M>(self, look: M) -> Styled<C, T, Chosen<M>> {
        Styled {
            inner: self.inner,
            theme: self.theme,
            look: Chosen(look),
            brings: self.brings,
        }
    }
}

impl<C, T, L> Styled<C, T, L> {
    /// Asks, first, for the style sheets `brings` gives for the theme and the look: those of the frameworks the
    /// application serves, as Bootstrap's for [`Look::BOOTSTRAP`] and [`Theme::BOOTSTRAP`], which this crate does not.
    /// The page then loads them before the widgets' and its own, which win over them. A page whose theme or look comes
    /// to need another framework's sheet, or no longer needs one, loads anew, so the sheets are those of the new look
    /// and in their order: an Ajax answer adds the sheets it brings after the others, and takes none away. The sheets
    /// that bridge a look to the widgets ([`Look::styles`]) need not: each of their rules is under the look's class,
    /// so one an Ajax answer added works after the others, and one left after the look changed does nothing.
    pub fn brings(mut self, brings: Brought) -> Self {
        self.brings = Some(brings);
        self
    }
}

/// A styled component holds the children of the one it styles, so a template's child may be styled.
impl<C: WithChildren, T, L> WithChildren for Styled<C, T, L> {
    type Children = C::Children;
}

impl<S, C, T, L> Component<S> for Styled<C, T, L>
where
    C: Component<S>,
    T: StyleModel<S, Theme>,
    L: StyleModel<S, Look>,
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
        let theme = self.theme.read(state);
        let look = self.look.read(state);
        if let Some(theme) = &theme {
            cx.append_attribute("class", &theme.classes(), " ");
        }
        if let Some(look) = &look {
            cx.append_attribute("class", &look.element_classes(), " ");
            cx.set_attribute(LOOK_ATTRIBUTE, &look.name());
            for (attribute, mode) in look.modes(theme.as_ref()) {
                cx.set_attribute(attribute, mode);
            }
        }
        if let Some(mode) = bootstrap_mode(theme.as_ref(), look.as_ref()) {
            cx.set_attribute(BOOTSTRAP_MODE_ATTRIBUTE, mode);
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

    fn control_id(&self, id: String) -> String {
        self.inner.control_id(id)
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

    fn resource_body(&self, name: &str) -> bails::ResourceBody {
        self.inner.resource_body(name)
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        let theme = self.theme.read(state);
        let look = self.look.read(state);
        if let Some(brings) = self.brings {
            for style in brings(theme.as_ref(), look.as_ref()) {
                head.style(style.url());
            }
        }
        for style in Theme::styles() {
            head.style(style.url());
        }
        for style in look.iter().flat_map(Look::styles) {
            head.style(style.url());
        }
        self.inner.head(state, head)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        self.inner.form_part()
    }

    fn feedback_panel(&self) -> Option<&bails::form::FeedbackPanel> {
        self.inner.feedback_panel()
    }

    /// Gives the components inside it the look of its element, if it has one (#301): the widgets' parts the server
    /// writes take it, as those the browser draws take it from [`LOOK_ATTRIBUTE`].
    fn provide(&self, state: &S, given: &mut bails::Given<'_>) {
        if let Some(look) = self.look.read(state) {
            given.give(look);
        }
        self.inner.provide(state, given);
    }

    fn type_name(&self) -> &'static str {
        self.inner.type_name()
    }
}

/// Bootstrap's color mode, [`BOOTSTRAP_MODE_ATTRIBUTE`], of an element under `theme` and in `look`, as a [`Styled`]
/// element writes it: a Bootstrap theme's own, else, in a look made of Bootstrap's, the theme's darkness; none under
/// [`Theme::BROWSER`] or without a theme. One of the two fixed values, `light` and `dark`, never one read from
/// elsewhere. For what writes the theme and the look on an element of its own, as a bar on the page's `<html>` (#222).
pub fn bootstrap_mode(theme: Option<&Theme>, look: Option<&Look>) -> Option<&'static str> {
    let theme = theme?;
    theme.bootstrap_mode().or_else(|| {
        let dark = look.filter(|look| look.uses(Look::BOOTSTRAP)).and(theme.is_dark())?;
        Some(if dark { "dark" } else { "light" })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bootstraps_mode_comes_from_a_bootstrap_theme_or_from_the_themes_darkness_in_bootstraps_look() {
        let antilia = Some(&Look::ANTILIA);
        let bootstrap = Some(&Look::BOOTSTRAP);
        assert_eq!(bootstrap_mode(Some(&Theme::BOOTSTRAP_DARK), antilia), Some("dark"));
        assert_eq!(bootstrap_mode(Some(&Theme::BOOTSTRAP), None), Some("light"));
        assert_eq!(bootstrap_mode(Some(&Theme::NAVY), antilia), None);
        assert_eq!(bootstrap_mode(Some(&Theme::NAVY), bootstrap), Some("light"));
        assert_eq!(bootstrap_mode(Some(&Theme::DARK), bootstrap), Some("dark"));
        assert_eq!(bootstrap_mode(Some(&Theme::DARK), Some(&Look::DAISYUI)), None);
        assert_eq!(bootstrap_mode(Some(&Theme::BROWSER), bootstrap), None);
        assert_eq!(bootstrap_mode(None, bootstrap), None);
        let mixed = Look::DAISYUI.with(crate::Aspect::Color, Look::BOOTSTRAP);
        assert_eq!(bootstrap_mode(Some(&Theme::DARK), Some(&mixed)), Some("dark"));
    }
}
