//! The site as Caddy reaches it: each example at its host, the index at the others, each visitor with a copy of its
//! own of the guestbook and of the tasks, whose pushes reach that visitor's pages alone, and a folder of its own for
//! the files of the album and the claims, never served and deleted with the visitor; the limits of each address. The
//! index and the examples in the language a visitor chose, and the choices of the index refused from another site.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use bails_site::limits::Allowance;
use bails_site::visitors::random_key;
use bails_site::{EXAMPLES, FORMS_WITH_FILES, Settings, crud_database, index, site};
use http::header::{
    ACCEPT_LANGUAGE, CACHE_CONTROL, CONTENT_LANGUAGE, CONTENT_TYPE, COOKIE, LOCATION, ORIGIN, RETRY_AFTER, SET_COOKIE,
};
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

/// The site with its index at `bails.example.com`.
fn at_example_com() -> Settings {
    Settings {
        index: SiteIndex::new("bails.example.com").unwrap(),
        ..settings()
    }
}

/// The `href` of the element whose own text starts with `start`, in `body`: `<link rel="stylesheet" href="`.
fn href_after(body: &str, start: &str) -> String {
    let at = body.find(start).unwrap() + start.len();
    let at = at + body[at..].find("href=\"").unwrap() + 6;
    body[at..at + body[at..].find('"').unwrap()].to_owned()
}

/// A `POST` of the form `form` to `/choose` at `host`.
async fn choose(site: &Router, host: &str, form: &str) -> Answer {
    choose_with(site, host, form, &[]).await
}

/// A `POST` of the form `form` to `/choose` at `host`, with `headers`.
async fn choose_with(site: &Router, host: &str, form: &str, headers: &[(&str, &str)]) -> Answer {
    let mut request = Request::post("/choose")
        .header("host", host)
        .header("x-forwarded-for", "203.0.113.9")
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    send(site, request.body(Body::from(form.to_owned())).unwrap()).await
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
async fn the_index_links_every_example_under_the_domain_it_was_given() {
    let site = site(at_example_com()).await.unwrap();
    // The index answers at any host that is not an example's, and its links never come from the request's.
    for host in ["bails.example.com", "elsewhere.test", "bails.example.com\"><script>"] {
        let index = get(&site, host, "/", "203.0.113.1", &[]).await;
        assert_eq!(index.status, StatusCode::OK, "{host}");
        assert_eq!(index.headers[CONTENT_TYPE], "text/html; charset=utf-8");
        for (name, _, _) in EXAMPLES {
            assert!(
                index.body.contains(&format!("href=\"//{name}.bails.example.com/\"")),
                "{name}: {}",
                index.body
            );
        }
        assert!(!index.body.contains("elsewhere"), "{host}");
        assert!(!index.body.contains("\"><script>"), "{host}");
        assert_eq!(index.headers["content-security-policy"], index::POLICY);
        assert_eq!(index.headers["x-content-type-options"], "nosniff");
        assert!(
            index.cookies().is_empty(),
            "the index makes no session and sets no cookie: {:?}",
            index.cookies()
        );
    }
    assert_eq!(
        index::POLICY,
        "default-src 'none'; style-src 'self'; img-src 'self' data:; script-src 'self'; form-action 'self'; \
         frame-ancestors 'none'; base-uri 'none'"
    );

    let index = get(&site, "bails.example.com", "/", "203.0.113.1", &[]).await;
    assert!(index.body.contains("https://github.com/reiern70/bails"));
    assert!(
        index
            .body
            .contains("<form class=\"topbar-tools\" method=\"post\" action=\"/choose\">"),
        "{}",
        index.body
    );
    let style = get(
        &site,
        "bails.example.com",
        &href_after(&index.body, "<link rel=\"stylesheet\" "),
        "203.0.113.1",
        &[],
    )
    .await;
    assert_eq!(style.status, StatusCode::OK);
    assert_eq!(style.headers[CONTENT_TYPE], "text/css; charset=utf-8");
    assert_eq!(style.headers[CACHE_CONTROL], "public, max-age=31536000, immutable");
    let robots = get(&site, "bails.example.com", "/robots.txt", "203.0.113.1", &[]).await;
    assert_eq!(robots.body, "User-agent: *\nDisallow:\n");
    let missing = get(&site, "bails.example.com", "/elsewhere", "203.0.113.1", &[]).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);

    let local = site_at_default().await;
    let index = get(&local, "localhost:3000", "/", "203.0.113.1", &[]).await;
    assert!(index.body.contains("href=\"//crud.localhost:3000/\""), "{}", index.body);
}

