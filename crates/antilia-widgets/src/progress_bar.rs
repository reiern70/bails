use bails::{Component, Error, ErrorKind, Head, HtmlWriter, Markup, Model, RenderContext, Result};
use serde::{Deserialize, Serialize};

use crate::assets;
use crate::look::{Look, Part};

/// A bar of known or unknown progress, drawn by the browser's `<progress>` in the look around it.
///
/// ```
/// use antilia_widgets::{ProgressBar, ProgressOptions};
///
/// struct Upload {
///     done: Option<f64>,
/// }
///
/// let bar = ProgressBar::of(|upload: &Upload| upload.done);
/// let paid = ProgressBar::new(|_: &Upload| ProgressOptions::new(Some(75.0)).still().label("3 of 4"));
/// # let _ = (bar, paid);
/// ```
pub struct ProgressBar<M> {
    options: M,
}

impl ProgressBar<()> {
    /// A moving bar of the percentage `value` reads from the page state, `None` while it is unknown.
    pub fn of<S, M>(value: M) -> ProgressBar<impl Model<S, Value = ProgressOptions>>
    where
        M: Model<S, Value = Option<f64>>,
    {
        ProgressBar::new(move |state: &S| ProgressOptions::new(value.get(state)))
    }

    /// A bar as the options `options` reads from the page state say.
    pub fn new<M>(options: M) -> ProgressBar<M> {
        ProgressBar { options }
    }
}

impl<S, M> Component<S> for ProgressBar<M>
where
    M: Model<S, Value = ProgressOptions>,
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
        let name = markup.element().map_or("", |element| element.name());
        if name != "div" || !markup.has_body() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("{}: a ProgressBar is a <div>, not a <{name}>", markup.location()),
            ));
        }
        let options = self.options.get(state);
        let look = Look::around(cx);
        cx.append_attribute("class", &bar_classes(&look, options.still), " ");
        cx.open_tag(markup);
        write_bar(cx.out(), &look, &options);
        cx.close_tag(markup);
        Ok(())
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        progress_styles(head);
        Ok(())
    }
}

/// Asks for the style sheets of the progress bars that a template writes in `antilia-progress-bar` classes, as an
/// infinite list's entries do, without a [`ProgressBar`] of its own.
pub fn progress_styles(head: &mut Head<'_>) {
    for style in [&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::PROGRESS_BAR_CSS] {
        head.style(style.url());
    }
}

/// The classes of the element around a bar in `look`: of a still bar with `still`.
pub(crate) fn bar_classes(look: &Look, still: bool) -> String {
    let parts: &[Part] = if still {
        &[Part::PROGRESS, Part::PROGRESS_STILL]
    } else {
        &[Part::PROGRESS]
    };
    look.classes(parts)
}

/// Writes what is inside the element around a bar of `options` in `look`: the `<progress>`, and its percentage on it.
pub(crate) fn write_bar(out: &mut HtmlWriter, look: &Look, options: &ProgressOptions) {
    out.markup("<progress");
    out.attribute("class", &look.classes(&[Part::PROGRESS_VALUE]));
    out.markup(r#" max="100""#);
    match options.percentage() {
        None => {
            if let Some(name) = &options.accessible_name {
                out.attribute("aria-label", name);
            }
            out.markup("></progress>");
        }
        Some(percentage) => {
            let shown = format!("{percentage}%");
            out.attribute("value", &percentage.to_string());
            if let Some(name) = &options.accessible_name {
                out.attribute("aria-label", name);
            }
            out.markup(">");
            out.text(&shown);
            out.markup("</progress><span");
            out.attribute("class", &look.classes(&[Part::PROGRESS_LABEL]));
            out.markup(r#" aria-hidden="true">"#);
            out.text(options.label.as_deref().unwrap_or(&shown));
            out.markup("</span>");
        }
    }
}

impl<M> std::fmt::Debug for ProgressBar<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProgressBar").finish_non_exhaustive()
    }
}

/// What a [`ProgressBar`] shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProgressOptions {
    /// The percentage, rounded and kept within 0 and 100; `None` while the progress is unknown.
    pub value: Option<f64>,
    /// Whether the bar is solid, without moving stripes: for a figure rather than something under way.
    #[serde(default)]
    pub still: bool,
    /// The text on the bar in place of its percentage, which screen readers still read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The bar's name for screen readers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accessible_name: Option<String>,
}

impl ProgressOptions {
    /// A moving bar of `value`, `None` while it is unknown.
    pub fn new(value: Option<f64>) -> Self {
        Self {
            value,
            ..Self::default()
        }
    }

    /// The same bar, still.
    pub fn still(mut self) -> Self {
        self.still = true;
        self
    }

    /// The same bar, showing `label` in place of its percentage.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The same bar, named `name` for screen readers.
    pub fn accessible_name(mut self, name: impl Into<String>) -> Self {
        self.accessible_name = Some(name.into());
        self
    }

    /// The percentage shown, 0 to 100; `None` while the progress is unknown.
    pub fn percentage(&self) -> Option<u8> {
        self.value
            .map(|value| if value.is_nan() { 0.0 } else { value.round().clamp(0.0, 100.0) } as u8)
    }
}
