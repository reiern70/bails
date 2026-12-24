//! Split Panel, `/split-panel`: an editor's layout, the files beside an editor above its console, the files' divider
//! kept in the session and the editor's in the page's state, told below them; and a panel whose orientation, divider
//! and buttons are checked by Ajax.

use antilia_widgets::{Scrollbar, SplitOrientation, SplitPane, SplitPanel, SplitSize, SplitState};
use bails::{
    Args, CheckBox, Component, ComponentExt, Container, EventContext, Form, Handle, Label, ListView, Page, PageContext,
    Result, template,
};
use serde::{Deserialize, Serialize};

use crate::Kept;
use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};

const SIZES: Handle = Handle::new();
const SETTINGS: Handle = Handle::new();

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

/// The files the first pane lists.
const FILES: [&str; 7] = [
    "Cargo.toml",
    "src/",
    "  lib.rs",
    "  split_panel.rs",
    "  split_panel.html",
    "tests/",
    "  showcase.rs",
];

/// What the editor shows: how the layout above is made.
const CODE: &str = r#"SplitPanel::new(lens!(Layout => files))
    .position(SplitSize::Pixels(220))
    .min(SplitSize::Pixels(140))
    .max(SplitSize::Percent(50.0))
    .collapsible(true)
    .on_split(|layout: &mut Layout, _, cx| cx.add(&SIZES))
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
    pub resizable: bool,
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
        None => match state.position.unwrap_or(initial) {
            SplitSize::Percent(percent) => format!("{} %", percent.round()),
            SplitSize::Pixels(pixels) => format!("{pixels} px"),
        },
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
    cx.add(&SIZES);
}

/// Renders the settings' panel again with what was checked.
fn settings_changed(_: &mut Splits, cx: &mut EventContext<'_>) {
    cx.add(&SETTINGS);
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
            resizable: true,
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
                .on_split(|splits: &mut Splits, state, cx| {
                    if let Ok(mut kept) = cx.session::<Kept>() {
                        kept.files_split = state;
                    }
                    told(splits, state, cx);
                })
                .with_children(split_panel_view::FilesSplit {
                    first: Container::new(split_panel_view::files_split::First {
                        body: Scrollbar::new(Container::new(split_panel_view::files_split::first::Body {
                            files: ListView::new(
                                |_: &Splits| (0..FILES.len()).collect::<Vec<_>>(),
                                |place: usize| split_panel_view::files_split::first::body::Files {
                                    name: Label::new(move |_: &Splits| {
                                        FILES.get(place).copied().unwrap_or_default().to_owned()
                                    }),
                                },
                            ),
                        })),
                    }),
                    second: SplitPanel::new(bails::lens!(Splits => editor))
                        .orientation(SplitOrientation::Vertical)
                        .position(EDITOR_POSITION)
                        .min(EDITOR_MIN)
                        .min_second(CONSOLE_MIN)
                        .collapsible(true)
                        .on_split(told)
                        .with_children(split_panel_view::files_split::Second {
                            first: Container::new(split_panel_view::files_split::second::First {
                                body: Scrollbar::new(Container::new(
                                    split_panel_view::files_split::second::first::Body {
                                        code: Label::new(|_: &Splits| CODE.to_owned()),
                                    },
                                )),
                            }),
                            second: Container::new(split_panel_view::files_split::second::Second {
                                body: Scrollbar::new(Container::new(
                                    split_panel_view::files_split::second::second::Body {
                                        output: Label::new(|_: &Splits| CONSOLE.to_owned()),
                                    },
                                )),
                            }),
                        }),
                }),
            sizes: Label::new(Splits::sizes).handle(SIZES),
            form: Form::new(split_panel_view::Form {
                vertical: CheckBox::new(bails::lens!(Splits => vertical)).on_update("change", settings_changed),
                resizable: CheckBox::new(bails::lens!(Splits => resizable)).on_update("change", settings_changed),
                collapsible: CheckBox::new(bails::lens!(Splits => collapsible)).on_update("change", settings_changed),
            }),
            settings: SplitPanel::new(bails::lens!(Splits => settings))
                .orientation(if splits.vertical {
                    SplitOrientation::Vertical
                } else {
                    SplitOrientation::Horizontal
                })
                .resizable(splits.resizable)
                .collapsible(splits.collapsible)
                .with_children(split_panel_view::Settings {
                    first: Container::new(split_panel_view::settings::First {
                        body: Scrollbar::new(Container::empty()),
                    }),
                    second: Container::new(split_panel_view::settings::Second {
                        body: Scrollbar::new(Container::empty()),
                    }),
                })
                .handle(SETTINGS),
        })
    }
}
