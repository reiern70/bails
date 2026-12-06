//! The theme a [theme editor](super) edits (#231): [`EditedTheme`], its properties, and what it writes.

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::sync::LazyLock;

use serde::de::{self, Deserializer};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::color::{Rgba, Shadow, ValueError};
use crate::assets;
use crate::theme::{Theme, ThemeError};

/// The prefix of a theme's custom properties: `--antilia-theme-`.
pub const VARIABLE_PREFIX: &str = "--antilia-theme-";

/// A property of a theme the editor changes: one of the custom properties `--antilia-theme-<name>` a theme sets, in
/// the order Advanced Widgets' `antilia-theme.css` sets them, but `color-scheme`, which is the theme's
/// [darkness](EditedTheme::dark), and the `-rgb` ones, which the editor writes from their colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Property {
    /// Headers, the bar of a progress bar.
    Primary,
    /// Borders and gradients next to the primary color.
    PrimaryDark,
    /// Text on the primary color.
    OnPrimary,
    /// Links, focus and drag indicators.
    Accent,
    /// Text.
    Text,
    /// The background of content, such as rows.
    Surface,
    /// The alternating background, such as every other row.
    SurfaceAlt,
    /// The background of the content under the pointer.
    Hover,
    /// The background of selected content.
    Selected,
    /// The background of notices.
    Highlight,
    /// The background of toolbars.
    Toolbar,
    /// Borders.
    Border,
    /// The filled part of a progress bar.
    Progress,
    /// The end of the filled part's gradient.
    ProgressDark,
    /// The empty part of a progress bar.
    Track,
    /// The dimming over content a veil or a dialog blocks.
    Veil,
    /// What went well.
    Success,
    /// What went wrong.
    Error,
    /// What asks for attention.
    Warning,
    /// Information.
    Info,
    /// The page's background, around the content.
    Page,
    /// The background of navigation, such as a side bar.
    Nav,
    /// A soft tint of the primary color, behind the current item of a menu.
    PrimarySoft,
    /// The primary color as text, such as the current item of a menu.
    PrimaryText,
    /// Secondary text, such as hints and labels.
    Muted,
    /// Links under the pointer.
    AccentHover,
    /// The shadow of raised content, such as cards: a [`Shadow`], not a color.
    Shadow,
    /// The ring around a focused control.
    Focus,
}

/// The number of the properties that are colors: all but [`Property::Shadow`].
const COLORS: usize = 27;

impl Property {
    /// Every property, in the order of Advanced Widgets' `antilia-theme.css`.
    pub const ALL: [Property; 28] = [
        Property::Primary,
        Property::PrimaryDark,
        Property::OnPrimary,
        Property::Accent,
        Property::Text,
        Property::Surface,
        Property::SurfaceAlt,
        Property::Hover,
        Property::Selected,
        Property::Highlight,
        Property::Toolbar,
        Property::Border,
        Property::Progress,
        Property::ProgressDark,
        Property::Track,
        Property::Veil,
        Property::Success,
        Property::Error,
        Property::Warning,
        Property::Info,
        Property::Page,
        Property::Nav,
        Property::PrimarySoft,
        Property::PrimaryText,
        Property::Muted,
        Property::AccentHover,
        Property::Shadow,
        Property::Focus,
    ];

    /// The colors a theme gives the red, green and blue of too, as `--antilia-theme-<name>-rgb: r, g, b`, for the
    /// widgets' colors with an opacity.
    pub const WITH_CHANNELS: [Property; 9] = [
        Property::Primary,
        Property::Accent,
        Property::AccentHover,
        Property::Text,
        Property::Surface,
        Property::Success,
        Property::Error,
        Property::Warning,
        Property::Info,
    ];

