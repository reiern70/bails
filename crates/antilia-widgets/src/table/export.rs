//! A table's rows exported as a file (#412), as Advanced Widgets' grids export them: CSV or an Excel workbook, by an
//! action of its navigation that downloads it without leaving the page (#179), or follows its link without JavaScript.
//! The file holds the rows the table's filter keeps, in its sort, or, when any are selected, those alone, whatever the
//! filter, in the order they were selected (#1183); its columns are those the table shows, in their order, that are exported ([`Column::not_exported`](super::Column::not_exported)).

use std::borrow::Cow;
use std::str::FromStr;

use bails::data::{DataProvider, Query, Sort};
use bails::{BoxFuture, Error, ErrorKind, Keyed, PageContext, Result};
use rust_xlsxwriter::{ExcelDateTime, Format, Workbook, Worksheet, XlsxError};
use serde_json::Value;

use crate::icon::Icon;
use crate::look::Part;

/// The rows read from the provider at a time.
const PAGE: u64 = 500;

/// The rows an export holds by default, at most.
const MOST_ROWS: u64 = 100_000;

/// The rows of a sheet of Excel, its header and footer among them.
const SHEET_ROWS: u64 = 1_048_576;

/// The lines of a caption above the header of a sheet, at most.
const CAPTION_LINES: usize = 100;

/// The characters the name of a sheet of Excel holds, in UTF-16.
const SHEET_NAME_UNITS: usize = 31;

/// The characters a cell of Excel holds.
const CELL_CHARS: usize = 32_767;

/// The largest whole number Excel keeps every digit of: fifteen nines.
const EXACT: u64 = 999_999_999_999_999;

/// The characters a spreadsheet may start a formula with, or trims before one.
const FORMULA_START: [char; 7] = ['=', '+', '-', '@', '\t', '\r', '\n'];

/// The widest an Excel column is made to fit its values, in pixels.
const WIDEST: u32 = 400;

/// An arrow down to a line: the icon of the CSV export.
const DOWNLOAD: Icon = Icon::svg(
    "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" width=\"18\" height=\"18\"><path \
     fill=\"currentColor\" d=\"M19 9h-4V3H9v6H5l7 7 7-7zM5 18v2h14v-2H5z\"></path></svg>",
);

/// A grid of cells: the icon of the Excel export.
const SHEET: Icon = Icon::svg(
    "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" width=\"18\" height=\"18\"><path \
     fill=\"currentColor\" d=\"M20 2H4c-1.1 0-2 .9-2 2v16c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V4c0-1.1-.9-2-2-2zM8 20H4v-4h4v4zm0-6H4v-4h4v4zm0-6H4V4h4v4zm6 12h-4v-4h4v4zm0-6h-4v-4h4v4zm0-6h-4V4h4v4zm6 12h-4v-4h4v4zm0-6h-4v-4h4v4zm0-6h-4V4h4v4z\"></path></svg>",
);

/// The format of a table's export.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExportFormat {
    /// Comma-separated values, in UTF-8.
    Csv,
    /// An Excel workbook, `.xlsx`.
    Xlsx,
}

impl ExportFormat {
    /// The table's action that downloads the file.
    pub(super) fn action(self) -> &'static str {
        match self {
            Self::Csv => "_antilia-export-csv",
            Self::Xlsx => "_antilia-export-xlsx",
        }
    }

    /// The table's resource that answers with the file.
    pub(super) fn resource(self) -> &'static str {
        match self {
            Self::Csv => "export-csv",
            Self::Xlsx => "export-xlsx",
        }
    }

    /// The part of the look of the action's link.
    pub(super) fn part(self) -> Part {
        match self {
            Self::Csv => Part::TABLE_EXPORT,
            Self::Xlsx => Part::TABLE_EXPORT_XLSX,
        }
    }

    /// The icon of the action's link.
    pub(super) fn icon(self) -> Icon {
        match self {
            Self::Csv => DOWNLOAD,
            Self::Xlsx => SHEET,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Csv => "antilia-table-export-csv",
            Self::Xlsx => "antilia-table-export-xlsx",
        }
    }

    fn file_name(self) -> &'static str {
        match self {
            Self::Csv => "export.csv",
            Self::Xlsx => "export.xlsx",
        }
    }

    fn content_type(self) -> &'static str {
        match self {
            Self::Csv => "text/csv; charset=utf-8",
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        }
    }
}

