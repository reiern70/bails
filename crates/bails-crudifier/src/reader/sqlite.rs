//! Reads the schema of a SQLite database, a file, from `sqlite_schema` and the pragmas into a [`Database`] of one
//! schema, named as the file.

use std::collections::HashMap;

use sqlx::Connection as _;
use sqlx::sqlite::{SqliteConnection, SqlitePool};

use super::{FEW_VALUES, LARGE, ReadError, ReadOptions, SchemaPool, sealed};
use crate::model::{
    Action, Check, Column, Counted, DataType, Database, Engine, ForeignKey, Key, Relation, RelationKind, TypeKind,
};
use crate::types::{self, RustType, SQLITE};

/// The rows of a table whose values are counted, to find the columns of a few.
const COUNTED: u32 = 10_000;

impl sealed::Sealed for SqlitePool {}

impl SchemaPool for SqlitePool {
    async fn read(&self, options: &ReadOptions) -> Result<Database, ReadError> {
        let name = name(self);
        if let Some(other) = options.schemas.iter().find(|schema| **schema != name) {
            return Err(ReadError::Unusable(format!(
                "a file of SQLite has one schema, named as the file, {name:?}, not {other:?}"
            )));
        }
        read(&mut *self.acquire().await?, name).await
    }

    async fn read_again(&self, schemas: &[String]) -> Result<Database, ReadError> {
        // The application finds its tables in the file of its URL, whatever its name there.
        let mut database = self.read(&ReadOptions::default()).await?;
        if let [name] = schemas {
            database.rename_schema(name);
        }
        Ok(database)
    }
}

/// The name of the file of `pool` without its extension, `main` for a database in memory.
fn name(pool: &SqlitePool) -> String {
    let options = pool.connect_options();
    let file = options.get_filename();
    if file.to_string_lossy().starts_with("file:") {
        return "main".to_owned();
    }
    let name = file.file_stem().map(|name| name.to_string_lossy().into_owned());
    name.filter(|name| !name.is_empty())
        .unwrap_or_else(|| "main".to_owned())
}

/// Reads the database as the schema `schema`, in one transaction.
async fn read(connection: &mut SqliteConnection, schema: String) -> Result<Database, ReadError> {
    let mut transaction = connection.begin().await?;
    let connection = &mut *transaction;
    let found: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "select l.name, l.type, s.sql from pragma_table_list l join sqlite_schema s on s.name = l.name \
         where l.schema = 'main' and s.type in ('table', 'view') and l.type in ('table', 'view', 'virtual') \
         and l.name not like 'sqlite\\_%' escape '\\' and l.name <> '_sqlx_migrations' order by l.name",
    )
    .fetch_all(&mut *connection)
    .await?;
    let mut relations = Vec::new();
    for (name, kind, sql) in found {
        let kind = match kind.as_str() {
            "view" => RelationKind::View,
            "virtual" => RelationKind::ForeignTable,
            _ => RelationKind::Table,
        };
        let mut relation = Relation {
            schema: schema.clone(),
            name,
            kind,
            comment: None,
            columns: Vec::new(),
            primary_key: None,
            uniques: Vec::new(),
            foreign_keys: Vec::new(),
            checks: Vec::new(),
            large: false,
        };
        match read_columns(connection, &mut relation).await {
            Ok(()) => {}
            // A view of what is no longer there, or a table of a module that is not: no one can read it.
            Err(sqlx::Error::Database(_)) if !kind.is_table() => continue,
            Err(e) => return Err(e.into()),
        }
        if kind.is_table() {
            read_uniques(connection, &mut relation).await?;
            relation.checks = checks(sql.as_deref().unwrap_or_default(), &relation.columns);
            count(connection, &mut relation).await?;
            read_counted(connection, &mut relation).await?;
        }
        relations.push(relation);
    }
    read_foreign_keys(connection, &mut relations).await?;
    transaction.rollback().await?;
    Ok(Database {
        engine: Engine::Sqlite,
        schemas: vec![schema],
        relations,
        enums: Vec::new(),
        domains: Vec::new(),
    })
}

