//! Converters: how the text a field is sent becomes a value, and how a value shows in a field.

use super::ValidationError;
#[cfg(feature = "formats")]
use crate::format::input;
use crate::{Language, PageContext, RenderContext};

/// A type a field can hold: read from the text the browser sends, and written back as the text the field shows.
///
/// Bails converts `String`, `bool`, `char`, the integer types, `f32` and `f64`, `rust_decimal::Decimal` (feature
/// `decimal`), `chrono`'s `NaiveDate`, `NaiveTime`, `NaiveDateTime` and `DateTime<Utc>` (feature `chrono`),
/// `uuid::Uuid` (feature `uuid`), `serde_json::Value` (feature `json`), and an `Option` of any of them. The texts are
/// those of HTML's inputs, whatever the page's language: `1234.5`, `2026-12-31`, `14:30`, `2026-12-31T14:30`; a
/// moment's is RFC 3339's, `2026-12-31T14:30:00Z`. An application implements it for its own types, such as a phone
/// number.
///
/// A [localized](crate::TextField::localized) field reads and writes the text as people type it in the request's
/// locale (#244), with [`from_text`](Self::from_text) and [`to_text`](Self::to_text): `1234,5` in Spain,
/// `31/12/2026`, `2:30 PM` in the United States. Their defaults are `from_input` and `to_input`; Bails' numbers, dates
/// and times have their own, with the feature `formats`. A number is read strictly in the locale's convention: its
/// decimal separator, and its group separators only between groups of the locale's sizes, `1.234,50` in Spain; the
/// other convention's separator is refused, and so is a number whose only separator is a group separator `.` or `,`
/// with three digits after it, `1.234` in Spain or `1,234` in English, which the other convention reads as a fraction.
/// A field writes a number without group separators, so what it shows always reads back. A date is written in the
/// locale's numbers with the year in full, which it must have, or as ISO 8601 writes it, `2026-12-31`; a time on a
/// clock of 24 hours, or of 12 with the locale's words where its clock has 12.
///
/// A text that does not convert is a field's error, never a panic: the field keeps the text and shows the error's
/// message. The errors of Bails' converters carry an `$example` of what they take, as the field reads it: `1234.56`,
/// or `1234,56` in a localized field in Spain; a text can show it.
pub trait Convert: Sized {
    /// The value of `input`, which is not empty: a field takes empty input as [`empty`](Self::empty), or as missing
    /// when the field is required.
    fn from_input(input: &str) -> Result<Self, ValidationError>;

    /// The text that shows the value in a field, which [`from_input`](Self::from_input) reads back.
    fn to_input(&self) -> String;

    /// The value of empty input: the empty text, `None` for an `Option`. `None`, the default, for a type that has no
    /// such value, such as a number: empty input is then missing, as for a required field.
    fn empty() -> Option<Self> {
        None
    }

    /// Whether every value is a whole number (#1159), so that a [`TextField`](crate::TextField) in an
    /// `<input type="number">` with a `min` need not let the browser take fractions: `false`, the default, writes
    /// `step="any"`.
    fn whole() -> bool {
        false
    }

    /// The value of `input` as people type it in `locale`, which is not empty: what a
    /// [localized](crate::TextField::localized) field reads. By default as [`from_input`](Self::from_input).
    fn from_text(input: &str, locale: &Language) -> Result<Self, ValidationError> {
        let _ = locale;
        Self::from_input(input)
    }

    /// The text that shows the value in a [localized](crate::TextField::localized) field, in `locale`, which
    /// [`from_text`](Self::from_text) reads back. By default as [`to_input`](Self::to_input).
    fn to_text(&self, locale: &Language) -> String {
        let _ = locale;
        self.to_input()
    }
}

