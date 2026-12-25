//! Reads a database's schema into a [`Database`]: PostgreSQL's from `pg_catalog`, MySQL's and MariaDB's from
//! `information_schema`, SQLite's from `sqlite_schema` and its pragmas.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::future::Future;

use sqlx::{PgConnection, PgPool};

use crate::model::{
    Action, Check, Column, DataType, Database, DomainType, Engine, EnumType, ForeignKey, Key, Relation, RelationKind,
    TypeKind,
};

#[cfg(feature = "mysql")]
mod mysql;
#[cfg(feature = "sqlite")]
mod sqlite;

/// The most rows of a table that is not [large](Relation::large): as many values as a facet counts.
const LARGE: f32 = 200.0;

/// The most values of a column of [few](Column::few_values).
const FEW_VALUES: f32 = 50.0;

/// What [`read_schema`] reads.
#[derive(Debug, Clone, Default)]
pub struct ReadOptions {
    /// The schemas to read; none reads every schema of PostgreSQL but its own and those of extensions, and of MySQL
    /// and MariaDB, whose schemas are the databases of a server, the one the connection names; a file of SQLite has one,
    /// named as the file.
    pub schemas: Vec<String>,
}

/// Why a schema could not be read.
#[derive(Debug)]
pub enum ReadError {
    /// The database refused a query.
    Database(sqlx::Error),
    /// A schema asked for is not in the database.
    NoSuchSchema(String),
    /// The server, or what the connection names, is none the generator reads.
    Unusable(String),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Database(e) => write!(f, "reading the schema failed: {e}"),
            Self::NoSuchSchema(name) => write!(f, "the database has no schema {name:?}"),
            Self::Unusable(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for ReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Database(e) => Some(e),
            Self::NoSuchSchema(_) | Self::Unusable(_) => None,
        }
    }
}

impl From<sqlx::Error> for ReadError {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e)
    }
}

/// A condition true of an object `oid` of the catalog `class` that no extension created.
fn not_of_an_extension(class: &str, oid: &str) -> String {
    format!(
        "not exists (select 1 from pg_depend d where d.classid = '{class}'::regclass and d.objid = {oid} and d.deptype = 'e')"
    )
}

/// The names of the columns numbered by `numbers`, an `int2[]` of attribute numbers of `relation`, in their order.
fn column_names(numbers: &str, relation: &str, limit: Option<&str>) -> String {
    let limit = limit.map(|l| format!(" where k.o <= {l}")).unwrap_or_default();
    format!(
        "array(select a.attname::text from unnest({numbers}) with ordinality k(n, o) join pg_attribute a \
         on a.attrelid = {relation} and a.attnum = k.n{limit} order by k.o)"
    )
}

mod sealed {
    pub trait Sealed {}
}

/// A pool of connections to a database whose schema the generator reads.
pub trait SchemaPool: sealed::Sealed {
    /// Reads the schemas `options` names.
    fn read(&self, options: &ReadOptions) -> impl Future<Output = Result<Database, ReadError>> + Send;

    /// Reads the `schemas` a project was written from again: the only one of MySQL, MariaDB or SQLite is the database
    /// the connection names, which may have another name than where the project was written.
    fn read_again(&self, schemas: &[String]) -> impl Future<Output = Result<Database, ReadError>> + Send;
}

/// Reads the schemas `options` names from the database behind `pool`.
///
/// # Errors
///
/// When the database cannot be read, or has none of a schema.
pub async fn read_schema<P: SchemaPool>(pool: &P, options: &ReadOptions) -> Result<Database, ReadError> {
    pool.read(options).await
}

impl sealed::Sealed for PgPool {}

impl SchemaPool for PgPool {
    async fn read(&self, options: &ReadOptions) -> Result<Database, ReadError> {
        read_postgres(self, options).await
    }

    async fn read_again(&self, schemas: &[String]) -> Result<Database, ReadError> {
        let schemas = schemas.to_vec();
        read_postgres(self, &ReadOptions { schemas }).await
    }
}

