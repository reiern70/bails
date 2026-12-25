//! The big page of the benchmarks (#38), in Bails: 2,000 customers in a table, each row with its name, its city, the
//! times it was clicked on this page and a link that adds one to them by Ajax, which updates that row's count alone. The
//! rows are the row itself and four components, so the page renders 10,000 components; `ROWS` changes the number of
//! rows. A link above the table reverses the rows' order by Ajax, which updates the whole table.
//!
//! The customers are the page's data, loaded for each request from memory and never stored, as a Wicket page reads
//! them through a `LoadableDetachableModel`. The page's state, which is stored, holds the clicks alone.
//!
//! The application serves the page at `/big`, and the benchmark's own routes beside it, under `/bench/`: the times of
//! the requests and the counts of the state store (`stats`, and `reset` to start them again), and the profiler
//! (`profile/start`, `profile/stop?out=<file>`, with the feature `profile`). With the feature `alloc`, `stats` also
//! counts the bytes the process allocated, and how many allocations.
//!
//! `BENCH_ADDR` is the address (`127.0.0.1:8081`), `BENCH_STORE` the state store: `memory` (the default),
//! which keeps `BENCH_PAGES` pages (10000, Bails' default), `memory-sharded` (64 memory stores, a session's pages in the one its id picks, to measure what the memory store's one
//! lock costs, #821), `sealed` (signed), `sealed-encrypted`, `redis` (the states and the sessions in the Redis at
//! `BENCH_REDIS`, so several servers share them), `sealed-redis` (the state signed in the page and the session in the
//! cookie, with the spent renders alone in that Redis), `backed` (`BENCH_PAGES` pages in memory, and all of them in files
//! under `BENCH_FILE_DIR`, written after the answer by a thread of their own, as Wicket keeps its pages), or `file`, which writes each version of the state into a
//! file of its own under `BENCH_FILE_DIR`, as Wicket's `DiskPageStore` writes its pages. `BENCH_MODE` is the
//! application's mode: `production` (the default) or `development`.
//!
//! Beside the big page are the showcase's pages, `/customers`, `/customer/{id}`, `/button` and `/fifty`: see `showcase`.
//! `BENCH_DATABASE` is the URL of the PostgreSQL that holds their customers, which are in memory without it.
//!
//! `BENCH_COMPONENT_LISTENER` adds a component listener (#181), to measure what one costs: `idle`, which does nothing,
//! or `testid`, which gives each component's element the `data-testid` of its path.
//!
//! `BENCH_WIDGETS=look` puts the table under a look of Antilia Widgets, to measure a page of them (#851).

#[cfg(feature = "alloc")]
mod alloc;
mod customers;
mod showcase;
mod store;

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use antilia_widgets::{Look, LookExt};
use axum::Router;
use axum::routing::{get, post};
use bails::lifecycle::{ComponentInfo, ComponentListener, ComponentTag};
use bails::state::{BackedStore, FileBacking, MemoryStoreLimits, Queued};
use bails::{
    App, Component, ComponentExt, Constant, Container, DataPage, Handle, Label, Link, ListView, Loaded, MemoryStore,
    Mode, PageContext, Result, SealedSessionStore, SealedStore, SealingKey, template,
};
use bails_axum::RouterExt;
use bails_redis::RedisStore;
use serde::{Deserialize, Serialize};

use store::{Counting, FileStore, Stats};

#[template("page.html")]
struct PageView;

/// A customer, as the table shows it.
pub struct Customer {
    /// Its id, from 1 on.
    pub id: u32,
    /// Its name.
    pub name: String,
    /// Its city.
    pub city: &'static str,
}

/// The customers, in memory: the same rows as the Wicket application's.
#[derive(Clone)]
struct AllCustomers(Arc<Vec<Customer>>);

/// The cities of the customers, of both applications'.
const CITIES: [&str; 10] = [
    "Panama",
    "Colon",
    "David",
    "Santiago",
    "Chitre",
    "Las Tablas",
    "Penonome",
    "Aguadulce",
    "Boquete",
    "Bocas",
];

/// `rows` customers, the same ones each time.
fn customers(rows: u32) -> Vec<Customer> {
    (1..=rows)
        .map(|id| Customer {
            id,
            name: format!("Customer {id:05}"),
            city: CITIES[(id as usize * 7) % CITIES.len()],
        })
        .collect()
}

/// What the page keeps between requests: the order of the rows, and how many times each customer was clicked, by its
/// id; only those clicked.
#[derive(Default, Serialize, Deserialize)]
pub struct Clicks {
    /// Whether the rows go from the last customer to the first.
    pub descending: bool,
    /// The clicks, by the customer's id.
    pub by_customer: BTreeMap<u32, u32>,
}

type View = Loaded<Clicks, Arc<Vec<Customer>>>;

