//! A submit of a form processes the forms inside it too (#163), driven with the tester, with the JavaScript client and
//! without it: a person's form holds an address's form, which holds a town's form and an independent search form,
//! with a form of its own; beside them, a note's form, hidden at first, and a disabled form.

use bails::form::{FeedbackPanel, Length, ValidationError};
use bails::{
    App, Button, Component, ComponentExt, Constant, EventContext, Form, Handle, Label, Link, Mode, Page, PageContext,
    Result, TextField, lens, template,
};
use bails_test::{FormTester, Tester};
use serde::{Deserialize, Serialize};

const FEEDBACK: Handle = Handle::new();

#[template("templates/person_address.html")]
struct PersonView;

#[derive(Serialize, Deserialize)]
struct Person {
    name: String,
    street: String,
    town: String,
    query: String,
    deep: String,
    note: String,
    frozen: String,
    note_shown: bool,
    /// The handlers that ran, each with the path its context acted for.
    log: Vec<String>,
}

impl Default for Person {
    fn default() -> Self {
        Self {
            name: String::new(),
            street: String::new(),
            town: String::new(),
            query: String::new(),
            deep: String::new(),
            note: String::new(),
            frozen: "kept".into(),
            note_shown: false,
            log: Vec::new(),
        }
    }
}

/// Notes that the handler `what` ran, and the path its context acted for.
fn ran(person: &mut Person, cx: &EventContext<'_>, what: &str) {
    person.log.push(format!("{what}@{}", cx.path()));
}

/// Says that the form the context acts for refused its input, and updates it with the page's feedback panel.
fn refused(cx: &mut EventContext<'_>) {
    let path = cx.path().to_string();
    cx.info(format!("refused@{path}"));
    cx.add(&path);
    cx.add(&FEEDBACK);
}

struct PersonPage;

impl Page for PersonPage {
    type Params = ();
    type State = Person;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Person> {
        Ok(Person::default())
    }

    fn build(_state: &Person) -> Box<dyn Component<Person>> {
        view(false)
    }
}

/// The same page, whose person's, address's and search forms take the submits of the forms inside them (#1609).
struct SavingPage;

impl Page for SavingPage {
    type Params = ();
    type State = Person;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Person> {
        Ok(Person::default())
    }

    fn build(_state: &Person) -> Box<dyn Component<Person>> {
        view(true)
    }
}

/// `form`, which takes the submits of the forms inside it when `takes`.
fn taking<C>(form: Form<Person, C>, takes: bool) -> Form<Person, C> {
    if takes { form.takes_inner_submits() } else { form }
}