async fn read_postgres(pool: &PgPool, options: &ReadOptions) -> Result<Database, ReadError> {
    let schemas: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "select n.nspname::text from pg_namespace n \
         where n.nspname not in ('pg_catalog', 'information_schema') and n.nspname not like 'pg\\_%' \
         and (cardinality($1::text[]) = 0 or n.nspname = any($1)) and {} order by 1",
        not_of_an_extension("pg_namespace", "n.oid")
    )))
    .bind(&options.schemas)
    .fetch_all(pool)
    .await?;
    if let Some(missing) = options.schemas.iter().find(|s| !schemas.contains(s)) {
        return Err(ReadError::NoSuchSchema(missing.clone()));
    }

    // PostgreSQL writes a type, or a default, with its schema unless it finds it by the search path: here the schemas
    // read, whatever the connection's own, so that the generator and the application it writes read the same.
    let mut connection = pool.begin().await?;
    sqlx::query(
        "select set_config('search_path', coalesce((select string_agg(quote_ident(s.name), ', ' order by s.place) \
         from unnest($1::text[]) with ordinality s(name, place)), ''), true)",
    )
    .bind(&schemas)
    .execute(&mut *connection)
    .await?;
    let types = Types::read(&mut connection).await?;
    let enums = read_enums(&mut connection, &schemas).await?;

    let rows: Vec<(i64, String, String, String, Option<String>)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "select c.oid::int8, n.nspname::text, c.relname::text, c.relkind::text, obj_description(c.oid, 'pg_class') \
         from pg_class c join pg_namespace n on n.oid = c.relnamespace \
         where c.relkind in ('r', 'p', 'v', 'm', 'f') and not c.relispartition and n.nspname = any($1) \
         and c.relname <> '_sqlx_migrations' and {} \
         order by n.nspname, c.relname",
        not_of_an_extension("pg_class", "c.oid")
    )))
    .bind(&schemas)
    .fetch_all(&mut *connection)
    .await?;
    let oids: Vec<i64> = rows.iter().map(|r| r.0).collect();
    let mut relations: Vec<(i64, Relation)> = rows
        .into_iter()
        .map(|(oid, schema, name, kind, comment)| {
            let kind = match kind.as_str() {
                "r" => RelationKind::Table,
                "p" => RelationKind::PartitionedTable,
                "v" => RelationKind::View,
                "m" => RelationKind::MaterializedView,
                _ => RelationKind::ForeignTable,
            };
            let relation = Relation {
                schema,
                name,
                kind,
                comment,
                columns: Vec::new(),
                primary_key: None,
                uniques: Vec::new(),
                foreign_keys: Vec::new(),
                checks: Vec::new(),
                large: false,
            };
            (oid, relation)
        })
        .collect();
    let index: HashMap<i64, usize> = relations.iter().enumerate().map(|(i, (oid, _))| (*oid, i)).collect();

    let large: Vec<i64> =
        sqlx::query_scalar("select oid::int8 from pg_class where oid = any($1::int8[]::oid[]) and reltuples > $2")
            .bind(&oids)
            .bind(LARGE)
            .fetch_all(&mut *connection)
            .await?;
    for oid in large {
        if let Some(&i) = index.get(&oid) {
            relations[i].1.large = true;
        }
    }

    type ColumnRow = (
        i64,
        String,
        i64,
        String,
        bool,
        Option<String>,
        String,
        String,
        Option<String>,
    );
    let columns: Vec<ColumnRow> = sqlx::query_as(
        "select a.attrelid::int8, a.attname::text, a.atttypid::int8, format_type(a.atttypid, a.atttypmod), \
         a.attnotnull, pg_get_expr(ad.adbin, ad.adrelid), a.attidentity::text, a.attgenerated::text, \
         col_description(a.attrelid, a.attnum) \
         from pg_attribute a left join pg_attrdef ad on ad.adrelid = a.attrelid and ad.adnum = a.attnum \
         where a.attrelid = any($1::int8[]::oid[]) and a.attnum > 0 and not a.attisdropped \
         order by a.attrelid, a.attnum",
    )
    .bind(&oids)
    .fetch_all(&mut *connection)
    .await?;
    for (oid, name, type_oid, sql, not_null, default, identity, generated, comment) in columns {
        let Some(&i) = index.get(&oid) else { continue };
        let generated_key = !identity.is_empty() || default.as_deref().is_some_and(|d| d.starts_with("nextval("));
        relations[i].1.columns.push(Column {
            name,
            data_type: types.data_type(type_oid, sql),
            not_null,
            default,
            generated_key,
            computed: !generated.is_empty(),
            comment,
            few_values: false,
            counted: None,
        });
    }
    let few: Vec<(String, String, String)> = sqlx::query_as(
        "select distinct schemaname::text, tablename::text, attname::text from pg_stats \
         where schemaname = any($1) and n_distinct between 2 and $2",
    )
    .bind(&schemas)
    .bind(FEW_VALUES)
    .fetch_all(&mut *connection)
    .await?;
    let few: HashSet<(String, String, String)> = few.into_iter().collect();
    for (_, relation) in &mut relations {
        for column in &mut relation.columns {
            column.few_values = few.contains(&(relation.schema.clone(), relation.name.clone(), column.name.clone()));
        }
    }

    type ConstraintRow = (
        i64,
        String,
        String,
        Vec<String>,
        Option<String>,
        Option<String>,
        Vec<String>,
        String,
        String,
        String,
    );
    let constraints: Vec<ConstraintRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "select con.conrelid::int8, con.conname::text, con.contype::text, {}, fn.nspname::text, fc.relname::text, \
         {}, con.confdeltype::text, con.confupdtype::text, pg_get_constraintdef(con.oid) \
         from pg_constraint con left join pg_class fc on fc.oid = con.confrelid \
         left join pg_namespace fn on fn.oid = fc.relnamespace \
         where con.contype in ('p', 'f', 'c') and con.conparentid = 0 and con.conrelid = any($1::int8[]::oid[]) \
         order by con.conrelid, con.conname",
        column_names("con.conkey", "con.conrelid", None),
        column_names("con.confkey", "con.confrelid", None),
    )))
    .bind(&oids)
    .fetch_all(&mut *connection)
    .await?;
    for (oid, name, kind, columns, target_schema, target_table, target_columns, on_delete, on_update, definition) in
        constraints
    {
        let Some(&i) = index.get(&oid) else { continue };
        let relation = &mut relations[i].1;
        match kind.as_str() {
            "p" => relation.primary_key = Some(Key { name, columns }),
            "f" => relation.foreign_keys.push(ForeignKey {
                name,
                columns,
                target_schema: target_schema.unwrap_or_default(),
                target_table: target_table.unwrap_or_default(),
                target_columns,
                on_delete: action(&on_delete),
                on_update: action(&on_update),
            }),
            _ => {
                let mut columns = columns;
                columns.sort_by_key(|c| relation.columns.iter().position(|d| &d.name == c));
                relation.checks.push(Check {
                    name,
                    columns,
                    definition,
                })
            }
        }
    }

    let uniques: Vec<(i64, String, Vec<String>)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "select i.indrelid::int8, ic.relname::text, {} from pg_index i join pg_class ic on ic.oid = i.indexrelid \
         where i.indisunique and not i.indisprimary and i.indexprs is null and i.indpred is null \
         and i.indrelid = any($1::int8[]::oid[]) order by i.indrelid, ic.relname",
        column_names("i.indkey::int2[]", "i.indrelid", Some("i.indnkeyatts")),
    )))
    .bind(&oids)
    .fetch_all(&mut *connection)
    .await?;
    for (oid, name, columns) in uniques {
        if let Some(&i) = index.get(&oid) {
            relations[i].1.uniques.push(Key { name, columns });
        }
    }

    let relations: Vec<Relation> = relations.into_iter().map(|(_, r)| r).collect();
    let domains = read_domains(&mut connection, &relations).await?;
    Ok(Database {
        engine: Engine::Postgres,
        schemas,
        relations,
        enums,
        domains,
    })
}

