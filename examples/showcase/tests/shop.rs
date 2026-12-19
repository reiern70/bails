//! The showcase's shop, `/shop`: a session's own, listed, searched and changed in its tabs, its dialogs stacked three
//! deep; and what it refuses.

use antilia_widgets::crud::{DELETE_ACTION, EDIT_ACTION, NEW_ACTION};
use antilia_widgets::table::ACTION_EVENT;
use bails::Mode;
use bails_test::{StatusCode, Tester};
use showcase::{ShopPage, app};

const ORDER: &str = "tabs:orders:crud:edit:form";

async fn shop() -> Tester {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<ShopPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// Whether the dialog at `path` is open: the server writes the text of its cross only then.
fn is_open(tester: &Tester, path: &str) -> bool {
    let element = tester.element(path).unwrap_or_else(|| panic!("no element at {path}"));
    element.attribute("data-close-label").is_some()
}

async fn act(tester: &mut Tester, tab: &str, action: &str, key: &str) {
    tester
        .fire_with(
            &format!("tabs:{tab}:crud:table"),
            ACTION_EVENT,
            &[("action", action), ("key", key)],
        )
        .await;
}

#[tokio::test]
async fn the_shop_lists_its_users_orders_and_products() {
    let tester = shop().await;
    for shown in ["Ana Morales", "hugo@example.com", "Garden hose", "Marbles", "Harbour"] {
        tester.assert_contains(shown);
    }
    // A shop of the session alone has no line of changes, unlike the one in SQLite.
    tester.assert_not_contains("You have not changed anything");
}

#[tokio::test]
async fn the_dialogs_stack_three_deep_and_choose_what_they_created() {
    let mut tester = shop().await;
    act(&mut tester, "orders", NEW_ACTION, "").await;
    tester.click(&format!("{ORDER}:fields:new_customer")).await;
    assert!(is_open(&tester, "new_customer:edit") && is_open(&tester, "tabs:orders:crud:edit"));
    tester.assert_text("new_customer:edit:title", "New user");
    tester
        .form("new_customer:edit:form")
        .fill("fields:name", "<b>Iris</b>")
        .fill("fields:email", "iris@example.com")
        .submit_with("save")
        .await;
    assert!(!is_open(&tester, "new_customer:edit") && is_open(&tester, "tabs:orders:crud:edit"));
    tester
        .assert_updated(&format!("{ORDER}:fields:customer"))
        .assert_not_contains("<b>Iris</b>");

    tester.click(&format!("{ORDER}:fields:new_product")).await;
    tester.click("new_product:edit:form:fields:new_warehouse").await;
    assert!(is_open(&tester, "new_warehouse:edit") && is_open(&tester, "new_product:edit"));
    tester
        .form("new_warehouse:edit:form")
        .fill("fields:name", "Airport")
        .select("fields:city", "Santiago")
        .submit_with("save")
        .await;
    assert!(!is_open(&tester, "new_warehouse:edit") && is_open(&tester, "new_product:edit"));
    tester
        .form("new_product:edit:form")
        .fill("fields:name", "Lantern")
        .fill("fields:price", "19.90")
        .submit_with("save")
        .await;
    assert!(!is_open(&tester, "new_product:edit"));
    tester
        .form(ORDER)
        .fill("fields:quantity", "3")
        .submit_with("save")
        .await;
    assert!(!is_open(&tester, "tabs:orders:crud:edit"));

    tester.get("/shop").await;
    for kept in ["iris@example.com", "Lantern", "Airport"] {
        tester.assert_contains(kept);
    }

    // Another session's shop is as it was.
    let other = shop().await;
    other.assert_not_contains("Lantern");
}

#[tokio::test]
async fn an_order_takes_a_user_and_a_product_of_the_shop_and_so_many_at_most() {
    let mut tester = shop().await;
    act(&mut tester, "orders", NEW_ACTION, "").await;
    tester
        .form(ORDER)
        .fill("fields:customer", "999")
        .fill("fields:product", "1")
        .fill("fields:quantity", "1000")
        .submit_with("save")
        .await;
    assert!(is_open(&tester, "tabs:orders:crud:edit"));
    for field in ["customer", "quantity"] {
        let path = format!("{ORDER}:fields:{field}");
        let element = tester.element(&path).unwrap_or_else(|| panic!("no element at {path}"));
        assert!(element.html().contains("aria-invalid=\"true\""), "{field} is refused");
    }
}

#[tokio::test]
async fn a_user_is_edited_and_deleted() {
    let mut tester = shop().await;
    act(&mut tester, "users", EDIT_ACTION, "8").await;
    tester
        .form("tabs:users:crud:edit:form")
        .fill("fields:name", "Hugo Renard")
        .submit_with("save")
        .await;
    tester.get("/shop").await;
    tester
        .assert_contains("Hugo Renard")
        .assert_not_contains("Hugo Lambert");

    act(&mut tester, "users", DELETE_ACTION, "8").await;
    tester.form("tabs:users:crud:delete:confirm").submit_with("yes").await;
    tester.get("/shop").await;
    tester.assert_not_contains("Hugo Renard");
}

#[tokio::test]
async fn a_product_keeps_its_price_and_the_rest_of_the_session() {
    let mut tester = shop().await;
    act(&mut tester, "users", DELETE_ACTION, "8").await;
    tester.form("tabs:users:crud:delete:confirm").submit_with("yes").await;
    act(&mut tester, "products", EDIT_ACTION, "6").await;
    tester
        .form("tabs:products:crud:edit:form")
        .fill("fields:price", "6.49")
        .submit_with("save")
        .await;
    tester.get("/shop").await;
    tester.assert_contains("6.49").assert_not_contains("Hugo Lambert");
}
