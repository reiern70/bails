//! Bails' examples online (#175): one process that serves each example at a host of its own, `people.bails.<domain>`,
//! and the showcase, whose home links them, at every other host, `bails.<domain>` (#505).
//!
//! A host per example, rather than a path, because a Bails application writes its URLs from the site's root (its
//! assets and the client's paths under `/_bails/`, its cookies at `Path=/`): until it can run under a base path
//! (#199), two applications cannot share one host. The site picks the example by the first label of the request's
//! `Host`, so it runs the same on `people.localhost:3000` as behind Caddy at `people.bails.<domain>`.
//!
//! Each example is the application its crate builds, in [`Mode::Production`], with stores bounded for a server of
//! little memory ([`Settings`]): its pages' states and its sessions in memory, reset at every start, and its secret
//! made anew at every start, so the site needs no key. The guestbook, the showcase's CRUD demo and the tasks keep what visitors
//! write: each visitor gets a copy of its own ([`visitors`]), so nothing one writes reaches another, and the copies are
//! bounded too. The tasks push what a visitor does to the other pages open on the same list: each visitor's board has
//! a topic of its own (#200), so a push reaches that visitor's pages alone. Each address gets a limited number of
//! requests and of new visitors ([`limits`]). The site logs no request and keeps nothing about its visitors but those
//! counts and copies, in memory, and how many came each day, on disk ([`visits`]).
//!
//! The album and the claims keep the files visitors send, on disk ([`files`]): each visitor in a folder of its own,
//! with a limit of bytes, deleted with the visitor, a limit of folders, and the pieces and forms on their way bounded
//! too (#200).

pub mod files;
pub mod limits;
pub mod visitors;
pub mod visits;

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use antilia_widgets::upload::{DiskStore, Uploads};
use axum::Router;
use axum::extract::{Request, State};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use bails::state::{BackedStore, Backing, FileBacking, FileLimits, MemoryStoreLimits, Queued};
use bails::{AppBuilder, MemorySessionStore, Mode};
use bails_axum::RouterExt;
use http::header::{CONTENT_TYPE, HOST, LOCATION, X_CONTENT_TYPE_OPTIONS};
use http::{HeaderValue, StatusCode};
use tokio::sync::Semaphore;
use tower::ServiceExt;

use files::{BoundedStore, Root, Visit, VisitorFolders, gate};
use limits::{Allowance, Limits};
use site_bar::{SiteExamples, SiteIndex};
use visitors::{Visitors, visit};
use visits::Visits;

/// The site's own host, `bails.<domain>`, serves the showcase (#505); its old host's first label, which leads there.
pub const SHOWCASE: &str = "showcase";

/// The other examples the site serves, each at a host of its own and linked from the showcase's home (#505), by their
/// hosts' first labels.
pub const EXAMPLES: [&str; 12] = [
    "people",
    "guestbook",
    "booking",
    "coupons",
    "album",
    "claims",
    "contacts",
    "account",
    "notes",
    "themes",
    "counter",
    "tasks",
];

/// The most bytes of the path and query a redirect from the showcase's old host keeps; past them, it leads to `/`.
const REDIRECTED_PATH: usize = 2048;

/// How much the site keeps, and where; [`Settings::default`] fits a container of 128 MB.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// What each address may ask.
    pub allowance: Allowance,
    /// Visitors whose copy of the data the guestbook, the showcase's CRUD demo and the tasks keep, each.
    pub visitors: usize,
    /// Visitors whose folder the album and the claims keep, each (#200); [`FORMS_WITH_FILES`] more folders, of
    /// visitors gone whose requests still run, may be there, and past those a new one keeps nothing.
    pub file_visitors: usize,
    /// The folder of the files of the album and the claims (#200), whose folders `album` and `claims` the site
    /// empties at start; with none, a new one in the system's temporary folder, deleted with the site.
    pub files: Option<PathBuf>,
    /// Page instances each example keeps, of all its sessions.
    pub pages: usize,
    /// Sessions each example keeps.
    pub sessions: usize,
    /// The site's own host, `bails.<domain>`, the showcase's (#505), each example at a host under it (#222): the
    /// examples' links and their bar's, and the domain of the cookie of the look a visitor chose, come from it, never
    /// from a request.
    pub index: SiteIndex,
}

