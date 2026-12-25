//! The `Widget` building block (#61): the attributes of a widget's element, its options as JSON and the version that
//! keeps the client's morphing out, which changes with the options; its script and style sheets as head items (#60);
//! and its assets served by the application.

use antilia_widgets::{Widget, WidgetComponent, WidgetsExt};
use bails::asset::Asset;
use bails::{
    App, Component, ComponentExt, Handle, Head, HeadItem, Label, Link, Mode, Page, PageContext, Result, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const MORE: Handle = Handle::new();
const COPY: Handle = Handle::new();

// The widgets.

/// A button that copies a text.
struct CopyButton;

#[derive(Serialize)]
struct CopyOptions {
    text: String,
}

static COPY_JS: Asset = Asset::new("test/copy.js", "text/javascript; charset=utf-8", b"export {};");
static COPY_CSS: Asset = Asset::new("test/copy.css", "text/css; charset=utf-8", b".copy { cursor: copy }");
static LOOK_CSS: Asset = Asset::new("test/look.css", "text/css; charset=utf-8", b":root { color: black }");

impl Widget for CopyButton {
    const NAME: &'static str = "copy";
    type Options = CopyOptions;

    fn script() -> &'static Asset {
        &COPY_JS
    }

    fn styles() -> Vec<&'static Asset> {
        vec![&COPY_CSS, &LOOK_CSS]
    }
}

/// A tip, without options or style sheets of its own.
struct Tip;

static TIP_JS: Asset = Asset::new("test/tip.js", "text/javascript; charset=utf-8", b"export {};");

impl Widget for Tip {
    const NAME: &'static str = "tip";
    type Options = ();

    fn script() -> &'static Asset {
        &TIP_JS
    }
}

// The page.

#[template("templates/board.html")]
struct BoardView;

#[derive(Default, Serialize, Deserialize)]
struct Board {
    number: u32,
    more: bool,
}

struct BoardPage;

impl Page for BoardPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board { number: 1, more: false })
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(BoardView {
            number: Label::new(|board: &Board| board.number),
            copy: copy()
                .with_children(board_view::Copy {
                    label: Label::new(|board: &Board| format!("number {}", board.number)),
                })
                .handle(COPY),
            more: WidgetComponent::<Tip, _>::new(|_: &Board| ())
                .with_children(board_view::More {
                    tip: Label::new(|board: &Board| format!("tip {}", board.number)),
                })
                .visible_when(|board: &Board| board.more)
                .with_placeholder()
                .handle(MORE),
            next: Link::new(|board: &mut Board, cx| {
                board.number += 1;
                cx.add(&COPY);
            }),
            toggle: Link::new(|board: &mut Board, cx| {
                board.more = !board.more;
                cx.add(&MORE);
            }),
            same: Link::new(|_board: &mut Board, cx| {
                cx.add(&COPY);
                antilia_widgets::call::<CopyButton>(cx, "flash", vec!["bails-copy".into()]);
            }),
        })
    }
}

/// The button that copies the order's number.
fn copy() -> WidgetComponent<CopyButton, impl bails::Model<Board, Value = CopyOptions>> {
    WidgetComponent::new(|board: &Board| CopyOptions {
        text: format!("order {}", board.number),
    })
}

fn app() -> App {
    App::builder()
        .mode(Mode::Development)
        .mount::<BoardPage>("/board")
        .widgets()
        .assets([&COPY_JS, &COPY_CSS, &LOOK_CSS, &TIP_JS])
        .build()
}

async fn board() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<BoardPage>(()).await;
    tester
}

// The markup.

