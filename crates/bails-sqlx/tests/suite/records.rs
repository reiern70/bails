//! The suite the records in a table pass on every database (#155): `tests/records.rs` runs it on SQLite, and
//! `tests/containers.rs` on PostgreSQL. It drives the records through a resource of an application, with the
//! tester, so they read with a request's context: the user it is made for, in its extensions, is their scope.

use std::sync::Arc;

use bails::data::facet::FACET_ROWS;
use bails::data::filter::{Criterion, Date, Filters, Number};
use bails::data::group::{GroupedProvider, Grouping, Groups, Measure, Period};
use bails::data::{CrudProvider, FacetAsked, Faceted, Identifiable, Query, Refusal, Saved, Sort, Written};
use bails::{Answer, App, BoxFuture, Error, ErrorKind, Mode, PageContext, Resource, ResourceContext, Result, Text};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A note, in a table with the columns `id`, `version`, `owner`, `text` and `rank`; its owner is the records' scope.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: i64,
    pub text: String,
    pub rank: i64,
}

impl Identifiable for Note {
    type Id = i64;

    fn id(&self) -> Option<i64> {
        (self.id != 0).then_some(self.id)
    }
}

/// The user of a request, which the application puts into its extensions.
#[derive(Clone, Copy, Debug)]
pub struct User(pub i64);

/// The scope's value for a request: its user's id, `Forbidden` without one.
pub fn owner(cx: &PageContext<'_>) -> Result<i64> {
    cx.extension::<User>()
        .map(|user| user.0)
        .ok_or_else(|| Error::new(ErrorKind::Forbidden, "nobody is logged in"))
}

/// An operation on the records, the parameters of the resource [`Run`].
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Op {
    pub op: String,
    #[serde(default)]
    pub key: i64,
    #[serde(default)]
    pub version: u64,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub rank: i64,
    #[serde(default)]
    pub sort: String,
    #[serde(default)]
    pub down: bool,
    #[serde(default)]
    pub first: u64,
    /// The criteria of the filters, as JSON, with the text `text`.
    #[serde(default)]
    pub criteria: String,
    #[serde(default)]
    pub count: u64,
    /// The key of the facet a `facet` counts.
    #[serde(default)]
    pub facet: String,
    /// The grouping of the operation `groups`, as JSON.
    #[serde(default)]
    pub grouping: String,
    /// What the values of a `matching` hold.
    #[serde(default)]
    pub term: String,
    /// How many records a `facet` or a `matching` counts; 0 for [`FACET_ROWS`].
    #[serde(default)]
    pub rows: u64,
}

/// A refusal as the suite reads it: `Refused Unique text`.
fn refused(refusal: &Refusal) -> String {
    let constraint = refusal.constraint.map(|constraint| format!("{constraint:?}"));
    let told = constraint.iter().chain(&refusal.fields).map(String::as_str);
    let told = told.chain(refusal.reason.as_ref().map(Text::key));
    std::iter::once("Refused").chain(told).collect::<Vec<_>>().join(" ")
}

/// Runs an operation on the records, whichever they are.
pub trait Ops: Send + Sync {
    fn run<'a>(&'a self, op: &'a Op, cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Value>>;
}

