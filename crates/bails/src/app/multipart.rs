//! The `multipart/form-data` body of a submit that brings files (#66): its text parts are the form's fields, and its
//! file parts go, as their bytes come, to Bails' own file fields (#177) or to the application's
//! [`FileParts`](crate::form::FileParts).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use bytes::Bytes;
use http::request::Parts;

use super::renders::Spent;
use super::upload_status::Counted;
use super::{Exchange, Failure, Inner, security};
use crate::ajax::{STATE_FIELD, TOKEN_FIELD, UPLOAD_FIELD};
use crate::form::uploaded_human_size as human_size;
use crate::form::{
    Brought, FileLimits, FilePart, FileSink, GRANT_SEPARATOR, Spool, Stop, UploadedFiles, ValidationError, file_keys,
};
use crate::multipart::{Bounds, Reader, files_at_least};
use crate::state::{hex, random_bytes};
use crate::{BoxError, Error, ErrorKind, InstanceId, RenderKey, SessionKey, StateKey, StateToken, StoredState};

/// The most parts a body may have.
const MAX_PARTS: usize = 1000;

/// The largest the headers of a part may be, in bytes.
const HEADER_SIZE: usize = 8 * 1024;

/// The longest a file's name may be, in bytes, as it comes.
const FILE_NAME: usize = 1024;

/// What a body may hold besides its fields and its files: the parts' boundaries and headers.
const HEADROOM: u64 = 1024 * 1024;

/// What a `multipart/form-data` body brought: its fields, a file's field with the text the application gave in its
/// place, or the id of the file Bails keeps for its file field (#177), the files the application or the fields' limits
/// refused, by their fields' names, the files kept for Bails' file fields, those the application's sinks took and are to
/// keep once the event may reach its component, each with the place of its field, the page instances their grants name,
/// and the render the body spent before its files came (#176).
pub(crate) struct Submitted {
    pub(crate) fields: Vec<(String, String)>,
    pub(crate) refused: Vec<(String, ValidationError)>,
    pub(crate) files: UploadedFiles,
    pub(crate) pending: Vec<(usize, Box<dyn FileSink>)>,
    pub(crate) instances: Vec<InstanceId>,
    pub(crate) spent: Option<SpentEarly>,
    /// The upload, counted until its submit is handled (#1347).
    pub(crate) counted: Option<Counted>,
    /// How much the body brought (#1584).
    pub(crate) brought: Brought,
}

/// The render a body with files spent before the files' bytes came (#176), with the version it is of.
pub(crate) struct SpentEarly {
    pub(crate) stored: StoredState,
    pub(crate) spent: Spent,
    /// The token of the version the render is of.
    pub(crate) token: StateToken,
}

/// The most an event's request may bring (#1584): the application's limits, or those of the form it is sent to, when
/// larger.
pub(crate) struct Ceilings {
    pub(crate) body: usize,
    pub(crate) files: u64,
    pub(crate) file_count: usize,
}

impl Submitted {
    /// What a form body brought: its fields alone.
    pub(crate) fn form(fields: Vec<(String, String)>) -> Self {
        Self {
            fields,
            refused: Vec::new(),
            files: UploadedFiles::default(),
            pending: Vec::new(),
            instances: Vec::new(),
            spent: None,
            counted: None,
            brought: Brought::default(),
        }
    }
}

/// The boundary of the request's body, when it is `multipart/form-data`; a bad request when it says it is, with a
/// boundary missing or longer than RFC 2046 allows.
pub(crate) fn boundary(parts: &Parts) -> Result<Option<String>, Failure> {
    Ok(crate::multipart::boundary(&parts.headers)?)
}

/// Where the bytes of a file part go: to the application's [`FileSink`], to a file of Bails' own file field (#177), or
/// nowhere, for a file refused.
enum Sink<'s> {
    Application(Box<dyn FileSink>),
    Field {
        field: String,
        limits: FileLimits,
        spool: Box<Spool<'s>>,
    },
    Nowhere,
}

