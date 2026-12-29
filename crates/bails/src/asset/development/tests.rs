//! Assets read again in development (#255): files in a directory of their own, made for each test, with assets that
//! know them as `asset!` makes them with debug assertions, served by an application in each mode.

use std::sync::OnceLock;

use http::Request;
use http::header::CACHE_CONTROL;
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

use super::*;
use crate::app::live_reload::LOOKING_AGAIN;
use crate::reread::tests::Crate;
use crate::resource::{Answer, Resource, ResourceContext};
use crate::{App, Mode, Result};

/// An asset of the module `shop::cart`, whose file is `file` in `dir`, compiled as `dir` holds it now.
fn sourced(dir: &Crate, file: &'static str) -> (&'static Asset, &'static File) {
    let path = dir.dir.join(file);
    let compiled: &'static [u8] = Box::leak(std::fs::read(&path).unwrap().into_boxed_slice());
    let source: &'static File = Box::leak(Box::new(File::new(
        leak(path.to_str().unwrap().to_owned()),
        leak(dir.dir.to_str().unwrap().to_owned()),
    )));
    let asset = Asset::__in_module("shop::cart", file, "text/css; charset=utf-8", compiled, Some(source));
    (Box::leak(Box::new(asset)), source)
}

/// Whether development mode looked at `source`.
fn looked_at(source: &'static File) -> bool {
    SEEN.lock()
        .unwrap()
        .get(&(std::ptr::from_ref(source) as usize))
        .is_some_and(|seen| seen.looked.is_some())
}

#[test]
fn an_asset_of_asset_is_named_below_its_module() {
    let dir = Crate::new();
    dir.write("cart.css", ".cart {}");
    let (asset, _) = sourced(&dir, "cart.css");
    assert_eq!(asset.name(), "shop/cart/cart.css");
    assert!(
        asset.made().0.starts_with("/_bails/shop/cart/cart-"),
        "{}",
        asset.made().0
    );
    assert_eq!(super::super::below("r#type::icons", "a/b.svg"), "type/icons/a/b.svg");
    assert_eq!(super::super::below("shop::cart", "../a.svg"), "shop/a.svg");
    assert_eq!(super::super::below("shop::cart", "../../img/a.svg"), "img/a.svg");
    assert_eq!(format!("{:?}", asset.source.unwrap()), "File { .. }");
}

#[test]
fn a_changed_file_has_a_url_of_its_new_content_until_it_is_changed_back() {
    let dir = Crate::new();
    dir.write("cart.css", ".cart { color: red }");
    let (asset, source) = sourced(&dir, "cart.css");

    assert!(changed(asset, source, Duration::ZERO).is_none(), "unchanged");
    dir.write("cart.css", ".cart { color: blue }");
    let blue = changed(asset, source, Duration::ZERO).expect("changed");

    assert_ne!(blue.url, asset.made().0);
    assert!(
        blue.url.starts_with("/_bails/shop/cart/cart-") && blue.url.ends_with(".css"),
        "{}",
        blue.url
    );
    assert!(blue.url.contains(blue.etag), "{}", blue.url);
    assert_eq!(&blue.bytes[..], b".cart { color: blue }");
    assert_eq!(blue.integrity, integrity_of(b".cart { color: blue }"));

    dir.write("cart.css", ".cart { color: red }");
    assert!(changed(asset, source, Duration::ZERO).is_none(), "changed back");
}

#[test]
fn the_file_is_looked_at_once_per_poll_interval() {
    let _alone = LOOKING_AGAIN.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = Crate::new();
    dir.write("cart.css", ".cart { color: red }");
    let (asset, source) = sourced(&dir, "cart.css");
    let hour = Duration::from_secs(3600);

    assert!(changed(asset, source, hour).is_none());
    assert!(looked_at(source));
    dir.write("cart.css", ".cart { color: blue }");
    assert!(
        changed(asset, source, hour).is_none(),
        "not looked at again within the hour"
    );
    assert!(changed(asset, source, Duration::ZERO).is_some());
}

