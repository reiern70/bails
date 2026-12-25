//! Bundles (#182): several assets served as one file, which the page writes once for the head items that ask for any
//! of its parts, in production; the parts themselves in development; and the integrity of the application's assets.

use bails::asset::{Asset, Bundle};
use bails::head::Preload;
use bails::{
    App, AppBuilder, Children, Component, ComponentExt, Handle, Head, HeadItem, Link, Markup, Mode, Page, PageContext,
    RenderContext, Result, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const MORE: Handle = Handle::new();

static LOOK: Asset = Asset::new(
    "shop/look.css",
    "text/css; charset=utf-8",
    b".cart { background: url(img/cart.svg) }",
);
static PRINT: Asset = Asset::new(
    "widgets/print.css",
    "text/css; charset=utf-8",
    b"@charset \"utf-8\";\n.cart { color: black }\n/*# sourceMappingURL=print.css.map */",
);
static CART_JS: Asset = Asset::new(
    "shop/cart.js",
    "text/javascript; charset=utf-8",
    b"export const cart = 1;",
);
static MORE_JS: Asset = Asset::new(
    "shop/more.js",
    "text/javascript; charset=utf-8",
    b"export const more = 2;",
);
/// What esbuild would make of the two scripts.
static SHOP_JS: Asset = Asset::new(
    "shop/shop.js",
    "text/javascript; charset=utf-8",
    b"const cart = 1; const more = 2;",
);

#[template("templates/bundles.html")]
struct BundlesView;

#[derive(Serialize, Deserialize)]
struct Shop {
    more: bool,
}

/// Asks for a style sheet and a script, each a part of a bundle.
struct Look;

impl Component<Shop> for Look {
    fn render(&self, markup: &Markup, shop: &Shop, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &() as &dyn Children<Shop>, shop)
    }

    fn head(&self, _shop: &Shop, head: &mut Head<'_>) -> Result<()> {
        head.style(LOOK.url()).script(CART_JS.url());
        Ok(())
    }
}

/// Asks for the other parts of the two bundles.
struct More;

impl Component<Shop> for More {
    fn render(&self, markup: &Markup, shop: &Shop, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &() as &dyn Children<Shop>, shop)
    }

    fn head(&self, _shop: &Shop, head: &mut Head<'_>) -> Result<()> {
        head.script(MORE_JS.url()).style(PRINT.url());
        Ok(())
    }
}

/// Asks for a part for print only, which no bundle is.
struct Printed;

impl Component<Shop> for Printed {
    fn render(&self, markup: &Markup, shop: &Shop, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &() as &dyn Children<Shop>, shop)
    }

    fn head(&self, _shop: &Shop, head: &mut Head<'_>) -> Result<()> {
        head.add(HeadItem::style(PRINT.url()).media("print"))
            .add(HeadItem::preload(Preload::Style, LOOK.url()));
        Ok(())
    }
}

struct ShopPage;

impl Page for ShopPage {
    type Params = ();
    type State = Shop;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop { more: false })
    }

    fn build(_shop: &Shop) -> Box<dyn Component<Shop>> {
        Box::new(BundlesView {
            look: Look,
            toggle: Link::new(|shop: &mut Shop, cx| {
                shop.more = true;
                cx.add(&MORE);
            }),
            more: More
                .visible_when(|shop: &Shop| shop.more)
                .with_placeholder()
                .handle(MORE),
            printed: Printed.visible_when(|_: &Shop| false).with_placeholder(),
        })
    }
}

/// A page whose one component asks for a part for print.
struct PrintPage;

impl Page for PrintPage {
    type Params = ();
    type State = Shop;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop { more: true })
    }

    fn build(_shop: &Shop) -> Box<dyn Component<Shop>> {
        Box::new(BundlesView {
            look: Look,
            toggle: Link::new(|_: &mut Shop, _| {}),
            more: More.visible_when(|_: &Shop| false).with_placeholder(),
            printed: Printed,
        })
    }
}

fn builder(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<ShopPage>("/shop")
        .mount::<PrintPage>("/print")
        .bundle(Bundle::styles("site/all.css", [&LOOK, &PRINT]))
        .bundle(Bundle::covering(&SHOP_JS, [&CART_JS, &MORE_JS]))
        .mode(mode)
}

async fn shop(app: App) -> Tester {
    let mut tester = Tester::new(app);
    tester.start::<ShopPage>(()).await;
    tester
}

