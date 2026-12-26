//! The facets of a CRUD panel at the side of its rows (#875): a group of values for each faceted column, each value
//! with how many records hold it, counted on the server under the other groups' choices, the filters and the search.
//! The values ticked narrow the rows, and show as chips above them. The panel's filters show after the groups, each a
//! group of its own, sent with the same button (#896). A group with more values than it shows has a search box, whose
//! suggestions the server finds among all its values (#898); a value picked there is chosen as one ticked.
//! A facet over a large table has a picker instead of its values (#897): a dialog with a panel of that table's
//! rows, whose rows ticked are its choices.
//! On a large table a group counts its values among the first records only, each count then shown as at least so
//! many, and a group closed by its user, or [collapsed](Facet::collapsed) from the start, counts nothing until it is
//! opened (#900).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::future::ready;
use std::sync::Arc;

use bails::ajax::AjaxAttributes;
use bails::components::LabelValue;
use bails::data::facet::{FACET_ROWS, MAX_FACET_VALUES, NO, YES};
use bails::data::filter::{self, MAX_VALUES};
use bails::data::{Criterion, FacetAsked, FacetCount, Faceted, Filters};
use bails::form::{FeedbackPanel, Field, FormPart, ValidationError};
use bails::load::{Load, Loader};
use bails::{
    BoxFuture, Button, Child, Component, ComponentExt, ComponentPath, Constant, Container, Error, ErrorKind,
    EventContext, Form, Head, Label, Lens, Link, ListView, Markup, Model, PageContext, RenderContext, Result, Template,
    Text, TrustedHtml,
};
use futures_util::future::try_join_all;
use serde::{Deserialize, Serialize};

use super::filters::{self as typed, ColumnFilter};
use super::picks::{Pick, Picked};
use super::{CrudState, MasterKey, MasterOf, TABLE, below, within};
use crate::collapsible::{OPEN_FIELD, TOGGLE_EVENT};
use crate::look::{self, Part};
use crate::{ChoiceProvider, FindAutocomplete, input, modules, table};

#[bails::template("facets.html")]
struct FacetView;

/// The panel's part that holds the facets, at the side of the rows.
pub(super) const FACETS: &str = "facets";
/// The panel's part that shows the chosen values above the rows.
pub(super) const CHIPS: &str = "chips";

/// The CSS class of the values a picker chose, shown as chips (#897).
const PICKED_CLASS: &str = "antilia-crud-facet-picked";

/// How many values a group shows until «More».
const SHOWN: usize = 6;
/// How many values a group shows after «More».
const MORE_SHOWN: usize = 50;
/// Whether a group is open, for the script that tells the server when its user toggles it.
const EXPANDED: &str = "data-antilia-expanded";
/// How many values a group's search box suggests.
const SEARCHED: usize = 20;

/// The markup of the part `id` of `facets.html`.
fn markup_of(id: &str) -> &'static Markup {
    <FacetView<(), (), ()> as Template>::markup()
        .find(id)
        .unwrap_or_else(|| panic!("facets.html has no `{id}`"))
}

/// The element of the facets' part.
pub(super) fn markup() -> &'static Markup {
    markup_of(FACETS)
}

/// The element of the chips' part.
pub(super) fn chips_markup() -> &'static Markup {
    markup_of(CHIPS)
}

/// A facet of a [`Crud`](super::Crud): a group of the values of one column, each with how many records hold it, as
/// the records' [`Faceted`] provider counts them under the criterion key `key` (`Table::filter` of `bails_sqlx`).
/// Several values ticked in a group keep the records with any of them; values of different groups, those with all.
pub struct Facet {
    key: Cow<'static, str>,
    caption: Cow<'static, str>,
    yes_no: bool,
    labels: Vec<(String, String)>,
    shown: usize,
    rows: usize,
    collapsed: bool,
    picker: Option<Cow<'static, str>>,
}

impl Facet {
    fn new(key: impl Into<Cow<'static, str>>, caption: impl Into<Cow<'static, str>>, yes_no: bool) -> Self {
        Self {
            key: key.into(),
            caption: caption.into(),
            yes_no,
            labels: Vec::new(),
            shown: SHOWN,
            rows: FACET_ROWS,
            collapsed: false,
            picker: None,
        }
    }

    /// The values of the column `key`, as text, an enum's, a text's or a reference's, shown with the label the
    /// provider reads, if any, and captioned by the text `caption`. Ticked, they are a [`Criterion::AnyOf`].
    pub fn values(key: impl Into<Cow<'static, str>>, caption: impl Into<Cow<'static, str>>) -> Self {
        Self::new(key, caption, false)
    }

    /// Yes and no, of the column `key`: ticked, one of them is a [`Criterion::Is`]; both keep every record.
    pub fn yes_no(key: impl Into<Cow<'static, str>>, caption: impl Into<Cow<'static, str>>) -> Self {
        Self::new(key, caption, true)
    }

    /// The same facet, showing each value of `labels` with its label, as an enum's values with their names.
    pub fn labels<V, L>(mut self, labels: impl IntoIterator<Item = (V, L)>) -> Self
    where
        V: Into<String>,
        L: Into<String>,
    {
        self.labels = labels
            .into_iter()
            .map(|(value, label)| (value.into(), label.into()))
            .collect();
        self
    }

    /// The same facet, showing its first `shown` values, those most held, until «More» shows the rest.
    pub fn shown(mut self, shown: usize) -> Self {
        self.shown = shown.clamp(1, MORE_SHOWN);
        self
    }

    /// The same facet, counting its values among the first `rows` records only, and one more (at least 1): when there
    /// are more, each count shows as at least so many, «1000+» (#900). [`FACET_ROWS`] unless told otherwise.
    pub fn rows(mut self, rows: usize) -> Self {
        self.rows = rows.max(1);
        self
    }

