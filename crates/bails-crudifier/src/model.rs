//! A database's schema as the generator sees it, read once from its catalog and kept as the project's `schema.json`.

use serde::{Deserialize, Serialize};

fn is_false(value: &bool) -> bool {
    !value
}

/// The database server a schema is of.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    /// PostgreSQL.
    #[default]
    Postgres,
    /// MySQL or MariaDB, whose schemas are the databases of a server.
    MySql,
    /// SQLite, whose database is a file of one schema.
    Sqlite,
}

impl Engine {
    fn is_postgres(&self) -> bool {
        *self == Self::Postgres
    }
}

/// The tables, views and enums of a database's schemas, each list in the order of their names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Database {
    /// The server it is on.
    #[serde(default, skip_serializing_if = "Engine::is_postgres")]
    pub engine: Engine,
    /// The schemas read, by name.
    pub schemas: Vec<String>,
    /// The tables and views of those schemas, by schema then name; partitions are left out, their parent stands for
    /// them.
    pub relations: Vec<Relation>,
    /// The enum types of those schemas, by schema then name; in MySQL and MariaDB one of each column of an enum, named
    /// `table.column`.
    pub enums: Vec<EnumType>,
    /// The domains of the columns that have checks of their own, by schema then name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub domains: Vec<DomainType>,
}

impl Database {
    /// The table or view `name` of `schema`.
    pub fn relation(&self, schema: &str, name: &str) -> Option<&Relation> {
        self.relations.iter().find(|r| r.schema == schema && r.name == name)
    }

    /// The enum type `name` of `schema`.
    pub fn enum_type(&self, schema: &str, name: &str) -> Option<&EnumType> {
        self.enums.iter().find(|e| e.schema == schema && e.name == name)
    }

    /// Names its only schema `name`.
    #[cfg(any(feature = "mysql", feature = "sqlite"))]
    pub(crate) fn rename_schema(&mut self, name: &str) {
        let [was] = self.schemas.as_slice() else { return };
        let was = was.clone();
        let rename = |schema: &mut String| {
            if *schema == was {
                name.clone_into(schema);
            }
        };
        self.schemas.iter_mut().for_each(rename);
        self.enums.iter_mut().for_each(|e| rename(&mut e.schema));
        for relation in &mut self.relations {
            rename(&mut relation.schema);
            relation
                .foreign_keys
                .iter_mut()
                .for_each(|f| rename(&mut f.target_schema));
            let types = relation.columns.iter_mut().map(|c| &mut c.data_type);
            types
                .filter(|t| t.kind == TypeKind::Enum)
                .for_each(|t| rename(&mut t.schema));
        }
    }
}

/// A table or a view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Relation {
    /// The schema it lives in.
    pub schema: String,
    /// Its name.
    pub name: String,
    /// What it is.
    pub kind: RelationKind,
    /// Its comment (`COMMENT ON`).
    pub comment: Option<String>,
    /// Its columns, in their order.
    pub columns: Vec<Column>,
    /// Its primary key.
    pub primary_key: Option<Key>,
    /// Its unique constraints and plain unique indexes on columns, by name.
    pub uniques: Vec<Key>,
    /// The keys it points to other tables with, by name.
    pub foreign_keys: Vec<ForeignKey>,
    /// Its CHECK constraints, by name; a column's NOT NULL is the column's own.
    pub checks: Vec<Check>,
    /// Whether it holds more rows than a list of choices shows, as the database's statistics say.
    #[serde(default, skip_serializing_if = "is_false")]
    pub large: bool,
}

impl Relation {
    /// The column `name`.
    pub fn column(&self, name: &str) -> Option<&Column> {
        self.columns.iter().find(|c| c.name == name)
    }

    /// Whether its rows can only be read: a view, or a table without a primary key.
    pub fn read_only(&self) -> bool {
        !self.kind.is_table() || self.primary_key.is_none()
    }
}

/// What a relation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationKind {
    /// A table.
    Table,
    /// A table split into partitions.
    PartitionedTable,
    /// A view.
    View,
    /// A materialized view.
    MaterializedView,
    /// A foreign table.
    ForeignTable,
}

impl RelationKind {
    /// Whether rows are written to it: a table, partitioned or not.
    pub fn is_table(self) -> bool {
        matches!(self, Self::Table | Self::PartitionedTable)
    }
}