async fn read_columns(connection: &mut SqliteConnection, relation: &mut Relation) -> Result<(), sqlx::Error> {
    let found: Vec<(String, String, bool, Option<String>, i64, i64)> = sqlx::query_as(
        "select name, type, \"notnull\", dflt_value, pk, hidden from pragma_table_xinfo(?, 'main') order by cid",
    )
    .bind(&relation.name)
    .fetch_all(&mut *connection)
    .await?;
    let table = relation.kind.is_table();
    let mut key: Vec<(i64, String)> = Vec::new();
    for (name, sql, not_null, default, place, hidden) in found {
        // A column of a virtual table that no select of all columns gives.
        if hidden == 1 {
            continue;
        }
        if place > 0 {
            key.push((place, name.clone()));
        }
        relation.columns.push(Column {
            name,
            data_type: data_type(sql),
            // A key may hold nulls in some tables, but no row is found by one.
            not_null: table && (not_null || place > 0),
            default: default.filter(|d| table && !d.eq_ignore_ascii_case("null")),
            generated_key: false,
            computed: matches!(hidden, 2 | 3),
            comment: None,
            few_values: false,
            counted: None,
        });
    }
    key.sort();
    if key.is_empty() {
        // Its rows are only read, so what a column without a type holds is shown as its text.
        for column in &mut relation.columns {
            if types::sqlite(&column.data_type.name).is_none() && no_type(&column.data_type.name) {
                "untyped".clone_into(&mut column.data_type.name);
            }
        }
        return Ok(());
    }
    relation.primary_key = Some(Key {
        name: "PRIMARY".to_owned(),
        columns: key.into_iter().map(|(_, name)| name).collect(),
    });
    Ok(())
}

/// Whether a column of the type `name` holds values of any.
fn no_type(name: &str) -> bool {
    matches!(name, "" | "any")
}

/// The type a column declares as `sql`, named without its size.
fn data_type(sql: String) -> DataType {
    let written = sql.to_ascii_lowercase();
    let written: String = written.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = if written.replace(' ', "") == "tinyint(1)" {
        "bool".to_owned()
    } else {
        let mut name = written.clone();
        if let (Some(open), Some(close)) = (written.find('('), written.rfind(')'))
            && open < close
        {
            name = format!("{} {}", written[..open].trim(), written[close + 1..].trim());
        }
        name.trim().to_owned()
    };
    DataType {
        schema: SQLITE.to_owned(),
        name,
        sql,
        kind: TypeKind::Base,
    }
}

/// The unique indexes of whole columns, and whether the database numbers the key.
async fn read_uniques(connection: &mut SqliteConnection, relation: &mut Relation) -> Result<(), sqlx::Error> {
    let found: Vec<(String, String, bool)> =
        sqlx::query_as("select name, origin, partial from pragma_index_list(?, 'main') where \"unique\" order by name")
            .bind(&relation.name)
            .fetch_all(&mut *connection)
            .await?;
    // The key that is the number of the row has no index.
    let indexed = found.iter().any(|(_, origin, _)| origin == "pk");
    for (index, origin, partial) in found {
        if origin == "pk" || partial {
            continue;
        }
        let columns: Vec<Option<String>> =
            sqlx::query_scalar("select name from pragma_index_info(?, 'main') order by seqno")
                .bind(&index)
                .fetch_all(&mut *connection)
                .await?;
        // An expression has no name.
        if let Some(columns) = columns.into_iter().collect() {
            relation.uniques.push(Key { name: index, columns });
        }
    }
    if let Some(Key { columns, .. }) = &relation.primary_key
        && let [key] = columns.as_slice()
        && !indexed
        && let Some(column) = relation.columns.iter_mut().find(|c| c.name == *key)
    {
        column.generated_key = column.data_type.name == "integer";
    }
    Ok(())
}

