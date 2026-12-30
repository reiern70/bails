//! Records in one table of a SQL database (#155, #456): [`SqlCrud`], the [`CrudProvider`] of a screen that lists,
//! searches, creates, edits and deletes them, such as the CRUD panel of a widgets crate, on SQLite, PostgreSQL, or MySQL
//! and MariaDB.
//!
//! The application describes its table once, in a [`Table`]: its name, its key and version columns, the columns an
//! insert and an update write, those a search looks in, and the columns each sort key orders by. Every name is a
//! `&'static str` of the application's code, checked to be letters, digits and underscores or a quoted name, as
//! `"Order"` whatever the database, a table's after its schema's if qualified: no name ever comes from a request. Every value is bound as a
//! parameter, the search's text, the key, the version, the page's limit and offset and the scope's value among them,
//! so no statement is built from what a user typed.
//!
//! The record type reads itself from a row with `sqlx`'s [`FromRow`], and gives the values of the columns it writes
//! with [`TableRecord::bind`], in the order the [`Table`] names them.
//!
//! ```
//! # #[cfg(feature = "sqlite")]
//! # mod example {
//! use bails::data::Identifiable;
//! use bails_sqlx::records::{SqlCrud, Table, TableRecord, Values};
//! use bails_sqlx::sqlx::sqlite::SqlitePool;
//! use bails_sqlx::sqlx::{FromRow, Row, Sqlite, sqlite::SqliteRow};
//!
//! /// A note: `CREATE TABLE note (id INTEGER PRIMARY KEY, version BIGINT NOT NULL, owner BIGINT NOT NULL,
//! /// text TEXT NOT NULL)`.
//! #[derive(Clone, Default)]
//! struct Note {
//!     id: i64,
//!     text: String,
//! }
//!
//! impl Identifiable for Note {
//!     type Id = i64;
//!
//!     fn id(&self) -> Option<i64> {
//!         (self.id != 0).then_some(self.id)
//!     }
//! }
//!
//! impl FromRow<'_, SqliteRow> for Note {
//!     fn from_row(row: &SqliteRow) -> Result<Self, bails_sqlx::sqlx::Error> {
//!         Ok(Self { id: row.try_get("id")?, text: row.try_get("text")? })
//!     }
//! }
//!
//! impl TableRecord<Sqlite> for Note {
//!     fn bind<'q>(&'q self, values: &mut Values<'q, Sqlite>) {
//!         values.add(self.text.as_str());
//!     }
//! }
//!
//! /// The user of a request, which the application puts into its extensions.
//! #[derive(Clone, Copy)]
//! struct User(i64);
//!
//! fn notes(pool: SqlitePool) -> SqlCrud<bails_sqlx::Sqlite, Note> {
//!     let table = Table::new("note").columns(["text"]).searched(["text"]).sort("text", "text");
//!     SqlCrud::new(pool, table).scope("owner", |cx| {
//!         cx.extension::<User>()
//!             .map(|user| user.0)
//!             .ok_or_else(|| bails::Error::new(bails::ErrorKind::Forbidden, "nobody is logged in"))
//!     })
//! }
//! # }
//! ```
//!
//! # Statements
//!
//! On a table `note` whose key is `id`, version `version`, written column `text`, searched column `text`, and scope
//! `owner`, as on SQLite (PostgreSQL numbers its parameters, `$1`, and searches with `ILIKE`; MySQL and MariaDB cast to
//! `CHAR`, and read the key of a new record with `LAST_INSERT_ID()`):
//!
//! ```sql
//! SELECT COUNT(*) FROM note WHERE owner = ? AND (CAST(text AS TEXT) LIKE ? ESCAPE '\')
//! SELECT * FROM note WHERE owner = ? AND (CAST(text AS TEXT) LIKE ? ESCAPE '\') ORDER BY text DESC, id ASC LIMIT ? OFFSET ?
//! SELECT * FROM note WHERE id = ? AND owner = ?
//! INSERT INTO note (text, version, owner) VALUES (?, 1, ?) RETURNING id
//! UPDATE note SET text = ?, version = version + 1 WHERE id = ? AND owner = ? AND version = ?
//! DELETE FROM note WHERE id = ? AND owner = ? AND version = ?
//! ```
//!
//! With [`Table::marks_deleted`], a delete marks the row, and every other statement leaves the marked rows out:
//!
//! ```sql
//! UPDATE note SET deleted = TRUE, version = version + 1 WHERE id = ? AND deleted = FALSE AND owner = ? AND version = ?
//! ```
//!
//! An update that changed no row is [`Saved::Stale`]. A delete that changed none counts the records with its key, in
//! the scope: there is none, the record is [`Written::Gone`]; there is one, it is [`Written::Changed`]. The search keeps the records any of whose searched
//! columns hold the text the user typed, trimmed, whatever its case (on SQLite, the case of ASCII letters), its `%`,
//! `_` and `\` taken as they are; an empty text keeps them all. A sort by a key the [`Table`] does not name keeps
//! the order of the keys; ties of a sort are in the order of the keys too, so the pages do not overlap.
//!
//! # Tables without a version
//!
//! A table of a database the application did not design, without a version column, is [`Table::without_version`].
//! On PostgreSQL, the system column `xmin`, which each write of a row changes, is its version:
//!
//! ```sql
//! SELECT *, CAST(CAST(xmin AS TEXT) AS BIGINT) AS bails_version FROM note WHERE id = $1 AND owner = $2
//! UPDATE note SET text = $1 WHERE id = $2 AND owner = $3 AND CAST(CAST(xmin AS TEXT) AS BIGINT) = $4
//! ```
//!
//! Elsewhere the version is a hash of the values of the columns the records write, as text, and an update or a delete
//! reads them again, checks their hash, and writes only where they are still those values (on SQLite, a blob by its
//! digits):
//!
//! ```sql
//! SELECT *, CAST(text AS TEXT) AS bails_value_0 FROM note WHERE id = ? AND owner = ?
//! SELECT id, CAST(text AS TEXT) AS bails_value_0 FROM note WHERE id = ? AND owner = ?
//! UPDATE note SET text = ? WHERE id = ? AND owner = ? AND CAST(text AS TEXT) IS ?
//! ```
//!
//! A write that leaves those values as they were is not seen there: only a change of them makes a record stale.
//!
//! # Keys the database does not give
//!
//! A table whose key the user types or the application sets, as a code, is [`Table::written_key`]: an insert writes
//! the key the record has, and a record saved without a version is new. A key of several columns, as
//! `film_actor (actor_id, film_id)`, is a [`CompositeKey`] of their values, and every statement matches them all:
//!
//! ```sql
//! INSERT INTO film_actor (role, actor_id, film_id, version) VALUES (?, ?, ?, 1)
//! UPDATE film_actor SET role = ?, version = version + 1 WHERE actor_id = ? AND film_id = ? AND version = ?
//! ```
//!
//! # Values the database refuses
//!
//! A record whose values break a constraint is [`Saved::Refused`], with the kind of the constraint and, when the
//! database's error tells them, the fields of its columns, but never the database's own text, which may hold the values
//! of other rows. The database names the constraint; [`Table::constraint`] says which columns it is about, and
//! [`Table::field`] the field of a column named otherwise.
//!
//! # Rows of other tables
//!
//! A record that holds rows of other tables, as a room its moderators, has them written in its own transaction by the
//! hooks [`SqlCrud::after_save`] and [`SqlCrud::before_delete`], which the application writes with `sqlx`.
//!
//! # Labels of references
//!
//! A column that holds the key of a row of another table, as `customer_id`, is a [`Join`]: the records read the
//! column of that row which describes it, as the customer's `name`, under a name of their own, and never write it.
//! A record whose reference is empty or points at no row reads no label:
//!
//! ```sql
//! SELECT *, (SELECT bails_joined_0.name FROM customer AS bails_joined_0 WHERE bails_joined_0.id = purchase.customer_id) AS customer_name FROM purchase WHERE id = ?
//! ```
//!
//! With [`Join::searched`], the search looks in that row too, unless the request may not read it:
//!
//! ```sql
//! SELECT COUNT(*) FROM purchase WHERE (customer_id IN (SELECT bails_joined_s.id FROM customer AS bails_joined_s WHERE CAST(bails_joined_s.name AS TEXT) LIKE ? ESCAPE '\'))
//! ```
//!
//! The records' filter is [`Filters`]: with the search, a [`Criterion`] for each column [`Table::filter`] names, its
//! values bound as parameters; a criterion of another key, or not of its column's [`Filtered`] kind, is a bad request.
//!
//! # Audit log
//!
//! Records [`audited`](SqlCrud::audited) write each insert, update and delete in a transaction with a row of the
//! application's audit log, a table [`audit_log_table`] creates: who, as the application finds the user of the
//! request, when, the table, the record's key, the action, and the values of the columns the records write before and
//! after, read in the transaction, as a JSON object of texts, but of the columns [`Table::unlogged`] names, such as a
//! password's hash, only that they changed. A write that changed nothing logs nothing; records not audited log nothing:
//!
//! ```sql
//! UPDATE note SET text = ?, version = version + 1 WHERE id = ? AND owner = ? AND version = ?
//! INSERT INTO audit (changed_at, changed_by, changed_table, changed_key, action, "before", "after") VALUES (strftime('%Y-%m-%d %H:%M:%f', 'now') || '+00', ?, ?, ?, ?, ?, ?)
//! ```
//!
//! The log is listed with the records of [`AuditEntry::table`], a data table's provider that never writes.

use std::fmt;
use std::fmt::Write as _;
use std::hash::Hash;
use std::marker::PhantomData;
use std::str::FromStr;
use std::sync::{Arc, OnceLock};

use bails::data::facet::{MAX_FACET_VALUES, NO, YES};
use bails::data::filter::{Criterion, Filters, Number};
use bails::data::group::{Group, GroupedProvider, Grouping, Groups, Measure, Period};
use bails::data::{
    Constraint, CrudProvider, DataProvider, FacetAsked, FacetCount, Faceted, Identifiable, Query, Refusal, Saved,
    SortOrder, Versioned, Written,
};
use bails::{BoxFuture, Error, ErrorKind, PageContext, Result};
use sqlx::error::{BoxDynError, DatabaseError};
use sqlx::{
    Arguments, AssertSqlSafe, Column, Database, Decode, Encode, Executor, FromRow, Pool, Row, SqlSafeStr, Statement,
    Type,
};

use crate::{Counted, Dialect, create_unless_there, numbered};

mod list;

pub use list::{PLACE, SqlList};

/// What sets one SQL database apart from another for [`SqlCrud`], beyond its [`Dialect`]: how a search finds a text.
pub trait RecordsDialect: Dialect {
    /// The condition that the text of `column` holds the pattern bound at `parameter`, whatever its case, with `\`
    /// escaping `%`, `_` and itself.
    fn holds(column: &str, parameter: &str) -> String;

    /// The condition that `left` is the value bound at `parameter`, both `NULL` included.
    fn same(left: &str, parameter: &str) -> String;

    /// The version of a row of a table without a version column, if the database keeps one, as a `BIGINT`.
    fn row_version() -> Option<&'static str>;

    /// The type of a key column whose value the database gives each new row.
    fn generated_key() -> &'static str;

    /// The day bound at `parameter`, as `YYYY-MM-DD`, to compare with a date or a moment.
    fn day(parameter: &str) -> String;

    /// The day after the one bound at `parameter`, as `YYYY-MM-DD`, to compare with a date or a moment.
    fn day_after(parameter: &str) -> String;

    /// The period of the date or moment of `column`, as text: `YYYY-MM` or `YYYY`.
    fn period(column: &str, period: Period) -> String;

    /// The first moment of the period of the date or moment of `column`, where the database groups many rows by it sooner
    /// than by the text of [`period`](Self::period), which gives its text too (#1821).
    fn period_start(column: &str, period: Period) -> Option<String> {
        let _ = (column, period);
        None
    }

    /// The date or moment of `column`, whose numbers count them as `counted`, as [`day`](Self::day) compares it. Only
    /// SQLite holds a number in a column of dates.
    fn counted(column: &str, counted: Counted) -> String {
        let _ = counted;
        column.to_owned()
    }

    /// The value of `expression` as text.
    fn text(expression: &str) -> String {
        format!("CAST({expression} AS TEXT)")
    }

    /// The whole number of `expression` as a signed one of 64 bits.
    fn whole(expression: &str) -> String {
        format!("CAST({expression} AS BIGINT)")
    }

    /// The number of `expression` as a floating point one of 64 bits.
    fn fraction(expression: &str) -> String {
        format!("CAST({expression} AS DOUBLE PRECISION)")
    }

    /// The value of `column` that a record only shows `shown`: a text, or for [`ShownAs::Size`] a `BIGINT`.
    fn shown(column: &str, shown: ShownAs) -> String {
        match shown {
            ShownAs::Size => Self::whole(&format!("OCTET_LENGTH({column})")),
            ShownAs::Text | ShownAs::Bits | ShownAs::Geometry => Self::text(column),
        }
    }

    /// Whether the rows a text keeps are found first and sorted after when they are few (#1803): where the database
    /// would otherwise look for them in the order of the page, row after row, as PostgreSQL may.
    fn finds_first() -> bool {
        false
    }

    /// Whether a common table expression named several times in a statement is read once, so that several facets
    /// count the same rows in one statement (#1804). MariaDB reads it each time.
    fn reads_once() -> bool {
        true
    }

    /// The time now as an audit log keeps it, a text.
    fn now() -> String {
        Self::text("CURRENT_TIMESTAMP")
    }

    /// The type of the columns of an audit log, which hold texts of any length.
    fn log_text() -> &'static str {
        "TEXT"
    }

    /// The statement that reads the key, the column `key` of `table`, the database gave the row the connection just
    /// inserted; `None` where `INSERT … RETURNING` gives it.
    fn inserted_key(table: &str, key: &str) -> Option<String> {
        let _ = (table, key);
        None
    }

    /// `sql`, whose quoted names are in double quotes, with them as the database quotes names.
    fn quoted(sql: String) -> String {
        sql
    }

    /// Whether `error` refuses a write for its values, as a broken constraint, a value out of range or an error a
    /// trigger raises, and is no failure of the database.
    fn refuses(error: &dyn DatabaseError) -> bool {
        !matches!(error.kind(), sqlx::error::ErrorKind::Other)
    }

    /// What `error`, which [`refuses`](Self::refuses) a write by a broken constraint, tells of that constraint.
    fn broken(error: &dyn DatabaseError) -> Broken {
        Broken {
            constraint: error.constraint().map(str::to_owned),
            ..Broken::default()
        }
    }
}

/// What a database's error tells of the constraint a write broke, each name as the database has it, without quotes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Broken {
    /// The name of the constraint or the index, if told; on SQLite, the condition of a check without a name.
    pub constraint: Option<String>,
    /// The table the constraint is of, if told: another one than the records' when a trigger wrote there.
    pub table: Option<String>,
    /// The columns the constraint is about, if told.
    pub columns: Vec<String>,
}

#[cfg(feature = "sqlite")]
impl RecordsDialect for crate::Sqlite {
    /// SQLite's `LIKE` ignores the case of ASCII letters.
    fn holds(column: &str, parameter: &str) -> String {
        format!("CAST({column} AS TEXT) LIKE {parameter} ESCAPE '\\'")
    }

    fn same(left: &str, parameter: &str) -> String {
        format!("{left} IS {parameter}")
    }

    fn row_version() -> Option<&'static str> {
        None
    }

    fn generated_key() -> &'static str {
        "INTEGER PRIMARY KEY"
    }

    /// SQLite keeps dates and moments as texts that sort as they follow each other.
    fn day(parameter: &str) -> String {
        format!("date({parameter})")
    }

    fn day_after(parameter: &str) -> String {
        format!("date({parameter}, '+1 day')")
    }

    fn period(column: &str, period: Period) -> String {
        match period {
            Period::Month => format!("strftime('%Y-%m', {column})"),
            Period::Year => format!("strftime('%Y', {column})"),
        }
    }

    fn counted(column: &str, counted: Counted) -> String {
        let moment = match counted {
            Counted::Seconds => format!("{column}, 'unixepoch'"),
            Counted::Milliseconds => format!("{column} / 1000.0, 'unixepoch'"),
            Counted::JulianDays => column.to_owned(),
        };
        format!(
            "CASE WHEN typeof({column}) IN ('integer', 'real') THEN strftime('%Y-%m-%d %H:%M:%f', {moment}) \
             ELSE {column} END"
        )
    }

    /// The digits of a blob, which any column may hold and may be no text.
    fn text(expression: &str) -> String {
        format!("CASE typeof({expression}) WHEN 'blob' THEN hex({expression}) ELSE CAST({expression} AS TEXT) END")
    }

    fn shown(column: &str, shown: ShownAs) -> String {
        match shown {
            ShownAs::Size => format!("LENGTH(CAST({column} AS BLOB))"),
            // Of a long blob, no more digits than are read.
            _ => format!(
                "CASE typeof({column}) WHEN 'blob' THEN hex(SUBSTR({column}, 1, {MAX_SHOWN})) ELSE CAST({column} AS TEXT) END"
            ),
        }
    }

    /// With its offset, as PostgreSQL writes it.
    fn now() -> String {
        "strftime('%Y-%m-%d %H:%M:%f', 'now') || '+00'".to_owned()
    }

    /// `SQLITE_TOOBIG`, `SQLITE_CONSTRAINT`, also of a trigger's `RAISE`, and `SQLITE_MISMATCH`, in the low byte.
    fn refuses(error: &dyn DatabaseError) -> bool {
        let code = error.code().and_then(|code| code.parse::<i32>().ok());
        code.is_some_and(|code| matches!(code & 0xFF, 18..=20))
    }

    fn broken(error: &dyn DatabaseError) -> Broken {
        broken_on_sqlite(&error.kind(), error.message())
    }
}

/// What `message` of SQLite tells: `UNIQUE constraint failed: note.text, note.rank`, also of a `NOT NULL`, or
/// `CHECK constraint failed: note_rank`; of a foreign key, nothing.
#[cfg(feature = "sqlite")]
fn broken_on_sqlite(kind: &sqlx::error::ErrorKind, message: &str) -> Broken {
    let mut broken = Broken::default();
    let Some((_, told)) = message.split_once(" constraint failed: ") else {
        return broken;
    };
    if matches!(kind, sqlx::error::ErrorKind::CheckViolation) {
        broken.constraint = Some(told.to_owned());
    } else if let Some(columns) = told
        .split(", ")
        .map(|column| column.split_once('.'))
        .collect::<Option<Vec<_>>>()
    {
        broken.table = columns.first().map(|(table, _)| (*table).to_owned());
        broken.columns = columns.into_iter().map(|(_, column)| column.to_owned()).collect();
    }
    broken
}

#[cfg(feature = "postgres")]
impl RecordsDialect for crate::Postgres {
    fn finds_first() -> bool {
        true
    }

    fn holds(column: &str, parameter: &str) -> String {
        format!("CAST({column} AS TEXT) ILIKE {parameter} ESCAPE '\\'")
    }

    fn same(left: &str, parameter: &str) -> String {
        format!("{left} IS NOT DISTINCT FROM {parameter}")
    }

