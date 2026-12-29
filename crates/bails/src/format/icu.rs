//! What writes numbers and dates with the feature `formats` (#244): ICU4X, with the CLDR data compiled in.

use fixed_decimal::{Decimal, SignedRoundingMode, UnsignedRoundingMode};
use icu_calendar::Gregorian;
use icu_calendar::types::Weekday;
use icu_calendar::week::WeekInformation;
use icu_datetime::fieldsets::{E, M, T, YM, YMD, YMDE, YMDET, YMDT};
use icu_datetime::input::{Date as IcuDate, DateTime as IcuDateTime, Time};
use icu_datetime::options::{TimePrecision, YearStyle};
use icu_datetime::{DateTimeFormatterPreferences, FixedCalendarDateTimeFormatter, NoCalendarFormatter};
use icu_decimal::DecimalFormatter;
use icu_decimal::options::{DecimalFormatterOptions, GroupingStrategy};
use icu_experimental::dimension::currency::CurrencyType;
use icu_experimental::dimension::currency::formatter::CurrencyFormatter;
use icu_experimental::dimension::percent::formatter::PercentFormatter;
use icu_locale_core::Locale;
use icu_locale_core::preferences::extensions::unicode::keywords::HourCycle;

use super::{
    CalendarTexts, Clock, CurrencyDisplay, DateOptions, DateStyle, Day, Moment, NumberOptions, Style, TimeStyle, Value,
};
use crate::Language;

/// What goes wrong writing a value: why, in a sentence.
type Problem = String;

/// ICU4X's locale of `language`; the root locale, `und`, when ICU4X cannot read it.
pub(super) fn locale(language: &Language) -> Locale {
    Locale::try_from_str(&language.to_string()).unwrap_or(Locale::UNKNOWN)
}

/// Rounds `decimal` half away from zero, as `Intl` does, to the digit at `position`: -2 for cents.
fn round(decimal: &mut Decimal, position: i16) {
    decimal.round_with_mode(position, SignedRoundingMode::Unsigned(UnsignedRoundingMode::HalfExpand));
}

/// `value` written in `language` as `options` say.
pub(super) fn number(value: &Value, options: &NumberOptions, language: &Language) -> Result<String, Problem> {
    let (mut decimal, float) = match value {
        Value::Exact(text) => (
            Decimal::try_from_str(text).map_err(|_| format!("`{text}` is not a decimal number"))?,
            false,
        ),
        Value::Float(number) if number.is_finite() => (
            // A float's `Display` is the shortest text that reads back as it, and never has an exponent.
            Decimal::try_from_str(&number.to_string()).map_err(|_| format!("{number} is not a number"))?,
            true,
        ),
        Value::Float(number) => return Err(format!("{number} is not a finite number")),
    };
    // Zeros before the number's first digit are not written, but as `minimumIntegerDigits` asks.
    decimal.absolute.trim_start();
    let lowest = *decimal.absolute.magnitude_range().start();
    let scale = u8::try_from(-lowest.min(0)).unwrap_or(u8::MAX);
    if options.style == Style::Percent {
        decimal.multiply_pow10(2);
        decimal.absolute.trim_start();
    }
    if options.minimum_significant_digits.is_some() || options.maximum_significant_digits.is_some() {
        let min = i16::from(options.minimum_significant_digits.unwrap_or(1));
        let max = i16::from(options.maximum_significant_digits.unwrap_or(21));
        if !decimal.absolute.is_zero() {
            let position = decimal.absolute.nonzero_magnitude_start() - max + 1;
            round(&mut decimal, position);
        }
        let start = if decimal.absolute.is_zero() {
            0
        } else {
            decimal.absolute.nonzero_magnitude_start()
        };
        decimal.absolute.trim_end();
        decimal.absolute.pad_end(start - min + 1);
    } else if options.style != Style::Currency {
        // As `Intl`: a float at most 3 digits after the separator, a percentage none; a decimal its scale.
        let (min, max) = match (options.style, float) {
            (Style::Percent, _) => (0, 0),
            (_, true) => (0, 3),
            (_, false) => (scale, scale),
        };
        let min = options
            .minimum_fraction_digits
            .unwrap_or_else(|| options.maximum_fraction_digits.map_or(min, |max| min.min(max)));
        let max = options.maximum_fraction_digits.unwrap_or(max.max(min));
        round(&mut decimal, -i16::from(max));
        decimal.absolute.trim_end();
        decimal.absolute.pad_end(-i16::from(min));
    }
    if let Some(digits) = options.minimum_integer_digits {
        decimal.absolute.pad_start(i16::from(digits));
    }
    let locale = locale(language);
    let grouping = if options.grouping {
        GroupingStrategy::Auto
    } else {
        GroupingStrategy::Never
    };
    let decimals = |grouping| {
        let mut decimal_options = DecimalFormatterOptions::default();
        decimal_options.grouping_strategy = Some(grouping);
        DecimalFormatter::try_new((&locale).into(), decimal_options).map_err(|error| error.to_string())
    };
    match options.style {
        Style::Decimal => Ok(decimals(grouping)?.format(&decimal).to_string()),
        Style::Percent => {
            let percent = PercentFormatter::try_new_with_decimal_formatter(
                (&locale).into(),
                decimals(grouping)?,
                Default::default(),
            )
            .map_err(|error| error.to_string())?;
            Ok(percent.format(&decimal).to_string())
        }
        Style::Currency => {
            let code = options.currency.as_deref().unwrap_or_default();
            let currency = CurrencyType::try_from_str(code)
                .map_err(|_| format!("`{code}` is not an ISO 4217 code of a currency, as USD"))?;
            let prefs = (&locale).into();
            let formatter = match options.currency_display {
                CurrencyDisplay::Symbol => CurrencyFormatter::try_new_symbol(prefs, currency, Default::default()),
                CurrencyDisplay::Code => CurrencyFormatter::try_new_code(prefs, currency, Default::default()),
                CurrencyDisplay::Name => CurrencyFormatter::try_new_name(prefs, currency),
            }
            .map_err(|error| error.to_string())?;
            Ok(formatter.format_fixed_decimal(&decimal).to_string())
        }
    }
}

