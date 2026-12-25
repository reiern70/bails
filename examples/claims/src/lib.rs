//! The claims: a repair claim says what broke, with a photo of it and, if the user likes, attachments, in Bails' own
//! file fields (#177), which post their files with the form, by Ajax or without the client:
//!
//! - the photo, a [`FileField`]: one PNG or JPEG image of up to 5 MB, required;
//! - the attachments, a [`FilesField`]: up to five PDF, text or image files of up to 10 MB each and 20 MB together.
//!
//! Their limits travel signed with their controls, so Bails refuses a file as its bytes come, as too large or of a
//! kind the field does not take, told by its first bytes and not by its name, and the field shows why. The files the
//! form takes wait in memory, or on disk when they are larger, for the request alone; the handler moves them into the
//! claims' [`Folder`] under names of its own, never the user's, and whatever it leaves is deleted when the request
//! ends. A folder may have a limit of bytes: a file past it is not kept, and the page says why. The examples' site
//! gives each visitor a folder of its own, with a limit, which takes the place of the application's (#200).
//! While an Ajax submit sends the files, the form's [`UploadProgress`] shows how much of them went, and the veil
//! waits for the last byte.
//!
//! The resumable uploader of Advanced Widgets (`antilia-widgets`, the `album` example) sends large files in pieces that
//! survive a broken connection; these fields send them whole with the form, with nothing more than Bails.
//!
//! The page and the fields' messages speak English, Spanish, French and German (#224). A template's attribute can't be
//! a text yet (#242), so the progress's `aria-label` is set from the code.
//!
//! `main.rs` serves the application on Axum, and `tests/claims.rs` drives it with the tester.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use antilia_widgets::WidgetTextsExt;

use bails::asset::Asset;
use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::form::{FileType, FilesField, FormTextsExt, UploadedFile};
use bails::{
    App, AppBuilder, Args, Button, Child, Children, Component, ComponentExt, Container, EventContext, FeedbackPanel,
    FileField, Form, Handle, Head, Label, ListView, Markup, Mode, Page, PageContext, RenderContext, Result, TextField,
    Texts, UploadProgress, WithChildren, lens, template,
};
use serde::{Deserialize, Serialize};
use site_bar::{SiteBar, SiteBarExt, SiteBarTextsExt};

const MESSAGES: Handle = Handle::new();
const FORM: Handle = Handle::new();
const CLAIMS: Handle = Handle::new();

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

/// Where the handler keeps the files, a request's extension, and the most bytes they may take there. Clones are the
/// same folder: one handler at a time moves files into it, so that two cannot pass its limit together.
#[derive(Clone, Debug)]
pub struct Folder {
    path: PathBuf,
    limit: Option<u64>,
    moving: Arc<Mutex<()>>,
}

impl Folder {
    /// The folder at `path`, which must be there, without a limit.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            limit: None,
            moving: Arc::default(),
        }
    }

    /// The same folder, whose files may take `bytes` at most together: a file that would pass it is not kept.
    pub fn with_limit(mut self, bytes: u64) -> Self {
        self.limit = Some(bytes);
        self
    }

    /// Where it is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The most bytes its files may take together, if any.
    pub fn limit(&self) -> Option<u64> {
        self.limit
    }

    /// The bytes its files take, those directly in it.
    pub fn used(&self) -> io::Result<u64> {
        let mut used = 0;
        for entry in fs::read_dir(&self.path)? {
            let metadata = entry?.metadata()?;
            if metadata.is_file() {
                used += metadata.len();
            }
        }
        Ok(used)
    }
}

/// A size in bytes as people read it: `512 B`, `33 KB`, `2.5 MB`.
fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", bytes.div_ceil(1024)),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

/// What the page says of `file`, in the event's language: its name, as the browser told it, cleaned to be shown; its
/// kind, as its bytes tell; and its size.
fn shown(cx: &EventContext<'_>, file: &UploadedFile) -> String {
    let kind = match file.file_type() {
        Some(FileType::Png) => "PNG".to_owned(),
        Some(FileType::Jpeg) => "JPEG".to_owned(),
        Some(FileType::Gif) => "GIF".to_owned(),
        Some(FileType::Webp) => "WebP".to_owned(),
        Some(FileType::Pdf) => "PDF".to_owned(),
        Some(FileType::Zip) => "ZIP".to_owned(),
        Some(FileType::Text) => told(cx, "kind-text", &Args::new()),
        None => "?".to_owned(),
    };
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
                site_bar: SiteBar::new(),
                messages: FeedbackPanel::new().handle(MESSAGES),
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
                })
                .handle(FORM),
                claims: Container::new(page_view::page::Claims {
                    none: Container::empty().visible_when(|claims: &Claims| claims.sent.is_empty()),
                    rows: ListView::new(
                        |claims: &Claims| (0..claims.sent.len()).rev().collect::<Vec<_>>(),
                        |at: usize| page_view::page::claims::Rows {
                            what: Label::new(move |claims: &Claims| claims.sent[at].what.clone()),
                            files: Label::new(move |claims: &Claims| claims.sent[at].files.clone()),
                        },
                    ),
                })
                .handle(CLAIMS),
            })
            .with_markup_id(),
        })
    }
}

