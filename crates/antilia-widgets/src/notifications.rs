//! Notifications (#63, #229): short messages stacked in a corner of the browser window, each with an icon, a title, a
//! text and a button that closes it. They go after a while, except errors, which stay until the user closes them. The
//! server writes them in the markup of Advanced Widgets' notifications, whose style sheets, themes and looks draw them
//! as they are.
//!
//! A page shows them with a [`Notifications`] component, usually one in its layout, whose element, an empty `<div>`,
//! holds their stacks. They come three ways:
//!
//! - With [`feedback`](Notifications::feedback), the page's feedback messages (#9) are shown as notifications instead
//!   of in a feedback panel, titled by their level: the messages of the event before. The server writes them when the
//!   page renders, and when an Ajax answer updates the component, which leaves those shown already where they are.
//!   They show without JavaScript too.
//! - A handler sends one with [`NotifyExt::notify`], `cx.notify(Level::Success, "Saved.")`, which follows the browser
//!   to the next page it shows (`EventContext::leave_for_next_page`, #278): kept in the session until the server
//!   writes it in the render of a [`Notifications`], in the Ajax answer that keeps the page, which renders the
//!   component again, or in the page the browser loads, after a redirect to another page or a post/redirect/get. It
//!   shows without JavaScript too.
//! - A push (#13) whose handler calls `cx.notify` shows one in the pages it reaches.
//! - A handler sends one whose text is markup the application vouches for with [`Notification::markup`] (#405), which
//!   the session keeps for the next page as well (#1025): only the server writes the session, and a store in the
//!   browser's cookie seals it.
//! - A handler sends one to the [`Notifications`] at a path with [`NotifyExt::notify_in`], which the server writes in
//!   the Ajax answer alone; and a [`Notifications`] writes those of the state in each of its renders with
//!   [`showing`](Notifications::showing), as the preview of a theme does (#478).
//!
//! A notification may be of a [`Kind`] of the application's own, which the component knows, with its class and icon,
//! and a handler closes them all with [`NotifyExt::close_notifications`] (#405). One the user cannot close
//! ([`Notification::closable`]) has no button that closes it (#442). Each notification may go to a
//! [`Position`] of its own ([`Notification::position`]), beside those elsewhere (#461).
//!
//! # In the browser
//!
//! The component's element holds a stack the client's updates leave alone (`data-bails-widget`), where the
//! notifications the user sees stay while the page is updated; the stack of the notifications of the render; a
//! `<template>` of a notification of each level; and, around the notifications of the render, a form for a browser
//! without JavaScript. The module of Advanced Widgets' `@antilia/rendered`, `modules/notifications.js` with Bails'
//! adapter, moves the new notifications into the first stack, closes each after its time, when its button or Escape
//! closes it, or when the stack has too many, waits while the pointer is over a notification or the focus is in it,
//! moves the focus on from one that goes, and shows those a call of the page sends from the templates, with their texts
//! set as text. The stacks show in the browser's top layer, over an open dialog. It writes no markup of its own and
//! runs under the page's Content Security Policy (#183).
//!
//! Without JavaScript, the page shows the notifications of the render, and their buttons post the form: the page's
//! next version, which the browser loads, shows none of them, as the messages of an event are shown once. A
//! [stateless](bails::Page::stateless) page has no form, as it takes no events: only the module closes them (#1529).
//!
//! Their texts, the button that closes one, the name of the stacks for screen readers and the titles of the levels,
//! are the widget texts `antilia-notifications-close`, `antilia-notifications-label` and
//! `antilia-notifications-<level>` ([`WidgetTextsExt`](crate::WidgetTextsExt)); in English when the application has
//! none.
//!
//! ```
//! use bails::form::Level;
//! use bails::Link;
//! use antilia_widgets::{Notifications, NotifyExt};
//!
//! struct Person {
//!     name: String,
//! }
//!
//! let notifications = Notifications::<Person>::new().feedback();
//! let save = Link::new(|person: &mut Person, cx| {
//!     cx.notify(Level::Success, format!("{} was saved.", person.name));
//! });
//! # let _ = (notifications, save);
//! ```

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use bails::form::{Level, Message, MessageFilter};
use bails::handle::Address;
use bails::html::{HtmlWriter, TrustedHtml};
use bails::{
    AjaxAnswer, Announcement, Child, Component, ComponentPath, Error, ErrorKind, EventContext, Form, Handle, Head,
    Markup, Model, Named, RenderContext, Result, Template,
};
use serde::{Deserialize, Serialize};

use crate::assets;
use crate::look::{Look, Part, WidgetLook};
use crate::modules;
use crate::shared::Carrier;

/// Where notifications are stacked: a corner of the browser window, or the middle of one of its edges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Position {
    /// The top left corner.
    TopLeft,
    /// The middle of the top edge.
    TopCenter,
    /// The top right corner.
    #[default]
    TopRight,
    /// The middle of the left edge.
    MiddleLeft,
    /// The middle of the right edge.
    MiddleRight,
    /// The bottom left corner.
    BottomLeft,
    /// The middle of the bottom edge.
    BottomCenter,
    /// The bottom right corner.
    BottomRight,
}

impl Position {
    /// Every position, in the order of their stacks after the component's own.
    pub const ALL: [Position; 8] = [
        Position::TopLeft,
        Position::TopCenter,
        Position::TopRight,
        Position::MiddleLeft,
        Position::MiddleRight,
        Position::BottomLeft,
        Position::BottomCenter,
        Position::BottomRight,
    ];

    /// The position's name, in the class of its stack: `top-right`, `bottom-center`.
    pub fn name(self) -> &'static str {
        match self {
            Position::TopLeft => "top-left",
            Position::TopCenter => "top-center",
            Position::TopRight => "top-right",
            Position::MiddleLeft => "middle-left",
            Position::MiddleRight => "middle-right",
            Position::BottomLeft => "bottom-left",
            Position::BottomCenter => "bottom-center",
            Position::BottomRight => "bottom-right",
        }
    }

    /// Whether the stack is at the bottom of the window, where the newest notification goes last; at the top it goes
    /// first.
    fn at_bottom(self) -> bool {
        matches!(
            self,
            Position::BottomLeft | Position::BottomCenter | Position::BottomRight
        )
    }
}

