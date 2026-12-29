//! The tabs Table, Chart and Groups of a CRUD panel (#881, #883): the chart groups the records the search and the
//! filters keep by a column, counted, summed or averaged by the records' provider, and drawn by the server; a click on
//! a bar shows the table filtered to its group. The groups show the same groups, each with its count and sums, and the
//! rows of the one opened.

use std::borrow::Cow;
use std::sync::Arc;

use bails::data::group::{Group, Groups, Measure, Period};
use bails::data::{Criterion, Grouping};
use bails::form::ChoiceRenderer;
use bails::{
    Args, Button, Component, ComponentExt, ComponentPath, Container, DropDownChoice, EventContext, Form, Lens, Link,
    Markup, RenderContext, Result, Template,
};
use serde::{Deserialize, Serialize};

use super::{CrudState, Within};
use crate::chart::{Chart, ChartKind, Point};
use crate::look::{self, Part};

#[bails::template("charts.html")]
struct ChartsView;

/// The part of the panel that holds the tabs, and its element.
pub(super) const VIEWS: &str = "views";
/// The part of the panel that holds the chart and its form, and its element.
pub(super) const CHARTED: &str = "charted";

/// The values of the choice of a measure: the count, and the prefixes of a sum and an average.
const COUNT: &str = "count";
const SUM: &str = "sum:";
const AVERAGE: &str = "average:";

/// The suffixes of the choice of a column of dates, by month or by year.
const BY_MONTH: &str = ":month";
const BY_YEAR: &str = ":year";

/// What a group without a value shows as.
const NONE: &str = "—";

/// The markup of the part `id` of `charts.html`.
fn markup_of(id: &str) -> &'static Markup {
    <ChartsView<(), ()> as Template>::markup()
        .find(id)
        .unwrap_or_else(|| panic!("charts.html has no `{id}`"))
}

/// What a panel shows: its table, its chart, or its groups of rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Shown {
    #[default]
    Table,
    Chart,
    Groups,
}

/// What the panel's state keeps of its chart: the choices of its form, and the grouping they made; and of its groups.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Charted {
    pub(super) shown: Shown,
    by: String,
    measure: String,
    pub(super) grouping: Option<Grouping>,
    #[serde(default)]
    pub(super) grouped: Grouped,
}

/// What the panel's state keeps of its groups of rows (#883): the column chosen, the grouping it made, and the group
/// opened.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Grouped {
    pub(super) by: String,
    pub(super) grouping: Option<Grouping>,
    pub(super) open: Option<Opened>,
}

/// The group whose rows the panel shows: its value, and the criterion that keeps them under the key of its column, as
/// the records' provider gave them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Opened {
    pub(super) value: String,
    pub(super) by: String,
    pub(super) criterion: Criterion,
}

/// The columns a CRUD panel's chart and groups group its records by, and those they sum or average, each keyed as the
/// records' provider names it (`Table::filter` of `bails_sqlx`), with the key of the text of its caption, shown as it
/// is when the texts have none. The groups of rows sum each number, up to
/// [`MAX_SUMS`](bails::data::group::MAX_SUMS).
#[derive(Clone, Debug, Default)]
pub struct Charting {
    by: Vec<(Cow<'static, str>, Cow<'static, str>, bool)>,
    numbers: Vec<(Cow<'static, str>, Cow<'static, str>)>,
    most: Option<u32>,
}

impl Charting {
    /// No column yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The same chart, which may group the records by the values of the column `key`, as bars.
    pub fn by(mut self, key: impl Into<Cow<'static, str>>, caption: impl Into<Cow<'static, str>>) -> Self {
        self.by.push((key.into(), caption.into(), false));
        self
    }

    /// The same chart, which may group the records by the month or the year of the date of the column `key`, as a
    /// line.
    pub fn by_date(mut self, key: impl Into<Cow<'static, str>>, caption: impl Into<Cow<'static, str>>) -> Self {
        self.by.push((key.into(), caption.into(), true));
        self
    }

    /// The same chart, which may sum or average the number of the column `key` of each group.
    pub fn number(mut self, key: impl Into<Cow<'static, str>>, caption: impl Into<Cow<'static, str>>) -> Self {
        self.numbers.push((key.into(), caption.into()));
        self
    }

    /// The same chart, of `most` groups at most, up to [`MAX_GROUPS`](bails::data::group::MAX_GROUPS).
    pub fn most(mut self, most: u32) -> Self {
        self.most = Some(most);
        self
    }