/// How one field's text becomes its value and back, in place of its type's [`Convert`]: for a text that depends on a
/// value the components around the field [give](crate::given), as a unit (#1085). A field takes it with
/// [`TextField::converter`](crate::TextField::converter).
///
/// ```
/// use bails::form::{Converter, ValidationError};
/// use bails::{PageContext, RenderContext, TextField, lens};
///
/// /// The millimetres of the unit the lengths inside a component are typed in.
/// struct Unit(u32);
///
/// /// A length kept in millimetres, read and shown in the [`Unit`] given around its field.
/// struct InUnit;
///
/// impl Converter<u32> for InUnit {
///     fn read(&self, input: &str, cx: &PageContext<'_>) -> Result<u32, ValidationError> {
///         let typed: u32 = input.parse().map_err(|_| ValidationError::new("not-an-integer").with("example", "12"))?;
///         let unit = cx.given::<Unit>().map_or(1, |unit| unit.0);
///         typed.checked_mul(unit).ok_or_else(|| ValidationError::new("too-large").with("max", u32::MAX / unit))
///     }
///
///     fn write(&self, value: &u32, cx: &RenderContext<'_>) -> String {
///         (value / cx.given::<Unit>().map_or(1, |unit| unit.0)).to_string()
///     }
/// }
///
/// struct Board { width: u32 }
/// let width = TextField::new(lens!(Board => width)).converter(InUnit);
/// # fn of<C: bails::Component<Board>>(_: C) {}
/// # of(width);
/// ```
pub trait Converter<T>: Send + Sync {
    /// The value of `input`, which is not empty. It reads what is given around the field as the submit came.
    fn read(&self, input: &str, cx: &PageContext<'_>) -> Result<T, ValidationError>;

    /// The text that shows `value` in the field, which [`read`](Self::read) reads back.
    fn write(&self, value: &T, cx: &RenderContext<'_>) -> String;

    /// The value of empty input, as [`Convert::empty`]: `None`, the default, when it is missing.
    fn empty(&self) -> Option<T> {
        None
    }

    /// Whether every value is a whole number, as [`Convert::whole`]: `false` by default.
    fn whole(&self) -> bool {
        false
    }
}

/// The [`Converter`] of a field that was given none: its type's [`Convert`].
#[derive(Clone, Copy, Debug, Default)]
pub struct TypeConverter {
    /// Whether the text is the one people type in the request's locale.
    pub(super) localized: bool,
}

impl<T: Convert> Converter<T> for TypeConverter {
    fn read(&self, input: &str, cx: &PageContext<'_>) -> Result<T, ValidationError> {
        if self.localized {
            T::from_text(input, cx.locale())
        } else {
            T::from_input(input)
        }
    }

    fn write(&self, value: &T, cx: &RenderContext<'_>) -> String {
        if self.localized {
            value.to_text(cx.locale())
        } else {
            value.to_input()
        }
    }

    fn empty(&self) -> Option<T> {
        T::empty()
    }

    fn whole(&self) -> bool {
        T::whole()
    }
}

impl Convert for String {
    fn from_input(input: &str) -> Result<Self, ValidationError> {
        Ok(input.to_owned())
    }

    fn to_input(&self) -> String {
        self.clone()
    }

    fn empty() -> Option<Self> {
        Some(String::new())
    }
}

/// `true` or `false`, in lower case and in every locale: `not-a-boolean` when it is neither.
impl Convert for bool {
    fn from_input(input: &str) -> Result<Self, ValidationError> {
        input
            .parse()
            .map_err(|_| ValidationError::new("not-a-boolean").with("example", "true"))
    }

    fn to_input(&self) -> String {
        self.to_string()
    }
}

/// One character, a single Unicode scalar value: `not-a-character` when there are more. A field that
/// [trims](crate::TextField::trim) its input takes no space.
impl Convert for char {
    fn from_input(input: &str) -> Result<Self, ValidationError> {
        input
            .parse()
            .map_err(|_| ValidationError::new("not-a-character").with("example", "a"))
    }

    fn to_input(&self) -> String {
        self.to_string()
    }
}

/// Empty input is `None`; other input converts as `T` does.
impl<T: Convert> Convert for Option<T> {
    fn from_input(input: &str) -> Result<Self, ValidationError> {
        T::from_input(input).map(Some)
    }

    fn whole() -> bool {
        T::whole()
    }

    fn to_input(&self) -> String {
        self.as_ref().map(T::to_input).unwrap_or_default()
    }

    fn empty() -> Option<Self> {
        Some(None)
    }

    fn from_text(input: &str, locale: &Language) -> Result<Self, ValidationError> {
        T::from_text(input, locale).map(Some)
    }

    fn to_text(&self, locale: &Language) -> String {
        self.as_ref().map(|value| value.to_text(locale)).unwrap_or_default()
    }
}

/// An integer, `-42` or `+7`: `not-an-integer` when it is none, `too-small` or `too-large`, with the type's `$min` or
/// `$max`, when the type cannot hold it. In a locale, its digits, with group separators or without, and no fraction.
macro_rules! integers {
    ($($integer:ty),*) => {
        $(
            impl Convert for $integer {
                fn from_input(input: &str) -> Result<Self, ValidationError> {
                    input.parse::<$integer>().map_err(|_| {
                        out_of_range(input, <$integer>::MIN.to_string(), <$integer>::MAX.to_string(), || {
                            "1234".to_owned()
                        })
                    })
                }

                fn whole() -> bool {
                    true
                }

                fn to_input(&self) -> String {
                    self.to_string()
                }

                #[cfg(feature = "formats")]
                fn from_text(input: &str, locale: &Language) -> Result<Self, ValidationError> {
                    let example = || example(input::write_number("1234", locale), "1234");
                    match input::read_number(input, locale) {
                        Some(number) if !number.contains('.') => number.parse::<$integer>().map_err(|_| {
                            out_of_range(&number, <$integer>::MIN.to_string(), <$integer>::MAX.to_string(), example)
                        }),
                        _ => Err(ValidationError::new("not-an-integer").with("example", example())),
                    }
                }

                #[cfg(feature = "formats")]
                fn to_text(&self, locale: &Language) -> String {
                    input::write_number(&self.to_string(), locale).unwrap_or_else(|| self.to_input())
                }
            }
        )*
    };
}

integers!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

/// `written`, the example a locale writes, or `plain` when it writes none.
#[cfg(feature = "formats")]
fn example(written: Option<String>, plain: &str) -> String {
    written.unwrap_or_else(|| plain.to_owned())
}

/// The error of a number that is none, with its example in `locale`.
#[cfg(feature = "formats")]
fn not_a_number(locale: &Language) -> ValidationError {
    ValidationError::new("not-a-number").with("example", example(input::write_number("1234.56", locale), "1234.56"))
}

/// Why `input` does not fit an integer type from `min` to `max`; `example` is that of an integer, when it is none.
fn out_of_range(input: &str, min: String, max: String, example: impl FnOnce() -> String) -> ValidationError {
    let digits = input.strip_prefix(['-', '+']).unwrap_or(input);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        ValidationError::new("not-an-integer").with("example", example())
    } else if input.starts_with('-') {
        ValidationError::new("too-small").with("min", min)
    } else {
        ValidationError::new("too-large").with("max", max)
    }
}

/// A number, `-1.5` or `2e3`: `not-a-number` when it is none, or is not finite. In a locale, as a decimal, with no
/// exponent.
macro_rules! floats {
    ($($float:ty),*) => {
        $(
            impl Convert for $float {
                fn from_input(input: &str) -> Result<Self, ValidationError> {
                    input
                        .parse::<$float>()
                        .ok()
                        .filter(|number| number.is_finite())
                        .ok_or_else(|| ValidationError::new("not-a-number").with("example", "1234.56"))
                }

                fn to_input(&self) -> String {
                    self.to_string()
                }

                #[cfg(feature = "formats")]
                fn from_text(input: &str, locale: &Language) -> Result<Self, ValidationError> {
                    input::read_number(input, locale)
                        .and_then(|number| number.parse::<$float>().ok())
                        .filter(|number| number.is_finite())
                        .ok_or_else(|| not_a_number(locale))
                }

                #[cfg(feature = "formats")]
                fn to_text(&self, locale: &Language) -> String {
                    input::write_number(&self.to_string(), locale).unwrap_or_else(|| self.to_input())
                }
            }
        )*
    };
}

floats!(f32, f64);

/// A decimal number, `1234.50`: `not-a-number` when it is none. It keeps its scale, so `1.50` shows as `1.50`.
#[cfg(feature = "decimal")]
impl Convert for rust_decimal::Decimal {
    fn from_input(input: &str) -> Result<Self, ValidationError> {
        input
            .parse::<rust_decimal::Decimal>()
            .map_err(|_| ValidationError::new("not-a-number").with("example", "1234.56"))
    }

