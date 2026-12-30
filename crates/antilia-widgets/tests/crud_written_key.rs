//! A CRUD panel of records whose key the user writes (#912), driven with the tester: a new record takes the key typed
//! into its key field, which an edited record shows disabled.

use std::sync::{Arc, Mutex};

use antilia_widgets::crud::{Columns, Crud, CrudState, DELETE_ACTION, EDIT_ACTION};
use antilia_widgets::table::{ACTION_EVENT, Column, TableData};
use antilia_widgets::{Notifications, WidgetTextsExt, WidgetsExt, fields};
use bails::data::{
    Constraint, CrudProvider, DataProvider, Identifiable, InRequest, Query, Refusal, Saved, Versioned, Written,
};
use bails::table::TableTextsExt;
use bails::{
    App, Component, Container, DataPage, InState, Loaded, Mode, PageContext, Result, TextField, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Code {
    code: String,
    name: String,
}

impl Identifiable for Code {
    type Id = String;

    fn id(&self) -> Option<String> {
        (!self.code.is_empty()).then(|| self.code.clone())
    }
}

/// The name of a code the records refuse; they refuse every delete.
const REFUSED: &str = "refused";

/// The names the records refuse for a constraint: about the name for the code `EUR`, and else about a field the form
/// does not have.
const BROKEN: [(&str, Constraint); 4] = [
    ("same", Constraint::Unique),
    ("lost", Constraint::Reference),
    ("wrong", Constraint::Check),
    ("none", Constraint::Required),
];

/// Codes keyed by what the user wrote, each with its version: a save without a version inserts at the key written.
#[derive(Clone, Default)]
struct Codes(Arc<Mutex<Vec<Versioned<Code>>>>);

impl Codes {
    fn all(&self) -> Vec<Code> {
        self.0.lock().unwrap().iter().map(|held| held.record.clone()).collect()
    }
}

impl DataProvider for Codes {
    type Row = Code;
    type Filter = String;

    async fn count(&self, _: &String, _: &PageContext<'_>) -> Result<u64> {
        Ok(self.0.lock().unwrap().len() as u64)
    }

    async fn rows(&self, _: &Query<'_, String>, _: &PageContext<'_>) -> Result<Vec<Code>> {
        Ok(self.all())
    }

    async fn row(&self, key: &String, _: &PageContext<'_>) -> Result<Option<Code>> {
        Ok(self.all().into_iter().find(|code| &code.code == key))
    }
}

impl CrudProvider for Codes {
    async fn find(&self, id: &String, _: &PageContext<'_>) -> Result<Option<Versioned<Code>>> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .iter()
            .find(|held| &held.record.code == id)
            .cloned())
    }

    async fn save(&self, record: &Code, version: Option<u64>, _: &PageContext<'_>) -> Result<Saved<String>> {
        if record.name == REFUSED {
            return Ok(Saved::Refused(Refusal::default()));
        }
        for (name, constraint) in BROKEN {
            if record.name == name {
                let fields = vec!["name".to_owned(), "hidden".to_owned()];
                return Ok(Saved::Refused(Refusal {
                    constraint: Some(constraint),
                    fields: if record.code == "EUR" {
                        fields
                    } else {
                        vec!["hidden".to_owned()]
                    },
                    reason: None,
                }));
            }
        }
        let mut held = self.0.lock().unwrap();
        let found = held.iter_mut().find(|held| held.record.code == record.code);
        Ok(match (found, version) {
            (None, None) if !record.code.is_empty() => {
                held.push(Versioned {
                    record: record.clone(),
                    version: 1,
                });
                Saved::Inserted(record.code.clone())
            }
            (Some(found), Some(version)) if found.version == version => {
                *found = Versioned {
                    record: record.clone(),
                    version: version + 1,
                };
                Saved::Updated
            }
            (Some(_), None) => Saved::Taken,
            _ => Saved::Stale,
        })
    }

    async fn delete(&self, _: &String, _: u64, _: &PageContext<'_>) -> Result<Written> {
        Ok(Written::Refused(Refusal::default()))
    }
}

const CODES: InRequest<Codes> = InRequest::new();

#[template("templates/codes.html")]
struct CodesView;

#[derive(Default, Serialize, Deserialize)]
struct Book {
    codes: CrudState<Code>,
}

struct Shown {
    codes: TableData<Code>,
}

type View = Loaded<Book, Shown>;

struct BookPage;

impl DataPage for BookPage {
    type Params = ();
    type State = Book;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Book> {
        Ok(Book::default())
    }

