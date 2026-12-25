//! The tabs (#65, #229): a list of tabs above their panels, or beside them, and the panel of the tab chosen, with a
//! menu of all tabs for more tabs than fit. The server writes them in the markup of Advanced Widgets' tabs, whose style
//! sheets, themes and looks draw them as they are; the module of Advanced Widgets' `@antilia/rendered`,
//! `modules/tabs.js` with Bails' adapter, makes them work in the browser.
//!
//! # Panels
//!
//! The panels are the children of the tabs' element in the template, each a tab, in their order: its `bails:id` is the
//! tab's key, and its element is the panel, which holds the panel's components as any element does. The tabs write
//! their list of tabs before them.
//!
//! ```html
//! <div bails:id="tabs">
//!   <div bails:id="profile"><span bails:id="name">Ana</span></div>
//!   <div bails:id="billing">…</div>
//!   <div bails:id="history">…</div>
//! </div>
//! ```
//!
//! A tab's title is the text of its key (#11), looked up as the tabs' texts are: `profile = Profile` in the
//! application's texts, or `tabs-profile = Profile` in the bundle of the page's template, for these tabs alone. A tab
//! whose component is hidden ([`ComponentExt::visible_when`]) is left out, its
//! tab with its panel.
//!
//! [`ComponentExt::visible_when`]: bails::ComponentExt::visible_when
//!
//! # The tab chosen
//!
//! The tabs keep the key of the tab chosen in the page state, in a `String` they reach through a lens; when it names
//! no tab shown, the first one is chosen. Choosing a tab sends the tabs' event `select`, with the field `tab`, its key,
//! which changes the state and keeps the page: the panels are in the page already, and the browser shows the tab's.
//! So a page loaded again shows the same tab.
//!
//! The tab is in the page's URL too, in the query parameter the tabs are given, `?tab=billing`, once the page puts it
//! into the parameters of its state's URL ([`Page::params`](bails::Page::params)) and reads it in its
//! [`init`](bails::Page::init): a link to that URL, or a bookmark of it, opens the page at the tab. Each tab is a link
//! to the page at it, `<a href="/settings?tab=billing">`, which the browser follows without the JavaScript client; with
//! it, a click chooses the tab in place.
//!
//! ```
//! use bails::{Component, Container, Label, Page, PageContext, Result, lens};
//! use antilia_widgets::Tabs;
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize)]
//! struct Tab {
//!     tab: Option<String>,
//! }
//!
//! #[derive(Serialize, Deserialize)]
//! struct Settings {
//!     tab: String,
//!     name: String,
//! }
//!
//! // <div bails:id="tabs"><div bails:id="profile"><span bails:id="name">Ana</span></div>
//! // <div bails:id="billing"></div></div>
//! # #[bails::template("tests/templates/tabs_doc.html")]
//! # struct SettingsView;
//!
//! struct SettingsPage;
//!
//! impl Page for SettingsPage {
//!     type Params = Tab;
//!     type State = Settings;
//!
//!     async fn init(params: Tab, _cx: &PageContext<'_>) -> Result<Settings> {
//!         Ok(Settings { tab: params.tab.unwrap_or_default(), name: "Ana".into() })
//!     }
//!
//!     fn params(settings: &Settings) -> Option<Tab> {
//!         Some(Tab { tab: Some(settings.tab.clone()) })
//!     }
//!
//!     fn build(_settings: &Settings) -> Box<dyn Component<Settings>> {
//!         Box::new(SettingsView {
//!             tabs: Tabs::new("tab", lens!(Settings => tab)).with_children(settings_view::Tabs {
//!                 profile: Container::new(settings_view::tabs::Profile {
//!                     name: Label::new(|settings: &Settings| settings.name.clone()),
//!                 }),
//!                 billing: Container::empty(),
//!             }),
//!         })
//!     }
//! }
//! ```
//!
//! # Tabs from the state
//!
//! A child of the tabs that is a list, a [`ListView`](bails::ListView) or a [`RepeatingView`](bails::RepeatingView),
//! named by [`Tabs::listed`], is a tab for each of its rows, in their order, in its place: the row's key is the tab's
//! key, and its path `tabs:<key>`, as a child of the tabs'. Its element in the template carries no `id`. A tab's
//! [title](Tabs::title) can come from the state too, as a document's name, or a count: «Alerts (3)».
//!
//! A handler that adds a tab, or changes a title, tells the browser with [`TabsAt`]: [`insert`](TabsAt::insert) puts
//! the tab's panel at its place ([`EventContext::insert`](bails::EventContext::insert)) and writes the list of tabs
//! again, and [`update_list`](TabsAt::update_list) writes the list of tabs alone; the panels the browser has stay as
//! they are, with what the user typed in them.
//!
//! # Lazy tabs
//!
//! A tab is [loaded](Loading) with the page, or by Ajax (#10) when it is chosen: once, and kept, or anew each time it
//! is chosen. [Lazy](Tabs::lazy) tabs are loaded each time, but those [`Tabs::loading`] says otherwise. Until then the
//! panel's element is there, empty, marked `data-load`. When another tab is chosen, the answer of the event `select`
//! renders its panel, and empties the one left if it is loaded each time. The tabs loaded once keep their keys in the
//! state, where [`Tabs::loaded`] points. A form around the tabs gets the fields of the panels the browser has, and
//! the events of their components alone reach the server.
//!
//! # Closing
//!
//! The tabs [`closing`](Tabs::closing) says have a button that closes them by asking the server: the event `closing`,
//! with the fields `tab` and `modified`, whether the browser saw changes in its panel. Its handler decides: it closes
//! the tab, by taking it out of the state, refuses, or asks a question of its own, and closes it later with
//! [`TabsAt::remove`]. A tab the handler closed is taken out of the browser; the tab after it is chosen there if it was
//! the one chosen.
//!
//! The tabs [`closable`](Tabs::closable) says ask by themselves: a tab with changes not saved, or with a
//! [question](Tabs::question), is closed once the user confirms it in a small dialog of the tabs', and any other at
//! once. What they ask is kept in the state, in a [`TabsAsking`]. A tab `closing` says too is left to its handler.
//!
//! ```
//! use antilia_widgets::Tabs;
//! use antilia_widgets::tabs::TabsAsking;
//! use bails::{Text, lens};
//!
//! #[derive(Default)]
//! struct Desk {
//!     chosen: String,
//!     open: Vec<String>,
//!     asking: TabsAsking,
//! }
//!
//! let tabs = Tabs::new("tab", lens!(Desk => chosen))
//!     .closable(|_: &Desk, _| true, lens!(Desk => asking), |desk: &mut Desk, _cx, key| {
//!         desk.open.retain(|open| open != key);
//!     })
//!     .question(|_: &Desk, key| (key == "notes").then(|| Text::new("notes-question")));
//! ```
//!
//! Such a tab has a mark of changes not saved, which the module shows while its panel has them: a field in it the user
//! changed, or an element in it whose `data-modified` says so, as a [`CodeEditor`](crate::CodeEditor) with a text
//! [saved](crate::CodeEditor::saved) does. Its name is the widget text `antilia-tabs-modified`. `data-modified` empty
//! or `true` says there are changes, `false` none, and what an element marked `false` holds does not count but in an
//! element marked `auto` in it. While such a tab has changes, the page asks before it is left (#685).
//!
//! # In the browser
//!
//! Each tab is a link to the page at it, and so is each entry of the menu of all tabs, which the server writes after
//! the tabs, `hidden`. Without JavaScript, the links are followed, and the page loads at the tab. With it, the module
//! `tabs.js`:
//!
//! - shows the panel of a tab clicked at once, and sends the event `select`; a lazy tab's panel is `aria-busy` until
//!   the answer brings it. When the server refuses the tab (a tab it no longer shows, answered 404, or a page whose
//!   state expired, which loads again), the tab shown before is chosen again, its panel shown, and the focus, on the
//!   tab refused, goes back to it. While the select waits behind an event sent before it, whose answer draws the tabs
//!   as the server had them, the tab clicked stays shown (#484);
//! - moves between the tabs with the arrow keys of their orientation, and Home and End, choosing the tab the focus
//!   goes to, as the WAI-ARIA tabs pattern does with automatic activation;
//! - shows the button of the menu of all tabs while the tabs overflow their list, and opens the menu by it, with the
//!   arrow keys, Home and End inside it, Escape and a click outside it closing it; the entry chosen chooses its tab,
//!   which comes into view.
//!
//! It writes no markup of its own: it sets the attributes and classes of the server's elements, and the position of
//! the menu, and runs under the page's Content Security Policy (#183). Tabs that are disabled have no event: their
//! links are followed, as without JavaScript.
//!
//! The button's text, for screen readers and as its title, is the widget text `antilia-tabs-all`
//! ([`WidgetTextsExt`](crate::WidgetTextsExt)); in English when the application has none. A button that closes a
//! tab has the texts `antilia-tabs-close`, its title, and `antilia-tabs-close-tab`, with the tab's `$tab`.
//!
//! # Updates
//!
//! The tabs are updated as any component: an update of the tabs, or of a component around them, writes them as the
//! state says, the tab chosen with them. A handler that changes what a panel shows adds the components inside it,
//! `cx.add(&paid)`, or the panel, `cx.add(&billing)`, which are updated as anywhere else. The list
//! of tabs, with the menu of all tabs, is the tabs' child `-list`, which [`TabsAt::update_list`] updates.
//!
//! # Looks
//!
//! The tabs and their menu take the classes of their look, [their own](Tabs::look), else [the one around
//! them](crate::Look::around): Bootstrap's `nav nav-tabs`, daisyUI's `tabs tabs-lift` on the list of tabs drawn as
//! tabs (#301), `nav-item` and `tab` on each tab. The button that opens the menu keeps Antilia's, as Advanced
//! Widgets' does.

