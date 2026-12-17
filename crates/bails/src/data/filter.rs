//! Filters of records (#869): a text searched in several columns, and a criterion per column, by the column's type.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The most characters of a text a filter keeps: the searched text, a contained text, a value, a referenced key.
pub const MAX_CHARS: usize = 256;
/// The most values of [`Criterion::AnyOf`].
pub const MAX_VALUES: usize = 64;
/// The most criteria of [`Filters`].
pub const MAX_CRITERIA: usize = 64;
/// The most characters of a criterion's key.
pub const MAX_KEY_CHARS: usize = 64;

/// What keeps records out: a text searched in the columns a provider searches, and at most one [`Criterion`] for each
/// column, keyed as the provider names it. A record is kept when it has the text and meets every criterion.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Filters {
    text: String,
    criteria: BTreeMap<String, Criterion>,
}

impl Filters {
    /// No text, no criterion: every record kept.
    pub fn new() -> Self {
        Self::default()
    }

    /// The searched text, trimmed; empty when there is none.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Searches `text`, trimmed and cut to [`MAX_CHARS`] characters.
    pub fn set_text(&mut self, text: &str) {
        self.text = capped(text.trim());
    }

    /// The same filters, searching `text`.
    pub fn with_text(mut self, text: &str) -> Self {
        self.set_text(text);
        self
    }

    /// The criterion of the column `key`, if it has one.
    pub fn criterion(&self, key: &str) -> Option<&Criterion> {
        self.criteria.get(key)
    }

    /// Every criterion with its column's key, in the order of the keys.
    pub fn criteria(&self) -> impl Iterator<Item = (&str, &Criterion)> {
        self.criteria.iter().map(|(key, criterion)| (key.as_str(), criterion))
    }

    /// Sets the criterion of the column `key`, or takes it away with `None` or a criterion that keeps every record.
    /// Returns whether it was kept: not for a key that is empty or longer than [`MAX_KEY_CHARS`], nor for a new key
    /// past [`MAX_CRITERIA`].
    pub fn set(&mut self, key: &str, criterion: Option<Criterion>) -> bool {
        if key.is_empty() || key.chars().count() > MAX_KEY_CHARS {
            return false;
        }
        match criterion.filter(|criterion| !criterion.keeps_all()) {
            None => {
                self.criteria.remove(key);
                true
            }
            Some(criterion) => {
                if !self.criteria.contains_key(key) && self.criteria.len() >= MAX_CRITERIA {
                    return false;
                }
                self.criteria.insert(key.to_owned(), criterion);
                true
            }
        }
    }

    /// The same filters, with `criterion` for the column `key`, as [`set`](Self::set) keeps it.
    pub fn with(mut self, key: &str, criterion: Criterion) -> Self {
        self.set(key, Some(criterion));
        self
    }

    /// Whether they keep every record: no text, no criterion.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty() && self.criteria.is_empty()
    }
}

impl From<&str> for Filters {
    fn from(text: &str) -> Self {
        Self::new().with_text(text)
    }
}

impl From<String> for Filters {
    fn from(text: String) -> Self {
        Self::from(text.as_str())
    }
}

/// A filter with a searched text, which a screen's search field sets: a [`String`], the text alone, or [`Filters`].
pub trait Searched: Clone + Default + Send + Sync + 'static {
    /// Searches `text`, trimmed, keeping the rest of the filter.
    fn search(&mut self, text: &str);

    /// The same filter, which also keeps only the records `criterion` keeps in the column `key`, as a group of a
    /// [`Grouping`](super::Grouping) does; `None` for a filter of no columns.
    fn narrowed(&self, _key: &str, _criterion: &Criterion) -> Option<Self> {
        None
    }
}

impl Searched for String {
    fn search(&mut self, text: &str) {
        text.trim().clone_into(self);
    }
}

impl Searched for Filters {
    fn search(&mut self, text: &str) {
        self.set_text(text);
    }

    /// Dates within the days of both criteria, as those of a month within a filter of some of its days; the other
    /// criteria of a group keep some of the records the column's own keeps, and take its place.
    fn narrowed(&self, key: &str, criterion: &Criterion) -> Option<Self> {
        let both = match (self.criterion(key), criterion) {
            (Some(Criterion::Dates(from, to)), Criterion::Dates(first, last)) => Criterion::Dates(
                from.clone().max(first.clone()),
                match (to, last) {
                    (Some(to), Some(last)) => Some(to.clone().min(last.clone())),
                    (to, last) => to.clone().or_else(|| last.clone()),
                },
            ),
            _ => criterion.clone(),
        };
        let mut narrowed = self.clone();
        narrowed.set(key, Some(both)).then_some(narrowed)
    }
}

