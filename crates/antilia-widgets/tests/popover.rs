//! The popovers (#402): opened by a handler at their trigger, closed by the browser's `close`, their text, title,
//! placement, variant, design and width, their content, and each state the server writes keeps the contract.

mod markup_contract;

use antilia_widgets::{
    Look, LookExt, Popover, PopoverDesign, PopoverOptions, PopoverPlacement, PopoverState, PopoverVariant, WidgetsExt,
};
use bails::{App, Component, ComponentExt, Handle, Label, Mode, Page, PageContext, Result, lens, template};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const CLOSINGS: Handle = Handle::new();

#[template("templates/popover.html")]
struct PopoversView;

#[derive(Default, Serialize, Deserialize)]
struct Desk {
    closed: PopoverState,
    status: PopoverState,
    untitled: PopoverState,
    plain: PopoverState,
    styled: PopoverState,
    rename: PopoverState,
    bootstrap: PopoverState,
    closings: u32,
}

struct PopoversPage;

fn status(_: &Desk) -> PopoverOptions {
    PopoverOptions::new().title("Server status").text("All systems run <&>")
}

impl Page for PopoversPage {
    type Params = ();
    type State = Desk;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Desk> {
        let open = || PopoverState::opened_at("status-button");
        Ok(Desk {
            status: open(),
            untitled: open(),
            plain: open(),
            styled: open(),
            bootstrap: open(),
            ..Desk::default()
        })
    }

    fn build(_desk: &Desk) -> Box<dyn Component<Desk>> {
        Box::new(PopoversView {
            show: Label::new(|_: &Desk| "Show".to_owned()).on("click", |desk: &mut Desk, cx| {
                desk.rename.open(cx, "rename", "status-button");
            }),
            closed: Popover::new(lens!(Desk => closed), status),
            status: Popover::new(lens!(Desk => status), status).on_close(|desk: &mut Desk, cx| {
                desk.closings += 1;
                cx.add(&CLOSINGS);
            }),
            untitled: Popover::new(lens!(Desk => untitled), |_: &Desk| {
                PopoverOptions::new().text("All systems run <&>")
            }),
            plain: Popover::new(lens!(Desk => plain), |_: &Desk| {
                PopoverOptions::new().text("All systems run <&>").closable(false)
            }),
            styled: Popover::new(lens!(Desk => styled), |desk: &Desk| {
                status(desk)
                    .placement(PopoverPlacement::TopLeft)
                    .variant(PopoverVariant::Info)
                    .design(PopoverDesign::Callout)
                    .max_width("16rem")
            }),
            rename: Popover::new(lens!(Desk => rename), |_: &Desk| PopoverOptions::new().title("Rename"))
                .with_children(popovers_view::Rename {
                    note: Label::new(|desk: &Desk| format!("Closed {} times", desk.closings)),
                }),
            closings: Label::new(|desk: &Desk| desk.closings.to_string()).handle(CLOSINGS),
            bootstrap: Popover::new(lens!(Desk => bootstrap), status).look(|_: &Desk| Look::BOOTSTRAP),
        })
    }
}

#[template("templates/popover_wide.html")]
struct WideView;

#[derive(Serialize, Deserialize)]
struct Wide {
    popover: PopoverState,
}

struct WidePage;

impl Page for WidePage {
    type Params = ();
    type State = Wide;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Wide> {
        Ok(Wide {
            popover: PopoverState::opened_at("status-button"),
        })
    }

    fn build(_wide: &Wide) -> Box<dyn Component<Wide>> {
        Box::new(WideView {
            wide: Popover::new(lens!(Wide => popover), |_: &Wide| {
                PopoverOptions::new().max_width("1px;color:red")
            }),
        })
    }
}

fn app() -> App {
    App::builder()
        .mount::<PopoversPage>("/popovers")
        .mount::<WidePage>("/wide")
        .widgets()
        .mode(Mode::Development)
        .build()
}

