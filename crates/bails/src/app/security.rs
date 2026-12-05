//! Guards against cross-site requests: the session's request token and the `Origin` check.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use http::header::{HOST, ORIGIN};
use http::request::Parts;
use sha2::Sha256;

use crate::push::{PageKey, Topic};
use crate::{InstanceId, SessionId, SessionKey};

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

/// A keyed hash of `parts` for `purpose`, cut to 16 bytes: 22 characters of URL-safe base64.
fn short_mac(secret: &[u8; 32], purpose: &str, parts: &[&str]) -> String {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(purpose.as_bytes());
    for part in parts {
        mac.update(b"\0");
        mac.update(part.as_bytes());
    }
    URL_SAFE_NO_PAD.encode(&mac.finalize().into_bytes()[..16])
}

/// The page's part of its push tokens (#13): its instance, as 16 hexadecimal digits, and `k` when its session was kept
/// in the store when the page rendered, so the connection ends once the store no longer keeps it.
fn push_page(instance: InstanceId, kept: bool) -> String {
    format!("{:016x}{}", instance.0, if kept { "k" } else { "" })
}

/// The key of the page `instance` of the session of key `session` (#13): a keyed hash of both, which names the page to
/// the application.
pub(crate) fn page_key(secret: &[u8; 32], session: &SessionKey, instance: InstanceId) -> PageKey {
    let page = push_page(instance, false);
    PageKey::new(short_mac(secret, "bails page key", &[session.as_str(), &page]))
}

/// The token of the page `instance`'s subscription to `topic` (#13), `<topic>~<page>~<mac>`, signed for the session of
/// key `session`, so a token copied to another browser subscribes nothing; `kept` when the store keeps the session.
pub(crate) fn push_token(
    secret: &[u8; 32],
    session: &SessionKey,
    instance: InstanceId,
    kept: bool,
    topic: &Topic,
) -> String {
    let page = push_page(instance, kept);
    let mac = short_mac(secret, "bails push token", &[session.as_str(), &page, topic.as_str()]);
    format!("{topic}~{page}~{mac}")
}

/// A push token's topic, page instance and whether the store kept the session, when the token is one of the session of
/// key `session`; `None` otherwise. The signatures are compared in constant time.
// The connections of the pages' pushes read it (#13).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn read_push_token(
    secret: &[u8; 32],
    session: &SessionKey,
    token: &str,
) -> Option<(Topic, InstanceId, bool)> {
    let mut parts = token.split('~');
    let (topic, page, tag) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let topic = Topic::parse(topic).ok()?;
    let (hex, kept) = match page.strip_suffix('k') {
        Some(hex) => (hex, true),
        None => (page, false),
    };
    if hex.len() != 16
        || !hex
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return None;
    }
    let instance = InstanceId(u64::from_str_radix(hex, 16).ok()?);
    let tag = URL_SAFE_NO_PAD.decode(tag).ok()?;
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(b"bails push token");
    for part in [session.as_str(), page, topic.as_str()] {
        mac.update(b"\0");
        mac.update(part.as_bytes());
    }
    mac.verify_truncated_left(&tag).ok()?;
    (tag.len() == 16).then_some((topic, instance, kept))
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
    fn a_push_token_names_its_topic_and_page_for_its_session_alone() {
        let (secret, instance) = ([1; 32], InstanceId(0x0123_4567_89ab_cdef));
        let session = SessionKey::new(session_key(&secret, &SessionId::generate()));
        let other = SessionKey::new(session_key(&secret, &SessionId::generate()));
        let topic = Topic::new("user:42/orders");

        let token = push_token(&secret, &session, instance, false, &topic);
        assert!(token.starts_with("user:42/orders~0123456789abcdef~"), "{token}");
        assert_eq!(
            read_push_token(&secret, &session, &token),
            Some((topic.clone(), instance, false))
        );
        let kept = push_token(&secret, &session, instance, true, &topic);
        assert!(kept.contains("~0123456789abcdefk~"), "{kept}");
        assert_eq!(
            read_push_token(&secret, &session, &kept),
            Some((topic.clone(), instance, true))
        );

        assert_eq!(read_push_token(&secret, &other, &token), None, "another session's");
        assert_eq!(read_push_token(&[2; 32], &session, &token), None, "another secret's");
        let forged = token.replacen("user:42/orders", "user:43/orders", 1);
        assert_eq!(read_push_token(&secret, &session, &forged), None, "another topic");
        let unkept = kept.replacen("efk~", "ef~", 1);
        assert_eq!(
            read_push_token(&secret, &session, &unkept),
            None,
            "the session's flag changed"
        );
        let mac = token.rsplit('~').next().unwrap();
        for bad in [
            "",
            "people",
            "people~0123456789abcdef",
            &format!("people~0123~{mac}"),
            &format!("{token}~x"),
            &format!("{}~", &token[..token.len() - 2]),
        ] {
            assert_eq!(read_push_token(&secret, &session, bad), None, "{bad}");
        }

        let page = page_key(&secret, &session, instance);
        assert_eq!(page.as_str().len(), 22);
        assert_eq!(page, page_key(&secret, &session, instance));
        assert_ne!(page, page_key(&secret, &other, instance));
        assert_ne!(page, page_key(&secret, &session, InstanceId(1)));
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
