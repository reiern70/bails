//! The drift check (#864): what changed in a database's schema since its project was written from it, as the
//! project's `schema.json` keeps it. A table changed, or gone, gets no pages when the application starts, and
//! `cargo bails admin --check` fails on any change.

use std::fmt;

use crate::model::{Column, Database, Relation, RelationKind};
use crate::plan::is_own;
use crate::reader::SchemaPool;

/// The file of the project that keeps the schema it was written from.
pub const SNAPSHOT: &str = "schema.json";

/// Why a project is not compared with a database of another server.
pub(crate) const OTHER_SERVER: &str = "the project was written from a database of another kind of server";

/// How a table or a view changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// It was not there: it has no pages yet.
    New,
    /// It is no longer there.
    Gone,
    /// What changed in it, a line each.
    Changed(Vec<String>),
}

/// A table or a view that changed since the project was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drift {
    /// Its schema.
    pub schema: String,
    /// Its name.
    pub relation: String,
    /// How it changed.
    pub change: Change,
}

impl Drift {
    /// Its name, as `schema.table`.
    pub fn table(&self) -> String {
        format!("{}.{}", self.schema, self.relation)
    }

    /// Whether its pages, written for what it was, are to be left out: it changed, or is gone.
    pub fn hides_pages(&self) -> bool {
        self.change != Change::New
    }
}

impl fmt::Display for Drift {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.table())?;
        match &self.change {
            Change::New => f.write_str("new, without pages"),
            Change::Gone => f.write_str("gone"),
            Change::Changed(what) => write!(f, "{}", what.join("; ")),
        }
    }
}

/// What changed from the schema `snapshot` to `live`: tables and views new, gone and changed, in the order of their
/// schemas and names. Comments, and the names of keys and constraints, do not count; the tables the
/// application creates for itself are its own.
pub fn drift(snapshot: &Database, live: &Database) -> Vec<Drift> {
    let mut drifts = Vec::new();
    let ours = |r: &&Relation| !is_own(r);
    for was in snapshot.relations.iter().filter(ours) {
        let change = match live.relation(&was.schema, &was.name) {
            None => Change::Gone,
            Some(is) => {
                let what = changes(snapshot, was, live, is);
                if what.is_empty() {
                    continue;
                }
                Change::Changed(what)
            }
        };
        drifts.push(Drift {
            schema: was.schema.clone(),
            relation: was.name.clone(),
            change,
        });
    }
    for is in live.relations.iter().filter(ours) {
        if snapshot.relation(&is.schema, &is.name).is_none() {
            drifts.push(Drift {
                schema: is.schema.clone(),
                relation: is.name.clone(),
                change: Change::New,
            });
        }
    }
    drifts.sort_by(|a, b| (&a.schema, &a.relation).cmp(&(&b.schema, &b.relation)));
    drifts
}

/// What changed from `was`, of `before`, to `is`, of `after`, a line each.
fn changes(before: &Database, was: &Relation, after: &Database, is: &Relation) -> Vec<String> {
    let mut what = Vec::new();
    if was.kind != is.kind {
        what.push(format!("is a {}, was a {}", kind(is.kind), kind(was.kind)));
    }
    for old in &was.columns {
        let Some(new) = is.column(&old.name) else {
            what.push(format!("column {} is gone", old.name));
            continue;
        };
        if old.data_type.sql != new.data_type.sql {
            what.push(format!(
                "column {} is {}, was {}",
                old.name, new.data_type.sql, old.data_type.sql
            ));
        } else if !same_column(old, new) {
            what.push(format!("column {} changed its null, key or computed value", old.name));
        }
        let labels = |database: &Database, column: &Column| {
            let base = column.data_type.base();
            database.enum_type(&base.schema, &base.name).map(|e| e.labels.clone())
        };
        if labels(before, old) != labels(after, new) {
            what.push(format!("the values of column {} changed", old.name));
        }
    }
    for new in &is.columns {
        if was.column(&new.name).is_none() {
            what.push(format!("column {} is new", new.name));
        }
    }
    let key = |r: &Relation| r.primary_key.as_ref().map(|k| k.columns.clone());
    if key(was) != key(is) {
        what.push("its primary key changed".to_owned());
    }
    if references(was) != references(is) {
        what.push("its foreign keys changed".to_owned());
    }
    what
}

/// The foreign keys of `r`, each its columns and the columns it refers to, in order.
fn references(r: &Relation) -> Vec<(&Vec<String>, &String, &String, &Vec<String>)> {
    let mut references: Vec<_> = r
        .foreign_keys
        .iter()
        .map(|f| (&f.columns, &f.target_schema, &f.target_table, &f.target_columns))
        .collect();
    references.sort();
    references
}

/// Whether the columns `a` and `b`, of the same type, are written and read alike.
fn same_column(a: &Column, b: &Column) -> bool {
    (a.not_null, a.generated_key, a.computed) == (b.not_null, b.generated_key, b.computed)
}