use std::borrow::Cow;
use std::future::ready;
use std::sync::Arc;

use bails::ajax::{AjaxAttributes, EVENT_ATTRIBUTE_PREFIX, WIDGET_ATTRIBUTE};
use bails::components::LabelValue;
use bails::form::FormPart;
use bails::handle::Address;
use bails::html::HtmlWriter;
use bails::markup::{Element, ElementKind};
use bails::{
    Announcement, Answer, Args, BoxFuture, Child, Children, Component, ComponentPath, Constant, Error, ErrorKind,
    Event, EventContext, Given, Head, Lens, Markup, Model, Named, Params, RenderContext, ResourceContext, Result,
    WithChildren,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::assets;
use crate::dialog::{self, ConfirmDiscard, DialogState};
use crate::icon::Icon;
use crate::look::{Look, Part, WidgetLook};
use crate::modules;
use crate::shared::{Shared, child_id, visible, warn_unknown};

/// The tabs' event that chooses a tab, with the fields [`TAB_FIELD`] and [`FROM_FIELD`].
pub const SELECT_EVENT: &str = "select";

/// The tabs' event that tells the server the browser closed a tab, with the field [`TAB_FIELD`].
pub const CLOSE_EVENT: &str = "close";

/// The event of the list of tabs that runs an action of a tab, whose button the client names.
pub const ACTION_EVENT: &str = "action";

/// The tabs' event that asks the server to close a tab, with the fields [`TAB_FIELD`] and [`MODIFIED_FIELD`].
pub const CLOSING_EVENT: &str = "closing";

/// The field of the [`SELECT_EVENT`] and the [`CLOSING_EVENT`] that holds the key of the tab.
pub const TAB_FIELD: &str = "tab";

/// The field of the [`SELECT_EVENT`] that holds the key of the tab the browser showed before, whose panel lazy tabs
/// empty when the state names no tab shown, as before the first choice of a page whose state names none.
pub const FROM_FIELD: &str = "from";

/// The field of the [`CLOSING_EVENT`] that says whether the browser saw changes in the tab's panel: `true` or `false`.
pub const MODIFIED_FIELD: &str = "modified";

/// The text of the button that opens the menu of all tabs.
const ALL_TABS_TEXT: &str = "antilia-tabs-all";

/// The title of a button that closes a tab, and its label, with the tab's title as `$tab`.
const CLOSE_TEXT: &str = "antilia-tabs-close";
const CLOSE_TAB_TEXT: &str = "antilia-tabs-close-tab";

/// The name of the mark of a tab whose panel has changes not saved.
const MODIFIED_TEXT: &str = "antilia-tabs-modified";

/// The title and the message of the dialog that asks before a tab with changes closes, with the tab's title as `$tab`.
const ASK_TITLE_TEXT: &str = "antilia-tabs-close-modified-title";
const ASK_TEXT: &str = "antilia-tabs-close-modified";

/// The buttons of that dialog: the one closing a tab with changes, and the one keeping it.
const DISCARD_TEXT: &str = "antilia-tabs-discard";
const KEEP_TEXT: &str = "antilia-tabs-keep";

/// The attribute of the tabs' element, which the module starts.
const HOST: &str = "data-antilia-tabs";

/// The attribute of a tab the server closes, whose button sends the [`CLOSING_EVENT`].
const CLOSE_ON_REQUEST: &str = "data-close-on-request";

/// The attribute of a tab whose changes not saved the state tells.
const MODIFIED_ATTRIBUTE: &str = "data-modified";

/// The attribute of the menu of all tabs, whose value is the classes its current entry has in the tabs' look, which
/// the module moves to the entry of the tab chosen.
const CURRENT_CLASSES: &str = "data-current-classes";

/// The class of the menu of all tabs, and of its button, which no look changes.
const OVERFLOW: &str = "antilia-tabs-overflow";
const OVERFLOW_BUTTON: &str = "antilia-tabs-overflow-button";

/// The class of the mark of changes not saved of an entry of the menu of all tabs.
const OVERFLOW_MARK: &str = "antilia-tabs-overflow-mark";

/// The buttons of the tabs' actions, whose clicks the list of tabs takes.
const ACTION_BUTTONS: &str = ".antilia-tab-actions > button[id]";

/// The child of the tabs that is their list of tabs, with the menu of all tabs: no template id begins with `-`.
const LIST: &str = "-list";

/// The child of the tabs that asks before a tab closes.
const CONFIRM: &str = "-confirm";

/// What names the element of the tabs' panels, `<tabs' path>:-panels`, into which an inserted tab's panel goes.
const PANELS: &str = "-panels";

/// The element of the list of tabs.
static LIST_MARKUP: Markup = Markup::new(
    "",
    Element::new("div", &[], ElementKind::Normal),
    &[],
    "the list of tabs of antilia-widgets' tabs",
);

/// The element of the dialog that asks before a tab closes.
static CONFIRM_MARKUP: Markup = Markup::new(
    "",
    Element::new("div", &[], ElementKind::Normal),
    &[],
    "the confirm of antilia-widgets' tabs",
);

/// The chevron of the button that opens the menu of all tabs, as Advanced Widgets draws it.
const CHEVRON: &str = "<svg viewBox=\"0 0 24 24\" width=\"14\" height=\"14\" aria-hidden=\"true\" focusable=\"false\">\
    <path d=\"M6 9l6 6 6-6\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2.5\" stroke-linecap=\"round\" \
    stroke-linejoin=\"round\"></path></svg>";

/// The cross of the button that closes a tab, as Advanced Widgets draws it.
const CROSS: &str = "<svg viewBox=\"0 0 24 24\" width=\"12\" height=\"12\" aria-hidden=\"true\" focusable=\"false\">\
    <path d=\"M6 6l12 12 M18 6L6 18\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2.5\" \
    stroke-linecap=\"round\"></path></svg>";

/// The title of a tab, from the state, by its key.
type Title<S> = Box<dyn Fn(&S, &str) -> Option<String> + Send + Sync>;

/// The tabs of Advanced Widgets: see the [module](self).
pub struct Tabs<S, C = ()> {
    param: Cow<'static, str>,
    chosen: Box<dyn Lens<S, Target = String>>,
    loading: Loading,
    each: Vec<(Cow<'static, str>, Loading)>,
    loaded: Option<Box<dyn Lens<S, Target = Vec<String>>>>,
    listed: Vec<&'static str>,
    title: Option<Title<S>>,
    closer: Option<Closer<S>>,
    asker: Option<Asker<S>>,
    question: Option<Box<QuestionOf<S>>>,
    at_once: Option<AtOnce<S>>,
    on_select: Option<Box<OnTab<S>>>,
    icon: Option<Box<IconOf<S>>>,
    modified: Option<Box<ModifiedOf<S>>>,
    actions: Vec<Action<S>>,
    label: Option<Cow<'static, str>>,
    orientation: Orientation,
    design: Design,
    look: WidgetLook<S>,
    children: C,
}

/// The tabs the server closes, and its handlers.
struct Closer<S> {
    closable: Box<TabTest<S>>,
    closing: Box<OnClosing<S>>,
}

/// The tabs that ask by themselves before they close: see [`Tabs::closable`].
struct Asker<S> {
    closable: Box<TabTest<S>>,
    asking: Box<dyn Lens<S, Target = TabsAsking>>,
    close: Box<OnTab<S>>,
    confirm: Box<dyn Fn(AskTexts) -> Box<dyn Component<S>> + Send + Sync>,
}

/// The texts of the dialog that asks before a tab closes.
#[derive(Default)]
struct AskTexts {
    title: String,
    message: String,
    keep: String,
    close: String,
}

/// What the page state keeps of the question [`Tabs::closable`] asks before a tab closes: the tab, while it is asked.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabsAsking {
    dialog: DialogState,
    tab: String,
    modified: bool,
}

impl TabsAsking {
    /// The key of the tab asked about, while the dialog is open.
    pub fn tab(&self) -> Option<&str> {
        self.dialog.is_open().then_some(self.tab.as_str())
    }
}

/// The dialog of a [`TabsAsking`].
#[derive(Clone, Copy)]
struct AskingDialog;

impl Lens<TabsAsking> for AskingDialog {
    type Target = DialogState;

    fn get<'s>(&self, asking: &'s TabsAsking) -> Option<&'s DialogState> {
        Some(&asking.dialog)
    }

    fn get_mut<'s>(&self, asking: &'s mut TabsAsking) -> Option<&'s mut DialogState> {
        Some(&mut asking.dialog)
    }
}

/// The tabs the browser closes at once while they have no changes, and the handler of the event `close`.
struct AtOnce<S> {
    at_once: Box<TabTest<S>>,
    closed: Box<OnTab<S>>,
}

