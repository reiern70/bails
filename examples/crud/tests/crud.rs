//! The shop's products, driven with the tester on a database of SQLite in memory, its own for each test: the catalogue
//! listed ten products a page in both tables, searched by name and category, sorted and paged; a new product added,
//! one edited and one deleted in the panel's dialogs; input the form or the panel refuses, which keeps the dialog
//! open; a product someone else changed since it was opened, which is not overwritten; keys that are not those of the
//! rows shown; the line above the panel, which counts what the panel announces it wrote; the page in Spanish; and the
//! same without JavaScript.

use antilia_widgets::crud::{DELETE_ACTION, DELETE_EVENT, EDIT_ACTION, EDIT_EVENT, row_event};
use antilia_widgets::function_name;
use antilia_widgets::table::{ACTION_EVENT, DataTable, DataTableConfig, DataTableData};
use bails::Mode;
use bails_sqlx::sqlx::sqlite::SqlitePool;
use bails_sqlx::sqlx::{self, FromRow, Row};
use bails_test::{StatusCode, Tester};
use crud::product::{CATALOGUE, database, product, products};
use crud::{Category, Product, ShopPage, app};
use rust_decimal::Decimal;

/// A tester of the shop's page, with the client, on a new database, which it gives too.
async fn shop() -> (Tester, SqlitePool) {
    let pool = database().await;
    let tester = shop_of(&pool).await;
    (tester, pool)
}

