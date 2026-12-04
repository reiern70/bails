//! Texts and languages (#11): [Fluent](https://projectfluent.org) bundles, one per language, read at startup and
//! looked up by component path, as Wicket looks up its resources.
//!
//! The application's [`Texts`] are given to [`AppBuilder::texts`](crate::AppBuilder::texts). Each request is answered
//! in one [`Language`], and components and handlers ask for a text with
//! [`RenderContext::text`](crate::RenderContext::text) and [`EventContext::text`](crate::EventContext::text), with
//! [`Args`] when the text has placeables (`{ $count }`).
//!
//! # Where a text is looked up
//!
//! Besides the application's own bundle, each template can have a bundle of its own, named after its file:
//! `address.html` has the texts of `address`. A panel so brings its own texts, and the page, whose root is a template
//! too, can override them. A text asked for by the component at a path is looked up in the bundles of the templates
//! it sits in, from the page's down to its innermost panel, then in the application's bundle. In each template's
//! bundle, the key is tried first after the component's path from that template's component, its segments joined by
//! `-`, then alone: `form-name-required`, then `required`, for `required` at `form:name`.
//!
//! The items of a repeater, such as a [`ListView`](crate::ListView)'s rows, render into their repeater's own markup;
//! their segments, the items' keys, are left out of the path, so `rows-name-label` is the text of every row.
//!
//! The first language with the text wins: the request's, then the application's default one.

use std::borrow::Cow;
use std::fmt;

use unic_langid::LanguageIdentifier;

use crate::{ComponentPath, Markup, Result};

/// The application's texts, in every language it speaks: Fluent bundles read at startup (#11).
///
/// The default has no texts at all, so every text is missing.
#[derive(Default)]
pub struct Texts {
    _languages: Vec<()>,
}

static NONE: Texts = Texts { _languages: Vec::new() };

impl Texts {
    /// No texts: what contexts look texts up in until they are given the application's.
    pub(crate) fn none() -> &'static Texts {
        &NONE
    }

    /// The text `key` for the component at `path`, in `language`, with `args`; `scope` holds the templates the
    /// component sits in. An error of kind [`Internal`](crate::ErrorKind::Internal) when there is no such text, or
    /// it cannot be formatted with `args`.
    pub(crate) fn find(
        &self,
        language: &Language,
        scope: &Scope,
        path: &ComponentPath,
        key: &str,
        args: Option<&Args>,
    ) -> Result<String> {
        let candidates = scope.candidates(path, key);
        let _ = (language, candidates, args);
        todo!("#11: the bundles")
    }
}

impl fmt::Debug for Texts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Texts").finish_non_exhaustive()
    }
}

/// A language, as BCP 47 names it: `en`, `es-PA`, `pt-BR`. The default is `und`, no language in particular.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Language(LanguageIdentifier);

