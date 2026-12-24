//! The tables of the rich text editor that ask for far more cells than they have, in the browser (#1668).

use antilia_widgets::rich_text::RichTextFormat;
use antilia_widgets::{RichTextEditor, RichTextEditorOptions, RichTextState, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::text::Texts;
use bails::{App, Component, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path};
use serde::{Deserialize, Serialize};

#[template("editor_tables.html")]
struct TablesView;

#[derive(Default, Serialize, Deserialize)]
struct Tables {
    html: String,
    html_state: RichTextState,
    json: String,
    json_state: RichTextState,
}

struct TablesPage;

/// A table of a cell spanning `columns` above one of one cell, then a small one merged as a user would.
fn html(columns: u32) -> String {
    format!(
        "<table><tbody><tr><td colspan=\"{columns}\"><p>huge</p></td></tr><tr><td><p>one</p></td></tr></tbody></table>\
         <table><tbody><tr><td colspan=\"2\"><p>both</p></td></tr>\
         <tr><td><p>left</p></td><td><p>right</p></td></tr></tbody></table>"
    )
}

impl Page for TablesPage {
    type Params = ();
    type State = Tables;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Tables> {
        let cell = |span: &str, text: &str| {
            format!(
                r#"{{"type":"tableCell"{span},"content":[{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}]}}"#
            )
        };
        let rows = [
            cell(r#","attrs":{"colspan":999999,"rowspan":1,"colwidth":null}"#, "huge"),
            cell("", "one"),
        ];
        let rows = rows.map(|cell| format!(r#"{{"type":"tableRow","content":[{cell}]}}"#));
        Ok(Tables {
            // as a text saved before the server refused it
            html: html(999_999),
            json: format!(
                r#"{{"type":"doc","content":[{{"type":"table","content":[{}]}}]}}"#,
                rows.join(",")
            ),
            ..Tables::default()
        })
    }

    fn build(_state: &Tables) -> Box<dyn Component<Tables>> {
        Box::new(TablesView {
            html: RichTextEditor::new(lens!(Tables => html), lens!(Tables => html_state)),
            json: RichTextEditor::new(lens!(Tables => json), lens!(Tables => json_state)).options(
                RichTextEditorOptions {
                    format: RichTextFormat::Json,
                    ..RichTextEditorOptions::default()
                },
            ),
        })
    }
}

/// The cells of the editor numbered `editor`, each as its columns and its text.
async fn cells(tab: &Tab, editor: usize) -> Vec<String> {
    tab.eval(&format!(
        "[...document.querySelectorAll('.ProseMirror')[{editor}].querySelectorAll('td')]\
         .map((cell) => cell.colSpan + ' ' + cell.textContent)"
    ))
    .await
}

/// Writes an X at the end of the first cell of the editor at `path`, as a user who presses there.
async fn type_into_first(tab: &Tab, path: &str) {
    let cell = format!("{} .ProseMirror td", by_path(path));
    tab.click(&format!("{cell} p")).await;
    tab.press("End").await;
    tab.type_text("X").await;
    tab.wait_for(&format!(
        "document.querySelector(String.raw`{cell}`).textContent.endsWith('X')"
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_table_of_a_huge_span_loses_it_and_is_edited_as_any_other() {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<TablesPage>("/tables")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/tables")).await;
    tab.wait_for("document.querySelectorAll('.ProseMirror').length === 2")
        .await;
    let merged = ["2 both", "1 left", "1 right"];
    assert_eq!(cells(&tab, 0).await, [&["1 huge", "1 one"][..], &merged].concat());
    assert_eq!(cells(&tab, 1).await, ["1 huge", "1 one"]);

    for path in ["html", "json"] {
        type_into_first(&tab, path).await;
    }
    assert_eq!(cells(&tab, 0).await, [&["1 hugeX", "1 one"][..], &merged].concat());
    assert_eq!(cells(&tab, 1).await, ["1 hugeX", "1 one"]);

    // a row of many cells above many rows of one, which the page writes into the text area: their content stays
    tab.run(
        "(() => { const area = document.querySelector('textarea'); \
         area.value = `<table><tr>${'<td>a</td>'.repeat(1000)}</tr>${'<tr><td>b</td></tr>'.repeat(1000)}</table>`; \
         area.dispatchEvent(new Event('input', { bubbles: true })); })()",
    )
    .await;
    tab.wait_for("document.querySelector('.ProseMirror').querySelectorAll('p').length === 2000")
        .await;
    assert!(cells(&tab, 0).await.is_empty());

    // a span within the bounds stays, and the row that falls short of it gets its cells once the table is edited
    let area = html(30).replace('"', "\\\"");
    tab.run(&format!(
        "(() => {{ const area = document.querySelector('textarea'); area.value = \"{area}\"; \
         area.dispatchEvent(new Event('input', {{ bubbles: true }})); }})()"
    ))
    .await;
    tab.wait_for("document.querySelector('.ProseMirror').querySelectorAll('tr:nth-child(2) td').length === 32")
        .await;
    assert_eq!(cells(&tab, 0).await[0], "30 huge");
    assert!(browser.take_violations().is_empty());
    browser.close().await;
}