/// How many files a file field has, and their bytes, so far.
#[derive(Default)]
struct Tally {
    files: u32,
    bytes: u64,
}

impl Inner {
    /// Reads a `multipart/form-data` body as it comes: its text parts, together no larger than the
    /// [body limit](crate::AppBuilder::body_limit), and its files, together no larger than the
    /// [file limit](crate::AppBuilder::file_limit) and no more than the [number](crate::AppBuilder::file_count_limit)
    /// it takes, once the request proved, with the session's request token among the fields before them, that it
    /// comes from one of the application's pages. The file of a control named with a file field's grant (#177),
    /// `photo~<grant>`, is kept by Bails, within the limits the grant carries and the room the application gives the
    /// files kept at once (#307), as its bytes come; any other goes to the application's
    /// [`FileParts`](crate::form::FileParts). The files are kept only once the whole body came: a failure, or the
    /// request's future dropped, drops them, and gives back the room they took. Those of the application are not kept
    /// here, but once the page, its access and the event's component were asked.
    ///
    /// The limits are `ceilings`, which a form may raise for its own events (#1584).
    ///
    /// When the page's state token came among the fields before the first file, as the client and the forms send it,
    /// the request spends its render there (#176), before the files' bytes go anywhere: a render spent before, a double
    /// submit, ends the body at once, with no file kept.
    pub(super) async fn read_multipart<B>(
        &self,
        exchange: &Exchange,
        body: B,
        boundary: String,
        ceilings: &Ceilings,
    ) -> Result<Submitted, Failure>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        // Bails counts the bytes of the fields and of the files itself; this bounds the parts' headers too.
        let whole = (ceilings.body as u64)
            .saturating_add(ceilings.files)
            .saturating_add(HEADROOM);
        let stream = self.unread_slowed(exchange, body).stream(whole)?;
        let read = Arc::new(AtomicU64::new(0));
        let stream = stream.telling(Arc::clone(&read));
        let declared = stream.declared();
        let bounds = Bounds {
            parts: MAX_PARTS,
            header_size: HEADER_SIZE,
            file_name: FILE_NAME,
        };
        let mut reader = Reader::new(stream, boundary, bounds);
        let mut fields: Vec<(String, String)> = Vec::new();
        let mut refused: Vec<(String, ValidationError)> = Vec::new();
        // The files kept once the event may reach its component, each with the place of its field's text among the fields.
        let mut pending: Vec<(usize, Box<dyn FileSink>)> = Vec::new();
        let mut spooled: Vec<(usize, Box<Spool<'_>>)> = Vec::new();
        let mut tallies: HashMap<String, Tally> = HashMap::new();
        let mut instances: Vec<InstanceId> = Vec::new();
        let mut text = 0usize;
        let mut files = 0u64;
        let mut file_count = 0usize;
        let mut session: Option<SessionKey> = None;
        let mut spent: Option<SpentEarly> = None;
        let mut counted: Option<Counted> = None;
        // Whether the body's length says its files cannot fit in the room left (#307), so none is kept.
        let mut crowded = false;

        while let Some(mut part) = reader.next().await? {
            let name = part.name.clone();
            let Some(file_name) = part.file_name.take() else {
                let mut value = Vec::new();
                while let Some(chunk) = part.chunk().await? {
                    text += chunk.len();
                    if text > ceilings.body {
                        return Err(too_large(format!(
                            "the fields of the body are larger than the limit of {} bytes",
                            ceilings.body
                        )));
                    }
                    value.extend_from_slice(&chunk);
                }
                let value = String::from_utf8(value).map_err(|_| bad_request("a field of the body is not UTF-8"))?;
                fields.push((name, value));
                continue;
            };
            let content_type = part.content_type.clone();

            let first = part.first().await?;
            if first.is_none() && file_name.is_empty() {
                // A file input with no file chosen.
                continue;
            }
            file_count += 1;
            if file_count > ceilings.file_count {
                return Err(too_large(format!(
                    "the body has more files than the limit of {}",
                    ceilings.file_count
                )));
            }
            let key = match &session {
                Some(key) => key.clone(),
                None => {
                    let key = self.prove(exchange, &fields)?;
                    if let Some(early) = self.spend_early(exchange, &fields).await? {
                        if let Spent::Again(_) = early.spent {
                            return Ok(Submitted {
                                spent: Some(early),
                                ..Submitted::form(fields)
                            });
                        }
                        spent = Some(early);
                    }
                    crowded = self.crowded(declared, ceilings.body, &key);
                    counted = fields
                        .iter()
                        .find(|(name, _)| name == UPLOAD_FIELD)
                        .zip(declared)
                        .and_then(|((_, id), total)| {
                            let session = exchange.session_id();
                            self.uploads_read.count(&session, id, Arc::clone(&read), total)
                        });
                    session.insert(key).clone()
                }
            };
            let mut sink = match name.split_once(GRANT_SEPARATOR) {
                Some((field, grant)) => {
                    let granted = security::open_file_grant(&self.secret, &key, field, grant)
                        .and_then(|(instance, limits)| Some((instance, FileLimits::decode(limits)?)));
                    let field = field.to_owned();
                    match granted {
                        None => {
                            refused.push((field, ValidationError::new(file_keys::GRANT)));
                            Sink::Nowhere
                        }
                        // A file of a field refused already goes nowhere.
                        Some(_) if refused.iter().any(|(name, _)| *name == field) => Sink::Nowhere,
                        Some(_) if crowded => {
                            refused.push((field, ValidationError::new(file_keys::NO_ROOM)));
                            Sink::Nowhere
                        }
                        Some((instance, limits)) => {
                            instances.push(instance);
                            let tally = tallies.entry(field.clone()).or_default();
                            tally.files += 1;
                            match limits.max_files {
                                Some(most) if tally.files > most => {
                                    let error = ValidationError::new(file_keys::TOO_MANY).with("count", most);
                                    refused.push((field, error));
                                    Sink::Nowhere
                                }
                                _ => {
                                    let most = limits.max_size.unwrap_or(u64::MAX).min(ceilings.files);
                                    let spool = Box::new(self.uploads.spool(
                                        &file_name,
                                        content_type.as_deref(),
                                        most,
                                        limits,
                                        Some(&key),
                                    ));
                                    Sink::Field { field, limits, spool }
                                }
                            }
                        }
                    }
                }
                None => {
                    let handler = self
                        .file_parts
                        .as_deref()
                        .ok_or_else(|| bad_request("the application takes no files"))?;
                    let started = handler.start(&FilePart {
                        name: &name,
                        file_name: &file_name,
                        content_type: content_type.as_deref(),
                        fields: &fields,
                        session: Some(&key),
                        extensions: &exchange.parts.extensions,
                    });
                    match started {
                        Ok(sink) => Sink::Application(sink),
                        Err(error) => {
                            refused.push((name.clone(), error));
                            Sink::Nowhere
                        }
                    }
                }
            };
            let mut chunk = first;
            while let Some(bytes) = chunk {
                files += bytes.len() as u64;
                if files > ceilings.files {
                    return Err(too_large(format!(
                        "the files of the body are larger than the limit of {} bytes",
                        ceilings.files
                    )));
                }
                let stopped = match &mut sink {
                    Sink::Application(writing) => writing.write(&bytes).map_err(|error| (name.clone(), error)),
                    Sink::Field { field, limits, spool } => {
                        let tally = tallies.entry(field.clone()).or_default();
                        tally.bytes += bytes.len() as u64;
                        match limits.max_total {
                            Some(most) if tally.bytes > most => Err((
                                field.clone(),
                                ValidationError::new(file_keys::TOO_LARGE_TOGETHER).with("size", human_size(most)),
                            )),
                            _ => match spool.write(&bytes) {
                                Ok(()) => Ok(()),
                                Err(stop) => refusal(field, stop)?,
                            },
                        }
                    }
                    Sink::Nowhere => Ok(()),
                };
                if let Err(refusal) = stopped {
                    refused.push(refusal);
                    sink = Sink::Nowhere;
                }
                chunk = part.chunk().await?;
            }
            match sink {
                Sink::Application(mut sink) => match sink.end() {
                    Ok(()) => {
                        fields.push((name, String::new()));
                        pending.push((fields.len() - 1, sink));
                    }
                    Err(error) => refused.push((name, error)),
                },
                Sink::Field { field, mut spool, .. } => match spool.end() {
                    Ok(()) => {
                        fields.push((field, String::new()));
                        spooled.push((fields.len() - 1, spool));
                    }
                    Err(stop) => {
                        if let Err(refused_file) = refusal(&field, stop)? {
                            refused.push(refused_file);
                        }
                    }
                },
                Sink::Nowhere => {}
            }
        }

        let mut kept = Vec::with_capacity(spooled.len());
        for (at, spool) in spooled {
            let id = hex(&random_bytes::<16>());
            fields[at].1.clone_from(&id);
            kept.push((id, (*spool).finish()));
        }
        Ok(Submitted {
            fields,
            refused,
            files: UploadedFiles::new(kept),
            pending,
            instances,
            spent,
            counted,
            brought: Brought {
                body: text,
                files,
                file_count,
            },
        })
    }

