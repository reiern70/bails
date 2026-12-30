//! Antilia Widgets for Rust: the components of [Advanced Widgets](https://github.com/reiern70/advanced-widgets) on
//! Bails pages (#23, #225). It is a layer on top of Bails, which knows nothing of it.
//!
//! The widgets are plain Bails components (#229): the server renders them, in the markup Advanced Widgets' style
//! sheets draw, and a small module of this crate's own, written in plain TypeScript and served with it, does in the
//! browser what only the browser can, such as a countdown or the focus.
//!
//! # A widget drawn in the browser
//!
//! A [`Widget`] is a kind of component that a script of the application's own draws in the browser: its
//! [name](Widget::NAME), its typed [options](Widget::Options), and the
//! [script](Widget::script) and [style sheets](Widget::styles) that draw it. The server writes the widget's element
//! with three attributes, and the browser side does the rest:
//!
//! - `data-antilia="<name>"` ([`NAME_ATTRIBUTE`]), which tells the browser side which widget to start on the element;
//! - `data-antilia-options="<options>"` ([`OPTIONS_ATTRIBUTE`]), its options as JSON, written by `serde`: data, never
//!   code, so pages keep a strict Content Security Policy;
//! - `data-bails-widget="<version>"` ([`WIDGET_ATTRIBUTE`]), which keeps the client's morphing out of what the widget
//!   draws (#18): an Ajax update leaves the element alone while the version stays the same, and replaces it whole when
//!   it changes. The version is a hash of the widget's name and options, so it changes when they do.
//!
//! The widget's script and style sheets come through the component's head items (#60): the page loads each once,
//! however many widgets ask for it, and an Ajax answer that adds a widget to a page without them brings them.
//!
//! [`WidgetComponent`] is a component whose element a widget draws, with its options read from the page state. A
//! component of its own writes the attributes with [`mark`] before it opens its element, and
//! asks for the assets with [`head`] in its [`Component::head`].
//!
//! The browser side registers the functions an Ajax answer's `append` may name (#10) under `antilia.<widget>.<what>`
//! ([`function_name`]), as `antilia.data-table.reload`; a handler asks for one with [`call`].
//!
//! ```
//! use bails::asset::Asset;
//! use antilia_widgets::{Widget, WidgetComponent};
//! use serde::Serialize;
//!
//! /// A widget that greets in the browser.
//! struct Greeter;
//!
//! #[derive(Serialize)]
//! struct GreeterOptions {
//!     name: String,
//! }
//!
//! static GREETER_JS: Asset = Asset::new("shop/greeter.js", "text/javascript; charset=utf-8", b"");
//!
//! impl Widget for Greeter {
//!     const NAME: &'static str = "greeter";
//!     type Options = GreeterOptions;
//!
//!     fn script() -> &'static Asset {
//!         &GREETER_JS
//!     }
//! }
//!
//! struct Visit {
//!     name: String,
//! }
//!
//! let greeter = WidgetComponent::<Greeter, _>::new(|visit: &Visit| GreeterOptions { name: visit.name.clone() });
//! # let _ = greeter;
//! ```
//!
//! # The widgets
//!
//! - [`table`]: the data table, [`AntiliaTable`](table::AntiliaTable), whose rows come as JSON from a data provider, a
//!   page at a time or as an infinite list, sorted by its headers, with its actions, its selection and its footer
//!   (#62); its columns are written in the page's HTML and checked against the fields of the row when the code is
//!   built ([`fields!`]).
//! - [`Clipboard`]: a button, or any element, that copies a text when it is clicked or double clicked, and shows a
//!   check mark once it did: `Clipboard::copying(|order: &Order| order.number.clone())`; rendered on the server, a
//!   module of this crate's own copying, and hidden in a page without JavaScript (#229).
//! - [`dialog`]: a panel shown over the page, which a handler opens and closes, `people.edit.open(cx, &dialog)`, kept
//!   open in the page state; dialogs stack (#63); rendered on the server, its focus kept in it and given back (#229).
//! - [`notifications`]: messages in a corner of the window: the page's feedback messages, rendered on the server and
//!   shown without JavaScript too, and those a handler sends, `cx.notify(Level::Success, "Saved.")`, to the next page
//!   the browser shows, written there by the server too (#63, #229, #278).
//! - [`upload`]: the upload field, [`UploadField`](upload::UploadField), whose files go in pieces to the application's
//!   tus server and can resume after a break, and whose value is the finished uploads (#66); rendered on the server,
//!   its files sent by a module of this crate's own, and sent whole with the form without JavaScript (#229).
//! - [`tabs`]: the tabs, each a panel of the template, the tab chosen kept in the page state and in its URL, the panels
//!   of lazy tabs rendered when they are first chosen (#65), rendered on the server with a menu of all tabs for more
//!   than fit (#229): `Tabs::new("tab", lens!(Settings => tab))`.
//! - [`menu`]: the menu, [`Menu`], a bar along the top of the page or down its side, its drop-downs and their
//!   submenus, each item a link to a page or an event of the menu, with its icon, shown and enabled by the page state
//!   (#113), rendered on the server (#229): `Menu::new().item(MenuItem::link("home", "/"))`.
//! - [`wizard`]: the wizard, a form whose steps, each a panel of the template, show one at a time: Next checks the
//!   step shown alone, Previous keeps what the user typed without checking it, Finish checks every step and runs its
//!   handler, the step and the input kept in the page state (#65): `Wizard::new(lens!(Signup => wizard))`.
//! - [`crud`]: the CRUD panel, [`Crud`](crud::Crud), the records of one type listed in the data table, searched,
//!   sorted and paged, created and edited in a dialog with the application's own form, and deleted after a question,
//!   each at the version it was read at; Bails' own table shows them without JavaScript (#155).
//! - [`desktop`]: the desktop, [`Desktop`], windows of the template over the page, moved, resized, minimized,
//!   maximized, folded and closed, a taskbar on any side, panes, and windows a launcher opens, their places kept in
//!   the page state (#418): `Desktop::new(lens!(Office => desktop))`.
//! - [`theme_editor`]: the theme editor, [`ThemeEditor`](theme_editor::ThemeEditor), a theme made from a built-in one
//!   by changing its colors, each with a picker and its text read through a strict grammar of colors, its contrast
//!   checked against WCAG, the application's own widgets previewed in it from a style sheet the editor serves, and
//!   its CSS and its Rust to download; rendered on the server, with no script of its own (#231):
//!   `ThemeEditor::new(lens!(Studio => theme))`.
//!
//! The inputs (#64) are form fields, as Bails' own, which convert and check their input and show its errors, and
//! post with or without the client; each is drawn by the server around the form control it writes and the form sends,
//! and driven in the browser by Bails' own module (#229):
//!
//! - [`dropdown`]: [`Dropdown`] and [`MultiDropdown`], a drop-down of one or several choices over a `<select>`, its
//!   choices from the page's state or its data, in groups ([`ChoiceGroups`]), with a filter when they are many;
//!   rendered on the server, its button and its listbox driven by Bails' own module, and a plain `<select>` without
//!   scripts (#229).
//! - [`date_picker`]: [`DatePicker`], a date, or a date and a time, with no time zone, over an `<input type="date">`
//!   or `type="datetime-local"`, the date shown as the page's language writes it and a calendar with its names and the
//!   first day of the week of its region; rendered on the server, its box, its button and its calendar driven by Bails'
//!   own module, and the browser's own `<input>` without scripts (#229).
//! - [`time_field`]: [`TimeField`], a time of day alone over an `<input type="time">`, with the date picker's clock
//!   (#370).
//! - [`zoned_date_picker`]: [`ZonedDatePicker`], a moment picked on the clock of a time zone the application gives,
//!   which shows next to it (#371).
//! - [`autocomplete`]: [`Autocomplete`] and [`MultiAutocomplete`], one or several choices that a [`ChoiceProvider`]
//!   finds on the server as the user types, answered at the component's resource `choices` (#27); rendered on the
//!   server, its chips, its box and its listbox driven by Bails' own module, and a plain `<input>` of keys without
//!   scripts (#229).
//! - [`chips`]: [`Chips`], several values, each a chip, typed in or chosen from a list the server writes into the
//!   page; rendered on the server as an auto-complete of several that searches the list in the browser, and a plain
//!   `<input>` of values apart by commas without scripts (#229).
//! - [`palette`]: [`Palette`], several choices out of many, moved between the list of the available ones and that of
//!   the chosen ones, kept in the order the user gives them if it matters; rendered on the server, its lists, buttons,
//!   filter and drags driven by Bails' own module, and a plain `<select multiple>` without scripts (#403).
//!
//! # The theme
//!
//! The widgets take their colors from the [`Theme`] of the element they are in, or of one above it, as in Advanced
//! Widgets (#223): one of its twelve themes, [`Theme::DEFAULT`] (orange), [`Theme::BLUE`], … [`Theme::DARK`],
//! [`Theme::BOOTSTRAP`] and [`Theme::BOOTSTRAP_DARK`]; [`Theme::BROWSER`], the default, which is light or dark as the
//! browser prefers; or an application's own, [`Theme::custom`]. A page puts its theme's [classes](Theme::classes) on
//! its `<body>`, or any element, and asks for the themes' [style sheets](Theme::styles), which every widget asks for
//! too. The two Bootstrap themes take their colors from Bootstrap's own variables, and set Bootstrap's mode,
//! `data-bs-theme`, on their element: the application brings Bootstrap's style sheet, which this crate does not serve.
//!
//! The element under the theme takes its colors as well, the background around the content and the text, so a page
//! whose `<body>` is under a theme is in its colors all over with no colors of its own, as the examples' pages are:
//!
//! ```html
//! <body class="antilia-theme antilia-theme-browser">
//! ```
//!
//! or, for a theme the page's state keeps, [`ThemeExt::theme`] on the `<body>`'s component, which writes its classes
//! and asks for its style sheets. The page's own style sheet may still give its background and its text other colors:
//! its rules win over the theme's.
//!
//! A page changes its theme by Ajax as it changes any attribute, an answer that updates the element with the theme's
//! classes: the widgets already started go on in the new theme, without starting again (#104), and so do they when
//! the browser comes to prefer dark colors or light ones under [`Theme::BROWSER`]. A [`ThemeChoice`] lets the user
//! choose the theme, as Advanced Widgets' theme choice does.
//!
//! # The look
//!
//! The widgets draw their parts, a button, a primary button, a table's header, with the classes of the [`Look`] of the
//! element they are in, as in Advanced Widgets (#223): [`Look::ANTILIA`], their own, the default; [`Look::BOOTSTRAP`],
//! which adds Bootstrap's classes, `btn btn-primary`; [`Look::DAISYUI`], daisyUI's; an application's own, [`Look::custom`]; or a look made of others, aspect by
//! aspect, `Look::BOOTSTRAP.with(Aspect::Color, Look::ANTILIA)`. [`LookExt::look`] puts a look on an element from the
//! page's state, with its classes and its name in [`LOOK_ATTRIBUTE`](look::LOOK_ATTRIBUTE), where the widgets drawn in
//! the browser read it, and asks for the style sheet that bridges the look's framework to the widgets; `.theme(…)`
//! chains with it, in either order ([`Styled`]). The parts the server writes, the notifications, the CRUD panel's
//! buttons, tables and dialogs, the wizard's buttons, the data table's navigation, take the look their own
//! `look(model)` gives, else the one of the nearest component around them in a look, which gives it to those inside it,
//! else the application's ([`WidgetsExt::default_look`]), else Antilia's, written as before (#301): see [where a
//! widget's look comes from](look#where-a-widgets-look-comes-from). A [`LookChoice`] lets the user choose the look.
//!
//! The application brings the framework's own style sheet, which this crate does not serve, before the others, with
//! [`Styled::brings`]; the examples do with their crate `frameworks`. Each [`Part`] is one of Advanced Widgets'
//! parts, and its classes in each look come from Advanced Widgets' `looks.json`, generated into the crate.
//!
//! # The browser side
//!
//! The browser side is Bails' own: the style sheets, themes and looks in `assets/`, and the modules built from
//! `widgets/src/` into `modules/`, all committed, so building this crate needs no Node. The options each widget writes
//! are the JSON of the fixtures in `tests/fixtures/`, which the test `contract` checks (`widgets/README.md`).
//!
//! # The assets
//!
//! The application serves the scripts and style sheets of this crate's widgets under `/_bails/widgets/`, with a hash
//! of their content in their URLs and a year of caching ([`bails::asset`](mod@bails::asset)), once its builder is told so:
//! `App::builder().widgets()` ([`WidgetsExt`]). A widget of another crate adds its own with
//! [`AppBuilder::assets`].
//!
//! # The texts
//!
//! The widgets' texts, such as a table's «Next page», are Fluent messages (#11) whose keys start with `antilia-` and
//! the widget's name: `antilia-table-next`. This crate has them in English, German, Spanish and French, worded as
//! Advanced Widgets words them, and the application adds those of its languages to its own texts with
//! [`WidgetTextsExt::widget_texts`]. In another language it writes them itself, with the same keys. A page or a panel words one of them its own way in its template's bundle, as it does
//! any text (#11): `orders-antilia-table-next` for the table `orders`. A widget whose browser side shows a text the server
//! words gets it in the page's language from [`Widget::localize`].
//!
//! ```
//! use antilia_widgets::WidgetTextsExt;
//!
//! let texts = bails::Texts::builder()
//!     .add("en", "title = Orders")
//!     .add("es", "title = Pedidos")
//!     .widget_texts(&["en", "es"])
//!     .default_language("en")
//!     .build()
//!     .unwrap();
//! texts.check().unwrap();
//! ```

