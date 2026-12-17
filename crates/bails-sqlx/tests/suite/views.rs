//! What every database's [`SqlViewStore`] does (#903): it keeps, finds, lists, replaces and deletes the saved views of
//! panels, each user's and the shared ones.

use antilia_widgets::crud::{MOST_LISTED, SavedView, ViewStore};
use bails::data::{Filters, Sort};
use bails_sqlx::views::{MOST_KEY, MOST_VIEW_BYTES};

/// A view of `panel` as it would be saved: `id` is its number in 32 hexadecimal digits.
pub fn view(panel: &str, id: u32, owner: &str, name: &str, shared: bool) -> SavedView {
    view_searching(panel, id, owner, name, shared, "")
}

fn view_searching(panel: &str, id: u32, owner: &str, name: &str, shared: bool, search: &str) -> SavedView {
    serde_json::from_value(serde_json::json!({
        "id": format!("{id:032x}"),
        "panel": panel,
        "owner": owner,
        "name": name,
        "shared": shared,
        "search": search,
        "filters": Filters::new().with_text(search),
        "sort": Sort::ascending("name"),
        "columns": null,
    }))
    .expect("a saved view")
}

fn names(views: &[SavedView]) -> Vec<&str> {
    views.iter().map(SavedView::name).collect()
}

/// Checks `store`, on an empty table.
pub async fn check(store: &dyn ViewStore) {
    assert!(store.list("people", Some("ada")).await.unwrap().is_empty());
    assert_eq!(store.find("people", &format!("{:032x}", 1)).await.unwrap(), None);

    let ada = view("people", 1, "ada", "Mine", false);
    store.put(ada.clone()).await.unwrap();
    store.put(view("people", 2, "bob", "Bob's", true)).await.unwrap();
    store.put(view("people", 3, "bob", "Bob's own", false)).await.unwrap();
    store.put(view("places", 4, "ada", "Elsewhere", true)).await.unwrap();

    assert_eq!(store.find("people", ada.id()).await.unwrap(), Some(ada.clone()));
    assert_eq!(store.find("places", ada.id()).await.unwrap(), None);
    assert_eq!(
        names(&store.list("people", Some("ada")).await.unwrap()),
        ["Mine", "Bob's"]
    );
    assert_eq!(
        names(&store.list("people", Some("bob")).await.unwrap()),
        ["Bob's", "Bob's own"]
    );
    assert_eq!(names(&store.list("people", None).await.unwrap()), ["Bob's"]);

    let renamed = view_searching("people", 1, "ada", "Mine, shared", true, "Lovelace");
    store.put(renamed.clone()).await.unwrap();
    assert_eq!(store.find("people", ada.id()).await.unwrap(), Some(renamed));
    assert_eq!(
        names(&store.list("people", None).await.unwrap()),
        ["Bob's", "Mine, shared"]
    );

    store.remove("people", ada.id()).await.unwrap();
    store.remove("people", ada.id()).await.unwrap();
    assert_eq!(store.find("people", ada.id()).await.unwrap(), None);
    assert_eq!(names(&store.list("people", Some("ada")).await.unwrap()), ["Bob's"]);
    assert_eq!(names(&store.list("places", Some("bob")).await.unwrap()), ["Elsewhere"]);

    let long = "x".repeat(MOST_KEY + 1);
    assert!(store.put(view("people", 5, &long, "Too long", false)).await.is_err());
    assert!(store.put(view(&long, 5, "ada", "Too long", false)).await.is_err());
    let large = view_searching("people", 5, "ada", "Large", false, &"x".repeat(MOST_VIEW_BYTES));
    assert!(store.put(large).await.is_err());
    assert_eq!(store.find("people", &format!("{:032x}", 5)).await.unwrap(), None);

    for n in 0..MOST_LISTED as u32 {
        store
            .put(view("crowd", 100 + n, "bob", &format!("Shared {n:03}"), true))
            .await
            .unwrap();
    }
    store.put(view("crowd", 99, "ada", "Zed, mine", false)).await.unwrap();
    let listed = store.list("crowd", Some("ada")).await.unwrap();
    assert_eq!(listed.len(), MOST_LISTED);
    assert_eq!(listed[0].name(), "Zed, mine", "the user's views come first");
}
