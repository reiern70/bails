//! The upload field: a form field the server renders as Advanced Widgets' uploader, whose module sends its files in
//! pieces; its value is the uploads finished.

use std::collections::BTreeMap;
use std::future::ready;
use std::marker::PhantomData;

use bails::form::{Field, FormPart, ValidationError};
use bails::{
    Args, Binding, BoxFuture, Component, Error, ErrorKind, Event, EventContext, Head, HtmlWriter, Markup, NamedRef,
    PageContext, Place, RenderContext, Result,
};

use super::grant::Grant;
use super::picker::{Design, UPLOAD_ICON};
use super::resource::UPLOADED_EVENT;
use super::tus::{self, StartParams, keys};
use super::{FileType, Upload, UploadId, UploadRecord, Uploads, now};
use crate::look::{Look, Part};
use crate::{assets, modules};

/// The key of the text of an upload a form sends that is not finished, not there any longer, another session's or
/// another field's, or outside the field's limits.
const MISSING: &str = "antilia-upload-missing";

/// What the name of the hidden input that holds an upload field's grant ends with, after the field's name:
/// `<input type="hidden" name="photos.grant" value="<grant>">`. The uploader adds the grant to the query of each of
/// its requests; a form that sends its files whole sends it before them. No field's name has a dot.
pub const GRANT_SUFFIX: &str = ".grant";

/// The attribute of an upload field's element that holds where its uploads start, the URL the uploads are mounted
/// at, which marks the element for the module.
const ENDPOINT: &str = "data-antilia-upload";

/// A form field (#9) for files, which the uploader of Advanced Widgets draws in the browser and sends in pieces to the
/// [`Uploads`]' tus server: its value, through a lens, is the uploads finished, a `Vec<`[`Upload`]`>`, which the
/// form's handler takes with [`Uploads::persist`]. See the [module](super).
///
/// Its element, a `<div>`, holds the field's grant in a hidden input ([`GRANT_SUFFIX`]), a file input,
/// `<input type="file">`, which the uploader takes in, and one hidden input for each upload it holds, with the
/// upload's id under the field's name, which the uploader adds as each file is finished. A form refused shows them
/// again, with the files' names. When the uploader does not start, the form sends the file input's files whole, and
/// the field takes them as the uploader's ([`Uploads`] as `FileParts`).
///
/// By default it takes one file, of any type, of up to 100 MiB, starts uploading each file as it is chosen, and, as a
/// later page of the same place loads, offers to go on with the uploads the browser left unfinished in it.
///
/// Its module tells the server as an upload ends: the field's handlers hear of each file uploaded
/// ([`on_uploaded`](Self::on_uploaded)), failed ([`on_failed`](Self::on_failed)) or canceled
/// ([`on_canceled`](Self::on_canceled)); an answer pauses or resumes its uploads with [`pause_uploads`] and
/// [`resume_uploads`].
pub struct UploadField<S, L, K = Place> {
    lens: L,
    required: bool,
    max_files: usize,
    max_size: u64,
    max_total: Option<u64>,
    types: Vec<FileType>,
    accept: Option<String>,
    at_once: Option<usize>,
    owner: Option<String>,
    context: Option<String>,
    design: Design,
    auto_start: bool,
    keep_on_page: bool,
    ask_to_resume: bool,
    remember: bool,
    recall: bool,
    on_uploaded: Option<Box<UploadedHandler<S>>>,
    on_failed: Option<Box<FailedHandler<S>>>,
    on_canceled: Option<Box<CanceledHandler<S>>>,
    _kind: PhantomData<fn() -> K>,
}

