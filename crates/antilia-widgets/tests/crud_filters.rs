//! The filters of a CRUD panel above its table (#869): a field for each column, by its type, whose criteria the panel
//! writes into its table's filter, by Ajax and without JavaScript, and which a provider's filter keeps records by.

use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState, Lookup};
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
    kind: String,
    added: String,
    active: bool,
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
}

impl Identifiable for Maker {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

/// Whether `number` is within `from` and `to`.
fn within(number: i64, from: Option<Number>, to: Option<Number>) -> bool {
    #[allow(clippy::cast_precision_loss)]
    let value = |bound: Number| match bound {
        Number::Whole(whole) => whole as f64,
        Number::Fraction(fraction) => fraction,
    };
    #[allow(clippy::cast_precision_loss)]
    let number = number as f64;
    from.is_none_or(|from| number >= value(from)) && to.is_none_or(|to| number <= value(to))
}

/// Whether `item` meets every criterion of `filters`, as a database would.
fn keeps(item: &Item, filters: &Filters) -> bool {
    let text = filters.text().to_lowercase();
    (text.is_empty() || item.name.to_lowercase().contains(&text))
        && filters.criteria().all(|(key, criterion)| match (key, criterion) {
            ("name", Criterion::Contains(text)) => item.name.to_lowercase().contains(&text.to_lowercase()),
            ("price", Criterion::Between(from, to)) => within(item.price, *from, *to),
            ("added", Criterion::Dates(from, to)) => {
                from.as_ref().is_none_or(|from| item.added.as_str() >= from.as_str())
                    && to.as_ref().is_none_or(|to| item.added.as_str() <= to.as_str())
            }
            ("kind", Criterion::AnyOf(values)) => values.contains(&item.kind),
            ("active", Criterion::Is(active)) => item.active == *active,
            ("maker", Criterion::Refers(key)) => item.maker.to_string() == *key,
            _ => false,
        })
}

fn items() -> MemoryCrud<Item, Filters> {
    let item = |name: &str, price, kind: &str, added: &str, active, maker| Item {
        name: name.to_owned(),
        price,
        kind: kind.to_owned(),
        added: added.to_owned(),
        active,
        maker,
        ..Item::default()
    };
    MemoryCrud::builder(|item: &mut Item, id| item.id = id)
        .filter(keeps)
        .records([
            item("Anvil", 120, "tool", "2026-01-10", true, 1),
            item("Bucket", 15, "tool", "2026-03-05", false, 2),
            item("Candle", 4, "home", "2026-06-20", true, 1),
            item("Doormat", 25, "home", "2026-09-01", true, 2),
            item("Easel", 60, "art", "2026-11-30", false, 1),
        ])
        .build()
}

fn makers() -> MemoryCrud<Maker> {
    let maker = |name: &str| Maker {
        name: name.to_owned(),
        ..Maker::default()
    };
    MemoryCrud::builder(|maker: &mut Maker, id| maker.id = id)
        .filter(|maker: &Maker, text: &String| maker.name.to_lowercase().contains(&text.to_lowercase()))
        .records([maker("Acme"), maker("Globex")])
        .build()
}

const ITEMS: InRequest<MemoryCrud<Item, Filters>> = InRequest::new();
const MAKERS: InRequest<MemoryCrud<Maker>> = InRequest::new();

#[template("templates/catalogue.html")]
struct CatalogueView;

#[derive(Default, Serialize, Deserialize)]
struct Catalogue {
    items: CrudState<Item, Filters>,
}

type View = Loaded<Catalogue, TableData<Item>>;

use antilia_widgets::table::{Column, TableData};

/// The page of the items, whose filters fold if `FOLDS`.
struct CataloguePage<const FOLDS: bool>;

impl<const FOLDS: bool> DataPage for CataloguePage<FOLDS> {
    type Params = ();
    type State = Catalogue;
    type Data = TableData<Item>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Catalogue> {
        Ok(Catalogue::default())
    }

