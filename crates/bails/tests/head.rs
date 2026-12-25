//! Head contributions (#60): the scripts and style sheets components ask for in their `head`, which the page writes
//! once each into its `<head>`, after the client, and an Ajax answer brings for the components it updates; and the
//! application's items and decorators (#182).

use std::sync::{Arc, Mutex};

use bails::ajax::client_url;
use bails::head::{
    CrossOrigin, GlobalHeadItem, HeadContext, HeadItems, ImportMap, LinkCondition, LinkRel, SpeculationRule,
    SpeculationRules,
};
use bails::{
    Answer, App, AppBuilder, Children, Component, ComponentExt, ComponentPath, ErrorKind, Handle, Head, HeadItem,
    Label, Link, ListView, Markup, Mode, Page, PageContext, RenderContext, Resource, ResourceContext, Result, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const FIRST: Handle = Handle::new();
const MAP: Handle = Handle::new();
const NOTE: Handle = Handle::new();

mod common;

#[template("templates/head.html")]
struct HeadView;

#[derive(Serialize, Deserialize)]
struct Board {
    map: bool,
}

/// A chart, which its script draws, with its style sheet.
struct Chart;

impl<S> Component<S> for Chart {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &() as &dyn Children<S>, state)
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.style("/assets/chart.css").script("/assets/chart.js");
        Ok(())
    }
}

/// The application's scripts and style sheets, at `/assets/{file}`.
struct Asset;

#[derive(Serialize, Deserialize)]
struct AssetParams {
    file: String,
}

impl Resource for Asset {
    type Params = AssetParams;

    async fn respond(params: AssetParams, _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::text(params.file))
    }
}

/// A map, whose script is the mounted [`Asset`] `map.js`, and which shares the charts' style sheet.
struct Map;

impl Component<Board> for Map {
    fn render(&self, markup: &Markup, board: &Board, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &() as &dyn Children<Board>, board)
    }

    fn head(&self, _board: &Board, head: &mut Head<'_>) -> Result<()> {
        let script = head.url_of_resource::<Asset>(&AssetParams { file: "map.js".into() })?;
        head.script(script).style("/assets/chart.css");
        Ok(())
    }
}

struct BoardPage;

impl Page for BoardPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board { map: false })
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(HeadView {
            first: Chart.handle(FIRST),
            second: Chart.set_attribute("class", |_: &Board| "wide"),
            rows: ListView::new(|_: &Board| vec![1_u32, 2], |_: u32| head_view::Rows { chart: Chart }),
            toggle: Link::new(|board: &mut Board, cx| {
                board.map = true;
                cx.add(&MAP);
            }),
            map: Map
                .visible_when(|board: &Board| board.map)
                .with_placeholder()
                .handle(MAP),
            again: Link::new(|_: &mut Board, cx| cx.add(&FIRST)),
            note: Label::new(|board: &Board| format!("The map is shown: {}", board.map)).handle(NOTE),
            touch: Link::new(|_: &mut Board, cx| cx.add(&NOTE)),
        })
    }
}

#[template("templates/headless.html")]
struct HeadlessView;

/// A page whose template has no `<head>`, so the application writes its items after the doctype.
struct HeadlessPage;

impl Page for HeadlessPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board { map: false })
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(HeadlessView {
            chart: Chart,
            toggle: Link::new(|board: &mut Board, cx| {
                board.map = true;
                cx.add(&MAP);
            }),
            map: Map
                .visible_when(|board: &Board| board.map)
                .with_placeholder()
                .handle(MAP),
        })
    }
}

/// A font, which the application does not mount.
struct Font;

impl Resource for Font {
    type Params = ();

    async fn respond(_params: (), _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::text("a font"))
    }
}

/// A component whose head names a resource the application did not mount.
struct Unmounted;

impl Component<()> for Unmounted {
    fn render(&self, markup: &Markup, state: &(), cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &() as &dyn Children<()>, state)
    }

    fn head(&self, _state: &(), head: &mut Head<'_>) -> Result<()> {
        let url = head.url_of_resource::<Font>(&())?;
        head.style(url);
        Ok(())
    }
}

struct BrokenPage;

impl Page for BrokenPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(Unmounted)
    }
}

