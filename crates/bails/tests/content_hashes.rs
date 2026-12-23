//! The URLs that change with the content of what they serve (#1576), of resources and of assets, and how long the
//! browser keeps each.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use bails::asset::Asset;
use bails::folder::Folder;
use bails::lifecycle::{MappedUrl, UrlListener};
use bails::{Answer, App, AppBuilder, ContentHash, Resource, ResourceContext, Result};
use bails_test::{Fetched, StatusCode, Tester};
use bytes::Bytes;
use http::header::{CACHE_CONTROL, CONTENT_RANGE, ETAG, IF_NONE_MATCH, RANGE};
use serde::{Deserialize, Serialize};

const FOREVER: &str = "public, max-age=31536000, immutable";

/// The hash of `one`, and of no other content here.
const OLD: &str = "7692c3ad3540bb80";

fn cache(fetched: &Fetched) -> &str {
    fetched.headers()[CACHE_CONTROL].to_str().unwrap()
}

#[derive(Clone, Serialize, Deserialize)]
struct Named {
    name: String,
}

fn named(name: &str) -> Named {
    Named { name: name.to_owned() }
}

/// What each deployment's logo holds, by name, and the `Cache-Control` it is answered with.
static LOGOS: Mutex<Vec<(String, &str, &str)>> = Mutex::new(Vec::new());

fn deploy(name: &str, content: &'static str, cache: &'static str) {
    let mut logos = LOGOS.lock().unwrap();
    logos.retain(|(other, ..)| other != name);
    logos.push((name.to_owned(), content, cache));
}

fn logo(name: &str) -> (&'static str, &'static str) {
    let logos = LOGOS.lock().unwrap();
    let logo = logos.iter().find(|(other, ..)| other == name).unwrap();
    (logo.1, logo.2)
}

/// An image whose URL holds its hash.
struct Logo;

impl Resource for Logo {
    type Params = Named;

    fn content_hash(params: &Named) -> Option<ContentHash> {
        Some(ContentHash::of(logo(&params.name).0))
    }

    async fn respond(params: Named, _cx: &ResourceContext<'_>) -> Result<Answer> {
        let (content, cache) = logo(&params.name);
        let answer = Answer::bytes("image/png", content);
        Ok(match cache {
            "" => answer,
            cache => answer.cache_control(cache),
        })
    }
}

fn app() -> AppBuilder {
    App::builder().mount_resource::<Logo>("/logos/{name}").secret([1; 32])
}

#[tokio::test]
async fn a_changed_content_has_a_new_url_kept_for_a_year() {
    deploy("a.png", "one", "public, max-age=3600");
    let app = app().build();
    let mut tester = Tester::new(app.clone());
    let old = app.url_of_resource::<Logo>(&named("a.png")).unwrap();
    assert_eq!(old, format!("/logos/a.png?bails-v={OLD}"));
    let answer = tester.fetch_url(&old).await;
    assert_eq!((answer.text(), cache(&answer)), ("one", FOREVER));
    assert_eq!(answer.headers()[ETAG], format!("\"{OLD}\""));

    deploy("a.png", "two", "public, max-age=3600");
    let new = app.url_of_resource::<Logo>(&named("a.png")).unwrap();
    assert_ne!(new, old);
    let answer = tester.fetch_url(&new).await;
    assert_eq!((answer.text(), cache(&answer)), ("two", FOREVER));

    // The earlier version's URL, and a made-up one: never for the resource's own hour.
    for url in [&*old, "/logos/a.png?bails-v=", "/logos/a.png?bails-v=x"] {
        let answer = tester.fetch_url(url).await;
        assert_eq!((answer.text(), cache(&answer)), ("two", "no-store"), "{url}");
    }
    // Written by hand, it is the resource's own.
    let answer = tester.fetch_url("/logos/a.png").await;
    assert_eq!(cache(&answer), "public, max-age=3600");
}

#[tokio::test]
async fn a_private_answer_stays_private_and_one_not_to_be_kept_is_not() {
    let app = app().build();
    let mut tester = Tester::new(app.clone());
    for (given, kept) in [
        ("", FOREVER),
        ("private, max-age=60", "private, max-age=31536000, immutable"),
        ("Private", "private, max-age=31536000, immutable"),
        ("no-store", "no-store"),
        ("private, no-cache", "private, no-cache"),
    ] {
        deploy("private.png", "one", given);
        let answer = tester.fetch::<Logo>(named("private.png")).await;
        assert_eq!(cache(&answer), kept, "{given}");
    }
}

#[tokio::test]
async fn a_conditional_request_and_a_part_are_kept_too() {
    deploy("part.png", "one", "");
    let app = app().build();
    let mut tester = Tester::new(app.clone());
    tester.set_header(IF_NONE_MATCH, &format!("\"{OLD}\""));
    let answer = tester.fetch::<Logo>(named("part.png")).await;
    assert_eq!((answer.status(), cache(&answer)), (StatusCode::NOT_MODIFIED, FOREVER));

    let mut tester = Tester::new(app);
    tester.set_header(RANGE, "bytes=1-2");
    let answer = tester.fetch::<Logo>(named("part.png")).await;
    assert_eq!(
        (answer.status(), cache(&answer)),
        (StatusCode::PARTIAL_CONTENT, FOREVER)
    );
    assert_eq!(
        (answer.text(), &answer.headers()[CONTENT_RANGE]),
        ("ne", &"bytes 1-2/3".parse().unwrap())
    );
}

