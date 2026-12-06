//! Bails' examples online (#175): one process that serves each example at a host of its own, `crud.bails.<domain>`,
//! and an index of them at every other host, `bails.<domain>`.
//!
//! A host per example, rather than a path, because a Bails application writes its URLs from the site's root (its
//! assets and the client's paths under `/_bails/`, its cookies at `Path=/`): until it can run under a base path
//! (#199), two applications cannot share one host. The site picks the example by the first label of the request's
//! `Host`, so it runs the same on `crud.localhost:3000` as behind Caddy at `crud.bails.<domain>`.
//!
//! Each example is the application its crate builds, in [`Mode::Production`], with stores bounded for a server of
//! little memory ([`Settings`]): its pages' states and its sessions in memory, reset at every start, and its secret
//! made anew at every start, so the site needs no key. The guestbook, the CRUD example and the tasks keep what visitors
//! write: each visitor gets a copy of its own ([`visitors`]), so nothing one writes reaches another, and the copies are
//! bounded too. The tasks push what a visitor does to the other pages open on the same list: each visitor's board has
//! a topic of its own (#200), so a push reaches that visitor's pages alone. Each address gets a limited number of
//! requests and of new visitors ([`limits`]). The site logs no request and keeps nothing about its visitors but those
//! counts and copies, in memory.
//!
//! The examples that keep visitors' files (album and claims) are left out until they keep visitors apart (#200).

pub mod index;
pub mod limits;
pub mod visitors;

use std::collections::HashMap;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::middleware::from_fn_with_state;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use bails::state::MemoryStoreLimits;
use bails::{AppBuilder, MemorySessionStore, MemoryStore, Mode};
use bails_axum::RouterExt;
use http::HeaderValue;
use http::header::{CONTENT_TYPE, HOST, X_CONTENT_TYPE_OPTIONS};
use tower::ServiceExt;

use limits::{Allowance, Limits};
use site_bar::SiteIndex;
use visitors::{Visitors, visit};

/// Each example the site serves: the first label of its host, and its category on the index, which says what it
/// shows in its texts (`texts/en.ftl`, `example-crud`).
pub const EXAMPLES: [(&str, Category); 10] = [
    ("crud", Category::Data),
    ("people", Category::Data),
    ("guestbook", Category::Forms),
    ("booking", Category::Forms),
    ("coupons", Category::Forms),
    ("contacts", Category::Layout),
    ("account", Category::Layout),
    ("notes", Category::Layout),
    ("counter", Category::Ajax),
    ("tasks", Category::Ajax),
];

/// The categories of the examples on the index (#222).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    /// Data from a store, in tables.
    Data,
    /// Forms that convert and check.
    Forms,
    /// Pages of panels, dialogs, tabs and menus.
    Layout,
    /// What changes by Ajax.
    Ajax,
}

impl Category {
    /// Every category, in the order the index shows them.
    pub const ALL: [Category; 4] = [Category::Data, Category::Forms, Category::Layout, Category::Ajax];

    /// The category's key: `data`; its text on the index is `category-data`.
    pub fn key(self) -> &'static str {
        match self {
            Category::Data => "data",
            Category::Forms => "forms",
            Category::Layout => "layout",
            Category::Ajax => "ajax",
        }
    }
}

/// How much the site keeps, and where; [`Settings::default`] fits a container of 128 MB.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// What each address may ask.
    pub allowance: Allowance,
    /// Visitors whose copy of the data the guestbook, the CRUD example and the tasks keep, each.
    pub visitors: usize,
    /// Page instances each example keeps, of all its sessions.
    pub pages: usize,
    /// Sessions each example keeps.
    pub sessions: usize,
    /// Where the index is, `bails.<domain>`, each example at a host under it (#222): the examples' links and their
    /// bar's, and the domain of the cookie of the look a visitor chose, come from it, never from a request.
    pub index: SiteIndex,
}

impl Default for Settings {
    /// The [default allowance](Allowance::default); 48 visitors' copies; 256 pages and 1000 sessions an example; the
    /// index at `localhost:3000`.
    fn default() -> Self {
        Self {
            allowance: Allowance::default(),
            visitors: 48,
            pages: 256,
            sessions: 1000,
            index: SiteIndex::new(DEFAULT_DOMAIN).expect("the default domain is a host"),
        }
    }
}

