//! The file fields (#177): [`FileField`], one file, and [`FilesField`], several, each an `<input type="file">` whose
//! files Bails keeps for the request that brings them ([`UploadedFile`]); and [`UploadProgress`], the bar that shows
//! how much of a form's files went.

use std::future::ready;
use std::marker::PhantomData;

use super::fields::{control_name, expect_element, mark};
use super::uploaded::{FileLimits, human_size, keys};
use super::{Field, FileType, FormPart, UploadedFile, ValidationError, Validator};
use crate::ajax::UPLOAD_PROGRESS_ATTRIBUTE;
use crate::{
    Binding, BoxFuture, Component, Error, ErrorKind, Markup, PageContext, Place, RenderContext, Result, TextsBuilder,
};

/// What separates a file field's name from its grant in the name of its control: `photo~<grant>`.
pub(crate) const GRANT_SEPARATOR: char = '~';

/// The messages of the file fields in each language they are written in.
const TEXTS: &[(&str, &str)] = &[
    ("en", include_str!("../../texts/files/en.ftl")),
    ("de", include_str!("../../texts/files/de.ftl")),
    ("es", include_str!("../../texts/files/es.ftl")),
    ("fr", include_str!("../../texts/files/fr.ftl")),
];

/// The languages the file fields' messages are written in: `en`, `de`, `es` and `fr`.
pub fn file_text_languages() -> impl Iterator<Item = &'static str> {
    TEXTS.iter().map(|(language, _)| *language)
}

/// Adds the messages of the file fields ([`FileField`], [`FilesField`]) to an application's texts.
pub trait FileTextsExt {
    /// Adds the file fields' messages in each of `languages` that they are written in ([`file_text_languages`]), as
    /// `["es"]`, to the application's texts in that language. In English they are Bails' default messages too, which a
    /// field shows when the application's texts have none. A key the application writes itself wins. Those of
    /// [`form_texts`](super::FormTextsExt::form_texts) include them.
    fn file_texts(self, languages: &[&str]) -> Self;
}

impl FileTextsExt for TextsBuilder {
    fn file_texts(mut self, languages: &[&str]) -> Self {
        for (language, ftl) in TEXTS {
            if languages.contains(language) {
                self = self.add_built_in(language, ftl);
            }
        }
        self
    }
}

/// What the two file fields share: whether they are required, what their file dialog offers, and what files they take.
struct FileInput {
    required: bool,
    accept: Option<String>,
    limits: FileLimits,
}

impl FileInput {
    fn new(max_files: Option<u32>) -> Self {
        Self {
            required: false,
            accept: None,
            limits: FileLimits {
                max_files,
                ..FileLimits::default()
            },
        }
    }

    fn render(
        &self,
        markup: &Markup,
        limits: &FileLimits,
        multiple: bool,
        what: &str,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        expect_element(markup, &["input"], what)?;
        if let Some(kind) = markup.element().and_then(|element| element.attribute("type"))
            && !kind.eq_ignore_ascii_case("file")
        {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "{what} needs <input type=\"file\">, but {} has type=\"{kind}\"",
                    markup.location()
                ),
            ));
        }
        let name = control_name(cx, markup)?;
        let control = cx.file_control_name(&name, limits);
        cx.set_attribute("type", "file");
        cx.set_bails_attribute("name", &control);
        cx.remove_attribute("value");
        if multiple {
            cx.set_flag("multiple");
        } else {
            cx.remove_attribute("multiple");
        }
        let types = limits.types();
        if let Some(accept) = &self.accept {
            cx.set_attribute("accept", accept);
        } else if !types.is_empty() {
            let accept: Vec<&str> = types.into_iter().map(FileType::accept).collect();
            cx.set_attribute("accept", &accept.join(","));
        }
        mark(cx, self.required);
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    /// The files `input` names, the ids Bails gave the files the request brought for the field, checked against
    /// `limits`, the field's, once more; an error for an id that names none, as one made up.
    fn files(
        &self,
        input: &[String],
        limits: &FileLimits,
        cx: &PageContext<'_>,
    ) -> std::result::Result<Vec<UploadedFile>, ValidationError> {
        let files = input
            .iter()
            .filter(|id| !id.is_empty())
            .map(|id| cx.uploaded_file(id).ok_or_else(|| ValidationError::new(keys::GRANT)))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if let Some(most) = limits.max_files
            && files.len() > most as usize
        {
            return Err(ValidationError::new(keys::TOO_MANY).with("count", most));
        }
        for file in &files {
            if let Some(most) = limits.max_size
                && file.size() > most
            {
                return Err(ValidationError::new(keys::TOO_LARGE)
                    .with("file", file.file_name())
                    .with("size", human_size(most)));
            }
            if !limits.takes(file.file_type()) {
                return Err(ValidationError::new(keys::WRONG_TYPE).with("file", file.file_name()));
            }
        }
        if let Some(most) = limits.max_total
            && files.iter().map(UploadedFile::size).sum::<u64>() > most
        {
            return Err(ValidationError::new(keys::TOO_LARGE_TOGETHER).with("size", human_size(most)));
        }
        if files.is_empty() && (self.required || cx.is_required()) {
            return Err(ValidationError::required());
        }
        Ok(files)
    }
}

