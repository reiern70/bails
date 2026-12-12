//! Split Panel, `/split-panel`: an editor's layout, the files beside an editor above its console, the files' divider
//! kept in the session and the editor's in the page's state, told below them; and a panel whose orientation, divider
//! and buttons are switched by Ajax.

use antilia_widgets::{SplitOrientation, SplitPane, SplitPanel, SplitSize, SplitState};
use bails::{Args, Component, ComponentExt, Container, EventContext, Label, Link, Page, PageContext, Result, template};
use serde::{Deserialize, Serialize};

use crate::Kept;
use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};

#[template("split_panel.html")]
struct SplitPanelView;

/// Where the files' divider starts, and how far it goes.
pub const FILES_POSITION: SplitSize = SplitSize::Pixels(220);
pub const FILES_MIN: SplitSize = SplitSize::Pixels(140);
pub const FILES_MAX: SplitSize = SplitSize::Percent(50.0);

/// Where the editor's divider starts, and how far it goes.
pub const EDITOR_POSITION: SplitSize = SplitSize::Percent(65.0);
pub const EDITOR_MIN: SplitSize = SplitSize::Percent(20.0);
pub const CONSOLE_MIN: SplitSize = SplitSize::Pixels(60);

/// The width below which the files go above the editor.
pub const STACK_BELOW: u32 = 600;

/// What the editor shows: how the layout above is made.
const CODE: &str = r#"SplitPanel::new(lens!(Layout => files))
    .position(SplitSize::Pixels(220))
    .min(SplitSize::Pixels(140))
    .max(SplitSize::Percent(50.0))
    .collapsible(true)
    .on_split(|layout: &mut Layout, _, cx| cx.add("sizes"))
    .with_children(Layout {
        first: files,
        second: SplitPanel::new(lens!(Layout => editor))
            .orientation(SplitOrientation::Vertical)
            .position(SplitSize::Percent(65.0))
            .min_second(SplitSize::Pixels(60))
            .collapsible(true)
            .with_children(Editor { first: editor, second: console }),
    })"#;

/// What the console shows.
const CONSOLE: &str = "   Compiling showcase v0.1.0\n    Finished `dev` profile in 4.21s\n     Running 120 tests\ntest result: ok. 120 passed; 0 failed";

/// The page's state.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Splits {
    /// The frame's.
    pub frame: Frame,
    /// The files' split panel, kept in the session too.
    pub files: SplitState,
    /// The editor's split panel.
    pub editor: SplitState,
    /// The settings' split panel.
    pub settings: SplitState,
    /// Whether the settings' panes are one above the other.
    pub vertical: bool,
    /// Whether the settings' divider moves.
    pub fixed: bool,
    /// Whether the settings' divider has buttons.
    pub collapsible: bool,
}

impl Framed for Splits {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The size of a first pane in words: in its unit, none or all of it.
fn described(state: SplitState, initial: SplitSize) -> String {
    match state.collapsed {
        Some(SplitPane::First) => text("split-none"),
        Some(SplitPane::Second) => text("split-all"),
        None => state.position.unwrap_or(initial).to_string(),
    }
}

impl Splits {
    fn sizes(&self) -> String {
        let args = Args::new()
            .with("files", described(self.files, FILES_POSITION))
            .with("editor", described(self.editor, EDITOR_POSITION));
        text_with("split-sizes", &args)
    }
}

fn told(_: &mut Splits, _: SplitState, cx: &mut EventContext<'_>) {
    cx.add("sizes");
}

fn pressed(on: bool) -> &'static str {
    if on { "true" } else { "false" }
}

/// A button switching what `flag` reaches in the state, and the settings' panel with it.
fn switch(
    flag: fn(&mut Splits) -> &mut bool,
    on: fn(&Splits) -> bool,
) -> impl Component<Splits> + bails::WithChildren<Children = ()> {
    Link::new(move |splits: &mut Splits, cx| {
        let value = flag(splits);
        *value = !*value;
        cx.add("settings");
        cx.add("switches");
    })
    .set_attribute("aria-pressed", move |splits: &Splits| pressed(on(splits)))
}

/// The page.
pub struct SplitPanelPage;

impl Page for SplitPanelPage {
    type Params = ();
    type State = Splits;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Splits> {
        let files = cx.session::<Kept>().map(|kept| kept.files_split).unwrap_or_default();
        Ok(Splits {
            frame: Frame::of(cx),
            files,
            collapsible: true,
            ..Splits::default()
        })
    }

    fn build(splits: &Splits) -> Box<dyn Component<Splits>> {
        Box::new(SplitPanelView {
            layout: demo(splits.frame.notifications, Demo::shown_by("split_panel.rs")),
            files_split: SplitPanel::new(bails::lens!(Splits => files))
                .position(FILES_POSITION)
                .min(FILES_MIN)
                .max(FILES_MAX)
                .collapsible(true)
                .stack_below(STACK_BELOW)
                .on_split(|splits: &mut Splits, state, cx| {
                    if let Ok(mut kept) = cx.session::<Kept>() {
                        kept.files_split = state;
                    }
                    told(splits, state, cx);
                })
                .with_children(split_panel_view::FilesSplit {
                    first: Container::empty(),
                    second: SplitPanel::new(bails::lens!(Splits => editor))
                        .orientation(SplitOrientation::Vertical)
                        .position(EDITOR_POSITION)
                        .min(EDITOR_MIN)
                        .min_second(CONSOLE_MIN)
                        .collapsible(true)
                        .on_split(told)
                        .with_children(split_panel_view::files_split::Second {
                            first: Container::new(split_panel_view::files_split::second::First {
                                code: Label::new(|_: &Splits| CODE.to_owned()),
                            }),
                            second: Container::new(split_panel_view::files_split::second::Second {
                                output: Label::new(|_: &Splits| CONSOLE.to_owned()),
                            }),
                        }),
                }),
            sizes: Label::new(Splits::sizes).with_markup_id(),
            switches: Container::new(split_panel_view::Switches {
                vertical: switch(|splits| &mut splits.vertical, |splits| splits.vertical),
                moves: switch(|splits| &mut splits.fixed, |splits| !splits.fixed),
                buttons: switch(|splits| &mut splits.collapsible, |splits| splits.collapsible),
            })
            .with_markup_id(),
            settings: SplitPanel::new(bails::lens!(Splits => settings))
                .orientation(if splits.vertical {
                    SplitOrientation::Vertical
                } else {
                    SplitOrientation::Horizontal
                })
                .resizable(!splits.fixed)
                .collapsible(splits.collapsible)
                .min(SplitSize::Percent(15.0))
                .min_second(SplitSize::Percent(15.0))
                .with_children(split_panel_view::Settings {
                    first: Container::empty(),
                    second: Container::empty(),
                }),
        })
    }
}
