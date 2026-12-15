//! Bails' own endpoint for the reports of Content Security Policy violations (#183), `/_bails/csp-report`, when the
//! policy asks for it with [`Csp::log_reports`](crate::headers::Csp::log_reports).
//!
//! Browsers post a report for each violation, `application/csp-report`, as `report-uri` sends it; or batches of them,
//! `application/reports+json`, as the Reporting API sends them to the policy's group of `report-to` (#202). Each
//! `csp-violation` is logged with `tracing`, target `bails::csp`, at `WARN`: the page, the directive, what was blocked
//! and where, each cut short and without controls, and each URL without its query and fragment, as anyone can post
//! here and a URL's query may hold a key. The reports of other kinds of the Reporting API, which browsers send only to
//! the group `default`, are not logged.
//!
//! A report is at most [`BODY_LIMIT`] bytes, a batch [`BATCH_LIMIT`]; the body comes within [`READ_DEADLINE`], when
//! the runtime gives a [`Timer`]. The endpoint logs at most [`BURST`] reports at once and [`PER_MINUTE`] a minute on
//! each server, and [`REPORTS_PER_BODY`] of a batch: a body takes one before it is read, and each report of it logged
//! after the first one more. It drops the rest, and logs how many it dropped. It answers `204` with no body: nothing of
//! a report is ever written back.

use std::pin::pin;
use std::sync::Mutex;
use std::time::Duration;

use crate::clock::Instant;

use bytes::Bytes;
use futures_util::future::{Either, select};
use http::header::{ALLOW, CONTENT_TYPE};
use http::request::Parts;
use http::{HeaderValue, Method, Response, StatusCode};
use serde_json::Value;

use crate::push::Timer;
use crate::request_body::Unread;
use crate::{Body, BoxError, ErrorKind};

/// The largest report of `report-uri` taken, in bytes.
pub(crate) const BODY_LIMIT: usize = 8 * 1024;

/// The largest batch of the Reporting API taken, in bytes. Chrome sends every report it holds for the group in one
/// body, up to a hundred, of about 800 bytes each with Bails' policy.
pub(crate) const BATCH_LIMIT: usize = 128 * 1024;

/// How long a body may take to come whole.
pub(crate) const READ_DEADLINE: Duration = Duration::from_secs(10);

/// How many reports the endpoint takes at once.
pub(crate) const BURST: u32 = 20;

/// How many reports a minute the endpoint takes, after a burst.
pub(crate) const PER_MINUTE: u32 = 60;

/// How long a value of a report is in the log, at most, in characters.
const FIELD_LIMIT: usize = 256;

/// How many reports of one body are logged, at most.
pub(crate) const REPORTS_PER_BODY: usize = 10;

/// The reports taken: a bucket of [`BURST`] tokens, filled at [`PER_MINUTE`].
pub(crate) struct CspReports {
    bucket: Mutex<Bucket>,
}

struct Bucket {
    tokens: f64,
    at: Instant,
    /// The reports dropped since the last one logged.
    dropped: u64,
}

impl Default for CspReports {
    fn default() -> Self {
        Self {
            bucket: Mutex::new(Bucket {
                tokens: f64::from(BURST),
                at: Instant::now(),
                dropped: 0,
            }),
        }
    }
}

/// What a body holds, as its `Content-Type` says.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// One report of `report-uri`.
    Report,
    /// A batch of the Reporting API.
    Batch,
}

