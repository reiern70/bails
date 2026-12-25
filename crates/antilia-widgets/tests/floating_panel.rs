//! The floating panels (#414): closed and open as their state says, over their container or the page, closed by their
//! link with JavaScript and without, their options, texts, look and assets.

use antilia_widgets::{DialogState, FloatingPanel, Look, LookExt, Placement, WidgetTextsExt, WidgetsExt};
use bails::{
    App, Component, ComponentExt, Form, Handle, Label, Link, Mode, Page, PageContext, Result, TextField, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const CLOSED: Handle = Handle::new();

#[template("templates/floating_panel.html")]
struct PanelsView;

#[derive(Default, Serialize, Deserialize)]
struct Board {
    edit: DialogState,
    over_page: bool,
    closed: u32,
    name: String,
    inline: DialogState,
    fixed: DialogState,
    bootstrap: DialogState,
}

struct PanelsPage;

impl Page for PanelsPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        let mut board = Board::default();
        for state in [&mut board.inline, &mut board.fixed, &mut board.bootstrap] {
            *state = serde_json::from_value(serde_json::json!({"open": true, "opened": 1})).unwrap();
        }
        Ok(board)
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(PanelsView {
            open: Link::new(|board: &mut Board, cx| board.edit.open(cx, "edit")),
            over_page: Link::new(|board: &mut Board, cx| {
                board.over_page = true;
                board.edit.open(cx, "edit");
            }),
            closed: Label::new(|board: &Board| board.closed.to_string()).handle(CLOSED),
            edit: FloatingPanel::new(lens!(Board => edit), |board: &Board| format!("Edit <{}>", board.name))
                .placement(|board: &Board| {
                    if board.over_page {
                        Placement::Page
                    } else {
                        Placement::Container
                    }
                })
                .on_close(|board: &mut Board, cx| {
                    board.closed += 1;
                    cx.add(&CLOSED);
                })
                .with_children(panels_view::Edit {
                    form: Form::new(panels_view::edit::Form {
                        name: TextField::new(lens!(Board => name)),
                        save: bails::Button::new(|_: &mut Board, _| {}),
                    }),
                }),
            inline: FloatingPanel::new(lens!(Board => inline), |_: &Board| "Inline".to_owned())
                .placement(|_: &Board| Placement::Inline),
            fixed: FloatingPanel::new(lens!(Board => fixed), |_: &Board| "Fixed".to_owned())
                .closable(false)
                .draggable(false),
            bootstrap: FloatingPanel::new(lens!(Board => bootstrap), |_: &Board| "Bootstrap".to_owned())
                .look(|_: &Board| Look::BOOTSTRAP),
        })
    }
}

fn app() -> App {
    App::builder()
        .mount::<PanelsPage>("/panels")
        .widgets()
        .mode(Mode::Development)
        .build()
}

async fn page() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<PanelsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn written(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the panel is there").html().to_owned()
}

fn close_href(html: &str) -> String {
    let link = &html[html.find("antilia-floating-panel-close").expect("a close link")..];
    let start = link.find("href=\"").unwrap() + 6;
    link[start..start + link[start..].find('"').unwrap()].replace("&amp;", "&")
}

#[tokio::test]
async fn a_closed_panel_is_its_element_hidden_and_a_link_opens_it_over_its_container() {
    let mut tester = page().await;
    let closed = written(&tester, "edit");
    assert!(closed.contains(" hidden"), "{closed}");
    assert!(!closed.contains("antilia-floating-panel"), "{closed}");
    assert!(
        tester.element("edit:form").is_none(),
        "nothing of a closed panel is written"
    );

    tester.click("open").await;
    tester.assert_updated("edit");
    let open = written(&tester, "edit");
    for part in [
        r#"class="antilia-floating-overlay""#,
        r#"data-antilia-floating-draggable="true""#,
        r#"<div class="antilia-floating-overlay-veil"></div>"#,
        r#"<div class="antilia-floating-overlay-window" role="dialog" aria-modal="true" aria-labelledby="bails-edit-title">"#,
        r#"<div class="antilia-floating-panel"><div class="antilia-floating-panel-header">"#,
        r#"<span id="bails-edit-title" class="antilia-floating-panel-title">Edit &lt;&gt;</span></div>"#,
        r#"<div class="antilia-floating-panel-body"><form"#,
        r#"role="button" aria-label="Close" title="Close"><svg aria-hidden="true" viewBox="0 0 16 16">"#,
    ] {
        assert!(open.contains(part), "{part} in {open}");
    }
    assert!(
        !open.contains("antilia-floating-overlay-page") && !open.contains(" hidden"),
        "{open}"
    );
    assert!(tester.element("edit:form:name").is_some());
}