pub mod crud;
pub mod menu;
pub mod table;
pub mod tabs;
pub mod upload;
pub mod wizard;

/// Reads the table of the files in `assets/`: each its kind, its static and
/// its file. The scripts of the widgets and their style sheets are served with a hash of their content in their URLs;
/// the chunks the scripts share, named with such a hash by esbuild, under their own names, so the scripts that import
/// them find them.
macro_rules! assets {
    ($($kind:ident $name:ident $file:literal;)*) => {
        $(
            #[doc = concat!("`assets/", $file, "`.")]
            pub(crate) static $name: ::bails::asset::Asset = assets!(@$kind $file);
        )*

        /// All of them.
        pub(crate) static ALL: &[&::bails::asset::Asset] = &[$(&$name),*];
    };
    (@script $file:literal) => {
        ::bails::asset::Asset::new(
            concat!("widgets/", $file),
            "text/javascript; charset=utf-8",
            include_bytes!(concat!("../assets/", $file)),
        )
    };
    (@chunk $file:literal) => {
        ::bails::asset::Asset::hashed(
            concat!("widgets/", $file),
            "text/javascript; charset=utf-8",
            include_bytes!(concat!("../assets/", $file)),
        )
    };
    (@style $file:literal) => {
        ::bails::asset::Asset::new(
            concat!("widgets/", $file),
            "text/css; charset=utf-8",
            include_bytes!(concat!("../assets/", $file)),
        )
    };
}

