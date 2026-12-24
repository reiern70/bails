//! The body of a request to a resource (#178): read whole, by default, or streamed as it comes, each within a limit
//! of its own.
//!
//! A [`Resource`](crate::Resource) says how it takes the bodies of its requests with
//! [`Resource::BODY`](crate::Resource::BODY), and a component for each of its resources with
//! [`Component::resource_body`](crate::Component::resource_body) (#27): a [`ResourceBody`]. By default the body is read
//! whole, up to the application's [body limit](crate::AppBuilder::body_limit), 1 MiB, and given as
//! [`ResourceContext::body`](crate::ResourceContext::body). A resource that takes large uploads streams it instead:
//! [`ResourceContext::body_stream`](crate::ResourceContext::body_stream) gives a [`BodyStream`], whose bytes come as the
//! client sends them, so a file of gigabytes goes to disk or to object storage without ever sitting whole in memory.
//!
//! ```
//! use bails::form::FileSink;
//! use bails::{Answer, Error, ErrorKind, Resource, ResourceBody, ResourceContext, Result};
//! use http::Method;
//! # use std::io;
//! # struct Disk;
//! # impl FileSink for Disk {
//! #     fn write(&mut self, _: &[u8]) -> Result<(), bails::form::ValidationError> { Ok(()) }
//! #     fn finish(self: Box<Self>) -> io::Result<String> { Ok("f1".into()) }
//! # }
//! # fn open_file() -> Box<dyn FileSink> { Box::new(Disk) }
//!
//! /// Takes a video by `PUT`, up to 2 GiB, from the application's pages.
//! struct Videos;
//!
//! impl Resource for Videos {
//!     type Params = ();
//!     const METHODS: &'static [Method] = &[Method::PUT];
//!     const BODY: ResourceBody = ResourceBody::streamed().limit(2 << 30);
//!
//!     async fn respond(_: (), cx: &ResourceContext<'_>) -> Result<Answer> {
//!         let body = cx.body_stream()?;
//!         match body.write_to(open_file()).await? {
//!             Ok(id) => Answer::json(&id),
//!             Err(_refused) => Err(Error::new(ErrorKind::BadRequest, "the video is refused")),
//!         }
//!     }
//! }
//! ```
//!
//! # What is checked before the body
//!
//! Nothing of a body is read before Bails took the request's method, asked the resource's
//! [`access`](crate::Resource::access) and the application's [rule](crate::access::AccessRule::resource) (#160), and,
//! for a request that changes things from the application's pages ([`Callers::Pages`](crate::Callers::Pages)), checked
//! its `Origin`, its session and its request token in the [`Bails-Token`](crate::resource::TOKEN_HEADER) header. So a
//! refused request is answered before its body is read, and a client that waits for `100 Continue` before sending it
//! (`Expect: 100-continue`) never sends it. Only the header lets Bails refuse so: a form's body that brings the token in
//! its `bails-token` field is read first, whole and within its limit, and checked then. A streamed body must bring the
//! token in the header; the JavaScript that posts to a resource sends it there, from the page's
//! `<meta name="bails-token">`. A resource for other clients, such as a webhook or an API with its own credentials,
//! takes any caller ([`Callers::Anyone`](crate::Callers::Anyone)) and checks the credentials itself.
//!
//! # Limits
//!
//! A body's limit is the resource's own ([`ResourceBody::limit`]), or else the application's body limit, which a
//! streamed body keeps too: a resource takes more only when it says so. A request whose `Content-Length` is larger is
//! answered with `413` before its body is read; the bytes of any other are counted as they come, and the one that goes
//! past the limit ends it with an error of kind [`TooLarge`](crate::ErrorKind::TooLarge), answered with `413`.
//!
//! Bails decodes no body: a compressed one is counted, and given, as its bytes come, compressed. A layer in front of
//! the application that decompresses bodies (`tower_http::decompression::RequestDecompressionLayer`) must bound what
//! it makes itself, since a few kilobytes may grow to gigabytes. A streamed body with a `Content-Encoding` other than
//! `identity` is refused with `415` unless its resource takes it ([`ResourceBody::encoded`]).
//!
//! # Slow clients
//!
//! A body that stops coming for longer than the application's
//! [idle timeout](crate::AppBuilder::body_idle_timeout), 30 seconds by default, ends with an error of kind
//! [`TimedOut`](crate::ErrorKind::TimedOut), answered with `408`. The wait needs the runtime's
//! [`Timer`], which the server's adapter gives (`bails-axum` gives Tokio's); without one, Bails waits
//! as long as the server lets the connection live. A client that sends a byte now and then keeps its body open, so the
//! time a whole request may take, and the time its head may take, are the server's to bound: a timeout layer
//! (`tower_http::timeout::TimeoutLayer`), the server's own read timeouts, or the proxy in front of it.
//!
//! # Memory
//!
//! A [`BodyStream`] gives each piece of the body as it comes and asks for the next only when the resource asks: while
//! the resource writes a piece somewhere, the server reads no more of the connection, and the client waits. Nothing is
//! buffered on the way.