#[tokio::test]
async fn the_index_shows_each_example_as_a_link_with_the_tags_of_what_it_shows() {
    let site = site(at_example_com()).await.unwrap();
    for (language, shows, tabs, wizard) in [
        ("en", "Shows:", "tabs", "wizard"),
        ("es", "Muestra:", "pestañas", "asistente"),
        ("fr", "Montre\u{a0}:", "onglets", "assistant"),
        ("de", "Zeigt:", "Tabs", "Assistent"),
    ] {
        let cookie = format!("bails-lang={language}");
        let index = get_with(&site, "bails.example.com", &[(COOKIE.as_str(), &cookie)]).await;
        let entry = &index.body[index.body.find("href=\"//account.bails.example.com/\"").unwrap()..];
        let entry = &entry[..entry.find("</a>").unwrap()];
        assert!(
            entry.contains(
                "<span class=\"index-head\"><span class=\"index-name\">account</span>\
                 <span class=\"index-arrow\" aria-hidden=\"true\">&rarr;</span></span>"
            ),
            "{entry}"
        );
        assert!(
            entry.ends_with(&format!(
                "<span class=\"index-tags\"><span class=\"visually-hidden\">{shows}</span> \
                 <span class=\"index-tag\">{tabs}</span> <span class=\"index-tag\">{wizard}</span></span>"
            )),
            "{language}: {entry}"
        );
    }
    let index = get(&site, "bails.example.com", "/", "203.0.113.1", &[]).await;
    assert_eq!(
        index.body.matches("<span class=\"index-tags\">").count(),
        EXAMPLES.len()
    );
    assert!(
        index
            .body
            .contains("<span class=\"index-tag\">CRUD panel</span> <span class=\"index-tag\">data table</span>"),
        "{}",
        index.body
    );
    assert!(!index.body.contains(" style="), "the policy allows no inline style");
    // The themes' colors, the browser's too, which is every visitor's until they choose one.
    assert!(index.body.contains("class=\"antilia-theme antilia-theme-browser\""));
    for style in antilia_widgets::Theme::styles() {
        let link = format!("<link rel=\"stylesheet\" href=\"{}\">", style.url());
        assert!(index.body.contains(&link), "{link}");
    }
}

/// The site at its default settings, its index at `localhost:3000`.
async fn site_at_default() -> Router {
    site(settings()).await.unwrap()
}

#[tokio::test]
async fn the_index_is_in_the_theme_the_cookie_names_or_the_browsers() {
    let site = site(at_example_com()).await.unwrap();
    let plain = get(&site, "bails.example.com", "/", "203.0.113.1", &[]).await;
    assert!(
        plain
            .body
            .contains("<html lang=\"en\" class=\"antilia-theme antilia-theme-browser\">"),
        "{}",
        plain.body
    );
    assert!(
        plain
            .body
            .contains("<meta name=\"color-scheme\" content=\"light dark\">")
    );
    assert!(plain.body.contains("<option value=\"browser\" selected>"));
    assert!(plain.body.contains("<option value=\"antilia\" selected>"));

    let chosen = get(
        &site,
        "bails.example.com",
        "/",
        "203.0.113.1",
        &["bails-look=dark.daisyui".to_owned()],
    )
    .await;
    assert!(
        chosen
            .body
            .contains("<html lang=\"en\" class=\"antilia-theme antilia-theme-dark\" data-scheme=\"dark\">"),
        "{}",
        chosen.body
    );
    assert!(chosen.body.contains("<meta name=\"color-scheme\" content=\"dark\">"));
    assert!(chosen.body.contains("<option value=\"dark\" selected>"));
    assert!(chosen.body.contains("<option value=\"daisyui\" selected>"));
    assert!(!chosen.body.contains("<option value=\"browser\" selected>"));
    let light = get(
        &site,
        "bails.example.com",
        "/",
        "203.0.113.1",
        &["bails-look=navy.bootstrap".to_owned()],
    )
    .await;
    assert!(
        light
            .body
            .contains("<html lang=\"en\" class=\"antilia-theme antilia-theme-navy\" data-scheme=\"light\">"),
        "{}",
        light.body
    );
    assert!(light.body.contains("<meta name=\"color-scheme\" content=\"light\">"));

    for value in [
        "navy",
        "navy.x",
        "x.daisyui",
        "\"navy.daisyui\"",
        "navy.daisyui.antilia",
    ] {
        let unknown = get(
            &site,
            "bails.example.com",
            "/",
            "203.0.113.1",
            &[format!("bails-look={value}")],
        )
        .await;
        assert!(
            unknown.body.contains("antilia-theme-browser\">"),
            "{value}: {}",
            unknown.body
        );
        assert!(!unknown.body.contains("antilia-theme-navy"), "{value}");
    }
}