pub mod arranged_columns;
mod assets;
pub mod autocomplete;
pub mod breadcrumb;
mod button;
mod calendar;
pub mod chart;
pub mod chips;
mod clipboard;
pub mod code_editor;
pub mod collapsible;
pub mod date_picker;
pub mod desktop;
pub mod dialog;
mod download_button;
pub mod drag;
pub mod dropdown;
mod editor_sends;
pub mod event_calendar;
mod field;
pub mod floating_panel;
#[cfg(feature = "font-awesome")]
#[rustfmt::skip]
pub mod font_awesome;
mod icon;
pub mod infinite_list;
mod input;
pub mod lazy_panel;
pub mod look;
pub mod markdown_preview;
mod modules;
pub mod notifications;
pub mod page_loading_veil;
pub mod palette;
pub mod popover;
mod progress_bar;
pub mod qr_code;
pub mod question;
pub mod resizable;
pub mod rich_text;
pub mod scrollbar;
mod shared;
pub mod split_panel;
pub mod style;
mod tables;
pub mod theme;
pub mod theme_editor;
pub mod throttle;
pub mod time_field;
pub mod tree;
pub mod tree_grid;
pub mod tree_source;
pub mod zoned_date_picker;

use std::fmt;
use std::marker::PhantomData;
use std::sync::{Arc, LazyLock};

