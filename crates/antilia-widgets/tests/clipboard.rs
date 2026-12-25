//! The copy button, rendered on the server (#229): its element as the template wrote it, with the text to copy, the
//! event that copies it, the words screen readers read once it is copied (#224) in the page's language, and the template
//! of its check mark and its status; the module and the style sheets in the head, and no widget's script; and the
//! markup of each state the server writes is that of the contract of `@antilia/rendered` (#400).

mod markup_contract;

use std::collections::BTreeSet;

use antilia_widgets::{Clipboard, ClipboardOptions, CopyOn, WidgetTextsExt, WidgetsExt};
use bails::{App, Component, ComponentExt, Handle, Label, Link, Mode, Page, PageContext, Result, Texts, template};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const PLAIN: Handle = Handle::new();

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
            plain: Clipboard::copying(|order: &Order| order.number.clone()).handle(PLAIN),
            own: Clipboard::new(|_: &Order| ClipboardOptions::new("A-1").copied("Done")),
            code: Label::new(|order: &Order| order.number.clone()),
            cell: Clipboard::new(|order: &Order| ClipboardOptions::new(order.number.clone()).on(CopyOn::DoubleClick))
                .with_children(copy_view::Cell {
                    label: Label::new(|_: &Order| "The order"),
                }),
            next: Link::new(|order: &mut Order, cx| {
                order.number = "B-2".to_owned();
                cx.add(&PLAIN);
            }),
            share: Link::new(|order: &mut Order, cx| Clipboard::copy(cx, order.number.clone())),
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

#[template("templates/clipboard_contract.html")]
struct ContractView;

/// A page whose copy buttons have the values of the contract's fixtures.
struct ContractPage;

impl Page for ContractPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            number: r#"A-1 "<&>'"#.to_owned(),
        })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(ContractView {
            copy: Clipboard::copying(|order: &Order| order.number.clone()),
            cell: Clipboard::new(|_: &Order| ClipboardOptions::new("A-1").on(CopyOn::DoubleClick)).with_children(
                contract_view::Cell {
                    label: Label::new(|_: &Order| "The order"),
                },
            ),
        })
    }
}

