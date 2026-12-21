//! The rich text editor on a page that requires Trusted Types (#1096): its text, the text last saved and the HTML
//! pasted parsed through its own policy, which the page lets through beside the client's.

use antilia_widgets::rich_text::RichTextFormat;
use antilia_widgets::{
    RICH_TEXT_TRUSTED_TYPES, RichTextEditor, RichTextEditorOptions, RichTextState, WidgetTextsExt, WidgetsExt,
};
use axum::Router;
use bails::headers::{Csp, Directive, SecurityHeaders};
use bails::text::Texts;
use bails::{App, Component, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path};
use serde::{Deserialize, Serialize};

#[template("editor_trusted.html")]
struct TrustedView;

#[derive(Default, Serialize, Deserialize)]
struct Written {
    html: String,
    saved: String,
    markdown: String,
    html_state: RichTextState,
    markdown_state: RichTextState,
}

struct TrustedPage;

impl Page for TrustedPage {
    type Params = ();
    type State = Written;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Written> {
        Ok(Written {
            html: "<p>one <code>two</code></p><ul><li><p>item</p></li></ul>".to_owned(),
            saved: "<p>one</p>".to_owned(),
            markdown: "one **two** <strong>three</strong>\n\n- item\n".to_owned(),
            ..Written::default()
        })
    }

    fn build(_state: &Written) -> Box<dyn Component<Written>> {
        Box::new(TrustedView {
            html: RichTextEditor::new(lens!(Written => html), lens!(Written => html_state))
                .saved(lens!(Written => saved)),
            markdown: RichTextEditor::new(lens!(Written => markdown), lens!(Written => markdown_state)).options(
                RichTextEditorOptions {
                    format: RichTextFormat::Markdown,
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
    let policy = Csp::strict()
        .trusted_types()
        .allow(Directive::TrustedTypes, RICH_TEXT_TRUSTED_TYPES);
    let app = App::builder()
        .mount::<TrustedPage>("/trusted")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .security_headers(SecurityHeaders::default().csp(policy))
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/trusted")).await;
    tab.wait_for("document.querySelectorAll('.ProseMirror').length === 2")
        .await;
    (server, browser, tab)
}

fn one(selector: &str) -> String {
    format!("document.querySelector({selector:?})")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn under_trusted_types_the_editor_shows_its_text_tells_it_from_the_saved_one_and_takes_html_pasted() {
    let (_server, browser, tab) = page().await;
    let html = format!("{} .ProseMirror", by_path("html"));
    let markdown = format!("{} .ProseMirror", by_path("markdown"));

    tab.wait_for(&format!(
        "{}?.textContent === 'item' && {}?.textContent === 'two'",
        one(&format!("{html} li p")),
        one(&format!("{html} code"))
    ))
    .await;
    tab.wait_for(&format!(
        "Array.from(document.querySelectorAll({:?}), (bold) => bold.textContent).join() === 'two,three'",
        format!("{markdown} strong")
    ))
    .await;
    tab.wait_for(&format!(
        "{}.getAttribute('data-modified') === 'true'",
        one(&by_path("html"))
    ))
    .await;

    tab.click(&format!("{html} li p")).await;
    tab.run(&format!(
        "const pasted = new DataTransfer(); \
         pasted.setData('text/html', '<p><em>pasted</em></p>'); \
         pasted.setData('text/plain', 'pasted'); \
         {}.dispatchEvent(new ClipboardEvent('paste', {{ clipboardData: pasted, bubbles: true, cancelable: true }}));",
        one(&html)
    ))
    .await;
    tab.wait_for(&format!("{}?.textContent === 'pasted'", one(&format!("{html} em"))))
        .await;
    browser.close().await;
}
