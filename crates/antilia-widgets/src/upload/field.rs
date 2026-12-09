//! The upload field: a form field the server renders as Advanced Widgets' uploader, whose module sends its files in
//! pieces; its value is the uploads finished.

use std::collections::BTreeMap;
use std::future::ready;

use bails::form::{Field, FormPart, ValidationError};
use bails::{
    Args, BoxFuture, Component, Error, ErrorKind, Head, HtmlWriter, Lens, Markup, PageContext, RenderContext, Result,
};

use super::grant::Grant;
use super::tus::{self, StartParams, keys};
use super::{FileType, Upload, UploadId, Uploads, now};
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
/// By default it takes one file, of any type, of up to 100 MiB.
pub struct UploadField<L> {
    lens: L,
    required: bool,
    max_files: usize,
    max_size: u64,
    types: Vec<FileType>,
    at_once: Option<usize>,
    owner: Option<String>,
}

impl<L> UploadField<L> {
    /// A field of the uploads `lens` points at.
    pub fn new(lens: L) -> Self {
        Self {
            lens,
            required: false,
            max_files: 1,
            max_size: 100 * 1024 * 1024,
            types: Vec::new(),
            at_once: None,
            owner: None,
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

    /// The same field, whose files are each `bytes` large at most.
    pub fn max_size(mut self, bytes: u64) -> Self {
        self.max_size = bytes;
        self
    }

    /// The same field, whose files must be of one of `types`, told by their content.
    pub fn types(mut self, types: &[FileType]) -> Self {
        self.types = types.to_vec();
        self
    }

    /// The same field, which sends up to `uploads` files at once; else as many as the page's other fields.
    pub fn at_once(mut self, uploads: usize) -> Self {
        self.at_once = Some(uploads.max(1));
        self
    }

    /// The same field, whose uploads belong to `owner`, written signed into the page; else to the session.
    pub fn owner(mut self, owner: impl Into<String>) -> Self {
        self.owner = Some(owner.into());
        self
    }

    /// Whether the field at `path` takes `record` from the session `session`: finished, not expired, made by the
    /// session for the field, and within the field's limits.
    fn takes(&self, uploads: &Uploads, record: &super::UploadRecord, session: &str, path: &str) -> bool {
        record.is_finished()
            && record.session == session
            && record.field == path
            && !uploads.expired(record, now())
            && record.length <= self.max_size
            && (self.types.is_empty() || record.detected.is_some_and(|kind| self.types.contains(&kind)))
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
    kept: &'a [Upload],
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
        class.push_str(DROP_ZONE_CLASS);
        if !self.enabled {
            class.push(' ');
            class.push_str(DISABLED_CLASS);
        }
        out.attribute("class", &class);
        out.markup(">");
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
        self.open(out, "span", &[Part::FILE_PICKER_SUMMARY]);
        out.attribute("id", &format!("{}-summary", self.id));
        out.markup(" aria-live=\"polite\">");
        out.text(&words.none);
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
            &words.clear,
            false,
        );
        out.markup("</span></div>");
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

    /// The list of the uploads, with those the field holds, finished; updates leave it, and the uploads the module
    /// put into it, alone while the field holds the same uploads.
    fn list(&self, out: &mut HtmlWriter) {
        self.open(out, "ul", &[Part::RESUMABLE_UPLOAD_LIST]);
        out.attribute("aria-label", &self.words.list);
        if self.kept.is_empty() {
            out.markup(" hidden");
        }
        out.markup(">");
        for upload in self.kept {
            self.item(out, Some(upload));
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

    /// An upload in the list: `upload`, finished, with the hidden input that sends it; or, for `None`, the one the
    /// module copies for each file, with no name, empty and at its start.
    fn item(&self, out: &mut HtmlWriter, upload: Option<&Upload>) {
        let done = upload.is_some();
        let name = upload.map_or("", Upload::name);
        let size = upload.map(|upload| human_size(upload.size())).unwrap_or_default();
        let mut parts = vec![Part::RESUMABLE_UPLOAD_ITEM];
        if done {
            parts.push(Part::RESUMABLE_UPLOAD_ITEM_DONE);
        }
        self.open(out, "li", &parts);
        if let Some(upload) = upload {
            out.markup(" data-state=\"done\"");
            out.attribute("data-upload-id", upload.id().as_str());
            out.attribute("data-size", &upload.size().to_string());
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
            if done {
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
            &label("resume"),
            false,
        );
        self.button(
            out,
            &button(Part::RESUMABLE_UPLOAD_PAUSE),
            Some(PAUSE),
            &label("pause"),
            !done,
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
        let percent = if done { "100" } else { "0" };
        self.open(out, "div", &[Part::PROGRESS, Part::PROGRESS_STILL]);
        out.markup(">");
        self.open(out, "progress", &[Part::PROGRESS_VALUE]);
        out.markup(" max=\"100\"");
        out.attribute("value", percent);
        out.attribute("aria-label", name);
        out.markup(">");
        out.text(percent);
        out.markup("%</progress>");
        self.open(out, "span", &[Part::PROGRESS_LABEL]);
        out.markup(" aria-hidden=\"true\">");
        out.text(percent);
        out.markup("%</span></div>");
        let mut parts = vec![Part::UPLOAD_STATUS];
        if done {
            parts.push(Part::UPLOAD_STATUS_DONE);
        }
        self.open(out, "div", &parts);
        out.markup(">");
        if done {
            out.text(&self.filled("done", &[&size]));
        }
        out.markup("</div>");
        if let Some(upload) = upload {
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
        self.item(out, None);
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

impl<S, L> Component<S> for UploadField<L>
where
    L: Lens<S, Target = Vec<Upload>>,
{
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
            types: self.types.clone(),
            expires: now().saturating_add(uploads.grant_expiry().as_secs()),
            owner: self.owner.clone(),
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
            None => self.lens.get(state).cloned().unwrap_or_default(),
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
            errors.push((key, cx.text_with(key, &args)?));
        }
        let accept = (!self.types.is_empty()).then(|| {
            self.types
                .iter()
                .map(|kind| kind.accept())
                .collect::<Vec<_>>()
                .join(",")
        });
        let multiple = self.max_files > 1;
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
        let drawn = Drawn {
            id: &id,
            name: &name,
            look: &look,
            multiple,
            accept: accept.as_deref(),
            enabled,
            kept: &kept,
            texts: texts(cx)?,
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
        if self.required {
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

/// The texts of the module, with the placeholders `{0}`, `{1}` for their arguments, by their names in the template.
fn texts(cx: &RenderContext<'_>) -> Result<BTreeMap<&'static str, String>> {
    TEXTS
        .iter()
        .map(|(name, key, names)| {
            let args = names.iter().enumerate().fold(Args::new(), |args, (index, name)| {
                args.with(*name, format!("{{{index}}}"))
            });
            Ok((*name, cx.text_with(key, &args)?))
        })
        .collect()
}

impl<S, L> Field<S> for UploadField<L>
where
    L: Lens<S, Target = Vec<Upload>>,
{
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        let ids = ids(input);
        let result = if ids.is_empty() {
            if self.required {
                Err(crate::input::required())
            } else {
                self.lens.set(state, Vec::new());
                Ok(())
            }
        } else if ids.len() > self.max_files {
            Err(ValidationError::new(keys::TOO_MANY).with("count", self.max_files))
        } else {
            let session = cx.session_key().map(|key| key.to_string());
            let path = cx.field_path().map(ToString::to_string);
            let found = cx
                .extension::<Uploads>()
                .zip(session.zip(path))
                .and_then(|(uploads, (session, path))| self.uploads(uploads, &ids, &session, &path));
            match found {
                Some(found) => {
                    self.lens.set(state, found);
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