    /// Its name, as its custom property has it: `primary-dark`.
    pub fn name(self) -> &'static str {
        match self {
            Property::Primary => "primary",
            Property::PrimaryDark => "primary-dark",
            Property::OnPrimary => "on-primary",
            Property::Accent => "accent",
            Property::Text => "text",
            Property::Surface => "surface",
            Property::SurfaceAlt => "surface-alt",
            Property::Hover => "hover",
            Property::Selected => "selected",
            Property::Highlight => "highlight",
            Property::Toolbar => "toolbar",
            Property::Border => "border",
            Property::Progress => "progress",
            Property::ProgressDark => "progress-dark",
            Property::Track => "track",
            Property::Veil => "veil",
            Property::Success => "success",
            Property::Error => "error",
            Property::Warning => "warning",
            Property::Info => "info",
            Property::Page => "page",
            Property::Nav => "nav",
            Property::PrimarySoft => "primary-soft",
            Property::PrimaryText => "primary-text",
            Property::Muted => "muted",
            Property::AccentHover => "accent-hover",
            Property::Shadow => "shadow",
            Property::Focus => "focus",
        }
    }

    /// The property named `name`, as [`name`](Self::name) writes it.
    pub fn named(name: &str) -> Option<Property> {
        Property::ALL.into_iter().find(|property| property.name() == name)
    }

    /// Its custom property: `--antilia-theme-primary-dark`.
    pub fn variable(self) -> String {
        format!("{VARIABLE_PREFIX}{}", self.name())
    }

    /// The key of the text that says what it colors: `antilia-theme-editor-property-primary-dark`.
    pub fn description_key(self) -> String {
        format!("antilia-theme-editor-property-{}", self.name())
    }

    /// Whether it is a color: all but [`Property::Shadow`].
    pub fn is_color(self) -> bool {
        self != Property::Shadow
    }

    /// Whether a color picker, an `<input type="color">`, edits it beside its text: the colors usually opaque, all but
    /// the veil and the focus ring, which are seen through, and the shadow.
    pub fn has_picker(self) -> bool {
        !matches!(self, Property::Veil | Property::Focus | Property::Shadow)
    }

    /// Its place among the colors.
    pub(crate) fn slot(self) -> Option<usize> {
        match self {
            Property::Shadow => None,
            Property::Focus => Some(COLORS - 1),
            other => Some(other as usize),
        }
    }
}

impl fmt::Display for Property {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The values of a theme: its darkness, its colors and its shadow.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Values {
    pub(crate) dark: bool,
    pub(crate) colors: [Rgba; COLORS],
    pub(crate) shadow: Shadow,
}

/// The block of declarations of the rule for `.<class>` alone in `css`.
fn block<'a>(css: &'a str, class: &str) -> Option<&'a str> {
    let selector = format!(".{class}{{");
    let start = css.find(&selector)? + selector.len();
    let end = css[start..].find('}')? + start;
    Some(&css[start..end])
}

/// The values of the built-in theme of class `class`, as the themes' style sheet sets them; `None` for a theme whose
/// values the grammar does not read, as Bootstrap's, which takes them from Bootstrap's own variables.
fn builtin_values(css: &str, class: &str) -> Option<Values> {
    let declarations: BTreeMap<&str, &str> = block(css, class)?
        .split(';')
        .filter_map(|declaration| {
            let (name, value) = declaration.split_once(':')?;
            Some((name.trim().strip_prefix(VARIABLE_PREFIX)?, value.trim()))
        })
        .collect();
    let dark = match *declarations.get("color-scheme")? {
        "dark" => true,
        "light" => false,
        _ => return None,
    };
    let mut colors = [Rgba::BLACK; COLORS];
    let mut shadow = Shadow::NONE;
    for property in Property::ALL {
        let value = declarations.get(property.name())?;
        match property.slot() {
            Some(slot) => colors[slot] = Rgba::parse(value).ok()?,
            None => shadow = Shadow::parse(value).ok()?,
        }
    }
    Some(Values { dark, colors, shadow })
}

/// The built-in themes an edit starts from, each with its values: those whose values are colors.
static STARTS: LazyLock<Vec<(Theme, Values)>> = LazyLock::new(|| {
    let css = std::str::from_utf8(assets::THEMES_CSS.bytes()).unwrap_or_default();
    Theme::all()
        .into_iter()
        .filter(|theme| theme.is_dark().is_some())
        .filter_map(|theme| {
            let values = builtin_values(css, &theme.class())?;
            Some((theme, values))
        })
        .collect()
});

/// The values of the built-in theme `theme`, if an edit can start from it.
fn start_values(theme: &Theme) -> Option<&'static Values> {
    STARTS
        .iter()
        .find(|(start, _)| start == theme)
        .map(|(_, values)| values)
}

