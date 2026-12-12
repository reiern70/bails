//! The files of upload fields sent whole, in a submit's `multipart/form-data` body: when the uploader did not start,
//! the field's file input stays in the form, which sends its files after the field's grant. Each goes into the store as
//! its bytes come, within the grant's limits, as the tus server's pieces do; the field's value is its id.

use std::io;

use bails::form::{FilePart, FileParts, FileSink, ValidationError};

use super::field::{GRANT_SUFFIX, human_size};
use super::tus::{content_type, file_name, keys, show_type, wrong_type};
use super::types::{SIGNATURE_LEN, detect, is_text};
use super::{Busy, FileType, Grant, Refusal, Room, UploadId, UploadRecord, Uploads, now};

/// The bytes of a text kept from one write to the next, so a character cut between two writes is whole.
const TAIL: usize = 3;

impl FileParts for Uploads {
    fn start(&self, part: &FilePart<'_>) -> Result<Box<dyn FileSink>, ValidationError> {
        self.sweep_now_and_then();
        let now = now();
        // A grant is the session's: a part without one has none (#178).
        let session = part
            .session_key()
            .ok_or_else(|| ValidationError::new(keys::GRANT))?
            .as_str();
        let grant = part
            .field(&format!("{}{GRANT_SUFFIX}", part.name()))
            .and_then(|sealed| Grant::open(sealed, self.key(), session))
            .filter(|grant| grant.expires > now)
            .ok_or_else(|| ValidationError::new(keys::GRANT))?;
        let room = match self.admit(session, &grant, None, now) {
            Ok(Ok(room)) => room,
            Ok(Err(refused)) => return Err(refused.error()),
            Err(error) => return broken(error),
        };

        let record = UploadRecord {
            id: UploadId::generate(),
            session: session.to_owned(),
            owner: grant.owner,
            field: grant.field,
            context: grant.context,
            name: file_name(part.file_name()),
            content_type: content_type(part.content_type().unwrap_or_default()),
            told_type: content_type(part.content_type().unwrap_or_default()),
            modified: 0,
            // Not known until its bytes ended: no piece of tus goes on with it meanwhile, nor does a field take it.
            length: u64::MAX,
            offset: 0,
            max_size: grant.max_size,
            types: grant.types,
            detected: None,
            typed: false,
            created: now,
            touched: now,
        };
        let busy = self
            .lock(&record.id)
            .expect("a new upload is in no other request's use");
        if let Err(error) = self.store().create(&record) {
            return broken(error);
        }
        Ok(Box::new(Whole {
            uploads: self.clone(),
            record,
            _busy: busy,
            room,
            buffer: Vec::new(),
            size: 0,
            head: Vec::new(),
            tail: Vec::new(),
            failed: None,
            kept: false,
        }))
    }
}

impl Refusal {
    /// The field's error for a file refused.
    fn error(self) -> ValidationError {
        let error = ValidationError::new(self.key());
        match self {
            Self::TooMany(most) | Self::TooManyAtOnce(most) => error.with("count", most),
            Self::TooMuchTogether(most) => error.with("total", human_size(most)),
            Self::TooMuch | Self::NoRoom => error,
        }
    }
}

/// What a file is refused for when the store failed: no room, which the field says; else the file's bytes go
/// nowhere and the request fails once the body came.
fn broken(error: io::Error) -> Result<Box<dyn FileSink>, ValidationError> {
    if error.kind() == io::ErrorKind::StorageFull {
        Err(ValidationError::new(keys::NO_ROOM))
    } else {
        Ok(Box::new(Broken(error)))
    }
}

/// A file the store failed to take.
struct Broken(io::Error);

impl FileSink for Broken {
    fn write(&mut self, _bytes: &[u8]) -> Result<(), ValidationError> {
        Ok(())
    }

    fn finish(self: Box<Self>) -> io::Result<String> {
        Err(self.0)
    }
}

/// A file coming whole into the store: written a piece of the uploads' chunk size at a time, its type told by its
/// first bytes, and checked for text with every write.
struct Whole {
    uploads: Uploads,
    record: UploadRecord,
    /// Keeps the sweep off the upload while it comes.
    _busy: Busy,
    /// The bytes it may hold, as it started.
    room: Room,
    /// The bytes not written into the store yet.
    buffer: Vec<u8>,
    /// The bytes that came.
    size: u64,
    /// Its first bytes, until they tell its type.
    head: Vec<u8>,
    /// The last bytes of a text, up to [`TAIL`].
    tail: Vec<u8>,
    /// What the store failed with: the rest goes nowhere, and the request fails once the body came.
    failed: Option<io::Error>,
    /// Whether it was kept, so it is not deleted as it goes.
    kept: bool,
}

