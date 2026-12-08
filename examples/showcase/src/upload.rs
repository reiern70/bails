//! The uploads, `/upload`.

use antilia_widgets::upload::{FileType, Upload, UploadField, Uploads};
use antilia_widgets::{Notification, NotifyExt, Tabs};
use bails::form::Level;
use bails::{
    Args, Button, CheckBox, Component, ComponentExt, Container, EventContext, FileField, FilesField, Form, Label,
    ListView, Page, PageContext, Result, TextField, UploadProgress, UploadedFile, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};

#[template("upload.html")]
struct UploadView;

const MIB: u64 = 1024 * 1024;

/// The most a form takes in all.
const MAX_SIZE: u64 = 20 * MIB;

/// The most a form takes of each file.
const FILE_MAX_SIZE: u64 = 10 * MIB;

/// The most files a form takes.
const FILE_COUNT_MAX: usize = 10;

/// The most files listed as received.
const RECEIVED_MAX: usize = 12;

/// How a file came to the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Way {
    Form,
    AjaxForm,
    DroppedInForm,
}

impl Way {
    fn key(self) -> &'static str {
        match self {
            Way::Form => "upload-way-form",
            Way::AjaxForm => "upload-way-ajax-form",
            Way::DroppedInForm => "upload-way-dropped-in-form",
        }
    }
}

/// A file the server received.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Received {
    pub id: u64,
    pub name: String,
    pub size: u64,
    pub kind: String,
    pub way: Way,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct UploadDemo {
    pub frame: Frame,
    pub case: String,
    pub description: String,
    pub several: bool,
    pub files: Vec<UploadedFile>,
    pub file: Option<UploadedFile>,
    pub several_images: bool,
    pub images: Vec<Upload>,
    pub received: Vec<Received>,
    pub count: u64,
}

impl Framed for UploadDemo {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl UploadDemo {
    fn receive(&mut self, name: &str, size: u64, kind: &str, way: Way) {
        self.count += 1;
        self.received.insert(
            0,
            Received {
                id: self.count,
                name: name.to_owned(),
                size,
                kind: kind.to_owned(),
                way,
            },
        );
        self.received.truncate(RECEIVED_MAX);
    }

    fn file(&self, id: u64) -> Option<&Received> {
        self.received.iter().find(|file| file.id == id)
    }

    /// Lists the files of the form, which it keeps none of, and says how many came.
    fn take_files(&mut self, cx: &mut EventContext<'_>, way: Way) {
        let files: Vec<UploadedFile> = self.files.drain(..).chain(self.file.take()).collect();
        for file in &files {
            let kind = file.client_type().unwrap_or_default().to_owned();
            self.receive(file.file_name(), file.size(), &kind, way);
        }
        told(cx, files.len());
    }
}

/// The uploads' page.
pub struct UploadPage;

impl Page for UploadPage {
    type Params = ();
    type State = UploadDemo;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<UploadDemo> {
        Ok(UploadDemo {
            frame: Frame::of(cx),
            several: true,
            several_images: true,
            ..UploadDemo::default()
        })
    }

