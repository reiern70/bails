//! The themes of the widgets, as in Advanced Widgets (#223): the colors of the widgets inside an element, and of the
//! element itself.
//!
//! A [`Theme`] is one of Advanced Widgets' twelve, [`Theme::BROWSER`], which is light or dark as the browser prefers,
//! or an application's own ([`Theme::custom`]). A page puts it on an element, its `<body>` or any other, with
//! [`ThemeExt::theme`], from its state, so an Ajax update of the element switches it; and lets the user choose one
//! with a [`ThemeChoice`].

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use bails::asset::Asset;
use bails::components::AttributeValue;
use bails::form::{ChoiceRenderer, FormPart};
use bails::{
    Announcement, Answer, BoxFuture, Child, Component, ComponentExt, Event, EventContext, Head, Lens, Markup, Model,
    Params, RenderContext, ResourceContext, Result, WithChildren,
};
use serde::de::{self, Deserializer};
use serde::ser::{SerializeStruct, Serializer};
use serde::{Deserialize, Serialize};

use crate::dropdown::Dropdown;
use crate::{assets, tables};

/// The attribute that puts Bootstrap's own components in a color mode, `light` or `dark`, which a theme of Bootstrap's
/// colors writes on its element.
pub const BOOTSTRAP_MODE_ATTRIBUTE: &str = "data-bs-theme";

/// The theme of the widgets inside an element, and of the element: their colors.
///
/// The element gets the classes `antilia-theme antilia-theme-<name>` ([`classes`](Self::classes)), whose colors are
/// in the style sheets [`Theme::styles`], which every widget of this crate loads; [`ThemeExt::theme`] writes them.
/// Outside a theme the widgets take the colors their style sheets fall back to.
///
/// The element takes the theme's colors too: the background around the content (`--antilia-theme-page`) and the text
/// (`--antilia-theme-text`). A page whose `<body>` is under a theme so follows it with no colors of its own, and the
/// browser draws its canvas and its scroll bars light or dark as the theme is. The page's own rules for its background
/// and its text win over the theme's, which weigh nothing.
///
/// A theme is kept in a page's state by its name, and an application's own with its class and whether it is dark; a
/// name the state does not know comes back as [`Theme::BROWSER`].
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Theme(Kind);

#[derive(Clone, PartialEq, Eq, Hash)]
enum Kind {
    /// One of Advanced Widgets' themes, by its place in [`tables::THEMES`].
    Builtin(usize),
    /// Light or dark as the browser prefers.
    Browser,
    /// An application's own.
    Custom(Arc<Custom>),
}

#[derive(PartialEq, Eq, Hash)]
struct Custom {
    name: String,
    class: String,
    dark: bool,
}

/// The place of the theme `name` in [`tables::THEMES`]; a theme the table lacks fails the build.
const fn builtin(name: &str) -> Theme {
    let mut index = 0;
    while index < tables::THEMES.len() {
        if same(tables::THEMES[index].0, name) {
            return Theme(Kind::Builtin(index));
        }
        index += 1;
    }
    panic!("a theme that Advanced Widgets' table lacks");
}

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut index = 0;
    while index < a.len() {
        if a[index] != b[index] {
            return false;
        }
        index += 1;
    }
    true
}

impl Theme {
    /// Orange on light surfaces, Advanced Widgets' default.
    pub const DEFAULT: Theme = builtin("default");
    /// Blue on light surfaces.
    pub const BLUE: Theme = builtin("blue");
    /// Red on light surfaces.
    pub const RED: Theme = builtin("red");
    /// Grey on light surfaces.
    pub const GREY: Theme = builtin("grey");
    /// Green on light surfaces.
    pub const GREEN: Theme = builtin("green");
    /// Navy blue on light surfaces.
    pub const NAVY: Theme = builtin("navy");
    /// Light blue on light surfaces.
    pub const LIGHT_BLUE: Theme = builtin("light-blue");
    /// Magenta on light surfaces.
    pub const MAGENTA: Theme = builtin("magenta");
    /// Rose on light surfaces.
    pub const ROSE: Theme = builtin("rose");
    /// Light text on dark surfaces, with dark form controls.
    pub const DARK: Theme = builtin("dark");
    /// The colors of the Bootstrap on the page, in its light mode.
    pub const BOOTSTRAP: Theme = builtin("bootstrap");
    /// The colors of the Bootstrap on the page, in its dark mode.
    pub const BOOTSTRAP_DARK: Theme = builtin("bootstrap-dark");
    /// [`Theme::DEFAULT`] or [`Theme::DARK`], as the browser prefers (`prefers-color-scheme`): the default theme.
    pub const BROWSER: Theme = Theme(Kind::Browser);