impl<T: CrudProvider<Row = Note, Filter = Filters> + Faceted + GroupedProvider> Ops for T {
    fn run<'a>(&'a self, op: &'a Op, cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move {
            let note = Note {
                id: op.key,
                text: op.text.clone(),
                rank: op.rank,
            };
            let mut filters = Filters::from(op.text.as_str());
            if !op.criteria.is_empty() {
                let criteria: Vec<(String, Criterion)> = serde_json::from_str(&op.criteria)
                    .map_err(|error| Error::new(ErrorKind::BadRequest, error.to_string()))?;
                for (key, criterion) in criteria {
                    filters.set(&key, Some(criterion));
                }
            }
            let written = |written: Written| match written {
                Written::Refused(refusal) => json!(refused(&refusal)),
                other => json!(format!("{other:?}")),
            };
            let saved = |saved: Saved<i64>| match saved {
                Saved::Inserted(id) => json!(id),
                Saved::Refused(refusal) => json!(refused(&refusal)),
                other => json!(format!("{other:?}")),
            };
            Ok(match op.op.as_str() {
                "count" => json!(self.count(&filters, cx).await?),
                "facet" | "matching" => {
                    let max = usize::try_from(op.count).unwrap_or(0);
                    let rows = match usize::try_from(op.rows).unwrap_or(0) {
                        0 => FACET_ROWS,
                        rows => rows,
                    };
                    let counts = if op.op == "facet" {
                        self.facet(&op.facet, &filters, max, rows, cx).await?
                    } else {
                        self.facet_matching(&op.facet, &filters, &op.term, max, rows, cx)
                            .await?
                    };
                    // A count of the first records only ends with `true`.
                    json!(
                        counts
                            .iter()
                            .map(|count| if count.more {
                                json!([count.value, count.label, count.count, true])
                            } else {
                                json!([count.value, count.label, count.count])
                            })
                            .collect::<Vec<_>>()
                    )
                }
                // The facets named in `facet`, from one reading; null when each is to be counted on its own.
                "facets" => {
                    let rows = match usize::try_from(op.rows).unwrap_or(0) {
                        0 => FACET_ROWS,
                        rows => rows,
                    };
                    let max = usize::try_from(op.count).unwrap_or(0);
                    let asked: Vec<FacetAsked<'_>> =
                        op.facet.split(',').map(|key| FacetAsked { key, max, rows }).collect();
                    let counts = self.facets_at_once(&asked, &filters, cx).await?;
                    json!(counts.map(|facets| {
                        facets
                            .iter()
                            .map(|counts| {
                                counts
                                    .iter()
                                    .map(|count| json!([count.value, count.label, count.count]))
                                    .collect::<Vec<_>>()
                            })
                            .collect::<Vec<_>>()
                    }))
                }
                "groups" => {
                    let grouping: Grouping = serde_json::from_str(&op.grouping)
                        .map_err(|error| Error::new(ErrorKind::BadRequest, error.to_string()))?;
                    json!(self.groups(&filters, &grouping, cx).await?)
                }
                "rows" => {
                    let sort = if op.down {
                        Sort::descending(op.sort.clone())
                    } else {
                        Sort::ascending(op.sort.clone())
                    };
                    let sort = (!op.sort.is_empty()).then_some(&sort);
                    let rows = self.rows(&Query::new(op.first, op.count, sort, &filters), cx).await?;
                    json!(rows.iter().map(|note| note.id).collect::<Vec<_>>())
                }
                "row" => json!(self.row(&op.key, cx).await?),
                "find" => json!(self.find(&op.key, cx).await?),
                "insert" => saved(self.save(&Note { id: 0, ..note }, None, cx).await?),
                "update" => saved(self.save(&note, Some(op.version), cx).await?),
                "delete" => written(self.delete(&op.key, op.version, cx).await?),
                other => return Err(Error::new(ErrorKind::BadRequest, format!("no operation `{other}`"))),
            })
        })
    }
}

/// The resource that runs an operation on the records in the request's extensions.
pub struct Run;

impl Resource for Run {
    type Params = Op;

    async fn respond(op: Op, cx: &ResourceContext<'_>) -> Result<Answer> {
        let records = cx
            .extension::<Arc<dyn Ops>>()
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the test adds the records"))?
            .clone();
        let page = cx.page_context();
        Answer::json(&records.run(&op, &page).await?)
    }
}

/// A tester of the records, for `user`, or nobody.
pub fn tester(records: &Arc<dyn Ops>, user: Option<i64>) -> Tester {
    let app = App::builder()
        .mount_resource::<Run>("/run")
        .mode(Mode::Development)
        .build();
    let tester = Tester::new(app).with_extension(records.clone());
    match user {
        Some(user) => tester.with_extension(User(user)),
        None => tester,
    }
}

/// Runs `op` with `tester`: its answer, which the test expects to be `200 OK`.
pub async fn run(tester: &mut Tester, op: Op) -> Value {
    let what = format!("{op:?}");
    let fetched = tester.fetch::<Run>(op).await;
    assert_eq!(fetched.status(), StatusCode::OK, "{what}: {}", fetched.text());
    fetched.json()
}

/// Inserts a note with `records`, for `user`: the answer's status and text, whatever they are.
#[allow(dead_code, reason = "only the tests on SQLite insert on their own")]
pub async fn insert_note(records: &Arc<dyn Ops>, user: i64, text: &str, rank: i64) -> (StatusCode, String) {
    let fetched = tester(records, Some(user)).fetch::<Run>(insert(text, rank)).await;
    (fetched.status(), fetched.text().to_owned())
}