impl Settings {
    /// The default settings, changed by the environment's `BAILS_SITE_BURST`, `BAILS_SITE_PER_SECOND`,
    /// `BAILS_SITE_NEW_VISITORS` (in 10 minutes), `BAILS_SITE_VISITORS`, `BAILS_SITE_PAGES`, `BAILS_SITE_SESSIONS`
    /// and `BAILS_SITE_DOMAIN`, the index's host (#222); a value that is no number, or no host, is an error that names
    /// it.
    pub fn from_env() -> Result<Self, String> {
        fn read<T: std::str::FromStr>(name: &str, default: T) -> Result<T, String> {
            match std::env::var(name) {
                Ok(value) if !value.trim().is_empty() => {
                    value.trim().parse().map_err(|_| format!("{name} must be a number"))
                }
                _ => Ok(default),
            }
        }
        let default = Self::default();
        Ok(Self {
            allowance: Allowance {
                burst: read("BAILS_SITE_BURST", default.allowance.burst)?,
                per_second: read("BAILS_SITE_PER_SECOND", default.allowance.per_second)?,
                new_visitors: read("BAILS_SITE_NEW_VISITORS", default.allowance.new_visitors)?,
                visitor_window: default.allowance.visitor_window,
            },
            visitors: read("BAILS_SITE_VISITORS", default.visitors)?,
            pages: read("BAILS_SITE_PAGES", default.pages)?,
            sessions: read("BAILS_SITE_SESSIONS", default.sessions)?,
            index: match std::env::var("BAILS_SITE_DOMAIN") {
                Ok(domain) if !domain.trim().is_empty() => SiteIndex::new(domain.trim()).ok_or_else(|| {
                    "BAILS_SITE_DOMAIN must be the index's host, such as bails.example.com, with an optional port"
                        .to_owned()
                })?,
                _ => default.index,
            },
        })
    }
}

/// The index's host when `BAILS_SITE_DOMAIN` names none: a developer's computer, `cargo run -p bails-site`.
pub const DEFAULT_DOMAIN: &str = "localhost:3000";

/// How many entries each visitor's guestbook keeps.
const GUESTBOOK_ENTRIES: usize = 50;

/// How many pages of 4 KiB each visitor's database of the CRUD example may grow to: 512 KiB, some thousands of
/// products; past it, SQLite refuses to add any.
const CRUD_PAGES: u32 = 128;

/// How many tasks each visitor's board keeps, of [`tasks::TASK_LENGTH`] characters at most each.
const TASKS: usize = 50;

/// The most connections for the tasks' pushes a session may have open at once, and the site in all (#13): past the
/// first, a session's oldest ends; past the second, a new one waits.
const PUSH_CONNECTIONS: (usize, usize) = (4, 256);

