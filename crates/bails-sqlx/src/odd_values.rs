//! The values of a row of SQLite that are not as the type of their column writes them (#1252).

use std::str::FromStr;

use serde::{Deserialize, Serialize};
use sqlx::sqlite::{Sqlite, SqliteRow, SqliteValueRef};
use sqlx::{Decode, Row, TypeInfo, ValueRef};

/// The columns of a row of SQLite whose value a write of the record would change, though the user changed nothing: a
/// value of another type than the column's, which is read as none, and a date, a time or a document written in another
/// form than the driver's. A record keeps them, so that an edit leaves those the user did not change, with
/// [`Values::add_unless`](crate::records::Values::add_unless).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OddValues(Vec<(String, Option<String>)>);

impl OddValues {
    /// The value of `column` of `row`; none for a null, and for a value that is no `T`.
    pub fn read<T: Stored>(&mut self, row: &SqliteRow, column: &str) -> sqlx::Result<Option<T>> {
        let Some(value) = Held::of(row, column)? else {
            return Ok(None);
        };
        Ok(self.found(column, T::stored(&value)))
    }

    /// The value of `column` of `row` that its text reads as; none for a null, and for a text that is no `T`.
    pub fn parsed<T: FromStr + ToString>(&mut self, row: &SqliteRow, column: &str) -> sqlx::Result<Option<T>> {
        let Some(value) = Held::of(row, column)? else {
            return Ok(None);
        };
        let found = String::stored(&value).and_then(|(text, _)| {
            let value: T = text.parse().ok()?;
            let same = value.to_string() == text;
            Some((value, same))
        });
        Ok(self.found(column, found))
    }

    /// The value `found` in `column`, kept unless a write of it leaves the column as it is.
    fn found<T: ToString>(&mut self, column: &str, found: Option<(T, bool)>) -> Option<T> {
        let (value, same) = found.unzip();
        if same != Some(true) {
            self.0.push((column.to_owned(), value.as_ref().map(T::to_string)));
        }
        value
    }

    /// Whether `column` is to be left as it is: it held an odd value, and `value` is still what that was read as.
    pub fn keeps<T: ToString>(&self, column: &str, value: Option<&T>) -> bool {
        let odd = self.0.iter().find(|(name, _)| name == column);
        odd.is_some_and(|(_, read)| *read == value.map(T::to_string))
    }
}

/// A value as SQLite holds it, whatever its column.
#[derive(Debug)]
pub enum Held {
    /// An `INTEGER`.
    Whole(i64),
    /// A `REAL`.
    Fraction(f64),
    /// A `TEXT`.
    Text(String),
    /// A `BLOB`, or a text that is not UTF-8.
    Bytes,
}

impl Held {
    /// The value of `column` of `row`; none for a null.
    fn of(row: &SqliteRow, column: &str) -> sqlx::Result<Option<Self>> {
        let value = row.try_get_raw(column)?;
        if value.is_null() {
            return Ok(None);
        }
        let name = value.type_info().name().to_owned();
        Ok(Some(match name.as_str() {
            "INTEGER" => decoded(value).map_or(Self::Bytes, Self::Whole),
            "REAL" => decoded(value).map_or(Self::Bytes, Self::Fraction),
            "TEXT" => decoded(value).map_or(Self::Bytes, Self::Text),
            _ => Self::Bytes,
        }))
    }
}

fn decoded<'r, T: Decode<'r, Sqlite>>(value: SqliteValueRef<'r>) -> Option<T> {
    T::decode(value).ok()
}

/// A type [`OddValues`] reads a column as.
pub trait Stored: Sized + ToString {
    /// `held` as this type, and whether a write of it leaves the column as it is; none when it is no such value.
    fn stored(held: &Held) -> Option<(Self, bool)>;
}

impl Stored for i64 {
    fn stored(held: &Held) -> Option<(Self, bool)> {
        match held {
            Held::Whole(number) => Some((*number, true)),
            _ => None,
        }
    }
}

impl Stored for bool {
    fn stored(held: &Held) -> Option<(Self, bool)> {
        match held {
            Held::Whole(number @ (0 | 1)) => Some((*number == 1, true)),
            _ => None,
        }
    }
}

/// The whole numbers up to here are each a floating point one.
const EXACT: u64 = 1 << 53;

