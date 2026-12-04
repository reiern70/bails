//! The counter, driven with the tester as a browser would drive it.

use bails::Mode;
use bails_test::{StatusCode, Tester};
use counter::{CounterPage, app};

fn tester() -> Tester {
    Tester::new(app(Mode::Development))
}

#[tokio::test]
async fn the_counter_starts_at_zero() {
    let mut tester = tester();

    tester.start::<CounterPage>(()).await;

    tester
        .assert_status(StatusCode::OK)
        .assert_page::<CounterPage>()
        .assert_text("count", "0")
        .assert_attribute("reset", "aria-disabled", "true")
        .assert_no_attribute("reset", "href");
}

#[tokio::test]
async fn each_click_adds_one() {
    let mut tester = tester();
    tester.start::<CounterPage>(()).await;

    for _ in 0..3 {
        tester.click("increment").await;
    }

    tester.assert_page::<CounterPage>().assert_text("count", "3");
}

#[tokio::test]
async fn starting_again_sets_it_back_to_zero() {
    let mut tester = tester();
    tester.start::<CounterPage>(()).await;
    tester.click("increment").await.click("increment").await;
    tester.assert_no_attribute("reset", "aria-disabled");

    tester.click("reset").await;

    tester
        .assert_text("count", "0")
        .assert_attribute("reset", "aria-disabled", "true");
}

#[tokio::test]
async fn a_reload_shows_the_same_number() {
    let mut tester = tester();
    tester.start::<CounterPage>(()).await;
    tester.click("increment").await.click("increment").await;

    tester.reload().await;

    tester.assert_text("count", "2");
}

#[tokio::test]
async fn the_back_button_shows_the_number_before() {
    let mut tester = tester();
    tester.start::<CounterPage>(()).await;
    tester.click("increment").await;
    let one = tester.url().to_owned();
    tester.click("increment").await;

    tester.get(&one).await;

    tester.assert_text("count", "1");
}

#[tokio::test]
async fn a_fresh_visit_starts_a_new_counter() {
    let mut tester = tester();
    tester.start::<CounterPage>(()).await;
    tester.click("increment").await;

    tester.start::<CounterPage>(()).await;

    tester.assert_text("count", "0");
}
