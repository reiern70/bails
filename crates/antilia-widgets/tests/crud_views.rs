//! Saved views of a CRUD panel (#882): its search, filters, sort and columns under a name, per user, shared or not,
//! each at an address of its own, checked when read.

use std::sync::{Arc, LazyLock};

use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState, MemoryViewStore, SavedViews, ViewStore};
use antilia_widgets::table::{Column, TableData};
use antilia_widgets::{Notifications, WidgetTextsExt, WidgetsExt, fields};
use bails::data::filter::Number;
use bails::data::{Criterion, Filters, Identifiable, InRequest, MemoryCrud};
use bails::table::TableTextsExt;
use bails::{
    App, Component, Container, DataPage, InState, Loaded, Mode, PageContext, Result, TextField, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Item {
    id: u64,
    name: String,
    price: i64,
}

impl Identifiable for Item {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

/// Whether `item` meets every criterion of `filters`.
fn keeps(item: &Item, filters: &Filters) -> bool {
    let text = filters.text().to_lowercase();
    let at_least = |from: &Option<Number>| match from {
        Some(Number::Whole(from)) => item.price >= *from,
        _ => true,
    };
    (text.is_empty() || item.name.to_lowercase().contains(&text))
        && filters.criteria().all(|(key, criterion)| match (key, criterion) {
            ("name", Criterion::Contains(text)) => item.name.to_lowercase().contains(&text.to_lowercase()),
            ("price", Criterion::Between(from, _)) => at_least(from),
            _ => false,
        })
}

fn items() -> MemoryCrud<Item, Filters> {
    let item = |name: &str, price| Item {
        name: name.to_owned(),
        price,
        ..Item::default()
    };
    MemoryCrud::builder(|item: &mut Item, id| item.id = id)
        .filter(keeps)
        .records([
            item("Anvil", 120),
            item("Bucket", 15),
            item("Candle", 4),
            item("Doormat", 25),
            item("Easel", 60),
        ])
        .build()
}

const ITEMS: InRequest<MemoryCrud<Item, Filters>> = InRequest::new();

/// The views of every test, each of which has users of its own.
static STORE: LazyLock<Arc<MemoryViewStore>> = LazyLock::new(|| Arc::new(MemoryViewStore::new()));

/// Who the user of a request is.
#[derive(Clone)]
struct User(&'static str);

fn views() -> SavedViews {
    let store: Arc<dyn ViewStore> = STORE.clone();
    SavedViews::new(store, "items", |cx: &PageContext<'_>| {
        Ok(cx.extension::<User>().map(|user| user.0.to_owned()))
    })
    .at::<CataloguePage, _>(|id| Opened {
        view: Some(id.to_owned()),
    })
}

#[template("templates/catalogue_views.html")]
struct CatalogueView;

#[derive(Default, Serialize, Deserialize)]
struct Opened {
    view: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Catalogue {
    items: CrudState<Item, Filters>,
}

type View = Loaded<Catalogue, TableData<Item>>;

struct CataloguePage;

impl DataPage for CataloguePage {
    type Params = Opened;
    type State = Catalogue;
    type Data = TableData<Item>;

    async fn init(opened: Opened, cx: &PageContext<'_>) -> Result<Catalogue> {
        let mut catalogue = Catalogue::default();
        if let Some(view) = opened.view {
            catalogue.items.open_view(&ITEMS, &views(), &view, cx).await?;
        }
        Ok(catalogue)
    }

    async fn load(catalogue: &Catalogue, cx: &PageContext<'_>) -> Result<TableData<Item>> {
        catalogue.items.rows(&ITEMS, 10, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(CatalogueView {
            notifications: Notifications::new(),
            items: Crud::new(ITEMS, InState(lens!(Catalogue => items)), |page: &View| page.data())
                .filter(ColumnFilter::text("name", "name"))
                .filter(ColumnFilter::range("price", "price"))
                .views(views())
                .with_children(catalogue_view::Items {
                    columns: Columns::new(catalogue_view::items::Columns {
                        name: Column::new(fields!(Item: name)).sortable("name"),
                    }),
                    form: Container::new(catalogue_view::items::Form {
                        name: TextField::new(lens!(Item => name)).required(),
                    }),
                }),
        })
    }
}

/// The catalogue as `user` sees it, or as one not signed in.
async fn catalogue(user: Option<&'static str>, opened: Opened) -> Tester {
    let texts = Texts::builder()
        .add("en", "name = Name\nprice = Price")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<CataloguePage>("/catalogue")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app).with_extension(items());
    if let Some(user) = user {
        tester = tester.with_extension(User(user));
    }
    tester.start::<CataloguePage>(opened).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The names of the rows the table shows, in their order.
fn names(tester: &Tester) -> Vec<&'static str> {
    let html = tester.html();
    let mut shown: Vec<(usize, &'static str)> = ["Anvil", "Bucket", "Candle", "Doormat", "Easel"]
        .into_iter()
        .filter_map(|name| html.find(&format!(">{name}<")).map(|at| (at, name)))
        .collect();
    shown.sort_unstable();
    shown.into_iter().map(|(_, name)| name).collect()
}

/// The `href` of the link of class `class` whose text is `name`, if the page has one.
fn link(tester: &Tester, class: &str, name: &str) -> Option<String> {
    let html = tester.html();
    let start = format!("<a class=\"{class}\" href=\"");
    html.match_indices(&start).find_map(|(at, _)| {
        let rest = &html[at + start.len()..];
        let href = &rest[..rest.find('"')?];
        let element = &rest[..rest.find("</a>")?];
        let text = &element[element.rfind('>')? + 1..];
        let named = text == name || element.contains(&format!("aria-label=\"Delete: {name}\""));
        named.then(|| href.replace("&amp;", "&"))
    })
}

/// The id of `owner`'s view `name`.
async fn id_of(owner: &str, name: &str) -> String {
    STORE
        .list("items", Some(owner))
        .await
        .expect("the store lists")
        .into_iter()
        .find(|view| view.owner() == owner && view.name() == name)
        .map(|view| view.id().to_owned())
        .expect("the view was saved")
}

const FILTERS: &str = "items:filters:form";
const VIEWS: &str = "items:saved:form";

/// Filters the catalogue of `tester` to the items of at least 10 with an `e`.
async fn dear_ones_with_e(tester: &mut Tester) {
    tester
        .form("items:toolbar:search")
        .fill("text", "e")
        .submit_with("find")
        .await;
    tester
        .form(FILTERS)
        .fill("fields:price:from", "10")
        .submit_with("apply")
        .await;
    assert_eq!(names(tester), ["Bucket", "Easel"]);
}

#[tokio::test]
async fn a_saved_view_comes_back_at_its_address() {
    let mut tester = catalogue(Some("ann"), Opened::default()).await;
    assert!(
        tester.html().contains("class=\"antilia-crud-saved\""),
        "{}",
        tester.html()
    );
    dear_ones_with_e(&mut tester).await;

    tester.form(VIEWS).fill("name", "Dear ones").submit_with("save").await;
    assert!(
        link(&tester, "antilia-crud-saved-open", "Dear ones").is_some(),
        "{}",
        tester.html()
    );

    let mut later = catalogue(Some("ann"), Opened::default()).await;
    assert_eq!(names(&later), ["Anvil", "Bucket", "Candle", "Doormat", "Easel"]);
    let open = link(&later, "antilia-crud-saved-open", "Dear ones").expect("ann sees her view");
    later.get(&open).await;
    later.assert_status(StatusCode::OK);
    let id = id_of("ann", "Dear ones").await;
    assert!(later.url().contains(&id), "{}", later.url());
    assert_eq!(names(&later), ["Bucket", "Easel"]);
    later.assert_value("items:toolbar:search:text", "e");
    later.assert_value("items:filters:form:fields:price:from", "10");
}

#[tokio::test]
async fn a_view_is_its_owners_until_shared() {
    let mut cleo = catalogue(Some("cleo"), Opened::default()).await;
    dear_ones_with_e(&mut cleo).await;
    cleo.form(VIEWS).fill("name", "Mine").submit_with("save").await;
    cleo.form(VIEWS)
        .fill("name", "Ours")
        .check("shared", true)
        .submit_with("save")
        .await;
    let mine = id_of("cleo", "Mine").await;
    let ours = id_of("cleo", "Ours").await;

    let dave = catalogue(Some("dave"), Opened::default()).await;
    assert!(
        link(&dave, "antilia-crud-saved-open", "Mine").is_none(),
        "{}",
        dave.html()
    );
    assert!(
        link(&dave, "antilia-crud-saved-open", "Ours").is_some(),
        "{}",
        dave.html()
    );
    assert!(
        link(&dave, "antilia-crud-saved-delete", "Ours").is_none(),
        "{}",
        dave.html()
    );

    let private = catalogue(Some("dave"), Opened { view: Some(mine) }).await;
    assert_eq!(names(&private), ["Anvil", "Bucket", "Candle", "Doormat", "Easel"]);
    let shared = catalogue(
        Some("dave"),
        Opened {
            view: Some(ours.clone()),
        },
    )
    .await;
    assert_eq!(names(&shared), ["Bucket", "Easel"]);
    let nobody = catalogue(None, Opened { view: Some(ours) }).await;
    assert_eq!(names(&nobody), ["Bucket", "Easel"]);
}

#[tokio::test]
async fn the_owner_deletes_a_view_and_saving_again_replaces_it() {
    let mut tester = catalogue(Some("erin"), Opened::default()).await;
    tester.form(VIEWS).fill("name", "Some").submit_with("save").await;
    let first = id_of("erin", "Some").await;
    dear_ones_with_e(&mut tester).await;
    tester.form(VIEWS).fill("name", "Some").submit_with("save").await;
    assert_eq!(id_of("erin", "Some").await, first);
    let reopened = catalogue(
        Some("erin"),
        Opened {
            view: Some(first.clone()),
        },
    )
    .await;
    assert_eq!(names(&reopened), ["Bucket", "Easel"]);

    let delete = link(&tester, "antilia-crud-saved-delete", "Some").expect("erin may delete her view");
    tester.get(&delete).await;
    tester.assert_status(StatusCode::OK);
    assert!(
        link(&tester, "antilia-crud-saved-open", "Some").is_none(),
        "{}",
        tester.html()
    );
    let gone = catalogue(Some("erin"), Opened { view: Some(first) }).await;
    assert_eq!(names(&gone), ["Anvil", "Bucket", "Candle", "Doormat", "Easel"]);
}

#[tokio::test]
async fn no_one_signed_in_saves_nothing() {
    let mut tester = catalogue(None, Opened::default()).await;
    tester.set_javascript(false);
    tester.form(VIEWS).fill("name", "Anonymous").submit_with("save").await;
    tester.assert_status(StatusCode::OK);
    assert!(tester.html().contains("The view was not saved"), "{}", tester.html());
    assert!(link(&tester, "antilia-crud-saved-open", "Anonymous").is_none());
}

#[tokio::test]
async fn an_address_with_no_view_shows_the_list_as_it_is() {
    for id in ["0123", "not hex at all", &"f".repeat(32)] {
        let tester = catalogue(
            Some("finn"),
            Opened {
                view: Some(id.to_owned()),
            },
        )
        .await;
        assert_eq!(names(&tester), ["Anvil", "Bucket", "Candle", "Doormat", "Easel"]);
    }
}
