//! What assets and head items need (#1578): written before them, each once, on pages and in Ajax answers, whatever the
//! bundles, the places and the decorators do.

use bails::asset::{Asset, Bundle};
use bails::head::{GlobalHeadItem, HeadContext, HeadItems};
use bails::{
    AjaxResponse, App, AppBuilder, Children, Component, ComponentExt, Handle, Head, HeadItem, Link, Markup, Mode, Page,
    PageContext, RenderContext, Result, template,
};
use bails_test::{StatusCode, Tester};

const CHART_HANDLE: Handle = Handle::new();

const CSS: &str = "text/css; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";

static BASE: Asset = Asset::new("needs/base.css", CSS, b".a { color: red }");
static PANEL: Asset = Asset::new("needs/panel.css", CSS, b".b { color: red }").needs(&[&BASE]);
static CHART: Asset = Asset::new("needs/chart.css", CSS, b".c { color: red }").needs(&[&PANEL, &BASE]);
static LIBRARY: Asset = Asset::new("needs/library.js", JS, b"var library = 1;").minified(b"var library=1;");
static PLUGIN: Asset = Asset::new("needs/plugin.js", JS, b"library + 1;").needs(&[&LIBRARY]);

#[template("templates/head_places/page.html")]
struct View;

/// Asks for the last of its style sheets and scripts alone.
struct Chart;

impl<S> Component<S> for Chart {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &() as &dyn Children<S>, state)
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.style(CHART.url());
        head.add(HeadItem::script(PLUGIN.url()).classic().defer());
        head.style(BASE.url());
        head.add(HeadItem::style("/own.css").needs(HeadItem::style("/theirs.css").needs(HeadItem::style("/root.css"))));
        Ok(())
    }
}

struct ChartPage;

impl Page for ChartPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(View {
            chart: Chart.handle(CHART_HANDLE),
            again: Link::new(|_: &mut (), cx| cx.add(&CHART_HANDLE)),
        })
    }
}

fn app(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<ChartPage>("/")
        .assets([&CHART, &PLUGIN])
        .minifying(false)
        .mode(mode)
}

async fn get(app: AppBuilder) -> (StatusCode, String) {
    let mut tester = Tester::new(app.build());
    tester.get("/").await;
    (tester.status(), tester.html().to_owned())
}

/// Checks that `html` holds each of `texts` once, in this order.
#[track_caller]
fn in_order(html: &str, texts: &[&str]) {
    let mut last = 0;
    for text in texts {
        assert_eq!(html.matches(text).count(), 1, "{text} in {html}");
        let at = html.find(text).unwrap();
        assert!(last <= at, "{text} comes too early in {html}");
        last = at;
    }
}

fn href(asset: &Asset) -> String {
    format!("href=\"{}\"", asset.url())
}

fn src(asset: &Asset) -> String {
    format!("<script src=\"{}\" defer", asset.url())
}

fn keys(answer: &AjaxResponse) -> Vec<String> {
    answer.head.iter().map(|item| item.key().into_owned()).collect()
}

#[tokio::test]
async fn what_an_item_needs_is_written_before_it_once() {
    for mode in [Mode::Development, Mode::Production] {
        let (status, html) = get(app(mode)).await;

        assert_eq!(status, StatusCode::OK, "{html}");
        in_order(
            &html,
            &[
                &href(&BASE),
                &href(&PANEL),
                &href(&CHART),
                &src(&LIBRARY),
                &src(&PLUGIN),
                "href=\"/root.css\"",
                "href=\"/theirs.css\"",
                "href=\"/own.css\"",
            ],
        );
    }
}

#[tokio::test]
async fn an_ajax_answer_brings_what_its_items_need() {
    let mut tester = Tester::new(app(Mode::Development).build());
    tester.start::<ChartPage>(()).await;
    tester.click("again").await;

    assert_eq!(
        keys(tester.ajax_answer().expect("an Ajax answer")),
        [
            BASE.url(),
            PANEL.url(),
            CHART.url(),
            LIBRARY.url(),
            PLUGIN.url(),
            "/root.css",
            "/theirs.css",
            "/own.css"
        ]
    );
}

#[tokio::test]
async fn the_applications_items_bring_what_they_need_minified_too() {
    let app = app(Mode::Production)
        .minifying(true)
        .base_path("/shop")
        .head(HeadItem::script(PLUGIN.url()).classic().defer())
        .head(
            GlobalHeadItem::new(HeadItem::style("/last.css").needs(HeadItem::style("/first.css"))).after_components(),
        );
    let mut tester = Tester::new(app.build());
    tester.start::<ChartPage>(()).await;

    in_order(
        tester.html(),
        &[
            "src=\"/shop/_bails/needs/library-",
            "src=\"/shop/_bails/needs/plugin-",
            "href=\"/shop/_bails/needs/chart-",
            "href=\"/first.css\"",
            "href=\"/last.css\"",
        ],
    );
    assert!(!tester.html().contains(LIBRARY.url()), "{}", tester.html());
}