use bails::ajax::WIDGET_ATTRIBUTE;
use bails::asset::Asset;
use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::{
    AppBuilder, Child, Children, Component, Error, ErrorKind, EventContext, Head, Markup, Model, PageContext,
    RenderContext, Result, TextsBuilder, WithChildren,
};
use serde::Serialize;
use sha2::{Digest, Sha256};

pub use arranged_columns::ArrangedColumns;
pub use autocomplete::{
    Autocomplete, AutocompleteAction, AutocompleteOptions, ChoiceItem, ChoiceProvider, FindAutocomplete,
    MultiAutocomplete, NoAction, NoChoose, OnAction, OnChoose, SearchAutocomplete,
};
pub use breadcrumb::{Breadcrumb, Crumb, Separator as BreadcrumbSeparator};
pub use button::{Button, ButtonExt, ButtonOptions, ButtonSize, ButtonVariant, DrawnAsButton};
pub use chart::{Chart, ChartKind, Point};
pub use chips::{Chips, ChipsOptions, NoSuggestions};
pub use clipboard::{Clipboard, ClipboardOptions, CopyOn, copying};
pub use code_editor::{
    CodeEditor, CodeEditorAt, CodeEditorOptions, CodeLanguage, CodeProblem, CodeRange, CodeView, JsonProblem,
};
pub use collapsible::{CollapsibleActions, CollapsiblePanel};
pub use date_picker::{DatePicker, DatePickerOptions};
pub use desktop::{Desktop, DesktopState, DesktopWindow, Panes, TaskbarSide};
pub use dialog::{ConfirmDiscard, Dialog, DialogClose, DialogSize, DialogState};
pub use download_button::DownloadButton;
pub use drag::DragExt;
pub use dropdown::{ChoiceGroups, Dropdown, DropdownOptions, MultiDropdown, NoGroups, TextGroups};
pub use editor_sends::{EditorSends, EditorWait};
pub use event_calendar::{CalendarEvent, CalendarView, EventCalendar, EventCalendarState};
pub use field::{DrawnAsField, FieldExt};
pub use floating_panel::{FloatingPanel, Placement};
pub use icon::Icon;
pub use infinite_list::InfiniteList;
pub use look::{Aspect, Look, LookChoice, Part};
pub use markdown_preview::MarkdownPreview;
pub use menu::{Menu, MenuIcon, MenuItem, StateItem};
pub use notifications::{Kind, Notification, Notifications, NotifyExt, Position};
pub use page_loading_veil::PageLoadingVeil;
pub use palette::{DisabledChoices, NoneDisabled, Palette, PaletteMatch, PaletteMatcher, PaletteOptions};
pub use popover::{Popover, PopoverDesign, PopoverOptions, PopoverPlacement, PopoverState, PopoverVariant};
pub use progress_bar::{ProgressBar, ProgressOptions, progress_styles};
pub use qr_code::{Correction, QrCode};
pub use question::{ConfirmExt, Question};
pub use resizable::{Resizable, ResizableSize, ResizeAxis};
pub use rich_text::{
    HtmlSanitizer, JsonSanitizer, MarkdownPolicy, MarkdownSanitizer, RICH_TEXT_TRUSTED_TYPES, RichTextCleaning,
    RichTextEditor, RichTextEditorAt, RichTextEditorOptions, RichTextFeature, RichTextFormat, RichTextPolicy,
    RichTextState, RichTextTool, RichTextView,
};
pub use scrollbar::{ScrollTo, Scrollbar, ScrollbarAxis, scroll};
pub use split_panel::{SplitOrientation, SplitPane, SplitPanel, SplitPanelAt, SplitSize, SplitState};
pub use style::{LookExt, Styled, ThemeExt, bootstrap_mode};
pub use tabs::Tabs;
pub use theme::{Shade, Theme, ThemeChoice, ThemeError};
pub use throttle::{SlowdownChanged, ThrottleButton, ThrottlePanel, ThrottleState};
pub use time_field::TimeField;
pub use tree::{Tree, TreeState};
pub use tree_grid::{TreeGrid, TreeGridState, TreeIcons, TreeProvider};
pub use tree_source::{LoadedTree, TreeSource};
pub use wizard::Wizard;
pub use zoned_date_picker::{Instant, ZonedDatePicker};

