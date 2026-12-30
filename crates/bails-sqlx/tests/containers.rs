//! The database store on PostgreSQL, MySQL and MariaDB, each in Docker through testcontainers (#15), and the records
//! in a table of each (#155, #1253), and the saved views of lists in each (#903).
//!
//! They need Docker, so they run only with the feature `containers`, and not in CI:
//! `cargo test -p bails-sqlx --features containers,sqlite --test containers`.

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

#[path = "suite/views.rs"]
mod views;

use std::sync::Arc;
use std::time::Duration;

use bails::data::Constraint;
use bails::data::group::Period;
use bails::session::{Forgotten, SessionStore};
use bails::state::{BackingLimits, InstanceId, RenderKey, SessionId, Spend, SpentId, SpentSet, StateKey, StateStore};
use bails_sqlx::records::{
    AuditEntry, Condition, Filtered, Join, PLACE, SqlCrud, SqlList, Table, TableRecord, Values, audit_log_table,
    create_audit_log,
};
use bails_sqlx::sqlx::mysql::{MySqlPool, MySqlPoolOptions, MySqlRow};
use bails_sqlx::sqlx::postgres::PgPoolOptions;
use bails_sqlx::sqlx::postgres::PgRow;
use bails_sqlx::sqlx::{self, FromRow, Row};
use bails_sqlx::views::{ViewTable, create_saved_views, saved_view_table};
use bails_sqlx::{
    DatabaseBacking, DatabaseStore, DatabaseStoreLimits, Dialect, MySql, MySqlBacking, MySqlStore, PostgresBacking,
    PostgresStore, SqlResultExt, TimeSpan,
};
use bails_test::backings::{BackingSuite, backed_store_suite, restart};
use bails_test::stores::{SessionIdSuite, SessionStoreSuite, SpentSetSuite, StoreSuite};
use bytes::Bytes;
use testcontainers_modules::mariadb::Mariadb;
use testcontainers_modules::mysql::Mysql;
use testcontainers_modules::postgres::Postgres;
use testcontainers_modules::testcontainers::ImageExt;
use testcontainers_modules::testcontainers::runners::AsyncRunner;

use suite::{Note, Ops, owner};

const HOUR: Duration = Duration::from_secs(3600);

#[tokio::test]
async fn the_postgres_store_passes_the_store_suite() {
    let container = Postgres::default()
        .with_tag("17-alpine")
        .start()
        .await
        .expect("PostgreSQL starts");
    let port = container.get_host_port_ipv4(5432).await.unwrap();
    let url = format!("postgres://postgres:postgres@127.0.0.1:{port}/postgres");
    let pool = || async {
        PgPoolOptions::new()
            .max_connections(8)
            .connect(&url)
            .await
            .expect("PostgreSQL answers")
    };

    check(PostgresStore::new(pool().await), PostgresStore::new(pool().await)).await;
    let old = pool().await;
    upgrade(&old, "").await;
    takes_an_old_render(PostgresStore::new(old).render_table("old_render")).await;
}

#[tokio::test]
async fn the_mysql_store_passes_the_store_suite() {
    let container = Mysql::default().with_tag("8.4").start().await.expect("MySQL starts");
    let port = container.get_host_port_ipv4(3306).await.unwrap();
    let url = format!("mysql://root@127.0.0.1:{port}/test");
    let pool = || async {
        MySqlPoolOptions::new()
            .max_connections(8)
            .connect(&url)
            .await
            .expect("MySQL answers")
    };

    check(MySqlStore::new(pool().await), MySqlStore::new(pool().await)).await;
    let old = pool().await;
    upgrade(&old, ", INDEX old_render_expires_at (expires_at)").await;
    takes_an_old_render(MySqlStore::new(old).render_table("old_render")).await;
}

#[tokio::test]
async fn the_mysql_store_passes_the_store_suite_on_mariadb() {
    let container = Mariadb::default()
        .with_tag("11.4")
        .start()
        .await
        .expect("MariaDB starts");
    let port = container.get_host_port_ipv4(3306).await.unwrap();
    let url = format!("mysql://root@127.0.0.1:{port}/test");
    let pool = || async {
        MySqlPoolOptions::new()
            .max_connections(8)
            .connect(&url)
            .await
            .expect("MariaDB answers")
    };

    check(MySqlStore::new(pool().await), MySqlStore::new(pool().await)).await;
    let old = pool().await;
    upgrade(&old, ", INDEX old_render_expires_at (expires_at)").await;
    takes_an_old_render(MySqlStore::new(old).render_table("old_render")).await;
}

#[tokio::test]
async fn the_postgres_backing_passes_the_backing_suite() {
    let container = Postgres::default()
        .with_tag("17-alpine")
        .start()
        .await
        .expect("PostgreSQL starts");
    let port = container.get_host_port_ipv4(5432).await.unwrap();
    let url = format!("postgres://postgres:postgres@127.0.0.1:{port}/postgres");

    check_backing(
        PostgresBacking::connect(&url).await.unwrap(),
        PostgresBacking::connect(&url).await.unwrap(),
    )
    .await;
}

#[tokio::test]
async fn the_mysql_backing_passes_the_backing_suite() {
    let container = Mysql::default().with_tag("8.4").start().await.expect("MySQL starts");
    let port = container.get_host_port_ipv4(3306).await.unwrap();
    let url = format!("mysql://root@127.0.0.1:{port}/test");

    check_backing(
        MySqlBacking::connect(&url).await.unwrap(),
        MySqlBacking::connect(&url).await.unwrap(),
    )
    .await;
}

#[tokio::test]
async fn the_mysql_backing_passes_the_backing_suite_on_mariadb() {
    let container = Mariadb::default()
        .with_tag("11.4")
        .start()
        .await
        .expect("MariaDB starts");
    let port = container.get_host_port_ipv4(3306).await.unwrap();
    let url = format!("mysql://root@127.0.0.1:{port}/test");

    check_backing(
        MySqlBacking::connect(&url).await.unwrap(),
        MySqlBacking::connect(&url).await.unwrap(),
    )
    .await;
}

/// The backing suite, the store suite on the memory store it backs, and a restart onto `other_server`.
async fn check_backing<D: Dialect>(backing: DatabaseBacking<D>, other_server: DatabaseBacking<D>) {
    backing.create_table().await.unwrap();
    let limits = BackingLimits {
        pages_per_session: 3,
        versions_per_page: 3,
    };
    BackingSuite::new(&backing.clone().limits(limits))
        .versions_per_page(limits.versions_per_page)
        .pages_per_session(limits.pages_per_session)
        .run()
        .await;
    backed_store_suite(backing.clone()).await;
    restart(backing, other_server).await;
}

