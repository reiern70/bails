//! How often a request builds a page's rows (#842): a list builds each of its rows on each walk of the tree, so a page
//! of many rows pays for each walk. The presence hooks (#766, #782) walk the tree for the components that hear them:
//! made, a page builds its rows once to load what its components load (#769), once for its hooks and once for its
//! render; an event that updates no row builds them once after it, for the hooks, since its version keeps the paths of
//! the components that hear (#842), so nothing is walked before it. A list whose rows
//! are of [deaf](bails::Component::deaf) types is not walked for the hooks: made, it builds its rows twice, and an event
//! that updates no row builds none. Nor is one whose rows are of [loadless](bails::Component::loadless) types walked for
//! what they load (#1655): made, it builds them for its render alone. Nor is one whose rows are of
//! [handleless](bails::Component::handleless) types walked to find the component a handle names (#1747). A walk more fails here, before a release shows it in the benchmarks (#844).

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use bails::hooks::HookContext;
use bails::{
    App, Component, ComponentExt, Constant, Handle, Label, Link, ListView, Mode, Page, PageContext, Result, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/hooks/walks.html")]
struct WalksView;

#[derive(Default, Serialize, Deserialize)]
struct Clicks {
    clicks: u32,
}

/// The label beside the list, which each event updates.
static CLICKS: Handle = Handle::new();

/// The rows of the list.
const ROWS: usize = 50;

/// What the rows of a test's page are.
const DEAF: usize = 0;
const BOXED: usize = 1;
const HEARD: usize = 2;
const LINKS: usize = 3;
const OWN: usize = 4;

/// The rows each test's page built, and the rows initialized, a page per test so tests running at once count apart.
static BUILT: [AtomicUsize; 5] = [const { AtomicUsize::new(0) }; 5];
static INITIALIZED: [AtomicUsize; 5] = [const { AtomicUsize::new(0) }; 5];

/// The rows built and initialized since the last call.
fn counted<const T: usize>() -> (usize, usize) {
    (
        BUILT[T].swap(0, Ordering::SeqCst),
        INITIALIZED[T].swap(0, Ordering::SeqCst),
    )
}

/// The page: a list of [`ROWS`] rows, each with the component `name` builds, which counts the rows it builds as test `T`,
/// and a link that updates a label beside it.
fn walks<const T: usize, N>(name: impl Fn(usize) -> N + Send + Sync + 'static) -> Box<dyn Component<Clicks>>
where
    N: Component<Clicks> + 'static,
{
    let keys: Vec<usize> = (0..ROWS).collect();
    Box::new(WalksView {
        rows: ListView::new(Constant(keys), move |key: usize| {
            BUILT[T].fetch_add(1, Ordering::SeqCst);
            walks_view::Rows { name: name(key) }
        }),
        count: Link::new(|clicks: &mut Clicks, cx| {
            clicks.clicks += 1;
            cx.add(&CLICKS);
        }),
        clicks: Label::new(|clicks: &Clicks| clicks.clicks).handle(CLICKS),
    })
}

/// A page of test `T`: its rows' labels hear nothing and say so by their type, hear nothing in a box, which does not
/// say, or hear their presence.
struct ListPage<const T: usize>;

impl<const T: usize> Page for ListPage<T> {
    type Params = ();
    type State = Clicks;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Clicks> {
        Ok(Clicks::default())
    }

    fn build(_clicks: &Clicks) -> Box<dyn Component<Clicks>> {
        match T {
            DEAF => walks::<T, _>(|key| Label::new(Constant(key)).with_markup_id()),
            BOXED => walks::<T, _>(|key| -> Box<dyn Component<Clicks>> { Box::new(Label::new(Constant(key))) }),
            LINKS => walks::<T, _>(|_| {
                Link::new(|clicks: &mut Clicks, cx| {
                    clicks.clicks += 1;
                    cx.add(&CLICKS);
                })
            }),
            OWN => walks::<T, _>(|_| {
                let own = Handle::new();
                Link::new(move |clicks: &mut Clicks, cx| {
                    clicks.clicks += 1;
                    cx.add(&own);
                })
                .handle(own)
            }),
            _ => walks::<T, _>(|key| {
                Label::new(Constant(key)).on_initialize(|_: &Clicks, _: &mut HookContext<'_>| {
                    INITIALIZED[T].fetch_add(1, Ordering::SeqCst);
                })
            }),
        }
    }
}

async fn list_page<const T: usize>() -> Tester {
    let app = App::builder()
        .mount::<ListPage<T>>("/list")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ListPage<T>>(()).await;
    tester
}

#[tokio::test]
async fn rows_of_deaf_types_are_built_twice_when_made_and_never_for_an_event() {
    let mut tester = list_page::<DEAF>().await;
    assert_eq!(counted::<DEAF>(), (2 * ROWS, 0), "made");

    for _ in 0..2 {
        tester.click("count").await;
        tester.assert_updated("clicks");
        assert_eq!(counted::<DEAF>(), (0, 0), "an event");
    }
}

/// Nor does a box say whether it carries a handle: the rows are built once to find the label's and once for the hooks.
#[tokio::test]
async fn rows_that_do_not_say_they_hear_nothing_are_built_three_times_when_made_and_twice_an_event() {
    let mut tester = list_page::<BOXED>().await;
    assert_eq!(counted::<BOXED>(), (3 * ROWS, 0), "made");

    for _ in 0..2 {
        tester.click("count").await;
        tester.assert_updated("clicks");
        assert_eq!(counted::<BOXED>(), (2 * ROWS, 0), "an event");
    }
}

#[tokio::test]
async fn rows_that_hear_their_presence_are_built_as_often_and_initialized_once() {
    let mut tester = list_page::<HEARD>().await;
    assert_eq!(counted::<HEARD>(), (3 * ROWS, ROWS), "made");

    for _ in 0..2 {
        tester.click("count").await;
        tester.assert_updated("clicks");
        assert_eq!(counted::<HEARD>(), (ROWS, 0), "an event");
    }
}

/// An event reaches its target with `child()` (#851): a click on a row builds that row, not the list's.
#[tokio::test]
async fn a_click_on_a_row_builds_that_row_alone() {
    let mut tester = list_page::<LINKS>().await;
    assert_eq!(
        counted::<LINKS>(),
        (ROWS, 0),
        "made: they hear nothing and load nothing"
    );

    tester.click("rows:7:name").await;
    tester.assert_updated("clicks");
    assert_eq!(counted::<LINKS>(), (2, 0), "an event: to locate the row and dispatch");
}

/// A row that carries the handle its own event names is found without the others (#1747), though they carry one too.
#[tokio::test]
async fn a_row_that_carries_the_handle_is_found_without_the_others() {
    let mut tester = list_page::<OWN>().await;
    counted::<OWN>();

    tester.click("rows:7:name").await;
    tester.assert_updated("rows:7:name");
    assert_eq!(tester.ajax_answer().expect("an Ajax answer").updates.len(), 1);
    let (built, _) = counted::<OWN>();
    assert!(
        built <= 4,
        "to locate the row, dispatch, find the handle and render: {built}"
    );
}

/// What types say they hear nothing (#842): Bails' components without hooks, what a template's structs, containers and
/// lists hold of them, and a `Decorated` without presence hooks around one; not a box, nor what holds one.
#[test]
fn a_type_is_deaf_when_it_and_what_it_holds_hear_nothing() {
    fn deaf<C: Component<Clicks>>(_: &C) -> bool {
        C::deaf()
    }
    let label = || Label::new(Constant(1));
    let hook = |_: &Clicks, _: &mut HookContext<'_>| {};

    assert!(deaf(&label()));
    assert!(deaf(&label().with_markup_id().visible_when(|_: &Clicks| true)));
    assert!(!deaf(&label().on_remove(hook)));
    assert!(!deaf(
        &label()
            .with_markup_id()
            .on_readded(hook)
            .visible_when(|_: &Clicks| true)
    ));
    assert!(!label().on_initialize(hook).is_deaf());

    let boxed = || -> Box<dyn Component<Clicks>> { Box::new(label()) };
    assert!(!deaf(&boxed()));
    assert!(boxed().is_deaf(), "the box asks what it holds");
    let heard: Box<dyn Component<Clicks>> = Box::new(label().on_remove(hook));
    assert!(!heard.is_deaf());

    assert!(deaf(&bails::Container::new(walks_view::Rows { name: label() })));
    assert!(!deaf(&bails::Container::new(walks_view::Rows { name: boxed() })));
    let list = ListView::new(Constant(vec![1, 2]), move |_: usize| walks_view::Rows { name: label() });
    assert!(deaf(&list) && list.is_deaf());
    assert!(list.is_loadless());
    let list = ListView::new(Constant(vec![1, 2]), move |_: usize| walks_view::Rows { name: boxed() });
    assert!(!deaf(&list) && !list.is_deaf());
}

/// What types say they load nothing (#1655): Bails' components, and what holds only them; a `Decorated` knows it of
/// itself alone, and a box does not say, nor a lazy panel, whose content loads in its own request.
#[test]
fn a_component_is_loadless_when_it_and_what_it_holds_declare_no_loaders() {
    #[derive(Clone)]
    struct Nothing;
    impl bails::load::Loader<Clicks> for Nothing {
        type Key = ();
        type Value = ();

        fn key(&self, _clicks: &Clicks) {}

        async fn load(&self, _key: &(), _cx: &PageContext<'_>) -> Result<()> {
            Ok(())
        }
    }
    fn loadless<C: Component<Clicks>>(component: &C) -> (bool, bool) {
        (C::loadless(), component.is_loadless())
    }
    let label = || Label::new(Constant(1));

    assert_eq!(loadless(&label()), (true, true));
    assert_eq!(loadless(&label().with_markup_id()), (false, true));
    assert_eq!(loadless(&label().loads(Nothing)), (false, false));
    let boxed: Box<dyn Component<Clicks>> = Box::new(label());
    assert_eq!(loadless(&boxed), (false, true));
    let boxed: Box<dyn Component<Clicks>> = Box::new(label().loads(Nothing));
    assert_eq!(loadless(&boxed), (false, false));
    assert_eq!(loadless(&bails::LazyPanel::new(label())), (false, false));
    let rows = bails::Container::new(walks_view::Rows { name: label() });
    assert_eq!(loadless(&rows), (true, true));
    let rows = bails::Container::new(walks_view::Rows {
        name: label().loads(Nothing),
    });
    assert_eq!(loadless(&rows), (false, false));
}

/// What types say they carry no handle (#1747): Bails' components, what holds only them, and a `Decorated` without one;
/// not one with a handle, nor what holds it, nor a box, which asks what it holds.
#[test]
fn a_type_is_handleless_when_it_and_what_it_holds_carry_no_handle() {
    fn handleless<C: Component<Clicks>>(component: &C) -> (bool, bool) {
        (C::handleless(), component.is_handleless())
    }
    let label = || Label::new(Constant(1));

    assert_eq!(handleless(&label()), (true, true));
    assert_eq!(handleless(&label().with_markup_id()), (true, true));
    assert_eq!(handleless(&label().handle(CLICKS)), (false, false));
    let hook = |_: &Clicks, _: &mut HookContext<'_>| {};
    assert_eq!(handleless(&label().on_remove(hook)), (true, true));
    assert_eq!(handleless(&label().handle(CLICKS).on_remove(hook)), (false, false));
    assert_eq!(handleless(&bails::LazyPanel::new(label())), (true, true));
    let boxed: Box<dyn Component<Clicks>> = Box::new(label());
    assert_eq!(handleless(&boxed), (false, true));
    let boxed: Box<dyn Component<Clicks>> = Box::new(label().handle(CLICKS));
    assert_eq!(handleless(&boxed), (false, false));
    let list = ListView::new(Constant(vec![1, 2]), move |_: usize| walks_view::Rows { name: label() });
    assert_eq!(handleless(&list), (true, true));
    let list = ListView::new(Constant(vec![1, 2]), move |_: usize| walks_view::Rows {
        name: label().handle(CLICKS),
    });
    assert_eq!(handleless(&list), (false, false));
}