/// An action of the tabs: see [`Tabs::action`].
struct Action<S> {
    key: Cow<'static, str>,
    icon: Icon,
    offered: Box<TabTest<S>>,
    run: Box<OnTab<S>>,
}

type IconOf<S> = dyn Fn(&S, &str) -> Option<Icon> + Send + Sync;

type ModifiedOf<S> = dyn Fn(&S, &str) -> Option<bool> + Send + Sync;

/// A question, written in the page's language as it is rendered.
type Question = Box<dyn FnOnce(&RenderContext<'_>) -> Result<String>>;

type QuestionOf<S> = dyn Fn(&S, &str) -> Option<Question> + Send + Sync;

type TabTest<S> = dyn Fn(&S, &str) -> bool + Send + Sync;

type OnClosing<S> = dyn Fn(&mut S, &mut EventContext<'_>, Closing<'_>) + Send + Sync;

type OnTab<S> = dyn Fn(&mut S, &mut EventContext<'_>, &str) + Send + Sync;

impl<S> Tabs<S> {
    /// Tabs that keep the key of the tab chosen where `chosen` points in the page state, and in the query parameter
    /// `param` of the page's URL, as `tab` in `?tab=billing`; along the top of their panels, each panel rendered.
    pub fn new(param: impl Into<Cow<'static, str>>, chosen: impl Lens<S, Target = String> + 'static) -> Self {
        Self {
            param: param.into(),
            chosen: Box::new(chosen),
            loading: Loading::WithPage,
            each: Vec::new(),
            loaded: None,
            listed: Vec::new(),
            title: None,
            closer: None,
            asker: None,
            question: None,
            at_once: None,
            on_select: None,
            icon: None,
            modified: None,
            actions: Vec::new(),
            label: None,
            orientation: Orientation::Horizontal,
            design: Design::Tabs,
            look: WidgetLook::default(),
            children: (),
        }
    }
}

impl<S, C> Tabs<S, C> {
    /// The same tabs, whose panels are the components of `children`, as the `#[template]` macro writes them.
    pub fn with_children<D>(self, children: D) -> Tabs<S, D> {
        Tabs {
            param: self.param,
            chosen: self.chosen,
            loading: self.loading,
            each: self.each,
            loaded: self.loaded,
            listed: self.listed,
            title: self.title,
            closer: self.closer,
            asker: self.asker,
            question: self.question,
            at_once: self.at_once,
            on_select: self.on_select,
            icon: self.icon,
            modified: self.modified,
            actions: self.actions,
            label: self.label,
            orientation: self.orientation,
            design: self.design,
            look: self.look,
            children,
        }
    }

    /// The same tabs, which render the panel of the tab chosen alone, and the others' by Ajax each time they are
    /// chosen, but those [`loading`](Self::loading) says otherwise: see [lazy tabs](self#lazy-tabs).
    pub fn lazy(mut self) -> Self {
        self.loading = Loading::EachTime;
        self
    }

    /// The same tabs, whose tab `key` is loaded as `loading` says. A key none of the tabs has is logged as a
    /// warning, unless some come from a [list](Self::listed) (#1707).
    pub fn loading(mut self, key: impl Into<Cow<'static, str>>, loading: Loading) -> Self {
        let key = key.into();
        self.each.retain(|(each, _)| *each != key);
        self.each.push((key, loading));
        self
    }

    /// The same tabs, which keep the keys of the tabs [loaded once](Loading::Once) where `loaded` points.
    pub fn loaded(mut self, loaded: impl Lens<S, Target = Vec<String>> + 'static) -> Self {
        self.loaded = Some(Box::new(loaded));
        self
    }

    /// The same tabs, whose child `id`, a list, is a tab for each of its rows: see [tabs from the
    /// state](self#tabs-from-the-state).
    pub fn listed(mut self, id: &'static str) -> Self {
        if !self.listed.contains(&id) {
            self.listed.push(id);
        }
        self
    }

    /// The same tabs, whose tab's title is what `title` gives for its key, else the text of its key.
    pub fn title(mut self, title: impl Fn(&S, &str) -> Option<String> + Send + Sync + 'static) -> Self {
        self.title = Some(Box::new(title));
        self
    }

    /// The same tabs, whose tabs `closable` says have a button that asks the server to close them, which `closing`
    /// hears: see [closing](self#closing).
    pub fn closing(
        mut self,
        closable: impl Fn(&S, &str) -> bool + Send + Sync + 'static,
        closing: impl Fn(&mut S, &mut EventContext<'_>, Closing<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.closer = Some(Closer {
            closable: Box::new(closable),
            closing: Box::new(closing),
        });
        self
    }

    /// The same tabs, whose tabs `closable` says have a button that closes them, asking the user first over changes not
    /// saved, or with the tab's [question](Self::question); `close` takes the tab out of the state. What is asked is
    /// kept where `asking` points: see [closing](self#closing).
    pub fn closable<L>(
        mut self,
        closable: impl Fn(&S, &str) -> bool + Send + Sync + 'static,
        asking: L,
        close: impl Fn(&mut S, &mut EventContext<'_>, &str) + Send + Sync + 'static,
    ) -> Self
    where
        S: Send + Sync + 'static,
        L: Lens<S, Target = TabsAsking> + 'static,
    {
        let asking = Shared(Arc::new(asking));
        let dialog = asking.clone();
        self.asker = Some(Asker {
            closable: Box::new(closable),
            asking: Box::new(asking),
            close: Box::new(close),
            confirm: Box::new(move |texts| {
                Box::new(
                    ConfirmDiscard::new(dialog.clone().then(AskingDialog))
                        .title(Constant(texts.title))
                        .message(Constant(texts.message))
                        .buttons(texts.keep, texts.close),
                )
            }),
        });
        self
    }

    /// The same tabs, whose [closable](Self::closable) tab asks the question `question` gives for its key before it
    /// closes, with changes or without; `None` asks over changes alone.
    pub fn question<V>(mut self, question: impl Fn(&S, &str) -> Option<V> + Send + Sync + 'static) -> Self
    where
        V: LabelValue + 'static,
    {
        self.question = Some(Box::new(move |state, key| {
            question(state, key).map(|value| -> Question { Box::new(move |cx| value.into_label(cx)) })
        }));
        self
    }

    /// The same tabs, whose tabs [`closing`](Self::closing) or [`closable`](Self::closable) closes and `at_once` says the browser closes at once
    /// while their panel has no changes, then tells the server with the event `close`, which `closed` hears with the
    /// tab's key to take it out of the state; with changes they ask the server, as the others.
    pub fn closed(
        mut self,
        at_once: impl Fn(&S, &str) -> bool + Send + Sync + 'static,
        closed: impl Fn(&mut S, &mut EventContext<'_>, &str) + Send + Sync + 'static,
    ) -> Self {
        self.at_once = Some(AtOnce {
            at_once: Box::new(at_once),
            closed: Box::new(closed),
        });
        self
    }

    /// The same tabs, whose tab has the icon `icon` gives for its key before its title, in its list and its menu.
    pub fn icon(mut self, icon: impl Fn(&S, &str) -> Option<Icon> + Send + Sync + 'static) -> Self {
        self.icon = Some(Box::new(icon));
        self
    }

    /// The same tabs, whose tab is marked as having changes not saved when `modified` gives `Some(true)` for its key,
    /// and not when `Some(false)`, whatever the browser sees in its panel; `None` leaves it to the browser.
    pub fn modified(mut self, modified: impl Fn(&S, &str) -> Option<bool> + Send + Sync + 'static) -> Self {
        self.modified = Some(Box::new(modified));
        self
    }

    /// The same tabs, whose tabs `offered` says have a button drawn by `icon` after their title, named by the text
    /// `key` with the tab's title as `$tab`, whose click `run` hears with the tab's key; it needs the client.
    pub fn action(
        mut self,
        key: impl Into<Cow<'static, str>>,
        icon: Icon,
        offered: impl Fn(&S, &str) -> bool + Send + Sync + 'static,
        run: impl Fn(&mut S, &mut EventContext<'_>, &str) + Send + Sync + 'static,
    ) -> Self {
        let key = key.into();
        self.actions.retain(|action| action.key != key);
        self.actions.push(Action {
            key,
            icon,
            offered: Box::new(offered),
            run: Box::new(run),
        });
        self
    }

    /// The same tabs, whose `on_select` runs in the answer of the event `select` once the state has another tab chosen,
    /// with its key; a link followed without the client loads the page at the tab instead, rendered from its state.
    pub fn on_select(
        mut self,
        on_select: impl Fn(&mut S, &mut EventContext<'_>, &str) + Send + Sync + 'static,
    ) -> Self {
        self.on_select = Some(Box::new(on_select));
        self
    }

    /// The same tabs, whose list of tabs is labelled by their text `key` for assistive technologies.
    pub fn label(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.label = Some(key.into());
        self
    }

    /// The same tabs, laid out as `orientation` says.
    pub fn orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// The same tabs, drawn in `design`.
    pub fn design(mut self, design: Design) -> Self {
        self.design = design;
        self
    }

    /// The same tabs, whose parts take the classes of the look `look` gives from the page's state, which the widgets
    /// in their panels take too. They take [the look around them](Look::around) without it (#301): a
    /// [`Styled`](crate::Styled) component's, else the application's
    /// ([`WidgetsExt::default_look`](crate::WidgetsExt::default_look)), else Antilia's.
    pub fn look(mut self, look: impl Model<S, Value = Look> + 'static) -> Self {
        self.look = WidgetLook::of(look);
        self
    }
}

impl<S, C> WithChildren for Tabs<S, C> {
    type Children = C;
}

/// When a tab's panel is rendered: see [lazy tabs](self#lazy-tabs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Loading {
    /// With the page.
    #[default]
    WithPage,
    /// When it is first chosen, by Ajax, and kept: the tabs need [`Tabs::loaded`].
    Once,
    /// Each time it is chosen, by Ajax, and emptied when another is.
    EachTime,
}

/// A tab the user asks the server to close, as the handler of [`Tabs::closing`] hears it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Closing<'a> {
    /// The tab's key.
    pub tab: &'a str,
    /// Whether the browser saw changes in the tab's panel that are not saved.
    pub modified: bool,
}

/// Tabs, which a handler tells the browser about when it adds, closes or renames them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabsAt {
    tabs: Address,
}

impl TabsAt {
    /// The tabs `tabs` names, by their path, `cases:documents`, or their [`Handle`](bails::Handle) (#1524). Their
    /// element and panels carry no `id` of the template's.
    pub fn new(tabs: impl Named) -> Self {
        Self { tabs: tabs.address() }
    }

    /// Tells the browser of the new tab `key`, before the tab `before`, or after the others: its panel goes there,
    /// and the list of tabs is written again. The panels the browser has stay as they are.
    pub fn insert(&self, cx: &mut EventContext<'_>, key: &str, before: Option<&str>) {
        if let Err(error) = child_id(key).and_then(|()| before.map_or(Ok(()), child_id)) {
            return cx.fail(error);
        }
        cx.insert_named_inside(self.tabs.clone(), key, Some(PANELS), before);
        self.update_list(cx);
    }

    /// Tells the browser that tab `key` is gone: its panel and its tab are taken out.
    pub fn remove(&self, cx: &mut EventContext<'_>, key: &str) {
        if let Err(error) = child_id(key) {
            return cx.fail(error);
        }
        cx.remove_named_inside(self.tabs.clone(), key);
        self.update_list(cx);
    }

    /// Writes the list of tabs again, with the menu of all tabs, as the state says: their titles, the tab chosen.
    pub fn update_list(&self, cx: &mut EventContext<'_>) {
        cx.add_named_inside(self.tabs.clone(), LIST);
    }
}

/// Where the tabs are, by their panels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    /// Along the top.
    #[default]
    Horizontal,
    /// Down the left side.
    Vertical,
}

/// How the tabs are drawn, as Advanced Widgets' designs: the first six for tabs along the top, the last three for tabs
/// down the side, all in both orientations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Design {
    /// Tabs joined to the panel.
    #[default]
    Tabs,
    /// Rounded pills, the chosen one filled.
    Pills,
    /// Plain titles, the chosen one underlined.
    Underline,
    /// A segmented control, the chosen segment raised.
    Segmented,
    /// Folder tabs overlapping each other.
    Folder,
    /// Cards lifted from the page.
    Lifted,
    /// The side bar of an application, with an accent on the chosen entry.
    Sidebar,
    /// Numbered steps joined by a line.
    Steps,
    /// Cards with an arrow pointing at the panel.
    Cards,
}

impl Orientation {
    fn name(self) -> &'static str {
        match self {
            Orientation::Horizontal => "horizontal",
            Orientation::Vertical => "vertical",
        }
    }

    /// The part of the tabs' element in this orientation.
    fn part(self) -> Part {
        match self {
            Orientation::Horizontal => Part::TABS_HORIZONTAL,
            Orientation::Vertical => Part::TABS_VERTICAL,
        }
    }

    /// The part of the menu of all tabs in this orientation.
    fn menu_part(self) -> Part {
        match self {
            Orientation::Horizontal => Part::MENU_HORIZONTAL,
            Orientation::Vertical => Part::MENU_VERTICAL,
        }
    }
}

