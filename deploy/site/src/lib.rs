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
//! made anew at every start, so the site needs no key. The guestbook and the CRUD example keep what visitors write:
//! each visitor gets a copy of its own ([`visitors`]), so nothing one writes reaches another, and the copies are
//! bounded too. Each address gets a limited number of requests and of new visitors ([`limits`]). The site logs no
//! request and keeps nothing about its visitors but those counts and copies, in memory.
//!
//! The examples that keep visitors' files or push to every visitor (tasks, album and claims) are left out until they
//! keep visitors apart (#200).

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
use http::header::{CACHE_CONTROL, CONTENT_TYPE, HOST, X_CONTENT_TYPE_OPTIONS};
use http::{HeaderValue, StatusCode};
use tower::ServiceExt;

use limits::{Allowance, Limits};
use visitors::{Visitors, visit};

/// Each example the site serves: the first label of its host, and what it shows, for the index.
pub const EXAMPLES: [(&str, &str); 9] = [
    (
        "crud",
        "A shop's products in SQLite: listed, searched, sorted, paged, created, edited and deleted.",
    ),
    (
        "counter",
        "A number and the links that change it, over plain POST and over Ajax.",
    ),
    (
        "guestbook",
        "Messages a page at a time, a form that checks them, in English and Spanish.",
    ),
    (
        "people",
        "A thousand people in a data table loaded as JSON, and the same table rendered on the server.",
    ),
    (
        "contacts",
        "An address book whose contacts are added in dialogs the server opens and closes.",
    ),
    (
        "booking",
        "A booking form with auto-completes, drop-downs, date pickers and chips.",
    ),
    (
        "account",
        "An account's settings in tabs rendered by Ajax, and a wizard that invites someone.",
    ),
    (
        "notes",
        "A notebook with a menu bar and a side menu whose items update the page.",
    ),
    (
        "coupons",
        "Discount codes, each with a button that copies it, and the page's look changed by Ajax.",
    ),
];

/// How much the site keeps; [`Settings::default`] fits a container of 128 MB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// What each address may ask.
    pub allowance: Allowance,
    /// Visitors whose copy of the data the guestbook and the CRUD example keep, each.
    pub visitors: usize,
    /// Page instances each example keeps, of all its sessions.
    pub pages: usize,
    /// Sessions each example keeps.
    pub sessions: usize,
}

impl Default for Settings {
    /// The [default allowance](Allowance::default); 48 visitors' copies; 256 pages and 1000 sessions an example.
    fn default() -> Self {
        Self {
            allowance: Allowance::default(),
            visitors: 48,
            pages: 256,
            sessions: 1000,
        }
    }
}

impl Settings {
    /// The default settings, changed by the environment's `BAILS_SITE_BURST`, `BAILS_SITE_PER_SECOND`,
    /// `BAILS_SITE_NEW_VISITORS` (in 10 minutes), `BAILS_SITE_VISITORS`, `BAILS_SITE_PAGES` and
    /// `BAILS_SITE_SESSIONS`; a value that is no number is an error that names it.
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
        })
    }
}

/// How many entries each visitor's guestbook keeps.
const GUESTBOOK_ENTRIES: usize = 50;

/// How many pages of 4 KiB each visitor's database of the CRUD example may grow to: 512 KiB, some thousands of
/// products; past it, SQLite refuses to add any.
const CRUD_PAGES: u32 = 128;

/// The site: the examples, each at its host, the index at the others, behind the limits of each address.
pub async fn site(settings: Settings) -> Router {
    let limits = Arc::new(Limits::new(settings.allowance));
    let bounded = |builder: AppBuilder| {
        builder
            .mode(Mode::Production)
            .store(MemoryStore::with_limits(MemoryStoreLimits {
                pages: settings.pages,
                pages_per_session: 10,
                versions_per_page: 5,
            }))
            .session_store(MemorySessionStore::with_limit(settings.sessions))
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

    let sites = Arc::new(Sites { hosts, index: index() });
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

/// The index's router: its page, its style sheet, the logo, the favicon's files and the robots' file.
fn index() -> Router {
    const LOGO: &[u8] = include_bytes!("../../../docs/logo/bails-horizontal.svg");
    const LOGO_DARK: &[u8] = include_bytes!("../../../docs/logo/bails-horizontal-dark.svg");
    favicon::routes()
        .route("/", get(index_page))
        .route(
            "/site.css",
            get(|| async { file("text/css; charset=utf-8", include_bytes!("site.css")) }),
        )
        .route("/logo.svg", get(|| async { file("image/svg+xml", LOGO) }))
        .route("/logo-dark.svg", get(|| async { file("image/svg+xml", LOGO_DARK) }))
        .route("/robots.txt", get(|| async { text("User-agent: *\nDisallow:\n") }))
        .fallback(|| async { (StatusCode::NOT_FOUND, text("Not found.\n")) })
}

/// The index's page: what Bails is, and a link to each example at its host, made from the request's own.
async fn index_page(request: Request) -> Response {
    let Some(host) = request
        .headers()
        .get(HOST)
        .and_then(|host| host.to_str().ok())
        .or_else(|| request.uri().authority().map(|authority| authority.as_str()))
        .filter(|host| is_host(host))
    else {
        return (StatusCode::BAD_REQUEST, text("Bad host.\n")).into_response();
    };
    let examples: String = EXAMPLES
        .iter()
        .map(|(name, what)| {
            format!(
                "<li><a href=\"//{name}.{host}/\">{name}</a> <span>{what}</span></li>\n",
                host = host
            )
        })
        .collect();
    let page = include_str!("index.html").replace("{examples}", &examples);
    let mut response = (
        [
            (CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8")),
            (CACHE_CONTROL, HeaderValue::from_static("no-cache")),
        ],
        page,
    )
        .into_response();
    let headers = response.headers_mut();
    headers.insert(
        "content-security-policy",
        HeaderValue::from_static(
            "default-src 'none'; style-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'; \
             frame-ancestors 'self'",
        ),
    );
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    response
}

/// Whether `host` is a host name with an optional port, nothing that would need escaping in the page.
fn is_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b':'))
}

fn file(content_type: &'static str, content: &'static [u8]) -> Response {
    (
        [
            (CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (CACHE_CONTROL, HeaderValue::from_static("public, max-age=3600")),
            (X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
        ],
        content,
    )
        .into_response()
}

fn text(content: &'static str) -> Response {
    (
        [
            (CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8")),
            (X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
        ],
        content,
    )
        .into_response()
}
