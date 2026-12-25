//! The looks of the widgets, as in Advanced Widgets (#223): the classes their parts take, the widgets' own or those of
//! a framework of CSS.
//!
//! A [`Look`] is [`Look::ANTILIA`], the widgets' own style sheets and the default; [`Look::BOOTSTRAP`], the classes of
//! Bootstrap 5.3; [`Look::DAISYUI`], those of daisyUI 5; an application's own ([`Look::custom`]); or one made of them,
//! an [aspect](Aspect) from each ([`Look::with`]). The look changes the classes, not the behavior, and works
//! with every [`Theme`], which gives the colors. A page puts it on an element with [`LookExt::look`](crate::LookExt::look), as the class
//! `antilia-look-<name>` of each look it is made of and the attribute `data-antilia-look`, by which the widgets'
//! scripts draw their parts in it; the parts the server writes take its classes from [`Look::classes`]. The page
//! brings the framework's own style sheet: this crate serves only the sheets that bridge it to the widgets
//! ([`Look::styles`]).
//!
//! # Where a widget's look comes from
//!
//! The parts of a widget the server writes take, in this order (#301):
//!
//! 1. the look of the widget's own `look` builder, such as [`Notifications::look`](crate::Notifications::look);
//! 2. the look of the nearest component around it that puts one on its element, with
//!    [`LookExt::look`](crate::LookExt::look): it gives it to the components inside it ([`Component::provide`]), and
//!    so does a widget with a look of its own, to the widgets inside it;
//! 3. the application's, [`WidgetsExt::default_look`](crate::WidgetsExt::default_look), from the request: the look a
//!    visitor chose, kept in a cookie;
//! 4. [`Look::ANTILIA`].
//!
//! The style sheets that bridge a look to the widgets ([`Look::styles`]) come with it: a widget with a look of its own
//! asks for those of that look (#317), as [`LookExt::look`](crate::LookExt::look) does for those of the look it puts
//! on its element. Those of the application's look are the application's to bring. The rules in them are under the
//! class `antilia-look-<name>`, which both write on their element with [`LOOK_ATTRIBUTE`] (#1502): they draw the parts
//! inside it. A [`Wizard`](crate::Wizard) in a dialog, which has no element of its own, writes them on its form.
//!
//! [`Look::around`] gives the last three, for a component of the application's own. They hold in an Ajax update of
//! the widget alone as in its page, so a component in a look that changed renders again with everything inside it in
//! the new one (#104). The widgets the browser draws read their look from the element around them
//! ([`LOOK_ATTRIBUTE`]): an application with a look of its own writes it on the page's `<html>` too, as the examples'
//! site bar does, for them to be in it as well.

use std::fmt;
use std::sync::Arc;

