//! Numbers, amounts and dates written as the request's language and region write them (#244): `1,234.50` in English,
//! `1.234,50` in German, `1 234,50` in French, `31/12/2026` in Spain and `12/31/2026` in Panama, as Wicket's
//! converters write a value in the session's locale.
//!
//! # The locale of a request
//!
//! A request's texts are in one of the application's languages, [`RenderContext::language`]: `es` for a browser that
//! asks for `es-PA`. Its numbers and dates are written in its *locale*, [`RenderContext::locale`]: the same language,
//! with the region the user chose or the browser asks for, `es-PA`, whose numbers are written `1,234.50` where Spain
//! writes `1234,50`:
//!
//! - a language the user chose with a region, kept in the session
//!   ([`EventContext::set_language`](crate::EventContext::set_language)), `es-PA`, when its language is the request's;
//! - else the first range of the request's `Accept-Language` that is of the request's language and names a region:
//!   `es-PA` of `es-PA,es;q=0.9`;
//! - else the request's language alone, `es`; and an application's language that names a region already, `pt-BR`,
//!   keeps it.
//!
//! # In texts
//!
//! The Fluent texts write them with the functions `NUMBER` and `DATETIME`, whose options are those of Fluent, and of
//! the browsers' `Intl`:
//!
//! ```ftl
//! items = { NUMBER($count) } items
//! price = Price: { NUMBER($price, style: "currency", currency: "USD") }
//! share = { NUMBER($share, style: "percent", maximumFractionDigits: 1) } of the votes
//! due = Due on { DATETIME($day, dateStyle: "long") }
//! pickup = Pickup at { DATETIME($when, timeStyle: "short") }
//! ```
//!
//! | `NUMBER` option | Values |
//! |---|---|
//! | `style` | `"decimal"`, the default; `"percent"`, which writes 0.25 as 25 %; `"currency"`, an amount of `currency` |
//! | `currency` | the ISO 4217 code of the currency, `"USD"`, `"EUR"`: needed by, and only with, `style: "currency"` |
//! | `currencyDisplay` | `"symbol"`, the default, `$` or `US$` as the region writes it; `"code"`, `USD`; `"name"`, US dollars |
//! | `useGrouping` | `"true"`, the default, the region's group separators; `"false"`, none |
//! | `minimumIntegerDigits` | 1 to 21: zeros before, `007` |
//! | `minimumFractionDigits`, `maximumFractionDigits` | 0 to 100: the digits after the decimal separator |
//! | `minimumSignificantDigits`, `maximumSignificantDigits` | 1 to 21: the digits that count, which win over the fraction's |
//! | `type` | `"cardinal"`, the default, or `"ordinal"`: the plural rules a selector of the number uses, `[one]` `[two]` |
//!
//! | `DATETIME` option | Values |
//! |---|---|
//! | `dateStyle` | `"short"`, 12/31/26; `"medium"`, Dec 31, 2026; `"long"`, December 31, 2026; `"full"`, with the weekday |
//! | `timeStyle` | `"short"`, 2:30 PM; `"medium"`, with the seconds. The longer styles name a time zone, which Bails' dates have not |
//! | `hour12` | `"true"`, a clock of 12 hours, or `"false"`, of 24; the region's when not given |
//!
//! The options are checked when the texts are read: a name or a value that is not one of these is a problem
//! [`TextsBuilder::build`](crate::TextsBuilder::build) reports, as a text that does not parse, and so is another
//! function. An amount of a currency has the currency's digits, 2 for the dollar and 0 for the yen: the fraction's and
//! the significant digits' options, and `useGrouping`, are not taken with `style: "currency"`. A value is rounded half
//! away from zero, as `Intl` rounds it.
//!
//! The arguments say what they are ([`Arg`](crate::Arg)):
//!
//! - **An integer or a float**, `3` or `1.5`, is written as it was, `{ $count }` of 1234 is `1234` in every language,
//!   so that a year or a number of an order is never `2,026`. `NUMBER($count)` writes it in the locale, `1,234`: a
//!   count people read is best written so. A float has at most 3 digits after the separator, unless its options say
//!   otherwise.
//! - **A decimal**, from a `rust_decimal::Decimal` (feature `decimal`) or [`Arg::decimal`](crate::Arg::decimal), is
//!   exact, never a float, and is written in the locale with no function: `{ $total }` of `1234.50` is `1,234.50` in
//!   English and `1234,50` in Spanish, with its scale. A decimal chooses no plural form, and a selector on it takes
//!   its default variant: a count is an integer.
//! - **A date**, from a `chrono::NaiveDate` (feature `chrono`) or [`Arg::date`](crate::Arg::date), and **a date and a
//!   time**, from a `chrono::NaiveDateTime` or [`Arg::date_time`](crate::Arg::date_time), with no time zone, are
//!   written in the locale with no function, as numbers with the year in full, `12/31/2026` and `31.12.2026`, and the
//!   time short, `12/31/2026, 2:30 PM`. `DATETIME` chooses another style; with `timeStyle` alone a date and time shows
//!   its time alone.
//! - **A moment**, from a `chrono::DateTime<Utc>`, is text, `2026-12-31T14:30:00Z`, in every language: which date and
//!   time it is depends on a time zone, which the texts do not know. [`Arg::in_zone`](crate::Arg::in_zone) gives them
//!   its date and time in one (#1872).
//!
//! # In code
//!
//! A [`Number`], a [`Date`], a [`Month`] or a [`DateTime`], of a moment [in a time zone](DateTime::in_zone) too, is
//! written in a locale with its `format`, and a [`Label`](crate::Label)
//! or an attribute shows one in the locale of each render:
//!
//! ```
//! use bails::format::{DateStyle, Number};
//! use bails::{ComponentExt, Container, Label, Language};
//! # #[derive(Default)] struct Order { total: rust_decimal::Decimal, day: chrono::NaiveDate }
//!
//! let total = Label::new(|order: &Order| Number::from(order.total).currency("USD"));
//! let day = Container::empty().set_attribute("title", |order: &Order| {
//!     bails::format::Date::from(order.day).style(DateStyle::Long)
//! });
//!
//! let panama = Language::parse("es-PA").unwrap();
//! # #[cfg(feature = "formats")]
//! assert_eq!(Number::from(1234.5).fraction_digits(2, 2).format(&panama).unwrap(), "1,234.50");
//! ```
//!
//! [`Language::first_day_of_week`](crate::Language::first_day_of_week) and
//! [`Language::uses_12_hours`](crate::Language::uses_12_hours) tell how a locale's calendar and clock go.
//!
//! # In fields
//!
//! A [`TextField`](crate::TextField) made [`localized`](crate::TextField::localized) shows its number, date or time as
//! the locale writes it, without group separators, and reads what the user types strictly in the locale's convention:
//! `1234,5` and `31/12/2026` in Spain. [`Convert`](crate::form::Convert) tells the rules.
//!
//! # The data
//!
//! With the feature `formats`, a default one, the data is that of the Unicode CLDR, compiled into the program by
//! ICU4X, for every language and region it has: a region it does not know writes as its language does, and a language
//! it does not know as the root locale, `1234.5` and `2026-12-31`. Amounts of a currency and percentages are written by
//! ICU4X's experimental formatters, whose API may change in a minor version of ICU4X; Bails pins the version it was
//! built with. Without the feature, the program is smaller, and numbers and dates are written plain, whatever the
//! locale: a decimal as it is, a date as `2026-12-31`, `NUMBER` and `DATETIME` the same, after their options are
//! checked.
//!
//! [`RenderContext::language`]: crate::RenderContext::language
//! [`RenderContext::locale`]: crate::RenderContext::locale

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Error, ErrorKind, Language, Result};

