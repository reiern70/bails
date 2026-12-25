//! The filters of a CRUD panel above its table (#869): a field for each column, by the column's type, whose criteria
//! the panel writes into its table's [`Filters`] when the form is sent, with JavaScript or without. A panel with
//! facets shows them in the facets' form instead, each a collapsible group after the facets' (#896).

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use bails::data::filter::{self, Date, Number};
use bails::data::{Criterion, CrudProvider, Filters, Reference, Searched};
use bails::form::{ChoiceRenderer, Convert, FeedbackPanel, ValidationError};
use bails::{
    Args, BoxFuture, Button, CheckBoxMultipleChoice, Child, Component, ComponentPath, Constant, Container, Error,
    ErrorKind, EventContext, Form, Label, Lens, Markup, PageContext, RenderContext, Result, Template, Text, TextField,
};
use serde::{Deserialize, Serialize};

use super::{CrudState, Lookup, below};
use crate::look::{self, Part};
use crate::{Autocomplete, ChoiceProvider, CollapsiblePanel, DatePicker, Dropdown, table};

#[bails::template("filters.html")]
struct FilterView;

/// The panel's part that holds the filters, and its element.
pub(super) const FILTERS: &str = "filters";

/// The most characters a bound of a range takes: a number or a day.
const BOUND_CHARS: usize = 64;

/// The values of a yes-or-no filter's choices: none, yes and no.
const ANY: &str = "";
const YES: &str = "yes";
const NO: &str = "no";

/// The markup of the part `id` of `filters.html`.
fn markup_of(id: &str) -> &'static Markup {
    <FilterView<(), (), (), (), (), (), (), ()> as Template>::markup()
        .find(id)
        .unwrap_or_else(|| panic!("filters.html has no `{id}`"))
}

/// A filter of a [`Crud`](super::Crud) above its table, on one column of its records: the column's key, as the
/// records' provider names its criterion (`Table::filter` of `bails_sqlx`), the text of its caption, and what it
/// asks, by the column's type.
pub struct ColumnFilter {
    key: Cow<'static, str>,
    caption: Cow<'static, str>,
    kind: Kind,
}

/// What a filter asks.
enum Kind {
    /// A text the column holds: [`Criterion::Contains`].
    Text,
    /// A number from, to, or between: [`Criterion::Between`].
    Range,
    /// A day from, to, or between: [`Criterion::Dates`].
    Dates,
    /// Some of these values, each with its label: [`Criterion::AnyOf`].
    Values(Arc<Vec<(String, String)>>),
    /// Yes, no, or either: [`Criterion::Is`].
    YesNo,
    /// A row of another table, chosen by an auto-complete: [`Criterion::Refers`].
    Refers(Arc<dyn References>),
}

impl ColumnFilter {
    fn new(key: impl Into<Cow<'static, str>>, caption: impl Into<Cow<'static, str>>, kind: Kind) -> Self {
        Self {
            key: key.into(),
            caption: caption.into(),
            kind,
        }
    }

    /// A text the column `key` holds, whatever its case, captioned by the text `caption`.
    pub fn text(key: impl Into<Cow<'static, str>>, caption: impl Into<Cow<'static, str>>) -> Self {
        Self::new(key, caption, Kind::Text)
    }

    /// A number of the column `key` at least one, at most another, or between both.
    pub fn range(key: impl Into<Cow<'static, str>>, caption: impl Into<Cow<'static, str>>) -> Self {
        Self::new(key, caption, Kind::Range)
    }

    /// A day of the column `key` from one, to another, or between both.
    pub fn dates(key: impl Into<Cow<'static, str>>, caption: impl Into<Cow<'static, str>>) -> Self {
        Self::new(key, caption, Kind::Dates)
    }