/// The largest sizes a file field reads from the page's state (#1845), a `S`: what [`FileField::max_size_of`],
/// [`FilesField::max_size_of`] and [`FilesField::max_total_of`] were given.
pub struct LimitsOf<S> {
    max_size: Option<LimitOf<S>>,
    max_total: Option<LimitOf<S>>,
}

type LimitOf<S> = Box<dyn Fn(&S) -> u64 + Send + Sync>;

impl<S> From<()> for LimitsOf<S> {
    fn from((): ()) -> Self {
        Self {
            max_size: None,
            max_total: None,
        }
    }
}

/// What a file field's limits are for a state: `()` for those it was built with, or [`LimitsOf`] it.
#[doc(hidden)]
pub trait ReadLimits<S>: Send + Sync {
    /// The largest file and the largest files together, each in place of the field's own when there is one.
    fn read(&self, state: &S) -> (Option<u64>, Option<u64>);
}

impl<S> ReadLimits<S> for () {
    fn read(&self, _state: &S) -> (Option<u64>, Option<u64>) {
        (None, None)
    }
}

impl<S> ReadLimits<S> for LimitsOf<S> {
    fn read(&self, state: &S) -> (Option<u64>, Option<u64>) {
        let read = |limit: &Option<LimitOf<S>>| limit.as_ref().map(|limit| limit(state));
        (read(&self.max_size), read(&self.max_total))
    }
}

impl FileInput {
    /// The field's limits, with those `of` reads from `state` in place of its own; 0 is no limit.
    fn limits<S>(&self, of: &impl ReadLimits<S>, state: &S) -> FileLimits {
        let (max_size, max_total) = of.read(state);
        let mut limits = self.limits;
        if let Some(bytes) = max_size {
            limits.max_size = Some(bytes).filter(|bytes| *bytes > 0);
        }
        if let Some(bytes) = max_total {
            limits.max_total = Some(bytes).filter(|bytes| *bytes > 0);
        }
        limits
    }
}

/// What a file field takes, which a picker in the browser checks before its files go, so a user hears at once of a
/// file the server would refuse (#407): [`FileField`] and [`FilesField`] tell it, for a page whose state is a `S`.
pub trait FileControl<S> {
    /// Whether the field takes several files.
    fn takes_several(&self) -> bool;

    /// The most bytes a file may weigh, with the page's state `state`, if limited.
    fn file_max_size(&self, state: &S) -> Option<u64>;

    /// The most files sent at once, if limited.
    fn file_count_max(&self) -> Option<usize>;

    /// The most bytes the files may weigh together, with the page's state `state`, if limited.
    fn total_max_size(&self, state: &S) -> Option<u64>;

