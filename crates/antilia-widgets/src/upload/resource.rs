//! The field that uploads to a resource (#407), Advanced Widgets' `UploadToResourceField`: its files go, without a
//! form, to the field's own resource while the page goes on, and the server hears how the upload ended.
//!
//! The module posts the files as `multipart/form-data` to the field's resource `upload`, which reads them within the
//! field's limits and gives them to [`on_receive`](UploadToResourceField::on_receive). Its answer holds a receipt of
//! the files, sealed for the session; the module sends it back with the event [`UPLOADED_EVENT`], whose handler opens
//! it and calls [`on_success`](UploadToResourceField::on_success), so the files the handler hears of are those the
//! server received. A failure, a refusal before sending and a cancel go by the same event to
//! [`on_failure`](UploadToResourceField::on_failure) and [`on_cancel`](UploadToResourceField::on_cancel).

use std::fmt;
use std::future::ready;
use std::sync::OnceLock;

use bails::multipart::{Files, MultipartLimits};
use bails::{
    Answer, Args, BoxFuture, Component, Error, ErrorKind, Event, EventContext, Head, Markup, NamedRef, Params,
    RenderContext, ResourceBody, ResourceContext, Result, UploadedFile,
};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use http::{Method, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use super::field::human_size;
use super::now;
use super::picker::{self, ChosenFile, Design, Drawn, NATIVE_CLASS, WRAPPER};
use super::types::FileType;
use crate::button::{ButtonSize, ButtonVariant};
use crate::look::Look;
use crate::{assets, modules};

/// The event the module sends once an upload ended, with `outcome`: `done` and its `receipt`, `failed` and its
/// `status` and `reason`, `refused` and its `reason`, or `canceled`.
pub const UPLOADED_EVENT: &str = "uploaded";

/// The resource of a field the files go to.
const RESOURCE: &str = "upload";

/// The name of the files in the body.
const FILES_NAME: &str = "files";

/// The attribute of a field's element: the URL of its resource, without the page's state.
const ENDPOINT: &str = "data-antilia-upload-to";

/// What a field takes by default: files of any size within the application's body limit, ten at once.
const DEFAULT_MAX_FILES: usize = 10;

/// How long a receipt holds, in seconds.
const RECEIPT_EXPIRY: u64 = 10 * 60;

/// What the body holds besides the files.
const HEADROOM: u64 = 64 * 1024;

/// Why the browser or the server refused files: the name the module sends, and the key of the words.
const REASONS: &[(&str, &str)] = &[
    ("none", "antilia-upload-none"),
    ("too-large", "antilia-upload-too-large"),
    ("too-many", "antilia-upload-too-many"),
    ("too-much", "antilia-upload-too-much"),
    ("wrong-type", "antilia-upload-wrong-type"),
];

/// A file the field's resource received, as the server read it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceivedFile {
    name: String,
    size: u64,
    content_type: String,
}

impl ReceivedFile {
    /// The file's name, as the browser sent it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Its size, in bytes.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Its type: the one its bytes show, else the browser's, else empty.
    pub fn content_type(&self) -> &str {
        &self.content_type
    }
}

/// What a receipt holds: the field's path, the files, and when it expires.
#[derive(Serialize, Deserialize)]
struct Receipt {
    field: String,
    files: Vec<ReceivedFile>,
    expires: u64,
}

type HmacSha256 = Hmac<Sha256>;

/// The key receipts are sealed with, this process's own.
fn receipt_key() -> &'static [u8; 32] {
    static KEY: OnceLock<[u8; 32]> = OnceLock::new();
    KEY.get_or_init(|| {
        let mut key = [0; 32];
        getrandom::fill(&mut key).expect("the system gives random bytes");
        key
    })
}

fn mac(session: &str, json: &[u8]) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(receipt_key()).expect("HMAC takes keys of any length");
    mac.update(b"antilia upload receipt\0");
    mac.update(session.as_bytes());
    mac.update(b"\0");
    mac.update(json);
    mac
}

