//! A state store that keeps the state in the page itself, signed and optionally encrypted.

use std::fmt;
use std::future::ready;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use bytes::Bytes;
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{ChaCha20Poly1305, KeyInit, Nonce};
use hmac::{Hmac, Mac};
use sha2::Sha256;

use super::{
    InstanceId, RenderKey, SessionId, StateKey, StateStore, StateToken, StoredState, now_millis, random_bytes,
};
use crate::{BoxFuture, Error, ErrorKind, Result};

type HmacSha256 = Hmac<Sha256>;

// The first byte of a token: what it seals, and how. A session's cookie (#28) is sealed as a page's state is, but
// with formats of its own, so neither can stand in for the other.
const SIGNED: u8 = 1;
const ENCRYPTED: u8 = 2;
const SESSION_SIGNED: u8 = 3;
const SESSION_ENCRYPTED: u8 = 4;
/// The newest format this version knows: a change to a layout takes the next, and a greater one has expired (#281).
const NEWEST: u8 = SESSION_ENCRYPTED;
const TAG_LEN: usize = 32;
const NONCE_LEN: usize = 12;

/// A secret key of a [`SealedStore`], with an id that its tokens carry, so keys can be rotated.
#[derive(Clone)]
pub struct SealingKey {
    id: u8,
    signing: [u8; 32],
    encryption: [u8; 32],
}

impl SealingKey {
    /// A key from 32 secret bytes, kept out of the code and the repository. The keys for signing and for encryption
    /// are derived from it.
    pub fn new(id: u8, secret: [u8; 32]) -> Self {
        Self {
            id,
            signing: derive(&secret, b"bails signing"),
            encryption: derive(&secret, b"bails encryption"),
        }
    }

    /// A random key, for development and tests: tokens made with it die with the process.
    pub fn generate(id: u8) -> Self {
        Self::new(id, random_bytes())
    }

    /// The id its tokens carry.
    pub fn id(&self) -> u8 {
        self.id
    }

    /// `bytes` encrypted for a disk (#1144), with a key of `owner`'s made from this one, and bound to `place`: this
    /// key's id, a nonce, and the rest.
    pub(crate) fn seal_at_rest(&self, owner: &str, place: &[u8], bytes: &[u8]) -> Vec<u8> {
        let nonce: [u8; NONCE_LEN] = random_bytes();
        let sealed = self
            .at_rest(owner)
            .encrypt(&Nonce::from(nonce), Payload { msg: bytes, aad: place })
            .expect("encryption in memory does not fail");
        [&[self.id][..], &nonce, &sealed].concat()
    }

    /// What [`seal_at_rest`](Self::seal_at_rest) sealed with one of `keys` for `owner` and `place`; `None` when none
    /// opens it.
    pub(crate) fn open_at_rest(keys: &[Self], owner: &str, place: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
        let (id, rest) = sealed.split_first()?;
        let key = keys.iter().find(|key| key.id == *id)?;
        let (nonce, sealed) = rest.split_at_checked(NONCE_LEN)?;
        let nonce: [u8; NONCE_LEN] = nonce.try_into().ok()?;
        key.at_rest(owner)
            .decrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: sealed,
                    aad: place,
                },
            )
            .ok()
    }

    fn at_rest(&self, owner: &str) -> ChaCha20Poly1305 {
        let purpose = [b"bails at rest ", owner.as_bytes()].concat();
        ChaCha20Poly1305::new_from_slice(&derive(&self.encryption, &purpose)).expect("the key has 32 bytes")
    }
}

impl fmt::Debug for SealingKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SealingKey")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// Panics when `keys` is empty or two of them share an id.
pub(crate) fn check_keys(keys: &[SealingKey]) {
    assert!(!keys.is_empty(), "sealing needs a key");
    for (i, key) in keys.iter().enumerate() {
        assert!(
            keys[..i].iter().all(|other| other.id != key.id),
            "two sealing keys have the id {}",
            key.id
        );
    }
}

fn derive(secret: &[u8; 32], purpose: &[u8]) -> [u8; 32] {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(purpose);
    mac.finalize().into_bytes().into()
}