use std::fmt;
use std::future::poll_fn;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use http::HeaderMap;
use http::header::{CONTENT_ENCODING, CONTENT_LENGTH};
use http::request::Parts;
use http_body::Body as _;
use http_body_util::BodyExt;
use http_body_util::combinators::UnsyncBoxBody;

use crate::form::{FileSink, ValidationError};
use crate::push::Timer;
use crate::slowdown::Pace;
use crate::{BoxError, BoxFuture, Error, ErrorKind, Result};

/// How a resource takes the body of a request (#178): whole, by default, or streamed, each with its limit. See the
/// [module](self).
///
/// ```
/// use bails::ResourceBody;
///
/// // Up to the application's body limit, 1 MiB by default, read whole.
/// const FORM: ResourceBody = ResourceBody::whole();
/// // Up to 500 MiB, as it comes.
/// const UPLOAD: ResourceBody = ResourceBody::streamed().limit(500 * 1024 * 1024);
/// assert!(UPLOAD.is_streamed() && UPLOAD.max_bytes() == Some(500 * 1024 * 1024));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ResourceBody {
    streamed: bool,
    limit: Option<u64>,
    encoded: bool,
}

impl ResourceBody {
    /// The body read whole before the resource answers, given as [`ResourceContext::body`](crate::ResourceContext::body):
    /// the default.
    pub const fn whole() -> Self {
        Self {
            streamed: false,
            limit: None,
            encoded: false,
        }
    }

    /// The body as it comes, which the resource takes with
    /// [`ResourceContext::body_stream`](crate::ResourceContext::body_stream). Its request must bring its request token in
    /// the [`Bails-Token`](crate::resource::TOKEN_HEADER) header, unless its resource takes
    /// [any caller](crate::Callers::Anyone).
    pub const fn streamed() -> Self {
        Self {
            streamed: true,
            limit: None,
            encoded: false,
        }
    }

    /// The same, taking bodies of up to `bytes`, in place of the application's
    /// [body limit](crate::AppBuilder::body_limit). A larger body is answered with `413`. A body read whole sits in
    /// memory whole: a large limit is for a streamed one.
    #[must_use]
    pub const fn limit(mut self, bytes: u64) -> Self {
        self.limit = Some(bytes);
        self
    }

    /// The same, streamed bodies with a `Content-Encoding` other than `identity` too, such as `gzip`, which are
    /// refused with `415` otherwise. Bails decodes none: the resource gets the bytes as they come, and its limit counts
    /// them so. A body read whole takes any encoding.
    #[must_use]
    pub const fn encoded(mut self) -> Self {
        self.encoded = true;
        self
    }

    /// Whether the body comes as a [`BodyStream`].
    pub const fn is_streamed(&self) -> bool {
        self.streamed
    }

    /// The resource's own limit, in bytes; `None` when it keeps the application's.
    pub const fn max_bytes(&self) -> Option<u64> {
        self.limit
    }

    /// Whether a streamed body may come with a `Content-Encoding` other than `identity`.
    pub const fn takes_encoded(&self) -> bool {
        self.encoded
    }
}

