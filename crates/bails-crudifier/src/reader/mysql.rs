//! Reads the schema of a MySQL or MariaDB database from `information_schema` into a [`Database`]: a schema is a
//! database of the server.

use std::collections::{HashMap, HashSet};

use sqlx::mysql::{MySqlConnection, MySqlPool};
use sqlx::{Connection as _, Row as _};

use super::{FEW_VALUES, LARGE, ReadError, ReadOptions, SchemaPool, sealed};
use crate::model::{
    Action, Check, Column, DataType, Database, Engine, EnumType, ForeignKey, Key, Relation, RelationKind, TypeKind,
};
use crate::types::MYSQL;

/// The oldest servers it reads: before them, a check or a cast the application needs is missing.
const OLDEST_MYSQL: (u32, u32, u32) = (8, 0, 17);
const OLDEST_MARIADB: (u32, u32, u32) = (10, 6, 0);

impl sealed::Sealed for MySqlPool {}

impl SchemaPool for MySqlPool {
    async fn read(&self, options: &ReadOptions) -> Result<Database, ReadError> {
        let mut connection = self.acquire().await?;
        let current = current(&mut connection).await?;
        match options.schemas.as_slice() {
            [one] if *one != current => Err(ReadError::Unusable(format!(
                "the database of the URL is {current:?}, not {one:?}: name {one:?} in the URL"
            ))),
            [] => read(&mut connection, std::slice::from_ref(&current)).await,
            several => read(&mut connection, several).await,
        }
    }

    async fn read_again(&self, schemas: &[String]) -> Result<Database, ReadError> {
        let [name] = schemas else {
            let schemas = schemas.to_vec();
            return self.read(&ReadOptions { schemas }).await;
        };
        // The application finds its tables in the database of its URL, whatever its name there.
        let mut database = self.read(&ReadOptions::default()).await?;
        database.rename_schema(name);
        Ok(database)
    }
}

/// The database of the connection, once the server is one of those read.
async fn current(connection: &mut MySqlConnection) -> Result<String, ReadError> {
    let version: String = sqlx::query_scalar("select cast(version() as char)")
        .fetch_one(&mut *connection)
        .await?;
    if !new_enough(&version) {
        return Err(ReadError::Unusable(format!(
            "the server is {version}: it is to be MySQL 8.0.17 or MariaDB 10.6, or newer"
        )));
    }
    let current: Option<String> = sqlx::query_scalar("select cast(database() as char)")
        .fetch_one(&mut *connection)
        .await?;
    current.ok_or_else(|| ReadError::Unusable("the URL names no database: mysql://user:password@host/name".to_owned()))
}

/// Whether the server of `version`, as it tells it, is one of those read.
fn new_enough(version: &str) -> bool {
    let maria = version.to_ascii_lowercase().contains("mariadb");
    // MariaDB once told an old version of MySQL before its own.
    let version = version.strip_prefix("5.5.5-").unwrap_or(version);
    let mut parts = version
        .split(|c: char| !c.is_ascii_digit())
        .map(|part| part.parse().unwrap_or_default());
    let mut part = || parts.next().unwrap_or_default();
    let version: (u32, u32, u32) = (part(), part(), part());
    version >= if maria { OLDEST_MARIADB } else { OLDEST_MYSQL }
}

/// The rows of `sql`, whose columns are all texts, with `schemas` in the place of its `{schemas}`.
async fn rows<const N: usize>(
    connection: &mut MySqlConnection,
    sql: &str,
    schemas: &[String],
) -> Result<Vec<[Option<String>; N]>, ReadError> {
    let sql = sql.replace("{schemas}", &vec!["?"; schemas.len()].join(", "));
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()));
    for schema in schemas {
        query = query.bind(schema);
    }
    let mut rows = Vec::new();
    for row in query.fetch_all(&mut *connection).await? {
        let mut texts = [const { None }; N];
        for (n, text) in texts.iter_mut().enumerate() {
            *text = row.try_get(n)?;
        }
        rows.push(texts);
    }
    Ok(rows)
}

/// The columns `names` of `information_schema` as texts, whatever type and collation a server gives them.
fn texts(names: &[&str]) -> String {
    let casts: Vec<String> = names.iter().map(|name| format!("cast({name} as char)")).collect();
    casts.join(", ")
}