/// Keeps the state in the page itself: the token is the state, with its key and expiry, signed with HMAC-SHA256 or
/// encrypted with ChaCha20-Poly1305. The server keeps nothing, so any number of servers can answer any request.
///
/// The token is bound to its session: another session's request finds nothing. Keys rotate: the first key seals, and
/// every key opens the tokens made with it; a token whose key is gone has expired, as has one of a format that only a
/// newer version of Bails knows. A token that was changed is an error of kind
/// [`Forbidden`](crate::ErrorKind::Forbidden).
///
/// The token goes into the page's URL and forms, so the state should stay small; [`encode`](super::encode)'s limit
/// guards it. A signed state can be read by whoever has the page; encrypt it when it holds anything the user should
/// not see.
///
/// It keeps nothing on the server, so it spends no renders (#176): the application keeps the renders spent in each
/// server's memory, which is right on one server, and on several with sticky sessions. Several servers without them
/// need a [`SpentSet`](super::SpentSet) they share, given with
/// [`AppBuilder::spent_set`](crate::AppBuilder::spent_set) (#198), such as Redis's or a SQL database's: else a double
/// submit whose two requests reach two servers runs twice.
///
/// What an event sent as its page is left saves (#1219) has a token the page's URL does not name: the application
/// remembers it in the server's memory, bounded, so a reload or the back button finds it there (#1289).
///
/// It [keeps](StateStore::keep) the version an event left as it was (#218) by giving back its token, the same, while
/// the first key sealed it and more than half the time to live is left in it; else the application seals it anew.
#[derive(Debug)]
pub struct SealedStore {
    keys: Vec<SealingKey>,
    encrypt: bool,
    /// Whether it seals sessions (#28) rather than pages' states.
    sessions: bool,
}

impl SealedStore {
    /// A store whose tokens are signed, readable but not changeable by the user.
    ///
    /// # Panics
    ///
    /// When `keys` is empty or two keys share an id.
    pub fn signed(keys: Vec<SealingKey>) -> Self {
        Self::with(keys, false)
    }

    /// A store whose tokens are encrypted, neither readable nor changeable by the user.
    ///
    /// # Panics
    ///
    /// When `keys` is empty or two keys share an id.
    pub fn encrypted(keys: Vec<SealingKey>) -> Self {
        Self::with(keys, true)
    }

    fn with(keys: Vec<SealingKey>, encrypt: bool) -> Self {
        check_keys(&keys);
        Self {
            keys,
            encrypt,
            sessions: false,
        }
    }

    /// A store of the same keys for sessions (#28), whose tokens no store of pages' states opens, nor it theirs.
    pub(crate) fn for_sessions(keys: Vec<SealingKey>, encrypt: bool) -> Self {
        Self {
            sessions: true,
            ..Self::with(keys, encrypt)
        }
    }

    /// The first byte of its tokens.
    fn format(&self) -> u8 {
        match (self.sessions, self.encrypt) {
            (false, false) => SIGNED,
            (false, true) => ENCRYPTED,
            (true, false) => SESSION_SIGNED,
            (true, true) => SESSION_ENCRYPTED,
        }
    }

    pub(crate) fn seal(&self, key: &StateKey, state: &[u8], ttl: Duration) -> StateToken {
        let sealing = &self.keys[0];
        let expires = now_millis().saturating_add(u64::try_from(ttl.as_millis()).unwrap_or(u64::MAX));
        let session = key.session.as_str().as_bytes();
        let mut payload = Vec::with_capacity(21 + session.len() + state.len());
        payload.extend_from_slice(&key.instance.0.to_le_bytes());
        payload.extend_from_slice(&key.version.to_le_bytes());
        payload.extend_from_slice(&expires.to_le_bytes());
        payload.push(u8::try_from(session.len()).expect("session ids are short"));
        payload.extend_from_slice(session);
        payload.extend_from_slice(state);

        let header = [self.format(), sealing.id];
        let mut token = header.to_vec();
        if self.encrypt {
            let nonce: [u8; NONCE_LEN] = random_bytes();
            let cipher = ChaCha20Poly1305::new_from_slice(&sealing.encryption).expect("the key has 32 bytes");
            let sealed = cipher
                .encrypt(
                    &Nonce::from(nonce),
                    Payload {
                        msg: &payload,
                        aad: &header,
                    },
                )
                .expect("encryption in memory does not fail");
            token.extend_from_slice(&nonce);
            token.extend_from_slice(&sealed);
        } else {
            let mut mac = HmacSha256::new_from_slice(&sealing.signing).expect("HMAC takes keys of any length");
            mac.update(&header);
            mac.update(&payload);
            token.extend_from_slice(&payload);
            token.extend_from_slice(&mac.finalize().into_bytes());
        }
        StateToken::new(URL_SAFE_NO_PAD.encode(token))
    }

    pub(crate) fn open(&self, session: &SessionId, token: &StateToken) -> Result<Option<StoredState>> {
        Ok(self.opened(session, token)?.map(|opened| opened.stored))
    }

