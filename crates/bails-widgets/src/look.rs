//! The looks of the widgets: light, dark, or the browser's choice, as in Advanced Widgets (#61).

use bails::asset::Asset;
use bails::components::AttributeValue;
use serde::{Deserialize, Serialize};

use crate::assets;

/// The look of the widgets inside an element: their colors, light or dark, or those the browser prefers. A page puts
/// its classes on an element, its `<body>` or any other, as an attribute behavior's value:
///
/// ```
/// use bails::{ComponentExt, Container};
/// use bails_widgets::Look;
///
/// struct Settings {
///     look: Look,
/// }
///
/// let page = Container::empty().append_attribute("class", |settings: &Settings| settings.look, " ");
/// # let _ = page;
/// ```
///
/// The colors are those of Advanced Widgets' themes `default` and `dark`, in the style sheet [`Look::style`], which
/// every widget of this crate loads. Outside a look the widgets take the colors their style sheets fall back to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    /// Light colors.
    Light,
    /// Dark colors.
    Dark,
    /// The browser's choice: dark when it prefers dark colors (`prefers-color-scheme`), light otherwise.
    #[default]
    Browser,
}

impl Look {
    /// The looks.
    pub const ALL: [Look; 3] = [Look::Light, Look::Dark, Look::Browser];

    /// The classes of the look, for the element whose widgets take it: `antilia-theme antilia-theme-dark`.
    pub fn classes(self) -> &'static str {
        match self {
            Look::Light => "antilia-theme antilia-theme-light",
            Look::Dark => "antilia-theme antilia-theme-dark",
            Look::Browser => "antilia-theme antilia-theme-browser",
        }
    }

    /// The style sheet of the looks.
    pub fn style() -> &'static Asset {
        &assets::LOOK_CSS
    }
}

impl AttributeValue for Look {
    fn into_attribute(self) -> Option<String> {
        Some(self.classes().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_style_sheet_has_the_classes_of_every_look() {
        let css = std::str::from_utf8(Look::style().bytes()).unwrap();

        for look in Look::ALL {
            for class in look.classes().split(' ') {
                assert!(css.contains(&format!(".{class}")), "{class}");
            }
        }
        assert!(
            css.contains("prefers-color-scheme:dark") || css.contains("prefers-color-scheme: dark"),
            "{css}"
        );
    }
}