impl Default for Settings {
    /// The [default allowance](Allowance::default); 48 visitors' copies, and 8 visitors' folders; 256 pages and 1000
    /// sessions an example; the files in a temporary folder; the site's own host `localhost:3000`.
    fn default() -> Self {
        Self {
            allowance: Allowance::default(),
            visitors: 48,
            file_visitors: 8,
            files: None,
            pages: 256,
            sessions: 1000,
            index: SiteIndex::new(DEFAULT_DOMAIN).expect("the default domain is a host"),
        }
    }
}

impl Settings {
    /// The default settings, changed by the environment's `BAILS_SITE_BURST`, `BAILS_SITE_PER_SECOND`,
    /// `BAILS_SITE_NEW_VISITORS` (in 10 minutes), `BAILS_SITE_VISITORS`, `BAILS_SITE_FILE_VISITORS`,
    /// `BAILS_SITE_PAGES`, `BAILS_SITE_SESSIONS`, `BAILS_SITE_FILES`, the folder of the files (#200), and
    /// `BAILS_SITE_DOMAIN`, the site's own host (#222); a value that is no number, or no host, is an error that names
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
            file_visitors: read("BAILS_SITE_FILE_VISITORS", default.file_visitors)?,
            files: std::env::var_os("BAILS_SITE_FILES")
                .filter(|folder| !folder.is_empty())
                .map(PathBuf::from),
            pages: read("BAILS_SITE_PAGES", default.pages)?,
            sessions: read("BAILS_SITE_SESSIONS", default.sessions)?,
            index: match std::env::var("BAILS_SITE_DOMAIN") {
                Ok(domain) if !domain.trim().is_empty() => SiteIndex::new(domain.trim()).ok_or_else(|| {
                    "BAILS_SITE_DOMAIN must be the site's own host, such as bails.example.com, with an optional port"
                        .to_owned()
                })?,
                _ => default.index,
            },
        })
    }
}

/// The site's own host when `BAILS_SITE_DOMAIN` names none: a developer's computer, `cargo run -p bails-site`.
pub const DEFAULT_DOMAIN: &str = "localhost:3000";

/// How many entries each visitor's guestbook keeps.
const GUESTBOOK_ENTRIES: usize = 50;

/// How many pages of 4 KiB each visitor's database of the showcase's CRUD demo may grow to: 512 KiB, some thousands of
/// products; past it, SQLite refuses to add any.
const CRUD_PAGES: u32 = 128;

/// How many tasks each visitor's board keeps, of [`tasks::TASK_LENGTH`] characters at most each.
const TASKS: usize = 50;

/// The most connections for the tasks' pushes a session may have open at once, and the site in all (#13): past the
/// first, a session's oldest ends; past the second, a new one waits.
const PUSH_CONNECTIONS: (usize, usize) = (4, 256);

/// The most bytes each visitor's folder of the album holds: a whole album, four photos of 8 MiB and the notes, and
/// some more.
pub const ALBUM_VISITOR_BYTES: u64 = 40 * 1024 * 1024;

/// The most bytes the pieces of the album's uploads take together, of every visitor, until they are saved or expire.
pub const ALBUM_INCOMING_BYTES: u64 = 96 * 1024 * 1024;

/// How long an upload of the album that stopped is kept.
const ALBUM_UPLOAD_EXPIRY: Duration = Duration::from_secs(15 * 60);

/// How many uploads of the album a session may have unfinished at once: four photos and the notes.
const ALBUM_UNFINISHED: usize = 5;

/// The most bytes the files of an album's form sent whole may be: four photos of 8 MiB, the notes, and some more.
const ALBUM_FILES: u64 = 33 * 1024 * 1024;

/// The most bytes each visitor's folder of the claims holds: a whole claim, a photo of 5 MiB and attachments of 20 MiB,
/// and some more.
pub const CLAIMS_VISITOR_BYTES: u64 = 30 * 1024 * 1024;

