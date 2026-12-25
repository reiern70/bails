//! What the browser tells of itself (#186): a component that asks gets the event `client-info`, whose fields the
//! session keeps, checked, for every request after, a login too, until a logout; and the calls an answer makes before
//! its updates (`prepend`), a handler's and a listener's, before those it makes after them.

use bails::ajax::Call;
use bails::client_info::{CLIENT_INFO_EVENT, ClientInfo, Size};
use bails::{
    AjaxAnswerContext, App, Component, ComponentExt, Handle, Label, Link, Mode, Page, PageContext, Result, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};
use serde_json::json;

const COUNT: Handle = Handle::new();
const ZONE: Handle = Handle::new();

#[template("templates/client_info.html")]
struct ClientInfoView;

#[derive(Default, Serialize, Deserialize)]
struct Visit {
    zone: String,
    told: String,
    count: u32,
}

struct VisitPage;

impl Page for VisitPage {
    type Params = ();
    type State = Visit;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Visit> {
        // A page the browser loads reads what the session keeps.
        let told = cx
            .client_info()
            .map_or_else(|| "nothing".to_owned(), |client| summary(&client));
        Ok(Visit {
            told,
            ..Visit::default()
        })
    }

    fn build(_visit: &Visit) -> Box<dyn Component<Visit>> {
        Box::new(ClientInfoView {
            zone: Label::new(|visit: &Visit| visit.zone.clone())
                .on_client_info(|visit: &mut Visit, cx| {
                    visit.zone = cx.client_info().map(|client| summary(&client)).unwrap_or_default();
                    cx.add(&ZONE);
                })
                .handle(ZONE),
            told: Label::new(|visit: &Visit| visit.told.clone()),
            count: Label::new(|visit: &Visit| visit.count).handle(COUNT),
            save: Link::new(|visit: &mut Visit, cx| {
                visit.count += 1;
                cx.call("highlight", vec![json!("count")]);
                cx.prepend_call("remember", vec![json!(visit.count)]);
                cx.prepend_call("fade", vec![]);
                cx.add(&COUNT);
            }),
            login: Link::new(|_: &mut Visit, cx| cx.renew_session()),
            logout: Link::new(|_: &mut Visit, cx| cx.end_session()),
        })
    }
}

fn summary(client: &ClientInfo) -> String {
    format!(
        "{} {:?} {}",
        client.time_zone().unwrap_or("-"),
        client.utc_offset(),
        client.languages().join(",")
    )
}

fn call(name: &str, args: Vec<serde_json::Value>) -> Call {
    Call {
        name: name.into(),
        args,
    }
}

async fn started(app: App) -> Tester {
    let mut tester = Tester::new(app);
    tester.start::<VisitPage>(()).await;
    tester
}

fn app() -> App {
    App::builder()
        .mode(Mode::Development)
        .mount::<VisitPage>("/visit")
        .build()
}

const MADRID: &[(&str, &str)] = &[
    ("time-zone", "Europe/Madrid"),
    ("utc-offset", "120"),
    ("language", "es-ES"),
    ("language", "en"),
    ("screen-width", "390"),
    ("screen-height", "844"),
];

#[tokio::test]
async fn a_component_that_asks_has_the_event_client_info() {
    let tester = started(app()).await;

    assert!(
        tester
            .element("zone")
            .and_then(|zone| zone.attribute("data-bails-on-client-info").map(str::to_owned))
            .is_some_and(|url| url.ends_with(&format!("e=zone.{CLIENT_INFO_EVENT}"))),
        "{}",
        tester.html()
    );
    tester.assert_no_attribute("told", "data-bails-on-client-info");
}

#[tokio::test]
async fn the_session_keeps_what_the_browser_told_for_the_requests_after() {
    let mut tester = started(app()).await;
    tester.assert_text("told", "nothing");

    tester.fire_with("zone", CLIENT_INFO_EVENT, MADRID).await;
    tester
        .assert_updated("zone")
        .assert_text("zone", "Europe/Madrid Some(120) es-ES,en");

    // A page the browser opens anew reads it as it starts.
    tester.start::<VisitPage>(()).await;
    tester.assert_text("told", "Europe/Madrid Some(120) es-ES,en");

    // A login keeps it, under the session's new id.
    tester.click("login").await;
    tester.start::<VisitPage>(()).await;
    tester.assert_text("told", "Europe/Madrid Some(120) es-ES,en");

    // What the browser tells next takes its place, whole: what it no longer sends is gone.
    tester
        .fire_with("zone", CLIENT_INFO_EVENT, &[("time-zone", "Asia/Tokyo")])
        .await;
    tester.assert_text("zone", "Asia/Tokyo None");

    // A logout drops it.
    tester.click("logout").await;
    tester.start::<VisitPage>(()).await;
    tester.assert_text("told", "nothing");
}

#[tokio::test]
async fn what_does_not_fit_is_left_out_and_the_rest_kept() {
    let mut tester = started(app()).await;

    tester
        .fire_with(
            "zone",
            CLIENT_INFO_EVENT,
            &[
                ("time-zone", "<script>alert(1)</script>"),
                ("utc-offset", "99999"),
                ("language", "x".repeat(36).as_str()),
                ("language", "fr"),
            ],
        )
        .await;

    tester.assert_text("zone", "- None fr");
}

#[test]
fn what_the_browser_told_reads_typed() {
    let mut fields = bails::Params::new();
    for (name, value) in MADRID {
        fields.push(*name, *value);
    }

    let client = ClientInfo::from_fields(&fields);

    assert_eq!(
        client.screen(),
        Some(Size {
            width: 390,
            height: 844
        })
    );
    assert_eq!(client.window(), None);
    assert_eq!(client.dark(), None);
}

#[tokio::test]
async fn the_calls_of_prepend_come_before_the_updates_a_listeners_after_the_handlers() {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<VisitPage>("/visit")
        .ajax_request_listener(|cx: &mut AjaxAnswerContext<'_>| {
            cx.prepend_call("listened", vec![]);
            cx.call("after", vec![]);
        })
        .build();
    let mut tester = started(app).await;

    tester.click("save").await;

    tester.assert_updated("count").assert_text("count", "1");
    assert_eq!(
        tester.prepended(),
        [
            call("remember", vec![json!(1)]),
            call("fade", vec![]),
            call("listened", vec![])
        ]
    );
    assert_eq!(
        tester.calls(),
        [call("highlight", vec![json!("count")]), call("after", vec![])]
    );
    let answer = serde_json::to_value(tester.ajax_answer().expect("an Ajax answer")).unwrap();
    assert_eq!(answer["prepend"][0], json!({ "name": "remember", "args": [1] }));
}

#[tokio::test]
async fn without_the_client_the_calls_of_prepend_are_not_made() {
    let mut tester = started(app()).await;
    tester.set_javascript(false);

    tester.click("save").await;

    tester.assert_text("count", "1");
    assert!(tester.prepended().is_empty());
}
