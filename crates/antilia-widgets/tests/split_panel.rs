//! The split panels (#115): nested, their position, limits and texts in the markup, what the browser sends kept in the
//! state through a lens, refused when wrong, and a panel that neither moves nor collapses taking no events.

use antilia_widgets::{
    SplitOrientation, SplitPane, SplitPanel, SplitPanelAt, SplitSize, SplitState, WidgetTextsExt, WidgetsExt,
};
use bails::{
    App, Component, ComponentExt, Container, EventContext, Handle, Label, Link, Mode, Page, PageContext, Result, Texts,
    lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const SPLITS: Handle = Handle::new();

const EDITOR: Handle = Handle::new();

/// What no component carries.
const ABSENT: Handle = Handle::new();

#[template("templates/split_panel.html")]
struct SplitsView;

#[derive(Default, Serialize, Deserialize)]
struct Layout {
    editor: SplitState,
    inner: SplitState,
    fixed: SplitState,
    splits: u32,
}

struct SplitsPage;

impl Page for SplitsPage {
    type Params = ();
    type State = Layout;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Layout> {
        Ok(Layout::default())
    }

    fn build(_layout: &Layout) -> Box<dyn Component<Layout>> {
        Box::new(SplitsView {
            editor: SplitPanel::new(lens!(Layout => editor))
                .position(SplitSize::Pixels(220))
                .min(SplitSize::Pixels(120))
                .max(SplitSize::Percent(60.0))
                .collapsible(true)
                .stack_below(760)
                .on_split(|layout: &mut Layout, _, cx| {
                    layout.splits += 1;
                    cx.add(&SPLITS);
                })
                .with_children(splits_view::Editor {
                    first: Container::empty(),
                    second: Container::new(splits_view::editor::Second {
                        inner: SplitPanel::new(lens!(Layout => inner))
                            .orientation(SplitOrientation::Vertical)
                            .position(SplitSize::Percent(70.0))
                            .min_second(SplitSize::Percent(10.0))
                            .with_children(splits_view::editor::second::Inner {
                                first: Container::empty(),
                                second: Container::empty(),
                            }),
                    }),
                })
                .handle(EDITOR),
            fixed: SplitPanel::new(lens!(Layout => fixed))
                .resizable(false)
                .with_children(splits_view::Fixed {
                    first: Container::empty(),
                    second: Container::empty(),
                }),
            splits: Label::new(|layout: &Layout| layout.splits.to_string()).handle(SPLITS),
            toggle: Link::new(|layout: &mut Layout, cx: &mut EventContext<'_>| {
                let shown = layout.editor.collapsed != Some(SplitPane::Second);
                layout.editor.collapsed = shown.then_some(SplitPane::Second);
                SplitPanelAt::new(&EDITOR).collapse(cx, layout.editor.collapsed);
            }),
            by_path: Link::new(|_: &mut Layout, cx: &mut EventContext<'_>| {
                SplitPanelAt::new("editor").collapse(cx, Some(SplitPane::First));
            }),
            nowhere: Link::new(|_: &mut Layout, cx: &mut EventContext<'_>| {
                SplitPanelAt::new(&ABSENT).collapse(cx, None);
            }),
        })
    }
}

fn app() -> App {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<SplitsPage>("/splits")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build()
}

async fn page() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<SplitsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn written(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the panel is there").html().to_owned()
}

