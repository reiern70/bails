//! What the date picker's calendar needs of a language (#229): the names of the months and the days, the words of
//! the morning and the afternoon, how a date is written and the texts around them, from the widgets' texts
//! (`antilia-datepicker-…`), which an application overrides or adds languages to with its own; and the first day of
//! the week and whether the clock has 12 hours, by the locale's region, as Bails' [`Language::first_day_of_week`] and
//! [`Language::uses_12_hours`] tell (#375). A locale without a region takes its language's likely one: `en` that of
//! the United States, `es` Spain's. A locale of the picker's own also gives the names, the words and how a date is
//! written, from the CLDR (#457).
//!
//! The patterns that write a date are the widgets' own, the same for the server and the module: `yyyy` the year, `MM`
//! the month and `dd` the day, of two digits, `HH` the hour of 24 and `hh` of 12, `mm` the minute, and `a` the word
//! of the morning or the afternoon; any other character is itself.
//!
//! The dates are a day of the calendar, and a time of that day, with no time zone: the year from 1 to 9999.

use std::fmt::Write as _;

use bails::format::CalendarTexts;
use bails::{Args, Error, ErrorKind, Language, Result};

/// The tokens of a pattern, the longest first.
const TOKENS: [&str; 7] = ["yyyy", "MM", "dd", "HH", "hh", "mm", "a"];

/// A day, and a time of it, with no time zone: what a date picker sends, and its first and last dates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Moment {
    pub(crate) year: u16,
    pub(crate) month: u8,
    pub(crate) day: u8,
    pub(crate) hour: u8,
    pub(crate) minute: u8,
    pub(crate) second: u8,
}

impl Moment {
    /// Reads `text` strictly: `YYYY-MM-DD`, or with `time`, `YYYY-MM-DDTHH:MM` or `YYYY-MM-DDTHH:MM:SS`, of a year from
    /// 1 to 9999 and a day the month has; `None` for anything else.
    pub(crate) fn parse(text: &str, time: bool) -> Option<Self> {
        let bytes = text.as_bytes();
        let (date, rest) = (bytes.get(..10)?, &bytes[10..]);
        let mut moment = Self::date(date)?;
        if !time {
            return rest.is_empty().then_some(moment);
        }
        let (hour, minute, second) = match rest {
            [b'T', h1, h2, b':', m1, m2] => (two(*h1, *h2)?, two(*m1, *m2)?, 0),
            [b'T', h1, h2, b':', m1, m2, b':', s1, s2] => (two(*h1, *h2)?, two(*m1, *m2)?, two(*s1, *s2)?),
            _ => return None,
        };
        if hour > 23 || minute > 59 || second > 59 {
            return None;
        }
        moment.hour = hour;
        moment.minute = minute;
        moment.second = second;
        Some(moment)
    }

    /// The day of `date`, `YYYY-MM-DD`.
    fn date(date: &[u8]) -> Option<Self> {
        let [y1, y2, y3, y4, b'-', m1, m2, b'-', d1, d2] = *date else {
            return None;
        };
        let year = u16::from(two(y1, y2)?) * 100 + u16::from(two(y3, y4)?);
        let month = two(m1, m2)?;
        let day = two(d1, d2)?;
        (year >= 1 && (1..=12).contains(&month) && day >= 1 && day <= days_in(year, month)).then_some(Self {
            year,
            month,
            day,
            hour: 0,
            minute: 0,
            second: 0,
        })
    }

    /// A first or last date, `bound`, as a date picker of a date, or of a date and a `time`, takes it: a date, or a
    /// date and a time, apart by `T` or a space; the last date of a picker with a time is the end of its day.
    pub(crate) fn bound(bound: &str, time: bool, last: bool) -> Option<Self> {
        let bound = bound.trim();
        if let Some(mut moment) = Self::parse(bound, false) {
            if time && last {
                (moment.hour, moment.minute, moment.second) = (23, 59, 59);
            }
            return Some(moment);
        }
        let bound = bound.replacen(' ', "T", 1);
        let moment = Self::parse(&bound, true)?;
        time.then_some(moment)
    }

    /// The ISO text of the moment, as the `<input>` holds it: `YYYY-MM-DD`, or with `time`, `YYYY-MM-DDTHH:MM`, and
    /// `:SS` when they are not 0.
    pub(crate) fn iso(&self, time: bool) -> String {
        let mut out = format!("{:04}-{:02}-{:02}", self.year, self.month, self.day);
        if time {
            let _ = write!(out, "T{:02}:{:02}", self.hour, self.minute);
            if self.second != 0 {
                let _ = write!(out, ":{:02}", self.second);
            }
        }
        out
    }
}

