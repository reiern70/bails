//! The columns of a table: what the Rust code says of each, the fields of the row it uses, the key it sorts by and
//! the text of its header, which it renders; its cells are written in the table's HTML.

use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;

use bails::data::{Sort, SortOrder};
use bails::{Component, Markup, RenderContext, Result};
use serde_json::Value;

use super::export::{ExportValue, joined};
use super::{MOST_WIDTH, SORT_ACTION_PREFIX};

/// What gives a column's value of a row in an export.
type ExportFn<R> = dyn Fn(&R) -> ExportValue + Send + Sync;

/// What writes a column's first field of a row in its cells.
type ShownFn<R> = dyn Fn(&R) -> String + Send + Sync;

/// How a column is exported (#412).
enum Exported<R> {
    /// As its fields of the row's JSON.
    Fields,
    /// As a function of the row gives it.
    With(Box<ExportFn<R>>),
    /// Not.
    Not,
}

/// The fields of the row `R` that a column's cells use: written by [`fields!`](crate::fields), which fails the build
/// when `R` has no such field.
pub struct Fields<R> {
    names: Vec<&'static str>,
    row: PhantomData<fn(&R)>,
}

impl<R> Fields<R> {
    /// The fields named `names`, unchecked: what [`fields!`](crate::fields) gives once it checked them.
    #[doc(hidden)]
    pub fn unchecked(names: Vec<&'static str>) -> Self {
        Self {
            names,
            row: PhantomData,
        }
    }

    /// The names of the fields, as the Rust code writes them.
    pub fn names(&self) -> &[&'static str] {
        &self.names
    }
}

impl<R> fmt::Debug for Fields<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Fields").field(&self.names).finish()
    }
}

/// The fields of a row that a column of an [`AntiliaTable`](crate::table::AntiliaTable) uses, checked when the code is
/// built: `fields!(Person: name, email)` fails the build when `Person` has no field `name`, or `email`, or when the
/// code that writes it may not see them.
///
/// ```
/// use antilia_widgets::fields;
///
/// struct Person {
///     name: String,
///     email: String,
/// }
///
/// let fields = fields!(Person: name, email);
/// assert_eq!(fields.names(), ["name", "email"]);
/// ```
///
/// ```compile_fail
/// use antilia_widgets::fields;
///
/// struct Person {
///     name: String,
/// }
///
/// let fields = fields!(Person: name, phone);
/// ```
#[macro_export]
macro_rules! fields {
    ($row:ty: $($field:ident),+ $(,)?) => {{
        let _check = |row: &$row| {
            $(let _ = &row.$field;)+
        };
        $crate::table::Fields::<$row>::unchecked(::std::vec![$(::std::stringify!($field)),+])
    }};
}

/// A column of an [`AntiliaTable`](crate::table::AntiliaTable) of rows `R`, the component at the column's `bails:id` in
/// the table's HTML: the fields of the row its cells use, the key a click on its header sorts the rows by, if it does,
/// and the text of its header. Its cells, its CSS class and its footer are written in the table's HTML.
///
/// A cell's template that takes a field the rows do not have, as `{{public}}` of rows with `is_public`, fails the page in
/// development, which names the column, and shows nothing in production.
///
/// It renders the column's header cell, which the table asks of it with [`Headers`] for the state: a column of other
/// rows than the table's does not compile.
///
/// `{{{field}}}` in a cell's template writes the field into the page as HTML, unescaped: it is the application's own
/// trust, as any [`TrustedHtml`](bails::TrustedHtml), and must never hold what a user typed unless the application
/// escaped it first, as `{{field}}` does, with [`HtmlWriter::text`](bails::HtmlWriter::text).
pub struct Column<R> {
    fields: Fields<R>,
    sort: Option<Cow<'static, str>>,
    header: Option<Cow<'static, str>>,
    hideable: bool,
    hidden: bool,
    movable: bool,
    resizable: bool,
    proportion: Option<f64>,
    min_width: Option<u32>,
    exported: Exported<R>,
    export_format: Option<Cow<'static, str>>,
    footer_field: Option<Cow<'static, str>>,
    bar: Option<Bar>,
    shown: Option<Box<ShownFn<R>>>,
}

/// How a column draws its cells as bars of progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Bar {
    /// Whether the bars are solid, without moving stripes.
    pub(crate) still: bool,
}

