//! The features of the page's own of the rich text editor (#1228): a menu, an action and a toggle replacing a built-in
//! one, placed in the toolbar, with the options of each editor, a plain extension of Tiptap's, a node of the document
//! as JSON, and the highlighter of the page's own.

use antilia_widgets::rich_text::{RichTextExtension, RichTextExtensionTool, Values};
use antilia_widgets::{
    RichTextEditor, RichTextEditorOptions, RichTextFormat, RichTextState, RichTextTool, WidgetTextsExt, WidgetsExt,
};
use axum::Router;
use bails::text::Texts;
use bails::{App, Component, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_path};
use serde::{Deserialize, Serialize};

/// Registers all but the plain extension, whose class it takes from the kit.
const FEATURES: &str = r#"
    const features = (window.antiliaRichTextExtensions ??= new Map());
    features.set("variables", (kit) => {
        window.kit = kit;
        const insert = (name) => (editor) =>
            editor.chain().focus().insertContent({ type: "variable", attrs: { name } }).run();
        return {
            extension: kit.Node.create({
                name: "variable",
                group: "inline",
                inline: true,
                atom: true,
                addAttributes: () => ({ name: { default: null } }),
                parseHTML: () => [{ tag: "var[name]" }],
                renderHTML: ({ HTMLAttributes }) => ["var", HTMLAttributes],
            }),
            tools: {
                variable: {
                    items: (editor) => [
                        ...kit.options.names.map((name) => ({
                            label: name,
                            checked: () => editor.isActive("variable", { name }),
                            run: insert(name),
                        })),
                        { label: "Never", enabled: () => false, run: () => (window.never = true) },
                    ],
                },
                star: {
                    enabled: (editor) => !editor.isActive("codeBlock"),
                    run: (editor) => editor.chain().focus().insertContent("*").run(),
                },
            },
        };
    });
    features.set("bold", (kit) => ({
        extension: kit.Mark.create({
            name: "bold",
            parseHTML: () => [{ tag: "b" }],
            renderHTML: () => ["b", 0],
        }),
        run: (editor) => editor.chain().focus().toggleMark("bold").run(),
        active: (editor) => editor.isActive("bold"),
    }));
    document.dispatchEvent(new Event("antilia-rich-text-extensions"));
"#;

const PLAIN: &str = r#"
    window.antiliaRichTextExtensions.set("plain", window.kit.Extension.create({
        name: "plain",
        onCreate() { window.plain = (window.plain ?? 0) + 1; },
    }));
    document.dispatchEvent(new Event("antilia-rich-text-extensions"));
"#;

const HIGHLIGHTER: &str = r#"
    window.antiliaRichTextHighlighter = (text, language) =>
        language === "ruby" ? [{ from: 0, to: 3, classes: "tok-keyword" }, { from: 2, to: 99, classes: "x" }] : null;
    document.dispatchEvent(new Event("antilia-rich-text-extensions"));
"#;

#[template("editor_tools.html")]
struct OwnView;

#[derive(Default, Serialize, Deserialize)]
struct Written {
    bare: String,
    full: String,
    bare_state: RichTextState,
    full_state: RichTextState,
}

fn variables(name: &str) -> RichTextExtension {
    RichTextExtension::new("variables")
        .elements(&["var"])
        .attribute("name", Values::Any, &["var"])
        .node("variable", vec![("name", Values::Any)])
        .options(serde_json::json!({ "names": [name] }))
        .with_tool(RichTextExtensionTool::menu("variable", "variable"))
        .with_tool(RichTextExtensionTool::action("star", "star").shortcut("Mod-Shift-K"))
}

fn options(name: &str) -> RichTextEditorOptions {
    RichTextEditorOptions {
        toolbar: vec![vec![
            RichTextTool::Bold,
            RichTextTool::Own("variable"),
            RichTextTool::Italic,
        ]],
        highlight_code: true,
        extensions: vec![
            variables(name),
            RichTextExtension::new("bold").with_tool(RichTextExtensionTool::toggle("bold", "strong")),
            RichTextExtension::new("plain"),
        ],
        ..RichTextEditorOptions::default()
    }
}

struct OwnPage;

impl Page for OwnPage {
    type Params = ();
    type State = Written;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Written> {
        Ok(Written {
            bare: "<p>one</p><pre><code class=\"language-ruby\">def a</code></pre>\
                   <pre><code class=\"language-json\">1</code></pre>"
                .to_owned(),
            ..Written::default()
        })
    }

