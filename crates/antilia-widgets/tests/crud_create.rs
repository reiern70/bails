//! A CRUD panel that only creates (#536): its dialog alone, opened by a `Create` of its records' type announced from
//! anywhere on the page, which announces the record it added; with the client and without.

use antilia_widgets::crud::{Changed, Create, Crud, CrudState};
use antilia_widgets::table::{TOP_CALL, TableData};
use antilia_widgets::{Notifications, WidgetTextsExt, WidgetsExt};
use bails::data::{Identifiable, InRequest, MemoryCrud};
use bails::table::TableTextsExt;
use bails::{
    App, Component, ComponentExt, Container, DataPage, EventContext, InState, Label, Link, Loaded, Mode, PageContext,
    Result, TextField, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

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

const PRODUCTS: InRequest<MemoryCrud<Product>> = InRequest::new();

#[template("templates/crud_create.html")]
struct CreateView;

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    creator: CrudState<Product>,
    added: String,
}

struct Shown {
    products: TableData<Product>,
}

type View = Loaded<Shop, Shown>;

struct CreatePage;

impl DataPage for CreatePage {
    type Params = ();
    type State = Shop;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    async fn load(_shop: &Shop, _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            products: TableData::default(),
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(CreateView {
            notifications: Notifications::new(),
            added: Label::new(|page: &View| page.added.clone())
                .with_markup_id()
                .on_announce(|changed: &Changed<Product>, page: &mut View, cx| {
                    if let Changed::Added { key, record } = changed {
                        page.added = format!("{key} {}", record.name);
                        cx.add(cx.path().clone());
                    }
                }),
            ask: Link::new(|_: &mut View, cx: &mut EventContext<'_>| cx.announce(Create::<Product>::new())),
            creator: Crud::new(PRODUCTS, InState(lens!(Shop => creator)), |page: &View| {
                &page.data().products
            })
            .creates_only()
            .with_children(create_view::Creator {
                form: Container::new(create_view::creator::Form {
                    name: TextField::new(lens!(Product => name)).required(),
                }),
            }),
        })
    }
}

fn app() -> App {
    let texts = Texts::builder()
        .add("en", "name = Name\n")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<CreatePage>("/create")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build()
}

fn is_open(tester: &Tester, path: &str) -> bool {
    let element = tester.element(path).unwrap_or_else(|| panic!("no element at {path}"));
    element.attribute("data-close-label").is_some()
}

async fn page(javascript: bool) -> (Tester, MemoryCrud<Product>) {
    let store = MemoryCrud::builder(|product: &mut Product, id| product.id = id).build();
    let mut tester = Tester::new(app()).with_extension(store.clone());
    tester.set_javascript(javascript);
    tester.start::<CreatePage>(()).await;
    tester.assert_status(StatusCode::OK);
    (tester, store)
}

async fn creates(javascript: bool) {
    let (mut tester, store) = page(javascript).await;
    assert!(!is_open(&tester, "creator:edit"));
    assert!(tester.element("creator:toolbar").is_none(), "no toolbar");
    assert!(tester.element("creator:table").is_none(), "no table");
    assert!(tester.element("creator:delete").is_none(), "no question");

    tester.click("ask").await;
    assert!(is_open(&tester, "creator:edit"));
    tester.assert_text("creator:edit:title", "New record");

    tester
        .form("creator:edit:form")
        .fill("fields:name", "Lamp")
        .submit_with("save")
        .await;
    assert!(!is_open(&tester, "creator:edit"));
    let names: Vec<String> = store.all().into_iter().map(|product| product.record.name).collect();
    assert_eq!(names, ["Lamp"]);
    tester.assert_text("added", "1 Lamp");
    assert!(
        tester.calls().iter().all(|call| call.name != TOP_CALL),
        "no table to load again"
    );
}

#[tokio::test]
async fn an_announced_create_opens_the_dialog_and_the_record_added_is_announced() {
    creates(true).await;
}

#[tokio::test]
async fn without_javascript_it_creates_the_same_way() {
    creates(false).await;
}
