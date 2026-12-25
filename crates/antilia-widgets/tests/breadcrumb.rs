//! The breadcrumb (#117): links to pages, the last crumb the page shown, labels of the texts or of their own escaped,
//! crumbs that run the breadcrumb's handler with or without the client, a long trail collapsed behind a button, the
//! separators and the look around it.

use antilia_widgets::font_awesome::HOUSE;
use antilia_widgets::{Breadcrumb, BreadcrumbSeparator, Crumb, Look, LookExt, WidgetTextsExt, WidgetsExt};
use bails::{App, Component, ComponentExt, Handle, Label, Mode, Page, PageContext, Result, Texts, template};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const FOLDERS: Handle = Handle::new();
const OPENED: Handle = Handle::new();

#[template("templates/breadcrumb.html")]
struct BreadcrumbsView;

#[derive(Default, Serialize, Deserialize)]
struct Files {
    folders: Vec<String>,
    opened: Vec<usize>,
}

struct BreadcrumbsPage;

fn pages(_: &Files) -> Vec<Crumb> {
    vec![
        Crumb::link("home", "/").icon(HOUSE),
        Crumb::link("shop", "/shop?path=laptops"),
        Crumb::link("laptops", "/shop?path=laptops/light"),
    ]
}

fn folders(files: &Files) -> Vec<Crumb> {
    let mut crumbs = vec![Crumb::event("home")];
    crumbs.extend(
        files
            .folders
            .iter()
            .map(|folder| Crumb::event("home").labelled(folder.clone())),
    );
    crumbs
}

/// Crumbs with tooltips, some not enabled; the first may be opened once.
fn guarded(files: &Files) -> Vec<Crumb> {
    vec![
        Crumb::event("home").tooltip("shop").enabled(files.opened.is_empty()),
        Crumb::event("shop").tooltip_text("<No> \"access\"").enabled(false),
        Crumb::link("laptops", "/secret").enabled(false),
        Crumb::text("home").tooltip("laptops"),
        Crumb::link("shop", "/shop").tooltip("laptops").enabled(false),
    ]
}

impl Page for BreadcrumbsPage {
    type Params = ();
    type State = Files;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Files> {
        Ok(Files {
            folders: ["docs", "2026", "<taxes & bills>", "december", "receipts"]
                .map(str::to_owned)
                .to_vec(),
            opened: Vec::new(),
        })
    }

    fn build(_files: &Files) -> Box<dyn Component<Files>> {
        Box::new(BreadcrumbsView {
            pages: Breadcrumb::new(pages),
            folders: Breadcrumb::new(folders)
                .separator(BreadcrumbSeparator::Slash)
                .max_items(4)
                .on_crumb(|files: &mut Files, place, cx| {
                    files.opened.push(place);
                    files.folders.truncate(place);
                    cx.add(&FOLDERS);
                    cx.add(&OPENED);
                })
                .handle(FOLDERS),
            opened: Label::new(|files: &Files| format!("{:?}", files.opened)).handle(OPENED),
            short: Breadcrumb::new(|_: &Files| vec![Crumb::text("home"), Crumb::text("shop")])
                .separator(BreadcrumbSeparator::Arrow)
                .max_items(4),
            bootstrap: Breadcrumb::new(pages).look(|_: &Files| Look::BOOTSTRAP),
            guarded: Breadcrumb::new(guarded).on_crumb(|files: &mut Files, place, cx| {
                files.opened.push(place);
                cx.add(&OPENED);
            }),
            disabled: Breadcrumb::new(pages).enabled_when(|_: &Files| false),
        })
    }
}

fn app() -> App {
    let texts = Texts::builder()
        .add("en", "home = Home\nshop = Shop\nlaptops = Laptops\n")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<BreadcrumbsPage>("/breadcrumbs")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build()
}

async fn page() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<BreadcrumbsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn written(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the breadcrumb is there").html().to_owned()
}

