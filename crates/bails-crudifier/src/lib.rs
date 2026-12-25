//! Generates an admin application on Bails from a PostgreSQL, MySQL, MariaDB or SQLite database (#864): reads its schema
//! into a [`model::Database`], from which the generator writes a Cargo project the user then owns.

mod checks;
pub mod cli;
pub mod drift;
pub mod migrations;
pub mod model;
pub mod names;
pub mod plan;
pub mod reader;
pub mod types;
pub mod update;
pub mod writer;

pub use model::Database;
pub use plan::{Plan, plan};
pub use reader::{ReadOptions, read_schema};
pub use writer::{Project, Source, THEMES, WriteOptions, write};