    /// The values of the choices of the column that groups.
    fn by_choices(&self) -> Vec<String> {
        let mut choices = Vec::new();
        for (key, _, dates) in &self.by {
            if *dates {
                choices.push(format!("{key}{BY_MONTH}"));
                choices.push(format!("{key}{BY_YEAR}"));
            } else {
                choices.push(key.clone().into_owned());
            }
        }
        choices
    }

    /// The values of the choices of the measure.
    fn measure_choices(&self) -> Vec<String> {
        let mut choices = vec![COUNT.to_owned()];
        for (key, _) in &self.numbers {
            choices.push(format!("{SUM}{key}"));
            choices.push(format!("{AVERAGE}{key}"));
        }
        choices
    }

    /// The grouping of the choices `by` and `measure`; `None` for a choice the chart does not offer.
    fn grouping(&self, by: &str, measure: &str) -> Option<Grouping> {
        if !self.by_choices().iter().any(|choice| choice == by)
            || !self.measure_choices().iter().any(|choice| choice == measure)
        {
            return None;
        }
        let (key, period) = if let Some(key) = by.strip_suffix(BY_MONTH) {
            (key, Some(Period::Month))
        } else if let Some(key) = by.strip_suffix(BY_YEAR) {
            (key, Some(Period::Year))
        } else {
            (by, None)
        };
        let measured = if let Some(key) = measure.strip_prefix(SUM) {
            Measure::Sum(key.to_owned())
        } else if let Some(key) = measure.strip_prefix(AVERAGE) {
            Measure::Average(key.to_owned())
        } else {
            Measure::Count
        };
        let grouping = Grouping::new(key).measure(measured);
        let grouping = match period {
            Some(period) => grouping.period(period),
            None => grouping,
        };
        Some(match self.most {
            Some(most) => grouping.most(most),
            None => grouping,
        })
    }

    /// The grouping of the groups of rows by the choice `by`: their count, and the sum of each number; `None` for a
    /// choice not offered.
    pub(super) fn rows_grouping(&self, by: &str) -> Option<Grouping> {
        let grouping = self.grouping(by, COUNT)?;
        Some(
            self.numbers
                .iter()
                .fold(grouping, |grouping, (key, _)| grouping.sum(key)),
        )
    }

    /// The first choice of the column that groups.
    pub(super) fn first_by(&self) -> String {
        self.by_choices().into_iter().next().unwrap_or_default()
    }

    /// The keys of the numbers, with their captions.
    pub(super) fn numbers(&self) -> impl Iterator<Item = (&str, &str)> {
        self.numbers.iter().map(|(key, caption)| (&**key, &**caption))
    }

    /// The values of the choices of the column that groups.
    pub(super) fn choices_by(&self) -> Vec<String> {
        self.by_choices()
    }

    /// The caption of the column `key` that groups.
    fn caption_by(&self, key: &str) -> Option<&str> {
        self.by
            .iter()
            .find(|(other, ..)| other == key)
            .map(|(_, caption, _)| &**caption)
    }

    /// The caption of the column `key` that is summed or averaged.
    fn caption_number(&self, key: &str) -> Option<&str> {
        self.numbers
            .iter()
            .find(|(other, _)| other == key)
            .map(|(_, caption)| &**caption)
    }
}

impl<R, F> CrudState<R, F> {
    /// Whether the panel shows its chart, rather than its table.
    pub fn shows_chart(&self) -> bool {
        self.charted.shown == Shown::Chart
    }

    /// Whether the panel shows its groups of rows (#883), rather than its table.
    pub fn shows_groups(&self) -> bool {
        self.charted.shown == Shown::Groups
    }

    /// The grouping of the groups of rows, as the user chose it; `None` before they were first shown.
    pub fn rows_grouping(&self) -> Option<&Grouping> {
        self.charted.grouped.grouping.as_ref()
    }

    /// The value of the group whose rows the panel shows; `None` while none is open.
    pub fn open_group(&self) -> Option<&str> {
        self.charted.grouped.open.as_ref().map(|open| open.value.as_str())
    }

    /// The grouping of the chart, as the user chose it; `None` before the chart was first shown.
    pub fn grouping(&self) -> Option<&Grouping> {
        self.charted.grouping.as_ref()
    }

