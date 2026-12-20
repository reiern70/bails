//! The resumable uploads, `/resumable-upload`.

use std::collections::HashSet;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use antilia_widgets::ThrottlePanel;
use antilia_widgets::upload::{DiskStore, Owner, Upload, UploadField, UploadId, UploadRecord, UploadStore, Uploads};
use bails::{
    Args, CheckBox, Component, ComponentExt, Container, EventContext, Form, Label, Link, ListView, Page, PageContext,
    Result, SessionKey, template,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, part, text_with};
use crate::upload::sized;

#[template("resumable_upload.html")]
struct ResumableUploadView;

const MIB: u64 = 1024 * 1024;

/// The largest file the field takes.
pub const MAX_SIZE: u64 = 100 * MIB;

/// The size of the chunks.
pub const CHUNK_SIZE: u64 = 8 * MIB;

/// How many uploads a session may have unfinished.
pub const MAX_UNFINISHED: usize = 5;

/// The bytes a session's unfinished uploads may hold.
pub const MAX_UNFINISHED_BYTES: u64 = 300 * MIB;

/// The bytes all uploads may hold.
pub const MAX_TOTAL_BYTES: u64 = 1024 * MIB;

/// How many files go at once.
pub const AT_ONCE: usize = 2;

/// How long the server keeps an upload after its last chunk.
pub const EXPIRY: Duration = Duration::from_secs(30 * 60);

/// The part of the showcase the uploads belong to, whose unfinished ones the page lists.
const CONTEXT: &str = "resumable-demo";

/// The most files listed as received.
const RECEIVED_MAX: usize = 12;

/// The units of the sizes.
const UNITS: [&str; 4] = ["bytes", "KB", "MB", "GB"];

/// The sessions whose chunks break off now and then.
static BREAKING: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// A file received whole.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Receipt {
    pub id: u64,
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

/// An upload not finished.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Unfinished {
    pub id: String,
    pub name: String,
    pub offset: u64,
    pub length: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ResumableDemo {
    pub frame: Frame,
    pub uploads: Vec<Upload>,
    pub breaking: bool,
    pub receipts: Vec<Receipt>,
    pub unfinished: Vec<Unfinished>,
    pub count: u64,
}

impl Framed for ResumableDemo {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl ResumableDemo {
    fn receipt(&self, id: u64) -> Option<&Receipt> {
        self.receipts.iter().find(|receipt| receipt.id == id)
    }

    fn upload(&self, id: &str) -> Option<&Unfinished> {
        self.unfinished.iter().find(|upload| upload.id == id)
    }
}

/// The resumable uploads' page.
pub struct ResumableUploadPage;

impl Page for ResumableUploadPage {
    type Params = ();
    type State = ResumableDemo;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<ResumableDemo> {
        let session = cx.session_key();
        Ok(ResumableDemo {
            frame: Frame::of(cx),
            breaking: session.as_ref().is_some_and(|key| breaks(key.as_str())),
            unfinished: unfinished(cx.extension::<Uploads>(), session),
            ..ResumableDemo::default()
        })
    }

    fn build(state: &ResumableDemo) -> Box<dyn Component<ResumableDemo>> {
        Box::new(ResumableUploadView {
            layout: demo(state.frame.notifications, Demo::shown_by("resumable_upload.rs")),
            speed: ThrottlePanel::new(part(
                |frame| &frame.throttle.slowdown,
                |frame| &mut frame.throttle.slowdown,
            )),
            form: Form::new(resumable_upload_view::Form {
                uploads: UploadField::new(bails::lens!(ResumableDemo => uploads))
                    .max_files(20)
                    .max_size(MAX_SIZE)
                    .at_once(AT_ONCE)
                    .context(CONTEXT)
                    .on("uploaded", received),
            }),
            limits: Label::new(|_: &ResumableDemo| {
                text_with(
                    "resumable-limits",
                    &Args::new()
                        .with("size", sized(MAX_SIZE, UNITS))
                        .with("chunk", sized(CHUNK_SIZE, UNITS))
                        .with("uploads", MAX_UNFINISHED)
                        .with("minutes", EXPIRY.as_secs() / 60),
                )
            }),
            breaking: CheckBox::new(bails::lens!(ResumableDemo => breaking)).on_update(
                "change",
                |state: &mut ResumableDemo, cx| {
                    if let Some(session) = cx.page_context().session_key() {
                        let mut breaking = BREAKING.lock().unwrap_or_else(PoisonError::into_inner);
                        let sessions = breaking.get_or_insert_with(HashSet::new);
                        if state.breaking {
                            sessions.insert(session.to_string());
                        } else {
                            sessions.remove(&session.to_string());
                        }
                    }
                    cx.keep_page();
                },
            ),
            tracked: Container::new(resumable_upload_view::Tracked {
                uploads: ListView::new(
                    |state: &ResumableDemo| {
                        state
                            .unfinished
                            .iter()
                            .map(|upload| upload.id.clone())
                            .collect::<Vec<_>>()
                    },
                    |id: String| {
                        let (named, told, discarded) = (id.clone(), id.clone(), id);
                        resumable_upload_view::tracked::Uploads {
                            name: Label::new(move |state: &ResumableDemo| {
                                state
                                    .upload(&named)
                                    .map(|upload| upload.name.clone())
                                    .unwrap_or_default()
                            }),
                            progress: Label::new(move |state: &ResumableDemo| {
                                state
                                    .upload(&told)
                                    .map(|upload| {
                                        text_with(
                                            "resumable-tracked-progress",
                                            &Args::new()
                                                .with("sent", sized(upload.offset, UNITS))
                                                .with("size", sized(upload.length, UNITS)),
                                        )
                                    })
                                    .unwrap_or_default()
                            }),
                            discard: Link::new(move |state: &mut ResumableDemo, cx: &mut EventContext<'_>| {
                                let session = cx.page_context().session_key();
                                let uploads = cx.extension::<Uploads>();
                                if let (Some(uploads), Some(key), Some(id)) =
                                    (uploads, session.clone(), UploadId::parse(&discarded))
                                    && let Err(error) = uploads.discard(&Owner::Session(key), &id)
                                {
                                    cx.error(error.to_string());
                                    cx.add("notifications");
                                }
                                state.unfinished = unfinished(uploads, session);
                                cx.add("tracked");
                            }),
                        }
                    },
                ),
                none: Container::empty().visible_when(|state: &ResumableDemo| state.unfinished.is_empty()),
            })
            .with_markup_id(),
            received: Container::new(resumable_upload_view::Received {
                table: Container::new(resumable_upload_view::received::Table {
                    files: ListView::new(
                        |state: &ResumableDemo| state.receipts.iter().map(|receipt| receipt.id).collect::<Vec<_>>(),
                        |id: u64| resumable_upload_view::received::table::Files {
                            name: Label::new(move |state: &ResumableDemo| {
                                state
                                    .receipt(id)
                                    .map(|receipt| receipt.name.clone())
                                    .unwrap_or_default()
                            }),
                            size: Label::new(move |state: &ResumableDemo| {
                                state
                                    .receipt(id)
                                    .map(|receipt| sized(receipt.size, UNITS))
                                    .unwrap_or_default()
                            }),
                            sha256: Label::new(move |state: &ResumableDemo| {
                                state
                                    .receipt(id)
                                    .map(|receipt| receipt.sha256.clone())
                                    .unwrap_or_default()
                            }),
                        },
                    ),
                })
                .visible_when(|state: &ResumableDemo| !state.receipts.is_empty()),
                none: Container::empty().visible_when(|state: &ResumableDemo| state.receipts.is_empty()),
            })
            .with_markup_id(),
        })
    }
}