#[cfg(unix)]
#[test]
fn a_file_outside_the_crate_is_never_read() {
    let outside = Crate::new();
    outside.write("far.css", ".far { color: red }");
    let dir = Crate::new();
    dir.write("near.css", ".far { color: red }");
    let (asset, source) = sourced(&dir, "near.css");
    std::fs::remove_file(dir.dir.join("near.css")).unwrap();
    std::os::unix::fs::symlink(outside.dir.join("far.css"), dir.dir.join("near.css")).unwrap();

    outside.write("far.css", ".far { color: blue }");
    assert!(changed(asset, source, Duration::ZERO).is_none(), "outside");
    outside.write("far.css", ".far { color: green; }");
    assert!(
        changed(asset, source, Duration::ZERO).is_none(),
        "never looked at again"
    );
}

#[test]
fn a_file_too_large_is_served_as_before() {
    let dir = Crate::new();
    dir.write("big.css", "a {}");
    let (asset, source) = sourced(&dir, "big.css");
    dir.write("big.css", "b {}");
    let small = changed(asset, source, Duration::ZERO).expect("changed");
    dir.write("big.css", &" ".repeat(LIMIT as usize + 1));
    let kept = changed(asset, source, Duration::ZERO).expect("kept");
    assert_eq!(kept.url, small.url, "a file too large is not read");
}

/// The URL of an asset, as a page of the application would write it.
macro_rules! url_of {
    ($resource:ident, $asset:ident) => {
        static $asset: OnceLock<&'static Asset> = OnceLock::new();

        struct $resource;

        impl Resource for $resource {
            type Params = Nothing;

            async fn respond(_params: Nothing, _cx: &ResourceContext<'_>) -> Result<Answer> {
                Ok(Answer::text($asset.get().unwrap().url().to_owned()))
            }
        }
    };
}

#[derive(Serialize, Deserialize)]
struct Nothing {}

url_of!(DevelopmentUrl, DEVELOPMENT_ASSET);
url_of!(ProductionUrl, PRODUCTION_ASSET);

/// The status, the `Cache-Control` and the body of `app`'s answer to a `GET` of `path`.
async fn get(app: &App, path: &str) -> (u16, String, String) {
    let request = Request::get(path).body(Full::new(Bytes::new())).unwrap();
    let response = app.clone().call(request).await.unwrap();
    let status = response.status().as_u16();
    let cache = response
        .headers()
        .get(CACHE_CONTROL)
        .map(|value| value.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, cache, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn a_development_application_serves_the_file_as_it_is_now() {
    let dir = Crate::new();
    dir.write("cart.css", ".cart { color: red }");
    let (asset, _) = sourced(&dir, "cart.css");
    DEVELOPMENT_ASSET.set(asset).unwrap();
    let app = App::builder()
        .mode(Mode::Development)
        .poll_interval(Duration::ZERO)
        .asset(asset)
        .mount_resource::<DevelopmentUrl>("/url")
        .build();
    let compiled = asset.made().0.clone();

    assert_eq!(get(&app, "/url").await.2, compiled);
    let (status, cache, body) = get(&app, &compiled).await;
    assert_eq!((status, body.as_str()), (200, ".cart { color: red }"));
    assert!(cache.contains("immutable"), "the URL of its content: {cache}");

    dir.write("cart.css", ".cart { color: blue }");
    let (_, _, url) = get(&app, "/url").await;
    assert_ne!(url, compiled);
    let (status, cache, body) = get(&app, &url).await;
    assert_eq!((status, body.as_str()), (200, ".cart { color: blue }"));
    assert!(cache.contains("immutable"), "the URL of its content: {cache}");
    assert_eq!(
        get(&app, &compiled).await,
        (200, "no-cache".into(), ".cart { color: blue }".into()),
        "an older URL gets the file as it is now"
    );

    for path in [
        "/_bails/shop/cart/cart.css",
        "/_bails/shop/cart/cart-0123.css",
        "/_bails/shop/cart/cart-0123456789abcdeg.css",
        "/_bails/shop/cart/other-0123456789abcdef.css",
        "/_bails/shop/cart/cart-0123456789abcdef.js",
    ] {
        assert_eq!(get(&app, path).await.0, 404, "{path}");
    }

    // An asset that knows its file, but which the application does not serve, is not found at any of its URLs.
    dir.write("other.css", ".other {}");
    let (other, other_source) = sourced(&dir, "other.css");
    dir.write("other.css", ".other { color: red }");
    assert_eq!(get(&app, &other.made().0).await.0, 404);
    assert!(!looked_at(other_source), "its file is never looked at");
}

#[tokio::test]
async fn the_url_of_a_minified_form_answers_with_it_and_never_with_the_file() {
    for minifying in [false, true] {
        let dir = Crate::new();
        dir.write("cart.css", ".cart { color: red }");
        let (asset, _) = sourced(&dir, "cart.css");
        let asset: &'static Asset = Box::leak(Box::new(
            Asset::__in_module(
                "shop::cart",
                "cart.css",
                "text/css; charset=utf-8",
                asset.bytes,
                asset.source,
            )
            .minified(b".cart{color:red}"),
        ));
        let app = App::builder()
            .mode(Mode::Development)
            .poll_interval(Duration::ZERO)
            .minifying(minifying)
            .asset(asset)
            .build();
        let written = asset.made().0.clone();
        let minified = made(asset.name(), b".cart{color:red}", false).0;
        assert_ne!(written, minified);

        let (status, cache, body) = get(&app, &minified).await;
        assert_eq!(
            (status, body.as_str()),
            (200, ".cart{color:red}"),
            "minifying: {minifying}"
        );
        assert!(cache.contains("immutable"), "{cache}");
        assert_eq!(
            get(&app, &written).await.2,
            ".cart { color: red }",
            "minifying: {minifying}"
        );

        dir.write("cart.css", ".cart { color: blue }");
        let (status, cache, body) = get(&app, &minified).await;
        assert_eq!(
            (status, body.as_str()),
            (200, ".cart{color:red}"),
            "the minified form, never the file; minifying: {minifying}"
        );
        assert!(cache.contains("immutable"), "{cache}");
        assert_eq!(
            get(&app, &written).await,
            (200, "no-cache".into(), ".cart { color: blue }".into()),
            "the file as it is now, never the minified form; minifying: {minifying}"
        );
    }
}