/// Checks the criteria of dates and of yes or no on `events`: notes in a table with the columns `day`, a date, and
/// `done`, a boolean, filtered as `day` and `done`, which hold for the user 1 the notes
/// `(1, 2024-02-28, true)`, `(2, 2024-02-29 23:59:59 or 2024-02-29, false)`, `(3, 2024-03-01, true)` and
/// `(4, 2025-01-01, false)`. Whether the database counts several facets `at_once` is its own.
#[allow(dead_code, reason = "each test file runs the checks its database has")]
pub async fn check_kinds(events: Arc<dyn Ops>, at_once: bool) {
    let mut ana = tester(&events, Some(1));
    let day = |text| Date::parse(text);
    let dates = |from, to| Criterion::Dates(from, to);
    assert_eq!(
        run(&mut ana, filtered("", &[("day", dates(day("2024-02-29"), None))])).await,
        json!(3)
    );
    assert_eq!(
        run(&mut ana, filtered("", &[("day", dates(None, day("2024-02-29")))])).await,
        json!(2),
        "the last day whole"
    );
    assert_eq!(
        run(
            &mut ana,
            filtered("", &[("day", dates(day("2024-02-29"), day("2024-03-01")))])
        )
        .await,
        json!(2)
    );
    assert_eq!(
        run(&mut ana, filtered("", &[("done", Criterion::Is(true))])).await,
        json!(2)
    );
    assert_eq!(
        run(
            &mut ana,
            filtered(
                "",
                &[("done", Criterion::Is(false)), ("day", dates(day("2024-12-31"), None))]
            )
        )
        .await,
        json!(1)
    );
    assert_eq!(
        run(&mut ana, facet("done", &[], 10)).await,
        json!([["no", null, 2], ["yes", null, 2]]),
        "yes or no, whatever the database writes a boolean as"
    );
    assert_eq!(
        run(&mut ana, facet("done", &[("day", dates(day("2024-03-01"), None))], 10)).await,
        json!([["no", null, 1], ["yes", null, 1]])
    );
    // A date faceted by its period, newest first, a tick keeping the records of its periods (#899).
    assert_eq!(
        run(&mut ana, facet("year", &[], 10)).await,
        json!([["2025", null, 1], ["2024", null, 3]])
    );
    assert_eq!(
        run(&mut ana, facet("month", &[("done", Criterion::Is(false))], 10)).await,
        json!([["2025-01", null, 1], ["2024-02", null, 1]])
    );
    assert_eq!(
        run(&mut ana, facet("month", &[], 2)).await,
        json!([["2025-01", null, 1], ["2024-03", null, 1]]),
        "the newest, at most so many"
    );
    assert_eq!(
        run(&mut ana, filtered("", &[("year", Criterion::any_of(["2024"]))])).await,
        json!(3)
    );
    assert_eq!(
        run(
            &mut ana,
            filtered("", &[("month", Criterion::any_of(["2024-02", "2025-01"]))])
        )
        .await,
        json!(3),
        "the last moment of a month within it"
    );
    assert_eq!(
        run(
            &mut ana,
            filtered(
                "",
                &[
                    ("month", Criterion::any_of(["2024-03"])),
                    ("year", Criterion::any_of(["2024"]))
                ]
            )
        )
        .await,
        json!(1)
    );
    let matching = Op {
        op: "matching".to_owned(),
        term: "-02".to_owned(),
        ..facet("month", &[], 10)
    };
    assert_eq!(run(&mut ana, matching).await, json!([["2024-02", null, 2]]));
    // Several facets counted from one reading of the rows a filter keeps, as each on its own (#1804).
    let kept = [("day", dates(day("2024-02-29"), None))];
    let together = |rows, criteria: &[(&str, Criterion)]| Op {
        op: "facets".to_owned(),
        rows,
        ..facet("done,year,month", criteria, 2)
    };
    let counted = run(&mut ana, together(0, &kept)).await;
    if at_once {
        let mut each = Vec::new();
        for key in ["done", "year", "month"] {
            each.push(run(&mut ana, facet(key, &kept, 2)).await);
        }
        assert_eq!(counted, json!(each));
        assert_eq!(counted[1], json!([["2025", null, 1], ["2024", null, 2]]));
    } else {
        assert_eq!(counted, Value::Null);
    }
    assert_eq!(
        run(&mut ana, together(2, &kept)).await,
        Value::Null,
        "more rows than a facet counts"
    );
    assert_eq!(
        run(&mut ana, together(0, &[])).await,
        Value::Null,
        "each facet of all the rows soon ends its own reading"
    );
    check_groups(&mut ana).await;
}