    /// The kinds of files the field takes, none for all.
    fn file_types(&self) -> Vec<FileType>;
}

impl FileInput {
    fn count_max(&self) -> Option<usize> {
        self.limits.max_files.map(|count| count as usize)
    }
}

/// A file field: an `<input type="file">` whose file is an `Option<`[`UploadedFile`]`>` in the state, through a lens,
/// as Wicket's `FileUploadField`; `None` when no file was chosen.
///
/// It sets the element's `type="file"`, its `name`, `accept` from its [types](Self::types), `aria-required="true"`
/// when it is [required](Self::required), and `disabled` when it is disabled; the form around it takes files
/// (`multipart/form-data`), with the JavaScript client and without.
///
/// Its limits travel with its control, signed for the session and the page, so Bails refuses a file as its bytes come:
/// one larger than [`max_size`](Self::max_size) when its bytes pass it, one whose first bytes show a kind it does not
/// take, without keeping the rest; besides, each submit's files are within the application's
/// [file limit](crate::AppBuilder::file_limit) and [number of files](crate::AppBuilder::file_count_limit). A file
/// refused is the field's error, which the form shows as any refused input. The file lives for the request: the
/// handler that takes it [persists](UploadedFile::persist) it, or reads its bytes.
///
/// ```
/// use bails::form::{FileField, FileType, UploadedFile};
/// use bails::lens;
///
/// #[derive(Default, serde::Serialize, serde::Deserialize)]
/// struct Profile {
///     photo: Option<UploadedFile>,
/// }
///
/// let photo = FileField::new(lens!(Profile => photo))
///     .required()
///     .max_size(2 * 1024 * 1024)
///     .types(&[FileType::Jpeg, FileType::Png]);
/// # fn of<C: bails::Component<Profile>>(_: C) {}
/// # of(photo);
/// ```
pub struct FileField<L, K = Place, M = ()> {
    lens: L,
    input: FileInput,
    /// The limits it reads from the state: `()`, none, or [`LimitsOf`] it.
    of: M,
    validators: Vec<Box<dyn Validator<UploadedFile>>>,
    _kind: PhantomData<fn() -> K>,
}

impl<L, K> FileField<L, K> {
    /// A file field of the `Option<UploadedFile>` `lens` points at.
    pub fn new(lens: L) -> Self {
        Self {
            lens,
            _kind: PhantomData,
            input: FileInput::new(Some(1)),
            of: (),
            validators: Vec::new(),
        }
    }
}

impl<L, K, M> FileField<L, K, M> {
    /// The same field, which must be sent a file: `required`.
    pub fn required(mut self) -> Self {
        self.input.required = true;
        self
    }

    /// The same field, which takes a file of at most `bytes`: `file-too-large`, with `$file` and `$size`.
    pub fn max_size(mut self, bytes: u64) -> Self {
        self.input.limits.max_size = Some(bytes).filter(|bytes| *bytes > 0);
        self
    }

