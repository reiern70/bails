//! Links to a page by its type and parameters, and `bails:page` in templates, which mark the page shown (#159).

use bails::lifecycle::MappedUrl;
use bails::{
    App, AppBuilder, Component, ComponentExt, Constant, ErrorKind, Label, Mode, Page, PageContext, PageLink, Result,
    Texts, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[template("templates/page_links.html")]
struct LinksView;

#[derive(Clone, Default, Serialize, Deserialize)]
struct Filter {
    tab: Option<String>,
    size: Option<u32>,
}

#[derive(Clone, Serialize, Deserialize)]
struct OrderId {
    id: u32,
    note: Option<String>,
}

fn order(id: u32) -> OrderId {
    OrderId { id, note: None }
}

/// The page both pages show, for the order `id`.
fn links<S: Send + Sync + 'static>(id: fn(&S) -> u32) -> Box<dyn Component<S>> {
    Box::new(LinksView {
        next: PageLink::to::<OrderPage>(move |state: &S| order(id(state) + 1)).with_children(links_view::Next {
            number: Label::new(move |state: &S| id(state) + 1),
        }),
        here: PageLink::to::<OrderPage>(move |state: &S| order(id(state)))
            .current_class("on")
            .disabled_when_current(),
        any: PageLink::to::<OrderPage>(Constant(order(1))).current_for_any_params(),
        off: PageLink::to::<OrdersPage>(Constant(Filter::default())).enabled_when(|_: &S| false),
    })
}

struct OrdersPage;

impl Page for OrdersPage {
    type Params = Filter;
    type State = ();

    async fn init(_: Filter, _: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_: &()) -> Box<dyn Component<()>> {
        links(|()| 0)
    }
}

struct OrderPage;

impl Page for OrderPage {
    type Params = OrderId;
    type State = u32;

    async fn init(params: OrderId, _: &PageContext<'_>) -> Result<u32> {
        Ok(params.id)
    }

    fn params(id: &u32) -> Option<OrderId> {
        Some(order(*id))
    }

    fn build(_: &u32) -> Box<dyn Component<u32>> {
        links(|id| *id)
    }
}

fn app() -> AppBuilder {
    App::builder()
        .mode(Mode::Development)
        .mount_named::<OrdersPage>("orders", "/orders")
        .mount_named::<OrderPage>("order", "/orders/{id}")
}

fn has(tester: &Tester, written: &[&str]) {
    let html = tester.html();
    for written in written {
        assert!(html.contains(written), "{written}: {html}");
    }
}

#[tokio::test]
async fn links_write_the_url_of_their_page_and_mark_the_one_shown() {
    let mut tester = Tester::new(app().build());
    tester.start::<OrderPage>(order(7)).await;
    has(
        &tester,
        &[
            "<a class=\"item\" href=\"/orders\">Orders</a>",
            "<a class=\"item\" href=\"/orders?tab=open&amp;size=2\">Open</a>",
            "<a class=\"current\" aria-disabled=\"true\" aria-current=\"page\">Seven</a>",
        ],
    );
    assert!(!tester.html().contains("bails:page"), "{}", tester.html());
    let next = tester.element("next").unwrap();
    assert_eq!(next.attribute("href"), Some("/orders/8"));
    assert_eq!(next.attribute("class"), Some("button"));
    assert_eq!(next.attribute("aria-current"), None);
    tester.assert_text("next:number", "8");

    let here = tester.element("here").unwrap();
    assert_eq!(here.attribute("href"), None);
    assert_eq!(here.attribute("aria-disabled"), Some("true"));
    assert_eq!(here.attribute("aria-current"), Some("page"));
    assert_eq!(here.attribute("class"), Some("on"));

    let any = tester.element("any").unwrap();
    assert_eq!(any.attribute("href"), Some("/orders/1"));
    assert_eq!(any.attribute("aria-current"), Some("page"));
    assert_eq!(any.attribute("class"), Some("current"));

    let off = tester.element("off").unwrap();
    assert_eq!(off.attribute("href"), None);
    assert_eq!(off.attribute("aria-disabled"), Some("true"));
    assert_eq!(off.attribute("aria-current"), None);
}

#[tokio::test]
async fn a_link_is_the_page_shown_when_its_own_parameters_are() {
    let mut tester = Tester::new(app().build());
    let orders = "<a class=\"item current\" href=\"/orders\" aria-current=\"page\">Orders</a>";
    let open = "<a class=\"item active\" href=\"/orders?tab=open&amp;size=2\" aria-current=\"page\">Open</a>";

    tester.get("/orders?size=2&tab=open").await;
    has(&tester, &[orders, open]);
    assert_eq!(tester.element("any").unwrap().attribute("aria-current"), None);

    tester.get("/orders?tab=closed&size=2").await;
    has(
        &tester,
        &[
            orders,
            "<a class=\"item\" href=\"/orders?tab=open&amp;size=2\">Open</a>",
        ],
    );
}

