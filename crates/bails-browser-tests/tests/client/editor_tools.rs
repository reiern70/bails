//! The tools of the rich text editor where the cursor is: those that cannot act, the form of the link without a tool of
//! the toolbar, the bubble menu, and the code blocks (#1227).

use antilia_widgets::{RichTextEditor, RichTextEditorOptions, RichTextState, RichTextTool, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::text::Texts;
use bails::{App, Component, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path};
use serde::{Deserialize, Serialize};

const TEXT: &str = "<p>one <code>two</code></p><pre><code class=\"language-javascript\">let a</code></pre>\
                    <ul><li><p>item</p></li></ul>";

#[template("editor_tools.html")]
struct ToolsView;

#[derive(Default, Serialize, Deserialize)]
struct Written {
    bare: String,
    full: String,
    bare_state: RichTextState,
    full_state: RichTextState,
}

struct ToolsPage;

impl Page for ToolsPage {
    type Params = ();
    type State = Written;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Written> {
        Ok(Written {
            bare: TEXT.to_owned(),
            full: TEXT.to_owned(),
            ..Written::default()
        })
    }

    fn build(_state: &Written) -> Box<dyn Component<Written>> {
        Box::new(ToolsView {
            bare: RichTextEditor::new(lens!(Written => bare), lens!(Written => bare_state)).options(
                RichTextEditorOptions {
                    toolbar: Vec::new(),
                    bubble_menu: true,
                    ..RichTextEditorOptions::default()
                },
            ),
            full: RichTextEditor::new(lens!(Written => full), lens!(Written => full_state)).options(
                RichTextEditorOptions {
                    toolbar: vec![vec![
                        RichTextTool::Heading,
                        RichTextTool::Bold,
                        RichTextTool::Superscript,
                        RichTextTool::Subscript,
                        RichTextTool::TextColor,
                        RichTextTool::Link,
                        RichTextTool::CodeBlock,
                        RichTextTool::Table,
                    ]],
                    bubble_menu: true,
                    code_languages: Some(vec!["java".to_owned()]),
                    ..RichTextEditorOptions::default()
                },
            ),
        })
    }
}

async fn page() -> (Server, Browser, Tab) {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ToolsPage>("/tools")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/tools")).await;
    tab.wait_for("document.querySelectorAll('.ProseMirror').length === 2")
        .await;
    (server, browser, tab)
}

fn one(selector: &str) -> String {
    format!("document.querySelector({selector:?})")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_link_of_an_editor_without_a_toolbar_is_written_in_the_form_of_its_bubble() {
    let (_server, browser, tab) = page().await;
    let editor = by_path("bare");
    let bubble = format!("{editor} > .antilia-rich-text-bubble");
    let shown = |selector: &str| format!("({0} !== null && {0}.offsetParent !== null)", one(selector));
    let href = format!("{bubble} input[data-field=\"href\"]");

    tab.double_click(&format!("{editor} .ProseMirror li p")).await;
    tab.wait_for(&shown(&bubble)).await;
    tab.click(&format!("{bubble} button[data-tool=\"link\"]")).await;
    tab.wait_for(&format!(
        "{} && document.activeElement === {}",
        shown(&href),
        one(&href)
    ))
    .await;
    assert!(
        !tab.eval::<bool>(&shown(&format!("{bubble} button[data-action=\"remove\"]")))
            .await,
        "no link to remove (#1461)"
    );
    tab.type_text("https://bails.example/a").await;
    tab.press("Enter").await;
    let link = format!("{editor} .ProseMirror a[href=\"https://bails.example/a\"]");
    tab.wait_for(&format!("{} !== null && !{}", one(&link), shown(&href)))
        .await;

    // With nothing selected the bubble shows for its form alone, and goes with it.
    tab.wait_for(&format!(
        "document.activeElement === {}",
        one(&format!("{editor} .ProseMirror"))
    ))
    .await;
    tab.press("ArrowRight").await;
    tab.wait_for(&format!("!{}", shown(&bubble))).await;
    tab.press_ctrl("k").await;
    tab.wait_for(&format!(
        "{} && document.activeElement === {}",
        shown(&href),
        one(&href)
    ))
    .await;
    tab.press("Escape").await;
    tab.wait_for(&format!(
        "!{} && document.activeElement === {}",
        shown(&bubble),
        one(&format!("{editor} .ProseMirror"))
    ))
    .await;

    // No format applies in a block of code, whose language shows only where languages are offered.
    tab.double_click(&format!("{editor} .ProseMirror pre code")).await;
    tab.wait_for("!getSelection().isCollapsed").await;
    assert!(!tab.eval::<bool>(&shown(&bubble)).await);
    tab.press_ctrl("k").await;
    assert!(!tab.eval::<bool>(&shown(&href)).await);
    assert!(
        !tab.eval::<bool>(&format!(
            "'antiliaLanguage' in {}.dataset",
            one(&format!("{editor} .ProseMirror pre"))
        ))
        .await
    );
    assert!(browser.take_violations().is_empty());
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_tools_that_cannot_act_at_the_cursor_are_disabled_and_a_block_of_code_goes_back_to_a_paragraph() {
    let (_server, browser, tab) = page().await;
    let editor = by_path("full");
    let toolbar = format!("{editor} > .antilia-rich-text-toolbar");
    let disabled = |selector: &str, is: bool| {
        format!(
            "{}.getAttribute('aria-disabled') === '{is}'",
            one(&format!("{toolbar} {selector}"))
        )
    };
    let tool = |name: &str| format!("button[data-tool=\"{name}\"]");
    assert!(
        tab.eval::<bool>(&format!(
            "document.getElementById({}.getAttribute('aria-controls')) === {}",
            one(&toolbar),
            one(&format!("{editor} .ProseMirror"))
        ))
        .await
    );

    tab.click(&format!("{editor} .ProseMirror > p code")).await;
    tab.wait_for(&disabled(&tool("textColor"), true)).await;

    tab.click(&format!("{editor} .ProseMirror pre")).await;
    let pre = one(&format!("{editor} .ProseMirror pre"));
    tab.wait_for(&format!("{pre}.dataset.antiliaLanguage === 'JavaScript'"))
        .await;
    for name in ["bold", "textColor", "link"] {
        tab.wait_for(&disabled(&tool(name), true)).await;
    }
    for name in ["heading", "codeBlock", "table"] {
        tab.wait_for(&disabled(&tool(name), false)).await;
    }
    tab.wait_for(&disabled("[data-command=\"deleteTable\"]", true)).await;

    let paragraph = format!("{toolbar} {} + ul .antilia-rich-text-menu-item", tool("codeBlock"));
    tab.click(&format!("{toolbar} {}", tool("codeBlock"))).await;
    tab.wait_for(&format!("{}.getAttribute('aria-checked') === 'false'", one(&paragraph)))
        .await;
    tab.click(&paragraph).await;
    tab.wait_for(&format!("{pre} === null && {}", disabled(&tool("link"), false)))
        .await;
    tab.wait_for(&format!("{}.getAttribute('aria-checked') === 'true'", one(&paragraph)))
        .await;

    tab.click(&format!("{toolbar} {}", tool("table"))).await;
    tab.click(&format!("{toolbar} [data-command=\"insertTable\"]")).await;
    tab.wait_for(&disabled("[data-command=\"insertTable\"]", true)).await;
    tab.wait_for(&disabled(&tool("table"), false)).await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_bubble_raises_and_lowers_the_text_selected() {
    let (_server, browser, tab) = page().await;
    let editor = by_path("bare");
    let bubble = format!("{editor} > .antilia-rich-text-bubble");

    tab.double_click(&format!("{editor} .ProseMirror li p")).await;
    for (tool, element) in [("superscript", "sup"), ("subscript", "sub")] {
        let button = format!("{bubble} button[data-tool=\"{tool}\"]");
        let written = one(&format!("{editor} .ProseMirror li {element}"));
        tab.wait_for(&format!("({0} !== null && {0}.offsetParent !== null)", one(&button)))
            .await;
        tab.click(&button).await;
        tab.wait_for(&format!("{written}?.textContent === 'item'")).await;
        tab.click(&button).await;
        tab.wait_for(&format!("{written} === null")).await;
    }
    assert!(browser.take_violations().is_empty());
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_text_ending_in_a_list_is_written_without_an_empty_paragraph_and_text_is_raised_or_lowered_not_both() {
    let (_server, browser, tab) = page().await;
    let editor = by_path("full");
    let content = one(&format!("{editor} .ProseMirror"));
    let written = one(&format!("{editor} textarea"));
    assert_eq!(
        tab.eval::<String>(&format!("{content}.lastElementChild.tagName")).await,
        "UL"
    );

    tab.double_click(&format!("{editor} .ProseMirror li p")).await;
    for (tool, tag) in [("superscript", "sup"), ("subscript", "sub"), ("superscript", "sup")] {
        tab.click(&format!(
            "{editor} > .antilia-rich-text-toolbar button[data-tool=\"{tool}\"]"
        ))
        .await;
        tab.wait_for(&format!(
            "{written}.value.endsWith('<ul><li><p><{tag}>item</{tag}></p></li></ul>')"
        ))
        .await;
    }
    assert!(browser.take_violations().is_empty());
    browser.close().await;
}
