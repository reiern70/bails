//! The looks of an application's own (#1214), known to the process by their names.

use std::fmt;
use std::sync::{Mutex, OnceLock, PoisonError};

use bails::asset::Asset;

use super::{Look, Part};
use crate::tables;

/// The most looks of their own the applications of a process have.
const MOST: usize = 32;

/// The looks registered, in the order they were, the free places last. A place is written once, so a [`Look`] keeps
/// its meaning and is read without a lock.
static REGISTERED: [OnceLock<Definition>; MOST] = [const { OnceLock::new() }; MOST];

/// Held to register a look, so two of one name never take two places.
static REGISTERING: Mutex<()> = Mutex::new(());

/// What a look of an application's own is made of.
pub(super) struct Definition {
    pub(super) name: String,
    /// The classes of each part of [`tables::PARTS`], by its place there.
    pub(super) classes: Vec<String>,
    /// The classes of a text field, of a text area and of a check box.
    pub(super) fields: [String; 3],
    pub(super) styles: Vec<&'static Asset>,
    pub(super) mode_attribute: Option<&'static str>,
}

impl Definition {
    fn same_as(&self, other: &Definition) -> bool {
        self.name == other.name
            && self.classes == other.classes
            && self.fields == other.fields
            && self.mode_attribute == other.mode_attribute
            && self.styles.len() == other.styles.len()
            && self
                .styles
                .iter()
                .zip(&other.styles)
                .all(|(one, other)| one.url() == other.url())
    }
}

/// The look in the place `index` of those registered.
pub(super) fn registered(index: usize) -> Option<&'static Definition> {
    REGISTERED.get(index)?.get()
}

/// The place of the look named `name` among those registered.
pub(super) fn position(name: &str) -> Option<usize> {
    REGISTERED
        .iter()
        .map_while(OnceLock::get)
        .position(|definition| definition.name == name)
}

/// A look of an application's own being made: see [`Look::custom`].
#[must_use = "a look is known once it is registered"]
pub struct LookBuilder(Definition);

impl LookBuilder {
    pub(super) fn new(name: &str) -> Self {
        LookBuilder(Definition {
            name: name.to_owned(),
            classes: vec![String::new(); tables::PARTS.len()],
            fields: Default::default(),
            styles: Vec::new(),
            mode_attribute: None,
        })
    }

    /// Gives `part` the classes `classes`, separated by spaces, beside Antilia's; a part given none has Antilia's
    /// alone.
    pub fn part(mut self, part: Part, classes: &str) -> Self {
        self.0.classes[usize::from(part.0)] = classes.to_owned();
        self
    }

    /// Gives each part of `parts` its classes: see [`part`](Self::part).
    pub fn parts<'a>(self, parts: impl IntoIterator<Item = (Part, &'a str)>) -> Self {
        parts
            .into_iter()
            .fold(self, |look, (part, classes)| look.part(part, classes))
    }

    /// Gives the text fields [drawn as the widgets' own](crate::FieldExt::drawn_as_field) the classes `classes`.
    pub fn text_field(mut self, classes: &str) -> Self {
        self.0.fields[0] = classes.to_owned();
        self
    }

    /// Gives the text areas [drawn as the widgets' own](crate::FieldExt::drawn_as_field) the classes `classes`.
    pub fn text_area(mut self, classes: &str) -> Self {
        self.0.fields[1] = classes.to_owned();
        self
    }

    /// Gives the check boxes [drawn as the widgets' own](crate::FieldExt::drawn_as_field) the classes `classes`.
    pub fn check_box(mut self, classes: &str) -> Self {
        self.0.fields[2] = classes.to_owned();
        self
    }

    /// Adds a style sheet to those an element in the look asks for ([`Look::styles`]), which the application serves
    /// ([`AppBuilder::assets`](bails::AppBuilder::assets)): the one that bridges the framework to the widgets, its
    /// rules under `.antilia-look-<name>`.
    pub fn style(mut self, style: &'static Asset) -> Self {
        self.0.styles.push(style);
        self
    }

    /// Writes `attribute`, as `data-theme`, on an element in the look under a theme, with `light` or `dark` as the
    /// theme is: the color mode of the framework's own components.
    pub fn mode_attribute(mut self, attribute: &'static str) -> Self {
        self.0.mode_attribute = Some(attribute);
        self
    }

    /// The look, known by its name from now on to the whole process: [`Look::named`] and the states and cookies that
    /// keep it read it back. Register it as the application starts, before a request: until then its name reads as
    /// [`Look::ANTILIA`]. The same look registered again is the one registered first.
    ///
    /// # Errors
    ///
    /// When the name or the attribute is not one a look may have, when another look has the name, or when the process
    /// has 32 looks of its own already.
    pub fn register(self) -> Result<Look, LookError> {
        let definition = self.0;
        let plain = |text: &str| {
            !text.is_empty()
                && text
                    .bytes()
                    .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-'))
        };
        if !plain(&definition.name) {
            return Err(LookError::Name(definition.name));
        }
        if let Some(attribute) = definition.mode_attribute
            && (!attribute.strip_prefix("data-").is_some_and(plain) || attribute == tables::LOOK_ATTRIBUTE)
        {
            return Err(LookError::Attribute(attribute));
        }
        if tables::LOOKS.iter().any(|(name, ..)| *name == definition.name) {
            return Err(LookError::Taken(definition.name));
        }
        let _registering = REGISTERING.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(index) = position(&definition.name) {
            return match registered(index) {
                Some(known) if known.same_as(&definition) => Ok(Look::registered(index)),
                _ => Err(LookError::Taken(definition.name)),
            };
        }
        let Some(index) = REGISTERED.iter().position(|place| place.get().is_none()) else {
            return Err(LookError::Full);
        };
        REGISTERED[index].get_or_init(|| definition);
        Ok(Look::registered(index))
    }
}

