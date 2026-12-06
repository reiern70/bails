//! The site as Caddy reaches it: each example at its host, the index at the others, each visitor with a copy of its
//! own of the guestbook, and the limits of each address.

use std::time::Duration;

use axum::Router;
use axum::body::Body;
use bails_site::limits::Allowance;
use bails_site::{EXAMPLES, Settings, crud_database, index, site};
use http::header::{CACHE_CONTROL, CONTENT_TYPE, COOKIE, LOCATION, RETRY_AFTER, SET_COOKIE};
use http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use site_bar::SiteIndex;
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
    let request = Request::post("/choose")
        .header("host", host)
        .header("x-forwarded-for", "203.0.113.9")
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(form.to_owned()))
        .unwrap();
    send(site, request).await
}

#[tokio::test]
async fn the_index_links_every_example_under_the_domain_it_was_given() {
    let site = site(at_example_com()).await;
    // The index answers at any host that is not an example's, and its links never come from the request's.
    for host in ["bails.example.com", "elsewhere.test", "bails.example.com\"><script>"] {
        let index = get(&site, host, "/", "203.0.113.1", &[]).await;
        assert_eq!(index.status, StatusCode::OK, "{host}");
        assert_eq!(index.headers[CONTENT_TYPE], "text/html; charset=utf-8");
        for (name, _) in EXAMPLES {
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

/// The site at its default settings, its index at `localhost:3000`.
async fn site_at_default() -> Router {
    site(settings()).await
}

#[tokio::test]
async fn the_index_is_in_the_theme_the_cookie_names_or_the_browsers() {
    let site = site(at_example_com()).await;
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
    let site = site(at_example_com()).await;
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
    let site = site(at_example_com()).await;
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
    let site = site(settings()).await;
    for (name, _) in EXAMPLES {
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
    let site = site(settings()).await;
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
    let site = site(settings()).await;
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
    .await;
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
    .await;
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