fn kind(kind: RelationKind) -> &'static str {
    match kind {
        RelationKind::Table => "table",
        RelationKind::PartitionedTable => "partitioned table",
        RelationKind::View => "view",
        RelationKind::MaterializedView => "materialized view",
        RelationKind::ForeignTable => "foreign table",
    }
}

/// What changed in the database of `pool` since the schema `snapshot`, the text of a project's `schema.json`, of the
/// schemas it has.
///
/// # Errors
///
/// When `snapshot` is not a schema, or the database cannot be read.
pub async fn check<P: SchemaPool>(pool: &P, snapshot: &str) -> Result<Vec<Drift>, String> {
    let snapshot: Database = serde_json::from_str(snapshot).map_err(|e| format!("{SNAPSHOT} is not a schema: {e}"))?;
    let live = pool.read_again(&snapshot.schemas).await.map_err(|e| e.to_string())?;
    if live.engine != snapshot.engine {
        return Err(OTHER_SERVER.to_owned());
    }
    Ok(drift(&snapshot, &live))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DataType, EnumType, ForeignKey, Key, TypeKind};
    use crate::plan::{AUDIT_LOG, SAVED_VIEWS};

    fn column(name: &str, sql: &str) -> Column {
        Column {
            name: name.to_owned(),
            data_type: DataType {
                schema: "pg_catalog".to_owned(),
                name: sql.to_owned(),
                sql: sql.to_owned(),
                kind: TypeKind::Base,
            },
            not_null: false,
            default: None,
            generated_key: false,
            computed: false,
            comment: None,
            few_values: false,
            counted: None,
        }
    }

    fn table(name: &str, columns: Vec<Column>) -> Relation {
        Relation {
            schema: "public".to_owned(),
            name: name.to_owned(),
            kind: RelationKind::Table,
            comment: None,
            columns,
            primary_key: Some(Key {
                name: format!("{name}_pkey"),
                columns: vec!["id".to_owned()],
            }),
            uniques: Vec::new(),
            foreign_keys: Vec::new(),
            checks: Vec::new(),
            large: false,
        }
    }

    fn database(relations: Vec<Relation>) -> Database {
        Database {
            engine: crate::model::Engine::Postgres,
            schemas: vec!["public".to_owned()],
            relations,
            domains: Vec::new(),
            enums: Vec::new(),
        }
    }

    fn shop() -> Database {
        let mut rating = column("rating", "mpaa_rating");
        rating.data_type.schema = "public".to_owned();
        rating.data_type.kind = TypeKind::Enum;
        let mut film = table("film", vec![column("id", "int4"), column("title", "text"), rating]);
        film.foreign_keys.push(ForeignKey {
            name: "film_language".to_owned(),
            columns: vec!["language_id".to_owned()],
            target_schema: "public".to_owned(),
            target_table: "language".to_owned(),
            target_columns: vec!["id".to_owned()],
            on_delete: crate::model::Action::NoAction,
            on_update: crate::model::Action::NoAction,
        });
        let mut shop = database(vec![film, table("language", vec![column("id", "int4")])]);
        shop.enums.push(EnumType {
            schema: "public".to_owned(),
            name: "mpaa_rating".to_owned(),
            labels: vec!["G".to_owned(), "R".to_owned()],
            comment: None,
        });
        shop
    }

    #[test]
    fn the_same_schema_has_no_drift_whatever_its_comments_and_names_of_keys() {
        let mut live = shop();
        live.relations[0].comment = Some("Films".to_owned());
        live.relations[0].columns[1].comment = Some("The title".to_owned());
        live.relations[0].primary_key.as_mut().unwrap().name = "film_key".to_owned();
        live.relations[0].foreign_keys[0].name = "to_language".to_owned();
        assert_eq!(drift(&shop(), &live), []);
    }

    #[test]
    fn tables_new_gone_and_changed_are_listed_in_order_and_only_the_new_keep_their_pages() {
        let mut live = shop();
        live.relations.retain(|r| r.name != "language");
        let film = &mut live.relations[0];
        film.columns[1].data_type.sql = "varchar(80)".to_owned();
        film.columns.push(column("length", "int2"));
        film.columns[0].not_null = true;
        film.foreign_keys.clear();
        live.enums[0].labels.push("PG".to_owned());
        live.relations.push(table("actor", vec![column("id", "int4")]));
        for own in [AUDIT_LOG, SAVED_VIEWS] {
            live.relations.push(table(own, vec![column("id", "int8")]));
        }

        let drifts = drift(&shop(), &live);
        let shown: Vec<String> = drifts.iter().map(ToString::to_string).collect();
        assert_eq!(
            shown,
            [
                "public.actor: new, without pages",
                "public.film: column id changed its null, key or computed value; column title is varchar(80), \
                 was text; the values of column rating changed; column length is new; its foreign keys changed",
                "public.language: gone",
            ]
        );
        let hidden: Vec<String> = drifts.iter().filter(|d| d.hides_pages()).map(Drift::table).collect();
        assert_eq!(hidden, ["public.film", "public.language"]);
    }
}
