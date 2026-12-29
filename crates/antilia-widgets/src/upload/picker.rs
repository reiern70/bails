//! The file picker (#407): a file input drawn in Advanced Widgets' look, as a button or a zone files are dropped on,
//! with the files chosen listed and each taken out again, the limits checked before the files go, and the files chosen
//! told to the server.

use std::fmt;
use std::future::ready;

use bails::asset::Asset;
use bails::form::{FileControl, FormPart};
use bails::markup::{Element, ElementKind};
use bails::{
    Args, BoxFuture, Component, Error, ErrorKind, Event, EventContext, Head, HtmlWriter, Markup, RenderContext, Result,
};
use serde::{Deserialize, Serialize};

use crate::button::{ButtonSize, ButtonVariant};
use crate::look::{Look, Part};
use crate::{assets, modules};

/// The event a picker sends once files are chosen, with [`FILES_FIELD`].
pub const CHOSEN_EVENT: &str = "chosen";

/// The field of a [`CHOSEN_EVENT`]: the files, `[{"name":"a.png","size":12,"type":"image/png"}]`.
pub const FILES_FIELD: &str = "files";

/// The most files a [`CHOSEN_EVENT`] tells of.
pub const MOST_CHOSEN: usize = 1000;

/// The longest a [`CHOSEN_EVENT`]'s field may be, in bytes.
const MOST_CHOSEN_BYTES: usize = 256 * 1024;

/// The longest name of a file chosen, in characters; a longer one is cut.
const MOST_NAME: usize = 255;

/// The longest type of a file chosen, in characters; a longer one is dropped.
const MOST_TYPE: usize = 127;

/// The attribute of a picker's element.
pub(crate) const PICKER_ATTRIBUTE: &str = "data-antilia-file-picker";

/// The class of the file input, hidden while the module draws the picker.
pub(crate) const NATIVE_CLASS: &str = "antilia-file-picker-native";

/// Material Design's icons: the arrow of the button, the cloud of the zone and the cross.
pub(super) const UPLOAD_ICON: &str = "M9 16h6v-6h4l-7-7-7 7h4zm-4 2h14v2H5z";
const CLOUD_ICON: &str = "M19.35 10.04C18.67 6.59 15.64 4 12 4 9.11 4 6.6 5.64 5.35 8.04 2.34 8.36 0 10.91 0 14c0 3.31 \
                          2.69 6 6 6h13c2.76 0 5-2.24 5-5 0-2.64-2.05-4.78-4.65-4.96zM14 13v4h-4v-4H7l5-5 5 5h-3z";
const CROSS_ICON: &str =
    "M19 6.41L17.59 5 12 10.59 6.41 5 5 6.41 10.59 12 5 17.59 6.41 19 12 13.41 17.59 19 19 17.59 13.41 12z";

/// The style sheet of the pickers, this crate's own: the file input shown, and the picker hidden, without JavaScript.
pub(crate) static PICKER_CSS: Asset = Asset::new(
    "widgets/file-picker.css",
    "text/css; charset=utf-8",
    include_bytes!("picker.css"),
);

/// The wrapper the server writes around a picker's file input.
pub(crate) static WRAPPER: Markup = Markup::new(
    "",
    Element::new("div", &[], ElementKind::Normal),
    &[],
    "the wrapper of antilia-widgets' file picker",
);

/// The texts of the module, `{0}` and `{1}` standing for their values: the name, the key and the names of the values.
const TEXTS: &[(&str, &str, &[&str])] = &[
    ("chosen", "antilia-picker-chosen", &["count", "size"]),
    ("rejected", "antilia-picker-rejected", &["file"]),
    ("too-large", "antilia-picker-too-large", &["file", "size"]),
    ("too-many", "antilia-picker-too-many", &["count", "most"]),
    ("too-much", "antilia-picker-too-much", &["size", "most"]),
    ("remove", "antilia-picker-remove", &["file"]),
];

/// How a picker looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Design {
    /// A button of the theme, then what was chosen.
    #[default]
    Button,
    /// A zone to drop files on, with a button in it.
    DropZone,
}

impl Design {
    fn name(self) -> &'static str {
        match self {
            Design::Button => "button",
            Design::DropZone => "drop-zone",
        }
    }
}