use bails::asset::Asset;
use bails::components::AttributeValue;
use bails::form::{ChoiceRenderer, FormPart};
use bails::{
    Announcement, Answer, BoxFuture, Child, Component, ComponentExt, Event, EventContext, Given, Head, Lens, Markup,
    Model, Named, PageContext, Params, RenderContext, ResourceContext, Result, WithChildren,
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::dropdown::Dropdown;
use crate::{Theme, tables};

mod custom;

pub use custom::{LookBuilder, LookError};

/// The attribute that names the look of an element and of what is inside it, as [`Look::name`] writes it, which the
/// widgets' scripts read: `data-antilia-look`.
pub const LOOK_ATTRIBUTE: &str = tables::LOOK_ATTRIBUTE;

/// The prefix of the class of each look an element is in: `antilia-look-<name>`.
pub const LOOK_CLASS_PREFIX: &str = "antilia-look-";

/// The buttons of the frameworks' looks, `look_buttons.css`, this crate's own.
pub(crate) static BUTTONS_CSS: Asset = Asset::new(
    "widgets/look-buttons.css",
    "text/css; charset=utf-8",
    include_bytes!("look_buttons.css"),
);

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
/// aspects, an application's own ([`Look::custom`]) among them: anything else comes back as [`Look::ANTILIA`].
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Look {
    /// The look the parts take their classes from, by its place in [`tables::LOOKS`], the application's own after them.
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

    /// A look of the application's own, named `name`, for another framework of CSS: the classes each part takes beside
    /// Antilia's, registered once as the application starts. The name is made of lowercase ASCII letters, digits and
    /// `-`; the text `antilia-look-<name>` labels it in a [`LookChoice`].
    ///
    /// ```
    /// use antilia_widgets::{Look, Part};
    ///
    /// let bulma = Look::custom("bulma")
    ///     .part(Part::BUTTON, "button")
    ///     .part(Part::BUTTON_PRIMARY, "is-primary")
    ///     .text_field("input")
    ///     .mode_attribute("data-theme")
    ///     .register()?;
    /// assert_eq!(bulma.added_classes(&[Part::BUTTON, Part::BUTTON_PRIMARY]), "button is-primary");
    /// assert_eq!(Look::named("bulma"), bulma);
    /// # Ok::<(), antilia_widgets::look::LookError>(())
    /// ```
    pub fn custom(name: &str) -> LookBuilder {
        LookBuilder::new(name)
    }

    /// The application's own look in the place `index` of those registered.
    fn registered(index: usize) -> Look {
        Look {
            base: (tables::LOOKS.len() + index) as u8,
            aspects: [None; 4],
        }
    }

    /// What the application's own look in the place `base` is made of; none for one of [`tables::LOOKS`].
    fn definition(base: u8) -> Option<&'static custom::Definition> {
        custom::registered(usize::from(base).checked_sub(tables::LOOKS.len())?)
    }

    fn base_name(base: u8) -> &'static str {
        match Look::definition(base) {
            Some(own) => &own.name,
            None => tables::LOOKS[usize::from(base)].0,
        }
    }

    fn base_classes(base: u8, part: Part) -> &'static str {
        match Look::definition(base) {
            Some(own) => &own.classes[usize::from(part.0)],
            None => tables::LOOKS[usize::from(base)].2[usize::from(part.0)],
        }
    }

    /// The classes an application's own look gives a text field, a text area and a check box; none for the others.
    pub(crate) fn own_fields(&self) -> Option<&'static [String; 3]> {
        Look::definition(self.of(Aspect::Base).base).map(|own| &own.fields)
    }

    /// The attributes the application's own looks it is made of write on an element under `theme`, each with `light`
    /// or `dark` ([`LookBuilder::mode_attribute`]); none under [`Theme::BROWSER`] or without a theme. Bootstrap's is
    /// [`bootstrap_mode`](crate::style::bootstrap_mode).
    pub fn modes(&self, theme: Option<&Theme>) -> Vec<(&'static str, &'static str)> {
        let Some(dark) = theme.and_then(Theme::is_dark) else {
            return Vec::new();
        };
        self.looks()
            .iter()
            .filter_map(|look| Look::definition(look.base)?.mode_attribute)
            .map(|attribute| (attribute, if dark { "dark" } else { "light" }))
            .collect()
    }

    /// The looks a [`LookChoice`] offers by default: Advanced Widgets' three, in their order, without the
    /// application's own.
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
            .or_else(|| custom::position(name).map(Look::registered))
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
        let mut name = Look::base_name(self.base).to_owned();
        for aspect in Aspect::ALL {
            if let Some(other) = self.aspects[aspect as usize] {
                name.push(' ');
                name.push_str(aspect.name());
                name.push(':');
                name.push_str(Look::base_name(other));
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

    /// The look the parts of `aspect` take, one that is not made of others.
    pub(crate) fn of(&self, aspect: Aspect) -> Look {
        Look {
            base: self.aspects[aspect as usize].unwrap_or(self.base),
            aspects: [None; 4],
        }
    }

    /// The classes of the element in the look: `antilia-look-<name>` of each look it is made of.
    pub fn element_classes(&self) -> String {
        self.looks()
            .iter()
            .map(|look| format!("{LOOK_CLASS_PREFIX}{}", Look::base_name(look.base)))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The classes of an element that is the parts `parts`: those of [`Look::ANTILIA`], then the look's, each once.
    /// Under [`Look::ANTILIA`], `Look::ANTILIA.classes(&[Part::BUTTON, Part::BUTTON_PRIMARY])` is
    /// `ant-button ant-button--primary`; under [`Look::BOOTSTRAP`], `ant-button btn ant-button--primary btn-primary`,
    /// part by part, as the widgets' scripts give them.
    pub fn classes(&self, parts: &[Part]) -> String {
        let mut classes: Vec<&'static str> = Vec::new();
        for part in parts {
            let look = self.of(part.aspect()).base;
            for class in [
                Look::base_classes(Look::ANTILIA.base, *part),
                Look::base_classes(look, *part),
            ]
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
    /// `look-daisyui.css`, those of an application's own ([`LookBuilder::style`]), then that of the first two's buttons;
    /// none for [`Look::ANTILIA`]. The page brings the frameworks' own.
    pub fn styles(&self) -> Vec<&'static Asset> {
        let mut styles = Vec::new();
        let mut buttons = false;
        for look in self.looks() {
            if let Some(own) = Look::definition(look.base) {
                styles.extend(own.styles.iter().copied());
            } else if let Some(bridge) = tables::LOOKS[usize::from(look.base)].1 {
                styles.push(bridge);
                buttons = true;
            }
        }
        if buttons {
            styles.push(&BUTTONS_CSS);
        }
        styles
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
    fn into_attribute(self, _cx: &RenderContext<'_>) -> bails::Result<Option<String>> {
        Ok(Some(self.element_classes()))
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

impl Look {
    /// The look of the parts the component being rendered writes, when it has none of its own (#301): the one the
    /// nearest component around it gives, with [`LookExt::look`](crate::LookExt::look) or a `look` builder of a
    /// widget, else the application's ([`WidgetsExt::default_look`](crate::WidgetsExt::default_look)), else
    /// [`Look::ANTILIA`]. See [where a widget's look comes from](self#where-a-widgets-look-comes-from).
    pub fn around(cx: &RenderContext<'_>) -> Look {
        if let Some(look) = cx.given::<Look>() {
            return *look;
        }
        cx.page_context()
            .and_then(|page| page.extension::<ApplicationLook>().map(|look| (look.0)(page)))
            .unwrap_or(Look::ANTILIA)
    }
}

/// The application's look, which [`WidgetsExt::default_look`](crate::WidgetsExt::default_look) puts into every
/// request's extensions.
#[derive(Clone)]
pub(crate) struct ApplicationLook(pub(crate) Arc<dyn Fn(&PageContext<'_>) -> Look + Send + Sync>);

/// The look of the parts a widget's server side writes, as its `look` builder sets it: the one a model gives from
/// the page's state, else [the look around it](Look::around). The widgets drawn in the browser read theirs from the
/// element around them ([`LOOK_ATTRIBUTE`]).
pub(crate) struct WidgetLook<S>(Option<Box<dyn Model<S, Value = Look>>>);

impl<S> WidgetLook<S> {
    /// The look `look` gives.
    pub(crate) fn of(look: impl Model<S, Value = Look> + 'static) -> Self {
        WidgetLook(Some(Box::new(look)))
    }

    /// The look of the widget in `state`, rendered at `cx`.
    pub(crate) fn get(&self, state: &S, cx: &RenderContext<'_>) -> Look {
        match &self.0 {
            Some(look) => look.get(state),
            None => Look::around(cx),
        }
    }

    /// Gives the widgets inside the widget its own look, when it has one, in its
    /// [`Component::provide`](bails::Component::provide).
    pub(crate) fn provide(&self, state: &S, given: &mut Given<'_>) {
        if let Some(look) = &self.0 {
            given.give(look.get(state));
        }
    }

    /// Writes on the widget's element its own look, when it has one, before the element is opened: the classes the
    /// rules of the look's style sheets are under ([`Look::element_classes`]) and [`LOOK_ATTRIBUTE`], as
    /// [`LookExt::look`](crate::LookExt::look) does (#1502). A look around the widget is on the element that gives it.
    pub(crate) fn mark(&self, state: &S, cx: &mut RenderContext<'_>) {
        if let Some(look) = &self.0 {
            let look = look.get(state);
            cx.append_attribute("class", &look.element_classes(), " ");
            cx.set_attribute(LOOK_ATTRIBUTE, &look.name());
        }
    }

    /// Asks `head` for the style sheets of the widget's own look, when it has one, in its
    /// [`Component::head`](bails::Component::head), before the widget's own: the themes' and the look's
    /// ([`Look::styles`]), in the order [`LookExt::look`](crate::LookExt::look) asks for them. Those of a look around
    /// the widget are asked for by the component that gives it, and those of the application's by the application.
    pub(crate) fn head(&self, state: &S, head: &mut Head<'_>) {
        if let Some(look) = &self.0 {
            for style in Theme::styles().into_iter().chain(look.get(state).styles()) {
                head.style(style.url());
            }
        }
    }
}

impl<S> Default for WidgetLook<S> {
    fn default() -> Self {
        WidgetLook(None)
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

/// `inner`, whose element gets the classes [the look around it](Look::around) gives the parts `parts` beyond
/// Antilia's, which its HTML has: a part of a widget, inside it, which gives its own look to it.
pub(crate) fn dressed<C>(inner: C, parts: &'static [Part]) -> Dressed<C> {
    Dressed { inner, parts }
}

/// A component whose element is a part of a widget: see [`dressed`].
pub(crate) struct Dressed<C> {
    inner: C,
    parts: &'static [Part],
}

impl<C: WithChildren> WithChildren for Dressed<C> {
    type Children = C::Children;
}

impl<S, C: Component<S>> Component<S> for Dressed<C> {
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
        add_classes(cx, &Look::around(cx), self.parts);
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

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.inner.head(state, head)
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

    fn provide(&self, state: &S, given: &mut Given<'_>) {
        self.inner.provide(state, given);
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
    pub fn new<S, L>(lens: L, target: impl Named) -> Box<dyn Component<S>>
    where
        S: Send + 'static,
        L: Lens<S, Target = Look> + 'static,
    {
        Box::new(Self::updating(
            lens,
            Look::all(),
            crate::shared::adding(target.address()),
        ))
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

    struct Urls;

    impl bails::EventUrls for Urls {
        fn event_url(&self, path: &bails::ComponentPath, event: &str) -> String {
            format!("?e={path}.{event}")
        }
    }

    #[test]
    fn a_widgets_look_is_the_one_around_it_until_a_model_gives_one() {
        struct Settings {
            look: Look,
        }
        let settings = Settings { look: Look::BOOTSTRAP };
        let cx = RenderContext::new(bails::ComponentPath::root(), bails::Mode::Production, &Urls);
        assert_eq!(
            WidgetLook::<Settings>::default().get(&settings, &cx),
            Look::ANTILIA,
            "outside an application, with nothing around it"
        );
        assert_eq!(Look::around(&cx), Look::ANTILIA);
        let chosen = WidgetLook::of(|settings: &Settings| settings.look);
        assert_eq!(chosen.get(&settings, &cx), Look::BOOTSTRAP);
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
        assert_eq!(
            urls(Look::BOOTSTRAP),
            [assets::LOOK_BOOTSTRAP_CSS.url(), BUTTONS_CSS.url()]
        );
        assert_eq!(urls(Look::DAISYUI), [assets::LOOK_DAISYUI_CSS.url(), BUTTONS_CSS.url()]);
        assert_eq!(
            urls(Look::DAISYUI.with(Aspect::Color, Look::BOOTSTRAP)),
            [
                assets::LOOK_DAISYUI_CSS.url(),
                assets::LOOK_BOOTSTRAP_CSS.url(),
                BUTTONS_CSS.url()
            ]
        );
    }
}
