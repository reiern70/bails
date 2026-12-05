//! The upload field: a form field the uploader of Advanced Widgets draws, whose value is the uploads finished.

use std::collections::BTreeMap;
use std::future::ready;

use bails::form::{Field, FormPart, ValidationError};
use bails::{Args, BoxFuture, Component, Error, ErrorKind, Head, Lens, Markup, PageContext, RenderContext, Result};
use serde::{Deserialize, Serialize};

use super::grant::Grant;
use super::tus::{self, StartParams, keys};
use super::{FileType, Upload, UploadId, Uploader, Uploads, now};

/// The key of the text of an upload a form sends that is not finished, not there any longer, another session's or
/// another field's, or outside the field's limits.
const MISSING: &str = "antilia-upload-missing";

/// What the name of the hidden input that holds an upload field's grant ends with, after the field's name:
/// `<input type="hidden" name="photos.grant" value="<grant>">`. The uploader adds the grant to the query of each of
/// its requests; a form that sends its files whole sends it before them. No field's name has a dot.
pub const GRANT_SUFFIX: &str = ".grant";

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

/// The options of the [`Uploader`] of an [`UploadField`], which the browser side reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploaderOptions {
    /// Where uploads start: the URL the uploads are mounted at. The field's grant, which each request of the uploader
    /// adds to its query, is in a hidden input of the element ([`GRANT_SUFFIX`]), apart from the options: it changes
    /// with each render, and the element is started anew only when the options change.
    pub endpoint: String,
    /// The name of the hidden inputs of the uploads finished: the field's.
    pub name: String,
    /// Whether several files may be chosen.
    pub multiple: bool,
    /// How many files the field takes.
    pub max_files: usize,
    /// What the file dialog offers, as an input's `accept` says; none for any file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accept: Option<String>,
    /// The largest a file may be, in bytes.
    pub file_max_size: u64,
    /// The bytes a piece holds at most.
    pub chunk_size: u64,
    /// What the uploads left unfinished are remembered with in the browser, to go on with them in the same place of a
    /// later page: the field's path.
    pub remembered_as: String,
    /// Whether no file can be chosen: the field is disabled.
    pub disabled: bool,
    /// The language the sizes and durations are written in.
    pub locale: String,
    /// The uploader's texts, by their names in `@antilia/core`.
    pub texts: BTreeMap<String, String>,
    /// The texts of its file picker.
    pub picker_texts: BTreeMap<String, String>,
    /// The texts of the refusals, by the keys the server names them with.
    pub error_texts: BTreeMap<String, String>,
}

