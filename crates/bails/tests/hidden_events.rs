//! An event of a component that was hidden since the page was shown runs nothing, and brings the page as it is now, in
//! place of a bare `403` (#1851).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use bails::access::{AccessContext, AccessRule, Shown};
use bails::{
    App, Component, ComponentExt, Container, DataPage, EventContext, Form, Label, Link, Loaded, Mode, PageContext,
    Result, template,
};
use bails_test::{StatusCode, Tester};

/// Whether the room is open and whether its moderators may act, and the handlers run.
#[derive(Clone, Default)]
struct Room(Arc<(AtomicBool, AtomicBool, AtomicU32)>);

#[template("templates/hidden_events.html")]
struct RoomView;

type View = Loaded<(), bool>;

struct RoomPage;

fn ran(cx: &EventContext<'_>) {
    cx.extension::<Room>().unwrap().0.2.fetch_add(1, Ordering::Relaxed);
}

impl DataPage for RoomPage {
    type Params = ();
    type State = ();
    type Data = bool;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    async fn load(_state: &(), cx: &PageContext<'_>) -> Result<bool> {
        Ok(cx.extension::<Room>().unwrap().0.0.load(Ordering::Relaxed))
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(RoomView {
            form: Form::new(())
                .on_submit(|_: &mut View, cx| ran(cx))
                .visible_when(|page: &View| *page.data()),
            tools: Container::new(room_view::Tools {
                clear: Link::new(|_: &mut View, cx| ran(cx)),
            })
            .visible_when(|page: &View| *page.data()),
            ban: Link::new(|_: &mut View, cx| ran(cx)).needs(Moderates),
            closed: Label::new(|_: &View| "The room is closed").visible_when(|page: &View| !*page.data()),
        })
    }
}

#[derive(Clone, PartialEq)]
struct Moderates;

struct Rule;

impl AccessRule for Rule {
    type Need = Moderates;

    fn component(&self, _need: &Moderates, cx: &AccessContext<'_>) -> Shown {
        match cx.extension::<Room>().unwrap().0.1.load(Ordering::Relaxed) {
            true => Shown::Visible,
            false => Shown::Hidden,
        }
    }
}

async fn opened(javascript: bool) -> (Tester, Room) {
    let room = Room::default();
    room.0.0.store(true, Ordering::Relaxed);
    room.0.1.store(true, Ordering::Relaxed);
    let app = App::builder()
        .mount::<RoomPage>("/room")
        .access_rule(Rule)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app).with_extension(room.clone());
    tester.set_javascript(javascript);
    tester.start::<RoomPage>(()).await;
    (tester, room)
}

#[tokio::test]
async fn an_event_of_a_component_hidden_since_brings_the_page_as_it_is_now() {
    for javascript in [true, false] {
        let (mut tester, room) = opened(javascript).await;
        room.0.0.store(false, Ordering::Relaxed);
        tester.form("form").submit().await;
        tester
            .assert_status(StatusCode::OK)
            .assert_text("closed", "The room is closed")
            .assert_invisible("form");

        let (mut tester, second) = opened(javascript).await;
        second.0.0.store(false, Ordering::Relaxed);
        tester.click("tools:clear").await;
        tester.assert_status(StatusCode::OK).assert_visible("closed");
        assert_eq!(
            (room.0.2.load(Ordering::Relaxed), second.0.2.load(Ordering::Relaxed)),
            (0, 0)
        );
    }
}

#[tokio::test]
async fn an_event_the_access_rule_refuses_is_still_forbidden() {
    let (mut tester, room) = opened(true).await;
    room.0.1.store(false, Ordering::Relaxed);
    tester.click("ban").await;
    tester.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(room.0.2.load(Ordering::Relaxed), 0);
}
