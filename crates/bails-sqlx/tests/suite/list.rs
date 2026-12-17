//! The suite the rows of a table without a key pass on every database (#914): `tests/records.rs` runs it on SQLite,
//! and `tests/containers.rs` on PostgreSQL, through a resource of an application, so they read with a request's
//! context.

use std::sync::Arc;

use bails::data::filter::{Criterion, Filters};
use bails::data::{DataProvider, Query, Sort};
use bails::{Answer, App, BoxFuture, Error, ErrorKind, Keyed, Mode, PageContext, Resource, ResourceContext, Result};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The table the suite lists, without a key, its rows in no order: two of them the same.
pub const LOG: &str = "CREATE TABLE import_log (line TEXT, level TEXT)";

/// Its rows.
pub const LINES: &str = "INSERT INTO import_log (line, level) VALUES ('b', 'warn'), ('a', 'info'), ('c', 'error'), \
                         ('a', 'info')";

/// A row of the log, keyed by its place.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Line {
    pub place: i64,
    pub line: Option<String>,
    pub level: Option<String>,
}

impl Keyed for Line {
    type Key = i64;

    fn key(&self) -> i64 {
        self.place
    }
}

/// What the resource [`List`] reads.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Read {
    #[serde(default)]
    pub search: String,
    #[serde(default)]
    pub level: Option<String>,
    #[serde(default)]
    pub sort: String,
    #[serde(default)]
    pub down: bool,
    #[serde(default)]
    pub first: u64,
    #[serde(default)]
    pub count: u64,
    #[serde(default)]
    pub place: i64,
}

/// The rows of a database, behind the test's resource.
pub trait Lines: Send + Sync {
    fn read<'a>(&'a self, read: &'a Read, cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Value>>;
}

/// [`Lines`] of a [`DataProvider`] of [`Line`]s filtered by [`Filters`].
pub struct Listed<P>(pub P);

impl<P: DataProvider<Row = Line, Filter = Filters>> Lines for Listed<P> {
    fn read<'a>(&'a self, read: &'a Read, cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move {
            let mut filters = Filters::new().with_text(&read.search);
            if let Some(level) = &read.level {
                filters = filters.with("level", Criterion::AnyOf(vec![level.clone()]));
            }
            let sort = match (read.sort.as_str(), read.down) {
                ("", _) => None,
                (key, false) => Some(Sort::ascending(key)),
                (key, true) => Some(Sort::descending(key)),
            };
            let rows = self
                .0
                .rows(&Query::new(read.first, read.count, sort.as_ref(), &filters), cx)
                .await?;
            Ok(json!({
                "count": self.0.count(&filters, cx).await?,
                "rows": rows,
                "row": self.0.row(&read.place, cx).await?,
            }))
        })
    }
}

/// The resource that reads the rows in the request's extensions.
pub struct List;

impl Resource for List {
    type Params = Read;

    async fn respond(read: Read, cx: &ResourceContext<'_>) -> Result<Answer> {
        let lines = cx
            .extension::<Arc<dyn Lines>>()
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the test adds the rows"))?
            .clone();
        let page = cx.page_context();
        Answer::json(&lines.read(&read, &page).await?)
    }
}

/// The answer of [`List`] to `read`, which the test expects to be `200 OK`.
async fn read(tester: &mut Tester, read: Read) -> Value {
    let fetched = tester.fetch::<List>(read).await;
    assert_eq!(fetched.status(), StatusCode::OK, "{}", fetched.text());
    fetched.json()
}

/// The places, lines and levels of `rows`.
fn shown(rows: &Value) -> Vec<(i64, String, String)> {
    rows.as_array()
        .expect("the rows are a list")
        .iter()
        .map(|row| {
            (
                row["place"].as_i64().expect("a place"),
                row["line"].as_str().unwrap_or_default().to_owned(),
                row["level"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

/// Checks `lines`, the rows of [`LINES`] placed by their line and level, searched in their line, sorted by their level
/// as `level` and filtered by it as values.
pub async fn check(lines: Arc<dyn Lines>) {
    let app = App::builder()
        .mount_resource::<List>("/list")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app).with_extension(lines);
    let row = |place: i64, line: &str, level: &str| (place, line.to_owned(), level.to_owned());

    let all = read(
        &mut tester,
        Read {
            count: 10,
            place: 3,
            ..Read::default()
        },
    )
    .await;
    assert_eq!(all["count"], 4);
    assert_eq!(
        shown(&all["rows"]),
        [
            row(1, "a", "info"),
            row(2, "a", "info"),
            row(3, "b", "warn"),
            row(4, "c", "error")
        ],
        "the rows in their places"
    );
    assert_eq!(all["row"]["line"], "b", "a row is found by its place");

    let sorted = read(
        &mut tester,
        Read {
            sort: "level".to_owned(),
            down: true,
            first: 1,
            count: 2,
            place: 9,
            ..Read::default()
        },
    )
    .await;
    assert_eq!(
        shown(&sorted["rows"]),
        [row(1, "a", "info"), row(2, "a", "info")],
        "a page of the rows in a sort, its ties in their places"
    );
    assert_eq!(sorted["row"], Value::Null, "no row is past the last place");

    let searched = read(
        &mut tester,
        Read {
            search: "A".to_owned(),
            count: 10,
            ..Read::default()
        },
    )
    .await;
    assert_eq!(searched["count"], 2);
    assert_eq!(
        shown(&searched["rows"]),
        [row(1, "a", "info"), row(2, "a", "info")],
        "a search keeps its places"
    );

    let filtered = read(
        &mut tester,
        Read {
            level: Some("error".to_owned()),
            count: 10,
            ..Read::default()
        },
    )
    .await;
    assert_eq!(filtered["count"], 1);
    assert_eq!(
        shown(&filtered["rows"]),
        [row(4, "c", "error")],
        "a filter keeps its places"
    );
}
