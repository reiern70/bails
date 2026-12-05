//! The tasks, driven with the tester: two visitors on the same list, each connected for what the server pushes, as
//! their browsers would be (#13). What one does shows on the other's page, with a notification; the page that did it
//! renders nothing twice. The same in a browser is a test of `crates/bails-browser-tests`.

use bails::Mode;
use bails_test::Tester;
use tasks::{Board, TasksPage, Who, app};

/// Ana and Bea on the same list, with a task of Ana's to start with, each connected.
async fn visitors() -> (Tester, Tester) {
    let board = Board::new();
    board.add("Water the plants", "Ana");
    let app = app(Mode::Development, board);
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
    let (mut ana, mut bea) = visitors().await;
    ana.assert_text("page:name", "Ana");
    bea.assert_text("page:name", "Bea")
        .assert_text("page:tasks:summary", "1 task, 0 done");

    ana.form("page:form").fill("text", "Buy milk").submit_with("add").await;
    ana.assert_updated("page:tasks")
        .assert_text("page:tasks:rows:2:task:text", "Buy milk")
        .assert_text("page:tasks:rows:2:task:by", "Ana");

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
    let (mut ana, mut bea) = visitors().await;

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
    let (mut ana, mut bea) = visitors().await;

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
