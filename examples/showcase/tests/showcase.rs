//! The showcase, driven with the tester.

use bails::Mode;
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use showcase::catalog::{Category, DEMOS, Demo, Status};
use showcase::{
    DatePickerPage, DoubleSubmitPage, DropdownPage, HomePage, LANGUAGES, MenusPage, ModalDialogPage, NotificationsPage,
    Place, TabsPage, WizardPage, app, texts,
};
use site_bar::COOKIE;

fn showcase() -> Tester {
    Tester::new(app(Mode::Development))
}

async fn home() -> Tester {
    let mut tester = showcase();
    tester.start::<HomePage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

async fn dropdowns() -> Tester {
    let mut tester = showcase();
    tester.start::<DropdownPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

async fn dates() -> Tester {
    let mut tester = showcase();
    tester.start::<DatePickerPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

async fn toasts() -> Tester {
    let mut tester = showcase();
    tester.start::<NotificationsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

async fn team() -> Tester {
    let mut tester = showcase();
    tester.start::<ModalDialogPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The notifications the answer, or the page loaded, shows by its calls.
fn shown(tester: &Tester) -> Vec<String> {
    tester
        .calls()
        .into_iter()
        .filter(|call| call.name == "antilia.notifications.show")
        .map(|call| call.args[0].to_string())
        .collect()
}

fn notifications(tester: &Tester) -> String {
    tester
        .element("notifications")
        .expect("the notifications")
        .html()
        .to_owned()
}

fn open(tester: &Tester, path: &str) -> bool {
    tester
        .element(path)
        .is_some_and(|dialog| dialog.html().contains("modal-dialog-overlay"))
}

#[test]
fn the_texts_are_complete() {
    texts().check().expect("the texts are complete");
}

#[test]
fn the_demos_are_those_of_advanced_widgets_then_the_basics() {
    let ids: Vec<&str> = DEMOS.iter().map(|demo| demo.id).collect();
    assert_eq!(
        ids[..33],
        [
            "address-book",
            "json-grid",
            "bean-grid",
            "json-infinite-list",
            "tree",
            "tree-grid",
            "master-detail",
            "progress-bar",
            "notifications",
            "popovers",
            "dropdown",
            "autocomplete",
            "palette",
            "date-picker",
            "buttons",
            "downloads",
            "upload",
            "resumable-upload",
            "code-editor",
            "rich-text-editor",
            "ckeditor",
            "wizard",
            "double-submit",
            "scrollbar",
            "split-panel",
            "resizable",
            "tabs",
            "menus",
            "breadcrumbs",
            "modal-dialog",
            "desktop",
            "theme-editor",
            "looks",
        ]
    );
    assert!(DEMOS[33..].iter().all(|demo| demo.category == Category::Basics));
    let shown: Vec<&str> = Demo::shown().map(|demo| demo.id).collect();
    assert_eq!(
        shown,
        [
            "notifications",
            "dropdown",
            "date-picker",
            "wizard",
            "double-submit",
            "tabs",
            "menus",
            "modal-dialog"
        ]
    );
}

#[tokio::test]
async fn the_home_page_lists_every_demo_by_category() {
    let tester = home().await;

    for category in Category::ALL {
        tester.assert_text(
            &format!("categories:{}:category", category.key()),
            &capitalized(category.key()),
        );
        for demo in category.demos() {
            let entry = format!("categories:{}:demos:{}:entry", category.key(), demo.id);
            match demo.status {
                Status::Shown { path, .. } => {
                    tester.assert_attribute(&entry, "href", path);
                    tester.assert_attribute(&entry, "class", "index__link");
                }
                Status::Coming { issue } => {
                    tester.assert_attribute(
                        &entry,
                        "href",
                        &format!("https://github.com/reiern70/bails/issues/{issue}"),
                    );
                    tester.assert_attribute(&entry, "class", "index__link index__link--coming");
                }
            }
        }
    }
    tester
        .assert_text("demo_count", "8")
        .assert_text("look_count", "4")
        .assert_text("theme_count", "12")
        .assert_contains("<span class=\"index__name\">Dropdown</span>")
        .assert_contains("data-description=\"A drop-down in the colors of the theme");
}

/// `examples` as `Examples`.
fn capitalized(key: &str) -> String {
    let mut letters = key.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

#[tokio::test]
async fn the_details_of_a_demo_open_in_a_dialog() {
    let mut tester = home().await;

    tester.click("categories:forms:demos:dropdown:details_open").await;
    tester
        .assert_updated("details")
        .assert_text("details:details_title", "Dropdown")
        .assert_text("details:details_badge", "Works without JavaScript too")
        .assert_contains("Dropdown and MultiDropdown of antilia-widgets are drop-downs")
        .assert_contains("href=\"/dropdown\"");

    tester.click("categories:forms:demos:autocomplete:details_open").await;
    tester
        .assert_text("details:details_title", "Autocomplete")
        .assert_text("details:details_badge", "Coming: its issue tells how far it is")
        .assert_contains("See issue #449 &rarr;")
        .assert_contains("href=\"https://github.com/reiern70/bails/issues/449\"");
}

#[tokio::test]
async fn what_runs_where_opens_from_the_home_page_and_the_footer() {
    for path in ["runs_where_open", "runs_where_link"] {
        let mut tester = home().await;
        tester.click(path).await;
        tester.assert_updated("runs_where");
        for demo in &DEMOS {
            tester.assert_text(&format!("runs_where:support:{}:link", demo.id), &name(demo));
        }
        tester
            .assert_attribute("runs_where:support:dropdown:link", "href", "/dropdown")
            .assert_text("runs_where:support:dropdown:bails", "Yes")
            .assert_text("runs_where:support:dropdown:without_javascript", "Yes")
            .assert_attribute("runs_where:support:dropdown:bails", "class", "support support--yes")
            .assert_text("runs_where:support:tree:bails", "Coming")
            .assert_attribute("runs_where:support:tree:bails", "class", "support support--no")
            .assert_attribute(
                "runs_where:support:tree:link",
                "href",
                "https://github.com/reiern70/bails/issues/114",
            );
    }
}

fn name(demo: &Demo) -> String {
    let key = format!("{} = ", demo.name_key());
    include_str!("../texts/en.ftl")
        .lines()
        .find_map(|line| line.strip_prefix(&key))
        .expect("every demo has a name")
        .to_owned()
}

#[tokio::test]
async fn a_theme_or_a_look_chosen_is_kept_in_the_sites_cookie_and_the_page_loads_in_it() {
    let mut tester = home().await;
    tester.assert_contains("<html lang=\"en\" class=\"antilia-theme antilia-theme-browser antilia-look-antilia\"");

    tester.take_set_cookies();
    tester.fire_with("theme", "change", &[("theme", "dark")]).await;
    assert_eq!(tester.cookie(COOKIE), Some("dark.antilia"));
    tester.assert_contains("class=\"antilia-theme antilia-theme-dark antilia-look-antilia\"");

    tester.fire_with("look", "change", &[("look", "daisyui")]).await;
    assert_eq!(tester.cookie(COOKIE), Some("dark.daisyui"));

    // Teal and the compound look, which the other examples do not know.
    tester.fire_with("theme", "change", &[("theme", "teal")]).await;
    tester
        .fire_with("look", "change", &[("look", "bootstrap color:antilia size:antilia")])
        .await;
    assert_eq!(tester.cookie(COOKIE), Some("teal.bootstrap+color:antilia+size:antilia"));

    for page in ["/", "/dropdown", "/date-picker"] {
        tester.get(page).await;
        tester
            .assert_contains("class=\"antilia-theme demo-theme-teal antilia-look-bootstrap antilia-look-antilia\"")
            .assert_contains("data-antilia-look=\"bootstrap color:antilia size:antilia\"")
            .assert_contains("<option value=\"teal\" selected")
            .assert_contains("<option value=\"bootstrap color:antilia size:antilia\" selected");
    }
}

#[tokio::test]
async fn a_cookie_the_showcase_does_not_know_leaves_the_default() {
    let mut tester = showcase();
    for value in ["x.y", "", "teal", "navy.bootstrap+x", "teal.bootstrap+color:x"] {
        tester.set_cookie(COOKIE, value);
        tester.start::<HomePage>(()).await;
        tester.assert_contains("class=\"antilia-theme antilia-theme-browser antilia-look-antilia\"");
    }
}

#[tokio::test]
async fn the_language_chosen_loads_the_page_in_it() {
    let mut tester = dropdowns().await;

    tester.fire_with("language", "change", &[("language", "de")]).await;
    tester
        .assert_contains("<html lang=\"de\"")
        .assert_text("demo_title", "Auswahlliste")
        .assert_contains("<title>Auswahlliste · Antilia Widgets</title>");

    tester.get("/").await;
    tester
        .assert_contains("<html lang=\"de\"")
        .assert_text("categories:basics:category", "Grundlagen");
}

#[tokio::test]
async fn every_page_speaks_the_language_asked() {
    for (language, title, demo_title, back) in [
        ("en", "Dropdown · Antilia Widgets", "Dropdown", "All demos"),
        ("de", "Auswahlliste · Antilia Widgets", "Auswahlliste", "Alle Demos"),
        (
            "es",
            "Lista desplegable · Antilia Widgets",
            "Lista desplegable",
            "Todas las demos",
        ),
        (
            "fr",
            "Liste déroulante · Antilia Widgets",
            "Liste déroulante",
            "Toutes les démos",
        ),
    ] {
        let mut tester = showcase();
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<DropdownPage>(()).await;
        tester
            .assert_contains(&format!("<html lang=\"{language}\""))
            .assert_contains(&format!("<title>{title}</title>"))
            .assert_text("demo_title", demo_title)
            .assert_contains(&format!("{back}</a>"));
    }
    assert_eq!(LANGUAGES, ["en", "de", "es", "fr"]);
}

#[tokio::test]
async fn a_demo_links_its_neighbours_and_its_code_and_tells_what_it_is_about() {
    let mut tester = dropdowns().await;
    tester
        .assert_attribute("next", "href", "/date-picker")
        .assert_text("next", "Date and time pickers ›")
        .assert_attribute(
            "code",
            "href",
            "https://github.com/reiern70/bails/blob/main/examples/showcase/src/dropdown.rs",
        )
        .assert_attribute("previous", "href", "/notifications")
        .assert_text("previous", "‹ Notifications");

    tester.click("about_open").await;
    tester
        .assert_updated("about")
        .assert_text("about:about_title", "Dropdown")
        .assert_contains("The countries chosen most come first");

    let tester = dates().await;
    tester
        .assert_attribute("previous", "href", "/dropdown")
        .assert_text("previous", "‹ Dropdown")
        .assert_attribute("next", "href", "/wizard")
        .assert_text("next", "Wizard ›");

    let tester = toasts().await;
    tester.assert_not_contains("bails:path=\"previous\"");
    let tester = team().await;
    tester.assert_not_contains("bails:path=\"next\"");
}

#[tokio::test]
async fn the_drop_downs_are_told_below_the_form() {
    let mut tester = dropdowns().await;
    tester.assert_text(
        "choices",
        "Size M, country Germany; skills: Rust, Bails; languages: nothing.",
    );

    tester.fire_with("form:size", "change", &[("size", "XL")]).await;
    tester.assert_updated("choices").assert_text(
        "choices",
        "Size XL, country Germany; skills: Rust, Bails; languages: nothing.",
    );

    tester
        .form("form")
        .select("size", "XL")
        .select("country", "ES")
        .select_many("languages", &["fr", "de"])
        .submit_with("send")
        .await;
    tester.assert_contains("Sent: Size XL, country Spain; skills: Rust, Bails; languages: German, French.");
}

#[tokio::test]
async fn a_unit_is_chosen_in_a_dialog() {
    let mut tester = dropdowns().await;
    tester.assert_text(
        "unit",
        "Unit of measure: Kilogram (kg): the base unit of mass of the International System of Units, 1,000 grams",
    );

    tester.click("choose_unit").await;
    tester.assert_updated("unit_dialog");
    tester
        .form("unit_dialog:unit_form")
        .select("unit_choice", "kWh")
        .submit_with("choose")
        .await;
    tester.assert_updated("unit").assert_text(
        "unit",
        "Unit of measure: Kilowatt-hour (kWh): 1,000 watt-hours, for the electricity a home or a business uses",
    );
}

#[tokio::test]
async fn the_dates_are_told_below_the_form() {
    let mut tester = dates().await;
    tester.assert_contains("Born May 17, 1990; contract from nothing;");

    tester
        .fire_with("form:departure", "change", &[("departure", "2030-02-03T09:30")])
        .await;
    tester
        .assert_updated("choices")
        .assert_contains("departure Feb 3, 2030, 9:30\u{202f}AM.");

    tester
        .fire_with("form:calendar_locale", "change", &[("calendar_locale", "de-DE")])
        .await;
    tester.assert_updated("form");
}

#[tokio::test]
async fn an_address_without_a_page_answers_not_found_in_the_language_asked() {
    for (language, title) in [
        ("en", "Page not found"),
        ("de", "Seite nicht gefunden"),
        ("es", "Página no encontrada"),
        ("fr", "Page introuvable"),
    ] {
        let mut tester = showcase();
        tester.set_header(ACCEPT_LANGUAGE, language);
        let fetched = tester.fetch_url("/no-such-page").await;
        assert_eq!(fetched.status(), StatusCode::NOT_FOUND);
        let html = fetched.text();
        assert!(html.contains(&format!("<html lang=\"{language}\"")), "{html}");
        assert!(html.contains(&format!("<h1>{title}</h1>")), "{html}");
        assert!(html.contains("href=\"/\""), "{html}");
    }
}

#[tokio::test]
async fn a_notification_chosen_is_shown_via_ajax() {
    let mut tester = toasts().await;
    tester
        .assert_value("show_form:title", "Saved")
        .assert_value("show_form:message", "The changes were saved.")
        .assert_attribute("notifications", "data-antilia-notifications", "top-right");

    tester
        .form("show_form")
        .select("kind", "warning")
        .fill("title", "Careful")
        .fill("message", "Mind the <b>step</b>.")
        .select("timeout", "0")
        .submit_with("show")
        .await;
    let shown = shown(&tester);
    assert_eq!(shown.len(), 1, "{shown:?}");
    for part in [
        "\"type\":\"warning\"",
        "\"title\":\"Careful\"",
        "\"body\":\"Mind the <b>step</b>.\"",
        "\"timeout\":0",
    ] {
        assert!(shown[0].contains(part), "{part} in {}", shown[0]);
    }
}

#[tokio::test]
async fn a_position_chosen_loads_the_page_with_the_notifications_there() {
    let mut tester = toasts().await;
    tester
        .form("show_form")
        .select("position", "bottom-left")
        .submit_with("show")
        .await;
    tester.reload().await;
    tester.assert_attribute("notifications", "data-antilia-notifications", "bottom-left");
}

#[tokio::test]
async fn a_notification_comes_over_a_redirect() {
    let mut tester = toasts().await;
    tester
        .form("show_form")
        .fill("title", "Welcome back")
        .submit_with("show_after_redirect")
        .await;
    let shown = shown(&tester);
    assert!(shown.iter().any(|shown| shown.contains("Welcome back")), "{shown:?}");
}

#[tokio::test]
async fn the_feedback_messages_are_notifications() {
    let mut tester = toasts().await;
    tester.form("save_form").submit_with("save").await;
    assert!(
        notifications(&tester).contains("Name&#39; is required.")
            || notifications(&tester).contains("Name' is required."),
        "{}",
        notifications(&tester)
    );

    tester.form("save_form").fill("name", "Ada").submit_with("save").await;
    assert!(
        notifications(&tester).contains("Hello, Ada! Your name was saved."),
        "{}",
        notifications(&tester)
    );
}

#[tokio::test]
async fn a_member_is_added_edited_and_deleted_in_a_dialog() {
    let mut tester = team().await;
    tester
        .assert_text("team:members:1:name", "Ada Lovelace")
        .assert_text("team:members:1:role", "Development")
        .assert_attribute("team:members:1:edit", "aria-label", "Edit Ada Lovelace")
        .assert_invisible("team:empty");
    assert!(!open(&tester, "member_dialog"));

    tester.click("add").await;
    assert!(open(&tester, "member_dialog"));
    tester.assert_text("member_dialog:member_title", "New member");
    tester
        .form("member_dialog:member_form")
        .fill("name", "Barbara Liskov")
        .fill("email", "barbara@example.com")
        .select("role", "tester")
        .submit_with("save")
        .await;
    assert!(!open(&tester, "member_dialog"));
    tester
        .assert_updated("team")
        .assert_text("team:members:5:name", "Barbara Liskov")
        .assert_text("team:members:5:role", "Testing");
    assert!(notifications(&tester).contains("Added Barbara Liskov."));

    tester.click("team:members:5:edit").await;
    tester
        .assert_text("member_dialog:member_title", "Edit Barbara Liskov")
        .assert_value("member_dialog:member_form:email", "barbara@example.com");
    tester
        .form("member_dialog:member_form")
        .select("role", "manager")
        .submit_with("save")
        .await;
    tester.assert_text("team:members:5:role", "Management");
    assert!(notifications(&tester).contains("Saved Barbara Liskov."));

    tester.click("team:members:1:delete").await;
    assert!(open(&tester, "delete_dialog"));
    tester.assert_text("delete_dialog:question", "Delete Ada Lovelace from the team?");
    tester.click("delete_dialog:confirm").await;
    assert!(!open(&tester, "delete_dialog"));
    tester.assert_updated("team").assert_not_contains("Ada Lovelace</td>");
    assert!(notifications(&tester).contains("Deleted Ada Lovelace."));
}

#[tokio::test]
async fn a_member_refused_stays_in_the_open_dialog() {
    let mut tester = team().await;
    tester.click("add").await;
    tester
        .form("member_dialog:member_form")
        .fill("email", "nope")
        .submit_with("save")
        .await;
    assert!(open(&tester, "member_dialog"));
    tester
        .assert_updated("member_dialog:member_form")
        .assert_not_updated("team")
        .assert_attribute("member_dialog:member_form:name", "aria-invalid", "true")
        .assert_attribute("member_dialog:member_form:email", "aria-invalid", "true");
    let html = notifications(&tester);
    assert!(
        html.contains("Name&#39; is required.") || html.contains("Name' is required."),
        "{html}"
    );
    assert!(
        html.contains("nope&#39; is not a valid email address.")
            || html.contains("nope' is not a valid email address."),
        "{html}"
    );
}

#[tokio::test]
async fn the_options_shape_the_nested_dialogs() {
    let mut tester = team().await;
    tester.fire_with("options:close_on_escape", "change", &[]).await;
    tester.fire_with("options:close_button", "change", &[]).await;
    tester.fire_with("options:size", "change", &[("size", "large")]).await;
    tester
        .fire_with("options:width", "change", &[("width", "40 bananas")])
        .await;
    tester.assert_updated("options:width");
    assert!(notifications(&tester).contains("Width of its own takes a number and a CSS unit"));
    tester.fire_with("options:width", "change", &[("width", "40em")]).await;

    tester.click("options:open").await;
    assert!(open(&tester, "dialog_1"));
    tester
        .assert_text("dialog_1:title", "Dialog 1")
        .assert_no_attribute("dialog_1", "data-close-on-escape")
        .assert_attribute("dialog_1", "data-width", "40em")
        .assert_invisible("dialog_1:cross");

    tester.click("dialog_1:nested").await;
    assert!(open(&tester, "dialog_1:dialog_2"));
    tester.click("dialog_1:dialog_2:nested").await;
    assert!(open(&tester, "dialog_1:dialog_2:dialog_3"));
    tester
        .assert_text("dialog_1:dialog_2:dialog_3:title", "Dialog 3")
        .assert_text(
            "dialog_1:dialog_2:dialog_3:text",
            "Three dialogs deep, as deep as this demo goes. Close them one by one.",
        );

    tester.click("dialog_1:dialog_2:dialog_3:ok").await;
    assert!(!open(&tester, "dialog_1:dialog_2:dialog_3"));
    assert!(open(&tester, "dialog_1:dialog_2"));
}

#[tokio::test]
async fn an_invoice_is_issued_once_however_it_is_sent() {
    let mut tester = showcase();
    tester.start::<DoubleSubmitPage>(()).await;
    tester
        .assert_value("form:customer", "Acme Ltd.")
        .assert_value("form:amount", "120.00")
        .assert_text("form:total", "145.20 with VAT")
        .assert_visible("issued:none")
        .assert_invisible("issued:table");

    tester.fire_with("form:amount", "change", &[("amount", "200")]).await;
    tester
        .assert_updated("form:total")
        .assert_text("form:total", "242.00 with VAT");

    tester.form("form").fill("amount", "200").submit_with("issue").await;
    tester
        .assert_updated("issued")
        .assert_text("issued:table:invoices:1:customer", "Acme Ltd.")
        .assert_text("issued:table:invoices:1:amount", "200.00");

    tester.form("form").fill("amount", "0").submit_with("issue").await;
    tester.assert_attribute("form:amount", "aria-invalid", "true");
    assert!(
        notifications(&tester).contains("must be between"),
        "{}",
        notifications(&tester)
    );
}

#[tokio::test]
async fn the_tabs_keep_the_tab_chosen_in_the_address_and_redraw_in_the_design_chosen() {
    let mut tester = showcase();
    tester.start::<TabsPage>(showcase::Chosen::default()).await;
    tester
        .assert_text(
            "cases:documents_case:status",
            "Type in a document and save it; the tab chosen is in the page's address.",
        )
        .assert_contains(">notes.txt<")
        .assert_contains(">January<")
        .assert_contains("Made for tabs along the top");

    tester
        .fire_with("cases:designs_case:form:vertical", "change", &[])
        .await;
    tester.assert_updated("cases:designs_case:settings");
    tester
        .fire_with("cases:designs_case:form:design", "change", &[("design", "underline")])
        .await;
    tester.assert_updated("cases:designs_case:settings");

    tester
        .form("cases:documents_case:documents:notes:form")
        .fill("text", "Buy bread")
        .submit_with("save")
        .await;
    assert!(
        notifications(&tester).contains("Saved notes.txt."),
        "{}",
        notifications(&tester)
    );

    let mut tester = showcase();
    tester
        .start::<TabsPage>(showcase::Chosen {
            case: Some("months_case".into()),
            month: Some("march".into()),
            ..showcase::Chosen::default()
        })
        .await;
    tester.assert_text(
        "cases:months_case:months:march:text",
        "The figures of March. More tabs than fit: the button at the end of the tabs opens a menu of them all.",
    );
}

#[tokio::test]
async fn the_menus_tell_the_item_chosen() {
    let mut tester = showcase();
    tester.start::<MenusPage>(Place::default()).await;
    tester.assert_status(StatusCode::OK);
    tester
        .assert_text(
            "cases:application_case:application_status",
            "Choose an item: those with an arrow open a submenu.",
        )
        .assert_contains(">Open recent<")
        .assert_contains(">report.md<");

    tester.click("cases:application_case:application:save").await;
    tester
        .assert_updated("cases:application_case:application_status")
        .assert_text(
            "cases:application_case:application_status",
            "You chose File › Save, via Ajax.",
        );

    tester.click("cases:application_case:application:report").await;
    tester.assert_text(
        "cases:application_case:application_status",
        "You chose File › Open recent › report.md, via Ajax.",
    );

    tester.click("cases:application_case:application:start-again").await;
    tester.assert_text(
        "cases:application_case:application_status",
        "You chose File › Start again: the page was loaded anew.",
    );

    tester.click("cases:settings_case:preview:settings:copy").await;
    tester.assert_text(
        "cases:settings_case:settings_status",
        "You chose Edit › Copy, via Ajax.",
    );
    tester
        .fire_with("cases:settings_case:form:vertical", "change", &[])
        .await;
    tester.assert_updated("cases:settings_case:preview");
}

#[tokio::test]
async fn the_navigation_marks_the_section_in_the_address() {
    let mut tester = showcase();
    tester
        .start::<MenusPage>(Place {
            section: Some("laptops".into()),
            ..Place::default()
        })
        .await;
    tester
        .assert_text("cases:navigation_case:where", "You are at Products › Laptops.")
        .assert_contains("section=laptops. Bookmark it")
        .assert_contains("/menus?case=navigation_case&amp;section=chargers");
    let navigation = tester
        .element("cases:navigation_case:navigation")
        .expect("the navigation")
        .html()
        .to_owned();
    let current = navigation.find("aria-current=\"page\"").expect("a current item");
    let laptops = navigation.find("section=laptops").expect("the laptops");
    assert!(laptops < current && current - laptops < 200, "{navigation}");
}

#[tokio::test]
async fn the_side_bar_shows_the_view_chosen() {
    let mut tester = showcase();
    tester.start::<MenusPage>(Place::default()).await;
    tester.assert_text("cases:sidebar_case:content:heading", "Reports › Sales");
    tester.click("cases:sidebar_case:sidebar:last-year").await;
    tester
        .assert_updated("cases:sidebar_case:sidebar")
        .assert_updated("cases:sidebar_case:content")
        .assert_text("cases:sidebar_case:content:heading", "Reports › Archive › Last year");
}

#[tokio::test]
async fn the_key_of_mosquitoes_branches_on_the_answers() {
    let mut tester = showcase();
    tester.start::<WizardPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
        .assert_text("key:form:title", "Couplet 1")
        .assert_contains("The palps of the female, beside the proboscis:");

    tester.form("key:form").submit_with("next").await;
    tester.assert_text("key:form:title", "Couplet 1");
    assert!(
        tester.element("key:form").unwrap().html().contains("is required"),
        "{}",
        tester.element("key:form").unwrap().html()
    );

    tester
        .form("key:form")
        .select("body:couplet_1:answer", "b")
        .submit_with("next")
        .await;
    tester.assert_text("key:form:title", "Couplet 2");
    tester
        .form("key:form")
        .select("body:couplet_2:answer", "a")
        .submit_with("next")
        .await;
    tester.assert_text("key:form:title", "Couplet 3");
    tester
        .form("key:form")
        .select("body:couplet_3:answer", "b")
        .submit_with("next")
        .await;
    tester
        .assert_text("key:form:title", "Aedes albopictus")
        .assert_text("key:form:body:aedes_albopictus:route", "Your answers: 1b → 2a → 3b");

    tester.form("key:form").submit_with("finish").await;
    assert!(
        notifications(&tester).contains("Identified as Aedes albopictus."),
        "{}",
        notifications(&tester)
    );
    tester.assert_text("key:form:title", "Couplet 1");
}

#[tokio::test]
async fn the_image_card_is_described_or_given_a_text() {
    let mut tester = showcase();
    tester.start::<WizardPage>(()).await;
    tester.assert_text("card:form:title", "What to do with the picture");
    tester
        .form("card:form")
        .select("body:way:choice", "caption")
        .submit_with("next")
        .await;
    tester.assert_text("card:form:title", "A text over the picture");
    tester
        .form("card:form")
        .fill("body:caption:text", "Hello hills")
        .select("body:caption:position", "bottom")
        .submit_with("next")
        .await;
    tester
        .assert_text("card:form:title", "Preview of the card")
        .assert_text("card:form:body:preview:text", "Hello hills")
        .assert_invisible("card:form:body:preview:description");
    tester.form("card:form").submit_with("finish").await;
    assert!(
        notifications(&tester).contains("The card is ready."),
        "{}",
        notifications(&tester)
    );
    tester.assert_text("card:form:title", "What to do with the picture");
}