impl Default for ResourceBody {
    fn default() -> Self {
        Self::whole()
    }
}

/// The body of a request as it comes (#178), for a resource that [streams](ResourceBody::streamed) it: taken with
/// [`ResourceContext::body_stream`](crate::ResourceContext::body_stream). See the [module](self).
///
/// Each [`chunk`](Self::chunk) is the next piece the client sent. Past the resource's limit, or when the client stops
/// sending for longer than the [idle timeout](crate::AppBuilder::body_idle_timeout), or when the connection breaks off,
/// it gives an error, of kind [`TooLarge`](ErrorKind::TooLarge), [`TimedOut`](ErrorKind::TimedOut) or
/// [`BadRequest`](ErrorKind::BadRequest), which the resource returns as its own with `?` and Bails answers with `413`,
/// `408` or `400`; then it gives the same error again, never an end, so a body cut short is never taken for a whole
/// one.
pub struct BodyStream {
    body: UnsyncBoxBody<Bytes, BoxError>,
    limit: u64,
    read: u64,
    /// Told how many bytes came, as they come (#1347).
    told: Option<Arc<AtomicU64>>,
    /// The length the request said it has, when it said one.
    declared: Option<u64>,
    idle: Option<Idle>,
    /// The wait for the next piece, once the client keeps it waiting.
    waiting: Option<BoxFuture<'static, ()>>,
    /// The speed the session's slowdown reads it at (#419).
    pace: Option<Pace>,
    /// The wait before the next piece is read, at that speed.
    pausing: Option<BoxFuture<'static, ()>>,
    state: Flow,
}

/// How long a body may stop coming, with the runtime's timer.
#[derive(Clone)]
pub(crate) struct Idle {
    timer: Timer,
    after: Duration,
}

/// Where a body stream is.
#[derive(Clone, Copy)]
enum Flow {
    Open,
    Ended,
    Failed(ErrorKind, &'static str),
}

impl BodyStream {
    /// The next piece of the body; `None` once it ended. See the [type](Self) for its errors.
    pub async fn chunk(&mut self) -> Result<Option<Bytes>> {
        poll_fn(|cx| self.poll_chunk(cx)).await.transpose()
    }

    /// How many bytes of the body came so far.
    pub fn read(&self) -> u64 {
        self.read
    }

    /// The same body, which tells `told` how many bytes came, as they come.
    pub(crate) fn telling(mut self, told: Arc<AtomicU64>) -> Self {
        self.told = Some(told);
        self
    }

    /// The most bytes the body may have: the resource's [limit](ResourceBody::limit), or the application's.
    pub fn limit(&self) -> u64 {
        self.limit
    }

    /// The length the request said its body has, its `Content-Length`, when it said one; never more than a word, the
    /// bytes that came are what counts.
    pub(crate) fn declared(&self) -> Option<u64> {
        self.declared
    }

    /// Writes the rest of the body into `sink` as it comes, then, once it ended, asks the sink to
    /// [end](FileSink::end) and to [finish](FileSink::finish): the text the sink gives, such as the id it keeps the
    /// file under; or the sink's refusal, when it refuses the bytes, which drops it and the rest of the body.
    ///
    /// A sink dropped without finishing deletes what it kept: so it is when it refuses, and when the body fails, as when
    /// it breaks off or grows past its limit, which is this method's error. An error of kind
    /// [`Internal`](ErrorKind::Internal) when the sink cannot keep the file.
    pub async fn write_to(mut self, mut sink: Box<dyn FileSink>) -> Result<Result<String, ValidationError>> {
        while let Some(bytes) = self.chunk().await? {
            if let Err(refused) = sink.write(&bytes) {
                return Ok(Err(refused));
            }
        }
        if let Err(refused) = sink.end() {
            return Ok(Err(refused));
        }
        sink.finish()
            .map(Ok)
            .map_err(|error| Error::internal("the body could not be kept", error))
    }