/// The groups of `grouping` of the rows `criteria` keep, for `ana`, as `(value, label, count, total)`.
async fn groups_of(
    ana: &mut Tester,
    grouping: &Grouping,
    criteria: &[(&str, Criterion)],
) -> (Vec<(Option<String>, Option<String>, u64, Option<f64>)>, Groups) {
    let op = Op {
        grouping: serde_json::to_string(grouping).expect("a grouping is JSON"),
        op: "groups".to_owned(),
        ..filtered("", criteria)
    };
    let groups: Groups = serde_json::from_value(run(ana, op).await).expect("groups are JSON");
    let shown = groups
        .groups
        .iter()
        .map(|group| (group.value.clone(), group.label.clone(), group.count, group.total))
        .collect();
    (shown, groups)
}

/// Checks the groups of the events of [`check_kinds`], whose ranks are 1 to 4.
async fn check_groups(ana: &mut Tester) {
    let some = |text: &str| Some(text.to_owned());
    let (months, groups) = groups_of(ana, &Grouping::new("day").period(Period::Month), &[]).await;
    assert_eq!(
        months,
        [
            (some("2024-02"), None, 2, None),
            (some("2024-03"), None, 1, None),
            (some("2025-01"), None, 1, None)
        ]
    );
    assert!(!groups.more);
    assert_eq!(
        groups.groups[0].criterion,
        Some(Criterion::Dates(Date::parse("2024-02-01"), Date::parse("2024-02-29")))
    );
    let latest = Grouping::new("day").period(Period::Year).most(1);
    let (years, groups) = groups_of(ana, &latest, &[]).await;
    assert_eq!(years, [(some("2025"), None, 1, None)], "the latest years");
    assert!(groups.more);
    let summed = Grouping::new("done").measure(Measure::Sum("rank".to_owned()));
    let (done, groups) = groups_of(ana, &summed, &[]).await;
    assert_eq!(
        done,
        [(some("false"), None, 2, Some(6.0)), (some("true"), None, 2, Some(4.0))],
        "by their sum, the largest first"
    );
    assert_eq!(groups.groups[0].criterion, Some(Criterion::Is(false)));
    let (_, groups) = groups_of(ana, &Grouping::new("done").sum("rank").sum("rank"), &[]).await;
    let sums: Vec<_> = groups
        .groups
        .iter()
        .map(|group| (group.count, group.sums.clone()))
        .collect();
    assert_eq!(
        sums,
        [(2, vec![Some(6.0)]), (2, vec![Some(4.0)])],
        "counted, and summed"
    );
    let averaged = Grouping::new("done").measure(Measure::Average("rank".to_owned()));
    let kept = [("day", Criterion::Dates(Date::parse("2024-03-01"), None))];
    let (done, _) = groups_of(ana, &averaged, &kept).await;
    assert_eq!(
        done,
        [(some("false"), None, 1, Some(4.0)), (some("true"), None, 1, Some(3.0))],
        "of the rows the filters keep"
    );
    let (texts, groups) = groups_of(ana, &Grouping::new("text"), &[]).await;
    assert_eq!(texts, [(some("e"), None, 4, None)]);
    assert_eq!(groups.groups[0].criterion, Some(Criterion::any_of(["e"])));
    let by_text = [("text", Criterion::any_of(["e"]))];
    assert_eq!(run(ana, filtered("", &by_text)).await, json!(4), "a text kept whole");
    for refused in [
        Grouping::new("nothing"),
        Grouping::new("day"),
        Grouping::new("done").period(Period::Month),
        Grouping::new("done").measure(Measure::Sum("text".to_owned())),
        Grouping::new("done").sum("text"),
    ] {
        let op = Op {
            grouping: serde_json::to_string(&refused).expect("a grouping is JSON"),
            ..op("groups")
        };
        let fetched = ana.fetch::<Run>(op).await;
        assert_eq!(fetched.status(), StatusCode::BAD_REQUEST, "{refused:?}");
    }
}

