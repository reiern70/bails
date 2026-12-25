//! The album: a title, photos and a note, whose files the resumable uploader of Advanced Widgets sends to the server in
//! pieces over tus (#66), written by the server and driven by a small module (#229). Each file shows its progress,
//! pauses and resumes, and goes on where it stopped after a broken connection, even from a page loaded again. The
//! server checks each piece against the field's grant: the size, the type, told by the content and not by the name, and
//! the number of files; a file refused says why in the uploader.
//!
//! - the photos, up to four images, PNG, JPEG, GIF or WebP, of up to 8 MiB each, and at least one;
//! - the notes, one text file of up to 64 KiB, if any.
//!
//! The form's handler moves the files into the album's [`Folder`] and lists them; a refused form keeps the files sent,
//! and is updated by Ajax, so the uploads still going go on. A folder may have a limit of bytes: a file past it is not
//! kept, and the page says why. The examples' site gives each visitor a folder of its own, with a limit, which takes
//! the place of the application's (#200). Without JavaScript, the form sends the files whole with the submit, with the
//! same checks. The page's theme, light, dark or the browser's, is kept in its state and written on its `<body>`, which
//! an Ajax answer updates whole when the theme changes: the uploader goes on in the new theme (#104); it starts as the
//! one chosen on the examples' site, whose bar shows and changes it too.
//!
//! The page, its messages and the uploader speak English, Spanish, French and German (#224).
//!
//! `main.rs` serves the application on Axum, and `tests/album.rs` drives it with the tester.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use antilia_widgets::upload::{DiskStore, FileType, Upload, UploadField, Uploads, UploadsExt};
use antilia_widgets::{Theme, WidgetTextsExt, WidgetsExt};
use bails::asset::Asset;
use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::form::FormTextsExt;
use bails::{
    App, AppBuilder, Args, Button, Child, Children, Component, ComponentExt, Container, EventContext, FeedbackPanel,
    Form, Handle, Head, Label, Link, ListView, Markup, Mode, Page, PageContext, RenderContext, Result, TextField,
    Texts, WithChildren, lens, template,
};
use serde::{Deserialize, Serialize};
use site_bar::{SiteBar, SiteBarExt, SiteBarTextsExt, SiteLook};

const FORM: Handle = Handle::new();
const MESSAGES: Handle = Handle::new();
const PAGE: Handle = Handle::new();

#[template("page.html")]
struct PageView;

/// The page's style sheet, served by the application with a hash of its content in its URL.
pub static STYLE: Asset = Asset::new("album/page.css", "text/css; charset=utf-8", include_bytes!("page.css"));

/// The largest a photo may be: 8 MiB.
pub const PHOTO_SIZE: u64 = 8 * 1024 * 1024;

/// The largest the notes may be: 64 KiB.
pub const NOTES_SIZE: u64 = 64 * 1024;

/// The bytes the uploader sends in one piece: 256 KiB, so a photo shows its progress.
pub const PIECE: u64 = 256 * 1024;

/// A file the album kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    /// The title of the album it was saved with.
    pub album: String,
    /// What the page says of it: its name, its type and its size.
    pub file: String,
}

/// The page's state.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Album {
    /// The page's theme.
    pub theme: Theme,
    /// The album's title.
    pub title: String,
    /// The photos the uploader finished, until the form is saved.
    pub photos: Vec<Upload>,
    /// The notes, likewise.
    pub notes: Vec<Upload>,
    /// The files kept, the last saved last.
    pub kept: Vec<Kept>,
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

/// The page, at `/`.
pub struct AlbumPage;

impl Page for AlbumPage {
    type Params = ();
    type State = Album;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Album> {
        Ok(Album {
            // The theme the visitor chose on the examples' site, else the browser's.
            theme: SiteLook::of(cx).theme,
            ..Album::default()
        })
    }

