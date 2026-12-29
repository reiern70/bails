//! The infinite list (#116): its entries a page at a time, the next ones by Ajax or by its link, its actions by key,
//! its status, and what it refuses.

use std::time::Duration;

use antilia_widgets::WidgetTextsExt;
use antilia_widgets::infinite_list::{InfiniteList, TOP_CALL, remove_entry, repaint_entry};
use antilia_widgets::table::{BodyHeight, MORE_ACTION, Reading, RowsPush, TableData, TableState};
use bails::ajax::Timer;
use bails::data::{DataProvider, Query, SortOrder};
use bails::push::{PUSH_EVENT, TopicOf};
use bails::text::Texts;
use bails::{
    App, Component, ComponentExt, Container, DataPage, Handle, InState, Keyed, Label, Loaded, Mode, PageContext,
    Result, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};
use serde_json::json;

const CHOSEN: Handle = Handle::new();

const USERS_ROWS: TopicOf<RowsPush> = TopicOf::new("users");

#[template("templates/infinite_list.html")]
struct ListsView;

/// The list of users, which a handler names by its handle too (#1377).
const USERS: Handle = Handle::new();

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

/// A row whose key is no segment of a path.
#[derive(Clone, Serialize)]
struct Named {
    name: String,
}

impl Keyed for Named {
    type Key = String;

    fn key(&self) -> String {
        self.name.clone()
    }
}

/// Sixty users, the ninth of whose name needs escaping, whose names hold the filter's text, by id or by name.
#[derive(Default)]
struct Users {
    deleted: Vec<u32>,
}

impl Users {
    fn kept(&self, filter: &str) -> Vec<User> {
        let mut users = users(filter);
        users.retain(|user| !self.deleted.contains(&user.id));
        users
    }
}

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
        Ok(self.kept(filter).len() as u64)
    }

    async fn rows(&self, query: &Query<'_, String>, _cx: &PageContext<'_>) -> Result<Vec<User>> {
        let mut rows = self.kept(query.filter);
        if let Some(sort) = query.sort.filter(|sort| sort.key == "name") {
            rows.sort_by(|a, b| a.name.cmp(&b.name));
            if sort.order == SortOrder::Descending {
                rows.reverse();
            }
        }
        Ok(query.slice(&rows).to_vec())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<User>> {
        Ok(self.kept("").into_iter().find(|user| user.id == *id))
    }
}

/// The users, the last first.
struct Newest(Users);

impl DataProvider for Newest {
    type Row = User;
    type Filter = String;

    async fn count(&self, filter: &String, cx: &PageContext<'_>) -> Result<u64> {
        self.0.count(filter, cx).await
    }

    async fn rows(&self, query: &Query<'_, String>, _cx: &PageContext<'_>) -> Result<Vec<User>> {
        let mut rows = self.0.kept(query.filter);
        rows.reverse();
        Ok(query.slice(&rows).to_vec())
    }