pub fn op(name: &str) -> Op {
    Op {
        op: name.to_owned(),
        count: 100,
        ..Op::default()
    }
}

pub fn insert(text: &str, rank: i64) -> Op {
    Op {
        text: text.to_owned(),
        rank,
        ..op("insert")
    }
}

fn count(text: &str) -> Op {
    Op {
        text: text.to_owned(),
        ..op("count")
    }
}

/// A count of the records `criteria` keep, with the text `text`.
fn filtered(text: &str, criteria: &[(&str, Criterion)]) -> Op {
    Op {
        criteria: serde_json::to_string(criteria).expect("criteria are JSON"),
        ..count(text)
    }
}

/// The counts of the values of the facet `key` among the records `criteria` keep, at most `max` of them.
fn facet(key: &str, criteria: &[(&str, Criterion)], max: u64) -> Op {
    Op {
        op: "facet".to_owned(),
        facet: key.to_owned(),
        count: max,
        ..filtered("", criteria)
    }
}

fn rows(sort: &str, down: bool) -> Op {
    Op {
        sort: sort.to_owned(),
        down,
        ..op("rows")
    }
}

pub fn keyed(name: &str, key: i64, version: u64) -> Op {
    Op {
        key,
        version,
        ..op(name)
    }
}

/// Checks `scoped`, the notes of an empty table kept to their owners, and `everyone`, the same notes without a scope.
pub async fn check(scoped: Arc<dyn Ops>, everyone: Arc<dyn Ops>) {
    let mut ana = tester(&scoped, Some(1));
    let mut bob = tester(&scoped, Some(2));

    // Inserts, each with the id the database gives it.
    assert_eq!(run(&mut ana, insert("pear", 3)).await, json!(1));
    assert_eq!(run(&mut ana, insert("apple", 1)).await, json!(2));
    assert_eq!(run(&mut ana, insert("plum", 2)).await, json!(3));
    assert_eq!(run(&mut ana, insert("Apple pie", 1)).await, json!(4));
    assert_eq!(run(&mut bob, insert("fig", 5)).await, json!(5));
    assert_eq!(run(&mut ana, insert("100% juice", 4)).await, json!(6));

    // Counts and searches, each user's alone, whatever the case.
    assert_eq!(run(&mut ana, count("")).await, json!(5));
    assert_eq!(run(&mut bob, count("")).await, json!(1));
    assert_eq!(
        run(&mut ana, count("  APP ")).await,
        json!(2),
        "trimmed, whatever the case"
    );
    assert_eq!(run(&mut ana, count("fig")).await, json!(0), "another user's");
    assert_eq!(run(&mut ana, count("%")).await, json!(1), "a % is a %");
    assert_eq!(run(&mut ana, count("_")).await, json!(0), "a _ is a _");
    assert_eq!(
        run(&mut ana, count("' OR 1=1 --")).await,
        json!(0),
        "a value, never SQL"
    );

    // Filters by column, with the search, every value bound.
    let whole = |n| Some(Number::Whole(n));
    let between = |from, to| Criterion::Between(from, to);
    assert_eq!(
        run(&mut ana, filtered("", &[("rank", between(whole(2), None))])).await,
        json!(3)
    );
    assert_eq!(
        run(&mut ana, filtered("", &[("rank", between(None, whole(2)))])).await,
        json!(3)
    );
    assert_eq!(
        run(&mut ana, filtered("", &[("rank", between(whole(2), whole(3)))])).await,
        json!(2)
    );
    let fraction = Criterion::Between(Some(Number::Fraction(1.5)), Some(Number::Fraction(3.5)));
    assert_eq!(run(&mut ana, filtered("", &[("rank", fraction)])).await, json!(2));
    assert_eq!(
        run(&mut ana, filtered("p", &[("rank", between(whole(2), None))])).await,
        json!(2),
        "the search and the criterion"
    );
    assert_eq!(
        run(
            &mut ana,
            filtered(
                "",
                &[
                    ("name", Criterion::contains("PLE")),
                    ("rank", between(whole(1), whole(1)))
                ]
            )
        )
        .await,
        json!(2)
    );
    assert_eq!(
        run(&mut ana, filtered("", &[("name", Criterion::contains("%"))])).await,
        json!(1)
    );
    let kinds = Criterion::any_of(["pear", "plum", "' OR 1=1 --", "fig"]);
    assert_eq!(
        run(&mut ana, filtered("", &[("kind", kinds)])).await,
        json!(2),
        "values, another user's left out"
    );
    assert_eq!(
        run(&mut ana, filtered("", &[("kind", Criterion::AnyOf(Vec::new()))])).await,
        json!(0)
    );
    assert_eq!(
        run(&mut ana, filtered("", &[("same", Criterion::refers("3"))])).await,
        json!(1)
    );
    assert_eq!(
        run(&mut ana, filtered("", &[("same", Criterion::any_of(["3", "4", "5"]))])).await,
        json!(2),
        "one of several references"
    );

    // Facets: the values of a column among the records the other criteria keep, held most first, each counted.
    assert_eq!(
        run(&mut ana, facet("ranks", &[], 100)).await,
        json!([["1", null, 2], ["2", null, 1], ["3", null, 1], ["4", null, 1]])
    );
    assert_eq!(
        run(&mut ana, facet("ranks", &[("name", Criterion::contains("p"))], 2)).await,
        json!([["1", null, 2], ["2", null, 1]]),
        "under the criteria, at most so many"
    );
    // On a large table (#900): the first records only, and one more, each count at least what it says.
    let capped = |rows: u64, criteria: &[(&str, Criterion)]| Op {
        rows,
        ..facet("ranks", criteria, 100)
    };
    let first = run(&mut ana, capped(2, &[])).await;
    let counted: Vec<(u64, bool)> = first
        .as_array()
        .into_iter()
        .flatten()
        .map(|count| (count[2].as_u64().unwrap_or(0), count.get(3) == Some(&json!(true))))
        .collect();
    assert_eq!(counted.iter().map(|(count, _)| count).sum::<u64>(), 3, "{first}");
    assert!(counted.iter().all(|(_, more)| *more), "{first}");
    assert_eq!(
        run(&mut ana, capped(4, &[("name", Criterion::contains("p"))])).await,
        json!([["1", null, 2], ["2", null, 1], ["3", null, 1]]),
        "no more records than counted: exact counts"
    );
    let mut searched = facet("kind", &[("ranks", Criterion::any_of(["1"]))], 100);
    searched.text = "pie".to_owned();
    assert_eq!(
        run(&mut ana, searched).await,
        json!([["Apple pie", null, 1]]),
        "under the search"
    );
    // The values that hold a term, as a facet's search box suggests them (#898): bound, its `%` and `_` as they are.
    let matching = |term: &str, criteria: &[(&str, Criterion)]| Op {
        op: "matching".to_owned(),
        term: term.to_owned(),
        ..facet("ranks", criteria, 100)
    };
    assert_eq!(run(&mut ana, matching("1", &[])).await, json!([["1", null, 2]]));
    assert_eq!(
        run(&mut ana, matching("", &[("name", Criterion::contains("p"))])).await,
        json!([["1", null, 2], ["2", null, 1], ["3", null, 1]]),
        "every value for no term, under the criteria"
    );
    for wild in ["%", "_", "' OR 1=1 --"] {
        assert_eq!(run(&mut ana, matching(wild, &[])).await, json!([]), "{wild}");
    }
    for wrong in ["rank", "owner"] {
        let fetched = ana.fetch::<Run>(facet(wrong, &[], 10)).await;
        assert_eq!(fetched.status(), StatusCode::BAD_REQUEST, "no facet of {wrong}");
    }
    for (wrong, criterion) in [("rank", Criterion::contains("1")), ("owner", Criterion::Is(true))] {
        let fetched = ana.fetch::<Run>(filtered("", &[(wrong, criterion)])).await;
        assert_eq!(fetched.status(), StatusCode::BAD_REQUEST, "{wrong}");
    }

    // Sorts, ties and pages in the order of the keys; a key the table does not name sorts by key.
    assert_eq!(run(&mut ana, rows("rank", false)).await, json!([2, 4, 3, 1, 6]));
    assert_eq!(run(&mut ana, rows("rank", true)).await, json!([6, 1, 3, 2, 4]));
    let mut page = rows("rank", false);
    page.first = 1;
    page.count = 2;
    assert_eq!(run(&mut ana, page).await, json!([4, 3]));
    assert_eq!(run(&mut ana, rows("owner", true)).await, json!([1, 2, 3, 4, 6]));
    assert_eq!(
        run(&mut ana, rows("rank; DROP TABLE note", true)).await,
        json!([1, 2, 3, 4, 6])
    );
    let mut found = rows("rank", true);
    found.text = "p".to_owned();
    assert_eq!(run(&mut ana, found).await, json!([1, 3, 2, 4]));

    // One record, with its version; another user's is not there.
    assert_eq!(
        run(&mut ana, keyed("find", 2, 0)).await,
        json!({ "record": { "id": 2, "text": "apple", "rank": 1 }, "version": 1 })
    );
    assert_eq!(
        run(&mut ana, keyed("row", 2, 0)).await,
        json!({ "id": 2, "text": "apple", "rank": 1 })
    );
    assert_eq!(run(&mut ana, keyed("find", 5, 0)).await, Value::Null);
    assert_eq!(run(&mut ana, keyed("row", 5, 0)).await, Value::Null);

    // An update at the version read writes, keeps the key and changes the version; one at an older version writes
    // nothing, nor does a delete at it.
    let mut apricot = keyed("update", 2, 1);
    apricot.text = "apricot".to_owned();
    apricot.rank = 7;
    assert_eq!(run(&mut ana, apricot.clone()).await, json!("Updated"));
    assert_eq!(
        run(&mut ana, keyed("find", 2, 0)).await,
        json!({ "record": { "id": 2, "text": "apricot", "rank": 7 }, "version": 2 })
    );
    let mut stale = keyed("update", 2, 1);
    stale.text = "apple".to_owned();
    assert_eq!(run(&mut ana, stale).await, json!("Stale"));
    assert_eq!(run(&mut ana, keyed("delete", 2, 1)).await, json!("Changed"));
    assert_eq!(
        run(&mut ana, keyed("find", 2, 0)).await,
        json!({ "record": { "id": 2, "text": "apricot", "rank": 7 }, "version": 2 })
    );

    // A delete at the version read deletes; then the record is gone, as one that never was.
    assert_eq!(run(&mut ana, keyed("delete", 2, 2)).await, json!("Done"));
    assert_eq!(run(&mut ana, keyed("find", 2, 0)).await, Value::Null);
    assert_eq!(run(&mut ana, keyed("update", 2, 2)).await, json!("Stale"));
    assert_eq!(run(&mut ana, keyed("delete", 2, 2)).await, json!("Gone"));
    assert_eq!(run(&mut ana, keyed("update", 99, 1)).await, json!("Stale"));
    assert_eq!(
        run(&mut ana, keyed("update", 1, u64::MAX)).await,
        json!("Stale"),
        "a version no record can have"
    );

    // Another user's record cannot be updated nor deleted, at its very version: the same answer as for none.
    let mut mine = keyed("update", 5, 1);
    mine.text = "mine now".to_owned();
    assert_eq!(run(&mut ana, mine).await, json!("Stale"));
    assert_eq!(run(&mut ana, keyed("delete", 5, 1)).await, json!("Gone"));
    assert_eq!(
        run(&mut bob, keyed("find", 5, 0)).await,
        json!({ "record": { "id": 5, "text": "fig", "rank": 5 }, "version": 1 }),
        "nothing was written"
    );

    // Without a user, the scope's value is an error, the request's.
    let mut nobody = tester(&scoped, None);
    let fetched = nobody.fetch::<Run>(count("")).await;
    assert_eq!(fetched.status(), StatusCode::FORBIDDEN);

    // Without a scope, every user sees every record.
    let mut anyone = tester(&everyone, None);
    assert_eq!(run(&mut anyone, count("")).await, json!(5));
    assert_eq!(run(&mut anyone, rows("rank", false)).await, json!([4, 3, 1, 6, 5]));
    assert_eq!(run(&mut anyone, keyed("delete", 5, 1)).await, json!("Done"));
    assert_eq!(run(&mut bob, count("")).await, json!(0));
}

