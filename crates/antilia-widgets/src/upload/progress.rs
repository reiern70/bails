//! The bar of an upload (#407), Advanced Widgets' `UploadProgressBar`: the bytes sent, how fast and how long it still
//! takes, then that the upload ended, or why it failed.

use bails::{
    Component, ComponentPath, Error, ErrorKind, EventContext, Head, HtmlWriter, Markup, RenderContext, Result,
};

use super::picker::write_texts;
use crate::look::{Look, Part};
use crate::{assets, modules};

/// The attribute of a bar's element, with the id of the element whose uploads it follows, empty for its form.
pub(crate) const PROGRESS_ATTRIBUTE: &str = "data-antilia-upload-progress";

/// The texts of the module, `{0}` and `{1}` standing for their values: the name, the key and the names of the values.
const TEXTS: &[(&str, &str, &[&str])] = &[
    ("starting", "antilia-uploader-starting", &[]),
    ("sent", "antilia-uploader-sent", &["sent", "size"]),
    ("rate", "antilia-uploader-rate", &["rate"]),
    ("remaining", "antilia-uploader-remaining", &["time"]),
    ("processing", "antilia-uploader-processing", &["size"]),
    ("done", "antilia-uploader-done", &["size"]),
    ("canceled", "antilia-uploader-canceled", &[]),
    ("failed", "antilia-uploader-failed", &[]),
    ("lost", "antilia-uploader-lost", &[]),
    ("server-error", "antilia-uploader-server-error", &["status"]),
    ("blocked", "antilia-uploader-blocked", &[]),
];

/// The bar of the uploads of its form, sent by an Ajax submit, or of an
/// [`UploadToResourceField`](super::UploadToResourceField): on a `<div>`, hidden until an upload starts.
#[derive(Clone, Debug, Default)]
pub struct UploadProgressBar {
    source: Option<String>,
}

impl UploadProgressBar {
    /// The bar of the uploads of the form it is in.
    pub fn new() -> Self {
        Self::default()
    }

    /// The bar of the uploads of the element of `id`: an upload field's or a form's.
    pub fn of(id: impl Into<String>) -> Self {
        Self {
            source: Some(id.into()),
        }
    }
}

/// The most characters of a failure's message a bar is sent.
const MOST_MESSAGE: usize = 500;

/// Shows in the [`UploadProgressBar`] at `path` that the upload failed, as when the server refused the files of a form,
/// whose Ajax call ended well all the same: in the form's `on_error`, say. It shows `message` as text, its first 500
/// characters, or the bar's own text when it is empty.
pub fn fail_upload(cx: &mut EventContext<'_>, path: &str, message: &str) {
    let message: String = message.chars().take(MOST_MESSAGE).collect();
    let id = format!("{}{path}", ComponentPath::MARKUP_ID_PREFIX);
    cx.call(
        "antilia.upload.fail",
        vec![serde_json::json!({ "id": id, "message": message })],
    );
}

impl<S> Component<S> for UploadProgressBar {
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        crate::input::expect_element(markup, &["div"], "an UploadProgressBar")?;
        if cx.markup_id(markup).is_none() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("{} writes no element", markup.location()),
            ));
        }
        let look = Look::around(cx);
        cx.append_attribute("class", &look.classes(&[Part::UPLOAD_PROGRESS]), " ");
        cx.set_attribute(PROGRESS_ATTRIBUTE, self.source.as_deref().unwrap_or_default());
        cx.set_attribute("data-locale", &cx.language().to_string());
        for (name, part) in [
            ("data-status-done", Part::UPLOAD_STATUS_DONE),
            ("data-status-failed", Part::UPLOAD_STATUS_FAILED),
        ] {
            cx.set_attribute(name, &look.classes(&[part]));
        }
        cx.set_flag("hidden");
        let mut out = HtmlWriter::new();
        let open = |out: &mut HtmlWriter, name: &'static str, part: Part| {
            out.markup("<");
            out.markup(name);
            out.attribute("class", &look.classes(&[part]));
        };
        open(&mut out, "div", Part::PROGRESS);
        out.markup(">");
        open(&mut out, "progress", Part::PROGRESS_VALUE);
        out.markup(" max=\"100\"></progress>");
        open(&mut out, "span", Part::PROGRESS_LABEL);
        out.markup(" aria-hidden=\"true\" hidden></span></div>");
        open(&mut out, "div", Part::UPLOAD_STATUS);
        out.markup(" role=\"status\"></div><template><ul>");
        write_texts(&mut out, cx, TEXTS)?;
        out.markup("</ul></template>");
        cx.open_tag(markup);
        crate::input::write(cx, &out.into_string());
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::FILE_PICKER_JS.url());
        for style in [&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::UPLOADER_CSS] {
            head.style(style.url());
        }
        Ok(())
    }
}