async fn page() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<PopoversPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn written(tester: &Tester, path: &str) -> String {
    let html = tester.element(path).expect("the popover is there").html().to_owned();
    html.replace(&format!(r#" bails:path="{path}""#), "")
}

#[tokio::test]
async fn an_open_popover_writes_its_bubble_pointing_at_its_trigger_its_text_escaped() {
    let tester = page().await;
    let html = written(&tester, "status");

    assert!(html.contains(r#"data-trigger="status-button""#), "{html}");
    assert!(
        html.contains(r#"role="dialog" tabindex="-1" popover="manual""#),
        "{html}"
    );
    assert!(html.contains("All systems run &lt;&amp;&gt;"), "{html}");
    assert!(html.contains(r#"title="Close" aria-label="Close""#), "{html}");
    assert!(
        !written(&tester, "closed").contains("antilia-popover-body"),
        "{}",
        written(&tester, "closed")
    );
}

#[tokio::test]
async fn a_handler_opens_one_with_its_content_and_the_browser_closes_it() {
    let mut tester = page().await;
    assert!(!written(&tester, "rename").contains("Closed"));

    tester.click("show").await;
    tester.assert_updated("rename");
    let html = written(&tester, "rename");
    assert!(html.contains(r#"data-antilia-popover="1""#), "{html}");
    assert!(html.contains("Closed 0 times</p></div></div>"), "{html}");

    tester.fire_with("status", "close", &[("opening", "1")]).await;
    tester.assert_updated("status");
    tester.assert_text("closings", "1");
    assert!(!written(&tester, "status").contains("antilia-popover-body"));

    tester.fire_with("status", "close", &[("opening", "1")]).await;
    tester.assert_text("closings", "1");
}

#[tokio::test]
async fn a_close_names_its_opening_and_one_of_another_leaves_the_popover_open() {
    let mut tester = page().await;

    tester.fire_with("status", "close", &[("opening", "2")]).await;
    tester.assert_text("closings", "0");
    assert!(written(&tester, "status").contains("antilia-popover-body"));

    tester.fire_with("status", "close", &[("opening", "1")]).await;
    tester.assert_text("closings", "1");
    assert!(!written(&tester, "status").contains("antilia-popover-body"));

    let mut tester = page().await;
    tester.fire_with("status", "close", &[("opening", "one")]).await;
    tester.assert_status(StatusCode::BAD_REQUEST);

    let mut tester = page().await;
    tester.fire("status", "close").await;
    tester.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_popover_takes_the_look_around_it() {
    let tester = page().await;
    let html = written(&tester, "bootstrap");

    assert!(html.contains("antilia-popover-header popover-header"), "{html}");
}

#[tokio::test]
async fn a_popover_brings_its_module_and_style_sheets() {
    let tester = page().await;
    let html = tester.html();

    for asset in [
        "/widgets/modules/popover-",
        "/widgets/popover-",
        "/widgets/server/popover-",
    ] {
        assert!(html.contains(asset), "{asset} in {html}");
    }
}

#[tokio::test]
async fn a_popover_wider_than_a_length_is_refused() {
    let mut wide = Tester::new(app());
    wide.start::<WidePage>(()).await;
    wide.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(wide.html().contains("no wider than a length"), "{}", wide.html());
}

/// The states the server writes, each with a fixture of the contract and the popover of the page that is it;
/// `placed` and `closing` are the module's, which the browser test checks.
const WRITTEN: [(&str, &str, &str); 5] = [
    ("closed", "closed.html", "#bails-closed"),
    ("open", "open.html", "#bails-status"),
    ("untitled", "untitled.html", "#bails-untitled"),
    ("plain", "plain.html", "#bails-plain"),
    ("styled", "styled.html", "#bails-styled"),
];

#[tokio::test]
async fn the_markup_of_each_state_the_server_writes_keeps_the_contract_of_advanced_widgets() {
    let contract = markup_contract::contract("popover");
    let html = page().await.html().to_owned();

    for (state, fixture, element) in WRITTEN {
        assert_eq!(
            markup_contract::check(&contract, state, fixture, &html, element),
            Vec::<String>::new(),
            "{state}: {fixture} in {html}"
        );
    }
    for (state, expected) in &contract.states {
        for fixture in &expected.fixtures {
            assert!(
                ["placed", "closing"].contains(&state.as_str())
                    || WRITTEN.iter().any(|(s, f, _)| s == state && f == fixture),
                "the contract's {state}: {fixture} is checked"
            );
        }
    }
}
