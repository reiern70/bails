//! The page a session that ended on its own goes to, as Advanced Widgets' demo has it.

use bails::{Component, Markup, Page, PageContext, RenderContext, Result, template};
use serde::{Deserialize, Serialize};

use crate::frame::{Frame, Framed, frame};

#[template("logged_out.html")]
struct LoggedOutView;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LoggedOut {
    pub frame: Frame,
}

impl Framed for LoggedOut {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The page of a session that ended, `/logged-out`.
pub struct LoggedOutPage;

impl Page for LoggedOutPage {
    type Params = ();
    type State = LoggedOut;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<LoggedOut> {
        Ok(LoggedOut { frame: Frame::of(cx) })
    }

    fn build(state: &LoggedOut) -> Box<dyn Component<LoggedOut>> {
        Box::new(LoggedOutView {
            layout: frame(state.frame.notifications),
            unguarded: Unguarded,
        })
    }
}

/// Switches the page's session guard off, and shows nothing.
struct Unguarded;

impl<S> Component<S> for Unguarded {
    fn render(&self, _markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.session_guard_off();
        Ok(())
    }
}
