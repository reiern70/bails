//! The uploads, `/upload`.

use antilia_widgets::font_awesome::{UPLOAD, XMARK};
use antilia_widgets::upload::{
    ChosenFile, Design, FilePicker, FileType, ReceivedFile, UploadProgressBar, UploadToResourceField, cancel_upload,
    fail_upload, start_upload,
};
use antilia_widgets::{
    Button as WidgetButton, ButtonOptions, ButtonSize, ButtonVariant, Notification, NotifyExt, Tabs, ThrottlePanel,
};
use bails::form::Level;
use bails::{
    Args, Button, CheckBox, Component, ComponentExt, Container, EventContext, FileField, FilesField, Form, Handle,
    Label, ListView, Page, PageContext, Result, TextField, UploadedFile, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, NOTIFICATIONS, demo, part, text, text_with};

const RECEIVED: Handle = Handle::new();
const BUTTONS: Handle = Handle::new();
const FILES: Handle = Handle::new();
const SELECTION: Handle = Handle::new();
const PROGRESS: Handle = Handle::new();
const RESOURCE_FILES: Handle = Handle::new();
const DROP_FILES: Handle = Handle::new();
const IMAGES_FIELD: Handle = Handle::new();
const BLOCKED_COUNT: Handle = Handle::new();
const BYPASSING_COUNT: Handle = Handle::new();
const DROP_FORM_PROGRESS: Handle = Handle::new();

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

/// The element of the field uploading to its resource, whose hooks are logged.
const RESOURCE_FIELD: &str = "upload-resource-files";

/// The element of the field uploading what is dropped on it.
const DROP_FIELD: &str = "upload-drop-files";

/// The images the form of dropped files takes.
const IMAGES: &[FileType] = &[FileType::Png, FileType::Jpeg, FileType::Gif, FileType::Webp];

/// How a file came to the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Way {
    Form,
    AjaxForm,
    Resource,
    Dropped,
    DroppedInForm,
}