/// Adds a parameter to every URL.
struct Tagged;

impl UrlListener for Tagged {
    fn url_mapped(&self, url: &mut MappedUrl<'_>) -> Result<()> {
        assert!(url.get("bails-v").is_none());
        url.set("tag", "x")
    }
}

#[tokio::test]
async fn the_hash_goes_with_a_base_path_a_listener_and_a_sealed_url() {
    deploy("sealed.png", "one", "");
    let listened = app().base_path("/shop").url_listener(Tagged).build();
    let url = listened.url_of_resource::<Logo>(&named("sealed.png")).unwrap();
    assert_eq!(url, format!("/shop/logos/sealed.png?tag=x&bails-v={OLD}"));
    assert_eq!(cache(&Tester::new(listened).fetch_url(&url).await), FOREVER);

    let sealed = app().seal_resource_urls(true).build();
    let old = sealed.url_of_resource::<Logo>(&named("sealed.png")).unwrap();
    assert!(old.starts_with("/logos/~") && !old.contains(OLD), "{old}");
    let mut tester = Tester::new(sealed.clone());
    assert_eq!(cache(&tester.fetch_url(&old).await), FOREVER);
    deploy("sealed.png", "two", "");
    assert_ne!(sealed.url_of_resource::<Logo>(&named("sealed.png")).unwrap(), old);
    let answer = tester.fetch_url(&old).await;
    assert_eq!((answer.text(), cache(&answer)), ("two", "no-store"));
}

/// Says the hash of another content than it answers, as while a file is replaced; or answers with a stream.
struct Wrong;

impl Resource for Wrong {
    type Params = Named;

    fn content_hash(_params: &Named) -> Option<ContentHash> {
        Some(ContentHash::of("one"))
    }

    async fn respond(params: Named, _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(match &*params.name {
            "stream" => Answer::stream(
                "text/plain",
                futures_util::stream::iter([Ok::<_, std::io::Error>(Bytes::from("one"))]),
            ),
            "error" => Answer::text("one").with_status(StatusCode::NOT_FOUND),
            _ => Answer::text("other"),
        }
        .cache_forever())
    }
}

#[tokio::test]
async fn only_the_very_content_of_the_hash_is_kept() {
    let mut tester = Tester::new(App::builder().mount_resource::<Wrong>("/wrong/{name}").build());
    for name in ["other", "stream", "error"] {
        let answer = tester.fetch::<Wrong>(named(name)).await;
        assert_eq!(cache(&answer), "no-store", "{name}");
    }
}

fn folder() -> PathBuf {
    std::env::temp_dir().join(format!("bails-content-hashes-{}", std::process::id()))
}

/// The files of the folder.
struct Files;

impl Resource for Files {
    type Params = Named;

    fn content_hash(params: &Named) -> Option<ContentHash> {
        Folder::new(folder()).content_hash(&params.name)
    }

    async fn respond(params: Named, _cx: &ResourceContext<'_>) -> Result<Answer> {
        Folder::new(folder()).answer(&params.name)
    }
}

#[tokio::test]
async fn a_changed_file_of_a_folder_has_a_new_url() {
    fs::create_dir_all(folder()).unwrap();
    let file = folder().join("a.css");
    let app = App::builder().mount_resource::<Files>("/files/{name}").build();
    let mut tester = Tester::new(app.clone());
    let url = || app.url_of_resource::<Files>(&named("a.css")).unwrap();

    fs::write(&file, "one").unwrap();
    let old = url();
    assert_eq!(old, format!("/files/a.css?bails-v={OLD}"));
    assert_eq!(cache(&tester.fetch_url(&old).await), FOREVER);

    // Of the same length, right after.
    fs::write(&file, "two").unwrap();
    let new = url();
    assert_ne!(new, old);
    let answer = tester.fetch_url(&new).await;
    assert_eq!((answer.text(), cache(&answer)), ("two", FOREVER));
    let answer = tester.fetch_url(&old).await;
    assert_eq!((answer.text(), cache(&answer)), ("two", "private, no-cache"));

    // No file, no hash.
    fs::remove_file(&file).unwrap();
    assert_eq!(url(), "/files/a.css");
    assert_eq!(tester.fetch_url(&new).await.status(), StatusCode::NOT_FOUND);
    fs::remove_dir_all(folder()).unwrap();
}

#[tokio::test]
async fn a_changed_asset_has_a_new_url_and_the_earlier_one_is_gone() {
    static OLD_LOOK: Asset = Asset::new("shop/look.css", "text/css; charset=utf-8", b"a { color: red }");
    static NEW_LOOK: Asset = Asset::new("shop/look.css", "text/css; charset=utf-8", b"a { color: tan }");
    assert_ne!(OLD_LOOK.url(), NEW_LOOK.url());
    let mut tester = Tester::new(App::builder().asset(&NEW_LOOK).build());
    let answer = tester.fetch_url(NEW_LOOK.url()).await;
    assert_eq!((answer.status(), cache(&answer)), (StatusCode::OK, FOREVER));
    let answer = tester.fetch_url(OLD_LOOK.url()).await;
    assert_eq!((answer.status(), cache(&answer)), (StatusCode::NOT_FOUND, "no-store"));
}
