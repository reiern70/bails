//! The files of a form (#66): what the application does with the files a submit brings, part by part of its
//! `multipart/form-data` body, as their bytes come.

use std::fmt;
use std::io;

use http::Extensions;

use super::ValidationError;
use crate::SessionKey;

/// Takes the files of the forms' submits (#66), one application's:
/// [`AppBuilder::file_parts`](crate::AppBuilder::file_parts).
///
/// A form whose file input holds a file is sent as `multipart/form-data` (`docs/ajax-protocol.md`). Bails reads the
/// body as it comes: its text parts are the form's fields, as those of any other submit, and each file part goes to
/// the application's `FileParts`, which says where its bytes go ([`FileSink`]) and gives the text the field gets in
/// place of the file, such as the id it keeps the file under. The field reads it as it reads any input
/// ([`Field::update`](super::Field::update)). No file reaches the application before the request proved it comes from
/// one of its pages, with the session's request token. That says who sent it, not that they may: the page's access and
/// the application's rule are asked once the body came, and only then is a file kept ([`FileSink::finish`]).
///
/// A file the application refuses, as too large or of a type the field does not take, gives the field an error
/// ([`ValidationError`]), which the form shows as it shows any refused input; the rest of its bytes are dropped.
///
/// The files of Bails' own file fields ([`FileField`](super::FileField), #177) never come here: Bails keeps them
/// itself. Without `FileParts`, a submit that brings another file is a bad request.
pub trait FileParts: Send + Sync + 'static {
    /// A file part begins: where its bytes go, or why the file is refused at once.
    fn start(&self, part: &FilePart<'_>) -> Result<Box<dyn FileSink>, ValidationError>;
}

/// Where the bytes of a file part go, as they come: a file the [`FileParts`] opened.
///
/// Its bytes come to [`write`](Self::write), then [`end`](Self::end) hears they ended, and once the whole body came and
/// the event may reach its component [`finish`](Self::finish) keeps the file. A sink dropped without `finish`, as when
/// the request broke off, the page's access refused it, or a refusal of its own stopped it, deletes what it kept: a file
/// is kept only when the whole body came, for an event that runs.
pub trait FileSink: Send {
    /// Takes the next bytes of the file; why it is refused, as when they make it too large or show a type its field
    /// does not take. A refusal drops the sink and the rest of the file's bytes.
    fn write(&mut self, bytes: &[u8]) -> Result<(), ValidationError>;

    /// The file's bytes ended, before the rest of the body comes: why it is refused after all, as when its last bytes
    /// cut a character of a text, or it is too short to tell its type. Nothing by default. A refusal drops the sink.
    fn end(&mut self) -> Result<(), ValidationError> {
        Ok(())
    }

    /// The whole body came, and the page, its access and the event's component were asked: keeps the file, and gives the
    /// text its field gets in place of it, as the id it is kept under. Until then the field's text is empty. An error
    /// fails the request.
    fn finish(self: Box<Self>) -> io::Result<String>;
}

/// A file part of a submit, as it begins: what the browser says of it, the fields that came before it, and the
/// request's session.
pub struct FilePart<'a> {
    pub(crate) name: &'a str,
    pub(crate) file_name: &'a str,
    pub(crate) content_type: Option<&'a str>,
    pub(crate) fields: &'a [(String, String)],
    pub(crate) session: Option<&'a SessionKey>,
    pub(crate) extensions: &'a Extensions,
}

impl<'a> FilePart<'a> {
    /// The name of the form control it comes from: the field's.
    pub fn name(&self) -> &'a str {
        self.name
    }

    /// The file's name, as the browser told it: data the user chose, never a path to write to; it may hold folders,
    /// `..`, or nothing.
    pub fn file_name(&self) -> &'a str {
        self.file_name
    }

    /// The file's content type, as the browser told it; nothing its content proves.
    pub fn content_type(&self) -> Option<&'a str> {
        self.content_type
    }

    /// The fields of the body that came before the part, in their order: the form's controls before the file input,
    /// the hidden ones too.
    pub fn fields(&self) -> &'a [(String, String)] {
        self.fields
    }

    /// The value of the last field named `name` that came before the part.
    pub fn field(&self, name: &str) -> Option<&'a str> {
        self.fields
            .iter()
            .rev()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value.as_str())
    }

    /// The key of the request's session ([`SessionKey`]), which the request token proved: always there for a form's
    /// submit, and for a resource the application's pages call; `None` for one that takes requests from
    /// [anyone](crate::Callers::Anyone) when the request brought no session (#178).
    pub fn session_key(&self) -> Option<&'a SessionKey> {
        self.session
    }

    /// A value the application put into the request's extensions.
    pub fn extension<T: Send + Sync + 'static>(&self) -> Option<&'a T> {
        self.extensions.get::<T>()
    }
}

impl fmt::Debug for FilePart<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FilePart")
            .field("name", &self.name)
            .field("file_name", &self.file_name)
            .field("content_type", &self.content_type)
            .finish_non_exhaustive()
    }
}