fn view(takes: bool) -> Box<dyn Component<Person>> {
    use person_view::person::{self, address};

    let town = Form::new(address::Town {
        name: TextField::new(lens!(Person => town))
            .required()
            .validator(Length::max(20)),
        check: Button::new(|person: &mut Person, cx| ran(person, cx, "check")),
    })
    // A check of the form across the forms around it, about its own field.
    .validator(|person: &Person| {
        if !person.town.is_empty() && person.town == person.street {
            Err(ValidationError::text("The town is not the street.").at("name"))
        } else {
            Ok(())
        }
    })
    .on_submit(|person: &mut Person, cx| ran(person, cx, "town"))
    .on_error(|_: &mut Person, cx| refused(cx));
    let search = taking(
        Form::new(address::Search {
            query: TextField::new(lens!(Person => query)).required(),
            // Not independent itself, but in an independent form.
            deep: Form::new(address::search::Deep {
                text: TextField::new(lens!(Person => deep)).required(),
            })
            .on_submit(|person: &mut Person, cx| ran(person, cx, "deep")),
            find: Button::new(|person: &mut Person, cx| ran(person, cx, "find")),
        })
        .independent()
        .on_submit(|person: &mut Person, cx| ran(person, cx, "search"))
        .on_error(|_: &mut Person, cx| refused(cx)),
        takes,
    );
    let address = taking(
        Form::new(person::Address {
            street: TextField::new(lens!(Person => street)).required(),
            street_feedback: FeedbackPanel::of("street"),
            town,
            search,
            add: Button::new(|person: &mut Person, cx| ran(person, cx, "add")),
            forget: Button::new(|person: &mut Person, cx| ran(person, cx, "forget")).skip_validation(),
        })
        .on_submit(|person: &mut Person, cx| ran(person, cx, "address"))
        .on_error(|_: &mut Person, cx| refused(cx)),
        takes,
    );

    Box::new(PersonView {
        log: Label::new(|person: &Person| person.log.join(" ")),
        summary: Label::new(|person: &Person| format!("{}|{}|{}", person.name, person.street, person.town)),
        show: Link::new(|person: &mut Person, _| person.note_shown = true),
        feedback: FeedbackPanel::new().handle(FEEDBACK),
        person: taking(
            Form::new(person_view::Person {
                name: TextField::new(lens!(Person => name)).required(),
                address,
                note: Form::new(person::Note {
                    text: TextField::new(lens!(Person => note)).required(),
                })
                .on_submit(|person: &mut Person, cx| ran(person, cx, "note"))
                .visible_when(|person: &Person| person.note_shown),
                frozen: Form::new(person::Frozen {
                    text: TextField::new(lens!(Person => frozen)).required(),
                })
                .on_submit(|person: &mut Person, cx| ran(person, cx, "frozen"))
                .enabled_when(Constant(false)),
                save: Button::new(|person: &mut Person, cx| ran(person, cx, "save")),
            })
            .on_submit(|person: &mut Person, cx| ran(person, cx, "person"))
            .on_error(|_: &mut Person, cx| {
                cx.info(format!("refused@{}", cx.path()));
                cx.add(&FEEDBACK);
            }),
            takes,
        ),
    })
}

async fn tester(javascript: bool) -> Tester {
    let app = App::builder()
        .mount::<PersonPage>("/person")
        .mount::<SavingPage>("/saving")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<PersonPage>(()).await;
    tester.set_javascript(javascript);
    tester
}

async fn saving(javascript: bool) -> Tester {
    let mut tester = tester(javascript).await;
    tester.start::<SavingPage>(()).await;
    tester
}

#[tokio::test]
async fn a_submit_processes_the_forms_inside_the_form_at_any_depth_as_one() {
    for javascript in [true, false] {
        let mut tester = tester(javascript).await;
        tester
            .form("person")
            .fill("name", "Ana")
            .fill("address:street", "1 Sea Road")
            .fill("address:town:name", "Lima")
            .submit_with("save")
            .await;

        // Every field was written, and the handlers ran: the button's, then the forms' inside, the innermost first,
        // each acting for its form, then the submitted form's.
        tester
            .assert_feedback("feedback", &[])
            .assert_text("summary", "Ana|1 Sea Road|Lima")
            .assert_text(
                "log",
                "save@person:save town@person:address:town address@person:address person@person",
            )
            .assert_value("person:address:street", "1 Sea Road")
            .assert_value("person:address:town:name", "Lima");
    }
}

#[tokio::test]
async fn an_error_in_a_form_inside_refuses_the_whole_submit_and_shows_beside_its_field() {
    for javascript in [true, false] {
        let mut tester = tester(javascript).await;
        tester
            .form("person")
            .fill("name", "Ana")
            .fill("address:street", "")
            .fill("address:town:name", "Lima")
            .submit_with("save")
            .await;

        // Nothing was written and no submit handler ran; the error handlers ran, of the forms that hold the error,
        // the innermost first, each acting for its form: not the town's, which holds none.
        tester
            .assert_text("summary", "||")
            .assert_text("log", "")
            .assert_feedback(
                "feedback",
                &["street is required.", "refused@person:address", "refused@person"],
            )
            .assert_feedback("person:address:street-feedback", &["street is required."])
            .assert_attribute("person:address:street", "aria-invalid", "true")
            .assert_no_attribute("person:address:town:name", "aria-invalid");
        if javascript {
            // The address's error handler updated it: its fields keep their names from the outermost form, and the
            // input they were sent.
            tester
                .assert_updated("person:address")
                .assert_attribute("person:address:street", "name", "address:street")
                .assert_attribute("person:address:town:name", "name", "address:town:name")
                .assert_value("person:address:town:name", "Lima");
        } else {
            tester
                .assert_value("person:name", "Ana")
                .assert_value("person:address:town:name", "Lima");
        }
    }
}

