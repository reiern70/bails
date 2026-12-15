//! How often a request builds a page's rows (#842): a list builds each of its rows on each walk of the tree, so a page
//! of many rows pays for each walk. The presence hooks (#766, #782) walk the whole tree, whether a component hears
//! them or not: made, a page builds its rows once to load what its components load (#769), once for its hooks and once
//! for its render; an event that updates no row builds them once before it and once after it, for the hooks. A walk
//! more fails here, before a release shows it in the benchmarks (#844).

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use bails::hooks::HookContext;
use bails::{App, Component, ComponentExt, Constant, Label, Link, ListView, Mode, Page, PageContext, Result, template};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/hooks/walks.html")]
struct WalksView;

#[derive(Default, Serialize, Deserialize)]
struct Clicks {
    clicks: u32,
}

/// The rows of the list.
const ROWS: usize = 50;

/// The rows each test's page built, and the rows initialized, a page per test so tests running at once count apart.
static BUILT: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static INITIALIZED: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];

/// The rows built and initialized since the last call.
fn counted<const T: usize>() -> (usize, usize) {
    (
        BUILT[T].swap(0, Ordering::SeqCst),
        INITIALIZED[T].swap(0, Ordering::SeqCst),
    )
}

/// A list of [`ROWS`] rows, which counts the rows it builds, and a link that updates a label beside it; with `hooks`,
/// each row and the label hear their presence.
struct ListPage<const T: usize, const HOOKS: bool>;

impl<const T: usize, const HOOKS: bool> Page for ListPage<T, HOOKS> {
    type Params = ();
    type State = Clicks;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Clicks> {
        Ok(Clicks::default())
    }

    fn build(_clicks: &Clicks) -> Box<dyn Component<Clicks>> {
        let keys: Vec<usize> = (0..ROWS).collect();
        let heard = |_: &Clicks, _: &mut HookContext<'_>| {
            INITIALIZED[T].fetch_add(1, Ordering::SeqCst);
        };
        Box::new(WalksView {
            rows: ListView::new(Constant(keys), move |key: usize| {
                BUILT[T].fetch_add(1, Ordering::SeqCst);
                let name = Label::new(Constant(key));
                let name: Box<dyn Component<Clicks>> = if HOOKS {
                    Box::new(name.on_initialize(heard))
                } else {
                    Box::new(name)
                };
                walks_view::Rows { name }
            }),
            count: Link::new(|clicks: &mut Clicks, cx| {
                clicks.clicks += 1;
                cx.add("clicks");
            }),
            clicks: Label::new(|clicks: &Clicks| clicks.clicks).with_markup_id(),
        })
    }
}

async fn list_page<const T: usize, const HOOKS: bool>() -> Tester {
    let app = App::builder()
        .mount::<ListPage<T, HOOKS>>("/list")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ListPage<T, HOOKS>>(()).await;
    tester
}

#[tokio::test]
async fn rows_that_hear_nothing_are_built_three_times_when_made_and_twice_an_event() {
    let mut tester = list_page::<0, false>().await;
    assert_eq!(counted::<0>(), (3 * ROWS, 0), "made");

    for _ in 0..2 {
        tester.click("count").await;
        tester.assert_updated("clicks");
        assert_eq!(counted::<0>(), (2 * ROWS, 0), "an event");
    }
}

#[tokio::test]
async fn rows_that_hear_their_presence_are_built_as_often_and_initialized_once() {
    let mut tester = list_page::<1, true>().await;
    assert_eq!(counted::<1>(), (3 * ROWS, ROWS), "made");

    tester.click("count").await;
    tester.assert_updated("clicks");
    assert_eq!(counted::<1>(), (2 * ROWS, 0), "an event");
}