    /// `xmin`, the transaction that wrote the row, which each update changes.
    fn row_version() -> Option<&'static str> {
        Some("CAST(CAST(xmin AS TEXT) AS BIGINT)")
    }

    fn generated_key() -> &'static str {
        "BIGINT GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY"
    }

    fn day(parameter: &str) -> String {
        format!("CAST({parameter} AS DATE)")
    }

    fn day_after(parameter: &str) -> String {
        format!("(CAST({parameter} AS DATE) + 1)")
    }

    fn period(column: &str, period: Period) -> String {
        match period {
            Period::Month => format!("to_char({column}, 'YYYY-MM')"),
            Period::Year => format!("to_char({column}, 'YYYY')"),
        }
    }

    fn period_start(column: &str, period: Period) -> Option<String> {
        Some(match period {
            Period::Month => format!("date_trunc('month', {column})"),
            Period::Year => format!("date_trunc('year', {column})"),
        })
    }

    /// Wrong values, broken constraints, a view's `CHECK OPTION`, and what a trigger raises.
    fn refuses(error: &dyn DatabaseError) -> bool {
        error
            .code()
            .is_some_and(|code| code.starts_with("22") || code.starts_with("23") || code == "44000" || code == "P0001")
    }

    /// The table only with a column: a row of a partitioned table breaks the constraint of its partition, whose name is
    /// the table's.
    fn broken(error: &dyn DatabaseError) -> Broken {
        let column = error
            .try_downcast_ref::<sqlx::postgres::PgDatabaseError>()
            .and_then(sqlx::postgres::PgDatabaseError::column);
        Broken {
            constraint: error.constraint().map(str::to_owned),
            table: column.and(error.table()).map(str::to_owned),
            columns: column.map(str::to_owned).into_iter().collect(),
        }
    }
}

#[cfg(feature = "mysql")]
impl RecordsDialect for crate::MySql {
    fn reads_once() -> bool {
        false
    }

    /// `\` escapes in a pattern of MySQL and MariaDB unless told otherwise; the connection's collation, the
    /// server's own for `utf8mb4` unless the URL names one, ignores the case.
    fn holds(column: &str, parameter: &str) -> String {
        format!("{} LIKE {parameter}", Self::text(column))
    }

    /// By their bytes: the collation takes texts that differ in their case or accents as the same.
    fn same(left: &str, parameter: &str) -> String {
        format!("CAST({left} AS BINARY) <=> CAST({parameter} AS BINARY)")
    }

    fn row_version() -> Option<&'static str> {
        None
    }

    fn generated_key() -> &'static str {
        "BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY"
    }

    fn day(parameter: &str) -> String {
        format!("CAST({parameter} AS DATE)")
    }

    fn day_after(parameter: &str) -> String {
        format!("DATE_ADD(CAST({parameter} AS DATE), INTERVAL 1 DAY)")
    }

    fn period(column: &str, period: Period) -> String {
        match period {
            Period::Month => format!("DATE_FORMAT({column}, '%Y-%m')"),
            Period::Year => format!("DATE_FORMAT({column}, '%Y')"),
        }
    }

    fn text(expression: &str) -> String {
        format!("CAST({expression} AS CHAR)")
    }

    fn shown(column: &str, shown: ShownAs) -> String {
        match shown {
            ShownAs::Text => Self::text(column),
            ShownAs::Size => Self::whole(&format!("OCTET_LENGTH({column})")),
            ShownAs::Bits => format!("BIN({column})"),
            ShownAs::Geometry => format!("ST_ASTEXT({column})"),
        }
    }

    fn whole(expression: &str) -> String {
        format!("CAST({expression} AS SIGNED)")
    }

    fn fraction(expression: &str) -> String {
        format!("CAST({expression} AS DOUBLE)")
    }

    /// With its offset, as PostgreSQL writes it.
    fn now() -> String {
        "CONCAT(CAST(UTC_TIMESTAMP(6) AS CHAR), '+00')".to_owned()
    }

    /// A `TEXT` holds only 64 KiB, and the database's character set may lack a value's characters.
    fn log_text() -> &'static str {
        "LONGTEXT CHARACTER SET utf8mb4"
    }

    fn inserted_key(table: &str, key: &str) -> Option<String> {
        Some(format!("SELECT {key} FROM {table} WHERE {key} = LAST_INSERT_ID()"))
    }

    fn quoted(sql: String) -> String {
        backticked(&sql)
    }

    /// Wrong values, broken constraints, a view's `CHECK OPTION`, and what a trigger raises; some have only the number.
    fn refuses(error: &dyn DatabaseError) -> bool {
        let number = error
            .try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>()
            .map(sqlx::mysql::MySqlDatabaseError::number);
        error
            .code()
            .is_some_and(|code| code.starts_with("22") || code.starts_with("23") || code == "45000")
            || matches!(
                number,
                Some(1265 | 1364 | 1366 | 1369 | 1411 | 1525 | 1644 | 3819 | 4025)
            )
    }

    fn broken(error: &dyn DatabaseError) -> Broken {
        broken_on_mysql(&error.kind(), error.message())
    }
}

/// What `message` of MySQL or MariaDB tells, in English, the language of their messages by default:
///
/// - `Duplicate entry 'a' for key 'note.text'`, on MariaDB without the table;
/// - ``… a foreign key constraint fails (`shop`.`remark`, CONSTRAINT `remark_note` FOREIGN KEY …)``;
/// - `Check constraint 'note_rank' is violated.`, on MariaDB ``CONSTRAINT `note_rank` failed for `shop`.`note` ``, with
///   the table before the name of a column's own check, `note.rank`;
/// - `Column 'text' cannot be null`.
#[cfg(feature = "mysql")]
fn broken_on_mysql(kind: &sqlx::error::ErrorKind, message: &str) -> Broken {
    let quoted = || {
        let (_, rest) = message.split_once('\'')?;
        rest.rsplit_once('\'').map(|(name, _)| name.to_owned())
    };
    let mut broken = Broken::default();
    match kind {
        sqlx::error::ErrorKind::UniqueViolation => {
            // The value before the key may hold any text.
            let key = message
                .rsplit_once(" for key '")
                .and_then(|(_, key)| key.strip_suffix('\''));
            match key.and_then(|key| key.split_once('.')) {
                Some((table, key)) => {
                    broken.table = Some(table.to_owned());
                    broken.constraint = Some(key.to_owned());
                }
                None => broken.constraint = key.map(str::to_owned),
            }
        }
        sqlx::error::ErrorKind::ForeignKeyViolation => {
            if let [_, table, constraint, ..] = names_in_backticks(message).as_slice() {
                broken.table = Some(table.clone());
                broken.constraint = Some(constraint.clone());
            }
        }
        sqlx::error::ErrorKind::CheckViolation => {
            if let [constraint, _, table] = names_in_backticks(message).as_slice() {
                let own = constraint
                    .strip_prefix(table.as_str())
                    .and_then(|own| own.strip_prefix('.'));
                broken.constraint = Some(own.unwrap_or(constraint).to_owned());
                broken.table = Some(table.clone());
            } else {
                broken.constraint = quoted();
            }
        }
        sqlx::error::ErrorKind::NotNullViolation => broken.columns = quoted().into_iter().collect(),
        _ => {}
    }
    broken
}

/// The names between backticks in `text`, in their order, a backtick inside one written twice.
#[cfg(feature = "mysql")]
fn names_in_backticks(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut chars = text.chars().peekable();
    while chars.by_ref().any(|c| c == '`') {
        let mut name = String::new();
        while let Some(c) = chars.next() {
            if c == '`' && chars.next_if_eq(&'`').is_none() {
                break;
            }
            name.push(c);
        }
        names.push(name);
    }
    names
}

/// `sql` with its names in double quotes, which MySQL and MariaDB read as texts, in backticks; its texts as they are.
#[cfg(feature = "mysql")]
fn backticked(sql: &str) -> String {
    let mut written = String::with_capacity(sql.len());
    let mut chars = sql.chars().peekable();
    let mut within = None;
    while let Some(c) = chars.next() {
        match (within, c) {
            (None, '\'') => {
                within = Some(c);
                written.push(c);
            }
            (None, '"') => {
                within = Some(c);
                written.push('`');
            }
            (Some('\''), '\'') => {
                within = None;
                written.push(c);
            }
            (Some('"'), '"') if chars.next_if_eq(&'"').is_some() => written.push('"'),
            (Some('"'), '"') => {
                within = None;
                written.push('`');
            }
            (Some('"'), '`') => written.push_str("``"),
            _ => written.push(c),
        }
    }
    written
}

/// `sql` as the database of `D` takes it: its parameters and its quoted names written its way.
fn statement<D: RecordsDialect>(sql: &str) -> String {
    D::quoted(numbered::<D>(sql))
}

/// What a column a [`Table`] filters by holds, which says the [`Criterion`] it takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filtered {
    /// A text: [`Criterion::Contains`], or [`Criterion::AnyOf`], its whole text, as a group of a
    /// [`Grouping`] keeps it.
    Text,
    /// A number: [`Criterion::Between`].
    Number,
    /// A date or a moment: [`Criterion::Dates`].
    Date,
    /// A date or a moment by its year or its month (#899): [`Criterion::AnyOf`] of periods, as `YYYY` or `YYYY-MM`,
    /// the values a facet counts, newest first, or [`Criterion::Dates`].
    Period(Period),
    /// One of a few values, such as an enum's: [`Criterion::AnyOf`], compared as text.
    Values,
    /// Yes or no: [`Criterion::Is`].
    YesNo,
    /// The key of a row of another table: [`Criterion::Refers`], or [`Criterion::AnyOf`] for one of several, compared
    /// as text.
    Reference,
}

impl Filtered {
    /// Whether a column of this kind takes `criterion`.
    fn takes(self, criterion: &Criterion) -> bool {
        matches!(
            (self, criterion),
            (Self::Text, Criterion::Contains(_) | Criterion::AnyOf(_))
                | (Self::Number, Criterion::Between(..))
                | (Self::Date | Self::Period(_), Criterion::Dates(..))
                | (Self::Period(_), Criterion::AnyOf(_))
                | (Self::Values, Criterion::AnyOf(_))
                | (Self::YesNo, Criterion::Is(_))
                | (Self::Reference, Criterion::Refers(_) | Criterion::AnyOf(_))
        )
    }

    /// Whether a facet counts the values of a column of this kind: not a number's, nor a date's but by its period.
    fn faceted(self) -> bool {
        matches!(
            self,
            Self::Text | Self::Values | Self::YesNo | Self::Reference | Self::Period(_)
        )
    }

    /// Whether a column of this kind holds dates or moments.
    fn dates(self) -> bool {
        matches!(self, Self::Date | Self::Period(_))
    }
}

/// How a column whose type a record has no value of is read, for [`Table::shown`] (#1764).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShownAs {
    /// As its text, as an array or a range of PostgreSQL.
    Text,
    /// How many bytes it has, as a `bytea` or a `blob`.
    Size,
    /// The digits of its bits, as a `bit(8)` of MySQL; elsewhere its text.
    Bits,
    /// The text of a geometry of MySQL, `POINT(1 2)`; elsewhere its text.
    Geometry,
}

/// How many characters of a text only shown are read, one more than [`cut`] keeps.
const MAX_SHOWN: usize = 501;

/// The `text` of a column only [shown](Table::shown), its first 500 characters and `…` when it has more.
pub fn cut(text: Option<String>) -> Option<String> {
    text.map(|mut text| {
        if let Some((end, _)) = text.char_indices().nth(MAX_SHOWN - 1) {
            text.truncate(end);
            text.push('…');
        }
        text
    })
}

/// The table of [`SqlCrud`]: its name and its columns, each a name of the application's code, checked to be
/// letters, digits and underscores, starting with a letter or an underscore, or a quoted name, as `"Order"`, with
/// each `"` inside written twice, written as given. The table's name may follow its schema's and a dot, as
/// `sales.rental`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    name: &'static str,
    key: Vec<&'static str>,
    written_key: bool,
    version: Option<&'static str>,
    columns: Vec<&'static str>,
    searched: Vec<&'static str>,
    sorts: Vec<(&'static str, &'static str)>,
    filters: Vec<(&'static str, &'static str, Filtered)>,
    joins: Vec<Join>,
    counted: Vec<(&'static str, Counted)>,
    constraints: Vec<(Constraint, &'static str, Vec<&'static str>)>,
    fields: Vec<(&'static str, &'static str)>,
    shown: Vec<(&'static str, ShownAs, &'static str)>,
    unlogged: Vec<&'static str>,
    marked: Option<&'static str>,
    unlisted: Vec<&'static str>,
}

impl Table {
    /// The table `name`, whose key is the column `id`, a number its database gives each new row, and whose version
    /// is the column `version`, a `BIGINT`; no columns written, none searched, no sort.
    ///
    /// # Panics
    ///
    /// When `name` is not letters, digits and underscores, starting with a letter or an underscore, nor a quoted name,
    /// nor either after a schema's and a dot: a mistake of the code. So do the other methods, for the names they take.
    pub fn new(name: &'static str) -> Self {
        Self {
            name: table_name(name),
            key: vec!["id"],
            written_key: false,
            version: Some("version"),
            columns: Vec::new(),
            searched: Vec::new(),
            sorts: Vec::new(),
            filters: Vec::new(),
            joins: Vec::new(),
            counted: Vec::new(),
            constraints: Vec::new(),
            fields: Vec::new(),
            shown: Vec::new(),
            unlogged: Vec::new(),
            marked: None,
            unlisted: Vec::new(),
        }
    }

    /// The same table, with its key in the column `column`, whose value its database gives each new row, as an
    /// `INTEGER PRIMARY KEY` of SQLite, an identity column of PostgreSQL or an `AUTO_INCREMENT` one of MySQL.
    pub fn key(mut self, column: &'static str) -> Self {
        self.key = vec![column_name(column)];
        self.written_key = false;
        self
    }

    /// The same table, with its key in `columns`, whose values an insert writes from the record's id: one column, or
    /// several for a [`CompositeKey`] of their values, in this order.
    ///
    /// # Panics
    ///
    /// When `columns` is empty, or a name is not letters, digits and underscores: a mistake of the code.
    pub fn written_key(mut self, columns: impl IntoIterator<Item = &'static str>) -> Self {
        self.key = columns.into_iter().map(column_name).collect();
        assert!(!self.key.is_empty(), "the table `{}` has a key of no column", self.name);
        self.written_key = true;
        self
    }

    /// The same table, with the version of its rows in the column `column`, a `BIGINT`.
    pub fn version(mut self, column: &'static str) -> Self {
        self.version = Some(column_name(column));
        self
    }

    /// The same table, without a version column, as one of a database the application did not design: on PostgreSQL
    /// the version of a row is its `xmin`; elsewhere a hash of the values of the columns the records write, which an
    /// update or a delete compares with those it finds (see the [module](self)).
    pub fn without_version(mut self) -> Self {
        self.version = None;
        self
    }

    /// The same table, whose inserts and updates write `columns`, in this order, with the values
    /// [`TableRecord::bind`] gives: neither the key, nor the version, nor the column of a scope the records do not
    /// write (see [`SqlCrud::scope`]).
    pub fn columns(mut self, columns: impl IntoIterator<Item = &'static str>) -> Self {
        self.columns = columns.into_iter().map(column_name).collect();
        self
    }

    /// The same table, whose search looks for the text in `columns`, its own; [`Join::searched`] looks in those of the row
    /// a reference points at too.
    pub fn searched(mut self, columns: impl IntoIterator<Item = &'static str>) -> Self {
        self.searched = columns.into_iter().map(column_name).collect();
        self
    }

    /// The same table, sorted by `column` for the sort key `key`, as a sortable column of a table names it. In place
    /// of a column the key had.
    pub fn sort(mut self, key: &'static str, column: &'static str) -> Self {
        let column = column_name(column);
        self.sorts.retain(|(other, _)| *other != key);
        self.sorts.push((key, column));
        self
    }

    /// The same table, which filters `column`, holding `kind`, by the criterion keyed `key` of [`Filters`]. In place of
    /// a column the key had.
    pub fn filter(mut self, key: &'static str, column: &'static str, kind: Filtered) -> Self {
        let column = column_name(column);
        self.filters.retain(|(other, ..)| *other != key);
        self.filters.push((key, column, kind));
        self
    }

    /// The same table, whose column `column` of dates or moments holds them as numbers that count them as `counted`, as a
    /// column of SQLite may: the filters by it take each for the date it counts.
    pub fn counted(mut self, column: &'static str, counted: Counted) -> Self {
        let column = column_name(column);
        self.counted.retain(|(other, _)| *other != column);
        self.counted.push((column, counted));
        self
    }

    /// The same table, whose constraint `name`, of the kind `constraint`, is about `columns`: a record that breaks it is
    /// [`Saved::Refused`] with their fields. `name` is the one the database has, without quotes: that of the constraint,
    /// or of a unique index. SQLite tells the columns of a unique one itself, nothing of a foreign key, and of a check
    /// without a name its condition, which is `name` then.
    pub fn constraint(
        mut self,
        constraint: Constraint,
        name: &'static str,
        columns: impl IntoIterator<Item = &'static str>,
    ) -> Self {
        let columns = columns.into_iter().map(column_name).collect();
        self.constraints.push((constraint, name, columns));
        self
    }

    /// The same table, whose column `column` is written from the record's field `field`, where a refusal of the database
    /// is told: by default the one of the column's name.
    pub fn field(mut self, column: &'static str, field: &'static str) -> Self {
        let column = column_name(column);
        self.fields.retain(|(other, _)| *other != column);
        self.fields.push((column, field));
        self
    }

    /// The same table, whose records read `column`, of a type they have no value of, as `shown` says, by the name
    /// `read_as`, and never write it (#1764): a text of 501 characters at most, which [`cut`] cuts, or the number of its
    /// bytes, an `i64`.
    pub fn shown(mut self, column: &'static str, shown: ShownAs, read_as: &'static str) -> Self {
        self.shown.push((column_name(column), shown, column_name(read_as)));
        self
    }

    /// The same table, whose list does not read `columns` (#1829), such as the body of an email or the value of a secret:
    /// the rows of a page come without them, and a record found by its key with them. The record reads them all the same,
    /// so it says what it has without one: `#[sqlx(default)]` in `sqlx`'s derive of [`FromRow`]. What describes a column,
    /// as the size [`shown`](Self::shown) of a file, is read for a page still.
    ///
    /// The names of the other columns are asked of the database once, by the first page.
    ///
    /// ```
    /// use bails_sqlx::records::{ShownAs, Table};
    ///
    /// let table = Table::new("email")
    ///     .columns(["subject", "body"])
    ///     .shown("attachment", ShownAs::Size, "attachment_size")
    ///     .unlisted(["body", "attachment"]);
    /// ```
    ///
    /// # Panics
    ///
    /// When one of `columns` is the key: a mistake of the code. One the table does not have is an error of each page.
    pub fn unlisted(mut self, columns: impl IntoIterator<Item = &'static str>) -> Self {
        self.unlisted = columns.into_iter().map(column_name).collect();
        for column in &self.unlisted {
            assert!(
                !self.key.contains(column),
                "the list of the table `{}` reads its key `{column}`",
                self.name
            );
        }
        self
    }

    /// The same table, whose [audit log](self#audit-log) never keeps the values of `columns`, such as a password's hash
    /// or a token: when a change gave one another value, the values after it have [`NOT_LOGGED`] in its place, and when it
    /// did not, or the row is deleted, nothing of it.
    ///
    /// ```
    /// use bails_sqlx::records::Table;
    ///
    /// let table = Table::new("member").columns(["name", "password_hash"]).unlogged(["password_hash"]);
    /// ```
    ///
    /// # Panics
    ///
    /// When one of `columns` is not among those of [`columns`](Self::columns), called before, by the same name: a mistake
    /// of the code, which would log its values.
    pub fn unlogged(mut self, columns: impl IntoIterator<Item = &'static str>) -> Self {
        self.unlogged = columns.into_iter().map(column_name).collect();
        for column in &self.unlogged {
            assert!(
                self.columns.contains(column),
                "the table `{}` writes no column `{column}`, which its audit log leaves out",
                self.name
            );
        }
        self
    }

