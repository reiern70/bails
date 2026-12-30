//! Records in a table of SQLite (#155), in memory: the suite of `suite/records.rs`.

#![cfg(feature = "sqlite")]

#[path = "suite/records.rs"]
mod suite;

#[path = "suite/keys.rs"]
mod keys;

#[path = "suite/audit.rs"]
mod audit;

#[path = "suite/letters.rs"]
mod letters;

#[path = "suite/list.rs"]
mod list;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bails::data::filter::Filters;
use bails::data::group::Period;
use bails::data::{Constraint, DataProvider, Refusal};
use bails::{Answer, App, Mode, Resource, ResourceContext, Text};
use bails_sqlx::records::{
    AuditEntry, CompositeKey, Condition, Filtered, Join, NotAKey, PLACE, SqlCrud, SqlList, Table, TableRecord, Values,
    audit_log_table,
};
use bails_sqlx::sqlx::sqlite::{
    SqliteConnectOptions, SqliteConnection, SqliteJournalMode, SqlitePoolOptions, SqliteRow,
};
use bails_sqlx::sqlx::{self, Connection, FromRow, Row};
use bails_sqlx::{Counted, SqlResultExt, Sqlite};
use http::StatusCode;
use serde_json::json;
use suite::{Note, Ops, insert_note, owner};

impl FromRow<'_, SqliteRow> for Note {
    fn from_row(row: &SqliteRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            text: row.try_get("text")?,
            rank: row.try_get("rank")?,
        })
    }
}

/// The rank a note keeps, never written.
const KEPT: i64 = i64::MIN;

impl TableRecord<sqlx::Sqlite> for Note {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Sqlite>) {
        values.add(self.text.as_str()).add_unless(self.rank == KEPT, self.rank);
    }
}

#[tokio::test]
async fn the_records_in_a_table_of_sqlite_pass_the_suite() {
    // One connection, so the database in memory stays as long as the pool.
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect("sqlite::memory:")
        .await
        .expect("SQLite opens");
    sqlx::query(
        "CREATE TABLE note (id INTEGER PRIMARY KEY, version BIGINT NOT NULL, owner BIGINT NOT NULL, \
         text TEXT NOT NULL, rank BIGINT NOT NULL)",
    )
    .execute(&pool)
    .await
    .expect("the table is created");

    let table = Table::new("note")
        .columns(["text", "rank"])
        .searched(["text"])
        .sort("rank", "rank")
        .filter("name", "text", Filtered::Text)
        .filter("kind", "text", Filtered::Values)
        .filter("rank", "rank", Filtered::Number)
        .filter("ranks", "rank", Filtered::Values)
        .filter("same", "id", Filtered::Reference);
    let scoped: SqlCrud<Sqlite, Note> = SqlCrud::new(pool.clone(), table.clone()).scope("owner", owner);
    let everyone: SqlCrud<Sqlite, Note> = SqlCrud::new(pool.clone(), table);
    let pool_events = pool;
    suite::check(Arc::new(scoped) as Arc<dyn Ops>, Arc::new(everyone)).await;

    sqlx::query(
        "CREATE TABLE event (id INTEGER PRIMARY KEY, version BIGINT NOT NULL, owner BIGINT NOT NULL, text TEXT NOT NULL, rank BIGINT NOT NULL, day DATETIME NOT NULL, done BOOLEAN NOT NULL)",
    )
    .execute(&pool_events)
    .await
    .expect("the table is created");
    for (day, done, rank) in [
        ("2024-02-28", true, 1),
        ("2024-02-29 23:59:59", false, 2),
        ("2024-03-01", true, 3),
        ("2025-01-01", false, 4),
    ] {
        sqlx::query("INSERT INTO event (version, owner, text, rank, day, done) VALUES (1, 1, 'e', ?, ?, ?)")
            .bind(rank)
            .bind(day)
            .bind(done)
            .execute(&pool_events)
            .await
            .expect("an event is inserted");
    }
    let events = Table::new("event")
        .filter("day", "day", Filtered::Date)
        .filter("year", "day", Filtered::Period(Period::Year))
        .filter("month", "day", Filtered::Period(Period::Month))
        .filter("done", "done", Filtered::YesNo)
        .filter("rank", "rank", Filtered::Number)
        .filter("text", "text", Filtered::Text);
    let records: SqlCrud<Sqlite, Note> = SqlCrud::new(pool_events.clone(), events.clone()).scope("owner", owner);
    suite::check_kinds(Arc::new(records), true).await;

    // The same days as numbers, and one still a text (#1568).
    for (counted, number) in [
        (Counted::Seconds, "unixepoch(day)"),
        (Counted::Milliseconds, "unixepoch(day) * 1000"),
        (Counted::JulianDays, "julianday(day)"),
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TABLE days AS SELECT id, day FROM event; UPDATE event SET day = {number} WHERE rank <> 4"
        )))
        .execute(&pool_events)
        .await
        .expect("the days are numbers");
        let records: SqlCrud<Sqlite, Note> =
            SqlCrud::new(pool_events.clone(), events.clone().counted("day", counted)).scope("owner", owner);
        suite::check_kinds(Arc::new(records), true).await;
        sqlx::raw_sql("UPDATE event SET day = (SELECT day FROM days WHERE days.id = event.id); DROP TABLE days")
            .execute(&pool_events)
            .await
            .expect("the days are texts");
    }
}

