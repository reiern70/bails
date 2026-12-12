//! The CRUD panel is generic over its records (#456): two panels of two record types, one with numbers for ids and
//! one with texts, on one page, each editing, adding and deleting its own records alone, and keeping to the user's
//! own records.

use antilia_widgets::crud::{Columns, Crud, CrudState, DELETE_ACTION, EDIT_ACTION};
use antilia_widgets::table::{ACTION_EVENT, Column, TableData};
use antilia_widgets::{Notifications, WidgetTextsExt, WidgetsExt, fields};
use bails::data::{Identifiable, InRequest, MemoryCrud};
use bails::table::TableTextsExt;
use bails::{
    App, Component, Container, DataPage, InState, Loaded, Mode, PageContext, Result, TextField, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

/// A book of one owner, its id a number.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Book {
    id: u64,
    owner: u32,
    title: String,
}

impl Identifiable for Book {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

/// A tag, its id a text.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Tag {
    id: String,
    label: String,
}

impl Identifiable for Tag {
    type Id = String;

    fn id(&self) -> Option<String> {
        (!self.id.is_empty()).then(|| self.id.clone())
    }
}

/// The user of the requests, in their extensions.
#[derive(Clone, Copy)]
struct Owner(u32);

/// Books 1 and 2 of owner 1, book 3 of owner 2; each user sees and writes their own alone.
fn books() -> MemoryCrud<Book> {
    let book = |owner, title: &str| Book {
        owner,
        title: title.to_owned(),
        ..Book::default()
    };
    MemoryCrud::builder(|book: &mut Book, id| book.id = id)
        .scope(|book: &Book, cx: &PageContext<'_>| cx.extension::<Owner>().is_some_and(|owner| owner.0 == book.owner))
        .records([book(1, "Dune"), book(1, "Emma"), book(2, "Ulysses")])
        .build()
}

fn tags() -> MemoryCrud<Tag> {
    let tag = |label: &str| Tag {
        label: label.to_owned(),
        ..Tag::default()
    };
    MemoryCrud::builder(|tag: &mut Tag, id| tag.id = format!("t{id}"))
        .records([tag("classic"), tag("novel")])
        .build()
}

const BOOKS: InRequest<MemoryCrud<Book>> = InRequest::new();
const TAGS: InRequest<MemoryCrud<Tag>> = InRequest::new();

#[template("templates/library.html")]
struct LibraryView;

#[derive(Default, Serialize, Deserialize)]
struct Library {
    books: CrudState<Book>,
    tags: CrudState<Tag>,
}

struct Shown {
    books: TableData<Book>,
    tags: TableData<Tag>,
}

type View = Loaded<Library, Shown>;

struct LibraryPage;

impl DataPage for LibraryPage {
    type Params = ();
    type State = Library;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Library> {
        Ok(Library::default())
    }

    async fn load(library: &Library, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            books: library.books.rows(&BOOKS, 10, cx).await?,
            tags: library.tags.rows(&TAGS, 10, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(LibraryView {
            notifications: Notifications::new(),
            books: Crud::new(BOOKS, InState(lens!(Library => books)), |page: &View| {
                &page.data().books
            })
            .with_children(library_view::Books {
                columns: Columns::new(library_view::books::Columns {
                    title: Column::new(fields!(Book: title)),
                }),
                form: Container::new(library_view::books::Form {
                    title: TextField::new(lens!(Book => title)).required(),
                }),
            }),
            tags: Crud::new(TAGS, InState(lens!(Library => tags)), |page: &View| &page.data().tags).with_children(
                library_view::Tags {
                    columns: Columns::new(library_view::tags::Columns {
                        label: Column::new(fields!(Tag: label)),
                    }),
                    form: Container::new(library_view::tags::Form {
                        label: TextField::new(lens!(Tag => label)).required(),
                    }),
                },
            ),
        })
    }
}

async fn library(books: &MemoryCrud<Book>, tags: &MemoryCrud<Tag>) -> Tester {
    let texts = Texts::builder()
        .add("en", "title = Title\nlabel = Label")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<LibraryPage>("/library")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app)
        .with_extension(books.clone())
        .with_extension(tags.clone())
        .with_extension(Owner(1));
    tester.start::<LibraryPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

async fn act(tester: &mut Tester, panel: &str, action: &str, key: &str) {
    tester
        .fire_with(
            &format!("{panel}:table"),
            ACTION_EVENT,
            &[("action", action), ("key", key)],
        )
        .await;
}

/// Whether the dialog at `path` is open.
fn is_open(tester: &Tester, path: &str) -> bool {
    let element = tester.element(path).unwrap_or_else(|| panic!("no element at {path}"));
    element.attribute("data-close-label").is_some()
}

fn titles(books: &MemoryCrud<Book>) -> Vec<(u64, String)> {
    books
        .all()
        .into_iter()
        .map(|book| (book.record.id, book.record.title))
        .collect()
}

fn labels(tags: &MemoryCrud<Tag>) -> Vec<(String, String)> {
    tags.all()
        .into_iter()
        .map(|tag| (tag.record.id, tag.record.label))
        .collect()
}

#[tokio::test]
async fn two_panels_of_two_record_types_edit_add_and_delete_their_own_records() {
    let (books, tags) = (books(), tags());
    let mut tester = library(&books, &tags).await;

    act(&mut tester, "tags", EDIT_ACTION, "t2").await;
    tester.assert_value("tags:edit:form:fields:label", "novel");
    tester
        .form("tags:edit:form")
        .fill("fields:label", "novels")
        .submit_with("save")
        .await;

    act(&mut tester, "books", EDIT_ACTION, "2").await;
    tester.assert_value("books:edit:form:fields:title", "Emma");
    tester
        .form("books:edit:form")
        .fill("fields:title", "Persuasion")
        .submit_with("save")
        .await;

    act(&mut tester, "tags", DELETE_ACTION, "t1").await;
    tester.form("tags:delete:confirm").submit_with("yes").await;

    assert_eq!(
        titles(&books),
        [(1, "Dune".into()), (2, "Persuasion".into()), (3, "Ulysses".into())]
    );
    assert_eq!(labels(&tags), [("t2".into(), "novels".into())]);
}

#[tokio::test]
async fn a_key_of_the_other_panel_or_of_another_owner_finds_nothing() {
    let (books, tags) = (books(), tags());
    let mut tester = library(&books, &tags).await;
    let before = (titles(&books), labels(&tags));

    // Book 3 is owner 2's: not listed, not found, so neither edited nor deleted. A tag's id is no book's key, and a
    // book's no tag's.
    for (panel, key) in [("books", "3"), ("books", "t1"), ("tags", "1"), ("tags", "x")] {
        for action in [EDIT_ACTION, DELETE_ACTION] {
            act(&mut tester, panel, action, key).await;
            tester.assert_status(StatusCode::OK);
            assert!(!is_open(&tester, &format!("{panel}:edit")), "{panel} {action} {key}");
            assert!(!is_open(&tester, &format!("{panel}:delete")), "{panel} {action} {key}");
        }
    }

    assert_eq!((titles(&books), labels(&tags)), before, "nothing was written");
}