impl Receipt {
    fn seal(&self, session: &str) -> String {
        let json = serde_json::to_vec(self).expect("a receipt is JSON");
        let tag = mac(session, &json).finalize().into_bytes();
        format!("{}.{}", URL_SAFE_NO_PAD.encode(&json), URL_SAFE_NO_PAD.encode(tag))
    }

    fn open(sealed: &str, session: &str) -> Option<Self> {
        let (json, tag) = sealed.split_once('.')?;
        let json = URL_SAFE_NO_PAD.decode(json).ok()?;
        let tag = URL_SAFE_NO_PAD.decode(tag).ok()?;
        mac(session, &json).verify_slice(&tag).ok()?;
        serde_json::from_slice(&json).ok()
    }
}

type OnReceive<S> = Box<dyn Fn(&S, &[UploadedFile], &ResourceContext<'_>) -> Result<()> + Send + Sync>;
type OnSuccess<S> = Box<dyn Fn(&mut S, &[ReceivedFile], &mut EventContext<'_>) + Send + Sync>;
type OnFailure<S> = Box<dyn Fn(&mut S, &str, &mut EventContext<'_>) + Send + Sync>;
type OnCancel<S> = Box<dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync>;
type OnChosen<S> = Box<dyn Fn(&mut S, &[ChosenFile], &mut EventContext<'_>) + Send + Sync>;

/// A file field that uploads to its own resource without a form, drawn as a [`FilePicker`](super::FilePicker): on an
/// `<input type="file">`, which the server wraps in a `<div>` of the component's id. [`start_upload`] starts its
/// upload, [`cancel_upload`] cancels it; [`at_once`](Self::at_once) starts it as soon as files are chosen.
///
/// In the browser, the field's element hears `antilia-upload:before-send`, which a listener cancels with
/// `preventDefault()`, `antilia-upload:success`, `antilia-upload:error` and `antilia-upload:cancel`.
pub struct UploadToResourceField<S> {
    several: bool,
    max_files: usize,
    max_size: Option<u64>,
    max_total: Option<u64>,
    types: Vec<FileType>,
    accept: Option<String>,
    design: Design,
    variant: Option<ButtonVariant>,
    size: Option<ButtonSize>,
    at_once: bool,
    on_receive: Option<OnReceive<S>>,
    on_success: Option<OnSuccess<S>>,
    on_failure: Option<OnFailure<S>>,
    on_cancel: Option<OnCancel<S>>,
    on_chosen: Option<OnChosen<S>>,
}

impl<S> Default for UploadToResourceField<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S> UploadToResourceField<S> {
    /// A field of one file, of any size within the application's body limit.
    pub fn new() -> Self {
        Self {
            several: false,
            max_files: DEFAULT_MAX_FILES,
            max_size: None,
            max_total: None,
            types: Vec::new(),
            accept: None,
            design: Design::Button,
            variant: None,
            size: None,
            at_once: false,
            on_receive: None,
            on_success: None,
            on_failure: None,
            on_cancel: None,
            on_chosen: None,
        }
    }

    /// The same field, which takes several files at once, up to [`max_files`](Self::max_files).
    pub fn several(mut self, several: bool) -> Self {
        self.several = several;
        self
    }

    /// The same field, which sends at most `count` files at once; ten by default.
    pub fn max_files(mut self, count: usize) -> Self {
        self.max_files = count.max(1);
        self
    }

    /// The same field, which takes files of at most `bytes` each.
    pub fn max_size(mut self, bytes: u64) -> Self {
        self.max_size = Some(bytes).filter(|bytes| *bytes > 0);
        self
    }

    /// The same field, which takes files of at most `bytes` together.
    pub fn max_total(mut self, bytes: u64) -> Self {
        self.max_total = Some(bytes).filter(|bytes| *bytes > 0);
        self
    }

    /// The same field, which takes files of `types` alone, as their bytes show them.
    pub fn types(mut self, types: &[FileType]) -> Self {
        self.types = types.to_vec();
        self
    }

    /// The same field, whose file dialog offers, and whose drop takes, the files `accept` says, as the attribute of an
    /// input: `video/*`, `.docx,.odt`. It wins over what [`types`](Self::types) offers, and is a hint for the browser
    /// alone: the server checks the types.
    pub fn accept(mut self, accept: impl Into<String>) -> Self {
        self.accept = Some(accept.into());
        self
    }

    /// The same field, its picker in `design`.
    pub fn design(mut self, design: Design) -> Self {
        self.design = design;
        self
    }

    /// The same field, its button choosing files of `variant`.
    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = Some(variant);
        self
    }

    /// The same field, its button choosing files of `size`.
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = Some(size);
        self
    }

    /// The same field, which uploads its files as soon as they are chosen or dropped.
    pub fn at_once(mut self) -> Self {
        self.at_once = true;
        self
    }

    /// The same field, whose resource gives the files it received to `handler`, which keeps them: they are deleted
    /// once it returns. An error refuses the upload.
    pub fn on_receive(
        mut self,
        handler: impl Fn(&S, &[UploadedFile], &ResourceContext<'_>) -> Result<()> + Send + Sync + 'static,
    ) -> Self {
        self.on_receive = Some(Box::new(handler));
        self
    }

    /// The same field, which tells `handler` of the files its resource received, once the upload ended well.
    pub fn on_success(
        mut self,
        handler: impl Fn(&mut S, &[ReceivedFile], &mut EventContext<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.on_success = Some(Box::new(handler));
        self
    }

    /// The same field, which tells `handler` why an upload failed or was refused, in the page's language.
    pub fn on_failure(mut self, handler: impl Fn(&mut S, &str, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_failure = Some(Box::new(handler));
        self
    }

    /// The same field, which tells `handler` that the user canceled an upload.
    pub fn on_cancel(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_cancel = Some(Box::new(handler));
        self
    }

    /// The same field, which tells the server of the files chosen before they are sent: `handler` gets them.
    pub fn on_chosen(
        mut self,
        handler: impl Fn(&mut S, &[ChosenFile], &mut EventContext<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.on_chosen = Some(Box::new(handler));
        self
    }

    fn count_max(&self) -> usize {
        if self.several { self.max_files } else { 1 }
    }

    fn limit(&self) -> u64 {
        let count = self.count_max() as u64;
        let each = self.max_size.map(|bytes| bytes.saturating_mul(count));
        let total = match (self.max_total, each) {
            (Some(total), Some(each)) => Some(total.min(each)),
            (total, each) => total.or(each),
        };
        total.map_or(u64::MAX, |bytes| bytes.saturating_add(HEADROOM))
    }

    /// Words why files were refused, or why the upload failed with `status`, 0 when no answer came.
    fn failure(&self, reason: Option<&str>, status: u16, cx: &EventContext<'_>) -> Result<String> {
        let args = Args::new()
            .with("size", human_size(self.max_size.unwrap_or_default()))
            .with("count", self.count_max())
            .with("total", human_size(self.max_total.unwrap_or_default()))
            .with("status", status);
        if let Some((_, key)) = REASONS.iter().find(|(name, _)| Some(*name) == reason) {
            return cx.text_with(key, &args);
        }
        match status {
            0 => cx.text("antilia-uploader-lost"),
            _ => cx.text_with("antilia-uploader-server-error", &args),
        }
    }

    async fn receive(&self, state: &S, cx: &ResourceContext<'_>) -> Result<Answer> {
        if cx.method() != Method::POST {
            return Err(Error::new(ErrorKind::BadRequest, "an upload is posted"));
        }
        let session = cx
            .session_key()
            .ok_or_else(|| Error::new(ErrorKind::Forbidden, "an upload comes with a session"))?;
        let mut limits = MultipartLimits::new().files(self.count_max());
        if let Some(bytes) = self.max_size {
            limits = limits.file_size(bytes);
        }
        let body = cx.multipart(&limits, Files::Kept).await?;
        let files: Vec<UploadedFile> = body.files(FILES_NAME).cloned().collect();
        let refuse = |reason: &str, status: StatusCode| {
            Answer::json(&serde_json::json!({ "reason": reason })).map(|answer| answer.with_status(status))
        };
        if !body.refused().is_empty() {
            return refuse("too-large", StatusCode::PAYLOAD_TOO_LARGE);
        }
        if files.is_empty() {
            return refuse("none", StatusCode::BAD_REQUEST);
        }
        if files.len() > self.count_max() {
            return refuse("too-many", StatusCode::PAYLOAD_TOO_LARGE);
        }
        if self
            .max_total
            .is_some_and(|most| files.iter().map(UploadedFile::size).sum::<u64>() > most)
        {
            return refuse("too-much", StatusCode::PAYLOAD_TOO_LARGE);
        }
        if !self.types.is_empty()
            && files
                .iter()
                .any(|file| file.file_type().is_none_or(|kind| !self.types.contains(&kind)))
        {
            return refuse("wrong-type", StatusCode::UNSUPPORTED_MEDIA_TYPE);
        }
        if let Some(handler) = &self.on_receive {
            handler(state, &files, cx)?;
        }
        let receipt = Receipt {
            field: cx.path().to_string(),
            files: files
                .iter()
                .map(|file| ReceivedFile {
                    name: file.file_name().to_owned(),
                    size: file.size(),
                    content_type: file
                        .file_type()
                        .map(|kind| kind.mime().to_owned())
                        .or_else(|| file.client_type().map(str::to_owned))
                        .unwrap_or_default(),
                })
                .collect(),
            expires: now().saturating_add(RECEIPT_EXPIRY),
        };
        Answer::json(&serde_json::json!({ "receipt": receipt.seal(session.as_str()) }))
    }

    fn uploaded(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        cx.keep_page();
        let outcome = cx.param::<String>("outcome")?.unwrap_or_default();
        match outcome.as_str() {
            "done" => {
                let sealed = cx.param::<String>("receipt")?.unwrap_or_default();
                let session = cx
                    .page_context()
                    .session_key()
                    .ok_or_else(|| Error::new(ErrorKind::Forbidden, "an upload comes with a session"))?;
                let receipt = Receipt::open(&sealed, session.as_str())
                    .filter(|receipt| receipt.field == cx.path().to_string() && receipt.expires >= now())
                    .ok_or_else(|| {
                        Error::new(ErrorKind::BadRequest, "the receipt of the upload is not the server's")
                    })?;
                if let Some(handler) = &self.on_success {
                    handler(state, &receipt.files, cx);
                }
            }
            "failed" | "refused" => {
                let reason = cx.param::<String>("reason")?;
                let status = cx.param::<u16>("status")?.unwrap_or_default();
                let message = self.failure(reason.as_deref(), status, cx)?;
                if let Some(handler) = &self.on_failure {
                    handler(state, &message, cx);
                }
            }
            "canceled" => {
                if let Some(handler) = &self.on_cancel {
                    handler(state, cx);
                }
            }
            _ => {
                return Err(Error::new(
                    ErrorKind::BadRequest,
                    "an upload ends done, failed, refused or canceled",
                ));
            }
        }
        Ok(())
    }
}

impl<S> bails::form::FileControl<S> for UploadToResourceField<S> {
    fn takes_several(&self) -> bool {
        self.several
    }

    fn file_max_size(&self, _state: &S) -> Option<u64> {
        self.max_size
    }

    fn file_count_max(&self) -> Option<usize> {
        Some(self.count_max())
    }

    fn total_max_size(&self, _state: &S) -> Option<u64> {
        self.max_total
    }

    fn file_types(&self) -> Vec<FileType> {
        self.types.clone()
    }
}

impl<S: Send + Sync> Component<S> for UploadToResourceField<S> {
    fn deaf() -> bool {
        true
    }

    fn control_id(&self, id: String) -> String {
        format!("{id}-control")
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        crate::input::expect_element(markup, &["input"], "an UploadToResourceField")?;
        let id = cx
            .markup_id(markup)
            .ok_or_else(|| Error::new(ErrorKind::Internal, format!("{} writes no element", markup.location())))?;
        let look = Look::around(cx);
        let enabled = cx.is_enabled();
        let drawn = Drawn {
            id: &id,
            look: &look,
            design: self.design,
            variant: self.variant,
            size: self.size,
            multiple: self.several,
            enabled,
        };
        drawn.wrapper(cx, self, state);
        if enabled {
            let prefix = bails::ajax::EVENT_ATTRIBUTE_PREFIX;
            let url = crate::input::without_state(&cx.resource_url(RESOURCE));
            cx.set_attribute(ENDPOINT, &url);
            let uploaded = cx.event_url(UPLOADED_EVENT);
            cx.set_attribute(format!("{prefix}{UPLOADED_EVENT}"), &uploaded);
            if self.on_chosen.is_some() {
                let chosen = cx.event_url(picker::CHOSEN_EVENT);
                cx.set_attribute(format!("{prefix}{}", picker::CHOSEN_EVENT), &chosen);
            }
        }
        if self.at_once {
            cx.set_flag("data-antilia-upload-at-once");
        }
        let html = drawn.html(cx)?;
        cx.open_tag(&WRAPPER);
        cx.set_attribute("id", &format!("{id}-control"));
        cx.set_attribute("type", "file");
        cx.set_attribute("name", FILES_NAME);
        cx.append_attribute("class", NATIVE_CLASS, " ");
        if self.several {
            cx.set_flag("multiple");
        } else {
            cx.remove_attribute("multiple");
        }
        if let Some(accept) = &self.accept {
            cx.set_attribute("accept", accept);
        } else if !self.types.is_empty() {
            let accept: Vec<&str> = self.types.iter().map(|kind| kind.accept()).collect();
            cx.set_attribute("accept", &accept.join(","));
        }
        if !enabled {
            cx.set_flag("disabled");
        }
        cx.open_tag(markup);
        cx.close_tag(markup);
        crate::input::write(cx, &html);
        cx.close_tag(&WRAPPER);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let result = match event.name() {
            UPLOADED_EVENT => self.uploaded(state, cx),
            picker::CHOSEN_EVENT if self.on_chosen.is_some() => picker::chosen_files(cx).map(|files| {
                cx.keep_page();
                if let Some(handler) = &self.on_chosen {
                    handler(state, &files, cx);
                }
            }),
            name => Err(Error::new(
                ErrorKind::NotFound,
                format!("an UploadToResourceField takes no `{name}` events"),
            )),
        };
        Box::pin(ready(result))
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        _params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        if name != RESOURCE {
            return Box::pin(ready(Err(Error::new(
                ErrorKind::NotFound,
                format!("an UploadToResourceField has no resource `{name}`"),
            ))));
        }
        Box::pin(self.receive(state, cx))
    }

    fn resource_body(&self, name: &str) -> ResourceBody {
        if name == RESOURCE {
            ResourceBody::streamed().limit(self.limit())
        } else {
            ResourceBody::whole()
        }
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::FILE_PICKER_JS.url());
        for style in [
            &assets::THEMES_CSS,
            &assets::LOOK_CSS,
            &assets::UPLOADER_CSS,
            &picker::PICKER_CSS,
        ] {
            head.style(style.url());
        }
        Ok(())
    }
}

impl<S> fmt::Debug for UploadToResourceField<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UploadToResourceField")
            .field("several", &self.several)
            .field("max_files", &self.max_files)
            .field("max_size", &self.max_size)
            .field("max_total", &self.max_total)
            .field("design", &self.design)
            .finish_non_exhaustive()
    }
}

/// Starts the upload of `field`, named by the id of its element or by its [`Handle`](bails::Handle) (#1377), unless one
/// runs or its files break its limits: while it runs, the user is asked before leaving the page when `keeping_on_page`,
/// and the page's other Ajax requests are stopped when `blocking_requests`, but those of an element in one marked
/// `data-antilia-upload-bypass`.
pub fn start_upload(
    cx: &mut EventContext<'_>,
    field: &(impl NamedRef + ?Sized),
    keeping_on_page: bool,
    blocking_requests: bool,
) {
    super::call(
        cx,
        field,
        "antilia.upload.start",
        move |id| serde_json::json!({ "id": id, "leaving": keeping_on_page, "requests": blocking_requests }),
    );
}

/// Cancels the upload of `field`, named as for [`start_upload`], if one runs.
pub fn cancel_upload(cx: &mut EventContext<'_>, field: &(impl NamedRef + ?Sized)) {
    super::call(cx, field, "antilia.upload.cancel", |id| serde_json::json!({ "id": id }));
}
