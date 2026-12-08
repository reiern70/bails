//! The tabs, `/tabs`.

use std::time::{SystemTime, UNIX_EPOCH};

use antilia_widgets::tabs::{Design, Orientation};
use antilia_widgets::{Dialog, DialogSize, DialogState, Dropdown, Tabs};
use bails::{
    Args, Button, CheckBox, Component, ComponentExt, Container, EventContext, Form, Label, Lens, Link, ListView, Page,
    PageContext, Result, TextArea, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};

#[template("tabs.html")]
struct TabsView;

const DESIGNS: [Design; 3] = [Design::Tabs, Design::Pills, Design::Underline];

const TOP_DESIGNS: [&str; 3] = ["segmented", "folder", "lifted"];

const SIDE_DESIGNS: [&str; 3] = ["sidebar", "steps", "cards"];

const SALES: [u32; 12] = [12, 9, 15, 11, 14, 18, 21, 17, 13, 16, 19, 24];

const MAX_SALES: u32 = 9_999;

const STATUS: &str = "cases:documents_case:status";

const YEAR: &str = "cases:months_case:year";

/// The tabs chosen, kept in the page's address.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Chosen {
    /// The case shown.
    pub case: Option<String>,
    /// The document's tab.
    pub document: Option<String>,
    /// The settings' tab.
    pub setting: Option<String>,
    /// The report's tab.
    pub report: Option<String>,
    /// The month's tab.
    pub month: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TabsDemo {
    pub frame: Frame,
    pub case: String,
    pub document: String,
    pub setting: String,
    pub report: String,
    pub month: String,
    pub gallery: Vec<String>,
    pub notes: String,
    pub todo: String,
    pub saved: Option<Saved>,
    pub sales: Vec<u32>,
    pub panel_dialog: DialogState,
    pub vertical: bool,
    pub design: Design,
}

/// A document the server saved: its key, and the lines and the words it counted.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Saved {
    pub document: String,
    pub lines: usize,
    pub words: usize,
}

impl Framed for TabsDemo {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

struct Gallery(usize);

impl Lens<TabsDemo> for Gallery {
    type Target = String;

    fn get<'s>(&self, state: &'s TabsDemo) -> Option<&'s String> {
        state.gallery.get(self.0)
    }

    fn get_mut<'s>(&self, state: &'s mut TabsDemo) -> Option<&'s mut String> {
        state.gallery.get_mut(self.0)
    }
}

macro_rules! month {
    ($panel:ident, $index:literal, $key:literal) => {
        Container::new(tabs_view::cases::months_case::months::$panel {
            text: Label::new(|state: &TabsDemo| {
                text_with(
                    "month-text",
                    &Args::new()
                        .with("month", text($key))
                        .with("sales", sales_of(state, $index)),
                )
            })
            .with_markup_id(),
            record: Link::new(|state: &mut TabsDemo, cx| {
                if let Some(sales) = state.sales.get_mut($index) {
                    *sales = (*sales + 1).min(MAX_SALES);
                }
                cx.add(concat!("cases:months_case:months:", $key, ":text"));
                cx.add(YEAR);
            }),
        })
    };
}

/// The tabs' page.
pub struct TabsPage;

impl Page for TabsPage {
    type Params = Chosen;
    type State = TabsDemo;

    async fn init(chosen: Chosen, cx: &PageContext<'_>) -> Result<TabsDemo> {
        Ok(TabsDemo {
            frame: Frame::of(cx),
            case: chosen.case.unwrap_or_default(),
            document: chosen.document.unwrap_or_default(),
            setting: chosen.setting.unwrap_or_default(),
            report: chosen.report.unwrap_or_default(),
            month: chosen.month.unwrap_or_default(),
            gallery: vec![
                String::new(),
                String::new(),
                String::new(),
                "payment".into(),
                "payment".into(),
                "payment".into(),
            ],
            notes: "Buy milk\nCall the bank\nBook the flights".into(),
            todo: "- Write the tabs demo\n- Test it in three frameworks".into(),
            sales: SALES.to_vec(),
            vertical: true,
            design: Design::Pills,
            ..TabsDemo::default()
        })
    }

