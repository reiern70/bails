//! The values of a `TIME` column of MySQL and MariaDB (#1532).

use std::fmt;
use std::str::FromStr;

use bails::form::{Convert, ValidationError};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sqlx::encode::IsNull;
use sqlx::error::BoxDynError;
use sqlx::mysql::types::{MySqlTime, MySqlTimeError};
use sqlx::mysql::{MySqlTypeInfo, MySqlValueRef};
use sqlx::{Decode, Encode, Type};

const SECOND: u64 = 1_000_000;
const MINUTE: u64 = 60 * SECOND;
const HOUR: u64 = 60 * MINUTE;

/// A value of a `TIME` column of MySQL or MariaDB, which holds a time of day, or a time of less than 839 hours, also a
/// negative one: `chrono::NaiveTime` reads only the first.
///
/// ```
/// use bails_sqlx::TimeSpan;
///
/// let span: TimeSpan = "-100:30".parse()?;
/// assert_eq!(span.to_string(), "-100:30:00");
/// # Ok::<(), bails_sqlx::NotATimeSpan>(())
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimeSpan(i64);

impl TimeSpan {
    /// The span of `microseconds`; `None` when it is 839 hours or more, either way.
    pub fn from_microseconds(microseconds: i64) -> Option<Self> {
        (microseconds.unsigned_abs() < 839 * HOUR).then_some(Self(microseconds))
    }

    /// Its length in microseconds, negative when the span is.
    pub fn microseconds(self) -> i64 {
        self.0
    }

    /// The span of these parts, each in its range.
    fn of(negative: bool, hours: u64, minutes: u64, seconds: u64, microseconds: u64) -> Option<Self> {
        if hours > 838 || minutes > 59 || seconds > 59 || microseconds >= SECOND {
            return None;
        }
        let length = i64::try_from(hours * HOUR + minutes * MINUTE + seconds * SECOND + microseconds).ok()?;
        Some(Self(if negative { -length } else { length }))
    }

    /// Its hours, minutes, seconds and microseconds, without its sign.
    fn parts(self) -> (u64, u64, u64, u64) {
        let length = self.0.unsigned_abs();
        (
            length / HOUR,
            length % HOUR / MINUTE,
            length % MINUTE / SECOND,
            length % SECOND,
        )
    }
}

/// As the database writes it, `-100:30:00`, with a fraction of 3 or 6 digits if it has one.
impl fmt::Display for TimeSpan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (hours, minutes, seconds, micros) = self.parts();
        let sign = if self.0 < 0 { "-" } else { "" };
        write!(f, "{sign}{hours:02}:{minutes:02}:{seconds:02}")?;
        match micros {
            0 => Ok(()),
            whole if whole % 1000 == 0 => write!(f, ".{:03}", whole / 1000),
            _ => write!(f, ".{micros:06}"),
        }
    }
}

/// The error of a text that is not a [`TimeSpan`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotATimeSpan;

impl fmt::Display for NotATimeSpan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a time of less than 839 hours, as 14:30 or -100:30:15.5")
    }
}

impl std::error::Error for NotATimeSpan {}

/// Hours and minutes, with seconds and up to six digits of their fraction if any: `14:30`, `-100:30:15.5`.
impl FromStr for TimeSpan {
    type Err = NotATimeSpan;

    fn from_str(text: &str) -> Result<Self, NotATimeSpan> {
        let number = |text: &str, most: usize| -> Option<u64> {
            let digits = (1..=most).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
            digits.then(|| text.parse().ok())?
        };
        let read = || {
            let (negative, text) = match text.strip_prefix('-') {
                Some(rest) => (true, rest),
                None => (false, text),
            };
            let (hours, rest) = text.split_once(':')?;
            let (minutes, rest) = rest.split_once(':').map_or((rest, None), |(m, s)| (m, Some(s)));
            let (seconds, micros) = match rest {
                None => (0, 0),
                Some(rest) => match rest.split_once('.') {
                    None => (number(rest, 2)?, 0),
                    Some((seconds, fraction)) => {
                        number(fraction, 6)?;
                        (number(seconds, 2)?, number(&format!("{fraction:0<6}"), 6)?)
                    }
                },
            };
            Self::of(negative, number(hours, 3)?, number(minutes, 2)?, seconds, micros)
        };
        read().ok_or(NotATimeSpan)
    }
}

