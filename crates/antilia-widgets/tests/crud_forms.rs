//! Forms inside the CRUD panel's record form (#384), driven with the tester: one that checks its input as the user
//! types, with a file field, which the check leaves out, as any such form does (#186), and which never writes the
//! record; and an independent one, which a save of the record leaves out, as any form does (#163), and which its own
//! button submits into the record. The record form itself checks its input as the user types too, when the panel asks
//! for it (#392).

use antilia_widgets::crud::{Columns, Crud, CrudState, EDIT_ACTION};
use antilia_widgets::table::{ACTION_EVENT, Column, TableData};
use antilia_widgets::{Notifications, WidgetTextsExt, WidgetsExt, fields};
use bails::data::{Identifiable, InRequest, MemoryCrud};
use bails::form::{Depending, FeedbackPanel, Length, ValidationError};
use bails::table::TableTextsExt;
use bails::{
    App, Button, Component, Container, DataPage, FileField, Form, InState, Label, Loaded, Mode, PageContext, Result,
    TextField, Texts, UploadedFile, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

/// A PNG's first bytes, which make it one.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Member {
    id: u64,
    name: String,
    photo: Option<UploadedFile>,
    note: String,
}

impl Identifiable for Member {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

/// The club's records: Ana, without a photo, as number 1.
fn store() -> MemoryCrud<Member> {
    MemoryCrud::builder(|member: &mut Member, id| member.id = id)
        .filter(|member: &Member, text: &String| member.name.contains(text.as_str()))
        .records([Member {
            id: 1,
            name: "Ana".to_owned(),
            ..Member::default()
        }])
        .build()
}

const MEMBERS: InRequest<MemoryCrud<Member>> = InRequest::new();

#[template("templates/members.html")]
struct MembersView;

#[derive(Default, Serialize, Deserialize)]
struct Club {
    members: CrudState<Member>,
}

struct Shown {
    members: TableData<Member>,
}

type View = Loaded<Club, Shown>;

struct ClubPage;

impl DataPage for ClubPage {
    type Params = ();
    type State = Club;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Club> {
        Ok(Club::default())
    }

    async fn load(club: &Club, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            members: club.members.rows(&MEMBERS, 25, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(MembersView {
            notifications: Notifications::new(),
            members: Crud::new(MEMBERS, InState(lens!(Club => members)), |page: &View| {
                &page.data().members
            })
            .with_children(members_view::Members {
                columns: Columns::new(members_view::members::Columns {
                    name: Column::new(fields!(Member: name)),
                }),
                form: Container::new(members_view::members::Form {
                    record: Label::new(|member: &Member| format!("{} ({})", member.name, member.note)),
                    check: Form::new(members_view::members::form::Check {
                        feedback: FeedbackPanel::new(),
                        name: TextField::new(lens!(Member => name))
                            .required()
                            .validator(Length::min(2)),
                        photo: FileField::new(lens!(Member => photo)).required(),
                    })
                    .validating(|member: &mut Member, cx| {
                        // Dropped with the input: the check writes nothing into the record.
                        member.note = "checked".to_owned();
                        cx.add(cx.path().clone());
                    }),
                    extra: Form::new(members_view::members::form::Extra {
                        note: TextField::new(lens!(Member => note)),
                        keep: Button::new(|_: &mut Member, _| {}),
                    })
                    .independent(),
                }),
            }),
        })
    }
}

#[template("templates/checked_members.html")]
struct CheckedView;

/// The club, whose panel checks the whole record as the user types (#392).
struct CheckedPage;

impl DataPage for CheckedPage {
    type Params = ();
    type State = Club;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Club> {
        Ok(Club::default())
    }