    /// The same facet, its group closed until its user opens it: it counts nothing while closed (#900).
    pub fn collapsed(mut self) -> Self {
        self.collapsed = true;
        self
    }

    /// The same facet, whose values are chosen in the panel that [picks](super::Crud::picks) as `picker` (#897), for
    /// a column that refers to a large table: its group shows the values chosen and a button that opens that panel's
    /// dialog, where the rows ticked become its values. Its values are counted only once chosen.
    pub fn picker(mut self, picker: impl Into<Cow<'static, str>>) -> Self {
        self.picker = Some(picker.into());
        self
    }

    /// The criterion of the values `chosen`; `None` for none, or for both yes and no.
    fn criterion(&self, chosen: &[String]) -> Option<Criterion> {
        if chosen.is_empty() {
            return None;
        }
        if self.yes_no {
            return match (
                chosen.iter().any(|value| value == YES),
                chosen.iter().any(|value| value == NO),
            ) {
                (true, false) => Some(Criterion::Is(true)),
                (false, true) => Some(Criterion::Is(false)),
                _ => None,
            };
        }
        Some(Criterion::any_of(chosen.iter().map(String::as_str)))
    }

    /// The label of `value` by the facet's labels, or the one the provider read.
    fn known_label(&self, value: &str, read: Option<&str>) -> Option<String> {
        self.labels
            .iter()
            .find(|(known, _)| known == value)
            .map(|(_, label)| label.clone())
            .or_else(|| read.map(str::to_owned))
    }

    /// How `value` shows: by the facet's labels, by the label the provider read, as yes or no, or as it is.
    fn label(&self, value: &str, read: Option<&str>, cx: &RenderContext<'_>) -> String {
        if let Some(label) = self.known_label(value, read) {
            return label;
        }
        if self.yes_no {
            let key = if value == YES {
                "antilia-crud-filter-yes"
            } else {
                "antilia-crud-filter-no"
            };
            return cx.text(key).unwrap_or_else(|_| value.to_owned());
        }
        value.to_owned()
    }

    /// The values the browser sent for the group that it may hold: yes and no, or any text, cut to
    /// [`filter::MAX_CHARS`] characters, at most [`MAX_VALUES`] of them, without repeats.
    fn taken(&self, input: &[String]) -> Vec<String> {
        let mut taken: Vec<String> = Vec::new();
        for sent in input {
            let value: String = sent.chars().take(filter::MAX_CHARS).collect();
            let known = !self.yes_no || value == YES || value == NO;
            if known && !value.is_empty() && !taken.contains(&value) {
                taken.push(value);
            }
            if taken.len() == MAX_VALUES {
                break;
            }
        }
        taken
    }
}

/// The values chosen in each group, the groups that show all their values, and those the user opened or closed
/// against their facet's start: kept in the panel's state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Chosen {
    values: BTreeMap<String, Vec<String>>,
    more: BTreeSet<String>,
    #[serde(default)]
    toggled: BTreeSet<String>,
    /// The labels of the values a picker chose, by the facet's key and the value (#897).
    #[serde(default)]
    labels: BTreeMap<String, BTreeMap<String, String>>,
}

impl Chosen {
    /// The values chosen of the facets `keeps` keeps, as a saved view gives them (#882): at most
    /// [`filter::MAX_VALUES`] a facet, each cut to [`filter::MAX_CHARS`] characters; every facet shows its first values.
    pub(super) fn checked(&self, keeps: impl Fn(&str) -> bool) -> Self {
        let values = self
            .values
            .iter()
            .filter(|(key, _)| keeps(key))
            .take(filter::MAX_CRITERIA)
            .map(|(key, values)| {
                let values = values
                    .iter()
                    .take(filter::MAX_VALUES)
                    .map(|value| value.chars().take(filter::MAX_CHARS).collect())
                    .collect();
                (key.clone(), values)
            })
            .collect();
        Self {
            values,
            more: BTreeSet::new(),
            toggled: BTreeSet::new(),
            labels: BTreeMap::new(),
        }
    }

    /// Chooses the value `criterion` asks of the facet `key`, in place of those it has, as a click on a bar of the
    /// panel's chart does: its chip shows it, and the facets sent next keep it. A key of no facet changes nothing shown.
    pub(super) fn choose(&mut self, key: &str, criterion: &Criterion) {
        let values = match criterion {
            Criterion::AnyOf(values) => values.clone(),
            Criterion::Refers(value) => vec![value.clone()],
            Criterion::Is(yes) => vec![if *yes { YES } else { NO }.to_owned()],
            _ => return,
        };
        self.labels.remove(key);
        self.values.insert(key.to_owned(), values);
    }

    /// Whether the group of `facet` is open, so it counts its values.
    fn opens(&self, facet: &Facet) -> bool {
        facet.collapsed == self.toggled.contains(&*facet.key)
    }

    /// The label a picker gave the value `value` of the facet `key`.
    fn picked_label(&self, key: &str, value: &str) -> Option<&str> {
        self.labels.get(key)?.get(value).map(String::as_str)
    }

    /// Every value chosen, with its facet's key, in the order of the facets.
    fn all<'c>(&'c self, facets: &'c [Facet]) -> impl Iterator<Item = (&'c Facet, &'c String)> {
        facets.iter().flat_map(move |facet| {
            self.values
                .get(&*facet.key)
                .into_iter()
                .flatten()
                .map(move |value| (facet, value))
        })
    }
}

/// The counts of the facets' values, from the records.
trait Counts: Send + Sync {
    fn counts<'a>(
        &'a self,
        facet: &'a Facet,
        filters: &'a Filters,
        max: usize,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<FacetCount>>>;