#[tokio::test]
async fn the_records_in_a_table_of_sqlite_without_a_version_compare_their_values() {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect("sqlite::memory:")
        .await
        .expect("SQLite opens");
    sqlx::query(
        "CREATE TABLE note (id INTEGER PRIMARY KEY, owner BIGINT NOT NULL, text TEXT NOT NULL, rank BIGINT NOT NULL)",
    )
    .execute(&pool)
    .await
    .expect("the table is created");
    let table = Table::new("note").without_version().columns(["text", "rank"]);
    let scoped: SqlCrud<Sqlite, Note> = SqlCrud::new(pool, table).scope("owner", owner);
    suite::check_without_version(Arc::new(scoped)).await;
}

/// The records of a table that marks its deleted rows pass the suites, and no row leaves the table (#1826).
#[tokio::test]
async fn the_records_of_sqlite_mark_the_deleted_rows() {
    let note = |version: &str, owner: &str| {
        format!(
            "CREATE TABLE note (id INTEGER PRIMARY KEY, {version}{owner}text TEXT NOT NULL, rank BIGINT NOT NULL, \
             deleted BOOLEAN NOT NULL)"
        )
    };
    let marked = async |pool: &sqlx::SqlitePool| -> Vec<i64> {
        sqlx::query_scalar("SELECT id FROM note WHERE deleted ORDER BY id")
            .fetch_all(pool)
            .await
            .unwrap()
    };
    let (version, owned) = ("version BIGINT NOT NULL, ", "owner BIGINT NOT NULL, ");
    let table = Table::new("note").columns(["text", "rank"]).marks_deleted("deleted");

    let pool = memory(&note(version, owned)).await;
    let filtered = (table.clone().searched(["text"]).sort("rank", "rank"))
        .filter("name", "text", Filtered::Text)
        .filter("kind", "text", Filtered::Values)
        .filter("rank", "rank", Filtered::Number)
        .filter("ranks", "rank", Filtered::Values)
        .filter("same", "id", Filtered::Reference);
    let scoped: SqlCrud<Sqlite, Note> = SqlCrud::new(pool.clone(), filtered.clone()).scope("owner", owner);
    let everyone: SqlCrud<Sqlite, Note> = SqlCrud::new(pool.clone(), filtered);
    suite::check(Arc::new(scoped), Arc::new(everyone)).await;
    assert_eq!(marked(&pool).await, [2, 5]);
    let version_of_marked: i64 = sqlx::query_scalar("SELECT version FROM note WHERE id = 5")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(version_of_marked, 2, "a delete is a change of the row");

    let pool = memory(&note("", owned)).await;
    let compared: SqlCrud<Sqlite, Note> =
        SqlCrud::new(pool.clone(), table.clone().without_version()).scope("owner", owner);
    suite::check_without_version(Arc::new(compared)).await;
    assert_eq!(marked(&pool).await, [1]);

    let pool = memory(&note(version, "")).await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(audit_log_table::<Sqlite>("audit")))
        .execute(&pool)
        .await
        .expect("the log is created");
    let notes: SqlCrud<Sqlite, Note> = SqlCrud::new(pool.clone(), table.clone()).audited("audit", audit::who);
    let lost: SqlCrud<Sqlite, Note> = SqlCrud::new(pool.clone(), table).audited("nowhere", audit::who);
    let log: SqlCrud<Sqlite, AuditEntry> = SqlCrud::new(pool.clone(), AuditEntry::table("audit"));
    audit::check(Arc::new(notes), Arc::new(log), Arc::new(lost)).await;
    assert_eq!(marked(&pool).await, [1]);
}

#[tokio::test]
#[should_panic(expected = "write the column that marks its deleted rows")]
async fn the_records_never_write_the_mark_of_the_deleted_rows() {
    let table = Table::new("note").marks_deleted("deleted").columns(["text", "deleted"]);
    let _: SqlCrud<Sqlite, Note> = SqlCrud::new(memory("SELECT 1").await, table);
}

/// A value a record keeps is left by an update, and is the default of an insert (#1532).
#[tokio::test]
async fn a_value_kept_is_not_written() {
    let pool = memory(
        "CREATE TABLE note (id INTEGER PRIMARY KEY, version BIGINT NOT NULL, text TEXT NOT NULL, \
         rank BIGINT NOT NULL DEFAULT 5)",
    )
    .await;
    let table = Table::new("note").columns(["text", "rank"]);
    let versioned: SqlCrud<Sqlite, Note> = SqlCrud::new(pool.clone(), table.clone());
    let compared: SqlCrud<Sqlite, Note> = SqlCrud::new(pool.clone(), table.without_version());
    for records in [versioned, compared.scope("version", |_| Ok(1_i64))] {
        let records: Arc<dyn Ops> = Arc::new(records);
        let mut ana = suite::tester(&records, Some(1));
        let key = suite::run(&mut ana, suite::insert("pear", KEPT)).await;
        let key = key.as_i64().expect("an insert gives the key");
        for (rank, text, written) in [(7, "plum", 7), (KEPT, "apple", 7)] {
            let found = suite::run(&mut ana, suite::keyed("find", key, 0)).await;
            let update = suite::Op {
                text: text.to_owned(),
                rank,
                ..suite::keyed("update", key, found["version"].as_u64().expect("a version"))
            };
            assert_eq!(suite::run(&mut ana, update).await, json!("Updated"));
            let note: (i64, String) = sqlx::query_as("SELECT rank, text FROM note WHERE id = ?")
                .bind(key)
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(note, (written, text.to_owned()));
        }
    }
}