    /// The same table, which keeps its deleted rows (#1826): [`SqlCrud`] deletes a row by writing `TRUE` into its column
    /// `column`, a boolean, in place of removing it, and an insert writes `FALSE` into it. A row so marked is in no
    /// statement of theirs, as one that is not there. The delete checks the version and the scopes and writes the audit
    /// log as any other, and sets a version column to the next.
    ///
    /// The database still counts the marked rows: a unique constraint refuses a value one of them has, unless it leaves
    /// them out, and no foreign key refuses the delete of a row others point at. A [`SqlList`] does not look at the
    /// column.
    ///
    /// ```
    /// use bails_sqlx::records::Table;
    ///
    /// let table = Table::new("note").columns(["text"]).marks_deleted("deleted");
    /// ```
    ///
    /// # Panics
    ///
    /// When `column` is the key or the version; and [`SqlCrud::new`] when it is one the records write: a mistake of the
    /// code.
    pub fn marks_deleted(mut self, column: &'static str) -> Self {
        let column = column_name(column);
        assert!(
            !self.key.contains(&column) && self.version != Some(column),
            "the column `{column}` that marks the deleted rows of the table `{}` is the key or the version",
            self.name
        );
        self.marked = Some(column);
        self
    }

    /// Why the database refused a write by the constraint of the kind `constraint` that `broken` tells of, and whether
    /// that is its key: another record has it.
    fn refusal(&self, constraint: Constraint, broken: Broken) -> (Refusal, bool) {
        let same = |column: &str, told: &str| bare(column).eq_ignore_ascii_case(told);
        let table = name_parts(self.name).and_then(|parts| parts.into_iter().last());
        if let (Some(told), Some((table, _))) = (&broken.table, table)
            && !table.eq_ignore_ascii_case(told)
        {
            return (Refusal::default(), false);
        }
        let columns: Vec<String> = if broken.columns.is_empty() {
            (self.constraints.iter())
                .find(|(kind, name, _)| *kind == constraint && Some(*name) == broken.constraint.as_deref())
                .map(|(.., columns)| columns.iter().map(|column| bare(column)).collect())
                .unwrap_or_default()
        } else {
            broken.columns
        };
        let is_key = |columns: &[String]| {
            columns.len() == self.key.len()
                && self
                    .key
                    .iter()
                    .all(|key| columns.iter().any(|column| same(key, column)))
        };
        // Of a unique constraint the table does not name, the key's is the likeliest, unless the table names that one.
        let names_key = || {
            (self.constraints.iter()).any(|(kind, _, columns)| {
                let columns: Vec<String> = columns.iter().map(|column| bare(column)).collect();
                *kind == Constraint::Unique && is_key(&columns)
            })
        };
        let key = constraint == Constraint::Unique
            && if columns.is_empty() {
                !names_key()
            } else {
                is_key(&columns)
            };
        let field = |column: String| {
            let named = self.fields.iter().find(|(other, _)| same(other, &column));
            named.map_or(column, |(_, field)| (*field).to_owned())
        };
        let refusal = Refusal {
            constraint: Some(constraint),
            fields: columns.into_iter().map(field).collect(),
            reason: None,
        };
        (refusal, key)
    }

    /// The date or moment of `column` in SQL.
    fn dated<D: RecordsDialect>(&self, column: &str) -> String {
        match self.counted.iter().find(|(other, _)| *other == column) {
            Some(&(_, counted)) => D::counted(column, counted),
            None => column.to_owned(),
        }
    }

    /// The same table, whose records read the label of a reference with `join`. A sort may order by the name it is
    /// read as.
    ///
    /// # Panics
    ///
    /// When that name is the key, the version, a column the records write, or the name of another label: a mistake of
    /// the code.
    pub fn join(mut self, join: Join) -> Self {
        let name = join.read_as.as_str();
        assert!(
            !self.key.contains(&name)
                && self.version != Some(name)
                && !self.columns.contains(&name)
                && self.joins.iter().all(|other| other.read_as != name),
            "the label `{name}` of the table `{}` is read as the key, the version, a written column or another label",
            self.name
        );
        self.joins.push(join);
        self
    }

    /// The labels of the references, each a subquery named as it is read, or no text where the request of `cx` may
    /// not read it; and the columns only shown. The rows are those the statement names `rows`.
    fn labels<D: RecordsDialect>(&self, rows: &str, cx: &PageContext<'_>) -> impl Iterator<Item = String> {
        let shown = self
            .shown
            .iter()
            .map(|&(column, shown, read_as)| format!("{} AS {read_as}", shown_value::<D>(column, shown)));
        let labels = self.joins.iter().enumerate().map(move |(n, join)| {
            let Join {
                column,
                table,
                key,
                label,
                read_as,
                ..
            } = join;
            if !join.is_read(cx) {
                return format!("{} AS {read_as}", D::text("NULL"));
            }
            format!(
                "(SELECT {JOINED}{n}.{label} FROM {table} AS {JOINED}{n} WHERE {JOINED}{n}.{key} = {rows}.{column}) AS {read_as}"
            )
        });
        labels.chain(shown)
    }

    /// What a sort by `column` orders by: `None` when it is the label of a reference the request of `cx` may not read,
    /// which tells nothing.
    fn ordered<D: RecordsDialect>(&self, column: &'static str, cx: &PageContext<'_>) -> Option<Ordered<'_>> {
        if let Some(join) = self.joins.iter().find(|join| join.read_as == column) {
            return join.is_read(cx).then_some(Ordered::Label(join));
        }
        let shown = self.shown.iter().find(|(.., read_as)| *read_as == column);
        Some(Ordered::Value(shown.map_or_else(
            || column.to_owned(),
            |&(column, shown, _)| shown_value::<D>(column, shown),
        )))
    }

    /// The statement that reads a page of the rows of `source` that meet `conditions`, in the order of `sort` and then
    /// of `ties`; its last two parameters are how many rows it reads and how many it skips. The labels are read of
    /// the rows of the page alone, outside the subquery that finds them: beside it, the database would read them of
    /// each row it skips or sorts too (#1802). A sort by a label joins the other table instead. With `counted`, each
    /// row has the number of all the rows as [`FOUND_ROWS`]. Of the columns of `source`, a row has those [`listed`].
    #[allow(clippy::too_many_arguments)]
    fn page<D: RecordsDialect>(
        &self,
        source: &str,
        listed: &str,
        conditions: &[String],
        sort: Option<(Ordered<'_>, SortOrder)>,
        ties: &str,
        counted: bool,
        cx: &PageContext<'_>,
    ) -> String {
        let mut joined = String::new();
        let order = match sort {
            None => ties.to_owned(),
            Some((by, order)) => {
                let by = match by {
                    Ordered::Value(value) => value,
                    Ordered::Label(Join {
                        column,
                        table,
                        key,
                        label,
                        ..
                    }) => {
                        joined = format!(
                            " LEFT JOIN (SELECT {key} AS {SORT_KEY}, {label} AS {SORT_LABEL} FROM {table}) AS \
                             {JOINED}sort ON {SORT_KEY} = {column}"
                        );
                        SORT_LABEL.to_owned()
                    }
                };
                let direction = match order {
                    SortOrder::Ascending => "ASC",
                    SortOrder::Descending => "DESC",
                };
                format!("{by} {direction}, {ties}")
            }
        };
        let number = if counted {
            format!(", {} AS {FOUND_ROWS}", D::whole("COUNT(*) OVER ()"))
        } else {
            String::new()
        };
        let labels: String = self.labels::<D>(PAGE, cx).map(|label| format!(", {label}")).collect();
        // The labels and the order may look at a column the list does not read.
        let read = if labels.is_empty() { listed } else { "*" };
        let page = format!(
            "SELECT {read}{number} FROM {source}{joined}{} ORDER BY {order} LIMIT ? OFFSET ?",
            where_clause(conditions)
        );
        if labels.is_empty() {
            return page;
        }
        let number = if counted && listed != "*" {
            format!(", {FOUND_ROWS}")
        } else {
            String::new()
        };
        format!("SELECT {listed}{number}{labels} FROM ({page}) AS {PAGE} ORDER BY {order}")
    }

    /// The conditions that the key's columns hold the values bound next.
    fn key_conditions(&self) -> impl Iterator<Item = String> + '_ {
        self.key.iter().map(|column| format!("{column} = ?"))
    }

    /// Whether it searches in a column, its own or of the row a reference points at.
    fn searches(&self) -> bool {
        !self.searched.is_empty() || self.joins.iter().any(|join| !join.searched.is_empty())
    }

    /// Whether it filters by `criterion` under the key `key`.
    fn takes(&self, key: &str, criterion: &Criterion) -> bool {
        self.filters
            .iter()
            .any(|&(other, _, kind)| other == key && kind.takes(criterion))
    }

    /// The column the sort key `key` orders by, if the table names one.
    fn sorted_by(&self, key: &str) -> Option<&'static str> {
        self.sorts
            .iter()
            .find(|(other, _)| *other == key)
            .map(|(_, column)| *column)
    }
}

/// The columns a list of `table` reads of its rows, in SQL: all of them, or those the database says it has but the
/// [unlisted](Table::unlisted), whose names `known` keeps from then on.
///
/// # Errors
///
/// When the database does not tell them, or one of the unlisted is not among them, which the list would then read.
async fn listed<D>(pool: &Pool<D::Database>, table: &Table, known: &OnceLock<String>) -> Result<String>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
{
    if table.unlisted.is_empty() {
        return Ok("*".to_owned());
    }
    if let Some(known) = known.get() {
        return Ok(known.clone());
    }
    let sql = statement::<D>(&format!("SELECT * FROM {}", table.name));
    let mut columns = D::Database::columns(pool, sql).await.map_err(failed)?;
    for unlisted in &table.unlisted {
        let name = bare(unlisted);
        let before = columns.len();
        columns.retain(|column| !column.eq_ignore_ascii_case(&name));
        if columns.len() == before {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the table `{}` has no column `{unlisted}`, which its list leaves out",
                    table.name
                ),
            ));
        }
    }
    let quoted: Vec<String> = (columns.iter())
        .map(|column| format!("\"{}\"", column.replace('"', "\"\"")))
        .collect();
    Ok(known.get_or_init(|| quoted.join(", ")).clone())
}

/// What a sort of a [`Table`] orders by.
enum Ordered<'t> {
    /// A column, or the value of one only shown.
    Value(String),
    /// The label of a reference.
    Label(&'t Join),
}

/// The value of `column` that a record only shows `shown`, no longer than [`MAX_SHOWN`].
fn shown_value<D: RecordsDialect>(column: &str, shown: ShownAs) -> String {
    let value = D::shown(column, shown);
    match shown {
        ShownAs::Size => value,
        _ => format!("SUBSTR({value}, 1, {MAX_SHOWN})"),
    }
}

/// Whether a request may read the label of a [`Join`]; the same as another when it is the same function.
#[derive(Clone, Copy, Debug)]
struct ReadWhen(fn(&PageContext<'_>) -> bool);

impl PartialEq for ReadWhen {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::fn_addr_eq(self.0, other.0)
    }
}

impl Eq for ReadWhen {}

/// A reference of a [`Table`]: its column `column` holds the key of a row of the table `table`, whose column `label`
/// describes it, as the name of a customer. [`SqlCrud`] reads that label with each record and never writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Join {
    column: &'static str,
    table: &'static str,
    key: &'static str,
    label: &'static str,
    read_as: String,
    read_when: Option<ReadWhen>,
    searched: Vec<&'static str>,
}

impl Join {
    /// The reference of the column `column` to a row of `table`, whose key is the column `id`, described by its
    /// column `label`, which the records read as `{table}_{label}`, as `customer_name`.
    ///
    /// # Panics
    ///
    /// When a name is not letters, digits and underscores, starting with a letter or an underscore, nor a quoted name,
    /// the table's also after a schema's and a dot: a mistake of the code. So do the other methods, for the names they take.
    pub fn new(column: &'static str, table: &'static str, label: &'static str) -> Self {
        let (table, label) = (table_name(table), column_name(label));
        Self {
            column: column_name(column),
            table,
            key: "id",
            label,
            read_as: label_name(table, label),
            read_when: None,
            searched: Vec::new(),
        }
    }

    /// The same reference, to the row of its table whose column `column`, a unique key, holds the value.
    pub fn key(mut self, column: &'static str) -> Self {
        self.key = column_name(column);
        self
    }

    /// The same reference, whose label the records read as `name`.
    pub fn read_as(mut self, name: &'static str) -> Self {
        self.read_as = column_name(name).to_owned();
        self
    }

    /// The same reference, whose label only the requests `allowed` gives `true` for read (#1659), as those of a user
    /// who may read the other table. For any other the label is `NULL` wherever it would be read: in the records, in
    /// their order, in the counts of a facet and of a group, and in the search of a facet's values, and the records' search
    /// does not look in the other table ([`searched`](Self::searched)). The column's own
    /// value, the key, is read all the same.
    pub fn read_when(mut self, allowed: fn(&PageContext<'_>) -> bool) -> Self {
        self.read_when = Some(ReadWhen(allowed));
        self
    }

    /// The same reference, whose row the search of the records looks in too (#1828): a record is found when `columns` of
    /// that row, the label's among them only if named, hold the text, as the members of a group by the name, the login or
    /// the email of their user.
    pub fn searched(mut self, columns: impl IntoIterator<Item = &'static str>) -> Self {
        self.searched = columns.into_iter().map(column_name).collect();
        self
    }

    /// Whether the request of `cx` reads its label.
    fn is_read(&self, cx: &PageContext<'_>) -> bool {
        self.read_when.is_none_or(|ReadWhen(allowed)| allowed(cx))
    }
}

/// The parts of the SQL name `name`, each as the database reports it, or `None` unless each part, between dots, is
/// letters, digits and underscores starting with a letter or an underscore, or a quoted name: any characters but NUL
/// between double quotes, a `"` written twice.
fn name_parts(name: &str) -> Option<Vec<(String, bool)>> {
    let mut parts = Vec::new();
    let mut rest = name;
    loop {
        let (part, after) = if let Some(quoted) = rest.strip_prefix('"') {
            let mut text = String::new();
            let mut chars = quoted.char_indices();
            let end = loop {
                match chars.next()? {
                    (n, '"') if quoted[n + 1..].starts_with('"') => {
                        text.push('"');
                        chars.next();
                    }
                    (n, '"') => break n + 1,
                    (_, '\0') => return None,
                    (_, c) => text.push(c),
                }
            };
            if text.is_empty() {
                return None;
            }
            ((text, true), &quoted[end..])
        } else {
            let end = rest.find('.').unwrap_or(rest.len());
            let plain = &rest[..end];
            let mut chars = plain.chars();
            let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !valid {
                return None;
            }
            ((plain.to_owned(), false), &rest[end..])
        };
        parts.push(part);
        match after.strip_prefix('.') {
            Some(next) => rest = next,
            None if after.is_empty() => return Some(parts),
            None => return None,
        }
    }
}

/// `name`, the name of a column, checked.
///
/// # Panics
///
/// Unless it is letters, digits and underscores, starting with a letter or an underscore, or a quoted name, as
/// `"Order"`: a mistake of the code.
fn column_name(name: &str) -> &str {
    assert!(
        name_parts(name).is_some_and(|parts| parts.len() == 1),
        "a column's name is letters, digits and underscores, starting with a letter or an underscore, or a quoted \
         name: {name:?}"
    );
    name
}

/// `name`, the name of a table, checked: a column's name, or one after the name of its schema and a dot, as
/// `sales.rental` or `"Sales"."Rental"`.
///
/// # Panics
///
/// Unless it is such a name: a mistake of the code.
fn table_name(name: &str) -> &str {
    assert!(
        name_parts(name).is_some_and(|parts| parts.len() <= 2),
        "a table's name is a column's name, after its schema's and a dot if qualified: {name:?}"
    );
    name
}

/// The column `name` as the database reports it in a row: without its quotes.
fn bare(name: &str) -> String {
    name_parts(name)
        .and_then(|parts| parts.into_iter().last())
        .map_or_else(|| name.to_owned(), |(part, _)| part)
}

/// The name a [`Join`] reads the column `label` of `table` as by default: `{table}_{label}`, without the table's
/// schema; quoted if either was, unless it is lower case letters, digits and underscores.
fn label_name(table: &str, label: &str) -> String {
    let quoted = [table, label]
        .iter()
        .any(|name| name_parts(name).is_some_and(|parts| parts.last().is_some_and(|(_, quoted)| *quoted)));
    let name = format!("{}_{}", bare(table), bare(label));
    let lower = name.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if quoted && !lower {
        format!("\"{}\"", name.replace('"', "\"\""))
    } else {
        name
    }
}

/// The values bound to a statement's parameters, in their order: [`TableRecord::bind`] adds those of the columns it
/// writes.
pub struct Values<'q, DB: Database> {
    arguments: DB::Arguments,
    /// The values are borrowed for the call that adds them, whether the driver keeps a borrow or, as `sqlx` 0.9, a copy.
    borrowed: PhantomData<&'q ()>,
    error: Option<BoxDynError>,
    /// How many values were added, those kept included.
    added: usize,
    /// The places of the values kept.
    kept: Vec<usize>,
}

impl<'q, DB: Database> Values<'q, DB> {
    fn new() -> Self {
        Self {
            arguments: DB::Arguments::default(),
            borrowed: PhantomData,
            error: None,
            added: 0,
            kept: Vec::new(),
        }
    }

    /// Binds `value` to the next parameter.
    pub fn add<T>(&mut self, value: T) -> &mut Self
    where
        T: Encode<'q, DB> + Type<DB> + 'q,
    {
        self.added += 1;
        if self.error.is_none()
            && let Err(error) = self.arguments.add(value)
        {
            self.error = Some(error);
        }
        self
    }

    /// Binds `value` to the next parameter unless it is `kept`: then an update leaves its column as the database holds
    /// it, and an insert gives it its default. For a value a record reads and the database takes from no one, as the
    /// empty value of an enum of MySQL (#1532).
    pub fn add_unless<T>(&mut self, kept: bool, value: T) -> &mut Self
    where
        T: Encode<'q, DB> + Type<DB> + 'q,
    {
        if !kept {
            return self.add(value);
        }
        self.kept.push(self.added);
        self.added += 1;
        self
    }

    /// The values, or the error of the first that could not be bound.
    fn into_arguments(self) -> Result<DB::Arguments> {
        match self.error {
            None => Ok(self.arguments),
            Some(error) => Err(Error::internal("a value could not be bound to a statement", error)),
        }
    }
}

impl<DB: Database> fmt::Debug for Values<'_, DB> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Values").finish_non_exhaustive()
    }
}

/// A record of [`SqlCrud`] on the database `DB`: it reads itself from a row, all its table's columns, with
/// [`FromRow`], and gives the values of the columns its [`Table`] writes.
pub trait TableRecord<DB: Database>: Identifiable + for<'r> FromRow<'r, DB::Row> + Send + Sync {
    /// Adds the values of the columns the [`Table`] writes ([`Table::columns`]), in their order, to `values`.
    fn bind<'q>(&'q self, values: &mut Values<'q, DB>);
}

/// The id of a record of [`SqlCrud`] on the database `DB`, the values of its table's key columns: one value, as an
/// `i64`, a `String`, a `uuid::Uuid` or a `chrono` date or time (behind the features `uuid` and `chrono`), or any
/// other type in a [`SingleKey`], or a [`CompositeKey`] of several. The id of another type implements it with its value or
/// values, in the order of [`Table::key`] or [`Table::written_key`].
pub trait Key<DB: RecordsSql>: Sized {
    /// How many columns the key has.
    const COLUMNS: usize;

    /// Adds the key's values, in the order of its columns, to `values`.
    fn bind<'q>(&'q self, values: &mut Values<'q, DB>);

