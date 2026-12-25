//! What the visitors wrote: `Guestbook` and `Entry` in Wicket.

use std::sync::{Arc, Mutex};

use chrono::NaiveDate;

/// What a visitor wrote.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Who wrote it.
    pub name: String,
    /// What they wrote.
    pub message: String,
    /// When.
    pub day: NaiveDate,
}

/// The entries. An entry's key is its place, counting from the first one written.
#[derive(Clone, Default)]
pub struct Guestbook(Arc<Mutex<Vec<Entry>>>);

impl Guestbook {
    /// The entries, each with its key, the newest first.
    pub fn entries(&self) -> Vec<(u64, Entry)> {
        let mut entries: Vec<_> = (0..).zip(self.0.lock().unwrap().clone()).collect();
        entries.reverse();
        entries
    }

    /// Adds an entry.
    pub fn add(&self, entry: Entry) {
        self.0.lock().unwrap().push(entry);
    }
}