    /// The counts of several facets, each with the most values it asks for, from one reading of the records; `None`
    /// when each is to be counted on its own.
    fn at_once<'a>(
        &'a self,
        asked: &'a [FacetAsked<'a>],
        filters: &'a Filters,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Option<Vec<Vec<FacetCount>>>>>;

    fn matching<'a>(
        &'a self,
        facet: &'a Facet,
        filters: &'a Filters,
        term: &'a str,
        max: usize,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<FacetCount>>>;
}

impl<P: Faceted<Filter = Filters>> Counts for P {
    fn counts<'a>(
        &'a self,
        facet: &'a Facet,
        filters: &'a Filters,
        max: usize,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<FacetCount>>> {
        Box::pin(self.facet(&facet.key, filters, max, facet.rows, cx))
    }

    fn at_once<'a>(
        &'a self,
        asked: &'a [FacetAsked<'a>],
        filters: &'a Filters,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Option<Vec<Vec<FacetCount>>>>> {
        Box::pin(self.facets_at_once(asked, filters, cx))
    }

    fn matching<'a>(
        &'a self,
        facet: &'a Facet,
        filters: &'a Filters,
        term: &'a str,
        max: usize,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<FacetCount>>> {
        Box::pin(self.facet_matching(&facet.key, filters, term, max, facet.rows, cx))
    }
}

/// The facets of a panel, and its records, which count their values.
pub(super) struct Faceting {
    facets: Arc<Vec<Facet>>,
    counts: Arc<dyn Counts>,
}

impl Faceting {
    pub(super) fn new<P: Faceted<Filter = Filters> + 'static>(records: P) -> Self {
        Self {
            facets: Arc::new(Vec::new()),
            counts: Arc::new(records),
        }
    }

    /// Adds `facet`, in place of one of the same key.
    pub(super) fn push(&mut self, facet: Facet) {
        let facets = Arc::get_mut(&mut self.facets).expect("a panel's facets are added before it renders");
        facets.retain(|other| other.key != facet.key);
        facets.push(facet);
    }

    pub(super) fn is_empty(&self) -> bool {
        self.facets.is_empty()
    }

    /// Makes the values a picker announces it chose those of its facet (#897), and renders the panel's parts again.
    pub(super) fn hear_picked<T, R>(
        &self,
        state: &dyn Lens<T, Target = CrudState<R, Filters>>,
        announcement: &mut bails::Announcement<'_, T>,
    ) where
        T: 'static,
        R: 'static,
    {
        announcement.hear(|chosen: &Picked, tree: &mut T, cx: &mut EventContext<'_>| {
            let Some(crud) = state.get_mut(tree) else {
                return Ok(());
            };
            if apply_picked(crud, &self.facets, chosen) {
                let whole = crud.shows_groups();
                let path = cx.path().clone();
                refreshed(cx, &path, whole);
            }
            Ok(())
        });
    }

    fn loader<T, R>(
        &self,
        state: &Arc<dyn Lens<T, Target = CrudState<R, Filters>>>,
        master: &Option<Arc<MasterOf<T>>>,
    ) -> AllCounts<T, R> {
        AllCounts {
            state: Arc::clone(state),
            master: master.clone(),
            facets: Arc::clone(&self.facets),
            counts: Arc::clone(&self.counts),
        }
    }

    /// The part at the side of the rows: the form of the groups, the facets' and then those of the panel's `filters`.
    pub(super) fn part<T, R>(
        &self,
        state: &Arc<dyn Lens<T, Target = CrudState<R, Filters>>>,
        filters: &Arc<Vec<ColumnFilter>>,
        master: &Option<Arc<MasterOf<T>>>,
    ) -> impl Component<T> + use<T, R>
    where
        T: Send + Sync + 'static,
        R: Send + Sync + 'static,
    {
        let apply = Arc::clone(state);
        let facets = Arc::clone(&self.facets);
        let columns = Arc::clone(filters);
        Container::new(facet_view::Facets {
            form: Form::new(facet_view::facets::Form {
                messages: FeedbackPanel::of(""),
                filters: typed::Groups::new(filters, state),
                groups: Groups {
                    facets: Arc::clone(&self.facets),
                    state: Arc::clone(state),
                    loader: self.loader(state, master),
                    counts: Arc::clone(&self.counts),
                },
                apply: look::dressed(
                    Button::new(|_: &mut T, _: &mut EventContext<'_>| {}),
                    &[Part::BUTTON, Part::BUTTON_PRIMARY],
                ),
            })
            // A form around the panel leaves the facets alone (#163).
            .independent()
            .on_submit(move |state: &mut T, cx: &mut EventContext<'_>| {
                if let Some(crud) = apply.get_mut(state) {
                    narrow(crud, &facets);
                    typed::apply(crud, &columns);
                }
                let whole = apply.get(state).is_some_and(CrudState::shows_groups);
                let crud = cx.around(FACETS);
                refreshed(cx, &crud, whole);
            }),
        })
    }

    /// The part above the rows: a chip for each value chosen, which takes it away, and «Clear all», which takes the
    /// criteria of the panel's `filters` away too.
    pub(super) fn chips<T, R>(
        &self,
        state: &Arc<dyn Lens<T, Target = CrudState<R, Filters>>>,
        filters: &Arc<Vec<ColumnFilter>>,
        master: &Option<Arc<MasterOf<T>>>,
    ) -> impl Component<T> + use<T, R>
    where
        T: Send + Sync + 'static,
        R: Send + Sync + 'static,
    {
        let keys = {
            let state = Arc::clone(state);
            let facets = Arc::clone(&self.facets);
            move |shown: &T| -> Vec<usize> {
                let count = state.get(shown).map_or(0, |crud| crud.faceting.all(&facets).count());
                (0..count).collect()
            }
        };
        let loader = self.loader(state, master);
        let row = {
            let state = Arc::clone(state);
            let facets = Arc::clone(&self.facets);
            move |n: usize| facet_view::chips::Chip {
                caption: Label::new(ChipCaption {
                    state: Arc::clone(&state),
                    facets: Arc::clone(&facets),
                    n,
                }),
                text: Label::new(ChipText {
                    state: Arc::clone(&state),
                    facets: Arc::clone(&facets),
                    loader: loader.clone(),
                    n,
                }),
                remove: {
                    let state = Arc::clone(&state);
                    let facets = Arc::clone(&facets);
                    Link::new(move |shown: &mut T, cx: &mut EventContext<'_>| {
                        if let Some(crud) = state.get_mut(shown) {
                            let chosen = crud
                                .faceting
                                .all(&facets)
                                .nth(n)
                                .map(|(facet, value)| (facet.key.to_string(), value.clone()));
                            if let Some((key, value)) = chosen {
                                if let Some(values) = crud.faceting.values.get_mut(&key) {
                                    values.retain(|other| *other != value);
                                }
                                narrow(crud, &facets);
                            }
                        }
                        let whole = state.get(shown).is_some_and(CrudState::shows_groups);
                        let crud = cx.around(CHIPS);
                        refreshed(cx, &crud, whole);
                    })
                },
            }
        };
        let clear = {
            let state = Arc::clone(state);
            let facets = Arc::clone(&self.facets);
            let columns = Arc::clone(filters);
            Link::new(move |shown: &mut T, cx: &mut EventContext<'_>| {
                if let Some(crud) = state.get_mut(shown) {
                    crud.faceting.values.clear();
                    narrow(crud, &facets);
                    typed::clear(crud, &columns);
                }
                let whole = state.get(shown).is_some_and(CrudState::shows_groups);
                let crud = cx.around(CHIPS);
                refreshed(cx, &crud, whole);
            })
        };
        let any = {
            let state = Arc::clone(state);
            let facets = Arc::clone(&self.facets);
            let columns = Arc::clone(filters);
            move |shown: &T| {
                state
                    .get(shown)
                    .is_some_and(|crud| crud.faceting.all(&facets).next().is_some() || typed::applied(crud, &columns))
            }
        };
        Container::new(facet_view::Chips {
            chip: ListView::new(keys, row),
            clear: clear.visible_when(any),
        })
        .with_markup_id()
        .loads(self.loader(state, master))
    }
}