fn app(texts: Option<Texts>) -> App {
    let mut builder = App::builder()
        .mount::<CopyPage>("/")
        .mount::<VoidPage>("/void")
        .mount::<LongPage>("/long")
        .mount::<ContractPage>("/contract")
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
                r#"id="bails-plain" bails:path="plain" bails:handle="{}">Copy{}</button>"#,
            ),
            PLAIN.name(),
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
        "/widgets/server/clipboard-",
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
async fn an_answer_copies_a_text_the_server_makes() {
    let mut tester = page(None).await;

    tester.click("share").await;

    tester.assert_status(StatusCode::OK);
    let calls = tester.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].name, "antilia.clipboard.copy");
    assert_eq!(calls[0].args, [serde_json::json!({ "text": r#"A-1 "<&>'"# })]);
}

#[template("templates/clipboard_long.html")]
struct LongView;

/// A page that copies the longest text, and one a character longer, each character of two UTF-16 code units.
struct LongPage;

impl Page for LongPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_: &()) -> Box<dyn Component<()>> {
        const LONGEST: usize = Clipboard::MAX_TEXT / 2;
        Box::new(LongView {
            longest: Link::new(|_: &mut (), cx| Clipboard::copy(cx, "😀".repeat(LONGEST))),
            longer: Link::new(|_: &mut (), cx| Clipboard::copy(cx, "😀".repeat(LONGEST + 1))),
        })
    }
}

#[tokio::test]
async fn an_answer_copies_no_text_longer_than_the_browser_takes() {
    let mut tester = Tester::new(app(None));
    tester.start::<LongPage>(()).await;

    tester.click("longest").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(tester.calls().len(), 1);

    tester.click("longer").await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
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

/// The states the server writes, each with a fixture of the contract and the element of the page that is it; the
/// other, `copied`, is the module's, which the browser test checks.
const WRITTEN: [(&str, &str, &str); 3] = [
    ("idle", "idle.html", "button[data-antilia-copy]"),
    ("idle", "idle-dblclick.html", "span[data-antilia-copy]"),
    ("no-script", "no-script.html", "button[data-antilia-copy]"),
];

async fn contract_page() -> String {
    let mut tester = Tester::new(app(Some(widget_texts("en"))));
    tester.start::<ContractPage>(()).await;
    tester.html().to_owned()
}

#[tokio::test]
async fn the_markup_of_each_state_the_server_writes_keeps_the_contract_of_advanced_widgets() {
    let contract = markup_contract::contract("clipboard");
    let html = contract_page().await;

    for (state, fixture, element) in WRITTEN {
        assert_eq!(
            markup_contract::check(&contract, state, fixture, &html, element),
            Vec::<String>::new(),
            "{state}: {fixture} in {html}"
        );
    }
    let written: BTreeSet<(&str, &str)> = WRITTEN.iter().map(|(state, fixture, _)| (*state, *fixture)).collect();
    for (state, expected) in &contract.states {
        for fixture in &expected.fixtures {
            assert!(
                state == "copied" || written.contains(&(state.as_str(), fixture.as_str())),
                "the contract's {state}: {fixture} is checked"
            );
        }
    }
}

#[tokio::test]
async fn markup_that_breaks_the_contract_fails_its_check() {
    let contract = markup_contract::contract("clipboard");
    let html = contract_page().await;
    let button = "button[data-antilia-copy]";
    let check = |state: &str, fixture: &str, page: &str, element: &str| {
        markup_contract::check(&contract, state, fixture, page, element)
    };

    assert_eq!(
        check(
            "idle",
            "idle.html",
            &html.replacen(
                r#" data-antilia-copied="Copied""#,
                " data-antilia-options=\"{}\" style=\"color: red\"",
                1
            ),
            button
        ),
        [
            "a style attribute on <button>",
            "root has no data-antilia-copied",
            "root has data-antilia-options, which the contract does not name",
            r#"<button> has the attributes {"data-antilia-copy": "A-1 \"<&>'", "data-antilia-host-class": "antilia-clipboard-host", "data-antilia-options": "{}", "style": "color: red", "type": "button"}, not {"data-antilia-copied": "Copied", "data-antilia-copy": "A-1 \"<&>'", "data-antilia-host-class": "antilia-clipboard-host", "type": "button"}"#,
        ]
    );
    assert_eq!(
        check(
            "idle",
            "idle.html",
            &html.replacen(
                "data-antilia-copied=\"Copied\"",
                "data-antilia-copy-on=\"click\" data-antilia-copied=\"Copied\"",
                1
            ),
            button
        )[0],
        r#"root has data-antilia-copy-on="click", which the contract does not take"#
    );
    assert_eq!(
        check(
            "idle",
            "idle.html",
            &html.replacen(r#" aria-hidden="true""#, "", 1),
            button
        ),
        [
            r#"<button> 2:<template> content 1:<span> has the attributes {"class": "antilia-clipboard-copied"}, not {"aria-hidden": "true", "class": "antilia-clipboard-copied"}"#
        ]
    );
    assert_eq!(
        check(
            "idle",
            "idle.html",
            &html.replacen(">Copy<template>", ">Copy it<template>", 1),
            button
        ),
        [r#"<button> 1: Text("Copy it") is not Text("Copy")"#]
    );
    assert_eq!(
        check("idle", "idle-dblclick.html", &html, button),
        ["<span> of the fixture is a <button>"]
    );
    assert_eq!(
        check("copied", "idle.html", &html, button),
        ["idle.html is no fixture of copied"]
    );
    assert_eq!(
        check("clicked", "idle.html", &html, button),
        ["clipboard has no state clicked"]
    );
    assert_eq!(check("idle", "idle.html", &html, "p"), ["the page has no p"]);
    assert_eq!(
        check("copied", "copied.html", &html, button),
        [
            r#"<button> has the attributes {"data-antilia-copied": "Copied", "data-antilia-copy": "A-1 \"<&>'", "data-antilia-host-class": "antilia-clipboard-host", "type": "button"}, not {"class": "antilia-clipboard-host", "data-antilia-copied": "Copied", "data-antilia-copy": "A-1", "data-antilia-host-class": "antilia-clipboard-host", "type": "button"}"#,
            "<button> holds 2 nodes, not 3",
            "the page has no <span> of copied.html, by its id",
        ]
    );
}