/// A file chosen in the browser, as it told the server before sending anything: what it says cannot be trusted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChosenFile {
    name: String,
    size: u64,
    #[serde(rename = "type", default)]
    content_type: String,
}

impl ChosenFile {
    /// The file's name, at most 255 characters.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Its size, in bytes.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Its type, as the browser guesses it from the name; empty when it does not know.
    pub fn content_type(&self) -> &str {
        &self.content_type
    }
}

/// The files a [`CHOSEN_EVENT`] tells of: at most [`MOST_CHOSEN`], each name cut to 255 characters.
pub(crate) fn chosen_files(cx: &EventContext<'_>) -> Result<Vec<ChosenFile>> {
    let sent = cx.param::<String>(FILES_FIELD)?.unwrap_or_default();
    if sent.len() > MOST_CHOSEN_BYTES {
        return Err(Error::new(ErrorKind::BadRequest, "too many files chosen"));
    }
    let mut files: Vec<ChosenFile> = if sent.is_empty() {
        Vec::new()
    } else {
        serde_json::from_str(&sent).map_err(|_| Error::new(ErrorKind::BadRequest, "the files chosen are no list"))?
    };
    if files.len() > MOST_CHOSEN {
        return Err(Error::new(ErrorKind::BadRequest, "too many files chosen"));
    }
    for file in &mut files {
        if file.name.chars().count() > MOST_NAME {
            file.name = file.name.chars().take(MOST_NAME).collect();
        }
        if file.content_type.chars().count() > MOST_TYPE {
            file.content_type.clear();
        }
    }
    Ok(files)
}

/// What a picker writes inside its wrapper after the file input.
pub(crate) struct Drawn<'a> {
    pub(crate) id: &'a str,
    pub(crate) look: &'a Look,
    pub(crate) design: Design,
    pub(crate) variant: Option<ButtonVariant>,
    pub(crate) size: Option<ButtonSize>,
    pub(crate) multiple: bool,
    pub(crate) enabled: bool,
}