    /// Some of `values` of the column `key`, each a check box: the value, as the column holds it as text, and its
    /// label, shown as it is. At most [`filter::MAX_VALUES`] of them.
    pub fn values<V, L>(
        key: impl Into<Cow<'static, str>>,
        caption: impl Into<Cow<'static, str>>,
        values: impl IntoIterator<Item = (V, L)>,
    ) -> Self
    where
        V: Into<String>,
        L: Into<String>,
    {
        let values = values
            .into_iter()
            .take(filter::MAX_VALUES)
            .map(|(value, label)| (value.into(), label.into()))
            .collect();
        Self::new(key, caption, Kind::Values(Arc::new(values)))
    }

    /// Yes, no, or either, of the column `key`.
    pub fn yes_no(key: impl Into<Cow<'static, str>>, caption: impl Into<Cow<'static, str>>) -> Self {
        Self::new(key, caption, Kind::YesNo)
    }

    /// The row of another table the column `key` refers to, chosen by an auto-complete of `lookup`'s records.
    pub fn refers<P>(
        key: impl Into<Cow<'static, str>>,
        caption: impl Into<Cow<'static, str>>,
        lookup: Lookup<P>,
    ) -> Self
    where
        P: CrudProvider<Filter: Searched> + 'static,
    {
        Self::new(key, caption, Kind::Refers(Arc::new(lookup)))
    }

    /// The criterion `draft` asks; `None` for one that keeps every record.
    fn criterion(&self, draft: &Draft) -> Option<Criterion> {
        let criterion = match &self.kind {
            Kind::Text => Criterion::contains(&draft.from),
            Kind::Range => Criterion::Between(read_number(&draft.from), read_number(&draft.to)),
            Kind::Dates => Criterion::Dates(Date::parse(&draft.from), Date::parse(&draft.to)),
            Kind::Values(values) => {
                let chosen = draft
                    .values
                    .iter()
                    .filter(|value| values.iter().any(|(known, _)| known == *value));
                let criterion = Criterion::any_of(chosen.map(String::as_str));
                if matches!(&criterion, Criterion::AnyOf(chosen) if chosen.is_empty()) {
                    return None;
                }
                criterion
            }
            Kind::YesNo => match draft.from.as_str() {
                YES => Criterion::Is(true),
                NO => Criterion::Is(false),
                _ => return None,
            },
            Kind::Refers(_) => Criterion::refers(&draft.refers.as_ref()?.id),
        };
        Some(criterion)
    }
}

/// What the user typed or chose in a filter, until the form is sent: kept in the panel's state, so a form the server
/// refused shows it again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Draft {
    /// The text, the first bound, or the choice of yes or no.
    from: String,
    /// The second bound.
    to: String,
    /// The values chosen.
    values: Vec<String>,
    /// The row chosen.
    refers: Option<Reference<String>>,
}

impl Draft {
    /// The same draft, as a form of the filters could have sent it: texts cut, at most [`filter::MAX_VALUES`] values.
    pub(super) fn checked(self) -> Self {
        let cut = |text: String| text.chars().take(filter::MAX_CHARS).collect::<String>();
        Self {
            from: cut(self.from),
            to: cut(self.to),
            values: self.values.into_iter().take(filter::MAX_VALUES).map(cut).collect(),
            refers: self
                .refers
                .map(|refers| Reference::new(cut(refers.id), cut(refers.label))),
        }
    }

    /// Labels the row it refers to by its key: its label is of a table that who reads the draft may not read.
    pub(super) fn unlabel(&mut self) {
        if let Some(refers) = &mut self.refers {
            refers.label.clone_from(&refers.id);
        }
    }
}

/// The draft that asks `criterion`, the label of the row it refers to being `label`, as a click on a bar of the
/// panel's chart writes it.
pub(super) fn draft_of(criterion: &Criterion, label: Option<&str>) -> Draft {
    let number = |number: &Option<Number>| match number {
        Some(Number::Whole(whole)) => whole.to_string(),
        Some(Number::Fraction(fraction)) => fraction.to_string(),
        None => String::new(),
    };
    let day = |day: &Option<Date>| day.as_ref().map(|day| day.as_str().to_owned()).unwrap_or_default();
    let mut draft = Draft::default();
    match criterion {
        Criterion::Contains(text) => draft.from.clone_from(text),
        Criterion::Between(from, to) => (draft.from, draft.to) = (number(from), number(to)),
        Criterion::Dates(from, to) => (draft.from, draft.to) = (day(from), day(to)),
        Criterion::AnyOf(values) => draft.values.clone_from(values),
        Criterion::Is(yes) => (if *yes { YES } else { NO }).clone_into(&mut draft.from),
        Criterion::Refers(key) => draft.refers = Some(Reference::new(key.clone(), label.unwrap_or(key).to_owned())),
    }
    draft
}

