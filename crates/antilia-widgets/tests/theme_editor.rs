//! The theme editor (#231): its settings, a picker and a text for each property, the contrast warnings, the preview
//! under the theme being edited and the export; the theme's style sheet, a resource of the editor's served for the
//! version the state holds; the values read through the strict grammar, a refused one with its message; and the same
//! edits without the client. Driven with the tester (#8).

use antilia_widgets::theme_editor::{EditedTheme, Property, Rgba, ThemeEditor, VARIABLE_PREFIX, draft_class};
use antilia_widgets::{Shade, Theme, WidgetTextsExt, WidgetsExt};
use bails::{
    App, Component, ComponentExt, ComponentPath, Handle, Label, Mode, Page, PageContext, Result, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const EDITS: Handle = Handle::new();

#[derive(Default, Serialize, Deserialize)]
struct Studio {
    theme: EditedTheme,
    edits: u32,
}

#[template("templates/studio.html")]
struct StudioView;

#[template("templates/studio_sample.html")]
struct SampleView;

struct StudioPage;

impl Page for StudioPage {
    type Params = ();
    type State = Studio;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Studio> {
        Ok(Studio::default())
    }

    fn build(_studio: &Studio) -> Box<dyn Component<Studio>> {
        Box::new(StudioView {
            editor: ThemeEditor::new(lens!(Studio => theme))
                .starts(themes())
                .preview(SampleView {
                    note: Label::new(|studio: &Studio| studio.theme.value(Property::Primary)),
                })
                .on_edit(|studio: &mut Studio, cx| {
                    studio.edits += 1;
                    cx.add(&EDITS);
                }),
            edits: Label::new(|studio: &Studio| studio.edits.to_string()).handle(EDITS),
        })
    }
}

/// A theme of the application's own.
fn teal() -> Theme {
    Theme::custom("teal", "app-teal", Shade::Light).expect("a theme of the test's own")
}

/// Advanced Widgets' themes, the browser's and Teal.
fn themes() -> Vec<Theme> {
    let mut themes = Theme::all();
    themes.push(teal());
    themes
}

fn app() -> App {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<StudioPage>("/studio")
        .mount::<CompactPage>("/compact")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build()
}

async fn studio() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<StudioPage>(()).await;
    tester
}

const PRIMARY: &str = "editor:form:properties:primary:value";
const PRIMARY_FIELD: &str = "properties:primary:value";

fn sheet_url(tester: &Tester) -> String {
    tester
        .element("editor:sheet")
        .expect("the editor shows its style sheet")
        .attribute("href")
        .expect("the link has an href")
        .to_owned()
}

fn link(tester: &Tester, path: &str) -> String {
    tester
        .element(path)
        .expect("the editor shows the link")
        .attribute("href")
        .expect("the link has an href")
        .to_owned()
}

#[tokio::test]
async fn the_editor_shows_its_settings_every_property_and_the_style_sheet_of_the_theme_with_the_nonce() {
    let tester = studio().await;

    let default = EditedTheme::default();
    tester
        .assert_attribute("editor", "class", "antilia-theme-editor")
        .assert_value("editor:form:restart:start", "default")
        .assert_value("editor:form:scheme", "light")
        .assert_value("editor:form:name", "my-theme")
        .assert_value("editor:form:class", "my-theme")
        .assert_value(PRIMARY, &default.value(Property::Primary))
        .assert_attribute("editor:form:properties:primary:picker", "type", "color")
        .assert_attribute(
            "editor:form:properties:primary:picker",
            "aria-label",
            "Pick the color of --antilia-theme-primary",
        )
        .assert_text("editor:form:properties:primary:variable", "--antilia-theme-primary")
        .assert_text(
            "editor:form:properties:primary:description",
            "headers, the bar of a progress bar",
        )
        // The veil and the focus ring are translucent, and the shadow no color: they have no picker.
        .assert_invisible("editor:form:properties:veil:picker")
        .assert_invisible("editor:form:properties:shadow:picker")
        .assert_value("editor:form:properties:shadow:value", &default.shadow().css());

    let sheet = tester.element("editor:sheet").expect("the style sheet");
    assert_eq!(sheet.name(), "link");
    assert_eq!(sheet.attribute("rel"), Some("stylesheet"));
    // The page's nonce, which the tester hides as a browser does.
    assert!(tester.nonce().is_some());
    assert_eq!(sheet.attribute("nonce"), Some(""), "the link has the page's nonce");
    assert!(
        sheet_url(&tester).ends_with(&format!("&r=editor:sheet.theme-{}", default.version())),
        "{}",
        sheet_url(&tester)
    );

    // No inline style: the theme is the style sheet's alone.
    tester.assert_not_contains(" style=").assert_not_contains("<style");
    let head = tester.head();
    assert!(
        head.iter()
            .any(|item| format!("{item:?}").contains("widgets/theme-editor")),
        "the head loads the editor's style sheet: {head:?}"
    );
}