/// The version a record of `records` is found at, for `tester`'s user.
async fn version_of(tester: &mut Tester, key: i64) -> u64 {
    let found = run(tester, keyed("find", key, 0)).await;
    found["version"]
        .as_u64()
        .expect("the record is there, with its version")
}

/// Checks `scoped`, the notes of an empty table without a version column (#866), kept to their owners.
pub async fn check_without_version(scoped: Arc<dyn Ops>) {
    let mut ana = tester(&scoped, Some(1));
    let mut bob = tester(&scoped, Some(2));
    assert_eq!(run(&mut ana, insert("pear", 3)).await, json!(1));
    assert_eq!(run(&mut bob, insert("fig", 5)).await, json!(2));
    assert_eq!(
        run(&mut ana, keyed("row", 1, 0)).await,
        json!({ "id": 1, "text": "pear", "rank": 3 })
    );
    let read = version_of(&mut ana, 1).await;
    assert_eq!(version_of(&mut ana, 1).await, read, "a version reads the same twice");

    // An update at the version read writes and changes the version; one at the older version writes nothing.
    let mut peach = keyed("update", 1, read);
    peach.text = "peach".to_owned();
    peach.rank = 3;
    assert_eq!(run(&mut ana, peach.clone()).await, json!("Updated"));
    let written = version_of(&mut ana, 1).await;
    assert_ne!(written, read);
    let mut stale = keyed("update", 1, read);
    stale.text = "plum".to_owned();
    assert_eq!(run(&mut ana, stale).await, json!("Stale"));
    assert_eq!(run(&mut ana, keyed("delete", 1, read)).await, json!("Changed"));
    assert_eq!(
        run(&mut ana, keyed("row", 1, 0)).await,
        json!({ "id": 1, "text": "peach", "rank": 3 })
    );

    // Another user's record cannot be updated nor deleted, at its very version.
    let theirs = version_of(&mut bob, 2).await;
    let mut mine = keyed("update", 2, theirs);
    mine.text = "mine now".to_owned();
    assert_eq!(run(&mut ana, mine).await, json!("Stale"));
    assert_eq!(run(&mut ana, keyed("delete", 2, theirs)).await, json!("Gone"));
    assert_eq!(version_of(&mut bob, 2).await, theirs, "nothing was written");

    // A delete at the version read deletes; then the record is gone.
    assert_eq!(run(&mut ana, keyed("delete", 1, written)).await, json!("Done"));
    assert_eq!(run(&mut ana, keyed("find", 1, 0)).await, Value::Null);
    assert_eq!(run(&mut ana, keyed("update", 1, written)).await, json!("Stale"));
    assert_eq!(run(&mut ana, keyed("delete", 1, written)).await, json!("Gone"));
}

