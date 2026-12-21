//! The facets of a detail panel (#1003): their values are counted, and its groups' search boxes suggest them, within
//! the row of its master, as its rows are read; none without that row.

use antilia_widgets::crud::{Columns, Crud, CrudState, Facet};
use antilia_widgets::table::{Column, TableData};
use antilia_widgets::{WidgetTextsExt, WidgetsExt, fields};
use bails::data::{Criterion, Filters, Identifiable, InRequest, Master, MemoryCrud};
use bails::table::TableTextsExt;
use bails::{
    App, Component, Container, DataPage, InState, Loaded, Mode, PageContext, Result, TextField, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Customer {
    id: u64,
    hidden: bool,
}

impl Identifiable for Customer {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Item {
    id: u64,
    name: String,
    kind: String,
    customer: u64,
}

impl Identifiable for Item {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

const CUSTOMERS: InRequest<MemoryCrud<Customer>> = InRequest::new();
const ITEMS: InRequest<MemoryCrud<Item, Filters>> = InRequest::new();

/// Three customers, the third out of the scope; the items kept to the customer of the context's master.
fn stores() -> (MemoryCrud<Customer>, MemoryCrud<Item, Filters>) {
    let customers = MemoryCrud::builder(|customer: &mut Customer, id| customer.id = id)
        .scope(|customer, _| !customer.hidden)
        .records([false, false, true].map(|hidden| Customer { id: 0, hidden }))
        .build();
    let item = |name: &str, kind: &str, customer| Item {
        id: 0,
        name: name.to_owned(),
        kind: kind.to_owned(),
        customer,
    };
    let items = MemoryCrud::builder(|item: &mut Item, id| item.id = id)
        .scope(|item: &Item, cx| Master::key::<u64>(cx).is_ok_and(|customer| customer == item.customer))
        .filter(|item: &Item, filters: &Filters| {
            filters.criteria().all(|(key, criterion)| match (key, criterion) {
                ("kind", Criterion::AnyOf(values)) => values.contains(&item.kind),
                _ => false,
            })
        })
        .facet("kind", |item: &Item| Some(item.kind.clone()))
        .records([
            item("Anvil", "tool", 1),
            item("Bucket", "tool", 1),
            item("Candle", "home", 1),
            item("Doormat", "art", 2),
            item("Easel", "toy", 3),
        ])
        .build();
    (customers, items)
}

#[template("templates/facets.html")]
struct FacetsView;

#[derive(Serialize, Deserialize)]
struct Opened {
    chosen: Option<u64>,
}

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    items: CrudState<Item, Filters>,
    chosen: Option<u64>,
}

type View = Loaded<Shop, TableData<Item>>;

struct ShopPage;

impl DataPage for ShopPage {
    type Params = Opened;
    type State = Shop;
    type Data = TableData<Item>;

    async fn init(opened: Opened, _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop {
            chosen: opened.chosen,
            ..Shop::default()
        })
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<TableData<Item>> {
        shop.items
            .detail_rows(&ITEMS, 25, &CUSTOMERS, shop.chosen.as_ref(), cx)
            .await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(FacetsView {
            items: Crud::new(ITEMS, InState(lens!(Shop => items)), |page: &View| page.data())
                .facet(Facet::values("kind", "kind").shown(1))
                .detail_of(CUSTOMERS, |page: &View| page.chosen)
                .with_children(facets_view::Items {
                    columns: Columns::new(facets_view::items::Columns {
                        name: Column::new(fields!(Item: name)),
                    }),
                    form: Container::new(facets_view::items::Form {
                        name: TextField::new(lens!(Item => name)).required(),
                    }),
                }),
        })
    }
}

async fn shop(chosen: Option<u64>) -> Tester {
    let texts = Texts::builder()
        .add("en", "name = Name\nkind = Kind")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ShopPage>("/shop")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let (customers, items) = stores();
    let mut tester = Tester::new(app).with_extension(customers).with_extension(items);
    tester.start::<ShopPage>(Opened { chosen }).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The values the group of kinds shows, each with its count, in their order.
fn counts(tester: &Tester) -> Vec<(String, String)> {
    let html = tester.html();
    let Some(start) = html.find("id=\"bails-items:facets:form:groups:kind:values\"") else {
        return Vec::new();
    };
    let group = &html[start..];
    let group = &group[..group.find("</ul>").unwrap_or(group.len())];
    group
        .split("<span class=\"antilia-crud-facet-label\">")
        .skip(1)
        .map(|value| {
            let (label, rest) = value.split_once("</span>").unwrap_or_default();
            let count = rest
                .split("<span class=\"antilia-crud-facet-count\">")
                .nth(1)
                .unwrap_or_default();
            let count = count.split_once("</span>").unwrap_or_default().0;
            (label.to_owned(), count.to_owned())
        })
        .collect()
}

/// What the search box of the kinds suggests for `term`.
async fn suggested(tester: &mut Tester, term: &str) -> String {
    const META: &str = "<meta name=\"bails-state\" content=\"";
    let url = tester
        .element("items:facets:form:groups:kind:search")
        .expect("the search box is there")
        .attribute("data-url")
        .expect("the search box has the URL of its suggestions")
        .to_owned();
    let html = tester.html();
    let start = html.find(META).expect("the page has its state") + META.len();
    let state = html[start..start + html[start..].find('"').expect("the meta ends")].to_owned();
    let fetched = tester.fetch_url(format!("{url}&term={term}&s={state}")).await;
    assert_eq!(fetched.status(), StatusCode::OK, "{}", fetched.text());
    fetched.text().to_owned()
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(label, count)| ((*label).to_owned(), (*count).to_owned()))
        .collect()
}

#[tokio::test]
async fn the_facets_count_the_records_of_the_master_s_row_alone() {
    let tester = shop(Some(1)).await;
    assert_eq!(counts(&tester), pairs(&[("tool", "2")]));
    let tester = shop(Some(2)).await;
    assert_eq!(counts(&tester), pairs(&[("art", "1")]));
}

#[tokio::test]
async fn without_the_master_s_row_the_facets_count_nothing() {
    assert_eq!(counts(&shop(None).await), Vec::new());
    assert_eq!(counts(&shop(Some(3)).await), Vec::new(), "a master out of its scope");
}

#[tokio::test]
async fn the_search_box_suggests_the_values_of_the_master_s_row_alone() {
    let mut tester = shop(Some(1)).await;
    assert_eq!(
        suggested(&mut tester, "o").await,
        r#"[{"id":"tool","label":"tool","fields":{"count":"2"}},{"id":"home","label":"home","fields":{"count":"1"}}]"#,
    );
    assert_eq!(
        suggested(&mut tester, "a").await,
        "[]",
        "art and toy are other customers'"
    );
}
