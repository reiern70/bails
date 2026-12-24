//! Text fields of a `bool` and of a `char` (#1585): what they show, what they take, and their messages.

use bails::form::FeedbackPanel;
use bails::{App, Button, Component, Form, Mode, Page, PageContext, Result, TextField, lens, template};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/bool_char_fields.html")]
struct ExportView;

#[derive(Serialize, Deserialize)]
struct Export {
    active: bool,
    known: Option<bool>,
    grade: char,
    separator: char,
}

struct ExportPage;

impl Page for ExportPage {
    type Params = ();
    type State = Export;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Export> {
        Ok(Export {
            active: true,
            known: None,
            grade: 'ñ',
            separator: '"',
        })
    }

    fn build(_export: &Export) -> Box<dyn Component<Export>> {
        Box::new(ExportView {
            form: Form::new(export_view::Form {
                feedback: FeedbackPanel::new(),
                active: TextField::new(lens!(Export => active)),
                known: TextField::new(lens!(Export => known)),
                grade: TextField::new(lens!(Export => grade)),
                separator: TextField::new(lens!(Export => separator)).trim(false),
                save: Button::new(|_: &mut Export, _| ()),
            }),
        })
    }
}

#[tokio::test]
async fn text_fields_show_and_take_a_bool_and_a_char() {
    let app = App::builder().mount::<ExportPage>("/").mode(Mode::Development).build();
    let mut tester = Tester::new(app);
    tester.start::<ExportPage>(()).await;
    tester
        .assert_value("form:active", "true")
        .assert_value("form:known", "")
        .assert_value("form:grade", "ñ")
        .assert_value("form:separator", "\"");

    tester
        .form("form")
        .fill("active", " false ")
        .fill("known", "true")
        .fill("grade", "€")
        .fill("separator", ";")
        .submit_with("save")
        .await;
    tester
        .assert_feedback("form:feedback", &[])
        .assert_value("form:active", "false")
        .assert_value("form:known", "true")
        .assert_value("form:grade", "€")
        .assert_value("form:separator", ";");

    tester
        .form("form")
        .fill("active", "yes")
        .fill("grade", "ab")
        .fill("separator", "; ")
        .submit_with("save")
        .await;
    tester
        .assert_feedback(
            "form:feedback",
            &[
                "active must be true or false.",
                "grade must be a single character.",
                "separator must be a single character.",
            ],
        )
        .assert_value("form:active", "yes")
        .assert_value("form:grade", "ab");
}
