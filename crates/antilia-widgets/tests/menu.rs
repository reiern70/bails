//! The menu of Advanced Widgets (#113), server side: the bar, its drop-downs and their items as the server writes them,
//! with their labels from the texts and their icons; the items shown and enabled by the state, and changed by Ajax with
//! the menu; the events of the items, sent by the client by Ajax and followed as links without it (#131); and a menu
//! down the side, disabled with its items. Driven with the tester (#8), as the client drives the menu's links.

use antilia_widgets::menu::{Design, MenuOptions, Orientation};
use antilia_widgets::{Menu, MenuIcon, MenuItem, WidgetTextsExt, WidgetsExt};
use bails::{App, Component, ComponentExt, Label, Mode, Page, PageContext, Result, Texts, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const TEXTS: &str = "
home = Home
file = File
new = New
save = Save
export = Export
pdf = PDF
html = HTML
admin = Administration
users = Users
purge = Empty the bin
demote = Leave administration
promote = Administer
help = Help
tags = Tags
work = Work
family = Family
archive = Archive
";

const PAGE_TEXTS: &str = "
menu-antilia-menu-label = Notes
";

/// A circle, the help's icon.
const HELP_ICON: &str = r#"<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="7"/></svg>"#;

#[template("templates/notes.html")]
struct NotesView;

#[derive(Serialize, Deserialize)]
struct Notes {
    note: String,
    saved: bool,
    admin: bool,
    exported: Vec<String>,
    tag: String,
    locked: bool,
}

struct NotesPage;

impl Page for NotesPage {
    type Params = ();
    type State = Notes;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Notes> {
        Ok(Notes {
            note: "Groceries".into(),
            saved: false,
            admin: false,
            exported: Vec::new(),
            tag: "work".into(),
            locked: true,
        })
    }

    fn build(_notes: &Notes) -> Box<dyn Component<Notes>> {
        let export = |format: &'static str| {
            MenuItem::event(format, move |notes: &mut Notes, cx| {
                notes.exported.push(format.to_owned());
                cx.add("note");
            })
        };
        Box::new(NotesView {
            menu: Menu::new()
                .item(MenuItem::link("home", "/notes").icon(MenuIcon::class("icon-home")))
                .item(MenuItem::submenu(
                    "file",
                    [
                        MenuItem::event("new", |notes: &mut Notes, cx| {
                            notes.note = "New note".into();
                            notes.saved = false;
                            cx.add("note");
                            cx.add("saved");
                            cx.add("menu");
                        }),
                        // Saving does not update the menu: it shows «Save» enabled until the page renders it again.
                        MenuItem::event("save", |notes: &mut Notes, cx| {
                            notes.saved = true;
                            cx.add("saved");
                        })
                        .enabled_when(|notes: &Notes| !notes.saved),
                        MenuItem::separator(),
                        MenuItem::submenu("export", [export("pdf"), export("html")]),
                        MenuItem::separator(),
                    ],
                ))
                .item(
                    MenuItem::submenu(
                        "admin",
                        [
                            MenuItem::link("users", "/users"),
                            MenuItem::event("purge", |_: &mut Notes, cx| cx.add("note")),
                            MenuItem::event("demote", |notes: &mut Notes, cx| {
                                notes.admin = false;
                                cx.add("menu");
                            }),
                        ],
                    )
                    .visible_when(|notes: &Notes| notes.admin),
                )
                .item(
                    MenuItem::event("promote", |notes: &mut Notes, cx| {
                        notes.admin = true;
                        cx.add("menu");
                    })
                    .visible_when(|notes: &Notes| !notes.admin),
                )
                .item(MenuItem::link("help", "https://example.com/help").icon(MenuIcon::svg_trusted(HELP_ICON))),
            note: Label::new(|notes: &Notes| {
                if notes.exported.is_empty() {
                    notes.note.clone()
                } else {
                    format!("{} ({})", notes.note, notes.exported.join(", "))
                }
            }),
            saved: Label::new(|notes: &Notes| if notes.saved { "yes" } else { "no" }),
            side: Menu::new()
                .orientation(Orientation::Vertical)
                .design(Design::Sidebar)
                .inline()
                .item(MenuItem::submenu(
                    "tags",
                    [
                        MenuItem::link("work", "/notes?tag=work").current_when(|notes: &Notes| notes.tag == "work"),
                        MenuItem::link("family", "/notes?tag=family")
                            .current_when(|notes: &Notes| notes.tag == "family"),
                    ],
                ))
                .item(MenuItem::event("archive", |_: &mut Notes, cx| cx.add("note")))
                .enabled_when(|notes: &Notes| !notes.locked),
        })
    }
}

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .add_template("notes", "en", PAGE_TEXTS)
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<NotesPage>("/notes")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

