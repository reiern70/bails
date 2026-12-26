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
/// as the renderers of CommonMark and of GitHub's Markdown read it, its escapes and references to characters decoded;
/// where they differ, it holds as each reads it. One that fails is written `#`, the rest of the text left as it is. A
/// definition of a reference, `[name]: address`, is held to the rule of images, which may use it. The links of other
/// extensions, such as `[[address]]`, are not looked for.
///
/// Render the Markdown without the HTML written in it, and, when others see it, clean the HTML the renderer gives with
/// [`RichTextPolicy`](super::RichTextPolicy) too, which looks at each address the browser gets.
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
        // whether what is written so far ends in a `<` and what an autolink may have after it
        let mut in_autolink = false;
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
            let before = &markdown[copied..destination.range.start];
            let run = before.rfind(|c: char| c.is_ascii_whitespace() || matches!(c, '<' | '>'));
            if let Some(end) = run {
                in_autolink = before[end..].starts_with('<');
            }
            out.push_str(before);
            out.push('#');
            // the address may have been what kept the `>` after it from ending an autolink
            if in_autolink && !before.ends_with('<') {
                out.push(' ');
                in_autolink = false;
            }
            copied = destination.range.end;
        }
        out.push_str(&markdown[copied..]);
        CleanedMarkdown { markdown: out, report }
    }

    fn keeps(&self, destination: &Destination) -> bool {
        if destination.long {
            return false;
        }
        // a renderer may take the angle brackets of an address it reads as bare away
        let bracketed = |address: &'_ str| {
            address
                .strip_prefix('<')
                .map(|rest| rest.strip_suffix('>').unwrap_or(rest).to_owned())
        };
        [Some(&destination.address), destination.references_first.as_ref()]
            .into_iter()
            .flatten()
            .flat_map(|address| [Some(address.clone()), bracketed(address)])
            .flatten()
            .all(|address| match destination.kind {
                Kind::Link | Kind::Autolink => is_safe_url(&address),
                Kind::Image | Kind::Definition if self.other_sites => is_safe_url(&address),
                Kind::Image | Kind::Definition => is_site_url(&address),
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
    /// As one reads it that decodes the references to characters before the escapes, when that differs.
    references_first: Option<String>,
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
            // a blank line for every renderer: of blanks and tabs alone
            b'\n'
                if bytes[at + 1..]
                    .iter()
                    .take_while(|&&next| next != b'\n')
                    .all(|next| matches!(next, b' ' | b'\t' | b'\r')) =>
            {
                brackets = Brackets::default();
                continue;
            }
            b']' => {
                let image = brackets.close(escaped(bytes, at), bytes.get(at + 1).copied());
                match bytes.get(at + 1) {
                    Some(b'(') if image => Kind::Image,
                    Some(b'(') => Kind::Link,
                    Some(b':') => Kind::Definition,
                    _ => continue,
                }
            }
            b'`' | b'$' | b'>' => {
                brackets.hide(byte);
                continue;
            }
            b'<' => {
                brackets.hide(byte);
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
/// stricter rule: a `]` without its `[`, one within an image's text, or after an image's `[` that a `]` may have
/// closed which a renderer does not see, as it is escaped or within a code span, a formula, a tag, or the address or
/// title of a link.
#[derive(Default)]
struct Brackets {
    /// The `[` not closed yet, each whether a `!` comes before it.
    open: Vec<bool>,
    /// How many of them a `!` comes before.
    images: usize,
    /// Whether something that may hide brackets started in the text of an image.
    hiding: bool,
    /// Whether the `[` of an image was closed after that, so that the end of what hides makes a doubt.
    unsure: bool,
    /// Whether a renderer may see the `[` of an image still open that was closed here.
    doubt: bool,
}

impl Brackets {
    fn open(&mut self, image: bool) {
        self.open.push(image);
        self.images += usize::from(image);
    }

    /// Notes `byte`, which may start or end what hides brackets: a code span, a formula or a tag.
    fn hide(&mut self, byte: u8) {
        self.doubt |= self.unsure && byte != b'<';
        self.hiding |= self.images > 0 && byte != b'>';
    }

    /// Closes the last `[` by an unescaped `]`, answering whether it ends an image, or may; `next` comes after it.
    fn close(&mut self, escaped: bool, next: Option<u8>) -> bool {
        let closed = if escaped { None } else { self.open.pop() };
        if closed == Some(true) {
            self.images -= 1;
            self.doubt |= !matches!(next, Some(b'(' | b'['));
            self.unsure |= self.hiding;
        }
        // Within the text of an image, what is hidden may have closed the `[` of another than here; and an address and
        // its title hide brackets, and take them along when the address is taken out.
        self.doubt |= self.images > 0 && (self.hiding || matches!(next, Some(b'(' | b':')));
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
    let written = &markdown[range.clone()];
    let address = decoded(written, true, true);
    let references_first = decoded(&decoded(written, false, true), true, false);
    Destination {
        references_first: (references_first != address).then_some(references_first),
        address,
        range,
        long,
        kind,
    }
}

/// The address starting at `from`, past blanks, line breaks and the marks of a quote that goes on after them: within
/// angle brackets, or up to a blank or a parenthesis that closes none; and whether it runs on past [`MOST_SCANNED`]
/// bytes, or `left` when fewer, where its reading stops.
fn address(bytes: &[u8], from: usize, left: usize) -> Option<(Range<usize>, bool)> {
    let mut quoted = false;
    let start = from
        + bytes
            .get(from..)?
            .iter()
            .take_while(|&&byte| {
                quoted |= matches!(byte, b'\n' | b'\r');
                matches!(byte, b'\t'..=b'\r' | b' ') || quoted && byte == b'>'
            })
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
            .take_while(|&&byte| !matches!(byte, b'\t'..=b'\r' | b' ' | b'<' | b'>'))
            .count();
    (bytes.get(end) == Some(&b'>')).then_some(from..end)
}

/// `address` with its backslash escapes decoded when `escapes`, and its references to characters when `references`.
fn decoded(address: &str, escapes: bool, references: bool) -> String {
    let mut out = String::with_capacity(address.len());
    let mut rest = address;
    while let Some(at) = rest.find(|c| escapes && c == '\\' || references && c == '&') {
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
            decoded(r"java\script&colon;x&#40;&#x29;\:&amp;&bogus;&", true, true),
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
    fn reads_the_address_of_a_link_as_each_renderer_does() {
        for (text, cleaned) in [
            // a quote goes on after the line break
            ("> [x](\n> javascript:y)", "> [x](\n> #)"),
            ("> > [x](\r\n> >javascript:y)", "> > [x](\r\n> >#)"),
            ("> [x]\n>\n> [x]:\n> javascript:y", "> [x]\n>\n> [x]:\n> #"),
            // a vertical tab is a blank, and an autolink takes a delete character, and a null, which one replaces first
            ("[x](\u{b}javascript:y)", "[x](\u{b}#)"),
            ("<javascript:y//\0>", "<#>"),
            ("<javascript:y//\u{7f}>", "<#>"),
            // the reference decoded before the escape
            (r"[x](javascript\&#58;y)", "[x](#)"),
            (r"[x](<javascript\&colon;y>)", "[x](<#>)"),
            (r"![x](/\&#47;far.org/dot.png)", "![x](#)"),
        ] {
            assert_eq!(MarkdownPolicy::new().clean(text).markdown, cleaned, "{text}");
        }
        // the address taken out was what kept the autolink from its end
        let cleaned = MarkdownPolicy::new().clean("<javascript:y](javascript:<b>)>");
        assert_eq!(cleaned.markdown, "<javascript:y](# )>");
        for text in ["> [x](\n> /y)", "[x](https://a.org/?b=1&c=2\\&d)", "a > b [x](/y)"] {
            assert!(MarkdownPolicy::new().clean(text).report.is_empty(), "{text}");
        }
    }

    #[test]
    fn an_image_whose_bracket_seems_closed_where_a_renderer_sees_none_is_an_image() {
        for text in [
            "![``][``](FAR)",
            "![`](`x`[`](FAR)",
            "![$][$](FAR)",
            "![a <b c=\"][\">](FAR)",
            "![a [x](/u \"][\") b](FAR)",
            "![a [x](][) b](FAR)",
            "![a [b `]` c](/l \"[\") d](FAR)",
            "![a\n\u{c}\n`][`](FAR)",
            "[![[a]: /x](/y[z] ](FAR)",
            "![a\\](/x][z) b](FAR)",
        ] {
            let text = text.replace("FAR", "https://far.org/dot.png");
            let cleaned = MarkdownPolicy::new().clean(&text);
            assert_eq!(cleaned.report.names(), ["<img>"], "{text}");
        }
        for text in [
            "![the `dot`](/dot.png) and [far](https://far.org)",
            "`code` ![dot](/dot.png) `code` <b> [far](https://far.org)",
            "[![dot](/dot.png)](https://far.org) `code` [far](https://far.org)",
        ] {
            assert!(MarkdownPolicy::new().clean(text).report.is_empty(), "{text}");
        }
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
