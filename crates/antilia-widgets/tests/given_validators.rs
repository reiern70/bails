//! What the validators of the wizard's and the CRUD panel's forms read of the values the components around them give
//! (#1085): those of a step, of the record, and of a form inside the record's fields.

use antilia_widgets::crud::{Columns, Crud, CrudState, EDIT_ACTION};
use antilia_widgets::table::{ACTION_EVENT, Column, TableData};
use antilia_widgets::wizard::WizardState;
use antilia_widgets::{Notifications, WidgetTextsExt, WidgetsExt, Wizard, fields};
use bails::data::{Identifiable, InRequest, MemoryCrud};
use bails::form::{ValidationError, Validator};
use bails::table::TableTextsExt;
use bails::{
    App, AppBuilder, Child, Component, Container, DataPage, Form, Given, InState, Loaded, Markup, Mode, Page,
    PageContext, RenderContext, Result, TextField, Texts, WithChildren, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

/// The name nobody may take.
struct Taken(&'static str);

/// Gives [`Taken`] to what is inside it.
struct Giving<C>(C);

impl<C: WithChildren> WithChildren for Giving<C> {
    type Children = C::Children;
}

impl<S, C: Component<S>> Component<S> for Giving<C> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        self.0.render(markup, state, cx)
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        self.0.child(markup, state, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.0.for_each_child(markup, state, visit)
    }

    fn provide(&self, _state: &S, given: &mut Given<'_>) {
        given.give(Taken("Bob"));
    }
}

/// The text at `.0`, of the field `.1`, is not the name [`Taken`] given around the form.
struct Free<S>(fn(&S) -> &str, &'static str);

impl<S> Validator<S> for Free<S> {
    fn validate(&self, _state: &S) -> std::result::Result<(), ValidationError> {
        Ok(())
    }

    fn validate_in(&self, state: &S, cx: &PageContext<'_>) -> std::result::Result<(), ValidationError> {
        if cx.given::<Taken>().is_some_and(|taken| taken.0 == (self.0)(state)) {
            return Err(ValidationError::new("taken").at(self.1));
        }
        Ok(())
    }
}

fn app() -> AppBuilder {
    let texts = Texts::builder()
        .add("en", "who = Who\nname = Name\ntaken = { $label } is taken.")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    App::builder().texts(texts).widgets().mode(Mode::Development)
}

#[template("templates/given_wizard.html")]
struct TripView;

#[derive(Default, Serialize, Deserialize)]
struct Trip {
    wizard: WizardState,
    name: String,
}

struct TripPage;

impl Page for TripPage {
    type Params = ();
    type State = Trip;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Trip> {
        Ok(Trip::default())
    }

    fn build(_trip: &Trip) -> Box<dyn Component<Trip>> {
        Box::new(TripView {
            around: Giving(Container::new(trip_view::Around {
                wizard: Wizard::new(lens!(Trip => wizard))
                    .validator("who", Free(|trip: &Trip| &trip.name, "name"))
                    .with_children(trip_view::around::Wizard {
                        who: Container::new(trip_view::around::wizard::Who {
                            name: TextField::new(lens!(Trip => name)),
                        }),
                    }),
            })),
        })
    }
}

#[tokio::test]
async fn a_step_s_validator_reads_what_is_given_around_the_wizard() {
    let mut tester = Tester::new(app().mount::<TripPage>("/trip").build());
    tester.start::<TripPage>(()).await;
    tester.assert_status(StatusCode::OK);

    let form = tester.form("around:wizard:form").fill("body:who:name", "Bob");
    form.submit_with("finish").await;
    tester.assert_feedback("around:wizard:form:feedback", &["name is taken."]);

    let form = tester.form("around:wizard:form").fill("body:who:name", "Ann");
    form.submit_with("finish").await;
    tester.assert_feedback("around:wizard:form:feedback", &[]);
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Member {
    id: u64,
    name: String,
    note: String,
}

impl Identifiable for Member {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

const MEMBERS: InRequest<MemoryCrud<Member>> = InRequest::new();

#[template("templates/given_members.html")]
struct MembersView;

#[derive(Default, Serialize, Deserialize)]
struct Club {
    members: CrudState<Member>,
}

struct Shown {
    members: TableData<Member>,
}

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
            members: club.members.rows(&MEMBERS, 10, cx).await?,
        })
    }

    fn build(_page: &Loaded<Club, Shown>) -> Box<dyn Component<Loaded<Club, Shown>>> {
        use members_view::around;

        Box::new(MembersView {
            notifications: Notifications::new(),
            around: Giving(Container::new(members_view::Around {
                members: Crud::new(
                    MEMBERS,
                    InState(lens!(Club => members)),
                    |page: &Loaded<Club, Shown>| &page.data().members,
                )
                .validator(Free(|member: &Member| &member.name, "name"))
                .with_children(around::Members {
                    columns: Columns::new(around::members::Columns {
                        name: Column::new(fields!(Member: name)),
                    }),
                    form: Container::new(around::members::Form {
                        name: TextField::new(lens!(Member => name)),
                        extra: Form::new(around::members::form::Extra {
                            note: TextField::new(lens!(Member => note)),
                        })
                        .validator(Free(|member: &Member| &member.note, "note")),
                    }),
                }),
            })),
        })
    }
}

#[tokio::test]
async fn the_validators_of_a_record_and_of_a_form_inside_it_read_what_is_given_around_the_panel() {
    let store = MemoryCrud::builder(|member: &mut Member, id| member.id = id)
        .filter(|member: &Member, text: &String| member.name.contains(text.as_str()))
        .records([Member {
            id: 1,
            name: "Ana".to_owned(),
            note: String::new(),
        }])
        .build();
    let mut tester = Tester::new(app().mount::<ClubPage>("/club").build()).with_extension(store.clone());
    tester.start::<ClubPage>(()).await;
    tester.assert_status(StatusCode::OK);
    let edit = [("action", EDIT_ACTION), ("key", "1")];
    tester.fire_with("around:members:table", ACTION_EVENT, &edit).await;

    for (field, message) in [
        ("fields:name", "name is taken."),
        ("fields:extra:note", "note is taken."),
    ] {
        let form = tester.form("around:members:edit:form");
        let form = form.fill("fields:name", "Ann").fill("fields:extra:note", "Gift");
        form.fill(field, "Bob").submit_with("save").await;
        tester.assert_feedback("around:members:edit:form:messages", &[message]);
        assert_eq!(store.all()[0].record.name, "Ana", "nothing is saved");
    }

    let form = tester.form("around:members:edit:form").fill("fields:name", "Ann");
    form.fill("fields:extra:note", "Gift").submit_with("save").await;
    assert_eq!(store.all()[0].record.name, "Ann");
}
