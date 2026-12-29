//! The errors of the application's own statements as Bails' own (#1831).

use bails::Error;

/// Gives a page the error of a statement it runs with `sqlx` itself as Bails' own, an
/// [`Internal`](bails::ErrorKind::Internal) one caused by it, which is answered with an error page and logged:
///
/// ```
/// # #[cfg(feature = "sqlite")]
/// # async fn example(pool: sqlx::SqlitePool) -> bails::Result<i64> {
/// use bails_sqlx::{SqlResultExt, sqlx};
///
/// let notes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM note")
///     .fetch_one(&pool)
///     .await
///     .or_failed()?;
/// # Ok(notes)
/// # }
/// ```
pub trait SqlResultExt<T> {
    /// The value, or the database's error as Bails' own.
    ///
    /// # Errors
    ///
    /// When the statement failed.
    fn or_failed(self) -> bails::Result<T>;
}

impl<T> SqlResultExt<T> for sqlx::Result<T> {
    fn or_failed(self) -> bails::Result<T> {
        self.map_err(|error| Error::internal("the database failed", error))
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;

    use bails::ErrorKind;

    use super::*;

    #[test]
    fn a_failure_of_the_database_is_an_internal_error_caused_by_it() {
        assert_eq!(Ok::<_, sqlx::Error>(1).or_failed().ok(), Some(1));
        let error = Err::<(), _>(sqlx::Error::PoolTimedOut).or_failed().unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Internal);
        let cause = error.source().and_then(|cause| cause.downcast_ref::<sqlx::Error>());
        assert!(matches!(cause, Some(sqlx::Error::PoolTimedOut)));
    }
}