    /// The key `row` holds in `columns`, [`COLUMNS`](Self::COLUMNS) of them.
    ///
    /// # Errors
    ///
    /// When a column is not in `row` or its value is not the key's.
    fn read(row: &DB::Row, columns: &[&str]) -> sqlx::Result<Self>;
}

/// Implements [`Key`] for types of one value.
macro_rules! single_keys {
    ($($single:ty),*) => {$(
        impl<DB: RecordsSql> Key<DB> for $single
        where
            $single: for<'q> Encode<'q, DB> + for<'r> Decode<'r, DB> + Type<DB>,
        {
            const COLUMNS: usize = 1;

            fn bind<'q>(&'q self, values: &mut Values<'q, DB>) {
                values.add(self);
            }

            fn read(row: &DB::Row, columns: &[&str]) -> sqlx::Result<Self> {
                DB::key(row, columns.first().copied().unwrap_or_default())
            }
        }
    )*};
}

single_keys!(i8, i16, i32, i64, u8, u16, u32, u64, String);

#[cfg(feature = "uuid")]
single_keys!(uuid::Uuid);

#[cfg(feature = "mysql")]
single_keys!(crate::TimeSpan);

#[cfg(feature = "chrono")]
single_keys!(
    chrono::NaiveDate,
    chrono::NaiveTime,
    chrono::NaiveDateTime,
    chrono::DateTime<chrono::Utc>
);

/// The id of a record whose table's key is one column of a type that is not a [`Key`] of its own, such as an enum
/// deriving `sqlx::Type`, `Display` and `FromStr`: `SingleKey<Kind>`. It is written into a page as its value's text,
/// and into the database as its value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SingleKey<T>(pub T);

impl<T: fmt::Display> fmt::Display for SingleKey<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl<T: FromStr> FromStr for SingleKey<T> {
    type Err = NotAKey;

    fn from_str(text: &str) -> std::result::Result<Self, NotAKey> {
        text.parse().map(Self).map_err(|_| NotAKey)
    }
}

impl<DB: Database, T: Type<DB>> Type<DB> for SingleKey<T> {
    fn type_info() -> DB::TypeInfo {
        T::type_info()
    }

    fn compatible(ty: &DB::TypeInfo) -> bool {
        T::compatible(ty)
    }
}

impl<'q, DB: Database, T: Encode<'q, DB>> Encode<'q, DB> for SingleKey<T> {
    fn encode_by_ref(
        &self,
        buf: &mut <DB as Database>::ArgumentBuffer,
    ) -> std::result::Result<sqlx::encode::IsNull, BoxDynError> {
        self.0.encode_by_ref(buf)
    }

    fn produces(&self) -> Option<DB::TypeInfo> {
        self.0.produces()
    }

    fn size_hint(&self) -> usize {
        self.0.size_hint()
    }
}

impl<'r, DB: Database, T: Decode<'r, DB>> Decode<'r, DB> for SingleKey<T> {
    fn decode(value: <DB as Database>::ValueRef<'r>) -> std::result::Result<Self, BoxDynError> {
        T::decode(value).map(Self)
    }
}

impl<DB: RecordsSql, T> Key<DB> for SingleKey<T>
where
    T: for<'q> Encode<'q, DB> + for<'r> Decode<'r, DB> + Type<DB>,
{
    const COLUMNS: usize = 1;

    fn bind<'q>(&'q self, values: &mut Values<'q, DB>) {
        values.add(&self.0);
    }

    fn read(row: &DB::Row, columns: &[&str]) -> sqlx::Result<Self> {
        DB::key(row, columns.first().copied().unwrap_or_default()).map(Self)
    }
}

/// The id of a record whose table's key has several columns: their values, as a tuple of two to four, such as
/// `CompositeKey<(i32, i32)>` for `film_actor (actor_id, film_id)`.
///
/// It is written into a page as its values' texts, with `,` between them and `\` before each `,` and `\` they hold,
/// and read back from that.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CompositeKey<T>(pub T);

/// Writes `part` with `\` before each `,` and `\` it holds.
fn escaped(f: &mut fmt::Formatter<'_>, part: &dyn fmt::Display) -> fmt::Result {
    for c in part.to_string().chars() {
        if matches!(c, ',' | '\\') {
            f.write_str("\\")?;
        }
        write!(f, "{c}")?;
    }
    Ok(())
}

/// The parts of a [`CompositeKey`]'s text, unescaped, or nothing when it does not end a part.
fn parts(text: &str) -> Option<Vec<String>> {
    let mut parts = vec![String::new()];
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => parts.last_mut()?.push(chars.next()?),
            ',' => parts.push(String::new()),
            c => parts.last_mut()?.push(c),
        }
    }
    Some(parts)
}

/// The error of a text that is not a [`CompositeKey`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotAKey;

impl fmt::Display for NotAKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not the values of a key")
    }
}

impl std::error::Error for NotAKey {}

/// Implements [`Key`], `Display` and `FromStr` for a [`CompositeKey`] of a tuple.
macro_rules! composite_keys {
    ($($n:literal: ($($part:ident $index:tt),+);)*) => {$(
        impl<$($part: fmt::Display),+> fmt::Display for CompositeKey<($($part,)+)> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                $(
                    if $index > 0 {
                        f.write_str(",")?;
                    }
                    escaped(f, &self.0.$index)?;
                )+
                Ok(())
            }
        }

        impl<$($part: FromStr),+> FromStr for CompositeKey<($($part,)+)> {
            type Err = NotAKey;

            fn from_str(text: &str) -> std::result::Result<Self, NotAKey> {
                let parts = parts(text).ok_or(NotAKey)?;
                if parts.len() != $n {
                    return Err(NotAKey);
                }
                Ok(Self(($(parts[$index].parse::<$part>().map_err(|_| NotAKey)?,)+)))
            }
        }

        impl<DB: RecordsSql, $($part),+> Key<DB> for CompositeKey<($($part,)+)>
        where
            $($part: for<'q> Encode<'q, DB> + for<'r> Decode<'r, DB> + Type<DB>),+
        {
            const COLUMNS: usize = $n;

            fn bind<'q>(&'q self, values: &mut Values<'q, DB>) {
                $(values.add(&self.0.$index);)+
            }

            fn read(row: &DB::Row, columns: &[&str]) -> sqlx::Result<Self> {
                Ok(Self(($(DB::key::<$part>(row, columns.get($index).copied().unwrap_or_default())?,)+)))
            }
        }
    )*};
}

composite_keys! {
    2: (A 0, B 1);
    3: (A 0, B 1, C 2);
    4: (A 0, B 1, C 2, D 3);
}

/// What [`SqlCrud`] ask of a `sqlx` database: run a statement with its values, and read its rows' numbers and keys.
/// SQLite, PostgreSQL and MySQL are such databases.
pub trait RecordsSql: Database {
    #[doc(hidden)]
    fn fetch_all<'a>(
        pool: &'a Pool<Self>,
        sql: String,
        arguments: Self::Arguments,
    ) -> BoxFuture<'a, sqlx::Result<Vec<Self::Row>>>;

    /// The first row a statement gives, if it gives one, read to the statement's end (#362): an `INSERT …
    /// RETURNING` whose commit fails is an error, never a key of a row rolled back.
    #[doc(hidden)]
    fn fetch_first<'a>(
        pool: &'a Pool<Self>,
        sql: String,
        arguments: Self::Arguments,
    ) -> BoxFuture<'a, sqlx::Result<Option<Self::Row>>>;

    #[doc(hidden)]
    fn execute<'a>(pool: &'a Pool<Self>, sql: String, arguments: Self::Arguments) -> BoxFuture<'a, sqlx::Result<u64>>;

    /// [`fetch_first`](Self::fetch_first) on a connection, as a transaction's.
    #[doc(hidden)]
    fn fetch_first_on<'c, 'a: 'c>(
        connection: &'c mut Self::Connection,
        sql: String,
        arguments: Self::Arguments,
    ) -> BoxFuture<'c, sqlx::Result<Option<Self::Row>>>;

    #[doc(hidden)]
    fn execute_on<'c, 'a: 'c>(
        connection: &'c mut Self::Connection,
        sql: String,
        arguments: Self::Arguments,
    ) -> BoxFuture<'c, sqlx::Result<u64>>;

    /// The names of the columns of the rows `sql` gives, which is not run.
    #[doc(hidden)]
    fn columns<'a>(pool: &'a Pool<Self>, sql: String) -> BoxFuture<'a, sqlx::Result<Vec<String>>>;

    #[doc(hidden)]
    fn number(row: &Self::Row, column: &str) -> sqlx::Result<i64>;

    #[doc(hidden)]
    fn first_number(row: &Self::Row) -> sqlx::Result<i64>;

    #[doc(hidden)]
    fn text(row: &Self::Row, column: &str) -> sqlx::Result<Option<String>>;

    #[doc(hidden)]
    fn fraction(row: &Self::Row, column: &str) -> sqlx::Result<Option<f64>>;

    #[doc(hidden)]
    fn key<K>(row: &Self::Row, column: &str) -> sqlx::Result<K>
    where
        K: for<'r> Decode<'r, Self> + Type<Self>;
}

/// Implements [`RecordsSql`] for a database. Its statements are asserted safe: this module writes them from the names and
/// expressions of a [`Table`], the application's own `&'static str`s, and binds every value of a request.
macro_rules! records_sql {
    ($database:ty, $get:ident) => {
        impl RecordsSql for $database {
            fn fetch_all<'a>(
                pool: &'a Pool<Self>,
                sql: String,
                arguments: Self::Arguments,
            ) -> BoxFuture<'a, sqlx::Result<Vec<Self::Row>>> {
                Box::pin(async move {
                    sqlx::query_with(AssertSqlSafe(sql), arguments)
                        .fetch_all(pool)
                        .await
                })
            }

            fn fetch_first<'a>(
                pool: &'a Pool<Self>,
                sql: String,
                arguments: Self::Arguments,
            ) -> BoxFuture<'a, sqlx::Result<Option<Self::Row>>> {
                // Not `fetch_optional`, which drops what the statement's end brings, as its commit's error.
                Box::pin(async move {
                    let rows = sqlx::query_with(AssertSqlSafe(sql), arguments)
                        .fetch_all(pool)
                        .await?;
                    Ok(rows.into_iter().next())
                })
            }

            fn execute<'a>(
                pool: &'a Pool<Self>,
                sql: String,
                arguments: Self::Arguments,
            ) -> BoxFuture<'a, sqlx::Result<u64>> {
                Box::pin(async move {
                    let done = sqlx::query_with(AssertSqlSafe(sql), arguments)
                        .execute(pool)
                        .await?;
                    Ok(crate::sql::RowsAffected::rows_affected(&done))
                })
            }

            fn fetch_first_on<'c, 'a: 'c>(
                connection: &'c mut Self::Connection,
                sql: String,
                arguments: Self::Arguments,
            ) -> BoxFuture<'c, sqlx::Result<Option<Self::Row>>> {
                Box::pin(async move {
                    let rows = sqlx::query_with(AssertSqlSafe(sql), arguments)
                        .fetch_all(connection)
                        .await?;
                    Ok(rows.into_iter().next())
                })
            }

            fn execute_on<'c, 'a: 'c>(
                connection: &'c mut Self::Connection,
                sql: String,
                arguments: Self::Arguments,
            ) -> BoxFuture<'c, sqlx::Result<u64>> {
                Box::pin(async move {
                    let done = sqlx::query_with(AssertSqlSafe(sql), arguments)
                        .execute(connection)
                        .await?;
                    Ok(crate::sql::RowsAffected::rows_affected(&done))
                })
            }

            fn columns<'a>(pool: &'a Pool<Self>, sql: String) -> BoxFuture<'a, sqlx::Result<Vec<String>>> {
                Box::pin(async move {
                    let prepared = pool.prepare(AssertSqlSafe(sql).into_sql_str()).await?;
                    Ok(prepared
                        .columns()
                        .iter()
                        .map(|column| column.name().to_owned())
                        .collect())
                })
            }

            fn number(row: &Self::Row, column: &str) -> sqlx::Result<i64> {
                row.try_get(column)
            }

            fn first_number(row: &Self::Row) -> sqlx::Result<i64> {
                row.try_get(0)
            }

            fn text(row: &Self::Row, column: &str) -> sqlx::Result<Option<String>> {
                row.$get(column)
            }

            fn fraction(row: &Self::Row, column: &str) -> sqlx::Result<Option<f64>> {
                row.try_get(column)
            }

            fn key<K>(row: &Self::Row, column: &str) -> sqlx::Result<K>
            where
                K: for<'r> Decode<'r, Self> + Type<Self>,
            {
                row.$get(column)
            }
        }
    };
}

#[cfg(feature = "sqlite")]
records_sql!(sqlx::Sqlite, try_get);

#[cfg(feature = "postgres")]
records_sql!(sqlx::Postgres, try_get);

#[cfg(feature = "mysql")]
// The driver takes a text of the character set `binary` for bytes, which a checked read refuses.
records_sql!(sqlx::MySql, try_get_unchecked);

/// Binds the scope's value for a request.
type ScopeValue<DB> = dyn for<'q> Fn(&PageContext<'_>, &mut Values<'q, DB>) -> Result<()> + Send + Sync;

/// The audit log of [`SqlCrud`]: its table, and who makes a request's changes.
struct Audit {
    log: &'static str,
    user: Box<AuditUser>,
}

/// Who makes the changes of a request.
type AuditUser = dyn Fn(&PageContext<'_>) -> Result<Option<String>> + Send + Sync;

/// What the application writes with a record, in its transaction, after its row: see [`SqlCrud::after_save`].
trait AfterSave<DB: Database, R>: Send + Sync {
    fn run<'a>(
        &'a self,
        connection: &'a mut DB::Connection,
        id: &'a <R as Identifiable>::Id,
        record: &'a R,
        cx: &'a PageContext<'a>,
    ) -> BoxFuture<'a, Result<()>>
    where
        R: Identifiable;
}

impl<DB, R, F> AfterSave<DB, R> for F
where
    DB: Database,
    R: Identifiable,
    F: for<'a> Fn(&'a mut DB::Connection, &'a R::Id, &'a R, &'a PageContext<'a>) -> BoxFuture<'a, Result<()>>
        + Send
        + Sync,
{
    fn run<'a>(
        &'a self,
        connection: &'a mut DB::Connection,
        id: &'a R::Id,
        record: &'a R,
        cx: &'a PageContext<'a>,
    ) -> BoxFuture<'a, Result<()>> {
        self(connection, id, record, cx)
    }
}

/// What the application writes in a delete's transaction, before the record's row goes: see
/// [`SqlCrud::before_delete`].
trait BeforeDelete<DB: Database, R>: Send + Sync {
    fn run<'a>(
        &'a self,
        connection: &'a mut DB::Connection,
        id: &'a <R as Identifiable>::Id,
        cx: &'a PageContext<'a>,
    ) -> BoxFuture<'a, Result<()>>
    where
        R: Identifiable;
}

impl<DB, R, F> BeforeDelete<DB, R> for F
where
    DB: Database,
    R: Identifiable,
    F: for<'a> Fn(&'a mut DB::Connection, &'a R::Id, &'a PageContext<'a>) -> BoxFuture<'a, Result<()>> + Send + Sync,
{
    fn run<'a>(
        &'a self,
        connection: &'a mut DB::Connection,
        id: &'a R::Id,
        cx: &'a PageContext<'a>,
    ) -> BoxFuture<'a, Result<()>> {
        self(connection, id, cx)
    }
}

/// A scope of [`SqlCrud`].
enum Scope<DB: Database> {
    /// A column, its value for a request, and whether the records write it.
    Column {
        column: &'static str,
        value: Box<ScopeValue<DB>>,
        written: bool,
    },
    /// The condition of a request, if it has one.
    Condition(Box<ScopeCondition<DB>>),
}

impl<DB: Database> Scope<DB> {
    /// The column whose value it is.
    fn column(&self) -> Option<&'static str> {
        match self {
            Self::Column { column, .. } => Some(column),
            Self::Condition(_) => None,
        }
    }

    /// Whether a write may leave the record out of it: not where every insert writes its value and no update does.
    fn may_be_left(&self) -> bool {
        match self {
            Self::Column { written, .. } => *written,
            Self::Condition(_) => true,
        }
    }
}

/// Gives the condition of a request, if it has one.
type ScopeCondition<DB> = dyn Fn(&PageContext<'_>) -> Result<Option<Condition<DB>>> + Send + Sync;

/// Binds a value of a [`Condition`].
type BoundValue<DB> = Box<dyn for<'q> FnOnce(&mut Values<'q, DB>) + Send>;

/// A condition of SQL on the rows of a table, with the values of its parameters, for [`SqlCrud::scope_where`]. The SQL
/// is the application's own, never of a request; each value is bound to a `?`, whatever the database.
pub struct Condition<DB: Database> {
    sql: &'static str,
    values: Vec<BoundValue<DB>>,
}

impl<DB: Database> Condition<DB> {
    /// The condition `sql`, with a `?` for each value [`bind`](Self::bind) gives next, and no other `?`, even in a text.
    pub fn new(sql: &'static str) -> Self {
        Self {
            sql,
            values: Vec::new(),
        }
    }

    /// The same condition, with `value` bound to its next `?`.
    pub fn bind<V>(mut self, value: V) -> Self
    where
        V: for<'q> Encode<'q, DB> + Type<DB> + Send + 'static,
    {
        self.values.push(Box::new(move |values| {
            values.add(value);
        }));
        self
    }

    /// The condition as SQL, its values bound into `values`.
    ///
    /// # Errors
    ///
    /// When it has not as many `?` as values, which would give a value to the parameter of another condition.
    fn add_to(self, values: &mut Values<'_, DB>) -> Result<String> {
        let parameters = self.sql.matches('?').count();
        if parameters != self.values.len() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the condition `{}` has {parameters} parameters and {} values",
                    self.sql,
                    self.values.len()
                ),
            ));
        }
        for value in self.values {
            value(values);
        }
        Ok(format!("({})", self.sql))
    }
}

impl<DB: Database> fmt::Debug for Condition<DB> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Condition")
            .field("sql", &self.sql)
            .finish_non_exhaustive()
    }
}

/// A [`CrudProvider`] in one table of a SQL database, on SQLite, PostgreSQL or MySQL: see the [module](self).
///
/// It is cheap to clone: the clones share the pool. `N` names records of a type of their own ([`named`](Self::named)).
pub struct SqlCrud<D: Dialect, R, N = ()> {
    pool: Pool<D::Database>,
    table: Arc<Table>,
    scopes: Arc<[Arc<Scope<D::Database>>]>,
    audit: Option<Arc<Audit>>,
    after_save: Option<Arc<dyn AfterSave<D::Database, R>>>,
    before_delete: Option<Arc<dyn BeforeDelete<D::Database, R>>>,
    /// The columns its list reads, once a page asked for them: see [`listed`].
    listed: Arc<OnceLock<String>>,
    record: PhantomData<fn() -> (R, N)>,
}

impl<D: Dialect, R, N> Clone for SqlCrud<D, R, N> {
    fn clone(&self) -> Self {
        Self {
            pool: self.pool.clone(),
            table: self.table.clone(),
            scopes: self.scopes.clone(),
            audit: self.audit.clone(),
            after_save: self.after_save.clone(),
            before_delete: self.before_delete.clone(),
            listed: self.listed.clone(),
            record: PhantomData,
        }
    }
}

impl<D: Dialect, R, N> fmt::Debug for SqlCrud<D, R, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SqlCrud")
            .field("table", &self.table)
            .field(
                "scopes",
                &self
                    .scopes
                    .iter()
                    .filter_map(|scope| scope.column())
                    .collect::<Vec<_>>(),
            )
            .field("audit", &self.audit.as_ref().map(|audit| audit.log))
            .finish_non_exhaustive()
    }
}

