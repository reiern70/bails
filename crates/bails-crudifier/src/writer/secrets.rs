//! The columns whose values the pages do not show, for they look like secrets by their names: as [`mcp`](super::mcp)
//! guesses them, but those the project was told to show, and those that only tell something about a secret.

use super::mcp::secret;
use crate::model::{Column, Database, Relation};
use crate::names::words;
use crate::types::{RustType, map};

/// The option that shows the column `column` of `relation`, as a note names it.
pub(super) fn show(relation: &Relation, column: &str) -> String {
    format!("--show {}", path(relation, column))
}

/// The first of the columns `names`, each a `schema.table.column`, that `database` does not have.
pub(crate) fn unknown<'n>(database: &Database, names: &'n [String]) -> Option<&'n str> {
    let has = |name: &str| {
        let mut relations = database.relations.iter();
        relations.any(|r| r.columns.iter().any(|c| path(r, &c.name) == name))
    };
    names.iter().map(String::as_str).find(|name| !has(name))
}

/// Whether the pages do not show the values of the column `column` of `relation`, unless `shown` names it. One that
/// refers to a row of another table holds the value of that table's column, and is hidden as that one is.
pub(super) fn hides(database: &Database, relation: &Relation, column: &Column, shown: &[String]) -> bool {
    let guessed = |relation: &Relation, column: &Column| {
        !shown.contains(&path(relation, &column.name)) && secret(&column.name) && !only_tells(database, column)
    };
    let referred = relation.foreign_keys.iter().find_map(|key| {
        let n = key.columns.iter().position(|name| *name == column.name)?;
        let target = database.relation(&key.target_schema, &key.target_table)?;
        Some((target, target.column(key.target_columns.get(n)?)?))
    });
    match referred {
        Some((target, of)) => guessed(target, of) && !shown.contains(&path(relation, &column.name)),
        None => guessed(relation, column),
    }
}

/// Whether `column`, named as a secret, only tells something about one: whether there is one, its kind, when it was set
/// or ends, or the number of its row.
fn only_tells(database: &Database, column: &Column) -> bool {
    let Ok(mapping) = map(&column.data_type, database) else {
        return false;
    };
    match mapping.rust {
        RustType::Bool
        | RustType::Enum(..)
        | RustType::Date
        | RustType::Time
        | RustType::TimeSpan
        | RustType::Timestamp
        | RustType::TimestampTz => true,
        ref id if id.is_whole() || *id == RustType::Uuid => words(&column.name)
            .last()
            .is_some_and(|word| word.eq_ignore_ascii_case("id")),
        _ => false,
    }
}

/// The name of the column `column` of `relation`, as the notes write it.
fn path(relation: &Relation, column: &str) -> String {
    format!("{}.{}.{column}", relation.schema, relation.name)
}