impl Language {
    /// Reads a language such as `es-PA`; `None` when it is not one.
    pub fn parse(text: &str) -> Option<Self> {
        text.parse().ok().map(Self)
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The arguments of a text, its Fluent variables: `Args::new().with("count", 3)` for `{ $count }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Args {
    args: Vec<(Cow<'static, str>, Arg)>,
}

impl Args {
    /// No arguments.
    pub fn new() -> Self {
        Self::default()
    }

    /// The arguments with `name` set to `value`.
    pub fn with(mut self, name: impl Into<Cow<'static, str>>, value: impl Into<Arg>) -> Self {
        self.set(name, value);
        self
    }

    /// Sets `name` to `value`, in place of the value it had.
    pub fn set(&mut self, name: impl Into<Cow<'static, str>>, value: impl Into<Arg>) {
        let name = name.into();
        let value = value.into();
        match self.args.iter_mut().find(|(n, _)| *n == name) {
            Some((_, old)) => *old = value,
            None => self.args.push((name, value)),
        }
    }

    /// Each argument's name and value, in the order they were first set.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Arg)> {
        self.args.iter().map(|(name, value)| (name.as_ref(), value))
    }
}

/// The value of an argument: text, or a number, by which a text chooses its plural form (`[one]`, `[other]`).
#[derive(Clone, Debug, PartialEq)]
pub struct Arg(pub(crate) ArgValue);

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ArgValue {
    Text(String),
    Number(f64),
}

impl From<&str> for Arg {
    fn from(text: &str) -> Self {
        Self(ArgValue::Text(text.to_owned()))
    }
}

impl From<String> for Arg {
    fn from(text: String) -> Self {
        Self(ArgValue::Text(text))
    }
}

impl From<&String> for Arg {
    fn from(text: &String) -> Self {
        Self(ArgValue::Text(text.clone()))
    }
}

impl From<f64> for Arg {
    fn from(number: f64) -> Self {
        Self(ArgValue::Number(number))
    }
}

macro_rules! number_args {
    ($($number:ty),*) => {
        $(
            impl From<$number> for Arg {
                fn from(number: $number) -> Self {
                    Self(ArgValue::Number(number as f64))
                }
            }
        )*
    };
}

number_args!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize, f32);

/// Where on the page a text is looked up: the templates the component sits in, and which segments of its path are
/// items of a repeater. Contexts keep it while they walk the tree, down and up.
#[derive(Clone, Debug, Default)]
pub(crate) struct Scope {
    /// The templates the component sits in, from the page's down: each template's name and the depth of the
    /// component that renders it.
    owners: Vec<(&'static str, usize)>,
    /// For each segment of the path, from the page down: whether it is an item of a repeater.
    items: Vec<bool>,
}

impl Scope {
    /// The scope of a component at `depth` whose way down is not known: no templates, and no items.
    pub(crate) fn at(depth: usize) -> Self {
        Self {
            owners: Vec::new(),
            items: vec![false; depth],
        }
    }

    /// Goes down one segment, to a child; `item` when the child is an item of a repeater.
    pub(crate) fn push(&mut self, item: bool) {
        self.items.push(item);
    }

    /// Goes back up one segment.
    pub(crate) fn pop(&mut self) {
        self.items.pop();
    }

    /// The component at the current depth starts rendering a template's body: `template` is its root markup.
    pub(crate) fn enter(&mut self, template: &Markup) {
        self.owners.push((name(template.location()), self.items.len()));
    }

    /// The template entered last is rendered.
    pub(crate) fn leave(&mut self) {
        self.owners.pop();
    }

    /// Goes down from a component whose element is `parent` to its child, whose element is `child`, the way an event
    /// is dispatched: the child sits in a template the parent renders when the two are in different templates, and
    /// it is an item of a repeater when it renders into its parent's own markup.
    pub(crate) fn down(&mut self, parent: &Markup, child: &Markup) {
        let template = template(child.location());
        if template != self::template(parent.location()) {
            self.owners.push((name(template), self.items.len()));
        }
        self.push(std::ptr::eq(parent, child));
    }

    /// Where the text `key` of the component at `path` is looked for, in order: in the bundle of each template the
    /// component sits in, from the page's down, the key after the component's path from that template's component,
    /// then the key alone; then in the application's bundle (`None`), the key alone. The segments of a repeater's
    /// items are left out of the paths.
    pub(crate) fn candidates(&self, path: &ComponentPath, key: &str) -> Vec<(Option<&'static str>, String)> {
        let segments: Vec<&str> = path.segments().collect();
        let mut found = Vec::new();
        for &(template, depth) in &self.owners {
            let prefix: Vec<&str> = segments
                .iter()
                .enumerate()
                .skip(depth)
                .filter(|&(index, _)| !self.items.get(index).copied().unwrap_or(false))
                .map(|(_, segment)| *segment)
                .collect();
            if !prefix.is_empty() {
                found.push((Some(template), format!("{}-{key}", prefix.join("-"))));
            }
            found.push((Some(template), key.to_owned()));
        }
        found.push((None, key.to_owned()));
        found
    }
}

/// The template of a markup's location: `templates/address.html` of `templates/address.html:3:5`.
fn template(location: &'static str) -> &'static str {
    let mut rest = location;
    for _ in 0..2 {
        match rest.rsplit_once(':') {
            Some((before, number)) if !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) => {
                rest = before;
            }
            _ => return location,
        }
    }
    rest
}

/// The name of a template's bundle: its file's name without the extension, `address` of `templates/address.html`.
fn name(location: &'static str) -> &'static str {
    let file = template(location).rsplit(['/', '\\']).next().unwrap_or_default();
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_is_named_after_its_file() {
        assert_eq!(template("templates/address.html:3:5"), "templates/address.html");
        assert_eq!(template("templates/address.html"), "templates/address.html");
        assert_eq!(template(r"C:\app\address.html:12:1"), r"C:\app\address.html");
        assert_eq!(name("templates/address.html:3:5"), "address");
        assert_eq!(name("address.html"), "address");
        assert_eq!(name(r"..\panels\date.picker.html:1:1"), "date.picker");
        assert_eq!(name(""), "");
    }

    fn path(text: &str) -> ComponentPath {
        ComponentPath::parse(text).unwrap()
    }

    fn markup(location: &'static str) -> &'static Markup {
        Box::leak(Box::new(Markup::root(&[], location)))
    }

    #[test]
    fn without_templates_a_text_is_looked_up_in_the_application_s_bundle() {
        let scope = Scope::at(2);

        assert_eq!(
            scope.candidates(&path("form:name"), "required"),
            [(None, "required".to_owned())]
        );
    }

    #[test]
    fn a_text_is_looked_up_from_the_page_s_template_down_then_in_the_application_s_bundle() {
        // A page whose template holds a form with an address panel, which holds the field `street`.
        let mut scope = Scope::default();
        scope.enter(markup("templates/order.html"));
        scope.push(false);
        scope.push(false);
        scope.enter(markup("templates/address.html"));
        scope.push(false);

        let found = scope.candidates(&path("form:address:street"), "required");
        let expected = [
            (Some("order"), "form-address-street-required"),
            (Some("order"), "required"),
            (Some("address"), "street-required"),
            (Some("address"), "required"),
            (None, "required"),
        ];
        assert_eq!(found, expected.map(|(template, key)| (template, key.to_owned())));

        scope.pop();
        scope.leave();
        assert_eq!(
            scope.candidates(&path("form:address"), "title.placeholder"),
            [
                (Some("order"), "form-address-title.placeholder".to_owned()),
                (Some("order"), "title.placeholder".to_owned()),
                (None, "title.placeholder".to_owned()),
            ]
        );
    }

    #[test]
    fn the_items_of_a_repeater_are_left_out_of_the_keys() {
        let mut scope = Scope::default();
        scope.enter(markup("people.html"));
        scope.push(false);
        scope.push(true);
        scope.push(false);

        assert_eq!(
            scope.candidates(&path("people:7:name"), "label")[0],
            (Some("people"), "people-name-label".to_owned())
        );
    }

    #[test]
    fn going_down_as_an_event_does_finds_the_same_templates_as_rendering() {
        let form = markup("templates/order.html:2:1");
        let panel = markup("templates/order.html:5:3");
        let street = markup("templates/address.html:1:1");

        let mut scope = Scope::default();
        scope.down(Markup::empty(), form);
        scope.down(form, panel);
        scope.down(panel, street);
        scope.down(street, street);

        let found = scope.candidates(&path("form:address:street:3"), "label");
        assert_eq!(found[0], (Some("order"), "form-address-street-label".to_owned()));
        assert_eq!(found[2], (Some("address"), "street-label".to_owned()));
        assert_eq!(found.len(), 5);
    }

    #[test]
    fn arguments_keep_their_order_and_take_new_values() {
        let mut args = Args::new().with("name", "Ana").with("count", 3);
        args.set("name", String::from("Eva"));

        let found: Vec<(&str, &Arg)> = args.iter().collect();
        assert_eq!(found, [("name", &Arg::from("Eva")), ("count", &Arg::from(3.0))]);
    }

    #[test]
    fn languages_are_read_as_bcp_47_names() {
        assert_eq!(Language::parse("es-pa").unwrap().to_string(), "es-PA");
        assert_eq!(Language::default().to_string(), "und");
        assert_eq!(Language::parse("not a language"), None);
    }
}
