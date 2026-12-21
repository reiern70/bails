//! Morphing (#840), against a page whose every answer the test writes, under a strict Content Security Policy: what an
//! update keeps of the elements that stay, and what it changes, as `docs/updates.md` says.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::State;
use axum::http::header::{CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use bails::App;
use bails::ajax::client_url;
use bails_browser_tests::{Browser, Server, Tab, eventually};
use serde_json::{Value, json};

/// The page's style sheet: a box that scrolls, and an element whose width changes slowly.
const STYLE: &str = "#box { height: 60px; overflow: auto; } #box p { height: 40px; margin: 0; }
#grow { width: 10px; transition: width 10s linear; } #grow.wide { width: 110px; }";

/// The page's own script: it counts the answers applied, and records the elements the client adds and takes out. The
/// veil waits a minute, so the user clicks and types while an answer is on its way.
const SCRIPT: &str = "Bails.configure({ veilDelay: 60000 });
window.applied = 0;
window.added = [];
window.removing = [];
Bails.register('applied', () => { window.applied += 1; });
Bails.onNodeAdded((element) => window.added.push(element.id || element.localName));
Bails.onNodeRemoving((element) => window.removing.push(element.id || element.localName));
window.go = () => Bails.fire(document.getElementById('bails-go'), 'click', {});
";

/// What the server serves: the page's body, and the answers to come, in order.
#[derive(Clone)]
struct Script {
    policy: &'static str,
    body: Arc<Mutex<String>>,
    answers: Arc<Mutex<VecDeque<Value>>>,
}

fn page(body: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Morphing</title>
<meta name="bails-state" content="1.1">
<meta name="bails-token" content="the-token">
<link rel="stylesheet" href="/page.css">
<script src="{client}"></script>
<script src="/page.js"></script>
</head>
<body>
<span id="bails-go" data-bails-on-click="/events/next"></span>
<p id="elsewhere">Elsewhere</p>
{body}
</body>
</html>
"#,
        client = client_url()
    )
}

/// The next answer, with the call that counts it.
async fn next(State(script): State<Script>) -> Response {
    let mut answer = script.answers.lock().unwrap().pop_front().unwrap_or_else(|| json!({}));
    answer["v"] = json!(1);
    answer["append"] = json!([{ "name": "applied" }]);
    ([(CONTENT_TYPE, "application/json")], answer.to_string()).into_response()
}

fn router(script: Script) -> Router {
    // An application without pages: it serves the client.
    let client = App::builder().build();
    Router::new()
        .route(
            "/morphing",
            get(|State(script): State<Script>| async move {
                let body = script.body.lock().unwrap().clone();
                ([(CONTENT_SECURITY_POLICY, script.policy)], Html(page(&body)))
            }),
        )
        .route(
            "/page.js",
            get(|| async { ([(CONTENT_TYPE, "text/javascript")], SCRIPT) }),
        )
        .route("/page.css", get(|| async { ([(CONTENT_TYPE, "text/css")], STYLE) }))
        .route(
            "/frame",
            get(|| async { Html("<!DOCTYPE html><title>Frame</title><p>Frame</p>") }),
        )
        .route("/events/next", post(next))
        .with_state(script)
        .route_service("/_bails/{*rest}", client)
}

/// A page of `body`, in a browser of its own.
struct MorphTest {
    server: Server,
    browser: Browser,
    tab: Tab,
    script: Script,
    answered: usize,
}

impl MorphTest {
    async fn open(body: &str) -> Self {
        Self::open_under("default-src 'self'", body).await
    }

    async fn open_under(policy: &'static str, body: &str) -> Self {
        let script = Script {
            policy,
            body: Arc::new(Mutex::new(body.to_owned())),
            answers: Arc::default(),
        };
        let server = Server::start(router(script.clone())).await;
        let browser = Browser::launch().await;
        let tab = browser.open(&server.url("/morphing")).await;
        tab.wait_for("window.applied === 0").await;
        Self {
            server,
            browser,
            tab,
            script,
            answered: 0,
        }
    }

    /// Queues `answer` for the next event.
    fn queue(&self, answer: Value) {
        self.script.answers.lock().unwrap().push_back(answer);
    }

    /// Sends an event, as a script does, without moving the focus.
    async fn send(&self) {
        assert!(self.tab.eval::<bool>("window.go()").await, "the client takes the event");
    }

    /// Waits until the answers sent so far are applied, their updates, focus and calls.
    async fn applied(&mut self) {
        self.answered += 1;
        self.tab
            .wait_for(&format!("window.applied === {}", self.answered))
            .await;
    }

