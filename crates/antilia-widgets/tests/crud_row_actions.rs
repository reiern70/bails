//! The actions `row_actions` leaves out of a row of a CRUD panel, or disables on it (#1833): the panel refuses their
//! events, «Edit» and «Delete» among them.

use antilia_widgets::crud::{Columns, Crud, CrudState, DELETE_ACTION, EDIT_ACTION};
use antilia_widgets::table::{ACTION_EVENT, Column, RowActions, TableData};
use antilia_widgets::{WidgetTextsExt, WidgetsExt, fields};
use bails::data::{Identifiable, InRequest, MemoryCrud};
use bails::table::TableTextsExt;
use bails::{
    App, Component, Container, DataPage, InState, Loaded, Mode, PageContext, Result, TextField, Texts, lens, template,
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
            .table(|table| {
                table.row_actions(|product: &Product| match product.id {
                    1 => RowActions::new().hide(EDIT_ACTION).hide(DELETE_ACTION),
                    2 => RowActions::new().disable(EDIT_ACTION, "").disable(DELETE_ACTION, ""),
                    _ => RowActions::new(),
                })
            })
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

async fn shop() -> Tester {
    let texts = Texts::builder()
        .add("en", "name = Name\n")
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
        .records((1..=3).map(|id| Product {
            id,
            name: format!("Product {id}"),
        }))
        .build();
    let mut tester = Tester::new(app).with_extension(store);
    tester.start::<ShopPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

#[tokio::test]
async fn an_action_left_out_of_a_row_or_disabled_on_it_is_refused() {
    for (action, dialog) in [(EDIT_ACTION, "products:edit"), (DELETE_ACTION, "products:delete")] {
        for (key, status) in [
            ("1", StatusCode::FORBIDDEN),
            ("2", StatusCode::FORBIDDEN),
            ("3", StatusCode::OK),
        ] {
            let mut tester = shop().await;
            tester
                .fire_with("products:table", ACTION_EVENT, &[("action", action), ("key", key)])
                .await;
            assert_eq!(tester.status(), status, "{action} of {key}");
            if status == StatusCode::OK {
                // The element of a dialog says what the browser does only while it is open.
                let dialog = tester.element(dialog).expect("the dialog is there");
                assert!(dialog.attribute("data-close-label").is_some(), "{action} opens it");
            }
        }
    }
}