    /// The name of [`Theme::BROWSER`].
    const BROWSER_NAME: &'static str = "browser";

    /// The themes a [`ThemeChoice`] offers by default: [`Theme::BROWSER`], then Advanced Widgets' twelve, in their
    /// order.
    pub fn all() -> Vec<Theme> {
        std::iter::once(Theme::BROWSER)
            .chain((0..tables::THEMES.len()).map(|index| Theme(Kind::Builtin(index))))
            .collect()
    }

    /// The theme of Advanced Widgets, or [`Theme::BROWSER`], whose name is `name`: `default`, `blue`, … or
    /// `browser`.
    pub fn named(name: &str) -> Option<Theme> {
        if name == Self::BROWSER_NAME {
            return Some(Theme::BROWSER);
        }
        tables::THEMES
            .iter()
            .position(|(builtin, _)| *builtin == name)
            .map(|index| Theme(Kind::Builtin(index)))
    }

    /// An application's own theme: `name`, which the page's state keeps and whose label is the text
    /// `antilia-theme-<name>`; the class `class`, whose custom properties the application's own style sheet sets, as
    /// `antilia-theme.css` sets those of Advanced Widgets' themes; and whether it is `dark`, which tells the browser
    /// how to draw the canvas, the scroll bars and the form controls.
    ///
    /// The name and the class are made of lowercase ASCII letters, digits and `-`; the name is none of Advanced
    /// Widgets' nor `browser`, and the class none of their classes, which the error says.
    pub fn custom(name: &str, class: &str, dark: bool) -> std::result::Result<Theme, ThemeError> {
        let plain = |text: &str| {
            !text.is_empty()
                && text
                    .bytes()
                    .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-'))
        };
        if !plain(name) {
            return Err(ThemeError::Name(name.to_owned()));
        }
        if !plain(class) {
            return Err(ThemeError::Class(class.to_owned()));
        }
        if Theme::named(name).is_some() || name == "light" {
            return Err(ThemeError::Taken(name.to_owned()));
        }
        let taken = Theme::all().iter().any(|theme| theme.class() == class)
            || ["antilia-theme", "antilia-theme-light"].contains(&class);
        if taken {
            return Err(ThemeError::Taken(class.to_owned()));
        }
        Ok(Theme(Kind::Custom(Arc::new(Custom {
            name: name.to_owned(),
            class: class.to_owned(),
            dark,
        }))))
    }

    /// The theme's name: `default`, `blue`, …, `browser`, or an application's own.
    pub fn name(&self) -> &str {
        match &self.0 {
            Kind::Builtin(index) => tables::THEMES[*index].0,
            Kind::Browser => Self::BROWSER_NAME,
            Kind::Custom(custom) => &custom.name,
        }
    }

    /// The theme's own class: `antilia-theme-<name>`, or an application's own.
    pub fn class(&self) -> Cow<'_, str> {
        match &self.0 {
            Kind::Custom(custom) => Cow::Borrowed(&custom.class),
            _ => Cow::Owned(format!("antilia-theme-{}", self.name())),
        }
    }

    /// The classes of the element under the theme: `antilia-theme` and the theme's own.
    pub fn classes(&self) -> String {
        format!("antilia-theme {}", self.class())
    }

    /// Whether the theme is dark: `None` for [`Theme::BROWSER`], which is as the browser prefers.
    pub fn is_dark(&self) -> Option<bool> {
        match &self.0 {
            Kind::Builtin(index) => Some(tables::THEMES[*index].1),
            Kind::Browser => None,
            Kind::Custom(custom) => Some(custom.dark),
        }
    }

    /// Whether the theme is an application's own.
    pub fn is_custom(&self) -> bool {
        matches!(self.0, Kind::Custom(_))
    }

    /// The color mode of Bootstrap's own components under a theme of Bootstrap's colors, which its element gets as
    /// [`BOOTSTRAP_MODE_ATTRIBUTE`]: `light` or `dark`; `None` for the others.
    pub fn bootstrap_mode(&self) -> Option<&'static str> {
        if *self == Theme::BOOTSTRAP {
            Some("light")
        } else if *self == Theme::BOOTSTRAP_DARK {
            Some("dark")
        } else {
            None
        }
    }

    /// The text that labels the theme in a [`ThemeChoice`]: `antilia-theme-<name>`.
    pub fn label_key(&self) -> String {
        format!("antilia-theme-{}", self.name())
    }

    /// The style sheets of the themes: Advanced Widgets' twelve, and the page's colors under a theme with
    /// [`Theme::BROWSER`]. Every widget of this crate, and [`ThemeExt::theme`], asks for them.
    pub fn styles() -> [&'static Asset; 2] {
        [&assets::THEMES_CSS, &assets::LOOK_CSS]
    }
}