fn app() -> App {
    App::builder()
        .mount::<BoardPage>("/board")
        .mount::<BrokenPage>("/broken")
        .mount::<HeadlessPage>("/headless")
        .mount_resource::<Asset>("/assets/{file}")
        .mode(Mode::Development)
        .build()
}

async fn board() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<BoardPage>(()).await;
    tester
}

fn chart() -> [HeadItem; 2] {
    [
        HeadItem::style("/assets/chart.css"),
        HeadItem::script("/assets/chart.js"),
    ]
}

// The tests.

#[tokio::test]
async fn components_used_several_times_bring_their_items_once_after_the_client() {
    let tester = board().await;

    assert_eq!(tester.head(), chart(), "the hidden map brings nothing");
    let html = tester.html();
    let client = html.find(client_url()).unwrap();
    let style = html
        .find(r#"<link rel="stylesheet" href="/assets/chart.css" data-bails-head="/assets/chart.css" nonce="">"#)
        .unwrap();
    let script = html
        .find(r#"<script type="module" src="/assets/chart.js" data-bails-head="/assets/chart.js" nonce=""></script>"#)
        .unwrap();
    let end = html.find("</head>").unwrap();
    assert!(client < style && style < script && script < end, "{html}");
}

#[tokio::test]
async fn an_ajax_answer_brings_the_items_of_what_it_shows() {
    let mut tester = board().await;

    tester.click("toggle").await;

    tester.assert_updated("map").assert_visible("map");
    assert_eq!(
        tester.ajax_answer().unwrap().head,
        [HeadItem::script("/assets/map.js"), HeadItem::style("/assets/chart.css")],
        "the map's items, in the order it asked, though the page has the style sheet"
    );
    let [style, script] = chart();
    assert_eq!(
        tester.head(),
        [style, script, HeadItem::script("/assets/map.js")],
        "the page adds what it lacks"
    );

    // The page of the new version writes them too.
    let applied = tester.head();
    tester.reload().await;
    assert_eq!(tester.head(), applied);
}

#[tokio::test]
async fn a_page_without_a_head_gets_the_items_of_an_ajax_answer_after_its_own() {
    let mut tester = Tester::new(app());
    tester.start::<HeadlessPage>(()).await;
    assert!(!tester.html().contains("<head"), "{}", tester.html());
    assert_eq!(tester.head(), chart());

    tester.click("toggle").await;

    tester.assert_updated("map").assert_visible("map");
    let [style, script] = chart();
    assert_eq!(tester.head(), [style, script, HeadItem::script("/assets/map.js")]);
    let html = tester.html();
    assert!(html.find("/assets/map.js") < html.find("Chart</div>"), "{html}");
}

#[tokio::test]
async fn an_answer_brings_the_items_the_page_has_and_the_page_keeps_them_once() {
    let mut tester = board().await;

    tester.click("again").await;

    tester.assert_updated("first");
    assert_eq!(tester.ajax_answer().unwrap().head, chart());
    assert_eq!(tester.head(), chart());
}

#[tokio::test]
async fn an_answer_whose_components_ask_for_nothing_has_no_head() {
    let mut tester = board().await;

    tester.click("touch").await;

    tester.assert_updated("note");
    let answer = serde_json::to_value(tester.ajax_answer().unwrap()).unwrap();
    assert_eq!(answer.get("head"), None, "{answer}");
    assert_eq!(tester.head(), chart());
}

#[tokio::test]
async fn without_javascript_the_new_version_has_the_items() {
    let mut tester = board().await;

    tester.set_javascript(false).click("toggle").await;

    tester.assert_visible("map");
    let [style, script] = chart();
    assert_eq!(tester.head(), [style, script, HeadItem::script("/assets/map.js")]);
}

#[tokio::test]
async fn a_head_that_fails_fails_the_page() {
    let mut tester = Tester::new(app());

    tester.get("/broken").await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

#[test]
fn a_page_rendered_outside_an_application_lists_its_items() {
    let board = Board { map: false };
    let root = BoardPage::build(&board);
    let mut cx = RenderContext::new(ComponentPath::root(), Mode::Production, &common::Urls);

    root.render(Markup::empty(), &board, &mut cx).unwrap();

    assert_eq!(cx.head(), chart());
}

#[test]
fn outside_an_application_a_mounted_resource_has_no_url() {
    let mut head = Head::new();

    let error = Unmounted.head(&(), &mut head).unwrap_err();

    assert_eq!(error.kind(), ErrorKind::Internal);
}

// The application's items and decorators (#182).

const SRI: &str = "sha384-oqVuAfXRKap7fdgcCY5uykM6+R9GqQ8K/uxy9rx7HNQlGYl1kPzQho1wx4JwY8wC";

/// The application's items: before the components', after them, and at the end of the body.
fn globals() -> [HeadItem; 4] {
    [
        HeadItem::meta("theme-color", "#1f2a5c"),
        HeadItem::style("/assets/site.css"),
        HeadItem::script("/assets/late.js"),
        HeadItem::script("https://cdn.example.com/stats.js")
            .classic()
            .defer()
            .integrity(SRI)
            .crossorigin(CrossOrigin::Anonymous)
            .at_body_end(),
    ]
}

fn global_builder() -> AppBuilder {
    let [theme, site, late, stats] = globals();
    App::builder()
        .mount::<BoardPage>("/board")
        .mount::<HeadlessPage>("/headless")
        .mount_resource::<Asset>("/assets/{file}")
        .mode(Mode::Development)
        .head(theme)
        .head(site)
        .head(GlobalHeadItem::new(late).after_components())
        .head(GlobalHeadItem::new(stats).after_components())
}

/// The board's items with the application's: those before, the charts', those after.
fn board_with_globals() -> Vec<HeadItem> {
    let [theme, site, late, stats] = globals();
    let [style, script] = chart();
    vec![theme, site, style, script, late, stats]
}

#[tokio::test]
async fn the_applications_items_go_to_every_page_around_the_components_items() {
    let mut tester = Tester::new(global_builder().build());
    tester.start::<BoardPage>(()).await;

    assert_eq!(tester.head(), board_with_globals());
    let html = tester.html();
    let at = |text: &str| html.find(text).unwrap_or_else(|| panic!("{text} in {html}"));
    assert!(at(client_url()) < at("theme-color"), "{html}");
    assert!(at("/assets/late.js") < at("</head>"), "{html}");
    assert!(
        at("<body>") < at("stats.js") && at("stats.js") < at("</body>"),
        "{html}"
    );
    assert!(
        html.contains(&format!(
            "<script src=\"https://cdn.example.com/stats.js\" defer integrity=\"{SRI}\" crossorigin=\"anonymous\" \
             data-bails-head=\"https://cdn.example.com/stats.js\" nonce=\"\"></script>"
        )),
        "{html}"
    );
    assert!(
        html.contains(
            "<meta name=\"theme-color\" content=\"#1f2a5c\" data-bails-head=\"name theme-color\"><link rel=\"stylesheet\""
        ),
        "a <meta> gets no nonce: {html}"
    );

    tester.start::<HeadlessPage>(()).await;

    assert!(!tester.html().contains("<head"), "{}", tester.html());
    assert_eq!(
        tester.head(),
        board_with_globals(),
        "a page without a <head> or a <body>"
    );
    assert!(tester.html().trim_end().ends_with("</script>"), "{}", tester.html());
}

#[tokio::test]
async fn ajax_answers_bring_the_applications_items_and_the_page_keeps_them_once() {
    let mut tester = Tester::new(global_builder().build());
    tester.start::<BoardPage>(()).await;

    tester.click("toggle").await;

    let [theme, site, late, stats] = globals();
    let (first, others) = tester.ajax_answer().unwrap().head.split_first().unwrap();
    assert_eq!((first.key(), first.content()), (theme.key(), theme.content()));
    assert!(first.is_kept(), "the answer changes no <meta> of the page with it");
    assert_eq!(
        others,
        [
            site,
            HeadItem::script("/assets/map.js"),
            HeadItem::style("/assets/chart.css"),
            late,
            stats
        ]
    );
    let mut expected = board_with_globals();
    expected.insert(5, HeadItem::script("/assets/map.js"));
    assert_eq!(tester.head(), expected, "only the map's script was missing");

    tester.click("touch").await;

    assert_eq!(
        tester.ajax_answer().unwrap().head.len(),
        4,
        "the application's, though the note asks for none"
    );
    assert_eq!(tester.head(), expected);
}

#[tokio::test]
async fn items_go_only_to_the_pages_of_their_types_or_mounted_under_their_paths() {
    let app = App::builder()
        .mount::<BoardPage>("/admin/board")
        .mount::<HeadlessPage>("/administrator")
        .mount_resource::<Asset>("/assets/{file}")
        .mode(Mode::Development)
        .head(GlobalHeadItem::new(HeadItem::style("/assets/admin.css")).under("/admin"))
        .head(GlobalHeadItem::new(HeadItem::style("/assets/headless.css")).on_page::<HeadlessPage>())
        .head(
            GlobalHeadItem::new(HeadItem::style("/assets/both.css"))
                .on_page::<BoardPage>()
                .under("/administrator"),
        )
        .build();
    let mut tester = Tester::new(app);
    let styles = |tester: &Tester| -> Vec<String> {
        tester
            .head()
            .iter()
            .map(|item| item.url.clone())
            .filter(|url| !url.contains("chart"))
            .collect()
    };

    tester.start::<BoardPage>(()).await;
    assert_eq!(styles(&tester), ["/assets/admin.css", "/assets/both.css"]);
    tester.click("toggle").await;
    let answered: Vec<&str> = tester
        .ajax_answer()
        .unwrap()
        .head
        .iter()
        .map(|item| item.url.as_str())
        .collect();
    assert!(answered.contains(&"/assets/admin.css") && !answered.contains(&"/assets/headless.css"));

    tester.start::<HeadlessPage>(()).await;
    assert_eq!(
        styles(&tester),
        ["/assets/headless.css", "/assets/both.css"],
        "/administrator is not under /admin"
    );
}

/// What the decorators saw, in order.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<String>>>);

impl Seen {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

#[tokio::test]
async fn decorators_see_every_item_in_order_and_run_in_the_order_added_for_pages_and_answers() {
    let seen = Seen::default();
    let first = seen.clone();
    let second = seen.clone();
    let app = global_builder()
        .head_decorator(move |cx: &HeadContext<'_>, head: &mut HeadItems| {
            let keys: Vec<String> = head.iter().map(|item| item.key().into_owned()).collect();
            first.0.lock().unwrap().push(format!(
                "{} {} ajax={}: {}",
                cx.page(),
                cx.route(),
                cx.is_ajax(),
                keys.join(", ")
            ));
            assert!(cx.is_page::<BoardPage>() && cx.is_under("/board") && !cx.is_under("/boar"));
            // The module scripts go to the end of the body, deferred, and the theme goes.
            for item in head.iter_mut().filter(|item| item.is_script() && !item.is_classic()) {
                item.set_body_end(true);
            }
            head.remove("name theme-color");
        })
        .head_decorator(move |_cx: &HeadContext<'_>, head: &mut HeadItems| {
            second.0.lock().unwrap().push(format!("then {}", head.len()));
            head.insert_first(HeadItem::link(LinkRel::Icon, "/favicon.svg"));
            head.sort_by_key(|item| item.is_script());
        })
        .build();
    let mut tester = Tester::new(app);

    tester.start::<BoardPage>(()).await;

    let page = std::any::type_name::<BoardPage>();
    assert_eq!(
        seen.take(),
        [
            format!(
                "{page} /board ajax=false: name theme-color, /assets/site.css, /assets/chart.css, /assets/chart.js, \
                 /assets/late.js, https://cdn.example.com/stats.js"
            ),
            "then 5".to_owned()
        ]
    );
    let keys: Vec<String> = tester.head().iter().map(|item| item.key().into_owned()).collect();
    assert_eq!(
        keys,
        [
            "icon /favicon.svg",
            "/assets/site.css",
            "/assets/chart.css",
            "/assets/chart.js",
            "/assets/late.js",
            "https://cdn.example.com/stats.js"
        ]
    );
    assert!(tester.head()[3].is_at_body_end(), "moved by the first decorator");
    let html = tester.html();
    assert!(html.find("/assets/chart.js") > html.find("<body>"), "{html}");

    tester.click("toggle").await;

    assert_eq!(
        seen.take(),
        [
            format!(
                "{page} /board ajax=true: name theme-color, /assets/site.css, /assets/map.js, /assets/chart.css, \
                 /assets/late.js, https://cdn.example.com/stats.js"
            ),
            "then 5".to_owned()
        ]
    );
    let answer = &tester.ajax_answer().unwrap().head;
    assert_eq!(answer[0], HeadItem::link(LinkRel::Icon, "/favicon.svg"));
    assert!(answer.iter().all(|item| item.name() != Some("theme-color")));
    assert!(
        answer
            .iter()
            .filter(|item| item.is_script())
            .all(HeadItem::is_at_body_end)
    );
}

#[tokio::test]
async fn a_page_names_its_other_languages_and_its_feed() {
    let items = [
        HeadItem::link(LinkRel::Alternate, "/en").hreflang("en"),
        HeadItem::link(LinkRel::Alternate, "/en").hreflang("x-default"),
        HeadItem::link(LinkRel::Alternate, "/news.xml")
            .content_type("application/rss+xml")
            .title("News"),
        HeadItem::link(LinkRel::Icon, "/a.png").sizes("32x32"),
    ];
    let app = items
        .iter()
        .fold(global_builder(), |app, item| app.head(item.clone()))
        .build();
    let mut tester = Tester::new(app);

    tester.start::<BoardPage>(()).await;

    let links: Vec<HeadItem> = tester.head().into_iter().filter(|item| item.rel().is_some()).collect();
    assert_eq!(links, items);
}

#[tokio::test]
async fn a_decorator_reorders_and_drops_items() {
    let app = App::builder()
        .mount::<BoardPage>("/board")
        .mount_resource::<Asset>("/assets/{file}")
        .head(HeadItem::style("/assets/site.css"))
        .head_decorator(|_cx: &HeadContext<'_>, head: &mut HeadItems| {
            head.sort_by_key(|item| std::cmp::Reverse(item.key().into_owned()));
            head.retain(|item| item.url != "/assets/chart.css");
        })
        .build();
    let mut tester = Tester::new(app);

    tester.start::<BoardPage>(()).await;

    let html = tester.html();
    assert!(
        html.contains("<head><title>Head</title>"),
        "the template's head is the page's own: {html}"
    );
    let keys: Vec<String> = tester.head().iter().map(|item| item.key().into_owned()).collect();
    assert_eq!(keys, ["/assets/site.css", "/assets/chart.js"]);
}

#[tokio::test]
async fn an_item_a_decorator_turns_into_code_fails_the_page_and_the_answer() {
    for url in [
        "data:text/javascript,alert(1)",
        "javascript:alert(1)",
        "/\\evil.example/a.js",
    ] {
        for ajax in [false, true] {
            let app = App::builder()
                .mount::<BoardPage>("/board")
                .mount_resource::<Asset>("/assets/{file}")
                .mode(Mode::Development)
                .head_decorator(move |cx: &HeadContext<'_>, head: &mut HeadItems| {
                    if cx.is_ajax() == ajax {
                        assert!(head.replace("/assets/chart.js", HeadItem::script(url)).is_some());
                    }
                })
                .build();
            let mut tester = Tester::new(app);

            tester.start::<BoardPage>(()).await;
            if ajax {
                tester.assert_status(StatusCode::OK);
                tester.click("again").await;
            }

            tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
            let html = tester.html();
            assert!(html.contains("a head item: the URL"), "{html}");
            assert!(
                !html.contains(&format!("src=\"{url}")) && !html.contains(&format!("href=\"{url}")),
                "{html}"
            );
        }
    }
}

