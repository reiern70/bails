//! The dates and moments a column holds as numbers (#1568).

use std::str::FromStr;

/// What the numbers of a column of dates or moments count, as libraries write them into SQLite, which has no type of its
/// own for either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counted {
    /// Seconds since 1970.
    Seconds,
    /// Milliseconds since 1970.
    Milliseconds,
    /// Julian days, a fraction of one for the time.
    JulianDays,
}

/// The name is none of a [`Counted`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotCounted;

/// By the names `seconds`, `milliseconds` and `julian_days`.
impl FromStr for Counted {
    type Err = NotCounted;

    fn from_str(name: &str) -> Result<Self, NotCounted> {
        match name {
            "seconds" => Ok(Self::Seconds),
            "milliseconds" => Ok(Self::Milliseconds),
            "julian_days" => Ok(Self::JulianDays),
            _ => Err(NotCounted),
        }
    }
}

#[cfg(all(feature = "sqlite", feature = "chrono"))]
pub use dates::{Count, Dated};

#[cfg(all(feature = "sqlite", feature = "chrono"))]
mod dates {
    use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, NaiveTime, Utc};
    use sqlx::encode::IsNull;
    use sqlx::error::BoxDynError;
    use sqlx::sqlite::{Sqlite, SqliteArgumentValue, SqliteTypeInfo};
    use sqlx::{Encode, Type};

    use super::Counted;
    use crate::{Held, Stored};

    /// The Julian day 1970 starts at.
    const EPOCH: f64 = 2_440_587.5;
    const DAY: f64 = 86_400.0;

    /// A date or a moment that a number may count, in UTC.
    pub trait Dated: Stored {
        /// It as a moment, the start of a day.
        fn moment(&self) -> NaiveDateTime;

        /// The one of `moment`.
        fn of(moment: NaiveDateTime) -> Self;
    }

    impl Dated for NaiveDate {
        fn moment(&self) -> NaiveDateTime {
            self.and_time(NaiveTime::MIN)
        }

        fn of(moment: NaiveDateTime) -> Self {
            moment.date()
        }
    }

    impl Dated for NaiveDateTime {
        fn moment(&self) -> NaiveDateTime {
            *self
        }

        fn of(moment: NaiveDateTime) -> Self {
            moment
        }
    }

    impl Dated for DateTime<Utc> {
        fn moment(&self) -> NaiveDateTime {
            self.naive_utc()
        }

        fn of(moment: NaiveDateTime) -> Self {
            moment.and_utc()
        }
    }

    /// The number that counts a date or a moment.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Count {
        /// A whole number.
        Whole(i64),
        /// A number with a fraction.
        Fraction(f64),
    }

    impl std::fmt::Display for Count {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Self::Whole(number) => number.fmt(f),
                Self::Fraction(number) => number.fmt(f),
            }
        }
    }

    impl Type<Sqlite> for Count {
        fn type_info() -> SqliteTypeInfo {
            <f64 as Type<Sqlite>>::type_info()
        }
    }

    impl<'q> Encode<'q, Sqlite> for Count {
        fn encode_by_ref(&self, arguments: &mut Vec<SqliteArgumentValue<'q>>) -> Result<IsNull, BoxDynError> {
            match self {
                Self::Whole(number) => Encode::<Sqlite>::encode_by_ref(number, arguments),
                Self::Fraction(number) => Encode::<Sqlite>::encode_by_ref(number, arguments),
            }
        }
    }

    impl Counted {
        /// The number that counts `value`.
        pub fn count<T: Dated>(self, value: &T) -> Count {
            let moment = value.moment().and_utc();
            let (seconds, rest) = (moment.timestamp(), moment.timestamp_subsec_nanos());
            let fraction = seconds as f64 + f64::from(rest) / 1e9;
            match self {
                Self::Seconds if rest == 0 => Count::Whole(seconds),
                Self::Seconds => Count::Fraction(fraction),
                Self::Milliseconds => Count::Whole(moment.timestamp_millis()),
                Self::JulianDays => Count::Fraction(fraction / DAY + EPOCH),
            }
        }

        /// The date or the moment, to the second, that `held` counts; none for what is no number, or counts none of the
        /// years 0 to 9999, as SQLite has them.
        pub fn read<T: Dated>(self, held: &Held) -> Option<T> {
            let seconds = match (self, held) {
                (Self::Seconds, Held::Whole(number)) => *number,
                (Self::Seconds, Held::Fraction(number)) => number.floor() as i64,
                (Self::Milliseconds, Held::Whole(number)) => number.div_euclid(1000),
                (Self::Milliseconds, Held::Fraction(number)) => (number / 1000.0).floor() as i64,
                (Self::JulianDays, Held::Whole(number)) => julian(*number as f64),
                (Self::JulianDays, Held::Fraction(number)) => julian(*number),
                (_, Held::Text(_) | Held::Bytes(_)) => return None,
            };
            let moment = DateTime::from_timestamp(seconds, 0)?.naive_utc();
            (0..=9999).contains(&moment.year()).then(|| T::of(moment))
        }
    }

    fn julian(days: f64) -> i64 {
        ((days - EPOCH) * DAY).round() as i64
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_number_counts_a_moment_and_back() {
            let moment: NaiveDateTime = "2026-12-31T10:30:05".parse().unwrap();
            for (form, held) in [
                (Counted::Seconds, Held::Whole(1_798_713_005)),
                (Counted::Seconds, Held::Fraction(1_798_713_005.75)),
                (Counted::Milliseconds, Held::Whole(1_798_713_005_750)),
                (Counted::JulianDays, Held::Fraction(2_461_405.937_557_870_4)),
            ] {
                assert_eq!(form.read::<NaiveDateTime>(&held), Some(moment), "{held:?}");
                assert_eq!(form.read::<NaiveDate>(&held), Some(moment.date()), "{held:?}");
                assert_eq!(form.read::<DateTime<Utc>>(&held), Some(moment.and_utc()), "{held:?}");
            }
            assert_eq!(Counted::Seconds.count(&moment), Count::Whole(1_798_713_005));
            assert_eq!(Counted::Milliseconds.count(&moment), Count::Whole(1_798_713_005_000));
            assert_eq!(
                Counted::JulianDays.count(&NaiveDate::from_ymd_opt(2000, 1, 1).unwrap()),
                Count::Fraction(2_451_544.5)
            );
            let half: NaiveDateTime = "1969-12-31T23:59:59.5".parse().unwrap();
            assert_eq!(Counted::Seconds.count(&half), Count::Fraction(-0.5));
            for (form, held) in [
                (Counted::Seconds, Held::Whole(i64::MAX)),
                (Counted::JulianDays, Held::Whole(0)),
                (Counted::Seconds, Held::Text("5".to_owned())),
            ] {
                assert_eq!(form.read::<NaiveDateTime>(&held), None, "{held:?}");
            }
        }
    }
}
