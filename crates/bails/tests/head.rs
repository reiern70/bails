//! Head contributions (#60): the scripts and style sheets components ask for in their `head`, which the page writes
//! once each into its `<head>`, after the client, and an Ajax answer brings for the components it updates.

use bails::ajax::client_url;
use bails::{
    Answer, App, Children, Component, ComponentExt, ComponentPath, ErrorKind, Head, HeadItem, Label, Link, ListView,
    Markup, Mode, Page, PageContext, RenderContext, Resource, ResourceContext, Result, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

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
            first: Chart,
            second: Chart.set_attribute("class", |_: &Board| "wide"),
            rows: ListView::new(|_: &Board| vec![1_u32, 2], |_: u32| head_view::Rows { chart: Chart }),
            toggle: Link::new(|board: &mut Board, cx| {
                board.map = true;
                cx.add("map");
            }),
            map: Map.visible_when(|board: &Board| board.map).with_placeholder(),
            again: Link::new(|_: &mut Board, cx| cx.add("first")),
            note: Label::new(|board: &Board| format!("The map is shown: {}", board.map)),
            touch: Link::new(|_: &mut Board, cx| cx.add("note")),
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
                cx.add("map");
            }),
            map: Map.visible_when(|board: &Board| board.map).with_placeholder(),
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