/// The session of the render an older Bails spent in [`upgrade`].
const OLD_SESSION: &str = "0123456789abcdef0123456789abcdef";

/// The id of the render an older Bails spent in [`upgrade`], of version 7, made in 2026.
const OLD_RENDER: i64 = 0x19e7_0448_8000_0009;

/// Makes the renders' table `old_render` as a version of Bails before #390 made it, with `more` before its closing
/// parenthesis, spends a render there as such a server did, then adds the column `rendered` (#390).
async fn upgrade<E>(pool: E, more: &str)
where
    E: for<'e> sqlx::Executor<'e> + Copy,
{
    let statements = [
        format!(
            "CREATE TABLE old_render (session_id VARCHAR(64) NOT NULL, instance BIGINT NOT NULL, \
             render_id BIGINT NOT NULL, version BIGINT NOT NULL, expires_at BIGINT NOT NULL, kept BIGINT, \
             PRIMARY KEY (session_id, instance, render_id), UNIQUE (session_id, instance, version){more})"
        ),
        format!(
            "INSERT INTO old_render (session_id, instance, render_id, version, expires_at) \
             VALUES ('{OLD_SESSION}', 1, {OLD_RENDER}, 7, 99999999999999)"
        ),
        "ALTER TABLE old_render ADD COLUMN rendered BIGINT".to_owned(),
    ];
    for statement in statements {
        sqlx::raw_sql(sqlx::AssertSqlSafe(statement.as_str()))
            .execute(pool)
            .await
            .expect(&statement);
    }
}

/// The store, on the table [`upgrade`] made, takes the render an older Bails spent there as any version's, and spends
/// a new one with its version (#390).
async fn takes_an_old_render<D: Dialect>(store: DatabaseStore<D>) {
    store.create_table().await.unwrap();
    let render = |version, id: i64| RenderKey {
        session: SessionId::new(OLD_SESSION),
        instance: InstanceId(1),
        version,
        render: u64::from_ne_bytes(id.to_ne_bytes()),
    };
    for version in [3, 6] {
        assert!(
            matches!(
                store.spend(&render(version, OLD_RENDER), HOUR).await.unwrap(),
                Spend::Spent { version: 7, .. }
            ),
            "a render of version {version}"
        );
    }
    assert_eq!(
        store.spend(&render(6, OLD_RENDER + 1), HOUR).await.unwrap(),
        Spend::First { version: 8 }
    );
    assert!(matches!(
        store.spend(&render(9, OLD_RENDER + 1), HOUR).await.unwrap(),
        Spend::First { version: 10 }
    ));
}

/// The store suite with the default and with tight limits, the session store suite, the spent set's suite on two
/// servers, each on a pool of its own (#198), the cleanup and the sessions it took, and the cleanup of two servers at
/// once.
async fn check<D: Dialect>(store: DatabaseStore<D>, other_server: DatabaseStore<D>) {
    store.create_table().await.unwrap();
    store
        .create_table()
        .await
        .expect("creating the table again changes nothing");
    let limits = DatabaseStoreLimits::default();
    StoreSuite::new(&store)
        .keeps_versions()
        .versions_per_page(limits.versions_per_page)
        .pages_per_session(limits.pages_per_session)
        .run()
        .await;
    SessionStoreSuite::new(&store.sessions()).run().await;
    SessionStoreSuite::new(&store.sessions()).finding().await;
    SessionIdSuite::new(store.sessions()).run().await;
    SpentSetSuite::new(&store.spent_set())
        .other_server(&other_server.spent_set())
        .run()
        .await;

    let tight = other_server.table("tight_states").limits(DatabaseStoreLimits {
        pages_per_session: 2,
        versions_per_page: 2,
    });
    tight.create_table().await.unwrap();
    StoreSuite::new(&tight)
        .keeps_versions()
        .versions_per_page(2)
        .pages_per_session(2)
        .run()
        .await;

    let store = store.cleanup_batch(2);
    let session = SessionId::generate();
    for instance in 1..=5 {
        let key = StateKey {
            session: session.clone(),
            instance: InstanceId(instance),
            version: 1,
            tab: None,
        };
        store
            .save(&key, Bytes::from_static(b"old"), Duration::ZERO)
            .await
            .unwrap();
    }
    let expired: Vec<SessionId> = (0..3).map(|_| SessionId::generate()).collect();
    for id in &expired {
        store.sessions().save(id, Bytes::new(), Duration::ZERO).await.unwrap();
    }
    for _ in 0..2 {
        let mark = SpentId::new(SessionId::generate().as_str()).unwrap();
        assert!(store.spent_set().spend(&mark, Duration::ZERO).await.unwrap());
    }
    let deleted = store.clean_up().await.unwrap().expect("no one else cleans up");
    assert!(
        deleted >= 5 + 3 + 2,
        "the expired states of the suite, these five, three sessions and two marks: {deleted}"
    );
    // The session id suite's last session expired too.
    let told = store.sessions().take_expired(10).await.unwrap();
    let ours = told.iter().filter(|(id, _)| expired.contains(id)).count();
    assert_eq!(ours, 3, "the sessions the cleanup deleted are told (#181)");
    assert!(told.iter().all(|(_, why)| *why == Forgotten::Expired));
    assert_eq!(store.clean_up().await.unwrap(), Some(0), "the lease went back");

    let other_server = DatabaseStore::<D>::new(store.pool().clone());
    let (first, second) = tokio::join!(store.clean_up(), other_server.clean_up());
    let rounds = [first.unwrap(), second.unwrap()];
    assert!(rounds.contains(&Some(0)), "{rounds:?}");
}

impl FromRow<'_, PgRow> for Note {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            text: row.try_get("text")?,
            rank: row.try_get("rank")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Note {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values.add(self.text.as_str()).add(self.rank);
    }
}

