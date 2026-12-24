//! What the application does with a request for a mounted resource (#26): the method and the guards of requests that
//! change things, the parameters, and the answer, with `304 Not Modified` to a conditional `GET`; and the same for a
//! request for a component's resource, at its page's URL (#27). Its body is read, or streamed (#178), only once the
//! method, the access and the guards were checked, unless the request brings its tokens in it.

use std::marker::PhantomData;

use bytes::Bytes;
use http::request::Parts;
use http::{Method, Response};

use super::expired::Restarted;
use super::pages::PageHandler;
use super::routes::{HASH_PARAM, Route, STATE_PARAM, UrlParams};
use super::stateless::NOT_OWN_PAGE;
use super::{Exchange, Failure, Inner, is_form, parse_resource_target, security};
use crate::access::{Access, AccessContext, Requested, Target};
use crate::ajax::{STATE_FIELD, TOKEN_FIELD};
use crate::request_body::{BodyStream, Taken, check_encoding};
use crate::resource::{Arrived, Asked, TOKEN_HEADER};
use crate::{
    Answer, Body, BoxFuture, Callers, ComponentPath, ContentHash, Error, ErrorKind, Params, Resource, ResourceBody,
    ResourceContext, Result, StateToken,
};

/// A mounted resource type, with its types erased, so the routes can hold resources of any type.
pub(crate) trait ResourceHandler: Send + Sync {
    /// [`Resource::METHODS`].
    fn methods(&self) -> &'static [Method];

    /// [`Resource::CALLERS`].
    fn callers(&self) -> Callers;

    /// [`Resource::BODY`].
    fn body(&self) -> ResourceBody;

    /// [`Resource::CLEAR_QUERY`].
    fn clear_query(&self) -> &'static [&'static str];

    /// [`Resource::SEALABLE`].
    fn sealable(&self) -> bool;

    /// [`Resource::access`] for a request with the path's parameters and the query.
    fn access(
        &self,
        route: &Route,
        path: &[(String, String)],
        query: &[(String, String)],
        cx: &AccessContext<'_>,
    ) -> Result<Access>;

    /// [`Resource::content_hash`] for a request with the path's parameters and the query.
    fn content_hash(
        &self,
        route: &Route,
        path: &[(String, String)],
        query: &[(String, String)],
    ) -> Result<Option<ContentHash>>;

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

    fn body(&self) -> ResourceBody {
        R::BODY
    }

    fn clear_query(&self) -> &'static [&'static str] {
        R::CLEAR_QUERY
    }

    fn sealable(&self) -> bool {
        R::SEALABLE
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

    fn content_hash(
        &self,
        route: &Route,
        path: &[(String, String)],
        query: &[(String, String)],
    ) -> Result<Option<ContentHash>> {
        let params = route.params::<R::Params>(path.to_vec(), query)?;
        Ok(R::content_hash(&params))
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
        let reads = reads(&parts.method);
        let guarded = !reads && resource.callers() == Callers::Pages;
        if guarded {
            self.guard(exchange)?;
        }
        let taken = resource.body();
        // A token in the header is checked before the body is read; one in a form's body once it was (#178).
        let header = parts.headers.contains_key(TOKEN_HEADER);
        if guarded && (header || taken.is_streamed()) {
            self.check_header_token(exchange)?;
        }
        let limit = taken.max_bytes().unwrap_or(self.body_limit as u64);
        let body = if reads {
            if taken.is_streamed() {
                Taken::streamed(BodyStream::empty())
            } else {
                Taken::default()
            }
        } else if taken.is_streamed() {
            check_encoding(&parts.headers, taken)?;
            Taken::streamed(self.unread_slowed(exchange, body).stream(limit)?)
        } else {
            let bytes = self.unread_slowed(exchange, body).whole(limit).await?;
            if guarded && !header {
                self.check_request_token(exchange, &bytes)?;
            }
            Taken::whole(bytes)
        };
        let cx = ResourceContext::new(
            parts,
            &exchange.session,
            body,
            (&exchange.language, &exchange.locale),
            &self.routes,
            &exchange.texts,
            &self.uploads,
        )
        .with_language_prefix(self.language_prefix);
        // The version of the content the URL names (#1576): only one that is the resource's now is looked for in the
        // answer, so that a made-up one has no file read.
        let asked = match query.iter().find(|(name, _)| name == HASH_PARAM).filter(|_| reads) {
            None => Asked::Any,
            Some((_, asked)) => resource
                .content_hash(route, &path, query)?
                .filter(|hash| hash.to_string() == *asked)
                .map_or(Asked::Other, Asked::Hash),
        };
        let answer = resource.respond(route, path, query, &cx).await?;
        Ok(answer.asked(asked).into_response(parts, self.routes.sites())?)
    }
}

