//! Rows grouped by a column and measured (#881): how many rows each value of the column has, or the sum or the average
//! of a number of theirs, counted by the provider, as a database's `GROUP BY` does, for a chart or a panel of facets.

use std::cmp::Ordering;
use std::future::Future;

use serde::{Deserialize, Serialize};

use super::DataProvider;
use super::filter::{Criterion, Date, MAX_KEY_CHARS};
use crate::PageContext;
use crate::Result;

/// The most groups a [`Grouping`] asks for.
pub const MAX_GROUPS: u32 = 100;

/// The groups a [`Grouping`] asks for when it is not told how many.
pub const DEFAULT_GROUPS: u32 = 24;

/// The most columns a [`Grouping`] sums besides its measure.
pub const MAX_SUMS: usize = 8;

/// A span of time that groups dates: the month, `YYYY-MM`, or the year, `YYYY`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Period {
    /// By month, `YYYY-MM`.
    #[default]
    Month,
    /// By year, `YYYY`.
    Year,
}

impl Period {
    /// The group of the date or moment `text` writes, from `YYYY-MM-DD` on: `YYYY-MM` or `YYYY`; `None` for one that
    /// does not start with a day.
    pub fn of(self, text: &str) -> Option<String> {
        let day = Date::parse(text.get(..10)?)?;
        let day = day.as_str();
        Some(match self {
            Self::Month => day[..7].to_owned(),
            Self::Year => day[..4].to_owned(),
        })
    }

    /// The criterion of [`Criterion::Dates`] that keeps the rows of the group `value`, `YYYY-MM` or `YYYY`: from its
    /// first day to its last; `None` for a value of no such group.
    pub fn criterion(self, value: &str) -> Option<Criterion> {
        let (first, last) = match self {
            Self::Month if value.len() == 7 => (
                Date::parse(&format!("{value}-01"))?,
                (28..=31).rev().find_map(|day| Date::parse(&format!("{value}-{day}")))?,
            ),
            Self::Year if value.len() == 4 => (
                Date::parse(&format!("{value}-01-01"))?,
                Date::parse(&format!("{value}-12-31"))?,
            ),
            _ => return None,
        };
        Some(Criterion::Dates(Some(first), Some(last)))
    }
}

/// What a group's rows are measured by: how many they are, or the sum or the average of the number of a column of
/// theirs, keyed as the provider names it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Measure {
    /// How many rows.
    #[default]
    Count,
    /// The sum of the column of this key.
    Sum(String),
    /// The average of the column of this key.
    Average(String),
}

impl Measure {
    /// The key of the column it sums or averages; `None` for a count.
    pub fn key(&self) -> Option<&str> {
        match self {
            Self::Count => None,
            Self::Sum(key) | Self::Average(key) => Some(key),
        }
    }
}

/// What a [`GroupedProvider`] is asked for: the rows its filter keeps, grouped by the value of the column keyed `by`,
/// as the provider names it, or by the [`Period`] of its date, each group with its [`Measure`] and the sums of some
/// columns, at most so many groups.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Grouping {
    by: String,
    period: Option<Period>,
    measure: Measure,
    #[serde(default)]
    sums: Vec<String>,
    most: u32,
}

impl Grouping {
    /// By the value of the column keyed `by`, the count of each group's rows, [`DEFAULT_GROUPS`] groups at most.
    pub fn new(by: &str) -> Self {
        Self {
            by: by.chars().take(MAX_KEY_CHARS).collect(),
            period: None,
            measure: Measure::Count,
            sums: Vec::new(),
            most: DEFAULT_GROUPS,
        }
    }

    /// The same grouping, by the `period` of the date of its column.
    pub fn period(mut self, period: Period) -> Self {
        self.period = Some(period);
        self
    }

    /// The same grouping, measuring each group by `measure`, its key cut to [`MAX_KEY_CHARS`] characters.
    pub fn measure(mut self, measure: Measure) -> Self {
        let cut = |key: String| key.chars().take(MAX_KEY_CHARS).collect();
        self.measure = match measure {
            Measure::Count => Measure::Count,
            Measure::Sum(key) => Measure::Sum(cut(key)),
            Measure::Average(key) => Measure::Average(cut(key)),
        };
        self
    }

