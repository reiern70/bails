use bails::html::HtmlWriter;

/// An icon: inline SVG markup, or the classes of a font's icon.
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