impl Default for Theme {
    /// [`Theme::BROWSER`].
    fn default() -> Self {
        Theme::BROWSER
    }
}

impl fmt::Debug for Theme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Kind::Custom(custom) => f
                .debug_struct("Theme")
                .field("name", &custom.name)
                .field("class", &custom.class)
                .field("dark", &custom.dark)
                .finish(),
            _ => write!(f, "Theme({})", self.name()),
        }
    }
}

impl AttributeValue for Theme {
    fn into_attribute(self) -> Option<String> {
        Some(self.classes())
    }
}

/// A theme is kept in a page's state, a session or a cookie by its name, and an application's own with its class and
/// whether it is dark: in a format a person reads, as JSON, a name alone or a struct of the three; in one a person does
/// not, which does not say what it holds, as the pages' states, always as the pair of the name and the custom part.
impl Serialize for Theme {
    fn serialize<Z: Serializer>(&self, serializer: Z) -> std::result::Result<Z::Ok, Z::Error> {
        let custom = match &self.0 {
            Kind::Custom(custom) => Some(custom),
            _ => None,
        };
        if !serializer.is_human_readable() {
            return (self.name(), custom.map(|custom| (&custom.class, custom.dark))).serialize(serializer);
        }
        match custom {
            Some(custom) => {
                let mut state = serializer.serialize_struct("Theme", 3)?;
                state.serialize_field("name", &custom.name)?;
                state.serialize_field("class", &custom.class)?;
                state.serialize_field("dark", &custom.dark)?;
                state.end()
            }
            None => serializer.serialize_str(self.name()),
        }
    }
}

/// A name the built-in themes have not reads as [`Theme::BROWSER`], so a theme kept before a version that took it out
/// still reads; an application's own theme that [`Theme::custom`] refuses is an error.
impl<'de> Deserialize<'de> for Theme {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Kept {
            Name(String),
            Custom { name: String, class: String, dark: bool },
        }
        let (name, custom) = if deserializer.is_human_readable() {
            match Kept::deserialize(deserializer)? {
                Kept::Name(name) => (name, None),
                Kept::Custom { name, class, dark } => (name, Some((class, dark))),
            }
        } else {
            <(String, Option<(String, bool)>)>::deserialize(deserializer)?
        };
        Ok(match custom {
            None => Theme::named(&name).unwrap_or_default(),
            Some((class, dark)) => Theme::custom(&name, &class, dark).map_err(de::Error::custom)?,
        })
    }
}

/// Why [`Theme::custom`] refused a theme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeError {
    /// The name is empty or has characters other than lowercase ASCII letters, digits and `-`.
    Name(String),
    /// The class is empty or has characters other than lowercase ASCII letters, digits and `-`.
    Class(String),
    /// The name or the class is one of Advanced Widgets' themes', or `browser`'s.
    Taken(String),
}

impl fmt::Display for ThemeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ThemeError::Name(name) => write!(f, "`{name}` cannot name a theme: only a-z, 0-9 and -"),
            ThemeError::Class(class) => write!(f, "`{class}` cannot be a theme's class: only a-z, 0-9 and -"),
            ThemeError::Taken(taken) => write!(f, "`{taken}` is taken by a theme of Advanced Widgets"),
        }
    }
}

impl std::error::Error for ThemeError {}

/// Puts a theme on any component's element, from the page's state, with [`theme`](ThemeExt::theme).
pub trait ThemeExt<S>: Component<S> + Sized {
    /// The component, whose element gets the classes of the theme `theme` gives ([`Theme::classes`]) and, for a
    /// theme of Bootstrap's colors, its [`BOOTSTRAP_MODE_ATTRIBUTE`], read at each render, so an Ajax update of the
    /// element switches them; it asks for the themes' [style sheets](Theme::styles).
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
    fn theme<M>(self, theme: M) -> Themed<Self, M>
    where
        M: Model<S, Value = Theme>,
    {
        Themed { inner: self, theme }
    }
}