/// Whether the table is under a look of Antilia Widgets: `BENCH_WIDGETS=look`.
static LOOK: LazyLock<bool> = LazyLock::new(|| env("BENCH_WIDGETS", "off") == "look");

/// The table, which the link above it reverses.
static TABLE: Handle = Handle::new();

/// The clicks of a row, which its link updates.
static CLICKS: Handle = Handle::new();

/// The table of the customers, a row each: a macro, as the template's struct asks for the type of its children.
macro_rules! table {
    () => {
        Container::new(page_view::Table {
            rows: ListView::new(
                |page: &View| {
                    let rows = 0..page.data().len();
                    if page.descending {
                        rows.rev().collect()
                    } else {
                        rows.collect::<Vec<_>>()
                    }
                },
                |index: usize| page_view::table::Rows {
                    name: Label::new(move |page: &View| page.data()[index].name.clone()),
                    city: Label::new(move |page: &View| page.data()[index].city),
                    clicks: Label::new(move |page: &View| {
                        let id = page.data()[index].id;
                        page.by_customer.get(&id).copied().unwrap_or(0)
                    })
                    .handle(CLICKS),
                    click: Link::new(move |page: &mut View, cx| {
                        let id = page.data()[index].id;
                        *page.by_customer.entry(id).or_default() += 1;
                        cx.add(&CLICKS);
                    }),
                },
            ),
        })
        .handle(TABLE)
    };
}

/// The page, at `/big`.
struct BigPage;

impl DataPage for BigPage {
    type Params = ();
    type State = Clicks;
    type Data = Arc<Vec<Customer>>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Clicks> {
        Ok(Clicks::default())
    }

    async fn load(_clicks: &Clicks, cx: &PageContext<'_>) -> Result<Arc<Vec<Customer>>> {
        let customers = cx
            .extension::<AllCustomers>()
            .expect("the application adds the customers");
        Ok(Arc::clone(&customers.0))
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let reverse = Link::new(|page: &mut View, cx| {
            page.descending = !page.descending;
            cx.add(&TABLE);
        });
        if *LOOK {
            Box::new(PageView {
                reverse,
                table: table!().look(Constant(Look::ANTILIA)),
            })
        } else {
            Box::new(PageView {
                reverse,
                table: table!(),
            })
        }
    }
}

/// A component listener that does nothing (#181).
struct Idle;

impl ComponentListener for Idle {}

/// A component listener that gives each component's element the `data-testid` of its path (#181).
struct TestIds;

impl ComponentListener for TestIds {
    fn tag(&self, component: &ComponentInfo<'_>, tag: &mut ComponentTag<'_>) {
        tag.set("data-testid", component.path().as_str());
    }
}

fn env(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_owned())
}

