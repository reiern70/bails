//! How the cells of the tables show a value: in the language and the region of the request, a moment on the clock of the
//! user's zone.

use bails::format::{Date, DateStyle, DateTime, Number, TimeStyle};
use bails::{Language, current};
use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike, Utc};

/// A value a cell shows.
pub trait Shown {
    /// Its text; empty for none.
    fn shown(&self) -> String;
}

impl<T: Shown> Shown for Option<T> {
    fn shown(&self) -> String {
        self.as_ref().map(Shown::shown).unwrap_or_default()
    }
}

/// `format` in the request's locale, or `plain` when it cannot be written so.
fn localized(format: impl FnOnce(&Language) -> Option<String>, plain: impl ToString) -> String {
    current::locale()
        .and_then(|locale| format(&locale))
        .unwrap_or_else(|| plain.to_string())
}

/// The two digits of a date or a time.
fn small(number: u32) -> u8 {
    u8::try_from(number).unwrap_or_default()
}

impl Shown for rust_decimal::Decimal {
    fn shown(&self) -> String {
        localized(|locale| Number::decimal(&self.to_string())?.format(locale).ok(), self)
    }
}

/// As its digits, which a browser's numbers do not all hold.
impl Shown for i64 {
    fn shown(&self) -> String {
        self.to_string()
    }
}

impl Shown for f64 {
    fn shown(&self) -> String {
        localized(|locale| Number::decimal(&self.to_string())?.format(locale).ok(), self)
    }
}

impl Shown for f32 {
    fn shown(&self) -> String {
        localized(|locale| Number::decimal(&self.to_string())?.format(locale).ok(), self)
    }
}

impl Shown for bool {
    fn shown(&self) -> String {
        crate::layout::text(if *self { "yes" } else { "no" })
    }
}

impl Shown for NaiveDate {
    fn shown(&self) -> String {
        let date = Date::new(self.year(), small(self.month()), small(self.day()));
        localized(|locale| date?.style(DateStyle::Medium).format(locale).ok(), self)
    }
}

impl Shown for NaiveDateTime {
    fn shown(&self) -> String {
        let moment = DateTime::new(
            self.year(),
            small(self.month()),
            small(self.day()),
            small(self.hour()),
            small(self.minute()),
            small(self.second()),
        );
        localized(
            |locale| {
                moment?
                    .date_style(DateStyle::Medium)
                    .time_style(TimeStyle::Medium)
                    .format(locale)
                    .ok()
            },
            self,
        )
    }
}

impl Shown for chrono::DateTime<Utc> {
    fn shown(&self) -> String {
        self.with_timezone(&crate::zone()).naive_local().shown()
    }
}

/// The moment `text` writes as PostgreSQL does, `2026-12-31 14:30:00.5+00`, as a cell shows it; `text` when it is none.
pub fn moment(text: &str) -> String {
    chrono::DateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.f%#z")
        .map_or_else(|_| text.to_owned(), |moment| moment.with_timezone(&Utc).shown())
}