impl CspReports {
    /// Answers the post of a report.
    pub(crate) async fn answer<B>(&self, parts: &Parts, body: B) -> Response<Body>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        if parts.method != Method::POST {
            let mut response = status(StatusCode::METHOD_NOT_ALLOWED);
            response.headers_mut().insert(ALLOW, HeaderValue::from_static("POST"));
            return response;
        }
        let kind = parts
            .headers
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .map(|kind| kind.trim().to_ascii_lowercase());
        let (kind, limit) = match kind.as_deref() {
            Some("application/csp-report" | "application/json") => (Kind::Report, BODY_LIMIT),
            Some("application/reports+json") => (Kind::Batch, BATCH_LIMIT),
            _ => return status(StatusCode::UNSUPPORTED_MEDIA_TYPE),
        };
        // A token before the body is read: as many bodies are read at once as the bucket holds, at most.
        if self.take(1) == 0 {
            self.drop_reports(1);
            return status(StatusCode::TOO_MANY_REQUESTS);
        }
        let read = Unread::new(parts, body, Duration::ZERO).whole(limit as u64);
        let read = match parts.extensions.get::<Timer>() {
            Some(timer) => match select(pin!(read), timer.sleep(READ_DEADLINE)).await {
                Either::Left((read, _)) => read,
                Either::Right(_) => return status(StatusCode::REQUEST_TIMEOUT),
            },
            None => read.await,
        };
        let body = match read {
            Ok(body) => body,
            Err(error) if error.kind() == ErrorKind::TooLarge => return status(StatusCode::PAYLOAD_TOO_LARGE),
            Err(_) => return status(StatusCode::BAD_REQUEST),
        };
        let Ok(json) = serde_json::from_slice::<Value>(&body) else {
            return status(StatusCode::BAD_REQUEST);
        };
        let reports: Vec<&Value> = match kind {
            Kind::Batch => json
                .as_array()
                .map(|reports| {
                    reports
                        .iter()
                        .filter(|report| report.get("type").and_then(Value::as_str) == Some("csp-violation"))
                        .filter_map(|report| report.get("body"))
                        .collect()
                })
                .unwrap_or_default(),
            Kind::Report => json.get("csp-report").into_iter().collect(),
        };
        // The first report has the body's token; each other one takes one of its own.
        let wanted = reports.len().min(REPORTS_PER_BODY);
        let logged = match wanted {
            0 => 0,
            wanted => 1 + self.take(u32::try_from(wanted - 1).unwrap_or(u32::MAX)) as usize,
        };
        let mut dropped = self.dropped();
        for report in &reports[..logged] {
            let report = match kind {
                Kind::Batch => Report::of_reporting_api(report),
                Kind::Report => Report::of_csp_report(report),
            };
            report.log(std::mem::take(&mut dropped));
        }
        self.drop_reports((reports.len() - logged) as u64 + dropped);
        status(StatusCode::NO_CONTENT)
    }

    /// Takes up to `count` tokens, as many as the bucket has: gives how many it took.
    fn take(&self, count: u32) -> u32 {
        let mut bucket = self.bucket.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = Instant::now();
        let refill = now.duration_since(bucket.at).as_secs_f64() * f64::from(PER_MINUTE) / 60.0;
        bucket.tokens = (bucket.tokens + refill).min(f64::from(BURST));
        bucket.at = now;
        let taken = bucket.tokens.floor().min(f64::from(count));
        bucket.tokens -= taken;
        // A whole number from 0 to `count`: the cast loses nothing.
        taken as u32
    }

    /// Counts `count` reports more as dropped.
    fn drop_reports(&self, count: u64) {
        let mut bucket = self.bucket.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        bucket.dropped = bucket.dropped.saturating_add(count);
    }

    /// How many reports were dropped since the last one logged, which the next one logged says.
    fn dropped(&self) -> u64 {
        let mut bucket = self.bucket.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        std::mem::take(&mut bucket.dropped)
    }

    #[cfg(test)]
    fn age(&self, by: Duration) {
        let mut bucket = self.bucket.lock().unwrap();
        bucket.at -= by;
    }
}

/// What the log says of a report.
#[derive(Debug, Default, PartialEq, Eq)]
struct Report {
    document: String,
    directive: String,
    blocked: String,
    source: String,
    disposition: String,
}

impl Report {
    /// A report of `report-uri`: `{"csp-report": {"document-uri": …}}`.
    fn of_csp_report(report: &Value) -> Self {
        let field = |name: &str| field(report, name);
        let directive = match field("effective-directive") {
            directive if directive.is_empty() => field("violated-directive"),
            directive => directive,
        };
        Self {
            document: url_field(report, "document-uri"),
            directive,
            blocked: url_field(report, "blocked-uri"),
            source: source(
                &url_field(report, "source-file"),
                report.get("line-number"),
                report.get("column-number"),
            ),
            disposition: field("disposition"),
        }
    }

    /// A report of the Reporting API: the `body` of `{"type": "csp-violation", "body": {"documentURL": …}}`.
    fn of_reporting_api(body: &Value) -> Self {
        Self {
            document: url_field(body, "documentURL"),
            directive: field(body, "effectiveDirective"),
            blocked: url_field(body, "blockedURL"),
            source: source(
                &url_field(body, "sourceFile"),
                body.get("lineNumber"),
                body.get("columnNumber"),
            ),
            disposition: field(body, "disposition"),
        }
    }