/// The site: the examples, each at its host, the index at the others, behind the limits of each address.
pub async fn site(settings: Settings) -> Router {
    let limits = Arc::new(Limits::new(settings.allowance));
    let bounded = |builder: AppBuilder| {
        let builder = builder
            .mode(Mode::Production)
            .store(MemoryStore::with_limits(MemoryStoreLimits {
                pages: settings.pages,
                pages_per_session: 10,
                versions_per_page: 5,
            }))
            .session_store(MemorySessionStore::with_limit(settings.sessions))
            // Where the index is, for the bar on top of the example, and the domain of the cookie of the look a
            // visitor chose (#222).
            .extension(settings.index.clone())
            // The language a visitor chose, in the bar or on the index, kept on the same domain (#224).
            .language_cookie(settings.index.language_cookie());
        match settings.index.cookie_domain() {
            Some(domain) => builder.cookie_domain(domain),
            None => builder,
        }
        .build()
    };

    let mut hosts = HashMap::new();
    hosts.insert(
        "counter",
        example(Router::new().bails(bounded(counter::builder(Mode::Production)))),
    );
    hosts.insert(
        "coupons",
        example(Router::new().bails(bounded(coupons::builder(Mode::Production)))),
    );
    hosts.insert(
        "people",
        example(Router::new().bails(bounded(people::builder(Mode::Production)))),
    );
    hosts.insert(
        "contacts",
        example(Router::new().bails(bounded(contacts::builder(Mode::Production)))),
    );
    hosts.insert(
        "booking",
        example(Router::new().bails(bounded(booking::builder(Mode::Production)))),
    );
    hosts.insert(
        "account",
        example(Router::new().bails(bounded(account::builder(Mode::Production)))),
    );
    hosts.insert(
        "notes",
        example(Router::new().bails(bounded(notes::builder(Mode::Production)))),
    );

    let guestbooks = Arc::new(Visitors::new(settings.visitors, Arc::clone(&limits), || async {
        let book = guestbook::Guestbook::with_limit(GUESTBOOK_ENTRIES);
        for (name, message) in guestbook::FIRST_ENTRIES {
            book.add(name, message);
        }
        book
    }));
    hosts.insert(
        "guestbook",
        example(
            Router::new()
                .bails(bounded(guestbook::builder(Mode::Production)))
                .layer(from_fn_with_state(guestbooks, visit::<guestbook::Guestbook>)),
        ),
    );

    // The application's own board, which no request uses, as each brings its visitor's, whose topic is its own: what
    // a visitor does is pushed to that visitor's pages alone (#200).
    let boards = Arc::new(Visitors::new(settings.visitors, Arc::clone(&limits), || async {
        let board = tasks::Board::apart(&visitors::random_key()).with_limit(TASKS);
        for (text, by) in tasks::FIRST_TASKS {
            board.add(text, by);
        }
        board
    }));
    hosts.insert(
        "tasks",
        example(
            Router::new()
                .bails(bounded(
                    tasks::builder(Mode::Production, tasks::Board::new(), false)
                        .push_limits(PUSH_CONNECTIONS.0, PUSH_CONNECTIONS.1),
                ))
                .layer(from_fn_with_state(boards, visit::<tasks::Board>)),
        ),
    );

    // The application's own products, which no request uses, as each brings its visitor's.
    let unused = crud::product::products(crud::product::database_with(&[]).await);
    let catalogues = Arc::new(Visitors::new(settings.visitors, Arc::clone(&limits), || async {
        crud::product::products(crud_database().await)
    }));
    hosts.insert(
        "crud",
        example(
            Router::new()
                .bails(bounded(crud::builder(Mode::Production, unused)))
                .layer(from_fn_with_state(catalogues, visit::<crud::product::Products>)),
        ),
    );

    let sites = Arc::new(Sites {
        hosts,
        index: index::router(settings.index.clone()),
    });
    Router::new()
        .fallback(dispatch)
        .with_state(sites)
        .layer(from_fn_with_state(limits, limits::limit))
}

/// A database of the CRUD example with its catalogue, which may grow to 128 pages of 4 KiB, some thousands of
/// products; past it, SQLite refuses to add any.
pub async fn crud_database() -> sqlx::SqlitePool {
    let pool = crud::product::database().await;
    // The pool's one connection holds the database, so the pragma holds for as long as it.
    sqlx::query(&format!("PRAGMA max_page_count = {CRUD_PAGES}"))
        .execute(&pool)
        .await
        .expect("SQLite takes the pragma");
    pool
}

/// An example's router: the favicon's files and the robots' file, and `app` for the rest. Robots stay out of the
/// examples: their pages make sessions and states.
fn example(app: Router) -> Router {
    favicon::routes()
        .route("/robots.txt", get(|| async { text("User-agent: *\nDisallow: /\n") }))
        .fallback_service(app)
}

/// The examples' routers by their hosts' first labels, and the index's.
struct Sites {
    hosts: HashMap<&'static str, Router>,
    index: Router,
}

/// Passes the request to its example's router, by the first label of its host, or to the index's.
async fn dispatch(State(sites): State<Arc<Sites>>, request: Request) -> Response {
    let label = host(&request).and_then(|host| host.split('.').next().map(str::to_ascii_lowercase));
    let router = label
        .and_then(|label| sites.hosts.get(label.as_str()))
        .unwrap_or(&sites.index)
        .clone();
    router.oneshot(request).await.unwrap_or_else(|never| match never {})
}

/// The request's host, without its port: from `Host`, else from the URI, as HTTP/2 has it.
fn host(request: &Request) -> Option<&str> {
    let host = request
        .headers()
        .get(HOST)
        .and_then(|host| host.to_str().ok())
        .or_else(|| request.uri().authority().map(|authority| authority.as_str()))?;
    Some(host.rsplit_once(':').map_or(host, |(name, _)| name))
}

pub(crate) fn text(content: &'static str) -> Response {
    (
        [
            (CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8")),
            (X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
        ],
        content,
    )
        .into_response()
}