impl<R> Column<R> {
    /// A column whose cells use `fields` of the row, [`fields!`](crate::fields), which does not sort the rows, and
    /// whose header is its text with the column's id (#11): `name` for the column `name`, `people-name-name` before
    /// it in the bundle of the template of the table `people`.
    pub fn new(fields: Fields<R>) -> Self {
        Self {
            fields,
            sort: None,
            header: None,
            hideable: false,
            hidden: false,
            movable: false,
            resizable: true,
            proportion: None,
            min_width: None,
            exported: Exported::Fields,
            export_format: None,
            footer_field: None,
            bar: None,
            shown: None,
        }
    }

    /// The same column, whose cells are bars of progress (#413), in the table's look, as Advanced Widgets' progress
    /// column: each the bar of the column's first field of the row, a number from 0 to 100, rounded, or an empty bar
    /// while the field holds none. Its template in the table's HTML is left out.
    pub fn progress_bar(mut self) -> Self {
        self.bar = Some(Bar { still: false });
        self
    }

    /// The same column, whose cells are still bars of progress, without moving stripes: for a figure rather than
    /// something under way, as [`progress_bar`](Self::progress_bar) otherwise.
    pub fn still_progress_bar(mut self) -> Self {
        self.bar = Some(Bar { still: true });
        self
    }

    /// The same column, whose cells show the text `shown` gives of a row where their template writes the column's first
    /// field, escaped as the field is (#981): a date or a number in the request's locale, say. The column sorts and
    /// exports as without it. A table of [JSON rows](crate::table::AntiliaTable::json_rows) sends the text with each
    /// row (#875).
    pub fn shown(mut self, shown: impl Fn(&R) -> String + Send + Sync + 'static) -> Self {
        self.shown = Some(Box::new(shown));
        self
    }

    /// What writes its first field in its cells, if not the field itself.
    pub(crate) fn shows(&self) -> Option<&ShownFn<R>> {
        self.shown.as_deref()
    }

    /// How it draws its cells as bars of progress, if it does.
    pub(crate) fn bar(&self) -> Option<Bar> {
        self.bar
    }

    /// The same column, whose value of a row in the table's exports `value` gives, in place of its fields (#412).
    pub fn export<V: Into<ExportValue>>(mut self, value: impl Fn(&R) -> V + Send + Sync + 'static) -> Self {
        self.exported = Exported::With(Box::new(move |row: &R| value(row).into()));
        self
    }

    /// The same column, left out of the table's exports.
    pub fn not_exported(mut self) -> Self {
        self.exported = Exported::Not;
        self
    }

    /// The same column, whose numbers and dates an Excel export shows in the format `code`: `#,##0.00`, `0"%"`.
    pub fn export_format(mut self, code: impl Into<Cow<'static, str>>) -> Self {
        self.export_format = Some(code.into());
        self
    }

    /// The same column, whose cell in an export's footer is the field `field` of the table's footer data.
    pub fn footer_export(mut self, field: impl Into<Cow<'static, str>>) -> Self {
        self.footer_field = Some(field.into());
        self
    }

    /// Whether the table's exports hold it.
    pub fn is_exported(&self) -> bool {
        !matches!(self.exported, Exported::Not)
    }

    /// Its value of `row`, whose JSON is `json`, in an export: one field typed as JSON has it, several as their texts.
    pub(super) fn export_value(&self, row: &R, json: &Value) -> ExportValue {
        match &self.exported {
            Exported::With(value) => value(row),
            Exported::Fields | Exported::Not => match self.fields.names() {
                [field] => ExportValue::from(&json[*field]),
                fields => ExportValue::Text(joined(fields.iter().map(|field| ExportValue::from(&json[*field])))),
            },
        }
    }

    /// Its cell of an export's footer, of the table's footer data `footer`.
    pub(super) fn footer_value(&self, footer: &Value) -> ExportValue {
        self.footer_field
            .as_deref()
            .map_or(ExportValue::Empty, |field| ExportValue::from(&footer[field]))
    }

    /// The number format of its cells in an Excel export.
    pub(super) fn format(&self) -> Option<&str> {
        self.export_format.as_deref()
    }

    /// The same column, which the user may hide, and show again, in the table's column chooser
    /// ([`AntiliaTable::column_chooser`](crate::table::AntiliaTable::column_chooser)) (#410).
    pub fn hideable(mut self) -> Self {
        self.hideable = true;
        self
    }

    /// The same column, hidden until the user shows it in the table's column chooser: [`hideable`](Self::hideable).
    pub fn hidden(mut self) -> Self {
        self.hideable = true;
        self.hidden = true;
        self
    }

    /// The same column, which the user may move to another place among the columns that may move, by the handle of
    /// its header, when the table moves its columns
    /// ([`AntiliaTable::movable_columns`](crate::table::AntiliaTable::movable_columns)); the others keep their places.
    pub fn movable(mut self) -> Self {
        self.movable = true;
        self
    }

