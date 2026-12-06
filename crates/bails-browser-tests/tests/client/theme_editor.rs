//! The theme editor (#231) in a browser: a color typed, or picked, reaches the preview through the style sheet the
//! editor serves, which the browser swaps for the one of the next version; a value the grammar refuses leaves the
//! preview as it was and shows its message; the page reports no violation of its Content Security Policy, which
//! allows no inline style; and the export downloads.

use antilia_widgets::theme_editor::{EditedTheme, Property, ThemeEditor};
use antilia_widgets::{WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::{App, Component, Mode, Page, PageContext, Result, Texts, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path, eventually};
use serde::{Deserialize, Serialize};

#[template("theme_editor_page.html")]
struct StudioView;

#[template("theme_editor_sample.html")]
struct SampleView;

#[derive(Default, Serialize, Deserialize)]
struct Studio {
    theme: EditedTheme,
}

struct StudioPage;

impl Page for StudioPage {
    type Params = ();
    type State = Studio;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Studio> {
        Ok(Studio::default())
    }

    fn build(_studio: &Studio) -> Box<dyn Component<Studio>> {
        Box::new(StudioView {
            editor: ThemeEditor::new(lens!(Studio => theme)).preview(SampleView),
        })
    }
}

async fn serve() -> Server {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<StudioPage>("/")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Server::start(Router::new().bails(app)).await
}

/// The value of the custom property `--antilia-theme-<name>` in the preview, as the browser computes it.
async fn preview(tab: &Tab, name: &str) -> String {
    tab.eval::<String>(&format!(
        "getComputedStyle(byPath('editor:sample')).getPropertyValue('--antilia-theme-{name}').trim()"
    ))
    .await
}

/// Waits until the preview's `--antilia-theme-<name>` is `value`.
async fn preview_is(tab: &Tab, name: &str, value: &str) {
    eventually(
        &format!("--antilia-theme-{name} to be {value}"),
        || async { (preview(tab, name).await == value).then_some(()) },
        String::new,
    )
    .await;
}

/// Puts `text` into the text of the property `name`, as the user types it over what was there.
async fn type_value(tab: &Tab, name: &str, text: &str) {
    let field = by_path(&format!("editor:form:properties:{name}:value"));
    tab.click(&field).await;
    tab.run(&format!("document.querySelector({field:?}).select()")).await;
    tab.type_text(text).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn colors_typed_and_picked_reach_the_preview_through_the_editors_style_sheet() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let folder = browser.allow_downloads().await;
    let tab = browser.open(&server.url("/")).await;

    let start = EditedTheme::default();
    preview_is(&tab, "primary", &start.value(Property::Primary)).await;

    // A color typed: the client sends it once the user stopped typing, and the link takes the next version's URL.
    type_value(&tab, "primary", "#1f2a5c").await;
    preview_is(&tab, "primary", "#1f2a5c").await;
    tab.wait_for(&format!(
        "document.querySelector({:?}).value === '#1f2a5c'",
        by_path("editor:form:properties:primary:picker")
    ))
    .await;
    // The preview's background is the page's color of the theme.
    type_value(&tab, "page", "#102030").await;
    preview_is(&tab, "page", "#102030").await;
    assert_eq!(
        tab.eval::<String>("getComputedStyle(byPath('editor:sample')).backgroundColor")
            .await,
        "rgb(16, 32, 48)"
    );
    assert_eq!(
        tab.eval::<usize>("document.querySelectorAll('link[rel=\"stylesheet\"][href*=\"editor:sheet\"]').length")
            .await,
        1,
        "one style sheet of the theme, swapped in place"
    );

    // A color picked, which keeps the opacity of the value.
    type_value(&tab, "primary-soft", "rgba(1, 2, 3, 0.5)").await;
    preview_is(&tab, "primary-soft", "rgba(1, 2, 3, 0.5)").await;
    tab.run(&format!(
        "const picker = document.querySelector({:?}); picker.value = '#abcdef'; \
         picker.dispatchEvent(new Event('input', {{ bubbles: true }}))",
        by_path("editor:form:properties:primary-soft:picker")
    ))
    .await;
    preview_is(&tab, "primary-soft", "rgba(171, 205, 239, 0.5)").await;

    // A value the grammar refuses: its message, and the preview as it was.
    type_value(&tab, "primary", "red;}body{display:none").await;
    tab.wait_for(&format!(
        "document.querySelector({:?}).textContent.includes('This is not a color')",
        by_path("editor:form:properties:primary:error")
    ))
    .await;
    assert_eq!(preview(&tab, "primary").await, "#1f2a5c");
    assert_eq!(
        tab.eval::<String>(&format!(
            "document.querySelector({:?}).value",
            by_path("editor:form:properties:primary:value")
        ))
        .await,
        "red;}body{display:none",
        "the field keeps what the user typed"
    );

    // The style sheet downloads, with the colors taken.
    tab.click(&by_path("editor:export:css_file")).await;
    let file = folder.join("my-theme.css");
    let css = eventually(
        "the style sheet downloaded",
        || async { std::fs::read_to_string(&file).ok().filter(|css| !css.is_empty()) },
        || {
            format!(
                "{} holds {:?}",
                folder.display(),
                std::fs::read_dir(&folder).map(|dir| dir.count())
            )
        },
    )
    .await;
    assert!(css.contains("--antilia-theme-primary: #1f2a5c;"), "{css}");
    assert!(!css.contains("display"), "{css}");

    browser.close().await;
}
