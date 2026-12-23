//! The style sheets a widget's own `look` brings (#317): each widget the server renders with a `look` builder asks the
//! page for the sheets that bridge the look its model gives, as a component in a look does (`LookExt::look`), and for
//! none in Antilia's look or without one of its own. The rules of those sheets are under the look's class, which each
//! writes on its element with the look's name (#1502).

use antilia_widgets::crud::{Columns, Crud, CrudState};
use antilia_widgets::infinite_list::InfiniteList;
use antilia_widgets::table::{AntiliaTable, Column, TableData, TableState};
use antilia_widgets::wizard::WizardState;
use antilia_widgets::{
    Aspect, Desktop, DesktopState, DesktopWindow, Dialog, DialogState, Look, Menu, MenuItem, Notifications, Tabs,
    WidgetTextsExt, WidgetsExt, Wizard, fields, look::LOOK_ATTRIBUTE,
};
use bails::data::{Identifiable, InRequest, MemoryCrud};
use bails::table::TableTextsExt;
use bails::{
    App, Component, Container, DataPage, InState, Keyed, Link, Loaded, Mode, PageContext, Result, TextField, Texts,
    lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

/// The widgets with a `look` builder, by their ids on the page.
const WIDGETS: [&str; 9] = [
    "notifications",
    "tabs",
    "menu",
    "dialog",
    "crud",
    "wizard",
    "desktop",
    "table",
    "list",
];

const TEXTS: &str = "
one = One
home = Home
notes = Notes
name = Name
first = First
";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Product {
    id: u64,
    name: String,
}

impl Identifiable for Product {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

/// A row of the table and of the list, which are not the CRUD panel's.
#[derive(Clone, Serialize)]
struct Entry {
    id: u64,
    name: String,
}

impl Keyed for Entry {
    type Key = u64;

    fn key(&self) -> u64 {
        self.id
    }
}

const PRODUCTS: InRequest<MemoryCrud<Product>> = InRequest::new();

#[template("templates/look_styles.html")]
struct LooksView;

/// Which widget is in the look `look`, the others in Antilia's.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Styled {
    widget: String,
    look: Look,
}

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    styled: Styled,
    tab: String,
    dialog: DialogState,
    products: CrudState<Product>,
    wizard: WizardState,
    desktop: DesktopState,
    table: TableState<String>,
    list: TableState<String>,
}

struct Data {
    products: TableData<Product>,
    entries: TableData<Entry>,
}

type View = Loaded<Shown, Data>;

