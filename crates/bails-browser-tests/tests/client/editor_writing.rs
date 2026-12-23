//! The writing aids of the rich text editor (#1232): the mistakes told to assistive technology, the texts checked
//! within the limits of the editor, the next issue selected and in sight, a replacement that deletes, the suggesters
//! of one character asked together, and the blank after a completion.

use antilia_widgets::rich_text::{RichTextIssue, RichTextIssueKind, RichTextSuggester, RichTextSuggestion};
use antilia_widgets::{
    RichTextEditor, RichTextEditorOptions, RichTextFeature, RichTextState, WidgetTextsExt, WidgetsExt,
};
use axum::Router;
use bails::text::Texts;
use bails::{App, Component, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_path};
use serde::{Deserialize, Serialize};

/// The most texts and characters the proofreader is asked about here.
const TEXTS: usize = 10;
const CHARACTERS: usize = 120;

#[template("editor_writing.html")]
struct WritingView;

#[derive(Default, Serialize, Deserialize)]
struct Written {
    text: String,
    state: RichTextState,
}

struct WritingPage;

/// Finds `gone`, to delete, and `odd`, of style.
fn proofreader(texts: &[String], _language: Option<&str>) -> Vec<Vec<RichTextIssue>> {
    let find = |text: &str, word: &str, kind| {
        text.find(word)
            .map(|at| RichTextIssue::new(at..at + word.len(), kind).replacements([""]))
    };
    texts
        .iter()
        .map(|text| {
            find(text, " gone", RichTextIssueKind::Grammar)
                .into_iter()
                .chain(find(text, "odd", RichTextIssueKind::Style))
                .collect()
        })
        .collect()
}

fn mentions(name: &'static str, label: &'static str) -> RichTextSuggester {
    RichTextSuggester::mentions(name, '@', move |_: &str, _: usize| {
        vec![RichTextSuggestion::new(name, label)]
    })
}

impl Page for WritingPage {
    type Params = ();
    type State = Written;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Written> {
        let lines: String = (0..60).map(|line| format!("<p>line {line}</p>")).collect();
        let long = "long gone ".repeat(CHARACTERS / 10 + 1);
        Ok(Written {
            text: format!("<p>first</p><p>{long}</p>{lines}<p>one gone odd</p><p>last</p>"),
            ..Written::default()
        })
    }

    fn build(_state: &Written) -> Box<dyn Component<Written>> {
        let mut options = RichTextEditorOptions::default();
        options.features.insert(RichTextFeature::Mention);
        Box::new(WritingView {
            text: RichTextEditor::new(lens!(Written => text), lens!(Written => state))
                .options(options)
                .proofreader(proofreader)
                .most_proofread_texts(TEXTS)
                .most_proofread_characters(CHARACTERS)
                .suggester(mentions("people", "Ann"))
                .suggester(mentions("teams", "Anvil"))
                .suggester(RichTextSuggester::words("terms", ["Bails"])),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_writing_aids_tell_the_mistakes_select_the_next_delete_and_ask_every_suggester() {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<WritingPage>("/writing")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/writing")).await;
    let text = format!("{} .ProseMirror", by_path("text"));
    let one = |selector: &str| format!("document.querySelector({selector:?})");

    // The long block is not asked about, and holds up none of the others.
    tab.wait_for(&format!(
        "[...document.querySelectorAll({:?})].map((issue) => issue.textContent + ':' + \
         issue.getAttribute('aria-invalid')).join() === ' gone:grammar,odd:null'",
        format!("{text} .antilia-rich-text-issue")
    ))
    .await;

    // Ctrl+. selects the next issue and brings it into sight; its empty replacement deletes it.
    tab.click(&format!("{text} p")).await;
    tab.press_ctrl(".").await;
    tab.wait_for(
        "document.activeElement.closest('.antilia-rich-text-issue-popover') !== null && \
         document.activeElement.textContent === 'Delete'",
    )
    .await;
    let issue = one(&format!("{text} .antilia-rich-text-issue-grammar"));
    tab.wait_for(&format!(
        "getSelection().toString() === ' gone' && (() => {{ const box = {issue}.getBoundingClientRect(); \
         return box.top >= 0 && box.bottom <= innerHeight; }})()"
    ))
    .await;
    tab.press("Enter").await;
    let line = one(&format!("{text} p:nth-last-child(2)"));
    tab.wait_for(&format!("{line}.textContent === 'one odd' && {issue} === null"))
        .await;

    // Both suggesters of `@` offer their items.
    tab.click(&format!("{text} p:last-child")).await;
    tab.press("End").await;
    tab.type_text(" @a").await;
    let list = format!("{} .antilia-rich-text-suggestions [role=option]", by_path("text"));
    tab.wait_for(&format!(
        "[...document.querySelectorAll({list:?})].map((item) => item.textContent).join() === '@Ann,@Anvil'"
    ))
    .await;

    // Escape closes the list, which stays closed as the query goes on, until Ctrl+Space opens it again.
    tab.press("Escape").await;
    tab.wait_for(&format!("{} === null", one(&list))).await;
    tab.type_text("n").await;
    let last = one(&format!("{text} p:last-child"));
    tab.wait_for(&format!("{last}.textContent === 'last @an' && {} === null", one(&list)))
        .await;
    tab.press_ctrl(" ").await;
    tab.wait_for(&format!(
        "[...document.querySelectorAll({list:?})].map((item) => item.textContent).join() === '@Ann,@Anvil'"
    ))
    .await;
    tab.press("ArrowDown").await;
    tab.press("Enter").await;
    tab.wait_for(&format!(
        "{last}.querySelector('.antilia-mention[data-mention=teams]')?.textContent === '@Anvil'"
    ))
    .await;

    // A blank follows a completion.
    tab.type_text("Ba").await;
    tab.press_ctrl(" ").await;
    tab.wait_for(&format!("{}?.textContent === 'Bails'", one(&list))).await;
    tab.press("Enter").await;
    tab.type_text("on").await;
    tab.wait_for(&format!("{last}.textContent === 'last @Anvil Bails on'"))
        .await;

    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}
