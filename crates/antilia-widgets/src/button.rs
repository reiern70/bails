use bails::component::{child_of, for_each_child_of};
use bails::markup::ElementKind;
use bails::{Child, Children, Component, Error, ErrorKind, Head, Markup, Model, RenderContext, Result, WithChildren};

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
        let options = self.options.get(state);
        let look = Look::around(cx);
        let mut parts = vec![Part::BUTTON, options.variant.part(), options.size.part()];
        if options.icon_only {
            parts.push(Part::BUTTON_ICON_ONLY);
        }
        cx.append_attribute("class", &look.classes(&parts), " ");
        if options.busy {
            cx.append_attribute("class", "ant-button--busy", " ");
            cx.set_attribute("aria-busy", "true");
        }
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
        let label = options.label.as_deref().unwrap_or("");
        if options.icon_only {
            cx.set_attribute("title", label);
            cx.set_attribute("aria-label", label);
        }
        if options.busy_while_calling {
            cx.set_attribute("data-antilia-busy", "call");
        }
        cx.open_tag(markup);
        if options.icon.is_none() && options.label.is_none() {
            cx.render_body(markup, &self.children, state)?;
        } else {
            let out = cx.out();
            if let Some(icon) = options.icon {
                out.markup("<span");
                out.attribute("class", &look.classes(&[Part::BUTTON_ICON]));
                out.markup(r#" aria-hidden="true">"#);
                icon.write(out);
                out.markup("</span>");
            }
            if !options.icon_only {
                out.markup("<span");
                out.attribute("class", &look.classes(&[Part::BUTTON_LABEL]));
                out.markup(">");
                out.text(label);
                out.markup("</span>");
            }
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

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        let options = self.options.get(state);
        if options.busy || options.busy_while_calling {
            head.script(modules::BUTTON_JS.url());
        }
        for style in [&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::BUTTON_CSS] {
            head.style(style.url());
        }
        Ok(())
    }
}

impl<M, C> std::fmt::Debug for Button<M, C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Button").finish_non_exhaustive()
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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ButtonOptions {
    /// Its label; its title and accessible name when it shows its icon only.
    pub label: Option<String>,
    /// Its icon.
    pub icon: Option<Icon>,
    /// Its variant.
    pub variant: ButtonVariant,
    /// Its size.
    pub size: ButtonSize,
    /// Whether it shows its icon only, and is square.
    pub icon_only: bool,
    /// Whether it is busy, ignoring clicks, while its calls run.
    pub busy_while_calling: bool,
    /// Whether it is busy, ignoring clicks, as while a download it started runs.
    pub busy: bool,
}

impl ButtonOptions {
    /// A secondary button of medium size labelled `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: Some(label.into()),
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

    /// The same button, busy while its calls run.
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
