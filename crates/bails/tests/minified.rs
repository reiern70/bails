//! Minified assets (#323): an asset's minified form, the file next to its own, `cart.min.js` for `cart.js`, or what the
//! application's minifier makes of it, which the head items take in production, each served at the URL of its own
//! content with its own `integrity`; and the assets as written in development.

use bails::asset::{Asset, Bundle};
use bails::head::LinkRel;
use bails::{
    App, AppBuilder, BoxError, Children, Component, Head, HeadItem, Markup, Mode, Page, PageContext, RenderContext,
    Result, template,
};
use bails_test::{StatusCode, Tester};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha384};

/// A script and a style sheet with their minified forms next to them, and a script without one.
static CART: Asset = bails::asset!("minified/cart.js");
static LOOK: Asset = bails::asset!("minified/look.css");
static PLAIN: Asset = bails::asset!("minified/plain.js");
/// A style sheet without a minified form, for the bundles.
static EXTRA: Asset = Asset::new(
    "shop/extra.css",
    "text/css; charset=utf-8",
    b".extra {\n    color: red;\n}\n",
);

#[template("templates/minified/page.html")]
struct PageView;

#[derive(Serialize, Deserialize)]
struct Visit;

/// Asks for the assets, and preloads the script with its minified form.
struct Shop;

impl Component<Visit> for Shop {
    fn render(&self, markup: &Markup, visit: &Visit, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &() as &dyn Children<Visit>, visit)
    }

    fn head(&self, _visit: &Visit, head: &mut Head<'_>) -> Result<()> {
        head.style(LOOK.url())
            .style(EXTRA.url())
            .script(CART.url())
            .script(PLAIN.url())
            .add(HeadItem::link(LinkRel::ModulePreload, CART.url()));
        Ok(())
    }
}

struct MinifiedPage;

impl Page for MinifiedPage {
    type Params = ();
    type State = Visit;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Visit> {
        Ok(Visit)
    }

    fn build(_visit: &Visit) -> Box<dyn Component<Visit>> {
        Box::new(PageView { shop: Shop })
    }
}

/// A stand-in for a real minifier: the scripts and style sheets with each run of white space made one space.
fn squeeze(_name: &str, content_type: &str, bytes: &[u8]) -> std::result::Result<Option<Vec<u8>>, BoxError> {
    if !content_type.starts_with("text/javascript") && !content_type.starts_with("text/css") {
        return Ok(None);
    }
    let text = std::str::from_utf8(bytes)?;
    Ok(Some(text.split_whitespace().collect::<Vec<_>>().join(" ").into_bytes()))
}

fn squeezed(bytes: &[u8]) -> Vec<u8> {
    squeeze("", "text/css", bytes).unwrap().unwrap()
}

fn builder(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<MinifiedPage>("/")
        .mode(mode)
        .asset(&CART)
        .asset(&LOOK)
        .asset(&PLAIN)
        .asset(&EXTRA)
        .asset_integrity(true)
}

async fn started(app: App) -> Tester {
    let mut tester = Tester::new(app);
    tester.start::<MinifiedPage>(()).await;
    tester
}

/// The `integrity` of `bytes`, as a head item carries it.
fn integrity_of(bytes: &[u8]) -> String {
    format!("sha384-{}", STANDARD.encode(Sha384::digest(bytes)))
}

/// The page's head items of the assets of this test, without Bails' client.
fn items(tester: &Tester) -> Vec<HeadItem> {
    tester
        .head()
        .into_iter()
        .filter(|item| item.url.starts_with("/_bails/") && !item.url.starts_with("/_bails/client-"))
        .collect()
}

/// Fetches each item's URL, checks that it answers with the bytes its `integrity` is of, of its asset's content type,
/// with the headers of an asset as written; gives the bytes.
async fn fetched(tester: &mut Tester, item: &HeadItem, content_type: &str) -> Vec<u8> {
    let fetched = tester.fetch_url(item.url.clone()).await;
    assert_eq!(fetched.status(), StatusCode::OK, "{}", item.url);
    assert_eq!(fetched.header("content-type"), Some(content_type), "{}", item.url);
    assert_eq!(
        fetched.header("x-content-type-options"),
        Some("nosniff"),
        "{}",
        item.url
    );
    assert!(
        fetched
            .header("cache-control")
            .is_some_and(|cache| cache.contains("immutable")),
        "{}",
        item.url
    );
    assert_eq!(
        item.integrity_hashes(),
        Some(integrity_of(fetched.bytes()).as_str()),
        "{}",
        item.url
    );
    fetched.bytes().to_vec()
}

