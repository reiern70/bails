//! The tabs, `/tabs`.

use antilia_widgets::tabs::{Closing, Design, Loading, Orientation, TabsAt};
use antilia_widgets::{
    Dialog, DialogSize, DialogState, Dropdown, Icon, Popover, PopoverOptions, PopoverPlacement, PopoverState,
    PopoverVariant, Tabs, font_awesome,
};
use bails::{
    Args, Button, CheckBox, Component, ComponentExt, Container, EventContext, Form, Label, Lens, Link, ListView, Page,
    PageContext, Result, TextArea, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};

#[template("tabs.html")]
struct TabsView;

const DESIGNS: [Design; 9] = [
    Design::Tabs,
    Design::Pills,
    Design::Underline,
    Design::Segmented,
    Design::Folder,
    Design::Lifted,
    Design::Sidebar,
    Design::Steps,
    Design::Cards,
];

const TOP_DESIGNS: [&str; 3] = ["segmented", "folder", "lifted"];

const SIDE_DESIGNS: [&str; 3] = ["sidebar", "steps", "cards"];

const STATUS: &str = "cases:documents_case:status";

const DOCUMENTS: &str = "cases:documents_case:documents";

const NEW_DOCUMENT: &str = "cases:documents_case:new_document";

const MAX_DOCUMENTS: usize = 12;

const DRAFTS: &str = "cases:documents_case:drafts";

const CLOSING: &str = "cases:documents_case:closing";

const INFO: &str = "cases:documents_case:info";

/// The key of the tabs' action that shows what the server knows of a document.
const ABOUT: &str = "documents-about";

const DOCUMENT_DIALOG: &str = "cases:documents_case:document_dialog";

const CLOSING_DIALOG: &str = "cases:documents_case:closing_dialog";

const EXPORT_STATE: &str = "cases:documents_case:drafts:export:state";

const EXPORT_TOGGLE: &str = "cases:documents_case:drafts:export:toggle";

const SETTINGS: &str = "cases:designs_case:settings";

const SELECTED: &str = "cases:designs_case:selected";

const ADD_SECTION: &str = "cases:designs_case:add_section";

const MAX_ALERTS: u32 = 99;

const CREATED: &str = "cases:lazy_case:created";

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
    pub told: Option<Told>,
    pub about: String,
    pub info: PopoverState,
    pub closing_document: String,
    pub document_dialog: DialogState,
    pub drafts: Vec<String>,
    pub letter: String,
    pub exporting: bool,
    pub asked: String,
    pub said: Option<Said>,
    pub closing_dialog: DialogState,
    pub alerts: u32,
    pub security: bool,
    pub loaded: Vec<String>,
    pub created: u32,
    pub report_created: u32,
    pub live_created: u32,
    pub panel_dialog: DialogState,
    pub vertical: bool,
    pub design: Design,
}

/// A document in a tab of its own: its key, its text, the text last saved, and whether its tab is marked as changed.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Document {
    pub key: String,
    pub text: String,
    pub saved: String,
    pub modified: bool,
}

impl Document {
    fn new(key: &str, text: &str) -> Self {
        Self {
            key: key.to_owned(),
            text: text.to_owned(),
            saved: text.to_owned(),
            modified: false,
        }
    }
}

/// What the server said of the draft it was asked to close.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Said {
    /// It closed the draft.
    Closed(String),
    /// It kept the export open, as the export runs.
    Running(String),
}

/// What the server did last with a document, by its key.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Told {
    /// It opened it.
    Opened(String),
    /// It saved it.
    Saved(String),
    /// It forgot it, closed.
    Closed(String),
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

fn month(month: &'static str) -> impl Component<TabsDemo> {
    Label::new(move |_: &TabsDemo| text_with("month-text", &Args::new().with("month", text(month))))
}

/// The tabs' page.
pub struct TabsPage;

impl Page for TabsPage {
    type Params = Chosen;
    type State = TabsDemo;