    fn to_input(&self) -> String {
        self.to_string()
    }

    #[cfg(feature = "formats")]
    fn from_text(input: &str, locale: &Language) -> Result<Self, ValidationError> {
        input::read_number(input, locale)
            .and_then(|number| number.parse::<rust_decimal::Decimal>().ok())
            .ok_or_else(|| not_a_number(locale))
    }

    #[cfg(feature = "formats")]
    fn to_text(&self, locale: &Language) -> String {
        input::write_number(&self.to_string(), locale).unwrap_or_else(|| self.to_input())
    }
}

/// Whether the year of `date` is one a field takes, 1 to 9999: others do not read back as they show.
#[cfg(feature = "chrono")]
fn year_fits(date: chrono::NaiveDate) -> bool {
    (1..=9999).contains(&chrono::Datelike::year(&date))
}

/// A date, `2026-12-31`, as `<input type="date">` sends it: `not-a-date` when it is none, or its year is not 1 to 9999.
#[cfg(feature = "chrono")]
impl Convert for chrono::NaiveDate {
    fn from_input(input: &str) -> Result<Self, ValidationError> {
        chrono::NaiveDate::parse_from_str(input, "%Y-%m-%d")
            .ok()
            .filter(|date| year_fits(*date))
            .ok_or_else(|| ValidationError::new("not-a-date").with("example", "2026-12-31"))
    }

    fn to_input(&self) -> String {
        self.format("%Y-%m-%d").to_string()
    }

    #[cfg(feature = "formats")]
    fn from_text(input: &str, locale: &Language) -> Result<Self, ValidationError> {
        input::read_date(input, locale)
            .and_then(|(year, month, day)| chrono::NaiveDate::from_ymd_opt(year, month.into(), day.into()))
            .ok_or_else(|| {
                let written = input::write_date(2026, 12, 31, locale);
                ValidationError::new("not-a-date").with("example", example(written, "2026-12-31"))
            })
    }

    #[cfg(feature = "formats")]
    fn to_text(&self, locale: &Language) -> String {
        use chrono::Datelike;
        let (month, day) = (self.month() as u8, self.day() as u8);
        input::write_date(self.year(), month, day, locale).unwrap_or_else(|| self.to_input())
    }
}

/// A time, `14:30` or `14:30:15`, as `<input type="time">` sends it: `not-a-time` when it is none. It shows without
/// seconds when they are 0.
#[cfg(feature = "chrono")]
impl Convert for chrono::NaiveTime {
    fn from_input(input: &str) -> Result<Self, ValidationError> {
        ["%H:%M", "%H:%M:%S", "%H:%M:%S%.f"]
            .iter()
            .find_map(|format| chrono::NaiveTime::parse_from_str(input, format).ok())
            .ok_or_else(|| ValidationError::new("not-a-time").with("example", "14:30"))
    }

    fn to_input(&self) -> String {
        use chrono::Timelike;
        let format = match (self.second(), self.nanosecond()) {
            (0, 0) => "%H:%M",
            (_, 0) => "%H:%M:%S",
            _ => "%H:%M:%S%.f",
        };
        self.format(format).to_string()
    }

    #[cfg(feature = "formats")]
    fn from_text(input: &str, locale: &Language) -> Result<Self, ValidationError> {
        input::read_time(input, locale)
            .and_then(|(hour, minute, second)| {
                chrono::NaiveTime::from_hms_opt(hour.into(), minute.into(), second.into())
            })
            .ok_or_else(|| {
                let written = input::write_time(14, 30, 0, locale);
                ValidationError::new("not-a-time").with("example", example(written, "14:30"))
            })
    }