/// A notification to show: its level, or a [`Kind`] of the application's own, its text, and optionally its title and
/// how long it stays.
///
/// ```
/// use std::time::Duration;
///
/// use bails::form::Level;
/// use bails::html::TrustedHtml;
/// use antilia_widgets::Notification;
///
/// let saved = Notification::new(Level::Success, "The order was saved.")
///     .title("Saved")
///     .timeout(Duration::from_secs(10));
/// let tip = Notification::markup(Level::Info, TrustedHtml::trust("Press <kbd>Escape</kbd> to close it."))
///     .kind("note");
/// # let _ = (saved, tip);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    level: Level,
    /// The name of the [`Kind`] it is of, in place of its level's look.
    kind: Option<String>,
    /// The title, in the header; its kind's or its level's when there is none.
    title: Option<String>,
    body: Body,
    /// How long it stays, in milliseconds; 0 until the user closes it. The [`Notifications`]' when there is none.
    timeout: Option<u64>,
    closable: bool,
    /// Where it goes; the [`Notifications`]' own place when there is none.
    position: Option<Position>,
}

/// The text of a notification.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Body {
    /// Text, written as text.
    Text(String),
    /// Markup the application vouches for, written as it is.
    Markup(TrustedHtml),
}

impl Notification {
    /// A notification of `level` that says `text`.
    pub fn new(level: Level, text: impl Into<String>) -> Self {
        Self {
            level,
            kind: None,
            title: None,
            body: Body::Text(text.into()),
            timeout: None,
            closable: true,
            position: None,
        }
    }

    /// A notification of `level` whose text is `html`, markup the application vouches for, never what a user typed
    /// (#405). It follows the browser over a redirect as one of text (#1025): see [the module](self).
    pub fn markup(level: Level, html: TrustedHtml) -> Self {
        Self {
            body: Body::Markup(html),
            ..Self::new(level, "")
        }
    }

    /// The same notification, of the kind named `kind`, which the page's [`Notifications`] know
    /// ([`Notifications::kind`]): with its class, its icon and its title in place of its level's, which still tells
    /// screen readers how urgent it is and how long it stays. Notifications that do not know the kind show it as
    /// information.
    pub fn kind(mut self, kind: impl Into<String>) -> Self {
        self.kind = Some(kind.into());
        self
    }

    /// The same notification, with `title` in its header in place of its level's.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The same notification, which stays for `timeout`; [`Duration::ZERO`] keeps it until the user closes it.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(millis(timeout));
        self
    }

    /// The same notification, without the button that closes it unless `closable`: neither the user nor Escape
    /// closes it, but its time, a fuller stack and [`NotifyExt::close_notifications`] do (#442).
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// The same notification, in the stack of `position`, beside those of the other places, in place of the
    /// [`Notifications`]' own (#461).
    pub fn position(mut self, position: Position) -> Self {
        self.position = Some(position);
        self
    }
}

/// Sends notifications from a handler: what [`EventContext`] gets from this crate.
pub trait NotifyExt {
    /// Shows a notification of `level` that says `text`, titled by its level, in the next page the browser shows:
    /// see [the module](self).
    fn notify(&mut self, level: Level, text: impl Into<String>);

    /// Shows `notification` in the next page the browser shows; one of [markup](Notification::markup) keeps the page,
    /// as [`EventContext::call`] does, unless the handler sends the browser elsewhere.
    fn notify_with(&mut self, notification: Notification);

    /// Shows `notification` in the [`Notifications`] `component`, named by its path or its [`Handle`]
    /// (#1377) as [`EventContext::add`] takes it, in place of the page's: the server writes it in the Ajax answer,
    /// which renders that component again (#478).
    fn notify_in(&mut self, component: impl Named, notification: Notification);

    /// Closes every notification the page shows, and those of calls not shown yet, before the Ajax answer shows its
    /// own (#405), and keeps the page, as [`EventContext::prepend_call`] does.
    fn close_notifications(&mut self);
}

impl NotifyExt for EventContext<'_> {
    fn notify(&mut self, level: Level, text: impl Into<String>) {
        self.notify_with(Notification::new(level, text));
    }

    fn notify_with(&mut self, notification: Notification) {
        if let Body::Markup(_) = &notification.body {
            self.keep_page();
        }
        let left = Left::of(notification, None);
        self.leave_for_next_page(NEXT, serde_json::to_value(left).expect("a notification is JSON"));
        self.announce(Kept);
    }

    fn notify_in(&mut self, component: impl Named, notification: Notification) {
        let component = component.address();
        let to = match &component {
            Address::Path(path) => To::Path(path.clone()),
            Address::Handle(handle) => To::Carrier(Carrier::near(*handle, self)),
        };
        let left = Left::of(notification, Some(to));
        self.leave_for_answer(LEFT, serde_json::to_value(left).expect("a notification is JSON"));
        self.add_named(component);
    }

    fn close_notifications(&mut self) {
        self.prepend_call(CLOSE_ALL, Vec::new());
    }
}

/// A notification the server writes, as a handler leaves it for the Ajax answer's render, or for the next page the
/// browser shows (#278).
#[derive(Serialize, Deserialize)]
struct Left {
    level: Level,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    body: LeftBody,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    timeout: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unclosable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    position: Option<Position>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    to: Option<To>,
}

/// The notifications a notification is for, as the handler named them.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum To {
    Path(String),
    Carrier(Carrier),
}

impl To {
    /// Whether they are those being rendered.
    fn is_here(&self, cx: &RenderContext<'_>) -> Result<bool> {
        Ok(match self {
            Self::Path(path) => ComponentPath::parse(path).is_ok_and(|path| path == *cx.path()),
            Self::Carrier(carrier) => carrier.path(cx)? == *cx.path(),
        })
    }
}

impl Left {
    fn of(notification: Notification, to: Option<To>) -> Self {
        let Notification {
            level,
            kind,
            title,
            body,
            timeout,
            closable,
            position,
        } = notification;
        Self {
            level,
            kind,
            title,
            body: match body {
                Body::Text(text) => LeftBody::Text(text),
                Body::Markup(html) => LeftBody::Markup(html.as_str().to_owned()),
            },
            timeout,
            unclosable: !closable,
            position,
            to,
        }
    }

    fn into_notification(self) -> Notification {
        Notification {
            level: self.level,
            kind: self.kind,
            title: self.title,
            body: match self.body {
                LeftBody::Text(text) => Body::Text(text),
                // Only the server leaves it, from the TrustedHtml of a handler.
                LeftBody::Markup(markup) => Body::Markup(TrustedHtml::trust(markup)),
            },
            timeout: self.timeout,
            closable: !self.unclosable,
            position: self.position,
        }
    }
}

/// The text of a notification a handler leaves.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum LeftBody {
    Text(String),
    /// The markup of a [`TrustedHtml`], which only the server leaves.
    Markup(String),
}