    /// The version `token` seals within `session`, unless it expired.
    fn opened(&self, session: &SessionId, token: &StateToken) -> Result<Option<Opened>> {
        Ok(self
            .unsealed(session, token)?
            .filter(|opened| now_millis() < opened.expires))
    }

    /// The version `token` seals within `session`, expired or not, with the key that sealed it and when it expires.
    fn unsealed(&self, session: &SessionId, token: &StateToken) -> Result<Option<Opened>> {
        let bytes = URL_SAFE_NO_PAD.decode(token.as_str()).map_err(|_| tampered())?;
        let [format, key_id, rest @ ..] = bytes.as_slice() else {
            return Err(tampered());
        };
        if *format > NEWEST && rest.len() >= TAG_LEN {
            // A server of a newer version sealed it, as in a rolling deploy; anything shorter seals nothing.
            return Ok(None);
        }
        if *format != self.format() {
            return Err(tampered());
        }
        let Some(key) = self.keys.iter().find(|key| key.id == *key_id) else {
            return Ok(None);
        };
        let header = [*format, *key_id];
        let payload = if self.encrypt {
            if rest.len() < NONCE_LEN {
                return Err(tampered());
            }
            let (nonce, sealed) = rest.split_at(NONCE_LEN);
            let nonce: [u8; NONCE_LEN] = nonce.try_into().expect("the nonce has its length");
            let cipher = ChaCha20Poly1305::new_from_slice(&key.encryption).expect("the key has 32 bytes");
            cipher
                .decrypt(
                    &Nonce::from(nonce),
                    Payload {
                        msg: sealed,
                        aad: &header,
                    },
                )
                .map_err(|_| tampered())?
        } else {
            if rest.len() < TAG_LEN {
                return Err(tampered());
            }
            let (payload, tag) = rest.split_at(rest.len() - TAG_LEN);
            let mut mac = HmacSha256::new_from_slice(&key.signing).expect("HMAC takes keys of any length");
            mac.update(&header);
            mac.update(payload);
            mac.verify_slice(tag).map_err(|_| tampered())?;
            payload.to_vec()
        };
        // From here on the payload is the store's own, so its layout holds.
        let (fixed, rest) = payload.split_at_checked(21).ok_or_else(tampered)?;
        let instance = InstanceId(u64::from_le_bytes(fixed[0..8].try_into().expect("8 bytes")));
        let version = u32::from_le_bytes(fixed[8..12].try_into().expect("4 bytes"));
        let expires = u64::from_le_bytes(fixed[12..20].try_into().expect("8 bytes"));
        let (sealed_session, state) = rest.split_at_checked(usize::from(fixed[20])).ok_or_else(tampered)?;
        if sealed_session != session.as_str().as_bytes() {
            return Ok(None);
        }
        Ok(Some(Opened {
            stored: StoredState {
                key: StateKey {
                    session: session.clone(),
                    instance,
                    version,
                    tab: None,
                },
                state: Bytes::copy_from_slice(state),
            },
            key: *key_id,
            expires,
        }))
    }

    /// `token` again, for the version `render` rendered, which its event left as it was (#218): while the first key
    /// sealed it and more than half of `ttl` is left in it.
    fn kept(&self, render: &RenderKey, token: &StateToken, ttl: Duration) -> Result<Option<StateToken>> {
        let Some(opened) = self.opened(&render.session, token)? else {
            return Ok(None);
        };
        let half = u64::try_from(ttl.as_millis() / 2).unwrap_or(u64::MAX);
        let fresh = opened.key == self.keys[0].id && opened.expires.saturating_sub(now_millis()) > half;
        let same = opened.stored.key.instance == render.instance && opened.stored.key.version == render.version;
        Ok((fresh && same).then(|| token.clone()))
    }
}

/// A version a token sealed, as [`SealedStore::opened`] found it.
struct Opened {
    stored: StoredState,
    /// The id of the key that sealed it.
    key: u8,
    /// When it expires, in milliseconds since the Unix epoch.
    expires: u64,
}

fn tampered() -> Error {
    Error::new(
        ErrorKind::Forbidden,
        "the state token was changed or made with an unknown key",
    )
}

