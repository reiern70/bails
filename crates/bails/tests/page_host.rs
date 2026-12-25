//! The page host (#767): a kept page's events take the tree and data its version rendered with from memory, load and
//! build nothing before their handler, and answer as a stateless page's do.

use std::sync::atomic::{AtomicUsize, Ordering};

use bails::{
    App, Component, ComponentExt, DataPage, Handle, Label, Link, Loaded, Mode, PageContext, PageHost, Result, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();

#[template("templates/counter.html")]
struct CounterView;

#[derive(Serialize, Deserialize)]
struct Count {
    clicks: u32,
}

/// What each test's page loaded and built, a page per test so tests running at once count apart.
static LOADS: [AtomicUsize; 5] = [const { AtomicUsize::new(0) }; 5];
static BUILDS: [AtomicUsize; 5] = [const { AtomicUsize::new(0) }; 5];

struct CountPage<const T: usize>;

impl<const T: usize> DataPage for CountPage<T> {
    type Params = ();
    type State = Count;
    type Data = &'static str;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Count> {
        Ok(Count { clicks: 0 })
    }

    async fn load(_count: &Count, _cx: &PageContext<'_>) -> Result<&'static str> {
        LOADS[T].fetch_add(1, Ordering::SeqCst);
        Ok("times")
    }

    fn build(_page: &Loaded<Count, &'static str>) -> Box<dyn Component<Loaded<Count, &'static str>>> {
        BUILDS[T].fetch_add(1, Ordering::SeqCst);
        Box::new(CounterView {
            count: Label::new(|page: &Loaded<Count, &'static str>| format!("{} {}", page.clicks, page.data()))
                .handle(COUNT),
            increment: Link::new(|page: &mut Loaded<Count, &'static str>, cx| {
                page.clicks += 1;
                cx.add(&COUNT);
            }),
        })
    }
}

async fn started<const T: usize>(host: PageHost, kept_pages: usize) -> Tester {
    let app = App::builder()
        .mount::<CountPage<T>>("/count")
        .mode(Mode::Development)
        .host_of::<CountPage<T>>(host)
        .kept_pages(kept_pages)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<CountPage<T>>(()).await;
    tester
}

/// The loads and builds since the last call.
fn counted<const T: usize>() -> (usize, usize) {
    (LOADS[T].swap(0, Ordering::SeqCst), BUILDS[T].swap(0, Ordering::SeqCst))
}

#[tokio::test]
async fn a_stateless_page_loads_and_builds_for_each_event() {
    let mut tester = started::<0>(PageHost::Stateless, 1000).await;
    counted::<0>();

    tester.click("increment").await;

    tester.assert_updated("count").assert_text("count", "1 times");
    // Before the handler and for the answer.
    assert_eq!(counted::<0>().0, 2);
}

#[tokio::test]
async fn a_kept_page_takes_its_tree_and_data_from_memory_for_each_event() {
    let mut tester = started::<1>(PageHost::Kept, 1000).await;
    counted::<1>();
    let mut stateless = started::<4>(PageHost::Stateless, 1000).await;
    counted::<4>();

    tester.click("increment").await;
    stateless.click("increment").await;
    tester.click("increment").await;
    stateless.click("increment").await;

    tester.assert_updated("count").assert_text("count", "2 times");
    stateless.assert_text("count", "2 times");
    let (loads, builds) = counted::<1>();
    let (stateless_loads, stateless_builds) = counted::<4>();
    // Only for the answers, after the handlers: the events found the versions' trees kept.
    assert_eq!(loads, 2);
    assert_eq!(stateless_loads, 4);
    assert_eq!(builds + 2, stateless_builds);
}

#[tokio::test]
async fn a_kept_page_with_no_room_for_trees_builds_them_as_a_stateless_one() {
    let mut tester = started::<2>(PageHost::Kept, 0).await;
    counted::<2>();

    tester.click("increment").await;

    tester.assert_text("count", "1 times");
    assert_eq!(counted::<2>().0, 2);
}

#[tokio::test]
async fn a_kept_page_shown_again_loads_its_data_anew_and_its_next_event_finds_its_tree() {
    let mut tester = started::<3>(PageHost::Kept, 1000).await;
    tester.click("increment").await;
    counted::<3>();

    tester.reload().await;
    assert_eq!(counted::<3>().0, 1);
    tester.assert_text("count", "1 times");

    tester.click("increment").await;
    tester.assert_text("count", "2 times");
    assert_eq!(counted::<3>().0, 1);
}
