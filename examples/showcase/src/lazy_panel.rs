//! The lazy load panels, `/lazy-panel` (#796).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use antilia_widgets::Tabs;
use antilia_widgets::lazy_panel::themed;
use antilia_widgets::tabs::Loading;
use bails::load::{Load, Loader};
use bails::{
    Args, Component, ComponentExt, Container, Error, ErrorKind, Handle, Label, LazyPanel, Link, Page, PageContext,
    Result, Spinner, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};

const REPORT: Handle = Handle::new();

/// How long the report's figures take to load.
const REPORT_DELAY: Duration = Duration::from_secs(4);

/// How long the archive takes to fail.
const ARCHIVE_DELAY: Duration = Duration::from_secs(3);

/// How long the history takes to load.
const HISTORY_DELAY: Duration = Duration::from_secs(3);

#[template("lazy_panel.html")]
struct LazyPanelView;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LazyDemo {
    pub frame: Frame,
    pub tab: String,
}

impl Framed for LazyDemo {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The time of day, in UTC.
fn clock() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    format!(
        "{:02}:{:02}:{:02} UTC",
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// The report's figures, which take [`REPORT_DELAY`] to load.
#[derive(Clone)]
struct Sales;

/// What [`Sales`] loads.
struct Figures {
    orders: u32,
    at: String,
}

impl Loader<LazyDemo> for Sales {
    type Key = ();
    type Value = Figures;

    fn key(&self, _demo: &LazyDemo) {}

    async fn load(&self, _key: &(), _cx: &PageContext<'_>) -> Result<Figures> {
        tokio::time::sleep(REPORT_DELAY).await;
        Ok(Figures {
            orders: 1_284,
            at: clock(),
        })
    }
}

/// The archive, whose service is always down.
#[derive(Clone)]
struct Archive;

impl Loader<LazyDemo> for Archive {
    type Key = ();
    type Value = String;

    fn key(&self, _demo: &LazyDemo) {}

    async fn load(&self, _key: &(), _cx: &PageContext<'_>) -> Result<String> {
        tokio::time::sleep(ARCHIVE_DELAY).await;
        Err(Error::new(
            ErrorKind::Unavailable,
            "the archive of the showcase is always down",
        ))
    }
}

/// The history of the tab, which takes [`HISTORY_DELAY`] to load.
#[derive(Clone)]
struct History;

impl Loader<LazyDemo> for History {
    type Key = ();
    type Value = String;

    fn key(&self, _demo: &LazyDemo) {}

    async fn load(&self, _key: &(), _cx: &PageContext<'_>) -> Result<String> {
        tokio::time::sleep(HISTORY_DELAY).await;
        Ok(clock())
    }
}

/// The tab chosen, kept in the page's address.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LazyParams {
    pub tab: Option<String>,
}

/// The lazy load panels' page.
pub struct LazyPanelPage;

impl Page for LazyPanelPage {
    type Params = LazyParams;
    type State = LazyDemo;

    async fn init(params: LazyParams, cx: &PageContext<'_>) -> Result<LazyDemo> {
        Ok(LazyDemo {
            frame: Frame::of(cx),
            tab: params.tab.unwrap_or_default(),
        })
    }

    fn params(state: &LazyDemo) -> Option<LazyParams> {
        Some(LazyParams {
            tab: Some(state.tab.clone()).filter(|tab| !tab.is_empty()),
        })
    }

    fn build(state: &LazyDemo) -> Box<dyn Component<LazyDemo>> {
        Box::new(LazyPanelView {
            layout: demo(state.frame.notifications, Demo::shown_by("lazy_panel.rs")),
            report: themed(LazyPanel::new(
                Label::new(Load::new(Sales, |figures: &Figures| {
                    text_with(
                        "lazy-report-loaded",
                        &Args::new()
                            .with("orders", figures.orders)
                            .with("time", figures.at.clone()),
                    )
                }))
                .loads(Sales),
            ))
            .loading_text(text("lazy-report-loading"))
            .failure_text(text("lazy-failure"))
            .retry_text(text("lazy-retry"))
            .handle(REPORT),
            again: Link::new(|_: &mut LazyDemo, cx| cx.add(&REPORT)),
            archive: themed(LazyPanel::new(
                Label::new(Load::new(Archive, String::clone)).loads(Archive),
            ))
            .spinner(Spinner::Dots)
            .loading_text(text("lazy-archive-loading"))
            .failure_text(text("lazy-archive-failure"))
            .retry_text(text("lazy-retry")),
            tabs: Tabs::new("tab", bails::lens!(LazyDemo => tab))
                .loading("history", Loading::EachTime)
                .title(|_: &LazyDemo, key| Some(text(&format!("lazy-tab-{key}"))))
                .with_children(lazy_panel_view::Tabs {
                    today: Container::empty(),
                    history: Container::new(lazy_panel_view::tabs::History {
                        loaded: themed(LazyPanel::new(
                            Label::new(Load::new(History, |at: &String| {
                                text_with("lazy-history-loaded", &Args::new().with("time", at.clone()))
                            }))
                            .loads(History),
                        ))
                        .spinner(Spinner::Bar)
                        .loading_text(text("lazy-history-loading"))
                        .failure_text(text("lazy-failure"))
                        .retry_text(text("lazy-retry")),
                    }),
                }),
        })
    }
}
