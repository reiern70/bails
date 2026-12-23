//! The showcase's CRUD demo, `/crud`: a shop's products, driven with the tester on a database of SQLite in memory, its own for each test: the catalogue
//! listed ten products a page in the panel's table, searched by name and category, sorted and paged; a new product added,
//! one edited and one deleted in the panel's dialogs; input the form or the panel refuses, which keeps the dialog
//! open; a product someone else changed since it was opened, which is not overwritten; keys that are not those of the
//! rows shown; the line above the panel, which counts what the panel announces it wrote; the page in Spanish; and the
//! same without JavaScript.

use antilia_widgets::crud::{DELETE_ACTION, EDIT_ACTION, NEW_ACTION};
use antilia_widgets::table::{ACTION_EVENT, TOP_CALL, link_event};
use bails::Mode;
use bails_sqlx::sqlx::sqlite::SqlitePool;
use bails_sqlx::sqlx::{self, FromRow, Row};
use bails_test::{StatusCode, Tester};
use rust_decimal::Decimal;
use showcase::crud::{Chosen, CrudPage};
use showcase::product::{CATALOGUE, Category, Product, database, product, products};
use showcase::{app_with_products, texts};

/// A tester of the shop's page, with the client, on a new database, which it gives too.
async fn shop() -> (Tester, SqlitePool) {
    let pool = database().await;
    let tester = shop_of(&pool).await;
    (tester, pool)
}