#[test]
fn a_style_sheet_has_the_urls_of_its_files_as_they_are_now() {
    let dir = Crate::new();
    dir.write("img/a.css", "a {}");
    let (picture, _) = sourced(&dir, "img/a.css");
    let sheet = |hash: &str| format!("@import url(img/a-{hash}.css?v=1);");
    dir.write("cart.css", "@import url(img/a.css?v=1);");
    let (_, source) = sourced(&dir, "cart.css");
    let compiled = sheet(picture.etag()).leak().as_bytes();
    let files = vec![("img/a.css", picture)].leak();
    let asset: &'static Asset = Box::leak(Box::new(
        Asset::__in_module("shop::cart", "cart.css", "text/css", compiled, Some(source)).__with_files(files),
    ));
    assert!(changed(asset, source, Duration::ZERO).is_none(), "unchanged");

    dir.write("img/a.css", "a { color: red }");
    let now = changed(picture, picture.source.unwrap(), Duration::ZERO).expect("changed");
    let written = changed(asset, source, Duration::ZERO).expect("its file changed");
    assert_eq!(&written.bytes[..], sheet(now.etag).as_bytes());

    // The sheet itself, which names another file than the compiled one too.
    dir.write("cart.css", "@import url(img/a.css); b { c: url(new.png) }");
    let written = changed(asset, source, Duration::ZERO).expect("changed");
    let text = format!("@import url(img/a-{}.css); b {{ c: url(new.png) }}", now.etag);
    assert_eq!(&written.bytes[..], text.as_bytes());

    dir.write("img/a.css", "a {}");
    dir.write("cart.css", "@import url(img/a.css?v=1);");
    assert!(changed(asset, source, Duration::ZERO).is_none(), "changed back");
}

#[tokio::test]
async fn a_production_application_never_looks_at_the_files() {
    let dir = Crate::new();
    dir.write("cart.css", ".cart { color: red }");
    let (asset, source) = sourced(&dir, "cart.css");
    PRODUCTION_ASSET.set(asset).unwrap();
    let app = App::builder()
        .mode(Mode::Production)
        .poll_interval(Duration::ZERO)
        .asset(asset)
        .mount_resource::<ProductionUrl>("/url")
        .build();
    let compiled = asset.made().0.clone();

    dir.write("cart.css", ".cart { color: blue }");
    assert_eq!(get(&app, "/url").await.2, compiled);
    let (status, cache, body) = get(&app, &compiled).await;
    assert_eq!((status, body.as_str()), (200, ".cart { color: red }"));
    assert!(cache.contains("immutable"), "{cache}");
    assert!(!looked_at(source));
}