    /// The same grouping, which also sums the column keyed `key` of each group's rows, besides its measure: in
    /// [`Group::sums`], in the order they were added, at most [`MAX_SUMS`] columns, each once.
    pub fn sum(mut self, key: &str) -> Self {
        let key: String = key.chars().take(MAX_KEY_CHARS).collect();
        if self.sums.len() < MAX_SUMS && !self.sums.contains(&key) {
            self.sums.push(key);
        }
        self
    }

    /// The same grouping, of `most` groups at most, from 1 to [`MAX_GROUPS`].
    pub fn most(mut self, most: u32) -> Self {
        self.most = most.clamp(1, MAX_GROUPS);
        self
    }

    /// The key of the column that groups the rows.
    pub fn by(&self) -> &str {
        &self.by
    }

    /// The period of the dates that groups the rows; `None` for their values.
    pub fn by_period(&self) -> Option<Period> {
        self.period
    }

    /// What each group is measured by.
    pub fn measured(&self) -> &Measure {
        &self.measure
    }

    /// The keys of the columns summed besides the measure, at most [`MAX_SUMS`].
    pub fn sums(&self) -> &[String] {
        &self.sums[..self.sums.len().min(MAX_SUMS)]
    }

    /// The keys of the columns the grouping sums or averages: its measure's, then its sums'.
    pub fn numbers(&self) -> impl Iterator<Item = &str> {
        self.measure
            .key()
            .into_iter()
            .chain(self.sums().iter().map(String::as_str))
    }

    /// The most groups asked for.
    pub fn most_groups(&self) -> u32 {
        self.most.clamp(1, MAX_GROUPS)
    }
}

/// A group of rows: the value they share, as text, with its label, how many they are, and their measure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    /// The value, as text: of the column, or its period, `YYYY-MM` or `YYYY`; `None` for the rows without one.
    pub value: Option<String>,
    /// What the value shows as, such as the name of the row a key refers to; `None` to show the value.
    pub label: Option<String>,
    /// How many rows.
    pub count: u64,
    /// Their sum or average, by the [`Measure`]; `None` for a count, or rows without a number.
    pub total: Option<f64>,
    /// The sums of the columns of [`Grouping::sums`], in their order; `None` for rows without a number.
    #[serde(default)]
    pub sums: Vec<Option<f64>>,
    /// The criterion, under the key of the column that grouped them, that keeps the rows of this group; `None` when
    /// none does, as for the rows without a value.
    pub criterion: Option<Criterion>,
}

impl Group {
    /// The measure of the group, by the grouping's [`Measure`]: its count, or its total, 0 without one.
    pub fn measured(&self, measure: &Measure) -> f64 {
        match measure {
            #[allow(clippy::cast_precision_loss)]
            Measure::Count => self.count as f64,
            Measure::Sum(_) | Measure::Average(_) => self.total.unwrap_or(0.0),
        }
    }

    /// What the group shows as: its label, else its value; `None` for the rows without a value.
    pub fn shown(&self) -> Option<&str> {
        self.label.as_deref().or(self.value.as_deref())
    }
}

/// The groups a [`GroupedProvider`] found: by their period, from the earliest, or by their measure, from the largest;
/// and whether there were more than it was asked for, left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Groups {
    /// The groups.
    pub groups: Vec<Group>,
    /// Whether some groups were left out, past the most asked for.
    pub more: bool,
}

impl Groups {
    /// The group whose value is `value`, among these.
    pub fn find(&self, value: &str) -> Option<&Group> {
        self.groups.iter().find(|group| group.value.as_deref() == Some(value))
    }

