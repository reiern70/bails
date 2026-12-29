//! What a handler reads of the values the components around its component give (#230): `EventContext::given` and
//! `ResourceContext::given` read the nearest one of a type, as `RenderContext::given` does while the components render
//! (#287). The dispatch asks each component on the way down to the one the event or the request is sent to, once, from
//! the page's root down, and never one the request may not reach. A handler reads the values given as the event came:
//! a form's button, and a form inside the submitted one, read what is given around them as the submit came, and a
//! listener of an announcement what is given around it as it hears.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use bails::{
    Answer, App, BoxFuture, Button, Child, Component, ComponentExt, Container, DataPage, Event, EventContext, Form,
    Given, Handle, Label, Link, Loaded, Markup, Mode, Page, PageContext, RenderContext, ResourceContext, Result,
    TextField, WithChildren, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const LOG: Handle = Handle::new();
const OUTER_INNER_SHOWN: Handle = Handle::new();

#[template("templates/given_handlers.html")]
struct DeskView;

#[derive(Default, Serialize, Deserialize)]
struct Desk {
    /// The page's own number, which keeps its entries of [`ASKED`] apart from those of the other tests' pages.
    run: u32,
    /// Whether the component around `inner`'s gives millimetres, else inches.
    metric: bool,
    /// Whether `flip` is shown, and `off` enabled.
    flip: bool,
    on: bool,
    name: String,
    note: String,
    typed: String,
    /// What each handler read, in order.
    read: Vec<String>,
}

