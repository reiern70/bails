//! The blocks of code of a rich text in the colors of their language (#558): the server's lexers cutting the texts of
//! the fixture the editor's module is checked by too, the menu of the tool code block, and the view highlighting a
//! saved text.

use antilia_widgets::rich_text::{
    HIGHLIGHTED_LANGUAGES, RichTextEditor, RichTextEditorOptions, RichTextState, RichTextTool, highlight_code,
    highlight_html,
};
use antilia_widgets::{RichTextPolicy, RichTextView, WidgetTextsExt, WidgetsExt};
use bails::text::Texts;
use bails::{App, Component, Mode, Page, PageContext, Result, lens, template};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

/// The fixture of widgets/test/code-highlight.test.mjs.
fn fixture() -> serde_json::Value {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../widgets/test/contracts/code-highlight.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("the fixture reads")).expect("the fixture is JSON")
}

#[test]
fn each_text_of_the_fixture_is_cut_into_its_pieces_as_the_module_cuts_it() {
    let fixture = fixture();
    let cases = fixture["cases"].as_array().expect("the cases");
    for language in HIGHLIGHTED_LANGUAGES {
        assert!(cases.iter().any(|case| case["language"] == language), "{language}");
    }
    for case in cases {
        let pieces: Vec<serde_json::Value> = highlight_code(
            case["language"].as_str().expect("a language"),
            case["code"].as_str().expect("a code"),
        )
        .into_iter()
        .map(|(kind, text)| serde_json::json!([kind, text]))
        .collect();
        assert_eq!(serde_json::Value::Array(pieces), case["pieces"], "{}", case["name"]);
    }
}

#[test]
fn blocks_in_a_language_highlighted_have_their_pieces_in_spans() {
    assert_eq!(
        highlight_html(
            r#"<p>a</p><pre><code class="language-java">int a = b &lt; 1 &amp;&amp; c;</code></pre><p>z</p>"#
        ),
        concat!(
            r#"<p>a</p><pre><code class="language-java"><span class="tok-keyword">int</span> a "#,
            r#"<span class="tok-operator">=</span> b <span class="tok-operator">&lt;</span> "#,
            r#"<span class="tok-number">1</span> <span class="tok-operator">&amp;&amp;</span> c;</code></pre><p>z</p>"#,
        )
    );
    assert_eq!(
        highlight_html(r#"<pre><code class="language-json">{"a": "&#60;&#x3e;"}</code></pre>"#),
        r#"<pre><code class="language-json">{<span class="tok-propertyName">"a"</span>: <span class="tok-string">"&lt;&gt;"</span>}</code></pre>"#
    );
    for html in [
        r#"<pre><code class="language-rust">fn main() {}</code></pre>"#,
        r#"<pre><code>int a;</code></pre>"#,
        r#"<pre><code class="language-java">int <b>a</b>;</code></pre>"#,
        r#"<pre><code class="language-java">int &unknown; a;</code></pre>"#,
        r#"<pre><code class="language-java">int a;"#,
    ] {
        assert_eq!(highlight_html(html), html);
    }
}

#[template("templates/rich_text_highlight.html")]
struct CodeView;

#[derive(Default, Serialize, Deserialize)]
struct Code {
    text: String,
    state: RichTextState,
}

struct CodePage;

impl Page for CodePage {
    type Params = ();
    type State = Code;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Code> {
        Ok(Code {
            text: r#"<pre><code class="language-java">return null;</code></pre><pre><code>plain</code></pre>"#
                .to_owned(),
            ..Code::default()
        })
    }

    fn build(_code: &Code) -> Box<dyn Component<Code>> {
        Box::new(CodeView {
            code: RichTextEditor::new(lens!(Code => text), lens!(Code => state)).options(RichTextEditorOptions {
                highlight_code: true,
                toolbar: vec![vec![RichTextTool::CodeBlock]],
                ..RichTextEditorOptions::default()
            }),
            plain: RichTextEditor::new(lens!(Code => text), lens!(Code => state)).options(RichTextEditorOptions {
                code_languages: Some(vec![
                    " rust ".to_owned(),
                    "java".to_owned(),
                    "rust".to_owned(),
                    "a b".to_owned(),
                ]),
                toolbar: vec![vec![RichTextTool::CodeBlock]],
                ..RichTextEditorOptions::default()
            }),
            view: RichTextView::new(|code: &Code| code.text.clone(), RichTextPolicy::all()).highlighted(),
        })
    }
}

async fn page() -> Tester {
    let texts = Texts::builder()
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<CodePage>("/")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<CodePage>(()).await;
    tester
}

#[tokio::test]
async fn the_tool_code_block_has_a_menu_of_the_languages() {
    let tester = page().await;
    let code = tester.element("code").expect("the editor").html().to_owned();
    assert!(code.contains("&quot;highlight&quot;:true"), "{code}");
    assert!(
        code.contains(r#"data-tool="codeBlock" title="Code block" aria-label="Code block" tabindex="-1" aria-haspopup="menu" aria-expanded="false">"#),
        "{code}"
    );
    let items: Vec<&str> = code
        .split("data-language=\"")
        .skip(1)
        .map(|item| item.split("</button>").next().unwrap_or_default())
        .collect();
    assert_eq!(
        items,
        [
            "\">Plain text",
            "java\">Java",
            "javascript\">JavaScript",
            "typescript\">TypeScript",
            "json\">JSON",
            "markdown\">Markdown"
        ]
    );
    assert!(
        code.contains(
            r#"aria-checked="false">Paragraph</button></li><li role="separator" class="antilia-rich-text-menu-separator"></li>"#
        ),
        "{code}"
    );
    assert!(
        code.contains(
            "&quot;codeNames&quot;:{&quot;java&quot;:&quot;Java&quot;,&quot;javascript&quot;:&quot;JavaScript&quot;,"
        ),
        "{code}"
    );
    let plain = tester.element("plain").expect("the editor").html().to_owned();
    assert!(!plain.contains("&quot;highlight&quot;"), "{plain}");
    let items: Vec<&str> = plain
        .split("data-language=\"")
        .skip(1)
        .map(|item| item.split('"').next().unwrap_or_default())
        .collect();
    assert_eq!(items, ["", "rust", "java"]);
    assert!(
        tester.html().contains("/_bails/widgets/code-editor-"),
        "the colors are the code editor's"
    );
}

#[tokio::test]
async fn the_view_shows_the_blocks_of_code_in_their_colors() {
    let tester = page().await;
    let view = tester.element("view").expect("the view").html().to_owned();
    assert!(
        view.contains(concat!(
            r#"<pre><code class="language-java"><span class="tok-keyword">return</span> "#,
            r#"<span class="tok-atom">null</span>;</code></pre><pre><code>plain</code></pre>"#
        )),
        "{view}"
    );
}