/// The tables read, each found by its schema and name.
struct Relations {
    all: Vec<Relation>,
    places: HashMap<(String, String), usize>,
}

impl Relations {
    fn get(&mut self, schema: Option<String>, name: Option<String>) -> Option<&mut Relation> {
        let place = *self.places.get(&(schema?, name?))?;
        self.all.get_mut(place)
    }
}

/// Reads `schemas` in one transaction.
async fn read(connection: &mut MySqlConnection, schemas: &[String]) -> Result<Database, ReadError> {
    let mut transaction = connection.begin().await?;
    let connection = &mut *transaction;
    let there: Vec<[Option<String>; 1]> = rows(
        connection,
        &format!(
            "select {} from information_schema.schemata where schema_name in ({{schemas}})",
            texts(&["schema_name"])
        ),
        schemas,
    )
    .await?;
    let there: HashSet<String> = there.into_iter().flatten().flatten().collect();
    if let Some(missing) = schemas.iter().find(|s| !there.contains(*s)) {
        return Err(ReadError::NoSuchSchema(missing.clone()));
    }
    let mut schemas = schemas.to_vec();
    schemas.sort();
    schemas.dedup();

    let mut relations = read_relations(connection, &schemas).await?;
    let mut enums = Vec::new();
    read_columns(connection, &schemas, &mut relations, &mut enums).await?;
    read_indexes(connection, &schemas, &mut relations).await?;
    read_foreign_keys(connection, &schemas, &mut relations).await?;
    read_checks(connection, &schemas, &mut relations).await?;
    transaction.rollback().await?;

    enums.retain(|e: &EnumType| {
        relations
            .places
            .contains_key(&(e.schema.clone(), table_of(e).to_owned()))
    });
    enums.sort_by(|a, b| (&a.schema, &a.name).cmp(&(&b.schema, &b.name)));
    Ok(Database {
        engine: Engine::MySql,
        schemas,
        relations: relations.all,
        enums,
        domains: Vec::new(),
    })
}

/// The table whose column the enum `e` is the type of: it is named `table.column`.
fn table_of(e: &EnumType) -> &str {
    e.name.rsplit_once('.').map_or(e.name.as_str(), |(table, _)| table)
}

async fn read_relations(connection: &mut MySqlConnection, schemas: &[String]) -> Result<Relations, ReadError> {
    let found: Vec<[Option<String>; 6]> = rows(
        connection,
        &format!(
            "select {} from information_schema.tables where table_schema in ({{schemas}})",
            texts(&[
                "table_schema",
                "table_name",
                "table_type",
                "table_comment",
                "create_options",
                "table_rows"
            ])
        ),
        schemas,
    )
    .await?;
    let mut all = Vec::new();
    for [schema, name, kind, comment, options, count] in found {
        let (Some(schema), Some(name)) = (schema, name) else {
            continue;
        };
        let kind = match kind.unwrap_or_default().as_str() {
            "VIEW" => RelationKind::View,
            "BASE TABLE" | "SYSTEM VERSIONED" => {
                if options.unwrap_or_default().contains("partitioned") {
                    RelationKind::PartitionedTable
                } else {
                    RelationKind::Table
                }
            }
            // A sequence of MariaDB, and views of the server's own.
            _ => continue,
        };
        if name == "_sqlx_migrations" {
            continue;
        }
        all.push(Relation {
            schema,
            name,
            // The server says VIEW as the comment of a view, which has none.
            comment: comment.filter(|c| kind.is_table() && !c.is_empty()),
            kind,
            columns: Vec::new(),
            primary_key: None,
            uniques: Vec::new(),
            foreign_keys: Vec::new(),
            checks: Vec::new(),
            large: kind.is_table() && count.and_then(|c| c.parse().ok()).is_some_and(|c: f32| c > LARGE),
        });
    }
    all.sort_by(|a, b| (&a.schema, &a.name).cmp(&(&b.schema, &b.name)));
    let places = all
        .iter()
        .enumerate()
        .map(|(n, r)| ((r.schema.clone(), r.name.clone()), n))
        .collect();
    Ok(Relations { all, places })
}

