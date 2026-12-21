//! The grant an upload field writes into its page: what the uploads it starts may be, signed with the uploads' key
//! and the session's, so the server takes it only from the session the page was rendered for.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use super::{FileType, UploadRecord};

type HmacSha256 = Hmac<Sha256>;

/// What the uploads a field starts may be: the field's limits, until the grant expires.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Grant {
    /// The path of the field, whose uploads count toward its number of files.
    pub(crate) field: String,
    /// The largest a file may be, in bytes.
    pub(crate) max_size: u64,
    /// How many files the field takes; any number for zero.
    pub(crate) max_files: usize,
    /// The most bytes the field's files may hold together; `None` for no limit but each file's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) max_total: Option<u64>,
    /// The types a file may be of; any when empty.
    pub(crate) types: Vec<FileType>,
    /// When the grant expires, in seconds since 1970.
    pub(crate) expires: u64,
    /// The owner the field names; `None` for the session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) owner: Option<String>,
    /// The context the field names, whose fields go on with its uploads; `None` for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) context: Option<String>,
}

impl Grant {
    /// The grant as the page holds it: its JSON and its signature, each in URL-safe base64, joined by a dot. The
    /// signature is made with `key` over the JSON and `session`, the key of the session the page is rendered for,
    /// which the page does not hold.
    pub(crate) fn seal(&self, key: &[u8; 32], session: &str) -> String {
        let json = serde_json::to_vec(self).expect("a grant is JSON");
        let tag = mac(key, session, &json).finalize().into_bytes();
        format!("{}.{}", URL_SAFE_NO_PAD.encode(&json), URL_SAFE_NO_PAD.encode(tag))
    }

    /// The grant `sealed` holds, when it was sealed with `key` for `session`; `None` otherwise, as for a grant made for
    /// another session or changed.
    pub(crate) fn open(sealed: &str, key: &[u8; 32], session: &str) -> Option<Self> {
        let (json, tag) = sealed.split_once('.')?;
        let json = URL_SAFE_NO_PAD.decode(json).ok()?;
        let tag = URL_SAFE_NO_PAD.decode(tag).ok()?;
        mac(key, session, &json).verify_slice(&tag).ok()?;
        serde_json::from_slice(&json).ok()
    }

    /// Whether a request with the grant goes on with `record`, made in another session: an upload of the grant's owner,
    /// for its field, or for a field of its context (#1176).
    pub(crate) fn goes_on_with(&self, record: &UploadRecord) -> bool {
        self.owner.is_some()
            && record.owner == self.owner
            && match &self.context {
                Some(context) => record.context.as_ref() == Some(context),
                None => record.context.is_none() && record.field == self.field,
            }
    }
}

fn mac(key: &[u8; 32], session: &str, json: &[u8]) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC takes keys of any length");
    mac.update(b"bails upload grant\0");
    mac.update(session.as_bytes());
    mac.update(b"\0");
    mac.update(json);
    mac
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grant_opens_only_with_its_key_and_its_session() {
        let grant = Grant {
            field: "form:photos".into(),
            max_size: 1024,
            max_files: 2,
            max_total: None,
            types: vec![FileType::Png],
            expires: 2_000_000_000,
            owner: None,
            context: Some("photos".into()),
        };
        let sealed = grant.seal(&[1; 32], "ana");
        assert!(!sealed.contains("ana"), "the session is not in the page");
        assert_eq!(Grant::open(&sealed, &[1; 32], "ana"), Some(grant.clone()));
        assert_eq!(Grant::open(&sealed, &[1; 32], "luis"), None, "another session");
        assert_eq!(Grant::open(&sealed, &[2; 32], "ana"), None, "another key");

        let larger = Grant {
            max_size: 1 << 40,
            ..grant.clone()
        };
        let (_, tag) = sealed.split_once('.').unwrap();
        let forged = format!("{}.{tag}", URL_SAFE_NO_PAD.encode(serde_json::to_vec(&larger).unwrap()));
        assert_eq!(Grant::open(&forged, &[1; 32], "ana"), None, "changed limits");
        let elsewhere = Grant {
            context: Some("videos".into()),
            ..grant.clone()
        };
        let forged = format!(
            "{}.{tag}",
            URL_SAFE_NO_PAD.encode(serde_json::to_vec(&elsewhere).unwrap())
        );
        assert_eq!(Grant::open(&forged, &[1; 32], "ana"), None, "another context");
        assert_eq!(Grant::open("nonsense", &[1; 32], "ana"), None);
    }

    #[test]
    fn a_grant_goes_on_with_the_uploads_of_its_owner_for_its_field_or_context() {
        let grant = Grant {
            field: "form:photos".into(),
            max_size: 1024,
            max_files: 2,
            max_total: None,
            types: Vec::new(),
            expires: 2_000_000_000,
            owner: Some("ana".into()),
            context: None,
        };
        let record = UploadRecord {
            id: super::super::UploadId::generate(),
            session: "laptop".into(),
            owner: Some("ana".into()),
            field: "form:photos".into(),
            context: None,
            name: "sea.png".into(),
            content_type: "image/png".into(),
            told_type: "image/png".into(),
            modified: 0,
            length: 10,
            offset: 0,
            max_size: 1024,
            types: Vec::new(),
            detected: None,
            typed: false,
            created: 0,
            touched: 0,
        };
        assert!(grant.goes_on_with(&record));
        let luis = UploadRecord {
            owner: Some("luis".into()),
            ..record.clone()
        };
        assert!(!grant.goes_on_with(&luis), "another owner's");
        let sessions = UploadRecord {
            owner: None,
            ..record.clone()
        };
        assert!(!grant.goes_on_with(&sessions), "a session's");
        let notes = UploadRecord {
            field: "form:notes".into(),
            ..record.clone()
        };
        assert!(!grant.goes_on_with(&notes), "another field's");
        let unnamed = Grant {
            owner: None,
            ..grant.clone()
        };
        assert!(!unnamed.goes_on_with(&sessions), "a grant of no owner");

        let trip = Grant {
            context: Some("trip".into()),
            ..grant
        };
        let in_trip = UploadRecord {
            context: Some("trip".into()),
            ..notes
        };
        assert!(trip.goes_on_with(&in_trip), "a field of its context");
        assert!(!trip.goes_on_with(&record), "outside its context");
    }
}