    /// Reads the groups of the chart, or of the groups of rows, from `records`, of the records the table's search and
    /// filters keep, when the panel shows them; none when it shows its table: what the page's
    /// [`load`](bails::DataPage::load) keeps in its data for the panel's [`chart`](super::Crud::chart) and
    /// [`grouped`](super::Crud::grouped).
    pub async fn groups<P>(&self, records: &P, cx: &bails::PageContext<'_>) -> Result<Groups>
    where
        P: bails::data::GroupedProvider<Filter = F>,
        F: Send + Sync,
    {
        let grouping = match self.charted.shown {
            Shown::Chart => self.charted.grouping.as_ref(),
            Shown::Groups => self.charted.grouped.grouping.as_ref(),
            Shown::Table => None,
        };
        match grouping {
            Some(grouping) => records.groups(self.table.filter(), grouping, cx).await,
            None => Ok(Groups::default()),
        }
    }
}

/// What a group shows as: yes or no, in the request's language, its label or its value, and [`NONE`] without one.
pub(super) fn named(group: &Group) -> String {
    let yes_no = match &group.criterion {
        Some(Criterion::Is(true)) => Some("antilia-crud-filter-yes"),
        Some(Criterion::Is(false)) => Some("antilia-crud-filter-no"),
        _ => None,
    };
    yes_no
        .and_then(|key| bails::current::request()?.text(key).ok())
        .unwrap_or_else(|| group.shown().unwrap_or(NONE).to_owned())
}

/// The groups the page loaded for the panel, from the tree's state.
pub(super) type GroupsOf<T> = dyn for<'s> Fn(&'s T) -> &'s Groups + Send + Sync;

