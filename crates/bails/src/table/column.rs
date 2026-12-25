//! The columns of a data table: what each shows in its header and its cells, the key it sorts the rows by, and its
//! filter.

use std::borrow::Cow;
use std::fmt::Display;
use std::marker::PhantomData;

use super::{Parts, TagAttributes, ancestor, part, text};
use crate::{
    Binding, Child, Component, ComponentExt, Constant, EventContext, Given, Label, Link, Markup, Model, Place, Reach,
    RenderContext, Result, TextField,
    form::{ChoiceRenderer, Convert, EmptyText, FormPart, OptionalChoice},
};

/// A column of a [`DataTable`](super::DataTable) of rows `R` in a page of state `S`: the text of its header, the key a
/// click on its header sorts the rows by, if it does, the CSS class of its cells, the component of each row's cell,
/// and its filter.
///
/// Each cell is a `<td>` of the column's class, and the component the column gives for it renders inside, into a
/// `<span>`, at the path `<table>:rows:<row's key>:<column's id>`, as in Wicket's data table: a label, a panel. [`PropertyColumn`], [`LinkColumn`] and
/// [`PanelColumn`] are the columns most tables need; an application writes its own by implementing this trait.
pub trait Column<S, R>: Send + Sync {
    /// The column's id: the segment of the paths of its cells and of its header's link, and the key of its header's
    /// text, unless [`header`](Self::header) says another. ASCII letters, digits, `_` and `-`, unique in the table.
    fn id(&self) -> &str;

    /// The key of the text of the column's header (#11); the column's id by default.
    fn header(&self) -> &str {
        self.id()
    }

    /// The component the column's header shows in place of the text [`header`](Self::header) names (#1389), as an icon
    /// with a tooltip, or the check box that checks the whole page; `None`, the default, for that text. It renders into
    /// a `<span>`, at `<table>:top:headers:<column's id>`, or, for a column that [sorts](Self::sort) the rows, inside
    /// the link that sorts them, at `<table>:top:headers:<column's id>:title`, where it can hold no link nor field.
    fn header_component(&self) -> Option<&dyn Component<S>> {
        None
    }

    /// The key a click on the column's header sorts the rows by, up and then down, as the table's provider knows it
    /// ([`Sort`](crate::data::Sort)); `None`, the default, for a column that does not sort them. The key comes from
    /// the code, never from the request, so a provider can trust it.
    fn sort(&self) -> Option<&str> {
        None
    }

    /// The CSS class of the column's cells and of its header.
    fn css_class(&self) -> Option<&str> {
        None
    }

    /// The classes and attributes of the `<td>` that shows `row` in the column (#1389), after
    /// [`css_class`](Self::css_class); none by default.
    fn cell_attributes(&self, _row: &R) -> TagAttributes {
        TagAttributes::new()
    }

    /// The classes and attributes of the column's `<col>` (#1597), such as a class that gives it a width; none by
    /// default. The table writes its `<colgroup>`, with a `<col>` for each column, when one of them has any. A `span`
    /// fails the render: each `<col>` is of one column.
    fn col_attributes(&self) -> TagAttributes {
        TagAttributes::new()
    }

    /// The component that shows `row` in the column's cell: it renders inside the cell's `<td>`, into a `<span>`, as a
    /// label or a panel does, or writes what the cell holds without it, as a link column's cell. It holds what it
    /// shows of the row, as it outlives the borrow of the state the row comes from: an event's handler changes the
    /// state while it holds the component.
    fn cell<'a>(&'a self, row: &R) -> Box<dyn Component<S> + 'a>;

    /// Whether the components of all its cells are [deaf](Component::is_deaf), whatever the row (#1655): the table then
    /// builds no cells to find that nothing in them hears. The default, `false`, does not know.
    fn is_deaf(&self) -> bool {
        false
    }

    /// Whether the components of all its cells are [loadless](Component::is_loadless), whatever the row (#1655). The
    /// default, `false`, does not know.
    fn is_loadless(&self) -> bool {
        false
    }

    /// Whether the components of all its cells are [handleless](Component::is_handleless), whatever the row (#1747).
    /// The default, `false`, does not know.
    fn is_handleless(&self) -> bool {
        false
    }

    /// The column's filter, which the table's filter row shows under its header; `None`, the default, for none.
    fn filter(&self) -> Option<Filter<'_, S>> {
        None
    }
}

