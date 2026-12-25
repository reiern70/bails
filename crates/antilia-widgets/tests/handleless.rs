//! Which widgets say that they carry no handle (#1757): one that holds nothing of its caller's always, a wrapper or a
//! container as what it holds, so that a list of them builds no row to find the component a handle names (#1747).

use std::sync::atomic::{AtomicUsize, Ordering};

use antilia_widgets::table::{AntiliaTable, TableData, TableState};
use antilia_widgets::{
    Button, ButtonOptions, Dialog, DialogState, FieldExt, Look, LookExt, ProgressBar, Theme, ThemeExt, WidgetsExt,
};
use bails::{
    App, Component, ComponentExt, Constant, Container, Handle, Keyed, Label, Link, ListView, Mode, Page, PageContext,
    Result, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/handleless.html")]
struct RowsView;

#[derive(Default, Serialize, Deserialize)]
struct Desk {
    clicks: u32,
    dialog: DialogState,
    people: TableState<String>,
    #[serde(skip)]
    rows: TableData<Person>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Person {
    id: u32,
}

impl Keyed for Person {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

const CLICKS: Handle = Handle::new();
const OTHER: Handle = Handle::new();
const ROWS: usize = 50;

/// The rows built, of the page whose bars carry no handle and of the one whose bars carry one.
static BUILT: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];

/// Fifty bars, each with a handle if `HANDLED`, and a link that renders a label beside them again.
struct BarsPage<const HANDLED: bool>;

fn bars<const HANDLED: bool, C: Component<Desk> + 'static>(
    bar: impl Fn() -> C + Send + Sync + 'static,
) -> Box<dyn Component<Desk>> {
    Box::new(RowsView {
        rows: ListView::new(Constant((0..ROWS).collect::<Vec<_>>()), move |_: usize| {
            BUILT[usize::from(HANDLED)].fetch_add(1, Ordering::SeqCst);
            rows_view::Rows { bar: bar() }
        }),
        count: Link::new(|desk: &mut Desk, cx| {
            desk.clicks += 1;
            cx.add(&CLICKS);
        }),
        clicks: Label::new(|desk: &Desk| desk.clicks).handle(CLICKS),
    })
}

impl<const HANDLED: bool> Page for BarsPage<HANDLED> {
    type Params = ();
    type State = Desk;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Desk> {
        Ok(Desk::default())
    }

    fn build(_desk: &Desk) -> Box<dyn Component<Desk>> {
        let bar = || ProgressBar::of(|_: &Desk| Some(40.0));
        if HANDLED {
            bars::<HANDLED, _>(move || bar().handle(OTHER).look(Constant(Look::BOOTSTRAP)))
        } else {
            bars::<HANDLED, _>(move || bar().look(Constant(Look::BOOTSTRAP)))
        }
    }
}

/// The rows an event outside them builds.
async fn built<const HANDLED: bool>() -> usize {
    let app = App::builder()
        .mount::<BarsPage<HANDLED>>("/bars")
        .widgets()
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<BarsPage<HANDLED>>(()).await;
    let built = &BUILT[usize::from(HANDLED)];
    built.store(0, Ordering::SeqCst);
    tester.click("count").await;
    tester.assert_updated("clicks");
    built.load(Ordering::SeqCst)
}

#[tokio::test]
async fn an_event_outside_a_list_of_widgets_builds_no_row_to_find_a_handle() {
    assert_eq!(built::<false>().await, 0);
    assert_eq!(built::<true>().await, ROWS, "rows that may carry it are looked at");
}

/// Whether `C` says by its type, and `component` says, that they carry no handle.
fn handleless<C: Component<Desk>>(component: &C) -> (bool, bool) {
    (C::handleless(), component.is_handleless())
}

fn label() -> Label<Constant<i32>> {
    Label::new(Constant(1))
}

#[test]
fn a_wrapper_carries_a_handle_when_what_it_wraps_does() {
    let handled = || ComponentExt::<Desk>::handle(label(), OTHER);
    let boxed = || -> Box<dyn Component<Desk>> { Box::new(label()) };

    assert_eq!(
        handleless(&LookExt::<Desk>::look(label(), Constant(Look::BOOTSTRAP))),
        (true, true)
    );
    assert_eq!(handleless(&handled().look(Constant(Look::BOOTSTRAP))), (false, false));
    assert_eq!(handleless(&handled().theme(Constant(Theme::default()))), (false, false));
    assert_eq!(
        handleless(&boxed().theme(Constant(Theme::default()))),
        (false, true),
        "a box does not say by its type, and asks what it holds"
    );
    assert_eq!(handleless(&handled().drawn_as_field()), (false, false));
}

#[test]
fn a_container_carries_a_handle_when_a_component_in_it_does() {
    let button = || Button::new(Constant(ButtonOptions::default()));
    let handled = || label().handle(OTHER);

    assert_eq!(handleless(&button()), (true, true));
    assert_eq!(
        handleless(&button().with_children(rows_view::Rows { bar: label() })),
        (true, true)
    );
    assert_eq!(
        handleless(&button().with_children(rows_view::Rows { bar: handled() })),
        (false, false)
    );
    let dialog = || Dialog::new(lens!(Desk => dialog));
    assert!(dialog().with_children(rows_view::Rows { bar: label() }).is_handleless());
    assert!(
        !dialog()
            .with_children(rows_view::Rows { bar: handled() })
            .is_handleless()
    );
    let nested = Container::new(rows_view::Rows {
        bar: button().with_children(rows_view::Rows { bar: handled() }),
    });
    assert_eq!(handleless(&nested), (false, false));
}

#[test]
fn a_table_carries_a_handle_when_a_component_of_its_cells_or_a_toolbar_does() {
    let table = || AntiliaTable::new(lens!(Desk => people), |desk: &Desk| &desk.rows);

    assert!(table().is_handleless());
    assert!(table().search(20).is_handleless());
    assert!(table().component_cells("id", |_: &Person| label()).is_handleless());
    let handled = |_: &Person| label().handle(OTHER);
    assert!(!table().component_cells("id", handled).is_handleless());
    let boxed = |_: &Person| -> Box<dyn Component<Desk>> { Box::new(label()) };
    assert!(
        !table().component_cells("id", boxed).is_handleless(),
        "a box may hold one, and is built only with its row"
    );
    assert!(table().top_toolbar(label()).is_handleless());
    assert!(!table().top_toolbar(label().handle(OTHER)).is_handleless());
}
