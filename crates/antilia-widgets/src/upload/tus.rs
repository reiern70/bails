//! The tus server: the creation of an upload, by `POST` with a field's grant, and its pieces, by `PATCH`, its offset,
//! by `HEAD`, and its termination, by `DELETE`; as the [module](super) says.

use std::io;
use std::time::{Duration, SystemTime};

use bails::{Answer, Error, ErrorKind, Resource, ResourceBody, ResourceContext, Result};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::BytesMut;
use futures_util::StreamExt;
use http::header::{CONTENT_TYPE, LOCATION};
use http::{HeaderName, HeaderValue, Method, StatusCode};
use serde::{Deserialize, Serialize};

use super::grant::Grant;
use super::types::{SIGNATURE_LEN, detect, is_text};
use super::{FileType, Refusal, UploadId, UploadRecord, Uploads, now};

/// The version of tus spoken, in `Tus-Resumable`.
const VERSION: &str = "1.0.0";
/// The content type of the pieces.
const PIECE_TYPE: &str = "application/offset+octet-stream";
/// The header that names what was refused, the key of its text, which the uploader's module shows.
pub(crate) const ERROR_HEADER: &str = "antilia-upload-error";
/// The longest `Upload-Metadata` taken.
const MAX_METADATA: usize = 4096;
/// The longest a file's name, or its type, is kept.
const MAX_NAME: usize = 255;

/// The keys of the texts of the refusals, which the field writes into the page for the uploader's module.
pub(crate) mod keys {
    /// A file larger than the field takes.
    pub(crate) const TOO_LARGE: &str = "antilia-upload-too-large";
    /// A file more than the field takes.
    pub(crate) const TOO_MANY: &str = "antilia-upload-too-many";
    /// Files that hold more bytes together than the field takes.
    pub(crate) const TOO_MUCH: &str = "antilia-upload-too-much";
    /// More uploads unfinished at once than an owner may have.
    pub(crate) const TOO_MANY_AT_ONCE: &str = "antilia-upload-too-many-at-once";
    /// A file of a type the field does not take.
    pub(crate) const WRONG_TYPE: &str = "antilia-upload-wrong-type";
    /// A grant expired, or made for another session.
    pub(crate) const GRANT: &str = "antilia-upload-grant";
    /// No room left to keep the file.
    pub(crate) const NO_ROOM: &str = "antilia-upload-no-room";
    /// An upload the server no longer has, which the uploader started again too often.
    pub(crate) const LOST: &str = "antilia-upload-lost";
}

/// Where uploads start: the path the application mounts them at.
pub(crate) struct Start;

/// The parameters of a start: the field's grant.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct StartParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    grant: Option<String>,
}

impl Resource for Start {
    type Params = StartParams;

    /// The uploader adds the field's grant, itself signed.
    const SEALABLE: bool = false;

    const METHODS: &'static [Method] = &[Method::POST];

    async fn respond(params: StartParams, cx: &ResourceContext<'_>) -> Result<Answer> {
        let uploads = uploads(cx)?;
        Ok(start(uploads, params, cx).unwrap_or_else(|refused| *refused))
    }
}

/// Where an upload's pieces go: below the path of the starts, by its id.
pub(crate) struct Piece;

/// The parameters of an upload's URL: its id, and the grant the uploader adds, which lets the owner's other sessions
/// go on with it.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct PieceParams {
    pub(crate) id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) grant: Option<String>,
}

impl Resource for Piece {
    type Params = PieceParams;

    /// The uploader reads the upload's id, a random one, in the URL.
    const SEALABLE: bool = false;

    const METHODS: &'static [Method] = &[Method::HEAD, Method::PATCH, Method::DELETE, Method::POST];

    const BODY: ResourceBody = ResourceBody::streamed();

    async fn respond(params: PieceParams, cx: &ResourceContext<'_>) -> Result<Answer> {
        let uploads = uploads(cx)?;
        let mut broken = None;
        let answered = piece(uploads, &params, cx, &mut broken).await;
        match (answered, broken) {
            (Err(refused), _) => Ok(*refused),
            (Ok(_), Some(error)) => Err(error),
            (Ok(answer), None) => Ok(answer),
        }
    }
}

