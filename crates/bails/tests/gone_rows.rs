//! An Ajax answer leaves out a row of a list that is gone when the page's data is loaded for it, as another user deleted
//! it after the handler named it (#1866).

use std::sync::{Arc, Mutex};

use bails::{
    App, Component, ComponentExt, Constant, Container, DataPage, EventContext, Handle, Label, Link, ListView, Loaded,
    Mode, PageContext, Result, template,
};
use bails_test::{StatusCode, Tester};

const SHAPES: Handle = Handle::new();
const COUNT: Handle = Handle::new();

/// The shapes' ids, and those another user deletes as soon as a handler is done.
#[derive(Clone, Default)]
struct Db(Arc<Mutex<(Vec<u32>, Vec<u32>)>>);

#[template("templates/gone_rows.html")]
struct GoneRowsView;

type View = Loaded<(), Vec<u32>>;

struct ShapesPage;

/// Names the row 42 and the count, then loses the rows the other user deletes.
fn named(cx: &mut EventContext<'_>, name: impl Fn(&mut EventContext<'_>)) {
    name(cx);
    cx.add(&COUNT);
    let mut db = cx.extension::<Db>().expect("the tester adds it").0.lock().unwrap();
    let gone = std::mem::take(&mut db.1);
    db.0.retain(|id| !gone.contains(id));
}

impl DataPage for ShapesPage {
    type Params = ();
    type State = ();
    type Data = Vec<u32>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    async fn load(_state: &(), cx: &PageContext<'_>) -> Result<Vec<u32>> {
        Ok(cx
            .extension::<Db>()
            .expect("the tester adds it")
            .0
            .lock()
            .unwrap()
            .0
            .clone())
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(GoneRowsView {
            shapes: Container::new(gone_rows_view::Shapes {
                rows: ListView::new(
                    |page: &View| page.data().clone(),
                    |id: u32| gone_rows_view::shapes::Rows {
                        name: Label::new(Constant(id)),
                    },
                ),
            })
            .handle(SHAPES),
            count: Label::new(|page: &View| page.data().len()).handle(COUNT),
            insert: Link::new(|_: &mut View, cx| {
                named(cx, |cx| cx.insert_inside(&SHAPES, "rows:42", None, None));
            }),
            update: Link::new(|_: &mut View, cx| {
                named(cx, |cx| {
                    cx.add_path("shapes:rows:42");
                    cx.add_path("shapes:rows:42:name");
                });
            }),
            focus: Link::new(|_: &mut View, cx| cx.focus_path("shapes:rows:42")),
            typo: Link::new(|_: &mut View, cx| named(cx, |cx| cx.add_path("shapes:row:42"))),
        })
    }
}

async fn opened(rows: &[u32], deleted: &[u32]) -> Tester {
    let app = App::builder()
        .mount::<ShapesPage>("/shapes")
        .mode(Mode::Development)
        .build();
    let db = Db(Arc::new(Mutex::new((rows.to_vec(), deleted.to_vec()))));
    let mut tester = Tester::new(app).with_extension(db);
    tester.start::<ShapesPage>(()).await;
    tester
}

#[tokio::test]
async fn a_row_that_is_there_is_updated() {
    for link in ["insert", "update"] {
        let mut tester = opened(&[7, 42], &[]).await;
        tester.click(link).await;
        assert_eq!(tester.ajax_answer().expect("an Ajax answer").updates.len(), 2, "{link}");
    }
}

#[tokio::test]
async fn a_row_that_is_gone_is_left_out_and_the_rest_is_updated() {
    // The list may be left empty.
    for (rows, left) in [(&[7, 42][..], "1"), (&[42], "0")] {
        for link in ["insert", "update"] {
            let mut tester = opened(rows, &[42]).await;
            tester.click(link).await;
            tester.assert_status(StatusCode::OK).assert_text("count", left);
            assert_eq!(tester.ajax_answer().expect("an Ajax answer").updates.len(), 1, "{link}");
        }
    }
}

#[tokio::test]
async fn a_row_takes_the_focus_by_its_path() {
    let mut tester = opened(&[7, 42], &[]).await;
    tester.click("focus").await;
    tester.assert_status(StatusCode::OK).assert_focus("shapes:rows:42");
    let row = tester.element("shapes:rows:42").expect("the row");
    let focus = tester.ajax_answer().expect("an Ajax answer").focus.clone();
    assert_eq!(row.attribute("id"), focus.as_deref());
}

#[tokio::test]
async fn a_path_no_page_has_is_still_an_error() {
    let mut tester = opened(&[42], &[]).await;
    tester.click("typo").await;
    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("the Ajax answer names `shapes:row:42`, but there is no component there");
}
