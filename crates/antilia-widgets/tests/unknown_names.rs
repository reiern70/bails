//! A name a widget's second call gives that means nothing, a typo or one changed in one place alone (#1707), is logged
//! as a warning, once; one of a step, a tab or an action that is hidden is not. The only test of its binary: it logs
//! for the whole process.

use std::fmt;
use std::sync::{Arc, Mutex};

use antilia_widgets::fields;
use antilia_widgets::table::{AntiliaTable, Column, Confirmation, Reading, RowActions, TableData, TableState};
use antilia_widgets::tabs::Loading;
use antilia_widgets::wizard::{OwnButton, WizardButton, WizardState};
use antilia_widgets::{Desktop, DesktopState, DesktopWindow, Tabs, WidgetTextsExt, WidgetsExt, Wizard};
use bails::data::MemoryCrud;
use bails::form::ValidationError;
use bails::table::TableTextsExt;
use bails::{
    App, Component, ComponentExt, Constant, Container, DataPage, InState, Keyed, Label, Loaded, Mode, PageContext,
    Result, Texts, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Metadata, span};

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

#[template("templates/unknown_names.html")]
struct NamesView;

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    wizard: WizardState,
    tab: String,
    desktop: DesktopState,
    tasks: TableState<String>,
}

struct Data {
    tasks: TableData<Task>,
}

type View = Loaded<Shown, Data>;

struct NamesPage;

impl DataPage for NamesPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        let tasks = MemoryCrud::builder(|task: &mut Task, id| task.id = id)
            .record(Task::default())
            .build();
        Ok(Data {
            tasks: Reading::new().load(&tasks, &shown.tasks, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let fails = |_: &View| Err::<(), _>(ValidationError::new("never"));
        Box::new(NamesView {
            wizard: Wizard::new(InState(lens!(Shown => wizard)))
                .validator("hidden", fails)
                .validator("whom", fails)
                .show_when("whose", WizardButton::Finish, |_: &View| true)
                .button("whither", OwnButton::new("look", |_: &mut View, _| {}))
                .with_children(names_view::Wizard {
                    who: Container::empty(),
                    hidden: Container::empty().visible_when(|_: &View| false),
                }),
            tabs: Tabs::new("tab", InState(lens!(Shown => tab)))
                .loading("gone", Loading::EachTime)
                .loading("leter", Loading::EachTime)
                .with_children(names_view::Tabs {
                    letter: Container::empty(),
                    gone: Container::empty().visible_when(|_: &View| false),
                }),
            desktop: Desktop::new(InState(lens!(Shown => desktop)))
                .window(DesktopWindow::new("notes"))
                .window(DesktopWindow::new("nots"))
                .kind(DesktopWindow::new("a note"))
                .with_children(names_view::Desktop {
                    notes: Container::empty(),
                }),
            tasks: AntiliaTable::new(InState(lens!(Shown => tasks)), |page: &View| &page.data().tasks)
                .columns(names_view::Tasks {
                    done: Column::new(fields!(Task: done)).hidden(),
                    number: Column::new(fields!(Task: id)),
                })
                .action("drop", |_: &mut View, _: &Task, _| {})
                .confirm("drop", Confirmation::new("drop", "drop"))
                .confirm("dorp", Confirmation::new("drop", "drop"))
                .row_actions(|_: &Task| RowActions::new().hide("open").hide("opne").disable("drpo", ""))
                .component_cells("nubmer", |_: &Task| Label::new(Constant("1"))),
        })
    }
}

/// The warnings of Antilia Widgets.
#[derive(Clone, Default)]
struct Warnings(Arc<Mutex<Vec<String>>>);

struct Message<'a>(&'a mut String);

impl Visit for Message<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            *self.0 = format!("{value:?}");
        }
    }
}

impl tracing::Subscriber for Warnings {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        *metadata.level() == Level::WARN && metadata.target().starts_with("antilia_widgets")
    }

    fn new_span(&self, _span: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _span: &span::Id, _values: &span::Record<'_>) {}

    fn record_follows_from(&self, _span: &span::Id, _follows: &span::Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut message = String::new();
        event.record(&mut Message(&mut message));
        self.0.lock().unwrap().push(message);
    }

    fn enter(&self, _span: &span::Id) {}

    fn exit(&self, _span: &span::Id) {}
}

#[tokio::test]
async fn a_name_that_means_nothing_to_the_widget_is_logged_once() {
    let warnings = Warnings::default();
    tracing::subscriber::set_global_default(warnings.clone()).expect("the only subscriber");
    let texts = Texts::builder()
        .add(
            "en",
            "who = Who\nletter = Letter\nnotes = Notes\ndone = Done\nnumber = Number\ndrop = Drop\nlook = Look\n",
        )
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
    tester.start::<NamesPage>(()).await;
    tester.start::<NamesPage>(()).await;

    let logged = warnings.0.lock().unwrap();
    let mut named: Vec<&str> = logged
        .iter()
        .map(|message| message.split(", but").next().unwrap_or_default())
        .collect();
    named.sort_unstable();
    assert_eq!(
        named,
        [
            "`button` names `whither`",
            "`component_cells` names `nubmer`",
            "`confirm` names `dorp`",
            "`disable` names `drpo`",
            "`hide` names `opne`",
            "`kind` names `a note`",
            "`loading` names `leter`",
            "`show_when` names `whose`",
            "`validator` names `whom`",
            "`window` names `nots`",
        ],
        "{logged:#?}"
    );
    assert!(
        logged.iter().any(|message| message.contains("unknown_names.html")),
        "the template is named: {logged:#?}"
    );
}