impl Inner {
    /// Answers a request for the resource `resource`, `<path>.<name>`, of a component of the page of `route` (#27):
    /// by `GET` from the version of its state the query's `s` names, by `POST` from the version the form's
    /// `bails-state` or the query's `s` names, guarded as an event is. That of a page that takes events without a
    /// session (#1652) is read by `GET` alone, from the page made again.
    pub(super) async fn component_resource<B>(
        &self,
        page: &dyn PageHandler,
        route: &Route,
        exchange: &Exchange,
        body: B,
        (path_params, query): UrlParams<'_>,
        resource: &str,
    ) -> Result<Response<Body>, Failure>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<crate::BoxError>,
    {
        let parts = &exchange.parts;
        let (target, name) = parse_resource_target(resource)?;
        if name == crate::lazy::LAZY_RESOURCE {
            return self.lazy(page, route, exchange, (path_params, query), target).await;
        }
        if name == crate::lazy::LAZY_READY_RESOURCE {
            return self
                .lazy_ready(page, route, exchange, (path_params, query), target)
                .await;
        }
        let methods = &[Method::GET, Method::POST];
        if !takes(methods, &parts.method) {
            return Err(Failure::method_not_allowed(allow(methods)));
        }
        let changes = parts.method == Method::POST;
        if let Some(token) = stateless_token(page, query) {
            if changes {
                return Err(Failure::method_not_allowed(allow(&[Method::GET])));
            }
            let stored = match self.remade(page, route, exchange, (path_params, query), token).await? {
                Restarted::Made(stored) => stored,
                Restarted::Answered(response) => return Ok(response),
            };
            let params: Params = query.iter().cloned().collect();
            return Ok(page
                .resource(self, route, exchange, stored, target, name, params, Arrived::Nothing)
                .await?);
        }
        if changes {
            self.guard(exchange)?;
        } else if exchange.new_session() {
            return Err(Error::new(ErrorKind::Forbidden, "the request brought no session").into());
        }
        // With the request token in the header and the page's state in the query, everything is checked before the
        // body is read, and the component says how it takes it (#178); else the body is read first, within the
        // application's limit, for the tokens it brings.
        let early = parts.headers.contains_key(TOKEN_HEADER) && query.iter().any(|(name, _)| name == STATE_PARAM);
        let (arrived, form) = if !changes {
            (Arrived::Nothing, Vec::new())
        } else if early {
            self.check_header_token(exchange)?;
            (Arrived::Unread(self.unread_slowed(exchange, body)), Vec::new())
        } else {
            let bytes = self.read_body(parts, body).await?;
            self.check_request_token(exchange, &bytes)?;
            let form: Vec<(String, String)> = if is_form(parts) {
                form_urlencoded::parse(&bytes).into_owned().collect()
            } else {
                Vec::new()
            };
            (Arrived::Read(bytes), form)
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
            .resource(self, route, exchange, stored, target, name, params, arrived)
            .await?)
    }

    /// The page that takes events without a session (#1611), made again for a component's resource or a lazy panel's
    /// content (#1652) from what its state `token` names, once the request was checked as an event's is: a page of the
    /// application must have sent it.
    async fn remade(
        &self,
        page: &dyn PageHandler,
        route: &Route,
        exchange: &Exchange,
        (path_params, query): UrlParams<'_>,
        token: &str,
    ) -> Result<Restarted, Failure> {
        exchange.session.lock().set_unstarted(true);
        if !security::is_own_page(&exchange.parts, &self.origins) {
            return Err(Error::new(ErrorKind::Forbidden, NOT_OWN_PAGE).into());
        }
        let read = self.read_stateless(route, token)?;
        if exchange.instance.is_some_and(|instance| instance != read.instance) {
            return Err(Error::new(ErrorKind::Forbidden, "the download's ticket is of another page").into());
        }
        // What follows the state token is the resource's, and none of the page's parameters.
        let own = query.iter().position(|(name, _)| name == STATE_PARAM);
        let query = &query[..own.unwrap_or(query.len())];
        Ok(page.remake(self, route, exchange, (path_params, query), read).await?)
    }

    /// Answers the request of a lazy panel's placeholder for its content (#771): a `GET` by the client, from the page's
    /// own site, with the version of the page's state the query's `s` names.
    async fn lazy(
        &self,
        page: &dyn PageHandler,
        route: &Route,
        exchange: &Exchange,
        url: UrlParams<'_>,
        target: ComponentPath,
    ) -> Result<Response<Body>, Failure> {
        let (stored, token) = match self.lazy_version(page, route, exchange, url).await? {
            (Restarted::Made(stored), token) => (stored, token),
            (Restarted::Answered(response), _) => return Ok(response),
        };
        Ok(page.lazy(self, route, exchange, stored, token, target).await?)
    }