#[tokio::test]
async fn the_records_in_a_table_of_postgres_pass_the_suite() {
    let container = Postgres::default()
        .with_tag("17-alpine")
        .start()
        .await
        .expect("PostgreSQL starts");
    let port = container.get_host_port_ipv4(5432).await.unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&format!("postgres://postgres:postgres@127.0.0.1:{port}/postgres"))
        .await
        .expect("PostgreSQL answers");
    sqlx::query(
        "CREATE TABLE note (id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY, version BIGINT NOT NULL, \
         owner BIGINT NOT NULL, text TEXT NOT NULL, rank BIGINT NOT NULL)",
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
    let scoped: SqlCrud<bails_sqlx::Postgres, Note> = SqlCrud::new(pool.clone(), table.clone()).scope("owner", owner);
    let everyone: SqlCrud<bails_sqlx::Postgres, Note> = SqlCrud::new(pool.clone(), table);
    let pool_events = pool;
    suite::check(Arc::new(scoped) as Arc<dyn Ops>, Arc::new(everyone)).await;

    sqlx::query(
        "CREATE TABLE event (id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY, version BIGINT NOT NULL, owner BIGINT NOT NULL, text TEXT NOT NULL, rank BIGINT NOT NULL, day TIMESTAMP NOT NULL, done BOOLEAN NOT NULL)",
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
        sqlx::query("INSERT INTO event (version, owner, text, rank, day, done) VALUES (1, 1, 'e', $1, CAST($2 AS TIMESTAMP), $3)")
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
    let events: SqlCrud<bails_sqlx::Postgres, Note> = SqlCrud::new(pool_events, events).scope("owner", owner);
    suite::check_kinds(Arc::new(events), true).await;
}

/// The suite on a table and columns whose names need quotes, in a schema (#910).
#[tokio::test]
async fn the_records_in_a_table_of_postgres_with_quoted_names_pass_the_suite() {
    let (_container, pool) = postgres("CREATE SCHEMA \"Sales\"").await;
    sqlx::query(
        "CREATE TABLE \"Sales\".\"Note\" (id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY, \
         \"Order\" BIGINT NOT NULL, \"user\" BIGINT NOT NULL, \"text\" TEXT NOT NULL, rank BIGINT NOT NULL)",
    )
    .execute(&pool)
    .await
    .expect("the table is created");
    let table = Table::new(r#""Sales"."Note""#)
        .version(r#""Order""#)
        .columns([r#""text""#, "rank"])
        .searched([r#""text""#])
        .sort("rank", "rank")
        .filter("name", r#""text""#, Filtered::Text)
        .filter("kind", r#""text""#, Filtered::Values)
        .filter("rank", "rank", Filtered::Number)
        .filter("ranks", "rank", Filtered::Values)
        .filter("same", "id", Filtered::Reference);
    let scoped: SqlCrud<bails_sqlx::Postgres, Note> =
        SqlCrud::new(pool.clone(), table.clone()).scope(r#""user""#, owner);
    let everyone: SqlCrud<bails_sqlx::Postgres, Note> = SqlCrud::new(pool, table);
    suite::check(Arc::new(scoped) as Arc<dyn Ops>, Arc::new(everyone)).await;
}

#[tokio::test]
async fn the_records_in_a_table_of_postgres_without_a_version_are_at_their_xmin() {
    let container = Postgres::default()
        .with_tag("17-alpine")
        .start()
        .await
        .expect("PostgreSQL starts");
    let port = container.get_host_port_ipv4(5432).await.unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&format!("postgres://postgres:postgres@127.0.0.1:{port}/postgres"))
        .await
        .expect("PostgreSQL answers");
    sqlx::query(
        "CREATE TABLE note (id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY, owner BIGINT NOT NULL, \
         text TEXT NOT NULL, rank BIGINT NOT NULL)",
    )
    .execute(&pool)
    .await
    .expect("the table is created");
    let table = Table::new("note").without_version().columns(["text", "rank"]);
    let scoped: SqlCrud<bails_sqlx::Postgres, Note> = SqlCrud::new(pool, table).scope("owner", owner);
    suite::check_without_version(Arc::new(scoped)).await;
}

/// The foreign key is checked at the commit.
#[tokio::test]
async fn postgres_refuses_values_and_the_records_say_so() {
    let container = Postgres::default()
        .with_tag("17-alpine")
        .start()
        .await
        .expect("PostgreSQL starts");
    let port = container.get_host_port_ipv4(5432).await.unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&format!("postgres://postgres:postgres@127.0.0.1:{port}/postgres"))
        .await
        .expect("PostgreSQL answers");
    for statement in [
        "CREATE TABLE note (id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY, version BIGINT NOT NULL, \
         text TEXT NOT NULL UNIQUE, rank BIGINT NOT NULL CHECK (rank >= 0))",
        "CREATE TABLE remark (note BIGINT NOT NULL REFERENCES note DEFERRABLE INITIALLY DEFERRED)",
        "CREATE FUNCTION refuse() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN IF new.text = 'refused' THEN RAISE 'refused'; END IF; RETURN new; END $$",
        "CREATE TRIGGER refuse BEFORE INSERT ON note FOR EACH ROW EXECUTE FUNCTION refuse()",
    ] {
        sqlx::raw_sql(statement).execute(&pool).await.expect(statement);
    }
    let table = Table::new("note")
        .columns(["text", "rank"])
        .constraint(Constraint::Unique, "note_text_key", ["text"])
        .constraint(Constraint::Check, "note_rank_check", ["rank"]);
    let notes: SqlCrud<bails_sqlx::Postgres, Note> = SqlCrud::new(pool.clone(), table);
    suite::check_refused(Arc::new(notes), async |note| {
        sqlx::query("INSERT INTO remark (note) VALUES ($1)")
            .bind(note)
            .execute(&pool)
            .await
            .expect("a remark is inserted");
    })
    .await;

    for statement in [
        "CREATE TABLE place (id BIGINT PRIMARY KEY)",
        "INSERT INTO place (id) VALUES (1)",
        "CREATE TABLE placed (id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY, version BIGINT NOT NULL, \
         text TEXT NOT NULL, rank BIGINT NOT NULL REFERENCES place)",
    ] {
        sqlx::raw_sql(statement).execute(&pool).await.expect(statement);
    }
    let table =
        Table::new("placed")
            .columns(["text", "rank"])
            .constraint(Constraint::Reference, "placed_rank_fkey", ["rank"]);
    let notes: SqlCrud<bails_sqlx::Postgres, Note> = SqlCrud::new(pool, table);
    suite::check_reference(Arc::new(notes), "Refused Reference rank").await;
}

impl FromRow<'_, PgRow> for keys::Currency {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            code: row.try_get("code")?,
            name: row.try_get("name")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for keys::Currency {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values.add(self.name.as_str());
    }
}

impl FromRow<'_, PgRow> for keys::Cast {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            actor_id: row.try_get("actor_id")?,
            film_id: row.try_get("film_id")?,
            role: row.try_get("role")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for keys::Cast {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values.add(self.role.as_str());
    }
}

impl FromRow<'_, PgRow> for keys::Coded<uuid::Uuid> {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            code: row.try_get::<uuid::Uuid, _>("code")?.to_string(),
            name: row.try_get("name")?,
            key: std::marker::PhantomData,
        })
    }
}

impl TableRecord<sqlx::Postgres> for keys::Coded<uuid::Uuid> {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values.add(self.name.as_str());
    }
}

impl FromRow<'_, PgRow> for keys::Price {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            code: row.try_get("code")?,
            currency: row.try_get("currency")?,
            currency_name: row.try_get("currency_name")?,
            amount: row.try_get("amount")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for keys::Price {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values.add(self.currency.as_deref()).add(self.amount);
    }
}

