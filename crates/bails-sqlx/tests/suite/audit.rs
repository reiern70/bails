//! The suite of the audit log of the records (#870): `tests/records.rs` runs it on SQLite, and
//! `tests/containers.rs` on PostgreSQL, on notes audited into the log `audit`.

use std::sync::Arc;

use bails::data::filter::Filters;
use bails::data::{DataProvider, Query};
use bails::{Answer, App, BoxFuture, Error, ErrorKind, Mode, PageContext, Resource, ResourceContext, Result};
use bails_sqlx::records::{AuditEntry, NOT_LOGGED};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::suite::{Ops, User, insert, keyed, op, run, tester};

/// Who changes the notes: the request's user, nobody without one, and an error for the user 99.
pub fn who(cx: &PageContext<'_>) -> Result<Option<String>> {
    match cx.extension::<User>() {
        Some(User(99)) => Err(Error::new(ErrorKind::Forbidden, "the user 99 is not found")),
        Some(User(user)) => Ok(Some(format!("user {user}"))),
        None => Ok(None),
    }
}

/// Reads the audit log, whichever database it is in.
pub trait Log: Send + Sync {
    fn read<'a>(&'a self, search: &'a str, cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Value>>;
}

impl<T: DataProvider<Row = AuditEntry, Filter = Filters>> Log for T {
    fn read<'a>(&'a self, search: &'a str, cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move {
            let filter = Filters::from(search);
            let count = self.count(&filter, cx).await?;
            let rows = self.rows(&Query::new(0, 100, None, &filter), cx).await?;
            Ok(json!({ "count": count, "rows": rows }))
        })
    }
}

/// The search of the resource [`Read`].
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Search {
    #[serde(default)]
    pub text: String,
}

/// The resource that lists the audit log in the request's extensions.
pub struct Read;

impl Resource for Read {
    type Params = Search;

    async fn respond(search: Search, cx: &ResourceContext<'_>) -> Result<Answer> {
        let log = cx
            .extension::<Arc<dyn Log>>()
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the test adds the log"))?
            .clone();
        let page = cx.page_context();
        Answer::json(&log.read(&search.text, &page).await?)
    }
}

/// The audit log as `search` finds it: its count, and its rows without the time, which is checked to be there.
async fn listed(log: &Arc<dyn Log>, search: &str) -> Value {
    let app = App::builder()
        .mount_resource::<Read>("/log")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app).with_extension(log.clone());
    let fetched = tester
        .fetch::<Read>(Search {
            text: search.to_owned(),
        })
        .await;
    assert_eq!(fetched.status(), StatusCode::OK, "{}", fetched.text());
    let mut listed: Value = fetched.json();
    for row in listed["rows"].as_array_mut().expect("rows") {
        let at = row
            .as_object_mut()
            .expect("a row")
            .remove("changed_at")
            .expect("a time");
        assert!(
            at.as_str().is_some_and(|at| at.len() >= 19),
            "the time of a change: {at}"
        );
        row.as_object_mut().expect("a row").remove("id");
    }
    listed
}

/// The version `records` find the note `key` at, for `user`.
async fn version(records: &Arc<dyn Ops>, user: i64, key: i64) -> u64 {
    let found = run(&mut tester(records, Some(user)), keyed("find", key, 0)).await;
    found["version"].as_u64().expect("a version")
}