/// Sends the claim: moves its files into the claims' folder under names of the handler's own, lists it, and empties
/// the form. A file past the folder's limit, or one that could not be moved, is not kept, and is deleted with the
/// request. By Ajax, the answer updates the form, the messages and the claims.
fn send(claims: &mut Claims, cx: &mut EventContext<'_>) {
    let Some(folder) = cx.extension::<Folder>() else {
        let nowhere = told(cx, "nowhere", &Args::new());
        cx.error(nowhere);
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
    // One handler at a time moves files into the folder, so that two cannot pass its limit together.
    let _moving = folder.moving.lock().unwrap_or_else(PoisonError::into_inner);
    let mut used = None;
    let mut listed = Vec::new();
    for (at, file) in files.iter().enumerate() {
        match keep(file, &folder, number, at, &mut used) {
            Ok(()) => listed.push(shown(cx, file)),
            Err(not_kept) => {
                let args = Args::new().with("file", file.file_name().to_owned());
                let refused = match not_kept {
                    NotKept::Full(most) => told(cx, "full", &args.with("most", size(most))),
                    NotKept::Failed(error) => told(cx, "not-kept", &args.with("reason", error.to_string())),
                };
                cx.error(refused);
            }
        }
    }
    claims.sent.push(Sent {
        what: std::mem::take(&mut claims.what),
        files: listed.join(", "),
    });
    let sent = told(cx, "sent", &Args::new());
    cx.success(sent);
    if cx.is_ajax() {
        cx.add(&MESSAGES);
        cx.add(&FORM);
        cx.add(&CLAIMS);
    }
}

/// The text `key` with `args` in the event's language; the key itself when there is no such text.
fn told(cx: &EventContext<'_>, key: &str, args: &Args) -> String {
    cx.text_with(key, args).unwrap_or_else(|_| key.to_owned())
}

/// Why a file was not kept.
enum NotKept {
    /// It would pass the folder's limit, this many bytes.
    Full(u64),
    /// It could not be moved.
    Failed(io::Error),
}

/// Moves `file`, the `at`-th of claim `number`, into `folder`, as `claim-<number>-<at>.<extension>`, its extension
/// that of its kind; the next free name when one is taken, as after the application started again. Only when it fits
/// within the folder's limit with the bytes its files take, `used`, which it reads the first time and counts on.
fn keep(
    file: &UploadedFile,
    folder: &Folder,
    number: usize,
    at: usize,
    used: &mut Option<u64>,
) -> std::result::Result<(), NotKept> {
    if let Some(limit) = folder.limit {
        let now = match *used {
            Some(used) => used,
            None => folder.used().map_err(NotKept::Failed)?,
        };
        if now.saturating_add(file.size()) > limit {
            return Err(NotKept::Full(limit));
        }
        *used = Some(now + file.size());
    }
    let extension = extension(file.file_type());
    for again in 0.. {
        let name = match again {
            0 => format!("claim-{number}-{at}.{extension}"),
            _ => format!("claim-{number}-{at}-{again}.{extension}"),
        };
        match file.persist(folder.path.join(name)) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            kept => return kept.map_err(NotKept::Failed),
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

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    fn head(&self, _claims: &Claims, head: &mut Head<'_>) -> Result<()> {
        head.style(STYLE.url());
        Ok(())
    }
}

/// The texts of the application and its page, the form messages, and the bar's on top of the page and the
/// widgets' it shows, in English, Spanish, French and German.
pub fn texts() -> Texts {
    Texts::builder()
        .form_texts(&["en", "es", "fr", "de"])
        .site_bar_texts(&["en", "es", "fr", "de"])
        .widget_texts(&["en", "es", "fr", "de"])
        .add("en", include_str!("../texts/en.ftl"))
        .add("es", include_str!("../texts/es.ftl"))
        .add("fr", include_str!("../texts/fr.ftl"))
        .add("de", include_str!("../texts/de.ftl"))
        .add_template("page", "en", include_str!("../texts/en/page.ftl"))
        .add_template("page", "es", include_str!("../texts/es/page.ftl"))
        .add_template("page", "fr", include_str!("../texts/fr/page.ftl"))
        .add_template("page", "de", include_str!("../texts/de/page.ftl"))
        .default_language("en")
        .build()
        .expect("the claims' texts read")
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page. It keeps the files sent under `folder`, has [`texts`], and serves the page's style sheet.
pub fn app(mode: Mode, folder: &Path) -> io::Result<App> {
    fs::create_dir_all(folder)?;
    Ok(builder(mode, Some(Folder::new(folder))).build())
}

/// What [`app`] is built from, for a server that sets its own stores and limits before it builds it, as the
/// examples' site does (#175): the files sent kept in `folder`, in whose place a request's own [`Folder`] is taken, as
/// the site gives each visitor's (#200). Without a folder, a request that brings none keeps no file.
pub fn builder(mode: Mode, folder: Option<Folder>) -> AppBuilder {
    let builder = App::builder()
        .mount::<ClaimsPage>("/")
        .texts(texts())
        // The bar on top of the page on the examples' site (#222).
        .site_bar()
        .asset(&STYLE)
        .mode(mode);
    match folder {
        Some(folder) => builder.extension(folder),
        None => builder,
    }
}
