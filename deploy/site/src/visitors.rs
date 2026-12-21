//! Each visitor's copy of an example's data, so that what one visitor writes no other sees.
//!
//! A visitor is a random number from the operating system's CSPRNG in the cookie `bails-visitor`: 32 hexadecimal
//! digits and nothing else, host-only (no `Domain`), `HttpOnly`, `Secure`, `SameSite=Lax`, and gone when the browser
//! closes (no `Max-Age`). The site keeps the data of a bounded number of visitors, in memory: past it, the one idle
//! longest goes, and so does one idle for [`FORGET_AFTER`]; a visitor whose data went
//! starts again from a fresh copy.
//!
//! A new visitor counts against its address's allowance of new visitors ([`Limits::visitor`]); past it, the request
//! is answered `429`. The requests for Bails' own resources, under `/_bails/`, need no data, and make no visitor.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;
use http::header::{COOKIE, SET_COOKIE};
use http::{Extensions, HeaderValue};

use crate::limits::{ClientAddress, FORGET_AFTER, Limits, too_many};

/// The cookie that holds the visitor's number.
pub const VISITOR_COOKIE: &str = "bails-visitor";

/// A visitor's number, as the cookie holds it.
type VisitorId = [u8; 16];

/// What makes a fresh copy of the data.
type Make<T> = Box<dyn Fn() -> Pin<Box<dyn Future<Output = T> + Send>> + Send + Sync>;

/// The visitors' copies of a `T`, which the middleware [`visit`] puts into each request's extensions. A copy that goes
/// is dropped once the copies' lock is let go, so that what a `T` does as it goes, as deleting a visitor's folder
/// ([`files::Keep`](crate::files::Keep)), never holds the other visitors' requests.
pub struct Visitors<T> {
    make: Make<T>,
    put: fn(T, &mut Extensions),
    limit: usize,
    limits: Arc<Limits>,
    kept: Mutex<HashMap<VisitorId, Kept<T>>>,
}

struct Kept<T> {
    data: T,
    used: Instant,
}

impl<T: Clone + Send + Sync + 'static> Visitors<T> {
    /// The copies of up to `limit` visitors, at least one, each made by `make`; new visitors count against `limits`.
    pub fn new<F, Fut>(limit: usize, limits: Arc<Limits>, make: F) -> Self
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = T> + Send + 'static,
    {
        Self {
            make: Box::new(move || Box::pin(make())),
            put: |data, extensions| {
                extensions.insert(data);
            },
            limit: limit.max(1),
            limits,
            kept: Mutex::default(),
        }
    }

    /// The same copies, which `put` puts into each request's extensions in place of the copy itself: what a request
    /// of the visitor finds of them.
    pub fn put_with(mut self, put: fn(T, &mut Extensions)) -> Self {
        self.put = put;
        self
    }

    /// The copy of `visitor`, when it is kept, marked as used at `now`.
    fn get(&self, visitor: &VisitorId, now: Instant) -> Option<T> {
        let gone;
        {
            let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
            let entry = kept.get_mut(visitor)?;
            if now.saturating_duration_since(entry.used) < FORGET_AFTER {
                entry.used = now;
                return Some(entry.data.clone());
            }
            gone = kept.remove(visitor);
        }
        drop(gone);
        None
    }

    /// Keeps `data` as the copy of `visitor`, used at `now`, making room first.
    fn keep(&self, visitor: VisitorId, data: T, now: Instant) {
        let mut gone = Vec::new();
        {
            let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
            let idle: Vec<VisitorId> = kept
                .iter()
                .filter(|(_, entry)| now.saturating_duration_since(entry.used) >= FORGET_AFTER)
                .map(|(id, _)| *id)
                .collect();
            gone.extend(idle.iter().filter_map(|id| kept.remove(id)));
            while kept.len() >= self.limit {
                let Some(idle) = kept.iter().min_by_key(|(_, entry)| entry.used).map(|(id, _)| *id) else {
                    break;
                };
                gone.extend(kept.remove(&idle));
            }
            kept.insert(visitor, Kept { data, used: now });
        }
        drop(gone);
    }

    /// How many visitors' copies are kept.
    pub fn len(&self) -> usize {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    /// Whether none is.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The middleware that puts the visitor's copy of the data into the request's extensions, where the application finds
/// it before its own (Bails' [`extension`](bails::AppBuilder::extension) adds a value only when the request has none),
/// and starts a new visitor, with its cookie, for a request without a known one.
pub async fn visit<T: Clone + Send + Sync + 'static>(
    State(visitors): State<Arc<Visitors<T>>>,
    mut request: Request,
    next: Next,
) -> Response {
    if request.uri().path().starts_with(bails::ajax::RESOURCES_PATH) {
        return next.run(request).await;
    }
    let now = tokio::time::Instant::now().into_std();
    let known = visitor_of(&request).and_then(|visitor| visitors.get(&visitor, now));
    let (data, new) = match known {
        Some(data) => (data, None),
        None => {
            let address = request
                .extensions()
                .get::<ClientAddress>()
                .copied()
                .unwrap_or_else(|| ClientAddress::of(&request));
            if let Err(wait) = visitors.limits.visitor(address, now) {
                return too_many(wait);
            }
            let mut visitor = [0; 16];
            getrandom::fill(&mut visitor).expect("the operating system gives random bytes");
            let data = (visitors.make)().await;
            visitors.keep(visitor, data.clone(), now);
            (data, Some(visitor))
        }
    };
    (visitors.put)(data, request.extensions_mut());
    let mut response = next.run(request).await;
    if let Some(visitor) = new {
        let cookie = format!(
            "{VISITOR_COOKIE}={}; Path=/; Secure; HttpOnly; SameSite=Lax",
            hex(&visitor)
        );
        response
            .headers_mut()
            .append(SET_COOKIE, HeaderValue::from_str(&cookie).expect("a cookie of ASCII"));
    }
    response
}