/// Texts of `@antilia/core`: each its name there, its key among the widgets' texts, and the names of its arguments, in
/// the order of the placeholders `{0}`, `{1}` that `@antilia/core` fills in the browser.
type Texts = &'static [(&'static str, &'static str, &'static [&'static str])];

/// The uploader's texts.
const TEXTS: Texts = &[
    ("list", "antilia-uploader-list", &[]),
    ("ready", "antilia-uploader-ready", &[]),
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
    ("serverError", "antilia-uploader-server-error", &["status"]),
    ("canceled", "antilia-uploader-canceled", &[]),
    ("tooLarge", "antilia-uploader-too-large", &["size"]),
    ("start", "antilia-uploader-start", &["file"]),
    ("pause", "antilia-uploader-pause", &["file"]),
    ("resume", "antilia-uploader-resume", &["file"]),
    ("cancel", "antilia-uploader-cancel", &["file"]),
    ("remove", "antilia-uploader-remove", &["file"]),
    ("pauseAll", "antilia-uploader-pause-all", &[]),
    ("resumeAll", "antilia-uploader-resume-all", &[]),
    ("clearFinished", "antilia-uploader-clear-finished", &[]),
    ("reconnected", "antilia-uploader-reconnected", &[]),
    ("recalled", "antilia-uploader-recalled", &[]),
    ("resumeUploads", "antilia-uploader-resume-uploads", &[]),
    ("cancelUploads", "antilia-uploader-cancel-uploads", &[]),
    ("continueUploads", "antilia-uploader-continue-uploads", &[]),
    ("discardUploads", "antilia-uploader-discard-uploads", &[]),
    ("continueFile", "antilia-uploader-continue-file", &["file"]),
];

/// The file picker's texts, likewise.
const PICKER_TEXTS: Texts = &[
    ("choose", "antilia-picker-choose", &[]),
    ("chooseMany", "antilia-picker-choose-many", &[]),
    ("drop", "antilia-picker-drop", &[]),
    ("dropMany", "antilia-picker-drop-many", &[]),
    ("browse", "antilia-picker-browse", &[]),
    ("none", "antilia-picker-none", &[]),
    ("chosen", "antilia-picker-chosen", &["count", "size"]),
    ("clear", "antilia-picker-clear", &[]),
    ("rejected", "antilia-picker-rejected", &["file"]),
    ("tooLarge", "antilia-picker-too-large", &["file", "most"]),
    ("tooMany", "antilia-picker-too-many", &["count", "most"]),
    ("tooMuch", "antilia-picker-too-much", &["size", "most"]),
    ("remove", "antilia-picker-remove", &["file"]),
];

/// The texts of `table` for the component being rendered, with the placeholders `{0}`, `{1}` for their arguments.
fn texts(cx: &RenderContext<'_>, table: Texts) -> Result<BTreeMap<String, String>> {
    table
        .iter()
        .map(|(name, key, names)| {
            let args = names.iter().enumerate().fold(Args::new(), |args, (index, name)| {
                args.with(*name, format!("{{{index}}}"))
            });
            Ok(((*name).to_owned(), cx.text_with(key, &args)?))
        })
        .collect()
}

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
        let grant = Grant {
            field: cx.path().to_string(),
            max_size: self.max_size,
            max_files: self.max_files,
            types: self.types.clone(),
            expires: now().saturating_add(uploads.grant_expiry().as_secs()),
        };
        let kept: Vec<Upload> = match cx.input() {
            Some(input) => {
                let ids = ids(input);
                let (session, path) = (session.to_string(), cx.path().to_string());
                ids.iter()
                    .filter_map(|id| self.uploads(uploads, &[id], &session, &path))
                    .flatten()
                    .collect()
            }
            None => self.lens.get(state).cloned().unwrap_or_default(),
        };

        let size = Args::new().with("size", human_size(self.max_size));
        let mut error_texts = BTreeMap::new();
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
            error_texts.insert(key.to_owned(), cx.text_with(key, &args)?);
        }
        // The key the uploader fails an upload with when the server lost it, by itself.
        error_texts.insert("resumableUploadLost".to_owned(), cx.text(keys::LOST)?);
        let accept = (!self.types.is_empty()).then(|| {
            self.types
                .iter()
                .map(|kind| kind.accept())
                .collect::<Vec<_>>()
                .join(",")
        });
        let options = UploaderOptions {
            endpoint: cx.url_of_resource::<tus::Start>(&StartParams::default())?,
            name: name.clone(),
            multiple: self.max_files > 1,
            max_files: self.max_files,
            accept: accept.clone(),
            file_max_size: self.max_size,
            chunk_size: uploads.chunk_size(),
            remembered_as: cx.path().to_string(),
            disabled: !cx.is_enabled(),
            locale: cx.language().to_string(),
            texts: texts(cx, TEXTS)?,
            picker_texts: texts(cx, PICKER_TEXTS)?,
            error_texts,
        };
        // The element is started anew when its options change, or the uploads it holds.
        let ids: Vec<&str> = kept.iter().map(|upload| upload.id().as_str()).collect();
        crate::mark_versioned::<Uploader>(cx, &options, &ids.join(","))?;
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
        out.markup("><input type=\"file\"");
        out.attribute("name", &name);
        if self.max_files > 1 {
            out.markup(" multiple");
        }
        if let Some(accept) = &accept {
            out.attribute("accept", accept);
        }
        if !cx.is_enabled() {
            cx.out().markup(" disabled");
        }
        cx.out().markup(">");
        if !kept.is_empty() {
            let out = cx.out();
            out.markup("<ul class=\"antilia-upload-kept\">");
            for upload in &kept {
                out.markup("<li");
                out.attribute("data-upload-id", upload.id().as_str());
                out.markup(">");
                out.text(&format!("{} ({})", upload.name(), human_size(upload.size())));
                out.markup("<input type=\"hidden\"");
                out.attribute("name", &name);
                out.attribute("value", upload.id().as_str());
                out.markup("></li>");
            }
            cx.out().markup("</ul>");
        }
        cx.render_body(markup, &(), state)?;
        cx.close_tag(markup);
        Ok(())
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        crate::head::<Uploader>(head);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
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
