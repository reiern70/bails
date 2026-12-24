//! Guards against cross-site requests: the session's request token and the `Origin` check.

use std::borrow::Cow;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use hmac::{Hmac, KeyInit, Mac};
use http::HeaderMap;
use http::header::{HOST, ORIGIN, REFERER};
use http::request::Parts;
use sha2::{Digest, Sha256};

use super::base::BasePath;
use super::routes::MountId;
use super::sealed_urls::UrlSeal;
use crate::push::{PageKey, Topic};
use crate::session::SessionCookies;
use crate::state::{cookie, random_bytes};
use crate::{ComponentPath, InstanceId, SessionId, SessionKey};

type HmacSha256 = Hmac<Sha256>;

fn mac(secret: &[u8; 32], session: &SessionId) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(b"bails request token\0");
    mac.update(session.as_str().as_bytes());
    mac
}

/// The bytes of a request token's pad, and of its tag (#210).
pub(crate) const REQUEST_PAD_LEN: usize = 16;

/// The length of a request token as an answer writes it (#210): its 32 bytes in URL-safe base64.
const REQUEST_TOKEN_LEN: usize = 43;

/// The session's request token as one answer writes it, masked with `pad` (#210): `pad`, then the tag XOR `pad`, in
/// URL-safe base64, 43 characters. The tag is the first 16 bytes of an HMAC of the session id, so the server keeps
/// nothing for it.
///
/// Each answer masks the tag with a pad of its own, drawn from the operating system's generator, so no two answers
/// write the same bytes for it, and a compressed answer that reflects what an attacker chose tells nothing of it
/// (BREACH). Every place an answer writes the token, its meta element and its forms' hidden fields, writes the same
/// masked bytes; the client sends them as they are.
pub(crate) fn masked_request_token(secret: &[u8; 32], session: &SessionId, pad: &[u8; REQUEST_PAD_LEN]) -> String {
    let tag = mac(secret, session).finalize().into_bytes();
    let mut bytes = [0; 2 * REQUEST_PAD_LEN];
    bytes[..REQUEST_PAD_LEN].copy_from_slice(pad);
    for (masked, (tag, pad)) in bytes[REQUEST_PAD_LEN..].iter_mut().zip(tag.iter().zip(pad)) {
        *masked = tag ^ pad;
    }
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Whether `token` is the session's request token as an answer wrote it, [masked](masked_request_token) with any pad
/// (#210): 43 characters of URL-safe base64, without trailing bits, of 32 bytes, whose halves XOR to the tag, which is
/// compared in constant time. Anything else is refused before the HMAC is made, as is the unmasked token of the pages
/// written before #210.
pub(crate) fn is_request_token(secret: &[u8; 32], session: &SessionId, token: &str) -> bool {
    if token.len() != REQUEST_TOKEN_LEN {
        return false;
    }
    let Ok(bytes) = URL_SAFE_NO_PAD.decode(token) else {
        return false;
    };
    let Ok(bytes) = <[u8; 2 * REQUEST_PAD_LEN]>::try_from(bytes.as_slice()) else {
        return false;
    };
    let (pad, masked) = bytes.split_at(REQUEST_PAD_LEN);
    let mut tag = [0; REQUEST_PAD_LEN];
    for (tag, (masked, pad)) in tag.iter_mut().zip(masked.iter().zip(pad)) {
        *tag = masked ^ pad;
    }
    mac(secret, session).verify_truncated_left(&tag).is_ok()
}

/// The session's key (#66): an HMAC of the session id, apart from the request token's, which names the session to
/// the application without giving it the id, the cookie's secret.
pub(crate) fn session_key(secret: &[u8; 32], session: &SessionId) -> String {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(b"bails session key\0");
    mac.update(session.as_str().as_bytes());
    URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
}

/// The key that names `user`, the application's id of a user who logged in, to the state store (#578): an HMAC of the
/// id, apart from every other MAC, so the store never keeps the id itself.
pub(crate) fn user_key(secret: &[u8; 32], user: &str) -> String {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(b"bails user key\0");
    mac.update(user.as_bytes());
    URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
}

/// The purpose of the session id's cookie's MAC (#236), apart from every other MAC's.
const SESSION_ID_PURPOSE: &[u8] = b"bails session id 1\0";

/// The length of a session id: 32 hexadecimal digits.
const SESSION_ID_LEN: usize = 32;

/// The length of the session id's cookie's MAC: 16 bytes, 22 characters of URL-safe base64.
const SESSION_ID_MAC_LEN: usize = 22;

fn session_id_mac(secret: &[u8; 32], id: &str, kept: bool) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(SESSION_ID_PURPOSE);
    mac.update(id.as_bytes());
    mac.update(if kept { b".k" } else { b".n" });
    mac
}

/// The value of the session id's cookie (#236): `<id>.<k|n>.<mac>`, the id, `k` when the store keeps a record of the
/// session, and an HMAC of both with the application's secret, cut to 16 bytes, so the server adopts no id it did not
/// give, and a browser cannot claim a record the store never kept.
pub(crate) fn session_id_cookie(secret: &[u8; 32], session: &SessionId, kept: bool) -> String {
    let tag = session_id_mac(secret, session.as_str(), kept).finalize().into_bytes();
    format!(
        "{}.{}.{}",
        session.as_str(),
        if kept { 'k' } else { 'n' },
        URL_SAFE_NO_PAD.encode(&tag[..16])
    )
}

/// A session id's cookie's value read (#236): the id, whether the store kept a record of it, and the position among
/// `secrets` of the one that signed it, 0 for the current one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SentId {
    pub(crate) id: SessionId,
    pub(crate) kept: bool,
    pub(crate) key: usize,
}

