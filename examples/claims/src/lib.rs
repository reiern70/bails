//! The claims: a repair claim says what broke, with a photo of it and, if the user likes, attachments, in Bails' own
//! file fields (#177), which post their files with the form, by Ajax or without the client:
//!
//! - the photo, a [`FileField`]: one PNG or JPEG image of up to 5 MB, required;
//! - the attachments, a [`FilesField`]: up to five PDF, text or image files of up to 10 MB each and 20 MB together.
//!
//! Their limits travel signed with their controls, so Bails refuses a file as its bytes come, as too large or of a
//! kind the field does not take, told by its first bytes and not by its name, and the field shows why. The files the
//! form takes wait in memory, or on disk when they are larger, for the request alone; the handler moves them into the
//! claims' folder under names of its own, never the user's, and whatever it leaves is deleted when the request ends.
//! While an Ajax submit sends the files, the form's [`UploadProgress`] shows how much of them went, and the veil
//! waits for the last byte.
//!
//! The resumable uploader of Advanced Widgets (`antilia-widgets`, the `album` example) sends large files in pieces that
//! survive a broken connection; these fields send them whole with the form, with nothing more than Bails.
//!
//! `main.rs` serves the application on Axum, and `tests/claims.rs` drives it with the tester.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use bails::asset::Asset;
use bails::component::{child_of, for_each_child_of};
use bails::form::{FileType, FilesField, UploadedFile};
use bails::{
    App, Button, Child, Children, Component, ComponentExt, Container, EventContext, FeedbackPanel, FileField, Form,
    Head, Label, ListView, Markup, Mode, Page, PageContext, RenderContext, Result, TextField, Texts, UploadProgress,
    WithChildren, lens, template,
};
use serde::{Deserialize, Serialize};

#[template("page.html")]
struct PageView;

/// The page's style sheet, served by the application with a hash of its content in its URL.
pub static STYLE: Asset = Asset::new("claims/page.css", "text/css; charset=utf-8", include_bytes!("page.css"));

/// The largest a photo may be: 5 MB.
pub const PHOTO_SIZE: u64 = 5 * 1024 * 1024;

/// The largest an attachment may be: 10 MB.
pub const ATTACHMENT_SIZE: u64 = 10 * 1024 * 1024;

/// The largest the attachments may be together: 20 MB.
pub const ATTACHMENTS_SIZE: u64 = 20 * 1024 * 1024;

/// The most attachments a claim has.
pub const ATTACHMENTS: usize = 5;

/// A claim sent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    /// What broke.
    pub what: String,
    /// What the page says of its files: each one's name, kind and size.
    pub files: String,
}

/// The page's state: the claim being written, and those sent.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Claims {
    /// What broke.
    pub what: String,
    /// The photo, while the form is sent.
    pub photo: Option<UploadedFile>,
    /// The attachments, likewise.
    pub attachments: Vec<UploadedFile>,
    /// The claims sent, the last sent last.
    pub sent: Vec<Sent>,
}

/// Where the handler keeps the files, a request's extension.
#[derive(Clone, Debug)]
pub struct Folder(pub PathBuf);

/// A size in bytes as people read it: `512 B`, `33 KB`, `2.5 MB`.
fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", bytes.div_ceil(1024)),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

/// What the page says of `file`: its name, as the browser told it, cleaned to be shown; its kind, as its bytes tell;
/// and its size.
fn shown(file: &UploadedFile) -> String {
    let kind = file.file_type().map_or("?", |kind| match kind {
        FileType::Png => "PNG",
        FileType::Jpeg => "JPEG",
        FileType::Gif => "GIF",
        FileType::Webp => "WebP",
        FileType::Pdf => "PDF",
        FileType::Zip => "ZIP",
        FileType::Text => "text",
    });
    format!("{} ({kind}, {})", file.file_name(), size(file.size()))
}

/// The extension of the files of `kind` in the claims' folder.
fn extension(kind: Option<FileType>) -> &'static str {
    match kind {
        Some(FileType::Png) => "png",
        Some(FileType::Jpeg) => "jpg",
        Some(FileType::Gif) => "gif",
        Some(FileType::Webp) => "webp",
        Some(FileType::Pdf) => "pdf",
        Some(FileType::Zip) => "zip",
        Some(FileType::Text) => "txt",
        None => "bin",
    }
}

/// The page, at `/`.
pub struct ClaimsPage;

impl Page for ClaimsPage {
    type Params = ();
    type State = Claims;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Claims> {
        Ok(Claims::default())
    }

