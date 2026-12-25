//! The chips of Advanced Widgets, drawn by the server with the auto-complete's module (#229), in a browser: every
//! suggestion by ArrowDown in the empty box, in their order those that have what is typed, without case or accents, the
//! matches marked and the labels written as text; what is typed taken by Enter or a comma where other values go, and
//! not where only the suggestions do, nor past the most values; the x and Backspace; a value edited into the page,
//! which the server refuses; a change the server refuses; an update while the list is open; and the page without
//! scripts, where the `<input>` is the field, the values apart by commas.

use antilia_widgets::{Chips, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Label, Link, Mode, Page, PageContext, Result, Texts, lens,
    template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, by_path, eventually};
use http::StatusCode;
use serde::{Deserialize, Serialize};

const FORM_TAGS: Handle = Handle::new();
const SAID: Handle = Handle::new();

#[template("chips_page.html")]
struct ChipsView;

#[derive(Default, Serialize, Deserialize)]
struct Post {
    tags: Vec<String>,
    topics: Vec<String>,
    /// Whether the tags are disabled: the server refuses their change, though the page still sends it.
    locked: bool,
    /// What happened last.
    said: String,
}

struct ChipsPage;

impl Page for ChipsPage {
    type Params = ();
    type State = Post;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Post> {
        Ok(Post::default())
    }

    fn build(_post: &Post) -> Box<dyn Component<Post>> {
        Box::new(ChipsView {
            lock: Link::new(|post: &mut Post, cx| {
                post.locked = true;
                cx.keep_page();
            }),
            again: Link::new(|_: &mut Post, cx| cx.add(&FORM_TAGS)),
            said: Label::new(|post: &Post| post.said.clone()).handle(SAID),
            form: Form::new(chips_view::Form {
                tags: Chips::new(lens!(Post => tags))
                    .suggestions(|_: &Post| {
                        ["Rust", "Ruby", "Python", "Perl", "Ünïcode <b>"]
                            .map(str::to_owned)
                            .to_vec()
                    })
                    .on_update("change", |post: &mut Post, cx| {
                        post.said = format!("tags {}", post.tags.join(" | "));
                        cx.add(&SAID);
                    })
                    .enabled_when(|post: &Post| !post.locked)
                    .handle(FORM_TAGS),
                topics: Chips::new(lens!(Post => topics))
                    .suggestions(|_: &Post| ["news", "sport", "music"].map(str::to_owned).to_vec())
                    .only_suggestions()
                    .max_values(2)
                    .on_update("change", |post: &mut Post, cx| {
                        post.said = format!("topics {}", post.topics.join(" | "));
                        cx.add(&SAID);
                    }),
                send: Button::new(|post: &mut Post, _| {
                    post.said = format!("sent {} / {}", post.tags.join(" | "), post.topics.join(" | "));
                }),
            }),
        })
    }
}

async fn serve() -> Server {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ChipsPage>("/chips")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Server::start(Router::new().bails(app)).await
}

/// Serves the page of the chips, and opens it once its chips started.
async fn page() -> (Server, Browser, Tab) {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/chips")).await;
    started(&tab).await;
    (server, browser, tab)
}

/// Waits until the client and the module started: every chips' `<input>` is hidden from the reader.
async fn started(tab: &Tab) {
    tab.wait_for(
        "window.Bails !== undefined && document.readyState === 'complete' && \
         [...document.querySelectorAll('input.antilia-autocomplete-native')]\
         .every((input) => input.getAttribute('aria-hidden') === 'true')",
    )
    .await;
}

/// The id of the box to type in of the chips at `path`.
fn text(path: &str) -> String {
    format!("bails-{path}-control-text")
}

/// The id of the `<input>` of the chips at `path`.
fn input(path: &str) -> String {
    format!("bails-{path}-control")
}

/// The JavaScript expression of the element of id `id`.
fn element(id: &str) -> String {
    format!("document.getElementById({id:?})")
}

/// The JavaScript expression of the menu of the chips at `path`.
fn menu(path: &str) -> String {
    format!(
        "document.getElementById({}.getAttribute('aria-controls')).closest('.antilia-autocomplete-menu')",
        element(&text(path))
    )
}

/// The JavaScript expression of whether the list of the chips at `path` is open.
fn open(path: &str) -> String {
    format!(
        "({}.getAttribute('aria-expanded') === 'true' && {}.matches(':popover-open'))",
        element(&text(path)),
        menu(path)
    )
}

/// The JavaScript expression of whether the list of the chips at `path` is closed, and its menu hidden.
fn closed(path: &str) -> String {
    format!(
        "(() => {{ const menu = {}; return {}.getAttribute('aria-expanded') === 'false' && menu.hidden && \
         !menu.matches(':popover-open'); }})()",
        menu(path),
        element(&text(path))
    )
}

