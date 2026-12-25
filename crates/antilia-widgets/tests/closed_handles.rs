//! A handler names by its handle a component inside a dialog or a popover that is closed (#1714): the update is skipped
//! with the closed one's, as it is by the component's path.

use antilia_widgets::{Dialog, DialogState, Popover, PopoverOptions, PopoverState, WidgetsExt};
use bails::{App, Component, ComponentExt, Handle, Label, Link, Mode, Page, PageContext, Result, lens, template};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

#[template("templates/closed_handles.html")]
struct DeskView;

const EDIT: Handle = Handle::new();
const NAME: Handle = Handle::new();
const SURE: Handle = Handle::new();
const TIP: Handle = Handle::new();
const NOTE: Handle = Handle::new();
const SHARED: Handle = Handle::new();
const NOWHERE: Handle = Handle::new();

#[derive(Default, Serialize, Deserialize)]
struct Desk {
    open: bool,
    edit: DialogState,
    again: DialogState,
    tip: PopoverState,
    first: DialogState,
    second: DialogState,
}

/// What the page is started with.
#[derive(Serialize, Deserialize)]
struct Start {
    /// Whether the outer dialog is open.
    open: bool,
}

struct DeskPage;

impl Page for DeskPage {
    type Params = Start;
    type State = Desk;

    async fn init(Start { open }: Start, _cx: &PageContext<'_>) -> Result<Desk> {
        let state = || {
            if open {
                DialogState::shown()
            } else {
                DialogState::default()
            }
        };
        Ok(Desk {
            open,
            edit: state(),
            second: DialogState::shown(),
            ..Desk::default()
        })
    }

    fn build(_desk: &Desk) -> Box<dyn Component<Desk>> {
        let label = |handle| Label::new(|desk: &Desk| desk.open.to_string()).handle(handle);
        Box::new(DeskView {
            path: Link::new(|desk: &mut Desk, cx| {
                desk.edit.close(cx, "edit");
                cx.add_path("edit:name");
            }),
            handle: Link::new(|desk: &mut Desk, cx| {
                desk.edit.close(cx, &EDIT);
                cx.add(&EDIT);
                cx.add(&NAME);
            }),
            nested: Link::new(|_: &mut Desk, cx| {
                cx.add(&SURE);
                cx.add(&EDIT);
            }),
            popped: Link::new(|_: &mut Desk, cx| {
                cx.add(&TIP);
                cx.add(&NOTE);
            }),
            alone: Link::new(|_: &mut Desk, cx| cx.add(&SURE)),
            nowhere: Link::new(|_: &mut Desk, cx| {
                cx.add(&EDIT);
                cx.add(&NOWHERE);
            }),
            twin: Link::new(|_: &mut Desk, cx| cx.add(&SHARED)),
            edit: Dialog::new(lens!(Desk => edit))
                .with_children(desk_view::Edit {
                    name: label(NAME),
                    close: Link::new(|desk: &mut Desk, cx| {
                        desk.edit.close(cx, &EDIT);
                        cx.add(&NAME);
                    }),
                    again: Dialog::new(lens!(Desk => again))
                        .with_children(desk_view::edit::Again { sure: label(SURE) }),
                })
                .handle(EDIT),
            tip: Popover::new(lens!(Desk => tip), |_: &Desk| PopoverOptions::new())
                .with_children(desk_view::Tip { note: label(NOTE) })
                .handle(TIP),
            first: Dialog::new(lens!(Desk => first)).with_children(desk_view::First { shared: label(SHARED) }),
            second: Dialog::new(lens!(Desk => second)).with_children(desk_view::Second { shared: label(SHARED) }),
        })
    }
}

/// The page after a click on `link`, the outer dialog `open` or closed before.
async fn clicked(open: bool, link: &str) -> Tester {
    let app = App::builder()
        .widgets()
        .mount::<DeskPage>("/{open}")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.get(&format!("/{open}")).await;
    tester.click(link).await;
    tester
}

/// The ids of the elements the answer to a click on `link` updates.
async fn updated(open: bool, link: &str) -> Vec<String> {
    let tester = clicked(open, link).await;
    assert_eq!(tester.status(), StatusCode::OK, "{link}");
    let answer = tester.ajax_answer().expect("an Ajax answer");
    answer.updates.iter().map(|update| update.id.clone()).collect()
}

#[tokio::test]
async fn an_update_inside_a_dialog_the_answer_shows_closed_is_skipped_by_path_and_by_handle() {
    for open in [true, false] {
        for link in ["path", "handle"] {
            assert_eq!(updated(open, link).await, ["bails-edit"], "{link}, open: {open}");
        }
    }
    assert_eq!(updated(true, "edit:close").await, ["bails-edit"]);
}

#[tokio::test]
async fn an_update_inside_a_closed_dialog_of_another_dialog_is_skipped() {
    for open in [true, false] {
        assert_eq!(updated(open, "nested").await, ["bails-edit"], "open: {open}");
    }
}

#[tokio::test]
async fn an_update_inside_a_closed_popover_is_skipped() {
    assert_eq!(updated(false, "popped").await, ["bails-tip"]);
}

#[tokio::test]
async fn a_component_the_page_shows_is_meant_before_one_in_a_closed_dialog() {
    assert_eq!(updated(false, "twin").await, ["bails-second:shared"]);
}

#[tokio::test]
async fn an_update_of_a_closed_dialog_s_component_alone_and_of_a_handle_nothing_carries_are_errors() {
    for link in ["alone", "nowhere"] {
        let tester = clicked(true, link).await;
        assert_eq!(tester.status(), StatusCode::INTERNAL_SERVER_ERROR, "{link}");
    }
}

#[tokio::test]
async fn a_component_a_closed_dialog_holds_back_is_invisible() {
    let tester = clicked(false, "handle").await;
    tester
        .assert_invisible("first:shared")
        .assert_invisible("edit:again:sure")
        .assert_invisible("tip:note");
}

#[tokio::test]
#[should_panic(expected = "the page cannot have it: `first` has no `share`, only `shared`")]
async fn a_component_a_closed_dialog_does_not_have_is_not_invisible() {
    clicked(false, "handle").await.assert_invisible("first:share");
}