    async fn init(chosen: Chosen, cx: &PageContext<'_>) -> Result<TabsDemo> {
        let report = chosen.report.unwrap_or_default();
        let lazy_chosen = u32::from(report == "report" || report == "live");
        Ok(TabsDemo {
            frame: Frame::of(cx),
            case: chosen.case.unwrap_or_default(),
            document: chosen.document.unwrap_or_default(),
            setting: chosen.setting.unwrap_or_default(),
            month: chosen.month.unwrap_or_default(),
            draft: chosen.draft.unwrap_or_default(),
            created: lazy_chosen,
            report_created: u32::from(report == "report"),
            live_created: u32::from(report == "live"),
            report,
            gallery: vec![
                String::new(),
                String::new(),
                String::new(),
                "payment".into(),
                "payment".into(),
                "payment".into(),
            ],
            documents: vec![
                Document::new("notes", "Buy milk\nCall the bank\nBook the flights"),
                Document::new("todo", "- Write the tabs demo\n- Test it in three frameworks"),
            ],
            drafts: [LETTER, EXPORT, NOTES].map(str::to_owned).to_vec(),
            letter: text("draft-letter-text"),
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
                            .label("documents-label")
                            .icon(|_: &TabsDemo, key| {
                                Some(if key == WELCOME {
                                    font_awesome::BOOK
                                } else {
                                    font_awesome::FILE_LINES
                                })
                            })
                            .closing(|_: &TabsDemo, key| key != WELCOME, closing_document)
                            .modified(|state: &TabsDemo, key| {
                                state
                                    .documents
                                    .iter()
                                    .find(|document| document.key == key)
                                    .map(|document| document.modified)
                            })
                            .action(
                                ABOUT,
                                font_awesome::CIRCLE_INFO,
                                |_: &TabsDemo, key| key != WELCOME,
                                tell_about,
                            )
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
                                            text: TextArea::new(DocumentText(key.clone()))
                                                .max_length(10_000)
                                                .on_update("input", {
                                                    let key = key.clone();
                                                    move |state: &mut TabsDemo, cx| marked(state, cx, &key)
                                                }),
                                            save: Button::new(move |state: &mut TabsDemo, cx| saved(state, cx, &key)),
                                        }),
                                    },
                                ),
                            }),
                        status: Label::new(|state: &TabsDemo| match &state.told {
                            Some(Told::Opened(key)) => {
                                text_with("documents-opened", &Args::new().with("name", document_name(key)))
                            }
                            Some(Told::Saved(key)) => {
                                text_with("documents-saved", &Args::new().with("name", document_name(key)))
                            }
                            Some(Told::Closed(key)) => {
                                text_with("documents-closed", &Args::new().with("name", document_name(key)))
                            }
                            None => text("documents-start"),
                        })
                        .with_markup_id(),
                        info: Popover::new(bails::lens!(TabsDemo => info), about).with_markup_id(),
                        document_dialog: Dialog::new(bails::lens!(TabsDemo => document_dialog))
                            .size(DialogSize::Small)
                            .labelled_by("document-dialog-title")
                            .with_children(tabs_view::cases::documents_case::DocumentDialog {
                                title: Label::new(|state: &TabsDemo| {
                                    text_with(
                                        "closing-dialog-title",
                                        &Args::new().with("tab", document_name(&state.closing_document)),
                                    )
                                }),
                                question: Label::new(|state: &TabsDemo| {
                                    let name = document_name(&state.closing_document);
                                    text_with("documents-close-question", &Args::new().with("tab", name))
                                }),
                                discard: Link::new(discard_document),
                            }),
                        drafts: Tabs::new("draft", bails::lens!(TabsDemo => draft))
                            .title(|_: &TabsDemo, key| Some(draft_name(key)))
                            .label("drafts-label")
                            .closing(|_: &TabsDemo, _| true, closing)
                            .with_children(tabs_view::cases::documents_case::Drafts {
                                letter: Container::new(tabs_view::cases::documents_case::drafts::Letter {
                                    form: Form::new(tabs_view::cases::documents_case::drafts::letter::Form {
                                        text: TextArea::new(bails::lens!(TabsDemo => letter)).max_length(2_000),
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
                                notes: Container::empty().visible_when(|state: &TabsDemo| drafted(state, NOTES)),
                            }),
                        closing: Label::new(|state: &TabsDemo| match &state.said {
                            Some(Said::Closed(tab)) => {
                                text_with("closing-closed", &Args::new().with("tab", draft_name(tab)))
                            }
                            Some(Said::Running(tab)) => {
                                text_with("closing-running", &Args::new().with("tab", draft_name(tab)))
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
                                    let key = if state.asked == NOTES {
                                        "notes-question"
                                    } else {
                                        "letter-changes"
                                    };
                                    text_with(key, &Args::new().with("tab", draft_name(&state.asked)))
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
                            cx.add(SELECTED);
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
                            .label("settings-label")
                            .orientation(orientation)
                            .design(state.design)
                            .on_select(|state: &mut TabsDemo, cx, key| {
                                cx.add(SELECTED);
                                if key == "alerts" && state.alerts > 0 {
                                    state.alerts = 0;
                                    TabsAt::new(SETTINGS).update_list(cx);
                                }
                            })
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
                        selected: Label::new(|state: &TabsDemo| {
                            let section = match state.setting.as_str() {
                                "security" if state.security => "security",
                                "alerts" => "alerts",
                                "privacy" => "privacy",
                                _ => "profile",
                            };
                            text_with("settings-selected", &Args::new().with("tab", text(section)))
                        })
                        .with_markup_id(),
                    }),
                    lazy_case: Container::new(tabs_view::cases::LazyCase {
                        reports: Tabs::new("report", bails::lens!(TabsDemo => report))
                            .label("reports-label")
                            .loading("report", Loading::Once)
                            .loading("live", Loading::EachTime)
                            .loaded(bails::lens!(TabsDemo => loaded))
                            .on_select(created)
                            .with_children(tabs_view::cases::lazy_case::Reports {
                                summary: Container::empty(),
                                report: Label::new(|state: &TabsDemo| {
                                    text_with("report-text", &Args::new().with("panel", state.report_created))
                                }),
                                live: Label::new(|state: &TabsDemo| {
                                    text_with("live-text", &Args::new().with("panel", state.live_created))
                                }),
                            }),
                        created: Label::new(|state: &TabsDemo| {
                            text_with("panels-created", &Args::new().with("count", state.created))
                        })
                        .with_markup_id(),
                    }),
                    months_case: Container::new(tabs_view::cases::MonthsCase {
                        months: Tabs::new("month", bails::lens!(TabsDemo => month))
                            .label("months-label")
                            .icon(|_: &TabsDemo, _| Some(font_awesome::CALENDAR_DAYS))
                            .with_children(tabs_view::cases::months_case::Months {
                                january: month("january"),
                                february: month("february"),
                                march: month("march"),
                                april: month("april"),
                                may: month("may"),
                                june: month("june"),
                                july: month("july"),
                                august: month("august"),
                                september: month("september"),
                                october: month("october"),
                                november: month("november"),
                                december: month("december"),
                            }),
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
                                        .label(format!("design-{key}"))
                                        .icon(|_: &TabsDemo, key| gallery_icon(key))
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
                                        .label(format!("design-{key}"))
                                        .icon(|_: &TabsDemo, key| gallery_icon(key))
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

/// What the server knows of the document whose button was clicked.
fn about(state: &TabsDemo) -> PopoverOptions {
    let Some(document) = state.documents.iter().find(|document| document.key == state.about) else {
        return PopoverOptions::new();
    };
    let name = document_name(&document.key);
    let saved = text(if document.modified {
        "documents-unsaved"
    } else {
        "documents-all-saved"
    });
    PopoverOptions::new()
        .title(name.clone())
        .text(text_with(
            "documents-info",
            &Args::new()
                .with("name", name)
                .with("lines", document.text.lines().count())
                .with("characters", document.text.chars().count())
                .with("state", saved),
        ))
        .placement(PopoverPlacement::TopCenter)
        .variant(if document.modified {
            PopoverVariant::Warning
        } else {
            PopoverVariant::Default
        })
}

/// Shows what the server knows of the document `key` at its button, which clicked again closes it.
fn tell_about(state: &mut TabsDemo, cx: &mut EventContext<'_>, key: &str) {
    let trigger = format!("bails-{DOCUMENTS}:-list.{key}.{ABOUT}");
    if state.info.trigger() == Some(trigger.as_str()) {
        state.info.close(cx, INFO);
    } else {
        key.clone_into(&mut state.about);
        state.info.open(cx, INFO, trigger);
    }
}

/// Marks the tab of the document `key` as its text is or is not the one saved.
fn marked(state: &mut TabsDemo, cx: &mut EventContext<'_>, key: &str) {
    if let Some(document) = state.documents.iter_mut().find(|document| document.key == key) {
        document.text = document.text.replace("\r\n", "\n");
        let modified = document.text != document.saved;
        if modified != document.modified {
            document.modified = modified;
            TabsAt::new(DOCUMENTS).update_list(cx);
        }
    }
}

fn saved(state: &mut TabsDemo, cx: &mut EventContext<'_>, key: &str) {
    if let Some(document) = state.documents.iter_mut().find(|document| document.key == key) {
        document.text = document.text.replace("\r\n", "\n");
        document.saved.clone_from(&document.text);
        document.modified = false;
        state.told = Some(Told::Saved(key.to_owned()));
        TabsAt::new(DOCUMENTS).update_list(cx);
        cx.add(STATUS);
    }
}

/// Closes a document, one with changes after a dialog.
fn closing_document(state: &mut TabsDemo, cx: &mut EventContext<'_>, closing: Closing<'_>) {
    let Some(document) = state.documents.iter().find(|document| document.key == closing.tab) else {
        return;
    };
    if closing.modified || document.modified {
        closing.tab.clone_into(&mut state.closing_document);
        state.document_dialog.open(cx, DOCUMENT_DIALOG);
    } else {
        forget(state, cx, closing.tab);
    }
}

fn discard_document(state: &mut TabsDemo, cx: &mut EventContext<'_>) {
    state.document_dialog.close(cx, DOCUMENT_DIALOG);
    let closed = std::mem::take(&mut state.closing_document);
    if state.documents.iter().any(|document| document.key == closed) {
        forget(state, cx, &closed);
        TabsAt::new(DOCUMENTS).remove(cx, &closed);
    }
}

fn forget(state: &mut TabsDemo, cx: &mut EventContext<'_>, key: &str) {
    state.documents.retain(|document| document.key != key);
    state.told = Some(Told::Closed(key.to_owned()));
    if state.info.is_open() && state.about == key {
        state.info.close(cx, INFO);
    }
    cx.add(STATUS);
    cx.add(NEW_DOCUMENT);
}

/// Counts the panel of a lazy tab as it is created: the report's once, the live figures' each time.
fn created(state: &mut TabsDemo, cx: &mut EventContext<'_>, key: &str) {
    match key {
        "report" if state.report_created == 0 => {
            state.created += 1;
            state.report_created = state.created;
        }
        "live" => {
            state.created += 1;
            state.live_created = state.created;
        }
        _ => return,
    }
    cx.add(CREATED);
}

/// The icon of a tab of the gallery.
fn gallery_icon(key: &str) -> Option<Icon> {
    Some(match key {
        "overview" => font_awesome::EYE,
        "specs" => font_awesome::RULER,
        "reviews" => font_awesome::STAR,
        "account" => font_awesome::USER,
        "shipping" => font_awesome::TRUCK,
        "payment" => font_awesome::CREDIT_CARD,
        "review" => font_awesome::CLIPBOARD_CHECK,
        _ => return None,
    })
}

/// Opens a new document in a tab of its own, after the others, which stay as they are in the browser.
fn open_document(state: &mut TabsDemo, cx: &mut EventContext<'_>) {
    if state.documents.len() >= MAX_DOCUMENTS {
        return;
    }
    state.untitled += 1;
    let key = format!("untitled-{}", state.untitled);
    state.documents.push(Document::new(&key, ""));
    state.document.clone_from(&key);
    state.told = Some(Told::Opened(key.clone()));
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

const WELCOME: &str = "welcome";

const LETTER: &str = "letter";

const EXPORT: &str = "export";

const NOTES: &str = "notes";

fn draft_name(key: &str) -> String {
    text(&format!("draft-{key}"))
}

fn drafted(state: &TabsDemo, key: &str) -> bool {
    state.drafts.iter().any(|draft| draft == key)
}

/// Whether a draft closes: the export not while it runs, the letter with changes and the notes after a dialog.
fn closing(state: &mut TabsDemo, cx: &mut EventContext<'_>, closing: Closing<'_>) {
    if closing.tab == EXPORT && state.exporting {
        state.said = Some(Said::Running(closing.tab.to_owned()));
    } else if closing.modified || closing.tab == NOTES {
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
