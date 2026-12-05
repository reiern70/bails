//! The site as Caddy reaches it: each example at its host, the index at the others, each visitor with a copy of its
//! own of the guestbook, and the limits of each address.

use std::time::Duration;

use axum::Router;
use axum::body::Body;
use bails_site::limits::Allowance;
use bails_site::{EXAMPLES, Settings, crud_database, site};
use http::header::{CONTENT_TYPE, COOKIE, LOCATION, RETRY_AFTER, SET_COOKIE};
use http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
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

#[tokio::test]
async fn the_index_links_every_example_at_its_host() {
    let site = site(settings()).await;
    let index = get(&site, "bails.example.com", "/", "203.0.113.1", &[]).await;
    assert_eq!(index.status, StatusCode::OK);
    assert_eq!(index.headers[CONTENT_TYPE], "text/html; charset=utf-8");
    for (name, _) in EXAMPLES {
        assert!(
            index.body.contains(&format!("href=\"//{name}.bails.example.com/\"")),
            "{name}: {}",
            index.body
        );
    }
    assert!(index.body.contains("https://github.com/reiern70/bails"));
    let policy = index.headers["content-security-policy"].to_str().unwrap();
    assert!(policy.starts_with("default-src 'none'"), "{policy}");
    assert!(
        index.cookies().is_empty(),
        "the index makes no session: {:?}",
        index.cookies()
    );

    let local = get(&site, "localhost:3000", "/", "203.0.113.1", &[]).await;
    assert!(local.body.contains("href=\"//crud.localhost:3000/\""), "{}", local.body);
    let style = get(&site, "bails.example.com", "/site.css", "203.0.113.1", &[]).await;
    assert_eq!(style.headers[CONTENT_TYPE], "text/css; charset=utf-8");
    let robots = get(&site, "bails.example.com", "/robots.txt", "203.0.113.1", &[]).await;
    assert_eq!(robots.body, "User-agent: *\nDisallow:\n");
}

#[tokio::test]
async fn a_host_that_needs_escaping_gets_no_page() {
    let site = site(settings()).await;
    let index = get(&site, "bails.example.com\"><script>", "/", "203.0.113.1", &[]).await;
    assert_eq!(index.status, StatusCode::BAD_REQUEST);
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
