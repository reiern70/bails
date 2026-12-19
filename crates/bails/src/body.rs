//! The body of the application's responses.

use std::convert::Infallible;
use std::error::Error as StdError;
use std::fmt;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::PathBuf;
use std::pin::Pin;
use std::task::{Context, Poll};

use bytes::{Bytes, BytesMut};
use futures_util::Stream;
use http_body::{Frame, SizeHint};
use http_body_util::Full;

/// The body of a response: the whole page, Ajax answer or resource, in memory, or the stream of the pushes a page gets
/// (#13).
#[derive(Default)]
pub struct Body(Kind);

#[derive(Default)]
enum Kind {
    #[default]
    Empty,
    Full(Full<Bytes>),
    /// A body that comes as it is written, such as the server-sent events of a page's pushes (#13).
    Stream(Pin<Box<dyn http_body::Body<Data = Bytes, Error = Infallible> + Send>>),
}

impl Body {
    /// An empty body.
    pub fn empty() -> Self {
        Self::default()
    }

    /// A body that comes as `body` gives it, such as the server-sent events of a page's pushes (#13).
    pub(crate) fn stream(body: impl http_body::Body<Data = Bytes, Error = Infallible> + Send + 'static) -> Self {
        Self(Kind::Stream(Box::pin(body)))
    }
}

/// The most a file's body reads at a time (#470).
const FILE_CHUNK: usize = 64 * 1024;

/// The stream of an answer's body that its resource gives (#470): the error of one of its parts ends it.
pub(crate) type AnswerStream = Pin<Box<dyn Stream<Item = Result<Bytes, Box<dyn StdError + Send + Sync>>> + Send>>;

/// The body of a file on disk, read in parts as the browser takes them (#470), and deleted once dropped, sent or not,
/// when it is a temporary one.
pub(crate) struct FileBody {
    file: Option<File>,
    path: PathBuf,
    left: u64,
    temporary: bool,
}

impl FileBody {
    /// The body of the open `file` at `path`, of `length` bytes; deleted once dropped when `temporary`.
    pub(crate) fn new(file: File, path: PathBuf, length: u64, temporary: bool) -> Self {
        Self {
            file: Some(file),
            path,
            left: length,
            temporary,
        }
    }

    /// The bytes of `range` alone, which lies inside the file's length (#1123).
    pub(crate) fn part(mut self, range: Range<u64>) -> io::Result<Self> {
        if let Some(file) = &mut self.file {
            file.seek(SeekFrom::Start(range.start))?;
        }
        self.left = range.end - range.start;
        Ok(self)
    }
}

impl http_body::Body for FileBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        let this = self.get_mut();
        let Some(file) = &mut this.file else {
            return Poll::Ready(None);
        };
        let wanted = usize::try_from(this.left).unwrap_or(usize::MAX).min(FILE_CHUNK);
        let mut chunk = BytesMut::zeroed(wanted);
        let read = if wanted == 0 { Ok(0) } else { file.read(&mut chunk) };
        match read {
            Ok(read) if read > 0 => {
                chunk.truncate(read);
                this.left -= read as u64;
                Poll::Ready(Some(Ok(Frame::data(chunk.freeze()))))
            }
            done => {
                if let Err(error) = done {
                    tracing::error!(
                        "cannot read the file `{}` an answer sends: {error}",
                        this.path.display()
                    );
                }
                this.file = None;
                Poll::Ready(None)
            }
        }
    }

    fn is_end_stream(&self) -> bool {
        self.file.is_none() || self.left == 0
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.left)
    }
}

impl Drop for FileBody {
    fn drop(&mut self) {
        self.file = None;
        if self.temporary
            && let Err(error) = std::fs::remove_file(&self.path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(
                "cannot delete the temporary file `{}` an answer sent: {error}",
                self.path.display()
            );
        }
    }
}

/// The body of an [`AnswerStream`] (#470): the error of one of its parts is logged, and ends it.
pub(crate) struct StreamBody(Option<AnswerStream>);

impl StreamBody {
    pub(crate) fn new(stream: AnswerStream) -> Self {
        Self(Some(stream))
    }
}

impl http_body::Body for StreamBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        let this = self.get_mut();
        let Some(stream) = &mut this.0 else {
            return Poll::Ready(None);
        };
        match stream.as_mut().poll_next(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Some(Ok(bytes))) => Poll::Ready(Some(Ok(Frame::data(bytes)))),
            Poll::Ready(Some(Err(error))) => {
                tracing::error!("the stream of an answer's body failed: {error}");
                this.0 = None;
                Poll::Ready(None)
            }
            Poll::Ready(None) => {
                this.0 = None;
                Poll::Ready(None)
            }
        }
    }

    fn is_end_stream(&self) -> bool {
        self.0.is_none()
    }
}

impl fmt::Debug for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Kind::Empty => f.write_str("Body::Empty"),
            Kind::Full(full) => f.debug_tuple("Body::Full").field(full).finish(),
            Kind::Stream(_) => f.write_str("Body::Stream"),
        }
    }
}

impl From<Bytes> for Body {
    fn from(bytes: Bytes) -> Self {
        Self(Kind::Full(Full::new(bytes)))
    }
}

impl From<String> for Body {
    fn from(text: String) -> Self {
        Bytes::from(text).into()
    }
}

impl From<&'static str> for Body {
    fn from(text: &'static str) -> Self {
        Bytes::from_static(text.as_bytes()).into()
    }
}

impl From<Vec<u8>> for Body {
    fn from(bytes: Vec<u8>) -> Self {
        Bytes::from(bytes).into()
    }
}

impl http_body::Body for Body {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        match &mut self.get_mut().0 {
            Kind::Empty => Poll::Ready(None),
            Kind::Full(full) => Pin::new(full).poll_frame(cx),
            Kind::Stream(stream) => stream.as_mut().poll_frame(cx),
        }
    }

    fn is_end_stream(&self) -> bool {
        match &self.0 {
            Kind::Empty => true,
            Kind::Full(full) => full.is_end_stream(),
            Kind::Stream(stream) => stream.is_end_stream(),
        }
    }

    fn size_hint(&self) -> SizeHint {
        match &self.0 {
            Kind::Empty => SizeHint::with_exact(0),
            Kind::Full(full) => full.size_hint(),
            Kind::Stream(stream) => stream.size_hint(),
        }
    }
}

#[cfg(test)]
mod tests {
    use http_body::Body as _;
    use http_body_util::BodyExt;

    use super::*;

    #[tokio::test]
    async fn a_body_gives_back_what_it_was_made_of() {
        let body = Body::from("<p>Hello</p>");
        assert_eq!(body.size_hint().exact(), Some(12));

        let bytes = body.collect().await.unwrap().to_bytes();
        assert_eq!(bytes, "<p>Hello</p>");
    }

    #[test]
    fn an_empty_body_has_ended() {
        assert!(Body::empty().is_end_stream());
        assert_eq!(Body::empty().size_hint().exact(), Some(0));
        assert!(!Body::from(String::from("x")).is_end_stream());
    }

    #[tokio::test]
    async fn a_streamed_body_comes_as_it_is_written() {
        let body = Body::stream(Body::from("data: 1\n\n"));
        assert!(!body.is_end_stream());
        assert_eq!(format!("{body:?}"), "Body::Stream");

        let bytes = body.collect().await.unwrap().to_bytes();
        assert_eq!(bytes, "data: 1\n\n");
    }
}