impl<S, C: Component<S>> ThemeExt<S> for C {}

/// A component whose element is under a theme: see [`ThemeExt::theme`].
pub struct Themed<C, M> {
    inner: C,
    theme: M,
}

/// A themed component holds the children of the one it themes, so a template's child may be themed.
impl<C: WithChildren, M> WithChildren for Themed<C, M> {
    type Children = C::Children;
}

impl<S, C, M> Component<S> for Themed<C, M>
where
    C: Component<S>,
    M: Model<S, Value = Theme>,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let theme = self.theme.get(state);
        cx.append_attribute("class", &theme.classes(), " ");
        if let Some(mode) = theme.bootstrap_mode() {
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

    fn placeholder(&self) -> bool {
        self.inner.placeholder()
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

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        for style in Theme::styles() {
            head.style(style.url());
        }
        self.inner.head(state, head)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        self.inner.form_part()
    }
}

/// The labels of the themes, from the widgets' texts: `antilia-theme-<name>`, or the name for a theme whose text the
/// application has not.
#[derive(Clone, Copy, Debug, Default)]
pub struct ThemeLabels;

impl ChoiceRenderer<Theme> for ThemeLabels {
    fn value(&self, theme: &Theme) -> String {
        theme.name().to_owned()
    }

    fn label(&self, theme: &Theme, cx: &RenderContext<'_>) -> String {
        cx.text(&theme.label_key()).unwrap_or_else(|_| theme.name().to_owned())
    }
}

/// The user's choice of a theme, as Advanced Widgets' `ThemeChoice`: a [`Dropdown`] of themes, which writes the one
/// chosen to the page's state by Ajax, as soon as the user chooses it, and renders again the component that puts it
/// on its element.
///
/// ```
/// use antilia_widgets::{Theme, ThemeChoice, ThemeExt};
/// use bails::{Container, lens};
///
/// struct Settings {
///     theme: Theme,
/// }
///
/// // In the template: <body bails:id="page"> … <select bails:id="theme"></select> … </body>
/// let page = Container::empty().theme(|settings: &Settings| settings.theme.clone());
/// let theme = ThemeChoice::new(lens!(Settings => theme), "page");
/// # let _ = (page, theme);
/// ```
pub struct ThemeChoice;