/// The attribute that names the widget the browser side starts on an element: `data-antilia="<name>"`.
pub const NAME_ATTRIBUTE: &str = "data-antilia";

/// The attribute that holds a widget's options as JSON: `data-antilia-options="<options>"`.
pub const OPTIONS_ATTRIBUTE: &str = "data-antilia-options";

/// A kind of component that a script draws in the browser; the [crate] says what the page holds of it.
pub trait Widget: Send + Sync + 'static {
    /// The widget's name, `data-antilia="<name>"`, which the browser side's module of the widget starts: `data-table`.
    /// Lower-case ASCII letters, digits and `-`.
    const NAME: &'static str;

    /// The widget's options, written as JSON into `data-antilia-options`: a `serde` struct, which the browser side
    /// reads as its options.
    type Options: Serialize;

    /// The widget's script: the ES module that starts it on the elements with its name, when the page loads and when
    /// an update adds them, and destroys it when an update takes them out.
    fn script() -> &'static Asset;

    /// The widget's style sheets, in the order the page loads them; none by default.
    fn styles() -> Vec<&'static Asset> {
        Vec::new()
    }

    /// Fills in the options a [`WidgetComponent`] read from the page state what comes from the request instead, such as
    /// a text in the page's language, which `cx` looks up as it does the component's other texts; nothing by default.
    fn localize(options: &mut Self::Options, cx: &RenderContext<'_>) {
        let _ = (options, cx);
    }
}