    /// Answers the next event with `updates`, pairs of a markup id and its element's new HTML, sends it and waits until
    /// it is applied.
    async fn update(&mut self, updates: &[(&str, &str)]) {
        let updates: Vec<Value> = updates
            .iter()
            .map(|(id, html)| json!({ "id": id, "html": html }))
            .collect();
        self.queue(json!({ "updates": updates }));
        self.send().await;
        self.applied().await;
    }

    async fn eval<T: serde::de::DeserializeOwned>(&self, script: &str) -> T {
        self.tab.eval(script).await
    }

    async fn close(self) {
        self.browser.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_field_of_a_row_without_an_id_whose_name_changed_takes_the_updates_value() {
    let mut test =
        MorphTest::open(r#"<ul id="rows"><li><input name="row-a"></li><li><input name="row-b"></li></ul>"#).await;
    test.tab.type_into("input[name=row-b]", "typed for b").await;

    test.update(&[(
        "rows",
        r#"<ul id="rows"><li><input name="row-new"></li><li><input name="row-a" value="a"></li><li><input name="row-b"></li></ul>"#,
    )])
    .await;

    // The second field, matched by its place, became row-a's: what the user typed for b is not sent as a's (#857).
    let fields: Value = test
        .eval("[...document.querySelectorAll('#rows input')].map((input) => [input.name, input.value, input === document.activeElement])")
        .await;
    assert_eq!(
        fields,
        json!([["row-new", "", false], ["row-a", "a", true], ["row-b", "", false]])
    );
    test.close().await;
}

// What morphing does not keep yet: each test shows the gap as it is, and changes with the issue that closes it.

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_moved_iframe_does_not_load_again_and_a_moved_box_keeps_its_scroll() {
    let mut test = MorphTest::open(
        r#"<div id="panel"><p id="title">Title</p><div id="box"><p>1</p><p>2</p><p>3</p><p>4</p><p>5</p></div><iframe id="frame" src="/frame"></iframe></div>"#,
    )
    .await;
    test.tab
        .wait_for("document.getElementById('frame').contentDocument?.readyState === 'complete'")
        .await;
    test.tab
        .run(
            "document.getElementById('box').scrollTop = 80; document.getElementById('frame').contentWindow.kept = true",
        )
        .await;

    test.update(&[(
        "panel",
        r#"<div id="panel"><iframe id="frame" src="/frame"></iframe><div id="box"><p>1</p><p>2</p><p>3</p><p>4</p><p>5</p></div><p id="title">Title</p></div>"#,
    )])
    .await;

    assert_eq!(
        test.eval::<Vec<String>>("[...document.getElementById('panel').children].map((element) => element.id)")
            .await,
        ["frame", "box", "title"]
    );
    // Moved with moveBefore, in the page (#855).
    assert_eq!(test.eval::<u32>("document.getElementById('box').scrollTop").await, 80);
    assert!(
        test.eval::<bool>("document.getElementById('frame').contentWindow.kept === true")
            .await
    );
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_details_the_user_opened_and_a_modal_dialog_a_script_opened_stay_open_through_an_update() {
    let mut test = MorphTest::open(
        r#"<div id="panel"><details id="more"><summary>More</summary><p>Inside</p></details><dialog id="ask"><p>Sure?</p></dialog></div>"#,
    )
    .await;
    test.tab.click("#more summary").await;
    test.tab.run("document.getElementById('ask').showModal()").await;

    // The server writes both closed, as it first did: the page's state stays (#856).
    test.update(&[(
        "panel",
        r#"<div id="panel"><details id="more"><summary>More</summary><p>Inside, again</p></details><dialog id="ask"><p>Sure?</p></dialog></div>"#,
    )])
    .await;
    let state = || {
        "(() => { const ask = document.getElementById('ask');
           return { details: document.getElementById('more').open, dialog: ask.open, modal: ask.matches(':modal'),
                    shown: getComputedStyle(ask).display !== 'none' }; })()"
    };
    assert_eq!(
        test.eval::<Value>(state()).await,
        json!({ "details": true, "dialog": true, "modal": true, "shown": true }),
        "the details and the modal dialog stay open"
    );

    // The server writes both open, then closed: they follow, and the dialog closes as `close()` closes it.
    test.update(&[(
        "panel",
        r#"<div id="panel"><details id="more" open><summary>More</summary><p>Inside</p></details><dialog id="ask" open><p>Sure?</p></dialog></div>"#,
    )])
    .await;
    test.update(&[(
        "panel",
        r#"<div id="panel"><details id="more"><summary>More</summary><p>Inside</p></details><dialog id="ask"><p>Sure?</p></dialog></div>"#,
    )])
    .await;
    assert_eq!(
        test.eval::<Value>(state()).await,
        json!({ "details": false, "dialog": false, "modal": false, "shown": false }),
        "the server's change of markup closes them"
    );
    test.tab
        .run("window.clicks = 0; document.getElementById('elsewhere').addEventListener('click', () => window.clicks += 1)")
        .await;
    test.tab.click("#elsewhere").await;
    assert_eq!(
        test.eval::<u32>("window.clicks").await,
        1,
        "the page behind the closed dialog is not inert"
    );
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn rows_with_ids_keep_their_nodes_as_rows_come_go_and_move() {
    let mut test = MorphTest::open(
        r#"<ul id="rows"><li id="r1">One</li><li id="r2">Two</li><li id="r3">Three</li><li id="r4">Four</li></ul>"#,
    )
    .await;
    test.tab
        .run(
            "window.before = {};
             for (const row of document.querySelectorAll('#rows li')) window.before[row.id] = row;
             window.before.r2.mark = 'kept';
             window.clicks = 0;
             window.before.r3.addEventListener('click', () => window.clicks += 1);",
        )
        .await;

    test.update(&[(
        "rows",
        r#"<ul id="rows"><li id="r5">Five</li><li id="r4">Four</li><li id="r2">Two, again</li><li id="r3">Three</li></ul>"#,
    )])
    .await;

    assert_eq!(
        test.eval::<Vec<String>>("[...document.querySelectorAll('#rows li')].map((row) => row.id)")
            .await,
        ["r5", "r4", "r2", "r3"]
    );
    assert!(
        test.eval::<bool>("['r2', 'r3', 'r4'].every((id) => window.before[id] === document.getElementById(id))")
            .await,
        "the rows that stay are the same nodes"
    );
    assert!(
        !test.eval::<bool>("window.before.r1.isConnected").await,
        "the row gone is out"
    );
    assert_eq!(test.eval::<String>("document.getElementById('r2').mark").await, "kept");
    assert_eq!(test.tab.text("#r2").await, "Two, again");
    test.tab.click("#r3").await;
    assert_eq!(
        test.eval::<u32>("window.clicks").await,
        1,
        "the script's listener still hears"
    );
    assert_eq!(test.eval::<Vec<String>>("window.removing").await, ["r1"]);
    assert_eq!(test.eval::<Vec<String>>("window.added").await, ["r5"]);
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_row_inserted_above_the_one_the_user_types_into_leaves_it_as_it_was() {
    let mut test = MorphTest::open(
        r#"<ul id="rows"><li id="r1">One <input id="q1" name="q1"></li><li id="r2">Two <input id="q2" name="q2"></li></ul>"#,
    )
    .await;
    test.tab.type_into("#q2", "typed").await;
    test.tab.press("ArrowLeft").await;
    test.tab.press("ArrowLeft").await;
    test.tab.run("window.q2 = document.getElementById('q2')").await;

    test.update(&[(
        "rows",
        r#"<ul id="rows"><li id="r0">Zero <input id="q0" name="q0"></li><li id="r1">One, again <input id="q1" name="q1"></li><li id="r2">Two <input id="q2" name="q2"></li></ul>"#,
    )])
    .await;

    assert!(test.eval::<bool>("window.q2 === document.getElementById('q2')").await);
    assert_eq!(test.tab.value("#q2").await, "typed");
    assert_eq!(test.eval::<String>("document.activeElement.id").await, "q2");
    assert_eq!(
        test.eval::<[u32; 2]>("[window.q2.selectionStart, window.q2.selectionEnd]")
            .await,
        [3, 3]
    );
    assert_eq!(test.tab.value("#q0").await, "");
    assert_eq!(test.tab.value("#q1").await, "");
    assert_eq!(test.tab.text("#r1").await.trim(), "One, again");
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_focused_field_whose_row_moves_keeps_its_focus_and_caret() {
    let mut test = MorphTest::open(
        r#"<ul id="rows"><li id="r1"><input id="q1" name="q1"></li><li id="r2"><input id="q2" name="q2"></li></ul>"#,
    )
    .await;
    test.tab.type_into("#q2", "hello").await;
    test.tab.press("ArrowLeft").await;
    test.tab
        .run(
            "window.q2 = document.getElementById('q2');
             window.events = [];
             for (const name of ['blur', 'focus']) window.q2.addEventListener(name, () => window.events.push(name));",
        )
        .await;

    test.update(&[(
        "rows",
        r#"<ul id="rows"><li id="r2"><input id="q2" name="q2"></li><li id="r1"><input id="q1" name="q1"></li></ul>"#,
    )])
    .await;

    assert_eq!(
        test.eval::<Vec<String>>("[...document.querySelectorAll('#rows li')].map((row) => row.id)")
            .await,
        ["r2", "r1"]
    );
    assert!(test.eval::<bool>("window.q2 === document.getElementById('q2')").await);
    assert_eq!(test.tab.value("#q2").await, "hello");
    assert_eq!(test.eval::<String>("document.activeElement.id").await, "q2");
    assert_eq!(
        test.eval::<[u32; 2]>("[window.q2.selectionStart, window.q2.selectionEnd]")
            .await,
        [4, 4]
    );
    // Moved with moveBefore, the field never lost the focus (#855).
    assert!(test.eval::<Vec<String>>("window.events").await.is_empty());
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_text_area_keeps_its_text_and_selection_while_the_server_changes_what_is_around_it() {
    let mut test =
        MorphTest::open(r#"<form id="f"><p id="hint">Write</p><textarea id="t" name="t"></textarea></form>"#).await;
    test.tab.type_into("#t", "hello world").await;
    test.tab
        .run("document.getElementById('t').setSelectionRange(6, 11)")
        .await;

    test.update(&[(
        "f",
        r#"<form id="f"><p id="hint">Write more</p><textarea id="t" name="t">The server's</textarea></form>"#,
    )])
    .await;

    assert_eq!(test.tab.text("#hint").await, "Write more");
    assert_eq!(test.tab.value("#t").await, "hello world");
    assert_eq!(test.eval::<String>("document.activeElement.id").await, "t");
    assert_eq!(
        test.eval::<[u32; 2]>(
            "[document.getElementById('t').selectionStart, document.getElementById('t').selectionEnd]"
        )
        .await,
        [6, 11]
    );
    test.close().await;
}

/// A form of a check box, another the user leaves alone, a select and a text field, all as the server first wrote them.
const CONTROLS: &str = r#"<form id="f"><input type="checkbox" id="c1" name="c1"><input type="checkbox" id="c2" name="c2"><select id="pick" name="pick"><option value="a" selected>A</option><option value="b">B</option><option value="c">C</option></select><input id="note" name="note" value=""></form>"#;

/// The same form as the server writes it again: the check boxes checked, `c` chosen and its own note.
const CONTROLS_AGAIN: &str = r#"<form id="f"><input type="checkbox" id="c1" name="c1" checked><input type="checkbox" id="c2" name="c2" checked><select id="pick" name="pick"><option value="a">A</option><option value="b">B</option><option value="c" selected>C</option></select><input id="note" name="note" value="theirs"></form>"#;

/// Chooses `b` in the select, as the user does: its value changes, and it fires `input` and `change`.
const CHOOSE_B: &str = "const pick = document.getElementById('pick');
pick.value = 'b';
pick.dispatchEvent(new Event('input', { bubbles: true }));
pick.dispatchEvent(new Event('change', { bubbles: true }));";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn controls_the_user_changed_after_the_request_went_keep_what_the_user_chose() {
    let mut test = MorphTest::open(CONTROLS).await;
    test.server.hold();
    test.queue(json!({ "updates": [{ "id": "f", "html": CONTROLS_AGAIN }] }));
    test.send().await;
    test.server.wait_for_ajax(1).await;

    // The answer is on its way: the user unchecks nothing, checks the first box, chooses b and writes a note.
    test.tab.click("#c1").await;
    test.tab.run(CHOOSE_B).await;
    test.tab.type_into("#note", "mine").await;
    test.tab.click("#elsewhere").await;

    test.server.open();
    test.applied().await;

    let state: Value = test
        .eval("({ c1: c1.checked, c2: c2.checked, pick: pick.value, note: note.value })")
        .await;
    assert_eq!(
        state,
        json!({ "c1": true, "c2": true, "pick": "b", "note": "mine" }),
        "what the user changed is kept; the box they left alone is the server's"
    );
    test.close().await;
}

/// A group of radio buttons, `S` checked, as the server writes it each time.
const SIZES: &str = r#"<form id="sizes"><input type="radio" id="s" name="size" value="s" checked><input type="radio" id="m" name="size" value="m"></form>"#;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_radio_button_chosen_while_the_answer_was_on_its_way_stays_chosen() {
    let mut test = MorphTest::open(SIZES).await;
    test.server.hold();
    test.queue(json!({ "updates": [{ "id": "sizes", "html": SIZES }] }));
    test.send().await;
    test.server.wait_for_ajax(1).await;

    test.tab.click("#m").await;

    test.server.open();
    test.applied().await;

    let state: Value = test.eval("({ s: s.checked, m: m.checked })").await;
    assert_eq!(
        state,
        json!({ "s": false, "m": true }),
        "the group keeps the user's choice against an update that checks another button"
    );

    // Chosen before the request went, the choice gives way to the server's.
    test.update(&[("sizes", SIZES)]).await;
    let state: Value = test.eval("({ s: s.checked, m: m.checked })").await;
    assert_eq!(state, json!({ "s": true, "m": false }));
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn controls_the_user_changed_before_the_request_went_take_the_servers_values() {
    let mut test = MorphTest::open(CONTROLS).await;
    test.tab.click("#c1").await;
    test.tab.run(CHOOSE_B).await;
    test.tab.type_into("#note", "mine").await;
    test.tab.click("#elsewhere").await;

    test.update(&[("f", CONTROLS_AGAIN)]).await;

    let state: Value = test
        .eval("({ c1: c1.checked, c2: c2.checked, pick: pick.value, note: note.value })")
        .await;
    assert_eq!(
        state,
        json!({ "c1": true, "c2": true, "pick": "c", "note": "theirs" }),
        "what the user changed before the request went gives way to the server's values, sent or not"
    );

    // The server unchecks them: the boxes follow.
    test.update(&[("f", CONTROLS)]).await;
    let state: Value = test
        .eval("({ c1: c1.checked, c2: c2.checked, pick: pick.value, note: note.value })")
        .await;
    assert_eq!(state, json!({ "c1": false, "c2": false, "pick": "a", "note": "" }));
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_focused_contenteditable_keeps_what_is_typed_and_takes_the_attributes() {
    let mut test = MorphTest::open(
        r#"<div id="panel"><div id="editor" contenteditable="true" class="draft"><p>Start</p></div></div>"#,
    )
    .await;
    test.tab
        .run(
            "const editor = document.getElementById('editor');
             editor.focus();
             getSelection().selectAllChildren(editor);
             getSelection().collapseToEnd();",
        )
        .await;
    test.tab.type_text(" more").await;

    test.update(&[(
        "panel",
        r#"<div id="panel"><div id="editor" contenteditable="true" class="saved"><p>The server's</p></div></div>"#,
    )])
    .await;

    assert_eq!(test.tab.text("#editor").await, "Start more");
    assert_eq!(
        test.eval::<String>("document.getElementById('editor').className").await,
        "saved"
    );
    assert_eq!(test.eval::<String>("document.activeElement.id").await, "editor");

    // Once the user left it, it is the server's again.
    test.tab.click("#elsewhere").await;
    test.update(&[(
        "panel",
        r#"<div id="panel"><div id="editor" contenteditable="true" class="saved"><p>The server's</p></div></div>"#,
    )])
    .await;
    assert_eq!(test.tab.text("#editor").await, "The server's");
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_scroll_position_and_an_iframe_that_stay_in_place_survive() {
    let mut test = MorphTest::open(
        r#"<div id="panel"><p id="title">Title</p><div id="box"><p>1</p><p>2</p><p>3</p><p>4</p><p>5</p></div><iframe id="frame" src="/frame"></iframe></div>"#,
    )
    .await;
    test.tab
        .wait_for("document.getElementById('frame').contentDocument?.readyState === 'complete'")
        .await;
    test.tab
        .run("document.getElementById('box').scrollTop = 80; document.getElementById('frame').contentWindow.mark = 'loaded once';")
        .await;

    test.update(&[(
        "panel",
        r#"<div id="panel"><p id="title">Title, again</p><div id="box"><p>1</p><p>2</p><p>3</p><p>4</p><p>5</p><p>6</p></div><iframe id="frame" src="/frame"></iframe></div>"#,
    )])
    .await;

    assert_eq!(test.tab.text("#title").await, "Title, again");
    assert_eq!(test.eval::<u32>("document.getElementById('box').scrollTop").await, 80);
    assert_eq!(
        test.eval::<String>("document.getElementById('frame').contentWindow.mark")
            .await,
        "loaded once",
        "the frame did not load again"
    );
    let loads = test
        .server
        .exchanges()
        .iter()
        .filter(|exchange| exchange.is_for("/frame"))
        .count();
    assert_eq!(loads, 1);
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_widget_is_left_alone_while_its_version_stays_and_replaced_when_it_changes() {
    let mut test = MorphTest::open(
        r#"<div id="panel"><p id="title">Title</p><div id="widget" data-bails-widget="1"></div></div>"#,
    )
    .await;
    test.tab
        .run(
            "window.widget = document.getElementById('widget');
             window.widget.innerHTML = '<p>Drawn by its script</p>';
             window.widget.classList.add('started');",
        )
        .await;

    test.update(&[(
        "panel",
        r#"<div id="panel"><p id="title">Title, again</p><div id="widget" data-bails-widget="1"></div></div>"#,
    )])
    .await;
    assert_eq!(test.tab.text("#title").await, "Title, again");
    assert!(
        test.eval::<bool>("window.widget === document.getElementById('widget')")
            .await
    );
    assert_eq!(test.tab.text("#widget").await, "Drawn by its script");
    assert_eq!(test.eval::<String>("window.widget.className").await, "started");
    assert_eq!(test.eval::<Vec<String>>("window.removing").await, Vec::<String>::new());

    test.update(&[(
        "panel",
        r#"<div id="panel"><p id="title">Title, again</p><div id="widget" data-bails-widget="2" class="fresh"></div></div>"#,
    )])
    .await;
    assert!(
        !test
            .eval::<bool>("window.widget === document.getElementById('widget')")
            .await
    );
    assert_eq!(test.tab.text("#widget").await, "");
    assert_eq!(
        test.eval::<String>("document.getElementById('widget').className").await,
        "fresh"
    );
    assert_eq!(test.eval::<Vec<String>>("window.removing").await, ["widget"]);
    assert_eq!(test.eval::<Vec<String>>("window.added").await, ["widget"]);
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_element_whose_tag_changes_is_replaced_and_the_scripts_hear_of_it() {
    let mut test = MorphTest::open(r#"<div id="panel"><p id="part">A paragraph</p></div>"#).await;
    test.tab.run("window.part = document.getElementById('part')").await;

    test.update(&[(
        "panel",
        r#"<div id="panel"><section id="part">A section</section></div>"#,
    )])
    .await;

    assert!(!test.eval::<bool>("window.part.isConnected").await);
    assert_eq!(
        test.eval::<String>("document.getElementById('part').localName").await,
        "section"
    );
    assert_eq!(test.tab.text("#part").await, "A section");
    assert_eq!(test.eval::<Vec<String>>("window.removing").await, ["part"]);
    assert_eq!(test.eval::<Vec<String>>("window.added").await, ["part"]);
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_update_runs_no_script_and_its_inline_handlers_are_refused() {
    let mut test = MorphTest::open(r#"<div id="panel"></div>"#).await;

    test.update(&[(
        "panel",
        r#"<div id="panel"><script>window.ran = 'script';</script><img id="broken" src="/nothing.png" alt="" onerror="window.ran = 'onerror'"><button type="button" id="inline" onclick="window.ran = 'onclick'">Inline</button></div>"#,
    )])
    .await;
    test.tab.click("#inline").await;

    let found = Mutex::new(Vec::new());
    eventually(
        "the inline handlers refused",
        || async {
            let mut found = found.lock().unwrap();
            found.extend(test.browser.take_violations());
            (found.len() >= 2).then(|| found.clone())
        },
        || format!("they were {:?}", found.lock().unwrap()),
    )
    .await;
    let found = found.into_inner().unwrap();
    assert!(
        found
            .iter()
            .all(|violation| violation.starts_with("enforce script-src-attr: inline")),
        "{found:?}"
    );
    assert_eq!(test.eval::<Value>("window.ran ?? null").await, Value::Null);
    assert!(
        test.eval::<bool>("document.querySelector('#panel script') !== null")
            .await,
        "the script is there, inert"
    );
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn what_a_script_changed_in_an_element_the_server_writes_is_reset() {
    let mut test = MorphTest::open(r#"<div id="panel"><p id="text" class="server">Text</p></div>"#).await;
    test.tab
        .run(
            "const text = document.getElementById('text');
             text.classList.add('mine');
             text.setAttribute('data-mine', 'yes');
             text.style.color = 'red';
             text.append(document.createElement('span'));",
        )
        .await;

    test.update(&[(
        "panel",
        r#"<div id="panel"><p id="text" class="server">Text, again</p></div>"#,
    )])
    .await;

    let state: Value = test
        .eval(
            "(() => { const text = document.getElementById('text');
               return { class: text.className, mine: text.hasAttribute('data-mine'), style: text.hasAttribute('style'),
                        children: text.children.length, text: text.textContent }; })()",
        )
        .await;
    assert_eq!(
        state,
        json!({ "class": "server", "mine": false, "style": false, "children": 0, "text": "Text, again" })
    );
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_class_an_update_changes_runs_the_elements_css_transition() {
    let mut test = MorphTest::open(r#"<div id="panel"><div id="grow">Grows</div></div>"#).await;

    test.update(&[(
        "panel",
        r#"<div id="panel"><div id="grow" class="wide">Grows</div></div>"#,
    )])
    .await;

    assert_eq!(
        test.eval::<Vec<String>>(
            "document.getElementById('grow').getAnimations().map((animation) => animation.transitionProperty)"
        )
        .await,
        ["width"],
        "the same element goes from its old width to its new one"
    );
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_svg_and_a_table_row_are_morphed_where_they_belong() {
    let mut test = MorphTest::open(
        r#"<div id="panel"><svg id="drawing" viewBox="0 0 10 10"><circle id="dot" cx="5" cy="5" r="2"></circle></svg></div><table><tbody id="body"><tr id="row"><td>1</td></tr></tbody></table>"#,
    )
    .await;
    test.tab
        .run("window.dot = document.getElementById('dot'); window.row = document.getElementById('row');")
        .await;

    test.update(&[
        (
            "panel",
            r#"<div id="panel"><svg id="drawing" viewBox="0 0 10 10"><circle id="dot" cx="5" cy="5" r="4"></circle><rect id="box" width="2" height="2"></rect></svg></div>"#,
        ),
        ("row", r#"<tr id="row"><td>2</td></tr>"#),
    ])
    .await;

    assert!(test.eval::<bool>("window.dot === document.getElementById('dot')").await);
    assert_eq!(test.eval::<String>("window.dot.getAttribute('r')").await, "4");
    assert!(
        test.eval::<bool>("document.getElementById('box') instanceof SVGRectElement")
            .await,
        "the rectangle is the SVG's"
    );
    assert!(test.eval::<bool>("window.row === document.getElementById('row')").await);
    assert_eq!(test.tab.text("#row").await, "2");
    assert_eq!(test.eval::<String>("window.row.parentElement.id").await, "body");
    test.close().await;
}

// Replacing whole (#852): an element that asks for it, or every element of a page that does, is replaced as Wicket
// replaces it.

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_replaced_element_loses_what_the_user_typed_and_what_a_script_changed_and_gets_its_focus_back() {
    let mut test = MorphTest::open(
        r#"<form id="f"><p id="text" class="server">Text</p><input id="message" name="message" value="server"></form>"#,
    )
    .await;
    test.tab
        .run("document.getElementById('text').classList.add('mine'); window.form = document.getElementById('f');")
        .await;
    test.tab.type_into("#message", "typed").await;
    test.tab
        .run(
            "document.getElementById('message').setSelectionRange(2, 4);
             window.added.length = 0;
             window.removing.length = 0;",
        )
        .await;

    test.update(&[(
        "f",
        r#"<form id="f" data-bails-replace="1"><p id="text" class="server">Text</p><input id="message" name="message" value="server"></form>"#,
    )])
    .await;

    assert!(test.eval::<bool>("window.form !== document.getElementById('f')").await);
    assert_eq!(
        test.eval::<String>("document.getElementById('text').className").await,
        "server"
    );
    assert_eq!(test.tab.value("#message").await, "server");
    assert_eq!(test.eval::<String>("document.activeElement.id").await, "message");
    let caret = test
        .eval::<[u32; 2]>("[document.activeElement.selectionStart, document.activeElement.selectionEnd]")
        .await;
    assert_eq!(caret, [2, 4], "the selection where it was");
    assert_eq!(test.eval::<Vec<String>>("window.removing").await, ["f"]);
    assert_eq!(test.eval::<Vec<String>>("window.added").await, ["f"]);
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_page_that_replaces_its_updates_replaces_its_widgets_too_and_runs_no_script() {
    let mut test = MorphTest::open(r#"<div id="panel"><table id="w" data-bails-widget="1"></table></div>"#).await;
    test.tab
        .run(
            "const meta = document.createElement('meta');
             meta.name = 'bails-replace';
             meta.content = '1';
             document.head.append(meta);
             window.widget = document.getElementById('w');
             window.added.length = 0;
             window.removing.length = 0;",
        )
        .await;

    test.update(&[(
        "panel",
        r#"<div id="panel"><table id="w" data-bails-widget="1"></table><script>window.ran = 'script';</script><img id="broken" src="/nothing.png" alt="" onerror="window.ran = 'onerror'"></div>"#,
    )])
    .await;

    assert!(
        test.eval::<bool>("window.widget !== document.getElementById('w')")
            .await
    );
    assert_eq!(test.eval::<Vec<String>>("window.removing").await, ["panel"]);
    assert_eq!(test.eval::<Vec<String>>("window.added").await, ["panel"]);
    let found = Mutex::new(Vec::new());
    eventually(
        "the inline handler refused",
        || async {
            let mut found = found.lock().unwrap();
            found.extend(test.browser.take_violations());
            (!found.is_empty()).then(|| found.clone())
        },
        || format!("they were {:?}", found.lock().unwrap()),
    )
    .await;
    assert!(
        found
            .into_inner()
            .unwrap()
            .iter()
            .all(|violation| violation.starts_with("enforce script-src-attr: inline"))
    );
    assert_eq!(test.eval::<Value>("window.ran ?? null").await, Value::Null);

    // An element that asks to be morphed is, though the page replaces.
    test.tab.run("window.panel = document.getElementById('panel');").await;
    test.update(&[(
        "panel",
        r#"<div id="panel" data-bails-replace="0"><table id="w" data-bails-widget="1"></table></div>"#,
    )])
    .await;
    assert!(
        test.eval::<bool>("window.panel === document.getElementById('panel')")
            .await
    );
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_focused_field_keeps_its_text_but_the_answer_of_its_own_submit_clears_it() {
    let form = r#"<form id="f" data-bails-on-submit="/events/next"><input id="message" name="message" value=""><button>Send</button></form>"#;
    let mut test = MorphTest::open(form).await;
    test.tab.type_into("#message", "hello").await;

    // Another element's answer, which did not send the field, leaves what the user typed.
    test.update(&[("f", form)]).await;
    assert_eq!(test.tab.value("#message").await, "hello");

    // The answer of the form the user sent with Enter clears it, and the field keeps the focus (#859).
    test.queue(json!({ "updates": [{ "id": "f", "html": form }] }));
    test.tab.press("Enter").await;
    test.applied().await;
    assert_eq!(test.tab.value("#message").await, "");
    assert_eq!(test.eval::<String>("document.activeElement.id").await, "message");
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn updates_are_applied_on_a_page_that_requires_trusted_types() {
    // Inline handlers are let through, so that the one an update changes is seen to run.
    let mut test = MorphTest::open_under(
        "default-src 'self'; script-src 'self' 'unsafe-inline'; require-trusted-types-for 'script'; \
         trusted-types bails",
        r#"<div id="panel"><button type="button" id="inline" onclick="window.ran = 'old'">Old</button><iframe id="frame" srcdoc="old"></iframe><template id="inert"><p>old</p></template></div>"#,
    )
    .await;
    test.tab
        .run("window.kept = document.getElementById('inline'); window.held = document.getElementById('inert');")
        .await;

    test.update(&[(
        "panel",
        r#"<div id="panel"><button type="button" id="inline" onclick="window.ran = 'new'">New</button><iframe id="frame" srcdoc="new"></iframe><template id="inert"><p>new</p></template></div>"#,
    )])
    .await;
    test.tab.click("#inline").await;

    assert_eq!(
        test.eval::<Value>(
            "[window.ran, document.getElementById('inline') === window.kept, window.kept.textContent, \
             document.getElementById('frame').srcdoc, document.getElementById('inert') === window.held, \
             window.held.innerHTML]"
        )
        .await,
        json!(["new", true, "New", "new", true, "<p>new</p>"])
    );
    assert!(test.browser.take_violations().is_empty());

    // The page does require them: a string is refused, and so is a second policy of the client's name.
    assert_eq!(
        test.eval::<Value>(
            "[() => { document.getElementById('panel').innerHTML = '<p>x</p>'; }, \
              () => trustedTypes.createPolicy('bails', {})].map((act) => { \
                try { act(); return 'done'; } catch (error) { return error.name; } })"
        )
        .await,
        json!(["TypeError", "TypeError"])
    );
    let found = Mutex::new(Vec::new());
    eventually(
        "the two violations",
        || async {
            let mut found = found.lock().unwrap();
            found.extend(test.browser.take_violations());
            (found.len() >= 2).then_some(())
        },
        || format!("they were {:?}", found.lock().unwrap()),
    )
    .await;
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_row_the_answer_takes_out_hands_its_focus_to_the_next_one_and_the_last_to_the_list() {
    let mut test = MorphTest::open(
        r#"<ul id="rows"><li id="r1"><button id="b1">1</button></li><li id="r2"><button id="b2">2</button></li><li id="r3"><button id="hidden" hidden>3</button><button id="b3">3</button></li></ul>"#,
    )
    .await;
    test.tab.run("document.getElementById('b2').focus()").await;

    test.queue(json!({ "removals": ["r2", "absent"] }));
    test.send().await;
    test.applied().await;
    assert_eq!(test.eval::<String>("document.activeElement.id").await, "b3");
    assert_eq!(test.eval::<Vec<String>>("window.removing").await, ["r2"]);

    test.queue(json!({ "removals": ["r3", "r1"] }));
    test.send().await;
    test.applied().await;
    assert_eq!(test.eval::<String>("document.activeElement.id").await, "rows");
    assert_eq!(
        test.eval::<u32>("document.getElementById('rows').children.length")
            .await,
        0
    );
    test.close().await;
}
