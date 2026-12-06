//! The looks of the widgets, as in Advanced Widgets (#223): the classes their parts take, the widgets' own or those of
//! a framework of CSS.
//!
//! A [`Look`] is [`Look::ANTILIA`], the widgets' own style sheets and the default; [`Look::BOOTSTRAP`], the classes of
//! Bootstrap 5.3; [`Look::DAISYUI`], those of daisyUI 5; or one made of them, an [aspect](Aspect) from each
//! ([`Look::with`]). The look changes the classes, not the behavior, and works with every [`Theme`](crate::Theme),
//! which gives the colors. A page puts it on an element with [`LookExt::look`](crate::LookExt::look), as the class
//! `antilia-look-<name>` of each look it is made of and the attribute `data-antilia-look`, by which the widgets'
//! scripts draw their parts in it; the parts the server writes take its classes from [`Look::classes`]. The page
//! brings the framework's own style sheet: this crate serves only the sheets that bridge it to the widgets
//! ([`Look::styles`]).

use std::fmt;
use std::sync::Arc;

use bails::asset::Asset;
use bails::components::AttributeValue;
use bails::form::ChoiceRenderer;
use bails::{Component, ComponentExt, EventContext, Lens, Model, RenderContext};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::dropdown::Dropdown;
use crate::tables;

/// The attribute that names the look of an element and of what is inside it, as [`Look::name`] writes it, which the
/// widgets' scripts read: `data-antilia-look`.
pub const LOOK_ATTRIBUTE: &str = tables::LOOK_ATTRIBUTE;

/// The prefix of the class of each look an element is in: `antilia-look-<name>`.
pub const LOOK_CLASS_PREFIX: &str = "antilia-look-";

/// A part of a widget, as a button, a primary button, or a table's header, which a [`Look`] gives its classes: the
/// parts of Advanced Widgets' `LookPart`, as constants of this type, `Part::BUTTON_PRIMARY` for `button-primary`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Part(pub(crate) u16);

impl Part {
    /// The part named `name`, as Advanced Widgets names it: `button-primary`.
    pub fn named(name: &str) -> Option<Part> {
        tables::PARTS
            .iter()
            .position(|(part, _)| *part == name)
            .map(|index| Part(index as u16))
    }

    /// The part's name: `button-primary`.
    pub fn name(self) -> &'static str {
        tables::PARTS[usize::from(self.0)].0
    }

    /// The aspect the part belongs to: a look made of others takes the part's classes from the look of this aspect.
    pub fn aspect(self) -> Aspect {
        Aspect::ALL[usize::from(tables::PARTS[usize::from(self.0)].1)]
    }
}

impl fmt::Debug for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Part({})", self.name())
    }
}

/// An aspect of the parts, by which a look made of others takes each part from one of them: the parts' structure,
/// their colors, their sizes or their states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Aspect {
    /// What a part is: a button, a dialog's header, a table's cell.
    Base,
    /// A part's colors: a primary button, a dangerous one.
    Color,
    /// A part's size: a small button, a large dialog.
    Size,
    /// A part's state: a sorted header, a selected row.
    State,
}

impl Aspect {
    /// The aspects, in Advanced Widgets' order, which a look's [name](Look::name) follows.
    pub const ALL: [Aspect; 4] = [Aspect::Base, Aspect::Color, Aspect::Size, Aspect::State];

    /// The aspect's name: `base`, `color`, `size` or `state`.
    pub fn name(self) -> &'static str {
        tables::ASPECTS[self as usize]
    }

    fn named(name: &str) -> Option<Aspect> {
        Aspect::ALL.into_iter().find(|aspect| aspect.name() == name)
    }
}