/// The value of a cell of an export: a column's for a row, or for the footer.
#[derive(Clone, Debug, PartialEq)]
pub enum ExportValue {
    /// Nothing.
    Empty,
    /// A text, never a formula.
    Text(String),
    /// A whole number.
    Integer(i64),
    /// A number.
    Number(f64),
    /// True or false.
    Bool(bool),
    /// A day.
    Date {
        /// The year.
        year: i32,
        /// The month, 1 to 12.
        month: u8,
        /// The day of the month, from 1.
        day: u8,
    },
    /// A day and a time of it.
    DateTime {
        /// The year.
        year: i32,
        /// The month, 1 to 12.
        month: u8,
        /// The day of the month, from 1.
        day: u8,
        /// The hour, 0 to 23.
        hour: u8,
        /// The minute.
        minute: u8,
        /// The second.
        second: u8,
    },
}

impl ExportValue {
    /// The value as a CSV file writes it: a date in ISO 8601, `1957-10-17`.
    pub fn text(&self) -> Cow<'_, str> {
        match self {
            Self::Empty => Cow::Borrowed(""),
            Self::Text(text) => Cow::Borrowed(text),
            Self::Integer(number) => Cow::Owned(number.to_string()),
            Self::Number(number) => Cow::Owned(number.to_string()),
            Self::Bool(value) => Cow::Borrowed(if *value { "true" } else { "false" }),
            Self::Date { year, month, day } => Cow::Owned(format!("{year:04}-{month:02}-{day:02}")),
            Self::DateTime {
                year,
                month,
                day,
                hour,
                minute,
                second,
            } => Cow::Owned(format!(
                "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}"
            )),
        }
    }
}

impl From<&Value> for ExportValue {
    fn from(value: &Value) -> Self {
        match value {
            Value::Null => Self::Empty,
            Value::Bool(value) => Self::Bool(*value),
            Value::Number(number) => match (number.as_i64(), number.as_f64()) {
                (Some(whole), _) => Self::Integer(whole),
                (None, Some(_)) if number.is_u64() => Self::Text(number.to_string()),
                (None, Some(number)) => Self::Number(number),
                (None, None) => Self::Text(number.to_string()),
            },
            Value::String(text) => Self::Text(text.clone()),
            Value::Array(values) => Self::Text(joined(values.iter().map(Self::from))),
            Value::Object(_) => Self::Text(value.to_string()),
        }
    }
}

impl From<String> for ExportValue {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&str> for ExportValue {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<i64> for ExportValue {
    fn from(number: i64) -> Self {
        Self::Integer(number)
    }
}

impl From<i32> for ExportValue {
    fn from(number: i32) -> Self {
        Self::Integer(number.into())
    }
}

impl From<u32> for ExportValue {
    fn from(number: u32) -> Self {
        Self::Integer(number.into())
    }
}

impl From<f64> for ExportValue {
    fn from(number: f64) -> Self {
        Self::Number(number)
    }
}

impl From<bool> for ExportValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl<T: Into<ExportValue>> From<Option<T>> for ExportValue {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Empty, Into::into)
    }
}

/// The texts of `values` that are not empty, separated by commas.
pub(super) fn joined(values: impl IntoIterator<Item = ExportValue>) -> String {
    let texts: Vec<String> = values
        .into_iter()
        .map(|value| value.text().into_owned())
        .filter(|text| !text.is_empty())
        .collect();
    texts.join(", ")
}