/// What a column shows in the filter row of its table ([`Toolbar::Filters`](super::Toolbar::Filters)).
pub enum Filter<'a, S> {
    /// A component that writes into the table's filter as a form's field does, such as a [`TextFilter`] or a [`ChoiceFilter`]: it renders
    /// inside the filter row's cell, into a `<span>`, or writes its own field without it, as a [`TextFilter`].
    Field(&'a dyn Component<S>),
    /// The buttons that apply the filter the fields hold, from the first page, and that clear it: Wicket's
    /// `GoAndClearFilter`.
    Buttons,
}

/// What every built-in column holds besides its cells.
struct Base<S, R> {
    id: Cow<'static, str>,
    header: Option<Cow<'static, str>>,
    header_component: Option<Box<dyn Component<S>>>,
    sort: Option<Cow<'static, str>>,
    class: Option<Cow<'static, str>>,
    attributes: Option<Box<CellAttributes<R>>>,
    col: TagAttributes,
    filter: Option<Stored<S>>,
}

/// What gives the attributes of a row's cell.
type CellAttributes<R> = dyn Fn(&R) -> TagAttributes + Send + Sync;

/// The filter a built-in column holds.
enum Stored<S> {
    Field(Box<dyn Component<S>>),
    Buttons,
}

impl<S, R> Base<S, R> {
    fn new(id: Cow<'static, str>) -> Self {
        Self {
            id,
            header: None,
            header_component: None,
            sort: None,
            class: None,
            attributes: None,
            col: TagAttributes::new(),
            filter: None,
        }
    }

    fn header(&self) -> &str {
        self.header.as_deref().unwrap_or(&self.id)
    }

    fn filter(&self) -> Option<Filter<'_, S>> {
        self.filter.as_ref().map(|filter| match filter {
            Stored::Field(field) => Filter::Field(field.as_ref()),
            Stored::Buttons => Filter::Buttons,
        })
    }
}

/// The builder methods every built-in column has.
macro_rules! builders {
    () => {
        /// The same column, whose header is the text `key` (#11), in place of the text with the column's id.
        pub fn header(mut self, key: impl Into<Cow<'static, str>>) -> Self {
            self.base.header = Some(key.into());
            self
        }

        /// The same column, whose header shows `component` in place of its text
        /// ([`Column::header_component`]).
        pub fn header_component(mut self, component: impl Component<S> + 'static) -> Self {
            self.base.header_component = Some(Box::new(component));
            self
        }

        /// The same column, whose header sorts the rows by `key` when it is clicked, up and then down: a key of the
        /// table's provider ([`Sort`](crate::data::Sort)).
        pub fn sortable(mut self, key: impl Into<Cow<'static, str>>) -> Self {
            self.base.sort = Some(key.into());
            self
        }

        /// The same column, whose cells and header have the CSS class `class`.
        pub fn class(mut self, class: impl Into<Cow<'static, str>>) -> Self {
            self.base.class = Some(class.into());
            self
        }

        /// The same column, whose cells' `<td>`s have the classes and attributes `attributes` gives for their rows.
        pub fn cell_attributes(mut self, attributes: impl Fn(&R) -> TagAttributes + Send + Sync + 'static) -> Self {
            self.base.attributes = Some(Box::new(attributes));
            self
        }

        /// The same column, whose `<col>` has the classes and attributes `attributes` ([`Column::col_attributes`]).
        pub fn col_attributes(mut self, attributes: TagAttributes) -> Self {
            self.base.col = attributes;
            self
        }

        /// The same column, whose cell in the table's filter row holds `field`: a component that writes into the
        /// table's filter as a form's field does, such as a [`TextFilter`].
        pub fn filter(mut self, field: impl Component<S> + 'static) -> Self {
            self.base.filter = Some(Stored::Field(Box::new(field)));
            self
        }

        /// The same column, whose cell in the table's filter row holds the buttons that apply the filter and clear
        /// it ([`Filter::Buttons`]).
        pub fn filter_buttons(mut self) -> Self {
            self.base.filter = Some(Stored::Buttons);
            self
        }
    };
}

