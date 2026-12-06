//! The tasks, driven with the tester: two visitors on the same list, each connected for what the server pushes, as
//! their browsers would be (#13). What one does shows on the other's page, with a notification; the page that did it
//! renders nothing twice. The same over WebSockets (#14), where each page sends its events over its socket too. The
//! same in a browser is a test of `crates/bails-browser-tests`.

use bails::Mode;
use bails_test::Tester;
use http::header::ACCEPT_LANGUAGE;
use tasks::{Board, TasksPage, Who, app, texts};

/// Ana and Bea on the same list, with a task of Ana's to start with, each connected: by WebSocket with `websockets`
/// (#14).
async fn visitors(websockets: bool) -> (Tester, Tester) {
    let board = Board::new();
    board.add("Water the plants", "Ana");
    let app = app(Mode::Development, board, websockets);
    let mut ana = Tester::new(app.clone());
    let mut bea = Tester::new(app);
    ana.start::<TasksPage>(Who { name: None }).await;
    bea.start::<TasksPage>(Who {
        name: Some("Bea".into()),
    })
    .await;
    ana.connect().await;
    bea.connect().await;
    (ana, bea)
}

/// The texts of the notifications the answer shows.
fn notified(tester: &Tester) -> Vec<String> {
    tester
        .calls()
        .into_iter()
        .filter(|call| call.name == "antilia.notifications.show")
        .map(|call| call.args[0]["body"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[tokio::test]
async fn a_task_one_visitor_adds_shows_on_the_others_page_with_a_notification() {
    let (mut ana, mut bea) = visitors(false).await;
    ana.assert_text("page:you", "You are Ana.").assert_text(
        "page:transport",
        "Changes come over server-sent events, and the page sends its own by Ajax.",
    );
    bea.assert_text("page:you", "You are Bea.")
        .assert_text("page:tasks:summary", "1 task, 0 done");

    ana.form("page:form").fill("text", "Buy milk").submit_with("add").await;
    ana.assert_updated("page:tasks")
        .assert_text("page:tasks:rows:2:task:text", "Buy milk")
        .assert_text("page:tasks:rows:2:task:by", "by Ana");

    // Bea's page gets the push, and its handler renders her list again, from the board, in her session.
    bea.receive().await;
    bea.assert_updated("page:tasks")
        .assert_text("page:tasks:summary", "2 tasks, 0 done")
        .assert_text("page:tasks:rows:2:task:text", "Buy milk");
    assert_eq!(notified(&bea), ["Ana added «Buy milk»."]);
    bea.assert_no_push();

    // Ana's own page gets it too, and does nothing: its answer brought the list already.
    ana.receive().await;
    assert!(ana.ajax_answer().unwrap().updates.is_empty());
    assert!(notified(&ana).is_empty());
}

#[tokio::test]
async fn a_task_done_or_removed_on_one_page_is_so_on_the_others() {
    let (mut ana, mut bea) = visitors(false).await;

    bea.click("page:tasks:rows:1:task:toggle").await;
    bea.assert_attribute("page:tasks:rows:1:task:toggle", "aria-pressed", "true");
    ana.receive().await;
    ana.assert_attribute("page:tasks:rows:1:task", "class", "task done")
        .assert_attribute("page:tasks:rows:1:task:toggle", "aria-pressed", "true")
        .assert_text("page:tasks:summary", "1 task, 1 done");
    assert_eq!(notified(&ana), ["Bea finished «Water the plants»."]);

    bea.click("page:tasks:rows:1:task:toggle").await;
    ana.receive().await;
    ana.assert_attribute("page:tasks:rows:1:task", "class", "task");
    assert_eq!(notified(&ana), ["Bea reopened «Water the plants»."]);

    bea.click("page:tasks:rows:1:task:remove").await;
    ana.receive().await;
    ana.assert_visible("page:tasks:empty");
    assert!(ana.element("page:tasks:rows:1:task").is_none());
    assert_eq!(notified(&ana), ["Bea removed «Water the plants»."]);
}

#[tokio::test]
async fn a_task_the_form_refuses_reaches_nobody() {
    let (mut ana, mut bea) = visitors(false).await;

    ana.form("page:form").fill("text", "").submit_with("add").await;

    ana.assert_updated("page:form");
    assert!(
        ana.ajax_answer()
            .unwrap()
            .updates
            .iter()
            .all(|update| update.id != "page:tasks")
    );
    bea.assert_no_push();
}

#[tokio::test]
async fn over_websockets_each_page_sends_its_events_and_gets_its_pushes_over_its_socket() {
    let (mut ana, mut bea) = visitors(true).await;
    for visitor in [&mut ana, &mut bea] {
        assert!(visitor.events_by_socket());
        visitor.assert_text(
            "page:transport",
            "Changes come over a WebSocket, over which the page sends its own too.",
        );
    }

    ana.form("page:form").fill("text", "Buy milk").submit_with("add").await;
    ana.assert_updated("page:tasks")
        .assert_text("page:tasks:rows:2:task:text", "Buy milk");

    // Bea's page sends the event of the push over its socket, and its answer brings the list.
    bea.receive().await;
    bea.assert_updated("page:tasks")
        .assert_text("page:tasks:summary", "2 tasks, 0 done");
    assert_eq!(notified(&bea), ["Ana added «Buy milk»."]);

    bea.click("page:tasks:rows:2:task:toggle").await;
    ana.receive().await.receive().await;
    ana.assert_text("page:tasks:summary", "2 tasks, 1 done");
    assert_eq!(notified(&ana), ["Bea finished «Buy milk»."]);
}

#[tokio::test]
async fn each_page_speaks_its_visitors_language_and_says_in_it_what_the_others_did() {
    for (language, [title, you, placeholder, required, added, finished, summary, undo]) in [
        (
            "en",
            [
                "Tasks",
                "You are Ana.",
                "What is there to do?",
                "Please say what there is to do.",
                "Bea added «Buy milk».",
                "Bea finished «Water the plants».",
                "2 tasks, 1 done",
                "Not done",
            ],
        ),
        (
            "es",
            [
                "Tareas",
                "Usted es Ana.",
                "¿Qué hay que hacer?",
                "Escriba qué hay que hacer.",
                "Bea añadió «Buy milk».",
                "Bea terminó «Water the plants».",
                "2 tareas, 1 hecha",
                "Pendiente",
            ],
        ),
        (
            "fr",
            [
                "Tâches",
                "Vous êtes Ana.",
                "Qu’y a-t-il à faire\u{a0}?",
                "Indiquez ce qu’il y a à faire.",
                "Bea a ajouté «\u{a0}Buy milk\u{a0}».",
                "Bea a terminé «\u{a0}Water the plants\u{a0}».",
                "2 tâches, 1 terminée",
                "À faire",
            ],
        ),
        (
            "de",
            [
                "Aufgaben",
                "Sie sind Ana.",
                "Was ist zu tun?",
                "Bitte schreiben Sie, was zu tun ist.",
                "Bea hat „Buy milk“ hinzugefügt.",
                "Bea hat „Water the plants“ erledigt.",
                "2 Aufgaben, 1 erledigt",
                "Offen",
            ],
        ),
    ] {
        // Ana speaks `language`, Bea English: each page says what the other did in its own visitor's language.
        let board = Board::new();
        board.add("Water the plants", "Ana");
        let app = app(Mode::Development, board, false);
        let mut ana = Tester::new(app.clone());
        let mut bea = Tester::new(app);
        ana.set_header(ACCEPT_LANGUAGE, language);
        bea.set_header(ACCEPT_LANGUAGE, "en");
        ana.start::<TasksPage>(Who { name: None }).await;
        bea.start::<TasksPage>(Who {
            name: Some("Bea".into()),
        })
        .await;
        ana.connect().await;
        bea.connect().await;
        ana.assert_contains(&format!("<html lang=\"{language}\">"))
            .assert_contains(&format!("<title>{title}</title>"))
            .assert_text("page:you", you)
            .assert_attribute("page:form:text", "placeholder", placeholder);

        ana.form("page:form").fill("text", "").submit_with("add").await;
        assert!(
            ana.element("page:form:messages")
                .expect("the messages show")
                .text()
                .contains(required),
            "{language}: {}",
            ana.html()
        );

        bea.form("page:form").fill("text", "Buy milk").submit_with("add").await;
        ana.receive().await;
        assert_eq!(notified(&ana), [added], "{language}");

        bea.click("page:tasks:rows:1:task:toggle").await;
        ana.receive().await;
        assert_eq!(notified(&ana), [finished], "{language}");
        ana.assert_text("page:tasks:summary", summary)
            .assert_attribute("page:tasks:rows:1:task:toggle", "title", undo);
        bea.assert_text("page:you", "You are Bea.")
            .assert_text("page:tasks:summary", "2 tasks, 1 done");
    }
}

#[test]
fn every_language_has_every_text() {
    texts().check().unwrap();
}
