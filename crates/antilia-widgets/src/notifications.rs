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
//!   to the next page it shows (`EventContext::call_on_next_page`): the Ajax answer that keeps the page shows it, and
//!   so does the page the browser loads, after a redirect to another page or a post/redirect/get, kept in the session
//!   until then. It needs the client: the browser shows it from the component's templates. Rendering those on the
//!   server too, without JavaScript, waits for messages that follow the browser (#278).
//! - A push (#13) whose handler calls `cx.notify` shows one in the pages it reaches.
//!
//! # In the browser
//!
//! The component's element holds a stack the client's updates leave alone (`data-bails-widget`), where the
//! notifications the user sees stay while the page is updated; the stack of the notifications of the render; a
//! `<template>` of a notification of each level; and a form for a browser without JavaScript. The module of Advanced
//! Widgets' `@antilia/rendered`, `modules/notifications.js` with Bails' adapter, moves the new notifications into the
//! first stack, closes each after its time, when its button or Escape closes it, or when the stack has too many, waits
//! while the pointer is over a notification or the focus is in it, moves the focus on from one that goes, and shows
//! those of `cx.notify` from the templates, with their texts set as text. It writes no markup of its own and runs under
//! the page's Content Security Policy (#183).
//!
//! Without JavaScript, the page shows the notifications of the render, and their buttons post the form: the page's
//! next version, which the browser loads, shows none of them, as the messages of an event are shown once.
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

use bails::form::{Level, Message};
use bails::html::HtmlWriter;
use bails::{
    Child, Component, ComponentPath, Error, ErrorKind, EventContext, Form, Head, Markup, Model, RenderContext, Result,
    Template,
};
use serde::{Deserialize, Serialize};

use crate::assets;
use crate::look::{Look, Part, WidgetLook};
use crate::modules;

/// Where notifications are stacked: a corner of the browser window, or the middle of its top or bottom edge.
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
    /// The bottom left corner.
    BottomLeft,
    /// The middle of the bottom edge.
    BottomCenter,
    /// The bottom right corner.
    BottomRight,
}

impl Position {
    /// The position's name, in the class of its stack: `top-right`, `bottom-center`.
    pub fn name(self) -> &'static str {
        match self {
            Position::TopLeft => "top-left",
            Position::TopCenter => "top-center",
            Position::TopRight => "top-right",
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

/// A notification to show: its level, its text, and optionally its title and how long it stays.
///
/// ```
/// use std::time::Duration;
///
/// use bails::form::Level;
/// use antilia_widgets::Notification;
///
/// let saved = Notification::new(Level::Success, "The order was saved.")
///     .title("Saved")
///     .timeout(Duration::from_secs(10));
/// # let _ = saved;
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notification {
    /// The level's name: `success`, `error`, `warning`, `info`.
    #[serde(rename = "type")]
    kind: String,
    /// The title, in the header; the level's when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    /// The text, as text, never as markup.
    body: String,
    /// How long it stays, in milliseconds; 0 until the user closes it. The [`Notifications`]' when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    timeout: Option<u64>,
}

impl Notification {
    /// A notification of `level` that says `text`.
    pub fn new(level: Level, text: impl Into<String>) -> Self {
        Self {
            kind: level.name().to_owned(),
            title: None,
            body: text.into(),
            timeout: None,
        }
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
}

/// Sends notifications from a handler: what [`EventContext`] gets from this crate.
pub trait NotifyExt {
    /// Shows a notification of `level` that says `text`, titled by its level, in the next page the browser shows:
    /// see [the module](self).
    fn notify(&mut self, level: Level, text: impl Into<String>);

    /// Shows `notification` in the next page the browser shows.
    fn notify_with(&mut self, notification: Notification);
}

impl NotifyExt for EventContext<'_> {
    fn notify(&mut self, level: Level, text: impl Into<String>) {
        self.notify_with(Notification::new(level, text));
    }

    fn notify_with(&mut self, notification: Notification) {
        let notification = serde_json::to_value(notification).expect("a notification is JSON");
        self.call_on_next_page(SHOW, vec![notification]);
    }
}

/// The function of the widgets' module that shows a notification a call sends.
pub(crate) const SHOW: &str = "antilia.notifications.show";

/// The attribute of the component's element, whose value is where its notifications stack, which the module starts.
const HOST: &str = "data-antilia-notifications";

/// The attribute of the stack the client's updates leave alone, where the module puts the notifications it shows.
const LIVE: &str = "data-antilia-notifications-live";

/// The attribute of the stack of the notifications of a render.
const INCOMING: &str = "data-antilia-notifications-incoming";

/// The attribute of the template of a notification, whose value is its level.
const TEMPLATE: &str = "data-antilia-notification";

/// The id of the form a close button posts without JavaScript, the component's child.
const DISMISS: &str = "dismiss";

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

#[bails::template("notifications.html")]
struct NotificationsView;

/// The markup of the form a close button posts without JavaScript.
fn dismiss_markup() -> &'static Markup {
    NotificationsView::<()>::markup()
        .find(DISMISS)
        .expect("notifications.html has the form")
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
    look: Arc<WidgetLook<S>>,
}

/// The feedback messages the notifications show.
#[derive(Clone, Debug)]
enum Feedback {
    /// All of the page's.
    All,
    /// Those of the component at the path, from the component's parent, and of every component in it.
    Within(String),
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
    /// a [`FeedbackPanel`](bails::FeedbackPanel).
    pub fn feedback(mut self) -> Self {
        self.feedback = Some(Feedback::All);
        self
    }