/// What an export reads from the table's filter and the page when its file is written.
type Written<F, T> = Box<dyn Fn(&F, &PageContext<'_>) -> Result<T> + Send + Sync>;

/// An export of a table's rows read from `P`, a [`DataProvider`] of the table's rows and filter, as a file of a
/// format: [`AntiliaTable::export`](super::AntiliaTable::export).
pub struct Export<P: DataProvider> {
    format: ExportFormat,
    provider: P,
    file_name: Option<Cow<'static, str>>,
    label: Option<Cow<'static, str>>,
    footer: bool,
    delimiter: char,
    escape: bool,
    most: u64,
    title: Option<Written<P::Filter, String>>,
    caption: Option<Written<P::Filter, Vec<String>>>,
}

impl<P: DataProvider> Export<P> {
    /// The rows of `provider` as CSV, `export.csv`: every field quoted, lines ending in CRLF.
    pub fn csv(provider: P) -> Self {
        Self::new(ExportFormat::Csv, provider)
    }

    /// The rows of `provider` as an Excel workbook, `export.xlsx`: a header in bold, frozen and filtering the rows.
    pub fn xlsx(provider: P) -> Self {
        Self::new(ExportFormat::Xlsx, provider)
    }

    fn new(format: ExportFormat, provider: P) -> Self {
        Self {
            format,
            provider,
            file_name: None,
            label: None,
            footer: false,
            delimiter: ',',
            escape: true,
            most: MOST_ROWS,
            title: None,
            caption: None,
        }
    }

    /// The same export, in a file named `name`.
    pub fn file_name(mut self, name: impl Into<Cow<'static, str>>) -> Self {
        self.file_name = Some(name.into());
        self
    }

    /// The same export, whose link's label is the page's text `key`.
    pub fn label(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.label = Some(key.into());
        self
    }

    /// The same export, ending with the table's footer when it holds every row the filter keeps, not those selected.
    pub fn with_footer(mut self) -> Self {
        self.footer = true;
        self
    }

    /// The same export, whose CSV fields are separated by `delimiter`, a comma by default.
    ///
    /// # Panics
    ///
    /// When `delimiter` is a quote or a line break, which a field holds.
    pub fn delimiter(mut self, delimiter: char) -> Self {
        assert!(
            !matches!(delimiter, '"' | '\r' | '\n'),
            "a quote or a line break cannot separate the fields of a CSV file"
        );
        self.delimiter = delimiter;
        self
    }

    /// The same export, whose CSV texts that start with what starts a formula, `=` or `-`, get an apostrophe before
    /// them unless they are numbers, `escape`, as by default; or are written as they are.
    pub fn escape_formulas(mut self, escape: bool) -> Self {
        self.escape = escape;
        self
    }

    /// The same export, of `rows` rows at most, at least one; when the rows are more, the footer is left out and the
    /// link's label says how many the file holds. Rows selected one by one are all exported.
    pub fn most(mut self, rows: u64) -> Self {
        self.most = rows.max(1);
        self
    }

    /// The same export, whose Excel sheet is named by `title`, from the table's filter, when the file is written: as
    /// Excel takes it, without `\ / ? * [ ] :` and cut to 31 characters; after the file by default. A CSV has none.
    pub fn title(
        mut self,
        title: impl Fn(&P::Filter, &PageContext<'_>) -> Result<String> + Send + Sync + 'static,
    ) -> Self {
        self.title = Some(Box::new(title));
        self
    }

    /// The same export, whose Excel sheet has the lines of `caption` above its header, made from the table's filter
    /// when the file is written: the first in bold, an empty row under them, a hundred at most. A CSV has none.
    pub fn caption(
        mut self,
        caption: impl Fn(&P::Filter, &PageContext<'_>) -> Result<Vec<String>> + Send + Sync + 'static,
    ) -> Self {
        self.caption = Some(Box::new(caption));
        self
    }
}

/// Reads the rows of an export from a provider.
trait ReadRows<R, F>: Send + Sync {
    /// The rows that `filter` keeps, in `sort`, up to `most`, a page at a time.
    fn read<'a>(
        &'a self,
        filter: &'a F,
        sort: Option<&'a Sort>,
        most: u64,
        cx: &'a PageContext<'a>,
    ) -> BoxFuture<'a, Result<Vec<R>>>;

    /// The rows with `keys`, in their order, whatever the filter; one that is gone is left out.
    fn read_keys<'a>(&'a self, keys: &'a [String], cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Vec<R>>>;
}

impl<P> ReadRows<P::Row, P::Filter> for P
where
    P: DataProvider<Row: Keyed<Key: FromStr>>,
{
    fn read<'a>(
        &'a self,
        filter: &'a P::Filter,
        sort: Option<&'a Sort>,
        most: u64,
        cx: &'a PageContext<'a>,
    ) -> BoxFuture<'a, Result<Vec<P::Row>>> {
        Box::pin(async move {
            let mut rows = Vec::new();
            loop {
                let first = u64::try_from(rows.len()).unwrap_or(u64::MAX);
                let length = PAGE.min(most.saturating_sub(first));
                if length == 0 {
                    break;
                }
                let page = self.rows(&Query::new(first, length, sort, filter), cx).await?;
                let read = u64::try_from(page.len()).unwrap_or(u64::MAX);
                rows.extend(page.into_iter().take(usize::try_from(length).unwrap_or(usize::MAX)));
                if read < length {
                    break;
                }
            }
            Ok(rows)
        })
    }

    fn read_keys<'a>(&'a self, keys: &'a [String], cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Vec<P::Row>>> {
        Box::pin(async move {
            let mut rows = Vec::with_capacity(keys.len());
            for text in keys {
                let key = text.parse().map_err(|_| {
                    Error::new(
                        ErrorKind::Internal,
                        format!("the key `{text}` of a selected row does not read back from its text"),
                    )
                })?;
                rows.extend(self.row(&key, cx).await?);
            }
            Ok(rows)
        })
    }
}

