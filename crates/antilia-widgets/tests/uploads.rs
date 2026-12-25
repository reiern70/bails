//! Resumable uploads (#66): the tus server, which takes a file in pieces, tells how far it got, and refuses what the
//! field's grant does not allow, a file too large, of another type or one too many, and every request of another
//! session; the upload field, which writes the uploader with its grant, and whose value on a submit is the uploads
//! finished, which the handler takes, and nothing else; and the files a form sends whole when the uploader did not
//! start, which go into the store within the same limits; and the markup of each state the server writes is that of
//! the contract of `@antilia/rendered` (#400). The limits of each owner, a session or one the application names, and
//! of all owners together, and the uploads unfinished a handler lists and discards (#406).

mod markup_contract;

use std::collections::BTreeSet;
use std::future::poll_fn;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use antilia_widgets::upload::{
    CANCELED_EVENT, Design, FAILED_EVENT, FileType, GRANT_SUFFIX, Owner, UPLOADED_EVENT, Upload, UploadField, UploadId,
    UploadRecord, UploadStore, Uploads, pause_uploads, resume_uploads,
};
use antilia_widgets::upload::{DiskStore, UploadsExt};
use antilia_widgets::{WidgetTextsExt, WidgetsExt};
use bails::{
    App, Body, Button, Component, ComponentExt, Container, Error, ErrorKind, EventContext, FeedbackPanel, Form, Handle,
    Label, Link, ListView, Mode, Page, PageContext, Result, TextField,
};
use bails::{Texts, lens, template};
use bails_test::Tester;
use futures_util::{StreamExt, TryStreamExt, future, stream};
use http::{HeaderMap, Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use tower_service::Service;

const TRAY: Handle = Handle::new();

/// The first bytes of a PNG image, and a few more.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89";

#[derive(Default, Serialize, Deserialize)]
struct Album {
    title: String,
    photos: Vec<Upload>,
    notes: Vec<Upload>,
    saved: Vec<String>,
}

#[template("templates/album.html")]
struct AlbumView;

struct AlbumPage;

/// Where the handler keeps the photos it takes, for each test its own.
#[derive(Clone)]
struct Kept(PathBuf);

impl Page for AlbumPage {
    type Params = ();
    type State = Album;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Album> {
        Ok(Album::default())
    }

    fn build(_album: &Album) -> Box<dyn Component<Album>> {
        Box::new(AlbumView {
            saved: Label::new(|album: &Album| album.saved.join(", ")),
            logout: Link::new(|_: &mut Album, cx| cx.end_session()),
            messages: FeedbackPanel::new(),
            form: Form::new(album_view::Form {
                title: TextField::new(lens!(Album => title)).required(),
                photos: UploadField::new(lens!(Album => photos))
                    .required()
                    .max_files(2)
                    .leaving_without_asking()
                    .max_size(1000)
                    .types(&[FileType::Png, FileType::Jpeg]),
                notes: UploadField::new(lens!(Album => notes))
                    .leaving_without_asking()
                    .types(&[FileType::Text]),
                save: Button::new(|album: &mut Album, cx| {
                    let uploads = cx.extension::<Uploads>().expect("the application has its uploads");
                    let kept = cx.extension::<Kept>().expect("the test says where to keep them");
                    for upload in album.photos.drain(..).chain(album.notes.drain(..)) {
                        uploads
                            .persist(&upload, &kept.0.join(upload.id().as_str()))
                            .expect("the upload is kept");
                        album
                            .saved
                            .push(format!("{} ({})", upload.name(), upload.content_type()));
                    }
                }),
            }),
        })
    }
}

/// The album with its notes locked: their field is disabled.
struct LockedPage;

impl Page for LockedPage {
    type Params = ();
    type State = Album;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Album> {
        Ok(Album::default())
    }

    fn build(_album: &Album) -> Box<dyn Component<Album>> {
        Box::new(AlbumView {
            saved: Label::new(|album: &Album| album.saved.join(", ")),
            logout: Link::new(|_: &mut Album, cx| cx.end_session()),
            messages: FeedbackPanel::new(),
            form: Form::new(album_view::Form {
                title: TextField::new(lens!(Album => title)),
                photos: UploadField::new(lens!(Album => photos)),
                notes: UploadField::new(lens!(Album => notes))
                    .leaving_without_asking()
                    .enabled_when(|_: &Album| false),
                save: Button::new(|_: &mut Album, _| {}),
            }),
        })
    }
}

/// The album of Ana, whose uploads are hers in any session.
struct SharedPage;

impl Page for SharedPage {
    type Params = ();
    type State = Album;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Album> {
        Ok(Album::default())
    }

    fn build(_album: &Album) -> Box<dyn Component<Album>> {
        Box::new(AlbumView {
            saved: Label::new(|album: &Album| album.saved.join(", ")),
            logout: Link::new(|_: &mut Album, cx| cx.end_session()),
            messages: FeedbackPanel::new(),
            form: Form::new(album_view::Form {
                title: TextField::new(lens!(Album => title)),
                photos: UploadField::new(lens!(Album => photos))
                    .max_files(5)
                    .owner("ana")
                    .at_once(2),
                notes: UploadField::new(lens!(Album => notes)).owner("ana"),
                save: Button::new(|_: &mut Album, _| {}),
            }),
        })
    }
}

/// The session's unfinished uploads, as a handler lists them.
#[derive(Default, Serialize, Deserialize)]
struct Tray {
    unfinished: Vec<UploadRecord>,
}

impl Tray {
    fn find(&self, id: &str) -> Option<&UploadRecord> {
        self.unfinished.iter().find(|record| record.id.as_str() == id)
    }
}

#[template("templates/unfinished.html")]
struct TrayView;

struct TrayPage;

impl Page for TrayPage {
    type Params = ();
    type State = Tray;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Tray> {
        let uploads = cx.extension::<Uploads>().expect("the application has its uploads");
        let owner = Owner::Session(cx.session_key().expect("a page has its session"));
        Ok(Tray {
            unfinished: uploads.unfinished(&owner).expect("the store lists them"),
        })
    }

    fn build(_tray: &Tray) -> Box<dyn Component<Tray>> {
        Box::new(TrayView {
            tray: Container::new(tray_view::Tray {
                uploads: ListView::new(
                    |tray: &Tray| {
                        tray.unfinished
                            .iter()
                            .map(|record| record.id.to_string())
                            .collect::<Vec<_>>()
                    },
                    |id: String| {
                        let (named, came) = (id.clone(), id.clone());
                        tray_view::tray::Uploads {
                            name: Label::new(move |tray: &Tray| {
                                tray.find(&named).map(|record| record.name.clone()).unwrap_or_default()
                            }),
                            came: Label::new(move |tray: &Tray| {
                                tray.find(&came)
                                    .map(|record| format!("{} of {}", record.offset, record.length))
                                    .unwrap_or_default()
                            }),
                            discard: Link::new(move |tray: &mut Tray, cx| {
                                let uploads = cx.extension::<Uploads>().expect("the application has its uploads");
                                let key = cx.page_context().session_key().expect("a page has its session");
                                let owner = Owner::Session(key);
                                let id = UploadId::parse(&id).expect("the list holds ids");
                                assert!(uploads.discard(&owner, &id).expect("the store deletes it"));
                                tray.unfinished = uploads.unfinished(&owner).expect("the store lists them");
                                cx.add(&TRAY);
                            }),
                        }
                    },
                ),
                none: Container::empty().visible_when(|tray: &Tray| tray.unfinished.is_empty()),
            })
            .handle(TRAY),
        })
    }
}

/// The album with each setting of its photos' field the module reads.
struct SettingsPage;

impl Page for SettingsPage {
    type Params = ();
    type State = Album;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Album> {
        Ok(Album::default())
    }

    fn build(_album: &Album) -> Box<dyn Component<Album>> {
        Box::new(AlbumView {
            saved: Label::new(|album: &Album| album.saved.join(", ")),
            logout: Link::new(|_: &mut Album, cx| cx.end_session()),
            messages: FeedbackPanel::new(),
            form: Form::new(album_view::Form {
                title: TextField::new(lens!(Album => title)),
                photos: UploadField::new(lens!(Album => photos))
                    .required()
                    .any_number_of_files()
                    .at_once(2)
                    .starting_when_asked()
                    .resuming_without_asking()
                    .forgetting()
                    .not_recalling()
                    .max_size(1000)
                    .types(&[FileType::Png, FileType::Jpeg]),
                notes: UploadField::new(lens!(Album => notes)),
                save: Button::new(|_: &mut Album, _| {}),
            }),
        })
    }
}

/// The album whose photos are chosen with a button.
struct ButtonPage;

impl Page for ButtonPage {
    type Params = ();
    type State = Album;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Album> {
        Ok(Album::default())
    }

    fn build(_album: &Album) -> Box<dyn Component<Album>> {
        Box::new(AlbumView {
            saved: Label::new(|album: &Album| album.saved.join(", ")),
            logout: Link::new(|_: &mut Album, cx| cx.end_session()),
            messages: FeedbackPanel::new(),
            form: Form::new(album_view::Form {
                title: TextField::new(lens!(Album => title)),
                photos: UploadField::new(lens!(Album => photos))
                    .required()
                    .max_files(2)
                    .leaving_without_asking()
                    .max_size(1000)
                    .types(&[FileType::Png, FileType::Jpeg])
                    .design(Design::Button),
                notes: UploadField::new(lens!(Album => notes)),
                save: Button::new(|_: &mut Album, _| {}),
            }),
        })
    }
}

/// The album whose fields say what their file dialogs offer.
struct AcceptPage;

impl Page for AcceptPage {
    type Params = ();
    type State = Album;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Album> {
        Ok(Album::default())
    }

    fn build(_album: &Album) -> Box<dyn Component<Album>> {
        Box::new(AlbumView {
            saved: Label::new(|album: &Album| album.saved.join(", ")),
            logout: Link::new(|_: &mut Album, cx| cx.end_session()),
            messages: FeedbackPanel::new(),
            form: Form::new(album_view::Form {
                title: TextField::new(lens!(Album => title)),
                photos: UploadField::new(lens!(Album => photos))
                    .types(&[FileType::Png, FileType::Jpeg])
                    .accept("image/*"),
                notes: UploadField::new(lens!(Album => notes)).accept(".docx,\"><b>"),
                save: Button::new(|_: &mut Album, _| {}),
            }),
        })
    }
}

/// The album of a trip, whose fields go on with and take each other's uploads: its photos, as the album's, and its
/// notes, any number of them of 40 bytes together at most.
struct TripPage;

impl Page for TripPage {
    type Params = ();
    type State = Album;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Album> {
        Ok(Album::default())
    }

    fn build(_album: &Album) -> Box<dyn Component<Album>> {
        Box::new(AlbumView {
            saved: Label::new(|album: &Album| album.saved.join(", ")),
            logout: Link::new(|_: &mut Album, cx| cx.end_session()),
            messages: FeedbackPanel::new(),
            form: Form::new(album_view::Form {
                title: TextField::new(lens!(Album => title)),
                photos: UploadField::new(lens!(Album => photos))
                    .leaving_without_asking()
                    .required()
                    .max_files(2)
                    .max_size(1000)
                    .types(&[FileType::Png, FileType::Jpeg])
                    .context("trip"),
                notes: UploadField::new(lens!(Album => notes))
                    .context("trip")
                    .any_number_of_files()
                    .max_total(40),
                save: Button::new(|album: &mut Album, _| {
                    let names: Vec<String> = album
                        .photos
                        .iter()
                        .chain(&album.notes)
                        .map(|upload| upload.name().to_owned())
                        .collect();
                    album.saved = names;
                }),
            }),
        })
    }
}

/// The trip of Ana, signed in: her uploads go on in any of her sessions (#1176), her photos in their context.
struct JourneyPage;

impl Page for JourneyPage {
    type Params = ();
    type State = Album;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Album> {
        Ok(Album::default())
    }

    fn build(_album: &Album) -> Box<dyn Component<Album>> {
        Box::new(AlbumView {
            saved: Label::new(|album: &Album| album.saved.join(", ")),
            logout: Link::new(|_: &mut Album, cx| cx.end_session()),
            messages: FeedbackPanel::new(),
            form: Form::new(album_view::Form {
                title: TextField::new(lens!(Album => title)),
                photos: UploadField::new(lens!(Album => photos))
                    .leaving_without_asking()
                    .types(&[FileType::Png])
                    .owner("ana")
                    .context("journey"),
                notes: UploadField::new(lens!(Album => notes))
                    .leaving_without_asking()
                    .owner("ana"),
                save: Button::new(|album: &mut Album, _| {
                    let names: Vec<String> = album
                        .photos
                        .iter()
                        .chain(&album.notes)
                        .map(|upload| upload.name().to_owned())
                        .collect();
                    album.saved = names;
                }),
            }),
        })
    }
}

/// What the handlers of the page `HeardPage` heard, in their order.
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<String>>>);

