//! Sign-ins that outlast the session (#1127): the application's [`SignInStore`], given to
//! [`AppBuilder::sign_in_store`](crate::AppBuilder::sign_in_store), and the cookie that brings a visitor back.

use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use http::{HeaderMap, HeaderValue};
use sha2::{Digest, Sha256};

use super::{AnyData, RequestSession, SessionData, SessionType};
use crate::app::base::BasePath;
use crate::state::{cookie, random_bytes};
use crate::{BoxFuture, Result};

/// The name of the cookie that keeps a sign-in, in [`Mode::Development`](crate::Mode::Development).
pub const SIGN_IN_COOKIE: &str = "bails-sign-in";

/// The name of the cookie that keeps a sign-in, in [`Mode::Production`](crate::Mode::Production).
pub const HOST_SIGN_IN_COOKIE: &str = "__Host-bails-sign-in";

/// The characters of a token in its cookie: 32 bytes in URL-safe base64 without padding.
const TOKEN_LEN: usize = 43;

/// Where an application keeps the sign-ins that outlast the session (#1127). It never sees a token, only its hash.
pub trait SignInStore: Send + Sync + 'static {
    /// The application's session data, the type given to [`AppBuilder::session`](crate::AppBuilder::session).
    type Session: SessionData;

    /// Keeps `token` as a new sign-in of `user`, for `ttl`.
    fn keep<'a>(&'a self, token: &'a TokenHash, user: &'a str, ttl: Duration) -> BoxFuture<'a, Result<()>>;

    /// The user `token` signs in, and the data their new session starts with; `None` for a token that is not kept, has
    /// expired, or whose user may no longer sign in.
    ///
    /// It also keeps `next`, for `ttl`, as a token of the same sign-in: the browser brings it the next time. `token`
    /// stays good for about a minute after its first use, as a browser that opens its tabs again sends it with several
    /// requests at once, each with a `next` of its own.
    fn sign_in<'a>(
        &'a self,
        token: &'a TokenHash,
        next: &'a TokenHash,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<SignedIn<Self::Session>>>>;

    /// Forgets the sign-in of `token`, with every other token of it: at a logout. Nothing for a token that is not kept.
    fn forget<'a>(&'a self, token: &'a TokenHash) -> BoxFuture<'a, Result<()>>;
}

/// Whom a token signs in, and the data of their new session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedIn<S> {
    /// The application's id of the user, as [`EventContext::stay_signed_in`](crate::EventContext::stay_signed_in) got
    /// it.
    pub user: String,
    /// The session's data.
    pub session: S,
}

/// The SHA-256 of a sign-in's token: what a [`SignInStore`] keeps in its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TokenHash([u8; 32]);

impl TokenHash {
    /// Its bytes.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// In lowercase hexadecimal, 64 characters.
impl fmt::Display for TokenHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

/// A new token: its value for the cookie, and its hash for the store.
struct Token {
    value: String,
    hash: TokenHash,
}

impl Token {
    fn generate() -> Self {
        let bytes: [u8; 32] = random_bytes();
        Self {
            value: URL_SAFE_NO_PAD.encode(bytes),
            hash: TokenHash(Sha256::digest(bytes).into()),
        }
    }
}

/// The hash of the token `value` holds; `None` for a value of another form.
fn read_token(value: &str) -> Option<TokenHash> {
    if value.len() != TOKEN_LEN {
        return None;
    }
    let bytes = URL_SAFE_NO_PAD.decode(value).ok()?;
    Some(TokenHash(Sha256::digest(bytes).into()))
}

/// Whom a token signs in, with session data of any type.
type AnySignedIn = SignedIn<Box<dyn AnyData>>;

/// A [`SignInStore`] of any session type.
trait AnyStore: Send + Sync {
    fn keep<'a>(&'a self, token: &'a TokenHash, user: &'a str, ttl: Duration) -> BoxFuture<'a, Result<()>>;

    fn sign_in<'a>(
        &'a self,
        token: &'a TokenHash,
        next: &'a TokenHash,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<AnySignedIn>>>;

    fn forget<'a>(&'a self, token: &'a TokenHash) -> BoxFuture<'a, Result<()>>;
}

impl<T: SignInStore> AnyStore for T {
    fn keep<'a>(&'a self, token: &'a TokenHash, user: &'a str, ttl: Duration) -> BoxFuture<'a, Result<()>> {
        SignInStore::keep(self, token, user, ttl)
    }

    fn sign_in<'a>(
        &'a self,
        token: &'a TokenHash,
        next: &'a TokenHash,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<AnySignedIn>>> {
        Box::pin(async move {
            let signed_in = SignInStore::sign_in(self, token, next, ttl).await?;
            Ok(signed_in.map(|SignedIn { user, session }| SignedIn {
                user,
                session: Box::new(session) as _,
            }))
        })
    }

    fn forget<'a>(&'a self, token: &'a TokenHash) -> BoxFuture<'a, Result<()>> {
        SignInStore::forget(self, token)
    }
}

/// The application's sign-ins: their store, and how long one lasts.
pub(crate) struct SignIns {
    store: Box<dyn AnyStore>,
    ttl: Duration,
    ty: SessionType,
    cookie: Box<str>,
}

impl SignIns {
    pub(crate) fn new<T: SignInStore>(store: T, ttl: Duration) -> Self {
        assert!(ttl.as_secs() > 0, "a sign-in lasts a second at least");
        Self {
            store: Box::new(store),
            ttl,
            ty: SessionType::of::<T::Session>(),
            cookie: SIGN_IN_COOKIE.into(),
        }
    }

