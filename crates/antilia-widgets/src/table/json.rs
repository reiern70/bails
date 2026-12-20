//! The rows of an [`AntiliaTable`](super::AntiliaTable) as JSON (#455), for the data table module of Advanced
//! Widgets: the row template the module fills, written from the columns' templates; the rows the server writes from
//! it, as the module fills them; and the rows the module asks the table's resource for, as the contract's
//! `rows.schema.json` has them.

use std::ops::RangeInclusive;
use std::time::Duration;

use bails::data::{DataProvider, Query, Sort};
use bails::{Answer, BoxFuture, Error, ErrorKind, Keyed, PageContext, Params, RenderContext, Result};
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::mounted::{self, MountedRows};
use super::template::{
    self, Attribute, CLASS_FIELD, DISABLED_CLASS, TEXT_MOST, Token, UNAVAILABLE, UNCHECKED_SUFFIX, VOID, decoded,
    escape, is_link, js_string,
};
use super::{Footer, Reading, RowActions};

/// The action the module sends when the rows it fetched count otherwise than the table's navigation, which renders
/// again with what the table reads now.
pub const RECOUNT_ACTION: &str = "_antilia-recount";

/// The function of the module that gives a table its rows, `antilia-table-rows({ id, answer?, row? })`: those of
/// `answer`, the row `row` again, or, with neither, those it fetches.
pub const ROWS_CALL: &str = "antilia-table-rows";

/// The most rows the module asks for at once.
pub const MOST_ROWS_ASKED: u64 = 1000;

/// The longest text of the rows the module takes in a call of [`ROWS_CALL`], in characters: a longer one has it fetch
/// them instead.
pub const ANSWER_MOST: usize = 4_000_000;

/// The field Bails' glue adds to the recount of a table: how many rows it shows.
pub(super) const SHOWN_FIELD: &str = "shown";

/// The field Bails' glue adds to the recount of a table: `1` while it has its row that loads more of them.
pub(super) const MORE_FIELD: &str = "more";

/// The table's resource the module fetches its rows from.
pub(super) const ROWS_RESOURCE: &str = "rows";

/// The class of the template of a row.
pub(super) const TEMPLATE_CLASS: &str = "ant-data-table-row-template";

/// The class of the footer's row that tells the rows could not be loaded.
pub(super) const ROWS_ERROR_CLASS: &str = "ant-data-table-rows-error";

/// How often the module may fetch the rows again, in milliseconds.
const POLL: RangeInclusive<u128> = 1000..=9_999_999;

/// The milliseconds of a poll every `every`, within [`POLL`].
pub(crate) fn poll_millis(every: Duration) -> u128 {
    every.as_millis().clamp(*POLL.start(), *POLL.end())
}

/// The longest key, sort or other text of a request, in characters.
const MOST_TEXT: usize = 256;

/// The largest place of a first row a request asks for, of 15 digits.
const MOST_FIRST: u64 = 999_999_999_999_999;

const FIELD: &str = "data-dt-field";
const FILLS: &str = "data-dt-attr-";
const CHECKED: &str = "data-dt-checked";
const ACTION: &str = "data-dt-action";
const UNCHECKED_ACTION: &str = "data-dt-action-unchecked";

/// The class of a row's own selection check box.
const ROW_BOX: &str = "ant-data-table-select";

/// The attributes the module fills, with the elements it fills each on: any when there are none.
const FILLED: [(&str, &[&str]); 7] = [
    ("aria-label", &[]),
    ("aria-description", &[]),
    ("title", &[]),
    ("alt", &["img", "area", "input"]),
    ("value", &["input", "option", "button", "progress", "meter"]),
    ("href", &["a", "area"]),
    ("data-antilia-copy", &[]),
];

/// Where an [`AntiliaTable`](super::AntiliaTable) whose rows are [JSON](super::AntiliaTable::json_rows) reads those
/// the module asks for: the provider and the [`Reading`] the page's [`load`](bails::DataPage::load) reads them with,
/// whose sort they take.
pub struct JsonRows<P: DataProvider> {
    provider: P,
    reading: Reading,
    footer: Option<Box<dyn FooterOf<P::Filter>>>,
    poll: Option<Duration>,
    lazy: bool,
    mounted: Option<MountedUrl<P::Filter>>,
}

/// The URL of the mounted rows a table in `sort` and `filter` fetches.
pub(super) type MountedUrl<F> = fn(Option<&Sort>, &F, &RenderContext<'_>) -> Result<String>;

impl<P: DataProvider> JsonRows<P> {
    /// The rows of `provider`, read as `reading` reads them for the page.
    pub fn new(reading: Reading, provider: P) -> Self {
        Self {
            provider,
            reading,
            footer: None,
            poll: None,
            lazy: false,
            mounted: None,
        }
    }

    /// The rows' answers have the footer's data, which `footer` reads as the page's
    /// [`load_with_footer`](Reading::load_with_footer) does.
    pub fn footer(mut self, footer: impl Footer<P::Filter> + 'static) -> Self {
        self.footer = Some(Box::new(footer));
        self
    }

    /// The browser fetches the rows shown again every `every`, from a second up to 9,999,999 milliseconds.
    pub fn poll(mut self, every: Duration) -> Self {
        self.poll = Some(every);
        self
    }

    /// The server writes no rows: the module fetches them as the page starts, the table busy until they come.
    pub fn lazy(mut self) -> Self {
        self.lazy = true;
        self
    }

    /// The module fetches the rows from [`JsonRowsResource<M>`](super::JsonRowsResource), mounted at an application
    /// path, instead of the table's resource (#673): the table's sort and filter in its URL.
    pub fn mounted<M>(mut self) -> Self
    where
        M: MountedRows,
        M::Provider: DataProvider<Row = P::Row, Filter = P::Filter>,
    {
        self.mounted = Some(mounted::url::<M>);
        self
    }
}

/// The [`JsonRows`] a table keeps, its provider's type erased.
pub(super) struct Json<R, F> {
    pub(super) reading: Reading,
    footer: Option<Box<dyn FooterOf<F>>>,
    poll: Option<u128>,
    pub(super) lazy: bool,
    pub(super) mounted: Option<MountedUrl<F>>,
    reader: Box<dyn ReadWindow<R, F>>,
}

impl<P: DataProvider + 'static> From<JsonRows<P>> for Json<P::Row, P::Filter> {
    fn from(rows: JsonRows<P>) -> Self {
        Self {
            reading: rows.reading,
            footer: rows.footer,
            poll: rows.poll.map(poll_millis),
            lazy: rows.lazy,
            mounted: rows.mounted,
            reader: Box::new(rows.provider),
        }
    }
}

