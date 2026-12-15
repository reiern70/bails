//! Poem's compression, leaving alone the answers that already have a coding (#773).

use std::sync::{Arc, Mutex};

use http::header::CONTENT_ENCODING;
use poem::middleware::{Compression as PoemCompression, CompressionEndpoint};
use poem::{Endpoint, IntoResponse, Middleware, Request, Response};

/// Poem's [`Compression`](PoemCompression), except for the answers that already have a `Content-Encoding`, such as
/// the Ajax answers Bails compresses itself ([`bails::AppBuilder::compression`]): Poem's would compress them a second
/// time (`Content-Encoding: br, gzip`), where tower-http's, actix-web's and Salvo's leave them alone.
///
/// ```
/// use bails::App;
/// use bails_poem::RouteExt;
/// use poem::{EndpointExt, Route};
///
/// # fn mount(app: App) {
/// let route = Route::new().bails(app).with(bails_poem::Compression::new());
/// # }
/// ```
///
/// A Poem `Compression` set up with its own quality or algorithms becomes one with [`From`].
#[derive(Default)]
pub struct Compression(PoemCompression);

impl Compression {
    /// Poem's default compression.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl From<PoemCompression> for Compression {
    fn from(compression: PoemCompression) -> Self {
        Self(compression)
    }
}

impl<E: Endpoint> Middleware<E> for Compression {
    type Output = CompressionUnlessEncoded<E>;

    fn transform(&self, endpoint: E) -> Self::Output {
        CompressionUnlessEncoded(self.0.transform(SetAside(endpoint)))
    }
}

/// The endpoint of [`Compression`].
pub struct CompressionUnlessEncoded<E: Endpoint>(CompressionEndpoint<SetAside<E>>);

impl<E: Endpoint> Endpoint for CompressionUnlessEncoded<E> {
    type Output = Response;

    async fn call(&self, mut request: Request) -> poem::Result<Response> {
        let aside = Aside::default();
        request.extensions_mut().insert(aside.clone());
        let compressed = self.0.call(request).await?;
        let encoded = aside.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
        Ok(encoded.unwrap_or(compressed))
    }
}

/// Where an answer that already has a coding waits, out of the reach of Poem's compression.
#[derive(Clone, Default)]
struct Aside(Arc<Mutex<Option<Response>>>);

/// The wrapped endpoint, which sets its answers that already have a coding aside and gives Poem's compression an
/// empty one in their place.
struct SetAside<E>(E);

impl<E: Endpoint> Endpoint for SetAside<E> {
    type Output = Response;

    async fn call(&self, request: Request) -> poem::Result<Response> {
        let aside = request.extensions().get::<Aside>().cloned();
        let response = self.0.call(request).await?.into_response();
        match aside {
            Some(aside) if response.headers().contains_key(CONTENT_ENCODING) => {
                *aside.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(response);
                Ok(Response::default())
            }
            _ => Ok(response),
        }
    }
}
