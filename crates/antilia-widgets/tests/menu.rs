//! The menu of Advanced Widgets (#113), rendered on the server (#229): the bar, its drop-downs and their items as the
//! server writes them, with their roles and states, their labels from the texts and their icons, and the classes of
//! their look; the items shown and enabled by the state, and changed by Ajax with the menu; the events of the items,
//! sent by the client by Ajax and followed as links without it (#131); and menus down the side, one disabled with its
//! items, one opening its submenus in place with those holding the current item open. Driven with the tester (#8), as
//! the client drives the menu's links; the module's part, in a browser, is the tests of `crates/bails-browser-tests`.

mod markup_contract;

use std::collections::BTreeSet;

use antilia_widgets::menu::{Design, Orientation};
use antilia_widgets::{Look, LookExt, Menu, MenuIcon, MenuItem, StateItem, WidgetTextsExt, WidgetsExt, font_awesome};
use bails::{
    App, AppBuilder, Component, ComponentExt, Container, Handle, Label, Mode, Page, PageContext, Result, Texts,
    template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const MENU: Handle = Handle::new();
const NOTE: Handle = Handle::new();
const OPEN: Handle = Handle::new();
const SAVED: Handle = Handle::new();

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
guide = Guide
basics = Basics
intro = Introduction
setup = Setup
faq = Questions
about = About
notebooks = Notebooks
notebook-tip = Open the notebook
home-tip = Back <home>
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
        notes_view(Menu::new())
    }
}

/// The notes with their bar opening its drop-downs as the pointer rests on their items, in an application of its own
/// at the notes' address.
struct HoverPage;

impl Page for HoverPage {
    type Params = ();
    type State = Notes;

    async fn init(params: (), cx: &PageContext<'_>) -> Result<Notes> {
        NotesPage::init(params, cx).await
    }

    fn build(_notes: &Notes) -> Box<dyn Component<Notes>> {
        notes_view(Menu::new().open_on_hover())
    }
}

