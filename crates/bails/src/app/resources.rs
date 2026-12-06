//! What the application does with a request for a mounted resource (#26): the method and the guards of requests that
//! change things, the parameters, and the answer, with `304 Not Modified` to a conditional `GET`; and the same for a
//! request for a component's resource, at its page's URL (#27).

use std::marker::PhantomData;

use bytes::Bytes;
use http::request::Parts;
use http::{Method, Response};

use super::pages::PageHandler;
use super::routes::{Route, STATE_PARAM};
use super::{Exchange, Failure, Inner, is_form, parse_target, security};
use crate::access::{Access, AccessContext, Requested, Target};
use crate::ajax::{STATE_FIELD, TOKEN_FIELD};
use crate::resource::TOKEN_HEADER;
use crate::{
    Answer, Body, BoxFuture, Callers, Error, ErrorKind, Params, Resource, ResourceContext, Result, StateToken,
};

/// A mounted resource type, with its types erased, so the routes can hold resources of any type.
pub(crate) trait ResourceHandler: Send + Sync {
    /// [`Resource::METHODS`].
    fn methods(&self) -> &'static [Method];

    /// [`Resource::CALLERS`].
    fn callers(&self) -> Callers;

    /// [`Resource::access`] for a request with the path's parameters and the query.
    fn access(
        &self,
        route: &Route,
        path: &[(String, String)],
        query: &[(String, String)],
        cx: &AccessContext<'_>,
    ) -> Result<Access>;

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

    fn access(
        &self,
        route: &Route,
        path: &[(String, String)],
        query: &[(String, String)],
        cx: &AccessContext<'_>,
    ) -> Result<Access> {
        let params = route.params::<R::Params>(path.to_vec(), query)?;
        Ok(R::access(&params, cx))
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
        // The resource and the application's rule may refuse it before its body is read (#160).
        let target = Target {
            name: route.name(),
            type_id: route.type_id(),
            resource: true,
        };
        let cx = AccessContext::new(exchange, Some(target), route.pattern(), Requested::Resource, false);
        let access = self.access.resource(resource.access(route, &path, query, &cx)?, &cx);
        if let Some(answer) = self.access.answer_resource(self, exchange, access, &cx)? {
            return Ok(answer);
        }
        let guarded = !reads(&parts.method) && resource.callers() == Callers::Pages;
        if guarded && !security::is_same_origin(parts, &self.origins) {
            return Err(Error::new(ErrorKind::Forbidden, "the request comes from another site").into());
        }
        let body = self.read_body(body).await?;
        if guarded {
            self.check_request_token(exchange, &body)?;
        }
        let cx = ResourceContext::new(
            parts,
            &exchange.session,
            &body,
            &exchange.language,
            &self.routes,
            &exchange.texts,
        );
        let answer = resource.respond(route, path, query, &cx).await?;
        Ok(answer.into_response(parts)?)
    }
}

impl Inner {
    /// Answers a request for the resource `resource`, `<path>.<name>`, of a component of the page of `route` (#27):
    /// by `GET` from the version of its state the query's `s` names, by `POST` from the version the form's
    /// `bails-state` or the query's `s` names, guarded as an event is.
    pub(super) async fn component_resource<B>(
        &self,
        page: &dyn PageHandler,
        route: &Route,
        exchange: &Exchange,
        body: B,
        query: &[(String, String)],
        resource: &str,
    ) -> Result<Response<Body>, Failure>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<crate::BoxError>,
    {
        let parts = &exchange.parts;
        let (target, name) = parse_target(resource, "resource")?;
        let methods = &[Method::GET, Method::POST];
        if !takes(methods, &parts.method) {
            return Err(Failure::method_not_allowed(allow(methods)));
        }
        let changes = parts.method == Method::POST;
        if changes && !security::is_same_origin(parts, &self.origins) {
            return Err(Error::new(ErrorKind::Forbidden, "the request comes from another site").into());
        }
        let body = self.read_body(body).await?;
        if exchange.new_session() {
            return Err(Error::new(ErrorKind::Forbidden, "the request brought no session").into());
        }
        if changes {
            self.check_request_token(exchange, &body)?;
        }
        let form: Vec<(String, String)> = if changes && is_form(parts) {
            form_urlencoded::parse(&body).into_owned().collect()
        } else {
            Vec::new()
        };
        let field = |fields: &[(String, String)], name: &str| {
            fields.iter().find(|(n, _)| n == name).map(|(_, value)| value.clone())
        };
        let token = field(&form, STATE_FIELD)
            .or_else(|| field(query, STATE_PARAM))
            .ok_or_else(|| Error::new(ErrorKind::BadRequest, "the request brought no state token"))?;
        let stored = self.load(exchange, &StateToken::new(token)).await?;
        if exchange
            .instance
            .is_some_and(|instance| instance != stored.key.instance)
        {
            return Err(Error::new(ErrorKind::Forbidden, "the download's ticket is of another page").into());
        }
        let params: Params = query.iter().chain(&form).cloned().collect();
        Ok(page
            .resource(self, route, exchange, stored, target, name, params, body)
            .await?)
    }

    /// Checks that a request that changes things brings the session's request token: in the `Bails-Token` header, or
    /// in the `bails-token` field of a form's body.
    fn check_request_token(&self, exchange: &Exchange, body: &Bytes) -> Result<(), Failure> {
        let token = request_token(&exchange.parts, body);
        if !token.is_some_and(|token| security::is_request_token(&self.secret, &exchange.session_id(), &token)) {
            return Err(Error::new(ErrorKind::Forbidden, "the request token is missing or wrong").into());
        }
        Ok(())
    }
}

/// The request token a request brings: in the `Bails-Token` header, or in the `bails-token` field of a form's body.
fn request_token(parts: &Parts, body: &Bytes) -> Option<String> {
    let header = parts.headers.get(TOKEN_HEADER).and_then(|value| value.to_str().ok());
    match header {
        Some(token) => Some(token.to_owned()),
        None if is_form(parts) => form_urlencoded::parse(body)
            .find(|(name, _)| name == TOKEN_FIELD)
            .map(|(_, token)| token.into_owned()),
        None => None,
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
