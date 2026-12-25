//! The theme editor, as Advanced Widgets' (#231): a user starts from a [`Theme`], changes its colors, sees widgets in
//! them, and takes the theme away as a style sheet and the Rust that makes it, [`Theme::custom`].
//!
//! [`ThemeEditor`] is a component rendered on the server. It edits an [`EditedTheme`] the page keeps in its state,
//! through a lens:
//!
//! - its settings: the theme it starts from, any of [`starts`](ThemeEditor::starts), which starts the edit again;
//!   light or dark; and the name and the class the theme is made with;
//! - each [`Property`] of the theme, `--antilia-theme-<name>`, with what it colors, a color picker, an
//!   `<input type="color">`, and its value as text, from the strict grammar of [colors](color) or of shadows. What
//!   the user types is read into numbers and written back from them, so nothing typed ever reaches a style sheet; a
//!   value the grammar refuses gets its message, and the last one it took stays;
//! - the pairs of a text and its background whose contrast is below what WCAG 2 asks for, as warnings;
//! - a preview, the application's own component ([`preview`](ThemeEditor::preview)), under the theme being edited;
//! - the theme's style sheet and its Rust, to read, to copy to the clipboard and to download.
//!
//! # The style sheet
//!
//! The theme being edited is a style sheet the editor serves itself, a resource of the component named after the
//! theme's [version](EditedTheme::version) ([`SHEET_PREFIX`]), never an inline `style`: a `<link rel="stylesheet">` in
//! the editor's element, with the page's nonce. The sheet sets the theme's custom properties
//! under a class of the editor's own ([`draft_class`]), which the preview takes; it is answered only for the version
//! the page's state holds, and cached for a year, since its URL changes with it.
//!
//! # Starting from any theme
//!
//! The server reads the values of Advanced Widgets' themes whose values are colors. Those of [`Theme::BROWSER`], of
//! the Bootstrap themes and of an application's own are what the browser computes for the page, as Advanced Widgets'
//! editor reads them: while an edit [awaits them](EditedTheme::awaits_browser), the editor renders a hidden element
//! under its start, whose values its module, `theme-editor.js`, reads and sends, each a color as `#rrggbb` or
//! `rgba(…)`; the editor reads them through the grammar, a value it refuses keeping the one it had, and renders
//! again. Without the client, such a start keeps the values of [`Theme::DEFAULT`], or of [`Theme::DARK`] for a dark
//! theme.
//!
//! # As the user types
//!
//! With the client, each value is sent by Ajax once the user stopped typing ([`TYPING_DEBOUNCE`](bails::ajax::TYPING_DEBOUNCE)), or moving the
//! picker: the answer changes the link's URL, and the browser swaps the style sheet, keeping the old one until the new
//! one has loaded; it updates the field's picker or its text, the warnings and the export. A new start renders the
//! editor again. Without the client, «Apply» posts every value, and «Start again» the theme to start from.
//!
//! ```
//! use antilia_widgets::theme_editor::{EditedTheme, ThemeEditor};
//! use bails::lens;
//!
//! #[derive(Default)]
//! struct Studio {
//!     theme: EditedTheme,
//! }
//!
//! // In the template: <div bails:id="editor"></div>
//! let editor = ThemeEditor::new(lens!(Studio => theme));
//! # let _ = editor;
//! ```
//!
//! # Where the theme is kept
//!
//! In the page's state, where the lens points: a few hundred bytes, one for each tab, gone with the page. An
//! application that keeps it longer writes it into a store of its own: as JSON its values are CSS, and are read back
//! through the grammar. It is never kept in a cookie, which the browser would send with every request.

pub mod color;
mod edited;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::future::ready;
use std::sync::Arc;
use std::time::Duration;

use bails::ajax::AjaxAttributes;
use bails::asset::Asset;
use bails::form::{Button, ChoiceRenderer, FeedbackPanel, Field, Form, FormPart, INVALID_CLASS, ValidationError};
use bails::{
    Announcement, Answer, Args, BoxFuture, Child, Component, ComponentExt, ComponentPath, Container, Error, ErrorKind,
    Event, EventContext, Given, Head, Label, Lens, ListView, Markup, PageContext, Params, RenderContext,
    ResourceContext, Result,
};
use http::HeaderValue;
use http::header::X_CONTENT_TYPE_OPTIONS;
use sha2::{Digest, Sha256};

pub use color::{Length, Rgba, Shadow, ShadowLayer, Unit, ValueError};
pub use edited::{ContrastWarning, EditedTheme, Property, VARIABLE_PREFIX};

use edited::SCHEME;

use crate::clipboard::Clipboard;
use crate::dropdown::Dropdown;
use crate::input;
use crate::look::{Look, Part, dressed};
use crate::style::bootstrap_mode;
use crate::theme::{Shade, Theme, ThemeError, ThemeLabels};

#[bails::template("theme_editor.html")]
struct EditorView;

#[bails::template("compact.html")]
struct CompactView;

/// The editor's style sheet, `theme_editor.css`, this crate's own, not Advanced Widgets' (#119): its settings, its
/// properties in columns, its preview and its export.
pub(crate) static THEME_EDITOR_CSS: Asset = Asset::new(
    "widgets/theme-editor.css",
    "text/css; charset=utf-8",
    include_bytes!("theme_editor.css"),
);

/// The prefix of the resource of the editor's `sheet`, the style sheet of the theme being edited, which ends with
/// the theme's [version](EditedTheme::version): `theme-0a1b2c3d4e5f6789`.
pub const SHEET_PREFIX: &str = "theme-";

/// The resource of a download of the export: `file`.
const FILE_RESOURCE: &str = "file";

/// The prefix of the class of an editor's draft: `antilia-edit-`.
pub const DRAFT_CLASS_PREFIX: &str = "antilia-edit-";

/// What a year of caching says of a style sheet whose URL changes with it.
const CACHE_A_YEAR: &str = "private, max-age=31536000, immutable";

/// How long the client waits for the picker to rest before it sends its color.
const PICKER_DEBOUNCE: Duration = Duration::from_millis(150);

/// The ids of the editor's parts.
const SHEET: &str = "sheet";
const FORM: &str = "form";
const NAME_ERROR: &str = "name_error";
const CLASS_ERROR: &str = "class_error";
const CONTRAST: &str = "contrast";
const SAMPLE: &str = "sample";
const EXPORT: &str = "export";
const PICKER: &str = "picker";
const VALUE: &str = "value";
const ERROR: &str = "error";

