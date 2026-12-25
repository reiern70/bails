//! The widgets' functions and options take a component's handle in place of its path, or of its element's id (#1377),
//! and do the same with either.

use antilia_widgets::scrollbar::{ScrollTo, scroll};
use antilia_widgets::upload::{
    UploadProgressBar, cancel_upload, fail_upload, pause_uploads, resume_uploads, start_upload,
};
use antilia_widgets::{
    Dialog, DialogState, Look, LookChoice, MarkdownPreview, Notification, Notifications, NotifyExt, Popover,
    PopoverOptions, PopoverState, Theme, ThemeChoice, ThemeExt, WidgetTextsExt, WidgetsExt, infinite_list, table, tree,
    tree_grid,
};
use bails::ajax::Call;
use bails::form::Level;
use bails::handle::Address;
use bails::{
    App, Component, ComponentExt, Container, EventContext, Form, Handle, Label, Link, ListView, Mode, Page,
    PageContext, Result, Texts, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const MAIN_WITHIN: Handle = Handle::new();
const MAIN_WITHOUT: Handle = Handle::new();

#[template("templates/handles.html")]
struct DeskView;

const TRIGGER: Handle = Handle::new();
const DIALOG: Handle = Handle::new();
const POPOVER: Handle = Handle::new();
const LIST: Handle = Handle::new();
const BAR: Handle = Handle::new();
const FORM: Handle = Handle::new();
const DRESSED: Handle = Handle::new();
const ABOUT: Handle = Handle::new();
const TOLD: Handle = Handle::new();
const ALERTS: Handle = Handle::new();
const ABSENT: Handle = Handle::new();

/// What the page is started with.
#[derive(Serialize, Deserialize)]
struct Start {
    /// Whether it names the components by their handles, or by their paths and ids.
    handles: bool,
    /// Whether a popover points at what no component carries.
    lost: bool,
}

#[derive(Serialize, Deserialize)]
struct Desk {
    handles: bool,
    dialog: DialogState,
    popover: PopoverState,
    started: PopoverState,
    told: PopoverState,
    rows: Vec<u32>,
    theme: Theme,
    look: Look,
}

impl Desk {
    /// The component at `path`, which carries `handle`, as the page names its components.
    fn at(&self, path: &str, handle: Handle) -> Address {
        if self.handles {
            Address::Handle(handle)
        } else {
            Address::Path(path.to_owned())
        }
    }

    /// The same, by the id of its element.
    fn id(&self, path: &str, handle: Handle) -> Address {
        self.at(&format!("bails-{path}"), handle)
    }
}

/// What a click on a link of `acts` does.
const ACTS: [&str; 17] = [
    "dialog-open",
    "dialog-close",
    "popover-open",
    "popover-close",
    "table-reload",
    "list-reload",
    "list-entry",
    "list-entry-unaddressed",
    "tree-node",
    "grid-node",
    "scroll",
    "upload-fail",
    "upload-start",
    "upload-cancel",
    "uploads-pause",
    "uploads-resume",
    "notify-in",
];

fn act(act: &str, desk: &mut Desk, cx: &mut EventContext<'_>) {
    let list = desk.at("main:list", LIST);
    let field = desk.id("main:list", LIST);
    match act {
        "dialog-open" => {
            let dialog = desk.at("main:dialog", DIALOG);
            desk.dialog.open(cx, dialog);
        }
        "dialog-close" => {
            let dialog = desk.at("main:dialog", DIALOG);
            desk.dialog.close(cx, dialog);
        }
        "popover-open" => {
            let (popover, trigger) = (desk.at("main:popover", POPOVER), desk.id("main:trigger", TRIGGER));
            desk.popover.open(cx, popover, trigger);
        }
        "popover-close" => {
            let popover = desk.at("main:popover", POPOVER);
            desk.popover.close(cx, popover);
        }
        "table-reload" => table::reload(cx, &list),
        "list-reload" => infinite_list::reload(cx, &list),
        "list-entry" => infinite_list::repaint_entry(cx, &list, &2),
        "list-entry-unaddressed" => infinite_list::repaint_entry(cx, &list, &"a b"),
        "tree-node" => tree::update_node(cx, &list, "cat"),
        "grid-node" => tree_grid::update_node(cx, &list, "cat"),
        "scroll" => scroll(cx, &list, ScrollTo::Bottom, true).expect("no selector"),
        "upload-fail" => fail_upload(cx, &desk.at("main:bar", BAR), "Too large"),
        "upload-start" => start_upload(cx, &field, true, false),
        "upload-cancel" => cancel_upload(cx, &field),
        "uploads-pause" => pause_uploads(cx, &field),
        "uploads-resume" => resume_uploads(cx, &field),
        "notify-in" => cx.notify_in(desk.at("alerts", ALERTS), Notification::new(Level::Info, "Here.")),
        act => unreachable!("no act `{act}`"),
    }
}

struct DeskPage;

impl Page for DeskPage {
    type Params = Start;
    type State = Desk;

    async fn init(start: Start, _cx: &PageContext<'_>) -> Result<Desk> {
        let mut desk = Desk {
            handles: start.handles,
            dialog: DialogState::default(),
            popover: PopoverState::default(),
            started: PopoverState::default(),
            told: PopoverState::default(),
            rows: vec![1, 2, 3],
            theme: Theme::default(),
            look: Look::default(),
        };
        desk.started = if start.lost {
            PopoverState::opened_at(&ABSENT)
        } else {
            PopoverState::opened_at(desk.id("main:trigger", TRIGGER))
        };
        Ok(desk)
    }

    fn build(desk: &Desk) -> Box<dyn Component<Desk>> {
        let popover = |_: &Desk| PopoverOptions::new().text("Help");
        Box::new(DeskView {
            acts: ListView::new(
                |_: &Desk| ACTS.to_vec(),
                |key: &'static str| desk_view::Acts {
                    act: Link::new(move |desk: &mut Desk, cx| act(key, desk, cx)),
                },
            ),
            main: Container::new(desk_view::Main {
                trigger: Container::empty().handle(TRIGGER),
                dialog: Dialog::new(lens!(Desk => dialog)).handle(DIALOG),
                popover: Popover::new(lens!(Desk => popover), popover).handle(POPOVER),
                started: Popover::new(lens!(Desk => started), popover),
                list: Container::new(desk_view::main::List {
                    entries: ListView::new(
                        |_: &Desk| vec![1_u32, 2],
                        |_key: u32| desk_view::main::list::Entries {
                            name: Label::new(|_: &Desk| "Entry"),
                        },
                    ),
                    // The tree keeps the key `cat` as the hexadecimal digits of its bytes.
                    nodes: ListView::new(
                        |_: &Desk| vec!["636174"],
                        |_key: &'static str| desk_view::main::list::Nodes {
                            name: Label::new(|_: &Desk| "Node"),
                        },
                    ),
                })
                .handle(LIST),
                bar: UploadProgressBar::new().handle(BAR),
                bar_of: UploadProgressBar::of(desk.id("main:form", FORM)),
                form: Form::new(desk_view::main::Form {
                    say: Link::new(|_: &mut Desk, cx| {
                        cx.error("Said in the form.");
                        cx.add(&MAIN_WITHIN);
                        cx.add(&MAIN_WITHOUT);
                    }),
                })
                .handle(FORM),
                within: Notifications::new()
                    .feedback_within(desk.at("form", FORM))
                    .handle(MAIN_WITHIN),
                without: Notifications::new()
                    .feedback()
                    .feedback_without(desk.at("form", FORM))
                    .handle(MAIN_WITHOUT),
                preview: MarkdownPreview::following(desk.at("main:list", LIST)),
                dressed: Container::new(desk_view::main::Dressed {
                    theme: ThemeChoice::new(lens!(Desk => theme), desk.at("main:dressed", DRESSED)),
                    look: LookChoice::new(lens!(Desk => look), desk.at("main:dressed", DRESSED)),
                })
                .theme(|desk: &Desk| desk.theme.clone())
                .look(|desk: &Desk| desk.look)
                .handle(DRESSED),
            }),
            rows: ListView::new(
                |desk: &Desk| desk.rows.clone(),
                |key: u32| desk_view::Rows {
                    about: Link::new(|desk: &mut Desk, cx| {
                        if desk.told.is_open_at(cx, &ABOUT) {
                            desk.told.close(cx, &TOLD);
                        } else {
                            desk.told.open(cx, &TOLD, &ABOUT);
                        }
                    })
                    .handle(ABOUT),
                    remove: Link::new(move |desk: &mut Desk, cx| {
                        desk.rows.retain(|row| *row != key);
                        cx.notify_in(&ALERTS, Notification::new(Level::Info, "Removed."));
                        cx.add(&TOLD);
                    }),
                },
            ),
            told: Popover::new(lens!(Desk => told), popover).handle(TOLD),
            alerts: Notifications::new().handle(ALERTS),
        })
    }
}