    /// The time on the locale's clock, with its seconds when they are not 0, and no fraction of a second.
    #[cfg(feature = "formats")]
    fn to_text(&self, locale: &Language) -> String {
        use chrono::Timelike;
        let (hour, minute, second) = (self.hour() as u8, self.minute() as u8, self.second() as u8);
        input::write_time(hour, minute, second, locale).unwrap_or_else(|| self.to_input())
    }
}

/// A date and a time, `2026-12-31T14:30`, as `<input type="datetime-local">` sends it: `not-a-date-time` when it is
/// none. It shows without seconds when they are 0.
#[cfg(feature = "chrono")]
impl Convert for chrono::NaiveDateTime {
    fn from_input(input: &str) -> Result<Self, ValidationError> {
        let (date, time) = input.split_once(['T', ' ']).ok_or_else(not_a_date_time)?;
        let date = chrono::NaiveDate::from_input(date).map_err(|_| not_a_date_time())?;
        let time = chrono::NaiveTime::from_input(time).map_err(|_| not_a_date_time())?;
        Ok(date.and_time(time))
    }

    fn to_input(&self) -> String {
        format!("{}T{}", self.date().to_input(), self.time().to_input())
    }

    /// The locale's date and time, with a space or a comma between, or as ISO 8601 writes them,
    /// `2026-12-31T14:30`.
    #[cfg(feature = "formats")]
    fn from_text(input: &str, locale: &Language) -> Result<Self, ValidationError> {
        let read = input::read_date_time(input, locale).and_then(|((year, month, day), (hour, minute, second))| {
            chrono::NaiveDate::from_ymd_opt(year, month.into(), day.into())?.and_hms_opt(
                hour.into(),
                minute.into(),
                second.into(),
            )
        });
        read.or_else(|| Self::from_input(input.trim()).ok()).ok_or_else(|| {
            let written = input::write_date_time((2026, 12, 31), (14, 30, 0), locale);
            ValidationError::new("not-a-date-time").with("example", example(written, "2026-12-31T14:30"))
        })
    }

    #[cfg(feature = "formats")]
    fn to_text(&self, locale: &Language) -> String {
        use chrono::{Datelike, Timelike};
        let date = (self.year(), self.month() as u8, self.day() as u8);
        let time = (self.hour() as u8, self.minute() as u8, self.second() as u8);
        input::write_date_time(date, time, locale).unwrap_or_else(|| self.to_input())
    }
}

/// A moment, `2026-12-31T14:30:00Z`, as RFC 3339 writes it, with its offset from UTC: `not-a-date-time` when it is
/// none. It shows in UTC, without a fraction of a second when it has none.
#[cfg(feature = "chrono")]
impl Convert for chrono::DateTime<chrono::Utc> {
    fn from_input(input: &str) -> Result<Self, ValidationError> {
        chrono::DateTime::parse_from_rfc3339(input)
            .ok()
            .map(|moment| moment.with_timezone(&chrono::Utc))
            .filter(|moment| year_fits(moment.date_naive()))
            .ok_or_else(|| ValidationError::new("not-a-date-time").with("example", "2026-12-31T14:30:00Z"))
    }

    fn to_input(&self) -> String {
        self.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
    }
}

/// The error of a date and time that is none, as `<input type="datetime-local">` sends one.
#[cfg(feature = "chrono")]
fn not_a_date_time() -> ValidationError {
    ValidationError::new("not-a-date-time").with("example", "2026-12-31T14:30")
}

/// A UUID, `67e55044-10b1-426f-9247-bb680e5fe0c8`, with hyphens or without, in braces or as a URN: `not-a-uuid` when
/// it is none. It shows hyphenated, in lower case.
#[cfg(feature = "uuid")]
impl Convert for uuid::Uuid {
    fn from_input(input: &str) -> Result<Self, ValidationError> {
        uuid::Uuid::try_parse(input)
            .map_err(|_| ValidationError::new("not-a-uuid").with("example", "67e55044-10b1-426f-9247-bb680e5fe0c8"))
    }

    fn to_input(&self) -> String {
        self.hyphenated().to_string()
    }
}

/// A JSON document, `{"a": 1}`: `not-json` when it is none, with the `$line` and `$column` where it stops being JSON.
/// It shows indented, a member or an element on a line.
#[cfg(feature = "json")]
impl Convert for serde_json::Value {
    fn from_input(input: &str) -> Result<Self, ValidationError> {
        serde_json::from_str(input).map_err(|error| {
            ValidationError::new("not-json")
                .with("line", error.line().to_string())
                .with("column", error.column().to_string())
        })
    }

