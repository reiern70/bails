//! Where texts come from while the application runs, besides its files (#246, #1870): a source read at once, one that
//! waits, as for a database's query, and what a change of a text goes over.

use std::sync::Arc;

use fluent_bundle::FluentResource;
use fluent_syntax::{ast, serializer};

use super::{Texts, is_key};
use crate::{BoxFuture, Error, ErrorKind, Result};

/// Where texts come from besides files and the sources added (#246): texts per tenant, or those a page of the
/// application changes. Read when the texts are built, and each time they are read again
/// ([`App::reload_texts`](crate::App::reload_texts)). One that waits, as for a query, is an [`AsyncTextSource`].
pub trait TextSource: Send + Sync + 'static {
    /// The name its problems are reported under, as a file's path: `<name>/<language>.ftl, line 3, column 5`.
    fn name(&self) -> String;

    /// The languages it has texts in, such as `es` or `pt-BR`.
    fn languages(&self) -> Result<Vec<String>>;

    /// The Fluent source of the application's bundle in `language`; `None` when it has none.
    fn application(&self, language: &str) -> Result<Option<String>>;

    /// The Fluent sources of the templates' bundles in `language`, each after its template's name: `address` for
    /// `address.html`.
    fn templates(&self, language: &str) -> Result<Vec<(String, String)>>;

    /// Whether its texts go over those of every other source with the same keys (#1870), as the changes an
    /// administrator makes; by default a text defined twice is a problem. The value of a message it gives, and each of
    /// its attributes, replaces that one alone.
    fn overrides(&self) -> bool {
        false
    }
}

/// Texts that are read by waiting for them (#1870), as those of a database that translators edit, given to
/// [`TextsBuilder::async_source`](crate::TextsBuilder::async_source).
///
/// ```
/// use bails::{AsyncTextSource, BoxFuture, Result, SourceText};
///
/// /// The texts an administrator changed, one row each.
/// struct Changes(/* PgPool */);
///
/// impl Changes {
///     async fn rows(&self) -> Result<Vec<(Option<String>, String, String, String)>> {
///         // SELECT template, language, key, pattern FROM changed_texts
/// #       Ok(vec![(Some("rooms".into()), "en".into(), "title".into(), "Halls".into())])
///     }
/// }
///
/// impl AsyncTextSource for Changes {
///     fn name(&self) -> String {
///         "changed_texts".to_owned()
///     }
///
///     fn read(&self) -> BoxFuture<'_, Result<Vec<SourceText>>> {
///         Box::pin(async {
///             let rows = self.rows().await?.into_iter();
///             rows.map(|(template, language, key, pattern)| {
///                 SourceText::text(template.as_deref(), &language, &key, &pattern)
///             })
///             .collect()
///         })
///     }
///
///     fn overrides(&self) -> bool {
///         true
///     }
/// }
///
/// # let run = async {
/// let texts = bails::Texts::builder()
///     .add_template("rooms", "en", "title = Rooms")
///     .async_source(Changes())
///     .build_async()
///     .await?;
/// assert_eq!(texts.entries().next().unwrap().pattern(), "Halls");
/// # Ok::<(), bails::Error>(())
/// # };
/// # let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
/// # assert!(matches!(std::pin::pin!(run).poll(&mut cx), std::task::Poll::Ready(Ok(()))));
/// ```
pub trait AsyncTextSource: Send + Sync + 'static {
    /// The name its problems are reported under, as [`TextSource::name`].
    fn name(&self) -> String;

    /// Its texts as they are now.
    fn read(&self) -> BoxFuture<'_, Result<Vec<SourceText>>>;

    /// Whether its texts go over those of every other source with the same keys, as [`TextSource::overrides`].
    fn overrides(&self) -> bool {
        false
    }
}

/// Fluent texts in one language, of the application or of a template, which an [`AsyncTextSource`] gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceText {
    pub(super) template: Option<String>,
    pub(super) language: String,
    pub(super) ftl: String,
}

impl SourceText {
    /// The Fluent source `ftl` of the application's texts in `language`, or of the template `template`'s: `address` for
    /// `address.html`.
    pub fn new(template: Option<&str>, language: &str, ftl: impl Into<String>) -> Self {
        Self {
            template: template.map(str::to_owned),
            language: language.to_owned(),
            ftl: ftl.into(),
        }
    }