/// The uploads the application put into the request's extensions.
fn uploads<'r>(cx: &ResourceContext<'r>) -> Result<&'r Uploads> {
    cx.extension::<Uploads>().ok_or_else(|| {
        Error::new(
            ErrorKind::Internal,
            "the request has no `Uploads` in its extensions: mount them with `AppBuilder::uploads`",
        )
    })
}

/// A refusal, which is answered as it is, boxed as answers are large.
type Refused = Box<Answer>;

/// An answer that gives way to a refusal: `Err` holds it.
type Answered = std::result::Result<Answer, Refused>;

/// An answer of `status`, with no content, as tus answers.
fn answer(status: StatusCode) -> Answer {
    Answer::bytes("text/plain; charset=utf-8", "")
        .with_status(status)
        .header(name("tus-resumable"), HeaderValue::from_static(VERSION))
}

/// A refusal of `status`, whose text is `key`'s, with `why` for those who read the answer.
fn refusal(status: StatusCode, key: &'static str, why: &str) -> Answer {
    Answer::text(why.to_owned())
        .with_status(status)
        .header(name("tus-resumable"), HeaderValue::from_static(VERSION))
        .header(name(ERROR_HEADER), HeaderValue::from_static(key))
}

/// A refusal of `status` without a text of its own, which the uploader may try again, as `409`, or not, as `400`.
fn plain(status: StatusCode, why: &str) -> Answer {
    Answer::text(why.to_owned())
        .with_status(status)
        .header(name("tus-resumable"), HeaderValue::from_static(VERSION))
}

fn name(name: &'static str) -> HeaderName {
    HeaderName::from_static(name)
}

/// `answer` with the header `name` set to `value`.
fn with(answer: Answer, name: &'static str, value: impl ToString) -> Answer {
    let value = HeaderValue::from_str(&value.to_string()).expect("a number or a date is a header's value");
    answer.header(self::name(name), value)
}

/// The answer to an error of the store: no room, or an internal error, which the uploader tries again.
fn failed(error: &io::Error) -> Answer {
    if error.kind() == io::ErrorKind::StorageFull {
        refusal(StatusCode::INSUFFICIENT_STORAGE, keys::NO_ROOM, "no room for the file")
    } else {
        tracing::warn!("an upload could not be kept: {error}");
        plain(StatusCode::INTERNAL_SERVER_ERROR, "the upload could not be kept")
    }
}

/// The header `name`, as text.
fn header<'r>(cx: &ResourceContext<'r>, name: &str) -> Option<&'r str> {
    cx.headers().get(name).and_then(|value| value.to_str().ok())
}

/// A number of bytes as tus writes it: 1 to 18 ASCII digits.
fn number(text: Option<&str>) -> Option<u64> {
    text.filter(|text| (1..=18).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|text| text.parse().ok())
}

/// Refuses a request that does not speak this version of tus.
fn speaks_tus(cx: &ResourceContext<'_>) -> std::result::Result<(), Refused> {
    if header(cx, "tus-resumable") == Some(VERSION) {
        Ok(())
    } else {
        let refused = plain(StatusCode::PRECONDITION_FAILED, "the request does not speak tus 1.0.0");
        Err(Box::new(
            refused.header(name("tus-version"), HeaderValue::from_static(VERSION)),
        ))
    }
}

/// When `record` expires, as `Upload-Expires` writes it.
fn expires(uploads: &Uploads, record: &UploadRecord) -> String {
    let at = uploads.expires(record);
    httpdate::fmt_http_date(SystemTime::UNIX_EPOCH + Duration::from_secs(at))
}