    /// The same field, which takes a file of at most the bytes `limit` reads from the state (#1845), as a setting an
    /// administrator changes: `.max_size_of(|state: &State| state.settings.largest_file)`. It wins over
    /// [`max_size`](Self::max_size), and 0 is no limit. It is read as the field renders, for the browser and for what
    /// refuses the bytes as they come, and again as the form takes its input.
    pub fn max_size_of<S>(self, limit: impl Fn(&S) -> u64 + Send + Sync + 'static) -> FileField<L, K, LimitsOf<S>>
    where
        M: Into<LimitsOf<S>>,
    {
        let mut field = self.reading();
        field.of.max_size = Some(Box::new(limit));
        field
    }

    fn reading<S>(self) -> FileField<L, K, LimitsOf<S>>
    where
        M: Into<LimitsOf<S>>,
    {
        FileField {
            lens: self.lens,
            input: self.input,
            of: self.of.into(),
            validators: self.validators,
            _kind: PhantomData,
        }
    }

    /// The same field, which takes a file of the kinds `types` alone, as its bytes show them: `file-wrong-type`, with
    /// `$file`. The file dialog offers those kinds (`accept`). All kinds, and the files of none, by default.
    pub fn types(mut self, types: &[FileType]) -> Self {
        self.input.limits.types = types.iter().fold(0, |bits, kind| bits | kind.bit());
        self
    }

    /// The same field, whose file dialog offers, and whose drop takes, the files `accept` says, as the attribute of an
    /// input: `video/*`, `.docx,.odt`. It wins over what [`types`](Self::types) offers, and is a hint for the browser
    /// alone: the server checks the types and the validators.
    pub fn accept(mut self, accept: impl Into<String>) -> Self {
        self.input.accept = Some(accept.into());
        self
    }

    /// The same field, which also checks its file with `validator`, after those it has, as one that reads an image's
    /// size; the first that fails gives the field's error.
    pub fn validator(mut self, validator: impl Validator<UploadedFile> + 'static) -> Self {
        self.validators.push(Box::new(validator));
        self
    }
}

impl<S, L, K, M> Component<S> for FileField<L, K, M>
where
    M: ReadLimits<S>,
    L: Binding<S, K, Value = Option<UploadedFile>>,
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
        let limits = self.input.limits(&self.of, state);
        self.input.render(markup, &limits, false, "a FileField", cx)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

impl<S, L, K, M> Field<S> for FileField<L, K, M>
where
    M: ReadLimits<S>,
    L: Binding<S, K, Value = Option<UploadedFile>>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.input.required
    }

    fn takes_files(&self) -> bool {
        true
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        let limits = self.input.limits(&self.of, state);
        let result = self.input.files(input, &limits, cx).and_then(|files| {
            let file = files.into_iter().next();
            if let Some(file) = &file {
                for validator in &self.validators {
                    validator.validate_in(file, cx)?;
                }
            }
            self.lens.write(state, file);
            Ok(())
        });
        Box::pin(ready(result))
    }
}

/// A field of several files: an `<input type="file" multiple>` whose files are a `Vec<`[`UploadedFile`]`>` in the
/// state, through a lens, as Wicket's `MultiFileUploadField`; empty when none was chosen.
///
/// It is a [`FileField`] that takes several files, with the same limits for each, and its own for all of them:
/// [`max_files`](Self::max_files), `too-many-files` with `$count`, and [`max_total`](Self::max_total),
/// `files-too-large` with `$size`, checked as the files come.
///
/// ```
/// use bails::form::{FilesField, FileType, UploadedFile};
/// use bails::lens;
///
/// #[derive(Default, serde::Serialize, serde::Deserialize)]
/// struct Claim {
///     attachments: Vec<UploadedFile>,
/// }
///
/// let attachments = FilesField::new(lens!(Claim => attachments))
///     .max_files(5)
///     .max_size(10 * 1024 * 1024)
///     .max_total(20 * 1024 * 1024)
///     .types(&[FileType::Pdf, FileType::Jpeg, FileType::Png]);
/// # fn of<C: bails::Component<Claim>>(_: C) {}
/// # of(attachments);
/// ```
pub struct FilesField<L, K = Place, M = ()> {
    lens: L,
    input: FileInput,
    /// The limits it reads from the state: `()`, none, or [`LimitsOf`] it.
    of: M,
    validators: Vec<Box<dyn Validator<[UploadedFile]>>>,
    _kind: PhantomData<fn() -> K>,
}

impl<L, K> FilesField<L, K> {
    /// A field of the `Vec<UploadedFile>` `lens` points at.
    pub fn new(lens: L) -> Self {
        Self {
            lens,
            _kind: PhantomData,
            input: FileInput::new(None),
            of: (),
            validators: Vec::new(),
        }
    }
}

impl<L, K, M> FilesField<L, K, M> {
    /// The same field, which must be sent a file at least.
    pub fn required(mut self) -> Self {
        self.input.required = true;
        self
    }

