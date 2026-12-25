//! The tasks, driven with the tester: two visitors on the same list, each connected for what the server pushes, as
//! their browsers would be (#13). What one does shows on the other's page, with a notification; the page that did it
//! renders nothing twice. The same over WebSockets (#14), where each page sends its events over its socket too. The
//! same in a browser is a test of `crates/bails-browser-tests`. Boards apart, as the examples' site gives each visitor
//! (#200), never reach each other's pages.

use bails::Mode;
use bails::push::{DATA_FIELD, PUSH_EVENT, TOPIC_FIELD};
use bails_test::Tester;
use http::StatusCode;
use http::header::ACCEPT_LANGUAGE;
use tasks::{Board, FIRST_TASKS, TASK_LENGTH, TasksPage, Who, app, texts};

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

/// The notifications the server writes in the stack of the render (#278): those of the Ajax answer's update of the
/// notifications, or of the page.
fn notified(tester: &Tester) -> Vec<String> {
    // The stack of the render, in the Ajax answer's update of it, or in the page.
    let incoming = "bails:path=\"page:notifications:dismiss:incoming\"";
    let html = match tester
        .ajax_answer()
        .filter(|answer| answer.redirect.is_none() && !answer.reload)
    {
        Some(answer) => answer
            .updates
            .iter()
            .find_map(|update| update.html.split_once(incoming).map(|(_, rest)| rest.to_owned()))
            .unwrap_or_default(),
        None => tester
            .element("page:notifications:dismiss:incoming")
            .map(|element| element.html().to_owned())
            .unwrap_or_default(),
    };
    let html = html.split("<template").next().unwrap_or_default();
    let between = |text: &str, start: &str, end: &str| {
        text.split_once(start)
            .and_then(|(_, rest)| rest.split_once(end))
            .map_or(String::new(), |(inside, _)| inside.to_owned())
    };
    html.split("<div class=\"antilia-notification ")
        .skip(1)
        .map(|notification| {
            let kind = between(notification, "data-type=\"", "\"");
            let body = between(notification, "class=\"antilia-notification-body\">", "</div>");
            {
                let _ = kind;
                body
            }
        })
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
        ana.assert_contains(&format!("<html lang=\"{language}\" "))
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

/// A visitor's page on `board`, of the application `app`, whose own board none of its requests use: each brings its
/// visitor's, as the examples' site puts it into them (#200).
async fn on(app: &bails::App, board: &Board, name: &str) -> Tester {
    let mut tester = Tester::new(app.clone()).with_extension(board.clone());
    tester
        .start::<TasksPage>(Who {
            name: Some(name.into()),
        })
        .await;
    tester.connect().await;
    tester
}

#[tokio::test]
async fn a_board_apart_pushes_to_its_own_pages_alone() {
    let app = app(Mode::Development, Board::new(), false);
    let (one, other) = (Board::apart("1f2e"), Board::apart("9a8b"));
    assert_eq!(one.topic().as_str(), "tasks.1f2e");
    other.add("Feed the cat", "Cy");
    let mut ana = on(&app, &one, "Ana").await;
    let mut bea = on(&app, &one, "Bea").await;
    let mut cy = on(&app, &other, "Cy").await;
    cy.assert_text("page:tasks:summary", "1 task, 0 done");

    ana.form("page:form").fill("text", "Buy milk").submit_with("add").await;
    // Bea, on the same board, gets the push; Cy, on another, gets nothing, and his list stays his.
    bea.receive().await;
    bea.assert_text("page:tasks:rows:1:task:text", "Buy milk");
    assert_eq!(notified(&bea), ["Ana added «Buy milk»."]);
    ana.receive().await;
    cy.assert_no_push();
    cy.reload().await;
    cy.assert_text("page:tasks:summary", "1 task, 0 done")
        .assert_text("page:tasks:rows:1:task:text", "Feed the cat");
    assert!(!cy.html().contains("Buy milk"));
    assert_eq!(app_board_tasks(&one), ["Buy milk"]);
    assert_eq!(app_board_tasks(&other), ["Feed the cat"]);

    // Cy's page subscribes to his board's topic alone: an event of the other's topic, as a forged push, finds no
    // subscription, and his page shows nothing of it.
    cy.fire_with(
        "page:tasks",
        PUSH_EVENT,
        &[
            (TOPIC_FIELD, one.topic().as_str()),
            (DATA_FIELD, r#"{"by":"Ana","did":"added","text":"Buy milk"}"#),
        ],
    )
    .await;
    cy.assert_status(StatusCode::NOT_FOUND);
    assert!(!cy.html().contains("Buy milk"));
}

/// What the tasks of `board` say to do.
fn app_board_tasks(board: &Board) -> Vec<String> {
    board.tasks().into_iter().map(|task| task.text).collect()
}

#[tokio::test]
async fn a_board_keeps_its_limit_and_a_task_its_length() {
    let board = Board::new().with_limit(2);
    for (text, by) in FIRST_TASKS {
        board.add(text, by);
    }
    board.add("Call the plumber", "Ana");
    assert_eq!(app_board_tasks(&board), ["Book the train", "Call the plumber"]);

    let mut ana = Tester::new(app(Mode::Development, board.clone(), false));
    ana.start::<TasksPage>(Who { name: None }).await;
    ana.form("page:form")
        .fill("text", &"x".repeat(TASK_LENGTH + 1))
        .submit_with("add")
        .await;
    assert!(
        ana.element("page:form:messages")
            .expect("the messages show")
            .text()
            .contains(&format!("A task can be at most {TASK_LENGTH} characters long.")),
        "{}",
        ana.html()
    );
    ana.form("page:form")
        .fill("text", &"x".repeat(TASK_LENGTH))
        .submit_with("add")
        .await;
    assert_eq!(app_board_tasks(&board), ["Call the plumber", &"x".repeat(TASK_LENGTH)]);
}

#[test]
#[should_panic(expected = "no topic's name")]
fn a_board_apart_needs_an_id_of_a_topics_characters() {
    let _ = Board::apart("a b");
}

#[test]
fn every_language_has_every_text() {
    texts().check().unwrap();
}
