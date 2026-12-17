//! What every database's [`ViewTable`] does (#903): it keeps, finds, lists, replaces and deletes the saved views of
//! lists, each user's and the shared ones.

use bails_sqlx::Dialect;
use bails_sqlx::views::{MOST_KEY, MOST_SAVED_BYTES, SavedRow, ViewTable};

const MOST: usize = 100;

/// A view of `panel` whose text is its name.
fn row(panel: &str, id: &str, owner: &str, name: &str, shared: bool) -> SavedRow {
    SavedRow {
        panel: panel.to_owned(),
        id: id.to_owned(),
        owner: owner.to_owned(),
        name: name.to_owned(),
        shared,
        saved: name.to_owned(),
    }
}

/// Checks `views`, on an empty table.
pub async fn check<D: Dialect>(views: &ViewTable<D>) {
    assert!(views.list("people", Some("ada"), MOST).await.unwrap().is_empty());
    assert_eq!(views.find("people", "1").await.unwrap(), None);

    views.put(row("people", "1", "ada", "Mine", false)).await.unwrap();
    views.put(row("people", "2", "bob", "Bob's", true)).await.unwrap();
    views.put(row("people", "3", "bob", "Bob's own", false)).await.unwrap();
    views.put(row("places", "1", "ada", "Elsewhere", true)).await.unwrap();

    assert_eq!(views.find("people", "1").await.unwrap().as_deref(), Some("Mine"));
    assert_eq!(views.find("places", "1").await.unwrap().as_deref(), Some("Elsewhere"));
    assert_eq!(
        views.list("people", Some("ada"), MOST).await.unwrap(),
        ["Mine", "Bob's"]
    );
    assert_eq!(
        views.list("people", Some("bob"), MOST).await.unwrap(),
        ["Bob's", "Bob's own"]
    );
    assert_eq!(views.list("people", None, MOST).await.unwrap(), ["Bob's"]);

    let mut renamed = row("people", "1", "ada", "Mine, shared", true);
    renamed.saved = "Lovelace".to_owned();
    views.put(renamed).await.unwrap();
    assert_eq!(views.find("people", "1").await.unwrap().as_deref(), Some("Lovelace"));
    assert_eq!(views.list("people", None, MOST).await.unwrap(), ["Bob's", "Lovelace"]);

    views.remove("people", "1").await.unwrap();
    views.remove("people", "1").await.unwrap();
    assert_eq!(views.find("people", "1").await.unwrap(), None);
    assert_eq!(views.list("people", Some("ada"), MOST).await.unwrap(), ["Bob's"]);
    assert_eq!(views.list("places", Some("bob"), MOST).await.unwrap(), ["Elsewhere"]);

    let long = "x".repeat(MOST_KEY + 1);
    assert!(views.put(row("people", "5", &long, "Too long", false)).await.is_err());
    assert!(views.put(row(&long, "5", "ada", "Too long", false)).await.is_err());
    assert!(views.put(row("people", "5", "ada", &long, false)).await.is_err());
    let mut large = row("people", "5", "ada", "Large", false);
    large.saved = "x".repeat(MOST_SAVED_BYTES + 1);
    assert!(views.put(large).await.is_err());
    assert_eq!(views.find("people", "5").await.unwrap(), None);

    for n in 0..MOST {
        let name = format!("Shared {n:03}");
        views.put(row("crowd", &name, "bob", &name, true)).await.unwrap();
    }
    views
        .put(row("crowd", "mine", "ada", "Zed, mine", false))
        .await
        .unwrap();
    let listed = views.list("crowd", Some("ada"), MOST).await.unwrap();
    assert_eq!(listed.len(), MOST);
    assert_eq!(listed[0], "Zed, mine", "the user's views come first");
    assert_eq!(listed[1], "Shared 000");
    assert_eq!(
        views.list("crowd", None, 3).await.unwrap(),
        ["Shared 000", "Shared 001", "Shared 002"]
    );
}
