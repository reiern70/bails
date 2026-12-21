//! The preview of Markdown as a README needs it (#1237): images of other sites when allowed, kept as the user types,
//! the escapes and entities of addresses and titles read, no comments, and the lists without empty lines tight.

use antilia_widgets::{
    CodeEditor, CodeEditorOptions, CodeLanguage, CodeView, MarkdownPreview, WidgetTextsExt, WidgetsExt,
};
use axum::Router;
use axum::http::header::CONTENT_TYPE;
use axum::routing::get;
use bails::headers::{Csp, Directive, SecurityHeaders};
use bails::text::Texts;
use bails::{App, Component, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server};
use serde::{Deserialize, Serialize};

#[template("markdown_preview.html")]
struct ReadmeView;

/// The port of the site whose badge the text shows.
#[derive(Serialize, Deserialize)]
struct Badges {
    port: u16,
}

#[derive(Default, Serialize, Deserialize)]
struct Readme {
    text: String,
    view: CodeView,
}

struct ReadmePage;

impl Page for ReadmePage {
    type Params = Badges;
    type State = Readme;

    async fn init(badges: Badges, _cx: &PageContext<'_>) -> Result<Readme> {
        let badge = format!(
            "http://127.0.0.1:{}/badge\\.svg?a=1&amp;b=2 \"a &quot;good&quot; \\*badge\\*\"",
            badges.port
        );
        Ok(Readme {
            text: format!(
                "<!-- a comment -->\n\n![Build \\[ok\\]]({badge}) words <!-- another --> after\n\n\
                 - tight\n- [x] task\n\n1. loose\n\n2. list\n\nEnd"
            ),
            ..Readme::default()
        })
    }

    fn build(_state: &Readme) -> Box<dyn Component<Readme>> {
        Box::new(ReadmeView {
            notes: CodeEditor::new(lens!(Readme => text), lens!(Readme => view))
                .options(CodeEditorOptions::of(CodeLanguage::Markdown)),
            preview: MarkdownPreview::following("notes").images_from_other_sites(true),
            site_alone: MarkdownPreview::of(|readme: &Readme| readme.text.clone()),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_readme_shows_its_badges_without_its_comments_and_keeps_them_as_the_user_types() {
    let badge = get(|| async {
        (
            [(CONTENT_TYPE, "image/svg+xml")],
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"/>"#,
        )
    });
    let badges = Server::start(Router::new().route("/badge.svg", badge)).await;
    let port = badges
        .url("")
        .rsplit(':')
        .next()
        .and_then(|port| port.trim_end_matches('/').parse::<u16>().ok())
        .expect("the port of the badges");
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ReadmePage>("/readme")
        .widgets()
        .texts(texts)
        .security_headers(SecurityHeaders::default().csp(Csp::strict().allow(Directive::ImgSrc, badges.url(""))))
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url(&format!("/readme?port={port}"))).await;

    tab.wait_for("byPath('preview')?.querySelector('img')?.naturalWidth === 40")
        .await;
    let shown: Vec<String> = tab
        .eval(
            "(({ alt, title, src }, preview, alone) => [alt, title, new URL(src).search, \
             preview.querySelector('p').textContent.replace(/\\s+/g, ' '), \
             [...preview.querySelectorAll('li')].map((item) => item.firstElementChild?.localName ?? '-').join(), \
             String(alone.querySelector('img')), alone.querySelector('p').textContent.replace(/\\s+/g, ' ')])\
             (byPath('preview').querySelector('img'), byPath('preview'), byPath('site_alone'))",
        )
        .await;
    assert_eq!(
        shown,
        [
            "Build [ok]",
            "a \"good\" *badge*",
            "?a=1&b=2",
            " words after",
            "-,input,p,p",
            "null",
            "Build [ok] words after",
        ]
    );
    let asked = badges.exchanges();
    assert!(
        asked.iter().all(|asked| asked.headers.get("referer").is_none()),
        "the other site learns the page: {asked:?}"
    );

    // Typed, the text shows anew around the same picture.
    tab.run("window.badge = byPath('preview').querySelector('img')").await;
    tab.click("#bails-notes .cm-line:last-child").await;
    tab.press_ctrl("End").await;
    tab.type_text("less").await;
    tab.wait_for(
        "byPath('preview').lastElementChild.textContent === 'Endless' && \
         byPath('preview').querySelector('img') === window.badge",
    )
    .await;
    assert_eq!(badges.exchanges().len(), asked.len());
    assert!(browser.take_violations().is_empty());
}
