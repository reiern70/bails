//! The colors and the types of images of the application's own in the rich text editor (#1225): a color chosen, kept
//! among the recent ones and read again, and an image only the server tells dropped into the text.

use std::io;

use antilia_widgets::rich_text::{
    RichTextBackground, RichTextColor, RichTextFiles, RichTextFilesExt, RichTextImageFormat, RichTextImageStore,
    RichTextImageType, RichTextOwnColor, RichTextUploadOptions,
};
use antilia_widgets::{RichTextEditor, RichTextEditorOptions, RichTextState, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::text::Texts;
use bails::{App, Component, Mode, Page, PageContext, Result, UploadedFile, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_path};
use serde::{Deserialize, Serialize};

struct Acme;

impl RichTextImageFormat for Acme {
    fn mime(&self) -> &'static str {
        "image/x-acme"
    }

    fn extension(&self) -> &'static str {
        "acme"
    }

    fn name(&self) -> &'static str {
        "Acme"
    }

    fn matches(&self, head: &[u8]) -> bool {
        head.starts_with(b"ACME")
    }
}

struct Images;

impl RichTextImageStore for Images {
    fn store(&self, _image: &UploadedFile, kind: RichTextImageType) -> io::Result<String> {
        Ok(format!("/files/a.{}", kind.extension()))
    }
}

fn files() -> RichTextFiles {
    RichTextFiles::new("/files").images(Images)
}

#[template("editor_palette.html")]
struct PaletteView;

#[derive(Default, Serialize, Deserialize)]
struct Written {
    text: String,
    state: RichTextState,
}

struct PalettePage;

impl Page for PalettePage {
    type Params = ();
    type State = Written;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Written> {
        Ok(Written {
            text: "<p>one</p><p><mark class=\"brand-sand\">two</mark></p>".to_owned(),
            ..Written::default()
        })
    }

    fn build(_state: &Written) -> Box<dyn Component<Written>> {
        Box::new(PaletteView {
            text: RichTextEditor::new(lens!(Written => text), lens!(Written => state))
                .options(RichTextEditorOptions {
                    colors: vec![
                        RichTextColor::Red,
                        RichTextColor::Own(RichTextOwnColor::new("brand-navy", "navy")),
                    ],
                    backgrounds: vec![RichTextBackground::Own(RichTextOwnColor::new("brand-sand", "sand"))],
                    uploads: RichTextUploadOptions {
                        image_types: vec![RichTextImageType::Png, RichTextImageType::own(&Acme)],
                        ..RichTextUploadOptions::default()
                    },
                    ..RichTextEditorOptions::default()
                })
                .files(files()),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_color_and_an_image_of_the_application_s_own_go_into_the_text() {
    let texts = Texts::builder()
        .add("en", "navy = Navy\nsand = Sand")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<PalettePage>("/palette")
        .widgets()
        .rich_text_files(files())
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/palette")).await;
    let editor = by_path("text");
    let area = format!("document.querySelector({:?})", format!("{editor} textarea"));
    let tool = format!("{editor} > .antilia-rich-text-toolbar button[data-tool=\"textColor\"]");
    let first = format!("{editor} .ProseMirror > p");
    tab.wait_for("document.querySelector('.ProseMirror mark.brand-sand')?.textContent === 'two'")
        .await;

    tab.double_click(&first).await;
    tab.click(&tool).await;
    tab.click(&format!(
        "{editor} [data-color=\"brand-navy\"].antilia-rich-text-palette-color"
    ))
    .await;
    tab.wait_for(&format!(
        "{area}.value === '<p><span class=\"brand-navy\">one</span></p><p><mark class=\"brand-sand\">two</mark></p>'"
    ))
    .await;
    assert_eq!(
        tab.eval::<String>(&format!("document.querySelector({tool:?}).dataset.color"))
            .await,
        "brand-navy"
    );
    tab.click(&tool).await;
    tab.wait_for(&format!(
        "document.querySelector({:?}) !== null",
        format!("{editor} .antilia-rich-text-palette-recent [data-color=\"brand-navy\"]")
    ))
    .await;
    tab.press("Escape").await;

    tab.run(&format!(
        "const files = new DataTransfer();
         files.items.add(new File(['ACME'], 'plan.acme'));
         files.items.add(new File(['none'], 'none.acme'));
         document.querySelector({:?}).dispatchEvent(
             new ClipboardEvent('paste', {{ clipboardData: files, bubbles: true, cancelable: true }}));",
        format!("{editor} .ProseMirror")
    ))
    .await;
    tab.wait_for(&format!(
        "{area}.value.split('<img').length === 2 && {area}.value.includes('src=\"/files/a.acme\"')"
    ))
    .await;
    tab.wait_for("document.body.textContent.includes('PNG, Acme')").await;
    assert!(browser.take_violations().is_empty());
    browser.close().await;
}
