//! An Ajax answer that updates many rows goes over their list once (#1012), with the updates in the order the handler
//! added them.

use std::sync::atomic::{AtomicUsize, Ordering};

use bails::{
    App, Component, ComponentExt, Constant, Container, Label, Link, ListView, Mode, Page, PageContext, RepeatingView,
    Result, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/many_rows.html")]
struct ManyRowsView;

const ROWS: u32 = 50;

/// How many times the list gave its keys since the handler ran.
static READ: AtomicUsize = AtomicUsize::new(0);

#[derive(Serialize, Deserialize)]
struct Board {
    changes: u32,
    /// The paths the handler adds.
    added: Vec<String>,
}

struct ManyRowsPage;

impl Page for ManyRowsPage {
    type Params = Vec<(String, String)>;
    type State = Board;

    async fn init(params: Self::Params, _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board {
            changes: 0,
            added: params.into_iter().map(|(_, path)| path).collect(),
        })
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(ManyRowsView {
            change: Link::new(|board: &mut Board, cx| {
                board.changes += 1;
                for path in &board.added {
                    cx.add(path);
                }
                READ.store(0, Ordering::SeqCst);
            }),
            board: Container::new(many_rows_view::Board {
                rows: ListView::new(
                    |_: &Board| {
                        READ.fetch_add(1, Ordering::SeqCst);
                        (0..ROWS).collect()
                    },
                    |row: u32| many_rows_view::board::Rows {
                        name: Label::new(move |board: &Board| format!("{row} at {}", board.changes)).with_markup_id(),
                        note: Label::new(Constant(format!("note {row}"))).with_markup_id(),
                    },
                ),
                marks: (0..ROWS).fold(RepeatingView::new(), |marks, mark| {
                    marks.child(format!("m{mark}"), Label::new(Constant(mark)).with_markup_id())
                }),
            }),
        })
    }
}

/// The ids and the HTML of the updates of the answer that adds `paths`.
async fn updates(paths: &[String]) -> Vec<(String, String)> {
    let app = App::builder()
        .mount::<ManyRowsPage>("/rows")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    let params = paths.iter().map(|path| ("add".to_owned(), path.clone())).collect();
    tester.start::<ManyRowsPage>(params).await;
    tester.click("change").await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    answer
        .updates
        .iter()
        .map(|update| (update.id.clone(), update.html.clone()))
        .collect()
}

#[tokio::test]
async fn many_rows_update_in_one_pass_over_their_list_in_the_order_added() {
    let one = updates(&["board:rows:7:name".to_owned()]).await;
    let read_for_one = READ.load(Ordering::SeqCst);
    assert_eq!(one.len(), 1);
    assert!(one[0].1.contains("7 at 1"), "{}", one[0].1);

    let mut paths = Vec::new();
    for row in (0..ROWS).rev() {
        paths.push(format!("board:rows:{row}:name"));
        paths.push(format!("board:marks:m{row}"));
        paths.push(format!("board:rows:{row}:note"));
    }
    let many = updates(&paths).await;

    assert_eq!(READ.load(Ordering::SeqCst), read_for_one);
    let ids: Vec<&str> = many.iter().map(|(id, _)| id.as_str()).collect();
    let expected: Vec<String> = paths.iter().map(|path| format!("bails-{path}")).collect();
    assert_eq!(ids, expected);
    for (row, updates) in (0..ROWS).rev().zip(many.chunks(3)) {
        assert!(updates[0].1.contains(&format!(">{row} at 1<")), "{}", updates[0].1);
        assert!(updates[1].1.contains(&format!(">{row}<")), "{}", updates[1].1);
        assert!(updates[2].1.contains(&format!(">note {row}<")), "{}", updates[2].1);
    }
}