impl Design {
    /// The part of the tabs' element in this design.
    fn part(self) -> Part {
        match self {
            Design::Tabs => Part::TABS_TABS,
            Design::Pills => Part::TABS_PILLS,
            Design::Underline => Part::TABS_UNDERLINE,
            Design::Segmented => Part::TABS_SEGMENTED,
            Design::Folder => Part::TABS_FOLDER,
            Design::Lifted => Part::TABS_LIFTED,
            Design::Sidebar => Part::TABS_SIDEBAR,
            Design::Steps => Part::TABS_STEPS,
            Design::Cards => Part::TABS_CARDS,
        }
    }

    /// The part of the list of tabs in this design, for the designs whose list a look draws.
    fn list_part(self) -> Option<Part> {
        match self {
            Design::Tabs => Some(Part::TABS_LIST_TABS),
            Design::Pills => Some(Part::TABS_LIST_PILLS),
            Design::Underline => Some(Part::TABS_LIST_UNDERLINE),
            _ => None,
        }
    }
}

/// A tab the tabs show: its key, and its panel's component and markup.
struct Tab<'a, S> {
    key: String,
    panel: Child<'a, S>,
}

impl<S, C: Children<S>> Tabs<S, C> {
    /// The tabs shown, in the order of the markup, each list's rows in its place: as configured when the tabs' path `at`
    /// is known, else as the children answer, which the framework configures before it reaches them.
    fn shown<'a>(&'a self, at: Option<&ComponentPath>, markup: &'a Markup, state: &S) -> Vec<Tab<'a, S>> {
        let mut shown = Vec::new();
        for child in markup.children() {
            let Some(component) = self.children.get(child.id()) else {
                continue;
            };
            if !visible(component, at, child.id(), state) {
                continue;
            }
            if !self.listed.contains(&child.id()) {
                shown.push(Tab {
                    key: child.id().to_owned(),
                    panel: Child::borrowed(component, child),
                });
                continue;
            }
            let mut keys = Vec::new();
            // A list is walked for its rows' keys alone.
            let _ = component.for_each_child(child, state, &mut |key, _| {
                keys.push(key.to_owned());
                Ok(())
            });
            for key in keys {
                if let Some(row) = component
                    .child(child, state, &key)
                    .filter(|row| visible(row.component(), at, &key, state))
                {
                    shown.push(Tab { key, panel: row });
                }
            }
        }
        shown
    }

