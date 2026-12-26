//! Writes the Cargo project of a [`Plan`]: a module per schema holding its enums, and per table a module with its
//! record, the record's `FromRow` and `TableRecord`, its table's `SqlCrud`, and a page with the CRUD panel of
//! antilia-widgets over it, its template and its texts. The pages are in crates by schema, which need a crate of what
//! they share, the records among it, and not each other (#1512); or all of it is in one crate.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;
use std::{fs, io};

use serde::{Deserialize, Serialize};

use crate::model::{Column, Database, Engine, Relation};
use crate::plan::{EnumPlan, FieldPlan, Note, Plan, RelationPlan, SchemaPlan};
use crate::types::{Mapping, RustType, Shown};

mod crates;
mod engine;
mod limits;
mod mcp;
pub(crate) mod secrets;

/// The languages of the application's own texts.
const LANGUAGES: [&str; 4] = ["en", "de", "es", "fr"];

/// The field of a record of a view or of a table without a key that holds its place in the list, which keys it.
const PLACE: &str = "bails_place";

/// How many rows a list shows at a time.
const PER_PAGE: u64 = 20;

/// Where the generated project takes Bails from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    /// A checkout of Bails' repository, at this path, absolute or relative to the generated project.
    Path(String),
    /// Bails' repository by git, at a revision or its default branch.
    Git {
        /// The repository's URL.
        url: String,
        /// The revision, if not the default branch's last.
        rev: Option<String>,
    },
    /// The version of this generator, on crates.io: an update moves the project to its own.
    Release,
}

/// Bails' repository.
pub(crate) const REPOSITORY: &str = "https://github.com/reiern70/bails";

impl Default for Source {
    /// [`Release`](Self::Release) for a generator that came from crates.io itself, else Bails' repository, at its
    /// default branch.
    fn default() -> Self {
        if cfg!(released) {
            Self::Release
        } else {
            Self::Git {
                url: REPOSITORY.to_owned(),
                rev: None,
            }
        }
    }
}

/// What the writer needs besides the plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WriteOptions {
    /// The generated package's name.
    pub name: String,
    /// Where it takes Bails from.
    pub bails: Source,
    /// The style its pages have until a user chooses one, of [`THEMES`].
    #[serde(default = "default_theme")]
    pub theme: String,
    /// Whether the application has an MCP server.
    #[serde(default)]
    pub mcp: bool,
    /// Whether users save views of the lists, which the application keeps in a table it creates (#1766).
    #[serde(default = "default_views")]
    pub views: bool,
    /// The crate of the pages of each table, by the names of the crate's folder and of the table, `schema.table`;
    /// [`place`](Self::place) names those of tables without one. None for a project of one crate, as they were before
    /// (#1512).
    #[serde(default)]
    pub crates: Option<BTreeMap<String, String>>,
    /// The columns whose values the pages show though they look like secrets by their names, each as
    /// `schema.table.column`.
    #[serde(default)]
    pub shown: Vec<String>,
}

/// The themes of Bails Widgets, by their names: the styles of a project. The first, which is light or dark as the
/// browser prefers, is the default.
pub const THEMES: [&str; 13] = [
    "browser",
    "default",
    "blue",
    "red",
    "grey",
    "green",
    "navy",
    "light-blue",
    "magenta",
    "rose",
    "dark",
    "bootstrap",
    "bootstrap-dark",
];

fn default_theme() -> String {
    THEMES[0].to_owned()
}

fn default_views() -> bool {
    true
}

impl Default for WriteOptions {
    fn default() -> Self {
        Self {
            name: "admin".to_owned(),
            bails: Source::default(),
            theme: default_theme(),
            mcp: false,
            views: default_views(),
            crates: Some(BTreeMap::new()),
            shown: Vec::new(),
        }
    }
}

/// The generated project: its files by their paths, relative to its directory, with `/` between folders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    /// The files and their contents.
    pub files: BTreeMap<String, String>,
    /// The plan's notes, and what the writer left out and why.
    pub notes: Vec<Note>,
}

impl Project {
    /// Writes the files into `dir`, making the folders they need.
    ///
    /// # Errors
    ///
    /// When a file is already there, as `AlreadyExists`, before writing any; or when a file cannot be written.
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        if let Some(there) = self.files.keys().find(|path| dir.join(path).exists()) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{} is already there", dir.join(there).display()),
            ));
        }
        for (path, content) in &self.files {
            let path = dir.join(path);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(path, content)?;
        }
        Ok(())
    }
}

/// The words PostgreSQL reserves, which the generated code quotes.
const RESERVED: &[&str] = &[
    "all",
    "analyse",
    "analyze",
    "and",
    "any",
    "array",
    "as",
    "asc",
    "asymmetric",
    "authorization",
    "binary",
    "both",
    "case",
    "cast",
    "check",
    "collate",
    "collation",
    "column",
    "concurrently",
    "constraint",
    "create",
    "cross",
    "current_catalog",
    "current_date",
    "current_role",
    "current_schema",
    "current_time",
    "current_timestamp",
    "current_user",
    "default",
    "deferrable",
    "desc",
    "distinct",
    "do",
    "else",
    "end",
    "except",
    "false",
    "fetch",
    "for",
    "foreign",
    "freeze",
    "from",
    "full",
    "grant",
    "group",
    "having",
    "ilike",
    "in",
    "initially",
    "inner",
    "intersect",
    "into",
    "is",
    "isnull",
    "join",
    "lateral",
    "leading",
    "left",
    "like",
    "limit",
    "localtime",
    "localtimestamp",
    "natural",
    "not",
    "notnull",
    "null",
    "offset",
    "on",
    "only",
    "or",
    "order",
    "outer",
    "overlaps",
    "placing",
    "primary",
    "references",
    "returning",
    "right",
    "select",
    "session_user",
    "similar",
    "some",
    "symmetric",
    "system_user",
    "table",
    "tablesample",
    "then",
    "to",
    "trailing",
    "true",
    "union",
    "unique",
    "user",
    "using",
    "variadic",
    "verbose",
    "when",
    "where",
    "window",
    "with",
];

/// `text` as a Rust string literal.
fn lit(text: &str) -> String {
    format!("{text:?}")
}

/// `name` as a caption: its underscores spaces, its first letter upper case.
fn caption(name: &str) -> String {
    let spaced = name.replace('_', " ");
    let spaced = spaced.trim();
    let mut chars = spaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => name.to_owned(),
    }
}

/// How a field is edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edit {
    /// A text field.
    Text,
    /// A text field of a number, with the input mode `numeric` or `decimal`.
    Number(&'static str),
    /// A text field of an amount, as the request's locale writes it.
    Amount,
    /// A date picker.
    Date,
    /// A check box, of a column that is never null.
    Check,
    /// A drop-down of yes, no and none.
    YesNo,
    /// A drop-down of the enum's values.
    Choice,
    /// A zoned date picker of a moment.
    Moment,
    /// A text area of a JSON document.
    Json,
}

/// A field of a table's record.
struct Field<'a> {
    engine: Engine,
    ident: &'a str,
    /// Its place among the fields.
    place: usize,
    column: &'a Column,
    mapping: &'a Mapping,
    /// The Rust type, an enum by its path.
    rust: String,
    /// The variant of its enum that stands for the value the database stores for none of the enum's own.
    unlisted: Option<String>,
    edit: Edit,
    /// The row of another table's page it holds the key of, if it is a foreign key to one.
    refers: Option<Refers>,
    /// The validators of its value in the form, as Rust.
    validators: Vec<String>,
    /// Whether it is a secret: the form writes it, and nothing reads it.
    secret: bool,
}

/// A foreign key of one column to the key of a table with a page and a column that labels its rows: the record holds
/// a reference, labelled as that row, which the form chooses with a lookup over that table's records.
#[derive(Debug, Clone)]
struct Refers {
    /// The module of the table pointed to, as `crate::public::film`.
    module: String,
    /// The name of that table in SQL.
    table: String,
    /// The column of its key, in SQL.
    key: String,
    /// Its column that labels a row, in SQL.
    label: String,
    /// The name the records read the label as.
    read_as: String,
    /// The type of the ids of that table's records.
    id: String,
    /// Whether that id is the key's own type, not a `SingleKey` of it.
    keyed: bool,
    /// Whether that table holds too many rows to list as a facet's values: they are chosen in a picker.
    large: bool,
}

impl Field<'_> {
    /// The column in SQL.
    fn sql(&self) -> String {
        self.engine.ident(&self.column.name)
    }

    /// Whether it is only shown: its type has no field.
    fn only_shown(&self) -> bool {
        self.mapping.shown.is_some()
    }

    /// Whether it is a secret a new row must have a value of. One left empty has its column's default, and in a row
    /// that is there, what it had.
    fn required_secret(&self) -> bool {
        self.secret && self.column.not_null && self.column.default.is_none()
    }

    /// The name the records read it as when it is only shown.
    fn shown_as(&self) -> String {
        format!("bails_shown_{}", self.place)
    }

    /// The text of it, only shown, of the reference `record`, in a form.
    fn shown_text(&self, shared: &str) -> String {
        if self.mapping.shown == Some(Shown::Size) {
            format!("{shared}::shown::size(record.{})", self.ident)
        } else {
            format!("record.{}.clone().unwrap_or_default()", self.ident)
        }
    }

    /// The expression that reads it from a row: a reference with the label of the row it refers to.
    fn read(&self) -> String {
        if self.secret {
            return "None".to_owned();
        }
        if let Some(shown) = self.mapping.shown {
            let name = lit(&self.shown_as());
            let read = match self.engine {
                Engine::Postgres => format!("row.try_get({name})?"),
                Engine::MySql => format!("row.try_get_unchecked({name})?"),
                Engine::Sqlite => format!("odd.read(row, {name})?"),
            };
            return match shown {
                Shown::Size => read,
                _ => format!("bails_sqlx::records::cut({read})"),
            };
        }
        if self.engine == Engine::Sqlite {
            return self.read_stored();
        }
        // The driver of MySQL takes a text or an enum of the character set `binary` for bytes.
        let texts = self.engine == Engine::MySql;
        let get = |unchecked: bool| if unchecked { "try_get_unchecked" } else { "try_get" };
        let text = texts && matches!(self.mapping.rust, RustType::Text | RustType::Enum(..));
        let own = get(text || self.mapping.cast.is_some());
        let column = lit(&self.column.name);
        match &self.refers {
            Some(refers) => format!(
                "crate::reference(row.{own}({column})?, row.{}({})?)",
                get(texts),
                lit(&refers.read_as)
            ),
            None => format!("row.{own}({column})?"),
        }
    }

    /// The expression that reads it from a row of SQLite, whose columns hold values of any type.
    fn read_stored(&self) -> String {
        let read = if self.mapping.rust == RustType::Json {
            "parsed"
        } else {
            "read"
        };
        let own = match self.counted() {
            Some(counted) => format!("odd.counted(row, {}, {counted})?", lit(&self.column.name)),
            None => format!("odd.{read}(row, {})?", lit(&self.column.name)),
        };
        match &self.refers {
            Some(refers) => format!("crate::reference({own}, odd.read(row, {})?)", lit(&refers.read_as)),
            None if self.edit == Edit::Check => format!("{own}.unwrap_or_default()"),
            None => own,
        }
    }

    /// What the numbers of its column count, as the generated code names it, if it is read as a date or a moment.
    fn counted(&self) -> Option<String> {
        let counted = self.column.counted.filter(|_| self.refers.is_none())?;
        Some(format!("bails_sqlx::Counted::{}", counted.names().0))
    }

    /// Whether, as a key, it is the text a column of SQLite holds: a date or a time has more forms than one there.
    fn keyed_as_held(&self) -> bool {
        self.engine == Engine::Sqlite
            && matches!(
                self.mapping.rust,
                RustType::Date | RustType::Time | RustType::Timestamp | RustType::TimestampTz
            )
    }

    /// The type of its values in a key.
    fn key_type(&self) -> &str {
        if self.keyed_as_held() { "String" } else { &self.rust }
    }

    /// Its value in a key, an `Option`; `odd` is the record's field of its odd values.
    fn key_value(&self, odd: &str) -> String {
        let (ident, column) = (self.ident, lit(&self.column.name));
        if !self.keyed_as_held() {
            let clone = if self.copied() { "" } else { ".clone()" };
            return format!("self.{ident}{clone}");
        }
        match self.counted() {
            Some(counted) => format!("self.{odd}.counted_key({column}, self.{ident}.as_ref(), {counted})"),
            None => format!("self.{odd}.key({column}, self.{ident}.as_ref())"),
        }
    }

    /// The text its cells show, of the reference `record`, where they do not show it as it is; `odd` is the record's
    /// field of the odd values of a row of SQLite.
    fn cell(&self, odd: Option<&str>, shared: &str) -> Option<String> {
        if self.only_shown() {
            return (self.mapping.shown == Some(Shown::Size)).then(|| self.shown_text(shared));
        }
        let shown = self
            .localized()
            .then(|| format!("{shared}::shown::Shown::shown(&record.{})", self.ident));
        let Some(odd) = odd.filter(|_| !self.column.generated_key) else {
            return shown;
        };
        let text = shown.unwrap_or_else(|| {
            format!(
                "record.{}.as_ref().map(ToString::to_string).unwrap_or_default()",
                self.ident
            )
        });
        Some(format!("record.{odd}.shown({}, || {text})", lit(&self.column.name)))
    }

    /// Its value in an export of the reference `record`, where that is not its JSON's; `odd` is the record's field of
    /// the odd values of a row of SQLite.
    fn exported(&self, odd: Option<&str>, shared: &str) -> Option<String> {
        if self.only_shown() {
            return None;
        }
        let ident = self.ident;
        let typed = if self.refers.is_some() {
            Some(format!("record.{ident}.as_ref().map(|{ident}| {ident}.label.clone())"))
        } else {
            matches!(
                self.mapping.rust,
                RustType::F32 | RustType::Decimal | RustType::Date | RustType::Timestamp | RustType::TimestampTz
            )
            .then(|| format!("{shared}::shown::Exported::exported(&record.{ident})"))
        };
        let Some(odd) = odd.filter(|_| !self.column.generated_key) else {
            return typed;
        };
        let value = typed.unwrap_or_else(|| match self.mapping.rust {
            RustType::I64 | RustType::F64 | RustType::Bool => format!("record.{ident}"),
            _ => format!("record.{ident}.as_ref().map(ToString::to_string)"),
        });
        Some(format!(
            "{shared}::shown::held(record.{odd}.shown({}, String::new), {value})",
            lit(&self.column.name)
        ))
    }

    /// Its value, to compare with the one a row of SQLite held.
    fn compared(&self) -> String {
        if self.refers.is_some() {
            format!("self.{0}.as_ref().map(|{0}| &{0}.id)", self.ident)
        } else if self.edit == Edit::Check {
            format!("self.{}.then_some(&true)", self.ident)
        } else {
            format!("self.{}.as_ref()", self.ident)
        }
    }

    /// The type of the record's field.
    fn field_type(&self) -> String {
        if self.refers.is_some() {
            format!("Option<bails::data::Reference<{}>>", self.rust)
        } else if self.edit == Edit::Check {
            self.rust.clone()
        } else {
            format!("Option<{}>", self.rust)
        }
    }

    /// Whether its type is a key of `bails-sqlx` of its own, rather than in a `SingleKey`.
    fn keyed(&self) -> bool {
        self.mapping.rust.is_whole()
            || matches!(
                self.mapping.rust,
                RustType::Text
                    | RustType::Uuid
                    | RustType::Date
                    | RustType::Time
                    | RustType::TimeSpan
                    | RustType::Timestamp
                    | RustType::TimestampTz
            )
    }

    /// Whether the value is copied rather than cloned.
    fn copied(&self) -> bool {
        !matches!(self.mapping.rust, RustType::Text | RustType::Json) && self.rust != "String"
    }

    /// Whether the form must have a value: the column is never null, and is not the key the database gives. A default
    /// of the column does not help, since an insert writes every column.
    fn required(&self) -> bool {
        self.column.not_null && !self.column.generated_key && self.edit != Edit::Check
    }

    /// Whether its column may hold a zero date, which MySQL and MariaDB have and the record reads as none (#1544).
    fn may_be_zero(&self) -> bool {
        self.engine == Engine::MySql
            && self.refers.is_none()
            && matches!(
                self.mapping.rust,
                RustType::Date | RustType::Timestamp | RustType::TimestampTz
            )
    }

    /// Whether a field of Bails edits it, which antilia-widgets draws.
    fn drawn_as_field(&self) -> bool {
        self.refers.is_none()
            && matches!(
                self.edit,
                Edit::Text | Edit::Number(_) | Edit::Amount | Edit::Json | Edit::Check
            )
    }

    /// The kind `bails-sqlx` filters it as, if it does.
    fn filtered(&self) -> Option<(&'static str, &'static str)> {
        if self.only_shown() || self.secret {
            return None;
        }
        if self.refers.is_some() {
            return Some(("Reference", "refers"));
        }
        Some(match self.mapping.rust {
            RustType::Text => ("Text", "text"),
            RustType::F32 | RustType::F64 | RustType::Decimal => ("Number", "range"),
            ref whole if whole.is_whole() => ("Number", "range"),
            RustType::Date | RustType::Timestamp | RustType::TimestampTz => ("Date", "dates"),
            RustType::Bool => ("YesNo", "yes_no"),
            RustType::Enum(..) => ("Values", "values"),
            _ => return None,
        })
    }

    /// The kind of facet it is chosen by, if it has few values: a reference, an enum, yes or no, or a text of few
    /// values. A key has a value of its own in each row.
    fn facet(&self) -> Option<&'static str> {
        if self.only_shown() || self.secret {
            return None;
        }
        let few = self.refers.is_some()
            || matches!(self.mapping.rust, RustType::Enum(..))
            || (self.mapping.rust == RustType::Text && self.column.few_values);
        if few {
            Some("values")
        } else {
            (self.mapping.rust == RustType::Bool).then_some("yes_no")
        }
    }

    /// Whether it is an amount a group of rows sums and averages: a number that measures its row, neither a key nor a
    /// reference, whose name does not look like a secret's, nor like that of a number that names or dates.
    fn summed(&self) -> bool {
        const NAMES: [&str; 9] = ["id", "key", "code", "number", "no", "year", "order", "rank", "position"];
        let named = || {
            let words = crate::names::words(&self.column.name);
            words
                .last()
                .is_some_and(|word| NAMES.contains(&word.to_ascii_lowercase().as_str()))
        };
        self.filtered() == Some(("Number", "range")) && !mcp::secret(&self.column.name) && !named()
    }

    /// Whether the table is sorted by it.
    fn sorted(&self) -> bool {
        self.mapping.rust != RustType::Json && !self.only_shown() && !self.secret
    }

    /// Whether its cells show it as the request's locale writes it, rather than as it is.
    fn localized(&self) -> bool {
        self.refers.is_none()
            && matches!(
                self.mapping.rust,
                RustType::I64
                    | RustType::U64
                    | RustType::F32
                    | RustType::F64
                    | RustType::Decimal
                    | RustType::Bool
                    | RustType::Date
                    | RustType::Timestamp
                    | RustType::TimestampTz
            )
    }

    /// The class of its cells.
    fn class(&self) -> Option<&'static str> {
        if self.refers.is_some() {
            return None;
        }
        match self.edit {
            Edit::Number(_) | Edit::Amount => Some("number"),
            Edit::Date => Some("date"),
            Edit::Moment => Some("moment"),
            Edit::Json => Some("json"),
            Edit::Text if self.mapping.rust == RustType::Text => Some("text"),
            _ => None,
        }
    }
}

/// A table the writer writes a page of.
struct Page<'a> {
    engine: Engine,
    schema: &'a SchemaPlan,
    plan: &'a RelationPlan,
    relation: &'a Relation,
    fields: Vec<Field<'a>>,
    /// The fields of the key, in its order.
    key: Vec<usize>,
    /// Whether the database gives the key: one column, serial or identity.
    generated_key: bool,
    /// The crate of the records, as the page's module names it: its own, `crate`, in a project of one crate.
    shared: &'a str,
    /// Whether its table is named after its schema: a table of an earlier schema of the search path has its name.
    qualified: bool,
    /// Whether its rows are only listed: a view's, or a table's without a key.
    read_only: bool,
    /// The field that labels a row, as a reference to it shows it: a text, not of the key.
    label: Option<usize>,
    /// The references of other tables' rows to its rows, each a row's action that lists those rows.
    details: Vec<Detail>,
    /// The panels that pick the rows of large tables its references are narrowed to.
    pickers: Vec<Picker>,
    /// The column without a field that a new row must have a value of, if there is one: no row is created then.
    unwritable: Option<&'a str>,
    /// Whether users save views of its lists.
    views: bool,
}

/// A panel of a page that picks the rows of a large table another field's facet is narrowed to (#897), in the place
/// of the page's pickers its number says: what the page's files hold of it.
struct Picker {
    /// The field whose facet it picks for.
    field: String,
    /// The `bails:id` of its panel, also the name of its state and its rows.
    id: String,
    /// The module of the table it picks from.
    module: String,
    /// The record of that table.
    record: String,
    /// The route of that table's page, whose right to read the panel needs.
    route: String,
    /// The lines of the panel in the page's view.
    panel: String,
    /// The columns in the page's HTML.
    html: String,
    /// The texts of its columns.
    ftl: String,
}