/// Writes the criteria of the values chosen into the table's filters, which show their records from the first page.
fn narrow<R>(crud: &mut CrudState<R, Filters>, facets: &[Facet]) {
    let mut filter = crud.table.filter().clone();
    for facet in facets {
        let chosen = crud.faceting.values.get(&*facet.key).map_or(&[][..], Vec::as_slice);
        filter.set(&facet.key, facet.criterion(chosen));
    }
    crud.table.set_filter(filter);
    let Chosen { values, labels, .. } = &mut crud.faceting;
    labels.retain(|key, labels| {
        let kept = values.get(key).map_or(&[][..], Vec::as_slice);
        labels.retain(|value, _| kept.contains(value));
        !labels.is_empty()
    });
}

/// Makes the values a picker chose (#897) those of its facet, if it is one of `facets`; `false` when it is not.
fn apply_picked<R>(crud: &mut CrudState<R, Filters>, facets: &[Facet], picked: &Picked) -> bool {
    let Some(facet) = facets
        .iter()
        .find(|facet| facet.picker.is_some() && facet.key == picked.facet)
    else {
        return false;
    };
    let values: Vec<String> = picked.values.iter().map(|(value, _)| value.clone()).collect();
    let taken = facet.taken(&values);
    let labels: BTreeMap<String, String> = picked
        .values
        .iter()
        .filter(|(value, _)| taken.contains(value))
        .filter_map(|(value, label)| Some((value.clone(), label.clone()?)))
        .collect();
    let key = facet.key.to_string();
    if taken.is_empty() {
        crud.faceting.values.remove(&key);
    } else {
        crud.faceting.values.insert(key.clone(), taken);
    }
    crud.faceting.labels.insert(key, labels);
    narrow(crud, facets);
    true
}

/// Renders the facets, the chips and the table again by Ajax, after the choices changed; without it, the browser
/// loads the whole page.
///
/// The `whole` panel while it shows its groups (#883).
fn refreshed(cx: &mut EventContext<'_>, crud: &ComponentPath, whole: bool) {
    if whole {
        super::refresh(cx, crud, true);
    } else if cx.is_ajax() {
        cx.add_path(below(crud, &[FACETS, "form"]));
        cx.add_path_inside(crud, CHIPS);
        table::reload(cx, &below(crud, &[TABLE]));
    }
}

/// The filters a facet's values are counted under: the table's, without the facet's own criterion, so its counts show
/// what ticking another of its values gives.
fn counted_under<R>(crud: &CrudState<R, Filters>, facet: &Facet) -> Filters {
    let mut filters = crud.table.filter().clone();
    filters.set(&facet.key, None);
    filters
}

/// How many records hold a value, as a group shows it: «1000+» when more may hold it.
fn counted(count: &FacetCount) -> String {
    if count.more {
        format!("{}+", count.count)
    } else {
        count.count.to_string()
    }
}

/// How many values of `facet` its group asks for: one past those it shows, so it knows whether there are more; those
/// chosen for a picker's, none before one is.
fn asked(chosen: &Chosen, facet: &Facet) -> usize {
    if facet.picker.is_some() {
        chosen.values.get(&*facet.key).map_or(0, Vec::len)
    } else if chosen.more.contains(&*facet.key) {
        MORE_SHOWN + 1
    } else {
        facet.shown + 1
    }
}

/// Loads the counts of every facet for a request, together: a query a group, run at once.
struct AllCounts<T, R> {
    state: Arc<dyn Lens<T, Target = CrudState<R, Filters>>>,
    master: Option<Arc<MasterOf<T>>>,
    facets: Arc<Vec<Facet>>,
    counts: Arc<dyn Counts>,
}