impl<R, F> Json<R, F> {
    /// The rows `filter` keeps from `first`, `count` of them at most, in `sort`, before the `end`th, how many it keeps,
    /// and the footer's data, when the rows have a footer.
    pub(super) fn window<'a>(
        &'a self,
        first: u64,
        count: u64,
        end: u64,
        sort: Option<&'a Sort>,
        filter: &'a F,
        cx: &'a PageContext<'a>,
    ) -> BoxFuture<'a, Result<Window<R>>> {
        self.reader
            .window(first, count, end, sort, filter, self.footer.as_deref(), cx)
    }

    /// How many rows the module may show of the `count` the filter keeps: as many, but for an infinite table, whose
    /// list ends at its reading's most.
    pub(super) fn listed(&self, count: u64) -> u64 {
        if self.reading.infinite {
            count.min(self.reading.most)
        } else {
            count
        }
    }

    /// The attributes of the row template's element: the URL of the rows, the first and how many of them a page shows,
    /// how many the filter keeps, the action that counts them again, and how often they are fetched again.
    pub(super) fn template_attributes(
        &self,
        url: &str,
        first: u64,
        count: u64,
        items: u64,
    ) -> Vec<(&'static str, String)> {
        let mut attributes = vec![
            ("class", TEMPLATE_CLASS.to_owned()),
            ("data-dt-rows", url.to_owned()),
            ("data-dt-first", first.to_string()),
            ("data-dt-count", count.clamp(1, MOST_ROWS_ASKED).to_string()),
            ("data-dt-item-count", items.to_string()),
            ("data-dt-recount", RECOUNT_ACTION.to_owned()),
        ];
        if let Some(every) = self.poll {
            attributes.push(("data-dt-poll", every.to_string()));
        }
        attributes
    }
}

/// The rows of a window, how many the filter keeps, and the footer's data.
pub(super) type Window<R> = (Vec<R>, u64, Option<Value>);

/// The call of [`ROWS_CALL`] that gives the table of the markup id `id` what `given` holds under `name`, `answer` or
/// `row`; or, when its text is longer than [`ANSWER_MOST`], the call that has the module fetch the rows instead.
pub(super) fn rows_call(id: &str, given: Option<(&str, Value)>) -> Value {
    let mut call = json!({ "id": id });
    if let Some((name, value)) = given.filter(|(_, value)| fits(value)) {
        call[name] = value;
    }
    call
}

/// Whether the module takes `value` in a call: its text, in bytes, is no longer than [`ANSWER_MOST`], which counts
/// characters.
pub(super) fn fits(value: &impl serde::Serialize) -> bool {
    serde_json::to_string(value).is_ok_and(|text| text.len() <= ANSWER_MOST)
}

/// Reads a footer's data.
trait FooterOf<F>: Send + Sync {
    fn footer<'a>(&'a self, filter: &'a F, count: u64, cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Value>>;
}

impl<F, T: Footer<F>> FooterOf<F> for T {
    fn footer<'a>(&'a self, filter: &'a F, count: u64, cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Value>> {
        Box::pin(Footer::footer(self, filter, count, cx))
    }
}

/// Reads a window of the rows of a provider.
trait ReadWindow<R, F>: Send + Sync {
    #[allow(clippy::too_many_arguments)]
    fn window<'a>(
        &'a self,
        first: u64,
        count: u64,
        end: u64,
        sort: Option<&'a Sort>,
        filter: &'a F,
        footer: Option<&'a dyn FooterOf<F>>,
        cx: &'a PageContext<'a>,
    ) -> BoxFuture<'a, Result<Window<R>>>;
}

impl<P: DataProvider> ReadWindow<P::Row, P::Filter> for P {
    fn window<'a>(
        &'a self,
        first: u64,
        count: u64,
        end: u64,
        sort: Option<&'a Sort>,
        filter: &'a P::Filter,
        footer: Option<&'a dyn FooterOf<P::Filter>>,
        cx: &'a PageContext<'a>,
    ) -> BoxFuture<'a, Result<Window<P::Row>>> {
        Box::pin(async move {
            let total = self.count(filter, cx).await?;
            let footer = match footer {
                Some(footer) => Some(footer.footer(filter, total, cx).await?),
                None => None,
            };
            let end = end.min(total);
            if first >= end {
                return Ok((Vec::new(), total, footer));
            }
            let count = count.min(end - first);
            let mut rows = self.rows(&Query::new(first, count, sort, filter), cx).await?;
            rows.truncate(usize::try_from(count).unwrap_or(usize::MAX));
            Ok((rows, total, footer))
        })
    }
}