pub(crate) mod fluent;
#[cfg(feature = "formats")]
mod icu;
#[cfg(feature = "formats")]
pub(crate) mod input;
pub(crate) mod names;
#[cfg(not(feature = "formats"))]
mod plain;

#[cfg(feature = "formats")]
use icu as engine;
#[cfg(not(feature = "formats"))]
use plain as engine;

/// A number to write in a locale: an integer, a float or an exact decimal, with how to write it.
///
/// ```
/// use bails::Language;
/// use bails::format::Number;
///
/// let german = Language::parse("de").unwrap();
/// let total = Number::decimal("1234.5").unwrap().currency("EUR");
/// # #[cfg(feature = "formats")]
/// assert_eq!(total.format(&german).unwrap(), "1.234,50\u{a0}€");
/// ```
///
/// By default an integer and a decimal show all their digits, a decimal its scale, `1.50`, and a float at most 3
/// after the decimal separator, rounded half away from zero; the region's group separators are written. A percentage
/// shows 0.25 as 25 %, with no digits after the separator by default.
#[derive(Clone, Debug, PartialEq)]
pub struct Number {
    value: Value,
    options: NumberOptions,
}

/// The value of a [`Number`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    /// An exact decimal, or an integer, as text: `-1234.50`.
    Exact(String),
    /// A float, which shows at most 3 digits after the separator by default.
    Float(f64),
}