/// The drafts of a panel's filters, by key.
pub(super) type Drafts = BTreeMap<String, Draft>;

/// A part of the draft of the filter `key`, through the panel's lens; writing it makes the draft.
struct DraftPart<T, R, F, X> {
    state: Arc<dyn Lens<T, Target = CrudState<R, F>>>,
    key: String,
    get: fn(&Draft) -> &X,
    get_mut: fn(&mut Draft) -> &mut X,
}

impl<T, R: 'static, F: 'static, X> Lens<T> for DraftPart<T, R, F, X> {
    type Target = X;

    fn get<'s>(&self, state: &'s T) -> Option<&'s X> {
        self.state.get(state)?.filtering.get(&self.key).map(self.get)
    }

    fn get_mut<'s>(&self, state: &'s mut T) -> Option<&'s mut X> {
        let crud = self.state.get_mut(state)?;
        Some((self.get_mut)(crud.filtering.entry(self.key.clone()).or_default()))
    }
}

/// The filters of a panel whose records' filter is `F`, and how the panel reaches its [`Filters`] in it.
pub(super) struct Filtering<F> {
    columns: Arc<Vec<ColumnFilter>>,
    /// Whether the form folds, under a title that tells how many filters are applied.
    collapsible: bool,
    criteria: fn(&mut F) -> &mut Filters,
}

impl<F> Filtering<F> {
    pub(super) fn new(criteria: fn(&mut F) -> &mut Filters) -> Self {
        Self {
            columns: Arc::new(Vec::new()),
            collapsible: false,
            criteria,
        }
    }

    /// Adds `column`, in place of one of the same key.
    pub(super) fn push(&mut self, column: ColumnFilter) {
        let columns = Arc::get_mut(&mut self.columns).expect("a panel's filters are added before it renders");
        columns.retain(|other| other.key != column.key);
        columns.push(column);
    }

    pub(super) fn fold(&mut self) {
        self.collapsible = true;
    }

    pub(super) fn is_empty(&self) -> bool {
        self.columns.is_empty()
    }

    /// The filters, which a panel with facets shows among them.
    pub(super) fn columns(&self) -> &Arc<Vec<ColumnFilter>> {
        &self.columns
    }

