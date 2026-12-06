//! The copy button's text for screen readers (#224): the widgets' `antilia-clipboard-copied` in the page's language,
//! which a template words its own way as any text; the options' own when they have one; none without texts, when the
//! browser side says `Copied`.

use antilia_widgets::{Clipboard, ClipboardOptions, WidgetComponent, WidgetTextsExt, WidgetsExt};
use bails::{App, Component, Mode, Page, PageContext, Result, Texts, template};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/clipboard.html")]
struct CopyView;

#[derive(Default, Serialize, Deserialize)]
struct Order;

struct CopyPage;

impl Page for CopyPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order)
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(CopyView {
            plain: Clipboard::copying(|_: &Order| "A-1".to_owned()),
            own: WidgetComponent::<Clipboard, _>::new(|_: &Order| ClipboardOptions::new("A-1").copied("Done")),
        })
    }
}

async fn page(texts: Option<Texts>) -> Tester {
    let mut builder = App::builder().mount::<CopyPage>("/").widgets().mode(Mode::Development);
    if let Some(texts) = texts {
        builder = builder.texts(texts);
    }
    let mut tester = Tester::new(builder.build());
    tester.start::<CopyPage>(()).await;
    tester
}

#[tokio::test]
async fn the_button_tells_screen_readers_in_the_pages_language() {
    let texts = Texts::builder()
        .widget_texts(&["es"])
        .default_language("es")
        .build()
        .unwrap();
    let tester = page(Some(texts)).await;
    tester
        .assert_attribute(
            "plain",
            "data-antilia-options",
            r#"{"text":"A-1","on":"click","copied":"Copiado"}"#,
        )
        .assert_attribute(
            "own",
            "data-antilia-options",
            r#"{"text":"A-1","on":"click","copied":"Done"}"#,
        );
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
    tester.assert_attribute(
        "plain",
        "data-antilia-options",
        r#"{"text":"A-1","on":"click","copied":"¡Copiado el pedido!"}"#,
    );
}

#[tokio::test]
async fn without_texts_the_browser_side_words_it() {
    let tester = page(None).await;
    tester.assert_attribute("plain", "data-antilia-options", r#"{"text":"A-1","on":"click"}"#);
}