/// The session id the cookie's `value` holds, when one of `secrets`, the current one first, signed it; `None` for any
/// value of another form: another number of parts, an id that is not 32 lowercase hexadecimal digits, a flag that is
/// not `k` or `n`, a MAC that is not 22 characters of URL-safe base64, or one no secret made.
pub(crate) fn read_session_id_cookie(secrets: &[[u8; 32]], value: &str) -> Option<SentId> {
    let mut parts = value.split('.');
    let (Some(id), Some(flag), Some(tag), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
        return None;
    };
    let well_formed = id.len() == SESSION_ID_LEN && id.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    let kept = match flag {
        "k" => true,
        "n" => false,
        _ => return None,
    };
    if !well_formed || tag.len() != SESSION_ID_MAC_LEN {
        return None;
    }
    let tag = URL_SAFE_NO_PAD.decode(tag).ok()?;
    let key = secrets
        .iter()
        .position(|secret| session_id_mac(secret, id, kept).verify_truncated_left(&tag).is_ok())?;
    Some(SentId {
        id: SessionId::new(id),
        kept,
        key,
    })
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

/// The most bytes the parameters' part of a push token takes (#297): a page whose parameters write a longer one gets
/// no push token.
pub(crate) const MAX_PUSH_PARAMS: usize = 2048;

/// The parameters' part of a page's push tokens (#297), as [`params_part`] writes it; `None` when that is longer than
/// [`MAX_PUSH_PARAMS`].
pub(crate) fn push_params(params: Option<&str>) -> Option<String> {
    Some(params_part(params)).filter(|part| part.len() <= MAX_PUSH_PARAMS)
}

/// The parameters' part of a page's tokens: `n` when the page gives none for its state, otherwise `p` and `params`, the
/// URL-encoded pairs of those it gives, in URL-safe base64.
pub(crate) fn params_part(params: Option<&str>) -> String {
    match params {
        None => "n".to_owned(),
        Some(params) => format!("p{}", URL_SAFE_NO_PAD.encode(params)),
    }
}

/// The parameters a token's part holds, sealed or not: `Some(None)` when the page gave none.
fn read_params_part(secret: &[u8; 32], part: &str) -> Option<Option<String>> {
    Some(match part.split_at_checked(1)? {
        ("n", "") => None,
        ("p", encoded) => Some(String::from_utf8(URL_SAFE_NO_PAD.decode(encoded).ok()?).ok()?),
        ("x", sealed) => Some(UrlSeal::new(&[*secret]).open(PUSH_PARAMS_PURPOSE, sealed)?),
        _ => return None,
    })
}

/// What the parameters of a push token are sealed for (#1145), for a page whose URLs are.
pub(crate) const PUSH_PARAMS_PURPOSE: &str = "bails push params 1";

/// The parameters' part of the push tokens of a page whose URLs are sealed (#1145): `x` and `sealed`; `None` when that
/// is longer than [`MAX_PUSH_PARAMS`].
pub(crate) fn sealed_push_params(sealed: &str) -> Option<String> {
    (sealed.len() < MAX_PUSH_PARAMS).then(|| format!("x{sealed}"))
}

/// What the key of the pages' public ids (#180) is derived for, apart from every other MAC's.
const TAB_PAGE_ID_PURPOSE: &[u8] = b"bails tab page id 1\0";

/// The page `instance`'s public id (#180), which the client keeps in the tab's `sessionStorage` and tells the other tabs:
/// a keyed hash of the session's key and the instance, cut to 16 bytes, 22 characters of URL-safe base64. Its key is
/// derived from the application's secret for this purpose alone, so the id is no oracle for the tokens and keys made
/// with the secret; it stays the same over the instance's versions, and tells nothing of the instance, the session or
/// the state.
pub(crate) fn tab_page_id(secret: &[u8; 32], session: &SessionKey, instance: InstanceId) -> String {
    let mut key = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    key.update(TAB_PAGE_ID_PURPOSE);
    let key = key.finalize().into_bytes();
    let mut mac = HmacSha256::new_from_slice(&key).expect("HMAC takes keys of any length");
    let page = push_page(instance, false);
    for part in [session.as_str(), &page] {
        mac.update(&(part.len() as u64).to_be_bytes());
        mac.update(part.as_bytes());
    }
    URL_SAFE_NO_PAD.encode(&mac.finalize().into_bytes()[..16])
}

/// The token of the page `instance`'s subscription to `topic` (#13), `<topic>~<page>~<mount>~<params>~<mac>`, signed
/// for the session of key `session`, so a token copied to another browser subscribes nothing; `kept` when the store
/// keeps the session. `<mount>` names the page's mount, as 16 hexadecimal digits, and `<params>`, which
/// [`push_params`] wrote, the parameters the page gave for the state it rendered (#297): which page the connection is
/// for, and with which parameters the page's access and the access rule are asked about it.
pub(crate) fn push_token(
    secret: &[u8; 32],
    session: &SessionKey,
    instance: InstanceId,
    kept: bool,
    mount: MountId,
    params: &str,
    topic: &Topic,
) -> String {
    let page = push_page(instance, kept);
    let mount = format!("{:016x}", mount.0);
    let mac = short_mac(
        secret,
        "bails push token",
        &[session.as_str(), &page, &mount, params, topic.as_str()],
    );
    format!("{topic}~{page}~{mount}~{params}~{mac}")
}

/// The bytes of the nonce an answer makes its links' keys with (#210).
pub(crate) const LINK_NONCE_LEN: usize = 6;

/// The length of the nonce of a link's key in URL-safe base64.
const LINK_NONCE_CHARS: usize = 8;

/// The bytes of the MAC of a link's key (#325): 64 bits, which only requests to the server can guess at, in a page whose
/// gzipped bytes are mostly these.
const LINK_TAG_LEN: usize = 8;

/// The length of a link's key as its URL writes it (#210): its nonce, 8 characters, then its MAC, 11.
const LINK_KEY_LEN: usize = LINK_NONCE_CHARS + 11;

/// The keys of the links of the page `instance` of the session of key `session` (#131).
///
/// A link's key lets a `GET` without the client send its event's target, `<path>.<event>`, to a version of the page.
/// It is the nonce of the answer that wrote it, 6 random bytes as 8 characters of URL-safe base64, then the first 8
/// bytes of an HMAC, keyed with the application's secret, of `bails link key 2\0`, then the session's key, the page
/// instance, as 16 hexadecimal digits, the nonce and the target, each framed with its length as 8 bytes, big-endian, so
/// no two inputs read alike, as 11 characters of URL-safe base64: 19 characters in all. It names one event of one page,
/// and is worth nothing to another session or page. It does not name the version, which the URL's `s` does, so the
/// client keeps a link's URL at the page's version by changing `s` alone; it is checked with the nonce it carries, not
/// with anything of `s`.
///
/// Each answer, a page or an Ajax answer, draws a nonce of its own from the operating system's generator for the keys of
/// the links it writes (#210), so two answers never write the same key for a link, and a compressed answer that
/// reflects what an attacker chose tells nothing of the keys (BREACH). The nonce is the same in all the links of one
/// answer, where it compresses to almost nothing; a key made with any nonce is good for its link.
///
/// What the keys of a page share, the HMAC's key schedule, the marker, the session's key and the instance, is fed to
/// the HMAC once, when the page renders its first link (#168), and the answer's nonce once after them
/// ([`AnswerLinkKeys`]); each key clones that state and feeds it its target alone. The state lives as long as the
/// render or the check of a link that made it, within the request: never in the page's state, the session or a store,
/// and never in `Debug` output, which it has none of.
pub(crate) struct LinkKeys {
    /// The HMAC, fed everything but the nonce and the target.
    mac: HmacSha256,
}

impl LinkKeys {
    pub(crate) fn new(secret: &[u8; 32], session: &SessionKey, instance: InstanceId) -> Self {
        let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
        mac.update(b"bails link key 2\0");
        for part in [session.as_str().as_bytes(), push_page(instance, false).as_bytes()] {
            frame(&mut mac, part);
        }
        Self { mac }
    }

    /// The keys of the links of an answer whose nonce is `nonce`.
    pub(crate) fn of_answer(&self, nonce: &[u8; LINK_NONCE_LEN]) -> AnswerLinkKeys {
        let mut written = String::with_capacity(LINK_NONCE_CHARS);
        URL_SAFE_NO_PAD.encode_string(nonce, &mut written);
        AnswerLinkKeys {
            mac: self.nonce_mac(nonce),
            nonce: written,
        }
    }

    /// The HMAC fed the nonce `nonce` after the rest.
    fn nonce_mac(&self, nonce: &[u8]) -> HmacSha256 {
        let mut mac = self.mac.clone();
        frame(&mut mac, nonce);
        mac
    }

    /// Whether `key` is a key of `target`, `<path>.<event>`, with the nonce it carries: 19 characters of URL-safe
    /// base64 without trailing bits, 6 bytes of nonce and 8 of MAC, which is compared in constant time. Anything else
    /// is refused before the HMAC is made, as are the keys of the pages written before #325, of another length.
    pub(crate) fn is_key(&self, target: &str, key: &str) -> bool {
        if key.len() != LINK_KEY_LEN {
            return false;
        }
        let (nonce, tag) = key.as_bytes().split_at(LINK_NONCE_CHARS);
        let (Ok(nonce), Ok(tag)) = (URL_SAFE_NO_PAD.decode(nonce), URL_SAFE_NO_PAD.decode(tag)) else {
            return false;
        };
        if nonce.len() != LINK_NONCE_LEN || tag.len() != LINK_TAG_LEN {
            return false;
        }
        target_mac(self.nonce_mac(&nonce), &[target])
            .verify_truncated_left(&tag)
            .is_ok()
    }
}

/// The keys of the links of one answer of a page (#210): the [`LinkKeys`] of the page, with the answer's nonce.
pub(crate) struct AnswerLinkKeys {
    /// The HMAC, fed everything but the target.
    mac: HmacSha256,
    /// The nonce, as the keys write it.
    nonce: String,
}

impl AnswerLinkKeys {
    /// Writes the key of the event `event` of the component at `path`, of target `<path>.<event>`, at the end of
    /// `out`: the answer's nonce, then the MAC.
    pub(crate) fn write_key(&self, path: &str, event: &str, out: &mut String) {
        out.push_str(&self.nonce);
        let mac = target_mac(self.mac.clone(), &[path, ".", event])
            .finalize()
            .into_bytes();
        URL_SAFE_NO_PAD.encode_string(&mac[..LINK_TAG_LEN], out);
    }
}

/// Feeds `part` to `mac`, framed with its length as 8 bytes, big-endian.
fn frame(mac: &mut HmacSha256, part: &[u8]) {
    mac.update(&(part.len() as u64).to_be_bytes());
    mac.update(part);
}

/// `mac` fed the target made of `parts`, framed as one part: the length of all of them, then each.
fn target_mac(mut mac: HmacSha256, parts: &[&str]) -> HmacSha256 {
    let len: usize = parts.iter().map(|part| part.len()).sum();
    mac.update(&(len as u64).to_be_bytes());
    for part in parts {
        mac.update(part.as_bytes());
    }
    mac
}

/// What separates a page's state token from its render (#176) in the state token of its events:
/// `<state token>~<render>`. A state token never holds it: a store's is `<instance>.<version>`, and a sealed one is
/// URL-safe base64.
pub(crate) const RENDER_SEPARATOR: char = '~';

/// The keys of the renders of the session of key `session` (#176).
///
/// Each render of a page, the whole page or the components an Ajax answer re-renders, has a random 64-bit id, which
/// the state token of its events carries after the version's: `<state token>~<render>`, where `<render>` is the id, 8
/// bytes, big-endian, then the first 16 bytes of an HMAC, keyed with the application's secret, of `bails render\0`,
/// then the session's key, the state token and the id, the first two framed with their length as 8 bytes, big-endian,
/// so no two inputs read alike; as 32 characters of URL-safe base64. The server spends the render at the first event
/// that brings it, so a page's render counts once; the MAC keeps anyone from making a render of their own, to run an
/// event again under a new one. It names no event, which a link's key does (#131), and no page instance, which the
/// state token does.
///
/// As [`LinkKeys`] do, the keys feed what they share, the HMAC's key schedule, the marker and the session's key, once,
/// and clone that state for each render. They live within the request.
pub(crate) struct RenderKeys {
    /// The HMAC, fed the marker and the session's key.
    mac: HmacSha256,
}

impl RenderKeys {
    pub(crate) fn new(secret: &[u8; 32], session: &SessionKey) -> Self {
        let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
        mac.update(b"bails render\0");
        mac.update(&(session.as_str().len() as u64).to_be_bytes());
        mac.update(session.as_str().as_bytes());
        Self { mac }
    }

    /// The HMAC of the render `id` of the version of token `token`.
    fn render_mac(&self, token: &str, id: u64) -> HmacSha256 {
        let mut mac = self.mac.clone();
        mac.update(&(token.len() as u64).to_be_bytes());
        mac.update(token.as_bytes());
        mac.update(&id.to_be_bytes());
        mac
    }

    /// The instance of the page started again for an event of the render `id` of the version of token `token`, which is
    /// gone (#1126): the same for each request that brings the two.
    pub(crate) fn restarted(&self, token: &str, id: u64) -> InstanceId {
        let mut mac = self.render_mac(token, id);
        mac.update(b"restarted");
        let bytes = mac.finalize().into_bytes();
        InstanceId(u64::from_be_bytes(bytes[..8].try_into().expect("8 bytes")))
    }

    /// The state token of the events of the render `id` of the version of token `token`: `<token>~<render>`.
    pub(crate) fn event_token(&self, token: &str, id: u64) -> String {
        let mut bytes = [0; 24];
        bytes[..8].copy_from_slice(&id.to_be_bytes());
        bytes[8..].copy_from_slice(&self.render_mac(token, id).finalize().into_bytes()[..16]);
        let mut out = String::with_capacity(token.len() + 33);
        out.push_str(token);
        out.push(RENDER_SEPARATOR);
        URL_SAFE_NO_PAD.encode_string(bytes, &mut out);
        out
    }

    /// The state token and the render's id that the state token of an event, `event_token`, carries; `None` when it
    /// carries no render, or one whose MAC, compared in constant time, is not the session's for that token.
    pub(crate) fn open<'t>(&self, event_token: &'t str) -> Option<(&'t str, u64)> {
        let (token, render) = event_token.rsplit_once(RENDER_SEPARATOR)?;
        if render.len() != 32 {
            return None;
        }
        let bytes = URL_SAFE_NO_PAD.decode(render).ok()?;
        let id = u64::from_be_bytes(bytes.get(..8)?.try_into().ok()?);
        self.render_mac(token, id)
            .verify_truncated_left(bytes.get(8..)?)
            .is_ok()
            .then_some((token, id))
    }
}

/// What the state token of a page that takes events without a session (#1611) starts with.
const STATELESS_MARK: &str = "stateless.";

/// The most bytes the parameters' part of such a token takes: a longer one fails the render.
pub(crate) const MAX_STATELESS_PARAMS: usize = 8 * 1024;

/// What the state token of a page that takes events without a session names (#1611).
pub(crate) struct StatelessToken {
    pub(crate) instance: InstanceId,
    /// The render's id, which tells when it was made too.
    pub(crate) render: u64,
    /// The parameters, URL-encoded, the page gave for its state; `None` for those of the request's URL.
    pub(crate) params: Option<String>,
}

fn stateless_mac(secret: &[u8; 32], mount: MountId, id: &[u8], params: &str) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(b"bails stateless event 1\0");
    mac.update(&mount.0.to_be_bytes());
    for part in [id, params.as_bytes()] {
        frame(&mut mac, part);
    }
    mac
}

/// The state token of the render `render` of the page `instance`, mounted at `mount`, which takes events without a
/// session (#1611): `stateless.<id>.<params>`, the id the instance, the render and 16 bytes of an HMAC of all of it, as
/// URL-safe base64, and `params` as [`params_part`] writes them. It is signed for the page, not for a browser: anyone
/// gets one with a visit, so [`is_own_page`] keeps other sites from sending it.
pub(crate) fn stateless_token(
    secret: &[u8; 32],
    mount: MountId,
    instance: InstanceId,
    render: u64,
    params: &str,
) -> String {
    let mut id = [0; 32];
    id[..8].copy_from_slice(&instance.0.to_be_bytes());
    id[8..16].copy_from_slice(&render.to_be_bytes());
    let tag = stateless_mac(secret, mount, &id[..16], params).finalize().into_bytes();
    id[16..].copy_from_slice(&tag[..16]);
    format!("{STATELESS_MARK}{}.{params}", URL_SAFE_NO_PAD.encode(id))
}

