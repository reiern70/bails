//! The choices of a field of a CRUD panel's form come from the database, loaded for the request (#1837): the record has
//! none of them.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use antilia_widgets::crud::{Columns, Crud, CrudState, EDIT_ACTION};
use antilia_widgets::table::{ACTION_EVENT, Column, TableData};
use antilia_widgets::{Dropdown, MultiDropdown, WidgetTextsExt, WidgetsExt, fields};
use bails::data::{Identifiable, InRequest, MemoryCrud};
use bails::form::FormTextsExt;
use bails::load::{Load, Loader};
use bails::table::TableTextsExt;
use bails::{
    App, Component, ComponentExt, Container, DataPage, Error, InState, Loaded, Mode, PageContext, Result, Texts, lens,
    template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct User {
    id: u64,
    name: String,
    groups: Vec<String>,
    first: String,
}

impl Identifiable for User {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

/// The groups there are, and how often they were read.
#[derive(Clone)]
struct Groups(Arc<(Vec<&'static str>, AtomicU32)>);

/// Loads the groups' names.
#[derive(Clone)]
struct AllGroups;

impl Loader<User> for AllGroups {
    type Key = ();
    type Value = Vec<String>;

    fn key(&self, _user: &User) {}

    async fn load(&self, _key: &(), cx: &PageContext<'_>) -> Result<Vec<String>> {
        let groups = cx.extension::<Groups>().ok_or_else(|| Error::forbidden("no groups"))?;
        groups.0.1.fetch_add(1, Ordering::SeqCst);
        Ok(groups.0.0.iter().map(|&name| name.to_owned()).collect())
    }
}

const USERS: InRequest<MemoryCrud<User>> = InRequest::new();

#[template("templates/crud_choices.html")]
struct UsersView;

#[derive(Default, Serialize, Deserialize)]
struct Listing {
    users: CrudState<User>,
}

struct Shown {
    users: TableData<User>,
}

type View = Loaded<Listing, Shown>;

struct UsersPage;

impl DataPage for UsersPage {
    type Params = ();
    type State = Listing;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Listing> {
        Ok(Listing::default())
    }

    async fn load(listing: &Listing, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            users: listing.users.rows(&USERS, 10, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let groups = || Load::new(AllGroups, Vec::<String>::clone);
        Box::new(UsersView {
            users: Crud::new(USERS, InState(lens!(Listing => users)), |page: &View| {
                &page.data().users
            })
            .rows_per_page(10)
            .with_children(users_view::Users {
                columns: Columns::new(users_view::users::Columns {
                    name: Column::new(fields!(User: name)),
                }),
                form: Container::new(users_view::users::Form {
                    groups: MultiDropdown::new(lens!(User => groups), groups()).loads(AllGroups),
                    first: Dropdown::new(lens!(User => first), groups())
                        .required()
                        .loads(AllGroups),
                }),
            }),
        })
    }
}

#[tokio::test]
async fn the_choices_a_field_loads_show_and_are_taken_whether_the_record_is_new_or_edited() {
    let texts = Texts::builder()
        .add("en", "name = Name\n")
        .form_texts(&["en"])
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<UsersPage>("/users")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let store = MemoryCrud::builder(|user: &mut User, id| user.id = id)
        .filter(|user: &User, text: &String| user.name.contains(text.as_str()))
        .build();
    let groups = Groups(Arc::new((vec!["Editors", "Readers", "Writers"], AtomicU32::new(0))));
    for javascript in [true, false] {
        let mut tester = Tester::new(app.clone())
            .with_extension(store.clone())
            .with_extension(groups.clone());
        tester.set_javascript(javascript);
        tester.start::<UsersPage>(()).await;
        assert_eq!(groups.0.1.swap(0, Ordering::SeqCst), 0, "no dialog shows them");

        tester.click("users:toolbar:new").await;
        tester.assert_contains("Editors").assert_contains("Writers");
        assert!(groups.0.1.load(Ordering::SeqCst) > 0);
        tester
            .form("users:edit:form")
            .select("fields:groups", "Readers")
            .select("fields:first", "Writers")
            .submit_with("save")
            .await;
        let saved = store.all().pop().expect("the user is saved").record;
        assert_eq!(
            (saved.groups, saved.first),
            (vec!["Readers".to_owned()], "Writers".to_owned())
        );

        // Only the client sends a row's action by its name.
        tester.set_javascript(true);
        let key = saved.id.to_string();
        tester
            .fire_with("users:table", ACTION_EVENT, &[("action", EDIT_ACTION), ("key", &key)])
            .await;
        tester
            .form("users:edit:form")
            .select("fields:first", "Editors")
            .submit_with("save")
            .await;
        let saved = store.all().pop().expect("the user is saved").record;
        assert_eq!(
            (saved.groups, saved.first),
            (vec!["Readers".to_owned()], "Editors".to_owned())
        );
        groups.0.1.store(0, Ordering::SeqCst);
    }
}
