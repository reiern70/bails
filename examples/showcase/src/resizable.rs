//! Resizable elements, `/resizable`: a note resized by its height, a side panel by its width and a card by both, the
//! sizes the server knows told below them.

use antilia_widgets::{Resizable, ResizableSize, ResizeAxis};
use bails::{
    Args, Component, ComponentExt, Container, EventContext, Handle, Label, Link, Page, PageContext, Result, template,
};
use serde::{Deserialize, Serialize};

use crate::Kept;
use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};

const SIZES: Handle = Handle::new();
const PLACE: Handle = Handle::new();
const TOGGLE: Handle = Handle::new();

#[template("resizable.html")]
struct ResizableView;

/// The size the card starts with.
pub const CARD: ResizableSize = ResizableSize {
    width: Some(320),
    height: Some(180),
};

/// The sizes of the note and of the side panel, kept in the session so that the page shows them again when opened anew.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct KeptSizes {
    /// The note's.
    pub note: ResizableSize,
    /// The side panel's.
    pub side: ResizableSize,
}

/// The page's state.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Resizables {
    /// The frame's.
    pub frame: Frame,
    /// The note's size.
    pub note: ResizableSize,
    /// The side panel's size.
    pub side: ResizableSize,
    /// The card's size.
    pub card: ResizableSize,
    /// Whether the card is taken away.
    pub card_away: bool,
}

impl Framed for Resizables {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Resizables {
    fn sizes(&self) -> String {
        let card = if self.card_away {
            text("resizable-away")
        } else {
            format!("{} × {}", pixels(self.card.width), pixels(self.card.height))
        };
        let args = Args::new()
            .with("note", pixels(self.note.height))
            .with("side", pixels(self.side.width))
            .with("card", card);
        text_with("resizable-sizes", &args)
    }
}

fn pixels(value: Option<u32>) -> String {
    value.map_or_else(|| text("resizable-page-size"), |value| format!("{value} px"))
}

/// Keeps the note's and the side panel's sizes in the session, and tells the sizes again.
fn kept(resizables: &mut Resizables, _size: ResizableSize, cx: &mut EventContext<'_>) {
    if let Ok(mut kept) = cx.session::<Kept>() {
        kept.sizes.note = resizables.note;
        kept.sizes.side = resizables.side;
    }
    cx.add(&SIZES);
}

/// The page.
pub struct ResizablePage;

impl Page for ResizablePage {
    type Params = ();
    type State = Resizables;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Resizables> {
        let kept = cx.session::<Kept>().map(|kept| kept.sizes).unwrap_or_default();
        Ok(Resizables {
            frame: Frame::of(cx),
            note: kept.note,
            side: kept.side,
            card: CARD,
            card_away: false,
        })
    }

    fn build(resizables: &Resizables) -> Box<dyn Component<Resizables>> {
        Box::new(ResizableView {
            layout: demo(resizables.frame.notifications, Demo::shown_by("resizable.rs")),
            note: Resizable::new(
                Container::empty(),
                ResizeAxis::Vertical,
                bails::lens!(Resizables => note),
            )
            .min_height(80)
            .max_height(480)
            .on_resize(kept),
            side: Resizable::new(
                Container::empty(),
                ResizeAxis::Horizontal,
                bails::lens!(Resizables => side),
            )
            .min_width(140)
            .max_width(520)
            .on_resize(kept),
            toggle: Link::new(|resizables: &mut Resizables, cx: &mut EventContext<'_>| {
                resizables.card_away = !resizables.card_away;
                cx.add(&PLACE);
                cx.add(&SIZES);
                cx.add(&TOGGLE);
            })
            .with_children(resizable_view::Toggle {
                away: Container::empty().visible_when(|resizables: &Resizables| !resizables.card_away),
                back: Container::empty().visible_when(|resizables: &Resizables| resizables.card_away),
            })
            .handle(TOGGLE),
            place: Container::new(resizable_view::Place {
                card: Resizable::new(
                    Container::empty().visible_when(|resizables: &Resizables| !resizables.card_away),
                    ResizeAxis::Both,
                    bails::lens!(Resizables => card),
                )
                .min_width(180)
                .min_height(100)
                .on_resize(|_: &mut Resizables, _, cx| cx.add(&SIZES)),
            })
            .handle(PLACE),
            sizes: Label::new(Resizables::sizes).handle(SIZES),
        })
    }
}