/// What a handler announces when it keeps a notification for the next page: the page's notifications hear it and render
/// again in the Ajax answer, when it keeps the page.
struct Kept;

/// The key the notifications kept for the next page the browser shows are left under (#278).
const NEXT: &str = "antilia-notifications";

/// The function of the widgets' module that closes every notification shown.
const CLOSE_ALL: &str = "antilia.notifications.close-all";

/// The key of the notifications a handler leaves for the Ajax answer.
const LEFT: &str = "antilia.notifications";

/// The longest name of a [`Kind`], as the module reads it.
const KIND_NAME: usize = 40;

/// The attribute of the component's element, whose value is where its notifications stack, which the module starts.
const HOST: &str = "data-antilia-notifications";

/// The attribute of a stack the client's updates leave alone, where the module puts the notifications it shows, whose
/// value is its place.
const LIVE: &str = "data-antilia-notifications-live";

/// The attribute of the stack of the notifications of a render.
const INCOMING: &str = "data-antilia-notifications-incoming";

/// The attribute of the template of a notification, whose value is its level.
const TEMPLATE: &str = "data-antilia-notification";

/// The id of the form a close button posts without JavaScript, the component's child.
const DISMISS: &str = "dismiss";

/// The id of the stack of the notifications of a render, the form's child, or the component's own without a form.
const STACK: &str = "incoming";

/// The levels, in the order of their templates.
const LEVELS: [Level; 4] = [Level::Success, Level::Info, Level::Warning, Level::Error];

/// The icon of each level: the paths of Material Design's icons `check_circle`, `info`, `warning` and `error`, in
/// their 24 by 24 box, as Advanced Widgets draws them. From Google's Material Design Icons
/// (<https://github.com/google/material-design-icons>), under the Apache License, Version 2.0; see `NOTICE`.
fn icon(level: Level) -> &'static str {
    match level {
        Level::Success => {
            "M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm-2 15l-5-5 1.41-1.41L10 14.17l7.59-7.59L19 \
             8l-9 9z"
        }
        Level::Info => {
            "M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm1 15h-2v-6h2v6zm0-8h-2V7h2v2z"
        }
        Level::Warning => "M1 21h22L12 2 1 21zm12-3h-2v-2h2v2zm0-4h-2v-4h2v4z",
        Level::Error => {
            "M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm1 15h-2v-2h2v2zm0-4h-2V7h2v6z"
        }
    }
}

/// The part of a level's notification, which gives it its color.
fn level_part(level: Level) -> Part {
    match level {
        Level::Success => Part::NOTIFICATION_SUCCESS,
        Level::Info => Part::NOTIFICATION_INFO,
        Level::Warning => Part::NOTIFICATION_WARNING,
        Level::Error => Part::NOTIFICATION_ERROR,
    }
}

/// A kind of notification of the application's own, beside the four levels (#405), as the note of Advanced Widgets'
/// page, violet, with a light bulb: its name gives its notifications the class `antilia-notification-<name>`, which
/// the application's style sheet draws, and its title is the widget text `antilia-notifications-<name>`, else the one
/// it is given.
///
/// ```
/// use antilia_widgets::{Kind, Notifications};
///
/// const BULB: &str = "M9 21c0 .55.45 1 1 1h4c.55 0 1-.45 1-1v-1H9v1zm3-19C8.14 2 5 5.14 5 9c0 2.38 1.19 4.47 3 5.74V17c0 \
///                     .55.45 1 1 1h6c.55 0 1-.45 1-1v-2.26c1.81-1.27 3-3.36 3-5.74 0-3.86-3.14-7-7-7z";
///
/// let notifications = Notifications::<()>::new().kind(Kind::new("note", "Note").icon(BULB));
/// # let _ = notifications;
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    name: String,
    title: String,
    /// An SVG path in a 24 by 24 box; none for a kind without an icon.
    icon: Option<String>,
}

impl Kind {
    /// The kind `name`, of lower case letters, digits and dashes, a letter first, 40 at most, and no level's, titled
    /// `title` where the application has no text of its own for it, with the icon of information. Notifications with
    /// a kind of another name fail to render.
    pub fn new(name: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            title: title.into(),
            icon: Some(icon(Level::Info).to_owned()),
        }
    }

    /// The same, with the icon the SVG path `path` draws in a 24 by 24 box, as the levels' are drawn.
    pub fn icon(mut self, path: impl Into<String>) -> Self {
        self.icon = Some(path.into());
        self
    }

    /// The same, without an icon (#442).
    pub fn without_icon(mut self) -> Self {
        self.icon = None;
        self
    }

    /// The kind's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether its name is one the module reads and no level's.
    fn is_named(&self) -> bool {
        let mut chars = self.name.chars();
        chars.next().is_some_and(|first| first.is_ascii_lowercase())
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            && self.name.len() <= KIND_NAME
            && LEVELS.iter().all(|level| level.name() != self.name)
    }
}

#[bails::template("notifications.html")]
struct NotificationsView;

/// The markup of the form a close button posts without JavaScript.
fn dismiss_markup() -> &'static Markup {
    NotificationsView::<()>::markup()
        .find(DISMISS)
        .expect("notifications.html has the form")
}

/// The markup of the stack of the notifications of a render.
fn stack_markup() -> &'static Markup {
    dismiss_markup().find(STACK).expect("the form has the stack")
}

/// The notifications of a page: a component whose element, an empty `<div>`, holds their stacks; see
/// [the module](self). The page has one, which shows those sent with [`NotifyExt::notify`].
pub struct Notifications<S> {
    position: Position,
    timeout: Duration,
    error_timeout: Duration,
    max: u32,
    pause_on_hover: bool,
    feedback: Option<Feedback>,
    taken: MessageFilter,
    without: Vec<Address>,
    showing: Option<Showing<S>>,
    kinds: Vec<Kind>,
    look: Arc<WidgetLook<S>>,
}

type Showing<S> = Arc<dyn Fn(&S) -> Vec<Notification> + Send + Sync>;

/// The feedback messages the notifications show.
#[derive(Clone, Debug)]
enum Feedback {
    /// All of the page's.
    All,
    /// Those of the component at the path, from the component's parent, and of every component in it.
    Within(Address),
}

impl<S> Default for Notifications<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S> Clone for Notifications<S> {
    fn clone(&self) -> Self {
        Self {
            position: self.position,
            timeout: self.timeout,
            error_timeout: self.error_timeout,
            max: self.max,
            pause_on_hover: self.pause_on_hover,
            feedback: self.feedback.clone(),
            taken: self.taken.clone(),
            without: self.without.clone(),
            showing: self.showing.clone(),
            kinds: self.kinds.clone(),
            look: Arc::clone(&self.look),
        }
    }
}