/// The references of another table's rows to the rows of a page: a row's action of the page that opens the page of
/// those that refer to a row, a detail of it.
#[derive(Debug, Clone)]
struct Detail {
    /// The module of that table, as `crate::sales::rental`.
    module: String,
    /// The field of its record that refers to the row, which names the module of its page of a row's details.
    field: String,
    /// The name of the row's action, the key of its text.
    action: String,
    /// The action's text.
    caption: String,
}

impl Page<'_> {
    fn key_fields(&self) -> impl Iterator<Item = &Field<'_>> {
        self.key.iter().map(|&k| &self.fields[k])
    }

    /// The fields a list has a column of: all but the secrets.
    fn listed(&self) -> impl Iterator<Item = &Field<'_>> {
        self.fields.iter().filter(|f| !f.secret)
    }

    /// The fields the records write: those the form edits, without the key the database gives; none of rows only
    /// listed.
    fn written(&self) -> impl Iterator<Item = &Field<'_>> {
        self.fields.iter().enumerate().filter_map(|(n, f)| {
            let key = self.key.contains(&n);
            (!self.read_only && !f.column.computed && !f.only_shown() && !key).then_some(f)
        })
    }

    /// The fields the form shows: those written, and the key the user writes, which the panel takes only for a new
    /// row.
    fn edited(&self) -> impl Iterator<Item = &Field<'_>> {
        let typed = self.typed_key();
        self.fields.iter().enumerate().filter_map(move |(n, f)| {
            let written = !self.read_only && !f.column.computed && !f.only_shown();
            (written && (!self.key.contains(&n) || typed)).then_some(f)
        })
    }

    /// The fields the form has, in the columns' order: those it edits, and those only shown.
    fn in_form(&self) -> impl Iterator<Item = &Field<'_>> {
        let edited: HashSet<&str> = self.edited().map(|f| f.ident).collect();
        let shown = !self.read_only;
        self.fields
            .iter()
            .filter(move |f| edited.contains(f.ident) || (shown && f.only_shown()))
    }

    /// The columns the records write that may hold a zero date.
    fn zero_dates(&self) -> impl Iterator<Item = &Field<'_>> {
        self.written().filter(|f| f.may_be_zero())
    }

    /// The name of the record's field of its zero dates, or of the odd values of a row of SQLite, no other field's.
    fn zero_ident(&self) -> String {
        let name = if self.engine == Engine::Sqlite {
            "odd_values"
        } else {
            "zero_dates"
        };
        let mut name = name.to_owned();
        while self.fields.iter().any(|f| f.ident == name) {
            name.push_str("_held");
        }
        name
    }

    /// Whether its records keep the odd values of a row of SQLite: a write leaves them, and the cells show them.
    fn keeps_odd(&self) -> bool {
        self.engine == Engine::Sqlite
    }

    /// What its record that is written uses of `sqlx`: a row of SQLite is read by its odd values.
    fn row_uses(&self) -> &'static str {
        if self.engine == Engine::Sqlite {
            "FromRow"
        } else {
            "{FromRow, Row}"
        }
    }

    /// The statement that starts the odd values of a row of SQLite.
    fn odd(&self) -> &'static str {
        if self.engine == Engine::Sqlite {
            "        let mut odd = bails_sqlx::OddValues::default();\n"
        } else {
            ""
        }
    }

    /// Whether its form has a secret a new row must have a value of.
    fn requires_secrets(&self) -> bool {
        self.edited().any(Field::required_secret)
    }

    /// Whether its forms use `ComponentExt`: for a picker, for a date that is required unless it is a zero one, or for a
    /// secret, required of a new row.
    fn extends_components(&self) -> bool {
        !self.pickers.is_empty() || self.zero_dates().any(Field::required) || self.requires_secrets()
    }

    /// Whether the user writes the key in the form: it is not the database's.
    fn typed_key(&self) -> bool {
        !self.read_only && !self.generated_key && self.key_fields().all(|f| !f.column.computed)
    }

    fn id_type(&self) -> String {
        if self.key.len() == 1 {
            let f = &self.fields[self.key[0]];
            if f.keyed() {
                f.key_type().to_owned()
            } else {
                format!("bails_sqlx::records::SingleKey<{}>", f.rust)
            }
        } else {
            let parts: Vec<String> = self.key_fields().map(|f| f.key_type().to_owned()).collect();
            format!("bails_sqlx::records::CompositeKey<({})>", parts.join(", "))
        }
    }

    /// The name of its table in SQL, quoted where it needs to be.
    fn sql_name(&self) -> String {
        let name = self.engine.ident(&self.relation.name);
        if self.qualified {
            format!("{}.{name}", self.engine.ident(&self.schema.schema))
        } else {
            name
        }
    }

    /// The name of its table as the server itself reads it.
    fn raw_name(&self) -> String {
        let name = self.engine.raw_ident(&self.relation.name);
        if self.qualified {
            format!("{}.{name}", self.engine.raw_ident(&self.schema.schema))
        } else {
            name
        }
    }

    /// `path`, of an item of the records' crate, as the page's module names it.
    fn at(&self, path: &str) -> String {
        path.replace("crate::", &format!("{}::", self.shared))
    }

    /// Whether the records are in a crate of their own, and the pages reach each other through it.
    fn apart(&self) -> bool {
        self.shared != "crate"
    }

    /// Whether its panels, or those of a row's details or of its pickers, have a column filter, not only facets.
    fn shows_filters(&self) -> bool {
        let filters = |f: &&Field<'_>| f.filtered().is_some() && facet_of(self, f).is_none();
        self.fields.iter().any(|f| filters(&f)) || self.pickers.iter().any(|p| p.panel.contains("ColumnFilter::"))
    }

    /// Whether `f` is of its key.
    fn is_keyed_by(&self, f: &Field<'_>) -> bool {
        self.key.iter().any(|&k| self.fields[k].ident == f.ident)
    }

    /// The columns the chart and the groups of its panel, or of that of its rows that refer by `scoped` to one row,
    /// group its rows by, as calls of the builder of its `Charting`: those of few values and the dates. None groups
    /// a panel without one.
    fn grouping(&self, scoped: Option<&Field<'_>>) -> Vec<String> {
        let grouping = |f: &Field<'_>| {
            let name = lit(f.ident);
            if scoped.is_some_and(|scoped| scoped.ident == f.ident) {
                None
            } else if facet_of(self, f).is_some() {
                Some(format!(".by({name}, {name})"))
            } else {
                let dated = f.filtered() == Some(("Date", "dates")) && !self.is_keyed_by(f);
                dated.then(|| format!(".by_date({name}, {name})"))
            }
        };
        self.fields.iter().filter_map(grouping).collect()
    }

    /// Whether its panel, or one of a row's details, has a chart and groups.
    fn has_groups(&self) -> bool {
        !self.grouping(None).is_empty()
    }

    /// What it is: a table or a view.
    fn kind(&self) -> &'static str {
        if self.relation.kind.is_table() { "table" } else { "view" }
    }

    /// The fields of the references to another table's rows that have a page of a row's details: those whose column
    /// is written unquoted, as a scope's must be.
    fn scoped(&self) -> impl Iterator<Item = &Field<'_>> {
        self.fields
            .iter()
            .filter(|f| f.refers.is_some() && f.engine.plain(&f.column.name))
    }

    fn template_name(&self) -> String {
        format!("{}-{}", self.schema.module, self.plan.module)
    }

    fn path(&self) -> String {
        format!("/{}/{}", self.schema.module, self.plan.module)
    }

    /// The path of its record's module in the records' crate.
    fn module(&self) -> String {
        format!("{}::{}", self.schema.module, self.plan.module)
    }

    /// The key of its caption in the menu.
    fn menu_key(&self) -> String {
        format!("table-{}", self.template_name())
    }

    /// Its name among the tables of `admin.toml`.
    fn rights_name(&self) -> String {
        format!("{}.{}", self.schema.schema, self.relation.name)
    }
}

/// The Cargo project of `plan`, the plan of `database`.
pub fn write(database: &Database, plan: &Plan, options: &WriteOptions) -> Project {
    let mut notes: Vec<Note> = plan
        .notes
        .iter()
        .filter(|n| !(n.column.is_none() && n.message.starts_with("listed read-only")))
        .filter(|n| !(n.message.starts_with("shown, ") && hidden(database, n, options)))
        .cloned()
        .collect();
    let crates = crates::Crates::of(database.engine, plan, options);
    let shared = crates.as_ref().map_or("crate", |crates| crates.shared.as_str());
    let mut files = BTreeMap::new();
    let mut taken_names = HashSet::new();
    let mut schemas: Vec<(&SchemaPlan, Vec<Page<'_>>)> = Vec::new();
    for schema in &plan.schemas {
        let mut pages = Vec::new();
        for relation_plan in &schema.relations {
            let Some(relation) = database.relation(&schema.schema, &relation_plan.name) else {
                continue;
            };
            let mut note = |column: Option<&str>, message: String| {
                notes.push(Note {
                    schema: schema.schema.clone(),
                    relation: relation.name.clone(),
                    column: column.map(str::to_owned),
                    message,
                });
            };
            // PostgreSQL finds a table by the search path, and MySQL in the database of the connection.
            let qualified = match database.engine {
                Engine::Postgres => !taken_names.insert(relation.name.clone()),
                Engine::MySql => plan.schemas.len() > 1,
                Engine::Sqlite => false,
            };
            match page(database, options, plan, schema, relation_plan, relation, &mut note) {
                Ok(page) => pages.push(Page {
                    qualified,
                    shared,
                    views: options.views,
                    ..page
                }),
                Err(why) => note(None, format!("left out: {why}")),
            }
        }
        schemas.push((schema, pages));
    }
    refer(&mut schemas);
    for page in schemas.iter_mut().flat_map(|(_, pages)| pages) {
        limits::limit(database, page, &mut notes);
    }
    let mut pickers = pickers(&schemas);
    for (schema, pages) in &mut schemas {
        for page in pages {
            page.pickers = pickers
                .remove(&format!("crate::{}::{}", schema.module, page.plan.module))
                .unwrap_or_default();
        }
    }

    let has_json = schemas
        .iter()
        .flat_map(|(_, pages)| pages)
        .flat_map(|p| &p.fields)
        .any(|f| f.mapping.rust == RustType::Json && !f.secret);
    files.insert("src/main.rs".to_owned(), main_rs(database.engine, options));
    for (path, text) in FIXED {
        let shared = crates.is_some() && path.starts_with("src/");
        let folder = if shared { crates::SHARED } else { "" };
        let mut text = database.engine.code(text);
        if database.engine == Engine::MySql && path.ends_with("shown.rs") {
            text.push_str(SHOWN_U64);
        }
        if database.engine == Engine::Sqlite && path.ends_with("shown.rs") {
            text.push_str(HELD);
        }
        files.insert(format!("{folder}{path}"), text);
    }
    if options.views {
        let folder = if crates.is_some() { crates::SHARED } else { "" };
        files.insert(
            format!("{folder}src/views.rs"),
            database.engine.code(include_str!("fixed/views.rs")),
        );
    }
    match &crates {
        Some(crates) => crates.write(options, plan, &schemas, has_json, &mut files),
        None => {
            files.insert("Cargo.toml".to_owned(), cargo_toml(database.engine, options));
            files.insert(
                "src/lib.rs".to_owned(),
                lib_rs(database.engine, options, plan, &schemas, has_json),
            );
        }
    }
    if options.mcp {
        let (tables, left_out) = mcp::tables_rs(&schemas);
        files.insert(
            "src/mcp.rs".to_owned(),
            database.engine.code(include_str!("fixed/mcp.rs")),
        );
        let sql = match database.engine {
            Engine::Postgres => include_str!("fixed/mcp_postgres.rs"),
            Engine::MySql => include_str!("fixed/mcp_mysql.rs"),
            Engine::Sqlite => include_str!("fixed/mcp_sqlite.rs"),
        };
        files.insert("src/mcp/sql.rs".to_owned(), sql.to_owned());
        files.insert("src/mcp/tables.rs".to_owned(), tables);
        notes.extend(left_out);
    }
    let mut snapshot = serde_json::to_string_pretty(database).expect("a schema writes as JSON");
    snapshot.push('\n');
    files.insert(crate::drift::SNAPSHOT.to_owned(), snapshot);
    for (language, texts) in LANGUAGES.iter().zip(TEXTS) {
        let mut ftl = String::from("# The application's own texts.\n\n");
        for (key, text) in APP_TEXTS.iter().zip(texts) {
            let _ = writeln!(ftl, "{key} = {text}");
        }
        files.insert(format!("texts/{language}.ftl"), ftl);
    }
    for (schema, pages) in &schemas {
        let shared = if crates.is_some() { crates::SHARED } else { "" };
        files.insert(
            format!("{shared}src/{}/mod.rs", schema.module),
            schema_rs(database.engine, schema, pages),
        );
        for page in pages {
            let base = format!("src/{}/{}.rs", schema.module, page.plan.module);
            let folder = match &crates {
                Some(crates) => {
                    files.insert(format!("{shared}{base}"), record_rs(page));
                    files.insert(format!("{}{base}", crates.folder(page)), page_rs(page));
                    crates.folder(page)
                }
                None => {
                    files.insert(base, table_rs(page));
                    String::new()
                }
            };
            let template = format!("{folder}src/{}/{}", schema.module, page.template_name());
            files.insert(format!("{template}.html"), table_html(page, None));
            for f in page.scoped() {
                files.insert(format!("{template}-{}.html", f.ident), table_html(page, Some(f)));
            }
            for language in LANGUAGES {
                files.insert(
                    format!("texts/{language}/{}.ftl", page.template_name()),
                    table_ftl(page, language),
                );
            }
        }
    }
    for language in LANGUAGES {
        files.insert(format!("texts/{language}/menu.ftl"), menu_ftl(&schemas, language));
    }
    Project { files, notes }
}

/// Whether the pages hide the column `note` is about.
fn hidden(database: &Database, note: &Note, options: &WriteOptions) -> bool {
    let relation = database.relation(&note.schema, &note.relation);
    let column = relation.and_then(|r| Some((r, r.column(note.column.as_deref()?)?)));
    column.is_some_and(|(relation, column)| secrets::hides(database, relation, column, &options.shown))
}

/// The page of `relation`, or why it has none.
fn page<'a>(
    database: &'a Database,
    options: &WriteOptions,
    plan: &'a Plan,
    schema: &'a SchemaPlan,
    relation_plan: &'a RelationPlan,
    relation: &'a Relation,
    note: &mut impl FnMut(Option<&str>, String),
) -> Result<Page<'a>, String> {
    let engine = database.engine;
    let hides = |column: &Column| secrets::hides(database, relation, column, &options.shown);
    let read_only = relation_plan.read_only.is_some();
    let key_columns = if read_only {
        &[]
    } else {
        relation
            .primary_key
            .as_ref()
            .map(|k| k.columns.as_slice())
            .unwrap_or_default()
    };
    // The key names a row everywhere: in the addresses of the pages, in the lists and in the audit log.
    if let Some(key) = key_columns.iter().find(|key| relation.column(key).is_some_and(hides)) {
        let show = secrets::show(relation, key);
        return Err(format!(
            "its key column {key} looks like a secret; {show} writes its pages"
        ));
    }
    let mut fields = Vec::new();
    for field in &relation_plan.fields {
        let FieldPlan { column, ident, mapping } = field;
        let Ok(mapping) = mapping else { continue };
        let Some(column) = relation.column(column) else {
            continue;
        };
        let secret = hides(column);
        if secret {
            let show = secrets::show(relation, &column.name);
            let written = !read_only && !column.computed && mapping.shown.is_none();
            let how = if written {
                "the form writes it, and no page shows it"
            } else {
                "the pages leave it out"
            };
            note(
                Some(&column.name),
                format!("looks like a secret: {how}; {show} shows it"),
            );
            if !written {
                continue;
            }
        }
        let rust = match &mapping.rust {
            RustType::Enum(schema, name) => enum_path(plan, schema, name).ok_or("an enum without its plan")?,
            other => other.path("").to_owned(),
        };
        let unlisted = match &mapping.rust {
            RustType::Enum(schema, name) => enum_plan(plan, schema, name).and_then(|(_, e)| unlisted(engine, e)),
            _ => None,
        };
        let edit = match mapping.rust {
            RustType::Text => Edit::Text,
            RustType::I8
            | RustType::U8
            | RustType::I16
            | RustType::U16
            | RustType::I32
            | RustType::U32
            | RustType::I64
            | RustType::U64 => Edit::Number("numeric"),
            RustType::F32 | RustType::F64 => Edit::Number("decimal"),
            RustType::Decimal => Edit::Amount,
            RustType::Date => Edit::Date,
            RustType::Time | RustType::TimeSpan | RustType::Timestamp | RustType::Uuid => Edit::Text,
            RustType::Bool if column.not_null => Edit::Check,
            RustType::Bool => Edit::YesNo,
            RustType::Enum(..) => Edit::Choice,
            RustType::TimestampTz => Edit::Moment,
            RustType::Json => Edit::Json,
        };
        fields.push(Field {
            engine,
            ident,
            place: fields.len(),
            column,
            mapping,
            rust,
            unlisted,
            edit,
            refers: None,
            validators: Vec::new(),
            secret,
        });
    }
    if fields.is_empty() {
        return Err("it has no column to show".to_owned());
    }
    if let Some(why) = &relation_plan.read_only {
        if fields.iter().any(|f| f.ident == PLACE) {
            return Err(format!("a field {PLACE}, the name of the place of a row only listed"));
        }
        note(None, format!("listed, not written: {why}"));
        return Ok(Page {
            engine,
            schema,
            plan: relation_plan,
            relation,
            fields,
            key: Vec::new(),
            generated_key: false,
            shared: "crate",
            qualified: false,
            read_only: true,
            label: None,
            details: Vec::new(),
            pickers: Vec::new(),
            unwritable: None,
            views: false,
        });
    }
    let mut key = Vec::new();
    for column in key_columns {
        let n = fields
            .iter()
            .position(|f| &f.column.name == column)
            .ok_or_else(|| format!("its key column {column} has no field"))?;
        key.push(n);
    }
    if key.len() > 4 {
        return Err("a key of more than four columns".to_owned());
    }
    if key
        .iter()
        .any(|&k| matches!(fields[k].mapping.rust, RustType::F32 | RustType::F64 | RustType::Json))
    {
        return Err("a key of a column of floating point numbers or JSON".to_owned());
    }
    let generated_key = key.len() == 1 && fields[key[0]].column.generated_key;
    let label = label_of(relation, &fields, &key);
    let unwritable = relation.columns.iter().find(|c| {
        let given = c.default.is_some() || c.generated_key || c.computed;
        c.not_null && !given && !fields.iter().any(|f| f.column.name == c.name && !f.only_shown())
    });
    let unwritable = unwritable.map(|c| c.name.as_str());
    if let Some(column) = unwritable {
        note(
            Some(column),
            "no row can be created: it must have a value, and has no field".to_owned(),
        );
    }
    Ok(Page {
        engine,
        schema,
        plan: relation_plan,
        relation,
        fields,
        key,
        generated_key,
        shared: "crate",
        qualified: false,
        read_only: false,
        label,
        details: Vec::new(),
        pickers: Vec::new(),
        unwritable,
        views: false,
    })
}

/// The route of the page of the table whose module is `module`.
fn route(module: &str) -> String {
    module.replacen("crate", "", 1).replace("::", "/")
}

/// The lookup over the rows `refers` refers to, for a widget of `page`, its calls indented by `indent`: a user who may
/// not read their table finds none of them.
fn lookup(page: &Page<'_>, refers: &Refers, indent: usize) -> String {
    format!(
        "antilia_widgets::crud::Lookup::new({0}::RECORDS, {0}::label)\n{1:2$}.read_when(|_| {3}::access::reads({4}))",
        page.at(&refers.module),
        "",
        indent + 4,
        page.shared,
        lit(&route(&refers.module))
    )
}

/// The names of the columns that most often label a row, best first.
const LABELS: [&str; 6] = ["name", "title", "label", "code", "description", "email"];