/// The JavaScript expression of the texts of the options the list of the chips at `path` shows.
fn shown(path: &str) -> String {
    format!(
        "[...{}.querySelectorAll('[role=\"option\"]')].map((option) => option.textContent)",
        menu(path)
    )
}

/// The JavaScript expression of what the status of the chips at `path` says, or null while it is hidden.
fn status(path: &str) -> String {
    format!(
        "(() => {{ const status = {}.querySelector('.antilia-autocomplete-status'); \
         return status.hidden ? null : status.textContent; }})()",
        menu(path)
    )
}

/// The JavaScript expression of the texts of the chips at `path`.
fn chip_texts(path: &str) -> String {
    format!(
        "[...{}.closest('.antilia-autocomplete-field').querySelectorAll('.antilia-chip-text')]\
         .map((text) => text.textContent)",
        element(&text(path))
    )
}

/// Waits until `condition` holds; when it does not in time, the failure says what the chips at `path` showed.
async fn until(tab: &Tab, path: &str, condition: &str) {
    let state = format!(
        "JSON.stringify({{ focused: document.activeElement?.id || document.activeElement?.localName, \
         text: {0}.value, expanded: {0}.getAttribute('aria-expanded'), popover: {1}.matches(':popover-open'), \
         options: {2}, status: {3}, chips: {4}, said: byPath('said')?.textContent }})",
        element(&text(path)),
        menu(path),
        shown(path),
        status(path),
        chip_texts(path)
    );
    let last = std::sync::Mutex::new(String::new());
    eventually(
        condition,
        || async {
            let (holds, seen): (bool, String) = tab.eval(&format!("[!!({condition}), {state}]")).await;
            *last.lock().expect("no test panicked holding it") = seen;
            holds.then_some(())
        },
        || format!("the page showed {}", last.lock().expect("no test panicked holding it")),
    )
    .await;
}

/// Waits until the list of the chips at `path` is open and shows `options`.
async fn showing(tab: &Tab, path: &str, options: &[&str]) {
    let wanted = serde_json::to_string(options).expect("texts are JSON");
    until(
        tab,
        path,
        &format!("{} && JSON.stringify({}) === {wanted:?}", open(path), shown(path)),
    )
    .await;
}

/// Waits until the list of the chips at `path` is closed.
async fn shut(tab: &Tab, path: &str) {
    until(tab, path, &closed(path)).await;
}

/// Waits until the chips at `path` show `texts`.
async fn chipped(tab: &Tab, path: &str, texts: &[&str]) {
    let wanted = serde_json::to_string(texts).expect("texts are JSON");
    until(
        tab,
        path,
        &format!("JSON.stringify({}) === {wanted:?}", chip_texts(path)),
    )
    .await;
}

/// Waits until the label `said` shows `text`.
async fn said(tab: &Tab, text: &str) {
    tab.wait_for(&format!("byPath('said').textContent === {text:?}")).await;
}

/// The JavaScript statement that puts `value` into the box of the chips at `path` at once, as typed.
fn typed(path: &str, value: &str) -> String {
    format!(
        "(() => {{ const box = {}; box.value = {value:?}; box.dispatchEvent(new Event('input', {{ bubbles: true }})); }})()",
        element(&text(path))
    )
}