#[tokio::test]
async fn the_checks_of_a_form_inside_run_once_its_own_fields_passed() {
    for javascript in [true, false] {
        let mut tester = tester(javascript).await;
        tester
            .form("person")
            .fill("name", "")
            .fill("address:street", "Lima")
            .fill("address:town:name", "Lima")
            .submit_with("save")
            .await;

        // The person's field failed, but the town's check ran, as the town's and the address's fields passed; its
        // error is about the field it names, from the town's form.
        tester
            .assert_text("summary", "||")
            .assert_feedback(
                "feedback",
                &[
                    "name is required.",
                    "The town is not the street.",
                    "refused@person:address:town",
                    "refused@person:address",
                    "refused@person",
                ],
            )
            .assert_attribute("person:address:town:name", "aria-invalid", "true")
            .assert_no_attribute("person:address:street", "aria-invalid");
    }
}

#[tokio::test]
async fn an_independent_form_is_left_out_with_the_forms_inside_it_and_submitted_by_its_own_buttons() {
    for javascript in [true, false] {
        let mut tester = tester(javascript).await;

        // The person's submit leaves the search form out, with the form inside it, though their fields are required
        // and filled.
        tester
            .form("person")
            .fill("name", "Ana")
            .fill("address:street", "1 Sea Road")
            .fill("address:town:name", "Lima")
            .fill("address:search:query", "ana")
            .fill("address:search:deep:text", "")
            .submit_with("save")
            .await;
        tester
            .assert_feedback("feedback", &[])
            .assert_text(
                "log",
                "save@person:save town@person:address:town address@person:address person@person",
            )
            .assert_value("person:address:search:query", "");

        // Its own button submits it, with the form inside it, which is not independent, and not the forms around it.
        tester
            .form("person:address:search")
            .fill("query", "ana")
            .fill("deep:text", "")
            .submit_with("find")
            .await;
        tester.assert_feedback("feedback", &["text is required.", "refused@person:address:search"]);
        tester
            .form("person:address:search")
            .fill("query", "ana")
            .fill("deep:text", "deep")
            .submit_with("find")
            .await;
        tester.assert_feedback("feedback", &[]).assert_text(
            "log",
            "save@person:save town@person:address:town address@person:address person@person \
             find@person:address:search:find deep@person:address:search:deep search@person:address:search",
        );
    }
}

#[tokio::test]
async fn a_form_inside_submitted_by_its_own_button_processes_itself_and_the_forms_inside_it() {
    for javascript in [true, false] {
        let mut tester = tester(javascript).await;

        // The address takes its field and its town's, though the person's required field is empty.
        tester
            .form("person:address")
            .fill("street", "1 Sea Road")
            .fill("town:name", "")
            .submit_with("add")
            .await;
        tester.assert_feedback(
            "feedback",
            &[
                "name is required.",
                "refused@person:address:town",
                "refused@person:address",
            ],
        );
        tester
            .form("person:address")
            .fill("street", "1 Sea Road")
            .fill("town:name", "Lima")
            .submit_with("add")
            .await;
        tester
            .assert_feedback("feedback", &[])
            .assert_text("summary", "|1 Sea Road|Lima")
            .assert_text(
                "log",
                "add@person:address:add town@person:address:town address@person:address",
            );
    }
}

