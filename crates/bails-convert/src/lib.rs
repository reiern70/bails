//! Converts the HTML templates of a Wicket application to templates of Bails, and its `.properties` files to Fluent's
//! (#35): the commands `cargo bails-convert templates` and `cargo bails-convert texts`. What it cannot convert it leaves
//! as it was, and says so in a [`Note`] with the file, the line and the column; what it wrote is read again by the
//! reader `#[template]` uses, and by the parser of Bails' texts.

pub mod cli;
mod files;
pub mod fluent;
pub mod java;
pub mod markup;
pub mod names;
pub mod properties;
pub mod templates;
pub mod texts;

/// Something a person has to look at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The line, from 1.
    pub line: usize,
    /// The column, from 1.
    pub column: usize,
    /// What it is.
    pub message: String,
}
