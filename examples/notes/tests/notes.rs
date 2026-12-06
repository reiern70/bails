//! The notebook, driven with the tester: the menus' markup, the items enabled and shown by the state and
//! changed by Ajax with the menu, the look chosen in the menu, the notebooks of the menu down the side, and the events
//! followed as links without JavaScript. The menus' drop-downs in a browser are the tests of
//! `crates/bails-browser-tests`.

use bails::Mode;
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use notes::{NotesPage, app, texts};

async fn notes() -> Tester {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<NotesPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The start tag of the bar of the menu whose `id` is `menu`.
fn bar(tester: &Tester, menu: &str) -> String {
    let html = tester.html();
    let at = html
        .find(&format!("id=\"{menu}\""))
        .unwrap_or_else(|| panic!("no menu {menu}"));
    let start = at + html[at..].find("<ul ").expect("a menu has a bar");
    let end = start + html[start..].find('>').expect("the tag ends");
    html[start..=end].to_owned()
}

/// The start tag of the link of item `key`, of the menu whose `id` is `menu`; `None` when the menu shows none.
fn item(tester: &Tester, menu: &str, key: &str) -> Option<String> {
    let html = tester.html();
    let at = html.find(&format!("id=\"{menu}-item-{key}\""))?;
    let start = html[..at].rfind("<a ").expect("an item is a link");
    let end = at + html[at..].find('>').expect("the tag ends");
    Some(html[start..=end].to_owned())
}

/// Whether item `key` of the menu `menu` is shown and enabled: `Some(true)` enabled, `Some(false)` disabled.
fn enabled(tester: &Tester, menu: &str, key: &str) -> Option<bool> {
    item(tester, menu, key).map(|tag| !tag.contains("aria-disabled=\"true\""))
}

/// Whether item `key` of the menu `menu` is its current one.
fn current(tester: &Tester, menu: &str, key: &str) -> bool {
    item(tester, menu, key).is_some_and(|tag| tag.contains("aria-current=\"page\""))
}

#[tokio::test]
async fn the_page_has_a_menu_bar_and_a_menu_down_the_side() {
    let tester = notes().await;

    tester
        .assert_attribute(
            "page:menu",
            "class",
            "antilia-menu antilia-menu-horizontal antilia-menu-bar",
        )
        .assert_attribute(
            "page:notebooks",
            "class",
            "antilia-menu antilia-menu-vertical antilia-menu-sidebar antilia-menu-inline",
        )
        .assert_text("page:title", "Groceries")
        .assert_contains("<span class=\"antilia-menu-label\">Export</span>")
        .assert_contains("<span class=\"antilia-menu-icon\" aria-hidden=\"true\"><svg viewBox=\"0 0 24 24\"");
    assert_eq!(
        bar(&tester, "menu"),
        "<ul class=\"antilia-menu-list\" role=\"menubar\" aria-orientation=\"horizontal\" aria-label=\"Notes\">"
    );
    assert_eq!(
        bar(&tester, "notebooks"),
        "<ul class=\"antilia-menu-list\" role=\"menubar\" aria-orientation=\"vertical\" aria-label=\"Notebooks\">"
    );
    assert!(
        item(&tester, "notebooks", "notebooks").is_some_and(|tag| tag.contains("aria-expanded=\"true\"")),
        "the notebooks, which hold the one shown, open in place"
    );
    assert!(current(&tester, "menu", "home"), "the link to the page shown");
    assert!(current(&tester, "menu", "browser"), "the look of the page");
    assert!(current(&tester, "notebooks", "work"), "the notebook shown");
    assert_eq!(enabled(&tester, "menu", "save"), Some(false), "the note has no changes");
    assert_eq!(enabled(&tester, "menu", "delete"), Some(true));
    assert_eq!(enabled(&tester, "menu", "sign-in"), Some(true));
    assert_eq!(item(&tester, "menu", "admin"), None);
}

#[tokio::test]
async fn the_commands_update_the_note_and_the_menu_by_ajax() {
    let mut tester = notes().await;

    tester.click("page:menu:new").await;

    tester
        .assert_status(StatusCode::OK)
        .assert_updated("page:menu")
        .assert_text("page:title", "Untitled")
        .assert_text("page:saved", "no")
        .assert_text("page:last", "A new note.");
    assert_eq!(enabled(&tester, "menu", "save"), Some(true));
    assert_eq!(
        enabled(&tester, "menu", "delete"),
        Some(false),
        "the new note has no text"
    );

    tester.click("page:menu:save").await;

    tester.assert_text("page:saved", "yes");
    assert_eq!(enabled(&tester, "menu", "save"), Some(false));

    tester.click("page:menu:pdf").await;

    tester
        .assert_not_updated("page:menu")
        .assert_text("page:last", "«Untitled» exported as PDF.");
}

#[tokio::test]
async fn the_administration_shows_once_the_user_signed_in() {
    let mut tester = notes().await;

    tester.click("page:menu:sign-in").await;

    tester.assert_updated("page:menu");
    assert_eq!(item(&tester, "menu", "sign-in"), None);
    assert_eq!(enabled(&tester, "menu", "admin"), Some(true));
    tester.click("page:menu:audit").await;
    tester.assert_text("page:last", "The audit log has no entries.");

    tester.click("page:menu:resign").await;

    assert_eq!(item(&tester, "menu", "admin"), None);
    assert_eq!(enabled(&tester, "menu", "sign-in"), Some(true));
}

#[tokio::test]
async fn the_look_chosen_in_the_menu_is_its_current_item() {
    let mut tester = notes().await;

    tester.click("page:menu:dark").await;

    tester
        .assert_updated("page")
        .assert_attribute("page", "class", "antilia-theme antilia-theme-dark");
    assert!(current(&tester, "menu", "dark"));
    assert!(!current(&tester, "menu", "browser"));
}

#[tokio::test]
async fn a_notebook_chosen_down_the_side_shows_its_note() {
    let mut tester = notes().await;

    tester.click("page:notebooks:personal").await;

    tester
        .assert_updated("page:notebooks")
        .assert_text("page:title", "Birthdays")
        .assert_text("page:text", "Ana in March, Luis in June.");
    assert!(current(&tester, "notebooks", "personal"));
    assert!(!current(&tester, "notebooks", "work"));
}

#[tokio::test]
async fn the_commands_work_without_javascript() {
    let mut tester = notes().await;
    tester.set_javascript(false);

    tester.click("page:menu:delete").await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text("page:last", "The text is deleted.")
        .assert_text("page:saved", "no");
    assert_eq!(enabled(&tester, "menu", "save"), Some(true));

    tester.click("page:notebooks:ideas").await;

    tester.assert_text("page:title", "A garden");
}

#[tokio::test]
async fn the_notebook_speaks_english_spanish_french_and_german() {
    for (language, title, export, nothing, untitled, new, no, exported) in [
        (
            "en",
            "Notes",
            "Export",
            "Nothing done yet.",
            "Untitled",
            "A new note.",
            "no",
            "«Untitled» exported as PDF.",
        ),
        (
            "es",
            "Notas",
            "Exportar",
            "Aún no se ha hecho nada.",
            "Sin título",
            "Una nota nueva.",
            "no",
            "«Sin título» exportada como PDF.",
        ),
        (
            "fr",
            "Notes",
            "Exporter",
            "Rien n’a encore été fait.",
            "Sans titre",
            "Une nouvelle note.",
            "non",
            // The tester's text collapses white space, the no-break spaces of French too.
            "« Sans titre » exportée en PDF.",
        ),
        (
            "de",
            "Notizen",
            "Exportieren",
            "Noch nichts getan.",
            "Ohne Titel",
            "Eine neue Notiz.",
            "nein",
            "„Ohne Titel“ als PDF exportiert.",
        ),
    ] {
        let mut tester = Tester::new(app(Mode::Development));
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<NotesPage>(()).await;
        tester
            .assert_contains(&format!("<html lang=\"{language}\" "))
            .assert_contains(&format!("<title>{title}</title>"))
            .assert_contains(&format!("<span class=\"antilia-menu-label\">{export}</span>"))
            .assert_text("page:last", nothing);
        assert!(bar(&tester, "menu").contains(&format!("aria-label=\"{title}\"")));

        tester.click("page:menu:new").await;
        tester
            .assert_text("page:title", untitled)
            .assert_text("page:saved", no)
            .assert_text("page:last", new);
        tester.click("page:menu:pdf").await;
        tester.assert_text("page:last", exported);
    }
}

#[tokio::test]
async fn what_a_command_did_shows_in_the_language_of_each_render() {
    let mut tester = Tester::new(app(Mode::Development));
    tester.set_header(ACCEPT_LANGUAGE, "en");
    tester.start::<NotesPage>(()).await;
    tester.click("page:menu:new").await;
    tester.assert_text("page:last", "A new note.");

    // The page keeps what the command did as a text in no language (#243): the same version, shown again to a browser
    // that asks for Spanish, says it in Spanish.
    tester.set_header(ACCEPT_LANGUAGE, "es").reload().await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text("page:last", "Una nota nueva.");
}

#[test]
fn every_language_has_every_text() {
    texts().check().unwrap();
}