    fn build(_state: &Written) -> Box<dyn Component<Written>> {
        Box::new(OwnView {
            bare: RichTextEditor::new(lens!(Written => bare), lens!(Written => bare_state))
                .options(options("customer")),
            full: RichTextEditor::new(lens!(Written => full), lens!(Written => full_state)).options(
                RichTextEditorOptions {
                    format: RichTextFormat::Json,
                    ..options("order")
                },
            ),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_features_of_the_page_s_own_bring_menus_actions_and_toggles_where_the_toolbar_names_them() {
    let texts = Texts::builder()
        .add("en", "variable = Variable\nstar = Star\nstrong = Strong")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<OwnPage>("/own")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/own")).await;
    let one = |selector: &str| format!("document.querySelector({selector:?})");

    tab.run(FEATURES).await;
    tab.wait_for("window.kit !== undefined").await;
    assert!(
        !tab.has(".ProseMirror").await,
        "an editor waits for each of its features"
    );
    tab.run(PLAIN).await;
    tab.wait_for("document.querySelectorAll('.ProseMirror').length === 2 && window.plain === 2")
        .await;

    let editor = by_path("bare");
    let tool = |name: &str| format!("{editor} > .antilia-rich-text-toolbar button[data-tool=\"{name}\"]");
    let area = one(&format!("{editor} textarea"));
    assert_eq!(
        tab.eval::<Vec<String>>(&format!(
            "Array.from(document.querySelectorAll({:?}), (each) => each.dataset.tool)",
            format!("{editor} > .antilia-rich-text-toolbar button[data-tool]")
        ))
        .await,
        ["bold", "variable", "italic", "star"]
    );
    assert_eq!(
        tab.eval::<String>(&format!("{}.title", one(&tool("star")))).await,
        "Star (Ctrl+Shift+K)"
    );

    // The toggle that replaces the built-in bold writes <b>.
    tab.double_click(&format!("{editor} .ProseMirror > p")).await;
    tab.click(&tool("bold")).await;
    tab.wait_for(&format!(
        "{area}.value.startsWith('<p><b>one</b></p>') && {}.getAttribute('aria-pressed') === 'true'",
        one(&tool("bold"))
    ))
    .await;

    // The menu, by the keyboard: its item runs and the focus goes back to the text.
    let menu = format!("{editor} [data-own]");
    tab.click(&format!("{editor} .ProseMirror > p")).await;
    tab.press("End").await;
    tab.click(&tool("variable")).await;
    tab.wait_for(&format!(
        "document.activeElement?.closest('[data-own]') === {}",
        one(&menu)
    ))
    .await;
    assert_eq!(
        tab.eval::<Vec<String>>(&format!(
            "Array.from({}.children, (item) => [item.textContent, item.getAttribute('role'), \
             item.getAttribute('aria-disabled')].join(' '))",
            one(&menu)
        ))
        .await,
        ["customer menuitemradio false", "Never menuitem true"]
    );
    tab.press("Enter").await;
    tab.wait_for(&format!(
        "{area}.value.includes('<var name=\"customer\"></var></p>') && {}.hidden && document.activeElement === {}",
        one(&menu),
        one(&format!("{editor} .ProseMirror"))
    ))
    .await;
    tab.click(&tool("star")).await;
    tab.wait_for(&format!(
        "{area}.value.includes('*</p>') || {area}.value.includes('*</b></p>')"
    ))
    .await;

    // The highlighter of the page's own colors its language, a piece past the text left out; the rest is the editor's.
    let colors = format!(
        "Array.from(document.querySelectorAll({:?}), (each) => each.className + ':' + each.textContent).join()",
        format!("{editor} .ProseMirror pre span")
    );
    tab.wait_for(&format!("{colors} === 'tok-number:1'")).await;
    tab.run(HIGHLIGHTER).await;
    tab.wait_for(&format!("{colors} === 'tok-keyword:def,tok-number:1'"))
        .await;

    tab.click(&format!("{editor} .ProseMirror pre")).await;
    tab.wait_for(&format!(
        "{}.getAttribute('aria-disabled') === 'true'",
        one(&tool("star"))
    ))
    .await;

    // In JSON, with its own options, the server keeps the node.
    let editor = by_path("full");
    tab.click(&format!("{editor} .ProseMirror")).await;
    tab.click(&format!("{editor} button[data-tool=\"variable\"]")).await;
    tab.click(&format!("{editor} [data-own] button")).await;
    let value = tab.value(&format!("{editor} textarea")).await;
    assert!(
        value.contains(r#"{"type":"variable","attrs":{"name":"order"}}"#),
        "{value}"
    );
    tab.reload().await;
    tab.run(FEATURES).await;
    tab.wait_for("window.kit !== undefined").await;
    let kept = tab.value(&format!("{editor} textarea")).await;
    assert!(kept.contains(r#""name":"order""#), "{kept}");
    // Both editors sent their last text as the page was left, at once (#1704).
    let kept = tab.value(&format!("{} textarea", by_path("bare"))).await;
    assert!(kept.contains(r#"<var name="customer">"#), "{kept}");
    assert!(browser.take_violations().is_empty());
    browser.close().await;
}