/// The event of the values the browser computed for an edit's start, and its field that names the start.
const COMPUTED_EVENT: &str = "computed";
const START_FIELD: &str = "start";

/// The attribute of the element under a start whose values the browser computes: the start's name.
const PROBE_ATTRIBUTE: &str = "data-antilia-theme-probe";

/// The attribute of the names of the values the browser reads, apart by spaces.
const NAMES_ATTRIBUTE: &str = "data-antilia-theme-names";

/// The class an editor's preview is under, whose custom properties its style sheet sets: `antilia-edit-`, then 16
/// hexadecimal digits of the SHA-256 of the editor's path. It stays the same as the user edits, so the browser keeps
/// the old style sheet while the new one loads; an application that puts the theme being edited on other elements
/// too, such as the page's `<body>`, gives them this class ([`draft_theme`]).
pub fn draft_class(editor: &ComponentPath) -> String {
    let digest = Sha256::digest(editor.as_str().as_bytes());
    digest[..8]
        .iter()
        .fold(String::from(DRAFT_CLASS_PREFIX), |mut class, byte| {
            class.push_str(&format!("{byte:02x}"));
            class
        })
}

/// The theme being edited by the editor at `editor`, as its preview is under it: [`Theme::custom`] of the
/// [draft's class](draft_class), dark as `edited` is. Its colors are those of the editor's style sheet, which the
/// page has while it shows the editor.
pub fn draft_theme(editor: &ComponentPath, edited: &EditedTheme) -> Theme {
    edited.draft_theme(&draft_class(editor))
}

/// The lens of the edited theme in the page's state.
type Edited<S> = Arc<dyn Lens<S, Target = EditedTheme>>;

/// What the application runs after each edit the editor took.
type Handler<S> = Arc<dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync>;

/// The theme editor: see the [module](self).
pub struct ThemeEditor<S> {
    theme: Edited<S>,
    starts: Arc<Vec<Theme>>,
    preview: Option<Arc<dyn Component<S>>>,
    on_edit: Option<Handler<S>>,
    compact: bool,
    view: Box<dyn Component<S>>,
}

impl<S: Send + Sync + 'static> ThemeEditor<S> {
    /// An editor of the theme `theme` points at in the page's state, without a preview, which starts from any of
    /// [`Theme::all`].
    pub fn new(theme: impl Lens<S, Target = EditedTheme> + 'static) -> Self {
        let theme: Edited<S> = Arc::new(theme);
        let starts = Arc::new(Theme::all());
        let view = assemble(&theme, &starts, None, None);
        ThemeEditor {
            theme,
            starts,
            preview: None,
            on_edit: None,
            compact: false,
            view,
        }
    }

    /// The same editor, which offers to start from `themes`, such as [`Theme::all`] and the application's own, and
    /// from the theme the edit started from, if they lack it.
    pub fn starts(mut self, themes: Vec<Theme>) -> Self {
        self.starts = Arc::new(themes);
        self.reassemble()
    }

    /// The same editor, which shows `preview` under the theme being edited, in its element `sample`: a panel of the
    /// application's, with the widgets it wants to see in the theme, which renders its template inside that element.
    pub fn preview(mut self, preview: impl Component<S> + 'static) -> Self {
        self.preview = Some(Arc::new(preview));
        self.reassemble()
    }

    /// The same editor, which runs `handler` after each edit it took, once it added its own parts to the Ajax answer:
    /// to render again what else shows the theme, such as the page's `<body>` under the [draft](draft_theme).
    pub fn on_edit(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_edit = Some(Arc::new(handler));
        self.reassemble()
    }

    /// The same editor in a compact form, as Advanced Widgets': each property by its short name beside its color
    /// picker, or its text when it is no plain color; the class, the style sheet and its copy. It has no choice of
    /// the theme it starts from, which the application offers, no name of the theme, no check of the contrasts and no
    /// Rust (#1073).
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self.reassemble()
    }

    fn reassemble(mut self) -> Self {
        let (preview, on_edit) = (self.preview.clone(), self.on_edit.clone());
        self.view = if self.compact {
            assemble_compact(&self.theme, preview, on_edit)
        } else {
            assemble(&self.theme, &self.starts, preview, on_edit)
        };
        self
    }
}

impl<S: Send + Sync + 'static> Component<S> for ThemeEditor<S> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.append_attribute("class", "antilia-theme-editor", " ");
        if self.compact {
            cx.append_attribute("class", "antilia-theme-editor-compact", " ");
        }
        self.view.render(markup, state, cx)
    }

    /// A new start renders the editor again.
    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        self.view.child(markup, state, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.view.for_each_child(markup, state, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.view.child_ids(markup)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        self.view.on_event(event, state, cx)
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        self.view.on_announcement(announcement);
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        for style in Theme::styles() {
            head.style(style.url());
        }
        // The buttons' styles, `.ant-button`, which Advanced Widgets ships in the wizard's style sheet and the
        // uploader's alone, as the CRUD panel takes them: reiern70/advanced-widgets#206.
        head.style(crate::assets::WIZARD_CSS.url());
        head.style(THEME_EDITOR_CSS.url());
        head.script(crate::modules::THEME_EDITOR_JS.url());
        self.view.head(state, head)
    }
}

/// The path of the editor of a component of its form: the part of `path` before the last `form`, the editor's form,
/// since no part of the editor's form below it is named so.
fn editor_of(path: &ComponentPath) -> ComponentPath {
    let segments: Vec<&str> = path.segments().collect();
    let end = segments.iter().rposition(|segment| *segment == FORM).unwrap_or(0);
    let mut editor = ComponentPath::root();
    for segment in &segments[..end] {
        // The segments come from a path, so each is one.
        let _ = editor.push(segment);
    }
    editor
}

/// The path of the part `id` of the component at `parent`.
fn part(parent: &ComponentPath, id: &str) -> String {
    parent
        .child(id)
        .map(|path| path.as_str().to_owned())
        .unwrap_or_default()
}

/// Adds to the answer what every edit changes, the style sheet's link, the warnings and the export, and `more` of the
/// editor's parts, then runs the application's handler.
fn edited<S>(state: &mut S, cx: &mut EventContext<'_>, on_edit: Option<&Handler<S>>, more: &[&str]) {
    let editor = editor_of(cx.path());
    for id in [SHEET, CONTRAST, EXPORT].iter().chain(more) {
        cx.add(part(&editor, id));
    }
    if let Some(handler) = on_edit {
        handler(state, cx);
    }
}