async fn started(start: Start, mode: Mode) -> Tester {
    let texts = Texts::builder().widget_texts(&["en"]).build().expect("the texts read");
    let app = App::builder()
        .mount::<DeskPage>("/desk/{handles}/{lost}")
        .texts(texts)
        .widgets()
        .mode(mode)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<DeskPage>(start).await;
    tester
}

async fn desk(handles: bool) -> Tester {
    let tester = started(Start { handles, lost: false }, Mode::Development).await;
    assert_eq!(tester.status(), 200, "{}", tester.html());
    tester
}

/// `html` without what is the page's own: its URL, which says how it names its components, and the values of its hidden
/// inputs, the tokens of its state and session.
fn anywhere(html: &str) -> String {
    let html = html.replace("/desk/true/", "/desk/").replace("/desk/false/", "/desk/");
    let mut parts = html.split(" value=\"");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push_str(part.split_once('"').map_or(part, |(_, rest)| rest));
    }
    out
}

/// What the answer to a click on the link at `path` updates, the ids and the HTML, and the functions it calls.
async fn answer(path: &str, handles: bool) -> (Vec<(String, String)>, Vec<Call>) {
    let mut tester = desk(handles).await;
    tester.click(path).await;
    let answer = tester
        .ajax_answer()
        .unwrap_or_else(|| panic!("{path}: {}", tester.html()));
    let updates = answer.updates.iter();
    let updates = updates
        .map(|update| (update.id.clone(), anywhere(&update.html)))
        .collect();
    (updates, tester.calls())
}

