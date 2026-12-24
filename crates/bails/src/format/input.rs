//! Numbers, dates and times as people type them in a locale (#244): what a localized field reads and writes.
//!
//! The conventions are learned from what the locale writes, so they are those of every text Bails formats: its
//! digits, its decimal and group separators and the sizes of its groups, the order of a date's numbers and what
//! stands between them, the separator of a time and the words of a clock of 12 hours.
//!
//! A number is read strictly in the locale's convention: its decimal separator once, its group separators only
//! between groups of the locale's sizes before it, and nothing else. Where the group separator is `.` or `,`, the
//! number whose only separator is one of them with three digits after it, `1.234` in Spanish or `1,234` in English,
//! is refused: the other convention reads it as a fraction, and a field cannot tell which the user meant. A field
//! writes its value without group separators, so what it shows always reads back.
//!
//! A reader reads at most [`MAX_INPUT`] bytes, and a number has at most [`MAX_DIGITS`](super::MAX_DIGITS) digits:
//! longer input is refused before, or as, it is split, never truncated.

use super::{Date, DateTime, Number, TimeStyle};
use crate::Language;

/// A day: its year, its month, 1 to 12, and its day, 1 to 31.
pub(crate) type Ymd = (i32, u8, u8);

/// A time of a day: its hour, 0 to 23, its minute and its second.
pub(crate) type Hms = (u8, u8, u8);

/// The most bytes of input a reader reads: longer input is none of a number, a date or a time.
pub(crate) const MAX_INPUT: usize = 256;

/// The marks of the direction of the text that some locales write around their numbers, which a reader skips.
const DIRECTION_MARKS: [char; 3] = ['\u{200e}', '\u{200f}', '\u{61c}'];

/// How a locale writes numbers: its digits, its separators and the sizes of its groups.
struct Numbers {
    digits: [char; 10],
    decimal: String,
    group: Option<String>,
    /// The size of the group next to the decimal separator, 3.
    primary: usize,
    /// The size of the others, 3, or 2 in India.
    secondary: usize,
    minus: String,
}

impl Numbers {
    fn of(locale: &Language) -> Option<Self> {
        let written = Number::decimal("1234567890")?.grouping(false).format(locale).ok()?;
        let written: Vec<char> = written.chars().filter(|c| !DIRECTION_MARKS.contains(c)).collect();
        let [one, two, three, four, five, six, seven, eight, nine, zero] = written[..] else {
            return None;
        };
        let digits = [zero, one, two, three, four, five, six, seven, eight, nine];
        let mut numbers = Self {
            digits,
            decimal: ".".to_owned(),
            group: None,
            primary: 3,
            secondary: 3,
            minus: "-".to_owned(),
        };
        let sample = numbers.plain(&Number::decimal("1234567.8")?.format(locale).ok()?);
        let (runs, separators) = split(&sample)?;
        let (fraction, integer) = runs.split_last()?;
        if fraction != "8" || runs.concat() != "12345678" {
            return None;
        }
        numbers.decimal = separators.last()?.clone();
        if integer.len() > 1 {
            numbers.group = Some(separators.first()?.clone());
            numbers.primary = integer.last()?.len();
            numbers.secondary = integer[integer.len() - 2].len();
        }
        let minus = numbers.plain(&Number::from(-1_i8).format(locale).ok()?);
        numbers.minus = minus.strip_suffix('1')?.to_owned();
        Some(numbers)
    }

    /// `text` with the locale's digits as ASCII ones, and without the marks of direction.
    fn plain(&self, text: &str) -> String {
        text.chars()
            .filter(|c| !DIRECTION_MARKS.contains(c))
            .map(|c| match self.digits.iter().position(|digit| *digit == c) {
                Some(value) => char::from(b'0' + value as u8),
                None => c,
            })
            .collect()
    }

    /// Whether `separator` is the locale's group separator: any space for one that is a space, as the no-break ones
    /// the locales write are typed as plain spaces; either apostrophe for one that is an apostrophe.
    fn is_group(&self, separator: &str) -> bool {
        let Some(group) = &self.group else {
            return false;
        };
        let spaces = |text: &str| !text.is_empty() && text.chars().all(char::is_whitespace);
        let apostrophe = |text: &str| matches!(text, "'" | "\u{2019}");
        separator == group || (spaces(group) && spaces(separator)) || (apostrophe(group) && apostrophe(separator))
    }
}

/// The runs of ASCII digits of `text`, and the separators between them; `None` when it does not begin and end with a
/// digit.
fn split(text: &str) -> Option<(Vec<String>, Vec<String>)> {
    let (prefix, runs, separators, suffix) = parts(text);
    (prefix.is_empty() && suffix.is_empty() && !runs.is_empty()).then_some((runs, separators))
}