/// SQLite does not tell which foreign key a record breaks.
#[tokio::test]
async fn sqlite_refuses_a_reference_to_no_row() {
    let pool = memory("CREATE TABLE place (id INTEGER PRIMARY KEY)").await;
    for statement in [
        "INSERT INTO place (id) VALUES (1)",
        "CREATE TABLE note (id INTEGER PRIMARY KEY, version BIGINT NOT NULL, text TEXT NOT NULL, \
         rank BIGINT NOT NULL REFERENCES place (id))",
    ] {
        sqlx::raw_sql(statement).execute(&pool).await.expect(statement);
    }
    let table = Table::new("note").columns(["text", "rank"]);
    let notes: SqlCrud<Sqlite, Note> = SqlCrud::new(pool, table);
    suite::check_reference(Arc::new(notes), "Refused Reference").await;
}

/// The foreign key is checked at the commit.
#[tokio::test]
async fn sqlite_refuses_values_and_the_records_say_so() {
    let pool = memory(
        "CREATE TABLE note (id INTEGER PRIMARY KEY, version BIGINT NOT NULL, text TEXT NOT NULL UNIQUE, \
         rank BIGINT NOT NULL CHECK (rank >= 0))",
    )
    .await;
    for statement in [
        "CREATE TABLE remark (note BIGINT NOT NULL REFERENCES note (id) DEFERRABLE INITIALLY DEFERRED)",
        "CREATE TRIGGER refuse BEFORE INSERT ON note WHEN new.text = 'refused' \
         BEGIN SELECT RAISE(ABORT, 'refused'); END",
    ] {
        sqlx::raw_sql(statement).execute(&pool).await.expect(statement);
    }
    let table = Table::new("note")
        .columns(["text", "rank"])
        .constraint(Constraint::Check, "rank >= 0", ["rank"]);
    let notes: SqlCrud<Sqlite, Note> = SqlCrud::new(pool.clone(), table);
    suite::check_refused(Arc::new(notes), async |note| {
        sqlx::query("INSERT INTO remark (note) VALUES (?)")
            .bind(note)
            .execute(&pool)
            .await
            .expect("a remark is inserted");
    })
    .await;
}

/// The notes of a table kept to their owner and their team (#893), and to the rank they write (#931): a scope of a
/// column the records write keeps the records and refuses the writes of another value.
#[tokio::test]
async fn the_records_of_sqlite_are_kept_to_every_scope() {
    let pool = memory(
        "CREATE TABLE note (id INTEGER PRIMARY KEY, version BIGINT NOT NULL, owner BIGINT NOT NULL, \
         team BIGINT NOT NULL, text TEXT NOT NULL, rank BIGINT NOT NULL)",
    )
    .await;
    for (owner, team, rank) in [(1, 8, 3), (2, 7, 3), (1, 7, 4)] {
        sqlx::query("INSERT INTO note (version, owner, team, text, rank) VALUES (1, ?, ?, 'other', ?)")
            .bind(owner)
            .bind(team)
            .bind(rank)
            .execute(&pool)
            .await
            .expect("a note is inserted");
    }
    let table = Table::new("note").columns(["text", "rank"]);
    let scoped: Arc<dyn Ops> = Arc::new(
        SqlCrud::<Sqlite, Note>::new(pool.clone(), table)
            .scope("owner", owner)
            .scope("team", |_| Ok(7_i64))
            .scope("rank", |_| Ok(3_i64)),
    );
    let mut ana = suite::tester(&scoped, Some(1));
    assert_eq!(suite::run(&mut ana, suite::op("rows")).await, json!([]));

    let key = suite::run(&mut ana, suite::insert("pear", 3)).await;
    let key = key.as_i64().expect("an insert gives the key");
    let written: (i64, i64, i64) = sqlx::query_as("SELECT owner, team, rank FROM note WHERE id = ?")
        .bind(key)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(written, (1, 7, 3));
    assert_eq!(suite::run(&mut ana, suite::op("rows")).await, json!([key]));

    let refused = ana.fetch::<suite::Run>(suite::insert("plum", 4)).await;
    assert_eq!(refused.status(), StatusCode::FORBIDDEN, "{}", refused.text());
    let moved = suite::Op {
        text: "pear".to_owned(),
        rank: 4,
        ..suite::keyed("update", key, 1)
    };
    let refused = ana.fetch::<suite::Run>(moved).await;
    assert_eq!(refused.status(), StatusCode::FORBIDDEN, "{}", refused.text());
    let notes: Vec<(String, i64, i64)> =
        sqlx::query_as("SELECT text, rank, version FROM note WHERE owner = 1 AND team = 7")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(notes, [("other".to_owned(), 4, 1), ("pear".to_owned(), 3, 1)]);

    let kept = suite::Op {
        text: "apple".to_owned(),
        rank: 3,
        ..suite::keyed("update", key, 1)
    };
    assert_eq!(suite::run(&mut ana, kept).await, json!("Updated"));
    let mut bob = suite::tester(&scoped, Some(2));
    assert_eq!(suite::run(&mut bob, suite::keyed("find", key, 0)).await, json!(null));
}