/// A theme of the application's own being edited, which the page keeps in its state: the built-in theme it started
/// from, its name and its class, as [`Theme::custom`] takes them, whether it is dark, and the value of each
/// [`Property`].
///
/// Each value was read from the strict grammar of [colors](super::color) or of shadows and is kept as numbers, so
/// what the editor writes, its [style sheet](Self::css), is made of the properties' names and those numbers alone.
///
/// It is kept in the page's state, a few hundred bytes. In a format a person reads, as JSON, its values are written as
/// CSS, by the names of their properties, and read back through the grammar, so an application may keep it in a store
/// of its own; a value the grammar refuses, or a name or a class that [`Theme::custom`] refuses, is an error.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EditedTheme {
    pub(crate) start: Theme,
    pub(crate) name: String,
    pub(crate) class: String,
    pub(crate) values: Values,
}

/// The name and the class of an edited theme until the user gives others.
const DEFAULT_NAME: &str = "my-theme";

impl Default for EditedTheme {
    /// [`Theme::DEFAULT`]'s colors, named and of the class `my-theme`.
    fn default() -> Self {
        EditedTheme::starting(&Theme::DEFAULT).unwrap_or_else(|| EditedTheme {
            start: Theme::DEFAULT,
            name: DEFAULT_NAME.to_owned(),
            class: DEFAULT_NAME.to_owned(),
            values: Values {
                dark: false,
                colors: [Rgba::BLACK; COLORS],
                shadow: Shadow::NONE,
            },
        })
    }
}

impl EditedTheme {
    /// The built-in themes an edit starts from: those of Advanced Widgets whose values are colors, all but
    /// [`Theme::BOOTSTRAP`] and [`Theme::BOOTSTRAP_DARK`], which take theirs from Bootstrap's style sheet, and
    /// [`Theme::BROWSER`], which is one of two.
    pub fn starts() -> Vec<Theme> {
        STARTS.iter().map(|(theme, _)| theme.clone()).collect()
    }

    /// An edit of `theme`'s colors, named and of the class `my-theme`; `None` for a theme it does not start from
    /// ([`starts`](Self::starts)).
    pub fn starting(theme: &Theme) -> Option<EditedTheme> {
        Some(EditedTheme {
            start: theme.clone(),
            name: DEFAULT_NAME.to_owned(),
            class: DEFAULT_NAME.to_owned(),
            values: start_values(theme)?.clone(),
        })
    }

    /// Starts again from `theme`'s colors, keeping the name and the class; `false`, and nothing changed, for a theme
    /// it does not start from.
    pub fn restart(&mut self, theme: &Theme) -> bool {
        match start_values(theme) {
            Some(values) => {
                self.start = theme.clone();
                self.values = values.clone();
                true
            }
            None => false,
        }
    }

    /// The built-in theme it started from.
    pub fn start(&self) -> &Theme {
        &self.start
    }

    /// Its name, as [`Theme::custom`] takes it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Its class, as [`Theme::custom`] takes it.
    pub fn class(&self) -> &str {
        &self.class
    }

    /// Names it `name`, unless [`Theme::custom`] refuses the name, which the error says.
    pub fn set_name(&mut self, name: &str) -> Result<(), ThemeError> {
        Theme::custom(name, &self.class, self.values.dark)?;
        name.clone_into(&mut self.name);
        Ok(())
    }

    /// Gives it the class `class`, unless [`Theme::custom`] refuses the class, which the error says.
    pub fn set_class(&mut self, class: &str) -> Result<(), ThemeError> {
        Theme::custom(&self.name, class, self.values.dark)?;
        class.clone_into(&mut self.class);
        Ok(())
    }

    /// Whether it is dark, its `color-scheme`, which tells the browser how to draw the canvas, the scroll bars and the
    /// form controls.
    pub fn dark(&self) -> bool {
        self.values.dark
    }

    /// Makes it dark, or light.
    pub fn set_dark(&mut self, dark: bool) {
        self.values.dark = dark;
    }

    /// The color of `property`; `None` for the shadow.
    pub fn color(&self, property: Property) -> Option<Rgba> {
        property.slot().map(|slot| self.values.colors[slot])
    }