/// What comes before the first ASCII digit of `text`, its runs of digits, the separators between them, and what
/// comes after the last.
fn parts(text: &str) -> (String, Vec<String>, Vec<String>, String) {
    let mut prefix = String::new();
    let mut runs: Vec<String> = Vec::new();
    let mut separators: Vec<String> = Vec::new();
    let mut between = String::new();
    for c in text.chars() {
        if c.is_ascii_digit() {
            if runs.is_empty() {
                prefix = std::mem::take(&mut between);
                runs.push(String::new());
            } else if !between.is_empty() {
                separators.push(std::mem::take(&mut between));
                runs.push(String::new());
            }
            if let Some(run) = runs.last_mut() {
                run.push(c);
            }
        } else {
            between.push(c);
        }
    }
    if runs.is_empty() {
        return (between, runs, separators, String::new());
    }
    (prefix, runs, separators, between)
}

/// The number `input` writes in `locale`'s convention, as an exact decimal, `-1234.50`; `None` when it is none, or
/// when it is ambiguous.
pub(crate) fn read_number(input: &str, locale: &Language) -> Option<String> {
    if input.len() > MAX_INPUT {
        return None;
    }
    let numbers = Numbers::of(locale)?;
    let text = numbers.plain(input.trim());
    let (negative, body) = if let Some(body) = text.strip_prefix('+') {
        (false, body)
    } else if let Some(body) = text.strip_prefix(['-', '\u{2212}']) {
        (true, body)
    } else if let Some(body) = text
        .strip_prefix(numbers.minus.as_str())
        .filter(|_| !numbers.minus.is_empty())
    {
        (true, body)
    } else {
        (false, text.as_str())
    };
    // A fraction alone, `,5`, is half of one.
    let body = match body.strip_prefix(numbers.decimal.as_str()) {
        Some(fraction) => format!("0{}{fraction}", numbers.decimal),
        None => body.to_owned(),
    };
    let (runs, separators) = split(&body)?;
    let decimal = separators.iter().position(|separator| *separator == numbers.decimal);
    let groups = match decimal {
        Some(at) if at + 1 != separators.len() => return None,
        Some(at) => at,
        None => separators.len(),
    };
    if !separators[..groups].iter().all(|separator| numbers.is_group(separator)) {
        return None;
    }
    let integer = &runs[..=groups];
    if groups > 0 {
        let first = integer[0].len();
        let last = integer[groups].len();
        let middle = &integer[1..groups];
        if first == 0
            || first > numbers.secondary
            || last != numbers.primary
            || middle.iter().any(|group| group.len() != numbers.secondary)
        {
            return None;
        }
        let point_or_comma = matches!(numbers.group.as_deref(), Some("." | ","));
        if point_or_comma && separators.len() == 1 && last == 3 {
            return None;
        }
    }
    let mut number = String::from(if negative { "-" } else { "" });
    number.push_str(&integer.concat());
    if decimal.is_some() {
        number.push('.');
        number.push_str(runs.last()?);
    }
    super::is_decimal(&number).then_some(number)
}

/// The exact decimal `decimal`, `-1234.50`, as a field shows it in `locale`: its digits and separator, no groups.
pub(crate) fn write_number(decimal: &str, locale: &Language) -> Option<String> {
    Number::decimal(decimal)?.grouping(false).format(locale).ok()
}

/// How a locale writes a date in numbers: the order of the year, the month and the day, and what stands around them.
struct Dates {
    /// The places of the year, the month and the day, 0 to 2.
    order: [usize; 3],
    separators: [String; 2],
    suffix: String,
}

impl Dates {
    fn of(numbers: &Numbers, locale: &Language) -> Option<Self> {
        let sample = numbers.plain(&Date::new(2026, 12, 31)?.format(locale).ok()?);
        let (prefix, runs, separators, suffix) = parts(&sample);
        if !compact(&prefix).is_empty() || runs.len() != 3 {
            return None;
        }
        let place = |value: &str| runs.iter().position(|run| run == value);
        let order = [place("2026")?, place("12")?, place("31")?];
        Some(Self {
            order,
            separators: [compact(&separators[0]), compact(&separators[1])],
            suffix: compact(&suffix),
        })
    }
}

