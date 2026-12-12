//! The theme editor's example, driven with the tester: the editor starts from the theme the visitor chose on the
//! site, its preview shows the widgets in the theme being edited, a color typed changes its style sheet, «Use it on
//! the whole page» puts the page's `<body>` under it, and the page speaks the four languages. The editor itself is
//! tested in `crates/antilia-widgets`, and in a browser in `crates/bails-browser-tests`.

use antilia_widgets::Theme;
use antilia_widgets::theme_editor::{EditedTheme, Property, draft_class};
use bails::{ComponentPath, Mode};
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use themes::{EDITOR, ThemesPage, app, texts};

async fn themes() -> Tester {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<ThemesPage>(()).await;
    tester
}

const PRIMARY: &str = "page:editor:form:properties:primary:value";

fn draft() -> String {
    draft_class(&ComponentPath::parse(EDITOR).unwrap())
}

#[tokio::test]
async fn the_editor_starts_from_the_browsers_theme_and_previews_the_widgets_in_it() {
    let tester = themes().await;

    // The browser's values come from the browser: until then, those of the default theme.
    tester
        .assert_status(StatusCode::OK)
        .assert_value("page:editor:form:restart:start", "browser")
        .assert_attribute("page:editor:probe", "data-antilia-theme-probe", "browser")
        .assert_value(PRIMARY, &EditedTheme::default().value(Property::Primary))
        .assert_visible("page:whole")
        .assert_invisible("page:preview_only");
    let table = tester
        .element("page:editor:sample:tabs:table")
        .expect("the preview's table");
    assert!(table.text().contains("Grace Hopper"), "{}", table.text());
    let sample = tester.element("page:editor:sample").expect("the preview");
    let classes = sample.attribute("class").unwrap_or_default();
    assert!(classes.split(' ').any(|class| class == draft()), "{classes}");
    let body = tester.element("page").expect("the body");
    assert!(
        !body.attribute("class").unwrap_or_default().contains(&draft()),
        "the page is not under the theme being edited"
    );
    tester.assert_not_contains(" style=");
}

#[tokio::test]
async fn the_editor_starts_from_the_theme_the_visitor_chose_on_the_site() {
    let mut tester = Tester::new(app(Mode::Development));
    tester.set_cookie(site_bar::COOKIE, "navy.antilia");
    tester.start::<ThemesPage>(()).await;

    let navy = EditedTheme::starting(&Theme::NAVY);
    tester
        .assert_value("page:editor:form:restart:start", "navy")
        .assert_value(PRIMARY, &navy.value(Property::Primary));
}

#[tokio::test]
async fn a_color_typed_changes_the_style_sheet_of_the_preview_and_of_the_whole_page_once_it_is_under_it() {
    let mut tester = themes().await;

    tester.click("page:whole").await;
    tester
        .assert_updated("page")
        .assert_visible("page:preview_only")
        .assert_invisible("page:whole");
    let body = tester.element("page").expect("the body");
    let classes = body.attribute("class").unwrap_or_default();
    assert!(classes.split(' ').any(|class| class == draft()), "{classes}");

    tester
        .fire_with(PRIMARY, "input", &[("properties:primary:value", "#1f2a5c")])
        .await;
    tester.assert_updated("page:editor:sheet").assert_not_updated("page");
    let href = tester
        .element("page:editor:sheet")
        .and_then(|sheet| sheet.attribute("href").map(str::to_owned))
        .expect("the style sheet's link");
    let css = tester.fetch_url(href).await;
    assert!(css.text().starts_with(&format!(".{}{{", draft())), "{}", css.text());
    assert!(
        css.text().contains("--antilia-theme-primary: #1f2a5c;"),
        "{}",
        css.text()
    );

    tester.click("page:preview_only").await;
    let body = tester.element("page").expect("the body");
    assert!(!body.attribute("class").unwrap_or_default().contains(&draft()));
}

#[tokio::test]
async fn the_page_speaks_english_spanish_french_and_german() {
    for (language, title, tab) in [
        ("en", "Theme editor", "Controls"),
        ("es", "Editor de temas", "Controles"),
        ("fr", "Éditeur de thèmes", "Contrôles"),
        ("de", "Farbschema-Editor", "Bedienelemente"),
    ] {
        let mut tester = Tester::new(app(Mode::Development));
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<ThemesPage>(()).await;
        tester
            .assert_contains(&format!("<html lang=\"{language}\" "))
            .assert_contains(&format!("<h1>{title}</h1>"))
            .assert_contains(tab);
    }
}

#[test]
fn every_language_has_every_text() {
    texts().check().unwrap();
}