    /// The same column, whose width the user may not change, when the table resizes its columns
    /// ([`AntiliaTable::resizable_columns`](crate::table::AntiliaTable::resizable_columns)).
    pub fn fixed_width(mut self) -> Self {
        self.resizable = false;
        self
    }

    /// The same column, whose share of the table's width is `share` against those of the other columns, 1 for those
    /// that give none: `2.0` makes it twice as wide as those. A share that is not a positive number is none. The widths
    /// the user resizes the columns to come first.
    pub fn proportion(mut self, share: f64) -> Self {
        self.proportion = (share.is_finite() && share > 0.0).then_some(share);
        self
    }

    /// The same column, never narrower than `pixels`, [`MOST_WIDTH`] at most and none for 0: a table whose columns do
    /// not fit its parent then gets wider than it, and scrolls sideways.
    pub fn min_width(mut self, pixels: u16) -> Self {
        self.min_width = (pixels > 0).then(|| u32::from(pixels).min(MOST_WIDTH));
        self
    }

    /// The narrowest it gets, in pixels, if it says.
    pub fn least_width(&self) -> Option<u32> {
        self.min_width
    }

    /// Whether the user may hide it.
    pub fn is_hideable(&self) -> bool {
        self.hideable
    }

    /// Whether it is hidden until the user shows it.
    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// Whether the user may move it.
    pub fn is_movable(&self) -> bool {
        self.movable
    }

    /// Whether the user may resize it.
    pub fn is_resizable(&self) -> bool {
        self.resizable
    }

    /// Its share of the table's width, if it has one.
    pub fn share(&self) -> Option<f64> {
        self.proportion
    }

    /// The key of the text of its header, whose `bails:id` is `id`.
    pub(crate) fn header_key<'a>(&'a self, id: &'a str) -> &'a str {
        self.header.as_deref().unwrap_or(id)
    }

    /// The same column, whose header is its text `key` (#11).
    pub fn header(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.header = Some(key.into());
        self
    }

    /// The same column, whose header sorts the rows by `key` when it is clicked, up and then down: a key of the
    /// table's provider ([`Sort`](bails::data::Sort)). The table sorts by its columns' keys only: it refuses another
    /// key from the browser, and reads the rows in its provider's own order when its state keeps one (#151).
    pub fn sortable(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.sort = Some(key.into());
        self
    }

    /// The fields of the row its cells use.
    pub fn fields(&self) -> &Fields<R> {
        &self.fields
    }

    /// The key its header sorts the rows by, if it does.
    pub fn sort(&self) -> Option<&str> {
        self.sort.as_deref()
    }
}

impl<R> fmt::Debug for Column<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Column")
            .field("fields", &self.fields)
            .field("sort", &self.sort)
            .field("header", &self.header)
            .field("hideable", &self.hideable)
            .field("hidden", &self.hidden)
            .field("movable", &self.movable)
            .field("resizable", &self.resizable)
            .field("proportion", &self.proportion)
            .field("min_width", &self.min_width)
            .field("exported", &self.is_exported())
            .field("export_format", &self.export_format)
            .field("footer_field", &self.footer_field)
            .field("bar", &self.bar)
            .finish()
    }
}

/// What the columns of a table of rows `R` render their headers with: the order of the rows, and the URLs of the
/// links that sort them without JavaScript. The table renders its columns with it, in place of the page's state.
pub struct Headers<R> {
    sort: Option<Sort>,
    links: Vec<(String, String)>,
    tools: Tools,
    row: PhantomData<fn(&R)>,
}

/// What the header cells of the columns the user arranges carry: the handle that moves a column and the edge that
/// resizes it, with their labels (#410).
#[derive(Debug, Default)]
pub(super) struct Tools {
    /// Whether each header cell names its column, `data-dt-column-id`, which the table's module sends.
    pub(super) named: bool,
    /// The columns with a handle that moves them, and its label.
    pub(super) movers: Vec<String>,
    pub(super) move_label: String,
    /// The columns with an edge that resizes them, and its label.
    pub(super) resizers: Vec<String>,
    pub(super) resize_label: String,
}

/// The handle that moves a column: six dots.
const MOVER: &str = "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 10 16\" width=\"8\" height=\"14\">\
     <path fill=\"currentColor\" d=\"M2 2h2v2H2zM6 2h2v2H6zM2 7h2v2H2zM6 7h2v2H6zM2 12h2v2H2zM6 12h2v2H6z\"></path></svg>";

impl<R> Headers<R> {
    /// The headers of rows in `sort`, whose links that sort them by a key follow the URL `links` gives for it.
    pub(super) fn new(sort: Option<Sort>, links: Vec<(String, String)>) -> Self {
        Self {
            sort,
            links,
            tools: Tools::default(),
            row: PhantomData,
        }
    }