#[tokio::test]
async fn an_item_without_integrity_never_takes_the_place_of_one_with_it() {
    let protected = || HeadItem::script("/assets/chart.js").integrity(SRI);
    let builder = || {
        App::builder()
            .mount::<BoardPage>("/board")
            .mount_resource::<Asset>("/assets/{file}")
            .head(GlobalHeadItem::new(protected()).after_components())
    };

    let mut tester = Tester::new(builder().mode(Mode::Development).build());
    tester.start::<BoardPage>(()).await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    tester.assert_contains("two head items have the key `/assets/chart.js`");

    let mut tester = Tester::new(builder().build());
    tester.start::<BoardPage>(()).await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(
        tester.head(),
        [HeadItem::style("/assets/chart.css"), protected()],
        "in production the application's item, in the place of the first"
    );
}

#[test]
#[should_panic(expected = "cannot add the head item")]
fn the_application_refuses_an_item_that_would_be_code() {
    let _ = App::builder().head(HeadItem::script("data:text/javascript,alert(1)"));
}

#[test]
#[should_panic(expected = "is a parameter")]
fn the_application_refuses_a_path_with_a_parameter() {
    let _ = App::builder().head(GlobalHeadItem::new(HeadItem::style("/a.css")).under("/admin/{id}"));
}

