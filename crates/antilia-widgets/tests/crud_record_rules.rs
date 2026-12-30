//! A CRUD panel asks the application whether each record may be edited or deleted (#1834), and tells the reason its
//! records refused a delete or a save for (#1835).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use antilia_widgets::crud::{Columns, Crud, CrudState, DELETE_ACTION, EDIT_ACTION, Write};
use antilia_widgets::table::{ACTION_EVENT, Column, TableData};
use antilia_widgets::{WidgetTextsExt, WidgetsExt, fields};
use bails::data::{
    CrudProvider, DataProvider, Identifiable, InRequest, MemoryCrud, Query, Refusal, Saved, Versioned, Written,
};
use bails::table::TableTextsExt;
use bails::{
    App, Component, Container, DataPage, InState, Loaded, Mode, PageContext, Result, Text, TextField, Texts, lens,
    template,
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

/// The products, whose own rules keep the last of them, and refuse a name; one of them is locked by another user once
/// its id is in the second.
#[derive(Clone)]
struct Ruled(MemoryCrud<Product>, Arc<AtomicU64>);

impl DataProvider for Ruled {
    type Row = Product;
    type Filter = String;

    async fn count(&self, filter: &String, cx: &PageContext<'_>) -> Result<u64> {
        self.0.count(filter, cx).await
    }

    async fn rows(&self, query: &Query<'_, String>, cx: &PageContext<'_>) -> Result<Vec<Product>> {
        self.0.rows(query, cx).await
    }

    async fn row(&self, id: &u64, cx: &PageContext<'_>) -> Result<Option<Product>> {
        self.0.row(id, cx).await
    }
}

impl CrudProvider for Ruled {
    async fn find(&self, id: &u64, cx: &PageContext<'_>) -> Result<Option<Versioned<Product>>> {
        let mut found = self.0.find(id, cx).await?;
        if let Some(found) = found.as_mut().filter(|_| self.1.load(Ordering::SeqCst) == *id) {
            found.record.name = "Locked by another".to_owned();
        }
        Ok(found)
    }

    async fn save(&self, product: &Product, version: Option<u64>, cx: &PageContext<'_>) -> Result<Saved<u64>> {
        if product.name == "Nothing" {
            return Ok(Saved::Refused(Refusal {
                fields: vec!["name".to_owned()],
                ..Refusal::because(Text::new("no-name"))
            }));
        }
        self.0.save(product, version, cx).await
    }

    async fn delete(&self, id: &u64, version: u64, cx: &PageContext<'_>) -> Result<Written> {
        match id {
            4 => Ok(Written::Refused(Refusal::because(
                Text::new("last-one").with("name", "Product 4"),
            ))),
            5 => Ok(Written::Refused(Refusal::default())),
            _ => self.0.delete(id, version, cx).await,
        }
    }
}

const PRODUCTS: InRequest<Ruled> = InRequest::new();

/// Whether `write` of `product` is permitted: one whose name says it is locked is not edited, and the second is not
/// deleted.
fn permits(write: Write, product: &Product) -> bool {
    match write {
        Write::Delete => product.id != 2,
        _ => !product.name.starts_with("Locked"),
    }
}

const PER_PAGE: u64 = 10;

#[template("templates/crud_doc.html")]
struct ShopView;

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    products: CrudState<Product>,
}

struct Shown {
    products: TableData<Product>,
}

type View = Loaded<Shop, Shown>;

struct ShopPage;

impl DataPage for ShopPage {
    type Params = ();
    type State = Shop;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            products: shop.products.rows(&PRODUCTS, PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(ShopView {
            products: Crud::new(PRODUCTS, InState(lens!(Shop => products)), |page: &View| {
                &page.data().products
            })
            .rows_per_page(PER_PAGE)
            .permits_record(permits)
            .with_children(shop_view::Products {
                columns: Columns::new(shop_view::products::Columns {
                    name: Column::new(fields!(Product: name)),
                }),
                form: Container::new(shop_view::products::Form {
                    name: TextField::new(lens!(Product => name)),
                }),
            }),
        })
    }
}

