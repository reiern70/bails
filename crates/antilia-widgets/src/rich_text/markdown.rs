//! The addresses of Markdown's links and images (#422): found as a renderer finds them, and those a link may not go
//! to, or an image may not load, taken out on the server.

use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use super::{CleaningReport, is_safe_url, is_site_url};

/// The longest scheme of an autolink, `<scheme:address>`.
const MOST_SCHEME: usize = 32;

/// The most bytes of an address read: one longer is taken out, as one whose scheme the reading may not have seen.
const MOST_SCANNED: usize = 2048;

/// How many times the length of the Markdown its addresses read may have together. Those of links and images apart have
/// it once; only one starting inside another, inside another, has more (#1675).
const MOST_READ: usize = 2;

/// What takes out of Markdown the addresses its links may not go to and its images may not load. It answers for what
/// it keeps; the HTML written in the Markdown is the renderer's, which shows it as text or leaves it out.
pub trait MarkdownSanitizer: Send + Sync {
    /// Cleans `markdown`, telling what it took away.
    fn clean(&self, markdown: &str) -> CleanedMarkdown;
}

impl<T: MarkdownSanitizer + ?Sized> MarkdownSanitizer for Arc<T> {
    fn clean(&self, markdown: &str) -> CleanedMarkdown {
        (**self).clean(markdown)
    }
}

impl<T: MarkdownSanitizer + ?Sized> MarkdownSanitizer for Box<T> {
    fn clean(&self, markdown: &str) -> CleanedMarkdown {
        (**self).clean(markdown)
    }
}

/// Markdown once cleaned, and what the cleaning took away: `<a>` for a link, `<img>` for an image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanedMarkdown {
    /// The Markdown, each address taken out written `#`.
    pub markdown: String,
    /// What the cleaning took away.
    pub report: CleaningReport,
}

/// The cleaning of Markdown's addresses: a link goes to a relative address, `http`, `https` or `mailto`; an image
/// loads from the site alone unless [other sites](Self::images_from_other_sites) are allowed. Each address is read
/// as a renderer reads it, its escapes and references to characters decoded; one that fails is written `#`, the
/// rest of the text left as it is. A definition of a reference, `[name]: address`, is held to the rule of images,
/// which may use it.
///
/// ```
/// use antilia_widgets::MarkdownPolicy;
///
/// let cleaned = MarkdownPolicy::new().clean("[Run](javascript&#58;steal()) and ![A dot](https://elsewhere.org/dot.png)");
/// assert_eq!(cleaned.markdown, "[Run](#) and ![A dot](#)");
/// assert_eq!(cleaned.report.names(), ["<a>", "<img>"]);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MarkdownPolicy {
    other_sites: bool,
}

impl MarkdownPolicy {
    /// The policy keeping images of the site alone.
    pub fn new() -> Self {
        Self::default()
    }

    /// Keeps images from other sites too, at addresses a link may go to.
    pub fn images_from_other_sites(mut self, allowed: bool) -> Self {
        self.other_sites = allowed;
        self
    }

    /// Cleans `markdown` by the policy.
    pub fn clean(&self, markdown: &str) -> CleanedMarkdown {
        let mut report = CleaningReport::default();
        let mut out = String::with_capacity(markdown.len());
        let mut copied = 0;
        for destination in destinations(markdown) {
            if destination.range.start < copied || self.keeps(&destination) {
                continue;
            }
            report.add_element(
                if destination.kind == Kind::Link || destination.kind == Kind::Autolink {
                    "a"
                } else {
                    "img"
                },
            );
            out.push_str(&markdown[copied..destination.range.start]);
            out.push('#');
            copied = destination.range.end;
        }
        out.push_str(&markdown[copied..]);
        CleanedMarkdown { markdown: out, report }
    }

    fn keeps(&self, destination: &Destination) -> bool {
        if destination.long {
            return false;
        }
        let address = destination.address.as_str();
        // a renderer may take the angle brackets of an address it reads as bare away
        let bracketed = address
            .strip_prefix('<')
            .map(|rest| rest.strip_suffix('>').unwrap_or(rest));
        [Some(address), bracketed]
            .into_iter()
            .flatten()
            .all(|address| match destination.kind {
                Kind::Link | Kind::Autolink => is_safe_url(address),
                Kind::Image | Kind::Definition if self.other_sites => is_safe_url(address),
                Kind::Image | Kind::Definition => is_site_url(address),
            })
    }
}

impl MarkdownSanitizer for MarkdownPolicy {
    fn clean(&self, markdown: &str) -> CleanedMarkdown {
        MarkdownPolicy::clean(self, markdown)
    }
}