    /// Gives `property` the color `color`; nothing for the shadow.
    pub fn set_color(&mut self, property: Property, color: Rgba) {
        if let Some(slot) = property.slot() {
            self.values.colors[slot] = color;
        }
    }

    /// Its shadow.
    pub fn shadow(&self) -> &Shadow {
        &self.values.shadow
    }

    /// Gives it the shadow `shadow`.
    pub fn set_shadow(&mut self, shadow: Shadow) {
        self.values.shadow = shadow;
    }

    /// The value of `property` as CSS: `#c2410c`, `rgba(255, 255, 255, 0.6)`, or the shadow's.
    pub fn value(&self, property: Property) -> String {
        match self.color(property) {
            Some(color) => color.css(),
            None => self.values.shadow.css(),
        }
    }

    /// Gives `property` the value `text` writes, from the grammar of [colors](super::color), or of shadows for the
    /// shadow; the error says why it refused it, and nothing changed.
    pub fn set(&mut self, property: Property, text: &str) -> Result<(), ValueError> {
        match property.slot() {
            Some(slot) => self.values.colors[slot] = Rgba::parse(text)?,
            None => self.values.shadow = Shadow::parse(text)?,
        }
        Ok(())
    }

    /// The theme it makes, [`Theme::custom`] of its name, its class and its darkness, which an application that served
    /// its [style sheet](Self::css) puts on its pages.
    pub fn theme(&self) -> Theme {
        Theme::custom(&self.name, &self.class, self.values.dark).unwrap_or_default()
    }

    /// The version of its values: 16 hexadecimal digits of their SHA-256, which changes when any of them does.
    pub fn version(&self) -> String {
        let digest = Sha256::digest(self.declarations("", "").as_bytes());
        digest[..8].iter().fold(String::with_capacity(16), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
    }

    /// The theme of its draft under the class `class`, which [`draft_css`](Self::draft_css) sets: what the editor's
    /// preview is under.
    pub fn draft_theme(&self, class: &str) -> Theme {
        Theme::custom(class, class, self.values.dark).unwrap_or_default()
    }

    /// The declarations of its custom properties, each after `indent` and before `end`, in the order of Advanced
    /// Widgets' `antilia-theme.css`, then the `-rgb` ones.
    fn declarations(&self, indent: &str, end: &str) -> String {
        let mut css = String::new();
        let mut declare = |name: &str, value: &str| {
            let _ = write!(css, "{indent}{VARIABLE_PREFIX}{name}: {value};{end}");
        };
        for property in Property::ALL {
            declare(property.name(), &self.value(property));
            if property == Property::Veil {
                declare("color-scheme", if self.values.dark { "dark" } else { "light" });
            }
        }
        for property in Property::WITH_CHANNELS {
            if let Some(color) = self.color(property) {
                declare(&format!("{}-rgb", property.name()), &color.triplet());
            }
        }
        css
    }

    /// The rule that draws the page's canvas, its scroll bars and its form controls dark or light under `class` on
    /// its `<body>`, as `look.css` does for the built-in themes.
    fn canvas(&self, class: &str, spaced: bool) -> String {
        let scheme = if self.values.dark { "dark" } else { "light" };
        if spaced {
            format!(":root:has(> body.{class}) {{\n\tcolor-scheme: {scheme};\n}}\n")
        } else {
            format!(":root:has(>body.{class}){{color-scheme:{scheme}}}")
        }
    }

    /// The style sheet of its draft, under the class `class`, as the editor serves it: compact, and made of the
    /// properties' names and the values' numbers alone.
    pub fn draft_css(&self, class: &str) -> String {
        format!(".{class}{{{}}}{}", self.declarations("", ""), self.canvas(class, false))
    }

    /// Its style sheet, under its class, for an application to serve: what the editor exports.
    pub fn css(&self) -> String {
        let class = &self.class;
        format!(
            "/* The theme \"{name}\" of Antilia Widgets. Theme::custom(\"{name}\", \"{class}\", {dark}) puts the \
             classes \"antilia-theme {class}\" on an element. */\n.{class} {{\n{}}}\n\n{}",
            self.declarations("\t", "\n"),
            self.canvas(class, true),
            name = self.name,
            dark = self.values.dark,
        )
    }

    /// The Rust that makes the theme in an application, with its style sheet, `<class>.css`, as an asset: what the
    /// editor exports.
    pub fn rust(&self) -> String {
        format!(
            "use antilia_widgets::Theme;\nuse bails::asset::Asset;\n\n\
             /// The style sheet of the theme `{name}`, `{class}.css` next to this file, which the application serves \
             with\n/// `App::builder().asset(&THEME_CSS)` and a page asks for with `head.style(THEME_CSS.url())`.\n\
             pub static THEME_CSS: Asset = bails::asset!(\"{class}.css\");\n\n\
             /// The theme `{name}`, whose colors `{class}.css` sets.\n\
             pub fn theme() -> Theme {{\n    \
             Theme::custom(\"{name}\", \"{class}\", {dark}).expect(\"a name and a class of its own\")\n}}\n",
            name = self.name,
            class = self.class,
            dark = self.values.dark,
        )
    }

    /// The pairs of a color of text and the background it is seen over whose contrast is below what WCAG 2 asks for
    /// text (AA), 4.5. They are warnings, not errors: the theme is still made.
    pub fn contrast(&self) -> Vec<ContrastWarning> {
        CONTRAST
            .iter()
            .filter_map(|&(foreground, background, needed)| {
                let (front, back) = (self.color(foreground)?, self.color(background)?);
                let back = back.over(self.color(Property::Page).unwrap_or(Rgba::WHITE));
                let ratio = (front.contrast(back) * 100.0).floor() as u32;
                (ratio < needed).then_some(ContrastWarning {
                    foreground,
                    background,
                    ratio,
                    needed,
                })
            })
            .collect()
    }
}

/// The pairs the contrast is checked of: a color, the background it is seen over, and the ratio needed, in
/// hundredths.
const CONTRAST: [(Property, Property, u32); 14] = [
    (Property::Text, Property::Surface, 450),
    (Property::Text, Property::SurfaceAlt, 450),
    (Property::Text, Property::Page, 450),
    (Property::Text, Property::Nav, 450),
    (Property::Text, Property::Hover, 450),
    (Property::Text, Property::Selected, 450),
    (Property::Text, Property::Highlight, 450),
    (Property::Text, Property::Toolbar, 450),
    (Property::OnPrimary, Property::Primary, 450),
    (Property::PrimaryText, Property::Surface, 450),
    (Property::PrimaryText, Property::PrimarySoft, 450),
    (Property::Muted, Property::Surface, 450),
    (Property::Accent, Property::Surface, 450),
    (Property::AccentHover, Property::Surface, 450),
];

/// A color seen over a background with less contrast than WCAG 2 asks for: see [`EditedTheme::contrast`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContrastWarning {
    foreground: Property,
    background: Property,
    ratio: u32,
    needed: u32,
}