/// The notes of the teams a user is in, all of them for the user 9, and an error for the user 8, whose condition
/// has a parameter without a value (#1827).
#[tokio::test]
async fn the_records_of_sqlite_are_kept_to_a_condition_or_to_none() {
    let pool = memory(
        "CREATE TABLE note (id INTEGER PRIMARY KEY, version BIGINT NOT NULL, text TEXT NOT NULL, rank BIGINT NOT NULL)",
    )
    .await;
    for statement in [
        "CREATE TABLE member (user BIGINT NOT NULL, rank BIGINT NOT NULL)",
        "INSERT INTO member (user, rank) VALUES (1, 3), (1, 4), (2, 4), (2, 5)",
        "INSERT INTO note (version, text, rank) VALUES (1, 'pear', 3), (1, 'plum', 4), (1, 'fig', 5)",
    ] {
        sqlx::raw_sql(statement).execute(&pool).await.expect(statement);
    }
    let table = Table::new("note").columns(["text", "rank"]).searched(["text"]);
    let notes = SqlCrud::<Sqlite, Note>::new(pool.clone(), table).scope_where(|cx| {
        Ok(match owner(cx)? {
            9 => None,
            8 => Some(Condition::new("rank = ?")),
            user => Some(
                Condition::new("rank < ? AND rank IN (SELECT member.rank FROM member WHERE user = ?)")
                    .bind(5_i64)
                    .bind(user),
            ),
        })
    });
    let notes: Arc<dyn Ops> = Arc::new(notes);
    let [mut ana, mut bob, mut admin] = [1, 2, 9].map(|user| suite::tester(&notes, Some(user)));
    let rows = || suite::op("rows");
    assert_eq!(suite::run(&mut ana, rows()).await, json!([1, 2]));
    assert_eq!(suite::run(&mut bob, rows()).await, json!([2]));
    assert_eq!(suite::run(&mut admin, rows()).await, json!([1, 2, 3]));
    let search = suite::Op {
        text: "p".to_owned(),
        ..suite::op("count")
    };
    assert_eq!(
        suite::run(&mut bob, search).await,
        json!(1),
        "the values in their order"
    );

    let update = |rank| suite::Op {
        text: "peach".to_owned(),
        rank,
        ..suite::keyed("update", 1, 1)
    };
    assert_eq!(suite::run(&mut bob, update(4)).await, json!("Stale"));
    assert_eq!(suite::run(&mut bob, suite::keyed("delete", 1, 1)).await, json!("Gone"));
    for op in [update(5), suite::insert("lime", 6)] {
        let refused = ana.fetch::<suite::Run>(op).await;
        assert_eq!(refused.status(), StatusCode::FORBIDDEN, "{}", refused.text());
    }
    assert_eq!(suite::run(&mut admin, suite::op("count")).await, json!(3));
    assert_eq!(suite::run(&mut ana, update(4)).await, json!("Updated"));
    assert_eq!(suite::run(&mut admin, suite::insert("lime", 6)).await, json!(4));
    assert_eq!(
        suite::run(&mut admin, suite::keyed("delete", 4, 1)).await,
        json!("Done")
    );

    for (user, status) in [
        (Some(8), StatusCode::INTERNAL_SERVER_ERROR),
        (None, StatusCode::FORBIDDEN),
    ] {
        let fetched = suite::tester(&notes, user).fetch::<suite::Run>(rows()).await;
        assert_eq!(fetched.status(), status, "{}", fetched.text());
    }
}

#[tokio::test]
async fn the_list_of_sqlite_leaves_out_the_columns_its_table_says() {
    let pool = memory(&letters::letter("INTEGER PRIMARY KEY", "BLOB", '"')).await;
    let records: SqlCrud<Sqlite, letters::Letter> = SqlCrud::new(pool.clone(), letters::table());
    let placed: SqlList<Sqlite, letters::Letter> = SqlList::new(pool.clone(), letters::table()).placed_by(["id"]);
    let placed = Arc::new(letters::Listed(placed));
    letters::check(Arc::new(letters::Letters(records)), placed, async || {
        sqlx::query("UPDATE letter SET seal = X'010203' WHERE id = 1")
            .execute(&pool)
            .await
            .expect("a seal is written");
    })
    .await;

    let wrong = letters::table().unlisted(["text"]);
    let wrong: Arc<dyn Ops> = Arc::new(letters::Letters(SqlCrud::<Sqlite, letters::Letter>::new(pool, wrong)));
    let refused = suite::tester(&wrong, None).fetch::<suite::Run>(suite::op("rows")).await;
    assert_eq!(
        refused.status(),
        StatusCode::INTERNAL_SERVER_ERROR,
        "the table has no column `text`"
    );
}