/// PostgreSQL in Docker, with the table `schema`: the container, kept as long as the pool.
async fn postgres(schema: &str) -> (impl Drop, sqlx::PgPool) {
    let container = Postgres::default()
        .with_tag("17-alpine")
        .start()
        .await
        .expect("PostgreSQL starts");
    let port = container.get_host_port_ipv4(5432).await.unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&format!("postgres://postgres:postgres@127.0.0.1:{port}/postgres"))
        .await
        .expect("PostgreSQL answers");
    sqlx::query(sqlx::AssertSqlSafe(schema))
        .execute(&pool)
        .await
        .expect("the table is created");
    (container, pool)
}

#[tokio::test]
async fn the_records_of_postgres_write_the_keys_the_user_types() {
    let (_container, pool) = postgres(keys::CURRENCY).await;
    let table = Table::new("currency").written_key(["code"]).columns(["name"]);
    let currencies: SqlCrud<bails_sqlx::Postgres, keys::Currency> = SqlCrud::new(pool, table);
    keys::check_written(Arc::new(keys::Currencies(currencies))).await;
}

#[tokio::test]
async fn the_records_of_postgres_match_every_column_of_a_composite_key() {
    let (_container, pool) = postgres(keys::FILM_ACTOR).await;
    let table = Table::new("film_actor")
        .written_key(["actor_id", "film_id"])
        .without_version()
        .columns(["role"]);
    let cast: SqlCrud<bails_sqlx::Postgres, keys::Cast> = SqlCrud::new(pool, table);
    keys::check_composite(Arc::new(keys::Casts(cast))).await;
}