impl<T, R> Clone for AllCounts<T, R> {
    fn clone(&self) -> Self {
        Self {
            state: Arc::clone(&self.state),
            master: self.master.clone(),
            facets: Arc::clone(&self.facets),
            counts: Arc::clone(&self.counts),
        }
    }
}

/// The counts a group loads: its values most held, and those of its values chosen that are not among them, as one
/// picked from its search box.
#[derive(Clone, Default)]
struct Loaded {
    held: Vec<FacetCount>,
    chosen: Vec<FacetCount>,
}

impl<T: 'static, R: 'static> Loader<T> for AllCounts<T, R> {
    /// A detail's id of its master's row, none for a panel that is no detail (#1003), and each facet's key, the
    /// filters its values are counted under, as JSON, how many it asks for, none while its group is closed, and its
    /// values chosen.
    type Key = (Option<Option<MasterKey>>, Vec<(String, String, usize, Vec<String>)>);
    type Value = Vec<Loaded>;

    fn key(&self, state: &T) -> Self::Key {
        let master = self.master.as_ref().map(|master| master(state));
        let Some(crud) = self.state.get(state) else {
            return (master, Vec::new());
        };
        let facets = self
            .facets
            .iter()
            .map(|facet| {
                let mut filters = counted_under(crud, facet);
                if facet.picker.is_some() {
                    // A picker's facet counts the values chosen alone, of a table too large to count them all.
                    let chosen = crud.faceting.values.get(&*facet.key).map_or(&[][..], Vec::as_slice);
                    filters.set(&facet.key, facet.criterion(chosen));
                }
                let filters = serde_json::to_string(&filters).unwrap_or_default();
                let chosen = if facet.yes_no {
                    Vec::new()
                } else {
                    crud.faceting.values.get(&*facet.key).cloned().unwrap_or_default()
                };
                let asked = if crud.faceting.opens(facet) {
                    asked(&crud.faceting, facet)
                } else {
                    0
                };
                (facet.key.to_string(), filters, asked, chosen)
            })
            .collect();
        (master, facets)
    }

    /// Those counted under the same filters in one query, if the records can (#1804), else a query a group, but a closed
    /// one, and a second one for a group whose values chosen are not all among those
    /// most held, as its chips name them; a detail's within its master's row, and none without it.
    async fn load(&self, (master, key): &Self::Key, cx: &PageContext<'_>) -> Result<Self::Value> {
        let Some(master) = MasterKey::checked(master.as_ref().map(Option::as_ref), *cx).await? else {
            return Ok(Vec::new());
        };
        let cx = &within(&master, *cx);
        let mut together = self.together(key, cx).await?;
        let asked = key.iter().enumerate().map(|(n, (key, filters, max, chosen))| {
            let counted = together.remove(&n);
            async move {
                let facet = self
                    .facets
                    .iter()
                    .find(|facet| facet.key == *key)
                    .ok_or_else(|| Error::new(ErrorKind::Internal, format!("no facet {key:?}")))?;
                let mut filters: Filters = serde_json::from_str(filters)
                    .map_err(|error| Error::internal("the filters of a facet's counts", error))?;
                let held = match counted {
                    Some(counted) => counted,
                    None if *max == 0 => Vec::new(),
                    None => {
                        self.counts
                            .counts(facet, &filters, (*max).min(MAX_FACET_VALUES), cx)
                            .await?
                    }
                };
                let missing: Vec<&str> = chosen
                    .iter()
                    .filter(|value| !held.iter().any(|count| count.value == **value))
                    .map(String::as_str)
                    .collect();
                let chosen = if missing.is_empty() {
                    Vec::new()
                } else {
                    filters.set(key, Some(Criterion::any_of(missing.iter().copied())));
                    self.counts.counts(facet, &filters, missing.len(), cx).await?
                };
                Ok::<_, Error>(Loaded { held, chosen })
            }
        });
        try_join_all(asked).await
    }
}