    /// The same field, which takes files of at most `bytes` each: `file-too-large`, with `$file` and `$size`.
    pub fn max_size(mut self, bytes: u64) -> Self {
        self.input.limits.max_size = Some(bytes).filter(|bytes| *bytes > 0);
        self
    }

    /// The same field, which takes files of at most the bytes `limit` reads from the state each (#1845), as a setting an
    /// administrator changes: `.max_size_of(|state: &State| state.settings.largest_file)`. It wins over
    /// [`max_size`](Self::max_size), and 0 is no limit. It is read as the field renders, for the browser and for what
    /// refuses the bytes as they come, and again as the form takes its input.
    pub fn max_size_of<S>(self, limit: impl Fn(&S) -> u64 + Send + Sync + 'static) -> FilesField<L, K, LimitsOf<S>>
    where
        M: Into<LimitsOf<S>>,
    {
        let mut field = self.reading();
        field.of.max_size = Some(Box::new(limit));
        field
    }

    fn reading<S>(self) -> FilesField<L, K, LimitsOf<S>>
    where
        M: Into<LimitsOf<S>>,
    {
        FilesField {
            lens: self.lens,
            input: self.input,
            of: self.of.into(),
            validators: self.validators,
            _kind: PhantomData,
        }
    }

    /// The same field, which takes at most `count` files: `too-many-files`, with `$count`.
    pub fn max_files(mut self, count: usize) -> Self {
        self.input.limits.max_files = Some(u32::try_from(count).unwrap_or(u32::MAX)).filter(|count| *count > 0);
        self
    }

    /// The same field, which takes files of at most `bytes` together: `files-too-large`, with `$size`.
    pub fn max_total(mut self, bytes: u64) -> Self {
        self.input.limits.max_total = Some(bytes).filter(|bytes| *bytes > 0);
        self
    }

    /// The same field, which takes files of at most the bytes `limit` reads from the state together (#1845), as
    /// [`max_size_of`](Self::max_size_of): it wins over [`max_total`](Self::max_total), and 0 is no limit.
    pub fn max_total_of<S>(self, limit: impl Fn(&S) -> u64 + Send + Sync + 'static) -> FilesField<L, K, LimitsOf<S>>
    where
        M: Into<LimitsOf<S>>,
    {
        let mut field = self.reading();
        field.of.max_total = Some(Box::new(limit));
        field
    }

    /// The same field, which takes files of the kinds `types` alone: see [`FileField::types`].
    pub fn types(mut self, types: &[FileType]) -> Self {
        self.input.limits.types = types.iter().fold(0, |bits, kind| bits | kind.bit());
        self
    }

    /// The same field, whose file dialog offers, and whose drop takes, the files `accept` says, as the attribute of an
    /// input: `video/*`, `.docx,.odt`. It wins over what [`types`](Self::types) offers, and is a hint for the browser
    /// alone: the server checks the types and the validators.
    pub fn accept(mut self, accept: impl Into<String>) -> Self {
        self.input.accept = Some(accept.into());
        self
    }

    /// The same field, which also checks its files with `validator`, after those it has: a closure of
    /// `&[UploadedFile]`.
    pub fn validator(mut self, validator: impl Validator<[UploadedFile]> + 'static) -> Self {
        self.validators.push(Box::new(validator));
        self
    }
}

impl<S, L, K, M> Component<S> for FilesField<L, K, M>
where
    M: ReadLimits<S>,
    L: Binding<S, K, Value = Vec<UploadedFile>>,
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
        let limits = self.input.limits(&self.of, state);
        self.input.render(markup, &limits, true, "a FilesField", cx)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

impl<S, L, K, M> Field<S> for FilesField<L, K, M>
where
    M: ReadLimits<S>,
    L: Binding<S, K, Value = Vec<UploadedFile>>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.input.required
    }

    fn takes_files(&self) -> bool {
        true
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        let limits = self.input.limits(&self.of, state);
        let result = self.input.files(input, &limits, cx).and_then(|files| {
            if !files.is_empty() {
                for validator in &self.validators {
                    validator.validate_in(&files, cx)?;
                }
            }
            self.lens.write(state, files);
            Ok(())
        });
        Box::pin(ready(result))
    }
}

