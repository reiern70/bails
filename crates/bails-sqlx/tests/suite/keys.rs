//! The suite of the records whose keys the database does not give (#867), on every database: `tests/records.rs` runs
//! it on SQLite, and `tests/containers.rs` on PostgreSQL. A currency's key is the code the user types; a film's cast
//! is keyed by its actor and its film, a key of two columns, in a table without a version. A price reads the name of
//! its currency, the label of a reference, with a join (#887), and is searched by it (#1828). A code is keyed by one
//! column of a type other than an integer or a text: a UUID, a date, or a value in a `SingleKey` (#911).

use std::marker::PhantomData;
use std::sync::Arc;

use bails::data::facet::FACET_ROWS;
use bails::data::{
    CrudProvider, Faceted, Filters, GroupedProvider, Grouping, Identifiable, Query, Saved, Sort, Written,
};
use bails::{Answer, App, BoxFuture, Error, ErrorKind, Mode, PageContext, Resource, ResourceContext, Result};
use bails_sqlx::records::CompositeKey;
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The table of currencies: `code` the key, written by the insert.
pub const CURRENCY: &str = "CREATE TABLE currency (code TEXT PRIMARY KEY, version BIGINT NOT NULL, name TEXT NOT NULL)";

/// The table of a film's cast: `(actor_id, film_id)` the key, no version.
pub const FILM_ACTOR: &str = "CREATE TABLE film_actor (actor_id INTEGER NOT NULL, film_id INTEGER NOT NULL, \
                              role TEXT NOT NULL, PRIMARY KEY (actor_id, film_id))";

/// The table of prices: `code` the key, `currency` the code of a currency or none.
pub const PRICE: &str =
    "CREATE TABLE price (code TEXT PRIMARY KEY, version BIGINT NOT NULL, currency TEXT, amount BIGINT NOT NULL)";

/// The currencies a price refers to.
pub const CURRENCIES: &str =
    "INSERT INTO currency (code, version, name) VALUES ('EUR', 1, 'Euro'), ('USD', 1, 'Dollar'), ('CHF', 1, 'Franc')";

/// A currency, whose key is its code.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Currency {
    pub code: String,
    pub name: String,
}

impl Identifiable for Currency {
    type Id = String;

    fn id(&self) -> Option<String> {
        (!self.code.is_empty()).then(|| self.code.clone())
    }
}

/// An actor's role in a film.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cast {
    pub actor_id: i32,
    pub film_id: i32,
    pub role: String,
}

impl Identifiable for Cast {
    type Id = CompositeKey<(i32, i32)>;

    fn id(&self) -> Option<Self::Id> {
        Some(CompositeKey((self.actor_id, self.film_id)))
    }
}

/// A price, with the name of its currency, which it reads and never writes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Price {
    pub code: String,
    pub currency: Option<String>,
    pub currency_name: Option<String>,
    pub amount: i64,
}

impl Identifiable for Price {
    type Id = String;

    fn id(&self) -> Option<String> {
        (!self.code.is_empty()).then(|| self.code.clone())
    }
}

/// The table of codes: `code` the key, written by the insert, of the type `{key}`.
pub fn code_table(key: &str) -> String {
    format!("CREATE TABLE code (code {key} PRIMARY KEY, version BIGINT NOT NULL, name TEXT NOT NULL)")
}

/// A code, whose key `K` it holds as its text.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(bound = "")]
pub struct Coded<K> {
    pub code: String,
    pub name: String,
    #[serde(skip)]
    pub key: PhantomData<K>,
}

impl<K> Identifiable for Coded<K>
where
    K: Clone + Eq + std::hash::Hash + std::fmt::Display + std::str::FromStr + Send + Sync + 'static,
{
    type Id = K;

    fn id(&self) -> Option<K> {
        self.code.parse().ok()
    }
}

/// An operation on the currencies or the cast, the parameters of the resource [`Run`].
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Op {
    pub op: String,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub version: Option<u64>,
    #[serde(default)]
    pub text: String,
}