fn hear(cx: &EventContext<'_>, what: String) {
    cx.extension::<Heard>()
        .expect("the test listens")
        .0
        .lock()
        .unwrap()
        .push(what);
}

fn heard(setup: &Setup) -> Vec<String> {
    setup.heard.0.lock().unwrap().clone()
}

/// The album whose photos' field tells its handlers what became of each upload, and whose save button pauses its
/// uploads and log out link resumes them.
struct HeardPage;

impl Page for HeardPage {
    type Params = ();
    type State = Album;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Album> {
        Ok(Album::default())
    }

    fn build(_album: &Album) -> Box<dyn Component<Album>> {
        Box::new(AlbumView {
            saved: Label::new(|album: &Album| album.saved.join(", ")),
            logout: Link::new(|_: &mut Album, cx| resume_uploads(cx, "bails-form:photos")),
            messages: FeedbackPanel::new(),
            form: Form::new(album_view::Form {
                title: TextField::new(lens!(Album => title)),
                photos: UploadField::new(lens!(Album => photos))
                    .max_files(2)
                    .on_uploaded(|_, upload, cx| hear(cx, format!("uploaded {} {}", upload.name(), upload.size())))
                    .on_failed(|_, name, error, cx| hear(cx, format!("failed {name} {error}")))
                    .on_canceled(|_, name, cx| hear(cx, format!("canceled {name}"))),
                notes: UploadField::new(lens!(Album => notes)),
                save: Button::new(|_: &mut Album, cx| pause_uploads(cx, "bails-form:photos")),
            }),
        })
    }
}

