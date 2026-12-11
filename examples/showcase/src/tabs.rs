//! The tabs, `/tabs`.

use std::time::{SystemTime, UNIX_EPOCH};

use antilia_widgets::tabs::{Closing, Design, Loading, Orientation, TabsAt};
use antilia_widgets::{Dialog, DialogSize, DialogState, Dropdown, Icon, Tabs};
use bails::{
    Args, Button, CheckBox, Component, ComponentExt, Container, EventContext, Form, Label, Lens, Link, ListView, Page,
    PageContext, Result, TextArea, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};
use crate::icons;

#[template("tabs.html")]
struct TabsView;

const DESIGNS: [Design; 3] = [Design::Tabs, Design::Pills, Design::Underline];

const TOP_DESIGNS: [&str; 3] = ["segmented", "folder", "lifted"];

const SIDE_DESIGNS: [&str; 3] = ["sidebar", "steps", "cards"];

const SALES: [u32; 12] = [12, 9, 15, 11, 14, 18, 21, 17, 13, 16, 19, 24];

const MAX_SALES: u32 = 9_999;

const STATUS: &str = "cases:documents_case:status";

const DOCUMENTS: &str = "cases:documents_case:documents";

const NEW_DOCUMENT: &str = "cases:documents_case:new_document";

const MAX_DOCUMENTS: usize = 12;

const DRAFTS: &str = "cases:documents_case:drafts";

const CLOSING: &str = "cases:documents_case:closing";

const CLOSING_DIALOG: &str = "cases:documents_case:closing_dialog";

const EXPORT_STATE: &str = "cases:documents_case:drafts:export:state";

const EXPORT_TOGGLE: &str = "cases:documents_case:drafts:export:toggle";

const SETTINGS: &str = "cases:designs_case:settings";

const ADD_SECTION: &str = "cases:designs_case:add_section";

const MAX_ALERTS: u32 = 99;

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
    /// The draft's tab.
    pub draft: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TabsDemo {
    pub frame: Frame,
    pub case: String,
    pub document: String,
    pub setting: String,
    pub report: String,
    pub month: String,
    pub draft: String,
    pub gallery: Vec<String>,
    pub documents: Vec<Document>,
    pub untitled: u32,
    pub saved: Option<Saved>,
    pub opened: Option<String>,
    pub drafts: Vec<String>,
    pub letter: String,
    pub letter_changed: bool,
    pub exporting: bool,
    pub asked: String,
    pub said: Option<Said>,
    pub closing_dialog: DialogState,
    pub alerts: u32,
    pub security: bool,
    pub loaded: Vec<String>,
    pub sales: Vec<u32>,
    pub panel_dialog: DialogState,
    pub vertical: bool,
    pub design: Design,
}

/// A document in a tab of its own: its key and its text.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Document {
    pub key: String,
    pub text: String,
}

/// What the server said of the draft it was asked to close.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Said {
    /// It closed the draft.
    Closed(String),
    /// It kept the export open, as the export runs.
    Running(String),
    /// It shared the draft.
    Shared(String),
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

/// The text of the document of a key.
struct DocumentText(String);

impl Lens<TabsDemo> for DocumentText {
    type Target = String;