/// What every built-in column answers from its [`Base`].
macro_rules! base_column {
    () => {
        fn id(&self) -> &str {
            &self.base.id
        }

        fn header(&self) -> &str {
            self.base.header()
        }

        fn header_component(&self) -> Option<&dyn Component<S>> {
            self.base.header_component.as_deref()
        }

        fn cell_attributes(&self, row: &R) -> TagAttributes {
            self.base
                .attributes
                .as_ref()
                .map(|of| of(row))
                .unwrap_or_default()
        }

        fn col_attributes(&self) -> TagAttributes {
            self.base.col.clone()
        }

        fn sort(&self) -> Option<&str> {
            self.base.sort.as_deref()
        }

        fn css_class(&self) -> Option<&str> {
            self.base.class.as_deref()
        }

        fn filter(&self) -> Option<Filter<'_, S>> {
            self.base.filter()
        }
    };
}

/// A column that shows a value of each row as text, escaped: what a [`Model`] of the row gives, such as a lens,
/// `lens!(Customer => name)`, or a closure, `|customer: &Customer| customer.orders.len()`. Wicket's `PropertyColumn`.
///
/// ```
/// # use bails::table::PropertyColumn;
/// # use bails::lens;
/// # struct Customer { name: String }
/// # struct Shown;
/// let name = PropertyColumn::<Shown, Customer, _>::new("name", lens!(Customer => name)).sortable("name");
/// ```
pub struct PropertyColumn<S, R, M> {
    base: Base<S, R>,
    model: M,
    row: PhantomData<fn(&R)>,
}

impl<S, R, M> PropertyColumn<S, R, M>
where
    M: Model<R>,
    M::Value: Display,
{
    /// A column `id` that shows what `model` gives for each row; its header is the text `id`.
    pub fn new(id: impl Into<Cow<'static, str>>, model: M) -> Self {
        Self {
            base: Base::new(id.into()),
            model,
            row: PhantomData,
        }
    }

    builders!();
}

impl<S, R, M> Column<S, R> for PropertyColumn<S, R, M>
where
    M: Model<R>,
    M::Value: Display,
{
    base_column!();

    fn cell<'a>(&'a self, row: &R) -> Box<dyn Component<S> + 'a> {
        Box::new(Label::new(Constant(self.model.get(row).to_string())))
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }
}