impl<S, L, K, M: ReadLimits<S>> FileControl<S> for FileField<L, K, M> {
    fn takes_several(&self) -> bool {
        false
    }

    fn file_max_size(&self, state: &S) -> Option<u64> {
        self.input.limits(&self.of, state).max_size
    }

    fn file_count_max(&self) -> Option<usize> {
        Some(1)
    }

    fn total_max_size(&self, state: &S) -> Option<u64> {
        self.input.limits(&self.of, state).max_size
    }

    fn file_types(&self) -> Vec<FileType> {
        self.input.limits.types()
    }
}

impl<S, L, K, M: ReadLimits<S>> FileControl<S> for FilesField<L, K, M> {
    fn takes_several(&self) -> bool {
        true
    }

    fn file_max_size(&self, state: &S) -> Option<u64> {
        self.input.limits(&self.of, state).max_size
    }

    fn file_count_max(&self) -> Option<usize> {
        self.input.count_max()
    }

    fn total_max_size(&self, state: &S) -> Option<u64> {
        self.input.limits(&self.of, state).max_total
    }

    fn file_types(&self) -> Vec<FileType> {
        self.input.limits.types()
    }
}

/// A bar that shows how much of its form's files went while an Ajax submit sends them (#177), on a `<progress>` inside
/// the form: `<progress bails:id="sent" bails:message-aria-label="sending"></progress>`. Bails writes it hidden; the
/// JavaScript client shows it when the form's files start to go, fills it as their bytes go, and hides it again when the
/// answer came. Meanwhile the page's veil waits for the last byte, so that it covers no bar. Without JavaScript it stays
/// hidden, and the browser shows how the request goes its own way. The bar's label is the template's, as its
/// `aria-label`, a text in the page's language with `bails:message-aria-label` (#242); its content, which a browser
/// without `<progress>` shows, too.
///
/// The client publishes the same progress to the page's scripts, as the topic `/ajax/call/progress` and the `progress`
/// of the call's Ajax call listeners, with the bytes sent and their total, for a bar of their own.
#[derive(Clone, Copy, Debug, Default)]
pub struct UploadProgress;

impl UploadProgress {
    /// A bar of the progress of its form's files.
    pub fn new() -> Self {
        Self
    }
}

impl<S> Component<S> for UploadProgress {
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
        expect_element(markup, &["progress"], "an UploadProgress")?;
        cx.set_flag(UPLOAD_PROGRESS_ATTRIBUTE);
        cx.set_flag("hidden");
        cx.remove_attribute("value");
        cx.render_element(markup, &(), state)
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Args, ComponentPath, Language, Texts};

    #[test]
    fn the_messages_are_written_in_four_languages_with_the_same_keys() {
        let keys = |ftl: &str| -> Vec<String> {
            ftl.lines()
                .filter_map(|line| line.split_once(" = ").map(|(key, _)| key.to_owned()))
                .collect()
        };
        let english = keys(TEXTS[0].1);
        assert_eq!(english.len(), 6);
        let args = Args::new()
            .with("label", "Photo")
            .with("file", "a.png")
            .with("size", "2 MB")
            .with("count", 1);
        for (language, ftl) in TEXTS {
            assert_eq!(keys(ftl), english, "{language}");
            let texts = Texts::builder().file_texts(&[language]).build().unwrap();
            for key in &english {
                let text = texts
                    .try_find(
                        &Language::parse(language).unwrap(),
                        &Language::parse(language).unwrap(),
                        &crate::text::Scope::default(),
                        &ComponentPath::root(),
                        key,
                        Some(&args),
                    )
                    .unwrap()
                    .unwrap_or_else(|| panic!("{language}: {key}"));
                assert!(text.starts_with("Photo "), "{language}: {text}");
            }
        }
        assert_eq!(file_text_languages().collect::<Vec<_>>(), ["en", "de", "es", "fr"]);
    }
}