/// Whether `token` has the form of a [`stateless_token`], whoever made it.
pub(crate) fn is_stateless_token(token: &str) -> bool {
    token.starts_with(STATELESS_MARK)
}

/// What `token` names, when it is a [`stateless_token`] of the page mounted at `mount`, compared in constant time.
pub(crate) fn read_stateless_token(secret: &[u8; 32], mount: MountId, token: &str) -> Option<StatelessToken> {
    let (id, params) = token.strip_prefix(STATELESS_MARK)?.split_once('.')?;
    let id: [u8; 32] = URL_SAFE_NO_PAD.decode(id).ok()?.try_into().ok()?;
    let (id, tag) = id.split_at(16);
    stateless_mac(secret, mount, id, params)
        .verify_truncated_left(tag)
        .ok()?;
    let (instance, render) = id.split_at(8);
    Some(StatelessToken {
        instance: InstanceId(u64::from_be_bytes(instance.try_into().ok()?)),
        render: u64::from_be_bytes(render.try_into().ok()?),
        params: read_params_part(secret, params)?,
    })
}

/// The state token without the render that the state token of an event carries (#176): what a request that spends
/// no render, a resource's or a page's shown again, loads.
pub(crate) fn without_render(token: &str) -> &str {
    token.split_once(RENDER_SEPARATOR).map_or(token, |(token, _)| token)
}

/// The MAC of a file field's grant (#177): over the session's key, the page instance, as 16 hexadecimal digits, the
/// name of the field's control and its limits, each framed with its length, so no two inputs read alike.
fn file_grant_mac(
    secret: &[u8; 32],
    session: &SessionKey,
    instance: InstanceId,
    control: &str,
    limits: &str,
) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(b"bails file grant\0");
    let page = push_page(instance, false);
    for part in [session.as_str(), &page, control, limits] {
        mac.update(&(part.len() as u64).to_be_bytes());
        mac.update(part.as_bytes());
    }
    mac
}

/// The grant of the file field whose control is named `control` on the page `instance` of the session of key
/// `session` (#177): `<limits>.<instance>.<mac>`, the limits as the field writes them, the instance in 16 hexadecimal
/// digits, and 16 bytes of an HMAC as 22 characters of URL-safe base64. Another session, page, field or limits make
/// it worth nothing.
pub(crate) fn file_grant(
    secret: &[u8; 32],
    session: &SessionKey,
    instance: InstanceId,
    control: &str,
    limits: &str,
) -> String {
    let tag = file_grant_mac(secret, session, instance, control, limits)
        .finalize()
        .into_bytes();
    format!("{limits}.{:016x}.{}", instance.0, URL_SAFE_NO_PAD.encode(&tag[..16]))
}

/// The page instance and the limits `grant` names, when it is the [`file_grant`] of the field whose control is named
/// `control` in the session of key `session`, compared in constant time; `None` otherwise.
pub(crate) fn open_file_grant<'g>(
    secret: &[u8; 32],
    session: &SessionKey,
    control: &str,
    grant: &'g str,
) -> Option<(InstanceId, &'g str)> {
    let mut parts = grant.rsplitn(3, '.');
    let (tag, page, limits) = (parts.next()?, parts.next()?, parts.next()?);
    if page.len() != 16 || !page.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let instance = InstanceId(u64::from_str_radix(page, 16).ok()?);
    let tag = URL_SAFE_NO_PAD.decode(tag).ok()?;
    let valid = tag.len() == 16
        && file_grant_mac(secret, session, instance, control, limits)
            .verify_truncated_left(&tag)
            .is_ok();
    valid.then_some((instance, limits))
}

/// The MAC of a form's grant (#1584): over the session's key, the page's mount, the form's path and its limits, each
/// framed with its length.
fn form_grant_mac(secret: &[u8; 32], session: &SessionKey, mount: MountId, form: &str, limits: &str) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(b"bails form grant\0");
    let mount = format!("{:016x}", mount.0);
    for part in [session.as_str(), &mount, form, limits] {
        mac.update(&(part.len() as u64).to_be_bytes());
        mac.update(part.as_bytes());
    }
    mac
}

/// The grant of the events of the form at `form`, of the page mounted at `mount`, for the session of key `session`
/// (#1584): `<depth>.<limits>.<mac>`, the depth of the form's path, the limits as the form writes them, and 16 bytes of
/// an HMAC as 22 characters of URL-safe base64.
pub(crate) fn form_grant(secret: &[u8; 32], session: &SessionKey, mount: MountId, form: &str, limits: &str) -> String {
    let tag = form_grant_mac(secret, session, mount, form, limits)
        .finalize()
        .into_bytes();
    let depth = form.split(ComponentPath::SEPARATOR).count();
    format!("{depth}.{limits}.{}", URL_SAFE_NO_PAD.encode(&tag[..16]))
}

/// The limits `grant` names, when it is the [`form_grant`] of the form at or around `target` in the page mounted at
/// `mount`, for the session of key `session`, compared in constant time; `None` otherwise.
pub(crate) fn open_form_grant<'g>(
    secret: &[u8; 32],
    session: &SessionKey,
    mount: MountId,
    target: &ComponentPath,
    grant: &'g str,
) -> Option<&'g str> {
    let mut parts = grant.splitn(3, '.');
    let (depth, limits, tag) = (parts.next()?, parts.next()?, parts.next()?);
    let depth = depth
        .parse()
        .ok()
        .filter(|depth| (1..=target.depth()).contains(depth))?;
    let tag = URL_SAFE_NO_PAD.decode(tag).ok()?;
    let valid = tag.len() == 16
        && form_grant_mac(secret, session, mount, target.prefix(depth), limits)
            .verify_truncated_left(&tag)
            .is_ok();
    valid.then_some(limits)
}

/// The key a download's ticket is sealed with (#179): the application's secret's, for this purpose alone.
fn ticket_key(secret: &[u8; 32]) -> ChaCha20Poly1305 {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(b"bails download key");
    ChaCha20Poly1305::new_from_slice(&mac.finalize().into_bytes()).expect("the key has 32 bytes")
}

/// The associated data of a download's ticket (#179): its purpose and the key of the session it is for, framed with
/// its length, as a link's key frames its parts.
fn ticket_aad(session: &SessionKey) -> Vec<u8> {
    let mut aad = Vec::with_capacity(TICKET_PURPOSE.len() + 8 + session.as_str().len());
    aad.extend_from_slice(TICKET_PURPOSE);
    aad.extend_from_slice(&(session.as_str().len() as u64).to_be_bytes());
    aad.extend_from_slice(session.as_str().as_bytes());
    aad
}

const TICKET_PURPOSE: &[u8] = b"bails download ticket 1\0";

/// A download's ticket (#179): `payload` sealed with ChaCha20-Poly1305 for the session of key `session`, in URL-safe
/// base64, so it is read and changed by no one, and opened by no other session.
pub(crate) fn seal_ticket(secret: &[u8; 32], session: &SessionKey, payload: &[u8]) -> String {
    let nonce: [u8; 12] = random_bytes();
    let sealed = ticket_key(secret)
        .encrypt(
            &Nonce::from(nonce),
            Payload {
                msg: payload,
                aad: &ticket_aad(session),
            },
        )
        .expect("encryption in memory does not fail");
    let mut blob = nonce.to_vec();
    blob.extend_from_slice(&sealed);
    URL_SAFE_NO_PAD.encode(blob)
}

/// What the download's ticket `ticket` holds, when it was sealed with `secret` for the session of key `session` and
/// was not changed; `None` otherwise. The tag is checked in constant time.
pub(crate) fn open_ticket(secret: &[u8; 32], session: &SessionKey, ticket: &str) -> Option<Vec<u8>> {
    let blob = URL_SAFE_NO_PAD.decode(ticket).ok()?;
    if blob.len() < 12 {
        return None;
    }
    let (nonce, sealed) = blob.split_at(12);
    let nonce: [u8; 12] = nonce.try_into().ok()?;
    ticket_key(secret)
        .decrypt(
            &Nonce::from(nonce),
            Payload {
                msg: sealed,
                aad: &ticket_aad(session),
            },
        )
        .ok()
}

/// The associated data of a failed Ajax request's error (#1138).
const ERROR_AAD: &[u8] = b"bails ajax error 2";

fn error_key(secret: &[u8; 32]) -> ChaCha20Poly1305 {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(b"bails ajax error key");
    ChaCha20Poly1305::new_from_slice(&mac.finalize().into_bytes()).expect("the key has 32 bytes")
}

/// The error `payload` of a failed Ajax request (#1138), sealed for the URL of its page, in URL-safe base64.
pub(crate) fn seal_error(secret: &[u8; 32], payload: &[u8]) -> String {
    let nonce: [u8; 12] = random_bytes();
    let payload = Payload {
        msg: payload,
        aad: ERROR_AAD,
    };
    let sealed = error_key(secret)
        .encrypt(&Nonce::from(nonce), payload)
        .expect("encryption in memory does not fail");
    URL_SAFE_NO_PAD.encode([&nonce[..], &sealed].concat())
}

/// What [`seal_error`] sealed with `secret`; `None` when it was not, or was changed.
pub(crate) fn open_error(secret: &[u8; 32], sealed: &str) -> Option<Vec<u8>> {
    let blob = URL_SAFE_NO_PAD.decode(sealed).ok()?;
    let (nonce, sealed) = blob.split_at_checked(12)?;
    let nonce: [u8; 12] = nonce.try_into().ok()?;
    let payload = Payload {
        msg: sealed,
        aad: ERROR_AAD,
    };
    error_key(secret).decrypt(&Nonce::from(nonce), payload).ok()
}

/// Whether `a` and `b` are the same bytes, compared in constant time for bytes of the same length.
pub(crate) fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |differ, (a, b)| differ | (a ^ b)) == 0
}

/// The longest destination a session remembers (#270), in bytes: a longer URL is not remembered.
pub(crate) const DESTINATION_LIMIT: usize = 2048;