impl fmt::Display for CleanedMarkdown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.markdown)
    }
}

/// What an address of Markdown belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// `[text](address)`.
    Link,
    /// `![text](address)`.
    Image,
    /// `[name]: address`, which a link or an image refers to.
    Definition,
    /// `<scheme:address>`.
    Autolink,
}

/// An address of Markdown.
#[derive(Debug)]
pub(super) struct Destination {
    /// Where it sits in the text, its angle brackets left out.
    range: Range<usize>,
    /// Whether it runs on past what was read of it.
    pub(super) long: bool,
    /// As a renderer reads it.
    pub(super) address: String,
    pub(super) kind: Kind,
}

/// The addresses of `markdown`, in the order they start, wherever a renderer may find one: in a code span too, and
/// those a renderer may end sooner, each start looked at whatever came before it. Once they read [`MOST_READ`] times the
/// text together, one inside the other, those after are not read, but told as [`long`](Destination::long).
pub(super) fn destinations(markdown: &str) -> Vec<Destination> {
    let bytes = markdown.as_bytes();
    let mut found = Vec::new();
    let mut brackets = Brackets::default();
    let mut left = bytes.len() * MOST_READ + MOST_SCANNED;
    for (at, &byte) in bytes.iter().enumerate() {
        let kind = match byte {
            b'[' => {
                brackets.open(at > 0 && bytes[at - 1] == b'!');
                continue;
            }
            b'\n'
                if bytes[at + 1..]
                    .iter()
                    .take_while(|&&next| next != b'\n')
                    .all(u8::is_ascii_whitespace) =>
            {
                brackets = Brackets::default();
                continue;
            }
            b']' => {
                let image = brackets.close(escaped(bytes, at), matches!(bytes.get(at + 1), Some(b'(' | b'[')));
                match bytes.get(at + 1) {
                    Some(b'(') if image => Kind::Image,
                    Some(b'(') => Kind::Link,
                    Some(b':') => Kind::Definition,
                    _ => continue,
                }
            }
            b'<' => {
                if let Some(range) = autolink(bytes, at + 1) {
                    found.push(destination(markdown, range, false, Kind::Autolink));
                }
                continue;
            }
            _ => continue,
        };
        if let Some((range, long)) = address(bytes, at + 2, left) {
            left = left.saturating_sub(range.len());
            found.push(destination(markdown, range, long, kind));
        }
    }
    found
}

/// The brackets of a paragraph, as far as they tell an image from a link. Any doubt makes an image, held to the
/// stricter rule: a `]` without its `[`, one within an image's text, or after an image's `[` a code span or an
/// escape may have closed.
#[derive(Default)]
struct Brackets {
    /// The `[` not closed yet, each whether a `!` comes before it.
    open: Vec<bool>,
    /// How many of them a `!` comes before.
    images: usize,
    /// Whether the `[` of an image was closed by a `]` that ended no image.
    doubt: bool,
}

impl Brackets {
    fn open(&mut self, image: bool) {
        self.open.push(image);
        self.images += usize::from(image);
    }

    /// Closes the last `[` by an unescaped `]`, answering whether it ends an image, or may.
    fn close(&mut self, escaped: bool, followed: bool) -> bool {
        let closed = if escaped { None } else { self.open.pop() };
        if closed == Some(true) {
            self.images -= 1;
            self.doubt |= !followed;
        }
        closed.is_none_or(|image| image) || self.images > 0 || self.doubt
    }
}

/// Whether the byte at `at` is escaped: an odd number of backslashes before it.
fn escaped(bytes: &[u8], at: usize) -> bool {
    bytes[..at].iter().rev().take_while(|&&byte| byte == b'\\').count() % 2 == 1
}

fn destination(markdown: &str, mut range: Range<usize>, long: bool, kind: Kind) -> Destination {
    while !markdown.is_char_boundary(range.end) {
        range.end -= 1;
    }
    Destination {
        address: decoded(&markdown[range.clone()]),
        range,
        long,
        kind,
    }
}