/// The look of the widgets inside an element: the classes their parts take.
///
/// Each part takes the classes of [`Look::ANTILIA`], which the widgets' own style sheets dress, and those of the look
/// ([`classes`](Self::classes)), as Advanced Widgets' `look.ts` gives them. A look made of others takes each part from
/// the look of its [aspect](Part::aspect): `Look::BOOTSTRAP.with(Aspect::Color, Look::ANTILIA)` gives the parts
/// Bootstrap's classes but Antilia's colors.
///
/// A look is kept by its [name](Self::name), and [read back](Self::named) only from the names of the looks and the
/// aspects: anything else comes back as [`Look::ANTILIA`].
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Look {
    /// The look the parts take their classes from, by its place in [`tables::LOOKS`].
    base: u8,
    /// For each aspect, the look of its parts, where it is not `base`.
    aspects: [Option<u8>; 4],
}

/// The look of the name `name`, by its place in [`tables::LOOKS`]; a look the table lacks fails the build.
const fn simple(name: &str) -> Look {
    let mut index = 0;
    while index < tables::LOOKS.len() {
        if same(tables::LOOKS[index].0, name) {
            return Look {
                base: index as u8,
                aspects: [None; 4],
            };
        }
        index += 1;
    }
    panic!("a look that Advanced Widgets' table lacks");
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

impl Look {
    /// The widgets' own style sheets: the default.
    pub const ANTILIA: Look = simple("antilia");
    /// Bootstrap 5.3: its classes, such as `btn btn-primary btn-sm` or `modal-header`. The page brings Bootstrap's
    /// style sheet, any build of it from 5.3 on, such as a theme of Bootswatch; never its script.
    pub const BOOTSTRAP: Look = simple("bootstrap");
    /// daisyUI 5, the components of Tailwind CSS: its classes, such as `btn btn-primary btn-sm`, `modal-box` or
    /// `select`. The page brings daisyUI's style sheet, its prebuilt `daisyui.css` for one, which needs no build of
    /// Tailwind; never a script.
    pub const DAISYUI: Look = simple("daisyui");

    /// The looks a [`LookChoice`] offers by default: Advanced Widgets' three, in their order.
    pub fn all() -> Vec<Look> {
        (0..tables::LOOKS.len())
            .map(|index| Look {
                base: index as u8,
                aspects: [None; 4],
            })
            .collect()
    }

    /// The look named `name`, as [`Look::name`] writes it and the widgets' scripts read it: the name of a look, then
    /// `<aspect>:<look>` for each aspect taken from another. An unknown first name gives [`Look::ANTILIA`]; a word
    /// that is not an aspect and a look is left out, and of two for one aspect, the last one counts.
    pub fn named(name: &str) -> Look {
        let mut words = name.split_whitespace();
        let base = words.next().and_then(Look::simple_named).unwrap_or(Look::ANTILIA);
        let mut look = base;
        for word in words {
            if let Some((aspect, other)) = word.split_once(':')
                && let (Some(aspect), Some(other)) = (Aspect::named(aspect), Look::simple_named(other))
            {
                look = look.with(aspect, other);
            }
        }
        look
    }

    fn simple_named(name: &str) -> Option<Look> {
        Look::all()
            .into_iter()
            .find(|look| tables::LOOKS[usize::from(look.base)].0 == name)
    }

    /// The look with the parts of `aspect` taken from `other`, from the look `other` takes them from where it is made
    /// of others too.
    pub fn with(mut self, aspect: Aspect, other: Look) -> Look {
        let from = other.aspects[aspect as usize].unwrap_or(other.base);
        self.aspects[aspect as usize] = (from != self.base).then_some(from);
        self
    }

    /// The look's name, the value of [`LOOK_ATTRIBUTE`]: `bootstrap`, or `bootstrap color:antilia` for one made of
    /// others, the aspects in [their order](Aspect::ALL).
    pub fn name(&self) -> String {
        let mut name = tables::LOOKS[usize::from(self.base)].0.to_owned();
        for aspect in Aspect::ALL {
            if let Some(other) = self.aspects[aspect as usize] {
                name.push(' ');
                name.push_str(aspect.name());
                name.push(':');
                name.push_str(tables::LOOKS[usize::from(other)].0);
            }
        }
        name
    }

    /// Whether the look is made of others.
    pub fn is_compound(&self) -> bool {
        self.aspects.iter().any(Option::is_some)
    }

    /// The looks it is made of, each once: itself for one that is not made of others.
    pub fn looks(&self) -> Vec<Look> {
        let mut looks = vec![self.base];
        for other in self.aspects.into_iter().flatten() {
            if !looks.contains(&other) {
                looks.push(other);
            }
        }
        looks
            .into_iter()
            .map(|base| Look {
                base,
                aspects: [None; 4],
            })
            .collect()
    }

    /// Whether `look`, one that is not made of others, is one of those it is made of.
    pub fn uses(&self, look: Look) -> bool {
        self.looks().contains(&look)
    }

    /// The classes of the element in the look: `antilia-look-<name>` of each look it is made of.
    pub fn element_classes(&self) -> String {
        self.looks()
            .iter()
            .map(|look| format!("{LOOK_CLASS_PREFIX}{}", tables::LOOKS[usize::from(look.base)].0))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The classes of an element that is the parts `parts`: those of [`Look::ANTILIA`], then the look's, each once.
    /// Under [`Look::ANTILIA`], `Look::ANTILIA.classes(&[Part::BUTTON, Part::BUTTON_PRIMARY])` is
    /// `ant-button ant-button--primary`; under [`Look::BOOTSTRAP`], `ant-button btn ant-button--primary btn-primary`,
    /// part by part, as the widgets' scripts give them.
    pub fn classes(&self, parts: &[Part]) -> String {
        let antilia = usize::from(Look::ANTILIA.base);
        let mut classes: Vec<&'static str> = Vec::new();
        for part in parts {
            let index = usize::from(part.0);
            let look = usize::from(self.aspects[part.aspect() as usize].unwrap_or(self.base));
            for class in [tables::LOOKS[antilia].2[index], tables::LOOKS[look].2[index]]
                .into_iter()
                .flat_map(str::split_whitespace)
            {
                if !classes.contains(&class) {
                    classes.push(class);
                }
            }
        }
        classes.join(" ")
    }

    /// The classes the look gives the parts `parts` beyond those of [`Look::ANTILIA`], for an element whose HTML
    /// already has Antilia's: none under [`Look::ANTILIA`], so its HTML stays as it is; `btn btn-primary` for
    /// `&[Part::BUTTON, Part::BUTTON_PRIMARY]` under [`Look::BOOTSTRAP`].
    pub fn added_classes(&self, parts: &[Part]) -> String {
        let antilia = Look::ANTILIA.classes(parts);
        let antilia: Vec<&str> = antilia.split_whitespace().collect();
        self.classes(parts)
            .split_whitespace()
            .filter(|class| !antilia.contains(class))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The style sheets that bridge the frameworks of the looks it is made of to the widgets: `look-bootstrap.css`,
    /// `look-daisyui.css`; none for [`Look::ANTILIA`]. The page brings the frameworks' own.
    pub fn styles(&self) -> Vec<&'static Asset> {
        self.looks()
            .iter()
            .filter_map(|look| tables::LOOKS[usize::from(look.base)].1)
            .collect()
    }

    /// The text that labels a look that is not made of others in a [`LookChoice`]: `antilia-look-<name>`.
    pub fn label_key(&self) -> String {
        format!("{LOOK_CLASS_PREFIX}{}", self.name())
    }
}

impl Default for Look {
    /// [`Look::ANTILIA`].
    fn default() -> Self {
        Look::ANTILIA
    }
}

impl fmt::Debug for Look {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Look({})", self.name())
    }
}

impl AttributeValue for Look {
    fn into_attribute(self) -> Option<String> {
        Some(self.element_classes())
    }
}

/// A look is kept by its [name](Look::name), in a page's state, a session or a cookie.
impl Serialize for Look {
    fn serialize<Z: Serializer>(&self, serializer: Z) -> std::result::Result<Z::Ok, Z::Error> {
        serializer.serialize_str(&self.name())
    }
}

/// A look is read back with [`Look::named`]: a name it does not know comes back as [`Look::ANTILIA`].
impl<'de> Deserialize<'de> for Look {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        Ok(Look::named(&String::deserialize(deserializer)?))
    }
}