#[tokio::test]
async fn a_button_that_skips_validation_in_a_form_inside_processes_nothing() {
    for javascript in [true, false] {
        let mut tester = tester(javascript).await;
        tester
            .form("person:address")
            .fill("street", "1 Sea Road")
            .fill("town:name", "Lima")
            .submit_with("forget")
            .await;

        // Its handler ran alone: no field was read, checked or written, and no form's handler ran.
        tester
            .assert_feedback("feedback", &[])
            .assert_text("summary", "||")
            .assert_text("log", "forget@person:address:forget");
    }
}

/// The person's form, with the person's, the address's and the town's fields filled.
fn filled(tester: &mut Tester) -> FormTester<'_> {
    tester
        .form("person")
        .fill("name", "Ana")
        .fill("address:street", "1 Sea Road")
        .fill("address:town:name", "Lima")
}

#[tokio::test]
async fn a_hidden_or_disabled_form_inside_is_left_out() {
    for javascript in [true, false] {
        let mut tester = tester(javascript).await;

        // The note's form is hidden and the frozen one disabled: their required fields do not refuse the submit, and
        // their handlers do not run.
        filled(&mut tester).submit_with("save").await;
        tester.assert_feedback("feedback", &[]).assert_text(
            "log",
            "save@person:save town@person:address:town address@person:address person@person",
        );

        // Shown, the note's form is processed with the person's.
        tester.click("show").await;
        filled(&mut tester).fill("note:text", "").submit_with("save").await;
        tester.assert_feedback("feedback", &["text is required.", "refused@person"]);
        filled(&mut tester).fill("note:text", "Hello").submit_with("save").await;
        tester.assert_feedback("feedback", &[]).assert_text(
            "log",
            "save@person:save town@person:address:town address@person:address person@person \
             save@person:save town@person:address:town address@person:address note@person:note person@person",
        );
    }
}

#[tokio::test]
async fn a_form_that_takes_the_submits_of_those_inside_is_processed_for_them() {
    for javascript in [true, false] {
        let mut tester = saving(javascript).await;

        // The town's button submits the person, the outermost that takes it: its empty name refuses it all.
        tester
            .form("person:address:town")
            .fill("name", "Lima")
            .submit_with("check")
            .await;
        tester
            .assert_text("summary", "||")
            .assert_text("log", "")
            .assert_feedback(
                "feedback",
                &[
                    "name is required.",
                    "street is required.",
                    "refused@person:address",
                    "refused@person",
                ],
            );

        filled(&mut tester).submit_with("save").await;
        tester
            .form("person:address:town")
            .fill("name", "Quito")
            .submit_with("check")
            .await;
        tester
            .assert_feedback("feedback", &[])
            .assert_text("summary", "Ana|1 Sea Road|Quito")
            .assert_text(
                "log",
                "save@person:save town@person:address:town address@person:address person@person \
                 check@person:address:town:check town@person:address:town address@person:address person@person",
            );
    }
}

#[tokio::test]
async fn an_independent_form_keeps_the_submits_of_those_inside_from_the_forms_around_it() {
    for javascript in [true, false] {
        let mut tester = saving(javascript).await;
        tester
            .form("person:address:search")
            .fill("query", "ana")
            .fill("deep:text", "deep")
            .submit_with("find")
            .await;
        tester.assert_feedback("feedback", &[]).assert_text(
            "log",
            "find@person:address:search:find deep@person:address:search:deep search@person:address:search",
        );
    }

    // Enter in the form inside it, which has no button, submits the independent one: with the client only.
    let mut tester = saving(true).await;
    tester
        .form("person:address:search:deep")
        .fill("text", "deep")
        .submit()
        .await;
    tester
        .assert_text("log", "")
        .assert_feedback("feedback", &["query is required.", "refused@person:address:search"]);
}

#[tokio::test]
async fn a_button_that_skips_validation_runs_alone_in_a_form_whose_submits_another_takes() {
    for javascript in [true, false] {
        let mut tester = saving(javascript).await;
        tester
            .form("person:address")
            .fill("street", "1 Sea Road")
            .submit_with("forget")
            .await;
        tester
            .assert_feedback("feedback", &[])
            .assert_text("summary", "||")
            .assert_text("log", "forget@person:address:forget");
    }
}
