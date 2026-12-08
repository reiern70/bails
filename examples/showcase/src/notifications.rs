//! The notifications, `/notifications`.

use std::time::Duration;

use antilia_widgets::{Dropdown, Notification, NotifyExt, Position};
use bails::form::Level;
use bails::{
    Args, Button, Component, ComponentExt, EventContext, Form, Page, PageContext, Result, TextArea, TextField, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};

#[template("notifications.html")]
struct NotificationsView;

const KINDS: [&str; 4] = ["success", "error", "warning", "info"];

const POSITIONS: [Position; 6] = [
    Position::TopLeft,
    Position::TopCenter,
    Position::TopRight,
    Position::BottomLeft,
    Position::BottomCenter,
    Position::BottomRight,
];

const TIMEOUTS: [i64; 5] = [-1, 3000, 5000, 10000, 0];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Toasts {
    pub frame: Frame,
    pub kind: String,
    pub title: String,
    pub message: String,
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
    fn notification(&self) -> Notification {
        let level = match self.kind.as_str() {
            "error" => Level::Error,
            "warning" => Level::Warning,
            "info" => Level::Info,
            _ => Level::Success,
        };
        let notification = Notification::new(level, self.message.clone()).title(self.title.clone());
        match u64::try_from(self.timeout) {
            Ok(millis) => notification.timeout(Duration::from_millis(millis)),
            Err(_) => notification,
        }
    }
}

/// The notifications' page.
pub struct NotificationsPage;

impl Page for NotificationsPage {
    type Params = ();
    type State = Toasts;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Toasts> {
        Ok(Toasts {
            frame: Frame::of(cx),
            kind: KINDS[0].to_owned(),
            title: text("notifications-default-title"),
            message: text("notifications-default-message"),
            timeout: TIMEOUTS[0],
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
                position: Dropdown::new(bails::lens!(Toasts => position), |_: &Toasts| POSITIONS.to_vec())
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
                    cx.notify_with(toasts.notification());
                    if let Err(error) = cx.redirect::<NotificationsPage>(()) {
                        cx.fail(error);
                    }
                }),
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

/// Shows the notification by Ajax; the page loads anew in its position when that changed (#461).
fn show(toasts: &mut Toasts, cx: &mut EventContext<'_>) {
    cx.notify_with(toasts.notification());
    if toasts.frame.notifications != toasts.position {
        toasts.frame.notifications = toasts.position;
        cx.add("");
    }
}