/// The look of the parts a widget's server side writes, as its `look` builder sets it: the one a model gives from
/// the page's state, [`Look::ANTILIA`] without one. The widgets drawn in the browser read theirs from the element
/// around them ([`LOOK_ATTRIBUTE`]).
pub(crate) struct WidgetLook<S>(Option<Box<dyn Model<S, Value = Look>>>);

impl<S> WidgetLook<S> {
    /// The look `look` gives.
    pub(crate) fn of(look: impl Model<S, Value = Look> + 'static) -> Self {
        WidgetLook(Some(Box::new(look)))
    }

    /// The look of the widget in `state`.
    pub(crate) fn get(&self, state: &S) -> Look {
        self.0.as_ref().map_or(Look::ANTILIA, |look| look.get(state))
    }
}

impl<S> Default for WidgetLook<S> {
    fn default() -> Self {
        WidgetLook(None)
    }
}

impl<S: 'static> WidgetLook<S> {
    /// A model of the look this one gives, for a part of the widget that takes a model of its own.
    pub(crate) fn model(self: &Arc<Self>) -> impl Fn(&S) -> Look + Send + Sync + 'static {
        let look = Arc::clone(self);
        move |state: &S| look.get(state)
    }

    /// A model of the classes this look gives the parts `parts` beyond Antilia's, for the attribute `class` of an
    /// element whose HTML has Antilia's: `None` under [`Look::ANTILIA`], which adds nothing.
    pub(crate) fn added(
        self: &Arc<Self>,
        parts: &'static [Part],
    ) -> impl Fn(&S) -> Option<String> + Send + Sync + 'static {
        let look = Arc::clone(self);
        move |state: &S| Some(look.get(state).added_classes(parts)).filter(|added| !added.is_empty())
    }
}