impl<D: Dialect, R, N> SqlCrud<D, R, N> {
    /// The records of `table` in the database of `pool`, which every user sees, until a [`scope`](Self::scope).
    ///
    /// # Panics
    ///
    /// When the records write the column that [marks the deleted rows](Table::marks_deleted): a mistake of the code.
    pub fn new(pool: Pool<D::Database>, table: Table) -> Self {
        assert!(
            table.marked.is_none_or(|marked| !table.columns.contains(&marked)),
            "the records of the table `{}` write the column that marks its deleted rows",
            table.name
        );
        Self {
            pool,
            table: Arc::new(table),
            scopes: Arc::new([]),
            audit: None,
            after_save: None,
            before_delete: None,
            listed: Arc::default(),
            record: PhantomData,
        }
    }

    /// The same records, each insert, update and delete of which writes a row into the audit log `log`, in the same
    /// transaction: who made it, as `user` gives for the request (`None` for nobody), when, the table, the record's
    /// key, and the values of the columns the records write before and after it, as JSON, but of those
    /// [`Table::unlogged`] names. An error of `user` is the write's, which writes nothing. See
    /// [Audit log](self#audit-log).
    ///
    /// # Panics
    ///
    /// When `log` is not letters, digits and underscores, starting with a letter or an underscore: a mistake of the
    /// code.
    pub fn audited(
        mut self,
        log: &'static str,
        user: impl Fn(&PageContext<'_>) -> Result<Option<String>> + Send + Sync + 'static,
    ) -> Self {
        self.audit = Some(Arc::new(Audit {
            log: table_name(log),
            user: Box::new(user),
        }));
        self
    }

    /// The same records, whose saves run `hook` in the transaction of the record, after its row is written (#1830), with
    /// the record's id, the one the database gave a new record among them: it writes the rows of other tables that the
    /// record holds, as the moderators of a room. In place of a hook they had.
    ///
    /// ```
    /// # #[cfg(feature = "sqlite")]
    /// # mod example {
    /// # use bails::data::Identifiable;
    /// # struct Room { id: i64, moderators: Vec<i64> }
    /// # impl Identifiable for Room { type Id = i64; fn id(&self) -> Option<i64> { Some(self.id) } }
    /// use bails_sqlx::records::SqlCrud;
    /// use bails_sqlx::{SqlResultExt, sqlx};
    ///
    /// # fn with_moderators(rooms: SqlCrud<bails_sqlx::Sqlite, Room>) -> SqlCrud<bails_sqlx::Sqlite, Room> {
    /// rooms
    ///     .after_save(|connection, id, room: &Room, _cx| {
    ///         Box::pin(async move {
    ///             sqlx::query("DELETE FROM moderator WHERE room_id = ?")
    ///                 .bind(id)
    ///                 .execute(&mut *connection)
    ///                 .await
    ///                 .or_failed()?;
    ///             for user in &room.moderators {
    ///                 sqlx::query("INSERT INTO moderator (room_id, user_id) VALUES (?, ?)")
    ///                     .bind(id)
    ///                     .bind(user)
    ///                     .execute(&mut *connection)
    ///                     .await
    ///                     .or_failed()?;
    ///             }
    ///             Ok(())
    ///         })
    ///     })
    ///     .before_delete(|connection, id, _cx| {
    ///         Box::pin(async move {
    ///             sqlx::query("DELETE FROM moderator WHERE room_id = ?")
    ///                 .bind(id)
    ///                 .execute(connection)
    ///                 .await
    ///                 .or_failed()?;
    ///             Ok(())
    ///         })
    ///     })
    /// # }
    /// # }
    /// ```
    ///
    /// An error of the hook is the save's, which then writes nothing; one caused by a `sqlx` error that refuses the
    /// values, as a broken constraint, is [`Saved::Refused`], as one of the record's own row, and so is a [`Refusal`]
    /// the hook gives as its error, with its reason: `Err(Refusal::because(Text::new("room-is-full")).into())`. The
    /// scopes are checked after the hook, so the rows it writes count for a [condition](Self::scope_where). The audit
    /// log has the record's own values alone.
    pub fn after_save<F>(mut self, hook: F) -> Self
    where
        R: Identifiable,
        F: for<'a> Fn(
                &'a mut <D::Database as Database>::Connection,
                &'a R::Id,
                &'a R,
                &'a PageContext<'a>,
            ) -> BoxFuture<'a, Result<()>>
            + Send
            + Sync
            + 'static,
    {
        self.after_save = Some(Arc::new(hook));
        self
    }

    /// The same records, whose deletes run `hook` in their transaction before the record's row goes (#1830), as it
    /// deletes the rows that point at it. It runs only for a record that is there, in the scopes and at the version the
    /// delete names; the delete then checks the version and the columns of [`scope`](Self::scope) again, but no
    /// [condition](Self::scope_where), which may look at the rows the hook deleted. Its errors are as those of [`after_save`](Self::after_save), [`Written::Refused`] here. In place of
    /// a hook they had.
    pub fn before_delete<F>(mut self, hook: F) -> Self
    where
        R: Identifiable,
        F: for<'a> Fn(
                &'a mut <D::Database as Database>::Connection,
                &'a R::Id,
                &'a PageContext<'a>,
            ) -> BoxFuture<'a, Result<()>>
            + Send
            + Sync
            + 'static,
    {
        self.before_delete = Some(Arc::new(hook));
        self
    }

    /// The same records, of a type of their own that `M` names: a page finds each records in the request by their type
    /// ([`InRequest`](bails::data::InRequest)), so those a [`scope`](Self::scope) keeps to a detail's master and those
    /// of every row of the table are both there, as `SqlCrud<D, R, Rentals>` and `SqlCrud<D, R>`.
    pub fn named<M>(self) -> SqlCrud<D, R, M> {
        SqlCrud {
            pool: self.pool,
            table: self.table,
            scopes: self.scopes,
            audit: self.audit,
            after_save: self.after_save,
            before_delete: self.before_delete,
            listed: self.listed,
            record: PhantomData,
        }
    }

    /// The pool of the database the records are in.
    pub fn pool(&self) -> &Pool<D::Database> {
        &self.pool
    }

    /// The same records, kept to those whose column `column` holds the value `value` gives for the request, such as
    /// the id of the tenant or of the user it is made for, or the key of a detail's master: every statement binds it,
    /// and an insert writes it. An error of `value` is the method's, as `Forbidden` when nobody is logged in. Each
    /// scope keeps the records of those before it, as the tenant's and the master's.
    ///
    /// A column the records write ([`Table::columns`]), as a foreign key [`TableRecord::bind`] writes, is a scope
    /// too: an insert or an update that writes another value into it is `Forbidden`, and writes nothing.
    ///
    /// # Panics
    ///
    /// When `column` is not letters, digits and underscores, starting with a letter or an underscore, or is the key,
    /// the version, the mark of the deleted rows, a label or the column of another scope: a mistake of the code.
    pub fn scope<V>(
        self,
        column: &'static str,
        value: impl Fn(&PageContext<'_>) -> Result<V> + Send + Sync + 'static,
    ) -> Self
    where
        V: for<'q> Encode<'q, D::Database> + Type<D::Database> + Send + 'static,
    {
        let column = column_name(column);
        let table = &self.table;
        assert!(
            !table.key.contains(&column)
                && Some(column) != table.version
                && Some(column) != table.marked
                && table.joins.iter().all(|join| join.read_as != column)
                && self.scopes.iter().all(|scope| scope.column() != Some(column)),
            "the scope's column `{column}` is the key, the version, the deleted rows' mark, a label or another scope's"
        );
        let written = table.columns.contains(&column);
        self.add_scope(Scope::Column {
            column,
            value: Box::new(move |cx, values| {
                values.add(value(cx)?);
                Ok(())
            }),
            written,
        })
    }

    /// The same records, kept to those that meet the condition `condition` gives for the request, or to all of them
    /// where it gives `None` (#1827), as the groups a user moderates, and every group for an administrator:
    ///
    /// ```
    /// # #[cfg(feature = "sqlite")]
    /// # mod example {
    /// # #[derive(Clone)] struct User { id: i64, is_admin: bool }
    /// use bails_sqlx::records::{Condition, SqlCrud};
    ///
    /// # fn kept<Group>(groups: SqlCrud<bails_sqlx::Sqlite, Group>) -> SqlCrud<bails_sqlx::Sqlite, Group> {
    /// groups.scope_where(|cx| {
    ///     let user = cx
    ///         .extension::<User>()
    ///         .ok_or_else(|| bails::Error::forbidden("nobody is logged in"))?;
    ///     Ok((!user.is_admin).then(|| {
    ///         Condition::new("id IN (SELECT group_id FROM group_user WHERE user_id = ? AND is_moderator)").bind(user.id)
    ///     }))
    /// })
    /// # }
    /// # }
    /// ```
    ///
    /// The condition is in every statement, beside those of the other scopes. An insert or an update that leaves the
    /// record out of it is `Forbidden`, and writes nothing. An error of `condition` is the method's.
    pub fn scope_where(
        self,
        condition: impl Fn(&PageContext<'_>) -> Result<Option<Condition<D::Database>>> + Send + Sync + 'static,
    ) -> Self {
        self.add_scope(Scope::Condition(Box::new(condition)))
    }

    fn add_scope(mut self, scope: Scope<D::Database>) -> Self {
        let mut scopes = self.scopes.to_vec();
        scopes.push(Arc::new(scope));
        self.scopes = scopes.into();
        self
    }
}

impl<D, R, N> SqlCrud<D, R, N>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    R: Identifiable,
    R::Id: Key<D::Database>,
{
    /// The conditions of the scopes and of `key`, with their values bound into `values`.
    fn conditions<'q>(
        &self,
        key: Option<&'q R::Id>,
        cx: &PageContext<'_>,
        values: &mut Values<'q, D::Database>,
    ) -> Result<Vec<String>> {
        self.conditions_in(&self.scopes, key, cx, values)
    }

    /// The conditions of `scopes` and of `key`, with their values bound into `values`.
    fn conditions_in<'q>(
        &self,
        scopes: &[Arc<Scope<D::Database>>],
        key: Option<&'q R::Id>,
        cx: &PageContext<'_>,
        values: &mut Values<'q, D::Database>,
    ) -> Result<Vec<String>> {
        let mut conditions = Vec::new();
        if let Some(key) = key {
            self.check_key()?;
            conditions.extend(self.table.key_conditions());
            key.bind(values);
        }
        conditions.extend(self.table.marked.map(|marked| format!("{marked} = FALSE")));
        for scope in scopes {
            match &**scope {
                Scope::Column { column, value, .. } => {
                    conditions.push(format!("{column} = ?"));
                    value(cx, values)?;
                }
                Scope::Condition(condition) => {
                    if let Some(condition) = condition(cx)? {
                        conditions.push(condition.add_to(values)?);
                    }
                }
            }
        }
        Ok(conditions)
    }

    /// An error when the table's key has not as many columns as the records' ids have values: a mistake of the code.
    fn check_key(&self) -> Result<()> {
        if self.table.key.len() == <R::Id as Key<D::Database>>::COLUMNS {
            Ok(())
        } else {
            Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the key of the table `{}` has {} columns, its records' ids {}",
                    self.table.name,
                    self.table.key.len(),
                    <R::Id as Key<D::Database>>::COLUMNS
                ),
            ))
        }
    }

    /// The conditions of `filters`, with their values bound into `values`: see [`filtered`].
    fn filtered(
        &self,
        filters: &Filters,
        values: &mut Values<'_, D::Database>,
        cx: &PageContext<'_>,
    ) -> Result<Vec<String>>
    where
        String: for<'q> Encode<'q, D::Database> + Type<D::Database>,
        i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
        f64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
        bool: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    {
        filtered::<D>(&self.table, filters, values, cx)
    }

    /// Whether there is a record whose key is `key`, in the scope.
    async fn exists(&self, key: &R::Id, cx: &PageContext<'_>) -> Result<bool> {
        let mut values = Values::new();
        let conditions = self.conditions(Some(key), cx, &mut values)?;
        let sql = statement::<D>(&format!(
            "SELECT COUNT(*) FROM {}{}",
            self.table.name,
            where_clause(&conditions)
        ));
        let row = D::Database::fetch_first(&self.pool, sql, values.into_arguments()?)
            .await
            .map_err(failed)?;
        Ok(match row {
            Some(row) => D::Database::first_number(&row).map_err(failed)? > 0,
            None => false,
        })
    }

    /// Whether a record meets `conditions`, whose values are `values`, on `connection`.
    async fn is_there(
        &self,
        connection: &mut Connection<D>,
        conditions: &[String],
        values: Values<'_, D::Database>,
    ) -> Result<bool> {
        let sql = statement::<D>(&format!(
            "SELECT COUNT(*) FROM {}{}",
            self.table.name,
            where_clause(conditions)
        ));
        let row = D::Database::fetch_first_on(connection, sql, values.into_arguments()?)
            .await
            .map_err(failed)?;
        Ok(match row {
            Some(row) => D::Database::first_number(&row).map_err(failed)? > 0,
            None => false,
        })
    }

    /// How the version of a record is kept.
    fn versioning(&self) -> Versioning {
        match (self.table.version, D::row_version()) {
            (Some(column), _) => Versioning::Column(column),
            (None, Some(expression)) => Versioning::Expression(expression),
            (None, None) => Versioning::Values,
        }
    }

    /// The columns the records write, as text, each named as its value is read back.
    fn texts(&self) -> Vec<String> {
        self.table
            .columns
            .iter()
            .enumerate()
            .map(|(n, column)| format!("{} AS {VALUE}{n}", D::text(column)))
            .collect()
    }

    /// The values of the columns the records write, as text, of the record whose key is `key`, in the scope, if
    /// there is one, read on `connection`.
    async fn values_of(
        &self,
        connection: &mut Connection<D>,
        key: &R::Id,
        cx: &PageContext<'_>,
    ) -> Result<Option<Vec<Option<String>>>> {
        let mut values = Values::new();
        let conditions = self.conditions(Some(key), cx, &mut values)?;
        let mut selected: Vec<String> = self.table.key.iter().map(|column| (*column).to_owned()).collect();
        selected.extend(self.texts());
        let sql = statement::<D>(&format!(
            "SELECT {} FROM {}{}",
            selected.join(", "),
            self.table.name,
            where_clause(&conditions)
        ));
        let row = D::Database::fetch_first_on(connection, sql, values.into_arguments()?)
            .await
            .map_err(failed)?;
        row.map(|row| self.read_values(&row)).transpose()
    }

    /// The values of the columns the records write, as text, that `row` holds.
    fn read_values(&self, row: &<D::Database as Database>::Row) -> Result<Vec<Option<String>>> {
        (0..self.table.columns.len())
            .map(|n| D::Database::text(row, &format!("{VALUE}{n}")).map_err(failed))
            .collect()
    }

    /// The conditions that the columns the records write still hold `read`, with their values bound into `values`.
    fn unchanged<'q>(&self, read: &'q [Option<String>], values: &mut Values<'q, D::Database>) -> Vec<String>
    where
        Option<String>: Encode<'q, D::Database> + Type<D::Database>,
    {
        self.table
            .columns
            .iter()
            .zip(read)
            .map(|(column, value)| {
                values.add(value.clone());
                D::same(&D::text(column), "?")
            })
            .collect()
    }

    /// What came of an update or a delete of the record whose key is `key` that changed `changed` rows.
    async fn written(&self, changed: u64, key: &R::Id, cx: &PageContext<'_>) -> Result<Written> {
        if changed > 0 {
            return Ok(Written::Done);
        }
        Ok(if self.exists(key, cx).await? {
            Written::Changed
        } else {
            Written::Gone
        })
    }
}

/// The connection of a database of a dialect.
type Connection<D> = <<D as Dialect>::Database as Database>::Connection;

/// A transaction of the records.
type Transaction<D> = sqlx::Transaction<'static, <D as Dialect>::Database>;

/// The values of the columns the records write, read before or after a write, if there is a record.
type Read = Option<Vec<Option<String>>>;

/// The columns of an audit log, as [`SqlCrud::audited`] writes them, but its key.
pub const AUDIT_COLUMNS: [&str; 7] = [
    "changed_at",
    "changed_by",
    "changed_table",
    "changed_key",
    "action",
    "before",
    "after",
];

/// The [`AUDIT_COLUMNS`] in SQL: `BEFORE` is a reserved word of MySQL.
const AUDIT_NAMES: [&str; 7] = [
    "changed_at",
    "changed_by",
    "changed_table",
    "changed_key",
    "action",
    "\"before\"",
    "\"after\"",
];

/// The statement that creates the audit log `log` on the database of `D`, unless it is there: its key `id`, then
/// the [columns](AUDIT_COLUMNS) [`SqlCrud::audited`] writes, all text.
///
/// # Panics
///
/// When `log` is not letters, digits and underscores, starting with a letter or an underscore: a mistake of the code.
pub fn audit_log_table<D: RecordsDialect>(log: &'static str) -> String {
    let text = D::log_text();
    D::quoted(format!(
        "CREATE TABLE IF NOT EXISTS {} (id {}, changed_at {text} NOT NULL, changed_by {text}, \
         changed_table {text} NOT NULL, changed_key {text} NOT NULL, action {text} NOT NULL, \"before\" {text}, \
         \"after\" {text})",
        table_name(log),
        D::generated_key()
    ))
}

/// Creates the audit log `log` in the database of `pool` with [`audit_log_table`], unless it is there. When it is, the
/// user of the database needs no right to create tables, which PostgreSQL, MySQL and MariaDB ask for the statement alone
/// (#1793).
///
/// # Errors
///
/// When the log is not there and the database refuses to create it, or does not answer.
///
/// # Panics
///
/// As [`audit_log_table`].
pub async fn create_audit_log<D: RecordsDialect>(pool: &Pool<D::Database>, log: &'static str) -> Result<()> {
    let statement = audit_log_table::<D>(log);
    let mut parts: Vec<String> = name_parts(log)
        .unwrap_or_default()
        .into_iter()
        .map(|(part, quoted)| if quoted { part } else { D::unquoted(&part) })
        .collect();
    let name = parts.pop().unwrap_or_default();
    let schema = parts.pop().unwrap_or_default();
    create_unless_there::<D>(pool, &schema, &name, &statement).await
}

/// A change in an audit log (see [`SqlCrud::audited`]), as a list of the log reads it: the records of
/// [`AuditEntry::table`], which only list.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AuditEntry {
    /// The key of the change in the log, in the order of the changes.
    pub id: i64,
    /// When, as the database writes its `CURRENT_TIMESTAMP` as text.
    pub changed_at: String,
    /// Who, as the application finds the user; `None` for nobody.
    pub changed_by: Option<String>,
    /// The table of the record changed.
    pub changed_table: String,
    /// The key of the record changed, as text.
    pub changed_key: String,
    /// `insert`, `update` or `delete`.
    pub action: String,
    /// The values of the record before, as JSON; `None` for an insert.
    pub before: Option<String>,
    /// The values of the record after, as JSON; `None` for a delete.
    pub after: Option<String>,
}

impl AuditEntry {
    /// The audit log `log` as a [`Table`] of records that only list: searched by who, the table, the key and the
    /// action, sorted by each column under its name.
    pub fn table(log: &'static str) -> Table {
        let mut table = Table::new(log).without_version().columns(AUDIT_NAMES).searched([
            "changed_by",
            "changed_table",
            "changed_key",
            "action",
        ]);
        for (key, column) in AUDIT_COLUMNS.into_iter().zip(AUDIT_NAMES) {
            table = table.sort(key, column);
        }
        table
    }
}

impl Identifiable for AuditEntry {
    type Id = i64;

    fn id(&self) -> Option<i64> {
        (self.id != 0).then_some(self.id)
    }
}