#[tokio::test]
async fn the_records_of_sqlite_are_written_with_the_rows_of_another_table() {
    let pool = memory(&letters::letter("INTEGER PRIMARY KEY", "BLOB", '"')).await;
    sqlx::query(letters::LETTER_TO)
        .execute(&pool)
        .await
        .expect("the names have a table");
    let letters: SqlCrud<Sqlite, letters::Letter> = SqlCrud::new(pool.clone(), letters::table());
    let letters = letters::with_recipients!(
        letters,
        "INSERT INTO letter_to (letter, name) VALUES (?, ?)",
        "DELETE FROM letter_to WHERE letter = ?"
    );
    letters::check_recipients(Arc::new(letters::Letters(letters)), async || {
        sqlx::query_as(letters::RECIPIENTS)
            .fetch_all(&pool)
            .await
            .expect("the names are read")
    })
    .await;
}

/// A file deleted when the test ends, with SQLite's journal.
struct Deleted(PathBuf);

impl Drop for Deleted {
    fn drop(&mut self) {
        for suffix in ["", "-journal", "-wal", "-shm"] {
            let mut path = self.0.clone().into_os_string();
            path.push(suffix);
            let _ = std::fs::remove_file(path);
        }
    }
}

/// An insert whose commit fails is an error, never the key of a row rolled back (#362). In the rollback journal's
/// mode a commit waits for the readers to let go, and SQLite rolls the insert back when one keeps reading past the
/// busy timeout: the records read each statement to its end, so they see that, where they gave the key the statement
/// gave before its end.
#[tokio::test]
async fn an_insert_whose_commit_fails_is_an_error() {
    let file = Deleted(std::env::temp_dir().join(format!(
        "bails-sqlx-records-{}.db",
        bails::state::SessionId::generate().as_str()
    )));
    let options = SqliteConnectOptions::new()
        .filename(&file.0)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Delete)
        .busy_timeout(Duration::from_millis(20));
    let pool = SqlitePoolOptions::new()
        .max_connections(2)
        .connect_with(options.clone())
        .await
        .expect("SQLite opens");
    sqlx::query(
        "CREATE TABLE note (id INTEGER PRIMARY KEY, version BIGINT NOT NULL, owner BIGINT NOT NULL, \
         text TEXT NOT NULL, rank BIGINT NOT NULL)",
    )
    .execute(&pool)
    .await
    .expect("the table is created");
    let table = Table::new("note").columns(["text", "rank"]);
    let records: Arc<dyn Ops> = Arc::new(SqlCrud::<Sqlite, Note>::new(pool.clone(), table).scope("owner", owner));
    let notes = || async {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM note")
            .fetch_one(&pool)
            .await
            .unwrap()
    };

    let mut reader = SqliteConnection::connect_with(&options).await.expect("SQLite opens");
    sqlx::query("BEGIN").execute(&mut reader).await.unwrap();
    let _: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM note")
        .fetch_one(&mut reader)
        .await
        .unwrap();
    let (status, text) = insert_note(&records, 1, "pear", 3).await;
    let rows = notes().await;
    sqlx::query("COMMIT").execute(&mut reader).await.unwrap();

    assert_eq!(
        (status, rows),
        (StatusCode::INTERNAL_SERVER_ERROR, 0),
        "an insert whose commit failed answered {status} with {rows} rows: {text}"
    );
    let (status, text) = insert_note(&records, 1, "pear", 3).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(notes().await, 1);
}

