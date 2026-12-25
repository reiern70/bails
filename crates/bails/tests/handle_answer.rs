//! Handles beyond a handler's `cx.add` and `cx.focus` (#1374): the partial page answer a service reaches, the
//! application's Ajax listeners, where a new component goes, and who hears an announcement.

use bails::{
    AjaxAnswerContext, App, Component, ComponentExt, Constant, Container, EventContext, Handle, Label, Link, ListView,
    Mode, Page, PageContext, Reach, RepeatingView, Result, current, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/handled_answer.html")]
struct AnswerView;

/// What the application's listener updates in every answer, on the pages that have it.
static STATUS: Handle = Handle::new();

/// What no page has.
static ABSENT: Handle = Handle::new();

/// Books that are put on the shelf.
static BETA: Handle = Handle::new();
static OMEGA: Handle = Handle::new();

/// What each row has.
static HEARS: Handle = Handle::new();

#[derive(Default, Serialize, Deserialize)]
struct Board {
    total: u32,
    books: Vec<String>,
    heard: Vec<String>,
}

struct Told;

/// Deep in a service, which takes no context.
fn refreshed(component: Handle) {
    let target = current::target().expect("a partial page answer");
    target.update(&component);
    target.focus(&component);
}

fn heard(_: &Told, board: &mut Board, cx: &mut EventContext<'_>) {
    board.heard.push(cx.path().to_string());
    cx.add_self();
}

struct AnswerPage;

impl Page for AnswerPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board {
            books: vec!["alpha".into(), "gamma".into()],
            ..Board::default()
        })
    }

    fn build(board: &Board) -> Box<dyn Component<Board>> {
        let total = Handle::new();
        let shelf = Handle::new();
        let gamma = Handle::new();
        let around = Handle::new();
        Box::new(AnswerView {
            total: Label::new(|board: &Board| board.total.to_string()).handle(total),
            status: Label::new(|board: &Board| format!("{} heard", board.heard.len())).handle(STATUS),
            service: Link::new(move |board: &mut Board, _| {
                board.total += 1;
                refreshed(total);
            }),
            append: Link::new(move |board: &mut Board, cx| {
                board.books.push("omega".into());
                cx.insert(&OMEGA, &shelf, None);
            }),
            shelve: Link::new(move |board: &mut Board, cx| {
                board.books.insert(1, "beta".into());
                cx.insert(&BETA, &shelf, Some(&gamma));
            }),
            shelve_nowhere: Link::new(|board: &mut Board, cx| {
                board.books.push("omega".into());
                cx.insert(&OMEGA, &ABSENT, None);
            }),
            shelve_inside: Link::new(move |board: &mut Board, cx| {
                board.books.insert(1, "beta".into());
                cx.insert_inside(&shelf, "books:beta", Some("books"), Some("books:gamma"));
            }),
            append_inside: Link::new(|board: &mut Board, cx| {
                board.books.push("omega".into());
                cx.insert_path("shelf:books:omega", "shelf", None);
                cx.add_beside("total");
            }),
            shelve_inside_nowhere: Link::new(|board: &mut Board, cx| {
                board.books.push("omega".into());
                cx.insert_inside(&ABSENT, "books:omega", None, None);
            }),
            tell: Link::new(move |_: &mut Board, cx| cx.announce_to(Reach::Handle(around), Told)),
            tell_within: Link::new(move |_: &mut Board, cx| cx.announce_to(Reach::WithinHandle(around), Told)),
            tell_nobody: Link::new(|_: &mut Board, cx| cx.announce_to(Reach::Handle(ABSENT), Told)),
            listen: Link::new(|_: &mut Board, cx| cx.keep_page()),
            listen_twice: Link::new(|_: &mut Board, cx| cx.keep_page()),
            around: Container::new(answer_view::Around {
                inside: Label::new(Constant("Inside")).with_markup_id().on_announce(heard),
            })
            .handle(around)
            .on_announce(heard),
            shelf: Container::new(answer_view::Shelf {
                books: board.books.iter().fold(RepeatingView::new(), |books, book| {
                    let label = Label::new(Constant(book.clone())).with_markup_id();
                    match book.as_str() {
                        "beta" => books.child(book.clone(), label.handle(BETA)),
                        "gamma" => books.child(book.clone(), label.handle(gamma)),
                        "omega" => books.child(book.clone(), label.handle(OMEGA)),
                        _ => books.child(book.clone(), label),
                    }
                }),
            })
            .handle(shelf),
            rows: ListView::new(Constant(vec![1_u32, 2]), |_key: u32| answer_view::Rows {
                hears: Label::new(Constant("Row")).handle(HEARS).on_announce(heard),
                tell_row: Link::new(|_: &mut Board, cx| cx.announce_to(Reach::Handle(HEARS), Told)),
            }),
        })
    }
}

