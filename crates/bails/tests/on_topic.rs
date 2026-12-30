//! What a component does with the pushes of its topics: it renders itself again without an id asked for (#1877), its
//! handler may wait (#1878), and a push may leave out the page that sent it (#1879).

mod capture;

use std::sync::{Arc, Mutex};

use bails::push::{MemoryPushBus, PUSH_EVENT, Push, TopicOf};
use bails::{
    App, AppBuilder, Component, ComponentExt, Container, Label, Link, Mode, Page, PageContext, Result, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};
use tracing::{Metadata, field, span};

const NOTES: TopicOf<u32> = TopicOf::new("notes");
const WAITED: TopicOf<u32> = TopicOf::new("waited");

#[derive(Default, Serialize, Deserialize)]
struct Board {
    last: u32,
    waited: u32,
}

#[template("templates/on_topic.html")]
struct BoardView;

struct BoardPage;

impl Page for BoardPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board::default())
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(BoardView {
            notes: Container::new(board_view::Notes {
                last: Label::new(|board: &Board| board.last),
            })
            .on_topic(NOTES, |board: &mut Board, cx, note| {
                board.last = note;
                cx.add_self();
            }),
            waited: Container::new(board_view::Waited {
                last: Label::new(|board: &Board| board.waited),
            })
            .on_topic_async(WAITED, |board: &mut Board, cx, note| {
                Box::pin(async move {
                    tokio::task::yield_now().await;
                    board.waited = note * 2;
                    cx.add_self();
                })
            }),
            post: Link::new(|_: &mut Board, cx| {
                let push = Push::new().fire_of(NOTES, &7).expect("a number is JSON");
                cx.push_to_others(NOTES, push);
                cx.keep_page();
            }),
        })
    }
}

fn builder() -> AppBuilder {
    App::builder().mount::<BoardPage>("/board").mode(Mode::Development)
}

async fn opened(app: &App) -> Tester {
    let mut tester = Tester::new(app.clone());
    tester.start::<BoardPage>(()).await;
    tester
}

#[tokio::test]
async fn a_component_that_renders_itself_again_on_a_push_needs_no_id_of_its_own() {
    let app = builder().build();
    let mut tester = opened(&app).await;
    tester.connect().await;
    app.pusher().send(NOTES, Push::new().fire_of(NOTES, &3).unwrap());
    tester.receive().await;
    tester.assert_updated("notes").assert_text("notes:last", "3");
}

#[tokio::test]
async fn a_topic_s_handler_may_wait_and_data_of_another_type_are_refused() {
    let app = builder().build();
    let mut tester = opened(&app).await;
    tester.connect().await;
    app.pusher().send(WAITED, Push::new().fire_of(WAITED, &4).unwrap());
    tester.receive().await;
    tester.assert_updated("waited").assert_text("waited:last", "8");

    const TEXT: TopicOf<String> = TopicOf::new("waited");
    app.pusher()
        .send(WAITED, Push::new().fire_of(TEXT, &"four".to_owned()).unwrap());
    tester.receive().await;
    tester.assert_status(http::StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_push_to_the_others_reaches_every_page_but_the_one_that_sent_it_on_any_server() {
    let bus = Arc::new(MemoryPushBus::new());
    let server = || builder().secret([4; 32]).push_bus(Arc::clone(&bus)).build();
    let (one, two) = (server(), server());
    let (mut ana, mut bea, mut eva) = (opened(&one).await, opened(&one).await, opened(&two).await);
    for tester in [&mut ana, &mut bea, &mut eva] {
        tester.connect().await;
    }

    ana.click("post").await;

    for other in [&mut bea, &mut eva] {
        other.receive().await;
        other.assert_text("notes:last", "7");
    }
    ana.connect().await;
    ana.assert_no_push();

    // From outside a handler, by the page's key.
    let pages = one.pusher().connections(NOTES);
    let bea_s = pages.iter().map(|page| page.page_key().clone()).collect::<Vec<_>>();
    let push = Push::new().fire_of(NOTES, &9).unwrap();
    two.pusher().send_but(&bea_s[0], NOTES, push);
    ana.receive().await;
    ana.assert_text("notes:last", "9");
    bea.connect().await;
    bea.assert_no_push();
}

/// Keeps the warnings its thread logs.
#[derive(Clone, Default)]
struct Warnings(Arc<Mutex<Vec<String>>>);

struct Line(String);

impl field::Visit for Line {
    fn record_debug(&mut self, _field: &field::Field, value: &dyn std::fmt::Debug) {
        self.0.push_str(&format!("{value:?}"));
    }
}

impl tracing::Subscriber for Warnings {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        *metadata.level() == tracing::Level::WARN
    }

    fn new_span(&self, _span: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _span: &span::Id, _values: &span::Record<'_>) {}

    fn record_follows_from(&self, _span: &span::Id, _follows: &span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        let mut line = Line(String::new());
        event.record(&mut line);
        self.0.lock().unwrap().push(line.0);
    }

    fn enter(&self, _span: &span::Id) {}

    fn exit(&self, _span: &span::Id) {}
}

#[template("templates/on_topic_mistake.html")]
struct MistakeView;

struct MistakePage;

impl Page for MistakePage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(MistakeView {
            notes: Container::empty()
                .subscribe_to(NOTES)
                .on(PUSH_EVENT, |_: &mut (), _| unreachable!("it never runs")),
            own: Container::empty().on(PUSH_EVENT, |_: &mut (), _| {}),
        })
    }
}

#[tokio::test]
async fn development_warns_once_of_a_handler_of_the_push_event_that_never_runs() {
    let warnings = Warnings::default();
    let _guard = capture::set_default(warnings.clone());
    for (mode, logged) in [(Mode::Production, 0), (Mode::Development, 1), (Mode::Development, 1)] {
        let builder = App::builder().mount::<MistakePage>("/mistake").mode(mode);
        let mut tester = Tester::new(builder.build());
        tester.start::<MistakePage>(()).await;
        let warnings = warnings.0.lock().unwrap();
        let told = warnings.iter().filter(|line| line.contains("on_topic_async"));
        let told: Vec<&String> = told.collect();
        assert_eq!(told.len(), logged, "{told:?}");
        assert!(told.iter().all(|line| line.contains("`notes`")), "{told:?}");
    }
}
