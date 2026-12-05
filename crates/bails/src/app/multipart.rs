//! The `multipart/form-data` body of a submit that brings files (#66): its text parts are the form's fields, and its
//! file parts go to the application's [`FileParts`](crate::form::FileParts) as their bytes come.

use bytes::Bytes;
use http::StatusCode;
use http::header::CONTENT_TYPE;
use http::request::Parts;
use http_body_util::BodyExt;

use super::{Exchange, Failure, Inner, security};
use crate::ajax::TOKEN_FIELD;
use crate::form::{FilePart, FileSink, ValidationError};
use crate::{BoxError, Error, ErrorKind, SessionKey};

/// The most parts a body may have.
const MAX_PARTS: usize = 1000;

/// What a body may hold besides its fields and its files: the parts' boundaries and headers.
const HEADROOM: u64 = 1024 * 1024;

/// What a `multipart/form-data` body brought: its fields, a file's field with the text the application gave in its
/// place, and the files the application refused, by their fields' names.
pub(crate) struct Submitted {
    pub(crate) fields: Vec<(String, String)>,
    pub(crate) refused: Vec<(String, ValidationError)>,
}

/// The boundary of the request's body, when it is `multipart/form-data`.
pub(crate) fn boundary(parts: &Parts) -> Option<String> {
    let kind = parts.headers.get(CONTENT_TYPE)?.to_str().ok()?;
    multer::parse_boundary(kind).ok()
}

impl Inner {
    /// Reads a `multipart/form-data` body as it comes: its text parts, together no larger than the
    /// [body limit](crate::AppBuilder::body_limit), and its files, together no larger than the
    /// [file limit](crate::AppBuilder::file_limit), each to the application's
    /// [`FileParts`](crate::form::FileParts) once the request proved,
    /// with the session's request token among the fields before it, that it comes from one of the application's
    /// pages. The files are kept only once the whole body came: a failure drops them.
    pub(super) async fn read_multipart<B>(
        &self,
        exchange: &Exchange,
        body: B,
        boundary: String,
    ) -> Result<Submitted, Failure>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        let stream = body.into_data_stream();
        // Bails counts the bytes of the fields and of the files itself; this bounds the parts' headers too.
        let whole = (self.body_limit as u64)
            .saturating_add(self.file_limit)
            .saturating_add(HEADROOM);
        let constraints = multer::Constraints::new().size_limit(multer::SizeLimit::new().whole_stream(whole));
        let mut multipart = multer::Multipart::with_constraints(stream, boundary, constraints);
        let mut fields: Vec<(String, String)> = Vec::new();
        let mut refused = Vec::new();
        // The files kept once the whole body came, each with the place of its field's text among the fields.
        let mut pending: Vec<(usize, Box<dyn FileSink>)> = Vec::new();
        let mut text = 0usize;
        let mut files = 0u64;
        let mut count = 0usize;
        let mut session: Option<SessionKey> = None;

        while let Some(mut part) = multipart.next_field().await.map_err(malformed)? {
            count += 1;
            if count > MAX_PARTS {
                return Err(too_large(format!("the body has more than {MAX_PARTS} parts")));
            }
            let name = part
                .name()
                .ok_or_else(|| bad_request("a part of the body has no name"))?
                .to_owned();
            let Some(file_name) = part.file_name().map(str::to_owned) else {
                let mut value = Vec::new();
                while let Some(chunk) = part.chunk().await.map_err(malformed)? {
                    text += chunk.len();
                    if text > self.body_limit {
                        return Err(too_large(format!(
                            "the fields of the body are larger than the application's limit of {} bytes",
                            self.body_limit
                        )));
                    }
                    value.extend_from_slice(&chunk);
                }
                let value = String::from_utf8(value).map_err(|_| bad_request("a field of the body is not UTF-8"))?;
                fields.push((name, value));
                continue;
            };
            let content_type = part.content_type().map(ToString::to_string);

            let mut first = part.chunk().await.map_err(malformed)?;
            while first.as_ref().is_some_and(Bytes::is_empty) {
                first = part.chunk().await.map_err(malformed)?;
            }
            if first.is_none() && file_name.is_empty() {
                // A file input with no file chosen.
                continue;
            }
            let key = match &session {
                Some(key) => key.clone(),
                None => session.insert(self.prove(exchange, &fields)?).clone(),
            };
            let handler = self
                .file_parts
                .as_deref()
                .ok_or_else(|| bad_request("the application takes no files"))?;
            let started = handler.start(&FilePart {
                name: &name,
                file_name: &file_name,
                content_type: content_type.as_deref(),
                fields: &fields,
                session: &key,
                extensions: &exchange.parts.extensions,
            });
            let mut sink = match started {
                Ok(sink) => Some(sink),
                Err(error) => {
                    refused.push((name.clone(), error));
                    None
                }
            };
            let mut chunk = first;
            while let Some(bytes) = chunk {
                files += bytes.len() as u64;
                if files > self.file_limit {
                    return Err(too_large(format!(
                        "the files of the body are larger than the application's limit of {} bytes",
                        self.file_limit
                    )));
                }
                if let Some(writing) = sink.as_mut()
                    && let Err(error) = writing.write(&bytes)
                {
                    refused.push((name.clone(), error));
                    sink = None;
                }
                chunk = part.chunk().await.map_err(malformed)?;
            }
            if let Some(mut sink) = sink {
                match sink.end() {
                    Ok(()) => {
                        fields.push((name, String::new()));
                        pending.push((fields.len() - 1, sink));
                    }
                    Err(error) => refused.push((name, error)),
                }
            }
        }

        for (at, sink) in pending {
            fields[at].1 = sink.finish().map_err(|error| {
                Error::new(ErrorKind::Internal, "a file of the body could not be kept").with_source(error)
            })?;
        }
        Ok(Submitted { fields, refused })
    }

    /// Checks, before the first file of a body goes anywhere, that the request brought its session and the session's
    /// request token among `fields`; the session's key.
    fn prove(&self, exchange: &Exchange, fields: &[(String, String)]) -> Result<SessionKey, Failure> {
        if exchange.new_session() {
            return Err(Error::new(ErrorKind::Expired, "the request brought no session").into());
        }
        let token = fields
            .iter()
            .find(|(name, _)| name == TOKEN_FIELD)
            .map(|(_, value)| value.as_str());
        if !token.is_some_and(|token| security::is_request_token(&self.secret, &exchange.session_id(), token)) {
            return Err(Error::new(
                ErrorKind::Forbidden,
                "the request token is missing or wrong, or comes after a file",
            )
            .into());
        }
        exchange
            .session
            .key()
            .ok_or_else(|| Error::new(ErrorKind::Expired, "the request brought no session").into())
    }
}

fn bad_request(why: &str) -> Failure {
    Error::new(ErrorKind::BadRequest, why.to_owned()).into()
}

fn too_large(why: String) -> Failure {
    Failure {
        error: Error::new(ErrorKind::BadRequest, why),
        status: StatusCode::PAYLOAD_TOO_LARGE,
        allow: None,
        logged: false,
    }
}

/// A body that is no `multipart/form-data`, or larger than the limits allow, or that broke off.
fn malformed(error: multer::Error) -> Failure {
    match error {
        multer::Error::StreamSizeExceeded { limit } => too_large(format!(
            "the body is larger than the application's limits of {limit} bytes"
        )),
        error => Error::new(ErrorKind::BadRequest, "cannot read the request's multipart body")
            .with_source(error)
            .into(),
    }
}
