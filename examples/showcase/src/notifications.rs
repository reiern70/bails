//! The notifications, `/notifications`.

use std::time::Duration;

use antilia_widgets::rich_text::RichTextPolicy;
use antilia_widgets::{Dropdown, Notification, NotifyExt, Position};
use bails::form::Level;
use bails::{
    Args, Button, CheckBox, Component, ComponentExt, EventContext, Form, Link, Page, PageContext, Result, TextArea,
    TextField, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};

#[template("notifications.html")]
struct NotificationsView;

/// The levels, and the page's own kind, the note of the frame's notifications.
const KINDS: [&str; 5] = ["success", "error", "warning", "info", "note"];

const TIMEOUTS: [i64; 5] = [-1, 3000, 5000, 10000, 0];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Toasts {
    pub frame: Frame,
    pub kind: String,
    pub title: String,
    pub message: String,
    /// The message is HTML, cleaned before it shows.
    pub markup: bool,
    pub position: Position,
    pub timeout: i64,
    pub name: String,
}

impl Framed for Toasts {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Toasts {
    /// The notification the form says; its HTML only when `markup`, in the Ajax answer that keeps the page: the session
    /// keeps no markup over a redirect, which shows it as text (#1025).
    fn notification(&self, markup: bool) -> Notification {
        let level = match self.kind.as_str() {
            "error" => Level::Error,
            "warning" => Level::Warning,
            "info" | "note" => Level::Info,
            _ => Level::Success,
        };
        let notification = if markup && self.markup {
            let cleaned = RichTextPolicy::all()
                .images_from_other_sites(false)
                .clean(&self.message);
            Notification::markup(level, cleaned.html.trusted())
        } else {
            Notification::new(level, self.message.clone())
        };
        let notification = notification.title(self.title.clone());
        let notification = if self.kind == "note" {
            notification.kind("note")
        } else {
            notification
        };
        let notification = notification.position(self.position);
        match u64::try_from(self.timeout) {
            Ok(millis) => notification.timeout(Duration::from_millis(millis)),
            Err(_) => notification,
        }
    }
}

/// The page's parameters.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct NotificationsParams {
    /// Where the form puts its notifications, which its redirect keeps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<String>,
}

/// The notifications' page.
pub struct NotificationsPage;

impl Page for NotificationsPage {
    type Params = NotificationsParams;
    type State = Toasts;

    async fn init(params: NotificationsParams, cx: &PageContext<'_>) -> Result<Toasts> {
        Ok(Toasts {
            frame: Frame::of(cx),
            kind: KINDS[0].to_owned(),
            title: text("notifications-default-title"),
            message: text("notifications-default-message"),
            timeout: TIMEOUTS[0],
            position: Position::ALL
                .into_iter()
                .find(|position| params.position.as_deref() == Some(position.name()))
                .unwrap_or_default(),
            ..Toasts::default()
        })
    }

    fn build(toasts: &Toasts) -> Box<dyn Component<Toasts>> {
        Box::new(NotificationsView {
            layout: demo(toasts.frame.notifications, Demo::shown_by("notifications.rs")),
            show_form: Form::new(notifications_view::ShowForm {
                kind: Dropdown::new(bails::lens!(Toasts => kind), |_: &Toasts| {
                    KINDS.map(str::to_owned).to_vec()
                })
                .renderer((
                    |kind: &String| kind.clone(),
                    |kind: &String| text(&format!("notifications-type-{kind}")),
                ))
                .required(),
                title: TextField::new(bails::lens!(Toasts => title)).max_length(100),
                message: TextArea::new(bails::lens!(Toasts => message)).max_length(1000),
                markup: CheckBox::new(bails::lens!(Toasts => markup)),
                position: Dropdown::new(bails::lens!(Toasts => position), |_: &Toasts| Position::ALL.to_vec())
                    .renderer((
                        |position: &Position| position.name().to_owned(),
                        |position: &Position| text(&format!("notifications-position-{}", position.name())),
                    ))
                    .required(),
                timeout: Dropdown::new(bails::lens!(Toasts => timeout), |_: &Toasts| TIMEOUTS.to_vec())
                    .renderer((
                        |millis: &i64| millis.to_string(),
                        |millis: &i64| text(&format!("notifications-timeout-{millis}")),
                    ))
                    .required(),
                show: Button::new(show),
                show_after_redirect: Button::new(|toasts: &mut Toasts, cx: &mut EventContext<'_>| {
                    cx.notify_with(toasts.notification(false));
                    if let Err(error) = cx.redirect::<NotificationsPage>(NotificationsParams {
                        position: Some(toasts.position.name().to_owned()),
                    }) {
                        cx.fail(error);
                    }
                }),
                close_all: Link::new(|_: &mut Toasts, cx: &mut EventContext<'_>| cx.close_notifications()),
            })
            .with_markup_id(),
            save_form: Form::new(notifications_view::SaveForm {
                name: TextField::new(bails::lens!(Toasts => name))
                    .max_length(100)
                    .required()
                    .set_attribute("placeholder", |_: &Toasts| text("notifications-name")),
                save: Button::new(|toasts: &mut Toasts, cx: &mut EventContext<'_>| {
                    let args = Args::new().with("name", toasts.name.trim().to_owned());
                    cx.success(text_with("notifications-saved", &args));
                    cx.add("notifications");
                }),
            })
            .on_error(|_: &mut Toasts, cx| {
                cx.add("save_form");
                cx.add("notifications");
            }),
        })
    }
}

/// Shows the notification by Ajax in its place, beside those shown there and elsewhere (#461).
fn show(toasts: &mut Toasts, cx: &mut EventContext<'_>) {
    cx.notify_with(toasts.notification(true));
    cx.keep_page();
}