/// Its text, `14:30`, or `14:30:15` when it has seconds: `not-a-time` when it is none.
impl Convert for TimeSpan {
    fn from_input(input: &str) -> Result<Self, ValidationError> {
        input
            .parse()
            .map_err(|_| ValidationError::new("not-a-time").with("example", "14:30"))
    }

    fn to_input(&self) -> String {
        let text = self.to_string();
        match text.strip_suffix(":00") {
            Some(short) => short.to_owned(),
            None => text,
        }
    }
}

/// As its text.
impl Serialize for TimeSpan {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for TimeSpan {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

impl Type<sqlx::MySql> for TimeSpan {
    fn type_info() -> MySqlTypeInfo {
        MySqlTime::type_info()
    }

    fn compatible(ty: &MySqlTypeInfo) -> bool {
        MySqlTime::compatible(ty)
    }
}

impl<'r> Decode<'r, sqlx::MySql> for TimeSpan {
    fn decode(value: MySqlValueRef<'r>) -> Result<Self, BoxDynError> {
        let (sign, hours, minutes, seconds, micros) = match MySqlTime::decode(value) {
            Ok(time) => (
                time.sign(),
                time.hours(),
                time.minutes(),
                time.seconds(),
                time.microseconds(),
            ),
            // MariaDB's last second has a fraction, which `MySqlTime` refuses.
            Err(error) => match error.downcast_ref() {
                Some(MySqlTimeError::SubsecondExcess { sign, microseconds, .. }) => (*sign, 838, 59, 59, *microseconds),
                _ => return Err(error),
            },
        };
        Self::of(
            sign.is_negative(),
            hours.into(),
            minutes.into(),
            seconds.into(),
            micros.into(),
        )
        .ok_or_else(|| NotATimeSpan.into())
    }
}

/// As the binary protocol has it: how many bytes follow, the sign, the days, the hours, the minutes, the seconds and,
/// unless they are 0, the microseconds.
impl Encode<'_, sqlx::MySql> for TimeSpan {
    fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
        if self.0 == 0 {
            buf.push(0);
            return Ok(IsNull::No);
        }
        let (hours, minutes, seconds, micros) = self.parts();
        buf.push(if micros == 0 { 8 } else { 12 });
        buf.push(u8::from(self.0 < 0));
        buf.extend(u32::try_from(hours / 24)?.to_le_bytes());
        for part in [hours % 24, minutes, seconds] {
            buf.push(u8::try_from(part)?);
        }
        if micros != 0 {
            buf.extend(u32::try_from(micros)?.to_le_bytes());
        }
        Ok(IsNull::No)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_is_read_from_its_text_and_written_as_it() {
        for (text, written, input) in [
            ("14:30", "14:30:00", "14:30"),
            ("9:05:07", "09:05:07", "09:05:07"),
            ("100:00:00", "100:00:00", "100:00"),
            ("-00:00:01", "-00:00:01", "-00:00:01"),
            ("-00:00", "00:00:00", "00:00"),
            ("00:00:00.5", "00:00:00.500", "00:00:00.500"),
            ("-838:59:59.000007", "-838:59:59.000007", "-838:59:59.000007"),
        ] {
            let span: TimeSpan = text.parse().unwrap();
            assert_eq!(span.to_string(), written);
            assert_eq!(span.to_input(), input);
            assert_eq!(TimeSpan::from_input(input).unwrap(), span);
            assert_eq!(TimeSpan::from_microseconds(span.microseconds()), Some(span));
            let json = serde_json::to_string(&span).unwrap();
            assert_eq!(json, format!("\"{written}\""));
            assert_eq!(serde_json::from_str::<TimeSpan>(&json).unwrap(), span);
        }
        for text in [
            "",
            "-",
            "14",
            "839:00",
            "1:60",
            "1:00:60",
            "+1:00",
            "1:-1",
            "--1:00",
            "1:00:00.",
            "1:00:00.1234567",
            "1:00:00:00",
            "1:00 ",
            "٣:00",
        ] {
            assert_eq!(text.parse::<TimeSpan>(), Err(NotATimeSpan), "{text:?}");
        }
        assert!("-1:00".parse::<TimeSpan>().unwrap() < TimeSpan::default());
        assert_eq!(TimeSpan::from_microseconds(i64::MIN), None);
    }
}