impl<T: 'static, R: 'static> AllCounts<T, R> {
    /// The counts of the facets of `key` that several ask under the same filters, by their places, where the records
    /// count them from one reading.
    async fn together(
        &self,
        key: &[(String, String, usize, Vec<String>)],
        cx: &PageContext<'_>,
    ) -> Result<BTreeMap<usize, Vec<FacetCount>>> {
        let mut alike: BTreeMap<&str, Vec<(usize, FacetAsked<'_>)>> = BTreeMap::new();
        for (n, (key, filters, max, _)) in key.iter().enumerate() {
            let Some(facet) = self.facets.iter().find(|facet| facet.key == *key && *max > 0) else {
                continue;
            };
            let asked = FacetAsked {
                key,
                max: (*max).min(MAX_FACET_VALUES),
                rows: facet.rows,
            };
            alike.entry(filters).or_default().push((n, asked));
        }
        let read = alike
            .into_iter()
            .filter(|(_, facets)| facets.len() > 1)
            .map(|(filters, facets)| async move {
                let filters: Filters = serde_json::from_str(filters)
                    .map_err(|error| Error::internal("the filters of the facets' counts", error))?;
                let (places, asked): (Vec<_>, Vec<_>) = facets.into_iter().unzip();
                let counted = self.counts.at_once(&asked, &filters, cx).await?.unwrap_or_default();
                Ok::<_, Error>(places.into_iter().zip(counted).collect::<Vec<_>>())
            });
        Ok(try_join_all(read).await?.into_iter().flatten().collect())
    }
}

/// The counts of the facet `n`, as this request loaded them.
fn loaded_of<T: 'static, R: 'static>(loader: &AllCounts<T, R>, n: usize, state: &T) -> Loaded {
    Load::new(loader.clone(), move |all: &Vec<Loaded>| {
        all.get(n).cloned().unwrap_or_default()
    })
    .get(state)
}

/// The counts of the values of the facet `n` most held, as this request loaded them.
fn counts_of<T: 'static, R: 'static>(loader: &AllCounts<T, R>, n: usize, state: &T) -> Vec<FacetCount> {
    loaded_of(loader, n, state).held
}

/// The groups of the facets, each under its key.
struct Groups<T, R> {
    facets: Arc<Vec<Facet>>,
    state: Arc<dyn Lens<T, Target = CrudState<R, Filters>>>,
    loader: AllCounts<T, R>,
    counts: Arc<dyn Counts>,
}

impl<T, R> Groups<T, R>
where
    T: Send + Sync + 'static,
    R: Send + Sync + 'static,
{
    /// The group of the facet `n`.
    fn group(&self, n: usize) -> Box<dyn Component<T>> {
        let facet = &self.facets[n];
        let key = facet.key.to_string();
        let more = {
            let key = key.clone();
            self.toggle(move |chosen: &mut Chosen| {
                chosen.more.insert(key.clone());
            })
        };
        let less = {
            let key = key.clone();
            self.toggle(move |chosen: &mut Chosen| {
                chosen.more.remove(&key);
            })
        };
        let values = Values {
            facets: Arc::clone(&self.facets),
            n,
            state: Arc::clone(&self.state),
            loader: self.loader.clone(),
        };
        let state = Arc::clone(&self.state);
        let facets = Arc::clone(&self.facets);
        let values = values
            .loads(self.loader.clone())
            .on_change(move |shown: &mut T, cx: &mut EventContext<'_>| {
                if let Some(crud) = state.get_mut(shown) {
                    narrow(crud, &facets);
                }
                let whole = state.get(shown).is_some_and(CrudState::shows_groups);
                let crud = cx.around(FACETS);
                refreshed(cx, &crud, whole);
            });
        let open = {
            let state = Arc::clone(&self.state);
            let key = key.clone();
            move |shown: &T| state.get(shown).is_some_and(|crud| crud.faceting.more.contains(&key))
        };
        let closed = {
            let open = open.clone();
            move |shown: &T| !open(shown)
        };
        let has_more = {
            let state = Arc::clone(&self.state);
            let facets = Arc::clone(&self.facets);
            let loader = self.loader.clone();
            move |shown: &T| {
                let Some(crud) = state.get(shown) else {
                    return false;
                };
                facets[n].picker.is_none()
                    && counts_of(&loader, n, shown).len() > facets[n].shown
                    && !crud.faceting.more.contains(&*facets[n].key)
            }
        };
        let many = {
            let facets = Arc::clone(&self.facets);
            let loader = self.loader.clone();
            move |shown: &T| {
                facets[n].picker.is_none() && !facets[n].yes_no && counts_of(&loader, n, shown).len() > facets[n].shown
            }
        };
        let picks = facet.picker.is_some();
        let pick = {
            let state = Arc::clone(&self.state);
            let facets = Arc::clone(&self.facets);
            Button::new(move |shown: &mut T, cx: &mut EventContext<'_>| {
                let facet = &facets[n];
                let Some(picker) = &facet.picker else {
                    return;
                };
                let chosen = state
                    .get(shown)
                    .and_then(|crud| crud.faceting.values.get(&*facet.key))
                    .cloned()
                    .unwrap_or_default();
                let from = cx.around(FACETS);
                cx.announce(Pick {
                    picker: picker.to_string(),
                    from,
                    facet: facet.key.to_string(),
                    caption: facet.caption.to_string(),
                    chosen,
                });
            })
            .skip_validation()
        };
        let expanded = {
            let state = Arc::clone(&self.state);
            let facets = Arc::clone(&self.facets);
            move |shown: &T| state.get(shown).is_none_or(|crud| crud.faceting.opens(&facets[n]))
        };
        let toggled = {
            let state = Arc::clone(&self.state);
            let facets = Arc::clone(&self.facets);
            move |shown: &mut T, cx: &mut EventContext<'_>| {
                let Ok(Some(open)) = cx.param::<bool>(OPEN_FIELD) else {
                    return;
                };
                let Some(crud) = state.get_mut(shown) else {
                    return;
                };
                let facet = &facets[n];
                if crud.faceting.opens(facet) == open {
                    return;
                }
                if !crud.faceting.toggled.remove(&*facet.key) {
                    crud.faceting.toggled.insert(facet.key.to_string());
                }
                // An opened group counts its values now; a closed one keeps what it shows.
                if open {
                    cx.add_self();
                }
            }
        };
        let expanded_too = expanded.clone();
        Box::new(
            Container::new(facet_view::Group {
                caption: Label::new(Constant(Text::new(facet.caption.clone()))),
                // Whether the group has many values is known once they are loaded, as for «More».
                search: self
                    .search(n)
                    .set_attribute("hidden", move |shown: &T| (!many(shown)).then_some("hidden")),
                values,
                // Whether there are more values is known once they are loaded, after the visibility was asked.
                more: look::dressed(more, &[Part::BUTTON])
                    .visible_when(closed)
                    .set_attribute("hidden", move |shown: &T| (!has_more(shown)).then_some("hidden")),
                less: look::dressed(less, &[Part::BUTTON]).visible_when(open),
                pick: look::dressed(pick, &[Part::BUTTON]).visible_when(Constant(picks)),
            })
            .with_markup_id()
            // The group tells the server when its user opens or closes it, as a remembering collapsible panel.
            .set_attribute("open", move |shown: &T| expanded(shown).then_some("open"))
            .set_attribute(EXPANDED, move |shown: &T| {
                Some(if expanded_too(shown) { "true" } else { "false" })
            })
            .on(TOGGLE_EVENT, toggled)
            .ajax_attributes(TOGGLE_EVENT, AjaxAttributes::new().no_veil().fired_by_script()),
        )
    }

    /// The search box of the group of the facet `n`: a value picked is chosen, as one ticked.
    fn search(&self, n: usize) -> impl Component<T> + use<T, R> {
        let state = Arc::clone(&self.state);
        let facets = Arc::clone(&self.facets);
        let matching = Matching {
            facets: Arc::clone(&self.facets),
            n,
            state: Arc::clone(&self.state),
            master: self.loader.master.clone(),
            counts: Arc::clone(&self.counts),
        };
        FindAutocomplete::new(
            matching,
            move |shown: &mut T, picked: FacetCount, cx: &mut EventContext<'_>| {
                if let Some(crud) = state.get_mut(shown) {
                    let values = crud.faceting.values.entry(facets[n].key.to_string()).or_default();
                    if !values.contains(&picked.value) && values.len() < MAX_VALUES {
                        values.push(picked.value);
                    }
                    narrow(crud, &facets);
                }
                let whole = state.get(shown).is_some_and(CrudState::shows_groups);
                let crud = cx.around(FACETS);
                refreshed(cx, &crud, whole);
            },
        )
        .max_choices(SEARCHED)
        .row(TrustedHtml::trust(
            "{{{@labelMatch}}} <span class=\"antilia-crud-facet-count\">{{count}}</span>",
        ))
    }

    /// A button of the group that changes which values it shows with `change`, and renders it again.
    fn toggle<C>(&self, change: C) -> impl Component<T> + use<T, R, C>
    where
        C: Fn(&mut Chosen) + Send + Sync + 'static,
    {
        let state = Arc::clone(&self.state);
        Button::new(move |shown: &mut T, cx: &mut EventContext<'_>| {
            if let Some(crud) = state.get_mut(shown) {
                change(&mut crud.faceting);
            }
            if cx.is_ajax() {
                let group = cx.path().parent().unwrap_or_default();
                cx.add_path(&group);
            }
        })
        .skip_validation()
    }
}

