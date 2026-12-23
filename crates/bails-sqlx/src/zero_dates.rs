//! The zero dates of a row of MySQL and MariaDB (#1544).

use serde::{Deserialize, Serialize};
use sqlx::mysql::{MySql, MySqlRow};
use sqlx::{Decode, Row, ValueRef};

/// The columns of a row of MySQL or MariaDB that hold a zero date, as `0000-00-00`, which is read as none: a record
/// keeps them, so that an edit that gives no date leaves the zero one, with
/// [`Values::add_unless`](crate::records::Values::add_unless).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZeroDates(Vec<String>);

impl ZeroDates {
    /// Those of `columns`, each a `DATE`, a `DATETIME` or a `TIMESTAMP`, of a `row` that a prepared statement read.
    pub fn of(row: &MySqlRow, columns: &[&str]) -> sqlx::Result<Self> {
        let mut zero = Vec::new();
        for column in columns {
            let value = row.try_get_raw(*column)?;
            // The driver takes a zero date for a null, which alone has no bytes.
            if value.is_null() && <&[u8] as Decode<MySql>>::decode(value).is_ok() {
                zero.push((*column).to_owned());
            }
        }
        Ok(Self(zero))
    }

    /// Whether `column` held a zero date.
    pub fn contains(&self, column: &str) -> bool {
        self.0.iter().any(|zero| zero == column)
    }
}