/// The number of two ASCII digits.
fn two(tens: u8, units: u8) -> Option<u8> {
    (tens.is_ascii_digit() && units.is_ascii_digit()).then(|| (tens - b'0') * 10 + (units - b'0'))
}

/// The days of `month` of `year`.
pub(crate) fn days_in(year: u16, month: u8) -> u8 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => 29,
        2 => 28,
        _ => 31,
    }
}

/// What the calendar of a date picker needs of the page's language: see the [module](self).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Calendar {
    /// The first day of the week, 0 for Sunday to 6 for Saturday.
    pub(crate) first_day: u8,
    /// Whether the clock has 12 hours.
    pub(crate) hour12: bool,
    /// The months' names, from January, long and short.
    pub(crate) months: Vec<String>,
    pub(crate) months_short: Vec<String>,
    /// The days' names, from Sunday, long and short.
    pub(crate) weekdays: Vec<String>,
    pub(crate) weekdays_short: Vec<String>,
    /// The words of the morning and the afternoon.
    pub(crate) am: String,
    pub(crate) pm: String,
    /// How the box writes a date, and a date and a time.
    pub(crate) date_pattern: String,
    pub(crate) time_pattern: String,
    /// The symbols of the day, the month, the year, the hour and the minute, which the placeholder writes the pattern
    /// with.
    pub(crate) symbols: Vec<String>,
    /// The name of a day, `{weekday}`, `{day}`, `{month}` and `{year}` standing for its parts.
    pub(crate) day_label: String,
    /// The title of a month, `{month}` and `{year}` standing for its parts.
    pub(crate) month_title: String,
    /// The title of the years shown, `{first}` and `{last}` standing for the first and the last.
    pub(crate) years_title: String,
}

/// Finds a text by its key, with its arguments, if any.
pub(crate) type TextOf<'a> = dyn Fn(&str, Option<&Args>) -> Result<String> + 'a;