impl<S> fmt::Debug for Notifications<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Notifications")
            .field("position", &self.position)
            .field("timeout", &self.timeout)
            .field("error_timeout", &self.error_timeout)
            .field("max", &self.max)
            .field("pause_on_hover", &self.pause_on_hover)
            .field("feedback", &self.feedback)
            .field("taken", &self.taken)
            .field("without", &self.without)
            .field("showing", &self.showing.is_some())
            .field("kinds", &self.kinds)
            .finish_non_exhaustive()
    }
}

impl<S> Notifications<S> {
    /// Notifications at the top right, which stay 5 seconds, except errors, which stay until the user closes them, 5
    /// at most in a stack.
    pub fn new() -> Self {
        Self {
            position: Position::TopRight,
            timeout: Duration::from_secs(5),
            error_timeout: Duration::ZERO,
            max: 5,
            pause_on_hover: true,
            feedback: None,
            taken: MessageFilter::new(),
            without: Vec::new(),
            showing: None,
            kinds: Vec::new(),
            look: Arc::new(WidgetLook::default()),
        }
    }

    /// The same, stacked at `position`.
    pub fn position(mut self, position: Position) -> Self {
        self.position = position;
        self
    }

    /// The same, staying for `timeout`, 5 seconds by default; [`Duration::ZERO`] keeps them until the user closes
    /// them. A notification may say otherwise.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// The same, with errors staying for `timeout`; [`Duration::ZERO`], the default, keeps them until the user closes
    /// them.
    pub fn error_timeout(mut self, timeout: Duration) -> Self {
        self.error_timeout = timeout;
        self
    }

    /// The same, with `max` notifications in a stack at most, 5 by default, at least one; the oldest go first.
    pub fn max(mut self, max: u32) -> Self {
        self.max = max.max(1);
        self
    }

    /// The same, whose countdown goes on while the pointer is over a notification when `pause` is `false`; it waits
    /// by default, and always while the focus is in one.
    pub fn pause_on_hover(mut self, pause: bool) -> Self {
        self.pause_on_hover = pause;
        self
    }

    /// The same, showing every feedback message of the page (#9) as a notification, titled by its level, in place of
    /// a [`FeedbackPanel`](bails::FeedbackPanel). Those a visible panel of the page shows in the same answer, such as
    /// one of a form in a dialog, are left out (#1211).
    ///
    /// In an application that [announces its Ajax answers](bails::AppBuilder::announce_ajax_answers), an answer whose
    /// event left messages the notifications show renders them, without the handler adding them (#1528).
    pub fn feedback(mut self) -> Self {
        self.feedback = Some(Feedback::All);
        self
    }

    /// The same, showing as notifications the feedback messages of `component` and of every component in it, as
    /// [`FeedbackPanel::within`](bails::FeedbackPanel::within) does: `feedback_within("form")`. It is named by its path
    /// from the parent of the notifications, or by its [`Handle`], the nearest to them that carries it
    /// (#1377).
    pub fn feedback_within(mut self, component: impl Named) -> Self {
        self.feedback = Some(Feedback::Within(component.address()));
        self
    }

    /// The same, leaving out the feedback messages of `component`, named as for
    /// [`feedback_within`](Self::feedback_within), and of the components in it, also when no
    /// [`FeedbackPanel`](bails::FeedbackPanel) shows them (#463); each call leaves out one more.
    pub fn feedback_without(mut self, component: impl Named) -> Self {
        self.without.push(component.address());
        self
    }

    /// The same, showing only the feedback messages of `level` and above, as
    /// [`FeedbackPanel::at_least`](bails::FeedbackPanel::at_least) does (#942).
    pub fn feedback_at_least(mut self, level: Level) -> Self {
        self.taken = self.taken.at_least(level);
        self
    }

    /// The same, showing only the feedback messages of `level` (#942).
    pub fn feedback_only(mut self, level: Level) -> Self {
        self.taken = self.taken.only(level);
        self
    }

    /// The same, showing only the feedback messages for which `predicate` is `true` (#942); each call adds one.
    pub fn feedback_matching(mut self, predicate: impl Fn(&Message) -> bool + Send + Sync + 'static) -> Self {
        self.taken = self.taken.matching(predicate);
        self
    }

    /// The same, writing the notifications `of` the state, before the others, in each of its renders: when the page
    /// shows it, and when an Ajax answer renders it again, as one that [closes them all](NotifyExt::close_notifications)
    /// and adds it does to show them again (#478).
    pub fn showing(mut self, of: impl Fn(&S) -> Vec<Notification> + Send + Sync + 'static) -> Self {
        self.showing = Some(Arc::new(of));
        self
    }

    /// The same, knowing `kind`, a kind of notification of the application's own, in place of one of the same name:
    /// its notifications show with its class, its icon and its title (#405).
    pub fn kind(mut self, kind: Kind) -> Self {
        self.kinds.retain(|known| known.name != kind.name);
        self.kinds.push(kind);
        self
    }

    /// The same, whose notifications take the classes of the look `look` gives from the page's state, as those of
    /// the widgets inside the element of a [`Styled`](crate::Styled) one: `alert alert-success` in Bootstrap's. They
    /// take [the look around it](Look::around) without it (#301): a [`Styled`](crate::Styled) component's, else the
    /// application's ([`WidgetsExt::default_look`](crate::WidgetsExt::default_look)), else Antilia's.
    pub fn look(mut self, look: impl Model<S, Value = Look> + 'static) -> Self {
        self.look = Arc::new(WidgetLook::of(look));
        self
    }

    /// The time a notification of `level` stays when it says none, in milliseconds.
    fn timeout_of(&self, level: Level) -> u64 {
        millis(match level {
            Level::Error => self.error_timeout,
            Level::Success | Level::Info | Level::Warning => self.timeout,
        })
    }

    /// The form whose submit, without JavaScript, loads the page's next version, without the notifications shown: it
    /// holds the stack of the render's notifications, whose close buttons post it. It reads no field and changes
    /// nothing; it is independent of a form around it, whose fields and handlers it leaves alone.
    fn dismiss(&self, incoming: Incoming) -> Form<S, notifications_view::Dismiss<Incoming>> {
        Form::new(notifications_view::Dismiss { incoming }).independent()
    }