    fn log(&self, dropped: u64) {
        tracing::warn!(
            target: "bails::csp",
            document = %self.document,
            directive = %self.directive,
            blocked = %self.blocked,
            source = %self.source,
            disposition = %self.disposition,
            dropped,
            "the Content Security Policy refused something a page asked for"
        );
    }
}

/// The value `name` of `report`, cut to [`FIELD_LIMIT`] characters, controls left out; empty when there is none.
fn field(report: &Value, name: &str) -> String {
    match report.get(name) {
        Some(Value::String(text)) => clean(text),
        Some(Value::Number(number)) => clean(&number.to_string()),
        _ => String::new(),
    }
}

/// The URL `name` of `report` as [`field`] gives it, without its query, its fragment and the user and password before
/// its host: a page's URL may hold the key of a state or of a link, which the log does not keep.
fn url_field(report: &Value, name: &str) -> String {
    let Some(Value::String(url)) = report.get(name) else {
        return String::new();
    };
    let url = url.split(['?', '#']).next().unwrap_or_default();
    let url = match url.split_once("://") {
        Some((scheme, rest)) => {
            let authority = rest.split('/').next().unwrap_or_default();
            match authority.rfind('@') {
                Some(at) => format!("{scheme}://{}", &rest[at + 1..]),
                None => url.to_owned(),
            }
        }
        None => url.to_owned(),
    };
    clean(&url)
}

/// `file:line:column`, as far as the report says.
fn source(file: &str, line: Option<&Value>, column: Option<&Value>) -> String {
    let mut source = file.to_owned();
    for number in [line, column].into_iter().flatten().filter_map(Value::as_u64) {
        source.push(':');
        source.push_str(&number.to_string());
    }
    source
}

/// `text` without controls and the characters that turn or hide text, such as the marks of bidirectional text, which
/// could make a line of the log read as another; cut to [`FIELD_LIMIT`] characters.
fn clean(text: &str) -> String {
    let kept = || text.chars().filter(|c| !c.is_control() && !is_format(*c));
    let mut cleaned: String = kept().take(FIELD_LIMIT).collect();
    if kept().nth(FIELD_LIMIT).is_some() {
        cleaned.push('…');
    }
    cleaned
}

/// Whether `c` is a character of Unicode's format controls that turns or hides text: the marks and overrides of
/// bidirectional text, the zero-width ones and the byte order mark.
fn is_format(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
    )
}