    fn to_input(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key<T: Convert>(input: &str) -> String {
        T::from_input(input)
            .err()
            .and_then(|error| error.key().map(str::to_owned))
            .unwrap_or_default()
    }

    #[test]
    fn integers_convert_and_say_why_they_do_not() {
        assert_eq!(i32::from_input("-42"), Ok(-42));
        assert_eq!(u8::from_input("+7"), Ok(7));
        assert_eq!(42_u64.to_input(), "42");

        assert_eq!(key::<u8>("x"), "not-an-integer");
        assert_eq!(key::<u8>("1.5"), "not-an-integer");
        assert_eq!(key::<u8>("-"), "not-an-integer");
        let large = u8::from_input("300").unwrap_err();
        assert_eq!(
            (large.key(), large.args().clone()),
            (Some("too-large"), crate::Args::new().with("max", "255"))
        );
        let small = u32::from_input("-1").unwrap_err();
        assert_eq!(
            (small.key(), small.args().clone()),
            (Some("too-small"), crate::Args::new().with("min", "0"))
        );
        assert_eq!(key::<i128>("-99999999999999999999999999999999999999999"), "too-small");
    }

    #[test]
    fn floats_must_be_finite() {
        assert_eq!(f64::from_input("2e3"), Ok(2000.0));
        assert_eq!(key::<f64>("inf"), "not-a-number");
        assert_eq!(key::<f32>("NaN"), "not-a-number");
        assert_eq!(key::<f64>("1,5"), "not-a-number");
    }

    #[test]
    fn options_and_texts_take_empty_input() {
        assert_eq!(String::empty(), Some(String::new()));
        assert_eq!(Option::<u32>::empty(), Some(None));
        assert_eq!(u32::empty(), None);
        assert_eq!(Option::<u32>::from_input("5"), Ok(Some(5)));
        assert_eq!(Some(5_u32).to_input(), "5");
        assert_eq!(None::<u32>.to_input(), "");
    }

    #[test]
    fn booleans_are_true_and_false() {
        for value in [true, false] {
            assert_eq!(bool::from_input(&value.to_input()), Ok(value));
        }
        assert_eq!((true.to_input(), false.to_input()), ("true".into(), "false".into()));
        for refused in ["yes", "1", "on", "True", "TRUE", " true"] {
            assert_eq!(key::<bool>(refused), "not-a-boolean", "{refused}");
        }
        assert_eq!(bool::empty(), None);
        assert_eq!(Option::<bool>::from_input("false"), Ok(Some(false)));
    }

    #[test]
    fn a_character_is_exactly_one() {
        for value in ['a', 'ñ', '€', '🦀', ' ', '<'] {
            assert_eq!(char::from_input(&value.to_input()), Ok(value));
        }
        for refused in ["", "ab", "a ", "e\u{301}"] {
            assert_eq!(key::<char>(refused), "not-a-character", "{refused}");
        }
        assert_eq!(char::empty(), None);
    }

    #[cfg(feature = "decimal")]
    #[test]
    fn decimals_keep_their_scale() {
        let amount = rust_decimal::Decimal::from_input("1234.50").unwrap();

        assert_eq!(amount.to_input(), "1234.50");
        assert_eq!(key::<rust_decimal::Decimal>("12,5"), "not-a-number");
    }

    #[cfg(feature = "chrono")]
    #[test]
    fn dates_and_times_are_those_of_html_inputs() {
        use chrono::{NaiveDate, NaiveDateTime, NaiveTime};

        let date = NaiveDate::from_input("2026-12-31").unwrap();
        assert_eq!(date, NaiveDate::from_ymd_opt(2026, 12, 31).unwrap());
        assert_eq!(date.to_input(), "2026-12-31");
        assert_eq!(key::<NaiveDate>("31/12/2026"), "not-a-date");
        assert_eq!(key::<NaiveDate>("2026-02-30"), "not-a-date");

        assert_eq!(NaiveTime::from_input("14:30").unwrap().to_input(), "14:30");
        assert_eq!(NaiveTime::from_input("14:30:15").unwrap().to_input(), "14:30:15");
        assert_eq!(key::<NaiveTime>("25:00"), "not-a-time");

        let moment = NaiveDateTime::from_input("2026-12-31T14:30").unwrap();
        assert_eq!(moment.to_input(), "2026-12-31T14:30");
        assert_eq!(
            NaiveDateTime::from_input("2026-12-31 14:30:05").unwrap().to_input(),
            "2026-12-31T14:30:05"
        );
        assert_eq!(key::<NaiveDateTime>("2026-12-31"), "not-a-date-time");
    }

    #[cfg(feature = "chrono")]
    #[test]
    fn a_year_is_one_of_four_digits_that_reads_back() {
        use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};

        for year in ["+12026", "0000", "-0001", "+262142"] {
            assert_eq!(key::<NaiveDate>(&format!("{year}-12-31")), "not-a-date", "{year}");
            assert_eq!(
                key::<NaiveDateTime>(&format!("{year}-12-31T14:30")),
                "not-a-date-time",
                "{year}"
            );
        }
        for moment in ["9999-12-31T23:59:59-01:00", "0001-01-01T00:00:00+01:00"] {
            assert_eq!(key::<DateTime<Utc>>(moment), "not-a-date-time", "{moment}");
        }
        for day in ["0001-01-01", "9999-12-31"] {
            assert_eq!(NaiveDate::from_input(day).unwrap().to_input(), day);
        }
        for moment in ["0001-01-01T00:00:00Z", "9999-12-31T23:59:59Z"] {
            assert_eq!(DateTime::<Utc>::from_input(moment).unwrap().to_input(), moment);
        }
    }

    /// The argument `name` of `error`.
    fn arg(error: &ValidationError, name: &str) -> Option<crate::Arg> {
        error
            .args()
            .iter()
            .find(|(given, _)| *given == name)
            .map(|(_, value)| value.clone())
    }

    #[test]
    fn the_errors_give_an_example_of_what_they_take() {
        let example = |error: ValidationError| arg(&error, "example");

        assert_eq!(example(u8::from_input("x").unwrap_err()), Some("1234".into()));
        assert_eq!(example(f64::from_input("x").unwrap_err()), Some("1234.56".into()));
    }

    /// The localized converters (#244), in the conventions of each locale.
    #[cfg(feature = "formats")]
    mod in_a_locale {
        use super::*;

        fn locale(tag: &str) -> Language {
            Language::parse(tag).unwrap()
        }