/// The most bytes the files of a claim may be together, and the most files.
const CLAIMS_FILES: (u64, usize) = (26 * 1024 * 1024, 1 + claims::ATTACHMENTS);

/// How many forms with files the album and the claims take at once, each: their files wait on disk while their
/// requests last.
pub const FORMS_WITH_FILES: usize = 4;

/// The most bytes the files of the album's forms may take at once in its spool, all of them, and those of one session
/// (#307): two forms' files whole, and one.
pub const ALBUM_SPOOL: (u64, u64) = (2 * ALBUM_FILES, ALBUM_FILES);

/// The most bytes the files of the claims may take at once in their spool, all of them, and those of one session
/// (#307): two claims' files whole, and one.
pub const CLAIMS_SPOOL: (u64, u64) = (2 * CLAIMS_FILES.0, CLAIMS_FILES.0);

/// What the examples' pages take on disk, in the folder `pages` of the files (#568, #576): 4 MiB a session, 256 MiB in
/// all, 20 pages a session and 10 versions a page, twice what memory keeps.
const PAGES_ON_DISK: FileLimits = FileLimits {
    bytes_per_session: 4 * 1024 * 1024,
    bytes: 256 * 1024 * 1024,
    pages_per_session: 20,
    versions_per_page: 10,
    bytes_per_tab: u64::MAX,
    pages_per_tab: usize::MAX,
};

/// How often what expired of the pages on disk is removed.
const PAGES_CLEAN_UP: Duration = Duration::from_secs(10 * 60);

/// How many writes of pages wait for the disk at most; past them, a request writes the oldest.
const PAGES_QUEUED: usize = 1024;

/// The site: the examples, each at its host, the showcase at the others, behind the limits of each address. An error
/// when the folder of the files cannot be made ready.
pub async fn site(settings: Settings) -> io::Result<Router> {
    Ok(site_and_pages(settings).await?.0)
}