    /// The groups of rows in memory, each with the value `value_of` gives it and, measured or summed, the number
    /// `number_of` gives for the key of the column: those `grouping` asks for, in its order, with the criterion
    /// `criterion` gives each value. For a provider that holds its rows in memory.
    pub fn of<R>(
        rows: impl IntoIterator<Item = R>,
        grouping: &Grouping,
        value_of: impl Fn(&R) -> Option<String>,
        number_of: impl Fn(&R, &str) -> Option<f64>,
        criterion: impl Fn(&str) -> Option<Criterion>,
    ) -> Self {
        // Each group's value, count, sum and count of numbers, and those of its sums, in the order they were met.
        let mut found: Vec<Found> = Vec::new();
        let sums = grouping.sums();
        for row in rows {
            let value = match (value_of(&row), grouping.by_period()) {
                (Some(value), Some(period)) => match period.of(&value) {
                    Some(group) => Some(group),
                    None => continue,
                },
                (None, Some(_)) => continue,
                (value, None) => value,
            };
            let number = grouping.measured().key().and_then(|key| number_of(&row, key));
            let at = match found.iter().position(|(other, ..)| *other == value) {
                Some(at) => at,
                None => {
                    found.push((value, 0, 0.0, 0, vec![(0.0, 0); sums.len()]));
                    found.len() - 1
                }
            };
            let group = &mut found[at];
            group.1 += 1;
            if let Some(number) = number {
                group.2 += number;
                group.3 += 1;
            }
            for (key, sum) in sums.iter().zip(&mut group.4) {
                if let Some(number) = number_of(&row, key) {
                    sum.0 += number;
                    sum.1 += 1;
                }
            }
        }
        let mut groups: Vec<Group> = found
            .into_iter()
            .map(|(value, count, sum, numbers, sums)| Group {
                criterion: value.as_deref().and_then(&criterion),
                value,
                label: None,
                count,
                #[allow(clippy::cast_precision_loss)]
                total: match grouping.measured() {
                    Measure::Count => None,
                    _ if numbers == 0 => None,
                    Measure::Sum(_) => Some(sum),
                    Measure::Average(_) => Some(sum / numbers as f64),
                },
                sums: sums
                    .into_iter()
                    .map(|(sum, numbers)| (numbers > 0).then_some(sum))
                    .collect(),
            })
            .collect();
        Self::ordered(&mut groups, grouping);
        let most = usize::try_from(grouping.most_groups()).unwrap_or(usize::MAX);
        let more = groups.len() > most;
        if grouping.by_period().is_some() {
            let cut = groups.len().saturating_sub(most);
            groups.drain(..cut);
        } else {
            groups.truncate(most);
        }
        Self { groups, more }
    }

    /// Orders `groups` as `grouping` gives them: periods from the earliest, values by their measure from the largest,
    /// then by their value, the rows without one last.
    fn ordered(groups: &mut [Group], grouping: &Grouping) {
        if grouping.by_period().is_some() {
            groups.sort_by(|a, b| a.value.cmp(&b.value));
            return;
        }
        let measure = grouping.measured();
        groups.sort_by(|a, b| {
            b.measured(measure)
                .partial_cmp(&a.measured(measure))
                .unwrap_or(Ordering::Equal)
                .then_with(|| match (&a.value, &b.value) {
                    (Some(a), Some(b)) => a.cmp(b),
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => Ordering::Equal,
                })
        });
    }
}

/// A group of rows in memory as it is counted: its value, its count, the sum and the count of its numbers, and those of
/// each of its sums.
type Found = (Option<String>, u64, f64, u64, Vec<(f64, u64)>);