    /// The part of the panel whose state `state` points at: the form of the filters.
    pub(super) fn part<T, R>(&self, state: &Arc<dyn Lens<T, Target = CrudState<R, F>>>) -> Box<dyn Component<T>>
    where
        T: Send + Sync + 'static,
        R: Send + Sync + 'static,
        F: Clone + Send + Sync + 'static,
    {
        let apply = Arc::clone(state);
        let columns = Arc::clone(&self.columns);
        let criteria = self.criteria;
        let clear = Arc::clone(state);
        let cleared = Arc::clone(&self.columns);
        let collapsible = self.collapsible;
        let filters = filter_view::Filters {
            form: Form::new(filter_view::filters::Form {
                messages: FeedbackPanel::of(""),
                fields: Fields {
                    columns: Arc::clone(&self.columns),
                    state: Arc::clone(state),
                },
                apply: look::dressed(
                    Button::new(|_: &mut T, _: &mut EventContext<'_>| {}),
                    &[Part::BUTTON, Part::BUTTON_PRIMARY],
                ),
                clear: look::dressed(
                    Button::new(move |state: &mut T, cx: &mut EventContext<'_>| {
                        if let Some(crud) = clear.get_mut(state) {
                            crud.filtering.clear();
                            let mut filter = crud.table.filter().clone();
                            for column in cleared.iter() {
                                criteria(&mut filter).set(&column.key, None);
                            }
                            crud.table.set_filter(filter);
                        }
                        let whole = clear.get(state).is_some_and(CrudState::shows_groups);
                        let crud = cx.around(FILTERS);
                        refreshed(cx, &crud, whole, collapsible);
                    })
                    .skip_validation(),
                    &[Part::BUTTON],
                ),
            })
            // A form around the panel leaves the filters alone (#163).
            .independent()
            // The criteria keep the records they find, from the first page; the table loads them.
            .on_submit(move |state: &mut T, cx: &mut EventContext<'_>| {
                if let Some(crud) = apply.get_mut(state) {
                    let mut filter = crud.table.filter().clone();
                    written(&crud.filtering, criteria(&mut filter), &columns);
                    crud.table.set_filter(filter);
                }
                let whole = apply.get(state).is_some_and(CrudState::shows_groups);
                let crud = cx.around(FILTERS);
                refreshed(cx, &crud, whole, collapsible);
            }),
        };
        if !collapsible {
            return Box::new(Container::new(filters));
        }
        let applied = Arc::clone(state);
        let columns = Arc::clone(&self.columns);
        let title = move |state: &T| {
            let applied = applied.get(state).map_or(0, |crud| {
                let mut filter = crud.table.filter().clone();
                let filters = criteria(&mut filter);
                let asks = |column: &&ColumnFilter| filters.criterion(&column.key).is_some();
                columns.iter().filter(asks).count()
            });
            let Some(request) = bails::current::request() else {
                return String::new();
            };
            request
                .text_with("antilia-crud-filters", &Args::new().with("count", applied as u64))
                .unwrap_or_default()
        };
        Box::new(
            CollapsiblePanel::new(Unfolded(Arc::clone(state)), title)
                .remember()
                .with_children(filters),
        )
    }
}

/// Whether the filters of a panel are unfolded, through the panel's lens.
struct Unfolded<T, R, F>(Arc<dyn Lens<T, Target = CrudState<R, F>>>);

impl<T, R: 'static, F: 'static> Lens<T> for Unfolded<T, R, F> {
    type Target = bool;

    fn get<'s>(&self, state: &'s T) -> Option<&'s bool> {
        self.0.get(state).map(|crud| &crud.unfolded)
    }

    fn get_mut<'s>(&self, state: &'s mut T) -> Option<&'s mut bool> {
        self.0.get_mut(state).map(|crud| &mut crud.unfolded)
    }
}

/// Writes the criteria the drafts of `columns` ask into `filters`, none for a column without a draft.
fn written(drafts: &Drafts, filters: &mut Filters, columns: &[ColumnFilter]) {
    for column in columns {
        let criterion = drafts.get(&*column.key).and_then(|draft| column.criterion(draft));
        filters.set(&column.key, criterion);
    }
}

/// Writes the criteria of the drafts of `columns` into the table's filters, as the facets' form does (#896).
pub(super) fn apply<R>(crud: &mut CrudState<R, Filters>, columns: &[ColumnFilter]) {
    let mut filter = crud.table.filter().clone();
    written(&crud.filtering, &mut filter, columns);
    crud.table.set_filter(filter);
}

/// Takes the drafts and the criteria of `columns` away, as the facets' «Clear all» does (#896).
pub(super) fn clear<R>(crud: &mut CrudState<R, Filters>, columns: &[ColumnFilter]) {
    crud.filtering.clear();
    let mut filter = crud.table.filter().clone();
    for column in columns {
        filter.set(&column.key, None);
    }
    crud.table.set_filter(filter);
}

/// Whether the table's filters hold a criterion of `columns`.
pub(super) fn applied<R>(crud: &CrudState<R, Filters>, columns: &[ColumnFilter]) -> bool {
    columns
        .iter()
        .any(|column| crud.table.filter().criterion(&column.key).is_some())
}