/// Renders the editor at `editor` again after a new start, and runs the application's handler.
fn restarted<S>(editor: &ComponentPath, state: &mut S, cx: &mut EventContext<'_>, on_edit: Option<&Handler<S>>) {
    cx.add(editor.as_str());
    if let Some(handler) = on_edit {
        handler(state, cx);
    }
}

/// The parts of the editor, with their components.
fn assemble<S: Send + Sync + 'static>(
    theme: &Edited<S>,
    starts: &Arc<Vec<Theme>>,
    preview: Option<Arc<dyn Component<S>>>,
    on_edit: Option<Handler<S>>,
) -> Box<dyn Component<S>> {
    let start = {
        let on_edit = on_edit.clone();
        let (theme, starts) = (theme.clone(), starts.clone());
        Dropdown::new(Start(theme.clone()), move |state: &S| {
            offered(&starts, theme.get(state))
        })
        .renderer(ThemeLabels)
        .required()
        .on_update("change", move |state: &mut S, cx: &mut EventContext<'_>| {
            restarted(&editor_of(cx.path()), state, cx, on_edit.as_ref());
        })
    };
    let again = {
        let on_edit = on_edit.clone();
        Button::new(move |state: &mut S, cx: &mut EventContext<'_>| {
            restarted(&editor_of(cx.path()), state, cx, on_edit.as_ref());
        })
    };
    let probe = Probe {
        theme: theme.clone(),
        on_edit: on_edit.clone(),
    };
    let scheme = scheme(theme, on_edit.clone(), SchemeLabels);
    let name = named(Place::name(theme.clone()), read_name, NAME_ERROR, on_edit.clone());
    let class = named(Place::class(theme.clone()), read_class, CLASS_ERROR, on_edit.clone());
    let properties = {
        let theme = theme.clone();
        let on_edit = on_edit.clone();
        ListView::new(
            |_: &S| Property::ALL.to_vec(),
            move |property: Property| row(&theme, property, on_edit.clone()),
        )
    };
    let apply = Button::new(|_: &mut S, cx: &mut EventContext<'_>| {
        let editor = editor_of(cx.path());
        cx.add(editor.as_str());
    });
    let form = Form::new(editor_view::Form {
        restart: Form::new(editor_view::form::Restart {
            start,
            again: dressed(again, &[Part::BUTTON]),
        })
        .independent(),
        scheme,
        name,
        name_error: FeedbackPanel::of("name"),
        class,
        class_error: FeedbackPanel::of("class"),
        properties,
        apply: dressed(apply, &[Part::BUTTON, Part::BUTTON_PRIMARY]),
    })
    .on_error(|_: &mut S, cx: &mut EventContext<'_>| {
        let editor = editor_of(cx.path());
        cx.add(editor.as_str());
    });
    let text = |file: File| {
        let theme = theme.clone();
        dressed(
            Label::new(move |state: &S| theme.get(state).map(|edited| file.text(edited)).unwrap_or_default()),
            &[Part::THEME_EDITOR_CSS],
        )
    };
    let download = |file: File| {
        dressed(
            Download {
                theme: theme.clone(),
                file,
            },
            &[Part::THEME_EDITOR_COPY],
        )
    };
    let copy = |file: File| {
        let theme = theme.clone();
        dressed(
            Clipboard::copying(move |state: &S| theme.get(state).map(|edited| file.text(edited)).unwrap_or_default()),
            &[Part::THEME_EDITOR_COPY],
        )
    };
    Box::new(EditorView {
        sheet: Sheet { theme: theme.clone() },
        probe,
        form,
        contrast: Warnings { theme: theme.clone() },
        sample: Sample {
            theme: theme.clone(),
            preview,
        },
        export: Container::new(editor_view::Export {
            css: text(File::Css),
            css_file: download(File::Css),
            css_copy: copy(File::Css),
            rust: text(File::Rust),
            rust_file: download(File::Rust),
            rust_copy: copy(File::Rust),
        })
        .with_markup_id(),
    })
}

/// The parts of the compact editor, those of the full one it has at the same paths.
fn assemble_compact<S: Send + Sync + 'static>(
    theme: &Edited<S>,
    preview: Option<Arc<dyn Component<S>>>,
    on_edit: Option<Handler<S>>,
) -> Box<dyn Component<S>> {
    let properties = {
        let (theme, on_edit) = (theme.clone(), on_edit.clone());
        ListView::new(
            |_: &S| compact_names(),
            move |name: &'static str| compact_row(&theme, name, on_edit.clone()),
        )
    };
    let apply = Button::new(|_: &mut S, cx: &mut EventContext<'_>| {
        let editor = editor_of(cx.path());
        cx.add(editor.as_str());
    });
    let css = {
        let theme = theme.clone();
        move |state: &S| {
            theme
                .get(state)
                .map(|edited| File::Css.text(edited))
                .unwrap_or_default()
        }
    };
    Box::new(CompactView {
        sheet: Sheet { theme: theme.clone() },
        probe: Probe {
            theme: theme.clone(),
            on_edit: on_edit.clone(),
        },
        form: Form::new(compact_view::Form {
            properties,
            class: named(Place::class(theme.clone()), read_class, CLASS_ERROR, on_edit),
            class_error: FeedbackPanel::of("class"),
            apply: dressed(apply, &[Part::BUTTON, Part::BUTTON_PRIMARY]),
        })
        .on_error(|_: &mut S, cx: &mut EventContext<'_>| {
            let editor = editor_of(cx.path());
            cx.add(editor.as_str());
        }),
        contrast: hidden(),
        export: Container::new(compact_view::Export {
            css: dressed(Label::new(css.clone()), &[Part::THEME_EDITOR_CSS]),
            css_copy: dressed(Clipboard::copying(css), &[Part::THEME_EDITOR_COPY]),
        })
        .with_markup_id(),
        sample: Sample {
            theme: theme.clone(),
            preview,
        },
    })
}

/// A part of the full editor the compact one does not show, at the path the edits add.
fn hidden<S: Send + Sync + 'static>() -> impl Component<S> {
    Container::empty().with_markup_id().visible_when(|_: &S| false)
}

