//! Timers (#186): a component's element gets its timer's event and interval while the timer runs and the component is
//! enabled; each tick runs its handler, a self-updating component renders itself again at each, and a tick that comes
//! once the timer stopped changes nothing. A tick that leaves the state as it was saves no version of it (#218).

use std::time::Duration;

use bails::ajax::{TIMER_ATTRIBUTE, Timer};
use bails::{App, Component, ComponentExt, Label, Link, Mode, Page, PageContext, Result, template};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/timed.html")]
struct TimedView;

#[derive(Default, Serialize, Deserialize)]
struct Job {
    progress: u32,
    seen: u32,
}

struct TimedPage;

impl Page for TimedPage {
    type Params = ();
    type State = Job;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Job> {
        Ok(Job::default())
    }

    fn build(_job: &Job) -> Box<dyn Component<Job>> {
        Box::new(TimedView {
            progress: Label::new(|job: &Job| job.progress)
                .on_timer(
                    Timer::every(Duration::from_millis(500)).when(|job: &Job| job.progress < 100),
                    |job: &mut Job, cx| {
                        job.progress += 50;
                        cx.add("progress");
                    },
                )
                .with_markup_id(),
            seen: Label::new(|job: &Job| job.seen).self_updating(Timer::every(Duration::from_secs(2))),
            // Changes what `seen` shows without rendering it again: its next tick does.
            bump: Link::new(|job: &mut Job, cx| {
                job.seen += 1;
                cx.keep_page();
            }),
            // Stops the progress's timer without rendering it again: its element still has it, as a page whose tick
            // went before the answer that stopped it.
            finish: Link::new(|job: &mut Job, cx| {
                job.progress = 100;
                cx.keep_page();
            }),
            off: Label::new(|_: &Job| "off")
                .self_updating(Timer::every(Duration::from_secs(1)))
                .enabled_when(|_: &Job| false),
        })
    }
}

async fn started() -> Tester {
    let mut tester = Tester::new(
        App::builder()
            .mode(Mode::Development)
            .mount::<TimedPage>("/timed")
            .build(),
    );
    tester.start::<TimedPage>(()).await;
    tester
}

#[tokio::test]
async fn an_element_gets_its_timer_while_it_runs() {
    let mut tester = started().await;
    tester
        .assert_attribute("progress", TIMER_ATTRIBUTE, "500")
        .assert_attribute("seen", TIMER_ATTRIBUTE, "2000")
        .assert_no_attribute("off", TIMER_ATTRIBUTE)
        .assert_no_attribute("off", "data-bails-on-timer");
    assert!(
        tester
            .element("progress")
            .and_then(|element| element.attribute("data-bails-on-timer").map(str::to_owned))
            .is_some_and(|url| url.ends_with("e=progress.timer")),
        "{}",
        tester.html()
    );

    tester.fire("progress", "timer").await;
    tester
        .assert_updated("progress")
        .assert_text("progress", "50")
        .assert_attribute("progress", TIMER_ATTRIBUTE, "500");

    // The handler that makes `when` false stops the timer: the element it renders has none.
    tester.fire("progress", "timer").await;
    tester
        .assert_text("progress", "100")
        .assert_no_attribute("progress", TIMER_ATTRIBUTE)
        .assert_no_attribute("progress", "data-bails-on-timer");
}

#[tokio::test]
async fn a_tick_that_comes_once_the_timer_stopped_changes_nothing() {
    let mut tester = started().await;
    tester.click("finish").await;
    tester.assert_attribute("progress", TIMER_ATTRIBUTE, "500");

    tester.fire("progress", "timer").await;

    assert!(tester.ajax_answer().is_some_and(|answer| answer.updates.is_empty()));
    tester.start::<TimedPage>(()).await;
    tester.assert_text("progress", "0");
}

#[tokio::test]
async fn a_self_updating_component_renders_itself_again_at_each_tick() {
    let mut tester = started().await;
    tester.click("bump").await;
    tester.click("bump").await;
    tester.assert_text("seen", "0");

    tester.fire("seen", "timer").await;

    tester.assert_updated("seen").assert_text("seen", "2");
}

#[tokio::test]
async fn a_tick_that_changes_nothing_keeps_the_pages_version() {
    let mut tester = started().await;
    tester.click("bump").await;
    let url = tester.url().to_owned();

    // The label renders itself again, from the state the tick left as it was: no new version (#218).
    tester.fire("seen", "timer").await;
    tester.assert_updated("seen").assert_text("seen", "1");
    assert_eq!(tester.url(), url);
    tester.fire("seen", "timer").await;
    assert_eq!(tester.url(), url);

    // A tick that changes the state makes one.
    tester.fire("progress", "timer").await;
    tester.assert_text("progress", "50");
    assert_ne!(tester.url(), url);
}

#[test]
#[should_panic(expected = "a component has one timer")]
fn a_component_has_one_timer() {
    let _ = Label::new(|_: &Job| 0)
        .self_updating(Timer::every(Duration::from_secs(1)))
        .self_updating(Timer::every(Duration::from_secs(2)));
}

#[test]
#[should_panic(expected = "a timer fires every 100 ms at least, not every 50 ms")]
fn a_timer_fires_every_100_ms_at_least() {
    let _ = Timer::<Job>::every(Duration::from_millis(50));
}