/// Renders the table and the filters again by Ajax, after the filters changed, the `whole` panel while it shows its
/// groups (#883); without it, the browser loads the whole page.
/// The title of filters that fold tells how many are applied, so they render whole.
fn refreshed(cx: &mut EventContext<'_>, crud: &ComponentPath, whole: bool, collapsible: bool) {
    if whole {
        super::refresh(cx, crud, true);
    } else if cx.is_ajax() {
        if collapsible {
            cx.add_path_inside(crud, FILTERS);
        } else {
            cx.add_path(below(crud, &[FILTERS, "form"]));
        }
        table::reload(cx, &below(crud, &[super::TABLE]));
    }
}

/// The element of the filters' part.
pub(super) fn markup() -> &'static Markup {
    markup_of(FILTERS)
}

/// The fields of the filters, each under its key, in the element of its kind.
struct Fields<T, R, F> {
    columns: Arc<Vec<ColumnFilter>>,
    state: Arc<dyn Lens<T, Target = CrudState<R, F>>>,
}

impl<T, R, F> Fields<T, R, F>
where
    T: Send + Sync + 'static,
    R: Send + Sync + 'static,
    F: Send + Sync + 'static,
{
    /// The lens of the part of the draft of `column` that `get` and `get_mut` give.
    fn draft<X>(
        &self,
        column: &ColumnFilter,
        get: fn(&Draft) -> &X,
        get_mut: fn(&mut Draft) -> &mut X,
    ) -> DraftPart<T, R, F, X> {
        DraftPart {
            state: Arc::clone(&self.state),
            key: column.key.clone().into_owned(),
            get,
            get_mut,
        }
    }

    /// The field of `column`, and its element.
    fn field(&self, column: &ColumnFilter) -> (Box<dyn Component<T>>, &'static Markup) {
        let caption = Label::new(Constant(Text::new(column.caption.clone())));
        let from = || self.draft(column, |draft| &draft.from, |draft| &mut draft.from);
        let to = || self.draft(column, |draft| &draft.to, |draft| &mut draft.to);
        match &column.kind {
            Kind::Text => (
                Box::new(Container::new(filter_view::Text {
                    caption,
                    value: TextField::new(from()).max_length(filter::MAX_CHARS),
                })),
                markup_of("text"),
            ),
            Kind::Range => (
                Box::new(Container::new(filter_view::Range {
                    caption,
                    from: TextField::new(from())
                        .max_length(BOUND_CHARS)
                        .validator(|text: &String| number(text)),
                    to: TextField::new(to())
                        .max_length(BOUND_CHARS)
                        .validator(|text: &String| number(text)),
                })),
                markup_of("range"),
            ),
            Kind::Dates => (
                Box::new(Container::new(filter_view::Dates {
                    caption,
                    from: DatePicker::new(from()).validator(|text: &String| day(text)),
                    to: DatePicker::new(to()).validator(|text: &String| day(text)),
                })),
                markup_of("dates"),
            ),
            Kind::Values(values) => {
                let shown = Arc::clone(values);
                let choices = move |_: &T| shown.iter().map(|(value, _)| value.clone()).collect::<Vec<_>>();
                let chosen = self.draft(column, |draft| &draft.values, |draft| &mut draft.values);
                (
                    Box::new(Container::new(filter_view::Values {
                        caption,
                        choices: CheckBoxMultipleChoice::new(chosen, choices).renderer(Labelled(Arc::clone(values))),
                    })),
                    markup_of("values"),
                )
            }
            Kind::YesNo => (
                Box::new(Container::new(filter_view::YesNo {
                    caption,
                    value: Dropdown::new(from(), |_: &T| vec![ANY.to_owned(), YES.to_owned(), NO.to_owned()])
                        .renderer(YesOrNo),
                })),
                markup_of("yes_no"),
            ),
            Kind::Refers(references) => (
                Box::new(Container::new(filter_view::Refers {
                    caption,
                    value: Autocomplete::new(
                        self.draft(column, |draft| &draft.refers, |draft| &mut draft.refers),
                        Referred(Arc::clone(references)),
                    ),
                })),
                markup_of("refers"),
            ),
        }
    }
}