/// What hears of an upload finished: its state, the upload, and the event's context.
type UploadedHandler<S> = dyn Fn(&mut S, &Upload, &mut EventContext<'_>) + Send + Sync;
/// What hears of an upload failed: its state, the file's name, the key of why, and the event's context.
type FailedHandler<S> = dyn Fn(&mut S, &str, &str, &mut EventContext<'_>) + Send + Sync;
/// What hears of an upload canceled: its state, the file's name, and the event's context.
type CanceledHandler<S> = dyn Fn(&mut S, &str, &mut EventContext<'_>) + Send + Sync;

/// The event the module sends when an upload failed.
pub const FAILED_EVENT: &str = "failed";

/// The event the module sends when an upload was canceled.
pub const CANCELED_EVENT: &str = "canceled";

/// The most files a submit gives a field that takes any number of them.
const MOST_FILES: usize = 1000;
/// The longest a context is.
const MOST_CONTEXT: usize = 200;
/// The longest key of why an upload failed, as the module sends it.
const MOST_ERROR: usize = 64;

impl<S, L, K> UploadField<S, L, K> {
    /// A field of the uploads `lens` points at.
    pub fn new(lens: L) -> Self {
        Self {
            lens,
            _kind: PhantomData,
            required: false,
            max_files: 1,
            max_size: 100 * 1024 * 1024,
            max_total: None,
            types: Vec::new(),
            accept: None,
            at_once: None,
            owner: None,
            context: None,
            design: Design::DropZone,
            auto_start: true,
            keep_on_page: true,
            ask_to_resume: true,
            remember: true,
            recall: true,
            on_uploaded: None,
            on_failed: None,
            on_canceled: None,
        }
    }

    /// The same field, which must hold a file.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The same field, which takes up to `files` files; at least one.
    pub fn max_files(mut self, files: usize) -> Self {
        self.max_files = files.max(1);
        self
    }

    /// The same field, which takes any number of files, within its owner's limits and up to a thousand a submit.
    pub fn any_number_of_files(mut self) -> Self {
        self.max_files = 0;
        self
    }

    /// The same field, whose files are each `bytes` large at most.
    pub fn max_size(mut self, bytes: u64) -> Self {
        self.max_size = bytes;
        self
    }

    /// The same field, whose files are `bytes` large at most together.
    pub fn max_total(mut self, bytes: u64) -> Self {
        self.max_total = Some(bytes);
        self
    }

    /// The same field, whose files must be of one of `types`, told by their content.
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

    /// The same field, which sends up to `uploads` files at once; else as many as the page's other fields.
    pub fn at_once(mut self, uploads: usize) -> Self {
        self.at_once = Some(uploads.max(1));
        self
    }

    /// The same field, whose uploads belong to `owner`, written signed into the page; else to the session. The owner's
    /// uploads go on in any of its sessions, and its fields take them (#1176): `owner` is the signed-in user's own.
    pub fn owner(mut self, owner: impl Into<String>) -> Self {
        self.owner = Some(owner.into());
        self
    }

    /// The same field, whose uploads belong to `context`, a part of the application of its own, such as the
    /// attachments of a process: the fields of a context, on any page, offer to go on with the uploads their owner left
    /// unfinished in it in the session, and take those finished. The context is signed into the page.
    ///
    /// # Panics
    ///
    /// When `context` is not a line of 1 to 200 characters.
    pub fn context(mut self, context: impl Into<String>) -> Self {
        let context = context.into();
        assert!(
            !context.is_empty() && context.chars().count() <= MOST_CONTEXT && !context.chars().any(char::is_control),
            "an upload field's context is a line of 1 to {MOST_CONTEXT} characters"
        );
        self.context = Some(context);
        self
    }

    /// The same field, whose picker is drawn as `design`; a zone to drop files on by default.
    pub fn design(mut self, design: Design) -> Self {
        self.design = design;
        self
    }

    /// The same field, whose uploads wait until the user, or an answer with [`resume_uploads`], starts them.
    pub fn starting_when_asked(mut self) -> Self {
        self.auto_start = false;
        self
    }

    /// The same field, whose page the user leaves while its uploads go on without being asked; else it asks first.
    pub fn leaving_without_asking(mut self) -> Self {
        self.keep_on_page = false;
        self
    }

    /// The same field, whose uploads go on as the network comes back without asking first.
    pub fn resuming_without_asking(mut self) -> Self {
        self.ask_to_resume = false;
        self
    }

    /// The same field, whose browser does not remember its unfinished uploads, nor offers to go on with them as a
    /// later page loads.
    pub fn forgetting(mut self) -> Self {
        self.remember = false;
        self
    }

    /// The same field, which does not offer to go on with its unfinished uploads as the page loads: they go on once
    /// the user happens to choose their files again.
    pub fn not_recalling(mut self) -> Self {
        self.recall = false;
        self
    }

    /// The same field, whose `handler` hears of each file uploaded, one the field takes.
    pub fn on_uploaded(
        mut self,
        handler: impl Fn(&mut S, &Upload, &mut EventContext<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.on_uploaded = Some(Box::new(handler));
        self
    }

    /// The same field, whose `handler` hears of each upload failed, with its file's name and the key of the text of
    /// why: a refusal's of the server (`antilia-upload-…`) or one of the module's own (`failed`, `lost`,
    /// `server-error`, `too-large`), as the browser tells them.
    pub fn on_failed(
        mut self,
        handler: impl Fn(&mut S, &str, &str, &mut EventContext<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.on_failed = Some(Box::new(handler));
        self
    }

    /// The same field, whose `handler` hears of each upload the user canceled, with its file's name, as the browser
    /// tells it.
    pub fn on_canceled(
        mut self,
        handler: impl Fn(&mut S, &str, &mut EventContext<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.on_canceled = Some(Box::new(handler));
        self
    }

    /// Whether the field at `path` takes `record` from the session `session`: finished, not expired, the session's,
    /// or of the field's owner in any session, for the field, or for a field of its context, and within the field's
    /// limits.
    fn takes(&self, uploads: &Uploads, record: &UploadRecord, session: &str, path: &str) -> bool {
        record.is_finished()
            && super::belongs(record, session, self.owner.as_deref())
            && self.reaches(record, path)
            && !uploads.expired(record, now())
            && record.length <= self.max_size
            && (self.types.is_empty() || record.detected.is_some_and(|kind| self.types.contains(&kind)))
    }

    /// Whether `record` was made for the field at `path`, or, for a field with a context, for a field of the context.
    fn reaches(&self, record: &UploadRecord, path: &str) -> bool {
        match &self.context {
            Some(context) => record.context.as_ref() == Some(context),
            None => record.context.is_none() && record.field == path,
        }
    }

    /// The uploads unfinished the field at `path` offers to go on with as the page of `session` loads: its owner's, in
    /// any of the owner's sessions, else the session's, for a field of its context, within the field's limits, the
    /// earliest first. A field without a context offers those the browser remembers alone.
    fn offered(&self, uploads: &Uploads, session: &str, path: &str) -> Vec<UploadRecord> {
        if self.context.is_none() || !(self.remember && self.recall) {
            return Vec::new();
        }
        let records = match uploads.store().records() {
            Ok(records) => records,
            Err(error) => {
                tracing::warn!("the uploads to offer are not known: {error}");
                return Vec::new();
            }
        };
        let now = now();
        let mut offered: Vec<UploadRecord> = records
            .into_iter()
            .filter(|record| {
                !record.is_finished()
                    && super::belongs(record, session, self.owner.as_deref())
                    && self.reaches(record, path)
                    && !uploads.expired(record, now)
                    && record.length <= self.max_size
                    && self.may_be(record)
            })
            .collect();
        offered.sort_by_key(|record| record.created);
        offered.truncate(uploads.max_unfinished());
        offered
    }

    /// Whether `record` may be of a type the field takes: as its content shows, or, until it does, as the browser told.
    fn may_be(&self, record: &UploadRecord) -> bool {
        self.types.is_empty()
            || match (record.typed, record.detected) {
                (true, detected) => detected.is_some_and(|kind| self.types.contains(&kind)),
                (false, _) => self.types.iter().any(|kind| kind.mime() == record.told_type),
            }
    }

    /// The uploads of `ids` the field at `path` takes, in their order; `None` when it does not take one of them.
    fn uploads(&self, uploads: &Uploads, ids: &[&str], session: &str, path: &str) -> Option<Vec<Upload>> {
        let mut found = Vec::new();
        for id in ids {
            let record = uploads.store().record(&UploadId::parse(id)?).ok()??;
            if !self.takes(uploads, &record, session, path) {
                return None;
            }
            found.push(Upload::of(&record));
        }
        Some(found)
    }
}

/// The ids the browser sent, once each, without empty ones.
fn ids(input: &[String]) -> Vec<&str> {
    let mut ids: Vec<&str> = Vec::new();
    for id in input.iter().map(|id| id.trim()).filter(|id| !id.is_empty()) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// Texts of the module: each its name in the `<template>`, its key among the widgets' texts, and the names of its
/// arguments, in the order of the placeholders `{0}`, `{1}` the module fills in the browser.
type Texts = &'static [(&'static str, &'static str, &'static [&'static str])];

/// The texts the module shows of the uploads, as their states change.
const TEXTS: Texts = &[
    ("queued", "antilia-uploader-queued", &[]),
    ("starting", "antilia-uploader-starting", &[]),
    ("sent", "antilia-uploader-sent", &["sent", "size"]),
    ("rate", "antilia-uploader-rate", &["rate"]),
    ("remaining", "antilia-uploader-remaining", &["time"]),
    ("paused", "antilia-uploader-paused", &["sent", "size"]),
    ("retrying", "antilia-uploader-retrying", &["time"]),
    ("offline", "antilia-uploader-offline", &[]),
    ("interrupted", "antilia-uploader-interrupted", &["sent", "size"]),
    ("disconnected", "antilia-uploader-disconnected", &["sent", "size"]),
    ("done", "antilia-uploader-done", &["size"]),
    ("failed", "antilia-uploader-failed", &[]),
    ("lost", "antilia-uploader-lost", &[]),
    ("server-error", "antilia-uploader-server-error", &["status"]),
    ("canceled", "antilia-uploader-canceled", &[]),
    ("too-large", "antilia-uploader-too-large", &["size"]),
    ("pause", "antilia-uploader-pause", &["file"]),
    ("resume", "antilia-uploader-resume", &["file"]),
    ("cancel", "antilia-uploader-cancel", &["file"]),
    ("remove", "antilia-uploader-remove", &["file"]),
    ("reconnected", "antilia-uploader-reconnected", &[]),
    ("recalled", "antilia-uploader-recalled", &[]),
    ("resume-uploads", "antilia-uploader-resume-uploads", &[]),
    ("cancel-uploads", "antilia-uploader-cancel-uploads", &[]),
    ("continue-uploads", "antilia-uploader-continue-uploads", &[]),
    ("discard-uploads", "antilia-uploader-discard-uploads", &[]),
    ("continue-file", "antilia-uploader-continue-file", &["file"]),
    ("rejected", "antilia-picker-rejected", &["file"]),
];

/// The texts the module shows of the uploads of a field that starts them when asked, as they wait.
const WAITING_TEXTS: Texts = &[
    ("ready", "antilia-uploader-ready", &[]),
    ("start", "antilia-uploader-start", &["file"]),
];

/// A size in bytes, as people read it: `512 B`, `1.5 KB`, `20 MB`.
pub(crate) fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 || size >= 10.0 || size.fract() == 0.0 {
        format!("{} {}", size.round(), UNITS[unit])
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}

/// The icons of the uploader, Material Design's: the cloud of the zone files are dropped on, and the buttons' play,
/// pause and cross.
const CLOUD: &str = "M19.35 10.04C18.67 6.59 15.64 4 12 4 9.11 4 6.6 5.64 5.35 8.04 2.34 8.36 0 10.91 0 14c0 3.31 2.69 6 6 \
                     6h13c2.76 0 5-2.24 5-5 0-2.64-2.05-4.78-4.65-4.96zM14 13v4h-4v-4H7l5-5 5 5h-3z";
const PLAY: &str = "M8 5v14l11-7z";
const PAUSE: &str = "M6 19h4V5H6v14zm8-14v14h4V5h-4z";
const CROSS: &str =
    "M19 6.41L17.59 5 12 10.59 6.41 5 5 6.41 10.59 12 5 17.59 6.41 19 12 13.41 17.59 19 19 17.59 13.41 12z";

/// The class of the picker that takes dropped files, and of it while files are dragged over it.
const DROP_ZONE_CLASS: &str = "antilia-file-picker-drop-zone";
/// The class of the picker drawn as a button.
const BUTTON_CLASS: &str = "antilia-file-picker-button";
/// The class of the picker's status, its summary and its button that clears it.
const STATUS_CLASS: &str = "antilia-file-picker-status";
/// The class of the file input, which the module hides once it takes the field over.
const NATIVE_CLASS: &str = "antilia-file-picker-native";
/// The class of the picker of a field that is disabled.
const DISABLED_CLASS: &str = "antilia-file-picker-disabled";

/// What the server draws of an upload field inside its element: the uploader, with the uploads it holds, and the
/// parts the module copies; see the [module](super).
struct Drawn<'a> {
    /// The id of the field's element, which the ids of its parts start with.
    id: &'a str,
    /// The name of its inputs.
    name: &'a str,
    look: &'a Look,
    multiple: bool,
    accept: Option<&'a str>,
    enabled: bool,
    design: Design,
    kept: &'a [Upload],
    /// The uploads unfinished the field offers to go on with, as the module offers those it remembers.
    offered: &'a [UploadRecord],
    /// The texts of the module and of the refusals, as the [`Texts`] say, with their placeholders.
    texts: BTreeMap<&'static str, String>,
    errors: Vec<(&'static str, String)>,
    /// The static texts: the labels of the buttons and the picker's words.
    words: Words,
}

/// The texts the server writes as they are.
struct Words {
    list: String,
    choose: String,
    drop: String,
    browse: String,
    none: String,
    clear: String,
    pause_all: String,
    resume_all: String,
    clear_finished: String,
}

/// An upload of the list the server writes.
#[derive(Clone, Copy)]
enum Item<'a> {
    /// One the field holds, finished.
    Done(&'a Upload),
    /// One unfinished the field offers to go on with.
    Offered(&'a UploadRecord),
    /// The one the module copies for each file.
    Template,
}

impl Drawn<'_> {
    /// The HTML of the uploader, its uploads and its parts.
    fn html(&self) -> String {
        let mut out = HtmlWriter::new();
        // The file input the form sends its files whole with, while the module has not taken the field over.
        out.markup("<input type=\"file\"");
        out.attribute("name", self.name);
        if self.multiple {
            out.markup(" multiple");
        }
        if let Some(accept) = self.accept {
            out.attribute("accept", accept);
        }
        out.attribute("class", NATIVE_CLASS);
        if !self.enabled {
            out.markup(" disabled");
        }
        out.markup(">");
        self.picker(&mut out);
        self.open(&mut out, "div", &[Part::RESUMABLE_UPLOAD_QUESTION]);
        out.markup(" hidden></div>");
        self.toolbar(&mut out);
        self.list(&mut out);
        self.open(&mut out, "div", &[Part::RESUMABLE_UPLOAD_ANNOUNCER]);
        out.markup(" role=\"status\"></div>");
        self.parts(&mut out);
        let inner = out.into_string();
        // The client leaves the uploader alone while what the server draws stays the same, so the uploads going and
        // what the module shows of them survive an update; it is drawn anew, and taken over again, once it changes.
        let mut out = HtmlWriter::new();
        self.open(&mut out, "div", &[Part::RESUMABLE_UPLOAD]);
        out.attribute(
            bails::ajax::WIDGET_ATTRIBUTE,
            &crate::version("uploader", self.id, &inner),
        );
        out.markup(">");
        let mut html = out.into_string();
        html.push_str(&inner);
        html.push_str("</div>");
        html
    }

    /// Opens the element `name` with the classes of the parts `parts` in the look.
    fn open(&self, out: &mut HtmlWriter, name: &'static str, parts: &[Part]) {
        out.markup("<");
        out.markup(name);
        out.attribute("class", &self.look.classes(parts));
    }

    /// An icon, its path `path`, inside the button's span of icons.
    fn icon(&self, out: &mut HtmlWriter, path: &str) {
        self.open(out, "span", &[Part::BUTTON_ICON]);
        out.markup(" aria-hidden=\"true\">");
        svg(out, None, path);
        out.markup("</span>");
    }

    /// A button of the parts `parts`, with the icon `icon`, if any, and labelled `label`: by its text, or, for a button
    /// of an icon alone, by its `aria-label` and its `title`; hidden unless `shown`.
    fn button(&self, out: &mut HtmlWriter, parts: &[Part], icon: Option<&str>, label: &str, shown: bool) {
        let alone = parts.contains(&Part::BUTTON_ICON_ONLY);
        self.open(out, "button", parts);
        out.markup(" type=\"button\"");
        if alone {
            out.attribute("aria-label", label);
            out.attribute("title", label);
        }
        if !self.enabled {
            out.markup(" disabled");
        }
        if !shown {
            out.markup(" hidden");
        }
        out.markup(">");
        if let Some(icon) = icon {
            self.icon(out, icon);
        }
        if !alone {
            self.open(out, "span", &[Part::BUTTON_LABEL]);
            out.markup(">");
            out.text(label);
            out.markup("</span>");
        }
        out.markup("</button>");
    }

    /// The picker: the zone files are dropped on, with the button that opens the file dialog, its status, and where
    /// it says which files it does not take.
    fn picker(&self, out: &mut HtmlWriter) {
        let words = &self.words;
        out.markup("<div");
        let mut class = self.look.classes(&[Part::FILE_PICKER]);
        class.push(' ');
        class.push_str(if self.design == Design::DropZone {
            DROP_ZONE_CLASS
        } else {
            BUTTON_CLASS
        });
        if !self.enabled {
            class.push(' ');
            class.push_str(DISABLED_CLASS);
        }
        out.attribute("class", &class);
        out.markup(">");
        if self.design == Design::Button {
            self.open(
                out,
                "button",
                &[
                    Part::BUTTON,
                    Part::BUTTON_SECONDARY,
                    Part::BUTTON_MEDIUM,
                    Part::FILE_PICKER_CHOOSE,
                ],
            );
            out.markup(" type=\"button\"");
            out.attribute("aria-describedby", &format!("{0}-summary {0}-error", self.id));
            if !self.enabled {
                out.markup(" disabled");
            }
            out.markup(">");
            self.icon(out, UPLOAD_ICON);
            self.open(out, "span", &[Part::BUTTON_LABEL]);
            out.markup(">");
            out.text(&words.choose);
            out.markup("</span></button>");
            self.status(out);
            self.files(out);
            return;
        }
        self.open(out, "div", &[Part::FILE_PICKER_ZONE]);
        out.attribute("aria-disabled", if self.enabled { "false" } else { "true" });
        out.markup(">");
        svg(out, Some(&self.look.classes(&[Part::FILE_PICKER_ICON])), CLOUD);
        self.open(out, "span", &[Part::FILE_PICKER_PROMPT]);
        out.markup(">");
        out.text(&words.drop);
        out.markup(" ");
        self.open(
            out,
            "button",
            &[
                Part::BUTTON,
                Part::BUTTON_GHOST,
                Part::BUTTON_SMALL,
                Part::FILE_PICKER_CHOOSE,
            ],
        );
        out.markup(" type=\"button\"");
        out.attribute("aria-label", &words.choose);
        out.attribute("aria-describedby", &format!("{0}-summary {0}-error", self.id));
        if !self.enabled {
            out.markup(" disabled");
        }
        out.markup(">");
        self.open(out, "span", &[Part::BUTTON_LABEL]);
        out.markup(">");
        out.text(&words.browse);
        out.markup("</span></button></span>");
        out.markup("<span");
        out.attribute("class", STATUS_CLASS);
        out.markup(">");
        self.status(out);
        out.markup("</span></div>");
        self.files(out);
    }

    /// The picker's summary of the files chosen, and its button that clears them.
    fn status(&self, out: &mut HtmlWriter) {
        self.open(out, "span", &[Part::FILE_PICKER_SUMMARY]);
        out.attribute("id", &format!("{}-summary", self.id));
        out.markup(" aria-live=\"polite\">");
        out.text(&self.words.none);
        out.markup("</span>");
        self.button(
            out,
            &[
                Part::BUTTON,
                Part::BUTTON_GHOST,
                Part::BUTTON_SMALL,
                Part::BUTTON_ICON_ONLY,
                Part::FILE_PICKER_CLEAR,
            ],
            Some(CROSS),
            &self.words.clear,
            false,
        );
    }

    /// The end of the picker: the list of the files chosen, and where it says which it does not take.
    fn files(&self, out: &mut HtmlWriter) {
        self.open(out, "ul", &[Part::FILE_PICKER_FILES]);
        out.markup(" hidden></ul>");
        self.open(out, "div", &[Part::FILE_PICKER_ERROR]);
        out.attribute("id", &format!("{}-error", self.id));
        out.markup(" role=\"alert\" hidden></div></div>");
    }

    /// The toolbar: its buttons that pause and resume all the uploads, and clear those that ended; shown while one of
    /// them is, as Clear finished is when the field holds uploads.
    fn toolbar(&self, out: &mut HtmlWriter) {
        let words = &self.words;
        let kept = !self.kept.is_empty();
        self.open(out, "div", &[Part::RESUMABLE_UPLOAD_TOOLBAR]);
        if !kept {
            out.markup(" hidden");
        }
        out.markup(">");
        for (part, icon, label) in [
            (Part::RESUMABLE_UPLOAD_PAUSE_ALL, PAUSE, &words.pause_all),
            (Part::RESUMABLE_UPLOAD_RESUME_ALL, PLAY, &words.resume_all),
        ] {
            self.button(
                out,
                &[Part::BUTTON, Part::BUTTON_SECONDARY, Part::BUTTON_SMALL, part],
                Some(icon),
                label,
                false,
            );
        }
        self.button(
            out,
            &[
                Part::BUTTON,
                Part::BUTTON_GHOST,
                Part::BUTTON_SMALL,
                Part::RESUMABLE_UPLOAD_CLEAR,
            ],
            Some(CROSS),
            &words.clear_finished,
            kept,
        );
        out.markup("</div>");
    }

    /// The list of the uploads, with those the field holds, finished, and those it offers to go on with; updates
    /// leave it, and the uploads the module put into it, alone while the field holds the same uploads.
    fn list(&self, out: &mut HtmlWriter) {
        self.open(out, "ul", &[Part::RESUMABLE_UPLOAD_LIST]);
        out.attribute("aria-label", &self.words.list);
        if self.kept.is_empty() && self.offered.is_empty() {
            out.markup(" hidden");
        }
        out.markup(">");
        for upload in self.kept {
            self.item(out, Item::Done(upload));
        }
        for record in self.offered {
            self.item(out, Item::Offered(record));
        }
        out.markup("</ul>");
    }

    /// The text named `name` with its placeholders `{0}`, `{1}` filled with `args` in one pass, as the module fills
    /// them: what an argument holds, such as a file's name with `{1}` in it, is never filled again.
    fn filled(&self, name: &str, args: &[&str]) -> String {
        let text = self.texts.get(name).map_or("", String::as_str);
        let mut filled = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find('{') {
            filled.push_str(&rest[..at]);
            let after = &rest[at + 1..];
            let argument = after
                .split_once('}')
                .and_then(|(digits, tail)| Some((*args.get(digits.parse::<usize>().ok()?)?, tail)));
            match argument {
                Some((argument, tail)) => {
                    filled.push_str(argument);
                    rest = tail;
                }
                None => {
                    filled.push('{');
                    rest = after;
                }
            }
        }
        filled.push_str(rest);
        filled
    }

    /// An upload in the list: one finished, with the hidden input that sends it; one unfinished, which waits for its
    /// file chosen again; or the one the module copies for each file, with no name, empty and at its start.
    fn item(&self, out: &mut HtmlWriter, item: Item<'_>) {
        let (name, bytes, sent) = match item {
            Item::Done(upload) => (upload.name(), upload.size(), upload.size()),
            Item::Offered(record) => (record.name.as_str(), record.length, record.offset),
            Item::Template => ("", 0, 0),
        };
        let done = matches!(item, Item::Done(_));
        let offered = matches!(item, Item::Offered(_));
        let named = !matches!(item, Item::Template);
        let size = if named { human_size(bytes) } else { String::new() };
        let mut parts = vec![Part::RESUMABLE_UPLOAD_ITEM];
        if done {
            parts.push(Part::RESUMABLE_UPLOAD_ITEM_DONE);
        }
        if offered {
            parts.push(Part::RESUMABLE_UPLOAD_ITEM_PAUSED);
        }
        self.open(out, "li", &parts);
        match item {
            Item::Done(upload) => {
                out.markup(" data-state=\"done\"");
                out.attribute("data-upload-id", upload.id().as_str());
                out.attribute("data-size", &upload.size().to_string());
            }
            Item::Offered(record) => {
                out.markup(" data-state=\"interrupted\"");
                out.attribute("data-upload-id", record.id.as_str());
                out.attribute("data-size", &record.length.to_string());
                out.attribute("data-sent", &record.offset.to_string());
                out.attribute("data-type", &record.told_type);
                out.attribute("data-modified", &record.modified.to_string());
            }
            Item::Template => {}
        }
        out.markup(">");
        self.open(out, "div", &[Part::RESUMABLE_UPLOAD_HEAD]);
        out.markup(">");
        self.open(out, "span", &[Part::RESUMABLE_UPLOAD_NAME]);
        out.markup(">");
        out.text(name);
        out.markup("</span>");
        self.open(out, "span", &[Part::RESUMABLE_UPLOAD_SIZE]);
        out.markup(">");
        out.text(&size);
        out.markup("</span>");
        self.open(out, "span", &[Part::RESUMABLE_UPLOAD_ACTIONS]);
        out.markup(">");
        // The template's buttons are named once the client knows the file; until then, without the placeholder.
        let label = |key: &str| {
            if named {
                self.filled(key, &[name])
            } else {
                self.filled(key, &[""]).trim().to_owned()
            }
        };
        let button = |part| {
            [
                Part::BUTTON,
                Part::BUTTON_GHOST,
                Part::BUTTON_SMALL,
                Part::BUTTON_ICON_ONLY,
                part,
            ]
        };
        self.button(
            out,
            &button(Part::RESUMABLE_UPLOAD_PLAY),
            Some(PLAY),
            &label(if offered { "continue-file" } else { "resume" }),
            offered,
        );
        self.button(
            out,
            &button(Part::RESUMABLE_UPLOAD_PAUSE),
            Some(PAUSE),
            &label("pause"),
            !named,
        );
        let stop = if done { "remove" } else { "cancel" };
        self.button(
            out,
            &button(Part::RESUMABLE_UPLOAD_STOP),
            Some(CROSS),
            &label(stop),
            true,
        );
        out.markup("</span></div>");
        let percent = sent
            .saturating_mul(100)
            .checked_div(bytes)
            .unwrap_or(if done { 100 } else { 0 })
            .to_string();
        self.open(out, "div", &[Part::PROGRESS, Part::PROGRESS_STILL]);
        out.markup(">");
        self.open(out, "progress", &[Part::PROGRESS_VALUE]);
        out.markup(" max=\"100\"");
        out.attribute("value", &percent);
        out.attribute("aria-label", name);
        out.markup(">");
        out.text(&percent);
        out.markup("%</progress>");
        self.open(out, "span", &[Part::PROGRESS_LABEL]);
        out.markup(" aria-hidden=\"true\">");
        out.text(&percent);
        out.markup("%</span></div>");
        let mut parts = vec![Part::UPLOAD_STATUS];
        if done {
            parts.push(Part::UPLOAD_STATUS_DONE);
        }
        self.open(out, "div", &parts);
        out.markup(">");
        match item {
            Item::Done(_) => out.text(&self.filled("done", &[&size])),
            Item::Offered(_) => out.text(&self.filled("interrupted", &[&human_size(sent), &size])),
            Item::Template => {}
        }
        out.markup("</div>");
        if let Item::Done(upload) = item {
            out.markup("<input type=\"hidden\"");
            out.attribute("name", self.name);
            out.attribute("value", upload.id().as_str());
            out.markup(">");
        }
        out.markup("</li>");
    }

    /// The parts the module copies, in a `<template>`: an upload of the list, the question it asks, and the texts it
    /// fills, each the text of an `<li>`, which the module reads, never as markup.
    fn parts(&self, out: &mut HtmlWriter) {
        out.markup("<template>");
        self.item(out, Item::Template);
        self.open(out, "span", &[Part::RESUMABLE_UPLOAD_QUESTION_TEXT]);
        out.markup("></span>");
        self.open(out, "span", &[Part::RESUMABLE_UPLOAD_QUESTION_ACTIONS]);
        out.markup(">");
        self.button(
            out,
            &[
                Part::BUTTON,
                Part::BUTTON_PRIMARY,
                Part::BUTTON_SMALL,
                Part::RESUMABLE_UPLOAD_QUESTION_RESUME,
            ],
            Some(PLAY),
            "",
            true,
        );
        self.button(
            out,
            &[
                Part::BUTTON,
                Part::BUTTON_SECONDARY,
                Part::BUTTON_SMALL,
                Part::RESUMABLE_UPLOAD_QUESTION_CANCEL,
            ],
            Some(CROSS),
            "",
            true,
        );
        out.markup("</span><ul>");
        for (name, text) in &self.texts {
            out.markup("<li");
            out.attribute("data-text", name);
            out.markup(">");
            out.text(text);
            out.markup("</li>");
        }
        for (key, text) in &self.errors {
            out.markup("<li");
            out.attribute("data-error", key);
            out.markup(">");
            out.text(text);
            out.markup("</li>");
        }
        out.markup("</ul></template>");
    }
}

/// Writes an icon, its path `path`, with the classes `class`, if any.
fn svg(out: &mut HtmlWriter, class: Option<&str>, path: &str) {
    out.markup("<svg");
    if let Some(class) = class {
        out.attribute("class", class);
    }
    out.markup(" viewBox=\"0 0 24 24\" aria-hidden=\"true\" focusable=\"false\"><path fill=\"currentColor\"");
    out.attribute("d", path);
    out.markup("></path></svg>");
}

impl<S, L, K> Component<S> for UploadField<S, L, K>
where
    L: Binding<S, K, Value = Vec<Upload>>,
{
    fn deaf() -> bool {
        true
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
        crate::input::expect_element(markup, &["div"], "an UploadField")?;
        let name = crate::input::control_name(cx, markup)?;
        let page: PageContext<'_> = *cx.page_context().ok_or_else(|| {
            Error::new(
                ErrorKind::Internal,
                "an UploadField renders only in an application's pages",
            )
        })?;
        let uploads = page.extension::<Uploads>().ok_or_else(|| {
            Error::new(
                ErrorKind::Internal,
                "the request has no `Uploads` in its extensions: mount them with `AppBuilder::uploads`",
            )
        })?;
        let session = page
            .session_key()
            .ok_or_else(|| Error::new(ErrorKind::Internal, "a page renders with a session"))?;
        let id = cx
            .markup_id(markup)
            .ok_or_else(|| Error::new(ErrorKind::Internal, format!("{} writes no element", markup.location())))?;
        let path = cx.path().to_string();
        let grant = Grant {
            field: path.clone(),
            max_size: self.max_size,
            max_files: self.max_files,
            max_total: self.max_total,
            types: self.types.clone(),
            expires: now().saturating_add(uploads.grant_expiry().as_secs()),
            owner: self.owner.clone(),
            context: self.context.clone(),
        };
        let kept: Vec<Upload> = match cx.input() {
            Some(input) => {
                let ids = ids(input);
                let session = session.to_string();
                ids.iter()
                    .filter_map(|id| self.uploads(uploads, &[id], &session, &path))
                    .flatten()
                    .collect()
            }
            None => self.lens.read(state, Clone::clone).unwrap_or_default(),
        };

        let size = Args::new().with("size", human_size(self.max_size));
        let mut errors = Vec::new();
        for (key, args) in [
            (keys::TOO_LARGE, size),
            (keys::TOO_MANY, Args::new().with("count", self.max_files)),
            (
                keys::TOO_MANY_AT_ONCE,
                Args::new().with("count", uploads.max_unfinished()),
            ),
            (keys::WRONG_TYPE, Args::new()),
            (keys::GRANT, Args::new()),
            (keys::NO_ROOM, Args::new()),
            (keys::LOST, Args::new()),
        ] {
            // A field of any number of files refuses none for their number.
            let text = if key == keys::TOO_MANY && self.max_files == 0 {
                String::new()
            } else {
                cx.text_with(key, &args)?
            };
            errors.push((key, text));
        }
        if let Some(most) = self.max_total {
            let args = Args::new().with("total", human_size(most));
            errors.push((keys::TOO_MUCH, cx.text_with(keys::TOO_MUCH, &args)?));
        }
        let accept = self.accept.clone().or_else(|| {
            (!self.types.is_empty()).then(|| {
                self.types
                    .iter()
                    .map(|kind| kind.accept())
                    .collect::<Vec<_>>()
                    .join(",")
            })
        });
        let multiple = self.max_files != 1;
        let pick = |one: &str, many: &str| cx.text(if multiple { many } else { one });
        let words = Words {
            list: cx.text("antilia-uploader-list")?,
            choose: pick("antilia-picker-choose", "antilia-picker-choose-many")?,
            drop: pick("antilia-picker-drop", "antilia-picker-drop-many")?,
            browse: cx.text("antilia-picker-browse")?,
            none: cx.text("antilia-picker-none")?,
            clear: cx.text("antilia-picker-clear")?,
            pause_all: cx.text("antilia-uploader-pause-all")?,
            resume_all: cx.text("antilia-uploader-resume-all")?,
            clear_finished: cx.text("antilia-uploader-clear-finished")?,
        };
        let look = Look::around(cx);
        let enabled = cx.is_enabled();
        let offered = if enabled {
            self.offered(uploads, session.as_str(), &path)
        } else {
            Vec::new()
        };
        let drawn = Drawn {
            id: &id,
            name: &name,
            look: &look,
            multiple,
            accept: accept.as_deref(),
            enabled,
            design: self.design,
            kept: &kept,
            offered: &offered,
            texts: texts(cx, self.auto_start)?,
            errors,
            words,
        };

        cx.set_attribute("id", &id);
        cx.set_attribute(ENDPOINT, &cx.url_of_resource::<tus::Start>(&StartParams::default())?);
        cx.set_attribute("data-max-files", &self.max_files.to_string());
        cx.set_attribute("data-max-size", &self.max_size.to_string());
        cx.set_attribute("data-chunk-size", &uploads.chunk_size().to_string());
        if let Some(at_once) = self.at_once {
            cx.set_attribute("data-at-once", &at_once.to_string());
        }
        for (name, value, set) in [
            ("data-auto-start", "false", !self.auto_start),
            ("data-keep-on-page", "true", self.keep_on_page),
            ("data-ask-to-resume", "false", !self.ask_to_resume),
            ("data-remember", "false", !self.remember),
            ("data-recall", "false", !self.recall),
        ] {
            if set {
                cx.set_attribute(name, value);
            }
        }
        if enabled {
            for (event, handled) in [
                (UPLOADED_EVENT, self.on_uploaded.is_some()),
                (FAILED_EVENT, self.on_failed.is_some()),
                (CANCELED_EVENT, self.on_canceled.is_some()),
            ] {
                if handled {
                    let url = cx.event_url(event);
                    cx.set_attribute(format!("{}{event}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
                }
            }
        }
        cx.set_attribute("data-place", &path);
        cx.set_attribute("data-locale", &cx.language().to_string());
        for (name, part) in [
            ("data-item-done", Part::RESUMABLE_UPLOAD_ITEM_DONE),
            ("data-item-failed", Part::RESUMABLE_UPLOAD_ITEM_FAILED),
            ("data-item-paused", Part::RESUMABLE_UPLOAD_ITEM_PAUSED),
            ("data-status-done", Part::UPLOAD_STATUS_DONE),
            ("data-status-failed", Part::UPLOAD_STATUS_FAILED),
            ("data-zone-over", Part::FILE_PICKER_ZONE_OVER),
            ("data-zone-invalid", Part::FILE_PICKER_ZONE_INVALID),
        ] {
            cx.set_attribute(name, &look.classes(&[part]));
        }
        if self.required || cx.is_required() {
            cx.set_attribute("aria-required", "true");
        }
        if cx.is_invalid() {
            cx.set_attribute("aria-invalid", "true");
            cx.append_attribute("class", bails::form::INVALID_CLASS, " ");
        }
        cx.open_tag(markup);
        // Its form sends the files whole without JavaScript (#124).
        cx.takes_files();
        let out = cx.out();
        // Before the file input, so a form that sends the files whole sends the grant first.
        out.markup("<input type=\"hidden\"");
        out.attribute("name", &format!("{name}{GRANT_SUFFIX}"));
        out.attribute("value", &grant.seal(uploads.key(), session.as_str()));
        out.markup(">");
        crate::input::write(cx, &drawn.html());
        cx.render_body(markup, &(), state)?;
        cx.close_tag(markup);
        Ok(())
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(ready(self.handle(event.name(), state, cx)))
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::UPLOADER_JS.url());
        for style in [
            &assets::THEMES_CSS,
            &assets::LOOK_CSS,
            &assets::UPLOADER_CSS,
            &assets::SERVER_UPLOADER_CSS,
        ] {
            head.style(style.url());
        }
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, K> UploadField<S, L, K> {
    /// Hands the upload the module tells of to the field's handler of it; the page stays as it is unless the
    /// handler says otherwise.
    fn handle(&self, name: &str, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        match name {
            UPLOADED_EVENT => {
                if let Some(handler) = &self.on_uploaded {
                    let upload = self.told_upload(cx)?;
                    cx.keep_page();
                    handler(state, &upload, cx);
                }
            }
            FAILED_EVENT => {
                if let Some(handler) = &self.on_failed {
                    let file = told_name(cx)?;
                    let error = cx.param::<String>("error")?.unwrap_or_default();
                    let key = !error.is_empty()
                        && error.len() <= MOST_ERROR
                        && error
                            .bytes()
                            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
                    if !key {
                        return Err(bad("an upload failed for no reason an upload field knows"));
                    }
                    cx.keep_page();
                    handler(state, &file, &error, cx);
                }
            }
            CANCELED_EVENT => {
                if let Some(handler) = &self.on_canceled {
                    let file = told_name(cx)?;
                    cx.keep_page();
                    handler(state, &file, cx);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The upload finished the event tells of, which the field takes.
    fn told_upload(&self, cx: &EventContext<'_>) -> Result<Upload> {
        let id = cx.param::<String>("id")?.unwrap_or_default();
        let uploads = cx.extension::<Uploads>().ok_or_else(|| {
            Error::new(
                ErrorKind::Internal,
                "the request has no `Uploads` in its extensions: mount them with `AppBuilder::uploads`",
            )
        })?;
        let session = cx.page_context().session_key().map(|key| key.to_string());
        let path = cx.path().to_string();
        let record = UploadId::parse(&id)
            .zip(session)
            .and_then(|(id, session)| {
                let record = uploads.store().record(&id).ok()??;
                self.takes(uploads, &record, &session, &path).then_some(record)
            })
            .ok_or_else(|| {
                bad(format!(
                    "the upload field takes no upload `{}`",
                    id.chars().take(64).collect::<String>()
                ))
            })?;
        Ok(Upload::of(&record))
    }
}

/// The name of the file the event tells of, as the browser told it, kept as an upload's is.
fn told_name(cx: &EventContext<'_>) -> Result<String> {
    Ok(tus::file_name(&cx.param::<String>("name")?.unwrap_or_default()))
}

fn bad(what: impl Into<String>) -> Error {
    Error::new(ErrorKind::BadRequest, what.into())
}

/// Pauses the uploads of the upload field `field`, named by the id of its element, the one its markup gives or `bails-`
/// and its path, or by its [`Handle`](bails::Handle) (#1377), as its Pause all button does.
pub fn pause_uploads(cx: &mut EventContext<'_>, field: &(impl NamedRef + ?Sized)) {
    super::call(cx, field, "antilia.upload.pause", |id| serde_json::json!({ "id": id }));
}

/// Starts, or resumes, the uploads of the upload field `field`, named as for [`pause_uploads`], as its Resume all
/// button does: those of a field that [starts them when asked](UploadField::starting_when_asked), those paused, or
/// those that wait for the network.
pub fn resume_uploads(cx: &mut EventContext<'_>, field: &(impl NamedRef + ?Sized)) {
    super::call(cx, field, "antilia.upload.resume", |id| serde_json::json!({ "id": id }));
}

/// The texts of the module, with the placeholders `{0}`, `{1}` for their arguments, by their names in the template;
/// with those of uploads that wait for the user, unless they start as they are chosen.
fn texts(cx: &RenderContext<'_>, auto_start: bool) -> Result<BTreeMap<&'static str, String>> {
    let waiting = if auto_start { &[][..] } else { WAITING_TEXTS };
    TEXTS
        .iter()
        .chain(waiting)
        .map(|(name, key, names)| {
            let args = names.iter().enumerate().fold(Args::new(), |args, (index, name)| {
                args.with(*name, format!("{{{index}}}"))
            });
            Ok((*name, cx.text_with(key, &args)?))
        })
        .collect()
}

impl<S, L, K> Field<S> for UploadField<S, L, K>
where
    L: Binding<S, K, Value = Vec<Upload>>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.required
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        let ids = ids(input);
        let result = if ids.is_empty() {
            if self.required || cx.is_required() {
                Err(crate::input::required())
            } else {
                self.lens.write(state, Vec::new());
                Ok(())
            }
        } else if self.max_files > 0 && ids.len() > self.max_files {
            Err(ValidationError::new(keys::TOO_MANY).with("count", self.max_files))
        } else if ids.len() > MOST_FILES {
            Err(ValidationError::new(keys::TOO_MANY).with("count", MOST_FILES))
        } else {
            let session = cx.session_key().map(|key| key.to_string());
            let path = cx.field_path().map(ToString::to_string);
            let found = cx
                .extension::<Uploads>()
                .zip(session.zip(path))
                .and_then(|(uploads, (session, path))| self.uploads(uploads, &ids, &session, &path));
            let together = |found: &[Upload]| found.iter().map(Upload::size).fold(0, u64::saturating_add);
            match found {
                Some(found) if self.max_total.is_some_and(|most| together(&found) > most) => {
                    let most = self.max_total.unwrap_or_default();
                    Err(ValidationError::new(keys::TOO_MUCH).with("total", human_size(most)))
                }
                Some(found) => {
                    self.lens.write(state, found);
                    Ok(())
                }
                None => Err(ValidationError::new(MISSING)),
            }
        };
        Box::pin(ready(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_as_people_read_them() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1536), "1.5 KB");
        assert_eq!(human_size(20 * 1024 * 1024), "20 MB");
        assert_eq!(human_size(100 * 1024 * 1024), "100 MB");
        assert_eq!(human_size(3 * 1024 * 1024 * 1024 / 2), "1.5 GB");
    }

    #[test]
    fn the_ids_sent_count_once_each() {
        let input: Vec<String> = ["a", " b ", "", "a"].iter().map(|id| (*id).to_owned()).collect();
        assert_eq!(ids(&input), ["a", "b"]);
    }
}
