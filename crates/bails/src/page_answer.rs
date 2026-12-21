//! The status and the headers a page gives its HTML answer (#1122).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use http::header::{self, CACHE_CONTROL};
use http::{HeaderMap, HeaderName, HeaderValue, Response, StatusCode};

use crate::{Body, Error, ErrorKind, Result};

/// The headers Bails answers for, or that would undo what it guards: a page sets none of them.
const REFUSED: [HeaderName; 21] = [
    header::SET_COOKIE,
    header::LOCATION,
    header::REFRESH,
    header::CONTENT_TYPE,
    header::CONTENT_LENGTH,
    header::CONTENT_ENCODING,
    header::CONTENT_RANGE,
    header::TRANSFER_ENCODING,
    header::CONNECTION,
    header::UPGRADE,
    header::TRAILER,
    header::VARY,
    header::CONTENT_SECURITY_POLICY,
    header::CONTENT_SECURITY_POLICY_REPORT_ONLY,
    header::X_FRAME_OPTIONS,
    header::X_CONTENT_TYPE_OPTIONS,
    header::REFERRER_POLICY,
    header::STRICT_TRANSPORT_SECURITY,
    HeaderName::from_static("cross-origin-opener-policy"),
    HeaderName::from_static("reporting-endpoints"),
    HeaderName::from_static("surrogate-control"),
];

/// Marks an answer whose status its page chose: what its request did is kept, as a success's is.
#[derive(Clone, Copy)]
pub(crate) struct Chosen;

/// Marks an answer whose page let caches share it (#1381), which its session may still forbid.
#[derive(Clone, Copy)]
pub(crate) struct Shared;

/// What a page's `init` and `load` gave its answer.
#[derive(Default)]
pub(crate) struct PageAnswer(Mutex<(Option<StatusCode>, HeaderMap)>, AtomicBool);

impl PageAnswer {
    /// Takes any `Cache-Control`, as the page is stateless (#1381).
    pub(crate) fn allow_shared(&self) {
        self.1.store(true, Ordering::Relaxed);
    }

    pub(crate) fn set_status(&self, status: StatusCode) -> Result<()> {
        let bodiless = [
            StatusCode::NO_CONTENT,
            StatusCode::RESET_CONTENT,
            StatusCode::PARTIAL_CONTENT,
        ];
        if status.is_informational() || status.is_redirection() || bodiless.contains(&status) {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("a page cannot answer with the status {status}, which carries no page"),
            ));
        }
        self.0.lock().unwrap_or_else(PoisonError::into_inner).0 = Some(status);
        Ok(())
    }

    pub(crate) fn set_header(&self, name: HeaderName, value: HeaderValue) -> Result<()> {
        let refuse = |why: &str| {
            Err(Error::new(
                ErrorKind::Internal,
                format!("a page cannot set `{name}`: {why}"),
            ))
        };
        let text = name.as_str();
        if REFUSED.contains(&name)
            || ["access-control-", "bails-"]
                .iter()
                .any(|prefix| text.starts_with(prefix))
            || text.ends_with("-cache-control")
        {
            return refuse("Bails answers for it");
        }
        if name == CACHE_CONTROL && !self.1.load(Ordering::Relaxed) && !is_private(&value) {
            return refuse("a page holds its session's tokens, so it is `private` or `no-store`");
        }
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .1
            .insert(name, value);
        Ok(())
    }

    /// Gives `response`, a page's, what the page set; not the status when it is made for an error, whose own it has.
    /// Caches may share it only when it is `stateless`, and made for no error.
    pub(crate) fn give(&self, response: &mut Response<Body>, for_error: bool, stateless: bool) {
        let (status, mut headers) = std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner));
        if let Some(status) = status.filter(|_| !for_error) {
            *response.status_mut() = status;
            response.extensions_mut().insert(Chosen);
        }
        if headers.get(CACHE_CONTROL).is_some_and(|value| !is_private(value)) {
            if stateless && !for_error {
                response.extensions_mut().insert(Shared);
            } else {
                headers.remove(CACHE_CONTROL);
            }
        }
        response.headers_mut().extend(headers);
    }
}

/// Whether `value`, a `Cache-Control`, keeps the answer out of the caches users share.
fn is_private(value: &HeaderValue) -> bool {
    let Ok(value) = value.to_str() else {
        return false;
    };
    let mut private = false;
    for directive in value.split(',') {
        let name = directive
            .split('=')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        match name.as_str() {
            "public" | "s-maxage" => return false,
            // `private="name"` speaks of that header alone.
            "private" | "no-store" if !directive.contains('=') => private = true,
            _ => {}
        }
    }
    private
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_private_cache_control_is_taken() {
        let answer = PageAnswer::default();
        for value in ["private, max-age=60", "no-store", "Private", "max-age=0, private"] {
            answer
                .set_header(CACHE_CONTROL, HeaderValue::from_static(value))
                .unwrap();
        }
        for value in [
            "public",
            "max-age=60",
            "private, s-maxage=5",
            "private=\"x\"",
            "no-cache",
            "private, PUBLIC",
        ] {
            let error = answer
                .set_header(CACHE_CONTROL, HeaderValue::from_static(value))
                .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Internal, "{value}");
        }
    }

    #[test]
    fn the_headers_bails_answers_for_are_refused() {
        let answer = PageAnswer::default();
        for name in [
            "set-cookie",
            "location",
            "refresh",
            "content-type",
            "content-security-policy",
            "x-frame-options",
            "access-control-allow-origin",
            "cdn-cache-control",
            "bails-state",
        ] {
            let set = answer.set_header(HeaderName::from_static(name), HeaderValue::from_static("x"));
            assert!(set.is_err(), "{name}");
        }
        answer
            .set_header(
                HeaderName::from_static("x-robots-tag"),
                HeaderValue::from_static("noindex"),
            )
            .unwrap();
    }

    #[test]
    fn a_status_without_a_page_is_refused() {
        let answer = PageAnswer::default();
        for status in [100, 204, 205, 206, 301, 303, 304] {
            assert!(
                answer.set_status(StatusCode::from_u16(status).unwrap()).is_err(),
                "{status}"
            );
        }
        for status in [200, 202, 404, 410, 503] {
            answer.set_status(StatusCode::from_u16(status).unwrap()).unwrap();
        }
    }
}
