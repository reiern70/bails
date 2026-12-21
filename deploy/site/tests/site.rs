//! The site as Caddy reaches it: each example at its host, the showcase at the others and its old host leading there,
//! each visitor with a copy of its own of the guestbook and of the tasks, whose pushes reach that visitor's pages
//! alone, and a folder of its own for the files of the album and the claims, never served and deleted with the
//! visitor; the limits of each address. The showcase and the examples in the language a visitor chose.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use bails_site::limits::Allowance;
use bails_site::visitors::random_key;
use bails_site::visits::{self, Day};
use bails_site::{EXAMPLES, FORMS_WITH_FILES, Settings, crud_database, site, site_and_pages};
use http::header::{ACCEPT_LANGUAGE, CONTENT_TYPE, COOKIE, LOCATION, ORIGIN, RETRY_AFTER, SET_COOKIE};
use http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use site_bar::SiteIndex;
use tokio::sync::mpsc;
use tower::ServiceExt;

/// An answer, its body read whole.
struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

impl Answer {
    /// The `name=value` pairs of the cookies it sets.
    fn cookies(&self) -> Vec<String> {
        self.headers
            .get_all(SET_COOKIE)
            .iter()
            .map(|cookie| cookie.to_str().unwrap().split(';').next().unwrap().to_owned())
            .collect()
    }

    /// The `value` of the element whose `name` attribute is `name`, in its body.
    fn field(&self, name: &str) -> String {
        let at = self.body.find(&format!("name=\"{name}\" value=\"")).unwrap() + name.len() + 15;
        self.body[at..at + self.body[at..].find('"').unwrap()].to_owned()
    }
}