async fn read_columns(
    connection: &mut MySqlConnection,
    schemas: &[String],
    relations: &mut Relations,
    enums: &mut Vec<EnumType>,
) -> Result<(), ReadError> {
    let found: Vec<[Option<String>; 9]> = rows(
        connection,
        &format!(
            "select {} from information_schema.columns where table_schema in ({{schemas}}) \
             order by table_schema, table_name, ordinal_position",
            texts(&[
                "table_schema",
                "table_name",
                "column_name",
                "data_type",
                "column_type",
                "is_nullable",
                "column_default",
                "extra",
                "column_comment"
            ])
        ),
        schemas,
    )
    .await?;
    for [
        schema,
        table,
        name,
        data_type,
        column_type,
        nullable,
        default,
        extra,
        comment,
    ] in found
    {
        let Some(relation) = relations.get(schema, table) else {
            continue;
        };
        let (name, data_type) = (name.unwrap_or_default(), data_type.unwrap_or_default());
        let extra = extra.unwrap_or_default().to_ascii_uppercase();
        // A select of all columns, as the records', lacks it.
        if extra.contains("INVISIBLE") {
            continue;
        }
        let sql = column_type.unwrap_or_default();
        let data_type = if data_type.eq_ignore_ascii_case("enum") {
            let enum_name = format!("{}.{name}", relation.name);
            enums.push(EnumType {
                schema: relation.schema.clone(),
                name: enum_name.clone(),
                labels: labels(&sql),
                comment: None,
            });
            DataType {
                schema: relation.schema.clone(),
                name: enum_name,
                sql,
                kind: TypeKind::Enum,
            }
        } else {
            base(&data_type, sql)
        };
        let computed = ["VIRTUAL GENERATED", "STORED GENERATED", "PERSISTENT"]
            .iter()
            .any(|kind| extra.contains(kind));
        relation.columns.push(Column {
            name,
            data_type,
            not_null: relation.kind.is_table() && nullable.as_deref() == Some("NO"),
            default: default.filter(|d| relation.kind.is_table() && d != "NULL"),
            generated_key: extra.contains("AUTO_INCREMENT"),
            computed,
            comment: comment.filter(|c| !c.is_empty()),
            few_values: false,
            counted: None,
        });
    }
    Ok(())
}

/// The type `data_type`, not an enum, that a column writes as `sql`.
fn base(data_type: &str, sql: String) -> DataType {
    let mut name = data_type.to_ascii_lowercase();
    let written = sql.to_ascii_lowercase();
    let unsigned = written.contains(" unsigned");
    let mut sql = sql;
    if written.starts_with("tinyint(1)") || written == "bit(1)" {
        "bool".clone_into(&mut name);
    } else if name == "year" {
        sql.clone_from(&name);
    } else if name.ends_with("int") {
        // The width a number is shown in, which some servers write and others do not.
        if !written.contains("zerofill") {
            sql.clone_from(&name);
            if unsigned {
                sql.push_str(" unsigned");
            }
        }
        if unsigned {
            name.push_str(" unsigned");
        }
    }
    DataType {
        schema: MYSQL.to_owned(),
        name,
        sql,
        kind: TypeKind::Base,
    }
}

/// The values of an enum written as `enum('a','it''s')`.
fn labels(sql: &str) -> Vec<String> {
    let mut labels = Vec::new();
    let mut label: Option<String> = None;
    let mut chars = sql.chars().peekable();
    while let Some(c) = chars.next() {
        let Some(open) = &mut label else {
            if c == '\'' {
                label = Some(String::new());
            }
            continue;
        };
        match c {
            '\'' if chars.peek() == Some(&'\'') => {
                chars.next();
                open.push('\'');
            }
            '\'' => labels.extend(label.take()),
            '\\' => match chars.next() {
                Some('n') => open.push('\n'),
                Some('r') => open.push('\r'),
                Some('0') => open.push('\0'),
                Some(other) => open.push(other),
                None => {}
            },
            other => open.push(other),
        }
    }
    labels
}

