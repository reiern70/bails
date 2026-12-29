//! Letters, whose list leaves their bodies and their seals out (#1829), and which are saved and deleted with the names
//! they are to, rows of another table (#1830), on every database: `tests/records.rs` runs the
//! suite on SQLite, and `tests/containers.rs` on PostgreSQL, MySQL and MariaDB.

use std::sync::Arc;

use bails::data::{CrudProvider, DataProvider, Filters, Identifiable, Query, Saved, Sort};
use bails::{BoxFuture, Error, ErrorKind, PageContext, Result};
use bails_sqlx::records::{RecordsSql, ShownAs, Table, TableRecord, Values};
use http::StatusCode;
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{Database, Encode, FromRow, Type};

use crate::suite::{Op, Ops, Run, keyed, op, run, tester};

/// The table of the letters, of the key `{key}`, whose seal is of the type `{bytes}`, on a database that quotes a name
/// with `{quote}`.
pub fn letter(key: &str, bytes: &str, quote: char) -> String {
    format!(
        "CREATE TABLE letter (id {key}, version BIGINT NOT NULL, {quote}Order{quote} BIGINT NOT NULL DEFAULT 7, \
         subject VARCHAR(200) NOT NULL, body VARCHAR(200) NOT NULL, seal {bytes})"
    )
}

/// The table of the names the letters are to.
pub const LETTER_TO: &str = "CREATE TABLE letter_to (letter BIGINT NOT NULL, name VARCHAR(40) NOT NULL, \
                             PRIMARY KEY (letter, name), FOREIGN KEY (letter) REFERENCES letter (id))";

/// The rows of [`LETTER_TO`].
#[allow(dead_code, reason = "each test file has the databases it runs on")]
pub const RECIPIENTS: &str = "SELECT letter, name FROM letter_to ORDER BY letter, name";

/// `$letters`, kept to those to Ana, saved and deleted with the names they are to, which the statements `$insert` and
/// `$delete` write in the way of the database; a letter to `nobody` is `Forbidden`.
macro_rules! with_recipients {
    ($letters:expr, $insert:literal, $delete:literal) => {
        $letters
            .scope_where(|_| {
                Ok(Some(Condition::new(
                    "id IN (SELECT letter FROM letter_to WHERE name = 'ana')",
                )))
            })
            .after_save(|connection, id, letter: &letters::Letter, _cx| {
                Box::pin(async move {
                    sqlx::query($delete)
                        .bind(id)
                        .execute(&mut *connection)
                        .await
                        .or_failed()?;
                    for name in &letter.to {
                        if name == "nobody" {
                            return Err(bails::Error::forbidden("a letter to nobody"));
                        }
                        sqlx::query($insert)
                            .bind(id)
                            .bind(name)
                            .execute(&mut *connection)
                            .await
                            .or_failed()?;
                    }
                    Ok(())
                })
            })
            .before_delete(|connection, id, _cx| {
                Box::pin(async move {
                    sqlx::query($delete).bind(id).execute(connection).await.or_failed()?;
                    Ok(())
                })
            })
    };
}

pub(crate) use with_recipients;

/// The letters as the suite reads them.
pub fn table() -> Table {
    Table::new("letter")
        .columns(["subject", "body"])
        .searched(["body"])
        .sort("body", "body")
        .shown("seal", ShownAs::Size, "seal_size")
        .unlisted(["body", "SEAL"])
}

#[derive(Clone, Debug, Default, Serialize, FromRow)]
pub struct Letter {
    pub id: i64,
    /// A column the records only read.
    #[sqlx(rename = "Order")]
    pub order: i64,
    pub subject: String,
    #[sqlx(default)]
    pub body: Option<String>,
    #[sqlx(default)]
    pub seal: Option<Vec<u8>>,
    #[sqlx(default)]
    pub seal_size: Option<i64>,
    /// The names it is to, written with it and not read.
    #[sqlx(skip)]
    #[serde(skip)]
    pub to: Vec<String>,
}

impl Identifiable for Letter {
    type Id = i64;

    fn id(&self) -> Option<i64> {
        (self.id != 0).then_some(self.id)
    }
}

impl<DB: RecordsSql> TableRecord<DB> for Letter
where
    for<'r> Letter: FromRow<'r, <DB as Database>::Row>,
    for<'q> &'q str: Encode<'q, DB> + Type<DB>,
{
    fn bind<'q>(&'q self, values: &mut Values<'q, DB>) {
        values
            .add(self.subject.as_str())
            .add(self.body.as_deref().unwrap_or_default());
    }
}

/// The letters of a provider.
pub struct Letters<T>(pub T);

/// The letters of a provider that only lists them.
pub struct Listed<T>(pub T);

/// The first letters `op` asks `letters` for.
async fn rows<T>(letters: &T, op: &Op, cx: &PageContext<'_>) -> Result<Value>
where
    T: DataProvider<Row = Letter, Filter = Filters>,
{
    let filters = Filters::from(op.text.as_str());
    let sort = Sort::descending(op.sort.clone());
    let sort = (!op.sort.is_empty()).then_some(&sort);
    let rows = letters.rows(&Query::new(op.first, 10, sort, &filters), cx).await?;
    Ok(json!(rows))
}

impl<T: DataProvider<Row = Letter, Filter = Filters>> Ops for Listed<T> {
    fn run<'a>(&'a self, op: &'a Op, cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move {
            Ok(match op.op.as_str() {
                "row" => json!(self.0.row(&op.key, cx).await?),
                _ => rows(&self.0, op, cx).await?,
            })
        })
    }
}

