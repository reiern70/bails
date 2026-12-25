//! Values a component gives to the components inside it (#287): `Component::provide` gives them, and
//! `RenderContext::given` reads the nearest one of a type. A value given nearer hides one given farther out, a component
//! never sees what a sibling or a cousin gives, and an Ajax update (#10) of a component deep in the page renders it as
//! the whole page does, asking each component on the way down to it for its values once, from the root down.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use bails::{
    App, Child, Component, ComponentExt, Container, Decorated, EventContext, Given, Handle, Label, Link, Markup, Mode,
    Page, PageContext, RenderContext, Result, WithChildren, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const OUTER_INNER_MAYBE: Handle = Handle::new();

#[template("templates/given.html")]
struct GivenView;

#[derive(Default, Serialize, Deserialize)]
struct Board {
    /// The page's own number, which keeps its entries of [`ASKED`] apart from those of the other tests' pages.
    run: u32,
    maybe: bool,
}

/// A unit.
struct Unit(&'static str);

/// A shade, of a type of its own, given along with a [`Unit`].
struct Shade(&'static str);

/// How many [`Giving`]s are around.
struct Depth(u32);

static RUNS: AtomicU32 = AtomicU32::new(0);

/// The components asked for their values, with the page each was asked for.
static ASKED: Mutex<Vec<(u32, &'static str)>> = Mutex::new(Vec::new());

/// The components asked for their values for the page `run` since the last call, in order.
fn asked(run: u32) -> Vec<&'static str> {
    let mut log = ASKED.lock().unwrap();
    let (mine, others): (Vec<_>, Vec<_>) = log.drain(..).partition(|(at, _)| *at == run);
    *log = others;
    mine.into_iter().map(|(_, name)| name).collect()
}

/// A component around others that gives them a [`Unit`], one [`Depth`] more than the one around, and maybe a
/// [`Shade`].
struct Giving<C> {
    name: &'static str,
    unit: &'static str,
    shade: Option<&'static str>,
    inner: C,
}

impl<C> Giving<C> {
    fn new(name: &'static str, unit: &'static str, inner: C) -> Self {
        Giving {
            name,
            unit,
            shade: None,
            inner,
        }
    }

    fn shade(mut self, shade: &'static str) -> Self {
        self.shade = Some(shade);
        self
    }
}

impl<C: WithChildren> WithChildren for Giving<C> {
    type Children = C::Children;
}

impl<C: Component<Board>> Component<Board> for Giving<C> {
    fn render(&self, markup: &Markup, board: &Board, cx: &mut RenderContext<'_>) -> Result<()> {
        self.inner.render(markup, board, cx)
    }

    fn child<'a>(&'a self, markup: &'a Markup, board: &Board, id: &str) -> Option<Child<'a, Board>> {
        self.inner.child(markup, board, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        board: &Board,
        visit: &mut dyn FnMut(&str, Child<'_, Board>) -> Result<()>,
    ) -> Result<()> {
        self.inner.for_each_child(markup, board, visit)
    }

    fn provide(&self, board: &Board, given: &mut Given<'_>) {
        ASKED.lock().unwrap().push((board.run, self.name));
        self.inner.provide(board, given);
        let depth = given.get::<Depth>().map_or(0, |depth| depth.0);
        given.give(Depth(depth + 1));
        given.give(Unit(self.unit));
        if let Some(shade) = self.shade {
            given.give(Shade(shade));
        }
    }
}

/// Shows the unit, the shade and the depth given to it, `none` and 0 for those none gives; it gives itself `gives`,
/// when it has one.
struct Shown {
    gives: Option<&'static str>,
}

fn shown() -> Shown {
    Shown { gives: None }
}

impl Component<Board> for Shown {
    fn render(&self, markup: &Markup, _board: &Board, cx: &mut RenderContext<'_>) -> Result<()> {
        let unit = cx.given::<Unit>().map_or("none", |unit| unit.0);
        let shade = cx.given::<Shade>().map_or("none", |shade| shade.0);
        let depth = cx.given::<Depth>().map_or(0, |depth| depth.0);
        cx.open_tag(markup);
        cx.out().text(&format!("{unit} {shade} {depth}"));
        cx.close_tag(markup);
        Ok(())
    }

    fn provide(&self, board: &Board, given: &mut Given<'_>) {
        if let Some(unit) = self.gives {
            ASKED.lock().unwrap().push((board.run, "own"));
            given.give(Unit(unit));
        }
    }
}

/// A link that updates the components at `paths` by Ajax.
fn again(paths: &'static [&'static str]) -> impl Component<Board> {
    Link::new(move |_: &mut Board, cx: &mut EventContext<'_>| {
        for path in paths {
            cx.add_path(path);
        }
    })
}

/// `component`, in a wrapper that shows it always.
fn shown_always<C: Component<Board> + 'static>(component: C) -> Decorated<Board, C> {
    component.visible_when(|_: &Board| true)
}

fn view() -> impl Component<Board> {
    GivenView {
        // A component that wraps another gives what the wrapped one gives.
        outer: shown_always(
            Giving::new(
                "outer",
                "cm",
                Container::new(given_view::Outer {
                    top: shown(),
                    inner: Giving::new(
                        "inner",
                        "mm",
                        Container::new(given_view::outer::Inner {
                            deep: shown(),
                            innermost: Giving::new(
                                "innermost",
                                "um",
                                Container::new(given_view::outer::inner::Innermost {
                                    deepest: shown().with_markup_id(),
                                }),
                            ),
                            after_innermost: shown(),
                            maybe: shown()
                                .visible_when(|board: &Board| board.maybe)
                                .handle(OUTER_INNER_MAYBE),
                            beside: shown(),
                        }),
                    ),
                    sibling: Giving::new(
                        "sibling",
                        "in",
                        Container::new(given_view::outer::Sibling {
                            cousin: shown().with_markup_id(),
                        }),
                    ),
                    hidden: Giving::new(
                        "hidden",
                        "ghost",
                        Container::new(given_view::outer::Hidden { ghost: shown() }),
                    )
                    .visible_when(|_: &Board| false),
                    after: shown(),
                    own: Shown { gives: Some("ft") }.with_markup_id(),
                }),
            )
            .shade("dark"),
        )
        .with_markup_id(),
        outside: shown().with_markup_id(),
        run: Label::new(|board: &Board| board.run),
        deepest_again: again(&["outer:inner:innermost:deepest"]),
        two_again: again(&["outer:inner:innermost:deepest", "outer:sibling:cousin"]),
        maybe_on: Link::new(|board: &mut Board, cx: &mut EventContext<'_>| {
            board.maybe = true;
            cx.add(&OUTER_INNER_MAYBE);
        }),
        ghost_again: again(&["outer:hidden:ghost", "outside"]),
        own_again: again(&["outer:own"]),
        outside_again: again(&["outside"]),
        outer_again: again(&["outer"]),
    }
}