/// The primary keys, the unique indexes of whole columns, and the columns of few values.
async fn read_indexes(
    connection: &mut MySqlConnection,
    schemas: &[String],
    relations: &mut Relations,
) -> Result<(), ReadError> {
    let found: Vec<[Option<String>; 8]> = rows(
        connection,
        &format!(
            "select {} from information_schema.statistics where table_schema in ({{schemas}}) \
             order by table_schema, table_name, index_name, seq_in_index",
            texts(&[
                "table_schema",
                "table_name",
                "index_name",
                "non_unique",
                "column_name",
                "sub_part",
                "seq_in_index",
                "cardinality"
            ])
        ),
        schemas,
    )
    .await?;
    // An index of a part of a column, or of an expression, keeps no column unique.
    let mut parts = HashSet::new();
    let mut keys: Vec<(String, String, Key)> = Vec::new();
    for [schema, table, index, non_unique, column, part, place, cardinality] in found {
        let (Some(schema), Some(table), Some(index)) = (schema, table, index) else {
            continue;
        };
        if place.as_deref() == Some("1")
            && cardinality
                .and_then(|c| c.parse().ok())
                .is_some_and(|c: f32| (2.0..=FEW_VALUES).contains(&c))
            && let Some(relation) = relations.get(Some(schema.clone()), Some(table.clone()))
            && let Some(column) = relation.columns.iter_mut().find(|c| Some(&c.name) == column.as_ref())
        {
            column.few_values = true;
        }
        if non_unique.as_deref() != Some("0") {
            continue;
        }
        let Some(column) = column.filter(|_| part.is_none()) else {
            parts.insert((schema, table, index));
            continue;
        };
        match keys.last_mut() {
            Some((s, t, key)) if (&*s, &*t, &key.name) == (&schema, &table, &index) => key.columns.push(column),
            _ => keys.push((
                schema,
                table,
                Key {
                    name: index,
                    columns: vec![column],
                },
            )),
        }
    }
    for (schema, table, key) in keys {
        if parts.contains(&(schema.clone(), table.clone(), key.name.clone())) {
            continue;
        }
        let Some(relation) = relations.get(Some(schema), Some(table)) else {
            continue;
        };
        if key.columns.iter().any(|c| relation.column(c).is_none()) {
            continue;
        }
        if key.name == "PRIMARY" {
            relation.primary_key = Some(key);
        } else {
            relation.uniques.push(key);
        }
    }
    for relation in &mut relations.all {
        relation.uniques.sort_by(|a, b| a.name.cmp(&b.name));
    }
    Ok(())
}

async fn read_foreign_keys(
    connection: &mut MySqlConnection,
    schemas: &[String],
    relations: &mut Relations,
) -> Result<(), ReadError> {
    let found: Vec<[Option<String>; 9]> = rows(
        connection,
        &format!(
            "select {} from information_schema.key_column_usage k \
             join information_schema.referential_constraints r on r.constraint_schema = k.constraint_schema \
             and r.constraint_name = k.constraint_name and r.table_name = k.table_name \
             where k.table_schema in ({{schemas}}) and k.referenced_table_name is not null \
             order by k.table_schema, k.table_name, k.constraint_name, k.ordinal_position",
            texts(&[
                "k.table_schema",
                "k.table_name",
                "k.constraint_name",
                "k.column_name",
                "k.referenced_table_schema",
                "k.referenced_table_name",
                "k.referenced_column_name",
                "r.delete_rule",
                "r.update_rule"
            ])
        ),
        schemas,
    )
    .await?;
    for [
        schema,
        table,
        name,
        column,
        target_schema,
        target_table,
        target_column,
        on_delete,
        on_update,
    ] in found
    {
        let Some(relation) = relations.get(schema, table) else {
            continue;
        };
        let (name, column) = (name.unwrap_or_default(), column.unwrap_or_default());
        let target_column = target_column.unwrap_or_default();
        match relation.foreign_keys.last_mut() {
            Some(key) if key.name == name => {
                key.columns.push(column);
                key.target_columns.push(target_column);
            }
            _ => relation.foreign_keys.push(ForeignKey {
                name,
                columns: vec![column],
                target_schema: target_schema.unwrap_or_default(),
                target_table: target_table.unwrap_or_default(),
                target_columns: vec![target_column],
                on_delete: action(on_delete.as_deref()),
                on_update: action(on_update.as_deref()),
            }),
        }
    }
    for relation in &mut relations.all {
        relation.foreign_keys.sort_by(|a, b| a.name.cmp(&b.name));
    }
    Ok(())
}

