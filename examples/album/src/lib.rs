//! The album: a title, photos and a note, whose files the resumable uploader of Advanced Widgets sends to the server in
//! pieces over tus (#66), drawn in the browser by `@antilia/core`. Each file shows its progress, pauses and resumes,
//! and goes on where it stopped after a broken connection, even from a page loaded again. The server checks each
//! piece against the field's grant: the size, the type, told by the content and not by the name, and the number of
//! files; a file refused says why in the uploader.
//!
//! - the photos, up to four images, PNG, JPEG, GIF or WebP, of up to 8 MiB each, and at least one;
//! - the notes, one text file of up to 64 KiB, if any.
//!
//! The form's handler moves the files into the album's folder and lists them; a refused form keeps the files sent.
//! When the uploader does not start, the form sends the files whole with the submit, with the same checks. The page's
//! theme, light, dark or the browser's, is kept in its state and written on its `<body>`, which an Ajax answer updates
//! whole when the theme changes: the uploader goes on in the new theme (#104).
//!
//! The page, its messages and the uploader speak English, Spanish, French and German (#224).
//!
//! `main.rs` serves the application on Axum, and `tests/album.rs` drives it with the tester.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use antilia_widgets::upload::{DiskStore, FileType, Upload, UploadField, Uploads, UploadsExt};
use antilia_widgets::{Theme, WidgetTextsExt, WidgetsExt};
use bails::asset::Asset;
use bails::component::{child_of, for_each_child_of};
use bails::{
    App, Args, Button, Child, Children, Component, ComponentExt, Container, EventContext, FeedbackPanel, Form, Head,
    Label, Link, ListView, Markup, Mode, Page, PageContext, RenderContext, Result, TextField, Texts, WithChildren,
    lens, template,
};
use serde::{Deserialize, Serialize};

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

/// The page, at `/`.
pub struct AlbumPage;

impl Page for AlbumPage {
    type Params = ();
    type State = Album;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Album> {
        Ok(Album {
            theme: Theme::BROWSER,
            ..Album::default()
        })
    }

    fn build(_album: &Album) -> Box<dyn Component<Album>> {
        Box::new(PageView {
            page: Body(page_view::Page {
                light: theme(Theme::DEFAULT),
                dark: theme(Theme::DARK),
                browser: theme(Theme::BROWSER),
                messages: FeedbackPanel::new(),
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
                }),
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
            }),
        })
    }
}

/// Saves the album: moves each file the uploader finished into the album's folder, under its id, since its name is the
/// user's, and lists it.
fn save(album: &mut Album, cx: &mut EventContext<'_>) {
    let (Some(uploads), Some(Folder(folder))) = (cx.extension::<Uploads>(), cx.extension::<Folder>()) else {
        let nowhere = told(cx, "nowhere", &Args::new());
        cx.error(nowhere);
        return;
    };
    let (uploads, folder) = (uploads.clone(), folder.clone());
    let files: Vec<Upload> = album.photos.drain(..).chain(album.notes.drain(..)).collect();
    for upload in files {
        match uploads.persist(&upload, &folder.join(upload.id().as_str())) {
            Ok(()) => album.kept.push(Kept {
                album: album.title.clone(),
                file: format!("{} ({}, {})", upload.name(), upload.content_type(), size(upload.size())),
            }),
            Err(error) => {
                let args = Args::new()
                    .with("file", upload.name().to_owned())
                    .with("reason", error.to_string());
                let refused = told(cx, "not-kept", &args);
                cx.error(refused);
            }
        }
    }
    let saved = told(cx, "saved", &Args::new());
    cx.success(saved);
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
        cx.add("page");
    })
    .enabled_when(move |album: &Album| album.theme != current)
}

/// The page's `<body>`, in the page's theme, which asks for the page's style sheet.
struct Body<C>(C);

impl<C> WithChildren for Body<C> {
    type Children = C;
}

impl<C: Children<Album>> Component<Album> for Body<C> {
    fn render(&self, markup: &Markup, album: &Album, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.append_attribute("class", &album.theme.classes(), " ");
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

    fn head(&self, _album: &Album, head: &mut Head<'_>) -> Result<()> {
        head.style(STYLE.url());
        Ok(())
    }
}

/// The texts of the application and its page, and the widgets', in English, Spanish, French and German.
pub fn texts() -> Texts {
    Texts::builder()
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
    Ok(App::builder()
        .mount::<AlbumPage>("/")
        .texts(texts())
        .widgets()
        .uploads("/uploads", uploads)
        .extension(Folder(kept))
        .asset(&STYLE)
        .mode(mode)
        .build())
}