/// The JavaScript expression of the element that has the focus's id.
const FOCUSED: &str = "document.activeElement?.id ?? ''";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn arrow_down_shows_every_suggestion_and_what_is_typed_filters_them_with_the_matches_marked_as_text() {
    let (server, browser, tab) = page().await;

    // The label gives the box the focus, which opens no list; ArrowDown shows every suggestion, and no value typed.
    tab.click("#tags-label").await;
    tab.wait_for(&format!("{FOCUSED} === {:?}", text("form:tags"))).await;
    shut(&tab, "form:tags").await;
    tab.press("ArrowDown").await;
    showing(&tab, "form:tags", &["Rust", "Ruby", "Python", "Perl", "Ünïcode <b>"]).await;
    assert_eq!(
        tab.eval::<String>(&format!(
            "{}.getAttribute('aria-labelledby')",
            element(&text("form:tags"))
        ))
        .await,
        "tags-label"
    );

    // What is typed first, as a value the chips take; then those that have it, in their order.
    tab.type_text("r").await;
    showing(&tab, "form:tags", &["r", "Rust", "Ruby", "Perl"]).await;
    assert_eq!(
        tab.eval::<Vec<String>>(&format!(
            "[...{}.querySelectorAll('[role=\"option\"]')].map((option) => \
             [...option.querySelectorAll('mark')].map((mark) => mark.textContent).join('+'))",
            menu("form:tags")
        ))
        .await,
        ["r", "R", "R", "r"]
    );

    // Without case or accents, the mark on the label's own characters, which is text: no element of it.
    tab.run(&typed("form:tags", "UNICO")).await;
    showing(&tab, "form:tags", &["UNICO", "Ünïcode <b>"]).await;
    assert_eq!(
        tab.eval::<String>(&format!(
            "{}.querySelectorAll('mark')[1].textContent",
            menu("form:tags")
        ))
        .await,
        "Ünïco"
    );
    assert!(
        tab.eval::<bool>(&format!("{}.querySelector('b') === null", menu("form:tags")))
            .await,
        "the label is text"
    );

    // Nothing that matches: the value typed alone; Escape closes the list.
    tab.run(&typed("form:tags", "zzz")).await;
    showing(&tab, "form:tags", &["zzz"]).await;
    tab.press("Escape").await;
    shut(&tab, "form:tags").await;
    tab.click("#outside").await;
    assert!(server.ajax().is_empty(), "the chips ask the server for nothing");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn enter_and_a_comma_take_what_was_typed_the_list_the_rest_and_the_form_posts_them() {
    let (server, browser, tab) = page().await;

    tab.click(&by_id(&text("form:tags"))).await;
    tab.type_text("Go").await;
    tab.press("Enter").await;
    said(&tab, "tags Go").await;
    chipped(&tab, "form:tags", &["Go"]).await;
    assert_eq!(tab.value(&by_id(&input("form:tags"))).await, r#"["Go"]"#);

    tab.type_text("Zig,").await;
    said(&tab, "tags Go | Zig").await;
    assert_eq!(
        tab.eval::<String>(&format!("{}.value", element(&text("form:tags"))))
            .await,
        "",
        "the comma goes into no value"
    );
    // A comma in the empty box takes nothing.
    tab.press(",").await;
    assert_eq!(
        tab.eval::<String>(&format!("{}.value", element(&text("form:tags"))))
            .await,
        ""
    );

    // The list leaves out those chosen; the arrows move in it, and Enter chooses.
    tab.type_text("ru").await;
    showing(&tab, "form:tags", &["ru", "Rust", "Ruby"]).await;
    tab.press("ArrowDown").await;
    tab.press("Enter").await;
    said(&tab, "tags Go | Zig | Rust").await;
    shut(&tab, "form:tags").await;
    tab.press("ArrowDown").await;
    showing(&tab, "form:tags", &["Ruby", "Python", "Perl", "Ünïcode <b>"]).await;
    tab.press("Escape").await;

    // Only the hidden <input> is sent, as the JSON array of the values.
    let sent: Vec<String> = server
        .ajax()
        .into_iter()
        .filter_map(|exchange| exchange.field("tags").map(str::to_owned))
        .collect();
    assert_eq!(sent, [r#"["Go"]"#, r#"["Go","Zig"]"#, r#"["Go","Zig","Rust"]"#]);
    tab.run(&format!("document.querySelector({:?}).focus()", by_path("form:send")))
        .await;
    tab.press("Enter").await;
    said(&tab, "sent Go | Zig | Rust / ").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn chips_of_only_their_suggestions_take_nothing_typed_and_no_more_than_their_most() {
    let (_server, browser, tab) = page().await;

    tab.click(&by_id(&text("form:topics"))).await;
    shut(&tab, "form:topics").await;
    tab.press("ArrowDown").await;
    showing(&tab, "form:topics", &["news", "sport", "music"]).await;
    tab.type_text("forged").await;
    until(
        &tab,
        "form:topics",
        &format!(
            "{} && {}.length === 0 && {} === 'No matches'",
            open("form:topics"),
            shown("form:topics"),
            status("form:topics")
        ),
    )
    .await;
    tab.press("Enter").await;
    chipped(&tab, "form:topics", &[]).await;

    tab.run(&typed("form:topics", "sp")).await;
    showing(&tab, "form:topics", &["sport"]).await;
    tab.press("Enter").await;
    said(&tab, "topics sport").await;
    tab.type_text("n").await;
    showing(&tab, "form:topics", &["news"]).await;
    tab.press("Enter").await;
    said(&tab, "topics sport | news").await;

    // Two are the most: the list no longer opens, and the third is not taken; Enter sends no form with it.
    tab.type_text("mu").await;
    tab.press("ArrowDown").await;
    tab.press("Enter").await;
    shut(&tab, "form:topics").await;
    chipped(&tab, "form:topics", &["sport", "news"]).await;
    assert_eq!(
        tab.eval::<String>(&format!("{}.value", element(&text("form:topics"))))
            .await,
        "mu"
    );
    assert_eq!(tab.text(&by_path("said")).await, "topics sport | news");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_x_and_backspace_take_values_out() {
    let (_server, browser, tab) = page().await;

    tab.click(&by_id(&text("form:tags"))).await;
    tab.type_text("Go,Zig,Nim,").await;
    said(&tab, "tags Go | Zig | Nim").await;
    tab.press("Backspace").await;
    said(&tab, "tags Go | Zig").await;
    tab.click(&format!(
        "#{} .antilia-chip[data-id=\"Go\"] .antilia-chip-remove",
        "bails-form\\:tags"
    ))
    .await;
    said(&tab, "tags Zig").await;
    tab.wait_for(&format!("{FOCUSED} === {:?}", text("form:tags"))).await;
    chipped(&tab, "form:tags", &["Zig"]).await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_value_edited_into_the_page_is_never_taken_where_only_suggestions_go_nor_more_than_the_most() {
    let (server, browser, tab) = page().await;

    for (at, forged) in [r#"["news","forged"]"#, r#"["news","sport","music"]"#]
        .into_iter()
        .enumerate()
    {
        tab.run("window.marker = 'kept'").await;
        tab.run(&format!(
            "(() => {{ const input = {}; input.value = {forged:?}; \
             input.dispatchEvent(new Event('change', {{ bubbles: true }})); }})()",
            element(&input("form:topics"))
        ))
        .await;
        let exchanges = server.wait_for_answers(at + 1).await;
        assert_eq!(exchanges[at].field("topics"), Some(forged));
        assert!(
            exchanges[at].answered("redirect").is_some(),
            "the field refuses it, and the page shows it as the server renders it: {:?}",
            exchanges[at].answer
        );
        tab.wait_for("window.marker === undefined").await;
        started(&tab).await;
        assert_eq!(tab.text(&by_path("said")).await, "", "the handler never ran");
        assert_eq!(
            tab.eval::<String>(&format!(
                "{}.getAttribute('aria-invalid')",
                element(&input("form:topics"))
            ))
            .await,
            "true"
        );
    }
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_change_the_server_refuses_shows_the_values_it_had() {
    let (server, browser, tab) = page().await;
    tab.click(&by_id(&text("form:tags"))).await;
    tab.type_text("Go").await;
    tab.press("Enter").await;
    said(&tab, "tags Go").await;

    let before = server.ajax().len();
    tab.click(&by_path("lock")).await;
    server.wait_for_answers(before + 1).await;
    tab.click(&by_id(&text("form:tags"))).await;
    tab.type_text("Zig").await;
    tab.press("Enter").await;
    let exchanges = server.wait_for_answers(before + 2).await;
    assert_eq!(exchanges[before + 1].field("tags"), Some(r#"["Go","Zig"]"#));
    assert_eq!(exchanges[before + 1].status, Some(StatusCode::FORBIDDEN));
    chipped(&tab, "form:tags", &["Go"]).await;
    assert_eq!(tab.value(&by_id(&input("form:tags"))).await, r#"["Go"]"#);
    assert_eq!(tab.text(&by_path("said")).await, "tags Go");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_update_while_the_list_is_open_keeps_it_open_with_what_was_typed() {
    let (server, browser, tab) = page().await;

    tab.click(&by_id(&text("form:tags"))).await;
    tab.type_text("r").await;
    showing(&tab, "form:tags", &["r", "Rust", "Ruby", "Perl"]).await;
    tab.press("ArrowDown").await;
    let before = server.ajax().len();

    // The update comes by a link the page clicks, so the press does not close the list.
    tab.run("byPath('again').click()").await;
    server.wait_for_answers(before + 1).await;
    showing(&tab, "form:tags", &["r", "Rust", "Ruby", "Perl"]).await;
    tab.wait_for(&format!("{FOCUSED} === {:?}", text("form:tags"))).await;
    tab.press("Enter").await;
    said(&tab, "tags Rust").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_scripts_the_input_is_the_field_with_the_values_apart_by_commas() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open_without_scripts(&server.url("/chips")).await;

    let shows = |id: String| {
        format!(
            "(() => {{ const box = {}.getBoundingClientRect(); return box.width > 20 && box.height > 10; }})()",
            element(&id)
        )
    };
    assert!(tab.eval::<bool>(&shows(input("form:tags"))).await, "the <input> shows");
    assert!(!tab.eval::<bool>(&shows(text("form:tags"))).await, "the box does not");
    tab.run(&format!(
        "{}.value = 'Go, Rust'; {}.value = 'news';",
        element(&input("form:tags")),
        element(&input("form:topics"))
    ))
    .await;
    tab.run(&format!("document.querySelector({:?}).focus()", by_path("form:send")))
        .await;
    tab.press("Enter").await;
    tab.wait_for(&format!(
        "document.querySelector({:?})?.textContent === 'sent Go | Rust / news'",
        by_path("said")
    ))
    .await;
    assert!(server.ajax().is_empty(), "no Ajax without scripts");
    browser.close().await;
}