/// The names of the compact editor's rows: the properties', and the color scheme's after the veil's, as Advanced
/// Widgets orders them.
fn compact_names() -> Vec<&'static str> {
    let mut names = Vec::with_capacity(Property::ALL.len() + 1);
    for property in Property::ALL {
        names.push(property.name());
        if property == Property::Veil {
            names.push(SCHEME);
        }
    }
    names
}

/// A row of the compact editor, with its components.
type CompactRow<S> = compact_view::form::Properties<
    Box<dyn Component<S>>,
    Message,
    FeedbackPanel,
    Box<dyn Component<S>>,
    Box<dyn Component<S>>,
    Box<dyn Component<S>>,
>;

/// The row `name` of the compact editor: what it is, then its picker, its text or the choice of the color scheme.
fn compact_row<S: Send + Sync + 'static>(
    theme: &Edited<S>,
    name: &'static str,
    on_edit: Option<Handler<S>>,
) -> CompactRow<S> {
    let variable = Box::new(
        Label::new(move |_: &S| name.to_owned())
            .set_attribute("title", move |_: &S| format!("{VARIABLE_PREFIX}{name}")),
    );
    let Some(property) = Property::named(name) else {
        return compact_view::form::Properties {
            variable,
            description: Message(Cow::Borrowed("antilia-theme-editor-property-color-scheme")),
            error: FeedbackPanel::within_parent(),
            picker: Box::new(hidden()),
            value: Box::new(hidden()),
            scheme: Box::new(scheme(theme, on_edit, SchemeValues)),
        };
    };
    let row = row(theme, property, on_edit);
    compact_view::form::Properties {
        variable,
        description: row.description,
        error: row.error,
        picker: row.picker,
        value: if property.has_picker() {
            Box::new(hidden())
        } else {
            row.value
        },
        scheme: Box::new(hidden()),
    }
}

/// The choice of light or dark.
fn scheme<S: Send + Sync + 'static, L: ChoiceRenderer<bool> + 'static>(
    theme: &Edited<S>,
    on_edit: Option<Handler<S>>,
    labels: L,
) -> impl Component<S> + use<S, L> {
    Dropdown::new(Place::dark(theme.clone()), |_: &S| vec![false, true])
        .renderer(labels)
        .required()
        .on_update("change", move |state: &mut S, cx: &mut EventContext<'_>| {
            edited(state, cx, on_edit.as_ref(), &[SAMPLE]);
        })
}

/// The themes the editor offers to start from: `starts`, and the start of `edited` if they lack it.
fn offered(starts: &[Theme], edited: Option<&EditedTheme>) -> Vec<Theme> {
    let mut themes = starts.to_vec();
    if let Some(start) = edited.map(EditedTheme::start)
        && !themes.contains(start)
    {
        themes.push(start.clone());
    }
    themes
}

/// The names of the values the browser computes for a start: its darkness, then each [`Property`]'s.
fn computed_names() -> impl Iterator<Item = &'static str> {
    std::iter::once(SCHEME).chain(Property::ALL.into_iter().map(Property::name))
}

/// The hidden element under the start of an edit that [awaits the browser](EditedTheme::awaits_browser), whose values
/// the module reads and sends as [`COMPUTED_EVENT`].
struct Probe<S> {
    theme: Edited<S>,
    on_edit: Option<Handler<S>>,
}

impl<S: Send + Sync> Component<S> for Probe<S> {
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

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if let Some(start) = self.theme.get(state).map(EditedTheme::start) {
            cx.append_attribute("class", &start.classes(), " ");
            if let Some(mode) = start.bootstrap_mode() {
                cx.set_attribute(crate::theme::BOOTSTRAP_MODE_ATTRIBUTE, mode);
            }
            cx.set_attribute(PROBE_ATTRIBUTE, start.name());
        }
        cx.set_attribute(NAMES_ATTRIBUTE, &computed_names().collect::<Vec<_>>().join(" "));
        if cx.is_enabled() {
            let url = cx.event_url(COMPUTED_EVENT);
            cx.set_attribute(format!("{}{COMPUTED_EVENT}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
        }
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn is_visible(&self, state: &S) -> bool {
        self.theme.get(state).is_some_and(EditedTheme::awaits_browser)
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    /// Takes the values the browser computed for the start it names, if the edit still awaits them: a start the user
    /// left meanwhile is ignored.
    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        if event.name() != COMPUTED_EVENT {
            let refused = format!("a theme editor's probe takes no `{}` events", event.name());
            return Box::pin(ready(Err(Error::new(ErrorKind::BadRequest, refused))));
        }
        let read = |name: &str| cx.param::<String>(name).ok().flatten();
        let start = read(START_FIELD);
        let computed: BTreeMap<&str, String> = computed_names().filter_map(|name| Some((name, read(name)?))).collect();
        let Some(edited) = self.theme.get_mut(state) else {
            return Box::pin(ready(Ok(())));
        };
        if !edited.awaits_browser() || start.as_deref() != Some(edited.start().name()) {
            return Box::pin(ready(Ok(())));
        }
        edited.computed(|name| computed.get(name).map(String::as_str));
        let editor = cx.path().parent().unwrap_or_default();
        restarted(&editor, state, cx, self.on_edit.as_ref());
        Box::pin(ready(Ok(())))
    }
}

/// The field of the theme's name or class, checked as [`Theme::custom`] checks it, with its message in `error`.
fn named<S: Send + Sync + 'static>(
    place: Place<S, String>,
    read: Reader<String>,
    error: &'static str,
    on_edit: Option<Handler<S>>,
) -> impl Component<S> {
    dressed(
        Typed {
            place,
            read,
            write: String::clone,
        },
        &[Part::THEME_EDITOR_CLASS],
    )
    .on_change(move |state: &mut S, cx: &mut EventContext<'_>| {
        let form = cx.path().parent().unwrap_or_default();
        cx.add(part(&form, error));
        edited(state, cx, on_edit.as_ref(), &[]);
    })
    .on_update_error(move |_: &mut S, cx: &mut EventContext<'_>| {
        let field = cx.path().clone();
        let form = field.parent().unwrap_or_default();
        cx.add(part(&form, error));
        cx.add(field.as_str());
    })
}

/// A row of the properties, with its components.
type Row<S> = editor_view::form::Properties<
    Box<dyn Component<S>>,
    Message,
    Box<dyn Component<S>>,
    Box<dyn Component<S>>,
    FeedbackPanel,
