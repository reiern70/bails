//! `asset!`: an asset of a file next to the code, named below its module (#255).

use bails::App;
use bails::asset::Asset;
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