/// Sets the attributes of a widget `W` with `options` on the next element the component opens
/// ([`RenderContext::open_tag`]): `data-antilia`, `data-antilia-options` and `data-bails-widget`, whose version is a
/// hash of the widget's name and options.
///
/// An error of kind [`Internal`](ErrorKind::Internal) when `serde` cannot write the options as JSON, as a map whose
/// keys are not text, or when the widget's name is malformed.
pub fn mark<W: Widget>(cx: &mut RenderContext<'_>, options: &W::Options) -> Result<()> {
    mark_versioned::<W>(cx, options, "")
}

/// [`mark`], with `version` in the hash the version of `data-bails-widget` is made of: for a widget whose element
/// holds markup the server writes besides its options, such as a table's templates of cells, so the version changes
/// when that markup does.
pub fn mark_versioned<W: Widget>(cx: &mut RenderContext<'_>, options: &W::Options, version: &str) -> Result<()> {
    let valid = !W::NAME.is_empty()
        && W::NAME
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if !valid {
        return Err(Error::new(
            ErrorKind::Internal,
            format!(
                "the name of a widget, `{}`, has other characters than lower-case ASCII letters, digits and `-`",
                W::NAME
            ),
        ));
    }
    let json = serde_json::to_string(options)
        .map_err(|error| Error::internal(format!("cannot write the options of the widget `{}`", W::NAME), error))?;
    cx.set_attribute(NAME_ATTRIBUTE, W::NAME);
    cx.set_attribute(OPTIONS_ATTRIBUTE, &json);
    cx.set_attribute(WIDGET_ATTRIBUTE, &self::version(W::NAME, &json, version));
    Ok(())
}

/// The name the browser side registers the function `what` of widget `W` under with the client
/// (`Bails.register`): `antilia.<widget>.<what>`, as `antilia.data-table.reload`.
pub fn function_name<W: Widget>(what: &str) -> String {
    format!("antilia.{}.{what}", W::NAME)
}

/// Calls the function `what` of widget `W` in the browser with `args`, once the Ajax answer of the event is applied:
/// [`EventContext::call`] with the name [`function_name`] gives. A function about one of the page's widgets takes the
/// `id` of its element first.
pub fn call<W: Widget>(cx: &mut EventContext<'_>, what: &str, args: Vec<serde_json::Value>) {
    cx.call(function_name::<W>(what), args);
}

/// Asks `head` for the script and the style sheets of widget `W` (#60).
pub fn head<W: Widget>(head: &mut Head<'_>) {
    head.script(W::script().url());
    for style in W::styles() {
        head.style(style.url());
    }
}

