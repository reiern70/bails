//! Converts the HTML templates of a Wicket application to templates of Bails (#35): the command
//! `cargo bails-convert templates`. What it cannot convert it leaves as it was, and says so in a [`Note`] with the
//! file, the line and the column; what it wrote is read again by the reader `#[template]` uses.

pub mod cli;
pub mod java;
pub mod markup;
pub mod names;
pub mod templates;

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