    fn get<'s>(&self, state: &'s TabsDemo) -> Option<&'s String> {
        state
            .documents
            .iter()
            .find(|document| document.key == self.0)
            .map(|document| &document.text)
    }

    fn get_mut<'s>(&self, state: &'s mut TabsDemo) -> Option<&'s mut String> {
        state
            .documents
            .iter_mut()
            .find(|document| document.key == self.0)
            .map(|document| &mut document.text)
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
            draft: chosen.draft.unwrap_or_default(),
            gallery: vec![
                String::new(),
                String::new(),
                String::new(),
                "payment".into(),
                "payment".into(),
                "payment".into(),
            ],
            documents: vec![
                Document {
                    key: "notes".into(),
                    text: "Buy milk\nCall the bank\nBook the flights".into(),
                },
                Document {
                    key: "todo".into(),
                    text: "- Write the tabs demo\n- Test it in three frameworks".into(),
                },
            ],
            drafts: [LETTER, EXPORT, NOTES].map(str::to_owned).to_vec(),
            letter: text("draft-letter-text"),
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
            draft: chosen(&state.draft),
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
                        new_document: Link::new(open_document)
                            .visible_when(|state: &TabsDemo| state.documents.len() < MAX_DOCUMENTS)
                            .with_placeholder(),
                        documents: Tabs::new("document", bails::lens!(TabsDemo => document))
                            .listed("document")
                            .title(|state: &TabsDemo, key| {
                                state
                                    .documents
                                    .iter()
                                    .any(|document| document.key == key)
                                    .then(|| document_name(key))
                            })
                            .with_children(tabs_view::cases::documents_case::Documents {
                                welcome: Container::new(tabs_view::cases::documents_case::documents::Welcome {
                                    open_panel_dialog: Link::new(|state: &mut TabsDemo, cx| {
                                        state
                                            .panel_dialog
                                            .open(cx, "cases:documents_case:documents:welcome:panel_dialog");
                                    }),
                                    panel_dialog: Dialog::new(bails::lens!(TabsDemo => panel_dialog))
                                        .size(DialogSize::Small),
                                }),
                                document: ListView::new(
                                    |state: &TabsDemo| {
                                        state
                                            .documents
                                            .iter()
                                            .map(|document| document.key.clone())
                                            .collect::<Vec<_>>()
                                    },
                                    |key: String| tabs_view::cases::documents_case::documents::Document {
                                        form: Form::new(tabs_view::cases::documents_case::documents::document::Form {
                                            text: TextArea::new(DocumentText(key.clone())).max_length(10_000),
                                            save: Button::new(move |state: &mut TabsDemo, cx| saved(state, cx, &key)),
                                        }),
                                    },
                                ),
                            }),
                        status: Label::new(|state: &TabsDemo| match (&state.saved, &state.opened) {
                            (Some(saved), _) => text_with(
                                "documents-saved",
                                &Args::new()
                                    .with("name", document_name(&saved.document))
                                    .with("lines", saved.lines)
                                    .with("words", saved.words),
                            ),
                            (None, Some(opened)) => {
                                text_with("documents-opened", &Args::new().with("name", document_name(opened)))
                            }
                            (None, None) => text("documents-start"),
                        })
                        .with_markup_id(),
                        drafts: Tabs::new("draft", bails::lens!(TabsDemo => draft))
                            .title(|_: &TabsDemo, key| Some(draft_name(key)))
                            .closing(|_: &TabsDemo, key| key != NOTES, closing)
                            .icon(|_: &TabsDemo, key| match key {
                                LETTER => Some(Icon::svg(icons::FILE_LINES)),
                                EXPORT => Some(Icon::svg(icons::EXPORT)),
                                _ => Some(Icon::svg(icons::FILE)),
                            })
                            .modified(|state: &TabsDemo, key| (key == LETTER && state.letter_changed).then_some(true))
                            .action(
                                "draft-share",
                                Icon::svg(icons::COPY),
                                |_: &TabsDemo, key| key != EXPORT,
                                |state: &mut TabsDemo, cx, key| {
                                    state.said = Some(Said::Shared(key.to_owned()));
                                    cx.add(CLOSING);
                                },
                            )
                            .with_children(tabs_view::cases::documents_case::Drafts {
                                letter: Container::new(tabs_view::cases::documents_case::drafts::Letter {
                                    form: Form::new(tabs_view::cases::documents_case::drafts::letter::Form {
                                        text: TextArea::new(bails::lens!(TabsDemo => letter))
                                            .max_length(2_000)
                                            .on_update("change", |state: &mut TabsDemo, cx| {
                                                state.letter_changed = true;
                                                TabsAt::new(DRAFTS).update_list(cx);
                                            }),
                                    }),
                                })
                                .visible_when(|state: &TabsDemo| drafted(state, LETTER)),
                                export: Container::new(tabs_view::cases::documents_case::drafts::Export {
                                    state: Label::new(|state: &TabsDemo| {
                                        text(if state.exporting { "export-busy" } else { "export-idle" })
                                    })
                                    .with_markup_id(),
                                    toggle: Label::new(|state: &TabsDemo| {
                                        text(if state.exporting { "stop-export" } else { "start-export" })
                                    })
                                    .on("click", |state: &mut TabsDemo, cx| {
                                        state.exporting = !state.exporting;
                                        cx.add(EXPORT_STATE);
                                        cx.add(EXPORT_TOGGLE);
                                    })
                                    .with_markup_id(),
                                })
                                .visible_when(|state: &TabsDemo| drafted(state, EXPORT)),
                                notes: Container::empty(),
                            }),
                        closing: Label::new(|state: &TabsDemo| match &state.said {
                            Some(Said::Closed(tab)) => {
                                text_with("closing-closed", &Args::new().with("tab", draft_name(tab)))
                            }
                            Some(Said::Running(tab)) => {
                                text_with("closing-running", &Args::new().with("tab", draft_name(tab)))
                            }
                            Some(Said::Shared(tab)) => {
                                text_with("closing-shared", &Args::new().with("tab", draft_name(tab)))
                            }
                            None => text("closing-start"),
                        })
                        .with_markup_id(),
                        closing_dialog: Dialog::new(bails::lens!(TabsDemo => closing_dialog))
                            .size(DialogSize::Small)
                            .labelled_by("closing-dialog-title")
                            .with_children(tabs_view::cases::documents_case::ClosingDialog {
                                title: Label::new(|state: &TabsDemo| {
                                    text_with(
                                        "closing-dialog-title",
                                        &Args::new().with("tab", draft_name(&state.asked)),
                                    )
                                }),
                                question: Label::new(|state: &TabsDemo| {
                                    text_with("letter-changes", &Args::new().with("tab", draft_name(&state.asked)))
                                }),
                                discard: Link::new(discard),
                            }),
                    }),
                    designs_case: Container::new(tabs_view::cases::DesignsCase {
                        new_alert: Link::new(|state: &mut TabsDemo, cx| {
                            state.alerts = (state.alerts + 1).min(MAX_ALERTS);
                            TabsAt::new(SETTINGS).update_list(cx);
                        }),
                        add_section: Link::new(|state: &mut TabsDemo, cx| {
                            state.security = true;
                            "security".clone_into(&mut state.setting);
                            TabsAt::new(SETTINGS).insert(cx, "security", Some("alerts"));
                            cx.add(ADD_SECTION);
                        })
                        .visible_when(|state: &TabsDemo| !state.security)
                        .with_placeholder(),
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
                            .title(|state: &TabsDemo, key| {
                                (key == "alerts" && state.alerts > 0)
                                    .then(|| text_with("alerts-count", &Args::new().with("count", state.alerts)))
                            })
                            .with_children(tabs_view::cases::designs_case::Settings {
                                profile: Container::empty(),
                                security: Container::empty().visible_when(|state: &TabsDemo| state.security),
                                alerts: Container::empty(),
                                privacy: Container::empty(),
                            })
                            .with_markup_id(),
                    }),
                    lazy_case: Container::new(tabs_view::cases::LazyCase {
                        reports: Tabs::new("report", bails::lens!(TabsDemo => report))
                            .loading("report", Loading::Once)
                            .loading("live", Loading::EachTime)
                            .loaded(bails::lens!(TabsDemo => loaded))
                            .with_children(tabs_view::cases::lazy_case::Reports {
                                summary: Container::empty(),
                                report: Container::new(tabs_view::cases::lazy_case::reports::Report {
                                    text: Label::new(|_: &TabsDemo| {
                                        text_with("report-text", &Args::new().with("time", clock()))
                                    }),
                                }),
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
    let Some(content) = DocumentText(document.to_owned()).get(state) else {
        return;
    };
    state.saved = Some(Saved {
        document: document.to_owned(),
        lines: content.lines().filter(|line| !line.trim().is_empty()).count(),
        words: content.split_whitespace().count(),
    });
    state.opened = None;
    cx.add(STATUS);
}

/// Opens a new document in a tab of its own, after the others, which stay as they are in the browser.
fn open_document(state: &mut TabsDemo, cx: &mut EventContext<'_>) {
    if state.documents.len() >= MAX_DOCUMENTS {
        return;
    }
    state.untitled += 1;
    let key = format!("untitled-{}", state.untitled);
    state.documents.push(Document {
        key: key.clone(),
        text: String::new(),
    });
    state.document.clone_from(&key);
    state.saved = None;
    state.opened = Some(key.clone());
    TabsAt::new(DOCUMENTS).insert(cx, &key, None);
    cx.add(STATUS);
    cx.add(NEW_DOCUMENT);
}

/// The name of the document of `key`: the new ones are numbered.
fn document_name(key: &str) -> String {
    match key.strip_prefix("untitled-") {
        Some(number) => text_with("untitled", &Args::new().with("number", number)),
        None => text(key),
    }
}

const LETTER: &str = "letter";

const EXPORT: &str = "export";

const NOTES: &str = "notes";

fn draft_name(key: &str) -> String {
    text(&format!("draft-{key}"))
}

fn drafted(state: &TabsDemo, key: &str) -> bool {
    state.drafts.iter().any(|draft| draft == key)
}

/// Whether a draft closes: the export not while it runs, the letter with changes after a dialog of the page's own.
fn closing(state: &mut TabsDemo, cx: &mut EventContext<'_>, closing: Closing<'_>) {
    if closing.tab == EXPORT && state.exporting {
        state.said = Some(Said::Running(closing.tab.to_owned()));
    } else if closing.modified || (closing.tab == LETTER && state.letter_changed) {
        closing.tab.clone_into(&mut state.asked);
        state.closing_dialog.open(cx, CLOSING_DIALOG);
        return;
    } else {
        state.drafts.retain(|draft| draft != closing.tab);
        state.said = Some(Said::Closed(closing.tab.to_owned()));
    }
    cx.add(CLOSING);
}

/// Closes the draft the dialog asked about, its changes dropped.
fn discard(state: &mut TabsDemo, cx: &mut EventContext<'_>) {
    state.closing_dialog.close(cx, CLOSING_DIALOG);
    let asked = std::mem::take(&mut state.asked);
    if !drafted(state, &asked) {
        return;
    }
    state.drafts.retain(|draft| *draft != asked);
    TabsAt::new(DRAFTS).remove(cx, &asked);
    state.said = Some(Said::Closed(asked));
    cx.add(CLOSING);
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