/// Starts an upload: checks the grant with the request's session, the size and the number of files, and keeps the
/// upload, empty.
fn start(uploads: &Uploads, params: StartParams, cx: &ResourceContext<'_>) -> Answered {
    speaks_tus(cx)?;
    uploads.sweep_now_and_then();
    let now = now();
    let session = cx.session_key();
    let grant = session
        .as_ref()
        .zip(params.grant.as_deref())
        .and_then(|(session, grant)| Grant::open(grant, uploads.key(), session.as_str()))
        .filter(|grant| grant.expires > now)
        .ok_or_else(|| {
            refusal(
                StatusCode::FORBIDDEN,
                keys::GRANT,
                "the grant is expired, or another session's",
            )
        })?;
    let session = session.expect("a grant opens with a session").to_string();
    if cx.headers().contains_key("upload-defer-length") {
        return Err(Box::new(plain(
            StatusCode::BAD_REQUEST,
            "the size of the file must be told at once",
        )));
    }
    let length = number(header(cx, "upload-length"))
        .ok_or_else(|| plain(StatusCode::BAD_REQUEST, "Upload-Length is not a number of bytes"))?;
    let metadata = metadata(header(cx, "upload-metadata").unwrap_or_default())
        .ok_or_else(|| plain(StatusCode::BAD_REQUEST, "Upload-Metadata is malformed"))?;
    if length > grant.max_size {
        let refused = refusal(StatusCode::PAYLOAD_TOO_LARGE, keys::TOO_LARGE, "the file is too large");
        return Err(Box::new(with(refused, "tus-max-size", grant.max_size)));
    }

    if let Err(refused) = uploads
        .admit(&session, &grant, Some(length), now)
        .map_err(|error| failed(&error))?
    {
        let status = match refused {
            Refusal::TooMuch | Refusal::TooMuchTogether(_) => StatusCode::PAYLOAD_TOO_LARGE,
            Refusal::NoRoom => StatusCode::INSUFFICIENT_STORAGE,
            _ => StatusCode::FORBIDDEN,
        };
        return Err(Box::new(refusal(
            status,
            refused.key(),
            "the field takes no more files, or the owner no more uploads or bytes, or the server no more bytes",
        )));
    }

    let named = |key: &str| {
        metadata
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    };
    let mut record = UploadRecord {
        id: UploadId::generate(),
        session,
        owner: grant.owner,
        field: grant.field,
        context: grant.context,
        name: file_name(named("filename").unwrap_or_default()),
        content_type: content_type(named("filetype").unwrap_or_default()),
        told_type: content_type(named("filetype").unwrap_or_default()),
        modified: number(named("lastmodified")).unwrap_or(0),
        length,
        offset: 0,
        max_size: grant.max_size,
        types: grant.types,
        detected: None,
        typed: false,
        created: now,
        touched: now,
    };
    if length == 0 {
        told(&mut record, b"")?;
    }
    uploads.store().create(&record).map_err(|error| failed(&error))?;
    let location = cx
        .url_of_resource::<Piece>(&PieceParams {
            id: record.id.to_string(),
            grant: None,
        })
        .map_err(|error| {
            tracing::warn!("{error}");
            plain(StatusCode::INTERNAL_SERVER_ERROR, "the upload has no URL")
        })?;
    let created = with(answer(StatusCode::CREATED), "upload-offset", 0);
    let created = with(created, "upload-expires", expires(uploads, &record));
    Ok(with(created, LOCATION.as_str(), location))
}

