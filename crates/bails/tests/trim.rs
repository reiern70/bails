//! Text fields that keep the spaces around their input, and text areas that trim them (#1165).

use bails::form::FeedbackPanel;
use bails::{
    App, Button, Component, Form, Label, Mode, Page, PageContext, PasswordField, Result, TextArea, TextField, lens,
    template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/trim.html")]
struct TrimView;

#[derive(Default, Serialize, Deserialize)]
struct Export {
    name: String,
    separator: String,
    prefix: Option<String>,
    bio: String,
    note: String,
    password: String,
}

struct TrimPage;

impl Page for TrimPage {
    type Params = ();
    type State = Export;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Export> {
        Ok(Export::default())
    }

    fn build(_export: &Export) -> Box<dyn Component<Export>> {
        Box::new(TrimView {
            messages: FeedbackPanel::new(),
            all: Label::new(|export: &Export| {
                format!(
                    "{:?} {:?} {:?} {:?} {:?} {:?}",
                    export.name, export.separator, export.prefix, export.bio, export.note, export.password
                )
            }),
            form: Form::new(trim_view::Form {
                name: TextField::new(lens!(Export => name)),
                separator: TextField::new(lens!(Export => separator)).required().trim(false),
                prefix: TextField::new(lens!(Export => prefix)).trim(false),
                bio: TextArea::new(lens!(Export => bio)).trim(true),
                note: TextArea::new(lens!(Export => note)),
                password: PasswordField::new(lens!(Export => password)).optional(),
                save: Button::new(|_: &mut Export, _| {}),
            }),
        })
    }
}

async fn tester() -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<TrimPage>("/trim")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<TrimPage>(()).await;
    tester
}

#[tokio::test]
async fn a_field_trims_its_input_or_keeps_it_as_it_says() {
    let mut tester = tester().await;

    tester
        .form("form")
        .fill("name", " a ")
        .fill("separator", " ; ")
        .fill("prefix", " ")
        .fill("bio", " b ")
        .fill("note", " c ")
        .fill("password", " ")
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &[])
        .assert_text("all", r#""a" " ; " Some(" ") "b" " c " """#);
}

#[tokio::test]
async fn spaces_alone_are_missing_in_a_required_field_that_does_not_trim() {
    let mut tester = tester().await;

    tester.form("form").fill("separator", "  ").submit_with("save").await;

    tester.assert_feedback("messages", &["separator is required."]);
}