impl Drawn<'_> {
    /// Sets the wrapper's attributes the module reads: the design, the limits, the language and the classes of states.
    pub(crate) fn wrapper<S>(&self, cx: &mut RenderContext<'_>, limits: &dyn FileControl<S>, state: &S) {
        cx.set_attribute("id", self.id);
        cx.set_attribute(PICKER_ATTRIBUTE, self.design.name());
        if let Some(bytes) = limits.total_max_size(state) {
            cx.set_attribute("data-max-size", &bytes.to_string());
        }
        if let Some(bytes) = limits.file_max_size(state) {
            cx.set_attribute("data-file-max-size", &bytes.to_string());
        }
        if let Some(count) = limits.file_count_max().filter(|_| self.multiple) {
            cx.set_attribute("data-file-count-max", &count.to_string());
        }
        cx.set_attribute("data-locale", &cx.language().to_string());
        for (name, part) in [
            ("data-zone-over", Part::FILE_PICKER_ZONE_OVER),
            ("data-zone-invalid", Part::FILE_PICKER_ZONE_INVALID),
            ("data-file-invalid", Part::FILE_PICKER_FILE_INVALID),
        ] {
            cx.set_attribute(name, &self.look.classes(&[part]));
        }
    }

    /// The picker, as Advanced Widgets' module draws it, and the texts and the parts its module copies.
    pub(crate) fn html(&self, cx: &RenderContext<'_>) -> Result<String> {
        let pick = |one: &str, many: &str| cx.text(if self.multiple { many } else { one });
        let choose = pick("antilia-picker-choose", "antilia-picker-choose-many")?;
        let clear = cx.text("antilia-picker-clear")?;
        let mut out = HtmlWriter::new();
        let mut class = self.look.classes(&[Part::FILE_PICKER]);
        class.push_str(" antilia-file-picker-");
        class.push_str(self.design.name());
        if !self.enabled {
            class.push_str(" antilia-file-picker-disabled");
        }
        out.markup("<div");
        out.attribute("class", &class);
        out.markup(">");
        let described = format!("{0}-summary {0}-error", self.id);
        if self.design == Design::DropZone {
            self.open(&mut out, "div", &[Part::FILE_PICKER_ZONE]);
            out.attribute("aria-disabled", if self.enabled { "false" } else { "true" });
            out.markup(">");
            svg(
                &mut out,
                Some(&self.look.classes(&[Part::FILE_PICKER_ICON])),
                CLOUD_ICON,
            );
            self.open(&mut out, "span", &[Part::FILE_PICKER_PROMPT]);
            out.markup(">");
            out.text(&pick("antilia-picker-drop", "antilia-picker-drop-many")?);
            out.markup(" ");
            let parts = [
                Part::BUTTON,
                self.variant.unwrap_or(ButtonVariant::Ghost).part(),
                self.size.unwrap_or(ButtonSize::Small).part(),
                Part::FILE_PICKER_CHOOSE,
            ];
            self.button(
                &mut out,
                &parts,
                None,
                &cx.text("antilia-picker-browse")?,
                true,
                &[("aria-label", &choose), ("aria-describedby", &described)],
            );
            out.markup("</span><span class=\"antilia-file-picker-status\">");
            self.summary(&mut out, cx)?;
            self.clear(&mut out, &clear);
            out.markup("</span></div>");
        } else {
            let parts = [
                Part::BUTTON,
                self.variant.unwrap_or(ButtonVariant::Secondary).part(),
                self.size.unwrap_or(ButtonSize::Medium).part(),
                Part::FILE_PICKER_CHOOSE,
            ];
            self.button(
                &mut out,
                &parts,
                Some(UPLOAD_ICON),
                &choose,
                true,
                &[("aria-describedby", &described)],
            );
            self.summary(&mut out, cx)?;
            self.clear(&mut out, &clear);
        }
        self.open(&mut out, "ul", &[Part::FILE_PICKER_FILES]);
        out.markup(" hidden></ul>");
        self.open(&mut out, "div", &[Part::FILE_PICKER_ERROR]);
        out.attribute("id", &format!("{}-error", self.id));
        out.markup(" role=\"alert\" hidden></div></div><template>");
        self.open(&mut out, "li", &[Part::FILE_PICKER_FILE]);
        out.markup(">");
        self.open(&mut out, "span", &[Part::FILE_PICKER_NAME]);
        out.markup("></span>");
        self.open(&mut out, "span", &[Part::FILE_PICKER_SIZE]);
        out.markup("></span>");
        let remove = [
            Part::BUTTON,
            Part::BUTTON_GHOST,
            Part::BUTTON_SMALL,
            Part::BUTTON_ICON_ONLY,
            Part::FILE_PICKER_REMOVE,
        ];
        self.button(&mut out, &remove, Some(CROSS_ICON), "", true, &[]);
        out.markup("</li><ul>");
        write_texts(&mut out, cx, TEXTS)?;
        out.markup("</ul></template>");
        Ok(out.into_string())
    }

    fn summary(&self, out: &mut HtmlWriter, cx: &RenderContext<'_>) -> Result<()> {
        self.open(out, "span", &[Part::FILE_PICKER_SUMMARY]);
        out.attribute("id", &format!("{}-summary", self.id));
        out.markup(" aria-live=\"polite\">");
        out.text(&cx.text("antilia-picker-none")?);
        out.markup("</span>");
        Ok(())
    }

    fn clear(&self, out: &mut HtmlWriter, label: &str) {
        let parts = [
            Part::BUTTON,
            Part::BUTTON_GHOST,
            Part::BUTTON_SMALL,
            Part::BUTTON_ICON_ONLY,
            Part::FILE_PICKER_CLEAR,
        ];
        self.button(out, &parts, Some(CROSS_ICON), label, false, &[]);
    }

    fn open(&self, out: &mut HtmlWriter, name: &'static str, parts: &[Part]) {
        out.markup("<");
        out.markup(name);
        out.attribute("class", &self.look.classes(parts));
    }

    /// A button of `parts`, with the icon `icon`, labelled by its text or, alone with an icon, by its `aria-label`.
    fn button(
        &self,
        out: &mut HtmlWriter,
        parts: &[Part],
        icon: Option<&str>,
        label: &str,
        shown: bool,
        attributes: &[(&str, &str)],
    ) {
        let alone = parts.contains(&Part::BUTTON_ICON_ONLY);
        self.open(out, "button", parts);
        out.markup(" type=\"button\"");
        if alone && !label.is_empty() {
            out.attribute("aria-label", label);
            out.attribute("title", label);
        }
        for (name, value) in attributes {
            out.attribute(name, value);
        }
        if !self.enabled {
            out.markup(" disabled");
        }
        if !shown {
            out.markup(" hidden");
        }
        out.markup(">");
        if let Some(icon) = icon {
            self.open(out, "span", &[Part::BUTTON_ICON]);
            out.markup(" aria-hidden=\"true\">");
            svg(out, None, icon);
            out.markup("</span>");
        }
        if !alone {
            self.open(out, "span", &[Part::BUTTON_LABEL]);
            out.markup(">");
            out.text(label);
            out.markup("</span>");
        }
        out.markup("</button>");
    }
}