/// The notes, with their bar built from `menu`.
fn notes_view(menu: Menu<Notes>) -> Box<dyn Component<Notes>> {
    let export = |format: &'static str| {
        MenuItem::event(format, move |notes: &mut Notes, cx| {
            notes.exported.push(format.to_owned());
            cx.add(&NOTE);
        })
    };
    Box::new(NotesView {
        menu: menu
            .item(MenuItem::link("home", "/notes").icon(MenuIcon::class("icon-home")))
            .item(MenuItem::submenu(
                "file",
                [
                    MenuItem::event("new", |notes: &mut Notes, cx| {
                        notes.note = "New note".into();
                        notes.saved = false;
                        cx.add(&NOTE);
                        cx.add(&SAVED);
                        cx.add(&MENU);
                    }),
                    // Saving does not update the menu: it shows «Save» enabled until the page renders it again.
                    MenuItem::event("save", |notes: &mut Notes, cx| {
                        notes.saved = true;
                        cx.add(&SAVED);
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
                        MenuItem::event("purge", |_: &mut Notes, cx| cx.add(&NOTE)),
                        MenuItem::event("demote", |notes: &mut Notes, cx| {
                            notes.admin = false;
                            cx.add(&MENU);
                        }),
                    ],
                )
                .visible_when(|notes: &Notes| notes.admin),
            )
            .item(
                MenuItem::event("promote", |notes: &mut Notes, cx| {
                    notes.admin = true;
                    cx.add(&MENU);
                })
                .visible_when(|notes: &Notes| !notes.admin),
            )
            .item(MenuItem::link("help", "https://example.com/help").icon(MenuIcon::svg_trusted(HELP_ICON)))
            .handle(MENU),
        note: Label::new(|notes: &Notes| {
            if notes.exported.is_empty() {
                notes.note.clone()
            } else {
                format!("{} ({})", notes.note, notes.exported.join(", "))
            }
        })
        .handle(NOTE),
        saved: Label::new(|notes: &Notes| if notes.saved { "yes" } else { "no" }).handle(SAVED),
        sections: Menu::new()
            .orientation(Orientation::Vertical)
            .design(Design::Pills)
            .inline()
            .open_on_hover()
            .item(MenuItem::submenu(
                "guide",
                [
                    MenuItem::submenu(
                        "basics",
                        [
                            MenuItem::link("intro", "/guide/intro").current_when(|_: &Notes| true),
                            MenuItem::link("setup", "/guide/setup"),
                        ],
                    ),
                    MenuItem::separator(),
                    MenuItem::link("faq", "/guide/faq"),
                ],
            ))
            .item(MenuItem::link("about", "/about")),
        side: Menu::new()
            .orientation(Orientation::Vertical)
            .design(Design::Sidebar)
            .inline()
            .item(MenuItem::submenu(
                "tags",
                [
                    MenuItem::link("work", "/notes?tag=work").current_when(|notes: &Notes| notes.tag == "work"),
                    MenuItem::link("family", "/notes?tag=family").current_when(|notes: &Notes| notes.tag == "family"),
                ],
            ))
            .item(MenuItem::event("archive", |_: &mut Notes, cx| cx.add(&NOTE)))
            .enabled_when(|notes: &Notes| !notes.locked),
    })
}

// The looks: a menu inside a component in Bootstrap's look, and one in daisyUI's of its own.

#[template("templates/looks_menu.html")]
struct LooksView;

#[derive(Serialize, Deserialize)]
struct Looks;

struct LooksPage;

impl Page for LooksPage {
    type Params = ();
    type State = Looks;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Looks> {
        Ok(Looks)
    }

    fn build(_looks: &Looks) -> Box<dyn Component<Looks>> {
        Box::new(LooksView {
            around: Container::new(looks_view::Around {
                pills: Menu::new()
                    .design(Design::Pills)
                    .open_on_hover()
                    .item(MenuItem::link("home", "/looks"))
                    .item(MenuItem::separator())
                    .item(MenuItem::submenu("file", [MenuItem::link("help", "/help")])),
            })
            .look(|_: &Looks| Look::BOOTSTRAP),
            own: Menu::new()
                .look(|_: &Looks| Look::DAISYUI)
                .item(MenuItem::link("home", "/"))
                .item(MenuItem::separator())
                .item(MenuItem::submenu(
                    "file",
                    [MenuItem::link("help", "/help").current_when(|_: &Looks| true)],
                )),
        })
    }
}

// The notebooks: the items, their labels and the bar's name read from the state.

#[template("templates/notebooks.html")]
struct NotebooksView;

#[derive(Serialize, Deserialize)]
struct Notebooks {
    owner: String,
    books: Vec<(String, String)>,
    open: String,
}

struct NotebooksPage;

impl Page for NotebooksPage {
    type Params = ();
    type State = Notebooks;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Notebooks> {
        Ok(Notebooks {
            owner: "Ann <& Bo>".into(),
            books: vec![("b1".into(), "Recipes <b>".into()), ("b2".into(), "Trips".into())],
            open: "none".into(),
        })
    }

    fn build(_books: &Notebooks) -> Box<dyn Component<Notebooks>> {
        Box::new(NotebooksView {
            menu: Menu::new()
                .label(|books: &Notebooks| format!("Notebooks of {}", books.owner))
                .item(
                    MenuItem::link("home", "/notebooks")
                        .icon(font_awesome::HOUSE)
                        .tooltip("home-tip"),
                )
                .item(
                    MenuItem::submenu(
                        "notebooks",
                        [MenuItem::from_state(
                            "book",
                            |books: &Notebooks| {
                                books
                                    .books
                                    .iter()
                                    .map(|(id, name)| {
                                        let item = StateItem::new(id, name);
                                        if *id == books.open { item.current() } else { item }
                                    })
                                    .collect()
                            },
                            |books: &mut Notebooks, id, cx| {
                                books.open = id.to_owned();
                                books.books.retain(|(book, _)| book != "b2" || id != "b1");
                                cx.add(&OPEN);
                            },
                        )
                        .tooltip("notebook-tip")],
                    )
                    .label(|books: &Notebooks| format!("{} notebooks", books.books.len())),
                ),
            open: Label::new(|books: &Notebooks| books.open.clone()).handle(OPEN),
        })
    }
}

fn app() -> AppBuilder {
    widgets(
        App::builder()
            .mount::<NotesPage>("/notes")
            .mount::<LooksPage>("/looks")
            .mount::<NotebooksPage>("/notebooks"),
    )
}

/// The application of `pages`, with the widgets and the menus' texts.
fn widgets(pages: AppBuilder) -> AppBuilder {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .add_template("notes", "en", PAGE_TEXTS)
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    pages.widgets().texts(texts).mode(Mode::Development)
}

fn tester() -> Tester {
    Tester::new(app().build())
}

async fn notes() -> Tester {
    let mut tester = tester();
    tester.start::<NotesPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The start tag of the bar of the menu at `path`.
fn bar(tester: &Tester, path: &str) -> String {
    let html = tester
        .element(path)
        .unwrap_or_else(|| panic!("the page shows `{path}`"))
        .html()
        .to_owned();
    let start = html.find("<ul ").expect("a menu has a bar");
    let end = start + html[start..].find('>').expect("the tag ends");
    html[start..=end].to_owned()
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
        .assert_attribute("menu", "data-antilia-menu", "")
        .assert_no_attribute("menu", "data-antilia")
        .assert_no_attribute("menu", "data-antilia-options")
        .assert_no_attribute("menu", "data-bails-widget")
        .assert_no_attribute("menu", "data-open-on-hover")
        .assert_attribute("menu", "class", "antilia-menu antilia-menu-horizontal antilia-menu-bar")
        .assert_contains(
            "<span class=\"antilia-menu-icon\" aria-hidden=\"true\"><i class=\"icon-home\"></i></span>\
             <span class=\"antilia-menu-label\">Home</span></a>",
        )
        .assert_contains(&format!(
            "<span class=\"antilia-menu-icon\" aria-hidden=\"true\">{HELP_ICON}</span>"
        ))
        .assert_contains(
            "<ul class=\"antilia-menu-submenu\" id=\"bails-menu-submenu-file\" role=\"menu\" \
             aria-labelledby=\"bails-menu-item-file\" hidden>",
        )
        .assert_contains(
            "<li class=\"antilia-menu-separator\" role=\"separator\" aria-orientation=\"horizontal\"></li>\
             <li class=\"antilia-menu-submenu-item\" role=\"none\">",
        )
        .assert_not_contains("Administration")
        .assert_not_contains("Users");
    assert_eq!(
        bar(&tester, "menu"),
        "<ul class=\"antilia-menu-list\" role=\"menubar\" aria-orientation=\"horizontal\" aria-label=\"Notes\">",
        "the bar's name is the page's text for this menu"
    );
    let head: Vec<String> = tester.head().into_iter().map(|item| item.url.to_string()).collect();
    let asks = |start: &str, end: &str| head.iter().any(|url| url.starts_with(start) && url.ends_with(end));
    assert!(
        asks("/_bails/widgets/modules/menu-", ".js")
            && asks("/_bails/widgets/menu-", ".css")
            && asks("/_bails/widgets/menu-no-script-", ".css")
            && asks("/_bails/widgets/themes-", ".css")
            && asks("/_bails/widgets/look-", ".css"),
        "the page loads the menu's module and style sheets: {head:?}"
    );
    assert!(
        !asks("/_bails/widgets/menu-", ".js"),
        "Advanced Widgets' script of the menu is gone: {head:?}"
    );

    let menu = attribute(&tester, "menu", "id").expect("the menu has an id");
    let home = link(&tester, &menu, "home").unwrap();
    assert!(
        home.starts_with(
            "<a class=\"antilia-menu-link antilia-menu-current\" id=\"bails-menu-item-home\" data-menu-item=\"home\" \
             href=\"/notes\" role=\"menuitem\" tabindex=\"0\" aria-current=\"page\">"
        ),
        "a link to the page shown is current, and the item of the bar the focus goes to with Tab: {home}"
    );
    let file = link(&tester, &menu, "file").unwrap();
    assert!(
        file.starts_with(
            "<a class=\"antilia-menu-link\" id=\"bails-menu-item-file\" data-menu-item=\"file\" role=\"menuitem\" \
             tabindex=\"-1\" aria-haspopup=\"menu\" aria-controls=\"bails-menu-submenu-file\" aria-expanded=\"false\">"
        ),
        "an item with a submenu opens it, and goes nowhere: {file}"
    );
    let help = link(&tester, &menu, "help").unwrap();
    assert_eq!(value(&help, "aria-current"), None);
    assert_eq!(value(&help, "tabindex"), None, "Tab reaches it without scripts (#1094)");
    assert_eq!(value(&help, "role").as_deref(), Some("menuitem"));

    // An event is the menu's child, a link that sends its click: by the client, and with a key without it.
    let new = link(&tester, &menu, "new").unwrap();
    assert_eq!(value(&new, "class").as_deref(), Some("antilia-menu-submenu-link"));
    assert_eq!(value(&new, "data-menu-item").as_deref(), Some("new"));
    assert_eq!(value(&new, "role").as_deref(), Some("menuitem"));
    assert_eq!(value(&new, "tabindex"), None);
    let href = value(&new, "href").unwrap();
    assert!(
        href.starts_with("/notes?s=") && href.contains("&e=menu:new.click~"),
        "{href}"
    );
    // The link's URL holds the event's, which the client takes from it: the attribute has no value (#140).
    assert_eq!(value(&new, "data-bails-on-click").as_deref(), Some(""));
    tester.assert_event_url("menu:new", "click", "/notes?e=menu:new.click");
    let export = link(&tester, &menu, "export").unwrap();
    assert!(
        export.contains("aria-haspopup=\"menu\" aria-controls=\"bails-menu-submenu-export\" aria-expanded=\"false\""),
        "{export}"
    );
    tester.assert_contains(
        "<ul class=\"antilia-menu-submenu\" id=\"bails-menu-submenu-export\" role=\"menu\" \
         aria-labelledby=\"bails-menu-item-export\" hidden>",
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

#[tokio::test]
async fn a_menu_that_opens_its_submenus_in_place_writes_open_those_holding_the_current_item() {
    let tester = notes().await;

    // Written exactly: the submenus holding the current item open, their items marked as holding it, and the first of
    // them the item of the bar the focus goes to with Tab. The pointer opens submenus in place on a click alone.
    assert_eq!(
        tester.element("sections").unwrap().html(),
        "<nav bails:id=\"sections\" class=\"antilia-menu antilia-menu-vertical antilia-menu-pills \
         antilia-menu-inline\" data-antilia-menu=\"\" id=\"bails-sections\" bails:path=\"sections\">\
         <ul class=\"antilia-menu-list\" role=\"menubar\" aria-orientation=\"vertical\" aria-label=\"Menu\">\
         <li class=\"antilia-menu-item\" role=\"none\">\
         <a class=\"antilia-menu-link antilia-menu-current-parent\" id=\"bails-sections-item-guide\" \
         data-menu-item=\"guide\" role=\"menuitem\" tabindex=\"0\" aria-haspopup=\"menu\" \
         aria-controls=\"bails-sections-submenu-guide\" aria-expanded=\"true\">\
         <span class=\"antilia-menu-label\">Guide</span></a>\
         <ul class=\"antilia-menu-submenu\" id=\"bails-sections-submenu-guide\" role=\"menu\" \
         aria-labelledby=\"bails-sections-item-guide\">\
         <li class=\"antilia-menu-submenu-item\" role=\"none\">\
         <a class=\"antilia-menu-submenu-link antilia-menu-current-parent\" id=\"bails-sections-item-basics\" \
         data-menu-item=\"basics\" role=\"menuitem\" tabindex=\"-1\" aria-haspopup=\"menu\" \
         aria-controls=\"bails-sections-submenu-basics\" aria-expanded=\"true\">\
         <span class=\"antilia-menu-label\">Basics</span></a>\
         <ul class=\"antilia-menu-submenu\" id=\"bails-sections-submenu-basics\" role=\"menu\" \
         aria-labelledby=\"bails-sections-item-basics\">\
         <li class=\"antilia-menu-submenu-item\" role=\"none\">\
         <a class=\"antilia-menu-submenu-link antilia-menu-current\" id=\"bails-sections-item-intro\" \
         data-menu-item=\"intro\" href=\"/guide/intro\" role=\"menuitem\" aria-current=\"page\">\
         <span class=\"antilia-menu-label\">Introduction</span></a></li>\
         <li class=\"antilia-menu-submenu-item\" role=\"none\">\
         <a class=\"antilia-menu-submenu-link\" id=\"bails-sections-item-setup\" data-menu-item=\"setup\" \
         href=\"/guide/setup\" role=\"menuitem\">\
         <span class=\"antilia-menu-label\">Setup</span></a></li>\
         </ul></li>\
         <li class=\"antilia-menu-separator\" role=\"separator\" aria-orientation=\"horizontal\"></li>\
         <li class=\"antilia-menu-submenu-item\" role=\"none\">\
         <a class=\"antilia-menu-submenu-link\" id=\"bails-sections-item-faq\" data-menu-item=\"faq\" \
         href=\"/guide/faq\" role=\"menuitem\"><span class=\"antilia-menu-label\">Questions</span></a>\
         </li></ul></li>\
         <li class=\"antilia-menu-item\" role=\"none\">\
         <a class=\"antilia-menu-link\" id=\"bails-sections-item-about\" data-menu-item=\"about\" href=\"/about\" \
         role=\"menuitem\"><span class=\"antilia-menu-label\">About</span></a></li>\
         </ul></nav>"
    );
}

#[tokio::test]
async fn the_menu_takes_the_classes_of_its_look() {
    let mut tester = tester();
    tester.start::<LooksPage>(()).await;
    tester.assert_status(StatusCode::OK);

    // In Bootstrap's look, around it: Bootstrap's pills on the bar, and its current item active.
    tester
        .assert_attribute(
            "around:pills",
            "class",
            "antilia-menu antilia-menu-horizontal antilia-menu-pills",
        )
        .assert_attribute("around:pills", "data-open-on-hover", "");
    assert_eq!(
        bar(&tester, "around:pills"),
        "<ul class=\"antilia-menu-list nav nav-pills\" role=\"menubar\" aria-orientation=\"horizontal\" \
         aria-label=\"Menu\">"
    );
    let pills = attribute(&tester, "around:pills", "id").unwrap();
    assert_eq!(
        value(&link(&tester, &pills, "home").unwrap(), "class").as_deref(),
        Some("antilia-menu-link nav-link antilia-menu-current active")
    );
    assert_eq!(
        value(&link(&tester, &pills, "file").unwrap(), "class").as_deref(),
        Some("antilia-menu-link nav-link")
    );
    assert_eq!(
        value(&link(&tester, &pills, "help").unwrap(), "class").as_deref(),
        Some("antilia-menu-submenu-link dropdown-item")
    );
    tester
        .assert_contains("<li class=\"antilia-menu-item nav-item\" role=\"none\">")
        .assert_contains(&format!(
            "<ul class=\"antilia-menu-submenu dropdown-menu\" id=\"{pills}-submenu-file\" role=\"menu\""
        ))
        .assert_contains(
            "<li class=\"antilia-menu-separator dropdown-divider\" role=\"separator\" aria-orientation=\"vertical\"></li>",
        );

    // Its own, daisyUI's: its menu bar, and the current item in a submenu active, the item holding it marked; a line
    // between the items of a bar along the top stands up.
    tester
        .assert_attribute(
            "own",
            "class",
            "antilia-look-daisyui antilia-menu antilia-menu-horizontal antilia-menu-bar",
        )
        .assert_attribute("own", "data-antilia-look", "daisyui")
        .assert_no_attribute("around:pills", "data-antilia-look");
    assert_eq!(
        bar(&tester, "own"),
        "<ul class=\"antilia-menu-list menu bg-base-200 rounded-box\" role=\"menubar\" \
         aria-orientation=\"horizontal\" aria-label=\"Menu\">"
    );
    let own = attribute(&tester, "own", "id").unwrap();
    let file = link(&tester, &own, "file").unwrap();
    assert_eq!(
        value(&file, "class").as_deref(),
        Some("antilia-menu-link antilia-menu-current-parent")
    );
    assert_eq!(
        value(&file, "tabindex").as_deref(),
        Some("0"),
        "the item holding the current one takes the focus with Tab"
    );
    assert_eq!(
        value(&link(&tester, &own, "help").unwrap(), "class").as_deref(),
        Some("antilia-menu-submenu-link antilia-menu-current menu-active")
    );
    tester.assert_contains(&format!(
        "<ul class=\"antilia-menu-submenu menu bg-base-100 rounded-box\" id=\"{own}-submenu-file\" role=\"menu\""
    ));
    tester
        .assert_contains("<li class=\"antilia-menu-separator\" role=\"separator\" aria-orientation=\"vertical\"></li>");

    // The application's look, for a menu with none around it.
    let mut tester = Tester::new(app().default_look(|_| Look::BOOTSTRAP).build());
    tester.start::<NotesPage>(()).await;
    assert_eq!(
        bar(&tester, "menu"),
        "<ul class=\"antilia-menu-list nav bg-body-tertiary border rounded\" role=\"menubar\" \
         aria-orientation=\"horizontal\" aria-label=\"Notes\">"
    );
}

// The events.

#[tokio::test]
async fn an_item_s_event_runs_its_handler_by_ajax() {
    let mut tester = notes().await;

    tester.click("menu:pdf").await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("note", "Groceries (pdf)")
        .assert_not_updated("menu");
    tester.click("menu:new").await;

    tester
        .assert_status(StatusCode::OK)
        .assert_updated("note")
        .assert_updated("menu")
        .assert_text("note", "New note (pdf)");
    let menu = attribute(&tester, "menu", "id").unwrap();
    assert!(
        link(&tester, &menu, "file")
            .unwrap()
            .contains("aria-expanded=\"false\""),
        "the update writes the menu as the server renders it, its drop-downs closed"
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
    assert_eq!(value(&save, "role").as_deref(), Some("menuitem"));
}

#[tokio::test]
async fn items_shown_by_the_state_come_and_go_by_ajax_with_the_menu() {
    let mut tester = notes().await;

    tester.click("menu:promote").await;

    tester.assert_status(StatusCode::OK).assert_updated("menu");
    let menu = attribute(&tester, "menu", "id").unwrap();
    assert!(link(&tester, &menu, "promote").is_none());
    assert_eq!(
        value(&link(&tester, &menu, "users").unwrap(), "href").as_deref(),
        Some("/users")
    );

    tester.click("menu:purge").await;
    tester.assert_status(StatusCode::OK);
    tester.click("menu:demote").await;

    tester.assert_status(StatusCode::OK).assert_updated("menu");
    assert!(link(&tester, &menu, "users").is_none());
    assert!(link(&tester, &menu, "promote").is_some());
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
        bar(&tester, "side"),
        "<ul class=\"antilia-menu-list\" role=\"menubar\" aria-orientation=\"vertical\" aria-label=\"Menu\">",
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
    let tags = link(&tester, &side, "tags").unwrap();
    assert_eq!(
        value(&tags, "aria-expanded").as_deref(),
        Some("false"),
        "a disabled submenu stays closed, though it holds the current item"
    );
    tester.assert_contains(&format!(
        "<ul class=\"antilia-menu-submenu\" id=\"{side}-submenu-tags\" role=\"menu\" \
         aria-labelledby=\"{side}-item-tags\" hidden>"
    ));
}

// The contract of `@antilia/rendered`.

/// The states the server writes, each with a fixture of the contract and its menu on the notes, whose bar opens its
/// drop-downs on hover where `true`; the others are the module's, which the browser test checks.
const WRITTEN: [(&str, &str, &str, bool); 4] = [
    ("closed", "bar.html", "menu", false),
    ("closed", "bar-hover.html", "menu", true),
    ("inline", "inline.html", "sections", false),
    ("disabled", "disabled.html", "side", false),
];

/// The states of the contract the module makes in the browser.
const MODULE_STATES: [&str; 2] = ["open", "inline-closed"];

/// The element of the menu.
const HOST: &str = "[data-antilia-menu]";

/// The markup of the menu at `path` on the notes, whose bar opens its drop-downs on hover where `hover`.
async fn contract_markup(path: &str, hover: bool) -> String {
    let tester = if hover {
        let mut tester = Tester::new(widgets(App::builder().mount::<HoverPage>("/notes")).build());
        tester.start::<HoverPage>(()).await;
        tester.assert_status(StatusCode::OK);
        tester
    } else {
        notes().await
    };
    tester
        .element(path)
        .unwrap_or_else(|| panic!("the page shows `{path}`"))
        .html()
        .to_owned()
}

#[tokio::test]
async fn the_markup_of_each_state_the_server_writes_keeps_the_contract_of_advanced_widgets() {
    let contract = markup_contract::contract("menu");

    for (state, fixture, path, hover) in WRITTEN {
        let html = contract_markup(path, hover).await;
        assert_eq!(
            markup_contract::check(&contract, state, fixture, &html, HOST),
            Vec::<String>::new(),
            "{state}: {fixture} in {html}"
        );
    }
    let written: BTreeSet<(&str, &str)> = WRITTEN.iter().map(|(state, fixture, ..)| (*state, *fixture)).collect();
    for (state, expected) in &contract.states {
        for fixture in &expected.fixtures {
            assert!(
                MODULE_STATES.contains(&state.as_str()) || written.contains(&(state.as_str(), fixture.as_str())),
                "the contract's {state}: {fixture} is checked"
            );
        }
    }
}

#[tokio::test]
async fn markup_that_breaks_the_contract_fails_its_check() {
    let contract = markup_contract::contract("menu");
    let html = contract_markup("menu", false).await;
    let check = |page: &str| markup_contract::check(&contract, "closed", "bar.html", page, HOST);

    assert_eq!(
        check(&html.replacen(
            r#"data-antilia-menu="""#,
            r#"data-antilia-menu="" data-open-on-hover="yes""#,
            1
        ))[0],
        r#"root has data-open-on-hover="yes", which the contract does not take"#
    );
    assert_eq!(
        check(&html.replacen(r#" role="menubar""#, "", 1)),
        [
            r#"<nav> 1:<ul> has the attributes {"aria-label": "Notes", "aria-orientation": "horizontal", "class": "antilia-menu-list"}, not {"aria-label": "Notes", "aria-orientation": "horizontal", "class": "antilia-menu-list", "role": "menubar"}"#
        ]
    );
    // An id stands for one of the fixture's, the same everywhere: the submenu of the export is not labelled by the file.
    assert_eq!(
        check(&html.replacen(
            r#"aria-labelledby="bails-menu-item-export""#,
            r#"aria-labelledby="bails-menu-item-file""#,
            1
        )),
        [
            r#"<nav> 1:<ul> 2:<li> 2:<ul> 4:<li> 2:<ul> has the attributes {"aria-labelledby": "menu-item-file", "class": "antilia-menu-submenu", "hidden": "", "id": "menu-submenu-export", "role": "menu"}, not {"aria-labelledby": "menu-item-export", "class": "antilia-menu-submenu", "hidden": "", "id": "menu-submenu-export", "role": "menu"}"#
        ]
    );
    // A drop-down the server writes is hidden until the module opens it.
    assert_eq!(
        check(&html.replacen(r#" hidden="""#, "", 1)),
        [
            r#"<nav> 1:<ul> 2:<li> 2:<ul> has the attributes {"aria-labelledby": "menu-item-file", "class": "antilia-menu-submenu", "id": "menu-submenu-file", "role": "menu"}, not {"aria-labelledby": "menu-item-file", "class": "antilia-menu-submenu", "hidden": "", "id": "menu-submenu-file", "role": "menu"}"#
        ]
    );
    // The URL of an item's event is Bails' own, unless the click is not the item's event.
    let new = between(&html, r#"bails:path="menu:new" href=""#, "\"");
    assert_eq!(check(&html.replacen(new, "/elsewhere", 1)), Vec::<String>::new());
    assert_eq!(
        check(&html.replacen(r#" data-bails-on-click="""#, "", 1)),
        [format!(
            r#"<nav> 1:<ul> 2:<li> 2:<ul> 1:<li> 1:<a> has the attributes {{"class": "antilia-menu-submenu-link", "data-menu-item": "new", "href": "{}", "id": "menu-item-new", "role": "menuitem"}}, not {{"class": "antilia-menu-submenu-link", "data-menu-item": "new", "id": "menu-item-new", "role": "menuitem"}}"#,
            new.replace("&amp;", "&")
        )]
    );
}

/// The page `html` with the menu's root, a `<nav>`, as a `<tag>`.
fn with_root(html: &str, tag: &str) -> String {
    let start = html[..html.find("data-antilia-menu=").expect("a menu")]
        .rfind("<nav")
        .expect("its root");
    let end = start + html[start..].find("</nav>").expect("its end");
    format!(
        "{}<{tag}{}</{tag}>{}",
        &html[..start],
        &html[start + "<nav".len()..end],
        &html[end + "</nav>".len()..]
    )
}

#[tokio::test]
async fn an_element_may_have_another_of_the_tags_its_part_lists() {
    let contract = markup_contract::contract("menu");
    let html = contract_markup("menu", false).await;
    let check = |page: &str| markup_contract::check(&contract, "closed", "bar.html", page, HOST);

    assert_eq!(check(&with_root(&html, "div")), Vec::<String>::new());
    assert_eq!(
        check(&with_root(&html, "section")),
        [
            "root is a <section>, not one of nav, div",
            "<nav> of the fixture is a <section>"
        ]
    );
    // An element of a part that lists no tags has the fixture's.
    assert_eq!(
        check(&html.replace("<li", "<div").replace("</li>", "</div>"))[0],
        "<nav> 1:<ul> 1:<li> of the fixture is a <div>"
    );
}

/// The text of `text` between `start` and the next `end`.
fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let from = text.find(start).unwrap_or_else(|| panic!("{start} in {text}")) + start.len();
    &text[from..from + text[from..].find(end).unwrap_or_else(|| panic!("{end} after {start}"))]
}

#[tokio::test]
async fn an_item_has_a_tooltip_and_an_icon_of_the_widgets_icons() {
    let mut tester = tester();
    tester.start::<NotebooksPage>(()).await;
    tester.assert_status(StatusCode::OK);
    let menu = attribute(&tester, "menu", "id").unwrap();

    let home = link(&tester, &menu, "home").unwrap();
    assert!(home.contains(" title=\"Back &lt;home&gt;\""), "{home}");
    assert!(
        home.contains("<span class=\"antilia-menu-icon\" aria-hidden=\"true\"><svg"),
        "{home}"
    );
    assert_eq!(value(&link(&tester, &menu, "notebooks").unwrap(), "title"), None);
}

#[tokio::test]
async fn the_items_their_labels_and_the_bar_s_name_come_from_the_state() {
    let mut tester = tester();
    tester.start::<NotebooksPage>(()).await;
    tester.assert_status(StatusCode::OK);
    let menu = attribute(&tester, "menu", "id").unwrap();

    assert!(bar(&tester, "menu").contains(" aria-label=\"Notebooks of Ann &lt;&amp; Bo&gt;\""));
    assert!(
        link(&tester, &menu, "notebooks")
            .unwrap()
            .contains(">2 notebooks</span>")
    );
    let recipes = link(&tester, &menu, "book_b1").unwrap();
    assert!(recipes.contains(">Recipes &lt;b&gt;</span>"), "{recipes}");
    assert_eq!(value(&recipes, "title").as_deref(), Some("Open the notebook"));
    assert_eq!(value(&recipes, "data-menu-item").as_deref(), Some("book_b1"));
    assert_eq!(value(&recipes, "aria-current"), None);
    assert!(link(&tester, &menu, "book_b2").is_some());

    // Opening the recipes drops the trips from the state, while the page still shows them.
    tester.click("menu:book_b1").await;
    tester.assert_status(StatusCode::OK).assert_text("open", "b1");

    // The item is no longer the page's: its click opens nothing, and brings the page as it is now (#1851).
    tester.click("menu:book_b2").await;
    tester.assert_status(StatusCode::OK).assert_text("open", "b1");
    assert!(link(&tester, &menu, "book_b2").is_none());
    assert!(
        link(&tester, &menu, "notebooks")
            .unwrap()
            .contains(">1 notebooks</span>")
    );
    assert_eq!(
        value(&link(&tester, &menu, "book_b1").unwrap(), "aria-current").as_deref(),
        Some("page")
    );
}