    /// The feedback messages to show.
    fn messages(&self, cx: &RenderContext<'_>, markup: &Markup) -> Result<Vec<Message>> {
        let taken = Taken {
            feedback: self.feedback.as_ref(),
            without: &self.without,
            filter: &self.taken,
        };
        let find = |handle: &Handle| cx.path_of(handle);
        let shown = taken.of(cx.feedback().messages(), cx.path(), markup.location(), &find)?;
        cx.messages_no_panel_shows(shown)
    }
}

/// Which of the feedback messages the notifications show, but for those a panel does.
struct Taken<'a> {
    feedback: Option<&'a Feedback>,
    without: &'a [Address],
    filter: &'a MessageFilter,
}

impl Taken<'_> {
    /// Those of `messages`, for the notifications at `path`, which an error says are at `location`; `find` gives the
    /// path of the component that carries a handle.
    fn of(
        &self,
        messages: &[Message],
        path: &ComponentPath,
        location: &str,
        find: &dyn Fn(&Handle) -> Result<ComponentPath>,
    ) -> Result<Vec<Message>> {
        let target = |component, what| Self::target(path, location, component, what, find);
        let mut shown: Vec<Message> = match self.feedback {
            None => return Ok(Vec::new()),
            Some(Feedback::All) => messages.to_vec(),
            Some(Feedback::Within(component)) => {
                let target = target(component, "show the feedback within")?;
                messages
                    .iter()
                    .filter(|message| message.path().is_within(&target))
                    .cloned()
                    .collect()
            }
        };
        for component in self.without {
            let target = target(component, "leave out the feedback of")?;
            shown.retain(|message| !message.path().is_within(&target));
        }
        shown.retain(|message| self.filter.takes(message));
        Ok(shown)
    }

    fn target(
        path: &ComponentPath,
        location: &str,
        component: &Address,
        what: &str,
        find: &dyn Fn(&Handle) -> Result<ComponentPath>,
    ) -> Result<ComponentPath> {
        let relative = match component {
            Address::Path(relative) => relative,
            Address::Handle(handle) => return find(handle),
        };
        let mut target = path.parent().unwrap_or_default();
        for segment in relative
            .split(ComponentPath::SEPARATOR)
            .filter(|_| !relative.is_empty())
        {
            target.push(segment).map_err(|error| {
                Error::new(
                    ErrorKind::Internal,
                    format!("the Notifications at {location} {what} `{relative}`, which is no path: {error}"),
                )
            })?;
        }
        Ok(target)
    }
}

/// The texts of the notifications in the page's language.
struct Texts {
    /// The title of the button that closes one.
    close: String,
    /// The name of the stacks, for screen readers.
    label: String,
    /// The titles of the levels, in the order of [`LEVELS`].
    titles: [String; 4],
}

impl Texts {
    fn read(cx: &RenderContext<'_>) -> Self {
        Self {
            close: text(cx, "close", "Close"),
            label: text(cx, "label", "Notifications"),
            titles: [
                text(cx, "success", "Success"),
                text(cx, "info", "Information"),
                text(cx, "warning", "Warning"),
                text(cx, "error", "Error"),
            ],
        }
    }

    /// The title of `level`.
    fn title(&self, level: Level) -> &str {
        let at = match level {
            Level::Success => 0,
            Level::Info => 1,
            Level::Warning => 2,
            Level::Error => 3,
        };
        &self.titles[at]
    }
}

/// A widget text of the notifications in the page's language, or `english` when the application has none.
fn text(cx: &RenderContext<'_>, key: &str, english: &str) -> String {
    cx.text(&format!("antilia-notifications-{key}"))
        .unwrap_or_else(|_| english.to_owned())
}

/// The text of a notification as the server writes it.
#[derive(Clone, Copy)]
enum Text<'a> {
    Plain(&'a str),
    Markup(&'a TrustedHtml),
}

impl Text<'_> {
    fn is_empty(self) -> bool {
        match self {
            Text::Plain(text) => text.is_empty(),
            Text::Markup(html) => html.as_str().is_empty(),
        }
    }
}

/// A notification as the server writes it.
struct Written<'a> {
    level: Level,
    /// Its kind of the application's own, whose class and icon it takes in place of its level's.
    kind: Option<&'a Kind>,
    /// Its id, and its title's, `<id>-title`; none in a template, whose copies the module names.
    id: Option<&'a str>,
    title: &'a str,
    body: Text<'a>,
    /// How long it stays, in milliseconds; 0 until the user closes it.
    timeout: u64,
    closable: bool,
    /// Its own place, which the module moves it to.
    position: Option<Position>,
}

/// How the close buttons of the notifications written post, without JavaScript.
enum Closing {
    /// They submit the form they are in, the component's own.
    Submit,
    /// They submit the `<form>` around the component's, which is inside another (#142), to the component's.
    SubmitTo(String),
    /// They are no submit buttons: in a template, whose copies only the module shows, or in a stateless page.
    Button,
}

/// Writes `notification` in the markup Advanced Widgets' style sheet draws, its parts with the classes of `look`.
fn write_notification(out: &mut HtmlWriter, look: &Look, texts: &Texts, closing: &Closing, notification: &Written<'_>) {
    let level = notification.level;
    out.markup("<div");
    match notification.kind {
        Some(kind) => out.attribute(
            "class",
            &format!(
                "{} antilia-notification-{}",
                look.classes(&[Part::NOTIFICATION]),
                kind.name
            ),
        ),
        None => out.attribute("class", &look.classes(&[Part::NOTIFICATION, level_part(level)])),
    }
    if let Some(id) = notification.id {
        out.attribute("id", id);
    }
    out.attribute(
        "role",
        match level {
            Level::Error | Level::Warning => "alert",
            Level::Success | Level::Info => "status",
        },
    );
    out.markup(" aria-atomic=\"true\"");
    if let Some(id) = notification.id {
        out.attribute("aria-labelledby", &format!("{id}-title"));
    }
    out.attribute("data-type", notification.kind.map_or(level.name(), |kind| &kind.name));
    out.attribute("data-timeout", &notification.timeout.to_string());
    if let Some(position) = notification.position {
        out.attribute("data-position", position.name());
    }
    out.markup("><div");
    out.attribute("class", &look.classes(&[Part::NOTIFICATION_HEADER]));
    out.markup(">");
    let icon = match notification.kind {
        Some(kind) => kind.icon.as_deref(),
        None => Some(icon(level)),
    };
    if let Some(icon) = icon {
        out.markup("<svg");
        out.attribute("class", &look.classes(&[Part::NOTIFICATION_ICON]));
        out.markup(" viewBox=\"0 0 24 24\" aria-hidden=\"true\" focusable=\"false\"><path");
        out.attribute("d", icon);
        out.markup("></path></svg>");
    }
    out.markup("<span");
    out.attribute("class", &look.classes(&[Part::NOTIFICATION_TITLE]));
    if let Some(id) = notification.id {
        out.attribute("id", &format!("{id}-title"));
    }
    out.markup(">");
    out.text(notification.title);
    out.markup("</span>");
    if notification.closable {
        out.markup("<button");
        match closing {
            Closing::Submit => out.markup(" type=\"submit\""),
            Closing::SubmitTo(action) => {
                out.markup(" type=\"submit\"");
                out.attribute("formaction", action);
            }
            Closing::Button => out.markup(" type=\"button\""),
        }
        out.attribute("class", &look.classes(&[Part::NOTIFICATION_CLOSE]));
        out.attribute("title", &texts.close);
        out.attribute("aria-label", &texts.close);
        out.markup(">\u{d7}</button>");
    }
    out.markup("</div>");
    // A template has its body, which the module fills or takes away; a notification without a text has none.
    if !notification.body.is_empty() || notification.id.is_none() {
        out.markup("<div");
        out.attribute("class", &look.classes(&[Part::NOTIFICATION_BODY]));
        out.markup(">");
        match notification.body {
            Text::Plain(text) => out.text(text),
            Text::Markup(html) => out.trusted(html),
        }
        out.markup("</div>");
    }
    // The module shows it, for a notification that goes after a while, and sets how long its animation lasts.
    out.markup("<div");
    out.attribute("class", &look.classes(&[Part::NOTIFICATION_COUNTDOWN]));
    out.markup(" hidden></div></div>");
}