#[test]
#[should_panic(expected = "http-equiv")]
fn the_application_refuses_a_meta_that_changes_the_headers() {
    let _ = App::builder().head(HeadItem::meta("http-equiv", "refresh"));
}

// Data blocks (#1386).

fn data_blocks() -> [HeadItem; 3] {
    [
        HeadItem::json(
            "application/ld+json",
            "shop",
            &serde_json::json!({ "name": "</script> & co" }),
        )
        .unwrap(),
        HeadItem::speculation_rules(
            "orders",
            &SpeculationRules::new().prefetch(SpeculationRule::links(LinkCondition::href("/orders/*"))),
        ),
        HeadItem::import_map(&ImportMap::new().import("chart", "/assets/chart.js")),
    ]
}

#[tokio::test]
async fn data_blocks_are_items_in_order_and_the_import_map_comes_first() {
    let [json, rules, map] = data_blocks();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let app = App::builder()
        .mount::<BoardPage>("/board")
        .mount_resource::<Asset>("/assets/{file}")
        .mode(Mode::Development)
        .head(json.clone())
        .head(rules.clone())
        .head(GlobalHeadItem::new(map.clone()).after_components())
        .head_decorator(move |_: &HeadContext<'_>, head: &mut HeadItems| {
            *log.lock().unwrap() = head.iter().map(|item| item.key().into_owned()).collect();
        })
        .build();
    let mut tester = Tester::new(app);
    tester.start::<BoardPage>(()).await;

    let [style, script] = chart();
    assert_eq!(tester.head(), [map.clone(), json.clone(), rules.clone(), style, script]);
    let order = [
        "application/ld+json shop",
        "speculationrules orders",
        "/assets/chart.css",
        "/assets/chart.js",
        "type importmap",
    ];
    assert_eq!(*seen.lock().unwrap(), order, "the decorators see it where it was asked");

    let before = tester.head();
    tester.click("again").await;
    let answer = &tester.ajax_answer().unwrap().head;
    assert!(
        [json, rules, map].iter().all(|item| answer.contains(item)),
        "{answer:?}"
    );
    assert_eq!(tester.head(), before);
}

