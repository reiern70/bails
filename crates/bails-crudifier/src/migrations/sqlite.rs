//! The baseline of a SQLite database, whose schema holds the statements that created it.

use sqlx::sqlite::SqlitePool;

use super::{Baseline, COMMENT};
use crate::model::Engine;

/// Reads the schema of the database behind `pool`.
pub(super) async fn read(pool: &SqlitePool) -> Result<Baseline, String> {
    let failed = |e: sqlx::Error| format!("cannot read the database: {e}");
    let (version, migrated): (String, bool) = sqlx::query_as(
        "select strftime('%Y%m%d%H%M%S', 'now'), \
         exists (select 1 from sqlite_schema where name = '_sqlx_migrations')",
    )
    .fetch_one(pool)
    .await
    .map_err(failed)?;
    if migrated {
        return Err(super::MIGRATED.to_owned());
    }
    // SQLite makes its own tables, and a virtual table those it keeps its rows in; an index has no text when it is of
    // a constraint. A trigger may be of a view.
    let statements: Vec<String> = sqlx::query_scalar(
        "select sql from sqlite_schema s where sql is not null and name not like 'sqlite\\_%' escape '\\' \
         and not exists (select 1 from pragma_table_list l \
         where l.schema = 'main' and l.type = 'shadow' and l.name = s.tbl_name) \
         order by case type when 'table' then 1 when 'index' then 2 when 'view' then 3 else 4 end, rowid",
    )
    .fetch_all(pool)
    .await
    .map_err(failed)?;
    let mut sql = COMMENT.to_owned();
    for statement in statements {
        sql.push_str(&statement);
        sql.push_str(";\n");
    }
    Ok(Baseline {
        engine: Engine::Sqlite,
        version: version.parse().map_err(|_| "the database tells no time".to_owned())?,
        sql,
        notes: Vec::new(),
    })
}
