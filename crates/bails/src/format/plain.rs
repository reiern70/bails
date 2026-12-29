//! What writes numbers and dates without the feature `formats` (#244): plain, whatever the locale.

use super::{DateOptions, Day, Moment, NumberOptions, Value};
use crate::Language;

/// `value` as it is: a decimal with its scale, a float as Rust writes it.
pub(super) fn number(value: &Value, _options: &NumberOptions, _language: &Language) -> Result<String, String> {
    match value {
        Value::Exact(text) => Ok(text.clone()),
        Value::Float(number) if number.is_finite() => Ok(number.to_string()),
        Value::Float(number) => Err(format!("{number} is not a finite number")),
    }
}

/// `moment` as ISO 8601 writes it, with a space before the time: `2026-12-31 14:30:05`.
pub(super) fn moment(moment: &Moment, options: &DateOptions, _language: &Language) -> Result<String, String> {
    if matches!(moment, Moment::Date(_)) && (options.time_style.is_some() || options.hour12.is_some()) {
        return Err("a date has no time: `timeStyle` and `hour12` go only with a date and a time".to_owned());
    }
    Ok(moment.iso().replacen('T', " ", 1))
}

/// The month of `day` as ISO 8601 writes it: `2026-12`.
pub(super) fn month(day: &Day, _language: &Language) -> Result<String, String> {
    let day = day.iso();
    Ok(day.rsplit_once('-').map_or(day.as_str(), |(month, _)| month).to_owned())
}

/// Monday, ISO 8601's first day of the week.
pub(super) fn first_day_of_week(_language: &Language) -> u8 {
    1
}

/// A clock of 24 hours, ISO 8601's.
pub(super) fn uses_12_hours(_language: &Language) -> bool {
    false
}