/// The suite on a table and columns whose names need quotes, in a schema (#910).
#[tokio::test]
async fn the_records_in_a_table_of_sqlite_with_quoted_names_pass_the_suite() {
    let pool = memory(
        "CREATE TABLE \"Note Book\" (\"id\" INTEGER PRIMARY KEY, \"Order\" BIGINT NOT NULL, \"user\" BIGINT NOT NULL, \
         \"text\" TEXT NOT NULL, \"rank\" BIGINT NOT NULL)",
    )
    .await;
    let table = Table::new(r#"main."Note Book""#)
        .key(r#""id""#)
        .version(r#""Order""#)
        .columns([r#""text""#, "rank"])
        .searched([r#""text""#])
        .sort("rank", r#""rank""#)
        .filter("name", r#""text""#, Filtered::Text)
        .filter("kind", r#""text""#, Filtered::Values)
        .filter("rank", "rank", Filtered::Number)
        .filter("ranks", "rank", Filtered::Values)
        .filter("same", r#""id""#, Filtered::Reference);
    let scoped: SqlCrud<Sqlite, Note> = SqlCrud::new(pool.clone(), table.clone()).scope(r#""user""#, owner);
    let everyone: SqlCrud<Sqlite, Note> = SqlCrud::new(pool, table);
    suite::check(Arc::new(scoped) as Arc<dyn Ops>, Arc::new(everyone)).await;
}

#[test]
#[should_panic(expected = "a quoted name")]
fn a_quoted_name_is_closed() {
    let _ = Table::new("note").columns([r#""text; DROP TABLE note"#]);
}

#[test]
#[should_panic(expected = "a quoted name")]
fn a_column_has_no_schema() {
    let _ = Table::new("note").columns(["note.text"]);
}

#[test]
#[should_panic(expected = "letters, digits and underscores")]
fn a_column_is_a_name_never_sql() {
    let _ = Table::new("note").sort("rank", "rank; DROP TABLE note");
}

impl FromRow<'_, SqliteRow> for keys::Currency {
    fn from_row(row: &SqliteRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            code: row.try_get("code")?,
            name: row.try_get("name")?,
        })
    }
}

impl TableRecord<sqlx::Sqlite> for keys::Currency {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Sqlite>) {
        values.add(self.name.as_str());
    }
}

impl FromRow<'_, SqliteRow> for keys::Cast {
    fn from_row(row: &SqliteRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            actor_id: row.try_get("actor_id")?,
            film_id: row.try_get("film_id")?,
            role: row.try_get("role")?,
        })
    }
}

impl TableRecord<sqlx::Sqlite> for keys::Cast {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Sqlite>) {
        values.add(self.role.as_str());
    }
}

/// One connection to SQLite in memory, with the table `schema`.
async fn memory(schema: &str) -> sqlx::SqlitePool {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect("sqlite::memory:")
        .await
        .expect("SQLite opens");
    sqlx::query(sqlx::AssertSqlSafe(schema))
        .execute(&pool)
        .await
        .expect("the table is created");
    pool
}

#[tokio::test]
async fn the_records_of_sqlite_write_the_keys_the_user_types() {
    let pool = memory(keys::CURRENCY).await;
    let table = Table::new("currency").written_key(["code"]).columns(["name"]);
    let currencies: SqlCrud<Sqlite, keys::Currency> = SqlCrud::new(pool, table);
    keys::check_written(Arc::new(keys::Currencies(currencies))).await;
}

#[tokio::test]
async fn the_records_of_sqlite_match_every_column_of_a_composite_key() {
    let pool = memory(keys::FILM_ACTOR).await;
    let table = Table::new("film_actor")
        .written_key(["actor_id", "film_id"])
        .without_version()
        .columns(["role"]);
    let cast: SqlCrud<Sqlite, keys::Cast> = SqlCrud::new(pool, table);
    keys::check_composite(Arc::new(keys::Casts(cast))).await;
}

impl<K> FromRow<'_, SqliteRow> for keys::Coded<K>
where
    K: for<'r> sqlx::Decode<'r, sqlx::Sqlite> + sqlx::Type<sqlx::Sqlite> + std::fmt::Display,
{
    fn from_row(row: &SqliteRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            code: row.try_get::<K, _>("code")?.to_string(),
            name: row.try_get("name")?,
            key: std::marker::PhantomData,
        })
    }
}

impl<K> TableRecord<sqlx::Sqlite> for keys::Coded<K>
where
    K: Clone + Eq + std::hash::Hash + std::fmt::Display + std::str::FromStr + Send + Sync + 'static,
    K: for<'r> sqlx::Decode<'r, sqlx::Sqlite> + sqlx::Type<sqlx::Sqlite>,
{
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Sqlite>) {
        values.add(self.name.as_str());
    }
}

/// The codes of SQLite in the table `code` of the type `sql`, keyed by `K`, pass the suite with `keys`.
async fn check_codes<K>(sql: &str, keys: [&str; 3])
where
    K: Clone + Eq + std::hash::Hash + std::fmt::Display + std::fmt::Debug + std::str::FromStr + Send + Sync + 'static,
    K: for<'r> sqlx::Decode<'r, sqlx::Sqlite> + sqlx::Type<sqlx::Sqlite>,
    K: bails_sqlx::records::Key<sqlx::Sqlite>,
{
    let pool = memory(&keys::code_table(sql)).await;
    let table = Table::new("code").written_key(["code"]).columns(["name"]);
    let codes: SqlCrud<Sqlite, keys::Coded<K>> = SqlCrud::new(pool, table);
    keys::check_single(Arc::new(keys::Codes(codes)), keys).await;
}

#[cfg(feature = "uuid")]
#[tokio::test]
async fn the_records_of_sqlite_are_keyed_by_a_uuid() {
    check_codes::<uuid::Uuid>(
        "BLOB",
        [
            "0a1b2c3d-0000-4000-8000-000000000001",
            "5f6e7d8c-0000-4000-8000-000000000002",
            "f0e1d2c3-0000-4000-8000-000000000003",
        ],
    )
    .await;
}

#[cfg(feature = "chrono")]
#[tokio::test]
async fn the_records_of_sqlite_are_keyed_by_a_date() {
    check_codes::<chrono::NaiveDate>("TEXT", ["2026-01-31", "2026-02-01", "2026-12-16"]).await;
}

#[tokio::test]
async fn the_records_of_sqlite_are_keyed_by_a_single_key_of_another_type() {
    check_codes::<bails_sqlx::records::SingleKey<u8>>("INTEGER", ["1", "2", "3"]).await;
}

#[test]
fn a_single_key_reads_back_the_text_it_writes() {
    use bails_sqlx::records::SingleKey;
    assert_eq!(SingleKey(7_u8).to_string(), "7");
    assert_eq!("7".parse(), Ok(SingleKey(7_u8)));
    assert_eq!("seven".parse::<SingleKey<u8>>(), Err(NotAKey));
}

impl FromRow<'_, SqliteRow> for keys::Price {
    fn from_row(row: &SqliteRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            code: row.try_get("code")?,
            currency: row.try_get("currency")?,
            currency_name: row.try_get("currency_name")?,
            amount: row.try_get("amount")?,
        })
    }
}

impl TableRecord<sqlx::Sqlite> for keys::Price {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Sqlite>) {
        values.add(self.currency.as_deref()).add(self.amount);
    }
}