impl<T, R> Component<T> for Groups<T, R>
where
    T: Send + Sync + 'static,
    R: Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.open_tag(markup);
        for (n, facet) in self.facets.iter().enumerate() {
            if !ComponentPath::is_valid_segment(&facet.key) {
                return Err(Error::new(
                    ErrorKind::Internal,
                    format!(
                        "the key `{}` of a facet of the CRUD panel at `{}` is no path segment (ASCII letters, digits, \
                         `_` and `-`)",
                        facet.key,
                        cx.path()
                    ),
                ));
            }
            cx.render_child(&facet.key, &*self.group(n), markup_of("group"), state)?;
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn head(&self, _state: &T, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::COLLAPSIBLE_JS.url());
        Ok(())
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &T, id: &str) -> Option<Child<'a, T>> {
        let n = self.facets.iter().position(|facet| facet.key == id)?;
        Some(Child::owned(self.group(n), markup_of("group")))
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        for (n, facet) in self.facets.iter().enumerate() {
            visit(&facet.key, Child::owned(self.group(n), markup_of("group")))?;
        }
        Ok(())
    }
}

/// The check boxes of a group's values, each with its count: those most held, then those chosen that are not among
/// them. It takes any value the browser sends, as a criterion's bound value, never written into SQL.
struct Values<T, R> {
    facets: Arc<Vec<Facet>>,
    n: usize,
    state: Arc<dyn Lens<T, Target = CrudState<R, Filters>>>,
    loader: AllCounts<T, R>,
}

impl<T, R> Component<T> for Values<T, R>
where
    T: Send + Sync + 'static,
    R: Send + Sync + 'static,
{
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
        input::expect_element(markup, &["ul"], "the values of a facet")?;
        let facet = &self.facets[self.n];
        let name = input::control_name(cx, markup)?;
        let id = cx.markup_id(markup).unwrap_or_default();
        let crud = self.state.get(state);
        let chosen: Vec<String> = match cx.input() {
            Some(input) => facet.taken(input),
            None => crud
                .and_then(|crud| crud.faceting.values.get(&*facet.key))
                .cloned()
                .unwrap_or_default(),
        };
        let Loaded {
            held: mut counts,
            chosen: picked,
        } = loaded_of(&self.loader, self.n, state);
        let shown = match crud {
            _ if facet.picker.is_some() => counts.len(),
            Some(crud) if crud.faceting.more.contains(&*facet.key) => MORE_SHOWN,
            _ => facet.shown,
        };
        let rest = counts.split_off(shown.min(counts.len()));
        for value in &chosen {
            if !counts.iter().any(|count| count.value == *value) {
                let held = rest.iter().chain(&picked).find(|count| count.value == *value).cloned();
                counts.push(held.unwrap_or_else(|| FacetCount::new(value.clone(), 0)));
            }
        }
        let shown: Vec<(String, String, String)> = counts
            .iter()
            .map(|count| {
                let picked = crud.and_then(|crud| crud.faceting.picked_label(&facet.key, &count.value));
                (
                    count.value.clone(),
                    facet.label(&count.value, count.label.as_deref().or(picked), cx),
                    counted(count),
                )
            })
            .collect();
        cx.set_attribute("role", "group");
        let caption = cx.text(&facet.caption)?;
        cx.set_attribute("aria-label", &caption);
        if facet.picker.is_some() {
            cx.append_attribute("class", PICKED_CLASS, " ");
        }
        cx.open_tag(markup);
        let enabled = cx.is_enabled();
        let out = cx.out();
        for (index, (value, label, count)) in shown.iter().enumerate() {
            out.markup("<li class=\"antilia-crud-facet-value\"><label><input type=\"checkbox\"");
            out.attribute("id", &format!("{id}.{index}"));
            out.attribute("name", &name);
            out.attribute("value", value);
            if chosen.contains(value) {
                out.markup(" checked");
            }
            if !enabled {
                out.markup(" disabled");
            }
            out.markup("> <span class=\"antilia-crud-facet-label\">");
            out.text(label);
            out.markup("</span> <span class=\"antilia-crud-facet-count\">");
            out.text(count);
            out.markup("</span></label></li>");
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn form_part(&self) -> Option<FormPart<'_, T>> {
        Some(FormPart::Field(self))
    }
}

