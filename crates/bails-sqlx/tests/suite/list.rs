//! The suite the rows of a table without a key pass on every database (#914): `tests/records.rs` runs it on SQLite,
//! and `tests/containers.rs` on PostgreSQL, through a resource of an application, so they read with a request's
//! context.

use std::sync::Arc;

use bails::data::filter::{Criterion, Filters};
use bails::data::{DataProvider, FacetCount, Faceted, GroupedProvider, Grouping, Query, Sort};
use bails::{Answer, App, BoxFuture, Error, ErrorKind, Keyed, Mode, PageContext, Resource, ResourceContext, Result};
use bails_sqlx::records::{Filtered, Table};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The table the suite lists, without a key, its rows in no order: two of them the same.
pub const LOG: &str = "CREATE TABLE import_log (line TEXT, level TEXT)";

/// Its rows.
pub const LINES: &str = "INSERT INTO import_log (line, level) VALUES ('b', 'warn'), ('a', 'info'), ('c', 'error'), \
                         ('a', 'info')";

/// The log as a view that shows the id of each line, a whole number the database does not call a key (#1820).
pub const KEYED_LOG: &str = "CREATE TABLE keyed_log (line_id INTEGER, line TEXT, level TEXT)";

/// Its rows.
pub const KEYED_LINES: &str = "INSERT INTO keyed_log (line_id, line, level) VALUES (30, 'b', 'warn'), \
                               (10, 'a', 'info'), (40, 'c', 'error'), (20, 'a', 'info')";

/// The table `name` with a log's lines, as the suite reads it.
pub fn table(name: &'static str) -> Table {
    Table::new(name)
        .searched(["line"])
        .sort("level", "level")
        .filter("level", "level", Filtered::Values)
}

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
    #[serde(default)]
    pub term: String,
}

/// The rows of a database, behind the test's resource.
pub trait Lines: Send + Sync {
    fn read<'a>(&'a self, read: &'a Read, cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Value>>;
}

/// [`Lines`] of a [`DataProvider`] of [`Line`]s filtered by [`Filters`], whose levels it counts as a facet (#1002).
pub struct Listed<P>(pub P);

impl<P: DataProvider<Row = Line, Filter = Filters> + Faceted + GroupedProvider> Lines for Listed<P> {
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
            let counted = |facets: Vec<FacetCount>| {
                facets
                    .into_iter()
                    .map(|facet| json!([facet.value, facet.count, facet.more]))
                    .collect::<Vec<_>>()
            };
            let matching = self.0.facet_matching("level", &filters, &read.term, 10, 1, cx).await?;
            let groups = self.0.groups(&filters, &Grouping::new("level"), cx).await?.groups;
            let groups: Vec<Value> = groups.iter().map(|group| json!([group.value, group.count])).collect();
            Ok(json!({
                "groups": groups,
                "facets": counted(self.0.facet("level", &filters, 10, 100, cx).await?),
                "matching": counted(matching),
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
    assert_eq!(
        all["facets"],
        json!([["info", 2, false], ["error", 1, false], ["warn", 1, false]]),
        "the levels counted, the most held first"
    );
    assert_eq!(
        all["groups"],
        json!([["info", 2], ["error", 1], ["warn", 1]]),
        "the rows grouped by their level"
    );

    let past = read(
        &mut tester,
        Read {
            first: 2,
            count: 1,
            ..Read::default()
        },
    )
    .await;
    assert_eq!(
        shown(&past["rows"]),
        [row(3, "b", "warn")],
        "a page past others keeps its places (#1805)"
    );
    assert_eq!(past["row"], Value::Null, "no row is before the first place");

    let matching = read(
        &mut tester,
        Read {
            term: "R".to_owned(),
            ..Read::default()
        },
    )
    .await;
    assert_eq!(
        matching["matching"],
        json!([["error", 1, true], ["warn", 1, true]]),
        "the levels that hold the term, among the first rows counted"
    );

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
        searched["facets"],
        json!([["info", 2, false]]),
        "a search narrows the facet"
    );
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

/// Checks `lines`, the rows of [`KEYED_LINES`] keyed by their id.
pub async fn check_keyed(lines: Arc<dyn Lines>) {
    let app = App::builder()
        .mount_resource::<List>("/list")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app).with_extension(lines);
    let row = |id: i64, line: &str, level: &str| (id, line.to_owned(), level.to_owned());

    let all = Read {
        count: 10,
        place: 30,
        ..Read::default()
    };
    let all = read(&mut tester, all).await;
    assert_eq!(
        shown(&all["rows"]),
        [
            row(10, "a", "info"),
            row(20, "a", "info"),
            row(30, "b", "warn"),
            row(40, "c", "error")
        ],
        "the rows in the order of their ids, which are their places"
    );
    assert_eq!(all["count"], 4);
    assert_eq!(all["row"]["line"], "b", "a row is found by its id");

    let past = Read {
        first: 2,
        count: 1,
        place: 3,
        ..Read::default()
    };
    let past = read(&mut tester, past).await;
    assert_eq!(shown(&past["rows"]), [row(30, "b", "warn")], "a page past others");
    assert_eq!(past["row"], Value::Null, "the third row has another id");

    let sorted = Read {
        sort: "level".to_owned(),
        down: true,
        first: 1,
        count: 2,
        ..Read::default()
    };
    let sorted = read(&mut tester, sorted).await;
    assert_eq!(
        shown(&sorted["rows"]),
        [row(10, "a", "info"), row(20, "a", "info")],
        "a page of the rows in a sort, its ties by their ids"
    );

    let searched = Read {
        search: "A".to_owned(),
        sort: "level".to_owned(),
        first: 1,
        count: 5,
        ..Read::default()
    };
    let searched = read(&mut tester, searched).await;
    assert_eq!(searched["count"], 2);
    assert_eq!(
        shown(&searched["rows"]),
        [row(20, "a", "info")],
        "a search, sorted, past its first row"
    );

    let filtered = Read {
        level: Some("error".to_owned()),
        count: 10,
        ..Read::default()
    };
    let filtered = read(&mut tester, filtered).await;
    assert_eq!(shown(&filtered["rows"]), [row(40, "c", "error")], "a filter");
}