    async fn load(catalogue: &Catalogue, cx: &PageContext<'_>) -> Result<TableData<Item>> {
        catalogue.items.rows(&ITEMS, 10, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let items = Crud::new(ITEMS, InState(lens!(Catalogue => items)), |page: &View| page.data())
            .filter(ColumnFilter::text("name", "name"))
            .filter(ColumnFilter::range("price", "price"))
            .filter(ColumnFilter::dates("added", "added"))
            .filter(ColumnFilter::values(
                "kind",
                "kind",
                [("tool", "Tools"), ("home", "Home"), ("art", "Art")],
            ))
            .filter(ColumnFilter::yes_no("active", "active"))
            .filter(ColumnFilter::refers(
                "maker",
                "maker",
                Lookup::new(MAKERS, |maker: &Maker| maker.name.clone()),
            ));
        let items = if FOLDS { items.collapsible_filters() } else { items };
        Box::new(CatalogueView {
            notifications: Notifications::new(),
            items: items.with_children(catalogue_view::Items {
                columns: Columns::new(catalogue_view::items::Columns {
                    name: Column::new(fields!(Item: name)),
                }),
                form: Container::new(catalogue_view::items::Form {
                    name: TextField::new(lens!(Item => name)).required(),
                }),
            }),
        })
    }
}

async fn catalogue() -> Tester {
    catalogue_of::<false>().await
}

async fn catalogue_of<const FOLDS: bool>() -> Tester {
    let captions = "name = Name\nprice = Price\nadded = Added\nkind = Kind\nactive = Active\nmaker = Maker";
    let texts = Texts::builder()
        .add("en", captions)
        .add("de", captions)
        .widget_texts(&["en", "de"])
        .table_texts(&["en", "de"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<CataloguePage<FOLDS>>("/catalogue")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app).with_extension(items()).with_extension(makers());
    tester.start::<CataloguePage<FOLDS>>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The names of the rows the table shows, in their order.
fn names(tester: &Tester) -> Vec<&'static str> {
    ["Anvil", "Bucket", "Candle", "Doormat", "Easel"]
        .into_iter()
        .filter(|name| tester.html().contains(&format!(">{name}<")))
        .collect()
}

const FORM: &str = "items:filters:form";

#[tokio::test]
async fn the_panel_writes_a_field_for_each_filter_by_its_kind() {
    let tester = catalogue().await;
    let html = tester.html();
    assert!(html.contains("class=\"antilia-crud-filters\""), "{html}");
    for caption in ["Name", "Price", "Added", "Kind", "Active", "Maker"] {
        assert!(html.contains(&format!(">{caption}<")), "{caption}: {html}");
    }
    assert!(html.contains("type=\"date\""), "{html}");
    assert!(html.contains(">Tools<"), "{html}");
    assert!(html.contains("<option value=\"yes\">Yes</option>"), "{html}");
    assert_eq!(names(&tester), ["Anvil", "Bucket", "Candle", "Doormat", "Easel"]);
}

#[tokio::test]
async fn each_kind_of_filter_keeps_the_rows_that_meet_it() {
    let mut tester = catalogue().await;

    tester
        .form(FORM)
        .fill("fields:name:value", "an")
        .submit_with("apply")
        .await;
    assert_eq!(names(&tester), ["Anvil", "Candle"]);
    tester
        .form(FORM)
        .fill("fields:name:value", "")
        .fill("fields:price:from", "10")
        .fill("fields:price:to", "60")
        .submit_with("apply")
        .await;
    assert_eq!(names(&tester), ["Bucket", "Doormat", "Easel"]);
    tester
        .form(FORM)
        .fill("fields:price:from", "")
        .fill("fields:price:to", "")
        .fill("fields:added:from", "2026-03-01")
        .fill("fields:added:to", "2026-09-30")
        .submit_with("apply")
        .await;
    assert_eq!(names(&tester), ["Bucket", "Candle", "Doormat"]);
    tester
        .form(FORM)
        .fill("fields:added:from", "")
        .fill("fields:added:to", "")
        .select_many("fields:kind:choices", &["home", "art"])
        .submit_with("apply")
        .await;
    assert_eq!(names(&tester), ["Candle", "Doormat", "Easel"]);
    tester
        .form(FORM)
        .select_many("fields:kind:choices", &[])
        .select("fields:active:value", "no")
        .submit_with("apply")
        .await;
    assert_eq!(names(&tester), ["Bucket", "Easel"]);
    tester
        .form(FORM)
        .select("fields:active:value", "")
        .fill("fields:maker:value", "2")
        .submit_with("apply")
        .await;
    assert_eq!(names(&tester), ["Bucket", "Doormat"]);
}

#[tokio::test]
async fn the_filters_add_up_and_keep_the_search() {
    let mut tester = catalogue().await;

    tester
        .form("items:toolbar:search")
        .fill("text", "e")
        .submit_with("find")
        .await;
    assert_eq!(names(&tester), ["Bucket", "Candle", "Easel"]);
    tester
        .form(FORM)
        .select("fields:active:value", "yes")
        .fill("fields:maker:value", "1")
        .submit_with("apply")
        .await;
    assert_eq!(names(&tester), ["Candle"]);
    tester.reload().await;
    assert_eq!(names(&tester), ["Candle"]);
    tester.assert_value("items:toolbar:search:text", "e");

    tester.form(FORM).submit_with("clear").await;
    assert_eq!(names(&tester), ["Bucket", "Candle", "Easel"]);
}

#[tokio::test]
async fn a_bound_that_is_no_number_or_day_is_refused() {
    let mut tester = catalogue().await;

    tester
        .form(FORM)
        .fill("fields:price:from", "cheap")
        .submit_with("apply")
        .await;
    tester.assert_attribute("items:filters:form:fields:price:from", "aria-invalid", "true");
    assert_eq!(names(&tester), ["Anvil", "Bucket", "Candle", "Doormat", "Easel"]);
    tester
        .form(FORM)
        .fill("fields:price:from", "")
        .fill("fields:added:to", "soon")
        .submit_with("apply")
        .await;
    assert_eq!(names(&tester), ["Anvil", "Bucket", "Candle", "Doormat", "Easel"]);
}

#[tokio::test]
async fn a_bound_is_read_as_the_request_s_locale_writes_it_or_with_a_point() {
    let mut tester = catalogue().await;
    tester.set_header(http::header::ACCEPT_LANGUAGE, "de");
    tester.start::<CataloguePage<false>>(()).await;
    for (from, to) in [("9,99", "60,5"), ("9.99", "60.5")] {
        tester
            .form(FORM)
            .fill("fields:price:from", from)
            .fill("fields:price:to", to)
            .submit_with("apply")
            .await;
        assert_eq!(names(&tester), ["Bucket", "Doormat", "Easel"], "{from} to {to}");
    }
}

#[tokio::test]
async fn without_javascript_the_filters_post_the_page() {
    let mut tester = catalogue().await;
    tester.set_javascript(false);

    tester
        .form(FORM)
        .fill("fields:price:from", "50")
        .submit_with("apply")
        .await;
    assert_eq!(names(&tester), ["Anvil", "Easel"]);
    tester.assert_value("items:filters:form:fields:price:from", "50");
    tester.form(FORM).submit_with("clear").await;
    assert_eq!(names(&tester), ["Anvil", "Bucket", "Candle", "Doormat", "Easel"]);
    tester.assert_value("items:filters:form:fields:price:from", "");
}

#[tokio::test]
async fn filters_that_fold_tell_how_many_apply_and_stay_open() {
    let mut tester = catalogue_of::<true>().await;
    assert!(tester.html().contains(">Filters</summary>"), "{}", tester.html());
    assert!(!tester.html().contains("<details class=\"antilia-collapsible\" open"));

    tester.fire_with("items:filters", "toggle", &[("open", "true")]).await;
    tester
        .form(FORM)
        .fill("fields:name:value", "an")
        .fill("fields:price:from", "10")
        .submit_with("apply")
        .await;
    assert_eq!(names(&tester), ["Anvil"]);
    assert!(tester.html().contains(">Filters (2)</summary>"), "{}", tester.html());
    assert!(
        tester.html().contains("<details class=\"antilia-collapsible\" open"),
        "{}",
        tester.html()
    );

    tester.form(FORM).submit_with("clear").await;
    assert!(tester.html().contains(">Filters</summary>"), "{}", tester.html());
}
