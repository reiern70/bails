//! The facets of a CRUD panel at the side of its table (#875): a group of values for each faceted column, each with
//! how many records hold it, counted by the records under the other choices, which narrow the rows when ticked. The
//! panel's filters show among them, a group each (#896).

use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState, Facet};
use antilia_widgets::table::{Column, TableData};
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
    kind: String,
    active: bool,
    maker: u64,
}

impl Identifiable for Item {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

/// Whether `item` meets every criterion of `filters`, as a database would.
fn keeps(item: &Item, filters: &Filters) -> bool {
    let text = filters.text().to_lowercase();
    (text.is_empty() || item.name.to_lowercase().contains(&text))
        && filters.criteria().all(|(key, criterion)| match (key, criterion) {
            ("name", Criterion::Contains(part)) => item.name.to_lowercase().contains(&part.to_lowercase()),
            ("kind", Criterion::AnyOf(values)) => values.contains(&item.kind),
            ("active", Criterion::Is(active)) => item.active == *active,
            ("maker", Criterion::AnyOf(keys)) => keys.contains(&item.maker.to_string()),
            _ => false,
        })
}

fn maker_name(maker: u64) -> String {
    ["Acme", "Globex"][usize::try_from(maker).unwrap_or(1) - 1].to_owned()
}

fn items() -> MemoryCrud<Item, Filters> {
    let item = |name: &str, kind: &str, active, maker| Item {
        name: name.to_owned(),
        kind: kind.to_owned(),
        active,
        maker,
        ..Item::default()
    };
    MemoryCrud::builder(|item: &mut Item, id| item.id = id)
        .filter(keeps)
        .facet("kind", |item: &Item| Some(item.kind.clone()))
        .facet("active", |item: &Item| {
            Some(if item.active { "yes" } else { "no" }.to_owned())
        })
        .labelled_facet("maker", |item: &Item| {
            Some((item.maker.to_string(), maker_name(item.maker)))
        })
        .records([
            item("Anvil", "tool", true, 1),
            item("Bucket", "tool", false, 2),
            item("Candle", "home", true, 1),
            item("Doormat", "home", true, 2),
            item("Easel", "art", false, 1),
        ])
        .build()
}

const ITEMS: InRequest<MemoryCrud<Item, Filters>> = InRequest::new();

#[template("templates/facets.html")]
struct FacetsView;

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    items: CrudState<Item, Filters>,
}

type View = Loaded<Shop, TableData<Item>>;

struct ShopPage;