/// The look of the widget `widget`, from the page's state.
fn look_of(widget: &'static str) -> impl Fn(&View) -> Look + Send + Sync + 'static {
    move |page: &View| {
        if page.styled.widget == widget {
            page.styled.look
        } else {
            Look::ANTILIA
        }
    }
}

struct LooksPage;

impl DataPage for LooksPage {
    type Params = Styled;
    type State = Shown;
    type Data = Data;

    async fn init(styled: Styled, _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            styled,
            ..Shown::default()
        })
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        let entry = Entry {
            id: 1,
            name: "Pen".to_owned(),
        };
        Ok(Data {
            products: shown.products.rows(&PRODUCTS, 25, cx).await?,
            entries: TableData::new(vec![entry], 1, 0, 10),
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(LooksView {
            notifications: Notifications::new().look(look_of("notifications")),
            tabs: Tabs::new("tabs", InState(lens!(Shown => tab)))
                .look(look_of("tabs"))
                .with_children(looks_view::Tabs {
                    one: Container::empty(),
                }),
            menu: Menu::new().look(look_of("menu")).item(MenuItem::link("home", "/looks")),
            dialog: Dialog::new(InState(lens!(Shown => dialog))).look(look_of("dialog")),
            crud: Crud::new(PRODUCTS, InState(lens!(Shown => products)), |page: &View| {
                &page.data().products
            })
            .look(look_of("crud"))
            .with_children(looks_view::Crud {
                columns: Columns::new(looks_view::crud::Columns {
                    name: Column::new(fields!(Product: name)),
                }),
                form: Container::new(looks_view::crud::Form {
                    name: TextField::new(lens!(Product => name)),
                }),
            }),
            wizard: Wizard::new(InState(lens!(Shown => wizard)))
                .look(look_of("wizard"))
                .with_children(looks_view::Wizard {
                    first: Container::empty(),
                }),
            desktop: Desktop::new(InState(lens!(Shown => desktop)))
                .look(look_of("desktop"))
                .window(DesktopWindow::new("notes"))
                .with_children(looks_view::Desktop {
                    notes: Container::empty(),
                }),
            table: AntiliaTable::new(InState(lens!(Shown => table)), |page: &View| &page.data().entries)
                .look(look_of("table"))
                .columns(looks_view::Table {
                    name: Column::new(fields!(Entry: name)),
                }),
            list: InfiniteList::new(InState(lens!(Shown => list)), |page: &View| &page.data().entries)
                .look(look_of("list")),
            restyle: Link::new(|page: &mut View, cx| {
                page.styled.look = Look::DAISYUI;
                let widget = page.styled.widget.clone();
                cx.add(widget.as_str());
            }),
        })
    }
}

/// The page whose widget `widget` alone is in `look`, the others in Antilia's.
async fn shown(widget: &str, look: Look) -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<LooksPage>("/looks")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let store = MemoryCrud::builder(|product: &mut Product, id| product.id = id)
        .filter(|product: &Product, text: &String| product.name.contains(text.as_str()))
        .build();
    let mut tester = Tester::new(app).with_extension(store);
    tester
        .start::<LooksPage>(Styled {
            widget: widget.to_owned(),
            look,
        })
        .await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The style sheets `tester`'s page asks for, of those that bridge a look to the widgets.
fn bridges(tester: &Tester) -> Vec<String> {
    let all: Vec<&str> = [Look::BOOTSTRAP, Look::DAISYUI]
        .iter()
        .flat_map(Look::styles)
        .map(|style| style.url())
        .collect();
    tester
        .head()
        .into_iter()
        .map(|item| item.url.to_string())
        .filter(|url| all.contains(&url.as_str()))
        .collect()
}

/// The URLs of the style sheets that bridge `look`.
fn styles(look: Look) -> Vec<String> {
    look.styles().iter().map(|style| style.url().to_owned()).collect()
}

/// Checks that the page asks for the sheets of the look of its widget `widget` alone, and for no other look's.
async fn brings_its_looks_styles(widget: &str) {
    for look in [
        Look::BOOTSTRAP,
        Look::DAISYUI,
        Look::DAISYUI.with(Aspect::Color, Look::BOOTSTRAP),
    ] {
        let tester = shown(widget, look).await;
        assert_eq!(bridges(&tester), styles(look), "{widget} in {look:?}");
    }
}

#[tokio::test]
async fn in_antilias_look_the_widgets_bring_no_other_looks_styles() {
    let tester = shown("", Look::ANTILIA).await;
    assert_eq!(bridges(&tester), Vec::<String>::new());
}

#[tokio::test]
async fn notifications_bring_the_styles_of_their_look() {
    brings_its_looks_styles("notifications").await;
}

#[tokio::test]
async fn tabs_bring_the_styles_of_their_look() {
    brings_its_looks_styles("tabs").await;
}

#[tokio::test]
async fn a_menu_brings_the_styles_of_its_look() {
    brings_its_looks_styles("menu").await;
}

#[tokio::test]
async fn a_dialog_brings_the_styles_of_its_look() {
    brings_its_looks_styles("dialog").await;
}

#[tokio::test]
async fn a_crud_panel_brings_the_styles_of_its_look() {
    brings_its_looks_styles("crud").await;
}

#[tokio::test]
async fn a_wizard_brings_the_styles_of_its_look() {
    brings_its_looks_styles("wizard").await;
}

#[tokio::test]
async fn a_desktop_brings_the_styles_of_its_look() {
    brings_its_looks_styles("desktop").await;
}

#[tokio::test]
async fn a_table_brings_the_styles_of_its_look() {
    brings_its_looks_styles("table").await;
}

#[tokio::test]
async fn an_infinite_list_brings_the_styles_of_its_look() {
    brings_its_looks_styles("list").await;
}

/// Checks that the element of the widget `widget` is in `look`, and in no other: its classes and its name.
#[track_caller]
fn assert_marked(tester: &Tester, widget: &str, look: Look) {
    let element = tester.element(widget).unwrap_or_else(|| panic!("no {widget}"));
    assert_eq!(
        element.attribute(LOOK_ATTRIBUTE),
        Some(look.name().as_str()),
        "{widget}"
    );
    let classes: Vec<&str> = element
        .attribute("class")
        .unwrap_or_default()
        .split_whitespace()
        .filter(|class| class.starts_with("antilia-look-"))
        .collect();
    assert_eq!(classes.join(" "), look.element_classes(), "{widget}");
}

#[tokio::test]
async fn each_widget_writes_its_own_look_on_its_element() {
    for widget in WIDGETS {
        for look in [Look::BOOTSTRAP, Look::DAISYUI.with(Aspect::Color, Look::BOOTSTRAP)] {
            let tester = shown(widget, look).await;
            for other in WIDGETS {
                assert_marked(&tester, other, if other == widget { look } else { Look::ANTILIA });
            }
        }
    }
}

#[tokio::test]
async fn an_ajax_update_that_changes_a_widgets_look_writes_the_new_one_on_its_element() {
    for widget in WIDGETS {
        let mut tester = shown(widget, Look::BOOTSTRAP).await;
        tester.click("restyle").await;
        assert_marked(&tester, widget, Look::DAISYUI);
    }
}

#[tokio::test]
async fn an_ajax_update_that_changes_a_widgets_look_brings_the_styles_of_the_new_one() {
    for widget in WIDGETS {
        let mut tester = shown(widget, Look::ANTILIA).await;
        assert_eq!(bridges(&tester), Vec::<String>::new(), "{widget} before");
        tester.click("restyle").await;
        tester.assert_status(StatusCode::OK).assert_updated(widget);
        assert_eq!(bridges(&tester), styles(Look::DAISYUI), "{widget} after");
    }
}

#[tokio::test]
async fn the_styles_of_the_look_come_before_the_widgets_own() {
    let tester = shown("menu", Look::DAISYUI).await;
    let head: Vec<String> = tester.head().into_iter().map(|item| item.url.to_string()).collect();
    let at = |start: &str| {
        head.iter()
            .position(|url| url.starts_with(start))
            .unwrap_or_else(|| panic!("no {start} in {head:?}"))
    };
    let bridge = head.iter().position(|url| *url == styles(Look::DAISYUI)[0]).unwrap();
    assert!(bridge < at("/_bails/widgets/menu-"), "{head:?}");
}
