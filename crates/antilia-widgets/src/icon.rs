use bails::html::HtmlWriter;
use bails::{Component, Markup, RenderContext, Result};

/// An icon: inline SVG markup, or the classes of a font's icon. As a component of its own it shows in its template's
/// element: `<span bails:id="icon"></span>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Icon(Kind);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Svg(&'static str),
    Font(&'static str),
}

impl Icon {
    /// An icon of the SVG `markup`, written as it is.
    pub const fn svg(markup: &'static str) -> Self {
        Self(Kind::Svg(markup))
    }

    /// An icon of a font, an `<i>` of the classes `classes`; Font Awesome's draw with `font_awesome::STYLE`.
    pub const fn font(classes: &'static str) -> Self {
        Self(Kind::Font(classes))
    }

    pub(crate) fn markup(&self) -> String {
        let mut out = HtmlWriter::new();
        self.write(&mut out);
        out.into_string()
    }

    pub(crate) fn write(&self, out: &mut HtmlWriter) {
        match self.0 {
            Kind::Svg(markup) => out.markup(markup),
            Kind::Font(classes) => {
                out.markup("<i");
                out.attribute("class", classes);
                out.markup(r#" aria-hidden="true"></i>"#);
            }
        }
    }
}

impl<S: Send + Sync> Component<S> for Icon {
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

    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.open_tag(markup);
        self.write(cx.out());
        cx.close_tag(markup);
        Ok(())
    }
}