impl DataPage for ShopPage {
    type Params = ();
    type State = Shop;
    type Data = TableData<Item>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<TableData<Item>> {
        shop.items.rows(&ITEMS, 25, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        panel([
            Facet::values("kind", "kind").labels([("tool", "Tools"), ("home", "Home")]),
            Facet::yes_no("active", "active"),
            Facet::values("maker", "maker").shown(1),
        ])
    }
}

/// The panel of the items, with `facets`.
fn panel(facets: impl IntoIterator<Item = Facet>) -> Box<dyn Component<View>> {
    let mut items = Crud::new(ITEMS, InState(lens!(Shop => items)), |page: &View| page.data());
    for facet in facets {
        items = items.facet(facet);
    }
    Box::new(FacetsView {
        items: items
            .filter(ColumnFilter::text("name", "name"))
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

/// The shop as on a large table (#900): its kinds counted among the first records, its makers' group collapsed.
struct LargeShopPage;

impl DataPage for LargeShopPage {
    type Params = ();
    type State = Shop;
    type Data = TableData<Item>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<TableData<Item>> {
        shop.items.rows(&ITEMS, 25, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        panel([
            Facet::values("kind", "kind")
                .labels([("tool", "Tools"), ("home", "Home")])
                .rows(2),
            Facet::values("maker", "maker").collapsed(),
        ])
    }
}

async fn shop() -> Tester {
    started::<ShopPage>().await
}

async fn started<P: DataPage<Params = ()>>() -> Tester {
    let texts = Texts::builder()
        .add("en", "name = Name\nkind = Kind\nactive = Active\nmaker = Maker")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ShopPage>("/shop")
        .mount::<LargeShopPage>("/large")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app).with_extension(items());
    tester.start::<P>(()).await;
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

/// The values the group of `facet` shows, each with its count, in their order.
fn counts(tester: &Tester, facet: &str) -> Vec<(String, String)> {
    let html = tester.html();
    let Some(start) = html.find(&format!("id=\"bails-items:facets:form:groups:{facet}:values\"")) else {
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

/// The values the group of `facet` shows checked.
fn checked(tester: &Tester, facet: &str) -> Vec<String> {
    let html = tester.html();
    let start = html
        .find(&format!("id=\"bails-items:facets:form:groups:{facet}:values\""))
        .expect("the group shows");
    let group = &html[start..];
    let group = &group[..group.find("</ul>").unwrap_or(group.len())];
    group
        .split("<input")
        .skip(1)
        .filter(|input| {
            input
                .split_once('>')
                .is_some_and(|(attributes, _)| attributes.contains(" checked"))
        })
        .filter_map(|input| {
            input
                .split("value=\"")
                .nth(1)?
                .split_once('"')
                .map(|(value, _)| value.to_owned())
        })
        .collect()
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
        .collect()
}

const FORM: &str = "items:facets:form";

#[tokio::test]
async fn each_group_shows_its_values_held_most_first_with_their_counts() {
    let tester = shop().await;
    let html = tester.html();
    assert!(html.contains("class=\"antilia-crud-facets\""), "{html}");
    for caption in ["Kind", "Active", "Maker"] {
        assert!(html.contains(&format!(">{caption}<")), "{caption}: {html}");
    }
    assert_eq!(
        counts(&tester, "kind"),
        pairs(&[("Home", "2"), ("Tools", "2"), ("art", "1")])
    );
    assert_eq!(
        counts(&tester, "active"),
        pairs(&[("No", "2"), ("Yes", "3")])
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
    );
    assert_eq!(
        counts(&tester, "maker"),
        pairs(&[("Acme", "3")]),
        "its first value alone"
    );
    tester.assert_no_attribute("items:facets:form:groups:maker:more", "hidden");
    tester.assert_attribute("items:facets:form:groups:kind:more", "hidden", "hidden");
    assert_eq!(names(&tester), ["Anvil", "Bucket", "Candle", "Doormat", "Easel"]);
}

#[tokio::test]
async fn ticked_values_narrow_the_rows_and_the_other_groups_counts() {
    let mut tester = shop().await;

    tester
        .form(FORM)
        .select_many("groups:kind:values", &["tool", "art"])
        .submit_with("apply")
        .await;
    assert_eq!(names(&tester), ["Anvil", "Bucket", "Easel"], "any value of a group");
    assert_eq!(
        counts(&tester, "kind"),
        pairs(&[("Home", "2"), ("Tools", "2"), ("art", "1")]),
        "a group's own choices leave its counts alone"
    );
    assert_eq!(counts(&tester, "active"), pairs(&[("No", "2"), ("Yes", "1")]));

    tester
        .form(FORM)
        .select_many("groups:active:values", &["no"])
        .submit_with("apply")
        .await;
    assert_eq!(names(&tester), ["Bucket", "Easel"], "every group's");
    tester.reload().await;
    assert_eq!(names(&tester), ["Bucket", "Easel"]);
    assert_eq!(
        counts(&tester, "kind"),
        pairs(&[("art", "1"), ("Tools", "1")]),
        "under the other group's choice"
    );
    assert_eq!(checked(&tester, "kind"), ["art", "tool"]);
}

#[tokio::test]
async fn a_tick_narrows_the_rows_by_ajax() {
    let mut tester = shop().await;

    tester
        .fire_with(
            "items:facets:form:groups:active:values",
            "input",
            &[("groups:active:values", "yes")],
        )
        .await;
    tester.assert_updated("items:facets:form");
    tester.assert_updated("items:chips");
    tester.assert_updated("items:table");
    assert_eq!(names(&tester), ["Anvil", "Candle", "Doormat"]);
    assert_eq!(counts(&tester, "kind"), pairs(&[("Home", "2"), ("Tools", "1")]));
}

#[tokio::test]
async fn the_chosen_values_show_as_chips_that_take_them_away() {
    let mut tester = shop().await;
    tester.assert_invisible("items:chips:clear");

    tester
        .form(FORM)
        .select_many("groups:kind:values", &["home"])
        .submit_with("apply")
        .await;
    tester
        .fire_with(
            "items:facets:form:groups:maker:values",
            "input",
            &[("groups:maker:values", "2")],
        )
        .await;
    assert_eq!(names(&tester), ["Doormat"]);
    tester.assert_text("items:chips:chip:0:caption", "Kind");
    tester.assert_text("items:chips:chip:0:text", "Home");
    tester.assert_text("items:chips:chip:1:text", "Globex");
    tester.assert_visible("items:chips:clear");

    tester.click("items:chips:chip:0:remove").await;
    assert_eq!(names(&tester), ["Bucket", "Doormat"]);
    tester.assert_text("items:chips:chip:0:text", "Globex");

    tester.click("items:chips:clear").await;
    assert_eq!(names(&tester), ["Anvil", "Bucket", "Candle", "Doormat", "Easel"]);
    tester.assert_invisible("items:chips:clear");
}

#[tokio::test]
async fn more_shows_the_rest_of_a_group() {
    let mut tester = shop().await;

    tester.form(FORM).submit_with("groups:maker:more").await;
    assert_eq!(counts(&tester, "maker"), pairs(&[("Acme", "3"), ("Globex", "2")]));
    tester.assert_visible("items:facets:form:groups:maker:less");
    tester.form(FORM).submit_with("groups:maker:less").await;
    assert_eq!(counts(&tester, "maker"), pairs(&[("Acme", "3")]));
}

#[tokio::test]
async fn without_javascript_the_facets_post_the_page() {
    let mut tester = shop().await;
    tester.set_javascript(false);

    tester
        .form(FORM)
        .select_many("groups:kind:values", &["home"])
        .submit_with("apply")
        .await;
    assert_eq!(names(&tester), ["Candle", "Doormat"]);
    assert_eq!(checked(&tester, "kind"), ["home"]);
    tester.click("items:chips:clear").await;
    assert_eq!(names(&tester), ["Anvil", "Bucket", "Candle", "Doormat", "Easel"]);
}

#[tokio::test]
async fn a_value_sent_for_yes_or_no_is_yes_or_no() {
    let mut tester = shop().await;

    tester
        .fire_with(
            "items:facets:form:groups:active:values",
            "input",
            &[("groups:active:values", "maybe"), ("groups:active:values", "yes")],
        )
        .await;
    assert_eq!(names(&tester), ["Anvil", "Candle", "Doormat"]);
    tester
        .form(FORM)
        .select_many("groups:active:values", &["yes", "no"])
        .submit_with("apply")
        .await;
    assert_eq!(
        names(&tester),
        ["Anvil", "Bucket", "Candle", "Doormat", "Easel"],
        "both keep every row"
    );
}

#[tokio::test]
async fn the_filters_show_among_the_facets_as_groups_of_their_own() {
    let tester = shop().await;
    let html = tester.html();
    assert!(
        !html.contains("antilia-crud-filters-form"),
        "no form above the table: {html}"
    );
    let facets = &html[html.find("class=\"antilia-crud-facets\"").expect("the facets show")..];
    let facets = &facets[..facets.find("</aside>").expect("the facets end")];
    let group = facets
        .find("antilia-crud-facet antilia-crud-facet-filter")
        .expect("the filter's group");
    assert!(
        facets[group..].starts_with("antilia-crud-facet antilia-crud-facet-filter\" open "),
        "{facets}"
    );
    assert!(
        facets[group..].contains("<summary class=\"antilia-crud-facet-caption\">Name</summary>"),
        "{facets}"
    );
    assert!(
        facets.contains("id=\"bails-items:facets:form:filters:name:field:value\""),
        "{facets}"
    );
    assert!(
        facets.find("groups:kind").expect("the facet's group") < group,
        "the facets first"
    );
}

#[tokio::test]
async fn one_button_applies_the_filters_and_the_facets() {
    let mut tester = shop().await;

    tester
        .form(FORM)
        .fill("filters:name:field:value", "an")
        .select_many("groups:active:values", &["yes"])
        .submit_with("apply")
        .await;
    tester.assert_updated("items:facets:form");
    tester.assert_updated("items:table");
    assert_eq!(names(&tester), ["Anvil", "Candle"]);
    assert_eq!(
        counts(&tester, "active"),
        pairs(&[("Yes", "2")]),
        "counted under the filter"
    );
    tester.assert_value("items:facets:form:filters:name:field:value", "an");

    tester
        .fire_with(
            "items:facets:form:groups:maker:values",
            "input",
            &[("groups:maker:values", "1")],
        )
        .await;
    assert_eq!(names(&tester), ["Anvil", "Candle"], "a tick keeps the filter");

    tester.reload().await;
    assert_eq!(names(&tester), ["Anvil", "Candle"]);
}

#[tokio::test]
async fn clear_all_takes_the_filters_away_too() {
    let mut tester = shop().await;
    tester.set_javascript(false);

    tester
        .form(FORM)
        .fill("filters:name:field:value", "bucket")
        .submit_with("apply")
        .await;
    assert_eq!(names(&tester), ["Bucket"]);
    tester.assert_visible("items:chips:clear");

    tester.click("items:chips:clear").await;
    assert_eq!(names(&tester), ["Anvil", "Bucket", "Candle", "Doormat", "Easel"]);
    tester.assert_value("items:facets:form:filters:name:field:value", "");
    tester.assert_invisible("items:chips:clear");
}

/// What the search box of the group of `facet` suggests for `term`, as its module asks for it (#898).
async fn suggested(tester: &mut Tester, facet: &str, term: &str) -> String {
    const META: &str = "<meta name=\"bails-state\" content=\"";
    let url = tester
        .element(&format!("items:facets:form:groups:{facet}:search"))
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

#[tokio::test]
async fn a_group_with_more_values_than_it_shows_has_a_search_box() {
    let tester = shop().await;
    tester.assert_no_attribute("items:facets:form:groups:maker:search", "hidden");
    tester.assert_attribute("items:facets:form:groups:kind:search", "hidden", "hidden");
    tester.assert_attribute("items:facets:form:groups:active:search", "hidden", "hidden");
    let html = tester.html();
    assert!(html.contains("aria-label=\"Search the values\""), "{html}");
}

#[tokio::test]
async fn the_search_box_suggests_the_values_the_server_finds_with_their_counts() {
    let mut tester = shop().await;
    assert_eq!(
        suggested(&mut tester, "maker", "GLOB").await,
        r#"[{"id":"2","label":"Globex","fields":{"count":"2"}}]"#,
        "by its label, regardless of case"
    );
    assert_eq!(suggested(&mut tester, "maker", "zz").await, "[]");

    tester
        .form(FORM)
        .select_many("groups:kind:values", &["home"])
        .submit_with("apply")
        .await;
    assert_eq!(
        suggested(&mut tester, "maker", "e").await,
        r#"[{"id":"1","label":"Acme","fields":{"count":"1"}},{"id":"2","label":"Globex","fields":{"count":"1"}}]"#,
        "counted under the other groups' choices"
    );
}

#[tokio::test]
async fn a_value_picked_in_the_search_box_is_chosen_and_a_chip() {
    let mut tester = shop().await;
    tester
        .form(FORM)
        .select_many("groups:kind:values", &["home"])
        .submit_with("apply")
        .await;

    tester
        .fire_with(
            "items:facets:form:groups:maker:search",
            "change",
            &[("groups:maker:search", r#"[{"id":"2","label":"Globex"}]"#)],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    tester.assert_updated("items:facets:form");
    tester.assert_updated("items:chips");
    tester.assert_updated("items:table");
    assert_eq!(names(&tester), ["Doormat"]);
    tester.assert_text("items:chips:chip:1:text", "Globex");
    assert_eq!(
        counts(&tester, "maker"),
        pairs(&[("Acme", "1"), ("Globex", "1")]),
        "the value picked shows after those shown, with its count"
    );
    assert_eq!(checked(&tester, "maker"), ["2"]);
}

#[tokio::test]
async fn the_search_box_refuses_a_value_no_record_holds() {
    for sent in ["9", "", "1, 2"] {
        let mut tester = shop().await;
        tester
            .fire_with(
                "items:facets:form:groups:maker:search",
                "change",
                &[("groups:maker:search", sent)],
            )
            .await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn a_large_table_counts_the_first_records_at_least() {
    let tester = started::<LargeShopPage>().await;
    assert_eq!(
        counts(&tester, "kind"),
        pairs(&[("Tools", "2+"), ("Home", "1+")]),
        "the first two records, and one more"
    );
}

#[tokio::test]
async fn a_collapsed_group_counts_once_opened() {
    let mut tester = started::<LargeShopPage>().await;
    let group = "items:facets:form:groups:maker";
    tester.assert_no_attribute(group, "open");
    tester.assert_attribute(group, "data-antilia-expanded", "false");
    assert_eq!(counts(&tester, "maker"), pairs(&[]), "nothing counted while closed");

    tester.fire_with(group, "toggle", &[("open", "true")]).await;
    tester.assert_updated(group);
    assert_eq!(counts(&tester, "maker"), pairs(&[("Acme", "3"), ("Globex", "2")]));
    tester.reload().await;
    tester.assert_attribute(group, "open", "open");
    assert_eq!(
        counts(&tester, "maker"),
        pairs(&[("Acme", "3"), ("Globex", "2")]),
        "kept in the panel"
    );

    tester.fire_with(group, "toggle", &[("open", "false")]).await;
    tester.reload().await;
    tester.assert_no_attribute(group, "open");
    assert_eq!(counts(&tester, "maker"), pairs(&[]));
}

#[tokio::test]
async fn a_value_chosen_in_a_closed_group_keeps_its_label() {
    let mut tester = started::<LargeShopPage>().await;
    tester
        .fire_with(
            "items:facets:form:groups:maker:values",
            "input",
            &[("groups:maker:values", "2")],
        )
        .await;
    assert_eq!(names(&tester), ["Bucket", "Doormat"]);
    tester.assert_text("items:chips:chip:0:text", "Globex");
}
