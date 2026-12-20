//! The URLs and email addresses in a text, written as links (#1135), for a [`Label`](crate::Label).

use crate::HtmlWriter;
use crate::head::check_attribute_url;

/// The longest URL made a link, in bytes: a longer one stays text.
const MAX_URL: usize = 2_000;

/// The longest name before the `@` of an email address, and the longest domain after it, in bytes (RFC 5321).
const MAX_LOCAL: usize = 64;
const MAX_DOMAIN: usize = 253;

/// A link found in a text: where it starts and ends, and whether it is an email address.
#[derive(Debug, PartialEq, Eq)]
struct Found {
    start: usize,
    end: usize,
    email: bool,
}

/// Writes `text` escaped, its `http` and `https` URLs and its email addresses as links.
pub(crate) fn write(out: &mut HtmlWriter, text: &str) {
    let mut written = 0;
    while let Some(found) = next(text, written) {
        out.text(&text[written..found.start]);
        let shown = &text[found.start..found.end];
        out.markup("<a");
        if found.email {
            out.attribute("href", &format!("mailto:{shown}"));
        } else {
            out.attribute("href", shown);
            out.markup(" rel=\"nofollow noopener noreferrer\"");
        }
        out.markup(">");
        out.text(shown);
        out.markup("</a>");
        written = found.end;
    }
    out.text(&text[written..]);
}

/// The first link of `text` that starts at `from` or after it.
fn next(text: &str, from: usize) -> Option<Found> {
    let bytes = text.as_bytes();
    (from..bytes.len()).find_map(|at| match bytes[at] {
        b':' => url_at(text, from, at),
        b'@' => email_at(text, from, at),
        _ => None,
    })
}

/// The URL whose scheme ends at the `:` at `colon`.
fn url_at(text: &str, from: usize, colon: usize) -> Option<Found> {
    let before = &text.as_bytes()[from..colon];
    let scheme = ["https", "http"].into_iter().find(|scheme| {
        before
            .len()
            .checked_sub(scheme.len())
            .is_some_and(|start| before[start..].eq_ignore_ascii_case(scheme.as_bytes()))
    })?;
    let start = colon - scheme.len();
    if text[from..start].chars().next_back().is_some_and(char::is_alphanumeric) || !text[colon..].starts_with("://") {
        return None;
    }
    let long = text[start..]
        .char_indices()
        .find(|(at, c)| *at > MAX_URL || ends_url(*c))
        .map_or(text.len(), |(at, _)| start + at);
    if long - start > MAX_URL {
        return None;
    }
    let end = start + without_punctuation(&text[start..long]).len();
    let url = &text[start..end];
    let host = url.get(scheme.len() + 3..)?;
    (host.starts_with(|c: char| c.is_alphanumeric() || c == '[') && check_attribute_url(url, false).is_ok()).then_some(
        Found {
            start,
            end,
            email: false,
        },
    )
}

