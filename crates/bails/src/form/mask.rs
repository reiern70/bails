//! The converter of a text written in a mask, such as a phone number's (#1586).

use std::fmt;

use super::{Converter, ValidationError};
use crate::{PageContext, RenderContext};

/// Converts a text by a mask: with `(###) ###-####` a field shows `(555) 123-4567`, and the application has
/// `5551234567`. For a `String` or an `Option<String>`, given to [`TextField::converter`](crate::TextField::converter).
///
/// Each sign of the mask stands for one character, and any other character for itself, a literal:
///
/// | Sign | Takes |
/// |---|---|
/// | `#` | a digit, `0` to `9` |
/// | `?` | a letter |
/// | `U` | a letter, turned into upper case |
/// | `L` | a letter, turned into lower case |
/// | `A` | a letter or a digit |
/// | `H` | a hexadecimal digit, its letters turned into upper case |
/// | `*` | any character but a control character |
/// | `'` | nothing: the character after it is a literal, as in `'#######` for a colour |
///
/// The user types the text with all the literals or with none of them; anything else is `not-in-mask`, with the mask as
/// `$example`. Empty input is the type's empty value, unless the field is required.
///
/// A value that does not fit the mask shows as it is.
///
/// ```
/// use bails::form::Mask;
/// use bails::{TextField, lens};
///
/// # #[derive(Default)]
/// struct Person { phone: String }
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let phone = TextField::new(lens!(Person => phone)).converter(Mask::new("(###) ###-####")?);
/// # fn of<C: bails::Component<Person>>(_: C) {}
/// # of(phone);
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct Mask {
    /// The mask as the user is shown it, without its `'`.
    example: String,
    places: Vec<Place>,
    keeps_literals: bool,
}

/// What one character of the text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Digit,
    Letter,
    Upper,
    Lower,
    LetterOrDigit,
    Hex,
    Any,
    Literal(char),
}

impl Place {
    /// The character of the text when `typed` is in this place; `None` when the place does not take it.
    fn take(self, typed: char) -> Option<char> {
        match self {
            Self::Digit => typed.is_ascii_digit().then_some(typed),
            Self::Letter => typed.is_alphabetic().then_some(typed),
            Self::Upper => only(typed.to_uppercase()).filter(|upper| upper.is_uppercase()),
            Self::Lower => only(typed.to_lowercase()).filter(|lower| lower.is_lowercase()),
            Self::LetterOrDigit => (typed.is_alphabetic() || typed.is_ascii_digit()).then_some(typed),
            Self::Hex => typed.is_ascii_hexdigit().then_some(typed.to_ascii_uppercase()),
            Self::Any => (!typed.is_control()).then_some(typed),
            Self::Literal(literal) => (typed == literal).then_some(typed),
        }
    }

    fn is_literal(self) -> bool {
        matches!(self, Self::Literal(_))
    }
}

/// The only character of `chars`: `ß` has two in upper case, which one place cannot hold.
fn only(mut chars: impl Iterator<Item = char>) -> Option<char> {
    chars.next().filter(|_| chars.next().is_none())
}

impl Mask {
    /// The converter of `mask`, whose signs are [above](Self). An error when it has no sign that takes a character,
    /// ends in a `'`, has a control character, or begins or ends with a white space, which a field trims.
    pub fn new(mask: &str) -> Result<Self, MaskError> {
        let mut places = Vec::new();
        let mut example = String::new();
        let mut signs = mask.chars();
        while let Some(sign) = signs.next() {
            let (shown, place) = match sign {
                '#' => (sign, Place::Digit),
                '?' => (sign, Place::Letter),
                'U' => (sign, Place::Upper),
                'L' => (sign, Place::Lower),
                'A' => (sign, Place::LetterOrDigit),
                'H' => (sign, Place::Hex),
                '*' => (sign, Place::Any),
                '\'' => {
                    let literal = signs.next().ok_or(MaskError::NothingQuoted)?;
                    (literal, Place::Literal(literal))
                }
                literal => (literal, Place::Literal(literal)),
            };
            if shown.is_control() {
                return Err(MaskError::ControlCharacter);
            }
            example.push(shown);
            places.push(place);
        }
        if places.iter().all(|place| place.is_literal()) {
            return Err(MaskError::NoSign);
        }
        if example.trim() != example {
            return Err(MaskError::OuterSpace);
        }
        Ok(Self {
            example,
            places,
            keeps_literals: false,
        })
    }

    /// The same mask, whose literals are part of the value: the application has `(555) 123-4567`.
    pub fn keep_literals(mut self) -> Self {
        self.keeps_literals = true;
        self
    }

    /// `text` in the mask, with its literals when `literals`; `None` when it does not fit. `text` has all the literals
    /// or none, which its length tells.
    fn fit(&self, text: &str, literals: bool) -> Option<String> {
        let length = text.chars().count();
        let bare = length != self.places.len();
        if bare && length != self.places.iter().filter(|place| !place.is_literal()).count() {
            return None;
        }
        let mut typed = text.chars();
        let mut fitted = String::with_capacity(self.example.len());
        for place in &self.places {
            let taken = match place {
                Place::Literal(literal) if bare => *literal,
                place => place.take(typed.next()?)?,
            };
            if literals || !place.is_literal() {
                fitted.push(taken);
            }
        }
        Some(fitted)
    }

