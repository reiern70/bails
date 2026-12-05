//! The account's tabs, driven with the tester (#8): the page opens at its first tab, or at the one its URL names; a tab
//! chosen by Ajax brings its panel, takes the one left out of the page and goes into the URL; the plan upgraded in its
//! tab shows in the invoices' tab when it is chosen; and the tabs' links work without the client.

use account::{AccountPage, Tab};
use bails::Mode;
use bails_test::{StatusCode, Tester};

async fn account(tab: Option<&str>) -> Tester {
    let mut tester = Tester::new(account::app(Mode::Development));
    tester
        .start::<AccountPage>(Tab {
            tab: tab.map(str::to_owned),
        })
        .await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The tab chosen on the current page, as the tabs' options say.
fn chosen(tester: &Tester) -> String {
    let options = tester
        .element("tabs")
        .and_then(|tabs| tabs.attribute("data-antilia-options").map(str::to_owned))
        .expect("the tabs have their options");
    let start = options
        .find("\"selected\":\"")
        .expect("the options name the tab chosen")
        + "\"selected\":\"".len();
    options[start..start + options[start..].find('"').unwrap()].to_owned()
}

#[tokio::test]
async fn the_page_opens_at_its_first_tab_with_its_panel_alone() {
    let tester = account(None).await;

    assert_eq!(chosen(&tester), "profile");
    tester
        .assert_text("tabs:profile:name", "Ada Lovelace")
        .assert_contains("<span class=\"antilia-tab-title\">Invoices</span>");
    assert!(
        tester.element("tabs:plan:current").is_none(),
        "the plan's panel waits until it is chosen"
    );
    assert!(tester.element("tabs:plan").unwrap().attribute("data-load").is_some());
}

#[tokio::test]
async fn a_tab_chosen_brings_its_panel_and_goes_into_the_url() {
    let mut tester = account(None).await;

    tester
        .fire_with("tabs", "select", &[("tab", "plan"), ("from", "profile")])
        .await;

    tester
        .assert_updated("tabs:plan")
        .assert_updated("tabs:profile")
        .assert_text("tabs:plan:current", "Free");
    assert!(
        tester.element("tabs:profile:name").is_none(),
        "the panel left is out of the page"
    );
    assert!(tester.url().starts_with("/?tab=plan&"), "{}", tester.url());

    tester.reload().await;

    assert_eq!(chosen(&tester), "plan");
    tester.assert_text("tabs:plan:current", "Free");
}

#[tokio::test]
async fn the_plan_upgraded_shows_in_the_invoices_tab() {
    let mut tester = account(Some("plan")).await;

    tester.click("tabs:plan:upgrade").await;

    tester
        .assert_updated("tabs:plan")
        .assert_text("tabs:plan:current", "Pro")
        .assert_invisible("tabs:plan:upgrade");

    tester
        .fire_with("tabs", "select", &[("tab", "invoices"), ("from", "plan")])
        .await;

    tester
        .assert_updated("tabs:invoices")
        .assert_invisible("tabs:invoices:none")
        .assert_text("tabs:invoices:rows:0:what", "Pro plan")
        .assert_text("tabs:invoices:rows:0:amount", "12.00");
}

#[tokio::test]
async fn the_tabs_links_open_the_page_at_their_tab_without_javascript() {
    let mut tester = account(None).await;
    tester.set_javascript(false);

    tester.get("/?tab=invoices").await;

    assert_eq!(chosen(&tester), "invoices");
    tester.assert_text("tabs:invoices:none", "No invoices yet.");
    assert!(tester.element("tabs:profile:name").is_none());
}