impl Number {
    /// The exact decimal `text`, `1234.50` or `-7`, with no exponent nor group separators; `None` when it is not one,
    /// or has more than 64 digits.
    pub fn decimal(text: &str) -> Option<Self> {
        is_decimal(text).then(|| Self::new(Value::Exact(text.to_owned())))
    }

    pub(crate) fn new(value: Value) -> Self {
        Self {
            value,
            options: NumberOptions::default(),
        }
    }

    /// The same number as an amount of `currency`, its ISO 4217 code, `USD` or `EUR`, shown with its symbol as the
    /// region writes it, with the currency's digits.
    pub fn currency(mut self, currency: &str) -> Self {
        self.options.style = Style::Currency;
        self.options.currency = Some(currency.to_ascii_uppercase());
        self
    }

    /// The same amount, with its currency shown as `display` says.
    pub fn currency_display(mut self, display: CurrencyDisplay) -> Self {
        self.options.currency_display = display;
        self
    }

    /// The same number as a percentage: 0.25 is 25 %.
    pub fn percent(mut self) -> Self {
        self.options.style = Style::Percent;
        self
    }

    /// The same number with at least `min` and at most `max` digits after the decimal separator.
    pub fn fraction_digits(mut self, min: u8, max: u8) -> Self {
        self.options.minimum_fraction_digits = Some(min);
        self.options.maximum_fraction_digits = Some(max);
        self
    }

    /// The same number with at least `min` and at most `max` significant digits, which win over the fraction's.
    pub fn significant_digits(mut self, min: u8, max: u8) -> Self {
        self.options.minimum_significant_digits = Some(min);
        self.options.maximum_significant_digits = Some(max);
        self
    }

    /// The same number with at least `digits` digits before the decimal separator: `007`.
    pub fn integer_digits(mut self, digits: u8) -> Self {
        self.options.minimum_integer_digits = Some(digits);
        self
    }

    /// The same number with the region's group separators, the default, or without them.
    pub fn grouping(mut self, grouping: bool) -> Self {
        self.options.grouping = grouping;
        self
    }

    /// The number written in `locale`. An error of kind [`Internal`](ErrorKind::Internal) when its options do not go
    /// together, as a currency that is not one, or a float that is not finite.
    pub fn format(&self, locale: &Language) -> Result<String> {
        self.options
            .checked()
            .and_then(|options| engine::number(&self.value, &options, locale))
            .map_err(|problem| Error::new(ErrorKind::Internal, format!("cannot format the number: {problem}")))
    }
}

macro_rules! exact_numbers {
    ($($number:ty),*) => {
        $(
            impl From<$number> for Number {
                fn from(number: $number) -> Self {
                    Self::new(Value::Exact(number.to_string()))
                }
            }
        )*
    };
}

exact_numbers!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

impl From<f64> for Number {
    fn from(number: f64) -> Self {
        Self::new(Value::Float(number))
    }
}

impl From<f32> for Number {
    fn from(number: f32) -> Self {
        Self::new(Value::Float(f64::from(number)))
    }
}

#[cfg(feature = "decimal")]
impl From<rust_decimal::Decimal> for Number {
    fn from(number: rust_decimal::Decimal) -> Self {
        Self::new(Value::Exact(number.to_string()))
    }
}

#[cfg(feature = "decimal")]
impl From<&rust_decimal::Decimal> for Number {
    fn from(number: &rust_decimal::Decimal) -> Self {
        Self::from(*number)
    }
}

/// How an amount shows its currency: `NUMBER`'s `currencyDisplay`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CurrencyDisplay {
    /// Its symbol, as the region writes it: `$`, `US$`, `€`.
    #[default]
    Symbol,
    /// Its ISO code: `USD`.
    Code,
    /// Its name, in the plural the amount takes: `US dollars`.
    Name,
}

/// How long a date is written: `DATETIME`'s `dateStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DateStyle {
    /// With the weekday: `Thursday, December 31, 2026`.
    Full,
    /// With the month's name: `December 31, 2026`.
    Long,
    /// With the month's name short: `Dec 31, 2026`.
    Medium,
    /// In numbers, the year short: `12/31/26`.
    Short,
}

/// How long a time is written: `DATETIME`'s `timeStyle`. The longer styles of `Intl` name a time zone, which Bails'
/// dates have not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TimeStyle {
    /// With the seconds: `2:30:05 PM`.
    Medium,
    /// Without the seconds: `2:30 PM`.
    Short,
}