impl Whole {
    /// Tells the file's type once its first bytes came, then checks each piece of a text: `bytes` came after those
    /// before, and `last` when no more come. A refusal when the field does not take what the file shows.
    fn check(&mut self, bytes: &[u8], last: bool) -> Result<(), ValidationError> {
        let mut piece = bytes;
        if !self.record.typed {
            let needed = SIGNATURE_LEN as usize - self.head.len();
            let (head, rest) = piece.split_at(needed.min(piece.len()));
            self.head.extend_from_slice(head);
            piece = rest;
            if self.head.len() < SIGNATURE_LEN as usize && !last {
                return Ok(());
            }
            self.record.detected = detect(&self.head, last);
            self.record.typed = true;
            self.tail = self.head[self.head.len().saturating_sub(TAIL)..].to_vec();
        }
        if self.record.detected == Some(FileType::Text) {
            if is_text(&self.tail, piece, last) {
                self.tail.extend_from_slice(piece);
                self.tail.drain(..self.tail.len().saturating_sub(TAIL));
            } else {
                self.record.detected = None;
            }
        }
        if wrong_type(&self.record) {
            return Err(ValidationError::new(keys::WRONG_TYPE));
        }
        Ok(())
    }

    /// Writes the bytes not written yet into the store.
    fn flush(&mut self) -> Result<(), ValidationError> {
        if self.buffer.is_empty() {
            return Ok(());
        }
        let store = self.uploads.store();
        let written = store
            .write(&self.record.id, self.record.offset, &self.buffer)
            .and_then(|()| {
                self.record.offset += self.buffer.len() as u64;
                self.record.touched = now();
                store.update(&self.record)
            });
        self.buffer.clear();
        written.or_else(|error| self.fail(error))
    }

    /// The store failed with `error`: no room, which the field says; else the rest of the file goes nowhere, and the
    /// request fails once the body came.
    fn fail(&mut self, error: io::Error) -> Result<(), ValidationError> {
        if error.kind() == io::ErrorKind::StorageFull {
            return Err(ValidationError::new(keys::NO_ROOM));
        }
        self.failed = Some(error);
        Ok(())
    }
}

impl FileSink for Whole {
    fn write(&mut self, bytes: &[u8]) -> Result<(), ValidationError> {
        if self.failed.is_some() {
            return Ok(());
        }
        self.size += bytes.len() as u64;
        if self.size > self.record.max_size {
            return Err(ValidationError::new(keys::TOO_LARGE).with("size", human_size(self.record.max_size)));
        }
        if self.size > self.room.owner.min(self.room.total) {
            return Err(Refusal::NoRoom.error());
        }
        self.check(bytes, false)?;
        self.buffer.extend_from_slice(bytes);
        if self.buffer.len() as u64 >= self.uploads.chunk_size() {
            self.flush()?;
        }
        Ok(())
    }

    fn end(&mut self) -> Result<(), ValidationError> {
        if self.failed.is_some() {
            return Ok(());
        }
        self.check(&[], true)?;
        self.flush()
    }

    fn finish(mut self: Box<Self>) -> io::Result<String> {
        if let Some(error) = self.failed.take() {
            return Err(error);
        }
        self.record.length = self.record.offset;
        self.record.touched = now();
        show_type(&mut self.record);
        self.uploads.store().update(&self.record)?;
        self.kept = true;
        Ok(self.record.id.to_string())
    }
}

