//! A provider's rows a page at a time in the page's own markup (#498), on the showcase's `/lists`: the navigators of
//! the list and of the grid turn their pages by Ajax, each updating its own section, without loading the page again.

use axum::Router;
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_path};

const LIST: &str = "byPath('users:navigator:label')?.textContent";
const GRID: &str = "byPath('gallery:navigator:label')?.textContent";

/// The JavaScript expression of the number of empty cells that end the grid's row `row`.
fn empty_cells(row: u32) -> String {
    format!("document.querySelectorAll('td[bails\\\\:path=\"gallery:grid:{row}:cells\"]:empty').length")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_navigators_of_a_list_and_a_grid_turn_their_pages_by_ajax() {
    let server = Server::start(Router::new().bails(showcase::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/lists")).await;
    tab.wait_for(
        "window.Bails !== undefined && document.readyState === 'complete' && \
         !document.documentElement.classList.contains('antilia-page-loading')",
    )
    .await;

    tab.wait_for(&format!(
        "{LIST} === 'Showing 1 to 8 of 1000' && {GRID} === 'Showing 1 to 10 of 1000'"
    ))
    .await;
    assert_eq!(tab.eval::<u32>(&empty_cells(3)).await, 2);
    tab.run("window.marker = 'kept'").await;

    tab.click(&by_path("users:navigator:next")).await;
    tab.wait_for(&format!("{LIST} === 'Showing 9 to 16 of 1000'")).await;
    assert_eq!(tab.eval::<String>(GRID).await, "Showing 1 to 10 of 1000");

    tab.click(&by_path("gallery:navigator:last")).await;
    tab.wait_for(&format!("{GRID} === 'Showing 991 to 1000 of 1000'")).await;
    assert_eq!(tab.eval::<String>(LIST).await, "Showing 9 to 16 of 1000");
    assert_eq!(tab.eval::<u32>(&empty_cells(3)).await, 2);

    tab.click(&by_path("gallery:navigator:pages:99:page")).await;
    tab.wait_for(&format!("{GRID} === 'Showing 981 to 990 of 1000'")).await;

    assert_eq!(
        tab.eval::<String>("window.marker").await,
        "kept",
        "the page was not loaded again"
    );
    assert_eq!(server.ajax().len(), 3, "one Ajax request for each click");
    browser.close().await;
}
