//! The tab Groups of a CRUD panel (#883): the records the search and the filters keep, grouped by a column, each
//! group closed with its count and the sum of a number; opening one shows its rows in the panel's table, paged.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use antilia_widgets::crud::{Charting, ColumnFilter, Columns, Crud, CrudState, EDIT_ACTION};
use antilia_widgets::table::{ACTION_EVENT, Column, TableData};
use antilia_widgets::{Notifications, WidgetTextsExt, WidgetsExt, fields};
use bails::data::{Criterion, Filters, Groups, Identifiable, InRequest, MemoryCrud};
use bails::table::TableTextsExt;
use bails::{
    App, Component, ComponentPath, Container, DataPage, InState, Loaded, Mode, PageContext, Result, TextField, Texts,
    lens, template,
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

const NAMES: [&str; 7] = ["Anvil", "Bucket", "Chisel", "Doormat", "Easel", "Funnel", "Gimlet"];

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
            item("Chisel", 30, "tool", "2026-03-20", true),
            item("Doormat", 25, "home", "2026-09-01", true),
            item("Easel", 60, "art", "2026-11-30", false),
            item("Funnel", 5, "home", "2026-03-11", true),
            item("Gimlet", 8, "tool", "2026-01-15", true),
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

const PER_PAGE: u64 = 2;

struct CataloguePage;

/// How often a test's page read its rows and groups.
#[derive(Clone, Default)]
struct Loads(Arc<AtomicU64>);

impl DataPage for CataloguePage {
    type Params = ();
    type State = Catalogue;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Catalogue> {
        Ok(Catalogue::default())
    }

    async fn load(catalogue: &Catalogue, cx: &PageContext<'_>) -> Result<Shown> {
        if let Some(Loads(loads)) = cx.extension::<Loads>() {
            loads.fetch_add(1, Ordering::Relaxed);
        }
        Ok(Shown {
            rows: catalogue.items.rows(&ITEMS, PER_PAGE, cx).await?,
            groups: catalogue.items.groups(&ITEMS, cx).await?,
        })
    }

    async fn load_for_event(
        catalogue: &Catalogue,
        target: &ComponentPath,
        cx: &PageContext<'_>,
    ) -> Result<Option<Shown>> {
        let rows = catalogue
            .items
            .rows_for_event(&ITEMS, PER_PAGE, "items", target, cx)
            .await?;
        Ok(rows.map(|rows| Shown {
            rows,
            groups: Groups::default(),
        }))
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(CatalogueView {
            notifications: Notifications::new(),
            items: Crud::new(ITEMS, InState(lens!(Catalogue => items)), |page: &View| {
                &page.data().rows
            })
            .rows_per_page(PER_PAGE)
            .filter(ColumnFilter::yes_no("active", "active"))
            .grouped(
                Charting::new()
                    .by("kind", "Kind")
                    .by_date("added", "Added")
                    .number("price", "Price")
                    .most(2),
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
        .add("en", "name = Name\nkind = Kind\nactive = Active\nPrice = Price")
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
    NAMES
        .into_iter()
        .filter(|name| tester.html().contains(&format!(">{name}<")))
        .collect()
}

/// The groups the panel shows, each as its texts joined by `|`, in their order.
fn groups(tester: &Tester) -> Vec<String> {
    tester
        .html()
        .split("<li class=\"antilia-crud-group")
        .skip(1)
        .map(|item| {
            let item = &item[..item.find("</li>").expect("the group ends")];
            let mut texts = Vec::new();
            for part in item.split('>').skip(1) {
                let text = part.split('<').next().unwrap_or_default().trim();
                if !text.is_empty() {
                    texts.push(text.replace("&#x2D;", "-"));
                }
            }
            texts.join("|")
        })
        .collect()
}

/// The event of the link of the group of `value`, in hexadecimal.
fn group(value: &str) -> String {
    let hex: String = value.bytes().map(|byte| format!("{byte:02x}")).collect();
    format!("group-{hex}")
}

/// The `href` of the link of the group of `value`, which the client and a browser without it follow.
fn link(tester: &Tester, value: &str) -> String {
    let event = group(value);
    let html = tester.html();
    html.match_indices("href=\"")
        .map(|(at, start)| {
            let rest = &html[at + start.len()..];
            rest[..rest.find('"').expect("the href ends")].replace("&amp;", "&")
        })
        .find(|href| href.contains(&format!(".{event}~")))
        .unwrap_or_else(|| panic!("no link of the group {value}: {html}"))
}

async fn open(tester: &mut Tester, value: &str) {
    let url = link(tester, value);
    tester.get(&url).await;
    tester.assert_status(StatusCode::OK);
}

#[tokio::test]
async fn the_tab_groups_shows_the_groups_closed_with_count_and_sum() {
    let mut tester = catalogue().await;
    assert!(tester.html().contains(">Groups<"), "{}", tester.html());
    assert!(!tester.html().contains(">Chart<"), "no chart was asked for");
    tester.click("items:views:groups").await;
    tester.assert_updated("items");
    tester.assert_attribute("items:views:groups", "aria-selected", "true");
    assert_eq!(
        groups(&tester),
        ["tool|4 rows|Sum of Price: 173", "home|2 rows|Sum of Price: 30"]
    );
    assert!(names(&tester).is_empty(), "no group is open");
    tester.assert_contains("The 2 largest groups");
}

#[tokio::test]
async fn opening_a_group_shows_its_rows_paged_and_closing_it_hides_them() {
    let mut tester = catalogue().await;
    tester.click("items:views:groups").await;
    open(&mut tester, "tool").await;
    assert_eq!(names(&tester), ["Anvil", "Bucket"]);
    tester.assert_contains("aria-expanded=\"true\"");
    tester
        .fire_with("items:table", ACTION_EVENT, &[("action", "_bails-next")])
        .await;
    assert_eq!(names(&tester), ["Chisel", "Gimlet"], "the second page of the group's");
    tester.reload().await;
    assert_eq!(names(&tester), ["Chisel", "Gimlet"], "the same state");

    open(&mut tester, "home").await;
    assert_eq!(
        names(&tester),
        ["Doormat", "Funnel"],
        "another group, from its first page"
    );
    let html = tester.html();
    let table = html.find("antilia-crud-table").expect("the table shows");
    assert!(
        html.find(">home<").expect("home shows") < table,
        "the rows under their group"
    );

    open(&mut tester, "home").await;
    assert!(names(&tester).is_empty(), "closed again");
    assert_eq!(groups(&tester).len(), 2);
}

#[tokio::test]
async fn the_filters_apply_to_the_groups_and_to_their_rows() {
    let mut tester = catalogue().await;
    tester.click("items:views:groups").await;
    tester
        .form("items:filters:form")
        .select("fields:active:value", "yes")
        .submit_with("apply")
        .await;
    assert_eq!(
        groups(&tester),
        ["tool|3 rows|Sum of Price: 158", "home|2 rows|Sum of Price: 30"]
    );
    open(&mut tester, "tool").await;
    assert_eq!(names(&tester), ["Anvil", "Chisel"]);
    tester
        .fire_with("items:table", ACTION_EVENT, &[("action", "_bails-next")])
        .await;
    assert_eq!(names(&tester), ["Gimlet"], "Bucket is not active");
}

#[tokio::test]
async fn the_form_groups_by_month_and_a_row_opens_from_its_group() {
    let mut tester = catalogue().await;
    tester.click("items:views:groups").await;
    tester
        .form("items:groups:form")
        .select("by", "added:month")
        .submit_with("show")
        .await;
    assert_eq!(
        groups(&tester),
        ["2026-09|One row|Sum of Price: 25", "2026-11|One row|Sum of Price: 60"],
        "the latest months"
    );
    open(&mut tester, "2026-11").await;
    assert_eq!(names(&tester), ["Easel"]);
    tester
        .fire_with("items:table", ACTION_EVENT, &[("action", EDIT_ACTION), ("key", "5")])
        .await;
    tester.assert_contains("value=\"Easel\"");
}

#[tokio::test]
async fn choosing_what_to_group_by_does_not_read_the_former_groups() {
    let loads = Loads::default();
    let mut tester = catalogue().await.with_extension(loads.clone());
    let read = || loads.0.swap(0, Ordering::Relaxed);
    tester.click("items:views:groups").await;
    assert_eq!(read(), 1, "the tab");
    let form = tester.form("items:groups:form").select("by", "added:month");
    form.submit_with("show").await;
    assert_eq!(
        groups(&tester),
        ["2026-09|One row|Sum of Price: 25", "2026-11|One row|Sum of Price: 60"]
    );
    assert_eq!(read(), 1, "the groups chosen alone (#1806)");
    open(&mut tester, "2026-11").await;
    assert_eq!(names(&tester), ["Easel"]);
    assert_eq!(
        read(),
        2,
        "a group is found among those shown, and then its rows are read"
    );
}

#[tokio::test]
async fn a_link_to_a_group_the_panel_did_not_write_is_refused() {
    let mut tester = catalogue().await;
    tester.click("items:views:groups").await;
    let home = link(&tester, "home");
    tester.get(&home.replace(&group("home"), &group("garden"))).await;
    tester.assert_status(StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn without_javascript_the_groups_are_links() {
    let mut tester = catalogue().await;
    tester.set_javascript(false);
    tester.click("items:views:groups").await;
    tester.assert_contains("<a class=\"antilia-crud-group-name\" href=\"");
    open(&mut tester, "home").await;
    assert_eq!(names(&tester), ["Doormat", "Funnel"]);
}