/// What one column of a kept record holds, by the column's type.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Criterion {
    /// A text that holds this one, whatever its case.
    Contains(String),
    /// A number at least the first, if there is one, and at most the second, if there is one.
    Between(Option<Number>, Option<Number>),
    /// A date or a moment on the first day or after, if there is one, and on the second day or before, if there is one.
    Dates(Option<Date>, Option<Date>),
    /// One of these values, as text, such as the values of an enum.
    AnyOf(Vec<String>),
    /// Yes or no.
    Is(bool),
    /// The key, as text, of the row it refers to.
    Refers(String),
}

impl Criterion {
    /// Holds `text`, trimmed and cut to [`MAX_CHARS`] characters.
    pub fn contains(text: &str) -> Self {
        Self::Contains(capped(text.trim()))
    }

    /// One of `values`, each cut to [`MAX_CHARS`] characters, at most [`MAX_VALUES`] of them, without repeats.
    pub fn any_of<'a>(values: impl IntoIterator<Item = &'a str>) -> Self {
        let mut kept: Vec<String> = Vec::new();
        for value in values {
            let value = capped(value);
            if !kept.contains(&value) {
                kept.push(value);
            }
            if kept.len() == MAX_VALUES {
                break;
            }
        }
        Self::AnyOf(kept)
    }

    /// Refers to the row whose key is `key`, trimmed and cut to [`MAX_CHARS`] characters.
    pub fn refers(key: &str) -> Self {
        Self::Refers(capped(key.trim()))
    }

    /// The same criterion as its constructors make it, from one read from elsewhere, as a saved view (#882): texts
    /// trimmed and cut, values cut and counted, days and numbers checked; `None` for a day or a number none writes.
    pub fn checked(&self) -> Option<Self> {
        let number = |number: &Option<Number>| match number {
            Some(Number::Fraction(fraction)) if !fraction.is_finite() => Err(()),
            other => Ok(*other),
        };
        let day = |day: &Option<Date>| match day {
            Some(day) => Date::parse(&day.0).map(Some).ok_or(()),
            None => Ok(None),
        };
        Some(match self {
            Self::Contains(text) => Self::contains(text),
            Self::Between(from, to) => Self::Between(number(from).ok()?, number(to).ok()?),
            Self::Dates(from, to) => Self::Dates(day(from).ok()?, day(to).ok()?),
            Self::AnyOf(values) => Self::any_of(values.iter().map(String::as_str)),
            Self::Is(yes) => Self::Is(*yes),
            Self::Refers(key) => Self::refers(key),
        })
    }

    /// Whether it keeps every record: an empty text or key, a range without bounds. An empty
    /// [`AnyOf`](Self::AnyOf) keeps none.
    pub fn keeps_all(&self) -> bool {
        match self {
            Self::Contains(text) | Self::Refers(text) => text.is_empty(),
            Self::Between(from, to) => from.is_none() && to.is_none(),
            Self::Dates(from, to) => from.is_none() && to.is_none(),
            Self::AnyOf(_) | Self::Is(_) => false,
        }
    }
}

/// A finite number of a [`Criterion::Between`]: whole, or with a fraction.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Number {
    /// A whole number.
    Whole(i64),
    /// A number with a fraction, finite.
    Fraction(f64),
}

impl Number {
    /// The number `text` writes, trimmed, as a whole number when it is one; `None` for anything else, an infinity or
    /// not a number.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() || text.len() > 64 {
            return None;
        }
        if let Ok(whole) = text.parse::<i64>() {
            return Some(Self::Whole(whole));
        }
        let fraction = text.parse::<f64>().ok().filter(|n| n.is_finite())?;
        // Only digits, a sign, a point and an exponent: no "inf" nor "NaN".
        text.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'))
            .then_some(Self::Fraction(fraction))
    }
}

/// A day of a [`Criterion::Dates`], as `YYYY-MM-DD`, years 1 to 9999.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Date(String);