    /// The same, showing as notifications the feedback messages of the component at `path`, from the component's
    /// parent, and of every component in it, as [`FeedbackPanel::within`](bails::FeedbackPanel::within) does:
    /// `feedback_within("form")`.
    pub fn feedback_within(mut self, path: impl Into<String>) -> Self {
        self.feedback = Some(Feedback::Within(path.into()));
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
        let messages = cx.feedback().messages();
        Ok(match &self.feedback {
            None => Vec::new(),
            Some(Feedback::All) => messages.to_vec(),
            Some(Feedback::Within(relative)) => {
                let mut target = cx.path().parent().unwrap_or_default();
                for segment in relative
                    .split(ComponentPath::SEPARATOR)
                    .filter(|_| !relative.is_empty())
                {
                    target.push(segment).map_err(|error| {
                        Error::new(
                            ErrorKind::Internal,
                            format!(
                                "the Notifications at {} show the feedback within `{relative}`, which is no path: \
                                 {error}",
                                markup.location()
                            ),
                        )
                    })?;
                }
                messages
                    .iter()
                    .filter(|message| message.path().is_within(&target))
                    .cloned()
                    .collect()
            }
        })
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

/// A notification as the server writes it.
struct Written<'a> {
    level: Level,
    /// Its id, and its title's, `<id>-title`; none in a template, whose copies the module names.
    id: Option<&'a str>,
    title: &'a str,
    body: &'a str,
    /// How long it stays, in milliseconds; 0 until the user closes it.
    timeout: u64,
}

/// How the close buttons of the notifications written post, without JavaScript.
enum Closing {
    /// They submit the form they are in, the component's own.
    Submit,
    /// They submit the `<form>` around the component's, which is inside another (#142), to the component's.
    SubmitTo(String),
    /// They are no submit buttons: in a template, whose copies only the module shows.
    Button,
}

/// Writes `notification` in the markup Advanced Widgets' style sheet draws, its parts with the classes of `look`.
fn write_notification(out: &mut HtmlWriter, look: &Look, texts: &Texts, closing: &Closing, notification: &Written<'_>) {
    let level = notification.level;
    out.markup("<div");
    out.attribute("class", &look.classes(&[Part::NOTIFICATION, level_part(level)]));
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
    out.attribute("data-type", level.name());
    out.attribute("data-timeout", &notification.timeout.to_string());
    out.markup("><div");
    out.attribute("class", &look.classes(&[Part::NOTIFICATION_HEADER]));
    out.markup("><svg");
    out.attribute("class", &look.classes(&[Part::NOTIFICATION_ICON]));
    out.markup(" viewBox=\"0 0 24 24\" aria-hidden=\"true\" focusable=\"false\"><path");
    out.attribute("d", icon(level));
    out.markup("></path></svg><span");
    out.attribute("class", &look.classes(&[Part::NOTIFICATION_TITLE]));
    if let Some(id) = notification.id {
        out.attribute("id", &format!("{id}-title"));
    }
    out.markup(">");
    out.text(notification.title);
    out.markup("</span><button");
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
    out.markup(">\u{d7}</button></div>");
    // A template has its body, which the module fills or takes away; a notification without a text has none.
    if !notification.body.is_empty() || notification.id.is_none() {
        out.markup("<div");
        out.attribute("class", &look.classes(&[Part::NOTIFICATION_BODY]));
        out.markup(">");
        out.text(notification.body);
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
        let look = self.look.get(state, cx);
        let texts = Texts::read(cx);
        let messages = self.messages(cx, markup)?;
        // The newest, as many as a stack shows, the newest first at the top and last at the bottom.
        let max = usize::try_from(self.max).unwrap_or(usize::MAX);
        let mut shown: Vec<&Message> = messages.iter().rev().take(max).collect();
        if self.position.at_bottom() {
            shown.reverse();
        }
        // Ids of their own in each render, so an update adds those of a new render beside those shown already.
        let host = cx.markup_id(markup).unwrap_or_else(|| cx.path().markup_id());
        let render = crate::version("notifications", cx.state_token().unwrap_or_default(), "");
        let incoming = Incoming {
            look,
            position: self.position,
            notifications: shown
                .iter()
                .enumerate()
                .map(|(at, message)| Shown {
                    level: message.level(),
                    id: format!("{host}~{render}-{}", at + 1),
                    body: message.text().to_owned(),
                    timeout: self.timeout_of(message.level()),
                })
                .collect(),
        };

        cx.append_attribute("class", &look.classes(&[Part::NOTIFICATIONS]), " ");
        cx.set_attribute(HOST, self.position.name());
        cx.set_attribute("data-max", &self.max.to_string());
        cx.set_attribute(
            "data-pause-on-hover",
            if self.pause_on_hover { "true" } else { "false" },
        );
        cx.open_tag(markup);
        let stack = stack_classes(&look, self.position);
        let out = cx.out();
        out.markup("<section");
        out.attribute("class", &stack);
        out.attribute("aria-label", &texts.label);
        out.markup(" aria-live=\"polite\" aria-relevant=\"additions\"");
        out.attribute(LIVE, "");
        // Updates leave it, and the notifications the module put into it, alone while it stays the same.
        out.attribute(
            bails::ajax::WIDGET_ATTRIBUTE,
            &crate::version("notifications-live", &stack, &texts.label),
        );
        out.markup("></section>");
        cx.render_child(DISMISS, &self.dismiss(incoming), dismiss_markup(), state)?;
        let out = cx.out();
        for level in LEVELS {
            out.markup("<template");
            out.attribute(TEMPLATE, level.name());
            out.markup(">");
            let template = Written {
                level,
                id: None,
                title: texts.title(level),
                body: "",
                timeout: self.timeout_of(level),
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

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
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
    id: String,
    body: String,
    timeout: u64,
}

/// The stack of the notifications of a render, the child of the component's form: the module moves them into the
/// stack updates leave alone; without JavaScript they stay in it.
#[derive(Default)]
struct Incoming {
    look: Look,
    position: Position,
    notifications: Vec<Shown>,
}

impl<S> Component<S> for Incoming {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let texts = Texts::read(cx);
        let closing = match cx.inner_form_action() {
            Some(action) => Closing::SubmitTo(action),
            None => Closing::Submit,
        };
        cx.set_attribute("class", &stack_classes(&self.look, self.position));
        cx.set_attribute("aria-label", &texts.label);
        cx.set_flag(INCOMING);
        cx.open_tag(markup);
        for shown in &self.notifications {
            let notification = Written {
                level: shown.level,
                id: Some(&shown.id),
                title: texts.title(shown.level),
                body: &shown.body,
                timeout: shown.timeout,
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
    fn a_notification_is_written_as_the_module_reads_it() {
        let saved = Notification::new(Level::Success, "Saved <b>.");
        assert_eq!(
            serde_json::to_string(&saved).unwrap(),
            r#"{"type":"success","body":"Saved <b>."}"#
        );

        let failed = Notification::new(Level::Error, "No.")
            .title("Oops")
            .timeout(Duration::from_secs(2));
        assert_eq!(
            serde_json::to_string(&failed).unwrap(),
            r#"{"type":"error","title":"Oops","body":"No.","timeout":2000}"#
        );
    }

    #[test]
    fn the_positions_are_named_as_the_style_sheet_names_them() {
        for position in [
            Position::TopLeft,
            Position::TopCenter,
            Position::TopRight,
            Position::BottomLeft,
            Position::BottomCenter,
            Position::BottomRight,
        ] {
            assert_eq!(
                serde_json::to_string(&position).unwrap(),
                format!("\"{}\"", position.name())
            );
        }
        assert!(Position::BottomCenter.at_bottom());
        assert!(!Position::TopLeft.at_bottom());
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
            id: Some("bails-n~1-1"),
            title: "<i>Error</i>",
            body: "<script>alert(1)</script>",
            timeout: 0,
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
}
