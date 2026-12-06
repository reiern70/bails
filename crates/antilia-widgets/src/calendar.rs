//! What the date picker's calendar needs of a language (#229), without ICU: the names of the months and the days, the
//! words of the morning and the afternoon, how a date is written and the texts around them, from the widgets' texts
//! (`antilia-datepicker-…`), which an application overrides or adds languages to with its own; and the first day of
//! the week and whether the clock has 12 hours, by the region, from a table derived from the Unicode CLDR
//! ([`cldr`]). A language without a region, as a page's mostly is, takes its likely one: `en` that of the United
//! States, `es` Spain's.
//!
//! The patterns that write a date are the widgets' own, the same for the server and the module: `yyyy` the year, `MM`
//! the month and `dd` the day, of two digits, `HH` the hour of 24 and `hh` of 12, `mm` the minute, and `a` the word
//! of the morning or the afternoon; any other character is itself.
//!
//! The dates are a day of the calendar, and a time of that day, with no time zone: the year from 1 to 9999.

mod cldr;

use std::fmt::Write as _;

use bails::{Args, Error, ErrorKind, Result};

/// The tokens of a pattern, the longest first.
const TOKENS: [&str; 7] = ["yyyy", "MM", "dd", "HH", "hh", "mm", "a"];

/// The first day of the week, 0 for Sunday to 6 for Saturday, and whether the clock has 12 hours, in `region`, a
/// region of two letters: Monday and 24 hours, the world's, in a region the table has none of.
pub(crate) fn week_of_region(region: &str) -> (u8, bool) {
    let region = region.to_ascii_uppercase();
    let first = if cldr::SUNDAY_FIRST.binary_search(&region.as_str()).is_ok() {
        0
    } else if cldr::SATURDAY_FIRST.binary_search(&region.as_str()).is_ok() {
        6
    } else if cldr::FRIDAY_FIRST.binary_search(&region.as_str()).is_ok() {
        5
    } else {
        1
    };
    (first, cldr::TWELVE_HOURS.binary_search(&region.as_str()).is_ok())
}

/// The region of the language tag `tag`, `es-PA` or `zh-Hant-TW`: its own, else its language's likely one; `None`
/// for a language the table has no region of.
pub(crate) fn region_of(tag: &str) -> Option<String> {
    let mut subtags = tag.split(['-', '_']);
    let language = subtags.next()?.to_ascii_lowercase();
    for subtag in subtags {
        if subtag.len() == 2 && subtag.chars().all(|c| c.is_ascii_alphabetic()) {
            return Some(subtag.to_ascii_uppercase());
        }
        if subtag.len() != 4 {
            break;
        }
    }
    cldr::LIKELY_REGIONS
        .binary_search_by(|(known, _)| (*known).cmp(language.as_str()))
        .ok()
        .map(|at| cldr::LIKELY_REGIONS[at].1.to_owned())
}

/// The first day of the week and whether the clock has 12 hours for the language tag `tag`: by its region.
pub(crate) fn week_of(tag: &str) -> (u8, bool) {
    region_of(tag).map_or((1, false), |region| week_of_region(&region))
}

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

impl Calendar {
    /// The calendar of the language of tag `tag`, its texts found by `text`, a key with its arguments, if any; with the
    /// first day of the week and the clock of `first_day` and `hour12` when they are given, else of the region.
    pub(crate) fn of(
        text: impl Fn(&str, Option<&Args>) -> Result<String>,
        tag: &str,
        first_day: Option<u8>,
        hour12: Option<bool>,
    ) -> Result<Self> {
        let (region_first, region_hours) = week_of(tag);
        let hour12 = hour12.unwrap_or(region_hours);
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
        let first_day = first_day.unwrap_or(region_first);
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

    #[test]
    fn the_tables_are_sorted_for_the_binary_searches() {
        for table in [
            &cldr::SUNDAY_FIRST[..],
            &cldr::SATURDAY_FIRST[..],
            &cldr::FRIDAY_FIRST[..],
            &cldr::TWELVE_HOURS[..],
        ] {
            assert!(table.windows(2).all(|pair| pair[0] < pair[1]), "{table:?}");
        }
        assert!(cldr::LIKELY_REGIONS.windows(2).all(|pair| pair[0].0 < pair[1].0));
    }

    #[test]
    fn a_region_gives_the_first_day_of_its_weeks_and_its_clock() {
        for (region, first, hour12) in [
            ("US", 0, true),
            ("GB", 1, false),
            ("DE", 1, false),
            ("ES", 1, false),
            ("FR", 1, false),
            ("MX", 0, true),
            ("PA", 0, true),
            ("SA", 0, true),
            ("IR", 6, false),
            ("MV", 5, false),
            ("ZZ", 1, false),
        ] {
            assert_eq!(week_of_region(region), (first, hour12), "{region}");
        }
    }

    #[test]
    fn a_language_without_its_region_takes_its_likely_one() {
        assert_eq!(region_of("en").as_deref(), Some("US"));
        assert_eq!(region_of("es").as_deref(), Some("ES"));
        assert_eq!(region_of("es-PA").as_deref(), Some("PA"));
        assert_eq!(region_of("zh-Hant-TW").as_deref(), Some("TW"));
        assert_eq!(region_of("en_gb").as_deref(), Some("GB"));
        assert_eq!(region_of("de").as_deref(), Some("DE"));
        assert_eq!(region_of("fa").as_deref(), Some("IR"));
        assert_eq!(region_of("xx"), None);
        assert_eq!(week_of("en"), (0, true));
        assert_eq!(week_of("es"), (1, false));
        assert_eq!(week_of("es-MX"), (0, true));
        assert_eq!(week_of("fa"), (6, false));
        assert_eq!(week_of("xx"), (1, false));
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
        let calendar = Calendar::of(english, "en", None, None).unwrap();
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
        let british = Calendar::of(english, "en-GB", None, None).unwrap();
        assert_eq!((british.first_day, british.hour12), (1, false));
        assert_eq!(british.format(&moment, true), "01/05/2027, 14:05");
        let overridden = Calendar::of(english, "en", Some(1), Some(false)).unwrap();
        assert_eq!((overridden.first_day, overridden.hour12), (1, false));
        assert!(Calendar::of(english, "en", Some(7), None).is_err());
    }
}