/// Checks `notes`, the notes of an empty table audited into the empty log `log`, and `lost`, the same notes audited
/// into a log that is not there.
pub async fn check(notes: Arc<dyn Ops>, log: Arc<dyn Log>, lost: Arc<dyn Ops>) {
    let mut ana = tester(&notes, Some(1));

    // An insert, an update and a delete, each with the values before and after.
    assert_eq!(run(&mut ana, insert("pear \"green\"", 3)).await, json!(1));
    let at = version(&notes, 1, 1).await;
    let update = |text: &str, rank: i64, version: u64| crate::suite::Op {
        key: 1,
        version,
        text: text.to_owned(),
        rank,
        ..op("update")
    };
    assert_eq!(run(&mut ana, update("plum", 4, at)).await, json!("Updated"));
    // A write that changes nothing logs nothing.
    assert_eq!(run(&mut ana, update("fig", 5, at)).await, json!("Stale"));
    let at = version(&notes, 1, 1).await;
    assert_eq!(run(&mut ana, keyed("delete", 1, at)).await, json!("Done"));
    assert_eq!(run(&mut ana, keyed("delete", 1, at)).await, json!("Gone"));

    // A change by nobody; SQLite may give the key of the note deleted again.
    let key = run(&mut tester(&notes, None), insert("kiwi", 1)).await.to_string();

    let entry = |by: Option<&str>, key: &str, action: &str, before: Option<&str>, after: Option<&str>| {
        json!({
            "changed_by": by,
            "changed_table": "note",
            "changed_key": key,
            "action": action,
            "before": before,
            "after": after,
        })
    };
    let pear = r#"{"text":"pear \"green\"","rank":"3"}"#;
    let plum = r#"{"text":"plum","rank":"4"}"#;
    let kiwi = r#"{"text":"kiwi","rank":"1"}"#;
    assert_eq!(
        listed(&log, "").await,
        json!({
            "count": 4,
            "rows": [
                entry(Some("user 1"), "1", "insert", None, Some(pear)),
                entry(Some("user 1"), "1", "update", Some(pear), Some(plum)),
                entry(Some("user 1"), "1", "delete", Some(plum), None),
                entry(None, &key, "insert", None, Some(kiwi)),
            ],
        })
    );
    assert_eq!(
        listed(&log, "UPDATE").await,
        json!({ "count": 1, "rows": [entry(Some("user 1"), "1", "update", Some(pear), Some(plum))] })
    );

    // The log is written in the change's transaction: when it cannot be, the change is not made either.
    let fetched = tester(&notes, Some(99))
        .fetch::<crate::suite::Run>(insert("lime", 1))
        .await;
    assert_eq!(fetched.status(), StatusCode::FORBIDDEN, "{}", fetched.text());
    let fetched = tester(&lost, Some(1))
        .fetch::<crate::suite::Run>(insert("lime", 1))
        .await;
    assert_eq!(
        fetched.status(),
        StatusCode::INTERNAL_SERVER_ERROR,
        "{}",
        fetched.text()
    );
    assert_eq!(run(&mut tester(&notes, None), op("count")).await, json!(1));
    assert_eq!(listed(&log, "").await["count"], json!(4));
}

/// Checks `notes`, the notes of an empty table whose `text` is not logged, audited into the empty log `log`: it says when
/// a text changed, and never what it was or is.
#[allow(
    dead_code,
    reason = "it does not depend on the database: the tests on SQLite check it"
)]
pub async fn check_unlogged(notes: Arc<dyn Ops>, log: Arc<dyn Log>) {
    let mut ana = tester(&notes, Some(1));
    assert_eq!(run(&mut ana, insert("pear", 3)).await, json!(1));
    for (text, rank) in [("plum", 3), ("plum", 4)] {
        let update = crate::suite::Op {
            key: 1,
            version: version(&notes, 1, 1).await,
            text: text.to_owned(),
            rank,
            ..op("update")
        };
        assert_eq!(run(&mut ana, update).await, json!("Updated"));
    }
    let at = version(&notes, 1, 1).await;
    assert_eq!(run(&mut ana, keyed("delete", 1, at)).await, json!("Done"));

    let listed = listed(&log, "").await;
    let changes: Vec<[&Value; 3]> = (listed["rows"].as_array().expect("rows").iter())
        .map(|row| [&row["action"], &row["before"], &row["after"]])
        .collect();
    let (three, four) = (json!(r#"{"rank":"3"}"#), json!(r#"{"rank":"4"}"#));
    let changed = json!(format!(r#"{{"text":"{NOT_LOGGED}","rank":"3"}}"#));
    assert_eq!(
        changes,
        [
            [&json!("insert"), &Value::Null, &changed],
            [&json!("update"), &three, &changed],
            [&json!("update"), &three, &four],
            [&json!("delete"), &four, &Value::Null],
        ]
    );
}