/// The handler of a [`LinkColumn`]'s links.
type RowHandler<S, R> = dyn Fn(&mut S, &R, &mut EventContext<'_>) + Send + Sync;

/// What a [`LinkColumn`]'s links say.
enum LinkText<R> {
    /// The text with this key, or with the column's id.
    Key(Option<Cow<'static, str>>),
    /// What this gives for the row.
    Row(Box<dyn Fn(&R) -> String + Send + Sync>),
}

/// A column whose cells hold a link that runs a handler with the row it is in, an `<a>`, or a `<button>` with
/// [`as_button`](Self::as_button): edit, remove, open. The link is at `<table>:rows:<row's key>:<column's id>:link`.
///
/// The handler gets the row as the page loaded it for the state the event came with, found by the key its path
/// holds: a path with the key of a row the page does not show, one gone since or of another page, finds no link, and
/// the event is answered as one to a component that is not there. It runs as a [`Link`]'s: it changes the state,
/// and [adds](EventContext::add) what an Ajax answer updates, or leaves the browser to load the page's new version.
///
/// ```
/// # use bails::Handle;
/// # use bails::table::LinkColumn;
/// # #[derive(Clone)] struct Customer { name: String }
/// # struct Shown { chosen: Option<String> }
/// let chosen = Handle::new(); // Given to the label of the customer chosen.
/// let open = LinkColumn::new("open", move |shown: &mut Shown, customer: &Customer, cx| {
///     shown.chosen = Some(customer.name.clone());
///     cx.add(&chosen);
/// });
/// ```
pub struct LinkColumn<S, R> {
    base: Base<S, R>,
    handler: Box<RowHandler<S, R>>,
    text: LinkText<R>,
    button: bool,
}

impl<S, R> LinkColumn<S, R> {
    /// A column `id` whose links run `handler`, with the row; its header and its links say the text `id`.
    pub fn new<H>(id: impl Into<Cow<'static, str>>, handler: H) -> Self
    where
        H: Fn(&mut S, &R, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        Self {
            base: Base::new(id.into()),
            handler: Box::new(handler),
            text: LinkText::Key(None),
            button: false,
        }
    }

    /// The same column, whose links say the text `key` (#11).
    pub fn text(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.text = LinkText::Key(Some(key.into()));
        self
    }

    /// The same column, whose links say what `model` gives for their rows, escaped: a lens, `lens!(Customer =>
    /// name)`, or a closure.
    pub fn label<M>(mut self, model: M) -> Self
    where
        M: Model<R> + 'static,
        M::Value: Display,
    {
        self.text = LinkText::Row(Box::new(move |row: &R| model.get(row).to_string()));
        self
    }

    /// The same column, whose links are `<button type="button">`s.
    pub fn as_button(mut self) -> Self {
        self.button = true;
        self
    }

    builders!();
}

impl<S, R> Column<S, R> for LinkColumn<S, R>
where
    S: 'static,
    R: Clone + Send + Sync + 'static,
{
    base_column!();

    fn cell<'a>(&'a self, row: &R) -> Box<dyn Component<S> + 'a> {
        let text = match &self.text {
            LinkText::Key(_) => None,
            LinkText::Row(text) => Some(text(row)),
        };
        Box::new(LinkCell {
            column: self,
            row: row.clone(),
            text,
        })
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }
}

/// The cell of a [`LinkColumn`]: its link, with the row it runs its handler with.
struct LinkCell<'a, S, R> {
    column: &'a LinkColumn<S, R>,
    row: R,
    /// What the link says, from the row; `None` for a text by key.
    text: Option<String>,
}

impl<S, R> LinkCell<'_, S, R>
where
    S: 'static,
    R: Send + Sync,
{
    fn markup(&self) -> &'static Markup {
        part(if self.column.button { "button" } else { "link" })
    }

    /// The link, saying `text`.
    fn link(&self, text: String) -> impl Component<S> + '_ {
        let handler = &self.column.handler;
        let row = &self.row;
        Link::new(move |state: &mut S, cx: &mut EventContext<'_>| handler(state, row, cx))
            .with_children(Parts::new().with("text", Label::new(Constant(text))))
    }
}

impl<S, R> Component<S> for LinkCell<'_, S, R>
where
    S: 'static,
    R: Send + Sync,
{
    fn render(&self, _markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let text = match (&self.text, &self.column.text) {
            (Some(text), _) => text.clone(),
            (None, LinkText::Key(Some(key))) => text(cx, key, None)?,
            (None, _) => text(cx, &self.column.base.id, None)?,
        };
        cx.render_child("link", &self.link(text), self.markup(), state)
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        (id == "link").then(|| Child::owned(Box::new(self.link(String::new())), self.markup()))
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        visit("link", Child::borrowed(&self.link(String::new()), self.markup()))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(vec!["link"])
    }
}

/// What a [`PanelColumn`] builds a row's cell with.
type CellBuilder<S, R> = dyn Fn(&R) -> Box<dyn Component<S>> + Send + Sync;