impl ThemeChoice {
    /// A drop-down of [every theme](Theme::all) on the place `lens` points at, which renders the component at `target`,
    /// the one under the theme, again when the user chooses one.
    #[allow(clippy::new_ret_no_self)]
    pub fn new<S, L>(lens: L, target: impl Into<Cow<'static, str>>) -> impl Component<S>
    where
        S: Send + 'static,
        L: Lens<S, Target = Theme> + 'static,
    {
        Self::of(lens, Theme::all(), target)
    }

    /// A drop-down of `themes` on the place `lens` points at, which renders the component at `target` again when the
    /// user chooses one: Advanced Widgets' themes and an application's own, for one.
    pub fn of<S, L>(lens: L, themes: Vec<Theme>, target: impl Into<Cow<'static, str>>) -> impl Component<S>
    where
        S: Send + 'static,
        L: Lens<S, Target = Theme> + 'static,
    {
        let target = target.into();
        Dropdown::new(lens, move |_: &S| themes.clone())
            .renderer(ThemeLabels)
            .required()
            .on_update("change", move |_: &mut S, cx| cx.add(target.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_has_its_class_in_the_style_sheets() {
        let themes = std::str::from_utf8(assets::THEMES_CSS.bytes()).unwrap();
        let looks = std::str::from_utf8(assets::LOOK_CSS.bytes()).unwrap();

        assert_eq!(Theme::all().len(), 13);
        for theme in Theme::all() {
            let class = format!(".{}", theme.class());
            assert!(
                themes.contains(&class) || looks.contains(&class),
                "{class} is in no style sheet"
            );
            assert_eq!(Theme::named(theme.name()), Some(theme.clone()));
            let scheme = match theme.is_dark() {
                Some(true) => "dark",
                Some(false) => "light",
                None => "light dark",
            };
            assert!(
                looks.contains(&format!(":root:has(>body{class}){{color-scheme:{scheme}}}")),
                "the canvas under {class}: {looks}"
            );
        }
        assert!(looks.contains(
            ":where(.antilia-theme){background-color:var(--antilia-theme-page);color:var(--antilia-theme-text)}"
        ));
        assert!(looks.contains("prefers-color-scheme:dark") || looks.contains("prefers-color-scheme: dark"));
    }

    #[test]
    fn the_constants_are_the_themes_of_their_names() {
        let named = [
            (Theme::DEFAULT, "default", Some(false)),
            (Theme::BLUE, "blue", Some(false)),
            (Theme::RED, "red", Some(false)),
            (Theme::GREY, "grey", Some(false)),
            (Theme::GREEN, "green", Some(false)),
            (Theme::NAVY, "navy", Some(false)),
            (Theme::LIGHT_BLUE, "light-blue", Some(false)),
            (Theme::MAGENTA, "magenta", Some(false)),
            (Theme::ROSE, "rose", Some(false)),
            (Theme::DARK, "dark", Some(true)),
            (Theme::BOOTSTRAP, "bootstrap", Some(false)),
            (Theme::BOOTSTRAP_DARK, "bootstrap-dark", Some(true)),
            (Theme::BROWSER, "browser", None),
        ];
        for (theme, name, dark) in named {
            assert_eq!(theme.name(), name);
            assert_eq!(theme.is_dark(), dark, "{name}");
            assert_eq!(theme.classes(), format!("antilia-theme antilia-theme-{name}"));
        }
        assert_eq!(Theme::default(), Theme::BROWSER);
        assert_eq!(Theme::BOOTSTRAP.bootstrap_mode(), Some("light"));
        assert_eq!(Theme::BOOTSTRAP_DARK.bootstrap_mode(), Some("dark"));
        assert_eq!(Theme::DARK.bootstrap_mode(), None);
    }

    #[test]
    fn an_applications_own_theme_takes_no_name_or_class_of_another() {
        let teal = Theme::custom("teal", "my-theme-teal", false).unwrap();
        assert_eq!(teal.classes(), "antilia-theme my-theme-teal");
        assert_eq!(teal.is_dark(), Some(false));
        assert!(teal.is_custom());

        assert_eq!(
            Theme::custom("blue", "my-blue", false),
            Err(ThemeError::Taken("blue".into()))
        );
        assert_eq!(
            Theme::custom("browser", "my-browser", true),
            Err(ThemeError::Taken("browser".into()))
        );
        assert_eq!(
            Theme::custom("mine", "antilia-theme-dark", true),
            Err(ThemeError::Taken("antilia-theme-dark".into()))
        );
        assert_eq!(
            Theme::custom("Teal", "teal", false),
            Err(ThemeError::Name("Teal".into()))
        );
        assert_eq!(
            Theme::custom("teal", "teal\" onclick=\"x", false),
            Err(ThemeError::Class("teal\" onclick=\"x".into()))
        );
        assert_eq!(Theme::custom("teal", "", false), Err(ThemeError::Class(String::new())));
    }

    #[test]
    fn a_theme_is_kept_by_its_name_and_an_unknown_one_comes_back_as_the_browsers() {
        assert_eq!(serde_json::to_string(&Theme::NAVY).unwrap(), "\"navy\"");
        assert_eq!(serde_json::from_str::<Theme>("\"navy\"").unwrap(), Theme::NAVY);
        assert_eq!(serde_json::from_str::<Theme>("\"teal\"").unwrap(), Theme::BROWSER);

        let teal = Theme::custom("teal", "my-theme-teal", true).unwrap();
        let kept = serde_json::to_string(&teal).unwrap();
        assert_eq!(kept, r#"{"name":"teal","class":"my-theme-teal","dark":true}"#);
        assert_eq!(serde_json::from_str::<Theme>(&kept).unwrap(), teal);
        assert!(serde_json::from_str::<Theme>(r#"{"name":"x","class":"a b","dark":true}"#).is_err());
    }

    #[test]
    fn a_theme_is_kept_too_in_a_format_that_does_not_say_what_it_holds_as_the_pages_states() {
        let teal = Theme::custom("teal", "my-theme-teal", true).unwrap();
        for theme in Theme::all().into_iter().chain([teal]) {
            let kept = postcard::to_allocvec(&theme).unwrap();
            assert_eq!(postcard::from_bytes::<Theme>(&kept).unwrap(), theme);
        }
        let gone = postcard::to_allocvec(&("teal", None::<(String, bool)>)).unwrap();
        assert_eq!(postcard::from_bytes::<Theme>(&gone).unwrap(), Theme::BROWSER);
        let refused = postcard::to_allocvec(&("x", Some(("a b", true)))).unwrap();
        assert!(postcard::from_bytes::<Theme>(&refused).is_err());
    }
}