>;

/// A row of the properties: its custom property, what it colors, its picker, its value as text and its message.
fn row<S: Send + Sync + 'static>(theme: &Edited<S>, property: Property, on_edit: Option<Handler<S>>) -> Row<S> {
    let picker = {
        let on_edit = on_edit.clone();
        Picker {
            theme: theme.clone(),
            property,
        }
        .on_change(move |state: &mut S, cx: &mut EventContext<'_>| {
            let row = cx.path().parent().unwrap_or_default();
            edited(state, cx, on_edit.as_ref(), &[]);
            cx.add(part(&row, VALUE));
            cx.add(part(&row, ERROR));
        })
        .ajax_attributes("input", AjaxAttributes::new().debounce(PICKER_DEBOUNCE))
        .on_update_error(|_: &mut S, cx: &mut EventContext<'_>| {
            let row = cx.path().parent().unwrap_or_default();
            cx.add(part(&row, ERROR));
        })
    };
    let value: Box<dyn Component<S>> = match property.slot() {
        Some(slot) => Box::new(value_field(
            Typed {
                place: Place::color(theme.clone(), slot),
                read: |text| Rgba::parse(text).map_err(value_error),
                write: |color| color.css(),
            },
            on_edit,
        )),
        None => Box::new(value_field(
            Typed {
                place: Place::shadow(theme.clone()),
                read: |text| Shadow::parse(text).map_err(value_error),
                write: Shadow::css,
            },
            on_edit,
        )),
    };
    editor_view::form::Properties {
        variable: Box::new(Label::new(move |_: &S| property.variable())),
        description: Message(Cow::Owned(property.description_key())),
        picker: Box::new(picker),
        value,
        error: FeedbackPanel::within_parent(),
    }
}

/// A property's value as text, sent as the user types, and again when they leave it, to show it as it was read.
fn value_field<S, C>(field: C, on_edit: Option<Handler<S>>) -> impl Component<S>
where
    S: Send + Sync + 'static,
    C: Component<S> + 'static,
{
    let left = on_edit.clone();
    let update = move |state: &mut S, cx: &mut EventContext<'_>, on_edit: Option<&Handler<S>>| {
        let row = cx.path().parent().unwrap_or_default();
        edited(state, cx, on_edit, &[]);
        cx.add(part(&row, PICKER));
        cx.add(part(&row, ERROR));
        cx.add(part(&row, VALUE));
    };
    dressed(field, &[Part::THEME_EDITOR_FIELD])
        .on_change(move |state: &mut S, cx: &mut EventContext<'_>| update(state, cx, on_edit.as_ref()))
        .on_update("change", move |state: &mut S, cx: &mut EventContext<'_>| {
            update(state, cx, left.as_ref());
        })
        .on_update_error(|_: &mut S, cx: &mut EventContext<'_>| {
            let row = cx.path().parent().unwrap_or_default();
            cx.add(part(&row, ERROR));
            cx.add(part(&row, VALUE));
        })
}

/// The message of a name or a class [`Theme::custom`] refused.
fn theme_error(error: ThemeError) -> ValidationError {
    match error {
        ThemeError::Taken(_) => ValidationError::new("antilia-theme-editor-taken"),
        ThemeError::Name(_) | ThemeError::Class(_) => ValidationError::new("antilia-theme-editor-refused"),
    }
}

/// The message of a value the grammar refused: `antilia-theme-editor-<key>`.
fn value_error(error: ValueError) -> ValidationError {
    ValidationError::new(format!("antilia-theme-editor-{}", error.key()))
}

/// The longest name or class the editor takes, which keeps the page's state small.
const MAX_NAME_LEN: usize = 64;

/// Refuses an empty name or class, or one too long.
fn sized(text: &str) -> std::result::Result<(), ValidationError> {
    if text.is_empty() {
        Err(value_error(ValueError::Empty))
    } else if text.len() > MAX_NAME_LEN {
        Err(value_error(ValueError::TooLong))
    } else {
        Ok(())
    }
}

/// The theme's name, as [`Theme::custom`] takes it.
fn read_name(text: &str) -> std::result::Result<String, ValidationError> {
    sized(text)?;
    Theme::custom(text, "antilia-x", Shade::Light)
        .map(|_| text.to_owned())
        .map_err(theme_error)
}

/// The theme's class, as [`Theme::custom`] takes it.
fn read_class(text: &str) -> std::result::Result<String, ValidationError> {
    sized(text)?;
    Theme::custom("x", text, Shade::Light)
        .map(|_| text.to_owned())
        .map_err(theme_error)
}

/// How a field of the editor's reads its text.
type Reader<T> = fn(&str) -> std::result::Result<T, ValidationError>;

/// A text field of the editor's, an `<input>`: its text, trimmed, is read by `read`, which refuses with the editor's
/// own messages, empty text as any other, and the value it holds is written by `write`.
struct Typed<S, T: 'static> {
    place: Place<S, T>,
    read: Reader<T>,
    write: fn(&T) -> String,
}

impl<S: Send + Sync, T: Send + Sync + 'static> Component<S> for Typed<S, T> {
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

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        input::expect_element(markup, &["input"], "a theme editor's field")?;
        let name = input::control_name(cx, markup)?;
        let text = match cx.input() {
            Some(input) => input.first().cloned().unwrap_or_default(),
            None => self.place.get(state).map(self.write).unwrap_or_default(),
        };
        cx.set_attribute("name", &name);
        cx.set_attribute("value", &text);
        if !cx.is_enabled() {
            cx.set_flag("disabled");
        }
        if cx.is_invalid() {
            cx.set_attribute("aria-invalid", "true");
            cx.append_attribute("class", INVALID_CLASS, " ");
        }
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S: Send + Sync, T: Send + Sync + 'static> Field<S> for Typed<S, T> {
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        let sent = input.first().map_or("", |sent| sent.trim());
        let result = (self.read)(sent).map(|value| {
            if let Some(place) = self.place.get_mut(state) {
                *place = value;
            }
        });
        Box::pin(ready(result))
    }
}

/// How a place reads the edited theme.
type Read<T> = Box<dyn for<'a> Fn(&'a EditedTheme) -> &'a T + Send + Sync>;

/// How a place writes the edited theme.
type Write<T> = Box<dyn for<'a> Fn(&'a mut EditedTheme) -> &'a mut T + Send + Sync>;