    /// Reads the rest of the body whole, within its limit.
    pub(crate) async fn collect(mut self) -> Result<Bytes> {
        let mut whole = BytesMut::new();
        while let Some(bytes) = self.chunk().await? {
            whole.extend_from_slice(&bytes);
        }
        Ok(whole.freeze())
    }

    /// A body read whole before, `bytes`, as a stream of its one piece.
    pub(crate) fn of(bytes: Bytes) -> Self {
        Self {
            limit: bytes.len() as u64,
            declared: Some(bytes.len() as u64),
            body: http_body_util::Full::new(bytes)
                .map_err(|never| match never {})
                .boxed_unsync(),
            read: 0,
            told: None,
            idle: None,
            waiting: None,
            pace: None,
            pausing: None,
            state: Flow::Open,
        }
    }

    /// An empty body, as a `GET` brings: it ends at once.
    pub(crate) fn empty() -> Self {
        Self {
            body: http_body_util::Empty::new()
                .map_err(|never| match never {})
                .boxed_unsync(),
            limit: 0,
            read: 0,
            told: None,
            declared: Some(0),
            idle: None,
            waiting: None,
            pace: None,
            pausing: None,
            state: Flow::Ended,
        }
    }

    fn poll_chunk(&mut self, cx: &mut Context<'_>) -> Poll<Option<Result<Bytes>>> {
        match self.state {
            Flow::Open => {}
            Flow::Ended => return Poll::Ready(None),
            Flow::Failed(kind, why) => return Poll::Ready(Some(Err(Error::new(kind, why)))),
        }
        if let Some(pace) = &mut self.pace {
            let read = self.read;
            let pausing = match self.pausing.take() {
                Some(pausing) => Some(pausing),
                None => pace.wait(read).map(|wait| pace.sleep(wait)),
            };
            if let Some(mut pausing) = pausing
                && pausing.as_mut().poll(cx).is_pending()
            {
                self.pausing = Some(pausing);
                return Poll::Pending;
            }
        }
        loop {
            match Pin::new(&mut self.body).poll_frame(cx) {
                Poll::Ready(Some(Ok(frame))) => {
                    self.waiting = None;
                    // Trailers say nothing a resource reads.
                    let Ok(bytes) = frame.into_data() else {
                        continue;
                    };
                    if bytes.is_empty() {
                        continue;
                    }
                    self.read = self.read.saturating_add(bytes.len() as u64);
                    if let Some(told) = &self.told {
                        told.store(self.read, Ordering::Relaxed);
                    }
                    if self.read > self.limit {
                        let error = Error::new(
                            ErrorKind::TooLarge,
                            format!("the body is larger than its limit of {} bytes", self.limit),
                        );
                        return Poll::Ready(Some(Err(self.fail(error))));
                    }
                    return Poll::Ready(Some(Ok(bytes)));
                }
                Poll::Ready(Some(Err(source))) => {
                    self.waiting = None;
                    let error = if crate::app::is_too_large(&*source) {
                        Error::new(ErrorKind::TooLarge, "the body is larger than a middleware's limit")
                    } else if crate::app::is_timed_out(&*source) {
                        Error::new(ErrorKind::TimedOut, "the server waited too long for the body")
                    } else {
                        Error::new(ErrorKind::BadRequest, "the request's body broke off")
                    };
                    return Poll::Ready(Some(Err(self.fail(error.with_source(source)))));
                }
                Poll::Ready(None) => {
                    self.waiting = None;
                    self.state = Flow::Ended;
                    return Poll::Ready(None);
                }
                Poll::Pending => {
                    if let Some(idle) = &self.idle {
                        let waiting = self.waiting.get_or_insert_with(|| idle.timer.sleep(idle.after));
                        if waiting.as_mut().poll(cx).is_ready() {
                            self.waiting = None;
                            let error = Error::new(
                                ErrorKind::TimedOut,
                                format!("the body stopped coming for more than {:?}", idle.after),
                            );
                            return Poll::Ready(Some(Err(self.fail(error))));
                        }
                    }
                    return Poll::Pending;
                }
            }
        }
    }