    fn params(state: &TabsDemo) -> Option<Chosen> {
        let chosen = |tab: &String| Some(tab.clone()).filter(|tab| !tab.is_empty());
        Some(Chosen {
            case: chosen(&state.case),
            document: chosen(&state.document),
            setting: chosen(&state.setting),
            report: chosen(&state.report),
            month: chosen(&state.month),
        })
    }

    fn build(state: &TabsDemo) -> Box<dyn Component<TabsDemo>> {
        let orientation = if state.vertical {
            Orientation::Vertical
        } else {
            Orientation::Horizontal
        };
        Box::new(TabsView {
            layout: demo(state.frame.notifications, Demo::shown_by("tabs.rs")),
            cases: Tabs::new("case", bails::lens!(TabsDemo => case))
                .design(Design::Pills)
                .with_children(tabs_view::Cases {
                    documents_case: Container::new(tabs_view::cases::DocumentsCase {
                        documents: Tabs::new("document", bails::lens!(TabsDemo => document)).with_children(
                            tabs_view::cases::documents_case::Documents {
                                welcome: Container::new(tabs_view::cases::documents_case::documents::Welcome {
                                    open_panel_dialog: Link::new(|state: &mut TabsDemo, cx| {
                                        state
                                            .panel_dialog
                                            .open(cx, "cases:documents_case:documents:welcome:panel_dialog");
                                    }),
                                    panel_dialog: Dialog::new(bails::lens!(TabsDemo => panel_dialog))
                                        .size(DialogSize::Small),
                                }),
                                notes: Container::new(tabs_view::cases::documents_case::documents::Notes {
                                    form: Form::new(tabs_view::cases::documents_case::documents::notes::Form {
                                        text: TextArea::new(bails::lens!(TabsDemo => notes)).max_length(10_000),
                                        save: Button::new(|state: &mut TabsDemo, cx| saved(state, cx, "notes")),
                                    }),
                                }),
                                todo: Container::new(tabs_view::cases::documents_case::documents::Todo {
                                    form: Form::new(tabs_view::cases::documents_case::documents::todo::Form {
                                        text: TextArea::new(bails::lens!(TabsDemo => todo)).max_length(10_000),
                                        save: Button::new(|state: &mut TabsDemo, cx| saved(state, cx, "todo")),
                                    }),
                                }),
                            },
                        ),
                        status: Label::new(|state: &TabsDemo| match &state.saved {
                            Some(saved) => text_with(
                                "documents-saved",
                                &Args::new()
                                    .with("name", text(&saved.document))
                                    .with("lines", saved.lines)
                                    .with("words", saved.words),
                            ),
                            None => text("documents-start"),
                        })
                        .with_markup_id(),
                    }),
                    designs_case: Container::new(tabs_view::cases::DesignsCase {
                        form: Form::new(tabs_view::cases::designs_case::Form {
                            vertical: CheckBox::new(bails::lens!(TabsDemo => vertical)).on_update("change", redrawn),
                            design: Dropdown::new(bails::lens!(TabsDemo => design), |_: &TabsDemo| DESIGNS.to_vec())
                                .renderer((
                                    |design: &Design| name(*design).to_owned(),
                                    |design: &Design| text(&format!("design-{}", name(*design))),
                                ))
                                .required()
                                .on_update("change", redrawn),
                        }),
                        settings: Tabs::new("setting", bails::lens!(TabsDemo => setting))
                            .orientation(orientation)
                            .design(state.design)
                            .with_children(tabs_view::cases::designs_case::Settings {
                                profile: Container::empty(),
                                alerts: Container::empty(),
                                privacy: Container::empty(),
                            })
                            .with_markup_id(),
                    }),
                    lazy_case: Container::new(tabs_view::cases::LazyCase {
                        reports: Tabs::new("report", bails::lens!(TabsDemo => report))
                            .lazy()
                            .with_children(tabs_view::cases::lazy_case::Reports {
                                summary: Container::empty(),
                                report: Container::empty(),
                                live: Container::new(tabs_view::cases::lazy_case::reports::Live {
                                    clock: Label::new(|_: &TabsDemo| {
                                        let time = clock();
                                        text_with("live-text", &Args::new().with("time", time))
                                    })
                                    .with_markup_id(),
                                    refresh: Link::new(|_: &mut TabsDemo, cx| {
                                        cx.add("cases:lazy_case:reports:live:clock");
                                    }),
                                }),
                            }),
                    }),
                    months_case: Container::new(tabs_view::cases::MonthsCase {
                        months: Tabs::new("month", bails::lens!(TabsDemo => month)).with_children(
                            tabs_view::cases::months_case::Months {
                                january: month!(January, 0, "january"),
                                february: month!(February, 1, "february"),
                                march: month!(March, 2, "march"),
                                april: month!(April, 3, "april"),
                                may: month!(May, 4, "may"),
                                june: month!(June, 5, "june"),
                                july: month!(July, 6, "july"),
                                august: month!(August, 7, "august"),
                                september: month!(September, 8, "september"),
                                october: month!(October, 9, "october"),
                                november: month!(November, 10, "november"),
                                december: month!(December, 11, "december"),
                            },
                        ),
                        year: Label::new(|state: &TabsDemo| {
                            text_with(
                                "year-sales",
                                &Args::new().with("sales", state.sales.iter().sum::<u32>()),
                            )
                        })
                        .with_markup_id(),
                    }),
                    gallery_case: Container::new(tabs_view::cases::GalleryCase {
                        top_designs: ListView::new(
                            |_: &TabsDemo| TOP_DESIGNS.map(str::to_owned).to_vec(),
                            |key: String| {
                                let index = TOP_DESIGNS.iter().position(|design| *design == key).unwrap_or_default();
                                tabs_view::cases::gallery_case::TopDesigns {
                                    name: design_name(&key),
                                    tabs: Tabs::new(format!("top-{key}"), Gallery(index))
                                        .design(design_of(&key))
                                        .with_children(tabs_view::cases::gallery_case::top_designs::Tabs {
                                            overview: Container::empty(),
                                            specs: Container::empty(),
                                            reviews: Container::empty(),
                                        }),
                                }
                            },
                        ),
                        side_designs: ListView::new(
                            |_: &TabsDemo| SIDE_DESIGNS.map(str::to_owned).to_vec(),
                            |key: String| {
                                let index = SIDE_DESIGNS
                                    .iter()
                                    .position(|design| *design == key)
                                    .unwrap_or_default();
                                tabs_view::cases::gallery_case::SideDesigns {
                                    name: design_name(&key),
                                    tabs: Tabs::new(format!("side-{key}"), Gallery(TOP_DESIGNS.len() + index))
                                        .orientation(Orientation::Vertical)
                                        .design(design_of(&key))
                                        .with_children(tabs_view::cases::gallery_case::side_designs::Tabs {
                                            account: Container::empty(),
                                            shipping: Container::empty(),
                                            payment: Container::empty(),
                                            review: Container::empty(),
                                        }),
                                }
                            },
                        ),
                    }),
                }),
        })
    }
}