impl<'r, W: Row> FromRow<'r, W> for AuditEntry
where
    &'r str: sqlx::ColumnIndex<W>,
    i64: Decode<'r, W::Database> + Type<W::Database>,
    String: Decode<'r, W::Database> + Type<W::Database>,
{
    fn from_row(row: &'r W) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            changed_at: row.try_get("changed_at")?,
            changed_by: row.try_get("changed_by")?,
            changed_table: row.try_get("changed_table")?,
            changed_key: row.try_get("changed_key")?,
            action: row.try_get("action")?,
            before: row.try_get("before")?,
            after: row.try_get("after")?,
        })
    }
}

impl<DB: Database> TableRecord<DB> for AuditEntry
where
    for<'r> AuditEntry: FromRow<'r, DB::Row>,
    for<'q> &'q str: Encode<'q, DB> + Type<DB>,
    for<'q> Option<&'q str>: Encode<'q, DB> + Type<DB>,
{
    fn bind<'q>(&'q self, values: &mut Values<'q, DB>) {
        values
            .add(self.changed_at.as_str())
            .add(self.changed_by.as_deref())
            .add(self.changed_table.as_str())
            .add(self.changed_key.as_str())
            .add(self.action.as_str())
            .add(self.before.as_deref())
            .add(self.after.as_deref());
    }
}

/// What an audit log has in place of the new value of a column [`Table::unlogged`] names.
pub const NOT_LOGGED: &str = "(changed, not kept)";

/// `values` of the columns `table` writes, as a JSON object whose members are texts or `null`; of those it does not log,
/// only which `changed`.
fn json(table: &Table, values: &[Option<String>], changed: impl Fn(usize) -> bool) -> String {
    let mut out = String::from("{");
    for (n, (column, value)) in table.columns.iter().zip(values).enumerate() {
        let mark = Some(NOT_LOGGED.to_owned());
        let value = match table.unlogged.contains(column) {
            true if changed(n) => &mark,
            true => continue,
            false => value,
        };
        if out.len() > 1 {
            out.push(',');
        }
        json_text(&mut out, &bare(column));
        out.push(':');
        match value {
            Some(text) => json_text(&mut out, text),
            None => out.push_str("null"),
        }
    }
    out.push('}');
    out
}

/// Writes `text` into `out` as a JSON string.
fn json_text(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The prefix of the names under which the values of a record of a table without a version are read.
const VALUE: &str = "bails_value_";

/// The names under which a facet's value, label and count are read.
const FACET_VALUE: &str = "bails_facet_value";
const FACET_LABEL: &str = "bails_facet_label";
const FACET_COUNT: &str = "bails_facet_count";
/// The name of the records a facet counts, and under which how many it counted is read.
const FACET_ROWS: &str = "bails_facet_rows";

/// The names of the facet a count is of, when one statement counts several, and of the count's place in it.
const FACET: &str = "bails_facet";
const FACET_PLACE: &str = "bails_facet_place";

/// The name of the rows of a page, whose labels are read outside the subquery that finds them.
const PAGE: &str = "bails_page";
/// The names of the key and the label of the rows of another table a sort by their label joins.
const SORT_KEY: &str = "bails_sort_key";
const SORT_LABEL: &str = "bails_sort_label";

/// The name of the rows a filter keeps, found before they are sorted or counted, and of how many they are.
const FOUND: &str = "bails_found";
const FOUND_ROWS: &str = "bails_found_rows";
/// How many rows a text keeps at most for them to be found first and sorted after, whatever the page.
const MOST_FOUND: u64 = 10_000;

/// The prefix of the names of the tables a label is read from.
const JOINED: &str = "bails_joined_";

/// The name under which the version of a record of a table whose database keeps one is read.
const VERSION: &str = "bails_version";

/// How [`SqlCrud`] keeps the version of a record.
#[derive(Clone, Copy)]
enum Versioning {
    /// In a column of the table.
    Column(&'static str),
    /// In an expression the database gives for each row, as PostgreSQL's `xmin`.
    Expression(&'static str),
    /// As a hash of the values of the columns the records write.
    Values,
}

/// The version of a record whose columns hold `values`, as text: the same in every process, as the FNV-1a hash.
fn hash(values: &[Option<String>]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for value in values {
        match value {
            None => eat(&[0]),
            Some(text) => {
                eat(&[1]);
                eat(&(text.len() as u64).to_le_bytes());
                eat(text.as_bytes());
            }
        }
    }
    hash
}

/// The conditions of `filters` on `table`, with their values bound into `values`: the search for their text, if the
/// table searches, and each criterion.
///
/// # Errors
///
/// A criterion whose key the table does not filter by, or not of the kind of its column: a mistake of the code.
fn filtered<D: RecordsDialect>(
    table: &Table,
    filters: &Filters,
    values: &mut Values<'_, D::Database>,
    cx: &PageContext<'_>,
) -> Result<Vec<String>>
where
    String: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    f64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    bool: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    let mut conditions = Vec::new();
    let text = filters.text();
    if !text.is_empty() && table.searches() {
        let pattern = pattern(text);
        let mut held = |column: &str| {
            values.add(pattern.clone());
            D::holds(column, "?")
        };
        let mut found: Vec<String> = table.searched.iter().map(|column| held(column)).collect();
        for join in (table.joins.iter()).filter(|join| !join.searched.is_empty() && join.is_read(cx)) {
            let Join { column, table, key, .. } = join;
            let named = (join.searched.iter())
                .map(|searched| held(&format!("{JOINED}s.{searched}")))
                .collect::<Vec<_>>();
            found.push(format!(
                "{column} IN (SELECT {JOINED}s.{key} FROM {table} AS {JOINED}s WHERE {})",
                named.join(" OR ")
            ));
        }
        conditions.push(if found.is_empty() {
            // The request may look in none of what the table searches.
            "1 = 0".to_owned()
        } else {
            format!("({})", found.join(" OR "))
        });
    }
    for (key, criterion) in filters.criteria() {
        let Some(&(_, column, kind)) = table.filters.iter().find(|(other, ..)| *other == key) else {
            return Err(Error::new(
                ErrorKind::BadRequest,
                format!("the records are not filtered by {key:?}"),
            ));
        };
        if !kind.takes(criterion) {
            return Err(Error::new(
                ErrorKind::BadRequest,
                format!("{key:?} is filtered as {kind:?}"),
            ));
        }
        let mut both = Vec::new();
        match criterion {
            Criterion::Contains(text) => {
                values.add(pattern(text));
                both.push(D::holds(column, "?"));
            }
            Criterion::Between(from, to) => {
                for (bound, operator) in [(from, ">="), (to, "<=")] {
                    match bound {
                        Some(Number::Whole(n)) => values.add(*n),
                        Some(Number::Fraction(n)) => values.add(*n),
                        None => continue,
                    };
                    both.push(format!("{column} {operator} ?"));
                }
            }
            Criterion::Dates(from, to) => {
                let column = table.dated::<D>(column);
                if let Some(from) = from {
                    values.add(from.as_str().to_owned());
                    both.push(format!("{column} >= {}", D::day("?")));
                }
                if let Some(to) = to {
                    values.add(to.as_str().to_owned());
                    both.push(format!("{column} < {}", D::day_after("?")));
                }
            }
            Criterion::AnyOf(any) if any.is_empty() => both.push("1 = 0".to_owned()),
            Criterion::AnyOf(any) => {
                for value in any {
                    values.add(value.clone());
                }
                let parameters = vec!["?"; any.len()].join(", ");
                let value = match kind {
                    Filtered::Period(period) => D::period(&table.dated::<D>(column), period),
                    _ => D::text(column),
                };
                both.push(format!("{value} IN ({parameters})"));
            }
            Criterion::Is(yes) => {
                values.add(*yes);
                both.push(format!("{column} = ?"));
            }
            Criterion::Refers(key) => {
                values.add(key.clone());
                both.push(format!("{} = ?", D::text(column)));
            }
        }
        conditions.extend(both);
    }
    Ok(conditions)
}

/// The pattern of `LIKE` that holds `text`, its `%`, `_` and `\\` taken as they are.
fn pattern(text: &str) -> String {
    let mut pattern = String::with_capacity(text.len() + 2);
    pattern.push('%');
    for c in text.chars() {
        if matches!(c, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}

fn failed(error: sqlx::Error) -> Error {
    Error::internal("the database refused a statement of the records", error)
}

/// Nothing when the database refused a write for its values, which the log tells and the user is told in general;
/// else what [`failed`] gives.
fn refused<D: RecordsDialect>(error: sqlx::Error) -> Result<()> {
    match error.as_database_error() {
        Some(told) if D::refuses(told) => {
            tracing::warn!(%error, "the database refused a write of the records for its values");
            Ok(())
        }
        _ => Err(failed(error)),
    }
}

/// The kind of the constraint that `told` says a write broke, if it is one.
fn constraint_of(told: &dyn DatabaseError) -> Option<Constraint> {
    match told.kind() {
        sqlx::error::ErrorKind::UniqueViolation => Some(Constraint::Unique),
        sqlx::error::ErrorKind::ForeignKeyViolation => Some(Constraint::Reference),
        sqlx::error::ErrorKind::CheckViolation => Some(Constraint::Check),
        sqlx::error::ErrorKind::NotNullViolation => Some(Constraint::Required),
        _ => None,
    }
}

/// Why the database refused what a hook wrote with a record of `table`, or the hook did, when that is what caused
/// `error`, the hook's; else `error`.
fn refused_with<D: RecordsDialect>(table: &Table, error: Error) -> Result<Refusal> {
    if let Some(refusal) = std::error::Error::source(&error).and_then(|cause| cause.downcast_ref::<Refusal>()) {
        return Ok(refusal.clone());
    }
    let told = std::error::Error::source(&error)
        .and_then(|cause| cause.downcast_ref::<sqlx::Error>())
        .and_then(sqlx::Error::as_database_error)
        .filter(|told| D::refuses(*told));
    let Some(told) = told else {
        return Err(error);
    };
    tracing::warn!(error = %told, "the database refused what is written with a record for its values");
    let refusal = constraint_of(told).map(|constraint| table.refusal(constraint, D::broken(told)).0);
    Ok(refusal.unwrap_or_default())
}

/// What a save the database refused with `error` gives, and an error as [`refused`] does: [`Saved::Taken`] when the
/// record has a `written` key, which another one has.
fn unsaved<D: RecordsDialect, I>(table: &Table, written: bool, error: sqlx::Error) -> Result<Saved<I>> {
    let told = error
        .as_database_error()
        .and_then(|told| Some(table.refusal(constraint_of(told)?, D::broken(told))));
    match told {
        Some((_, true)) if written => Ok(Saved::Taken),
        told => {
            refused::<D>(error)?;
            Ok(Saved::Refused(told.map(|(refusal, _)| refusal).unwrap_or_default()))
        }
    }
}

/// `conditions` as a `WHERE` clause, or nothing.
fn where_clause(conditions: &[String]) -> String {
    if conditions.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conditions.join(" AND "))
    }
}

/// A count, a limit or an offset as a `BIGINT`.
fn bigint(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

impl<D, R, N> DataProvider for SqlCrud<D, R, N>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    R: TableRecord<D::Database> + 'static,
    R::Id: Key<D::Database>,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    String: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    Option<String>: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    f64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    bool: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    type Row = R;
    type Filter = Filters;

    async fn count(&self, filter: &Filters, cx: &PageContext<'_>) -> Result<u64> {
        let count = async {
            let mut values = Values::new();
            let mut conditions = self.conditions(None, cx, &mut values)?;
            conditions.extend(self.filtered(filter, &mut values, cx)?);
            let sql = statement::<D>(&format!(
                "SELECT COUNT(*) FROM {}{}",
                self.table.name,
                where_clause(&conditions)
            ));
            let row = D::Database::fetch_first(&self.pool, sql, values.into_arguments()?)
                .await
                .map_err(failed)?;
            let count = match row {
                Some(row) => D::Database::first_number(&row).map_err(failed)?,
                None => 0,
            };
            Ok(u64::try_from(count).unwrap_or(0))
        };
        cx.counted(CountKey::new(&self.table, Some(&self.scopes), filter), count)
            .await
    }

    async fn rows(&self, query: &Query<'_, Filters>, cx: &PageContext<'_>) -> Result<Vec<R>> {
        if D::finds_first()
            && holds_text(query.filter)
            && let Some(rows) = self.found(query, cx).await?
        {
            return Ok(rows);
        }
        let mut values = Values::new();
        let mut conditions = self.conditions(None, cx, &mut values)?;
        conditions.extend(self.filtered(query.filter, &mut values, cx)?);
        values.add(bigint(query.count)).add(bigint(query.first));
        let sort = self.sort_of(query, cx);
        let listed = listed::<D>(&self.pool, &self.table, &self.listed).await?;
        let sql =
            statement::<D>(
                &self
                    .table
                    .page::<D>(self.table.name, &listed, &conditions, sort, &self.ties(), false, cx),
            );
        let rows = D::Database::fetch_all(&self.pool, sql, values.into_arguments()?)
            .await
            .map_err(failed)?;
        rows.iter().map(|row| R::from_row(row).map_err(failed)).collect()
    }

    async fn row(&self, key: &R::Id, cx: &PageContext<'_>) -> Result<Option<R>> {
        Ok(CrudProvider::find(self, key, cx)
            .await?
            .map(|versioned| versioned.record))
    }
}

/// Whether `filters` keep the rows that hold a text, which no plain index finds.
fn holds_text(filters: &Filters) -> bool {
    !filters.text().is_empty() || filters.criteria().any(|(_, c)| matches!(c, Criterion::Contains(_)))
}

impl<D, R, N> SqlCrud<D, R, N>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    R: TableRecord<D::Database> + 'static,
    R::Id: Key<D::Database>,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    String: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    f64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    bool: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    /// The order of the rows a sort leaves equal: that of their keys.
    fn ties(&self) -> String {
        let key: Vec<String> = self.table.key.iter().map(|column| format!("{column} ASC")).collect();
        key.join(", ")
    }

    /// What `query` sorts by, if the table names it and the request may read it.
    fn sort_of(&self, query: &Query<'_, Filters>, cx: &PageContext<'_>) -> Option<(Ordered<'_>, SortOrder)> {
        let sort = query.sort?;
        let column = self.table.sorted_by(&sort.key)?;
        Some((self.table.ordered::<D>(column, cx)?, sort.order))
    }

    /// The page of `query` when its filter keeps few rows: see [`found`].
    async fn found(&self, query: &Query<'_, Filters>, cx: &PageContext<'_>) -> Result<Option<Vec<R>>> {
        let mut values = Values::new();
        let mut conditions = self.conditions(None, cx, &mut values)?;
        conditions.extend(self.filtered(query.filter, &mut values, cx)?);
        let listed = listed::<D>(&self.pool, &self.table, &self.listed).await?;
        let sort = self.sort_of(query, cx);
        found::<D, R>(
            &self.pool,
            &self.table,
            self.table.name,
            &listed,
            &conditions,
            values,
            query,
            sort,
            &self.ties(),
            cx,
        )
        .await
    }
}

/// The page of `query` of the rows of `source` that meet `conditions`, whose values are `values`, when these are few:
/// they are found first, in any order, by as many processes as the database likes, and sorted after (#1803). `None` when
/// there are more, which is soon seen, or when the page has none.
///
/// Few are three times those up to the page's last, as a reading in the page's order, by one process, ends at that
/// last one: of more, it reads less of the table than several processes that look for them all.
#[allow(clippy::too_many_arguments)]
async fn found<D, R>(
    pool: &Pool<D::Database>,
    table: &Table,
    source: &str,
    listed: &str,
    conditions: &[String],
    mut values: Values<'_, D::Database>,
    query: &Query<'_, Filters>,
    sort: Option<(Ordered<'_>, SortOrder)>,
    ties: &str,
    cx: &PageContext<'_>,
) -> Result<Option<Vec<R>>>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    R: for<'r> FromRow<'r, <D::Database as Database>::Row>,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    let most = query
        .first
        .saturating_add(query.count)
        .saturating_mul(3)
        .min(MOST_FOUND);
    values.add(bigint(most + 1));
    values.add(bigint(query.count)).add(bigint(query.first));
    let found = format!(
        "(SELECT * FROM {source}{} LIMIT ?) AS {FOUND}",
        where_clause(conditions)
    );
    let sql = statement::<D>(&table.page::<D>(&found, listed, &[], sort, ties, true, cx));
    let rows = D::Database::fetch_all(pool, sql, values.into_arguments()?)
        .await
        .map_err(failed)?;
    let Some(first) = rows.first() else {
        return Ok(None);
    };
    if D::Database::number(first, FOUND_ROWS).map_err(failed)? > bigint(most) {
        return Ok(None);
    }
    let rows = rows.iter().map(|row| R::from_row(row).map_err(failed));
    rows.collect::<Result<_>>().map(Some)
}

/// What a provider counts, by which a request [keeps](PageContext::counted) the number (#1822): the table and the scopes
/// of the provider or a clone of it, and the filter.
struct CountKey<DB: Database> {
    table: Arc<Table>,
    scopes: Option<Arc<[Arc<Scope<DB>>]>>,
    filter: Filters,
}

impl<DB: Database> CountKey<DB> {
    fn new(table: &Arc<Table>, scopes: Option<&Arc<[Arc<Scope<DB>>]>>, filter: &Filters) -> Self {
        Self {
            table: table.clone(),
            scopes: scopes.cloned(),
            filter: filter.clone(),
        }
    }
}

impl<DB: Database> PartialEq for CountKey<DB> {
    fn eq(&self, other: &Self) -> bool {
        let scopes = match (&self.scopes, &other.scopes) {
            (Some(own), Some(others)) => Arc::ptr_eq(own, others),
            (None, None) => true,
            _ => false,
        };
        Arc::ptr_eq(&self.table, &other.table) && scopes && self.filter == other.filter
    }
}

/// The names a grouped statement reads its columns as.
const GROUP: &str = "bails_group";
const GROUP_LABEL: &str = "bails_group_label";
const GROUP_COUNT: &str = "bails_group_count";
const GROUP_TOTAL: &str = "bails_group_total";
const GROUP_SUM: &str = "bails_group_sum";
/// The names of the groups whose labels are read, and of the value each has.
const GROUPED: &str = "bails_grouped";
const GROUPED_BY: &str = "bails_grouped_by";

impl<D, R, N> GroupedProvider for SqlCrud<D, R, N>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    R: TableRecord<D::Database> + 'static,
    R::Id: Key<D::Database>,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    String: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    Option<String>: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    f64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    bool: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    /// Groups by a column the table [filters](Table::filter) by, under the key of its criterion: a date by its
    /// period, any other by its value, and a reference with the label of its [`Join`], if it has one. Sums or averages
    /// a column it filters as a [`Filtered::Number`], and sums such columns. Another key, a period of a column not of
    /// dates, or none of one of dates, is a bad request.
    async fn groups(&self, filter: &Filters, grouping: &Grouping, cx: &PageContext<'_>) -> Result<Groups> {
        let mut values = Values::new();
        let mut conditions = self.conditions(None, cx, &mut values)?;
        conditions.extend(self.filtered(filter, &mut values, cx)?);
        grouped::<D>(&self.pool, &self.table, conditions, values, grouping, cx).await
    }
}

