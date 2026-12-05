//! The guard against double submits: a form's submit is dropped while another of the same form waits or is on its
//! way, and goes again once it is answered.

use bails_browser_tests::by_id;

use crate::board::{BoardTest, moment};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_form_is_not_sent_again_while_it_is_on_its_way() {
    let test = BoardTest::open().await.without_veil().await;
    test.server.hold();

    test.tab.type_into(&by_id("bails-form:name"), "Ana").await;
    test.tab.click(&by_id("bails-form:save")).await;
    test.server.wait_for_ajax(1).await;
    // Again with the button, and with Enter in the field, while the first is on its way; then another event.
    test.tab.click(&by_id("bails-form:save")).await;
    test.tab.click(&by_id("bails-form:name")).await;
    test.tab.press("Enter").await;
    test.tab.click("#bails-increment").await;

    test.server.open();
    test.wait_for_text("bails-count", "1").await;

    let ajax = test.server.wait_for_answers(2).await;
    let events: Vec<_> = ajax.iter().map(|exchange| exchange.event().unwrap()).collect();
    assert_eq!(
        events,
        ["form.submit", "increment.click"],
        "the second and third submits were dropped"
    );
    let submit = &ajax[0];
    assert_eq!(submit.field("name"), Some("Ana"));
    assert_eq!(
        submit.field("save"),
        Some(""),
        "the button that submitted the form: {submit:?}"
    );
    assert_eq!(test.text("bails-saved").await, "Saved 1 times, the last as \"Ana\".");

    // Answered, the form goes again.
    test.tab.click(&by_id("bails-form:save")).await;
    test.wait_for_text("bails-saved", "Saved 2 times, the last as \"Ana\".")
        .await;
    moment().await;
    assert_eq!(test.server.ajax().len(), 3);
    test.close().await;
}