/// Adds to the element being rendered the classes `look` gives the parts `parts` beyond Antilia's, which its HTML
/// has: none under [`Look::ANTILIA`], so the element is written as before.
pub(crate) fn add_classes(cx: &mut RenderContext<'_>, look: &Look, parts: &[Part]) {
    let added = look.added_classes(parts);
    if !added.is_empty() {
        cx.append_attribute("class", &added, " ");
    }
}

/// The labels of the looks, from the widgets' texts: `antilia-look-<name>`, or the name for a look whose text the
/// application has not, as one made of others.
#[derive(Clone, Copy, Debug, Default)]
pub struct LookLabels;

impl ChoiceRenderer<Look> for LookLabels {
    fn value(&self, look: &Look) -> String {
        look.name()
    }

    fn label(&self, look: &Look, cx: &RenderContext<'_>) -> String {
        cx.text(&look.label_key()).unwrap_or_else(|_| look.name())
    }
}

/// The user's choice of a look, as Advanced Widgets' `LookChoice`: a [`Dropdown`] of looks, which writes the one chosen
/// to the page's state by Ajax, as soon as the user chooses it, and renders again the component that puts it on its
/// element.
///
/// ```
/// use antilia_widgets::{Look, LookChoice, LookExt};
/// use bails::{Container, lens};
///
/// struct Settings {
///     look: Look,
/// }
///
/// // In the template: <body bails:id="page"> … <select bails:id="look"></select> … </body>
/// let page = Container::empty().look(|settings: &Settings| settings.look);
/// let look = LookChoice::new(lens!(Settings => look), "page");
/// # let _ = (page, look);
/// ```
pub struct LookChoice;

impl LookChoice {
    /// A drop-down of [Advanced Widgets' looks](Look::all) on the place `lens` points at, which renders the component
    /// at `target`, the one in the look, again when the user chooses one.
    #[allow(clippy::new_ret_no_self)]
    pub fn new<S, L>(lens: L, target: impl Into<std::borrow::Cow<'static, str>>) -> impl Component<S>
    where
        S: Send + 'static,
        L: Lens<S, Target = Look> + 'static,
    {
        let target = target.into();
        Self::updating(lens, Look::all(), move |_: &mut S, cx: &mut EventContext<'_>| {
            cx.add(target.clone())
        })
    }

