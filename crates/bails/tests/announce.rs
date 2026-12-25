//! Announcements between the components of a page (#185): a component announces a payload of a type of the
//! application's, and the components that listen for that type hear it in the same request, once the handler is done,
//! in the order its reach gives: the whole page outer or inner first, the components around the announcer, those
//! inside it or inside another one, or one component. Hidden and disabled components hear nothing; the rows of a list
//! and the fields of a form hear with their own paths; listeners change the state and are updated, announce again
//! within limits, and may refuse; the application listens too; and a request without JavaScript hears the same.

use bails::announce::{MAX_ANNOUNCE_DEPTH, MAX_ANNOUNCEMENTS};
use bails::form::FeedbackPanel;
use bails::{
    Announcement, App, Button, Component, ComponentExt, ComponentPath, Constant, Container, Error, ErrorKind,
    EventContext, Form, Handle, Label, Link, ListView, Markup, Mode, Page, PageContext, Reach, RenderContext, Result,
    TextField, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const FEEDBACK: Handle = Handle::new();

#[template("templates/announcing.html")]
struct AnnouncingView;

#[derive(Default, Serialize, Deserialize)]
struct Board {
    count: u32,
    name: String,
}

/// What the tests announce: types of the application's.
struct Ping;
struct Chain;
struct Pong;
struct Loop;
struct Burst;
struct Refuse;
struct Unheard;

/// A listener that says where it heard a `T`: its path, `page` for the root.
fn heard<T: Send + Sync + 'static>() -> impl Fn(&T, &mut Board, &mut EventContext<'_>) + Send + Sync + 'static {
    |_, _, cx| {
        let at = where_(cx.path());
        cx.info(at);
    }
}

fn where_(path: &ComponentPath) -> String {
    if path.is_root() {
        "page".to_owned()
    } else {
        path.to_string()
    }
}

/// The reach the test asks for, by its name.
fn reach(name: &str) -> Reach {
    match name {
        "page" => Reach::Page,
        "inner" => Reach::PageInnermostFirst,
        "up" => Reach::Ancestors,
        "down" => Reach::Descendants,
        "within" => Reach::Within("outer".parse().unwrap()),
        "side" => Reach::Component("outer:side".parse().unwrap()),
        "hidden" => Reach::Component("hidden".parse().unwrap()),
        "nowhere" => Reach::Component("nowhere:at:all".parse().unwrap()),
        other => panic!("no reach `{other}`"),
    }
}

/// A component written by hand that refuses what it hears.
struct Refuser;

impl Component<Board> for Refuser {
    fn render(&self, markup: &Markup, _board: &Board, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, Board>) {
        announcement.hear(|_: &Refuse, board: &mut Board, _cx: &mut EventContext<'_>| {
            board.count += 100;
            Err(Error::new(ErrorKind::Forbidden, "the refuser refuses"))
        });
    }
}

struct AnnouncingPage;

