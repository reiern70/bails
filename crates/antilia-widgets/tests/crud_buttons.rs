//! A button among the fields of a CRUD panel's form (#1836): one that keeps the input or skips the checks runs its
//! handler on the record and leaves the dialog open; one that has the form take the input saves the record too.

use antilia_widgets::crud::{Columns, Crud, CrudState};
use antilia_widgets::table::{Column, TableData};
use antilia_widgets::{WidgetTextsExt, WidgetsExt, fields};
use bails::data::{Identifiable, InRequest, MemoryCrud};
use bails::form::FormTextsExt;
use bails::table::TableTextsExt;
use bails::{
    App, Button, Component, ComponentExt, Container, DataPage, InState, Label, Loaded, Mode, PageContext, Result,
    TextField, Texts, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Server {
    id: u64,
    name: String,
    lines: u32,
}

impl Identifiable for Server {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

const SERVERS: InRequest<MemoryCrud<Server>> = InRequest::new();

#[template("templates/crud_lines.html")]
struct RackView;

#[derive(Default, Serialize, Deserialize)]
struct Rack {
    servers: CrudState<Server>,
}

struct Shown {
    servers: TableData<Server>,
}

type View = Loaded<Rack, Shown>;

struct RackPage;

impl DataPage for RackPage {
    type Params = ();
    type State = Rack;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Rack> {
        Ok(Rack::default())
    }

    async fn load(rack: &Rack, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            servers: rack.servers.rows(&SERVERS, 10, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let lines = |change: fn(u32) -> u32| {
            Button::new(move |server: &mut Server, cx| {
                server.lines = change(server.lines);
                let lines = cx.path().parent().and_then(|fields| fields.child("lines").ok());
                cx.add_path(lines.expect("the lines are next to the button").as_str());
            })
        };
        Box::new(RackView {
            servers: Crud::new(SERVERS, InState(lens!(Rack => servers)), |page: &View| {
                &page.data().servers
            })
            .rows_per_page(10)
            .with_children(rack_view::Servers {
                columns: Columns::new(rack_view::servers::Columns {
                    name: Column::new(fields!(Server: name)),
                }),
                form: Container::new(rack_view::servers::Form {
                    name: TextField::new(lens!(Server => name)).required(),
                    lines: Label::new(lens!(Server => lines)).with_markup_id(),
                    add: lines(|lines| lines + 1).keep_input(),
                    clear: lines(|_| 0).skip_validation(),
                    double: lines(|lines| lines * 2),
                }),
            }),
        })
    }
}

/// A tester with the dialog «New» open, and the servers.
async fn rack() -> (Tester, MemoryCrud<Server>) {
    let texts = Texts::builder()
        .add("en", "name = Name\nservers-edit-form-fields-name-label = Name\n")
        .form_texts(&["en"])
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<RackPage>("/rack")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let store = MemoryCrud::builder(|server: &mut Server, id| server.id = id)
        .filter(|server: &Server, text: &String| server.name.contains(text.as_str()))
        .build();
    let mut tester = Tester::new(app).with_extension(store.clone());
    tester.start::<RackPage>(()).await;
    tester.click("servers:toolbar:new").await;
    (tester, store)
}

/// Whether the dialog that edits is open.
fn is_open(tester: &Tester) -> bool {
    let dialog = tester.element("servers:edit").expect("the dialog is there");
    dialog.attribute("data-close-label").is_some()
}

#[tokio::test]
async fn a_button_that_keeps_the_input_or_skips_the_checks_leaves_the_dialog_open_and_saves_nothing() {
    for javascript in [true, false] {
        let (mut tester, store) = rack().await;
        tester.set_javascript(javascript);
        for (button, lines) in [("add", "1"), ("add", "2"), ("clear", "0"), ("add", "1")] {
            tester
                .form("servers:edit:form")
                .fill("fields:name", "Web")
                .submit_with(&format!("fields:{button}"))
                .await;
            assert!(is_open(&tester), "{button}");
            assert!(store.all().is_empty(), "{button} saves nothing");
            tester.assert_text("servers:edit:form:fields:lines", lines);
        }
        tester
            .form("servers:edit:form")
            .fill("fields:name", "Web")
            .submit_with("save")
            .await;
        assert!(!is_open(&tester));
        assert_eq!(
            store.all()[0].record,
            Server {
                id: 1,
                name: "Web".to_owned(),
                lines: 1
            }
        );
    }
}

#[tokio::test]
async fn a_button_that_has_the_form_take_the_input_saves_the_record_its_handler_changed() {
    let (mut tester, store) = rack().await;
    tester.form("servers:edit:form").submit_with("fields:add").await;
    tester.form("servers:edit:form").submit_with("fields:double").await;
    assert!(is_open(&tester), "without a name nothing is taken");
    tester
        .form("servers:edit:form")
        .fill("fields:name", "Web")
        .submit_with("fields:double")
        .await;
    assert!(!is_open(&tester));
    assert_eq!(store.all()[0].record.lines, 2);
}
