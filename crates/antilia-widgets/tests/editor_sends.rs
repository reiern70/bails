//! What makes the code editor and the rich text editor send, as their elements tell the module (#1220).

use std::time::Duration;

use antilia_widgets::{
    CodeEditor, CodeEditorOptions, CodeView, EditorSends, EditorWait, RichTextEditor, RichTextEditorOptions,
    RichTextState, WidgetTextsExt,
};
use bails::text::Texts;
use bails::{App, Component, Mode, Page, PageContext, Result, lens, template};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/editor_sends.html")]
struct SendsView;

#[derive(Default, Serialize, Deserialize)]
struct Sending {
    text: String,
    view: CodeView,
    html: String,
    rich: RichTextState,
}

struct SendsPage;

impl Page for SendsPage {
    type Params = ();
    type State = Sending;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Sending> {
        Ok(Sending::default())
    }

    fn build(_state: &Sending) -> Box<dyn Component<Sending>> {
        let code = || CodeEditor::new(lens!(Sending => text), lens!(Sending => view));
        let sends = EditorSends {
            text: EditorWait::For(Duration::from_secs(2)),
            selection: EditorWait::For(Duration::MAX),
            scroll: EditorWait::Never,
            blur: false,
            leave: false,
        };
        let options = || CodeEditorOptions {
            sends,
            ..CodeEditorOptions::default()
        };
        Box::new(SendsView {
            patient: code().options(options()),
            heard: code().options(options()).on_blur(|_: &mut Sending, _| {}),
            usual: code(),
            rich: RichTextEditor::new(lens!(Sending => html), lens!(Sending => rich)).options(RichTextEditorOptions {
                sends: EditorSends {
                    blur: false,
                    ..EditorSends::on_blur()
                },
                ..RichTextEditorOptions::default()
            }),
        })
    }
}

#[tokio::test]
async fn an_editor_tells_what_makes_it_send() {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let mut page = Tester::new(
        App::builder()
            .mount::<SendsPage>("/")
            .texts(texts)
            .mode(Mode::Development)
            .build(),
    );
    page.get("/").await;
    let options = |path: &str, attribute: &str| -> serde_json::Value {
        let json = page
            .element(path)
            .and_then(|element| element.attribute(attribute).map(str::to_owned))
            .expect("the options");
        serde_json::from_str::<serde_json::Value>(&json).expect("JSON")["sends"].clone()
    };
    let code = "data-antilia-code-editor";
    let patient = serde_json::json!({ "text": 2000, "selection": 3_600_000, "scroll": null, "leave": false });
    assert_eq!(options("patient", code), patient);
    assert_eq!(options("usual", code), serde_json::Value::Null);
    assert_eq!(
        options("rich", "data-antilia-rich-text-editor"),
        serde_json::json!({ "text": null, "selection": null, "scroll": null, "leave": true })
    );
    let hears = |path: &str, event: &str| {
        page.element(path)
            .expect("the editor")
            .attribute(&format!("data-bails-on-{event}"))
            .is_some()
    };
    assert!(!hears("patient", "code-blur"));
    assert!(
        hears("heard", "code-blur"),
        "a handler of the blur hears it all the same"
    );
    assert!(hears("usual", "code-blur"));
    assert!(!hears("rich", "rich-text-blur"));
}
