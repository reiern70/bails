//! The themes of Advanced Widgets (#223): the element under a theme carries its classes, and the Bootstrap mode of
//! the Bootstrap ones; the page loads the themes' style sheets; and `ThemeChoice` offers every theme with its label,
//! writes the one chosen by Ajax and renders the themed element again.

use antilia_widgets::{Theme, ThemeChoice, ThemeExt, WidgetTextsExt, WidgetsExt};
use bails::{
    App, Component, ComponentExt, Container, HeadItem, Label, Mode, Page, PageContext, Result, Texts, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct Settings {
    theme: Theme,
}

#[template("templates/themes.html")]
struct ThemesView;

struct ThemesPage;

impl Page for ThemesPage {
    type Params = ();
    type State = Settings;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Settings> {
        Ok(Settings::default())
    }

    fn build(_settings: &Settings) -> Box<dyn Component<Settings>> {
        Box::new(ThemesView {
            page: Container::new(themes_view::Page {
                theme: ThemeChoice::new(lens!(Settings => theme), "page"),
                chosen: Label::new(|settings: &Settings| settings.theme.name().to_owned()),
            })
            .theme(|settings: &Settings| settings.theme.clone())
            .with_markup_id(),
        })
    }
}

fn app() -> App {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<ThemesPage>("/themes")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build()
}

async fn themes() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<ThemesPage>(()).await;
    tester
}

#[tokio::test]
async fn the_element_starts_in_the_browsers_theme_and_the_page_loads_the_themes_style_sheets() {
    let tester = themes().await;

    tester
        .assert_attribute("page", "class", &Theme::BROWSER.classes())
        .assert_no_attribute("page", "data-bs-theme")
        .assert_value("page:theme", "browser")
        .assert_text("page:chosen", "browser");
    let head = tester.head();
    for style in Theme::styles() {
        assert!(
            head.contains(&HeadItem::style(style.url())),
            "{} is in the head",
            style.url()
        );
    }
}

#[tokio::test]
async fn the_choice_offers_every_theme_with_its_label() {
    let tester = themes().await;

    for theme in Theme::all() {
        tester.assert_contains(&format!("<option value=\"{}\"", theme.name()));
    }
    tester
        .assert_contains(">Automatic (light or dark)</option>")
        .assert_contains(">Navy blue</option>")
        .assert_contains(">Bootstrap (dark)</option>");
}

#[tokio::test]
async fn a_theme_chosen_is_written_by_ajax_and_the_element_takes_it() {
    let mut tester = themes().await;

    tester
        .fire_with("page:theme", "change", &[("page:theme", "navy")])
        .await;

    tester
        .assert_updated("page")
        .assert_attribute("page", "class", &Theme::NAVY.classes())
        .assert_no_attribute("page", "data-bs-theme")
        .assert_value("page:theme", "navy")
        .assert_text("page:chosen", "navy");
}

#[tokio::test]
async fn a_bootstrap_theme_also_sets_bootstraps_mode() {
    let mut tester = themes().await;

    tester
        .fire_with("page:theme", "change", &[("page:theme", "bootstrap-dark")])
        .await;
    tester
        .assert_attribute("page", "class", &Theme::BOOTSTRAP_DARK.classes())
        .assert_attribute("page", "data-bs-theme", "dark");

    tester
        .fire_with("page:theme", "change", &[("page:theme", "bootstrap")])
        .await;
    tester
        .assert_attribute("page", "class", &Theme::BOOTSTRAP.classes())
        .assert_attribute("page", "data-bs-theme", "light");

    tester
        .fire_with("page:theme", "change", &[("page:theme", "dark")])
        .await;
    tester
        .assert_attribute("page", "class", &Theme::DARK.classes())
        .assert_no_attribute("page", "data-bs-theme");
}

#[tokio::test]
async fn a_theme_the_list_has_not_is_refused_and_the_element_keeps_its_own() {
    let mut tester = themes().await;

    tester
        .fire_with("page:theme", "change", &[("page:theme", "purple")])
        .await;

    tester
        .assert_attribute("page", "class", &Theme::BROWSER.classes())
        .assert_text("page:chosen", "browser");
}
