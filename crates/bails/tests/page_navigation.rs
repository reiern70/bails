//! What a navigator shows (#1391): how many links to pages, what they say, its label and its links to the ends, and
//! markup of the application's own; for a `PagingNavigator` and for the toolbar of a `DataTable`.

use bails::data::{DataProvider, Query};
use bails::table::{DataTable, PageNavigation, PagingNavigator, PropertyColumn, TableRows, TableState, TableTextsExt};
use bails::{
    App, Component, ComponentExt, Container, DataPage, InState, Keyed, Loaded, Mode, PageContext, Result, Text, Texts,
    lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

#[derive(Clone)]
struct Item(u32);

impl Keyed for Item {
    type Key = u32;

    fn key(&self) -> u32 {
        self.0
    }
}

struct Items;

impl DataProvider for Items {
    type Row = Item;
    type Filter = ();

    async fn count(&self, _filter: &(), _cx: &PageContext<'_>) -> Result<u64> {
        Ok(95)
    }

    async fn rows(&self, query: &Query<'_, ()>, _cx: &PageContext<'_>) -> Result<Vec<Item>> {
        Ok(query.slice(&(1..=95).map(Item).collect::<Vec<_>>()).to_vec())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<Item>> {
        Ok((1..=95).contains(id).then_some(Item(*id)))
    }
}

#[template("templates/page_navigation.html")]
struct ItemsView;

#[template("templates/own_pagination.html")]
struct OwnPagination;

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    items: TableState,
}

type View = Loaded<Shown, TableRows<Item>>;

struct ItemsPage;

fn navigator(navigation: PageNavigation<View>) -> PagingNavigator<View, Item> {
    PagingNavigator::new(InState(lens!(Shown => items)), |page: &View| page.data()).navigation(navigation)
}

impl DataPage for ItemsPage {
    type Params = ();
    type State = Shown;
    type Data = TableRows<Item>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<TableRows<Item>> {
        TableRows::load(&Items, &shown.items, 10, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(ItemsView {
            narrow: Container::new(items_view::Narrow {
                navigator: navigator(PageNavigation::new().page_links(0).without_label().without_ends()),
            })
            .with_markup_id(),
            worded: Container::new(items_view::Worded {
                navigator: navigator(
                    PageNavigation::new()
                        .page_links(4)
                        .margin(0)
                        .page_text(|page: &View, rows| {
                            format!("<{}–{} of {}>", rows.from, rows.to, page.data().count())
                        }),
                ),
            })
            .with_markup_id(),
            own: Container::new(items_view::Own {
                navigator: navigator(PageNavigation::new().template(OwnPagination {
                    previous: (),
                    pages: (),
                    next: (),
                })),
            })
            .with_markup_id(),
            table: DataTable::new(InState(lens!(Shown => items)), |page: &View| page.data())
                .column(PropertyColumn::new("item", |item: &Item| item.0))
                .navigation(
                    PageNavigation::new()
                        .page_links(3)
                        .without_ends()
                        .page_text(|_, rows| Text::new("rows").with("from", rows.from).with("to", rows.to)),
                ),
        })
    }
}

async fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", "item = Item\nrows = { $from } to { $to }\n")
        .table_texts(&["en"])
        .default_language("en")
        .build()
        .unwrap();
    let app = App::builder()
        .mount::<ItemsPage>("/items")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ItemsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

#[tokio::test]
async fn a_navigator_of_previous_and_next_alone() {
    let mut tester = tester().await;
    for hidden in ["label", "first", "pages", "last"] {
        tester.assert_invisible(&format!("narrow:navigator:{hidden}"));
    }
    tester.click("narrow:navigator:next").await;
    tester
        .assert_updated("narrow")
        .assert_no_attribute("narrow:navigator:previous", "aria-disabled");
}

#[tokio::test]
async fn the_links_say_the_text_of_their_page_and_move_past_their_margin() {
    let mut tester = tester().await;
    tester
        .assert_text("worded:navigator:pages:1:page", "<1–10 of 95>")
        .assert_attribute("worded:navigator:pages:2:page", "title", "Go to page 2")
        .assert_contains("&lt;1–10 of 95&gt;")
        .assert_invisible("worded:navigator:pages:5");

    tester.click("worded:navigator:pages:4:page").await;
    tester
        .assert_visible("worded:navigator:pages:1")
        .assert_invisible("worded:navigator:pages:5");
    tester.click("worded:navigator:next").await;
    tester
        .assert_invisible("worded:navigator:pages:4")
        .assert_visible("worded:navigator:pages:8");
    tester.click("worded:navigator:last").await;
    tester.assert_text("worded:navigator:pages:10:page", "<91–95 of 95>");
}

#[tokio::test]
async fn a_navigator_in_the_applications_own_markup() {
    let mut tester = tester().await;
    tester
        .assert_contains("<ul class=\"pagination\">")
        .assert_text("own:navigator:previous", "Back")
        .assert_attribute("own:navigator:pages:3:page", "class", "page-link")
        .assert_attribute("own:navigator:next", "title", "Go to next page")
        .assert_invisible("own:navigator:label")
        .assert_invisible("own:navigator:last");

    tester.click("own:navigator:pages:3:page").await;
    tester
        .assert_updated("own")
        .assert_attribute("own:navigator:pages:3:page", "aria-disabled", "true");
}

#[tokio::test]
async fn the_toolbar_of_a_table_shows_what_its_navigation_says() {
    let mut tester = tester().await;
    tester
        .assert_text("table:top:navigation:label", "Showing 1 to 10 of 95")
        .assert_text("table:top:navigation:pages:3:page", "21 to 30")
        .assert_invisible("table:top:navigation:pages:4")
        .assert_invisible("table:top:navigation:first")
        .assert_invisible("table:top:navigation:last");

    tester.click("table:top:navigation:pages:3:page").await;
    tester
        .assert_updated("table")
        .assert_text("table:top:navigation:label", "Showing 21 to 30 of 95");
}