/// An [`Export`] the table keeps, its provider's type erased.
pub(super) struct Exporting<R, F> {
    pub(super) format: ExportFormat,
    file_name: Cow<'static, str>,
    label: Cow<'static, str>,
    footer: bool,
    delimiter: char,
    escape: bool,
    most: u64,
    title: Option<Written<F, String>>,
    caption: Option<Written<F, Vec<String>>>,
    reader: Box<dyn ReadRows<R, F>>,
}

impl<P> From<Export<P>> for Exporting<P::Row, P::Filter>
where
    P: DataProvider<Row: Keyed<Key: FromStr>> + 'static,
{
    fn from(export: Export<P>) -> Self {
        let format = export.format;
        Self {
            format,
            file_name: export.file_name.unwrap_or(Cow::Borrowed(format.file_name())),
            label: export.label.unwrap_or(Cow::Borrowed(format.label())),
            footer: export.footer,
            delimiter: export.delimiter,
            escape: export.escape,
            most: export.most,
            title: export.title,
            caption: export.caption,
            reader: Box::new(export.provider),
        }
    }
}

impl<R, F> Exporting<R, F> {
    /// The key of the text of its link's label.
    pub(super) fn label(&self) -> &str {
        &self.label
    }

    /// The name of its file.
    pub(super) fn file_name(&self) -> &str {
        &self.file_name
    }

    /// The type of its file's content.
    pub(super) fn content_type(&self) -> &'static str {
        self.format.content_type()
    }

    /// Whether it ends with the table's footer when it holds all the rows.
    pub(super) fn footer(&self) -> bool {
        self.footer
    }

    /// The rows it holds at most: within a sheet of Excel, with its caption, header and footer.
    pub(super) fn most(&self) -> u64 {
        match self.format {
            ExportFormat::Csv => self.most,
            ExportFormat::Xlsx => self.most.min(self.sheet_rows()),
        }
    }

    /// The rows a sheet of Excel holds under its caption and header and above its footer.
    fn sheet_rows(&self) -> u64 {
        let caption = if self.caption.is_some() {
            CAPTION_LINES as u64 + 1
        } else {
            0
        };
        SHEET_ROWS - 2 - caption
    }

    /// The name of its sheet for `filter`: its title, else its file's name without the extension.
    pub(super) fn sheet_name(&self, filter: &F, cx: &PageContext<'_>) -> Result<String> {
        Ok(match (&self.title, self.format) {
            (Some(title), ExportFormat::Xlsx) => sheet_name(&title(filter, cx)?),
            _ => sheet_name(file_stem(&self.file_name)),
        })
    }

    /// The lines above the header of its sheet for `filter`.
    pub(super) fn caption(&self, filter: &F, cx: &PageContext<'_>) -> Result<Vec<String>> {
        let mut lines = match (&self.caption, self.format) {
            (Some(caption), ExportFormat::Xlsx) => caption(filter, cx)?,
            _ => Vec::new(),
        };
        lines.truncate(CAPTION_LINES);
        Ok(lines)
    }

    /// Reads the rows that `filter` keeps, in `sort`, up to `most`.
    pub(super) fn rows<'a>(
        &'a self,
        filter: &'a F,
        sort: Option<&'a Sort>,
        cx: &'a PageContext<'a>,
    ) -> BoxFuture<'a, Result<Vec<R>>> {
        self.reader.read(filter, sort, self.most(), cx)
    }

    /// Reads the rows selected with `keys`, in their order, as many as the file can hold.
    pub(super) fn selected<'a>(&'a self, keys: &'a [String], cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Vec<R>>> {
        let held = match self.format {
            ExportFormat::Csv => keys.len(),
            ExportFormat::Xlsx => keys.len().min(usize::try_from(self.sheet_rows()).unwrap_or(usize::MAX)),
        };
        self.reader.read_keys(&keys[..held], cx)
    }

    /// The file of `sheet`.
    pub(super) fn file(&self, sheet: &Sheet) -> Result<Vec<u8>> {
        match self.format {
            ExportFormat::Csv => Ok(sheet.csv(self.delimiter, self.escape).into_bytes()),
            ExportFormat::Xlsx => sheet.xlsx(),
        }
    }
}