        fn read<T: Convert>(input: &str, tag: &str) -> Option<T> {
            T::from_text(input, &locale(tag)).ok()
        }

        fn refusal<T: Convert>(input: &str, tag: &str) -> (String, Option<crate::Arg>) {
            let error = T::from_text(input, &locale(tag)).err().expect("a refusal");
            (error.key().unwrap_or_default().to_owned(), arg(&error, "example"))
        }

        #[cfg(feature = "decimal")]
        #[test]
        fn a_number_is_read_strictly_in_the_locale_s_convention() {
            use rust_decimal::Decimal;

            let number = |text: &str| Some(text.parse::<Decimal>().unwrap());
            for (tag, input, expected) in [
                ("en", "1234.5", number("1234.5")),
                ("en", "1,234.50", number("1234.50")),
                ("en", "1,234,567", number("1234567")),
                ("en", "-1,234.5", number("-1234.5")),
                ("en", "+5", number("5")),
                ("en", ".5", number("0.5")),
                ("en", "1.234", number("1.234")),
                ("en", " 12 ", number("12")),
                // A group separator alone, with three digits after it, is a fraction in the other convention.
                ("en", "1,234", None),
                ("en", "12,345", None),
                ("en", "1234,5", None),
                ("en", "12,34.5", None),
                ("en", "1,2345", None),
                ("en", "1 234", None),
                ("en", "1e3", None),
                ("en", "1.2.3", None),
                ("en", "12.", None),
                ("en", "- 5", None),
                ("en", "5 €", None),
                ("es", "1234,5", number("1234.5")),
                ("es", "1.234,50", number("1234.50")),
                ("es", "1.234.567", number("1234567")),
                ("es", "-0,5", number("-0.5")),
                ("es", "1.234", None),
                ("es", "1234.5", None),
                ("es", "12.34", None),
                ("es", "1,234", number("1.234")),
                ("es", "1,234.50", None),
                ("es-PA", "1,234.50", number("1234.50")),
                ("es-PA", "1234,5", None),
                ("es-PA", "1,234", None),
                ("es-PA", "1.234", number("1.234")),
                ("fr", "1 234,5", number("1234.5")),
                ("fr", "1\u{a0}234,5", number("1234.5")),
                ("fr", "1\u{202f}234,5", number("1234.5")),
                ("fr", "1 234", number("1234")),
                ("fr", "1234.5", None),
                ("fr", "1.234,5", None),
                ("fr", "1,234", number("1.234")),
                ("de", "1.234,5", number("1234.5")),
                ("de", "1,5", number("1.5")),
                ("de", "1.5", None),
                ("de-CH", "1'234.5", number("1234.5")),
                ("de-CH", "1\u{2019}234.5", number("1234.5")),
                ("de-CH", "1,5", None),
                ("de-CH", "1.234", number("1.234")),
                ("de-CH", "1,234.50", None),
                ("de-CH", "1.234,50", None),
                ("en-IN", "12,34,567.5", number("1234567.5")),
                ("en-IN", "1,234,567", None),
                // At most 64 digits, and 256 bytes of input: more is refused, never truncated.
                ("en", "1".repeat(28).as_str(), number(&"1".repeat(28))),
                ("en", "1".repeat(65).as_str(), None),
                ("en", format!("0.{}", "1".repeat(100_000)).as_str(), None),
                ("fr", format!("1{}", " 000".repeat(100)).as_str(), None),
            ] {
                assert_eq!(read::<Decimal>(input, tag), expected, "{input:?} in {tag}");
            }
        }

        #[test]
        fn a_number_has_at_most_64_digits_and_its_input_256_bytes() {
            use crate::format::input::read_number;

            let english = locale("en");
            assert_eq!(read_number(&"1".repeat(64), &english), Some("1".repeat(64)));
            assert_eq!(read_number(&"1".repeat(65), &english), None);
            assert_eq!(read_number(&format!("{}.5", "1".repeat(64)), &english), None);
            assert_eq!(
                read_number(&format!("1{}", ",000".repeat(21)), &english),
                Some(format!("1{}", "000".repeat(21)))
            );
            assert_eq!(read_number(&format!("{}1", " ".repeat(256)), &english), None);
            assert_eq!(
                refusal::<u64>(&"9".repeat(100_000), "en"),
                ("not-an-integer".into(), Some("1234".into()))
            );
        }

        #[cfg(feature = "decimal")]
        #[test]
        fn a_number_shows_without_groups_and_reads_back() {
            use rust_decimal::Decimal;

            let total = Decimal::new(123_450, 2);
            for (tag, shown) in [
                ("en", "1234.50"),
                ("es", "1234,50"),
                ("es-PA", "1234.50"),
                ("fr", "1234,50"),
                ("de", "1234,50"),
                ("de-CH", "1234.50"),
                ("ar-EG", "\u{661}\u{662}\u{663}\u{664}\u{66b}\u{665}\u{660}"),
            ] {
                assert_eq!(total.to_text(&locale(tag)), shown, "in {tag}");
                assert_eq!(read::<Decimal>(shown, tag), Some(total), "in {tag}");
            }
            assert_eq!(Some(total).to_text(&locale("es")), "1234,50");
            assert_eq!(None::<Decimal>.to_text(&locale("es")), "");
            assert_eq!(read::<Option<Decimal>>("0,5", "es"), Some(Some(Decimal::new(5, 1))));
            assert_eq!(
                refusal::<Decimal>("1.5", "es"),
                ("not-a-number".into(), Some("1234,56".into()))
            );
            assert_eq!(
                refusal::<Decimal>("x", "en"),
                ("not-a-number".into(), Some("1234.56".into()))
            );
        }

