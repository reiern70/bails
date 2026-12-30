//! How often a CRUD panel counts its records in a request (#1822), driven with the tester: once where the event changes
//! no records, as a page turned, and again where it may have changed them.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use antilia_widgets::crud::{Columns, Crud, CrudState, EDIT_ACTION};
use antilia_widgets::table::{ACTION_EVENT, Column, NEXT_PAGE_ACTION, PAGE_ACTION_PREFIX, TableData};
use antilia_widgets::{Notifications, WidgetTextsExt, WidgetsExt, fields};
use bails::data::{CrudProvider, DataProvider, Identifiable, InRequest, Query, Refusal, Saved, Versioned, Written};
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

/// Codes that say how often they were counted.
#[derive(Clone, Default)]
struct Codes {
    held: Arc<Mutex<Vec<Code>>>,
    counts: Arc<AtomicUsize>,
}

impl Codes {
    /// How often the codes were counted since the last call.
    fn counts(&self) -> usize {
        self.counts.swap(0, Ordering::Relaxed)
    }
}

impl DataProvider for Codes {
    type Row = Code;
    type Filter = String;

    async fn count(&self, filter: &String, cx: &PageContext<'_>) -> Result<u64> {
        cx.counted(filter.clone(), async {
            self.counts.fetch_add(1, Ordering::Relaxed);
            Ok(self.held.lock().unwrap().len() as u64)
        })
        .await
    }

    async fn rows(&self, query: &Query<'_, String>, _: &PageContext<'_>) -> Result<Vec<Code>> {
        let held = self.held.lock().unwrap();
        let rows = held.iter().skip(query.first as usize).take(query.count as usize);
        Ok(rows.cloned().collect())
    }

    async fn row(&self, key: &String, _: &PageContext<'_>) -> Result<Option<Code>> {
        Ok(self.held.lock().unwrap().iter().find(|code| &code.code == key).cloned())
    }
}

impl CrudProvider for Codes {
    async fn find(&self, id: &String, cx: &PageContext<'_>) -> Result<Option<Versioned<Code>>> {
        let found = self.row(id, cx).await?;
        Ok(found.map(|record| Versioned { record, version: 1 }))
    }

    async fn save(&self, record: &Code, _: Option<u64>, _: &PageContext<'_>) -> Result<Saved<String>> {
        self.held.lock().unwrap().push(record.clone());
        Ok(Saved::Inserted(record.code.clone()))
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
            codes: book.codes.rows(&CODES, 10, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(CodesView {
            notifications: Notifications::new(),
            codes: Crud::new(CODES, InState(lens!(Book => codes)), |page: &View| &page.data().codes)
                .rows_per_page(10)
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

#[tokio::test]
async fn an_event_that_changes_no_records_has_them_counted_once() {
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
    codes.held.lock().unwrap().extend((0..30).map(|code| Code {
        code: format!("C{code:02}"),
        name: format!("Name {code}"),
    }));
    let mut tester = Tester::new(app).with_extension(codes.clone());
    tester.start::<BookPage>(()).await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(codes.counts(), 1, "the page shown");

    let last = format!("{PAGE_ACTION_PREFIX}2");
    for (action, key, shown) in [
        (NEXT_PAGE_ACTION, "", "Name 15"),
        (last.as_str(), "", "Name 25"),
        (EDIT_ACTION, "C25", "Name 25"),
    ] {
        tester
            .fire_with("codes:table", ACTION_EVENT, &[("action", action), ("key", key)])
            .await;
        tester.assert_status(StatusCode::OK);
        tester.assert_contains(shown);
        assert_eq!(codes.counts(), 1, "{action}");
    }

    tester.click("codes:edit:form:cancel").await;
    tester.click("codes:toolbar:new").await;
    codes.counts();
    tester
        .form("codes:edit:form")
        .fill("fields:code", "C30")
        .fill("fields:name", "Name 30")
        .submit_with("save")
        .await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(codes.counts(), 2, "a record added is counted");
}