/// What each head item of the page fetches, in their order: the template's style sheet and script, then the shop's
/// style sheets, scripts and preload.
async fn contents(tester: &mut Tester) -> Vec<Vec<u8>> {
    let items = items(tester);
    assert_eq!(items.len(), 7, "{items:?}");
    let mut contents = Vec::new();
    for item in &items {
        let content_type = match item.url.ends_with(".css") {
            true => "text/css; charset=utf-8",
            false => "text/javascript; charset=utf-8",
        };
        contents.push(fetched(tester, item, content_type).await);
    }
    contents
}

const PAGE_CSS: &[u8] = include_bytes!("templates/minified/page.css");
const PAGE_MIN_CSS: &[u8] = include_bytes!("templates/minified/page.min.css");
const PAGE_JS: &[u8] = include_bytes!("templates/minified/page.js");
const CART_MIN: &[u8] = include_bytes!("minified/cart.min.js");
const LOOK_MIN: &[u8] = include_bytes!("minified/look.min.css");

#[tokio::test]
async fn in_production_the_head_items_take_the_minified_forms_each_served_with_its_integrity() {
    let mut tester = started(builder(Mode::Production).minifier(squeeze).build()).await;

    assert_eq!(
        contents(&mut tester).await,
        [
            PAGE_MIN_CSS.to_vec(),
            squeezed(PAGE_JS),
            LOOK_MIN.to_vec(),
            squeezed(EXTRA.bytes()),
            CART_MIN.to_vec(),
            squeezed(PLAIN.bytes()),
            CART_MIN.to_vec(),
        ]
    );
    let items = items(&tester);
    assert_eq!(items[6].rel(), Some(LinkRel::ModulePreload));
    for (item, asset) in items[2..].iter().zip([&LOOK, &EXTRA, &CART, &PLAIN, &CART]) {
        assert_ne!(item.url, asset.url(), "the minified form's own URL");
        let stem = asset.url().rsplit_once('-').unwrap().0;
        assert!(item.url.starts_with(stem), "{} next to {}", item.url, asset.url());
    }

    // The assets as written are still served, at their URLs, with their own content.
    for asset in [&CART, &LOOK, &PLAIN, &EXTRA] {
        let fetched = tester.fetch_url(asset.url()).await;
        assert_eq!(fetched.status(), StatusCode::OK, "{}", asset.url());
        assert_eq!(fetched.bytes(), asset.bytes(), "{}", asset.url());
    }
    assert_eq!(CART.bytes(), include_bytes!("minified/cart.js"));
    assert_eq!(CART.integrity(), integrity_of(CART.bytes()), "the asset as written");
}

#[tokio::test]
async fn in_development_the_head_items_take_the_assets_as_written() {
    let mut production = started(builder(Mode::Production).minifier(squeeze).build()).await;
    let minified: Vec<String> = items(&production).into_iter().map(|item| item.url).collect();
    let minified_contents = contents(&mut production).await;

    let mut tester = started(builder(Mode::Development).minifier(squeeze).build()).await;
    assert_eq!(
        contents(&mut tester).await,
        [
            PAGE_CSS.to_vec(),
            PAGE_JS.to_vec(),
            LOOK.bytes().to_vec(),
            EXTRA.bytes().to_vec(),
            CART.bytes().to_vec(),
            PLAIN.bytes().to_vec(),
            CART.bytes().to_vec(),
        ]
    );
    let items = items(&tester);
    for (item, asset) in items[2..].iter().zip([&LOOK, &EXTRA, &CART, &PLAIN, &CART]) {
        assert_eq!(item.url, asset.url());
    }

    // The URLs of the minified forms answer with them, never with the files.
    for (url, content) in minified.iter().zip(&minified_contents) {
        let fetched = tester.fetch_url(url.clone()).await;
        assert_eq!(fetched.status(), StatusCode::OK, "{url}");
        assert_eq!(fetched.bytes(), content.as_slice(), "{url}");
    }
}