        #[test]
        fn an_integer_and_a_float_read_in_the_locale() {
            assert_eq!(read::<u32>("1,234,567", "en"), Some(1_234_567));
            assert_eq!(read::<u32>("1.234.567", "es"), Some(1_234_567));
            assert_eq!(read::<i32>("-42", "fr"), Some(-42));
            assert_eq!(
                refusal::<u32>("12,5", "es"),
                ("not-an-integer".into(), Some("1234".into()))
            );
            let large = u8::from_text("1.000.000", &locale("es")).unwrap_err();
            assert_eq!(
                (large.key(), arg(&large, "max")),
                (Some("too-large"), Some("255".into()))
            );
            assert_eq!(1_234_567_u32.to_text(&locale("en")), "1234567");
            assert_eq!(1234_u32.to_text(&locale("ar-EG")), "\u{661}\u{662}\u{663}\u{664}");

            assert_eq!(read::<f64>("0,5", "es"), Some(0.5));
            assert_eq!(read::<f64>("1,234.25", "en"), Some(1234.25));
            assert_eq!(0.1_f64.to_text(&locale("es")), "0,1");
            assert_eq!(1e21_f64.to_text(&locale("en")), "1000000000000000000000");
        }

        #[cfg(feature = "chrono")]
        #[test]
        fn a_date_is_read_in_the_locale_s_numbers_with_its_year_in_full_or_as_iso_writes_it() {
            use chrono::NaiveDate;

            let day = |year, month, day| NaiveDate::from_ymd_opt(year, month, day);
            for (tag, input, expected) in [
                ("en", "12/31/2026", day(2026, 12, 31)),
                ("en", "2/1/2027", day(2027, 2, 1)),
                ("en", "02/01/2027", day(2027, 2, 1)),
                ("en", "2026-12-31", day(2026, 12, 31)),
                ("en", "31/12/2026", None),
                ("en", "12/31/26", None),
                ("en", "12-31-2026", None),
                ("en", "2/30/2027", None),
                ("en", "December 31, 2026", None),
                ("es", "31/12/2026", day(2026, 12, 31)),
                ("es", "1/2/2027", day(2027, 2, 1)),
                ("es-PA", "12/31/2026", day(2026, 12, 31)),
                ("de", "31.12.2026", day(2026, 12, 31)),
                ("de", "31/12/2026", None),
                ("fr", "31/12/2026", day(2026, 12, 31)),
                ("ja", "2026/12/31", day(2026, 12, 31)),
                ("ko", "2026/12/31", day(2026, 12, 31)),
                ("fr-CA", "2026-12-31", day(2026, 12, 31)),
                ("nl", "31-12-2026", day(2026, 12, 31)),
            ] {
                assert_eq!(read::<NaiveDate>(input, tag), expected, "{input:?} in {tag}");
            }

            let last = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
            for (tag, shown) in [
                ("en", "12/31/2026"),
                ("es", "31/12/2026"),
                ("de", "31.12.2026"),
                ("ja", "2026/12/31"),
                (
                    "ar-EG",
                    "\u{663}\u{661}\u{200f}/\u{661}\u{662}\u{200f}/\u{662}\u{660}\u{662}\u{666}",
                ),
            ] {
                assert_eq!(last.to_text(&locale(tag)), shown, "in {tag}");
                assert_eq!(read::<NaiveDate>(shown, tag), Some(last), "in {tag}");
            }
            assert_eq!(
                refusal::<NaiveDate>("12/31/2026", "es"),
                ("not-a-date".into(), Some("31/12/2026".into()))
            );
        }

        #[cfg(feature = "chrono")]
        #[test]
        fn what_a_field_shows_of_any_year_it_takes_reads_back() {
            use chrono::{NaiveDate, NaiveDateTime};

            for tag in ["en", "es", "de", "ja", "ar-EG", "th", "fa"] {
                for input in ["0001-01-01", "0026-12-31", "0987-12-31", "1000-01-01", "9999-12-31"] {
                    let date = NaiveDate::from_input(input).unwrap();
                    let shown = date.to_text(&locale(tag));
                    assert_eq!(read::<NaiveDate>(&shown, tag), Some(date), "{shown:?} in {tag}");
                    let moment = NaiveDateTime::from_input(&format!("{input}T14:30")).unwrap();
                    let shown = moment.to_text(&locale(tag));
                    assert_eq!(read::<NaiveDateTime>(&shown, tag), Some(moment), "{shown:?} in {tag}");
                }
                assert_eq!(read::<NaiveDate>("0000-12-31", tag), None, "in {tag}");
            }
        }

