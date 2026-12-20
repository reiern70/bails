//! The tabs that ask by themselves before they close (#1204): over changes the browser or the state says they have,
//! with a question of their own, and not when the server decides.

use antilia_widgets::tabs::{Closing, TabsAsking};
use antilia_widgets::{Tabs, WidgetTextsExt, WidgetsExt};
use bails::{
    App, Args, Component, ComponentExt, Container, EventContext, Mode, Page, PageContext, Result, Text, Texts, lens,
    template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const TEXTS: &str = "
letter = Letter <1>
notes = Notes
export = Export
report = Report
fixed = Fixed
notes-question = Close { $tab }? They are not kept.
";

const CONFIRM: &str = "tabs:-confirm";

#[template("templates/tabs_asking.html")]
struct AskingView;

#[derive(Serialize, Deserialize)]
struct Desk {
    chosen: String,
    open: Vec<String>,
    edited: Option<bool>,
    asking: TabsAsking,
}

struct DeskPage;

fn opened(desk: &Desk, key: &str) -> bool {
    desk.open.iter().any(|open| open == key)
}

fn close(desk: &mut Desk, _cx: &mut EventContext<'_>, key: &str) {
    desk.open.retain(|open| open != key);
}

impl Page for DeskPage {
    type Params = ();
    type State = Desk;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Desk> {
        Ok(Desk {
            chosen: String::new(),
            open: ["letter", "notes", "export", "report"].map(str::to_owned).to_vec(),
            edited: None,
            asking: TabsAsking::default(),
        })
    }

    fn build(_desk: &Desk) -> Box<dyn Component<Desk>> {
        Box::new(AskingView {
            tabs: Tabs::new("tab", lens!(Desk => chosen))
                .closing(|_: &Desk, key| key == "export", |_: &mut Desk, _, _: Closing<'_>| {})
                .closable(|_: &Desk, key| key != "fixed", lens!(Desk => asking), close)
                .closed(|_: &Desk, _| true, close)
                .question(|_: &Desk, key| {
                    (key == "notes").then(|| Text::new("notes-question").with_args(Args::new().with("tab", "Notes")))
                })
                .modified(|desk: &Desk, key| {
                    if key == "report" {
                        desk.edited.or(Some(true))
                    } else {
                        None
                    }
                })
                .with_children(asking_view::Tabs {
                    letter: Container::empty().visible_when(|desk: &Desk| opened(desk, "letter")),
                    notes: Container::empty().visible_when(|desk: &Desk| opened(desk, "notes")),
                    export: Container::empty().visible_when(|desk: &Desk| opened(desk, "export")),
                    report: Container::empty().visible_when(|desk: &Desk| opened(desk, "report")),
                    fixed: Container::empty(),
                }),
        })
    }
}

async fn desk() -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<DeskPage>("/desk")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<DeskPage>(()).await;
    tester
}

async fn closing(tester: &mut Tester, tab: &str, modified: &str) {
    tester
        .fire_with("tabs", "closing", &[("tab", tab), ("modified", modified)])
        .await;
    tester.assert_status(StatusCode::OK);
}

fn confirm(tester: &Tester) -> String {
    tester.element(CONFIRM).expect("the confirm").html().to_owned()
}

fn asks(tester: &Tester) -> bool {
    confirm(tester).contains("role=\"dialog\"")
}

fn lists(tester: &Tester, key: &str) -> bool {
    tester
        .element("tabs:-list")
        .expect("the list")
        .html()
        .contains(&format!("data-tab=\"{key}\""))
}

#[tokio::test]
async fn a_tab_with_changes_asks_before_it_closes_and_closes_once_confirmed() {
    let mut tester = desk().await;
    assert!(!asks(&tester));

    closing(&mut tester, "letter", "true").await;
    let asked = confirm(&tester);
    for part in [
        "antilia-tabs-confirm",
        "Close Letter &lt;1&gt;?",
        "The changes in Letter &lt;1&gt; are not saved. Close the tab and lose them?",
        "Keep it open",
        "Close and lose them",
    ] {
        assert!(asked.contains(part), "{part}: {asked}");
    }
    assert!(lists(&tester, "letter"));

    tester.click(&format!("{CONFIRM}:discard")).await;
    tester.assert_status(StatusCode::OK).assert_updated("tabs:-list");
    assert!(!asks(&tester) && !lists(&tester, "letter"));
}

#[tokio::test]
async fn a_tab_kept_stays_and_asks_again() {
    let mut tester = desk().await;
    closing(&mut tester, "letter", "true").await;

    tester.fire_with(CONFIRM, "close", &[]).await;
    tester.assert_status(StatusCode::OK).assert_not_updated("tabs:-list");
    assert!(!asks(&tester));

    assert!(lists(&tester, "letter"));
    closing(&mut tester, "letter", "true").await;
    assert!(asks(&tester));
}

#[tokio::test]
async fn a_tab_without_changes_closes_at_once() {
    let mut tester = desk().await;
    closing(&mut tester, "letter", "false").await;
    assert!(!asks(&tester) && !lists(&tester, "letter"));
}

#[tokio::test]
async fn a_tab_with_a_question_asks_it_without_changes_too() {
    for (modified, button) in [("false", ">Close<"), ("true", ">Close and lose them<")] {
        let mut tester = desk().await;
        closing(&mut tester, "notes", modified).await;
        let asked = confirm(&tester);
        assert!(
            asked.contains("Close Notes? They are not kept.") && asked.contains(button),
            "{asked}"
        );
    }
    let mut tester = desk().await;
    tester.fire_with("tabs", "close", &[("tab", "notes")]).await;
    tester.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn changes_the_state_tells_of_ask_whatever_the_browser_says() {
    let mut tester = desk().await;
    closing(&mut tester, "report", "false").await;
    assert!(asks(&tester));
}

#[tokio::test]
async fn a_tab_the_server_decides_about_or_that_does_not_close_never_asks() {
    let mut tester = desk().await;
    closing(&mut tester, "export", "true").await;
    assert!(!asks(&tester) && lists(&tester, "export"));

    tester
        .fire_with("tabs", "closing", &[("tab", "fixed"), ("modified", "true")])
        .await;
    tester.assert_status(StatusCode::NOT_FOUND);
}
