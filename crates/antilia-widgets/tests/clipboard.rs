//! The copy button, rendered on the server (#229): its element as the template wrote it, with the text to copy, the
//! event that copies it, the words screen readers read once it is copied (#224) in the page's language, and the template
//! of its check mark and its status; the module and the style sheets in the head, and no widget's script.

use antilia_widgets::{Clipboard, ClipboardOptions, CopyOn, WidgetTextsExt, WidgetsExt};
use bails::{App, Component, ComponentExt, Label, Link, Mode, Page, PageContext, Result, Texts, template};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

#[template("templates/clipboard.html")]
struct CopyView;

#[derive(Serialize, Deserialize)]
struct Order {
    number: String,
}

struct CopyPage;

impl Page for CopyPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            number: r#"A-1 "<&>'"#.to_owned(),
        })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(CopyView {
            plain: Clipboard::copying(|order: &Order| order.number.clone()).with_markup_id(),
            own: Clipboard::new(|_: &Order| ClipboardOptions::new("A-1").copied("Done")),
            code: Label::new(|order: &Order| order.number.clone()),
            cell: Clipboard::new(|order: &Order| ClipboardOptions::new(order.number.clone()).on(CopyOn::DoubleClick))
                .with_children(copy_view::Cell {
                    label: Label::new(|_: &Order| "The order"),
                }),
            next: Link::new(|order: &mut Order, cx| {
                order.number = "B-2".to_owned();
                cx.add("plain");
            }),
        })
    }
}

#[template("templates/clipboard_void.html")]
struct VoidView;

/// A page whose copy button is an `<input>`, which cannot hold its check mark.
struct VoidPage;

impl Page for VoidPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order { number: "A-1".into() })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(VoidView {
            copy: Clipboard::copying(|order: &Order| order.number.clone()),
        })
    }
}

fn app(texts: Option<Texts>) -> App {
    let mut builder = App::builder()
        .mount::<CopyPage>("/")
        .mount::<VoidPage>("/void")
        .widgets()
        .mode(Mode::Development);
    if let Some(texts) = texts {
        builder = builder.texts(texts);
    }
    builder.build()
}

fn widget_texts(language: &str) -> Texts {
    Texts::builder()
        .widget_texts(&[language])
        .default_language(language)
        .build()
        .unwrap()
}

async fn page(texts: Option<Texts>) -> Tester {
    let mut tester = Tester::new(app(texts));
    tester.start::<CopyPage>(()).await;
    tester
}

/// The template of the check mark and the status, with Advanced Widgets' classes.
const PARTS: &str = concat!(
    r#"<template><span class="antilia-clipboard-copied" aria-hidden="true"><svg viewBox="0 0 24 24">"#,
    r#"<path d="M4 12l5 5L20 6" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" "#,
    r#"stroke-linejoin="round"></path></svg></span><span class="antilia-clipboard-status" role="status"></span>"#,
    r#"</template>"#,
);

#[tokio::test]
async fn the_element_is_the_template_s_with_the_text_its_words_and_its_check_mark() {
    let tester = page(Some(widget_texts("en"))).await;

    tester
        .assert_contains(&format!(
            concat!(
                r#"<button type="button" bails:id="plain" data-antilia-copy="A-1 &quot;&lt;&amp;&gt;&#39;" "#,
                r#"data-antilia-copied="Copied" data-antilia-host-class="antilia-clipboard-host" "#,
                r#"id="bails-plain" bails:path="plain">Copy{}</button>"#,
            ),
            PARTS
        ))
        .assert_contains(&format!(
            concat!(
                r#"<button type="button" bails:id="own" data-antilia-copy="A-1" data-antilia-copied="Done" "#,
                r#"data-antilia-host-class="antilia-clipboard-host" bails:path="own">Copy{}</button>"#,
            ),
            PARTS
        ));
    // A double click copies the cell, which holds a component of its own.
    tester.assert_contains(&format!(
        concat!(
            r#"<span bails:id="cell" data-antilia-copy="A-1 &quot;&lt;&amp;&gt;&#39;" data-antilia-copy-on="dblclick" "#,
            r#"data-antilia-copied="Copied" data-antilia-host-class="antilia-clipboard-host" bails:path="cell">"#,
            r#"<b bails:id="label" bails:path="cell:label">The order</b>{}</span>"#,
        ),
        PARTS
    ));
    for gone in ["data-antilia=", "data-antilia-options", "data-bails-widget"] {
        assert!(!tester.html().contains(gone), "no {gone} in {}", tester.html());
    }
}

#[tokio::test]
async fn the_page_loads_the_module_and_the_style_sheets_but_no_widget_script() {
    let tester = page(Some(widget_texts("en"))).await;
    let html = tester.html();

    for asset in [
        "/widgets/modules/clipboard-",
        "/widgets/themes-",
        "/widgets/look-",
        "/widgets/clipboard-",
        "/widgets/styles/clipboard-",
    ] {
        assert!(html.contains(asset), "{asset} in {html}");
    }
    assert!(
        !html
            .split('"')
            .any(|part| part.starts_with("/widgets/clipboard-") && part.ends_with(".js")),
        "no widget script: {html}"
    );
}

#[tokio::test]
async fn the_button_tells_screen_readers_in_the_pages_language() {
    for (language, copied) in [("en", "Copied"), ("es", "Copiado"), ("fr", "Copié"), ("de", "Kopiert")] {
        let tester = page(Some(widget_texts(language))).await;
        tester
            .assert_attribute("plain", "data-antilia-copied", copied)
            .assert_attribute("own", "data-antilia-copied", "Done");
    }
}

#[tokio::test]
async fn a_template_words_it_its_own_way() {
    let texts = Texts::builder()
        .widget_texts(&["es"])
        .add_template(
            "clipboard",
            "es",
            "plain-antilia-clipboard-copied = ¡Copiado el pedido!",
        )
        .default_language("es")
        .build()
        .unwrap();
    let tester = page(Some(texts)).await;
    tester
        .assert_attribute("plain", "data-antilia-copied", "¡Copiado el pedido!")
        .assert_attribute("own", "data-antilia-copied", "Done");
}

#[tokio::test]
async fn without_texts_the_server_words_it_in_english() {
    let tester = page(None).await;
    tester.assert_attribute("plain", "data-antilia-copied", "Copied");
}

#[tokio::test]
async fn an_update_writes_the_text_to_copy_anew() {
    let mut tester = page(Some(widget_texts("en"))).await;

    tester.click("next").await;

    tester
        .assert_updated("plain")
        .assert_attribute("plain", "data-antilia-copy", "B-2");
}

#[tokio::test]
async fn an_element_that_cannot_hold_the_check_mark_fails_the_page() {
    let mut tester = Tester::new(app(None));

    tester.start::<VoidPage>(()).await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        tester.html().contains("element holds its check mark"),
        "{}",
        tester.html()
    );
}