/// The field that labels a row of `fields` whose key is `key`: a text read as it is, not of the key nor of a reference
/// to another row, the one named as a label most often is, else the first.
fn label_of(relation: &Relation, fields: &[Field<'_>], key: &[usize]) -> Option<usize> {
    let texts: Vec<usize> = (0..fields.len())
        .filter(|n| !key.contains(n) && !fields[*n].only_shown() && !fields[*n].secret)
        .filter(|n| fields[*n].mapping.rust == RustType::Text && fields[*n].mapping.cast.is_none())
        .filter(|n| {
            let name = &fields[*n].column.name;
            !relation.foreign_keys.iter().any(|f| f.columns.contains(name))
        })
        .collect();
    LABELS
        .iter()
        .find_map(|name| {
            texts
                .iter()
                .copied()
                .find(|&n| fields[n].column.name.eq_ignore_ascii_case(name))
        })
        .or_else(|| texts.first().copied())
}

/// A table that a foreign key's reference may point to: one written, of a key of one column, with a label.
struct Target {
    module: String,
    table: String,
    key: String,
    rust: String,
    /// Whether its ids are the texts its key column holds.
    held: bool,
    label: String,
    id: String,
    keyed: bool,
    large: bool,
}

/// Makes the fields of `schemas`' pages that are foreign keys of one column to a [`Target`] its references.
fn refer(schemas: &mut [(&SchemaPlan, Vec<Page<'_>>)]) {
    let mut targets = HashMap::new();
    for (schema, pages) in schemas.iter() {
        for page in pages {
            let (Some(label), [key]) = (page.label, page.key.as_slice()) else {
                continue;
            };
            if page.read_only {
                continue;
            }
            let key = &page.fields[*key];
            targets.insert(
                (schema.schema.clone(), page.relation.name.clone()),
                Target {
                    module: format!("crate::{}::{}", schema.module, page.plan.module),
                    table: page.sql_name(),
                    key: key.column.name.clone(),
                    rust: key.rust.clone(),
                    held: key.keyed_as_held(),
                    label: page.fields[label].sql(),
                    id: page.id_type(),
                    keyed: key.keyed(),
                    large: page.relation.large,
                },
            );
        }
    }
    let mut details: Vec<((String, String), Detail)> = Vec::new();
    for (schema, pages) in schemas.iter_mut() {
        for page in pages {
            if page.read_only {
                continue;
            }
            for foreign in &page.relation.foreign_keys {
                let ([column], [target_column]) = (foreign.columns.as_slice(), foreign.target_columns.as_slice())
                else {
                    continue;
                };
                let Some(target) = targets.get(&(foreign.target_schema.clone(), foreign.target_table.clone())) else {
                    continue;
                };
                let Some(n) = page.fields.iter().position(|f| &f.column.name == column) else {
                    continue;
                };
                let field = &page.fields[n];
                if page.key.contains(&n)
                    || field.column.computed
                    || field.mapping.cast.is_some()
                    || field.rust != target.rust
                    || &target.key != target_column
                {
                    continue;
                }
                page.fields[n].refers = Some(Refers {
                    module: target.module.clone(),
                    table: target.table.clone(),
                    key: page.engine.ident(&target.key),
                    label: target.label.clone(),
                    read_as: format!("bails_label_{n}"),
                    id: target.id.clone(),
                    keyed: target.keyed,
                    large: target.large,
                });
                if target.held {
                    // Its value is the text the key it refers to holds.
                    "String".clone_into(&mut page.fields[n].rust);
                }
                if !page.engine.plain(column) {
                    continue;
                }
                let field = page.fields[n].ident.to_owned();
                details.push((
                    (foreign.target_schema.clone(), foreign.target_table.clone()),
                    Detail {
                        module: format!("crate::{}::{}", schema.module, page.plan.module),
                        action: format!("{}-{}-{field}", schema.module, page.plan.module),
                        caption: format!("{} ({})", caption(&page.relation.name), caption(column)),
                        field,
                    },
                ));
            }
        }
    }
    for (schema, pages) in schemas.iter_mut() {
        for page in pages {
            let target = (schema.schema.clone(), page.relation.name.clone());
            page.details = details
                .iter()
                .filter(|(of, _)| *of == target)
                .map(|(_, detail)| detail.clone())
                .collect();
        }
    }
}

/// The pickers of the pages of `schemas`, by their modules.
fn pickers(schemas: &[(&SchemaPlan, Vec<Page<'_>>)]) -> HashMap<String, Vec<Picker>> {
    let pages = || schemas.iter().flat_map(|(_, pages)| pages);
    let module = |page: &Page<'_>| format!("crate::{}::{}", page.schema.module, page.plan.module);
    let targets: HashMap<String, &Page<'_>> = pages().map(|page| (module(page), page)).collect();
    pages()
        .map(|page| {
            let large = page.fields.iter().filter_map(|f| {
                let refers = f.refers.as_ref().filter(|refers| refers.large)?;
                Some((f, *targets.get(&refers.module)?))
            });
            let pickers = large
                .enumerate()
                .map(|(n, (f, target))| picker(n, f, target, module(target)))
                .collect();
            (module(page), pickers)
        })
        .collect()
}

/// The picker of the number `n` of a page, for the facet of its field `f`, of the rows of `target`'s table.
fn picker(n: usize, f: &Field<'_>, target: &Page<'_>, module: String) -> Picker {
    let id = format!("picker{n}");
    let module = target.at(&module);
    let record = format!("{module}::{}", target.plan.type_name);
    let key = |ident: &str| format!("{id}-{ident}");
    let mut panel = format!(
        "            {id}: Crud::new(
                antilia_widgets::crud::ReadOnly({module}::RECORDS),
                InState(lens!(State => {id})),
                |page: &Loaded<State, Shown>| &page.data().{id},
            )
            .rows_per_page(PER_PAGE)
            .json_rows(|rows| rows)
            .picks({}, {module}::label)
",
        lit(f.ident)
    );
    narrowing(target, None, &key, false, &mut panel);
    let _ = write!(
        panel,
        "            .with_children(view::Picker{n} {{
                columns: Columns::new(view::{id}::Columns {{
"
    );
    columns(target, &record, &key, false, &mut panel);
    let route = target.path();
    let _ = write!(
        panel,
        "                }}),
            }})
            .visible_when(|_: &Loaded<State, Shown>| {}::access::reads({})),
",
        target.shared,
        lit(&route)
    );
    let mut html = format!("<div bails:id=\"{id}\">\n  <table bails:id=\"columns\">\n");
    let mut ftl = String::new();
    for f in target.listed() {
        html.push_str(&cell(f, false));
        let _ = writeln!(ftl, "{} = {}", key(f.ident), fluent(&caption(&f.column.name)));
    }
    html.push_str("  </table>\n</div>\n");
    Picker {
        field: f.ident.to_owned(),
        id,
        module,
        record,
        route,
        panel,
        html,
        ftl,
    }
}

/// The plan of the enum `schema.name`, and of its schema.
fn enum_plan<'p>(plan: &'p Plan, schema: &str, name: &str) -> Option<(&'p SchemaPlan, &'p EnumPlan)> {
    let schema = plan.schemas.iter().find(|s| s.schema == schema)?;
    let e = schema.enums.iter().find(|e| e.name == name)?;
    Some((schema, e))
}

/// The path of the generated enum of the enum `schema.name`.
fn enum_path(plan: &Plan, schema: &str, name: &str) -> Option<String> {
    let (schema, e) = enum_plan(plan, schema, name)?;
    Some(format!("crate::{}::{}", schema.module, e.type_name))
}

/// The variant of the empty value MySQL and MariaDB store, out of strict mode, for one that is not of the enum `e`
/// (#1532); none if the enum has an empty value of its own.
fn unlisted(engine: Engine, e: &EnumPlan) -> Option<String> {
    if engine != Engine::MySql || e.variants.iter().any(|(value, _)| value.is_empty()) {
        return None;
    }
    let mut name = "Unlisted".to_owned();
    while e.variants.iter().any(|(_, variant)| *variant == name) {
        name.push_str("Value");
    }
    Some(name)
}

/// The text that shows the empty value of the enum `e`, no other value's.
fn shown_empty(e: &EnumPlan) -> String {
    let mut text = "''".to_owned();
    while e.variants.iter().any(|(value, _)| *value == text) {
        text.push_str("''");
    }
    text
}

/// Where a project takes the crate `name` of Bails from, as its manifest says it.
fn source(options: &WriteOptions, name: &str) -> String {
    match &options.bails {
        Source::Path(root) => format!("path = {}", lit(&format!("{root}/crates/{name}"))),
        Source::Git { url, rev } => match rev {
            Some(rev) => format!("git = {}, rev = {}", lit(url), lit(rev)),
            None => format!("git = {}", lit(url)),
        },
        Source::Release => format!("version = {}", lit(env!("CARGO_PKG_VERSION"))),
    }
}

/// The features of `bails-crudifier` a generated project has.
fn crudifier_features(engine: Engine) -> String {
    match engine {
        Engine::Postgres => ", default-features = false".to_owned(),
        Engine::MySql | Engine::Sqlite => format!(", default-features = false, features = [\"{}\"]", engine.module()),
    }
}

/// `dependencies`, written for PostgreSQL, with the driver of `engine`, and TLS (#1671) but for SQLite, a file.
fn engine_features(engine: Engine, dependencies: &str) -> String {
    let dependencies = dependencies.replace("\"postgres\"", &format!("\"{}\"", engine.module()));
    match engine {
        Engine::Postgres | Engine::MySql => dependencies,
        Engine::Sqlite => dependencies.replace("\"tls-rustls-ring-native-roots\", ", ""),
    }
}

fn cargo_toml(engine: Engine, options: &WriteOptions) -> String {
    let dependency = |name: &str, features: &str| format!("{name} = {{ {}{features} }}\n", source(options, name));
    let mut toml = format!(
        "[package]\nname = {}\nversion = \"0.1.0\"\nedition = \"2024\"\nrust-version = \"1.94\"\npublish = false\n\n[dependencies]\n",
        lit(&options.name)
    );
    toml.push_str(&dependency("antilia-widgets", widgets_features(options)));
    toml.push_str(&dependency("bails", ""));
    toml.push_str(&dependency("bails-axum", ""));
    toml.push_str(&dependency("bails-crudifier", &crudifier_features(engine)));
    toml.push_str(&dependency(
        "bails-sqlx",
        &format!(", features = [\"chrono\", \"{}\", \"uuid\"]", engine.module()),
    ));
    toml.push_str(&engine_features(
        engine,
        "axum = \"0.8\"
chrono = { version = \"0.4\", default-features = false, features = [\"serde\", \"std\"] }
chrono-tz = { version = \"0.10\", default-features = false, features = [\"std\"] }
rust_decimal = { version = \"1\", features = [\"serde-with-str\"] }
serde = { version = \"1\", features = [\"derive\"] }
serde_json = \"1\"
sqlx = { version = \"0.9.1\", default-features = false, features = [\"chrono\", \"derive\", \"json\", \"postgres\", \"runtime-tokio\", \"rust_decimal\", \"tls-rustls-ring-native-roots\", \"uuid\"] }
tokio = { version = \"1\", features = [\"macros\", \"net\", \"rt-multi-thread\"] }
toml = \"0.8\"
uuid = { version = \"1\", features = [\"serde\"] }

[dev-dependencies]
",
    ));
    toml.push_str(&dependency("bails-test", ""));
    toml.push_str(
        "
# A project of its own, not a member of the workspace of a folder it is in.
[workspace]
",
    );
    toml
}

/// The features of the widgets: those of the store of the saved views.
fn widgets_features(options: &WriteOptions) -> &'static str {
    if options.views { ", features = [\"sqlx\"]" } else { "" }
}

fn main_rs(engine: Engine, options: &WriteOptions) -> String {
    let crate_name = options.name.replace('-', "_");
    let (created, views) = if options.views {
        (
            "the audit log and the table of the saved views unless they are",
            format!("    {crate_name}::views::create(&pool).await.map_err(std::io::Error::other)?;\n"),
        )
    } else {
        ("the audit log unless it is", String::new())
    };
    let router = if options.mcp {
        format!("{crate_name}::mcp::from_env(&pool, &rights, &drift).map_err(std::io::Error::other)?")
    } else {
        "axum::Router::new()".to_owned()
    };
    format!(
        "//! Serves the admin application at `BAILS_ADDR`, `127.0.0.1:3000` by default, on the database `DATABASE_URL`, to the
//! users of `BAILS_ADMIN_USERS` with the roles of `admin.toml`; it creates {created}
//! there, and warns of the tables changed since `schema.json`, which get no pages. `BAILS_MODE=production` shows no
//! details of an error and answers requests from anywhere, behind a proxy that serves HTTPS; `BAILS_HOST` is then the host the browsers use
//! and `BAILS_PROXIES` the proxy's address, so that wrong passwords count for who sent them and not for the proxy.

use std::net::{{IpAddr, SocketAddr}};

use bails::https::Https;
use bails_axum::RouterExt;

#[tokio::main]
async fn main() -> std::io::Result<()> {{
    let url = std::env::var(\"DATABASE_URL\")
        .map_err(|_| std::io::Error::other(\"set DATABASE_URL to the database, as {}\"))?;
    let pool = {crate_name}::connect(&url).map_err(std::io::Error::other)?;
    let rights = {crate_name}::access::Rights::from_env(include_str!(\"../admin.toml\")).map_err(std::io::Error::other)?;
    {crate_name}::audit::create(&pool).await.map_err(std::io::Error::other)?;
{views}    let drift = {crate_name}::drift(&pool).await.map_err(std::io::Error::other)?;
    for change in &drift {{
        eprintln!(\"warning: {{change}}\");
    }}
    let router = {router};
    let mode = match std::env::var(\"BAILS_MODE\").as_deref() {{
        Ok(\"production\") => bails::Mode::Production,
        Err(_) | Ok(\"\" | \"development\") => bails::Mode::Development,
        Ok(_) => return Err(std::io::Error::other(\"BAILS_MODE is development or production\")),
    }};
    let mut builder = {crate_name}::builder(&pool, rights, &drift, mode);
    if let Some(https) = https()? {{
        builder = builder.https(https);
    }}
    let router = router.bails(builder.build());

    let address = std::env::var(\"BAILS_ADDR\").unwrap_or_else(|_| \"127.0.0.1:3000\".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!(\"Listening on http://{{}}\", listener.local_addr()?);
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await
}}

/// The host of `BAILS_HOST`, and the proxies of `BAILS_PROXIES` that may say who a request came from; none when the
/// first is not set.
fn https() -> std::io::Result<Option<Https>> {{
    let set = |name: &str| std::env::var(name).ok().filter(|value| !value.trim().is_empty());
    let Some(host) = set(\"BAILS_HOST\") else {{
        return match set(\"BAILS_PROXIES\") {{
            Some(_) => Err(std::io::Error::other(\"BAILS_PROXIES needs BAILS_HOST\")),
            None => Ok(None),
        }};
    }};
    let proxies: Vec<IpAddr> = set(\"BAILS_PROXIES\")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|proxy| !proxy.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| std::io::Error::other(\"BAILS_PROXIES is the IP addresses of the proxies, separated by commas\"))?;
    Ok(Some(Https::host(host.trim()).behind_proxy(proxies)))
}}
",
        engine.url()
    )
}

fn lib_rs(
    engine: Engine,
    options: &WriteOptions,
    plan: &Plan,
    schemas: &[(&SchemaPlan, Vec<Page<'_>>)],
    has_json: bool,
) -> String {
    let mut rs = format!(
        "//! The admin application of a {} database, generated by bails-crudifier: a page per table, which lists,
//! searches, filters, creates, edits and deletes its rows, to the users whose roles allow it, writing every change
//! into its audit log.

use antilia_widgets::{{WidgetTextsExt, WidgetsExt}};
use bails::form::FormTextsExt;
use std::str::FromStr;

{}

pub mod access;
pub mod audit;
pub mod home;
pub mod layout;
",
        engine.title(),
        connect_uses(engine)
    );
    if options.mcp {
        rs.push_str("pub mod mcp;\n");
    }
    rs.push_str("pub mod shown;\npub mod sign_in;\n");
    if options.views {
        rs.push_str("pub mod views;\n");
    }
    for (schema, _) in schemas {
        let _ = writeln!(rs, "pub mod {};", schema.module);
    }
    connect_rs(engine, plan, &mut rs);
    rs.push_str(KEYS);
    rs.push_str(&engine.code(DRIFT));
    rs.push_str(
        "    bails::App::builder()
        .mount::<home::Page>(\"/\")
        .mount::<sign_in::Page>(\"/sign-in\")
        .mount::<audit::Page>(\"/audit\")
        .extension(audit::records(pool.clone()))
",
    );
    if options.views {
        rs.push_str("        .extension(views::Views::new(pool.clone()))\n");
    }
    for (_, pages) in schemas {
        mounts(pages.iter(), &mut rs);
    }
    rs.push_str(BUILT);
    rs.push_str(VISIT);
    texts_rs(schemas, &mut rs);
    menu_rs(options, schemas, &mut rs);
    if has_json {
        rs.push_str(JSON_TEXT);
    }
    rs
}

/// What the function of [`connect_rs`] uses.
fn connect_uses(engine: Engine) -> &'static str {
    match engine {
        Engine::Postgres => "use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};",
        Engine::MySql => "use sqlx::mysql::{MySqlConnectOptions, MySqlPool, MySqlPoolOptions};",
        Engine::Sqlite => "use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};",
    }
}

/// The function that connects to the database, whose tables are in the schemas of `plan`.
fn connect_rs(engine: Engine, plan: &Plan, rs: &mut String) {
    let connect = match engine {
        Engine::Postgres => None,
        Engine::MySql => Some(CONNECT_MYSQL),
        Engine::Sqlite => Some(CONNECT_SQLITE),
    };
    if let Some(connect) = connect {
        rs.push_str(connect);
        return;
    }
    let search_path: Vec<String> = plan.schemas.iter().map(|s| engine.ident(&s.schema)).collect();
    let _ = write!(
        rs,
        "
/// The schemas the application's SQL finds its tables in, in this order.
const SEARCH_PATH: &str = {};

/// The pool of the database at `url`, each connection finding the tables in their schemas; it connects when first
/// used.
///
/// # Errors
///
/// When `url` is not the URL of a PostgreSQL database.
pub fn connect(url: &str) -> Result<PgPool, sqlx::Error> {{
    let options = PgConnectOptions::from_str(url)?.options([(\"search_path\", SEARCH_PATH)]);
    Ok(PgPoolOptions::new().connect_lazy_with(options))
}}
",
        lit(&search_path.join(","))
    );
}

/// The lines of an application's builder that mount `pages` and give it their records.
fn mounts<'p>(pages: impl Iterator<Item = &'p Page<'p>>, rs: &mut String) {
    for page in pages {
        let module = page.module();
        let _ = writeln!(
            rs,
            "        .mount::<{module}::Page>({})\n        .extension({module}::records(pool.clone()))",
            lit(&page.path())
        );
        for f in page.scoped() {
            let _ = writeln!(
                rs,
                "        .mount::<{module}::by_{0}::Page>({1})\n        .extension({module}::by_{0}::records(pool.clone()))",
                f.ident,
                lit(&format!("{}/{}", page.path(), f.ident))
            );
        }
    }
}

/// The function that connects to a database of MySQL or MariaDB.
const CONNECT_MYSQL: &str = "
/// The pool of the database at `url`, whose name it holds; it connects when first used.
///
/// # Errors
///
/// When `url` is not the URL of a MySQL or MariaDB database.
pub fn connect(url: &str) -> Result<MySqlPool, sqlx::Error> {
    let options = MySqlConnectOptions::from_str(url)?;
    if options.get_database().is_none_or(str::is_empty) {
        return Err(sqlx::Error::Configuration(\"the URL names no database\".into()));
    }
    Ok(MySqlPoolOptions::new().connect_lazy_with(options))
}
";

/// The function that connects to a database of SQLite.
const CONNECT_SQLITE: &str = "
/// The pool of the database in the file of `url`, which is there already; it connects when first used.
///
/// # Errors
///
/// When `url` is not the URL of a SQLite database.
pub fn connect(url: &str) -> Result<SqlitePool, sqlx::Error> {
    let options = SqliteConnectOptions::from_str(url)?.create_if_missing(false);
    Ok(SqlitePoolOptions::new().connect_lazy_with(options))
}
";

/// How a cell shows the largest numbers of MySQL.
const SHOWN_U64: &str = "
/// As its digits, which a browser's numbers do not all hold.
impl Shown for u64 {
    fn shown(&self) -> String {
        self.to_string()
    }
}
";

/// What an export holds of the odd values of SQLite.
const HELD: &str = "
/// What an export holds of a column of SQLite: the text `held` of a value of another type than the column's, else `value`.
pub fn held(held: String, value: impl Into<ExportValue>) -> ExportValue {
    if held.is_empty() { value.into() } else { held.into() }
}
";

/// The items on keys and references of the crate of the records.
const KEYS: &str = "
/// The longest key as text that a page's address opens a record by.
pub const MAX_KEY: usize = 256;

/// The reference of a column to the row whose key it holds, labelled as that row's label reads, or by the key when it
/// has none or the user may not read that row's table; none when the column is empty.
pub fn reference<K: std::fmt::Display>(key: Option<K>, label: Option<String>) -> Option<bails::data::Reference<K>> {
    key.map(|key| {
        let label = label.map_or_else(|| key.to_string(), |label| label.trim().to_owned());
        bails::data::Reference::new(key, label)
    })
}
";

/// The function that finds the drift, and the start of the one that builds the application.
const DRIFT: &str = "
/// What changed in the database of `pool` since the schema the project was written from, its `schema.json`.
///
/// # Errors
///
/// When the database cannot be read.
pub async fn drift(pool: &PgPool) -> Result<Vec<bails_crudifier::drift::Drift>, String> {
    bails_crudifier::drift::check(pool, include_str!(\"../schema.json\")).await
}

/// The application on the database of `pool`, for the users and roles of `rights`, to be built; the tables `drift`
/// says changed, or gone, get no pages.
pub fn builder(
    pool: &PgPool,
    rights: access::Rights,
    drift: &[bails_crudifier::drift::Drift],
    mode: bails::Mode,
) -> bails::AppBuilder {
    let changed = drift.iter().filter(|d| d.hides_pages()).map(|d| d.table()).collect();
";

/// The end of the function that builds the application.
const BUILT: &str = "        .extension(rights)
        .extension(access::Changed(changed))
        .access_rule(access::Rule { tables: TABLES })
        .sign_in_page::<sign_in::Page>(())
        .session::<Visit>()
        .language_cookie(bails::cookie::LanguageCookie::new(\"admin-language\"))
        .widgets()
        .texts(texts())
        .mode(mode)
}
";

/// The session's data, and the time zone in it.
const VISIT: &str = "
/// The session's data: the user signed in and their role; their time zone, the clock the moments are written on, by its
/// IANA name; and the style they chose, by its name.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Visit {
    pub user: Option<String>,
    pub role: Option<String>,
    pub zone: Option<String>,
    pub theme: Option<String>,
}

/// The time zone the user chose on the home page, kept in the session, UTC until they chose one; the same when a form
/// is shown and when it is sent, as long as they choose no other in between.
pub fn zone() -> chrono_tz::Tz {
    let chosen = bails::current::request()
        .and_then(|request| request.session::<Visit>().ok().and_then(|visit| visit.zone.clone()));
    chosen.and_then(|name| name.parse().ok()).unwrap_or(chrono_tz::UTC)
}
";

/// The function that reads the application's texts.
fn texts_rs(schemas: &[(&SchemaPlan, Vec<Page<'_>>)], rs: &mut String) {
    rs.push_str(
        "
/// The application's texts, and those of its pages and widgets.
///
/// # Panics
///
/// When they do not read: a mistake of the generator.
pub fn texts() -> bails::Texts {
    bails::Texts::builder()
",
    );
    for language in LANGUAGES {
        let _ = writeln!(
            rs,
            "        .add(\"{language}\", include_str!(\"../texts/{language}.ftl\"))
        .add(\"{language}\", include_str!(\"../texts/{language}/menu.ftl\"))"
        );
    }
    for (_, pages) in schemas {
        for page in pages {
            let name = page.template_name();
            let scoped = page.scoped().map(|f| format!("{name}-{}", f.ident));
            for template in std::iter::once(name.clone()).chain(scoped) {
                for language in LANGUAGES {
                    let _ = writeln!(
                        rs,
                        "        .add_template(\"{template}\", \"{language}\", include_str!(\"../texts/{language}/{name}.ftl\"))"
                    );
                }
            }
        }
    }
    rs.push_str(
        "        .add_template(\"audit\", \"en\", include_str!(\"../texts/en/audit.ftl\"))
        .add_template(\"audit\", \"de\", include_str!(\"../texts/de/audit.ftl\"))
        .add_template(\"audit\", \"es\", include_str!(\"../texts/es/audit.ftl\"))
        .add_template(\"audit\", \"fr\", include_str!(\"../texts/fr/audit.ftl\"))
        .form_texts(&[\"en\", \"de\", \"es\", \"fr\"])
        .widget_texts(&[\"en\", \"de\", \"es\", \"fr\"])
        .default_language(\"en\")
        .build()
        .expect(\"the application's texts read\")
}
",
    );
}

/// The constants of the application's name, style, menu and tables.
fn menu_rs(options: &WriteOptions, schemas: &[(&SchemaPlan, Vec<Page<'_>>)], rs: &mut String) {
    let _ = write!(
        rs,
        "
/// The application's name, as its pages show it.
pub const TITLE: &str = {};

/// The style of its pages until the user chooses one: the name of a theme of Bails Widgets.
pub const THEME: &str = {};

/// The menu: the key of the caption of each schema with a page, and the path of the page of each of its tables with the
/// key of its caption, texts of `menu.ftl`.
pub const MENU: &[(&str, &[(&str, &str)])] = &[
",
        lit(&caption(&options.name.replace('-', "_"))),
        lit(&options.theme)
    );
    for (schema, pages) in schemas.iter().filter(|(_, pages)| !pages.is_empty()) {
        let _ = writeln!(rs, "    (\n        {},\n        &[", lit(&schema_key(schema)));
        for page in pages {
            let _ = writeln!(rs, "            ({}, {}),", lit(&page.path()), lit(&page.menu_key()));
        }
        rs.push_str("        ],\n    ),\n");
    }
    rs.push_str("];\n");
    rs.push_str(
        "
/// The route of each table's pages, and the table by its name in `admin.toml`, whose right to read they need.
pub const TABLES: &[(&str, &str)] = &[
",
    );
    for (_, pages) in schemas {
        for page in pages {
            let name = lit(&page.rights_name());
            let _ = writeln!(rs, "    ({}, {name}),", lit(&page.path()));
            for f in page.scoped() {
                let _ = writeln!(rs, "    ({}, {name}),", lit(&format!("{}/{}", page.path(), f.ident)));
            }
        }
    }
    rs.push_str("];\n");
}

/// The module that keeps the JSON values of the records.
const JSON_TEXT: &str = "
/// A JSON value kept as its text, which the page's state, kept with postcard, reads back.
mod json_text {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(value: &Option<serde_json::Value>, serializer: S) -> Result<S::Ok, S::Error> {
        value.as_ref().map(ToString::to_string).serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<serde_json::Value>, D::Error> {
        Option::<String>::deserialize(deserializer)?
            .map(|text| serde_json::from_str(&text).map_err(serde::de::Error::custom))
            .transpose()
    }
}
";

/// The files of every project, the same whatever the database: by their paths in the project.
const FIXED: &[(&str, &str)] = &[
    ("admin.toml", include_str!("fixed/admin.toml")),
    ("src/access.rs", include_str!("fixed/access.rs")),
    ("src/layout.rs", include_str!("fixed/layout.rs")),
    ("src/layout.html", include_str!("fixed/layout.html")),
    ("src/layout.css", include_str!("fixed/layout.css")),
    ("src/home.rs", include_str!("fixed/home.rs")),
    ("src/home.html", include_str!("fixed/home.html")),
    ("src/shown.rs", include_str!("fixed/shown.rs")),
    ("src/sign_in.rs", include_str!("fixed/sign_in.rs")),
    ("src/sign_in.html", include_str!("fixed/sign_in.html")),
    ("src/audit.rs", include_str!("fixed/audit.rs")),
    ("src/audit.html", include_str!("fixed/audit.html")),
    ("texts/en/audit.ftl", include_str!("fixed/audit.ftl")),
    ("texts/de/audit.ftl", include_str!("fixed/audit.de.ftl")),
    ("texts/es/audit.ftl", include_str!("fixed/audit.es.ftl")),
    ("texts/fr/audit.ftl", include_str!("fixed/audit.fr.ftl")),
];

/// The keys of the application's own texts, of [`TEXTS`] in each language.
const APP_TEXTS: [&str; 20] = [
    "tables",
    "zone",
    "choose-zone",
    "sign-in",
    "user-name",
    "password",
    "sign-in-failed",
    "sign-in-limited",
    "sign-out",
    "audit-log",
    "changed-tables",
    "choose-settings",
    "choose-style",
    "choose-language",
    "yes",
    "no",
    "audit-create",
    "audit-update",
    "audit-delete",
    "secret-kept",
];

/// The application's own texts, in the order of [`LANGUAGES`].
const TEXTS: [[&str; 20]; 4] = [
    [
        "Tables",
        "Time zone",
        "Use",
        "Sign in",
        "Name",
        "Password",
        "The name or the password is wrong.",
        "Too many attempts. Wait a while before you try again.",
        "Sign out",
        "Audit log",
        "Changed since the project was written, without pages:",
        "Settings",
        "Style",
        "Language",
        "Yes",
        "No",
        "created",
        "changed",
        "deleted",
        "Not shown. Leave it empty to keep what it holds.",
    ],
    [
        "Tabellen",
        "Zeitzone",
        "Verwenden",
        "Anmelden",
        "Name",
        "Passwort",
        "Name oder Passwort ist falsch.",
        "Zu viele Versuche. Warten Sie eine Weile, bevor Sie es erneut versuchen.",
        "Abmelden",
        "Änderungsprotokoll",
        "Seit dem Erzeugen geändert, ohne Seiten:",
        "Einstellungen",
        "Stil",
        "Sprache",
        "Ja",
        "Nein",
        "angelegt",
        "geändert",
        "gelöscht",
        "Wird nicht angezeigt. Lassen Sie es leer, um den Inhalt zu behalten.",
    ],
    [
        "Tablas",
        "Zona horaria",
        "Usar",
        "Entrar",
        "Nombre",
        "Contraseña",
        "El nombre o la contraseña no son correctos.",
        "Demasiados intentos. Espere un momento antes de volver a intentarlo.",
        "Salir",
        "Registro de cambios",
        "Cambiadas desde que se generó el proyecto, sin páginas:",
        "Ajustes",
        "Estilo",
        "Idioma",
        "Sí",
        "No",
        "creada",
        "cambiada",
        "borrada",
        "No se muestra. Déjelo vacío para conservar lo que contiene.",
    ],
    [
        "Tables",
        "Fuseau horaire",
        "Utiliser",
        "Se connecter",
        "Nom",
        "Mot de passe",
        "Le nom ou le mot de passe est incorrect.",
        "Trop de tentatives. Patientez un moment avant de réessayer.",
        "Se déconnecter",
        "Journal des modifications",
        "Modifiées depuis la génération du projet, sans pages :",
        "Réglages",
        "Style",
        "Langue",
        "Oui",
        "Non",
        "créée",
        "modifiée",
        "supprimée",
        "N'est pas affiché. Laissez-le vide pour garder ce qu'il contient.",
    ],
];

fn schema_rs(engine: Engine, schema: &SchemaPlan, pages: &[Page<'_>]) -> String {
    let mut rs = format!("//! The schema {}: its tables and its enums.\n\n", lit(&schema.schema));
    for page in pages {
        // A table named as its schema.
        if page.plan.module == schema.module {
            rs.push_str("#[allow(clippy::module_inception)]\n");
        }
        let _ = writeln!(rs, "pub mod {};", page.plan.module);
    }
    for e in &schema.enums {
        let name = &e.type_name;
        let type_name = match engine {
            // sqlx matches the type by the name PostgreSQL gives it, without its schema.
            Engine::Postgres => format!("#[sqlx(type_name = {})]\n", lit(&e.name)),
            Engine::MySql | Engine::Sqlite => String::new(),
        };
        let _ = write!(
            rs,
            "
/// The enum {}.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, sqlx::Type)]
{type_name}pub enum {name} {{
",
            lit(&e.name),
        );
        let unlisted = unlisted(engine, e);
        // A list shows a value as its JSON has it.
        let shown_empty = shown_empty(e);
        for (value, variant) in &e.variants {
            let _ = writeln!(
                rs,
                "    /// {}.\n    #[sqlx(rename = {})]\n    #[serde(rename = {})]\n    {variant},",
                lit(value),
                lit(value),
                lit(if value.is_empty() { &shown_empty } else { value })
            );
        }
        if let Some(variant) = &unlisted {
            let _ = writeln!(
                rs,
                "    /// The empty value the database stores, out of strict mode, for one that is none of these.\n    \
                 #[sqlx(rename = \"\")]\n    #[serde(rename = {})]\n    {variant},",
                lit(&shown_empty)
            );
        }
        let all: Vec<String> = e.variants.iter().map(|(_, v)| format!("Self::{v}")).collect();
        let _ = write!(
            rs,
            "}}

impl {name} {{
    /// Its values, in their order.
    pub const ALL: [Self; {}] = [{}];

    /// The value, as the database holds it.
    pub fn name(self) -> &'static str {{
        match self {{
",
            all.len(),
            all.join(", ")
        );
        for (value, variant) in &e.variants {
            let _ = writeln!(rs, "            Self::{variant} => {},", lit(value));
        }
        if let Some(variant) = &unlisted {
            let _ = writeln!(rs, "            Self::{variant} => \"\",");
        }
        rs.push_str("        }\n    }\n");
        // An empty value is told from none.
        let empty = unlisted.is_some() || e.variants.iter().any(|(value, _)| value.is_empty());
        let shown = if empty { "shown" } else { "name" };
        if empty {
            let _ = write!(
                rs,
                "
    /// The value as the pages show it, the empty one as `{0}`.
    pub fn shown(self) -> &'static str {{
        match self.name() {{
            \"\" => {1},
            name => name,
        }}
    }}
",
                one_line(&shown_empty),
                lit(&shown_empty)
            );
        }
        match &unlisted {
            Some(variant) => {
                let _ = write!(
                    rs,
                    "
    /// The choices of a drop-down of a record that holds `held`: none, the empty value if that is it, then each value.
    pub fn choices(held: Option<Self>) -> Vec<Option<Self>> {{
        let empty = held.filter(|held| *held == Self::{variant});
        std::iter::once(None)
            .chain(empty.map(Some))
            .chain(Self::ALL.map(Some))
            .collect()
    }}
"
                );
            }
            None => rs.push_str(
                "
    /// The choices of a drop-down: none, then each value.
    pub fn choices() -> Vec<Option<Self>> {
        std::iter::once(None).chain(Self::ALL.map(Some)).collect()
    }
",
            ),
        }
        let mut all = "Self::ALL\n            .into_iter()".to_owned();
        if let Some(variant) = &unlisted {
            let _ = write!(all, "\n            .chain([Self::{variant}])");
        }
        let _ = write!(
            rs,
            "
    /// The value of a choice of a drop-down; empty for none.
    pub fn choice_name(choice: &Option<Self>) -> String {{
        choice.map(Self::{shown}).unwrap_or_default().to_owned()
    }}
}}

impl std::fmt::Display for {name} {{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {{
        f.write_str(self.{shown}())
    }}
}}

impl std::str::FromStr for {name} {{
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {{
        {all}
            .find(|value| value.{shown}() == text)
            .ok_or_else(|| format!(\"{{text:?}} is not a value of {}\"))
    }}
}}
",
            one_line(&e.name.replace(['"', '\\', '{', '}'], ""))
        );
    }
    rs
}

/// The module of `page` in a project of one crate: its record, how it reads and writes it, and its page.
fn table_rs(page: &Page<'_>) -> String {
    let mut rs = table_uses(page);
    record_items(page, &mut rs);
    view_rs(page, &mut rs);
    requested_rs(page, &mut rs);
    page_items(page, &mut rs);
    label_rs(page, &mut rs);
    rest_rs(page, &mut rs);
    rs
}

/// The module of the record of `page` in the crate of the records, with what the pages of other tables need of it.
fn record_rs(page: &Page<'_>) -> String {
    let module = page.engine.module();
    let pool = page.engine.pool();
    let row = page.engine.row();
    let table = lit(&page.relation.name);
    let filtered = if page.fields.iter().any(|f| f.filtered().is_some()) {
        "Filtered, "
    } else {
        ""
    };
    let mut rs = if page.read_only {
        format!(
            "//! The {} {table}: its record, and how it lists it.

use antilia_widgets::crud::ReadOnly;
use bails::Keyed;
use bails::data::InRequest;
use bails_sqlx::records::{{{filtered}SqlList, Table}};
use sqlx::{module}::{{{pool}, {row}}};
use sqlx::{{FromRow, Row}};
",
            page.kind()
        )
    } else {
        format!(
            "//! The table {table}: its record, and how it reads and writes it.

use bails::data::{{Identifiable, InRequest}};
use bails_sqlx::records::{{{filtered}SqlCrud, Table, TableRecord, Values}};
use sqlx::{module}::{{{pool}, {row}}};
use sqlx::{};
",
            page.row_uses()
        )
    };
    record_items(page, &mut rs);
    requested_rs(page, &mut rs);
    label_rs(page, &mut rs);
    rs
}

/// The module of `page` in the crate of its schema's pages, whose record is in the crate of the records.
fn page_rs(page: &Page<'_>) -> String {
    let module = page.engine.module();
    let pool = page.engine.pool();
    let filter = if page.shows_filters() { "ColumnFilter, " } else { "" };
    let mut rs = format!("//! The page of the {} {}", page.kind(), lit(&page.relation.name));
    rs.push_str(if page.read_only {
        ", which only lists it.\n\n"
    } else {
        ".\n\n"
    });
    if page.edited().any(Field::drawn_as_field) {
        rs.push_str("use antilia_widgets::FieldExt as _;\n");
    }
    let _ = write!(
        rs,
        "use antilia_widgets::crud::{{{filter}Columns, Crud, CrudState}};
use antilia_widgets::fields;
use antilia_widgets::table::{{Column, TableData}};
"
    );
    let detailed = page.scoped().next().is_some();
    let mut data = vec!["Filters"];
    if !page.read_only && (page.label.is_none() || !page.details.is_empty() || page.requires_secrets()) {
        data.push("Identifiable");
    }
    if detailed {
        data.push("InRequest");
    }
    let data = match data.as_slice() {
        [one] => (*one).to_owned(),
        several => format!("{{{}}}", several.join(", ")),
    };
    let component_ext = if page.extends_components() {
        "ComponentExt, "
    } else {
        ""
    };
    let container = if page.read_only { "" } else { "Container, " };
    let _ = write!(
        rs,
        "use bails::data::{data};
use bails::{{Component, {component_ext}{container}DataPage, InState, Loaded, PageContext, lens, template}};
"
    );
    if detailed {
        let _ = writeln!(rs, "use bails_sqlx::records::SqlCrud;\nuse sqlx::{module}::{pool};");
    }
    let _ = writeln!(rs, "\npub use {}::{}::*;", page.shared, page.module());
    view_rs(page, &mut rs);
    page_items(page, &mut rs);
    rest_rs(page, &mut rs);
    rs
}

/// The start of the module of `page` in a project of one crate: what it is and what it uses.
fn table_uses(page: &Page<'_>) -> String {
    let module = page.engine.module();
    let pool = page.engine.pool();
    let row = page.engine.row();
    let table = &page.relation.name;
    if page.read_only {
        let filtered = page.fields.iter().any(|f| f.filtered().is_some());
        let (column_filter, sql_filtered) = if filtered {
            ("ColumnFilter, ", "Filtered, ")
        } else {
            ("", "")
        };
        format!(
            "//! The {} {}: its record, how it lists it, and its page, which only lists it.

use antilia_widgets::crud::{{{column_filter}Columns, Crud, CrudState, ReadOnly}};
use antilia_widgets::fields;
use antilia_widgets::table::{{Column, TableData}};
use bails::data::{{Filters, InRequest}};
use bails::{{Component, DataPage, InState, Keyed, Loaded, PageContext, lens, template}};
use bails_sqlx::records::{{{sql_filtered}SqlList, Table}};
use sqlx::{module}::{{{pool}, {row}}};
use sqlx::{{FromRow, Row}};
",
            page.kind(),
            lit(table)
        )
    } else {
        let column_filter = if page.shows_filters() { "ColumnFilter, " } else { "" };
        let component_ext = if page.extends_components() {
            "ComponentExt, "
        } else {
            ""
        };
        let field_ext = if page.edited().any(Field::drawn_as_field) {
            "use antilia_widgets::FieldExt as _;\n"
        } else {
            ""
        };
        format!(
            "//! The table {}: its record, how it reads and writes it, and its page.

{field_ext}use antilia_widgets::crud::{{{column_filter}Columns, Crud, CrudState}};
use antilia_widgets::fields;
use antilia_widgets::table::{{Column, TableData}};
use bails::data::{{Filters, Identifiable, InRequest}};
use bails::{{Component, {component_ext}Container, DataPage, InState, Loaded, PageContext, lens, template}};
use bails_sqlx::records::{{Filtered, SqlCrud, Table, TableRecord, Values}};
use sqlx::{module}::{{{pool}, {row}}};
use sqlx::{};
",
            lit(table),
            page.row_uses()
        )
    }
}

/// The record of `page`, and its table: how it is read and, unless it is only listed, written.
fn record_items(page: &Page<'_>, rs: &mut String) {
    let driver = page.engine.driver();
    let pool = page.engine.pool();
    let row = page.engine.row();
    let record = &page.plan.type_name;
    let table = &page.relation.name;
    let _ = write!(
        rs,
        "
/// A row of the {} {}{}.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct {record} {{
",
        page.kind(),
        lit(table),
        page.relation
            .comment
            .as_deref()
            .map(|c| format!(": {}", one_line(c)))
            .unwrap_or_default()
    );
    if page.read_only {
        let _ = writeln!(
            rs,
            "    /// Its place in the list, which keys it.\n    pub {PLACE}: i64,"
        );
    }
    for f in &page.fields {
        let doc = match &f.column.comment {
            Some(comment) => one_line(comment),
            None => format!("The column {}.", lit(&f.column.name)),
        };
        let _ = writeln!(rs, "    /// {doc}");
        if f.secret {
            rs.push_str("    ///\n    /// A secret: written, but never read nor sent; `None` leaves it as it is.\n");
        }
        match f.mapping.rust {
            _ if f.secret => rs.push_str("    #[serde(skip)]\n"),
            RustType::Decimal => rs.push_str("    #[serde(with = \"rust_decimal::serde::str_option\")]\n"),
            RustType::Json => rs.push_str("    #[serde(with = \"crate::json_text\")]\n"),
            _ => {}
        }
        let _ = writeln!(rs, "    pub {}: {},", f.ident, f.field_type());
    }
    let zero_dates: Vec<String> = page.zero_dates().map(|f| lit(&f.column.name)).collect();
    let zero_ident = page.zero_ident();
    if !zero_dates.is_empty() {
        let _ = writeln!(
            rs,
            "    /// Its columns that held a zero date, which an edit that gives them no date leaves.\n    \
             #[serde(default)]\n    pub {zero_ident}: bails_sqlx::ZeroDates,"
        );
    }
    if page.keeps_odd() {
        let _ = writeln!(
            rs,
            "    /// Its columns that held a value of another type or form than theirs, which the cells show, and an\n    \
             /// edit leaves unless it changes them.\n    #[serde(default)]\n    pub {zero_ident}: bails_sqlx::OddValues,"
        );
    }
    rs.push_str("}\n");
    if page.read_only {
        list_items(page, rs);
        return;
    }

    // Its id.
    let id = if page.key.len() == 1 {
        let f = &page.fields[page.key[0]];
        let value = f.key_value(&zero_ident);
        match (f.keyed(), f.edit == Edit::Check) {
            (true, _) => value,
            (false, true) => format!("Some(bails_sqlx::records::SingleKey({value}))"),
            (false, false) => format!("{value}.map(bails_sqlx::records::SingleKey)"),
        }
    } else {
        let parts: Vec<String> = page
            .key_fields()
            .map(|f| format!("{}?", f.key_value(&zero_ident)))
            .collect();
        format!("Some(bails_sqlx::records::CompositeKey(({})))", parts.join(", "))
    };
    let _ = write!(
        rs,
        "
impl Identifiable for {record} {{
    type Id = {};

    fn id(&self) -> Option<Self::Id> {{
        {id}
    }}
}}

impl FromRow<'_, {row}> for {record} {{
    fn from_row(row: &{row}) -> Result<Self, sqlx::Error> {{
{}        Ok(Self {{
",
        page.id_type(),
        page.odd()
    );
    for f in &page.fields {
        let _ = writeln!(rs, "            {}: {},", f.ident, f.read());
    }
    if page.keeps_odd() {
        let _ = writeln!(rs, "            {zero_ident}: odd,");
    }
    if !zero_dates.is_empty() {
        let _ = writeln!(
            rs,
            "            {zero_ident}: bails_sqlx::ZeroDates::of(row, &[{}])?,",
            zero_dates.join(", ")
        );
    }
    let _ = write!(
        rs,
        "        }})
    }}
}}

impl TableRecord<sqlx::{driver}> for {record} {{
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::{driver}>) {{
"
    );
    let written: Vec<&Field<'_>> = page.written().collect();
    if written.is_empty() {
        rs.push_str("        let _ = values;\n");
    } else {
        rs.push_str("        values");
        for f in &written {
            let borrow = if f.copied() { "" } else { "&" };
            if f.secret {
                let _ = write!(
                    rs,
                    "\n            .add_unless(self.{0}.is_none(), {borrow}self.{0})",
                    f.ident
                );
            } else if page.keeps_odd() {
                let value = if f.refers.is_some() {
                    format!("self.{0}.as_ref().map(|{0}| {borrow}{0}.id)", f.ident)
                } else if let Some(counted) = f.counted() {
                    format!("self.{0}.map(|{0}| {counted}.count(&{0}))", f.ident)
                } else {
                    format!("{borrow}self.{}", f.ident)
                };
                let _ = write!(
                    rs,
                    "\n            .add_unless(self.{zero_ident}.keeps({}, {}), {value})",
                    lit(&f.column.name),
                    f.compared()
                );
            } else if f.refers.is_some() {
                let _ = write!(
                    rs,
                    "\n            .add(self.{0}.as_ref().map(|{0}| {borrow}{0}.id))",
                    f.ident
                );
            } else if let Some(unlisted) = &f.unlisted {
                let _ = write!(
                    rs,
                    "\n            .add_unless(self.{0} == Some({1}::{unlisted}), self.{0})",
                    f.ident, f.rust
                );
            } else if f.may_be_zero() {
                let _ = write!(
                    rs,
                    "\n            .add_unless(self.{0}.is_none() && self.{zero_ident}.contains({1}), self.{0})",
                    f.ident,
                    lit(&f.column.name)
                );
            } else {
                let _ = write!(rs, "\n            .add({borrow}self.{})", f.ident);
            }
        }
        rs.push_str(";\n");
    }
    rs.push_str("    }\n}\n");

    // Its table.
    let _ = write!(
        rs,
        "
/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::{driver}, {record}>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: {pool}) -> Records {{
    let table = Table::new({})
",
        lit(&page.sql_name())
    );
    let key_columns: Vec<String> = page.key_fields().map(|f| lit(&f.sql())).collect();
    if page.generated_key {
        let _ = writeln!(rs, "        .key({})", key_columns[0]);
    } else {
        let _ = writeln!(rs, "        .written_key([{}])", key_columns.join(", "));
    }
    rs.push_str("        .without_version()\n");
    let names = |fields: Vec<&Field<'_>>| fields.iter().map(|f| lit(&f.sql())).collect::<Vec<_>>().join(", ");
    let _ = writeln!(rs, "        .columns([{}])", names(written.clone()));
    let secrets: Vec<&Field<'_>> = written.iter().copied().filter(|f| f.secret).collect();
    if !secrets.is_empty() {
        let _ = writeln!(rs, "        .unlogged([{}])", names(secrets));
    }
    for f in &page.fields {
        if let Some(refers) = &f.refers {
            let _ = writeln!(
                rs,
                "        .join(\n            bails_sqlx::records::Join::new({}, {}, {})\n                .key({})\n                .read_as({})\n                .read_when(|_| crate::access::reads({})),\n        )",
                lit(&f.sql()),
                lit(&refers.table),
                lit(&refers.label),
                lit(&refers.key),
                lit(&refers.read_as),
                lit(&route(&refers.module))
            );
        }
    }
    constraints(page, rs);
    searched_sorted_filtered(page, rs);
    rs.truncate(rs.trim_end().len());
    rs.push_str(";\n    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)\n}\n");
}

/// The struct of the template of `page`.
fn view_rs(page: &Page<'_>, rs: &mut String) {
    let _ = write!(
        rs,
        "
#[template({})]
struct View;
",
        lit(&format!("{}.html", page.template_name()))
    );
}

/// The constant of the records of `page` that a request has.
fn requested_rs(page: &Page<'_>, rs: &mut String) {
    rs.push_str(if page.read_only {
        "
/// The rows of the request, which the application puts into its extensions; the panel only lists them.
pub const RECORDS: ReadOnly<InRequest<Records>> = ReadOnly(InRequest::new());
"
    } else {
        "
/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();
"
    });
}

/// The page of `page`: its state, what it loads, and its panels.
fn page_items(page: &Page<'_>, rs: &mut String) {
    if page.read_only {
        list_page_items(page, rs);
        return;
    }
    let record = &page.plan.type_name;
    let shared = page.shared;
    let [mut states, mut asked, mut panels] = [const { String::new() }; 3];
    let [mut rows, mut loads, mut none] = groups_loaded(page, None);
    let no_groups = none.replace("            ", "                ");
    if page.scoped().next().is_some() {
        states.push_str(
            "    /// The row whose rows a page of a row's details lists, by its key as text, once its records gave it.
    pub master: Option<bails::data::Reference<String>>,\n",
        );
    }
    for picker in &page.pickers {
        let Picker {
            field,
            id,
            module,
            record,
            route,
            panel,
            ..
        } = picker;
        let _ = writeln!(
            states,
            "    /// The state of the panel that picks the rows {} is narrowed to.\n    pub {id}: CrudState<{record}, Filters>,",
            lit(field)
        );
        let _ = writeln!(
            rows,
            "    /// The rows to narrow {} to, while the user picks them.\n    pub {id}: TableData<{record}>,",
            lit(field)
        );
        let _ = writeln!(
            loads,
            "            {id}: if state.{id}.is_picking() && {shared}::access::reads({}) {{
                state.{id}.rows(&{module}::RECORDS, PER_PAGE, cx).await?
            }} else {{
                TableData::default()
            }},",
            lit(route)
        );
        let others: String = page
            .pickers
            .iter()
            .filter(|other| other.id != *id)
            .map(|other| format!("                {}: TableData::default(),\n", other.id))
            .collect();
        let _ = writeln!(
            asked,
            "        if target.segments().next() == Some({id_lit}) && state.{id}.is_picking() && {shared}::access::reads({route}) {{
            let {id} = state
                .{id}
                .rows_for_event(&{module}::RECORDS, PER_PAGE, \"{id}:pick:list\", target, cx)
                .await?;
            return Ok({id}.map(|{id}| Shown {{
                rows: TableData::default(),
                {id},
{no_groups}{others}            }}));
        }}",
            id_lit = lit(id),
            route = lit(route)
        );
        let _ = writeln!(none, "            {id}: TableData::default(),");
        panels.push_str(panel);
    }
    let _ = write!(
        rs,
        "
/// How many records a page of the list shows.
pub const PER_PAGE: u64 = {PER_PAGE};

/// What the page keeps between requests: the panel's state, never a page of records.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {{
    /// The panel's state.
    pub crud: CrudState<{record}, Filters>,
{states}}}

/// What the page loads for each request.
pub struct Shown {{
    /// The records of the page of the list shown.
    pub rows: TableData<{record}>,
{rows}}}

/// What the address of the page asks: the record it opens, if any, by its key as text.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Opened {{
    /// The key of the record the page opens.
    pub open: Option<String>,
}}

impl Opened {{
    /// The page that opens the record whose key is `key`.
    pub fn of(key: &impl ToString) -> Self {{
        Self {{
            open: Some(key.to_string()),
        }}
    }}
}}

/// The page of the table, at `{}`.
pub struct Page;

impl DataPage for Page {{
    type Params = Opened;
    type State = State;
    type Data = Shown;

    async fn init(opened: Opened, cx: &PageContext<'_>) -> bails::Result<State> {{
        let mut state = State::default();
        let key = opened.open.filter(|key| key.len() <= {shared}::MAX_KEY);
        if let Some(key) = key.and_then(|key| key.parse().ok()) {{
            state.crud.open(&RECORDS, &key, cx).await?;
        }}
        Ok(state)
    }}

    async fn load(state: &State, cx: &PageContext<'_>) -> bails::Result<Shown> {{
        Ok(Shown {{
            rows: state.crud.rows(&RECORDS, PER_PAGE, cx).await?,
{loads}        }})
    }}

    async fn load_for_event(
        state: &State,
        target: &bails::ComponentPath,
        cx: &PageContext<'_>,
    ) -> bails::Result<Option<Shown>> {{
{asked}        let rows = state.crud.rows_for_event(&RECORDS, PER_PAGE, \"crud\", target, cx).await?;
        Ok(rows.map(|rows| Shown {{
            rows,
{none}        }}))
    }}

    fn build(_page: &Loaded<State, Shown>) -> Box<dyn Component<Loaded<State, Shown>>> {{
        Box::new(View {{
            layout: {shared}::layout::layout(),
{}{panels}        }})
    }}
}}
",
        page.path(),
        panel(page, None),
    );
    rs.push_str(&charting_rs(page, None));
}

/// The function that names a record of `page`, if a column does.
fn label_rs(page: &Page<'_>, rs: &mut String) {
    let record = &page.plan.type_name;
    if let Some(label) = page.label {
        let _ = write!(
            rs,
            "
/// What names a record: its {}, as a reference to it shows it.
pub fn label(record: &{record}) -> String {{
    record.{}.as_deref().unwrap_or_default().trim().to_owned()
}}
",
            lit(&page.fields[label].column.name),
            page.fields[label].ident
        );
    }
}

/// What follows the page of `page`: the choices of yes and no, and the pages of the rows of a row it refers to.
fn rest_rs(page: &Page<'_>, rs: &mut String) {
    if page.edited().any(|f| f.edit == Edit::YesNo) {
        let _ = write!(
            rs,
            "
/// The value of a choice of yes, no or none.
fn yes_no(choice: &Option<bool>) -> String {{
    match choice {{
        Some(true) => \"yes\",
        Some(false) => \"no\",
        None => \"\",
    }}
    .to_owned()
}}

/// The label of a choice of yes, no or none, in the language of the request.
fn yes_no_label(choice: &Option<bool>) -> String {{
    {}::shown::Shown::shown(choice)
}}
",
            page.shared
        );
    }
    for f in page.scoped() {
        rs.push_str(&scoped_rs(page, f));
    }
}

/// The lines of the CRUD panel of `page`, as the field `crud` of its view: of every row; or, with `scoped`, of the
/// rows that refer to the row its page lists them of, whose form and filters leave that field out.
/// The constraints of the table of `page` that a save may break, with their columns, and the fields of the columns
/// named otherwise, so that the form says at them what the database refuses.
fn constraints(page: &Page<'_>, rs: &mut String) {
    for f in page.edited().filter(|f| f.ident != f.column.name) {
        let _ = writeln!(rs, "        .field({}, {})", lit(&f.sql()), lit(f.ident));
    }
    let relation = page.relation;
    let sqlite = page.engine == Engine::Sqlite;
    let mut told: Vec<(&str, &str, &[String])> = Vec::new();
    // SQLite tells the columns of a unique constraint itself, and nothing of a foreign key.
    if !sqlite {
        // Each partition has a primary key of its own, by another name.
        let named = page.typed_key() && relation.kind == crate::model::RelationKind::Table;
        let key = relation.primary_key.iter().filter(|_| named);
        told.extend(key.chain(&relation.uniques).map(|k| ("Unique", &*k.name, &*k.columns)));
        let keys = relation.foreign_keys.iter();
        told.extend(keys.map(|f| ("Reference", &*f.name, &*f.columns)));
    }
    for check in &relation.checks {
        told.push(("Check", &check.name, &check.columns));
        // The reader numbers a check of SQLite without a name, which SQLite tells by its condition.
        let condition = check
            .definition
            .strip_prefix("CHECK (")
            .and_then(|c| c.strip_suffix(')'));
        if let Some(condition) = condition.filter(|_| sqlite && check.name.starts_with("check_")) {
            told.push(("Check", condition.trim(), &check.columns));
        }
    }
    for (kind, name, columns) in told {
        let columns: Vec<String> = columns
            .iter()
            .filter_map(|column| page.edited().find(|f| &f.column.name == column))
            .map(|f| lit(&f.sql()))
            .collect();
        if !columns.is_empty() {
            let _ = writeln!(
                rs,
                "        .constraint(bails::data::Constraint::{kind}, {}, [{}])",
                lit(name),
                columns.join(", ")
            );
        }
    }
}

fn panel(page: &Page<'_>, scoped: Option<&Field<'_>>) -> String {
    let record = &page.plan.type_name;
    let mut rs = String::from(
        "            crud: Crud::new(RECORDS, InState(lens!(State => crud)), |page: &Loaded<State, Shown>| {
                &page.data().rows
            })
            .rows_per_page(PER_PAGE)
",
    );
    let _ = writeln!(
        rs,
        "            .permits(|write| {}{}::access::permits({}, write))",
        if page.unwritable.is_some() {
            "write != antilia_widgets::crud::Write::Create && "
        } else {
            ""
        },
        page.shared,
        lit(&page.rights_name())
    );
    views(page, scoped, &mut rs);
    if let Some(f) = scoped {
        let ident = f.ident;
        let refers = f.refers.as_ref().expect("a scoped field refers to a row");
        let _ = write!(
            rs,
            "            .detail_of({}::RECORDS, |page: &Loaded<State, Shown>| master(page))
            .on_new(|page: &Loaded<State, Shown>, record: &mut {record}| {{
                record.{ident} = master(page).map(|key| Reference::new({}, master_label(page)));
            }})
",
            page.at(&refers.module),
            if refers.keyed { "key" } else { "key.0" }
        );
    }
    if page.typed_key() {
        let ids: Vec<String> = page.key_fields().map(|f| lit(f.ident)).collect();
        let _ = writeln!(rs, "            .key_fields([{}])", ids.join(", "));
    }
    for detail in &page.details {
        if page.apart() {
            let _ = writeln!(
                rs,
                "            .row_action({}, antilia_widgets::font_awesome::LIST, |_, record: &{record}, cx| {{
                if let Some(key) = record.id() {{
                    {}::pages::open({}, &key, cx);
                }}
            }})",
                lit(&detail.action),
                page.shared,
                lit(&format!("{}/{}", route(&detail.module), detail.field))
            );
            continue;
        }
        let _ = writeln!(
            rs,
            "            .row_action({}, antilia_widgets::font_awesome::LIST, |_, record: &{record}, cx| {{
                if let Some(key) = record.id() {{
                    let _ = cx.redirect::<{1}::by_{2}::Page>({1}::by_{2}::Opened::of(&key));
                }}
            }})",
            lit(&detail.action),
            detail.module,
            detail.field
        );
    }
    for f in &page.fields {
        if let Some(refers) = &f.refers {
            if page.apart() {
                let _ = writeln!(
                    rs,
                    "            .table(|table| {{
                table.action({0}, |_, record: &{record}, cx| {{
                    if let Some(to) = &record.{1} {{
                        {2}::pages::open({3}, &to.id, cx);
                    }}
                }})
            }})",
                    lit(f.ident),
                    f.ident,
                    page.shared,
                    lit(&route(&refers.module))
                );
                continue;
            }
            let _ = writeln!(
                rs,
                "            .link_to::<{0}::Page, _, _, _>(\n                {1},\n                |record: &{record}| record.{2}.as_ref(),\n                {0}::Opened::of,\n            )",
                refers.module,
                lit(f.ident),
                f.ident
            );
        }
    }
    filters_and_columns(page, scoped, &mut rs);
    let mut form = String::new();
    for f in page.in_form() {
        if scoped.is_some_and(|scoped| scoped.ident == f.ident) {
            continue;
        }
        if f.only_shown() {
            let _ = writeln!(
                form,
                "                    {}: bails::Label::new(|record: &{record}| {}),",
                f.ident,
                f.shown_text(page.shared)
            );
            continue;
        }
        let lens = format!("lens!({record} => {})", f.ident);
        let widget = if f.secret {
            format!("bails::PasswordField::new({lens}).optional()")
        } else if let Some(refers) = &f.refers {
            format!(
                "antilia_widgets::Autocomplete::new(\n                        {lens},\n                        {},\n                    )",
                lookup(page, refers, 24)
            )
        } else {
            match f.edit {
                Edit::Amount | Edit::Number("decimal") => format!("bails::TextField::new({lens}).localized()"),
                Edit::Text | Edit::Number(_) => format!("bails::TextField::new({lens})"),
                Edit::Date => format!("antilia_widgets::DatePicker::new({lens})"),
                Edit::Moment => format!(
                    "antilia_widgets::ZonedDatePicker::new({lens}, |_: &{record}| {}::zone())",
                    page.shared
                ),
                Edit::Json => format!("bails::TextArea::new({lens})"),
                Edit::Check => format!("bails::CheckBox::new({lens})"),
                Edit::YesNo => format!(
                    "antilia_widgets::Dropdown::new({lens}, |_: &{record}| vec![None, Some(true), Some(false)])\n                        .renderer((yes_no, yes_no_label))"
                ),
                Edit::Choice => format!(
                    "antilia_widgets::Dropdown::new({lens}, |{held}| {rust}::choices({choices}))\n                        .renderer(({rust}::choice_name, {rust}::choice_name))",
                    rust = page.at(&f.rust),
                    held = match f.unlisted {
                        Some(_) => format!("record: &{record}"),
                        None => format!("_: &{record}"),
                    },
                    choices = match f.unlisted {
                        Some(_) => format!("record.{}", f.ident),
                        None => String::new(),
                    },
                ),
            }
        };
        let validators: String = f
            .validators
            .iter()
            .map(|validator| format!("\n                        .validator({validator})"))
            .collect();
        let drawn = match (f.drawn_as_field(), f.validators.is_empty()) {
            (false, _) => "",
            (true, true) => ".drawn_as_field()",
            (true, false) => "\n                        .drawn_as_field()",
        };
        let (required, unless) = if f.required_secret() {
            let rule = format!("\n                        .required_when(|record: &{record}| record.id().is_none())");
            ("", rule)
        } else if f.secret || !f.required() {
            ("", String::new())
        } else if page.zero_dates().any(|zero| zero.ident == f.ident) {
            let rule = format!(
                "\n                        .required_when(|record: &{record}| !record.{}.contains({}))",
                page.zero_ident(),
                lit(&f.column.name)
            );
            ("", rule)
        } else {
            (".required()", String::new())
        };
        let _ = writeln!(
            form,
            "                    {}: {widget}{required}{validators}{drawn}{unless},",
            f.ident
        );
    }
    if form.is_empty() {
        rs.push_str("                form: Container::empty(),\n");
    } else {
        let _ = write!(
            rs,
            "                form: Container::new(view::crud::Form {{\n{form}                }}),\n"
        );
    }
    let describe = if page.label.is_some() {
        "label".to_owned()
    } else {
        format!("|record: &{record}| record.id().map(|id| id.to_string()).unwrap_or_default()")
    };
    let _ = writeln!(rs, "            }})\n            .describe({describe}),");
    rs
}

/// The module of the page of `page`'s rows whose field `f` refers to one row of another table: a detail panel of that
/// row, whose records a scope keeps to it and whose new records refer to it.
fn scoped_rs(page: &Page<'_>, f: &Field<'_>) -> String {
    let driver = page.engine.driver();
    let pool = page.engine.pool();
    let record = &page.plan.type_name;
    let refers = f.refers.as_ref().expect("a scoped field refers to a row");
    let (ident, column, shared) = (f.ident, &f.column.name, page.shared);
    let (rust, master, id_type) = (page.at(&f.rust), page.at(&refers.module), page.at(&refers.id));
    let scope_value = if refers.keyed {
        format!("Master::key::<{rust}>")
    } else {
        format!("|cx: &PageContext<'_>| Master::key::<{id_type}>(cx).map(|key| key.0)")
    };
    let pickers: String = page
        .pickers
        .iter()
        .map(|picker| format!("            {}: TableData::default(),\n", picker.id))
        .collect();
    let [_, groups, no_groups] = groups_loaded(page, Some((f, &master)));
    let module = format!(
        "
/// The page of the rows of the {kind} {table} whose column {column_lit} refers to one row of {referred}: a detail of it,
/// at `{path}/{ident}?of=<key>`.
pub mod by_{ident} {{
use bails::Label;
use bails::data::{{DataProvider, Master, Reference}};

use super::*;

/// Names the records of the rows of one row of {referred}.
pub struct Scoped;

/// The records of the table that refer to the row the request's master is.
pub type Records = SqlCrud<bails_sqlx::{driver}, {record}, Scoped>;

/// The [`Records`] of the table in the database of `pool`, kept to the row of the request's master.
pub fn records(pool: {pool}) -> Records {{
    super::records(pool).named::<Scoped>().scope({column_lit}, {scope_value})
}}

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

#[template({template})]
struct View;

/// What the address of the page asks: the row whose rows it lists, by its key as text.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Opened {{
    /// The key of the row.
    pub of: Option<String>,
}}

impl Opened {{
    /// The page of the rows of the row whose key is `key`.
    pub fn of(key: &impl ToString) -> Self {{
        Self {{
            of: Some(key.to_string()),
        }}
    }}
}}

/// The id of the row whose rows the page of `state` lists.
fn master(state: &State) -> Option<{id_type}> {{
    state.master.as_ref().and_then(|master| master.id.parse().ok())
}}

/// What names that row.
fn master_label(state: &State) -> String {{
    state.master.as_ref().map(|master| master.label.clone()).unwrap_or_default()
}}

/// The page of the rows of a row of {referred}.
pub struct Page;

impl DataPage for Page {{
    type Params = Opened;
    type State = State;
    type Data = Shown;

    async fn init(opened: Opened, cx: &PageContext<'_>) -> bails::Result<State> {{
        let mut state = State::default();
        if let Some(of) = opened.of.filter(|key| key.len() <= {shared}::MAX_KEY)
            && let Ok(key) = of.parse::<{id_type}>()
            && let Some(row) = {master}::RECORDS.row(&key, cx).await?
        {{
            // Who may not read the row sees its key.
            let label = if {shared}::access::reads({route}) {{ {master}::label(&row) }} else {{ of.clone() }};
            state.master = Some(Reference::new(of, label));
        }}
        Ok(state)
    }}

    async fn load(state: &State, cx: &PageContext<'_>) -> bails::Result<Shown> {{
        let key = master(state);
        Ok(Shown {{
            rows: state
                .crud
                .detail_rows(&RECORDS, PER_PAGE, &{master}::RECORDS, key.as_ref(), cx)
                .await?,
{groups}{pickers}        }})
    }}

    async fn load_for_event(
        state: &State,
        target: &bails::ComponentPath,
        cx: &PageContext<'_>,
    ) -> bails::Result<Option<Shown>> {{
        let key = master(state);
        let rows = state
            .crud
            .detail_rows_for_event(
                &RECORDS,
                PER_PAGE,
                &{master}::RECORDS,
                key.as_ref(),
                \"crud\",
                target,
                cx,
            )
            .await?;
        Ok(rows.map(|rows| Shown {{
            rows,
{no_groups}{pickers}        }}))
    }}

    fn build(_page: &Loaded<State, Shown>) -> Box<dyn Component<Loaded<State, Shown>>> {{
        Box::new(View {{
            layout: {shared}::layout::layout(),
            master: Label::new(|page: &Loaded<State, Shown>| master_label(page)),
{panel}        }})
    }}
}}
{charting}}}
",
        kind = page.kind(),
        table = lit(&page.relation.name),
        column_lit = lit(column),
        referred = lit(&refers.table),
        route = lit(&route(&refers.module)),
        path = page.path(),
        template = lit(&format!("{}-{ident}.html", page.template_name())),
        panel = panel(page, Some(f)),
        charting = charting_rs(page, Some(f)),
    );
    // The module's body, a level in.
    let lines: Vec<&str> = module.lines().collect();
    let open = lines
        .iter()
        .position(|line| line.starts_with("pub mod by_"))
        .expect("the module opens");
    let mut rs = String::new();
    for (n, line) in lines.iter().enumerate() {
        if n > open && n + 1 < lines.len() && !line.is_empty() {
            rs.push_str("    ");
        }
        rs.push_str(line);
        rs.push('\n');
    }
    rs
}

/// The lines of a [`Table`] of `page` that name the columns its search looks in, its sorts and its filters.
fn searched_sorted_filtered(page: &Page<'_>, rs: &mut String) {
    let searched: Vec<String> = page
        .fields
        .iter()
        .filter(|f| f.mapping.rust == RustType::Text && !f.only_shown() && !f.secret)
        .map(|f| lit(&f.sql()))
        .collect();
    let _ = writeln!(rs, "        .searched([{}])", searched.join(", "));
    for f in &page.fields {
        if let Some(shown) = f.mapping.shown {
            let _ = writeln!(
                rs,
                "        .shown({}, bails_sqlx::records::ShownAs::{}, {})",
                lit(&f.sql()),
                shown.name(),
                lit(&f.shown_as())
            );
        }
        if f.sorted() {
            let column = f
                .refers
                .as_ref()
                .map_or_else(|| f.sql(), |refers| refers.read_as.clone());
            let _ = writeln!(rs, "        .sort({}, {})", lit(f.ident), lit(&column));
        }
    }
    for f in &page.fields {
        if let Some((kind, _)) = f.filtered() {
            let _ = writeln!(
                rs,
                "        .filter({}, {}, Filtered::{kind})",
                lit(f.ident),
                lit(&f.sql())
            );
        }
        if let Some(counted) = f.counted() {
            let _ = writeln!(rs, "        .counted({}, {counted})", lit(&f.sql()));
        }
    }
}

/// How many facets of a panel are open from the start; a closed one counts nothing.
const OPEN_FACETS: usize = 5;

/// The field's facet in the panel of `page`, if it has one there; a key has a value of its own in each row.
fn facet_of(page: &Page<'_>, f: &Field<'_>) -> Option<&'static str> {
    let is_key = matches!(page.key.as_slice(), [key] if page.fields[*key].ident == f.ident);
    f.facet().filter(|_| !is_key)
}

/// The lines of the CRUD panel of `page` that add its facets and its column filters, each captioned by the text whose
/// key `key` makes of its field's; with `picks`, the facet of a reference to a large table opens the page's picker.
fn narrowing(page: &Page<'_>, scoped: Option<&Field<'_>>, key: &dyn Fn(&str) -> String, picks: bool, rs: &mut String) {
    let mut facets = 0;
    let mut filters = 0;
    for f in &page.fields {
        let Some((_, filter)) = f.filtered() else { continue };
        if scoped.is_some_and(|scoped| scoped.ident == f.ident) {
            continue;
        }
        let (name, caption) = (lit(f.ident), lit(&key(f.ident)));
        if let Some(kind) = facet_of(page, f) {
            facets += 1;
            let mut facet = format!("antilia_widgets::crud::Facet::{kind}({name}, {caption})");
            if facets > OPEN_FACETS {
                facet.push_str(".collapsed()");
            }
            match page.pickers.iter().find(|picker| picks && picker.field == f.ident) {
                Some(picker) => {
                    let _ = writeln!(
                        rs,
                        "            .facet({}::access::picked(\n                {facet},\n                {name},\n                {},\n            ))",
                        page.shared,
                        lit(&picker.route)
                    );
                }
                None => {
                    let _ = writeln!(rs, "            .facet({facet})");
                }
            }
            continue;
        }
        filters += 1;
        if let Some(refers) = &f.refers {
            let _ = writeln!(
                rs,
                "            .filter(ColumnFilter::refers(\n                {name},\n                {caption},\n                {},\n            ))",
                lookup(page, refers, 16)
            );
        } else if filter == "values" {
            let _ = writeln!(
                rs,
                "            .filter(ColumnFilter::values({name}, {caption}, {}::ALL.map(|value| (value.name(), value.name()))))",
                page.at(&f.rust)
            );
        } else {
            let _ = writeln!(rs, "            .filter(ColumnFilter::{filter}({name}, {caption}))");
        }
    }
    // A panel with facets shows its filters among them.
    if filters > 0 && facets == 0 {
        rs.push_str("            .collapsible_filters()\n");
    }
}

/// The columns of a panel of `page`'s rows, of the type `record`, each headed by the text whose key `key` makes of its
/// field's; with `exports`, the panel has exports.
fn columns(page: &Page<'_>, record: &str, key: &dyn Fn(&str) -> String, exports: bool, rs: &mut String) {
    let odd = page.keeps_odd().then(|| page.zero_ident());
    for f in page.listed() {
        let mut column = format!("Column::new(fields!({record}: {}))", f.ident);
        let header = key(f.ident);
        if header != f.ident {
            let _ = write!(column, "\n                        .header({})", lit(&header));
        }
        if let Some(text) = f.cell(odd.as_deref(), page.shared) {
            let _ = write!(column, "\n                        .shown(|record: &{record}| {text})");
        }
        if let Some(value) = f.exported(odd.as_deref(), page.shared).filter(|_| exports) {
            let _ = write!(column, "\n                        .export(|record: &{record}| {value})");
        }
        if f.sorted() {
            let _ = write!(column, "\n                        .sortable({})", lit(f.ident));
        }
        let _ = writeln!(
            rs,
            "                    {}: {column}\n                        .hideable()\n                        .movable(),",
            f.ident
        );
    }
}

/// The lines of the CRUD panel of `page` that add its JSON rows, its exports, its facets and its column filters, then
/// its view and its columns, open.
fn filters_and_columns(page: &Page<'_>, scoped: Option<&Field<'_>>, rs: &mut String) {
    rs.push_str("            .json_rows(|rows| rows)\n");
    let file = &page.plan.module;
    let _ = writeln!(
        rs,
        "            .table(|table| {{
                table
                    .export(antilia_widgets::table::Export::csv(RECORDS).file_name({}))
                    .export(antilia_widgets::table::Export::xlsx(RECORDS).file_name({}))
            }})",
        lit(&format!("{file}.csv")),
        lit(&format!("{file}.xlsx"))
    );
    narrowing(page, scoped, &str::to_owned, true, rs);
    charts(page, scoped, rs);
    rs.push_str(
        "            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
",
    );
    columns(page, &page.plan.type_name, &str::to_owned, true, rs);
    rs.push_str("                }),\n");
}

/// What follows the record of `page`, whose rows are only listed: how it reads and lists it.
fn list_items(page: &Page<'_>, rs: &mut String) {
    let driver = page.engine.driver();
    let pool = page.engine.pool();
    let row = page.engine.row();
    let record = &page.plan.type_name;
    let _ = write!(
        rs,
        "
impl Keyed for {record} {{
    type Key = i64;

    fn key(&self) -> i64 {{
        self.{PLACE}
    }}
}}

impl FromRow<'_, {row}> for {record} {{
    fn from_row(row: &{row}) -> Result<Self, sqlx::Error> {{
{}        Ok(Self {{
            {PLACE}: row.try_get(bails_sqlx::records::PLACE)?,
",
        page.odd()
    );
    for f in &page.fields {
        let _ = writeln!(rs, "            {}: {},", f.ident, f.read());
    }
    if page.keeps_odd() {
        let _ = writeln!(rs, "            {}: odd,", page.zero_ident());
    }
    let _ = write!(
        rs,
        "        }})
    }}
}}

/// The rows of the {kind}, which are only listed: searched, filtered and sorted, each keyed by its place.
pub type Records = SqlList<bails_sqlx::{driver}, {record}>;

/// The [`Records`] of the {kind} in the database of `pool`.
pub fn records(pool: {pool}) -> Records {{
    let table = Table::new({})
",
        lit(&page.sql_name()),
        kind = page.kind(),
    );
    searched_sorted_filtered(page, rs);
    rs.truncate(rs.trim_end().len());
    let placed: Vec<String> = page
        .fields
        .iter()
        .filter(|f| f.sorted())
        .map(|f| lit(&f.sql()))
        .collect();
    let _ = write!(
        rs,
        ";
    SqlList::new(pool, table).placed_by([{}])
}}
",
        placed.join(", ")
    );
}

/// The chart and the groups of the list of `page`, or of that of its rows that refer by `scoped` to one row, if a
/// column groups them.
fn charts(page: &Page<'_>, scoped: Option<&Field<'_>>, rs: &mut String) {
    if page.grouping(scoped).is_empty() {
        return;
    }
    for tab in ["chart", "grouped"] {
        let _ = writeln!(
            rs,
            "            .{tab}(charting(), |page: &Loaded<State, Shown>| &page.data().groups)"
        );
    }
}

/// The function that says what [`charts`] group by, and the amounts whose sum and average they show.
fn charting_rs(page: &Page<'_>, scoped: Option<&Field<'_>>) -> String {
    let mut calls = page.grouping(scoped);
    if calls.is_empty() {
        return String::new();
    }
    let amounts = page.fields.iter().filter(|f| f.summed() && !page.is_keyed_by(f));
    calls.extend(amounts.map(|f| format!(".number({0}, {0})", lit(f.ident))));
    let calls: String = calls.iter().map(|call| format!("\n        {call}")).collect();
    format!(
        "
/// The columns the chart and the groups group the rows by, and the amounts they sum and average.
fn charting() -> antilia_widgets::crud::Charting {{
    antilia_widgets::crud::Charting::new(){calls}
}}
"
    )
}

/// The lines of the page of `page`, or of that of its rows that refer by `scoped` to one row, that keep the groups of
/// its panel: the field of what it loads, how that is read, and none of them for an event that needs none.
fn groups_loaded(page: &Page<'_>, scoped: Option<(&Field<'_>, &str)>) -> [String; 3] {
    if !page.has_groups() {
        return Default::default();
    }
    let read = match scoped {
        _ if page.grouping(scoped.map(|(f, _)| f)).is_empty() => "bails::data::Groups::default()".to_owned(),
        Some((_, master)) => {
            format!("state.crud.detail_groups(&RECORDS, &{master}::RECORDS, key.as_ref(), cx).await?")
        }
        None => "state.crud.groups(&RECORDS, cx).await?".to_owned(),
    };
    [
        "    /// The groups of the panel's chart, or of its rows, while it shows them.\n    pub groups: bails::data::Groups,\n"
            .to_owned(),
        format!("            groups: {read},\n"),
        "            groups: bails::data::Groups::default(),\n".to_owned(),
    ]
}

/// The views users save of the list of `page`, or of that of its rows that refer by `scoped` to one row, if they may.
fn views(page: &Page<'_>, scoped: Option<&Field<'_>>, rs: &mut String) {
    if !page.views {
        return;
    }
    let route = match scoped {
        Some(f) => format!("{}/{}", page.path(), f.ident),
        None => page.path(),
    };
    let _ = writeln!(
        rs,
        "            .views({}::views::of({}, {}))",
        page.shared,
        lit(&route),
        lit(&page.rights_name())
    );
}

/// The page of `page`, whose rows are only listed.
fn list_page_items(page: &Page<'_>, rs: &mut String) {
    let record = &page.plan.type_name;
    let [field, groups, none] = groups_loaded(page, None);
    let _ = write!(
        rs,
        "
/// How many rows a page of the list shows.
pub const PER_PAGE: u64 = {PER_PAGE};

/// What the page keeps between requests: the panel's state, never a page of rows.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {{
    /// The panel's state.
    pub crud: CrudState<{record}, Filters>,
}}

/// What the page loads for each request.
pub struct Shown {{
    /// The rows of the page of the list shown.
    pub rows: TableData<{record}>,
{field}}}

/// The page of the {kind}, at `{}`.
pub struct Page;

impl DataPage for Page {{
    type Params = ();
    type State = State;
    type Data = Shown;

    async fn init((): (), _cx: &PageContext<'_>) -> bails::Result<State> {{
        Ok(State::default())
    }}

    async fn load(state: &State, cx: &PageContext<'_>) -> bails::Result<Shown> {{
        Ok(Shown {{
            rows: state.crud.rows(&RECORDS, PER_PAGE, cx).await?,
{groups}        }})
    }}

    async fn load_for_event(
        state: &State,
        target: &bails::ComponentPath,
        cx: &PageContext<'_>,
    ) -> bails::Result<Option<Shown>> {{
        let rows = state.crud.rows_for_event(&RECORDS, PER_PAGE, \"crud\", target, cx).await?;
        Ok(rows.map(|rows| Shown {{
            rows,
{none}        }}))
    }}

    fn build(_page: &Loaded<State, Shown>) -> Box<dyn Component<Loaded<State, Shown>>> {{
        Box::new(View {{
            layout: {}::layout::layout(),
            crud: Crud::new(RECORDS, InState(lens!(State => crud)), |page: &Loaded<State, Shown>| {{
                &page.data().rows
            }})
            .rows_per_page(PER_PAGE)
",
        page.path(),
        page.shared,
        kind = page.kind(),
    );
    views(page, None, rs);
    filters_and_columns(page, None, rs);
    rs.push_str("            }),\n        })\n    }\n}\n");
    rs.push_str(&charting_rs(page, None));
}

/// `text` escaped for HTML.
fn escaped(text: &str) -> String {
    text.replace(BIDI, "")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `text` as the value of a message of Fluent: on one line, without its placeables' braces; quoted when nothing else
/// is left of it, since Fluent refuses a message without a value.
fn fluent(text: &str) -> String {
    let value = one_line(&text.replace(['{', '}'], ""));
    if value.is_empty() {
        format!("{{ \"{}\" }}", one_line(text))
    } else {
        value
    }
}

/// The characters that change the direction of the text after them, which rustc refuses in a comment or a literal.
const BIDI: [char; 9] = [
    '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
];

/// `text` on one line, without its [`BIDI`] characters.
fn one_line(text: &str) -> String {
    text.replace(BIDI, "").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The line of the column of `f` in a page's HTML, whose cell links to the row a reference is to when it is `linked`.
fn cell(f: &Field<'_>, linked: bool) -> String {
    let ident = f.ident;
    if f.refers.is_none() {
        let class = f.class().map(|c| format!(" class=\"{c}\"")).unwrap_or_default();
        format!("    <td bails:id=\"{ident}\"{class}>{{{{{ident}}}}}</td>\n")
    } else if linked {
        format!("    <td bails:id=\"{ident}\"><a data-dt-action=\"{ident}\">{{{{{ident}.label}}}}</a></td>\n")
    } else {
        format!("    <td bails:id=\"{ident}\">{{{{{ident}.label}}}}</td>\n")
    }
}

/// The template of the page of `page`: of every row, or, with `scoped`, of the rows that refer to one row, which its
/// heading names and whose form leaves that field out.
fn table_html(page: &Page<'_>, scoped: Option<&Field<'_>>) -> String {
    let title = escaped(&caption(&page.relation.name));
    let master = if scoped.is_some() {
        "<h2 bails:id=\"master\">Row</h2>\n"
    } else {
        ""
    };
    let comment = page
        .relation
        .comment
        .as_deref()
        .and_then(help)
        .map_or_else(String::new, |text| {
            format!(
                "<p class=\"admin-comment\"><bails:message key=\"page-comment\">{}</bails:message></p>\n",
                escaped(&text)
            )
        });
    let layout = if page.apart() { crates::LAYOUT } else { "../layout.html" };
    let mut html = format!(
        "<!DOCTYPE html>
<html>
<head>
<bails:head><title><bails:message key=\"page-title\">{title}</bails:message></title></bails:head>
</head>
<body>
<bails:extend layout=\"{layout}\">
<h1><bails:message key=\"page-title\">{title}</bails:message></h1>
{comment}{master}<div bails:id=\"crud\">
  <table bails:id=\"columns\">
"
    );
    for f in page.listed() {
        html.push_str(&cell(f, true));
    }
    if page.read_only {
        html.push_str("  </table>\n</div>\n</bails:extend>\n</body>\n</html>\n");
        return html;
    }
    html.push_str("  </table>\n  <div bails:id=\"form\" class=\"admin-form\">\n");
    for f in page.in_form() {
        if scoped.is_some_and(|scoped| scoped.ident == f.ident) {
            continue;
        }
        let ident = f.ident;
        let label = format!(
            "<bails:message key=\"{ident}\">{}</bails:message>",
            escaped(&caption(&f.column.name))
        );
        let mut texts: Vec<String> = Vec::new();
        if let Some(text) = f.column.comment.as_deref().and_then(help) {
            texts.push(format!(
                "<bails:message key=\"{ident}-help\">{}</bails:message>",
                escaped(&text)
            ));
        }
        if f.secret {
            let text = TEXTS[0][APP_TEXTS.len() - 1];
            texts.push(format!("<bails:message key=\"secret-kept\">{text}</bails:message>"));
        }
        let (described, help) = if texts.is_empty() {
            (String::new(), String::new())
        } else {
            (
                format!(" aria-describedby=\"help-{ident}\""),
                format!(
                    "\n      <small id=\"help-{ident}\" class=\"help\">{}</small>",
                    texts.join(" ")
                ),
            )
        };
        let named = format!("bails:id=\"{ident}\"");
        if f.only_shown() {
            let _ = writeln!(
                html,
                "    <div class=\"field\"><span>{label}</span>\n      <output {named}></output>{help}</div>"
            );
            continue;
        }
        let line = match f.edit {
            _ if f.secret => format!(
                "<label>{label}\n      <input type=\"password\" bails:id=\"{ident}\" autocomplete=\"new-password\"></label>"
            ),
            _ if f.refers.is_some() => {
                format!(
                    "<label bails:for=\"{ident}\">{label}</label>\n      <input type=\"text\" bails:id=\"{ident}\">"
                )
            }
            Edit::Text => format!("<label>{label}\n      <input type=\"text\" bails:id=\"{ident}\"></label>"),
            Edit::Number(mode) => {
                format!("<label>{label}\n      <input type=\"text\" bails:id=\"{ident}\" inputmode=\"{mode}\"></label>")
            }
            Edit::Amount => {
                format!(
                    "<label>{label}\n      <input type=\"text\" bails:id=\"{ident}\" inputmode=\"decimal\"></label>"
                )
            }
            Edit::Date => {
                format!(
                    "<label bails:for=\"{ident}\">{label}</label>\n      <input type=\"date\" bails:id=\"{ident}\">"
                )
            }
            Edit::Moment => format!(
                "<label bails:for=\"{ident}\">{label}</label>\n      <input type=\"datetime-local\" bails:id=\"{ident}\">"
            ),
            Edit::Json => {
                format!("<label>{label}\n      <textarea bails:id=\"{ident}\" rows=\"6\"></textarea></label>")
            }
            Edit::Check => format!("<label><input type=\"checkbox\" bails:id=\"{ident}\">\n      {label}</label>"),
            Edit::YesNo | Edit::Choice => {
                format!("<label bails:for=\"{ident}\">{label}</label>\n      <select bails:id=\"{ident}\"></select>")
            }
        };
        let class = if f.edit == Edit::Json && !f.secret {
            "field wide"
        } else {
            "field"
        };
        let line = line.replacen(&named, &format!("{named}{described}"), 1);
        let _ = writeln!(html, "    <div class=\"{class}\">{line}{help}</div>");
    }
    html.push_str("  </div>\n</div>\n");
    if scoped.is_none() {
        for picker in &page.pickers {
            html.push_str(&picker.html);
        }
    }
    html.push_str("</bails:extend>\n</body>\n</html>\n");
    html
}

/// The most characters of a comment of the database that a page shows.
const MAX_HELP: usize = 300;

/// `comment` as a page shows it, on one line and cut, unless it says nothing.
fn help(comment: &str) -> Option<String> {
    let mut text = one_line(comment);
    if let Some((end, _)) = text.char_indices().nth(MAX_HELP) {
        text.truncate(end);
        text.push('…');
    }
    (!text.is_empty()).then_some(text)
}

/// What the head of a file of texts in `language` adds: those of the database's names are English, or whatever the
/// names are.
fn to_translate(language: &str) -> &'static str {
    if language == LANGUAGES[0] { "" } else { ", to translate" }
}

/// The key of the caption of `schema` in the menu.
fn schema_key(schema: &SchemaPlan) -> String {
    format!("schema-{}", schema.module)
}

/// The captions of the menu and the home page in `language`, copies of the first one's.
fn menu_ftl(schemas: &[(&SchemaPlan, Vec<Page<'_>>)], language: &str) -> String {
    let mut ftl = format!(
        "# The captions of the menu and the home page: the schemas, and their tables{}.\n",
        to_translate(language)
    );
    for (schema, pages) in schemas.iter().filter(|(_, pages)| !pages.is_empty()) {
        let _ = writeln!(ftl, "\n{} = {}", schema_key(schema), fluent(&schema.schema));
        for page in pages {
            let _ = writeln!(ftl, "{} = {}", page.menu_key(), fluent(&caption(&page.relation.name)));
        }
    }
    ftl
}

/// The texts of the page of `page` in `language`, copies of the first one's.
fn table_ftl(page: &Page<'_>, language: &str) -> String {
    let mut ftl = format!(
        "# The texts of the page of the table {}{}.\n\npage-title = {}\n",
        one_line(&page.relation.name),
        to_translate(language),
        fluent(&caption(&page.relation.name))
    );
    if let Some(text) = page.relation.comment.as_deref().and_then(help) {
        let _ = writeln!(ftl, "page-comment = {}", fluent(&text));
    }
    let in_form: HashSet<&str> = page.in_form().map(|f| f.ident).collect();
    for f in &page.fields {
        let _ = writeln!(ftl, "{} = {}", f.ident, fluent(&caption(&f.column.name)));
        // What a message about the field calls it.
        if page.edited().any(|edited| edited.ident == f.ident) {
            let _ = writeln!(ftl, "{0}-label = {{ {0} }}", f.ident);
        }
        let text = f.column.comment.as_deref().and_then(help);
        if let Some(text) = text.filter(|_| in_form.contains(f.ident)) {
            let _ = writeln!(ftl, "{}-help = {}", f.ident, fluent(&text));
        }
    }
    for detail in &page.details {
        let _ = writeln!(ftl, "{} = {}", detail.action, fluent(&detail.caption));
    }
    for picker in &page.pickers {
        ftl.push_str(&picker.ftl);
    }
    ftl
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Action, DataType, EnumType, ForeignKey, Key, RelationKind, TypeKind};
    use crate::plan::plan;

    fn column(name: &str, type_name: &str, kind: TypeKind, not_null: bool) -> Column {
        Column {
            name: name.to_owned(),
            data_type: DataType {
                schema: if kind == TypeKind::Base { "pg_catalog" } else { "public" }.to_owned(),
                name: type_name.to_owned(),
                sql: type_name.to_owned(),
                kind,
            },
            not_null,
            default: None,
            generated_key: false,
            computed: false,
            comment: None,
            few_values: false,
            counted: None,
        }
    }

    fn relation(name: &str, kind: RelationKind, key: &[&str], columns: Vec<Column>) -> Relation {
        Relation {
            schema: "public".to_owned(),
            name: name.to_owned(),
            kind,
            comment: None,
            columns,
            primary_key: (!key.is_empty()).then(|| Key {
                name: format!("{name}_pkey"),
                columns: key.iter().map(|k| (*k).to_owned()).collect(),
            }),
            uniques: Vec::new(),
            foreign_keys: Vec::new(),
            checks: Vec::new(),
            large: false,
        }
    }

    /// A form refuses no text of a list that its database takes (#1807).
    #[test]
    fn a_list_of_texts_is_as_strict_as_the_database_at_most() {
        let page = |engine: Engine, check: &str| {
            let mut item = relation(
                "item",
                RelationKind::Table,
                &["id"],
                vec![
                    column("id", "int4", TypeKind::Base, true),
                    column("a", "text", TypeKind::Base, false),
                ],
            );
            item.checks.push(crate::model::Check {
                name: "item_a".to_owned(),
                definition: check.to_owned(),
                columns: vec!["a".to_owned()],
            });
            let database = Database {
                engine,
                schemas: vec!["public".to_owned()],
                relations: vec![item],
                domains: Vec::new(),
                enums: Vec::new(),
            };
            let project = write(&database, &plan(&database), &WriteOptions::default());
            let noted = project
                .notes
                .iter()
                .any(|n| n.message.starts_with("left to the database"));
            (project.files.values().cloned().collect::<String>(), noted)
        };
        let list = "CHECK (a IN ('x', 'y'))";
        for (engine, validator) in [
            (Engine::Postgres, "OneOf::new([\"x\", \"y\"]))"),
            (Engine::MySql, "OneOf::new([\"x\", \"y\"]).ignoring_case())"),
            (Engine::Sqlite, "OneOf::new([\"x\", \"y\"]).ignoring_case())"),
        ] {
            let (files, noted) = page(engine, list);
            assert!(files.contains(validator), "{engine:?}");
            assert!(!noted, "{engine:?}");
        }
        // As `char(2)` keeps it.
        let (files, noted) = page(Engine::Postgres, "CHECK (a = ANY (ARRAY['x '::bpchar, 'yy'::bpchar]))");
        assert!(!files.contains("OneOf::new"));
        assert!(noted, "the check is noted");
    }

    fn database() -> Database {
        let mut id = column("item_id", "int4", TypeKind::Base, true);
        id.generated_key = true;
        Database {
            engine: Engine::Postgres,
            schemas: vec!["public".to_owned(), "Sales".to_owned()],
            relations: vec![
                relation(
                    "item",
                    RelationKind::Table,
                    &["item_id"],
                    vec![
                        id,
                        column("name", "text", TypeKind::Base, true),
                        column("price", "numeric", TypeKind::Base, false),
                        column("kind", "item_kind", TypeKind::Enum, false),
                        column("active", "bool", TypeKind::Base, true),
                        column("checked", "bool", TypeKind::Base, false),
                        column("added", "date", TypeKind::Base, false),
                        column("seen", "timestamptz", TypeKind::Base, false),
                        column("data", "jsonb", TypeKind::Base, false),
                        column("Odd", "text", TypeKind::Base, false),
                    ],
                ),
                relation(
                    "Item",
                    RelationKind::Table,
                    &["id"],
                    vec![
                        column("id", "int4", TypeKind::Base, true),
                        column("Say <b>{hi}</b>", "text", TypeKind::Base, false),
                    ],
                ),
                relation(
                    "token",
                    RelationKind::Table,
                    &["id"],
                    vec![column("id", "uuid", TypeKind::Base, true)],
                ),
                relation(
                    "tag",
                    RelationKind::Table,
                    &["code"],
                    vec![column("code", "text", TypeKind::Base, true)],
                ),
                Relation {
                    schema: "Sales".to_owned(),
                    ..relation(
                        "tag",
                        RelationKind::Table,
                        &["code"],
                        vec![column("code", "text", TypeKind::Base, true)],
                    )
                },
                relation(
                    "item_list",
                    RelationKind::View,
                    &[],
                    vec![
                        column("name", "text", TypeKind::Base, false),
                        column("in_stock", "bool", TypeKind::Base, false),
                    ],
                ),
            ],
            domains: Vec::new(),
            enums: vec![EnumType {
                schema: "public".to_owned(),
                name: "item_kind".to_owned(),
                labels: ["small", "large"].map(str::to_owned).to_vec(),
                comment: None,
            }],
        }
    }

    fn project() -> Project {
        let database = database();
        let options = WriteOptions {
            name: "item-admin".to_owned(),
            bails: Source::Path("/src/bails".to_owned()),
            crates: None,
            ..WriteOptions::default()
        };
        write(&database, &plan(&database), &options)
    }

    #[test]
    fn a_foreign_key_is_a_reference_chosen_by_a_lookup_and_linked_to_its_row() {
        let mut id = column("item_id", "int4", TypeKind::Base, true);
        id.generated_key = true;
        let mut line_id = column("line_id", "int4", TypeKind::Base, true);
        line_id.generated_key = true;
        let foreign = |name: &str, column: &str, table: &str, target: &str| ForeignKey {
            name: name.to_owned(),
            columns: vec![column.to_owned()],
            target_schema: "public".to_owned(),
            target_table: table.to_owned(),
            target_columns: vec![target.to_owned()],
            on_delete: Action::NoAction,
            on_update: Action::NoAction,
        };
        let database = Database {
            engine: Engine::Postgres,
            schemas: vec!["public".to_owned()],
            relations: vec![
                relation(
                    "item",
                    RelationKind::Table,
                    &["item_id"],
                    vec![
                        id,
                        column("note", "text", TypeKind::Base, false),
                        column("title", "text", TypeKind::Base, true),
                    ],
                ),
                relation(
                    "counter",
                    RelationKind::Table,
                    &["counter_id"],
                    vec![column("counter_id", "int4", TypeKind::Base, true)],
                ),
                Relation {
                    foreign_keys: vec![
                        foreign("line_item_fkey", "item_id", "item", "item_id"),
                        foreign("line_counter_fkey", "counter_id", "counter", "counter_id"),
                    ],
                    ..relation(
                        "line",
                        RelationKind::Table,
                        &["line_id"],
                        vec![
                            line_id,
                            column("item_id", "int4", TypeKind::Base, true),
                            column("counter_id", "int4", TypeKind::Base, false),
                        ],
                    )
                },
            ],
            domains: Vec::new(),
            enums: Vec::new(),
        };
        let options = WriteOptions {
            name: "line-admin".to_owned(),
            bails: Source::Path("/src/bails".to_owned()),
            crates: None,
            ..WriteOptions::default()
        };
        let project = write(&database, &plan(&database), &options);
        let line = &project.files["src/public/line.rs"];
        for expected in [
            "pub item_id: Option<bails::data::Reference<i32>>,",
            "pub counter_id: Option<i32>,",
            "item_id: crate::reference(row.try_get(\"item_id\")?, row.try_get(\"bails_label_1\")?),",
            ".add(self.item_id.as_ref().map(|item_id| item_id.id))",
            "bails_sqlx::records::Join::new(\"item_id\", \"item\", \"title\")",
            ".read_as(\"bails_label_1\")",
            ".read_when(|_| crate::access::reads(\"/public/item\")),",
            ".sort(\"item_id\", \"bails_label_1\")",
            ".filter(\"item_id\", \"item_id\", Filtered::Reference)",
            ".filter(\"counter_id\", \"counter_id\", Filtered::Number)",
            "antilia_widgets::crud::Lookup::new(crate::public::item::RECORDS, crate::public::item::label)\n",
            ".read_when(|_| crate::access::reads(\"/public/item\")),",
            ".link_to::<crate::public::item::Page, _, _, _>(",
            "crate::public::item::Opened::of,",
            "antilia_widgets::Autocomplete::new(",
        ] {
            assert!(line.contains(expected), "{expected}\n{line}");
        }
        for expected in [
            "pub mod by_item_id {",
            "        super::records(pool).named::<Scoped>().scope(\"item_id\", Master::key::<i32>)",
            "            .detail_of(crate::public::item::RECORDS, |page: &Loaded<State, Shown>| master(page))",
            "                    record.item_id = master(page).map(|key| Reference::new(key, master_label(page)));",
            "            && let Some(row) = crate::public::item::RECORDS.row(&key, cx).await?",
        ] {
            assert!(line.contains(expected), "{expected}\n{line}");
        }
        let scoped = &line[line.find("pub mod by_item_id").expect("the page of an item's lines")..];
        assert!(!scoped.contains("item_id: antilia_widgets::Autocomplete"), "{scoped}");
        assert!(!scoped.contains("ColumnFilter::refers"), "{scoped}");
        assert!(!line.contains("pub refers: Option<String>"), "{line}");
        let item = &project.files["src/public/item.rs"];
        assert!(item.contains("record.title.as_deref()"), "{item}");
        assert!(
            item.contains(".row_action(\"public-line-item_id\", antilia_widgets::font_awesome::LIST,"),
            "{item}"
        );
        assert!(
            item.contains(
                "cx.redirect::<crate::public::line::by_item_id::Page>(crate::public::line::by_item_id::Opened::of(&key))"
            ),
            "{item}"
        );
        let lib = &project.files["src/lib.rs"];
        assert!(
            lib.contains(".mount::<public::line::by_item_id::Page>(\"/public/line/item_id\")"),
            "{lib}"
        );
        assert!(
            lib.contains(".extension(public::line::by_item_id::records(pool.clone()))"),
            "{lib}"
        );
        assert!(
            lib.contains(
                ".add_template(\"public-line-item_id\", \"en\", include_str!(\"../texts/en/public-line.ftl\"))"
            )
        );
        let scoped_html = &project.files["src/public/public-line-item_id.html"];
        assert!(
            scoped_html.contains("<h2 bails:id=\"master\">Row</h2>"),
            "{scoped_html}"
        );
        assert!(
            !scoped_html.contains("<input type=\"text\" bails:id=\"item_id\">"),
            "{scoped_html}"
        );
        assert!(project.files["texts/en/public-item.ftl"].contains("public-line-item_id = Line (Item id)\n"));
        assert!(!project.files["src/public/counter.rs"].contains("pub fn label"));
        let html = &project.files["src/public/public-line.html"];
        assert!(
            html.contains("<td bails:id=\"item_id\"><a data-dt-action=\"item_id\">{{item_id.label}}</a></td>"),
            "{html}"
        );
        assert!(html.contains("<td bails:id=\"counter_id\" class=\"number\">"), "{html}");
    }

    #[test]
    fn what_looks_like_a_secret_is_written_by_the_form_and_labels_lists_and_logs_no_row() {
        let text = |name: &str| column(name, "text", TypeKind::Base, false);
        let id = |name: &str| Column {
            generated_key: true,
            ..column(name, "int4", TypeKind::Base, true)
        };
        let foreign = |column: &str, table: &str, target: &str| ForeignKey {
            name: format!("{column}_fkey"),
            columns: vec![column.to_owned()],
            target_schema: "public".to_owned(),
            target_table: table.to_owned(),
            target_columns: vec![target.to_owned()],
            on_delete: Action::NoAction,
            on_update: Action::NoAction,
        };
        let member = relation(
            "member",
            RelationKind::Table,
            &["member_id"],
            vec![
                id("member_id"),
                column("password", "text", TypeKind::Base, true),
                Column {
                    default: Some("''".to_owned()),
                    ..column("salt", "text", TypeKind::Base, true)
                },
                text("nick"),
                column("secret_data", "jsonb", TypeKind::Base, false),
                column(
                    "recovery_codes",
                    "_text",
                    TypeKind::Array(Box::new(text("code").data_type)),
                    false,
                ),
                column("password_changed_at", "timestamptz", TypeKind::Base, false),
                column("has_passkey", "bool", TypeKind::Base, true),
                column("token_id", "int4", TypeKind::Base, false),
            ],
        );
        let session = relation("session", RelationKind::Table, &["token"], vec![text("token")]);
        let api_token = relation(
            "api_token",
            RelationKind::Table,
            &["id"],
            vec![id("id"), text("token"), text("purpose")],
        );
        let visit = Relation {
            foreign_keys: vec![
                foreign("session", "session", "token"),
                foreign("api_token", "api_token", "id"),
            ],
            ..relation(
                "visit",
                RelationKind::Table,
                &["visit_id"],
                vec![
                    id("visit_id"),
                    text("session"),
                    column("api_token", "int4", TypeKind::Base, false),
                ],
            )
        };
        let view = relation(
            "member_list",
            RelationKind::View,
            &[],
            vec![text("nick"), text("password")],
        );
        let database = Database {
            engine: Engine::Postgres,
            schemas: vec!["public".to_owned()],
            relations: vec![member, session, api_token, visit, view],
            domains: Vec::new(),
            enums: Vec::new(),
        };
        let mut options = WriteOptions {
            crates: None,
            ..WriteOptions::default()
        };
        let project = write(&database, &plan(&database), &options);
        let notes: Vec<String> = project
            .notes
            .iter()
            .filter(|note| note.message.contains("secret"))
            .map(|note| {
                format!(
                    "{}.{}: {}",
                    note.relation,
                    note.column.as_deref().unwrap_or_default(),
                    note.message
                )
            })
            .collect();
        let written = |name: &str| {
            format!(
                "{name}: looks like a secret: the form writes it, and no page shows it; --show public.{name} shows it"
            )
        };
        let left_out =
            |name: &str| format!("{name}: looks like a secret: the pages leave it out; --show public.{name} shows it");
        assert_eq!(
            notes,
            [
                written("member.password"),
                written("member.salt"),
                written("member.secret_data"),
                left_out("member.recovery_codes"),
                "session.: left out: its key column token looks like a secret; --show public.session.token writes its \
                 pages"
                    .to_owned(),
                written("api_token.token"),
                written("visit.session"),
                left_out("member_list.password"),
            ]
        );
        assert!(!project.notes.iter().any(|note| note.message.starts_with("shown, ")));

        let member = &project.files["src/public/member.rs"];
        for code in [
            "    #[serde(skip)]\n    pub password: Option<String>,\n",
            "    #[serde(skip)]\n    pub secret_data: Option<serde_json::Value>,\n",
            "            password: None,\n",
            "            .add_unless(self.password.is_none(), &self.password)\n",
            "        .unlogged([\"password\", \"salt\", \"secret_data\"])\n",
            "        .searched([\"nick\"])\n",
            "    record.nick.as_deref()",
            "                    password: bails::PasswordField::new(lens!(Member => password)).optional().drawn_as_field()\n                        .required_when(|record: &Member| record.id().is_none()),\n",
            "                    salt: bails::PasswordField::new(lens!(Member => salt)).optional().drawn_as_field(),\n",
            "password_changed_at: Column::new(",
            "has_passkey: Column::new(",
            "token_id: Column::new(",
        ] {
            assert!(member.contains(code), "{code}: {member}");
        }
        for code in [
            "fields!(Member: password)",
            "(\"password\", ",
            "recovery_codes",
            "json_text",
        ] {
            assert!(!member.contains(code), "{code}: {member}");
        }
        assert!(!project.files["src/lib.rs"].contains("mod json_text"));
        assert!(!project.files["src/public/member_list.rs"].contains("password"));
        assert!(!project.files.contains_key("src/public/session.rs"));
        let visit = &project.files["src/public/visit.rs"];
        assert!(visit.contains("session: bails::PasswordField::new("), "{visit}");
        assert!(
            visit.contains("Join::new(\"api_token\", \"api_token\", \"purpose\")"),
            "{visit}"
        );

        // What is shown when asked for is a column as any other.
        options.shown = vec!["public.session.token".to_owned(), "public.member.password".to_owned()];
        let project = write(&database, &plan(&database), &options);
        assert!(project.files["src/public/session.rs"].contains("fields!(Session: token)"));
        assert!(!project.files["src/public/visit.rs"].contains("PasswordField"));
        let member = &project.files["src/public/member.rs"];
        assert!(member.contains(".unlogged([\"salt\", \"secret_data\"])"), "{member}");
        assert!(member.contains("password: bails::TextField::new("), "{member}");
    }

    /// The code of the schema of an enum of the values `values` (#1532).
    fn enum_rs(engine: Engine, values: &[(&str, &str)]) -> String {
        let of = |(value, variant): &(&str, &str)| ((*value).to_owned(), (*variant).to_owned());
        let mut plan = plan(&database());
        let schema = &mut plan.schemas[0];
        schema.enums = vec![EnumPlan {
            name: "rating".to_owned(),
            type_name: "Rating".to_owned(),
            variants: values.iter().map(of).collect(),
        }];
        schema_rs(engine, schema, &[])
    }

    #[test]
    fn an_enum_of_mysql_has_a_variant_of_the_empty_value_stored_for_none_of_its_own() {
        let rs = enum_rs(Engine::MySql, &[("G", "G"), ("''", "Quotes"), ("unlisted", "Unlisted")]);
        assert!(rs.contains("    #[sqlx(rename = \"\")]\n    #[serde(rename = \"''''\")]\n    UnlistedValue,\n"));
        assert!(rs.contains("Self::UnlistedValue => \"\","), "{rs}");
        assert!(rs.contains("\"\" => \"''''\","), "{rs}");
        assert!(rs.contains("[Self; 3]"), "it is no choice: {rs}");

        let own = enum_rs(Engine::MySql, &[("", "Empty"), ("G", "G")]);
        assert!(!own.contains("Unlisted"), "{own}");
        assert!(own.contains("\"\" => \"''\","), "{own}");
        assert!(own.contains("pub fn choices() ->"), "{own}");

        let postgres = enum_rs(Engine::Postgres, &[("G", "G")]);
        assert!(
            !postgres.contains("Unlisted") && !postgres.contains("fn shown"),
            "{postgres}"
        );
    }

    #[test]
    fn a_date_of_mysql_is_required_unless_the_row_holds_a_zero_one() {
        let of_mysql = |name: &str, type_name: &str, not_null| {
            let mut column = column(name, type_name, TypeKind::Base, not_null);
            column.data_type.schema = crate::types::MYSQL.to_owned();
            column
        };
        let mut id = of_mysql("id", "int", true);
        id.generated_key = true;
        let columns = vec![
            id,
            of_mysql("due", "datetime", true),
            of_mysql("day", "date", false),
            of_mysql("zero_dates", "text", false),
        ];
        let database = Database {
            engine: Engine::MySql,
            schemas: vec!["public".to_owned()],
            relations: vec![relation("task", RelationKind::Table, &["id"], columns)],
            domains: Vec::new(),
            enums: Vec::new(),
        };
        let options = WriteOptions {
            name: "task-admin".to_owned(),
            bails: Source::Path("/src/bails".to_owned()),
            crates: None,
            ..WriteOptions::default()
        };
        let project = write(&database, &plan(&database), &options);
        let rs = &project.files["src/public/task.rs"];
        for code in [
            "zero_dates_held: bails_sqlx::ZeroDates::of(row, &[\"due\", \"day\"])?,",
            ".add_unless(self.day.is_none() && self.zero_dates_held.contains(\"day\"), self.day)",
            ".required_when(|record: &Task| !record.zero_dates_held.contains(\"due\"))",
            "day: antilia_widgets::DatePicker::new(lens!(Task => day)),",
        ] {
            assert!(rs.contains(code), "{code}: {rs}");
        }
    }

    #[test]
    fn no_name_or_comment_of_the_database_breaks_the_build() {
        let bidi = "a\u{202e}b\u{2066}c {x}";
        let mut id = column("id", "int4", TypeKind::Base, true);
        id.comment = Some(bidi.to_owned());
        let mut table = relation(
            bidi,
            RelationKind::Table,
            &["id"],
            vec![
                id,
                column(bidi, "text", TypeKind::Base, false),
                column("{}", "text", TypeKind::Base, false),
                column(" ", "text", TypeKind::Base, false),
                column("\u{202e}", "text", TypeKind::Base, false),
                column("kind", bidi, TypeKind::Enum, false),
            ],
        );
        table.comment = Some(bidi.to_owned());
        let database = Database {
            engine: Engine::Postgres,
            schemas: vec!["public".to_owned()],
            relations: vec![
                table,
                relation(
                    "{\u{202e}}",
                    RelationKind::Table,
                    &["id"],
                    vec![column("id", "int4", TypeKind::Base, true)],
                ),
            ],
            domains: Vec::new(),
            enums: vec![EnumType {
                schema: "public".to_owned(),
                name: bidi.to_owned(),
                labels: vec![String::new(), bidi.to_owned()],
                comment: Some(bidi.to_owned()),
            }],
        };
        for crates in [None, Some(BTreeMap::new())] {
            let options = WriteOptions {
                name: "item-admin".to_owned(),
                bails: Source::Path("/src/bails".to_owned()),
                crates,
                mcp: true,
                ..WriteOptions::default()
            };
            let project = write(&database, &plan(&database), &options);
            let mut wrong = Vec::new();
            for (path, text) in &project.files {
                for (line, text) in text.lines().enumerate() {
                    let marked = text.contains(BIDI) && !path.ends_with(".json");
                    let empty = path.ends_with(".ftl") && text.ends_with("= ");
                    if marked || empty {
                        wrong.push(format!("{path}:{}: {text:?}", line + 1));
                    }
                }
            }
            assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        }
    }

    #[test]
    fn it_takes_only_names_written_unquoted() {
        assert!(Engine::Postgres.plain("film_actor"));
        assert!(Engine::Postgres.plain("_x1"));
        assert!(!Engine::Postgres.plain("Film"));
        assert!(!Engine::Postgres.plain("order"));
        assert!(!Engine::Postgres.plain("1st"));
        assert!(Engine::Postgres.plain("rank"));
        assert!(!Engine::MySql.plain("rank"));
        assert_eq!(Engine::MySql.ident("rank"), "\"rank\"", "bails-sqlx writes backticks");
        assert_eq!(Engine::MySql.raw_ident("a`b"), "`a``b`");
        assert!(!Engine::Postgres.plain("film actor"));
        assert_eq!(Engine::Postgres.ident("sales"), "sales");
        assert_eq!(Engine::Postgres.ident("My \"Schema\""), "\"My \"\"Schema\"\"\"");
        assert_eq!(caption("film_id"), "Film id");
        assert_eq!(caption("title"), "Title");
    }

    #[test]
    fn it_writes_a_page_per_table_it_can_edit_and_notes_the_others() {
        let project = project();
        let files: Vec<&str> = project.files.keys().map(String::as_str).collect();
        assert_eq!(
            files,
            [
                "Cargo.toml",
                "admin.toml",
                "schema.json",
                "src/access.rs",
                "src/audit.html",
                "src/audit.rs",
                "src/home.html",
                "src/home.rs",
                "src/layout.css",
                "src/layout.html",
                "src/layout.rs",
                "src/lib.rs",
                "src/main.rs",
                "src/public/item.rs",
                "src/public/item_2.rs",
                "src/public/item_list.rs",
                "src/public/mod.rs",
                "src/public/public-item.html",
                "src/public/public-item_2.html",
                "src/public/public-item_list.html",
                "src/public/public-tag.html",
                "src/public/public-token.html",
                "src/public/tag.rs",
                "src/public/token.rs",
                "src/sales/mod.rs",
                "src/sales/sales-tag.html",
                "src/sales/tag.rs",
                "src/shown.rs",
                "src/sign_in.html",
                "src/sign_in.rs",
                "src/views.rs",
                "texts/de.ftl",
                "texts/de/audit.ftl",
                "texts/de/menu.ftl",
                "texts/de/public-item.ftl",
                "texts/de/public-item_2.ftl",
                "texts/de/public-item_list.ftl",
                "texts/de/public-tag.ftl",
                "texts/de/public-token.ftl",
                "texts/de/sales-tag.ftl",
                "texts/en.ftl",
                "texts/en/audit.ftl",
                "texts/en/menu.ftl",
                "texts/en/public-item.ftl",
                "texts/en/public-item_2.ftl",
                "texts/en/public-item_list.ftl",
                "texts/en/public-tag.ftl",
                "texts/en/public-token.ftl",
                "texts/en/sales-tag.ftl",
                "texts/es.ftl",
                "texts/es/audit.ftl",
                "texts/es/menu.ftl",
                "texts/es/public-item.ftl",
                "texts/es/public-item_2.ftl",
                "texts/es/public-item_list.ftl",
                "texts/es/public-tag.ftl",
                "texts/es/public-token.ftl",
                "texts/es/sales-tag.ftl",
                "texts/fr.ftl",
                "texts/fr/audit.ftl",
                "texts/fr/menu.ftl",
                "texts/fr/public-item.ftl",
                "texts/fr/public-item_2.ftl",
                "texts/fr/public-item_list.ftl",
                "texts/fr/public-tag.ftl",
                "texts/fr/public-token.ftl",
                "texts/fr/sales-tag.ftl",
            ]
        );
        let notes: Vec<String> = project
            .notes
            .iter()
            .map(|n| {
                format!(
                    "{}{}: {}",
                    n.relation,
                    n.column.as_deref().map(|c| format!(".{c}")).unwrap_or_default(),
                    n.message
                )
            })
            .collect();
        assert_eq!(notes, ["item_list: listed, not written: a view",]);
    }

    #[test]
    fn it_writes_the_record_its_table_and_its_form() {
        let project = project();
        let item = &project.files["src/public/item.rs"];
        for line in [
            "    pub item_id: Option<i32>,",
            "    #[serde(with = \"rust_decimal::serde::str_option\")]\n    pub price: Option<rust_decimal::Decimal>,",
            "    pub kind: Option<crate::public::ItemKind>,",
            "    pub active: bool,",
            "    #[serde(with = \"crate::json_text\")]\n    pub data: Option<serde_json::Value>,",
            "        .key(\"item_id\")\n        .without_version()",
            ".columns([\"name\", \"price\", \"kind\", \"active\", \"checked\", \"added\", \"seen\", \"data\", \"\\\"Odd\\\"\"])",
            ".searched([\"name\", \"\\\"Odd\\\"\"])",
            ".sort(\"odd\", \"\\\"Odd\\\"\")",
            "odd: row.try_get(\"Odd\")?,",
            ".filter(\"seen\", \"seen\", Filtered::Date)",
            "name: bails::TextField::new(lens!(Item => name)).required().drawn_as_field(),",
            "price: bails::TextField::new(lens!(Item => price)).localized().drawn_as_field(),",
            "active: bails::CheckBox::new(lens!(Item => active)).drawn_as_field(),",
            "added: antilia_widgets::DatePicker::new(lens!(Item => added)),",
            "seen: antilia_widgets::ZonedDatePicker::new(lens!(Item => seen), |_: &Item| crate::zone()),",
            "data: bails::TextArea::new(lens!(Item => data)).drawn_as_field(),",
            ".renderer((yes_no, yes_no_label))",
            ".export(|record: &Item| crate::shown::Exported::exported(&record.price))",
            ".describe(label)",
            "pub fn label(record: &Item) -> String {",
            "record.name.as_deref().unwrap_or_default().trim().to_owned()",
        ] {
            assert!(item.contains(line), "{line}");
        }
        let html = &project.files["src/public/public-item.html"];
        assert!(
            html.contains("<input type=\"datetime-local\" bails:id=\"seen\">"),
            "{html}"
        );
        assert!(
            html.contains("<textarea bails:id=\"data\" rows=\"6\"></textarea>"),
            "{html}"
        );
        assert!(project.files["src/lib.rs"].contains("mod json_text"));
        assert!(project.files["Cargo.toml"].contains("bails = { path = \"/src/bails/crates/bails\" }"));
        let tag = &project.files["src/public/tag.rs"];
        assert!(tag.contains(".written_key([\"code\"])"));
        assert!(tag.contains(".key_fields([\"code\"])"), "{tag}");
        assert!(
            tag.contains("code: bails::TextField::new(lens!(Tag => code)).required().drawn_as_field(),"),
            "{tag}"
        );
        assert!(tag.contains("Table::new(\"tag\")"));
        let quoted = &project.files["src/public/item_2.rs"];
        assert!(quoted.contains("Table::new(\"\\\"Item\\\"\")"));
        assert!(quoted.contains(".columns([\"\\\"Say <b>{hi}</b>\\\"\"])"));
        let html = &project.files["src/public/public-item_2.html"];
        assert!(html.contains(">Say &lt;b&gt;{hi}&lt;/b&gt;</bails:message>"), "{html}");
        let ftl = &project.files["texts/en/public-item_2.ftl"];
        assert!(ftl.contains(" = Say <b>hi</b>\n"), "{ftl}");
        let sales = &project.files["src/sales/tag.rs"];
        assert!(
            sales.contains("Table::new(\"\\\"Sales\\\".tag\")"),
            "a table of a later schema is qualified"
        );
    }

    #[test]
    fn a_list_is_grouped_by_its_columns_of_few_values_and_its_dates_and_sums_its_amounts_alone() {
        let mut database = database();
        let numbers = ["price_list_id", "pin_code", "secret", "build_year", "rank", "weight"];
        let numbers = numbers.map(|name| column(name, "int4", TypeKind::Base, false));
        database.relations[0].columns.extend(numbers);
        let options = WriteOptions {
            crates: None,
            ..WriteOptions::default()
        };
        let project = write(&database, &plan(&database), &options);
        let item = &project.files["src/public/item.rs"];
        assert!(
            item.contains(
                "    antilia_widgets::crud::Charting::new()
        .by(\"kind\", \"kind\")
        .by(\"active\", \"active\")
        .by(\"checked\", \"checked\")
        .by_date(\"added\", \"added\")
        .by_date(\"seen\", \"seen\")
        .number(\"price\", \"price\")
        .number(\"weight\", \"weight\")
}
"
            ),
            "{item}"
        );
        assert!(item.contains(".grouped(charting(), |page: &Loaded<State, Shown>| &page.data().groups)"));
        assert!(project.files["src/public/item_list.rs"].contains("groups: state.crud.groups(&RECORDS, cx).await?"));
        assert!(
            !project.files["src/public/tag.rs"].contains("roups"),
            "no column groups it"
        );
    }

    #[test]
    fn it_writes_a_list_of_a_view() {
        let project = project();
        let list = &project.files["src/public/item_list.rs"];
        for line in [
            "/// A row of the view \"item_list\".",
            "    pub bails_place: i64,",
            "impl Keyed for ItemList {",
            "            bails_place: row.try_get(bails_sqlx::records::PLACE)?,",
            "pub type Records = SqlList<bails_sqlx::Postgres, ItemList>;",
            ".searched([\"name\"])",
            "SqlList::new(pool, table).placed_by([\"name\", \"in_stock\"])",
            "pub const RECORDS: ReadOnly<InRequest<Records>> = ReadOnly(InRequest::new());",
            ".export(antilia_widgets::table::Export::csv(RECORDS).file_name(\"item_list.csv\"))",
            ".export(antilia_widgets::table::Export::xlsx(RECORDS).file_name(\"item_list.xlsx\"))",
            ".filter(ColumnFilter::text(\"name\", \"name\"))",
            ".facet(antilia_widgets::crud::Facet::yes_no(\"in_stock\", \"in_stock\"))",
        ] {
            assert!(list.contains(line), "{line}\n{list}");
        }
        assert!(
            !list.contains("collapsible_filters"),
            "the filters are among the facets: {list}"
        );
        assert!(!list.contains("TableRecord"), "a view is never written");
        let html = &project.files["src/public/public-item_list.html"];
        assert!(!html.contains("form"), "{html}");
        assert!(project.files["src/lib.rs"].contains(".mount::<public::item_list::Page>(\"/public/item_list\")"));
    }

    #[test]
    fn the_pages_are_in_crates_by_schema_which_do_not_need_each_other() {
        let database = database();
        let options = WriteOptions {
            name: "item-admin".to_owned(),
            ..WriteOptions::default()
        };
        let project = write(&database, &plan(&database), &options);
        let record = &project.files["crates/shared/src/public/item.rs"];
        assert!(record.contains("pub struct Item {"), "{record}");
        assert!(record.contains("pub fn label(record: &Item)"), "{record}");
        assert!(!record.contains("struct Page"), "{record}");
        let page = &project.files["crates/public/src/public/item.rs"];
        for line in [
            "pub use item_admin_shared::public::item::*;",
            "pub struct Page;",
            "item_admin_shared::layout::layout()",
            "item_admin_shared::public::ItemKind::choices()",
        ] {
            assert!(page.contains(line), "{line}\n{page}");
        }
        assert!(!page.contains("crate::"), "{page}");
        assert!(
            project.files["crates/public/src/public/public-item.html"]
                .contains("layout=\"../../../shared/src/layout.html\"")
        );
        let manifest = &project.files["crates/sales/Cargo.toml"];
        assert!(manifest.contains("item-admin-shared.workspace"), "{manifest}");
        assert!(!manifest.contains("item-admin-public"), "{manifest}");
        let lib = &project.files["src/lib.rs"];
        assert!(lib.contains("item_admin_sales::mount(app, pool)"), "{lib}");
    }

    #[test]
    fn the_mcp_server_is_written_when_asked_for() {
        let without = project();
        assert!(!without.files.contains_key("src/mcp.rs"));
        assert!(!without.files["src/lib.rs"].contains("mcp"));
        assert!(without.files["src/main.rs"].contains("axum::Router::new()"));
        let mut database = database();
        database.relations[0]
            .columns
            .push(column("api_key", "text", TypeKind::Base, false));
        let options = WriteOptions {
            mcp: true,
            crates: None,
            ..WriteOptions::default()
        };
        let project = write(&database, &plan(&database), &options);
        assert!(project.files["src/lib.rs"].contains("pub mod mcp;\n"));
        assert!(project.files["src/main.rs"].contains("admin::mcp::from_env(&pool, &rights, &drift)"));
        let tables = &project.files["src/mcp/tables.rs"];
        assert!(!tables.contains("api_key"), "{tables}");
        assert!(tables.contains("sql: \"\\\"Odd\\\"\""), "{tables}");
        assert!(tables.contains("cast: \"pg_catalog.int4\""), "{tables}");
        assert!(
            project
                .notes
                .iter()
                .any(|n| n.column.as_deref() == Some("api_key") && n.message.contains("secret"))
        );
    }

    #[test]
    fn a_project_without_saved_views_has_nothing_of_them() {
        let database = database();
        let of = |views, crates| {
            let options = WriteOptions {
                views,
                crates,
                ..WriteOptions::default()
            };
            write(&database, &plan(&database), &options)
        };
        for crates in [None, Some(BTreeMap::new())] {
            let with = of(true, crates.clone());
            assert!(with.files["src/main.rs"].contains("admin::views::create(&pool)"));
            assert!(with.files.values().any(|text| text.contains(".views(")));
            let without = of(false, crates);
            assert!(without.files.keys().all(|path| !path.ends_with("views.rs")));
            for (path, text) in &without.files {
                assert!(!text.contains("views::") && !text.contains("views,"), "{path}: {text}");
            }
        }
    }

    #[test]
    fn it_refuses_to_write_over_files() {
        let dir = std::env::temp_dir().join(format!("bails-crudifier-save-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let project = project();
        project.save(&dir).unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("src/public/item.rs")).unwrap(),
            project.files["src/public/item.rs"]
        );
        let error = project.save(&dir).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        fs::remove_dir_all(&dir).unwrap();
    }
}