#[tokio::test]
async fn the_style_sheet_is_served_for_the_version_the_state_holds_and_never_for_another() {
    let mut tester = studio().await;
    let url = sheet_url(&tester);

    let sheet = tester.fetch_url(url.clone()).await;
    assert_eq!(sheet.status(), StatusCode::OK, "{url}: {}", sheet.text());
    assert_eq!(sheet.content_type(), Some("text/css; charset=utf-8"));
    assert_eq!(sheet.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(
        sheet.header("cache-control"),
        Some("private, max-age=31536000, immutable")
    );
    assert!(sheet.header("etag").is_some());
    let class = draft_class(&ComponentPath::parse("editor").unwrap());
    let css = sheet.text();
    assert!(css.starts_with(&format!(".{class}{{")), "{css}");
    assert!(css.contains(&format!("{VARIABLE_PREFIX}primary:")), "{css}");
    assert!(css.contains("color-scheme:light"), "{css}");

    // Another version, or none, is no style sheet.
    let stale = url.replace(".theme-", ".theme-0");
    assert_eq!(tester.fetch_url(stale).await.status(), StatusCode::NOT_FOUND);
    let bare = url.replace(&format!(".theme-{}", EditedTheme::default().version()), ".theme-");
    assert_eq!(tester.fetch_url(bare).await.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_color_typed_changes_the_style_sheet_the_warnings_the_export_and_runs_the_handler() {
    let mut tester = studio().await;
    let before = sheet_url(&tester);

    tester.fire_with(PRIMARY, "input", &[(PRIMARY_FIELD, "#1F2A5C")]).await;

    tester
        .assert_updated("editor:sheet")
        .assert_updated("editor:contrast")
        .assert_updated("editor:export")
        .assert_updated("editor:form:properties:primary:picker")
        .assert_updated("edits")
        .assert_text("edits", "1")
        .assert_value("editor:form:properties:primary:picker", "#1f2a5c");
    let after = sheet_url(&tester);
    assert_ne!(before, after, "a new version has a new URL");

    let css = tester.fetch_url(after).await;
    assert!(
        css.text().contains("--antilia-theme-primary: #1f2a5c;"),
        "{}",
        css.text()
    );
    let export = tester
        .element("editor:export:css")
        .expect("the export")
        .text()
        .to_owned();
    assert!(export.contains("--antilia-theme-primary: #1f2a5c;"), "{export}");
    // The old URL names the version of the state before, which still holds the theme as it was: what it answers
    // never changes, as a year of caching asks.
    let old = tester.fetch_url(before).await;
    assert_eq!(old.status(), StatusCode::OK);
    assert!(!old.text().contains("#1f2a5c"), "{}", old.text());
}

#[tokio::test]
async fn a_value_the_grammar_refuses_shows_its_message_and_keeps_the_last_one_taken() {
    let mut tester = studio().await;
    let before = sheet_url(&tester);

    for (sent, message) in [
        (
            "red;}body{display:none",
            "This is not a color: write #rrggbb, rgb(…), hsl(…) or transparent.",
        ),
        ("rgb(300, 0, 0)", "A number is out of its range."),
        ("", "Write a value."),
    ] {
        tester.fire_with(PRIMARY, "input", &[(PRIMARY_FIELD, sent)]).await;
        tester
            .assert_feedback("editor:form:properties:primary:error", &[message])
            .assert_value(PRIMARY, sent)
            .assert_attribute(PRIMARY, "aria-invalid", "true")
            .assert_not_updated("editor:sheet")
            .assert_text("edits", "0");
    }
    assert_eq!(sheet_url(&tester), before);
    let css = tester.fetch_url(before).await;
    assert!(!css.text().contains("display"), "nothing typed reaches the style sheet");

    let shadow = "editor:form:properties:shadow:value";
    tester
        .fire_with(shadow, "input", &[("properties:shadow:value", "1px")])
        .await;
    tester.assert_feedback(
        "editor:form:properties:shadow:error",
        &["This is not a shadow: write lengths and a color, such as 0 1px 3px rgba(0, 0, 0, 0.2), or none."],
    );
    // A shadow taken, whose row has no picker to update.
    tester
        .fire_with(shadow, "input", &[("properties:shadow:value", "none")])
        .await;
    tester
        .assert_updated("editor:sheet")
        .assert_feedback("editor:form:properties:shadow:error", &[]);
    let css = tester.fetch_url(sheet_url(&tester)).await;
    assert!(css.text().contains("--antilia-theme-shadow: none;"), "{}", css.text());
}

#[tokio::test]
async fn the_picker_changes_the_red_green_and_blue_and_keeps_the_opacity() {
    let mut tester = studio().await;
    let soft = "editor:form:properties:primary-soft:value";

    tester
        .fire_with(
            soft,
            "input",
            &[("properties:primary-soft:value", "rgba(1, 2, 3, 0.5)")],
        )
        .await;
    tester
        .fire_with(
            "editor:form:properties:primary-soft:picker",
            "input",
            &[("properties:primary-soft:picker", "#ABCDEF")],
        )
        .await;

    tester
        .assert_updated(soft)
        .assert_value(soft, "rgba(171, 205, 239, 0.5)")
        .assert_text("edits", "2");

    // A picker sends #rrggbb alone.
    tester
        .fire_with(
            "editor:form:properties:primary-soft:picker",
            "input",
            &[("properties:primary-soft:picker", "rgb(1, 2, 3)")],
        )
        .await;
    tester.assert_feedback(
        "editor:form:properties:primary-soft:error",
        &["This is not a color: write #rrggbb, rgb(…), hsl(…) or transparent."],
    );
}

#[tokio::test]
async fn low_contrast_is_warned_of_and_dark_colors_reach_the_preview_and_the_style_sheet() {
    let mut tester = studio().await;
    tester.assert_text("editor:contrast", "Every text has the contrast WCAG asks for.");

    tester
        .fire_with(
            "editor:form:properties:text:value",
            "input",
            &[("properties:text:value", "#eeeeee")],
        )
        .await;
    let warnings = tester
        .element("editor:contrast")
        .expect("the warnings")
        .text()
        .to_owned();
    assert!(
        warnings.contains("--antilia-theme-text on --antilia-theme-surface has a contrast of"),
        "{warnings}"
    );

    tester
        .fire_with("editor:form:scheme", "change", &[("scheme", "dark")])
        .await;
    tester.assert_updated("editor:sample").assert_updated("editor:sheet");
    let css = tester.fetch_url(sheet_url(&tester)).await;
    assert!(css.text().contains("color-scheme:dark"), "{}", css.text());
    let class = draft_class(&ComponentPath::parse("editor").unwrap());
    let sample = tester.element("editor:sample").expect("the preview");
    let classes = sample.attribute("class").unwrap_or_default();
    assert!(classes.split(' ').any(|name| name == class), "{classes}");
    assert!(
        sample.text().contains("A sample:"),
        "the preview renders the application's panel"
    );
}

#[tokio::test]
async fn a_new_start_takes_the_colors_of_the_theme_chosen() {
    let mut tester = studio().await;
    tester.fire_with(PRIMARY, "input", &[(PRIMARY_FIELD, "#000000")]).await;

    tester
        .fire_with("editor:form:restart:start", "change", &[("restart:start", "navy")])
        .await;

    let navy = EditedTheme::starting(&Theme::NAVY);
    tester
        .assert_updated("editor")
        .assert_value("editor:form:restart:start", "navy")
        .assert_value(PRIMARY, &navy.value(Property::Primary));
    assert_ne!(navy.color(Property::Primary), Some(Rgba::BLACK));
}

#[tokio::test]
async fn the_name_and_the_class_are_checked_as_a_custom_theme_takes_them() {
    let mut tester = studio().await;

    tester
        .fire_with("editor:form:class", "input", &[("class", "antilia-theme-navy")])
        .await;
    tester.assert_feedback(
        "editor:form:class_error",
        &["A theme of Advanced Widgets has this already."],
    );
    tester
        .fire_with("editor:form:name", "input", &[("name", "My Theme")])
        .await;
    tester.assert_feedback(
        "editor:form:name_error",
        &["Use only lowercase letters, digits and hyphens."],
    );

    tester
        .fire_with("editor:form:class", "input", &[("class", "teal-theme")])
        .await;
    tester.assert_updated("editor:export");
    let css_file = link(&tester, "editor:export:css_file");
    let download = tester.fetch_url(css_file).await;
    assert_eq!(download.file_name().as_deref(), Some("teal-theme.css"));
    assert_eq!(download.header("x-content-type-options"), Some("nosniff"));
    assert!(
        download.text().contains(":root:has(> body.teal-theme)"),
        "{}",
        download.text()
    );

    let rust_file = link(&tester, "editor:export:rust_file");
    let download = tester.fetch_url(rust_file).await;
    assert_eq!(download.file_name().as_deref(), Some("teal_theme.rs"));
    assert!(
        download
            .text()
            .contains("Theme::custom(\"my-theme\", \"teal-theme\", Shade::Light)"),
        "{}",
        download.text()
    );
}

#[tokio::test]
async fn without_the_client_apply_posts_every_value_and_start_again_the_theme_chosen() {
    let mut tester = Tester::new(app());
    tester.set_javascript(false);
    tester.start::<StudioPage>(()).await;
    let before = sheet_url(&tester);

    tester
        .form("editor:form")
        .fill(PRIMARY_FIELD, "#1f2a5c")
        .submit_with("apply")
        .await;
    tester.assert_value(PRIMARY, "#1f2a5c");
    assert_ne!(sheet_url(&tester), before);

    tester
        .form("editor:form")
        .fill(PRIMARY_FIELD, "nonsense")
        .submit_with("apply")
        .await;
    tester
        .assert_feedback(
            "editor:form:properties:primary:error",
            &["This is not a color: write #rrggbb, rgb(…), hsl(…) or transparent."],
        )
        .assert_value(PRIMARY, "nonsense");

    tester
        .form("editor:form:restart")
        .select("start", "navy")
        .submit_with("again")
        .await;
    let navy = EditedTheme::starting(&Theme::NAVY);
    tester.assert_value(PRIMARY, &navy.value(Property::Primary));
}

const PROBE: &str = "editor:probe";

#[tokio::test]
async fn a_start_whose_values_the_browser_computes_takes_those_it_sends() {
    let mut tester = studio().await;
    tester.assert_invisible(PROBE);

    tester
        .fire_with(
            "editor:form:restart:start",
            "change",
            &[("restart:start", "bootstrap-dark")],
        )
        .await;

    // Until the browser's come, the values of the dark theme, under a hidden element of Bootstrap's dark theme.
    let dark = EditedTheme::starting(&Theme::DARK);
    tester
        .assert_updated("editor")
        .assert_value("editor:form:restart:start", "bootstrap-dark")
        .assert_value(PRIMARY, &dark.value(Property::Primary))
        .assert_value("editor:form:scheme", "dark")
        .assert_attribute(PROBE, "class", "antilia-theme antilia-theme-bootstrap-dark")
        .assert_attribute(PROBE, "data-bs-theme", "dark")
        .assert_attribute(PROBE, "data-antilia-theme-probe", "bootstrap-dark")
        .assert_attribute(PROBE, "hidden", "");
    let probe = tester.element(PROBE).expect("the probe is rendered");
    let names = probe
        .attribute("data-antilia-theme-names")
        .expect("the probe names the values");
    assert!(names.starts_with("color-scheme primary primary-dark "), "{names}");
    assert!(names.ends_with(" shadow focus"), "{names}");
    assert!(probe.attribute("data-bails-on-computed").is_some());

    tester
        .fire_with(
            PROBE,
            "computed",
            &[
                ("start", "bootstrap-dark"),
                ("color-scheme", "dark"),
                ("primary", "#0d6efd"),
                ("veil", "rgba(33, 37, 41, 0.6)"),
                ("shadow", "0 .125rem .25rem rgba(0, 0, 0, .15)"),
                ("accent", "url(x)"),
            ],
        )
        .await;

    tester
        .assert_updated("editor")
        .assert_updated("edits")
        .assert_invisible(PROBE)
        .assert_value(PRIMARY, "#0d6efd")
        .assert_value("editor:form:properties:veil:value", "rgba(33, 37, 41, 0.6)")
        .assert_value(
            "editor:form:properties:shadow:value",
            "0 0.13rem 0.25rem rgba(0, 0, 0, 0.15)",
        )
        // A value the grammar refuses keeps the one it had.
        .assert_value("editor:form:properties:accent:value", &dark.value(Property::Accent));
    let css = tester
        .element("editor:export:css")
        .expect("the export shows the style sheet");
    assert!(
        css.text().contains("--antilia-theme-primary: #0d6efd;"),
        "{}",
        css.text()
    );
}

#[tokio::test]
async fn the_values_of_a_start_the_user_left_are_ignored_and_an_application_s_own_theme_is_a_start() {
    let mut tester = studio().await;
    tester
        .fire_with("editor:form:restart:start", "change", &[("restart:start", "teal")])
        .await;
    tester
        .assert_value("editor:form:restart:start", "teal")
        .assert_attribute(PROBE, "class", "antilia-theme app-teal")
        .assert_attribute(PROBE, "data-antilia-theme-probe", "teal");
    let probe = tester.element(PROBE).expect("the probe is rendered");
    assert_eq!(probe.attribute("data-bs-theme"), None);

    tester
        .fire_with(PROBE, "computed", &[("start", "browser"), ("primary", "#0d9488")])
        .await;
    tester
        .assert_attribute(PROBE, "data-antilia-theme-probe", "teal")
        .assert_value(PRIMARY, &EditedTheme::default().value(Property::Primary));

    tester
        .fire_with(PROBE, "computed", &[("start", "teal"), ("primary", "#0d9488")])
        .await;
    tester.assert_invisible(PROBE).assert_value(PRIMARY, "#0d9488");
}

#[tokio::test]
async fn the_style_sheet_and_the_rust_are_copied_to_the_clipboard() {
    let mut tester = studio().await;
    let copied = |tester: &Tester, path: &str| {
        tester
            .element(path)
            .and_then(|button| button.attribute("data-antilia-copy").map(str::to_owned))
            .expect("the button copies a text")
    };
    let default = EditedTheme::default();
    assert_eq!(copied(&tester, "editor:export:css_copy"), default.css());
    assert_eq!(copied(&tester, "editor:export:rust_copy"), default.rust());
    tester
        .assert_attribute("editor:export:css_copy", "type", "button")
        .assert_text("editor:export:css_copy", "Copy the CSS")
        .assert_text("editor:export:rust_copy", "Copy the Rust");

    tester.fire_with(PRIMARY, "input", &[(PRIMARY_FIELD, "#1F2A5C")]).await;
    tester.assert_updated("editor:export");
    assert!(copied(&tester, "editor:export:css_copy").contains("--antilia-theme-primary: #1f2a5c;"));
}

/// The studio whose editor is compact (#1073).
struct CompactPage;

impl Page for CompactPage {
    type Params = ();
    type State = Studio;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Studio> {
        Ok(Studio::default())
    }

    fn build(_studio: &Studio) -> Box<dyn Component<Studio>> {
        Box::new(StudioView {
            editor: ThemeEditor::new(lens!(Studio => theme))
                .compact()
                .on_edit(|studio: &mut Studio, cx| {
                    studio.edits += 1;
                    cx.add(&EDITS);
                }),
            edits: Label::new(|studio: &Studio| studio.edits.to_string()).handle(EDITS),
        })
    }
}

#[tokio::test]
async fn the_compact_editor_has_one_input_for_each_property_and_edits_the_same_theme() {
    let mut tester = Tester::new(app());
    tester.start::<CompactPage>(()).await;
    tester
        .assert_attribute("editor", "class", "antilia-theme-editor antilia-theme-editor-compact")
        .assert_text("editor:form:properties:primary:variable", "primary")
        .assert_attribute(
            "editor:form:properties:primary:variable",
            "title",
            "--antilia-theme-primary",
        )
        .assert_invisible("editor:form:properties:primary:value")
        .assert_invisible("editor:form:properties:primary:scheme")
        .assert_invisible("editor:form:properties:veil:picker")
        .assert_value("editor:form:properties:color-scheme:scheme", "light")
        .assert_invisible("editor:form:properties:color-scheme:value")
        .assert_value("editor:form:class", "my-theme")
        .assert_contains("Your theme:")
        .assert_not_contains("WCAG")
        .assert_not_contains("Start from");

    tester
        .fire_with(
            "editor:form:properties:primary:picker",
            "input",
            &[("properties:primary:picker", "#1f2a5c")],
        )
        .await;
    tester
        .assert_updated("editor:sheet")
        .assert_updated("editor:export")
        .assert_text("edits", "1");
    tester
        .fire_with(
            "editor:form:properties:shadow:value",
            "input",
            &[("properties:shadow:value", "url(x)")],
        )
        .await;
    tester.assert_contains("This is not a shadow");
    tester
        .fire_with(
            "editor:form:properties:color-scheme:scheme",
            "change",
            &[("properties:color-scheme:scheme", "dark")],
        )
        .await;
    let css = tester
        .element("editor:export:css")
        .expect("the export")
        .text()
        .to_owned();
    assert!(css.contains("--antilia-theme-primary: #1f2a5c;"), "{css}");
    assert!(css.contains("color-scheme: dark"), "{css}");
    tester.assert_not_contains(" style=");
}
