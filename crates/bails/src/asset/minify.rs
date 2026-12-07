//! The application's minifier (#323): what makes the minified forms of the assets that have none of their own.

use crate::BoxError;

/// What makes the minified form of an asset, as a JavaScript or CSS compressor: an application is given one with
/// [`AppBuilder::minifier`](crate::AppBuilder::minifier), and runs it once for each of its assets that has no
/// [minified form](super::Asset::minified) of its own, when it is built; its head items take what it made when it
/// [minifies](crate::AppBuilder::minifying). Bails brings none, and needs none: the application brings one, of a crate
/// of its choice, or the minified files. See [Minified](super#minified).
///
/// It is given the asset's name, its content type and its content, and gives the content minified, or `None` for an
/// asset it leaves as it is, as one of a content type it does not know. A function or a closure of the same arguments
/// and result is one.
///
/// ```
/// use bails::App;
///
/// /// Takes the blank lines out of the style sheets: a stand-in for a real minifier.
/// fn minify(_name: &str, content_type: &str, bytes: &[u8]) -> Result<Option<Vec<u8>>, bails::BoxError> {
///     if !content_type.starts_with("text/css") {
///         return Ok(None);
///     }
///     let text = std::str::from_utf8(bytes)?;
///     let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
///     Ok(Some(lines.join("\n").into_bytes()))
/// }
///
/// let app = App::builder().minifier(minify).build();
/// ```
pub trait Minifier: Send + Sync {
    /// The content `bytes` of the asset named `name`, of `content_type`, minified; `None` to leave it as it is.
    ///
    /// # Errors
    ///
    /// When it cannot minify it, as for a syntax error. The application is then not built: it panics, naming the asset
    /// and the error.
    fn minify(&self, name: &str, content_type: &str, bytes: &[u8]) -> Result<Option<Vec<u8>>, BoxError>;
}

impl<F> Minifier for F
where
    F: Fn(&str, &str, &[u8]) -> Result<Option<Vec<u8>>, BoxError> + Send + Sync,
{
    fn minify(&self, name: &str, content_type: &str, bytes: &[u8]) -> Result<Option<Vec<u8>>, BoxError> {
        self(name, content_type, bytes)
    }
}
