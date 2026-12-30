//! `asset!`: an asset of a file next to the code, named below its module (#255), and the files a style sheet names (#1813).

use bails::asset::{Asset, Bundle};
use bails::{App, Mode};
use bytes::Bytes;
use http::Request;
use http_body_util::{BodyExt, Full};
use tower_service::Service;

static LOOK: Asset = bails::asset!("assets/look.css");
static ICON: Asset = bails::asset!("assets/icon.svg");
static RATES: Asset = bails::asset!("assets/rates.csv", "text/csv; charset=utf-8");

mod shop {
    pub mod cart {
        use bails::asset::Asset;

        /// The same file, from a module of the same file: still next to the file, named below the module.
        pub static LOOK: Asset = bails::asset!("assets/look.css");
    }
}

#[test]
fn an_asset_is_the_file_next_to_the_code_named_below_its_module() {
    assert_eq!(LOOK.name(), "asset_macro/assets/look.css");
    assert_eq!(LOOK.content_type(), "text/css; charset=utf-8");
    assert_eq!(LOOK.bytes(), include_bytes!("assets/look.css"));
    assert!(
        LOOK.url().starts_with("/_bails/asset_macro/assets/look-"),
        "{}",
        LOOK.url()
    );

    assert_eq!(shop::cart::LOOK.name(), "asset_macro/shop/cart/assets/look.css");
    assert_eq!(shop::cart::LOOK.bytes(), LOOK.bytes());

    assert_eq!(ICON.content_type(), "image/svg+xml");
    assert_eq!(RATES.content_type(), "text/csv; charset=utf-8");
    assert_eq!(RATES.name(), "asset_macro/assets/rates.csv");
}

#[test]
fn the_file_is_known_only_with_debug_assertions() {
    assert_eq!(LOOK.__knows_its_file(), cfg!(debug_assertions));
    assert!(!format!("{LOOK:?}").contains(env!("CARGO_MANIFEST_DIR")), "{LOOK:?}");
}

#[tokio::test]
async fn an_application_serves_it() {
    let app = App::builder().asset(&LOOK).asset(&shop::cart::LOOK).build();
    for asset in [&LOOK, &shop::cart::LOOK] {
        let request = Request::get(asset.url()).body(Full::new(Bytes::new())).unwrap();
        let response = app.clone().call(request).await.unwrap();
        assert_eq!(response.status(), 200);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], asset.bytes());
    }
}

/// A style sheet that names files with relative URLs, and its minified form.
static PAINT: Asset = bails::asset!("assets/css/paint.css");

/// The answer of `app` to a `GET` of `url`, which is found.
async fn get(app: &App, url: &str) -> Bytes {
    let request = Request::get(url).body(Full::new(Bytes::new())).unwrap();
    let response = app.clone().call(request).await.unwrap();
    assert_eq!(response.status(), 200, "{url}");
    response.into_body().collect().await.unwrap().to_bytes()
}

/// The URL of the file `file` that the sheet at `sheet`, whose text is `text`, names with its hash, as a browser
/// resolves it.
fn named(sheet: &str, text: &[u8], file: &str) -> String {
    let text = std::str::from_utf8(text).unwrap();
    let (stem, extension) = file.rsplit_once('.').unwrap();
    let at = text
        .find(&format!("{stem}-"))
        .unwrap_or_else(|| panic!("no {file}: {text}"));
    let path = &text[at..at + stem.len() + 1 + 16 + 1 + extension.len()];
    let mut folders: Vec<&str> = sheet.split('/').collect();
    folders.pop();
    for segment in path.split('/') {
        match segment {
            ".." => drop(folders.pop()),
            segment => folders.push(segment),
        }
    }
    folders.join("/")
}

#[tokio::test]
async fn the_files_a_style_sheet_names_are_served_with_their_hashes() {
    let icon = include_bytes!("assets/icon.svg");
    let app = App::builder()
        .asset(&PAINT)
        .bundle(Bundle::styles("shop/all/look.css", [&PICTURED]))
        .build();
    let sheet = get(&app, PAINT.url()).await;
    assert_eq!(&sheet[..], PAINT.bytes());
    let text = std::str::from_utf8(&sheet).unwrap();
    assert!(text.contains("?v=1#shape\")"), "{text}");
    for same in [
        "url(#mask)",
        "url(data:image/png;base64,AAAA)",
        "https://example.com/paint.woff\"",
    ] {
        assert!(text.contains(same), "{same}: {text}");
    }

    assert_eq!(&get(&app, &named(PAINT.url(), &sheet, "../icon.svg")).await[..], icon);
    let font = get(&app, &named(PAINT.url(), &sheet, "fonts/paint.woff2")).await;
    assert_eq!(&font[..], include_bytes!("assets/css/fonts/paint.woff2"));

    // The sheet it imports, with a file of its own.
    let base = named(PAINT.url(), &sheet, "base.css");
    let imported = get(&app, &base).await;
    assert_eq!(&get(&app, &named(&base, &imported, "../icon.svg")).await[..], icon);

    // In a bundle, whose folder is another.
    let bundle = App::builder()
        .mode(Mode::Production)
        .bundle(Bundle::styles("shop/all/look.css", [&PICTURED]))
        .build();
    let icon_url = named(PICTURED.url(), PICTURED.bytes(), "../icon.svg");
    assert_eq!(&get(&bundle, &icon_url).await[..], icon);
}

/// A style sheet with a picture and no `@import`, for a bundle.
static PICTURED: Asset = bails::asset!("assets/css/base.css");