#[tokio::test]
async fn a_panel_writes_its_panes_its_divider_and_its_limits() {
    let tester = page().await;
    let html = written(&tester, "editor");

    assert!(
        html.contains(r#"class="antilia-split antilia-split-horizontal antilia-split-pixels""#),
        "{html}"
    );
    for attribute in [
        r#"data-antilia-split="horizontal""#,
        r#"data-antilia-position="220px""#,
        r#"data-antilia-initial="220px""#,
        r#"data-antilia-min="120px""#,
        r#"data-antilia-max="60%""#,
        r#"data-antilia-stack-below="760""#,
        r#"data-antilia-collapsed="""#,
        r#"data-antilia-collapse-first="Hide the left pane""#,
        r#"data-antilia-restore="Show both panes""#,
        "data-bails-on-split=",
        r#"data-bails-ajax="{&quot;split&quot;:{&quot;nv&quot;:true}}""#,
    ] {
        assert!(html.contains(attribute), "{attribute} in {html}");
    }
    assert!(
        html.contains(
            r#"<div id="bails-editor-first" class="antilia-split-pane antilia-split-first"><div bails:id="first""#
        ),
        "{html}"
    );
    assert!(
        html.contains(
            r#"<div class="antilia-split-divider" role="separator" aria-orientation="vertical" aria-label="Drag, or use the arrow keys, to resize the panes" aria-controls="bails-editor-first" tabindex="0" aria-valuemin="0" aria-valuemax="100"><span class="antilia-split-collapse antilia-split-collapse-first" aria-hidden="true"></span>"#
        ),
        "{html}"
    );
    assert!(html.contains("Editor &lt;&amp;&gt;"), "{html}");

    let inner = written(&tester, "editor:second:inner");
    assert!(
        inner.contains("antilia-split-vertical") && inner.contains(r#"aria-orientation="horizontal""#),
        "{inner}"
    );
    assert!(
        inner.contains(r#"aria-valuenow="70""#) && !inner.contains("data-antilia-collapsed"),
        "{inner}"
    );
    assert!(tester.html().contains("/widgets/modules/split-panel-") && tester.html().contains("/widgets/split-panel-"));
}

#[tokio::test]
async fn what_the_browser_sends_is_kept_and_written_again() {
    let mut tester = page().await;
    tester
        .fire_with("editor", "split", &[("position", "300px"), ("collapsed", "second")])
        .await;
    tester.assert_text("splits", "1");
    tester
        .fire_with("editor", "split", &[("position", "300px"), ("collapsed", "second")])
        .await;
    tester.assert_text("splits", "1");
    tester
        .fire_with(
            "editor:second:inner",
            "split",
            &[("position", "62.5%"), ("collapsed", "first")],
        )
        .await;
    tester.reload().await;

    let html = written(&tester, "editor");
    assert!(html.contains("antilia-split-collapsed-second"), "{html}");
    assert!(
        html.contains(r#"data-antilia-position="300px" data-antilia-initial="220px""#),
        "{html}"
    );
    let inner = written(&tester, "editor:second:inner");
    assert!(inner.contains(r#"data-antilia-position="62.5%""#), "{inner}");
    assert!(
        !inner.contains("collapsed"),
        "the inner panel does not collapse: {inner}"
    );

    tester
        .fire_with("editor", "split", &[("position", ""), ("collapsed", "")])
        .await;
    tester.reload().await;
    assert!(written(&tester, "editor").contains(r#"data-antilia-position="220px""#));
}

#[tokio::test]
async fn a_wrong_position_or_pane_is_refused() {
    for (position, collapsed) in [("120%", ""), ("wide", ""), ("-3px", ""), ("30%", "both")] {
        let mut tester = page().await;
        tester
            .fire_with("editor", "split", &[("position", position), ("collapsed", collapsed)])
            .await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn a_panel_that_neither_moves_nor_collapses_takes_no_events() {
    let tester = page().await;
    let html = written(&tester, "fixed");
    assert!(
        html.contains("antilia-split-fixed") && html.contains(r#"aria-disabled="true""#),
        "{html}"
    );
    assert!(
        !html.contains("data-bails-on-split") && !html.contains("tabindex"),
        "{html}"
    );
}

#[test]
fn a_state_keeps_its_size_and_pane_in_json() {
    let state = SplitState {
        position: Some(SplitSize::Percent(30.0)),
        collapsed: Some(SplitPane::Second),
    };
    let json = serde_json::to_string(&state).expect("it writes");
    assert_eq!(json, r#"{"position":{"percent":30.0},"collapsed":"second"}"#);
}

#[tokio::test]
async fn a_panel_is_named_by_its_path_too_and_one_nothing_carries_fails_the_event() {
    let mut tester = page().await;
    tester.click("by_path").await;
    let calls = tester.calls();
    assert_eq!(
        calls[0].args,
        [serde_json::json!({ "id": "bails-editor", "pane": "first" })]
    );
    tester.click("nowhere").await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn the_server_collapses_a_pane_without_writing_the_panel_again() {
    let mut tester = page().await;
    for pane in [serde_json::json!("second"), serde_json::Value::Null] {
        tester.click("toggle").await;
        let calls = tester.calls();
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert_eq!(calls[0].name, "antilia.split.collapse");
        assert_eq!(
            calls[0].args,
            [serde_json::json!({ "id": "bails-editor", "pane": pane })]
        );
        tester.assert_not_updated("editor").assert_text("splits", "0");
    }
    tester.click("toggle").await;
    tester.reload().await;
    let html = written(&tester, "editor");
    assert!(html.contains(r#"data-antilia-collapsed="second""#), "{html}");
}