fn action(rule: Option<&str>) -> Action {
    match rule {
        Some("RESTRICT") => Action::Restrict,
        Some("CASCADE") => Action::Cascade,
        Some("SET NULL") => Action::SetNull,
        Some("SET DEFAULT") => Action::SetDefault,
        _ => Action::NoAction,
    }
}

/// The checks; that of MariaDB on a column of JSON, a text there, makes it one of `json`.
async fn read_checks(
    connection: &mut MySqlConnection,
    schemas: &[String],
    relations: &mut Relations,
) -> Result<(), ReadError> {
    let version: String = sqlx::query_scalar("select cast(version() as char)")
        .fetch_one(&mut *connection)
        .await?;
    // MariaDB names a check once in a table, and MySQL once in a schema.
    let (same_table, enforced) = if version.to_ascii_lowercase().contains("mariadb") {
        ("and c.table_name = t.table_name", "")
    } else {
        ("", "and t.enforced = 'YES'")
    };
    let found: Vec<[Option<String>; 4]> = rows(
        connection,
        &format!(
            "select {} from information_schema.table_constraints t \
             join information_schema.check_constraints c on c.constraint_schema = t.constraint_schema \
             and c.constraint_name = t.constraint_name {same_table} \
             where t.table_schema in ({{schemas}}) and t.constraint_type = 'CHECK' {enforced}",
            texts(&["t.table_schema", "t.table_name", "t.constraint_name", "c.check_clause"])
        ),
        schemas,
    )
    .await?;
    for [schema, table, name, clause] in found {
        let Some(relation) = relations.get(schema, table) else {
            continue;
        };
        let (name, clause) = (name.unwrap_or_default(), clause.unwrap_or_default());
        let json = clause.strip_prefix("json_valid(`").and_then(|c| c.strip_suffix("`)"));
        if let Some(column) = json.map(|c| c.replace("``", "`"))
            && let Some(column) = relation.columns.iter_mut().find(|c| c.name == column)
            && column.data_type.name == "longtext"
        {
            column.data_type = base("json", "json".to_owned());
            continue;
        }
        let read = |c: &&Column| clause.contains(&format!("`{}`", c.name.replace('`', "``")));
        relation.checks.push(Check {
            name,
            columns: relation.columns.iter().filter(read).map(|c| c.name.clone()).collect(),
            definition: if clause.starts_with('(') {
                format!("CHECK {clause}")
            } else {
                format!("CHECK ({clause})")
            },
        });
    }
    for relation in &mut relations.all {
        relation.checks.sort_by(|a, b| a.name.cmp(&b.name));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_values_of_an_enum_are_read_from_its_type() {
        assert_eq!(
            labels(r"enum('G','it''s','a,b','c\\d','(x)','')"),
            ["G", "it's", "a,b", r"c\d", "(x)", ""]
        );
    }

    #[test]
    fn a_type_has_its_sign_and_no_width_it_is_shown_in() {
        let named = |data_type: &str, sql: &str| {
            let base = base(data_type, sql.to_owned());
            (base.name, base.sql)
        };
        let pair = |name: &str, sql: &str| (name.to_owned(), sql.to_owned());
        assert_eq!(named("int", "int(10) unsigned"), pair("int unsigned", "int unsigned"));
        assert_eq!(named("bigint", "bigint(20)"), pair("bigint", "bigint"));
        assert_eq!(named("tinyint", "tinyint(1)"), pair("bool", "tinyint(1)"));
        assert_eq!(named("tinyint", "tinyint(4)"), pair("tinyint", "tinyint"));
        assert_eq!(named("year", "year(4)"), pair("year", "year"));
        assert_eq!(named("bit", "bit(8)"), pair("bit", "bit(8)"));
        assert_eq!(named("decimal", "decimal(5,2)"), pair("decimal", "decimal(5,2)"));
    }

    #[test]
    fn servers_too_old_are_told_by_their_version() {
        for (version, enough) in [
            ("8.4.3", true),
            ("8.0.17-log", true),
            ("8.0.16", false),
            ("5.7.44-log", false),
            ("11.4.2-MariaDB-ubu2404", true),
            ("5.5.5-10.11.6-MariaDB", true),
            ("10.5.23-MariaDB", false),
        ] {
            assert_eq!(new_enough(version), enough, "{version}");
        }
    }
}