impl<T, R, F> Component<T> for Fields<T, R, F>
where
    T: Send + Sync + 'static,
    R: Send + Sync + 'static,
    F: Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.open_tag(markup);
        for column in self.columns.iter() {
            checked_key(column, cx)?;
            let (field, element) = self.field(column);
            cx.render_child(&column.key, &*field, element, state)?;
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &T, id: &str) -> Option<Child<'a, T>> {
        let column = self.columns.iter().find(|column| column.key == id)?;
        let (field, element) = self.field(column);
        Some(Child::owned(field, element))
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        for column in self.columns.iter() {
            let (field, element) = self.field(column);
            visit(&column.key, Child::owned(field, element))?;
        }
        Ok(())
    }
}

/// The filters of a panel with facets, in the facets' form (#896): a collapsible group each, under its key, its
/// caption in the group's summary and its field in the group.
pub(super) struct Groups<T, R> {
    fields: Fields<T, R, Filters>,
}

impl<T, R> Groups<T, R>
where
    T: Send + Sync + 'static,
    R: Send + Sync + 'static,
{
    pub(super) fn new(
        columns: &Arc<Vec<ColumnFilter>>,
        state: &Arc<dyn Lens<T, Target = CrudState<R, Filters>>>,
    ) -> Self {
        Self {
            fields: Fields {
                columns: Arc::clone(columns),
                state: Arc::clone(state),
            },
        }
    }

    /// The group of the filter `n`.
    fn group(&self, n: usize) -> Group<T, R> {
        Group {
            fields: Fields {
                columns: Arc::clone(&self.fields.columns),
                state: Arc::clone(&self.fields.state),
            },
            n,
        }
    }
}

impl<T, R> Component<T> for Groups<T, R>
where
    T: Send + Sync + 'static,
    R: Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.open_tag(markup);
        for (n, column) in self.fields.columns.iter().enumerate() {
            checked_key(column, cx)?;
            cx.render_child(&column.key, &self.group(n), markup_of("group"), state)?;
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &T, id: &str) -> Option<Child<'a, T>> {
        let n = self.fields.columns.iter().position(|column| column.key == id)?;
        Some(Child::owned(Box::new(self.group(n)), markup_of("group")))
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        for (n, column) in self.fields.columns.iter().enumerate() {
            visit(&column.key, Child::owned(Box::new(self.group(n)), markup_of("group")))?;
        }
        Ok(())
    }
}

/// The part of a filter's group that holds its field.
const FIELD: &str = "field";

/// The group of a filter among the facets.
struct Group<T, R> {
    fields: Fields<T, R, Filters>,
    n: usize,
}

impl<T, R> Component<T> for Group<T, R>
where
    T: Send + Sync + 'static,
    R: Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        let column = &self.fields.columns[self.n];
        let caption = cx.text(&column.caption)?;
        cx.open_tag(markup);
        cx.out().markup("<summary class=\"antilia-crud-facet-caption\">");
        cx.out().text(&caption);
        cx.out().markup("</summary>");
        let (field, element) = self.fields.field(column);
        cx.render_child(FIELD, &*field, element, state)?;
        cx.close_tag(markup);
        Ok(())
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &T, id: &str) -> Option<Child<'a, T>> {
        (id == FIELD).then(|| {
            let (field, element) = self.fields.field(&self.fields.columns[self.n]);
            Child::owned(field, element)
        })
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        let (field, element) = self.fields.field(&self.fields.columns[self.n]);
        visit(FIELD, Child::owned(field, element))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(vec![FIELD])
    }
}

/// Fails for a filter whose key is no path segment.
fn checked_key(column: &ColumnFilter, cx: &RenderContext<'_>) -> Result<()> {
    if ComponentPath::is_valid_segment(&column.key) {
        return Ok(());
    }
    Err(Error::new(
        ErrorKind::Internal,
        format!(
            "the key `{}` of a filter of the CRUD panel at `{}` is no path segment (ASCII letters, digits, `_` and \
             `-`)",
            column.key,
            cx.path()
        ),
    ))
}

