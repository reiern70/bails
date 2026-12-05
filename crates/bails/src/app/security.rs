//! Guards against cross-site requests: the session's request token and the `Origin` check.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use http::header::{HOST, ORIGIN};
use http::request::Parts;
use sha2::Sha256;

use crate::SessionId;

type HmacSha256 = Hmac<Sha256>;

fn mac(secret: &[u8; 32], session: &SessionId) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(b"bails request token\0");
    mac.update(session.as_str().as_bytes());
    mac
}

/// The session's request token: an HMAC of the session id, so the server keeps nothing for it.
pub(crate) fn request_token(secret: &[u8; 32], session: &SessionId) -> String {
    URL_SAFE_NO_PAD.encode(mac(secret, session).finalize().into_bytes())
}

/// Whether `token` is the session's request token, compared in constant time.
pub(crate) fn is_request_token(secret: &[u8; 32], session: &SessionId, token: &str) -> bool {
    URL_SAFE_NO_PAD
        .decode(token)
        .is_ok_and(|tag| mac(secret, session).verify_slice(&tag).is_ok())
}

/// The session's key (#66): an HMAC of the session id, apart from the request token's, which names the session to
/// the application without giving it the id, the cookie's secret.
pub(crate) fn session_key(secret: &[u8; 32], session: &SessionId) -> String {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(b"bails session key\0");
    mac.update(session.as_str().as_bytes());
    URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
}

/// Whether a request that changes state may come from where it says it comes from.
///
/// With an `Origin` header, the origin is one of `allowed`, or its host and port are the request's own `Host`; an
/// opaque origin (`null`) is refused. Without one, `Sec-Fetch-Site` must not name another site; a request with
/// neither passes, and the request token guards it.
pub(crate) fn is_same_origin(parts: &Parts, allowed: &[String]) -> bool {
    let headers = &parts.headers;
    if let Some(origin) = headers.get(ORIGIN) {
        let Ok(origin) = origin.to_str() else {
            return false;
        };
        if allowed.iter().any(|allowed| allowed.eq_ignore_ascii_case(origin)) {
            return true;
        }
        let Some((_, authority)) = origin.split_once("://") else {
            return false;
        };
        let host = headers
            .get(HOST)
            .and_then(|host| host.to_str().ok())
            .or_else(|| parts.uri.authority().map(|authority| authority.as_str()));
        return host.is_some_and(|host| host.eq_ignore_ascii_case(authority));
    }
    match headers.get("sec-fetch-site").map(|site| site.to_str()) {
        None => true,
        Some(Ok(site)) => site == "same-origin" || site == "none",
        Some(Err(_)) => false,
    }
}

#[cfg(test)]
mod tests {
    use http::Request;

    use super::*;

    fn parts(headers: &[(&str, &str)]) -> Parts {
        let mut request = Request::post("/counter?e=increment.click");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        request.body(()).unwrap().into_parts().0
    }

    #[test]
    fn a_request_token_belongs_to_its_session_and_secret() {
        let (secret, session) = ([1; 32], SessionId::generate());
        let token = request_token(&secret, &session);

        assert!(is_request_token(&secret, &session, &token));
        assert!(!is_request_token(&secret, &SessionId::generate(), &token));
        assert!(!is_request_token(&[2; 32], &session, &token));
        assert!(!is_request_token(&secret, &session, ""));
        assert!(!is_request_token(&secret, &session, "not base64!"));
        assert_ne!(
            session_key(&secret, &session),
            token,
            "the key is not the request token"
        );
        assert_eq!(session_key(&secret, &session), session_key(&secret, &session));
        assert_ne!(session_key(&secret, &session), session_key(&[2; 32], &session));
    }

    #[test]
    fn the_origin_must_be_the_requests_own_or_an_allowed_one() {
        let allowed = vec!["https://shop.example".to_owned()];

        assert!(is_same_origin(
            &parts(&[("host", "app.example:8080"), ("origin", "https://app.example:8080")]),
            &[]
        ));
        assert!(is_same_origin(
            &parts(&[("host", "internal:3000"), ("origin", "https://shop.example")]),
            &allowed
        ));
        assert!(!is_same_origin(
            &parts(&[("host", "app.example"), ("origin", "https://evil.example")]),
            &allowed
        ));
        assert!(!is_same_origin(
            &parts(&[("host", "app.example"), ("origin", "null")]),
            &[]
        ));
        assert!(
            !is_same_origin(&parts(&[("origin", "https://app.example")]), &[]),
            "no host to compare with"
        );
    }

    #[test]
    fn without_an_origin_the_fetch_metadata_decide() {
        assert!(is_same_origin(&parts(&[]), &[]));
        assert!(is_same_origin(&parts(&[("sec-fetch-site", "same-origin")]), &[]));
        assert!(is_same_origin(&parts(&[("sec-fetch-site", "none")]), &[]));
        assert!(!is_same_origin(&parts(&[("sec-fetch-site", "cross-site")]), &[]));
        assert!(!is_same_origin(&parts(&[("sec-fetch-site", "same-site")]), &[]));
    }
}
