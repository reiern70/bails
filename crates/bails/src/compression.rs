//! The compression of Ajax answers (#768): gzip or brotli, as the request's `Accept-Encoding` takes them, above a size.
//!
//! Off unless the application turns it on with [`AppBuilder::compression`](crate::AppBuilder::compression), a page
//! with [`AppBuilder::compression_of`](crate::AppBuilder::compression_of), or a handler for its answer with
//! [`EventContext::compression`](crate::EventContext::compression); the nearest says. Compression and secrets that stay
//! the same across answers next to input the answer reflects leak the secrets by the answers' lengths (BREACH): Bails'
//! own, the request token and the links' keys, are masked anew in every answer (#210), but what the application writes
//! of its own is not, so it decides.
//!
//! An answer Bails compressed has its `Content-Encoding`, which the compression of tower-http, actix-web and Salvo
//! leave alone; Poem's `Compression` middleware compresses it again, so with Poem use one or the other (#773).

use std::io::Write;

use http::header::{ACCEPT_ENCODING, CONTENT_ENCODING, VARY};
use http::{HeaderMap, HeaderValue};

/// How Ajax answers are compressed, if at all: the algorithms and the size from which an answer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Compression {
    gzip: bool,
    brotli: bool,
    threshold: usize,
    level: Level,
}

/// How hard an answer is compressed: smaller answers for more of the server's time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    /// Gzip 1, brotli 1: a 2.6 MB grid in 4 ms to 150 KB with brotli, the default.
    #[default]
    Fast,
    /// Gzip 6, brotli 4: the same in 13 ms to 126 KB.
    Balanced,
    /// Gzip 9, brotli 6: the same in 24 ms to 115 KB.
    Small,
}

impl Level {
    fn gzip(self) -> u32 {
        match self {
            Self::Fast => 1,
            Self::Balanced => 6,
            Self::Small => 9,
        }
    }

    fn brotli(self) -> u32 {
        match self {
            Self::Fast => 1,
            Self::Balanced => 4,
            Self::Small => 6,
        }
    }
}

/// The bytes of JSON below which an answer is not compressed by default: smaller ones barely shrink.
pub const DEFAULT_THRESHOLD: usize = 1024;

/// The brotli window, 2^22 bytes.
const BROTLI_WINDOW: u32 = 22;

impl Compression {
    /// No compression, the default.
    pub const fn off() -> Self {
        Self {
            gzip: false,
            brotli: false,
            threshold: DEFAULT_THRESHOLD,
            level: Level::Fast,
        }
    }

    /// Brotli or gzip, as the browser takes them, brotli first, for answers of [`DEFAULT_THRESHOLD`] bytes and more, at
    /// the [`Fast`](Level::Fast) level.
    pub const fn on() -> Self {
        Self {
            gzip: true,
            brotli: true,
            threshold: DEFAULT_THRESHOLD,
            level: Level::Fast,
        }
    }

    /// The same, with gzip or without.
    pub const fn gzip(mut self, on: bool) -> Self {
        self.gzip = on;
        self
    }

    /// The same, with brotli or without.
    pub const fn brotli(mut self, on: bool) -> Self {
        self.brotli = on;
        self
    }

    /// The same, compressing answers of `bytes` and more.
    pub const fn threshold(mut self, bytes: usize) -> Self {
        self.threshold = bytes;
        self
    }

    /// The same, compressing as hard as `level` says.
    pub const fn level(mut self, level: Level) -> Self {
        self.level = level;
        self
    }

    /// Whether no answer is compressed.
    pub const fn is_off(&self) -> bool {
        !self.gzip && !self.brotli
    }

    /// The coding to compress an answer of `len` bytes with, for a request with `headers`: none when off, below the
    /// threshold, or when the request takes none of the algorithms.
    pub(crate) fn coding(&self, headers: &HeaderMap, len: usize) -> Option<Coding> {
        if self.is_off() || len < self.threshold {
            return None;
        }
        let (mut brotli, mut gzip, mut any) = (None, None, None);
        for value in headers.get_all(ACCEPT_ENCODING) {
            let Ok(value) = value.to_str() else { continue };
            for item in value.split(',') {
                let mut parts = item.split(';');
                let name = parts.next().unwrap_or_default().trim();
                let quality = parts
                    .filter_map(|param| param.trim().strip_prefix("q="))
                    .next()
                    .map_or(Some(1.0), |q| {
                        q.trim().parse::<f32>().ok().filter(|q| (0.0..=1.0).contains(q))
                    });
                let Some(quality) = quality else { continue };
                let slot = if name.eq_ignore_ascii_case("br") {
                    &mut brotli
                } else if name.eq_ignore_ascii_case("gzip") || name.eq_ignore_ascii_case("x-gzip") {
                    &mut gzip
                } else if name == "*" {
                    &mut any
                } else {
                    continue;
                };
                *slot = Some(slot.map_or(quality, |was: f32| was.max(quality)));
            }
        }
        let brotli = brotli.or(any).filter(|_| self.brotli).unwrap_or(0.0);
        let gzip = gzip.or(any).filter(|_| self.gzip).unwrap_or(0.0);
        if brotli > 0.0 && brotli >= gzip {
            Some(Coding::Brotli)
        } else if gzip > 0.0 {
            Some(Coding::Gzip)
        } else {
            None
        }
    }