        #[cfg(feature = "chrono")]
        #[test]
        fn a_time_is_read_on_a_clock_of_24_hours_and_of_12_where_the_locale_has_one() {
            use chrono::NaiveTime;

            let time = |hour, minute, second| NaiveTime::from_hms_opt(hour, minute, second);
            for (tag, input, expected) in [
                ("en", "2:30 PM", time(14, 30, 0)),
                ("en", "2:30pm", time(14, 30, 0)),
                ("en", "2:30\u{202f}PM", time(14, 30, 0)),
                ("en", "12:00 AM", time(0, 0, 0)),
                ("en", "12:15 PM", time(12, 15, 0)),
                ("en", "14:30", time(14, 30, 0)),
                ("en", "2:30:05 PM", time(14, 30, 5)),
                ("en", "13:30 PM", None),
                ("en", "0:30 AM", None),
                ("en", "2:30 noon", None),
                ("en", "2:3", None),
                ("es", "14:30", time(14, 30, 0)),
                ("es", "9:05:30", time(9, 5, 30)),
                ("es", "2:30 p. m.", None),
                ("es", "24:00", None),
                ("es-PA", "2:30 p. m.", time(14, 30, 0)),
                ("es-PA", "2:30 pm", time(14, 30, 0)),
                ("es-PA", "9:30 a.m.", time(9, 30, 0)),
                ("fr-CA", "14 h 30", time(14, 30, 0)),
                ("fr-CA", "14:30", time(14, 30, 0)),
            ] {
                assert_eq!(read::<NaiveTime>(input, tag), expected, "{input:?} in {tag}");
            }

            for (tag, value, shown) in [
                ("en", time(14, 30, 0), "2:30\u{202f}PM"),
                ("en", time(14, 30, 5), "2:30:05\u{202f}PM"),
                ("es", time(14, 30, 0), "14:30"),
                ("es-PA", time(14, 30, 0), "2:30\u{202f}p.\u{202f}m."),
                ("fr-CA", time(14, 30, 0), "14 h 30"),
                ("ko", time(14, 30, 0), "\u{c624}\u{d6c4} 2:30"),
            ] {
                let value = value.unwrap();
                assert_eq!(value.to_text(&locale(tag)), shown, "in {tag}");
                assert_eq!(read::<NaiveTime>(shown, tag), Some(value), "in {tag}");
            }
            assert_eq!(
                refusal::<NaiveTime>("x", "es"),
                ("not-a-time".into(), Some("14:30".into()))
            );
        }

        #[cfg(feature = "chrono")]
        #[test]
        fn a_date_and_time_is_its_date_and_its_time() {
            use chrono::NaiveDateTime;

            let moment = NaiveDateTime::parse_from_str("2026-12-31 14:30", "%Y-%m-%d %H:%M").unwrap();
            for (tag, input) in [
                ("en", "12/31/2026, 2:30 PM"),
                ("en", "12/31/2026 14:30"),
                ("en", "2026-12-31T14:30"),
                ("es", "31/12/2026 14:30"),
                ("es", "31/12/2026, 14:30"),
                ("de", "31.12.2026 14:30"),
            ] {
                assert_eq!(read::<NaiveDateTime>(input, tag), Some(moment), "{input:?} in {tag}");
            }
            assert_eq!(read::<NaiveDateTime>("31/12/2026 14:30", "en"), None);
            assert_eq!(read::<NaiveDateTime>("31/12/2026", "es"), None);

            for (tag, shown) in [("en", "12/31/2026 2:30\u{202f}PM"), ("es", "31/12/2026 14:30")] {
                assert_eq!(moment.to_text(&locale(tag)), shown, "in {tag}");
                assert_eq!(read::<NaiveDateTime>(shown, tag), Some(moment), "in {tag}");
            }
            assert_eq!(
                refusal::<NaiveDateTime>("x", "de"),
                ("not-a-date-time".into(), Some("31.12.2026 14:30".into()))
            );
        }
    }

    #[cfg(feature = "chrono")]
    #[test]
    fn moments_are_those_of_rfc_3339_in_utc() {
        use chrono::{DateTime, Utc};

        let moment = DateTime::<Utc>::from_input("2026-12-31T15:30:00+01:00").unwrap();
        assert_eq!(moment.to_input(), "2026-12-31T14:30:00Z");
        assert_eq!(DateTime::<Utc>::from_input(&moment.to_input()), Ok(moment));
        assert_eq!(
            DateTime::<Utc>::from_input("2026-12-31T14:30:00.25Z")
                .unwrap()
                .to_input(),
            "2026-12-31T14:30:00.250Z"
        );
        assert_eq!(key::<DateTime<Utc>>("2026-12-31T14:30"), "not-a-date-time");
        assert_eq!(Option::<DateTime<Utc>>::empty(), Some(None));
    }

    #[cfg(feature = "uuid")]
    #[test]
    fn uuids_show_hyphenated_in_lower_case() {
        let id = uuid::Uuid::from_input("67E5504410B1426F9247BB680E5FE0C8").unwrap();
        assert_eq!(id.to_input(), "67e55044-10b1-426f-9247-bb680e5fe0c8");
        assert_eq!(uuid::Uuid::from_input(&id.to_input()), Ok(id));
        assert_eq!(key::<uuid::Uuid>("67e55044-10b1-426f-9247"), "not-a-uuid");
    }

    #[cfg(feature = "json")]
    #[test]
    fn json_must_parse_and_shows_indented() {
        let value = serde_json::Value::from_input(r#"{"a":[1,true]}"#).unwrap();
        assert_eq!(value.to_input(), "{\n  \"a\": [\n    1,\n    true\n  ]\n}");
        assert_eq!(serde_json::Value::from_input(&value.to_input()), Ok(value));

        let error = serde_json::Value::from_input("{\n  \"a\": }").unwrap_err();
        assert_eq!(
            (error.key(), error.args().clone()),
            (
                Some("not-json"),
                crate::Args::new().with("line", "2").with("column", "8")
            )
        );
        assert_eq!(serde_json::Value::empty(), None);
    }
}