#[tokio::test]
async fn an_ajax_answer_adds_data_but_no_import_map() {
    let [json, rules, map] = data_blocks();
    let late = [json.clone(), rules.clone(), map];
    let app = App::builder()
        .mount::<BoardPage>("/board")
        .mount_resource::<Asset>("/assets/{file}")
        .mode(Mode::Development)
        .head_decorator(move |cx: &HeadContext<'_>, head: &mut HeadItems| {
            if cx.is_ajax() {
                late.iter().for_each(|item| head.push(item.clone()));
            }
        })
        .build();
    let mut tester = Tester::new(app);
    tester.start::<BoardPage>(()).await;

    tester.click("again").await;

    let [style, script] = chart();
    assert_eq!(tester.head(), [style, script, json, rules]);
}

#[tokio::test]
async fn two_import_maps_that_differ_fail_the_page_in_development() {
    let app = App::builder()
        .mount::<BoardPage>("/board")
        .mount_resource::<Asset>("/assets/{file}")
        .mode(Mode::Development)
        .head(HeadItem::import_map(&ImportMap::new().import("a", "/a.js")))
        .head(HeadItem::import_map(&ImportMap::new().import("a", "/b.js")))
        .build();
    let mut tester = Tester::new(app);

    tester.get("/board").await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}