/// The version of a widget's element: a hash of its name, its options' JSON and what else its component names.
fn version(name: &str, json: &str, extra: &str) -> String {
    let mut hash = Sha256::new();
    for part in [name, json, extra] {
        hash.update(part.as_bytes());
        hash.update([0]);
    }
    hash.finalize()[..4].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A component whose element widget `W` draws in the browser: its element, as the template wrote it, gets the
/// widget's attributes, with its options read from the page state by a [`Model`], and holds the components of its
/// children, as a [`Container`](bails::Container)'s does. It asks for the widget's script and style sheets.
pub struct WidgetComponent<W, M, C = ()> {
    options: M,
    children: C,
    widget: PhantomData<fn() -> W>,
}

impl<W: Widget, M> WidgetComponent<W, M> {
    /// The widget, with the options `options` reads from the page state: a closure `|state: &S| W::Options`, or a
    /// [`Constant`](bails::Constant).
    pub fn new(options: M) -> Self {
        Self {
            options,
            children: (),
            widget: PhantomData,
        }
    }
}

impl<W: Widget, M, C> WidgetComponent<W, M, C> {
    /// The same widget, whose element holds the components of `children`, as the `#[template]` macro writes them.
    pub fn with_children<D>(self, children: D) -> WidgetComponent<W, M, D> {
        WidgetComponent {
            options: self.options,
            children,
            widget: PhantomData,
        }
    }
}

impl<W, M, C> WithChildren for WidgetComponent<W, M, C> {
    type Children = C;
}

impl<S, W, M, C> Component<S> for WidgetComponent<W, M, C>
where
    W: Widget,
    M: Model<S, Value = W::Options>,
    C: Children<S>,
{
    fn deaf() -> bool {
        <C as bails::Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <C as bails::Children<S>>::all_deaf()
    }

    fn loadless() -> bool {
        <C as bails::Children<S>>::all_loadless()
    }

    fn is_loadless(&self) -> bool {
        <C as bails::Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <C as bails::Children<S>>::all_handleless()
    }

    fn is_handleless(&self) -> bool {
        <C as bails::Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let mut options = self.options.get(state);
        W::localize(&mut options, cx);
        mark::<W>(cx, &options)?;
        cx.render_element(markup, &self.children, state)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(markup, &self.children, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.children, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        self::head::<W>(head);
        Ok(())
    }
}

impl<W: Widget, M, C> fmt::Debug for WidgetComponent<W, M, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WidgetComponent")
            .field("widget", &W::NAME)
            .finish_non_exhaustive()
    }
}

/// The assets of this crate's widgets: their scripts, the chunks they share, and their style sheets with the looks';
/// the widgets' own modules, Bails' browser side of the widgets the server renders (#229); and the style sheets of
/// this crate's own, the CRUD panel's (#155) and the theme editor's (#231).
pub fn assets() -> &'static [&'static Asset] {
    static ALL: LazyLock<Vec<&'static Asset>> = LazyLock::new(|| {
        assets::ALL
            .iter()
            .chain(modules::ALL)
            .copied()
            .chain([
                &chart::CHART_CSS,
                &crud::CRUD_CSS,
                &drag::DRAG_CSS,
                &field::FIELD_CSS,
                &floating_panel::FRAME_CSS,
                &lazy_panel::LAZY_PANEL_CSS,
                &event_calendar::EVENT_CALENDAR_CSS,
                &look::BUTTONS_CSS,
                &menu::NO_SCRIPT_CSS,
                &question::QUESTION_CSS,
                &theme_editor::THEME_EDITOR_CSS,
                &throttle::THROTTLE_CSS,
                &time_field::TIME_FIELD_CSS,
                &tree::TREE_OWN_CSS,
                &tree_grid::TREE_GRID_CSS,
                &upload::PICKER_CSS,
            ])
            .chain(font_assets())
            .collect()
    });
    &ALL
}

#[cfg(feature = "font-awesome")]
fn font_assets() -> impl Iterator<Item = &'static Asset> {
    std::iter::once(&font_awesome::STYLE).chain(&font_awesome::FONTS)
}

#[cfg(not(feature = "font-awesome"))]
fn font_assets() -> impl Iterator<Item = &'static Asset> {
    std::iter::empty()
}

/// Adds the assets of this crate's widgets to an application, and its look.
pub trait WidgetsExt {
    /// Serves the scripts and style sheets of this crate's widgets under `/_bails/widgets/`, with a hash of their
    /// content in their URLs and a year of caching.
    fn widgets(self) -> Self;