/// An answer with `status` and no body.
fn status(status: StatusCode) -> Response<Body> {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = status;
    response
        .headers_mut()
        .insert(http::header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[cfg(test)]
mod tests {
    use http::Request;
    use http_body::Frame;

    use super::*;

    fn post(kind: &str) -> Parts {
        Request::post(crate::headers::REPORT_PATH)
            .header(CONTENT_TYPE, kind)
            .body(())
            .unwrap()
            .into_parts()
            .0
    }

    async fn answer(reports: &CspReports, kind: &str, body: &str) -> StatusCode {
        let body = http_body_util::Full::new(Bytes::copy_from_slice(body.as_bytes()));
        reports.answer(&post(kind), body).await.status()
    }

    impl CspReports {
        fn tokens(&self) -> f64 {
            self.bucket.lock().unwrap().tokens
        }

        fn dropped_now(&self) -> u64 {
            self.bucket.lock().unwrap().dropped
        }
    }

    /// A batch of the Reporting API with `count` reports of `kind`, each about as long as Chrome's with Bails' policy.
    fn batch(kind: &str, count: usize) -> String {
        let policy = "default-src 'self'; script-src 'self' 'nonce-AAAAAAAAAAAAAAAAAAAAAA=='; ".repeat(6);
        let report = format!(
            r#"{{"age": 1, "type": "{kind}", "url": "https://app.example/", "user_agent": "Chrome", "body": {{
                "documentURL": "https://app.example/", "effectiveDirective": "style-src-attr", "blockedURL": "inline",
                "originalPolicy": "{policy}", "disposition": "enforce"}}}}"#
        );
        format!("[{}]", vec![report; count].join(", "))
    }

    #[tokio::test]
    async fn both_kinds_of_reports_are_taken_and_answered_with_nothing() {
        let reports = CspReports::default();
        let legacy = r#"{"csp-report": {"document-uri": "https://app.example/orders", "violated-directive":
            "script-src-elem", "blocked-uri": "inline", "line-number": 4, "disposition": "enforce"}}"#;
        assert_eq!(
            answer(&reports, "application/csp-report", legacy).await,
            StatusCode::NO_CONTENT
        );
        let api = r#"[{"type": "csp-violation", "body": {"documentURL": "https://app.example/", "effectiveDirective":
            "style-src-attr", "blockedURL": "inline", "disposition": "report"}}]"#;
        assert_eq!(
            answer(&reports, "application/reports+json", api).await,
            StatusCode::NO_CONTENT
        );

        let response = reports
            .answer(
                &post("application/csp-report"),
                http_body_util::Full::new(Bytes::from_static(b"{}")),
            )
            .await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(response.headers().get(CONTENT_TYPE), None);
    }

    #[tokio::test]
    async fn what_is_not_a_report_is_refused() {
        let reports = CspReports::default();
        assert_eq!(
            answer(&reports, "text/html", "{}").await,
            StatusCode::UNSUPPORTED_MEDIA_TYPE
        );
        assert_eq!(
            answer(&reports, "application/csp-report", "<b>").await,
            StatusCode::BAD_REQUEST
        );
        let large = format!(
            "{{\"csp-report\": {{\"document-uri\": \"{}\"}}}}",
            "a".repeat(BODY_LIMIT)
        );
        assert_eq!(
            answer(&reports, "application/csp-report", &large).await,
            StatusCode::PAYLOAD_TOO_LARGE
        );

        let get = Request::get(crate::headers::REPORT_PATH)
            .body(())
            .unwrap()
            .into_parts()
            .0;
        let response = reports.answer(&get, http_body_util::Empty::<Bytes>::new()).await;
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(response.headers()[ALLOW], "POST");
    }

    #[tokio::test]
    async fn a_batch_may_be_larger_than_a_report_within_its_own_limit() {
        let reports = CspReports::default();
        let fourteen = batch("csp-violation", 14);
        assert!(fourteen.len() > BODY_LIMIT, "{}", fourteen.len());
        assert_eq!(
            answer(&reports, "application/reports+json", &fourteen).await,
            StatusCode::NO_CONTENT
        );

        let reports = CspReports::default();
        let mut large = batch("csp-violation", 1);
        large.insert_str(1, &format!("\"{}\", ", "a".repeat(BATCH_LIMIT)));
        assert_eq!(
            answer(&reports, "application/reports+json", &large).await,
            StatusCode::PAYLOAD_TOO_LARGE
        );
    }

    #[tokio::test]
    async fn a_batch_logs_ten_reports_at_most_each_for_a_token() {
        let reports = CspReports::default();
        assert_eq!(
            answer(&reports, "application/reports+json", &batch("csp-violation", 15)).await,
            StatusCode::NO_CONTENT
        );
        assert_eq!(reports.tokens().round(), f64::from(BURST) - 10.0);
        assert_eq!(reports.dropped_now(), 5, "the five beyond ten are counted");

        assert_eq!(
            answer(&reports, "application/reports+json", &batch("csp-violation", 10)).await,
            StatusCode::NO_CONTENT
        );
        assert!(reports.tokens() < 1.0);
        assert_eq!(
            reports.dropped_now(),
            0,
            "the next one logged said how many were dropped"
        );
        assert_eq!(
            answer(&reports, "application/reports+json", &batch("csp-violation", 3)).await,
            StatusCode::TOO_MANY_REQUESTS
        );
        assert_eq!(reports.dropped_now(), 1);
    }

    #[tokio::test]
    async fn other_kinds_of_the_reporting_api_are_not_logged() {
        let reports = CspReports::default();
        let mut others = batch("deprecation", 3);
        others.pop();
        others.push_str(", ");
        others.push_str(&batch("intervention", 2)[1..]);
        assert_eq!(
            answer(&reports, "application/reports+json", &others).await,
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            reports.tokens().round(),
            f64::from(BURST) - 1.0,
            "the body's token only"
        );
        assert_eq!(reports.dropped_now(), 0);
        assert_eq!(
            answer(&reports, "application/reports+json", r#"{"csp-report": {}}"#).await,
            StatusCode::NO_CONTENT,
            "a batch is an array"
        );
    }

    #[tokio::test]
    async fn a_flood_of_reports_is_dropped_and_counted() {
        let reports = CspReports::default();
        for _ in 0..BURST {
            assert_eq!(
                answer(&reports, "application/csp-report", "{}").await,
                StatusCode::NO_CONTENT
            );
        }
        assert_eq!(
            answer(&reports, "application/csp-report", "{}").await,
            StatusCode::TOO_MANY_REQUESTS
        );
        assert_eq!(
            answer(&reports, "application/csp-report", "{}").await,
            StatusCode::TOO_MANY_REQUESTS
        );
        assert_eq!(reports.dropped(), 2);
        reports.age(Duration::from_secs(2));
        assert_eq!(reports.take(5), 2, "a second brings a token back");
        assert_eq!(reports.take(1), 0);
        reports.drop_reports(u64::MAX);
        reports.drop_reports(1);
        assert_eq!(reports.dropped(), u64::MAX, "the count saturates");
    }

    /// The parts of a post of a batch, with Tokio's timer, as `bails-axum` gives it.
    fn timed() -> Parts {
        let mut parts = post("application/reports+json");
        parts
            .extensions
            .insert(Timer::new(|duration| Box::pin(tokio::time::sleep(duration))));
        parts
    }

    #[tokio::test(start_paused = true)]
    async fn a_body_that_does_not_come_within_its_deadline_is_dropped() {
        let reports = CspReports::default();
        let never = http_body_util::StreamBody::new(futures_util::stream::pending::<
            std::result::Result<Frame<Bytes>, std::convert::Infallible>,
        >());
        let started = tokio::time::Instant::now();
        assert_eq!(
            reports.answer(&timed(), never).await.status(),
            StatusCode::REQUEST_TIMEOUT
        );
        assert_eq!(started.elapsed(), READ_DEADLINE);

        let slow = http_body_util::StreamBody::new(futures_util::stream::unfold((), |()| async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            Some((
                Ok::<_, std::convert::Infallible>(Frame::data(Bytes::from_static(b" "))),
                (),
            ))
        }));
        assert_eq!(
            reports.answer(&timed(), slow).await.status(),
            StatusCode::REQUEST_TIMEOUT,
            "a byte a second does not hold the endpoint longer"
        );

        let whole = http_body_util::Full::new(Bytes::from(batch("csp-violation", 1)));
        assert_eq!(reports.answer(&timed(), whole).await.status(), StatusCode::NO_CONTENT);
    }

    #[test]
    fn the_values_of_a_report_are_cut_and_lose_their_controls() {
        let report = serde_json::json!({
            "document-uri": format!("https://app.example/\n{}", "x".repeat(300)),
            "violated-directive": "script-src",
            "effective-directive": "script-src-attr",
            "blocked-uri": "inline",
            "source-file": "https://app.example/",
            "line-number": 12,
            "column-number": 3,
        });
        let report = Report::of_csp_report(&report);
        assert_eq!(report.directive, "script-src-attr");
        assert_eq!(report.source, "https://app.example/:12:3");
        assert!(!report.document.contains('\n'));
        assert_eq!(report.document.chars().count(), FIELD_LIMIT + 1);
        assert!(report.document.ends_with('…'));

        let turned = serde_json::json!({
            "effectiveDirective": "style-src-attr\u{202E}\u{2066}tpircs",
            "disposition": "enforce\u{200B}\u{FEFF}\u{061C}",
        });
        let turned = Report::of_reporting_api(&turned);
        assert_eq!(turned.directive, "style-src-attrtpircs");
        assert_eq!(turned.disposition, "enforce");
    }

    #[test]
    fn the_urls_of_a_report_lose_their_query_fragment_and_user() {
        let legacy = serde_json::json!({
            "document-uri": "https://app.example/orders?s=STATE&e=more.click~KEY#top",
            "blocked-uri": "https://user:secret@cdn.example/lib.js?v=1",
            "source-file": "https://app.example/app.js#x",
            "referrer": "https://elsewhere.example/?q=private",
        });
        let report = Report::of_csp_report(&legacy);
        assert_eq!(report.document, "https://app.example/orders");
        assert_eq!(report.blocked, "https://cdn.example/lib.js");
        assert_eq!(report.source, "https://app.example/app.js");

        let api = serde_json::json!({
            "documentURL": "https://app.example/p?s=STATE",
            "blockedURL": "inline",
            "sourceFile": "https://a@app.example/x.js?k=1",
            "referrer": "https://elsewhere.example/?q=private",
            "sample": "secret()",
            "originalPolicy": "script-src 'nonce-SECRET'",
        });
        let report = Report::of_reporting_api(&api);
        assert_eq!(report.document, "https://app.example/p");
        assert_eq!(report.blocked, "inline");
        assert_eq!(report.source, "https://app.example/x.js");
        let logged = format!("{report:?}");
        for kept_out in ["STATE", "private", "secret", "SECRET", "k=1"] {
            assert!(!logged.contains(kept_out), "{kept_out}: {logged}");
        }
    }
}