async fn notes() -> Tester {
    let mut tester = tester();
    tester.start::<NotesPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The options of the menu at `path` on the current page.
fn options(tester: &Tester, path: &str) -> MenuOptions {
    let options = attribute(tester, path, "data-antilia-options").expect("the menu has its options");
    serde_json::from_str(&options).expect("the options are the menu's")
}

/// The attribute `name` of the element of the component at `path`.
fn attribute(tester: &Tester, path: &str, name: &str) -> Option<String> {
    tester
        .element(path)
        .unwrap_or_else(|| panic!("the page shows `{path}`"))
        .attribute(name)
        .map(str::to_owned)
}

/// The link of the item `key` of the menu whose `id` is `menu`, as the page writes it; `None` when it shows none.
fn link(tester: &Tester, menu: &str, key: &str) -> Option<String> {
    let id = format!("id=\"{menu}-item-{key}\"");
    let html = tester.html();
    let at = html.find(&id)?;
    let start = html[..at].rfind("<a ").expect("the item is a link");
    let end = at + html[at..].find("</a>").expect("the link ends") + "</a>".len();
    Some(html[start..end].to_owned())
}

/// The value of the attribute `name` in `tag`, unescaped.
fn value(tag: &str, name: &str) -> Option<String> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    let end = start + tag[start..].find('"')?;
    Some(tag[start..end].replace("&amp;", "&"))
}

// The markup.

#[tokio::test]
async fn the_menu_writes_its_bar_its_drop_downs_and_their_items() {
    let tester = notes().await;

    tester
        .assert_attribute("menu", "data-antilia", "menu")
        .assert_attribute("menu", "class", "antilia-menu antilia-menu-horizontal antilia-menu-bar")
        .assert_contains("<ul class=\"antilia-menu-list\"><li class=\"antilia-menu-item\">")
        .assert_contains(
            "<span class=\"antilia-menu-icon\" aria-hidden=\"true\"><i class=\"icon-home\"></i></span>\
             <span class=\"antilia-menu-label\">Home</span></a>",
        )
        .assert_contains(&format!(
            "<span class=\"antilia-menu-icon\" aria-hidden=\"true\">{HELP_ICON}</span>"
        ))
        .assert_contains("<ul class=\"antilia-menu-submenu\" id=\"bails-menu-submenu-file\" hidden>")
        .assert_contains("<li class=\"antilia-menu-separator\"></li><li class=\"antilia-menu-submenu-item\">")
        .assert_not_contains("Administration")
        .assert_not_contains("Users");
    assert_eq!(
        options(&tester, "menu"),
        MenuOptions {
            orientation: Orientation::Horizontal,
            design: Design::Bar,
            inline: false,
            open_on_hover: false,
            label: "Notes".into(),
        },
        "the bar's name is the page's text for this menu"
    );
    let head: Vec<String> = tester.head().into_iter().map(|item| item.url.to_string()).collect();
    assert!(
        head.iter()
            .any(|url| url.starts_with("/_bails/widgets/menu-") && url.ends_with(".js"))
            && head
                .iter()
                .any(|url| url.starts_with("/_bails/widgets/menu-") && url.ends_with(".css")),
        "the page loads the menu's script and style sheet: {head:?}"
    );

    let menu = attribute(&tester, "menu", "id").expect("the menu has an id");
    let home = link(&tester, &menu, "home").unwrap();
    assert_eq!(value(&home, "href").as_deref(), Some("/notes"));
    assert_eq!(
        value(&home, "aria-current").as_deref(),
        Some("page"),
        "a link to the page shown is current"
    );
    assert_eq!(value(&home, "class").as_deref(), Some("antilia-menu-link"));
    let file = link(&tester, &menu, "file").unwrap();
    assert_eq!(value(&file, "aria-expanded").as_deref(), Some("false"));
    assert_eq!(
        value(&file, "href"),
        None,
        "an item with a submenu opens it, and goes nowhere"
    );
    let help = link(&tester, &menu, "help").unwrap();
    assert_eq!(value(&help, "aria-current"), None);

    // An event is the menu's child, a link that sends its click: to the client's URL, and with a key without it.
    let new = link(&tester, &menu, "new").unwrap();
    assert_eq!(value(&new, "class").as_deref(), Some("antilia-menu-submenu-link"));
    assert_eq!(value(&new, "data-menu-item").as_deref(), Some("new"));
    let href = value(&new, "href").unwrap();
    assert!(
        href.starts_with("/notes?s=") && href.contains("&e=menu:new.click~"),
        "{href}"
    );
    assert_eq!(
        attribute(&tester, "menu:new", "data-bails-on-click").as_deref(),
        value(&new, "data-bails-on-click").as_deref()
    );
    for key in ["pdf", "html"] {
        assert!(link(&tester, &menu, key).is_some(), "the submenu's submenu holds {key}");
    }
}

