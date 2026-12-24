//! The letters a visitor types once before the demos take their files (#1179), as Advanced Widgets' demo asks them: the
//! panel of the demos that take files, which asks until the session answered it, and the request listener that refuses
//! files from any other session, before their bodies are read. The demos are open to everybody, so that this, rather
//! than signing in, keeps robots from filling the server: whatever the way of the file, a form, Ajax, or a piece of a
//! resumable upload. Open to everybody in [`Mode::Development`], unless
//! [`AskingInDevelopment`].

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use bails::app::ClientAddress;
use bails::lifecycle::{RequestInfo, RequestListener, Resolved};
use bails::{Args, Error, ErrorKind, EventContext, Mode, Result, current};
use http::Method;
use http::header::CONTENT_TYPE;
use serde::{Deserialize, Serialize};

use crate::Kept;
use crate::captcha::{self, CaptchaImage, CaptchaParams};
use crate::frame::{Framed, UPLOAD_GATE, text, text_with};

/// The path the pieces of the resumable uploads are sent to.
pub const RESUMABLE_UPLOADS: &str = "/resumable-uploads";

/// The failed answers from an address that block it.
pub const MAXIMUM_FAILURES: u32 = 10;

/// How long an address stays blocked, and how long its failures are remembered.
pub const BLOCKED: Duration = Duration::from_secs(30 * 60);

/// The most addresses remembered: beyond, the one that failed longest ago goes.
const MAXIMUM_ADDRESSES: usize = 10_000;

/// Makes the panel ask the letters in development too, as in production, for the tests that need its components' paths.
#[derive(Clone, Copy, Debug, Default)]
pub struct AskingInDevelopment;

/// Refuses, with `403`, the requests that bring files from a session that may not send them.
pub struct UploadGate;

impl RequestListener for UploadGate {
    fn resolved(&self, request: &RequestInfo<'_>) -> Result<()> {
        let content_type = request
            .header(CONTENT_TYPE.as_str())
            .and_then(|value| value.to_str().ok());
        if brings_files(request.method(), content_type, request.resolved()) && !is_open() {
            return Err(Error::new(ErrorKind::Forbidden, "type the letters of the image first"));
        }
        Ok(())
    }
}

/// Whether a request by `method`, with a body of `content_type`, for what Bails `resolved` it to, brings files: a
/// `multipart/form-data` body, or a piece of a resumable upload.
pub fn brings_files(method: &Method, content_type: Option<&str>, resolved: &Resolved) -> bool {
    if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return false;
    }
    let multipart = content_type.is_some_and(|kind| {
        kind.trim_start()
            .get(..10)
            .is_some_and(|start| start.eq_ignore_ascii_case("multipart/"))
    });
    let resumable = matches!(resolved, Resolved::Resource { route, .. }
        if route.strip_prefix(RESUMABLE_UPLOADS).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')));
    multipart || resumable
}

/// Whether the session of the current request may send files: in development, unless [`AskingInDevelopment`], and
/// once it typed the letters.
pub fn is_open() -> bool {
    current::request().is_some_and(|request| {
        (request.mode() == Mode::Development && request.extension::<AskingInDevelopment>().is_none())
            || request.session::<Kept>().is_ok_and(|kept| kept.person)
    })
}

/// The failed answers, by the address they came from.
#[derive(Clone, Debug, Default)]
pub struct Attempts(Arc<Mutex<HashMap<Option<IpAddr>, Failures>>>);

#[derive(Clone, Copy, Debug)]
struct Failures {
    count: u32,
    last: Instant,
}

impl Attempts {
    /// How long `address` must wait before it may answer again, at `now`: zero when it may.
    pub fn retry_after(&self, address: Option<IpAddr>, now: Instant) -> Duration {
        let attempts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match attempts.get(&address) {
            Some(failures) if failures.count >= MAXIMUM_FAILURES => {
                BLOCKED.saturating_sub(now.saturating_duration_since(failures.last))
            }
            _ => Duration::ZERO,
        }
    }

    /// Counts a failed answer from `address` at `now`.
    pub fn failed(&self, address: Option<IpAddr>, now: Instant) {
        let mut attempts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !attempts.contains_key(&address)
            && attempts.len() >= MAXIMUM_ADDRESSES
            && let Some(oldest) = attempts
                .iter()
                .min_by_key(|(_, failures)| failures.last)
                .map(|(oldest, _)| *oldest)
        {
            attempts.remove(&oldest);
        }
        let failures = attempts.entry(address).or_insert(Failures { count: 0, last: now });
        if now.saturating_duration_since(failures.last) >= BLOCKED {
            failures.count = 0;
        }
        failures.count += 1;
        failures.last = now;
    }
}

