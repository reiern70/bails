//! The books, and how many readers recommend each: `Books` and `BookProvider` in Wicket.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bails::data::{DataProvider, Query, SortOrder};
use bails::{Keyed, PageContext, Result};

/// A book the library lends.
#[derive(Clone)]
pub struct Book {
    pub id: i64,
    pub title: &'static str,
    pub author: &'static str,
    pub year: i32,
}

impl Keyed for Book {
    type Key = i64;

    fn key(&self) -> i64 {
        self.id
    }
}

const BOOKS: &[(&str, &str, i32)] = &[
    ("Don Quixote", "Miguel de Cervantes", 1605),
    ("Robinson Crusoe", "Daniel Defoe", 1719),
    ("Gulliver's Travels", "Jonathan Swift", 1726),
    ("Pride and Prejudice", "Jane Austen", 1813),
    ("Frankenstein", "Mary Shelley", 1818),
    ("The Three Musketeers", "Alexandre Dumas", 1844),
    ("Jane Eyre", "Charlotte Brontë", 1847),
    ("Moby-Dick", "Herman Melville", 1851),
    ("Madame Bovary", "Gustave Flaubert", 1856),
    ("Les Misérables", "Victor Hugo", 1862),
    ("War and Peace", "Leo Tolstoy", 1869),
    ("Middlemarch", "George Eliot", 1871),
    ("La Regenta", "Leopoldo Alas", 1884),
    ("Dracula", "Bram Stoker", 1897),
];

/// The books of the library, with how many readers recommend each.
#[derive(Clone, Default)]
pub struct Books {
    recommended: Arc<Mutex<HashMap<i64, u32>>>,
}

impl Books {
    pub(crate) fn all(&self) -> Vec<Book> {
        let numbered = (1..).zip(BOOKS);
        numbered
            .map(|(id, &(title, author, year))| Book {
                id,
                title,
                author,
                year,
            })
            .collect()
    }

    pub(crate) fn find(&self, id: i64) -> Option<Book> {
        self.all().into_iter().find(|book| book.id == id)
    }

    pub(crate) fn recommendations(&self, id: i64) -> u32 {
        self.recommended.lock().unwrap().get(&id).copied().unwrap_or(0)
    }

    pub(crate) fn recommend(&self, id: i64) {
        *self.recommended.lock().unwrap().entry(id).or_default() += 1;
    }
}

/// The rows of the table: a page of the books, sorted by the title, the author or the year.
impl DataProvider for Books {
    type Row = Book;
    type Filter = ();

    async fn count(&self, _filter: &(), _cx: &PageContext<'_>) -> Result<u64> {
        Ok(BOOKS.len() as u64)
    }

    async fn rows(&self, query: &Query<'_, ()>, _cx: &PageContext<'_>) -> Result<Vec<Book>> {
        let mut books = self.all();
        if let Some(sort) = query.sort {
            match sort.key.as_str() {
                "author" => books.sort_by_key(|book| book.author),
                "year" => books.sort_by_key(|book| book.year),
                _ => books.sort_by_key(|book| book.title),
            }
            if sort.order == SortOrder::Descending {
                books.reverse();
            }
        }
        Ok(query.slice(&books).to_vec())
    }

    async fn row(&self, id: &i64, _cx: &PageContext<'_>) -> Result<Option<Book>> {
        Ok(self.find(*id))
    }
}
