//! Converters: how the text a field is sent becomes a value, and how a value shows in a field.

use super::ValidationError;

/// A type a field can hold: read from the text the browser sends, and written back as the text the field shows.
///
/// Bails converts `String`, the integer types, `f32` and `f64`, `rust_decimal::Decimal` (feature `decimal`),
/// `chrono`'s `NaiveDate`, `NaiveTime` and `NaiveDateTime` (feature `chrono`), and an `Option` of any of them. The
/// texts are those of HTML's inputs, whatever the page's language: `1234.5`, `2026-12-31`, `14:30`,
/// `2026-12-31T14:30`. An application implements it for its own types, such as a phone number.
///
/// A text that does not convert is a field's error, never a panic: the field keeps the text and shows the error's
/// message.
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

/// Empty input is `None`; other input converts as `T` does.
impl<T: Convert> Convert for Option<T> {
    fn from_input(input: &str) -> Result<Self, ValidationError> {
        T::from_input(input).map(Some)
    }

    fn to_input(&self) -> String {
        self.as_ref().map(T::to_input).unwrap_or_default()
    }

    fn empty() -> Option<Self> {
        Some(None)
    }
}

/// An integer, `-42` or `+7`: `not-an-integer` when it is none, `too-small` or `too-large`, with the type's `$min` or
/// `$max`, when the type cannot hold it.
macro_rules! integers {
    ($($integer:ty),*) => {
        $(
            impl Convert for $integer {
                fn from_input(input: &str) -> Result<Self, ValidationError> {
                    input.parse::<$integer>().map_err(|_| {
                        out_of_range(input, <$integer>::MIN.to_string(), <$integer>::MAX.to_string())
                    })
                }

                fn to_input(&self) -> String {
                    self.to_string()
                }
            }
        )*
    };
}

integers!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

/// Why `input` does not fit an integer type from `min` to `max`.
fn out_of_range(input: &str, min: String, max: String) -> ValidationError {
    let digits = input.strip_prefix(['-', '+']).unwrap_or(input);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        ValidationError::new("not-an-integer")
    } else if input.starts_with('-') {
        ValidationError::new("too-small").with("min", min)
    } else {
        ValidationError::new("too-large").with("max", max)
    }
}

/// A number, `-1.5` or `2e3`: `not-a-number` when it is none, or is not finite.
macro_rules! floats {
    ($($float:ty),*) => {
        $(
            impl Convert for $float {
                fn from_input(input: &str) -> Result<Self, ValidationError> {
                    input
                        .parse::<$float>()
                        .ok()
                        .filter(|number| number.is_finite())
                        .ok_or_else(|| ValidationError::new("not-a-number"))
                }

                fn to_input(&self) -> String {
                    self.to_string()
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
            .map_err(|_| ValidationError::new("not-a-number"))
    }

    fn to_input(&self) -> String {
        self.to_string()
    }
}

/// A date, `2026-12-31`, as `<input type="date">` sends it: `not-a-date` when it is none.
#[cfg(feature = "chrono")]
impl Convert for chrono::NaiveDate {
    fn from_input(input: &str) -> Result<Self, ValidationError> {
        chrono::NaiveDate::parse_from_str(input, "%Y-%m-%d").map_err(|_| ValidationError::new("not-a-date"))
    }

    fn to_input(&self) -> String {
        self.format("%Y-%m-%d").to_string()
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
            .ok_or_else(|| ValidationError::new("not-a-time"))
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
}

/// A date and a time, `2026-12-31T14:30`, as `<input type="datetime-local">` sends it: `not-a-date-time` when it is
/// none. It shows without seconds when they are 0.
#[cfg(feature = "chrono")]
impl Convert for chrono::NaiveDateTime {
    fn from_input(input: &str) -> Result<Self, ValidationError> {
        let (date, time) = input
            .split_once(['T', ' '])
            .ok_or_else(|| ValidationError::new("not-a-date-time"))?;
        let date = chrono::NaiveDate::from_input(date).map_err(|_| ValidationError::new("not-a-date-time"))?;
        let time = chrono::NaiveTime::from_input(time).map_err(|_| ValidationError::new("not-a-date-time"))?;
        Ok(date.and_time(time))
    }

    fn to_input(&self) -> String {
        format!("{}T{}", self.date().to_input(), self.time().to_input())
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
}
