//! The desktop (#418): what the server writes for the module, what the browser sends kept in the page state, the
//! windows the launcher opens and closes, and what the server refuses.

use antilia_widgets::desktop::{DesktopAt, DesktopPane, LaunchedWindow};
use antilia_widgets::{Desktop, DesktopState, DesktopWindow, TaskbarSide, WidgetTextsExt};
use bails::lifecycle::{ComponentInfo, ConfigureListener, Configuring};
use bails::text::Texts;
use bails::{
    App, AppBuilder, Component, ComponentExt, Container, Handle, Label, ListView, Mode, Page, PageContext, Result,
    lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const DESKTOP_USERS: Handle = Handle::new();
const TOLD: Handle = Handle::new();

const DESKTOP: Handle = Handle::new();

/// What no component carries.
const ABSENT: Handle = Handle::new();

#[template("templates/desktop.html")]
struct OfficeView;

#[derive(Default, Serialize, Deserialize)]
struct Office {
    desktop: DesktopState,
    heard: u32,
    counted: u32,
    named: bool,
}

struct OfficePage;

impl Page for OfficePage {
    type Params = ();
    type State = Office;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Office> {
        let mut desktop = DesktopState::default();
        desktop.name_default_pane("Work");
        desktop.add_pane("Play");
        Ok(Office {
            desktop,
            ..Office::default()
        })
    }

    fn build(_office: &Office) -> Box<dyn Component<Office>> {
        Box::new(OfficeView {
            desktop: Desktop::new(lens!(Office => desktop))
                .window(
                    DesktopWindow::new("notes")
                        .title("notes-title")
                        .at(16, 24)
                        .size(360, 240)
                        .min_size(200, 120)
                        .closable(true),
                )
                .window(
                    DesktopWindow::new("users")
                        .at(56, 56)
                        .size(500, 300)
                        .pane("1")
                        .asks(false),
                )
                .window(
                    DesktopWindow::new("help")
                        .minimized(true)
                        .closable(true)
                        .foldable(false),
                )
                .kind(DesktopWindow::new("note").title("note-title").size(300, 200))
                .launched("opened")
                .title(|office: &Office, key| {
                    (office.named && matches!(key, "users" | "note-1")).then(|| format!("<{key}> & co"))
                })
                .on_change(|office: &mut Office, cx| {
                    office.heard += 1;
                    cx.add(&TOLD);
                })
                .with_children(office_view::Desktop {
                    notes: Container::empty(),
                    users: Container::new(office_view::desktop::Users {
                        count: Label::new(|office: &Office| office.counted.to_string()),
                    })
                    .handle(DESKTOP_USERS),
                    help: Container::empty(),
                    opened: ListView::new(
                        |office: &Office| {
                            office
                                .desktop
                                .launched
                                .iter()
                                .map(|launched| launched.key.clone())
                                .collect::<Vec<_>>()
                        },
                        |key: String| office_view::desktop::Opened {
                            what: Label::new(move |_: &Office| format!("note {key}")),
                        },
                    ),
                })
                .handle(DESKTOP),
            told: Label::new(|office: &Office| {
                let desktop = &office.desktop;
                let windows: Vec<String> = desktop
                    .windows
                    .iter()
                    .map(|window| {
                        format!(
                            "{} {:?},{:?} {:?}x{:?}{}{}{}{} in {}",
                            window.key,
                            window.x,
                            window.y,
                            window.width,
                            window.height,
                            if window.minimized { " minimized" } else { "" },
                            if window.maximized { " maximized" } else { "" },
                            if window.folded { " folded" } else { "" },
                            if window.closed { " closed" } else { "" },
                            window.pane
                        )
                    })
                    .collect();
                format!(
                    "heard {}; taskbar {}; expanded {}; pane {}; front {}; panes {}; windows {}",
                    office.heard,
                    desktop.taskbar.name(),
                    desktop.expanded,
                    desktop.shown_pane(),
                    desktop.front.as_deref().unwrap_or("-"),
                    desktop
                        .panes()
                        .iter()
                        .map(|pane| format!("{}={}", pane.id, pane.name.as_deref().unwrap_or("-")))
                        .collect::<Vec<_>>()
                        .join(","),
                    windows.join("; ")
                )
            })
            .handle(TOLD),
            name: Container::empty().on("click", |office: &mut Office, cx| {
                office.named = true;
                DesktopAt::new("desktop").retitle(cx, "users");
                DesktopAt::new(&DESKTOP).retitle(cx, "note-1");
            }),
            open: Container::empty().on("click", |office: &mut Office, cx| {
                DesktopAt::new(&DESKTOP).activate(cx, &mut office.desktop, "help");
            }),
            retitle_nowhere: Container::empty().on("click", |_: &mut Office, cx| {
                DesktopAt::new(&ABSENT).retitle(cx, "users");
            }),
            activate_nowhere: Container::empty().on("click", |office: &mut Office, cx| {
                DesktopAt::new(&ABSENT).activate(cx, &mut office.desktop, "help");
            }),
            close_note: Container::empty().on("click", |office: &mut Office, cx| {
                DesktopAt::new(&DESKTOP).close(cx, &mut office.desktop, "note-1");
            }),
            close_users: Container::empty().on("click", |office: &mut Office, cx| {
                DesktopAt::new("desktop").close(cx, &mut office.desktop, "users");
            }),
            close_nowhere: Container::empty().on("click", |office: &mut Office, cx| {
                DesktopAt::new(&ABSENT).close(cx, &mut office.desktop, "help");
            }),
            again: Container::empty().on("click", |office: &mut Office, cx| {
                office.counted += 1;
                cx.add(&DESKTOP_USERS);
            }),
        })
    }
}

/// Hides the window `help`, and the first the launcher opens (#1622).
struct Hides;

impl ConfigureListener for Hides {
    fn configuring(&self, component: &ComponentInfo<'_>, step: &mut Configuring<'_>) {
        if matches!(component.path().as_str(), "desktop:help" | "desktop:note-1") {
            step.hide();
        }
    }
}

fn tester() -> Tester {
    tester_of(App::builder())
}

fn tester_of(app: AppBuilder) -> Tester {
    let texts = Texts::builder()
        .add(
            "en",
            "notes-title = Notes\nusers = Users\nhelp = Help\nnote-title = A note\nopened = Opened",
        )
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = app
        .mount::<OfficePage>("/office")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

async fn page() -> Tester {
    let mut tester = tester();
    tester.start::<OfficePage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn written(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the element is there").html().to_owned()
}

fn told(tester: &Tester) -> String {
    tester.element("told").expect("told is there").text().to_owned()
}

fn has(html: &str, parts: &[&str]) {
    for part in parts {
        assert!(html.contains(part), "{part} in {html}");
    }
}

const WINDOWS: &str = r#"[
    {"key":"users","x":10,"y":20,"width":400,"height":250,"pane":"1"},
    {"key":"help","x":null,"y":null,"width":null,"height":null,"minimized":true,"closed":true,"pane":"0"},
    {"key":"notes","x":120,"y":80,"width":300,"height":200,"folded":true,"pane":"0"}
]"#;

#[tokio::test]
async fn a_desktop_nothing_carries_fails_the_event() {
    for button in ["retitle_nowhere", "activate_nowhere", "close_nowhere"] {
        let mut tester = page().await;
        tester.fire(button, "click").await;
        tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    }
}

#[tokio::test]
async fn the_desktop_writes_its_windows_taskbar_and_dialogs_for_the_module() {
    let tester = page().await;
    let html = tester.html().to_owned();
    has(
        &html,
        &[
            r#"class="office antilia-desktop antilia-desktop-taskbar-bottom""#,
            r#"data-antilia-desktop="bottom""#,
            r#"data-pane="0""#,
            "data-movable-taskbar",
            "data-editable-panes",
            r#"data-text-restore="Restore""#,
            r#"data-bails-on-change="/office?e=desktop.change""#,
            r#"data-bails-on-launch="/office?e=desktop.launch""#,
            r#"data-bails-ajax="{&quot;change&quot;:{&quot;nv&quot;:true}}""#,
            r#"<div class="antilia-desktop-area" id="bails-desktop:-area">"#,
            "/_bails/widgets/modules/desktop-",
            "/_bails/widgets/desktop-",
        ],
    );
    let notes = written(&tester, "desktop:notes");
    has(
        &notes,
        &[
            r#"<section id="bails-desktop:notes-window" class="antilia-window" data-window="notes" role="region""#,
            r#"aria-labelledby="bails-desktop:notes-window-title""#,
            r#"data-x="16" data-y="24" data-width="360" data-height="240" data-z="1""#,
            r#"data-min-width="200" data-min-height="120" data-pane="0""#,
            r#"data-closable="" data-minimizable="" data-maximizable="" data-foldable="" data-resizable="""#,
            r#"<span class="antilia-window-title" id="bails-desktop:notes-window-title">Notes</span>"#,
            r#"data-action="pane""#,
            r#"data-action="minimize""#,
            r#"data-action="maximize""#,
            r#"class="antilia-window-control antilia-window-control-close" data-action="close""#,
            r#"<div class="antilia-window-body"><div bails:id="notes" class="notes" id="bails-desktop:notes""#,
            "<textarea>Write here</textarea>",
            r#"class="antilia-window-handle antilia-window-handle-se" data-handle="se""#,
        ],
    );
    assert!(!notes.contains(" hidden"), "{notes}");
    let users = written(&tester, "desktop:users");
    has(&users, &[r#"data-pane="1""#, " hidden", r#"data-z="2""#]);
    assert!(
        !users.contains("data-asks") && !users.contains("data-closable"),
        "{users}"
    );
    let help = written(&tester, "desktop:help");
    has(&help, &["data-minimized", " hidden", r#"data-z="3""#]);
    assert!(!help.contains("data-foldable") && !help.contains("data-x="), "{help}");
    assert!(
        notes.contains("data-active"),
        "the frontmost window shown is in front: {notes}"
    );
    let taskbar = written(&tester, "desktop:-taskbar");
    has(
        &taskbar,
        &[
            r#"class="antilia-desktop-taskbar" role="toolbar" aria-label="Windows" aria-orientation="horizontal""#,
            r#"data-action="grip""#,
            r#"data-action="menu""#,
            r#"data-action="launcher""#,
            r#"role="menu" data-launcher="" hidden="""#,
            r#"role="group" data-group="kinds" aria-labelledby="bails-desktop-launcher-kinds""#,
            r#"id="bails-desktop-launcher-kinds">Open a window</div>"#,
            r#"data-kind="note""#,
            ">A note</span>",
            r#"data-window="notes" aria-controls="bails-desktop:notes-window" aria-pressed="true" title="Notes""#,
            r#"data-window="users" aria-controls="bails-desktop:users-window" aria-pressed="false" title="Users" hidden="""#,
            r#"title="Help" data-minimized="">"#,
            r#"data-pane="0" title="Work" aria-pressed="true" aria-keyshortcuts="F2">Work</button>"#,
            r#"data-pane="1" title="Play" aria-pressed="false" aria-keyshortcuts="F2 Delete">Play</button>"#,
            r#"data-action="add-pane""#,
            r#"data-layout="cascade""#,
            r#"data-action="expand""#,
        ],
    );
    has(
        &html,
        &[
            r#"data-desktop-dialog="confirm" hidden>"#,
            r#"role="alertdialog""#,
            "{window}",
            " are not saved. Close the window and lose them?",
            r#"data-desktop-dialog="prompt" hidden>"#,
            r#"data-text-rename-pane-title="Rename "#,
            r#"data-text-new-pane-name="Pane "#,
            "{number}",
            "{pane}",
            r#"maxlength="40""#,
        ],
    );
}

#[tokio::test]
async fn what_the_browser_sends_is_kept_and_heard() {
    let mut tester = page().await;
    tester
        .fire_with(
            "desktop",
            "change",
            &[
                ("windows", WINDOWS),
                (
                    "panes",
                    r#"[{"id":"0","name":"Work"},{"id":"1","name":"  Games \u0007"},{"id":"3","name":""}]"#,
                ),
                ("pane", "1"),
                ("front", "users"),
                ("taskbar", "left"),
                ("expanded", "true"),
            ],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    tester.assert_updated("told");
    tester.assert_not_updated("desktop");
    assert_eq!(
        told(&tester),
        "heard 1; taskbar left; expanded true; pane 1; front users; panes 0=Work,1=Games,3=-; windows \
         users Some(10),Some(20) Some(400)xSome(250) in 1; help None,None NonexNone minimized closed in 0; \
         notes Some(120),Some(80) Some(300)xSome(200) folded in 0"
    );
    tester.reload().await;
    let html = tester.html().to_owned();
    has(
        &html,
        &[
            "antilia-desktop-taskbar-left",
            r#"data-antilia-desktop="left""#,
            "data-expanded",
            r#"aria-orientation="vertical""#,
            r#">Games</button>"#,
            r#"data-pane="3" title="Main""#,
        ],
    );
    let users = written(&tester, "desktop:users");
    has(
        &users,
        &[
            r#"data-x="10" data-y="20" data-width="400" data-height="250" data-z="1""#,
            "data-active",
        ],
    );
    assert!(!users.contains(" hidden"), "{users}");
    let notes = written(&tester, "desktop:notes");
    has(&notes, &["data-folded", r#"data-z="3""#, " hidden"]);
}

#[tokio::test]
async fn what_a_window_may_not_do_is_left_out_and_sizes_kept_within_bounds() {
    let mut tester = page().await;
    let windows = r#"[{"key":"help","folded":true,"maximized":true,"pane":"0"},
        {"key":"notes","x":0,"y":10000,"width":20,"height":9000,"pane":"0"}]"#;
    tester.fire_with("desktop", "change", &[("windows", windows)]).await;
    tester.assert_status(StatusCode::OK);
    let told = told(&tester);
    assert!(
        told.contains("help None,None NonexNone maximized in 0"),
        "help may not fold: {told}"
    );
    assert!(
        told.contains("notes Some(0),Some(10000) Some(200)xSome(9000) in 0"),
        "{told}"
    );
    assert!(
        !told.contains("users"),
        "a window the browser does not name keeps its place: {told}"
    );
}

#[tokio::test]
async fn what_is_no_desktop_state_is_refused() {
    let refused: [&[(&str, &str)]; 14] = [
        &[("windows", r#"[{"key":"nobody","pane":"0"}]"#)],
        &[("windows", r#"[{"key":"-taskbar","pane":"0"}]"#)],
        &[("windows", r#"[{"key":"opened","pane":"0"}]"#)],
        &[("windows", r#"[{"key":"notes","pane":"7"}]"#)],
        &[("windows", r#"[{"key":"notes","x":-1,"pane":"0"}]"#)],
        &[("windows", r#"[{"key":"notes","width":10001,"pane":"0"}]"#)],
        &[("windows", r#"[{"key":"notes","pane":"0"},{"key":"notes","pane":"0"}]"#)],
        &[("windows", r#"[{"key":"notes","pane":"0","evil":1}]"#)],
        &[("windows", "not json")],
        &[("panes", r#"[{"id":"1","name":"First"}]"#)],
        &[("panes", r#"[{"id":"0"},{"id":"x1"}]"#)],
        &[(
            "panes",
            r#"[{"id":"0"},{"id":"1"},{"id":"2"},{"id":"3"},{"id":"4"},{"id":"5"},{"id":"6"},{"id":"7"},{"id":"8"},{"id":"9"},{"id":"10"},{"id":"11"},{"id":"12"}]"#,
        )],
        &[("taskbar", "middle")],
        &[("expanded", "maybe")],
    ];
    for fields in refused {
        let mut tester = page().await;
        tester.fire_with("desktop", "change", fields).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
    let mut tester = page().await;
    let long = format!(r#"[{{"key":"notes","pane":"0"}}{}]"#, " ".repeat(70_000));
    tester
        .fire_with("desktop", "change", &[("windows", long.as_str())])
        .await;
    tester.assert_status(StatusCode::BAD_REQUEST);
    for (pane, front) in [("4", ""), ("0", "nobody")] {
        let mut tester = page().await;
        tester
            .fire_with("desktop", "change", &[("pane", pane), ("front", front)])
            .await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn the_launcher_opens_windows_into_the_desktop_and_closing_them_takes_them_away() {
    let mut tester = page().await;
    tester
        .fire_with("desktop", "launch", &[("kind", "note"), ("pane", "1")])
        .await;
    tester.assert_status(StatusCode::OK);
    let answer = tester.ajax_answer().expect("an Ajax answer");
    let inserted = answer
        .updates
        .iter()
        .find(|update| update.id == "bails-desktop:note-1-window")
        .expect("the window is inserted");
    let place = inserted.place.as_ref().expect("into the area");
    assert_eq!(place.into, "bails-desktop:-area");
    has(
        &inserted.html,
        &[
            r#"data-window="note-1""#,
            r#"data-width="300" data-height="200""#,
            r#"data-pane="1""#,
            r#"data-z="4""#,
            "data-active",
            "data-launched",
            "data-closable",
            ">A note</span>",
            "note note-1",
        ],
    );
    tester.assert_updated("desktop:-taskbar");
    tester.assert_updated("told");
    assert!(told(&tester).contains("pane 1; front note-1;"), "{}", told(&tester));
    let taskbar = written(&tester, "desktop:-taskbar");
    assert!(taskbar.contains(r#"data-window="note-1""#), "{taskbar}");
    tester.fire_with("desktop", "launch", &[("kind", "note")]).await;
    assert!(told(&tester).contains("note-2"), "{}", told(&tester));
    tester.fire_with("desktop", "dispose", &[("window", "note-1")]).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_updated("desktop:-taskbar");
    assert!(!told(&tester).contains("note-1"), "{}", told(&tester));
    let windows = r#"[{"key":"note-2","closed":true,"pane":"1"},{"key":"notes","pane":"0"}]"#;
    tester.fire_with("desktop", "change", &[("windows", windows)]).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_updated("desktop:-taskbar");
    assert!(!told(&tester).contains("note-2"), "{}", told(&tester));
    tester.reload().await;
    assert!(tester.element("desktop:note-2").is_none());
    for (event, fields) in [
        ("launch", &[("kind", "sheet")][..]),
        ("launch", &[][..]),
        ("dispose", &[("window", "notes")][..]),
    ] {
        let mut tester = page().await;
        tester.fire_with("desktop", event, fields).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn the_launcher_opens_so_many_windows_at_most() {
    let mut tester = page().await;
    for _ in 0..antilia_widgets::desktop::MOST_LAUNCHED + 2 {
        tester.fire_with("desktop", "launch", &[("kind", "note")]).await;
        tester.assert_status(StatusCode::OK);
    }
    let told = told(&tester);
    assert!(told.contains("note-24"), "{told}");
    assert!(!told.contains("note-25"), "{told}");
}

#[tokio::test]
async fn a_handler_brings_a_window_to_the_front_and_updates_one() {
    let mut tester = page().await;
    tester.fire("open", "click").await;
    tester.assert_status(StatusCode::OK);
    let calls = tester.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "antilia-desktop-activate");
    assert_eq!(
        calls[0].args,
        vec![serde_json::json!("bails-desktop"), serde_json::json!("help")]
    );
    tester.reload().await;
    let help = written(&tester, "desktop:help");
    assert!(!help.contains(" hidden") && help.contains("data-active"), "{help}");
    has(&help, &[r#"data-z="3""#]);
    tester.fire("again", "click").await;
    tester.assert_updated("desktop:users");
    let answer = tester.ajax_answer().expect("an Ajax answer");
    let users = answer
        .updates
        .iter()
        .find(|update| update.id == "bails-desktop:users-window")
        .expect("the window is updated whole");
    has(&users.html, &["<header", r#"data-window="users""#, ">1</span>"]);
}

#[tokio::test]
async fn a_handler_closes_a_window_the_launcher_opened() {
    let mut tester = page().await;
    for _ in 0..2 {
        tester.fire_with("desktop", "launch", &[("kind", "note")]).await;
    }
    tester.fire("close_note", "click").await;
    tester.assert_status(StatusCode::OK);
    tester.assert_updated("desktop:-taskbar");
    tester.assert_not_updated("told");
    let calls = tester.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "antilia-desktop-close");
    assert_eq!(
        calls[0].args,
        vec![serde_json::json!("bails-desktop"), serde_json::json!("note-1")]
    );
    let taskbar = written(&tester, "desktop:-taskbar");
    assert!(!taskbar.contains("note-1") && taskbar.contains("note-2"), "{taskbar}");

    // What the browser sent before it heard of it is taken without the window.
    tester.fire_with("desktop", "dispose", &[("window", "note-1")]).await;
    tester.assert_status(StatusCode::OK);
    let windows = r#"[{"key":"note-2","pane":"0"},{"key":"note-1","pane":"0"}]"#;
    tester
        .fire_with("desktop", "change", &[("windows", windows), ("front", "note-1")])
        .await;
    tester.assert_status(StatusCode::OK);
    let heard = told(&tester);
    assert!(heard.starts_with("heard 3;"), "closing it is no change: {heard}");
    assert!(heard.contains("front -;") && !heard.contains("note-1"), "{heard}");
    tester.reload().await;
    assert!(tester.element("desktop:note-1").is_none());
    has(&written(&tester, "desktop:note-2"), &["data-active"]);
}

#[tokio::test]
async fn a_handler_closes_a_window_of_the_page_though_the_user_may_not() {
    let mut tester = page().await;
    tester.fire("close_users", "click").await;
    tester.assert_status(StatusCode::OK);
    tester.reload().await;
    has(
        &written(&tester, "desktop:users"),
        &["data-closed", " hidden", r#"data-pane="1""#, r#"data-width="500""#],
    );
    for (closed, kept) in [(true, true), (false, false), (true, false)] {
        let windows = format!(r#"[{{"key":"users","closed":{closed},"pane":"1"}}]"#);
        tester
            .fire_with("desktop", "change", &[("windows", windows.as_str())])
            .await;
        tester.assert_status(StatusCode::OK);
        assert_eq!(told(&tester).contains(" closed"), kept, "{}", told(&tester));
    }
}

#[test]
fn the_state_closes_windows() {
    let mut desktop = DesktopState::default();
    desktop.launched.push(LaunchedWindow {
        key: "note-1".into(),
        kind: "note".into(),
    });
    desktop.activate("a");
    desktop.activate("note-1");
    desktop.close("note-1");
    assert!(desktop.launched.is_empty() && desktop.window("note-1").is_none());
    assert_eq!(desktop.front, None);
    desktop.activate("a");
    desktop.close("b");
    assert_eq!(desktop.front.as_deref(), Some("a"));
    desktop.close("a");
    assert_eq!(desktop.front, None);
    assert!(desktop.windows.iter().all(|window| window.closed));
    desktop.activate("b");
    let b = desktop.window("b").expect("b is there");
    assert!(!b.closed && b.pane == desktop.shown_pane());
}

#[tokio::test]
async fn the_state_names_windows_in_their_title_bars_and_on_the_taskbar() {
    let mut tester = page().await;
    for _ in 0..2 {
        tester.fire_with("desktop", "launch", &[("kind", "note")]).await;
    }
    has(&written(&tester, "desktop:note-1"), &[">A note</span>"]);
    tester.fire("name", "click").await;
    tester.assert_status(StatusCode::OK);
    tester.assert_updated("desktop:-taskbar");
    let answer = tester.ajax_answer().expect("an Ajax answer");
    for key in ["users", "note-1"] {
        let id = format!("bails-desktop:{key}-window");
        let window = answer.updates.iter().find(|update| update.id == id);
        let title = format!(">&lt;{key}&gt; &amp; co</span>");
        has(&window.expect("the window is updated").html, &[&title]);
        has(&written(&tester, "desktop:-taskbar"), &[&title]);
    }
    has(&written(&tester, "desktop:note-2"), &[">A note</span>"]);
    let taskbar = written(&tester, "desktop:-taskbar");
    assert_eq!(
        taskbar.matches(">A note</span>").count(),
        2,
        "note-2 and its kind: {taskbar}"
    );
}

#[tokio::test]
async fn the_state_gives_its_panes_and_brings_windows_to_the_front() {
    let mut desktop = DesktopState::default();
    assert_eq!(
        desktop.panes(),
        vec![DesktopPane {
            id: "0".into(),
            name: None
        }]
    );
    assert_eq!(desktop.add_pane("Two"), "1");
    assert_eq!(desktop.add_pane("Three"), "2");
    desktop.pane = "9".into();
    assert_eq!(desktop.shown_pane(), "0");
    desktop.windows.push(antilia_widgets::desktop::WindowState {
        key: "a".into(),
        closed: true,
        minimized: true,
        pane: "2".into(),
        ..Default::default()
    });
    desktop.windows.push(antilia_widgets::desktop::WindowState {
        key: "b".into(),
        pane: "0".into(),
        ..Default::default()
    });
    desktop.activate("a");
    let a = desktop.window("a").expect("a is there");
    assert!(!a.closed && !a.minimized);
    assert_eq!(desktop.windows.last().map(|window| window.key.as_str()), Some("a"));
    assert_eq!(desktop.shown_pane(), "2");
    assert_eq!(desktop.front.as_deref(), Some("a"));
    desktop.activate("c");
    assert_eq!(desktop.window("c").map(|window| window.pane.as_str()), Some("2"));
    assert_eq!(TaskbarSide::named("right"), Some(TaskbarSide::Right));
    let _ = LaunchedWindow {
        key: "x-1".into(),
        kind: "x".into(),
    };
}

#[tokio::test]
async fn a_window_its_configure_step_hides_is_not_in_the_desktop() {
    let mut tester = tester_of(App::builder().configure_listener(Hides));
    tester.start::<OfficePage>(()).await;
    tester.assert_status(StatusCode::OK);
    let html = tester.html().to_owned();
    has(&html, &[r#"data-window="notes""#, r#"data-window="users""#]);
    assert!(!html.contains(r#"data-window="help""#), "{html}");

    for _ in 0..2 {
        tester.fire_with("desktop", "launch", &[("kind", "note")]).await;
        tester.assert_status(StatusCode::OK);
    }
    let taskbar = written(&tester, "desktop:-taskbar");
    has(&taskbar, &[r#"data-window="note-2""#]);
    assert!(!taskbar.contains(r#"data-window="note-1""#), "{taskbar}");

    tester
        .fire_with("desktop", "change", &[("windows", r#"[{"key":"help","pane":"0"}]"#)])
        .await;
    tester.assert_status(StatusCode::BAD_REQUEST);
}