impl ContrastWarning {
    /// The color, such as the text.
    pub fn foreground(&self) -> Property {
        self.foreground
    }

    /// The background it is seen over, such as the surface.
    pub fn background(&self) -> Property {
        self.background
    }

    /// Their contrast ratio, rounded down to hundredths: `3.21`.
    pub fn ratio(&self) -> String {
        format!("{}.{:02}", self.ratio / 100, self.ratio % 100)
    }

    /// The ratio WCAG 2 asks for: `4.5`.
    pub fn needed(&self) -> String {
        if self.needed.is_multiple_of(100) {
            (self.needed / 100).to_string()
        } else {
            format!("{}.{}", self.needed / 100, (self.needed % 100) / 10)
        }
    }
}

/// How an edited theme is kept in a format that does not say what it holds, as the pages' states.
#[derive(Serialize, Deserialize)]
struct Compact {
    start: Theme,
    name: String,
    class: String,
    dark: bool,
    colors: [Rgba; COLORS],
    shadow: Shadow,
}

/// How an edited theme is kept in a format a person reads, as JSON: its values as CSS, by their properties' names.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Readable {
    start: Theme,
    name: String,
    class: String,
    dark: bool,
    values: BTreeMap<String, String>,
}

impl Serialize for EditedTheme {
    fn serialize<Z: Serializer>(&self, serializer: Z) -> Result<Z::Ok, Z::Error> {
        if serializer.is_human_readable() {
            Readable {
                start: self.start.clone(),
                name: self.name.clone(),
                class: self.class.clone(),
                dark: self.values.dark,
                values: Property::ALL
                    .into_iter()
                    .map(|property| (property.name().to_owned(), self.value(property)))
                    .collect(),
            }
            .serialize(serializer)
        } else {
            Compact {
                start: self.start.clone(),
                name: self.name.clone(),
                class: self.class.clone(),
                dark: self.values.dark,
                colors: self.values.colors,
                shadow: self.values.shadow.clone(),
            }
            .serialize(serializer)
        }
    }
}