#[tokio::test]
async fn the_element_names_the_widget_and_holds_its_options_as_json() {
    let tester = board().await;

    tester
        .assert_attribute("copy", "data-antilia", "copy")
        .assert_attribute("copy", "data-antilia-options", r#"{"text":"order 1"}"#)
        .assert_text("copy:label", "number 1")
        .assert_contains(r#"data-antilia-options="{&quot;text&quot;:&quot;order 1&quot;}""#);
    let copy = tester.element("copy").unwrap();
    assert_eq!(copy.name(), "button");
    assert_eq!(copy.attribute("type"), Some("button"), "the template's attributes stay");
    let version = copy.attribute("data-bails-widget").unwrap();
    assert_eq!(version.len(), 8);
    assert!(version.bytes().all(|byte| byte.is_ascii_hexdigit()), "{version}");
}

#[tokio::test]
async fn the_version_changes_with_the_options() {
    let mut tester = board().await;
    let first = tester
        .element("copy")
        .unwrap()
        .attribute("data-bails-widget")
        .unwrap()
        .to_owned();

    tester.click("same").await;
    tester.assert_updated("copy");
    let same = tester
        .element("copy")
        .unwrap()
        .attribute("data-bails-widget")
        .unwrap()
        .to_owned();
    assert_eq!(
        same, first,
        "the same options keep the version, so the client leaves the widget alone"
    );
    let calls = &tester.ajax_answer().unwrap().append;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "antilia.copy.flash");
    assert_eq!(calls[0].args, ["bails-copy"]);

    tester.click("next").await;
    tester
        .assert_updated("copy")
        .assert_attribute("copy", "data-antilia-options", r#"{"text":"order 2"}"#)
        .assert_text("copy:label", "number 2");
    let next = tester
        .element("copy")
        .unwrap()
        .attribute("data-bails-widget")
        .unwrap()
        .to_owned();
    assert_ne!(
        next, first,
        "new options, a new version: the client replaces the widget's element whole"
    );
}

#[tokio::test]
async fn a_widget_added_by_ajax_comes_with_its_attributes_and_one_taken_out_leaves_its_placeholder() {
    let mut tester = board().await;
    tester.assert_invisible("more");

    tester.click("toggle").await;
    tester
        .assert_updated("more")
        .assert_visible("more")
        .assert_attribute("more", "data-antilia", "tip")
        .assert_attribute("more", "data-antilia-options", "null")
        .assert_text("more:tip", "tip 1");

    tester.click("toggle").await;
    tester.assert_updated("more").assert_invisible("more");
}

// The head items.

#[tokio::test]
async fn the_page_loads_the_script_and_style_sheets_of_its_widgets_and_an_answer_brings_those_it_lacks() {
    let mut tester = board().await;
    assert_eq!(
        tester.head(),
        [
            HeadItem::script(COPY_JS.url()),
            HeadItem::style(COPY_CSS.url()),
            HeadItem::style(LOOK_CSS.url()),
        ],
        "the hidden tip asks for nothing"
    );

    tester.click("toggle").await;
    assert_eq!(tester.ajax_answer().unwrap().head, [HeadItem::script(TIP_JS.url())]);
    assert_eq!(tester.head().last(), Some(&HeadItem::script(TIP_JS.url())));
}

#[test]
fn a_widget_asks_for_its_script_and_style_sheets_once() {
    let board = Board::default();
    let mut head = Head::new();

    copy().head(&board, &mut head).unwrap();
    copy().head(&board, &mut head).unwrap();
    WidgetComponent::<Tip, _>::new(|_: &Board| ())
        .head(&board, &mut head)
        .unwrap();

    assert_eq!(
        head.items(),
        [
            HeadItem::script(COPY_JS.url()),
            HeadItem::style(COPY_CSS.url()),
            HeadItem::style(LOOK_CSS.url()),
            HeadItem::script(TIP_JS.url()),
        ]
    );
}

#[test]
fn a_decorated_widget_asks_for_them_too() {
    let mut head = Head::new();

    copy()
        .visible_when(|board: &Board| board.number > 0)
        .head(&Board::default(), &mut head)
        .unwrap();

    assert_eq!(head.items()[0], HeadItem::script(COPY_JS.url()));
}

// The assets.

#[tokio::test]
async fn the_application_serves_the_assets_of_the_widgets() {
    let mut tester = board().await;

    for asset in [&COPY_JS, &COPY_CSS, &LOOK_CSS, &TIP_JS] {
        let fetched = tester.fetch_url(asset.url()).await;
        assert_eq!(fetched.status(), 200, "{}", asset.url());
        assert_eq!(fetched.content_type(), Some(asset.content_type()), "{}", asset.url());
        assert_eq!(fetched.bytes(), asset.bytes(), "{}", asset.url());
    }
}

// The functions.

#[test]
fn the_functions_of_a_widget_are_named_after_it() {
    assert_eq!(
        antilia_widgets::function_name::<CopyButton>("flash"),
        "antilia.copy.flash"
    );
}

#[test]
fn a_malformed_name_is_an_error() {
    struct Bad;

    impl Widget for Bad {
        const NAME: &'static str = "Data Table";
        type Options = ();

        fn script() -> &'static Asset {
            &TIP_JS
        }
    }

    struct Urls;

    impl bails::EventUrls for Urls {
        fn event_url(&self, path: &bails::ComponentPath, event: &str) -> String {
            format!("?e={path}.{event}")
        }
    }

    let mut cx = bails::RenderContext::new(bails::ComponentPath::root(), Mode::Production, &Urls);
    let error = antilia_widgets::mark::<Bad>(&mut cx, &()).unwrap_err();

    assert_eq!(error.kind(), bails::ErrorKind::Internal);
    assert!(error.message().contains("`Data Table`"), "{error}");
}