    /// Whether a body that says it has `declared` bytes brings, for the session of `key`, more files than the room left
    /// keeps (#307): what is left of its length past what its fields and the headers of its parts may take. Only when
    /// the application takes no files of its own: Bails would keep them all. Counted as a refusal of the room.
    fn crowded(&self, declared: Option<u64>, body: usize, key: &SessionKey) -> bool {
        let (Some(room), Some(declared), None) = (self.uploads.room(), declared, &self.file_parts) else {
            return false;
        };
        let files = files_at_least(declared, body as u64, MAX_PARTS, HEADER_SIZE);
        let crowded = !room.fits(Some(key), files);
        if crowded {
            room.refused();
        }
        crowded
    }

    /// Spends the render of the page's state token among `fields`, if it is there (#176), before the first file of the
    /// body. The version the render's event makes is noted as unsaved, so it is saved as the page was should the body
    /// or the event fail.
    async fn spend_early(
        &self,
        exchange: &Exchange,
        fields: &[(String, String)],
    ) -> Result<Option<SpentEarly>, Failure> {
        let Some((_, token)) = fields.iter().find(|(name, _)| name == STATE_FIELD) else {
            return Ok(None);
        };
        let (token, render) = self.open_render(exchange, token)?;
        let stored = self.load(exchange, &token).await?;
        let spent = self.spend(exchange, &stored.key, render).await?;
        if let Spent::First(version) = &spent {
            let key = StateKey {
                version: *version,
                ..stored.key.clone()
            };
            let render = RenderKey {
                session: stored.key.session.clone(),
                instance: stored.key.instance,
                version: stored.key.version,
                render,
            };
            self.unsaved(exchange, key, stored.state.clone(), render, token.clone());
            self.detach(exchange);
        }
        Ok(Some(SpentEarly { stored, spent, token }))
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

/// The refusal a file field's spool stopped with, as the field's error; a failure of the server fails the request.
fn refusal(field: &str, stop: Stop) -> Result<Result<(), (String, ValidationError)>, Failure> {
    match stop {
        Stop::Refused(error) => Ok(Err((field.to_owned(), error))),
        Stop::NoRoom => Ok(Err((field.to_owned(), ValidationError::new(file_keys::NO_ROOM)))),
        Stop::Failed(error) => Err(Error::new(ErrorKind::Internal, "a file of the body could not be kept")
            .with_source(error)
            .into()),
    }
}

fn bad_request(why: &str) -> Failure {
    Error::new(ErrorKind::BadRequest, why.to_owned()).into()
}

fn too_large(why: String) -> Failure {
    Error::new(ErrorKind::TooLarge, why).into()
}