    /// The one text `key`, a message's, `title`, or one of its attributes', `email.placeholder`, whose pattern is
    /// `pattern`, as [`TextEntry::pattern`](crate::TextEntry::pattern) gives it and somebody changes it. Whatever is in
    /// the pattern, it defines no other message.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when `key` is not a key. A pattern that is not one, as an
    /// empty one, is a problem of the texts when they are read.
    pub fn text(template: Option<&str>, language: &str, key: &str, pattern: &str) -> Result<Self> {
        if !is_key(key) {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("`{}` is not the key of a text", key.escape_debug()),
            ));
        }
        let (mut ftl, indent) = match key.split_once('.') {
            Some((id, attribute)) => (format!("{id} =\n    .{attribute} ="), "        "),
            None => (format!("{key} ="), "    "),
        };
        // A line that is indented goes on with the message: none starts another.
        for (at, line) in pattern.lines().enumerate() {
            ftl.push_str(if at == 0 { " " } else { "\n" });
            ftl.push_str(if at == 0 { "" } else { indent });
            ftl.push_str(line);
        }
        Ok(Self::new(template, language, ftl))
    }

    /// Its Fluent source.
    pub fn ftl(&self) -> &str {
        &self.ftl
    }
}

/// `change`, a source over those of `under`, with what it leaves out of the messages it changes, their value or some of
/// their attributes, taken from them.
pub(super) fn over<'r>(
    change: Arc<FluentResource>,
    under: impl DoubleEndedIterator<Item = &'r Arc<FluentResource>> + Clone,
) -> Arc<FluentResource> {
    let mut completed = false;
    let mut body = Vec::new();
    for entry in change.entries() {
        let mut entry = entry.clone();
        if let ast::Entry::Message(message) = &mut entry
            && let Some(before) = under
                .clone()
                .rev()
                .find_map(|resource| message_of(resource, message.id.name))
        {
            if message.value.is_none() && before.value.is_some() {
                message.value.clone_from(&before.value);
                completed = true;
            }
            for attribute in &before.attributes {
                if message.attributes.iter().all(|own| own.id != attribute.id) {
                    message.attributes.push(attribute.clone());
                    completed = true;
                }
            }
        }
        body.push(entry);
    }
    if !completed {
        return change;
    }
    match FluentResource::try_new(serializer::serialize(&ast::Resource { body })) {
        Ok(resource) => Arc::new(resource),
        // What Fluent writes of what it read reads back.
        Err(_) => change,
    }
}

/// The last message `id` of `resource`.
fn message_of<'r>(resource: &'r FluentResource, id: &str) -> Option<&'r ast::Message<&'r str>> {
    let messages = resource.entries().filter_map(|entry| match entry {
        ast::Entry::Message(message) if message.id.name == id => Some(message),
        _ => None,
    });
    messages.last()
}

/// The application's texts from a request's code (#1870), which its extensions hold: a handler that saved a change of
/// them has them read again.
///
/// ```
/// use bails::{EventContext, Result, SharedTexts};
///
/// async fn saved(cx: &mut EventContext<'_>) -> Result<()> {
///     // What was changed is in the database by now.
///     let texts = cx.extension::<SharedTexts>().cloned();
///     match texts {
///         Some(texts) => texts.reload().await,
///         None => Ok(()),
///     }
/// }
/// ```
///
/// [`App::shared_texts`](crate::App::shared_texts) gives it to a task, or to what listens to what other servers of the
/// application changed: each reads its own texts again.
#[derive(Clone)]
pub struct SharedTexts(pub(crate) Arc<super::Shelf>);

impl SharedTexts {
    /// The application's texts as they are now. A request answers with those it started with, to its end:
    /// [`EventContext::texts`](crate::EventContext::texts).
    pub fn current(&self) -> Arc<Texts> {
        self.0.texts()
    }

    /// Reads the texts again from all their sources, waiting for the [`AsyncTextSource`]s. The requests that start after
    /// answer with the new ones; this one, to its end, with those it started with.
    ///
    /// An error, and the texts stay as they were, in the cases of [`App::reload_texts`](crate::App::reload_texts), as
    /// when a source cannot be read. Of several calls at once, the last to start is the one whose texts stay.
    pub async fn reload(&self) -> Result<()> {
        self.0.reload_async().await
    }
}

impl std::fmt::Debug for SharedTexts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("SharedTexts").field(&self.current()).finish()
    }
}
