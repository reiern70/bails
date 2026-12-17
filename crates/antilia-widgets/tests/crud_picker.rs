//! A facet over a large referenced table (#897): its button opens a dialog with a panel of that table's rows, with its
//! own search and facets, whose rows ticked become the facet's values.

use antilia_widgets::crud::{Columns, Crud, CrudState, Facet};
use antilia_widgets::table::{ACTION_EVENT, Column, DESELECT_ACTION, SELECT_ACTION, TableData};
use antilia_widgets::{WidgetTextsExt, WidgetsExt, fields};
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
    maker: u64,
}

impl Identifiable for Item {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Maker {
    id: u64,
    name: String,
    country: u64,
}

impl Identifiable for Maker {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

const MAKERS: [(&str, u64); 3] = [("Acme", 1), ("Globex", 1), ("Initech", 2)];

const COUNTRIES: [&str; 2] = ["Utopia", "Erewhon"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Country {
    id: u64,
    name: String,
}

impl Identifiable for Country {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

fn country_name(country: u64) -> String {
    COUNTRIES[usize::try_from(country).unwrap_or(1) - 1].to_owned()
}

fn countries() -> MemoryCrud<Country, Filters> {
    MemoryCrud::builder(|country: &mut Country, id| country.id = id)
        .filter(|_: &Country, filters: &Filters| filters.criteria().next().is_none())
        .records(COUNTRIES.map(|name| Country {
            name: name.to_owned(),
            ..Country::default()
        }))
        .build()
}

fn items() -> MemoryCrud<Item, Filters> {
    let item = |name: &str, maker| Item {
        name: name.to_owned(),
        maker,
        ..Item::default()
    };
    MemoryCrud::builder(|item: &mut Item, id| item.id = id)
        .filter(|item: &Item, filters: &Filters| {
            filters.criteria().all(|(key, criterion)| match (key, criterion) {
                ("maker", Criterion::AnyOf(keys)) => keys.contains(&item.maker.to_string()),
                _ => false,
            })
        })
        .labelled_facet("maker", |item: &Item| {
            let name = MAKERS[usize::try_from(item.maker).unwrap_or(1) - 1].0;
            Some((item.maker.to_string(), name.to_owned()))
        })
        .records([
            item("Anvil", 1),
            item("Bucket", 2),
            item("Candle", 1),
            item("Doormat", 3),
        ])
        .build()
}

fn makers() -> MemoryCrud<Maker, Filters> {
    MemoryCrud::builder(|maker: &mut Maker, id| maker.id = id)
        .filter(|maker: &Maker, filters: &Filters| {
            let text = filters.text().to_lowercase();
            (text.is_empty() || maker.name.to_lowercase().contains(&text))
                && filters.criteria().all(|(key, criterion)| match (key, criterion) {
                    ("country", Criterion::AnyOf(keys)) => keys.contains(&maker.country.to_string()),
                    _ => false,
                })
        })
        .labelled_facet("country", |maker: &Maker| {
            Some((maker.country.to_string(), country_name(maker.country)))
        })
        .records(MAKERS.map(|(name, country)| Maker {
            name: name.to_owned(),
            country,
            ..Maker::default()
        }))
        .build()
}

const ITEMS: InRequest<MemoryCrud<Item, Filters>> = InRequest::new();
const MAKER_ROWS: InRequest<MemoryCrud<Maker, Filters>> = InRequest::new();
const COUNTRY_ROWS: InRequest<MemoryCrud<Country, Filters>> = InRequest::new();

#[template("templates/picker.html")]
struct PickerView;

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    items: CrudState<Item, Filters>,
    makers: CrudState<Maker, Filters>,
    countries: CrudState<Country, Filters>,
}

#[derive(Default)]
struct Rows {
    items: TableData<Item>,
    makers: TableData<Maker>,
    countries: TableData<Country>,
}

type View = Loaded<Shop, Rows>;

struct ShopPage;

impl DataPage for ShopPage {
    type Params = ();
    type State = Shop;
    type Data = Rows;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Rows> {
        Ok(Rows {
            items: shop.items.rows(&ITEMS, 10, cx).await?,
            makers: if shop.makers.is_picking() {
                shop.makers.rows(&MAKER_ROWS, 10, cx).await?
            } else {
                TableData::default()
            },
            countries: if shop.countries.is_picking() {
                shop.countries.rows(&COUNTRY_ROWS, 10, cx).await?
            } else {
                TableData::default()
            },
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(PickerView {
            items: Crud::new(ITEMS, InState(lens!(Shop => items)), |page: &View| &page.data().items)
                .facet(Facet::values("maker", "maker").picker("makers"))
                .with_children(picker_view::Items {
                    columns: Columns::new(picker_view::items::Columns {
                        name: Column::new(fields!(Item: name)),
                    }),
                    form: Container::new(picker_view::items::Form {
                        name: TextField::new(lens!(Item => name)).required(),
                    }),
                }),
            makers: Crud::new(MAKER_ROWS, InState(lens!(Shop => makers)), |page: &View| {
                &page.data().makers
            })
            .picks("makers", |maker: &Maker| maker.name.clone())
            .facet(Facet::values("country", "country").picker("countries"))
            .with_children(picker_view::Makers {
                columns: Columns::new(picker_view::makers::Columns {
                    name: Column::new(fields!(Maker: name)),
                }),
            }),
            countries: Crud::new(COUNTRY_ROWS, InState(lens!(Shop => countries)), |page: &View| {
                &page.data().countries
            })
            .picks("countries", |country: &Country| country.name.clone())
            .with_children(picker_view::Countries {
                columns: Columns::new(picker_view::countries::Columns {
                    name: Column::new(fields!(Country: name)),
                }),
            }),
        })
    }
}

async fn shop() -> Tester {
    let texts = Texts::builder()
        .add("en", "name = Name\nmaker = Maker\ncountry = Country")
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
    let mut tester = Tester::new(app)
        .with_extension(items())
        .with_extension(makers())
        .with_extension(countries());
    tester.start::<ShopPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// Which of `names` the page shows as a cell.
fn shown<'n>(tester: &Tester, names: &[&'n str]) -> Vec<&'n str> {
    names
        .iter()
        .copied()
        .filter(|name| tester.html().contains(&format!(">{name}<")))
        .collect()
}

fn items_shown(tester: &Tester) -> Vec<&'static str> {
    shown(tester, &["Anvil", "Bucket", "Candle", "Doormat"])
}

/// The page's HTML from the panel that picks on.
fn makers_html(tester: &Tester) -> &str {
    let html = tester.html();
    &html[html.find("id=\"bails-makers\"").expect("the panel shows")..]
}

const LIST: &str = "makers:pick:list";

async fn pick(tester: &mut Tester) {
    tester.form("items:facets:form").submit_with("groups:maker:pick").await;
    tester.assert_status(StatusCode::OK);
}

async fn tick(tester: &mut Tester, action: &str, key: &str) {
    tester
        .fire_with(
            &format!("{LIST}:table"),
            ACTION_EVENT,
            &[("action", action), ("key", key)],
        )
        .await;
    tester.assert_status(StatusCode::OK);
}

#[tokio::test]
async fn the_group_of_a_picker_shows_its_button_and_no_values_until_chosen() {
    let tester = shop().await;
    tester.assert_visible("items:facets:form:groups:maker:pick");
    tester.assert_attribute("items:facets:form:groups:maker:more", "hidden", "hidden");
    tester.assert_not_contains("class=\"antilia-crud-facet-label\"");
    tester.assert_invisible(LIST);
    assert_eq!(items_shown(&tester), ["Anvil", "Bucket", "Candle", "Doormat"]);
}

#[tokio::test]
async fn the_rows_ticked_in_the_dialog_become_the_facets_values() {
    let mut tester = shop().await;

    pick(&mut tester).await;
    tester.assert_updated("makers:pick");
    tester.assert_text("makers:pick:title", "Maker");
    assert_eq!(
        shown(&tester, &["Acme", "Globex", "Initech"]),
        ["Acme", "Globex", "Initech"]
    );

    tick(&mut tester, SELECT_ACTION, "1").await;
    tick(&mut tester, SELECT_ACTION, "3").await;
    tester.click("makers:pick:confirm").await;
    tester.assert_updated("makers:pick");
    tester.assert_updated("items:facets:form");
    tester.assert_updated("items:chips");
    tester.assert_invisible(LIST);

    tester.reload().await;
    assert_eq!(items_shown(&tester), ["Anvil", "Candle", "Doormat"]);
    tester.assert_text("items:chips:chip:0:text", "Acme");
    tester.assert_text("items:chips:chip:1:text", "Initech");
    tester.assert_contains("class=\"antilia-crud-facet-values antilia-crud-facet-picked\"");
    tester.assert_contains(
        "<span class=\"antilia-crud-facet-label\">Acme</span> <span class=\"antilia-crud-facet-count\">2</span>",
    );
}

#[tokio::test]
async fn the_dialog_opens_with_the_values_ticked_and_cancel_keeps_them() {
    let mut tester = shop().await;
    pick(&mut tester).await;
    tick(&mut tester, SELECT_ACTION, "2").await;
    tester.click("makers:pick:confirm").await;
    tester.reload().await;
    assert_eq!(items_shown(&tester), ["Bucket"]);

    pick(&mut tester).await;
    tester.reload().await;
    assert!(
        makers_html(&tester).contains(" checked></td>"),
        "{}",
        makers_html(&tester)
    );
    tick(&mut tester, DESELECT_ACTION, "2").await;
    tester.click("makers:pick:cancel").await;
    tester.reload().await;
    tester.assert_invisible(LIST);
    assert_eq!(items_shown(&tester), ["Bucket"], "cancel keeps the values");

    pick(&mut tester).await;
    tick(&mut tester, DESELECT_ACTION, "2").await;
    tester.click("makers:pick:confirm").await;
    tester.reload().await;
    assert_eq!(
        items_shown(&tester),
        ["Anvil", "Bucket", "Candle", "Doormat"],
        "none ticked, none chosen"
    );
}

#[tokio::test]
async fn a_pickers_facet_has_a_picker_of_its_own() {
    let mut tester = shop().await;
    pick(&mut tester).await;
    tester
        .form(&format!("{LIST}:facets:form"))
        .submit_with("groups:country:pick")
        .await;
    tester.assert_updated("countries:pick");
    tester
        .fire_with(
            "countries:pick:list:table",
            ACTION_EVENT,
            &[("action", SELECT_ACTION), ("key", "2")],
        )
        .await;
    tester.click("countries:pick:confirm").await;
    tester.assert_updated(&format!("{LIST}:facets:form"));
    tester.reload().await;
    tester.assert_invisible("countries:pick:list");
    tester.assert_visible(LIST);
    assert_eq!(shown(&tester, &["Acme", "Globex", "Initech"]), ["Initech"]);
    assert!(
        makers_html(&tester).contains(">Erewhon</span>"),
        "{}",
        makers_html(&tester)
    );
}

#[tokio::test]
async fn a_picker_neither_creates_nor_edits() {
    let mut tester = shop().await;
    pick(&mut tester).await;
    tester.reload().await;
    let html = makers_html(&tester);
    assert!(html.contains("Acme"), "{html}");
    assert!(!html.contains("data-dt-action=\"antilia-crud-edit\""), "{html}");
    tester.assert_invisible(&format!("{LIST}:toolbar:new"));
    tester
        .fire_with(
            &format!("{LIST}:table"),
            ACTION_EVENT,
            &[("action", "antilia-crud-edit"), ("key", "1")],
        )
        .await;
    assert_eq!(tester.status(), StatusCode::BAD_REQUEST);
}