/// A date to write in a locale, with no time zone; see the [module](self).
///
/// ```
/// use bails::Language;
/// use bails::format::{Date, DateStyle};
///
/// let day = Date::new(2026, 12, 31).unwrap();
/// let spanish = Language::parse("es").unwrap();
/// # #[cfg(feature = "formats")] {
/// assert_eq!(day.format(&spanish).unwrap(), "31/12/2026");
/// assert_eq!(day.style(DateStyle::Long).format(&spanish).unwrap(), "31 de diciembre de 2026");
/// # }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Date {
    day: Day,
    style: Option<DateStyle>,
}

impl Date {
    /// The day `day` of the month `month`, 1 to 12, of `year`; `None` when there is no such day.
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        Day::new(year, month, day).map(|day| Self { day, style: None })
    }

    /// The same date written in `style`; in numbers with the year in full by default, `12/31/2026`.
    pub fn style(mut self, style: DateStyle) -> Self {
        self.style = Some(style);
        self
    }

    #[cfg(feature = "chrono")]
    pub(crate) fn moment(&self) -> Moment {
        Moment::Date(self.day)
    }

    /// The date written in `locale`.
    pub fn format(&self, locale: &Language) -> Result<String> {
        let options = DateOptions {
            date_style: self.style,
            ..DateOptions::default()
        };
        engine::moment(&Moment::Date(self.day), &options, locale)
            .map_err(|problem| Error::new(ErrorKind::Internal, format!("cannot format the date: {problem}")))
    }
}

#[cfg(feature = "chrono")]
impl From<chrono::NaiveDate> for Date {
    fn from(date: chrono::NaiveDate) -> Self {
        Self {
            day: Day::of(date),
            style: None,
        }
    }
}

/// A month with its year to write in a locale (#1872), as the title of a calendar: `December 2026`, `diciembre de 2026`.
///
/// ```
/// use bails::Language;
/// use bails::format::Month;
///
/// let month = Month::new(2026, 12).unwrap();
/// # #[cfg(feature = "formats")] {
/// assert_eq!(month.format(&Language::parse("en").unwrap()).unwrap(), "December 2026");
/// assert_eq!(month.format(&Language::parse("es").unwrap()).unwrap(), "diciembre de 2026");
/// # }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Month(Day);

impl Month {
    /// The month `month`, 1 to 12, of `year`; `None` when there is no such month.
    pub fn new(year: i32, month: u8) -> Option<Self> {
        Day::new(year, month, 1).map(Self)
    }

    /// The month and its year written in `locale`; `2026-12` without the feature `formats`.
    pub fn format(&self, locale: &Language) -> Result<String> {
        engine::month(&self.0, locale)
            .map_err(|problem| Error::new(ErrorKind::Internal, format!("cannot format the month: {problem}")))
    }
}

/// The month of a date.
#[cfg(feature = "chrono")]
impl From<chrono::NaiveDate> for Month {
    fn from(date: chrono::NaiveDate) -> Self {
        Self(Day {
            day: 1,
            ..Day::of(date)
        })
    }
}

/// A date and a time to write in a locale, with no time zone, or those of a moment [in one](Self::in_zone); see the
/// [module](self).
///
/// ```
/// use bails::Language;
/// use bails::format::{DateStyle, DateTime, TimeStyle};
///
/// let when = DateTime::new(2026, 12, 31, 14, 30, 0).unwrap();
/// let english = Language::parse("en").unwrap();
/// # #[cfg(feature = "formats")] {
/// assert_eq!(when.format(&english).unwrap(), "12/31/2026, 2:30\u{202f}PM");
/// assert_eq!(when.clone().time_style(TimeStyle::Short).format(&english).unwrap(), "2:30\u{202f}PM");
/// assert_eq!(when.date_style(DateStyle::Long).format(&english).unwrap(), "December 31, 2026");
/// # }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct DateTime {
    day: Day,
    time: Clock,
    options: DateOptions,
}