/// A column whose cells hold any component, built from the row by a function: a panel with a template of its own, a
/// label with a class. It renders inside the cell's `<td>`, into a `<span>`, at `<table>:rows:<row's key>:<column's
/// id>`; it holds what it shows of the row. A link renders into an `<a>` of its own: a cell with links is a panel
/// whose template has them, or a [`LinkColumn`]'s.
///
/// ```
/// # use bails::table::PanelColumn;
/// # use bails::{ComponentExt, Constant, Label};
/// # struct Customer { vip: bool }
/// # struct Shown;
/// let vip = PanelColumn::new("vip", |customer: &Customer| {
///     Label::new(Constant(if customer.vip { "★" } else { "" })).visible_when(Constant(customer.vip))
/// });
/// # let _: &dyn bails::table::Column<Shown, Customer> = &vip;
/// ```
pub struct PanelColumn<S, R> {
    base: Base<S, R>,
    build: Box<CellBuilder<S, R>>,
    deaf: bool,
    loadless: bool,
    handleless: bool,
}

impl<S, R> PanelColumn<S, R> {
    /// A column `id` whose cells hold what `build` builds for their rows; its header is the text `id`.
    pub fn new<B, C>(id: impl Into<Cow<'static, str>>, build: B) -> Self
    where
        B: Fn(&R) -> C + Send + Sync + 'static,
        C: Component<S> + 'static,
    {
        Self {
            base: Base::new(id.into()),
            build: Box::new(move |row: &R| -> Box<dyn Component<S>> { Box::new(build(row)) }),
            deaf: C::deaf(),
            loadless: C::loadless(),
            handleless: C::handleless(),
        }
    }

    builders!();
}

impl<S, R> Column<S, R> for PanelColumn<S, R> {
    base_column!();

    fn cell<'a>(&'a self, row: &R) -> Box<dyn Component<S> + 'a> {
        (self.build)(row)
    }

    fn is_deaf(&self) -> bool {
        self.deaf
    }

    fn is_loadless(&self) -> bool {
        self.loadless
    }

    fn is_handleless(&self) -> bool {
        self.handleless
    }
}

/// A filter that is a text field, `<input type="search">`, whose value is a `T` in the page's state, through a lens:
/// a part of the table's filter, `lens!(Shown => people.filter.name)`, which the filter row's buttons, or its form's
/// handler, apply. Wicket's `TextFilter`. The field is at `<table>:top:filters:<column's id>:field`, and its form
/// is the one the table sits in.
///
/// ```
/// # use bails::table::TextFilter;
/// # use bails::lens;
/// # #[derive(Default)] struct Search { name: String }
/// # #[derive(Default)] struct Shown { people: bails::table::TableState<Search> }
/// let name = TextFilter::new(lens!(Shown => people.filter.name)).label("search-name");
/// # fn of<C: bails::Component<Shown>>(_: C) {}
/// # of(name);
/// ```
pub struct TextFilter<L, T, K = Place> {
    field: TextField<L, T, K>,
    label: Option<Cow<'static, str>>,
}

impl<L, T, K> TextFilter<L, T, K> {
    /// A filter of the place `lens` points at.
    pub fn new(lens: L) -> Self {
        Self {
            field: TextField::new(lens),
            label: None,
        }
    }

    /// The same filter, whose field's `placeholder` and `aria-label` are the text `key` (#11).
    pub fn label(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.label = Some(key.into());
        self
    }
}

impl<S, L, T, K> Component<S> for TextFilter<L, T, K>
where
    L: Binding<S, K, Value = T>,
    T: Convert,
{
    fn render(&self, _markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let mut attributes = Vec::new();
        if let Some(key) = &self.label {
            let label = text(cx, key, None)?;
            attributes.push(("placeholder", label.clone()));
            attributes.push(("aria-label", label));
        }
        let field = Attributed {
            inner: &self.field,
            attributes,
        };
        cx.render_child("field", &field, part("field"), state)
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        (id == "field").then(|| Child::borrowed(&self.field, part("field")))
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        visit("field", Child::borrowed(&self.field, part("field")))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(vec!["field"])
    }
}