fn action(code: &str) -> Action {
    match code {
        "r" => Action::Restrict,
        "c" => Action::Cascade,
        "n" => Action::SetNull,
        "d" => Action::SetDefault,
        _ => Action::NoAction,
    }
}

async fn read_enums(connection: &mut PgConnection, schemas: &[String]) -> Result<Vec<EnumType>, ReadError> {
    let rows: Vec<(String, String, Vec<String>, Option<String>)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "select n.nspname::text, t.typname::text, \
         array(select e.enumlabel::text from pg_enum e where e.enumtypid = t.oid order by e.enumsortorder), \
         obj_description(t.oid, 'pg_type') \
         from pg_type t join pg_namespace n on n.oid = t.typnamespace \
         where t.typtype = 'e' and n.nspname = any($1) and {} order by n.nspname, t.typname",
        not_of_an_extension("pg_type", "t.oid")
    )))
    .bind(schemas)
    .fetch_all(&mut *connection)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(schema, name, labels, comment)| EnumType {
            schema,
            name,
            labels,
            comment,
        })
        .collect())
}

/// The domains with checks that the columns of `relations` are of.
async fn read_domains(connection: &mut PgConnection, relations: &[Relation]) -> Result<Vec<DomainType>, ReadError> {
    let mut used = HashSet::new();
    for column in relations.iter().flat_map(|r| &r.columns) {
        let mut data_type = &column.data_type;
        while let TypeKind::Domain(base) = &data_type.kind {
            used.insert((data_type.schema.as_str(), data_type.name.as_str()));
            data_type = base;
        }
    }
    let rows: Vec<(String, String, String, String)> = sqlx::query_as(
        "select n.nspname::text, t.typname::text, con.conname::text, pg_get_constraintdef(con.oid) \
         from pg_constraint con join pg_type t on t.oid = con.contypid join pg_namespace n on n.oid = t.typnamespace \
         where con.contype = 'c' order by 1, 2, 3",
    )
    .fetch_all(&mut *connection)
    .await?;
    let mut domains: Vec<DomainType> = Vec::new();
    for (schema, name, check, definition) in rows {
        if !used.contains(&(schema.as_str(), name.as_str())) {
            continue;
        }
        let check = Check {
            name: check,
            columns: Vec::new(),
            definition,
        };
        match domains.last_mut() {
            Some(domain) if domain.schema == schema && domain.name == name => domain.checks.push(check),
            _ => domains.push(DomainType {
                schema,
                name,
                checks: vec![check],
            }),
        }
    }
    Ok(domains)
}