/// A key of 32 hexadecimal digits, 128 bits from the operating system's CSPRNG: the name the site gives what it keeps
/// for a visitor, such as the topic of a visitor's tasks (#200), never the visitor's number.
pub fn random_key() -> String {
    let mut key = [0; 16];
    getrandom::fill(&mut key).expect("the operating system gives random bytes");
    hex(&key)
}

/// The visitor whose number the request's cookie holds, when it holds a well-formed one.
fn visitor_of(request: &Request) -> Option<VisitorId> {
    request
        .headers()
        .get_all(COOKIE)
        .iter()
        .filter_map(|header| header.to_str().ok())
        .flat_map(|header| header.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == VISITOR_COOKIE)
        .and_then(|(_, value)| unhex(value))
}

fn hex(bytes: &VisitorId) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<VisitorId> {
    if text.len() != 32 || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0; 16];
    for (n, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * n..2 * n + 2], 16).ok()?;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::limits::Allowance;

    fn visitors(limit: usize) -> Visitors<u32> {
        Visitors::new(limit, Arc::new(Limits::new(Allowance::default())), || async { 0 })
    }

    #[test]
    fn the_visitor_idle_longest_goes_first() {
        let visitors = visitors(2);
        let start = Instant::now();
        visitors.keep([1; 16], 1, start);
        visitors.keep([2; 16], 2, start + Duration::from_secs(1));
        assert_eq!(visitors.get(&[1; 16], start + Duration::from_secs(2)), Some(1));
        visitors.keep([3; 16], 3, start + Duration::from_secs(3));
        assert_eq!(visitors.len(), 2);
        assert_eq!(visitors.get(&[2; 16], start + Duration::from_secs(4)), None);
        assert_eq!(visitors.get(&[1; 16], start + Duration::from_secs(4)), Some(1));
        assert_eq!(visitors.get(&[3; 16], start + Duration::from_secs(4)), Some(3));
    }

    #[test]
    fn an_idle_visitor_is_forgotten() {
        let visitors = visitors(4);
        let start = Instant::now();
        visitors.keep([1; 16], 1, start);
        assert_eq!(visitors.get(&[1; 16], start + FORGET_AFTER), None);
        assert!(visitors.is_empty());
    }

    #[test]
    fn the_cookie_holds_32_hexadecimal_digits() {
        let visitor = [0xab; 16];
        assert_eq!(unhex(&hex(&visitor)), Some(visitor));
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex(&"g".repeat(32)), None);
        let request = Request::builder()
            .header(COOKIE, format!("bails-session=x; {VISITOR_COOKIE}={}", hex(&visitor)))
            .body(axum::body::Body::empty())
            .unwrap();
        assert_eq!(visitor_of(&request), Some(visitor));
    }
}