/// What a request of the rows asks for, as the schema's `$defs/request` has it: the rows from `first`, `count` of them,
/// or the row of `key` alone. Its `sort` and `ascending` are read and left: a table sorts by its state alone (#151).
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Asked {
    pub(super) first: u64,
    pub(super) count: Option<u64>,
    pub(super) key: Option<String>,
}

/// Reads the request of the rows in `params`; an error of kind [`BadRequest`](ErrorKind::BadRequest) for a value the
/// schema refuses.
pub(super) fn asked(params: &Params) -> Result<Asked> {
    let number = |name: &str, range: RangeInclusive<u64>| -> Result<Option<u64>> {
        params
            .get(name)
            .map(|text| {
                (text.len() <= 15 && !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
                    .then(|| text.parse::<u64>().ok())
                    .flatten()
                    .filter(|number| range.contains(number))
                    .ok_or_else(|| refused(name))
            })
            .transpose()
    };
    let text = |name: &str, least: usize| -> Result<Option<String>> {
        params
            .get(name)
            .map(|text| {
                (least..=MOST_TEXT)
                    .contains(&text.chars().count())
                    .then(|| text.to_owned())
                    .ok_or_else(|| refused(name))
            })
            .transpose()
    };
    let first = number("first", 0..=MOST_FIRST)?.unwrap_or(0);
    let count = number("count", 1..=MOST_ROWS_ASKED)?;
    let key = text("key", 1)?;
    text("sort", 0)?;
    if params
        .get("ascending")
        .is_some_and(|value| !matches!(value, "true" | "false"))
    {
        return Err(refused("ascending"));
    }
    Ok(Asked { first, count, key })
}

pub(super) fn refused(name: &str) -> Error {
    Error::new(
        ErrorKind::BadRequest,
        format!("the request of the rows has a `{name}` the schema refuses"),
    )
}

impl<R: Keyed, F> Json<R, F> {
    /// The answer to `asked`, of the rows of `window`, a page of `count`, each as `entry` writes it with its number.
    pub(super) fn answer(
        &self,
        asked: &Asked,
        count: u64,
        (rows, total, footer): Window<R>,
        entry: impl Fn(&R, u64) -> Result<Value>,
    ) -> Result<Answer> {
        let mut answered = Vec::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            if asked.key.as_ref().is_some_and(|key| *key != row.key().to_string()) {
                continue;
            }
            let number = asked
                .first
                .saturating_add(u64::try_from(index).unwrap_or(u64::MAX))
                .saturating_add(1);
            answered.push(entry(row, number)?);
        }
        let page = if self.reading.infinite { 0 } else { asked.first / count };
        let mut answer = json!({ "rows": answered, "itemCount": self.listed(total), "currentPage": page });
        if let Some(footer) = footer {
            answer["footer"] = footer;
        }
        Answer::json(&answer)
    }
}

/// The row `row`, of the number `number`, with `actions`, their reasons in the texts `text` gives.
pub(super) fn entry<R: Keyed + Serialize>(
    row: &R,
    number: u64,
    selected: bool,
    actions: RowActions,
    text: &dyn Fn(&str) -> Result<String>,
) -> Result<Entry> {
    let key = row.key().to_string();
    let data = serde_json::to_value(row).map_err(|error| {
        Error::new(
            ErrorKind::Internal,
            format!("the row `{key}` of the table does not serialize: {error}"),
        )
    })?;
    if !data.is_object() {
        return Err(Error::new(
            ErrorKind::Internal,
            format!("the row `{key}` of a table of JSON rows is no object, which the data table module takes"),
        ));
    }
    let disabled = actions
        .disabled
        .into_iter()
        .map(|(action, reason)| {
            let reason = if reason.is_empty() { reason } else { text(&reason)? };
            Ok((action, reason))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Entry {
        key,
        number,
        selected,
        data,
        hidden: actions.hidden,
        disabled,
    })
}

/// A row as the module takes it, in an answer and in the rows the server writes.
pub(super) struct Entry {
    pub(super) key: String,
    pub(super) number: u64,
    pub(super) selected: bool,
    pub(super) data: Value,
    pub(super) hidden: Vec<String>,
    pub(super) disabled: Vec<(String, String)>,
}

/// The name in a row's data of the texts its columns show in place of their fields ([`Column::shown`](super::Column)).
const SHOWN_TEXTS: &str = "$shown";

/// The name among [`SHOWN_TEXTS`] of the text of the column `id`, of the characters a placeholder's path takes.
fn shown_name(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '$' })
        .collect()
}

/// The path in a row's data of the text the column `id` shows in place of its first field.
pub(super) fn shown_path(id: &str) -> String {
    format!("{SHOWN_TEXTS}.{}", shown_name(id))
}

impl Entry {
    /// Adds the text `text` that the column `id` shows in place of its first field.
    pub(super) fn show(&mut self, id: &str, text: String) {
        if !self.data[SHOWN_TEXTS].is_object() {
            self.data[SHOWN_TEXTS] = json!({});
        }
        self.data[SHOWN_TEXTS][shown_name(id)] = Value::String(text);
    }

    /// The row as the answer's `rows` hold it.
    pub(super) fn to_json(&self) -> Value {
        let mut row = json!({ "key": self.key, "number": self.number, "selected": self.selected, "data": self.data });
        if !self.hidden.is_empty() {
            row["hiddenActions"] = json!(self.hidden);
        }
        if !self.disabled.is_empty() {
            let reasons: Map<String, Value> = self
                .disabled
                .iter()
                .map(|(action, reason)| (action.clone(), Value::String(reason.clone())))
                .collect();
            row["disabledActions"] = Value::Object(reasons);
        }
        row
    }