    /// The key of the tab chosen among `shown`: the state's, or else the first one's.
    fn chosen<'t>(&self, shown: &'t [Tab<'_, S>], state: &S) -> Option<&'t str> {
        let kept = self.chosen.get(state);
        shown
            .iter()
            .find(|tab| kept.is_some_and(|kept| *kept == tab.key))
            .or_else(|| shown.first())
            .map(|tab| tab.key.as_str())
    }

    /// How tab `key` is loaded.
    fn loading_of(&self, key: &str) -> Loading {
        self.each
            .iter()
            .find(|(each, _)| each == key)
            .map_or(self.loading, |(_, loading)| *loading)
    }

    /// Whether the panel of tab `key` is rendered while another tab is chosen.
    fn kept(&self, key: &str, state: &S) -> bool {
        match self.loading_of(key) {
            Loading::WithPage => true,
            Loading::Once => self
                .loaded
                .as_ref()
                .and_then(|loaded| loaded.get(state))
                .is_some_and(|loaded| loaded.iter().any(|each| each == key)),
            Loading::EachTime => false,
        }
    }

    /// The panel of `tab`, as the tabs render it.
    fn panel_of<'a>(&'a self, tab: Tab<'a, S>, tabs: &'a Markup, chosen: Option<&str>, state: &S) -> Child<'a, S> {
        let selected = chosen == Some(tab.key.as_str());
        let rendered = selected || self.kept(&tab.key, state);
        let markup = tab.panel.markup();
        let panel = Panel {
            inner: tab.panel,
            key: tab.key,
            tabs,
            selected,
            rendered,
        };
        Child::owned(Box::new(panel), markup)
    }

    /// The title of tab `key`: the one [`title`](Self::title) gives, else the text of its key.
    fn title_of(&self, state: &S, cx: &RenderContext<'_>, key: &str) -> Result<String> {
        match self.title.as_ref().and_then(|title| title(state, key)) {
            Some(title) => Ok(title),
            None => cx.text(key),
        }
    }

    /// Fails for tabs `shown` the tabs cannot render: two of one key, a key of the tabs' own, a list's element with an
    /// `id` its rows would share, or a tab loaded once without a place for the keys of those loaded.
    fn check(&self, markup: &Markup, shown: &[Tab<'_, S>]) -> Result<()> {
        let fail = |problem: String| {
            Err(Error::new(
                ErrorKind::Internal,
                format!("{problem}, at {}", markup.location()),
            ))
        };
        for (at, tab) in shown.iter().enumerate() {
            if tab.key.starts_with('-') {
                return fail(format!(
                    "the tabs keep the keys that begin with `-`, as `{}`, for their own",
                    tab.key
                ));
            }
            if shown[..at].iter().any(|each| each.key == tab.key) {
                return fail(format!("the tabs have two tabs `{}`", tab.key));
            }
            if self.loading_of(&tab.key) == Loading::Once && self.loaded.is_none() {
                return fail(format!(
                    "the tab `{}` is loaded once, but the tabs keep no keys of the tabs loaded: give them `loaded`",
                    tab.key
                ));
            }
        }
        for list in &self.listed {
            if markup
                .find(list)
                .and_then(Markup::element)
                .is_some_and(|element| element.attribute("id").is_some())
            {
                return fail(format!(
                    "the element of the tabs' list `{list}` has an `id`, which its rows would share"
                ));
            }
        }
        Ok(())
    }

    /// Warns of each call that names a tab or a list `markup` has not. A key may be that of a list's row, which comes and
    /// goes, so tabs with a list are not asked about theirs.
    fn warn_of_unknown_tabs(&self, markup: &Markup) {
        for list in self.listed.iter().filter(|list| markup.find(list).is_none()) {
            warn_unknown(markup.location(), "listed", list, "the tabs have no such child");
        }
        if self.listed.is_empty() {
            for (key, _) in self.each.iter().filter(|(key, _)| markup.find(key).is_none()) {
                warn_unknown(markup.location(), "loading", key, "the tabs have no such tab");
            }
        }
    }

    /// The handler of the event `closing` of tab `key`, which the server decides about.
    fn closer_of(&self, key: &str, state: &S) -> Option<&Closer<S>> {
        self.closer.as_ref().filter(|closer| (closer.closable)(state, key))
    }

    /// What asks before tab `key` closes, unless the server decides about it.
    fn asker_of(&self, key: &str, state: &S) -> Option<&Asker<S>> {
        self.asker
            .as_ref()
            .filter(|asker| self.closer_of(key, state).is_none() && (asker.closable)(state, key))
    }

    /// Whether tab `key` has a button that closes it.
    fn is_closable(&self, key: &str, state: &S) -> bool {
        self.closer_of(key, state).is_some() || self.asker_of(key, state).is_some()
    }

    /// Whether some tab may have a button that closes it.
    fn closes(&self) -> bool {
        self.closer.is_some() || self.asker.is_some()
    }

    /// The question tab `key` asks before it closes, changes or not.
    fn question_of(&self, key: &str, state: &S) -> Option<Question> {
        self.question.as_ref().and_then(|question| question(state, key))
    }

    /// Whether the browser closes tab `key` at once while it has no changes.
    fn closes_at_once(&self, key: &str, state: &S) -> bool {
        (self.closer_of(key, state).is_some()
            || self.asker_of(key, state).is_some() && self.question_of(key, state).is_none())
            && self
                .at_once
                .as_ref()
                .is_some_and(|at_once| (at_once.at_once)(state, key))
    }

    /// Whether the tabs show tab `key`: a child they have and is visible, or a visible row of a visible list.
    fn shows(&self, at: &ComponentPath, key: &str, state: &S) -> bool {
        let at = Some(at);
        let listed = |id: &str| self.listed.contains(&id);
        if !listed(key)
            && self
                .children
                .get(key)
                .is_some_and(|component| visible(component, at, key, state))
        {
            return true;
        }
        self.listed.iter().any(|id| {
            self.children.get(id).is_some_and(|list| {
                visible(list, at, id, state)
                    && list
                        .child(Markup::empty(), state, key)
                        .is_some_and(|row| visible(row.component(), at, key, state))
            })
        })
    }
}

impl<S, C: Children<S>> Component<S> for Tabs<S, C> {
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
        if !markup.has_body() || cx.markup_id(markup).is_none() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "Tabs need an element of their own with a body, at {}",
                    markup.location()
                ),
            ));
        }
        let look = self.look.get(state, cx);
        self.look.mark(state, cx);
        let shown = self.shown(Some(cx.path()), markup, state);
        self.check(markup, &shown)?;
        self.warn_of_unknown_tabs(markup);
        let chosen = self.chosen(&shown, state).map(str::to_owned);

        cx.append_attribute(
            "class",
            &look.classes(&[Part::TABS, self.orientation.part(), self.design.part()]),
            " ",
        );
        cx.set_flag(HOST);
        if cx.is_enabled() {
            let url = cx.event_url(SELECT_EVENT);
            cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{SELECT_EVENT}"), &url);
            if self.closes() {
                let url = cx.event_url(CLOSING_EVENT);
                cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{CLOSING_EVENT}"), &url);
                if self.at_once.is_some() {
                    let url = cx.event_url(CLOSE_EVENT);
                    cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{CLOSE_EVENT}"), &url);
                }
            }
        }
        cx.open_tag(markup);
        cx.render_child(LIST, &List { tabs: self, markup }, markup, state)?;
        let panels = cx
            .path()
            .child(PANELS)
            .map_err(|error| Error::new(ErrorKind::Internal, error.to_string()))?
            .markup_id();
        cx.out().markup("<div");
        cx.out().attribute("class", &look.classes(&[Part::TABS_PANELS]));
        cx.out().attribute("id", &panels);
        cx.out().markup(">");
        for tab in shown {
            let key = tab.key.clone();
            let at = tab.panel.markup();
            let panel = self.panel_of(tab, markup, chosen.as_deref(), state);
            cx.render_child(&key, panel.component(), at, state)?;
        }
        cx.out().markup("</div>");
        if let Some(asker) = &self.asker {
            let confirm = Confirm { tabs: self, asker };
            cx.render_child(CONFIRM, &confirm, markup, state)?;
        }
        cx.close_tag(markup);
        Ok(())
    }

    /// The ids of its tabs and panels are made of its own (#140).
    fn has_markup_id(&self) -> bool {
        true
    }

    /// Its list of tabs, `-list`, the dialog it asks in, `-confirm`, or the panel of a tab it shows.
    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        if id == LIST {
            return Some(Child::owned(Box::new(List { tabs: self, markup }), markup));
        }
        if id == CONFIRM {
            return self.asker.as_ref().map(|asker| {
                let confirm = Confirm { tabs: self, asker };
                Child::owned(Box::new(confirm), markup)
            });
        }
        let at = bails::configure::path_of(markup);
        let shown = self.shown(at.as_ref(), markup, state);
        let chosen = self.chosen(&shown, state).map(str::to_owned);
        shown
            .into_iter()
            .find(|tab| tab.key == id)
            .map(|tab| self.panel_of(tab, markup, chosen.as_deref(), state))
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let at = bails::configure::path_of(markup);
        let shown = self.shown(at.as_ref(), markup, state);
        let chosen = self.chosen(&shown, state).map(str::to_owned);
        for tab in shown {
            let key = tab.key.clone();
            visit(&key, self.panel_of(tab, markup, chosen.as_deref(), state))?;
        }
        Ok(())
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let result = match event.name() {
            SELECT_EVENT => self.select(event, state, cx),
            CLOSING_EVENT if self.closes() => self.close(event, state, cx),
            CLOSE_EVENT if self.closes() && self.at_once.is_some() => self.close_at_once(event, state, cx),
            name => Err(Error::new(
                ErrorKind::NotFound,
                format!("the tabs take no `{name}` events"),
            )),
        };
        Box::pin(ready(result))
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.look.head(state, head);
        head.script(modules::TABS_JS.url());
        for style in [&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::TABS_CSS] {
            head.style(style.url());
        }
        if let Some(asker) = &self.asker {
            (asker.confirm)(AskTexts::default()).head(state, head)?;
        }
        Ok(())
    }

    /// Gives the widgets in their panels their own look, if they have one (#301).
    fn provide(&self, state: &S, given: &mut Given<'_>) {
        self.look.provide(state, given);
    }
}

/// The list of tabs, with the menu of all tabs at its end: the tabs' child `-list`, rendered into the tabs' markup,
/// whose texts are theirs.
struct List<'a, S, C> {
    tabs: &'a Tabs<S, C>,
    /// The tabs' markup.
    markup: &'a Markup,
}