#[tokio::test]
async fn the_tester_follows_a_link_with_the_client_and_without() {
    for javascript in [true, false] {
        let mut tester = Tester::new(app().build());
        tester.set_javascript(javascript);
        tester.start::<OrderPage>(order(7)).await;
        tester.click("next").await;
        assert_eq!(tester.status(), StatusCode::OK);
        tester.assert_text("next:number", "9");
    }
}

#[tokio::test]
#[should_panic(expected = "it is disabled")]
async fn the_tester_does_not_follow_a_disabled_link() {
    let mut tester = Tester::new(app().build());
    tester.start::<OrderPage>(order(7)).await;
    tester.click("here").await;
}

#[tokio::test]
async fn links_keep_the_base_path_the_language_and_what_a_listener_adds() {
    let texts = Texts::builder()
        .add("en", "x = x")
        .add("fr", "x = x")
        .default_language("en")
        .build()
        .unwrap();
    let app = app()
        .texts(texts)
        .language_prefix(true)
        .base_path("/shop")
        .url_listener(|url: &mut MappedUrl<'_>| url.set("tenant", "acme"))
        .build();
    let mut tester = Tester::new(app);
    tester.get("/shop/fr/orders").await;
    has(
        &tester,
        &[
            "<a class=\"item current\" href=\"/shop/fr/orders?tenant=acme\" aria-current=\"page\">Orders</a>",
            "href=\"/shop/fr/orders/1?tenant=acme\"",
        ],
    );
}

#[template("templates/page_links_gone.html")]
struct GoneView;

struct GonePage;

impl Page for GonePage {
    type Params = ();
    type State = ();

    async fn init((): (), _: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_: &()) -> Box<dyn Component<()>> {
        Box::new(GoneView {})
    }
}

#[template("templates/page_links_unmounted.html")]
struct UnmountedView;

struct UnmountedPage;

impl Page for UnmountedPage {
    type Params = ();
    type State = ();

    async fn init((): (), _: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_: &()) -> Box<dyn Component<()>> {
        Box::new(UnmountedView {
            link: PageLink::to::<GonePage>(Constant(())),
        })
    }
}

#[tokio::test]
async fn a_page_that_is_not_mounted_is_an_error_that_says_where_its_link_is() {
    let app = app()
        .mode(Mode::Development)
        .mount::<UnmountedPage>("/unmounted")
        .build();
    let mut tester = Tester::new(app);
    tester.get("/unmounted").await;
    assert_eq!(tester.status(), StatusCode::INTERNAL_SERVER_ERROR);
    has(&tester, &["the page link `link`", "GonePage is not mounted as a page"]);
}

#[tokio::test]
async fn a_name_no_page_has_is_an_error_where_it_renders_and_for_the_check() {
    let app = app().mount::<GonePage>("/gone").build();
    let error = app.check_page_links().unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Internal);
    assert_eq!(
        error.message(),
        "at templates/page_links_gone.html:1:4: no page is mounted under the name `gone`: the names are `order`, \
         `orders`"
    );

    let mut tester = Tester::new(app);
    tester.get("/gone").await;
    assert_eq!(tester.status(), StatusCode::INTERNAL_SERVER_ERROR);
    has(
        &tester,
        &["page_links_gone.html:1:4", "no page is mounted under the name"],
    );
}

#[test]
fn the_check_finds_parameters_that_do_not_fit() {
    /// Orders whose size is a letter: the template's `size=2` is none.
    #[derive(Serialize, Deserialize)]
    struct Letter {
        size: Option<bool>,
    }
    struct LetterPage;
    impl Page for LetterPage {
        type Params = Letter;
        type State = ();

        async fn init(_: Letter, _: &PageContext<'_>) -> Result<()> {
            Ok(())
        }

        fn build(_: &()) -> Box<dyn Component<()>> {
            unimplemented!()
        }
    }
    let app = App::builder()
        .mount_named::<LetterPage>("orders", "/orders")
        .mount_named::<GonePage>("gone", "/gone")
        .mount_named::<OrderPage>("order", "/orders/{id}")
        .build();
    let message = app.check_page_links().unwrap_err().message().to_owned();
    assert!(message.starts_with("at templates/page_links.html:7:17: "), "{message}");
    assert_eq!(message.lines().count(), 1, "{message}");
}

#[test]
#[should_panic(expected = "cannot name the page at `/b` `x`: the one at `/a` has that name already")]
fn two_pages_have_not_the_same_name() {
    let _ = App::builder()
        .mount_named::<OrdersPage>("x", "/a")
        .mount_named::<GonePage>("x", "/b");
}

#[test]
#[should_panic(expected = "cannot name a page `a b`")]
fn a_name_is_an_id() {
    let _ = App::builder().mount_named::<GonePage>("a b", "/a");
}
