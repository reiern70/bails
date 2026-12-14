//! The progress bar, `/progress-bar`: a bar of known progress that Start advances by pushes from the server, the same
//! bar still for a figure, a finished one and one of unknown progress.

use std::time::Duration;

use antilia_widgets::{ProgressBar, ProgressOptions};
use bails::push::{Push, Pusher};
use bails::{Component, ComponentExt, EventContext, Label, Link, Page, PageContext, Result, Text, template};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo};

#[template("progress_bar.html")]
struct ProgressBarView;

/// The topic the server fires at the page each time the bar is to advance.
pub const TOPIC: &str = "progress-bar-tick";

/// How long the server waits before it fires the next advance.
const TICK: Duration = Duration::from_millis(300);

/// How far the bar advances at each push.
const STEP: u32 = 3;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Progress {
    pub frame: Frame,
    /// How far the bar got, 0 to 100.
    pub progress: u32,
    /// Whether the server pushes the next advance.
    pub running: bool,
    /// The number of the run under way, which its pushes carry, so that a push of a run paused is left alone.
    pub run: u32,
}

impl Framed for Progress {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// Fires [`TOPIC`] at the event's page after [`TICK`], from a task of the runtime; without a runtime or an
/// application that pushes, nothing.
fn push_next(run: u32, cx: &EventContext<'_>) {
    let (Some(pusher), Ok(runtime)) = (cx.extension::<Pusher>().cloned(), tokio::runtime::Handle::try_current()) else {
        return;
    };
    let page = cx.page_key();
    runtime.spawn(async move {
        tokio::time::sleep(TICK).await;
        pusher.send(page, Push::new().fire(TOPIC, serde_json::Value::from(run)));
    });
}

fn percent(progress: &Progress) -> Option<f64> {
    Some(f64::from(progress.progress))
}

/// The progress bar's page.
pub struct ProgressBarPage;

impl Page for ProgressBarPage {
    type Params = ();
    type State = Progress;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Progress> {
        Ok(Progress {
            frame: Frame::of(cx),
            ..Progress::default()
        })
    }

    fn build(progress: &Progress) -> Box<dyn Component<Progress>> {
        Box::new(ProgressBarView {
            layout: demo(progress.frame.notifications, Demo::shown_by("progress_bar.rs")),
            bar: ProgressBar::of(percent)
                .with_markup_id()
                .on_push(TOPIC, |progress: &mut Progress, cx, run| {
                    if !progress.running || run.as_u64() != Some(u64::from(progress.run)) {
                        return;
                    }
                    progress.progress = (progress.progress + STEP).min(100);
                    progress.running = progress.progress < 100;
                    cx.add("bar");
                    cx.add("still");
                    if progress.running {
                        push_next(progress.run, cx);
                    } else {
                        cx.add("toggle");
                    }
                }),
            toggle: Link::new(|progress: &mut Progress, cx| {
                progress.running = !progress.running && progress.progress < 100;
                if progress.running {
                    progress.run = progress.run.wrapping_add(1);
                    push_next(progress.run, cx);
                }
                cx.add("toggle");
            })
            .with_children(progress_bar_view::Toggle {
                toggle_text: Label::new(|progress: &Progress| {
                    Text::new(if progress.running {
                        "progress-pause"
                    } else {
                        "progress-start"
                    })
                }),
            })
            .with_markup_id(),
            reset: Link::new(|progress: &mut Progress, cx| {
                progress.progress = 0;
                progress.running = false;
                cx.add("bar");
                cx.add("still");
                cx.add("toggle");
            }),
            still: ProgressBar::new(|progress: &Progress| ProgressOptions::new(percent(progress)).still())
                .with_markup_id(),
            finished: ProgressBar::of(|_: &Progress| Some(100.0)),
            unknown: ProgressBar::of(|_: &Progress| None),
        })
    }
}