/// The head items of the two bundles, the style sheets' at `url`.
fn bundles(styles: &HeadItem) -> [HeadItem; 2] {
    let integrity = styles.integrity_hashes().expect("the bundle's integrity");
    [
        HeadItem::style(&styles.url).integrity(integrity),
        HeadItem::script(SHOP_JS.url()).integrity(SHOP_JS.integrity()),
    ]
}

// The tests.

#[tokio::test]
async fn in_production_each_bundle_is_written_once_where_its_first_part_was_asked_for() {
    let mut tester = shop(builder(Mode::Production).build()).await;

    let head = tester.head();
    assert_eq!(head, bundles(&head[0]));
    assert!(
        head[0].url.starts_with("/_bails/site/all-") && head[0].url.ends_with(".css"),
        "{head:?}"
    );

    let style = tester.fetch_url(head[0].url.clone()).await;
    assert_eq!(style.status(), StatusCode::OK);
    assert_eq!(style.content_type(), Some("text/css; charset=utf-8"));
    assert_eq!(
        std::str::from_utf8(style.bytes()).unwrap(),
        ".cart { background: url(../shop/img/cart.svg) }\n\n.cart { color: black }\n\n",
        "each sheet as on its own, its map comment gone, its URLs relative to the bundle's folder"
    );
    assert_eq!(
        style.header("cache-control"),
        Some("public, max-age=31536000, immutable")
    );
    for part in [&LOOK, &PRINT, &CART_JS, &MORE_JS] {
        assert_eq!(
            tester.fetch_url(part.url()).await.status(),
            StatusCode::OK,
            "{}",
            part.name()
        );
    }
}

#[tokio::test]
async fn an_ajax_answer_brings_the_bundles_and_the_page_keeps_them_once() {
    // The tester clicks by the paths development writes.
    let mut tester = shop(builder(Mode::Development).bundling(true).build()).await;
    let head = tester.head();

    tester.click("toggle").await;

    tester.assert_updated("more").assert_visible("more");
    let [styles, script] = bundles(&head[0]);
    assert_eq!(
        tester.ajax_answer().unwrap().head,
        [script, styles],
        "the parts' items, as the bundles, in the order asked"
    );
    assert_eq!(tester.head(), head, "nothing new");
}

#[tokio::test]
async fn in_development_the_parts_are_written_with_what_was_asked() {
    let mut tester = shop(builder(Mode::Development).build()).await;

    assert_eq!(
        tester.head(),
        [HeadItem::style(LOOK.url()), HeadItem::script(CART_JS.url())]
    );

    tester.click("toggle").await;

    assert_eq!(
        tester.ajax_answer().unwrap().head,
        [HeadItem::script(MORE_JS.url()), HeadItem::style(PRINT.url())]
    );
}

#[tokio::test]
async fn the_application_says_when_to_bundle() {
    let tester = shop(builder(Mode::Production).bundling(false).build()).await;
    assert_eq!(
        tester.head(),
        [HeadItem::style(LOOK.url()), HeadItem::script(CART_JS.url())]
    );

    let tester = shop(builder(Mode::Development).bundling(true).build()).await;
    let head = tester.head();
    assert_eq!(head, bundles(&head[0]));
}

#[tokio::test]
async fn a_part_asked_for_otherwise_than_the_bundle_is_written_keeps_its_part() {
    let mut tester = Tester::new(builder(Mode::Production).build());
    tester.start::<PrintPage>(()).await;

    let head = tester.head();
    assert_eq!(
        head[2..],
        [
            HeadItem::style(PRINT.url()).media("print"),
            HeadItem::preload(Preload::Style, LOOK.url()),
        ],
        "a part for print only, and a preload link, stay as they are"
    );
    assert_eq!(head[..2], bundles(&head[0]));
}

#[tokio::test]
async fn the_application_may_give_its_assets_items_their_integrity() {
    let tester = shop(builder(Mode::Development).asset_integrity(true).build()).await;

    assert_eq!(
        tester.head(),
        [
            HeadItem::style(LOOK.url()).integrity(LOOK.integrity()),
            HeadItem::script(CART_JS.url()).integrity(CART_JS.integrity()),
        ]
    );
    assert!(LOOK.integrity().starts_with("sha384-"), "{}", LOOK.integrity());
}

#[test]
#[should_panic(expected = "the bundle `site/bad.css` cannot be served: `shop/bad.css` has an `@import`")]
fn a_bundle_that_cannot_be_joined_fails_at_startup() {
    static BAD: Asset = Asset::new("shop/bad.css", "text/css", b"@import url(look.css);");
    App::builder().bundle(Bundle::styles("site/bad.css", [&LOOK, &BAD]));
}