    /// Ends the stream with `error`, whose kind it gives again should it be asked once more.
    fn fail(&mut self, error: Error) -> Error {
        let why = match error.kind() {
            ErrorKind::TooLarge => "the body is larger than its limit",
            ErrorKind::TimedOut => "the body stopped coming",
            _ => "the request's body broke off",
        };
        self.state = Flow::Failed(error.kind(), why);
        error
    }
}

impl futures_util::Stream for BodyStream {
    type Item = Result<Bytes>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.get_mut().poll_chunk(cx)
    }
}

impl fmt::Debug for BodyStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BodyStream")
            .field("read", &self.read)
            .field("limit", &self.limit)
            .finish_non_exhaustive()
    }
}

/// A request's body not read yet, with what reading it needs: the size the request says it has, and how long the
/// runtime waits for its pieces.
pub(crate) struct Unread {
    body: UnsyncBoxBody<Bytes, BoxError>,
    /// The size the request's `Content-Length` says, or the least its body says it has.
    declared: Option<u64>,
    idle: Option<Idle>,
    pace: Option<Pace>,
}

impl Unread {
    /// The body of the request of `parts`, which stops coming for at most `idle`, unless it is zero or the runtime gives
    /// no timer.
    pub(crate) fn new<B>(parts: &Parts, body: B, idle: Duration) -> Self
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        let hinted = body.size_hint().lower();
        let header = parts
            .headers
            .get(CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<u64>().ok());
        let declared = match header {
            Some(length) => Some(length.max(hinted)),
            None => (hinted > 0).then_some(hinted),
        };
        let idle = parts
            .extensions
            .get::<Timer>()
            .filter(|_| !idle.is_zero())
            .map(|timer| Idle {
                timer: timer.clone(),
                after: idle,
            });
        Self {
            body: body.map_err(Into::into).boxed_unsync(),
            declared,
            idle,
            pace: None,
        }
    }

    /// The body read at `pace`, the speed of the session's slowdown (#419); as it comes with none.
    pub(crate) fn paced(mut self, pace: Option<Pace>) -> Self {
        self.pace = pace;
        self
    }

    /// The body as a stream of at most `limit` bytes; an error of kind [`TooLarge`](ErrorKind::TooLarge), before any
    /// of it is read, when the request says it is larger.
    pub(crate) fn stream(self, limit: u64) -> Result<BodyStream> {
        if let Some(declared) = self.declared.filter(|declared| *declared > limit) {
            return Err(Error::new(
                ErrorKind::TooLarge,
                format!("the body says it has {declared} bytes, more than its limit of {limit}"),
            ));
        }
        Ok(BodyStream {
            body: self.body,
            limit,
            read: 0,
            told: None,
            declared: self.declared,
            idle: self.idle,
            waiting: None,
            pace: self.pace,
            pausing: None,
            state: Flow::Open,
        })
    }

    /// The body read whole, within `limit` bytes.
    pub(crate) async fn whole(self, limit: u64) -> Result<Bytes> {
        self.stream(limit)?.collect().await
    }
}

/// Checks that a request with `headers` may bring its body to a resource that takes it as `body`: a streamed body with
/// a `Content-Encoding` other than `identity` only when the resource takes it.
pub(crate) fn check_encoding(headers: &HeaderMap, body: ResourceBody) -> Result<()> {
    if !body.streamed || body.encoded {
        return Ok(());
    }
    let encoded = headers
        .get_all(CONTENT_ENCODING)
        .iter()
        .any(|value| match value.to_str() {
            Ok(codings) => codings
                .split(',')
                .map(str::trim)
                .any(|coding| !coding.is_empty() && !coding.eq_ignore_ascii_case("identity")),
            Err(_) => true,
        });
    if encoded {
        return Err(Error::new(
            ErrorKind::Unsupported,
            "the resource takes no body with a Content-Encoding",
        ));
    }
    Ok(())
}