#[tokio::test]
async fn a_function_does_with_a_handle_what_it_does_with_a_path() {
    // A notification's id is its answer's own.
    for act in ACTS.into_iter().filter(|act| *act != "notify-in") {
        let path = format!("acts:{act}:act");
        let by_handle = answer(&path, true).await;
        assert_eq!(by_handle, answer(&path, false).await, "{act}");
        assert!(!by_handle.0.is_empty() || !by_handle.1.is_empty(), "{act} does nothing");
    }
}

#[tokio::test]
async fn a_widget_made_with_a_handle_renders_as_one_made_with_a_path() {
    let (handles, paths) = (desk(true).await, desk(false).await);
    for widget in ["started", "bar_of", "within", "without", "preview"] {
        let html = |tester: &Tester| {
            let element = tester.element(&format!("main:{widget}")).expect("the widget");
            anywhere(element.html())
        };
        assert_eq!(html(&handles), html(&paths), "{widget}");
    }
    handles
        .assert_contains(r#"data-trigger="bails-main:trigger""#)
        .assert_attribute("main:bar_of", "data-antilia-upload-progress", "bails-main:form");
}

#[tokio::test]
async fn notifications_show_or_leave_out_the_feedback_of_the_component_that_carries_the_handle() {
    for handles in [true, false] {
        let mut tester = desk(handles).await;
        tester.click("main:form:say").await;
        let shown = |path: &str| {
            let element = tester.element(path).expect("the notifications");
            element.html().contains("Said in the form.")
        };
        assert!(shown("main:within") && !shown("main:without"), "by handles: {handles}");

        // And those a handler names show what it sends them, the others nothing.
        tester.click("acts:notify-in:act").await;
        let sent = |path: &str| {
            tester
                .element(path)
                .expect("the notifications")
                .html()
                .contains("Here.")
        };
        assert!(sent("alerts") && !sent("main:within"), "by handles: {handles}");
    }
}

#[tokio::test]
async fn a_theme_or_a_look_chosen_renders_the_component_that_carries_the_handle() {
    for handles in [true, false] {
        let mut tester = desk(handles).await;
        let theme = "main:dressed:theme";
        tester.fire_with(theme, "change", &[(theme, "navy")]).await;
        tester.assert_updated(&DRESSED).assert_value(theme, "navy");
        let look = "main:dressed:look";
        let bootstrap = Look::BOOTSTRAP.name();
        tester.fire_with(look, "change", &[(look, &bootstrap)]).await;
        tester.assert_updated(&DRESSED).assert_value(look, &bootstrap);
    }
}

#[tokio::test]
async fn a_row_opens_a_popover_at_its_own_button_and_closes_it_there() {
    let mut tester = desk(true).await;
    tester.click("rows:2:about").await;
    tester.assert_contains(r#"data-trigger="bails-rows:2:about""#);

    // Another row's points it there; the same again closes it.
    tester.click("rows:3:about").await;
    tester.assert_contains(r#"data-trigger="bails-rows:3:about""#);
    tester.reload().await;
    tester.assert_contains(r#"data-trigger="bails-rows:3:about""#);
    tester.click("rows:3:about").await;
    assert!(!open(&tester), "{}", tester.html());
}

/// Whether the popover the rows share shows.
fn open(tester: &Tester) -> bool {
    let popover = tester.element(&TOLD).expect("the popover");
    popover.html().contains("data-trigger")
}

#[tokio::test]
async fn a_popover_goes_with_its_row_and_a_row_removed_still_notifies() {
    let mut tester = desk(true).await;
    tester.click("rows:2:about").await;
    tester.click("rows:1:remove").await;
    assert!(open(&tester), "another row's: {}", tester.html());

    tester.click("rows:2:remove").await;
    assert!(!open(&tester), "{}", tester.html());
    let alerts = tester.element(&ALERTS).expect("the notifications");
    assert!(alerts.html().contains("Removed."), "{}", alerts.html());
}

#[tokio::test]
async fn a_popover_at_a_handle_nothing_carries_fails_in_development_alone() {
    let lost = || Start {
        handles: true,
        lost: true,
    };
    let development = started(lost(), Mode::Development).await;
    assert_eq!(development.status(), 500);
    let production = started(lost(), Mode::Production).await;
    assert_eq!(production.status(), 200);
    production.assert_not_contains("data-trigger");
}
