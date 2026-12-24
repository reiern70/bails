//! The progress bar, `/progress-bar`: a bar of known progress that Start advances by an Ajax timer, the same bar
//! still for a figure, a finished one and one of unknown progress.

use std::time::Duration;

use antilia_widgets::{ProgressBar, ProgressOptions};
use bails::ajax::Timer;
use bails::{Component, ComponentExt, Handle, Label, Link, Page, PageContext, Result, Text, template};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo};

const BAR: Handle = Handle::new();
const STILL: Handle = Handle::new();
const TOGGLE: Handle = Handle::new();

#[template("progress_bar.html")]
struct ProgressBarView;

/// How often the bar advances.
const TICK: Duration = Duration::from_millis(300);

/// How far the bar advances at each tick.
const STEP: u32 = 3;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Progress {
    pub frame: Frame,
    /// How far the bar got, 0 to 100.
    pub progress: u32,
    /// Whether the timer advances it.
    pub running: bool,
}

impl Framed for Progress {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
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
            bar: ProgressBar::of(percent).handle(BAR).on_timer(
                Timer::every(TICK).when(|progress: &Progress| progress.running),
                |progress: &mut Progress, cx| {
                    progress.progress = (progress.progress + STEP).min(100);
                    progress.running = progress.progress < 100;
                    cx.add(&BAR);
                    cx.add(&STILL);
                    if !progress.running {
                        cx.add(&TOGGLE);
                    }
                },
            ),
            toggle: Link::new(|progress: &mut Progress, cx| {
                progress.running = !progress.running && progress.progress < 100;
                cx.add(&BAR);
                cx.add(&TOGGLE);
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
            .handle(TOGGLE),
            reset: Link::new(|progress: &mut Progress, cx| {
                progress.progress = 0;
                progress.running = false;
                cx.add(&BAR);
                cx.add(&STILL);
                cx.add(&TOGGLE);
            }),
            still: ProgressBar::new(|progress: &Progress| ProgressOptions::new(percent(progress)).still())
                .handle(STILL),
            finished: ProgressBar::of(|_: &Progress| Some(100.0)),
            unknown: ProgressBar::of(|_: &Progress| None),
        })
    }
}