/// Another browser on the database of `pool`.
async fn shop_of(pool: &SqlitePool) -> Tester {
    let mut tester = Tester::new(app(Mode::Development, products(pool.clone())));
    tester.start::<ShopPage>(()).await;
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

/// The URL of the rows the data table of Advanced Widgets loads for the page's state.
fn rows_url(tester: &Tester) -> String {
    const META: &str = "<meta name=\"bails-state\" content=\"";
    let html = tester.html();
    let start = html.find(META).expect("the page has its state") + META.len();
    let state = &html[start..start + html[start..].find('"').expect("the meta element ends")];
    let element = tester.element("products:table").expect("the panel has its data table");
    let config: DataTableConfig = serde_json::from_str(
        element
            .attribute("data-antilia-options")
            .expect("the table has its options"),
    )
    .expect("the options are JSON");
    format!(
        "{}&s={state}",
        config.data_url.expect("the options have the URL of the rows")
    )
}

/// The rows the data table of Advanced Widgets loads for the page's state.
async fn rows(tester: &mut Tester) -> DataTableData<Product> {
    let url = rows_url(tester);
    let fetched = tester.fetch_url(url).await;
    assert_eq!(fetched.status(), StatusCode::OK, "{}", fetched.text());
    fetched.json()
}

/// The keys of the rows the data table of Advanced Widgets loads.
async fn keys(tester: &mut Tester) -> Vec<i64> {
    rows(tester).await.rows.iter().map(|row| row.data.id).collect()
}

/// The keys of the rows Bails' own table shows, in their order.
fn plain(tester: &Tester) -> Vec<i64> {
    let html = tester.html();
    let marker = "bails:path=\"products:plain:rows:";
    html.match_indices(marker)
        .filter_map(|(at, _)| {
            let rest = &html[at + marker.len()..];
            rest[..rest.find('"')?].parse().ok()
        })
        .collect()
}

/// Sends the data table the row action `action` of the row with `key`, as a click on its button does.
async fn act(tester: &mut Tester, action: &str, key: &str) {
    tester
        .fire_with("products:table", ACTION_EVENT, &[("action", action), ("key", key)])
        .await;
}

/// The link of the action `action` of the row with `key` in Bails' own table, as the browser follows it.
fn link(tester: &Tester, action: &str, key: &str) -> String {
    let event = if action == EDIT_ACTION {
        EDIT_EVENT
    } else {
        DELETE_EVENT
    };
    let target = format!("e=products.{}~", row_event(event, key));
    let html = tester.html();
    html.match_indices("href=\"")
        .map(|(at, _)| {
            let rest = &html[at + "href=\"".len()..];
            &rest[..rest.find('"').expect("the link's href ends")]
        })
        .find(|href| href.contains(&target))
        .unwrap_or_else(|| panic!("no link {action} of the row {key}"))
        .replace("&amp;", "&")
}

/// The texts of the notifications the last answer shows, with their kinds.
fn notified(tester: &Tester) -> Vec<(String, String)> {
    tester
        .calls()
        .into_iter()
        .filter(|call| call.name == "antilia.notifications.show")
        .map(|call| {
            let notification = &call.args[0];
            (
                notification["type"].as_str().unwrap_or_default().to_owned(),
                notification["body"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

/// Whether the last answer asks the data table to load its rows again.
fn reloads(tester: &Tester) -> bool {
    tester
        .calls()
        .iter()
        .any(|call| call.name == function_name::<DataTable>("reload") && call.args[0] == "bails-products:table")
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
async fn the_page_lists_the_catalogue_ten_products_a_page_in_both_tables() {
    let (mut tester, _pool) = shop().await;

    tester
        .assert_text("products:toolbar:new", "New")
        .assert_text("changes", "You have not changed any product since you opened the page.")
        .assert_contains(&format!("<link rel=\"stylesheet\" href=\"{}\"", crud::STYLE.url()))
        .assert_contains("<th class=\"date wicket_orderNone\"")
        .assert_contains(">Date added<");
    let data = rows(&mut tester).await;
    assert_eq!(data.item_count, Some(40));
    let shown: Vec<Product> = data.rows.into_iter().map(|row| row.data).collect();
    assert_eq!(shown, (1..=10).map(catalogued).collect::<Vec<_>>());
    assert_eq!(plain(&tester), (1..=10).collect::<Vec<_>>(), "the same rows");
    tester
        .assert_text("products:plain:rows:1:name", "A Field Guide to Birds")
        .assert_text("products:plain:rows:1:category", "Books")
        .assert_text("products:plain:rows:1:price", "24.50")
        .assert_text("products:plain:rows:1:added", "2026-01-08");
    assert_eq!(CATALOGUE.len(), 40);
}

#[tokio::test]
async fn the_search_finds_products_by_name_and_by_category() {
    let (mut tester, _pool) = shop().await;

    tester
        .form("products:toolbar:search")
        .fill("text", "garden")
        .submit_with("find")
        .await;

    assert!(reloads(&tester));
    let data = rows(&mut tester).await;
    assert_eq!(
        data.item_count,
        Some(11),
        "the ten of the garden, and «The Patient Gardener»"
    );
    let found: Vec<i64> = data.rows.iter().map(|row| row.data.id).collect();
    assert_eq!(found, [2, 6, 9, 10, 14, 18, 22, 26, 30, 34]);
    act(&mut tester, "_bails-next", "").await;
    assert_eq!(keys(&mut tester).await, [38]);
}

#[tokio::test]
async fn the_table_sorts_by_price_and_by_date_and_pages() {
    let (mut tester, _pool) = shop().await;

    act(&mut tester, "_bails-sort:price", "").await;
    assert_eq!(
        keys(&mut tester).await[..3],
        [32, 24, 16],
        "the yo-yo, the marbles, the spinning top"
    );
    act(&mut tester, "_bails-sort:price", "").await;
    assert_eq!(keys(&mut tester).await[0], 26, "the wheelbarrow");

    act(&mut tester, "_bails-sort:added", "").await;
    assert_eq!(keys(&mut tester).await[..5], [4, 1, 2, 3, 6]);
    act(&mut tester, "_bails-next", "").await;
    tester.reload().await;
    let second = plain(&tester);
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

    tester.click("products:toolbar:new").await;
    assert!(is_open(&tester, "products:edit"));
    tester
        .assert_text("products:edit:title", "New product")
        .assert_value("products:edit:form:fields:name", "")
        .assert_value("products:edit:form:fields:price", "");

    tester
        .form("products:edit:form")
        .fill("fields:name", "Flower pot")
        .fill("fields:price", "12.90")
        .select("fields:category", "Garden")
        .fill("fields:added", "2026-12-01")
        .submit_with("save")
        .await;

    assert!(!is_open(&tester, "products:edit"));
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
    assert!(is_open(&tester, "products:edit"));
    tester
        .assert_text("products:edit:title", "Edit product")
        .assert_value("products:edit:form:fields:name", "Kite")
        .assert_value("products:edit:form:fields:price", "15.75");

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
            .form("products:edit:form")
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
            .assert_updated("products:edit:form")
            .assert_feedback("products:edit:form:messages", &[message]);
        assert!(is_open(&tester, "products:edit"), "{field} {input:?}");
    }
    assert_eq!(stored(&pool, 8).await, Some((catalogued(8), 1)), "nothing was written");
    assert!(notified(&tester).is_empty());
}

#[tokio::test]
async fn edit_saves_the_product_at_the_version_it_read() {
    let (mut tester, pool) = shop().await;
    act(&mut tester, EDIT_ACTION, "8").await;

    tester
        .form("products:edit:form")
        .fill("fields:price", "17.50")
        .submit_with("save")
        .await;

    assert!(!is_open(&tester, "products:edit"));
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

    assert!(is_open(&tester, "products:delete"));
    tester
        .assert_contains(">Delete product<")
        .assert_text("products:delete:confirm:question", "Delete “Chef's knife”?");

    tester.form("products:delete:confirm").submit_with("yes").await;

    assert!(!is_open(&tester, "products:delete"));
    assert_eq!(
        notified(&tester),
        [("success".to_owned(), "“Chef's knife” was deleted.".to_owned())]
    );
    assert!(stored(&pool, 3).await.is_none());
    assert_eq!(keys(&mut tester).await[..3], [1, 2, 4]);
    assert_eq!(rows(&mut tester).await.item_count, Some(39));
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
        .form("products:edit:form")
        .fill("fields:price", "9.99")
        .submit_with("save")
        .await;

    tester
        .form("products:edit:form")
        .fill("fields:price", "30.00")
        .submit_with("save")
        .await;

    assert!(is_open(&tester, "products:edit"), "the dialog stays open");
    tester.assert_feedback(
        "products:edit:form:messages",
        &[
            "Someone else changed this record since you opened it, so it was not saved. Close it and open it again to \
             see their changes.",
        ],
    );
    let (kept, version) = stored(&pool, 5).await.unwrap();
    assert_eq!((kept.price, version), (price(999), 2), "theirs");
    tester.assert_text("changes", "You have not changed any product since you opened the page.");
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
            assert!(!is_open(&tester, "products:edit"), "{action} {key:?}");
            assert!(!is_open(&tester, "products:delete"), "{action} {key:?}");
        }
    }
    assert_eq!(stored(&pool, 11).await, Some((catalogued(11), 1)));
}

// In Spanish.

#[tokio::test]
async fn the_page_speaks_french_and_german_once_chosen() {
    for (language, title, added, new, new_title) in [
        ("fr", "Produits", "Date d’ajout", "Nouveau", "Nouveau produit"),
        ("de", "Produkte", "Hinzugefügt am", "Neu", "Neues Produkt"),
    ] {
        let (mut tester, _pool) = shop().await;

        tester.click(&format!("languages:{language}")).await;
        tester.reload().await;

        tester
            .assert_contains(&format!("<html lang=\"{language}\" "))
            .assert_contains(&format!("<title>{title}</title>"))
            .assert_contains(&format!(">{added}<"))
            .assert_text("products:toolbar:new", new);
        tester.click("products:toolbar:new").await;
        tester.assert_text("products:edit:title", new_title);
    }
}

#[tokio::test]
async fn the_page_speaks_spanish_once_chosen() {
    let (mut tester, pool) = shop().await;

    tester.click("languages:es").await;
    tester.reload().await;

    tester
        .assert_contains("<html lang=\"es\" ")
        .assert_contains("<title>Productos</title>")
        .assert_contains(">Fecha de alta<")
        .assert_text("products:toolbar:new", "Nuevo")
        .assert_text("changes", "No ha cambiado ningún producto desde que abrió la página.");
    tester.click("products:toolbar:new").await;
    tester.assert_text("products:edit:title", "Nuevo producto");
    tester
        .form("products:edit:form")
        .fill("fields:name", "")
        .fill("fields:price", "0")
        .select("fields:category", "Toys")
        .fill("fields:added", "2026-12-01")
        .submit_with("save")
        .await;
    tester.assert_feedback(
        "products:edit:form:messages",
        &[
            "El campo «Nombre» es obligatorio.",
            "«Precio» debe estar entre 0,01 y 99.999,99.",
        ],
    );

    // The price is typed as Spain writes it (#244): 7.25 would be seven thousand and twenty-five, which the
    // field refuses rather than guess.
    tester
        .form("products:edit:form")
        .fill("fields:name", "Peonza")
        .fill("fields:price", "7.25")
        .submit_with("save")
        .await;
    tester.assert_feedback(
        "products:edit:form:messages",
        &["«Precio» debe ser un número, como 1234,56."],
    );
    tester
        .form("products:edit:form")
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
fn the_texts_have_the_same_keys_in_english_and_spanish() {
    crud::texts().check().expect("the texts are complete");
}

// Without JavaScript.

#[tokio::test]
async fn without_javascript_the_server_s_table_searches_sorts_and_pages() {
    let (mut tester, _pool) = shop().await;
    tester.set_javascript(false);

    tester
        .form("products:toolbar:search")
        .fill("text", "kitchen")
        .submit_with("find")
        .await;
    assert_eq!(plain(&tester), [3, 7, 11, 15, 19, 23, 27, 31, 35, 37]);

    tester
        .form("products:toolbar:search")
        .fill("text", "")
        .submit_with("find")
        .await;
    tester.click("products:plain:top:headers:price").await;
    assert_eq!(plain(&tester)[..3], [32, 24, 16]);
    tester.click("products:plain:top:navigation:next").await;
    let second = plain(&tester);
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
    assert!(is_open(&tester, "products:edit"));
    tester.assert_value("products:edit:form:fields:name", "Garden hose");

    tester
        .form("products:edit:form")
        .fill("fields:price", "0")
        .submit_with("save")
        .await;
    assert!(is_open(&tester, "products:edit"));
    tester.assert_feedback(
        "products:edit:form:messages",
        &["Price must be between 0.01 and 99,999.99."],
    );

    tester
        .form("products:edit:form")
        .fill("fields:price", "29.99")
        .submit_with("save")
        .await;
    assert!(!is_open(&tester, "products:edit"));
    tester.assert_feedback("products:messages", &["“Garden hose” was saved."]);
    assert_eq!(stored(&pool, 2).await.unwrap().0.price, price(2999));
    assert!(notified(&tester).is_empty(), "notifications need the client");

    tester.get(&link(&tester, DELETE_ACTION, "3")).await;
    assert!(is_open(&tester, "products:delete"));
    tester.form("products:delete:confirm").submit_with("yes").await;
    tester.assert_feedback("products:messages", &["“Chef's knife” was deleted."]);
    assert!(stored(&pool, 3).await.is_none());
    assert_eq!(plain(&tester)[..3], [1, 2, 4]);

    tester.click("products:toolbar:new").await;
    tester
        .form("products:edit:form")
        .fill("fields:name", "Flower pot")
        .fill("fields:price", "12.90")
        .select("fields:category", "Garden")
        .fill("fields:added", "2026-12-01")
        .submit_with("save")
        .await;
    tester.assert_feedback("products:messages", &["“Flower pot” was added."]);
    assert!(stored(&pool, 41).await.is_some());
    tester.assert_text("changes", "Since you opened the page: added 1, saved 1, deleted 1.");
}

#[tokio::test]
async fn without_javascript_a_link_to_a_key_the_panel_did_not_write_is_refused() {
    let (mut tester, pool) = shop().await;
    tester.set_javascript(false);
    let edit = link(&tester, EDIT_ACTION, "1");

    for key in ["999", "11"] {
        let forged = edit.replace(&row_event(EDIT_EVENT, "1"), &row_event(EDIT_EVENT, key));
        tester.get(&forged).await;
        tester.assert_status(StatusCode::FORBIDDEN);
    }
    assert_eq!(stored(&pool, 11).await, Some((catalogued(11), 1)));
}
