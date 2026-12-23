//! The hooks and behaviors of the fields in the CRUD panel's dialog (#1520): they run with the record the dialog
//! edits, as in a plain form, and their removal is heard as the dialog closes. So do those of the fields as a whole
//! (#1534).

use std::cell::RefCell;

use antilia_widgets::crud::{Columns, Crud, CrudState, EDIT_ACTION, Fields};
use antilia_widgets::table::{ACTION_EVENT, Column, TableData};
use antilia_widgets::{WidgetTextsExt, WidgetsExt, fields};
use bails::behavior::Behavior;
use bails::configure::Configure;
use bails::data::{Identifiable, InRequest, MemoryCrud};
use bails::hooks::{EachRow, HookContext, KeptRow, Presence, RowPresence};
use bails::load::{Load, Loader};
use bails::table::TableTextsExt;
use bails::{
    Answer, App, Component, ComponentExt, Container, DataPage, InState, Label, Loaded, Markup, Mode, PageContext,
    RenderContext, Result, TextField, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

thread_local! {
    /// What the hooks heard: each test runs its page on its own thread.
    static HEARD: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn hear(what: String) {
    HEARD.with_borrow_mut(|heard| heard.push(what));
}

/// What was heard since the last call.
fn heard() -> Vec<String> {
    HEARD.take()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Member {
    id: u64,
    name: String,
    secret: String,
}

impl Identifiable for Member {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

const MEMBERS: InRequest<MemoryCrud<Member>> = InRequest::new();

#[template("templates/crud_hooks.html")]
struct HooksView;

#[derive(Default, Serialize, Deserialize)]
struct Club {
    members: CrudState<Member>,
}

struct Shown {
    members: TableData<Member>,
}

type View = Loaded<Club, Shown>;

/// Tells each of its hooks, with the record's name.
struct Told;

impl Behavior<Member> for Told {
    fn before_render(&self, member: &Member, _cx: &mut RenderContext<'_>) {
        hear(format!("before {}", member.name));
    }

    fn after_render(&self, member: &Member, _cx: &mut RenderContext<'_>) {
        hear(format!("after {}", member.name));
    }

    fn hears_removal(&self) -> bool {
        true
    }

    fn on_remove(&self, member: &Member, cx: &mut HookContext<'_>) {
        hear(format!("removed {} at {}", member.name, cx.path()));
    }
}

/// Hides its field of every member but Bob.
struct OnlyOfBob;

impl Behavior<Member> for OnlyOfBob {
    fn on_configure(&self, member: &Member, configure: &mut Configure) {
        configure.set_visible(member.name == "Bob");
    }
}

#[derive(Clone)]
struct Greeting;

impl Loader<Member> for Greeting {
    type Key = String;
    type Value = String;

    fn key(&self, member: &Member) -> String {
        member.name.clone()
    }

    async fn load(&self, name: &String, _cx: &PageContext<'_>) -> Result<String> {
        Ok(format!("Hello {name}"))
    }
}

/// Hears the presence of one row, the member's id.
struct Tags;

impl Component<Member> for Tags {
    fn render(&self, _markup: &Markup, _member: &Member, _cx: &mut RenderContext<'_>) -> Result<()> {
        Ok(())
    }

    fn hears_presence(&self) -> bool {
        true
    }

    fn row_presence(&self) -> Option<&dyn RowPresence<Member>> {
        Some(self)
    }
}

impl RowPresence<Member> for Tags {
    fn each_row(&self, member: &Member, row: &mut EachRow<'_>) -> Result<()> {
        row(&member.id.to_string(), Vec::new())
    }

    fn presence(&self, member: &Member, row: &KeptRow, presence: Presence, _cx: &mut HookContext<'_>) {
        hear(format!("row {} of {} {presence:?}", row.key(), member.name));
    }
}

struct ClubPage;

impl DataPage for ClubPage {
    type Params = ();
    type State = Club;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Club> {
        Ok(Club::default())
    }

    async fn load(club: &Club, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            members: club.members.rows(&MEMBERS, 25, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(HooksView {
            members: Crud::new(MEMBERS, InState(lens!(Club => members)), |page: &View| {
                &page.data().members
            })
            .with_children(hooks_view::Members {
                columns: Columns::new(hooks_view::members::Columns {
                    name: Column::new(fields!(Member: name)),
                }),
                form: Container::new(hooks_view::members::Form {
                    name: TextField::new(lens!(Member => name))
                        .with_behavior(Told)
                        .on_initialize(|member: &Member, _| hear(format!("initialized {}", member.name)))
                        .on_readded(|member: &Member, _| hear(format!("readded {}", member.name))),
                    secret: TextField::new(lens!(Member => secret)).with_behavior(OnlyOfBob),
                    greeting: Label::new(Load::new(Greeting, String::clone)).loads(Greeting),
                    tags: Tags,
                }),
            }),
        })
    }
}

/// The page whose hooks, behaviors, handler and loader are on the fields' panel itself (#1534).
struct PanelPage;

impl DataPage for PanelPage {
    type Params = ();
    type State = Club;
    type Data = Shown;

    async fn init(params: (), cx: &PageContext<'_>) -> Result<Club> {
        ClubPage::init(params, cx).await
    }

    async fn load(club: &Club, cx: &PageContext<'_>) -> Result<Shown> {
        ClubPage::load(club, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let panel = Container::new(hooks_view::members::Form {
            name: TextField::new(lens!(Member => name)),
            secret: TextField::new(lens!(Member => secret)),
            greeting: Label::new(Load::new(Greeting, String::clone)),
            tags: Tags,
        })
        .with_behavior(Told)
        .on_initialize(|member: &Member, _| hear(format!("initialized {}", member.name)))
        .visible_when(|member: &Member| member.name != "Bob")
        .enabled_when(|member: &Member| member.name != "Cid")
        .loads(Greeting)
        .on("greet", |member: &mut Member, _| {
            hear(format!("greeted {}", member.name));
        })
        .with_resource("secret", |_, member: &mut Member, _| {
            Ok(Answer::text(format!("Secret of {}", member.name)))
        });
        Box::new(HooksView {
            members: Crud::new(MEMBERS, InState(lens!(Club => members)), |page: &View| {
                &page.data().members
            })
            .with_children(hooks_view::Members {
                columns: Columns::new(hooks_view::members::Columns {
                    name: Column::new(fields!(Member: name)),
                }),
                form: Fields::new(panel),
            }),
        })
    }
}

async fn club() -> Tester {
    opened::<ClubPage>().await
}

async fn opened<P: DataPage<Params = ()>>() -> Tester {
    let texts = Texts::builder()
        .add("en", "name = Name")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<P>("/club")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let member = |id, name: &str| Member {
        id,
        name: name.to_owned(),
        secret: String::new(),
    };
    let store = MemoryCrud::builder(|member: &mut Member, id| member.id = id)
        .filter(|member: &Member, text: &String| member.name.contains(text.as_str()))
        .records([member(1, "Ana"), member(2, "Bob"), member(3, "Cid")])
        .build();
    let mut tester = Tester::new(app).with_extension(store);
    tester.start::<P>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

async fn edit(tester: &mut Tester, key: &str) {
    tester
        .fire_with("members:table", ACTION_EVENT, &[("action", EDIT_ACTION), ("key", key)])
        .await;
    tester.assert_status(StatusCode::OK);
}

const PANEL: &str = "members:edit:form:fields";
const NAME: &str = "members:edit:form:fields:name";

/// How often each of `heard` was, whatever their order.
fn times(heard: &[String], what: &str) -> usize {
    heard.iter().filter(|one| *one == what).count()
}

#[tokio::test]
async fn the_hooks_of_a_field_run_with_the_record_the_dialog_edits() {
    let mut tester = club().await;
    assert_eq!(heard(), [""; 0], "no record is edited");

    edit(&mut tester, "1").await;
    let opened = heard();
    for what in ["initialized Ana", "before Ana", "after Ana", "row 1 of Ana Initialized"] {
        assert_eq!(times(&opened, what), 1, "{what}: {opened:?}");
    }

    tester.click("members:edit:form:cancel").await;
    let closed = heard();
    let removed = format!("removed Ana at {NAME}");
    for what in [removed.as_str(), "row 1 of Ana Removed"] {
        assert_eq!(times(&closed, what), 1, "{what}: {closed:?}");
    }

    edit(&mut tester, "2").await;
    let opened = heard();
    assert_eq!(times(&opened, "readded Bob"), 1, "{opened:?}");
}

#[tokio::test]
async fn a_save_that_closes_the_dialog_removes_its_fields() {
    let mut tester = club().await;
    edit(&mut tester, "1").await;
    heard();
    tester
        .form("members:edit:form")
        .fill("fields:name", "Ann")
        .submit_with("save")
        .await;
    let saved = heard();
    assert_eq!(times(&saved, &format!("removed Ana at {NAME}")), 1, "{saved:?}");
}

#[tokio::test]
async fn a_field_s_configure_step_and_loader_see_the_record() {
    let mut tester = club().await;
    edit(&mut tester, "1").await;
    tester
        .assert_text("members:edit:form:fields:greeting", "Hello Ana")
        .assert_invisible("members:edit:form:fields:secret");
    tester.click("members:edit:form:cancel").await;
    edit(&mut tester, "2").await;
    tester
        .assert_text("members:edit:form:fields:greeting", "Hello Bob")
        .assert_visible("members:edit:form:fields:secret");
}

#[tokio::test]
async fn the_hooks_loader_and_handler_of_the_fields_as_a_whole_run_with_the_record() {
    let mut tester = opened::<PanelPage>().await;
    assert_eq!(heard(), [""; 0], "no record is edited");

    edit(&mut tester, "1").await;
    let opened = heard();
    for what in ["initialized Ana", "before Ana", "after Ana"] {
        assert_eq!(times(&opened, what), 1, "{what}: {opened:?}");
    }
    tester
        .assert_text("members:edit:form:fields:greeting", "Hello Ana")
        .assert_enabled(NAME);

    tester.fire(PANEL, "greet").await;
    tester.assert_status(StatusCode::OK);
    let greeted = heard();
    assert_eq!(times(&greeted, "greeted Ana"), 1, "{greeted:?}");

    let secret = tester.post_component_resource(PANEL, "secret").send().await;
    assert_eq!(secret.text(), "Secret of Ana");

    tester.click("members:edit:form:cancel").await;
    let closed = heard();
    assert_eq!(times(&closed, &format!("removed Ana at {PANEL}")), 1, "{closed:?}");
}

#[tokio::test]
async fn the_fields_as_a_whole_are_hidden_and_disabled_by_the_record() {
    let mut tester = opened::<PanelPage>().await;
    edit(&mut tester, "2").await;
    tester.assert_visible("members:edit:form:save").assert_invisible(PANEL);
    tester.click("members:edit:form:cancel").await;

    edit(&mut tester, "3").await;
    tester.assert_visible(PANEL).assert_disabled(NAME);
}