    fn build(_claims: &Claims) -> Box<dyn Component<Claims>> {
        Box::new(PageView {
            page: Body(page_view::Page {
                messages: FeedbackPanel::new(),
                form: Form::new(page_view::page::Form {
                    what: TextField::new(lens!(Claims => what)).required(),
                    photo: FileField::new(lens!(Claims => photo))
                        .required()
                        .max_size(PHOTO_SIZE)
                        .types(&[FileType::Png, FileType::Jpeg]),
                    attachments: FilesField::new(lens!(Claims => attachments))
                        .max_files(ATTACHMENTS)
                        .max_size(ATTACHMENT_SIZE)
                        .max_total(ATTACHMENTS_SIZE)
                        .types(&[FileType::Pdf, FileType::Text, FileType::Png, FileType::Jpeg]),
                    save: Button::new(send),
                    sent: UploadProgress::new(),
                }),
                claims: Container::new(page_view::page::Claims {
                    none: Container::empty().visible_when(|claims: &Claims| claims.sent.is_empty()),
                    rows: ListView::new(
                        |claims: &Claims| (0..claims.sent.len()).rev().collect::<Vec<_>>(),
                        |at: usize| page_view::page::claims::Rows {
                            what: Label::new(move |claims: &Claims| claims.sent[at].what.clone()),
                            files: Label::new(move |claims: &Claims| claims.sent[at].files.clone()),
                        },
                    ),
                }),
            }),
        })
    }
}

/// Sends the claim: moves its files into the claims' folder under names of the handler's own, lists it, and empties
/// the form. By Ajax, the answer updates the form, the messages and the claims.
fn send(claims: &mut Claims, cx: &mut EventContext<'_>) {
    let Some(Folder(folder)) = cx.extension::<Folder>() else {
        cx.error("The claims have nowhere to keep their files.");
        return;
    };
    let folder = folder.clone();
    let number = claims.sent.len() + 1;
    let files: Vec<UploadedFile> = claims
        .photo
        .take()
        .into_iter()
        .chain(claims.attachments.drain(..))
        .collect();
    let mut listed = Vec::new();
    for (at, file) in files.iter().enumerate() {
        match keep(file, &folder, number, at) {
            Ok(()) => listed.push(shown(file)),
            Err(error) => cx.error(format!("{} could not be kept: {error}", file.file_name())),
        }
    }
    claims.sent.push(Sent {
        what: std::mem::take(&mut claims.what),
        files: listed.join(", "),
    });
    cx.success("The claim was sent.");
    if cx.is_ajax() {
        cx.add("page:messages");
        cx.add("page:form");
        cx.add("page:claims");
    }
}

/// Moves `file`, the `at`-th of claim `number`, into `folder`, as `claim-<number>-<at>.<extension>`, its extension
/// that of its kind; the next free name when one is taken, as after the application started again.
fn keep(file: &UploadedFile, folder: &Path, number: usize, at: usize) -> io::Result<()> {
    let extension = extension(file.file_type());
    for again in 0.. {
        let name = match again {
            0 => format!("claim-{number}-{at}.{extension}"),
            _ => format!("claim-{number}-{at}-{again}.{extension}"),
        };
        match file.persist(folder.join(name)) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            kept => return kept,
        }
    }
    unreachable!("a name is free")
}

/// The page's `<body>`, which asks for the page's style sheet.
struct Body<C>(C);

impl<C> WithChildren for Body<C> {
    type Children = C;
}

impl<C: Children<Claims>> Component<Claims> for Body<C> {
    fn render(&self, markup: &Markup, claims: &Claims, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &self.0, claims)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _claims: &Claims, id: &str) -> Option<Child<'a, Claims>> {
        child_of(markup, &self.0, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _claims: &Claims,
        visit: &mut dyn FnMut(&str, Child<'_, Claims>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.0, visit)
    }

    fn head(&self, _claims: &Claims, head: &mut Head<'_>) -> Result<()> {
        head.style(STYLE.url());
        Ok(())
    }
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page. It keeps the files sent under `folder`, and serves the page's style sheet.
pub fn app(mode: Mode, folder: &Path) -> io::Result<App> {
    let texts = Texts::builder()
        .add("en", "")
        .add_template("page", "en", include_str!("../texts/en/page.ftl"))
        .build()
        .expect("the claims' texts read");
    fs::create_dir_all(folder)?;
    Ok(App::builder()
        .mount::<ClaimsPage>("/")
        .texts(texts)
        .extension(Folder(folder.to_owned()))
        .asset(&STYLE)
        .mode(mode)
        .build())
}