/// A column of a table or a view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Column {
    /// Its name.
    pub name: String,
    /// Its type.
    pub data_type: DataType,
    /// Whether it is NOT NULL; a view's columns never are.
    pub not_null: bool,
    /// Its default, as the database writes the expression.
    pub default: Option<String>,
    /// Whether the database numbers it on its own: an identity column, a `serial`'s default from a
    /// sequence, `AUTO_INCREMENT`, or the number of the row in SQLite.
    pub generated_key: bool,
    /// Whether it is computed by the database (`GENERATED ALWAYS AS (...)`) and so never written.
    pub computed: bool,
    /// Its comment (`COMMENT ON COLUMN`).
    pub comment: Option<String>,
    /// Whether its rows share a few values, as the database's statistics say.
    #[serde(default, skip_serializing_if = "is_false")]
    pub few_values: bool,
    /// What its numbers count, if it is a column of dates or moments of SQLite that holds them as numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counted: Option<Counted>,
}

/// What the numbers of a column of dates or moments count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Counted {
    /// Seconds since 1970.
    Seconds,
    /// Milliseconds since 1970.
    Milliseconds,
    /// Julian days.
    JulianDays,
}

impl Counted {
    /// Its name in `bails_sqlx::Counted`, and the one that is parsed from.
    pub(crate) fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Seconds => ("Seconds", "seconds"),
            Self::Milliseconds => ("Milliseconds", "milliseconds"),
            Self::JulianDays => ("JulianDays", "julian_days"),
        }
    }
}

/// A column's type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataType {
    /// The schema of the type, `pg_catalog` for the built-in ones of PostgreSQL, `mysql` for MySQL's and
    /// `sqlite` for SQLite's.
    pub schema: String,
    /// The type's own name, such as `int4`, `varchar` or an enum's name.
    pub name: String,
    /// The type as SQL writes it, with its modifiers: `character varying(45)`, `numeric(5,2)`.
    pub sql: String,
    /// What kind of type it is.
    pub kind: TypeKind,
}

/// What kind of type a column has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "of")]
pub enum TypeKind {
    /// A built-in or extension's scalar type.
    Base,
    /// An enum, listed in [`Database::enums`] when it belongs to a schema read.
    Enum,
    /// A domain over another type.
    Domain(Box<DataType>),
    /// An array of another type.
    Array(Box<DataType>),
    /// A row type.
    Composite,
    /// A range or a multirange.
    Range,
    /// Anything else.
    Other,
}

impl DataType {
    /// The type under any domains.
    pub fn base(&self) -> &DataType {
        match &self.kind {
            TypeKind::Domain(base) => base.base(),
            _ => self,
        }
    }
}

/// A primary key, or a unique constraint or index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key {
    /// The constraint's or the index's name.
    pub name: String,
    /// Its columns, in the key's order.
    pub columns: Vec<String>,
}

/// A foreign key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForeignKey {
    /// The constraint's name.
    pub name: String,
    /// The columns of this table, in the key's order.
    pub columns: Vec<String>,
    /// The schema of the table pointed to.
    pub target_schema: String,
    /// The table pointed to.
    pub target_table: String,
    /// The columns pointed to, matching [`ForeignKey::columns`] one by one.
    pub target_columns: Vec<String>,
    /// What deleting the row pointed to does.
    pub on_delete: Action,
    /// What changing the key pointed to does.
    pub on_update: Action,
}

/// What a foreign key does when the row it points to is deleted or its key changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// `NO ACTION`: refused, at the end of the statement.
    NoAction,
    /// `RESTRICT`: refused at once.
    Restrict,
    /// `CASCADE`: this row follows.
    Cascade,
    /// `SET NULL`.
    SetNull,
    /// `SET DEFAULT`.
    SetDefault,
}

/// A CHECK constraint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    /// The constraint's name.
    pub name: String,
    /// The columns it reads, in the table's order.
    pub columns: Vec<String>,
    /// Its condition as the database writes it, such as `CHECK ((rental_rate >= (0)::numeric))`.
    pub definition: String,
}

/// A domain with checks of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainType {
    /// The schema it lives in.
    pub schema: String,
    /// Its name.
    pub name: String,
    /// Its checks, by name, whose conditions name the value `VALUE`.
    pub checks: Vec<Check>,
}

/// An enum type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnumType {
    /// The schema it lives in.
    pub schema: String,
    /// Its name.
    pub name: String,
    /// Its values, in their order.
    pub labels: Vec<String>,
    /// Its comment (`COMMENT ON TYPE`).
    pub comment: Option<String>,
}
