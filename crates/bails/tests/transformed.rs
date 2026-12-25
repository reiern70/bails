//! Transformers (#1590): a component that rewrites the markup its body rendered, whole and in Ajax answers, and the
//! capture of markup it is made of.

use bails::{
    App, Button, Component, ComponentExt, Error, ErrorKind, Form, Handle, Label, Language, Link, Markup, Mode, Page,
    PageContext, RenderContext, Result, TextField, Transformed, TrustedHtml, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const FORM_TEXT: Handle = Handle::new();
const FORM_TEXT_NAME: Handle = Handle::new();

#[template("templates/transformed.html")]
struct TextView;

#[template("templates/xml_page.html")]
struct Slot;

#[template("templates/xml_part.xml")]
struct Part;

#[derive(Serialize, Deserialize)]
struct Text {
    name: String,
    title: String,
    noted: bool,
    fails: bool,
    saved: u32,
}

/// Takes the files of its form, as a file field.
struct Files;

impl<S> Component<S> for Files {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.takes_files();
        cx.render_element(markup, &(), state)
    }
}

/// Writes its element, captured whole, twice, or when that fails nothing of it.
struct Twice;

impl<S> Component<S> for Twice {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let whole = cx.capture(|cx| cx.render_element(markup, &(), state))?;
        let failed = cx.capture(|cx| {
            cx.out().markup("<s>dropped</s>");
            Err(Error::new(ErrorKind::Internal, "failed"))
        });
        assert!(failed.is_err());
        cx.out().trusted(&whole);
        cx.out().trusted(&whole);
        Ok(())
    }
}

/// `body` with a class on its tables.
fn classed(text: &Text, body: TrustedHtml) -> Result<TrustedHtml> {
    if text.fails {
        return Err(Error::new(ErrorKind::Internal, "no colours"));
    }
    Ok(TrustedHtml::trust(
        body.as_str().replace("<table>", "<table class=\"table\">"),
    ))
}

/// Whose text the page shows.
#[derive(Serialize, Deserialize)]
struct Of {
    name: String,
}

struct TextPage;

impl Page for TextPage {
    type Params = Of;
    type State = Text;

    async fn init(Of { name }: Of, _cx: &PageContext<'_>) -> Result<Text> {
        Ok(Text {
            fails: name == "fails",
            name,
            title: "T".into(),
            noted: false,
            saved: 0,
        })
    }

    fn build(_text: &Text) -> Box<dyn Component<Text>> {
        Box::new(TextView {
            form: Form::new(text_view::Form {
                text: Transformed::new(
                    text_view::form::Text {
                        name: Label::new(|text: &Text| format!("{}<table>{}", text.name, text.saved))
                            .handle(FORM_TEXT_NAME)
                            .with_head(|_, head| {
                                head.style("/name.css");
                            }),
                        note: Label::new(|_: &Text| "noted")
                            .visible_when(|text: &Text| text.noted)
                            .with_placeholder(),
                        files: Files,
                        inner: Form::new(text_view::form::text::Inner {
                            title: TextField::new(lens!(Text => title)),
                        }),
                        save: Button::new(|text: &mut Text, _| text.saved += 1),
                    },
                    classed,
                )
                .handle(FORM_TEXT),
            })
            .default_button("text:save"),
            all: Link::new(|text: &mut Text, cx| {
                text.noted = true;
                cx.add(&FORM_TEXT);
            }),
            one: Link::new(|text: &mut Text, cx| {
                text.name = "Eva".into();
                cx.add(&FORM_TEXT_NAME);
            }),
            plain: Transformed::new((), |_: &Text, _| Ok(TrustedHtml::trust("<em>other</em>"))),
            whole: Twice,
        })
    }
}

async fn page(name: &str) -> Tester {
    let mut tester = Tester::new(
        App::builder()
            .mount::<TextPage>("/text/{name}")
            .mode(Mode::Development)
            .build(),
    );
    tester.start::<TextPage>(Of { name: name.to_owned() }).await;
    tester
}

#[tokio::test]
async fn the_body_is_what_the_function_gives_and_all_else_stays() {
    let tester = page("Ana").await;

    tester
        .assert_status(StatusCode::OK)
        .assert_contains("<table class=\"table\"><tr>")
        .assert_contains("Ana&lt;table&gt;0")
        .assert_contains("href=\"/name.css\"")
        .assert_contains("<em>other</em></p>")
        .assert_not_contains("Only")
        .assert_not_contains("dropped")
        .assert_attribute("form:text", "class", "own")
        .assert_attribute("form:text", "id", "bails-form:text")
        .assert_attribute("form:text:name", "id", "bails-form:text:name")
        .assert_attribute("form", "enctype", "multipart/form-data")
        .assert_value("form:text:inner:title", "T")
        .assert_invisible("form:text:note");
    let html = tester.html();
    assert_eq!(html.matches("<u>kept</u></div>").count(), 2, "{html}");
    let at = |part: &str| html.find(part).unwrap_or_else(|| panic!("{part}: {html}"));
    // The form's hidden default button goes before the transformer, whose body holds the one it stands for.
    assert!(at("aria-hidden=\"true\"") < at("<section"), "{html}");
}

#[tokio::test]
async fn the_components_inside_work_with_and_without_javascript() {
    for javascript in [true, false] {
        let mut tester = page("Ana").await;
        tester.set_javascript(javascript);

        tester
            .form("form")
            .fill("text:inner:title", "New")
            .submit_with("text:save")
            .await;

        tester
            .assert_text("form:text:name", "Ana<table>1")
            .assert_value("form:text:inner:title", "New")
            .assert_contains("<table class=\"table\">");
    }
}

#[tokio::test]
async fn an_ajax_answer_transforms_the_body_again_and_updates_a_component_inside_alone() {
    let mut tester = page("Ana").await;

    tester.click("one").await;
    tester
        .assert_updated("form:text:name")
        .assert_not_updated("form:text")
        .assert_text("form:text:name", "Eva<table>0");

    tester.click("all").await;
    tester
        .assert_updated("form:text")
        .assert_text("form:text:note", "noted")
        .assert_contains("<table class=\"table\">");
}

#[tokio::test]
async fn an_error_of_the_function_fails_the_render() {
    page("fails").await.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

#[test]
fn a_document_of_xml_refuses_it() {
    let part = Part {
        text: Transformed::new((), |_: &(), body| Ok(body)),
    };
    let app = App::builder().build();
    let document = app.document(&Language::parse("en").unwrap());

    // Its body is empty in the template, so what it gives back is nothing: no markup of its own.
    assert!(document.render_xml(&part, &()).unwrap().contains("<loc></loc>"));

    let part = Part {
        text: Transformed::new((), |_: &(), _| Ok(TrustedHtml::trust("<b></b>"))),
    };
    let error = document.render_xml(&part, &()).unwrap_err();
    assert!(error.message().contains("writes HTML of its own"), "{error}");
}

#[test]
fn a_document_holds_it() {
    let slot = Slot {
        slot: Transformed::new((), |name: &String, body: TrustedHtml| {
            assert_eq!(body.as_str(), "");
            Ok(TrustedHtml::trust(format!("<b>{}</b>", name.len())))
        }),
    };
    let app = App::builder().build();

    let html = app
        .document(&Language::parse("en").unwrap())
        .render(&slot, &"Ana".to_owned())
        .unwrap();

    assert!(html.contains("<b>3</b></div>"), "{html}");
}
