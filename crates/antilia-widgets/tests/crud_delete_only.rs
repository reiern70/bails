//! A CRUD panel that permits only to delete needs no form (#1838).

use antilia_widgets::crud::{Columns, Crud, CrudState, DELETE_ACTION, EDIT_ACTION, Write};
use antilia_widgets::table::{ACTION_EVENT, Column, TableData};
use antilia_widgets::{WidgetTextsExt, WidgetsExt, fields};
use bails::data::{Identifiable, InRequest, MemoryCrud};
use bails::table::TableTextsExt;
use bails::{App, Component, DataPage, InState, Loaded, Mode, PageContext, Result, Texts, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Person {
    id: u64,
    name: String,
}

impl Identifiable for Person {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

const PEOPLE: InRequest<MemoryCrud<Person>> = InRequest::new();

#[template("templates/crud_read_only.html")]
struct PeopleView;

#[derive(Default, Serialize, Deserialize)]
struct Listing {
    people: CrudState<Person>,
}

struct Shown {
    people: TableData<Person>,
}

type View = Loaded<Listing, Shown>;

/// The people, whom the panel edits too when `EDITS`, which has no form for it.
struct PeoplePage<const EDITS: bool>;

impl<const EDITS: bool> DataPage for PeoplePage<EDITS> {
    type Params = ();
    type State = Listing;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Listing> {
        Ok(Listing::default())
    }

    async fn load(listing: &Listing, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            people: listing.people.rows(&PEOPLE, 10, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(PeopleView {
            people: Crud::new(PEOPLE, InState(lens!(Listing => people)), |page: &View| {
                &page.data().people
            })
            .rows_per_page(10)
            .permits(|write| match write {
                Write::Delete => true,
                Write::Edit => EDITS,
                _ => false,
            })
            .with_children(people_view::People {
                columns: Columns::new(people_view::people::Columns {
                    name: Column::new(fields!(Person: name)),
                }),
            }),
        })
    }
}

fn tester() -> (Tester, MemoryCrud<Person>) {
    let texts = Texts::builder()
        .add("en", "name = Name\n")
        .add_template(
            "crud_read_only",
            "en",
            "people-delete-antilia-crud-delete-title = Remove a person\n\
             people-delete-confirm-question-antilia-crud-delete-question = Is this person to go?\n",
        )
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<PeoplePage<false>>("/people")
        .mount::<PeoplePage<true>>("/edited")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let store = MemoryCrud::builder(|person: &mut Person, id| person.id = id)
        .filter(|person: &Person, text: &String| person.name.contains(text.as_str()))
        .records((1..=2).map(|id| Person {
            id,
            name: format!("Person {id}"),
        }))
        .build();
    (Tester::new(app).with_extension(store.clone()), store)
}

async fn act(tester: &mut Tester, action: &str) {
    tester
        .fire_with("people:table", ACTION_EVENT, &[("action", action), ("key", "1")])
        .await;
}

#[tokio::test]
async fn a_panel_that_only_deletes_has_no_form_and_deletes_after_its_question() {
    let (mut tester, store) = tester();
    tester.start::<PeoplePage<false>>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains(DELETE_ACTION)
        .assert_not_contains(EDIT_ACTION);
    assert!(tester.element("people:edit").is_none(), "no dialog that edits");

    act(&mut tester, DELETE_ACTION).await;
    // The keys that word the question of this panel alone (#1840).
    tester
        .assert_contains("Remove a person")
        .assert_text("people:delete:confirm:question", "Is this person to go?");
    tester.form("people:delete:confirm").submit().await;
    tester.assert_status(StatusCode::OK);
    let left: Vec<u64> = store.all().into_iter().map(|stored| stored.record.id).collect();
    assert_eq!(left, [2]);
}

#[tokio::test]
async fn it_edits_nothing() {
    let (mut tester, _) = tester();
    tester.start::<PeoplePage<false>>(()).await;
    act(&mut tester, EDIT_ACTION).await;
    assert!(tester.status().is_client_error(), "{}", tester.status());
}

#[tokio::test]
async fn a_panel_that_edits_without_a_form_renders_an_error() {
    let (mut tester, _) = tester();
    tester.start::<PeoplePage<true>>(()).await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}