#[tokio::test]
async fn a_bundle_comes_after_what_any_of_its_parts_needs() {
    static LONE: Asset = Asset::new("needs/lone.css", CSS, b".d { color: red }");
    let app = app(Mode::Production)
        .bundle(Bundle::styles("needs/all.css", [&LONE, &CHART]))
        .head(HeadItem::style(LONE.url()));
    let (_, html) = get(app).await;

    in_order(&html, &[&href(&BASE), &href(&PANEL), "href=\"/_bails/needs/all-"]);
    assert!(!html.contains(CHART.url()), "{html}");
}

#[tokio::test]
async fn what_an_item_needs_is_never_placed_after_it() {
    // The library at the end of the body or in the footer, its plugin before.
    for (library, plugin) in [
        (None, None),
        (None, Some("styles")),
        (Some("scripts"), None),
        (Some("scripts"), Some("styles")),
    ] {
        let app = app(Mode::Development).head_decorator(move |_: &HeadContext<'_>, head: &mut HeadItems| {
            let item = head.get_mut(LIBRARY.url()).expect("the decorator sees the library");
            item.set_place(library.map(str::to_owned));
            item.set_body_end(library.is_none());
            head.get_mut(PLUGIN.url()).unwrap().set_place(plugin.map(str::to_owned));
        });
        let (status, html) = get(app).await;

        assert_eq!(status, StatusCode::OK, "{html}");
        in_order(&html, &[&src(&LIBRARY), &src(&PLUGIN), "</head>"]);
    }
}

#[tokio::test]
async fn a_script_brings_what_it_needs_where_it_goes() {
    let app = app(Mode::Development).head_decorator(|_: &HeadContext<'_>, head: &mut HeadItems| {
        head.remove(PLUGIN.url());
        head.remove(LIBRARY.url());
        head.push(HeadItem::script(PLUGIN.url()).classic().defer().at_body_end());
    });
    let (_, html) = get(app).await;

    in_order(&html, &["</head>", &src(&LIBRARY), &src(&PLUGIN), "</body>"]);
}

#[tokio::test]
async fn a_decorator_reorders_drops_and_replaces_with_the_order_kept() {
    let app = app(Mode::Development).head_decorator(|_: &HeadContext<'_>, head: &mut HeadItems| {
        head.remove(PANEL.url());
        head.replace(
            LIBRARY.url(),
            HeadItem::script("https://cdn.example.com/library.js").classic().defer(),
        );
        head.sort_by_key(|item| std::cmp::Reverse(item.key().into_owned()));
        let base = head.remove(BASE.url()).unwrap();
        head.push(base);
    });
    let (_, html) = get(app).await;

    in_order(&html, &["src=\"https://cdn.example.com/library.js\"", &src(&PLUGIN)]);
    in_order(&html, &[&href(&BASE), &href(&CHART)]);
    in_order(
        &html,
        &["href=\"/root.css\"", "href=\"/theirs.css\"", "href=\"/own.css\""],
    );
    assert!(!html.contains(PANEL.url()), "{html}");
    assert!(!html.contains(LIBRARY.url()), "{html}");
}

#[tokio::test]
async fn an_item_asked_for_by_itself_says_how_it_is_written() {
    let app = app(Mode::Development).head(
        GlobalHeadItem::new(HeadItem::script(LIBRARY.url()).classic().integrity(LIBRARY.integrity()))
            .after_components(),
    );
    let (status, html) = get(app).await;

    assert_eq!(status, StatusCode::OK, "{html}");
    in_order(
        &html,
        &[&format!("<script src=\"{}\" integrity=", LIBRARY.url()), &src(&PLUGIN)],
    );
}

#[tokio::test]
async fn a_circle_fails_in_development_only() {
    let circle = |_: &HeadContext<'_>, head: &mut HeadItems| {
        head.push(HeadItem::style("/one.css").needs(HeadItem::style("/two.css")));
        head.push(HeadItem::style("/two.css").needs(HeadItem::style("/one.css")));
    };
    let (status, html) = get(app(Mode::Development).head_decorator(circle)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(html.contains("head items need each other in a circle"), "{html}");
    assert!(html.contains("`/one.css` needs `/two.css` needs `/one.css`"), "{html}");

    let (status, html) = get(app(Mode::Production).head_decorator(circle)).await;
    assert_eq!(status, StatusCode::OK);
    in_order(&html, &["href=\"/two.css\"", "href=\"/one.css\""]);
}

#[test]
#[should_panic(expected = "`/one.css` needs `/two.css` needs `/one.css`")]
fn a_circle_of_the_applications_items_is_refused_at_startup() {
    let _ = app(Mode::Production)
        .head(HeadItem::style("/one.css").needs(HeadItem::style("/two.css")))
        .head(HeadItem::style("/two.css").needs(HeadItem::style("/one.css")))
        .build();
}

#[test]
#[should_panic(expected = "another scheme")]
fn a_malformed_need_is_refused_at_startup() {
    let _ = App::builder().head(HeadItem::style("/a.css").needs(HeadItem::script("data:text/javascript,1")));
}