impl<S, C: Children<S>> Component<S> for List<'_, S, C> {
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

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let result = match event.name() {
            ACTION_EVENT if !self.tabs.actions.is_empty() => self.tabs.act(self.markup, state, cx),
            name => Err(Error::new(
                ErrorKind::NotFound,
                format!("the list of tabs takes no `{name}` events"),
            )),
        };
        Box::pin(ready(result))
    }

    fn render(&self, _markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let tabs = self.tabs;
        let path = cx.path().parent().unwrap_or_else(ComponentPath::root);
        let id = tabs_id(self.markup, &path);
        let look = tabs.look.get(state, cx);
        let shown = tabs.shown(Some(&path), self.markup, state);
        let chosen = tabs.chosen(&shown, state);
        let mut written = Vec::with_capacity(shown.len());
        for tab in &shown {
            let title = tabs.title_of(state, cx, &tab.key)?;
            let close = if tabs.is_closable(&tab.key, state) {
                Some(cx.text_with(CLOSE_TAB_TEXT, &Args::new().with("tab", title.clone()))?)
            } else {
                None
            };
            let mut actions = Vec::new();
            for action in tabs.actions.iter().filter(|action| (action.offered)(state, &tab.key)) {
                let label = cx.text_with(&action.key, &Args::new().with("tab", title.clone()))?;
                let id = action_id(&cx.path().markup_id(), &tab.key, &action.key);
                actions.push((id, label, action.icon));
            }
            let modified = tabs.modified.as_ref().and_then(|modified| modified(state, &tab.key));
            written.push(Written {
                key: &tab.key,
                href: cx.page_url_with(&tabs.param, &tab.key),
                panel: panel_id(tab.panel.markup(), &path, &tab.key)?,
                selected: chosen == Some(tab.key.as_str()),
                at_once: close.is_some() && tabs.closes_at_once(&tab.key, state),
                mark: close.is_some() || modified.is_some(),
                icon: tabs.icon.as_ref().and_then(|icon| icon(state, &tab.key)),
                title,
                close,
                modified,
                actions,
            });
        }
        let all = cx.text(ALL_TABS_TEXT)?;
        let close = if written.iter().any(|tab| tab.close.is_some()) {
            cx.text(CLOSE_TEXT)?
        } else {
            String::new()
        };
        let modified = if written.iter().any(|tab| tab.mark) {
            cx.text(MODIFIED_TEXT)?
        } else {
            String::new()
        };
        let list = Tabbed {
            id: &id,
            list: &cx.path().markup_id(),
            look: &look,
            orientation: tabs.orientation,
            tabs: &written,
            all: &all,
            close: &close,
            modified: &modified,
        };
        let mut parts = vec![Part::TABS_LIST];
        parts.extend(tabs.design.list_part());
        cx.append_attribute("class", &look.classes(&parts), " ");
        if !tabs.actions.is_empty() && cx.is_enabled() {
            let url = cx.event_url(ACTION_EVENT);
            cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}click"), &url);
            cx.set_ajax_attributes("click", AjaxAttributes::new().child_selector(ACTION_BUTTONS));
        }
        cx.set_attribute("role", "tablist");
        cx.set_attribute("aria-orientation", tabs.orientation.name());
        if let Some(key) = &tabs.label {
            let label = cx.text(key)?;
            cx.set_attribute("aria-label", &label);
        }
        cx.open_tag(&LIST_MARKUP);
        list.write(cx.out());
        cx.close_tag(&LIST_MARKUP);
        Ok(())
    }

    /// The tabs' updates find it by its own (#140).
    fn has_markup_id(&self) -> bool {
        true
    }
}

/// A tab as the list of tabs writes it.
struct Written<'a> {
    key: &'a str,
    title: String,
    /// The link to the page at the tab.
    href: String,
    /// The `id` of its panel.
    panel: String,
    selected: bool,
    /// The label of its button that closes it, for a tab the server closes.
    close: Option<String>,
    /// Whether the browser closes it at once while it has no changes.
    at_once: bool,
    /// Whether it has the mark of changes not saved.
    mark: bool,
    /// Whether it has changes not saved, as the state says.
    modified: Option<bool>,
    icon: Option<Icon>,
    /// The `id`, the label and the icon of each of its actions' buttons.
    actions: Vec<(String, String, Icon)>,
}

/// The tabs and the menu of all tabs of the list of tabs.
struct Tabbed<'a> {
    /// The `id` of the tabs' element.
    id: &'a str,
    /// The `id` of the list of tabs, of which each tab's is made.
    list: &'a str,
    look: &'a Look,
    orientation: Orientation,
    tabs: &'a [Written<'a>],
    /// The text of the button that opens the menu.
    all: &'a str,
    /// The title of the buttons that close a tab.
    close: &'a str,
    /// The name of the mark of a tab whose panel has changes not saved.
    modified: &'a str,
}

impl Tabbed<'_> {
    /// Writes the tabs in the markup Advanced Widgets' style sheets draw, each with an `id` by which an update finds
    /// it, then the menu of all tabs.
    fn write(&self, out: &mut HtmlWriter) {
        for tab in self.tabs {
            out.markup("<div");
            if tab.modified == Some(true) {
                out.attribute("class", &self.look.classes(&[Part::TAB, Part::TAB_MODIFIED]));
            } else {
                out.attribute("class", &self.look.classes(&[Part::TAB]));
            }
            out.attribute("id", &format!("{}.{}", self.list, tab.key));
            out.markup(" role=\"presentation\"");
            out.attribute("data-tab", tab.key);
            if let Some(modified) = tab.modified {
                out.attribute(MODIFIED_ATTRIBUTE, if modified { "true" } else { "false" });
            }
            if tab.selected {
                out.markup(" data-selected");
            }
            if tab.close.is_some() && !tab.at_once {
                out.markup(" ");
                out.markup(CLOSE_ON_REQUEST);
            }
            out.markup("><a");
            out.attribute("class", &self.look.classes(&[Part::TAB_BUTTON]));
            out.markup(" role=\"tab\"");
            out.attribute("id", &button_id(self.id, tab.key));
            out.attribute("href", &tab.href);
            out.attribute("aria-selected", if tab.selected { "true" } else { "false" });
            out.attribute("aria-controls", &tab.panel);
            // The link of another tab keeps its place in the order of Tab until the module takes it out (#1116).
            if tab.selected {
                out.markup(" tabindex=\"0\"");
            }
            out.markup(">");
            if let Some(icon) = &tab.icon {
                out.markup("<span");
                out.attribute("class", &self.look.classes(&[Part::TAB_ICON]));
                out.markup(">");
                icon.write(out);
                out.markup("</span>");
            }
            out.markup("<span");
            out.attribute("class", &self.look.classes(&[Part::TAB_TITLE]));
            out.markup(">");
            out.text(&tab.title);
            out.markup("</span>");
            if tab.mark {
                self.write_mark(out, &self.look.classes(&[Part::TAB_MARK]), tab.modified == Some(true));
            }
            out.markup("</a>");
            if !tab.actions.is_empty() {
                out.markup("<span");
                out.attribute("class", &self.look.classes(&[Part::TAB_ACTIONS]));
                out.markup(">");
                for (id, label, icon) in &tab.actions {
                    out.markup("<button type=\"button\"");
                    out.attribute("id", id);
                    out.attribute("title", label);
                    out.attribute("aria-label", label);
                    out.attribute("tabindex", if tab.selected { "0" } else { "-1" });
                    out.markup(">");
                    icon.write(out);
                    out.markup("</button>");
                }
                out.markup("</span>");
            }
            if let Some(label) = &tab.close {
                out.markup("<button type=\"button\"");
                out.attribute("class", &self.look.classes(&[Part::TAB_CLOSE]));
                out.attribute("title", self.close);
                out.attribute("aria-label", label);
                out.attribute("tabindex", if tab.selected { "0" } else { "-1" });
                out.markup(">");
                out.markup(CROSS);
                out.markup("</button>");
            }
            out.markup("</div>");
        }
        let mut entries = HtmlWriter::new();
        self.write_menu(&mut entries);
        let mut hash = Sha256::new();
        hash.update(entries.as_str().as_bytes());
        let version: String = hash.finalize()[..4].iter().map(|byte| format!("{byte:02x}")).collect();
        self.write_menu_around(out, &version);
    }

    /// Writes the menu of all tabs, hidden until the module shows it, as a widget whose `version` is made of its
    /// markup: an update leaves it as the module set it while it stays the same.
    fn write_menu_around(&self, out: &mut HtmlWriter, version: &str) {
        let menu = format!("{}-all", self.id);
        out.markup("<div");
        out.attribute(
            "class",
            &format!(
                "{OVERFLOW} {}",
                self.look
                    .classes(&[Part::MENU, self.orientation.menu_part(), Part::MENU_BAR])
            ),
        );
        out.attribute("id", &menu);
        out.attribute(CURRENT_CLASSES, &self.look.classes(&[Part::MENU_CURRENT]));
        out.attribute(WIDGET_ATTRIBUTE, version);
        out.markup(" hidden>");
        self.write_menu(out);
        out.markup("</div>");
    }

    /// Writes the inside of the menu of all tabs: a menu bar of one button, whose menu has an entry for each tab, a
    /// link to the page at it as the tab's own.
    fn write_menu(&self, out: &mut HtmlWriter) {
        let antilia = Look::ANTILIA;
        let menu = format!("{}-all", self.id);
        let button = format!("{menu}-button");
        let entries = format!("{menu}-menu");
        let current = self.look.classes(&[Part::MENU_CURRENT]);
        out.markup("<ul");
        out.attribute("class", &self.look.classes(&[Part::MENU_LIST, Part::MENU_LIST_BAR]));
        out.markup(" role=\"menubar\"");
        out.attribute("aria-orientation", self.orientation.name());
        out.markup("><li");
        out.attribute("class", &antilia.classes(&[Part::MENU_ITEM]));
        out.markup(" role=\"none\"><button type=\"button\"");
        out.attribute(
            "class",
            &format!(
                "{} {OVERFLOW_BUTTON} {}",
                antilia.classes(&[Part::MENU_LINK]),
                self.look.classes(&[Part::MENU_CURRENT_PARENT])
            ),
        );
        out.attribute("title", self.all);
        out.attribute("aria-label", self.all);
        out.markup(" role=\"menuitem\" tabindex=\"0\"");
        out.attribute("id", &button);
        out.markup(" aria-haspopup=\"menu\"");
        out.attribute("aria-controls", &entries);
        out.markup(" aria-expanded=\"false\">");
        out.markup(CHEVRON);
        out.markup("</button><ul");
        out.attribute("class", &self.look.classes(&[Part::MENU_SUBMENU]));
        out.attribute("id", &entries);
        out.markup(" role=\"menu\"");
        out.attribute("aria-labelledby", &button);
        out.markup(" hidden>");
        for tab in self.tabs {
            out.markup("<li");
            out.attribute("class", &self.look.classes(&[Part::MENU_SUBMENU_ITEM]));
            out.markup(" role=\"none\"><a");
            let link = self.look.classes(&[Part::MENU_SUBMENU_LINK]);
            if tab.selected {
                out.attribute("class", &format!("{link} {current}"));
            } else {
                out.attribute("class", &link);
            }
            out.attribute("href", &tab.href);
            out.attribute("data-tab", tab.key);
            if tab.selected {
                out.markup(" aria-current=\"true\"");
            }
            out.markup(" role=\"menuitem\" tabindex=\"-1\">");
            if let Some(icon) = &tab.icon {
                out.markup("<span");
                out.attribute("class", &self.look.classes(&[Part::MENU_ICON]));
                out.markup(">");
                icon.write(out);
                out.markup("</span>");
            }
            out.markup("<span");
            out.attribute("class", &self.look.classes(&[Part::MENU_LABEL]));
            out.markup(">");
            out.text(&tab.title);
            out.markup("</span>");
            if tab.mark {
                self.write_mark(out, OVERFLOW_MARK, tab.modified == Some(true));
            }
            out.markup("</a></li>");
        }
        out.markup("</ul></li></ul>");
    }

    /// Writes the mark of changes not saved of a tab, hidden until the module sees changes in its panel, unless the
    /// state says it has them.
    fn write_mark(&self, out: &mut HtmlWriter, class: &str, shown: bool) {
        out.markup("<span");
        out.attribute("class", class);
        out.markup(" role=\"img\"");
        out.attribute("title", self.modified);
        out.attribute("aria-label", self.modified);
        out.markup(if shown { "></span>" } else { " hidden></span>" });
    }
}

