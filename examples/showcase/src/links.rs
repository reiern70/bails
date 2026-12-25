//! The links, `/links`.

use bails::popup::{Bar, Popup};
use bails::{
    Args, Component, ComponentExt, Constant, Container, Handle, Label, Link, Page, PageContext, PageLink, Result, Text,
    current, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::{Demo, REPOSITORY};
use crate::frame::{Frame, Framed, NOTIFICATIONS, demo, text};
use crate::{Chosen, LinksWindowPage, LooksPage, LooksParams, TabsPage};

const COUNTS: Handle = Handle::new();
const GUARDED: Handle = Handle::new();
const SWITCH: Handle = Handle::new();
const CLOSINGS: Handle = Handle::new();

#[template("links.html")]
struct LinksView;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Links {
    pub frame: Frame,
    pub by_ajax: u32,
    pub by_page: u32,
    pub disabled: bool,
    pub closings: u32,
}

impl Framed for Links {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The site [`LinksPage`] sends the browser to, which the application lists.
pub const GITHUB: &str = "https://github.com";

/// The window the page opens; `links.js` subscribes to the topic of its closing.
fn window() -> Popup {
    Popup::new("links-window")
        .size(480, 320)
        .with(Bar::Resize)
        .with(Bar::Scroll)
        .publishes_closed("/links/window-closed")
}

fn looks_in_daisy_ui() -> LooksParams {
    LooksParams {
        framework: Some("daisyui".into()),
    }
}

fn months() -> Chosen {
    Chosen {
        case: Some("months_case".into()),
        ..Chosen::default()
    }
}

/// The links' page.
pub struct LinksPage;

impl Page for LinksPage {
    type Params = ();
    type State = Links;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Links> {
        Ok(Links {
            frame: Frame::of(cx),
            ..Links::default()
        })
    }

    fn build(links: &Links) -> Box<dyn Component<Links>> {
        Box::new(LinksView {
            layout: demo(links.frame.notifications, Demo::shown_by("links.rs")),
            by_ajax: Link::new(|links: &mut Links, cx| {
                links.by_ajax = links.by_ajax.saturating_add(1);
                cx.add(&COUNTS);
            }),
            by_page: Link::new(|links: &mut Links, _| {
                links.by_page = links.by_page.saturating_add(1);
            }),
            counts: Label::text("links-counts", |links: &Links| {
                Args::new().with("ajax", links.by_ajax).with("page", links.by_page)
            })
            .handle(COUNTS),
            to_looks: Container::empty().set_attribute("href", |_: &Links| {
                current::request().and_then(|request| request.url_of::<LooksPage>(&looks_in_daisy_ui()).ok())
            }),
            looks_url: Label::new(|_: &Links| {
                current::request()
                    .and_then(|request| request.url_of::<LooksPage>(&looks_in_daisy_ui()).ok())
                    .unwrap_or_default()
            }),
            to_tabs: Link::new(|_: &mut Links, cx| {
                if cx.redirect::<TabsPage>(months()).is_err() {
                    cx.error(text("links-failed"));
                }
            }),
            repository: Container::empty().set_attribute("href", Constant(REPOSITORY)),
            through_server: Link::new(|_: &mut Links, cx| {
                if cx.redirect_to_site(REPOSITORY).is_err() {
                    cx.error(text("links-failed"));
                }
            }),
            elsewhere: Link::new(|_: &mut Links, cx| {
                if cx.redirect_to_site("https://example.com/").is_err() {
                    cx.error(text("links-refused"));
                    cx.add(&NOTIFICATIONS);
                }
            }),
            guarded: Link::new(|_: &mut Links, cx| {
                cx.success(text("links-guarded-clicked"));
                cx.add(&NOTIFICATIONS);
            })
            .enabled_when(|links: &Links| !links.disabled)
            .handle(GUARDED),
            switch: Link::new(|links: &mut Links, cx| {
                links.disabled = !links.disabled;
                cx.add(&GUARDED);
                cx.add(&SWITCH);
            })
            .with_children(links_view::Switch {
                switch_text: Label::new(|links: &Links| {
                    Text::new(if links.disabled {
                        "links-enable"
                    } else {
                        "links-disable"
                    })
                }),
            })
            .handle(SWITCH),
            open_window: PageLink::to::<LinksWindowPage>(Constant(())).opens_popup(window()),
            closings: Label::text("links-closings", |links: &Links| {
                Args::new().with("closings", links.closings)
            })
            .on("window-closed", |links: &mut Links, cx| {
                links.closings = links.closings.saturating_add(1);
                cx.add(&CLOSINGS);
            })
            .handle(CLOSINGS),
        })
    }
}