#[tokio::test]
async fn a_choice_is_kept_in_the_sites_cookie_and_leads_back_to_the_index() {
    let site = site(at_example_com()).await.unwrap();
    let chosen = choose(&site, "bails.example.com", "theme=navy&look=daisyui").await;
    assert_eq!(chosen.status, StatusCode::SEE_OTHER);
    assert_eq!(chosen.headers[LOCATION], "/");
    assert_eq!(chosen.headers[CACHE_CONTROL], "no-store");
    assert_eq!(
        chosen.headers[SET_COOKIE],
        "bails-look=navy.daisyui; Path=/; Domain=bails.example.com; Max-Age=15552000; Secure; HttpOnly; SameSite=Lax"
    );
    // The domain of the cookie is the one the site was given, whatever host the request names.
    let elsewhere = choose(&site, "elsewhere.test", "theme=dark&look=bootstrap&theme=navy").await;
    assert_eq!(
        elsewhere.headers[SET_COOKIE],
        "bails-look=dark.bootstrap; Path=/; Domain=bails.example.com; Max-Age=15552000; Secure; HttpOnly; \
         SameSite=Lax"
    );
    assert_eq!(elsewhere.headers[LOCATION], "/");

    let local = site_at_default().await;
    let host_only = choose(&local, "localhost:3000", "theme=default&look=antilia").await;
    assert_eq!(
        host_only.headers[SET_COOKIE],
        "bails-look=default.antilia; Path=/; Max-Age=15552000; Secure; HttpOnly; SameSite=Lax"
    );
}

#[tokio::test]
async fn a_choice_that_is_not_offered_changes_nothing() {
    let site = site(at_example_com()).await.unwrap();
    for form in [
        "",
        "theme=navy",
        "look=daisyui",
        "theme=Navy&look=daisyui",
        "theme=navy&look=tailwind",
        "theme=navy.daisyui&look=antilia",
        "theme=navy%3B+Domain%3Dexample.com&look=antilia",
        "theme=navy&look=daisyui%0D%0ASet-Cookie%3A+x%3Dy",
    ] {
        let answer = choose(
            &site,
            "bails.example.com",
            &format!("{form}&next=https%3A%2F%2Felsewhere.test%2F"),
        )
        .await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{form}");
        assert_eq!(answer.headers[LOCATION], "/", "{form}");
        assert!(answer.headers.get(SET_COOKIE).is_none(), "{form}: {:?}", answer.headers);
    }
    let fetched = get(
        &site,
        "bails.example.com",
        "/choose?theme=navy&look=daisyui",
        "203.0.113.1",
        &[],
    )
    .await;
    assert_eq!(fetched.status, StatusCode::METHOD_NOT_ALLOWED);
    assert!(fetched.headers.get(SET_COOKIE).is_none());
}