/// Runs an operation on records, whichever they are.
pub trait Ops: Send + Sync {
    fn run<'a>(&'a self, op: &'a Op, cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Value>>;
}

/// The currencies of a provider.
pub struct Currencies<T>(pub T);

/// The cast of a provider.
pub struct Casts<T>(pub T);

/// The prices of a provider.
pub struct Prices<T>(pub T);

/// The codes of a provider.
pub struct Codes<T>(pub T);

fn parsed<K: std::str::FromStr>(key: &str) -> Result<K> {
    key.parse()
        .map_err(|_| Error::new(ErrorKind::BadRequest, format!("`{key}` is not a key")))
}

/// Runs `op` on `records`, whose new record from `op` is `record`.
async fn run<T, R>(records: &T, op: &Op, record: Option<R>, cx: &PageContext<'_>) -> Result<Value>
where
    T: CrudProvider<Row = R, Filter = Filters>,
    R: Identifiable + Serialize,
    R::Id: std::fmt::Debug,
{
    let saved = |saved: Saved<R::Id>| match saved {
        Saved::Inserted(id) => json!(id.to_string()),
        other => json!(format!("{other:?}")),
    };
    let written = |written: Written| match written {
        Written::Refused(_) => json!("Refused"),
        other => json!(format!("{other:?}")),
    };
    Ok(match op.op.as_str() {
        "count" => json!(records.count(&Filters::from(op.text.as_str()), cx).await?),
        // The keys of the rows, or the rows whole, past the first `version`.
        "rows" | "records" => {
            let sort = Sort::ascending(op.key.clone());
            let sort = (!op.key.is_empty()).then_some(&sort);
            let rows = records
                .rows(
                    &Query::new(op.version.unwrap_or(0), 100, sort, &Filters::from(op.text.as_str())),
                    cx,
                )
                .await?;
            if op.op == "records" {
                return Ok(json!(rows));
            }
            json!(
                rows.iter()
                    .map(|row| row.id().map(|id| id.to_string()))
                    .collect::<Vec<_>>()
            )
        }
        "find" => json!(records.find(&parsed(&op.key)?, cx).await?),
        "save" => saved(
            records
                .save(&record.unwrap_or_else(|| unreachable!()), op.version, cx)
                .await?,
        ),
        "delete" => written(
            records
                .delete(&parsed(&op.key)?, op.version.unwrap_or_default(), cx)
                .await?,
        ),
        other => return Err(Error::new(ErrorKind::BadRequest, format!("no operation `{other}`"))),
    })
}

impl<T: CrudProvider<Row = Currency, Filter = Filters>> Ops for Currencies<T> {
    fn run<'a>(&'a self, op: &'a Op, cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Value>> {
        let currency = Currency {
            code: op.key.clone(),
            name: op.text.clone(),
        };
        Box::pin(run(&self.0, op, Some(currency), cx))
    }
}

impl<T: CrudProvider<Row = Cast, Filter = Filters>> Ops for Casts<T> {
    fn run<'a>(&'a self, op: &'a Op, cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move {
            let cast = match op.op.as_str() {
                "save" => {
                    let CompositeKey((actor_id, film_id)) = parsed(&op.key)?;
                    Some(Cast {
                        actor_id,
                        film_id,
                        role: op.text.clone(),
                    })
                }
                _ => None,
            };
            run(&self.0, op, cast, cx).await
        })
    }
}

