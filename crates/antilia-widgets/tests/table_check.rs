//! A check box column of the data table (#595): checked from a boolean of the row, its change a row action.

use antilia_widgets::table::{
    AntiliaTable, CONFIRM_ACTION, Column, Confirmation, Reading, RowActions, TableData, TableState,
};
use antilia_widgets::{WidgetTextsExt, fields};
use bails::data::{DataProvider, Query};
use bails::table::TableTextsExt;
use bails::{App, Component, DataPage, InState, Keyed, Loaded, Mode, PageContext, Result, Texts, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Task {
    id: u32,
    done: bool,
}

impl Keyed for Task {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

/// Three tasks, the first done, the third locked.
struct Tasks;

fn tasks() -> Vec<Task> {
    (1..=3).map(|id| Task { id, done: id == 1 }).collect()
}

impl DataProvider for Tasks {
    type Row = Task;
    type Filter = String;

    async fn count(&self, _filter: &String, _cx: &PageContext<'_>) -> Result<u64> {
        Ok(3)
    }

    async fn rows(&self, query: &Query<'_, String>, _cx: &PageContext<'_>) -> Result<Vec<Task>> {
        Ok(query.slice(&tasks()).to_vec())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<Task>> {
        Ok(tasks().into_iter().find(|task| task.id == *id))
    }
}

#[template("templates/check_tasks.html")]
struct CheckTasksView;

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    tasks: TableState<String>,
    changed: Vec<(u32, bool)>,
}

struct Data {
    tasks: TableData<Task>,
}

type View = Loaded<Shown, Data>;

struct CheckPage<const ASKS: bool = false>;

impl<const ASKS: bool> DataPage for CheckPage<ASKS> {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        Ok(Data {
            tasks: Reading::new().per_page(10).load(&Tasks, &shown.tasks, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let table = AntiliaTable::new(InState(lens!(Shown => tasks)), |page: &View| &page.data().tasks)
            .columns(check_tasks_view::Tasks {
                done: Column::new(fields!(Task: done)),
            })
            .check_action("done", |page: &mut View, task: &Task, checked, cx| {
                page.changed.push((task.id, checked));
                cx.call("changed", Vec::new());
            })
            .row_actions(|task: &Task| match task.id {
                3 => RowActions::new().disable("done", ""),
                _ => RowActions::new(),
            });
        let table = if ASKS {
            table.confirm("done", Confirmation::new("done", "done"))
        } else {
            table
        };
        Box::new(CheckTasksView { tasks: table })
    }
}

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", "done = Done\n")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<CheckPage>("/tasks")
        .mount::<CheckPage<true>>("/asking")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

async fn act(tester: &mut Tester, action: &str, key: &str) {
    tester
        .fire_with("tasks", "action", &[("action", action), ("key", key)])
        .await;
}

#[tokio::test]
async fn the_check_box_shows_the_rows_boolean_and_is_disabled_with_its_action() {
    let mut tester = tester();
    tester.start::<CheckPage>(()).await;
    let boxes = "<input type=\"checkbox\" aria-label=\"Done\" data-dt-action=\"done\" data-dt-checked=\"done\" \
                 data-dt-action-unchecked=\"done_unchecked\"";
    tester
        .assert_contains(&format!("{boxes} checked>"))
        .assert_contains(&format!("{boxes}>"))
        .assert_contains(&format!(
            "{boxes} disabled class=\"ant-data-table-action-disabled\" aria-disabled=\"true\">"
        ));
}

#[tokio::test]
async fn checking_and_unchecking_run_the_action_and_are_refused_where_the_box_is_not_offered() {
    let mut tester = tester();
    for (action, key, runs) in [
        ("done", "2", true),
        ("done_unchecked", "1", true),
        ("done", "3", false),
        ("done_unchecked", "3", false),
        ("done", "4", false),
        ("done_unchecked", "4", false),
    ] {
        tester.start::<CheckPage>(()).await;
        act(&mut tester, action, key).await;
        tester.assert_status(StatusCode::OK);
        let ran = tester.calls().iter().any(|call| call.name == "changed");
        assert_eq!(ran, runs, "{action} {key}");
    }
}

#[tokio::test]
async fn a_check_box_that_asks_asks_checked_and_unchecked() {
    let mut tester = tester();
    for (action, key) in [("done", "2"), ("done_unchecked", "1")] {
        tester.start::<CheckPage<true>>(()).await;
        act(&mut tester, action, key).await;
        tester.assert_contains("ant-data-table-confirmation-question");
        act(&mut tester, CONFIRM_ACTION, "").await;
        tester
            .assert_status(StatusCode::OK)
            .assert_not_contains("ant-data-table-confirmation-question");
    }
}
