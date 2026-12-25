//! The pages with a table or a CRUD panel, driven with the tester: a sort, another page and a search run before any row
//! is read, and a row's action with its rows.

use std::cell::Cell;
use std::marker::PhantomData;

use antilia_widgets::crud::EDIT_ACTION;
use antilia_widgets::table::{ACTION_EVENT, NEXT_PAGE_ACTION, SELECT_ACTION, SORT_ACTION_PREFIX};
use bails::{Component, ComponentPath, DataPage, Loaded, Markup, Mode, PageContext, Result};
use bails_test::{StatusCode, Tester};

use crate::address_book::AddressBookPage;
use crate::bean_grid::BeanGridPage;
use crate::builder;
use crate::crud::CrudPage;
use crate::desktop::DesktopPage;
use crate::json_grid::JsonGridPage;
use crate::master_detail::MasterDetailPage;
use crate::shop::ShopPage;
use crate::theme_editor::ThemeEditorPage;

thread_local! {
    /// Whether the last event had its page say what it needs, rather than load everything.
    static SAID: Cell<Option<bool>> = const { Cell::new(None) };
}

/// The page `P`, which tells what its `load_for_event` answers.
struct Watched<P>(PhantomData<P>);

impl<P: DataPage> DataPage for Watched<P> {
    type Params = P::Params;
    type State = P::State;
    type Data = P::Data;

    async fn init(params: P::Params, cx: &PageContext<'_>) -> Result<P::State> {
        P::init(params, cx).await
    }

    async fn load(state: &P::State, cx: &PageContext<'_>) -> Result<P::Data> {
        P::load(state, cx).await
    }

    async fn load_for_event(state: &P::State, target: &ComponentPath, cx: &PageContext<'_>) -> Result<Option<P::Data>> {
        let data = P::load_for_event(state, target, cx).await?;
        SAID.set(Some(data.is_some()));
        Ok(data)
    }

    fn build(page: &Loaded<P::State, P::Data>) -> Box<dyn Component<Loaded<P::State, P::Data>>> {
        P::build(page)
    }

    fn params(state: &P::State) -> Option<P::Params> {
        P::params(state)
    }

    fn template() -> Option<&'static Markup> {
        P::template()
    }
}

/// A tester of the page `P`.
async fn shown<P>() -> Tester
where
    P: DataPage<Params: Default>,
{
    let app = builder(Mode::Development).mount::<Watched<P>>("/watched").build();
    let mut tester = Tester::new(app);
    tester.start::<Watched<P>>(P::Params::default()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// Whether the page said what the event just sent needs.
#[track_caller]
fn assert_said(tester: &Tester, said: bool, event: &str) {
    tester.assert_status(StatusCode::OK);
    assert_eq!(SAID.take(), Some(said), "{event}");
}

/// Sends the table at `path` its action `action`, of the row `key` if any.
async fn act(tester: &mut Tester, path: &str, action: &str, key: &str, said: bool) {
    tester
        .fire_with(path, ACTION_EVENT, &[("action", action), ("key", key)])
        .await;
    assert_said(tester, said, &format!("{action} of {path}"));
}

/// Searches with the form at `path`.
async fn search(tester: &mut Tester, path: &str) {
    tester.form(path).fill("text", "an").submit().await;
    assert_said(tester, true, &format!("the search at {path}"));
}

/// Sorts the panel at `path` by `sort`, if it sorts, shows its next page and searches it.
async fn drive(tester: &mut Tester, path: &str, sort: Option<&str>) {
    let table = format!("{path}:table");
    if let Some(sort) = sort {
        act(tester, &table, &format!("{SORT_ACTION_PREFIX}{sort}"), "", true).await;
    }
    act(tester, &table, NEXT_PAGE_ACTION, "", true).await;
    search(tester, &format!("{table}:crud_search:search")).await;
}

#[tokio::test]
async fn the_grids_say_what_their_events_need() {
    let mut tester = shown::<JsonGridPage>().await;
    act(&mut tester, "users:table", EDIT_ACTION, "1", false).await;
    drive(&mut tester, "users", Some("first_name")).await;

    let mut tester = shown::<BeanGridPage>().await;
    act(&mut tester, "users:table", EDIT_ACTION, "1", false).await;
    drive(&mut tester, "users", Some("first_name")).await;
}

#[tokio::test]
async fn an_infinite_grid_says_what_a_sort_needs() {
    let mut tester = shown::<JsonGridPage>().await;
    let option = "options:settings:infinite_option:infinite";
    tester
        .fire_with(
            option,
            "change",
            &[("settings:infinite_option:infinite", "infinite-on")],
        )
        .await;
    assert_said(&tester, false, "the option");
    let sort = format!("{SORT_ACTION_PREFIX}first_name");
    act(&mut tester, "users:table", &sort, "", true).await;
}

#[tokio::test]
async fn each_window_of_the_desktop_says_what_its_grid_needs() {
    let mut tester = shown::<DesktopPage>().await;
    act(&mut tester, "desktop:json:users:table", EDIT_ACTION, "1", false).await;
    drive(&mut tester, "desktop:json:users", Some("first_name")).await;
    drive(&mut tester, "desktop:bean:users", Some("first_name")).await;
}

#[tokio::test]
async fn the_contacts_say_what_their_events_need() {
    let mut tester = shown::<AddressBookPage>().await;
    act(&mut tester, "split:second:contacts:table", EDIT_ACTION, "1", false).await;
    drive(&mut tester, "split:second:contacts", Some("email")).await;
}

#[tokio::test]
async fn the_tabs_of_the_crud_say_what_their_events_need() {
    let mut tester = shown::<CrudPage>().await;
    act(&mut tester, "tabs:products:crud:table", EDIT_ACTION, "1", false).await;
    for (tab, sort) in [("users", "name"), ("orders", "quantity"), ("products", "name")] {
        drive(&mut tester, &format!("tabs:{tab}:crud"), Some(sort)).await;
    }
}

#[tokio::test]
async fn the_tabs_of_the_shop_say_what_their_events_need() {
    let mut tester = shown::<ShopPage>().await;
    for tab in ["users", "orders", "products"] {
        drive(&mut tester, &format!("tabs:{tab}:crud"), None).await;
    }
}

#[tokio::test]
async fn the_countries_and_their_users_say_what_their_events_need() {
    let mut tester = shown::<MasterDetailPage>().await;
    act(&mut tester, "tables:countries", SELECT_ACTION, "DE", false).await;
    act(&mut tester, "tables:countries", NEXT_PAGE_ACTION, "", true).await;
    act(&mut tester, "tables:users", NEXT_PAGE_ACTION, "", true).await;
    let sort = format!("{SORT_ACTION_PREFIX}first_name");
    act(&mut tester, "tables:users", &sort, "", true).await;
}

#[tokio::test]
async fn the_grids_of_the_theme_editor_say_what_their_events_need() {
    let mut tester = shown::<ThemeEditorPage>().await;
    for grid in ["preview:tabs:json_grid:users", "preview:tabs:bean_grid:users"] {
        let sort = format!("{SORT_ACTION_PREFIX}first_name");
        act(&mut tester, grid, &sort, "", true).await;
        act(&mut tester, grid, NEXT_PAGE_ACTION, "", true).await;
        search(&mut tester, &format!("{grid}:search:search")).await;
    }
}
