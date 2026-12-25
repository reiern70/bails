//! The theme editor (#231) in a browser: a color typed, or picked, reaches the preview through the style sheet the
//! editor serves, which the browser swaps for the one of the next version; a value the grammar refuses leaves the
//! preview as it was and shows its message; the page reports no violation of its Content Security Policy, which
//! allows no inline style; and the export downloads. An edit that starts from a theme of the application's own takes
//! the values the browser computes for it (#479).

use antilia_widgets::theme_editor::{EditedTheme, Property, ThemeEditor};
use antilia_widgets::{Shade, Theme, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::asset::Asset;
use bails::{
    App, Children, Component, Head, Markup, Mode, Page, PageContext, RenderContext, Result, Texts, lens, template,
};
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

/// The style sheet of Lagoon, a theme of the application's own: a color mixed, one by its name, one seen through, one
/// of a variable the page lacks, and dark.
static LAGOON_CSS: Asset = Asset::new(
    "lagoon.css",
    "text/css; charset=utf-8",
    b".app-lagoon{--antilia-theme-primary: #0D9488;\
    --antilia-theme-primary-dark: color-mix(in srgb, #0d9488 80%, #000000);\
    --antilia-theme-accent: rebeccapurple;\
    --antilia-theme-veil: rgb(0 0 0 / 40%);\
    --antilia-theme-text: var(--nowhere);\
    --antilia-theme-color-scheme: dark}",
);

fn lagoon() -> Theme {
    Theme::custom("lagoon", "app-lagoon", Shade::Light).expect("a theme of the test's own")
}

/// The element that asks for Lagoon's style sheet.
struct Styles;

impl Component<Studio> for Styles {
    fn render(&self, markup: &Markup, studio: &Studio, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &() as &dyn Children<Studio>, studio)
    }

    fn head(&self, _studio: &Studio, head: &mut Head<'_>) -> Result<()> {
        head.style(LAGOON_CSS.url());
        Ok(())
    }
}

fn studio() -> Box<dyn Component<Studio>> {
    let mut themes = Theme::all();
    themes.push(lagoon());
    Box::new(StudioView {
        styles: Styles,
        editor: ThemeEditor::new(lens!(Studio => theme))
            .starts(themes)
            .preview(SampleView),
    })
}

struct StudioPage;

impl Page for StudioPage {
    type Params = ();
    type State = Studio;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Studio> {
        Ok(Studio::default())
    }

    fn build(_studio: &Studio) -> Box<dyn Component<Studio>> {
        studio()
    }
}

/// The editor started from Lagoon.
struct LagoonPage;

impl Page for LagoonPage {
    type Params = ();
    type State = Studio;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Studio> {
        Ok(Studio {
            theme: EditedTheme::starting(&lagoon()),
        })
    }

    fn build(_studio: &Studio) -> Box<dyn Component<Studio>> {
        studio()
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
        .mount::<LagoonPage>("/lagoon")
        .asset(&LAGOON_CSS)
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

/// The value of the property `name`'s text in the editor.
async fn field(tab: &Tab, name: &str) -> String {
    tab.eval::<String>(&format!(
        "document.querySelector({:?}).value",
        by_path(&format!("editor:form:properties:{name}:value"))
    ))
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_edit_of_an_applications_own_theme_starts_from_the_values_the_browser_computes() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/lagoon")).await;

    // The module reads the hidden element under Lagoon, and the editor renders again with its values.
    tab.wait_for(&format!("!document.querySelector({:?})", by_path("editor:probe")))
        .await;
    preview_is(&tab, "primary", "#0d9488").await;
    assert_eq!(field(&tab, "primary").await, "#0d9488");
    assert_eq!(field(&tab, "primary-dark").await, "#0a766d", "the color mixed, painted");
    assert_eq!(field(&tab, "accent").await, "#663399");
    assert_eq!(field(&tab, "veil").await, "rgba(0, 0, 0, 0.4)");
    let default = EditedTheme::default();
    assert_eq!(
        field(&tab, "text").await,
        default.value(Property::Text),
        "what the page lacks stays"
    );
    assert_eq!(field(&tab, "muted").await, default.value(Property::Muted));
    assert_eq!(
        tab.eval::<String>(&format!(
            "document.querySelector({:?}).value",
            format!("{} select", by_path("editor:form:scheme"))
        ))
        .await,
        "dark"
    );

    // Another start the server reads needs no browser: the probe stays away.
    tab.run(&format!(
        "const start = document.querySelector({:?}); start.value = 'navy'; \
         start.dispatchEvent(new Event('change', {{ bubbles: true }}))",
        format!("{} select", by_path("editor:form:restart:start"))
    ))
    .await;
    let navy = EditedTheme::starting(&Theme::NAVY);
    preview_is(&tab, "primary", &navy.value(Property::Primary)).await;
    assert!(!tab.has(&by_path("editor:probe")).await);
    assert!(browser.take_violations().is_empty());

    browser.close().await;
}