/// The table of the prices, each with its `currency`.
fn price_table(currency: Join) -> Table {
    Table::new("price")
        .written_key(["code"])
        .columns(["currency", "amount"])
        .join(currency)
        .sort("currency", "currency_name")
        .filter("currency", "currency", Filtered::Reference)
}

#[tokio::test]
async fn the_records_of_sqlite_read_the_label_of_a_reference() {
    let pool = memory(keys::CURRENCY).await;
    for sql in [keys::PRICE, keys::CURRENCIES] {
        sqlx::query(sql).execute(&pool).await.expect("the prices are ready");
    }
    let currency = Join::new("currency", "currency", "name").key("code").searched(["name"]);
    let prices: SqlCrud<Sqlite, keys::Price> = SqlCrud::new(pool.clone(), price_table(currency.clone()));
    keys::check_labels(Arc::new(keys::Prices(prices))).await;
    let prices: SqlCrud<Sqlite, keys::Price> = SqlCrud::new(pool, price_table(currency.read_when(|_| false)));
    keys::check_unread_labels(Arc::new(keys::Prices(prices))).await;
}

#[test]
#[should_panic(expected = "is read as the key")]
fn a_label_is_never_read_as_a_written_column() {
    let _ = Table::new("price")
        .columns(["currency"])
        .join(Join::new("currency", "currency", "name").read_as("currency"));
}

#[test]
fn a_composite_key_reads_back_the_text_it_writes() {
    let key = CompositeKey(("a,b".to_owned(), "c\\d".to_owned(), 7));
    let text = key.to_string();
    assert_eq!(text, "a\\,b,c\\\\d,7");
    assert_eq!(text.parse::<CompositeKey<(String, String, i64)>>(), Ok(key));
    assert_eq!(CompositeKey((1, 2)).to_string().parse(), Ok(CompositeKey((1, 2))));
    for wrong in ["1", "1,2,3", "1,x", "1,2\\"] {
        assert_eq!(wrong.parse::<CompositeKey<(i32, i32)>>(), Err(NotAKey), "{wrong}");
    }
}

/// One connection of SQLite in memory, with the table `note`, without the column `owner`, and the audit log `audit`.
async fn audited_notes(versioned: bool) -> sqlx::SqlitePool {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect("sqlite::memory:")
        .await
        .expect("SQLite opens");
    let version = if versioned { "version BIGINT NOT NULL, " } else { "" };
    for sql in [
        format!("CREATE TABLE note (id INTEGER PRIMARY KEY, {version}text TEXT NOT NULL, rank BIGINT NOT NULL)"),
        audit_log_table::<Sqlite>("audit"),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .execute(&pool)
            .await
            .expect("the tables are created");
    }
    pool
}

#[tokio::test]
async fn the_records_of_sqlite_write_their_changes_into_an_audit_log() {
    for versioned in [true, false] {
        let pool = audited_notes(versioned).await;
        let mut table = Table::new("note").columns(["text", "rank"]);
        if !versioned {
            table = table.without_version();
        }
        let notes: SqlCrud<Sqlite, Note> = SqlCrud::new(pool.clone(), table.clone()).audited("audit", audit::who);
        let lost: SqlCrud<Sqlite, Note> = SqlCrud::new(pool.clone(), table).audited("nowhere", audit::who);
        let log: SqlCrud<Sqlite, AuditEntry> = SqlCrud::new(pool, AuditEntry::table("audit"));
        audit::check(Arc::new(notes), Arc::new(log), Arc::new(lost)).await;
    }
}

#[tokio::test]
async fn the_audit_log_says_that_a_column_it_does_not_keep_changed_and_not_its_values() {
    for versioned in [true, false] {
        let pool = audited_notes(versioned).await;
        let mut table = Table::new("note").columns(["text", "rank"]).unlogged(["text"]);
        if !versioned {
            table = table.without_version();
        }
        let notes: SqlCrud<Sqlite, Note> = SqlCrud::new(pool.clone(), table).audited("audit", audit::who);
        let log: SqlCrud<Sqlite, AuditEntry> = SqlCrud::new(pool, AuditEntry::table("audit"));
        audit::check_unlogged(Arc::new(notes), Arc::new(log)).await;
    }
}

#[test]
#[should_panic = "writes no column `txt`"]
fn a_column_left_out_of_the_log_is_one_the_table_writes() {
    let _ = Table::new("note").columns(["text", "rank"]).unlogged(["txt"]);
}

impl FromRow<'_, SqliteRow> for list::Line {
    fn from_row(row: &SqliteRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            place: row.try_get(PLACE)?,
            line: row.try_get("line")?,
            level: row.try_get("level")?,
        })
    }
}

#[tokio::test]
async fn the_rows_of_a_table_of_sqlite_without_a_key_are_listed_by_their_places() {
    let pool = memory(list::LOG).await;
    sqlx::query(list::LINES)
        .execute(&pool)
        .await
        .expect("the lines are there");
    let lines: SqlList<Sqlite, list::Line> = SqlList::new(pool, list::table("import_log")).placed_by(["line", "level"]);
    list::check(Arc::new(list::Listed(lines))).await;
}

#[tokio::test]
async fn the_rows_of_a_view_of_sqlite_are_keyed_by_a_column() {
    let pool = memory(list::KEYED_LOG).await;
    sqlx::query(list::KEYED_LINES)
        .execute(&pool)
        .await
        .expect("the lines are there");
    let lines: SqlList<Sqlite, list::Line> = SqlList::new(pool, list::table("keyed_log")).keyed_by("line_id");
    list::check_keyed(Arc::new(list::Listed(lines))).await;
}