/// A place in the edited theme.
struct Place<S, T: 'static> {
    theme: Edited<S>,
    get: Read<T>,
    get_mut: Write<T>,
}

impl<S> Place<S, String> {
    fn name(theme: Edited<S>) -> Self {
        Place {
            theme,
            get: Box::new(|edited| &edited.name),
            get_mut: Box::new(|edited| &mut edited.name),
        }
    }

    fn class(theme: Edited<S>) -> Self {
        Place {
            theme,
            get: Box::new(|edited| &edited.class),
            get_mut: Box::new(|edited| &mut edited.class),
        }
    }
}

impl<S> Place<S, bool> {
    fn dark(theme: Edited<S>) -> Self {
        Place {
            theme,
            get: Box::new(|edited| &edited.values.dark),
            get_mut: Box::new(|edited| &mut edited.values.dark),
        }
    }
}

impl<S> Place<S, Rgba> {
    fn color(theme: Edited<S>, slot: usize) -> Self {
        Place {
            theme,
            get: Box::new(move |edited| &edited.values.colors[slot]),
            get_mut: Box::new(move |edited| &mut edited.values.colors[slot]),
        }
    }
}

impl<S> Place<S, Shadow> {
    fn shadow(theme: Edited<S>) -> Self {
        Place {
            theme,
            get: Box::new(|edited| &edited.values.shadow),
            get_mut: Box::new(|edited| &mut edited.values.shadow),
        }
    }
}

impl<S, T: 'static> Lens<S> for Place<S, T> {
    type Target = T;

    fn get<'s>(&self, state: &'s S) -> Option<&'s T> {
        self.theme.get(state).map(|edited| (self.get)(edited))
    }

    fn get_mut<'s>(&self, state: &'s mut S) -> Option<&'s mut T> {
        self.theme.get_mut(state).map(|edited| (self.get_mut)(edited))
    }
}

/// The theme the edit started from, which starts it again when it is written.
struct Start<S>(Edited<S>);

impl<S> Lens<S> for Start<S> {
    type Target = Theme;

    fn get<'s>(&self, state: &'s S) -> Option<&'s Theme> {
        self.0.get(state).map(|edited| &edited.start)
    }

    fn get_mut<'s>(&self, state: &'s mut S) -> Option<&'s mut Theme> {
        self.0.get_mut(state).map(|edited| &mut edited.start)
    }

    /// Starts again from the theme, with its colors.
    fn set(&self, state: &mut S, value: Theme) -> bool {
        match self.0.get_mut(state) {
            Some(edited) => {
                edited.restart(&value);
                true
            }
            None => false,
        }
    }
}

/// The labels of light and dark.
struct SchemeLabels;

impl ChoiceRenderer<bool> for SchemeLabels {
    fn value(&self, dark: &bool) -> String {
        (if *dark { "dark" } else { "light" }).to_owned()
    }

    fn label(&self, dark: &bool, cx: &RenderContext<'_>) -> String {
        let key = if *dark {
            "antilia-theme-editor-dark"
        } else {
            "antilia-theme-editor-light"
        };
        cx.text(key).unwrap_or_else(|_| self.value(dark))
    }
}

/// Light and dark as the style sheet writes them, the compact editor's labels.
struct SchemeValues;

impl ChoiceRenderer<bool> for SchemeValues {
    fn value(&self, dark: &bool) -> String {
        SchemeLabels.value(dark)
    }

    fn label(&self, dark: &bool, _cx: &RenderContext<'_>) -> String {
        SchemeLabels.value(dark)
    }
}

/// A text of the editor's, by its key, in the page's language.
struct Message(Cow<'static, str>);

impl<S> Component<S> for Message {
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

    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let text = cx.text(&self.0)?;
        cx.open_tag(markup);
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }
}

/// A property's color picker, an `<input type="color">`, which writes the red, green and blue of the color it picks,
/// keeping its opacity: of the properties that have one ([`Property::has_picker`]).
struct Picker<S> {
    theme: Edited<S>,
    property: Property,
}

