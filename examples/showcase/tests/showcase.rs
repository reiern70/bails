//! The showcase, driven with the tester.

use std::future::poll_fn;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use antilia_widgets::crud::{DELETE_ACTION, EDIT_ACTION, NEW_ACTION};
use antilia_widgets::infinite_list::TOP_CALL;
use antilia_widgets::table::{
    ACTION_EVENT, CLEAR_SELECTION_ACTION, DESELECT_ACTION, MORE_ACTION, NEXT_PAGE_ACTION, RESIZE_COLUMNS_ACTION,
    ROWS_PER_PAGE_ACTION, SELECT_ACTION, SELECT_PAGE_ACTION,
};
use bails::session::{EXPIRY_META, WARNING_META};
use bails::{App, Body, Component, Error, ErrorKind, Mode, Page, PageContext};
use bails_test::{StatusCode, Tester};
use http::header::{ACCEPT_LANGUAGE, CONTENT_DISPOSITION};
use http::{Method, Request};
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use showcase::catalog::{Category, DEMOS, Demo, Status};
use showcase::{
    AddressBookPage, AskingInDevelopment, AutocompletePage, BeanGridPage, ButtonsPage, CodeEditorPage, DatePickerPage,
    DesktopPage, DoubleSubmitPage, DownloadsPage, DropdownPage, FieldsPage, FormsPage, HomePage, JsonGridPage,
    JsonListPage, LANGUAGES, LabelsPage, LazyPanelPage, LinksPage, LinksWindowPage, ListsPage, LoggedOutPage,
    LooksPage, LooksParams, MasterDetailPage, MenusPage, ModalDialogPage, NotificationsPage, NotificationsParams,
    PalettePage, PanelsPage, PartialUpdatesPage, Place, PopoversPage, ProgressBarPage, Protections, ResizablePage,
    ResumableUploadPage, RichTextEditorPage, ScrollbarPage, SplitPanelPage, TabsPage, ThemeEditorPage, TreeGridPage,
    TreePage, UploadPage, ValidationPage, WizardPage, app, app_keeping_uploads, texts,
};
use site_bar::COOKIE;
use tower_service::Service;

fn showcase() -> Tester {
    Tester::new(app(Mode::Development))
}