/// Counts the lines of a pool, adds one, says that the rows did not change, and counts them again (#1822).
struct Counts;

impl Resource for Counts {
    type Params = ();

    async fn respond(_: (), cx: &ResourceContext<'_>) -> bails::Result<Answer> {
        let pool = cx.extension::<sqlx::SqlitePool>().expect("the test adds the pool");
        let all: SqlList<Sqlite, list::Line> = SqlList::new(pool.clone(), list::table("import_log"));
        let others: SqlCrud<Sqlite, Note> = SqlCrud::new(pool.clone(), Table::new("import_log").without_version());
        let kept = others
            .clone()
            .scope_where(|_| Ok(Some(Condition::new("level = ?").bind("info"))));
        let cx = cx.page_context();
        let (none, a) = (Filters::new(), Filters::new().with_text("a"));
        let mut counts = Vec::new();
        for unchanged in [false, false, true] {
            if unchanged {
                cx.rows_unchanged();
            }
            counts.push([
                all.clone().count(&none, &cx).await?,
                others.count(&none, &cx).await?,
                kept.count(&none, &cx).await?,
            ]);
            sqlx::query("INSERT INTO import_log (line, level) VALUES ('a', 'info')")
                .execute(pool)
                .await
                .or_failed()?;
        }
        // A filter that was not counted before is counted.
        let searched = all.count(&a, &cx).await?;
        Answer::json(&(counts, searched))
    }
}

#[tokio::test]
async fn the_rows_are_counted_again_until_the_request_says_they_are_unchanged() {
    let pool = memory(list::LOG).await;
    sqlx::query(list::LINES)
        .execute(&pool)
        .await
        .expect("the lines are there");
    let app = App::builder()
        .mount_resource::<Counts>("/counts")
        .mode(Mode::Development)
        .build();
    let fetched = bails_test::Tester::new(app)
        .with_extension(pool)
        .fetch::<Counts>(())
        .await;
    assert_eq!(fetched.status(), StatusCode::OK, "{}", fetched.text());
    assert_eq!(
        fetched.json::<serde_json::Value>(),
        json!([[[4, 4, 2], [5, 5, 3], [5, 5, 3]], 5])
    );
}

/// A record that is another owner's by the time its row goes stays, though it was in the scope before the hook.
#[tokio::test]
async fn a_delete_checks_the_owner_again_after_its_hook() {
    let pool = memory(
        "CREATE TABLE note (id INTEGER PRIMARY KEY, version BIGINT NOT NULL, owner BIGINT NOT NULL, \
         text TEXT NOT NULL, rank BIGINT NOT NULL)",
    )
    .await;
    let table = Table::new("note").columns(["text", "rank"]);
    let notes: SqlCrud<Sqlite, Note> = SqlCrud::new(pool.clone(), table).scope("owner", owner);
    let notes = notes.before_delete(|connection, id, _cx| {
        Box::pin(async move {
            sqlx::query("UPDATE note SET owner = 2 WHERE id = ? AND text = 'given'")
                .bind(id)
                .execute(connection)
                .await
                .or_failed()?;
            Ok(())
        })
    });
    let notes: Arc<dyn Ops> = Arc::new(notes);
    let mut ana = suite::tester(&notes, Some(1));
    assert_eq!(suite::run(&mut ana, suite::insert("given", 1)).await, json!(1));
    assert_eq!(suite::run(&mut ana, suite::insert("kept", 1)).await, json!(2));
    assert_eq!(
        suite::run(&mut ana, suite::keyed("delete", 1, 1)).await,
        json!("Changed")
    );
    assert_eq!(suite::run(&mut ana, suite::keyed("delete", 2, 1)).await, json!("Done"));
    assert_eq!(
        suite::run(&mut ana, suite::op("rows")).await,
        json!([1]),
        "nothing of the delete refused is written"
    );
}

/// A hook refuses a delete with the reason the user is told, and nothing is written (#1835).
#[tokio::test]
async fn a_hook_refuses_with_its_reason() {
    let pool = memory(
        "CREATE TABLE note (id INTEGER PRIMARY KEY, version BIGINT NOT NULL, owner BIGINT NOT NULL, \
         text TEXT NOT NULL, rank BIGINT NOT NULL)",
    )
    .await;
    let table = Table::new("note").columns(["text", "rank"]);
    let notes: SqlCrud<Sqlite, Note> = SqlCrud::new(pool.clone(), table).scope("owner", owner);
    let refusal = || Refusal::because(Text::new("last-one"));
    let notes = notes.before_delete(move |_, _, _| Box::pin(async move { Err(refusal().into()) }));
    let notes: Arc<dyn Ops> = Arc::new(notes);
    let mut ana = suite::tester(&notes, Some(1));
    assert_eq!(suite::run(&mut ana, suite::insert("kept", 1)).await, json!(1));
    assert_eq!(
        suite::run(&mut ana, suite::keyed("delete", 1, 1)).await,
        json!("Refused last-one")
    );
    assert_eq!(suite::run(&mut ana, suite::op("rows")).await, json!([1]));
}