impl Page for AnnouncingPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board::default())
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        let view = AnnouncingView {
            feedback: FeedbackPanel::new().handle(FEEDBACK),
            // Changes the state and asks to be updated, without a message.
            count: Label::new(|board: &Board| board.count)
                .on_announce(|_: &Ping, board: &mut Board, cx| {
                    board.count += 1;
                    cx.add(cx.path().clone());
                })
                .with_markup_id(),
            outer: Container::new(announcing_view::Outer {
                middle: Container::new(announcing_view::outer::Middle {
                    // Announces and adds nothing: the listener of `count` keeps the page.
                    send: Link::new(|_: &mut Board, cx| cx.announce(Ping)),
                    leaf: Label::new(Constant("Leaf"))
                        .on_announce(heard::<Ping>())
                        .on_announce(|_: &Pong, _: &mut Board, cx| cx.info("leaf heard Pong"))
                        .on_announce(|_: &Loop, _: &mut Board, cx| cx.announce(Loop))
                        .on_announce(|_: &Burst, _: &mut Board, cx| {
                            cx.announce(Burst);
                            cx.announce(Burst);
                        }),
                })
                .on_announce(heard::<Ping>())
                // The one that announces, as the test asks.
                .on("announce", |board: &mut Board, cx| {
                    match cx.params().get("reach").unwrap_or_default() {
                        "chain" => {
                            cx.announce(Chain);
                            cx.announce_to(Reach::Component("outer".parse().unwrap()), Ping);
                        }
                        "loop" => cx.announce(Loop),
                        "burst" => cx.announce(Burst),
                        "refuse" => {
                            board.count += 1;
                            cx.announce(Refuse);
                        }
                        "unheard" => cx.announce(Unheard),
                        name => cx.announce_to(reach(name), Ping),
                    }
                    cx.add(&FEEDBACK);
                }),
                // A second handler of the same type replaces the first; one of another type stays.
                side: Label::new(Constant("Side"))
                    .on_announce(|_: &Ping, _: &mut Board, cx| cx.info("replaced"))
                    .on_announce(heard::<Ping>())
                    .on_announce(|_: &Chain, _: &mut Board, cx| {
                        cx.info("side heard Chain");
                        cx.announce(Pong);
                    }),
            })
            .on_announce(heard::<Ping>()),
            hidden: Label::new(Constant("Hidden"))
                .visible_when(Constant(false))
                .on_announce(heard::<Ping>()),
            off: Container::new(announcing_view::Off {
                inside: Label::new(Constant("Inside")).on_announce(heard::<Ping>()),
            })
            .enabled_when(Constant(false))
            .on_announce(heard::<Ping>()),
            refuser: Refuser,
            rows: ListView::new(Constant(vec![1_u32, 2]), |key: u32| announcing_view::Rows {
                cell: Label::new(Constant(key)).on_announce(heard::<Ping>()),
            }),
            form: Form::new(announcing_view::Form {
                // Its context names it as its form does.
                name: TextField::new(lens!(Board => name))
                    .required()
                    .on_announce(|_: &Ping, _: &mut Board, cx| {
                        let said = format!("{} as {}", cx.path(), cx.field_name());
                        cx.info(said);
                    }),
                save: Button::new(|_: &mut Board, _: &mut EventContext<'_>| {}),
            })
            // A refused submit announces too.
            .on_error(|_: &mut Board, cx| {
                cx.announce(Ping);
                cx.add(&FEEDBACK);
            }),
        };
        // The page hears through its root.
        Box::new(view.on_announce(heard::<Ping>()))
    }
}

fn app() -> App {
    App::builder()
        .mode(Mode::Development)
        .mount::<AnnouncingPage>("/")
        .on_announce(|_: &Ping, cx: &mut EventContext<'_>| {
            let said = format!("app at `{}`", cx.path());
            cx.info(said);
        })
        .build()
}

async fn started() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<AnnouncingPage>(()).await;
    tester
}

/// Has the middle container announce `Ping` to `reach`, by its name.
async fn announced(reach: &str) -> Tester {
    let mut tester = started().await;
    tester.fire_with("outer:middle", "announce", &[("reach", reach)]).await;
    tester
}

#[tokio::test]
async fn the_page_hears_the_application_first_then_each_component_before_those_inside_it() {
    let tester = announced("page").await;

    tester.assert_status(StatusCode::OK).assert_feedback(
        "feedback",
        &[
            "app at ``",
            "page",
            "outer",
            "outer:middle",
            "outer:middle:leaf",
            "outer:side",
            "rows:1:cell",
            "rows:2:cell",
            "form:name as name",
        ],
    );
}

#[tokio::test]
async fn innermost_first_the_page_hears_those_inside_a_component_before_it_and_the_application_last() {
    let tester = announced("inner").await;

    tester.assert_feedback(
        "feedback",
        &[
            "outer:middle:leaf",
            "outer:middle",
            "outer:side",
            "outer",
            "rows:1:cell",
            "rows:2:cell",
            "form:name as name",
            "page",
            "app at ``",
        ],
    );
}

#[tokio::test]
async fn the_ancestors_hear_from_the_nearest_up_to_the_root_then_the_application() {
    announced("up")
        .await
        .assert_feedback("feedback", &["outer", "page", "app at ``"]);
}

#[tokio::test]
async fn the_descendants_are_those_inside_the_announcer_without_it() {
    announced("down")
        .await
        .assert_feedback("feedback", &["outer:middle:leaf"]);
}

