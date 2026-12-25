//! The tabs the server adds, inserts, renames, loads and closes while the page is open (#409), driven with the tester
//! (#8): tabs listed from the state, a list's rows each a tab, with titles from the state; a tab inserted at its place,
//! its panel put among the others and the list of tabs written again, the other panels left as the browser has them; a title written again with the list alone; panels loaded with the page, once and kept, or anew
//! each time; and tabs whose closing the server decides: closed, refused, or asked about and closed later.

#[allow(dead_code)]
mod markup_contract;

use antilia_widgets::tabs::{Closing, Loading, TabsAt};
use antilia_widgets::{Tabs, WidgetTextsExt, WidgetsExt};
use bails::ajax::Place;
use bails::{
    App, Component, ComponentExt, Container, EventContext, Handle, Label, Link, ListView, Mode, Page, PageContext,
    Result, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const SAID: Handle = Handle::new();

const TEXTS: &str = "
welcome = Welcome
profile = Profile
alerts = Alerts
privacy = Privacy
security = Security
letter = Letter
export = Export
notes = Notes
summary = Summary
report = Report
live = Live
";

const SETTINGS: Handle = Handle::new();

/// What no component carries.
const ABSENT: Handle = Handle::new();

#[template("templates/tabs_desk.html")]
struct DeskView;

/// The page's parameters: what it breaks, if anything.
#[derive(Default, Serialize, Deserialize)]
struct Broken {
    broken: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Document {
    key: String,
    name: String,
}

#[derive(Serialize, Deserialize)]
struct Desk {
    broken: String,
    document: String,
    documents: Vec<Document>,
    untitled: u32,
    section: String,
    sections: Vec<String>,
    alerts: u32,
    draft: String,
    drafts: Vec<String>,
    exporting: bool,
    asked: String,
    said: String,
    report: String,
    loaded: Vec<String>,
}

struct DeskPage;

impl Page for DeskPage {
    type Params = Broken;
    type State = Desk;

    async fn init(params: Broken, _cx: &PageContext<'_>) -> Result<Desk> {
        let broken = params.broken.unwrap_or_default();
        let mut documents = vec![document("notes"), document("todo")];
        match broken.as_str() {
            "twice" => documents.push(document("welcome")),
            "own" => documents.push(document("-list")),
            _ => {}
        }
        Ok(Desk {
            broken,
            document: String::new(),
            documents,
            untitled: 0,
            section: String::new(),
            sections: ["profile", "alerts", "privacy"].map(str::to_owned).to_vec(),
            alerts: 0,
            draft: String::new(),
            drafts: ["letter", "export", "notes"].map(str::to_owned).to_vec(),
            exporting: true,
            asked: String::new(),
            said: String::new(),
            report: String::new(),
            loaded: Vec::new(),
        })
    }

    fn build(desk: &Desk) -> Box<dyn Component<Desk>> {
        let reports = Tabs::new("report", lens!(Desk => report))
            .loading("report", Loading::Once)
            .loading("live", Loading::EachTime);
        let reports = if desk.broken == "once" {
            reports
        } else {
            reports.loaded(lens!(Desk => loaded))
        };
        Box::new(DeskView {
            docs: Tabs::new("doc", lens!(Desk => document))
                .listed("document")
                .title(|desk: &Desk, key| {
                    desk.documents
                        .iter()
                        .find(|document| document.key == key)
                        .map(|document| document.name.clone())
                })
                .with_children(desk_view::Docs {
                    welcome: Container::empty(),
                    document: ListView::new(
                        |desk: &Desk| {
                            desk.documents
                                .iter()
                                .map(|document| document.key.clone())
                                .collect::<Vec<_>>()
                        },
                        |key: String| desk_view::docs::Document {
                            name: Label::new(move |desk: &Desk| {
                                desk.documents
                                    .iter()
                                    .find(|document| document.key == key)
                                    .map(|document| document.name.clone())
                                    .unwrap_or_default()
                            }),
                        },
                    ),
                }),
            settings: Tabs::new("section", lens!(Desk => section))
                .listed("section")
                .title(|desk: &Desk, key| {
                    (key == "alerts" && desk.alerts > 0).then(|| format!("Alerts ({})", desk.alerts))
                })
                .with_children(desk_view::Settings {
                    section: ListView::new(
                        |desk: &Desk| desk.sections.clone(),
                        |key: String| desk_view::settings::Section {
                            text: Label::new(move |_: &Desk| format!("The {key}")),
                        },
                    ),
                })
                .handle(SETTINGS),
            drafts: Tabs::new("draft", lens!(Desk => draft))
                .closing(|_: &Desk, key| key != "notes", closing)
                .with_children(desk_view::Drafts {
                    letter: Container::empty().visible_when(|desk: &Desk| drafted(desk, "letter")),
                    export: Container::new(desk_view::drafts::Export {
                        state: Label::new(|desk: &Desk| if desk.exporting { "busy" } else { "idle" }),
                    })
                    .visible_when(|desk: &Desk| drafted(desk, "export")),
                    notes: Container::empty(),
                }),
            reports: reports.with_children(desk_view::Reports {
                summary: Container::new(desk_view::reports::Summary {
                    seen: Label::new(|_: &Desk| "the summary"),
                }),
                report: Container::new(desk_view::reports::Report {
                    seen: Label::new(|_: &Desk| "the report"),
                }),
                live: Container::new(desk_view::reports::Live {
                    seen: Label::new(|_: &Desk| "live"),
                }),
            }),
            open: Link::new(|desk: &mut Desk, cx| {
                desk.untitled += 1;
                let key = format!("untitled-{}", desk.untitled);
                desk.documents.push(Document {
                    key: key.clone(),
                    name: format!("{key}.txt"),
                });
                desk.document.clone_from(&key);
                TabsAt::new("docs").insert(cx, &key, None);
            }),
            add_security: Link::new(|desk: &mut Desk, cx| {
                desk.sections.insert(1, "security".into());
                TabsAt::new(&SETTINGS).insert(cx, "security", Some("alerts"));
            }),
            alert: Link::new(|desk: &mut Desk, cx| {
                desk.alerts += 1;
                TabsAt::new(&SETTINGS).update_list(cx);
            }),
            discard: Link::new(|desk: &mut Desk, cx| {
                let asked = std::mem::take(&mut desk.asked);
                desk.drafts.retain(|draft| *draft != asked);
                TabsAt::new("drafts").remove(cx, &asked);
            }),
            nowhere: Link::new(|_: &mut Desk, cx| TabsAt::new(&ABSENT).update_list(cx)),
            malformed: Link::new(|_: &mut Desk, cx| TabsAt::new(&SETTINGS).remove(cx, "alerts:text")),
            said: Label::new(|desk: &Desk| desk.said.clone()).handle(SAID),
        })
    }
}

fn document(key: &str) -> Document {
    Document {
        key: key.to_owned(),
        name: format!("{key}.txt"),
    }
}

fn drafted(desk: &Desk, key: &str) -> bool {
    desk.drafts.iter().any(|draft| draft == key)
}

/// The drafts' closing: the export refuses while it runs, a draft with changes is asked about, the others close.
fn closing(desk: &mut Desk, cx: &mut EventContext<'_>, closing: Closing<'_>) {
    if closing.tab == "export" && desk.exporting {
        desk.said = "The export runs".into();
    } else if closing.modified {
        desk.asked = closing.tab.to_owned();
        desk.said = format!("Discard the changes of {}?", closing.tab);
    } else {
        desk.drafts.retain(|draft| draft != closing.tab);
        desk.said = format!("Closed {}", closing.tab);
    }
    cx.add(&SAID);
}

async fn desk(broken: Option<&str>) -> Tester {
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
    tester
        .start::<DeskPage>(Broken {
            broken: broken.map(str::to_owned),
        })
        .await;
    tester
}

/// The HTML of the component at `path` on the current page.
fn html(tester: &Tester, path: &str) -> String {
    tester
        .element(path)
        .unwrap_or_else(|| panic!("the page shows `{path}`"))
        .html()
        .to_owned()
}

/// The keys of the tabs of the list of tabs at `path`, in their order.
fn keys(tester: &Tester, path: &str) -> Vec<String> {
    let list = html(tester, path);
    let tabs = &list[..list.find("antilia-tabs-overflow").expect("the list ends with the menu")];
    tabs.split("role=\"presentation\" data-tab=\"")
        .skip(1)
        .map(|rest| rest[..rest.find('"').expect("the key ends")].to_owned())
        .collect()
}

/// Where the last Ajax answer puts the element `id` the page lacks.
fn place(tester: &Tester, id: &str) -> Option<Place> {
    tester
        .ajax_answer()
        .expect("an Ajax answer")
        .updates
        .iter()
        .find(|update| update.id == id)
        .unwrap_or_else(|| panic!("the answer updates `{id}`"))
        .place
        .clone()
}

/// Checks that the last Ajax answer takes the panel at `path` out of the page, and leaves nothing in its place.
#[track_caller]
fn assert_removed(tester: &Tester, path: &str) {
    let id = format!("bails-{path}");
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.removals, [id.as_str()]);
    assert!(answer.updates.iter().all(|update| update.id != id));
    assert!(
        !tester.html().contains(&format!("id=\"{id}\"")),
        "the page has `{path}`"
    );
}

#[tokio::test]
async fn a_list_s_rows_are_tabs_in_its_place_with_titles_from_the_state() {
    let tester = desk(None).await;

    tester.assert_status(StatusCode::OK);
    assert_eq!(keys(&tester, "docs:-list"), ["welcome", "notes", "todo"]);
    let list = html(&tester, "docs:-list");
    for title in ["Welcome", "notes.txt", "todo.txt"] {
        assert!(
            list.contains(&format!("<span class=\"antilia-tab-title\">{title}</span>")),
            "{list}"
        );
    }
    tester
        .assert_text("docs:notes:name", "notes.txt")
        .assert_text("docs:todo:name", "todo.txt")
        .assert_attribute("docs:todo", "data-tab", "todo")
        .assert_attribute("docs:todo", "aria-labelledby", "bails-docs-tab-todo")
        .assert_attribute("docs:todo", "id", "bails-docs:todo");
    assert!(list.contains("href=\"/desk?doc=todo"), "{list}");
    assert!(
        list.contains("id=\"bails-docs:-list.todo\""),
        "each tab has an id: {list}"
    );
    assert!(tester.element("docs:document").is_none(), "the list is its rows");
    assert_eq!(keys(&tester, "settings:-list"), ["profile", "alerts", "privacy"]);
    tester.assert_text("settings:alerts:text", "The alerts");
}

#[tokio::test]
async fn a_tab_the_server_adds_is_inserted_at_its_place_with_the_list_written_again() {
    let mut tester = desk(None).await;

    tester.click("open").await;

    tester.assert_status(StatusCode::OK);
    assert!(tester.prepended().is_empty());
    assert_eq!(
        place(&tester, "bails-docs:untitled-1"),
        Some(Place {
            into: "bails-docs:-panels".into(),
            before: None
        })
    );
    tester
        .assert_updated("docs:untitled-1")
        .assert_text("docs:untitled-1:name", "untitled-1.txt")
        .assert_no_attribute("docs:untitled-1", "hidden")
        .assert_updated("docs:-list")
        .assert_not_updated("docs")
        .assert_not_updated("docs:notes")
        .assert_not_updated("docs:todo")
        .assert_not_updated("docs:welcome");
    assert_eq!(keys(&tester, "docs:-list"), ["welcome", "notes", "todo", "untitled-1"]);
    let list = html(&tester, "docs:-list");
    assert!(
        list.contains("data-tab=\"untitled-1\" data-selected"),
        "the tab added is chosen: {list}"
    );
    assert!(list.contains(">untitled-1.txt</span>"), "{list}");

    tester.click("add_security").await;

    assert_eq!(
        place(&tester, "bails-settings:security"),
        Some(Place {
            into: "bails-settings:-panels".into(),
            before: Some("bails-settings:alerts".into())
        })
    );
    tester
        .assert_updated("settings:-list")
        .assert_updated("settings:security")
        .assert_not_updated("settings:profile")
        .assert_text("settings:security:text", "The security");
    assert_eq!(
        keys(&tester, "settings:-list"),
        ["profile", "security", "alerts", "privacy"]
    );
    let panels = html(&tester, "settings");
    let order: Vec<usize> = ["profile", "security", "alerts", "privacy"]
        .iter()
        .map(|key| {
            panels
                .find(&format!("id=\"bails-settings:{key}\""))
                .expect("the panel is there")
        })
        .collect();
    assert!(order.is_sorted(), "the panel goes before the next tab's: {panels}");
}

#[tokio::test]
async fn a_title_from_the_state_is_written_again_with_the_list_alone() {
    let mut tester = desk(None).await;

    tester.click("alert").await.click("alert").await;

    tester
        .assert_updated("settings:-list")
        .assert_not_updated("settings")
        .assert_not_updated("settings:alerts");
    assert!(tester.prepended().is_empty());
    let list = html(&tester, "settings:-list");
    assert!(
        list.contains("<span class=\"antilia-tab-title\">Alerts (2)</span>"),
        "{list}"
    );
    let entries = &list[list.find("antilia-tabs-overflow").expect("the menu")..];
    assert!(
        entries.contains("<span class=\"antilia-menu-label\">Alerts (2)</span>"),
        "{entries}"
    );
}

#[tokio::test]
async fn tabs_nothing_carries_and_a_malformed_key_fail_the_event() {
    for link in ["nowhere", "malformed"] {
        let mut tester = desk(None).await;
        tester.click(link).await;
        tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    }
}

#[tokio::test]
async fn panels_load_with_the_page_once_and_kept_or_anew_each_time() {
    let mut tester = desk(None).await;

    tester.assert_text("reports:summary:seen", "the summary");
    for key in ["report", "live"] {
        let panel = html(&tester, &format!("reports:{key}"));
        assert!(panel.contains("data-load"), "{panel}");
        assert!(tester.element(&format!("reports:{key}:seen")).is_none());
    }

    tester
        .fire_with("reports", "select", &[("tab", "report"), ("from", "summary")])
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_updated("reports:report")
        .assert_not_updated("reports:summary")
        .assert_text("reports:report:seen", "the report");

    tester.fire_with("reports", "select", &[("tab", "live")]).await;
    tester
        .assert_updated("reports:live")
        .assert_not_updated("reports:report")
        .assert_text("reports:live:seen", "live");

    tester.fire_with("reports", "select", &[("tab", "summary")]).await;
    tester
        .assert_updated("reports:live")
        .assert_not_updated("reports:report")
        .assert_not_updated("reports:summary");
    assert!(
        tester.element("reports:live:seen").is_none(),
        "the panel loaded each time is emptied"
    );

    tester.fire_with("reports", "select", &[("tab", "report")]).await;
    tester
        .assert_not_updated("reports:report")
        .assert_text("reports:report:seen", "the report");

    tester.fire_with("reports", "select", &[("tab", "live")]).await;
    tester
        .assert_updated("reports:live")
        .assert_text("reports:live:seen", "live");
    tester.reload().await;
    tester
        .assert_text("reports:report:seen", "the report")
        .assert_text("reports:live:seen", "live");
    assert!(tester.element("reports:summary:seen").is_some());
}

#[tokio::test]
async fn tabs_the_server_closes_have_a_button_that_asks_it() {
    let tester = desk(None).await;
    let contract = markup_contract::contract("tabs");

    let drafts = html(&tester, "drafts");
    assert!(drafts.contains("data-bails-on-closing=\"/desk?"), "{drafts}");
    for (key, title) in [("letter", "Letter"), ("export", "Export")] {
        assert!(
            drafts.contains(&format!("data-tab=\"{key}\""))
                && drafts.contains(&format!("aria-label=\"Close {title}\"")),
            "{drafts}"
        );
    }
    assert_eq!(drafts.matches("data-close-on-request").count(), 2, "{drafts}");
    assert_eq!(
        drafts.matches("class=\"antilia-tab-close\" title=\"Close\"").count(),
        2,
        "{drafts}"
    );
    assert!(!drafts.contains("aria-label=\"Close Notes\""), "{drafts}");
    assert_eq!(
        markup_contract::parts(
            &contract,
            &[
                "tab-chosen",
                "tab-other",
                "close-chosen",
                "close-other",
                "mark",
                "entry-mark"
            ],
            &drafts,
            "[data-antilia-tabs]"
        ),
        Vec::<String>::new()
    );
    let mark = r#"role="img" title="Changes not saved" aria-label="Changes not saved" hidden=""></span>"#;
    assert_eq!(
        drafts
            .matches(&format!(r#"<span class="antilia-tab-mark" {mark}</a>"#))
            .count(),
        2,
        "a tab that closes has the mark the module shows while its panel has changes: {drafts}"
    );
    assert_eq!(
        drafts
            .matches(&format!(r#"<span class="antilia-tabs-overflow-mark" {mark}</a>"#))
            .count(),
        2,
        "{drafts}"
    );
    let docs = html(&tester, "docs");
    assert!(
        !docs.contains("data-bails-on-closing") && !docs.contains("antilia-tab-close") && !docs.contains("-mark"),
        "{docs}"
    );
}

#[tokio::test]
async fn the_server_closes_a_tab_refuses_or_asks_and_closes_it_later() {
    let mut tester = desk(None).await;

    tester
        .fire_with("drafts", "closing", &[("tab", "export"), ("modified", "false")])
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("said", "The export runs")
        .assert_not_updated("drafts:-list")
        .assert_not_updated("drafts:export");
    assert_eq!(keys(&tester, "drafts:-list"), ["letter", "export", "notes"]);

    tester
        .fire_with("drafts", "closing", &[("tab", "letter"), ("modified", "true")])
        .await;
    tester
        .assert_text("said", "Discard the changes of letter?")
        .assert_not_updated("drafts:-list");

    tester.click("discard").await;
    tester.assert_updated("drafts:-list");
    assert_removed(&tester, "drafts:letter");
    assert_eq!(keys(&tester, "drafts:-list"), ["export", "notes"]);

    tester.fire_with("drafts", "select", &[("tab", "letter")]).await;
    tester.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_tab_closed_by_the_server_leaves_the_page() {
    let mut tester = desk(None).await;

    tester
        .fire_with("drafts", "closing", &[("tab", "letter"), ("modified", "false")])
        .await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text("said", "Closed letter");
    tester.assert_updated("drafts:-list");
    assert_removed(&tester, "drafts:letter");
    assert_eq!(keys(&tester, "drafts:-list"), ["export", "notes"]);
}

#[tokio::test]
async fn the_server_closes_no_tab_it_does_not_close() {
    for (tab, status) in [
        ("notes", StatusCode::NOT_FOUND),
        ("nothing", StatusCode::NOT_FOUND),
        ("", StatusCode::NOT_FOUND),
    ] {
        let mut tester = desk(None).await;
        tester
            .fire_with("drafts", "closing", &[("tab", tab), ("modified", "false")])
            .await;
        tester.assert_status(status);
    }
    let mut tester = desk(None).await;
    tester.fire_with("drafts", "closing", &[("modified", "false")]).await;
    tester.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn tabs_refuse_to_render_two_tabs_of_a_key_a_key_of_their_own_or_a_tab_loaded_once_without_a_place() {
    for (broken, problem) in [
        ("twice", "the tabs have two tabs `welcome`"),
        (
            "own",
            "the tabs keep the keys that begin with `-`, as `-list`, for their own",
        ),
        (
            "once",
            "the tab `report` is loaded once, but the tabs keep no keys of the tabs loaded",
        ),
    ] {
        let tester = desk(Some(broken)).await;
        tester
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
            .assert_contains(problem);
    }
}