/// Whether the table is large, and which of its columns of texts have few values: SQLite keeps no statistics unless it
/// is told to.
async fn count(connection: &mut SqliteConnection, relation: &mut Relation) -> Result<(), sqlx::Error> {
    let table = quoted(&relation.name);
    let rows: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "select count(*) from (select 1 from {table} limit {COUNTED})"
    )))
    .fetch_one(&mut *connection)
    .await?;
    relation.large = rows as f32 > LARGE;
    for column in &mut relation.columns {
        if types::sqlite(&column.data_type.name) != Some(RustType::Text) {
            continue;
        }
        let name = quoted(&column.name);
        let values: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "select count(distinct {name}) from (select {name} from {table} limit {COUNTED})"
        )))
        .fetch_one(&mut *connection)
        .await?;
        // As many as the rows grow by are not few.
        column.few_values = (2.0..=FEW_VALUES).contains(&(values as f32)) && values * 10 <= rows;
    }
    Ok(())
}

/// What the numbers in the columns of dates and moments count, by the first rows.
async fn read_counted(connection: &mut SqliteConnection, relation: &mut Relation) -> Result<(), sqlx::Error> {
    let table = quoted(&relation.name);
    for column in &mut relation.columns {
        let dated = matches!(
            types::sqlite(&column.data_type.name),
            Some(RustType::Date | RustType::Timestamp | RustType::TimestampTz)
        );
        if !dated {
            continue;
        }
        let name = quoted(&column.name);
        // A zero often stands for none.
        let (least, most, numbers, others): (Option<f64>, Option<f64>, i64, i64) =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "select cast(min(n) as real), cast(max(n) as real), count(n), count(v) - count(n) from \
             (select v, case when typeof(v) in ('integer', 'real') then v end as n from \
             (select {name} as v from {table} limit {COUNTED}) where v is not 0)"
            )))
            .fetch_one(&mut *connection)
            .await?;
        if let (Some(least), Some(most)) = (least, most)
            && numbers >= others
        {
            column.counted = counted(least, most);
        }
    }
    Ok(())
}