#[tokio::test]
async fn within_a_component_it_and_those_inside_it_hear() {
    announced("within").await.assert_feedback(
        "feedback",
        &["outer", "outer:middle", "outer:middle:leaf", "outer:side"],
    );
}

#[tokio::test]
async fn one_component_hears_alone_and_one_hidden_or_missing_hears_nothing() {
    announced("side").await.assert_feedback("feedback", &["outer:side"]);
    announced("hidden")
        .await
        .assert_status(StatusCode::OK)
        .assert_feedback("feedback", &[]);
    announced("nowhere")
        .await
        .assert_status(StatusCode::OK)
        .assert_feedback("feedback", &[]);
}

#[tokio::test]
async fn a_payload_no_one_hears_is_fine() {
    announced("unheard")
        .await
        .assert_status(StatusCode::OK)
        .assert_feedback("feedback", &[])
        .assert_text("count", "0");
}

#[tokio::test]
async fn a_listener_changes_the_state_and_is_updated_in_the_ajax_answer() {
    let mut tester = announced("page").await;
    tester
        .assert_updated("count")
        .assert_updated("feedback")
        .assert_text("count", "1");

    // A handler that adds nothing would load the page anew: the listener that adds itself keeps it.
    tester.click("outer:middle:send").await;
    tester
        .assert_updated("count")
        .assert_not_updated("feedback")
        .assert_text("count", "2");
}

#[tokio::test]
async fn what_listeners_announce_is_heard_after_what_the_handler_announced() {
    announced("chain")
        .await
        .assert_feedback("feedback", &["side heard Chain", "outer", "leaf heard Pong"]);
}

#[tokio::test]
async fn listeners_that_announce_in_a_loop_fail_the_event_past_the_depth() {
    let tester = announced("loop").await;

    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains(&format!(
            "announced a `announce::Loop` {} deep, past the {MAX_ANNOUNCE_DEPTH}",
            MAX_ANNOUNCE_DEPTH + 1
        ));
}

#[tokio::test]
async fn listeners_that_announce_too_much_fail_the_event_past_the_count() {
    let tester = announced("burst").await;

    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains(&format!("past the {MAX_ANNOUNCEMENTS} announcements an event may make"));
}

#[tokio::test]
async fn a_listener_that_refuses_fails_the_event_and_nothing_of_it_is_kept() {
    let mut tester = started().await;
    let before = tester.url().to_owned();

    tester
        .fire_with("outer:middle", "announce", &[("reach", "refuse")])
        .await;
    tester
        .assert_status(StatusCode::FORBIDDEN)
        .assert_contains("the refuser refuses");

    tester.get(&before).await;
    tester.assert_status(StatusCode::OK).assert_text("count", "0");
}

#[tokio::test]
async fn a_refused_submit_announces_and_what_the_listeners_change_goes_with_the_input() {
    let mut tester = started().await;

    tester.form("form").fill("name", "").submit().await;

    tester.assert_status(StatusCode::OK).assert_text("count", "0");
    let feedback = tester
        .element("feedback")
        .expect("the feedback panel")
        .text()
        .to_owned();
    assert!(feedback.contains("app at ``"), "{feedback}");
    assert!(feedback.contains("form:name as name"), "{feedback}");
}

#[tokio::test]
async fn hidden_and_disabled_components_and_those_inside_them_hear_nothing() {
    let tester = announced("page").await;

    let feedback = tester
        .element("feedback")
        .expect("the feedback panel")
        .text()
        .to_owned();
    for silent in ["hidden", "off", "off:inside", "replaced"] {
        assert!(
            !feedback.split_whitespace().any(|said| said == silent),
            "{silent}: {feedback}"
        );
    }
}

#[tokio::test]
async fn without_javascript_the_page_hears_the_same_and_loads_whole() {
    let mut tester = started().await;
    tester.set_javascript(false);

    tester.click("outer:middle:send").await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text("count", "1")
        .assert_feedback(
            "feedback",
            &[
                "app at ``",
                "page",
                "outer",
                "outer:middle",
                "outer:middle:leaf",
                "outer:side",
                "rows:1:cell",
                "rows:2:cell",
                "form:name as name",
            ],
        );
    assert!(tester.ajax_answer().is_none());
}
