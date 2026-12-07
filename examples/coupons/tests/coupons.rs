//! The coupons, driven with the tester: the buttons' markup, with the text they copy, the module and style sheets the
//! page loads for them, the buttons an Ajax answer adds and takes out, and the page's theme. The buttons' copying in
//! the browser is the tests' of `crates/bails-browser-tests`.

use antilia_widgets::Theme;
use bails::{HeadItem, Mode};
use bails_test::{StatusCode, Tester};
use coupons::{CouponsPage, ORDER, STYLE, app, code, texts};
use http::header::ACCEPT_LANGUAGE;

async fn coupons() -> Tester {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<CouponsPage>(()).await;
    tester
}

/// The URL of the widgets' asset `name`.
#[track_caller]
fn url(name: &str) -> String {
    antilia_widgets::assets()
        .iter()
        .find(|asset| asset.name() == name)
        .unwrap_or_else(|| panic!("no asset {name}"))
        .url()
        .to_owned()
}

/// The copy buttons' module and style sheets, the themes' first, then Advanced Widgets' and the server's (#400).
fn clipboard() -> Vec<HeadItem> {
    let mut items = vec![HeadItem::script(url("widgets/modules/clipboard.js"))];
    for name in [
        "widgets/themes.css",
        "widgets/look.css",
        "widgets/clipboard.css",
        "widgets/server/clipboard.css",
    ] {
        items.push(HeadItem::style(url(name)));
    }
    items
}

/// The scripts and style sheets of the page: its own, which its `<body>` asks for, and then the clipboard's.
fn head() -> Vec<HeadItem> {
    let mut items = vec![HeadItem::style(STYLE.url())];
    // The bar on top of the page (#222): the themes' and the looks' sheets, then its own.
    items.extend(antilia_widgets::Theme::styles().map(|sheet| HeadItem::style(sheet.url())));
    items.push(HeadItem::style(site_bar::BAR_CSS.url()));
    for item in clipboard() {
        if !items.contains(&item) {
            items.push(item);
        }
    }
    items
}

#[tokio::test]
async fn the_buttons_carry_the_text_they_copy() {
    let tester = coupons().await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text("page:order", ORDER)
        .assert_attribute("page:copy", "data-antilia-copy", ORDER)
        .assert_attribute("page:copy", "data-antilia-copied", "Copied")
        .assert_attribute("page:copy", "type", "button")
        .assert_text("page:codes:rows:1:code", "SAVE-1")
        .assert_attribute("page:codes:rows:1:copy", "data-antilia-copy", "SAVE-1");
    for path in ["page:copy", "page:codes:rows:1:copy"] {
        let button = tester.element(path).unwrap();
        for gone in ["data-antilia", "data-antilia-options", "data-bails-widget"] {
            assert_eq!(button.attribute(gone), None, "{path} has no {gone}");
        }
    }
}

#[tokio::test]
async fn the_page_loads_the_scripts_and_style_sheets_once_however_many_buttons_it_has() {
    let mut tester = coupons().await;
    tester.click("page:add").await.click("page:add").await;
    tester.reload().await;

    tester.assert_text("page:codes:rows:3:code", "SAVE-3");
    assert_eq!(tester.head(), head());
}

#[tokio::test]
async fn the_application_serves_them() {
    let mut tester = coupons().await;

    for item in head() {
        let fetched = tester.fetch_url(item.url.clone()).await;
        assert_eq!(fetched.status(), StatusCode::OK, "{}", item.url);
        assert_eq!(
            fetched.header("cache-control"),
            Some("public, max-age=31536000, immutable"),
            "{}",
            item.url
        );
    }
}

#[tokio::test]
async fn a_new_code_comes_by_ajax_with_its_button() {
    let mut tester = coupons().await;

    tester.click("page:add").await;

    tester
        .assert_updated("page:codes")
        .assert_not_updated("page:copy")
        .assert_text("page:codes:rows:2:code", "SAVE-2")
        .assert_attribute("page:codes:rows:1:copy", "data-antilia-copy", "SAVE-1")
        .assert_attribute("page:codes:rows:2:copy", "data-antilia-copy", "SAVE-2");
    assert_eq!(
        tester.ajax_answer().unwrap().head,
        clipboard(),
        "the answer brings the clipboard's items, which the page has"
    );
}

#[tokio::test]
async fn a_code_removed_by_ajax_takes_its_button_with_it() {
    let mut tester = coupons().await;
    tester.click("page:add").await;

    tester.click("page:codes:rows:1:remove").await;

    tester
        .assert_updated("page:codes")
        .assert_text("page:codes:rows:2:code", "SAVE-2");
    assert!(tester.element("page:codes:rows:1:copy").is_none());
    tester.assert_invisible("page:codes:empty");

    tester.click("page:codes:rows:2:remove").await;
    tester.assert_visible("page:codes:empty");
    assert_eq!(code(2), "SAVE-2");
}

#[tokio::test]
async fn the_page_takes_the_look_chosen_and_its_buttons_stay_as_they_were() {
    let mut tester = coupons().await;
    tester.assert_attribute("page", "class", &Theme::BROWSER.classes());

    tester.click("page:dark").await;

    tester
        .assert_updated("page")
        .assert_attribute("page", "class", "antilia-theme antilia-theme-dark")
        .assert_attribute("page:dark", "aria-disabled", "true")
        .assert_attribute("page:copy", "data-antilia-copy", ORDER)
        .assert_attribute("page:copy", "data-antilia-copied", "Copied");

    tester.click("page:light").await;
    tester.assert_attribute("page", "class", &Theme::DEFAULT.classes());
}

#[tokio::test]
async fn the_coupons_speak_english_spanish_french_and_german() {
    for (language, title, copy, copied, add) in [
        ("en", "Coupons", "Copy", "Copied", "New code"),
        ("es", "Cupones", "Copiar", "Copiado", "Nuevo código"),
        ("fr", "Coupons", "Copier", "Copié", "Nouveau code"),
        ("de", "Gutscheine", "Kopieren", "Kopiert", "Neuer Code"),
    ] {
        let mut tester = Tester::new(app(Mode::Development));
        tester.set_header(ACCEPT_LANGUAGE, language);

        tester.start::<CouponsPage>(()).await;

        tester
            .assert_contains(&format!("<html lang=\"{language}\" "))
            .assert_contains(&format!("<title>{title}</title>"))
            .assert_text("page:copy", copy)
            .assert_text("page:codes:rows:1:copy", copy)
            .assert_attribute("page:copy", "data-antilia-copy", ORDER)
            .assert_attribute("page:copy", "data-antilia-copied", copied)
            .assert_text("page:add", add);
    }
}

#[test]
fn every_language_has_every_text() {
    texts().check().unwrap();
}