    fn build(_album: &Album) -> Box<dyn Component<Album>> {
        Box::new(PageView {
            page: Body(page_view::Page {
                // The page keeps its own theme, which the bar shows and changes too.
                site_bar: SiteBar::new().keeps_theme(lens!(Album => theme)),
                light: theme(Theme::DEFAULT),
                dark: theme(Theme::DARK),
                browser: theme(Theme::BROWSER),
                messages: FeedbackPanel::new().handle(MESSAGES),
                form: Form::new(page_view::page::Form {
                    title: TextField::new(lens!(Album => title)).required(),
                    photos: UploadField::new(lens!(Album => photos))
                        .required()
                        .max_files(4)
                        .max_size(PHOTO_SIZE)
                        .types(&[FileType::Png, FileType::Jpeg, FileType::Gif, FileType::Webp]),
                    notes: UploadField::new(lens!(Album => notes))
                        .max_size(NOTES_SIZE)
                        .types(&[FileType::Text]),
                    save: Button::new(save),
                })
                // A refused form is updated by Ajax, with its messages, so the uploads going go on; without
                // JavaScript the page loads whole, as after a submit that passes.
                .on_error(|_: &mut Album, cx| {
                    cx.add(&FORM);
                    cx.add(&MESSAGES);
                })
                .handle(FORM),
                kept: Container::new(page_view::page::Kept {
                    empty: Container::empty().visible_when(|album: &Album| album.kept.is_empty()),
                    rows: ListView::new(
                        |album: &Album| (0..album.kept.len()).rev().collect::<Vec<_>>(),
                        |at: usize| page_view::page::kept::Rows {
                            album: Label::new(move |album: &Album| album.kept[at].album.clone()),
                            file: Label::new(move |album: &Album| album.kept[at].file.clone()),
                        },
                    ),
                }),
            })
            // The theme's links update the whole `<body>`, which carries its id for that (#140).
            .handle(PAGE),
        })
    }
}

/// Saves the album: moves each file the uploader finished into the album's folder, under its id, since its name is the
/// user's, and lists it. A file past the folder's limit, or one that could not be moved, is not kept, and its bytes
/// leave the uploads' store.
fn save(album: &mut Album, cx: &mut EventContext<'_>) {
    let (Some(uploads), Some(folder)) = (cx.extension::<Uploads>(), cx.extension::<Folder>()) else {
        let nowhere = told(cx, "nowhere", &Args::new());
        cx.error(nowhere);
        return;
    };
    let (uploads, folder) = (uploads.clone(), folder.clone());
    let files: Vec<Upload> = album.photos.drain(..).chain(album.notes.drain(..)).collect();
    // One handler at a time moves files into the folder, so that two cannot pass its limit together.
    let _moving = folder.moving.lock().unwrap_or_else(PoisonError::into_inner);
    let mut used = None;
    for upload in files {
        match keep(&uploads, &folder, &upload, &mut used) {
            Ok(()) => album.kept.push(Kept {
                album: album.title.clone(),
                file: format!("{} ({}, {})", upload.name(), upload.content_type(), size(upload.size())),
            }),
            Err(not_kept) => {
                let _ = uploads.delete(&upload);
                let args = Args::new().with("file", upload.name().to_owned());
                let refused = match not_kept {
                    NotKept::Full(most) => told(cx, "full", &args.with("most", size(most))),
                    NotKept::Failed(error) => told(cx, "not-kept", &args.with("reason", error.to_string())),
                };
                cx.error(refused);
            }
        }
    }
    let saved = told(cx, "saved", &Args::new());
    cx.success(saved);
}

/// Why a file was not kept.
enum NotKept {
    /// It would pass the folder's limit, this many bytes.
    Full(u64),
    /// It could not be moved.
    Failed(io::Error),
}

/// Moves `upload` into `folder`, under its id, when it fits within the folder's limit with the bytes its files take,
/// `used`, which it reads the first time and counts on.
fn keep(
    uploads: &Uploads,
    folder: &Folder,
    upload: &Upload,
    used: &mut Option<u64>,
) -> std::result::Result<(), NotKept> {
    if let Some(limit) = folder.limit {
        let now = match *used {
            Some(used) => used,
            None => folder.used().map_err(NotKept::Failed)?,
        };
        if now.saturating_add(upload.size()) > limit {
            return Err(NotKept::Full(limit));
        }
        *used = Some(now + upload.size());
    }
    uploads
        .persist(upload, &folder.path.join(upload.id().as_str()))
        .map_err(NotKept::Failed)
}