async fn send(site: &Router, request: Request<Body>) -> Answer {
    let response = site.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    Answer {
        status,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

/// A `GET` of `path` at `host`, from `address`, with `cookies`.
async fn get(site: &Router, host: &str, path: &str, address: &str, cookies: &[String]) -> Answer {
    let mut request = Request::get(path)
        .header("host", host)
        .header("x-forwarded-for", address);
    if !cookies.is_empty() {
        request = request.header(COOKIE, cookies.join("; "));
    }
    send(site, request.body(Body::empty()).unwrap()).await
}

fn settings() -> Settings {
    Settings::default()
}

/// The site at `bails.example.com`.
fn at_example_com() -> Settings {
    Settings {
        index: SiteIndex::new("bails.example.com").unwrap(),
        ..settings()
    }
}

/// A `GET` of `/` at `host`, with `headers`.
async fn get_with(site: &Router, host: &str, headers: &[(&str, &str)]) -> Answer {
    let mut request = Request::get("/")
        .header("host", host)
        .header("x-forwarded-for", "203.0.113.10");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    send(site, request.body(Body::empty()).unwrap()).await
}

#[tokio::test]
async fn the_showcase_answers_at_the_sites_own_host_and_links_every_other_example_under_its_domain() {
    let site = site(at_example_com()).await.unwrap();
    // The showcase answers at any host that is not an example's, and its links never come from the request's.
    for host in ["bails.example.com", "elsewhere.test", "bails.example.com\"><script>"] {
        let home = get(&site, host, "/", "203.0.113.1", &[]).await;
        assert_eq!(home.status, StatusCode::OK, "{host}");
        assert!(home.body.contains("/_bails/client-"), "{host}: a page of Bails");
        assert!(
            home.body.contains("Bails examples"),
            "{host}: the category of the examples"
        );
        for name in EXAMPLES {
            assert!(
                home.body.contains(&format!("href=\"//{name}.bails.example.com/\"")),
                "{name}: {}",
                home.body
            );
        }
        assert!(
            home.body
                .contains("data-description=\"A number and the links that change it, over plain POST and over Ajax.\"")
        );
        assert!(!home.body.contains("elsewhere"), "{host}");
        assert!(!home.body.contains("\"><script>"), "{host}");
    }
    // Robots may read the home alone, Bails' main page (#508).
    let robots = get(&site, "bails.example.com", "/robots.txt", "203.0.113.1", &[]).await;
    assert_eq!(robots.body, "User-agent: *\nAllow: /$\nDisallow: /\n");

    let local = bails_site::site(settings()).await.unwrap();
    let home = get(&local, "localhost:3000", "/", "203.0.113.1", &[]).await;
    assert!(home.body.contains("href=\"//people.localhost:3000/\""), "{}", home.body);
}

#[tokio::test]
async fn the_showcases_old_host_leads_to_the_sites_own_for_good_with_the_same_path() {
    let site = site(at_example_com()).await.unwrap();
    let long = format!("/{}", "a".repeat(2100));
    for (host, path, location) in [
        ("showcase.bails.example.com", "/", "//bails.example.com/"),
        (
            "showcase.bails.example.com",
            "/dropdown?tab=2",
            "//bails.example.com/dropdown?tab=2",
        ),
        ("SHOWCASE.elsewhere.test", "/looks", "//bails.example.com/looks"),
        (
            "showcase.bails.example.com",
            "//elsewhere.test/x",
            "//bails.example.com/elsewhere.test/x",
        ),
        ("showcase.bails.example.com", &long, "//bails.example.com/"),
    ] {
        let moved = get(&site, host, path, "203.0.113.1", &[]).await;
        assert_eq!(moved.status, StatusCode::MOVED_PERMANENTLY, "{host}{path}");
        assert_eq!(moved.headers[LOCATION], location, "{host}{path}");
        assert!(moved.cookies().is_empty(), "{host}{path}");
    }
}

#[tokio::test]
async fn each_example_answers_at_its_host_and_keeps_robots_out() {
    let site = site(settings()).await.unwrap();
    for name in EXAMPLES {
        let host = format!("{name}.bails.example.com");
        let page = get(&site, &host, "/", "203.0.113.2", &[]).await;
        assert_eq!(page.status, StatusCode::OK, "{name}: {}", page.body);
        assert!(page.body.contains("/_bails/client-"), "{name} is a page of Bails");
        assert_eq!(page.headers["x-frame-options"], "SAMEORIGIN", "{name}");
        assert_eq!(page.headers["x-content-type-options"], "nosniff", "{name}");
        assert!(
            !page.body.contains("bails:path"),
            "{name} runs in production mode: {}",
            page.body
        );
        let robots = get(&site, &host, "/robots.txt", "203.0.113.2", &[]).await;
        assert_eq!(robots.body, "User-agent: *\nDisallow: /\n", "{name}");
        let icon = get(&site, &host, "/favicon.svg", "203.0.113.2", &[]).await;
        assert_eq!(icon.headers[CONTENT_TYPE], "image/svg+xml", "{name}");
    }
}

#[tokio::test]
async fn a_new_visitor_gets_a_random_host_only_cookie() {
    let site = site(settings()).await.unwrap();
    let page = get(&site, "bails.example.com", "/crud", "203.0.113.3", &[]).await;
    let cookie = page
        .headers
        .get_all(SET_COOKIE)
        .iter()
        .map(|cookie| cookie.to_str().unwrap())
        .find(|cookie| cookie.starts_with("bails-visitor="))
        .unwrap()
        .to_owned();
    let (pair, attributes) = cookie.split_once("; ").unwrap();
    let value = pair.strip_prefix("bails-visitor=").unwrap();
    assert_eq!(value.len(), 32);
    assert!(value.bytes().all(|byte| byte.is_ascii_hexdigit()), "{value}");
    assert_eq!(attributes, "Path=/; Secure; HttpOnly; SameSite=Lax");
    assert!(
        page.body.contains("Chef&#39;s knife") || page.body.contains("Garden hose"),
        "the catalogue"
    );

    let again = get(&site, "bails.example.com", "/crud", "203.0.113.3", &page.cookies()).await;
    assert!(
        !again
            .cookies()
            .iter()
            .any(|cookie| cookie.starts_with("bails-visitor=")),
        "a known visitor gets no new cookie"
    );
    let home = get(&site, "bails.example.com", "/", "203.0.113.3", &[]).await;
    assert!(
        !home.cookies().iter().any(|cookie| cookie.starts_with("bails-visitor=")),
        "the showcase's other pages make no visitor"
    );
    let client = page
        .body
        .split("src=\"/_bails/")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let asset = get(
        &site,
        "bails.example.com",
        &format!("/_bails/{client}"),
        "203.0.113.4",
        &[],
    )
    .await;
    assert_eq!(asset.status, StatusCode::OK);
    assert!(asset.cookies().is_empty(), "Bails' own resources make no visitor");
}

#[tokio::test]
async fn one_visitor_never_sees_what_another_wrote() {
    let site = site(settings()).await.unwrap();
    let host = "guestbook.bails.example.com";
    let page = get(&site, host, "/", "203.0.113.5", &[]).await;
    let ana = page.cookies();
    let form = format!(
        "bails-state={}&bails-token={}&name=Ana&message=Only+for+Ana&sign=",
        page.field("bails-state"),
        page.field("bails-token"),
    );
    let signed = send(
        &site,
        Request::post("/?e=form.submit")
            .header("host", host)
            .header("origin", format!("https://{host}"))
            .header("x-forwarded-for", "203.0.113.5")
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(COOKIE, ana.join("; "))
            .body(Body::from(form))
            .unwrap(),
    )
    .await;
    assert_eq!(signed.status, StatusCode::SEE_OTHER, "{}", signed.body);
    assert!(signed.headers.contains_key(LOCATION));

    let anas = get(&site, host, "/entries.json", "203.0.113.5", &ana).await;
    assert!(anas.body.contains("Only for Ana"), "{}", anas.body);
    let others = get(&site, host, "/entries.json", "203.0.113.6", &[]).await;
    assert_eq!(others.status, StatusCode::OK);
    assert!(others.body.contains("Ana"), "the first entries: {}", others.body);
    assert!(!others.body.contains("Only for Ana"), "{}", others.body);
}

/// The value of the attribute `name` of the first element that has it, in `body`, its `&amp;` read.
fn attribute(body: &str, name: &str) -> String {
    let start = format!("{name}=\"");
    let at = body.find(&start).unwrap_or_else(|| panic!("no {name}: {body}")) + start.len();
    body[at..at + body[at..].find('"').unwrap()].replace("&amp;", "&")
}

/// A page's connection for its pushes (#13), open: what the server sends on it, as it comes.
struct Pushes(Body);

impl Pushes {
    /// Opens the connection of the page `page` of the visitor with `cookies` at `host`, from `address`, with the
    /// tokens of its subscriptions and its mark, so it gets what was pushed to it since it rendered, as a browser's
    /// page does (#139).
    async fn open(site: &Router, host: &str, address: &str, cookies: &[String], page: &Answer) -> Pushes {
        let token = attribute(&page.body, "data-bails-push");
        let mark = attribute(&page.body, "name=\"bails-push-mark\" content");
        let query: String = form_urlencoded::Serializer::new(String::new())
            .append_pair("t", &token)
            .append_pair("mark", &mark)
            .finish();
        let response = site
            .clone()
            .oneshot(
                Request::get(format!("/_bails/push?{query}"))
                    .header("host", host)
                    .header("x-forwarded-for", address)
                    .header(COOKIE, cookies.join("; "))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        Pushes(response.into_body())
    }

    /// What the server sent within `wait`, as text.
    async fn read(&mut self, wait: Duration) -> String {
        let mut read = String::new();
        let until = tokio::time::Instant::now() + wait;
        while let Ok(Some(Ok(frame))) = tokio::time::timeout_at(until, self.0.frame()).await {
            if let Ok(data) = frame.into_data() {
                read.push_str(&String::from_utf8_lossy(&data));
            }
        }
        read
    }
}

#[tokio::test]
async fn one_visitor_never_gets_what_another_does_to_the_tasks() {
    let site = site(settings()).await.unwrap();
    let host = "tasks.bails.example.com";
    let ana_page = get(&site, host, "/", "203.0.113.11", &[]).await;
    let ana = ana_page.cookies();
    let bea_page = get(&site, host, "/?name=Bea", "203.0.113.12", &[]).await;
    let bea = bea_page.cookies();
    // Each visitor's board has a topic of its own, from the server's random numbers, never the visitor's cookie.
    let (ana_topic, bea_topic) = (
        attribute(&ana_page.body, "data-bails-push"),
        attribute(&bea_page.body, "data-bails-push"),
    );
    let topic = |token: &str| token.split('~').next().unwrap().to_owned();
    assert!(topic(&ana_topic).starts_with("tasks."), "{ana_topic}");
    assert_ne!(topic(&ana_topic), topic(&bea_topic));
    assert!(ana.iter().all(|cookie| !cookie.ends_with(&topic(&ana_topic)[6..])));

    // Ana's second tab, and Bea's page, connected.
    let tab_page = get(&site, host, "/?name=Cy", "203.0.113.11", &ana).await;
    let mut tab = Pushes::open(&site, host, "203.0.113.11", &ana, &tab_page).await;
    let mut beas = Pushes::open(&site, host, "203.0.113.12", &bea, &bea_page).await;

    let form = format!(
        "bails-state={}&bails-token={}&text=Only+for+Ana&add=",
        ana_page.field("bails-state"),
        ana_page.field("bails-token"),
    );
    let action = attribute(
        &ana_page.body[ana_page.body.find("<form class=\"new\"").unwrap()..],
        "action",
    );
    let added = send(
        &site,
        Request::post(action)
            .header("host", host)
            .header("origin", format!("https://{host}"))
            .header("x-forwarded-for", "203.0.113.11")
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(COOKIE, ana.join("; "))
            .body(Body::from(form))
            .unwrap(),
    )
    .await;
    assert_eq!(added.status, StatusCode::SEE_OTHER, "{}", added.body);
    // Ana's other tab hears of it; Bea's page does not, and her list is hers.
    let heard = tab.read(Duration::from_secs(2)).await;
    assert!(heard.contains("Only for Ana"), "{heard}");
    let unheard = beas.read(Duration::from_millis(500)).await;
    assert!(!unheard.contains("Only for Ana"), "{unheard}");
    let beas_list = get(&site, host, "/?name=Bea", "203.0.113.12", &bea).await;
    assert!(beas_list.body.contains("Water the plants"), "the first tasks");
    assert!(!beas_list.body.contains("Only for Ana"));
    let anas_list = get(&site, host, "/", "203.0.113.11", &ana).await;
    assert!(anas_list.body.contains("Only for Ana"));
}

/// A new folder for the site's files, deleted at the test's end.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Scratch {
        let path = std::env::temp_dir().join(format!("bails-site-test-{}", random_key()));
        std::fs::create_dir(&path).unwrap();
        Scratch(path)
    }

    /// The site's settings with its files here.
    fn settings(&self) -> Settings {
        Settings {
            files: Some(self.0.clone()),
            ..settings()
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The files under `folder`, at any depth, sorted, but the pages' states in its folder `pages` (#568): a symbolic link
/// is one, never followed.
fn files_in(folder: &Path) -> Vec<PathBuf> {
    let pages = folder.join("pages");
    let mut files = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                if entry.path() != pages {
                    folders.push(entry.path());
                }
            } else {
                files.push(entry.path());
            }
        }
    }
    files.sort();
    files
}

/// How many folders `folder` holds, itself.
fn folders_in(folder: &Path) -> usize {
    std::fs::read_dir(folder)
        .unwrap()
        .filter(|entry| entry.as_ref().unwrap().file_type().unwrap().is_dir())
        .count()
}

/// Waits, up to five seconds, until `done`; else fails, saying `what` it waited for.
async fn wait_until(what: &str, done: impl Fn() -> bool) {
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(tokio::time::Instant::now() < until, "{what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A photo: the start of a PNG, which tells its type, and enough bytes after it, past what a request keeps in memory,
/// that a body broken off in its middle has some of it on disk.
fn photo() -> Vec<u8> {
    let mut photo = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89".to_vec();
    photo.resize(1024 * 1024, 0);
    photo
}

/// A part of a form sent as `multipart/form-data`: a field and its value, or a file's field, name, type and bytes.
enum Part {
    Field(&'static str, String),
    File(String, &'static str, Vec<u8>),
}

/// The boundary between the parts.
const BOUNDARY: &str = "bails-site-test-boundary";

/// The body of a form of `parts`.
fn multipart(parts: &[Part]) -> Vec<u8> {
    let mut body = Vec::new();
    for part in parts {
        body.extend_from_slice(format!("--{BOUNDARY}\r\n").as_bytes());
        match part {
            Part::Field(name, value) => body.extend_from_slice(
                format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes(),
            ),
            Part::File(name, file, bytes) => {
                body.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{name}\"; filename=\"{file}\"\r\n\
                         Content-Type: image/png\r\n\r\n"
                    )
                    .as_bytes(),
                );
                body.extend_from_slice(bytes);
                body.extend_from_slice(b"\r\n");
            }
        }
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

/// A `POST` of the form of the page of the album or of the claims, at `host`, from `address`, with `cookies`.
fn form_post(host: &str, address: &str, cookies: &[String]) -> http::request::Builder {
    Request::post("/?e=page:form.submit")
        .header("host", host)
        .header(ORIGIN, format!("https://{host}"))
        .header("x-forwarded-for", address)
        .header(CONTENT_TYPE, format!("multipart/form-data; boundary={BOUNDARY}"))
        .header(COOKIE, cookies.join("; "))
}

/// A body that comes as the test sends its pieces, and breaks off with an error, or ends when the sender goes.
fn coming(pieces: mpsc::Receiver<io::Result<Vec<u8>>>) -> Body {
    Body::from_stream(futures_util::stream::unfold(pieces, |mut pieces| async move {
        pieces.recv().await.map(|piece| (piece, pieces))
    }))
}

/// An example that keeps files: its host, its folder under the site's, and the parts of its form on `page`, sent
/// whole, with a text and a photo.
struct Keeper {
    host: &'static str,
    folder: &'static str,
    parts: fn(&Answer, &str, Vec<u8>) -> Vec<Part>,
}

const KEEPERS: [Keeper; 2] = [
    Keeper {
        host: "album.bails.example.com",
        folder: "album",
        parts: |page, text, photo| {
            vec![
                Part::Field("bails-state", page.field("bails-state")),
                Part::Field("bails-token", page.field("bails-token")),
                Part::Field("title", text.to_owned()),
                Part::Field("photos.grant", page.field("photos.grant")),
                Part::File("photos".to_owned(), "beach.png", photo),
                Part::Field("save", String::new()),
            ]
        },
    },
    Keeper {
        host: "claims.bails.example.com",
        folder: "claims",
        parts: |page, text, photo| {
            // The claims' file fields have names the page signs.
            let at = page.body.find("name=\"photo~").unwrap() + 6;
            let name = page.body[at..at + page.body[at..].find('"').unwrap()].to_owned();
            vec![
                Part::Field("bails-state", page.field("bails-state")),
                Part::Field("bails-token", page.field("bails-token")),
                Part::Field("what", text.to_owned()),
                Part::File(name, "broken.png", photo),
                Part::Field("save", String::new()),
            ]
        },
    },
];

#[tokio::test]
async fn one_visitor_never_sees_nor_reaches_the_files_another_kept() {
    for keeper in KEEPERS {
        let scratch = Scratch::new();
        let site = site(scratch.settings()).await.unwrap();
        let host = keeper.host;
        let ana_page = get(&site, host, "/", "203.0.113.21", &[]).await;
        let ana = ana_page.cookies();
        let body = multipart(&(keeper.parts)(&ana_page, "Only for Ana", photo()));
        let sent = send(
            &site,
            form_post(host, "203.0.113.21", &ana).body(Body::from(body)).unwrap(),
        )
        .await;
        assert_eq!(sent.status, StatusCode::SEE_OTHER, "{host}: {}", sent.body);
        let anas = get(
            &site,
            host,
            sent.headers[LOCATION].to_str().unwrap(),
            "203.0.113.21",
            &ana,
        )
        .await;
        assert!(anas.body.contains("Only for Ana"), "{host}: {}", anas.body);
        let bea_page = get(&site, host, "/", "203.0.113.22", &[]).await;
        let bea = bea_page.cookies();
        assert!(!bea_page.body.contains("Only for Ana"), "{host}");

        // A folder for each visitor, Ana's with her photo, and nothing else anywhere: no piece, nothing spooled.
        let visitors = scratch.0.join(keeper.folder).join("visitors");
        assert_eq!(folders_in(&visitors), 2, "{host}");
        let kept = files_in(&scratch.0);
        assert_eq!(kept.len(), 1, "{host}: {kept:?}");
        assert!(kept[0].starts_with(&visitors), "{host}: {kept:?}");
        assert_eq!(std::fs::read(&kept[0]).unwrap(), photo(), "{host}");

        // Nothing kept is served: Bea, nor Ana herself, reaches it by its name, its folder's or its upload's.
        let name = kept[0].file_name().unwrap().to_str().unwrap();
        let folder = kept[0].parent().unwrap().file_name().unwrap().to_str().unwrap();
        for path in [
            format!("/{name}"),
            format!("/{folder}/{name}"),
            format!("/visitors/{folder}/{name}"),
            format!("/{}/visitors/{folder}/{name}", keeper.folder),
            format!("/uploads/{name}"),
        ] {
            for (address, cookies) in [("203.0.113.22", &bea), ("203.0.113.21", &ana)] {
                // The album's uploads take no `GET` at all; asked with tus, they tell there is no such upload.
                let asked = get(&site, host, &path, address, cookies).await;
                let none = if keeper.folder == "album" && path.starts_with("/uploads/") {
                    StatusCode::METHOD_NOT_ALLOWED
                } else {
                    StatusCode::NOT_FOUND
                };
                assert_eq!(asked.status, none, "{host}{path}");
                let asked = send(
                    &site,
                    Request::head(&path)
                        .header("host", host)
                        .header("x-forwarded-for", address)
                        .header("tus-resumable", "1.0.0")
                        .header(COOKIE, cookies.join("; "))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await;
                assert_eq!(asked.status, StatusCode::NOT_FOUND, "HEAD {host}{path}");
            }
        }
    }
}

#[tokio::test]
async fn a_forgotten_visitors_folder_goes_once_its_last_request_ended_and_a_broken_one_leaves_nothing() {
    for keeper in KEEPERS {
        let scratch = Scratch::new();
        let site = site(Settings {
            file_visitors: 1,
            ..scratch.settings()
        })
        .await
        .unwrap();
        let host = keeper.host;
        let visitors = scratch.0.join(keeper.folder).join("visitors");

        // Ana sends a photo, which comes slowly: half of it is on disk, waiting for the rest.
        let ana_page = get(&site, host, "/", "203.0.113.23", &[]).await;
        let ana = ana_page.cookies();
        let body = multipart(&(keeper.parts)(&ana_page, "Sent as Ana goes", photo()));
        let half = body.windows(8).position(|bytes| bytes == b"\x89PNG\r\n\x1a\n").unwrap() + 512 * 1024;
        let (pieces, coming_pieces) = mpsc::channel(2);
        pieces.send(Ok(body[..half].to_vec())).await.unwrap();
        let request = form_post(host, "203.0.113.23", &ana)
            .body(coming(coming_pieces))
            .unwrap();
        let sending = tokio::spawn({
            let site = site.clone();
            async move { send(&site, request).await }
        });
        wait_until("half of Ana's photo on disk", || !files_in(&scratch.0).is_empty()).await;

        // Bea comes, and Ana is forgotten, as the site keeps one visitor; her folder stays while her request runs.
        let bea_page = get(&site, host, "/", "203.0.113.24", &[]).await;
        let bea = bea_page.cookies();
        assert_eq!(folders_in(&visitors), 2, "{host}");
        pieces.send(Ok(body[half..].to_vec())).await.unwrap();
        drop(pieces);
        let sent = sending.await.unwrap();
        assert_eq!(sent.status, StatusCode::SEE_OTHER, "{host}: {}", sent.body);
        wait_until("Ana's folder gone", || folders_in(&visitors) == 1).await;
        assert_eq!(files_in(&scratch.0), Vec::<PathBuf>::new(), "{host}");

        // Bea's photo breaks off in its middle: the form is refused, without a panic, and nothing of it stays.
        let body = multipart(&(keeper.parts)(&bea_page, "Broken off", photo()));
        let (pieces, coming_pieces) = mpsc::channel(2);
        pieces.send(Ok(body[..half].to_vec())).await.unwrap();
        let request = form_post(host, "203.0.113.24", &bea)
            .body(coming(coming_pieces))
            .unwrap();
        let sending = tokio::spawn({
            let site = site.clone();
            async move { send(&site, request).await }
        });
        wait_until("half of Bea's photo on disk", || !files_in(&scratch.0).is_empty()).await;
        pieces
            .send(Err(io::Error::other("the connection broke")))
            .await
            .unwrap();
        drop(pieces);
        let broken = sending.await.unwrap();
        assert!(
            broken.status.is_client_error(),
            "{host}: {} {}",
            broken.status,
            broken.body
        );
        wait_until("nothing of Bea's photo", || files_in(&scratch.0).is_empty()).await;
        assert_eq!(folders_in(&visitors), 1, "{host}");
    }
}

#[tokio::test]
async fn the_site_empties_the_folders_of_its_files_at_start_and_nothing_else() {
    let scratch = Scratch::new();
    let outside = Scratch::new();
    std::fs::write(outside.0.join("kept.txt"), "outside").unwrap();
    let root = &scratch.0;
    for left in [
        "album/incoming/piece",
        "album/spool/part",
        "album/visitors/0123/photo.png",
        "claims/spool/part",
        "claims/visitors/4567/claim-1-0.png",
    ] {
        std::fs::create_dir_all(root.join(left).parent().unwrap()).unwrap();
        std::fs::write(root.join(left), "left").unwrap();
    }
    std::fs::create_dir(root.join("other")).unwrap();
    std::fs::write(root.join("other/kept.txt"), "kept").unwrap();
    std::fs::write(root.join("kept.txt"), "kept").unwrap();
    // A link out of the folder is deleted, never followed.
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside.0, root.join("album/visitors/link")).unwrap();

    let _site = site(scratch.settings()).await.unwrap();
    assert_eq!(files_in(root), [root.join("kept.txt"), root.join("other/kept.txt")]);
    for folder in [
        "album/incoming",
        "album/spool",
        "album/visitors",
        "claims/spool",
        "claims/visitors",
    ] {
        assert_eq!(std::fs::read_dir(root.join(folder)).unwrap().count(), 0, "{folder}");
    }
    assert_eq!(files_in(&outside.0), [outside.0.join("kept.txt")]);

    // A folder named by a link is refused, and what it leads to stays as it was.
    #[cfg(unix)]
    {
        let link = root.join("link");
        std::os::unix::fs::symlink(&outside.0, &link).unwrap();
        let refused = site(Settings {
            files: Some(link),
            ..settings()
        })
        .await
        .err()
        .unwrap();
        assert!(refused.to_string().contains("symbolic link"), "{refused}");
        assert_eq!(files_in(&outside.0), [outside.0.join("kept.txt")]);
    }
}

#[tokio::test]
async fn a_few_forms_with_files_are_taken_at_once_and_the_next_waits() {
    for keeper in KEEPERS {
        let site = site(settings()).await.unwrap();
        let host = keeper.host;
        let page = get(&site, host, "/", "203.0.113.25", &[]).await;
        let cookies = page.cookies();
        let body = multipart(&(keeper.parts)(&page, "One of many", photo()));

        // As many forms as are taken at once, each still coming.
        let mut sending = Vec::new();
        for _ in 0..FORMS_WITH_FILES {
            let (pieces, coming_pieces) = mpsc::channel(1);
            pieces.send(Ok(body[..100].to_vec())).await.unwrap();
            let request = form_post(host, "203.0.113.25", &cookies)
                .body(coming(coming_pieces))
                .unwrap();
            let site = site.clone();
            sending.push((pieces, tokio::spawn(async move { send(&site, request).await })));
        }
        tokio::time::sleep(Duration::from_millis(200)).await;

        // The next waits; a page does not.
        let request = form_post(host, "203.0.113.25", &cookies).body(Body::from(body.clone()));
        let waits = send(&site, request.unwrap()).await;
        assert_eq!(waits.status, StatusCode::SERVICE_UNAVAILABLE, "{host}");
        assert_eq!(waits.headers[RETRY_AFTER], "5");
        assert_eq!(
            get(&site, host, "/", "203.0.113.25", &cookies).await.status,
            StatusCode::OK
        );

        // Once they ended, it is taken.
        for (pieces, sent) in sending {
            drop(pieces);
            sent.await.unwrap();
        }
        let request = form_post(host, "203.0.113.25", &cookies).body(Body::from(body));
        let taken = send(&site, request.unwrap()).await;
        assert_eq!(taken.status, StatusCode::SEE_OTHER, "{host}: {}", taken.body);
    }
}

#[tokio::test]
async fn the_pages_people_open_are_counted_and_no_route_tells_how_many() {
    let folder = std::env::temp_dir().join(format!("bails-site-visits-{}", random_key()));
    let (site, _pages, counted) = site_and_pages(Settings {
        files: Some(folder.clone()),
        ..settings()
    })
    .await
    .unwrap();
    let firefox = ("user-agent", "Mozilla/5.0 (X11; Linux x86_64) Firefox/140.0");
    for headers in [
        vec![firefox],
        vec![firefox, ("sec-fetch-dest", "document")],
        // None of these is a person who opens a page.
        vec![],
        vec![("user-agent", "Mozilla/5.0 (compatible; Googlebot/2.1)")],
        vec![firefox, ("sec-purpose", "prefetch")],
        vec![firefox, ("sec-fetch-dest", "empty")],
    ] {
        assert_eq!(
            get_with(&site, "people.localhost", &headers).await.status,
            StatusCode::OK
        );
    }
    for path in ["/robots.txt", "/favicon.svg", "/visits", "/nowhere"] {
        let request = Request::get(path)
            .header("host", "people.localhost")
            .header(firefox.0, firefox.1);
        let answer = send(&site, request.body(Body::empty()).unwrap()).await;
        let asset = path == "/robots.txt" || path == "/favicon.svg";
        assert_eq!(answer.status == StatusCode::OK, asset, "{path}");
    }
    counted.save().unwrap();
    let days = visits::read(&folder).unwrap();
    let sum = days.values().fold(Day::default(), |sum, day| Day {
        views: sum.views + day.views,
        visitors: sum.visitors + day.visitors,
    });
    assert_eq!(sum.views, 2, "{days:?}");
    // One, but two when midnight passed between its views.
    assert_eq!(sum.visitors, days.len() as u64, "{days:?}");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[tokio::test]
async fn an_address_past_its_requests_waits() {
    let site = site(Settings {
        allowance: Allowance {
            burst: 3,
            per_second: 1,
            ..Allowance::default()
        },
        ..settings()
    })
    .await
    .unwrap();
    // Only once the site is made: opening its database waits with a timeout, which a stopped clock runs out.
    tokio::time::pause();
    for _ in 0..3 {
        let index = get(&site, "bails.example.com", "/", "198.51.100.1, 203.0.113.7", &[]).await;
        assert_eq!(index.status, StatusCode::OK);
    }
    let refused = get(&site, "bails.example.com", "/", "198.51.100.2, 203.0.113.7", &[]).await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refused.headers[RETRY_AFTER], "1");
    let other = get(&site, "bails.example.com", "/", "203.0.113.7, 203.0.113.8", &[]).await;
    assert_eq!(other.status, StatusCode::OK, "the last address counts, not the first");
    tokio::time::advance(Duration::from_secs(1)).await;
    let refilled = get(&site, "bails.example.com", "/", "203.0.113.7", &[]).await;
    assert_eq!(refilled.status, StatusCode::OK, "a second gives one request back");
    let refused = get(&site, "bails.example.com", "/", "203.0.113.7", &[]).await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn an_address_past_its_new_visitors_waits() {
    let site = site(Settings {
        allowance: Allowance {
            new_visitors: 2,
            visitor_window: Duration::from_secs(600),
            ..Allowance::default()
        },
        ..settings()
    })
    .await
    .unwrap();
    let first = get(&site, "bails.example.com", "/crud", "203.0.113.9", &[]).await;
    get(&site, "guestbook.bails.example.com", "/", "203.0.113.9", &[]).await;
    let refused = get(&site, "bails.example.com", "/crud", "203.0.113.9", &[]).await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(refused.headers.contains_key(RETRY_AFTER));
    let known = get(&site, "bails.example.com", "/crud", "203.0.113.9", &first.cookies()).await;
    assert_eq!(known.status, StatusCode::OK, "a known visitor goes on");
    let counter = get(&site, "counter.bails.example.com", "/", "203.0.113.9", &[]).await;
    assert_eq!(
        counter.status,
        StatusCode::OK,
        "an example without visitors' data makes none"
    );
}

#[tokio::test]
async fn a_visitors_catalogue_cannot_grow_past_its_pages() {
    let pool = crud_database().await;
    let name = "x".repeat(200);
    let mut added = 0;
    let refused = loop {
        let result = sqlx::query(
            "INSERT INTO product (version, name, price_cents, category, added) VALUES (1, ?, 100, 'coffee', \
             '2026-01-01')",
        )
        .bind(&name)
        .execute(&pool)
        .await;
        match result {
            Ok(_) => added += 1,
            Err(error) => break error,
        }
        assert!(added < 100_000, "SQLite keeps adding");
    };
    assert!(added > 100, "room for a visitor's products: {added}");
    assert!(refused.to_string().contains("full"), "{refused}");
}

#[tokio::test]
async fn each_example_speaks_the_language_the_sites_cookie_keeps() {
    let site = site(at_example_com()).await.unwrap();
    let hosts = EXAMPLES.map(|name| format!("{name}.bails.example.com"));
    for host in hosts.iter().map(String::as_str).chain(["bails.example.com"]) {
        let page = get_with(
            &site,
            host,
            &[(ACCEPT_LANGUAGE.as_str(), "en"), (COOKIE.as_str(), "bails-lang=de")],
        )
        .await;
        assert!(page.body.contains("<html lang=\"de\""), "{host}");
        assert!(page.body.contains("Sprache"), "{host}: the bar's label");
        // The showcase has a frame of its own, as Advanced Widgets' demo, whose choice of the language is a drop-down.
        let chosen = if host == "bails.example.com" {
            "<option value=\"de\" selected>Deutsch</option>"
        } else {
            "<option value=\"de\" lang=\"de\" selected>Deutsch</option>"
        };
        assert!(page.body.contains(chosen), "{host}");
    }
}