/// The groups of the rows of `table` that meet `conditions`, whose values are `values`: see the
/// [`GroupedProvider`] of [`SqlCrud`].
async fn grouped<'a, D>(
    pool: &'a Pool<D::Database>,
    table: &Table,
    mut conditions: Vec<String>,
    mut values: Values<'a, D::Database>,
    grouping: &Grouping,
    cx: &PageContext<'_>,
) -> Result<Groups>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    let refused = |message: String| Error::new(ErrorKind::BadRequest, message);
    let Some(&(_, column, kind)) = table.filters.iter().find(|(key, ..)| *key == grouping.by()) else {
        return Err(refused(format!("the records are not grouped by {:?}", grouping.by())));
    };
    let period = grouping.by_period();
    if kind.dates() != period.is_some() {
        return Err(refused(format!(
            "{:?} is grouped by {}",
            grouping.by(),
            if kind.dates() { "a period" } else { "its values" }
        )));
    }
    let number = |key: &str| match table.filters.iter().find(|(other, ..)| *other == key) {
        Some(&(_, column, Filtered::Number)) => Ok(column),
        _ => Err(refused(format!("the records are not measured by {key:?}"))),
    };
    let measured = grouping.measured().key().map(number).transpose()?;
    let mut sums = String::new();
    for (n, key) in grouping.sums().iter().enumerate() {
        let summed = number(key)?;
        let sum = D::fraction(&format!("SUM({})", D::fraction(summed)));
        let _ = write!(sums, ", {sum} AS {GROUP_SUM}{n}");
    }
    let name = table.name;
    let (grouped, label) = match period {
        Some(period) => {
            conditions.push(format!("{column} IS NOT NULL"));
            let grouped = D::period(&table.dated::<D>(column), period);
            (grouped, None)
        }
        None => {
            let join = table
                .joins
                .iter()
                .find(|join| join.column == column && join.is_read(cx));
            let label = join.map(|Join { table, key, label, .. }| {
                format!(
                    "(SELECT {JOINED}g.{label} FROM {table} AS {JOINED}g WHERE {JOINED}g.{key} = {GROUPED}.{GROUPED_BY})"
                )
            });
            (format!("{name}.{column}"), label)
        }
    };
    let total = match (grouping.measured(), measured) {
        (Measure::Sum(_), Some(measured)) => D::fraction(&format!("SUM({})", D::fraction(measured))),
        (Measure::Average(_), Some(measured)) => D::fraction(&format!("AVG({})", D::fraction(measured))),
        _ => D::fraction("NULL"),
    };
    let inner_order = match (period, grouping.measured()) {
        (Some(_), _) => format!("{grouped} DESC"),
        (None, Measure::Count) => format!("COUNT(*) DESC, {grouped} ASC"),
        (None, _) => format!("COALESCE({total}, 0) DESC, {grouped} ASC"),
    };
    let most = grouping.most_groups();
    values.add(i64::from(most) + 1);
    let rows = where_clause(&conditions);
    let measures = format!("COUNT(*) AS {GROUP_COUNT}, {total} AS {GROUP_TOTAL}{sums}");
    let sql = if let Some(label) = label {
        // The labels of the groups read, not of each the table has (#1802).
        let order = match grouping.measured() {
            Measure::Count => format!("{GROUP_COUNT} DESC"),
            _ => format!("COALESCE({GROUP_TOTAL}, 0) DESC"),
        };
        let mut read = format!("{GROUP_COUNT}, {GROUP_TOTAL}");
        for n in 0..grouping.sums().len() {
            let _ = write!(read, ", {GROUP_SUM}{n}");
        }
        format!(
            "SELECT {} AS {GROUP}, {label} AS {GROUP_LABEL}, {read} FROM (SELECT {grouped} AS {GROUPED_BY}, {measures} \
             FROM {name}{rows} GROUP BY {grouped} ORDER BY {inner} LIMIT ?) AS {GROUPED} \
             ORDER BY {order}, {GROUPED_BY} ASC",
            D::text(GROUPED_BY),
            inner = inner_order,
        )
    } else if let Some((period, start)) =
        period.and_then(|period| Some((period, D::period_start(&table.dated::<D>(column), period)?)))
    {
        // PostgreSQL cannot tell how many values an expression has, expects as many as the column's, and sorts all the
        // rows on disk before it groups them (#1821). Of a column of a `UNION ALL` it expects 200, and hashes them, in
        // several processes; the second half gives no row.
        format!(
            "SELECT {} AS {GROUP}, NULL AS {GROUP_LABEL}, {measures} FROM (SELECT *, {start} AS {GROUPED_BY} \
             FROM {name}{rows} UNION ALL SELECT *, {start} FROM {name} WHERE 1 = 0) AS {GROUPED} \
             GROUP BY {GROUPED_BY} ORDER BY {GROUPED_BY} DESC LIMIT ?",
            D::period(GROUPED_BY, period),
        )
    } else {
        // A period is a text already, and MySQL takes it as grouped by only as it is.
        let value = if period.is_some() {
            grouped.clone()
        } else {
            D::text(&grouped)
        };
        format!(
            "SELECT {value} AS {GROUP}, NULL AS {GROUP_LABEL}, {measures} FROM {name}{rows} GROUP BY {grouped} \
             ORDER BY {inner_order} LIMIT ?"
        )
    };
    let sql = statement::<D>(&sql);
    let rows = D::Database::fetch_all(pool, sql, values.into_arguments()?)
        .await
        .map_err(failed)?;
    let mut groups = Vec::with_capacity(rows.len());
    for row in &rows {
        let value = D::Database::text(row, GROUP).map_err(failed)?;
        let value = match (kind, value) {
            (Filtered::YesNo, Some(value)) => Some(yes(&value).to_string()),
            (_, value) => value,
        };
        let criterion = value.as_deref().and_then(|value| match (kind, period) {
            (_, Some(period)) => period.criterion(value),
            (Filtered::YesNo, None) => Some(Criterion::Is(value == "true")),
            (Filtered::Reference, None) => Some(Criterion::refers(value)),
            (Filtered::Number, None) => Number::parse(value).map(|n| Criterion::Between(Some(n), Some(n))),
            (_, None) => Some(Criterion::any_of([value])),
        });
        groups.push(Group {
            value,
            // A `char(n)` is padded.
            label: D::Database::text(row, GROUP_LABEL)
                .map_err(failed)?
                .map(|label| label.trim_end().to_owned()),
            count: u64::try_from(D::Database::number(row, GROUP_COUNT).map_err(failed)?).unwrap_or(0),
            total: D::Database::fraction(row, GROUP_TOTAL).map_err(failed)?,
            sums: (0..grouping.sums().len())
                .map(|n| D::Database::fraction(row, &format!("{GROUP_SUM}{n}")))
                .collect::<sqlx::Result<_>>()
                .map_err(failed)?,
            criterion,
        });
    }
    let more = groups.len() > usize::try_from(most).unwrap_or(usize::MAX);
    groups.truncate(usize::try_from(most).unwrap_or(usize::MAX));
    if period.is_some() {
        groups.reverse();
    }
    Ok(Groups { groups, more })
}

/// Whether a yes-or-no value read as text is yes: `1` on SQLite and MySQL, or the bit of a `BIT(1)`, `true` on
/// PostgreSQL.
fn yes(value: &str) -> bool {
    matches!(value, "1" | "true" | "t" | "\u{1}")
}

impl<D, R, N> Faceted for SqlCrud<D, R, N>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    R: TableRecord<D::Database> + 'static,
    R::Id: Key<D::Database>,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    String: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    Option<String>: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    f64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    bool: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    /// One query: the values of the column among its first `rows` records, and one more, read by a subquery with a
    /// `LIMIT`, grouped, counted, with the label of a reference the table [joins](Table::join) on that column; the
    /// periods of a [`Filtered::Period`], newest first.
    async fn facet(
        &self,
        key: &str,
        filter: &Filters,
        max: usize,
        rows: usize,
        cx: &PageContext<'_>,
    ) -> Result<Vec<FacetCount>> {
        self.counted(key, filter, "", max, rows, cx).await
    }

    /// The same query, which keeps the values whose text, or the label of their reference, holds `term`, bound as a
    /// pattern of `LIKE` (`ILIKE` on PostgreSQL), its `%`, `_` and `\\` taken as they are.
    async fn facet_matching(
        &self,
        key: &str,
        filter: &Filters,
        term: &str,
        max: usize,
        rows: usize,
        cx: &PageContext<'_>,
    ) -> Result<Vec<FacetCount>> {
        self.counted(key, filter, term, max, rows, cx).await
    }

    /// One query for all of them when the filter keeps some of the records: those it keeps are read once, and each
    /// facet counts them (#1804). `None` when they are more than a facet counts, as each then ends its own reading
    /// soon, and on MySQL, as MariaDB would read them once for each facet all the same.
    async fn facets_at_once(
        &self,
        asked: &[FacetAsked<'_>],
        filter: &Filters,
        cx: &PageContext<'_>,
    ) -> Result<Option<Vec<Vec<FacetCount>>>> {
        if !shares::<D>(asked, filter) {
            return Ok(None);
        }
        let mut values = Values::new();
        let mut conditions = self.conditions(None, cx, &mut values)?;
        conditions.extend(self.filtered(filter, &mut values, cx)?);
        counted_at_once::<D>(&self.pool, &self.table, asked, &conditions, values, cx).await
    }
}

impl<D, R, N> SqlCrud<D, R, N>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    R: TableRecord<D::Database> + 'static,
    R::Id: Key<D::Database>,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    String: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    Option<String>: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    f64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    bool: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    /// The counts of the values of the facet `key` whose text or label holds `term`, in the scope: see [`counted`].
    async fn counted(
        &self,
        key: &str,
        filter: &Filters,
        term: &str,
        max: usize,
        rows: usize,
        cx: &PageContext<'_>,
    ) -> Result<Vec<FacetCount>> {
        let mut values = Values::new();
        let mut conditions = self.conditions(None, cx, &mut values)?;
        conditions.extend(self.filtered(filter, &mut values, cx)?);
        counted::<D>(&self.pool, &self.table, key, conditions, values, term, max, rows, cx).await
    }
}

/// Whether the facets `asked` are worth counting in one statement: several, of rows a filter keeps.
fn shares<D: RecordsDialect>(asked: &[FacetAsked<'_>], filter: &Filters) -> bool {
    D::reads_once() && asked.len() > 1 && (!filter.text().is_empty() || filter.criteria().next().is_some())
}

/// The counts of the facets `asked` of `table`, of the rows that meet `conditions`, whose values are bound in `values`,
/// read once; `None` when they are more than a facet counts.
///
/// # Errors
///
/// As [`counted`]'s.
async fn counted_at_once<'a, D>(
    pool: &'a Pool<D::Database>,
    table: &Table,
    asked: &[FacetAsked<'_>],
    conditions: &[String],
    mut values: Values<'a, D::Database>,
    cx: &PageContext<'_>,
) -> Result<Option<Vec<Vec<FacetCount>>>>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    let facets = asked
        .iter()
        .map(|facet| FacetSql::new::<D>(table, facet.key, cx))
        .collect::<Result<Vec<_>>>()?;
    let most = asked.iter().map(|facet| facet.rows).min().unwrap_or(0);
    let most = bigint(u64::try_from(most).unwrap_or(u64::MAX));
    values.add(most.saturating_add(1));
    let mut columns: Vec<&str> = facets.iter().map(|facet| facet.column).collect();
    columns.sort_unstable();
    columns.dedup();
    let (none, zero) = (D::text("NULL"), D::whole("0"));
    let mut sql = format!(
        "WITH {FOUND} AS (SELECT {} FROM {}{} LIMIT ?) SELECT {zero} AS {FACET}, {zero} AS {FACET_PLACE}, \
         {none} AS {FACET_VALUE}, {none} AS {FACET_LABEL}, {} AS {FACET_COUNT} FROM {FOUND}",
        columns.join(", "),
        table.name,
        where_clause(conditions),
        D::whole("COUNT(*)"),
    );
    for (n, (facet, asked)) in facets.iter().zip(asked).enumerate() {
        values.add(bigint(u64::try_from(asked.max.min(MAX_FACET_VALUES)).unwrap_or(0)));
        let label = facet.labelled(FOUND).unwrap_or_else(|| "NULL".to_owned());
        let _ = write!(
            sql,
            " UNION ALL SELECT {}, {}, {}, {}, {} FROM (SELECT {} AS {FACET_VALUE}, {} AS {FACET_LABEL}, \
             COUNT(*) AS {FACET_COUNT} FROM {FOUND} WHERE {} IS NOT NULL GROUP BY {} ORDER BY {} LIMIT ?) AS {FACET}_{n}",
            D::whole(&(n + 1).to_string()),
            D::whole(&format!("ROW_NUMBER() OVER (ORDER BY {})", facet.order)),
            D::text(FACET_VALUE),
            D::text(FACET_LABEL),
            D::whole(FACET_COUNT),
            facet.value,
            label,
            facet.column,
            facet.grouped,
            facet.order,
        );
    }
    let _ = write!(sql, " ORDER BY {FACET}, {FACET_PLACE}");
    let read = D::Database::fetch_all(pool, statement::<D>(&sql), values.into_arguments()?)
        .await
        .map_err(failed)?;
    let mut counts = vec![Vec::new(); asked.len()];
    for row in &read {
        let facet = D::Database::number(row, FACET).map_err(failed)?;
        let count = D::Database::number(row, FACET_COUNT).map_err(failed)?;
        let Some(facet) = usize::try_from(facet).ok().and_then(|facet| facet.checked_sub(1)) else {
            // The first row counts them all.
            if count > most {
                return Ok(None);
            }
            continue;
        };
        if let Some(counts) = counts.get_mut(facet) {
            counts.push(FacetCount {
                value: D::Database::text(row, FACET_VALUE).map_err(failed)?.unwrap_or_default(),
                label: D::Database::text(row, FACET_LABEL).map_err(failed)?,
                count: u64::try_from(count).unwrap_or(0),
                more: false,
            });
        }
    }
    Ok(Some(counts))
}

/// How a statement counts the values of a facet.
struct FacetSql<'t> {
    column: &'static str,
    /// Its value as text.
    value: String,
    grouped: String,
    order: String,
    /// The reference whose label describes its values, if the request reads it.
    join: Option<&'t Join>,
}

impl<'t> FacetSql<'t> {
    /// The facet `key` of `table`.
    ///
    /// # Errors
    ///
    /// A `key` the table does not filter by, or by a kind no facet counts.
    fn new<D: RecordsDialect>(table: &'t Table, key: &str, cx: &PageContext<'_>) -> Result<Self> {
        let Some(&(_, column, kind)) = table.filters.iter().find(|(other, ..)| *other == key) else {
            return Err(Error::new(
                ErrorKind::BadRequest,
                format!("the records are not filtered by {key:?}"),
            ));
        };
        if !kind.faceted() {
            return Err(Error::new(
                ErrorKind::BadRequest,
                format!("{key:?} is filtered as {kind:?}, which no facet counts"),
            ));
        }
        let value = match kind {
            Filtered::YesNo => format!("CASE WHEN {column} THEN '{YES}' ELSE '{NO}' END"),
            Filtered::Period(period) => D::period(&table.dated::<D>(column), period),
            _ => D::text(column),
        };
        let (grouped, order, join) = match kind {
            Filtered::Period(_) => (value.clone(), format!("{FACET_VALUE} DESC"), None),
            _ => (
                column.to_owned(),
                format!("{FACET_COUNT} DESC, {FACET_VALUE} ASC"),
                table
                    .joins
                    .iter()
                    .find(|join| join.column == column && join.is_read(cx)),
            ),
        };
        Ok(Self {
            column,
            value,
            grouped,
            order,
            join,
        })
    }

    /// The label of the value of a row of `of`.
    fn labelled(&self, of: &str) -> Option<String> {
        let column = self.column;
        self.join.map(|Join { table, key, label, .. }| {
            format!("(SELECT {JOINED}0.{label} FROM {table} AS {JOINED}0 WHERE {JOINED}0.{key} = {of}.{column})")
        })
    }
}

/// The counts of the values of the facet `key` of `table` whose text or label holds `term`; all of them for an empty
/// one. The rows that meet `conditions`, whose values are bound in `values`, are read, up to `rows` and one more, by a
/// subquery, which the counts group; a window sums them all, to tell whether there were more.
///
/// # Errors
///
/// A `key` the table does not filter by, or by a kind no facet counts; the database's.
#[allow(clippy::too_many_arguments)]
async fn counted<'a, D>(
    pool: &'a Pool<D::Database>,
    table: &Table,
    key: &str,
    mut conditions: Vec<String>,
    mut values: Values<'a, D::Database>,
    term: &str,
    max: usize,
    rows: usize,
    cx: &PageContext<'_>,
) -> Result<Vec<FacetCount>>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    String: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    let facet = FacetSql::new::<D>(table, key, cx)?;
    let FacetSql {
        column,
        value,
        grouped,
        order,
        ..
    } = &facet;
    conditions.push(format!("{column} IS NOT NULL"));
    let mut selected = vec![
        format!("{value} AS {FACET_VALUE}"),
        format!("COUNT(*) AS {FACET_COUNT}"),
        format!("{} AS {FACET_ROWS}", D::whole("SUM(COUNT(*)) OVER ()")),
    ];
    if let Some(labelled) = facet.labelled(FACET_ROWS) {
        selected.push(format!("{labelled} AS {FACET_LABEL}"));
    }
    let labelled = facet.labelled(table.name);
    if !term.is_empty() {
        let pattern = pattern(term);
        let mut held = vec![D::holds(value, "?")];
        values.add(pattern.clone());
        if let Some(labelled) = &labelled {
            held.push(D::holds(labelled, "?"));
            values.add(pattern);
        }
        conditions.push(format!("({})", held.join(" OR ")));
    }
    values.add(bigint(u64::try_from(rows.saturating_add(1)).unwrap_or(u64::MAX)));
    values.add(bigint(u64::try_from(max.min(MAX_FACET_VALUES)).unwrap_or(0)));
    let sql = statement::<D>(&format!(
        "SELECT {} FROM (SELECT {column} FROM {}{} LIMIT ?) AS {FACET_ROWS} GROUP BY {grouped} ORDER BY {order} \
         LIMIT ?",
        selected.join(", "),
        table.name,
        where_clause(&conditions)
    ));
    let read = D::Database::fetch_all(pool, sql, values.into_arguments()?)
        .await
        .map_err(failed)?;
    read.iter()
        .map(|row| {
            let count = D::Database::number(row, FACET_COUNT).map_err(failed)?;
            let counted = D::Database::number(row, FACET_ROWS).map_err(failed)?;
            Ok(FacetCount {
                value: D::Database::text(row, FACET_VALUE).map_err(failed)?.unwrap_or_default(),
                label: if facet.join.is_some() {
                    D::Database::text(row, FACET_LABEL).map_err(failed)?
                } else {
                    None
                },
                count: u64::try_from(count).unwrap_or(0),
                more: usize::try_from(counted).is_ok_and(|counted| counted > rows),
            })
        })
        .collect()
}