    fn build(state: &UploadDemo) -> Box<dyn Component<UploadDemo>> {
        let files: Box<dyn Component<UploadDemo>> = if state.several {
            Box::new(
                FilesField::new(bails::lens!(UploadDemo => files))
                    .max_files(FILE_COUNT_MAX)
                    .max_size(FILE_MAX_SIZE)
                    .max_total(MAX_SIZE),
            )
        } else {
            Box::new(FileField::new(bails::lens!(UploadDemo => file)).max_size(FILE_MAX_SIZE))
        };
        Box::new(UploadView {
            layout: demo(state.frame.notifications, Demo::shown_by("upload.rs")),
            cases: Tabs::new("case", bails::lens!(UploadDemo => case))
                .design(antilia_widgets::tabs::Design::Pills)
                .with_children(upload_view::Cases {
                    form_case: Container::new(upload_view::cases::FormCase {
                        form: Form::new(upload_view::cases::form_case::Form {
                            description: TextField::new(bails::lens!(UploadDemo => description)).max_length(200),
                            files,
                            limits: Label::new(|_: &UploadDemo| limits(FILE_COUNT_MAX)),
                            several: CheckBox::new(bails::lens!(UploadDemo => several))
                                .on_update("change", |_: &mut UploadDemo, cx| cx.add("cases:form_case:form")),
                            progress: UploadProgress::new(),
                            submit: Button::new(|state: &mut UploadDemo, cx| state.take_files(cx, Way::Form)),
                            ajax_submit: Button::new(|state: &mut UploadDemo, cx| {
                                state.take_files(cx, Way::AjaxForm);
                                state.description.clear();
                                cx.add("cases:form_case:form");
                                cx.add("received");
                            }),
                        })
                        .on_error(|_: &mut UploadDemo, cx| {
                            cx.add("cases:form_case:form");
                            cx.add("notifications");
                        }),
                    }),
                    drop_case: Container::new(upload_view::cases::DropCase {
                        several_images: CheckBox::new(bails::lens!(UploadDemo => several_images))
                            .on_update("change", |_: &mut UploadDemo, cx| cx.add("cases:drop_case:drop_form")),
                        drop_form: Form::new(upload_view::cases::drop_case::DropForm {
                            images: UploadField::new(bails::lens!(UploadDemo => images))
                                .max_files(if state.several_images { FILE_COUNT_MAX } else { 1 })
                                .max_size(FILE_MAX_SIZE)
                                .types(&[FileType::Png, FileType::Jpeg, FileType::Gif, FileType::Webp]),
                            send: Button::new(|state: &mut UploadDemo, cx| {
                                let images = std::mem::take(&mut state.images);
                                let uploads = cx.extension::<Uploads>();
                                for image in &images {
                                    state.receive(image.name(), image.size(), image.content_type(), Way::DroppedInForm);
                                    if let Some(uploads) = uploads {
                                        let _ = uploads.delete(image);
                                    }
                                }
                                told(cx, images.len());
                                cx.add("cases:drop_case:drop_form");
                                cx.add("received");
                            }),
                        })
                        .on_error(|_: &mut UploadDemo, cx| {
                            cx.add("cases:drop_case:drop_form");
                            cx.add("notifications");
                        }),
                    }),
                }),
            received: Container::new(upload_view::Received {
                table: Container::new(upload_view::received::Table {
                    files: ListView::new(
                        |state: &UploadDemo| state.received.iter().map(|file| file.id).collect::<Vec<_>>(),
                        |id: u64| upload_view::received::table::Files {
                            name: Label::new(move |state: &UploadDemo| {
                                state.file(id).map(|file| file.name.clone()).unwrap_or_default()
                            }),
                            size: Label::new(move |state: &UploadDemo| {
                                state.file(id).map(|file| size_of(file.size)).unwrap_or_default()
                            }),
                            kind: Label::new(move |state: &UploadDemo| {
                                state.file(id).map(|file| file.kind.clone()).unwrap_or_default()
                            }),
                            way: Label::new(move |state: &UploadDemo| {
                                state.file(id).map(|file| text(file.way.key())).unwrap_or_default()
                            }),
                        },
                    ),
                })
                .visible_when(|state: &UploadDemo| !state.received.is_empty()),
                none: Container::empty().visible_when(|state: &UploadDemo| state.received.is_empty()),
            })
            .with_markup_id(),
        })
    }
}

/// Tells how many files came, or that none did.
fn told(cx: &mut EventContext<'_>, count: usize) {
    let said = if count == 0 {
        text("upload-nothing-sent")
    } else {
        text_with("upload-received-count", &Args::new().with("count", count))
    };
    cx.notify_with(Notification::new(Level::Info, said));
}

/// What the form takes.
fn limits(count: usize) -> String {
    text_with(
        "upload-limits",
        &Args::new()
            .with("count", count)
            .with("fileMaxSize", size_of(FILE_MAX_SIZE))
            .with("maxSize", size_of(MAX_SIZE)),
    )
}

/// `bytes` in the largest unit that keeps a number of at least one, with one decimal at most.
pub fn size_of(bytes: u64) -> String {
    sized(bytes, [&text("upload-unit-byte"), "kB", "MB", "GB"])
}

/// `bytes` in the largest of `units` that keeps a number of at least one, with one decimal at most.
pub fn sized(bytes: u64, units: [&str; 4]) -> String {
    let (mut unit, mut scale) = (0, 1u128);
    while unit < units.len() - 1 && u128::from(bytes) >= scale * 1024 {
        scale *= 1024;
        unit += 1;
    }
    let tenths = (u128::from(bytes) * 10 + scale / 2) / scale;
    let (whole, tenth) = (tenths / 10, tenths % 10);
    let number = if tenth == 0 {
        whole.to_string()
    } else {
        format!("{whole}{}{tenth}", text("decimal-separator"))
    };
    format!("{number} {}", units[unit])
}