/// `text` without its spaces, as a separator is compared.
fn compact(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// The year, month and day `input` writes: in `locale`'s numbers, with the year in full, or as ISO 8601 writes it,
/// `2026-12-31`.
pub(crate) fn read_date(input: &str, locale: &Language) -> Option<Ymd> {
    if input.len() > MAX_INPUT {
        return None;
    }
    let numbers = Numbers::of(locale)?;
    let text = numbers.plain(input.trim());
    let (prefix, runs, separators, suffix) = parts(&text);
    if !prefix.is_empty() || runs.len() != 3 {
        return None;
    }
    let iso = separators.iter().all(|separator| separator == "-") && suffix.is_empty() && runs[0].len() == 4;
    let order = if iso {
        [0, 1, 2]
    } else {
        let dates = Dates::of(&numbers, locale)?;
        let suffix = compact(&suffix);
        if (0..2).any(|at| compact(&separators[at]) != dates.separators[at])
            || !(suffix.is_empty() || suffix == dates.suffix)
        {
            return None;
        }
        dates.order
    };
    let [year, month, day] = order.map(|place| runs[place].as_str());
    if year.len() != 4 || !(1..=2).contains(&month.len()) || !(1..=2).contains(&day.len()) {
        return None;
    }
    let date = (
        year.parse().ok().filter(|year| *year > 0)?,
        month.parse().ok()?,
        day.parse().ok()?,
    );
    Date::new(date.0, date.1, date.2).map(|_| date)
}

/// The date as a field shows it in `locale`: in numbers, with the year in full. `None` when its year has not four
/// digits, which [`read_date`] would not read in the locale's order.
pub(crate) fn write_date(year: i32, month: u8, day: u8, locale: &Language) -> Option<String> {
    if !(1000..=9999).contains(&year) {
        return None;
    }
    Date::new(year, month, day)?.format(locale).ok()
}

/// How a locale writes a time: what stands between the hour and the minutes, and, on a clock of 12 hours, the words
/// before and after noon, compared without spaces, dots and case.
struct Clocks {
    separator: String,
    periods: Option<[String; 2]>,
}

impl Clocks {
    fn of(numbers: &Numbers, locale: &Language) -> Option<Self> {
        let written = |hour: u8, twelve: bool| {
            DateTime::new(2026, 12, 31, hour, 30, 0)?
                .time_style(TimeStyle::Short)
                .hour12(twelve)
                .format(locale)
                .ok()
                .map(|text| numbers.plain(&text))
        };
        let (prefix, runs, separators, suffix) = parts(&written(14, false)?);
        if runs != ["14", "30"] || !compact(&prefix).is_empty() || !compact(&suffix).is_empty() {
            return None;
        }
        let periods = if locale.uses_12_hours() {
            let word = |hour: u8| {
                let (prefix, runs, _, suffix) = parts(&written(hour, true)?);
                (runs.len() == 2).then(|| period(&format!("{prefix}{suffix}")))
            };
            Some([word(9)?, word(21)?]).filter(|[before, after]| !before.is_empty() && before != after)
        } else {
            None
        };
        Some(Self {
            separator: compact(&separators[0]),
            periods,
        })
    }
}

/// The word of a clock of 12 hours `text` writes, compared without spaces, dots and case: `pm` of `p. m.` and `PM`.
fn period(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && *c != '.')
        .flat_map(char::to_lowercase)
        .collect()
}

/// The hour, minute and second `input` writes in `locale`: on a clock of 24 hours, `14:30` or `14:30:05`, and, where
/// the locale's clock has 12, `2:30 PM` with its words. The locale's separator and `:` both separate.
pub(crate) fn read_time(input: &str, locale: &Language) -> Option<Hms> {
    if input.len() > MAX_INPUT {
        return None;
    }
    let numbers = Numbers::of(locale)?;
    let clocks = Clocks::of(&numbers, locale)?;
    let text = numbers.plain(input.trim());
    let (prefix, runs, separators, suffix) = parts(&text);
    if !(2..=3).contains(&runs.len())
        || !separators
            .iter()
            .all(|separator| compact(separator) == ":" || compact(separator) == clocks.separator)
        || !(1..=2).contains(&runs[0].len())
        || runs[1..].iter().any(|run| run.len() != 2)
    {
        return None;
    }
    let hour: u8 = runs[0].parse().ok()?;
    let minute: u8 = runs[1].parse().ok()?;
    let second: u8 = runs.get(2).map_or(Some(0), |run| run.parse().ok())?;
    let said = period(&format!("{prefix}{suffix}"));
    let hour = match &clocks.periods {
        _ if said.is_empty() => hour,
        Some([before, _]) if said == *before && (1..=12).contains(&hour) => hour % 12,
        Some([_, after]) if said == *after && (1..=12).contains(&hour) => hour % 12 + 12,
        _ => return None,
    };
    (hour < 24 && minute < 60 && second < 60).then_some((hour, minute, second))
}

/// The time as a field shows it in `locale`, on the locale's clock: with its seconds when they are not 0.
pub(crate) fn write_time(hour: u8, minute: u8, second: u8, locale: &Language) -> Option<String> {
    let style = if second == 0 {
        TimeStyle::Short
    } else {
        TimeStyle::Medium
    };
    DateTime::new(2026, 12, 31, hour, minute, second)?
        .time_style(style)
        .format(locale)
        .ok()
}

/// The date and time `input` writes in `locale`: its date, a space or a comma, and its time, each as
/// [`read_date`] and [`read_time`] read them.
pub(crate) fn read_date_time(input: &str, locale: &Language) -> Option<(Ymd, Hms)> {
    if input.len() > MAX_INPUT {
        return None;
    }
    let input = input.trim();
    input
        .char_indices()
        .filter(|(_, c)| c.is_whitespace() || *c == ',')
        .find_map(|(at, c)| {
            let date = read_date(input[..at].trim_end().trim_end_matches(','), locale)?;
            let time = read_time(&input[at + c.len_utf8()..], locale)?;
            Some((date, time))
        })
}

/// The date and time as a field shows it in `locale`: its date and its time, as [`write_date`] and [`write_time`]
/// write them, with a space between.
pub(crate) fn write_date_time(date: Ymd, time: Hms, locale: &Language) -> Option<String> {
    Some(format!(
        "{} {}",
        write_date(date.0, date.1, date.2, locale)?,
        write_time(time.0, time.1, time.2, locale)?
    ))
}