    /// The value the module fills a row's `path` with.
    fn value(&self, path: &str) -> Option<Value> {
        match path {
            "@number" => Some(json!(self.number)),
            "@key" => Some(Value::String(self.key.clone())),
            "@selected" => Some(Value::Bool(self.selected)),
            _ => value_at(&self.data, path).cloned(),
        }
    }

    fn disabled(&self, action: &str) -> Option<&str> {
        self.disabled
            .iter()
            .find(|(each, _)| each == action)
            .map(|(_, reason)| reason.as_str())
    }
}

/// The value at the dotted `path` of `data`, as the module reads it: each name one of its own.
fn value_at<'v>(data: &'v Value, path: &str) -> Option<&'v Value> {
    path.split('.').try_fold(data, |value, name| match value {
        Value::Object(object) => object.get(name),
        Value::Array(items) => name
            .parse::<usize>()
            .ok()
            .filter(|index| index.to_string() == name)
            .and_then(|index| items.get(index)),
        _ => None,
    })
}

/// The text the module fills with `value`: a text, cut to its first thousand characters, a number or a boolean as
/// JavaScript writes it; nothing for anything else.
fn text_of(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => cut(text),
        Some(value @ (Value::Number(_) | Value::Bool(_))) => js_string(value),
        _ => String::new(),
    }
}

fn cut(text: &str) -> String {
    text.chars().take(TEXT_MOST).collect()
}

/// The cell of the row template for a column of the class `class` whose cells' template is `source`, as the module
/// fills it: a placeholder that is all an element holds is the element's `data-dt-field`, one among other text a
/// `<span>` of its own, one in an attribute the module fills its `data-dt-attr-`, and one that is a class of its own
/// `data-dt-class`. `Err` with what the module cannot fill: a raw `{{{path}}}`, or a placeholder in another attribute.
pub(super) fn module_cell(class: Option<&str>, source: &str) -> std::result::Result<String, String> {
    let mut out = String::from("<td");
    if let Some(class) = class {
        push(&mut out, "class", Some(class));
    }
    match whole_placeholder(source) {
        Some(path) => {
            push(&mut out, FIELD, Some(path));
            out.push_str("></td>");
        }
        None => {
            out.push('>');
            convert(source, &mut out)?;
            out.push_str("</td>");
        }
    }
    Ok(out)
}

/// The path of the one placeholder `text` is, but for white space around it.
fn whole_placeholder(text: &str) -> Option<&str> {
    let trimmed = text.trim();
    match template::placeholder(trimmed) {
        Some((path, false, length)) if length == trimmed.len() => Some(path),
        _ => None,
    }
}

fn convert(source: &str, out: &mut String) -> std::result::Result<(), String> {
    let tokens = template::tokens(source);
    let mut kept = 0usize;
    let mut index = 0;
    while let Some(token) = tokens.get(index) {
        index += 1;
        match token {
            Token::Text(text) if kept == 0 => text_fields(text, out)?,
            Token::Text(text) => out.push_str(text),
            Token::End { raw, tag } => {
                if tag == "template" {
                    kept = kept.saturating_sub(1);
                }
                out.push_str(raw);
            }
            Token::Start {
                raw,
                tag,
                attributes,
                self_closing,
            } => {
                if kept > 0 || tag == "template" {
                    if tag == "template" && !self_closing {
                        kept += 1;
                    }
                    out.push_str(raw);
                    continue;
                }
                let alone = match (tokens.get(index), tokens.get(index + 1)) {
                    (Some(Token::Text(text)), Some(Token::End { raw, tag: end }))
                        if end == tag && !self_closing && !VOID.contains(&tag.as_str()) =>
                    {
                        whole_placeholder(text).map(|path| (path, *raw))
                    }
                    _ => None,
                };
                start_tag(tag, attributes, *self_closing, alone.map(|(path, _)| path), out)?;
                if let Some((_, end)) = alone {
                    out.push_str(end);
                    index += 2;
                }
            }
        }
    }
    Ok(())
}