impl<T: CrudProvider<Row = Price, Filter = Filters> + Faceted + GroupedProvider> Ops for Prices<T> {
    fn run<'a>(&'a self, op: &'a Op, cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Value>> {
        if op.op == "facet" || op.op == "matching" {
            return Box::pin(async move {
                let counts = if op.op == "facet" {
                    self.0
                        .facet(&op.key, &Filters::from(op.text.as_str()), 10, FACET_ROWS, cx)
                        .await?
                } else {
                    self.0
                        .facet_matching(&op.key, &Filters::default(), &op.text, 10, FACET_ROWS, cx)
                        .await?
                };
                Ok(json!(
                    counts
                        .iter()
                        .map(|count| json!([count.value, count.label, count.count]))
                        .collect::<Vec<_>>()
                ))
            });
        }
        if op.op == "groups" {
            return Box::pin(async move {
                let groups = self.0.groups(&Filters::default(), &Grouping::new(&op.key), cx).await?;
                let groups = groups.groups.iter();
                Ok(json!(
                    groups
                        .map(|group| json!([group.value, group.label, group.count]))
                        .collect::<Vec<_>>()
                ))
            });
        }
        let (currency, amount) = op.text.split_once(' ').unwrap_or((&op.text, "0"));
        let price = Price {
            code: op.key.clone(),
            currency: (!currency.is_empty()).then(|| currency.to_owned()),
            currency_name: Some("never written".to_owned()),
            amount: amount.parse().unwrap_or_default(),
        };
        Box::pin(run(&self.0, op, Some(price), cx))
    }
}