/// The Redis at `BENCH_REDIS`, which the servers share.
async fn connect_redis() -> RedisStore {
    RedisStore::connect(env("BENCH_REDIS", "redis://127.0.0.1:6379"))
        .await
        .expect("Redis answers")
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let rows: u32 = env("ROWS", "2000").parse().expect("ROWS is a number");
    let stats = Arc::new(Stats::default());
    // A fixed key, so the sealed tokens have the same size from run to run; a real application keeps its key secret.
    let key = || vec![SealingKey::new(1, [7; 32])];
    let store_name = env("BENCH_STORE", "memory");
    let builder = App::builder()
        .mount::<BigPage>("/big")
        .mode(match env("BENCH_MODE", "production").as_str() {
            "production" => Mode::Production,
            "development" => Mode::Development,
            other => panic!("no such mode: {other}"),
        })
        .extension(AllCustomers(Arc::new(customers(rows))))
        // The sealed token of a page that was clicked often grows past the default; the memory store has room anyway.
        .state_limit(1024 * 1024)
        // The same on every server, as several of them behind one load balancer need.
        .secret([7; 32])
        .state_ttl(Duration::from_secs(30 * 60));
    let customers = match env("BENCH_DATABASE", "").as_str() {
        "" => customers::Customers::in_memory(),
        url => customers::Customers::connect(url).await,
    };
    let builder = showcase::mount(builder, customers);
    let builder = match store_name.as_str() {
        "memory" => {
            // Its default keeps 10,000 pages: more sessions than that hold needs more, as Wicket's disk has room for.
            let limits = MemoryStoreLimits {
                pages: env("BENCH_PAGES", "10000").parse().expect("BENCH_PAGES is a number"),
                ..MemoryStoreLimits::default()
            };
            builder.store(Counting::new(MemoryStore::with_limits(limits), Arc::clone(&stats)))
        }
        "memory-sharded" => builder.store(Counting::new(store::Sharded::new(64), Arc::clone(&stats))),
        "sealed" => builder.store(Counting::new(SealedStore::signed(key()), Arc::clone(&stats))),
        "sealed-encrypted" => builder.store(Counting::new(SealedStore::encrypted(key()), Arc::clone(&stats))),
        "redis" => {
            let redis = connect_redis().await;
            builder
                .session_store(redis.sessions())
                .store(Counting::new(redis, Arc::clone(&stats)))
        }
        "sealed-redis" => builder
            .session_store(SealedSessionStore::signed(key()))
            .spent_set(connect_redis().await.spent_set())
            .store(Counting::new(SealedStore::signed(key()), Arc::clone(&stats))),
        "backed" => {
            let pages = Queued::new(FileBacking::open(env("BENCH_FILE_DIR", "target/bench-pages"))?, 1024);
            let writer = pages.writer().expect("a new queue gives its writer");
            let runtime = tokio::runtime::Handle::current();
            std::thread::spawn(move || runtime.block_on(writer));
            let limits = MemoryStoreLimits {
                pages: env("BENCH_PAGES", "10000").parse().expect("BENCH_PAGES is a number"),
                ..MemoryStoreLimits::default()
            };
            builder.store(Counting::new(
                BackedStore::new(pages).limits(limits),
                Arc::clone(&stats),
            ))
        }
        "file" => {
            let dir = env("BENCH_FILE_DIR", "target/bench-file-store");
            builder.store(Counting::new(
                FileStore::new(dir.into(), Arc::clone(&stats))?,
                Arc::clone(&stats),
            ))
        }
        other => panic!("no such store: {other}"),
    };
    let builder = match env("BENCH_COMPONENT_LISTENER", "").as_str() {
        "" => builder,
        "idle" => builder.component_listener(Idle),
        "testid" => builder.component_listener(TestIds),
        other => panic!("no such component listener: {other}"),
    };
    let builder = match env("BENCH_COMPRESSION", "off").as_str() {
        "off" => builder,
        "on" => builder.compression(bails::Compression::on()),
        "gzip" => builder.compression(bails::Compression::on().brotli(false)),
        other => panic!("no such compression: {other}"),
    };
    let app = builder.build();

    let bench = Router::new()
        .route("/bench/stats", get(store::stats))
        .route("/bench/reset", post(store::reset))
        .with_state(Arc::clone(&stats));
    let router = profile::routes(bench)
        .bails(app)
        .layer(axum::middleware::from_fn_with_state(Arc::clone(&stats), store::timing));

    let address = env("BENCH_ADDR", "127.0.0.1:8081");
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!(
        "Bails on http://{}/big, {rows} rows, store {store_name}",
        listener.local_addr()?
    );
    axum::serve(listener, router).await
}

#[cfg(feature = "profile")]
mod profile {
    //! The profiler: samples the process' stacks 999 times a second of CPU time between `start` and `stop`, and writes
    //! them as folded stacks, which `inferno-flamegraph` draws.

    use std::fmt::Write as _;
    use std::sync::{Arc, Mutex};

    use axum::Router;
    use axum::extract::Query;
    use axum::routing::post;
    use pprof::{ProfilerGuard, ProfilerGuardBuilder};
    use serde::Deserialize;

    static PROFILER: Mutex<Option<ProfilerGuard<'static>>> = Mutex::new(None);

    #[derive(Deserialize)]
    struct Out {
        out: String,
    }

    pub fn routes<S: Clone + Send + Sync + 'static>(router: Router<S>) -> Router<S> {
        router
            .route(
                "/bench/profile/start",
                post(|| async {
                    let guard = ProfilerGuardBuilder::default()
                        .frequency(999)
                        .blocklist(&["libc", "libgcc", "pthread", "vdso"])
                        .build()
                        .expect("the profiler starts");
                    *PROFILER.lock().unwrap() = Some(guard);
                    "started\n"
                }),
            )
            .route(
                "/bench/profile/stop",
                post(|Query(out): Query<Out>| async move {
                    let Some(guard) = PROFILER.lock().unwrap().take() else {
                        return "not started\n".to_owned();
                    };
                    let report = guard.report().build().expect("the profile reports");
                    let mut folded = String::new();
                    let mut samples = 0;
                    for (frames, count) in &report.data {
                        folded.push_str("bails");
                        for frame in frames.frames.iter().rev() {
                            for symbol in frame.iter().rev() {
                                let _ = write!(folded, ";{symbol}");
                            }
                        }
                        let _ = writeln!(folded, " {count}");
                        samples += count;
                    }
                    let out = Arc::new(out.out);
                    std::fs::write(out.as_str(), folded).expect("the profile is written");
                    format!("{samples} samples in {out}\n")
                }),
            )
    }
}

#[cfg(not(feature = "profile"))]
mod profile {
    use axum::Router;

    pub fn routes<S: Clone + Send + Sync + 'static>(router: Router<S>) -> Router<S> {
        router
    }
}