/// The classes of a stack at `position`.
fn stack_classes(look: &Look, position: Position) -> String {
    format!(
        "{} antilia-notifications-stack-{}",
        look.classes(&[Part::NOTIFICATION_STACK]),
        position.name()
    )
}

impl<S> Notifications<S> {
    /// The title of `kind`: the application's text of it, else the one it was given.
    fn kind_title(kind: &Kind, cx: &RenderContext<'_>) -> String {
        text(cx, &kind.name, &kind.title)
    }

    /// The notifications of the render, oldest first: those of the state, the feedback messages it shows, then those a
    /// handler left for it in the Ajax answer, then those kept for the next page.
    fn incoming(&self, state: &S, cx: &RenderContext<'_>, markup: &Markup, texts: &Texts) -> Result<Vec<Shown>> {
        let mut shown: Vec<Shown> = self
            .showing
            .as_ref()
            // Those of the state are on the page already when it renders for the event's messages alone (#1528).
            .filter(|_| !cx.is_added_for_messages())
            .map(|of| of(state))
            .unwrap_or_default()
            .into_iter()
            .map(|notification| self.shown(cx, texts, notification))
            .collect();
        for message in self.messages(cx, markup)? {
            shown.push(Shown {
                level: message.level(),
                kind: None,
                id: String::new(),
                title: texts.title(message.level()).to_owned(),
                body: Body::Text(cx.message_text(&message)?),
                timeout: self.timeout_of(message.level()),
                closable: true,
                position: None,
            });
        }
        let left = cx
            .feedback()
            .left_for_answer(LEFT)
            .filter_map(|left| serde_json::from_value::<Left>(left.clone()).ok());
        for left in left {
            if left.to.as_ref().map_or(Ok(true), |to| to.is_here(cx))? {
                shown.push(self.shown(cx, texts, left.into_notification()));
            }
        }
        // Those kept for the next page (#278), markup too (#1025): only the server writes the session.
        let kept = cx
            .left_for_next_page(NEXT)
            .into_iter()
            .filter_map(|left| serde_json::from_value::<Left>(left).ok());
        for left in kept {
            shown.push(self.shown(cx, texts, left.into_notification()));
        }
        Ok(shown)
    }

    /// `notification` as the stack of the render writes it.
    fn shown(&self, cx: &RenderContext<'_>, texts: &Texts, notification: Notification) -> Shown {
        let Notification {
            level,
            kind,
            title,
            body,
            timeout,
            closable,
            position,
        } = notification;
        let kind = kind
            .as_deref()
            .and_then(|name| self.kinds.iter().find(|kind| kind.name == name));
        let title = match (title, kind) {
            (Some(title), _) => title,
            (None, Some(kind)) => Self::kind_title(kind, cx),
            (None, None) => texts.title(level).to_owned(),
        };
        Shown {
            level,
            kind: kind.cloned(),
            id: String::new(),
            title,
            body,
            timeout: timeout.unwrap_or_else(|| self.timeout_of(level)),
            closable,
            position,
        }
    }
}