impl Way {
    fn key(self) -> &'static str {
        match self {
            Way::Form => "upload-way-form",
            Way::AjaxForm => "upload-way-ajax-form",
            Way::Resource => "upload-way-resource",
            Way::Dropped => "upload-way-dropped",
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
    pub selection: Option<String>,
    pub several_resource: bool,
    pub keep_on_page: bool,
    pub block_requests: bool,
    pub uploading: bool,
    pub blocked_clicks: u32,
    pub bypassing_clicks: u32,
    pub several_dropped: bool,
    pub several_images: bool,
    pub images: Vec<UploadedFile>,
    pub image: Option<UploadedFile>,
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

    /// Lists the files of a form, which it keeps none of, and says how many came.
    fn take(&mut self, files: Vec<UploadedFile>, cx: &mut EventContext<'_>, way: Way) {
        for file in &files {
            let kind = file.client_type().unwrap_or_default().to_owned();
            self.receive(file.file_name(), file.size(), &kind, way);
        }
        told(cx, files.len());
    }

    /// Lists the files a field's resource received, and says how many came.
    fn took(&mut self, files: &[ReceivedFile], cx: &mut EventContext<'_>, way: Way) {
        for file in files {
            self.receive(file.name(), file.size(), file.content_type(), way);
        }
        told(cx, files.len());
        cx.add(&RECEIVED);
    }

    /// The upload to the resource ended: the buttons start the next one.
    fn uploaded(&mut self, cx: &mut EventContext<'_>) {
        self.uploading = false;
        cx.add(&BUTTONS);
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
            several_resource: true,
            keep_on_page: true,
            several_dropped: true,
            several_images: true,
            ..UploadDemo::default()
        })
    }

    fn build(state: &UploadDemo) -> Box<dyn Component<UploadDemo>> {
        let files: Box<dyn Component<UploadDemo>> = if state.several {
            Box::new(
                FilePicker::new(
                    FilesField::new(bails::lens!(UploadDemo => files))
                        .max_files(FILE_COUNT_MAX)
                        .max_size(FILE_MAX_SIZE)
                        .max_total(MAX_SIZE),
                )
                .on_chosen(chosen)
                .handle(FILES),
            )
        } else {
            Box::new(
                FilePicker::new(FileField::new(bails::lens!(UploadDemo => file)).max_size(FILE_MAX_SIZE))
                    .on_chosen(chosen)
                    .handle(FILES),
            )
        };
        let images: Box<dyn Component<UploadDemo>> = if state.several_images {
            Box::new(
                FilePicker::new(
                    FilesField::new(bails::lens!(UploadDemo => images))
                        .max_files(FILE_COUNT_MAX)
                        .max_size(FILE_MAX_SIZE)
                        .max_total(MAX_SIZE)
                        .types(IMAGES),
                )
                .design(Design::DropZone)
                .handle(IMAGES_FIELD),
            )
        } else {
            Box::new(
                FilePicker::new(
                    FileField::new(bails::lens!(UploadDemo => image))
                        .max_size(FILE_MAX_SIZE)
                        .types(IMAGES),
                )
                .design(Design::DropZone)
                .handle(IMAGES_FIELD),
            )
        };
        Box::new(UploadView {
            layout: demo(state.frame.notifications, Demo::shown_by("upload.rs")),
            speed: ThrottlePanel::new(part(
                |frame| &frame.throttle.slowdown,
                |frame| &mut frame.throttle.slowdown,
            )),
            cases: Tabs::new("case", bails::lens!(UploadDemo => case))
                .design(antilia_widgets::tabs::Design::Pills)
                .with_children(upload_view::Cases {
                    form_case: Container::new(upload_view::cases::FormCase {
                        form: Form::new(upload_view::cases::form_case::Form {
                            description: TextField::new(bails::lens!(UploadDemo => description)).max_length(200),
                            files,
                            selection: Label::new(|state: &UploadDemo| state.selection.clone().unwrap_or_default())
                                .visible_when(|state: &UploadDemo| state.selection.is_some())
                                .with_placeholder()
                                .handle(SELECTION),
                            limits: Label::new(|_: &UploadDemo| limits()),
                            several: CheckBox::new(bails::lens!(UploadDemo => several)).on_update(
                                "change",
                                |state: &mut UploadDemo, cx| {
                                    state.selection = None;
                                    cx.add(&FILES);
                                    cx.add(&SELECTION);
                                },
                            ),
                            progress: UploadProgressBar::new().handle(PROGRESS),
                            // «Post» posts the page whole, while JavaScript is on too (#471).
                            submit: Button::new(|state: &mut UploadDemo, cx| {
                                let files = form_files(state);
                                state.take(files, cx, Way::Form);
                            })
                            .posts_page(),
                            ajax_submit: Button::new(|state: &mut UploadDemo, cx| {
                                let files = form_files(state);
                                state.take(files, cx, Way::AjaxForm);
                                state.selection = None;
                                cx.add(&FILES);
                                cx.add(&SELECTION);
                                cx.add(&RECEIVED);
                            }),
                        })
                        .on_error(|_: &mut UploadDemo, cx| refused(cx, &PROGRESS)),
                    }),
                    resource_case: Container::new(upload_view::cases::ResourceCase {
                        resource_files: field(state.several_resource, Way::Resource)
                            .on_failure(|state: &mut UploadDemo, reason, cx| {
                                logged(
                                    cx,
                                    "on_failure(state, reason, cx)",
                                    &text_with("upload-hook-upload-failure", &Args::new().with("reason", reason)),
                                );
                                state.uploaded(cx);
                            })
                            .handle(RESOURCE_FILES),
                        resource_limits: Label::new(|_: &UploadDemo| limits()),
                        several: CheckBox::new(bails::lens!(UploadDemo => several_resource))
                            .on_update("change", |_: &mut UploadDemo, cx| cx.add(&RESOURCE_FILES)),
                        keep_on_page: CheckBox::new(bails::lens!(UploadDemo => keep_on_page))
                            .on_update("change", |_: &mut UploadDemo, _| {}),
                        block_requests: CheckBox::new(bails::lens!(UploadDemo => block_requests))
                            .on_update("change", |_: &mut UploadDemo, _| {}),
                        resource_progress: UploadProgressBar::of(RESOURCE_FIELD),
                        buttons: Container::new(upload_view::cases::resource_case::Buttons {
                            upload: WidgetButton::new(|_: &UploadDemo| {
                                ButtonOptions::new(text("upload-upload"))
                                    .icon(UPLOAD)
                                    .variant(ButtonVariant::Primary)
                            })
                            .enabled_when(|state: &UploadDemo| !state.uploading)
                            .on("click", |state: &mut UploadDemo, cx| {
                                state.uploading = true;
                                cx.call("showcase.upload.clear", Vec::new());
                                start_upload(cx, RESOURCE_FIELD, state.keep_on_page, state.block_requests);
                                cx.add(&BUTTONS);
                            }),
                            cancel: WidgetButton::new(|_: &UploadDemo| {
                                ButtonOptions::new(text("upload-cancel"))
                                    .icon(XMARK)
                                    .variant(ButtonVariant::Danger)
                            })
                            .enabled_when(|state: &UploadDemo| state.uploading)
                            .on("click", |_: &mut UploadDemo, cx| cancel_upload(cx, RESOURCE_FIELD)),
                        })
                        .handle(BUTTONS),
                        blocked: request_button("upload-blocked", |state| &mut state.blocked_clicks, BLOCKED_COUNT),
                        blocked_count: Label::new(|state: &UploadDemo| clicks(state.blocked_clicks))
                            .handle(BLOCKED_COUNT),
                        bypassing: request_button(
                            "upload-bypassing",
                            |state| &mut state.bypassing_clicks,
                            BYPASSING_COUNT,
                        ),
                        bypassing_count: Label::new(|state: &UploadDemo| clicks(state.bypassing_clicks))
                            .handle(BYPASSING_COUNT),
                    }),
                    drop_case: Container::new(upload_view::cases::DropCase {
                        several_dropped: CheckBox::new(bails::lens!(UploadDemo => several_dropped))
                            .on_update("change", |_: &mut UploadDemo, cx| cx.add(&DROP_FILES)),
                        drop_files: field(state.several_dropped, Way::Dropped)
                            .design(Design::DropZone)
                            .at_once()
                            .handle(DROP_FILES),
                        drop_progress: UploadProgressBar::of(DROP_FIELD),
                        several_images: CheckBox::new(bails::lens!(UploadDemo => several_images))
                            .on_update("change", |_: &mut UploadDemo, cx| cx.add(&IMAGES_FIELD)),
                        drop_form: Form::new(upload_view::cases::drop_case::DropForm {
                            images,
                            drop_form_progress: UploadProgressBar::new().handle(DROP_FORM_PROGRESS),
                            send: Button::new(|state: &mut UploadDemo, cx| {
                                let images: Vec<UploadedFile> =
                                    state.images.drain(..).chain(state.image.take()).collect();
                                state.take(images, cx, Way::DroppedInForm);
                                cx.add(&IMAGES_FIELD);
                                cx.add(&RECEIVED);
                            }),
                        })
                        .on_error(|_: &mut UploadDemo, cx| {
                            refused(cx, &DROP_FORM_PROGRESS);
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
            .handle(RECEIVED),
        })
    }
}

/// The files of the form case, one or several.
fn form_files(state: &mut UploadDemo) -> Vec<UploadedFile> {
    state.files.drain(..).chain(state.file.take()).collect()
}

/// Shows in the bar that carries `bar` why the server refused the files of its form.
fn refused(cx: &mut EventContext<'_>, bar: &Handle) {
    let why = cx
        .messages()
        .iter()
        .find(|message| message.level() == Level::Error)
        .and_then(|message| cx.message_text(message).ok())
        .unwrap_or_else(|| text("upload-refused"));
    fail_upload(cx, bar, &why);
    cx.add(&NOTIFICATIONS);
}

/// Tells what the browser said of the files chosen, before sending any.
fn chosen(state: &mut UploadDemo, files: &[ChosenFile], cx: &mut EventContext<'_>) {
    let size: u64 = files.iter().map(ChosenFile::size).sum();
    let too_much =
        files.len() > FILE_COUNT_MAX || size > MAX_SIZE || files.iter().any(|file| file.size() > FILE_MAX_SIZE);
    let args = Args::new().with("count", files.len()).with("size", size_of(size));
    state.selection = Some(text_with(
        if too_much {
            "upload-selection-too-much"
        } else {
            "upload-selection"
        },
        &args,
    ));
    cx.add(&SELECTION);
}

/// A field sending its files to its resource, which lists them as coming `way`.
fn field(several: bool, way: Way) -> UploadToResourceField<UploadDemo> {
    let hooked = way == Way::Resource;
    UploadToResourceField::new()
        .several(several)
        .max_files(FILE_COUNT_MAX)
        .max_size(FILE_MAX_SIZE)
        .max_total(MAX_SIZE)
        .on_success(move |state: &mut UploadDemo, files, cx| {
            state.took(files, cx, way);
            if hooked {
                logged(
                    cx,
                    "on_success(state, files, cx)",
                    &text_with("upload-hook-upload-success", &Args::new().with("count", files.len())),
                );
                state.uploaded(cx);
            }
        })
        .on_cancel(move |state: &mut UploadDemo, cx| {
            cx.notify_with(Notification::new(Level::Info, text("upload-canceled")));
            if hooked {
                logged(cx, "on_cancel(state, cx)", &text("upload-hook-upload-canceled"));
                state.uploaded(cx);
            }
        })
}

/// Logs that the server called `hook` of the field, which tells `said`.
fn logged(cx: &mut EventContext<'_>, hook: &str, said: &str) {
    cx.call(
        "showcase.upload.hook",
        vec![text("upload-hook-server").into(), hook.into(), said.into()],
    );
}

/// A small button counting its clicks, which an upload's guard stops or lets go.
fn request_button(
    label: &'static str,
    count: fn(&mut UploadDemo) -> &mut u32,
    counted: Handle,
) -> impl Component<UploadDemo> {
    WidgetButton::new(move |_: &UploadDemo| ButtonOptions::new(text(label)).size(ButtonSize::Small)).on(
        "click",
        move |state: &mut UploadDemo, cx| {
            *count(state) += 1;
            cx.add(&counted);
        },
    )
}

/// How often a button was clicked.
fn clicks(count: u32) -> String {
    text_with("upload-clicks", &Args::new().with("count", count))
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
fn limits() -> String {
    text_with(
        "upload-limits",
        &Args::new()
            .with("count", FILE_COUNT_MAX)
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