/// Told to the table by a filter of its filter row that applies itself, once its form took the filters.
pub(super) struct FilterApplied;

/// The keys of the headers' texts of the columns with a filter, by the columns' ids: given to the filters.
pub(super) struct FilterHeaders(pub(super) Vec<(String, String)>);

/// A filter that is a drop-down, whose choice is an `Option<T>` in the page's state, a part of the table's filter:
/// Wicket's `ChoiceFilter`, in a `ChoiceFilteredPropertyColumn` (#1390).
///
/// ```
/// # use bails::table::ChoiceFilter;
/// # use bails::{DropDownChoice, lens};
/// # #[derive(Default)] struct Search { status: Option<String>, paid: Option<bool> }
/// # #[derive(Default)] struct Shown { orders: bails::table::TableState<Search> }
/// let status = ChoiceFilter::new(DropDownChoice::optional(
///     lens!(Shown => orders.filter.status),
///     |_: &Shown| vec!["new".to_owned(), "sent".to_owned()],
/// ))
/// .all("every-status");
/// let paid = ChoiceFilter::yes_or_no(lens!(Shown => orders.filter.paid));
/// # fn of<C: bails::Component<Shown>>(_: C) {}
/// # of(status);
/// # of(paid);
/// ```
///
/// With the JavaScript client it applies itself when the user chooses: it submits the form the table sits in, as the
/// filter row's button does, so the other filters are taken too, and the table shows the first page of the rows they
/// keep. Without it, the button does ([`Filter::Buttons`]).
///
/// Its empty option, no filter, says the table's text `table-all`, «All», or another with [`all`](Self::all). Its
/// `aria-label` is the column's header, or another text with [`label`](Self::label). The field is at
/// `<table>:top:filters:<column's id>:field`.
pub struct ChoiceFilter<S> {
    field: Box<dyn Component<S>>,
    all: Cow<'static, str>,
    label: Option<Cow<'static, str>>,
}

impl<S: Send + Sync + 'static> ChoiceFilter<S> {
    /// A filter of `choice`, a [`DropDownChoice::optional`](crate::DropDownChoice::optional), with its choices, their
    /// renderer and their groups.
    pub fn new<L, M, R, D, K, W, G>(choice: OptionalChoice<L, M, R, D, K, W, G>) -> Self
    where
        OptionalChoice<L, M, R, D, K, W, G>: Component<S> + 'static,
    {
        let field = choice.submit_on("change", |_: &mut S, cx| {
            // From `<table>:top:filters:<column>:field` to the table.
            let table = ancestor(cx.path(), 4);
            cx.announce_to(Reach::Component(table), FilterApplied);
        });
        Self {
            field: Box::new(field),
            all: Cow::Borrowed("table-all"),
            label: None,
        }
    }

    /// A filter of yes or no, the table's texts `table-yes` and `table-no`, over the `Option<bool>` `lens` points at.
    pub fn yes_or_no<L, K>(lens: L) -> Self
    where
        L: Binding<S, K, Value = Option<bool>> + 'static,
        K: 'static,
    {
        Self::new(OptionalChoice::new(lens, |_: &S| vec![true, false]).renderer(YesOrNo))
    }

    /// The same filter, whose empty option says the text `key`: `every-status`, «Every status».
    pub fn all(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.all = key.into();
        self
    }

    /// The same filter, whose field's `aria-label` is the text `key`, in place of the column's header.
    pub fn label(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.label = Some(key.into());
        self
    }
}

impl<S> Component<S> for ChoiceFilter<S> {
    fn provide(&self, _state: &S, given: &mut Given<'_>) {
        given.give(EmptyText(self.all.clone()));
    }