impl<T: CrudProvider<Row = Letter, Filter = Filters>> Ops for Letters<T> {
    fn run<'a>(&'a self, op: &'a Op, cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move {
            Ok(match op.op.as_str() {
                "rows" => rows(&self.0, op, cx).await?,
                "row" => json!(self.0.row(&op.key, cx).await?),
                "insert" | "update" => {
                    let (subject, body) = op.text.split_once(' ').unwrap_or_default();
                    let letter = Letter {
                        id: op.key,
                        subject: subject.to_owned(),
                        body: Some(body.to_owned()),
                        to: op.term.split(',').map(str::to_owned).collect(),
                        ..Letter::default()
                    };
                    let version = (op.op == "update").then_some(op.version);
                    match self.0.save(&letter, version, cx).await? {
                        Saved::Inserted(id) => json!(id),
                        // Whether the database tells the constraint is its own.
                        Saved::Refused(_) => json!("Refused"),
                        other => json!(format!("{other:?}")),
                    }
                }
                "delete" => json!(format!("{:?}", self.0.delete(&op.key, op.version, cx).await?)),
                other => return Err(Error::new(ErrorKind::BadRequest, format!("no operation `{other}`"))),
            })
        })
    }
}

/// Checks `letters`, of an empty table: a page has the size of a seal and not the seal, nor the body, by which it is
/// searched and sorted all the same; a letter has them. `seal` seals the first. The `placed` are the same letters in a
/// list of rows without a key.
pub async fn check(letters: Arc<dyn Ops>, placed: Arc<dyn Ops>, seal: impl AsyncFnOnce()) {
    let mut t = tester(&letters, None);
    let insert = |text: &str| Op {
        text: text.to_owned(),
        ..op("insert")
    };
    assert_eq!(run(&mut t, insert("one a long letter")).await, json!(1));
    assert_eq!(run(&mut t, insert("two a longer one")).await, json!(2));
    seal().await;
    let listed = |id: i64, subject: &str| {
        json!({
            "id": id, "order": 7, "subject": subject, "body": null, "seal": null,
            "seal_size": (id == 1).then_some(3)
        })
    };
    let (one, two) = (listed(1, "one"), listed(2, "two"));
    let sorted = |text: &str| Op {
        sort: "body".to_owned(),
        text: text.to_owned(),
        ..op("rows")
    };
    for mut t in [t, tester(&placed, None)] {
        assert_eq!(run(&mut t, op("rows")).await, json!([one, two]));
        assert_eq!(run(&mut t, sorted("")).await, json!([two, one]));
        assert_eq!(run(&mut t, sorted("LONG")).await, json!([two, one]));
        assert_eq!(run(&mut t, sorted("letter")).await, json!([one]));
        assert_eq!(
            run(&mut t, keyed("row", 1, 0)).await,
            json!({
                "id": 1, "order": 7, "subject": "one", "body": "a long letter", "seal": [1, 2, 3], "seal_size": 3
            })
        );
    }
}

/// Checks `letters`, of an empty table, [with the names](with_recipients) they are to, which `recipients` reads: a save
/// and a delete write them with the letter, or nothing at all.
pub async fn check_recipients(letters: Arc<dyn Ops>, recipients: impl AsyncFn() -> Vec<(i64, String)>) {
    let mut t = tester(&letters, None);
    let insert = |to: &str| Op {
        text: "one a letter".to_owned(),
        term: to.to_owned(),
        ..op("insert")
    };
    let one = run(&mut t, insert("ana,bob")).await.as_i64().expect("a key");
    let names = |names: &[&str]| -> Vec<(i64, String)> { names.iter().map(|name| (one, (*name).to_owned())).collect() };
    assert_eq!(recipients().await, names(&["ana", "bob"]));

    // Nothing is written when the hook refuses, or the database what it writes, or the scope what it wrote.
    for refused in ["ana,nobody", "bob"] {
        let fetched = t.fetch::<Run>(insert(refused)).await;
        assert_eq!(fetched.status(), StatusCode::FORBIDDEN, "{refused}: {}", fetched.text());
    }
    assert_eq!(run(&mut t, insert("ana,ana")).await, json!("Refused"));
    let update = |version: u64, to: &str| Op {
        text: "one another".to_owned(),
        term: to.to_owned(),
        ..keyed("update", one, version)
    };
    assert_eq!(run(&mut t, update(1, "ana,ana")).await, json!("Refused"));
    assert_eq!(run(&mut t, update(9, "ana")).await, json!("Stale"));
    assert_eq!(recipients().await, names(&["ana", "bob"]));

    assert_eq!(run(&mut t, update(1, "ana,eve")).await, json!("Updated"));
    assert_eq!(recipients().await, names(&["ana", "eve"]));
    assert_eq!(run(&mut t, keyed("delete", one, 1)).await, json!("Changed"));
    assert_eq!(recipients().await, names(&["ana", "eve"]));
    assert_eq!(run(&mut t, op("rows")).await.as_array().map(Vec::len), Some(1));
    // The scope looks at the names, which go before the letter.
    assert_eq!(run(&mut t, keyed("delete", one, 2)).await, json!("Done"));
    assert_eq!(recipients().await, []);
    assert_eq!(run(&mut t, keyed("delete", one, 2)).await, json!("Gone"));
}