/// A unit.
struct Unit(&'static str);

/// How many [`Lending`]s are around.
struct Depth(u32);

/// What `announce` announces.
struct Ping;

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

/// A component around others that gives them the [`Unit`] `unit` makes of the state, and one [`Depth`] more than
/// the one around.
struct Lending<C> {
    name: &'static str,
    unit: fn(&Desk) -> &'static str,
    inner: C,
}

fn lending<C>(name: &'static str, unit: fn(&Desk) -> &'static str, inner: C) -> Lending<C> {
    Lending { name, unit, inner }
}

impl<C: WithChildren> WithChildren for Lending<C> {
    type Children = C::Children;
}

impl<C: Component<Desk>> Component<Desk> for Lending<C> {
    fn render(&self, markup: &Markup, desk: &Desk, cx: &mut RenderContext<'_>) -> Result<()> {
        self.inner.render(markup, desk, cx)
    }

    fn child<'a>(&'a self, markup: &'a Markup, desk: &Desk, id: &str) -> Option<Child<'a, Desk>> {
        self.inner.child(markup, desk, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        desk: &Desk,
        visit: &mut dyn FnMut(&str, Child<'_, Desk>) -> Result<()>,
    ) -> Result<()> {
        self.inner.for_each_child(markup, desk, visit)
    }

    fn provide(&self, desk: &Desk, given: &mut Given<'_>) {
        ASKED.lock().unwrap().push((desk.run, self.name));
        let depth = given.get::<Depth>().map_or(0, |depth| depth.0);
        given.give(Depth(depth + 1));
        given.give(Unit((self.unit)(desk)));
    }
}

/// A component that gives itself the unit `ft`.
struct Own<C>(C);

impl<C: Component<Desk>> Component<Desk> for Own<C> {
    fn render(&self, markup: &Markup, desk: &Desk, cx: &mut RenderContext<'_>) -> Result<()> {
        self.0.render(markup, desk, cx)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        desk: &'a mut Desk,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        self.0.on_event(event, desk, cx)
    }

    fn provide(&self, desk: &Desk, given: &mut Given<'_>) {
        ASKED.lock().unwrap().push((desk.run, "own"));
        given.give(Unit("ft"));
    }
}

/// What the context is given: its unit and its depth, `none` and 0 for those none gives.
fn given(cx: &EventContext<'_>) -> String {
    let unit = cx.given::<Unit>().map_or("none", |unit| unit.0);
    let depth = cx.given::<Depth>().map_or(0, |depth| depth.0);
    format!("{unit} {depth}")
}

/// Notes what the handler `what` read, and has the log shown again.
fn read(desk: &mut Desk, cx: &mut EventContext<'_>, what: &str) {
    desk.read.push(format!("{what}: {}", given(cx)));
    cx.add(&LOG);
}

/// A link that notes what its handler reads, as `what`.
fn reading(what: &'static str) -> impl Component<Desk> {
    Link::new(move |desk: &mut Desk, cx: &mut EventContext<'_>| read(desk, cx, what))
}

fn view() -> impl Component<Desk> {
    use desk_view::outer;
    use desk_view::outer::inner;

    DeskView {
        outer: lending(
            "outer",
            |_| "cm",
            Container::new(desk_view::Outer {
                top: reading("top"),
                inner: lending(
                    "inner",
                    |desk| if desk.metric { "mm" } else { "in" },
                    Container::new(outer::Inner {
                        deep: reading("deep"),
                        switch: Link::new(|desk: &mut Desk, cx: &mut EventContext<'_>| {
                            read(desk, cx, "before");
                            desk.metric = !desk.metric;
                            read(desk, cx, "after");
                            cx.add(&OUTER_INNER_SHOWN);
                        }),
                        shown: Label::new(|desk: &Desk| if desk.metric { "mm" } else { "in" })
                            .handle(OUTER_INNER_SHOWN),
                        typed: TextField::new(lens!(Desk => typed))
                            .on_update("change", |desk: &mut Desk, cx| read(desk, cx, "typed")),
                        form: Form::new(inner::Form {
                            name: TextField::new(lens!(Desk => name)),
                            // Its unit follows the name the form takes, which its button's handler reads as it was
                            // when the submit came.
                            lent: lending(
                                "lent",
                                |desk| if desk.name.is_empty() { "km" } else { "mi" },
                                Container::new(inner::form::Lent {
                                    save: Button::new(|desk: &mut Desk, cx| read(desk, cx, "save")),
                                    nested: Form::new(inner::form::lent::Nested {
                                        note: TextField::new(lens!(Desk => note)),
                                    })
                                    .on_submit(|desk: &mut Desk, cx| read(desk, cx, "nested")),
                                }),
                            ),
                            plain: Button::new(|desk: &mut Desk, cx| read(desk, cx, "plain")),
                        })
                        .on_submit(|desk: &mut Desk, cx| read(desk, cx, "form")),
                        announce: Link::new(|_: &mut Desk, cx: &mut EventContext<'_>| cx.announce(Ping)),
                        fetcher: Label::new(|_: &Desk| "fetcher").with_resource(
                            "given",
                            |_params, _desk: &mut Desk, cx: &ResourceContext<'_>| {
                                let unit = cx.given::<Unit>().map_or("none", |unit| unit.0);
                                let depth = cx.given::<Depth>().map_or(0, |depth| depth.0);
                                Answer::json(&json!({ "given": format!("{unit} {depth}") }))
                            },
                        ),
                    }),
                ),
                sibling: lending(
                    "sibling",
                    |_| "yd",
                    Container::new(outer::Sibling {
                        listener: Label::new(|_: &Desk| "listener")
                            .on_announce(|_: &Ping, desk: &mut Desk, cx| read(desk, cx, "heard")),
                    }),
                ),
                flip: lending(
                    "flip",
                    |_| "flipped",
                    Container::new(outer::Flip {
                        inside: reading("inside"),
                    }),
                )
                .visible_when(|desk: &Desk| desk.flip)
                .with_markup_id(),
                off: lending("off", |_| "dim", Container::new(outer::Off { dim: reading("dim") }))
                    .enabled_when(|desk: &Desk| desk.on),
                own: Own(reading("own")),
            }),
        ),
        outside: reading("outside"),
        hide: Link::new(|desk: &mut Desk, cx: &mut EventContext<'_>| {
            desk.flip = false;
            cx.keep_page();
        }),
        disable: Link::new(|desk: &mut Desk, cx: &mut EventContext<'_>| {
            desk.on = false;
            cx.keep_page();
        }),
        run: Label::new(|desk: &Desk| desk.run),
        log: Label::new(|desk: &Desk| desk.read.join(" | ")).handle(LOG),
    }
}

struct DeskPage;

impl Page for DeskPage {
    type Params = ();
    type State = Desk;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Desk> {
        Ok(Desk {
            run: RUNS.fetch_add(1, Ordering::Relaxed),
            flip: true,
            on: true,
            ..Desk::default()
        })
    }

    fn build(_desk: &Desk) -> Box<dyn Component<Desk>> {
        Box::new(view())
    }
}

/// The page, opened, and its number, with nothing asked of it yet.
async fn desk(javascript: bool) -> (Tester, u32) {
    let mut tester = Tester::new(
        App::builder()
            .mount::<DeskPage>("/desk")
            .mode(Mode::Development)
            .build(),
    );
    tester.start::<DeskPage>(()).await;
    tester.set_javascript(javascript);
    let run = tester.element("run").expect("the run").text().parse().unwrap();
    asked(run);
    (tester, run)
}

/// The components asked for their values by a whole render of the page, in order.
const RENDERED: [&str; 7] = ["outer", "inner", "lent", "sibling", "flip", "off", "own"];

/// What the components asked for their values by an event whose way asks `way`: with the client, the way, as the Ajax
/// answer renders the log alone, which no component gives anything; without it, the way and the whole page rendered
/// after it.
fn asked_for(way: &[&'static str], javascript: bool) -> Vec<&'static str> {
    let mut asked = way.to_vec();
    if !javascript {
        asked.extend(RENDERED);
    }
    asked
}

#[tokio::test]
async fn a_handler_reads_the_nearest_value_of_each_type_given_around_its_component_and_none_outside() {
    for javascript in [true, false] {
        for (path, read, way) in [
            ("outer:top", "top: cm 1", &["outer"][..]),
            ("outer:inner:deep", "deep: in 2", &["outer", "inner"]),
            ("outer:own", "own: ft 1", &["outer", "own"]),
            ("outside", "outside: none 0", &[]),
        ] {
            let (mut tester, run) = desk(javascript).await;

            tester.click(path).await;

            tester.assert_text("log", read);
            assert_eq!(
                asked(run),
                asked_for(way, javascript),
                "{path}: each component on the way asked once, from the root down; none beside it"
            );
        }
    }
}

#[tokio::test]
async fn a_handler_reads_what_was_given_as_the_event_came_and_the_components_it_adds_render_with_what_it_left() {
    let (mut tester, run) = desk(true).await;
    tester.assert_text("outer:inner:shown", "in");

    tester.click("outer:inner:switch").await;

    // The handler changed what `inner` gives, and still reads what it gave as the event came; the component it added
    // renders with what `inner` gives now, asked anew.
    tester
        .assert_text("log", "before: in 2 | after: in 2")
        .assert_updated("outer:inner:shown")
        .assert_text("outer:inner:shown", "mm");
    assert_eq!(asked(run), ["outer", "inner", "outer", "inner"]);

    tester.click("outer:inner:switch").await;

    tester
        .assert_text("log", "before: in 2 | after: in 2 | before: mm 2 | after: mm 2")
        .assert_text("outer:inner:shown", "in");
}

#[tokio::test]
async fn a_button_and_a_form_inside_the_submitted_one_read_what_is_given_around_them_as_the_submit_came() {
    for javascript in [true, false] {
        let (mut tester, run) = desk(javascript).await;

        // The name the form takes changes what `lent` gives, after the submit came.
        tester
            .form("outer:inner:form")
            .fill("name", "Ana")
            .fill("lent:nested:note", "Hi")
            .submit_with("lent:save")
            .await;

        tester.assert_text("log", "save: km 3 | nested: km 3 | form: in 2");
        // The way to the form, then the components in it, each once, as the submit collects its parts.
        assert_eq!(asked(run), asked_for(&["outer", "inner", "lent"], javascript));

        tester
            .form("outer:inner:form")
            .fill("name", "Ana")
            .submit_with("plain")
            .await;

        tester.assert_text(
            "log",
            "save: km 3 | nested: km 3 | form: in 2 | plain: in 2 | nested: mi 3 | form: in 2",
        );
    }
}

#[tokio::test]
async fn an_ajax_update_of_a_field_reads_what_is_given_around_the_field() {
    let (mut tester, run) = desk(true).await;

    tester
        .fire_with("outer:inner:typed", "change", &[("outer:inner:typed", "x")])
        .await;

    tester.assert_text("log", "typed: in 2");
    assert_eq!(asked(run), ["outer", "inner"]);
}

#[tokio::test]
async fn a_listener_reads_what_is_given_around_it_not_around_the_component_that_announced() {
    for javascript in [true, false] {
        let (mut tester, run) = desk(javascript).await;

        tester.click("outer:inner:announce").await;

        tester.assert_text("log", "heard: yd 2");
        // The way to the announcer, then the way to the listener as it hears.
        assert_eq!(
            asked(run),
            asked_for(&["outer", "inner", "outer", "sibling"], javascript)
        );
    }
}

#[tokio::test]
async fn a_component_resource_reads_what_is_given_around_its_component() {
    let (mut tester, run) = desk(true).await;

    let answer = tester
        .post_component_resource("outer:inner:fetcher", "given")
        .send()
        .await;

    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());
    assert_eq!(answer.json::<Value>(), json!({ "given": "in 2" }));
    assert_eq!(asked(run), ["outer", "inner"]);
}

#[tokio::test]
async fn an_event_to_a_hidden_or_disabled_component_is_refused_before_any_component_is_asked() {
    // A hidden one's event brings the page as it is now (#1851).
    for (switch, path, status) in [
        ("hide", "outer:flip:inside", StatusCode::OK),
        ("disable", "outer:off:dim", StatusCode::FORBIDDEN),
    ] {
        let (mut tester, run) = desk(true).await;
        tester.set_follow_redirects(false);
        // The handler changes the state and keeps the page, so the link is still there to click.
        tester.click(switch).await;
        assert_eq!(asked(run), Vec::<&str>::new());

        tester.click(path).await;

        tester.assert_status(status);
        assert_eq!(asked(run), Vec::<&str>::new(), "{path}");
    }
}

#[tokio::test]
async fn a_resource_of_a_hidden_component_is_refused_before_the_hidden_one_is_asked() {
    let (mut tester, run) = desk(true).await;
    tester.click("hide").await;

    let answer = tester
        .post_component_resource("outer:flip:inside", "given")
        .send()
        .await;

    assert_eq!(answer.status(), StatusCode::FORBIDDEN, "{}", answer.text());
    assert_eq!(
        asked(run),
        ["outer"],
        "the walk stops at the hidden component, before asking it"
    );
}

// A page whose component gives a value made of the page's data.

#[template("templates/given_shelf.html")]
struct ShelfView;

#[derive(Default, Serialize, Deserialize)]
struct Shelf {
    read: Vec<String>,
}

type Weighed = Loaded<Shelf, &'static str>;

/// A component that gives the unit its page's data names.
struct ByData<C>(C);

impl<C: WithChildren> WithChildren for ByData<C> {
    type Children = C::Children;
}

impl<C: Component<Weighed>> Component<Weighed> for ByData<C> {
    fn render(&self, markup: &Markup, page: &Weighed, cx: &mut RenderContext<'_>) -> Result<()> {
        self.0.render(markup, page, cx)
    }

    fn child<'a>(&'a self, markup: &'a Markup, page: &Weighed, id: &str) -> Option<Child<'a, Weighed>> {
        self.0.child(markup, page, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        page: &Weighed,
        visit: &mut dyn FnMut(&str, Child<'_, Weighed>) -> Result<()>,
    ) -> Result<()> {
        self.0.for_each_child(markup, page, visit)
    }

    fn provide(&self, page: &Weighed, given: &mut Given<'_>) {
        given.give(Unit(page.data()));
    }
}

struct ShelfPage;

impl DataPage for ShelfPage {
    type Params = ();
    type State = Shelf;
    type Data = &'static str;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shelf> {
        Ok(Shelf::default())
    }

    async fn load(_shelf: &Shelf, _cx: &PageContext<'_>) -> Result<&'static str> {
        Ok("lb")
    }

    fn build(_page: &Weighed) -> Box<dyn Component<Weighed>> {
        Box::new(ShelfView {
            scale: ByData(Container::new(shelf_view::Scale {
                weigh: Link::new(|page: &mut Weighed, cx: &mut EventContext<'_>| {
                    let unit = cx.given::<Unit>().map_or("none", |unit| unit.0);
                    page.read.push(format!("weigh: {unit}"));
                }),
            })),
            log: Label::new(|page: &Weighed| page.read.join(" | ")).handle(LOG),
        })
    }
}

#[tokio::test]
async fn a_handler_of_a_data_page_reads_a_value_made_of_the_data_loaded_for_the_event() {
    let mut tester = Tester::new(
        App::builder()
            .mount::<ShelfPage>("/shelf")
            .mode(Mode::Development)
            .build(),
    );
    tester.start::<ShelfPage>(()).await;

    tester.click("scale:weigh").await;

    tester.assert_text("log", "weigh: lb");
}