/// The tester after a click on `link`.
async fn clicked(link: &str) -> Tester {
    let app = App::builder()
        .mount::<AnswerPage>("/")
        .ajax_request_listener(|cx: &mut AjaxAnswerContext<'_>| {
            cx.add(&ABSENT);
            cx.focus(&ABSENT);
            cx.add(&STATUS);
            match cx.path().as_str() {
                "listen" => cx.focus(&STATUS),
                "listen_twice" => cx.focus(&HEARS),
                _ => {}
            }
        })
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.get("/").await;
    tester.click(link).await;
    tester
}

/// The ids of the elements the answer updates.
fn updated(tester: &Tester) -> Vec<&str> {
    let answer = tester.ajax_answer().expect("an Ajax answer");
    answer.updates.iter().map(|update| update.id.as_str()).collect()
}

/// Where the answer puts the first component it updates: into an element, and before another.
fn placed(tester: &Tester) -> (&str, &str, Option<&str>) {
    let update = &tester.ajax_answer().expect("an Ajax answer").updates[0];
    let place = update.place.as_ref().expect("a place");
    (&update.id, &place.into, place.before.as_deref())
}

#[tokio::test]
async fn a_service_updates_and_focuses_by_a_handle() {
    let tester = clicked("service").await;

    assert_eq!(updated(&tester), ["bails-total", "bails-status"]);
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.focus.as_deref(), Some("bails-total"));
}

#[tokio::test]
async fn a_listener_of_every_answer_updates_and_focuses_by_a_handle_where_the_page_has_it() {
    let tester = clicked("listen").await;

    assert_eq!(updated(&tester), ["bails-status"]);
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.focus.as_deref(), Some("bails-status"));
}

#[tokio::test]
async fn a_listener_cannot_focus_two() {
    assert_eq!(clicked("listen_twice").await.status(), 500);
}

#[tokio::test]
async fn a_new_component_goes_into_and_before_those_the_handles_name() {
    let tester = clicked("append").await;
    assert_eq!(placed(&tester), ("bails-shelf:books:omega", "bails-shelf", None));

    let tester = clicked("shelve").await;
    assert_eq!(
        placed(&tester),
        ("bails-shelf:books:beta", "bails-shelf", Some("bails-shelf:books:gamma"))
    );

    assert_eq!(clicked("shelve_nowhere").await.status(), 500);
}

#[tokio::test]
async fn a_new_component_goes_into_and_before_those_below_the_one_named() {
    let tester = clicked("shelve_inside").await;
    assert_eq!(
        placed(&tester),
        (
            "bails-shelf:books:beta",
            "bails-shelf:books",
            Some("bails-shelf:books:gamma")
        )
    );

    let tester = clicked("append_inside").await;
    assert_eq!(placed(&tester), ("bails-shelf:books:omega", "bails-shelf", None));
    assert!(updated(&tester).contains(&"bails-total"));

    assert_eq!(clicked("shelve_inside_nowhere").await.status(), 500);
}

#[tokio::test]
async fn the_component_with_the_handle_hears_alone_or_with_those_inside_it() {
    assert_eq!(updated(&clicked("tell").await), ["bails-around", "bails-status"]);

    // The inner one renders within the outer one, and the status counts both.
    let tester = clicked("tell_within").await;
    assert_eq!(updated(&tester), ["bails-around", "bails-status"]);
    tester.assert_text("status", "2 heard");
}

#[tokio::test]
async fn of_several_rows_the_one_that_announces_hears() {
    let tester = clicked("rows:2:tell_row").await;

    assert_eq!(updated(&tester), ["bails-rows:2:hears", "bails-status"]);
}

#[tokio::test]
async fn an_announcement_to_a_handle_nothing_carries_fails_the_event() {
    assert_eq!(clicked("tell_nobody").await.status(), 500);
}