impl Drop for Whole {
    fn drop(&mut self) {
        if !self.kept
            && let Err(error) = self.uploads.store().delete(&self.record.id)
        {
            tracing::warn!("an upload refused or broken off could not be deleted: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::super::DiskStore;
    use super::*;

    /// A sink of a new upload of `types`, of 64 bytes at most, in a store of its own.
    fn sink(types: &[FileType]) -> Whole {
        let folder = std::env::temp_dir().join(format!("bails-whole-{}-{}", std::process::id(), UploadId::generate()));
        let uploads = Uploads::builder(DiskStore::new(folder).unwrap()).chunk_size(4).build();
        let record = UploadRecord {
            id: UploadId::generate(),
            session: "ana".into(),
            owner: None,
            field: "form:file".into(),
            context: None,
            name: "file".into(),
            content_type: "application/octet-stream".into(),
            told_type: "application/octet-stream".into(),
            modified: 0,
            length: u64::MAX,
            offset: 0,
            max_size: 64,
            types: types.to_vec(),
            detected: None,
            typed: false,
            created: 0,
            touched: 0,
        };
        uploads.store().create(&record).unwrap();
        let busy = uploads.lock(&record.id).unwrap();
        Whole {
            uploads,
            record,
            _busy: busy,
            room: Room {
                owner: u64::MAX,
                total: u64::MAX,
            },
            buffer: Vec::new(),
            size: 0,
            head: Vec::new(),
            tail: Vec::new(),
            failed: None,
            kept: false,
        }
    }

    /// Sends `bytes` to a sink of `types`, cut into two writes at `cut`; what the sink kept, or the key of its refusal.
    fn send(types: &[FileType], bytes: &[u8], cut: usize) -> Result<(Option<FileType>, Vec<u8>), String> {
        let mut sink = sink(types);
        let (first, second) = bytes.split_at(cut);
        let sent = sink
            .write(first)
            .and_then(|()| sink.write(second))
            .and_then(|()| sink.end());
        sent.map_err(|error| error.key().unwrap_or_default().to_owned())?;
        let detected = sink.record.detected;
        let uploads = sink.uploads.clone();
        let id = Box::new(sink).finish().unwrap();
        let mut kept = Vec::new();
        uploads
            .store()
            .open(&UploadId::parse(&id).unwrap())
            .unwrap()
            .read_to_end(&mut kept)
            .unwrap();
        Ok((detected, kept))
    }

    #[test]
    fn a_files_type_is_told_wherever_its_writes_cut_it() {
        let text = "Año 2026: 💶 3, y algo más de texto".as_bytes();
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01";
        for cut in 0..=text.len() {
            assert_eq!(
                send(&[FileType::Text], text, cut),
                Ok((Some(FileType::Text), text.to_vec())),
                "{cut}"
            );
        }
        for cut in 0..=png.len() {
            assert_eq!(
                send(&[FileType::Png], png, cut),
                Ok((Some(FileType::Png), png.to_vec())),
                "{cut}"
            );
            assert_eq!(
                send(&[FileType::Jpeg], png, cut),
                Err(keys::WRONG_TYPE.to_owned()),
                "{cut}"
            );
        }
        for cut in [0, 3, 20, 30] {
            // A NUL past the first bytes, and a character cut at the end.
            let nul = [&text[..25], b"\0", &text[25..]].concat();
            assert_eq!(
                send(&[FileType::Text], &nul, cut),
                Err(keys::WRONG_TYPE.to_owned()),
                "{cut}"
            );
            let cut_at_end = &text[..text.len() - 1];
            let cut_at_end = ["€".as_bytes(), cut_at_end, &"€".as_bytes()[..2]].concat();
            assert_eq!(
                send(&[FileType::Text], &cut_at_end, cut),
                Err(keys::WRONG_TYPE.to_owned()),
                "{cut}"
            );
        }
        assert_eq!(
            send(&[FileType::Png], b"PNG", 1),
            Err(keys::WRONG_TYPE.to_owned()),
            "too short"
        );
        assert_eq!(
            send(&[], b"PNG", 1),
            Ok((Some(FileType::Text), b"PNG".to_vec())),
            "any type"
        );
        assert_eq!(send(&[], &[0; 65], 30), Err(keys::TOO_LARGE.to_owned()));
    }

    #[test]
    fn a_sink_dropped_before_its_finish_deletes_its_upload() {
        let mut dropped = sink(&[]);
        dropped.write(b"0123456789").unwrap();
        let (uploads, id) = (dropped.uploads.clone(), dropped.record.id.clone());
        assert!(uploads.store().record(&id).unwrap().is_some());
        drop(dropped);
        assert!(uploads.store().record(&id).unwrap().is_none());
        assert!(uploads.lock(&id).is_some(), "nor is it in use any longer");
    }
}