/// Formats `$input` with a formatter of the Gregorian calendar and the field set `$fields`, for `$prefs`.
macro_rules! gregorian {
    ($prefs:expr, $fields:expr, $input:expr) => {
        FixedCalendarDateTimeFormatter::<Gregorian, _>::try_new($prefs, $fields)
            .map(|formatter| formatter.format($input).to_string())
            .map_err(|error| error.to_string())
    };
}

/// ICU4X's date of `day`.
fn day(day: &Day) -> Result<IcuDate<Gregorian>, Problem> {
    IcuDate::try_new_gregorian(day.year, day.month, day.day).map_err(|error| format!("{}: {error}", day.iso()))
}

/// The month of `date` and its year, in words, written in `language`.
pub(super) fn month(date: &Day, language: &Language) -> Result<String, Problem> {
    let first = day(date)?;
    gregorian!((&locale(language)).into(), YM::long(), &first)
}

/// `moment` written in `language` as `options` say.
pub(super) fn moment(moment: &Moment, options: &DateOptions, language: &Language) -> Result<String, Problem> {
    let mut prefs: DateTimeFormatterPreferences = (&locale(language)).into();
    if let Some(hour12) = options.hour12 {
        prefs.hour_cycle = Some(if hour12 { HourCycle::H12 } else { HourCycle::H23 });
    }
    let precision = |style: Option<TimeStyle>| match style {
        Some(TimeStyle::Medium) => TimePrecision::Second,
        Some(TimeStyle::Short) | None => TimePrecision::Minute,
    };
    match *moment {
        Moment::Date(date) => {
            if options.time_style.is_some() || options.hour12.is_some() {
                return Err("a date has no time: `timeStyle` and `hour12` go only with a date and a time".to_owned());
            }
            write_date(prefs, options.date_style, &day(&date)?)
        }
        Moment::DateTime(date, clock) => {
            let input = IcuDateTime {
                date: day(&date)?,
                time: time(&clock)?,
            };
            let precision = precision(options.time_style);
            match (options.date_style, options.time_style) {
                (Some(style), None) => write_date(prefs, Some(style), &input.date),
                (None, Some(_)) => NoCalendarFormatter::try_new(prefs, T::short().with_time_precision(precision))
                    .map(|formatter| formatter.format(&input.time).to_string())
                    .map_err(|error| error.to_string()),
                (None, None) => gregorian!(
                    prefs,
                    YMDT::short()
                        .with_year_style(YearStyle::Full)
                        .with_time_precision(precision),
                    &input
                ),
                (Some(DateStyle::Full), Some(_)) => {
                    gregorian!(prefs, YMDET::long().with_time_precision(precision), &input)
                }
                (Some(DateStyle::Long), Some(_)) => {
                    gregorian!(prefs, YMDT::long().with_time_precision(precision), &input)
                }
                (Some(DateStyle::Medium), Some(_)) => {
                    gregorian!(prefs, YMDT::medium().with_time_precision(precision), &input)
                }
                (Some(DateStyle::Short), Some(_)) => {
                    gregorian!(prefs, YMDT::short().with_time_precision(precision), &input)
                }
            }
        }
    }
}

/// ICU4X's time of `clock`.
fn time(clock: &Clock) -> Result<Time, Problem> {
    Time::try_new(clock.hour, clock.minute, clock.second, clock.nanosecond).map_err(|error| error.to_string())
}