fn clock() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
        % 86_400;
    format!("{:02}:{:02}:{:02} UTC", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

fn saved(state: &mut TabsDemo, cx: &mut EventContext<'_>, document: &str) {
    let content = if document == "notes" { &state.notes } else { &state.todo };
    state.saved = Some(Saved {
        document: document.to_owned(),
        lines: content.lines().filter(|line| !line.trim().is_empty()).count(),
        words: content.split_whitespace().count(),
    });
    cx.add(STATUS);
}

fn sales_of(state: &TabsDemo, month: usize) -> u32 {
    state.sales.get(month).copied().unwrap_or_default()
}

fn redrawn(_state: &mut TabsDemo, cx: &mut EventContext<'_>) {
    cx.add("cases:designs_case:settings");
}

fn name(design: Design) -> &'static str {
    match design {
        Design::Tabs => "tabs",
        Design::Pills => "pills",
        Design::Underline => "underline",
        Design::Segmented => "segmented",
        Design::Folder => "folder",
        Design::Lifted => "lifted",
        Design::Sidebar => "sidebar",
        Design::Steps => "steps",
        Design::Cards => "cards",
    }
}

fn design_of(key: &str) -> Design {
    [
        Design::Segmented,
        Design::Folder,
        Design::Lifted,
        Design::Sidebar,
        Design::Steps,
        Design::Cards,
    ]
    .into_iter()
    .find(|design| name(*design) == key)
    .unwrap_or_default()
}

fn design_name(key: &str) -> impl Component<TabsDemo> + use<> {
    let key = format!("design-{key}");
    Label::new(move |_: &TabsDemo| text(&key))
}