    async fn load(club: &Club, cx: &PageContext<'_>) -> Result<Shown> {
        ClubPage::load(club, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(CheckedView {
            notifications: Notifications::new(),
            members: Crud::new(MEMBERS, InState(lens!(Club => members)), |page: &View| {
                &page.data().members
            })
            .validator(
                Depending::new(|member: &Member| {
                    if member.name == "Bob" {
                        Err(ValidationError::new("taken").at("name"))
                    } else {
                        Ok(())
                    }
                })
                .on("name"),
            )
            .validating(|page: &mut View, cx| {
                // Dropped with the input, as what the fields write.
                page.members = CrudState::default();
                cx.add(cx.path().clone());
            })
            .with_children(checked_view::Members {
                columns: Columns::new(checked_view::members::Columns {
                    name: Column::new(fields!(Member: name)),
                }),
                form: Container::new(checked_view::members::Form {
                    record: Label::new(|member: &Member| member.name.clone()),
                    name: TextField::new(lens!(Member => name))
                        .required()
                        .validator(Length::min(2)),
                    photo: FileField::new(lens!(Member => photo)).required(),
                    extra: Form::new(checked_view::members::form::Extra {
                        note: TextField::new(lens!(Member => note)).required(),
                    })
                    .independent(),
                }),
            }),
        })
    }
}

async fn club() -> (Tester, MemoryCrud<Member>) {
    let (tester, store) = open::<ClubPage>().await;
    tester.assert_value("members:edit:form:fields:check:name", "Ana");
    (tester, store)
}

/// The page `P`, its panel editing Ana.
async fn open<P: DataPage<Params = ()>>() -> (Tester, MemoryCrud<Member>) {
    let texts = Texts::builder()
        .add("en", "name = Name\ntaken = That name is taken.")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<P>("/club")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let store = store();
    let mut tester = Tester::new(app).with_extension(store.clone());
    tester.start::<P>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
        .fire_with("members:table", ACTION_EVENT, &[("action", EDIT_ACTION), ("key", "1")])
        .await;
    (tester, store)
}

/// The member with `id`, as the store has it.
fn stored(store: &MemoryCrud<Member>, id: u64) -> Member {
    store
        .all()
        .into_iter()
        .find(|versioned| versioned.record.id == id)
        .expect("the member is stored")
        .record
}

const CHECK: &str = "members:edit:form:fields:check";

/// The label of the record the dialog edits: its name and its note.
const RECORD: &str = "members:edit:form:fields:record";

#[tokio::test]
async fn a_check_as_the_user_types_leaves_the_record_s_file_field_out_and_a_save_takes_its_file() {
    let (mut tester, store) = club().await;

    // The user chose a photo and typed a name: the check reads the name, not the photo, which only a save sends.
    tester
        .form(CHECK)
        .fill("name", "A")
        .attach("photo", "me.png", "image/png", PNG)
        .validate()
        .await;
    tester
        .assert_updated(CHECK)
        .assert_feedback(
            &format!("{CHECK}:feedback"),
            &["name must be at least 2 characters long."],
        )
        .assert_value(&format!("{CHECK}:name"), "A")
        .assert_attribute(&format!("{CHECK}:name"), "aria-invalid", "true")
        .assert_no_attribute(&format!("{CHECK}:photo"), "aria-invalid");

    tester.form(CHECK).fill("name", "Ann").validate().await;
    tester
        .assert_feedback(&format!("{CHECK}:feedback"), &[])
        .assert_no_attribute(&format!("{CHECK}:photo"), "aria-invalid");

    // The photo still in its field, «Save» sends it with the name, and the record keeps both.
    tester
        .form("members:edit:form")
        .fill("fields:check:name", "Ann")
        .attach("fields:check:photo", "me.png", "image/png", PNG)
        .submit_with("save")
        .await;
    let saved = stored(&store, 1);
    assert_eq!(saved.name, "Ann");
    assert_eq!(
        saved.photo.as_ref().map(UploadedFile::file_name),
        Some("me.png"),
        "the photo is saved"
    );
}

#[tokio::test]
async fn a_check_as_the_user_types_never_writes_the_record() {
    let (mut tester, store) = club().await;

    tester.form(CHECK).fill("name", "Ann").validate().await;
    tester.assert_feedback(&format!("{CHECK}:feedback"), &[]);

    // The field keeps what was typed, but the record the dialog edits is as it was: the name typed, and what the
    // check's handler wrote, were dropped.
    tester.reload().await;
    tester
        .assert_value(&format!("{CHECK}:name"), "Ann")
        .assert_text(RECORD, "Ana ()")
        .assert_value("members:edit:form:fields:extra:note", "");
    assert_eq!(stored(&store, 1).name, "Ana");
}

#[tokio::test]
async fn a_save_leaves_an_independent_form_of_the_record_out_and_its_own_button_submits_it() {
    let (mut tester, store) = club().await;

    // The independent form's button writes its note into the record the dialog edits, and saves nothing.
    tester
        .form("members:edit:form:fields:extra")
        .fill("note", "Gift")
        .submit_with("keep")
        .await;
    tester.assert_text(RECORD, "Ana (Gift)");
    assert_eq!(stored(&store, 1).note, "", "nothing is saved yet");

    // «Save» takes the record form's fields, the check's among them, and leaves the independent form's out: the record
    // is saved with the note its button wrote, not the one in its field now.
    tester
        .form("members:edit:form")
        .fill("fields:check:name", "Ann")
        .attach("fields:check:photo", "me.png", "image/png", PNG)
        .fill("fields:extra:note", "Other")
        .submit_with("save")
        .await;
    let saved = stored(&store, 1);
    assert_eq!(
        (saved.name.as_str(), saved.note.as_str()),
        ("Ann", "Gift"),
        "{}",
        tester.html()
    );
    assert_eq!(saved.photo.as_ref().map(UploadedFile::file_name), Some("me.png"));
}

#[tokio::test]
async fn the_record_form_checks_its_fields_and_the_panel_s_validators_as_the_user_types() {
    const FORM: &str = "members:edit:form";
    const NAME: &str = "members:edit:form:fields:name";
    let (mut tester, store) = open::<CheckedPage>().await;

    // A field's own check; the file field and the independent form, both required and empty, are left out.
    tester.form(FORM).fill("fields:name", "A").validate().await;
    tester
        .assert_updated(FORM)
        .assert_feedback(
            "members:edit:form:messages",
            &["name must be at least 2 characters long."],
        )
        .assert_attribute(NAME, "aria-invalid", "true")
        .assert_no_attribute("members:edit:form:fields:photo", "aria-invalid")
        .assert_no_attribute("members:edit:form:fields:extra:note", "aria-invalid");

    // The panel's validator, at its field.
    tester.form(FORM).fill("fields:name", "Bob").validate().await;
    tester
        .assert_feedback("members:edit:form:messages", &["That name is taken."])
        .assert_attribute(NAME, "aria-invalid", "true");

    // Input that passes: the messages go, and neither the record edited nor the one stored was written.
    tester.form(FORM).fill("fields:name", "Ann").validate().await;
    tester
        .assert_feedback("members:edit:form:messages", &[])
        .assert_no_attribute(NAME, "aria-invalid");
    tester.reload().await;
    tester
        .assert_value(NAME, "Ann")
        .assert_text("members:edit:form:fields:record", "Ana");
    assert_eq!(stored(&store, 1).name, "Ana");
}

#[tokio::test]
async fn the_panel_s_validator_runs_once_the_fields_it_names_passed() {
    let (mut tester, store) = open::<CheckedPage>().await;
    let form = tester.form("members:edit:form").fill("fields:name", "Bob");
    form.submit_with("save").await;

    tester.assert_feedback(
        "members:edit:form:messages",
        &["photo is required.", "That name is taken."],
    );
    assert_eq!(stored(&store, 1).name, "Ana");
}

#[tokio::test]
async fn the_record_form_does_not_check_as_the_user_types_unless_the_panel_asks() {
    let (tester, _store) = club().await;
    tester.assert_no_attribute("members:edit:form", "data-bails-on-input");
    let (tester, _store) = open::<CheckedPage>().await;
    assert!(tester.html().contains("data-bails-on-input="), "{}", tester.html());
}