    /// The look of the widgets' parts the server writes, where neither the widget nor a component around it puts one
    /// (#301): the one `look` gives for the request, read from its page context, such as a look a visitor chose and a
    /// cookie keeps; [`Look::ANTILIA`] without it. See [where a widget's look comes
    /// from](look#where-a-widgets-look-comes-from).
    ///
    /// `look` reads what the request brings, so it gives only a look of a list it knows, as [`Look::all`], and
    /// [`Look::ANTILIA`] for anything else. The widgets the browser draws read their look from the page: the
    /// application writes the same one on its `<html>` ([`LOOK_ATTRIBUTE`](look::LOOK_ATTRIBUTE)).
    ///
    /// ```
    /// use antilia_widgets::{Look, WidgetsExt};
    /// use bails::App;
    ///
    /// let app = App::builder()
    ///     .widgets()
    ///     .default_look(|page| match page.cookie("look") {
    ///         Some("bootstrap") => Look::BOOTSTRAP,
    ///         Some("daisyui") => Look::DAISYUI,
    ///         _ => Look::ANTILIA,
    ///     })
    ///     .build();
    /// # let _ = app;
    /// ```
    fn default_look(self, look: impl Fn(&PageContext<'_>) -> Look + Send + Sync + 'static) -> Self;
}

impl WidgetsExt for AppBuilder {
    fn widgets(self) -> Self {
        self.assets(assets().iter().copied())
    }

    fn default_look(self, look: impl Fn(&PageContext<'_>) -> Look + Send + Sync + 'static) -> Self {
        self.extension(look::ApplicationLook(Arc::new(look)))
    }
}

/// The texts of this crate's widgets, as Fluent sources, by language.
const TEXTS: &[(&str, &str)] = &[
    ("en", include_str!("../texts/en.ftl")),
    ("de", include_str!("../texts/de.ftl")),
    ("es", include_str!("../texts/es.ftl")),
    ("fr", include_str!("../texts/fr.ftl")),
];

/// The languages this crate's widgets have their texts in: `en`, `de`, `es` and `fr`.
pub fn text_languages() -> impl Iterator<Item = &'static str> {
    TEXTS.iter().map(|(language, _)| *language)
}

/// Adds the texts of this crate's widgets to an application's: see [the texts](crate#the-texts).
pub trait WidgetTextsExt {
    /// Adds the texts of this crate's widgets in each of `languages` that they have ([`text_languages`]), as
    /// `["en", "es"]`, to the application's texts in that language. The application writes them itself in its other
    /// languages, which [`Texts::check`](bails::Texts::check) finds lacking.
    fn widget_texts(self, languages: &[&str]) -> Self;
}

impl WidgetTextsExt for TextsBuilder {
    fn widget_texts(mut self, languages: &[&str]) -> Self {
        for (language, ftl) in TEXTS {
            if languages.contains(language) {
                self = self.add(language, *ftl);
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_changes_with_the_name_the_options_and_the_extra() {
        let one = version("clipboard", r#"{"text":"a"}"#, "");

        assert_eq!(one.len(), 8);
        assert!(one.bytes().all(|byte| byte.is_ascii_hexdigit()), "{one}");
        assert_eq!(one, version("clipboard", r#"{"text":"a"}"#, ""));
        assert_ne!(one, version("clipboard", r#"{"text":"b"}"#, ""));
        assert_ne!(one, version("popover", r#"{"text":"a"}"#, ""));
        assert_ne!(one, version("clipboard", r#"{"text":"a"}"#, "cells"));
        assert_ne!(version("ab", "c", ""), version("a", "bc", ""));
    }

    #[test]
    fn a_file_a_style_sheet_names_has_the_hash_of_its_content_in_its_name() {
        for font in &font_awesome::FONTS {
            let hash = bails::ContentHash::of(font.bytes()).to_string();
            assert!(font.url().contains(&hash), "{}: {hash}", font.url());
        }
        for sheet in assets().iter().chain([&&font_awesome::STYLE]) {
            if !sheet.content_type().starts_with("text/css") {
                continue;
            }
            let css = std::str::from_utf8(sheet.bytes()).unwrap();
            assert!(!css.contains("@import"), "{}", sheet.name());
            for named in css.split("url(").skip(1) {
                let named = named.split(')').next().unwrap().trim_matches(['"', '\'']);
                assert!(
                    named.starts_with("data:")
                        || font_awesome::FONTS
                            .iter()
                            .any(|font| font.url().ends_with(&format!("/{named}"))),
                    "{} names {named}",
                    sheet.name()
                );
            }
        }
    }
}
