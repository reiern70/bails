//! What the application does with a request for a mounted resource (#26): the method and the guards of requests that
//! change things, the parameters, and the answer, with `304 Not Modified` to a conditional `GET`.

use std::marker::PhantomData;

use bytes::Bytes;
use http::{Method, Response};

use super::routes::Route;
use super::{Exchange, Failure, Inner, security};
use crate::ajax::TOKEN_FIELD;
use crate::resource::TOKEN_HEADER;
use crate::{Answer, Body, BoxFuture, Callers, Error, ErrorKind, Resource, ResourceContext, Result};

/// A mounted resource type, with its types erased, so the routes can hold resources of any type.
pub(crate) trait ResourceHandler: Send + Sync {
    /// [`Resource::METHODS`].
    fn methods(&self) -> &'static [Method];

    /// [`Resource::CALLERS`].
    fn callers(&self) -> Callers;

    /// The resource's answer to a request with the path's parameters and the query.
    fn respond<'a>(
        &'a self,
        route: &'a Route,
        path: Vec<(String, String)>,
        query: &'a [(String, String)],
        cx: &'a ResourceContext<'a>,
    ) -> BoxFuture<'a, Result<Answer>>;
}

/// The [`ResourceHandler`] of resource `R`.
pub(crate) struct ResourceType<R>(PhantomData<fn() -> R>);

impl<R> ResourceType<R> {
    pub(crate) fn new() -> Self {
        Self(PhantomData)
    }
}

impl<R: Resource> ResourceHandler for ResourceType<R> {
    fn methods(&self) -> &'static [Method] {
        R::METHODS
    }

    fn callers(&self) -> Callers {
        R::CALLERS
    }

    fn respond<'a>(
        &'a self,
        route: &'a Route,
        path: Vec<(String, String)>,
        query: &'a [(String, String)],
        cx: &'a ResourceContext<'a>,
    ) -> BoxFuture<'a, Result<Answer>> {
        Box::pin(async move {
            let params = route.params::<R::Params>(path, query)?;
            R::respond(params, cx).await
        })
    }
}

impl Inner {
    /// Answers a request for the resource of `route`.
    pub(super) async fn resource<B>(
        &self,
        resource: &dyn ResourceHandler,
        route: &Route,
        exchange: &Exchange,
        body: B,
        path: Vec<(String, String)>,
        query: &[(String, String)],
    ) -> Result<Response<Body>, Failure>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<crate::BoxError>,
    {
        let parts = &exchange.parts;
        let methods = resource.methods();
        if !takes(methods, &parts.method) {
            return Err(Failure::method_not_allowed(allow(methods)));
        }
        let guarded = !reads(&parts.method) && resource.callers() == Callers::Pages;
        if guarded && !security::is_same_origin(parts, &self.origins) {
            return Err(Error::new(ErrorKind::Forbidden, "the request comes from another site").into());
        }
        let body = self.read_body(body).await?;
        if guarded {
            if exchange.new_session() {
                return Err(Error::new(ErrorKind::Forbidden, "the request brought no session").into());
            }
            let token = parts
                .headers
                .get(TOKEN_HEADER)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
                .or_else(|| {
                    super::is_form(parts)
                        .then(|| form_urlencoded::parse(&body).find(|(name, _)| name == TOKEN_FIELD))
                        .flatten()
                        .map(|(_, token)| token.into_owned())
                });
            let session = exchange.session_id();
            if !token.is_some_and(|token| security::is_request_token(&self.secret, &session, &token)) {
                return Err(Error::new(ErrorKind::Forbidden, "the request token is missing or wrong").into());
            }
        }
        let cx = ResourceContext::new(
            parts,
            &exchange.session,
            &body,
            &exchange.language,
            &self.routes,
            &self.texts,
        );
        let answer = resource.respond(route, path, query, &cx).await?;
        Ok(answer.into_response(parts)?)
    }
}

/// Whether `method` only reads, so it needs no guard: `GET` and `HEAD`.
fn reads(method: &Method) -> bool {
    method == Method::GET || method == Method::HEAD
}

/// Whether a resource that takes `methods` takes `method`: `HEAD` wherever `GET` is.
pub(crate) fn takes(methods: &[Method], method: &Method) -> bool {
    methods.contains(method) || (method == Method::HEAD && methods.contains(&Method::GET))
}

/// The `Allow` header of a resource that takes `methods`: `GET, HEAD, POST`.
pub(crate) fn allow(methods: &[Method]) -> String {
    let mut allowed: Vec<&str> = Vec::new();
    for method in methods {
        if !allowed.contains(&method.as_str()) {
            allowed.push(method.as_str());
        }
        if method == Method::GET && !methods.contains(&Method::HEAD) {
            allowed.push(Method::HEAD.as_str());
        }
    }
    allowed.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn head_comes_with_get() {
        assert!(takes(&[Method::GET], &Method::HEAD));
        assert!(!takes(&[Method::POST], &Method::HEAD));
        assert!(!takes(&[Method::GET], &Method::POST));

        assert_eq!(allow(&[Method::GET]), "GET, HEAD");
        assert_eq!(
            allow(&[Method::GET, Method::POST, Method::DELETE]),
            "GET, HEAD, POST, DELETE"
        );
        assert_eq!(allow(&[Method::POST]), "POST");
        assert_eq!(allow(&[Method::HEAD, Method::GET]), "HEAD, GET");
    }
}
