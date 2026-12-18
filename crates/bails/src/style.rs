//! The style and the variation a template's or an asset's forms are chosen by (#245).

use std::fmt;

/// The style of a session, `dark`: a page renders the forms of its templates and assets named in it,
/// `page.style-dark.html` (#245).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Style(Box<str>);

/// The variation of a component, `compact`: it renders the form of its template named in it,
/// `card.variation-compact.html` (#245), and so do the components inside it (#452).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Variation(Box<str>);

/// A name that is not one of a style or a variation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidName;

impl fmt::Display for InvalidName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a style or a variation is named with a lower case letter, then lower case letters, digits and `-`, {} at \
             most",
            bails_template::forms::NAME_LIMIT
        )
    }
}

impl std::error::Error for InvalidName {}

/// `name`, when it names a style or a variation.
fn checked(name: &str) -> Result<Box<str>, InvalidName> {
    if bails_template::forms::is_name(name) {
        Ok(name.into())
    } else {
        Err(InvalidName)
    }
}

impl Style {
    /// The style named `name`.
    ///
    /// # Errors
    ///
    /// When `name` is not a lower case letter, then lower case letters, digits and `-`, 32 at most.
    pub fn new(name: &str) -> Result<Self, InvalidName> {
        checked(name).map(Self)
    }

    /// Its name.
    pub fn name(&self) -> &str {
        &self.0
    }
}

impl Variation {
    /// The variation named `name`.
    ///
    /// # Errors
    ///
    /// When `name` is not a lower case letter, then lower case letters, digits and `-`, 32 at most.
    pub fn new(name: &str) -> Result<Self, InvalidName> {
        checked(name).map(Self)
    }

    /// Its name.
    pub fn name(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Style {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Display for Variation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_style_and_a_variation_are_names_of_32_characters_at_most() {
        for name in ["dark", "high-contrast", "a2", &"a".repeat(32)] {
            assert_eq!(Style::new(name).unwrap().name(), name);
            assert_eq!(Variation::new(name).unwrap().to_string(), name);
        }
        for name in [
            "",
            "Dark",
            "2col",
            "-dark",
            "dark mode",
            "dark_mode",
            "dark.es",
            "../x",
            "é",
            &"a".repeat(33),
        ] {
            assert_eq!(Style::new(name), Err(InvalidName), "{name}");
            assert_eq!(Variation::new(name), Err(InvalidName), "{name}");
        }
    }
}