/// Checks a bound of a range: empty, or a number.
fn number(text: &str) -> std::result::Result<(), ValidationError> {
    if text.trim().is_empty() || read_number(text).is_some() {
        Ok(())
    } else {
        Err(ValidationError::new("not-a-number").with("example", "1234.56"))
    }
}

/// The number `text` writes, with a decimal point or as the request's locale writes it, as `1,5` in German (#981).
fn read_number(text: &str) -> Option<Number> {
    Number::parse(text).or_else(|| {
        let locale = bails::current::locale()?;
        let number = <f64 as Convert>::from_text(text.trim(), &locale).ok()?;
        Some(Number::Fraction(number))
    })
}

/// Checks a bound of dates: empty, or a day as `YYYY-MM-DD`.
fn day(text: &str) -> std::result::Result<(), ValidationError> {
    if text.trim().is_empty() || Date::parse(text).is_some() {
        Ok(())
    } else {
        Err(ValidationError::new("not-a-date").with("example", "2026-12-31"))
    }
}

/// Shows a value with its label.
struct Labelled(Arc<Vec<(String, String)>>);

impl ChoiceRenderer<String> for Labelled {
    fn value(&self, choice: &String) -> String {
        choice.clone()
    }

    fn label(&self, choice: &String, _cx: &RenderContext<'_>) -> String {
        self.0
            .iter()
            .find(|(value, _)| value == choice)
            .map_or_else(|| choice.clone(), |(_, label)| label.clone())
    }
}

/// Shows the choices of yes or no in the page's language.
struct YesOrNo;

impl ChoiceRenderer<String> for YesOrNo {
    fn value(&self, choice: &String) -> String {
        choice.clone()
    }

    fn label(&self, choice: &String, cx: &RenderContext<'_>) -> String {
        let key = match choice.as_str() {
            YES => "antilia-crud-filter-yes",
            NO => "antilia-crud-filter-no",
            _ => "antilia-crud-filter-any",
        };
        cx.text(key).unwrap_or_else(|_| choice.clone())
    }
}

/// The rows of another table a filter refers to, their ids as text.
trait References: Send + Sync {
    fn search<'a>(
        &'a self,
        term: &'a str,
        max: usize,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<Reference<String>>>>;

    fn choice<'a>(&'a self, key: &'a str, cx: &'a PageContext<'_>) -> BoxFuture<'a, Option<Reference<String>>>;
}

/// A reference with its id as text.
fn as_text<K: ToString>(reference: Reference<K>) -> Reference<String> {
    Reference::new(reference.id.to_string(), reference.label)
}

impl<P> References for Lookup<P>
where
    P: CrudProvider<Filter: Searched>,
{
    fn search<'a>(
        &'a self,
        term: &'a str,
        max: usize,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<Reference<String>>>> {
        Box::pin(async move {
            let found = ChoiceProvider::<()>::search(self, term, max, &(), cx).await?;
            Ok(found.into_iter().map(as_text).collect())
        })
    }

    fn choice<'a>(&'a self, key: &'a str, cx: &'a PageContext<'_>) -> BoxFuture<'a, Option<Reference<String>>> {
        Box::pin(async move { ChoiceProvider::<()>::choice(self, key, &(), cx).await.map(as_text) })
    }
}

/// The choices of a filter's auto-complete.
struct Referred(Arc<dyn References>);

impl<S: Sync> ChoiceProvider<S> for Referred {
    type Choice = Reference<String>;

    fn search<'a>(
        &'a self,
        term: &'a str,
        max: usize,
        _state: &'a S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<Self::Choice>>> {
        self.0.search(term, max, cx)
    }

    fn key(&self, choice: &Self::Choice) -> String {
        choice.id.clone()
    }

    fn label(&self, choice: &Self::Choice) -> String {
        choice.label.clone()
    }

    fn choice<'a>(
        &'a self,
        key: &'a str,
        _state: &'a S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Option<Self::Choice>> {
        self.0.choice(key, cx)
    }
}