impl Date {
    /// The day `text` writes as `YYYY-MM-DD`, trimmed; `None` for anything else or a day the calendar has not.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let bytes = text.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return None;
        }
        let number = |range: std::ops::Range<usize>| -> Option<u32> {
            let part = &text[range];
            part.bytes().all(|b| b.is_ascii_digit()).then(|| part.parse().ok())?
        };
        let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => return None,
        };
        (year >= 1 && (1..=days).contains(&day)).then(|| Self(text.to_owned()))
    }

    /// The day as `YYYY-MM-DD`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// `text` cut to [`MAX_CHARS`] characters.
fn capped(text: &str) -> String {
    text.chars().take(MAX_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_criterion_that_keeps_all_is_taken_away() {
        let mut filters = Filters::new().with("name", Criterion::contains("ab"));
        assert!(filters.criterion("name").is_some());
        assert!(filters.set("name", Some(Criterion::contains("  "))));
        assert!(filters.criterion("name").is_none());
        assert!(filters.is_empty());
    }

    #[test]
    fn a_group_narrows_the_filters_its_days_within_theirs() {
        let day = |text: &str| Date::parse(text);
        let filters = Filters::new()
            .with_text("a")
            .with("day", Criterion::Dates(day("2026-01-10"), None))
            .with("kind", Criterion::contains("o"));
        let month = Criterion::Dates(day("2026-01-01"), day("2026-01-31"));
        let narrowed = filters.narrowed("day", &month).unwrap();
        assert_eq!(
            narrowed.criterion("day"),
            Some(&Criterion::Dates(day("2026-01-10"), day("2026-01-31")))
        );
        assert_eq!(narrowed.text(), "a");
        let narrowed = filters.narrowed("kind", &Criterion::any_of(["food"])).unwrap();
        assert_eq!(narrowed.criterion("kind"), Some(&Criterion::any_of(["food"])));
        assert_eq!("a".to_owned().narrowed("kind", &Criterion::Is(true)), None);
    }

    #[test]
    fn keys_and_criteria_are_capped() {
        let mut filters = Filters::new();
        assert!(!filters.set("", Some(Criterion::Is(true))));
        assert!(!filters.set(&"k".repeat(MAX_KEY_CHARS + 1), Some(Criterion::Is(true))));
        for n in 0..MAX_CRITERIA {
            assert!(filters.set(&format!("c{n}"), Some(Criterion::Is(true))));
        }
        assert!(!filters.set("one_more", Some(Criterion::Is(true))));
        assert!(filters.set("c0", Some(Criterion::Is(false))));
        assert_eq!(filters.criteria().count(), MAX_CRITERIA);
    }

    #[test]
    fn texts_and_values_are_capped() {
        let long = "x".repeat(MAX_CHARS + 10);
        assert_eq!(Filters::from(long.as_str()).text().chars().count(), MAX_CHARS);
        let many: Vec<String> = (0..MAX_VALUES + 5).map(|n| n.to_string()).collect();
        let Criterion::AnyOf(values) = Criterion::any_of(many.iter().map(String::as_str).chain(["0"])) else {
            unreachable!()
        };
        assert_eq!(values.len(), MAX_VALUES);
        assert_eq!(
            Criterion::any_of(["a", "a", "b"]),
            Criterion::AnyOf(vec!["a".into(), "b".into()])
        );
    }

    #[test]
    fn numbers_are_whole_or_finite_fractions() {
        assert_eq!(Number::parse(" 42 "), Some(Number::Whole(42)));
        assert_eq!(Number::parse("-1.5"), Some(Number::Fraction(-1.5)));
        assert_eq!(Number::parse("1e3"), Some(Number::Fraction(1000.0)));
        for refused in ["", "inf", "NaN", "1e999", "12abc", "0x10"] {
            assert_eq!(Number::parse(refused), None, "{refused}");
        }
    }

    #[test]
    fn dates_are_days_of_the_calendar() {
        assert_eq!(
            Date::parse("2024-02-29").map(|d| d.as_str().to_owned()),
            Some("2024-02-29".into())
        );
        for refused in [
            "2023-02-29",
            "1900-02-29",
            "2024-13-01",
            "2024-00-10",
            "0000-01-01",
            "2024-1-01",
            "24-01-01x",
        ] {
            assert_eq!(Date::parse(refused), None, "{refused}");
        }
        assert!(Date::parse("2000-02-29").is_some());
    }
}
