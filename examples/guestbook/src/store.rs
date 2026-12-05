//! Where the entries live: in memory, standing for a database.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

/// A message a visitor left.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The entry's id, given by the guestbook: each entry's is greater than those before it.
    pub id: u64,
    /// Who wrote it.
    pub name: String,
    /// What they wrote.
    pub message: String,
}

/// The guestbook's entries, kept in memory and shared by every request, as a database pool would be. Clones share
/// the entries.
#[derive(Clone, Debug, Default)]
pub struct Guestbook {
    book: Arc<Mutex<Book>>,
}

#[derive(Debug, Default)]
struct Book {
    /// The entries, oldest first.
    entries: Vec<Entry>,
    last_id: u64,
    /// How many entries it keeps at most, when it is bounded.
    limit: Option<usize>,
}

/// A page of the entries, newest first: what the guestbook's page loads for each request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    /// The entries of the page.
    pub entries: Vec<Entry>,
    /// How many entries the guestbook holds.
    pub total: usize,
    /// The page, from `0`, the newest; the last one when the page asked for is past it.
    pub page: usize,
    /// How many pages there are; at least one, empty when the guestbook is.
    pub pages: usize,
}

impl Guestbook {
    /// An empty guestbook.
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty guestbook that keeps at most `entries` entries, at least one: an entry added to a full one removes the
    /// oldest, so what visitors write cannot take the server's memory, as on the examples' site (#175).
    pub fn with_limit(entries: usize) -> Self {
        let guestbook = Self::new();
        guestbook.book().limit = Some(entries.max(1));
        guestbook
    }

    /// Adds an entry by `name`, saying `message`, and gives its id.
    pub fn add(&self, name: impl Into<String>, message: impl Into<String>) -> u64 {
        let mut book = self.book();
        book.last_id += 1;
        let id = book.last_id;
        book.entries.push(Entry {
            id,
            name: name.into(),
            message: message.into(),
        });
        if let Some(limit) = book.limit {
            let over = book.entries.len().saturating_sub(limit);
            book.entries.drain(..over);
        }
        id
    }

    /// Removes the entry `id`; whether it was there.
    pub fn remove(&self, id: u64) -> bool {
        let mut book = self.book();
        let before = book.entries.len();
        book.entries.retain(|entry| entry.id != id);
        book.entries.len() < before
    }

    /// Every entry, newest first.
    pub fn entries(&self) -> Vec<Entry> {
        self.book().entries.iter().rev().cloned().collect()
    }

    /// The page `page` of the entries, newest first, `size` to a page.
    ///
    /// # Panics
    ///
    /// When `size` is `0`.
    pub fn page(&self, page: usize, size: usize) -> Listing {
        assert!(size > 0, "a page holds at least one entry");
        let book = self.book();
        let total = book.entries.len();
        let pages = total.div_ceil(size).max(1);
        let page = page.min(pages - 1);
        let entries = book
            .entries
            .iter()
            .rev()
            .skip(page * size)
            .take(size)
            .cloned()
            .collect();
        Listing {
            entries,
            total,
            page,
            pages,
        }
    }

    fn book(&self) -> MutexGuard<'_, Book> {
        // A request that panicked while it held the lock left the entries whole: each change is one step.
        self.book.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(listing: &Listing) -> Vec<&str> {
        listing.entries.iter().map(|entry| entry.name.as_str()).collect()
    }

    #[test]
    fn a_bounded_guestbook_drops_its_oldest_entries() {
        let guestbook = Guestbook::with_limit(2);
        guestbook.add("Ana", "one");
        guestbook.add("Bruno", "two");
        let third = guestbook.add("Chen", "three");
        assert_eq!(third, 3, "the ids go on");
        let listing = guestbook.page(0, 10);
        assert_eq!(names(&listing), ["Chen", "Bruno"]);
        assert_eq!(listing.total, 2);
    }

    #[test]
    fn pages_hold_the_newest_entries_first() {
        let guestbook = Guestbook::new();
        for name in ["a", "b", "c", "d", "e"] {
            guestbook.add(name, "hi");
        }

        let first = guestbook.page(0, 2);
        let last = guestbook.page(2, 2);

        assert_eq!(names(&first), ["e", "d"]);
        assert_eq!((first.total, first.page, first.pages), (5, 0, 3));
        assert_eq!(names(&last), ["a"]);
    }

    #[test]
    fn a_page_past_the_last_is_the_last() {
        let guestbook = Guestbook::new();
        for name in ["a", "b", "c"] {
            guestbook.add(name, "hi");
        }

        let listing = guestbook.page(7, 2);

        assert_eq!(listing.page, 1);
        assert_eq!(names(&listing), ["a"]);
    }

    #[test]
    fn an_empty_guestbook_has_one_empty_page() {
        let listing = Guestbook::new().page(3, 5);

        assert_eq!((listing.total, listing.page, listing.pages), (0, 0, 1));
        assert!(listing.entries.is_empty());
    }

    #[test]
    fn removing_an_entry_keeps_the_others_and_their_ids() {
        let guestbook = Guestbook::new();
        let ana = guestbook.add("Ana", "Hola");
        let bruno = guestbook.add("Bruno", "Hi");

        assert!(guestbook.remove(ana));
        assert!(!guestbook.remove(ana));
        let carla = guestbook.add("Carla", "Salut");

        let ids: Vec<u64> = guestbook.entries().iter().map(|entry| entry.id).collect();
        assert_eq!(ids, [carla, bruno]);
        assert!(carla > bruno);
    }
}