/// The body a [`ResourceContext`](crate::ResourceContext) gives, as the resource said it takes it.
#[derive(Default)]
pub(crate) struct Taken {
    /// The body read whole; empty when it is streamed, or not read yet.
    pub(crate) whole: Bytes,
    /// The body streamed, until the resource takes it.
    pub(crate) stream: Mutex<Option<BodyStream>>,
    /// Whether it is streamed.
    pub(crate) streamed: bool,
}

impl Taken {
    /// A body read whole.
    pub(crate) fn whole(bytes: Bytes) -> Self {
        Self {
            whole: bytes,
            ..Self::default()
        }
    }

    /// A body streamed.
    pub(crate) fn streamed(stream: BodyStream) -> Self {
        Self {
            whole: Bytes::new(),
            stream: Mutex::new(Some(stream)),
            streamed: true,
        }
    }

    /// The stream, once; for a body read whole, a stream of its bytes.
    pub(crate) fn any_stream(&self) -> Result<BodyStream> {
        if self.streamed {
            self.take_stream()
        } else {
            Ok(BodyStream::of(self.whole.clone()))
        }
    }

    /// The stream, once.
    pub(crate) fn take_stream(&self) -> Result<BodyStream> {
        if !self.streamed {
            return Err(Error::new(
                ErrorKind::Internal,
                "the resource takes its body whole: `ResourceBody::streamed` streams it",
            ));
        }
        self.stream
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the body's stream was taken already"))
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use http::Request;
    use http_body::Frame;

    use super::*;

    /// A body of `pieces`, then pending forever, or an error, as `then` says.
    struct Pieces {
        pieces: Vec<Bytes>,
        then: Then,
    }

    enum Then {
        End,
        Wait,
        Break,
    }

    impl http_body::Body for Pieces {
        type Data = Bytes;
        type Error = std::io::Error;

        fn poll_frame(
            mut self: Pin<&mut Self>,
            _: &mut Context<'_>,
        ) -> Poll<Option<std::result::Result<Frame<Bytes>, Self::Error>>> {
            if !self.pieces.is_empty() {
                let piece = self.pieces.remove(0);
                return Poll::Ready(Some(Ok(Frame::data(piece))));
            }
            match self.then {
                Then::End => Poll::Ready(None),
                Then::Wait => Poll::Pending,
                Then::Break => Poll::Ready(Some(Err(std::io::Error::other("reset")))),
            }
        }
    }

    fn pieces(pieces: &[&'static str], then: Then) -> Pieces {
        Pieces {
            pieces: pieces
                .iter()
                .map(|piece| Bytes::from_static(piece.as_bytes()))
                .collect(),
            then,
        }
    }

    /// Polls `future` once.
    fn once<F: Future>(future: F) -> Poll<F::Output> {
        let mut cx = Context::from_waker(std::task::Waker::noop());
        std::pin::pin!(future).poll(&mut cx)
    }

    fn parts(headers: &[(&str, &str)]) -> Parts {
        let mut request = Request::post("/upload");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        request.body(()).unwrap().into_parts().0
    }

    fn unread(parts: &Parts, body: Pieces) -> Unread {
        Unread::new(parts, body, Duration::from_secs(30))
    }

    #[test]
    fn a_body_comes_piece_by_piece_and_is_counted() {
        let mut stream = unread(&parts(&[]), pieces(&["ab", "", "cde"], Then::End))
            .stream(5)
            .unwrap();

        let Poll::Ready(Ok(Some(first))) = once(stream.chunk()) else {
            panic!("a piece")
        };
        assert_eq!(&first[..], b"ab");
        assert_eq!(stream.read(), 2);
        let Poll::Ready(Ok(Some(rest))) = once(stream.chunk()) else {
            panic!("a piece")
        };
        assert_eq!(&rest[..], b"cde");
        assert!(matches!(once(stream.chunk()), Poll::Ready(Ok(None))));
        assert!(matches!(once(stream.chunk()), Poll::Ready(Ok(None))));
    }

    #[test]
    fn past_its_limit_a_body_fails_and_stays_failed() {
        let mut stream = unread(&parts(&[]), pieces(&["abc", "def"], Then::End))
            .stream(5)
            .unwrap();

        assert!(matches!(once(stream.chunk()), Poll::Ready(Ok(Some(_)))));
        for _ in 0..2 {
            let Poll::Ready(Err(error)) = once(stream.chunk()) else {
                panic!("an error")
            };
            assert_eq!(error.kind(), ErrorKind::TooLarge);
        }
    }

    #[test]
    fn a_body_that_says_it_is_too_large_is_refused_unread() {
        let error = unread(&parts(&[("content-length", "6")]), pieces(&[], Then::End))
            .stream(5)
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::TooLarge);

        assert!(
            unread(&parts(&[("content-length", "5")]), pieces(&[], Then::End))
                .stream(5)
                .is_ok()
        );
    }

    #[test]
    fn a_body_that_breaks_off_fails_and_never_ends() {
        let mut stream = unread(&parts(&[]), pieces(&["ab"], Then::Break)).stream(100).unwrap();

        assert!(matches!(once(stream.chunk()), Poll::Ready(Ok(Some(_)))));
        for _ in 0..2 {
            let Poll::Ready(Err(error)) = once(stream.chunk()) else {
                panic!("an error")
            };
            assert_eq!(error.kind(), ErrorKind::BadRequest);
        }
    }

    #[test]
    fn a_body_that_stops_coming_times_out_with_a_timer() {
        let fired = Arc::new(AtomicBool::new(false));
        let timer = {
            let fired = fired.clone();
            Timer::new(move |_| {
                let fired = fired.clone();
                Box::pin(poll_fn(move |_| {
                    if fired.load(Ordering::SeqCst) {
                        Poll::Ready(())
                    } else {
                        Poll::Pending
                    }
                }))
            })
        };
        let mut with_timer = parts(&[]);
        with_timer.extensions.insert(timer);
        let mut stream = unread(&with_timer, pieces(&["ab"], Then::Wait)).stream(100).unwrap();

        assert!(matches!(once(stream.chunk()), Poll::Ready(Ok(Some(_)))));
        assert!(once(stream.chunk()).is_pending(), "it waits while the timer does");
        fired.store(true, Ordering::SeqCst);
        let Poll::Ready(Err(error)) = once(stream.chunk()) else {
            panic!("an error")
        };
        assert_eq!(error.kind(), ErrorKind::TimedOut);

        // Without a timer, or with no idle timeout, it waits.
        let mut stream = unread(&parts(&[]), pieces(&[], Then::Wait)).stream(100).unwrap();
        assert!(once(stream.chunk()).is_pending());
        let mut stream = Unread::new(&with_timer, pieces(&[], Then::Wait), Duration::ZERO)
            .stream(100)
            .unwrap();
        assert!(once(stream.chunk()).is_pending());
    }

    #[test]
    fn a_streamed_body_takes_no_encoding_unless_its_resource_does() {
        let streamed = ResourceBody::streamed();
        let check =
            |value: &str, body: ResourceBody| check_encoding(&parts(&[("content-encoding", value)]).headers, body);

        assert!(check_encoding(&parts(&[]).headers, streamed).is_ok());
        assert!(check("identity", streamed).is_ok());
        assert!(check("Identity", streamed).is_ok());
        for coding in ["gzip", "br", "identity, gzip", "x-unknown"] {
            assert_eq!(
                check(coding, streamed).unwrap_err().kind(),
                ErrorKind::Unsupported,
                "{coding}"
            );
        }
        assert!(check("gzip", streamed.encoded()).is_ok());
        assert!(check("gzip", ResourceBody::whole()).is_ok());
    }

    #[test]
    fn a_stream_is_taken_once_and_only_when_the_body_is_streamed() {
        let taken = Taken::streamed(BodyStream::empty());
        assert!(taken.take_stream().is_ok());
        assert_eq!(taken.take_stream().unwrap_err().kind(), ErrorKind::Internal);

        let whole = Taken::whole(Bytes::from_static(b"hi"));
        assert_eq!(whole.take_stream().unwrap_err().kind(), ErrorKind::Internal);
    }
}
