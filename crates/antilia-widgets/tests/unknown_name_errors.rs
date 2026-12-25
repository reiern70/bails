//! A validator of a step the wizard has not, a question about an action the table does not handle, and an action the
//! table has not left out of a row or disabled on it, fail the page (#1732): it would otherwise run without the check,
//! the question or the refusal. The names that are only logged are in `unknown_names.rs`.

use antilia_widgets::fields;
use antilia_widgets::table::{AntiliaTable, Column, Confirmation, Reading, RowActions, TableData, TableState};
use antilia_widgets::wizard::WizardState;
use antilia_widgets::{WidgetTextsExt, WidgetsExt, Wizard};
use bails::data::MemoryCrud;
use bails::table::TableTextsExt;
use bails::{
    App, Component, ComponentExt, Container, DataPage, InState, Keyed, Loaded, Mode, PageContext, Result, Texts, lens,
    template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Task {
    id: u64,
    done: bool,
}

impl Keyed for Task {
    type Key = u64;

    fn key(&self) -> u64 {
        self.id
    }
}

#[template("templates/unknown_name_errors.html")]
struct NamesView;

/// The name each call gives.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Names {
    validator: String,
    confirm: String,
    hide: String,
    disable: String,
}

impl Default for Names {
    fn default() -> Self {
        Self {
            validator: "hidden".to_owned(),
            confirm: "drop".to_owned(),
            hide: "open".to_owned(),
            disable: "drop".to_owned(),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Shown {
    names: Names,
    wizard: WizardState,
    tasks: TableState<String>,
}

struct Data {
    tasks: TableData<Task>,
}

type View = Loaded<Shown, Data>;

struct NamesPage;

impl DataPage for NamesPage {
    type Params = Names;
    type State = Shown;
    type Data = Data;

    async fn init(names: Names, _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            names,
            wizard: WizardState::default(),
            tasks: TableState::default(),
        })
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        let tasks = MemoryCrud::builder(|task: &mut Task, id| task.id = id)
            .record(Task::default())
            .build();
        Ok(Data {
            tasks: Reading::new().load(&tasks, &shown.tasks, cx).await?,
        })
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        let names = page.names.clone();
        Box::new(NamesView {
            wizard: Wizard::new(InState(lens!(Shown => wizard)))
                .validator(names.validator, |_: &View| Ok(()))
                .with_children(names_view::Wizard {
                    who: Container::empty(),
                    hidden: Container::empty().visible_when(|_: &View| false),
                }),
            tasks: AntiliaTable::new(InState(lens!(Shown => tasks)), |page: &View| &page.data().tasks)
                .columns(names_view::Tasks {
                    number: Column::new(fields!(Task: id)),
                    done: Column::new(fields!(Task: done)).hidden(),
                })
                .action("drop", |_: &mut View, _: &Task, _| {})
                .confirm(names.confirm, Confirmation::new("drop", "drop"))
                .row_actions(move |_: &Task| {
                    RowActions::new()
                        .hide(names.hide.clone())
                        .disable(names.disable.clone(), "")
                }),
        })
    }
}

async fn page(names: Names) -> Tester {
    let texts = Texts::builder()
        .add("en", "who = Who\ndone = Done\nnumber = Number\ndrop = Drop\n")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<NamesPage>("/names")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<NamesPage>(names).await;
    tester
}

#[tokio::test]
async fn names_of_a_hidden_step_and_a_hidden_column_s_actions_show_the_page() {
    page(Names::default()).await.assert_status(StatusCode::OK);
}

#[tokio::test]
async fn a_name_that_would_leave_out_a_check_a_question_or_a_refusal_fails_the_page() {
    let own = Names::default;
    for (names, said) in [
        (
            Names {
                validator: "whom".to_owned(),
                ..own()
            },
            "`validator` names `whom`, but the wizard has no such step",
        ),
        (
            // One the table shows but does not handle: its question is never asked.
            Names {
                confirm: "open".to_owned(),
                ..own()
            },
            "`confirm` names `open`, but no `action` of the table has a handler for it",
        ),
        (
            Names {
                hide: "opne".to_owned(),
                ..own()
            },
            "`hide` names `opne`, but the table has no such action",
        ),
        (
            Names {
                disable: "drpo".to_owned(),
                ..own()
            },
            "`disable` names `drpo`, but the table has no such action",
        ),
    ] {
        let tester = page(names).await;
        tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
        for part in [said, "unknown_name_errors.html"] {
            assert!(tester.html().contains(part), "{part} in {}", tester.html());
        }
    }
}
