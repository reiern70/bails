//! Handles (#1373): a handler adds and focuses components by the handle they carry, not by their paths; of several
//! that carry one, those nearest to the component whose event runs.

use bails::{
    App, Component, ComponentExt, EditableLabel, Handle, Label, LazyPanel, Link, ListView, Markup, Mode, Page,
    PageContext, RenderContext, Result, TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const NAMES: Handle = Handle::new();

#[template("templates/handled.html")]
struct HandledView;

#[template("templates/handled_panel.html")]
struct CounterPanel;

#[template("templates/naming.html")]
struct NamingView;

#[derive(Default, Serialize, Deserialize)]
struct Counts {
    total: u32,
}

/// A panel used twice: its handle is made at one place, so each link reaches the count beside it.
fn counter(count: Handle) -> impl Component<Counts> {
    CounterPanel {
        count: Label::new(|counts: &Counts| counts.total.to_string()).handle(count),
        more: Link::new(move |counts: &mut Counts, cx| {
            counts.total += 1;
            cx.add(&count);
        }),
    }
}

struct HandledPage;

impl Page for HandledPage {
    type Params = ();
    type State = Counts;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counts> {
        Ok(Counts::default())
    }

    fn build(_counts: &Counts) -> Box<dyn Component<Counts>> {
        let total = Handle::new();
        let panel = Handle::new();
        let nowhere = Handle::new();
        Box::new(HandledView {
            total: Label::new(|counts: &Counts| counts.total.to_string()).handle(total),
            more: Link::new(move |counts: &mut Counts, cx| {
                counts.total += 1;
                cx.add(&total);
            }),
            left: counter(panel),
            right: counter(panel),
            rows: ListView::new(
                |_: &Counts| vec![1_u64, 2],
                |_key: u64| {
                    let clicks = Handle::new();
                    handled_view::Rows {
                        clicks: Label::new(|counts: &Counts| counts.total.to_string()).handle(clicks),
                        click: Link::new(move |counts: &mut Counts, cx| {
                            counts.total += 1;
                            cx.add(&clicks);
                        }),
                    }
                },
            ),
            focus_left: Link::new(move |_: &mut Counts, cx| cx.focus_path("left:count")),
            focus_both: Link::new(move |_: &mut Counts, cx| cx.focus(&panel)),
            own: Link::new(|_: &mut Counts, cx| cx.add_self()).with_markup_id(),
            lost: Link::new(move |_: &mut Counts, cx| cx.add(&nowhere)),
        })
    }
}

async fn page() -> Tester {
    let app = App::builder().mount::<HandledPage>("/").mode(Mode::Development).build();
    let mut tester = Tester::new(app);
    tester.get("/").await;
    tester
}

/// The ids of the elements the answer to a click on `link` updates.
async fn updated(link: &str) -> Vec<String> {
    let mut tester = page().await;
    tester.click(link).await;
    tester
        .ajax_answer()
        .expect("an Ajax answer")
        .updates
        .iter()
        .map(|update| update.id.clone())
        .collect()
}

#[tokio::test]
async fn a_handle_names_the_component_that_carries_it() {
    assert_eq!(updated("more").await, ["bails-total"]);
}

#[tokio::test]
async fn of_a_panel_used_twice_the_nearest_is_updated() {
    assert_eq!(updated("left:more").await, ["bails-left:count"]);
    assert_eq!(updated("right:more").await, ["bails-right:count"]);
}

#[tokio::test]
async fn a_row_reaches_its_own_row() {
    assert_eq!(updated("rows:2:click").await, ["bails-rows:2:clicks"]);
}

#[tokio::test]
async fn a_component_adds_itself_without_its_path() {
    assert_eq!(updated("own").await, ["bails-own"]);
}

#[tokio::test]
async fn a_handle_nothing_carries_and_a_focus_of_two_are_errors() {
    for link in ["lost", "focus_both"] {
        let mut tester = page().await;
        tester.click(link).await;
        assert_eq!(tester.status(), 500, "{link}");
    }
}

/// Writes the paths its handles have while it renders.
struct Names(Vec<Handle>);

impl Component<Counts> for Names {
    fn render(&self, markup: &Markup, _: &Counts, cx: &mut RenderContext<'_>) -> Result<()> {
        let paths: Vec<String> = self
            .0
            .iter()
            .map(|handle| match cx.path_of(handle) {
                Ok(path) => path.to_string(),
                Err(error) => error.to_string(),
            })
            .collect();
        cx.open_tag(markup);
        cx.out().text(&paths.join("|"));
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }
}

struct NamingPage;

impl Page for NamingPage {
    type Params = ();
    type State = Counts;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counts> {
        Ok(Counts::default())
    }

    fn build(_counts: &Counts) -> Box<dyn Component<Counts>> {
        let top = Handle::new();
        let twice = Handle::new();
        let in_row = Handle::new();
        Box::new(NamingView {
            top: Link::new(|_: &mut Counts, cx| cx.add(&NAMES)).handle(top),
            first: Label::new(|_: &Counts| "").handle(twice),
            second: Label::new(|_: &Counts| "").handle(twice),
            names: Names(vec![top, twice, Handle::new()]).handle(NAMES),
            rows: ListView::new(
                |_: &Counts| vec![1_u64, 2],
                move |_key: u64| naming_view::Rows {
                    here: Label::new(|_: &Counts| "").handle(in_row),
                    names: Names(vec![in_row, top]),
                },
            ),
        })
    }
}

#[tokio::test]
async fn a_component_finds_the_path_of_a_handle_while_it_renders() {
    let app = App::builder().mount::<NamingPage>("/").mode(Mode::Development).build();
    let mut tester = Tester::new(app);
    tester.get("/").await;
    tester
        .assert_text("rows:1:names", "rows:1:here|top")
        .assert_text("rows:2:names", "rows:2:here|top");
    let names = tester.element("names").expect("the names").text().to_owned();
    assert!(names.starts_with("top|"), "{names}");
    assert!(names.contains("2 components"), "two as near: {names}");
    assert!(
        names.contains("no component on the page carries the handle made at"),
        "{names}"
    );

    // An answer that renders a part of the page finds what it does not render.
    tester.click("top").await;
    tester.assert_updated("names").assert_not_updated("top");
    assert_eq!(tester.element("names").expect("the names").text(), names);
}

#[test]
fn a_component_that_wraps_another_carries_its_handles() {
    let (inner, other) = (Handle::new(), Handle::new());
    let name = || Label::new(|counts: &Counts| counts.total.to_string()).handle(inner);
    let lazy = LazyPanel::new(name());
    let editable = EditableLabel::new(lens!(Editing => open), |_: &Editing| "Ana", {
        TextField::new(lens!(Editing => name)).handle(inner)
    });

    assert!(Component::<Counts>::carries(&lazy, inner) && !Component::<Counts>::carries(&lazy, other));
    assert!(Component::<Editing>::carries(&editable, inner) && !Component::<Editing>::carries(&editable, other));
}

struct Editing {
    open: bool,
    name: String,
}