    fn render(&self, _markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let header = cx.given::<FilterHeaders>().and_then(|FilterHeaders(headers)| {
            let column = cx.path().id()?;
            let (_, header) = headers.iter().find(|(id, _)| id == column)?;
            Some(header.as_str())
        });
        let attributes = match self.label.as_deref().or(header) {
            Some(key) => vec![("aria-label", text(cx, key, None)?)],
            None => Vec::new(),
        };
        let field = Attributed {
            inner: self.field.as_ref(),
            attributes,
        };
        cx.render_child("field", &field, part("choice"), state)
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        (id == "field").then(|| Child::borrowed(self.field.as_ref(), part("choice")))
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        visit("field", Child::borrowed(self.field.as_ref(), part("choice")))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(vec!["field"])
    }
}

/// Shows `true` and `false` as the table's texts for yes and no.
struct YesOrNo;

impl ChoiceRenderer<bool> for YesOrNo {
    fn value(&self, choice: &bool) -> String {
        choice.to_string()
    }

    fn label(&self, choice: &bool, cx: &RenderContext<'_>) -> String {
        let key = if *choice { "table-yes" } else { "table-no" };
        cx.text(key).unwrap_or_else(|_| key.to_owned())
    }
}

/// A component rendered with attributes of its element set, such as a link's `title` from a text: what is known while
/// it renders. Only for rendering: events and forms find the component itself.
pub(super) struct Attributed<'a, S> {
    pub(super) inner: &'a dyn Component<S>,
    pub(super) attributes: Vec<(&'static str, String)>,
}

impl<S> Component<S> for Attributed<'_, S> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        for (name, value) in &self.attributes {
            cx.set_attribute(*name, value);
        }
        self.inner.render(markup, state, cx)
    }

    fn is_visible(&self, state: &S) -> bool {
        self.inner.is_visible(state)
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.inner.is_enabled(state)
    }

    fn is_required(&self, state: &S) -> bool {
        self.inner.is_required(state)
    }

    fn field_label(&self, state: &S) -> Option<crate::form::MessageText> {
        self.inner.field_label(state)
    }

    fn form_submitter(&self, event: &str) -> Option<crate::form::FormSubmitter<'_, S>> {
        self.inner.form_submitter(event)
    }

    fn configure(&self, state: &S, configure: &mut crate::configure::Configure) {
        self.inner.configure(state, configure);
    }

    fn loaders(&self, state: &S, loads: &mut crate::load::Loads<'_>) {
        self.inner.loaders(state, loads);
    }

    fn hears_presence(&self) -> bool {
        self.inner.hears_presence()
    }

    fn row_presence(&self) -> Option<&dyn crate::hooks::RowPresence<S>> {
        self.inner.row_presence()
    }

    fn presence(&self, state: &S, presence: crate::hooks::Presence, cx: &mut crate::hooks::HookContext<'_>) {
        self.inner.presence(state, presence, cx);
    }

    fn rendering(&self, state: &S, stage: crate::hooks::Stage, cx: &mut crate::RenderContext<'_>) {
        self.inner.rendering(state, stage, cx);
    }

    fn head(&self, state: &S, head: &mut crate::Head<'_>) -> Result<()> {
        self.inner.head(state, head)
    }

    fn on_announcement(&self, announcement: &mut crate::Announcement<'_, S>) {
        self.inner.on_announcement(announcement);
    }

    fn has_markup_id(&self) -> bool {
        self.inner.has_markup_id()
    }

    fn carries(&self, handle: crate::Handle) -> bool {
        self.inner.carries(handle)
    }

    fn timers(&self) -> usize {
        self.inner.timers()
    }

    fn control_id(&self, id: String) -> String {
        self.inner.control_id(id)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        self.inner.form_part()
    }

    fn type_name(&self) -> &'static str {
        self.inner.type_name()
    }

    fn provide(&self, state: &S, given: &mut crate::Given<'_>) {
        self.inner.provide(state, given);
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.inner.child_ids(markup)
    }
}