/// Writes the texts of a module as `<li data-text="name">`, `{0}`, `{1}` standing for their values.
pub(crate) fn write_texts(
    out: &mut HtmlWriter,
    cx: &RenderContext<'_>,
    texts: &[(&str, &str, &[&'static str])],
) -> Result<()> {
    for (name, key, values) in texts {
        let args = values.iter().enumerate().fold(Args::new(), |args, (index, value)| {
            args.with(*value, format!("{{{index}}}"))
        });
        out.markup("<li");
        out.attribute("data-text", name);
        out.markup(">");
        out.text(&cx.text_with(key, &args)?);
        out.markup("</li>");
    }
    Ok(())
}

fn svg(out: &mut HtmlWriter, class: Option<&str>, path: &str) {
    out.markup("<svg");
    if let Some(class) = class {
        out.attribute("class", class);
    }
    out.markup(" viewBox=\"0 0 24 24\" aria-hidden=\"true\" focusable=\"false\"><path fill=\"currentColor\"");
    out.attribute("d", path);
    out.markup("></path></svg>");
}

/// The handler of the files chosen.
type OnChosen<S> = Box<dyn Fn(&mut S, &[ChosenFile], &mut EventContext<'_>) + Send + Sync>;

/// A file field of Bails, [`FileField`](bails::FileField) or [`FilesField`](bails::FilesField), drawn as Advanced
/// Widgets' picker: on its `<input type="file">`, which the server wraps in a `<div>` of the component's id.
///
/// ```
/// use antilia_widgets::upload::{Design, FilePicker};
/// use bails::{FilesField, UploadedFile, lens};
///
/// #[derive(Default, serde::Serialize, serde::Deserialize)]
/// struct Album {
///     photos: Vec<UploadedFile>,
///     chosen: usize,
/// }
///
/// let photos = FilePicker::new(FilesField::new(lens!(Album => photos)).max_files(5))
///     .design(Design::DropZone)
///     .on_chosen(|album: &mut Album, files, _cx| album.chosen = files.len());
/// # fn of<C: bails::Component<Album>>(_: C) {}
/// # of(photos);
/// ```
pub struct FilePicker<S, F> {
    field: F,
    design: Design,
    variant: Option<ButtonVariant>,
    size: Option<ButtonSize>,
    on_chosen: Option<OnChosen<S>>,
}

impl<S, F> FilePicker<S, F> {
    /// The picker of `field`, a button.
    pub fn new(field: F) -> Self {
        Self {
            field,
            design: Design::Button,
            variant: None,
            size: None,
            on_chosen: None,
        }
    }

    /// The same picker in `design`.
    pub fn design(mut self, design: Design) -> Self {
        self.design = design;
        self
    }

    /// The same picker, its button choosing files of `variant`: secondary for a button, ghost in a zone, by default.
    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = Some(variant);
        self
    }

    /// The same picker, its button choosing files of `size`: medium for a button, small in a zone, by default.
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = Some(size);
        self
    }

    /// The same picker, which tells the server of the files chosen before they are sent: `handler` gets them.
    pub fn on_chosen(
        mut self,
        handler: impl Fn(&mut S, &[ChosenFile], &mut EventContext<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.on_chosen = Some(Box::new(handler));
        self
    }
}

impl<S, F> Component<S> for FilePicker<S, F>
where
    S: Send + Sync,
    F: Component<S> + FileControl<S>,
{
    fn deaf() -> bool {
        <F as Component<S>>::deaf()
    }

    fn control_id(&self, id: String) -> String {
        format!("{id}-control")
    }

    fn is_deaf(&self) -> bool {
        self.field.is_deaf()
    }

    fn loadless() -> bool {
        <F as Component<S>>::loadless()
    }

    fn is_loadless(&self) -> bool {
        self.field.is_loadless()
    }

    fn handleless() -> bool {
        <F as Component<S>>::handleless()
    }

    fn is_handleless(&self) -> bool {
        self.field.is_handleless()
    }

    fn carries(&self, handle: bails::Handle) -> bool {
        self.field.carries(handle)
    }

    fn timers(&self) -> usize {
        self.field.timers()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        crate::input::expect_element(markup, &["input"], "a FilePicker")?;
        let id = cx
            .markup_id(markup)
            .ok_or_else(|| Error::new(ErrorKind::Internal, format!("{} writes no element", markup.location())))?;
        let look = Look::around(cx);
        let drawn = Drawn {
            id: &id,
            look: &look,
            design: self.design,
            variant: self.variant,
            size: self.size,
            multiple: self.field.takes_several(),
            enabled: cx.is_enabled(),
        };
        drawn.wrapper(cx, &self.field, state);
        if self.on_chosen.is_some() && cx.is_enabled() {
            let url = cx.event_url(CHOSEN_EVENT);
            cx.set_attribute(format!("{}{CHOSEN_EVENT}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
        }
        let html = drawn.html(cx)?;
        cx.open_tag(&WRAPPER);
        cx.set_attribute("id", &format!("{id}-control"));
        cx.append_attribute("class", NATIVE_CLASS, " ");
        self.field.render(markup, state, cx)?;
        crate::input::write(cx, &html);
        cx.close_tag(&WRAPPER);
        Ok(())
    }

    fn is_visible(&self, state: &S) -> bool {
        self.field.is_visible(state)
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.field.is_enabled(state)
    }

    fn is_required(&self, state: &S) -> bool {
        self.field.is_required(state)
    }

    fn field_label(&self, state: &S) -> Option<bails::form::MessageText> {
        self.field.field_label(state)
    }

    fn form_submitter(&self, event: &str) -> Option<bails::form::FormSubmitter<'_, S>> {
        self.field.form_submitter(event)
    }

    fn loaders(&self, state: &S, loads: &mut bails::load::Loads<'_>) {
        self.field.loaders(state, loads);
    }

    fn configure(&self, state: &S, configure: &mut bails::configure::Configure) {
        self.field.configure(state, configure);
    }

    fn hears_presence(&self) -> bool {
        self.field.hears_presence()
    }

    fn row_presence(&self) -> Option<&dyn bails::hooks::RowPresence<S>> {
        self.field.row_presence()
    }

    fn presence(&self, state: &S, presence: bails::hooks::Presence, cx: &mut bails::hooks::HookContext<'_>) {
        self.field.presence(state, presence, cx);
    }

    fn rendering(&self, state: &S, stage: bails::hooks::Stage, cx: &mut bails::RenderContext<'_>) {
        self.field.rendering(state, stage, cx);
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
        let Some(handler) = self.on_chosen.as_ref().filter(|_| event.name() == CHOSEN_EVENT) else {
            return self.field.on_event(event, state, cx);
        };
        let result = chosen_files(cx).map(|files| {
            cx.keep_page();
            handler(state, &files, cx);
        });
        Box::pin(ready(result))
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.field.head(state, head)?;
        head.script(modules::FILE_PICKER_JS.url());
        for style in [
            &assets::THEMES_CSS,
            &assets::LOOK_CSS,
            &assets::UPLOADER_CSS,
            &PICKER_CSS,
        ] {
            head.style(style.url());
        }
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        self.field.form_part()
    }
}

impl<S, F: fmt::Debug> fmt::Debug for FilePicker<S, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FilePicker")
            .field("field", &self.field)
            .field("design", &self.design)
            .finish_non_exhaustive()
    }
}
