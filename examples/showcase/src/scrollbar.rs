//! Scroll bars, `/scrollbar`: boxes scrolling vertically, horizontally and both ways in the bars of antilia-widgets,
//! next to one in the browser's own, and a box whose lines grow via Ajax, which the server scrolls to the first of the
//! lines added, to its top, its bottom, a position and a line.

use antilia_widgets::{ScrollTo, Scrollbar, ScrollbarAxis, scroll};
use bails::{
    Args, Component, ComponentExt, Container, EventContext, Handle, Label, Link, ListView, Page, PageContext, Result,
    template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text_with};

const GROWING: Handle = Handle::new();
const ADD_LINES: Handle = Handle::new();

#[template("scrollbar.html")]
struct ScrollbarView;

/// The lines the growing box starts with.
pub const FIRST_LINES: u32 = 20;

/// The lines added to the growing box at a time.
pub const MORE_LINES: u32 = 20;

/// The most lines the growing box takes.
pub const MOST_LINES: u32 = 200;

/// The pixels from the top the growing box scrolls to.
pub const POSITION: u32 = 100;

/// The line the growing box scrolls to.
pub const LINE: u32 = 10;

/// The page's state.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Scrollbars {
    /// The frame's.
    pub frame: Frame,
    /// The lines of the growing box.
    pub lines: u32,
}

impl Framed for Scrollbars {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The lines numbered 1 to `count`.
fn numbers(count: u32) -> Vec<u32> {
    (1..=count).collect()
}

/// Line `number` of a box that scrolls, long enough to wrap.
fn long_line(number: u32) -> impl Component<Scrollbars> {
    Label::new(move |_: &Scrollbars| text_with("scrollbar-long-line", &Args::new().with("number", number)))
}

/// The selector of line `number` of the growing box, relative to it.
fn line(number: u32) -> ScrollTo {
    ScrollTo::Element(format!(":scope > p:nth-child({number})").into())
}

/// Scrolls the growing box smoothly as `to` says.
fn scrolled(cx: &mut EventContext<'_>, to: ScrollTo) {
    if let Err(error) = scroll(cx, &GROWING, to, true) {
        cx.fail(error);
    }
}

/// The page.
pub struct ScrollbarPage;

impl Page for ScrollbarPage {
    type Params = ();
    type State = Scrollbars;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Scrollbars> {
        Ok(Scrollbars {
            frame: Frame::of(cx),
            lines: FIRST_LINES,
        })
    }

    fn build(scrollbars: &Scrollbars) -> Box<dyn Component<Scrollbars>> {
        Box::new(ScrollbarView {
            layout: demo(scrollbars.frame.notifications, Demo::shown_by("scrollbar.rs")),
            native: Container::new(scrollbar_view::Native {
                lines: ListView::new(
                    |_: &Scrollbars| numbers(40),
                    |number: u32| scrollbar_view::native::Lines {
                        line: long_line(number),
                    },
                ),
            }),
            vertical: Scrollbar::new(Container::new(scrollbar_view::Vertical {
                lines: ListView::new(
                    |_: &Scrollbars| numbers(40),
                    |number: u32| scrollbar_view::vertical::Lines {
                        line: long_line(number),
                    },
                ),
            })),
            horizontal: Scrollbar::new(Container::empty()).axis(ScrollbarAxis::X),
            both: Scrollbar::new(Container::new(scrollbar_view::Both {
                lines: ListView::new(
                    |_: &Scrollbars| numbers(60),
                    |number: u32| scrollbar_view::both::Lines {
                        line: long_line(number),
                    },
                ),
            })),
            growing: Scrollbar::new(Container::new(scrollbar_view::Growing {
                lines: ListView::new(
                    |scrollbars: &Scrollbars| numbers(scrollbars.lines),
                    |number: u32| scrollbar_view::growing::Lines {
                        line: Label::new(move |_: &Scrollbars| {
                            text_with("scrollbar-line", &Args::new().with("number", number))
                        }),
                    },
                ),
            }))
            .handle(GROWING),
            add_lines: Link::new(|scrollbars: &mut Scrollbars, cx: &mut EventContext<'_>| {
                let first = scrollbars.lines + 1;
                scrollbars.lines = (scrollbars.lines + MORE_LINES).min(MOST_LINES);
                cx.add(&GROWING);
                cx.add(&ADD_LINES);
                scrolled(cx, line(first));
            })
            .enabled_when(|scrollbars: &Scrollbars| scrollbars.lines < MOST_LINES)
            .handle(ADD_LINES),
            to_top: Link::new(|_: &mut Scrollbars, cx: &mut EventContext<'_>| scrolled(cx, ScrollTo::Top)),
            to_bottom: Link::new(|_: &mut Scrollbars, cx: &mut EventContext<'_>| scrolled(cx, ScrollTo::Bottom)),
            to_position: Link::new(|_: &mut Scrollbars, cx: &mut EventContext<'_>| {
                scrolled(
                    cx,
                    ScrollTo::Position {
                        top: Some(POSITION),
                        left: None,
                    },
                );
            }),
            to_line: Link::new(|_: &mut Scrollbars, cx: &mut EventContext<'_>| scrolled(cx, line(LINE))),
        })
    }
}