/// A new, empty folder for a test's files.
fn folder(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!(
        "bails-uploads-{}-{name}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

struct Setup {
    uploads: Uploads,
    kept: PathBuf,
    heard: Heard,
    app: App,
}

fn setup(name: &str, uploads: impl FnOnce(DiskStore) -> Uploads) -> Setup {
    let store = DiskStore::new(folder(&format!("{name}-store"))).unwrap();
    let uploads = uploads(store);
    let kept = folder(&format!("{name}-kept"));
    let heard = Heard::default();
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<AlbumPage>("/album")
        .mount::<LockedPage>("/locked")
        .mount::<SharedPage>("/shared")
        .mount::<TrayPage>("/tray")
        .mount::<SettingsPage>("/settings")
        .mount::<ButtonPage>("/button")
        .mount::<TripPage>("/trip")
        .mount::<JourneyPage>("/journey")
        .mount::<AcceptPage>("/accept")
        .mount::<HeardPage>("/heard")
        .texts(texts)
        .widgets()
        .uploads("/uploads", uploads.clone())
        .extension(Kept(kept.clone()))
        .extension(heard.clone())
        .mode(Mode::Development)
        .build();
    Setup {
        uploads,
        kept,
        heard,
        app,
    }
}

/// A browser on the album page, with its own session.
async fn visit(setup: &Setup) -> Tester {
    let mut tester = Tester::new(setup.app.clone());
    tester.start::<AlbumPage>(()).await;
    tester
}

/// What the uploader of an upload field sends with: the page's cookies, its request token and the field's grant.
struct Uploader {
    app: App,
    cookies: String,
    token: String,
    grant: String,
    /// The version of tus it speaks.
    version: &'static str,
}

/// An answer of the tus server.
struct Answered {
    status: StatusCode,
    headers: HeaderMap,
}

impl Answered {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }
}

impl Uploader {
    fn of(tester: &Tester, path: &str) -> Self {
        let cookies = ["bails-session", "bails-session-data"]
            .iter()
            .filter_map(|name| tester.cookie(name).map(|value| format!("{name}={value}")))
            .collect::<Vec<_>>()
            .join("; ");
        let html = tester.html();
        let token = html
            .split("<meta name=\"bails-token\" content=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .expect("the page has its request token")
            .replace("&amp;", "&");
        let grant = grant_of(tester, path);
        Self {
            app: tester.app().clone(),
            cookies,
            token,
            grant,
            version: "1.0.0",
        }
    }

    /// Sends a request of tus, `Tus-Resumable: 1.0.0` and the request token with `headers`.
    async fn send(&mut self, method: Method, url: &str, headers: &[(&str, &str)], body: &[u8]) -> Answered {
        let mut request = Request::builder()
            .method(method)
            .uri(url)
            .header("host", "bails.test")
            .header("origin", "http://bails.test")
            .header("cookie", &self.cookies)
            .header("bails-token", &self.token)
            .header("tus-resumable", self.version);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request.body(Body::from(body.to_vec())).unwrap();
        let app = &mut self.app;
        poll_fn(|cx| <App as Service<Request<Body>>>::poll_ready(app, cx))
            .await
            .unwrap();
        let response = app.call(request).await.unwrap();
        let (parts, body) = response.into_parts();
        body.collect().await.unwrap();
        Answered {
            status: parts.status,
            headers: parts.headers,
        }
    }

    /// Starts an upload of a file of `length` bytes named `name`, as the uploader does.
    async fn start(&mut self, length: u64, name: &str) -> Answered {
        self.start_told(length, name, "application/octet-stream", 0).await
    }

    /// Starts an upload of a file of `length` bytes named `name`, of the type `told` changed at `modified`, as the
    /// browser tells them.
    async fn start_told(&mut self, length: u64, name: &str, told: &str, modified: u64) -> Answered {
        let url = format!("/uploads?grant={}", self.grant);
        let metadata = format!(
            "filename {},filetype {},lastmodified {}",
            base64(name),
            base64(told),
            base64(&modified.to_string())
        );
        let length = length.to_string();
        self.send(
            Method::POST,
            &url,
            &[("upload-length", &length), ("upload-metadata", &metadata)],
            b"",
        )
        .await
    }

    /// Starts an upload, and gives its URL.
    async fn started(&mut self, length: u64, name: &str) -> String {
        let answer = self.start(length, name).await;
        assert_eq!(answer.status, StatusCode::CREATED);
        answer.header("location").expect("the upload has its URL").to_owned()
    }

    /// Sends `bytes` at `offset`.
    async fn patch(&mut self, url: &str, offset: u64, bytes: &[u8]) -> Answered {
        let offset = offset.to_string();
        self.send(
            Method::PATCH,
            url,
            &[
                ("content-type", "application/offset+octet-stream"),
                ("upload-offset", &offset),
            ],
            bytes,
        )
        .await
    }

    /// Sends a whole file, in one piece, and gives its id.
    async fn upload(&mut self, name: &str, bytes: &[u8]) -> String {
        let url = self.started(bytes.len() as u64, name).await;
        assert_eq!(self.patch(&url, 0, bytes).await.status, StatusCode::NO_CONTENT);
        id_of(&url)
    }

    async fn head(&mut self, url: &str) -> Answered {
        self.send(Method::HEAD, url, &[], b"").await
    }

    /// `url` with the field's grant, as the uploader adds it to each request.
    fn granted(&self, url: &str) -> String {
        format!("{url}?grant={}", self.grant)
    }
}

/// The content of the page's `<meta>` named `name`, as the client reads it.
fn meta(tester: &Tester, name: &str) -> String {
    let start = format!("<meta name=\"{name}\" content=\"");
    let html = tester.html();
    let at = html.find(&start).expect("the page has its tokens") + start.len();
    html[at..].split('"').next().unwrap().replace("&amp;", "&")
}

/// The grant of the upload field at `path`, from the hidden input before its file input.
fn grant_of(tester: &Tester, path: &str) -> String {
    let name = path.rsplit(':').next().unwrap();
    let start = format!("<input type=\"hidden\" name=\"{name}{GRANT_SUFFIX}\" value=\"");
    let html = tester.html();
    let at = html.find(&start).expect("the field has its grant") + start.len();
    html[at..].split('"').next().unwrap().to_owned()
}

fn base64(text: &str) -> String {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in text.as_bytes().chunks(3) {
        let bits = chunk
            .iter()
            .enumerate()
            .fold(0u32, |bits, (at, byte)| bits | u32::from(*byte) << (16 - 8 * at));
        for at in 0..4 {
            if at <= chunk.len() {
                out.push(DIGITS[(bits >> (18 - 6 * at) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn id_of(url: &str) -> String {
    url.rsplit('/').next().unwrap().to_owned()
}

fn record(setup: &Setup, url: &str) -> Option<antilia_widgets::upload::UploadRecord> {
    setup
        .uploads
        .store()
        .record(&UploadId::parse(&id_of(url)).unwrap())
        .unwrap()
}

// The field.

/// The version of the field's uploader, which the client leaves alone while it stays the same.
fn widget_version(tester: &Tester, path: &str) -> String {
    let html = tester.element(path).unwrap().html().to_owned();
    let start = r#"<div class="antilia-resumable-upload" data-bails-widget=""#;
    let version = &html[html.find(start).expect("the field has its uploader") + start.len()..];
    version[..version.find('"').unwrap()].to_owned()
}

#[tokio::test]
async fn the_field_writes_the_uploader_with_its_limits_texts_and_grant() {
    let setup = setup("render", Uploads::new);
    let tester = visit(&setup).await;

    // The server writes the whole uploader: a file input that works without the client, the picker, the toolbar and
    // the list, and the texts the client fills, each in an element of its own.
    tester
        .assert_attribute("form", "enctype", "multipart/form-data")
        .assert_attribute("form:photos", "data-antilia-upload", "/uploads")
        .assert_attribute("form:photos", "data-max-files", "2")
        .assert_attribute("form:photos", "data-max-size", "1000")
        .assert_no_attribute("form:photos", "data-at-once")
        .assert_attribute("form:photos", "data-place", "form:photos")
        .assert_attribute("form:photos", "data-locale", "en")
        .assert_attribute("form:photos", "aria-required", "true")
        .assert_contains(
            r#"<input type="file" name="photos" multiple accept="image/png,.png,image/jpeg,.jpg,.jpeg" class="antilia-file-picker-native">"#,
        )
        .assert_contains(
            r#"<input type="file" name="notes" accept="text/*,.txt,.csv,.md,.json" class="antilia-file-picker-native">"#,
        )
        .assert_contains("<p>Notes as text.</p>");
    let page = tester.html().to_owned();
    for written in [
        r#"<span class="antilia-file-picker-prompt">Drop files here or <button"#,
        r#"aria-label="Choose files…" aria-describedby="bails-form:photos-summary bails-form:photos-error">"#,
        r#"<span class="antilia-file-picker-summary" id="bails-form:photos-summary" aria-live="polite">No file chosen</span>"#,
        r#"<div class="antilia-file-picker-error" id="bails-form:photos-error" role="alert" hidden></div>"#,
        r#"<span class="ant-button__label">Pause all</span>"#,
        r#"<span class="ant-button__label">Clear finished</span>"#,
        r#"<ul class="antilia-resumable-upload-list" aria-label="Uploads" hidden></ul>"#,
        r#"<div class="antilia-resumable-upload-announcer" role="status"></div>"#,
        r#"<li data-text="sent">{0} of {1}</li>"#,
        r#"<li data-text="remove">Remove {0} from the list</li>"#,
        r#"<li data-text="too-large">Larger than {0}, the most for a file</li>"#,
        r#"<li data-error="antilia-upload-too-large">Larger than 1000 B, the most for a file.</li>"#,
        r#"<li data-error="antilia-upload-too-many">2 files at most: take one out first.</li>"#,
        r#"<li data-error="antilia-upload-lost">The server no longer has the upload: choose the file again.</li>"#,
    ] {
        assert!(page.contains(written), "{written}\n{page}");
    }
    tester
        .assert_contains(
            r#"aria-label="Choose a file…" aria-describedby="bails-form:notes-summary bails-form:notes-error">"#,
        )
        .assert_contains(r#"<li data-error="antilia-upload-too-many">One file at most: take it out first.</li>"#);
    assert!(
        tester
            .element("form:notes")
            .unwrap()
            .attribute("aria-required")
            .is_none()
    );

    // No script in the page but the module, no handler in an attribute, no options for the client to read.
    for path in ["form:photos", "form:notes"] {
        let markup = tester.element(path).unwrap().html().to_owned();
        assert!(!markup.contains("<script") && !markup.contains("data-antilia-options"));
        assert!(
            !markup
                .split([' ', '<'])
                .any(|word| word.starts_with("on") && word.contains('='))
        );
    }
    let html = page;
    assert!(html.contains(r#"<script type="module" src="/_bails/widgets/modules/uploader-"#));
    assert!(html.contains(r#"<link rel="stylesheet" href="/_bails/widgets/server/uploader-"#));
    assert!(!html.contains("data-antilia=\"uploader\""));

    // The grant comes before the file input, so a form that sends its files whole sends it first. It is signed with
    // the session's key, which the page does not hold, and kept out of the uploader's version, which stays the same
    // from one render to the next.
    let grant = grant_of(&tester, "form:photos");
    let version = widget_version(&tester, "form:photos");
    tester.assert_contains(&format!(
        r#"<input type="hidden" name="photos.grant" value="{grant}"><div class="antilia-resumable-upload" data-bails-widget="{version}"><input type="file" name="photos""#
    ));
    let session = tester.cookie("bails-session").unwrap();
    assert!(!grant.contains(session) && !html.contains(session));
    assert!(!version.contains(&grant));
    let mut again = visit(&setup).await;
    again.reload().await;
    assert_eq!(widget_version(&again, "form:photos"), version);
}

#[tokio::test]
async fn a_field_offers_the_files_its_accept_says_whatever_its_types() {
    let setup = setup("accept", Uploads::new);
    let mut tester = Tester::new(setup.app.clone());
    tester.start::<AcceptPage>(()).await;
    tester
        .assert_contains(r#"<input type="file" name="photos" accept="image/*" class="#)
        .assert_contains(r#"<input type="file" name="notes" accept=".docx,&quot;"#);
    assert!(!tester.html().contains("\"><b>"), "{}", tester.html());
}

#[tokio::test]
async fn a_field_disabled_writes_its_picker_and_file_input_disabled() {
    let setup = setup("disabled", Uploads::new);
    let mut tester = Tester::new(setup.app.clone());
    tester.start::<LockedPage>(()).await;
    tester
        .assert_contains(r#"<input type="file" name="notes" class="antilia-file-picker-native" disabled>"#)
        .assert_contains(r#"<div class="antilia-file-picker antilia-file-picker-drop-zone antilia-file-picker-disabled"><div class="antilia-file-picker-zone" aria-disabled="true">"#)
        .assert_contains(r#"aria-describedby="bails-form:notes-summary bails-form:notes-error" disabled>"#)
        .assert_contains(r#"<input type="file" name="photos" class="antilia-file-picker-native">"#);
    let notes = tester.element("form:notes").unwrap().html().to_owned();
    assert_eq!(
        notes.matches("<button").count(),
        notes.matches(r#"disabled="""#).count() - 1,
        "{notes}"
    );
}

// The tus server.

#[tokio::test]
async fn a_file_comes_in_pieces_and_goes_on_where_it_stopped() {
    let setup = setup("pieces", Uploads::new);
    let tester = visit(&setup).await;
    let mut uploader = Uploader::of(&tester, "form:photos");

    let started = uploader.start(PNG.len() as u64, "../holiday/beach.png").await;
    assert_eq!(started.status, StatusCode::CREATED);
    assert_eq!(started.header("tus-resumable"), Some("1.0.0"));
    assert_eq!(started.header("upload-offset"), Some("0"));
    assert!(started.header("upload-expires").is_some());
    let url = started.header("location").unwrap().to_owned();
    assert!(url.starts_with("/uploads/"), "{url}");

    let first = uploader.patch(&url, 0, &PNG[..10]).await;
    assert_eq!(first.status, StatusCode::NO_CONTENT);
    assert_eq!(first.header("upload-offset"), Some("10"));

    // The connection broke: the uploader asks how far it got, and goes on from there.
    let told = uploader.head(&url).await;
    assert_eq!(told.status, StatusCode::OK);
    assert_eq!(told.header("upload-offset"), Some("10"));
    assert_eq!(told.header("upload-length"), Some(PNG.len().to_string().as_str()));
    let wrong = uploader.patch(&url, 4, &PNG[4..]).await;
    assert_eq!(wrong.status, StatusCode::CONFLICT);
    assert_eq!(wrong.header("upload-offset"), Some("10"));

    let rest = uploader.patch(&url, 10, &PNG[10..]).await;
    assert_eq!(rest.status, StatusCode::NO_CONTENT);
    assert_eq!(rest.header("upload-offset"), Some(PNG.len().to_string().as_str()));
    let record = record(&setup, &url).unwrap();
    assert!(record.is_finished());
    assert_eq!(record.name, "beach.png");
    assert_eq!(record.content_type, "image/png", "the type its content shows");
    assert_eq!(record.field, "form:photos");

    // A piece past the end, or by POST without the override, is refused; one with it goes as a PATCH.
    assert_eq!(
        uploader.patch(&url, PNG.len() as u64, b"x").await.status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        uploader.send(Method::POST, &url, &[], b"").await.status,
        StatusCode::METHOD_NOT_ALLOWED
    );
    let overridden = uploader
        .send(
            Method::POST,
            &url,
            &[
                ("x-http-method-override", "PATCH"),
                ("content-type", "application/offset+octet-stream"),
                ("upload-offset", "0"),
            ],
            b"",
        )
        .await;
    assert_eq!(overridden.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn the_application_wraps_the_body_of_each_chunk_with_its_uploads_record() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (wrapped, counted) = (seen.clone(), Arc::new(AtomicUsize::new(0)));
    let count = counted.clone();
    let setup = setup("wrapped", |store| {
        Uploads::builder(store)
            .wrap_chunks(move |body, record| {
                wrapped.lock().unwrap().push((record.name.clone(), record.offset));
                let count = count.clone();
                Box::pin(body.inspect_ok(move |bytes| {
                    count.fetch_add(bytes.len(), Ordering::Relaxed);
                }))
            })
            .build()
    });
    let mut uploader = Uploader::of(&visit(&setup).await, "form:photos");
    let url = uploader.started(PNG.len() as u64, "beach.png").await;
    for (offset, bytes) in [(0, &PNG[..10]), (10, &PNG[10..])] {
        assert_eq!(uploader.patch(&url, offset, bytes).await.status, StatusCode::NO_CONTENT);
        uploader.head(&url).await;
    }
    assert_eq!(
        *seen.lock().unwrap(),
        [("beach.png".to_owned(), 0), ("beach.png".to_owned(), 10)]
    );
    assert_eq!(counted.load(Ordering::Relaxed), PNG.len());

    // Another session's request never reaches the hook.
    let mut other = Uploader::of(&visit(&setup).await, "form:photos");
    assert_eq!(other.patch(&url, 0, PNG).await.status, StatusCode::NOT_FOUND);
    assert_eq!(seen.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_chunk_its_wrapper_breaks_off_keeps_the_bytes_before_and_goes_on_from_there() {
    let setup = setup("wrapped-broken", |store| {
        Uploads::builder(store)
            .wrap_chunks(|body, record| {
                let whole = record.offset > 0;
                let broken = stream::once(async { Err(Error::new(ErrorKind::Internal, "broken off")) });
                Box::pin(
                    body.map_ok(move |mut bytes| {
                        bytes.truncate(if whole { usize::MAX } else { 10 });
                        bytes
                    })
                    .chain(broken.filter(move |_| future::ready(!whole))),
                )
            })
            .build()
    });
    let mut uploader = Uploader::of(&visit(&setup).await, "form:photos");
    let url = uploader.started(PNG.len() as u64, "beach.png").await;
    assert_eq!(
        uploader.patch(&url, 0, PNG).await.status,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert_eq!(uploader.head(&url).await.header("upload-offset"), Some("10"));
    assert_eq!(
        uploader.patch(&url, 10, &PNG[10..]).await.status,
        StatusCode::NO_CONTENT
    );
    let record = record(&setup, &url).unwrap();
    assert!(record.is_finished());
    assert_eq!(
        setup.uploads.store().read(&record.id, 0, PNG.len()).unwrap(),
        PNG,
        "nothing lost, nothing twice"
    );
}

#[tokio::test]
async fn a_wrapper_can_make_a_chunk_no_longer_than_its_file() {
    let setup = setup("wrapped-longer", |store| {
        Uploads::builder(store)
            .wrap_chunks(|body, _| Box::pin(body.chain(stream::repeat_with(|| Ok(PNG.into())))))
            .build()
    });
    let mut uploader = Uploader::of(&visit(&setup).await, "form:photos");
    let url = uploader.started(PNG.len() as u64, "beach.png").await;
    assert_eq!(uploader.patch(&url, 0, PNG).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(uploader.head(&url).await.header("upload-offset"), Some("0"));
}

#[tokio::test]
async fn an_upload_is_deleted_when_the_uploader_cancels_it() {
    let setup = setup("delete", Uploads::new);
    let tester = visit(&setup).await;
    let mut uploader = Uploader::of(&tester, "form:photos");
    let url = uploader.started(PNG.len() as u64, "a.png").await;

    assert_eq!(
        uploader.send(Method::DELETE, &url, &[], b"").await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(uploader.head(&url).await.status, StatusCode::NOT_FOUND);
    assert!(record(&setup, &url).is_none());
}

#[tokio::test]
async fn a_file_larger_than_the_field_takes_is_refused_with_the_key_of_its_text() {
    let setup = setup("large", Uploads::new);
    let tester = visit(&setup).await;
    let mut uploader = Uploader::of(&tester, "form:photos");

    let refused = uploader.start(1001, "big.png").await;
    assert_eq!(refused.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(refused.header("antilia-upload-error"), Some("antilia-upload-too-large"));
    assert_eq!(refused.header("tus-max-size"), Some("1000"));
    assert_eq!(uploader.start(1000, "fits.png").await.status, StatusCode::CREATED);
}

#[tokio::test]
async fn a_file_whose_content_is_not_of_the_fields_types_is_refused_and_deleted() {
    let setup = setup("type", Uploads::new);
    let tester = visit(&setup).await;
    let mut photos = Uploader::of(&tester, "form:photos");

    // Named a PNG, but text: refused once its first bytes come.
    let url = photos.started(40, "fake.png").await;
    let refused = photos.patch(&url, 0, &[b'a'; 20]).await;
    assert_eq!(refused.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(
        refused.header("antilia-upload-error"),
        Some("antilia-upload-wrong-type")
    );
    assert_eq!(photos.head(&url).await.status, StatusCode::NOT_FOUND);

    // Text in its first piece, but not in its second.
    let mut notes = Uploader::of(&tester, "form:notes");
    let text = "Größe: ".as_bytes();
    let url = notes.started(text.len() as u64 + 22, "notes.txt").await;
    assert_eq!(notes.patch(&url, 0, text).await.status, StatusCode::NO_CONTENT);
    let refused = notes.patch(&url, text.len() as u64, &[0; 22]).await;
    assert_eq!(refused.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert!(record(&setup, &url).is_none());

    // Text whose pieces split a character.
    let text = "Größe: 1".as_bytes();
    let url = notes.started(text.len() as u64, "notes.txt").await;
    assert_eq!(notes.patch(&url, 0, &text[..3]).await.status, StatusCode::NO_CONTENT);
    assert_eq!(notes.patch(&url, 3, &text[3..]).await.status, StatusCode::NO_CONTENT);
    assert_eq!(record(&setup, &url).unwrap().content_type, "text/plain");
}

#[tokio::test]
async fn the_field_takes_no_more_files_than_it_holds_nor_a_session_too_many_at_once() {
    let setup = setup("count", |store| Uploads::builder(store).max_unfinished(2).build());
    let tester = visit(&setup).await;
    let mut photos = Uploader::of(&tester, "form:photos");
    let mut notes = Uploader::of(&tester, "form:notes");

    let first = photos.started(PNG.len() as u64, "1.png").await;
    photos.started(PNG.len() as u64, "2.png").await;
    let refused = photos.start(10, "3.png").await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    assert_eq!(refused.header("antilia-upload-error"), Some("antilia-upload-too-many"));

    // Two unfinished at once at most, whatever their fields.
    let refused = notes.start(10, "a.txt").await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    assert_eq!(
        refused.header("antilia-upload-error"),
        Some("antilia-upload-too-many-at-once")
    );
    assert_eq!(photos.patch(&first, 0, PNG).await.status, StatusCode::NO_CONTENT);
    notes.started(10, "a.txt").await;
    let refused = notes.start(10, "b.txt").await;
    assert_eq!(refused.header("antilia-upload-error"), Some("antilia-upload-too-many"));
    assert_eq!(setup.uploads.store().records().unwrap().len(), 3);
}

#[tokio::test]
async fn an_owners_uploads_unfinished_hold_so_many_bytes_and_all_uploads_so_many() {
    let setup = setup("bytes", |store| {
        Uploads::builder(store)
            .max_unfinished_bytes(100)
            .max_total_bytes(150)
            .build()
    });
    let ana = visit(&setup).await;
    let mut photos = Uploader::of(&ana, "form:photos");
    let mut notes = Uploader::of(&ana, "form:notes");
    let mut luis = visit(&setup).await;
    let mut theirs = Uploader::of(&luis, "form:photos");

    let first = photos.started(60, "1.png").await;
    let refused = photos.start(50, "2.png").await;
    assert_eq!(refused.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(refused.header("antilia-upload-error"), Some("antilia-upload-no-room"));
    photos.started(40, "2.png").await;

    let refused = theirs.start(60, "3.png").await;
    assert_eq!(refused.status, StatusCode::INSUFFICIENT_STORAGE);
    assert_eq!(refused.header("antilia-upload-error"), Some("antilia-upload-no-room"));
    let third = theirs.started(50, "3.png").await;

    let png = [PNG, &[0; 27]].concat();
    assert_eq!(photos.patch(&first, 0, &png).await.status, StatusCode::NO_CONTENT);
    assert_eq!(
        notes.start(50, "a.txt").await.header("antilia-upload-error"),
        Some("antilia-upload-no-room")
    );
    let taken = UploadId::parse(&id_of(&first)).unwrap();
    setup.uploads.store().delete(&taken).unwrap();
    notes.started(50, "a.txt").await;

    luis.form("form")
        .fill("title", "Summer")
        .attach("photos", "big.png", "image/png", &png)
        .submit_with("save")
        .await;
    luis.assert_feedback(
        "messages",
        &["The server has no room for the file now: try again later."],
    );
    for record in setup.uploads.store().records().unwrap() {
        if record.id.as_str() != id_of(&third) {
            setup.uploads.store().delete(&record.id).unwrap();
        }
    }
    luis.form("form")
        .fill("title", "Summer")
        .attach("photos", "big.png", "image/png", &png)
        .submit_with("save")
        .await;
    luis.assert_feedback(
        "messages",
        &["The server has no room for the file now: try again later."],
    );
    assert_eq!(setup.uploads.store().records().unwrap().len(), 1);
}

/// A store on a disk with so many bytes free.
struct OnDisk {
    store: DiskStore,
    free: Arc<AtomicU64>,
}

impl UploadStore for OnDisk {
    fn create(&self, record: &UploadRecord) -> io::Result<()> {
        self.store.create(record)
    }

    fn record(&self, id: &UploadId) -> io::Result<Option<UploadRecord>> {
        self.store.record(id)
    }

    fn update(&self, record: &UploadRecord) -> io::Result<()> {
        self.store.update(record)
    }

    fn write(&self, id: &UploadId, offset: u64, bytes: &[u8]) -> io::Result<()> {
        self.free.fetch_sub(bytes.len() as u64, Ordering::Relaxed);
        self.store.write(id, offset, bytes)
    }

    fn read(&self, id: &UploadId, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        self.store.read(id, offset, len)
    }

    fn open(&self, id: &UploadId) -> io::Result<Box<dyn Read + Send>> {
        self.store.open(id)
    }

    fn persist(&self, id: &UploadId, to: &Path) -> io::Result<()> {
        self.store.persist(id, to)
    }

    fn delete(&self, id: &UploadId) -> io::Result<()> {
        self.store.delete(id)
    }

    fn records(&self) -> io::Result<Vec<UploadRecord>> {
        self.store.records()
    }

    fn free_space(&self) -> io::Result<Option<u64>> {
        Ok(Some(self.free.load(Ordering::Relaxed)))
    }
}

#[tokio::test]
async fn no_upload_starts_that_leaves_less_than_the_reserve_free_on_the_disk() {
    let free = Arc::new(AtomicU64::new(1100));
    let disk = free.clone();
    let setup = setup("reserve", |store| {
        Uploads::builder(OnDisk { store, free: disk })
            .min_free_space(1000)
            .build()
    });
    let mut tester = visit(&setup).await;
    let mut photos = Uploader::of(&tester, "form:photos");
    let mut notes = Uploader::of(&tester, "form:notes");

    let refused = photos.start(101, "1.png").await;
    assert_eq!(refused.status, StatusCode::INSUFFICIENT_STORAGE);
    assert_eq!(refused.header("antilia-upload-error"), Some("antilia-upload-no-room"));

    // What is still to come of an upload started counts, and what came only once.
    let first = photos.started(60, "1.png").await;
    assert_eq!(notes.start(41, "a.txt").await.status, StatusCode::INSUFFICIENT_STORAGE);
    let png = [PNG, &[0; 27]].concat();
    assert_eq!(photos.patch(&first, 0, &png).await.status, StatusCode::NO_CONTENT);
    assert_eq!(notes.start(41, "a.txt").await.status, StatusCode::INSUFFICIENT_STORAGE);
    notes.started(40, "a.txt").await;

    // A file the form sends whole.
    tester
        .form("form")
        .fill("title", "Summer")
        .attach("photos", "big.png", "image/png", &png)
        .submit_with("save")
        .await;
    tester.assert_feedback(
        "messages",
        &["The server has no room for the file now: try again later."],
    );
}

#[tokio::test]
async fn a_folders_free_space_is_its_disks() {
    let setup = setup("disk", |store| {
        Uploads::builder(store).min_free_space(u64::MAX / 2).build()
    });
    assert!(setup.uploads.store().free_space().unwrap().is_some_and(|free| free > 0));
    let tester = visit(&setup).await;
    let refused = Uploader::of(&tester, "form:photos").start(10, "1.png").await;
    assert_eq!(refused.status, StatusCode::INSUFFICIENT_STORAGE);
}

#[tokio::test]
async fn uploads_of_an_owner_the_application_names_count_together_whatever_their_session() {
    let setup = setup("named", |store| Uploads::builder(store).max_unfinished(2).build());
    let mut ana = Tester::new(setup.app.clone());
    ana.start::<SharedPage>(()).await;
    let mut laptop = Tester::new(setup.app.clone());
    laptop.start::<SharedPage>(()).await;
    let mut photos = Uploader::of(&ana, "form:photos");
    let mut elsewhere = Uploader::of(&laptop, "form:photos");

    let first = photos.started(10, "1.png").await;
    let second = elsewhere.started(10, "2.png").await;
    let refused = photos.start(10, "3.png").await;
    assert_eq!(
        refused.header("antilia-upload-error"),
        Some("antilia-upload-too-many-at-once")
    );
    let mut own = Uploader::of(&visit(&setup).await, "form:photos");
    let apart = own.started(10, "own.png").await;

    let named = Owner::Named("ana".into());
    let mut older = record(&setup, &second).unwrap();
    older.created -= 60;
    setup.uploads.store().update(&older).unwrap();
    let listed: Vec<String> = setup
        .uploads
        .unfinished(&named)
        .unwrap()
        .into_iter()
        .map(|record| record.name)
        .collect();
    assert_eq!(listed, ["2.png", "1.png"]);
    assert_eq!(photos.patch(&second, 0, PNG).await.status, StatusCode::NOT_FOUND);

    let id = UploadId::parse(&id_of(&first)).unwrap();
    assert!(!setup.uploads.discard(&Owner::Named("luis".into()), &id).unwrap());
    let theirs = UploadId::parse(&id_of(&apart)).unwrap();
    assert!(!setup.uploads.discard(&named, &theirs).unwrap(), "another owner's");
    assert!(setup.uploads.discard(&named, &id).unwrap());
    assert!(!setup.uploads.discard(&named, &id).unwrap());
    assert_eq!(photos.head(&first).await.status, StatusCode::NOT_FOUND);
    photos.started(10, "3.png").await;
}

#[tokio::test]
async fn a_handler_lists_the_sessions_uploads_unfinished_and_discards_one() {
    let setup = setup("tray", Uploads::new);
    let mut tester = visit(&setup).await;
    let mut photos = Uploader::of(&tester, "form:photos");
    let mut notes = Uploader::of(&tester, "form:notes");
    let beach = photos.started(PNG.len() as u64, "beach.png").await;
    assert_eq!(photos.patch(&beach, 0, &PNG[..10]).await.status, StatusCode::NO_CONTENT);
    let days = notes.started(11, "days.txt").await;
    photos.upload("done.png", PNG).await;
    let other = visit(&setup).await;
    Uploader::of(&other, "form:notes").started(5, "theirs.txt").await;

    tester.start::<TrayPage>(()).await;
    let (beach_id, days_id) = (id_of(&beach), id_of(&days));
    tester
        .assert_text(&format!("tray:uploads:{beach_id}:name"), "beach.png")
        .assert_text(&format!("tray:uploads:{beach_id}:came"), "10 of 33")
        .assert_text(&format!("tray:uploads:{days_id}:name"), "days.txt")
        .assert_text(&format!("tray:uploads:{days_id}:came"), "0 of 11")
        .assert_invisible("tray:none");
    assert!(!tester.html().contains("done.png") && !tester.html().contains("theirs.txt"));

    tester.click(&format!("tray:uploads:{beach_id}:discard")).await;
    tester.assert_not_contains("beach.png");
    assert!(record(&setup, &beach).is_none());
    assert_eq!(photos.head(&beach).await.status, StatusCode::NOT_FOUND);
    tester.click(&format!("tray:uploads:{days_id}:discard")).await;
    tester.assert_visible("tray:none");
    assert_eq!(setup.uploads.store().records().unwrap().len(), 2);
}

#[tokio::test]
async fn another_session_can_neither_start_with_a_grant_nor_touch_an_upload() {
    let setup = setup("sessions", Uploads::new);
    let mine = visit(&setup).await;
    let mut uploader = Uploader::of(&mine, "form:photos");
    let url = uploader.started(PNG.len() as u64, "a.png").await;

    let theirs = visit(&setup).await;
    let mut other = Uploader::of(&theirs, "form:photos");
    let grant = other.grant.clone();

    // My grant, in their session.
    other.grant = uploader.grant.clone();
    let refused = other.start(10, "b.png").await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    assert_eq!(refused.header("antilia-upload-error"), Some("antilia-upload-grant"));
    // My upload, from their session.
    assert_eq!(other.head(&url).await.status, StatusCode::NOT_FOUND);
    assert_eq!(other.patch(&url, 0, PNG).await.status, StatusCode::NOT_FOUND);
    assert_eq!(
        other.send(Method::DELETE, &url, &[], b"").await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(record(&setup, &url).unwrap().offset, 0);

    // A grant changed, or none.
    other.grant = grant.replace('.', ".x");
    assert_eq!(other.start(10, "b.png").await.status, StatusCode::FORBIDDEN);
    other.grant = String::new();
    assert_eq!(other.start(10, "b.png").await.status, StatusCode::FORBIDDEN);
    other.grant = grant;
    assert_eq!(other.start(10, "b.png").await.status, StatusCode::CREATED);
}

#[tokio::test]
async fn after_a_logout_the_same_browser_reaches_none_of_the_uploads_it_started() {
    // A shared browser: the uploader keeps the address of an upload not finished, to go on after a reload. Once the
    // session ends, the address leads nowhere: the browser's next session can neither ask how far it got, nor go on,
    // nor delete it, nor send the id of one finished with the form.
    let setup = setup("logout", Uploads::new);
    let mut tester = visit(&setup).await;
    let mut before = Uploader::of(&tester, "form:photos");
    let url = before.started(PNG.len() as u64, "a.png").await;
    let done = before.upload("b.png", PNG).await;
    let session = tester.cookie("bails-session").unwrap().to_owned();

    tester.click("logout").await;
    assert_ne!(tester.cookie("bails-session"), Some(session.as_str()));
    let mut after = Uploader::of(&tester, "form:photos");
    assert_eq!(after.head(&url).await.status, StatusCode::NOT_FOUND);
    assert_eq!(after.patch(&url, 0, PNG).await.status, StatusCode::NOT_FOUND);
    assert_eq!(
        after.send(Method::DELETE, &url, &[], b"").await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(record(&setup, &url).unwrap().offset, 0);
    tester
        .fire_with(
            "form",
            "submit",
            &[("title", "Summer"), ("photos", &done), ("save", "")],
        )
        .await;
    tester.assert_feedback(
        "messages",
        &["An upload is not finished, or no longer there: choose its file again."],
    );
    assert_eq!(tester.element("saved").unwrap().text(), "");
    assert!(!tester.html().contains(&done) && !tester.html().contains("b.png"));
}

#[tokio::test]
async fn an_upload_of_an_owner_goes_on_in_another_of_its_sessions_whose_fields_take_it() {
    let setup = setup("follows", Uploads::new);
    let mut desk = Tester::new(setup.app.clone());
    desk.start::<JourneyPage>(()).await;
    let mut there = Uploader::of(&desk, "form:photos");
    let answer = there.start_told(PNG.len() as u64, "sea.png", "image/png", 7).await;
    let url = answer.header("location").unwrap().to_owned();
    assert_eq!(there.patch(&url, 0, &PNG[..16]).await.status, StatusCode::NO_CONTENT);
    let sea = id_of(&url);
    let mut written = Uploader::of(&desk, "form:notes");
    let notes = written.started(6, "notes.txt").await;
    assert_eq!(written.patch(&notes, 0, b"Sun").await.status, StatusCode::NO_CONTENT);

    // Signed in again, as on another computer: the field of the context offers the photo, and goes on with it with
    // its grant.
    let mut laptop = Tester::new(setup.app.clone());
    laptop.start::<JourneyPage>(()).await;
    assert!(offers(&laptop, "form:photos", &sea));
    let mut here = Uploader::of(&laptop, "form:photos");
    assert_eq!(here.head(&url).await.status, StatusCode::NOT_FOUND, "without the grant");
    let granted = here.granted(&url);
    let told = here.head(&granted).await;
    assert_eq!(told.status, StatusCode::OK);
    assert_eq!(told.header("upload-offset"), Some("16"));
    assert_eq!(
        here.patch(&granted, 16, &PNG[16..]).await.status,
        StatusCode::NO_CONTENT
    );
    // A field without a context goes on with the uploads of its own alone, as the browser remembers them.
    let elsewhere = here.granted(&notes);
    assert_eq!(
        here.head(&elsewhere).await.status,
        StatusCode::NOT_FOUND,
        "another field's"
    );
    let mut rewritten = Uploader::of(&laptop, "form:notes");
    let granted = rewritten.granted(&notes);
    assert_eq!(
        rewritten.patch(&granted, 3, b"ny.").await.status,
        StatusCode::NO_CONTENT
    );

    // A session that names no owner, or her grant in it: there is no such upload.
    let other = visit(&setup).await;
    let mut stranger = Uploader::of(&other, "form:photos");
    let theirs = stranger.granted(&url);
    assert_eq!(stranger.head(&theirs).await.status, StatusCode::NOT_FOUND);
    stranger.grant = here.grant.clone();
    let stolen = stranger.granted(&url);
    assert_eq!(
        stranger.head(&stolen).await.status,
        StatusCode::NOT_FOUND,
        "a grant of another session"
    );
    assert_eq!(
        stranger.send(Method::DELETE, &stolen, &[], b"").await.status,
        StatusCode::NOT_FOUND
    );

    laptop
        .fire_with(
            "form",
            "submit",
            &[
                ("title", "Sea"),
                ("photos", &sea),
                ("notes", &id_of(&notes)),
                ("save", ""),
            ],
        )
        .await;
    laptop
        .assert_feedback("messages", &[])
        .assert_text("saved", "sea.png, notes.txt");
    let mut other = other;
    other
        .fire_with("form", "submit", &[("title", "Sea"), ("photos", &sea), ("save", "")])
        .await;
    other.assert_feedback(
        "messages",
        &["An upload is not finished, or no longer there: choose its file again."],
    );
}

#[tokio::test]
async fn an_upload_of_an_owner_is_kept_for_the_owners_expiry() {
    let day = 24 * 60 * 60;
    let setup = setup("owner-expiry", |store| {
        Uploads::builder(store).owner_expiry(Duration::from_secs(day)).build()
    });
    let mut desk = Tester::new(setup.app.clone());
    desk.start::<JourneyPage>(()).await;
    let mut hers = Uploader::of(&desk, "form:notes");
    let kept = hers.started(6, "notes.txt").await;
    let tester = visit(&setup).await;
    let mut sessions = Uploader::of(&tester, "form:notes");
    let gone = sessions.started(6, "notes.txt").await;
    for url in [&kept, &gone] {
        let mut older = record(&setup, url).unwrap();
        older.touched -= 2 * 60 * 60;
        setup.uploads.store().update(&older).unwrap();
    }

    assert_eq!(setup.uploads.sweep().unwrap(), 1);
    assert!(record(&setup, &gone).is_none());
    let told = hers.head(&kept).await;
    assert_eq!(told.status, StatusCode::OK);
    let expires = httpdate::parse_http_date(told.header("upload-expires").unwrap()).unwrap();
    let touched = record(&setup, &kept).unwrap().touched;
    assert_eq!(
        expires,
        std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(touched + day)
    );
    let mut older = record(&setup, &kept).unwrap();
    older.touched -= day;
    setup.uploads.store().update(&older).unwrap();
    assert_eq!(hers.head(&kept).await.status, StatusCode::NOT_FOUND);
    assert_eq!(setup.uploads.sweep().unwrap(), 1);
}

#[tokio::test]
async fn a_request_without_tus_or_the_request_token_is_refused() {
    let setup = setup("protocol", Uploads::new);
    let tester = visit(&setup).await;
    let mut uploader = Uploader::of(&tester, "form:photos");
    let url = uploader.started(PNG.len() as u64, "a.png").await;

    uploader.version = "0.2.2";
    let old = uploader.head(&url).await;
    assert_eq!(old.status, StatusCode::PRECONDITION_FAILED);
    assert_eq!(old.header("tus-version"), Some("1.0.0"));
    uploader.version = "1.0.0";
    uploader.token = "forged".to_owned();
    assert_eq!(uploader.patch(&url, 0, PNG).await.status, StatusCode::FORBIDDEN);
    assert_eq!(record(&setup, &url).unwrap().offset, 0);
}

#[tokio::test]
async fn an_upload_left_unfinished_expires_and_is_deleted() {
    let setup = setup("expiry", |store| Uploads::builder(store).expiry(Duration::ZERO).build());
    let tester = visit(&setup).await;
    let mut uploader = Uploader::of(&tester, "form:photos");
    let url = uploader.started(PNG.len() as u64, "a.png").await;

    assert!(record(&setup, &url).is_some());
    assert_eq!(uploader.head(&url).await.status, StatusCode::NOT_FOUND, "expired");
    assert_eq!(setup.uploads.sweep().unwrap(), 1);
    assert!(record(&setup, &url).is_none());
    assert_eq!(setup.uploads.store().records().unwrap(), []);
}

// The submit.

#[tokio::test]
async fn a_submit_gives_the_handler_the_uploads_finished() {
    let setup = setup("submit", Uploads::new);
    let mut tester = visit(&setup).await;
    let mut photos = Uploader::of(&tester, "form:photos");
    let first = photos.upload("beach.png", PNG).await;
    let second = photos.upload("sea.png", PNG).await;
    let mut notes = Uploader::of(&tester, "form:notes");
    let note = notes.upload("notes.txt", b"Sunny.").await;

    tester
        .fire_with(
            "form",
            "submit",
            &[
                ("title", "Summer"),
                ("photos", &first),
                ("photos", &second),
                ("notes", &note),
                ("save", ""),
            ],
        )
        .await;

    tester.assert_feedback("messages", &[]).assert_text(
        "saved",
        "beach.png (image/png), sea.png (image/png), notes.txt (text/plain)",
    );
    for id in [&first, &second, &note] {
        assert!(setup.kept.join(id).exists(), "the handler moved it");
        assert!(
            setup
                .uploads
                .store()
                .record(&UploadId::parse(id).unwrap())
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(std::fs::read(setup.kept.join(&first)).unwrap(), PNG);
}

#[tokio::test]
async fn a_refused_form_keeps_its_uploads_and_sends_them_again() {
    let setup = setup("refused", Uploads::new);
    let mut tester = visit(&setup).await;
    let mut photos = Uploader::of(&tester, "form:photos");
    let first = photos.upload("beach.png", PNG).await;
    let version = widget_version(&tester, "form:photos");

    tester
        .fire_with("form", "submit", &[("title", ""), ("photos", &first), ("save", "")])
        .await;
    tester.assert_feedback("messages", &["title is required."]);
    // The server writes the upload it keeps as done, with its name as text and its hidden input inside its item.
    tester
        .assert_contains(&format!(
            r#"<li class="antilia-resumable-upload-item antilia-resumable-upload-item-done" data-state="done" data-upload-id="{first}" data-size="33">"#
        ))
        .assert_contains(r#"<span class="antilia-resumable-upload-name">beach.png</span><span class="antilia-resumable-upload-size">33 B</span>"#)
        .assert_contains(r#"aria-label="Remove beach.png from the list""#)
        .assert_contains(&format!(
            r#"<div class="antilia-upload-status antilia-upload-status-done">Uploaded 33 B</div><input type="hidden" name="photos" value="{first}"></li>"#
        ));
    assert_ne!(
        widget_version(&tester, "form:photos"),
        version,
        "the uploader is drawn anew, with the upload it keeps"
    );

    // Without the client too: the form sends the hidden inputs, and the empty file input.
    tester.set_javascript(false);
    tester.form("form").fill("title", "Summer").submit_with("save").await;
    tester
        .assert_feedback("messages", &[])
        .assert_text("saved", "beach.png (image/png)");
}

#[tokio::test]
async fn a_file_name_is_written_as_text_and_never_filled_as_a_text_is() {
    let setup = setup("names", Uploads::new);
    let mut tester = visit(&setup).await;
    let mut photos = Uploader::of(&tester, "form:photos");
    let id = photos.upload("<b>{1} of {0}.png", PNG).await;

    tester
        .fire_with("form", "submit", &[("title", ""), ("photos", &id), ("save", "")])
        .await;
    // The name is escaped, and put into the texts that name it in one pass: its own `{0}` and `{1}` stay as they are.
    tester
        .assert_contains(r#"<span class="antilia-resumable-upload-name">&lt;b&gt;{1} of {0}.png</span>"#)
        .assert_contains(r#"aria-label="Resume &lt;b&gt;{1} of {0}.png""#)
        .assert_contains(r#"aria-label="Remove &lt;b&gt;{1} of {0}.png from the list""#)
        .assert_contains(r#"<progress class="antilia-progress-bar-value" max="100" value="100" aria-label="&lt;b&gt;{1} of {0}.png">"#);
    assert!(!tester.html().contains("<b>"));
}

#[tokio::test]
async fn a_submit_with_an_upload_unfinished_too_many_or_another_sessions_is_refused() {
    let setup = setup("missing", Uploads::new);
    let mut tester = visit(&setup).await;
    let mut photos = Uploader::of(&tester, "form:photos");
    let unfinished = id_of(&photos.started(PNG.len() as u64, "a.png").await);
    let theirs = visit(&setup).await;
    let mut other = Uploader::of(&theirs, "form:photos");
    let foreign = other.upload("b.png", PNG).await;
    let mut notes = Uploader::of(&tester, "form:notes");
    let note = notes.upload("notes.txt", b"Sunny.").await;
    fn fields<'a>(photos: &[&'a str]) -> Vec<(&'a str, &'a str)> {
        let mut fields = vec![("title", "Summer")];
        fields.extend(photos.iter().map(|id| ("photos", *id)));
        fields.push(("save", ""));
        fields
    }

    for photos in [
        vec![unfinished.as_str()],
        vec![foreign.as_str()],
        vec!["nonsense"],
        vec![note.as_str()],
    ] {
        tester.fire_with("form", "submit", &fields(&photos)).await;
        tester.assert_feedback(
            "messages",
            &["An upload is not finished, or no longer there: choose its file again."],
        );
    }
    tester.fire_with("form", "submit", &fields(&["a", "b", "c"])).await;
    tester.assert_feedback("messages", &["2 files at most: take one out first."]);
    tester.fire_with("form", "submit", &fields(&[])).await;
    tester.assert_feedback("messages", &["photos is required."]);
    assert_eq!(tester.element("saved").unwrap().text(), "");
}

#[tokio::test]
async fn a_forged_id_an_upload_of_another_field_or_a_made_up_refusal_is_only_the_fields_error() {
    let setup = setup("forged", Uploads::new);
    let mut tester = visit(&setup).await;
    let mut photos = Uploader::of(&tester, "form:photos");
    let id = photos.upload("beach.png", PNG).await;
    // An upload within the field's limits, but made for another field.
    let key = UploadId::parse(&id).unwrap();
    let mut record = setup.uploads.store().record(&key).unwrap().unwrap();
    record.field = "form:notes".to_owned();
    setup.uploads.store().update(&record).unwrap();

    for forged in [id.as_str(), "!antilia-upload-too-large", "../../etc/passwd"] {
        tester
            .fire_with(
                "form",
                "submit",
                &[("title", "Summer"), ("photos", forged), ("save", "")],
            )
            .await;
        tester
            .assert_feedback(
                "messages",
                &["An upload is not finished, or no longer there: choose its file again."],
            )
            .assert_attribute("form:photos", "aria-invalid", "true");
    }
    assert_eq!(tester.element("saved").unwrap().text(), "");
    assert!(
        setup.uploads.store().record(&key).unwrap().is_some(),
        "another field's upload stays its own"
    );
}

// What the field tells, and is told, in the browser.

/// Whether the upload field at `path` offers to go on with the upload `id`.
fn offers(tester: &Tester, path: &str, id: &str) -> bool {
    let html = tester.element(path).unwrap().html().to_owned();
    html.contains(&format!("data-state=\"interrupted\" data-upload-id=\"{id}\""))
}

#[tokio::test]
async fn the_fields_of_a_context_offer_the_uploads_their_owner_left_unfinished_in_it_on_any_page() {
    let setup = setup("offered", Uploads::new);
    let mut tester = visit(&setup).await;
    // A field without a context leaves its uploads unfinished to the browser, which remembers them.
    let mut photos = Uploader::of(&tester, "form:photos");
    let url = photos.started(33, "beach.png").await;
    assert_eq!(photos.patch(&url, 0, &PNG[..16]).await.status, StatusCode::NO_CONTENT);
    tester.start::<AlbumPage>(()).await;
    assert!(!offers(&tester, "form:photos", &id_of(&url)));

    tester.start::<TripPage>(()).await;
    let mut notes = Uploader::of(&tester, "form:notes");
    let answer = notes.start_told(33, "sea.png", "image/png", 7).await;
    let url = answer.header("location").unwrap().to_owned();
    assert_eq!(notes.patch(&url, 0, &PNG[..16]).await.status, StatusCode::NO_CONTENT);
    let sea = id_of(&url);
    tester.start::<TripPage>(()).await;
    assert!(offers(&tester, "form:photos", &sea));
    assert!(offers(&tester, "form:notes", &sea));
    tester.assert_contains("data-sent=\"16\" data-type=\"image/png\" data-modified=\"7\"");
    tester.start::<AlbumPage>(()).await;
    assert!(
        !offers(&tester, "form:photos", &sea) && !offers(&tester, "form:notes", &sea),
        "no field of the context"
    );
    let mut other = Tester::new(setup.app.clone());
    other.start::<TripPage>(()).await;
    assert!(!offers(&other, "form:photos", &sea), "another session's");

    // Nor once it is finished, nor by a field that does not take its type.
    let answer = notes.start_told(5, "plan.txt", "text/plain", 7).await;
    let plan = answer.header("location").unwrap().to_owned();
    assert_eq!(notes.patch(&plan, 0, b"Pl").await.status, StatusCode::NO_CONTENT);
    let plan = id_of(&plan);
    assert_eq!(notes.patch(&url, 16, &PNG[16..]).await.status, StatusCode::NO_CONTENT);
    tester.start::<TripPage>(()).await;
    assert!(!offers(&tester, "form:photos", &sea) && !offers(&tester, "form:notes", &sea));
    assert!(!offers(&tester, "form:photos", &plan), "a type the field does not take");
    assert!(offers(&tester, "form:notes", &plan));
}

#[tokio::test]
async fn the_fields_of_a_context_take_its_uploads_and_a_field_holds_so_many_bytes_together() {
    let setup = setup("context", Uploads::new);
    let mut tester = Tester::new(setup.app.clone());
    tester.start::<TripPage>(()).await;
    let mut notes = Uploader::of(&tester, "form:notes");
    let beach = notes.upload("beach.png", PNG).await;

    // The photos take the notes' upload, as a field of the same context; another context's field does not.
    tester
        .fire_with("form", "submit", &[("title", "Trip"), ("photos", &beach), ("save", "")])
        .await;
    assert_eq!(tester.element("saved").unwrap().text(), "beach.png");
    tester.start::<SharedPage>(()).await;
    tester
        .fire_with("form", "submit", &[("title", "Trip"), ("notes", &beach), ("save", "")])
        .await;
    tester.assert_feedback(
        "messages",
        &["An upload is not finished, or no longer there: choose its file again."],
    );

    // Any number of notes, of 40 bytes together at most: one that would go over is refused as it starts.
    tester.start::<TripPage>(()).await;
    let mut notes = Uploader::of(&tester, "form:notes");
    let refused = notes.start(8, "more.txt").await;
    assert_eq!(refused.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(refused.header("antilia-upload-error"), Some("antilia-upload-too-much"));
    notes.started(7, "less.txt").await;
    tester.assert_contains(
        "<li data-error=\"antilia-upload-too-much\">The files weigh more than 40 B together, the most sent at once.</li>",
    );

    // Nor does a submit give them more.
    let sea = Uploader::of(&tester, "form:photos").upload("sea.png", PNG).await;
    tester
        .fire_with(
            "form",
            "submit",
            &[("photos", &beach), ("notes", &beach), ("notes", &sea), ("save", "")],
        )
        .await;
    tester.assert_feedback(
        "messages",
        &["The files weigh more than 40 B together, the most sent at once."],
    );

    // A field of any number of files takes up to a thousand a submit.
    let ids: Vec<String> = (0..1001).map(|at| format!("{at:032x}")).collect();
    let many: Vec<(&str, &str)> = [("photos", beach.as_str())]
        .into_iter()
        .chain(ids.iter().map(|id| ("notes", id.as_str())))
        .chain([("save", "")])
        .collect();
    tester.fire_with("form", "submit", &many).await;
    tester.assert_feedback("messages", &["1000 files at most: take one out first."]);
}

#[tokio::test]
async fn the_field_tells_its_handlers_of_each_upload_finished_failed_or_canceled() {
    let setup = setup("heard", Uploads::new);
    let mut tester = Tester::new(setup.app.clone());
    tester.start::<HeardPage>(()).await;
    for event in [UPLOADED_EVENT, FAILED_EVENT, CANCELED_EVENT] {
        let url = tester.event_url("form:photos", event);
        tester.assert_attribute("form:photos", &format!("data-bails-on-{event}"), &url);
        tester.assert_no_attribute("form:notes", &format!("data-bails-on-{event}"));
    }

    let mut photos = Uploader::of(&tester, "form:photos");
    let beach = photos.upload("beach.png", PNG).await;
    tester
        .fire_with(
            "form:photos",
            UPLOADED_EVENT,
            &[
                ("id", &beach),
                ("name", "beach.png"),
                ("type", "image/png"),
                ("size", "33"),
            ],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    tester
        .fire_with(
            "form:photos",
            FAILED_EVENT,
            &[("name", "C:\\photos\\sea.png"), ("error", "antilia-upload-too-large")],
        )
        .await;
    tester
        .fire_with("form:photos", CANCELED_EVENT, &[("name", "sky.png")])
        .await;
    let told = [
        "uploaded beach.png 33",
        "failed sea.png antilia-upload-too-large",
        "canceled sky.png",
    ];
    assert_eq!(heard(&setup), told);

    // An upload unfinished, another field's, or made up, and a reason made up are refused.
    let unfinished = id_of(&photos.started(33, "sea.png").await);
    let other = Uploader::of(&tester, "form:notes").upload("notes.txt", b"Notes").await;
    let long = "a".repeat(65);
    let mut refused: Vec<(&str, Vec<(&str, &str)>)> = Vec::new();
    for id in [unfinished.as_str(), other.as_str(), "../../etc/passwd", ""] {
        refused.push((UPLOADED_EVENT, vec![("id", id)]));
    }
    for error in ["", "<b>", "Too-Large", long.as_str()] {
        refused.push((FAILED_EVENT, vec![("name", "sea.png"), ("error", error)]));
    }
    for (event, fields) in refused {
        tester.start::<HeardPage>(()).await;
        tester.fire_with("form:photos", event, &fields).await;
        assert_eq!(tester.status(), StatusCode::BAD_REQUEST, "{event} {fields:?}");
    }
    assert_eq!(heard(&setup), told);
}

#[tokio::test]
async fn an_answer_pauses_and_resumes_the_uploads_of_a_field() {
    let setup = setup("calls", Uploads::new);
    let mut tester = Tester::new(setup.app.clone());
    tester.start::<HeardPage>(()).await;
    tester.fire_with("form", "submit", &[("title", ""), ("save", "")]).await;
    let calls = tester.calls();
    assert!(
        calls.iter().any(|call| call.name == "antilia.upload.pause"
            && call.args == [serde_json::json!({ "id": "bails-form:photos" })]),
        "{calls:?}"
    );
    tester.click("logout").await;
    let calls = tester.calls();
    assert!(
        calls.iter().any(|call| call.name == "antilia.upload.resume"
            && call.args == [serde_json::json!({ "id": "bails-form:photos" })]),
        "{calls:?}"
    );
}

// Files sent whole, when the uploader did not start.

/// A part of a submit's body that no page offers, as a forged grant: a field, or a file with its name, type and bytes.
enum Part<'a> {
    Text(&'a str, &'a str),
    File(&'a str, &'a str, &'a str, &'a [u8]),
}

const BOUNDARY: &str = "----bails-uploads-boundary";

/// The body of a submit of the album's form with `parts`, sent as `multipart/form-data`, as the client sends a form
/// whose file input holds a file: the page's state and request token first.
fn body(tester: &Tester, parts: &[Part<'_>]) -> Vec<u8> {
    let (state, token) = (meta(tester, "bails-state"), meta(tester, "bails-token"));
    let tokens = [Part::Text("bails-state", &state), Part::Text("bails-token", &token)];
    let mut body = Vec::new();
    for part in tokens.iter().chain(parts) {
        body.extend_from_slice(format!("--{BOUNDARY}\r\n").as_bytes());
        match part {
            Part::Text(name, value) => {
                body.extend_from_slice(format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes());
                body.extend_from_slice(value.as_bytes());
            }
            Part::File(name, file, kind, bytes) => {
                body.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{name}\"; filename=\"{file}\"\r\nContent-Type: \
                         {kind}\r\n\r\n"
                    )
                    .as_bytes(),
                );
                body.extend_from_slice(bytes);
            }
        }
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

/// Posts `body` to the album's form, without the client's Ajax, and follows the answer to the page's new version; the
/// answer's status.
async fn post(tester: &mut Tester, body: Vec<u8>) -> StatusCode {
    let url = tester
        .element("form")
        .and_then(|form| form.attribute("data-bails-on-submit").map(str::to_owned))
        .expect("the form takes a submit");
    let mut sender = Uploader::of(tester, "form:photos");
    let request = Request::post(&url)
        .header("host", "bails.test")
        .header("origin", "http://bails.test")
        .header("cookie", &sender.cookies)
        .header("content-type", format!("multipart/form-data; boundary={BOUNDARY}"))
        .body(Body::from(body))
        .unwrap();
    let app = &mut sender.app;
    poll_fn(|cx| <App as Service<Request<Body>>>::poll_ready(app, cx))
        .await
        .unwrap();
    let answer = app.call(request).await.unwrap();
    let status = answer.status();
    if status == StatusCode::SEE_OTHER {
        let location = answer.headers()["location"].to_str().unwrap().to_owned();
        tester.get(&location).await;
    }
    status
}

/// The files the handler kept, sorted.
fn kept(setup: &Setup) -> Vec<Vec<u8>> {
    let mut files: Vec<Vec<u8>> = std::fs::read_dir(&setup.kept)
        .unwrap()
        .map(|entry| std::fs::read(entry.unwrap().path()).unwrap())
        .collect();
    files.sort();
    files
}

#[tokio::test]
async fn a_file_sent_whole_with_the_form_goes_into_the_store_and_the_handler_takes_it() {
    let setup = setup("whole", |store| Uploads::builder(store).chunk_size(8).build());
    let mut tester = visit(&setup).await;
    let csv = "day,sun\n1,yes\n".as_bytes();

    // Each field's grant goes before its file, as the field writes it before its file input.
    tester
        .form("form")
        .fill("title", "Summer")
        .attach("photos", "C:\\holiday\\beach.png", "image/png", PNG)
        .attach("notes", "days.csv", "text/csv", csv)
        .submit_with("save")
        .await;

    tester
        .assert_status(StatusCode::OK)
        .assert_feedback("messages", &[])
        .assert_text("saved", "beach.png (image/png), days.csv (text/csv)");
    assert_eq!(kept(&setup), [csv.to_vec(), PNG.to_vec()]);
    assert_eq!(setup.uploads.store().records().unwrap(), []);
}

#[tokio::test]
async fn a_file_sent_whole_too_large_of_another_type_or_one_too_many_is_its_fields_error_and_is_deleted() {
    let setup = setup("whole-refused", Uploads::new);
    let mut tester = visit(&setup).await;
    let large = [PNG, &[0; 1000]].concat();

    for (file, bytes, message) in [
        ("big.png", &large[..], "Larger than 1000 B, the most for a file."),
        (
            "fake.png",
            "text, named as an image".as_bytes(),
            "The file is not of a type this field takes.",
        ),
        // Too short for its type to be anything but text, which the field tells once it ended.
        ("short.png", b"PNG", "The file is not of a type this field takes."),
    ] {
        tester
            .form("form")
            .fill("title", "Summer")
            .attach("photos", file, "image/png", bytes)
            .submit_with("save")
            .await;
        tester
            .assert_status(StatusCode::OK)
            .assert_feedback("messages", &[message])
            .assert_attribute("form:photos", "aria-invalid", "true")
            .assert_value("form:title", "Summer");
        assert_eq!(setup.uploads.store().records().unwrap(), [], "{file}");
    }

    // One file more than the field takes: the two before it are kept, and listed, for the form to send again.
    tester
        .form("form")
        .attach("photos", "1.png", "image/png", PNG)
        .attach("photos", "2.png", "image/png", PNG)
        .attach("photos", "3.png", "image/png", PNG)
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["2 files at most: take one out first."]);
    assert_eq!(setup.uploads.store().records().unwrap().len(), 2);
    assert_eq!(
        tester
            .element("form:photos")
            .unwrap()
            .html()
            .matches(" data-upload-id=")
            .count(),
        2
    );

    tester.set_javascript(false);
    tester.form("form").submit_with("save").await;
    tester
        .assert_feedback("messages", &[])
        .assert_text("saved", "1.png (image/png), 2.png (image/png)");
}

#[tokio::test]
async fn a_file_sent_whole_needs_its_fields_grant_for_the_same_session() {
    let setup = setup("whole-grant", Uploads::new);
    let mut tester = visit(&setup).await;
    let theirs = grant_of(&visit(&setup).await, "form:photos");
    let notes = grant_of(&tester, "form:notes");

    for grant in [None, Some(theirs.as_str()), Some("forged.grant")] {
        let mut parts = vec![Part::Text("title", "Summer")];
        parts.extend(grant.map(|grant| Part::Text("photos.grant", grant)));
        parts.extend([Part::File("photos", "a.png", "image/png", PNG), Part::Text("save", "")]);
        let body = body(&tester, &parts);
        assert_eq!(post(&mut tester, body).await, StatusCode::SEE_OTHER);
        tester.assert_feedback("messages", &["This page is too old to continue the upload: reload it."]);
    }
    assert_eq!(setup.uploads.store().records().unwrap(), []);

    // The grant of another field keeps the file for that one, which this field does not take.
    let body = body(
        &tester,
        &[
            Part::Text("title", "Summer"),
            Part::Text("photos.grant", &notes),
            Part::File("photos", "a.txt", "text/plain", b"Sunny."),
            Part::Text("save", ""),
        ],
    );
    assert_eq!(post(&mut tester, body).await, StatusCode::SEE_OTHER);
    tester.assert_feedback(
        "messages",
        &["An upload is not finished, or no longer there: choose its file again."],
    );
    assert_eq!(tester.element("saved").unwrap().text(), "");
}

#[tokio::test]
async fn a_body_broken_off_keeps_none_of_its_files() {
    let setup = setup("whole-broken", Uploads::new);
    let mut tester = visit(&setup).await;
    let grant = grant_of(&tester, "form:photos");
    let mut body = body(
        &tester,
        &[
            Part::Text("title", "Summer"),
            Part::Text("photos.grant", &grant),
            Part::File("photos", "a.png", "image/png", PNG),
            Part::File("photos", "b.png", "image/png", PNG),
        ],
    );
    body.truncate(body.len() - 20);

    assert_eq!(post(&mut tester, body).await, StatusCode::BAD_REQUEST);
    assert_eq!(setup.uploads.store().records().unwrap(), []);
    assert_eq!(kept(&setup), Vec::<Vec<u8>>::new());
}

// The contract of `@antilia/rendered` (#400).

/// The states of the contract the module makes in the browser.
const MODULE_STATES: [&str; 10] = [
    "taken",
    "ready",
    "uploading",
    "paused",
    "done",
    "failed",
    "recalled",
    "reconnected",
    "over",
    "rejected",
];

/// The upload of the fixture of the state `holding`, which stands for the one the field holds.
const HELD: &str = "2c95d482b64c6f5505db2b29d2790feb";

/// The markup of the page's own in the notes' element, which the field writes after its own.
const OWN: &str = "<p>Notes as text.</p>";

/// What in the upload field at `path` of the page breaks the contract's `state`, whose fixture `name` it should be, with
/// the values only a render knows, `(rendered, fixture's)`, put as the fixture has them.
fn contract_check(tester: &Tester, path: &str, state: &str, name: &str, fixed: &[(&str, &str)]) -> Vec<String> {
    let contract = markup_contract::contract("uploader");
    let html = fixed
        .iter()
        .fold(tester.html().to_owned(), |html, (rendered, fixture)| {
            html.replace(rendered, fixture)
        });
    let field = format!("[data-antilia-upload][data-place=\"{path}\"]");
    markup_contract::check(&contract, state, name, &html, &field)
}

#[tokio::test]
async fn the_markup_of_each_state_the_server_writes_keeps_the_contract_of_advanced_widgets() {
    let setup = setup("contract", Uploads::new);
    let mut tester = visit(&setup).await;
    let photos = grant_of(&tester, "form:photos");
    let notes = grant_of(&tester, "form:notes");
    // The markup the page's template holds in the notes' element is the page's, not the uploader's.
    let grants = [
        (photos.as_str(), "grant-of-photos"),
        (notes.as_str(), "grant-of-notes"),
        (OWN, ""),
    ];
    let mut checked = BTreeSet::new();
    for (path, state, fixture) in [
        ("form:photos", "written", "written.html"),
        ("form:notes", "written", "written-one.html"),
        ("form:photos", "no-script", "no-script.html"),
    ] {
        assert_eq!(
            contract_check(&tester, path, state, fixture, &grants),
            Vec::<String>::new(),
            "{state}: {fixture}"
        );
        checked.insert((state, fixture));
    }

    // A form refused keeps the upload finished, which the field writes with the hidden input that sends it.
    let first = Uploader::of(&tester, "form:photos").upload("beach.png", PNG).await;
    tester
        .fire_with("form", "submit", &[("title", ""), ("photos", &first), ("save", "")])
        .await;
    let photos = grant_of(&tester, "form:photos");
    assert_eq!(
        contract_check(
            &tester,
            "form:photos",
            "holding",
            "holding.html",
            &[(photos.as_str(), "grant-of-photos"), (first.as_str(), HELD)]
        ),
        Vec::<String>::new()
    );
    checked.insert(("holding", "holding.html"));

    let mut locked = Tester::new(setup.app.clone());
    locked.start::<LockedPage>(()).await;
    let notes = grant_of(&locked, "form:notes");
    assert_eq!(
        contract_check(
            &locked,
            "form:notes",
            "disabled",
            "disabled.html",
            &[(notes.as_str(), "grant-of-notes"), (OWN, "")]
        ),
        Vec::<String>::new()
    );
    checked.insert(("disabled", "disabled.html"));

    for (state, fixture, mut tester) in [
        ("settings", "settings.html", Tester::new(setup.app.clone())),
        ("written-button", "written-button.html", Tester::new(setup.app.clone())),
    ] {
        if state == "settings" {
            tester.start::<SettingsPage>(()).await;
        } else {
            tester.start::<ButtonPage>(()).await;
        }
        let photos = grant_of(&tester, "form:photos");
        assert_eq!(
            contract_check(
                &tester,
                "form:photos",
                state,
                fixture,
                &[(photos.as_str(), "grant-of-photos")]
            ),
            Vec::<String>::new(),
            "{state}"
        );
        checked.insert((state, fixture));
    }

    // An upload left unfinished in a context is offered by its fields as a page loads, to go on with once its file is
    // chosen again.
    tester.start::<TripPage>(()).await;
    let mut uploader = Uploader::of(&tester, "form:notes");
    let answer = uploader.start_told(33, "beach.png", "image/png", 1).await;
    let url = answer.header("location").unwrap().to_owned();
    assert_eq!(uploader.patch(&url, 0, &PNG[..16]).await.status, StatusCode::NO_CONTENT);
    tester.start::<TripPage>(()).await;
    let photos = grant_of(&tester, "form:photos");
    let id = id_of(&url);
    assert_eq!(
        contract_check(
            &tester,
            "form:photos",
            "offering",
            "offering.html",
            &[(photos.as_str(), "grant-of-photos"), (id.as_str(), HELD)]
        ),
        Vec::<String>::new()
    );
    checked.insert(("offering", "offering.html"));

    let contract = markup_contract::contract("uploader");
    for (state, expected) in &contract.states {
        for fixture in &expected.fixtures {
            assert!(
                MODULE_STATES.contains(&state.as_str()) || checked.contains(&(state.as_str(), fixture.as_str())),
                "the contract's {state}: {fixture} is checked"
            );
        }
    }
}

#[tokio::test]
async fn markup_that_breaks_the_uploaders_contract_fails_its_check() {
    let setup = setup("contract-broken", Uploads::new);
    let tester = visit(&setup).await;
    let photos = grant_of(&tester, "form:photos");
    let notes = grant_of(&tester, "form:notes");
    let check = |fixed: &[(&str, &str)]| contract_check(&tester, "form:photos", "written", "written.html", fixed);

    assert_eq!(check(&[(photos.as_str(), "grant-of-photos")]), Vec::<String>::new());
    // A grant is the field's own: another's, or one left as rendered, is not the fixture's.
    assert!(!check(&[(notes.as_str(), "grant-of-photos")]).is_empty());
    assert!(!check(&[]).is_empty());
    assert!(
        !check(&[
            (photos.as_str(), "grant-of-photos"),
            (r#"data-max-files="2""#, r#"data-max-files="3""#)
        ])
        .is_empty()
    );
    assert_eq!(
        check(&[
            (photos.as_str(), "grant-of-photos"),
            ("data-antilia-upload=", "data-antilia-uploads=")
        ]),
        [r#"the page has no [data-antilia-upload][data-place="form:photos"]"#]
    );
}