/// The address starting at `from`, past blanks and line breaks: within angle brackets, or up to a blank or a
/// parenthesis that closes none; and whether it runs on past [`MOST_SCANNED`] bytes, or `left` when fewer, where its reading stops.
fn address(bytes: &[u8], from: usize, left: usize) -> Option<(Range<usize>, bool)> {
    let start = from
        + bytes
            .get(from..)?
            .iter()
            .take_while(|byte| byte.is_ascii_whitespace())
            .count();
    // one byte at least, so that an address not read is told rather than missed
    let scanned = left.clamp(1, MOST_SCANNED);
    let most = bytes.len().min(start + scanned);
    if bytes.get(start) == Some(&b'<') {
        let mut at = start + 1;
        while at < most {
            match bytes[at] {
                b'\\' => at += 2,
                b'>' => return (at > start + 1).then_some((start + 1..at, false)),
                b'<' | b'\n' | b'\r' => break,
                _ => at += 1,
            }
        }
    }
    let mut depth = 0usize;
    let mut at = start;
    while at < most {
        match bytes[at] {
            b'\\' if bytes.get(at + 1).is_some_and(|next| *next > b' ' && *next != 0x7f) => at += 2,
            b'(' => {
                depth += 1;
                at += 1;
            }
            b')' if depth == 0 => break,
            b')' => {
                depth -= 1;
                at += 1;
            }
            byte if byte <= b' ' || byte == 0x7f => break,
            _ => at += 1,
        }
    }
    let long = at >= start + scanned;
    (at > start).then_some((start..at.min(most), long))
}