impl<T, K> Ops for Codes<T>
where
    T: CrudProvider<Row = Coded<K>, Filter = Filters>,
    Coded<K>: Identifiable<Id = K>,
    K: Clone + Eq + std::hash::Hash + std::fmt::Display + std::fmt::Debug + std::str::FromStr + Send + Sync + 'static,
{
    fn run<'a>(&'a self, op: &'a Op, cx: &'a PageContext<'a>) -> BoxFuture<'a, Result<Value>> {
        let code = Coded {
            code: op.key.clone(),
            name: op.text.clone(),
            key: PhantomData,
        };
        Box::pin(run(&self.0, op, Some(code), cx))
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

/// A tester of `records`.
fn tester(records: Arc<dyn Ops>) -> Tester {
    let app = App::builder()
        .mount_resource::<Run>("/run")
        .mode(Mode::Development)
        .build();
    Tester::new(app).with_extension(records)
}

fn op(op: &str, key: &str, version: Option<u64>, text: &str) -> Op {
    Op {
        op: op.to_owned(),
        key: key.to_owned(),
        version,
        text: text.to_owned(),
    }
}

/// Runs `op`: its status and its answer, `null` when it failed.
async fn fetch(tester: &mut Tester, op: Op) -> (StatusCode, Value) {
    let fetched = tester.fetch::<Run>(op).await;
    let status = fetched.status();
    (
        status,
        if status == StatusCode::OK {
            fetched.json()
        } else {
            Value::Null
        },
    )
}

/// Runs `op`, which the test expects to be `200 OK`: its answer.
async fn ok(tester: &mut Tester, op: Op) -> Value {
    let what = format!("{op:?}");
    let (status, value) = fetch(tester, op).await;
    assert_eq!(status, StatusCode::OK, "{what}");
    value
}

/// The version of the record `key` finds.
async fn version_of(tester: &mut Tester, key: &str) -> Option<u64> {
    ok(tester, op("find", key, None, "")).await["version"].as_u64()
}

/// The currencies' keys are the codes the inserts write.
pub async fn check_written(currencies: Arc<dyn Ops>) {
    let mut t = tester(currencies);
    for (code, name) in [("USD", "Dollar"), ("EUR", "Euro"), ("CHF", "Franc")] {
        assert_eq!(ok(&mut t, op("save", code, None, name)).await, json!(code));
    }
    assert_eq!(ok(&mut t, op("rows", "", None, "")).await, json!(["CHF", "EUR", "USD"]));
    assert_eq!(
        ok(&mut t, op("save", "EUR", None, "Euro again")).await,
        json!("Taken"),
        "a key taken is told apart (#920)"
    );
    assert_eq!(
        ok(&mut t, op("save", "GBP", None, "Pound")).await,
        json!("GBP"),
        "the insert after it goes on"
    );
    let (status, _) = fetch(&mut t, op("save", "", None, "Nothing")).await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a record without its key is not inserted"
    );
    assert_eq!(ok(&mut t, op("count", "", None, "")).await, json!(4));

    let found = ok(&mut t, op("find", "EUR", None, "")).await;
    assert_eq!(found["record"], json!({"code": "EUR", "name": "Euro"}));
    let version = found["version"].as_u64();
    assert_eq!(
        ok(&mut t, op("save", "EUR", version, "Euro (EU)")).await,
        json!("Updated")
    );
    assert_eq!(
        ok(&mut t, op("save", "EUR", version, "Euro, stale")).await,
        json!("Stale")
    );
    assert_eq!(
        ok(&mut t, op("find", "EUR", None, "")).await["record"]["name"],
        json!("Euro (EU)")
    );

    let version = version_of(&mut t, "USD").await;
    assert_eq!(ok(&mut t, op("delete", "USD", version, "")).await, json!("Done"));
    assert_eq!(ok(&mut t, op("find", "USD", None, "")).await, Value::Null);
    assert_eq!(ok(&mut t, op("delete", "USD", version, "")).await, json!("Gone"));
    assert_eq!(ok(&mut t, op("rows", "", None, "")).await, json!(["CHF", "EUR", "GBP"]));
}

/// The prices read the names of their currencies, sort by them, and never write them.
pub async fn check_labels(prices: Arc<dyn Ops>) {
    let mut t = tester(prices);
    for (code, text) in [("tea", "USD 3"), ("cake", "EUR 5"), ("free", " 0"), ("odd", "XXX 7")] {
        assert_eq!(ok(&mut t, op("save", code, None, text)).await, json!(code));
    }
    let found = ok(&mut t, op("find", "cake", None, "")).await;
    assert_eq!(
        found["record"],
        json!({"code": "cake", "currency": "EUR", "currency_name": "Euro", "amount": 5})
    );
    for (code, name) in [("tea", json!("Dollar")), ("free", Value::Null), ("odd", Value::Null)] {
        assert_eq!(
            ok(&mut t, op("find", code, None, "")).await["record"]["currency_name"],
            name,
            "{code}"
        );
    }

    let version = found["version"].as_u64();
    assert_eq!(ok(&mut t, op("save", "cake", version, "CHF 6")).await, json!("Updated"));
    assert_eq!(
        ok(&mut t, op("find", "cake", None, "")).await["record"]["currency_name"],
        json!("Franc"),
        "the label follows the reference"
    );

    // Where the prices without a name go is the database's: SQLite puts them first, PostgreSQL last.
    let rows = ok(&mut t, op("rows", "currency", None, "")).await;
    let named: Vec<&str> = rows
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|code| ["tea", "cake"].contains(code))
        .collect();
    assert_eq!(named, ["tea", "cake"], "sorted by the name of the currency: {rows}");
    assert_eq!(ok(&mut t, op("count", "", None, "")).await, json!(4));

    // The search looks in the names (#1828), and not in the codes, which the table does not search.
    assert_eq!(ok(&mut t, op("rows", "", None, "FRAN")).await, json!(["cake"]));
    assert_eq!(
        ok(&mut t, op("rows", "currency", None, "a")).await,
        json!(["tea", "cake"]),
        "sorted by the name searched"
    );
    assert_eq!(ok(&mut t, op("count", "", None, "a")).await, json!(2));
    assert_eq!(ok(&mut t, op("count", "", None, "usd")).await, json!(0));

    // The names are read of a page's rows alone, past those it skips, whatever its order (#1802).
    let past = ok(&mut t, op("records", "", Some(2), "")).await;
    assert_eq!(
        past,
        json!([
            {"code": "odd", "currency": "XXX", "currency_name": null, "amount": 7},
            {"code": "tea", "currency": "USD", "currency_name": "Dollar", "amount": 3}
        ])
    );
    let sorted = ok(&mut t, op("records", "currency", None, "")).await;
    let past = ok(&mut t, op("records", "currency", Some(1), "")).await;
    assert_eq!(sorted.as_array().unwrap()[1..], *past.as_array().unwrap());
    let franc = json!({"code": "cake", "currency": "CHF", "currency_name": "Franc", "amount": 6});
    assert!(sorted.as_array().unwrap().contains(&franc), "{sorted}");
    let groups = ok(&mut t, op("groups", "currency", None, "")).await;
    let mut groups = groups.as_array().unwrap().clone();
    // Where the prices of no currency go is the database's.
    groups.sort_by_key(ToString::to_string);
    assert_eq!(
        json!(groups),
        json!([
            ["CHF", "Franc", 1],
            ["USD", "Dollar", 1],
            ["XXX", null, 1],
            [null, null, 1]
        ])
    );

    // A facet of the reference: each currency with its name, read in the same query; none without a currency.
    assert_eq!(
        ok(&mut t, op("facet", "currency", None, "")).await,
        json!([["CHF", "Franc", 1], ["USD", "Dollar", 1], ["XXX", null, 1]])
    );
    // Those whose value or reference's name holds a term, regardless of case (#898).
    assert_eq!(
        ok(&mut t, op("matching", "currency", None, "FRAN")).await,
        json!([["CHF", "Franc", 1]])
    );
    assert_eq!(
        ok(&mut t, op("matching", "currency", None, "us")).await,
        json!([["USD", "Dollar", 1]])
    );
    assert_eq!(ok(&mut t, op("matching", "currency", None, "%")).await, json!([]));
}