impl Calendar {
    /// The calendar of `locale`, its texts found by `text`, a key with its arguments, if any; with the first day of the
    /// week and the clock of `first_day` and `hour12` when they are given, else of the locale's region.
    pub(crate) fn of(
        text: &TextOf<'_>,
        locale: &Language,
        first_day: Option<u8>,
        hour12: Option<bool>,
    ) -> Result<Self> {
        let hour12 = hour12.unwrap_or_else(|| locale.uses_12_hours());
        let key = |name: &str| format!("antilia-datepicker-{name}");
        let list = |name: &str, count: usize, apart: char| -> Result<Vec<String>> {
            let found = text(&key(name), None)?;
            let items: Vec<String> = found
                .split(apart)
                .map(|item| item.trim().to_owned())
                .filter(|item| apart == ',' || !item.is_empty())
                .collect();
            if items.len() != count || items.iter().any(String::is_empty) {
                return Err(Error::new(
                    ErrorKind::Internal,
                    format!(
                        "the text {} must be {count} names apart by {apart:?}: {found:?}",
                        key(name)
                    ),
                ));
            }
            Ok(items)
        };
        let marked = |name: &str, parts: &[&'static str]| -> Result<String> {
            let mut args = Args::new();
            for part in parts {
                args.set(*part, format!("{{{part}}}"));
            }
            text(&key(name), Some(&args))
        };
        let first_day = first_day.unwrap_or_else(|| locale.first_day_of_week());
        if first_day > 6 {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("the first day of the week is from 0, Sunday, to 6, Saturday, not {first_day}"),
            ));
        }
        Ok(Self {
            first_day,
            hour12,
            months: list("months", 12, ',')?,
            months_short: list("months-short", 12, ',')?,
            weekdays: list("weekdays", 7, ',')?,
            weekdays_short: list("weekdays-short", 7, ',')?,
            am: text(&key("am"), None)?,
            pm: text(&key("pm"), None)?,
            date_pattern: text(&key("pattern"), None)?,
            time_pattern: text(&key(if hour12 { "pattern-time-12" } else { "pattern-time" }), None)?,
            symbols: list("symbols", 5, ' ')?,
            day_label: marked("day-label", &["weekday", "day", "month", "year"])?,
            month_title: marked("month-title", &["month", "year"])?,
            years_title: marked("years-title", &["first", "last"])?,
        })
    }

    /// The calendar with the names, the words and the patterns of `locale` (#457), in place of the texts'; the symbols and
    /// the title of the years stay.
    pub(crate) fn in_locale(self, locale: &Language) -> Result<Self> {
        let texts = CalendarTexts::of(locale, self.hour12)?;
        let day_label = once(&rewrite(&texts.full_date, marked), &texts.months);
        let month_title = once(&rewrite(&texts.month, marked), &texts.months);
        Ok(Self {
            months: texts.months,
            months_short: texts.months_short,
            weekdays: texts.weekdays,
            weekdays_short: texts.weekdays_short,
            am: spaced(&texts.am),
            pm: spaced(&texts.pm),
            date_pattern: rewrite(&texts.date, widened),
            time_pattern: rewrite(&texts.date_time, widened),
            day_label,
            month_title,
            ..self
        })
    }

    /// The pattern of a date, or of a date and a `time`.
    pub(crate) fn pattern(&self, time: bool) -> &str {
        if time { &self.time_pattern } else { &self.date_pattern }
    }

    /// `moment` as the box writes it.
    pub(crate) fn format(&self, moment: &Moment, time: bool) -> String {
        let mut out = String::new();
        walk(self.pattern(time), |token| match token {
            Ok("yyyy") => {
                let _ = write!(out, "{:04}", moment.year);
            }
            Ok("MM") => {
                let _ = write!(out, "{:02}", moment.month);
            }
            Ok("dd") => {
                let _ = write!(out, "{:02}", moment.day);
            }
            Ok("HH") => {
                let _ = write!(out, "{:02}", moment.hour);
            }
            Ok("hh") => {
                let _ = write!(out, "{:02}", (moment.hour + 11) % 12 + 1);
            }
            Ok("mm") => {
                let _ = write!(out, "{:02}", moment.minute);
            }
            Ok(_) => out.push_str(if moment.hour < 12 { &self.am } else { &self.pm }),
            Err(literal) => out.push(literal),
        });
        out
    }

    /// The text of the empty box: the pattern of a date, or of a date and a `time`, written with the symbols.
    pub(crate) fn placeholder(&self, time: bool) -> String {
        let mut out = String::new();
        walk(self.pattern(time), |token| match token {
            Ok("dd") => out.push_str(&self.symbols[0]),
            Ok("MM") => out.push_str(&self.symbols[1]),
            Ok("yyyy") => out.push_str(&self.symbols[2]),
            Ok("HH" | "hh") => out.push_str(&self.symbols[3]),
            Ok("mm") => out.push_str(&self.symbols[4]),
            Ok(_) => {
                out.push_str(&self.am);
                out.push('/');
                out.push_str(&self.pm);
            }
            Err(literal) => out.push(literal),
        });
        out
    }
}

/// The token of the widgets' patterns for the field `letter` of the CLDR's.
fn widened(letter: char) -> &'static str {
    match letter {
        'y' | 'u' => "yyyy",
        'M' | 'L' => "MM",
        'd' => "dd",
        'h' | 'K' => "hh",
        'H' | 'k' => "HH",
        'm' => "mm",
        'a' | 'b' | 'B' => "a",
        _ => "",
    }
}

/// The mark of the module's templates for the field `letter` of the CLDR's patterns.
fn marked(letter: char) -> &'static str {
    match letter {
        'E' | 'c' => "{weekday}",
        'd' => "{day}",
        'M' | 'L' => "{month}",
        'y' | 'u' => "{year}",
        _ => "",
    }
}

/// `pattern`, one of the CLDR's, with each field written as `field` says of its letter, and its text as it is.
fn rewrite(pattern: &str, field: fn(char) -> &'static str) -> String {
    let mut out = String::new();
    let mut quoted = false;
    let mut last = None;
    let mut rest = pattern.chars().peekable();
    while let Some(next) = rest.next() {
        if next == '\'' {
            if rest.next_if_eq(&'\'').is_some() {
                out.push('\'');
            } else {
                quoted = !quoted;
            }
            last = None;
        } else if !quoted && next.is_ascii_alphabetic() {
            if last != Some(next) {
                out.push_str(field(next));
            }
            last = Some(next);
        } else {
            out.push(next);
            last = None;
        }
    }
    spaced(&out).trim().to_owned()
}

/// `template` without the character after its month that the names of `months` end with: Japanese writes the month `M月`,
/// and its names are `12月` already.
fn once(template: &str, months: &[String]) -> String {
    if let Some((before, after)) = template.split_once("{month}")
        && let Some(next) = after.chars().next()
        && !next.is_whitespace()
        && months.iter().all(|month| month.ends_with(next))
    {
        return format!("{before}{{month}}{}", &after[next.len_utf8()..]);
    }
    template.to_owned()
}