async fn shop() -> (Tester, Ruled) {
    let texts = Texts::builder()
        .add(
            "en",
            "name = Name\nlast-one = { $name } is the last one.\nno-name = Nothing is no name.\n",
        )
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
    let store = MemoryCrud::builder(|product: &mut Product, id| product.id = id)
        .filter(|product: &Product, text: &String| product.name.contains(text.as_str()))
        .records((1..=5).map(|id| Product {
            id,
            name: if id == 1 {
                "Locked".to_owned()
            } else {
                format!("Product {id}")
            },
        }))
        .build();
    let store = Ruled(store, Arc::default());
    let mut tester = Tester::new(app).with_extension(store.clone());
    tester.start::<ShopPage>(()).await;
    tester.assert_status(StatusCode::OK);
    (tester, store)
}

async fn act(tester: &mut Tester, action: &str, key: &str) {
    tester
        .fire_with("products:table", ACTION_EVENT, &[("action", action), ("key", key)])
        .await;
}

/// The name of the product `id` in `store`.
fn name(store: &Ruled, id: u64) -> Option<String> {
    let products = store.0.all().into_iter().map(|stored| stored.record);
    products
        .filter(|product| product.id == id)
        .map(|product| product.name)
        .next()
}

#[tokio::test]
async fn the_row_of_a_record_shows_the_actions_permitted_on_it_and_the_others_are_refused() {
    let (tester, _) = shop().await;
    let html = tester.html().to_owned();
    for (key, edits, deletes) in [("1", false, true), ("2", true, false), ("3", true, true)] {
        let row = html
            .split("<tr id=\"bails-products:table-row-")
            .find(|row| row.starts_with(&format!("{key}\"")))
            .expect("the row is there");
        for (action, permitted) in [(EDIT_ACTION, edits), (DELETE_ACTION, deletes)] {
            assert_eq!(
                row.contains(&format!("data-dt-action=\"{action}\"")),
                permitted,
                "{action} of {key}"
            );
            let (mut tester, _) = shop().await;
            act(&mut tester, action, key).await;
            let status = if permitted {
                StatusCode::OK
            } else {
                StatusCode::FORBIDDEN
            };
            assert_eq!(tester.status(), status, "{action} of {key}");
        }
    }
}

#[tokio::test]
async fn a_save_asks_of_the_record_as_it_is_stored() {
    let (mut tester, store) = shop().await;
    act(&mut tester, EDIT_ACTION, "3").await;
    tester
        .form("products:edit:form")
        .fill("fields:name", "Locked now")
        .submit()
        .await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(name(&store, 3).as_deref(), Some("Locked now"));

    // Another user locks it while the dialog is open.
    let (mut tester, store) = shop().await;
    act(&mut tester, EDIT_ACTION, "3").await;
    store.1.store(3, Ordering::SeqCst);
    tester
        .form("products:edit:form")
        .fill("fields:name", "Mine")
        .submit()
        .await;
    tester.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(name(&store, 3).as_deref(), Some("Product 3"));
}

#[tokio::test]
async fn a_refusal_says_its_reason_in_the_dialog_or_the_text_of_the_panel_without_one() {
    let (mut tester, store) = shop().await;
    for (key, text) in [
        ("4", "Product 4 is the last one."),
        (
            "5",
            "The database refused to delete this record, so it was not deleted. Other records may still refer to it.",
        ),
    ] {
        act(&mut tester, DELETE_ACTION, key).await;
        tester.form("products:delete:confirm").submit().await;
        tester.assert_status(StatusCode::OK);
        tester.assert_feedback("products:delete:confirm:messages", &[text]);
    }
    assert!(name(&store, 4).is_some());

    act(&mut tester, EDIT_ACTION, "3").await;
    tester
        .form("products:edit:form")
        .fill("fields:name", "Nothing")
        .submit()
        .await;
    tester.assert_feedback("products:edit:form:messages", &["Nothing is no name."]);
}