/// Answers a request about an upload: its offset, a piece, or its end. A piece that breaks off leaves its error in
/// `broken`, once the bytes that came before it are kept.
async fn piece(
    uploads: &Uploads,
    params: &PieceParams,
    cx: &ResourceContext<'_>,
    broken: &mut Option<Error>,
) -> Answered {
    speaks_tus(cx)?;
    uploads.sweep_now_and_then();
    let method = match (cx.method(), header(cx, "x-http-method-override")) {
        (&Method::POST, Some(method)) if method.trim().eq_ignore_ascii_case("PATCH") => Method::PATCH,
        (&Method::POST, _) => {
            let refused = plain(StatusCode::METHOD_NOT_ALLOWED, "an upload takes no POST");
            return Err(Box::new(
                refused.header(http::header::ALLOW, HeaderValue::from_static("HEAD, PATCH, DELETE")),
            ));
        }
        (method, _) => method.clone(),
    };
    let gone = || plain(StatusCode::NOT_FOUND, "there is no such upload");
    let id = UploadId::parse(&params.id).ok_or_else(gone)?;
    let session = cx.session_key().map(|key| key.to_string());
    let grant = session
        .as_deref()
        .zip(params.grant.as_deref())
        .and_then(|(session, grant)| Grant::open(grant, uploads.key(), session));
    let mine = |record: &UploadRecord| {
        (Some(&record.session) == session.as_ref() || grant.as_ref().is_some_and(|grant| grant.goes_on_with(record)))
            && !uploads.expired(record, now())
    };
    let record = uploads.store().record(&id).map_err(|error| failed(&error))?;
    let record = record.filter(mine).ok_or_else(gone)?;
    if method == Method::HEAD {
        let told = with(answer(StatusCode::OK), "upload-offset", record.offset);
        let told = with(told, "upload-length", record.length);
        return Ok(with(told, "upload-expires", expires(uploads, &record)));
    }

    // Read before the upload is locked, so a client that stalls does not keep it from its next request.
    let mut bytes = BytesMut::new();
    if method == Method::PATCH {
        match cx.body_stream() {
            Ok(body) => {
                let mut body = uploads.wrapped(body, &record);
                while broken.is_none() && bytes.len() as u64 <= record.length {
                    match body.next().await {
                        Some(Ok(piece)) => bytes.extend_from_slice(&piece),
                        Some(Err(error)) => *broken = Some(error),
                        None => break,
                    }
                }
            }
            Err(error) => *broken = Some(error),
        }
    }

    let _busy = uploads
        .lock(&id)
        .ok_or_else(|| plain(StatusCode::LOCKED, "the upload is in use"))?;
    let mut record = uploads
        .store()
        .record(&id)
        .map_err(|error| failed(&error))?
        .filter(mine)
        .ok_or_else(gone)?;
    if method == Method::DELETE {
        uploads.store().delete(&id).map_err(|error| failed(&error))?;
        return Ok(answer(StatusCode::NO_CONTENT));
    }

    let content_type = header(cx, CONTENT_TYPE.as_str()).unwrap_or_default();
    if !content_type.to_ascii_lowercase().starts_with(PIECE_TYPE) {
        return Err(Box::new(plain(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "a piece is application/offset+octet-stream",
        )));
    }
    let offset = number(header(cx, "upload-offset"))
        .ok_or_else(|| plain(StatusCode::BAD_REQUEST, "Upload-Offset is not a number of bytes"))?;
    if offset != record.offset {
        let conflict = plain(StatusCode::CONFLICT, "the upload is not at that offset");
        return Err(Box::new(with(conflict, "upload-offset", record.offset)));
    }
    let end = offset + bytes.len() as u64;
    if end > record.length {
        return Err(Box::new(plain(
            StatusCode::BAD_REQUEST,
            "the piece goes past the file's size",
        )));
    }
    if record.length > record.max_size {
        uploads.store().delete(&id).map_err(|error| failed(&error))?;
        return Err(Box::new(refusal(
            StatusCode::PAYLOAD_TOO_LARGE,
            keys::TOO_LARGE,
            "the file is too large",
        )));
    }

    uploads
        .store()
        .write(&id, offset, &bytes)
        .map_err(|error| failed(&error))?;
    let checked = check_type(uploads, &mut record, offset, &bytes);
    if let Err(refused) = checked {
        uploads.store().delete(&id).map_err(|error| failed(&error))?;
        return Err(refused);
    }
    record.offset = end;
    record.touched = now();
    if record.is_finished() {
        show_type(&mut record);
    }
    uploads.store().update(&record).map_err(|error| failed(&error))?;
    let done = with(answer(StatusCode::NO_CONTENT), "upload-offset", record.offset);
    Ok(with(done, "upload-expires", expires(uploads, &record)))
}

/// Checks the type of the file once its first bytes came, then each piece of a text: `bytes` came at `offset`, and
/// are written. A refusal when the field does not take what the file shows.
fn check_type(
    uploads: &Uploads,
    record: &mut UploadRecord,
    offset: u64,
    bytes: &[u8],
) -> std::result::Result<(), Refused> {
    let end = offset + bytes.len() as u64;
    let needed = record.length.min(SIGNATURE_LEN);
    if !record.typed && end >= needed {
        let head = if offset == 0 {
            bytes[..usize::try_from(needed).expect("a signature's length fits")].to_vec()
        } else {
            let needed = usize::try_from(needed).expect("a signature's length fits");
            uploads
                .store()
                .read(&record.id, 0, needed)
                .map_err(|error| failed(&error))?
        };
        record.detected = detect(&head, needed == record.length);
        record.typed = true;
    }
    if record.typed && record.detected == Some(FileType::Text) {
        let before = if offset == 0 {
            Vec::new()
        } else {
            let from = offset.saturating_sub(3);
            let len = usize::try_from(offset - from).expect("three bytes fit");
            uploads
                .store()
                .read(&record.id, from, len)
                .map_err(|error| failed(&error))?
        };
        if !is_text(&before, bytes, end == record.length) {
            record.detected = None;
        }
    }
    taken(record)
}

/// Tells the type of an empty file, which is text.
fn told(record: &mut UploadRecord, head: &[u8]) -> std::result::Result<(), Refused> {
    record.detected = detect(head, true);
    record.typed = true;
    taken(record)
}