impl DateTime {
    /// The time `hour`:`minute`:`second`, 0 to 23, 59 and 59, of the day `day` of the month `month` of `year`; `None`
    /// when there is no such day or time.
    pub fn new(year: i32, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> Option<Self> {
        Some(Self {
            day: Day::new(year, month, day)?,
            time: Clock::new(hour, minute, second, 0)?,
            options: DateOptions::default(),
        })
    }

    /// The same date and time with the date written in `style`. With a date style and no time style, the date shows
    /// alone.
    pub fn date_style(mut self, style: DateStyle) -> Self {
        self.options.date_style = Some(style);
        self
    }

    /// The same date and time with the time written in `style`. With a time style and no date style, the time shows
    /// alone.
    pub fn time_style(mut self, style: TimeStyle) -> Self {
        self.options.time_style = Some(style);
        self
    }

    /// The same date and time on a clock of 12 hours, or of 24; the region's by default.
    pub fn hour12(mut self, hour12: bool) -> Self {
        self.options.hour12 = Some(hour12);
        self
    }

    pub(crate) fn moment(&self) -> Moment {
        Moment::DateTime(self.day, self.time)
    }

    /// The date and time written in `locale`: by default the date in numbers with the year in full, and the time
    /// short, `12/31/2026, 2:30 PM`.
    pub fn format(&self, locale: &Language) -> Result<String> {
        engine::moment(&Moment::DateTime(self.day, self.time), &self.options, locale).map_err(|problem| {
            Error::new(
                ErrorKind::Internal,
                format!("cannot format the date and time: {problem}"),
            )
        })
    }
}

#[cfg(feature = "chrono")]
impl DateTime {
    /// The date and the time of `moment` in `zone` (#1872): any `chrono::TimeZone`, as the `Tz` of the crate
    /// `chrono-tz`, which reads a name such as `America/Panama`, a user's or the browser's
    /// ([`ClientInfo::time_zone`](crate::client_info::ClientInfo::time_zone)).
    ///
    /// ```
    /// use bails::Label;
    /// use bails::format::DateTime;
    /// use chrono::{FixedOffset, Utc};
    ///
    /// struct Order {
    ///     placed: chrono::DateTime<Utc>,
    ///     zone: FixedOffset,
    /// }
    ///
    /// let placed = Label::new(|order: &Order| DateTime::in_zone(order.placed, &order.zone));
    /// # let _ = placed;
    /// ```
    pub fn in_zone<M: chrono::TimeZone, Z: chrono::TimeZone>(moment: chrono::DateTime<M>, zone: &Z) -> Self {
        local(moment, zone).into()
    }
}

/// The date and the time of `moment` in `zone`; in UTC when `chrono` cannot write it there, at the ends of its years.
#[cfg(feature = "chrono")]
pub(crate) fn local<M: chrono::TimeZone, Z: chrono::TimeZone>(
    moment: chrono::DateTime<M>,
    zone: &Z,
) -> chrono::NaiveDateTime {
    use chrono::Offset;
    let utc = moment.naive_utc();
    let offset = zone.offset_from_utc_datetime(&utc).fix();
    utc.checked_add_offset(offset).unwrap_or(utc)
}

#[cfg(feature = "chrono")]
impl From<chrono::NaiveDateTime> for DateTime {
    fn from(moment: chrono::NaiveDateTime) -> Self {
        Self {
            day: Day::of(moment.date()),
            time: Clock::of(moment.time()),
            options: DateOptions::default(),
        }
    }
}

/// How a locale names the months and the days and writes the dates of a calendar (#457), for a component that draws one.
///
/// The patterns are the CLDR's: letters such as `y`, `MM` and `EEEE` are fields, text between apostrophes is itself.
///
/// ```
/// use bails::Language;
/// use bails::format::CalendarTexts;
///
/// let japanese = CalendarTexts::of(&Language::parse("ja-JP").unwrap(), false).unwrap();
/// assert_eq!(japanese.months[11], "12月");
/// assert_eq!(japanese.date, "y/MM/dd");
/// ```
#[cfg(feature = "formats")]
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CalendarTexts {
    /// The months' names, from January.
    pub months: Vec<String>,
    /// The months' short names, from January.
    pub months_short: Vec<String>,
    /// The days' names, from Sunday.
    pub weekdays: Vec<String>,
    /// The days' short names, from Sunday.
    pub weekdays_short: Vec<String>,
    /// The word of the morning on a clock of 12 hours.
    pub am: String,
    /// The word of the afternoon on a clock of 12 hours.
    pub pm: String,
    /// The pattern of a date in numbers, with the year in full.
    pub date: String,
    /// The pattern of a date in numbers and a time.
    pub date_time: String,
    /// The pattern of a date in words, with its day of the week.
    pub full_date: String,
    /// The pattern of a month and its year in words.
    pub month: String,
}

#[cfg(feature = "formats")]
impl CalendarTexts {
    /// The texts of `locale`, on a clock of 12 hours when `hour12`, else of 24.
    pub fn of(locale: &Language, hour12: bool) -> Result<Self> {
        engine::calendar_texts(locale, hour12).map_err(|problem| {
            Error::new(
                ErrorKind::Internal,
                format!("the calendar of {locale} cannot be written: {problem}"),
            )
        })
    }
}

/// The first day of the week in `language`'s region, 0 for Sunday to 6 for Saturday.
pub(crate) fn first_day_of_week(language: &Language) -> u8 {
    engine::first_day_of_week(language)
}

/// Whether `language`'s region tells the time on a clock of 12 hours.
pub(crate) fn uses_12_hours(language: &Language) -> bool {
    engine::uses_12_hours(language)
}

/// A day of the proleptic Gregorian calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Day {
    pub(crate) year: i32,
    pub(crate) month: u8,
    pub(crate) day: u8,
}