impl<S, C: Children<S>> Tabs<S, C> {
    /// Handles the event `select`: see the [module](self).
    fn select(&self, event: &Event, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        cx.keep_page();
        let fields = event.form();
        let key = fields
            .get(TAB_FIELD)
            .ok_or_else(|| Error::new(ErrorKind::BadRequest, "the tabs' event names no tab"))?;
        let at = cx.path().clone();
        if !self.shows(&at, key, state) {
            return Err(Error::new(ErrorKind::NotFound, format!("the tabs show no tab `{key}`")));
        }
        // The tab shown before: the state's, or else the one the browser says, which the first render chose.
        let before = self
            .chosen
            .get(state)
            .map(String::as_str)
            .filter(|kept| self.shows(&at, kept, state))
            .or_else(|| fields.get(FROM_FIELD).filter(|from| self.shows(&at, from, state)))
            .map(str::to_owned);
        let chosen = self
            .chosen
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the lens of the tab chosen points at nothing"))?;
        key.clone_into(chosen);
        if before.as_deref() == Some(key) {
            return Ok(());
        }
        if !self.kept(key, state) {
            if self.loading_of(key) == Loading::Once
                && let Some(loaded) = self.loaded.as_ref().and_then(|loaded| loaded.get_mut(state))
            {
                loaded.push(key.to_owned());
            }
            cx.add_child(key);
        }
        if let Some(before) = before
            && self.loading_of(&before) == Loading::EachTime
        {
            cx.add_child(before);
        }
        if let Some(on_select) = &self.on_select {
            on_select(state, cx, key);
        }
        Ok(())
    }

    /// Handles the event `close` of a tab the browser closed at once: see [`Tabs::closed`].
    fn close_at_once(&self, event: &Event, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let Some(at_once) = &self.at_once else {
            return Err(Error::new(ErrorKind::NotFound, "the tabs close no tabs at once"));
        };
        cx.keep_page();
        let key = event
            .form()
            .get(TAB_FIELD)
            .ok_or_else(|| Error::new(ErrorKind::BadRequest, "the tabs' event names no tab"))?
            .to_owned();
        let at = cx.path().clone();
        if !self.shows(&at, &key, state) || !self.closes_at_once(&key, state) {
            return Err(Error::new(
                ErrorKind::NotFound,
                format!("the tabs close no tab `{key}` at once"),
            ));
        }
        (at_once.closed)(state, cx, &key);
        bails::configure::forget();
        if self.shows(&at, &key, state) {
            TabsAt::new(&at).update_list(cx);
        } else {
            TabsAt::new(&at).remove(cx, &key);
        }
        Ok(())
    }

    /// Handles the event `action` of the list of tabs: see [`Tabs::action`].
    fn act(&self, markup: &Markup, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        cx.keep_page();
        let list = cx.path().markup_id();
        let list = list.as_str();
        let child = cx
            .child()
            .ok_or_else(|| Error::new(ErrorKind::BadRequest, "the tabs' action names no button"))?
            .to_owned();
        let at = cx.path().parent().unwrap_or_else(ComponentPath::root);
        let found = self.shown(Some(&at), markup, state).into_iter().find_map(|tab| {
            self.actions
                .iter()
                .position(|action| action_id(list, &tab.key, &action.key) == child && (action.offered)(state, &tab.key))
                .map(|at| (tab.key, at))
        });
        let Some((key, at)) = found else {
            return Err(Error::new(
                ErrorKind::NotFound,
                format!("the tabs have no action `{child}`"),
            ));
        };
        (self.actions[at].run)(state, cx, &key);
        Ok(())
    }

    /// Handles the event `closing`: see [closing](self#closing).
    fn close(&self, event: &Event, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        cx.keep_page();
        let fields = event.form();
        let key = fields
            .get(TAB_FIELD)
            .ok_or_else(|| Error::new(ErrorKind::BadRequest, "the tabs' event names no tab"))?
            .to_owned();
        let at = cx.path().clone();
        if !self.shows(&at, &key, state) || !self.is_closable(&key, state) {
            return Err(Error::new(
                ErrorKind::NotFound,
                format!("the tabs close no tab `{key}`"),
            ));
        }
        let modified = fields.get(MODIFIED_FIELD) == Some("true");
        if let Some(asker) = self.asker_of(&key, state) {
            return self.ask(asker, key, modified, state, cx);
        }
        if let Some(closer) = &self.closer {
            (closer.closing)(state, cx, Closing { tab: &key, modified });
        }
        bails::configure::forget();
        if !self.shows(&at, &key, state) {
            TabsAt::new(&at).remove(cx, &key);
        }
        Ok(())
    }
}

impl<S, C: Children<S>> Tabs<S, C> {
    /// Asks before tab `key` closes, over changes the state or else the browser (`modified`) says it has, or with its
    /// question; closes it when there is nothing to ask.
    fn ask(
        &self,
        asker: &Asker<S>,
        key: String,
        modified: bool,
        state: &mut S,
        cx: &mut EventContext<'_>,
    ) -> Result<()> {
        let at = cx.path().clone();
        let modified = self
            .modified
            .as_ref()
            .and_then(|said| said(state, &key))
            .unwrap_or(modified);
        if !modified && self.question_of(&key, state).is_none() {
            self.close_now(asker, &at, &key, state, cx);
            return Ok(());
        }
        let asking = asker
            .asking
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the lens of what the tabs ask points at nothing"))?;
        asking.tab = key;
        asking.modified = modified;
        asking
            .dialog
            .open(cx, format!("{at}{}{CONFIRM}", ComponentPath::SEPARATOR));
        Ok(())
    }

    /// Closes tab `key` of the tabs at `at` in the state, and in the browser once the state no longer shows it.
    fn close_now(&self, asker: &Asker<S>, at: &ComponentPath, key: &str, state: &mut S, cx: &mut EventContext<'_>) {
        (asker.close)(state, cx, key);
        bails::configure::forget();
        if !self.shows(at, key, state) {
            TabsAt::new(at).remove(cx, key);
        }
    }
}

/// The dialog that asks before a tab closes: the tabs' child `-confirm`, rendered into the tabs' markup, whose texts
/// are theirs.
struct Confirm<'a, S, C> {
    tabs: &'a Tabs<S, C>,
    asker: &'a Asker<S>,
}

impl<S, C: Children<S>> Confirm<'_, S, C> {
    /// The texts of the dialog that asks about the tab of `asking`.
    fn texts(&self, asking: &TabsAsking, state: &S, cx: &RenderContext<'_>) -> Result<AskTexts> {
        let title = self.tabs.title_of(state, cx, &asking.tab)?;
        let tab = Args::new().with("tab", title);
        let question = self.tabs.question_of(&asking.tab, state);
        Ok(AskTexts {
            title: cx.text_with(ASK_TITLE_TEXT, &tab)?,
            keep: cx.text(KEEP_TEXT)?,
            close: cx.text(if asking.modified { DISCARD_TEXT } else { CLOSE_TEXT })?,
            message: match question {
                Some(question) => question(cx)?,
                None => cx.text_with(ASK_TEXT, &tab)?,
            },
        })
    }

    /// Closes the dialog, then the tab it asked about when the user chose so and the tabs still close it.
    fn answer(&self, close: bool, state: &mut S, cx: &mut EventContext<'_>) {
        cx.keep_page();
        let path = cx.path().to_string();
        let at = cx.path().parent().unwrap_or_else(ComponentPath::root);
        let Some(asking) = self
            .asker
            .asking
            .get_mut(state)
            .filter(|asking| asking.dialog.is_open())
        else {
            return;
        };
        asking.dialog.close(cx, path);
        let key = std::mem::take(&mut asking.tab);
        if close && self.tabs.shows(&at, &key, state) && self.tabs.asker_of(&key, state).is_some() {
            self.tabs.close_now(self.asker, &at, &key, state, cx);
        }
    }
}