struct BoardPage;

impl Page for BoardPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board {
            run: RUNS.fetch_add(1, Ordering::Relaxed),
            maybe: false,
        })
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(view())
    }
}

/// The page, opened, and its number.
async fn board() -> (Tester, u32) {
    let mut tester = Tester::new(
        App::builder()
            .mount::<BoardPage>("/board")
            .mode(Mode::Development)
            .build(),
    );
    tester.start::<BoardPage>(()).await;
    let run = tester.element("run").expect("the run").text().parse().unwrap();
    (tester, run)
}

/// What the components that show what they are given show on the page.
const SHOWN: [(&str, &str); 8] = [
    ("outer:top", "cm dark 1"),
    ("outer:inner:deep", "mm dark 2"),
    ("outer:inner:innermost:deepest", "um dark 3"),
    ("outer:inner:after_innermost", "mm dark 2"),
    ("outer:sibling:cousin", "in dark 2"),
    ("outer:after", "cm dark 1"),
    ("outer:own", "ft dark 1"),
    ("outside", "none none 0"),
];

#[tokio::test]
async fn a_component_reads_the_nearest_value_of_each_type_given_around_it_and_none_of_a_sibling_or_a_cousin() {
    let (tester, run) = board().await;

    for (path, text) in SHOWN {
        tester.assert_text(path, text);
    }
    tester.assert_invisible("outer:hidden");
    assert_eq!(
        asked(run),
        ["outer", "inner", "innermost", "sibling", "own"],
        "each visible component once, in the order they render; a hidden one, never"
    );
}

#[tokio::test]
async fn an_ajax_update_of_a_component_deep_in_the_page_reads_what_the_whole_page_gives_it() {
    let (mut tester, run) = board().await;
    asked(run);

    tester.click("deepest_again").await;

    tester
        .assert_updated("outer:inner:innermost:deepest")
        .assert_text("outer:inner:innermost:deepest", "um dark 3");
    assert_eq!(
        asked(run),
        ["outer", "inner", "innermost"],
        "each component on the way down, once, from the root down"
    );
}

#[tokio::test]
async fn the_updates_of_an_answer_ask_each_component_on_their_ways_down_once() {
    let (mut tester, run) = board().await;
    asked(run);

    tester.click("two_again").await;

    tester
        .assert_text("outer:inner:innermost:deepest", "um dark 3")
        .assert_text("outer:sibling:cousin", "in dark 2");
    assert_eq!(asked(run), ["outer", "inner", "innermost", "sibling"]);
}

#[tokio::test]
async fn an_update_of_a_component_around_others_renders_them_all_as_the_page_does() {
    let (mut tester, run) = board().await;
    asked(run);

    tester.click("outer_again").await;

    tester.assert_updated("outer");
    for (path, text) in SHOWN {
        tester.assert_text(path, text);
    }
    assert_eq!(asked(run), ["outer", "inner", "innermost", "sibling", "own"]);
}

#[tokio::test]
async fn an_enclosure_updated_in_place_of_its_child_reads_what_its_holder_gives() {
    let (mut tester, run) = board().await;
    tester.assert_invisible("outer:inner:maybe");
    asked(run);

    tester.click("maybe_on").await;

    tester
        .assert_text("outer:inner:maybe", "mm dark 2")
        .assert_text("outer:inner:beside", "mm dark 2");
    assert_eq!(asked(run), ["outer", "inner"]);
}

#[tokio::test]
async fn a_hidden_component_on_the_way_gives_nothing_and_its_children_are_not_updated() {
    let (mut tester, run) = board().await;
    asked(run);

    tester.click("ghost_again").await;

    tester
        .assert_not_updated("outer:hidden:ghost")
        .assert_text("outside", "none none 0");
    assert_eq!(
        asked(run),
        ["outer"],
        "the walk stops at the hidden component, before asking it"
    );
}

#[tokio::test]
async fn a_component_reads_what_it_gives_itself_by_ajax_as_on_the_page() {
    let (mut tester, run) = board().await;
    asked(run);

    tester.click("own_again").await;

    tester.assert_updated("outer:own").assert_text("outer:own", "ft dark 1");
    assert_eq!(asked(run), ["outer", "own"]);
}

#[tokio::test]
async fn a_component_outside_every_one_that_gives_reads_none_and_none_is_asked() {
    let (mut tester, run) = board().await;
    asked(run);

    tester.click("outside_again").await;

    tester.assert_updated("outside").assert_text("outside", "none none 0");
    assert_eq!(asked(run), Vec::<&str>::new());
}