    /// A drop-down of `looks` on the place `lens` points at, which calls `update` once the user chose one, with the
    /// look written: to render again the component in the look, or the whole page when the look needs style sheets
    /// the page has not.
    pub fn updating<S, L>(
        lens: L,
        looks: Vec<Look>,
        update: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    ) -> impl Component<S>
    where
        S: Send + 'static,
        L: Lens<S, Target = Look> + 'static,
    {
        Dropdown::new(lens, move |_: &S| looks.clone())
            .renderer(LookLabels)
            .required()
            .on_update("change", update)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets;

    #[test]
    fn the_aspects_are_those_of_the_table_in_its_order() {
        assert_eq!(
            Aspect::ALL.map(Aspect::name),
            tables::ASPECTS,
            "Aspect follows looks.json"
        );
    }

    #[test]
    fn the_constants_are_the_looks_of_their_names() {
        assert_eq!(Look::ANTILIA.name(), "antilia");
        assert_eq!(Look::BOOTSTRAP.name(), "bootstrap");
        assert_eq!(Look::DAISYUI.name(), "daisyui");
        assert_eq!(Look::all(), [Look::ANTILIA, Look::BOOTSTRAP, Look::DAISYUI]);
        assert_eq!(Look::default(), Look::ANTILIA);
        assert_eq!(Part::named("button-primary"), Some(Part::BUTTON_PRIMARY));
        assert_eq!(Part::BUTTON_PRIMARY.name(), "button-primary");
        assert_eq!(Part::BUTTON_PRIMARY.aspect(), Aspect::Color);
        assert_eq!(Part::TABLE_HEADER_ASCENDING.aspect(), Aspect::State);
        assert_eq!(Part::named("no-such-part"), None);
    }

    #[test]
    fn a_part_takes_the_classes_of_antilia_and_of_the_look() {
        let button = [Part::BUTTON, Part::BUTTON_PRIMARY];
        assert_eq!(Look::ANTILIA.classes(&button), "ant-button ant-button--primary");
        assert_eq!(
            Look::BOOTSTRAP.classes(&button),
            "ant-button btn ant-button--primary btn-primary"
        );
        assert_eq!(Look::DAISYUI.classes(&[Part::BUTTON]), "ant-button btn");
        assert_eq!(Look::ANTILIA.classes(&[]), "");
    }

    #[test]
    fn the_added_classes_are_the_looks_beyond_antilias() {
        let button = [Part::BUTTON, Part::BUTTON_PRIMARY];
        assert_eq!(Look::ANTILIA.added_classes(&button), "");
        assert_eq!(Look::BOOTSTRAP.added_classes(&button), "btn btn-primary");
        assert_eq!(
            Look::DAISYUI.added_classes(&[Part::BUTTON, Part::BUTTON_DANGER]),
            "btn btn-error"
        );
        let mixed = Look::BOOTSTRAP.with(Aspect::Color, Look::ANTILIA);
        assert_eq!(mixed.added_classes(&button), "btn");
    }

    #[test]
    fn a_widgets_look_is_antilia_until_a_model_gives_one() {
        struct Settings {
            look: Look,
        }
        let settings = Settings { look: Look::BOOTSTRAP };
        assert_eq!(WidgetLook::<Settings>::default().get(&settings), Look::ANTILIA);
        let chosen = WidgetLook::of(|settings: &Settings| settings.look);
        assert_eq!(chosen.get(&settings), Look::BOOTSTRAP);
    }

    #[test]
    fn a_look_made_of_others_takes_each_aspect_from_its_own() {
        let mixed = Look::BOOTSTRAP.with(Aspect::Color, Look::ANTILIA);
        assert_eq!(mixed.name(), "bootstrap color:antilia");
        assert!(mixed.is_compound());
        assert_eq!(
            mixed.classes(&[Part::BUTTON, Part::BUTTON_PRIMARY]),
            "ant-button btn ant-button--primary"
        );
        assert_eq!(mixed.looks(), [Look::BOOTSTRAP, Look::ANTILIA]);
        assert_eq!(mixed.element_classes(), "antilia-look-bootstrap antilia-look-antilia");
        assert!(mixed.uses(Look::BOOTSTRAP) && mixed.uses(Look::ANTILIA) && !mixed.uses(Look::DAISYUI));

        // An aspect taken from the look itself is no aspect of another.
        assert_eq!(Look::BOOTSTRAP.with(Aspect::Size, Look::BOOTSTRAP), Look::BOOTSTRAP);
        // From a look made of others, the aspect comes from the look that one takes it from.
        assert_eq!(Look::DAISYUI.with(Aspect::Color, mixed).name(), "daisyui color:antilia");
        assert_eq!(
            Look::ANTILIA
                .with(Aspect::State, Look::DAISYUI)
                .with(Aspect::Base, Look::BOOTSTRAP)
                .name(),
            "antilia base:bootstrap state:daisyui"
        );
    }

    #[test]
    fn a_name_is_read_back_from_the_names_of_the_looks_and_aspects_only() {
        for look in Look::all() {
            assert_eq!(Look::named(&look.name()), look);
        }
        let mixed = Look::BOOTSTRAP
            .with(Aspect::Color, Look::ANTILIA)
            .with(Aspect::State, Look::DAISYUI);
        assert_eq!(Look::named(&mixed.name()), mixed);
        assert_eq!(Look::named("  bootstrap   color:antilia  state:daisyui "), mixed);

        // As the widgets' scripts read it: an unknown first word gives antilia, unknown words are left out, and the
        // last word for an aspect counts.
        assert_eq!(Look::named(""), Look::ANTILIA);
        assert_eq!(Look::named("tailwind"), Look::ANTILIA);
        assert_eq!(
            Look::named("tailwind color:bootstrap").name(),
            "antilia color:bootstrap"
        );
        assert_eq!(Look::named("bootstrap colour:antilia color:x size"), Look::BOOTSTRAP);
        assert_eq!(
            Look::named("bootstrap color:daisyui color:antilia").name(),
            "bootstrap color:antilia"
        );
        assert_eq!(Look::named("bootstrap\" onclick=\"x"), Look::ANTILIA);
    }

    #[test]
    fn a_look_is_kept_by_its_name() {
        let mixed = Look::BOOTSTRAP.with(Aspect::Color, Look::ANTILIA);
        assert_eq!(serde_json::to_string(&mixed).unwrap(), "\"bootstrap color:antilia\"");
        assert_eq!(serde_json::from_str::<Look>("\"daisyui\"").unwrap(), Look::DAISYUI);
        assert_eq!(serde_json::from_str::<Look>("\"tailwind\"").unwrap(), Look::ANTILIA);
        for look in Look::all().into_iter().chain([mixed]) {
            let kept = postcard::to_allocvec(&look).unwrap();
            assert_eq!(postcard::from_bytes::<Look>(&kept).unwrap(), look);
        }
    }

    #[test]
    fn the_framework_looks_bring_their_bridges_and_antilia_none() {
        let urls = |look: Look| look.styles().iter().map(|style| style.url()).collect::<Vec<_>>();
        assert!(urls(Look::ANTILIA).is_empty());
        assert_eq!(urls(Look::BOOTSTRAP), [assets::LOOK_BOOTSTRAP_CSS.url()]);
        assert_eq!(urls(Look::DAISYUI), [assets::LOOK_DAISYUI_CSS.url()]);
        assert_eq!(
            urls(Look::DAISYUI.with(Aspect::Color, Look::BOOTSTRAP)),
            [assets::LOOK_DAISYUI_CSS.url(), assets::LOOK_BOOTSTRAP_CSS.url()]
        );
    }
}