#[tokio::test]
async fn a_trail_of_pages_links_them_and_ends_in_the_page_shown() {
    let tester = page().await;
    let html = written(&tester, "pages");

    assert!(
        html.contains(r#"class="antilia-breadcrumb antilia-breadcrumb-chevron" aria-label="Breadcrumb""#),
        "{html}"
    );
    assert!(
        html.contains(r#"<ol class="antilia-breadcrumb-list"><li class="antilia-breadcrumb-item">"#),
        "{html}"
    );
    assert!(
        html.contains(r#"<a class="antilia-breadcrumb-link" href="/"><span class="antilia-breadcrumb-icon" aria-hidden="true"><svg"#),
        "{html}"
    );
    assert!(
        html.contains(r#"href="/shop?path=laptops"><span class="antilia-breadcrumb-label">Shop</span></a>"#),
        "{html}"
    );
    assert!(
        html.contains(
            r#"<li class="antilia-breadcrumb-item antilia-breadcrumb-current"><span class="antilia-breadcrumb-page" aria-current="page"><span class="antilia-breadcrumb-label">Laptops</span></span></li></ol>"#
        ),
        "{html}"
    );
    assert!(!html.contains("laptops/light"), "the page shown links nowhere: {html}");
}

#[tokio::test]
async fn a_long_trail_hides_its_middle_crumbs_behind_a_button() {
    let tester = page().await;
    let html = written(&tester, "folders");

    assert!(
        html.contains(r#"aria-label="Folders""#) && !html.contains("Breadcrumb"),
        "{html}"
    );
    assert!(html.contains("antilia-breadcrumb-slash"), "{html}");
    assert!(
        html.contains(
            r#"<li class="antilia-breadcrumb-item antilia-breadcrumb-more"><button type="button" class="antilia-breadcrumb-more-button" aria-label="Show the whole path (2 more)" title="Show the whole path (2 more)">…</button></li>"#
        ),
        "{html}"
    );
    assert_eq!(html.matches("data-antilia-collapsed").count(), 2, "{html}");
    assert!(html.contains("&lt;taxes &amp; bills&gt;"), "{html}");
    assert!(tester.html().contains("/widgets/modules/breadcrumb-"));

    let short = written(&tester, "short");
    assert!(
        !short.contains("antilia-breadcrumb-more") && !short.contains("hidden"),
        "{short}"
    );
    assert!(short.contains(r#"<span class="antilia-breadcrumb-text"><span class="antilia-breadcrumb-label">Home"#));
}

#[tokio::test]
async fn an_event_crumb_runs_the_handler_with_its_place() {
    let mut tester = page().await;
    tester.click("folders:2").await;
    tester.assert_updated("folders");
    tester.assert_text("opened", "[2]");
    let html = written(&tester, "folders");
    assert!(!html.contains("antilia-breadcrumb-more"), "{html}");
    assert!(
        html.contains(r#"aria-current="page"><span class="antilia-breadcrumb-label">2026"#),
        "{html}"
    );

    tester.set_javascript(false);
    tester.click("folders:0").await;
    tester.assert_text("opened", "[2, 0]");
}

#[tokio::test]
async fn only_the_event_crumbs_before_the_page_shown_are_links() {
    let tester = page().await;
    assert!(tester.element("folders:4").is_some());
    assert!(tester.element("folders:5").is_none(), "the page shown");
    assert!(tester.element("pages:0").is_none(), "a link to a page");
}

#[tokio::test]
async fn a_breadcrumb_takes_the_look_around_it() {
    let tester = page().await;
    let html = written(&tester, "bootstrap");

    assert!(
        html.contains(r#"<ol class="antilia-breadcrumb-list breadcrumb">"#),
        "{html}"
    );
    assert!(html.contains("antilia-breadcrumb-current active"), "{html}");
}

#[tokio::test]
async fn a_name_the_template_gives_as_a_text_stays() {
    let tester = page().await;
    let html = written(&tester, "short");
    assert!(
        html.contains(r#"aria-label="Shop""#) && !html.contains(r#"aria-label="Breadcrumb""#),
        "#1062: {html}"
    );
}

#[tokio::test]
async fn a_crumb_has_a_tooltip_and_one_not_enabled_is_dimmed_and_leads_nowhere() {
    let tester = page().await;
    let html = written(&tester, "guarded");
    let label = |text: &str| format!(r#"<span class="antilia-breadcrumb-label">{text}</span>"#);

    assert!(
        html.contains(r#"<a class="antilia-breadcrumb-link" title="Shop" bails:path="guarded:0" href="#),
        "{html}"
    );
    let shop = html.split("<li").nth(2).expect("the second crumb");
    assert!(
        shop.contains(r#"<a class="antilia-breadcrumb-link" title="&lt;No"#)
            && shop.contains(&format!(r#" role="link" aria-disabled="true">{}</a>"#, label("Shop")))
            && !shop.contains("href"),
        "{shop}"
    );
    assert!(
        html.contains(&format!(
            r#"<a class="antilia-breadcrumb-link" role="link" aria-disabled="true">{}</a>"#,
            label("Laptops")
        )) && !html.contains("/secret"),
        "{html}"
    );
    assert!(
        html.contains(&format!(
            r#"<span class="antilia-breadcrumb-text" title="Laptops">{}</span>"#,
            label("Home")
        )),
        "{html}"
    );
    assert!(
        html.contains(&format!(
            r#"<span class="antilia-breadcrumb-page" title="Laptops" aria-current="page">{}</span>"#,
            label("Shop")
        )),
        "{html}"
    );
}

#[tokio::test]
async fn the_event_of_a_crumb_not_enabled_is_refused() {
    let mut tester = page().await;
    tester.click("guarded:0").await;
    tester.assert_text("opened", "[0]").assert_not_updated("guarded");

    // The page still shows the crumb enabled, as the handler did not update the breadcrumb.
    tester.click("guarded:0").await;
    tester.assert_status(StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_links_of_a_disabled_breadcrumb_are_dimmed() {
    let tester = page().await;
    let html = written(&tester, "disabled");
    assert_eq!(html.matches(r#"aria-disabled="true""#).count(), 2, "{html}");
    assert!(!html.contains("href"), "{html}");
}