/// The text `key` with `args` in the event's language; the key itself when there is no such text.
fn told(cx: &EventContext<'_>, key: &str, args: &Args) -> String {
    cx.text_with(key, args).unwrap_or_else(|_| key.to_owned())
}

/// The link that gives the page `chosen` theme, disabled while it has it. The answer updates the whole `<body>`: the
/// client morphs it, and leaves the uploader alone, since its version stays the same; it goes on in the new theme.
fn theme(chosen: Theme) -> impl Component<Album> {
    let current = chosen.clone();
    Link::new(move |album: &mut Album, cx| {
        album.theme = chosen.clone();
        cx.add(&PAGE);
    })
    .enabled_when(move |album: &Album| album.theme != current)
}

/// The page's `<body>`, in the page's theme and in the look the visitor chose on the examples' site, which asks for the
/// page's style sheet. The site's bar writes the look on `<html>`, but a look's colors follow the theme only on an
/// element that is in both, such as daisyUI's buttons.
struct Body<C>(C);

impl<C> WithChildren for Body<C> {
    type Children = C;
}

impl<C: Children<Album>> Component<Album> for Body<C> {
    fn render(&self, markup: &Markup, album: &Album, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.append_attribute("class", &album.theme.classes(), " ");
        let look = cx.page_context().map(SiteLook::of).unwrap_or_default().look;
        cx.append_attribute("class", &look.element_classes(), " ");
        cx.render_element(markup, &self.0, album)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _album: &Album, id: &str) -> Option<Child<'a, Album>> {
        child_of(markup, &self.0, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _album: &Album,
        visit: &mut dyn FnMut(&str, Child<'_, Album>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.0, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    fn head(&self, _album: &Album, head: &mut Head<'_>) -> Result<()> {
        head.style(STYLE.url());
        Ok(())
    }
}

/// The texts of the application and its page, the widgets' and the bar's on top of the page, in English, Spanish,
/// French and German.
pub fn texts() -> Texts {
    Texts::builder()
        .form_texts(&["en", "es", "fr", "de"])
        .widget_texts(&["en", "es", "fr", "de"])
        .site_bar_texts(&["en", "es", "fr", "de"])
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
        .expect("the album's texts read")
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page. It keeps the pieces of the uploads under `folder/incoming` and the files saved under
/// `folder/album`, has [`texts`], and serves the widgets' scripts and style sheets, and the page's.
pub fn app(mode: Mode, folder: &Path) -> io::Result<App> {
    let uploads = Uploads::builder(DiskStore::new(folder.join("incoming"))?)
        .chunk_size(PIECE)
        .build();
    let kept = folder.join("album");
    fs::create_dir_all(&kept)?;
    Ok(builder(mode, uploads, Some(Folder::new(kept))).build())
}

/// What [`app`] is built from, for a server that keeps the uploads elsewhere and sets its own stores and limits before
/// it builds it, as the examples' site does (#175): the pieces of the uploads in `uploads`, which must send them in
/// pieces of [`PIECE`] at most, and the files saved in `folder`, in whose place a request's own [`Folder`] is taken, as
/// the site gives each visitor's (#200). Without a folder, a request that brings none keeps no file.
pub fn builder(mode: Mode, uploads: Uploads, folder: Option<Folder>) -> AppBuilder {
    let builder = App::builder()
        .mount::<AlbumPage>("/")
        .texts(texts())
        .widgets()
        // The bar on top of the page on the examples' site (#222).
        .site_bar()
        .uploads("/uploads", uploads)
        .asset(&STYLE)
        .mode(mode);
    match folder {
        Some(folder) => builder.extension(folder),
        None => builder,
    }
}
