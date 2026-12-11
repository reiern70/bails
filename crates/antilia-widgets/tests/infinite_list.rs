//! The infinite list (#116): its entries a page at a time, the next ones by Ajax or by its link, its actions by key,
//! its status, and what it refuses.

use antilia_widgets::WidgetTextsExt;
use antilia_widgets::infinite_list::{InfiniteList, TOP_CALL};
use antilia_widgets::table::{MORE_ACTION, Reading, TableData, TableState};
use bails::data::{DataProvider, Query, SortOrder};
use bails::text::Texts;
use bails::{
    App, Component, ComponentExt, Container, DataPage, InState, Keyed, Label, Loaded, Mode, PageContext, Result, lens,
    template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[template("templates/infinite_list.html")]
struct ListsView;

#[derive(Clone, Serialize)]
struct User {
    id: u32,
    name: String,
}

impl Keyed for User {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

/// Sixty users, the ninth of whose name needs escaping, whose names hold the filter's text, by id or by name.
struct Users;

fn users(filter: &str) -> Vec<User> {
    (1..=60)
        .map(|id| User {
            id,
            name: if id == 9 {
                "Nine <&>".to_owned()
            } else {
                format!("User {id:02}")
            },
        })
        .filter(|user| user.name.contains(filter))
        .collect()
}

impl DataProvider for Users {
    type Row = User;
    type Filter = String;

    async fn count(&self, filter: &String, _cx: &PageContext<'_>) -> Result<u64> {
        Ok(users(filter).len() as u64)
    }

    async fn rows(&self, query: &Query<'_, String>, _cx: &PageContext<'_>) -> Result<Vec<User>> {
        let mut rows = users(query.filter);
        if let Some(sort) = query.sort.filter(|sort| sort.key == "name") {
            rows.sort_by(|a, b| a.name.cmp(&b.name));
            if sort.order == SortOrder::Descending {
                rows.reverse();
            }
        }
        Ok(query.slice(&rows).to_vec())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<User>> {
        Ok(users("").into_iter().find(|user| user.id == *id))
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    users: TableState<String>,
    few: TableState<String>,
    chosen: String,
}

struct Data {
    users: TableData<User>,
    few: TableData<User>,
}

type View = Loaded<Shown, Data>;

struct ListsPage;

impl DataPage for ListsPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        Ok(Data {
            users: Reading::new()
                .per_page(24)
                .infinite()
                .load(&Users, &shown.users, cx)
                .await?,
            few: Reading::new()
                .per_page(10)
                .infinite()
                .most(15)
                .load(&Users, &shown.few, cx)
                .await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(ListsView {
            users: InfiniteList::new(InState(lens!(Shown => users)), |page: &View| &page.data().users)
                .label("users")
                .scrolling()
                .entry_action("details")
                .action("details", |page: &mut View, user: &User, cx| {
                    page.chosen = format!("details {}", user.name);
                    cx.add("chosen");
                })
                .action("edit", |page: &mut View, user: &User, cx| {
                    page.chosen = format!("edit {}", user.id);
                    cx.add("chosen");
                })
                .on_not_found(|page: &mut View, action, key, cx| {
                    page.chosen = format!("gone {action} {key}");
                    cx.add("chosen");
                }),
            few: InfiniteList::new(InState(lens!(Shown => few)), |page: &View| &page.data().few),
            chosen: Label::new(|page: &View| page.chosen.clone()).with_markup_id(),
            filter: Container::empty().on("click", |page: &mut View, cx| {
                page.users.set_filter("Nobody".to_owned());
                page.users.set_page(0);
                antilia_widgets::infinite_list::reload(cx, "users");
            }),
        })
    }
}

const TEXTS: &str = "
users = The users
details = Details
";

async fn page() -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ListsPage>("/lists")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ListsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn written(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the list is there").html().to_owned()
}

/// The keys of the entries of the list at `path`, in their order.
fn keys(tester: &Tester, path: &str) -> Vec<String> {
    written(tester, path)
        .split("data-key=\"")
        .skip(1)
        .map(|rest| rest[..rest.find('"').expect("the key ends")].to_owned())
        .collect()
}

fn numbers(from: u32, to: u32) -> Vec<String> {
    (from..=to).map(|number| number.to_string()).collect()
}

/// The URL of the list's link whose event name holds `hex`, as the browser follows it.
fn link(tester: &Tester, hex: &str) -> String {
    let html = tester.html();
    html.match_indices("href=\"")
        .map(|(at, start)| {
            let rest = &html[at + start.len()..];
            rest[..rest.find('"').expect("the href ends")].replace("&amp;", "&")
        })
        .find(|href| href.contains(hex))
        .unwrap_or_else(|| panic!("no link {hex}"))
}

fn hex(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02x}")).collect()
}

#[tokio::test]
async fn the_list_writes_its_first_page_of_entries_from_their_template() {
    let tester = page().await;
    assert_eq!(keys(&tester, "users"), numbers(1, 24));
    let html = written(&tester, "users");
    for part in [
        r#"class="json-infinite-list json-infinite-list--scrolling""#,
        r#"data-antilia-scrollbar="""#,
        r#"role="feed" aria-busy="false" aria-label="The users" data-antilia-infinite-list="" data-antilia-loading="Loading…""#,
        r#"data-bails-on-action="/lists?e=users.action""#,
        r#"<article class="json-infinite-list-item" data-key="1" tabindex="0" aria-posinset="1" aria-setsize="60" data-dt-action="details"><h3>User 01</h3>"#,
        r#"<h3>Nine &lt;&amp;&gt;</h3>"#,
        r#"e=users.action-65646974-3234~"#,
        r#">Edit 24</a>"#,
        r#"<button type="button" data-dt-action="details" title="Details">Details</button></article>"#,
        r#"<div class="json-infinite-list-status" role="status" hidden=""></div><a class="json-infinite-list-more" href=""#,
        r#"data-dt-action="_antilia-more">Show more</a>"#,
    ] {
        assert!(html.contains(part), "{part} in {html}");
    }
    let page = tester.html();
    assert!(
        page.contains("/_bails/widgets/modules/infinite-list-"),
        "the module is in the head"
    );
    assert!(
        page.contains("/_bails/widgets/infinite-list-"),
        "the style sheet is in the head"
    );
    assert!(page.contains("/widgets/modules/scrollbar-"), "the scroll bars' module");
    let few = written(&tester, "few");
    assert!(
        few.contains(r#"class="json-infinite-list" role="feed" aria-busy="false" data-antilia-infinite-list="""#),
        "{few}"
    );
    assert!(
        !few.contains("data-antilia-scrollbar") && !few.contains("aria-label"),
        "{few}"
    );
    assert!(
        few.contains(r#"<article class="json-infinite-list-item" data-key="1" tabindex="0" aria-posinset="1" aria-setsize="60">User 01</article>"#),
        "{few}"
    );
}

#[tokio::test]
async fn the_next_entries_come_a_page_at_a_time_until_all_are_shown() {
    let mut tester = page().await;
    tester.fire_with("users", "action", &[("action", MORE_ACTION)]).await;
    tester.assert_status(StatusCode::OK).assert_updated("users");
    assert_eq!(keys(&tester, "users"), numbers(1, 48));
    tester.fire_with("users", "action", &[("action", MORE_ACTION)]).await;
    assert_eq!(keys(&tester, "users"), numbers(1, 60));
    let html = written(&tester, "users");
    assert!(
        html.contains(r#"<div class="json-infinite-list-status" role="status">All 60 shown</div>"#),
        "{html}"
    );
    assert!(!html.contains("json-infinite-list-more"), "{html}");
    tester.fire_with("users", "action", &[("action", MORE_ACTION)]).await;
    assert_eq!(keys(&tester, "users"), numbers(1, 60), "nothing more");
    tester.reload().await;
    assert_eq!(keys(&tester, "users"), numbers(1, 60), "the state keeps the page");
}

#[tokio::test]
async fn a_list_at_its_most_says_how_many_it_shows() {
    let mut tester = page().await;
    assert_eq!(keys(&tester, "few"), numbers(1, 10));
    tester.fire_with("few", "action", &[("action", MORE_ACTION)]).await;
    assert_eq!(keys(&tester, "few"), numbers(1, 15));
    let html = written(&tester, "few");
    assert!(
        html.contains(r#"role="status">The first 15 of 60 shown</div>"#),
        "{html}"
    );
}

#[tokio::test]
async fn the_links_show_more_and_run_actions_without_javascript() {
    let mut tester = page().await;
    let url = link(&tester, &format!("users.action-{}~", hex(MORE_ACTION)));
    tester.get(&url).await;
    tester.reload().await;
    assert_eq!(keys(&tester, "users"), numbers(1, 48));
    let url = link(&tester, &format!("users.action-{}-{}~", hex("edit"), hex("30")));
    tester.get(&url).await;
    tester.reload().await;
    tester.assert_text("chosen", "edit 30");
}

#[tokio::test]
async fn an_action_runs_with_the_row_of_its_entry() {
    let mut tester = page().await;
    tester
        .fire_with("users", "action", &[("action", "details"), ("key", "9")])
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_updated("chosen")
        .assert_not_updated("users")
        .assert_text("chosen", "details Nine <&>");
}

#[tokio::test]
async fn an_entry_the_list_no_longer_shows_renders_it_again() {
    let mut tester = page().await;
    tester
        .fire_with("users", "action", &[("action", "edit"), ("key", "40")])
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_updated("users")
        .assert_text("chosen", "gone edit 40");
}

#[tokio::test]
async fn a_new_filter_starts_the_list_over_at_its_top() {
    let mut tester = page().await;
    tester.fire_with("users", "action", &[("action", MORE_ACTION)]).await;
    tester.fire("filter", "click").await;
    tester.assert_updated("users");
    let html = written(&tester, "users");
    assert!(html.contains(r#"role="status">Nothing to show</div>"#), "{html}");
    assert!(keys(&tester, "users").is_empty(), "{html}");
    let calls = tester.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].name, TOP_CALL);
    assert_eq!(calls[0].args, vec![json!({ "id": "bails-users" })]);
}

#[tokio::test]
async fn what_the_list_does_not_take_is_refused() {
    let long = "1".repeat(2000);
    for (fields, status) in [
        (vec![("action", "delete"), ("key", "1")], StatusCode::BAD_REQUEST),
        (vec![("action", "edit")], StatusCode::BAD_REQUEST),
        (
            vec![("action", "edit"), ("key", long.as_str())],
            StatusCode::BAD_REQUEST,
        ),
        (vec![("key", "1")], StatusCode::BAD_REQUEST),
    ] {
        let mut tester = page().await;
        tester.fire_with("users", "action", &fields).await;
        tester.assert_status(status);
    }
    let mut tester = page().await;
    let url = link(&tester, &format!("users.action-{}-{}~", hex("edit"), hex("3")))
        .replace(&format!("-{}~", hex("3")), &format!("-{}~", hex("4")));
    tester.get(&url).await;
    tester.assert_status(StatusCode::FORBIDDEN);
}