/// Whether `record`'s type, once told, is not one the field takes.
pub(crate) fn wrong_type(record: &UploadRecord) -> bool {
    !record.types.is_empty()
        && record.typed
        && !record.detected.is_some_and(|detected| record.types.contains(&detected))
}

/// Gives a finished upload the content type its content shows, when it shows one: a text keeps the type of text the
/// browser told, as `text/csv`.
pub(crate) fn show_type(record: &mut UploadRecord) {
    if let Some(detected) = record.detected
        && !(detected == FileType::Text && record.content_type.starts_with("text/"))
    {
        record.content_type = detected.mime().to_owned();
    }
}

/// Refuses a file whose type, once told, is not one the field takes.
fn taken(record: &UploadRecord) -> std::result::Result<(), Refused> {
    if wrong_type(record) {
        Err(Box::new(refusal(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            keys::WRONG_TYPE,
            "the field does not take this kind of file",
        )))
    } else {
        Ok(())
    }
}

/// The pairs of `Upload-Metadata`: each key, and its value in base64, or none, separated by commas. `None` when it is
/// malformed, too long, or names a key twice.
fn metadata(text: &str) -> Option<Vec<(String, String)>> {
    if text.len() > MAX_METADATA {
        return None;
    }
    let mut pairs: Vec<(String, String)> = Vec::new();
    for pair in text.split(',').map(str::trim).filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once(' ').unwrap_or((pair, ""));
        let value = String::from_utf8(STANDARD.decode(value.trim()).ok()?).ok()?;
        if key.is_empty() || pairs.iter().any(|(known, _)| known == key) {
            return None;
        }
        pairs.push((key.to_owned(), value));
    }
    Some(pairs)
}

/// A file's name as it is kept: its last segment, without control characters, trimmed and at most 255 characters;
/// `upload` for none.
pub(crate) fn file_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last.chars().filter(|c| !c.is_control()).take(MAX_NAME).collect();
    let clean = clean.trim();
    if clean.is_empty() || clean == "." || clean == ".." {
        "upload".to_owned()
    } else {
        clean.to_owned()
    }
}

/// A file's type as the browser told it, when it looks like one; `application/octet-stream` otherwise.
pub(crate) fn content_type(told: &str) -> String {
    let valid = !told.is_empty()
        && told.len() <= MAX_NAME
        && told.contains('/')
        && told.bytes().all(|byte| byte.is_ascii_graphic() || byte == b' ');
    if valid {
        told.to_ascii_lowercase()
    } else {
        "application/octet-stream".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_is_keys_with_values_in_base64() {
        assert_eq!(
            metadata("filename QcOxby50eHQ=,filetype dGV4dC9wbGFpbg==,empty"),
            Some(vec![
                ("filename".into(), "Año.txt".into()),
                ("filetype".into(), "text/plain".into()),
                ("empty".into(), String::new()),
            ])
        );
        assert_eq!(metadata(""), Some(Vec::new()));
        assert_eq!(metadata("a YQ==,a Yg=="), None, "a key twice");
        assert_eq!(metadata("a not-base64!"), None);
        assert_eq!(metadata(&"a,".repeat(3000)), None, "too long");
    }

    #[test]
    fn a_name_keeps_its_last_segment_and_a_type_must_look_like_one() {
        assert_eq!(file_name("../../etc/passwd"), "passwd");
        assert_eq!(file_name("C:\\fotos\\playa.jpg"), "playa.jpg");
        assert_eq!(file_name(" a\u{0}b.txt "), "ab.txt");
        assert_eq!(file_name(".."), "upload");
        assert_eq!(file_name(""), "upload");
        assert_eq!(file_name(&"x".repeat(300)).len(), 255);
        assert_eq!(content_type("Image/PNG"), "image/png");
        assert_eq!(content_type("nonsense"), "application/octet-stream");
        assert_eq!(content_type("text/html\r\nX: y"), "application/octet-stream");
    }

    #[test]
    fn a_number_of_bytes_is_digits_only() {
        assert_eq!(number(Some("0")), Some(0));
        assert_eq!(number(Some("1048576")), Some(1_048_576));
        for wrong in ["", "-1", "1e3", " 1", "1234567890123456789"] {
            assert_eq!(number(Some(wrong)), None, "{wrong}");
        }
    }
}