    /// `body` compressed as `headers` take it, with the headers the answer gets: `Vary` whenever compression is on,
    /// and `Content-Encoding` when the body is compressed, which it is only when that makes it smaller.
    pub(crate) fn apply(&self, request: &HeaderMap, answer: &mut HeaderMap, body: Vec<u8>) -> Vec<u8> {
        if self.is_off() {
            return body;
        }
        answer.append(VARY, HeaderValue::from_static("accept-encoding"));
        let Some(coding) = self.coding(request, body.len()) else {
            return body;
        };
        match coding.compress(&body, self.level) {
            Some(compressed) if compressed.len() < body.len() => {
                answer.insert(CONTENT_ENCODING, HeaderValue::from_static(coding.name()));
                compressed
            }
            _ => body,
        }
    }
}

impl Default for Compression {
    fn default() -> Self {
        Self::off()
    }
}

/// A compression an answer goes with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Coding {
    Gzip,
    Brotli,
}

impl Coding {
    /// The name `Content-Encoding` gives it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Gzip => "gzip",
            Self::Brotli => "br",
        }
    }

    fn compress(self, body: &[u8], level: Level) -> Option<Vec<u8>> {
        let out = Vec::with_capacity(body.len() / 4);
        match self {
            Self::Gzip => {
                let mut encoder = flate2::write::GzEncoder::new(out, flate2::Compression::new(level.gzip()));
                encoder.write_all(body).ok()?;
                encoder.finish().ok()
            }
            Self::Brotli => {
                let mut encoder = brotli::CompressorWriter::new(out, 4096, level.brotli(), BROTLI_WINDOW);
                encoder.write_all(body).ok()?;
                encoder.flush().ok()?;
                Some(encoder.into_inner())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    fn asking(accept: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT_ENCODING, HeaderValue::from_str(accept).unwrap());
        headers
    }

    #[test]
    fn the_browser_s_choice_is_followed_brotli_first() {
        let on = Compression::on();
        assert_eq!(
            on.coding(&asking("gzip, deflate, br, zstd"), 2000),
            Some(Coding::Brotli)
        );
        assert_eq!(on.coding(&asking("gzip"), 2000), Some(Coding::Gzip));
        assert_eq!(on.coding(&asking("br;q=0.5, gzip"), 2000), Some(Coding::Gzip));
        assert_eq!(on.coding(&asking("br;q=0, gzip;q=0"), 2000), None);
        assert_eq!(on.coding(&asking("*"), 2000), Some(Coding::Brotli));
        assert_eq!(on.coding(&asking("*;q=0, gzip"), 2000), Some(Coding::Gzip));
        assert_eq!(on.coding(&asking("identity, deflate"), 2000), None);
        assert_eq!(on.coding(&asking("br;q=2"), 2000), None);
        assert_eq!(on.coding(&HeaderMap::new(), 2000), None);
    }

    #[test]
    fn the_application_chooses_the_algorithms_and_the_threshold() {
        let both = asking("gzip, br");
        assert_eq!(Compression::off().coding(&both, 1 << 20), None);
        assert_eq!(Compression::on().coding(&both, DEFAULT_THRESHOLD - 1), None);
        assert_eq!(Compression::on().brotli(false).coding(&both, 2000), Some(Coding::Gzip));
        assert_eq!(Compression::on().gzip(false).coding(&asking("gzip"), 2000), None);
        assert_eq!(Compression::on().threshold(10).coding(&both, 10), Some(Coding::Brotli));
    }

    #[test]
    fn a_compressed_body_reads_back_and_says_how_it_was_compressed() {
        let json = br#"{"v":1,"updates":[{"html":"<tr><td>row</td></tr>"}]}"#.repeat(100);
        for (accept, name) in [("gzip", "gzip"), ("br", "br")] {
            let mut headers = HeaderMap::new();
            let body = Compression::on().apply(&asking(accept), &mut headers, json.clone());
            assert_eq!(headers[CONTENT_ENCODING], name);
            assert_eq!(headers[VARY], "accept-encoding");
            assert!(body.len() < json.len() / 10, "{}", body.len());
            let mut read = Vec::new();
            match name {
                "gzip" => flate2::read::GzDecoder::new(&body[..]).read_to_end(&mut read).unwrap(),
                _ => brotli::Decompressor::new(&body[..], 4096)
                    .read_to_end(&mut read)
                    .unwrap(),
            };
            assert_eq!(read, json);
        }
    }

    #[test]
    fn a_harder_level_makes_a_smaller_answer() {
        let json: Vec<u8> = (0..2000)
            .flat_map(|row| format!("<tr><td>{}</td></tr>", row * 7919 % 10007).into_bytes())
            .collect();
        for coding in [Coding::Gzip, Coding::Brotli] {
            let fast = coding.compress(&json, Level::Fast).unwrap().len();
            let small = coding.compress(&json, Level::Small).unwrap().len();
            assert!(small < fast, "{coding:?}: {small} of {fast}");
        }
    }

    #[test]
    fn an_answer_left_plain_says_nothing_of_compression_but_vary() {
        let small = b"{\"v\":1}".to_vec();
        let mut headers = HeaderMap::new();
        assert_eq!(
            Compression::on().apply(&asking("gzip"), &mut headers, small.clone()),
            small
        );
        assert!(!headers.contains_key(CONTENT_ENCODING));
        assert_eq!(headers[VARY], "accept-encoding");

        let mut headers = HeaderMap::new();
        assert_eq!(
            Compression::off().apply(&asking("gzip"), &mut headers, small.clone()),
            small
        );
        assert!(headers.is_empty());
    }
}