/// Takes a file the field says the server holds whole: reads its SHA-256 and deletes it.
fn received(state: &mut ResumableDemo, cx: &mut EventContext<'_>) {
    let session = cx.page_context().session_key().map(|key| key.to_string());
    let uploads = cx.extension::<Uploads>();
    let id = cx
        .param::<String>("id")
        .ok()
        .flatten()
        .and_then(|id| UploadId::parse(&id));
    if let (Some(uploads), Some(session), Some(id)) = (uploads, session.as_deref(), id)
        && let Ok(Some(record)) = uploads.store().record(&id)
        && record.session == session
        && record.context.as_deref() == Some(CONTEXT)
        && record.is_finished()
    {
        match digest(uploads.store(), &id) {
            Ok(sha256) => {
                state.count += 1;
                state.receipts.insert(
                    0,
                    Receipt {
                        id: state.count,
                        name: record.name.clone(),
                        size: record.length,
                        sha256,
                    },
                );
                state.receipts.truncate(RECEIVED_MAX);
            }
            Err(error) => cx.error(error.to_string()),
        }
        let _ = uploads.store().delete(&id);
        cx.add("received");
        cx.add("notifications");
    }
    state.unfinished = unfinished(uploads, cx.page_context().session_key());
    cx.add("tracked");
}

/// The SHA-256 of upload `id`'s bytes, in hex.
fn digest(store: &dyn UploadStore, id: &UploadId) -> io::Result<String> {
    let mut bytes = store.open(id)?;
    let (mut hasher, mut buffer) = (Sha256::new(), vec![0; 64 * 1024]);
    loop {
        let read = bytes.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The uploads of `session` the field did not finish.
fn unfinished(uploads: Option<&Uploads>, session: Option<SessionKey>) -> Vec<Unfinished> {
    let (Some(uploads), Some(session)) = (uploads, session) else {
        return Vec::new();
    };
    uploads
        .unfinished(&Owner::Session(session))
        .unwrap_or_default()
        .into_iter()
        .filter(|record| record.context.as_deref() == Some(CONTEXT))
        .map(|record| Unfinished {
            id: record.id.to_string(),
            name: record.name,
            offset: record.offset,
            length: record.length,
        })
        .collect()
}

/// Whether the chunks of `session` break off now and then.
fn breaks(session: &str) -> bool {
    BREAKING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|sessions| sessions.contains(session))
}

/// The uploads of the showcase, in a folder of the system's temporary one.
pub fn uploads(folder: &Path) -> io::Result<Uploads> {
    let store = DiskStore::new(folder)?;
    Ok(Uploads::builder(Breaking {
        store,
        chunks: AtomicU64::new(0),
    })
    .chunk_size(CHUNK_SIZE)
    .expiry(EXPIRY)
    .max_unfinished(MAX_UNFINISHED)
    .max_unfinished_bytes(MAX_UNFINISHED_BYTES)
    .max_total_bytes(MAX_TOTAL_BYTES)
    .build())
}

/// A store that breaks off one chunk in three of the sessions that asked for it, after part of its bytes.
struct Breaking {
    store: DiskStore,
    chunks: AtomicU64,
}

impl UploadStore for Breaking {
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
        let broken = bytes.len() > 128 * 1024
            && self.store.record(id)?.is_some_and(|record| breaks(&record.session))
            && self.chunks.fetch_add(1, Ordering::Relaxed) % 3 == 2;
        if broken {
            self.store.write(id, offset, &bytes[..bytes.len() / 2])?;
            return Err(io::Error::other("The demo broke the connection off"));
        }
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
        self.store.free_space()
    }
}