/// Whether `url` may be a destination the browser goes on to (#270): a path of the application's own, with its query,
/// that no browser takes for another site's, nor for a header of its own once it is a `Location`. Checked when the
/// destination is remembered, and again when it is followed.
///
/// It starts with one `/`, not `//` nor `/\`, which a browser takes for another host; it holds no backslash, which a
/// browser takes for a `/`, nor anything but the printable ASCII a request's path and query are made of: no space and
/// no control character, so no CR or LF; nor such a character percent-encoded, `%0d`, `%0a` or `%00`, nor a start of
/// `/%2f` or `/%5c`, which a proxy that decodes the path would take for another host. It is at most
/// [`DESTINATION_LIMIT`] bytes long.
pub(crate) fn is_local_destination(url: &str) -> bool {
    let bytes = url.as_bytes();
    if bytes.is_empty() || bytes.len() > DESTINATION_LIMIT || bytes[0] != b'/' {
        return false;
    }
    if matches!(bytes.get(1), Some(b'/' | b'\\')) {
        return false;
    }
    if !bytes.iter().all(|byte| byte.is_ascii_graphic() && *byte != b'\\') {
        return false;
    }
    let start = url.get(..4).map(str::to_ascii_lowercase);
    if matches!(start.as_deref(), Some("/%2f" | "/%5c")) {
        return false;
    }
    // A control character, percent-encoded.
    !bytes.windows(3).any(|window| {
        window[0] == b'%'
            && std::str::from_utf8(&window[1..])
                .ok()
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
                .is_some_and(|byte| byte < 0x20 || byte == 0x7f)
    })
}

/// Whether `url` may be a destination of an application under `base` (#199), or of one without a base path for
/// `None`: one [`is_local_destination`] allows, below the base path, so an intercept never sends the browser on to
/// another application of the site, as `/shopping` is for `/shop`.
pub(crate) fn is_destination_under(url: &str, base: Option<&BasePath>) -> bool {
    is_local_destination(url) && base.is_none_or(|base| base.contains(url))
}

/// The path of `url`, a path with its query: without the query.
pub(crate) fn path_of(url: &str) -> &str {
    url.split_once('?').map_or(url, |(path, _)| path)
}

/// `page`, the URL of a page without Bails' own parameters, as the destination of an intercept to `intercept` (#270);
/// nothing when it is the intercept's own page, which would send the browser back to itself.
pub(crate) fn destination(page: &str, intercept: &str) -> Option<String> {
    (path_of(page) != path_of(intercept)).then(|| page.to_owned())
}

/// Whether the request is a browser's prefetch or prerender of a URL, not a user's visit (#131): `Sec-Purpose` (or the
/// older `Purpose`, `X-Purpose` and `X-Moz`) names a prefetch or a preview. A link's event never runs for one.
pub(crate) fn is_prefetch(parts: &Parts) -> bool {
    ["sec-purpose", "purpose", "x-purpose", "x-moz"].iter().any(|name| {
        parts.headers.get_all(*name).iter().any(|value| {
            value.to_str().is_ok_and(|value| {
                let value = value.to_ascii_lowercase();
                value.contains("prefetch") || value.contains("prerender") || value.contains("preview")
            })
        })
    })
}

/// What a push token names (#13, #297).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PushToken {
    pub(crate) topic: Topic,
    /// The page instance.
    pub(crate) instance: InstanceId,
    /// Whether the store kept the session when the page rendered.
    pub(crate) kept: bool,
    /// The page's mount (#297).
    pub(crate) mount: MountId,
    /// The URL-encoded parameters the page gave for the state it rendered, `None` when it gave none (#297).
    pub(crate) params: Option<String>,
}

/// Whether `hex` is 16 lowercase hexadecimal digits.
fn is_hex16(hex: &str) -> bool {
    hex.len() == 16
        && hex
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

/// The push `token` of a connection's query written whole: a short one, `<topic>~<mac>`, takes the page, mount and
/// parameters of `last`, the whole token before it (#1013); `None` when there is none. What it makes proves nothing
/// until [`read_push_token`] checks its signature.
pub(crate) fn whole_push_token<'t>(token: &'t str, last: Option<&str>) -> Option<Cow<'t, str>> {
    let Some((topic, mac)) = token.split_once('~').filter(|(_, mac)| !mac.contains('~')) else {
        return Some(Cow::Borrowed(token));
    };
    let (_, rest) = last?.split_once('~')?;
    let (page, _) = rest.rsplit_once('~')?;
    Some(Cow::Owned(format!("{topic}~{page}~{mac}")))
}

/// What a push token names, when it is one of the session of key `session`; `None` otherwise, as for a token of
/// another session, secret or format. The signatures are compared in constant time.
pub(crate) fn read_push_token(secret: &[u8; 32], session: &SessionKey, token: &str) -> Option<PushToken> {
    let mut parts = token.split('~');
    let (topic, page, mount, params, tag) = (
        parts.next()?,
        parts.next()?,
        parts.next()?,
        parts.next()?,
        parts.next()?,
    );
    if parts.next().is_some() || params.len() > MAX_PUSH_PARAMS {
        return None;
    }
    let topic = Topic::parse(topic).ok()?;
    let (hex, kept) = match page.strip_suffix('k') {
        Some(hex) => (hex, true),
        None => (page, false),
    };
    if !is_hex16(hex) || !is_hex16(mount) {
        return None;
    }
    let instance = InstanceId(u64::from_str_radix(hex, 16).ok()?);
    let mount_id = MountId(u64::from_str_radix(mount, 16).ok()?);
    let tag = URL_SAFE_NO_PAD.decode(tag).ok()?;
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(b"bails push token");
    for part in [session.as_str(), page, mount, params, topic.as_str()] {
        mac.update(b"\0");
        mac.update(part.as_bytes());
    }
    mac.verify_truncated_left(&tag).ok()?;
    if tag.len() != 16 {
        return None;
    }
    let params = read_params_part(secret, params)?;
    Some(PushToken {
        topic,
        instance,
        kept,
        mount: mount_id,
        params,
    })
}

/// The keyed hash of a page's push mark (#139): of the session's key, the page instance and the mark, each framed by
/// its length.
fn mark_mac(secret: &[u8; 32], session: &SessionKey, instance: InstanceId, mark: &str) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(b"bails push mark");
    let page = push_page(instance, false);
    for part in [session.as_str(), &page, mark] {
        mac.update(&(part.len() as u64).to_be_bytes());
        mac.update(part.as_bytes());
    }
    mac
}

/// The page `instance`'s push mark (#139), `<mark>~<mac>`: where this server's pushes stood when the page began to
/// render, signed for the session of key `session` and the page, so a mark copied to another page or browser catches
/// up nothing.
pub(crate) fn push_mark(secret: &[u8; 32], session: &SessionKey, instance: InstanceId, mark: &str) -> String {
    let tag = mark_mac(secret, session, instance, mark).finalize().into_bytes();
    format!("{mark}~{}", URL_SAFE_NO_PAD.encode(&tag[..16]))
}

/// The mark of a page's push mark, when it is one of the page `instance` of the session of key `session`; `None`
/// otherwise. The signature is compared in constant time.
pub(crate) fn read_push_mark<'a>(
    secret: &[u8; 32],
    session: &SessionKey,
    instance: InstanceId,
    signed: &'a str,
) -> Option<&'a str> {
    let (mark, tag) = signed.rsplit_once('~')?;
    let tag = URL_SAFE_NO_PAD.decode(tag).ok()?;
    if tag.len() != 16 {
        return None;
    }
    mark_mac(secret, session, instance, mark)
        .verify_truncated_left(&tag)
        .ok()?;
    Some(mark)
}

/// How long the cookies an event's answer set over a socket (#14) stay good to set: the page sets them at once.
const COOKIES_TTL: Duration = Duration::from_secs(30);

/// What the cookies the answer to an event over a socket set (#14) are sealed for: the browser's cookies of the session
/// when the event went, its id's and its data's, hashed, so the sealed cookies set nothing in another browser, nor in
/// this one once its session or its data changed. Of the id's cookie only the id counts, not whether it says the store
/// keeps the session (#236), which an answer by Ajax may have changed while the socket's view of it had not.
pub(crate) fn cookie_binding(headers: &HeaderMap, names: &SessionCookies) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(b"bails cookie binding");
    for (name, id) in [(names.id(), true), (names.data(), false)] {
        let value = cookie(headers, name).unwrap_or_default();
        let value = if id {
            value.split('.').next().unwrap_or_default()
        } else {
            value
        };
        hash.update(b"\0");
        hash.update(value.as_bytes());
    }
    hash.finalize().into()
}

/// The key the cookies are sealed with: the application's secret's, for this purpose alone.
fn cookie_key(secret: &[u8; 32]) -> ChaCha20Poly1305 {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(b"bails cookie key");
    ChaCha20Poly1305::new_from_slice(&mac.finalize().into_bytes()).expect("the key has 32 bytes")
}

/// The `Set-Cookie` headers `cookies`, sealed for the browser whose cookies make `binding`, for [`COOKIES_TTL`]:
/// encrypted, so the page's scripts cannot read the session's id in them.
pub(crate) fn seal_cookies(secret: &[u8; 32], binding: &[u8; 32], cookies: &[String]) -> String {
    seal_cookies_at(secret, binding, cookies, now_millis())
}

fn seal_cookies_at(secret: &[u8; 32], binding: &[u8; 32], cookies: &[String], now: u64) -> String {
    let expires = now.saturating_add(u64::try_from(COOKIES_TTL.as_millis()).unwrap_or(u64::MAX));
    let mut payload = Vec::new();
    payload.extend_from_slice(&expires.to_le_bytes());
    payload.extend_from_slice(binding);
    payload.extend_from_slice(cookies.join("\n").as_bytes());
    let nonce: [u8; 12] = random_bytes();
    let sealed = cookie_key(secret)
        .encrypt(
            &Nonce::from(nonce),
            Payload {
                msg: &payload,
                aad: COOKIES_AAD,
            },
        )
        .expect("encryption in memory does not fail");
    let mut blob = nonce.to_vec();
    blob.extend_from_slice(&sealed);
    URL_SAFE_NO_PAD.encode(blob)
}

const COOKIES_AAD: &[u8] = b"bails cookies 1";

/// The `Set-Cookie` headers `sealed` holds, when it was sealed with `secret` for the browser whose cookies make
/// `binding`, and has not expired; `None` otherwise.
pub(crate) fn open_cookies(secret: &[u8; 32], binding: &[u8; 32], sealed: &str) -> Option<Vec<String>> {
    open_cookies_at(secret, binding, sealed, now_millis())
}