#[tokio::test]
async fn each_example_answers_at_its_host_and_keeps_robots_out() {
    let site = site(settings()).await.unwrap();
    for (name, _, _) in EXAMPLES {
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
    let page = get(&site, "crud.bails.example.com", "/", "203.0.113.3", &[]).await;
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

    let again = get(&site, "crud.bails.example.com", "/", "203.0.113.3", &page.cookies()).await;
    assert!(
        !again
            .cookies()
            .iter()
            .any(|cookie| cookie.starts_with("bails-visitor=")),
        "a known visitor gets no new cookie"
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
        "crud.bails.example.com",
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

/// The files under `folder`, at any depth, sorted: a symbolic link is one, never followed.
fn files_in(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                folders.push(entry.path());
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
    for _ in 0..3 {
        let index = get(&site, "bails.example.com", "/", "198.51.100.1, 203.0.113.7", &[]).await;
        assert_eq!(index.status, StatusCode::OK);
    }
    let refused = get(&site, "bails.example.com", "/", "198.51.100.2, 203.0.113.7", &[]).await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refused.headers[RETRY_AFTER], "1");
    let other = get(&site, "bails.example.com", "/", "203.0.113.7, 203.0.113.8", &[]).await;
    assert_eq!(other.status, StatusCode::OK, "the last address counts, not the first");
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
    let first = get(&site, "crud.bails.example.com", "/", "203.0.113.9", &[]).await;
    get(&site, "guestbook.bails.example.com", "/", "203.0.113.9", &[]).await;
    let refused = get(&site, "crud.bails.example.com", "/", "203.0.113.9", &[]).await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(refused.headers.contains_key(RETRY_AFTER));
    let known = get(&site, "crud.bails.example.com", "/", "203.0.113.9", &first.cookies()).await;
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
async fn the_index_speaks_the_language_its_cookie_keeps_or_the_browser_asks_for() {
    let site = site(at_example_com()).await.unwrap();
    for (headers, language, title) in [
        (vec![], "en", "Bails: examples"),
        (
            vec![(ACCEPT_LANGUAGE.as_str(), "es-PA,es;q=0.9,en;q=0.5")],
            "es",
            "Bails: ejemplos",
        ),
        (vec![(ACCEPT_LANGUAGE.as_str(), "de")], "de", "Bails: Beispiele"),
        (vec![(ACCEPT_LANGUAGE.as_str(), "pt-BR")], "en", "Bails: examples"),
        // The cookie wins over the browser's languages.
        (
            vec![(ACCEPT_LANGUAGE.as_str(), "de"), (COOKIE.as_str(), "bails-lang=fr")],
            "fr",
            "Bails\u{a0}: exemples",
        ),
        // A cookie that keeps no language of the list counts as none.
        (
            vec![(ACCEPT_LANGUAGE.as_str(), "es"), (COOKIE.as_str(), "bails-lang=fr-FR")],
            "es",
            "Bails: ejemplos",
        ),
        (
            vec![(COOKIE.as_str(), "bails-lang=%22%3E%3Cscript%3E")],
            "en",
            "Bails: examples",
        ),
    ] {
        let index = get_with(&site, "bails.example.com", &headers).await;
        assert_eq!(index.status, StatusCode::OK);
        assert!(
            index.body.contains(&format!("<html lang=\"{language}\"")),
            "{headers:?}"
        );
        assert!(index.body.contains(&format!("<title>{title}</title>")), "{headers:?}");
        assert!(
            index
                .body
                .contains(&format!("<option value=\"{language}\" lang=\"{language}\" selected>")),
            "{headers:?}"
        );
        assert_eq!(index.headers[CONTENT_LANGUAGE], language);
        assert_eq!(index.headers["vary"], "Accept-Language, Cookie");
        assert!(!index.body.contains("\"><script>"), "{headers:?}");
    }
}

#[tokio::test]
async fn the_language_chosen_on_the_index_is_kept_in_the_sites_cookie_and_the_examples_speak_it() {
    let site = site(at_example_com()).await.unwrap();
    let chosen = choose(&site, "bails.example.com", "theme=navy&look=daisyui&lang=de").await;
    assert_eq!(chosen.status, StatusCode::SEE_OTHER);
    assert_eq!(chosen.headers[LOCATION], "/");
    let set: Vec<&str> = chosen
        .headers
        .get_all(SET_COOKIE)
        .iter()
        .map(|value| value.to_str().unwrap())
        .collect();
    assert_eq!(
        set,
        [
            "bails-look=navy.daisyui; Path=/; Domain=bails.example.com; Max-Age=15552000; Secure; HttpOnly; \
             SameSite=Lax",
            "bails-lang=de; Path=/; Domain=bails.example.com; Max-Age=15552000; Secure; HttpOnly; SameSite=Lax",
        ]
    );
    // The language alone, when the theme and the look are not both there.
    let alone = choose(&site, "bails.example.com", "lang=es").await;
    assert_eq!(
        alone.headers[SET_COOKIE],
        "bails-lang=es; Path=/; Domain=bails.example.com; Max-Age=15552000; Secure; HttpOnly; SameSite=Lax"
    );
    for lang in [
        "pt",
        "ES",
        "es-PA",
        "es%3B+Domain%3Dexample.com",
        "es%0D%0ASet-Cookie%3A+x%3Dy",
        "",
    ] {
        let refused = choose(&site, "bails.example.com", &format!("lang={lang}")).await;
        assert_eq!(refused.status, StatusCode::SEE_OTHER, "{lang}");
        assert!(
            refused.headers.get(SET_COOKIE).is_none(),
            "{lang}: {:?}",
            refused.headers
        );
    }

    // Each example reads the site's cookie: its page is in the language chosen on the index, with the bar's choice.
    for (name, _, _) in EXAMPLES {
        let page = get_with(
            &site,
            &format!("{name}.bails.example.com"),
            &[(ACCEPT_LANGUAGE.as_str(), "en"), (COOKIE.as_str(), "bails-lang=de")],
        )
        .await;
        assert!(page.body.contains("<html lang=\"de\""), "{name}");
        assert!(page.body.contains("Sprache"), "{name}: the bar's label");
        // The showcase has a frame of its own, as Advanced Widgets' demo, whose choice of the language is a drop-down.
        let chosen = if name == "showcase" {
            "<option value=\"de\" selected>Deutsch</option>"
        } else {
            "<option value=\"de\" lang=\"de\" selected>Deutsch</option>"
        };
        assert!(page.body.contains(chosen), "{name}");
    }
}

#[tokio::test]
async fn a_choice_from_another_site_is_refused() {
    let site = site(at_example_com()).await.unwrap();
    let form = "theme=navy&look=daisyui&lang=fr";
    let fetch_site = "sec-fetch-site";
    for (headers, kept) in [
        // The browser says where the request comes from.
        (vec![(fetch_site, "same-origin")], true),
        (vec![(fetch_site, "same-site")], true),
        (vec![(fetch_site, "cross-site")], false),
        (vec![(fetch_site, "none")], false),
        (
            vec![(fetch_site, "cross-site"), (ORIGIN.as_str(), "https://elsewhere.test")],
            false,
        ),
        // Its `Origin` is the index's or one of its examples', at the domain the site was given.
        (vec![(ORIGIN.as_str(), "https://bails.example.com")], true),
        (vec![(ORIGIN.as_str(), "https://crud.bails.example.com")], true),
        (
            vec![
                (fetch_site, "cross-site"),
                (ORIGIN.as_str(), "https://bails.example.com"),
            ],
            true,
        ),
        (vec![(ORIGIN.as_str(), "https://elsewhere.test")], false),
        (
            vec![(ORIGIN.as_str(), "https://bails.example.com.elsewhere.test")],
            false,
        ),
        (vec![(ORIGIN.as_str(), "https://evil.bails.example.com")], false),
        (vec![(ORIGIN.as_str(), "https://crudbails.example.com")], false),
        (vec![(ORIGIN.as_str(), "null")], false),
        (vec![(ORIGIN.as_str(), "bails.example.com")], false),
        // Neither, as an older browser: the request is taken.
        (vec![], true),
    ] {
        let answer = choose_with(&site, "bails.example.com", form, &headers).await;
        if kept {
            assert_eq!(answer.status, StatusCode::SEE_OTHER, "{headers:?}");
            assert_eq!(answer.headers.get_all(SET_COOKIE).iter().count(), 2, "{headers:?}");
        } else {
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{headers:?}");
            assert!(answer.headers.get(SET_COOKIE).is_none(), "{headers:?}");
            assert!(answer.headers.get(LOCATION).is_none(), "{headers:?}");
            assert_eq!(answer.headers[CACHE_CONTROL], "no-store");
        }
    }
    // On a developer's computer, the index's origin has its port.
    let local = site_at_default().await;
    for (origin, kept) in [
        ("http://localhost:3000", true),
        ("http://counter.localhost:3000", true),
        ("http://localhost:3001", false),
    ] {
        let answer = choose_with(&local, "localhost:3000", form, &[(ORIGIN.as_str(), origin)]).await;
        assert_eq!(answer.status == StatusCode::SEE_OTHER, kept, "{origin}");
    }
}