/// Writes `text` with each of its placeholders a `<span>` the module fills.
fn text_fields(text: &str, out: &mut String) -> std::result::Result<(), String> {
    let mut rest = text;
    while let Some(at) = rest.find("{{") {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        match template::placeholder(rest) {
            Some((path, true, _)) => return Err(format!("the raw placeholder {{{{{{{path}}}}}}}")),
            Some((path, false, length)) => {
                out.push_str("<span");
                push(out, FIELD, Some(path));
                out.push_str("></span>");
                rest = &rest[length..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    Ok(())
}

/// Writes the start tag `tag` of the row template, with the `data-dt-` attributes of its placeholders, and the
/// `data-dt-field` of `field`, when its content is that placeholder alone.
fn start_tag(
    tag: &str,
    attributes: &[Attribute],
    self_closing: bool,
    field: Option<&str>,
    out: &mut String,
) -> std::result::Result<(), String> {
    out.push('<');
    out.push_str(tag);
    let value_of = |name: &str| {
        attributes
            .iter()
            .find(|attribute| attribute.name == name)
            .and_then(|attribute| attribute.value.as_ref())
            .map(|(_, value)| value.as_str())
    };
    for Attribute { name, value } in attributes {
        let Some((quote, value)) = value else {
            out.push(' ');
            out.push_str(name);
            continue;
        };
        if !value.contains("{{") {
            write_raw(out, name, *quote, value);
        } else if value.contains("{{{") {
            return Err(format!("the raw placeholder in the attribute {name} of <{tag}>"));
        } else if FILLED.iter().any(|(filled, _)| filled == name) {
            write_raw(out, &format!("{FILLS}{name}"), *quote, value);
        } else if name == "class" && value_of(CLASS_FIELD).is_none() {
            let (paths, statics): (Vec<&str>, Vec<&str>) =
                value.split_ascii_whitespace().partition(|class| class.contains("{{"));
            let [path] = paths[..] else {
                return Err(format!("the class of <{tag}> takes more than one of a row's values"));
            };
            let path = whole_placeholder(path).ok_or_else(|| format!("the class {path} of <{tag}>"))?;
            if !statics.is_empty() {
                write_raw(out, name, *quote, &statics.join(" "));
            }
            push(out, CLASS_FIELD, Some(path));
        } else {
            return Err(format!(
                "the attribute {name} of <{tag}> takes a row's value, which the module fills in a class or in {} alone",
                FILLED.map(|(filled, _)| filled).join(", ")
            ));
        }
    }
    if let Some(path) = field {
        push(out, FIELD, Some(path));
    }
    if tag == "input"
        && value_of(CHECKED).is_some()
        && value_of(UNCHECKED_ACTION).is_none()
        && let Some(action) = value_of(ACTION)
    {
        write_raw(out, UNCHECKED_ACTION, '"', &format!("{action}{UNCHECKED_SUFFIX}"));
    }
    out.push_str(if self_closing { "/>" } else { ">" });
    Ok(())
}

fn write_raw(out: &mut String, name: &str, quote: char, value: &str) {
    out.push(' ');
    out.push_str(name);
    out.push('=');
    out.push(quote);
    out.push_str(value);
    out.push(quote);
}

/// Writes the attribute `name`, its value escaped; bare when it has none.
fn push(out: &mut String, name: &str, value: Option<&str>) {
    out.push(' ');
    out.push_str(name);
    if let Some(value) = value {
        out.push_str("=\"");
        escape(value, out);
        out.push('"');
    }
}

/// What fills a row template, or the footer's row.
pub(super) enum Filling<'e> {
    /// A row, with its classes when it is selected, the markup id of its element, and the URL of the link of each
    /// of its actions for browsers without JavaScript (#792); none in a disabled table.
    Row {
        entry: &'e Entry,
        index: usize,
        selected: &'e [&'e str],
        id: Option<&'e str>,
        link: Option<&'e dyn Fn(&str) -> String>,
    },
    /// The footer, of these values.
    Footer(&'e Value),
}

impl Filling<'_> {
    fn value(&self, path: &str) -> Option<Value> {
        match self {
            Self::Row { entry, .. } => entry.value(path),
            Self::Footer(footer) => value_at(footer, path).cloned(),
        }
    }

    fn entry(&self) -> Option<&Entry> {
        match self {
            Self::Row { entry, .. } => Some(entry),
            Self::Footer(_) => None,
        }
    }

    fn link(&self, action: &str) -> Option<String> {
        match self {
            Self::Row { link: Some(link), .. } => Some(link(action)),
            _ => None,
        }
    }
}

/// What becomes of an element as it is filled.
enum Kept {
    /// It is written.
    Written,
    /// Its tags are left out, and what it holds is written: an action of the row's unavailable, shown as text.
    Unwrapped,
}

/// `template`, the HTML of a row of the row template or of the footer's row, filled as the module fills it: each
/// `data-dt-field` its text, each `data-dt-attr-` its attribute, each `data-dt-class` its class and each
/// `data-dt-checked` its check; a row's actions hidden left out, those disabled marked with their reasons; and the
/// row's `<tr>` with its key, number, even or odd class and those of a selected row.
pub(super) fn fill(template: &str, filling: &Filling<'_>) -> String {
    let mut out = String::with_capacity(template.len() * 2);
    let mut open: Vec<(String, Kept)> = Vec::new();
    let mut skipping: Option<(usize, bool)> = None;
    let mut kept = 0usize;
    let mut row_written = false;
    for token in template::tokens(template) {
        if let Some((depth, write_end)) = skipping {
            match token {
                Token::Start { tag, self_closing, .. } if !self_closing && !VOID.contains(&tag.as_str()) => {
                    open.push((tag, Kept::Written))
                }
                Token::End { raw, tag } => {
                    close(&mut open, &tag);
                    if open.len() <= depth {
                        skipping = None;
                        if write_end {
                            out.push_str(raw);
                        }
                    }
                }
                _ => {}
            }
            continue;
        }
        match token {
            Token::Text(text) => out.push_str(text),
            Token::End { raw, tag } => {
                if kept > 0 && tag == "template" {
                    kept -= 1;
                }
                if matches!(close(&mut open, &tag), Some(Kept::Written) | None) {
                    out.push_str(raw);
                }
            }
            Token::Start {
                raw, tag, self_closing, ..
            } if kept > 0 => {
                if tag == "template" && !self_closing {
                    kept += 1;
                }
                out.push_str(raw);
            }
            Token::Start {
                raw,
                tag,
                attributes,
                self_closing,
            } => {
                let ends = !self_closing && !VOID.contains(&tag.as_str());
                if tag == "template" {
                    kept += usize::from(ends);
                    out.push_str(raw);
                    continue;
                }
                if tag == "tr" && !row_written {
                    row_written = true;
                    if let Filling::Row { .. } = filling {
                        write_row(&attributes, filling, &mut out);
                        if ends {
                            open.push((tag, Kept::Written));
                        }
                        continue;
                    }
                }
                let field = attribute(&attributes, FIELD).filter(|_| ends);
                match start(&tag, &attributes, self_closing, filling, &mut out) {
                    None => {
                        if ends {
                            open.push((tag, Kept::Written));
                            skipping = Some((open.len() - 1, false));
                        }
                    }
                    Some(how) => {
                        let written = matches!(how, Kept::Written);
                        if let Some(path) = field {
                            escape(&text_of(filling.value(&path).as_ref()), &mut out);
                            open.push((tag, how));
                            skipping = Some((open.len() - 1, written));
                        } else if ends {
                            open.push((tag, how));
                        }
                    }
                }
            }
        }
    }
    out
}

/// Takes the innermost element `tag` out of `open`, with those still open inside it, and tells what became of it.
fn close(open: &mut Vec<(String, Kept)>, tag: &str) -> Option<Kept> {
    let at = open.iter().rposition(|(each, _)| each == tag)?;
    open.truncate(at + 1);
    open.pop().map(|(_, kept)| kept)
}

/// The value of the attribute `name`, its character references read.
fn attribute(attributes: &[Attribute], name: &str) -> Option<String> {
    attributes
        .iter()
        .find(|attribute| attribute.name == name)
        .map(|attribute| match &attribute.value {
            Some((_, value)) => decoded(value).unwrap_or_else(|| value.clone()),
            None => String::new(),
        })
}

/// The attributes of an element, by their names, in their order, their values read.
struct Attributes(Vec<(String, Option<String>)>);

impl Attributes {
    fn of(attributes: &[Attribute]) -> Self {
        Self(
            attributes
                .iter()
                .map(|attribute| {
                    let value = attribute
                        .value
                        .as_ref()
                        .map(|(_, value)| decoded(value).unwrap_or_else(|| value.clone()));
                    (attribute.name.clone(), value)
                })
                .collect(),
        )
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(each, _)| each == name)
            .map(|(_, value)| value.as_deref().unwrap_or_default())
    }

    fn set(&mut self, name: &str, value: &str) {
        match self.0.iter_mut().find(|(each, _)| each == name) {
            Some((_, kept)) => *kept = Some(value.to_owned()),
            None => self.0.push((name.to_owned(), Some(value.to_owned()))),
        }
    }

    fn remove(&mut self, name: &str) {
        self.0.retain(|(each, _)| each != name);
    }

    fn add_class(&mut self, class: &str) {
        let classes = self.get("class").unwrap_or_default();
        if !classes.split_ascii_whitespace().any(|each| each == class) {
            let joined = if classes.trim().is_empty() {
                class.to_owned()
            } else {
                format!("{} {class}", classes.trim_end())
            };
            self.set("class", &joined);
        }
    }

    fn has_class(&self, class: &str) -> bool {
        self.get("class")
            .is_some_and(|classes| classes.split_ascii_whitespace().any(|each| each == class))
    }

    fn write(&self, tag: &str, self_closing: bool, out: &mut String) {
        out.push('<');
        out.push_str(tag);
        for (name, value) in &self.0 {
            push(out, name, value.as_deref());
        }
        out.push_str(if self_closing { "/>" } else { ">" });
    }
}

/// Writes the row's `<tr>`: its key, number and classes.
fn write_row(attributes: &[Attribute], filling: &Filling<'_>, out: &mut String) {
    let Filling::Row {
        entry,
        index,
        selected,
        id,
        ..
    } = filling
    else {
        return;
    };
    let mut written = Attributes::of(attributes);
    if let Some(id) = id {
        written.set("id", id);
    }
    written.set("data-key", &entry.key);
    written.set("data-number", &entry.number.to_string());
    written.add_class(if index % 2 == 0 { "even" } else { "odd" });
    if entry.selected {
        for class in *selected {
            written.add_class(class);
        }
    }
    written.write("tr", false, out);
}

/// Writes the start tag `tag` filled, and tells what becomes of its element; `None` for one left out.
fn start(
    tag: &str,
    attributes: &[Attribute],
    self_closing: bool,
    filling: &Filling<'_>,
    out: &mut String,
) -> Option<Kept> {
    let mut written = Attributes::of(attributes);
    let entry = filling.entry();
    let action = written.get(ACTION).map(str::to_owned);
    let hidden = entry
        .zip(action.as_deref())
        .is_some_and(|(entry, action)| entry.hidden.iter().any(|each| each == action));
    let reason = entry
        .zip(action.as_deref())
        .and_then(|(entry, action)| entry.disabled(action));
    let unavailable = (hidden || reason.is_some()) && written.get(UNAVAILABLE) == Some("text");
    if hidden && !unavailable {
        return None;
    }
    if let Some(path) = written.get(CLASS_FIELD).map(str::to_owned) {
        let class = text_of(filling.value(&path).as_ref());
        if is_class(&class) {
            written.add_class(&class);
        }
    }
    for (name, tags) in FILLED {
        let Some(pattern) = written.get(&format!("{FILLS}{name}")).map(str::to_owned) else {
            continue;
        };
        if !tags.is_empty() && !tags.contains(&tag) {
            continue;
        }
        let text = cut(&replaced(&pattern, filling));
        match name {
            "href" if !is_link(&text) => written.remove(name),
            "value" if matches!(tag, "progress" | "meter") && !in_range(tag, &text, &written) => {
                written.remove(name);
            }
            _ => written.set(name, &text),
        }
    }
    if tag == "input" {
        let checked = match written.get(CHECKED) {
            Some(path) => Some(filling.value(path) == Some(Value::Bool(true))),
            None => entry.filter(|_| written.has_class(ROW_BOX)).map(|entry| entry.selected),
        };
        match checked {
            Some(true) => written.set("checked", ""),
            Some(false) => written.remove("checked"),
            None => {}
        }
    }
    if unavailable {
        return Some(Kept::Unwrapped);
    }
    if let Some(reason) = reason {
        written.set("aria-disabled", "true");
        written.add_class(DISABLED_CLASS);
        if !reason.is_empty() {
            written.set("title", reason);
            written.set("aria-description", reason);
        }
    }
    if tag == "a"
        && let Some(action) = action.as_deref()
    {
        match filling.link(action).filter(|_| reason.is_none()) {
            Some(url) => written.set("href", &url),
            None => written.remove("href"),
        }
    }
    written.write(tag, self_closing, out);
    Some(Kept::Written)
}

/// `pattern` with each `{{path}}` the text of its value, as the module fills it.
fn replaced(pattern: &str, filling: &Filling<'_>) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while let Some(at) = rest.find("{{") {
        out.push_str(&rest[..at]);
        let inner = &rest[at + 2..];
        let path_from = inner.len() - inner.trim_start().len();
        let path_length = inner[path_from..]
            .find(|c: char| c == '{' || c == '}' || c.is_whitespace())
            .unwrap_or(inner.len() - path_from);
        let path = &inner[path_from..path_from + path_length];
        let tail = &inner[path_from + path_length..];
        let spaces = tail.len() - tail.trim_start().len();
        if path.is_empty() || !tail[spaces..].starts_with("}}") {
            out.push('{');
            rest = &rest[at + 1..];
            continue;
        }
        out.push_str(&text_of(filling.value(path).as_ref()));
        rest = &tail[spaces + 2..];
    }
    out.push_str(rest);
    out
}