fn open_cookies_at(secret: &[u8; 32], binding: &[u8; 32], sealed: &str, now: u64) -> Option<Vec<String>> {
    let blob = URL_SAFE_NO_PAD.decode(sealed).ok()?;
    if blob.len() < 12 {
        return None;
    }
    let (nonce, sealed) = blob.split_at(12);
    let nonce: [u8; 12] = nonce.try_into().ok()?;
    let payload = cookie_key(secret)
        .decrypt(
            &Nonce::from(nonce),
            Payload {
                msg: sealed,
                aad: COOKIES_AAD,
            },
        )
        .ok()?;
    if payload.len() < 40 {
        return None;
    }
    let (expires, rest) = payload.split_at(8);
    let (bound, cookies) = rest.split_at(32);
    let expires = u64::from_le_bytes(expires.try_into().ok()?);
    // Compared in constant time, as every comparison of what is made from the secret.
    let differs = bound.iter().zip(binding).fold(0, |differs, (a, b)| differs | (a ^ b));
    if now >= expires || differs != 0 {
        return None;
    }
    let cookies = std::str::from_utf8(cookies).ok()?;
    Some(
        cookies
            .split('\n')
            .filter(|cookie| !cookie.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

use crate::clock::now_millis;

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

/// Whether the browser says that a page of the application itself sent the request, which [`is_same_origin`] let
/// through (#1611): what guards an event without a session's token. `Sec-Fetch-Site` must be `same-origin`; a browser
/// that sends none, as over plain HTTP, must send the `Origin`, or a `Referer` of the application's host. A request that
/// says nothing is refused.
pub(crate) fn is_own_page(parts: &Parts, allowed: &[String]) -> bool {
    if !is_same_origin(parts, allowed) {
        return false;
    }
    let headers = &parts.headers;
    if let Some(site) = headers.get("sec-fetch-site") {
        return site == "same-origin";
    }
    if headers.contains_key(ORIGIN) {
        return true;
    }
    let Some(host) = headers.get(HOST).and_then(|host| host.to_str().ok()) else {
        return false;
    };
    headers
        .get(REFERER)
        .and_then(|referer| referer.to_str().ok())
        .and_then(|referer| referer.split_once("://"))
        .and_then(|(_, rest)| rest.split(['/', '?', '#']).next())
        .is_some_and(|authority| authority.eq_ignore_ascii_case(host))
}

#[cfg(test)]
mod tests {
    use http::Request;

    use super::*;
    use crate::app::base::BasePath;
    use crate::session::SESSION_DATA_COOKIE;
    use crate::state::{HOST_SESSION_COOKIE, SESSION_COOKIE};

    #[test]
    fn a_session_ids_cookie_holds_the_id_and_whether_it_is_kept_signed_for_both() {
        let (current, old) = ([1; 32], [2; 32]);
        let id = SessionId::generate();
        for kept in [false, true] {
            let value = session_id_cookie(&current, &id, kept);
            let (shown, rest) = value.split_once('.').unwrap();
            assert_eq!(shown, id.as_str());
            assert!(rest.starts_with(if kept { "k." } else { "n." }), "{value}");
            assert_eq!(
                read_session_id_cookie(&[current, old], &value),
                Some(SentId {
                    id: id.clone(),
                    kept,
                    key: 0
                })
            );
        }

        // A secret used before still opens it, and says so; one never used does not.
        let value = session_id_cookie(&old, &id, true);
        assert_eq!(read_session_id_cookie(&[current, old], &value).unwrap().key, 1);
        assert_eq!(read_session_id_cookie(&[current], &value), None);
    }

    #[test]
    fn a_session_ids_cookie_of_another_form_is_refused() {
        let secrets = [[1; 32]];
        let id = SessionId::generate();
        let value = session_id_cookie(&secrets[0], &id, false);
        let tag = value.rsplit('.').next().unwrap();
        let other_id = SessionId::generate();
        for refused in [
            String::new(),
            id.as_str().to_owned(),
            format!("{}.n", id.as_str()),
            format!("{value}.x"),
            format!("{}.k.{tag}", id.as_str()),
            format!("{}.x.{tag}", id.as_str()),
            format!("{}.N.{tag}", id.as_str()),
            format!("{}.n.{tag}", other_id.as_str()),
            format!("{}.n.{tag}", id.as_str().to_uppercase()),
            format!("{}0.n.{tag}", id.as_str()),
            format!("{}.n.{tag}A", id.as_str()),
            format!("{}.n.{}", id.as_str(), &tag[..21]),
            format!(
                "{}.n.{}",
                id.as_str(),
                tag.replace(|c: char| c.is_ascii_alphanumeric(), "+")
            ),
            format!("{}.n.{}", id.as_str(), "A".repeat(22)),
            format!("../../etc/passwd.n.{tag}"),
        ] {
            assert_eq!(read_session_id_cookie(&secrets, &refused), None, "{refused}");
        }
    }

    fn parts(headers: &[(&str, &str)]) -> Parts {
        let mut request = Request::post("/counter?e=increment.click");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        request.body(()).unwrap().into_parts().0
    }

    /// `text`, URL-safe base64 whose last character ends in bits that must be 0, with the last of those set: the same
    /// bytes to a decoder that takes trailing bits.
    fn with_trailing_bit(text: &str) -> String {
        const ALPHABET: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let (start, last) = text.split_at(text.len() - 1);
        let at = ALPHABET.find(last).unwrap();
        assert_eq!(at % 4, 0, "the last character ends in 2 bits or more that must be 0");
        let changed = format!("{start}{}", &ALPHABET[at + 1..at + 2]);
        let lenient = base64::engine::GeneralPurpose::new(
            &base64::alphabet::URL_SAFE,
            base64::engine::general_purpose::NO_PAD.with_decode_allow_trailing_bits(true),
        );
        assert_eq!(lenient.decode(&changed).unwrap(), URL_SAFE_NO_PAD.decode(text).unwrap());
        changed
    }

    /// The request token's tag as #210 makes it, apart from the code under test: the first 16 bytes of an HMAC.
    fn request_tag(secret: &[u8; 32], session: &SessionId) -> [u8; 16] {
        let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
        mac.update(b"bails request token\0");
        mac.update(session.as_str().as_bytes());
        mac.finalize().into_bytes()[..16].try_into().unwrap()
    }

    #[test]
    fn a_request_token_is_its_pad_then_its_tag_masked_with_it() {
        let secret: [u8; 32] = std::array::from_fn(|i| i as u8);
        let session = SessionId::new("0123456789abcdef0123456789abcdef");
        let pad: [u8; 16] = std::array::from_fn(|i| 0xa5 ^ (i as u8 * 17));
        let token = masked_request_token(&secret, &session, &pad);
        // Computed apart from Bails, with Python's `hmac`.
        assert_eq!(token, "pbSHluHww9ItPA8eaXhLWo0XEDI7eg1jzIb654JFBY4");
        let bytes = URL_SAFE_NO_PAD.decode(&token).unwrap();
        assert_eq!(&bytes[..16], &pad, "the pad first");
        let tag = request_tag(&secret, &session);
        let unmasked: Vec<u8> = bytes[16..].iter().zip(&pad).map(|(masked, pad)| masked ^ pad).collect();
        assert_eq!(unmasked, tag, "then the tag XOR the pad");
        assert_eq!(
            masked_request_token(&secret, &session, &[0; 16]),
            URL_SAFE_NO_PAD.encode([[0; 16], tag].concat()),
            "a pad of zeros leaves the tag as it is"
        );
    }

    #[test]
    fn a_request_token_belongs_to_its_session_and_secret_with_any_pad() {
        let (secret, session) = ([1; 32], SessionId::generate());
        let token = masked_request_token(&secret, &session, &random_bytes());
        let again = masked_request_token(&secret, &session, &random_bytes());
        assert_ne!(token, again, "each answer's pad of its own makes other bytes");
        assert!(is_request_token(&secret, &session, &token));
        assert!(is_request_token(&secret, &session, &again));

        assert!(!is_request_token(&secret, &SessionId::generate(), &token));
        assert!(!is_request_token(&[2; 32], &session, &token));
        let bytes = URL_SAFE_NO_PAD.decode(&token).unwrap();
        let changed = |at: usize| {
            let mut bytes = bytes.clone();
            bytes[at] ^= 1;
            URL_SAFE_NO_PAD.encode(bytes)
        };
        // The token of the pages before #210: the whole HMAC, unmasked.
        let mut mac = HmacSha256::new_from_slice(&secret).unwrap();
        mac.update(b"bails request token\0");
        mac.update(session.as_str().as_bytes());
        let unmasked = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
        // The last character holds 4 bits of the 32 bytes, then 2 that must be 0.
        let trailing = with_trailing_bit(&token);
        for (bad, why) in [
            (changed(0), "a bit of the pad changed"),
            (changed(15), "another bit of the pad changed"),
            (changed(16), "a bit of the masked tag changed"),
            (changed(31), "another bit of the masked tag changed"),
            (URL_SAFE_NO_PAD.encode(&bytes[..31]), "31 bytes"),
            (URL_SAFE_NO_PAD.encode([&bytes[..], &[0]].concat()), "33 bytes"),
            (URL_SAFE_NO_PAD.encode(&bytes[16..]), "the masked tag alone"),
            (
                URL_SAFE_NO_PAD.encode(request_tag(&secret, &session)),
                "the tag, unmasked",
            ),
            (unmasked, "the whole HMAC, unmasked, as before #210"),
            (format!("{token}="), "padded"),
            (trailing, "trailing bits set"),
            (format!("+{}", &token[1..]), "standard base64's `+`"),
            ("é".repeat(21) + "a", "43 bytes that are not base64"),
            ("not base64!".to_owned(), "not base64"),
            (String::new(), "no token"),
        ] {
            assert!(!is_request_token(&secret, &session, &bad), "{why}");
        }
    }

    #[test]
    fn the_session_key_is_not_the_request_token() {
        let (secret, session) = ([1; 32], SessionId::generate());
        let token = masked_request_token(&secret, &session, &[0; 16]);
        assert_ne!(
            session_key(&secret, &session),
            token,
            "the key is not the request token"
        );
        assert_eq!(session_key(&secret, &session), session_key(&secret, &session));
        assert_ne!(session_key(&secret, &session), session_key(&[2; 32], &session));
    }

    #[test]
    fn a_forms_grant_holds_for_what_is_in_the_form_of_its_page_and_session_alone() {
        let secret = [1; 32];
        let session = SessionKey::new(session_key(&secret, &SessionId::generate()));
        let other = SessionKey::new(session_key(&secret, &SessionId::generate()));
        let path = |path: &str| ComponentPath::parse(path).unwrap();
        let open = |session: &SessionKey, mount, target: &str, grant: &str| {
            open_form_grant(&secret, session, MountId(mount), &path(target), grant).map(str::to_owned)
        };
        let grant = form_grant(&secret, &session, MountId(7), "panel:form", "v1-10-0-3");

        for target in ["panel:form", "panel:form:save", "panel:form:rows:1:save"] {
            assert_eq!(
                open(&session, 7, target, &grant).as_deref(),
                Some("v1-10-0-3"),
                "{target}"
            );
        }
        for target in ["panel", "panel:other", "panel:other:save", "form"] {
            assert_eq!(open(&session, 7, target, &grant), None, "{target}");
        }
        assert_eq!(open(&other, 7, "panel:form", &grant), None, "another session's");
        assert_eq!(open(&session, 8, "panel:form", &grant), None, "another page's");
        let of_file = file_grant(&secret, &session, InstanceId(7), "panel:form", "v1-10-0-3");
        for forged in [
            grant.replace("v1-10", "v1-99"),
            grant.replacen('2', "1", 1),
            grant.replacen('2', "0", 1),
            grant.replacen('2', "9", 1),
            grant[..grant.len() - 2].to_owned(),
            format!("2.v1-10-0-3.{}", of_file.rsplit('.').next().unwrap()),
            "2.v1-10-0-3.".to_owned(),
            String::new(),
        ] {
            assert_eq!(open(&session, 7, "panel:form:save", &forged), None, "{forged}");
        }
    }

    #[test]
    fn a_download_ticket_is_opened_by_its_session_alone_and_cannot_be_changed() {
        let secret = [1; 32];
        let session = SessionKey::new(session_key(&secret, &SessionId::generate()));
        let other = SessionKey::new(session_key(&secret, &SessionId::generate()));

        let ticket = seal_ticket(&secret, &session, b"/orders?s=7f3a.5&r=orders.csv");
        assert!(!ticket.contains("orders"), "what it holds cannot be read: {ticket}");
        assert_ne!(
            ticket,
            seal_ticket(&secret, &session, b"/orders?s=7f3a.5&r=orders.csv"),
            "each has a nonce of its own"
        );
        assert_eq!(
            open_ticket(&secret, &session, &ticket).as_deref(),
            Some(&b"/orders?s=7f3a.5&r=orders.csv"[..])
        );

        assert_eq!(open_ticket(&secret, &other, &ticket), None, "another session's");
        assert_eq!(open_ticket(&[2; 32], &session, &ticket), None, "another secret's");
        let mut changed = URL_SAFE_NO_PAD.decode(&ticket).unwrap();
        let last = changed.len() - 1;
        changed[last] ^= 1;
        assert_eq!(
            open_ticket(&secret, &session, &URL_SAFE_NO_PAD.encode(changed)),
            None,
            "changed"
        );
        for broken in ["", "!", "AAAA", &ticket[..ticket.len() - 2]] {
            assert_eq!(open_ticket(&secret, &session, broken), None, "{broken:?}");
        }
    }

    #[test]
    fn a_file_grant_names_its_field_its_limits_and_its_page_for_its_session_alone() {
        let (secret, instance) = ([1; 32], InstanceId(0x0123_4567_89ab_cdef));
        let session = SessionKey::new(session_key(&secret, &SessionId::generate()));
        let other = SessionKey::new(session_key(&secret, &SessionId::generate()));

        let grant = file_grant(&secret, &session, instance, "photo", "1024-1-0-3");
        assert!(grant.starts_with("1024-1-0-3.0123456789abcdef."), "{grant}");
        assert_eq!(
            open_file_grant(&secret, &session, "photo", &grant),
            Some((instance, "1024-1-0-3"))
        );

        assert_eq!(
            open_file_grant(&secret, &other, "photo", &grant),
            None,
            "another session's"
        );
        assert_eq!(
            open_file_grant(&[2; 32], &session, "photo", &grant),
            None,
            "another secret's"
        );
        assert_eq!(
            open_file_grant(&secret, &session, "cv", &grant),
            None,
            "another field's"
        );
        let tag = grant.rsplit('.').next().unwrap();
        for forged in [
            format!("9999-1-0-3.0123456789abcdef.{tag}"),
            format!("1024-1-0-3.0123456789abcdee.{tag}"),
            format!("1024-1-0-3.123456789abcdef.{tag}"),
            "1024-1-0-3.0123456789abcdef.".to_owned(),
            "1024-1-0-3".to_owned(),
            String::new(),
        ] {
            assert_eq!(open_file_grant(&secret, &session, "photo", &forged), None, "{forged}");
        }
        let tag = |control: &str, limits: &str| {
            file_grant(&secret, &session, instance, control, limits)
                .rsplit('.')
                .next()
                .map(str::to_owned)
        };
        assert_ne!(tag("a", "b-c"), tag("ab", "-c"), "each part is framed");
    }

    #[test]
    fn a_cut_push_token_reads_as_its_whole_one_after_a_whole_token_of_the_same_page_and_parameters_alone() {
        let (secret, mount) = ([1; 32], MountId(7));
        let session = SessionKey::new(session_key(&secret, &SessionId::generate()));
        let token = |instance, params: &str, topic| {
            let params = push_params(Some(params)).unwrap();
            push_token(
                &secret,
                &session,
                InstanceId(instance),
                false,
                mount,
                &params,
                &Topic::new(topic),
            )
        };
        let (orders, news) = (token(1, "id=7", "orders"), token(1, "id=7", "news"));
        let cut = format!("news~{}", news.rsplit_once('~').unwrap().1);

        assert_eq!(whole_push_token(&news, None).as_deref(), Some(news.as_str()));
        assert_eq!(whole_push_token(&cut, Some(&orders)).as_deref(), Some(news.as_str()));
        assert_eq!(whole_push_token(&cut, None), None, "nothing to complete it with");
        let read = |cut: &str, last: &str| read_push_token(&secret, &session, &whole_push_token(cut, Some(last))?);
        assert!(read(&cut, &orders).is_some());
        assert_eq!(read(&cut, &token(1, "id=8", "orders")), None, "other parameters");
        assert_eq!(read(&cut, &token(2, "id=7", "orders")), None, "another page");
        assert_eq!(read(&cut.replacen("news", "olds", 1), &orders), None, "another topic");
        for bad in ["", "~", "news", "news~", "news~~", "~~~~"] {
            assert_eq!(read(bad, &orders), None, "{bad}");
        }
    }

    #[test]
    fn a_push_token_names_its_topic_and_page_for_its_session_alone() {
        let (secret, instance) = ([1; 32], InstanceId(0x0123_4567_89ab_cdef));
        let mount = MountId(0x0fed_cba9_8765_4321);
        let session = SessionKey::new(session_key(&secret, &SessionId::generate()));
        let other = SessionKey::new(session_key(&secret, &SessionId::generate()));
        let topic = Topic::new("user:42/orders");
        let named = |kept, params: Option<&str>| PushToken {
            topic: topic.clone(),
            instance,
            kept,
            mount,
            params: params.map(str::to_owned),
        };
        let none = push_params(None).unwrap();
        assert_eq!(none, "n");

        let token = push_token(&secret, &session, instance, false, mount, &none, &topic);
        assert!(
            token.starts_with("user:42/orders~0123456789abcdef~0fedcba987654321~n~"),
            "{token}"
        );
        assert_eq!(read_push_token(&secret, &session, &token), Some(named(false, None)));
        let kept = push_token(&secret, &session, instance, true, mount, &none, &topic);
        assert!(kept.contains("~0123456789abcdefk~"), "{kept}");
        assert_eq!(read_push_token(&secret, &session, &kept), Some(named(true, None)));
        // The parameters the page gave, whatever characters they hold; none is not the same as empty ones.
        for params in ["id=7&tab=lines", "q=a%7Eb%26c%3Dd+e&tab=%2F", ""] {
            let part = push_params(Some(params)).unwrap();
            assert!(
                part.starts_with('p') && !part.contains(['~', '=', '&', '%', '+', '/']),
                "{part}"
            );
            let token = push_token(&secret, &session, instance, false, mount, &part, &topic);
            assert_eq!(
                read_push_token(&secret, &session, &token),
                Some(named(false, Some(params)))
            );
        }
        // At most 2 KiB of them.
        let long = "q=".to_owned() + &"x".repeat(1600);
        assert_eq!(push_params(Some(&long)), None);
        let longest = "q=".to_owned() + &"x".repeat(1533);
        assert_eq!(
            push_params(Some(&longest)).map(|part| part.len()),
            Some(MAX_PUSH_PARAMS)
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
        let moved = token.replacen("~0fedcba987654321~", "~0fedcba987654322~", 1);
        assert_eq!(read_push_token(&secret, &session, &moved), None, "another page's mount");
        let with = push_token(
            &secret,
            &session,
            instance,
            false,
            mount,
            &push_params(Some("id=7")).unwrap(),
            &topic,
        );
        let other_params = with.replacen(&URL_SAFE_NO_PAD.encode("id=7"), &URL_SAFE_NO_PAD.encode("id=8"), 1);
        assert_ne!(other_params, with);
        assert_eq!(
            read_push_token(&secret, &session, &other_params),
            None,
            "other parameters"
        );
        let (head, mac) = token.rsplit_once('~').unwrap();
        let without_params = head.rsplit_once('~').unwrap().0;
        let without_mount = without_params.rsplit_once('~').unwrap().0;
        for bad in [
            "",
            "people",
            "people~0123456789abcdef",
            &format!("people~0123~0fedcba987654321~n~{mac}"),
            &format!("people~0123456789abcdef~0fed~n~{mac}"),
            &format!("people~0123456789abcdef~0FEDCBA987654321~n~{mac}"),
            &format!("people~0123456789abcdef~0fedcba987654321~x~{mac}"),
            &format!("people~0123456789abcdef~0fedcba987654321~~{mac}"),
            // The formats before the mount and before the parameters (#297).
            &format!("{without_mount}~{mac}"),
            &format!("{without_params}~{mac}"),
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
    fn a_render_is_the_sessions_and_the_versions() {
        let secret: [u8; 32] = std::array::from_fn(|i| i as u8);
        let session = SessionKey::new(session_key(&secret, &SessionId::generate()));
        let other = SessionKey::new(session_key(&secret, &SessionId::generate()));
        let keys = RenderKeys::new(&secret, &session);

        let token = keys.event_token("1f2e3d4c5b6a7980.4", 0xfedc_ba98_7654_3210);
        let (version, render) = token.split_once('~').unwrap();
        assert_eq!(version, "1f2e3d4c5b6a7980.4");
        assert_eq!(render.len(), 32);
        assert!(
            render
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        );
        assert_eq!(keys.open(&token), Some(("1f2e3d4c5b6a7980.4", 0xfedc_ba98_7654_3210)));
        assert_eq!(without_render(&token), "1f2e3d4c5b6a7980.4");
        assert_eq!(without_render("1f2e3d4c5b6a7980.4"), "1f2e3d4c5b6a7980.4");

        assert_eq!(RenderKeys::new(&secret, &other).open(&token), None, "another session's");
        assert_eq!(
            RenderKeys::new(&[2; 32], &session).open(&token),
            None,
            "another secret's"
        );
        let moved = token.replacen(".4~", ".5~", 1);
        assert_eq!(keys.open(&moved), None, "another version");
        let mut bytes = URL_SAFE_NO_PAD.decode(render).unwrap();
        bytes[7] ^= 1;
        let forged = format!("{version}~{}", URL_SAFE_NO_PAD.encode(&bytes));
        assert_eq!(keys.open(&forged), None, "another id");
        for bad in [
            "",
            version,
            &format!("{version}~"),
            &format!("{version}~{}", &render[..31]),
            &format!("{version}~{render}A"),
            &format!("{version}~{}", "*".repeat(32)),
        ] {
            assert_eq!(keys.open(bad), None, "{bad}");
        }
        // The same render of the same version, and another for another id.
        assert_eq!(keys.event_token(version, 0xfedc_ba98_7654_3210), token);
        assert_ne!(keys.event_token(version, 1), token);
    }

    #[test]
    fn a_render_is_an_hmac_of_its_framed_parts() {
        let secret: [u8; 32] = std::array::from_fn(|i| i as u8);
        let session = SessionKey::new(session_key(
            &secret,
            &SessionId::new("0123456789abcdef0123456789abcdef"),
        ));
        let mut mac = HmacSha256::new_from_slice(&secret).unwrap();
        mac.update(b"bails render\0");
        for part in [session.as_str(), "7.3"] {
            mac.update(&(part.len() as u64).to_be_bytes());
            mac.update(part.as_bytes());
        }
        mac.update(&42u64.to_be_bytes());
        let mut bytes = 42u64.to_be_bytes().to_vec();
        bytes.extend_from_slice(&mac.finalize().into_bytes()[..16]);
        let expected = format!("7.3~{}", URL_SAFE_NO_PAD.encode(bytes));
        assert_eq!(RenderKeys::new(&secret, &session).event_token("7.3", 42), expected);
    }

    /// A link's key as #210 and #325 make it, without what #168 feeds once for a page's links: a new HMAC for each key, of its
    /// parts framed one by one, after the nonce in URL-safe base64.
    fn framed_key(
        secret: &[u8; 32],
        session: &SessionKey,
        instance: InstanceId,
        nonce: &[u8; 6],
        target: &str,
    ) -> String {
        let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
        mac.update(b"bails link key 2\0");
        let page = push_page(instance, false);
        for part in [session.as_str().as_bytes(), page.as_bytes(), nonce, target.as_bytes()] {
            mac.update(&(part.len() as u64).to_be_bytes());
            mac.update(part);
        }
        format!(
            "{}{}",
            URL_SAFE_NO_PAD.encode(nonce),
            URL_SAFE_NO_PAD.encode(&mac.finalize().into_bytes()[..8])
        )
    }

    /// The key that `links` writes for `target`, `<path>.<event>`.
    fn key(links: &AnswerLinkKeys, target: &str) -> String {
        let (path, event) = target.rsplit_once('.').unwrap();
        let mut key = String::from("before ");
        links.write_key(path, event, &mut key);
        key.strip_prefix("before ").unwrap().to_owned()
    }

    #[test]
    fn a_links_key_is_its_answers_nonce_then_an_hmac_of_its_framed_parts() {
        let secret: [u8; 32] = std::array::from_fn(|i| i as u8);
        let session = SessionKey::new(session_key(
            &secret,
            &SessionId::new("0123456789abcdef0123456789abcdef"),
        ));
        assert_eq!(session.as_str(), "0qV-s1RYGrQsh0IzEC1GEH_tgq-XtZkHzv2Jj3mLOmY");
        // Pinned, so the keys of a page written by one server are good on the others, whatever their build.
        let nonce = [0xf0, 0x0d, 0xca, 0xfe, 0x01, 0x02];
        // Computed apart from Bails, with Python's `hmac`.
        for (instance, target, expected) in [
            (0, "link.click", "8A3K_gEC95CPAD1ftkA"),
            (1, "rows.0.name.click", "8A3K_gECizqECQocxLM"),
            (
                0x0123_4567_89ab_cdef,
                "rows.1999.cells.4.link.click",
                "8A3K_gECh7eYAeiVFIo",
            ),
            (u64::MAX, "a.b", "8A3K_gECmI-oQsrbXl0"),
            (42, "año.clic", "8A3K_gEC0oMu1-5mZ9g"),
            (
                7,
                "a-very-long-path.with.many.segments.that.goes.past.one.block.of.sha.two.five.six.click",
                "8A3K_gEC9XnHLoLb-zE",
            ),
        ] {
            let links = LinkKeys::new(&secret, &session, InstanceId(instance));
            assert_eq!(
                key(&links.of_answer(&nonce), target),
                expected,
                "{instance:#x} {target}"
            );
            assert!(links.is_key(target, expected), "{instance:#x} {target}");
        }

        // And the same as made without #168's shared state, for targets of every length around the blocks of SHA-256,
        // on pages of any instance, with any nonce.
        let session = SessionKey::new(session_key(&secret, &SessionId::generate()));
        for instance in [InstanceId(0), InstanceId::generate(), InstanceId::generate()] {
            let links = LinkKeys::new(&secret, &session, instance);
            for nonce in [[0; 6], [0xff; 6], random_bytes()] {
                let answer = links.of_answer(&nonce);
                for len in 0..200 {
                    let target = format!("rows:{}.click", "x".repeat(len));
                    let expected = framed_key(&secret, &session, instance, &nonce, &target);
                    assert_eq!(key(&answer, &target), expected, "{len}");
                    assert!(links.is_key(&target, &expected), "{len}");
                }
            }
        }
    }

    #[test]
    fn a_links_key_is_good_for_its_session_page_and_target_alone_with_any_answers_nonce() {
        let secret = [3; 32];
        let session = SessionKey::new(session_key(&secret, &SessionId::generate()));
        let other = SessionKey::new(session_key(&secret, &SessionId::generate()));
        let instance = InstanceId(0x0123_4567_89ab_cdef);
        let links = LinkKeys::new(&secret, &session, instance);
        let target = "rows:7:name.click";
        let answer = links.of_answer(&random_bytes());
        let good = key(&answer, target);
        assert_eq!(good.len(), 19);
        assert!(links.is_key(target, &good));
        assert!(
            links.is_key(target, &good),
            "the state is cloned for each key, never used up"
        );
        assert_eq!(key(&answer, target), good, "the same key in one answer");
        let again = key(&links.of_answer(&random_bytes()), target);
        assert_ne!(again, good, "another answer's nonce makes another key");
        assert_ne!(again[8..], good[8..], "and another MAC");
        assert!(links.is_key(target, &again), "which is good too");

        let (nonce, tag) = good.split_at(8);
        let changed = |part: &str, at: usize| {
            let mut bytes = URL_SAFE_NO_PAD.decode(part).unwrap();
            bytes[at] ^= 1;
            URL_SAFE_NO_PAD.encode(bytes)
        };
        let full = target_mac(links.nonce_mac(&URL_SAFE_NO_PAD.decode(nonce).unwrap()), &[target])
            .finalize()
            .into_bytes();
        // The last character of the MAC holds 4 of its bits, then 2 that must be 0.
        let trailing = with_trailing_bit(&good);
        for (links, target, key, why) in [
            (
                &LinkKeys::new(&secret, &other, instance),
                target,
                good.clone(),
                "another session",
            ),
            (
                &LinkKeys::new(&secret, &session, InstanceId(1)),
                target,
                good.clone(),
                "another page",
            ),
            (
                &LinkKeys::new(&[4; 32], &session, instance),
                target,
                good.clone(),
                "another secret",
            ),
            (&links, "rows:7:name.change", good.clone(), "another event"),
            (&links, "rows:8:name.click", good.clone(), "another component"),
            (&links, target, format!("{}{tag}", changed(nonce, 0)), "a changed nonce"),
            (
                &links,
                target,
                format!("{}{tag}", changed(nonce, 5)),
                "another changed nonce",
            ),
            (&links, target, format!("{nonce}{}", changed(tag, 7)), "a changed MAC"),
            (
                &links,
                target,
                format!("{}{tag}", &again[..8]),
                "another answer's nonce",
            ),
            (&links, target, tag.to_owned(), "the MAC alone, as the keys before #210"),
            (&links, target, good[..18].to_owned(), "a cut key"),
            (&links, target, format!("{good}A"), "a key too long"),
            (
                &links,
                target,
                format!("{nonce}{}", URL_SAFE_NO_PAD.encode(&full[..])),
                "the whole MAC",
            ),
            (
                &links,
                target,
                format!("{nonce}{}", URL_SAFE_NO_PAD.encode(&full[..16])),
                "16 bytes of the MAC, as the keys before #325",
            ),
            (&links, target, format!("{good}="), "padded"),
            (&links, target, trailing, "trailing bits set"),
            (
                &links,
                target,
                format!("{}a", "é".repeat(9)),
                "19 bytes that are not base64",
            ),
            (&links, target, format!("é{}", &good[2..]), "a character cut in two"),
            (&links, target, String::new(), "no key"),
        ] {
            assert!(!links.is_key(target, &key), "{why}");
        }
    }

    #[test]
    fn a_page_s_public_id_is_its_own_in_its_session_and_no_other_mac() {
        let secret = [7; 32];
        let session = SessionKey::new("one".to_owned());
        let instance = InstanceId(0x1234);
        let id = tab_page_id(&secret, &session, instance);
        assert_eq!(id.len(), 22);
        assert!(
            id.bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        );
        assert_eq!(
            tab_page_id(&secret, &session, instance),
            id,
            "the same over the instance's versions"
        );
        assert_ne!(
            tab_page_id(&secret, &SessionKey::new("two".to_owned()), instance),
            id,
            "another session"
        );
        assert_ne!(
            tab_page_id(&secret, &session, InstanceId(0x1235)),
            id,
            "another instance"
        );
        assert_ne!(tab_page_id(&[8; 32], &session, instance), id, "another secret");
        // Not the page's key (#13), a MAC of the same parts for another purpose.
        assert_ne!(page_key(&secret, &session, instance).as_str(), id);
    }

    #[test]
    fn a_push_mark_is_good_for_its_page_and_session_alone() {
        let (secret, instance) = ([1; 32], InstanceId(0x0123_4567_89ab_cdef));
        let session = SessionKey::new(session_key(&secret, &SessionId::generate()));
        let other = SessionKey::new(session_key(&secret, &SessionId::generate()));

        let signed = push_mark(&secret, &session, instance, "1f.2a.3f1a9c0d5e7b2468");
        assert!(signed.starts_with("1f.2a.3f1a9c0d5e7b2468~"), "{signed}");
        assert_eq!(
            read_push_mark(&secret, &session, instance, &signed),
            Some("1f.2a.3f1a9c0d5e7b2468")
        );

        assert_eq!(
            read_push_mark(&secret, &other, instance, &signed),
            None,
            "another session's"
        );
        assert_eq!(
            read_push_mark(&secret, &session, InstanceId(1), &signed),
            None,
            "another page's"
        );
        assert_eq!(
            read_push_mark(&[2; 32], &session, instance, &signed),
            None,
            "another secret's"
        );
        let forged = signed.replacen("2a", "2b", 1);
        assert_eq!(
            read_push_mark(&secret, &session, instance, &forged),
            None,
            "another mark"
        );
        let short = &signed[..signed.len() - 2];
        for bad in ["", "1f.2a.", "1f.2a.~", short, &format!("{signed}x")] {
            assert_eq!(read_push_mark(&secret, &session, instance, bad), None, "{bad}");
        }
    }

    #[test]
    fn sealed_cookies_open_for_the_cookies_they_were_sealed_for_and_their_lifetime_alone() {
        let secret = [1; 32];
        let headers = |cookies: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(http::header::COOKIE, cookies.parse().unwrap());
            headers
        };
        let dev = SessionCookies::new(false, None);
        let ana = cookie_binding(&headers(&format!("{SESSION_COOKIE}=aaaa; other=1")), &dev);
        let cookies = vec![
            format!("{SESSION_COOKIE}=bbbb; Path=/; Secure; HttpOnly; SameSite=Lax"),
            format!("{SESSION_DATA_COOKIE}=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax"),
        ];
        let now = 1_000_000;
        let sealed = seal_cookies_at(&secret, &ana, &cookies, now);

        assert!(!sealed.contains("bbbb"), "the session's id is not to be read");
        assert_eq!(
            open_cookies_at(&secret, &ana, &sealed, now + 29_999),
            Some(cookies.clone())
        );
        assert_eq!(
            ana,
            cookie_binding(&headers(&format!("other=2; {SESSION_COOKIE}=aaaa")), &dev),
            "the session's cookies alone bind"
        );
        assert_eq!(
            cookie_binding(&headers(&format!("{SESSION_COOKIE}=aaaa.n.mac1")), &dev),
            cookie_binding(&headers(&format!("{SESSION_COOKIE}=aaaa.k.mac2")), &dev),
            "of the id's cookie, the id alone (#236)"
        );
        let production = SessionCookies::new(true, None);
        assert_ne!(
            cookie_binding(&headers(&format!("{HOST_SESSION_COOKIE}=aaaa.n.mac1")), &production),
            cookie_binding(&headers(&format!("{HOST_SESSION_COOKIE}=cccc.n.mac1")), &production),
        );
        // Under a base path, the cookies of its names bind (#199), and those of another application of the host do not.
        let shop = SessionCookies::new(true, Some(&BasePath::new("/shop").unwrap()));
        assert_ne!(
            cookie_binding(&headers(&format!("{HOST_SESSION_COOKIE}.shop=aaaa.n.mac1")), &shop),
            cookie_binding(&headers(&format!("{HOST_SESSION_COOKIE}.shop=cccc.n.mac1")), &shop),
        );
        assert_eq!(
            cookie_binding(
                &headers(&format!("{HOST_SESSION_COOKIE}.shop=aaaa; {HOST_SESSION_COOKIE}=bbbb")),
                &shop
            ),
            cookie_binding(
                &headers(&format!("{HOST_SESSION_COOKIE}.shop=aaaa; {HOST_SESSION_COOKIE}=cccc")),
                &shop
            ),
        );

        let bea = cookie_binding(&headers(&format!("{SESSION_COOKIE}=cccc")), &dev);
        let carried = cookie_binding(
            &headers(&format!("{SESSION_COOKIE}=aaaa; {SESSION_DATA_COOKIE}=x")),
            &dev,
        );
        assert_eq!(open_cookies_at(&secret, &bea, &sealed, now), None, "another browser's");
        assert_eq!(
            open_cookies_at(&secret, &carried, &sealed, now),
            None,
            "cookies that changed since"
        );
        assert_eq!(open_cookies_at(&secret, &ana, &sealed, now + 30_000), None, "expired");
        assert_eq!(open_cookies_at(&[2; 32], &ana, &sealed, now), None, "another secret's");
        let mut forged = URL_SAFE_NO_PAD.decode(&sealed).unwrap();
        let last = forged.len() - 1;
        forged[last] ^= 1;
        let forged = URL_SAFE_NO_PAD.encode(forged);
        assert_eq!(open_cookies_at(&secret, &ana, &forged, now), None, "changed");
        for bad in ["", "AAAA", "not base64!"] {
            assert_eq!(open_cookies_at(&secret, &ana, bad, now), None, "{bad}");
        }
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

    #[test]
    fn an_event_without_a_session_must_say_that_a_page_of_the_application_sent_it() {
        let own = |headers: &[(&str, &str)]| is_own_page(&parts(&[&[("host", "app.example")], headers].concat()), &[]);

        assert!(own(&[("sec-fetch-site", "same-origin")]));
        assert!(own(&[("origin", "https://app.example")]));
        assert!(own(&[("referer", "https://app.example/kept?count=1")]));
        assert!(!own(&[]));
        assert!(!own(&[("sec-fetch-site", "none")]));
        assert!(!own(&[
            ("sec-fetch-site", "same-site"),
            ("referer", "https://app.example/")
        ]));
        assert!(!own(&[
            ("sec-fetch-site", "cross-site"),
            ("origin", "https://app.example")
        ]));
        assert!(!own(&[("origin", "null"), ("referer", "https://app.example/")]));
        assert!(!own(&[("referer", "https://app.example.evil.example/")]));
        assert!(!own(&[("referer", "https://evil.example/?https://app.example/")]));
        assert!(!own(&[("referer", "https://app.example@evil.example/")]));
    }

    #[test]
    fn a_token_without_a_session_is_of_its_page_and_its_parameters() {
        let (secret, mount) = ([1; 32], MountId::of("Kept", "/kept"));
        let part = params_part(Some("count=1"));
        let token = stateless_token(&secret, mount, InstanceId(5), 9, &part);

        let read = read_stateless_token(&secret, mount, &token).expect("its own");
        assert_eq!((read.instance, read.render), (InstanceId(5), 9));
        assert!(is_stateless_token(&token));

        assert!(read_stateless_token(&[2; 32], mount, &token).is_none());
        assert!(read_stateless_token(&secret, MountId::of("Lost", "/lost"), &token).is_none());
        let other = token.replace(&part, &params_part(Some("count=2")));
        assert!(read_stateless_token(&secret, mount, &other).is_none());
        for bad in [
            "",
            "stateless.",
            "stateless..n",
            "stateless.AAAA.n",
            "stateless.\u{e9}.n",
        ] {
            assert!(read_stateless_token(&secret, mount, bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_destination_is_a_plain_path_of_the_applications_own() {
        for local in [
            "/",
            "/orders/7",
            "/orders/7?tab=lines&from=2026-01-01",
            "/search?q=caf%C3%A9+cr%C3%A8me",
            "/a//b",
            "/files/%2f",
            "/orders/7?next=//elsewhere",
        ] {
            assert!(is_local_destination(local), "{local}");
        }
        let longest = format!("/{}", "x".repeat(DESTINATION_LIMIT - 1));
        assert!(is_local_destination(&longest));

        for foreign in [
            "",
            "orders/7",
            "?tab=lines",
            "//evil.example/",
            "/\\evil.example/",
            "\\evil.example",
            "/a\\b",
            "https://evil.example/",
            "javascript:alert(1)",
            " /orders",
            "/orders 7",
            "/orders\r\nSet-Cookie: x=1",
            "/orders\nx",
            "/orders\t7",
            "/orders\u{7f}",
            "/caf\u{e9}",
            "/orders?tab=%0d%0aSet-Cookie:x=1",
            "/orders?tab=%0D%0A",
            "/orders?tab=%00",
            "/orders?tab=%1f",
            "/orders?tab=%7F",
            "/%2f%2fevil.example/",
            "/%2F%2Fevil.example/",
            "/%5cevil.example/",
            "/%5Cevil.example/",
        ] {
            assert!(!is_local_destination(foreign), "{foreign:?}");
        }
        let longer = format!("/{}", "x".repeat(DESTINATION_LIMIT));
        assert!(!is_local_destination(&longer));
    }

    #[test]
    fn an_intercepts_own_page_is_never_its_destination() {
        assert_eq!(
            destination("/orders/7?tab=lines", "/login"),
            Some("/orders/7?tab=lines".to_owned())
        );
        assert_eq!(destination("/login?from=menu", "/login"), None);
        assert_eq!(destination("/login", "/login?again=1"), None);
        assert_eq!(destination("/orders/7", "/orders/8"), Some("/orders/7".to_owned()));
        assert_eq!(path_of("/orders/7?tab=lines"), "/orders/7");
        assert_eq!(path_of("/orders/7"), "/orders/7");
    }

    #[test]
    fn a_token_of_every_layout_is_written_as_it_was() {
        let (secret, instance) = ([1; 32], InstanceId(0x0123_4567_89ab_cdef));
        let id = SessionId::new("0123456789abcdef0123456789abcdef");
        let session = SessionKey::new(session_key(&secret, &id));
        let push = |kept, params| {
            let topic = Topic::parse("orders").unwrap();
            push_token(&secret, &session, instance, kept, MountId(5), params, &topic)
        };
        let mut link = String::new();
        LinkKeys::new(&secret, &session, instance)
            .of_answer(&[3; LINK_NONCE_LEN])
            .write_key("form", "save", &mut link);
        for (name, written) in [
            ("session-id-kept", session_id_cookie(&secret, &id, true)),
            ("session-id-new", session_id_cookie(&secret, &id, false)),
            (
                "request-token",
                masked_request_token(&secret, &id, &[9; REQUEST_PAD_LEN]),
            ),
            ("session-key", session.as_str().to_owned()),
            ("user-key", user_key(&secret, "ana")),
            ("tab-page-id", tab_page_id(&secret, &session, instance)),
            ("push-token", push(false, "n")),
            ("push-token-kept", push(true, &push_params(Some("tab=lines")).unwrap())),
            ("push-mark", push_mark(&secret, &session, instance, "7.42")),
            ("link-key", link),
            ("render", RenderKeys::new(&secret, &session).event_token("7f3a.5", 6)),
            (
                "file-grant",
                file_grant(&secret, &session, instance, "photo", "v1-1024-1-0-3"),
            ),
            (
                "sealed-url",
                UrlSeal::new(&[secret]).seal("/orders/{id}", "/7?tab=lines"),
            ),
        ] {
            let kept = crate::fixtures::kept(&format!("token-{name}-1.txt"), written.as_bytes());
            assert_eq!(
                written.as_bytes(),
                kept,
                "{name}: a change to the layout needs a new purpose, and a fixture of its own"
            );
        }
    }

    #[test]
    fn a_sealed_token_of_every_layout_opens_as_it_was() {
        let secret = [1; 32];
        let id = SessionId::new("0123456789abcdef0123456789abcdef");
        let session = SessionKey::new(session_key(&secret, &id));
        let kept = |name: &str, written: String| {
            String::from_utf8(crate::fixtures::kept(&format!("token-{name}.txt"), written.as_bytes())).unwrap()
        };

        let ticket = kept("download-ticket-1", seal_ticket(&secret, &session, b"a ticket"));
        assert_eq!(
            open_ticket(&secret, &session, &ticket).as_deref(),
            Some(&b"a ticket"[..])
        );

        let error = kept("ajax-error-2", seal_error(&secret, b"an error"));
        assert_eq!(open_error(&secret, &error).as_deref(), Some(&b"an error"[..]));

        let cookies = ["a=1; Path=/".to_owned(), "b=2".to_owned()];
        let sealed = kept("cookies-1", seal_cookies_at(&secret, &[4; 32], &cookies, 1_000));
        assert_eq!(
            open_cookies_at(&secret, &[4; 32], &sealed, 1_000).as_deref(),
            Some(&cookies[..])
        );
        let end = 1_000 + COOKIES_TTL.as_millis() as u64;
        assert_eq!(open_cookies_at(&secret, &[4; 32], &sealed, end), None);
    }
}