/// What an export holds: the name of its sheet and the lines above its header, in Excel, the headers of its columns and their Excel number formats, its rows and its footer.
#[derive(Debug, Default)]
pub(super) struct Sheet {
    pub(super) name: String,
    pub(super) caption: Vec<String>,
    pub(super) headers: Vec<String>,
    pub(super) formats: Vec<Option<String>>,
    pub(super) rows: Vec<Vec<ExportValue>>,
    pub(super) footer: Option<Vec<ExportValue>>,
}

impl Sheet {
    /// The sheet as CSV, each field quoted and separated by `delimiter`, the texts that start a formula escaped when
    /// `escape`.
    pub(super) fn csv(&self, delimiter: char, escape: bool) -> String {
        let mut out = String::new();
        let headers: Vec<ExportValue> = self
            .headers
            .iter()
            .map(|header| ExportValue::from(header.as_str()))
            .collect();
        for line in std::iter::once(&headers).chain(&self.rows).chain(&self.footer) {
            for (index, value) in line.iter().enumerate() {
                if index > 0 {
                    out.push(delimiter);
                }
                out.push('"');
                let text = value.text();
                if escape && matches!(value, ExportValue::Text(_)) && starts_formula(&text) {
                    out.push('\'');
                }
                out.push_str(&text.replace('"', "\"\""));
                out.push('"');
            }
            out.push_str("\r\n");
        }
        out
    }

    /// The sheet as an Excel workbook of one sheet.
    pub(super) fn xlsx(&self) -> Result<Vec<u8>> {
        self.workbook()
            .map_err(|error| Error::new(ErrorKind::Internal, format!("the workbook cannot be written: {error}")))
    }

    fn workbook(&self) -> std::result::Result<Vec<u8>, XlsxError> {
        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();
        sheet.set_name(&self.name)?;
        let top = match u32::try_from(self.caption.len()).unwrap_or(u32::MAX) {
            0 => 0,
            lines => lines.saturating_add(1),
        };
        let bold = Format::new().set_bold();
        let columns = u16::try_from(self.headers.len()).unwrap_or(u16::MAX);
        if columns > 0 {
            let formats: Vec<(Formats, Formats)> = (0..self.headers.len())
                .map(|column| {
                    let code = self.formats.get(column).and_then(Option::as_deref);
                    (Formats::of(code, false), Formats::of(code, true))
                })
                .collect();
            for (column, header) in (0..columns).zip(&self.headers) {
                write_text(sheet, top, column, header, Some(&bold))?;
            }
            let mut row = top;
            for values in &self.rows {
                row = row.saturating_add(1);
                for ((column, value), (plain, _)) in (0..columns).zip(values).zip(&formats) {
                    write(sheet, row, column, value, plain)?;
                }
            }
            sheet.set_freeze_panes(top.saturating_add(1), 0)?;
            sheet.autofilter(top, 0, row, columns - 1)?;
            if let Some(footer) = &self.footer {
                for ((column, value), (_, bold)) in (0..columns).zip(footer).zip(&formats) {
                    write(sheet, row.saturating_add(1), column, value, bold)?;
                }
            }
            sheet.set_autofit_max_width(WIDEST);
            sheet.autofit();
        }
        // After the columns are fitted, so that the lines run over them instead of widening the first.
        for (row, line) in (0..top).zip(&self.caption) {
            if !line.is_empty() {
                write_text(sheet, row, 0, line, (row == 0).then_some(&bold))?;
            }
        }
        workbook.save_to_buffer()
    }
}

/// The formats of a column's cells: of its values, its dates and its dates with times.
struct Formats {
    value: Option<Format>,
    date: Format,
    date_time: Format,
}

impl Formats {
    /// The formats of a column whose number format is `code`, Excel's own without it; in bold when `bold`.
    fn of(code: Option<&str>, bold: bool) -> Self {
        let base = if bold { Format::new().set_bold() } else { Format::new() };
        match code {
            Some(code) => {
                let format = base.set_num_format(code);
                Self {
                    value: Some(format.clone()),
                    date: format.clone(),
                    date_time: format,
                }
            }
            None => Self {
                value: bold.then(|| base.clone()),
                date: base.clone().set_num_format_index(14),
                date_time: base.set_num_format_index(22),
            },
        }
    }
}