#[tokio::test]
async fn an_inline_panel_is_a_part_of_the_page_and_closes() {
    let mut tester = page().await;
    let open = written(&tester, "inline");
    for part in [
        r#"class="antilia-floating-inline""#,
        r#"<div role="group" aria-labelledby="bails-inline-title"><div class="antilia-floating-panel">"#,
        r#"role="button" aria-label="Close""#,
    ] {
        assert!(open.contains(part), "{part} in {open}");
    }
    for part in ["overlay", "aria-modal", "draggable"] {
        assert!(!open.contains(part), "{part} in {open}");
    }
    tester.fire("inline", "close").await;
    let closed = written(&tester, "inline");
    assert!(
        closed.contains(" hidden") && !closed.contains("antilia-floating"),
        "{closed}"
    );
}

#[tokio::test]
async fn a_panel_over_the_page_is_framed_so() {
    let mut tester = page().await;
    tester.click("over_page").await;
    let open = written(&tester, "edit");
    assert!(
        open.contains(r#"class="antilia-floating-overlay antilia-floating-overlay-page""#),
        "{open}"
    );
}

#[tokio::test]
async fn its_close_link_closes_it_by_ajax_and_its_handler_runs_once() {
    let mut tester = page().await;
    tester.click("open").await;
    let open = written(&tester, "edit");
    assert!(open.contains("data-bails-on-click"), "{open}");
    assert!(open.contains("data-bails-on-close="), "{open}");

    tester.fire("edit", "close").await;
    tester.assert_updated("edit").assert_text("closed", "1");
    assert!(tester.element("edit:form").is_none());

    tester.fire("edit", "close").await;
    let answer = tester.ajax_answer().unwrap();
    assert!(answer.updates.is_empty(), "closed already, nothing changes");
    tester.reload().await;
    tester.assert_text("closed", "1");
    assert!(written(&tester, "edit").contains(" hidden"), "the page's state follows");
}

#[tokio::test]
async fn without_javascript_its_close_link_closes_it_and_the_page_loads_again() {
    let mut tester = page().await;
    tester.set_javascript(false);
    tester.click("open").await;
    assert!(tester.ajax_answer().is_none());
    tester.form("edit:form").fill("name", "Ada").submit_with("save").await;
    assert!(written(&tester, "edit").contains("Edit &lt;Ada&gt;"), "open still");

    let href = close_href(&written(&tester, "edit"));
    tester.get(&href).await;
    tester.assert_text("closed", "1");
    assert!(written(&tester, "edit").contains(" hidden"));
}

#[tokio::test]
async fn a_panel_neither_closable_nor_draggable_has_no_close_link_and_takes_no_close() {
    let tester = page().await;
    let fixed = written(&tester, "fixed");
    assert!(!fixed.contains("antilia-floating-panel-close"), "{fixed}");
    assert!(!fixed.contains("data-antilia-floating-draggable"), "{fixed}");
    assert!(fixed.contains("<p>Ada &lt;&amp;&gt; Grace</p>"), "{fixed}");
    assert!(!fixed.contains("data-bails-on-close"), "{fixed}");
}

#[tokio::test]
async fn a_panel_in_a_look_takes_its_classes() {
    let tester = page().await;
    let bootstrap = written(&tester, "bootstrap");
    assert!(
        !bootstrap.contains(r#"<div class="antilia-floating-panel">"#),
        "{bootstrap}"
    );
    assert!(
        bootstrap.contains(r#"<div class="antilia-floating-panel "#),
        "{bootstrap}"
    );
}

#[tokio::test]
async fn the_panel_asks_for_its_module_and_style_sheets() {
    let tester = page().await;
    let head = tester.head();
    let asks = |start: &str, end: &str| {
        head.iter()
            .any(|item| item.url.starts_with(start) && item.url.ends_with(end))
    };
    assert!(asks("/_bails/widgets/modules/floating-panel-", ".js"), "{head:?}");
    assert!(asks("/_bails/widgets/floating-panel-", ".css"), "{head:?}");
    assert!(asks("/_bails/widgets/floating-frame-", ".css"), "{head:?}");
    assert!(asks("/_bails/widgets/look-", ".css"), "{head:?}");
}

#[tokio::test]
async fn the_panel_reads_its_texts_in_the_page_language() {
    for (language, close) in [("de", "Schließen"), ("es", "Cerrar"), ("fr", "Fermer")] {
        let app = App::builder()
            .mode(Mode::Development)
            .mount::<PanelsPage>("/panels")
            .widgets()
            .texts(bails::Texts::builder().widget_texts(&[language]).build().unwrap())
            .build();
        let mut tester = Tester::new(app);
        tester.set_header(http::header::ACCEPT_LANGUAGE, language);
        tester.start::<PanelsPage>(()).await;
        let bootstrap = written(&tester, "bootstrap");
        assert!(
            bootstrap.contains(&format!(r#"aria-label="{close}" title="{close}""#)),
            "{bootstrap}"
        );
    }
}