/// A row of `pg_type`.
struct TypeRow {
    schema: String,
    name: String,
    kind: String,
    category: String,
    element: i64,
    base: i64,
    sql: String,
    base_sql: Option<String>,
}

/// The database's types by their oid.
struct Types(HashMap<i64, TypeRow>);

impl Types {
    async fn read(connection: &mut PgConnection) -> Result<Self, ReadError> {
        type Row = (i64, String, String, String, String, i64, i64, String, Option<String>);
        let rows: Vec<Row> = sqlx::query_as(
            "select t.oid::int8, n.nspname::text, t.typname::text, t.typtype::text, t.typcategory::text, \
             t.typelem::int8, t.typbasetype::int8, format_type(t.oid, null), \
             case when t.typtype = 'd' then format_type(t.typbasetype, t.typtypmod) end \
             from pg_type t join pg_namespace n on n.oid = t.typnamespace",
        )
        .fetch_all(&mut *connection)
        .await?;
        Ok(Self(
            rows.into_iter()
                .map(|(oid, schema, name, kind, category, element, base, sql, base_sql)| {
                    (
                        oid,
                        TypeRow {
                            schema,
                            name,
                            kind,
                            category,
                            element,
                            base,
                            sql,
                            base_sql,
                        },
                    )
                })
                .collect(),
        ))
    }

    /// The type `oid`, written `sql` where it is used.
    fn data_type(&self, oid: i64, sql: String) -> DataType {
        let Some(row) = self.0.get(&oid) else {
            return DataType {
                schema: String::new(),
                name: sql.clone(),
                sql,
                kind: TypeKind::Other,
            };
        };
        let kind = match row.kind.as_str() {
            "e" => TypeKind::Enum,
            "d" => TypeKind::Domain(Box::new(
                self.data_type(row.base, row.base_sql.clone().unwrap_or_else(|| self.sql(row.base))),
            )),
            "c" => TypeKind::Composite,
            "r" | "m" => TypeKind::Range,
            "b" if row.category == "A" && row.element != 0 => {
                TypeKind::Array(Box::new(self.data_type(row.element, self.sql(row.element))))
            }
            "b" => TypeKind::Base,
            _ => TypeKind::Other,
        };
        DataType {
            schema: row.schema.clone(),
            name: row.name.clone(),
            sql,
            kind,
        }
    }

    fn sql(&self, oid: i64) -> String {
        self.0.get(&oid).map(|r| r.sql.clone()).unwrap_or_default()
    }
}