/// The prices [`check_labels`] saved, whose request may not read the currencies, have no name of one (#1659), not in a
/// record, nor in a facet, nor by what a search of the facet's values finds.
pub async fn check_unread_labels(prices: Arc<dyn Ops>) {
    let mut t = tester(prices);
    assert_eq!(
        ok(&mut t, op("find", "tea", None, "")).await["record"],
        json!({"code": "tea", "currency": "USD", "currency_name": null, "amount": 3})
    );
    assert_eq!(
        ok(&mut t, op("rows", "currency", None, "")).await,
        json!(["cake", "free", "odd", "tea"]),
        "the order tells nothing of the names: it is the key's"
    );
    assert_eq!(
        ok(&mut t, op("facet", "currency", None, "")).await,
        json!([["CHF", null, 1], ["USD", null, 1], ["XXX", null, 1]])
    );
    assert_eq!(
        ok(&mut t, op("rows", "", None, "FRAN")).await,
        json!([]),
        "the search looks in no name"
    );
    let groups = ok(&mut t, op("groups", "currency", None, "")).await;
    let mut labels = groups.as_array().unwrap().iter().map(|group| &group[1]);
    assert!(labels.all(Value::is_null), "{groups}");
    assert_eq!(ok(&mut t, op("matching", "currency", None, "FRAN")).await, json!([]));
    assert_eq!(
        ok(&mut t, op("matching", "currency", None, "us")).await,
        json!([["USD", null, 1]])
    );
}

/// Every statement on the cast matches both its key's columns.
pub async fn check_composite(cast: Arc<dyn Ops>) {
    let mut t = tester(cast);
    for (key, role) in [("2,10", "Sidekick"), ("1,20", "Villain"), ("1,10", "Hero")] {
        assert_eq!(ok(&mut t, op("save", key, None, role)).await, json!(key));
    }
    assert_eq!(
        ok(&mut t, op("rows", "", None, "")).await,
        json!(["1,10", "1,20", "2,10"])
    );
    assert_eq!(
        ok(&mut t, op("save", "1,20", None, "Twin")).await,
        json!("Taken"),
        "a key taken (#920)"
    );

    let found = ok(&mut t, op("find", "1,20", None, "")).await;
    assert_eq!(
        found["record"],
        json!({"actor_id": 1, "film_id": 20, "role": "Villain"})
    );
    let version = found["version"].as_u64();
    assert_eq!(
        ok(&mut t, op("save", "1,20", version, "Mentor")).await,
        json!("Updated")
    );
    assert_eq!(ok(&mut t, op("save", "1,20", version, "Stale")).await, json!("Stale"));
    for (key, role) in [("1,10", "Hero"), ("1,20", "Mentor"), ("2,10", "Sidekick")] {
        assert_eq!(
            ok(&mut t, op("find", key, None, "")).await["record"]["role"],
            json!(role),
            "{key}"
        );
    }

    assert_eq!(ok(&mut t, op("delete", "1,10", version, "")).await, json!("Changed"));
    let version = version_of(&mut t, "1,10").await;
    assert_eq!(ok(&mut t, op("delete", "1,10", version, "")).await, json!("Done"));
    assert_eq!(ok(&mut t, op("delete", "1,10", version, "")).await, json!("Gone"));
    assert_eq!(ok(&mut t, op("rows", "", None, "")).await, json!(["1,20", "2,10"]));
    assert_eq!(ok(&mut t, op("find", "3,10", None, "")).await, Value::Null);
    let (status, _) = fetch(&mut t, op("find", "1,x", None, "")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "a key that does not parse");
}