/// Shows the table filtered to the group of the key a bar sent.
pub(super) type Narrow<T> = dyn Fn(&mut T, &str, &mut EventContext<'_>) -> Result<()> + Send + Sync;

/// The chart of a panel: its columns, the groups the page loaded, and what a click on a bar does; and whether it shows
/// the chart, the groups of rows, or both.
pub(super) struct ChartParts<T> {
    pub(super) charting: Arc<Charting>,
    pub(super) groups: Arc<GroupsOf<T>>,
    pub(super) narrow: Arc<Narrow<T>>,
    pub(super) charts: bool,
    pub(super) rows: bool,
}

impl<T> ChartParts<T>
where
    T: Send + Sync + 'static,
{
    /// The tabs of the panel whose state `state` points at, and their element.
    pub(super) fn views<R, F>(
        &self,
        state: &Arc<dyn Lens<T, Target = CrudState<R, F>>>,
    ) -> (impl Component<T> + use<T, R, F>, &'static Markup)
    where
        R: Send + Sync + 'static,
        F: Send + Sync + 'static,
    {
        let tab = |shown: Shown, offered: bool| {
            let chosen = Arc::clone(state);
            let selected = Arc::clone(state);
            let charting = Arc::clone(&self.charting);
            Tab {
                selected: Box::new(move |state_: &T| {
                    selected.get(state_).is_some_and(|crud| crud.charted.shown == shown)
                }),
                offered,
                link: Link::new(move |state_: &mut T, cx: &mut EventContext<'_>| {
                    if let Some(crud) = chosen.get_mut(state_) {
                        crud.charted.shown = shown;
                        if shown == Shown::Chart && crud.charted.grouping.is_none() {
                            let by = charting.first_by();
                            crud.charted.grouping = charting.grouping(&by, COUNT);
                            crud.charted.by = by;
                            COUNT.clone_into(&mut crud.charted.measure);
                        }
                        if shown == Shown::Groups && crud.charted.grouped.grouping.is_none() {
                            let by = charting.first_by();
                            crud.charted.grouped.grouping = charting.rows_grouping(&by);
                            crud.charted.grouped.by = by;
                        }
                        // The table's first page, of all the rows or of a group's.
                        crud.table.set_page(0);
                    }
                    let crud = cx.around(VIEWS);
                    if cx.is_ajax() {
                        cx.add_path(crud.as_str());
                    }
                }),
            }
        };
        let views = Container::new(charts_view::Views {
            table: tab(Shown::Table, true),
            chart: tab(Shown::Chart, self.charts),
            groups: tab(Shown::Groups, self.rows),
        });
        (views, markup_of(VIEWS))
    }

    /// The chart of the panel whose state `state` points at, with its form, and its element.
    pub(super) fn chart<R, F>(
        &self,
        state: &Arc<dyn Lens<T, Target = CrudState<R, F>>>,
    ) -> (impl Component<T> + use<T, R, F>, &'static Markup)
    where
        R: Send + Sync + 'static,
        F: Send + Sync + 'static,
    {
        let by = Within::new(state, |crud| Some(&crud.charted.by), |crud| Some(&mut crud.charted.by));
        let measure = Within::new(
            state,
            |crud| Some(&crud.charted.measure),
            |crud| Some(&mut crud.charted.measure),
        );
        let by_choices = Arc::clone(&self.charting);
        let measure_choices = Arc::clone(&self.charting);
        let chosen = Arc::clone(state);
        let charting = Arc::clone(&self.charting);
        let groups = Arc::clone(&self.groups);
        let grouping = Arc::clone(state);
        let kind = Arc::clone(state);
        let counted = Arc::clone(state);
        let narrow = Arc::clone(&self.narrow);
        let more = Arc::clone(&self.groups);
        let chart = Chart::new(move |state_: &T| {
            groups(state_)
                .groups
                .iter()
                .map(|group| {
                    let measure = grouping
                        .get(state_)
                        .and_then(|crud| crud.charted.grouping.as_ref())
                        .map_or(Measure::Count, |grouping| grouping.measured().clone());
                    let point = Point::new(named(group), group.measured(&measure));
                    match (&group.value, &group.criterion) {
                        (Some(value), Some(_)) => point.key(value.clone()),
                        _ => point,
                    }
                })
                .collect()
        })
        .kind(move |state_: &T| {
            let by_period = kind
                .get(state_)
                .and_then(|crud| crud.charted.grouping.as_ref())
                .is_some_and(|grouping| grouping.by_period().is_some());
            if by_period { ChartKind::Line } else { ChartKind::Bars }
        })
        .whole(move |state_: &T| {
            counted
                .get(state_)
                .and_then(|crud| crud.charted.grouping.as_ref())
                .is_none_or(|grouping| *grouping.measured() == Measure::Count)
        })
        .on_click(move |state_: &mut T, key: &str, cx: &mut EventContext<'_>| narrow(state_, key, cx));
        let charted = Container::new(charts_view::Charted {
            form: Form::new(charts_view::charted::Form {
                by: DropDownChoice::new(by, move |_: &T| by_choices.by_choices())
                    .renderer(ByName(Arc::clone(&self.charting))),
                measure: DropDownChoice::new(measure, move |_: &T| measure_choices.measure_choices())
                    .renderer(MeasureName(Arc::clone(&self.charting))),
                show: look::dressed(Button::new(|_: &mut T, _: &mut EventContext<'_>| {}), &[Part::BUTTON]),
            })
            // A form around the panel leaves the chart's alone (#163).
            .independent()
            .on_submit(move |state_: &mut T, cx: &mut EventContext<'_>| {
                if let Some(crud) = chosen.get_mut(state_) {
                    let made = charting.grouping(&crud.charted.by, &crud.charted.measure);
                    if made.is_some() {
                        crud.charted.grouping = made;
                    }
                }
                if cx.is_ajax() {
                    let charted = cx.around("form");
                    cx.add_path(&charted);
                }
            }),
            chart,
            more: More(more),
        })
        // Its handlers render it again, in place of the table.
        .with_markup_id();
        (charted, markup_of(CHARTED))
    }
}

/// The criterion that keeps the rows of the group `key` of the groups `groups` loaded, with the key of its column
/// and the label of its value: what a click on its bar writes into the table's filters.
pub(super) fn narrowed<'g>(
    groups: &'g Groups,
    grouping: &'g Grouping,
    key: &str,
) -> Option<(&'g str, &'g Criterion, Option<&'g str>)> {
    let group = groups.find(key)?;
    Some((grouping.by(), group.criterion.as_ref()?, group.label.as_deref()))
}

/// Shows the table again, and the tabs, after a click on a bar: the whole panel at `crud`.
pub(super) fn shown_again(cx: &mut EventContext<'_>, crud: &ComponentPath) {
    if cx.is_ajax() {
        cx.add_path(crud.as_str());
    }
}

/// A tab: a link, selected or not, shown when the panel offers it.
struct Tab<T, L> {
    selected: Box<dyn Fn(&T) -> bool + Send + Sync>,
    offered: bool,
    link: L,
}

impl<T: Send + Sync, L: Component<T>> Component<T> for Tab<T, L> {
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        let selected = (self.selected)(state);
        cx.set_attribute("aria-selected", if selected { "true" } else { "false" });
        if selected {
            cx.append_attribute("class", "antilia-crud-view--selected", " ");
        }
        self.link.render(markup, state, cx)
    }

    fn is_visible(&self, _state: &T) -> bool {
        self.offered
    }

    fn on_event<'a>(
        &'a self,
        event: &'a bails::Event,
        state: &'a mut T,
        cx: &'a mut EventContext<'_>,
    ) -> bails::BoxFuture<'a, Result<()>> {
        self.link.on_event(event, state, cx)
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &T, id: &str) -> Option<bails::Child<'a, T>> {
        self.link.child(markup, state, id)
    }
}