/// What the numbers from `least` to `most` of a column of dates or moments count, if they tell: the days of 1600 to 3000,
/// or the seconds or milliseconds of 1900 to 2200, one of them so far from 1970 that it is not the digits of a date, as
/// 20261231, nor counts the other.
fn counted(least: f64, most: f64) -> Option<Counted> {
    const FIRST: f64 = -2_208_988_800.0;
    const LAST: f64 = 7_258_118_400.0;
    let within = |first: f64, last: f64| first <= least && most < last;
    let farthest = least.abs().max(most.abs());
    if within(2_305_447.5, 2_816_787.5) {
        Some(Counted::JulianDays)
    } else if within(FIRST, LAST) && farthest >= 1e8 {
        Some(Counted::Seconds)
    } else if within(FIRST * 1000.0, LAST * 1000.0) && farthest >= 3e11 {
        Some(Counted::Milliseconds)
    } else {
        None
    }
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// The foreign keys, whose names, and the table and the columns they point to, SQLite takes in any case.
async fn read_foreign_keys(connection: &mut SqliteConnection, relations: &mut [Relation]) -> Result<(), sqlx::Error> {
    type Target = (String, Vec<String>, Vec<String>);
    type KeyRow = (i64, i64, String, String, Option<String>, String, String);
    let targets: HashMap<String, Target> = relations
        .iter()
        .filter(|r| r.kind.is_table())
        .map(|r| {
            let columns = r.columns.iter().map(|c| c.name.clone()).collect();
            let key = r.primary_key.as_ref().map(|k| k.columns.clone()).unwrap_or_default();
            (r.name.to_ascii_lowercase(), (r.name.clone(), columns, key))
        })
        .collect();
    let same = |columns: &[String], name: &str| columns.iter().find(|c| c.eq_ignore_ascii_case(name)).cloned();
    for relation in relations.iter_mut().filter(|r| r.kind.is_table()) {
        let found: Vec<KeyRow> = sqlx::query_as(
            "select id, seq, \"table\", \"from\", \"to\", on_delete, on_update \
             from pragma_foreign_key_list(?, 'main') order by id, seq",
        )
        .bind(&relation.name)
        .fetch_all(&mut *connection)
        .await?;
        let own: Vec<String> = relation.columns.iter().map(|c| c.name.clone()).collect();
        for (id, place, table, column, to, on_delete, on_update) in found {
            let target = targets.get(&table.to_ascii_lowercase());
            let column = same(&own, &column).unwrap_or(column);
            let to = match (to, target) {
                (Some(to), Some((_, columns, _))) => same(columns, &to).unwrap_or(to),
                (Some(to), None) => to,
                // It points to the key.
                (None, target) => target
                    .and_then(|(_, _, key)| key.get(usize::try_from(place).ok()?).cloned())
                    .unwrap_or_default(),
            };
            let name = format!("foreign_key_{id}");
            match relation.foreign_keys.last_mut() {
                Some(key) if key.name == name => {
                    key.columns.push(column);
                    key.target_columns.push(to);
                }
                _ => relation.foreign_keys.push(ForeignKey {
                    name,
                    columns: vec![column],
                    target_schema: relation.schema.clone(),
                    target_table: target.map_or(table, |(name, ..)| name.clone()),
                    target_columns: vec![to],
                    on_delete: action(&on_delete),
                    on_update: action(&on_update),
                }),
            }
        }
    }
    Ok(())
}

fn action(rule: &str) -> Action {
    match rule {
        "RESTRICT" => Action::Restrict,
        "CASCADE" => Action::Cascade,
        "SET NULL" => Action::SetNull,
        "SET DEFAULT" => Action::SetDefault,
        _ => Action::NoAction,
    }
}

/// A word, a name or a sign of a statement of SQL.
struct Token<'s> {
    /// Where it starts and ends.
    at: (usize, usize),
    /// The name it is or may be, without its quotes; none for a text or a sign.
    name: Option<String>,
    /// It as it is written.
    text: &'s str,
}

/// The words, names and signs of `sql`, without its comments.
fn tokens(sql: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(c) = sql[at..].chars().next() {
        let rest = &sql[at..];
        let word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
        let length = match c {
            _ if c.is_whitespace() => {
                at += c.len_utf8();
                continue;
            }
            '-' if rest.starts_with("--") => {
                at += rest.find('\n').unwrap_or(rest.len());
                continue;
            }
            '/' if rest.starts_with("/*") => {
                at += rest.find("*/").map_or(rest.len(), |end| end + 2);
                continue;
            }
            '\'' | '"' | '`' => quoted_length(rest, c),
            '[' => rest.find(']').map_or(rest.len(), |end| end + 1),
            _ if word(c) => rest.find(|c| !word(c)).unwrap_or(rest.len()),
            _ => c.len_utf8(),
        };
        let text = &rest[..length];
        let within = || text.get(1..length - 1).unwrap_or_default();
        let name = match c {
            '"' | '`' => Some(within().replace(&format!("{c}{c}"), &c.to_string())),
            '[' => Some(within().to_owned()),
            _ if word(c) => Some(text.to_owned()),
            _ => None,
        };
        tokens.push(Token {
            at: (at, at + length),
            name,
            text,
        });
        at += length;
    }
    tokens
}

/// The length of what `text` starts with, between two of `quote`, which is written twice within.
fn quoted_length(text: &str, quote: char) -> usize {
    let mut chars = text.char_indices().skip(1).peekable();
    while let Some((at, c)) = chars.next() {
        if c == quote && chars.next_if(|(_, next)| *next == quote).is_none() {
            return at + 1;
        }
    }
    text.len()
}

