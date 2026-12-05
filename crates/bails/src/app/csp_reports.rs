//! Bails' own endpoint for the reports of Content Security Policy violations (#183), `/_bails/csp-report`, when the
//! policy asks for it with [`Csp::log_reports`](crate::headers::Csp::log_reports).
//!
//! Browsers post a report for each violation: `application/csp-report`, as `report-uri` sends it, or
//! `application/reports+json`, as the Reporting API does. Each one is logged with `tracing`, target `bails::csp`, at
//! `WARN`: the page, the directive, what was blocked and where, each cut short and without controls, as anyone can
//! post here. The body is at most [`BODY_LIMIT`] bytes, and the endpoint takes at most [`BURST`] reports at once and
//! [`PER_MINUTE`] a minute on each server; it drops the rest, and logs how many it dropped. It answers `204` with no
//! body: nothing of a report is ever written back.

use std::sync::Mutex;
use std::time::Instant;

use bytes::Bytes;
use http::header::{ALLOW, CONTENT_TYPE};
use http::request::Parts;
use http::{HeaderValue, Method, Response, StatusCode};
use http_body_util::{BodyExt, Limited};
use serde_json::Value;

use crate::{Body, BoxError};

/// The largest report taken, in bytes.
pub(crate) const BODY_LIMIT: usize = 8 * 1024;

/// How many reports the endpoint takes at once.
pub(crate) const BURST: u32 = 20;

/// How many reports a minute the endpoint takes, after a burst.
pub(crate) const PER_MINUTE: u32 = 60;

/// How long a value of a report is in the log, at most, in characters.
const FIELD_LIMIT: usize = 256;

/// How many reports of one body are logged, at most.
const REPORTS_PER_BODY: usize = 10;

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
        let reporting_api = match kind.as_deref() {
            Some("application/csp-report" | "application/json") => false,
            Some("application/reports+json") => true,
            _ => return status(StatusCode::UNSUPPORTED_MEDIA_TYPE),
        };
        let body = match Limited::new(body, BODY_LIMIT).collect().await {
            Ok(body) => body.to_bytes(),
            Err(_) => return status(StatusCode::PAYLOAD_TOO_LARGE),
        };
        let Some(dropped) = self.take() else {
            return status(StatusCode::TOO_MANY_REQUESTS);
        };
        let Ok(json) = serde_json::from_slice::<Value>(&body) else {
            return status(StatusCode::BAD_REQUEST);
        };
        let reports = if reporting_api {
            json.as_array()
                .map(|reports| {
                    reports
                        .iter()
                        .filter(|report| report.get("type").and_then(Value::as_str) == Some("csp-violation"))
                        .filter_map(|report| report.get("body"))
                        .take(REPORTS_PER_BODY)
                        .map(Report::of_reporting_api)
                        .collect()
                })
                .unwrap_or_default()
        } else {
            json.get("csp-report")
                .map(|report| vec![Report::of_csp_report(report)])
                .unwrap_or_default()
        };
        for report in reports {
            report.log(dropped);
        }
        status(StatusCode::NO_CONTENT)
    }

    /// Takes a token, if the bucket has one: gives how many reports were dropped since the last one taken.
    fn take(&self) -> Option<u64> {
        let mut bucket = self.bucket.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = Instant::now();
        let refill = now.duration_since(bucket.at).as_secs_f64() * f64::from(PER_MINUTE) / 60.0;
        bucket.tokens = (bucket.tokens + refill).min(f64::from(BURST));
        bucket.at = now;
        if bucket.tokens < 1.0 {
            bucket.dropped += 1;
            return None;
        }
        bucket.tokens -= 1.0;
        Some(std::mem::take(&mut bucket.dropped))
    }

    #[cfg(test)]
    fn age(&self, by: std::time::Duration) {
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
            document: field("document-uri"),
            directive,
            blocked: field("blocked-uri"),
            source: source(
                &field("source-file"),
                report.get("line-number"),
                report.get("column-number"),
            ),
            disposition: field("disposition"),
        }
    }

    /// A report of the Reporting API: the `body` of `{"type": "csp-violation", "body": {"documentURL": …}}`.
    fn of_reporting_api(body: &Value) -> Self {
        let field = |name: &str| field(body, name);
        Self {
            document: field("documentURL"),
            directive: field("effectiveDirective"),
            blocked: field("blockedURL"),
            source: source(&field("sourceFile"), body.get("lineNumber"), body.get("columnNumber")),
            disposition: field("disposition"),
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

/// `file:line:column`, as far as the report says.
fn source(file: &str, line: Option<&Value>, column: Option<&Value>) -> String {
    let mut source = file.to_owned();
    for number in [line, column].into_iter().flatten().filter_map(Value::as_u64) {
        source.push(':');
        source.push_str(&number.to_string());
    }
    source
}

/// `text` without controls, cut to [`FIELD_LIMIT`] characters.
fn clean(text: &str) -> String {
    let mut cleaned: String = text.chars().filter(|c| !c.is_control()).take(FIELD_LIMIT).collect();
    if text.chars().filter(|c| !c.is_control()).nth(FIELD_LIMIT).is_some() {
        cleaned.push('…');
    }
    cleaned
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
    use super::*;

    fn post(kind: &str) -> Parts {
        Request::post(crate::headers::REPORT_PATH)
            .header(CONTENT_TYPE, kind)
            .body(())
            .unwrap()
            .into_parts()
            .0
    }

    use http::Request;

    async fn answer(reports: &CspReports, kind: &str, body: &str) -> StatusCode {
        let body = http_body_util::Full::new(Bytes::copy_from_slice(body.as_bytes()));
        reports.answer(&post(kind), body).await.status()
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
        reports.age(std::time::Duration::from_secs(2));
        assert_eq!(
            reports.take(),
            Some(2),
            "a second brings a token back, and the count of the dropped"
        );
        assert_eq!(reports.take(), Some(0));
        assert_eq!(reports.take(), None);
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
    }
}