    async fn row(&self, id: &u32, cx: &PageContext<'_>) -> Result<Option<User>> {
        self.0.row(id, cx).await
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    users: TableState<String>,
    few: TableState<String>,
    named: TableState<String>,
    history: TableState<String>,
    chosen: String,
    /// The user whose name the page changed.
    renamed: Option<u32>,
    /// The users the page deleted.
    deleted: Vec<u32>,
}

struct Data {
    users: TableData<User>,
    few: TableData<User>,
    named: TableData<Named>,
    history: TableData<User>,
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
        let deleted = Users {
            deleted: shown.deleted.clone(),
        };
        let mut users = Reading::new()
            .per_page(24)
            .infinite()
            .load(&deleted, &shown.users, cx)
            .await?;
        if let Some(id) = shown.renamed {
            let rows = users
                .rows()
                .iter()
                .cloned()
                .map(|user| {
                    if user.id == id {
                        User {
                            name: "Renamed".to_owned(),
                            ..user
                        }
                    } else {
                        user
                    }
                })
                .collect();
            users = TableData::new(rows, users.count(), 0, 24 * (users.page() + 1));
        }
        let named = ["Ada Lovelace", "Alan Turing"]
            .map(|name| Named { name: name.to_owned() })
            .to_vec();
        Ok(Data {
            users,
            few: Reading::new()
                .per_page(10)
                .infinite()
                .most(15)
                .load(&Users::default(), &shown.few, cx)
                .await?,
            named: TableData::new(named, 2, 0, 10),
            // The newest first, as a history's sort has them.
            history: Reading::new()
                .per_page(25)
                .infinite()
                .load(&Newest(deleted), &shown.history, cx)
                .await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(ListsView {
            users: InfiniteList::new(InState(lens!(Shown => users)), |page: &View| &page.data().users)
                .label("users")
                .height(BodyHeight::Window(70))
                .rows_topic(USERS_ROWS)
                .entry_action("details")
                .action("details", |page: &mut View, user: &User, cx| {
                    page.chosen = format!("details {}", user.name);
                    cx.add(&CHOSEN);
                })
                .action("edit", |page: &mut View, user: &User, cx| {
                    page.chosen = format!("edit {}", user.id);
                    cx.add(&CHOSEN);
                })
                .on_not_found(|page: &mut View, action, key, cx| {
                    page.chosen = format!("gone {action} {key}");
                    cx.add(&CHOSEN);
                })
                .handle(USERS),
            few: InfiniteList::new(InState(lens!(Shown => few)), |page: &View| &page.data().few)
                .poll(Duration::from_secs(5))
                .on_timer(Timer::every(Duration::from_secs(60)), |page: &mut View, cx| {
                    page.chosen = "ticked".to_owned();
                    cx.add(&CHOSEN);
                }),
            named: InfiniteList::new(InState(lens!(Shown => named)), |page: &View| &page.data().named)
                .poll(Duration::ZERO)
                .action("rename", |_: &mut View, named: &Named, cx| {
                    repaint_entry(cx, "named", &named.name)
                }),
            history: InfiniteList::new(InState(lens!(Shown => history)), |page: &View| &page.data().history).upwards(),
            chosen: Label::new(|page: &View| page.chosen.clone()).handle(CHOSEN),
            filter: Container::empty().on("click", |page: &mut View, cx| {
                page.users.set_filter("Nobody".to_owned());
                page.users.set_page(0);
                antilia_widgets::infinite_list::reload(cx, "users");
            }),
            rename: Container::empty().on("click", |page: &mut View, cx| {
                page.renamed = Some(5);
                repaint_entry(cx, &USERS, &5);
            }),
            gone: Container::empty().on("click", |_: &mut View, cx| repaint_entry(cx, "users", &40)),
            delete: Container::empty().on("click", |page: &mut View, cx| {
                page.deleted.push(3);
                remove_entry(cx, &USERS, &3);
            }),
            delete_named: Container::empty().on("click", |_: &mut View, cx| {
                remove_entry(cx, "named", &"Ada Lovelace");
            }),
            clear: Container::empty().on("click", |page: &mut View, cx| {
                page.deleted = (1..=60).collect();
                for key in 1..=24 {
                    remove_entry(cx, "users", &key);
                }
            }),
            several: Container::empty().on("click", |page: &mut View, cx| {
                page.renamed = Some(5);
                for key in [7, 40, 5] {
                    repaint_entry(cx, &USERS, &key);
                }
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
        r#"data-antilia-scrollbar="" data-antilia-height="70vh""#,
        r#"role="feed" aria-busy="false" aria-label="The users" data-antilia-infinite-list="" data-antilia-loading="Loading…""#,
        r#"data-bails-on-action="/lists?e=users.action""#,
        r#"class="json-infinite-list-item" data-key="1" tabindex="0" aria-posinset="1" aria-setsize="60" data-dt-action="details" id="bails-users:entries:1""#,
        r#"<h3>User 01</h3>"#,
        r#"<h3>Nine &lt;&amp;&gt;</h3>"#,
        r#"e=users:entries:24.action-65646974-3234~"#,
        r#">Edit 24</a>"#,
        r#"<button type="button" data-dt-action="details" title="Details">Details</button></article>"#,
        r#"class="json-infinite-list-status" role="status" hidden="" id="bails-users:end" bails:path="users:end"></div><a class="json-infinite-list-more" href=""#,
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
        few.contains(r#"class="json-infinite-list-item" data-key="1" tabindex="0" aria-posinset="1" aria-setsize="60" id="bails-few:entries:1""#)
            && few.contains(">User 01</article>"),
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
        html.contains(
            r#"class="json-infinite-list-status" role="status" id="bails-users:end" bails:path="users:end">All 60 shown</div>"#
        ),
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
        html.contains(r#"role="status" id="bails-few:end" bails:path="few:end">The first 15 of 60 shown</div>"#),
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
    let url = link(
        &tester,
        &format!("users:entries:30.action-{}-{}~", hex("edit"), hex("30")),
    );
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
    assert!(
        html.contains(r#"role="status" id="bails-users:end" bails:path="users:end">Nothing to show</div>"#),
        "{html}"
    );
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
    let url = link(
        &tester,
        &format!("users:entries:3.action-{}-{}~", hex("edit"), hex("3")),
    )
    .replace(&format!("-{}~", hex("3")), &format!("-{}~", hex("4")));
    tester.get(&url).await;
    tester.assert_status(StatusCode::FORBIDDEN);
}

/// The ids of the elements the last Ajax answer updated.
fn updated(tester: &Tester) -> Vec<String> {
    tester
        .ajax_answer()
        .map(|answer| answer.updates.iter().map(|update| update.id.clone()).collect())
        .unwrap_or_default()
}

/// The ids of the elements the last Ajax answer took out.
fn removed(tester: &Tester) -> Vec<String> {
    tester
        .ajax_answer()
        .map(|answer| answer.removals.clone())
        .unwrap_or_default()
}

/// The names and arguments of the calls of the last Ajax answer.
fn called(tester: &Tester) -> Vec<(String, Vec<serde_json::Value>)> {
    tester
        .calls()
        .iter()
        .map(|call| (call.name.clone(), call.args.clone()))
        .collect()
}

#[tokio::test]
async fn an_entry_whose_row_is_deleted_leaves_alone_and_the_next_more_fills_its_place() {
    let mut tester = page().await;
    tester.fire("delete", "click").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(removed(&tester), ["bails-users:entries:3"]);
    assert_eq!(updated(&tester), ["bails-users:end"]);
    let end = tester.ajax_answer().expect("an answer").updates[0].html.clone();
    for part in [
        r#" hidden="""#,
        r#" data-antilia-count="59""#,
        r#" data-antilia-rows="24""#,
        r#" data-antilia-first="1""#,
        r#" data-antilia-more="""#,
    ] {
        assert!(end.contains(part), "{part} in {end}");
    }
    let fit = "antilia-infinite-list-fit".to_owned();
    assert_eq!(
        called(&tester),
        [(fit.clone(), vec![json!({ "id": "bails-users", "fill": true })])]
    );

    // The browser shows 23 entries, the server's first 23 rows: the 24th comes alone.
    let more = [("action", MORE_ACTION), ("shown", "23"), ("last", "24")];
    tester.fire_with("users", "action", &more).await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(updated(&tester), ["bails-users:entries:25", "bails-users:end"]);
    let answer = tester.ajax_answer().expect("an answer");
    assert_eq!(answer.updates[0].place.as_ref().expect("a place").into, "bails-users");
    assert!(
        answer.updates[0]
            .html
            .contains(r#"aria-posinset="24" aria-setsize="59""#)
    );
    assert_eq!(called(&tester), [(fit, vec![json!({ "id": "bails-users" })])]);

    let more = [("action", MORE_ACTION), ("shown", "24"), ("last", "25")];
    tester.fire_with("users", "action", &more).await;
    assert_eq!(updated(&tester), ["bails-users:entries"]);
    let added = &tester.ajax_answer().expect("an answer").updates[0].html;
    assert!(
        added.contains(r#"data-key="26""#) && added.contains(r#"data-key="49""#) && !added.contains(r#"data-key="25""#),
        "{added}"
    );
}

#[tokio::test]
async fn the_last_entries_removal_shows_the_empty_text() {
    let mut tester = page().await;
    tester.fire("clear", "click").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(removed(&tester).len(), 24);
    assert_eq!(updated(&tester), ["bails-users:end"]);
    let end = &tester.ajax_answer().expect("an answer").updates[0].html;
    assert!(
        end.contains(">Nothing to show</div>") && !end.contains("hidden") && !end.contains("data-antilia-more"),
        "{end}"
    );
}

#[tokio::test]
async fn an_entry_whose_key_is_no_segment_leaves_with_the_whole_list() {
    let mut tester = page().await;
    tester.fire("delete_named", "click").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(updated(&tester), ["bails-named"]);
    assert!(removed(&tester).is_empty());
}

#[tokio::test]
async fn the_next_entries_come_alone_to_a_list_that_shows_those_before() {
    let mut tester = page().await;
    let more = [("action", MORE_ACTION), ("shown", "24"), ("last", "24")];
    tester.fire_with("users", "action", &more).await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(updated(&tester), ["bails-users:entries"]);
    let answer = tester.ajax_answer().expect("an answer");
    let place = answer.updates[0].place.as_ref().expect("a place");
    assert_eq!((place.into.as_str(), &place.before), ("bails-users", &None));
    assert_eq!(answer.append.len(), 1);
    assert_eq!(answer.append[0].name, "antilia-infinite-list-added");
    let added = answer.updates[0].html.clone();
    let keys_of = |html: &str| html.matches("data-key=\"").count();
    assert_eq!(keys_of(&added), 24, "{added}");
    for part in [
        r#"data-key="25" tabindex="0" aria-posinset="25" aria-setsize="60" data-dt-action="details" id="bails-users:entries:25""#,
        r#"e=users:entries:48.action-65646974-3438~"#,
        &format!("e=users.action-{}~", hex(MORE_ACTION)),
    ] {
        assert!(added.contains(part), "{part} in {added}");
    }
    tester.reload().await;
    assert_eq!(keys(&tester, "users"), numbers(1, 48), "the state keeps the page");

    let more = [("action", MORE_ACTION), ("shown", "48"), ("last", "48")];
    tester.fire_with("users", "action", &more).await;
    let added = tester.ajax_answer().expect("an answer").updates[0].html.clone();
    assert_eq!(keys_of(&added), 12, "{added}");
    assert!(added.contains("role=\"status\">All 60 shown</div>"), "{added}");
    assert!(!added.contains("json-infinite-list-more"), "{added}");
}

#[tokio::test]
async fn a_list_that_shows_other_entries_than_the_server_thinks_renders_again() {
    for (shown, last) in [("23", "24"), ("24", "25"), ("x", "24")] {
        let mut tester = page().await;
        let more = [("action", MORE_ACTION), ("shown", shown), ("last", last)];
        tester.fire_with("users", "action", &more).await;
        tester.assert_status(StatusCode::OK);
        assert_eq!(updated(&tester), ["bails-users"], "{shown} {last}");
        assert_eq!(keys(&tester, "users"), numbers(1, 48));
    }
}

#[tokio::test]
async fn an_entry_whose_row_changed_is_repainted_alone() {
    let mut tester = page().await;
    tester.fire("rename", "click").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(updated(&tester), ["bails-users:entries:5"]);
    let entry = written(&tester, "users:entries:5");
    assert!(
        entry.contains(r#"data-key="5" tabindex="0" aria-posinset="5" aria-setsize="60" data-dt-action="details""#)
            && entry.contains("<h3>Renamed</h3>")
            && entry.contains("e=users:entries:5.action-65646974-35~"),
        "{entry}"
    );
    assert_eq!(keys(&tester, "users"), numbers(1, 24), "the others stay");
}

#[tokio::test]
async fn an_entry_the_list_no_longer_shows_leaves_when_repainted() {
    let mut tester = page().await;
    tester.fire("gone", "click").await;
    tester.assert_status(StatusCode::OK);
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.updates.len(), 1);
    assert_eq!(answer.updates[0].id, "bails-users:entries:40");
    assert!(
        answer.updates[0].html.contains("data-bails-placeholder"),
        "{}",
        answer.updates[0].html
    );
    assert!(
        !answer.updates[0].html.contains("data-key"),
        "{}",
        answer.updates[0].html
    );
}

#[tokio::test]
async fn entries_repainted_together_are_found_in_one_pass_each_with_its_row() {
    let mut tester = page().await;
    tester.fire("several", "click").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(
        updated(&tester),
        [
            "bails-users:entries:7",
            "bails-users:entries:40",
            "bails-users:entries:5"
        ]
    );
    let answer = tester.ajax_answer().expect("an Ajax answer");
    let [seven, gone, renamed] = [0, 1, 2].map(|at| answer.updates[at].html.as_str());
    assert!(
        seven.contains(r#"data-key="7" tabindex="0" aria-posinset="7""#) && !seven.contains("Renamed"),
        "{seven}"
    );
    assert!(
        gone.contains("data-bails-placeholder") && !gone.contains("data-key"),
        "{gone}"
    );
    assert!(
        renamed.contains(r#"data-key="5" tabindex="0" aria-posinset="5""#) && renamed.contains("<h3>Renamed</h3>"),
        "{renamed}"
    );
}

#[tokio::test]
async fn an_entry_whose_key_is_no_segment_is_written_in_place_and_repaints_the_list() {
    let mut tester = page().await;
    let html = written(&tester, "named");
    assert!(
        html.contains(r#"<article class="json-infinite-list-item" data-key="Ada Lovelace" tabindex="0" aria-posinset="1" aria-setsize="2">Ada Lovelace</article>"#),
        "{html}"
    );
    tester
        .fire_with("named", "action", &[("action", "rename"), ("key", "Alan Turing")])
        .await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(updated(&tester), ["bails-named"]);
}

/// Sends the list the event of a push that fired `topic` with `data`, as the browser does.
async fn pushed(tester: &mut Tester, topic: &str, data: Option<&str>) {
    let mut fields = vec![("topic", topic)];
    fields.extend(data.map(|data| ("data", data)));
    tester.fire_with("users", PUSH_EVENT, &fields).await;
}

#[tokio::test]
async fn a_push_repaints_alone_the_entries_it_names_that_the_list_shows() {
    let mut tester = page().await;
    let tag = written(&tester, "users");
    let tag = &tag[..tag.find('>').expect("the tag ends")];
    assert!(tag.contains(r#" data-bails-push="users~"#), "{tag}");
    assert!(tag.contains(r#" data-bails-on-push="/lists?e=users.push""#), "{tag}");

    let changed = serde_json::to_string(&RowsPush::changed([3, 40, 7])).expect("JSON");
    pushed(&mut tester, "users", Some(&changed)).await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(
        updated(&tester),
        ["bails-users:entries:3", "bails-users:entries:7", "bails-users:end"]
    );
    assert_eq!(
        removed(&tester),
        ["bails-users:entries:40"],
        "the browser skips one it never showed"
    );

    let shown = serde_json::to_string(&RowsPush::changed([3])).expect("JSON");
    pushed(&mut tester, "users", Some(&shown)).await;
    assert_eq!(updated(&tester), ["bails-users:entries:3"]);
    assert!(removed(&tester).is_empty());

    let none = serde_json::to_string(&RowsPush::changed([40])).expect("JSON");
    pushed(&mut tester, "users", Some(&none)).await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(updated(&tester), ["bails-users:end"]);

    let order = serde_json::to_string(&RowsPush::order([2, 1])).expect("JSON");
    pushed(&mut tester, "users", Some(&order)).await;
    tester.assert_status(StatusCode::OK);
    assert!(updated(&tester).is_empty());

    pushed(&mut tester, "users", None).await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(updated(&tester), ["bails-users"]);

    pushed(&mut tester, "others", None).await;
    tester.assert_status(StatusCode::NOT_FOUND);
    let many = serde_json::to_string(&RowsPush::changed(0..2000)).expect("JSON");
    let mut tester = page().await;
    pushed(&mut tester, "users", Some(&many)).await;
    tester.assert_status(StatusCode::BAD_REQUEST);
    let few = page().await;
    assert!(
        !written(&few, "few").contains("data-bails-push"),
        "a list without a topic"
    );
}

#[tokio::test]
async fn a_polled_list_renders_the_entries_it_shows_again() {
    let mut tester = page().await;
    for (path, every) in [("few", "5000 timer-2:60000"), ("named", "1000")] {
        let html = written(&tester, path);
        for part in [
            format!(r#" data-bails-timer="{every}""#),
            format!(r#" data-bails-on-timer="/lists?e={path}.timer""#),
        ] {
            assert!(html.contains(&part), "{part} in {html}");
        }
    }
    assert!(
        !written(&tester, "users").contains("data-bails-timer"),
        "a list without a poll"
    );

    let more = [("action", MORE_ACTION), ("shown", "10"), ("last", "10")];
    tester.fire_with("few", "action", &more).await;
    tester.fire("few", "timer").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(updated(&tester), ["bails-few"]);
    assert_eq!(keys(&tester, "few"), numbers(1, 15), "the pages loaded stay");

    // A timer added to the list ticks beside its poll.
    tester.fire("few", "timer-2").await;
    assert_eq!(updated(&tester), ["bails-chosen"]);
    tester.assert_text("chosen", "ticked");
}

#[tokio::test]
async fn a_list_that_grows_upwards_shows_the_newest_last_and_the_earlier_ones_before() {
    let mut tester = page().await;
    let html = written(&tester, "history");
    assert_eq!(keys(&tester, "history"), numbers(36, 60));
    assert!(html.contains("data-antilia-upwards=\"\""), "{html}");
    assert!(
        html.contains(r#"data-key="60" tabindex="0" aria-posinset="60" aria-setsize="60""#),
        "{html}"
    );
    let (link, entry) = (html.find(">Show earlier</a>").unwrap(), html.find("<article").unwrap());
    assert!(link < entry, "the link is above the entries: {html}");

    // The browser shows what the server thinks: the earlier entries come alone.
    let more = [("action", MORE_ACTION), ("shown", "25"), ("last", "36")];
    tester.fire_with("history", "action", &more).await;
    tester.assert_updated("history:entries");
    assert_eq!(keys(&tester, "history:entries"), numbers(11, 35));

    // Any other state of it renders the list again, whole.
    tester
        .fire_with(
            "history",
            "action",
            &[("action", MORE_ACTION), ("shown", "3"), ("last", "58")],
        )
        .await;
    tester.assert_updated("history");
    assert_eq!(keys(&tester, "history"), numbers(1, 60));
    let html = written(&tester, "history");
    assert!(!html.contains("Show earlier"), "{html}");
    assert!(html.contains(">All 60 shown</div>"), "{html}");
}