/// A theme it does not start from comes back as started from [`Theme::DEFAULT`], with its own values; a value the
/// grammar refuses, an unknown property, or a name or a class that [`Theme::custom`] refuses is an error.
impl<'de> Deserialize<'de> for EditedTheme {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut theme = EditedTheme::default();
        let (start, name, class) = if deserializer.is_human_readable() {
            let kept = Readable::deserialize(deserializer)?;
            if start_values(&kept.start).is_some() {
                theme.restart(&kept.start);
            }
            theme.values.dark = kept.dark;
            for (name, value) in &kept.values {
                let property = Property::named(name)
                    .ok_or_else(|| de::Error::custom(format!("`{name}` is no property of a theme")))?;
                theme
                    .set(property, value)
                    .map_err(|error| de::Error::custom(format!("{name}: {error}")))?;
            }
            (kept.start, kept.name, kept.class)
        } else {
            let kept = Compact::deserialize(deserializer)?;
            theme.values = Values {
                dark: kept.dark,
                colors: kept.colors,
                shadow: kept.shadow,
            };
            (kept.start, kept.name, kept.class)
        };
        Theme::custom(&name, &class, theme.values.dark).map_err(de::Error::custom)?;
        if start_values(&start).is_some() {
            theme.start = start;
        }
        theme.name = name;
        theme.class = class;
        Ok(theme)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_starts_from_each_theme_whose_values_are_colors() {
        let names: Vec<String> = EditedTheme::starts()
            .iter()
            .map(|theme| theme.name().to_owned())
            .collect();
        assert_eq!(
            names,
            [
                "default",
                "blue",
                "red",
                "grey",
                "green",
                "navy",
                "light-blue",
                "magenta",
                "rose",
                "dark"
            ]
        );
        let css = std::str::from_utf8(assets::THEMES_CSS.bytes()).unwrap();
        for theme in EditedTheme::starts() {
            let edited = EditedTheme::starting(&theme).unwrap();
            assert_eq!(edited.dark(), theme.is_dark().unwrap());
            // Each value reads back as the theme's own, number for number.
            let declared = block(css, &theme.class()).unwrap();
            for declaration in declared.split(';') {
                let (name, value) = declaration.split_once(':').unwrap();
                let name = name.trim().strip_prefix(VARIABLE_PREFIX).unwrap();
                let value = value.trim();
                let written = match name.strip_suffix("-rgb") {
                    Some(color) => edited.color(Property::named(color).unwrap()).unwrap().triplet(),
                    None if name == "color-scheme" => (if edited.dark() { "dark" } else { "light" }).to_owned(),
                    None => edited.value(Property::named(name).unwrap()),
                };
                let same = match Property::named(name) {
                    Some(Property::Shadow) => Shadow::parse(value).unwrap().css() == written,
                    Some(_) => Rgba::parse(value).unwrap().css() == written,
                    None => value == written,
                };
                assert!(same, "{} {name}: {value} against {written}", theme.name());
            }
        }
        assert!(EditedTheme::starting(&Theme::BOOTSTRAP).is_none());
        assert!(EditedTheme::starting(&Theme::BROWSER).is_none());
    }