    /// The same headers, whose cells carry `tools`.
    pub(super) fn with_tools(mut self, tools: Tools) -> Self {
        self.tools = tools;
        self
    }

    /// The order of the rows; `None` for the provider's own.
    pub fn sort(&self) -> Option<&Sort> {
        self.sort.as_ref()
    }

    /// The URL of the link that sorts the rows by `key` without JavaScript (#131); `None` when the table is disabled.
    pub fn link(&self, key: &str) -> Option<&str> {
        self.links
            .iter()
            .find(|(own, _)| own == key)
            .map(|(_, url)| url.as_str())
    }
}

impl<R> fmt::Debug for Headers<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Headers")
            .field("sort", &self.sort)
            .field("links", &self.links)
            .finish()
    }
}

impl<R> Component<Headers<R>> for Column<R> {
    /// Writes the column's header cell, `<th>`, with the class of the column's element: its text, and when the column
    /// sorts the rows, the link that does, its arrows, and whether the rows are sorted by it, as Advanced Widgets
    /// writes them. The links follow the URL of [`Headers::link`] without JavaScript, and have none in a table that is
    /// disabled.
    fn render(&self, markup: &Markup, headers: &Headers<R>, cx: &mut RenderContext<'_>) -> Result<()> {
        let text = cx.text(self.header.as_deref().unwrap_or(markup.id()))?;
        let order = self.sort.as_deref().map(|key| match headers.sort() {
            Some(sort) if sort.key == key => Some(sort.order),
            _ => None,
        });
        let mut classes: Vec<&str> = markup
            .element()
            .and_then(|element| element.attribute("class"))
            .into_iter()
            .collect();
        classes.extend(order.map(|order| match order {
            Some(SortOrder::Ascending) => "wicket_orderUp",
            Some(SortOrder::Descending) => "wicket_orderDown",
            None => "wicket_orderNone",
        }));
        let id = markup.id();
        let tools = &headers.tools;
        let out = cx.out();
        out.markup("<th");
        if !classes.is_empty() {
            out.attribute("class", &classes.join(" "));
        }
        if tools.named {
            out.attribute("data-dt-column-id", id);
        }
        if let Some(least) = self.min_width {
            out.attribute("data-min-width", &least.to_string());
        }
        if let Some(order) = order {
            let aria = match order {
                Some(SortOrder::Ascending) => "ascending",
                Some(SortOrder::Descending) => "descending",
                None => "none",
            };
            out.attribute("aria-sort", aria);
        }
        out.markup("><div class=\"ant-data-table-header\">");
        if tools.movers.iter().any(|mover| mover == id) {
            out.markup("<button type=\"button\" class=\"antilia-col-mover\"");
            out.attribute("title", &tools.move_label);
            out.attribute("aria-label", &tools.move_label);
            out.markup(">");
            out.markup(MOVER);
            out.markup("</button>");
        }
        match &self.sort {
            Some(key) => {
                let action = format!("{SORT_ACTION_PREFIX}{key}");
                let link = headers.link(key);
                out.markup("<a class=\"ant-data-table-sort\"");
                if let Some(link) = link {
                    out.attribute("href", link);
                }
                out.attribute("data-dt-action", &action);
                out.markup("><span class=\"ant-data-table-sort-title\">");
                out.text(&text);
                out.markup("</span></a><a class=\"ant-data-table-sort-arrows\"");
                if let Some(link) = link {
                    out.attribute("href", link);
                }
                out.markup(" aria-hidden=\"true\" tabindex=\"-1\"");
                out.attribute("data-dt-action", &action);
                out.markup(
                    "><span class=\"ant-data-table-sort-asc\">&#9650;</span>\
                     <span class=\"ant-data-table-sort-desc\">&#9660;</span></a>",
                );
            }
            None => {
                out.markup("<span class=\"ant-data-table-sort-title\">");
                out.text(&text);
                out.markup("</span>");
            }
        }
        out.markup("</div>");
        if tools.resizers.iter().any(|resizer| resizer == id) {
            write_resizer(out, &tools.resize_label);
        }
        out.markup("</th>");
        Ok(())
    }
}

/// Writes the edge of a header cell that resizes its column, labelled `label`.
pub(crate) fn write_resizer(out: &mut bails::HtmlWriter, label: &str) {
    out.markup("<span class=\"antilia-col-resizer\" role=\"separator\" aria-orientation=\"vertical\" tabindex=\"0\"");
    out.attribute("aria-label", label);
    out.attribute("title", label);
    out.markup("></span>");
}