/// The site, as [`site`] makes it, the queue of its pages' writes to disk, which the site closes when it stops (#568),
/// and the count of its visits, which it saves then (#1370).
pub async fn site_and_pages(settings: Settings) -> io::Result<(Router, Queued<FileBacking>, Arc<Visits>)> {
    let limits = Arc::new(Limits::new(settings.allowance));
    let root = Arc::new(match &settings.files {
        Some(folder) => Root::at(folder)?,
        None => Root::temporary()?,
    });
    let pages = Queued::new(
        FileBacking::with_limits(root.path().join("pages"), PAGES_ON_DISK)?,
        PAGES_QUEUED,
    );
    write_pages(&pages)?;
    let visits = Arc::new(Visits::open(root.path())?);
    visits::keep_saving(&visits)?;
    let bounded = |builder: AppBuilder| {
        let builder = builder
            .mode(Mode::Production)
            .store(BackedStore::new(pages.clone()).limits(MemoryStoreLimits {
                pages: settings.pages,
                pages_per_session: 10,
                versions_per_page: 5,
                pages_per_tab: usize::MAX,
            }))
            .session_store(MemorySessionStore::with_limit(settings.sessions))
            // The site's own host, for the bar on top of the example, and the domain of the cookie of the look a
            // visitor chose (#222).
            .extension(settings.index.clone())
            // The language a visitor chose, in the bar or on the showcase, kept on the same domain (#224).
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
    hosts.insert(
        "themes",
        example(Router::new().bails(bounded(themes::builder(Mode::Production)))),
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

    // The album: the pieces of every visitor's uploads in one store, bounded, each upload its session's alone; the
    // photos saved in the visitor's folder, which each request brings, as the application has none (#200).
    let album = root.example("album", &["incoming", "spool", "visitors"])?;
    let uploads = Uploads::builder(BoundedStore::new(
        DiskStore::new(album.join("incoming"))?,
        ALBUM_INCOMING_BYTES,
    ))
    .chunk_size(album::PIECE)
    .expiry(ALBUM_UPLOAD_EXPIRY)
    .max_unfinished(ALBUM_UNFINISHED)
    .build();
    let albums = VisitorFolders::new(
        Arc::clone(&root),
        album.join("visitors"),
        ALBUM_VISITOR_BYTES,
        settings.file_visitors + FORMS_WITH_FILES,
    );
    let albums = Arc::new(
        Visitors::new(settings.file_visitors, Arc::clone(&limits), move || {
            let made = albums.make();
            let folder = album::Folder::new(made.path).with_limit(made.limit);
            async move {
                Visit {
                    folder,
                    keep: made.keep,
                }
            }
        })
        .put_with(files::put::<album::Folder>),
    );
    hosts.insert(
        "album",
        example(
            Router::new()
                .bails(bounded(
                    album::builder(Mode::Production, uploads, None)
                        .upload_dir(album.join("spool"))
                        .upload_room(ALBUM_SPOOL.0)
                        .upload_room_per_session(ALBUM_SPOOL.1)
                        .file_limit(ALBUM_FILES),
                ))
                .layer(from_fn_with_state(albums, visit::<Visit<album::Folder>>))
                .layer(from_fn_with_state(Arc::new(Semaphore::new(FORMS_WITH_FILES)), gate)),
        ),
    );

    // The claims: their files wait for their requests in the spool, a few forms at once, and are kept in the visitor's
    // folder, which each request brings (#200).
    let claims = root.example("claims", &["spool", "visitors"])?;
    let folders = VisitorFolders::new(
        Arc::clone(&root),
        claims.join("visitors"),
        CLAIMS_VISITOR_BYTES,
        settings.file_visitors + FORMS_WITH_FILES,
    );
    let visitors_claims = Arc::new(
        Visitors::new(settings.file_visitors, Arc::clone(&limits), move || {
            let made = folders.make();
            let folder = claims::Folder::new(made.path).with_limit(made.limit);
            async move {
                Visit {
                    folder,
                    keep: made.keep,
                }
            }
        })
        .put_with(files::put::<claims::Folder>),
    );
    hosts.insert(
        "claims",
        example(
            Router::new()
                .bails(bounded(
                    claims::builder(Mode::Production, None)
                        .upload_dir(claims.join("spool"))
                        .upload_room(CLAIMS_SPOOL.0)
                        .upload_room_per_session(CLAIMS_SPOOL.1)
                        .file_limit(CLAIMS_FILES.0)
                        .file_count_limit(CLAIMS_FILES.1),
                ))
                .layer(from_fn_with_state(visitors_claims, visit::<Visit<claims::Folder>>))
                .layer(from_fn_with_state(Arc::new(Semaphore::new(FORMS_WITH_FILES)), gate)),
        ),
    );

    // The showcase's own products, which no request to its CRUD demo uses, as each brings its visitor's.
    let unused = showcase::product::products(showcase::product::database_with(&[]).await);
    let catalogues = Arc::new(Visitors::new(settings.visitors, Arc::clone(&limits), || async {
        showcase::product::products(crud_database().await)
    }));

    let sites = Arc::new(Sites {
        hosts,
        showcase: served(
            Router::new()
                .bails(bounded(
                    showcase::builder_with_products(Mode::Production, unused).extension(SiteExamples(&EXAMPLES)),
                ))
                .layer(from_fn_with_state(catalogues, visit_crud)),
            SHOWCASE_ROBOTS,
            favicon::widgets_routes(),
        ),
        domain: settings.index.domain().to_owned(),
    });
    let router = Router::new()
        .fallback(dispatch)
        .with_state(sites)
        .layer(from_fn_with_state(Arc::clone(&visits), visits::count))
        .layer(from_fn_with_state(limits, limits::limit));
    Ok((router, pages, visits))
}

/// Writes the queue of `pages` to disk on a thread of its own, and removes what expired there every
/// [`PAGES_CLEAN_UP`] on another, while the process runs.
fn write_pages(pages: &Queued<FileBacking>) -> io::Result<()> {
    let runtime = tokio::runtime::Handle::current();
    if let Some(writer) = pages.writer() {
        let runtime = runtime.clone();
        std::thread::Builder::new()
            .name("site-pages".into())
            .spawn(move || runtime.block_on(writer))?;
    }
    let pages = pages.clone();
    std::thread::Builder::new()
        .name("site-pages-clean-up".into())
        .spawn(move || {
            loop {
                std::thread::sleep(PAGES_CLEAN_UP);
                if let Err(error) = runtime.block_on(pages.clean_up()) {
                    eprintln!("bails-site: the pages on disk were not cleaned up: {error}");
                }
            }
        })?;
    Ok(())
}

/// The path of the showcase's CRUD demo, whose page and events alone bring a visitor's products.
pub const CRUD_PATH: &str = "/crud";

/// Puts the visitor's products into a request for the showcase's CRUD demo, as [`visit`] does; the showcase's other
/// pages make no visitor.
async fn visit_crud(
    visitors: State<Arc<Visitors<showcase::product::Products>>>,
    request: Request,
    next: Next,
) -> Response {
    if request.uri().path() == CRUD_PATH {
        visit(visitors, request, next).await
    } else {
        next.run(request).await
    }
}

/// A database of the showcase's CRUD demo with its catalogue, which may grow to 128 pages of 4 KiB, some thousands of
/// products; past it, SQLite refuses to add any.
pub async fn crud_database() -> sqlx::SqlitePool {
    let pool = showcase::product::database().await;
    // The pool's one connection holds the database, so the pragma holds for as long as it.
    sqlx::query(sqlx::AssertSqlSafe(format!("PRAGMA max_page_count = {CRUD_PAGES}")))
        .execute(&pool)
        .await
        .expect("SQLite takes the pragma");
    pool
}

/// The robots' file of the examples: their pages make sessions and states.
const ROBOTS: &str = "User-agent: *\nDisallow: /\n";

/// The robots' file of the showcase at the site's own host (#508): its home alone, Bails' main page.
const SHOWCASE_ROBOTS: &str = "User-agent: *\nAllow: /$\nDisallow: /\n";

/// An example's router: the favicon's files and the robots' file, [`ROBOTS`], and `app` for the rest.
fn example(app: Router) -> Router {
    served(app, ROBOTS, favicon::routes())
}

/// The favicon's files, `icons`, the robots' file, `robots`, and `app` for the rest.
fn served(app: Router, robots: &'static str, icons: Router) -> Router {
    icons
        .route("/robots.txt", get(move || async move { text(robots) }))
        .fallback_service(app)
}

/// The examples' routers by their hosts' first labels, the showcase's, and the site's own host.
struct Sites {
    hosts: HashMap<&'static str, Router>,
    showcase: Router,
    domain: String,
}

/// Passes the request to its example's router, by the first label of its host, or to the showcase's; the showcase's
/// old host leads to the site's own, with the same path, for good.
async fn dispatch(State(sites): State<Arc<Sites>>, request: Request) -> Response {
    let label = host(&request).and_then(|host| host.split('.').next().map(str::to_ascii_lowercase));
    if label.as_deref() == Some(SHOWCASE) {
        return moved(&sites.domain, &request);
    }
    let router = label
        .and_then(|label| sites.hosts.get(label.as_str()))
        .unwrap_or(&sites.showcase)
        .clone();
    router.oneshot(request).await.unwrap_or_else(|never| match never {})
}

/// A permanent redirect to the same path and query at `domain`, the one the site was configured with, never one the
/// request names.
fn moved(domain: &str, request: &Request) -> Response {
    let path = request
        .uri()
        .path_and_query()
        .map_or("/", |path| path.as_str())
        .trim_start_matches('/');
    let path = if path.len() > REDIRECTED_PATH { "" } else { path };
    let location =
        HeaderValue::from_str(&format!("//{domain}/{path}")).unwrap_or_else(|_| HeaderValue::from_static("/"));
    (StatusCode::MOVED_PERMANENTLY, [(LOCATION, location)]).into_response()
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