/// Whether `c` ends a URL in a text: white space, what delimits one, and what is not seen, as a mark that turns the text
/// around.
fn ends_url(c: char) -> bool {
    c.is_whitespace()
        || c.is_control()
        || matches!(c, '<' | '>' | '"' | '\\' | '`' | '«' | '»' | '“' | '”' | '„')
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// `url` without the punctuation of the sentence at its end, and without a closing bracket it does not open.
fn without_punctuation(url: &str) -> &str {
    let count = |bracket: char| url.matches(bracket).count();
    let mut round = count(')').saturating_sub(count('('));
    let mut square = count(']').saturating_sub(count('['));
    let mut curly = count('}').saturating_sub(count('{'));
    let mut end = url.len();
    while let Some(last) = url[..end].chars().next_back() {
        let unopened = match last {
            ')' => &mut round,
            ']' => &mut square,
            '}' => &mut curly,
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '’' | '…' | '*' | '_' | '|' => {
                end -= last.len_utf8();
                continue;
            }
            _ => break,
        };
        if *unopened == 0 {
            break;
        }
        *unopened -= 1;
        end -= 1;
    }
    &url[..end]
}

/// The email address around the `@` at `at`: an ASCII name and a domain with a dot.
fn email_at(text: &str, from: usize, at: usize) -> Option<Found> {
    let bytes = text.as_bytes();
    let named = |byte: &u8| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'+' | b'-');
    let length = bytes[from..at]
        .iter()
        .rev()
        .take(MAX_LOCAL + 1)
        .take_while(|byte| named(byte))
        .count();
    let name = text.get(at - length..at)?;
    let name = name.trim_start_matches(['.', '-', '+']);
    let start = at - name.len();
    if length > MAX_LOCAL
        || name.is_empty()
        || name.ends_with('.')
        || name.contains("..")
        || text[from..start].chars().next_back().is_some_and(char::is_alphanumeric)
    {
        return None;
    }
    let length = bytes[at + 1..]
        .iter()
        .take(MAX_DOMAIN + 1)
        .take_while(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
        .count();
    let domain = text[at + 1..at + 1 + length].trim_end_matches(['.', '-']);
    let end = at + 1 + domain.len();
    let labels: Vec<&str> = domain.split('.').collect();
    let whole = labels
        .iter()
        .all(|label| !label.is_empty() && !label.starts_with('-') && !label.ends_with('-'));
    let top = labels
        .last()
        .is_some_and(|top| top.len() > 1 && top.starts_with(|c: char| c.is_ascii_alphabetic()));
    let cut = text[end..].starts_with(|c: char| c.is_alphanumeric() || c == '@');
    (length <= MAX_DOMAIN && labels.len() > 1 && whole && top && !cut).then_some(Found {
        start,
        end,
        email: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The links of `text`, as they show.
    fn links(text: &str) -> Vec<&str> {
        let mut links = Vec::new();
        let mut from = 0;
        while let Some(found) = next(text, from) {
            links.push(&text[found.start..found.end]);
            from = found.end;
        }
        links
    }

    fn written(text: &str) -> String {
        let mut out = HtmlWriter::new();
        write(&mut out, text);
        out.into_string()
    }

    #[test]
    fn urls_and_addresses_are_found_without_the_punctuation_around_them() {
        for (text, found) in [
            ("see https://example.com.", vec!["https://example.com"]),
            ("(HTTP://example.com/a_(b)), ok?", vec!["HTTP://example.com/a_(b)"]),
            (
                "[https://a.example/x?y=1&z=2#t]!",
                vec!["https://a.example/x?y=1&z=2#t"],
            ),
            (
                "http://[::1]:8080/ and http://localhost:3000",
                vec!["http://[::1]:8080/", "http://localhost:3000"],
            ),
            ("«https://es.example/año»", vec!["https://es.example/año"]),
            (
                "ana@example.com, <luis.p+x@mail.example.org>",
                vec!["ana@example.com", "luis.p+x@mail.example.org"],
            ),
            (
                "https://a.example/?to=b@c.example d@e.example",
                vec!["https://a.example/?to=b@c.example", "d@e.example"],
            ),
            ("...ana@example.com...", vec!["ana@example.com"]),
        ] {
            assert_eq!(links(text), found, "{text}");
        }
    }

    #[test]
    fn what_is_no_web_url_nor_address_stays_text() {
        for text in [
            "",
            "javascript:alert(1) data:text/html,x ftp://example.com file:///etc",
            "xhttp://example.com",
            "http:// http://. https:/a.example http:a.example",
            "https://user:secret@localhost",
            "@example.com ana@ ana@localhost ana@example.c ana@-a.example ana@a..example",
            "ñana@example.com",
        ] {
            assert_eq!(links(text), Vec::<&str>::new(), "{text}");
        }
        let long = format!("https://example.com/{}", "a".repeat(MAX_URL));
        assert!(links(&long).is_empty());
    }

    #[test]
    fn a_link_is_escaped_and_keeps_the_marks_that_turn_text_around_out() {
        assert_eq!(
            written("<b>https://a.example/?a=1&b='2'</b>"),
            "&lt;b&gt;<a href=\"https://a.example/?a=1&amp;b=&#39;2\" rel=\"nofollow noopener noreferrer\">\
             https://a.example/?a=1&amp;b=&#39;2</a>&#39;&lt;/b&gt;"
        );
        assert_eq!(
            written("ana@example.com"),
            "<a href=\"mailto:ana@example.com\">ana@example.com</a>"
        );
        assert_eq!(links("https://a.example/\u{202e}moc"), ["https://a.example/"]);
        assert_eq!(written("a & b"), "a &amp; b");
    }

    #[test]
    fn a_long_text_of_almost_links_is_read_once() {
        let text = "a@a@".repeat(5_000) + &"http://".repeat(5_000);
        let start = std::time::Instant::now();
        links(&text);
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    }
}