/// Writes `value` into the cell at `row` and `column`, typed as it is.
fn write(
    sheet: &mut Worksheet,
    row: u32,
    column: u16,
    value: &ExportValue,
    formats: &Formats,
) -> std::result::Result<(), XlsxError> {
    let format = formats.value.as_ref();
    match value {
        ExportValue::Empty => {
            if let Some(format) = format {
                sheet.write_blank(row, column, format)?;
            }
        }
        ExportValue::Text(text) => write_text(sheet, row, column, text, format)?,
        ExportValue::Integer(number) if number.unsigned_abs() <= EXACT => {
            #[expect(clippy::cast_precision_loss, reason = "fifteen digits at most, which a f64 keeps")]
            let number = *number as f64;
            write_number(sheet, row, column, number, format)?;
        }
        ExportValue::Number(number) if number.is_finite() => write_number(sheet, row, column, *number, format)?,
        ExportValue::Integer(_) | ExportValue::Number(_) => write_text(sheet, row, column, &value.text(), format)?,
        ExportValue::Bool(value) => {
            match format {
                Some(format) => sheet.write_boolean_with_format(row, column, *value, format)?,
                None => sheet.write_boolean(row, column, *value)?,
            };
        }
        ExportValue::Date { year, month, day } => match excel_date(*year, *month, *day) {
            Some(date) => {
                sheet.write_datetime_with_format(row, column, &date, &formats.date)?;
            }
            None => write_text(sheet, row, column, &value.text(), format)?,
        },
        ExportValue::DateTime {
            year,
            month,
            day,
            hour,
            minute,
            second,
        } => match excel_date(*year, *month, *day)
            .filter(|_| *hour < 24)
            .and_then(|date| date.and_hms(u16::from(*hour), *minute, *second).ok())
        {
            Some(time) => {
                sheet.write_datetime_with_format(row, column, &time, &formats.date_time)?;
            }
            None => write_text(sheet, row, column, &value.text(), format)?,
        },
    }
    Ok(())
}

fn write_number(
    sheet: &mut Worksheet,
    row: u32,
    column: u16,
    number: f64,
    format: Option<&Format>,
) -> std::result::Result<(), XlsxError> {
    match format {
        Some(format) => sheet.write_number_with_format(row, column, number, format)?,
        None => sheet.write_number(row, column, number)?,
    };
    Ok(())
}

/// Writes `text` as a string, never a formula, cut to what a cell holds.
fn write_text(
    sheet: &mut Worksheet,
    row: u32,
    column: u16,
    text: &str,
    format: Option<&Format>,
) -> std::result::Result<(), XlsxError> {
    let text: Cow<'_, str> = match text.char_indices().nth(CELL_CHARS) {
        Some((end, _)) => Cow::Borrowed(&text[..end]),
        None => Cow::Borrowed(text),
    };
    match format {
        Some(format) => sheet.write_string_with_format(row, column, text, format)?,
        None => sheet.write_string(row, column, text)?,
    };
    Ok(())
}

/// The day as Excel holds it; `None` for one it cannot, before 1900 or after 9999, or no day at all.
fn excel_date(year: i32, month: u8, day: u8) -> Option<ExcelDateTime> {
    let year = u16::try_from(year).ok().filter(|year| (1900..=9999).contains(year))?;
    ExcelDateTime::from_ymd(year, month, day).ok()
}

/// `file_name` without its extension.
fn file_stem(file_name: &str) -> &str {
    file_name.rsplit_once('.').map_or(file_name, |(stem, _)| stem)
}

/// `title` as Excel takes the name of a sheet.
fn sheet_name(title: &str) -> String {
    let trimmed = |c: char| c.is_whitespace() || c == '\'';
    let spaced: String = title
        .chars()
        .map(|c| {
            let refused = matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\') || c.is_control();
            if refused { ' ' } else { c }
        })
        .collect();
    let mut units = 0;
    let name: String = spaced
        .trim_matches(trimmed)
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= SHEET_NAME_UNITS
        })
        .collect();
    let name = name.trim_end_matches(trimmed);
    if name.is_empty() || name.eq_ignore_ascii_case("history") {
        "Sheet1".to_owned()
    } else {
        name.to_owned()
    }
}

