//! The popup window the links' page opens, `/links/window`.

use bails::{Component, Constant, Page, PageContext, PageLink, Result, template};
use serde::{Deserialize, Serialize};

use crate::LinksPage;
use crate::frame::{Appearance, Frame, Framed};

#[template("links_window.html")]
struct LinksWindowView;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LinksWindow {
    pub frame: Frame,
}

impl Framed for LinksWindow {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The popup window's page.
pub struct LinksWindowPage;

impl Page for LinksWindowPage {
    type Params = ();
    type State = LinksWindow;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<LinksWindow> {
        Ok(LinksWindow { frame: Frame::of(cx) })
    }

    fn build(_window: &LinksWindow) -> Box<dyn Component<LinksWindow>> {
        Box::new(LinksWindowView {
            appearance: Appearance,
            close: PageLink::to::<LinksPage>(Constant(())).closes_popup(),
        })
    }
}