#[tokio::test]
async fn the_records_of_postgres_are_keyed_by_a_uuid() {
    let schema = keys::code_table("UUID");
    let (_container, pool) = postgres(&schema).await;
    let table = Table::new("code").written_key(["code"]).columns(["name"]);
    let codes: SqlCrud<bails_sqlx::Postgres, keys::Coded<uuid::Uuid>> = SqlCrud::new(pool, table);
    keys::check_single(
        Arc::new(keys::Codes(codes)),
        [
            "0a1b2c3d-0000-4000-8000-000000000001",
            "5f6e7d8c-0000-4000-8000-000000000002",
            "f0e1d2c3-0000-4000-8000-000000000003",
        ],
    )
    .await;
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
async fn the_records_of_postgres_read_the_label_of_a_reference() {
    let (_container, pool) = postgres(keys::CURRENCY).await;
    for sql in [keys::PRICE, keys::CURRENCIES] {
        sqlx::query(sql).execute(&pool).await.expect("the prices are ready");
    }
    let currency = Join::new("currency", "currency", "name").key("code").searched(["name"]);
    let prices: SqlCrud<bails_sqlx::Postgres, keys::Price> = SqlCrud::new(pool.clone(), price_table(currency.clone()));
    keys::check_labels(Arc::new(keys::Prices(prices))).await;
    let prices: SqlCrud<bails_sqlx::Postgres, keys::Price> =
        SqlCrud::new(pool, price_table(currency.read_when(|_| false)));
    keys::check_unread_labels(Arc::new(keys::Prices(prices))).await;
}

#[tokio::test]
async fn a_search_of_postgres_finds_the_same_rows_whether_few_or_many_hold_its_text() {
    let (_container, pool) = postgres(keys::CURRENCY).await;
    let many = "INSERT INTO price (code, version, currency, amount) SELECT 'c' || lpad(n::text, 4, '0'), 1, \
                CASE WHEN n % 2 = 1 THEN 'USD' ELSE 'EUR' END, n FROM generate_series(1, 1500) AS n";
    for sql in [keys::PRICE, keys::CURRENCIES, many] {
        sqlx::query(sql).execute(&pool).await.expect("the prices are ready");
    }
    let table = price_table(Join::new("currency", "currency", "name").key("code")).searched(["code"]);
    let prices: SqlCrud<bails_sqlx::Postgres, keys::Price> = SqlCrud::new(pool, table);
    keys::check_searched(Arc::new(keys::Prices(prices))).await;
}

#[tokio::test]
async fn the_records_of_postgres_write_their_changes_into_an_audit_log() {
    for versioned in [true, false] {
        let version = if versioned { "version BIGINT NOT NULL, " } else { "" };
        let schema = format!(
            "CREATE TABLE note (id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY, {version}text TEXT NOT NULL, \
             rank BIGINT NOT NULL)"
        );
        let (_container, pool) = postgres(&schema).await;
        sqlx::query(sqlx::AssertSqlSafe(audit_log_table::<bails_sqlx::Postgres>("audit")))
            .execute(&pool)
            .await
            .expect("the log is created");
        let mut table = Table::new("note").columns(["text", "rank"]);
        if !versioned {
            table = table.without_version();
        }
        let notes: SqlCrud<bails_sqlx::Postgres, Note> =
            SqlCrud::new(pool.clone(), table.clone()).audited("audit", audit::who);
        let lost: SqlCrud<bails_sqlx::Postgres, Note> =
            SqlCrud::new(pool.clone(), table).audited("nowhere", audit::who);
        let log: SqlCrud<bails_sqlx::Postgres, AuditEntry> = SqlCrud::new(pool, AuditEntry::table("audit"));
        audit::check(Arc::new(notes), Arc::new(log), Arc::new(lost)).await;
    }
}

/// A user who may not create tables starts with those that are there, even one it may only write to, and is told which
/// one is missing (#1793).
#[tokio::test]
async fn the_tables_that_are_there_need_no_right_to_create_on_postgres() {
    let (container, pool) = postgres("CREATE SCHEMA logs").await;
    // One of the same name in another schema is not the application's.
    for sql in [
        "CREATE ROLE clerk LOGIN PASSWORD 'clerk'",
        "GRANT USAGE ON SCHEMA logs TO clerk",
        "CREATE TABLE logs.saved_view (id BIGINT)",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    let options = (*pool.connect_options()).clone().username("clerk").password("clerk");
    let clerk = PgPoolOptions::new().connect_with(options).await.unwrap();

    for missing in ["audit", "logs.audit", "\"Audit\""] {
        let error = create_audit_log::<bails_sqlx::Postgres>(&clerk, missing)
            .await
            .unwrap_err();
        assert!(
            error.to_string().contains("is not there and cannot be created"),
            "{error}"
        );
        create_audit_log::<bails_sqlx::Postgres>(&pool, missing).await.unwrap();
        create_audit_log::<bails_sqlx::Postgres>(&clerk, missing).await.unwrap();
    }
    create_audit_log::<bails_sqlx::Postgres>(&clerk, "Audit")
        .await
        .expect("unquoted, it is audit");

    let error = create_saved_views::<bails_sqlx::Postgres>(&clerk, "saved_view")
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("the table saved_view is not there"),
        "{error}"
    );
    create_saved_views::<bails_sqlx::Postgres>(&pool, "saved_view")
        .await
        .unwrap();
    create_saved_views::<bails_sqlx::Postgres>(&clerk, "saved_view")
        .await
        .unwrap();
    drop(container);
}

#[tokio::test]
async fn the_tables_that_are_there_need_no_right_to_create_on_mysql() {
    let container = Mysql::default().with_tag("8.4").start().await.expect("MySQL starts");
    let port = container.get_host_port_ipv4(3306).await.unwrap();
    check_no_right_to_create_on_mysql(port).await;
}

#[tokio::test]
async fn the_tables_that_are_there_need_no_right_to_create_on_mariadb() {
    let container = Mariadb::default()
        .with_tag("11.4")
        .start()
        .await
        .expect("MariaDB starts");
    let port = container.get_host_port_ipv4(3306).await.unwrap();
    check_no_right_to_create_on_mysql(port).await;
}

/// As on PostgreSQL, but that the server shows a user only the tables on which it has a right.
async fn check_no_right_to_create_on_mysql(port: u16) {
    let root = MySqlPool::connect(&format!("mysql://root@127.0.0.1:{port}/test"))
        .await
        .unwrap();
    for sql in [
        "CREATE TABLE note (id BIGINT)",
        "CREATE USER 'clerk'@'%' IDENTIFIED BY 'clerk'",
        "GRANT SELECT ON test.note TO 'clerk'@'%'",
    ] {
        sqlx::raw_sql(sql).execute(&root).await.unwrap();
    }
    let clerk = MySqlPool::connect(&format!("mysql://clerk:clerk@127.0.0.1:{port}/test"))
        .await
        .unwrap();

    let error = create_audit_log::<MySql>(&clerk, "audit").await.unwrap_err();
    assert!(error.to_string().contains("the table audit is not there"), "{error}");
    assert!(create_saved_views::<MySql>(&clerk, "saved_view").await.is_err());
    create_audit_log::<MySql>(&root, "audit").await.unwrap();
    create_saved_views::<MySql>(&root, "saved_view").await.unwrap();
    for sql in [
        "GRANT INSERT ON test.audit TO 'clerk'@'%'",
        "GRANT SELECT, INSERT, UPDATE, DELETE ON test.saved_view TO 'clerk'@'%'",
    ] {
        sqlx::raw_sql(sql).execute(&root).await.unwrap();
    }
    create_audit_log::<MySql>(&clerk, "audit").await.unwrap();
    create_saved_views::<MySql>(&clerk, "saved_view").await.unwrap();
}

impl FromRow<'_, PgRow> for list::Line {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            place: row.try_get(PLACE)?,
            line: row.try_get("line")?,
            level: row.try_get("level")?,
        })
    }
}

#[tokio::test]
async fn the_rows_of_a_table_of_postgres_without_a_key_are_listed_by_their_places() {
    let (_container, pool) = postgres(list::LOG).await;
    sqlx::query(list::LINES)
        .execute(&pool)
        .await
        .expect("the lines are there");
    let lines: SqlList<bails_sqlx::Postgres, list::Line> =
        SqlList::new(pool, list::table("import_log")).placed_by(["line", "level"]);
    list::check(Arc::new(list::Listed(lines))).await;
}

#[tokio::test]
async fn the_rows_of_a_view_of_postgres_are_keyed_by_a_column() {
    let (_container, pool) = postgres(list::KEYED_LOG).await;
    sqlx::query(list::KEYED_LINES)
        .execute(&pool)
        .await
        .expect("the lines are there");
    let lines: SqlList<bails_sqlx::Postgres, list::Line> =
        SqlList::new(pool, list::table("keyed_log")).keyed_by("line_id");
    list::check_keyed(Arc::new(list::Listed(lines))).await;
}

#[tokio::test]
async fn the_records_of_postgres_are_written_with_the_rows_of_another_table() {
    let schema = letters::letter("BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY", "BYTEA", '"');
    let (_container, pool) = postgres(&schema).await;
    sqlx::query(letters::LETTER_TO)
        .execute(&pool)
        .await
        .expect("the names have a table");
    let letters: SqlCrud<bails_sqlx::Postgres, letters::Letter> = SqlCrud::new(pool.clone(), letters::table());
    let letters = letters::with_recipients!(
        letters,
        "INSERT INTO letter_to (letter, name) VALUES ($1, $2)",
        "DELETE FROM letter_to WHERE letter = $1"
    );
    letters::check_recipients(Arc::new(letters::Letters(letters)), async || {
        sqlx::query_as(letters::RECIPIENTS)
            .fetch_all(&pool)
            .await
            .expect("the names are read")
    })
    .await;
}