/// `text` with plain spaces in place of the CLDR's no-break ones, as people type them.
fn spaced(text: &str) -> String {
    text.replace(['\u{a0}', '\u{202f}'], " ")
}

/// Calls `each` with the tokens of `pattern`, and its other characters.
fn walk(pattern: &str, mut each: impl FnMut(std::result::Result<&'static str, char>)) {
    let mut rest = pattern;
    while let Some(next) = rest.chars().next() {
        if let Some(token) = TOKENS.iter().find(|token| rest.starts_with(**token)) {
            each(Ok(token));
            rest = &rest[token.len()..];
        } else {
            each(Err(next));
            rest = &rest[next.len_utf8()..];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The language of tag `tag`.
    fn locale(tag: &str) -> Language {
        Language::parse(tag).unwrap()
    }

    #[test]
    fn a_locale_s_region_gives_the_first_day_of_its_weeks_and_its_clock() {
        for (tag, first, hour12) in [
            ("en-US", 0, true),
            ("en-GB", 1, false),
            ("de-DE", 1, false),
            ("es-ES", 1, false),
            ("fr-FR", 1, false),
            ("es-MX", 0, true),
            ("es-PA", 0, true),
            ("ar-SA", 0, true),
            ("fa-IR", 6, false),
            ("dv-MV", 5, false),
        ] {
            let calendar = Calendar::of(&english, &locale(tag), None, None).unwrap();
            assert_eq!((calendar.first_day, calendar.hour12), (first, hour12), "{tag}");
        }
    }

    #[test]
    fn a_locale_without_its_region_takes_its_language_s_likely_one() {
        for (tag, first, hour12) in [
            ("en", 0, true),
            ("es", 1, false),
            ("de", 1, false),
            ("fa", 6, false),
            ("und", 1, false),
        ] {
            let calendar = Calendar::of(&english, &locale(tag), None, None).unwrap();
            assert_eq!((calendar.first_day, calendar.hour12), (first, hour12), "{tag}");
        }
    }

    #[test]
    fn a_locale_of_its_own_writes_the_calendar() {
        let of = |tag: &str| {
            let locale = locale(tag);
            Calendar::of(&english, &locale, None, None)
                .and_then(|calendar| calendar.in_locale(&locale))
                .unwrap()
        };
        let moment = Moment::parse("2026-12-08T14:05", true).unwrap();
        for (tag, date, time, placeholder) in [
            ("en-US", "12/08/2026", "12/08/2026, 02:05 PM", "mm/dd/yyyy"),
            ("en-GB", "08/12/2026", "08/12/2026, 14:05", "dd/mm/yyyy"),
            ("de-DE", "08.12.2026", "08.12.2026, 14:05", "dd.mm.yyyy"),
            ("es-ES", "08/12/2026", "08/12/2026, 14:05", "dd/mm/yyyy"),
            ("fr-FR", "08/12/2026", "08/12/2026 14:05", "dd/mm/yyyy"),
            ("ja-JP", "2026/12/08", "2026/12/08 14:05", "yyyy/mm/dd"),
        ] {
            let calendar = of(tag);
            assert_eq!(calendar.format(&moment, false), date, "{tag}");
            assert_eq!(calendar.format(&moment, true), time, "{tag}");
            assert_eq!(calendar.placeholder(false), placeholder, "{tag}");
        }
        let japanese = of("ja-JP");
        assert_eq!(
            (japanese.months[11].as_str(), japanese.weekdays[0].as_str()),
            ("12月", "日曜日")
        );
        assert_eq!(japanese.day_label, "{year}年{month}{day}日{weekday}");
        assert_eq!(japanese.month_title, "{year}年{month}");
        assert_eq!(of("ko-KR").month_title, "{year}년 {month}");
        assert_eq!(of("es-ES").day_label, "{weekday}, {day} de {month} de {year}");
        assert_eq!(of("es-ES").month_title, "{month} de {year}");
    }

    #[test]
    fn a_moment_is_read_strictly() {
        let read = |text: &str, time: bool| Moment::parse(text, time).map(|moment| moment.iso(time));
        assert_eq!(read("2027-01-05", false).as_deref(), Some("2027-01-05"));
        assert_eq!(read("2028-02-29", false).as_deref(), Some("2028-02-29"));
        assert_eq!(read("0001-01-01", false).as_deref(), Some("0001-01-01"));
        assert_eq!(read("9999-12-31", false).as_deref(), Some("9999-12-31"));
        for refused in [
            "",
            "2027-1-05",
            "2027-01-5",
            "27-01-05",
            "+12027-01-01",
            "12027-01-01",
            "0000-01-01",
            "2027-02-29",
            "2100-02-29",
            "2027-13-01",
            "2027-00-10",
            "2027-04-31",
            "2027-01-05 ",
            " 2027-01-05",
            "2027/01/05",
            "2027-01-05T10:00",
            "２０２７-01-05",
            "2027-01-0５",
        ] {
            assert_eq!(read(refused, false), None, "{refused:?}");
        }
        assert_eq!(read("2027-01-05T14:30", true).as_deref(), Some("2027-01-05T14:30"));
        assert_eq!(
            read("2027-01-05T14:30:09", true).as_deref(),
            Some("2027-01-05T14:30:09")
        );
        assert_eq!(read("2027-01-05T14:30:00", true).as_deref(), Some("2027-01-05T14:30"));
        for refused in [
            "2027-01-05",
            "2027-01-05 14:30",
            "2027-01-05T24:00",
            "2027-01-05T14:60",
            "2027-01-05T14:30:60",
            "2027-01-05T4:30",
            "2027-01-05T14:30:00.000",
            "2027-01-05T14:30Z",
            "2027-01-05T14:30+01:00",
        ] {
            assert_eq!(read(refused, true), None, "{refused:?}");
        }
    }

    #[test]
    fn a_bound_is_a_date_or_a_date_and_a_time() {
        let bound = |text: &str, time: bool, last: bool| Moment::bound(text, time, last).map(|m| m.iso(time));
        assert_eq!(bound("2027-01-01", false, false).as_deref(), Some("2027-01-01"));
        assert_eq!(bound("2027-01-01", true, false).as_deref(), Some("2027-01-01T00:00"));
        assert_eq!(bound("2027-01-01", true, true).as_deref(), Some("2027-01-01T23:59:59"));
        assert_eq!(
            bound("2027-01-01 10:30:00", true, false).as_deref(),
            Some("2027-01-01T10:30")
        );
        assert_eq!(bound("2027-01-01T10:30", false, false), None);
        assert_eq!(bound("tomorrow", false, false), None);
        assert_eq!(bound("0000-12-31", false, false), None);
    }

    /// The English text `key` of the widgets, a message of one line, with its arguments marked as the calendar marks
    /// them: `{ $month }` as `{month}`.
    fn english(key: &str, args: Option<&Args>) -> Result<String> {
        let line = include_str!("../texts/en.ftl")
            .lines()
            .find_map(|line| line.strip_prefix(key)?.trim_start().strip_prefix('='))
            .ok_or_else(|| Error::new(ErrorKind::Internal, format!("no text {key}")))?;
        let text = line.trim().to_owned();
        Ok(if args.is_some() {
            text.replace("{ $", "{").replace(" }", "}")
        } else {
            text
        })
    }

    #[test]
    fn the_english_calendar_writes_dates_as_the_united_states_do() {
        let calendar = Calendar::of(&english, &locale("en"), None, None).unwrap();
        assert_eq!((calendar.first_day, calendar.hour12), (0, true));
        assert_eq!(calendar.months[0], "January");
        assert_eq!(calendar.weekdays_short[6], "Sat");
        let moment = Moment::parse("2027-01-05T14:05", true).unwrap();
        assert_eq!(calendar.format(&moment, false), "01/05/2027");
        assert_eq!(calendar.format(&moment, true), "01/05/2027, 02:05 PM");
        assert_eq!(calendar.placeholder(false), "mm/dd/yyyy");
        assert_eq!(calendar.placeholder(true), "mm/dd/yyyy, hh:mm AM/PM");
        assert_eq!(calendar.day_label, "{weekday}, {month} {day}, {year}");
        assert_eq!(calendar.month_title, "{month} {year}");
        assert_eq!(calendar.years_title, "{first} – {last}");

        let midnight = Moment::parse("2027-01-05T00:30", true).unwrap();
        assert_eq!(calendar.format(&midnight, true), "01/05/2027, 12:30 AM");
        let british = Calendar::of(&english, &locale("en-GB"), None, None).unwrap();
        assert_eq!((british.first_day, british.hour12), (1, false));
        assert_eq!(british.format(&moment, true), "01/05/2027, 14:05");
        let overridden = Calendar::of(&english, &locale("en"), Some(1), Some(false)).unwrap();
        assert_eq!((overridden.first_day, overridden.hour12), (1, false));
        assert!(Calendar::of(&english, &locale("en"), Some(7), None).is_err());
    }
}