/// Tells that the chart or the groups left groups out, past the most they show.
pub(super) struct More<T: ?Sized>(pub(super) Arc<GroupsOf<T>>);

impl<T: Send + Sync> Component<T> for More<T> {
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        let groups = (self.0)(state);
        let args = Args::new().with("groups", groups.groups.len());
        let text = cx.text_with("antilia-crud-chart-more", &args)?;
        cx.open_tag(markup);
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }

    fn is_visible(&self, state: &T) -> bool {
        (self.0)(state).more
    }
}

/// The text of the caption `key`; the key itself when the texts have none.
pub(super) fn caption(cx: &RenderContext<'_>, key: &str) -> String {
    cx.text(key).unwrap_or_else(|_| key.to_owned())
}

/// Shows a column that groups by its caption, a column of dates by month or by year.
pub(super) struct ByName(pub(super) Arc<Charting>);

impl ChoiceRenderer<String> for ByName {
    fn value(&self, choice: &String) -> String {
        choice.clone()
    }

    fn label(&self, choice: &String, cx: &RenderContext<'_>) -> String {
        let period = |key: &str, text: &str| {
            let caption = caption(cx, self.0.caption_by(key).unwrap_or(key));
            cx.text_with(text, &Args::new().with("column", caption.as_str()))
                .unwrap_or(caption)
        };
        if let Some(key) = choice.strip_suffix(BY_MONTH) {
            period(key, "antilia-crud-chart-by-month")
        } else if let Some(key) = choice.strip_suffix(BY_YEAR) {
            period(key, "antilia-crud-chart-by-year")
        } else {
            caption(cx, self.0.caption_by(choice).unwrap_or(choice))
        }
    }
}

/// Shows a measure: the count, or the sum or the average of a column, by its caption.
struct MeasureName(Arc<Charting>);

impl ChoiceRenderer<String> for MeasureName {
    fn value(&self, choice: &String) -> String {
        choice.clone()
    }

    fn label(&self, choice: &String, cx: &RenderContext<'_>) -> String {
        let of = |key: &str, text: &str| {
            let caption = caption(cx, self.0.caption_number(key).unwrap_or(key));
            cx.text_with(text, &Args::new().with("column", caption.as_str()))
                .unwrap_or(caption)
        };
        if let Some(key) = choice.strip_prefix(SUM) {
            of(key, "antilia-crud-chart-sum")
        } else if let Some(key) = choice.strip_prefix(AVERAGE) {
            of(key, "antilia-crud-chart-average")
        } else {
            cx.text("antilia-crud-chart-count").unwrap_or_else(|_| choice.clone())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grouping_is_made_only_of_the_choices_offered() {
        let charting = Charting::new()
            .by("kind", "Kind")
            .by_date("added", "Added")
            .number("price", "Price")
            .most(5);
        assert_eq!(charting.by_choices(), ["kind", "added:month", "added:year"]);
        assert_eq!(charting.measure_choices(), ["count", "sum:price", "average:price"]);
        assert_eq!(
            charting.grouping("added:year", "average:price"),
            Some(
                Grouping::new("added")
                    .period(Period::Year)
                    .measure(Measure::Average("price".into()))
                    .most(5)
            )
        );
        assert_eq!(charting.grouping("kind", "count"), Some(Grouping::new("kind").most(5)));
        assert_eq!(charting.grouping("price", "count"), None);
        assert_eq!(charting.grouping("kind", "sum:kind"), None);
        assert_eq!(charting.grouping("added", "count"), None);
    }
}