#[tokio::test]
async fn the_list_of_postgres_leaves_out_the_columns_its_table_says() {
    let schema = letters::letter("BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY", "BYTEA", '"');
    let (_container, pool) = postgres(&schema).await;
    let records: SqlCrud<bails_sqlx::Postgres, letters::Letter> = SqlCrud::new(pool.clone(), letters::table());
    let placed: SqlList<bails_sqlx::Postgres, letters::Letter> =
        SqlList::new(pool.clone(), letters::table()).placed_by(["id"]);
    let placed = Arc::new(letters::Listed(placed));
    letters::check(Arc::new(letters::Letters(records)), placed, async || {
        sqlx::query("UPDATE letter SET seal = '\\x010203' WHERE id = 1")
            .execute(&pool)
            .await
            .expect("a seal is written");
    })
    .await;
}

#[tokio::test]
async fn the_views_in_a_table_of_postgres_pass_the_suite() {
    let table = saved_view_table::<bails_sqlx::Postgres>("saved_view");
    let (_container, pool) = postgres(&table).await;
    views::check(&ViewTable::<bails_sqlx::Postgres>::new(pool, "saved_view")).await;
}

#[tokio::test]
async fn the_views_in_a_table_of_mysql_pass_the_suite() {
    let container = Mysql::default().with_tag("8.4").start().await.expect("MySQL starts");
    let port = container.get_host_port_ipv4(3306).await.unwrap();
    check_views_on_mysql(&format!("mysql://root@127.0.0.1:{port}/test")).await;
}

#[tokio::test]
async fn the_views_in_a_table_of_mariadb_pass_the_suite() {
    let container = Mariadb::default()
        .with_tag("11.4")
        .start()
        .await
        .expect("MariaDB starts");
    let port = container.get_host_port_ipv4(3306).await.unwrap();
    check_views_on_mysql(&format!("mysql://root@127.0.0.1:{port}/test")).await;
}

async fn check_views_on_mysql(url: &str) {
    let pool = MySqlPoolOptions::new()
        .max_connections(8)
        .connect(url)
        .await
        .expect("the database answers");
    sqlx::query(sqlx::AssertSqlSafe(saved_view_table::<MySql>("saved_view")))
        .execute(&pool)
        .await
        .expect("the table is created");
    views::check(&ViewTable::<MySql>::new(pool, "saved_view")).await;
}

impl FromRow<'_, MySqlRow> for Note {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            text: row.try_get("text")?,
            rank: row.try_get("rank")?,
        })
    }
}

impl TableRecord<sqlx::MySql> for Note {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::MySql>) {
        values.add(self.text.as_str()).add(self.rank);
    }
}

impl FromRow<'_, MySqlRow> for keys::Currency {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            code: row.try_get("code")?,
            name: row.try_get("name")?,
        })
    }
}

impl TableRecord<sqlx::MySql> for keys::Currency {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::MySql>) {
        values.add(self.name.as_str());
    }
}

impl FromRow<'_, MySqlRow> for keys::Cast {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            actor_id: row.try_get("actor_id")?,
            film_id: row.try_get("film_id")?,
            role: row.try_get("role")?,
        })
    }
}

impl TableRecord<sqlx::MySql> for keys::Cast {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::MySql>) {
        values.add(self.role.as_str());
    }
}

impl FromRow<'_, MySqlRow> for keys::Coded<u64> {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            code: row.try_get::<u64, _>("code")?.to_string(),
            name: row.try_get("name")?,
            key: std::marker::PhantomData,
        })
    }
}

impl TableRecord<sqlx::MySql> for keys::Coded<u64> {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::MySql>) {
        values.add(self.name.as_str());
    }
}

impl FromRow<'_, MySqlRow> for keys::Price {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            code: row.try_get("code")?,
            currency: row.try_get("currency")?,
            currency_name: row.try_get("currency_name")?,
            amount: row.try_get("amount")?,
        })
    }
}

impl TableRecord<sqlx::MySql> for keys::Price {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::MySql>) {
        values.add(self.currency.as_deref()).add(self.amount);
    }
}

impl FromRow<'_, MySqlRow> for list::Line {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            place: row.try_get(PLACE)?,
            line: row.try_get("line")?,
            level: row.try_get("level")?,
        })
    }
}

#[tokio::test]
async fn the_records_in_tables_of_mysql_pass_the_suites() {
    let container = Mysql::default().with_tag("8.4").start().await.expect("MySQL starts");
    let port = container.get_host_port_ipv4(3306).await.unwrap();
    let server = format!("mysql://root@127.0.0.1:{port}");
    check_records_on_mysql(&server).await;
    check_times_on_mysql(&server).await;
}

#[tokio::test]
async fn the_records_in_tables_of_mariadb_pass_the_suites() {
    let container = Mariadb::default()
        .with_tag("11.4")
        .start()
        .await
        .expect("MariaDB starts");
    let port = container.get_host_port_ipv4(3306).await.unwrap();
    let server = format!("mysql://root@127.0.0.1:{port}");
    check_records_on_mysql(&server).await;
    check_times_on_mysql(&server).await;
}

/// A time is read, bound and compared as the server has it (#1532).
async fn check_times_on_mysql(server: &str) {
    let lap = "CREATE TABLE lap (id INT PRIMARY KEY AUTO_INCREMENT, took TIME(6))";
    let pool = mysql(server, "times", &[lap]).await;
    let last = async || -> (TimeSpan, String) {
        sqlx::query_as("SELECT took, CAST(took AS CHAR) FROM lap ORDER BY id DESC LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    for text in [
        "00:00:00",
        "23:59:59.000007",
        "-00:00:01",
        "-100:30:15.500",
        "838:59:59",
    ] {
        let span: TimeSpan = text.parse().unwrap();
        sqlx::query("INSERT INTO lap (took) VALUES (?)")
            .bind(span)
            .execute(&pool)
            .await
            .unwrap();
        let (read, there) = last().await;
        assert_eq!((read, there.parse()), (span, Ok(span)), "{there}");
        let same: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM lap WHERE took = ?")
            .bind(span)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(same, 1, "{text}");
    }
    // The longest time of MariaDB has a fraction.
    sqlx::raw_sql("INSERT IGNORE INTO lap (took) VALUES ('838:59:59.999999')")
        .execute(&pool)
        .await
        .unwrap();
    let (read, there) = last().await;
    assert_eq!(there.parse(), Ok(read), "{there}");
}

/// A new database `name` on the server at `server`, with what `statements` create.
async fn mysql(server: &str, name: &str, statements: &[&str]) -> MySqlPool {
    let admin = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&format!("{server}/test"))
        .await
        .expect("the server answers");
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
        .execute(&admin)
        .await
        .expect("the database is created");
    admin.close().await;
    let pool = MySqlPoolOptions::new()
        .max_connections(8)
        .connect(&format!("{server}/{name}"))
        .await
        .expect("the server answers");
    for statement in statements {
        sqlx::raw_sql(sqlx::AssertSqlSafe(*statement))
            .execute(&pool)
            .await
            .expect(statement);
    }
    pool
}