impl<S: Send + Sync + 'static> Component<S> for Notifications<S> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if !markup.has_body() {
            let name = markup.element().map_or("", |element| element.name());
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "Notifications need an element with a body, an empty `<div>`, but <{name}> at {} has none",
                    markup.location()
                ),
            ));
        }
        if let Some(kind) = self.kinds.iter().find(|kind| !kind.is_named()) {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the Notifications at {} have the kind `{}`, whose name is not of lower case letters, digits and \
                     dashes, a letter first, {KIND_NAME} at most, or is a level's",
                    markup.location(),
                    kind.name
                ),
            ));
        }
        let look = self.look.get(state, cx);
        let texts = Texts::read(cx);
        let all = self.incoming(state, cx, markup, &texts)?;
        // The newest, as many as a stack shows, the newest first at the top and last at the bottom.
        let max = usize::try_from(self.max).unwrap_or(usize::MAX);
        let mut shown: Vec<Shown> = all.into_iter().rev().take(max).collect();
        if self.position.at_bottom() {
            shown.reverse();
        }
        // Ids of their own in each render, so an update adds those of a new render beside those shown already.
        let host = cx.markup_id(markup).unwrap_or_else(|| cx.path().markup_id());
        let render = crate::version("notifications", cx.state_token().unwrap_or_default(), "");
        for (at, notification) in shown.iter_mut().enumerate() {
            notification.id = format!("{host}~{render}-{}", at + 1);
        }
        let incoming = Incoming {
            look,
            position: self.position,
            notifications: shown,
        };

        self.look.mark(state, cx);
        cx.append_attribute("class", &look.classes(&[Part::NOTIFICATIONS]), " ");
        cx.set_attribute(HOST, self.position.name());
        cx.set_attribute("data-max", &self.max.to_string());
        cx.set_attribute(
            "data-pause-on-hover",
            if self.pause_on_hover { "true" } else { "false" },
        );
        cx.open_tag(markup);
        let out = cx.out();
        // A stack for each place, the component's own first.
        let places = Position::ALL.into_iter().filter(|&place| place != self.position);
        for place in std::iter::once(self.position).chain(places) {
            let stack = stack_classes(&look, place);
            out.markup("<section");
            out.attribute("class", &stack);
            out.attribute("aria-label", &texts.label);
            out.markup(" aria-live=\"polite\" aria-relevant=\"additions\" popover=\"manual\"");
            out.attribute(LIVE, place.name());
            // Updates leave it, and the notifications the module put into it, alone while it stays the same.
            out.attribute(
                bails::ajax::WIDGET_ATTRIBUTE,
                &crate::version("notifications-live", &stack, &texts.label),
            );
            out.markup("></section>");
        }
        // The form has the URL of an event, which a stateless page may not write (#1529).
        if incoming.notifications.is_empty() || !cx.takes_events() {
            cx.render_child(STACK, &incoming, stack_markup(), state)?;
        } else {
            cx.render_child(DISMISS, &self.dismiss(incoming), dismiss_markup(), state)?;
        }
        let titles: Vec<String> = self.kinds.iter().map(|kind| Self::kind_title(kind, cx)).collect();
        let out = cx.out();
        let templates = LEVELS.iter().map(|&level| (level, None, texts.title(level))).chain(
            self.kinds
                .iter()
                .zip(&titles)
                .map(|(kind, title)| (Level::Info, Some(kind), title.as_str())),
        );
        for (level, kind, title) in templates {
            out.markup("<template");
            out.attribute(TEMPLATE, kind.map_or(level.name(), |kind| &kind.name));
            out.markup(">");
            let template = Written {
                level,
                kind,
                id: None,
                title,
                body: Text::Plain(""),
                timeout: self.timeout_of(level),
                closable: true,
                position: None,
            };
            write_notification(out, &look, &texts, &Closing::Button, &template);
            out.markup("</template>");
        }
        cx.close_tag(markup);
        Ok(())
    }

    /// An Ajax answer renders it again with the messages it shows, and its scripts find it by its id (#140).
    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        (id == DISMISS).then(|| Child::owned(Box::new(self.dismiss(Incoming::default())), dismiss_markup()))
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let form = self.dismiss(Incoming::default());
        visit(DISMISS, Child::borrowed(&form, dismiss_markup()))
    }

    /// A handler that sends a notification has them render again in the Ajax answer that keeps the page (#405), and so
    /// does an event that left feedback they show (#1528).
    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        announcement.hear(|_: &Kept, _: &mut S, cx: &mut EventContext<'_>| {
            if cx.keeps_page() {
                cx.add_self();
            }
            Ok(())
        });
        if let Some(feedback) = &self.feedback {
            announcement.hear(|_: &AjaxAnswer, _: &mut S, cx: &mut EventContext<'_>| {
                let (feedback, without, filter) = (feedback.clone(), self.without.clone(), self.taken.clone());
                cx.add_self_for_messages(move |left| {
                    let taken = Taken {
                        feedback: Some(&feedback),
                        without: &without,
                        filter: &filter,
                    };
                    let find = |handle: &Handle| left.path_of(handle);
                    taken.of(left.messages(), left.path(), left.path().as_str(), &find)
                });
                Ok(())
            });
        }
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.look.head(state, head);
        head.script(modules::NOTIFICATIONS_JS.url());
        for style in [&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::NOTIFICATIONS_CSS] {
            head.style(style.url());
        }
        Ok(())
    }
}

/// A notification of the render, as the stack of the render writes it.
struct Shown {
    level: Level,
    kind: Option<Kind>,
    id: String,
    title: String,
    body: Body,
    timeout: u64,
    closable: bool,
    position: Option<Position>,
}

/// The stack of the notifications of a render, the child of the component's form if it has one: the module moves them into the
/// stack updates leave alone; without JavaScript they stay in it.
#[derive(Default)]
struct Incoming {
    look: Look,
    position: Position,
    notifications: Vec<Shown>,
}