impl<S: Send + Sync> Component<S> for Picker<S> {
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

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        input::expect_element(markup, &["input"], "a theme editor's picker")?;
        let name = input::control_name(cx, markup)?;
        let value = match cx.input() {
            Some(input) => input.first().cloned().unwrap_or_default(),
            None => self
                .theme
                .get(state)
                .and_then(|edited| edited.color(self.property))
                .map(Rgba::hex)
                .unwrap_or_default(),
        };
        let label = cx.text_with(
            "antilia-theme-editor-pick",
            &Args::new().with("property", self.property.variable()),
        )?;
        cx.set_attribute("type", "color");
        cx.set_attribute("name", &name);
        cx.set_attribute("value", &value);
        cx.set_attribute("aria-label", &label);
        if !cx.is_enabled() {
            cx.set_flag("disabled");
        }
        if cx.is_invalid() {
            cx.set_attribute("aria-invalid", "true");
        }
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn is_visible(&self, _state: &S) -> bool {
        self.property.has_picker()
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S: Send + Sync> Field<S> for Picker<S> {
    /// Takes `#rrggbb` alone, what an `<input type="color">` sends.
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        let sent = input.first().map_or("", |sent| sent.trim());
        let picked = if sent.len() == 7 && sent.starts_with('#') {
            Rgba::parse(sent).map_err(value_error)
        } else if sent.is_empty() {
            Err(value_error(ValueError::Empty))
        } else {
            Err(value_error(ValueError::NotAColor))
        };
        let result = picked.map(|picked| {
            if let Some(edited) = self.theme.get_mut(state) {
                let alpha = edited.color(self.property).map_or(1000, Rgba::alpha);
                edited.set_color(self.property, picked.with_alpha(alpha));
            }
        });
        Box::pin(ready(result))
    }
}

/// The link to the style sheet of the theme being edited, which the browser swaps when an Ajax answer changes its URL:
/// see [The style sheet](self#the-style-sheet).
struct Sheet<S> {
    theme: Edited<S>,
}

impl<S: Send + Sync> Component<S> for Sheet<S> {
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

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        input::expect_element(markup, &["link"], "a theme editor's style sheet")?;
        let version = self.theme.get(state).map(EditedTheme::version).unwrap_or_default();
        let url = cx.resource_url(&format!("{SHEET_PREFIX}{version}"));
        cx.set_attribute("rel", "stylesheet");
        cx.set_attribute("href", &url);
        if let Some(nonce) = cx.nonce() {
            cx.set_attribute("nonce", nonce);
        }
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    /// The style sheet of the version the URL names, when the state holds it; nothing else.
    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        _params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        let answer = (|| {
            let edited = self
                .theme
                .get(state)
                .ok_or_else(|| Error::new(ErrorKind::NotFound, "no theme being edited"))?;
            let version = edited.version();
            if name.strip_prefix(SHEET_PREFIX) != Some(version.as_str()) {
                return Err(Error::new(ErrorKind::NotFound, "no such version of the theme"));
            }
            let editor = cx.path().parent().unwrap_or_default();
            Ok(
                Answer::bytes("text/css; charset=utf-8", edited.draft_css(&draft_class(&editor)))
                    .etag(version)
                    .cache_control(CACHE_A_YEAR)
                    .header(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
            )
        })();
        Box::pin(ready(answer))
    }
}

/// The contrast warnings: the pairs below what WCAG 2 asks for, or that none is.
struct Warnings<S> {
    theme: Edited<S>,
}

impl<S: Send + Sync> Component<S> for Warnings<S> {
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

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let warnings = self.theme.get(state).map(EditedTheme::contrast).unwrap_or_default();
        let mut texts = Vec::with_capacity(warnings.len());
        for warning in &warnings {
            let args = Args::new()
                .with("foreground", warning.foreground().variable())
                .with("background", warning.background().variable())
                .with("ratio", warning.ratio())
                .with("needed", warning.needed());
            texts.push(cx.text_with("antilia-theme-editor-contrast", &args)?);
        }
        let fine = cx.text("antilia-theme-editor-contrast-fine")?;
        cx.open_tag(markup);
        let out = cx.out();
        if texts.is_empty() {
            out.markup("<p class=\"antilia-theme-editor-contrast-fine\">");
            out.text(&fine);
            out.markup("</p>");
        } else {
            out.markup("<ul class=\"antilia-theme-editor-contrast-low\">");
            for text in &texts {
                out.markup("<li>");
                out.text(text);
                out.markup("</li>");
            }
            out.markup("</ul>");
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }
}

/// The element of the preview, under the theme being edited, with the application's component in it.
struct Sample<S> {
    theme: Edited<S>,
    preview: Option<Arc<dyn Component<S>>>,
}

impl<S: Send + Sync> Component<S> for Sample<S> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let Some(preview) = &self.preview else {
            return Ok(());
        };
        let editor = cx.path().parent().unwrap_or_default();
        let dark = self.theme.get(state).is_some_and(EditedTheme::dark);
        let class = draft_class(&editor);
        let theme = Theme::custom(&class, &class, Shade::of(dark)).unwrap_or_default();
        cx.append_attribute("class", &theme.classes(), " ");
        let look = Look::around(cx);
        for (attribute, mode) in look.modes(Some(&theme)) {
            cx.set_attribute(attribute, mode);
        }
        if let Some(mode) = bootstrap_mode(Some(&theme), Some(&look)) {
            cx.set_attribute(crate::theme::BOOTSTRAP_MODE_ATTRIBUTE, mode);
        }
        preview.render(markup, state, cx)
    }

    fn is_visible(&self, state: &S) -> bool {
        self.preview.as_ref().is_some_and(|preview| preview.is_visible(state))
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.preview.as_ref().is_none_or(|preview| preview.is_enabled(state))
    }

    fn is_required(&self, state: &S) -> bool {
        self.preview.as_ref().is_some_and(|preview| preview.is_required(state))
    }

    fn field_label(&self, state: &S) -> Option<bails::form::MessageText> {
        self.preview.as_ref().and_then(|preview| preview.field_label(state))
    }

    fn form_submitter(&self, event: &str) -> Option<bails::form::FormSubmitter<'_, S>> {
        self.preview.as_ref().and_then(|preview| preview.form_submitter(event))
    }

    fn configure(&self, state: &S, configure: &mut bails::configure::Configure) {
        if let Some(preview) = &self.preview {
            preview.configure(state, configure);
        }
    }

    fn loaders(&self, state: &S, loads: &mut bails::load::Loads<'_>) {
        if let Some(preview) = &self.preview {
            preview.loaders(state, loads);
        }
    }

    fn hears_presence(&self) -> bool {
        self.preview.as_ref().is_some_and(|preview| preview.hears_presence())
    }

    fn row_presence(&self) -> Option<&dyn bails::hooks::RowPresence<S>> {
        self.preview.as_ref()?.row_presence()
    }

    fn is_deaf(&self) -> bool {
        self.preview.as_ref().is_none_or(|preview| preview.is_deaf())
    }

    fn is_loadless(&self) -> bool {
        self.preview.as_ref().is_none_or(|preview| preview.is_loadless())
    }

    fn presence(&self, state: &S, presence: bails::hooks::Presence, cx: &mut bails::hooks::HookContext<'_>) {
        if let Some(preview) = &self.preview {
            preview.presence(state, presence, cx);
        }
    }

    fn rendering(&self, state: &S, stage: bails::hooks::Stage, cx: &mut RenderContext<'_>) {
        if let Some(preview) = &self.preview {
            preview.rendering(state, stage, cx);
        }
    }

    fn placeholder(&self) -> bool {
        self.preview.as_ref().is_some_and(|preview| preview.placeholder())
    }

    fn is_lazy(&self) -> bool {
        self.preview.as_ref().is_some_and(|preview| preview.is_lazy())
    }

    fn carries(&self, handle: bails::Handle) -> bool {
        self.preview.as_ref().is_some_and(|preview| preview.carries(handle))
    }

    fn timers(&self) -> usize {
        self.preview.as_ref().map_or(0, |preview| preview.timers())
    }

    /// Light or dark renders it again.
    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        self.preview.as_ref()?.child(markup, state, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        match &self.preview {
            Some(preview) => preview.for_each_child(markup, state, visit),
            None => Ok(()),
        }
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.preview.as_ref()?.child_ids(markup)
    }

    fn for_each_closed_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        match &self.preview {
            Some(preview) => preview.for_each_closed_child(markup, state, visit),
            None => Ok(()),
        }
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        match &self.preview {
            Some(preview) => preview.on_event(event, state, cx),
            None => Box::pin(ready(Err(Error::new(ErrorKind::NotFound, "no preview")))),
        }
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        if let Some(preview) = &self.preview {
            preview.on_announcement(announcement);
        }
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        match &self.preview {
            Some(preview) => preview.on_resource(name, params, state, cx),
            None => Box::pin(ready(Err(Error::new(ErrorKind::NotFound, "no preview")))),
        }
    }

    fn resource_body(&self, name: &str) -> bails::ResourceBody {
        match &self.preview {
            Some(preview) => preview.resource_body(name),
            None => bails::ResourceBody::whole(),
        }
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        match &self.preview {
            Some(preview) => preview.head(state, head),
            None => Ok(()),
        }
    }

    fn control_id(&self, id: String) -> String {
        match &self.preview {
            Some(preview) => preview.control_id(id),
            None => id,
        }
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        self.preview.as_ref()?.form_part()
    }

    fn feedback_panel(&self) -> Option<&FeedbackPanel> {
        self.preview.as_ref()?.feedback_panel()
    }

    fn type_name(&self) -> &'static str {
        self.preview
            .as_ref()
            .map_or(std::any::type_name::<Self>(), |preview| preview.type_name())
    }

    fn provide(&self, state: &S, given: &mut Given<'_>) {
        if let Some(preview) = &self.preview {
            preview.provide(state, given);
        }
    }
}