    fn value(&self, input: &str) -> Result<String, ValidationError> {
        self.fit(input, self.keeps_literals)
            .ok_or_else(|| ValidationError::new("not-in-mask").with("example", self.example.as_str()))
    }

    fn shown(&self, value: &str) -> String {
        self.fit(value, true).unwrap_or_else(|| value.to_owned())
    }
}

impl Converter<String> for Mask {
    fn read(&self, input: &str, _cx: &PageContext<'_>) -> Result<String, ValidationError> {
        self.value(input)
    }

    fn write(&self, value: &String, _cx: &RenderContext<'_>) -> String {
        self.shown(value)
    }

    fn empty(&self) -> Option<String> {
        Some(String::new())
    }
}

impl Converter<Option<String>> for Mask {
    fn read(&self, input: &str, _cx: &PageContext<'_>) -> Result<Option<String>, ValidationError> {
        self.value(input).map(Some)
    }

    fn write(&self, value: &Option<String>, _cx: &RenderContext<'_>) -> String {
        value.as_deref().map(|value| self.shown(value)).unwrap_or_default()
    }

    fn empty(&self) -> Option<Option<String>> {
        Some(None)
    }
}

/// Why a text is not a [`Mask`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MaskError {
    /// It has no sign that takes a character.
    NoSign,
    /// It ends in a `'`, with no literal after it.
    NothingQuoted,
    /// It has a control character, which a field's text cannot have.
    ControlCharacter,
    /// It begins or ends with a white space, which a field trims.
    OuterSpace,
}

impl fmt::Display for MaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoSign => "a mask needs a sign that takes a character: `#`, `?`, `U`, `L`, `A`, `H` or `*`",
            Self::NothingQuoted => "a mask cannot end in a `'`, which makes the character after it a literal",
            Self::ControlCharacter => "a mask cannot have a control character",
            Self::OuterSpace => "a mask cannot begin or end with a white space",
        })
    }
}

impl std::error::Error for MaskError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(mask: &str, input: &str) -> Option<String> {
        Mask::new(mask).unwrap().value(input).ok()
    }

    #[test]
    fn a_text_is_read_with_all_the_literals_or_none() {
        let phone = "(###) ###-####";
        for (input, value) in [
            ("(555) 123-4567", Some("5551234567")),
            ("5551234567", Some("5551234567")),
            ("555 123-4567", None),
            ("(555) 123-456", None),
            ("(555) 123-45678", None),
            ("(555) 123-456x", None),
            ("(555)-123-4567", None),
            ("٥٥٥١٢٣٤٥٦٧", None),
        ] {
            assert_eq!(read(phone, input).as_deref(), value, "{input}");
        }
        assert_eq!(read("+1 ##", "11").as_deref(), Some("11"), "a literal that is a digit");
    }

    #[test]
    fn each_sign_takes_its_characters() {
        for (mask, input, value) in [
            ("?", "é", Some("é")),
            ("?", "1", None),
            ("U", "é", Some("É")),
            ("U", "ß", None),
            ("U", "1", None),
            ("L", "Q", Some("q")),
            ("L", "-", None),
            ("A", "7", Some("7")),
            ("A", "z", Some("z")),
            ("A", "-", None),
            ("HH", "fA", Some("FA")),
            ("H", "g", None),
            ("*", "-", Some("-")),
            ("*", "\t", None),
            ("'#HHHHHH", "#00ff7f", Some("00FF7F")),
            ("'''U#", "'U1", Some("1")),
        ] {
            assert_eq!(read(mask, input).as_deref(), value, "{mask}: {input}");
        }
    }

    #[test]
    fn a_value_shows_in_the_mask_and_as_it_is_when_it_does_not_fit() {
        let bare = Mask::new("UU-##").unwrap();
        let kept = bare.clone().keep_literals();
        for mask in [&bare, &kept] {
            assert_eq!(mask.shown("AB12"), "AB-12");
            assert_eq!(mask.shown("AB-12"), "AB-12");
            assert_eq!(mask.shown("AB1"), "AB1");
            assert_eq!(mask.shown(""), "");
        }
        assert_eq!(bare.value("ab-12").unwrap(), "AB12");
        assert_eq!(kept.value("ab-12").unwrap(), "AB-12");
        assert_eq!(kept.value("ab12").unwrap(), "AB-12");
    }

    #[test]
    fn the_refusal_has_the_mask_as_its_example() {
        assert_eq!(
            Mask::new("'#HH").unwrap().value("x"),
            Err(ValidationError::new("not-in-mask").with("example", "#HH"))
        );
    }

    #[test]
    fn a_mask_that_cannot_be_read_is_an_error() {
        for (mask, error) in [
            ("", MaskError::NoSign),
            ("(-)", MaskError::NoSign),
            ("'#", MaskError::NoSign),
            ("##'", MaskError::NothingQuoted),
            ("#\n#", MaskError::ControlCharacter),
            (" ##", MaskError::OuterSpace),
            ("##' ", MaskError::OuterSpace),
        ] {
            assert_eq!(Mask::new(mask).unwrap_err(), error, "{mask:?}");
        }
    }
}