/// A column of `NUMERIC` affinity holds a number without a fraction as a whole one.
impl Stored for f64 {
    fn stored(held: &Held) -> Option<(Self, bool)> {
        match held {
            Held::Fraction(number) => Some((*number, true)),
            Held::Whole(number) if number.unsigned_abs() <= EXACT => Some((*number as f64, true)),
            _ => None,
        }
    }
}

/// A column of `NUMERIC` affinity holds a text that reads as a number as that number, and so again when it is written.
impl Stored for String {
    fn stored(held: &Held) -> Option<(Self, bool)> {
        match held {
            Held::Text(text) => Some((text.clone(), true)),
            Held::Whole(number) => Some((number.to_string(), true)),
            Held::Fraction(number) => Some((number.to_string(), true)),
            Held::Bytes => None,
        }
    }
}

#[cfg(feature = "chrono")]
mod dates {
    use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, SecondsFormat, Utc};

    use super::{Held, Stored};

    /// The offsets and the forms a time may have after its seconds or minutes, as SQLite reads them.
    const TIMES: [&str; 2] = ["%H:%M:%S%.f", "%H:%M"];

    fn text(held: &Held) -> Option<&str> {
        match held {
            Held::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The day `text` starts with, and what follows it and a space or a `T`.
    fn day(text: &str) -> Option<(NaiveDate, &str)> {
        let (day, rest) = text.split_at_checked(10)?;
        let day = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
        match rest.strip_prefix([' ', 'T']) {
            Some(rest) => Some((day, rest)),
            None => rest.is_empty().then_some((day, rest)),
        }
    }

    /// The time `text` is, and its offset from UTC in seconds, if it has one.
    fn time(text: &str) -> Option<(NaiveTime, Option<i64>)> {
        let (time, offset) = match text.strip_suffix(['Z', 'z']) {
            Some(time) => (time, Some(0)),
            None => match text.rfind(['+', '-']) {
                Some(at) => {
                    let (hours, minutes) = text[at + 1..].split_once(':')?;
                    let (hours, minutes): (u8, u8) = (hours.parse().ok()?, minutes.parse().ok()?);
                    let seconds = i64::from(hours) * 3600 + i64::from(minutes) * 60;
                    let sign = if text[at..].starts_with('-') { -1 } else { 1 };
                    (&text[..at], Some(sign * seconds))
                }
                None => (text, None),
            },
        };
        let time = time.trim_end();
        let time = TIMES
            .iter()
            .find_map(|form| NaiveTime::parse_from_str(time, form).ok())?;
        Some((time, offset))
    }

    /// The day and the time `text` is, a day alone at its start, and its offset.
    fn moment(text: &str) -> Option<(NaiveDateTime, Option<i64>)> {
        let (day, rest) = day(text)?;
        if rest.is_empty() {
            return Some((day.and_time(NaiveTime::MIN), None));
        }
        let (time, offset) = time(rest)?;
        Some((day.and_time(time), offset))
    }

    /// The day of a day and a time too, which is kept with it.
    impl Stored for NaiveDate {
        fn stored(held: &Held) -> Option<(Self, bool)> {
            let text = text(held)?;
            let (day, _) = day(text)?;
            Some((day, day.format("%F").to_string() == text))
        }
    }

    impl Stored for NaiveTime {
        fn stored(held: &Held) -> Option<(Self, bool)> {
            let text = text(held)?;
            let (time, _) = time(text)?;
            Some((time, time.format("%T%.f").to_string() == text))
        }
    }

    /// As its text has it, whatever its offset. A number may count seconds, milliseconds or days: it is none.
    impl Stored for NaiveDateTime {
        fn stored(held: &Held) -> Option<(Self, bool)> {
            let text = text(held)?;
            let (moment, _) = moment(text)?;
            Some((moment, moment.format("%F %T%.f").to_string() == text))
        }
    }

    /// In UTC if its text has no offset.
    impl Stored for DateTime<Utc> {
        fn stored(held: &Held) -> Option<(Self, bool)> {
            let text = text(held)?;
            let (moment, offset) = moment(text)?;
            let offset = chrono::TimeDelta::seconds(offset.unwrap_or_default());
            let moment = moment.checked_sub_signed(offset)?.and_utc();
            Some((moment, moment.to_rfc3339_opts(SecondsFormat::AutoSi, false) == text))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn read<T: Stored>(text: &str) -> Option<(String, bool)> {
            T::stored(&Held::Text(text.to_owned())).map(|(value, same)| (value.to_string(), same))
        }

        #[test]
        fn a_date_or_a_time_is_read_in_the_forms_of_sqlite() {
            let some = |text: &str, same| Some((text.to_owned(), same));
            assert_eq!(read::<NaiveDate>("2026-12-31"), some("2026-12-31", true));
            assert_eq!(read::<NaiveDate>("2026-12-31 10:00:00"), some("2026-12-31", false));
            assert_eq!(read::<NaiveDate>("31/12/2026"), None);
            assert_eq!(read::<NaiveDate>("2026-12-31x"), None);
            assert_eq!(read::<NaiveDate>("ññññññññññ"), None);
            assert_eq!(read::<NaiveTime>("10:30:05"), some("10:30:05", true));
            assert_eq!(read::<NaiveTime>("10:30"), some("10:30:00", false));
            for (text, same) in [
                ("2026-12-31 10:30:00", true),
                ("2026-12-31T10:30:00.000Z", false),
                ("2026-12-31T10:30:00+02:00", false),
                ("2026-12-31 10:30", false),
            ] {
                assert_eq!(read::<NaiveDateTime>(text), some("2026-12-31 10:30:00", same), "{text}");
            }
            assert_eq!(read::<NaiveDateTime>("2026-12-31"), some("2026-12-31 00:00:00", false));
            assert_eq!(read::<NaiveDateTime>("2026-12-31 late"), None);
            for (text, same) in [
                ("2026-12-31T10:30:00+00:00", true),
                ("2026-12-31 10:30:00", false),
                ("2026-12-31T12:30:00+02:00", false),
                ("2026-12-31T08:00:00-02:30", false),
            ] {
                assert_eq!(
                    read::<DateTime<Utc>>(text),
                    some("2026-12-31 10:30:00 UTC", same),
                    "{text}"
                );
            }
            assert!(NaiveDateTime::stored(&Held::Whole(1_767_177_000)).is_none());
        }
    }
}

#[cfg(test)]
mod tests {
    use sqlx::Connection;
    use sqlx::sqlite::SqliteConnection;

    use super::*;

    #[tokio::test]
    async fn a_value_of_another_type_is_none_and_kept_until_it_is_changed() {
        let mut connection = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        let row = sqlx::query(
            "select 5 as whole, 'five' as word, 2.5 as half, x'00' as bytes, null as empty, 2 as two, \
             9007199254740993 as large, '{\"a\":1}' as document, '[1, 2]' as spaced, '[1' as broken",
        )
        .fetch_one(&mut connection)
        .await
        .unwrap();
        let mut odd = OddValues::default();
        assert_eq!(odd.read::<i64>(&row, "whole").unwrap(), Some(5));
        assert_eq!(odd.read::<f64>(&row, "two").unwrap(), Some(2.0));
        assert_eq!(odd.read::<String>(&row, "half").unwrap().as_deref(), Some("2.5"));
        assert_eq!(odd.read::<i64>(&row, "empty").unwrap(), None);
        assert_eq!(
            odd.parsed::<serde_json::Value>(&row, "document").unwrap(),
            Some(serde_json::json!({ "a": 1 }))
        );
        assert_eq!(odd, OddValues::default(), "a write leaves them as they are");

        assert_eq!(odd.read::<i64>(&row, "word").unwrap(), None);
        assert_eq!(odd.read::<bool>(&row, "two").unwrap(), None);
        assert_eq!(odd.read::<f64>(&row, "large").unwrap(), None);
        assert_eq!(odd.read::<String>(&row, "bytes").unwrap(), None);
        assert_eq!(odd.parsed::<serde_json::Value>(&row, "broken").unwrap(), None);
        for column in ["word", "two", "large", "bytes", "broken"] {
            assert!(odd.keeps::<i64>(column, None), "{column}");
            assert!(!odd.keeps(column, Some(&1)), "{column}");
        }
        assert!(!odd.keeps::<i64>("empty", None));
        let spaced = odd.parsed::<serde_json::Value>(&row, "spaced").unwrap();
        assert!(odd.keeps("spaced", spaced.as_ref()));
        assert!(!odd.keeps("spaced", Some(&serde_json::json!([1]))));
        assert!(!odd.keeps::<serde_json::Value>("spaced", None));
        assert!(odd.read::<i64>(&row, "missing").is_err());
    }
}
