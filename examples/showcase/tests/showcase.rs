//! The showcase, driven with the tester.

use bails::Mode;
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use showcase::catalog::{Category, DEMOS, Demo, Status};
use showcase::{DatePickerPage, DropdownPage, HomePage, LANGUAGES, app, texts};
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
    assert_eq!(shown, ["dropdown", "date-picker"]);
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
        .assert_text("demo_count", "2")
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

    tester.click("categories:layout:demos:tabs:details_open").await;
    tester
        .assert_text("details:details_title", "Tabs")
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
        .assert_not_contains("bails:path=\"previous\"");

    tester.click("about_open").await;
    tester
        .assert_updated("about")
        .assert_text("about:about_title", "Dropdown")
        .assert_contains("The countries chosen most come first");

    let tester = dates().await;
    tester
        .assert_attribute("previous", "href", "/dropdown")
        .assert_text("previous", "‹ Dropdown")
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