impl Day {
    /// The day `day` of the month `month` of `year`; `None` when there is none such.
    pub(crate) fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => return None,
        };
        (1..=days).contains(&day).then_some(Self { year, month, day })
    }

    #[cfg(feature = "chrono")]
    fn of(date: chrono::NaiveDate) -> Self {
        use chrono::Datelike;
        // A month is 1 to 12 and a day 1 to 31: they fit.
        Self {
            year: date.year(),
            month: date.month() as u8,
            day: date.day() as u8,
        }
    }

    /// The day as ISO 8601 writes it: `2026-12-31`, `+10000-01-01`, `-0001-01-01`.
    pub(crate) fn iso(&self) -> String {
        let year = match self.year {
            0..=9999 => format!("{:04}", self.year),
            year if year < 0 => format!("-{:04}", year.unsigned_abs()),
            year => format!("+{year}"),
        };
        format!("{year}-{:02}-{:02}", self.month, self.day)
    }

    /// The day ISO 8601 text writes, as [`iso`](Self::iso) writes it.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (sign, rest) = match text.as_bytes().first()? {
            b'-' => (-1, &text[1..]),
            b'+' => (1, &text[1..]),
            _ => (1, text),
        };
        let mut parts = rest.split('-');
        let year: i32 = digits(parts.next()?)?;
        let month = digits(parts.next()?)?;
        let day = digits(parts.next()?)?;
        if parts.next().is_some() {
            return None;
        }
        Self::new(sign * year, month, day)
    }
}

/// A time of a day, to the nanosecond.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Clock {
    pub(crate) hour: u8,
    pub(crate) minute: u8,
    pub(crate) second: u8,
    pub(crate) nanosecond: u32,
}

impl Clock {
    fn new(hour: u8, minute: u8, second: u8, nanosecond: u32) -> Option<Self> {
        (hour < 24 && minute < 60 && second < 60 && nanosecond < 1_000_000_000).then_some(Self {
            hour,
            minute,
            second,
            nanosecond,
        })
    }

    #[cfg(feature = "chrono")]
    fn of(time: chrono::NaiveTime) -> Self {
        use chrono::Timelike;
        // A leap second, chrono's nanoseconds past 999,999,999, shows as the second before it ends.
        Self {
            hour: time.hour() as u8,
            minute: time.minute() as u8,
            second: time.second() as u8,
            nanosecond: time.nanosecond().min(999_999_999),
        }
    }

    /// The time as ISO 8601 writes it: `14:30:05`, `14:30:05.25`.
    fn iso(&self) -> String {
        let time = format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second);
        if self.nanosecond == 0 {
            time
        } else {
            let fraction = format!("{:09}", self.nanosecond);
            format!("{time}.{}", fraction.trim_end_matches('0'))
        }
    }

    /// The time ISO 8601 text writes, as [`iso`](Self::iso) writes it.
    fn parse(text: &str) -> Option<Self> {
        let (time, fraction) = text.split_once('.').unwrap_or((text, ""));
        let mut parts = time.split(':');
        let hour = digits(parts.next()?)?;
        let minute = digits(parts.next()?)?;
        let second = digits(parts.next()?)?;
        if parts.next().is_some() || fraction.len() > 9 || (text.contains('.') && fraction.is_empty()) {
            return None;
        }
        let nanosecond = if fraction.is_empty() {
            0
        } else {
            let padded = format!("{fraction:0<9}");
            digits(&padded)?
        };
        Self::new(hour, minute, second, nanosecond)
    }
}

/// The number the ASCII digits `text` write, with no sign; `None` when it is not one.
fn digits<T: std::str::FromStr>(text: &str) -> Option<T> {
    (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// A date, or a date and a time, to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Moment {
    Date(Day),
    DateTime(Day, Clock),
}

impl Moment {
    /// The moment as ISO 8601 writes it: `2026-12-31`, `2026-12-31T14:30:05`.
    pub(crate) fn iso(&self) -> String {
        match self {
            Self::Date(day) => day.iso(),
            Self::DateTime(day, time) => format!("{}T{}", day.iso(), time.iso()),
        }
    }

    /// The moment ISO 8601 text writes, as [`iso`](Self::iso) writes it.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text.split_once('T') {
            Some((day, time)) => Some(Self::DateTime(Day::parse(day)?, Clock::parse(time)?)),
            None => Day::parse(text).map(Self::Date),
        }
    }
}