#[tokio::test]
async fn an_application_in_development_may_minify() {
    let mut production = started(builder(Mode::Production).minifier(squeeze).build()).await;
    let mut tester = started(builder(Mode::Development).minifying(true).minifier(squeeze).build()).await;

    assert_eq!(items(&tester), items(&production));
    assert_eq!(contents(&mut tester).await, contents(&mut production).await);
}

#[tokio::test]
async fn an_application_in_production_may_serve_the_assets_as_written() {
    let mut tester = started(builder(Mode::Production).minifying(false).minifier(squeeze).build()).await;

    let items = items(&tester);
    for (item, asset) in items[2..].iter().zip([&LOOK, &EXTRA, &CART, &PLAIN, &CART]) {
        assert_eq!(item.url, asset.url());
    }
    assert_eq!(contents(&mut tester).await[..2], [PAGE_CSS.to_vec(), PAGE_JS.to_vec()]);
}

#[tokio::test]
async fn without_a_minifier_only_the_minified_files_are_taken() {
    let mut tester = started(builder(Mode::Production).build()).await;

    assert_eq!(
        contents(&mut tester).await,
        [
            PAGE_MIN_CSS.to_vec(),
            PAGE_JS.to_vec(),
            LOOK_MIN.to_vec(),
            EXTRA.bytes().to_vec(),
            CART_MIN.to_vec(),
            PLAIN.bytes().to_vec(),
            CART_MIN.to_vec(),
        ]
    );
}

/// The URL and the content of the bundle of `LOOK` and `EXTRA` of `app`, which the page writes for both.
async fn bundle(app: App) -> (String, Vec<u8>) {
    let mut tester = started(app).await;
    let styles: Vec<HeadItem> = items(&tester)
        .into_iter()
        .filter(|item| item.url.starts_with("/_bails/site/"))
        .collect();
    assert_eq!(styles.len(), 1, "{styles:?}");
    let content = fetched(&mut tester, &styles[0], "text/css; charset=utf-8").await;
    (styles[0].url.clone(), content)
}

#[tokio::test]
async fn a_bundle_is_joined_of_the_minified_forms_whatever_the_order_of_bundle_and_minifier() {
    let styles = || Bundle::styles("site/all.css", [&LOOK, &EXTRA]);
    let bundle_first = bundle(builder(Mode::Production).bundle(styles()).minifier(squeeze).build()).await;
    let minifier_first = bundle(builder(Mode::Production).minifier(squeeze).bundle(styles()).build()).await;

    assert_eq!(bundle_first, minifier_first);
    let mut joined = LOOK_MIN.to_vec();
    joined.push(b'\n');
    joined.extend(squeezed(EXTRA.bytes()));
    joined.push(b'\n');
    assert_eq!(
        String::from_utf8_lossy(&bundle_first.1),
        String::from_utf8_lossy(&joined)
    );
}

#[tokio::test]
async fn without_a_minifier_a_bundle_of_parts_without_minified_files_is_as_before() {
    static OTHER: Asset = Asset::new("shop/other.css", "text/css; charset=utf-8", b".other { color: blue }\n");
    let styles = || Bundle::styles("site/plain.css", [&EXTRA, &OTHER]);

    let before = bundle(builder(Mode::Production).minifying(false).bundle(styles()).build()).await;
    let now = bundle(builder(Mode::Production).bundle(styles()).build()).await;

    assert_eq!(now, before);
    assert_eq!(
        String::from_utf8_lossy(&now.1),
        ".extra {\n    color: red;\n}\n\n.other { color: blue }\n\n"
    );
}

#[test]
#[should_panic(
    expected = "the application's minifier failed on the asset `minified/minified/plain.js`: no plain scripts"
)]
fn a_failing_minifier_stops_the_build() {
    let failing = |name: &str, content_type: &str, bytes: &[u8]| -> std::result::Result<Option<Vec<u8>>, BoxError> {
        match name.ends_with("plain.js") {
            true => Err("no plain scripts".into()),
            false => squeeze(name, content_type, bytes),
        }
    };
    builder(Mode::Development).minifier(failing).build();
}
