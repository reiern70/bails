//! Notifications (#63): short messages stacked in a corner of the browser window, each with an icon, a title, a text
//! and a button that closes it, which go after a while, but errors, which stay until the user closes them:
//! `@antilia/core`'s `Notifications`.
//!
//! A page shows them with a [`Notifications`] component, usually one in its layout, whose element, an empty `<div>`,
//! holds their stacks. They come three ways:
//!
//! - A handler sends one with [`NotifyExt::notify`], `cx.notify(Level::Success, "Saved.")`, which follows the browser
//!   to the next page it shows (`EventContext::call_on_next_page`): the Ajax answer that keeps the page shows it, and
//!   so does the page the browser loads, after a redirect to another page or a post/redirect/get without the client,
//!   kept in the session until then.
//! - With [`feedback`](Notifications::feedback), the page's feedback messages (#9) are shown as notifications instead
//!   of in a feedback panel, titled by their level: the messages the event before added, when the page loads, and
//!   when an Ajax answer updates the component.
//! - Once the server can push (#13), messages reach them through the host's `onMessage`.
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
//! let notifications = Notifications::new().feedback();
//! let save = Link::new(|person: &mut Person, cx| {
//!     cx.notify(Level::Success, format!("{} was saved.", person.name));
//! });
//! # let _ = (notifications, save);
//! ```

use std::time::Duration;

use bails::asset::Asset;
use bails::form::{Level, Message};
use bails::{Component, ComponentPath, Error, ErrorKind, EventContext, Head, Markup, RenderContext, Result};
use serde::{Deserialize, Serialize};

use crate::{Widget, assets};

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
    /// The level, as `@antilia/core` names its types: `success`, `error`, `warning`, `info`.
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
        self.call_on_next_page(crate::function_name::<Notifications>(SHOW), vec![notification]);
    }
}

/// The function of the browser side that shows a notification: `antilia.notifications.show`.
const SHOW: &str = "show";

/// The notifications of a page: a component whose element, an empty `<div>`, holds their stacks; see
/// [the module](self). The page has one, which shows those sent with [`NotifyExt::notify`].
#[derive(Clone, Debug)]
pub struct Notifications {
    position: Position,
    timeout: Duration,
    error_timeout: Duration,
    max: u32,
    pause_on_hover: bool,
    feedback: Option<Feedback>,
}

/// The feedback messages the notifications show.
#[derive(Clone, Debug)]
enum Feedback {
    /// All of the page's.
    All,
    /// Those of the component at the path, from the component's parent, and of every component in it.
    Within(String),
}

impl Default for Notifications {
    fn default() -> Self {
        Self::new()
    }
}

impl Notifications {
    /// Notifications at the top right, which stay 5 seconds, but errors, which stay until the user closes them, 5 at
    /// most in a stack.
    pub fn new() -> Self {
        Self {
            position: Position::TopRight,
            timeout: Duration::from_secs(5),
            error_timeout: Duration::ZERO,
            max: 5,
            pause_on_hover: true,
            feedback: None,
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

impl Widget for Notifications {
    const NAME: &'static str = "notifications";
    type Options = NotificationsOptions;

    fn script() -> &'static Asset {
        &assets::NOTIFICATIONS_JS
    }

    fn styles() -> Vec<&'static Asset> {
        vec![&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::NOTIFICATIONS_CSS]
    }
}

/// The options of [`Notifications`], as the browser side reads them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationsOptions {
    /// Where they are stacked.
    pub position: Position,
    /// How long they stay, in milliseconds; 0 until the user closes them.
    pub timeout: u64,
    /// How long errors stay, in milliseconds; 0 until the user closes them.
    pub error_timeout: u64,
    /// How many a stack shows at most.
    pub max: u32,
    /// Whether the countdown waits while the pointer is over a notification.
    pub pause_on_hover: bool,
    /// The title of the button that closes a notification.
    pub close_label: String,
    /// The name of the stacks, for screen readers.
    pub label: String,
    /// The titles of the levels, by their names, for the notifications without a title of their own.
    pub titles: Titles,
    /// The notifications to show when the element starts: the page's feedback messages.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub show: Vec<Notification>,
}

/// The titles of the levels of notifications.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Titles {
    /// Of a success.
    pub success: String,
    /// Of an error.
    pub error: String,
    /// Of a warning.
    pub warning: String,
    /// Of information.
    pub info: String,
}

/// A widget text of the notifications in the page's language, or `english` when the application has none.
fn text(cx: &RenderContext<'_>, key: &str, english: &str) -> String {
    cx.text(&format!("antilia-notifications-{key}"))
        .unwrap_or_else(|_| english.to_owned())
}

impl<S> Component<S> for Notifications {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let show: Vec<Notification> = self
            .messages(cx, markup)?
            .iter()
            .map(|message| Notification::new(message.level(), message.text()))
            .collect();
        let options = NotificationsOptions {
            position: self.position,
            timeout: millis(self.timeout),
            error_timeout: millis(self.error_timeout),
            max: self.max,
            pause_on_hover: self.pause_on_hover,
            close_label: text(cx, "close", "Close"),
            label: text(cx, "label", "Notifications"),
            titles: Titles {
                success: text(cx, "success", "Success"),
                error: text(cx, "error", "Error"),
                warning: text(cx, "warning", "Warning"),
                info: text(cx, "info", "Information"),
            },
            show,
        };
        // A version of the page with feedback to show, that of the event that made it, starts the widget anew, which
        // shows it; without, an update leaves the element and the notifications it shows as they are.
        let fresh = if options.show.is_empty() {
            String::new()
        } else {
            cx.state_token().unwrap_or_default().to_owned()
        };
        crate::mark_versioned::<Notifications>(cx, &options, &fresh)?;
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        crate::head::<Notifications>(head);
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
    fn a_notification_is_written_as_the_browser_side_reads_it() {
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
    fn the_positions_are_named_as_the_browser_side_names_them() {
        assert_eq!(
            serde_json::to_string(&[Position::TopLeft, Position::BottomCenter]).unwrap(),
            r#"["top-left","bottom-center"]"#
        );
    }

    #[test]
    fn a_stack_shows_one_notification_at_least() {
        assert_eq!(Notifications::new().max(0).max, 1);
    }
}
