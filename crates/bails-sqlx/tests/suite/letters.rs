//! Letters, whose list leaves their bodies and their seals out (#1829), on every database: `tests/records.rs` runs the
//! suite on SQLite, and `tests/containers.rs` on PostgreSQL, MySQL and MariaDB.

use std::sync::Arc;

use bails::data::{CrudProvider, DataProvider, Filters, Identifiable, Query, Saved, Sort};
use bails::{BoxFuture, Error, ErrorKind, PageContext, Result};
use bails_sqlx::records::{RecordsSql, ShownAs, Table, TableRecord, Values};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{Database, Encode, FromRow, Type};

use crate::suite::{Op, Ops, keyed, op, run, tester};

/// The table of the letters, of the key `{key}`, whose seal is of the type `{bytes}`, on a database that quotes a name
/// with `{quote}`.
pub fn letter(key: &str, bytes: &str, quote: char) -> String {
    format!(
        "CREATE TABLE letter (id {key}, version BIGINT NOT NULL, {quote}Order{quote} BIGINT NOT NULL DEFAULT 7, \
         subject VARCHAR(200) NOT NULL, body VARCHAR(200) NOT NULL, seal {bytes})"
    )
}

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
                "insert" => {
                    let (subject, body) = op.text.split_once(' ').unwrap_or_default();
                    let letter = Letter {
                        subject: subject.to_owned(),
                        body: Some(body.to_owned()),
                        ..Letter::default()
                    };
                    match self.0.save(&letter, None, cx).await? {
                        Saved::Inserted(id) => json!(id),
                        other => json!(format!("{other:?}")),
                    }
                }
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
