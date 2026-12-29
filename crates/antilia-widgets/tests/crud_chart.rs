//! The tabs Table and Chart of a CRUD panel (#881): the chart groups the records the search and the filters keep, as
//! the provider counts, sums or averages them, and a click on a bar shows the table filtered to its group.

use antilia_widgets::crud::{Charting, ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::table::{Column, TableData};
use antilia_widgets::{Notifications, WidgetTextsExt, WidgetsExt, fields};
use bails::data::{Criterion, Filters, Groups, Identifiable, InRequest, MemoryCrud};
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
}

impl Identifiable for Item {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

/// Whether `item` meets every criterion of `filters`, as a database would.
fn keeps(item: &Item, filters: &Filters) -> bool {
    filters.criteria().all(|(key, criterion)| match (key, criterion) {
        ("kind", Criterion::AnyOf(values)) => values.contains(&item.kind),
        ("active", Criterion::Is(active)) => item.active == *active,
        ("added", Criterion::Dates(from, to)) => {
            from.as_ref().is_none_or(|from| item.added.as_str() >= from.as_str())
                && to.as_ref().is_none_or(|to| item.added.as_str() <= to.as_str())
        }
        _ => false,
    })
}

fn items() -> MemoryCrud<Item, Filters> {
    let item = |name: &str, price, kind: &str, added: &str, active| Item {
        name: name.to_owned(),
        price,
        kind: kind.to_owned(),
        added: added.to_owned(),
        active,
        ..Item::default()
    };
    MemoryCrud::builder(|item: &mut Item, id| item.id = id)
        .filter(keeps)
        .group("kind", |item: &Item| Some(item.kind.clone()))
        .group("added", |item: &Item| Some(item.added.clone()))
        .measure("price", |item: &Item| {
            #[allow(clippy::cast_precision_loss)]
            Some(item.price as f64)
        })
        .records([
            item("Anvil", 120, "tool", "2026-01-10", true),
            item("Bucket", 15, "tool", "2026-03-05", false),
            item("Candle", 4, "home", "2026-03-20", true),
            item("Doormat", 25, "home", "2026-09-01", true),
            item("Easel", 60, "art", "2026-11-30", false),
        ])
        .build()
}

const ITEMS: InRequest<MemoryCrud<Item, Filters>> = InRequest::new();

#[template("templates/catalogue.html")]
struct CatalogueView;

#[derive(Default, Serialize, Deserialize)]
struct Catalogue {
    items: CrudState<Item, Filters>,
}

struct Shown {
    rows: TableData<Item>,
    groups: Groups,
}

type View = Loaded<Catalogue, Shown>;

struct CataloguePage;

impl DataPage for CataloguePage {
    type Params = ();
    type State = Catalogue;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Catalogue> {
        Ok(Catalogue::default())
    }