/// What the panel of the letters keeps of a page.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GateState {
    /// The token of the letters asked.
    pub token: String,
    /// What the visitor typed.
    #[serde(skip)]
    pub answer: String,
    /// Why the last answer was refused, in the visitor's language.
    pub error: Option<String>,
}

impl GateState {
    /// The panel of a new page, asking letters unless the session may send files already.
    pub fn of_page() -> Self {
        Self {
            token: if is_open() { String::new() } else { captcha::issue() },
            ..Self::default()
        }
    }

    /// Asks other letters, with the field of the answer empty.
    pub fn renew(&mut self) {
        self.token = captcha::issue();
        self.answer.clear();
    }
}

/// The URL of the image of the letters `state`'s page asks, drawn light when its theme is dark.
pub fn image_url<S: Framed>(state: &S) -> String {
    let frame = state.frame();
    let params = CaptchaParams {
        t: frame.gate.token.clone(),
        dark: frame.theme.is_dark().unwrap_or(false),
    };
    current::request()
        .and_then(|request| request.url_of_resource::<CaptchaImage>(&params).ok())
        .unwrap_or_default()
}

/// Shows other letters.
pub fn another<S: Framed>(state: &mut S, cx: &mut EventContext<'_>) {
    let gate = &mut state.frame_mut().gate;
    gate.renew();
    gate.error = None;
    cx.add(&UPLOAD_GATE);
}

/// Answers the letters: right, the session may send files and the panel goes; wrong, or blocked after too many
/// failures, the panel tells why and asks other letters.
pub fn answer<S: Framed>(state: &mut S, cx: &mut EventContext<'_>) {
    let attempts = cx.extension::<Attempts>().cloned().unwrap_or_default();
    let address = cx.extension::<ClientAddress>().map(|client| client.0);
    let now = Instant::now();
    let gate = &mut state.frame_mut().gate;
    let wait = attempts.retry_after(address, now);
    if !wait.is_zero() {
        let minutes = wait.as_secs().div_ceil(60);
        gate.error = Some(text_with("upload-gate-wait", &Args::new().with("minutes", minutes)));
    } else if captcha::answer(&gate.token, &gate.answer) {
        gate.error = None;
        if let Ok(mut kept) = cx.session::<Kept>() {
            kept.person = true;
        }
    } else {
        if !gate.answer.trim().is_empty() {
            attempts.failed(address, now);
        }
        gate.error = Some(text("captcha-letters-wrong"));
    }
    gate.renew();
    cx.add(&UPLOAD_GATE);
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn files_come_in_multipart_bodies_and_pieces_of_resumable_uploads() {
        let page = Resolved::Page {
            page: "showcase::UploadPage",
            route: Arc::from("/upload"),
        };
        let pieces = |route: &str| Resolved::Resource {
            resource: "antilia_widgets::upload::tus::Piece",
            route: Arc::from(route),
        };
        let form = Some("multipart/form-data; boundary=x");
        assert!(brings_files(&Method::POST, form, &page));
        assert!(brings_files(&Method::POST, Some(" Multipart/Mixed"), &page));
        assert!(!brings_files(&Method::GET, form, &page));
        assert!(!brings_files(
            &Method::POST,
            Some("application/x-www-form-urlencoded"),
            &page
        ));
        assert!(!brings_files(&Method::POST, None, &page));
        assert!(brings_files(&Method::PATCH, None, &pieces("/resumable-uploads/{id}")));
        assert!(brings_files(&Method::POST, None, &pieces("/resumable-uploads")));
        assert!(!brings_files(&Method::HEAD, None, &pieces("/resumable-uploads/{id}")));
        assert!(!brings_files(
            &Method::POST,
            None,
            &pieces("/resumable-uploads-elsewhere")
        ));
    }

    #[test]
    fn too_many_failures_block_an_address_for_a_while() {
        let (attempts, start) = (Attempts::default(), Instant::now());
        let address = Some(IpAddr::from([192, 0, 2, 1]));
        for _ in 0..MAXIMUM_FAILURES - 1 {
            attempts.failed(address, start);
        }
        assert_eq!(attempts.retry_after(address, start), Duration::ZERO);
        attempts.failed(address, start);
        assert_eq!(attempts.retry_after(address, start), BLOCKED);
        assert_eq!(attempts.retry_after(None, start), Duration::ZERO, "another address");
        let later = start + Duration::from_secs(60);
        assert_eq!(attempts.retry_after(address, later), BLOCKED - Duration::from_secs(60));
        let after = start + BLOCKED;
        assert_eq!(attempts.retry_after(address, after), Duration::ZERO);
        attempts.failed(address, after);
        assert_eq!(
            attempts.retry_after(address, after),
            Duration::ZERO,
            "the old failures forgotten"
        );
    }
}