/// Whether a spreadsheet would read `text` as a formula: it starts with what starts one, and is no number.
pub(super) fn starts_formula(text: &str) -> bool {
    text.starts_with(FORMULA_START) && !is_number(text)
}

/// Whether `text` is a number: a sign, digits in groups, maybe a fraction, an exponent and a percent sign.
fn is_number(text: &str) -> bool {
    let digits = text.strip_suffix('%').unwrap_or(text);
    let unsigned = digits.strip_prefix(['+', '-']).unwrap_or(digits);
    unsigned.starts_with(|c: char| c.is_ascii_digit() || c == '.')
        && unsigned
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b',' | b'e' | b'E' | b'+' | b'-'))
        && digits.replace(',', "").parse::<f64>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn json_values_keep_their_types() {
        assert_eq!(ExportValue::from(&json!(null)), ExportValue::Empty);
        assert_eq!(ExportValue::from(&json!(12)), ExportValue::Integer(12));
        assert_eq!(ExportValue::from(&json!(-2.5)), ExportValue::Number(-2.5));
        assert_eq!(
            ExportValue::from(&json!(u64::MAX)),
            ExportValue::Text("18446744073709551615".to_owned())
        );
        assert_eq!(ExportValue::from(&json!(true)), ExportValue::Bool(true));
        assert_eq!(ExportValue::from(&json!("a")), ExportValue::Text("a".to_owned()));
        assert_eq!(
            ExportValue::from(&json!(["a", null, 3])),
            ExportValue::Text("a, 3".to_owned())
        );
    }

    #[test]
    fn dates_are_written_in_iso_8601() {
        let date = ExportValue::Date {
            year: 1957,
            month: 10,
            day: 17,
        };
        assert_eq!(date.text(), "1957-10-17");
        let time = ExportValue::DateTime {
            year: 2026,
            month: 1,
            day: 2,
            hour: 8,
            minute: 5,
            second: 0,
        };
        assert_eq!(time.text(), "2026-01-02T08:05:00");
    }

    #[test]
    fn texts_that_start_formulas_are_told_from_numbers() {
        for formula in ["=SUM(A1)", "+49 30 1234", "-cmd", "@x", "\t=1", "\n1"] {
            assert!(starts_formula(formula), "{formula:?}");
        }
        for text in ["-12.5", "+3", "-1,234.5", "-7%", "-1e5", "name", ""] {
            assert!(!starts_formula(text), "{text:?}");
        }
        assert!(starts_formula("-inf"));
        assert!(starts_formula("-"));
    }

    #[test]
    fn a_csv_quotes_every_field_and_escapes_formulas() {
        let sheet = Sheet {
            headers: vec!["Name".to_owned(), "Total".to_owned()],
            formats: vec![None, None],
            rows: vec![
                vec![ExportValue::from("Ann \"A\""), ExportValue::Integer(-3)],
                vec![ExportValue::from("=1+1"), ExportValue::from("-2.5")],
            ],
            footer: Some(vec![ExportValue::from("2 rows"), ExportValue::Empty]),
            ..Sheet::default()
        };
        assert_eq!(
            sheet.csv(',', true),
            "\"Name\",\"Total\"\r\n\"Ann \"\"A\"\"\",\"-3\"\r\n\"'=1+1\",\"-2.5\"\r\n\"2 rows\",\"\"\r\n"
        );
        assert_eq!(sheet.csv(';', false).lines().nth(2), Some("\"=1+1\";\"-2.5\""));
    }

    #[test]
    fn sheets_are_named_as_excel_takes_them() {
        assert_eq!(sheet_name(file_stem("users.xlsx")), "users");
        assert_eq!(sheet_name(file_stem(".xlsx")), "Sheet1");
        assert_eq!(sheet_name(file_stem("History.xlsx")), "Sheet1");
        assert_eq!(sheet_name("Sales 1.5"), "Sales 1.5");
        assert_eq!(sheet_name("a/b:c*d?"), "a b c d");
        assert_eq!(sheet_name("' 'x''"), "x");
        assert_eq!(sheet_name(&"n".repeat(40)).len(), 31);
        assert_eq!(sheet_name(&"\u{1f600}".repeat(40)).chars().count(), 15);
        assert_eq!(sheet_name(&format!("{} 'x", "n".repeat(29))), "n".repeat(29));
    }
}