    async fn load(catalogue: &Catalogue, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            rows: catalogue.items.rows(&ITEMS, 25, cx).await?,
            groups: catalogue.items.groups(&ITEMS, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(CatalogueView {
            notifications: Notifications::new(),
            items: Crud::new(ITEMS, InState(lens!(Catalogue => items)), |page: &View| {
                &page.data().rows
            })
            .filter(ColumnFilter::values(
                "kind",
                "kind",
                [("tool", "Tools"), ("home", "Home"), ("art", "Art")],
            ))
            .filter(ColumnFilter::yes_no("active", "active"))
            .chart(
                Charting::new()
                    .by("kind", "Kind")
                    .by_date("added", "Added")
                    .number("price", "Price"),
                |page: &View| &page.data().groups,
            )
            .with_children(catalogue_view::Items {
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
    let texts = Texts::builder()
        .add("en", "name = Name\nkind = Kind\nactive = Active")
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
    tester.start::<CataloguePage>(()).await;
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

/// The labels of the bars or points the chart shows, as `label: value`, in their order.
fn drawn(tester: &Tester) -> Vec<String> {
    let html = tester.html();
    let Some((_, chart)) = html.split_once("antilia-chart-svg") else {
        return Vec::new();
    };
    chart
        .split("<title>")
        .skip(1)
        .filter_map(|rest| rest.split_once("</title>").map(|(title, _)| title.to_owned()))
        .collect()
}

/// The event of the link of the chart's point keyed `key`, in hexadecimal.
fn point(key: &str) -> String {
    let hex: String = key.bytes().map(|byte| format!("{byte:02x}")).collect();
    format!("point-{hex}")
}

/// The `href` of the link of the chart's point keyed `key`, which the client and a browser without it follow.
fn link(tester: &Tester, key: &str) -> String {
    let target = format!("e={CHART}.{}~", point(key));
    let html = tester.html();
    html.match_indices("href=\"")
        .map(|(at, start)| {
            let rest = &html[at + start.len()..];
            rest[..rest.find('"').expect("the href ends")].replace("&amp;", "&")
        })
        .find(|href| href.contains(&target))
        .unwrap_or_else(|| panic!("no link of the point {key}"))
}

const CHART: &str = "items:table:chart";
const CHART_FORM: &str = "items:table:form";

#[tokio::test]
async fn the_panel_shows_its_table_and_the_tab_of_its_chart() {
    let tester = catalogue().await;
    let html = tester.html();
    assert!(html.contains("class=\"antilia-crud-views\""), "{html}");
    assert!(html.contains(">Chart<"), "{html}");
    assert!(!html.contains("antilia-chart-svg"), "{html}");
    assert_eq!(names(&tester), ["Anvil", "Bucket", "Candle", "Doormat", "Easel"]);
    tester.assert_attribute("items:views:table", "aria-selected", "true");
}

#[tokio::test]
async fn the_chart_counts_the_groups_of_the_first_column() {
    let mut tester = catalogue().await;
    tester.click("items:views:chart").await;
    tester.assert_updated("items");
    assert_eq!(drawn(&tester), ["home: 2", "tool: 2", "art: 1"]);
    assert!(tester.html().contains("class=\"antilia-chart-bar\""));
    tester.assert_attribute("items:views:chart", "aria-selected", "true");
    assert!(names(&tester).is_empty(), "the table is not shown");
}

#[tokio::test]
async fn the_form_groups_dates_by_month_and_sums_a_number() {
    let mut tester = catalogue().await;
    tester.click("items:views:chart").await;
    tester
        .form(CHART_FORM)
        .select("by", "added:month")
        .select("measure", "sum:price")
        .submit_with("show")
        .await;
    tester.assert_updated("items:table");
    assert_eq!(
        drawn(&tester),
        ["2026-01: 120", "2026-03: 19", "2026-09: 25", "2026-11: 60"]
    );
    assert!(tester.html().contains("class=\"antilia-chart-line\""));
    tester
        .form(CHART_FORM)
        .select("by", "kind")
        .select("measure", "average:price")
        .submit_with("show")
        .await;
    assert_eq!(drawn(&tester), ["tool: 67.5", "art: 60", "home: 14.5"]);
}

#[tokio::test]
async fn the_chart_groups_what_the_filters_keep() {
    let mut tester = catalogue().await;
    tester.click("items:views:chart").await;
    tester
        .form("items:filters:form")
        .select("fields:active:value", "yes")
        .submit_with("apply")
        .await;
    assert_eq!(drawn(&tester), ["home: 2", "tool: 1"]);
}

#[tokio::test]
async fn a_click_on_a_bar_shows_the_table_filtered_to_its_group() {
    let mut tester = catalogue().await;
    tester.click("items:views:chart").await;
    let url = link(&tester, "tool");
    tester.get(&url).await;
    assert_eq!(names(&tester), ["Anvil", "Bucket"]);
    tester.assert_attribute("items:views:table", "aria-selected", "true");
    tester.assert_contains("name=\"fields:kind:choices\" value=\"tool\" checked>");
    tester.assert_not_contains("value=\"home\" checked>");

    tester.click("items:views:chart").await;
    assert_eq!(drawn(&tester), ["tool: 2"], "the chart keeps the filter");
}

#[tokio::test]
async fn a_click_on_a_month_filters_its_days() {
    let mut tester = catalogue().await;
    tester.click("items:views:chart").await;
    tester
        .form(CHART_FORM)
        .select("by", "added:month")
        .submit_with("show")
        .await;
    let url = link(&tester, "2026-03");
    tester.get(&url).await;
    assert_eq!(names(&tester), ["Bucket", "Candle"]);
}

#[tokio::test]
async fn a_link_to_a_point_the_chart_did_not_write_is_refused() {
    let mut tester = catalogue().await;
    tester.click("items:views:chart").await;
    let home = link(&tester, "home");
    tester.get(&home.replace(&point("home"), &point("garden"))).await;
    tester.assert_status(StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn without_javascript_the_tabs_and_the_bars_are_links() {
    let mut tester = catalogue().await;
    tester.set_javascript(false);
    tester.click("items:views:chart").await;
    assert_eq!(drawn(&tester), ["home: 2", "tool: 2", "art: 1"]);
    assert!(
        tester.html().contains("<a class=\"antilia-chart-link\" href=\""),
        "{}",
        tester.html()
    );
    let url = link(&tester, "art");
    tester.get(&url).await;
    assert_eq!(names(&tester), ["Easel"]);
}

#[tokio::test]
async fn the_style_sheet_of_the_chart_is_served() {
    let mut tester = catalogue().await;
    let html = tester.html();
    let start = html
        .find("/_bails/widgets/chart")
        .expect("the page asks for the chart's style sheet");
    let url = html[start..].split('"').next().unwrap().to_owned();
    tester.get(&url).await;
    tester.assert_status(StatusCode::OK);
}

#[tokio::test]
async fn the_axis_of_a_count_has_whole_numbers_alone() {
    let mut tester = catalogue().await;
    tester.click("items:views:chart").await;
    assert_eq!(drawn(&tester), ["home: 2", "tool: 2", "art: 1"]);
    tester.assert_not_contains(">0.5</text>");
    tester.assert_not_contains(">1.5</text>");
    tester.assert_contains(">1</text>");
}