/// Why [`LookBuilder::register`] refused a look.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LookError {
    /// The name is empty or has characters other than lowercase ASCII letters, digits and `-`.
    Name(String),
    /// The attribute of the color mode is not `data-` and lowercase ASCII letters, digits and `-`, or is
    /// [`LOOK_ATTRIBUTE`](super::LOOK_ATTRIBUTE).
    Attribute(&'static str),
    /// Another look has the name.
    Taken(String),
    /// The process has as many looks of its own as it may.
    Full,
}

impl fmt::Display for LookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LookError::Name(name) => write!(f, "`{name}` cannot name a look: only a-z, 0-9 and -"),
            LookError::Attribute(attribute) => write!(
                f,
                "`{attribute}` cannot hold a look's color mode: only data- and a-z, 0-9 and -, and not the look's own"
            ),
            LookError::Taken(name) => write!(f, "`{name}` is taken by another look"),
            LookError::Full => write!(f, "an application has at most {MOST} looks of its own"),
        }
    }
}

impl std::error::Error for LookError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Aspect, Theme, assets};

    static BULMA_CSS: Asset = Asset::new("test/look-bulma.css", "text/css; charset=utf-8", b".x{}");

    fn bulma() -> LookBuilder {
        Look::custom("bulma")
            .part(Part::BUTTON, "button")
            .parts([(Part::BUTTON_PRIMARY, "is-primary"), (Part::BUTTON_SMALL, "is-small")])
            .style(&BULMA_CSS)
            .mode_attribute("data-theme")
    }

    #[test]
    fn a_look_of_ones_own_gives_the_parts_its_classes_and_is_read_back() {
        let look = bulma().register().unwrap();
        let button = [Part::BUTTON, Part::BUTTON_PRIMARY];
        assert_eq!(
            look.classes(&button),
            "ant-button button ant-button--primary is-primary"
        );
        assert_eq!(look.added_classes(&button), "button is-primary");
        assert_eq!(look.added_classes(&[Part::POPOVER]), "");
        assert_eq!(look.name(), "bulma");
        assert_eq!(look.element_classes(), "antilia-look-bulma");
        assert_eq!(Look::named("bulma"), look);
        let kept = postcard::to_allocvec(&look).unwrap();
        assert_eq!(postcard::from_bytes::<Look>(&kept).unwrap(), look);
        assert!(!Look::all().contains(&look));

        let mixed = look.with(Aspect::Color, Look::BOOTSTRAP);
        assert_eq!(mixed.name(), "bulma color:bootstrap");
        assert_eq!(mixed.added_classes(&button), "button btn-primary");
        assert_eq!(Look::named("bootstrap size:bulma").name(), "bootstrap size:bulma");
    }

    #[test]
    fn a_look_of_ones_own_brings_its_sheets_and_its_color_mode_alone() {
        let look = bulma().register().unwrap();
        let urls = |look: Look| look.styles().iter().map(|style| style.url()).collect::<Vec<_>>();
        assert_eq!(urls(look), [BULMA_CSS.url()]);
        assert_eq!(
            urls(look.with(Aspect::Color, Look::BOOTSTRAP)),
            [
                BULMA_CSS.url(),
                assets::LOOK_BOOTSTRAP_CSS.url(),
                super::super::BUTTONS_CSS.url()
            ]
        );
        assert_eq!(look.modes(Some(&Theme::DARK)), [("data-theme", "dark")]);
        assert_eq!(look.modes(Some(&Theme::BLUE)), [("data-theme", "light")]);
        assert!(look.modes(Some(&Theme::BROWSER)).is_empty());
        assert!(look.modes(None).is_empty());
        assert!(Look::BOOTSTRAP.modes(Some(&Theme::DARK)).is_empty());
    }

    #[test]
    fn a_name_is_one_looks_alone() {
        assert_eq!(bulma().register(), bulma().register());
        assert_eq!(
            bulma().part(Part::BUTTON, "other").register(),
            Err(LookError::Taken("bulma".to_owned()))
        );
        for name in ["antilia", "bootstrap", "daisyui"] {
            assert_eq!(Look::custom(name).register(), Err(LookError::Taken(name.to_owned())));
        }
        for name in ["", "Bulma", "a b", "color:x", "x\" onclick=\"y"] {
            assert_eq!(Look::custom(name).register(), Err(LookError::Name(name.to_owned())));
        }
        for attribute in ["onclick", "data-", "data-a b", "class", "data-antilia-look"] {
            assert_eq!(
                Look::custom("no-mode").mode_attribute(attribute).register(),
                Err(LookError::Attribute(attribute))
            );
        }
        assert_eq!(Look::named("no-mode"), Look::ANTILIA);
    }
}