    /// The same sign-ins, of an application whose session data is of type `session`, with the cookie's `__Host-` prefix
    /// when `host`, and its name for the application under `base`.
    pub(crate) fn built(mut self, session: Option<SessionType>, host: bool, base: Option<&BasePath>) -> Self {
        assert!(
            session.is_some_and(|session| session.id == self.ty.id),
            "the sign-in store gives sessions of type {}, but the application's are of type {}: see \
             `AppBuilder::session`",
            self.ty.name,
            session.map_or("none", |session| session.name)
        );
        let name = if host { HOST_SIGN_IN_COOKIE } else { SIGN_IN_COOKIE };
        self.cookie = match base {
            Some(base) => format!("{name}.{}", base.cookie_suffix()).into(),
            None => name.into(),
        };
        self
    }

    /// Signs in the visitor who brings a sign-in's token in `headers` and has no kept session: `session` becomes
    /// theirs, under a new id.
    pub(crate) async fn open(&self, headers: &HeaderMap, session: &mut RequestSession) -> Result<Answered> {
        if session.found || session.left_alone {
            return Ok(Answered::default());
        }
        let Some(brought) = cookie(headers, &self.cookie).filter(|value| !value.is_empty()) else {
            return Ok(Answered::default());
        };
        let Some(token) = read_token(brought) else {
            return Ok(Answered::always(Change::Remove));
        };
        let next = Token::generate();
        let Some(signed_in) = self.store.sign_in(&token, &next.hash, self.ttl).await? else {
            return Ok(Answered::always(Change::Remove));
        };
        session.set_own_data(signed_in.session);
        session.renew_for(&signed_in.user);
        Ok(Answered::always(Change::Set(next)))
    }

    /// Keeps and forgets what the request's handlers asked for, before what it did is written.
    pub(crate) async fn complete(&self, headers: &HeaderMap, asked: Asked, answered: &SignInCell) -> Result<()> {
        let issued = match &answered.lock().always {
            Some(Change::Set(token)) => Some(token.hash),
            _ => None,
        };
        let brought = cookie(headers, &self.cookie).and_then(read_token);
        for token in brought.iter().chain(&issued) {
            self.store.forget(token).await?;
        }
        let change = match asked {
            Asked::Stay(user) => {
                let token = Token::generate();
                self.store.keep(&token.hash, &user, self.ttl).await?;
                Change::Set(token)
            }
            Asked::Leave => Change::Remove,
        };
        answered.lock().kept = Some(change);
        Ok(())
    }

    /// Forgets the sign-in a handler asked to keep, as the session it was kept for ended before the request did (#1660).
    pub(crate) async fn take_back(&self, answered: &SignInCell) -> Result<()> {
        let kept = answered.lock().kept.take();
        match kept {
            Some(Change::Set(token)) => self.store.forget(&token.hash).await,
            _ => Ok(()),
        }
    }

    /// The `Set-Cookie` header the answer gets, `kept` or not; `None` when the cookie stays as it is.
    pub(crate) fn header(&self, answered: &SignInCell, kept: bool) -> Option<HeaderValue> {
        let Answered { always, kept: asked } = std::mem::take(&mut *answered.lock());
        let (value, max_age) = match asked.filter(|_| kept).or(always)? {
            Change::Set(token) => (token.value, self.ttl.as_secs()),
            Change::Remove => (String::new(), 0),
        };
        let header = format!(
            "{}={value}; Path=/; Max-Age={max_age}; Secure; HttpOnly; SameSite=Lax",
            self.cookie
        );
        HeaderValue::from_str(&header).ok()
    }
}

/// What a request's handlers asked of the sign-in that outlasts the session.
pub(crate) enum Asked {
    /// To keep one of this user.
    Stay(String),
    /// To forget the one the browser has.
    Leave,
}

/// What an answer does with the sign-in's cookie.
enum Change {
    Set(Token),
    Remove,
}

/// What the request's answer does with the sign-in's cookie.
#[derive(Default)]
pub(crate) struct Answered {
    /// Whatever the answer: the token the request brought was spent, or is none.
    always: Option<Change>,
    /// What its handlers asked for, with an answer that is kept.
    kept: Option<Change>,
}

impl Answered {
    fn always(change: Change) -> Self {
        Self {
            always: Some(change),
            kept: None,
        }
    }

    /// Whether the request signed its visitor in.
    pub(crate) fn signed_in(&self) -> bool {
        matches!(self.always, Some(Change::Set(_)))
    }
}

/// The [`Answered`] of a request, as it is answered.
#[derive(Default)]
pub(crate) struct SignInCell(Mutex<Answered>);

impl SignInCell {
    pub(crate) fn new(answered: Answered) -> Self {
        Self(Mutex::new(answered))
    }

    pub(crate) fn signed_in(&self) -> bool {
        self.lock().signed_in()
    }

    fn lock(&self) -> MutexGuard<'_, Answered> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_reads_back_as_its_hash_and_nothing_else_is_one() {
        let token = Token::generate();
        assert_eq!(token.value.len(), TOKEN_LEN);
        assert_eq!(read_token(&token.value), Some(token.hash));
        assert_eq!(token.hash.to_string().len(), 64);
        for other in [
            "",
            "short",
            &token.value[1..],
            &format!("{}=", token.value),
            &"!".repeat(43),
        ] {
            assert_eq!(read_token(other), None, "{other}");
        }
    }
}