/// A folder for one test's uploads, whose bytes count against the store's limit, removed when dropped.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn uploading() -> (Tester, Scratch) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = Scratch(std::env::temp_dir().join(format!(
        "bails-showcase-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    (Tester::new(app_keeping_uploads(Mode::Development, &folder.0)), folder)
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
    tester.start::<NotificationsPage>(NotificationsParams::default()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

async fn team() -> Tester {
    let mut tester = showcase();
    tester.start::<ModalDialogPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The notifications the server writes in the stack of the render (#278): those of the Ajax answer's update of the
/// notifications, or of the page.
fn shown(tester: &Tester) -> Vec<String> {
    // The stack of the render, in the Ajax answer's update of it, or in the page.
    let incoming = "bails:path=\"notifications:dismiss:incoming\"";
    let html = match tester
        .ajax_answer()
        .filter(|answer| answer.redirect.is_none() && !answer.reload)
    {
        Some(answer) => answer
            .updates
            .iter()
            .find_map(|update| update.html.split_once(incoming).map(|(_, rest)| rest.to_owned()))
            .unwrap_or_default(),
        None => tester
            .element("notifications:dismiss:incoming")
            .map(|element| element.html().to_owned())
            .unwrap_or_default(),
    };
    let html = html.split("<template").next().unwrap_or_default();
    let between = |text: &str, start: &str, end: &str| {
        text.split_once(start)
            .and_then(|(_, rest)| rest.split_once(end))
            .map_or(String::new(), |(inside, _)| inside.to_owned())
    };
    html.split("<div class=\"antilia-notification ")
        .skip(1)
        .map(|notification| {
            let kind = between(notification, "data-type=\"", "\"");
            let body = between(notification, "class=\"antilia-notification-body\">", "</div>");
            {
                let title = between(notification, "class=\"antilia-notification-title\"", "</span>");
                let title = title.split_once('>').map_or("", |(_, title)| title);
                let timeout = between(notification, "data-timeout=\"", "\"");
                let position = between(notification, "data-position=\"", "\"");
                let body = body
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&quot;", "\"")
                    .replace("&#39;", "'")
                    .replace("&amp;", "&");
                serde_json::json!({
                    "type": kind,
                    "title": title,
                    "body": body,
                    "timeout": timeout.parse::<u64>().ok(),
                    "position": position,
                })
                .to_string()
            }
        })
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
        ids[..34],
        [
            "address-book",
            "shop",
            "json-grid",
            "bean-grid",
            "crud",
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
    assert!(DEMOS[34..].iter().all(|demo| demo.category == Category::Basics));
    let shown: Vec<&str> = Demo::shown().map(|demo| demo.id).collect();
    assert_eq!(
        shown,
        [
            "address-book",
            "shop",
            "json-grid",
            "bean-grid",
            "crud",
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
            "labels",
            "links",
            "forms",
            "fields",
            "validation",
            "lists",
            "panels",
            "partial-updates",
            "lazy-panel"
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
        .assert_text("demo_count", "43")
        .assert_text("look_count", "4")
        .assert_text("theme_count", "12")
        .assert_contains("<span class=\"index__name\">Dropdown</span></a>")
        .assert_contains("data-description=\"A drop-down in the colors of the theme")
        .assert_contains("data-image=\"/_bails/showcase/pictures/images/demos/dropdown-")
        .assert_not_contains("Works without JavaScript too");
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
        .assert_invisible("details:details_badge")
        .assert_contains("Dropdown and MultiDropdown of antilia-widgets are drop-downs")
        .assert_contains("href=\"/dropdown\"");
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
            .assert_text("runs_where:support:dropdown:without_javascript", "Yes");
    }
}

#[test]
fn every_demo_shown_has_a_screenshot_for_the_home_page() {
    for demo in &DEMOS {
        let picture = showcase::pictures::of(demo);
        assert_eq!(picture.is_some(), demo.path().is_some(), "{}", demo.id);
        if let Some(picture) = picture {
            let bytes = picture.bytes();
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "{}", demo.id);
            assert_eq!(&bytes[16..24], [0, 0, 2, 128, 0, 0, 1, 144], "{}: 640 by 400", demo.id);
        }
    }
}

#[tokio::test]
async fn the_home_page_opens_a_connection_and_tells_whether_it_is_live() {
    for (language, connecting, live) in [
        ("en", "Connecting", "Live"),
        ("de", "Verbinde", "Live"),
        ("es", "Conectando", "En vivo"),
        ("fr", "Connexion", "En direct"),
    ] {
        let mut tester = showcase();
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.get("/").await;
        tester
            .assert_contains("data-bails-push=")
            .assert_contains(&format!("<span class=\"ws-status__connecting\">{connecting}</span>"))
            .assert_contains(&format!("<span class=\"ws-status__live\">{live}</span>"));
    }
}

#[tokio::test]
async fn the_content_keeps_off_the_title_where_advanced_widgets_demo_has_its_tabs() {
    let mut tester = showcase();
    for (path, gap) in [("/dropdown", true), ("/address-book", false)] {
        tester.get(path).await;
        assert_eq!(tester.html().contains("demo__gap"), gap, "{path}");
    }
}

/// The title of the page, for the demos that Advanced Widgets' demo titles otherwise than it names them.
#[tokio::test]
async fn a_page_titled_otherwise_than_its_demo_shows_its_title_and_is_linked_by_its_name() {
    for (language, title, name) in [
        ("en", "Modal Dialog Example", "Modal Dialog"),
        ("de", "Beispiel für einen modalen Dialog", "Modaler Dialog"),
        ("es", "Ejemplo de diálogo modal", "Diálogo modal"),
        ("fr", "Exemple de boîte de dialogue modale", "Boîte de dialogue modale"),
    ] {
        let mut tester = showcase();
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.get("/modal-dialog").await;
        tester
            .assert_contains(&format!("<title>{title} · Bails Widgets (BW)</title>"))
            .assert_contains(&format!(">{title}</span></h1>"));
        tester.get("/").await;
        tester.assert_contains(name).assert_not_contains(title);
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
    tester.assert_contains(
        "<html lang=\"en\" class=\"antilia-theme antilia-theme-default antilia-look-antilia antilia-page-loading\"",
    );

    tester.take_set_cookies();
    tester.fire_with("theme", "change", &[("theme", "dark")]).await;
    assert_eq!(tester.cookie(COOKIE), Some("dark.antilia"));
    tester.assert_contains("class=\"antilia-theme antilia-theme-dark antilia-look-antilia antilia-page-loading\"");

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
            .assert_contains("class=\"antilia-theme demo-theme-teal antilia-look-bootstrap antilia-look-antilia antilia-page-loading\"")
            .assert_contains("data-antilia-look=\"bootstrap color:antilia size:antilia\"")
            .assert_contains("<option value=\"teal\" selected")
            .assert_contains("<option value=\"bootstrap color:antilia size:antilia\" selected");
    }
}

#[tokio::test]
async fn every_page_is_veiled_until_its_modules_have_started_as_advanced_widgets_demo() {
    let mut tester = home().await;
    for page in ["/", "/dropdown", "/resizable"] {
        tester.get(page).await;
        tester.assert_status(StatusCode::OK);
        let html = tester.html();
        let tag = &html[html.find("<html").expect("an <html>")..];
        let tag = &tag[..tag.find('>').expect("its start tag ends")];
        assert!(tag.contains(" antilia-page-loading\""), "{page}: {tag}");
        for asset in [
            "/page-loading-veil-",
            "/page-loading-veil-noscript-",
            "/widgets/modules/page-loading-veil-",
        ] {
            assert!(html.contains(asset), "{page}: {asset}");
        }
    }
    tester.fire_with("theme", "change", &[("theme", "dark")]).await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    let updates = serde_json::to_string(&answer.updates).expect("the updates are JSON");
    assert!(!updates.contains("antilia-page-loading"), "{updates}");
}

#[tokio::test]
async fn a_cookie_the_showcase_does_not_know_leaves_the_default() {
    let mut tester = showcase();
    for value in ["x.y", "", "teal", "navy.bootstrap+x", "teal.bootstrap+color:x"] {
        tester.set_cookie(COOKIE, value);
        tester.start::<HomePage>(()).await;
        tester
            .assert_contains("class=\"antilia-theme antilia-theme-default antilia-look-antilia antilia-page-loading\"");
    }
}

#[tokio::test]
async fn the_language_chosen_loads_the_page_in_it() {
    let mut tester = dropdowns().await;

    tester.fire_with("language", "change", &[("language", "de")]).await;
    tester
        .assert_contains("<html lang=\"de\"")
        .assert_text("demo_title", "Auswahlliste")
        .assert_contains("<title>Auswahlliste · Bails Widgets (BW)</title>");

    tester.get("/").await;
    tester
        .assert_contains("<html lang=\"de\"")
        .assert_text("categories:basics:category", "Grundlagen");
}

#[tokio::test]
async fn every_page_speaks_the_language_asked() {
    for (language, title, demo_title, back) in [
        ("en", "Dropdown · Bails Widgets (BW)", "Dropdown", "All demos"),
        ("de", "Auswahlliste · Bails Widgets (BW)", "Auswahlliste", "Alle Demos"),
        (
            "es",
            "Lista desplegable · Bails Widgets (BW)",
            "Lista desplegable",
            "Todas las demos",
        ),
        (
            "fr",
            "Liste déroulante · Bails Widgets (BW)",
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
async fn every_page_warns_before_its_session_ends_in_its_language_but_the_one_it_then_goes_to() {
    for (language, warning, title) in [
        ("en", "Your session is about to end", "Signed out"),
        ("de", "Ihre Sitzung läuft gleich ab", "Abgemeldet"),
        ("es", "Su sesión está a punto de terminar", "Sesión cerrada"),
        ("fr", "Votre session va bientôt prendre fin", "Déconnecté"),
    ] {
        let mut tester = showcase();
        tester.set_header(ACCEPT_LANGUAGE, language);
        for page in ["/", "/dropdown"] {
            tester.get(page).await;
            tester.assert_status(StatusCode::OK).assert_contains(WARNING_META);
            tester.assert_contains(warning);
        }
        tester.start::<LoggedOutPage>(()).await;
        tester
            .assert_status(StatusCode::OK)
            .assert_contains(&format!("<title>{title} · Bails Widgets (BW)</title>"))
            .assert_contains(&format!("<h1>{title}</h1>"));
        assert!(!tester.html().contains(WARNING_META), "{language}");
        assert!(!tester.html().contains(EXPIRY_META), "{language}");
    }
}

#[tokio::test]
async fn every_page_shows_it_is_bails_widgets_in_its_title_header_and_footer() {
    let paths = DEMOS.iter().filter_map(|demo| match demo.status {
        Status::Shown { path, .. } => Some(path),
        Status::Coming { .. } => None,
    });
    for path in std::iter::once("/").chain(paths) {
        for language in ["en", "de", "es"] {
            let mut tester = showcase();
            tester.set_header(ACCEPT_LANGUAGE, language);
            tester.get(path).await;
            tester
                .assert_status(StatusCode::OK)
                .assert_contains(" · Bails Widgets (BW)</title>".trim_start_matches(match path {
                    "/" => " · ",
                    _ => "",
                }))
                .assert_contains("Ernesto Reinaldo Barreiro. ")
                .assert_contains("</svg>\n<span>Bails Widgets (BW)</span>")
                .assert_contains("<span class=\"footer__brand\">Bails Widgets (BW)</span>");
        }
    }
}

#[tokio::test]
async fn a_demo_links_its_neighbours_and_its_code_and_tells_what_it_is_about() {
    let mut tester = dropdowns().await;
    tester
        .assert_attribute("next", "href", "/autocomplete")
        .assert_text("next", "Autocomplete ›")
        .assert_attribute(
            "code",
            "href",
            "https://github.com/reiern70/bails/blob/main/examples/showcase/src/dropdown.rs",
        )
        .assert_attribute("previous", "href", "/popovers")
        .assert_text("previous", "‹ Popovers");

    tester.click("about_open").await;
    tester
        .assert_updated("about")
        .assert_text("about:about_title", "Dropdown")
        .assert_contains("The countries chosen most come first");

    let tester = dates().await;
    tester
        .assert_attribute("previous", "href", "/palette")
        .assert_text("previous", "‹ Palette")
        .assert_attribute("next", "href", "/buttons")
        .assert_text("next", "Buttons ›");

    let tester = toasts().await;
    tester
        .assert_attribute("previous", "href", "/progress-bar")
        .assert_text("previous", "‹ Progress Bar");
    let tester = team().await;
    tester
        .assert_attribute("next", "href", "/desktop")
        .assert_text("next", "Desktop ›");
    let mut tester = showcase();
    tester.start::<LooksPage>(LooksParams::default()).await;
    tester
        .assert_attribute("previous", "href", "/theme-editor")
        .assert_attribute("next", "href", "/labels")
        .assert_text("next", "Labels ›");
    let mut tester = showcase();
    tester.start::<ValidationPage>(()).await;
    tester
        .assert_attribute("previous", "href", "/fields")
        .assert_attribute("next", "href", "/lists");
    let mut tester = showcase();
    tester.start::<PartialUpdatesPage>(()).await;
    tester
        .assert_attribute("previous", "href", "/panels")
        .assert_attribute("next", "href", "/lazy-panel");
    tester.get("/lazy-panel").await;
    tester
        .assert_attribute("previous", "href", "/partial-updates")
        .assert_not_contains("bails:path=\"next\"");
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

async fn palettes() -> Tester {
    let mut tester = showcase();
    tester.start::<PalettePage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

#[tokio::test]
async fn the_palettes_are_told_below_the_form_and_sent() {
    let mut tester = palettes().await;
    tester
        .assert_text("choices", "Skills: Rust, Bails; columns: Name, Country, Email.")
        .assert_text(
            "form:cases:many_case:countries_chosen",
            "3 chosen: Germany, Spain, Uruguay.",
        )
        .assert_attribute("previous", "href", "/autocomplete")
        .assert_attribute("next", "href", "/date-picker")
        .assert_contains(">Columns left out<")
        .assert_contains(">In the report<");
    let disabled = tester
        .element("form:cases:disabled_case:disabled")
        .expect("the disabled one")
        .html()
        .to_owned();
    assert!(disabled.contains("antilia-palette-disabled"), "{disabled}");

    // The columns in the order sent; unordered, in the order of the choices again.
    tester
        .fire_with(
            "form:cases:ordered_case:columns",
            "change",
            &[
                ("cases:ordered_case:columns", "email"),
                ("cases:ordered_case:columns", "name"),
            ],
        )
        .await;
    tester
        .assert_updated("choices")
        .assert_text("choices", "Skills: Rust, Bails; columns: Email, Name.");
    tester.fire_with("form:cases:ordered_case:ordered", "change", &[]).await;
    tester
        .assert_updated("form:cases:ordered_case:columns")
        .assert_text("choices", "Skills: Rust, Bails; columns: Name, Email.");
    let columns = tester
        .element("form:cases:ordered_case:columns")
        .expect("the columns")
        .html()
        .to_owned();
    assert!(!columns.contains("antilia-palette-ordered"), "{columns}");

    // No filter for the skills once the check box says so.
    assert!(
        tester
            .element("form:cases:unordered_case:skills")
            .expect("the skills")
            .html()
            .contains("antilia-palette-filter")
    );
    tester
        .fire_with("form:cases:unordered_case:filterable", "change", &[])
        .await;
    tester.assert_updated("form:cases:unordered_case:skills");
    assert!(
        !tester
            .element("form:cases:unordered_case:skills")
            .expect("the skills")
            .html()
            .contains("antilia-palette-filter")
    );

    tester
        .fire_with(
            "form:cases:many_case:countries",
            "change",
            &[("cases:many_case:countries", "UY")],
        )
        .await;
    tester.assert_text("form:cases:many_case:countries_chosen", "1 chosen: Uruguay.");

    tester
        .form("form")
        .select_many("cases:unordered_case:skills", &["css", "sql"])
        .submit_with("send")
        .await;
    tester.assert_contains("Sent: Skills: CSS, SQL; columns: Name, Email.");

    let mut tester = showcase();
    tester.set_header(ACCEPT_LANGUAGE, "fr");
    tester.start::<PalettePage>(()).await;
    tester
        .assert_contains("<title>Palette · Bails Widgets (BW)</title>")
        .assert_contains(">Dans n’importe quel ordre<")
        .assert_text(
            "form:cases:many_case:countries_chosen",
            "3 choisis : Allemagne, Espagne, Uruguay.",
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
    tester
        .assert_updated("form")
        .assert_contains("value=\"17.05.1990\"")
        .assert_contains("<li>Dezember</li>");

    tester
        .fire_with("form:calendar_locale", "change", &[("calendar_locale", "ja-JP")])
        .await;
    tester
        .assert_updated("form")
        .assert_contains("value=\"1990/05/17\"")
        .assert_contains("<li>12月</li>");
}

#[tokio::test]
async fn a_time_alone_is_told_below_the_form_and_refused_out_of_its_range() {
    let mut tester = dates().await;
    tester.assert_contains("The shop opens at 9:30\u{202f}AM and closes at 6:00\u{202f}PM;");

    tester.fire_with("form:opens", "change", &[("opens", "08:15")]).await;
    tester
        .assert_updated("choices")
        .assert_contains("The shop opens at 8:15\u{202f}AM and");

    tester.form("form").fill("opens", "06:45").submit_with("send").await;
    tester
        .assert_contains("Shop opens must be 7:00\u{202f}AM or later.")
        .assert_not_contains("Sent: ");

    tester.click("about_open").await;
    tester
        .assert_updated("about")
        .assert_contains("The TimeField takes a time of day alone")
        .assert_contains("The ZonedDatePicker takes a moment");
}

#[tokio::test]
async fn a_moment_is_picked_on_the_clock_of_the_zone_chosen() {
    let mut tester = dates().await;
    tester
        .fire_with("form:call", "change", &[("call", "2030-02-03T09:30")])
        .await;
    tester
        .assert_updated("choices")
        .assert_contains("the video call, in UTC: Feb 3, 2030, 8:30\u{202f}AM.");

    // The moment stays, on the clock of the other zone.
    tester
        .fire_with("form:call_zone", "change", &[("call_zone", "Asia/Tokyo")])
        .await;
    tester
        .assert_updated("form:call")
        .assert_contains("value=\"2030-02-03T17:30\"")
        .assert_contains(">Asia/Tokyo</span>");

    tester
        .fire_with("form:call", "change", &[("call", "2030-02-03T18:00")])
        .await;
    tester.assert_contains("the video call, in UTC: Feb 3, 2030, 9:00\u{202f}AM.");
}

/// A page that fails as its path says.
struct FailingPage;

#[derive(Serialize, Deserialize)]
struct Failing {
    how: String,
}

impl Page for FailingPage {
    type Params = Failing;
    type State = Failing;

    async fn init(params: Failing, _cx: &PageContext<'_>) -> bails::Result<Failing> {
        let kind = match params.how.as_str() {
            "forbidden" => ErrorKind::Forbidden,
            _ => ErrorKind::Internal,
        };
        Err(Error::new(kind, "the cellar is flooded"))
    }

    fn build(_state: &Failing) -> Box<dyn Component<Failing>> {
        unreachable!("the page always fails")
    }
}

#[tokio::test]
async fn the_error_pages_have_the_frame_of_the_others_in_the_theme_look_and_language_chosen() {
    for (url, status, titles) in [
        (
            "/no-such-page",
            StatusCode::NOT_FOUND,
            [
                "Page not found",
                "Seite nicht gefunden",
                "Página no encontrada",
                "Page introuvable",
            ],
        ),
        (
            "/tree?s=1.1",
            StatusCode::GONE,
            [
                "This page has expired",
                "Diese Seite ist abgelaufen",
                "Esta página ha caducado",
                "Cette page a expiré",
            ],
        ),
        (
            "/failing/forbidden",
            StatusCode::FORBIDDEN,
            ["Not allowed", "Nicht erlaubt", "No permitido", "Non autorisé"],
        ),
        (
            "/failing/internal",
            StatusCode::INTERNAL_SERVER_ERROR,
            [
                "Something went wrong",
                "Etwas ist schiefgegangen",
                "Algo ha fallado",
                "Une erreur est survenue",
            ],
        ),
    ] {
        for (language, title) in ["en", "de", "es", "fr"].into_iter().zip(titles) {
            let app = showcase::builder(Mode::Production)
                .mount::<FailingPage>("/failing/{how}")
                .build();
            let mut tester = Tester::new(app);
            tester
                .set_header(ACCEPT_LANGUAGE, language)
                .set_cookie(COOKIE, "dark.daisyui");
            tester.get(url).await;
            tester.assert_status(status);
            let html = tester.html();
            let tag = &html[html.find("<html").unwrap()..];
            let tag = &tag[..tag.find('>').unwrap()];
            assert!(tag.contains(&format!("lang=\"{language}\"")), "{tag}");
            assert!(tag.contains("antilia-theme-dark"), "{tag}");
            assert!(tag.contains("data-antilia-look=\"daisyui\""), "{tag}");
            assert!(html.contains(&format!(">{title}</h1>")), "{html}");
            assert!(html.contains("class=\"topbar__settings\""), "{html}");
            assert!(html.contains("<footer class=\"footer\">"), "{html}");
            assert!(!html.contains("cellar"), "{html}");
            assert_eq!(html.contains("href=\"/tree\""), status == StatusCode::GONE, "{html}");
        }
    }
}

#[tokio::test]
async fn the_theme_is_chosen_on_an_error_page() {
    let mut tester = showcase();
    tester.get("/no-such-page").await;
    tester.assert_status(StatusCode::NOT_FOUND);

    tester.fire_with("theme", "change", &[("theme", "dark")]).await;

    assert_eq!(tester.cookie(COOKIE), Some("dark.antilia"));
    tester.assert_contains("Page not found");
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
async fn a_position_chosen_goes_with_the_notification_and_the_page_stays() {
    let mut tester = toasts().await;
    tester
        .form("show_form")
        .select("position", "middle-left")
        .submit_with("show")
        .await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert!(answer.redirect.is_none() && !answer.reload);
    let shown = shown(&tester);
    assert_eq!(shown.len(), 1);
    assert!(shown[0].contains("\"position\":\"middle-left\""), "{}", shown[0]);
    tester.reload().await;
    tester.assert_attribute("notifications", "data-antilia-notifications", "top-right");
}

#[tokio::test]
async fn a_note_in_html_is_cleaned_and_written_by_the_server_and_close_all_closes_them() {
    let mut tester = toasts().await;
    tester
        .form("show_form")
        .select("kind", "note")
        .fill(
            "message",
            "Mind the <strong>step</strong><img src=x onerror=alert(1)><script>alert(1)</script>.",
        )
        .check("markup", true)
        .submit_with("show")
        .await;
    assert_eq!(shown(&tester).len(), 1, "the server writes it");
    let html = notifications(&tester);
    assert!(
        html.contains("Mind the <strong>step</strong>") && !html.contains("onerror") && !html.contains("<script>alert"),
        "the message's HTML, cleaned: {html}"
    );
    assert!(
        html.contains("antilia-notification antilia-notification-note"),
        "{html}"
    );
    assert!(html.contains("<template data-antilia-notification=\"note\">"), "{html}");

    tester.click("show_form:close_all").await;
    let prepended: Vec<_> = tester.prepended().into_iter().map(|call| call.name).collect();
    assert_eq!(prepended, ["antilia.notifications.close-all"]);
}

#[tokio::test]
async fn a_notification_comes_over_a_redirect() {
    let mut tester = toasts().await;
    tester
        .form("show_form")
        .fill("title", "Welcome back")
        .select("position", "bottom-left")
        .submit_with("show_after_redirect")
        .await;
    let shown = shown(&tester);
    assert!(shown.iter().any(|shown| shown.contains("Welcome back")), "{shown:?}");
    tester.assert_value("show_form:position", "bottom-left");
}

#[tokio::test]
async fn a_note_in_html_comes_over_a_redirect_cleaned() {
    let mut tester = toasts().await;
    tester
        .form("show_form")
        .select("kind", "note")
        .fill(
            "message",
            "Mind the <strong>step</strong><img src=x onerror=alert(1)><script>alert(1)</script>.",
        )
        .check("markup", true)
        .submit_with("show_after_redirect")
        .await;
    let html = notifications(&tester);
    assert!(
        html.contains("Mind the <strong>step</strong>") && !html.contains("onerror") && !html.contains("<script>alert"),
        "the message's HTML, cleaned: {html}"
    );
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
async fn the_team_is_the_sessions_and_a_page_behind_it_says_who_is_gone() {
    let mut tester = team().await;
    tester.fire_with("options:draggable", "change", &[]).await;
    let behind = tester.url().to_owned();
    assert!(behind.contains("?s="), "{behind}");

    tester.start::<ModalDialogPage>(()).await;
    tester.click("team:members:1:delete").await;
    tester.click("delete_dialog:confirm").await;
    tester.click("team:members:2:edit").await;
    tester
        .form("member_dialog:member_form")
        .fill("name", "Rear Admiral Hopper")
        .submit_with("save")
        .await;
    tester.start::<ModalDialogPage>(()).await;
    tester
        .assert_not_contains("Ada Lovelace</td>")
        .assert_text("team:members:2:name", "Rear Admiral Hopper");

    tester.get(&behind).await;
    tester.assert_text("team:members:1:name", "Ada Lovelace");
    tester.click("team:members:2:edit").await;
    tester
        .assert_text("member_dialog:member_title", "Edit Rear Admiral Hopper")
        .assert_value("member_dialog:member_form:name", "Rear Admiral Hopper");
    tester.click("team:members:1:edit").await;
    tester
        .assert_updated("team")
        .assert_not_contains("Ada Lovelace</td>")
        .assert_text("team:members:2:name", "Rear Admiral Hopper");
    assert!(notifications(&tester).contains("That member no longer exists."));

    team().await.assert_text("team:members:1:name", "Ada Lovelace");
}

#[tokio::test]
async fn a_member_refused_stays_in_the_open_dialog_whose_form_shows_why() {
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
    let html = tester
        .element("member_dialog:member_form:feedback")
        .expect("the form's feedback")
        .html()
        .to_owned();
    assert!(
        html.contains("Name&#39; is required.") || html.contains("Name' is required."),
        "{html}"
    );
    assert!(
        html.contains("nope&#39; is not a valid email address.")
            || html.contains("nope' is not a valid email address."),
        "{html}"
    );
    let html = notifications(&tester);
    assert!(
        !html.contains("is required.") && !html.contains("valid email"),
        "the form shows them, not the notifications: {html}"
    );
}

#[tokio::test]
async fn the_options_shape_the_nested_dialogs() {
    let mut tester = team().await;
    tester.assert_attribute("options:width", "placeholder", "40em");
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
    tester.start::<DoubleSubmitPage>(Protections::default()).await;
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
        tester
            .element("form:errors")
            .unwrap()
            .html()
            .contains("must be at least 0.01"),
        "{}",
        tester.element("form:errors").unwrap().html()
    );
    assert!(!notifications(&tester).contains("must be at least 0.01"));

    tester.fire_with("form:amount", "change", &[("amount", "0")]).await;
    tester.assert_updated("form:errors").assert_updated("notifications");
    let errors = tester.element("form:errors").unwrap().html().to_owned();
    assert!(errors.contains("must be at least 0.01"), "{errors}");
    assert!(!notifications(&tester).contains("must be at least 0.01"));
}

#[tokio::test]
async fn the_double_submits_page_loads_anew_without_its_veil_and_with_it_again() {
    let mut tester = showcase();
    const UNVEILED: &str = "<meta name=\"bails-veil\" content=\"none\">";
    tester.start::<DoubleSubmitPage>(Protections::default()).await;
    tester
        .assert_attribute("switches:veil", "checked", "")
        .assert_not_contains("bails-veil");

    tester.fire_with("switches:veil", "change", &[]).await;
    tester.assert_contains(UNVEILED);
    let switch = tester.element("switches:veil").unwrap().html().to_owned();
    assert!(!switch.contains("checked"), "{switch}");

    tester.fire_with("switches:veil", "change", &[("veil", "on")]).await;
    tester
        .assert_attribute("switches:veil", "checked", "")
        .assert_not_contains("bails-veil");
}

#[tokio::test]
async fn the_double_submits_page_loads_anew_with_a_form_that_runs_each_submit() {
    let mut tester = showcase();
    tester.start::<DoubleSubmitPage>(Protections::default()).await;
    tester
        .assert_attribute("switches:version", "checked", "")
        .assert_attribute("form", "data-bails-sent-twice", "refuse");

    tester.fire_with("switches:version", "change", &[]).await;
    tester
        .assert_attribute("form", "data-bails-sent-twice", "run")
        .assert_not_contains("bails-veil");
    let switch = tester.element("switches:version").unwrap().html().to_owned();
    assert!(!switch.contains("checked"), "{switch}");
}

#[tokio::test]
async fn the_tabs_keep_the_tab_chosen_in_the_address_and_redraw_in_the_design_chosen() {
    let settings = "cases:designs_case:settings";
    let mut tester = showcase();
    tester.start::<TabsPage>(showcase::Chosen::default()).await;
    tester
        .assert_text(
            "cases:documents_case:status",
            "Close a document with its ×, Delete or the middle button; one with changes asks first.",
        )
        .assert_contains(">notes.txt<")
        .assert_contains(">January<")
        .assert_contains("Made for tabs along the top");

    tester
        .fire_with("cases:designs_case:form:vertical", "change", &[])
        .await;
    tester.assert_updated(settings);
    tester
        .fire_with("cases:designs_case:form:design", "change", &[("design", "steps")])
        .await;
    tester.assert_updated(settings);

    let mut tester = showcase();
    tester
        .start::<TabsPage>(showcase::Chosen {
            case: Some("months_case".into()),
            month: Some("march".into()),
            ..showcase::Chosen::default()
        })
        .await;
    tester.assert_text(
        "cases:months_case:months:march",
        "The figures of March. More tabs than fit: the button at the end of the tabs opens a menu of them all.",
    );
}

#[tokio::test]
async fn a_document_is_marked_while_it_has_changes_and_asks_before_it_closes() {
    let documents = "cases:documents_case:documents";
    let status = "cases:documents_case:status";
    let dialog = "cases:documents_case:documents:-confirm";
    let mut tester = showcase();
    tester.start::<TabsPage>(showcase::Chosen::default()).await;
    let marked = |tester: &Tester| {
        tester
            .element(&format!("{documents}:-list"))
            .expect("the documents' tabs")
            .html()
            .contains("data-tab=\"notes\" data-modified=\"true\"")
    };
    assert!(!marked(&tester));
    tester
        .fire_with(
            &format!("{documents}:notes:form:text"),
            "input",
            &[("text", "Buy bread\nand butter")],
        )
        .await;
    tester
        .assert_updated(&format!("{documents}:-list"))
        .assert_not_updated(&format!("{documents}:notes"));
    assert!(marked(&tester));

    let about = format!("bails-{documents}:-list.notes.documents-about");
    tester
        .fire_with(
            &format!("{documents}:-list"),
            "click",
            &[("bails-child", about.as_str())],
        )
        .await;
    let info = tester
        .element("cases:documents_case:info")
        .expect("the popover")
        .html()
        .to_owned();
    assert!(
        info.contains("notes.txt: 2 lines, 20 characters; changes not saved."),
        "{info}"
    );

    tester.fire_with(documents, "closing", &[("tab", "notes")]).await;
    assert!(open(&tester, dialog), "the dialog asks");
    tester.assert_contains("The changes in notes.txt are not saved. Close the tab and lose them?");
    assert_eq!(titles(&tester, documents), ["Welcome", "notes.txt", "todo.txt"]);
    tester.fire_with(dialog, "close", &[]).await;
    assert!(!open(&tester, dialog), "kept open");
    assert_eq!(titles(&tester, documents), ["Welcome", "notes.txt", "todo.txt"]);

    tester
        .form(&format!("{documents}:notes:form"))
        .fill("text", "Buy bread\nand butter")
        .submit_with("save")
        .await;
    tester.assert_text(status, "Saved notes.txt.");
    assert!(!marked(&tester));

    tester.fire_with(documents, "closing", &[("tab", "todo")]).await;
    tester.assert_text(status, "The server forgot todo.txt, closed.");
    assert_eq!(titles(&tester, documents), ["Welcome", "notes.txt"]);
    tester.fire_with(documents, "closing", &[("tab", "welcome")]).await;
    tester.assert_status(StatusCode::NOT_FOUND);
}

/// The titles of the tabs at `path`, in order.
fn titles(tester: &Tester, path: &str) -> Vec<String> {
    let list = tester
        .element(&format!("{path}:-list"))
        .unwrap_or_else(|| panic!("the tabs at {path}"));
    let html = list.html();
    html.split("<span class=\"antilia-tab-title\">")
        .skip(1)
        .filter_map(|rest| rest.split('<').next())
        .map(str::to_owned)
        .collect()
}

#[tokio::test]
async fn the_server_opens_a_document_and_adds_a_section_each_tab_alone() {
    let documents = "cases:documents_case:documents";
    let settings = "cases:designs_case:settings";
    let mut tester = showcase();
    tester.start::<TabsPage>(showcase::Chosen::default()).await;
    assert_eq!(titles(&tester, documents), ["Welcome", "notes.txt", "todo.txt"]);

    tester.click("cases:documents_case:new_document").await;
    tester
        .assert_status(StatusCode::OK)
        .assert_updated(&format!("{documents}:untitled-1"))
        .assert_updated(&format!("{documents}:-list"))
        .assert_not_updated(&format!("{documents}:notes"))
        .assert_not_updated(documents)
        .assert_text("cases:documents_case:status", "Opened untitled-1.txt.");
    assert_eq!(
        titles(&tester, documents),
        ["Welcome", "notes.txt", "todo.txt", "untitled-1.txt"]
    );
    assert_eq!(tester.params::<TabsPage>().document.as_deref(), Some("untitled-1"));
    tester
        .form(&format!("{documents}:untitled-1:form"))
        .fill("text", "A new idea")
        .submit_with("save")
        .await;
    tester.assert_text("cases:documents_case:status", "Saved untitled-1.txt.");

    tester.click("cases:designs_case:new_alert").await;
    tester.click("cases:designs_case:new_alert").await;
    tester
        .assert_updated(&format!("{settings}:-list"))
        .assert_not_updated(settings)
        .assert_not_updated(&format!("{settings}:alerts"));
    assert_eq!(titles(&tester, settings), ["Profile", "Alerts (2)", "Privacy"]);
    tester.fire_with(settings, "select", &[("tab", "alerts")]).await;
    tester.assert_text(
        "cases:designs_case:selected",
        "The server knows the tab selected: Alerts.",
    );
    assert_eq!(titles(&tester, settings), ["Profile", "Alerts", "Privacy"], "seen");
    tester.click("cases:designs_case:new_alert").await;
    tester.click("cases:designs_case:new_alert").await;

    tester.click("cases:designs_case:add_section").await;
    tester
        .assert_updated(&format!("{settings}:security"))
        .assert_updated(&format!("{settings}:-list"))
        .assert_not_updated(settings)
        .assert_invisible("cases:designs_case:add_section");
    assert_eq!(
        titles(&tester, settings),
        ["Profile", "Security", "Alerts (2)", "Privacy"]
    );
    assert_eq!(tester.params::<TabsPage>().setting.as_deref(), Some("security"));
    tester.reload().await;
    assert_eq!(
        titles(&tester, settings),
        ["Profile", "Security", "Alerts (2)", "Privacy"]
    );
}

#[tokio::test]
async fn a_draft_closes_when_the_server_says_so() {
    let drafts = "cases:documents_case:drafts";
    let closing = "cases:documents_case:closing";
    let dialog = "cases:documents_case:drafts:-confirm";
    let mut tester = showcase();
    tester.start::<TabsPage>(showcase::Chosen::default()).await;
    assert_eq!(titles(&tester, drafts), ["Letter", "Export", "Notes"]);
    for draft in ["Letter", "Export", "Notes"] {
        tester.assert_contains(&format!("aria-label=\"Close {draft}\""));
    }

    tester.click(&format!("{drafts}:export:toggle")).await;
    tester
        .assert_text(&format!("{drafts}:export:state"), "Exporting the reports…")
        .assert_text(&format!("{drafts}:export:toggle"), "Stop the export");
    tester.fire_with(drafts, "closing", &[("tab", "export")]).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text(closing, "The export is running: stop it before you close Export.")
        .assert_not_updated(&format!("{drafts}:-list"));
    assert_eq!(titles(&tester, drafts), ["Letter", "Export", "Notes"]);

    tester.click(&format!("{drafts}:export:toggle")).await;
    tester.fire_with(drafts, "closing", &[("tab", "export")]).await;
    tester
        .assert_text(closing, "The server forgot Export, closed.")
        .assert_updated(&format!("{drafts}:-list"));
    assert_eq!(titles(&tester, drafts), ["Letter", "Notes"]);

    // The browser saw changes in the letter; the notes ask with none.
    for (draft, modified, question, left) in [
        (
            "letter",
            "true",
            "The changes in Letter are not saved. Close the tab and lose them?",
            vec!["Notes"],
        ),
        ("notes", "false", "Close Notes? They are not kept.", vec![]),
    ] {
        tester
            .fire_with(drafts, "closing", &[("tab", draft), ("modified", modified)])
            .await;
        assert!(open(&tester, dialog), "the dialog asks over {draft}");
        tester.assert_contains(question);
        tester.click(&format!("{dialog}:discard")).await;
        assert!(!open(&tester, dialog));
        if !left.is_empty() {
            assert_eq!(titles(&tester, drafts), left);
        }
    }
    tester.assert_text(closing, "The server forgot Notes, closed.");
}

#[tokio::test]
async fn the_report_is_rendered_once_the_live_figures_each_time() {
    let reports = "cases:lazy_case:reports";
    let created = "cases:lazy_case:created";
    let mut tester = showcase();
    tester
        .start::<TabsPage>(showcase::Chosen {
            case: Some("lazy_case".into()),
            ..showcase::Chosen::default()
        })
        .await;
    tester
        .assert_text(
            &format!("{reports}:summary"),
            "Rendered with the page, as the panel of every tab is unless it is lazy.",
        )
        .assert_text(created, "Panels created when their tabs were selected: 0.");

    tester.fire_with(reports, "select", &[("tab", "report")]).await;
    tester
        .assert_updated(&format!("{reports}:report"))
        .assert_text(created, "Panels created when their tabs were selected: 1.")
        .assert_text(
            &format!("{reports}:report"),
            "The report, created when you first selected this tab and kept since: panel 1 created.",
        );
    tester.fire_with(reports, "select", &[("tab", "live")]).await;
    tester
        .assert_updated(&format!("{reports}:live"))
        .assert_text(created, "Panels created when their tabs were selected: 2.");
    tester.fire_with(reports, "select", &[("tab", "report")]).await;
    tester
        .assert_not_updated(&format!("{reports}:report"))
        .assert_text(created, "Panels created when their tabs were selected: 2.");
    tester.fire_with(reports, "select", &[("tab", "live")]).await;
    tester.assert_text(created, "Panels created when their tabs were selected: 3.");
}

#[tokio::test]
async fn the_application_menu_tells_the_item_chosen() {
    let application = "cases:application_case:application";
    let status = "cases:application_case:application_status";
    let mut tester = showcase();
    tester.start::<MenusPage>(Place::default()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text(status, "Choose an item: those with an arrow open a submenu.")
        .assert_contains(">Open recent<")
        .assert_contains(">report.md<");

    tester.click(&format!("{application}:save")).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_updated(status)
        .assert_not_updated(application)
        .assert_text(status, "You chose File › Save, via Ajax.");
    tester.click(&format!("{application}:start-again")).await;
    tester.assert_text(
        status,
        "You chose File › Start again, with a request of its own: the page rendered anew.",
    );

    for (item, tooltip) in [("redo", "Nothing to redo"), ("paste", "The clipboard is empty")] {
        let tag = item_tag(&tester, application, item).expect("the item");
        assert!(tag.contains("aria-disabled=\"true\""), "{tag}");
        assert!(
            tester
                .element(application)
                .expect("the menu")
                .html()
                .contains(&format!("title=\"{tooltip}\"")),
            "{tooltip}"
        );
    }
    let cut = item_tag(&tester, application, "cut").expect("Cut");
    assert!(!cut.contains("aria-disabled"), "{cut}");
}

/// The tag of the item `key` of the menu at `path`.
fn item_tag(tester: &Tester, path: &str, key: &str) -> Option<String> {
    let element = tester.element(path)?;
    let html = element.html();
    let at = html.find(&format!("data-menu-item=\"{key}\""))?;
    let start = html[..at].rfind('<')?;
    Some(html[start..at + html[at..].find('>')?].to_owned())
}

#[tokio::test]
async fn the_menus_tell_the_item_chosen() {
    let mut tester = showcase();
    tester.start::<MenusPage>(Place::default()).await;
    tester.assert_status(StatusCode::OK);

    tester.click("cases:settings_case:preview:settings:copy").await;
    tester.assert_text(
        "cases:settings_case:settings_status",
        "You chose Edit › Copy, via Ajax.",
    );
    tester
        .fire_with("cases:settings_case:form:vertical", "change", &[])
        .await;
    tester.assert_updated("cases:settings_case:preview");

    let gallery = "cases:gallery_case:top_designs:bar:menu";
    assert_eq!(current_item(&tester, gallery).as_deref(), Some("dashboard"));
    tester.click(&format!("{gallery}:inventory")).await;
    tester.assert_not_updated(gallery);
    assert_eq!(current_item(&tester, gallery).as_deref(), Some("dashboard"));
}

/// The key of the item the menu at `path` marks as current.
fn current_item(tester: &Tester, path: &str) -> Option<String> {
    let element = tester.element(path)?;
    let html = element.html();
    let current = html.find("aria-current=\"page\"")?;
    let start = html[..current].rfind('<')?;
    let tag = &html[start..current + html[current..].find('>')?];
    let key = tag.find("data-menu-item=\"")? + "data-menu-item=\"".len();
    Some(tag[key..key + tag[key..].find('"')?].to_owned())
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
async fn the_image_card_takes_an_image_shows_it_and_is_described_or_given_a_text() {
    let mut tester = showcase();
    tester.start::<WizardPage>(()).await;
    tester.assert_text("card:form:title", "Upload an image");
    assert!(
        tester.element("card:form:last").unwrap().html().contains("disabled"),
        "Last waits for the way"
    );
    tester.form("card:form").submit_with("next").await;
    tester
        .assert_text("card:form:title", "Upload an image")
        .assert_feedback("card:form:feedback", &["'Image' is required."]);

    let mut uploader = Uploader::named(&tester, "body:upload:image");
    let hills = uploader.upload("sunny_hills.png", PNG).await;
    tester
        .fire_with("card:form", "submit", &[("body:upload:image", &hills), ("next", "")])
        .await;
    tester.assert_text("card:form:title", "What to do with sunny_hills.png");
    let thumbnail = tester.element("card:form:body:way:thumbnail").unwrap();
    let image = tester
        .fetch_url(thumbnail.attribute("src").unwrap().replace("&amp;", "&"))
        .await;
    assert_eq!(image.status(), StatusCode::OK);
    assert_eq!(image.content_type(), Some("image/png"));
    assert_eq!(image.bytes(), PNG);

    tester
        .form("card:form")
        .select("body:way:choice", "caption")
        .submit_with("next")
        .await;
    tester.assert_text("card:form:title", "A text over sunny_hills.png");
    tester.form("card:form").submit_with("own:suggest").await;
    let suggested = tester.element("card:form:body:caption:text").unwrap();
    assert!(
        suggested
            .attribute("value")
            .unwrap()
            .starts_with("sunny hills · 1 × 1 px · "),
        "{}",
        suggested.html()
    );
    tester
        .form("card:form")
        .fill("body:caption:text", "Hello hills")
        .select("body:caption:position", "bottom")
        .submit_with("next")
        .await;
    tester
        .assert_text("card:form:title", "Preview of sunny_hills.png")
        .assert_text("card:form:body:preview:text", "Hello hills")
        .assert_attribute("card:form:body:preview:picture", "alt", "Hello hills")
        .assert_invisible("card:form:body:preview:description");
    tester.form("card:form").submit_with("finish").await;
    assert!(
        notifications(&tester).contains("The card of sunny_hills.png is ready."),
        "{}",
        notifications(&tester)
    );
    tester.assert_text("card:form:title", "Upload an image");
    assert_eq!(
        uploader.head(&format!("/resumable-uploads/{hills}")).await.status,
        StatusCode::NOT_FOUND,
        "the image is deleted with the card"
    );
}

#[tokio::test]
async fn the_image_card_takes_its_image_whole_without_the_client_and_keeps_it_going_back() {
    let mut tester = showcase();
    tester.set_javascript(false);
    tester.start::<WizardPage>(()).await;
    tester
        .form("card:form")
        .attach("body:upload:image", "notes.txt", "text/plain", b"Sunny.")
        .submit_with("next")
        .await;
    tester
        .assert_text("card:form:title", "Upload an image")
        .assert_feedback("card:form:feedback", &["The file is no PNG, JPEG, GIF or WebP image."])
        .assert_invisible("card:form:body:upload:current");
    tester
        .form("card:form")
        .attach("body:upload:image", "hills.png", "image/png", PNG)
        .submit_with("next")
        .await;
    tester.assert_text("card:form:title", "What to do with hills.png");
    tester.form("card:form").submit_with("previous").await;
    tester
        .assert_text("card:form:title", "Upload an image: hills.png")
        .assert_text(
            "card:form:body:upload:current",
            "Uploaded: hills.png. Choose another image to replace it, or go on.",
        );
    tester.form("card:form").submit_with("next").await;
    tester.assert_text("card:form:title", "What to do with hills.png");
}

#[tokio::test]
async fn the_wizards_open_in_dialogs_of_their_own_which_close_on_finish_and_on_cancel() {
    let mut tester = showcase();
    tester.start::<WizardPage>(()).await;
    assert!(tester.element("key_dialog:wizard:form").is_none());
    tester.click("open_key").await;
    tester
        .assert_text("key_dialog:wizard:form:title", "Couplet 1")
        .assert_attribute("key_dialog:wizard:form:title", "aria-level", "1")
        .assert_attribute("key_dialog:wizard:form:cancel", "data-modal-close", "");
    tester
        .form("key_dialog:wizard:form")
        .select("body:couplet_1:answer", "a")
        .submit_with("next")
        .await;
    tester.assert_text("key_dialog:wizard:form:title", "Anopheles");
    tester.form("key_dialog:wizard:form").submit_with("finish").await;
    assert!(
        notifications(&tester).contains("Identified as Anopheles."),
        "{}",
        notifications(&tester)
    );
    assert!(
        tester.element("key_dialog:wizard:form").is_none(),
        "the dialog is closed"
    );
    tester.assert_text("key:form:title", "Couplet 1");

    tester.click("open_card").await;
    tester.assert_text("card_dialog:wizard:form:title", "Upload an image");
    let form = tester.element("card_dialog:wizard:form").unwrap().html().to_owned();
    let mut uploader = Uploader::within(&tester, &form, "body:upload:image");
    let hills = uploader.upload("hills.png", PNG).await;
    tester
        .fire_with(
            "card_dialog:wizard:form",
            "submit",
            &[("body:upload:image", &hills), ("next", "")],
        )
        .await;
    tester
        .assert_text("card_dialog:wizard:form:title", "What to do with hills.png")
        .assert_attribute("card_dialog:wizard:form", "data-modified", "true");
    // Past the first step, it asks before it discards what was entered (#513).
    tester
        .fire_with("card_dialog", "closing", &[("modified", "true")])
        .await;
    let confirm = tester.element("card_dialog:confirm-discard").unwrap().text().to_owned();
    assert!(confirm.contains("Discard what was entered so far?"), "{confirm}");
    assert!(tester.element("card_dialog:wizard:form").is_some(), "the dialog waits");
    tester.click("card_dialog:confirm-discard:discard").await;
    assert!(
        notifications(&tester).contains("The card was cancelled."),
        "{}",
        notifications(&tester)
    );
    assert!(
        tester.element("card_dialog:wizard:form").is_none(),
        "the dialog is closed"
    );
    tester.assert_text("card:form:title", "Upload an image");
}

#[tokio::test]
async fn the_wizards_take_the_settings_suggest_a_text_and_start_again_on_cancel() {
    let mut tester = showcase();
    tester.start::<WizardPage>(()).await;
    tester.assert_contains("In place of the title");
    assert!(tester.element("card:form:own:suggest").is_none());
    let mut uploader = Uploader::named(&tester, "body:upload:image");
    let hills = uploader.upload("hills.png", PNG).await;
    tester
        .fire_with("card:form", "submit", &[("body:upload:image", &hills), ("next", "")])
        .await;
    tester
        .form("card:form")
        .select("body:way:choice", "caption")
        .submit_with("next")
        .await;
    tester
        .form("card:form")
        .fill("body:caption:text", "Hello")
        .submit_with("own:suggest")
        .await;
    tester
        .assert_text("card:form:title", "A text over hills.png")
        .assert_text("card:form:before:crumb:upload:link:label", "Upload an image: hills.png")
        .assert_text("card:form:before:crumb:way:link:label", "What to do with hills.png");
    tester.form("card:form").submit_with("cancel").await;
    assert!(
        notifications(&tester).contains("The card was cancelled."),
        "{}",
        notifications(&tester)
    );
    tester.assert_text("card:form:title", "Upload an image");

    tester
        .fire_with("settings:buttons", "change", &[("buttons", "top")])
        .await;
    tester.assert_updated("key").assert_updated("card");
    assert!(
        tester
            .element("key")
            .unwrap()
            .html()
            .contains("antilia-wizard-buttons-top")
    );
}

/// Whether a notification shown by the last step says `text`.
fn told(tester: &Tester, text: &str) -> bool {
    shown(tester).iter().any(|shown| shown.contains(text))
}

#[tokio::test]
async fn a_download_via_ajax_tells_how_it_went_in_a_notification() {
    let mut tester = showcase();
    tester.start::<DownloadsPage>(()).await;
    tester
        .assert_text("cases:ajax_case:locations:blob", "Into the browser")
        .assert_text("cases:ajax_case:locations:samewindow", "In the same window");

    tester.click("cases:ajax_case:locations:blob").await;
    let file = tester.downloaded().expect("the file");
    assert_eq!(file.status(), StatusCode::OK);
    assert_eq!(file.file_name().as_deref(), Some("countries.csv"));
    assert!(
        file.text()
            .starts_with("\"Code\",\"Name\"\r\n\"AF\",\"Afghanistan\"\r\n"),
        "{}",
        file.text()
    );
    assert!(
        told(&tester, "countries.csv: Into the browser."),
        "{:?}",
        shown(&tester)
    );

    tester
        .fire_with("cases:ajax_case:file", "change", &[("cases:ajax_case:file", "json")])
        .await;
    tester.click("cases:ajax_case:locations:newwindow").await;
    let file = tester.downloaded().expect("the file");
    assert_eq!(file.content_type(), Some("application/json; charset=utf-8"));
    assert_eq!(
        file.header(CONTENT_DISPOSITION),
        Some("inline; filename=\"countries.json\"")
    );
    assert!(
        file.text().contains("\"title\": \"Countries of the world\""),
        "{}",
        file.text()
    );
    assert!(told(&tester, "countries.json: In a new tab."), "{:?}", shown(&tester));

    tester
        .fire_with(
            "cases:ajax_case:answer",
            "change",
            &[("cases:ajax_case:answer", "fails")],
        )
        .await;
    tester.click("cases:ajax_case:locations:iframe").await;
    assert_eq!(
        tester.downloaded().expect("the failure").status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert!(
        told(
            &tester,
            "The server could not send countries.json: Through a hidden iframe."
        ),
        "{:?}",
        shown(&tester)
    );
}

#[tokio::test]
async fn no_button_stays_busy_after_its_download_and_the_same_window_waits_while_the_server_fails() {
    let mut tester = showcase();
    tester.start::<DownloadsPage>(()).await;
    let blob = "cases:ajax_case:locations:blob";
    let same = "cases:ajax_case:locations:samewindow";
    tester.assert_invisible("cases:ajax_case:locations:blocked");
    tester.click(blob).await;
    tester.assert_no_attribute(blob, "aria-busy");

    tester
        .fire_with(
            "cases:ajax_case:answer",
            "change",
            &[("cases:ajax_case:answer", "fails")],
        )
        .await;
    tester.assert_attribute(same, "disabled", "disabled").assert_text(
        "cases:ajax_case:locations:blocked",
        "The button waits while the server fails: the error would take the place of the page.",
    );
}

#[tokio::test]
async fn the_links_lead_to_the_files() {
    let mut tester = showcase();
    tester.start::<DownloadsPage>(()).await;
    tester
        .assert_attribute("cases:links_case:mounted_link", "href", "/files/countries.json")
        .assert_text("cases:links_case:mounted_url", "http://bails.test/files/countries.json")
        .assert_attribute("cases:links_case:open_link", "href", "/files/countries.pdf?open=true")
        .assert_attribute("cases:links_case:static_link", "download", "downloads.png");

    tester.click("cases:links_case:file_link").await;
    let file = tester.downloaded().expect("the file");
    assert_eq!(file.file_name().as_deref(), Some("countries.txt"));
    assert!(
        file.text()
            .starts_with("Countries of the world\n======================\n\nCode  Name\nAF    Afghanistan\n")
    );

    let element = |tester: &Tester, path: &str| {
        let element = tester.element(path).expect("the link");
        element.attribute("href").expect("its URL").to_owned()
    };
    let csv = element(&tester, "cases:links_case:resource_link");
    let file = tester.fetch_url(csv).await;
    assert_eq!(file.file_name().as_deref(), Some("countries.csv"));

    let file = tester.fetch_url("/files/countries.pdf?open=true").await;
    assert_eq!(file.content_type(), Some("application/pdf"));
    assert_eq!(
        file.header(CONTENT_DISPOSITION),
        Some("inline; filename=\"countries.pdf\"")
    );
    assert!(file.bytes().starts_with(b"%PDF-1.4\n"));
    let file = tester.fetch_url("/files/countries.zip").await;
    assert_eq!(file.file_name().as_deref(), Some("countries.zip"));
    assert!(file.bytes().starts_with(b"PK\x03\x04"));
    assert_eq!(
        tester.fetch_url("/files/countries.exe").await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        tester.fetch_url("/files/report.csv").await.status(),
        StatusCode::NOT_FOUND
    );

    let picture = element(&tester, "cases:links_case:static_link");
    assert_eq!(tester.fetch_url(picture).await.content_type(), Some("image/png"));

    tester.set_javascript(false);
    tester.click("cases:links_case:file_link").await;
    assert_eq!(
        tester.downloaded().expect("the file").file_name().as_deref(),
        Some("countries.txt")
    );
}

#[tokio::test]
async fn the_report_a_form_describes_is_downloaded_once_it_is_valid() {
    let mut tester = showcase();
    tester.start::<DownloadsPage>(()).await;
    tester
        .assert_value("cases:form_case:report:title", "Countries of the world")
        .assert_value("cases:form_case:report:rows", "25");

    tester
        .form("cases:form_case:report")
        .fill("title", "")
        .fill("rows", "400")
        .submit_with("download")
        .await;
    assert!(tester.downloaded().is_none());
    assert!(
        notifications(&tester).contains("'Title' is required."),
        "{}",
        notifications(&tester)
    );
    assert!(
        notifications(&tester).contains("'Countries' must be between 1 and 249."),
        "{}",
        notifications(&tester)
    );

    tester
        .form("cases:form_case:report")
        .fill("title", "Países del mundo")
        .select("format", "csv")
        .fill("rows", "3")
        .submit_with("download")
        .await;
    let file = tester.downloaded().expect("the report");
    assert_eq!(file.file_name().as_deref(), Some("paises-del-mundo.csv"));
    assert_eq!(file.text().lines().count(), 4, "{}", file.text());
    assert!(
        told(&tester, "paises-del-mundo.csv: Into the browser."),
        "{:?}",
        shown(&tester)
    );

    tester.form("cases:form_case:report").submit_with("open").await;
    let file = tester.downloaded().expect("the report");
    assert_eq!(
        file.header(CONTENT_DISPOSITION),
        Some("inline; filename=\"paises-del-mundo.csv\"")
    );
    assert!(
        told(&tester, "paises-del-mundo.csv: In a new tab."),
        "{:?}",
        shown(&tester)
    );
}

#[tokio::test]
async fn the_files_speak_the_language_of_the_page() {
    let mut tester = showcase();
    tester.set_header(ACCEPT_LANGUAGE, "es");
    tester.start::<DownloadsPage>(()).await;
    tester.form("cases:form_case:report").submit_with("download").await;
    let file = tester.downloaded().expect("the report");
    assert_eq!(file.file_name().as_deref(), Some("paises-del-mundo.pdf"));
    assert!(
        told(&tester, "paises-del-mundo.pdf: En el navegador."),
        "{:?}",
        shown(&tester)
    );

    let file = tester.fetch_url("/files/countries.txt").await;
    assert!(
        file.text()
            .starts_with("Países del mundo\n================\n\nCódigo  Nombre\n"),
        "{}",
        file.text()
    );
}

/// The first bytes of a PNG image, and a few more.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89";

#[tokio::test]
async fn the_files_of_a_form_sent_via_ajax_are_listed_and_its_picker_emptied() {
    let mut tester = showcase();
    tester.start::<UploadPage>(()).await;
    tester
        .assert_text(
            "cases:form_case:form:limits",
            "Up to 10 files of 10 MB each, 20 MB in all.",
        )
        .assert_contains("Nothing yet: the files the server receives are listed here.");

    tester
        .form("cases:form_case:form")
        .fill("description", "Holidays")
        .attach("files", "notes.txt", "text/plain", b"Sunny.")
        .attach("files", "beach.png", "image/png", PNG)
        .submit_with("ajax_submit")
        .await;
    assert!(told(&tester, "Files received: 2."), "{:?}", shown(&tester));
    tester
        .assert_not_updated("cases:form_case:form:description")
        .assert_text("received:table:files:1:name", "notes.txt")
        .assert_text("received:table:files:1:size", "6 byte")
        .assert_text("received:table:files:1:kind", "text/plain")
        .assert_text("received:table:files:1:way", "Form, via Ajax")
        .assert_text("received:table:files:2:name", "beach.png")
        .assert_text("received:table:files:2:size", "33 byte");

    tester.form("cases:form_case:form").submit_with("ajax_submit").await;
    assert!(told(&tester, "No file was sent."), "{:?}", shown(&tester));
}

/// The token of the letters the panel of `tester`'s page asks, from the URL of their image.
fn asked(tester: &Tester) -> String {
    let element = tester
        .element("upload_gate:captcha_image")
        .expect("the image of the letters");
    let src = element.attribute("src").expect("the image's URL");
    let (_, query) = src.split_once('?').expect("the image's parameters");
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("t="))
        .expect("the token")
        .to_owned()
}

/// The demos take files once the visitor typed the letters of an image (#1179), as Advanced Widgets' demo asks them, in
/// production and here: before, a form that brings them is refused before it is read; a wrong answer asks other letters.
#[tokio::test]
async fn the_demos_take_files_once_the_visitor_typed_the_letters_of_an_image() {
    let mut tester = Tester::new(
        showcase::builder(Mode::Development)
            .extension(AskingInDevelopment)
            .build(),
    );
    tester.start::<UploadPage>(()).await;
    tester.assert_visible("upload_gate");
    assert!(showcase::captcha::letters(&asked(&tester)).is_some());

    tester
        .form("cases:form_case:form")
        .fill("description", "Holidays")
        .attach("files", "notes.txt", "text/plain", b"Sunny.")
        .submit_with("ajax_submit")
        .await;
    tester.assert_status(StatusCode::FORBIDDEN);

    tester.start::<UploadPage>(()).await;
    let first = asked(&tester);

    tester
        .form("upload_gate")
        .fill("captcha_answer", "nope")
        .submit_with("gate_submit")
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_visible("upload_gate")
        .assert_text(
            "upload_gate:gate_error",
            "The letters are not those of the image. Try the new ones.",
        );
    let second = asked(&tester);
    assert_ne!(first, second, "other letters");

    let letters = showcase::captcha::letters(&second).expect("the letters asked");
    tester
        .form("upload_gate")
        .fill("captcha_answer", &letters.to_lowercase())
        .submit_with("gate_submit")
        .await;
    tester.assert_status(StatusCode::OK).assert_invisible("upload_gate");

    tester
        .form("cases:form_case:form")
        .fill("description", "Holidays")
        .attach("files", "notes.txt", "text/plain", b"Sunny.")
        .submit_with("ajax_submit")
        .await;
    assert!(told(&tester, "Files received: 1."), "{:?}", shown(&tester));

    // A page of a demo that takes no files asks nothing; one that does asks no more.
    tester.start::<ButtonsPage>(()).await;
    tester.assert_invisible("upload_gate");
    tester.start::<WizardPage>(()).await;
    tester.assert_invisible("upload_gate");
}

/// The image of the letters is a PNG drawn for each request, of a token the showcase issued and that did not expire.
#[tokio::test]
async fn the_image_of_the_letters_is_drawn_only_for_a_token_the_showcase_issued() {
    let mut tester = Tester::new(
        showcase::builder(Mode::Development)
            .extension(AskingInDevelopment)
            .build(),
    );
    tester.start::<ResumableUploadPage>(()).await;
    tester.assert_visible("upload_gate");
    let token = asked(&tester);
    tester.get(&format!("/captcha?t={token}&dark=true")).await;
    tester.assert_status(StatusCode::OK);
    tester.get(&format!("/captcha?t={}", &token[2..])).await;
    tester.assert_status(StatusCode::NOT_FOUND);
}

/// In development, as the other tests run the showcase, the demos take files from everybody, as they ask nothing.
#[tokio::test]
async fn in_development_the_demos_take_files_without_asking() {
    let mut tester = showcase();
    tester.start::<UploadPage>(()).await;
    tester.assert_invisible("upload_gate");
}

#[tokio::test]
async fn a_file_too_large_is_refused_and_one_file_is_taken_when_asked() {
    let mut tester = showcase();
    tester.start::<UploadPage>(()).await;
    tester
        .form("cases:form_case:form")
        .attach("files", "film.mp4", "video/mp4", vec![0; 10 * 1024 * 1024 + 1])
        .submit_with("ajax_submit")
        .await;
    assert!(
        notifications(&tester).contains("Files takes files of at most 10 MB: film.mp4 is larger."),
        "{}",
        notifications(&tester)
    );
    let refusal = tester
        .calls()
        .into_iter()
        .find(|call| call.name == "antilia.upload.fail")
        .expect("the bar tells why");
    assert_eq!(
        refusal.args[0]["message"],
        "Files takes files of at most 10 MB: film.mp4 is larger."
    );
    tester.assert_contains("Nothing yet: the files the server receives are listed here.");

    let multiple = |tester: &Tester| {
        let picker = tester.element("cases:form_case:form:files").expect("the picker");
        let html = picker.html();
        let input = &html[html.find("<input").expect("the file input")..];
        input[..input.find('>').expect("the end of its tag")].contains(" multiple")
    };
    assert!(multiple(&tester));
    tester.fire_with("cases:form_case:form:several", "change", &[]).await;
    assert!(!multiple(&tester));
    tester
        .form("cases:form_case:form")
        .attach("files", "notes.txt", "text/plain", b"Sunny.")
        .submit_with("ajax_submit")
        .await;
    tester.assert_text("received:table:files:1:name", "notes.txt");
}

#[tokio::test]
async fn a_form_posted_loads_the_page_with_its_files_listed() {
    let mut tester = showcase();
    tester.start::<UploadPage>(()).await;
    tester
        .form("cases:form_case:form")
        .attach("files", "notes.txt", "text/plain", b"Sunny.")
        .submit_with("submit")
        .await;
    assert!(tester.ajax_answer().is_none(), "the page was posted whole (#471)");
    tester
        .assert_text("received:table:files:1:name", "notes.txt")
        .assert_text("received:table:files:1:way", "Form, posted");
}

#[tokio::test]
async fn the_images_dropped_into_a_form_are_sent_with_it() {
    let mut tester = showcase();
    tester.start::<UploadPage>(()).await;
    tester.assert_attribute(
        "cases:drop_case:drop_form:images",
        "data-antilia-file-picker",
        "drop-zone",
    );
    tester
        .form("cases:drop_case:drop_form")
        .attach("images", "notes.txt", "text/plain", b"Sunny.")
        .submit_with("send")
        .await;
    tester.assert_contains("Nothing yet: the files the server receives are listed here.");

    tester
        .form("cases:drop_case:drop_form")
        .attach("images", "beach.png", "image/png", PNG)
        .submit_with("send")
        .await;
    assert!(told(&tester, "Files received: 1."), "{:?}", shown(&tester));
    tester
        .assert_text("received:table:files:1:name", "beach.png")
        .assert_text("received:table:files:1:kind", "image/png")
        .assert_text("received:table:files:1:way", "Dropped into a form");
}

#[tokio::test]
async fn the_files_chosen_are_told_before_they_are_sent() {
    let mut tester = showcase();
    tester.start::<UploadPage>(()).await;
    tester.assert_invisible("cases:form_case:form:selection");
    tester
        .fire_with(
            "cases:form_case:form:files",
            "chosen",
            &[(
                "files",
                r#"[{"name":"notes.txt","size":2048,"type":"text/plain"},{"name":"beach.png","size":1024}]"#,
            )],
        )
        .await;
    tester.assert_text(
        "cases:form_case:form:selection",
        "Chosen: 2 · 3 kB, as the browser told the server before sending anything.",
    );
    let eleven = serde_json::json!(vec![serde_json::json!({ "name": "a.txt", "size": 1024 }); 11]).to_string();
    tester
        .fire_with("cases:form_case:form:files", "chosen", &[("files", &eleven)])
        .await;
    tester.assert_text(
        "cases:form_case:form:selection",
        "Chosen: 11 · 11 kB, as the browser told the server before sending anything. That is more than the form \
         takes: the page does not send it.",
    );
}

/// The calls of the last answer logging the server's hooks.
fn hooks(tester: &Tester) -> Vec<Vec<serde_json::Value>> {
    tester
        .calls()
        .into_iter()
        .filter(|call| call.name == "showcase.upload.hook")
        .map(|call| call.args)
        .collect()
}

#[tokio::test]
async fn the_files_uploaded_to_the_resource_are_listed_and_its_hooks_logged() {
    let mut tester = showcase();
    tester.start::<UploadPage>(()).await;
    tester
        .assert_attribute("cases:resource_case:resource_files", "id", "upload-resource-files")
        .assert_attribute(
            "cases:resource_case:resource_progress",
            "data-antilia-upload-progress",
            "upload-resource-files",
        )
        .assert_attribute("cases:resource_case:buttons:cancel", "disabled", "disabled")
        .assert_attribute("cases:resource_case:buttons:cancel", "data-antilia-upload-bypass", "");

    tester.click("cases:resource_case:buttons:upload").await;
    let calls = tester.calls();
    let names: Vec<&str> = calls.iter().map(|call| call.name.as_str()).collect();
    assert_eq!(names, ["showcase.upload.clear", "antilia.upload.start"]);
    assert_eq!(
        calls[1].args,
        [serde_json::json!({ "id": "upload-resource-files", "leaving": true, "requests": false })]
    );
    tester
        .assert_no_attribute("cases:resource_case:buttons:cancel", "disabled")
        .assert_attribute("cases:resource_case:buttons:upload", "disabled", "disabled");

    let answer = tester
        .post_component_resource("cases:resource_case:resource_files", "upload")
        .attach("files", "notes.txt", "text/plain", b"Sunny.")
        .attach("files", "beach.png", "image/png", PNG)
        .send()
        .await;
    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());
    let receipt: serde_json::Value = answer.json();
    let receipt = receipt["receipt"].as_str().expect("a receipt").to_owned();
    tester
        .fire_with(
            "cases:resource_case:resource_files",
            "uploaded",
            &[("outcome", "done"), ("receipt", &receipt)],
        )
        .await;
    assert!(told(&tester, "Files received: 2."), "{:?}", shown(&tester));
    assert_eq!(
        hooks(&tester),
        [vec![
            serde_json::json!("Server"),
            serde_json::json!("on_success(state, files, cx)"),
            serde_json::json!("2 files received"),
        ]]
    );
    tester
        .assert_text("received:table:files:1:name", "notes.txt")
        .assert_text("received:table:files:1:way", "Resource")
        .assert_text("received:table:files:2:name", "beach.png")
        .assert_text("received:table:files:2:kind", "image/png")
        .assert_no_attribute("cases:resource_case:buttons:upload", "disabled");
}

#[tokio::test]
async fn a_failed_or_canceled_upload_is_logged_and_the_guard_stops_requests_when_ticked() {
    let mut tester = showcase();
    tester.start::<UploadPage>(()).await;
    tester
        .fire_with(
            "cases:resource_case:block_requests",
            "change",
            &[("cases:resource_case:block_requests", "on")],
        )
        .await;
    tester
        .fire_with("cases:resource_case:keep_on_page", "change", &[])
        .await;
    tester.click("cases:resource_case:buttons:upload").await;
    assert_eq!(
        tester.calls()[1].args,
        [serde_json::json!({ "id": "upload-resource-files", "leaving": false, "requests": true })]
    );
    tester.click("cases:resource_case:buttons:cancel").await;
    assert_eq!(tester.calls()[0].name, "antilia.upload.cancel");
    tester
        .fire_with(
            "cases:resource_case:resource_files",
            "uploaded",
            &[("outcome", "canceled")],
        )
        .await;
    assert!(told(&tester, "The upload was canceled."), "{:?}", shown(&tester));
    assert_eq!(hooks(&tester)[0][1], "on_cancel(state, cx)");

    tester
        .fire_with(
            "cases:resource_case:resource_files",
            "uploaded",
            &[("outcome", "failed"), ("status", "0")],
        )
        .await;
    assert_eq!(
        hooks(&tester)[0][2],
        "the user is told: The connection to the server broke off"
    );

    tester.click("cases:resource_case:blocked").await;
    tester.click("cases:resource_case:bypassing").await;
    tester.click("cases:resource_case:bypassing").await;
    tester
        .assert_text("cases:resource_case:blocked_count", "Clicks: 1")
        .assert_text("cases:resource_case:bypassing_count", "Clicks: 2")
        .assert_no_attribute("cases:resource_case:blocked", "data-antilia-upload-bypass");
}

#[tokio::test]
async fn the_files_dropped_on_the_zone_go_to_its_resource_at_once() {
    let mut tester = showcase();
    tester.start::<UploadPage>(()).await;
    tester
        .assert_attribute("cases:drop_case:drop_files", "data-antilia-upload-at-once", "")
        .assert_attribute("cases:drop_case:drop_files", "data-antilia-file-picker", "drop-zone");
    let answer = tester
        .post_component_resource("cases:drop_case:drop_files", "upload")
        .attach("files", "sea.png", "image/png", PNG)
        .send()
        .await;
    let receipt: serde_json::Value = answer.json();
    let receipt = receipt["receipt"].as_str().expect("a receipt").to_owned();
    tester
        .fire_with(
            "cases:drop_case:drop_files",
            "uploaded",
            &[("outcome", "done"), ("receipt", &receipt)],
        )
        .await;
    assert!(hooks(&tester).is_empty(), "the zone logs no hooks");
    tester
        .assert_text("received:table:files:1:name", "sea.png")
        .assert_text("received:table:files:1:way", "Dropped, to a resource");
}

#[tokio::test]
async fn a_file_sent_in_chunks_is_received_with_its_sha256() {
    let (mut tester, _uploads) = uploading();
    tester.start::<ResumableUploadPage>(()).await;
    tester.assert_text(
        "limits",
        "Files of 100 MB at most, sent in chunks of 8 MB, 5 at once at most. The server deletes what it got 30 \
         minutes after the last chunk.",
    );
    let mut uploader = Uploader::of(&tester, "form:uploads");
    let url = uploader.started(11, "hello.txt").await;
    assert_eq!(uploader.patch(&url, 0, b"hello ").await.status, StatusCode::NO_CONTENT);
    assert_eq!(uploader.patch(&url, 6, b"world").await.status, StatusCode::NO_CONTENT);

    tester
        .fire_with("form:uploads", "uploaded", &[("id", &id_of(&url))])
        .await;
    tester
        .assert_text("received:table:files:1:name", "hello.txt")
        .assert_text("received:table:files:1:size", "11 bytes")
        .assert_text(
            "received:table:files:1:sha256",
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9",
        );
    assert_eq!(
        uploader.head(&url).await.status,
        StatusCode::NOT_FOUND,
        "the page deleted it"
    );
}

#[tokio::test]
async fn two_files_go_at_once_and_a_sessions_unfinished_uploads_hold_300_mb_at_most() {
    let (mut tester, _uploads) = uploading();
    tester.start::<ResumableUploadPage>(()).await;
    tester.assert_attribute("form:uploads", "data-at-once", "2");
    let mut uploader = Uploader::of(&tester, "form:uploads");
    let mib = 1024 * 1024;
    for name in ["a.bin", "b.bin", "c.bin"] {
        uploader.started(100 * mib, name).await;
    }
    let refused = uploader.start(1, "d.bin").await;
    assert_eq!(refused.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(refused.header("antilia-upload-error"), Some("antilia-upload-no-room"));
}

#[tokio::test]
async fn an_upload_left_unfinished_is_listed_until_discarded() {
    let (mut tester, _uploads) = uploading();
    tester.start::<ResumableUploadPage>(()).await;
    tester.assert_text("tracked:none", "None.");
    let mut uploader = Uploader::of(&tester, "form:uploads");
    let url = uploader.started(11, "hello.txt").await;
    assert_eq!(uploader.patch(&url, 0, b"hello ").await.status, StatusCode::NO_CONTENT);

    tester.start::<ResumableUploadPage>(()).await;
    let id = id_of(&url);
    tester
        .assert_text(&format!("tracked:uploads:{id}:name"), "hello.txt")
        .assert_text(&format!("tracked:uploads:{id}:progress"), "6 bytes of 11 bytes");

    tester.click(&format!("tracked:uploads:{id}:discard")).await;
    tester.assert_text("tracked:none", "None.");
    assert_eq!(uploader.head(&url).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_chunk_broken_off_is_sent_again_from_where_the_server_got() {
    let (mut tester, _uploads) = uploading();
    tester.start::<ResumableUploadPage>(()).await;
    tester.fire_with("breaking", "change", &[("breaking", "on")]).await;
    let mut uploader = Uploader::of(&tester, "form:uploads");
    let chunk = vec![7; 256 * 1024];
    let length = 3 * chunk.len() as u64;
    let url = uploader.started(length, "large.bin").await;
    let mut offset = 0;
    for _ in 0..2 {
        assert_eq!(
            uploader.patch(&url, offset, &chunk).await.status,
            StatusCode::NO_CONTENT
        );
        offset += chunk.len() as u64;
    }
    assert_eq!(
        uploader.patch(&url, offset, &chunk).await.status,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    offset += chunk.len() as u64 / 2;
    let told = uploader.head(&url).await;
    assert_eq!(told.header("upload-offset"), Some(offset.to_string().as_str()));
    let rest = uploader.patch(&url, offset, &chunk[chunk.len() / 2..]).await;
    assert_eq!(rest.status, StatusCode::NO_CONTENT);
    assert_eq!(rest.header("upload-offset"), Some(length.to_string().as_str()));

    let checked = |tester: &Tester| {
        let breaking = tester.element("breaking").expect("the check box");
        breaking.attribute("checked").is_some()
    };
    tester.start::<ResumableUploadPage>(()).await;
    assert!(checked(&tester), "the session's chunks still break off");
    tester.fire_with("breaking", "change", &[]).await;
    tester.start::<ResumableUploadPage>(()).await;
    assert!(!checked(&tester));
}

/// What the uploader of an upload field sends with: the page's cookies, its request token and the field's grant.
struct Uploader {
    app: App,
    cookies: String,
    token: String,
    grant: String,
}

/// An answer of the server of the uploads.
struct Answered {
    status: StatusCode,
    headers: http::HeaderMap,
}

impl Answered {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }
}

impl Uploader {
    fn of(tester: &Tester, path: &str) -> Self {
        Self::named(tester, path.rsplit(':').next().expect("a path"))
    }

    /// The uploader of the field named `name`, as a field inside a form's component is.
    fn named(tester: &Tester, name: &str) -> Self {
        Self::within(tester, tester.html(), name)
    }

    /// The uploader of the field named `name` in `html`, the element of the form that holds it.
    fn within(tester: &Tester, html: &str, name: &str) -> Self {
        let cookies = ["bails-session", "bails-session-data"]
            .iter()
            .filter_map(|name| tester.cookie(name).map(|value| format!("{name}={value}")))
            .collect::<Vec<_>>()
            .join("; ");
        let token = after(tester.html(), "<meta name=\"bails-token\" content=\"").replace("&amp;", "&");
        let grant = after(html, &format!("<input type=\"hidden\" name=\"{name}.grant\" value=\""));
        Self {
            app: tester.app().clone(),
            cookies,
            token,
            grant,
        }
    }

    async fn send(&mut self, method: Method, url: &str, headers: &[(&str, &str)], body: &[u8]) -> Answered {
        let mut request = Request::builder()
            .method(method)
            .uri(url)
            .header("host", "bails.test")
            .header("origin", "http://bails.test")
            .header("cookie", &self.cookies)
            .header("bails-token", &self.token)
            .header("tus-resumable", "1.0.0");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request.body(Body::from(body.to_vec())).expect("a request");
        let app = &mut self.app;
        poll_fn(|cx| <App as Service<Request<Body>>>::poll_ready(app, cx))
            .await
            .expect("the app is ready");
        let (parts, body) = app.call(request).await.expect("an answer").into_parts();
        body.collect().await.expect("the body");
        Answered {
            status: parts.status,
            headers: parts.headers,
        }
    }

    async fn start(&mut self, length: u64, name: &str) -> Answered {
        let url = format!("/resumable-uploads?grant={}", self.grant);
        let metadata = format!(
            "filename {},filetype {}",
            base64(name),
            base64("application/octet-stream")
        );
        let length = length.to_string();
        self.send(
            Method::POST,
            &url,
            &[("upload-length", &length), ("upload-metadata", &metadata)],
            b"",
        )
        .await
    }

    async fn started(&mut self, length: u64, name: &str) -> String {
        let answer = self.start(length, name).await;
        assert_eq!(answer.status, StatusCode::CREATED);
        answer.header("location").expect("the upload's URL").to_owned()
    }

    async fn patch(&mut self, url: &str, offset: u64, bytes: &[u8]) -> Answered {
        let offset = offset.to_string();
        let headers = [
            ("content-type", "application/offset+octet-stream"),
            ("upload-offset", offset.as_str()),
        ];
        self.send(Method::PATCH, url, &headers, bytes).await
    }

    async fn upload(&mut self, name: &str, bytes: &[u8]) -> String {
        let url = self.started(bytes.len() as u64, name).await;
        assert_eq!(self.patch(&url, 0, bytes).await.status, StatusCode::NO_CONTENT);
        id_of(&url)
    }

    async fn head(&mut self, url: &str) -> Answered {
        self.send(Method::HEAD, url, &[], b"").await
    }
}

/// What `html` holds after `start`, up to the next quote.
fn after(html: &str, start: &str) -> String {
    let at = html.find(start).unwrap_or_else(|| panic!("the page holds {start}")) + start.len();
    html[at..].split('"').next().unwrap_or_default().to_owned()
}

fn base64(text: &str) -> String {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in text.as_bytes().chunks(3) {
        let bits = chunk
            .iter()
            .enumerate()
            .fold(0u32, |bits, (at, byte)| bits | u32::from(*byte) << (16 - 8 * at));
        for at in 0..4 {
            out.push(if at <= chunk.len() {
                DIGITS[(bits >> (18 - 6 * at) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

fn id_of(url: &str) -> String {
    url.rsplit('/').next().unwrap_or_default().to_owned()
}

#[tokio::test]
async fn the_looks_put_the_framework_chosen_in_the_columns_with_its_style_sheet_alone() {
    let mut tester = showcase();
    tester.start::<LooksPage>(LooksParams::default()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_attribute("bootstrap_link", "aria-current", "page")
        .assert_no_attribute("daisyui_link", "aria-current")
        .assert_attribute("antilia", "data-antilia-look", "antilia")
        .assert_attribute("framework", "data-antilia-look", "bootstrap")
        .assert_attribute("mixed", "data-antilia-look", "bootstrap color:antilia size:antilia")
        .assert_attribute("native", "data-antilia-look", "bootstrap")
        .assert_text("framework:title", "Bootstrap look")
        .assert_contains("role=\"tablist\" aria-orientation=\"horizontal\" aria-label=\"Tabs\"")
        .assert_contains("class=\"btn-group\"")
        .assert_contains("/_bails/frameworks/bootstrap.min-")
        .assert_not_contains("/_bails/frameworks/daisyui-");

    let mut tester = showcase();
    tester
        .start::<LooksPage>(LooksParams {
            framework: Some("daisyui".into()),
        })
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_attribute("daisyui_link", "aria-current", "page")
        .assert_no_attribute("bootstrap_link", "aria-current")
        .assert_attribute("framework", "data-antilia-look", "daisyui")
        .assert_attribute("mixed", "data-antilia-look", "daisyui color:antilia size:antilia")
        .assert_text("mixed:title", "daisyUI, Antilia's colors and sizes")
        .assert_contains("class=\"tabs tabs-lift\"")
        .assert_contains("/_bails/frameworks/daisyui-")
        .assert_not_contains("/_bails/frameworks/bootstrap.min-");
}

#[tokio::test]
async fn a_button_of_a_look_tells_its_click_and_each_column_opens_its_own_dialog() {
    let mut tester = showcase();
    tester.start::<LooksPage>(LooksParams::default()).await;

    tester.click("framework:sample:primary").await;
    let told = shown(&tester);
    assert!(told.iter().any(|shown| shown.contains("Clicked: Save")), "{told:?}");

    tester.click("mixed:sample:open_dialog").await;
    tester.assert_updated("mixed:sample:dialog");
    assert!(open(&tester, "mixed:sample:dialog"));
    assert!(!open(&tester, "antilia:sample:dialog"));

    tester.click("antilia:sample:menu:menu-phones").await;
    tester
        .assert_updated("antilia:sample:menu")
        .assert_not_updated("framework:sample:menu");
    assert_eq!(
        current_item(&tester, "antilia:sample:menu").as_deref(),
        Some("menu-phones")
    );
    assert_eq!(
        current_item(&tester, "framework:sample:menu").as_deref(),
        Some("menu-home")
    );
}

async fn studio() -> Tester {
    let mut tester = showcase();
    tester.start::<ThemeEditorPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The class of the theme the preview is drawn in.
fn draft(tester: &Tester) -> String {
    let preview = tester.element("preview").expect("the preview");
    let class = preview.attribute("class").unwrap_or_default();
    class
        .split(' ')
        .find(|class| class.starts_with("antilia-edit-"))
        .unwrap_or_default()
        .to_owned()
}

/// The URL of the style sheet of the theme edited.
fn sheet(tester: &Tester) -> String {
    let sheet = tester.element("editor:sheet").expect("the editor's style sheet");
    sheet.attribute("href").unwrap_or_default().to_owned()
}

#[tokio::test]
async fn a_color_edited_draws_the_preview_again_in_the_theme_edited() {
    let mut tester = studio().await;
    let class = draft(&tester);
    let before = sheet(&tester);
    assert!(!class.is_empty(), "{}", tester.html());

    tester
        .fire_with(
            "editor:form:properties:primary:picker",
            "input",
            &[("properties:primary:picker", "#1f2a5c")],
        )
        .await;

    tester.assert_updated("preview").assert_updated("editor:sheet");
    assert_eq!(draft(&tester), class);
    assert_ne!(sheet(&tester), before);
    let css = tester.fetch_url(sheet(&tester)).await;
    assert!(
        css.text().contains("--antilia-theme-primary: #1f2a5c;"),
        "{}",
        css.text()
    );
    assert!(css.text().contains(&class), "{}", css.text());
}

#[tokio::test]
async fn a_theme_chosen_above_the_editor_is_the_page_s_and_the_editor_s() {
    let mut tester = studio().await;
    let before = sheet(&tester);
    tester.fire_with("start:theme", "change", &[("theme", "dark")]).await;
    tester.assert_value("theme", "dark").assert_value("start:theme", "dark");
    assert_ne!(sheet(&tester), before);
    tester.get("/theme-editor").await;
    tester.assert_value("theme", "dark");
}

#[tokio::test]
async fn a_look_s_tab_closes_and_its_popover_opens_in_its_own_column() {
    let mut tester = showcase();
    tester.start::<LooksPage>(LooksParams::default()).await;
    tester
        .fire_with(
            "framework:sample:tabs",
            "closing",
            &[("tab", "notes"), ("modified", "false")],
        )
        .await;
    tester.click("antilia:sample:open_popover").await;
    tester
        .assert_contains("<h3")
        .assert_contains("In the Bootstrap look its header and body")
        .assert_attribute("antilia:sample:open_popover", "id", "bails-antilia:sample:open_popover");
    tester.reload().await;
    tester
        .assert_invisible("framework:sample:tabs:notes")
        .assert_visible("antilia:sample:tabs:notes");
}

#[tokio::test]
async fn the_grids_are_filtered_by_name_and_sorted_by_a_header() {
    let mut tester = studio().await;
    tester
        .assert_contains("Showing 1 to 10 of 1000")
        .assert_contains(">Argentina<");

    tester
        .form("preview:tabs:json_grid:users:search:search")
        .fill("text", "zimmer")
        .submit()
        .await;
    tester.assert_updated("preview:tabs:json_grid:users");
    let grid = tester
        .element("preview:tabs:json_grid:users")
        .expect("the grid")
        .text()
        .to_owned();
    assert!(grid.contains("Zimmermann"), "{grid}");
    assert!(!grid.contains("Showing 1 to 10 of 1000"), "{grid}");
    assert!(!grid.contains("Eriksen"), "{grid}");

    let users = "preview:tabs:bean_grid:users";
    tester
        .fire_with(users, "action", &[("action", "_bails-sort:last_name"), ("key", "")])
        .await;
    tester.assert_updated(users);
    tester
        .fire_with(users, "action", &[("action", "_bails-sort:last_name"), ("key", "")])
        .await;
    let grid = tester.element(users).expect("the grid").text().to_owned();
    assert!(grid.contains("Zimmermann"), "{grid}");
    assert!(!grid.contains("Alvarez"), "{grid}");
}

#[tokio::test]
async fn the_panels_open_a_dialog_and_the_notifications_come_in_each_level() {
    let mut tester = studio().await;

    let panels = "preview:tabs:panels";
    for (panel, expanded) in [
        ("collapsible", true),
        ("nested", true),
        ("nested:first", true),
        ("nested:first:deeper", true),
        ("nested:second", false),
        ("floating", false),
        ("tabs", false),
        ("dialog", false),
    ] {
        let path = format!("{panels}:{panel}");
        let element = tester.element(&path).unwrap_or_else(|| panic!("no element at {path}"));
        let html = element.html();
        let details = html.split_once("<details").and_then(|(_, rest)| rest.split_once('>'));
        let (details, _) = details.unwrap_or_else(|| panic!("no panel in {html}"));
        assert_eq!(details.contains(" open"), expanded, "{panel}: {details}");
    }

    let panel = "preview:tabs:panels:floating:floating";
    assert!(panel_html(&tester, panel).contains(r#"class="antilia-floating-inline""#));
    assert!(panel_html(&tester, panel).contains(">A floating panel</span>"));

    tester.click("preview:tabs:panels:dialog:open").await;
    tester.assert_updated("preview:tabs:panels:dialog:dialog");
    assert!(open(&tester, "preview:tabs:panels:dialog:dialog"));

    let stack = "preview:tabs:notifications_tab:stack";
    let levels = |tester: &Tester| -> Vec<String> {
        let html = tester
            .element(&format!("{stack}:dismiss:incoming"))
            .expect("the stack")
            .html()
            .to_owned();
        html.split("<template")
            .next()
            .unwrap_or_default()
            .split("data-type=\"")
            .skip(1)
            .filter_map(|rest| rest.split_once('"').map(|(level, _)| level.to_owned()))
            .collect()
    };
    let written = ["success", "error", "warning", "info"];
    assert_eq!(
        levels(&tester),
        written,
        "the page writes the preview's own, the last on top"
    );
    tester.click("preview:tabs:notifications_tab:again").await;
    tester.assert_updated(stack);
    let prepended: Vec<_> = tester.prepended().into_iter().map(|call| call.name).collect();
    assert_eq!(prepended, ["antilia.notifications.close-all"]);
    assert_eq!(levels(&tester), written, "closed, and written again");
    assert_eq!(
        shown(&tester),
        Vec::<String>::new(),
        "in the preview, not where the page's go"
    );
    assert!(
        !notifications(&tester).contains("color of the theme."),
        "{}",
        notifications(&tester)
    );
}

async fn autocompletes() -> Tester {
    let mut tester = showcase();
    tester.start::<AutocompletePage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// What the auto-complete at `path` answers for `term`, as its module asks for it.
async fn suggested(tester: &mut Tester, path: &str, term: &str) -> String {
    let url = tester
        .element(path)
        .expect("the auto-complete")
        .attribute("data-url")
        .expect("the URL of its choices")
        .to_owned();
    let state = after(tester.html(), "<meta name=\"bails-state\" content=\"");
    tester
        .fetch_url(format!("{url}&term={term}&s={state}"))
        .await
        .text()
        .to_owned()
}

#[tokio::test]
async fn the_auto_completes_suggest_users_and_countries_and_show_the_disabled_values() {
    let mut tester = autocompletes().await;
    tester
        .assert_text("choices", "Owner: nobody; team: nobody; countries: nobody.")
        .assert_contains("placeholder=\"Type a first or last name\"")
        .assert_contains(">Ximena Ivanova<")
        .assert_contains(">Brazil<");
    let disabled = tester.element("form:markets").expect("the markets").html().to_owned();
    assert!(disabled.contains("antilia-autocomplete-disabled"), "{disabled}");
    assert!(!disabled.contains("antilia-chip-remove"), "{disabled}");

    let users = suggested(&mut tester, "form:owner", "alb").await;
    assert!(
        users.starts_with(r#"[{"id":"23","label":"Alba Schmidt","fields":{"address":""#),
        "{users}"
    );
    assert_eq!(users.matches("\"id\"").count(), 10, "{users}");
    for field in [
        "born",
        "cellPhone",
        "city",
        "countryName",
        "firstName",
        "homePhone",
        "lastName",
    ] {
        assert!(users.contains(&format!("\"{field}\":\"")), "{field}: {users}");
    }
    let countries = suggested(&mut tester, "form:countries", "spa").await;
    assert_eq!(countries, r#"[{"id":"ES","label":"Spain","fields":{"flag":"🇪🇸"}}]"#);

    let mut tester = showcase();
    tester.set_header(ACCEPT_LANGUAGE, "es");
    tester.start::<AutocompletePage>(()).await;
    tester
        .assert_contains("<title>Autocompletado · Bails Widgets (BW)</title>")
        .assert_contains(">Un valor<");
    let countries = suggested(&mut tester, "form:countries", "esp").await;
    assert_eq!(countries, r#"[{"id":"ES","label":"España","fields":{"flag":"🇪🇸"}}]"#);
}

#[tokio::test]
async fn the_countries_found_are_listed_once_and_removed() {
    let mut tester = autocompletes().await;
    tester.assert_contains("No countries yet: those you find are listed here.");

    for country in [r#"[{"id":"ES","label":"Spain"}]"#, r#"[{"id":"JP","label":"Japan"}]"#] {
        tester
            .fire_with("form:visit_find", "change", &[("visit_find", country)])
            .await;
        tester.assert_updated("form:visits");
    }
    tester
        .assert_text("form:visits:visit:ES:flag", "🇪🇸")
        .assert_text("form:visits:visit:JP:name", "Japan")
        .assert_attribute("form:visits:visit:JP:remove", "aria-label", "Remove Japan")
        .assert_not_contains("No countries yet");
    let countries = suggested(&mut tester, "form:visit_find", "spa").await;
    assert_eq!(countries, "[]");

    tester.click("form:visits:visit:ES:remove").await;
    tester.click("form:visits:visit:JP:remove").await;
    tester.assert_contains("No countries yet: those you find are listed here.");
}

#[tokio::test]
async fn a_users_phone_is_called_and_the_search_tells_how_many_match() {
    let mut tester = autocompletes().await;
    tester.assert_not_contains("Calling ");
    tester
        .fire_with("form:owner", "action", &[("action", "call"), ("id", "23")])
        .await;
    tester.assert_updated("calling");
    let calling = tester.element("calling").expect("whom it calls").text().to_owned();
    assert!(calling.starts_with("Calling Alba Schmidt at "), "{calling}");

    tester
        .form("search_form")
        .fill("search", "alba")
        .submit_with("search_send")
        .await;
    tester
        .assert_updated("search_form:searched")
        .assert_text("search_form:searched", "Searched for “alba”: 27 users match.");
    tester
        .form("search_form")
        .fill("search", &"a".repeat(41))
        .submit_with("search_send")
        .await;
    assert!(notifications(&tester).contains("40"), "{}", notifications(&tester));
}

#[tokio::test]
async fn the_choices_are_told_below_the_form_and_sent() {
    let mut tester = autocompletes().await;

    tester
        .fire_with(
            "form:owner",
            "change",
            &[("owner", r#"[{"id":"23","label":"Alba Schmidt"}]"#)],
        )
        .await;
    tester
        .assert_updated("choices")
        .assert_text("choices", "Owner: Alba Schmidt; team: nobody; countries: nobody.");
    tester
        .fire_with(
            "form:countries",
            "change",
            &[(
                "countries",
                r#"[{"id":"ES","label":"Spain"},{"id":"JP","label":"Japan"}]"#,
            )],
        )
        .await;
    tester.assert_text("choices", "Owner: Alba Schmidt; team: nobody; countries: Spain, Japan.");

    tester.fire_with("form:owner", "change", &[("owner", "[]")]).await;
    tester
        .assert_updated("choices")
        .assert_text("choices", "Owner: Alba Schmidt; team: nobody; countries: Spain, Japan.");
    tester.assert_updated("notifications");
    assert!(
        notifications(&tester).contains("Owner (required)' is required."),
        "{}",
        notifications(&tester)
    );

    tester
        .form("form")
        .fill("owner", r#"[{"id":"23","label":"Alba Schmidt"}]"#)
        .fill(
            "team",
            r#"[{"id":"41","label":"Alba Eriksen"},{"id":"1","label":"Ximena Ivanova"}]"#,
        )
        .fill("countries", r#"[{"id":"ES","label":"Spain"}]"#)
        .submit_with("send")
        .await;
    tester
        .assert_contains("Sent: Owner: Alba Schmidt; team: Alba Eriksen, Ximena Ivanova; countries: Spain.")
        .assert_contains(">Ximena Ivanova<")
        .assert_contains(">Japan<");
}

#[tokio::test]
async fn the_auto_completes_take_the_keys_typed_without_the_client() {
    let mut tester = autocompletes().await;
    tester.set_javascript(false);

    tester
        .form("form")
        .fill("owner", "23")
        .fill("countries", "ES, JP")
        .submit_with("send")
        .await;
    tester.assert_contains("Sent: Owner: Alba Schmidt; team: nobody; countries: Spain, Japan.");

    tester.form("form").fill("owner", "99999").submit_with("send").await;
    tester.assert_not_contains("Sent: ");
}

#[tokio::test]
async fn a_label_writes_the_state_escaped_its_texts_in_the_language_and_its_values_in_the_locale() {
    let mut tester = showcase();
    tester.start::<LabelsPage>(()).await;
    tester
        .assert_text("echoed", "<b>Bails</b> & \"friends\"")
        .assert_contains("&lt;b&gt;Bails&lt;/b&gt; &amp; &quot;friends&quot;")
        .assert_text("messages", "One new message")
        .assert_text("number", "1,234,567.891")
        .assert_text("amount", "€1,234.50")
        .assert_text("amount_code", "USD 1,234.50")
        .assert_text("share", "25.6%")
        .assert_text("date", "December 31, 2026")
        .assert_text("short_date", "12/31/26")
        .assert_text("date_time", "Dec 31, 2026, 6:30 PM")
        .assert_text("status", "Open")
        .assert_attribute("status", "class", "labels-demo__status labels-demo__status--open")
        .assert_attribute("status", "title", "Waiting for an answer");

    tester
        .form("echo")
        .fill("typed", "<i>hi</i>\nthere\n\nbye")
        .submit_with("show")
        .await;
    tester
        .assert_updated("echoed")
        .assert_contains("<p>&lt;i&gt;hi&lt;/i&gt;<br>there</p><p>bye</p>")
        .assert_not_contains("<i>hi</i>");

    tester.click("more").await;
    tester
        .assert_updated("messages")
        .assert_text("messages", "2 new messages");
    tester.click("fewer").await;
    tester.click("fewer").await;
    tester
        .assert_text("messages", "No new messages")
        .assert_attribute("fewer", "aria-disabled", "true")
        .assert_no_attribute("fewer", "href");

    tester.click("toggle").await;
    tester
        .assert_updated("status")
        .assert_text("status", "Closed")
        .assert_attribute("status", "class", "labels-demo__status labels-demo__status--closed")
        .assert_attribute("status", "title", "Answered and closed")
        .assert_text("toggle", "Open it again");

    let mut tester = showcase();
    tester.set_header(ACCEPT_LANGUAGE, "de-DE");
    tester.start::<LabelsPage>(()).await;
    tester
        .assert_text("messages", "Eine neue Nachricht")
        .assert_text("number", "1.234.567,891")
        .assert_text("amount", "1.234,50 €")
        .assert_text("date", "31. Dezember 2026")
        .assert_text("status", "Offen");
}

#[tokio::test]
async fn a_link_runs_its_handler_via_ajax_or_loading_the_page_and_leads_to_pages_and_listed_sites() {
    let mut tester = showcase();
    tester.start::<LinksPage>(()).await;
    tester.assert_text("counts", "0 via Ajax, 0 loading the page.");

    tester.click("by_ajax").await;
    tester
        .assert_updated("counts")
        .assert_text("counts", "1 via Ajax, 0 loading the page.");
    tester.click("by_page").await;
    tester.assert_text("counts", "1 via Ajax, 1 loading the page.");

    tester
        .assert_attribute("to_looks", "href", "/looks?framework=daisyui")
        .assert_text("looks_url", "/looks?framework=daisyui")
        .assert_attribute("repository", "href", "https://github.com/reiern70/bails")
        .assert_attribute("repository", "rel", "noopener noreferrer");

    tester.click("elsewhere").await;
    assert_eq!(tester.left_for(), None);
    assert!(
        notifications(&tester).contains("The server sends the browser to no site the application does not list."),
        "{}",
        notifications(&tester)
    );
    tester.click("through_server").await;
    assert_eq!(tester.left_for(), Some("https://github.com/reiern70/bails"));

    let mut tester = showcase();
    tester.start::<LinksPage>(()).await;
    tester.click("guarded").await;
    assert!(notifications(&tester).contains("Hello from the server!"));
    tester.click("switch").await;
    tester
        .assert_updated("guarded")
        .assert_attribute("guarded", "aria-disabled", "true")
        .assert_no_attribute("guarded", "href")
        .assert_text("switch", "Enable it");

    tester.click("to_tabs").await;
    tester.assert_page::<TabsPage>();
    assert_eq!(tester.params::<TabsPage>().case.as_deref(), Some("months_case"));
}

#[tokio::test]
async fn a_link_opens_a_window_whose_link_closes_it_and_the_page_counts_its_closings() {
    let mut tester = showcase();
    tester.start::<LinksPage>(()).await;
    tester
        .assert_attribute("open_window", "href", "/links/window")
        .assert_attribute("open_window", "target", "links-window")
        .assert_attribute(
            "open_window",
            "data-bails-popup",
            "popup,width=480,height=320,resizable,scrollbars",
        )
        .assert_attribute("open_window", "data-bails-popup-closed", "/links/window-closed")
        .assert_text("closings", "No window was closed yet.");
    tester.fire("closings", "window-closed").await;
    tester
        .assert_updated("closings")
        .assert_text("closings", "The window was closed once.");
    tester.fire("closings", "window-closed").await;
    tester.assert_text("closings", "The window was closed 2 times.");

    for (language, title, close) in [
        ("en", "A window of its own", "Close the window"),
        ("de", "Ein eigenes Fenster", "Das Fenster schließen"),
        ("es", "Una ventana propia", "Cerrar la ventana"),
        ("fr", "Une fenêtre à part", "Fermer la fenêtre"),
    ] {
        let mut tester = showcase();
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<LinksWindowPage>(()).await;
        tester
            .assert_contains(&format!("<title>{title}</title>"))
            .assert_text("close", close)
            .assert_attribute("close", "href", "/links")
            .assert_attribute("close", "data-bails-popup-close", "");
    }
}

#[tokio::test]
async fn the_links_are_followed_without_javascript() {
    let mut tester = showcase();
    tester.set_javascript(false);
    tester.start::<LinksPage>(()).await;
    tester.click("by_ajax").await;
    tester.click("by_page").await;
    tester.assert_text("counts", "1 via Ajax, 1 loading the page.");
    tester.click("switch").await;
    tester.assert_attribute("guarded", "aria-disabled", "true");
}

#[tokio::test]
async fn the_fields_convert_their_input_into_the_state_and_a_refused_one_keeps_it() {
    let mut tester = showcase();
    tester.start::<FormsPage>(()).await;
    tester
        .assert_value("form:name", "Ada Lovelace")
        .assert_value("form:age", "36")
        .assert_value("form:born", "1815-12-10")
        .assert_value("form:budget", "1250.50")
        .assert_value("form:country", "GB")
        .assert_visible("saved:nothing")
        .assert_invisible("saved:values");

    tester
        .form("form")
        .fill("budget", "abc")
        .fill("age", "40")
        .submit_with("save")
        .await;
    tester
        .assert_attribute("form:budget", "aria-invalid", "true")
        .assert_value("form:budget", "abc")
        .assert_visible("saved:nothing");
    assert!(
        notifications(&tester).contains("&#39;Budget&#39; must be a number.")
            || notifications(&tester).contains("'Budget' must be a number."),
        "{}",
        notifications(&tester)
    );

    tester
        .form("form")
        .fill("name", "Grace Hopper")
        .fill("age", "85")
        .fill("born", "1906-12-09")
        .fill("budget", "2,500.75")
        .fill("about", "I find bugs.")
        .select("country", "US")
        .select("plan", "team")
        .select_many("interests", &["databases"])
        .check("newsletter", false)
        .attach("attachment", "note.txt", "text/plain", b"hello\n")
        .submit_with("save")
        .await;
    tester
        .assert_updated("saved")
        .assert_text("saved:values:saved_name", "Grace Hopper")
        .assert_text("saved:values:saved_age", "85")
        .assert_text("saved:values:saved_born", "December 9, 1906")
        .assert_text("saved:values:saved_budget", "€2,500.75")
        .assert_text("saved:values:saved_country", "United States")
        .assert_text("saved:values:saved_about", "I find bugs.")
        .assert_text("saved:values:saved_plan", "Team")
        .assert_text("saved:values:saved_interests", "Databases")
        .assert_text("saved:values:saved_newsletter", "No")
        .assert_text("saved:values:saved_attachment", "note.txt, 6 bytes");

    tester.form("form").fill("name", "").submit_with("reset").await;
    tester
        .assert_value("form:name", "Ada Lovelace")
        .assert_visible("saved:nothing");
}

#[tokio::test]
async fn a_form_is_posted_without_javascript_in_the_locale_of_the_page() {
    let mut tester = showcase();
    tester.set_javascript(false).set_header(ACCEPT_LANGUAGE, "es-ES");
    tester.start::<FormsPage>(()).await;
    tester.assert_value("form:budget", "1250,50");
    tester.form("form").fill("budget", "3000,5").submit_with("save").await;
    tester
        .assert_text("saved:values:saved_budget", "3000,50 €")
        .assert_text("saved:values:saved_country", "Reino Unido");
}

#[tokio::test]
async fn the_lists_the_groups_the_mask_and_the_panel_write_their_values_with_and_without_javascript() {
    for javascript in [true, false] {
        let mut tester = showcase();
        tester.set_javascript(javascript);
        tester.start::<FieldsPage>(()).await;
        tester
            .assert_value("form:destination", "")
            .assert_value("form:phone", "(555) 123-4567")
            .assert_value("form:budget:amount", "900")
            .assert_value("form:seat", "window")
            .assert_attribute("form:seat", "size", "4")
            .assert_values("form:meals", &["breakfast"])
            .assert_attribute("form:flight:flights:101:pick", "checked", "")
            .assert_disabled("form:flight:flights:303:pick")
            .assert_text("form:flight:flights:303:full", "full")
            .assert_invisible("form:flight:flights:101:full")
            .assert_disabled("form:extras:all")
            .assert_contains("<optgroup label=\"Europe\">")
            .assert_visible("saved:nothing");

        tester
            .form("form")
            .fill("phone", "555-12")
            .fill("budget:amount", "")
            .submit_with("save")
            .await;
        tester
            .assert_attribute("form:phone", "aria-invalid", "true")
            .assert_value("form:phone", "555-12")
            .assert_attribute("form:budget:amount", "aria-invalid", "true")
            .assert_visible("saved:nothing");

        tester
            .form("form")
            .select("destination", "PA")
            .fill("phone", "5559876543")
            .fill("budget:amount", "1200")
            .select("budget:currency", "USD")
            .select("seat", "aisle")
            .select_many("meals", &["lunch", "dinner"])
            .check("flight:flights:202:pick", true)
            .check("extras:offers:luggage:pick", false)
            .check("extras:offers:insurance:pick", true)
            .check("extras:offers:lounge:pick", true)
            .submit_with("save")
            .await;
        tester
            .assert_value("form:phone", "(555) 987-6543")
            .assert_text("saved:values:saved_destination", "Panama")
            .assert_text("saved:values:saved_phone", "5559876543")
            .assert_text("saved:values:saved_budget", "1,200 USD")
            .assert_text("saved:values:saved_seat", "Aisle")
            .assert_text("saved:values:saved_meals", "Lunch, Dinner")
            .assert_text("saved:values:saved_flight", "BW 202")
            .assert_text("saved:values:saved_extras", "Insurance, Lounge");

        tester.form("form").submit_with("reset").await;
        tester
            .assert_value("form:phone", "(555) 123-4567")
            .assert_visible("saved:nothing");
    }
}

#[tokio::test]
async fn a_label_edited_in_place_keeps_a_refused_input_and_shows_what_the_server_has() {
    let mut tester = showcase();
    tester.start::<FieldsPage>(()).await;
    tester
        .assert_text("title", "Summer holidays")
        .assert_text("notes", "Add notes")
        .assert_text("held:held_notes", "none");
    let name = |tester: &Tester, path: &str| tester.element(path).expect("it is shown").name().to_owned();
    assert_eq!(name(&tester, "title"), "button");

    tester.click("title").await;
    assert_eq!(name(&tester, "title"), "input");
    tester.fire_with("title", "save", &[("title", " ")]).await;
    tester.assert_attribute("title", "aria-invalid", "true");
    assert!(notifications(&tester).contains("Trip"), "{}", notifications(&tester));
    tester.fire_with("title", "save", &[("title", "Winter holidays")]).await;
    tester
        .assert_updated("held")
        .assert_text("title", "Winter holidays")
        .assert_text("held:held_title", "Winter holidays");
}

#[tokio::test]
async fn a_field_is_checked_as_it_is_typed_and_the_form_by_its_own_rules() {
    let mut tester = showcase();
    tester.start::<ValidationPage>(()).await;

    tester.form("form").fill("username", "Admin").validate().await;
    tester
        .assert_updated("form")
        .assert_attribute("form:username", "aria-invalid", "true")
        .assert_feedback(
            "form:username_feedback",
            &["'User name' takes lowercase letters, digits and _ only."],
        );
    assert!(shown(&tester).is_empty(), "no notification while typing");

    tester
        .form("form")
        .fill("username", "admin")
        .fill("email", "ada@example")
        .fill("password", "shortpw")
        .fill("repeat", "shortpw")
        .fill("age", "12")
        .submit_with("sign_up")
        .await;
    tester
        .assert_feedback("form:username_feedback", &["'admin' is taken."])
        .assert_feedback("form:email_feedback", &["'ada@example' is not a valid email address."])
        .assert_feedback("form:age_feedback", &["'Age' must be between 18 and 120."])
        .assert_attribute("form:password", "value", "")
        .assert_not_contains("shortpw")
        .assert_feedback("form:terms_feedback", &["Accept the terms to sign up."])
        .assert_visible("members:none");

    tester
        .form("form")
        .fill("username", "ada_l")
        .fill("email", "ada@example.com")
        .fill("password", "correct horse")
        .fill("repeat", "correct house")
        .fill("age", "36")
        .check("terms", true)
        .submit_with("sign_up")
        .await;
    tester.assert_feedback("form:repeat_feedback", &["The two passwords differ."]);

    tester
        .form("form")
        .fill("username", "ada_l")
        .fill("email", "ada@example.com")
        .fill("password", "correct horse")
        .fill("repeat", "correct horse")
        .fill("age", "36")
        .check("terms", true)
        .submit_with("sign_up")
        .await;
    tester
        .assert_updated("members")
        .assert_text("members:list:member:0:member_name", "ada_l")
        .assert_value("form:username", "");
    assert!(notifications(&tester).contains("Welcome, ada_l!"));

    let mut tester = showcase();
    tester.set_header(ACCEPT_LANGUAGE, "fr");
    tester.start::<ValidationPage>(()).await;
    tester.form("form").fill("username", "ab").validate().await;
    tester.assert_feedback(
        "form:username_feedback",
        &["« Nom d'utilisateur » doit compter entre 3 et 20 caractères."],
    );
}

#[tokio::test]
async fn a_row_keeps_its_path_as_the_items_move_and_a_list_and_a_grid_read_a_page_at_a_time() {
    let mut tester = showcase();
    tester.start::<ListsPage>(()).await;
    tester
        .assert_text("shopping:items:1:name", "Bread")
        .assert_text("shopping:items:3:position", "3")
        .assert_attribute("shopping:items:1:up", "aria-disabled", "true")
        .assert_attribute("shopping:items:3:down", "aria-disabled", "true")
        .assert_invisible("shopping:empty");

    tester
        .form("shopping:add")
        .fill("new_item", "Milk")
        .submit_with("add_item")
        .await;
    tester
        .assert_updated("shopping")
        .assert_text("shopping:items:4:name", "Milk")
        .assert_value("shopping:add:new_item", "");
    tester.click("shopping:items:4:up").await;
    tester.assert_text("shopping:items:4:position", "3");
    tester.click("shopping:items:1:remove").await;
    tester
        .assert_invisible("shopping:items:1")
        .assert_text("shopping:items:2:position", "1")
        .assert_text("shopping:items:4:position", "2");

    tester
        .form("shopping:add")
        .fill("new_item", "")
        .submit_with("add_item")
        .await;
    tester.assert_attribute("shopping:add:new_item", "aria-invalid", "true");

    tester
        .assert_text("days:monday", "Monday")
        .assert_attribute("days:sunday", "class", "lists-demo__day lists-demo__day--weekend")
        .assert_attribute("days:friday", "class", "lists-demo__day");

    tester
        .assert_text("users:navigator:label", "Showing 1 to 8 of 1000")
        .assert_text("gallery:navigator:label", "Showing 1 to 10 of 1000")
        .assert_visible("gallery:grid:3")
        .assert_invisible("gallery:grid:4");
    assert_eq!(
        tester
            .html()
            .matches("bails:path=\"gallery:grid:3:cells\"></td>")
            .count(),
        2,
        "the grid's last row ends in two empty cells"
    );
    let first = tester
        .element("users")
        .map(|users| users.text().to_owned())
        .unwrap_or_default();
    tester.click("users:navigator:next").await;
    tester
        .assert_updated("users")
        .assert_not_updated("gallery")
        .assert_text("users:navigator:label", "Showing 9 to 16 of 1000");
    let next = tester
        .element("users")
        .map(|users| users.text().to_owned())
        .unwrap_or_default();
    assert_ne!(first, next);
    tester.click("gallery:navigator:last").await;
    tester
        .assert_updated("gallery")
        .assert_text("gallery:navigator:label", "Showing 991 to 1000 of 1000");
}

#[tokio::test]
async fn a_panel_shows_twice_with_its_own_texts_a_fragment_follows_the_state_and_an_enclosure_its_child() {
    let mut tester = showcase();
    tester.start::<PanelsPage>(()).await;
    tester
        .assert_text("ada:name", "Ada Lovelace")
        .assert_text("grace:role", "Rear admiral")
        .assert_text("ada:calls", "No calls yet")
        .assert_attribute("grace:favourite", "aria-pressed", "false");

    tester.click("ada:call").await;
    tester.click("ada:call").await;
    tester.click("grace:favourite").await;
    tester
        .assert_updated("grace")
        .assert_not_updated("ada")
        .assert_text("ada:calls", "Called 2 times")
        .assert_text("grace:calls", "No calls yet")
        .assert_attribute("grace:favourite", "aria-pressed", "true")
        .assert_attribute("ada:favourite", "aria-pressed", "false");

    tester
        .assert_text("notes:note:shown", "Buy milk. Call Grace about the compiler.")
        .assert_invisible("notes:note:edit_form");
    tester.click("notes:note:edit").await;
    tester.assert_updated("notes").assert_visible("notes:note:edit_form");
    tester
        .form("notes:note:edit_form")
        .fill("text", "Order <b>tea</b>.")
        .submit_with("done")
        .await;
    tester
        .assert_text("notes:note:shown", "Order <b>tea</b>.")
        .assert_not_contains("<b>tea</b>");

    tester
        .assert_not_contains("panels-demo__discount")
        .assert_text("order:total", "Total: €100.00");
    tester.click("order:apply").await;
    tester
        .assert_updated("order")
        .assert_contains("panels-demo__discount")
        .assert_text("order:discount", "10% off")
        .assert_text("order:total", "Total: €90.00");

    let mut tester = showcase();
    tester.set_header(ACCEPT_LANGUAGE, "es");
    tester.start::<PanelsPage>(()).await;
    tester
        .assert_text("ada:call", "Llamar")
        .assert_text("ada:calls", "Sin llamadas aún");
}

/// Sends a click to `url` by hand, with the state the last Ajax answer of `tester` left.
async fn click_by_hand(tester: &Tester, url: &str) -> StatusCode {
    let cookies = ["bails-session", "bails-session-data"]
        .iter()
        .filter_map(|name| tester.cookie(name).map(|value| format!("{name}={value}")))
        .collect::<Vec<_>>()
        .join("; ");
    let token = after(tester.html(), "<meta name=\"bails-token\" content=\"").replace("&amp;", "&");
    let state = tester
        .ajax_answer()
        .and_then(|answer| answer.state.clone())
        .expect("the state the Ajax answer gave");
    let request = Request::post(url)
        .header("host", "bails.test")
        .header("origin", "http://bails.test")
        .header("cookie", cookies)
        .header("bails-ajax", "1")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(format!("bails-token={token}&bails-state={state}")))
        .expect("a request");
    let mut app = tester.app().clone();
    poll_fn(|cx| <App as Service<Request<Body>>>::poll_ready(&mut app, cx))
        .await
        .expect("the app is ready");
    app.call(request).await.expect("an answer").status()
}

#[tokio::test]
async fn a_border_folds_the_markup_of_the_page_whose_components_then_take_no_events() {
    let mut tester = showcase();
    tester.start::<PanelsPage>(()).await;
    tester
        .assert_text("bag:fold:title", "Shopping bag")
        .assert_attribute("bag:fold", "aria-expanded", "true")
        .assert_text("bag:items", "The bag is empty");
    tester.click("bag:put").await;
    tester.assert_updated("bag").assert_text("bag:items", "One T-shirt");
    let put = tester.event_url("bag:put", "click");

    tester.click("bag:fold").await;
    tester
        .assert_updated("bag")
        .assert_attribute("bag:fold", "aria-expanded", "false")
        .assert_text("bag:fold:title", "Shopping bag")
        .assert_invisible("bag:items")
        .assert_invisible("bag:put")
        .assert_contains("<div class=\"panels-demo__box-body\"></div>");
    // The click of a folded button puts nothing in the bag: its answer is the page as it is now (#1851).
    assert_eq!(click_by_hand(&tester, &put).await, StatusCode::OK);

    tester.click("bag:fold").await;
    tester.assert_text("bag:items", "One T-shirt");
    assert_eq!(click_by_hand(&tester, &put).await, StatusCode::OK);

    let mut tester = showcase();
    tester.start::<PanelsPage>(()).await;
    tester.click("about_open").await;
    tester.assert_contains("Border::body_visible_when");

    for (language, title, items) in [
        ("de", "Einkaufstasche", "Die Tasche ist leer"),
        ("es", "Bolsa de la compra", "La bolsa está vacía"),
        ("fr", "Sac de courses", "Le sac est vide"),
    ] {
        let mut tester = showcase();
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<PanelsPage>(()).await;
        tester
            .assert_text("bag:fold:title", title)
            .assert_text("bag:items", items);
    }
}

#[tokio::test]
async fn an_ajax_answer_brings_the_components_named_alone() {
    let mut tester = showcase();
    tester.start::<PartialUpdatesPage>(()).await;
    tester.assert_text("price", "T-shirt, M: €20.00");

    tester
        .fire_with("choice:product", "change", &[("product", "shoes")])
        .await;
    tester
        .assert_updated("choice:variant")
        .assert_updated("price")
        .assert_not_updated("echo")
        .assert_value("choice:variant", "38")
        .assert_text("price", "Shoes, 38: €60.00");
    tester.fire_with("choice:variant", "change", &[("variant", "44")]).await;
    tester.assert_text("price", "Shoes, 44: €60.00");

    tester
        .fire_with("echo_form:typed", "input", &[("typed", "hello")])
        .await;
    tester
        .assert_updated("echo")
        .assert_text("echo:shouted", "HELLO")
        .assert_text("echo:letters", "5 characters");

    tester.fire("clock", "timer").await;
    tester.assert_updated("clock").assert_text("clock:ticks", "one tick");
    tester.click("clock_switch").await;
    tester
        .assert_no_attribute("clock", "data-bails-timer")
        .assert_text("clock_switch", "Start");

    tester.click("shop:hat:add").await;
    tester
        .assert_updated("cart")
        .assert_updated("last_added")
        .assert_text("cart", "One product in the cart.")
        .assert_text("last_added", "Last: Hat");

    tester.assert_invisible("details");
    tester.assert_contains("id=\"bails-details\"");
    tester.click("details_switch").await;
    tester
        .assert_updated("details")
        .assert_visible("details")
        .assert_text("details_switch", "Hide the details");
}

/// The keys of the rows the table at `table` shows, in their order.
fn row_keys(tester: &Tester, table: &str) -> Vec<u32> {
    let row = format!("<tr id=\"bails-{table}-row-");
    let html = tester.html();
    html.match_indices(&row)
        .map(|(at, _)| {
            let rest = &html[at + row.len()..];
            rest[..rest.find('"').expect("the row's id ends")]
                .parse()
                .expect("a key")
        })
        .collect()
}

/// The keys of the rows the Bean grid shows, in their order.
fn bean_keys(tester: &Tester) -> Vec<u32> {
    row_keys(tester, "users:table")
}

/// Sends the Bean grid's action `action` with `fields`, as its module does.
async fn bean_act(tester: &mut Tester, action: &str, fields: &[(&str, &str)]) {
    let mut sent = vec![("action", action)];
    sent.extend_from_slice(fields);
    tester.fire_with("users:table", ACTION_EVENT, &sent).await;
    tester.assert_status(StatusCode::OK);
}

async fn grid_act(tester: &mut Tester, action: &str, key: &str) {
    tester
        .fire_with("users:table", ACTION_EVENT, &[("action", action), ("key", key)])
        .await;
}

/// Sends the grid's action `action` with the value `value`, as its column chooser and its module do.
async fn grid_value(tester: &mut Tester, action: &str, value: &str) {
    tester
        .fire_with("users:table", ACTION_EVENT, &[("action", action), ("value", value)])
        .await;
    tester.assert_status(StatusCode::OK);
}

/// The ids of the grid's header cells, in their order.
fn grid_headers(tester: &Tester) -> Vec<String> {
    let html = tester.html();
    html.match_indices("data-dt-column-id=\"")
        .map(|(at, start)| {
            let rest = &html[at + start.len()..];
            rest[..rest.find('"').expect("the id ends")].to_owned()
        })
        .collect()
}

#[tokio::test]
async fn the_json_grids_columns_are_chosen_moved_resized_kept_in_the_session_and_reset() {
    let mut tester = showcase();
    tester.start::<JsonGridPage>(()).await;
    tester
        .assert_contains("<option value=\"resize-stretch\" selected>stretching the table</option>")
        .assert_contains("<option value=\"width-parent\" selected>full width</option>")
        .assert_contains("<option value=\"proportions-content\" selected>by content</option>")
        .assert_contains("<option value=\"state-session\" selected>in the session</option>")
        .assert_contains("data-dt-column=\"city\" aria-pressed=\"false\"")
        .assert_contains("data-dt-resize=\"stretch\"")
        .assert_contains("data-dt-fill");
    let first = [
        "_selection",
        "number",
        "_actions",
        "id",
        "first_name",
        "last_name",
        "born",
        "address",
        "phones",
        "progress",
    ];
    assert_eq!(grid_headers(&tester), first);
    assert_eq!(tester.html().matches("class=\"antilia-col-mover\"").count(), 6);

    grid_value(
        &mut tester,
        "_antilia-show-columns",
        "first_name,last_name,born,address,city",
    )
    .await;
    grid_value(&mut tester, "_antilia-move-column", "6,2").await;
    grid_value(&mut tester, "_antilia-resize-columns", "first_name:240").await;
    let arranged = [
        "_selection",
        "number",
        "_actions",
        "id",
        "city",
        "first_name",
        "last_name",
        "born",
        "address",
    ];
    assert_eq!(grid_headers(&tester), arranged);

    tester.start::<JsonGridPage>(()).await;
    assert_eq!(grid_headers(&tester), arranged, "kept in the session");

    tester
        .fire_with(
            "options:settings:proportions",
            "change",
            &[("settings:proportions", "proportions-set")],
        )
        .await;
    tester.assert_contains("data-dt-width=\"4.4199%\"");
    tester.assert_not_contains("value=\"resize-fit\"");
    tester
        .fire_with(
            "options:settings:resize",
            "change",
            &[("settings:resize", "resize-none")],
        )
        .await;
    tester
        .assert_not_contains("data-dt-resize")
        .assert_not_contains("antilia-col-resizer");

    tester.click("reset_columns").await;
    assert_eq!(grid_headers(&tester), first);
    tester.start::<JsonGridPage>(()).await;
    assert_eq!(grid_headers(&tester), first);
}

#[tokio::test]
async fn the_json_grid_sorts_pages_and_finds_the_users_with_their_footer() {
    let mut tester = showcase();
    tester.start::<JsonGridPage>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("Showing 1 to 25 of")
        .assert_contains("Average age ")
        .assert_contains("data-antilia-copy-on=\"dblclick\"")
        .assert_contains("<b>Home:</b>");
    assert_eq!(row_keys(&tester, "users:table").len(), 25);

    grid_act(&mut tester, "_bails-sort:last_name", "").await;
    assert!(tester.html().contains("<b data-dt-field=\"last_name\">Alvarez</b>"));
    grid_act(&mut tester, "_bails-sort:last_name", "").await;
    assert!(tester.html().contains("<b data-dt-field=\"last_name\">Zimmermann</b>"));
    assert!(!tester.html().contains("<b data-dt-field=\"last_name\">Alvarez</b>"));
    grid_act(&mut tester, "_bails-next", "").await;
    tester.assert_contains("Showing 26 to 50 of");
    grid_act(&mut tester, "_bails-sort:city", "").await;
    tester.assert_status(StatusCode::NOT_FOUND);

    let mut tester = showcase();
    tester.start::<JsonGridPage>(()).await;
    tester
        .form("users:table:crud_search:search")
        .fill("text", "yusuf")
        .submit()
        .await;
    let found = row_keys(&tester, "users:table");
    assert!(!found.is_empty());
    let html = tester.html();
    assert_eq!(
        html.matches("<td data-dt-field=\"first_name\">Yusuf</td>").count(),
        found.len().min(25)
    );
    assert!(html.contains(" users</td>") || html.contains("1 user</td>"));
}

#[tokio::test]
async fn the_json_grid_chooses_its_rows_a_page_and_selects_every_user_from_its_navigation() {
    let mut tester = showcase();
    tester.start::<JsonGridPage>(()).await;
    tester
        .assert_contains("<span>Rows per page</span>")
        .assert_contains("data-dt-body-height=\"800px\"")
        .assert_contains("class=\"ant-data-table-navigation-prefix\"")
        .assert_contains("data-dt-action=\"antilia-crud-new\" title=\"New user\"");
    tester
        .fire_with(
            "users:table",
            ACTION_EVENT,
            &[
                ("action", antilia_widgets::table::ROWS_PER_PAGE_ACTION),
                ("value", "50"),
            ],
        )
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("Showing 1 to 50 of");
    assert_eq!(row_keys(&tester, "users:table").len(), 50);

    grid_act(&mut tester, "_antilia-select-page", "").await;
    tester
        .assert_contains("All 50 rows on this page are selected.")
        .assert_contains("50 selected</span>");
    grid_act(&mut tester, "_antilia-select-all", "").await;
    tester.assert_contains("rows are selected.");
    grid_act(&mut tester, "_antilia-clear-selection", "").await;
    tester.assert_not_contains("ant-data-table-selection-count");
}

#[tokio::test]
async fn the_json_grids_options_place_its_navigation_and_choose_its_selection_and_body() {
    let mut tester = showcase();
    tester.start::<JsonGridPage>(()).await;
    tester
        .assert_contains("<option value=\"top\" selected>top</option>")
        .assert_contains("<option value=\"many\" selected>many rows</option>")
        .assert_contains("<option value=\"pixels\" selected>pixels</option>")
        .assert_contains("value=\"800\"")
        .assert_contains("data-dt-action=\"slow\" title=\"A slow action, taking two seconds\"");
    assert_eq!(tester.html().matches("ant-data-table-page-size").count(), 1);

    tester
        .fire_with(
            "options:settings:navigation",
            "change",
            &[("settings:navigation", "both")],
        )
        .await;
    tester.assert_status(StatusCode::OK).assert_updated("users");
    assert_eq!(tester.html().matches("ant-data-table-page-size").count(), 2);

    // Other tests add and delete users in the shared store, one of whom can sort first: select a seeded user, whom none deletes.
    let seeded = row_keys(&tester, "users:table")
        .into_iter()
        .find(|key| *key <= 1000)
        .expect("a seeded user is shown")
        .to_string();
    grid_act(&mut tester, "_antilia-select", &seeded).await;
    tester.assert_contains("1 selected</span>");
    tester
        .fire_with(
            "options:settings:count",
            "change",
            &[("settings:count", "count-hidden")],
        )
        .await;
    tester.assert_not_contains("ant-data-table-selection-count");
    tester
        .fire_with(
            "options:settings:selection",
            "change",
            &[("settings:selection", "none")],
        )
        .await;
    tester.assert_not_contains("ant-data-table-selection\"");
    tester
        .fire_with("options:settings:selection", "change", &[("settings:selection", "one")])
        .await;
    tester
        .fire_with("options:settings:count", "change", &[("settings:count", "count-shown")])
        .await;
    tester.assert_not_contains("ant-data-table-selection-count");

    tester
        .fire_with("options:settings:unit", "change", &[("settings:unit", "parent")])
        .await;
    tester
        .assert_updated("options:settings:body_height")
        .assert_contains("data-dt-body-height=\"100%\"")
        .assert_contains("ant-dataview-sized");
    tester
        .fire_with(
            "options:settings:body_height",
            "change",
            &[("settings:body_height", "-1")],
        )
        .await;
    tester.assert_not_contains("data-dt-body-height");
    tester
        .fire_with("options:settings:unit", "change", &[("settings:unit", "window")])
        .await;
    tester
        .assert_contains("data-dt-body-height=\"100vh\"")
        .assert_not_contains("ant-dataview-sized");
    tester
        .fire_with(
            "options:settings:body_height",
            "change",
            &[("settings:body_height", "100000")],
        )
        .await;
    tester.assert_contains("data-dt-body-height=\"100vh\"");
    tester
        .fire_with("options:settings:unit", "change", &[("settings:unit", "inches")])
        .await;
    tester.assert_contains("data-dt-body-height=\"100vh\"");
}

#[tokio::test]
async fn the_json_grids_options_draw_its_actions_as_icons_of_font_awesome() {
    const JCARD: &str = "grid-jcard";
    const ACTIONS: [&str; 6] = [
        NEW_ACTION,
        EDIT_ACTION,
        DELETE_ACTION,
        JCARD,
        "slow",
        CLEAR_SELECTION_ACTION,
    ];
    let mut tester = showcase();
    tester.start::<JsonGridPage>(()).await;
    grid_act(&mut tester, SELECT_PAGE_ACTION, "").await;
    tester
        .assert_contains("<option value=\"icons-built-in\" selected>built in</option>")
        .assert_contains("widgets/font-awesome/all");
    for (action, path) in [
        (EDIT_ACTION, "M4.5 19.5h4l11-11-4-4-11 11z"),
        (DELETE_ACTION, "M4 7h16"),
        (JCARD, "M12 3v12"),
        (CLEAR_SELECTION_ACTION, "M4 7h16"),
    ] {
        let drawn = drawn(&tester, action);
        assert!(
            drawn.contains(" title=\"") && drawn.contains(&format!("<path d=\"{path}")),
            "{drawn}"
        );
    }

    tester
        .fire_with("options:settings:icons", "change", &[("settings:icons", "icons-svg")])
        .await;
    tester.assert_status(StatusCode::OK).assert_updated("users");
    for action in ACTIONS {
        let drawn = drawn(&tester, action);
        assert!(drawn.contains("aria-label=\"") && drawn.contains("><svg"), "{drawn}");
    }

    tester
        .fire_with("options:settings:icons", "change", &[("settings:icons", "icons-font")])
        .await;
    for (action, classes) in ACTIONS.into_iter().zip([
        "fa-solid fa-user-plus",
        "fa-solid fa-pen",
        "fa-solid fa-trash-can",
        "fa-solid fa-download",
        "fa-solid fa-hourglass-half",
        "fa-solid fa-trash-can",
    ]) {
        let drawn = drawn(&tester, action);
        assert!(
            drawn.ends_with(&format!("><i class=\"{classes}\" aria-hidden=\"true\">")),
            "{drawn}"
        );
    }
    assert!(drawn(&tester, EDIT_ACTION).contains(" title=\"Edit\" aria-label=\"Edit\""));
    let grid = tester.html();
    let new = grid.find(&format!("data-dt-action=\"{NEW_ACTION}\"")).unwrap();
    assert!(
        new < grid.find("data-dt-action=\"slow\"").unwrap(),
        "«New» keeps its place"
    );

    tester
        .fire_with(
            "options:settings:icons",
            "change",
            &[("settings:icons", "icons-built-in")],
        )
        .await;
    assert!(drawn(&tester, EDIT_ACTION).contains("<path d=\"M4.5 19.5h4"));
}

/// The first element of the action `action` of the JSON grid, up to its first closing tag.
fn drawn(tester: &Tester, action: &str) -> String {
    let users = tester.element("users").unwrap();
    let grid = users.html();
    let at = grid
        .find(&format!("data-dt-action=\"{action}\""))
        .unwrap_or_else(|| panic!("{action}"));
    grid[at..at + grid[at..].find("</").unwrap()].to_owned()
}

/// The URL the grid's module fetches its rows from.
fn rows_url(tester: &Tester) -> String {
    const ROWS: &str = "data-dt-rows=\"";
    let html = tester.html();
    let start = html.find(ROWS).expect("the URL of the rows") + ROWS.len();
    html[start..start + html[start..].find('"').unwrap()].replace("&amp;", "&")
}

#[tokio::test]
async fn the_json_grids_rows_come_as_json_from_its_resource_a_page_at_a_time_or_infinite() {
    let mut tester = showcase();
    tester.start::<JsonGridPage>(()).await;
    tester
        .assert_contains("<option value=\"rows-page\" selected>the page</option>")
        .assert_contains("data-dt-attr-value=\"{{progress}}\"");
    let answer = page_rows(&mut tester).await;
    assert_eq!(answer["currentPage"], 1, "{answer}");

    tester
        .fire_with(
            "options:settings:infinite_option:infinite",
            "change",
            &[("settings:infinite_option:infinite", "infinite-on")],
        )
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_updated("users")
        .assert_contains("data-dt-rows")
        .assert_not_contains("ant-data-table-page-size");
    let answer = page_rows(&mut tester).await;
    assert_eq!(answer["currentPage"], 0, "{answer}");

    tester
        .fire_with(
            "options:settings:rows_option:rows",
            "change",
            &[("settings:rows_option:rows", "rows-mounted")],
        )
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_not_contains("ant-data-table-page-size");
    assert!(rows_url(&tester).starts_with("/api/users?"));
}

/// The second window of 25 rows of the page's own resource, as the grid's module fetches it.
async fn page_rows(tester: &mut Tester) -> serde_json::Value {
    let url = rows_url(tester);
    const META: &str = "<meta name=\"bails-state\" content=\"";
    let html = tester.html();
    let at = html.find(META).expect("the page's state") + META.len();
    let state = html[at..at + html[at..].find('"').unwrap()].to_owned();
    let answer: serde_json::Value = tester
        .fetch_url(format!("{url}&s={state}&first=25&count=25"))
        .await
        .json();
    assert_eq!(answer["rows"].as_array().map(Vec::len), Some(25));
    assert!(answer["rows"][0]["data"]["progress"].is_number(), "{answer}");
    assert!(answer["footer"]["users"].is_string(), "{answer}");
    answer
}

#[tokio::test]
async fn the_json_grids_rows_come_from_a_mounted_resource_with_the_sort_and_filter_in_its_url() {
    let mut tester = showcase();
    tester.start::<JsonGridPage>(()).await;
    tester.assert_contains("<option value=\"rows-mounted\">a mounted resource</option>");
    tester
        .fire_with(
            "options:settings:rows_option:rows",
            "change",
            &[("settings:rows_option:rows", "rows-mounted")],
        )
        .await;
    tester.assert_status(StatusCode::OK).assert_updated("users");
    let html = tester.html();
    const ROWS: &str = "data-dt-rows=\"";
    let start = html.find(ROWS).expect("the URL of the rows") + ROWS.len();
    let url = html[start..start + html[start..].find('"').unwrap()].replace("&amp;", "&");
    assert_eq!(url, "/api/users?filter=%22%22");
    let answer: serde_json::Value = tester.fetch_url(format!("{url}&first=25&count=25")).await.json();
    assert_eq!(answer["currentPage"], 1, "{answer}");
    assert_eq!(answer["rows"].as_array().map(Vec::len), Some(25));
    assert!(answer["rows"][0]["data"]["progress"].is_number(), "{answer}");
    assert!(answer["rows"][0].get("selected").is_none(), "{answer}");
    assert!(answer["footer"]["users"].is_string(), "{answer}");
    assert_eq!(
        tester.fetch_url("/api/users?sort=city").await.status(),
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test(start_paused = true)]
async fn the_json_grids_slow_action_tells_it_is_done() {
    let mut tester = showcase();
    tester.start::<JsonGridPage>(()).await;
    grid_act(&mut tester, "slow", "").await;
    tester.assert_status(StatusCode::OK);
    assert!(told(&tester, "The slow action is done."), "{:?}", shown(&tester));
}

/// The file the grid's export of `format`, `csv` or `xlsx`, downloads by Ajax, with its name.
async fn grid_export(tester: &mut Tester, path: &str, format: &str) -> (Option<String>, Vec<u8>) {
    tester
        .fire_with(path, ACTION_EVENT, &[("action", &format!("_antilia-export-{format}"))])
        .await;
    tester.assert_status(StatusCode::OK);
    let file = tester.downloaded().expect("the export downloads its file");
    assert_eq!(file.status(), StatusCode::OK);
    (file.file_name(), file.bytes().to_vec())
}

#[tokio::test]
async fn both_grids_show_the_details_of_the_user_edited_not_of_the_one_selected() {
    let mut tester = showcase();
    tester.start::<JsonGridPage>(()).await;
    let key = row_keys(&tester, "users:table")[0].to_string();
    grid_act(&mut tester, "_antilia-select", &key).await;
    tester.assert_not_contains("Selected user</legend>");
    grid_act(&mut tester, EDIT_ACTION, &key).await;
    tester
        .assert_updated("details")
        .assert_contains("Selected user</legend>");

    tester.start::<BeanGridPage>(()).await;
    let key = bean_keys(&tester)[0];
    bean_act(&mut tester, "_antilia-select", &[("key", &key.to_string())]).await;
    tester.assert_not_contains("Selected user</legend>");
    bean_act(&mut tester, EDIT_ACTION, &[("key", &key.to_string())]).await;
    tester
        .assert_updated("details")
        .assert_contains("Selected user</legend>");
}

#[tokio::test]
async fn the_json_grid_exports_the_users_found_or_selected_as_csv_and_excel() {
    let mut tester = showcase();
    tester.start::<JsonGridPage>(()).await;
    tester
        .form("users:table:crud_search:search")
        .fill("text", "yusuf")
        .submit()
        .await;
    let found = row_keys(&tester, "users:table");

    let (name, bytes) = grid_export(&mut tester, "users:table", "csv").await;
    assert_eq!(name.as_deref(), Some("users.csv"));
    let text = String::from_utf8(bytes).expect("UTF-8");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[0],
        "\"ID\",\"First Name\",\"Last Name\",\"Born\",\"Address\",\"Phones\",\"Progress\""
    );
    let rows = &lines[1..lines.len() - 1];
    assert!(
        rows.len() > found.len(),
        "every user found, not those of the page: {text}"
    );
    assert!(rows.iter().all(|line| line.contains(",\"Yusuf\",")), "{text}");
    let footer = lines[lines.len() - 1];
    assert!(
        footer.starts_with(&format!("\"\",\"{} users\"", rows.len())),
        "{footer}"
    );
    assert!(footer.contains("Average age "), "{footer}");
    assert!(
        lines[1]
            .split("\",\"")
            .nth(3)
            .is_some_and(|born| born.len() == 10 && born.as_bytes()[4] == b'-')
    );

    let (name, bytes) = grid_export(&mut tester, "users:table", "xlsx").await;
    assert_eq!(name.as_deref(), Some("users.xlsx"));
    assert!(bytes.starts_with(b"PK"));

    let first = found[0].to_string();
    grid_act(&mut tester, "_antilia-select", &first).await;
    let (_, bytes) = grid_export(&mut tester, "users:table", "csv").await;
    let text = String::from_utf8(bytes).expect("UTF-8");
    assert_eq!(
        text.lines().count(),
        2,
        "the user selected alone, without the footer: {text}"
    );
    assert!(
        text.lines()
            .nth(1)
            .is_some_and(|line| line.starts_with(&format!("\"{first}\",")))
    );
}

#[tokio::test]
async fn the_json_grid_adds_edits_and_deletes_a_user_in_its_dialogs() {
    let mut tester = showcase();
    tester.start::<JsonGridPage>(()).await;
    grid_act(&mut tester, NEW_ACTION, "").await;
    assert!(open(&tester, "users:edit"));
    tester.assert_text("users:edit:title", "New user");
    tester
        .assert_attribute("users:edit:form:fields:first_name", "placeholder", "First name")
        .assert_attribute("users:edit:form:fields:address", "placeholder", "Address")
        .assert_value("users:edit:form:fields:country", "")
        .assert_contains(">Choose One<");
    assert!(tester.element("users:edit:confirm-discard").is_some());
    assert!(tester.element("options:settings:overlay_option").is_none());
    tester.fire("users:edit", "close").await;
    assert!(!open(&tester, "users:edit"));

    grid_act(&mut tester, NEW_ACTION, "").await;
    tester
        .form("users:edit:form")
        .fill("fields:first_name", "<b>Quillon</b>")
        .fill("fields:last_name", "Jsongrid")
        .select("fields:country", "DE")
        .fill("fields:city", "Leipzig")
        .fill("fields:address", "1 Mill Lane")
        .submit_with("save")
        .await;
    assert!(told(&tester, "Saved <b>Quillon</b> Jsongrid."), "{:?}", shown(&tester));

    tester
        .form("users:table:crud_search:search")
        .fill("text", "jsongrid")
        .submit()
        .await;
    let keys = row_keys(&tester, "users:table");
    assert_eq!(keys.len(), 1);
    tester
        .assert_contains("&lt;b&gt;Quillon&lt;/b&gt;")
        .assert_not_contains("<b>Quillon</b>")
        .assert_contains("<span data-dt-field=\"city\">Leipzig</span>")
        .assert_contains("1 user");
    let key = keys[0].to_string();
    tester.assert_contains("Selected user</legend>");

    grid_act(&mut tester, EDIT_ACTION, &key).await;
    tester.assert_text("users:edit:title", "Edit <b>Quillon</b> Jsongrid");
    tester.assert_value("users:edit:form:fields:city", "Leipzig");
    tester
        .form("users:edit:form")
        .fill("fields:city", &"x".repeat(61))
        .submit_with("save")
        .await;
    tester.assert_attribute("users:edit:form:fields:city", "aria-invalid", "true");
    tester
        .form("users:edit:form")
        .fill("fields:city", "Bergen")
        .select("fields:country", "NO")
        .submit_with("save")
        .await;
    tester
        .assert_updated("details")
        .assert_contains("<span data-dt-field=\"city\">Bergen</span>");

    grid_act(&mut tester, DELETE_ACTION, &key).await;
    assert!(open(&tester, "users:delete"));
    tester.assert_contains("Delete &lt;b&gt;Quillon&lt;/b&gt; Jsongrid?");
    tester.click("users:delete:confirm:no").await;
    assert!(!open(&tester, "users:delete"));
    grid_act(&mut tester, DELETE_ACTION, &key).await;
    tester.form("users:delete:confirm").submit_with("yes").await;
    assert!(
        told(&tester, "Deleted <b>Quillon</b> Jsongrid."),
        "{:?}",
        shown(&tester)
    );
    assert!(row_keys(&tester, "users:table").is_empty());
    tester
        .assert_updated("details")
        .assert_not_contains("Selected user</legend>");
}

#[tokio::test]
async fn the_bean_grid_renders_each_cell_as_a_component_and_edits_in_its_floating_panels() {
    let mut tester = showcase();
    tester.start::<BeanGridPage>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("Showing 1 to 25 of");
    let first = format!("users:table:rows:{}", bean_keys(&tester)[0]);
    tester
        .assert_attribute(&format!("{first}:phones:home"), "data-antilia-copy-on", "dblclick")
        .assert_contains("<td><a data-dt-action=\"antilia-crud-edit\" href=");
    assert!(!floating(&tester, "users:edit"));

    bean_act(&mut tester, "_bails-sort:last_name", &[("key", "")]).await;
    tester.assert_updated("users:table");
    bean_act(&mut tester, "_bails-next", &[("key", "")]).await;
    tester.assert_contains("Showing 26 to 50 of");

    bean_act(&mut tester, NEW_ACTION, &[("key", "")]).await;
    assert!(floating(&tester, "users:edit"));
    assert!(over_page(&tester, "users:edit"));
    assert!(panel_html(&tester, "users:edit").contains(">New user</span>"));
    tester.fire("users:edit", "close").await;
    assert!(!floating(&tester, "users:edit"));

    tester
        .form("options")
        .select("settings:overlay_option:overlay", "overlay-table")
        .submit()
        .await;
    bean_act(&mut tester, NEW_ACTION, &[("key", "")]).await;
    assert!(floating(&tester, "users:edit"));
    assert!(!over_page(&tester, "users:edit"));
    tester.fire("users:edit", "close").await;
    assert!(!floating(&tester, "users:edit"));

    bean_act(&mut tester, NEW_ACTION, &[("key", "")]).await;
    tester
        .form("users:edit:form")
        .fill("fields:first_name", "Ottilie")
        .fill("fields:last_name", "Beangrid")
        .select("fields:country", "FR")
        .fill("fields:city", "Nantes")
        .fill("fields:address", "<script>x</script>")
        .submit_with("save")
        .await;
    assert!(!floating(&tester, "users:edit"));
    assert!(notifications(&tester).contains("Saved Ottilie Beangrid."));

    tester
        .form("users:table:crud_search:search")
        .fill("text", "beangrid")
        .submit()
        .await;
    tester.assert_updated("users:table");
    let keys = bean_keys(&tester);
    assert_eq!(keys.len(), 1);
    tester.assert_contains("&lt;script&gt;x&lt;/script&gt;, Nantes, France");
    let key = keys[0].to_string();
    tester.assert_contains("Selected user</legend>");

    bean_act(&mut tester, EDIT_ACTION, &[("key", &key)]).await;
    assert!(floating(&tester, "users:edit"));
    assert!(panel_html(&tester, "users:edit").contains(">Edit Ottilie Beangrid</span>"));
    tester.assert_value("users:edit:form:fields:city", "Nantes");
    tester
        .form("users:edit:form")
        .fill("fields:address", "3 Garden Row")
        .submit_with("save")
        .await;
    assert!(notifications(&tester).contains("Saved Ottilie Beangrid."));
    tester
        .assert_updated("details")
        .assert_contains("3 Garden Row, Nantes, France");

    bean_act(&mut tester, DELETE_ACTION, &[("key", &key)]).await;
    assert!(floating(&tester, "users:delete"));
    tester.click("users:delete:confirm:no").await;
    assert!(!floating(&tester, "users:delete"));
    assert!(bean_keys(&tester).len() == 1);
    bean_act(&mut tester, DELETE_ACTION, &[("key", &key)]).await;
    assert!(floating(&tester, "users:delete"));
    assert!(panel_html(&tester, "users:delete").contains("Delete Ottilie Beangrid?"));
    tester.form("users:delete:confirm").submit_with("yes").await;
    assert!(notifications(&tester).contains("Deleted Ottilie Beangrid."));
    assert!(bean_keys(&tester).is_empty());
}

#[tokio::test]
async fn the_bean_grid_pages_selects_and_arranges_its_columns_as_the_json_grid() {
    let mut tester = showcase();
    tester.start::<BeanGridPage>(()).await;
    tester
        .assert_contains("<span>Rows per page</span>")
        .assert_contains("data-dt-body-height=\"800px\"")
        .assert_contains("data-dt-resize=\"stretch\"")
        .assert_contains("data-dt-column=\"city\" aria-pressed=\"false\"")
        .assert_contains("Average age ");
    let first = [
        "_selection",
        "number",
        "_actions",
        "id",
        "first_name",
        "last_name",
        "born",
        "address",
        "phones",
        "progress",
    ];
    assert_eq!(grid_headers(&tester), first);

    bean_act(&mut tester, ROWS_PER_PAGE_ACTION, &[("value", "50")]).await;
    tester.assert_contains("Showing 1 to 50 of");
    assert_eq!(bean_keys(&tester).len(), 50);
    bean_act(&mut tester, "_antilia-select-page", &[("key", "")]).await;
    tester
        .assert_contains("All 50 rows on this page are selected.")
        .assert_contains("50 selected</span>");
    bean_act(&mut tester, "_antilia-select-all", &[("key", "")]).await;
    tester.assert_contains("rows are selected.");
    bean_act(&mut tester, "_antilia-clear-selection", &[("key", "")]).await;
    tester.assert_not_contains("ant-data-table-selection-count");

    bean_act(
        &mut tester,
        "_antilia-show-columns",
        &[("value", "first_name,last_name,born,address,city")],
    )
    .await;
    bean_act(&mut tester, "_antilia-move-column", &[("value", "6,2")]).await;
    bean_act(&mut tester, "_antilia-resize-columns", &[("value", "first_name:240")]).await;
    let arranged = [
        "_selection",
        "number",
        "_actions",
        "id",
        "city",
        "first_name",
        "last_name",
        "born",
        "address",
    ];
    assert_eq!(grid_headers(&tester), arranged);
    let first_row = format!("users:table:rows:{}", bean_keys(&tester)[0]);
    assert!(tester.element(&format!("{first_row}:city")).is_some());
    assert!(tester.element(&format!("{first_row}:phones:home")).is_none());

    tester.start::<BeanGridPage>(()).await;
    assert_eq!(grid_headers(&tester), arranged, "kept in the session");
    tester.click("reset_columns").await;
    assert_eq!(grid_headers(&tester), first);
}

#[tokio::test]
async fn the_bean_grid_is_set_by_the_settings_panel_of_the_json_grid() {
    let mut tester = showcase();
    tester.start::<BeanGridPage>(()).await;
    assert!(tester.element("options:settings:icons").is_some());
    assert!(tester.element("options:settings:overlay_option").is_some());
    assert!(tester.element("options:settings:rows_option").is_none());
    assert!(tester.element("options:settings:infinite_option").is_none());
    for (id, value) in [
        ("navigation", "both"),
        ("selection", "one"),
        ("count", "count-hidden"),
        ("clear", "clear-on"),
        ("bar", "both"),
        ("resize", "resize-stretch"),
        ("width", "width-content"),
        ("proportions", "proportions-set"),
        ("state", "state-session"),
    ] {
        let field = format!("options:settings:{id}");
        tester
            .fire_with(&field, "change", &[(format!("settings:{id}").as_str(), value)])
            .await;
        tester.assert_updated("users");
    }
    tester
        .assert_contains("data-dt-resize=\"stretch\"")
        .assert_not_contains("ant-data-table-select-page");

    tester
        .fire_with("options:settings:unit", "change", &[("settings:unit", "parent")])
        .await;
    tester.assert_updated("options:settings:body_height");
    tester
        .assert_contains("data-dt-body-height=\"100%\"")
        .assert_contains("ant-dataview-sized");
    tester
        .fire_with(
            "options:settings:body_height",
            "change",
            &[("settings:body_height", "-1")],
        )
        .await;
    tester.assert_not_contains("data-dt-body-height");
}

#[tokio::test]
async fn the_bean_grid_reads_each_page_sort_and_search_from_the_server_which_checks_them_and_keeps_its_selection() {
    let mut tester = showcase();
    tester.start::<BeanGridPage>(()).await;
    let count = shown_count(&tester);
    assert!(count > 50, "{count}");

    for (action, value, status) in [
        (ROWS_PER_PAGE_ACTION, "30", StatusCode::BAD_REQUEST),
        ("_bails-sort:address", "", StatusCode::NOT_FOUND),
        ("_bails-sort:phones", "", StatusCode::NOT_FOUND),
        ("_antilia-page:x", "", StatusCode::BAD_REQUEST),
    ] {
        tester
            .fire_with(
                "users:table",
                ACTION_EVENT,
                &[("action", action), ("value", value), ("key", "")],
            )
            .await;
        tester.assert_status(status);
        tester.start::<BeanGridPage>(()).await;
    }
    tester.assert_contains("Showing 1 to 25 of");

    bean_act(&mut tester, "_antilia-page:99999", &[("key", "")]).await;
    tester.assert_contains(&format!(" to {count} of {count}"));
    bean_act(&mut tester, "_bails-first", &[("key", "")]).await;
    bean_act(&mut tester, "_bails-sort:born", &[("key", "")]).await;
    tester.assert_contains("aria-sort=\"ascending\"");
    bean_act(&mut tester, "_bails-sort:born", &[("key", "")]).await;
    tester.assert_contains("aria-sort=\"descending\"");

    bean_act(&mut tester, "_antilia-select-page", &[("key", "")]).await;
    tester.assert_contains("All 25 rows on this page are selected.");
    let first = bean_keys(&tester);
    bean_act(&mut tester, "_bails-next", &[("key", "")]).await;
    tester
        .assert_contains("Showing 26 to 50 of")
        .assert_contains("25 selected</span>")
        .assert_not_contains("All 25 rows on this page are selected.");
    let second = bean_keys(&tester);
    bean_act(&mut tester, "_bails-previous", &[("key", "")]).await;
    assert_eq!(bean_keys(&tester), first);
    tester.assert_contains("All 25 rows on this page are selected.");
    bean_act(&mut tester, "_antilia-select", &[("key", &second[0].to_string())]).await;
    tester.assert_contains("25 selected</span>");

    bean_act(&mut tester, "_bails-next", &[("key", "")]).await;
    let long = "a".repeat(61);
    tester
        .form("users:table:crud_search:search")
        .fill("text", &long)
        .submit()
        .await;
    assert!(bean_keys(&tester).is_empty(), "no user has so long a name");
    tester
        .form("users:table:crud_search:search")
        .fill("text", "  yusuf ")
        .submit()
        .await;
    tester.assert_updated("users:table");
    tester.assert_value("users:table:crud_search:search:text", "yusuf");
    assert!(!bean_keys(&tester).is_empty());
    assert!(shown_count(&tester) < count);
    tester.assert_contains("Showing 1 to ").assert_contains("Yusuf");
}

/// How many users the Bean grid's filter keeps, as its navigation tells.
fn shown_count(tester: &Tester) -> u64 {
    let html = tester.html();
    let start = html.find("Showing ").expect("the navigation tells the rows shown");
    let rest = &html[start..];
    let of = rest.find(" of ").expect("of how many") + " of ".len();
    rest[of..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .expect("a count")
}

/// The markup of the floating panel at `path`, empty when it is not rendered.
fn panel_html(tester: &Tester, path: &str) -> String {
    tester
        .element(path)
        .map(|panel| panel.html().to_owned())
        .unwrap_or_default()
}

/// Whether the floating panel at `path` is open.
fn floating(tester: &Tester, path: &str) -> bool {
    panel_html(tester, path).contains("antilia-floating-overlay-window")
}

/// Whether the floating panel at `path` is shown over the page rather than over the table.
fn over_page(tester: &Tester, path: &str) -> bool {
    tester
        .element(path)
        .and_then(|panel| {
            panel
                .attribute("class")
                .map(|class| class.contains("antilia-floating-overlay-page"))
        })
        .unwrap_or(false)
}

/// The keys of the rows the detail of the master and detail page shows, in their order.
fn resident_keys(tester: &Tester) -> Vec<u32> {
    row_keys(tester, "tables:users")
}

/// The part of the page from the table whose path is `table` to the end of its headers.
fn table_head(tester: &Tester, table: &str) -> String {
    let html = tester.html();
    let start = html
        .find(&format!("id=\"bails-{table}\""))
        .unwrap_or_else(|| panic!("the page has the table {table}"));
    let end = start + html[start..].find("</thead>").expect("the table has headers");
    html[start..end].to_owned()
}

#[tokio::test]
async fn the_master_shows_the_users_of_the_country_selected_in_the_detail_and_all_again() {
    let mut tester = showcase();
    tester.start::<MasterDetailPage>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("tables:users_title", "All users")
        .assert_contains("Showing 1 to 10 of 12")
        .assert_contains("data-dt-action=\"_antilia-select\"")
        .assert_not_contains("_antilia-select-page");
    assert_eq!(resident_keys(&tester).len(), 10);

    for (country, title) in [("CA", "Users in Canada"), ("JP", "Users in Japan")] {
        tester
            .fire_with(
                "tables:countries",
                ACTION_EVENT,
                &[("action", SELECT_ACTION), ("key", country)],
            )
            .await;
        tester
            .assert_status(StatusCode::OK)
            .assert_updated("tables:users")
            .assert_updated("tables:users_title")
            .assert_text("tables:users_title", title);
        assert_eq!(tester.html().matches(" checked></td>").count(), 1, "one at a time");
    }
    let japanese = resident_keys(&tester);
    let first = format!("tables:users:rows:{}:first_name", japanese[0]);
    tester.assert_contains(&format!("bails:path=\"{first}\""));

    tester
        .fire_with(
            "tables:countries",
            ACTION_EVENT,
            &[("action", DESELECT_ACTION), ("key", "JP")],
        )
        .await;
    tester.assert_text("tables:users_title", "All users");
    assert!(!tester.html().contains(" checked></td>"));

    tester
        .fire_with(
            "tables:countries",
            ACTION_EVENT,
            &[("action", SELECT_ACTION), ("key", "XX")],
        )
        .await;
    tester.assert_text("tables:users_title", "All users");
}

#[tokio::test]
async fn without_javascript_a_countrys_link_selects_it_and_again_none() {
    let mut tester = showcase();
    tester.set_javascript(false);
    tester.start::<MasterDetailPage>(()).await;
    tester.assert_contains("<noscript><a ");
    tester.get(&canada_link(&tester)).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("tables:users_title", "Users in Canada")
        .assert_contains("aria-pressed=\"true\"");
    assert_eq!(tester.html().matches(" checked></td>").count(), 1);

    tester.get(&canada_link(&tester)).await;
    tester
        .assert_text("tables:users_title", "All users")
        .assert_not_contains("aria-pressed=\"true\"");
    assert!(!tester.html().contains(" checked></td>"));
}

/// The address of the link of Canada's row, which a browser without JavaScript follows.
fn canada_link(tester: &Tester) -> String {
    let html = tester.html();
    let end = html
        .find("aria-label=\"Show the users in Canada\"")
        .expect("Canada's link");
    let link = &html[html[..end].rfind("<a ").expect("a link")..];
    let href = &link[link.find("href=\"").expect("an address") + 6..];
    href[..href.find('"').expect("its end")].replace("&amp;", "&")
}

#[tokio::test]
async fn the_master_and_detail_show_their_navigation_at_the_top_and_their_rows_320_pixels_high() {
    let mut tester = showcase();
    tester.start::<MasterDetailPage>(()).await;
    tester.assert_status(StatusCode::OK);
    let html = tester.html();
    assert_eq!(
        html.matches("data-dt-body-height=\"320px\"").count(),
        2,
        "both bodies are 320 pixels high"
    );
    assert_eq!(
        html.matches("<tr class=\"navigation\">").count(),
        2,
        "each table has one navigation"
    );
    assert!(!html.contains("<tfoot"), "no navigation below the rows");
    for table in ["tables:countries", "tables:users"] {
        let head = table_head(&tester, table);
        let navigation = head
            .find("<tr class=\"navigation\">")
            .expect("the navigation in the head");
        let headers = head.find("<tr class=\"ant-data-table-headers\">").expect("the headers");
        assert!(navigation < headers, "the navigation of {table} above its headers");
    }
    tester.assert_contains("Showing 1 to 10 of 12");
}

#[tokio::test]
async fn the_master_and_detail_resize_their_columns_as_chosen_and_forget_the_widths_given() {
    let mut tester = showcase();
    tester.start::<MasterDetailPage>(()).await;
    assert_eq!(tester.html().matches("data-dt-resize=\"stretch\"").count(), 2);
    tester
        .fire_with(
            "tables:users",
            ACTION_EVENT,
            &[
                ("action", RESIZE_COLUMNS_ACTION),
                (
                    "value",
                    "number:40,first_name:213,last_name:160,born:120,city:140,phones:240",
                ),
            ],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    tester
        .fire_with("tables:users", ACTION_EVENT, &[("action", NEXT_PAGE_ACTION)])
        .await;
    tester
        .assert_updated("tables:users")
        .assert_contains("data-dt-width=\"213px\"");

    tester.fire_with("options:resize", "change", &[("resize", "fit")]).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_not_contains("data-dt-width=\"213px\"");
    assert_eq!(tester.html().matches("data-dt-resize=\"fit\"").count(), 2);

    tester
        .fire_with("options:resize", "change", &[("resize", "none")])
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_not_contains("data-dt-resize")
        .assert_contains("data-dt-body-height=\"320px\"");
}

#[tokio::test]
async fn the_master_and_detail_take_the_width_and_the_layout_chosen() {
    let mut tester = showcase();
    tester.start::<MasterDetailPage>(()).await;
    tester.assert_attribute("tables", "class", "master-detail__tables master-detail--stacked");
    assert_eq!(tester.html().matches("data-dt-fill").count(), 2);
    tester
        .form("options")
        .select("layout", "sideBySide")
        .select("width", "content")
        .submit()
        .await;
    tester.assert_attribute("tables", "class", "master-detail__tables master-detail--sideBySide");
    tester.assert_not_contains("data-dt-fill");
}

const CONTACTS_SEARCH: &str = "split:second:contacts:table:crud_search:search";
const COUNTRY_DE: &str = "split:first:filters:facets:country:collapsible:list:values:DE:chosen";

async fn tick(tester: &mut Tester, path: &str, checked: bool) {
    let name = path
        .strip_prefix("split:first:filters:facets:")
        .expect("a check box of the facets");
    let fields: &[(&str, &str)] = if checked { &[(name, "on")] } else { &[] };
    tester.fire_with(path, "change", fields).await;
}

#[tokio::test]
async fn the_address_book_counts_by_facets_and_chips_what_is_chosen() {
    let mut tester = showcase();
    tester.start::<AddressBookPage>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("split:second:summary:count", "2,500 of 2,500 contacts")
        .assert_text(
            "split:first:filters:facets:country:collapsible:list:values:DE:count",
            "285",
        )
        .assert_text(
            "split:first:filters:facets:country:collapsible:list:more",
            "12 more: find them above",
        )
        .assert_contains("May 21, 1973")
        .assert_not_contains("bails:path=\"split:second:summary:chips:");
    assert_eq!(row_keys(&tester, "split:second:contacts:table").len(), 25);

    tick(&mut tester, COUNTRY_DE, true).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("split:second:summary:count", "285 of 2,500 contacts")
        .assert_text(
            "split:first:filters:facets:country:collapsible:list:values:US:count",
            "262",
        )
        .assert_text("split:second:summary:chips:0-DE:value", "Germany")
        .assert_attribute("split:second:summary:chips:0-DE:remove", "aria-label", "Remove Germany")
        .assert_contains("Country (1)");

    tester.click("split:second:summary:chips:0-DE:remove").await;
    tester
        .assert_text("split:second:summary:count", "2,500 of 2,500 contacts")
        .assert_not_contains("bails:path=\"split:second:summary:chips:");
}

#[tokio::test]
async fn the_find_bars_count_what_the_other_filters_leave_of_each_value() {
    let mut tester = showcase();
    tester.start::<AddressBookPage>(()).await;
    tester
        .assert_contains("<span class=\"contacts-facet__count\"><span data-antilia-field=\"count\">")
        .assert_attribute(
            "split:first:filters:facets:country:collapsible:list",
            "data-antilia-scrollbar",
            "y",
        );
    let countries = "split:first:filters:facets:country:collapsible:find";
    assert_eq!(
        suggested(&mut tester, countries, "germ").await,
        r#"[{"id":"DE","label":"Germany","fields":{"count":"285"}}]"#
    );

    tester
        .fire_with(
            "split:first:filters:facets:profession:collapsible:find",
            "change",
            &[("profession:collapsible:find", "PILOT")],
        )
        .await;
    let left = tester
        .element("split:first:filters:facets:country:collapsible:list:values:DE:count")
        .expect("Germany's count")
        .text()
        .to_owned();
    assert_ne!(left, "285");
    assert_eq!(
        suggested(&mut tester, countries, "germ").await,
        format!(r#"[{{"id":"DE","label":"Germany","fields":{{"count":"{left}"}}}}]"#)
    );
}

#[tokio::test]
async fn a_value_found_is_chosen_and_the_eraser_and_clear_all_clear_the_filters() {
    let mut tester = showcase();
    tester.start::<AddressBookPage>(()).await;
    let find = "split:first:filters:facets:profession:collapsible:find";
    tester
        .fire_with(find, "change", &[("profession:collapsible:find", "PILOT")])
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("split:second:summary:chips:2-PILOT:value", "Pilot")
        .assert_contains("Profession (1)");
    tester
        .fire_with(find, "change", &[("profession:collapsible:find", "ASTRONAUT")])
        .await;
    tester.assert_not_contains("split:second:summary:chips:2-ASTRONAUT");

    tick(&mut tester, COUNTRY_DE, true).await;
    tester.assert_contains("Country (1)");
    tester
        .click("split:first:filters:facets:country:collapsible:actions:clear")
        .await;
    tester
        .assert_not_contains("Country (1)")
        .assert_contains("Profession (1)");
    tester.click("split:first:filters:clear_all").await;
    tester
        .assert_text("split:second:summary:count", "2,500 of 2,500 contacts")
        .assert_not_contains("Profession (1)");
}

#[tokio::test]
async fn the_address_book_searches_sorts_shows_a_card_and_saves_a_vcard() {
    let mut tester = showcase();
    tester.start::<AddressBookPage>(()).await;
    tester
        .form(CONTACTS_SEARCH)
        .fill("text", "dario.alvarez102")
        .submit()
        .await;
    tester.assert_text("split:second:summary:count", "1 of 2,500 contacts");
    assert_eq!(row_keys(&tester, "split:second:contacts:table"), [102]);

    tester
        .fire_with(
            "split:second:contacts:table",
            ACTION_EVENT,
            &[("action", "contacts-card"), ("key", "102")],
        )
        .await;
    tester
        .assert_text("card_dialog:card_title", "Dario Alvarez")
        .assert_text("card_dialog:lives", "Leipzig, Germany")
        .assert_attribute("card_dialog:email", "href", "mailto:dario.alvarez102@example.com")
        .assert_attribute("card_dialog:phone", "href", "tel:+89-525-5681");

    tester
        .fire_with(
            "split:second:contacts:table",
            ACTION_EVENT,
            &[("action", "contacts-vcard"), ("key", "102")],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    tester
        .fire_with(
            "split:second:contacts:table",
            ACTION_EVENT,
            &[("action", "contacts-card"), ("key", "103")],
        )
        .await;
    tester
        .assert_updated("split:second:contacts:table")
        .assert_not_updated("card_dialog");

    let mut tester = showcase();
    tester.start::<AddressBookPage>(()).await;
    tester
        .fire_with(
            "split:second:contacts:table",
            ACTION_EVENT,
            &[("action", "_bails-sort:born"), ("key", "")],
        )
        .await;
    tester
        .assert_contains(", 1955 <small")
        .assert_contains("Showing 1 to 25 of 2500");
}

async fn contact_act(tester: &mut Tester, action: &str, key: &str) {
    let table = "split:second:contacts:table";
    tester
        .fire_with(table, ACTION_EVENT, &[("action", action), ("key", key)])
        .await;
}

#[tokio::test]
async fn the_address_book_adds_edits_and_deletes_contacts_for_its_session_alone() {
    let edit = "split:second:contacts:edit:form";
    let count = "split:second:summary:count";
    let germans = "split:first:filters:facets:country:collapsible:list:values:DE:count";
    let mut tester = showcase();
    tester.start::<AddressBookPage>(()).await;

    contact_act(&mut tester, NEW_ACTION, "").await;
    tester.assert_attribute(&format!("{edit}:fields:first_name"), "placeholder", "First name");
    tester
        .form(edit)
        .fill("fields:first_name", "Ada")
        .submit_with("save")
        .await;
    // No country and no profession is chosen for the user.
    for field in ["country", "profession"] {
        let element = tester
            .element(&format!("{edit}:fields:{field}"))
            .expect("the drop-down");
        assert!(element.html().contains("aria-invalid=\"true\""), "{field}");
    }
    tester
        .form(edit)
        .fill("fields:first_name", "<b>Ada</b>")
        .fill("fields:last_name", "Quillon")
        .fill("fields:email", "ada@example.com")
        .fill("fields:phone", "call me")
        .select("fields:country", "DE")
        .fill("fields:city", "Leipzig")
        .fill("fields:born", "1990-05-17")
        .select("fields:profession", "PILOT")
        .submit_with("save")
        .await;
    tester
        .assert_attribute(&format!("{edit}:fields:phone"), "aria-invalid", "true")
        .assert_contains("Write a phone number");
    tester
        .form(edit)
        .fill("fields:phone", "+49 341 5550")
        .submit_with("save")
        .await;
    tester
        .assert_text(count, "2,501 of 2,501 contacts")
        .assert_text(germans, "286")
        .assert_not_contains("<b>Ada</b>");

    tester.form(CONTACTS_SEARCH).fill("text", "quillon").submit().await;
    tester
        .assert_text(count, "1 of 2,501 contacts")
        .assert_text(germans, "1");
    contact_act(&mut tester, EDIT_ACTION, "2501").await;
    tester
        .form(edit)
        .select("fields:country", "ES")
        .submit_with("save")
        .await;
    tester.assert_not_contains(germans);

    contact_act(&mut tester, DELETE_ACTION, "2501").await;
    tester
        .form("split:second:contacts:delete:confirm")
        .submit_with("yes")
        .await;
    tester.assert_text(count, "0 of 2,500 contacts");
    tester.form(CONTACTS_SEARCH).fill("text", "").submit().await;
    let first = row_keys(&tester, "split:second:contacts:table")[0].to_string();
    contact_act(&mut tester, DELETE_ACTION, &first).await;
    tester
        .form("split:second:contacts:delete:confirm")
        .submit_with("yes")
        .await;
    tester.assert_text(count, "2,499 of 2,499 contacts");
    tester.get("/address-book").await;
    tester.assert_text(count, "2,499 of 2,499 contacts");

    let mut other = showcase();
    other.start::<AddressBookPage>(()).await;
    other.assert_text(count, "2,500 of 2,500 contacts");
}

#[tokio::test]
async fn the_address_book_exports_the_contacts_found_as_csv() {
    let mut tester = showcase();
    tester.start::<AddressBookPage>(()).await;
    tester
        .form(CONTACTS_SEARCH)
        .fill("text", "dario.alvarez102")
        .submit()
        .await;
    let (name, bytes) = grid_export(&mut tester, "split:second:contacts:table", "csv").await;
    assert_eq!(name.as_deref(), Some("contacts.csv"));
    assert_eq!(
        String::from_utf8(bytes).expect("UTF-8"),
        "\"Name\",\"Email\",\"Phone\",\"Profession\",\"Country\",\"Born\"\r\n\
         \"Dario Alvarez\",\"dario.alvarez102@example.com\",\"'+89 525 5681\",\"Pharmacist\",\"Germany\",\"2001-06-30\"\r\n"
    );
}

#[tokio::test]
async fn the_json_grid_shows_the_progress_of_its_users_and_takes_their_rows_from_pushes() {
    let mut tester = showcase();
    tester.start::<JsonGridPage>(()).await;
    shows_progress_and_takes_pushed_rows(&mut tester, "users:table", "users:table:crud_search:search").await;
}

#[tokio::test]
async fn the_bean_grid_shows_the_progress_of_its_users() {
    let mut tester = showcase();
    tester.start::<BeanGridPage>(()).await;
    let keys = bean_keys(&tester);
    assert_eq!(
        tester
            .html()
            .matches("<progress class=\"antilia-progress-bar-value\" max=\"100\" value=\"")
            .count(),
        keys.len(),
        "a bar of progress in each row"
    );
    tester.assert_contains(">Progress<");
    assert!(
        tester.element("push_rows").is_none(),
        "only the JSON grid takes rows from pushes"
    );
}

async fn shows_progress_and_takes_pushed_rows(tester: &mut Tester, table: &str, search: &str) {
    let keys = row_keys(tester, table);
    let html = tester.html();
    assert_eq!(
        html.matches(
            "<progress class=\"antilia-progress-bar-value\" max=\"100\" data-dt-attr-value=\"{{progress}}\" value=\""
        )
        .count(),
        keys.len(),
        "a bar of progress in each row"
    );
    assert!(html.contains("<th"), "{html}");
    assert!(html.contains(">Progress<"), "the header of the column");

    let warning = "The page has no open web socket connection.";
    tester.click("push_rows").await;
    assert!(told(tester, warning));
    tester.connect().await;
    // Users the other tests leave as they are, which the grid shows while the pushed order comes.
    tester.form(search).fill("text", "yusuf").submit().await;
    let mut reversed = row_keys(tester, table);
    assert!(reversed.len() > 1);
    assert_ne!(reversed, keys);
    reversed.reverse();
    let reversed: Vec<String> = reversed.iter().map(ToString::to_string).collect();
    tester.click("push_rows").await;
    assert!(!told(tester, warning));
    tester.assert_status(StatusCode::OK);
    assert!(told(
        tester,
        "Pushed the rows of this page in reverse order via web sockets."
    ));
    // The users who advance are pushed at any time; the first order pushed is this click's, as the other pushed none.
    let order = loop {
        let pushed = tester.receive().await.pushed().expect("a push");
        if let Some(order) = pushed.fire.iter().find_map(|fire| fire.data.get("order")) {
            break order.clone();
        }
    };
    assert_eq!(order, serde_json::json!(reversed));
}

/// The paths of the tree grids: the one rendered on the server, and the one rendered from JSON.
const SERVER_GRID: &str = "cases:server_case:taxa";
const JSON_GRID: &str = "cases:json_case:json";

/// The keys of the rows the tree grid shows, in order.
fn rows(tester: &Tester) -> Vec<String> {
    let html = tester.element(SERVER_GRID).expect("the tree grid").html().to_owned();
    html.split("data-key=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_owned)
        .collect()
}

#[tokio::test]
async fn the_tree_grid_shows_the_tree_of_life_open_to_the_dinosaurs_and_the_card_of_what_is_selected() {
    let mut tester = showcase();
    tester.start::<TreeGridPage>(()).await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(
        rows(&tester),
        [
            "fungi",
            "animals",
            "ediacaran",
            "cambrian",
            "arthropods",
            "vertebrates",
            "fish",
            "amphibians",
            "synapsids",
            "reptiles",
            "ichthyosaurus",
            "plesiosaurus",
            "pterosaurs",
            "dinosaurs",
            "theropods",
            "sauropodomorphs",
            "ornithischians",
            "plants",
        ]
    );
    tester
        .assert_contains(
            r#"<th scope="col" class="tree-demo-scientific" data-dt-column-id="scientific">Scientific name"#,
        )
        .assert_contains(r#"<td role="gridcell" class="tree-demo-scientific">Dinosauria</td>"#)
        .assert_contains(r#"data-dt-resize="fit""#)
        .assert_contains(r#"aria-label="Tree of life""#)
        .assert_visible("details:none")
        .assert_invisible("details:group")
        .assert_invisible("details:species");

    tester.fire_with(SERVER_GRID, "toggle", &[("key", "theropods")]).await;
    tester.assert_updated(SERVER_GRID);
    assert!(rows(&tester).contains(&"tyrannosaurus".to_owned()));

    tester
        .fire_with(SERVER_GRID, "select", &[("key", "tyrannosaurus")])
        .await;
    tester
        .assert_updated("details")
        .assert_invisible("details:none")
        .assert_text("details:group:name", "Theropods")
        .assert_text("details:group:rank", "Clade")
        .assert_text("details:species:name", "Tyrannosaurus rex")
        .assert_text("details:species:scientific", "Tyrannosaurus rex")
        .assert_text("details:species:period", "Cretaceous")
        .assert_text("details:species:lived", "68–66 Ma")
        .assert_attribute("details:lineage:taxa:tyrannosaurus:name", "aria-current", "true")
        .assert_no_attribute("details:lineage:taxa:dinosaurs:name", "aria-current");
    tester.assert_text(
        "details:lineage",
        "AnimalsVertebratesReptilesDinosaursTheropodsTyrannosaurus rex",
    );

    tester.fire_with(SERVER_GRID, "select", &[("key", "pterosaurs")]).await;
    tester
        .assert_text("details:group:name", "Pterosaurs")
        .assert_text("details:group:lived", "228–66 Ma")
        .assert_text("details:group:period", "Triassic – Cretaceous")
        .assert_invisible("details:species");
    assert!(
        rows(&tester).contains(&"pteranodon".to_owned()),
        "a group selected opens"
    );

    tester.fire_with(SERVER_GRID, "select", &[("key", "ediacaran")]).await;
    tester.assert_invisible("details:group:scientific");
}

#[tokio::test]
async fn the_tree_grids_columns_and_icons_change_with_the_options() {
    let mut tester = showcase();
    tester.start::<TreeGridPage>(()).await;
    assert!(!tester.element(SERVER_GRID).unwrap().html().contains("antilia-svg-icon"));

    tester
        .fire_with("options:resize", "change", &[("resize", "stretch")])
        .await;
    tester
        .assert_updated(SERVER_GRID)
        .assert_contains(r#"data-dt-resize="stretch""#);
    tester
        .fire_with("options:resize", "change", &[("resize", "none")])
        .await;
    assert!(!tester.element(SERVER_GRID).unwrap().html().contains("data-dt-resize"));

    tester.fire_with("options:icons", "change", &[("icons", "svg")]).await;
    tester.assert_updated(SERVER_GRID);
    assert!(tester.element(SERVER_GRID).unwrap().html().contains("antilia-svg-icon"));

    tester.fire_with("options:icons", "change", &[("icons", "font")]).await;
    let taxa = tester.element(SERVER_GRID).unwrap();
    let grid = taxa.html();
    assert!(grid.contains(r#"<i class="fa-solid fa-folder-open" aria-hidden="true"></i>"#));
    assert!(!grid.contains("antilia-svg-icon"));
}

#[tokio::test]
async fn the_tree_grid_speaks_the_language_asked() {
    for (language, name, header, lived, until) in [
        (
            "en",
            "Woolly mammoth",
            "Scientific name",
            "0.8 Ma – 4,000 years ago",
            "until 340 years ago",
        ),
        (
            "de",
            "Wollhaarmammut",
            "Wissenschaftlicher Name",
            "0,8 Ma – vor 4.000 Jahren",
            "bis vor 340 Jahren",
        ),
        (
            "es",
            "Mamut lanudo",
            "Nombre científico",
            "0,8 Ma – hace 4000 años",
            "hasta hace 340 años",
        ),
        (
            "fr",
            "Mammouth laineux",
            "Nom scientifique",
            "0,8 Ma – il y a 4 000 ans",
            "jusqu’à il y a 340 ans",
        ),
    ] {
        let mut tester = showcase();
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<TreeGridPage>(()).await;
        tester.assert_contains(header);
        for key in ["synapsids", "mammals"] {
            tester.fire_with(SERVER_GRID, "toggle", &[("key", key)]).await;
        }
        tester.fire_with(SERVER_GRID, "select", &[("key", "mammoth")]).await;
        tester
            .assert_text("details:species:name", name)
            .assert_text("details:species:lived", lived);
        for key in ["theropods", "birds"] {
            tester.fire_with(SERVER_GRID, "toggle", &[("key", key)]).await;
        }
        tester.fire_with(SERVER_GRID, "select", &[("key", "dodo")]).await;
        tester.assert_text("details:species:lived", until);
    }
}

#[tokio::test]
async fn the_json_tree_grid_gives_a_groups_children_keeps_what_opened_and_takes_the_options() {
    let mut tester = showcase();
    tester.start::<TreeGridPage>(()).await;
    tester
        .assert_contains("TreeGrid · Bails components")
        .assert_contains("TreeGrid::json · Rendered from JSON")
        .assert_contains(r#"data-antilia-tree-children="/tree-grid?r=cases:json_case:json.children""#);
    tester
        .fire_with(JSON_GRID, "toggle", &[("key", "theropods"), ("expanded", "true")])
        .await;
    tester.assert_not_updated(JSON_GRID);
    tester.fire_with(JSON_GRID, "select", &[("key", "tyrannosaurus")]).await;
    tester
        .assert_not_updated(JSON_GRID)
        .assert_text("details:species:name", "Tyrannosaurus rex");
    tester.fire_with("options:icons", "change", &[("icons", "font")]).await;
    tester.assert_updated(SERVER_GRID).assert_updated(JSON_GRID);
    assert!(nodes(&tester, JSON_GRID).contains(&"tyrannosaurus".to_owned()));
    assert!(!nodes(&tester, SERVER_GRID).contains(&"tyrannosaurus".to_owned()));
}

/// The keys of the nodes of the tree at `path`, in their order.
fn nodes(tester: &Tester, path: &str) -> Vec<String> {
    let html = tester.element(path).expect("the tree is there").html().to_owned();
    html.split("data-key=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_owned)
        .collect()
}

#[tokio::test]
async fn the_trees_show_the_tree_of_life_open_to_the_dinosaurs_and_the_card_of_what_is_selected() {
    let mut tester = showcase();
    tester.start::<TreePage>(()).await;
    tester.assert_status(StatusCode::OK);
    let open = [
        "fungi",
        "animals",
        "ediacaran",
        "cambrian",
        "arthropods",
        "vertebrates",
        "fish",
        "amphibians",
        "synapsids",
        "reptiles",
        "ichthyosaurus",
        "plesiosaurus",
        "pterosaurs",
        "dinosaurs",
        "theropods",
        "sauropodomorphs",
        "ornithischians",
        "plants",
    ];
    assert_eq!(nodes(&tester, "server"), open);
    assert_eq!(nodes(&tester, "json"), open);
    tester
        .assert_contains(r#"aria-label="Tree of life""#)
        .assert_contains(r#"data-antilia-height="480px""#)
        .assert_contains(r#"data-antilia-tree-children="/tree?r=json.children""#)
        .assert_visible("details:none")
        .assert_invisible("details:group")
        .assert_invisible("details:species");

    tester.fire_with("server", "toggle", &[("key", "theropods")]).await;
    tester.assert_updated("server");
    assert!(nodes(&tester, "server").contains(&"tyrannosaurus".to_owned()));

    tester.fire_with("server", "select", &[("key", "tyrannosaurus")]).await;
    tester
        .assert_updated("details")
        .assert_invisible("details:none")
        .assert_text("details:group:name", "Theropods")
        .assert_text("details:species:name", "Tyrannosaurus rex")
        .assert_text("details:species:lived", "68–66 Ma")
        .assert_attribute("details:lineage:taxa:tyrannosaurus:name", "aria-current", "true");

    tester
        .fire_with("json", "toggle", &[("key", "theropods"), ("expanded", "true")])
        .await;
    tester.assert_not_updated("json");
    tester.fire_with("json", "select", &[("key", "tyrannosaurus")]).await;
    tester
        .assert_not_updated("json")
        .assert_text("details:species:name", "Tyrannosaurus rex");
    tester.fire_with("json", "select", &[("key", "pterosaurs")]).await;
    tester
        .assert_text("details:group:name", "Pterosaurs")
        .assert_invisible("details:species");
    tester.reload().await;
    let json = nodes(&tester, "json");
    assert!(
        json.contains(&"tyrannosaurus".to_owned()) && json.contains(&"pteranodon".to_owned()),
        "the JSON tree keeps what opened: {json:?}"
    );
}

#[tokio::test]
async fn the_json_tree_gives_a_groups_children_and_both_trees_change_their_icons() {
    let mut tester = showcase();
    tester.start::<TreePage>(()).await;
    let html = tester.html().to_owned();
    const META: &str = "<meta name=\"bails-state\" content=\"";
    let start = html.find(META).expect("the page has its state") + META.len();
    let state = &html[start..start + html[start..].find('"').expect("the meta element ends")];
    let fetched = tester
        .fetch_url(format!(
            "/tree?r=json.children&key=animals&key=vertebrates&key=reptiles&key=dinosaurs&key=theropods&s={state}"
        ))
        .await;
    assert_eq!(fetched.status(), StatusCode::OK);
    assert!(
        fetched.text().contains(r#""key":"tyrannosaurus","leaf":true"#),
        "{}",
        fetched.text()
    );

    tester.fire_with("options:icons", "change", &[("icons", "font")]).await;
    tester.assert_updated("server").assert_updated("json");
    for path in ["server", "json"] {
        let tree = tester.element(path).unwrap().html().to_owned();
        assert!(
            tree.contains(r#"<i class="fa-solid fa-folder-open" aria-hidden="true"></i>"#),
            "{tree}"
        );
    }
}

#[tokio::test]
async fn the_boxes_scroll_in_their_bars_and_the_server_grows_the_last_one_and_scrolls_it() {
    let mut tester = showcase();
    tester.start::<ScrollbarPage>(()).await;
    tester.assert_status(StatusCode::OK);
    let native = tester
        .element("native")
        .expect("the box in the browser's bar")
        .html()
        .to_owned();
    assert!(!native.contains("data-antilia-scrollbar"), "{native}");
    for (path, axis) in [("vertical", ""), ("horizontal", "x"), ("both", ""), ("growing", "")] {
        tester.assert_attribute(path, "data-antilia-scrollbar", axis);
    }
    tester
        .assert_text(
            "vertical:lines:40:line",
            "Line 40: the quick brown fox jumps over the lazy dog, again and again and again.",
        )
        .assert_text(
            "both:lines:60:line",
            "Line 60: the quick brown fox jumps over the lazy dog, again and again and again.",
        )
        .assert_text("growing:lines:20:line", "Line 20");
    assert!(tester.element("growing:lines:21").is_none());
    let scrolled = |to: serde_json::Value| {
        let mut sent = serde_json::json!({ "id": "bails-growing", "smooth": true });
        sent.as_object_mut()
            .expect("an object")
            .extend(to.as_object().expect("an object").clone());
        vec![("antilia-scrollbar".to_owned(), vec![sent])]
    };
    let calls = |tester: &Tester| -> Vec<(String, Vec<serde_json::Value>)> {
        tester.calls().into_iter().map(|call| (call.name, call.args)).collect()
    };

    tester.click("add_lines").await;
    tester
        .assert_updated("growing")
        .assert_text("growing:lines:40:line", "Line 40");
    assert_eq!(
        calls(&tester),
        scrolled(serde_json::json!({ "element": ":scope > p:nth-child(21)" }))
    );
    for (path, to) in [
        ("to_top", serde_json::json!({ "to": "top" })),
        ("to_bottom", serde_json::json!({ "to": "bottom" })),
        ("to_position", serde_json::json!({ "top": 100 })),
        ("to_line", serde_json::json!({ "element": ":scope > p:nth-child(10)" })),
    ] {
        tester.click(path).await;
        assert_eq!(calls(&tester), scrolled(to), "{path}");
    }

    // The box takes 200 lines at most, then the button is disabled.
    for _ in 0..8 {
        tester.click("add_lines").await;
    }
    tester.assert_text("growing:lines:200:line", "Line 200");
    tester.assert_attribute("add_lines", "aria-disabled", "true");
    assert!(tester.element("growing:lines:201").is_none());
}

#[tokio::test]
async fn the_resizables_keep_their_sizes_in_the_session_and_the_card_its_own_when_taken_away() {
    let mut tester = showcase();
    tester.start::<ResizablePage>(()).await;
    tester.assert_status(StatusCode::OK).assert_text(
        "sizes",
        "The server knows: the note as the page makes it high, the side panel as the page makes it wide, the card 320 px × 180 px.",
    );
    let note = tester.element("note").expect("the note").html().to_owned();
    assert!(
        note.contains(r#"class="resizable-demo__note antilia-resizable antilia-resizable-vertical""#)
            && note.contains(r#"data-antilia-min-height="80""#)
            && note.contains(r#"data-antilia-max-height="480""#),
        "{note}"
    );
    tester.fire_with("note", "resize", &[("height", "220")]).await;
    tester.fire_with("side", "resize", &[("width", "260")]).await;
    tester
        .fire_with("place:card", "resize", &[("width", "400"), ("height", "200")])
        .await;
    tester.assert_updated("sizes").assert_text(
        "sizes",
        "The server knows: the note 220 px high, the side panel 260 px wide, the card 400 px × 200 px.",
    );
    tester.click("toggle").await;
    tester.assert_updated("place").assert_text(
        "sizes",
        "The server knows: the note 220 px high, the side panel 260 px wide, the card taken away.",
    );
    assert!(tester.element("place:card").is_none());
    tester.assert_text("toggle", "Put the card back");
    tester.click("toggle").await;
    let card = tester
        .element("place:card")
        .expect("the card is back")
        .html()
        .to_owned();
    assert!(
        card.contains(r#"data-antilia-width="400""#) && card.contains(r#"data-antilia-height="200""#),
        "{card}"
    );
    tester.start::<ResizablePage>(()).await;
    tester.assert_text(
        "sizes",
        "The server knows: the note 220 px high, the side panel 260 px wide, the card 320 px × 180 px.",
    );
    assert!(
        tester
            .element("side")
            .expect("the side panel")
            .html()
            .contains(r#"data-antilia-width="260""#)
    );
}

#[tokio::test]
async fn the_gauge_of_the_demos_slows_the_session_down_as_the_upload_pages_show() {
    let mut tester = home().await;
    tester.assert_invisible("throttle");

    tester.start::<UploadPage>(()).await;
    tester
        .assert_visible("throttle")
        .assert_attribute("throttle:open", "title", "Slow down Ajax and uploads");
    tester
        .fire_with(
            "speed:upload",
            "change",
            &[("speed:upload", "slow"), (bails::slowdown::EXEMPT_PARAM, "true")],
        )
        .await;
    tester
        .assert_updated("throttle:state")
        .assert_text("throttle:state", "Uploads 64 kB/s");

    tester.start::<ResumableUploadPage>(()).await;
    tester.assert_text("throttle:state", "Uploads 64 kB/s");
    let speed = tester.element("speed").expect("the speed is there").html().to_owned();
    assert!(
        speed.contains(r#"<option value="slow" selected="">64 kB/s</option>"#),
        "{speed}"
    );
}

#[tokio::test]
async fn the_desktop_holds_the_grids_and_the_dropdowns_and_tells_what_the_server_knows_of_its_windows() {
    let mut tester = showcase();
    tester.start::<DesktopPage>(()).await;
    tester.assert_status(StatusCode::OK).assert_text(
        "states",
        "The server knows: taskbar below; panes Grids, Dropdowns, showing Grids; JSON grid at 16, 16, 900 × 460; \
         Bean grid at 56, 56, 900 × 460; Dropdowns at 16, 16, 700 × 460 in Dropdowns; Keyboard at 560, 16, \
         640 × 620 in Grids, minimized.",
    );
    let html = tester.html().to_owned();
    for part in [
        r#"<section id="bails-desktop:json-window""#,
        r#"data-x="16" data-y="16" data-width="900" data-height="460""#,
        r#"<section id="bails-desktop:dropdowns-window""#,
        r#"data-pane="1""#,
        r#"<section id="bails-desktop:keyboard-window""#,
        r#"data-x="560" data-y="16" data-width="640" data-height="620""#,
        ">Grids</button>",
        ">Dropdowns</button>",
        r#"data-kind="notes""#,
        r#"data-kind="bean-grid""#,
        "<kbd>F11</kbd>",
    ] {
        assert!(html.contains(part), "{part} in {html}");
    }
    let users = tester
        .element("desktop:json:users")
        .expect("the JSON grid")
        .html()
        .to_owned();
    assert!(
        users.contains("<td>Alba</td>") && users.contains("antilia-crud-edit"),
        "{users}"
    );

    tester
        .fire_with(
            "desktop",
            "change",
            &[
                (
                    "windows",
                    r#"[{"key":"bean","x":40,"y":30,"width":800,"height":400,"pane":"0"},
                        {"key":"keyboard","x":560,"y":16,"width":640,"height":620,"minimized":true,"pane":"0"},
                        {"key":"json","x":16,"y":16,"width":900,"height":460,"folded":true,"pane":"0"},
                        {"key":"dropdowns","x":16,"y":16,"width":700,"height":460,"pane":"1"}]"#,
                ),
                (
                    "panes",
                    r#"[{"id":"0","name":"Grids"},{"id":"1","name":"Dropdowns"},{"id":"2","name":"Mine"}]"#,
                ),
                ("pane", "2"),
                ("front", "json"),
                ("taskbar", "left"),
                ("expanded", "true"),
            ],
        )
        .await;
    tester.assert_updated("states").assert_updated("options").assert_text(
        "states",
        "The server knows: taskbar on the left, filling the page; panes Grids, Dropdowns, Mine, showing Mine; \
         Bean grid at 40, 30, 800 × 400 in Grids; Keyboard at 560, 16, 640 × 620 in Grids, minimized; \
         JSON grid at 16, 16, 900 × 460 in Grids, folded; Dropdowns at 16, 16, 700 × 460 in Dropdowns.",
    );
    assert!(
        tester
            .element("options:taskbar")
            .expect("the taskbar's side")
            .html()
            .contains(r#"<option value="left" selected="">On the left</option>"#)
    );

    tester
        .fire_with("options:taskbar", "change", &[("taskbar", "top")])
        .await;
    tester.assert_updated("desktop").assert_updated("states");
    assert!(tester.html().contains("antilia-desktop-taskbar-top"));

    tester.click("options:open_keyboard").await;
    let calls = tester.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].name, "antilia-desktop-activate");
    tester.assert_text(
        "states",
        "The server knows: taskbar above, filling the page; panes Grids, Dropdowns, Mine, showing Grids; \
         Bean grid at 40, 30, 800 × 400 in Grids; JSON grid at 16, 16, 900 × 460 in Grids, folded; \
         Dropdowns at 16, 16, 700 × 460 in Dropdowns; Keyboard at 560, 16, 640 × 620 in Grids.",
    );

    tester
        .fire_with("desktop", "launch", &[("kind", "notes"), ("pane", "0")])
        .await;
    tester
        .fire_with("desktop", "launch", &[("kind", "bean-grid"), ("pane", "0")])
        .await;
    let opened = tester.ajax_answer().expect("an Ajax answer").updates.clone();
    assert!(
        opened
            .iter()
            .any(|update| update.id == "bails-desktop:bean-grid-2-window"),
        "{opened:?}"
    );
    tester.assert_text(
        "states",
        "The server knows: taskbar above, filling the page; panes Grids, Dropdowns, Mine, showing Grids; \
         Bean grid at 40, 30, 800 × 400 in Grids; JSON grid at 16, 16, 900 × 460 in Grids, folded; \
         Dropdowns at 16, 16, 700 × 460 in Dropdowns; Keyboard at 560, 16, 640 × 620 in Grids; \
         Notes at 200, 40, 360 × 240 in Grids; Bean grid at 96, 56, 900 × 460 in Grids.",
    );

    tester
        .form("desktop:dropdowns:form")
        .select("size", "XL")
        .select("country", "ES")
        .submit_with("send")
        .await;
    let told = shown(&tester);
    assert!(
        told.len() == 1 && told[0].contains("Sent: Size XL, country Spain; skills: Rust, Bails; languages: nothing"),
        "{told:?}"
    );
    tester.assert_updated("desktop:dropdowns");
}

#[tokio::test]
async fn the_desktops_grids_add_edit_and_delete_users_each_window_launched_with_a_grid_of_its_own() {
    let mut tester = showcase();
    tester.start::<DesktopPage>(()).await;
    for kind in ["bean-grid", "bean-grid", "notes"] {
        tester
            .fire_with("desktop", "launch", &[("kind", kind), ("pane", "0")])
            .await;
    }
    tester.assert_text(
        "desktop:notes-3:notes",
        "Write here. The window keeps what you write while you move it, fold it or minimize it.",
    );

    let grids = [
        "desktop:json",
        "desktop:bean",
        "desktop:bean-grid-1:bean",
        "desktop:bean-grid-2:bean",
    ];
    for grid in grids {
        let users = panel_html(&tester, &format!("{grid}:users"));
        for part in [
            EDIT_ACTION,
            DELETE_ACTION,
            "grid-jcard",
            r#"data-modified="false""#,
            ">Actions<",
            "New user",
        ] {
            assert!(users.contains(part), "{grid}: {part} in {users}");
        }
        let linked = users.contains(r#"<a role="button" data-dt-action="antilia-crud-edit""#);
        assert_eq!(linked, grid != "desktop:json", "{grid}: the last name edits");
    }

    let users = "desktop:bean-grid-2:bean:users";
    let (table, edit, delete) = (
        format!("{users}:table"),
        format!("{users}:edit"),
        format!("{users}:delete"),
    );
    tester
        .fire_with(&table, ACTION_EVENT, &[("action", NEW_ACTION), ("key", "")])
        .await;
    assert!(floating(&tester, &edit) && over_page(&tester, &edit));
    assert!(panel_html(&tester, &edit).contains(r#"data-modified="auto""#));
    assert!(
        !floating(&tester, "desktop:bean:users:edit"),
        "the other windows open no form"
    );
    tester
        .form(&format!("{edit}:form"))
        .fill("fields:first_name", "Wanda")
        .fill("fields:last_name", "Windowed")
        .select("fields:country", "DE")
        .fill("fields:city", "Leipzig")
        .fill("fields:address", "1 Mill Lane")
        .submit_with("save")
        .await;
    assert!(
        shown(&tester).iter().any(|text| text.contains("Saved Wanda Windowed.")),
        "{:?}",
        shown(&tester)
    );

    tester
        .form(&format!("{table}:crud_search:search"))
        .fill("text", "windowed")
        .submit()
        .await;
    let keys = row_keys(&tester, &table);
    assert_eq!(keys.len(), 1);
    assert!(
        row_keys(&tester, "desktop:bean:users:table").len() > 1,
        "the other windows search on their own"
    );
    let key = keys[0].to_string();
    tester
        .fire_with(&table, ACTION_EVENT, &[("action", EDIT_ACTION), ("key", &key)])
        .await;
    tester.assert_value(&format!("{edit}:form:fields:city"), "Leipzig");
    tester
        .form(&format!("{edit}:form"))
        .fill("fields:city", "Bergen")
        .submit_with("save")
        .await;
    assert!(panel_html(&tester, users).contains("1 Mill Lane, Bergen, Germany"));
    tester
        .fire_with(&table, ACTION_EVENT, &[("action", DELETE_ACTION), ("key", &key)])
        .await;
    assert!(floating(&tester, &delete));
    tester.form(&format!("{delete}:confirm")).submit_with("yes").await;
    assert!(row_keys(&tester, &table).is_empty());

    tester
        .fire_with("desktop", "dispose", &[("window", "bean-grid-2")])
        .await;
    tester.assert_status(StatusCode::OK);
    tester.reload().await;
    assert!(tester.element(users).is_none(), "the window closed is gone");
    tester.assert_status(StatusCode::OK);
}

/// The path of the code editor page's editor.
const CODE_EDITOR: &str = "cases:editor_case:editor_form:editor";

/// The path of what the server knows of the sample shown.
const CODE_KNOWN: &str = "cases:editor_case:known";

/// The path of what the server heard last.
const CODE_HEARD: &str = "cases:editor_case:editor_form:heard";

#[tokio::test]
async fn the_code_editor_keeps_each_sample_in_the_session_and_says_what_the_server_knows_and_heard() {
    let mut tester = showcase();
    tester.start::<CodeEditorPage>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text(
            CODE_KNOWN,
            "The server knows: Order.java, 31 lines; the cursor on line 1, column 1; 0 characters selected; the size \
             the page gives it; all saved.",
        )
        .assert_text(CODE_HEARD, "Type, select, scroll or resize: the server keeps it all.")
        .assert_text("cases:editor_case:editor_form:name", "Order.java")
        .assert_contains(r#"for="code-editor-sample-text""#)
        .assert_contains(r#"id="code-editor-sample-text""#);
    let editor = tester
        .element(CODE_EDITOR)
        .expect("the editor")
        .html()
        .replace("&quot;", "\"");
    assert!(
        editor.contains(r#""language":"java""#)
            && editor.contains(r#""lineNumbers":true"#)
            && editor.contains("antilia-resizable-vertical")
            && editor.contains(r#"maxlength="10000""#)
            && editor.contains(r#"data-modified="false""#),
        "{editor}"
    );

    tester.fire_with(CODE_EDITOR, "code-focus", &[("ranges", "0:0")]).await;
    tester
        .assert_updated(CODE_HEARD)
        .assert_text(CODE_HEARD, "The server heard you entered Order.java.");
    tester
        .fire_with(
            CODE_EDITOR,
            "code-change",
            &[("text", "class A {}\nclass B {}\n"), ("ranges", "14:19"), ("top", "0")],
        )
        .await;
    tester.assert_updated(CODE_KNOWN).assert_text(
        CODE_KNOWN,
        "The server knows: Order.java, 3 lines; the cursor on line 2, column 9; 5 characters selected; the size the \
         page gives it; changes not saved.",
    );
    tester.fire_with(CODE_EDITOR, "resize", &[("height", "300")]).await;
    tester.assert_text(
        CODE_KNOWN,
        "The server knows: Order.java, 3 lines; the cursor on line 2, column 9; 5 characters selected; auto × 300 \
         px; changes not saved.",
    );
    tester.fire_with(CODE_EDITOR, "code-save", &[("ranges", "0:0")]).await;
    assert!(
        tester
            .calls()
            .iter()
            .any(|call| call.name == antilia_widgets::code_editor::SAVED_CALL
                && call.args.get(1).and_then(serde_json::Value::as_str) == Some("class A {}\nclass B {}\n")),
        "the browser is told the text saved"
    );
    tester.assert_text(CODE_HEARD, "Saved Order.java.").assert_text(
        CODE_KNOWN,
        "The server knows: Order.java, 3 lines; the cursor on line 1, column 1; 0 characters selected; auto × \
             300 px; all saved.",
    );
    tester
        .fire_with(CODE_EDITOR, "code-blur", &[("text", "class C {}\n"), ("ranges", "0:0")])
        .await;
    tester
        .assert_text(CODE_HEARD, "The server heard you left Order.java, with its text.")
        .assert_text(
            CODE_KNOWN,
            "The server knows: Order.java, 2 lines; the cursor on line 1, column 1; 0 characters selected; auto × \
             300 px; changes not saved.",
        );

    tester
        .fire_with("cases:editor_case:controls:language", "change", &[("language", "log")])
        .await;
    tester
        .assert_updated("cases:editor_case:editor_form")
        .assert_text("cases:editor_case:editor_form:name", "shop.log")
        .assert_text(
            CODE_KNOWN,
            "The server knows: shop.log, 7 lines; the cursor on line 1, column 1; 0 characters selected; the size \
             the page gives it; all saved.",
        );
    let editor = tester
        .element(CODE_EDITOR)
        .expect("the editor")
        .html()
        .replace("&quot;", "\"");
    assert!(editor.contains(r#""language":"log""#), "{editor}");

    tester
        .fire_with("cases:editor_case:controls:resize", "change", &[("resize", "both")])
        .await;
    tester
        .fire_with("cases:editor_case:controls:read_only", "change", &[("read_only", "on")])
        .await;
    tester
        .fire_with("cases:editor_case:controls:line_numbers", "change", &[])
        .await;
    tester
        .fire_with("cases:editor_case:controls:wrap", "change", &[("wrap", "on")])
        .await;
    let editor = tester
        .element(CODE_EDITOR)
        .expect("the editor")
        .html()
        .replace("&quot;", "\"");
    assert!(
        editor.contains(r#""lineNumbers":false"#)
            && editor.contains(r#""readOnly":true"#)
            && editor.contains(r#""wrap":true"#)
            && editor.contains("antilia-resizable-both")
            && editor.contains("antilia-code-editor-readonly")
            && editor.contains(" readonly"),
        "{editor}"
    );
    tester
        .fire_with(
            CODE_EDITOR,
            "code-change",
            &[("text", "changed while read only"), ("ranges", "0:0")],
        )
        .await;
    tester.assert_text(
        CODE_KNOWN,
        "The server knows: shop.log, 7 lines; the cursor on line 1, column 1; 0 characters selected; the size the \
         page gives it; all saved.",
    );

    tester
        .fire_with("cases:editor_case:controls:language", "change", &[("language", "java")])
        .await;
    tester.assert_text(
        CODE_KNOWN,
        "The server knows: Order.java, 2 lines; the cursor on line 1, column 1; 0 characters selected; auto × 300 px; \
         changes not saved.",
    );
    tester.start::<CodeEditorPage>(()).await;
    tester.assert_text(
        CODE_KNOWN,
        "The server knows: Order.java, 2 lines; the cursor on line 1, column 1; 0 characters selected; auto × 300 px; \
         changes not saved.",
    );
    assert!(tester.html().contains("class C {}"));
}

#[tokio::test]
async fn the_code_editor_refuses_a_text_longer_than_its_most() {
    let mut tester = showcase();
    tester.start::<CodeEditorPage>(()).await;
    let long = "x".repeat(10_001);
    tester
        .fire_with(
            CODE_EDITOR,
            "code-change",
            &[("text", long.as_str()), ("ranges", "0:0")],
        )
        .await;
    tester.assert_status(StatusCode::BAD_REQUEST);
}

/// The path of the article's editor.
const ARTICLE_EDITOR: &str = "cases:article_case:editor_form:editor";

/// The path of what the server knows of the article.
const ARTICLE_KNOWN: &str = "cases:article_case:known";

/// The path of what the server heard last of the article.
const ARTICLE_SELECTION: &str = "cases:article_case:selection";

const ARTICLE_HEARD: &str = "cases:article_case:editor_form:heard";

/// The editor at `path`, its options as the module reads them.
fn editor_html(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the editor").html().replace("&quot;", "\"")
}

#[tokio::test]
async fn the_rich_text_editor_keeps_the_article_in_the_session_and_says_what_the_server_knows_and_heard() {
    let mut tester = showcase();
    tester.start::<RichTextEditorPage>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text(
            ARTICLE_KNOWN,
            "The server knows: 1869 characters of HTML, 148 words; the cursor at 1; the size the page gives it; all \
             saved.",
        )
        .assert_text(
            ARTICLE_HEARD,
            "Type, select, scroll or resize: the server keeps it all.",
        )
        .assert_text(
            ARTICLE_SELECTION,
            "Select some of the article: the server hears of the text you selected.",
        )
        .assert_contains(r#"for="rich-text-article-text""#)
        .assert_contains(r#"id="rich-text-article-text""#);
    let editor = editor_html(&tester, ARTICLE_EDITOR);
    assert!(
        editor.contains(r#""count":"#)
            && editor.contains("antilia-rich-text-bubble")
            && editor.contains("antilia-resizable-vertical")
            && editor.contains(r#"maxlength="20000""#)
            && editor.contains("Write the article…"),
        "{editor}"
    );
    let saved = tester
        .element("cases:article_case:saved")
        .expect("the article saved")
        .html()
        .to_owned();
    assert!(
        saved.contains(r#"antilia-rich-text-view" bails:path="cases:article_case:saved:view"><h2>Field notes"#)
            && saved.contains("&lt;h2&gt;Field notes from the coast&lt;/h2&gt;"),
        "{saved}"
    );

    tester.fire(ARTICLE_EDITOR, "rich-text-focus").await;
    tester
        .assert_updated(ARTICLE_HEARD)
        .assert_text(ARTICLE_HEARD, "The server heard you entered the article.");
    tester
        .fire_with(
            ARTICLE_EDITOR,
            "rich-text-change",
            &[
                ("text", "<p>Hello <strong>sea</strong><script>alert(1)</script></p>"),
                ("anchor", "1"),
                ("head", "6"),
            ],
        )
        .await;
    tester.assert_updated(ARTICLE_KNOWN).assert_text(
        ARTICLE_KNOWN,
        "The server knows: 33 characters of HTML, 2 words; selected from 1 to 6; the size the page gives it; changes \
         not saved.",
    );
    tester.fire_with(ARTICLE_EDITOR, "resize", &[("height", "300")]).await;
    tester
        .assert_text(
            ARTICLE_HEARD,
            "The server heard you resized the article to auto × 300 px.",
        )
        .assert_text(
            ARTICLE_KNOWN,
            "The server knows: 33 characters of HTML, 2 words; selected from 1 to 6; auto × 300 px; changes not \
             saved.",
        );
    tester
        .fire_with(
            ARTICLE_EDITOR,
            "rich-text-change",
            &[("anchor", "1"), ("head", "6"), ("selected", "Hello")],
        )
        .await;
    tester.assert_text(
        ARTICLE_KNOWN,
        "The server knows: 33 characters of HTML, 2 words; selected from 1 to 6; auto × 300 px; changes not saved.",
    );
    tester.assert_text(ARTICLE_SELECTION, "The server heard you selected “Hello”.");
    let long = "word ".repeat(20);
    tester
        .fire_with(
            ARTICLE_EDITOR,
            "rich-text-change",
            &[("anchor", "1"), ("head", "101"), ("selected", long.as_str())],
        )
        .await;
    let shown_long = format!("The server heard you selected “{}…”.", "word ".repeat(12));
    tester.assert_text(ARTICLE_SELECTION, &shown_long);
    tester
        .fire_with(ARTICLE_EDITOR, "rich-text-change", &[("anchor", "3"), ("head", "3")])
        .await;
    tester.assert_text(ARTICLE_SELECTION, "The server heard nothing is selected.");
    tester
        .fire_with(
            ARTICLE_EDITOR,
            "rich-text-blur",
            &[("text", "<p>Hello sea</p>"), ("anchor", "3"), ("head", "3")],
        )
        .await;
    tester.assert_text(
        ARTICLE_HEARD,
        "The server heard you left the article, with its text changed: 1869 characters before, 16 now.",
    );
    tester
        .fire_with(ARTICLE_EDITOR, "rich-text-save", &[("anchor", "3"), ("head", "3")])
        .await;
    tester
        .assert_text(ARTICLE_HEARD, "Saved the article.")
        .assert_updated("cases:article_case:saved")
        .assert_text("cases:article_case:saved:html", "<p>Hello sea</p>")
        .assert_text(
            ARTICLE_KNOWN,
            "The server knows: 16 characters of HTML, 2 words; the cursor at 3; auto × 300 px; all saved.",
        );

    tester.start::<RichTextEditorPage>(()).await;
    tester
        .assert_text(
            ARTICLE_KNOWN,
            "The server knows: 16 characters of HTML, 2 words; the cursor at 3; auto × 300 px; all saved.",
        )
        .assert_text("cases:article_case:saved:html", "<p>Hello sea</p>");
}

const MARKDOWN_NOTES_EDITOR: &str = "cases:notes_case:notes_form:editor";

const MARKDOWN_NOTES_STATUS: &str = "cases:notes_case:notes_form:status";

#[tokio::test]
async fn the_rich_text_editor_keeps_the_notes_in_markdown_as_the_user_types_and_shows_them_saved() {
    let mut tester = showcase();
    tester.start::<RichTextEditorPage>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text(
            MARKDOWN_NOTES_STATUS,
            "Format the notes as you like: the server keeps them as Markdown.",
        )
        .assert_contains(r#"for="rich-text-notes-text""#)
        .assert_contains(r#"id="rich-text-notes-text""#);
    let editor = editor_html(&tester, MARKDOWN_NOTES_EDITOR);
    assert!(
        editor.contains(r#"{"format":"markdown","features":["heading","bold","italic","strike","code","link","#)
            && editor.contains("antilia-rich-text-bubble")
            && editor.contains(r#""images":{"#)
            && !editor.contains(r#"data-tool="underline""#)
            && editor.contains("# Packing list\n\nFor the **weekend** on the coast:"),
        "{editor}"
    );
    let kept = tester
        .element("cases:notes_case:kept:markdown")
        .expect("the Markdown kept")
        .text()
        .to_owned();
    assert!(kept.starts_with("# Packing list For the **weekend**"), "{kept:?}");
    let view = editor_html(&tester, "cases:view_case:notes_view");
    assert!(
        view.contains("antilia-markdown-preview") && view.contains(r##""text":"# Packing list"##),
        "{view}"
    );

    tester
        .fire_with(
            MARKDOWN_NOTES_EDITOR,
            "rich-text-change",
            &[(
                "text",
                "# Today\n\n- [x] ~~Tea~~ [run](javascript:steal()) ![far](https://far.org/a.png)",
            )],
        )
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_updated("cases:notes_case:kept")
        .assert_text(
            "cases:notes_case:kept:markdown",
            "# Today - [x] ~~Tea~~ [run](#) ![far](#)",
        )
        .assert_not_updated("cases:view_case");
    tester.fire(MARKDOWN_NOTES_EDITOR, "rich-text-save").await;
    tester
        .assert_text(MARKDOWN_NOTES_STATUS, "Saved the notes.")
        .assert_updated("cases:view_case");
    let view = editor_html(&tester, "cases:view_case:notes_view");
    assert!(
        view.contains(r##""text":"# Today\n\n- [x] ~~Tea~~ [run](#) ![far](#)""##),
        "{view}"
    );

    tester.start::<RichTextEditorPage>(()).await;
    tester.assert_text(
        "cases:notes_case:kept:markdown",
        "# Today - [x] ~~Tea~~ [run](#) ![far](#)",
    );
    assert!(editor_html(&tester, "cases:view_case:notes_view").contains(r##""text":"# Today"##));
}

const WRITING_EDITOR: &str = "cases:writing_case:writing_form:editor";

/// Posts `body` as JSON to the resource `resource` of the writing's editor: its answer's status and JSON.
async fn writing_resource(
    tester: &mut Tester,
    resource: &str,
    body: serde_json::Value,
) -> (StatusCode, serde_json::Value) {
    let fetched = tester
        .post_component_resource(WRITING_EDITOR, resource)
        .body("application/json", body.to_string())
        .send()
        .await;
    (
        fetched.status(),
        serde_json::from_slice(fetched.bytes()).unwrap_or_default(),
    )
}

#[tokio::test]
async fn the_writing_is_proofread_offers_mentions_and_completions_and_its_mentions_are_read() {
    let mut tester = showcase();
    tester.start::<RichTextEditorPage>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("cases:writing_case:writing_form:status", "Not saved yet.")
        .assert_text(
            "cases:writing_case:kept:mentions",
            "Mentions the server reads: @Ada Lovelace (people: ada)",
        )
        .assert_contains(r#"for="rich-text-writing-text""#);
    let editor = editor_html(&tester, WRITING_EDITOR);
    assert!(
        editor.contains(r#""proofread":true"#)
            && editor.contains(r##""suggesters":[{"name":"people","char":"@","insert":"mention"},{"name":"topics","char":"#","insert":"mention"},{"name":"terms","insert":"text"}]"##)
            && editor.contains("data-antilia-rich-text-proofread=")
            && editor.contains(r#""features":["#)
            && editor.contains(r#""mention""#),
        "{editor}"
    );

    let (status, json) = writing_resource(
        &mut tester,
        "proofread",
        serde_json::json!({ "texts": ["Teh word said said\u{a0} twice"] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(
        json["issues"][0],
        serde_json::json!([
            { "from": 0, "to": 3, "kind": "spelling", "message": "This word may be spelled wrong.",
              "replacements": ["The"], "rule": "DEMO_SPELLING" },
            { "from": 9, "to": 18, "kind": "grammar", "message": "A word said twice.", "replacements": ["said"],
              "rule": "DEMO_REPEATED" },
            { "from": 18, "to": 20, "kind": "style", "message": "Two blanks between words.", "replacements": [" "],
              "rule": "DEMO_BLANKS" },
        ])
    );
    let (_, json) = writing_resource(
        &mut tester,
        "suggest",
        serde_json::json!({ "name": "people", "query": "ho" }),
    )
    .await;
    assert_eq!(
        json["items"],
        serde_json::json!([{ "id": "grace", "label": "Grace Hopper", "detail": "grace@example.org" }])
    );
    let (_, json) = writing_resource(
        &mut tester,
        "suggest",
        serde_json::json!({ "name": "terms", "query": "ti" }),
    )
    .await;
    assert_eq!(json["items"], serde_json::json!([{ "id": "8", "label": "Tiptap" }]));

    tester
        .fire_with(
            WRITING_EDITOR,
            "rich-text-change",
            &[(
                "text",
                "<p>Ask <span class=\"antilia-mention\" data-mention=\"people\" data-id=\"grace\">@Grace Hopper</span> \
                 about <span class=\"antilia-mention\" data-mention=\"topics\" data-id=\"review\" onclick=\"x()\">#review</span></p>",
            )],
        )
        .await;
    tester.assert_status(StatusCode::OK).assert_text(
        "cases:writing_case:kept:mentions",
        "Mentions the server reads: @Grace Hopper (people: grace), #review (topics: review)",
    );
    let view = tester
        .element("cases:writing_case:kept:view")
        .expect("the view")
        .html()
        .to_owned();
    assert!(
        view.contains("data-id=\"review\"") && !view.contains("onclick"),
        "{view}"
    );
    tester.fire(WRITING_EDITOR, "rich-text-save").await;
    tester
        .assert_text("cases:writing_case:writing_form:status", "Saved.")
        .assert_updated("cases:view_case");
    let view = editor_html(&tester, "cases:view_case:writing_view");
    assert!(view.contains("@Grace Hopper"), "{view}");

    tester
        .fire_with(
            "cases:writing_case:writing_controls:spellcheck",
            "change",
            &[("spellcheck", "off")],
        )
        .await;
    tester.assert_updated("cases:writing_case:writing_form");
    tester
        .fire_with(
            "cases:writing_case:writing_controls:text_language",
            "change",
            &[("text_language", "de")],
        )
        .await;
    tester
        .fire_with(
            "cases:writing_case:writing_controls:proofreading",
            "change",
            &[("proofreading", "none")],
        )
        .await;
    let editor = editor_html(&tester, WRITING_EDITOR);
    assert!(
        editor.contains(r#""spellcheck":false,"language":"de""#) && !editor.contains(r#""proofread""#),
        "{editor}"
    );
    let (status, _) = writing_resource(&mut tester, "proofread", serde_json::json!({ "texts": ["teh"] })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    tester.start::<RichTextEditorPage>(()).await;
    tester.assert_text(
        "cases:writing_case:kept:mentions",
        "Mentions the server reads: @Grace Hopper (people: grace), #review (topics: review)",
    );
}

#[tokio::test]
async fn the_rich_text_editors_options_are_chosen_above_it() {
    let mut tester = showcase();
    tester.start::<RichTextEditorPage>(()).await;
    assert!(tester.element("cases:article_case:controls:chooser").is_none());
    tester.assert_text(
        "cases:article_case:toolbar_rust:rust",
        "// RichTextTool::DEFAULT_TOOLBAR RichTextEditorOptions::default()",
    );
    let editor = editor_html(&tester, ARTICLE_EDITOR);
    assert!(
        editor.contains(r#"data-tool="textColor""#) && editor.contains(r#"data-tool="table""#),
        "{editor}"
    );

    let version = |html: &str| {
        html.split("data-bails-widget=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .map(str::to_owned)
    };
    let before = version(&editor);
    tester
        .fire_with(
            "cases:article_case:controls:toolbar",
            "change",
            &[("toolbar", "compact")],
        )
        .await;
    tester.assert_updated("cases:article_case:editor_form");
    let editor = editor_html(&tester, ARTICLE_EDITOR);
    assert_ne!(before, version(&editor), "another toolbar writes the editor anew");
    assert!(
        editor.contains(r#"data-tool="heading""#)
            && editor.contains(r#"data-tool="link""#)
            && editor.contains(r#"data-tool="redo""#)
            && !editor.contains(r#"data-tool="table""#),
        "{editor}"
    );
    tester.assert_text(
        "cases:article_case:toolbar_rust:rust",
        "use antilia_widgets::rich_text::RichTextTool::*; RichTextEditorOptions { toolbar: vec![ vec![Heading], \
         vec![Bold, Italic, Link], vec![BulletList, OrderedList], vec![Undo, Redo], ], \
         ..RichTextEditorOptions::default() }",
    );

    tester
        .fire_with(
            "cases:article_case:controls:toolbar",
            "change",
            &[("toolbar", "chosen")],
        )
        .await;
    tester.assert_updated("cases:article_case:controls:chooser");
    let editor = editor_html(&tester, ARTICLE_EDITOR);
    assert!(
        editor.contains(r#"data-tool="heading""#) && !editor.contains(r#"data-tool="table""#),
        "the tools of the toolbar before: {editor}"
    );
    tester
        .fire_with(
            "cases:article_case:controls:chooser:tools",
            "change",
            &[
                ("chooser:tools", "bold"),
                ("chooser:tools", "italic"),
                ("chooser:tools", "undo"),
            ],
        )
        .await;
    let editor = editor_html(&tester, ARTICLE_EDITOR);
    assert!(
        editor.contains(r#"data-tool="bold""#) && !editor.contains(r#"data-tool="heading""#),
        "{editor}"
    );
    tester.assert_text(
        "cases:article_case:toolbar_rust:rust",
        "use antilia_widgets::rich_text::RichTextTool::*; RichTextEditorOptions { toolbar: vec![ vec![Bold, Italic], \
         vec![Undo], ], ..RichTextEditorOptions::default() }",
    );

    tester
        .fire_with("cases:article_case:controls:toolbar", "change", &[("toolbar", "full")])
        .await;
    tester
        .fire_with("cases:article_case:controls:colors", "change", &[])
        .await;
    tester
        .fire_with("cases:article_case:controls:bubble_menu", "change", &[])
        .await;
    tester
        .fire_with("cases:article_case:controls:count", "change", &[])
        .await;
    let editor = editor_html(&tester, ARTICLE_EDITOR);
    assert!(
        !editor.contains(r#"data-tool="textColor""#)
            && editor.contains(r#"data-tool="textBackground""#)
            && !editor.contains("antilia-rich-text-bubble")
            && editor.contains(r#""count":null"#),
        "{editor}"
    );
    tester
        .fire_with(
            "cases:article_case:controls:read_only",
            "change",
            &[("read_only", "on")],
        )
        .await;
    let editor = editor_html(&tester, ARTICLE_EDITOR);
    assert!(editor.contains(r#""readOnly":true"#), "{editor}");
    tester
        .fire_with(
            ARTICLE_EDITOR,
            "rich-text-change",
            &[("text", "<p>changed while read only</p>")],
        )
        .await;
    tester.assert_text(
        ARTICLE_KNOWN,
        "The server knows: 1869 characters of HTML, 148 words; the cursor at 1; the size the page gives it; all saved.",
    );
}

#[tokio::test]
async fn the_rich_text_editor_page_adds_the_keys_and_hears_the_outline_features_of_its_own() {
    let mut tester = showcase();
    tester.start::<RichTextEditorPage>(()).await;
    let editor = editor_html(&tester, ARTICLE_EDITOR);
    assert!(
        editor.contains(r#""extensions":["outline"]"#) && !editor.contains(r#"data-tool="kbd""#),
        "{editor}"
    );
    tester.assert_text(
        "cases:article_case:outline",
        "Change the headings of the article: the server hears of its outline.",
    );
    tester
        .fire_with("cases:article_case:controls:keys", "change", &[("keys", "on")])
        .await;
    let editor = editor_html(&tester, ARTICLE_EDITOR);
    assert!(
        editor.contains(r#""extensions":["kbd","outline"]"#)
            && editor.contains(r#"data-extension="" data-tool="kbd" title="Keyboard key""#),
        "{editor}"
    );
    tester
        .fire_with(
            ARTICLE_EDITOR,
            "rich-text-change",
            &[("text", "<h2>Keys</h2><p>Press <kbd>Ctrl</kbd></p>")],
        )
        .await;
    tester
        .fire_with(
            ARTICLE_EDITOR,
            "rich-text-extension",
            &[("name", "outline"), ("value", r#"{"headings":["Keys","Shortcuts"]}"#)],
        )
        .await;
    tester.assert_text(
        "cases:article_case:outline",
        "The outline the server heard: Keys · Shortcuts.",
    );
    tester
        .fire_with(
            ARTICLE_EDITOR,
            "rich-text-extension",
            &[("name", "outline"), ("value", r#"{"headings":[]}"#)],
        )
        .await;
    tester.assert_text(
        "cases:article_case:outline",
        "The server heard the article has no headings.",
    );
    tester.fire(ARTICLE_EDITOR, "rich-text-save").await;
    let saved = tester
        .element("cases:article_case:saved:view")
        .expect("the view")
        .html()
        .to_owned();
    assert!(saved.contains("<p>Press <kbd>Ctrl</kbd></p>"), "{saved}");
}

#[tokio::test]
async fn the_rich_text_editor_page_cleans_html_from_anywhere_silently_telling_or_refusing() {
    let mut tester = showcase();
    tester.start::<RichTextEditorPage>(()).await;
    let cleaned = tester
        .element("cases:cleaning_case:cleaned")
        .expect("the HTML cleaned")
        .html()
        .to_owned();
    assert!(
        cleaned.contains("A heading that runs a script when clicked")
            && !cleaned.contains("onclick")
            && !cleaned.contains("&lt;script")
            && !cleaned.contains("<script")
            && !cleaned.contains("javascript:")
            && !cleaned.contains("iframe")
            && !cleaned.contains("style=")
            && !cleaned.contains("evil"),
        "{cleaned}"
    );
    tester
        .form("cases:cleaning_case:cleaning_form")
        .fill("unsafe_html", "<p onclick=\"x()\">Mine<script>y()</script></p>")
        .submit_with("clean")
        .await;
    tester
        .assert_updated("cases:cleaning_case:cleaned")
        .assert_text("cases:cleaning_case:cleaned:html", "<p>Mine</p>");

    const MODES_EDITOR: &str = "cases:cleaning_case:modes_form:editor";
    assert!(editor_html(&tester, MODES_EDITOR).contains("antilia-rich-text-notice"));
    tester
        .fire_with(
            MODES_EDITOR,
            "rich-text-paste-cleaned",
            &[("lost", r#"{"elements":{"font":1},"attributes":{"style":2}}"#)],
        )
        .await;
    assert!(
        shown(&tester).iter().any(|shown| {
            shown.contains("The paste was cleaned")
                && shown.contains("The editor left out of the paste: <font>, style.")
        }),
        "{:?}",
        shown(&tester)
    );
    tester
        .fire_with("cases:cleaning_case:modes_form:paste_notice", "change", &[])
        .await;
    tester.assert_updated(MODES_EDITOR);
    assert!(!editor_html(&tester, MODES_EDITOR).contains("antilia-rich-text-notice"));

    let unsafe_html = "<p>Sent <b>by hand</b><script>alert(1)</script></p>";
    tester
        .form("cases:cleaning_case:modes_form")
        .fill("editor", unsafe_html)
        .submit_with("send_unsafe")
        .await;
    tester
        .assert_updated("cases:cleaning_case:kept")
        .assert_text("cases:cleaning_case:kept:html", "<p>Sent <b>by hand</b></p>");
    assert!(
        shown(&tester)
            .iter()
            .any(|shown| shown.contains("The server removed what the editor does not allow: <script>")),
        "{:?}",
        shown(&tester)
    );

    tester
        .fire_with(
            "cases:cleaning_case:modes_form:cleaning",
            "change",
            &[("cleaning", "reject")],
        )
        .await;
    tester
        .form("cases:cleaning_case:modes_form")
        .select("cleaning", "reject")
        .fill("editor", "<p>Refused<script>alert(2)</script></p>")
        .submit_with("send")
        .await;
    tester
        .assert_updated("notifications")
        .assert_text("cases:cleaning_case:kept:html", "<p>Sent <b>by hand</b></p>");

    tester
        .fire_with(
            "cases:cleaning_case:modes_form:cleaning",
            "change",
            &[("cleaning", "silent")],
        )
        .await;
    tester
        .form("cases:cleaning_case:modes_form")
        .select("cleaning", "silent")
        .fill("editor", "<p>Quiet<script>alert(3)</script></p>")
        .submit_with("send")
        .await;
    tester.assert_text("cases:cleaning_case:kept:html", "<p>Quiet</p>");
    assert!(shown(&tester).is_empty(), "{:?}", shown(&tester));
}

#[tokio::test]
async fn the_rich_text_editor_page_names_the_version_of_tiptap_the_editor_is_built_with() {
    let tiptap = include_str!("../../../widgets/scripts/tiptap.mjs");
    let (_, rest) = tiptap.split_once("'@tiptap/core': '").expect("the version of Tiptap");
    let (version, _) = rest.split_once('\'').expect("the end of the version");
    let mut tester = showcase();
    tester.start::<RichTextEditorPage>(()).await;
    tester.assert_contains(&format!(">Tiptap {version}</a>, which runs on ProseMirror.</p>"));
}

#[tokio::test]
async fn the_rich_text_editor_page_speaks_the_language_asked() {
    for (language, title, case, known) in [
        (
            "en",
            "Rich Text Editor · Bails Widgets (BW)",
            "An article in HTML, cleaned on the server",
            "The server knows: 1869 characters of HTML, 148 words",
        ),
        (
            "de",
            "Rich-Text-Editor · Bails Widgets (BW)",
            "Ein Artikel in HTML, auf dem Server bereinigt",
            "Der Server weiß: 1869 Zeichen HTML, 148 Wörter",
        ),
        (
            "es",
            "Editor de texto enriquecido · Bails Widgets (BW)",
            "Un artículo en HTML, limpiado en el servidor",
            "El servidor sabe: 1869 caracteres de HTML, 148 palabras",
        ),
        (
            "fr",
            "Éditeur de texte riche · Bails Widgets (BW)",
            "Un article en HTML, nettoyé sur le serveur",
            "Le serveur sait : 1869 caractères de HTML, 148 mots",
        ),
    ] {
        let mut tester = showcase();
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<RichTextEditorPage>(()).await;
        tester
            .assert_contains(&format!("<title>{title}</title>"))
            .assert_contains(case)
            .assert_contains(known);
    }
}

#[tokio::test]
async fn the_rich_text_editor_refuses_an_article_longer_than_its_most() {
    let mut tester = showcase();
    tester.start::<RichTextEditorPage>(()).await;
    let long = "x".repeat(20_001);
    tester
        .fire_with(ARTICLE_EDITOR, "rich-text-change", &[("text", long.as_str())])
        .await;
    tester.assert_status(StatusCode::BAD_REQUEST);
}

/// The paths of the code editor page's notes in Markdown.
const NOTES_EDITOR: &str = "cases:notes_case:notes_form:split:panel:first";
const NOTES_PREVIEW: &str = "cases:notes_case:notes_form:split:panel:second";
const NOTES_SPLIT: &str = "cases:notes_case:notes_form:split:panel";
const NOTES_STATUS: &str = "cases:notes_case:notes_status";

/// The html of the element at `path`, its quotes as written.
fn quoted(tester: &Tester, path: &str) -> String {
    tester
        .element(path)
        .unwrap_or_else(|| panic!("the page shows {path}"))
        .html()
        .replace("&quot;", "\"")
}

#[tokio::test]
async fn the_notes_show_beside_their_preview_which_hides_and_keeps_in_step_as_the_session_keeps() {
    let mut tester = showcase();
    tester.start::<CodeEditorPage>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("cases:notes_case:notes_form:notes_name", "NOTES.md")
        .assert_text(
            NOTES_STATUS,
            "Type on the left, and the preview follows; the server keeps the notes and how they show.",
        )
        .assert_text("cases:notes_case:notes_form:toggle_preview", "Hide the preview")
        .assert_attribute("cases:notes_case:notes_form:toggle_preview", "aria-expanded", "true");
    let editor = quoted(&tester, NOTES_EDITOR);
    for part in [
        r#""language":"markdown""#,
        r#""wrap":true"#,
        r#"data-modified="false""#,
        r#"data-antilia-code-key="bails-cases:notes_case:notes_form:split:panel:first""#,
        r#"aria-label="NOTES.md""#,
    ] {
        assert!(editor.contains(part), "{part} in {editor}");
    }
    assert!(
        !editor.contains("antilia-resizable"),
        "the box around resizes, not the editor: {editor}"
    );
    let preview = quoted(&tester, NOTES_PREVIEW);
    assert!(
        preview.contains(r#"{"editor":"bails-cases:notes_case:notes_form:split:panel:first","step":false"#),
        "{preview}"
    );
    assert!(quoted(&tester, "cases:notes_case:notes_form:split").contains("antilia-resizable-vertical"));

    tester
        .fire_with(
            NOTES_EDITOR,
            "code-change",
            &[("text", "# Changed\n"), ("ranges", "2:2")],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    tester.fire_with(NOTES_EDITOR, "code-save", &[("ranges", "2:2")]).await;
    let calls = tester.calls();
    assert_eq!(calls[0].name, "antilia-code-editor-saved", "{calls:?}");
    assert_eq!(
        calls[0].args,
        vec![
            serde_json::json!("bails-cases:notes_case:notes_form:split:panel:first"),
            serde_json::json!("# Changed\n")
        ]
    );
    tester.assert_text(NOTES_STATUS, "Saved NOTES.md.");

    tester.click("cases:notes_case:notes_form:toggle_preview").await;
    let calls = tester.calls();
    assert_eq!(calls[0].name, "antilia.split.collapse", "{calls:?}");
    assert_eq!(calls[0].args[0]["pane"], "second");
    tester
        .assert_not_updated(NOTES_SPLIT)
        .assert_text(NOTES_STATUS, "The preview is hidden: the editor has all the room.")
        .assert_text("cases:notes_case:notes_form:toggle_preview", "Show the preview")
        .assert_attribute("cases:notes_case:notes_form:toggle_preview", "aria-expanded", "false");
    for (collapsed, said, button) in [
        (
            "first",
            "The editor is hidden: the preview has all the room.",
            "Hide the preview",
        ),
        ("", "The editor and the preview share the room.", "Hide the preview"),
        (
            "second",
            "The preview is hidden: the editor has all the room.",
            "Show the preview",
        ),
    ] {
        tester
            .fire_with(NOTES_SPLIT, "split", &[("position", "35%"), ("collapsed", collapsed)])
            .await;
        tester
            .assert_text(NOTES_STATUS, said)
            .assert_text("cases:notes_case:notes_form:toggle_preview", button);
    }
    tester
        .fire_with("cases:notes_case:notes_form:in_step", "change", &[("in_step", "on")])
        .await;
    tester.assert_updated(NOTES_PREVIEW);
    assert!(quoted(&tester, NOTES_PREVIEW).contains(r#""step":true"#));
    tester
        .fire_with(
            NOTES_EDITOR,
            "code-change",
            &[("text", "# Changed again\n"), ("ranges", "0:0")],
        )
        .await;
    tester
        .fire_with("cases:notes_case:notes_form:split", "resize", &[("height", "500")])
        .await;
    tester.assert_status(StatusCode::OK);

    tester.start::<CodeEditorPage>(()).await;
    tester
        .assert_text("cases:notes_case:notes_form:toggle_preview", "Show the preview")
        .assert_attribute(NOTES_SPLIT, "data-antilia-collapsed", "second")
        .assert_attribute(NOTES_SPLIT, "data-antilia-position", "35%")
        .assert_attribute("cases:notes_case:notes_form:split", "data-antilia-height", "500");
    let editor = quoted(&tester, NOTES_EDITOR);
    assert!(
        editor.contains("# Changed again") && editor.contains(r#"data-modified="true""#),
        "{editor}"
    );
    assert!(quoted(&tester, NOTES_PREVIEW).contains(r#""step":true"#));
}

/// The paths of the code editor page's files in tabs.
const FILES: &str = "cases:files_case:files";
const FILES_STATUS: &str = "cases:files_case:files_status";

#[tokio::test]
async fn the_files_open_in_tabs_that_ask_before_one_with_changes_closes() {
    let mut tester = showcase();
    tester.start::<CodeEditorPage>(()).await;
    let files = tester.element(FILES).expect("the files").html().to_owned();
    for name in ["Order.java", "words.js", "package.json", "README.md"] {
        assert!(
            files.contains(&format!("aria-label=\"Close {name}\"")),
            "{name} in {files}"
        );
    }
    assert_eq!(files.matches("class=\"antilia-tab-mark\"").count(), 4, "{files}");
    let java = quoted(&tester, "cases:files_case:files:java:form:editor");
    assert!(
        java.contains(r#""language":"java""#) && java.contains(r#"data-modified="false""#),
        "{java}"
    );
    tester.assert_text(
        FILES_STATUS,
        "Edit a file and its tab is marked; Ctrl+S or Save saves it; closing one with changes asks first.",
    );

    tester
        .fire_with(
            "cases:files_case:files:json:form:editor",
            "code-change",
            &[("text", "{}"), ("ranges", "0:0")],
        )
        .await;
    tester
        .fire_with(
            "cases:files_case:files:json:form:editor",
            "code-save",
            &[("ranges", "0:0")],
        )
        .await;
    assert_eq!(
        tester.calls()[0].args,
        vec![
            serde_json::json!("bails-cases:files_case:files:json:form:editor"),
            serde_json::json!("{}")
        ]
    );
    tester.assert_text(FILES_STATUS, "Saved package.json.");

    tester
        .fire_with(FILES, "closing", &[("tab", "javascript"), ("modified", "false")])
        .await;
    tester.assert_text(FILES_STATUS, "Closed words.js.");
    assert!(!open(&tester, "cases:files_case:closing_dialog"));

    tester
        .fire_with(
            "cases:files_case:files:java:form:editor",
            "code-change",
            &[("text", "class A {}"), ("ranges", "0:0")],
        )
        .await;
    tester
        .fire_with(FILES, "closing", &[("tab", "java"), ("modified", "false")])
        .await;
    assert!(
        open(&tester, "cases:files_case:closing_dialog"),
        "the server knows of the changes the browser did not see"
    );
    let asked = tester
        .element("cases:files_case:closing_dialog")
        .unwrap()
        .html()
        .to_owned();
    assert!(
        asked.contains("Close Order.java?")
            && asked.contains("The changes in Order.java are not saved. Close the tab and lose them?"),
        "{asked}"
    );
    tester.click("cases:files_case:closing_dialog:discard").await;
    assert!(!open(&tester, "cases:files_case:closing_dialog"));
    tester.assert_text(FILES_STATUS, "Closed Order.java.");

    tester
        .fire_with(FILES, "closing", &[("tab", "markdown"), ("modified", "true")])
        .await;
    assert!(
        open(&tester, "cases:files_case:closing_dialog"),
        "the browser saw changes"
    );
    let asked = tester
        .element("cases:files_case:closing_dialog")
        .unwrap()
        .html()
        .to_owned();
    assert!(asked.contains("Close README.md?"), "{asked}");
}

/// The paths of the code editor page's settings in JSON.
const JSON_EDITOR: &str = "cases:json_case:json_form:editor";
const JSON_STATUS: &str = "cases:json_case:json_form:json_status";

#[tokio::test]
async fn the_settings_are_checked_and_saved_as_the_user_leaves_them_once_well_formed() {
    let mut tester = showcase();
    tester.start::<CodeEditorPage>(()).await;
    tester
        .assert_text("cases:json_case:json_form:name", "settings.json")
        .assert_contains(r#"for="code-editor-settings-text""#)
        .assert_text(
            JSON_STATUS,
            "Change the JSON and leave the editor: the server validates it and saves it when it is well formed.",
        );
    let editor = quoted(&tester, JSON_EDITOR);
    for part in [r#""language":"json""#, r#""saveOnBlur":true"#, r#""readOnly":false"#] {
        assert!(editor.contains(part), "{part} in {editor}");
    }

    tester
        .fire_with(
            JSON_EDITOR,
            "code-blur",
            &[("text", "{ \"theme\": }"), ("ranges", "0:0")],
        )
        .await;
    let calls = tester.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(
        calls[0].args[1],
        serde_json::json!([[11, 12, "Line 1, column 12: a value was expected, not '}'."]])
    );
    tester.fire_with(JSON_EDITOR, "code-save", &[("ranges", "0:0")]).await;
    tester.assert_text(JSON_STATUS, "settings.json is not saved: its JSON has an error.");
    let told = shown(&tester).join(",");
    assert!(
        told.contains(r#""type":"error""#)
            && told.contains("settings.json is not saved. Line 1, column 12: a value was expected, not '}'."),
        "a notification tells the error: {told}"
    );
    assert!(
        tester
            .calls()
            .iter()
            .all(|call| call.name != "antilia-code-editor-saved"),
        "nothing is saved"
    );

    tester
        .fire_with(
            JSON_EDITOR,
            "code-save",
            &[("text", "{ \"theme\": \"dusk\" }"), ("ranges", "0:0")],
        )
        .await;
    tester.assert_text(JSON_STATUS, "Saved settings.json: the JSON is well formed.");
    let names: Vec<String> = tester.calls().into_iter().map(|call| call.name).collect();
    assert_eq!(
        names,
        [
            "antilia-code-editor-errors",
            "antilia-code-editor-saved",
            "antilia-code-editor-errors"
        ]
    );

    tester
        .fire_with(
            "cases:json_case:json_controls:read_only",
            "change",
            &[("read_only", "on")],
        )
        .await;
    tester
        .fire_with("cases:json_case:json_controls:save_on_blur", "change", &[])
        .await;
    tester.assert_updated("cases:json_case:json_form");
    let editor = quoted(&tester, JSON_EDITOR);
    assert!(
        editor.contains(r#""saveOnBlur":false"#) && editor.contains(r#""readOnly":true"#),
        "{editor}"
    );

    tester.start::<CodeEditorPage>(()).await;
    let editor = quoted(&tester, JSON_EDITOR);
    assert!(
        editor.contains(r#""saveOnBlur":false"#)
            && editor.contains(r#""readOnly":true"#)
            && editor.contains(r#"{ "theme": "dusk" }</textarea>"#)
            && editor.contains(r#"data-modified="false""#),
        "{editor}"
    );
}

async fn cards() -> Tester {
    let mut tester = showcase();
    tester.start::<JsonListPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The keys of the cards the list shows, in their order.
fn card_keys(tester: &Tester) -> Vec<String> {
    let html = tester.element("users").expect("the list").html().to_owned();
    html.match_indices(" data-key=\"")
        .map(|(at, found)| {
            let rest = &html[at + found.len()..];
            rest[..rest.find('"').expect("the key ends")].to_owned()
        })
        .collect()
}

/// The names on the cards the list shows, in their order.
fn card_names(tester: &Tester) -> Vec<String> {
    let html = tester.element("users").expect("the list").html().to_owned();
    html.split("class=\"user-card__name\"><a")
        .skip(1)
        .map(|rest| {
            let rest = &rest[rest.find('>').expect("the link's tag ends") + 1..];
            rest[..rest.find("</a>").expect("the name ends")].to_owned()
        })
        .collect()
}

async fn card_act(tester: &mut Tester, action: &str, key: &str) {
    tester
        .fire_with("users", "action", &[("action", action), ("key", key)])
        .await;
    tester.assert_status(StatusCode::OK);
}

#[tokio::test]
async fn the_json_list_shows_its_users_as_cards_24_at_a_time() {
    let mut tester = cards().await;
    assert_eq!(card_keys(&tester).len(), 24);
    tester
        .assert_contains("role=\"feed\"")
        .assert_contains("aria-label=\"Users\"")
        .assert_contains("json-infinite-list--scrolling")
        .assert_contains(" data-bails-push=\"grid-users~")
        .assert_contains("aria-posinset=\"24\"")
        .assert_contains("<dt>Cell phone</dt><dd>")
        .assert_contains("-555-")
        .assert_contains("class=\"antilia-progress-bar-value\" max=\"100\" value=\"")
        .assert_contains("/progress-bar-")
        .assert_contains("Click a card to see the user here.");
    let names = card_names(&tester);
    let first_names: Vec<String> = names
        .iter()
        .map(|name| name.split(' ').next().unwrap_or_default().to_lowercase())
        .collect();
    assert!(first_names.is_sorted(), "by first name: {names:?}");
    let html = tester.element("users").expect("the list").html().to_owned();
    // A user another test adds meanwhile, whose name is markup, may come first.
    let plain = names
        .iter()
        .find(|name| name.chars().all(|letter| letter.is_alphabetic() || letter == ' '))
        .expect("a name of letters");
    let initials: String = plain.split(' ').filter_map(|part| part.chars().next()).collect();
    assert!(
        html.contains(&format!("aria-hidden=\"true\">{initials}</div>")),
        "{initials} in {html}"
    );

    tester.fire_with("users", "action", &[("action", MORE_ACTION)]).await;
    tester.assert_updated("users");
    assert_eq!(card_keys(&tester).len(), 48);
}

#[tokio::test]
async fn the_json_lists_filter_and_sort_start_it_over_at_its_top() {
    let mut tester = cards().await;
    tester
        .fire_with("options:filter", "input", &[("filter", "yusuf")])
        .await;
    tester.assert_updated("users");
    assert!(tester.calls().iter().any(|call| call.name == TOP_CALL));
    let names = card_names(&tester);
    assert!(!names.is_empty());
    assert!(
        names.iter().all(|name| name.to_lowercase().contains("yusuf")),
        "{names:?}"
    );

    tester.form("options").select("sort", "last_name").submit().await;
    let last_names: Vec<String> = card_names(&tester)
        .iter()
        .map(|name| name.rsplit(' ').next().unwrap_or_default().to_lowercase())
        .collect();
    assert!(last_names.is_sorted(), "by last name: {last_names:?}");

    tester
        .fire_with("options:filter", "input", &[("filter", "Nobody at all")])
        .await;
    tester.assert_text("users", "Nothing to show");
}

#[tokio::test]
async fn the_json_list_shows_adds_edits_repainting_the_card_alone_and_deletes_a_user() {
    let mut tester = cards().await;
    let first = card_keys(&tester)[0].clone();
    card_act(&mut tester, "details", &first).await;
    tester
        .assert_updated("details")
        .assert_not_updated("users")
        .assert_contains("Selected user</legend>")
        .assert_not_contains("Click a card to see the user here.");

    tester.click("options:add").await;
    assert!(open(&tester, "edit_dialog"));
    tester
        .assert_text("edit_dialog:edit_title", "New user")
        .assert_attribute("edit_dialog:edit_form:city", "placeholder", "City")
        .assert_value("edit_dialog:edit_form:country", "")
        .assert_contains(">Choose One<");
    tester
        .form("edit_dialog:edit_form")
        .fill("first_name", "<b>Quill</b>")
        .fill("last_name", "Jsonlist")
        .select("country", "DE")
        .fill("city", "Leipzig")
        .fill("address", "1 Mill Lane")
        .submit_with("save")
        .await;
    assert!(
        notifications(&tester).contains("Added &lt;b&gt;Quill&lt;/b&gt; Jsonlist."),
        "{}",
        notifications(&tester)
    );
    assert!(!open(&tester, "edit_dialog"));

    tester
        .fire_with("options:filter", "input", &[("filter", "jsonlist")])
        .await;
    let keys = card_keys(&tester);
    assert_eq!(keys.len(), 1);
    let key = keys[0].clone();
    tester
        .assert_contains("&lt;b&gt;Quill&lt;/b&gt; Jsonlist")
        .assert_not_contains("<b>Quill</b>")
        .assert_contains("1 Mill Lane, Leipzig, Germany")
        .assert_contains("aria-hidden=\"true\">&lt;J</div>");

    card_act(&mut tester, "edit", &key).await;
    assert!(open(&tester, "edit_dialog"));
    tester.assert_value("edit_dialog:edit_form:city", "Leipzig");
    tester
        .form("edit_dialog:edit_form")
        .fill("city", &"x".repeat(61))
        .submit_with("save")
        .await;
    tester.assert_attribute("edit_dialog:edit_form:city", "aria-invalid", "true");
    tester
        .form("edit_dialog:edit_form")
        .fill("city", "Bergen")
        .select("country", "NO")
        .submit_with("save")
        .await;
    tester
        .assert_updated(&format!("users:entries:{key}"))
        .assert_not_updated("users")
        .assert_updated("details")
        .assert_contains("1 Mill Lane, Bergen, Norway");

    card_act(&mut tester, "delete", &key).await;
    assert!(open(&tester, "delete_dialog"));
    tester.assert_text("delete_dialog:question", "Delete <b>Quill</b> Jsonlist?");
    tester.click("delete_dialog:confirm").await;
    tester
        .assert_not_updated("users")
        .assert_not_updated(&format!("users:entries:{key}"));
    assert!(
        notifications(&tester).contains("Deleted &lt;b&gt;Quill&lt;/b&gt; Jsonlist."),
        "{}",
        notifications(&tester)
    );
    assert!(card_keys(&tester).is_empty());
    tester
        .assert_updated("details")
        .assert_contains("Click a card to see the user here.");

    card_act(&mut tester, "edit", &key).await;
    tester.assert_updated("users");
    assert!(
        notifications(&tester).contains("no longer exists"),
        "{}",
        notifications(&tester)
    );
}

#[tokio::test]
async fn the_json_list_works_without_javascript() {
    let mut tester = cards().await;
    let html = tester.html().to_owned();
    let more = html
        .split("class=\"json-infinite-list-more\" href=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("the link to more")
        .replace("&amp;", "&");
    tester.get(&more).await;
    tester.reload().await;
    assert_eq!(card_keys(&tester).len(), 48);
    // A seeded user half way down: the users other tests add and delete at the same time shift the cards, and the last
    // one would leave the 48 the edit link looks in; the 1000 seeded have the first ids (#687, #726).
    let first = card_keys(&tester)
        .into_iter()
        .skip(24)
        .find(|key| key.parse::<u32>().is_ok_and(|id| id <= 1000))
        .expect("a seeded user");
    let html = tester.html().to_owned();
    let edit = html
        .split(&format!("e=users:entries:{first}.action-65646974-"))
        .next()
        .and_then(|before| before.rsplit("href=\"").next())
        .map(|start| format!("{start}e=users:entries:{first}.action-65646974-"))
        .expect("the edit link's start");
    let rest = html
        .split(&format!("e=users:entries:{first}.action-65646974-"))
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("the edit link's end");
    tester.get(&format!("{edit}{rest}").replace("&amp;", "&")).await;
    tester.reload().await;
    assert!(open(&tester, "edit_dialog"));
    tester.assert_contains("Selected user</legend>");
}

#[tokio::test]
async fn the_breadcrumbs_lead_through_the_site_the_folders_and_a_long_trail() {
    let mut tester = showcase();
    tester.get("/breadcrumbs?path=products/computers").await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("cases:site_case:site_heading", "Computers");
    let site = tester
        .element("cases:site_case:site_trail")
        .expect("the site's trail")
        .html()
        .to_owned();
    assert!(
        site.contains(r#"<a class="antilia-breadcrumb-link" href="/breadcrumbs?path=products">"#)
            && site.contains(r#"<span class="antilia-breadcrumb-label">Computers</span></span></li></ol>"#),
        "{site}"
    );
    tester.get("/breadcrumbs?path=products/nowhere").await;
    tester.assert_text("cases:site_case:site_heading", "Home");

    tester.get("/breadcrumbs?path=products").await;
    let pages = tester
        .element("cases:site_case:site_pages:phones:link:icon")
        .expect("the icon of a page below")
        .html()
        .to_owned();
    assert!(pages.contains("<svg"), "{pages}");

    let folders = tester
        .element("cases:folders_case:folder_view:folder_trail")
        .expect("the folders' trail")
        .html()
        .to_owned();
    assert!(
        folders.contains("Show the whole path (1 more)")
            && folders.contains("antilia-breadcrumb-chevron")
            && folders.contains(r#"aria-label="Folders""#)
            && folders.matches("<svg").count() == 1,
        "{folders}"
    );
    tester
        .click("cases:folders_case:folder_view:subfolders:main:open")
        .await;
    tester
        .assert_updated("cases:folders_case:folder_view")
        .assert_text("cases:folders_case:folder_view:folder_heading", "main");
    tester.click("cases:folders_case:folder_view:folder_trail:1").await;
    tester.assert_text("cases:folders_case:folder_view:folder_heading", "Documents");

    tester.assert_text("cases:settings_case:settings_status", "Choose a crumb.");
    tester
        .fire_with(
            "cases:settings_case:form:separator",
            "change",
            &[("separator", "arrow")],
        )
        .await;
    tester
        .assert_updated("cases:settings_case:preview")
        .assert_not_updated("cases:settings_case:form");
    tester
        .fire_with("cases:settings_case:form:max_items", "change", &[("max_items", "0")])
        .await;
    let trail = tester
        .element("cases:settings_case:preview:settings_trail")
        .expect("the settings' trail")
        .html()
        .to_owned();
    assert!(
        trail.contains("antilia-breadcrumb-arrow") && !trail.contains("antilia-breadcrumb-more"),
        "{trail}"
    );
    tester.click("cases:settings_case:preview:settings_trail:3").await;
    tester
        .assert_updated("cases:settings_case:settings_status")
        .assert_text("cases:settings_case:settings_status", "You chose widgets, via Ajax.");
}

#[tokio::test]
async fn the_split_panels_keep_the_files_in_the_session_and_switch_the_settings_by_ajax() {
    let mut tester = showcase();
    tester.start::<SplitPanelPage>(()).await;
    tester.assert_status(StatusCode::OK).assert_text(
        "sizes",
        "The files take 220 px of the width, the editor 65 % of the height.",
    );
    let layout = tester.element("files_split").expect("the layout").html().to_owned();
    assert!(
        layout.contains(r#"data-antilia-min="140px" data-antilia-max="50%""#)
            && !layout.contains("data-antilia-stack-below")
            && layout.contains(r#"class="antilia-split-pane antilia-split-second"><div bails:id="second" class="antilia-split antilia-split-vertical"#),
        "{layout}"
    );

    tester
        .fire_with("files_split", "split", &[("position", "300px"), ("collapsed", "")])
        .await;
    tester
        .fire_with("files_split:second", "split", &[("position", "40%"), ("collapsed", "")])
        .await;
    tester.assert_updated("sizes").assert_text(
        "sizes",
        "The files take 300 px of the width, the editor 40 % of the height.",
    );
    tester
        .fire_with("files_split", "split", &[("position", "300px"), ("collapsed", "first")])
        .await;
    tester.assert_text(
        "sizes",
        "The files take none of the width, the editor 40 % of the height.",
    );

    tester.start::<SplitPanelPage>(()).await;
    tester.assert_text(
        "sizes",
        "The files take none of the width, the editor 65 % of the height.",
    );

    tester.fire_with("form:vertical", "change", &[("vertical", "on")]).await;
    tester.fire_with("form:resizable", "change", &[]).await;
    tester.fire_with("form:collapsible", "change", &[]).await;
    let settings = tester
        .element("settings")
        .expect("the settings' panel")
        .html()
        .to_owned();
    assert!(
        settings.contains("antilia-split-vertical antilia-split-fixed")
            && !settings.contains("data-bails-on-split")
            && !settings.contains("antilia-split-collapse"),
        "{settings}"
    );
}

#[tokio::test]
async fn the_buttons_come_in_every_variant_and_size_and_tell_which_was_clicked() {
    let mut tester = showcase();
    tester.start::<ButtonsPage>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("clicked", "Click a button.")
        .assert_text("matrix:sizes:large:size", "Large")
        .assert_text("matrix:variants:ghost:variant", "Ghost")
        .assert_text("matrix:variants:primary:cells:small:text", "Save")
        .assert_attribute(
            "matrix:variants:danger:cells:large:icon",
            "class",
            "ant-button ant-button--danger ant-button--large ant-button--icon-only",
        )
        .assert_attribute("matrix:variants:danger:cells:large:icon", "aria-label", "Delete")
        .assert_attribute("matrix:variants:danger:cells:large:icon", "title", "Delete")
        .assert_attribute("disabled:each:secondary:button", "disabled", "disabled")
        .assert_attribute("link", "href", "#buttons-as-links")
        .assert_text("link", "Read more");
    let svg = tester
        .element("matrix:variants:primary:cells:medium:icon_text")
        .expect("a button with an icon and a text")
        .html()
        .to_owned();
    assert!(svg.contains("<svg"), "{svg}");

    tester.click("matrix:variants:danger:cells:large:icon").await;
    tester
        .assert_updated("clicked")
        .assert_text("clicked", "Clicked: Danger · Large · Delete");

    tester.fire_with("options:icons", "change", &[("icons", "font")]).await;
    tester.assert_updated("matrix").assert_updated("disabled");
    let font = tester
        .element("matrix:variants:primary:cells:medium:icon_text")
        .expect("a button with an icon and a text")
        .html()
        .to_owned();
    assert!(
        font.contains("fa-solid fa-floppy-disk") && !font.contains("<svg"),
        "{font}"
    );
}

#[tokio::test]
async fn the_buttons_speak_the_language_asked() {
    for (language, clicked, large) in [
        ("de", "Klicken Sie auf eine Schaltfläche.", "Groß"),
        ("es", "Pulse un botón.", "Grande"),
        ("fr", "Cliquez sur un bouton.", "Grande"),
    ] {
        let mut tester = showcase();
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<ButtonsPage>(()).await;
        tester
            .assert_text("clicked", clicked)
            .assert_text("matrix:sizes:large:size", large);
    }
}

#[tokio::test]
async fn the_progress_bar_advances_by_its_timer_until_it_is_full() {
    let mut tester = showcase();
    tester.start::<ProgressBarPage>(()).await;
    tester.assert_status(StatusCode::OK).assert_text("toggle", "Start");
    let bar = |tester: &Tester, path: &str| tester.element(path).expect("a bar").html().to_owned();
    assert!(bar(&tester, "bar").contains(r#"value="0""#), "{}", bar(&tester, "bar"));
    assert!(
        bar(&tester, "finished").contains(r#"value="100""#),
        "{}",
        bar(&tester, "finished")
    );
    assert!(
        !bar(&tester, "unknown").contains("value="),
        "{}",
        bar(&tester, "unknown")
    );
    assert!(bar(&tester, "still").contains("still"), "{}", bar(&tester, "still"));

    tester.click("toggle").await;
    tester.assert_updated("toggle").assert_text("toggle", "Pause");
    for _ in 0..34 {
        tester.fire("bar", "timer").await;
    }
    assert!(
        bar(&tester, "bar").contains(r#"value="100""#),
        "{}",
        bar(&tester, "bar")
    );
    assert!(
        bar(&tester, "still").contains(r#"value="100""#),
        "{}",
        bar(&tester, "still")
    );
    tester.assert_text("toggle", "Start");

    tester.click("reset").await;
    tester.assert_updated("bar").assert_updated("still");
    assert!(bar(&tester, "bar").contains(r#"value="0""#), "{}", bar(&tester, "bar"));
}

#[tokio::test]
async fn the_progress_bar_speaks_the_language_asked() {
    for (language, start, unknown) in [
        ("de", "Starten", "Unbekannter Fortschritt"),
        ("es", "Iniciar", "Progreso desconocido"),
        ("fr", "Démarrer", "Progression inconnue"),
    ] {
        let mut tester = showcase();
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<ProgressBarPage>(()).await;
        tester.assert_text("toggle", start).assert_contains(unknown);
    }
}

#[tokio::test]
async fn a_popover_opens_at_the_button_clicked_in_the_design_and_variant_chosen() {
    let mut tester = showcase();
    tester.start::<PopoversPage>(()).await;
    let button = |place: &str| format!("cases:placements_case:placements:{place}:button");
    tester
        .assert_status(StatusCode::OK)
        .assert_text(&button("top-left"), "Top left")
        .assert_text(&button("auto"), "Auto")
        .assert_attribute(
            &button("left-center"),
            "class",
            "ant-button ant-button--secondary ant-button--small popovers-demo__place popovers-demo__place--left-center",
        );
    let shown = |tester: &Tester| tester.element("popover").expect("the popover").html().to_owned();
    assert!(!shown(&tester).contains("data-trigger"), "{}", shown(&tester));

    tester
        .fire_with("cases:placements_case:controls:design", "change", &[("design", "neon")])
        .await;
    tester
        .fire_with(
            "cases:placements_case:controls:variant",
            "change",
            &[("variant", "warning")],
        )
        .await;
    tester.click(&button("right-bottom")).await;
    tester.assert_updated("popover");
    let html = shown(&tester);
    for expected in [
        r#"data-trigger="bails-cases:placements_case:placements:right-bottom:button""#,
        r#"data-placement="right-bottom""#,
        "Right bottom",
        "Opened Right bottom, in the design and the variant chosen above.",
        "neon",
        "warning",
    ] {
        assert!(html.contains(expected), "{expected}: {html}");
    }

    // The same button again closes it.
    tester.click(&button("right-bottom")).await;
    assert!(!shown(&tester).contains("data-trigger"), "{}", shown(&tester));
}

#[tokio::test]
async fn the_server_fills_its_popovers_and_renames_the_project_in_one() {
    let mut tester = showcase();
    tester.start::<PopoversPage>(()).await;
    let project = "cases:rich_case:project";
    tester.assert_text(project, "Apollo");

    tester.click("cases:rich_case:ask").await;
    tester.assert_updated("status");
    let status = tester.element("status").expect("the popover").html().to_owned();
    for expected in [r#"data-trigger="bails-cases:rich_case:ask""#, "Bails", "Rust", "Up for"] {
        assert!(status.contains(expected), "{expected}: {status}");
    }

    tester.click("cases:rich_case:rename_open").await;
    tester
        .assert_updated("rename")
        .assert_value("rename:rename_form:name", "Apollo");
    tester
        .form("rename:rename_form")
        .fill("name", "  ")
        .submit_with("save")
        .await;
    tester.assert_text("rename:rename_form:name_missing", "Give the project a name.");
    tester
        .form("rename:rename_form")
        .fill("name", "<Gemini>")
        .submit_with("save")
        .await;
    tester
        .assert_text(project, "<Gemini>")
        .assert_contains("&lt;Gemini&gt;");
    let rename = tester.element("rename").expect("the popover").html().to_owned();
    assert!(!rename.contains("data-trigger"), "{rename}");
}

#[tokio::test]
async fn one_popover_tells_of_a_design_a_field_and_a_country() {
    let mut tester = showcase();
    tester.start::<PopoversPage>(()).await;
    for (button, expected) in [
        (
            "cases:gallery_case:gallery:designs:comic:open_it",
            "antilia-popover-comic",
        ),
        ("cases:fields_case:fields:password:help", "At least 12 characters."),
        ("cases:table_case:countries:0:about", "ISO"),
    ] {
        tester.click(button).await;
        tester.assert_updated("popover");
        let html = tester.element("popover").expect("the popover").html().to_owned();
        assert!(html.contains(expected), "{button}: {expected}: {html}");
        assert!(
            html.contains(&format!(r#"data-trigger="bails-{button}""#)),
            "{button}: {html}"
        );
    }
    tester.assert_attribute(
        "cases:fields_case:fields:password:help",
        "aria-label",
        "Help on Password",
    );
}

#[tokio::test]
async fn the_popovers_speak_the_language_asked() {
    for (language, auto, ask) in [
        ("de", "Automatisch", "Den Server fragen"),
        ("es", "Automático", "Preguntar al servidor"),
        ("fr", "Automatique", "Demander au serveur"),
    ] {
        let mut tester = showcase();
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<PopoversPage>(()).await;
        tester
            .assert_text("cases:placements_case:placements:auto:button", auto)
            .assert_text("cases:rich_case:ask", ask);
    }
}

/// The URL a lazy panel's placeholder at `path` loads its content from.
fn lazy_url(tester: &Tester, path: &str) -> String {
    let panel = tester.element(path).expect("the lazy panel");
    assert_eq!(panel.attribute("aria-busy"), Some("true"), "{path}");
    panel
        .attribute(bails::lazy::LAZY_ATTRIBUTE)
        .expect("the URL of its content")
        .to_owned()
}

/// The HTML of the content a lazy panel's placeholder at `path` loads, or the status of a failed load.
async fn lazy_content(tester: &mut Tester, path: &str) -> std::result::Result<String, StatusCode> {
    let url = lazy_url(tester, path);
    tester.set_header(http::header::HeaderName::from_static("bails-ajax"), "1");
    let loaded = tester.fetch_url(url).await;
    if loaded.status() != StatusCode::OK {
        return Err(loaded.status());
    }
    let answer: serde_json::Value = loaded.json();
    Ok(answer["updates"][0]["html"].as_str().expect("the content").to_owned())
}

#[tokio::test]
async fn the_lazy_panels_load_after_the_page_one_fails_and_one_in_a_tab_loads_when_chosen() {
    let mut tester = showcase();
    tester.set_header(ACCEPT_LANGUAGE, "es");
    tester.start::<LazyPanelPage>(Default::default()).await;
    tester
        .assert_contains("<title>Panel de carga diferida · Bails Widgets (BW)</title>")
        .assert_contains("Cargando el informe…")
        .assert_contains("Cargando el archivo…")
        .assert_attribute("archive", bails::lazy::LAZY_SPINNER_ATTRIBUTE, "dots")
        .assert_attribute(
            "archive",
            bails::lazy::LAZY_FAILURE_ATTRIBUTE,
            "No se pudo cargar el archivo.",
        )
        .assert_attribute("archive", bails::lazy::LAZY_RETRY_ATTRIBUTE, "Intentar de nuevo");
    assert!(
        !tester.html().contains("pedidos este mes"),
        "the report waits for its load"
    );
    assert!(
        tester.element("tabs:history:loaded").is_none(),
        "the history waits for its tab"
    );

    let report = lazy_content(&mut tester, "report").await.expect("the report loads");
    assert!(report.contains("pedidos este mes, cargados a las"), "{report}");
    assert!(!report.contains("bails-lazy"), "{report}");
    assert!(lazy_content(&mut tester, "archive").await.is_err(), "the archive fails");

    tester.click("again").await;
    tester.assert_updated("report");
    lazy_url(&tester, "report");

    tester.get("/lazy-panel?tab=history").await;
    tester.assert_attribute("tabs:history:loaded", bails::lazy::LAZY_SPINNER_ATTRIBUTE, "bar");
    let history = lazy_content(&mut tester, "tabs:history:loaded")
        .await
        .expect("the history loads");
    assert!(history.contains("El historial, cargado a las"), "{history}");
}