impl<D, R, N> CrudProvider for SqlCrud<D, R, N>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    R: TableRecord<D::Database> + 'static,
    R::Id: Key<D::Database>,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    String: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    Option<String>: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    f64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    bool: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    async fn find(&self, key: &R::Id, cx: &PageContext<'_>) -> Result<Option<Versioned<R>>> {
        let mut values = Values::new();
        let conditions = self.conditions(Some(key), cx, &mut values)?;
        let versioning = self.versioning();
        let mut selected = vec!["*".to_owned()];
        selected.extend(self.table.labels::<D>(self.table.name, cx));
        match versioning {
            Versioning::Column(_) => {}
            Versioning::Expression(expression) => selected.push(format!("{expression} AS {VERSION}")),
            Versioning::Values => selected.extend(self.texts()),
        }
        let sql = statement::<D>(&format!(
            "SELECT {} FROM {}{}",
            selected.join(", "),
            self.table.name,
            where_clause(&conditions)
        ));
        let row = D::Database::fetch_first(&self.pool, sql, values.into_arguments()?)
            .await
            .map_err(failed)?;
        let Some(row) = row else {
            return Ok(None);
        };
        let version = match versioning {
            Versioning::Column(column) => D::Database::number(&row, &bare(column)).map_err(failed)?,
            Versioning::Expression(_) => D::Database::number(&row, VERSION).map_err(failed)?,
            Versioning::Values => {
                return Ok(Some(Versioned {
                    record: R::from_row(&row).map_err(failed)?,
                    version: hash(&self.read_values(&row)?),
                }));
            }
        };
        Ok(Some(Versioned {
            record: R::from_row(&row).map_err(failed)?,
            version: u64::try_from(version)
                .map_err(|_| Error::new(ErrorKind::Internal, format!("a record's version is {version}")))?,
        }))
    }

    async fn save(&self, record: &R, version: Option<u64>, cx: &PageContext<'_>) -> Result<Saved<R::Id>> {
        match (record.id(), version) {
            (Some(id), Some(version)) => self.update(&id, version, record, cx).await,
            (None, _) if !self.table.written_key => self.insert(record, None, cx).await,
            (Some(id), None) if self.table.written_key => self.insert(record, Some(&id), cx).await,
            (Some(_), None) => Ok(Saved::Stale),
            (None, _) => Err(Error::new(
                ErrorKind::BadRequest,
                format!("a record of the table `{}` has no key", self.table.name),
            )),
        }
    }

    async fn delete(&self, key: &R::Id, version: u64, cx: &PageContext<'_>) -> Result<Written> {
        let versioning = self.versioning();
        let mut transaction = self.begin().await?;
        let before = if matches!(versioning, Versioning::Values) || self.audit.is_some() {
            match self.values_of(&mut transaction, key, cx).await? {
                None => return Ok(Written::Gone),
                read => read,
            }
        } else {
            None
        };
        let empty = Vec::new();
        let read = match versioning {
            Versioning::Values => match &before {
                Some(read) if hash(read) == version => read,
                _ => return Ok(Written::Changed),
            },
            _ => &empty,
        };
        // The conditions of the record at its version, in `scopes`.
        let at_version = |scopes: &[Arc<Scope<D::Database>>]| {
            let mut values = Values::new();
            let mut conditions = self.conditions_in(scopes, Some(key), cx, &mut values)?;
            match versioning {
                Versioning::Column(expression) | Versioning::Expression(expression) => {
                    conditions.push(format!("{expression} = ?"));
                    // A version past an `i64` is no record's.
                    values.add(i64::try_from(version).unwrap_or(-1));
                }
                Versioning::Values => conditions.extend(self.unchanged(read, &mut values)),
            }
            Ok::<_, Error>((conditions, values))
        };
        let mut scopes = self.scopes.to_vec();
        if let Some(hook) = &self.before_delete {
            let (conditions, values) = at_version(&scopes)?;
            if !self.is_there(&mut transaction, &conditions, values).await? {
                drop(transaction);
                return self.written(0, key, cx).await;
            }
            if let Err(error) = hook.run(&mut transaction, key, cx).await {
                return refused_with::<D>(&self.table, error).map(Written::Refused);
            }
            // The record met the conditions, and the rows the hook deleted may have been why. The columns are of its own
            // row, so the delete checks them itself.
            scopes.retain(|scope| scope.column().is_some());
        }
        let (conditions, values) = at_version(&scopes)?;
        let delete = match (self.table.marked, versioning) {
            (None, _) => format!("DELETE FROM {}", self.table.name),
            (Some(marked), Versioning::Column(version)) => {
                format!(
                    "UPDATE {} SET {marked} = TRUE, {version} = {version} + 1",
                    self.table.name
                )
            }
            (Some(marked), _) => format!("UPDATE {} SET {marked} = TRUE", self.table.name),
        };
        let sql = statement::<D>(&format!("{delete}{}", where_clause(&conditions)));
        let changed = match D::Database::execute_on(&mut transaction, sql, values.into_arguments()?).await {
            Ok(changed) => changed,
            Err(error) => {
                refused::<D>(error)?;
                return Ok(Written::Refused(Refusal::default()));
            }
        };
        if changed > 0 {
            self.log(&mut transaction, "delete", key, before, None, cx).await?;
            // A constraint checked at the end refuses the commit.
            if let Err(error) = transaction.commit().await {
                refused::<D>(error)?;
                return Ok(Written::Refused(Refusal::default()));
            }
            return Ok(Written::Done);
        }
        drop(transaction);
        self.written(changed, key, cx).await
    }

    fn takes(&self, key: &str, criterion: &Criterion, _cx: &PageContext<'_>) -> bool {
        self.table.takes(key, criterion)
    }
}

impl<D, R, N> SqlCrud<D, R, N>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    R: TableRecord<D::Database> + 'static,
    R::Id: Key<D::Database>,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    String: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    Option<String>: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    /// Inserts `record` at version 1 with the key `key` the table writes, or the one the database chooses, and gives
    /// that key; [`Saved::Taken`] when another record has `key`, [`Saved::Refused`] when the database refuses its values.
    async fn insert(&self, record: &R, key: Option<&R::Id>, cx: &PageContext<'_>) -> Result<Saved<R::Id>> {
        let table = &*self.table;
        let mut values = Values::new();
        record.bind(&mut values);
        let mut columns: Vec<&str> = (table.columns.iter().enumerate())
            .filter(|(n, _)| !values.kept.contains(n))
            .map(|(_, column)| *column)
            .collect();
        if let Some(key) = key {
            self.check_key()?;
            key.bind(&mut values);
            columns.extend(&table.key);
        }
        let mut written: Vec<&str> = vec!["?"; columns.len()];
        if let Some(version) = table.version {
            columns.push(version);
            written.push("1");
        }
        if let Some(marked) = table.marked {
            columns.push(marked);
            written.push("FALSE");
        }
        for scope in self.scopes.iter() {
            if let Scope::Column {
                column,
                value,
                written: false,
            } = &**scope
            {
                columns.push(column);
                written.push("?");
                value(cx, &mut values)?;
            }
        }
        let sql = format!(
            "INSERT INTO {} ({}) VALUES ({})",
            table.name,
            columns.join(", "),
            written.join(", ")
        );
        let mut transaction = self.begin().await?;
        let written_key = key.is_some();
        let key = match key {
            Some(key) => {
                let sql = statement::<D>(&sql);
                if let Err(error) = D::Database::execute_on(&mut transaction, sql, values.into_arguments()?).await {
                    return unsaved::<D, _>(table, true, error);
                }
                key.clone()
            }
            None => {
                let columns = table.key.join(", ");
                let (sql, arguments) = match D::inserted_key(table.name, &columns) {
                    None => (format!("{sql} RETURNING {columns}"), values.into_arguments()?),
                    Some(read) => {
                        let sql = statement::<D>(&sql);
                        let written = D::Database::execute_on(&mut transaction, sql, values.into_arguments()?);
                        if let Err(error) = written.await {
                            return unsaved::<D, _>(table, false, error);
                        }
                        (read, Values::<D::Database>::new().into_arguments()?)
                    }
                };
                let row = match D::Database::fetch_first_on(&mut transaction, statement::<D>(&sql), arguments).await {
                    Ok(row) => row,
                    Err(error) => return unsaved::<D, _>(table, false, error),
                };
                let row = row.ok_or_else(|| Error::new(ErrorKind::Internal, "an insert of the records gave no key"))?;
                let names: Vec<String> = table.key.iter().map(|column| bare(column)).collect();
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                R::Id::read(&row, &names).map_err(failed)?
            }
        };
        if let Some(hook) = &self.after_save
            && let Err(error) = hook.run(&mut transaction, &key, record, cx).await
        {
            return refused_with::<D>(table, error).map(Saved::Refused);
        }
        self.check_written(&mut transaction, &key, cx).await?;
        if self.audit.is_some() {
            let after = self.values_of(&mut transaction, &key, cx).await?;
            self.log(&mut transaction, "insert", &key, None, after, cx).await?;
        }
        // A constraint checked at the end refuses the commit.
        if let Err(error) = transaction.commit().await {
            return unsaved::<D, _>(table, written_key, error);
        }
        Ok(Saved::Inserted(key))
    }

    /// Writes `record` over the record whose id is `key`, when it is at `version`.
    async fn update(&self, key: &R::Id, version: u64, record: &R, cx: &PageContext<'_>) -> Result<Saved<R::Id>> {
        let versioning = self.versioning();
        let mut transaction = self.begin().await?;
        let before = if matches!(versioning, Versioning::Values) || self.audit.is_some() {
            match self.values_of(&mut transaction, key, cx).await? {
                None => return Ok(Saved::Stale),
                read => read,
            }
        } else {
            None
        };
        let empty = Vec::new();
        let read = match versioning {
            Versioning::Values => match &before {
                Some(read) if hash(read) == version => read,
                _ => return Ok(Saved::Stale),
            },
            _ => &empty,
        };
        let table = &*self.table;
        let mut values = Values::new();
        record.bind(&mut values);
        let mut set: Vec<String> = (table.columns.iter().enumerate())
            .map(|(n, column)| {
                let value = if values.kept.contains(&n) { column } else { "?" };
                format!("{column} = {value}")
            })
            .collect();
        let mut conditions = self.conditions(Some(key), cx, &mut values)?;
        match versioning {
            Versioning::Column(column) => {
                let Ok(at) = i64::try_from(version) else {
                    return Ok(Saved::Stale);
                };
                set.push(format!("{column} = {column} + 1"));
                conditions.push(format!("{column} = ?"));
                values.add(at);
            }
            Versioning::Expression(expression) => {
                let Ok(at) = i64::try_from(version) else {
                    return Ok(Saved::Stale);
                };
                conditions.push(format!("{expression} = ?"));
                values.add(at);
            }
            Versioning::Values => conditions.extend(self.unchanged(read, &mut values)),
        }
        let sql = statement::<D>(&format!(
            "UPDATE {} SET {}{}",
            table.name,
            set.join(", "),
            where_clause(&conditions)
        ));
        let changed = match D::Database::execute_on(&mut transaction, sql, values.into_arguments()?).await {
            Ok(changed) => changed,
            Err(error) => return unsaved::<D, _>(table, false, error),
        };
        if changed == 0 {
            return Ok(Saved::Stale);
        }
        if let Some(hook) = &self.after_save
            && let Err(error) = hook.run(&mut transaction, key, record, cx).await
        {
            return refused_with::<D>(table, error).map(Saved::Refused);
        }
        self.check_written(&mut transaction, key, cx).await?;
        if self.audit.is_some() {
            let after = self.values_of(&mut transaction, key, cx).await?;
            self.log(&mut transaction, "update", key, before, after, cx).await?;
        }
        // A constraint checked at the end refuses the commit.
        if let Err(error) = transaction.commit().await {
            return unsaved::<D, _>(table, false, error);
        }
        Ok(Saved::Updated)
    }

    /// A `Forbidden` error when the record whose key is `key`, just written on `connection`, is out of a scope, by a
    /// column the records write or by a condition; nothing when no scope is such.
    async fn check_written(&self, connection: &mut Connection<D>, key: &R::Id, cx: &PageContext<'_>) -> Result<()> {
        if !self.scopes.iter().any(|scope| scope.may_be_left()) {
            return Ok(());
        }
        let mut values = Values::new();
        let conditions = self.conditions(Some(key), cx, &mut values)?;
        if self.is_there(connection, &conditions, values).await? {
            Ok(())
        } else {
            Err(Error::new(
                ErrorKind::Forbidden,
                "the record is written out of its scope",
            ))
        }
    }

    /// A transaction of the records' pool.
    async fn begin(&self) -> Result<Transaction<D>> {
        self.pool.begin().await.map_err(failed)
    }

    /// Writes the change `action` of the record whose key is `key`, from the values `before` to `after`, into the
    /// audit log, if the records keep one, on `connection`.
    async fn log(
        &self,
        connection: &mut Connection<D>,
        action: &str,
        key: &R::Id,
        before: Read,
        after: Read,
        cx: &PageContext<'_>,
    ) -> Result<()> {
        let Some(audit) = &self.audit else {
            return Ok(());
        };
        // What an insert leaves empty did not change.
        let was = |n: usize| before.as_ref().and_then(|read| read[n].as_ref());
        let changed = |n: usize| after.as_ref().is_some_and(|read| read[n].as_ref() != was(n));
        let [before, after] = [
            before.as_ref().map(|read| json(&self.table, read, |_| false)),
            after.as_ref().map(|read| json(&self.table, read, changed)),
        ];
        let mut values = Values::new();
        values
            .add((audit.user)(cx)?)
            .add(self.table.name.to_owned())
            .add(key.to_string())
            .add(action.to_owned())
            .add(before)
            .add(after);
        let sql = statement::<D>(&format!(
            "INSERT INTO {} ({}) VALUES ({}, ?, ?, ?, ?, ?, ?)",
            audit.log,
            AUDIT_NAMES.join(", "),
            D::now()
        ));
        D::Database::execute_on(connection, sql, values.into_arguments()?)
            .await
            .map_err(failed)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_takes_the_criteria_of_its_filters_by_their_kind() {
        let table = Table::new("note")
            .filter("name", "text", Filtered::Text)
            .filter("rank", "rank", Filtered::Number);
        assert!(table.takes("name", &Criterion::contains("a")));
        assert!(table.takes("rank", &Criterion::Between(None, None)));
        assert!(!table.takes("name", &Criterion::Is(true)));
        assert!(!table.takes("owner", &Criterion::contains("a")));
    }

    #[test]
    fn a_text_only_shown_is_cut() {
        assert_eq!(cut(None), None);
        assert_eq!(cut(Some("é".repeat(500))), Some("é".repeat(500)));
        assert_eq!(cut(Some("é".repeat(501))), Some(format!("{}…", "é".repeat(500))));
    }

    #[test]
    fn a_name_is_plain_or_quoted_a_tables_after_its_schemas() {
        assert_eq!(table_name(r#"sales."Rental""#), r#"sales."Rental""#);
        assert_eq!(column_name(r#""say ""hi""""#), r#""say ""hi""""#);
        assert_eq!(bare(r#""say ""hi""""#), r#"say "hi""#);
        assert_eq!(bare("Order"), "Order");
        for wrong in [
            "", "1a", "a b", r#""""#, r#""a"b"#, r#""a"""#, "a.", ".a", "a\0", "\"a\0\"",
        ] {
            assert!(name_parts(wrong).is_none(), "{wrong:?}");
        }
        assert!(std::panic::catch_unwind(|| column_name("sales.rental")).is_err());
        assert!(std::panic::catch_unwind(|| table_name("a.b.c")).is_err());
    }

    #[test]
    fn a_refusal_names_the_fields_of_the_constraint_and_the_key() {
        let table = Table::new(r#"sales."Note""#)
            .written_key(["code"])
            .field(r#""Text""#, "text")
            .constraint(Constraint::Unique, "note_text", [r#""Text""#, "rank"])
            .constraint(Constraint::Check, "text", ["rank"]);
        let told = |constraint, name: &str, table_name: Option<&str>, columns: &[&str]| {
            let (refusal, key) = table.refusal(
                constraint,
                Broken {
                    constraint: Some(name.to_owned()),
                    table: table_name.map(str::to_owned),
                    columns: columns.iter().map(|&column| column.to_owned()).collect(),
                },
            );
            (refusal.constraint, refusal.fields.join(" "), key)
        };
        let unique = Some(Constraint::Unique);
        assert_eq!(
            told(Constraint::Unique, "note_text", Some("note"), &[]),
            (unique, "text rank".to_owned(), false)
        );
        assert_eq!(
            told(Constraint::Unique, "", None, &["code"]),
            (unique, "code".to_owned(), true)
        );
        assert_eq!(
            told(Constraint::Unique, "note_pkey", None, &[]),
            (unique, String::new(), true)
        );
        assert_eq!(
            told(Constraint::Unique, "text", Some("log"), &[]),
            (None, String::new(), false),
            "a trigger wrote another table"
        );
        assert_eq!(
            told(Constraint::Check, "text", None, &[]),
            (Some(Constraint::Check), "rank".to_owned(), false)
        );
        assert_eq!(
            told(Constraint::Reference, "text", None, &[]),
            (Some(Constraint::Reference), String::new(), false)
        );
        let keyed = Table::new("note")
            .written_key(["code"])
            .constraint(Constraint::Unique, "note_pkey", ["code"]);
        let other = Broken {
            constraint: Some("note_lower".to_owned()),
            ..Broken::default()
        };
        assert!(!keyed.refusal(Constraint::Unique, other).1, "the key's is known");
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn the_messages_of_sqlite_tell_the_constraint() {
        use sqlx::error::ErrorKind::{CheckViolation, ForeignKeyViolation, UniqueViolation};
        let columns = broken_on_sqlite(&UniqueViolation, "UNIQUE constraint failed: note.text, note.rank");
        assert_eq!(columns.table.as_deref(), Some("note"));
        assert_eq!(columns.columns, ["text", "rank"]);
        let check = broken_on_sqlite(&CheckViolation, "CHECK constraint failed: rank >= 0");
        assert_eq!(check.constraint.as_deref(), Some("rank >= 0"));
        for (kind, message) in [
            (UniqueViolation, "UNIQUE constraint failed: index 'note_lower'"),
            (ForeignKeyViolation, "FOREIGN KEY constraint failed"),
        ] {
            assert_eq!(broken_on_sqlite(&kind, message), Broken::default());
        }
    }

    #[cfg(feature = "mysql")]
    #[test]
    fn the_messages_of_mysql_and_mariadb_tell_the_constraint() {
        use sqlx::error::ErrorKind::{CheckViolation, ForeignKeyViolation, NotNullViolation, UniqueViolation};
        for (kind, message, constraint, table) in [
            (
                UniqueViolation,
                "Duplicate entry 'x' for key 'other.y'' for key 'note.text'",
                Some("text"),
                Some("note"),
            ),
            (
                UniqueViolation,
                "Duplicate entry 'a.b' for key 'text'",
                Some("text"),
                None,
            ),
            (UniqueViolation, "Doppelter Eintrag 'a'", None, None),
            (
                ForeignKeyViolation,
                "Cannot add or update a child row: a foreign key constraint fails (`shop`.`re``mark`, CONSTRAINT \
                 `remark_note` FOREIGN KEY (`note`) REFERENCES `note` (`id`))",
                Some("remark_note"),
                Some("re`mark"),
            ),
            (
                CheckViolation,
                "Check constraint 'note_rank' is violated.",
                Some("note_rank"),
                None,
            ),
            (
                CheckViolation,
                "CONSTRAINT `note.rank` failed for `shop`.`note`",
                Some("rank"),
                Some("note"),
            ),
            (
                CheckViolation,
                "CONSTRAINT `note_rank` failed for `shop`.`note`",
                Some("note_rank"),
                Some("note"),
            ),
        ] {
            let broken = broken_on_mysql(&kind, message);
            assert_eq!(broken.constraint.as_deref(), constraint, "{message}");
            assert_eq!(broken.table.as_deref(), table, "{message}");
        }
        let missing = broken_on_mysql(&NotNullViolation, "Column 'text' cannot be null");
        assert_eq!(missing.columns, ["text"]);
    }

    #[cfg(feature = "mysql")]
    #[test]
    fn a_name_in_double_quotes_is_in_backticks_on_mysql() {
        assert_eq!(
            backticked(r#"SELECT "a""b", "it's `c`", '"%Y"' FROM "d"."e""#),
            r#"SELECT `a"b`, `it's ``c```, '"%Y"' FROM `d`.`e`"#
        );
    }

    #[test]
    fn a_label_is_quoted_when_its_names_were() {
        assert_eq!(label_name("customer", "name"), "customer_name");
        assert_eq!(label_name("Customer", "name"), "Customer_name");
        assert_eq!(label_name(r#"sales."Customer""#, "name"), r#""Customer_name""#);
        assert_eq!(label_name(r#""customer""#, r#""name""#), "customer_name");
    }
}