    #[test]
    fn its_style_sheets_are_made_of_names_and_numbers() {
        let mut edited = EditedTheme::default();
        assert_eq!(edited.set(Property::Primary, " RGB(31 42 92) "), Ok(()));
        assert_eq!(
            edited.set(Property::Primary, "red;}body{x:y"),
            Err(ValueError::NotAColor)
        );
        assert_eq!(edited.value(Property::Primary), "#1f2a5c");
        edited.set_name("ocean").unwrap();
        edited.set_class("app-ocean").unwrap();
        edited.set_dark(true);

        let class = "antilia-edit-0a1b2c3d";
        let draft = edited.draft_css(class);
        assert!(
            draft.starts_with(&format!(".{class}{{--antilia-theme-primary: #1f2a5c;")),
            "{draft}"
        );
        assert!(draft.contains("--antilia-theme-color-scheme: dark;"));
        assert!(draft.contains("--antilia-theme-primary-rgb: 31, 42, 92;"));
        assert!(draft.ends_with(&format!(":root:has(>body.{class}){{color-scheme:dark}}")));
        let allowed = |byte: u8| byte.is_ascii_alphanumeric() || b" #-:;,.()>{}".contains(&byte);
        assert!(draft.bytes().all(allowed), "{draft}");
        assert_eq!(draft.matches('{').count(), 2);

        let css = edited.css();
        assert!(
            css.contains(".app-ocean {\n\t--antilia-theme-primary: #1f2a5c;\n"),
            "{css}"
        );
        assert!(css.contains(":root:has(> body.app-ocean) {\n\tcolor-scheme: dark;\n}"));
        let rust = edited.rust();
        assert!(rust.contains("Theme::custom(\"ocean\", \"app-ocean\", true)"), "{rust}");
        assert!(rust.contains("bails::asset!(\"app-ocean.css\")"));
        assert_eq!(edited.theme(), Theme::custom("ocean", "app-ocean", true).unwrap());
        assert_eq!(edited.draft_theme(class).classes(), format!("antilia-theme {class}"));
        assert_eq!(edited.version().len(), 16);

        let before = edited.version();
        edited.set(Property::Shadow, "none").unwrap();
        assert_ne!(edited.version(), before, "a new value, a new version");
        assert!(edited.draft_css(class).contains("--antilia-theme-shadow: none;"));
    }

    #[test]
    fn a_name_or_a_class_theme_custom_refuses_is_refused() {
        let mut edited = EditedTheme::default();
        assert_eq!(edited.set_name("navy"), Err(ThemeError::Taken("navy".into())));
        assert_eq!(edited.set_class("x\"y"), Err(ThemeError::Class("x\"y".into())));
        assert_eq!((edited.name(), edited.class()), ("my-theme", "my-theme"));
    }

    #[test]
    fn contrast_below_wcags_is_warned_of() {
        let mut edited = EditedTheme::starting(&Theme::NAVY).unwrap();
        assert_eq!(edited.contrast(), Vec::new(), "the built-in themes pass");
        edited.set(Property::Text, "#999999").unwrap();
        let warned: Vec<(Property, Property)> = edited
            .contrast()
            .iter()
            .map(|warning| (warning.foreground(), warning.background()))
            .collect();
        assert!(warned.contains(&(Property::Text, Property::Surface)), "{warned:?}");
        let warning = edited.contrast()[0];
        assert_eq!(warning.needed(), "4.5");
        assert_eq!(warning.ratio(), "2.84");
    }

    #[test]
    fn it_is_kept_compact_in_a_pages_state_and_as_css_in_json() {
        let mut edited = EditedTheme::starting(&Theme::DARK).unwrap();
        edited.set(Property::Veil, "rgb(0 0 0 / 40%)").unwrap();
        edited.set_name("night").unwrap();

        let compact = postcard::to_allocvec(&edited).unwrap();
        assert!(compact.len() < 200, "{} bytes", compact.len());
        assert_eq!(postcard::from_bytes::<EditedTheme>(&compact).unwrap(), edited);

        let json = serde_json::to_value(&edited).unwrap();
        assert_eq!(json["start"], "dark");
        assert_eq!(json["values"]["veil"], "rgba(0, 0, 0, 0.4)");
        assert_eq!(serde_json::from_value::<EditedTheme>(json.clone()).unwrap(), edited);

        let mut refused = json.clone();
        refused["values"]["primary"] = "url(x)".into();
        assert!(serde_json::from_value::<EditedTheme>(refused).is_err());
        let mut unknown = json.clone();
        unknown["values"]["evil"] = "#000".into();
        assert!(serde_json::from_value::<EditedTheme>(unknown).is_err());
        let mut class = json;
        class["class"] = "a b".into();
        assert!(serde_json::from_value::<EditedTheme>(class).is_err());
    }
}