/// A [`DataProvider`] that also groups the rows its filter keeps, and measures each group, as a database's `GROUP BY`
/// does, rather than reading them all: for a chart of them, or for the counts of a panel of facets.
///
/// It keeps to the rows the user may see, as [`count`](DataProvider::count) does, and checks the keys of the grouping
/// against the columns it knows: a key it does not group or measure by is an error of kind
/// [`BadRequest`](crate::ErrorKind::BadRequest).
pub trait GroupedProvider: DataProvider {
    /// The groups of the rows `filter` keeps that `grouping` asks for: by their period, from the earliest, its most
    /// recent ones; else by their measure, from the largest.
    fn groups(
        &self,
        filter: &Self::Filter,
        grouping: &Grouping,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Groups>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_period_groups_a_day_and_keeps_its_days() {
        assert_eq!(Period::Month.of("2026-02-17T10:00:00Z").as_deref(), Some("2026-02"));
        assert_eq!(Period::Year.of("2026-02-17").as_deref(), Some("2026"));
        assert_eq!(Period::Month.of("17/02/2026"), None);
        assert_eq!(
            Period::Month.criterion("2024-02"),
            Some(Criterion::Dates(Date::parse("2024-02-01"), Date::parse("2024-02-29")))
        );
        assert_eq!(
            Period::Year.criterion("2026"),
            Some(Criterion::Dates(Date::parse("2026-01-01"), Date::parse("2026-12-31")))
        );
        assert_eq!(Period::Month.criterion("2026"), None);
        assert_eq!(Period::Year.criterion("2026-02"), None);
        assert_eq!(Period::Month.criterion("2026-13"), None);
    }

    #[test]
    fn a_grouping_keeps_its_groups_within_the_cap() {
        assert_eq!(Grouping::new("kind").most(0).most_groups(), 1);
        assert_eq!(Grouping::new("kind").most(10_000).most_groups(), MAX_GROUPS);
        assert_eq!(Grouping::new(&"k".repeat(500)).by().len(), MAX_KEY_CHARS);
    }

    #[test]
    fn rows_in_memory_are_grouped_measured_and_cut() {
        let rows = [("a", 2.0), ("b", 5.0), ("a", 4.0), ("c", 1.0)];
        let by = |row: &(&str, f64)| Some(row.0.to_owned());
        let number = |row: &(&str, f64), _: &str| Some(row.1);
        let any = |value: &str| Some(Criterion::any_of([value]));
        let counted = Groups::of(rows, &Grouping::new("letter").most(2), by, number, any);
        assert!(counted.more);
        let shown: Vec<_> = counted.groups.iter().map(|g| (g.value.as_deref(), g.count)).collect();
        assert_eq!(shown, [(Some("a"), 2), (Some("b"), 1)]);
        assert_eq!(counted.groups[0].criterion, Some(Criterion::any_of(["a"])));
        let summed = Groups::of(
            rows,
            &Grouping::new("letter").measure(Measure::Sum("n".into())),
            by,
            number,
            any,
        );
        let shown: Vec<_> = summed.groups.iter().map(|g| (g.value.as_deref(), g.total)).collect();
        assert_eq!(
            shown,
            [(Some("a"), Some(6.0)), (Some("b"), Some(5.0)), (Some("c"), Some(1.0))]
        );
        let averaged = Groups::of(
            rows,
            &Grouping::new("letter").measure(Measure::Average("n".into())),
            by,
            number,
            any,
        );
        assert_eq!(averaged.groups[0].total, Some(5.0));
        let also = Groups::of(rows, &Grouping::new("letter").sum("n").sum("n"), by, number, any);
        let shown: Vec<_> = also.groups.iter().map(|g| (g.count, g.total, g.sums.clone())).collect();
        assert_eq!(
            shown,
            [
                (2, None, vec![Some(6.0)]),
                (1, None, vec![Some(5.0)]),
                (1, None, vec![Some(1.0)])
            ]
        );
    }

    #[test]
    fn a_grouping_sums_some_columns_at_most() {
        let mut grouping = Grouping::new("kind").measure(Measure::Average("price".into()));
        for n in 0..20 {
            grouping = grouping.sum(&format!("n{n}"));
        }
        assert_eq!(grouping.sums().len(), MAX_SUMS);
        assert_eq!(grouping.numbers().take(2).collect::<Vec<_>>(), ["price", "n0"]);
    }

    #[test]
    fn dates_are_grouped_by_period_the_latest_kept() {
        let days = ["2026-01-05", "2026-03-01", "2025-12-31", "2026-01-20", "never"];
        let by = |day: &&str| Some((*day).to_owned());
        let grouping = Grouping::new("day").period(Period::Month).most(2);
        let groups = Groups::of(days, &grouping, by, |_, _| None, |value| Period::Month.criterion(value));
        let shown: Vec<_> = groups.groups.iter().map(|g| (g.value.as_deref(), g.count)).collect();
        assert_eq!(shown, [(Some("2026-01"), 2), (Some("2026-03"), 1)]);
        assert!(groups.more);
    }
}