impl StateStore for SealedStore {
    fn instance_of(&self, session: &SessionId, token: &StateToken) -> Option<InstanceId> {
        Some(self.unsealed(session, token).ok()??.stored.key.instance)
    }

    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        Box::pin(ready(Ok(self.seal(key, &state, ttl))))
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        Box::pin(ready(self.open(session, token)))
    }

    fn keep<'a>(
        &'a self,
        render: &'a RenderKey,
        token: &'a StateToken,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<StateToken>>> {
        Box::pin(ready(self.kept(render, token, ttl)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);

    fn key(session: &SessionId) -> StateKey {
        StateKey {
            session: session.clone(),
            instance: InstanceId(77),
            version: 4,
            tab: None,
        }
    }

    fn stores() -> [SealedStore; 2] {
        let secret = SealingKey::new(1, [7; 32]);
        [
            SealedStore::signed(vec![secret.clone()]),
            SealedStore::encrypted(vec![secret]),
        ]
    }

    fn flip(token: &StateToken, at: usize) -> StateToken {
        let mut bytes = URL_SAFE_NO_PAD.decode(token.as_str()).unwrap();
        let at = at.min(bytes.len() - 1);
        bytes[at] ^= 1;
        StateToken::new(URL_SAFE_NO_PAD.encode(bytes))
    }

    #[tokio::test]
    async fn a_state_round_trips_through_its_token() {
        for store in stores() {
            let session = SessionId::generate();

            let token = store
                .save(&key(&session), Bytes::from_static(b"cart: 2 pears"), HOUR)
                .await
                .unwrap();
            let stored = store.load(&session, &token).await.unwrap().unwrap();

            assert_eq!(stored.state, "cart: 2 pears");
            assert_eq!(stored.key, key(&session));
        }
    }

    #[tokio::test]
    async fn an_encrypted_token_hides_the_state_and_a_signed_one_does_not() {
        let [signed, encrypted] = stores();
        let session = SessionId::generate();
        let state = Bytes::from_static(b"secret plan");

        let readable = signed.save(&key(&session), state.clone(), HOUR).await.unwrap();
        let hidden = encrypted.save(&key(&session), state, HOUR).await.unwrap();

        let contains = |token: &StateToken| {
            URL_SAFE_NO_PAD
                .decode(token.as_str())
                .unwrap()
                .windows(11)
                .any(|window| window == b"secret plan")
        };
        assert!(contains(&readable));
        assert!(!contains(&hidden));
    }

    #[tokio::test]
    async fn a_changed_token_is_refused() {
        for store in stores() {
            let session = SessionId::generate();
            let token = store
                .save(&key(&session), Bytes::from_static(b"count=1"), HOUR)
                .await
                .unwrap();
            let length = URL_SAFE_NO_PAD.decode(token.as_str()).unwrap().len();

            for at in [0, 2, 10, length / 2, length - 1] {
                let error = store.load(&session, &flip(&token, at)).await.unwrap_err();
                assert_eq!(error.kind(), ErrorKind::Forbidden, "byte {at}");
            }
            for junk in ["", "!!!", "AQ", "AgE"] {
                let error = store.load(&session, &StateToken::new(junk)).await.unwrap_err();
                assert_eq!(error.kind(), ErrorKind::Forbidden, "{junk}");
            }
        }
    }

    #[tokio::test]
    async fn a_token_of_one_kind_is_refused_by_a_store_of_the_other() {
        let [signed, encrypted] = stores();
        let session = SessionId::generate();
        let token = signed
            .save(&key(&session), Bytes::from_static(b"x"), HOUR)
            .await
            .unwrap();

        assert_eq!(
            encrypted.load(&session, &token).await.unwrap_err().kind(),
            ErrorKind::Forbidden
        );
    }

    #[test]
    fn a_token_of_every_format_opens_as_it_was() {
        let keys = || vec![SealingKey::new(1, [7; 32])];
        let session = SessionId::new("0123456789abcdef0123456789abcdef");
        for store in [
            SealedStore::signed(keys()),
            SealedStore::encrypted(keys()),
            SealedStore::for_sessions(keys(), false),
            SealedStore::for_sessions(keys(), true),
        ] {
            let format = store.format();
            let written = store.seal(&key(&session), b"cart: 2 pears", Duration::MAX);
            let kept = crate::fixtures::kept(&format!("sealed-token-{format}.txt"), written.as_str().as_bytes());
            let kept = StateToken::new(String::from_utf8(kept).unwrap());

            let stored = store.open(&session, &kept).unwrap().expect("the token opens");
            assert_eq!(stored.key, key(&session), "format {format}");
            assert_eq!(stored.state, "cart: 2 pears", "format {format}");
            if !store.encrypt {
                assert_eq!(
                    written, kept,
                    "format {format}: a change to the layout needs a new format"
                );
            }
        }
    }

    #[tokio::test]
    async fn a_token_of_a_newer_format_has_expired() {
        for store in stores() {
            let session = SessionId::generate();
            let token = store
                .save(&key(&session), Bytes::from_static(b"x"), HOUR)
                .await
                .unwrap();
            for format in [NEWEST + 1, u8::MAX] {
                let mut bytes = URL_SAFE_NO_PAD.decode(token.as_str()).unwrap();
                bytes[0] = format;
                let newer = StateToken::new(URL_SAFE_NO_PAD.encode(bytes));
                assert_eq!(store.load(&session, &newer).await.unwrap(), None, "{format}");
                assert_eq!(store.instance_of(&session, &newer), None, "{format}");
            }
        }
    }

    #[tokio::test]
    async fn another_session_finds_nothing() {
        for store in stores() {
            let token = store
                .save(&key(&SessionId::generate()), Bytes::from_static(b"x"), HOUR)
                .await
                .unwrap();

            assert_eq!(store.load(&SessionId::generate(), &token).await.unwrap(), None);
        }
    }

    #[tokio::test]
    async fn an_expired_token_finds_nothing() {
        for store in stores() {
            let session = SessionId::generate();
            let token = store
                .save(&key(&session), Bytes::from_static(b"x"), Duration::ZERO)
                .await
                .unwrap();

            assert_eq!(store.load(&session, &token).await.unwrap(), None);
            assert_eq!(store.instance_of(&session, &token), Some(InstanceId(77)), "still named");
            assert_eq!(
                store.instance_of(&SessionId::generate(), &token),
                None,
                "another session's"
            );
        }
    }

    #[tokio::test]
    async fn keys_rotate() {
        let (old, new) = (SealingKey::generate(1), SealingKey::generate(2));
        let session = SessionId::generate();
        let before = SealedStore::encrypted(vec![old.clone()]);
        let token = before
            .save(&key(&session), Bytes::from_static(b"x"), HOUR)
            .await
            .unwrap();

        let during = SealedStore::encrypted(vec![new.clone(), old]);
        assert!(
            during.load(&session, &token).await.unwrap().is_some(),
            "the old key still opens its tokens"
        );
        let fresh = during
            .save(&key(&session), Bytes::from_static(b"y"), HOUR)
            .await
            .unwrap();
        assert_eq!(
            URL_SAFE_NO_PAD.decode(fresh.as_str()).unwrap()[1],
            2,
            "the new key seals"
        );

        let after = SealedStore::encrypted(vec![new]);
        assert_eq!(
            after.load(&session, &token).await.unwrap(),
            None,
            "a token of a retired key has expired"
        );
    }

    #[tokio::test]
    async fn a_version_left_as_it_was_keeps_its_token_while_it_is_fresh() {
        let old = SealingKey::new(1, [7; 32]);
        let new = SealingKey::new(2, [8; 32]);
        for store in [
            SealedStore::signed(vec![new.clone(), old.clone()]),
            SealedStore::encrypted(vec![new.clone(), old.clone()]),
        ] {
            let session = SessionId::generate();
            let rendered = RenderKey {
                session: session.clone(),
                instance: InstanceId(77),
                version: 4,
                render: 9,
            };
            let token = store
                .save(&key(&session), Bytes::from_static(b"x"), HOUR)
                .await
                .unwrap();
            assert_eq!(store.keep(&rendered, &token, HOUR).await.unwrap(), Some(token.clone()));

            // Half its time is gone: it is sealed anew.
            assert_eq!(store.keep(&rendered, &token, 3 * HOUR).await.unwrap(), None);
            // Another version, or another session, is not the one rendered.
            let other = RenderKey {
                version: 5,
                ..rendered.clone()
            };
            assert_eq!(store.keep(&other, &token, HOUR).await.unwrap(), None);
            let elsewhere = RenderKey {
                session: SessionId::generate(),
                ..rendered.clone()
            };
            assert_eq!(store.keep(&elsewhere, &token, HOUR).await.unwrap(), None);
            // A key that no longer seals: sealed anew with the first.
            let retiring = if store.encrypt {
                SealedStore::encrypted(vec![old.clone()])
            } else {
                SealedStore::signed(vec![old.clone()])
            };
            let sealed_before = retiring
                .save(&key(&session), Bytes::from_static(b"x"), HOUR)
                .await
                .unwrap();
            assert!(store.load(&session, &sealed_before).await.unwrap().is_some());
            assert_eq!(store.keep(&rendered, &sealed_before, HOUR).await.unwrap(), None);
        }
    }

    #[test]
    #[should_panic(expected = "two sealing keys have the id 1")]
    fn key_ids_are_unique() {
        SealedStore::signed(vec![SealingKey::generate(1), SealingKey::generate(1)]);
    }

    #[test]
    fn a_key_keeps_its_secret_out_of_debug_output() {
        assert_eq!(format!("{:?}", SealingKey::new(3, [9; 32])), "SealingKey { id: 3, .. }");
    }
}