/// Whether `text` is an exact decimal: an optional sign, digits, and digits after a `.`.
pub(crate) fn is_decimal(text: &str) -> bool {
    let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text);
    let (integer, fraction) = unsigned.split_once('.').unwrap_or((unsigned, "0"));
    let all_digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let digits = unsigned.len() - usize::from(unsigned.contains('.'));
    all_digits(integer) && all_digits(fraction) && digits <= MAX_DIGITS
}

/// The most digits an exact decimal has, before and after its point together: more than any integer type, 39 for a
/// `u128`, and a `rust_decimal::Decimal`, 29, hold. A longer one is no decimal, so the text a user types, through a
/// localized field (#244), never makes Bails format, or store, a number of a hundred thousand digits.
pub(crate) const MAX_DIGITS: usize = 64;

/// How a number is written: the options of `NUMBER`, or of a [`Number`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NumberOptions {
    pub(crate) style: Style,
    pub(crate) currency: Option<String>,
    pub(crate) currency_display: CurrencyDisplay,
    pub(crate) grouping: bool,
    pub(crate) minimum_integer_digits: Option<u8>,
    pub(crate) minimum_fraction_digits: Option<u8>,
    pub(crate) maximum_fraction_digits: Option<u8>,
    pub(crate) minimum_significant_digits: Option<u8>,
    pub(crate) maximum_significant_digits: Option<u8>,
    /// Whether a selector of the number takes the ordinal plural rules: `[one]` of 1st, `[two]` of 2nd.
    pub(crate) ordinal: bool,
}

impl Default for NumberOptions {
    fn default() -> Self {
        Self {
            style: Style::Decimal,
            currency: None,
            currency_display: CurrencyDisplay::Symbol,
            grouping: true,
            minimum_integer_digits: None,
            minimum_fraction_digits: None,
            maximum_fraction_digits: None,
            minimum_significant_digits: None,
            maximum_significant_digits: None,
            ordinal: false,
        }
    }
}

/// The style of a number: `NUMBER`'s `style`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style {
    Decimal,
    Percent,
    Currency,
}

/// The value of an option of `NUMBER` or `DATETIME` as a text writes it: a string or a number literal.
#[derive(Clone, Copy, Debug)]
pub(crate) enum OptionValue<'a> {
    Text(&'a str),
    Number(f64),
}

impl fmt::Display for OptionValue<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(text) => write!(f, "\"{text}\""),
            Self::Number(number) => write!(f, "{number}"),
        }
    }
}

/// `value` as a text among `allowed`, for the option `name`.
fn choice<'v>(name: &str, value: OptionValue<'v>, allowed: &[&str]) -> std::result::Result<&'v str, String> {
    match value {
        OptionValue::Text(text) if allowed.contains(&text) => Ok(text),
        _ => {
            let allowed: Vec<String> = allowed.iter().map(|value| format!("\"{value}\"")).collect();
            Err(format!("`{name}` is {value}, which is none of {}", allowed.join(", ")))
        }
    }
}

/// `value` as a whole number from `min` to `max`, for the option `name`.
fn count(name: &str, value: OptionValue<'_>, min: u8, max: u8) -> std::result::Result<u8, String> {
    match value {
        OptionValue::Number(number) if number.fract() == 0.0 && (f64::from(min)..=f64::from(max)).contains(&number) => {
            // Checked to be a whole number from `min` to `max`, both a `u8`.
            Ok(number as u8)
        }
        _ => Err(format!(
            "`{name}` is {value}, which is not a whole number from {min} to {max}"
        )),
    }
}