    /// Answers the request that asks which of a page's lazy panels have their content ready (#1588), as
    /// [`lazy`](Self::lazy) does that for a content: the panel at `target` and those the query's
    /// [`LAZY_READY_FIELD`](crate::lazy::LAZY_READY_FIELD)s name. It does not renew the session.
    async fn lazy_ready(
        &self,
        page: &dyn PageHandler,
        route: &Route,
        exchange: &Exchange,
        url: UrlParams<'_>,
        target: ComponentPath,
    ) -> Result<Response<Body>, Failure> {
        exchange.session.lock().leave_time();
        let mut targets = vec![target];
        for (_, path) in url.1.iter().filter(|(name, _)| name == crate::lazy::LAZY_READY_FIELD) {
            if targets.len() == crate::lazy::LAZY_READY_PANELS {
                return Err(Error::new(ErrorKind::BadRequest, "the request asks for too many lazy panels").into());
            }
            targets.push(
                ComponentPath::parse(path)
                    .map_err(|_| Error::new(ErrorKind::BadRequest, "the request names no lazy panel"))?,
            );
        }
        let stored = match self.lazy_version(page, route, exchange, url).await? {
            (Restarted::Made(stored), _) => stored,
            (Restarted::Answered(response), _) => return Ok(response),
        };
        Ok(page.lazy_ready(self, route, exchange, stored, targets).await?)
    }

    /// The version of the page's state that a request of its lazy panels names in the query's `s`, and its token, once
    /// the request was checked: a `GET` by the client, from the page's own site.
    async fn lazy_version(
        &self,
        page: &dyn PageHandler,
        route: &Route,
        exchange: &Exchange,
        (path_params, query): UrlParams<'_>,
    ) -> Result<(Restarted, StateToken), Failure> {
        let methods = &[Method::GET];
        if !takes(methods, &exchange.parts.method) {
            return Err(Failure::method_not_allowed(allow(methods)));
        }
        if !exchange.ajax {
            return Err(Error::new(
                ErrorKind::BadRequest,
                "a lazy panel's content comes to the client alone",
            )
            .into());
        }
        if let Some(token) = stateless_token(page, query) {
            let made = self.remade(page, route, exchange, (path_params, query), token).await?;
            return Ok((made, StateToken::new(token)));
        }
        self.guard(exchange)?;
        let token = query
            .iter()
            .find(|(name, _)| name == STATE_PARAM)
            .map(|(_, value)| StateToken::new(security::without_render(value)))
            .ok_or_else(|| Error::new(ErrorKind::BadRequest, "the request brought no state token"))?;
        let stored = self.load(exchange, &token).await?;
        if exchange
            .instance
            .is_some_and(|instance| instance != stored.key.instance)
        {
            return Err(Error::new(ErrorKind::Forbidden, "the state token is of another page").into());
        }
        Ok((Restarted::Made(stored), token))
    }

    /// Checks what a request that changes things from the application's pages needs before anything of its body: that
    /// it comes from the page's own site, and brings its session.
    fn guard(&self, exchange: &Exchange) -> Result<(), Failure> {
        if !security::is_same_origin(&exchange.parts, &self.origins) {
            return Err(Error::new(ErrorKind::Forbidden, "the request comes from another site").into());
        }
        if exchange.new_session() {
            return Err(Error::new(ErrorKind::Forbidden, "the request brought no session").into());
        }
        Ok(())
    }

    /// Checks that a request that changes things brings the session's request token in the `Bails-Token` header,
    /// before anything of its body is read (#178).
    fn check_header_token(&self, exchange: &Exchange) -> Result<(), Failure> {
        let token = exchange
            .parts
            .headers
            .get(TOKEN_HEADER)
            .and_then(|value| value.to_str().ok());
        if !token.is_some_and(|token| security::is_request_token(&self.secret, &exchange.session_id(), token)) {
            return Err(Error::new(
                ErrorKind::Forbidden,
                "the request token in the `Bails-Token` header is missing or wrong",
            )
            .into());
        }
        Ok(())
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

/// The state token the `query` of a request to `page` brings, when it is one of a page that takes events without a session
/// (#1611).
fn stateless_token<'q>(page: &dyn PageHandler, query: &'q [(String, String)]) -> Option<&'q str> {
    let (_, token) = query.iter().find(|(name, _)| name == STATE_PARAM)?;
    (page.takes_stateless_events() && security::is_stateless_token(token)).then_some(token.as_str())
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