/// The table of notes, where `rank` is a reserved word of MySQL.
fn notes(more: &str) -> String {
    format!(
        "CREATE TABLE note (id BIGINT AUTO_INCREMENT PRIMARY KEY, {more}text TEXT NOT NULL, `rank` BIGINT NOT NULL)"
    )
}

/// The columns of notes as the suite filters them.
fn filtered_notes(table: Table) -> Table {
    table
        .columns(["text", r#""rank""#])
        .searched(["text"])
        .sort("rank", r#""rank""#)
        .filter("name", "text", Filtered::Text)
        .filter("kind", "text", Filtered::Values)
        .filter("rank", r#""rank""#, Filtered::Number)
        .filter("ranks", r#""rank""#, Filtered::Values)
        .filter("same", "id", Filtered::Reference)
}

async fn check_records_on_mysql(server: &str) {
    let versioned = notes("version BIGINT NOT NULL, owner BIGINT NOT NULL, ");
    let pool = mysql(server, "records", &[&versioned]).await;
    let table = filtered_notes(Table::new("note"));
    let scoped: SqlCrud<MySql, Note> = SqlCrud::new(pool.clone(), table.clone()).scope("owner", owner);
    let everyone: SqlCrud<MySql, Note> = SqlCrud::new(pool.clone(), table);
    suite::check(Arc::new(scoped) as Arc<dyn Ops>, Arc::new(everyone)).await;

    for statement in [
        "CREATE TABLE event (id BIGINT AUTO_INCREMENT PRIMARY KEY, version BIGINT NOT NULL, owner BIGINT NOT NULL, \
         text TEXT NOT NULL, `rank` BIGINT NOT NULL, day DATETIME NOT NULL, done BOOLEAN NOT NULL)",
        "INSERT INTO event (version, owner, text, `rank`, day, done) VALUES (1, 1, 'e', 1, '2024-02-28', TRUE), \
         (1, 1, 'e', 2, '2024-02-29 23:59:59', FALSE), (1, 1, 'e', 3, '2024-03-01', TRUE), \
         (1, 1, 'e', 4, '2025-01-01', FALSE)",
    ] {
        sqlx::raw_sql(statement).execute(&pool).await.expect(statement);
    }
    let events = Table::new("event")
        .filter("day", "day", Filtered::Date)
        .filter("year", "day", Filtered::Period(Period::Year))
        .filter("month", "day", Filtered::Period(Period::Month))
        .filter("done", "done", Filtered::YesNo)
        .filter("rank", r#""rank""#, Filtered::Number)
        .filter("text", "text", Filtered::Text);
    let events: SqlCrud<MySql, Note> = SqlCrud::new(pool, events).scope("owner", owner);
    suite::check_kinds(Arc::new(events), false).await;

    let quoted = "CREATE TABLE `Note Book` (id BIGINT AUTO_INCREMENT PRIMARY KEY, `Order` BIGINT NOT NULL, \
                  `user` BIGINT NOT NULL, text TEXT NOT NULL, `rank` BIGINT NOT NULL)";
    let pool = mysql(server, "records_quoted", &[quoted]).await;
    let table = filtered_notes(Table::new(r#""records_quoted"."Note Book""#).version(r#""Order""#));
    let scoped: SqlCrud<MySql, Note> = SqlCrud::new(pool.clone(), table.clone()).scope(r#""user""#, owner);
    let everyone: SqlCrud<MySql, Note> = SqlCrud::new(pool, table);
    suite::check(Arc::new(scoped) as Arc<dyn Ops>, Arc::new(everyone)).await;

    let pool = mysql(server, "records_unversioned", &[&notes("owner BIGINT NOT NULL, ")]).await;
    let table = Table::new("note").without_version().columns(["text", r#""rank""#]);
    let scoped: SqlCrud<MySql, Note> = SqlCrud::new(pool.clone(), table).scope("owner", owner);
    suite::check_without_version(Arc::new(scoped)).await;

    check_keys_on_mysql(server).await;
    check_audit_on_mysql(server).await;
    check_refused_on_mysql(server).await;
    check_letters_on_mysql(server).await;
    check_recipients_on_mysql(server).await;

    let pool = mysql(server, "records_list", &[list::LOG, list::LINES]).await;
    let lines: SqlList<MySql, list::Line> = SqlList::new(pool, list::table("import_log")).placed_by(["line", "level"]);
    list::check(Arc::new(list::Listed(lines))).await;

    let pool = mysql(server, "records_keyed", &[list::KEYED_LOG, list::KEYED_LINES]).await;
    let lines: SqlList<MySql, list::Line> = SqlList::new(pool, list::table("keyed_log")).keyed_by("line_id");
    list::check_keyed(Arc::new(list::Listed(lines))).await;
}

async fn check_letters_on_mysql(server: &str) {
    let schema = letters::letter("BIGINT AUTO_INCREMENT PRIMARY KEY", "BLOB", '`');
    let pool = mysql(server, "records_letters", &[&schema]).await;
    let records: SqlCrud<MySql, letters::Letter> = SqlCrud::new(pool.clone(), letters::table());
    let placed: SqlList<MySql, letters::Letter> = SqlList::new(pool.clone(), letters::table()).placed_by(["id"]);
    let placed = Arc::new(letters::Listed(placed));
    letters::check(Arc::new(letters::Letters(records)), placed, async || {
        sqlx::query("UPDATE letter SET seal = X'010203' WHERE id = 1")
            .execute(&pool)
            .await
            .expect("a seal is written");
    })
    .await;
}

async fn check_recipients_on_mysql(server: &str) {
    let schema = letters::letter("BIGINT AUTO_INCREMENT PRIMARY KEY", "BLOB", '`');
    let pool = mysql(server, "records_recipients", &[&schema, letters::LETTER_TO]).await;
    let letters: SqlCrud<MySql, letters::Letter> = SqlCrud::new(pool.clone(), letters::table());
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

async fn check_refused_on_mysql(server: &str) {
    let statements = [
        "CREATE TABLE note (id BIGINT AUTO_INCREMENT PRIMARY KEY, version BIGINT NOT NULL, \
         text VARCHAR(40) NOT NULL UNIQUE, `rank` BIGINT NOT NULL, CONSTRAINT note_rank CHECK (`rank` >= 0))",
        "CREATE TABLE remark (note BIGINT NOT NULL, FOREIGN KEY (note) REFERENCES note (id))",
        "CREATE TRIGGER refuse BEFORE INSERT ON note FOR EACH ROW BEGIN IF new.text = 'refused' THEN \
         SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'refused'; END IF; END",
        "CREATE TABLE place (id BIGINT PRIMARY KEY)",
        "INSERT INTO place (id) VALUES (1)",
        "CREATE TABLE placed (id BIGINT AUTO_INCREMENT PRIMARY KEY, version BIGINT NOT NULL, text TEXT NOT NULL, \
         `rank` BIGINT NOT NULL, CONSTRAINT placed_rank FOREIGN KEY (`rank`) REFERENCES place (id))",
    ];
    let pool = mysql(server, "records_refused", &statements).await;
    let table = Table::new("note").columns(["text", r#""rank""#]);
    let notes: SqlCrud<MySql, Note> = SqlCrud::new(pool.clone(), table);
    let mut ana = suite::tester(&(Arc::new(notes) as Arc<dyn Ops>), Some(1));
    let long = suite::run(&mut ana, suite::insert(&"long ".repeat(9), 1)).await;
    assert_eq!(long, serde_json::json!("Refused"));

    let table = Table::new("placed").columns(["text", r#""rank""#]).constraint(
        Constraint::Reference,
        "placed_rank",
        [r#""rank""#],
    );
    let placed: SqlCrud<MySql, Note> = SqlCrud::new(pool.clone(), table);
    suite::check_reference(Arc::new(placed), "Refused Reference rank").await;

    let table = Table::new("note")
        .columns(["text", r#""rank""#])
        .constraint(Constraint::Unique, "text", ["text"])
        .constraint(Constraint::Check, "note_rank", [r#""rank""#]);
    let notes: SqlCrud<MySql, Note> = SqlCrud::new(pool.clone(), table);
    suite::check_refused(Arc::new(notes), async |note| {
        sqlx::query("INSERT INTO remark (note) VALUES (?)")
            .bind(note)
            .execute(&pool)
            .await
            .expect("a remark is inserted");
    })
    .await;
}

async fn check_keys_on_mysql(server: &str) {
    // A key of MySQL is not a `TEXT`.
    let code = |sql: &str| sql.replace("TEXT PRIMARY KEY", "VARCHAR(40) PRIMARY KEY");
    let pool = mysql(server, "records_written", &[&code(keys::CURRENCY)]).await;
    let table = Table::new("currency").written_key(["code"]).columns(["name"]);
    let currencies: SqlCrud<MySql, keys::Currency> = SqlCrud::new(pool, table);
    keys::check_written(Arc::new(keys::Currencies(currencies))).await;

    let pool = mysql(server, "records_composite", &[keys::FILM_ACTOR]).await;
    let table = Table::new("film_actor")
        .written_key(["actor_id", "film_id"])
        .without_version()
        .columns(["role"]);
    let cast: SqlCrud<MySql, keys::Cast> = SqlCrud::new(pool, table);
    keys::check_composite(Arc::new(keys::Casts(cast))).await;

    let pool = mysql(server, "records_unsigned", &[&keys::code_table("BIGINT UNSIGNED")]).await;
    let table = Table::new("code").written_key(["code"]).columns(["name"]);
    let codes: SqlCrud<MySql, keys::Coded<u64>> = SqlCrud::new(pool, table);
    let codes = Arc::new(keys::Codes(codes));
    keys::check_single(codes, ["1", "9223372036854775808", "9223372036854775809"]).await;

    let statements = [&code(keys::CURRENCY), &code(keys::PRICE), keys::CURRENCIES];
    let pool = mysql(server, "records_labels", &statements).await;
    let currency = Join::new("currency", "currency", "name").key("code").searched(["name"]);
    let prices: SqlCrud<MySql, keys::Price> = SqlCrud::new(pool.clone(), price_table(currency.clone()));
    keys::check_labels(Arc::new(keys::Prices(prices))).await;
    let prices: SqlCrud<MySql, keys::Price> = SqlCrud::new(pool, price_table(currency.read_when(|_| false)));
    keys::check_unread_labels(Arc::new(keys::Prices(prices))).await;
}

async fn check_audit_on_mysql(server: &str) {
    for versioned in [true, false] {
        let (name, version) = if versioned {
            ("records_audit", "version BIGINT NOT NULL, ")
        } else {
            ("records_audit_unversioned", "")
        };
        let pool = mysql(server, name, &[&notes(version), &audit_log_table::<MySql>("audit")]).await;
        let mut table = Table::new("note").columns(["text", r#""rank""#]);
        if !versioned {
            table = table.without_version();
        }
        let notes: SqlCrud<MySql, Note> = SqlCrud::new(pool.clone(), table.clone()).audited("audit", audit::who);
        let lost: SqlCrud<MySql, Note> = SqlCrud::new(pool.clone(), table).audited("nowhere", audit::who);
        let log: SqlCrud<MySql, AuditEntry> = SqlCrud::new(pool, AuditEntry::table("audit"));
        audit::check(Arc::new(notes), Arc::new(log), Arc::new(lost)).await;
    }
}

/// A change of the case alone, which the collation takes as none, makes a record stale all the same.
#[tokio::test]
async fn the_records_of_mysql_tell_texts_apart_by_their_bytes() {
    use bails_sqlx::records::RecordsDialect;

    let container = Mysql::default().with_tag("8.4").start().await.expect("MySQL starts");
    let port = container.get_host_port_ipv4(3306).await.unwrap();
    let pool = mysql(&format!("mysql://root@127.0.0.1:{port}"), "records_bytes", &[]).await;
    let sql = format!("SELECT {}", MySql::same(&MySql::text("'pear'"), "?"));
    for (value, same) in [(Some("pear"), true), (Some("Pear"), false), (None, false)] {
        let read: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(value)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(read, same, "{value:?}");
    }
}