/// The checks of the table that `sql` creates, whose columns are `columns`: only its text has them.
fn checks(sql: &str, columns: &[Column]) -> Vec<Check> {
    let tokens = tokens(sql);
    let is = |at: Option<usize>, word: &str| {
        at.and_then(|at| tokens.get(at))
            .is_some_and(|t| t.text.eq_ignore_ascii_case(word))
    };
    let mut checks: Vec<Check> = Vec::new();
    let mut at = 0;
    while at < tokens.len() {
        if !is(Some(at), "check") || !is(Some(at + 1), "(") {
            at += 1;
            continue;
        }
        let mut depth = 0;
        let end = (at + 1..tokens.len()).find(|&n| {
            match tokens[n].text {
                "(" => depth += 1,
                ")" => depth -= 1,
                _ => {}
            }
            depth == 0
        });
        let Some(end) = end else { break };
        let named = is(at.checked_sub(2), "constraint").then(|| tokens[at - 1].name.clone());
        let read = |c: &&Column| {
            let names = tokens[at + 2..end].iter().filter_map(|t| t.name.as_deref());
            names.into_iter().any(|name| name.eq_ignore_ascii_case(&c.name))
        };
        checks.push(Check {
            name: named.flatten().unwrap_or_else(|| format!("check_{}", checks.len() + 1)),
            columns: columns.iter().filter(read).map(|c| c.name.clone()).collect(),
            definition: format!("CHECK {}", &sql[tokens[at + 1].at.0..tokens[end].at.1]),
        });
        at = end + 1;
    }
    checks.sort_by(|a, b| a.name.cmp(&b.name));
    checks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_type_is_named_without_its_size() {
        for (sql, name) in [
            ("NVARCHAR(160)", "nvarchar"),
            ("NUMERIC (10, 2)", "numeric"),
            ("tinyint(1)", "bool"),
            ("TINYINT(4)", "tinyint"),
            ("timestamp(6)  with time zone", "timestamp with time zone"),
            ("", ""),
        ] {
            let read = data_type(sql.to_owned());
            assert_eq!((read.name.as_str(), read.sql.as_str()), (name, sql));
        }
    }

    #[test]
    fn the_numbers_of_a_column_of_dates_tell_what_they_count() {
        for (least, most, what) in [
            (1_767_177_000.0, 1_798_713_005.0, Some(Counted::Seconds)),
            (-500_000_000.0, 3_600.0, Some(Counted::Seconds)),
            (86_400_000.0, 1_798_713_005_750.0, Some(Counted::Milliseconds)),
            (2_440_587.5, 2_461_405.9, Some(Counted::JulianDays)),
            (20_251_231.0, 20_261_231.0, None),
            (20_251_231_103_005.0, 20_261_231_103_005.0, None),
            (202_512_311_030.0, 202_612_311_030.0, None),
            (1_798_713_005_750_000.0, 1_798_713_005_750_000.0, None),
            (1.0, 12.0, None),
        ] {
            assert_eq!(counted(least, most), what, "{least} to {most}");
        }
    }

    #[test]
    fn checks_are_read_from_the_text_of_the_table() {
        let column = |name: &str| Column {
            name: name.to_owned(),
            data_type: data_type("int".to_owned()),
            not_null: false,
            default: None,
            generated_key: false,
            computed: false,
            comment: None,
            few_values: false,
            counted: None,
        };
        let sql = "CREATE TABLE t (\n  a int check (a > 0), -- check (b)\n  [the b] text default 'check (a)' /* ( */,\n  \
                   \"check\" int,\n  CONSTRAINT \"b \"\"set\" CHECK ([the b] IN (')', 'é''') AND A < 9),\n  check (";
        let checks: Vec<(String, Vec<String>, String)> = checks(sql, &[column("a"), column("the b"), column("check")])
            .into_iter()
            .map(|c| (c.name, c.columns, c.definition))
            .collect();
        let texts = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            checks,
            [
                (
                    "b \"set".to_owned(),
                    texts(&["a", "the b"]),
                    "CHECK ([the b] IN (')', 'é''') AND A < 9)".to_owned()
                ),
                ("check_1".to_owned(), texts(&["a"]), "CHECK (a > 0)".to_owned()),
            ]
        );
    }
}
