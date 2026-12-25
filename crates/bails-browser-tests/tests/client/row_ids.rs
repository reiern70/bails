//! The rows of a `ListView` write their markup ids (#857): an update that inserts a row above the one the user types
//! into keeps the text with its row, in a real browser.

use axum::Router;
use bails::{
    App, Component, ComponentExt, FnLens, Form, Handle, ListView, Mode, Page, PageContext, Result, TextField, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const LIST: Handle = Handle::new();

#[template("row_ids.html")]
struct RowsView;

#[derive(Default, Serialize, Deserialize)]
struct Rows {
    rows: Vec<(u32, String)>,
    inserted: bool,
}

fn text_of(rows: &Rows, key: u32) -> Option<&String> {
    rows.rows.iter().find(|row| row.0 == key).map(|row| &row.1)
}

fn text_of_mut(rows: &mut Rows, key: u32) -> Option<&mut String> {
    rows.rows.iter_mut().find(|row| row.0 == key).map(|row| &mut row.1)
}

struct RowsPage;

impl Page for RowsPage {
    type Params = ();
    type State = Rows;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Rows> {
        Ok(Rows {
            rows: vec![(1, String::new()), (2, String::new())],
            inserted: false,
        })
    }

    fn build(_rows: &Rows) -> Box<dyn Component<Rows>> {
        Box::new(RowsView {
            list: Form::new(rows_view::List {
                rows: ListView::new(
                    |rows: &Rows| rows.rows.iter().map(|row| row.0).collect::<Vec<_>>(),
                    |key: u32| rows_view::list::Rows {
                        text: TextField::new(FnLens::new(
                            move |rows: &Rows| text_of(rows, key),
                            move |rows: &mut Rows| text_of_mut(rows, key),
                        ))
                        .on_update("input", |rows: &mut Rows, cx| {
                            if !rows.inserted {
                                rows.inserted = true;
                                rows.rows.insert(0, (0, String::new()));
                                cx.add(&LIST);
                            }
                        }),
                    },
                ),
            })
            .handle(LIST),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_row_inserted_above_the_one_the_user_types_into_leaves_the_text_with_its_row() {
    let app = App::builder().mount::<RowsPage>("/rows").mode(Mode::Production).build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/rows")).await;
    tab.wait_for("window.Bails !== undefined").await;

    tab.type_into("#bails-list\\:rows\\:2\\:text", "typed for b").await;
    tab.wait_for("document.querySelectorAll('li').length === 3").await;
    server.wait_for_answers(1).await;

    let rows: Value = tab
        .eval("[...document.querySelectorAll('li')].map((li) => { const input = li.querySelector('input'); return [li.id, input.id, input.value, input === document.activeElement]; })")
        .await;
    assert_eq!(
        rows,
        json!([
            ["bails-list:rows:0", "bails-list:rows:0:text", "", false],
            ["bails-list:rows:1", "bails-list:rows:1:text", "", false],
            ["bails-list:rows:2", "bails-list:rows:2:text", "typed for b", true]
        ])
    );
    browser.close().await;
}