/// Whether `class` is a class the module adds: a letter, then up to 63 letters, digits, `-` and `_`.
fn is_class(class: &str) -> bool {
    let mut chars = class.chars();
    class.len() <= 64
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// Whether `text` is a value the `<progress>` or `<meter>` `tag` takes, within its bounds.
fn in_range(tag: &str, text: &str, attributes: &Attributes) -> bool {
    let number = |text: Option<&str>| -> Option<f64> {
        let text = text?;
        let digits = text.strip_prefix('-').unwrap_or(text);
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "0"));
        let plain = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
        (plain(whole) && plain(fraction)).then(|| text.parse().ok()).flatten()
    };
    let Some(value) = number(Some(text)) else {
        return false;
    };
    let least = if tag == "meter" {
        number(attributes.get("min")).unwrap_or(0.0)
    } else {
        0.0
    };
    value >= least && value <= number(attributes.get("max")).unwrap_or(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> Entry {
        Entry {
            key: "7".into(),
            number: 3,
            selected: true,
            data: json!({ "name": "Ana <A>", "status": "vip", "page": "/people/7", "done": true }),
            hidden: vec!["drop".into()],
            disabled: vec![("greet".into(), "Busy now".into())],
        }
    }

    #[test]
    fn a_columns_template_becomes_the_cell_the_module_fills() {
        assert_eq!(
            module_cell(Some("number"), " {{@number}} ").unwrap(),
            "<td class=\"number\" data-dt-field=\"@number\"></td>"
        );
        assert_eq!(
            module_cell(
                Some("name"),
                "<span title=\"{{name}}, row {{@number}}\">{{name}}</span>"
            )
            .unwrap(),
            "<td class=\"name\"><span data-dt-attr-title=\"{{name}}, row {{@number}}\" data-dt-field=\"name\"></span></td>"
        );
        assert_eq!(
            module_cell(
                None,
                "<button type=\"button\" data-dt-action=\"greet\">Greet {{name}}</button>"
            )
            .unwrap(),
            "<td><button type=\"button\" data-dt-action=\"greet\">Greet <span data-dt-field=\"name\"></span></button></td>"
        );
        assert_eq!(
            module_cell(None, "<a class=\"link {{status}}\" href=\"{{page}}\">x</a>").unwrap(),
            "<td><a class=\"link\" data-dt-class=\"status\" data-dt-attr-href=\"{{page}}\">x</a></td>"
        );
        assert_eq!(
            module_cell(
                None,
                "<input type=\"checkbox\" data-dt-action=\"done\" data-dt-checked=\"done\">"
            )
            .unwrap(),
            "<td><input type=\"checkbox\" data-dt-action=\"done\" data-dt-checked=\"done\" \
             data-dt-action-unchecked=\"done_unchecked\"></td>"
        );
        assert_eq!(
            module_cell(None, "<template><b>{{name}}</b></template>").unwrap(),
            "<td><template><b>{{name}}</b></template></td>"
        );
        assert!(module_cell(None, "{{{html}}}").is_err());
        assert!(module_cell(None, "<a data-id=\"{{id}}\">x</a>").is_err());
        assert!(module_cell(None, "<a class=\"{{a}} {{b}}\">x</a>").is_err());
    }

    #[test]
    fn a_row_is_filled_as_the_module_fills_it() {
        let template = "<tr><td class=\"ant-data-table-selection\"><input type=\"checkbox\" class=\"ant-data-table-select\" \
                        data-dt-action=\"_antilia-select\"></td><td data-dt-field=\"name\"></td><td><a data-dt-class=\"status\" \
                        data-dt-attr-href=\"{{page}}\" data-dt-attr-title=\"{{name}} &amp; {{@number}}\">x</a></td>\
                        <td><button data-dt-action=\"greet\" title=\"Hi\">Greet <span data-dt-field=\"name\"></span></button>\
                        <button data-dt-action=\"drop\">Drop</button><input type=\"checkbox\" data-dt-checked=\"done\"></td></tr>";
        let entry = entry();
        let filled = fill(
            template,
            &Filling::Row {
                entry: &entry,
                index: 1,
                selected: &["selected"],
                id: Some("t-row-7"),
                link: None,
            },
        );
        assert_eq!(
            filled,
            "<tr id=\"t-row-7\" data-key=\"7\" data-number=\"3\" class=\"odd selected\"><td class=\"ant-data-table-selection\">\
             <input type=\"checkbox\" class=\"ant-data-table-select\" data-dt-action=\"_antilia-select\" checked=\"\"></td>\
             <td data-dt-field=\"name\">Ana &lt;A&gt;</td><td><a data-dt-class=\"status\" data-dt-attr-href=\"{{page}}\" \
             data-dt-attr-title=\"{{name}} &amp; {{@number}}\" class=\"vip\" title=\"Ana &lt;A&gt; &amp; 3\" href=\"/people/7\">x</a></td>\
             <td><button data-dt-action=\"greet\" title=\"Busy now\" aria-disabled=\"true\" \
             class=\"ant-data-table-action-disabled\" aria-description=\"Busy now\">Greet <span data-dt-field=\"name\">Ana &lt;A&gt;</span>\
             </button><input type=\"checkbox\" data-dt-checked=\"done\" checked=\"\"></td></tr>"
        );
    }

    #[test]
    fn a_link_to_elsewhere_and_a_value_out_of_bounds_are_left_out() {
        let entry = Entry {
            data: json!({ "page": "https://elsewhere.example/", "done": 2 }),
            ..entry()
        };
        let filling = Filling::Row {
            entry: &entry,
            index: 0,
            selected: &[],
            id: None,
            link: None,
        };
        assert_eq!(
            fill(
                "<tr><td><a href=\"#\" data-dt-attr-href=\"{{page}}\">x</a><progress data-dt-attr-value=\"{{done}}\" value=\"0\">\
                  </progress><b data-dt-attr-href=\"{{page}}\">y</b></td></tr>",
                &filling
            ),
            "<tr data-key=\"7\" data-number=\"3\" class=\"even\"><td><a data-dt-attr-href=\"{{page}}\">x</a>\
             <progress data-dt-attr-value=\"{{done}}\"></progress><b data-dt-attr-href=\"{{page}}\">y</b></td></tr>"
        );
    }

    #[test]
    fn an_unavailable_action_shown_as_text_keeps_its_content() {
        let entry = entry();
        let filling = Filling::Row {
            entry: &entry,
            index: 0,
            selected: &[],
            id: None,
            link: None,
        };
        assert_eq!(
            fill(
                "<tr><td><a data-dt-action=\"drop\" data-dt-unavailable=\"text\">Drop <b data-dt-field=\"name\"></b></a></td></tr>",
                &filling
            ),
            "<tr data-key=\"7\" data-number=\"3\" class=\"even\"><td>Drop <b data-dt-field=\"name\">Ana &lt;A&gt;</b></td></tr>"
        );
    }

    #[test]
    fn a_rows_link_takes_the_url_of_its_action_unless_it_is_disabled() {
        let entry = entry();
        let link = |action: &str| format!("/?e={action}-{}&a=1", entry.key);
        let template = "<tr><td><a href=\"#\" data-dt-action=\"edit\">Edit</a><a data-dt-action=\"greet\" href=\"#\">Greet</a>\
                        <button data-dt-action=\"pay\">Pay</button></td></tr>";
        let linked = Filling::Row {
            entry: &entry,
            index: 0,
            selected: &[],
            id: None,
            link: Some(&link),
        };
        assert_eq!(
            fill(template, &linked),
            "<tr data-key=\"7\" data-number=\"3\" class=\"even\"><td><a href=\"/?e=edit-7&amp;a=1\" data-dt-action=\"edit\">Edit</a>\
             <a data-dt-action=\"greet\" aria-disabled=\"true\" class=\"ant-data-table-action-disabled\" title=\"Busy now\" \
             aria-description=\"Busy now\">Greet</a><button data-dt-action=\"pay\">Pay</button></td></tr>"
        );
        let unlinked = Filling::Row {
            entry: &entry,
            index: 0,
            selected: &[],
            id: None,
            link: None,
        };
        assert!(
            !fill(template, &unlinked).contains("href"),
            "a disabled table writes no links"
        );
    }

    #[test]
    fn the_footer_is_filled_from_its_values() {
        assert_eq!(
            fill(
                "<td class=\"n\" data-dt-field=\"count\"></td><td></td>",
                &Filling::Footer(&json!({ "count": 900 }))
            ),
            "<td class=\"n\" data-dt-field=\"count\">900</td><td></td>"
        );
    }

    #[test]
    fn rows_longer_than_the_module_takes_in_a_call_are_fetched_instead() {
        let row = json!({ "key": "1", "data": { "name": "Ana" } });
        assert_eq!(
            rows_call("t", Some(("row", row.clone()))),
            json!({ "id": "t", "row": row })
        );
        let long = json!({ "key": "1", "data": { "name": "a".repeat(ANSWER_MOST) } });
        assert_eq!(rows_call("t", Some(("row", long))), json!({ "id": "t" }));
        assert_eq!(rows_call("t", None), json!({ "id": "t" }));
    }

    #[test]
    fn a_request_of_the_rows_is_read_as_the_schema_takes_it() {
        let params = |pairs: &[(&str, &str)]| {
            let mut params = Params::new();
            for (name, value) in pairs {
                params.push(*name, *value);
            }
            params
        };
        assert_eq!(
            asked(&params(&[
                ("first", "6"),
                ("count", "3"),
                ("sort", "name"),
                ("ascending", "false")
            ]))
            .unwrap(),
            Asked {
                first: 6,
                count: Some(3),
                key: None
            }
        );
        assert_eq!(
            asked(&params(&[("key", "8")])).unwrap(),
            Asked {
                first: 0,
                count: None,
                key: Some("8".into())
            }
        );
        for bad in [
            ("first", "-1"),
            ("first", "1e3"),
            ("first", "1234567890123456"),
            ("count", "0"),
            ("count", "1001"),
            ("key", ""),
            ("ascending", "yes"),
        ] {
            assert!(asked(&params(&[bad])).is_err(), "{bad:?}");
        }
        assert!(asked(&params(&[("key", &"k".repeat(257))])).is_err());
    }
}