impl<S, C: Children<S>> Component<S> for Confirm<'_, S, C> {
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

    fn render(&self, _markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let at = cx.path().parent().unwrap_or_else(ComponentPath::root);
        let asking = self.asker.asking.get(state).filter(|asking| asking.dialog.is_open());
        let texts = match asking {
            // A tab gone meanwhile has no title to ask with.
            Some(asking) if !self.tabs.shows(&at, &asking.tab, state) => {
                cx.open_tag(&CONFIRM_MARKUP);
                cx.close_tag(&CONFIRM_MARKUP);
                return Ok(());
            }
            Some(asking) => {
                let look = self.tabs.look.get(state, cx);
                cx.append_attribute("class", &look.classes(&[Part::TABS_CONFIRM]), " ");
                self.texts(asking, state, cx)?
            }
            None => AskTexts::default(),
        };
        (self.asker.confirm)(texts).render(&CONFIRM_MARKUP, state, cx)
    }

    /// Opening and closing it renders it again (#140).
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
            dialog::CLOSE_EVENT => {
                self.answer(false, state, cx);
                Ok(())
            }
            dialog::DISCARD_EVENT => {
                self.answer(true, state, cx);
                Ok(())
            }
            name => Err(Error::new(
                ErrorKind::NotFound,
                format!("the confirm of the tabs takes no `{name}` events"),
            )),
        };
        Box::pin(ready(result))
    }

    fn provide(&self, state: &S, given: &mut Given<'_>) {
        (self.asker.confirm)(AskTexts::default()).provide(state, given);
    }
}

/// A tab's panel: its component, whose element gets the panel's attributes, rendered unless it is a lazy tab not
/// chosen, which renders its element alone.
struct Panel<'a, S> {
    inner: Child<'a, S>,
    key: String,
    /// The tabs' markup, for their `id`.
    tabs: &'a Markup,
    selected: bool,
    rendered: bool,
}

impl<S> Component<S> for Panel<'_, S> {
    fn is_deaf(&self) -> bool {
        self.inner.component().is_deaf()
    }

    fn is_loadless(&self) -> bool {
        self.inner.component().is_loadless()
    }

    fn is_handleless(&self) -> bool {
        self.inner.component().is_handleless()
    }

    fn carries(&self, handle: bails::Handle) -> bool {
        self.inner.component().carries(handle)
    }

    fn timers(&self) -> usize {
        self.inner.component().timers()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let tabs = cx.path().parent().unwrap_or_else(ComponentPath::root);
        let button = button_id(&tabs_id(self.tabs, &tabs), &self.key);
        let classes = Look::around(cx).classes(&[Part::TABS_PANEL]);
        cx.append_attribute("class", &classes, " ");
        cx.set_attribute("data-tab", &self.key);
        cx.set_attribute("role", "tabpanel");
        cx.set_attribute("aria-labelledby", &button);
        if !self.selected {
            cx.set_flag("hidden");
        }
        if self.rendered {
            return self.inner.component().render(markup, state, cx);
        }
        cx.set_flag("data-load");
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn is_visible(&self, state: &S) -> bool {
        self.inner.component().is_visible(state)
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.inner.component().is_enabled(state)
    }

    fn is_required(&self, state: &S) -> bool {
        self.inner.component().is_required(state)
    }

    fn field_label(&self, state: &S) -> Option<bails::form::MessageText> {
        self.inner.component().field_label(state)
    }

    fn form_submitter(&self, event: &str) -> Option<bails::form::FormSubmitter<'_, S>> {
        self.inner.component().form_submitter(event)
    }

    fn loaders(&self, state: &S, loads: &mut bails::load::Loads<'_>) {
        self.inner.component().loaders(state, loads);
    }

    fn configure(&self, state: &S, configure: &mut bails::configure::Configure) {
        self.inner.component().configure(state, configure);
    }

    fn hears_presence(&self) -> bool {
        self.inner.component().hears_presence()
    }

    fn row_presence(&self) -> Option<&dyn bails::hooks::RowPresence<S>> {
        self.inner.component().row_presence()
    }

    fn presence(&self, state: &S, presence: bails::hooks::Presence, cx: &mut bails::hooks::HookContext<'_>) {
        self.inner.component().presence(state, presence, cx);
    }

    fn rendering(&self, state: &S, stage: bails::hooks::Stage, cx: &mut bails::RenderContext<'_>) {
        self.inner.component().rendering(state, stage, cx);
    }

    fn placeholder(&self) -> bool {
        self.inner.component().placeholder()
    }

    fn is_lazy(&self) -> bool {
        self.inner.component().is_lazy()
    }

    fn control_id(&self, id: String) -> String {
        if self.rendered {
            self.inner.component().control_id(id)
        } else {
            id
        }
    }

    /// Its tab's `aria-controls` points at it, and it loads by Ajax when its tab is first chosen (#140).
    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        if self.rendered {
            self.inner.component().child(markup, state, id)
        } else {
            None
        }
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        if self.rendered {
            self.inner.component().for_each_child(markup, state, visit)
        } else {
            Ok(())
        }
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.inner.component().child_ids(markup)
    }

    fn for_each_closed_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        if self.rendered {
            self.inner.component().for_each_closed_child(markup, state, visit)
        } else {
            self.inner.component().for_each_child(markup, state, visit)?;
            self.inner.component().for_each_closed_child(markup, state, visit)
        }
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        if self.rendered {
            self.inner.component().on_event(event, state, cx)
        } else {
            Box::pin(ready(Err(not_rendered(&self.key))))
        }
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        if self.rendered {
            self.inner.component().on_resource(name, params, state, cx)
        } else {
            Box::pin(ready(Err(not_rendered(&self.key))))
        }
    }

    fn resource_body(&self, name: &str) -> bails::ResourceBody {
        self.inner.component().resource_body(name)
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        if self.rendered {
            self.inner.component().head(state, head)
        } else {
            Ok(())
        }
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        if self.rendered {
            self.inner.component().form_part()
        } else {
            None
        }
    }

    /// The panel of a tab not chosen shows no messages.
    fn feedback_panel(&self) -> Option<&bails::form::FeedbackPanel> {
        if self.rendered {
            self.inner.component().feedback_panel()
        } else {
            None
        }
    }

    fn type_name(&self) -> &'static str {
        self.inner.component().type_name()
    }

    fn provide(&self, state: &S, given: &mut Given<'_>) {
        if self.rendered {
            self.inner.component().provide(state, given);
        }
    }

    /// The panel of a tab not chosen hears nothing (#185).
    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        if self.rendered {
            self.inner.component().on_announcement(announcement);
        }
    }
}

fn not_rendered(key: &str) -> Error {
    Error::new(
        ErrorKind::NotFound,
        format!("the panel of the tab `{key}` is not rendered while another tab is chosen"),
    )
}

/// The `id` of the tabs' element: the template's, or else the markup id of their path.
fn tabs_id(markup: &Markup, path: &ComponentPath) -> String {
    markup
        .element()
        .and_then(|element| element.attribute("id"))
        .map_or_else(|| path.markup_id(), str::to_owned)
}

/// The `id` of the tab `key`'s link, as `@antilia/core`'s tabs give it: `<tabs' id>-tab-<key>`.
/// The `id` of the button of the action `action` of the tab `key`, in the list of tabs whose `id` is `list`.
fn action_id(list: &str, key: &str, action: &str) -> String {
    format!("{list}.{key}.{action}")
}

fn button_id(tabs: &str, key: &str) -> String {
    format!("{tabs}-tab-{key}")
}

/// The `id` of the panel of tab `key`, whose markup is `markup`, of the tabs at `tabs`.
fn panel_id(markup: &Markup, tabs: &ComponentPath, key: &str) -> Result<String> {
    if let Some(id) = markup.element().and_then(|element| element.attribute("id")) {
        return Ok(id.to_owned());
    }
    tabs.child(key)
        .map(|path| path.markup_id())
        .map_err(|error| Error::new(ErrorKind::Internal, error.to_string()))
}

#[cfg(test)]
mod tests {
    use bails_test::Probe;

    use super::*;

    #[test]
    fn a_tab_s_panel_forwards_every_answer_of_its_component() {
        for probe in Probe::ALL {
            let panel = Panel {
                inner: Child::owned(Box::new(probe), Markup::empty()),
                key: "probe".to_owned(),
                tabs: Markup::empty(),
                selected: true,
                rendered: true,
            };
            probe.assert_forwarded_by(&panel, &());
        }
    }
}