/// Checks the writes the database refuses for their values (#1531), on `notes` without any, whose table refuses a rank
/// below 0 by a `CHECK`, a text written twice by a `UNIQUE`, and the text `refused` by a trigger, and whose note of the
/// text `kept` the row `reference` inserts refers to. The records name what the database does not: the constraints'
/// columns.
pub async fn check_refused(notes: Arc<dyn Ops>, reference: impl AsyncFnOnce(i64)) {
    let mut ana = tester(&notes, Some(1));
    let kept = run(&mut ana, insert("kept", 1)).await.as_i64().expect("a key");
    let other = run(&mut ana, insert("other", 1)).await.as_i64().expect("a key");
    reference(kept).await;
    for (text, rank, told) in [
        ("low", -1, "Refused Check rank"),
        ("kept", 1, "Refused Unique text"),
        ("refused", 1, "Refused"),
    ] {
        assert_eq!(run(&mut ana, insert(text, rank)).await, json!(told), "{text}");
    }
    for (text, rank, told) in [("other", -1, "Refused Check rank"), ("kept", 1, "Refused Unique text")] {
        let update = Op {
            text: text.to_owned(),
            rank,
            ..keyed("update", other, 1)
        };
        assert_eq!(run(&mut ana, update).await, json!(told), "{text}");
    }
    assert_eq!(run(&mut ana, keyed("delete", kept, 1)).await, json!("Refused"));
    assert_eq!(run(&mut ana, op("count")).await, json!(2), "nothing was written");
    assert_eq!(run(&mut ana, keyed("delete", other, 1)).await, json!("Done"));
}

/// Checks a reference to no row, on `notes` whose rank refers to the row 1 of another table: refused as `told`.
pub async fn check_reference(notes: Arc<dyn Ops>, told: &str) {
    let mut ana = tester(&notes, Some(1));
    let kept = run(&mut ana, insert("kept", 1)).await.as_i64().expect("a key");
    assert_eq!(run(&mut ana, insert("lost", 2)).await, json!(told));
    let update = Op {
        text: "kept".to_owned(),
        rank: 2,
        ..keyed("update", kept, 1)
    };
    assert_eq!(run(&mut ana, update).await, json!(told));
}