/// A file of the export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum File {
    /// The theme's style sheet, `<class>.css`.
    Css,
    /// The Rust that makes the theme, `<class>.rs`.
    Rust,
}

impl File {
    fn text(self, edited: &EditedTheme) -> String {
        match self {
            File::Css => edited.css(),
            File::Rust => edited.rust(),
        }
    }

    fn name(self, edited: &EditedTheme) -> String {
        match self {
            File::Css => format!("{}.css", edited.class()),
            File::Rust => format!("{}.rs", edited.class().replace('-', "_")),
        }
    }

    fn content_type(self) -> &'static str {
        match self {
            File::Css => "text/css; charset=utf-8",
            File::Rust => "text/plain; charset=utf-8",
        }
    }
}

/// A link that downloads a file of the export, a resource of its own: it works without the client too.
struct Download<S> {
    theme: Edited<S>,
    file: File,
}

impl<S: Send + Sync> Component<S> for Download<S> {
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

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        input::expect_element(markup, &["a"], "a theme editor's download")?;
        let name = self
            .theme
            .get(state)
            .map(|edited| self.file.name(edited))
            .unwrap_or_default();
        let url = cx.resource_link_url(FILE_RESOURCE);
        cx.set_attribute("href", &url);
        cx.set_attribute("download", &name);
        cx.render_element(markup, &(), state)
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        _params: &'a Params,
        state: &'a mut S,
        _cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        let answer = if name == FILE_RESOURCE {
            self.theme
                .get(state)
                .map(|edited| {
                    Answer::bytes(self.file.content_type(), self.file.text(edited))
                        .download(&self.file.name(edited))
                        .header(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"))
                })
                .ok_or_else(|| Error::new(ErrorKind::NotFound, "no theme being edited"))
        } else {
            Err(Error::new(ErrorKind::NotFound, format!("no resource `{name}`")))
        };
        Box::pin(ready(answer))
    }
}

#[cfg(test)]
mod tests {
    use bails_test::Probe;

    use super::*;

    /// The page's whole state, the theme being edited.
    struct Whole;

    impl Lens<EditedTheme> for Whole {
        type Target = EditedTheme;

        fn get<'s>(&self, state: &'s EditedTheme) -> Option<&'s EditedTheme> {
            Some(state)
        }

        fn get_mut<'s>(&self, state: &'s mut EditedTheme) -> Option<&'s mut EditedTheme> {
            Some(state)
        }
    }

    #[test]
    fn the_preview_s_element_forwards_every_answer_of_the_preview() {
        for probe in Probe::ALL {
            let sample = Sample {
                theme: Arc::new(Whole),
                preview: Some(Arc::new(probe)),
            };
            probe.assert_forwarded_by(&sample, &EditedTheme::default());
        }
    }

    #[test]
    fn the_editor_of_a_part_is_before_its_last_form() {
        let path = |text: &str| ComponentPath::parse(text).unwrap();
        assert_eq!(
            editor_of(&path("page:editor:form:properties:primary:value")),
            path("page:editor")
        );
        assert_eq!(editor_of(&path("form:editor:form:restart:start")), path("form:editor"));
        assert_eq!(editor_of(&path("editor:form:apply")), path("editor"));
        assert_eq!(editor_of(&path("form:apply")), ComponentPath::root());
    }

    #[test]
    fn each_editor_has_a_draft_class_of_its_own() {
        let path = |text: &str| ComponentPath::parse(text).unwrap();
        let class = draft_class(&path("editor"));
        assert!(class.starts_with(DRAFT_CLASS_PREFIX), "{class}");
        assert_eq!(class.len(), DRAFT_CLASS_PREFIX.len() + 16);
        assert_eq!(class, draft_class(&path("editor")));
        assert_ne!(class, draft_class(&path("other:editor")));
        assert!(Theme::custom(&class, &class, Shade::Light).is_ok());
    }

    #[test]
    fn names_and_classes_are_read_as_custom_themes_take_them() {
        assert_eq!(read_name("teal").unwrap(), "teal");
        assert_eq!(read_class("my-teal").unwrap(), "my-teal");
        let key = |error: ValidationError| error.key().map(str::to_owned);
        assert_eq!(
            key(read_name("").unwrap_err()).as_deref(),
            Some("antilia-theme-editor-empty")
        );
        assert_eq!(
            key(read_class("").unwrap_err()).as_deref(),
            Some("antilia-theme-editor-empty")
        );
        assert_eq!(
            key(read_class(&"a".repeat(MAX_NAME_LEN + 1)).unwrap_err()).as_deref(),
            Some("antilia-theme-editor-too-long")
        );
        assert!(read_class(&"a".repeat(MAX_NAME_LEN)).is_ok());
        assert_eq!(
            key(read_class("antilia-theme-navy").unwrap_err()).as_deref(),
            Some("antilia-theme-editor-taken")
        );
        assert_eq!(
            key(read_class("not a class").unwrap_err()).as_deref(),
            Some("antilia-theme-editor-refused")
        );
        assert_eq!(
            key(value_error(ValueError::NotAColor)).as_deref(),
            Some("antilia-theme-editor-not-a-color")
        );
    }
}