/// Another browser on the database of `pool`.
async fn shop_of(pool: &SqlitePool) -> Tester {
    let mut tester = Tester::new(app_with_products(Mode::Development, products(pool.clone())));
    tester.start::<CrudPage>(Chosen::default()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The product of the database with `id`, if there is one, with its version.
async fn stored(pool: &SqlitePool, id: i64) -> Option<(Product, i64)> {
    let row = sqlx::query("SELECT * FROM product WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
        .expect("SQLite answers")?;
    Some((Product::from_row(&row).expect("a product"), row.get("version")))
}

/// How many products the database has.
async fn count(pool: &SqlitePool) -> i64 {
    sqlx::query("SELECT COUNT(*) FROM product")
        .fetch_one(pool)
        .await
        .expect("SQLite answers")
        .get(0)
}

/// Whether the dialog at `path` is open.
fn is_open(tester: &Tester, path: &str) -> bool {
    // The server writes the text of its cross only while it is open.
    let element = tester.element(path).unwrap_or_else(|| panic!("no element at {path}"));
    element.attribute("data-close-label").is_some()
}

/// The keys of the rows the panel's table shows, in their order.
fn keys(tester: &Tester) -> Vec<i64> {
    const ROW: &str = "<tr id=\"bails-tabs:products:crud:table-row-";
    let html = tester.html();
    html.match_indices(ROW)
        .map(|(at, _)| {
            let rest = &html[at + ROW.len()..];
            rest[..rest.find('"').expect("the row's id ends")]
                .parse()
                .expect("a key")
        })
        .collect()
}

/// What the navigation of the panel's table says it shows.
fn label(tester: &Tester) -> String {
    const LABEL: &str = "<div data-bails-navigation=\"label\" role=\"status\">";
    let html = tester.html();
    let table = html
        .find("id=\"bails-tabs:products:crud:table\"")
        .expect("the products' tab has its table");
    let start = table + html[table..].find(LABEL).expect("the table has its navigation") + LABEL.len();
    html[start..start + html[start..].find('<').expect("the label ends")].to_owned()
}

/// Sends the data table the row action `action` of the row with `key`, as a click on its button does.
async fn act(tester: &mut Tester, action: &str, key: &str) {
    tester
        .fire_with(
            "tabs:products:crud:table",
            ACTION_EVENT,
            &[("action", action), ("key", key)],
        )
        .await;
}

/// Sends the table of the tab `tab` its action «New», as a click on it in the navigation does.
async fn open_new(tester: &mut Tester, tab: &str) {
    tester
        .fire_with(
            &format!("tabs:{tab}:crud:table"),
            ACTION_EVENT,
            &[("action", NEW_ACTION), ("key", "")],
        )
        .await;
}

/// The title of «New» in the navigation of the table of the tab `tab`.
fn title_of_new(tester: &Tester, tab: &str) -> String {
    let path = format!("tabs:{tab}:crud:table");
    let table = tester.element(&path).expect("the tab has its table");
    let html = table.html();
    let at = html
        .find(&format!("data-dt-action=\"{NEW_ACTION}\""))
        .expect("the navigation has «New»");
    let tag = &html[html[..at].rfind('<').expect("its tag starts")..];
    let tag = &tag[..tag.find('>').expect("its tag ends")];
    let (_, title) = tag.split_once(" title=\"").expect("it has a title");
    title[..title.find('"').expect("the title ends")].to_owned()
}

/// The link of the action `action` of the row with `key` in the panel's table, as the browser follows it without
/// JavaScript.
fn link(tester: &Tester, action: &str, key: &str) -> String {
    link_of(tester, action, Some(key))
}

/// The link of the action `action`, of the row with `key` or of the table, in the panel's table.
fn link_of(tester: &Tester, action: &str, key: Option<&str>) -> String {
    let target = format!("e=tabs:products:crud:table.{}~", link_event(action, key));
    let html = tester.html();
    html.match_indices("href=\"")
        .map(|(at, _)| {
            let rest = &html[at + "href=\"".len()..];
            &rest[..rest.find('"').expect("the link's href ends")]
        })
        .find(|href| href.contains(&target))
        .unwrap_or_else(|| panic!("no link {action} of the row {key:?}"))
        .replace("&amp;", "&")
}

/// The notifications the server writes in the stack of the render (#278): those of the Ajax answer's update of the
/// notifications, or of the page.
fn notified(tester: &Tester) -> Vec<(String, String)> {
    // The stack of the render, in the Ajax answer's update of it, or in the page.
    let incoming = "bails:path=\"notifications:dismiss:incoming\"";
    let html = match tester
        .ajax_answer()
        .filter(|answer| answer.redirect.is_none() && !answer.reload)
    {
        Some(answer) => answer
            .updates
            .iter()
            .find_map(|update| update.html.split_once(incoming).map(|(_, rest)| rest.to_owned()))
            .unwrap_or_default(),
        None => tester
            .element("notifications:dismiss:incoming")
            .map(|element| element.html().to_owned())
            .unwrap_or_default(),
    };
    let html = html.split("<template").next().unwrap_or_default();
    let between = |text: &str, start: &str, end: &str| {
        text.split_once(start)
            .and_then(|(_, rest)| rest.split_once(end))
            .map_or(String::new(), |(inside, _)| inside.to_owned())
    };
    html.split("<div class=\"antilia-notification ")
        .skip(1)
        .map(|notification| {
            let kind = between(notification, "data-type=\"", "\"");
            let body = between(notification, "class=\"antilia-notification-body\">", "</div>");
            (
                kind,
                body.replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&quot;", "\"")
                    .replace("&#39;", "'")
                    .replace("&amp;", "&"),
            )
        })
        .collect()
}

/// Whether the last answer renders the panel's table again.
fn reloads(tester: &Tester) -> bool {
    tester.assert_updated("tabs:products:crud:table");
    tester.calls().iter().any(|call| {
        call.name == TOP_CALL && call.args[0] == serde_json::json!({ "id": "bails-tabs:products:crud:table" })
    })
}

/// The product of the catalogue with `id`.
fn catalogued(id: i64) -> Product {
    product(id).expect("a product of the catalogue")
}

/// The price `cents` hundredths.
fn price(cents: i64) -> Option<Decimal> {
    Some(Decimal::new(cents, 2))
}

const GONE: &str = "This record is no longer in the list. The list was loaded again.";

// The list.

#[tokio::test]
async fn the_page_lists_the_catalogue_ten_products_a_page() {
    let (tester, _pool) = shop().await;

    tester
        .assert_text("changes", "You have not changed anything since you opened the page.")
        .assert_contains("href=\"/_bails/showcase/crud/css/CrudPage-")
        .assert_contains("<th class=\"date wicket_orderNone\"")
        .assert_contains(">Date added<");
    assert_eq!(title_of_new(&tester, "products"), "New record");
    assert_eq!(label(&tester), "Showing 1 to 10 of 40");
    assert_eq!(keys(&tester), (1..=10).collect::<Vec<_>>());
    tester
        .assert_contains(
            "<tr id=\"bails-tabs:products:crud:table-row-1\" data-key=\"1\" data-number=\"1\" class=\"even\">\
             <td class=\"ant-data-table-selection\"><input type=\"checkbox\"",
        )
        .assert_contains("<td data-dt-field=\"@number\">1</td><td class=\"antilia-crud-actions\">")
        .assert_contains(
            "<td data-dt-field=\"name\">A Field Guide to Birds</td>\
             <td data-dt-field=\"category\">Books</td><td class=\"number\" data-dt-field=\"price\">24.50</td>\
             <td class=\"date\" data-dt-field=\"added\">2026-01-08</td>",
        );
    assert_eq!(CATALOGUE.len(), 40);
}

#[tokio::test]
async fn the_search_finds_products_by_name_and_by_category() {
    let (mut tester, _pool) = shop().await;

    tester
        .form("tabs:products:crud:table:crud_search:search")
        .fill("text", "garden")
        .submit()
        .await;

    assert!(reloads(&tester));
    assert_eq!(
        label(&tester),
        "Showing 1 to 10 of 11",
        "the ten of the garden, and «The Patient Gardener»"
    );
    assert_eq!(keys(&tester), [2, 6, 9, 10, 14, 18, 22, 26, 30, 34]);
    act(&mut tester, "_bails-next", "").await;
    assert_eq!(keys(&tester), [38]);
}

#[tokio::test]
async fn the_filters_keep_the_products_of_a_category_added_between_two_days() {
    let (mut tester, _pool) = shop().await;

    tester
        .form("tabs:products:crud:facets:form")
        .select_many("filters:category:field:choices", &["Garden", "Toys"])
        .fill("filters:added:field:from", "2026-02-01")
        .fill("filters:added:field:to", "2026-03-31")
        .submit_with("apply")
        .await;

    let expected: Vec<i64> = (1..=40)
        .filter(|&id| {
            let (_, category, _, added) = CATALOGUE[usize::try_from(id - 1).unwrap()];
            matches!(category.name(), "Garden" | "Toys") && ("2026-02-01"..="2026-03-31").contains(&added)
        })
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(keys(&tester), expected);

    tester
        .form("tabs:products:crud:facets:form")
        .fill("filters:name:field:value", "kite")
        .submit_with("apply")
        .await;
    assert_eq!(keys(&tester), [8]);

    tester.click("tabs:products:crud:chips:clear").await;
    assert_eq!(keys(&tester), (1..=10).collect::<Vec<_>>());
}

/// The titles of the bars or points of the products' chart, `label: value`, in their order.
fn drawn(tester: &Tester) -> Vec<String> {
    let Some((_, chart)) = tester.html().split_once("antilia-chart-svg") else {
        return Vec::new();
    };
    chart
        .split("<title>")
        .skip(1)
        .filter_map(|rest| rest.split_once("</title>").map(|(title, _)| title.to_owned()))
        .collect()
}

#[tokio::test]
async fn the_chart_counts_the_products_by_category_and_sums_their_prices_by_month() {
    let (mut tester, _pool) = shop().await;

    tester.click("tabs:products:crud:views:chart").await;
    let count = |category: &str| CATALOGUE.iter().filter(|(_, c, ..)| c.name() == category).count();
    let mut expected: Vec<(String, usize)> = ["Books", "Garden", "Kitchen", "Toys"]
        .into_iter()
        .map(|category| (category.to_owned(), count(category)))
        .collect();
    expected.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let expected: Vec<String> = expected.iter().map(|(name, n)| format!("{name}: {n}")).collect();
    assert_eq!(drawn(&tester), expected);

    tester
        .form("tabs:products:crud:facets:form")
        .select_many("filters:category:field:choices", &["Toys"])
        .submit_with("apply")
        .await;
    assert_eq!(drawn(&tester), [format!("Toys: {}", count("Toys"))]);

    tester
        .form("tabs:products:crud:table:form")
        .select("by", "added:month")
        .select("measure", "sum:price")
        .submit_with("show")
        .await;
    let toys = |month: &str| -> i64 {
        CATALOGUE
            .iter()
            .filter(|(_, c, _, added)| c.name() == "Toys" && added.starts_with(month))
            .map(|(_, _, cents, _)| cents)
            .sum()
    };
    let first = drawn(&tester).first().cloned().expect("a month is drawn");
    assert_eq!(first, format!("2026-01: {}", toys("2026-01")));
}

#[tokio::test]
async fn the_groups_count_the_products_by_category_and_open_on_their_rows() {
    let (mut tester, _pool) = shop().await;

    tester.click("tabs:products:crud:views:groups").await;
    let toys: Vec<i64> = (1..)
        .zip(CATALOGUE)
        .filter(|(_, (_, category, ..))| category.name() == "Toys")
        .map(|(id, _)| id)
        .collect();
    let cents: i64 = CATALOGUE
        .iter()
        .filter(|(_, category, ..)| category.name() == "Toys")
        .map(|(_, _, cents, _)| cents)
        .sum();
    tester.assert_contains(&format!(">{} rows<", toys.len()));
    tester.assert_contains(&format!(": {cents}<"));
    assert!(keys(&tester).is_empty(), "no group is open");

    let hex: String = "Toys".bytes().map(|byte| format!("{byte:02x}")).collect();
    let target = format!(".group-{hex}~");
    let html = tester.html().to_owned();
    let url = html
        .match_indices("href=\"")
        .map(|(at, _)| {
            let rest = &html[at + "href=\"".len()..];
            rest[..rest.find('"').expect("the link's href ends")].replace("&amp;", "&")
        })
        .find(|href| href.contains(&target))
        .expect("a link of the group Toys");
    tester.get(&url).await;
    let mut shown = keys(&tester);
    shown.sort_unstable();
    assert_eq!(shown, toys[..toys.len().min(10)]);
}

#[tokio::test]
async fn the_facets_count_the_products_of_each_category_and_narrow_them() {
    let (mut tester, _pool) = shop().await;
    let html = tester.html().to_owned();
    for category in ["Books", "Garden", "Kitchen", "Toys"] {
        let held = CATALOGUE
            .iter()
            .filter(|(_, other, ..)| other.name() == category)
            .count();
        assert!(
            html.contains(&format!(
                "<span class=\"antilia-crud-facet-label\">{category}</span> <span class=\"antilia-crud-facet-count\">{held}</span>"
            )),
            "{category}: {html}"
        );
    }

    tester
        .form("tabs:products:crud:facets:form")
        .select_many("groups:categories:values", &["Toys"])
        .submit_with("apply")
        .await;
    let toys: Vec<i64> = (1..=40)
        .filter(|&id| CATALOGUE[usize::try_from(id - 1).unwrap()].1.name() == "Toys")
        .take(10)
        .collect();
    assert_eq!(keys(&tester), toys);
    tester.assert_text("tabs:products:crud:chips:chip:0:text", "Toys");

    tester.click("tabs:products:crud:chips:clear").await;
    assert_eq!(keys(&tester), (1..=10).collect::<Vec<_>>());
}

#[tokio::test]
async fn the_facet_of_the_year_added_counts_the_products_of_each_year_and_narrows_them() {
    let (mut tester, _pool) = shop().await;
    let html = tester.html().to_owned();
    let mut years: Vec<&str> = CATALOGUE.iter().map(|(.., added)| &added[..4]).collect();
    years.sort_unstable();
    years.dedup();
    for year in &years {
        let held = CATALOGUE.iter().filter(|(.., added)| added.starts_with(year)).count();
        assert!(
            html.contains(&format!(
                "<span class=\"antilia-crud-facet-label\">{year}</span> <span class=\"antilia-crud-facet-count\">{held}</span>"
            )),
            "{year}: {html}"
        );
    }

    let year = years[0];
    tester
        .form("tabs:products:crud:facets:form")
        .select_many("groups:added_year:values", &[year])
        .submit_with("apply")
        .await;
    let added: Vec<i64> = (1..=i64::try_from(CATALOGUE.len()).unwrap())
        .filter(|&id| CATALOGUE[usize::try_from(id - 1).unwrap()].3.starts_with(year))
        .take(10)
        .collect();
    assert_eq!(keys(&tester), added);
    tester.assert_text("tabs:products:crud:chips:chip:0:text", year);
}

#[tokio::test]
async fn the_table_sorts_by_price_and_by_date_and_pages() {
    let (mut tester, _pool) = shop().await;

    act(&mut tester, "_bails-sort:price", "").await;
    assert_eq!(
        keys(&tester)[..3],
        [32, 24, 16],
        "the yo-yo, the marbles, the spinning top"
    );
    act(&mut tester, "_bails-sort:price", "").await;
    assert_eq!(keys(&tester)[0], 26, "the wheelbarrow");

    act(&mut tester, "_bails-sort:added", "").await;
    assert_eq!(keys(&tester)[..5], [4, 1, 2, 3, 6]);
    act(&mut tester, "_bails-next", "").await;
    tester.reload().await;
    let second = keys(&tester);
    assert_eq!(second.len(), 10);
    let days: Vec<_> = second.iter().map(|id| catalogued(*id).added).collect();
    assert!(days.is_sorted(), "{days:?}");

    // The table's column of the price, not a sort key: no column sorts by it.
    act(&mut tester, "_bails-sort:price_cents", "").await;
    tester.assert_status(StatusCode::NOT_FOUND);
}

// New, edit and delete.

#[tokio::test]
async fn new_adds_a_product() {
    let (mut tester, pool) = shop().await;

    open_new(&mut tester, "products").await;
    assert!(is_open(&tester, "tabs:products:crud:edit"));
    tester
        .assert_text("tabs:products:crud:edit:title", "New product")
        .assert_value("tabs:products:crud:edit:form:fields:name", "")
        .assert_value("tabs:products:crud:edit:form:fields:price", "");

    tester
        .form("tabs:products:crud:edit:form")
        .fill("fields:name", "Flower pot")
        .fill("fields:price", "12.90")
        .select("fields:category", "Garden")
        .fill("fields:added", "2026-12-01")
        .submit_with("save")
        .await;

    assert!(!is_open(&tester, "tabs:products:crud:edit"));
    assert_eq!(
        notified(&tester),
        [("success".to_owned(), "“Flower pot” was added.".to_owned())]
    );
    assert!(reloads(&tester));
    let (added, version) = stored(&pool, 41).await.expect("the product was added");
    assert_eq!(
        added,
        Product {
            id: 41,
            name: "Flower pot".into(),
            price: price(1290),
            category: Some(Category::Garden),
            added: "2026-12-01".parse().ok(),
            warehouse: None,
        }
    );
    assert_eq!(version, 1);
    assert_eq!(count(&pool).await, 41);
    tester
        .assert_updated("changes")
        .assert_text("changes", "Since you opened the page: added 1, saved 0, deleted 0.");
}

#[tokio::test]
async fn input_the_form_or_the_panel_refuses_keeps_the_dialog_open() {
    let (mut tester, pool) = shop().await;
    act(&mut tester, EDIT_ACTION, "8").await;
    assert!(is_open(&tester, "tabs:products:crud:edit"));
    tester
        .assert_text("tabs:products:crud:edit:title", "Edit Kite")
        .assert_value("tabs:products:crud:edit:form:fields:name", "Kite")
        .assert_value("tabs:products:crud:edit:form:fields:price", "15.75");

    for (field, input, message) in [
        ("name", "", "Name is required."),
        ("price", "", "Price is required."),
        ("price", "cheap", "Price must be a number, such as 1234.56."),
        ("price", "15,75", "Price must be a number, such as 1234.56."),
        ("price", "0", "Price must be between 0.01 and 99,999.99."),
        ("price", "1.255", "Price can have at most two decimals."),
        ("price", "250", "A toy costs at most 200.00."),
        ("category", "", "Category is required."),
        ("added", "", "Date added is required."),
        ("added", "yesterday", "Date added must be a date, such as 2026-12-31."),
    ] {
        let mut form = tester
            .form("tabs:products:crud:edit:form")
            .fill("fields:name", "Kite")
            .fill("fields:price", "15.75")
            .select("fields:category", "Toys")
            .fill("fields:added", "2026-02-09");
        form = match field {
            "category" => form.select("fields:category", input),
            _ => form.fill(&format!("fields:{field}"), input),
        };
        form.submit_with("save").await;
        tester
            .assert_updated("tabs:products:crud:edit:form")
            .assert_feedback("tabs:products:crud:edit:form:messages", &[message]);
        assert!(is_open(&tester, "tabs:products:crud:edit"), "{field} {input:?}");
    }
    assert_eq!(stored(&pool, 8).await, Some((catalogued(8), 1)), "nothing was written");
    assert!(notified(&tester).is_empty());
}

#[tokio::test]
async fn edit_saves_the_product_at_the_version_it_read() {
    let (mut tester, pool) = shop().await;
    act(&mut tester, EDIT_ACTION, "8").await;

    tester
        .form("tabs:products:crud:edit:form")
        .fill("fields:price", "17.50")
        .submit_with("save")
        .await;

    assert!(!is_open(&tester, "tabs:products:crud:edit"));
    assert_eq!(
        notified(&tester),
        [("success".to_owned(), "“Kite” was saved.".to_owned())]
    );
    assert!(reloads(&tester));
    let (saved, version) = stored(&pool, 8).await.unwrap();
    assert_eq!(saved.price, price(1750));
    assert_eq!((saved.name.as_str(), version), ("Kite", 2));
    tester.assert_text("changes", "Since you opened the page: added 0, saved 1, deleted 0.");
}

#[tokio::test]
async fn delete_asks_first_and_deletes_the_product() {
    let (mut tester, pool) = shop().await;
    act(&mut tester, DELETE_ACTION, "3").await;

    assert!(is_open(&tester, "tabs:products:crud:delete"));
    tester.assert_contains(">Delete product<").assert_text(
        "tabs:products:crud:delete:confirm:question",
        "Delete “Chef's knife”? This cannot be undone.",
    );

    tester
        .form("tabs:products:crud:delete:confirm")
        .submit_with("yes")
        .await;

    assert!(!is_open(&tester, "tabs:products:crud:delete"));
    assert_eq!(
        notified(&tester),
        [("success".to_owned(), "“Chef's knife” was deleted.".to_owned())]
    );
    assert!(stored(&pool, 3).await.is_none());
    assert_eq!(keys(&tester)[..3], [1, 2, 4]);
    assert_eq!(label(&tester), "Showing 1 to 10 of 39");
    tester.assert_text("changes", "Since you opened the page: added 0, saved 0, deleted 1.");
}

#[tokio::test]
async fn a_product_changed_since_it_was_opened_is_not_overwritten() {
    let (mut tester, pool) = shop().await;
    act(&mut tester, EDIT_ACTION, "5").await;

    // Another user saves it in the meantime.
    let mut other = shop_of(&pool).await;
    act(&mut other, EDIT_ACTION, "5").await;
    other
        .form("tabs:products:crud:edit:form")
        .fill("fields:price", "9.99")
        .submit_with("save")
        .await;

    tester
        .form("tabs:products:crud:edit:form")
        .fill("fields:price", "30.00")
        .submit_with("save")
        .await;

    assert!(is_open(&tester, "tabs:products:crud:edit"), "the dialog stays open");
    tester.assert_feedback(
        "tabs:products:crud:edit:form:messages",
        &[
            "Someone else changed this record since you opened it, so it was not saved. Close it and open it again to \
             see their changes.",
        ],
    );
    let (kept, version) = stored(&pool, 5).await.unwrap();
    assert_eq!((kept.price, version), (price(999), 2), "theirs");
    tester.assert_text("changes", "You have not changed anything since you opened the page.");
    other.assert_text("changes", "Since you opened the page: added 0, saved 1, deleted 0.");
}

#[tokio::test]
async fn keys_not_of_the_rows_shown_get_the_same_answer() {
    let (mut tester, pool) = shop().await;

    // A made-up key, a product on another page, not a number, and none.
    for key in ["999", "11", "x", ""] {
        for action in [EDIT_ACTION, DELETE_ACTION] {
            act(&mut tester, action, key).await;
            assert_eq!(
                notified(&tester),
                [("warning".to_owned(), GONE.to_owned())],
                "{action} {key:?}"
            );
            assert!(reloads(&tester), "{action} {key:?}");
            assert!(!is_open(&tester, "tabs:products:crud:edit"), "{action} {key:?}");
            assert!(!is_open(&tester, "tabs:products:crud:delete"), "{action} {key:?}");
        }
    }
    assert_eq!(stored(&pool, 11).await, Some((catalogued(11), 1)));
}

// In Spanish.

#[tokio::test]
async fn the_page_speaks_french_and_german_once_chosen() {
    for (language, added, new, new_title) in [
        ("fr", "Date d’ajout", "Nouvel enregistrement", "Nouveau produit"),
        ("de", "Hinzugefügt am", "Neuer Datensatz", "Neues Produkt"),
    ] {
        let (mut tester, _pool) = shop().await;

        tester.fire_with("language", "change", &[("language", language)]).await;

        tester
            .assert_contains(&format!("<html lang=\"{language}\""))
            .assert_contains("<title>CRUD · Bails Widgets (BW)</title>")
            .assert_contains(&format!(">{added}<"));
        assert_eq!(title_of_new(&tester, "products"), new);
        open_new(&mut tester, "products").await;
        tester.assert_text("tabs:products:crud:edit:title", new_title);
    }
}

#[tokio::test]
async fn the_page_speaks_spanish_once_chosen() {
    let (mut tester, pool) = shop().await;

    tester.fire_with("language", "change", &[("language", "es")]).await;

    tester
        .assert_contains("<html lang=\"es\"")
        .assert_contains("<title>CRUD · Bails Widgets (BW)</title>")
        .assert_contains(">Fecha de alta<")
        .assert_text("changes", "No ha cambiado nada desde que abrió la página.");
    assert_eq!(title_of_new(&tester, "products"), "Nuevo registro");
    open_new(&mut tester, "products").await;
    tester.assert_text("tabs:products:crud:edit:title", "Nuevo producto");
    tester
        .form("tabs:products:crud:edit:form")
        .fill("fields:name", "")
        .fill("fields:price", "0")
        .select("fields:category", "Toys")
        .fill("fields:added", "2026-12-01")
        .submit_with("save")
        .await;
    tester.assert_feedback(
        "tabs:products:crud:edit:form:messages",
        &[
            "El campo «Nombre» es obligatorio.",
            "«Precio» debe estar entre 0,01 y 99.999,99.",
        ],
    );

    // The price is typed as Spain writes it (#244): 7.25 would be seven thousand and twenty-five, which the
    // field refuses rather than guess.
    tester
        .form("tabs:products:crud:edit:form")
        .fill("fields:name", "Peonza")
        .fill("fields:price", "7.25")
        .submit_with("save")
        .await;
    tester.assert_feedback(
        "tabs:products:crud:edit:form:messages",
        &["«Precio» debe ser un número, como 1234,56."],
    );
    tester
        .form("tabs:products:crud:edit:form")
        .fill("fields:price", "7,25")
        .submit_with("save")
        .await;
    assert_eq!(
        notified(&tester),
        [("success".to_owned(), "Se agregó «Peonza».".to_owned())]
    );
    assert!(stored(&pool, 41).await.is_some());
    tester.assert_text(
        "changes",
        "Desde que abrió la página: añadidos 1, guardados 0, eliminados 0.",
    );
}

#[test]
fn the_texts_have_the_same_keys_in_every_language() {
    texts().check().expect("the texts are complete");
}

// Without JavaScript.

#[tokio::test]
async fn without_javascript_the_table_searches_sorts_and_pages() {
    let (mut tester, _pool) = shop().await;
    tester.set_javascript(false);

    tester
        .form("tabs:products:crud:table:crud_search:search")
        .fill("text", "kitchen")
        .submit()
        .await;
    assert_eq!(keys(&tester), [3, 7, 11, 15, 19, 23, 27, 31, 35, 37]);

    tester
        .form("tabs:products:crud:table:crud_search:search")
        .fill("text", "")
        .submit()
        .await;
    tester.get(&link_of(&tester, "_bails-sort:price", None)).await;
    assert_eq!(keys(&tester)[..3], [32, 24, 16]);
    tester.get(&link_of(&tester, "_bails-next", None)).await;
    let second = keys(&tester);
    let prices: Vec<_> = second.iter().map(|id| catalogued(*id).price).collect();
    assert!(prices.is_sorted(), "{prices:?}");
    assert!(prices[0] >= catalogued(16).price);
}

#[tokio::test]
async fn without_javascript_the_links_of_the_rows_edit_and_delete_and_the_dialogs_post() {
    let (mut tester, pool) = shop().await;
    tester.set_javascript(false);

    tester.get(&link(&tester, EDIT_ACTION, "2")).await;
    tester.assert_status(StatusCode::OK);
    assert!(is_open(&tester, "tabs:products:crud:edit"));
    tester.assert_value("tabs:products:crud:edit:form:fields:name", "Garden hose");

    tester
        .form("tabs:products:crud:edit:form")
        .fill("fields:price", "0")
        .submit_with("save")
        .await;
    assert!(is_open(&tester, "tabs:products:crud:edit"));
    tester.assert_feedback(
        "tabs:products:crud:edit:form:messages",
        &["Price must be between 0.01 and 99,999.99."],
    );

    tester
        .form("tabs:products:crud:edit:form")
        .fill("fields:price", "29.99")
        .submit_with("save")
        .await;
    assert!(!is_open(&tester, "tabs:products:crud:edit"));
    tester.assert_feedback("tabs:products:crud:messages", &["“Garden hose” was saved."]);
    assert_eq!(stored(&pool, 2).await.unwrap().0.price, price(2999));
    assert_eq!(
        notified(&tester),
        [],
        "the panel shows its message itself, so the page's notifications leave it out"
    );

    tester.get(&link(&tester, DELETE_ACTION, "3")).await;
    assert!(is_open(&tester, "tabs:products:crud:delete"));
    tester
        .form("tabs:products:crud:delete:confirm")
        .submit_with("yes")
        .await;
    tester.assert_feedback("tabs:products:crud:messages", &["“Chef's knife” was deleted."]);
    assert!(stored(&pool, 3).await.is_none());
    assert_eq!(keys(&tester)[..3], [1, 2, 4]);

    tester.get(&link_of(&tester, NEW_ACTION, None)).await;
    tester.assert_status(StatusCode::OK);
    assert!(is_open(&tester, "tabs:products:crud:edit"));
    tester
        .form("tabs:products:crud:edit:form")
        .fill("fields:name", "Flower pot")
        .fill("fields:price", "12.90")
        .select("fields:category", "Garden")
        .fill("fields:added", "2026-12-01")
        .submit_with("save")
        .await;
    tester.assert_feedback("tabs:products:crud:messages", &["“Flower pot” was added."]);
    assert!(stored(&pool, 41).await.is_some());
    tester.assert_text("changes", "Since you opened the page: added 1, saved 1, deleted 1.");
}

#[tokio::test]
async fn without_javascript_a_link_to_a_key_the_panel_did_not_write_is_refused() {
    let (mut tester, pool) = shop().await;
    tester.set_javascript(false);
    let edit = link(&tester, EDIT_ACTION, "1");

    for key in ["999", "11"] {
        let forged = edit.replace(&link_event(EDIT_ACTION, Some("1")), &link_event(EDIT_ACTION, Some(key)));
        tester.get(&forged).await;
        tester.assert_status(StatusCode::FORBIDDEN);
    }
    assert_eq!(stored(&pool, 11).await, Some((catalogued(11), 1)));
}

/// The orders of the database: their users' and products' keys and names, and how many, in the order of their keys.
async fn orders(pool: &SqlitePool) -> Vec<(i64, String, i64, String, i64)> {
    sqlx::query("SELECT customer_id, customer_name, product_id, product_name, quantity FROM shop_order ORDER BY id")
        .fetch_all(pool)
        .await
        .expect("SQLite answers")
        .iter()
        .map(|row| (row.get(0), row.get(1), row.get(2), row.get(3), row.get(4)))
        .collect()
}

/// What the auto-complete at `path` answers for `term`, as its module asks for it.
async fn suggested(tester: &mut Tester, path: &str, term: &str) -> Vec<(String, String)> {
    let url = tester
        .element(path)
        .expect("the auto-complete")
        .attribute("data-url")
        .expect("the URL of its choices")
        .to_owned();
    const STATE: &str = "<meta name=\"bails-state\" content=\"";
    let html = tester.html();
    let start = html.find(STATE).expect("the page's state") + STATE.len();
    let state = html[start..start + html[start..].find('"').expect("the state ends")].to_owned();
    let answer: Vec<serde_json::Value> = tester.fetch_url(format!("{url}&term={term}&s={state}")).await.json();
    answer
        .iter()
        .map(|choice| {
            (
                choice["id"].as_str().unwrap().to_owned(),
                choice["label"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[tokio::test]
async fn the_tabs_show_users_orders_and_products_on_one_page() {
    let (mut tester, _pool) = shop().await;
    tester
        .assert_contains(">Users<")
        .assert_contains(">Orders<")
        .assert_contains(">Products<")
        .assert_contains(">Ana Morales<")
        .assert_contains(">bruno@example.com<")
        .assert_contains(">Garden hose<");
    tester.get("/crud?tab=orders").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(tester.params::<CrudPage>().tab.as_deref(), Some("orders"));
}

#[tokio::test]
async fn the_rows_show_the_records_they_point_at_by_name() {
    let (mut tester, pool) = shop().await;
    let (_, customer, _, product, _) = orders(&pool).await.remove(0);
    tester
        .assert_contains(&format!("<td data-dt-field=\"customer.label\">{customer}</td>"))
        .assert_contains(&format!("<td data-dt-field=\"product.label\">{product}</td>"));

    sqlx::query("UPDATE product SET warehouse_id = 1, warehouse_name = 'North' WHERE id = 1")
        .execute(&pool)
        .await
        .expect("SQLite answers");
    tester.get("/crud?tab=products").await;
    tester.assert_contains("<td data-dt-field=\"warehouse.label\">North</td>");
}

/// The file the export of `format`, `csv` or `xlsx`, of the table of the tab `tab` downloads, with its name.
async fn exported(tester: &mut Tester, tab: &str, format: &str) -> (Option<String>, Vec<u8>) {
    tester
        .fire_with(
            &format!("tabs:{tab}:crud:table"),
            ACTION_EVENT,
            &[("action", &format!("_antilia-export-{format}"))],
        )
        .await;
    let file = tester.downloaded().expect("the export downloads its file");
    assert_eq!(file.status(), StatusCode::OK);
    (file.file_name(), file.bytes().to_vec())
}

#[tokio::test]
async fn each_tab_exports_the_rows_its_search_keeps() {
    let (mut tester, _pool) = shop().await;
    let headers = [
        ("users", "\"Name\",\"E-mail\"", 8),
        ("orders", "\"User\",\"Product\",\"Quantity\"", 6),
        (
            "products",
            "\"Name\",\"Category\",\"Price\",\"Date added\",\"Warehouse\"",
            40,
        ),
    ];
    for (tab, header, rows) in headers {
        let (name, bytes) = exported(&mut tester, tab, "csv").await;
        assert_eq!(name, Some(format!("{tab}.csv")));
        let text = String::from_utf8(bytes).expect("UTF-8");
        assert_eq!(text.lines().next(), Some(header));
        assert_eq!(text.lines().count(), rows + 1, "every row, not a page of them: {text}");
        let (name, bytes) = exported(&mut tester, tab, "xlsx").await;
        assert_eq!(name, Some(format!("{tab}.xlsx")));
        assert!(bytes.starts_with(b"PK"));
    }

    tester
        .form("tabs:orders:crud:table:crud_search:search")
        .fill("text", "Bruno")
        .submit()
        .await;
    let (_, bytes) = exported(&mut tester, "orders", "csv").await;
    let text = String::from_utf8(bytes).expect("UTF-8");
    assert_eq!(text.lines().count(), 2, "{text}");
    assert!(
        text.lines()
            .nth(1)
            .is_some_and(|line| line.starts_with("\"Bruno Keller\",\"") && line.ends_with(",\"2\"")),
        "the names of the records it points at: {text}"
    );

    tester
        .form("tabs:products:crud:table:crud_search:search")
        .fill("text", "Field Guide")
        .submit()
        .await;
    let (_, bytes) = exported(&mut tester, "products", "csv").await;
    let text = String::from_utf8(bytes).expect("UTF-8");
    assert_eq!(
        text.lines().nth(1),
        Some("\"A Field Guide to Birds\",\"Books\",\"24.5\",\"2026-01-08\",\"\"")
    );
}

#[tokio::test]
async fn each_grid_keeps_its_sort_for_the_session_and_no_other() {
    let (mut tester, pool) = shop().await;
    tester
        .fire_with(
            "tabs:products:crud:table",
            ACTION_EVENT,
            &[("action", "_bails-sort:price")],
        )
        .await;
    let sorted = keys(&tester);
    assert_ne!(sorted, (1..=10).collect::<Vec<_>>());

    tester.get("/crud?tab=products").await;
    assert_eq!(keys(&tester), sorted, "a new visit of the session");
    let other = shop_of(&pool).await;
    assert_eq!(keys(&other), (1..=10).collect::<Vec<_>>(), "another session");
}

#[tokio::test]
async fn an_order_picks_its_user_and_product_by_name_or_key() {
    let (mut tester, pool) = shop().await;
    open_new(&mut tester, "orders").await;
    assert!(is_open(&tester, "tabs:orders:crud:edit"));
    tester.assert_text("tabs:orders:crud:edit:title", "New order");

    let user = "tabs:orders:crud:edit:form:fields:customer";
    assert_eq!(
        suggested(&mut tester, user, "grace").await,
        [("7".into(), "Grace Liu".into())]
    );
    assert_eq!(
        suggested(&mut tester, user, "3").await,
        [("3".into(), "Chloé Martin".into())]
    );
    let product = "tabs:orders:crud:edit:form:fields:product";
    assert_eq!(
        suggested(&mut tester, product, "kite").await,
        [("8".into(), "Kite".into())]
    );
    // At most ten, whatever the records hold.
    assert_eq!(suggested(&mut tester, product, "e").await.len(), 10);

    // Neither field takes a key it was not offered, and both are required.
    tester
        .form("tabs:orders:crud:edit:form")
        .fill("fields:customer", "999")
        .fill("fields:quantity", "2")
        .submit_with("save")
        .await;
    assert!(is_open(&tester, "tabs:orders:crud:edit"));
    tester.assert_feedback(
        "tabs:orders:crud:edit:form:messages",
        &["User must be one of the choices.", "Product is required."],
    );
    assert_eq!(orders(&pool).await.len(), 6);

    tester
        .form("tabs:orders:crud:edit:form")
        .fill("fields:customer", "7")
        .fill("fields:product", "8")
        .fill("fields:quantity", "2")
        .submit_with("save")
        .await;
    assert!(!is_open(&tester, "tabs:orders:crud:edit"));
    assert_eq!(orders(&pool).await[6], (7, "Grace Liu".into(), 8, "Kite".into(), 2));
}

#[tokio::test]
async fn the_dialogs_stack_three_deep_and_choose_what_they_created() {
    let (mut tester, pool) = shop().await;
    open_new(&mut tester, "orders").await;

    // The plus next to the user opens the dialog that creates one, over the order's.
    tester.click("tabs:orders:crud:edit:form:fields:new_customer").await;
    assert!(is_open(&tester, "tabs:orders:crud:edit"));
    assert!(is_open(&tester, "new_customer:edit"));
    tester.assert_text("new_customer:edit:title", "New user");
    tester
        .form("new_customer:edit:form")
        .fill("fields:name", "Iris Novak")
        .fill("fields:email", "iris@example.com")
        .submit_with("save")
        .await;
    assert!(!is_open(&tester, "new_customer:edit"));
    assert!(is_open(&tester, "tabs:orders:crud:edit"));
    tester
        .assert_updated("tabs:orders:crud:edit:form:fields:customer")
        .assert_contains(">Iris Novak<");

    // The product's plus, then the warehouse's in the product's dialog: three dialogs.
    tester.click("tabs:orders:crud:edit:form:fields:new_product").await;
    assert!(is_open(&tester, "new_product:edit"));
    tester.click("new_product:edit:form:fields:new_warehouse").await;
    assert!(is_open(&tester, "new_warehouse:edit"));
    assert!(is_open(&tester, "new_product:edit") && is_open(&tester, "tabs:orders:crud:edit"));

    // Cancel closes the one on top alone, back to the one beneath; the plus opens it anew.
    tester.click("new_warehouse:edit:form:cancel").await;
    assert!(!is_open(&tester, "new_warehouse:edit"));
    assert!(is_open(&tester, "new_product:edit"));
    tester.click("new_product:edit:form:fields:new_warehouse").await;
    tester
        .form("new_warehouse:edit:form")
        .fill("fields:name", "Airport")
        .select("fields:city", "Santiago")
        .submit_with("save")
        .await;
    assert!(!is_open(&tester, "new_warehouse:edit"));
    tester.assert_updated("new_product:edit:form:fields:warehouse");

    tester
        .form("new_product:edit:form")
        .fill("fields:name", "Lantern")
        .fill("fields:price", "19.90")
        .select("fields:category", "Garden")
        .fill("fields:added", "2026-12-10")
        .submit_with("save")
        .await;
    assert!(!is_open(&tester, "new_product:edit"));
    let (lantern, _) = stored(&pool, 41).await.expect("the product was added");
    assert_eq!(
        lantern.warehouse.map(|pick| (pick.id, pick.label)),
        Some((4, "Airport".into()))
    );
    tester.assert_updated("tabs:orders:crud:edit:form:fields:product");

    tester
        .form("tabs:orders:crud:edit:form")
        .fill("fields:quantity", "3")
        .submit_with("save")
        .await;
    assert!(!is_open(&tester, "tabs:orders:crud:edit"));
    assert_eq!(
        orders(&pool).await[6],
        (9, "Iris Novak".into(), 41, "Lantern".into(), 3)
    );
    tester.assert_text("changes", "Since you opened the page: added 4, saved 0, deleted 0.");
}

#[tokio::test]
async fn cancelling_a_dialog_over_the_order_leaves_the_order_as_it_was() {
    let (mut tester, pool) = shop().await;
    open_new(&mut tester, "orders").await;
    tester.click("tabs:orders:crud:edit:form:fields:new_customer").await;
    tester.click("new_customer:edit:form:cancel").await;
    assert!(!is_open(&tester, "new_customer:edit"));
    assert!(is_open(&tester, "tabs:orders:crud:edit"));
    tester.click("tabs:orders:crud:edit:form:cancel").await;
    assert!(!is_open(&tester, "tabs:orders:crud:edit"));
    let customers: i64 = sqlx::query("SELECT COUNT(*) FROM customer")
        .fetch_one(&pool)
        .await
        .expect("SQLite answers")
        .get(0);
    assert_eq!(customers, 8);
}
