//! Presence hooks of the rows of the server-side data table (#782): a row the data loses with an event is removed,
//! with what the table kept of it, and initialized or readded as it comes.

use std::sync::Mutex;

use antilia_widgets::table::{AntiliaTable, Column, Reading, TableData, TableState};
use antilia_widgets::{WidgetTextsExt, fields};
use bails::data::{DataProvider, Query};
use bails::hooks::{HookContext, KeptRow, RowHooks};
use bails::table::TableTextsExt;
use bails::{App, Component, DataPage, InState, Keyed, Loaded, Mode, PageContext, Result, Texts, lens, template};
use bails_test::Tester;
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

/// The tasks the data holds, and what the rows' hooks heard.
static TASKS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static HEARD: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn tasks() -> Vec<Task> {
    TASKS
        .lock()
        .unwrap()
        .iter()
        .map(|id| Task { id: *id, done: false })
        .collect()
}

struct Tasks;

impl DataProvider for Tasks {
    type Row = Task;
    type Filter = String;

    async fn count(&self, _filter: &String, _cx: &PageContext<'_>) -> Result<u64> {
        Ok(tasks().len() as u64)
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
}

struct Data {
    tasks: TableData<Task>,
}

type View = Loaded<Shown, Data>;

struct TasksPage;

fn told(what: &'static str) -> impl Fn(&View, &KeptRow, &mut HookContext<'_>) + Send + Sync {
    move |_: &View, row: &KeptRow, cx: &mut HookContext<'_>| {
        let id = row.field("id").unwrap_or("-");
        HEARD.lock().unwrap().push(format!("{what} {} id={id}", cx.path()));
    }
}

impl DataPage for TasksPage {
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
        let hooks = RowHooks::default()
            .keep(|task: &Task| vec![("id".to_owned(), task.id.to_string())])
            .on_initialize(told("initialized"))
            .on_remove(told("removed"))
            .on_readded(told("readded"));
        let table = AntiliaTable::new(InState(lens!(Shown => tasks)), |page: &View| &page.data().tasks)
            .columns(check_tasks_view::Tasks {
                done: Column::new(fields!(Task: done)),
            })
            .action("done", |_: &mut View, task: &Task, _| {
                let mut tasks = TASKS.lock().unwrap();
                match tasks.iter().position(|id| *id == task.id) {
                    Some(at) => {
                        tasks.remove(at);
                    }
                    None => tasks.push(task.id),
                }
                if task.id == 1 {
                    tasks.push(4);
                }
            })
            .row_hooks(hooks);
        Box::new(CheckTasksView { tasks: table })
    }
}

#[tokio::test]
async fn a_row_gone_from_the_data_is_removed_and_one_new_is_initialized() {
    *TASKS.lock().unwrap() = vec![1, 2, 3];
    let texts = Texts::builder()
        .add("en", "done = Done\n")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<TasksPage>("/tasks")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<TasksPage>(()).await;
    assert_eq!(
        std::mem::take(&mut *HEARD.lock().unwrap()),
        [
            "initialized tasks:rows:1 id=1",
            "initialized tasks:rows:2 id=2",
            "initialized tasks:rows:3 id=3",
        ]
    );

    tester
        .fire_with("tasks", "action", &[("action", "done"), ("key", "1")])
        .await;
    assert_eq!(
        std::mem::take(&mut *HEARD.lock().unwrap()),
        ["removed tasks:rows:1 id=1", "initialized tasks:rows:4 id=4"]
    );
}