impl<T, R> Field<T> for Values<T, R>
where
    T: Send + Sync + 'static,
    R: Send + Sync + 'static,
{
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut T,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        let facet = &self.facets[self.n];
        let taken = facet.taken(input);
        if let Some(crud) = self.state.get_mut(state) {
            if taken.is_empty() {
                crud.faceting.values.remove(&*facet.key);
            } else {
                crud.faceting.values.insert(facet.key.to_string(), taken);
            }
        }
        Box::pin(ready(Ok(())))
    }
}

/// The caption of the chip `n`: its facet's.
struct ChipCaption<T, R> {
    state: Arc<dyn Lens<T, Target = CrudState<R, Filters>>>,
    facets: Arc<Vec<Facet>>,
    n: usize,
}

impl<T: 'static, R: 'static> Model<T> for ChipCaption<T, R> {
    type Value = Text;

    fn get(&self, state: &T) -> Text {
        let caption = self
            .state
            .get(state)
            .and_then(|crud| crud.faceting.all(&self.facets).nth(self.n))
            .map_or(Cow::Borrowed(""), |(facet, _)| facet.caption.clone());
        Text::new(caption)
    }
}

/// The text of the chip `n`: the value's label.
struct ChipText<T, R> {
    state: Arc<dyn Lens<T, Target = CrudState<R, Filters>>>,
    facets: Arc<Vec<Facet>>,
    loader: AllCounts<T, R>,
    n: usize,
}

impl<T: 'static, R: 'static> Model<T> for ChipText<T, R> {
    type Value = Shown;

    fn get(&self, state: &T) -> Shown {
        let Some(crud) = self.state.get(state) else {
            return Shown::default();
        };
        let Some((facet, value)) = crud.faceting.all(&self.facets).nth(self.n) else {
            return Shown::default();
        };
        let n = self.facets.iter().position(|other| other.key == facet.key).unwrap_or(0);
        let Loaded { held, chosen } = loaded_of(&self.loader, n, state);
        let read = held
            .into_iter()
            .chain(chosen)
            .find(|count| count.value == *value)
            .and_then(|count| count.label)
            .or_else(|| crud.faceting.picked_label(&facet.key, value).map(str::to_owned));
        Shown {
            value: value.clone(),
            read,
            facet: Some(Arc::clone(&self.facets)).zip(Some(n)),
        }
    }
}

/// A value of a facet as a chip shows it: see [`Facet::label`].
#[derive(Default)]
struct Shown {
    value: String,
    read: Option<String>,
    facet: Option<(Arc<Vec<Facet>>, usize)>,
}

impl LabelValue for Shown {
    fn into_label(self, cx: &RenderContext<'_>) -> Result<String> {
        Ok(match &self.facet {
            Some((facets, n)) => facets[*n].label(&self.value, self.read.as_deref(), cx),
            None => self.value,
        })
    }
}

/// The values of a facet whose text or label holds what was typed into its group's search box, each with how many
/// records hold it under the other groups' choices, the filters and the search, as the records count them: what was
/// typed is a bound value, never written into SQL. A key the browser sends is one of the facet's values that some
/// record holds.
struct Matching<T, R> {
    facets: Arc<Vec<Facet>>,
    n: usize,
    state: Arc<dyn Lens<T, Target = CrudState<R, Filters>>>,
    master: Option<Arc<MasterOf<T>>>,
    counts: Arc<dyn Counts>,
}

impl<T, R> ChoiceProvider<T> for Matching<T, R>
where
    T: Send + Sync + 'static,
    R: Send + Sync + 'static,
{
    type Choice = FacetCount;

    fn search<'a>(
        &'a self,
        term: &'a str,
        max: usize,
        state: &'a T,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<FacetCount>>> {
        let facet = &self.facets[self.n];
        let filters = self.state.get(state).map(|crud| counted_under(crud, facet));
        let term: String = term.chars().take(filter::MAX_CHARS).collect();
        let master = self.master.as_ref().map(|master| master(state));
        Box::pin(async move {
            let Some(filters) = filters else {
                return Ok(Vec::new());
            };
            // A detail's values are those of its master's row (#1003), none without it.
            let Some(master) = MasterKey::checked(master.as_ref().map(Option::as_ref), *cx).await? else {
                return Ok(Vec::new());
            };
            let cx = within(&master, *cx);
            self.counts
                .matching(facet, &filters, &term, max.min(MAX_FACET_VALUES), &cx)
                .await
        })
    }

    fn key(&self, choice: &FacetCount) -> String {
        choice.value.clone()
    }

    fn label(&self, choice: &FacetCount) -> String {
        self.facets[self.n]
            .known_label(&choice.value, choice.label.as_deref())
            .unwrap_or_else(|| choice.value.clone())
    }

    fn field(&self, choice: &FacetCount, name: &str) -> Option<String> {
        (name == "count").then(|| counted(choice))
    }

    /// The value `key` as the records count it under the group's own criterion of that value alone.
    fn choice<'a>(&'a self, key: &'a str, state: &'a T, cx: &'a PageContext<'_>) -> BoxFuture<'a, Option<FacetCount>> {
        let facet = &self.facets[self.n];
        let filters = self.state.get(state).map(|crud| counted_under(crud, facet));
        Box::pin(async move {
            let mut filters = filters?;
            if key.is_empty() || key.chars().count() > filter::MAX_CHARS {
                return None;
            }
            filters.set(&facet.key, Some(Criterion::any_of([key])));
            let counts = self.counts.counts(facet, &filters, 1, cx).await.ok()?;
            counts.into_iter().find(|count| count.value == key)
        })
    }
}