/// `date` written in `style`; in numbers with the year in full when `None`.
fn write_date(
    prefs: DateTimeFormatterPreferences,
    style: Option<DateStyle>,
    date: &IcuDate<Gregorian>,
) -> Result<String, Problem> {
    match style {
        None => gregorian!(prefs, YMD::short().with_year_style(YearStyle::Full), date),
        Some(DateStyle::Short) => gregorian!(prefs, YMD::short(), date),
        Some(DateStyle::Medium) => gregorian!(prefs, YMD::medium(), date),
        Some(DateStyle::Long) => gregorian!(prefs, YMD::long(), date),
        Some(DateStyle::Full) => gregorian!(prefs, YMDE::long(), date),
    }
}

/// How `language` writes a calendar, on a clock of 12 hours when `hour12`.
pub(super) fn calendar_texts(language: &Language, hour12: bool) -> Result<CalendarTexts, Problem> {
    let prefs: DateTimeFormatterPreferences = (&locale(language)).into();
    let mut clock = prefs;
    clock.hour_cycle = Some(if hour12 { HourCycle::H12 } else { HourCycle::H23 });
    let mut twelve = prefs;
    twelve.hour_cycle = Some(HourCycle::H12);

    let date = |month: u8, day: u8| IcuDate::try_new_gregorian(2026, month, day).map_err(|error| error.to_string());
    let months = (1..=12).map(|month| date(month, 1)).collect::<Result<Vec<_>, _>>()?;
    // January 4, 2026 is a Sunday.
    let days = (4..=10).map(|day| date(1, day)).collect::<Result<Vec<_>, _>>()?;
    macro_rules! formatter {
        ($prefs:expr, $fields:expr) => {
            FixedCalendarDateTimeFormatter::<Gregorian, _>::try_new($prefs, $fields)
                .map_err(|error| error.to_string())?
        };
    }
    macro_rules! names {
        ($fields:expr, $dates:expr) => {{
            let formatter = formatter!(prefs, $fields);
            $dates.iter().map(|date| formatter.format(date).to_string()).collect()
        }};
    }
    macro_rules! pattern {
        ($prefs:expr, $fields:expr, $input:expr) => {
            formatter!($prefs, $fields).format($input).pattern().to_string()
        };
    }
    let first = months[0];
    let noon = IcuDateTime {
        date: first,
        time: Time::try_new(12, 0, 0, 0).map_err(|error| error.to_string())?,
    };
    let times = NoCalendarFormatter::try_new(twelve, T::hm()).map_err(|error| error.to_string())?;
    let period = |hour: u8| -> Result<String, Problem> {
        let time = Time::try_new(hour, 0, 0, 0).map_err(|error| error.to_string())?;
        let text = times.format(&time).to_string();
        let before = text.split(char::is_numeric).next().unwrap_or_default().trim();
        let after = text.rsplit(char::is_numeric).next().unwrap_or_default().trim();
        Ok(format!("{before}{after}"))
    };
    Ok(CalendarTexts {
        months: names!(M::long(), months),
        months_short: names!(M::medium(), months),
        weekdays: names!(E::long(), days),
        weekdays_short: names!(E::short(), days),
        am: period(9)?,
        pm: period(21)?,
        date: pattern!(prefs, YMD::short().with_year_style(YearStyle::Full), &first),
        date_time: pattern!(
            clock,
            YMDT::short()
                .with_year_style(YearStyle::Full)
                .with_time_precision(TimePrecision::Minute),
            &noon
        ),
        full_date: pattern!(prefs, YMDE::long(), &first),
        month: pattern!(prefs, YM::long(), &first),
    })
}

/// The first day of the week in `language`'s region, 0 for Sunday to 6 for Saturday; Monday, ISO 8601's, when ICU4X
/// has no data.
pub(super) fn first_day_of_week(language: &Language) -> u8 {
    let locale = locale(language);
    match WeekInformation::try_new((&locale).into()).map(|week| week.first_weekday) {
        Ok(Weekday::Sunday) => 0,
        Ok(Weekday::Tuesday) => 2,
        Ok(Weekday::Wednesday) => 3,
        Ok(Weekday::Thursday) => 4,
        Ok(Weekday::Friday) => 5,
        Ok(Weekday::Saturday) => 6,
        Ok(Weekday::Monday) | Err(_) => 1,
    }
}

/// Whether `language`'s region tells the time on a clock of 12 hours: the hours of its time's pattern are `h` or
/// `K`, not `H` or `k`.
pub(super) fn uses_12_hours(language: &Language) -> bool {
    let Ok(formatter) = NoCalendarFormatter::try_new((&locale(language)).into(), T::hm()) else {
        return false;
    };
    let Ok(afternoon) = Time::try_new(13, 0, 0, 0) else {
        return false;
    };
    let pattern = formatter.format(&afternoon).pattern().to_string();
    // Letters between apostrophes are text, not fields.
    let mut quoted = false;
    for character in pattern.chars() {
        match character {
            '\'' => quoted = !quoted,
            'h' | 'K' if !quoted => return true,
            'H' | 'k' if !quoted => return false,
            _ => {}
        }
    }
    false
}