impl<S> Component<S> for Incoming {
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

    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let texts = Texts::read(cx);
        let closing = if cx.takes_events() {
            cx.inner_form_action().map_or(Closing::Submit, Closing::SubmitTo)
        } else {
            Closing::Button
        };
        cx.set_attribute("class", &stack_classes(&self.look, self.position));
        cx.set_attribute("aria-label", &texts.label);
        cx.set_flag(INCOMING);
        cx.open_tag(markup);
        for shown in &self.notifications {
            let notification = Written {
                level: shown.level,
                kind: shown.kind.as_ref(),
                id: Some(&shown.id),
                title: &shown.title,
                body: match &shown.body {
                    Body::Text(text) => Text::Plain(text),
                    Body::Markup(html) => Text::Markup(html),
                },
                timeout: shown.timeout,
                closable: shown.closable,
                position: shown.position,
            };
            write_notification(cx.out(), &self.look, &texts, &closing, &notification);
        }
        cx.close_tag(markup);
        Ok(())
    }
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notification_is_built_as_its_methods_say() {
        let failed = Notification::new(Level::Error, "No.")
            .title("Oops")
            .timeout(Duration::from_secs(2))
            .kind("note");
        assert_eq!(
            (failed.level, failed.kind.as_deref(), failed.timeout),
            (Level::Error, Some("note"), Some(2000))
        );
        let tip = Notification::markup(Level::Info, TrustedHtml::trust("<b>Tip</b>"));
        assert_eq!(tip.body, Body::Markup(TrustedHtml::trust("<b>Tip</b>")));
        assert!(tip.closable);
        assert!(!Notification::new(Level::Info, "Wait.").closable(false).closable);
        assert_eq!(tip.position, None);
        assert_eq!(
            Notification::new(Level::Info, "Here.")
                .position(Position::BottomLeft)
                .position,
            Some(Position::BottomLeft)
        );
    }

    #[test]
    fn a_kind_is_named_as_the_module_reads_it_and_no_level() {
        for name in ["note", "a", "big-news-2", &"x".repeat(KIND_NAME)] {
            assert!(Kind::new(name, "N").is_named(), "{name}");
        }
        for name in [
            "",
            "Note",
            "2note",
            "-note",
            "no te",
            "note\"",
            &"x".repeat(KIND_NAME + 1),
            "info",
            "error",
        ] {
            assert!(!Kind::new(name, "N").is_named(), "{name}");
        }
        let notifications = Notifications::<()>::new()
            .kind(Kind::new("note", "Note"))
            .kind(Kind::new("tip", "Tip"))
            .kind(Kind::new("note", "Note").icon("M0 0h24v24H0z"));
        let names: Vec<_> = notifications
            .kinds
            .iter()
            .map(|kind| (kind.name(), kind.icon.as_deref()))
            .collect();
        assert_eq!(
            names,
            [("tip", Some(icon(Level::Info))), ("note", Some("M0 0h24v24H0z"))]
        );
        assert_eq!(Kind::new("tip", "Tip").icon("M0 0").without_icon().icon, None);
    }

    #[test]
    fn the_positions_are_named_as_the_style_sheet_names_them() {
        for position in Position::ALL {
            assert_eq!(
                serde_json::to_string(&position).unwrap(),
                format!("\"{}\"", position.name())
            );
        }
        assert!(Position::BottomCenter.at_bottom());
        assert!(!Position::TopLeft.at_bottom() && !Position::MiddleRight.at_bottom());
    }

    #[test]
    fn a_stack_shows_one_notification_at_least() {
        assert_eq!(Notifications::<()>::new().max(0).max, 1);
    }

    #[test]
    fn a_notification_is_written_with_its_texts_as_text() {
        let texts = Texts {
            close: "Close \"x\"".into(),
            label: "Notifications".into(),
            titles: ["Success".into(), "Information".into(), "Warning".into(), "Error".into()],
        };
        let mut out = HtmlWriter::new();
        let notification = Written {
            level: Level::Error,
            kind: None,
            id: Some("bails-n~1-1"),
            title: "<i>Error</i>",
            body: Text::Plain("<script>alert(1)</script>"),
            timeout: 0,
            closable: true,
            position: None,
        };
        write_notification(&mut out, &Look::ANTILIA, &texts, &Closing::Submit, &notification);
        let html = out.into_string();
        assert!(
            html.starts_with(
                "<div class=\"antilia-notification antilia-notification-error\" id=\"bails-n~1-1\" role=\"alert\" \
                 aria-atomic=\"true\" aria-labelledby=\"bails-n~1-1-title\" data-type=\"error\" data-timeout=\"0\">"
            ),
            "{html}"
        );
        assert!(html.contains(">&lt;i&gt;Error&lt;/i&gt;</span>"), "{html}");
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"), "{html}");
        assert!(!html.contains("<script>") && !html.contains("<i>"), "{html}");
        assert!(
            html.contains(
                "<button type=\"submit\" class=\"antilia-notification-close\" title=\"Close &quot;x&quot;\" \
                 aria-label=\"Close &quot;x&quot;\">\u{d7}</button>"
            ),
            "{html}"
        );
        assert!(
            html.ends_with("<div class=\"antilia-notification-countdown\" hidden></div></div>"),
            "{html}"
        );

        let mut out = HtmlWriter::new();
        let template = Written {
            id: None,
            ..notification
        };
        write_notification(&mut out, &Look::BOOTSTRAP, &texts, &Closing::Button, &template);
        let html = out.into_string();
        assert!(
            html.starts_with(
                "<div class=\"antilia-notification alert antilia-notification-error alert-danger\" role=\"alert\""
            ),
            "{html}"
        );
        assert!(
            html.contains("class=\"antilia-notification-close btn-close\""),
            "{html}"
        );
        assert!(html.contains("<button type=\"button\""), "{html}");
        assert!(
            !html.contains(" id="),
            "a template's copies get their ids from the module: {html}"
        );
    }

    #[test]
    fn a_notification_of_a_kind_takes_its_class_and_icon_and_one_of_markup_its_markup() {
        let texts = Texts {
            close: "Close".into(),
            label: "Notifications".into(),
            titles: ["Success".into(), "Information".into(), "Warning".into(), "Error".into()],
        };
        let note = Kind::new("note", "Note").icon("M9 21h6");
        let html = TrustedHtml::trust("Press <kbd>Escape</kbd>.");
        let notification = Written {
            level: Level::Warning,
            kind: Some(&note),
            id: Some("n~1-1"),
            title: "Note <1>",
            body: Text::Markup(&html),
            timeout: 5000,
            closable: true,
            position: None,
        };
        let mut out = HtmlWriter::new();
        write_notification(&mut out, &Look::BOOTSTRAP, &texts, &Closing::Submit, &notification);
        let html = out.into_string();
        assert!(
            html.starts_with(
                "<div class=\"antilia-notification alert antilia-notification-note\" id=\"n~1-1\" role=\"alert\" \
                 aria-atomic=\"true\" aria-labelledby=\"n~1-1-title\" data-type=\"note\" data-timeout=\"5000\">"
            ),
            "{html}"
        );
        assert!(html.contains("<path d=\"M9 21h6\"></path>"), "{html}");
        assert!(html.contains(">Note &lt;1&gt;</span>"), "{html}");
        assert!(html.contains(">Press <kbd>Escape</kbd>.</div>"), "{html}");

        let plain = Kind::new("plain", "Plain");
        let mut out = HtmlWriter::new();
        let template = Written {
            level: Level::Info,
            kind: Some(&plain),
            id: None,
            title: "Plain",
            body: Text::Plain(""),
            timeout: 5000,
            closable: true,
            position: None,
        };
        write_notification(&mut out, &Look::ANTILIA, &texts, &Closing::Button, &template);
        let html = out.into_string();
        assert!(
            html.contains(&format!("<path d=\"{}\"></path>", icon(Level::Info))),
            "{html}"
        );
        assert!(
            html.contains("<div class=\"antilia-notification-body\"></div>"),
            "{html}"
        );
    }

    #[test]
    fn a_notification_without_a_close_button_an_icon_or_its_notifications_place_is_written_so() {
        let texts = Texts {
            close: "Close".into(),
            label: "Notifications".into(),
            titles: ["Success".into(), "Information".into(), "Warning".into(), "Error".into()],
        };
        let bare = Kind::new("bare", "Bare").without_icon();
        let notification = Written {
            level: Level::Info,
            kind: Some(&bare),
            id: Some("n~1-1"),
            title: "Bare",
            body: Text::Plain("Wait."),
            timeout: 0,
            closable: false,
            position: Some(Position::MiddleLeft),
        };
        let mut out = HtmlWriter::new();
        write_notification(&mut out, &Look::ANTILIA, &texts, &Closing::Submit, &notification);
        let html = out.into_string();
        assert!(
            html.contains(
                "data-type=\"bare\" data-timeout=\"0\" data-position=\"middle-left\"><div \
                 class=\"antilia-notification-header\"><span \
                 class=\"antilia-notification-title\" id=\"n~1-1-title\">Bare</span></div><div \
                 class=\"antilia-notification-body\">Wait.</div>"
            ),
            "{html}"
        );
        assert!(!html.contains("<button") && !html.contains("<svg"), "{html}");
    }
}