impl NumberOptions {
    /// Sets the option `name` of `NUMBER` to `value`; an error that says why when there is no such option, or it
    /// cannot be `value`.
    pub(crate) fn set(&mut self, name: &str, value: OptionValue<'_>) -> std::result::Result<(), String> {
        match name {
            "style" => {
                self.style = match choice(name, value, &["decimal", "percent", "currency"])? {
                    "percent" => Style::Percent,
                    "currency" => Style::Currency,
                    _ => Style::Decimal,
                }
            }
            "currency" => match value {
                OptionValue::Text(code) if code.len() == 3 && code.bytes().all(|byte| byte.is_ascii_alphabetic()) => {
                    self.currency = Some(code.to_ascii_uppercase());
                }
                _ => {
                    return Err(format!(
                        "`currency` is {value}, which is not an ISO 4217 code, as \"USD\""
                    ));
                }
            },
            "currencyDisplay" => {
                self.currency_display = match choice(name, value, &["symbol", "code", "name"])? {
                    "code" => CurrencyDisplay::Code,
                    "name" => CurrencyDisplay::Name,
                    _ => CurrencyDisplay::Symbol,
                }
            }
            "useGrouping" => self.grouping = choice(name, value, &["true", "false"])? == "true",
            "minimumIntegerDigits" => self.minimum_integer_digits = Some(count(name, value, 1, 21)?),
            "minimumFractionDigits" => self.minimum_fraction_digits = Some(count(name, value, 0, 100)?),
            "maximumFractionDigits" => self.maximum_fraction_digits = Some(count(name, value, 0, 100)?),
            "minimumSignificantDigits" => self.minimum_significant_digits = Some(count(name, value, 1, 21)?),
            "maximumSignificantDigits" => self.maximum_significant_digits = Some(count(name, value, 1, 21)?),
            "type" => self.ordinal = choice(name, value, &["cardinal", "ordinal"])? == "ordinal",
            _ => {
                return Err(format!(
                    "`NUMBER` has no option `{name}`: it takes style, currency, currencyDisplay, useGrouping, \
                     minimumIntegerDigits, minimumFractionDigits, maximumFractionDigits, minimumSignificantDigits, \
                     maximumSignificantDigits and type"
                ));
            }
        }
        Ok(())
    }

    /// The options, when they go together: a currency with `style: "currency"` and only with it, no digits of the
    /// fraction nor significant ones with a currency, which has its own, nor more at least than at most.
    pub(crate) fn checked(&self) -> std::result::Result<Self, String> {
        match (self.style, &self.currency) {
            (Style::Currency, None) => return Err("`style: \"currency\"` needs a `currency`".to_owned()),
            (Style::Decimal | Style::Percent, Some(_)) => {
                return Err("`currency` goes only with `style: \"currency\"`".to_owned());
            }
            _ => {}
        }
        if self.style == Style::Currency
            && (self.minimum_fraction_digits.is_some()
                || self.maximum_fraction_digits.is_some()
                || self.minimum_significant_digits.is_some()
                || self.maximum_significant_digits.is_some()
                || !self.grouping)
        {
            return Err(
                "an amount of a currency has the currency's digits and the region's group separators: the \
                 options of the fraction's digits, of the significant digits and useGrouping do not go with it"
                    .to_owned(),
            );
        }
        let ordered = |min: Option<u8>, max: Option<u8>, what: &str| match (min, max) {
            (Some(min), Some(max)) if min > max => Err(format!(
                "the minimum of the {what} digits, {min}, is more than their maximum, {max}"
            )),
            _ => Ok(()),
        };
        ordered(self.minimum_fraction_digits, self.maximum_fraction_digits, "fraction's")?;
        ordered(
            self.minimum_significant_digits,
            self.maximum_significant_digits,
            "significant",
        )?;
        Ok(self.clone())
    }
}

/// How a date, or a date and a time, is written: the options of `DATETIME`, or of a [`Date`] or a [`DateTime`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DateOptions {
    pub(crate) date_style: Option<DateStyle>,
    pub(crate) time_style: Option<TimeStyle>,
    pub(crate) hour12: Option<bool>,
}

impl DateOptions {
    /// Sets the option `name` of `DATETIME` to `value`; an error that says why when there is no such option, or it
    /// cannot be `value`.
    pub(crate) fn set(&mut self, name: &str, value: OptionValue<'_>) -> std::result::Result<(), String> {
        match name {
            "dateStyle" => {
                self.date_style = Some(match choice(name, value, &["full", "long", "medium", "short"])? {
                    "full" => DateStyle::Full,
                    "long" => DateStyle::Long,
                    "medium" => DateStyle::Medium,
                    _ => DateStyle::Short,
                });
            }
            "timeStyle" => {
                self.time_style = Some(match value {
                    OptionValue::Text("full" | "long") => {
                        return Err(format!(
                            "`timeStyle` is {value}, which names a time zone, and Bails' dates and times have none: \
                             \"medium\" or \"short\""
                        ));
                    }
                    _ => match choice(name, value, &["medium", "short"])? {
                        "medium" => TimeStyle::Medium,
                        _ => TimeStyle::Short,
                    },
                });
            }
            "hour12" => self.hour12 = Some(choice(name, value, &["true", "false"])? == "true"),
            _ => {
                return Err(format!(
                    "`DATETIME` has no option `{name}`: it takes dateStyle, timeStyle and hour12"
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
