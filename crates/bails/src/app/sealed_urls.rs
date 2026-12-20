//! The URLs of pages sealed (#1145), with [`AppBuilder::seal_urls`](crate::AppBuilder::seal_urls), and of resources
//! (#1308), with [`AppBuilder::seal_resource_urls`](crate::AppBuilder::seal_resource_urls): the literal segments the
//! route begins with, then one segment, `~` and the rest of the path with the query, encrypted:
//! `/orders/~<sealed>` for `/orders/7?tab=lines`.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{ChaCha20Poly1305, KeyInit, Nonce};
use hmac::{Hmac, Mac};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

/// What the sealed segment of a path begins with.
pub(crate) const MARK: char = '~';

const NONCE_LEN: usize = 12;

/// What is sealed is padded to a multiple of it, so its length tells little of an id.
const PADDING: usize = 16;

/// The keys that seal the URLs, derived from the application's secrets.
pub(crate) struct UrlSeal(Vec<Keys>);

struct Keys {
    cipher: ChaCha20Poly1305,
    /// The HMAC the nonces are made with, fed its key.
    nonces: HmacSha256,
}

impl Keys {
    fn new(secret: &[u8; 32]) -> Self {
        let derived = |purpose: &[u8]| {
            let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
            mac.update(purpose);
            mac.finalize().into_bytes()
        };
        Self {
            cipher: ChaCha20Poly1305::new_from_slice(&derived(b"bails url key 1")).expect("the key has 32 bytes"),
            nonces: HmacSha256::new_from_slice(&derived(b"bails url nonce 1")).expect("HMAC takes keys of any length"),
        }
    }
}

impl UrlSeal {
    /// The first of `secrets` seals, and each opens.
    pub(crate) fn new(secrets: &[[u8; 32]]) -> Self {
        Self(secrets.iter().map(Keys::new).collect())
    }

    /// `plain`, which holds no NUL, sealed for `purpose`: the same text always, as its nonce is a keyed hash of both.
    pub(crate) fn seal(&self, purpose: &str, plain: &str) -> String {
        let keys = &self.0[0];
        let mut padded = plain.as_bytes().to_vec();
        padded.resize(plain.len().next_multiple_of(PADDING), 0);
        let mut mac = keys.nonces.clone();
        mac.update(&(purpose.len() as u64).to_be_bytes());
        mac.update(purpose.as_bytes());
        mac.update(&padded);
        let mut nonce = [0; NONCE_LEN];
        nonce.copy_from_slice(&mac.finalize().into_bytes()[..NONCE_LEN]);
        let sealed = keys
            .cipher
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: &padded,
                    aad: purpose.as_bytes(),
                },
            )
            .expect("encryption in memory does not fail");
        let mut blob = nonce.to_vec();
        blob.extend_from_slice(&sealed);
        URL_SAFE_NO_PAD.encode(blob)
    }

    /// What `sealed` seals for `purpose`; `None` when none of the secrets sealed it so.
    pub(crate) fn open(&self, purpose: &str, sealed: &str) -> Option<String> {
        let blob = URL_SAFE_NO_PAD.decode(sealed).ok()?;
        let (nonce, sealed) = blob.split_at_checked(NONCE_LEN)?;
        let nonce: [u8; NONCE_LEN] = nonce.try_into().ok()?;
        let mut plain = self.0.iter().find_map(|keys| {
            keys.cipher
                .decrypt(
                    &Nonce::from(nonce),
                    Payload {
                        msg: sealed,
                        aad: purpose.as_bytes(),
                    },
                )
                .ok()
        })?;
        while plain.last() == Some(&0) {
            plain.pop();
        }
        String::from_utf8(plain).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_sealed_opens_for_its_purpose_alone() {
        let seal = UrlSeal::new(&[[1; 32]]);
        for plain in ["", "/7", "/7?tab=lines&q=a%20b", &"/x".repeat(500)] {
            let sealed = seal.seal("/orders/{id}", plain);
            assert_eq!(seal.open("/orders/{id}", &sealed).as_deref(), Some(plain));
            assert_eq!(seal.open("/customers/{id}", &sealed), None);
            assert_eq!(UrlSeal::new(&[[2; 32]]).open("/orders/{id}", &sealed), None);
        }
    }

    #[test]
    fn the_same_text_seals_the_same_and_a_short_id_does_not_show_its_length() {
        let seal = UrlSeal::new(&[[1; 32]]);
        assert_eq!(seal.seal("/a", "/7"), seal.seal("/a", "/7"));
        assert_ne!(seal.seal("/a", "/7"), seal.seal("/a", "/8"));
        assert_eq!(seal.seal("/a", "/7").len(), seal.seal("/a", "/123456").len());
    }

    #[test]
    fn a_previous_secret_opens_and_the_first_seals() {
        let old = UrlSeal::new(&[[1; 32]]).seal("/a", "/7");
        let rotated = UrlSeal::new(&[[2; 32], [1; 32]]);
        assert_eq!(rotated.open("/a", &old).as_deref(), Some("/7"));
        assert_eq!(rotated.seal("/a", "/7"), UrlSeal::new(&[[2; 32]]).seal("/a", "/7"));
    }

    #[test]
    fn a_changed_text_does_not_open() {
        let seal = UrlSeal::new(&[[1; 32]]);
        let sealed = seal.seal("/a", "/7");
        for at in 0..sealed.len() {
            let mut changed = sealed.clone().into_bytes();
            changed[at] = if changed[at] == b'A' { b'B' } else { b'A' };
            assert_eq!(seal.open("/a", std::str::from_utf8(&changed).unwrap()), None, "{at}");
        }
        for bad in ["", "A", "7", "%7E", &sealed[..20]] {
            assert_eq!(seal.open("/a", bad), None, "{bad}");
        }
    }
}