    async fn load(book: &Book, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            codes: book.codes.rows(&CODES, 25, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(CodesView {
            notifications: Notifications::new(),
            codes: Crud::new(CODES, InState(lens!(Book => codes)), |page: &View| &page.data().codes)
                .key_fields(["code"])
                .with_children(codes_view::Codes {
                    columns: Columns::new(codes_view::codes::Columns {
                        code: Column::new(fields!(Code: code)),
                        name: Column::new(fields!(Code: name)),
                    }),
                    form: Container::new(codes_view::codes::Form {
                        code: TextField::new(lens!(Code => code)).required(),
                        name: TextField::new(lens!(Code => name)),
                    }),
                }),
        })
    }
}

async fn book() -> (Tester, Codes) {
    let texts = Texts::builder()
        .add("en", "code = Code\nname = Name")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<BookPage>("/codes")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let codes = Codes::default();
    codes.0.lock().unwrap().push(Versioned {
        record: Code {
            code: "EUR".to_owned(),
            name: "Euro".to_owned(),
        },
        version: 1,
    });
    let mut tester = Tester::new(app).with_extension(codes.clone());
    tester.start::<BookPage>(()).await;
    tester.assert_status(StatusCode::OK);
    (tester, codes)
}

const FORM: &str = "codes:edit:form";

#[tokio::test]
async fn a_new_record_takes_the_key_the_user_writes() {
    let (mut tester, codes) = book().await;
    tester.click("codes:toolbar:new").await;
    tester.assert_no_attribute(&format!("{FORM}:fields:code"), "disabled");
    tester
        .form(FORM)
        .fill("fields:code", "USD")
        .fill("fields:name", "Dollar")
        .submit_with("save")
        .await;
    tester.assert_status(StatusCode::OK);
    assert!(
        codes.all().contains(&Code {
            code: "USD".to_owned(),
            name: "Dollar".to_owned(),
        }),
        "the record is added at its key"
    );
}

#[tokio::test]
async fn an_edited_record_keeps_its_key_and_its_key_field_is_disabled() {
    let (mut tester, codes) = book().await;
    tester
        .fire_with("codes:table", ACTION_EVENT, &[("action", EDIT_ACTION), ("key", "EUR")])
        .await;
    tester.assert_attribute(&format!("{FORM}:fields:code"), "disabled", "");
    tester.form(FORM).fill("fields:name", "Euros").submit_with("save").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(
        codes.all(),
        vec![Code {
            code: "EUR".to_owned(),
            name: "Euros".to_owned(),
        }],
        "the record is saved at the key it was read with"
    );
}

#[tokio::test]
async fn a_key_taken_keeps_the_dialog_open_with_a_message_on_the_key_field() {
    let (mut tester, codes) = book().await;
    tester.click("codes:toolbar:new").await;
    tester
        .form(FORM)
        .fill("fields:code", "EUR")
        .fill("fields:name", "Euro again")
        .submit_with("save")
        .await;
    tester.assert_status(StatusCode::OK);
    tester.assert_attribute(&format!("{FORM}:fields:code"), "aria-invalid", "true");
    tester.assert_contains("Another record already has this key");
    assert_eq!(
        codes.all(),
        vec![Code {
            code: "EUR".to_owned(),
            name: "Euro".to_owned(),
        }],
        "the record with the key is kept"
    );
}

/// The records refuse the values, as a database does (#1531).
#[tokio::test]
async fn a_record_refused_keeps_the_dialog_open_with_a_message() {
    let (mut tester, codes) = book().await;
    tester.click("codes:toolbar:new").await;
    tester
        .form(FORM)
        .fill("fields:code", "USD")
        .fill("fields:name", REFUSED)
        .submit_with("save")
        .await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains("The database refused this record");
    tester.assert_value(&format!("{FORM}:fields:code"), "USD");
    assert_eq!(codes.all().len(), 1, "nothing is added");
    tester
        .form(FORM)
        .fill("fields:name", "Dollar")
        .submit_with("save")
        .await;
    assert_eq!(codes.all().len(), 2, "the dialog saves it once its values are taken");
}

/// A constraint the values break is told at the fields it is about, or above the form (#1762).
#[tokio::test]
async fn a_record_that_breaks_a_constraint_says_so_at_its_fields() {
    let told = [
        "Another record already has a value that has to be unique",
        "The record this one refers to is not there",
        "The database does not accept this value",
        "A value the database needs is missing",
    ];
    for ((name, _), told) in BROKEN.into_iter().zip(told) {
        for (code, at_field) in [("EUR", true), ("USD", false)] {
            let (mut tester, codes) = book().await;
            tester.click("codes:toolbar:new").await;
            tester
                .form(FORM)
                .fill("fields:code", code)
                .fill("fields:name", name)
                .submit_with("save")
                .await;
            tester.assert_status(StatusCode::OK).assert_contains(told);
            tester.assert_no_attribute(&format!("{FORM}:fields:code"), "aria-invalid");
            let field = format!("{FORM}:fields:name");
            if at_field {
                tester.assert_attribute(&field, "aria-invalid", "true");
            } else {
                tester.assert_no_attribute(&field, "aria-invalid");
            }
            assert_eq!(codes.all().len(), 1, "nothing is added");
        }
    }
}

#[tokio::test]
async fn a_delete_refused_keeps_the_dialog_open_with_a_message() {
    let (mut tester, _codes) = book().await;
    tester
        .fire_with(
            "codes:table",
            ACTION_EVENT,
            &[("action", DELETE_ACTION), ("key", "EUR")],
        )
        .await;
    tester.assert_not_contains("The database refused");
    // The dialog, still open, asks again.
    for _ in 0..2 {
        tester.form("codes:delete:confirm").submit_with("yes").await;
        tester.assert_status(StatusCode::OK);
        tester.assert_contains("The database refused to delete this record");
    }
    tester.click("codes:delete:confirm:no").await;
    tester.assert_not_contains("The database refused");
}
