//! The examples (#12) in a browser: the counter, over plain `POST` and over Ajax, the guestbook, whose entries are
//! removed and paged through by Ajax, whose form is signed by Ajax, and whose languages load the page anew, and the
//! tasks, whose changes the server pushes to the other browsers (#13), over server-sent events or WebSockets (#14).

use axum::{Extension, Router};
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};
use guestbook::Guestbook;

use crate::board::moment;

/// The JavaScript expression of the text of the element with the markup id `id`.
fn text_of(id: &str) -> String {
    format!("document.getElementById('{id}')?.textContent")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_counter_loads_the_page_over_plain_post_and_updates_its_panel_over_ajax() {
    let server = Server::start(Router::new().bails(counter::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;

    // Over plain POST, the client sends the click too, and the answer sends the browser to the page's new version,
    // which it loads whole.
    tab.run("window.marker = 'kept'").await;
    tab.click(&by_id("bails-plain:increment")).await;
    tab.wait_for(&format!(
        "window.marker === undefined && {} === '1'",
        text_of("bails-plain:count")
    ))
    .await;

    // Over Ajax, the clicks wait their turn, and each answer brings the panel alone.
    tab.wait_for("window.Bails !== undefined").await;
    tab.run("window.marker = 'kept'; Bails.configure({ veilDelay: 60000 })")
        .await;
    server.hold();
    for _ in 0..3 {
        tab.click(&by_id("bails-ajax:increment")).await;
    }
    server.open();
    tab.wait_for(&format!("{} === '3'", text_of("bails-ajax:count"))).await;
    assert_eq!(tab.eval::<String>("window.marker").await, "kept");
    assert_eq!(tab.eval::<String>(&text_of("bails-plain:count")).await, "1");
    assert!(!tab.has("[id='bails-ajax:reset'][aria-disabled]").await);
    let ajax = server.wait_for_answers(4).await;
    assert!(
        ajax[0].answered("redirect").is_some_and(|url| url.starts_with("/?s=")),
        "{:?}",
        ajax[0]
    );
    for update in &ajax[1..] {
        let ids = &update.answer.as_ref().unwrap()["updates"];
        assert_eq!(ids.as_array().unwrap().len(), 1, "{update:?}");
        assert_eq!(ids[0]["id"], "bails-ajax");
    }

    // The address names the version: reloading shows the same numbers.
    tab.run("location.reload()").await;
    tab.wait_for(&format!(
        "window.marker === undefined && document.readyState === 'complete' && {} === '3' && {} === '1'",
        text_of("bails-ajax:count"),
        text_of("bails-plain:count")
    ))
    .await;

    tab.wait_for("window.Bails !== undefined").await;
    tab.click(&by_id("bails-ajax:reset")).await;
    tab.wait_for(&format!(
        "{} === '0' && document.getElementById('bails-ajax:reset').getAttribute('aria-disabled') === 'true'",
        text_of("bails-ajax:count")
    ))
    .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_guestbook_removes_and_pages_through_its_entries_by_ajax() {
    let (book, server, browser, tab) = guestbook(7).await;
    let names = "[...document.querySelectorAll('[id^=\"bails-book:entries:\"][id$=\":name\"]')].map((name) => name.textContent)";
    assert_eq!(tab.eval::<String>(&text_of("bails-book:count")).await, "7 entries");
    assert_eq!(
        tab.eval::<Vec<String>>(names).await,
        ["Visitor 7", "Visitor 6", "Visitor 5", "Visitor 4", "Visitor 3"]
    );
    tab.run("window.marker = 'kept'").await;

    tab.click(&by_id("bails-book:pager:older")).await;
    tab.wait_for(&format!("{} === 'Page 2 of 2'", text_of("bails-book:pager:position")))
        .await;
    assert_eq!(tab.eval::<Vec<String>>(names).await, ["Visitor 2", "Visitor 1"]);

    tab.click("[id^='bails-book:entries:'][id$=':remove']").await;
    tab.wait_for(&format!("{} === '6 entries'", text_of("bails-book:count")))
        .await;
    assert_eq!(tab.eval::<Vec<String>>(names).await, ["Visitor 1"]);
    assert_eq!(book.page(0, 10).total, 6);

    tab.click(&by_id("bails-book:pager:newer")).await;
    tab.wait_for(&format!("{} === 'Page 1 of 2'", text_of("bails-book:pager:position")))
        .await;
    assert_eq!(
        tab.eval::<Vec<String>>(names).await,
        ["Visitor 7", "Visitor 6", "Visitor 5", "Visitor 4", "Visitor 3"]
    );
    assert_eq!(
        tab.eval::<String>("window.marker").await,
        "kept",
        "the page was not loaded again"
    );
    assert!(server.ajax().iter().all(|exchange| exchange.answer.is_some()));
    browser.close().await;
}

/// The guestbook served with `entries` entries, opened in a new browser.
async fn guestbook(entries: usize) -> (Guestbook, Server, Browser, Tab) {
    let book = Guestbook::new();
    for number in 1..=entries {
        book.add(format!("Visitor {number}"), format!("Message {number}"));
    }
    let router = Router::new()
        .bails(guestbook::app(Mode::Development))
        .layer(Extension(book.clone()));
    let server = Server::start(router).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined").await;
    (book, server, browser, tab)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_guestbook_is_signed_by_ajax_once_however_often_its_button_is_clicked() {
    let (book, server, browser, tab) = guestbook(2).await;
    tab.run("window.marker = 'kept'; Bails.configure({ veilDelay: 60000 })")
        .await;
    tab.type_into("input[name=name]", "Zoe").await;
    tab.type_into("textarea[name=message]", "Hello").await;
    server.hold();

    tab.click("button[name=sign]").await;
    server.wait_for_ajax(1).await;
    tab.click("button[name=sign]").await;
    server.open();

    tab.wait_for(&format!("{} === '3 entries'", text_of("bails-book:count")))
        .await;
    assert_eq!(
        tab.eval::<String>("document.getElementById('bails-feedback').textContent.trim()")
            .await,
        "Thank you for writing, Zoe!"
    );
    assert_eq!(tab.text("[id^='bails-book:entries:'][id$=':name']").await, "Zoe");
    assert_eq!(
        tab.value("input[name=name]").await,
        "Zoe",
        "the name stays for the next entry"
    );
    assert_eq!(tab.value("textarea[name=message]").await, "", "the message is gone");
    assert_eq!(
        tab.eval::<String>("window.marker").await,
        "kept",
        "the page was not loaded again"
    );
    moment().await;
    assert_eq!(server.ajax().len(), 1, "the second click was dropped");
    assert_eq!(book.page(0, 10).total, 3);
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_guestbook_loads_the_page_whole_for_a_form_it_refuses_and_for_another_language() {
    let (book, server, browser, tab) = guestbook(2).await;
    tab.run("window.marker = 'kept'").await;

    tab.type_into("input[name=name]", "Zoe").await;
    tab.click("button[name=sign]").await;

    tab.wait_for(
        "window.marker === undefined && \
         document.getElementById('bails-feedback')?.textContent.includes('Please write a message.')",
    )
    .await;
    assert!(
        server.ajax()[0].answered("redirect").is_some(),
        "{:?}",
        server.ajax()[0]
    );
    assert_eq!(
        tab.value("input[name=name]").await,
        "Zoe",
        "the field shows what was sent"
    );
    assert_eq!(
        tab.eval::<Option<String>>("document.querySelector('textarea[name=message]').getAttribute('aria-invalid')")
            .await
            .as_deref(),
        Some("true")
    );
    assert_eq!(book.page(0, 10).total, 2);

    tab.wait_for("window.Bails !== undefined").await;
    tab.run("window.marker = 'kept'").await;
    tab.click("a[lang=es]").await;
    tab.wait_for("window.marker === undefined && document.title === 'Libro de visitas'")
        .await;
    assert_eq!(tab.eval::<String>(&text_of("bails-book:count")).await, "2 entradas");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_tasks_one_browser_changes_show_in_another_at_once_with_a_notification() {
    let board = tasks::Board::new();
    board.add("Water the plants", "Ana");
    let server = Server::start(Router::new().bails(tasks::app(Mode::Development, board, false))).await;
    // Two browsers, so two sessions, as two people.
    let (one, two) = (Browser::launch().await, Browser::launch().await);
    let ana = one.open(&server.url("/?name=Ana")).await;
    let bea = two.open(&server.url("/?name=Bea")).await;
    for tab in [&ana, &bea] {
        tab.wait_for("window.Bails !== undefined").await;
    }
    server.wait_for_connections(2).await;

    ana.type_into("#task-text", "Buy milk").await;
    ana.click("button").await;

    bea.wait_for("[...document.querySelectorAll('.task .text')].some((text) => text.textContent === 'Buy milk')")
        .await;
    bea.wait_for("document.body.textContent.includes('Ana added «Buy milk».')")
        .await;

    bea.click(".task .toggle").await;
    ana.wait_for("document.querySelectorAll('.task.done').length === 1")
        .await;
    ana.wait_for("document.body.textContent.includes('Bea finished «Water the plants».')")
        .await;
    one.close().await;
    two.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_tasks_over_websockets_send_and_get_everything_over_one_socket_each() {
    let board = tasks::Board::new();
    board.add("Water the plants", "Ana");
    let server = Server::start(Router::new().bails(tasks::app(Mode::Development, board, true))).await;
    let (one, two) = (Browser::launch().await, Browser::launch().await);
    let ana = one.open(&server.url("/?name=Ana")).await;
    let bea = two.open(&server.url("/?name=Bea")).await;
    for tab in [&ana, &bea] {
        tab.wait_for("window.Bails !== undefined").await;
        assert!(tab.text(".transport").await.contains("WebSocket"));
    }
    server.wait_for_sockets(2).await;

    ana.type_into("#task-text", "Buy milk").await;
    ana.click("button").await;
    bea.wait_for("[...document.querySelectorAll('.task .text')].some((text) => text.textContent === 'Buy milk')")
        .await;
    bea.wait_for("document.body.textContent.includes('Ana added «Buy milk».')")
        .await;

    bea.click(".task .toggle").await;
    ana.wait_for("document.querySelectorAll('.task.done').length === 1")
        .await;
    ana.wait_for("document.body.textContent.includes('Bea finished «Water the plants».')")
        .await;
    assert!(
        server.ajax().is_empty() && server.connections().is_empty(),
        "no Ajax and no server-sent events: {:#?}",
        server.exchanges()
    );
    one.close().await;
    two.close().await;
}
