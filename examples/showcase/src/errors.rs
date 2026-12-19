//! The page of the errors, as Advanced Widgets' demo has it.

use bails::{Component, ComponentExt, Container, Error, ErrorKind, Label, Page, PageContext, Result, Text, template};
use serde::{Deserialize, Serialize};

use crate::frame::{Frame, Framed, frame};

#[template("errors.html")]
struct ErrorsView;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Failed {
    pub frame: Frame,
    /// The key of the error's title; its message's is `<key>-message`.
    pub key: String,
    pub restart: Option<String>,
    /// The error, in development alone.
    pub details: Option<String>,
}

impl Framed for Failed {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The errors the page shows.
pub const KINDS: [ErrorKind; 9] = [
    ErrorKind::NotFound,
    ErrorKind::BadRequest,
    ErrorKind::Forbidden,
    ErrorKind::Expired,
    ErrorKind::Internal,
    ErrorKind::TooLarge,
    ErrorKind::TimedOut,
    ErrorKind::Unsupported,
    ErrorKind::Unavailable,
];

/// The page of the errors, `/error`.
pub struct ErrorsPage;

impl Page for ErrorsPage {
    type Params = ();
    type State = Failed;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Failed> {
        let error = cx
            .error_page()
            .ok_or_else(|| Error::new(ErrorKind::NotFound, "no error to show"))?;
        let key = match error.kind() {
            ErrorKind::NotFound => "error-not-found",
            ErrorKind::Expired => "error-expired",
            ErrorKind::Forbidden => "error-forbidden",
            _ => "error-internal",
        };
        Ok(Failed {
            frame: Frame::of(cx),
            key: key.to_owned(),
            restart: error.restart_url().map(str::to_owned),
            details: error.details().map(str::to_owned),
        })
    }

    fn build(failed: &Failed) -> Box<dyn Component<Failed>> {
        Box::new(ErrorsView {
            layout: frame(failed.frame.notifications),
            title: Label::new(|failed: &Failed| Text::new(failed.key.clone())),
            message: Label::new(|failed: &Failed| Text::new(format!("{}-message", failed.key))),
            restart: Container::new(errors_view::Restart {
                restart_link: Container::empty()
                    .set_attribute("href", |failed: &Failed| failed.restart.clone().unwrap_or_default()),
            })
            .visible_when(|failed: &Failed| failed.restart.is_some()),
            details: Label::new(|failed: &Failed| failed.details.clone().unwrap_or_default())
                .visible_when(|failed: &Failed| failed.details.is_some()),
        })
    }
}