#[tokio::test]
async fn separators_go_where_items_are_on_both_sides() {
    let tester = notes().await;

    let html = tester.html();
    let start = html.find("id=\"bails-menu-submenu-file\"").unwrap();
    let file = &html[start..start + html[start..].find("id=\"bails-menu-item-promote\"").unwrap()];
    assert_eq!(
        file.matches("antilia-menu-separator").count(),
        1,
        "the separator after the last item goes: {file}"
    );
}

// The events.

#[tokio::test]
async fn an_item_s_event_runs_its_handler_by_ajax() {
    let mut tester = notes().await;
    let version = attribute(&tester, "menu", "data-bails-widget");

    tester.click("menu:pdf").await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("note", "Groceries (pdf)");
    tester.click("menu:new").await;

    tester
        .assert_status(StatusCode::OK)
        .assert_updated("note")
        .assert_updated("menu")
        .assert_text("note", "New note (pdf)");
    assert_eq!(
        attribute(&tester, "menu", "data-bails-widget"),
        version,
        "the menu updated as it was keeps its version, so the browser keeps it as it shows it"
    );
}

#[tokio::test]
async fn the_event_of_an_item_the_state_disabled_is_refused() {
    let mut tester = notes().await;

    tester.click("menu:save").await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text("saved", "yes")
        .assert_not_updated("menu");
    let saved = tester.url().to_owned();

    // The page still shows «Save» enabled, as its handler did not update the menu.
    tester.click("menu:save").await;

    tester.assert_status(StatusCode::FORBIDDEN);

    tester.get(&saved).await;
    let menu = attribute(&tester, "menu", "id").unwrap();
    let save = link(&tester, &menu, "save").unwrap();
    assert_eq!(value(&save, "aria-disabled").as_deref(), Some("true"));
    assert_eq!(value(&save, "href"), None);
    assert_eq!(value(&save, "data-bails-on-click"), None);
}

#[tokio::test]
async fn items_shown_by_the_state_come_and_go_by_ajax_with_the_menu() {
    let mut tester = notes().await;
    let version = attribute(&tester, "menu", "data-bails-widget");

    tester.click("menu:promote").await;

    tester.assert_status(StatusCode::OK).assert_updated("menu");
    let menu = attribute(&tester, "menu", "id").unwrap();
    assert!(link(&tester, &menu, "promote").is_none());
    assert_eq!(
        value(&link(&tester, &menu, "users").unwrap(), "href").as_deref(),
        Some("/users")
    );
    assert_ne!(
        attribute(&tester, "menu", "data-bails-widget"),
        version,
        "the menu is drawn again when its items change"
    );

    tester.click("menu:purge").await;
    tester.assert_status(StatusCode::OK);
    tester.click("menu:demote").await;

    tester.assert_status(StatusCode::OK).assert_updated("menu");
    assert!(link(&tester, &menu, "users").is_none());
    assert!(link(&tester, &menu, "promote").is_some());
    assert_eq!(attribute(&tester, "menu", "data-bails-widget"), version);
}

#[tokio::test]
async fn an_item_s_event_is_a_link_that_works_without_the_client() {
    let mut tester = notes().await;
    tester.set_javascript(false);

    tester.click("menu:new").await;

    tester.assert_status(StatusCode::OK).assert_text("note", "New note");
    assert!(tester.url().starts_with("/notes?"), "{}", tester.url());

    tester.click("menu:html").await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text("note", "New note (html)");
}

// A menu down the side.

#[tokio::test]
async fn a_menu_down_the_side_disabled_disables_its_items() {
    let tester = notes().await;

    tester.assert_attribute(
        "side",
        "class",
        "antilia-menu antilia-menu-vertical antilia-menu-sidebar antilia-menu-inline",
    );
    assert_eq!(
        options(&tester, "side"),
        MenuOptions {
            orientation: Orientation::Vertical,
            design: Design::Sidebar,
            inline: true,
            open_on_hover: false,
            label: "Menu".into(),
        },
        "the bar's name is the widgets' text when the page has none for the menu"
    );
    let side = attribute(&tester, "side", "id").unwrap();
    let work = link(&tester, &side, "work").unwrap();
    assert_eq!(
        value(&work, "aria-current").as_deref(),
        Some("page"),
        "the state's current item"
    );
    let family = link(&tester, &side, "family").unwrap();
    assert_eq!(value(&family, "aria-current"), None);
    for key in ["work", "family", "archive", "tags"] {
        let item = link(&tester, &side, key).unwrap();
        assert_eq!(value(&item, "aria-disabled").as_deref(), Some("true"), "{item}");
        assert_eq!(value(&item, "href"), None, "{item}");
    }
}