/// The codes, keyed by `keys` in their order, are written, found, changed and deleted by their keys' texts.
pub async fn check_single(codes: Arc<dyn Ops>, keys: [&str; 3]) {
    let mut t = tester(codes);
    for key in keys.iter().rev() {
        assert_eq!(ok(&mut t, op("save", key, None, "first")).await, json!(key));
    }
    assert_eq!(ok(&mut t, op("rows", "", None, "")).await, json!(keys));
    let [first, second, third] = keys;
    let found = ok(&mut t, op("find", second, None, "")).await;
    assert_eq!(found["record"], json!({"code": second, "name": "first"}));
    let version = found["version"].as_u64();
    assert_eq!(ok(&mut t, op("save", second, version, "again")).await, json!("Updated"));
    assert_eq!(
        ok(&mut t, op("find", second, None, "")).await["record"]["name"],
        json!("again")
    );
    let version = version_of(&mut t, first).await;
    assert_eq!(ok(&mut t, op("delete", first, version, "")).await, json!("Done"));
    assert_eq!(ok(&mut t, op("find", first, None, "")).await, Value::Null);
    assert_eq!(ok(&mut t, op("rows", "", None, "")).await, json!([second, third]));
    let (status, _) = fetch(&mut t, op("find", "not a key", None, "")).await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a text that is not a key is the request's error"
    );
}

/// The prices of a search, `prices` searched in their code, are the same whether few or many hold its text (#1803): 1,500
/// of them, `c0001` to `c1500`, of the currency of their number, the dollar for the odd ones and the euro for the even.
#[allow(dead_code, reason = "only PostgreSQL finds the rows first")]
pub async fn check_searched(prices: Arc<dyn Ops>) {
    let mut t = tester(prices);
    let first = |records: &Value| (records[0]["code"].clone(), records[0]["currency_name"].clone());
    // Few: c0100 to c0199.
    assert_eq!(ok(&mut t, op("count", "", None, "c01")).await, json!(100));
    let few = ok(&mut t, op("records", "", Some(98), "c01")).await;
    assert_eq!(few.as_array().unwrap().len(), 2);
    assert_eq!(first(&few), (json!("c0198"), json!("Euro")));
    let sorted = ok(&mut t, op("records", "currency", Some(49), "c01")).await;
    assert_eq!(
        first(&sorted),
        (json!("c0199"), json!("Dollar")),
        "the dollars, then the euros"
    );
    assert_eq!(
        ok(&mut t, op("rows", "", Some(100), "c01")).await,
        json!([]),
        "past the last"
    );
    // More than are found first for the first page.
    for sort in ["", "currency"] {
        let many = ok(&mut t, op("records", sort, None, "c")).await;
        assert_eq!(many.as_array().unwrap().len(), 100);
        assert_eq!(first(&many), (json!("c0001"), json!("Dollar")));
    }
    // As many, on a page as far as they are found first.
    let many = ok(&mut t, op("records", "", Some(1498), "c")).await;
    assert_eq!(many.as_array().unwrap().len(), 2);
    assert_eq!(first(&many), (json!("c1499"), json!("Dollar")));
    let sorted = ok(&mut t, op("records", "currency", Some(750), "c")).await;
    assert_eq!(first(&sorted), (json!("c0002"), json!("Euro")));
}