/// The address of an autolink whose scheme starts at `from`, after its `<`.
fn autolink(bytes: &[u8], from: usize) -> Option<Range<usize>> {
    let scheme = bytes
        .get(from..)?
        .iter()
        .take(MOST_SCHEME + 1)
        .take_while(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
        .count();
    if !(2..=MOST_SCHEME).contains(&scheme)
        || !bytes[from].is_ascii_alphabetic()
        || bytes.get(from + scheme) != Some(&b':')
    {
        return None;
    }
    let end = from
        + scheme
        + bytes[from + scheme..]
            .iter()
            .take_while(|&&byte| byte > b' ' && byte != 0x7f && byte != b'<' && byte != b'>')
            .count();
    (bytes.get(end) == Some(&b'>')).then_some(from..end)
}

/// `address` as a renderer reads it: its backslash escapes and its references to characters decoded.
fn decoded(address: &str) -> String {
    let mut out = String::with_capacity(address.len());
    let mut rest = address;
    while let Some(at) = rest.find(['\\', '&']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (text, used) = if let Some(after) = rest.strip_prefix('\\') {
            match after.chars().next() {
                Some(next) if next.is_ascii_punctuation() => (next.to_string(), 1 + next.len_utf8()),
                _ => ("\\".to_owned(), 1),
            }
        } else {
            reference(rest).unwrap_or_else(|| ("&".to_owned(), 1))
        };
        out.push_str(&text);
        rest = &rest[used..];
    }
    out.push_str(rest);
    out
}

/// The characters of the reference `text` starts with, `&#65;`, `&#x41;` or `&name;`, and its length.
fn reference(text: &str) -> Option<(String, usize)> {
    let end = text.bytes().skip(1).take(40).position(|byte| byte == b';')? + 1;
    let body = &text[1..end];
    let used = end + 1;
    if let Some(number) = body.strip_prefix('#') {
        let (digits, radix, most) = match number.strip_prefix(['x', 'X']) {
            Some(hex) => (hex, 16, 6),
            None => (number, 10, 7),
        };
        if digits.is_empty() || digits.len() > most || !digits.chars().all(|c| c.is_digit(radix)) {
            return None;
        }
        let code = u32::from_str_radix(digits, radix).ok()?;
        let character = char::from_u32(code).filter(|&c| c != '\0').unwrap_or('\u{fffd}');
        return Some((character.to_string(), used));
    }
    let named = body.len() <= 32
        && body.starts_with(|c: char| c.is_ascii_alphabetic())
        && body.chars().all(|c| c.is_ascii_alphanumeric());
    if !named {
        return None;
    }
    let &(first, second) = web_atoms::NAMED_ENTITIES.get(&text[1..used])?;
    let characters = [first, second]
        .into_iter()
        .filter(|&code| code != 0)
        .filter_map(char::from_u32)
        .collect();
    Some((characters, used))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addresses(markdown: &str) -> Vec<(Kind, String)> {
        destinations(markdown)
            .into_iter()
            .map(|found| (found.kind, found.address))
            .collect()
    }

    #[test]
    fn finds_links_images_definitions_and_autolinks() {
        assert_eq!(
            addresses("[a](/x) ![b](<y z.png> \"t\") [c]: d <https://e.org/>"),
            [
                (Kind::Link, "/x".to_owned()),
                (Kind::Image, "y z.png".to_owned()),
                (Kind::Definition, "d".to_owned()),
                (Kind::Autolink, "https://e.org/".to_owned())
            ]
        );
    }

    #[test]
    fn an_image_in_a_link_and_balanced_parentheses() {
        assert_eq!(
            addresses("[![i](/i.png)](/a_(b))"),
            [(Kind::Image, "/i.png".to_owned()), (Kind::Link, "/a_(b)".to_owned())]
        );
    }

    #[test]
    fn decodes_escapes_and_references() {
        assert_eq!(
            decoded(r"java\script&colon;x&#40;&#x29;\:&amp;&bogus;&"),
            r"java\script:x():&&bogus;&"
        );
    }

    #[test]
    fn writes_the_rest_as_it_was() {
        let text = "# Title\n\n[ok](https://a.org) [no](<javascript:x>) <vbscript:y> ![far](//b.org/c.png)";
        let cleaned = MarkdownPolicy::new().clean(text);
        assert_eq!(
            cleaned.markdown,
            "# Title\n\n[ok](https://a.org) [no](<#>) <#> ![far](#)"
        );
        assert_eq!(cleaned.report.names(), ["<a>", "<img>"]);
    }

    #[test]
    fn an_image_whose_brackets_a_code_span_or_an_escape_hides_is_an_image() {
        let far = "https://far.org/dot.png";
        for text in [
            format!("![a`[`b]({far})"),
            format!("![a\\[b]({far})"),
            format!("[x] [ ![a`]`]({far})"),
            format!("\\\\![a]({far})"),
            format!("a]({far})"),
        ] {
            let cleaned = MarkdownPolicy::new().clean(&text);
            assert_eq!(cleaned.report.names(), ["<img>"], "{text}");
        }
        let links = MarkdownPolicy::new().clean(&format!("![dot](/dot.png) and [far]({far})\n\n[far]({far})"));
        assert!(links.report.is_empty());
    }

    #[test]
    fn takes_out_what_starts_inside_another_address_and_one_too_long() {
        let cleaned = MarkdownPolicy::new().clean("[a](/x(](javascript:y)) [b](/x(](/z))");
        assert_eq!(cleaned.markdown, "[a](/x(](#)) [b](/x(](/z))");
        let long = format!("[a](https://a.org/{})", "b".repeat(MOST_SCANNED));
        let cleaned = MarkdownPolicy::new().clean(&long);
        assert!(cleaned.markdown.starts_with("[a](#"), "{}", &cleaned.markdown[..8]);
        assert_eq!(cleaned.report.names(), ["<a>"]);
    }

    #[test]
    fn reads_the_text_a_few_times_however_many_addresses_start_inside_others() {
        for piece in ["](", "](a", "](<", "](ab\\)", "]:x](", "](é"] {
            let text = piece.repeat(100_000 / piece.len());
            let read: usize = destinations(&text).iter().map(|found| found.address.len().max(1)).sum();
            // without the bound, up to a thousand times the text
            assert!(read < 4 * text.len() + MOST_SCANNED, "{piece}: {read}");
        }
    }

    #[test]
    fn takes_out_the_addresses_it_does_not_read() {
        let crossed = "](".repeat(20_000);
        for unsafe_address in ["javascript:x()", "<javascript:x()>", "é", "\\javascript:x()"] {
            let text = format!("{crossed}x\n\n[a]({unsafe_address}) ![b]({unsafe_address})\n\n[c]: {unsafe_address}");
            let cleaned = MarkdownPolicy::new().clean(&text);
            let kept: Vec<_> = destinations(&cleaned.markdown)
                .into_iter()
                .filter(|found| !found.long && !found.address.starts_with(['#', ']']))
                .collect();
            assert!(kept.is_empty(), "{unsafe_address}: {kept:?}");
            let end = &cleaned.markdown[cleaned.markdown.find("[a]").expect("the link")..];
            assert!(end.starts_with("[a](#") && end.contains("![b](#"), "{end}");
        }
        // addresses apart are all read, however many
        let apart = "[![i](/i.png)](https://a.org/(b)) ".repeat(20_000);
        assert_eq!(MarkdownPolicy::new().clean(&apart).markdown, apart);
    }

    #[test]
    fn reads_bracketed_addresses_both_ways() {
        // the address of a is no link, but `<script:x>` in it an autolink
        let cleaned = MarkdownPolicy::new().clean("[a](<java<script:x>) [b](<javascript:x\\>>)");
        assert!(cleaned.markdown.starts_with("[a](<java<#>)"), "{}", cleaned.markdown);
        assert_eq!(cleaned.report.elements().get("a"), Some(&2));
        assert!(cleaned.markdown.ends_with("[b](<#>)"), "{}", cleaned.markdown);
    }
}
