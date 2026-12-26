//! How the cells of the tables show a value: in the language and the region of the request, a moment on the clock of the
//! user's zone; and what the tables' exports hold of it.

use antilia_widgets::table::ExportValue;
use bails::format::{Date, DateStyle, DateTime, Number, TimeStyle};
use bails::{Language, current};
use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike, Utc};
use rust_decimal::prelude::ToPrimitive;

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

/// The size of a value of so many `bytes`, as a cell shows it: `512 B`, `1.5 KB`; empty for none.
pub fn size(bytes: Option<i64>) -> String {
    let Some(bytes) = bytes else {
        return String::new();
    };
    let units = ["KB", "MB", "GB"];
    let Some(unit) = (0..units.len()).rev().find(|unit| bytes >= 1024_i64.pow(*unit as u32 + 1)) else {
        return format!("{bytes} B");
    };
    let size = bytes as f64 / 1024_f64.powi(unit as i32 + 1);
    format!("{} {}", ((size * 10.0).round() / 10.0).shown(), units[unit])
}

/// A value an export holds as a number, a date or a time, which its JSON is not.
pub trait Exported {
    /// Its value in the export.
    fn exported(&self) -> ExportValue;
}

impl<T: Exported> Exported for Option<T> {
    fn exported(&self) -> ExportValue {
        self.as_ref().map_or(ExportValue::Empty, Exported::exported)
    }
}

/// As a number, or as its digits when it has more than a number of a spreadsheet keeps.
impl Exported for rust_decimal::Decimal {
    fn exported(&self) -> ExportValue {
        let digits = self.mantissa().unsigned_abs();
        match self.to_f64() {
            Some(number) if digits < 1_000_000_000_000_000 => ExportValue::Number(number),
            _ => ExportValue::Text(self.to_string()),
        }
    }
}

/// As its shortest digits, not those a wider number adds.
impl Exported for f32 {
    fn exported(&self) -> ExportValue {
        ExportValue::Number(self.to_string().parse().unwrap_or_else(|_| f64::from(*self)))
    }
}

impl Exported for NaiveDate {
    fn exported(&self) -> ExportValue {
        ExportValue::Date {
            year: self.year(),
            month: small(self.month()),
            day: small(self.day()),
        }
    }
}

impl Exported for NaiveDateTime {
    fn exported(&self) -> ExportValue {
        ExportValue::DateTime {
            year: self.year(),
            month: small(self.month()),
            day: small(self.day()),
            hour: small(self.hour()),
            minute: small(self.minute()),
            second: small(self.second()),
        }
    }
}

/// On the clock of the user's zone, as the cells show it.
impl Exported for chrono::DateTime<Utc> {
    fn exported(&self) -> ExportValue {
        self.with_timezone(&crate::zone()).naive_local().exported()
    }
}
