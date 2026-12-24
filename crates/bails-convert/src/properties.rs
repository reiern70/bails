//! Reads `.properties` files, as Java does, and those in XML: each text with the place of each of its characters.

use crate::Note;

/// A line and a column, from 1.
pub type Place = (usize, usize);

/// A text, each character with its place in the file.
pub type Chars = Vec<(char, Place)>;

/// What a file holds, in its order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// A line of a comment, without its mark.
    Comment(String),
    /// One or more empty lines.
    Blank,
    /// A key and its text.
    Entry(Entry),
}

/// A key and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The key.
    pub key: String,
    /// Where it is.
    pub place: Place,
    /// Its text.
    pub text: Chars,
}

/// The characters of a file: `bytes` in UTF-8, else in ISO-8859-1 where that is allowed.
///
/// # Errors
///
/// Why they cannot be read.
pub fn decode(bytes: Vec<u8>, latin: bool) -> Result<String, String> {
    match String::from_utf8(bytes) {
        Ok(text) => Ok(text.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(text)),
        Err(e) if latin => Ok(e.into_bytes().into_iter().map(char::from).collect()),
        Err(_) => Err("it is not UTF-8: convert it first".to_owned()),
    }
}

/// Whether the declaration of the XML `bytes` says that they are in ISO-8859-1.
pub fn says_latin(bytes: &[u8]) -> bool {
    let start = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).to_ascii_lowercase();
    let declaration = start.split("?>").next().unwrap_or_default();
    declaration.starts_with("<?xml") && declaration.contains("iso-8859-1")
}

/// `source` with the place of each character, and one `\n` at the end of each line.
fn placed(source: &str) -> Chars {
    let mut chars = Vec::with_capacity(source.len());
    let (mut line, mut column) = (1, 1);
    let mut rest = source.chars().peekable();
    while let Some(c) = rest.next() {
        if c == '\r' {
            rest.next_if_eq(&'\n');
        }
        if c == '\r' || c == '\n' {
            chars.push(('\n', (line, column)));
            (line, column) = (line + 1, 1);
        } else {
            chars.push((c, (line, column)));
            column += 1;
        }
    }
    chars
}

fn note((line, column): Place, message: impl Into<String>) -> Note {
    Note {
        line,
        column,
        message: message.into(),
    }
}

/// The white space of a `.properties` file within a line.
fn is_white(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\u{c}')
}

/// Reads a `.properties` file.
///
/// # Errors
///
/// A `\u` without its four digits, where Java stops too.
pub fn read(source: &str) -> Result<Vec<Item>, Note> {
    let chars = placed(source);
    let mut items = Vec::new();
    let mut lines = chars.split(|(c, _)| *c == '\n');
    while let Some(line) = lines.next() {
        let mut line = trim_start(line);
        let Some(&(first, place)) = line.first() else {
            blank(&mut items);
            continue;
        };
        if matches!(first, '#' | '!') {
            let text = line.iter().skip_while(|(c, _)| *c == first);
            let text: Chars = text.copied().collect();
            // A comment need not hold escapes, and Java reads none in it.
            let text = unescaped(&text).unwrap_or(text);
            items.push(Item::Comment(comment(text.iter().map(|(c, _)| *c))));
            continue;
        }
        let mut whole = Vec::new();
        loop {
            let slashes = line.iter().rev().take_while(|(c, _)| *c == '\\').count();
            if slashes % 2 == 0 {
                whole.extend_from_slice(line);
                break;
            }
            whole.extend_from_slice(&line[..line.len() - 1]);
            let Some(next) = lines.next() else { break };
            line = trim_start(next);
        }
        items.push(Item::Entry(entry(&whole, place)?));
    }
    Ok(tidy(items))
}

fn trim_start(line: &[(char, Place)]) -> &[(char, Place)] {
    let white = line.iter().take_while(|(c, _)| is_white(*c)).count();
    &line[white..]
}

fn blank(items: &mut Vec<Item>) {
    if !matches!(items.last(), None | Some(Item::Blank)) {
        items.push(Item::Blank);
    }
}

/// `items` without an empty line at their end.
fn tidy(mut items: Vec<Item>) -> Vec<Item> {
    if items.last() == Some(&Item::Blank) {
        items.pop();
    }
    items
}

/// A line of a comment: without the space after its mark, those at its end, and control characters.
fn comment(text: impl Iterator<Item = char>) -> String {
    let text: String = text.map(|c| if c.is_control() { ' ' } else { c }).collect();
    text.strip_prefix(' ').unwrap_or(&text).trim_end().to_owned()
}

/// The key and the text of the whole line `line`, which starts at `place`.
fn entry(line: &[(char, Place)], place: Place) -> Result<Entry, Note> {
    let mut escaped = false;
    let end = line.iter().position(|(c, _)| {
        let ends = !escaped && (is_white(*c) || matches!(c, '=' | ':'));
        escaped = !escaped && *c == '\\';
        ends
    });
    let (key, rest) = line.split_at(end.unwrap_or(line.len()));
    let mut text = trim_start(rest);
    if matches!(text.first(), Some(('=' | ':', _))) {
        text = trim_start(&text[1..]);
    }
    Ok(Entry {
        key: unescaped(key)?.iter().map(|(c, _)| *c).collect(),
        place,
        text: unescaped(text)?,
    })
}

/// `text` with the characters its escapes stand for, each at the place of its `\`.
fn unescaped(text: &[(char, Place)]) -> Result<Chars, Note> {
    let mut out: Chars = Vec::with_capacity(text.len());
    // The first half of a character of two `\u`s.
    let mut high: Option<(u32, Place)> = None;
    let lost = |high: &mut Option<(u32, Place)>, out: &mut Chars| {
        if let Some((_, place)) = high.take() {
            out.push((char::REPLACEMENT_CHARACTER, place));
        }
    };
    let mut at = 0;
    while let Some(&(c, place)) = text.get(at) {
        at += 1;
        let escape = (c == '\\').then(|| text.get(at)).flatten();
        let Some(&(escape, _)) = escape else {
            lost(&mut high, &mut out);
            // A `\` before the end of the file is none of the text's.
            if c != '\\' {
                out.push((c, place));
            }
            continue;
        };
        at += 1;
        if escape != 'u' {
            lost(&mut high, &mut out);
            let c = match escape {
                't' => '\t',
                'n' => '\n',
                'r' => '\r',
                'f' => '\u{c}',
                c => c,
            };
            out.push((c, place));
            continue;
        }
        let digits = text.get(at..at + 4).unwrap_or_default();
        let digits: Option<Vec<u32>> = digits.iter().map(|(c, _)| c.to_digit(16)).collect();
        let Some(&[a, b, c, d]) = digits.as_deref() else {
            return Err(note(
                place,
                "`\\u` without its four digits: Java does not read the file either",
            ));
        };
        at += 4;
        let code = (a << 12) | (b << 8) | (c << 4) | d;
        match (high.take(), code) {
            (Some((first, place)), 0xDC00..=0xDFFF) => {
                let whole = 0x10000 + ((first - 0xD800) << 10) + (code - 0xDC00);
                out.push((char::from_u32(whole).unwrap_or(char::REPLACEMENT_CHARACTER), place));
            }
            (before, _) => {
                high = before;
                lost(&mut high, &mut out);
                if (0xD800..=0xDBFF).contains(&code) {
                    high = Some((code, place));
                } else {
                    out.push((char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER), place));
                }
            }
        }
    }
    lost(&mut high, &mut out);
    Ok(out)
}

/// Reads a `.properties.xml` file.
///
/// # Errors
///
/// What is no XML of properties, or is more than a text: an element in one, an entity of its own.
pub fn read_xml(source: &str) -> Result<Vec<Item>, Note> {
    let chars = placed(source);
    let mut xml = Xml { chars: &chars, at: 0 };
    let mut items = Vec::new();
    while let Some(&(c, place)) = xml.chars.get(xml.at) {
        if c != '<' {
            xml.at += 1;
            continue;
        }
        if xml.starts("<!--") {
            let text: String = xml.until("<!--", "-->")?.iter().map(|(c, _)| *c).collect();
            for line in text.trim().lines() {
                items.push(Item::Comment(comment(line.trim_start().chars())));
            }
            items.push(Item::Blank);
        } else if xml.starts("<comment>") {
            let text = xml.until("<comment>", "</comment>")?;
            let text: String = references(text)?.iter().map(|(c, _)| *c).collect();
            for line in text.trim().lines() {
                items.push(Item::Comment(comment(line.trim_start().chars())));
            }
            items.push(Item::Blank);
        } else if xml.starts("<!") {
            let declaration = xml.until("<!", ">")?;
            if let Some((_, place)) = declaration.iter().find(|(c, _)| *c == '[') {
                return Err(note(*place, "a declaration of its own is not read: take it out first"));
            }
        } else if xml.starts("<entry") {
            let tag = xml.until("<entry", ">")?;
            let (tag, empty) = match tag.split_last() {
                Some((('/', _), tag)) => (tag, true),
                _ => (tag, false),
            };
            let key = attribute(tag, "key").ok_or_else(|| note(place, "an `<entry>` without its `key`"))?;
            let key = references(key)?.iter().map(|(c, _)| *c).collect();
            let text = if empty { Vec::new() } else { xml.text()? };
            items.push(Item::Entry(Entry { key, place, text }));
        } else {
            xml.until("<", ">")?;
        }
    }
    items.dedup_by(|a, b| *a == Item::Blank && *b == Item::Blank);
    Ok(tidy(items))
}

struct Xml<'c> {
    chars: &'c [(char, Place)],
    at: usize,
}

impl<'c> Xml<'c> {
    fn starts(&self, with: &str) -> bool {
        starts(&self.chars[self.at..], with)
    }

    /// What is between `start`, which is here, and the next `end`, which it goes past.
    fn until(&mut self, start: &str, end: &str) -> Result<&'c [(char, Place)], Note> {
        let from = self.at + start.chars().count();
        let rest = self.chars.get(from..).unwrap_or_default();
        let Some(length) = (0..rest.len()).find(|&at| starts(&rest[at..], end)) else {
            return Err(note(self.chars[self.at].1, format!("`{start}` without its `{end}`")));
        };
        self.at = from + length + end.chars().count();
        Ok(&rest[..length])
    }

    /// The text up to `</entry>`, which it goes past.
    fn text(&mut self) -> Result<Chars, Note> {
        let mut text = Vec::new();
        loop {
            let from = self.at;
            while self.chars.get(self.at).is_some_and(|(c, _)| *c != '<') {
                self.at += 1;
            }
            text.extend(references(&self.chars[from..self.at])?);
            if self.starts("<![CDATA[") {
                text.extend_from_slice(self.until("<![CDATA[", "]]>")?);
            } else if self.starts("<!--") {
                self.until("<!--", "-->")?;
            } else if self.starts("</entry") {
                self.until("</entry", ">")?;
                break;
            } else {
                let place = self.chars.get(self.at).or(self.chars.last()).map_or((1, 1), |c| c.1);
                return Err(note(place, "an `<entry>` holds an element, or does not end"));
            }
        }
        // What only sets the text on lines of its own.
        let lines = |white: &[(char, Place)]| white.iter().any(|(c, _)| *c == '\n');
        let end = text
            .iter()
            .rposition(|(c, _)| !c.is_ascii_whitespace())
            .map_or(0, |at| at + 1);
        if lines(&text[end..]) {
            text.truncate(end);
        }
        let start = text.iter().take_while(|(c, _)| c.is_ascii_whitespace()).count();
        if lines(&text[..start]) {
            text.drain(..start);
        }
        Ok(text)
    }
}

fn starts(chars: &[(char, Place)], with: &str) -> bool {
    let mut chars = chars.iter();
    with.chars().all(|c| chars.next().is_some_and(|(there, _)| *there == c))
}

/// The value of the attribute `name` of a tag that holds `tag`.
fn attribute<'c>(tag: &'c [(char, Place)], name: &str) -> Option<&'c [(char, Place)]> {
    let mut rest = tag;
    loop {
        let equals = rest.iter().position(|(c, _)| *c == '=')?;
        let named: String = rest[..equals].iter().map(|(c, _)| *c).collect();
        let quote = equals + 1 + rest[equals + 1..].iter().take_while(|(c, _)| c.is_whitespace()).count();
        let (mark, _) = *rest.get(quote).filter(|(c, _)| matches!(c, '"' | '\''))?;
        let value = &rest[quote + 1..];
        let end = value.iter().position(|(c, _)| *c == mark)?;
        if named.trim() == name {
            return Some(&value[..end]);
        }
        rest = &value[end + 1..];
    }
}

/// `text` with the characters its references stand for, `&lt;` and `&#233;`.
fn references(text: &[(char, Place)]) -> Result<Chars, Note> {
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while let Some(&(c, place)) = text.get(at) {
        at += 1;
        if c != '&' {
            out.push((c, place));
            continue;
        }
        let name: String = text[at..].iter().map(|(c, _)| *c).take_while(|c| *c != ';').collect();
        at += name.chars().count() + 1;
        let number = name.strip_prefix('#').map(|number| match number.strip_prefix('x') {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => number.parse(),
        });
        let c = match name.as_str() {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => number.and_then(Result::ok).and_then(char::from_u32),
        };
        let c = c.ok_or_else(|| note(place, "an `&` that is no character of XML's"))?;
        out.push((c, place));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts of `items`, by their keys.
    fn texts(items: Result<Vec<Item>, Note>) -> Vec<(String, String)> {
        let entries = items.unwrap().into_iter().filter_map(|item| match item {
            Item::Entry(entry) => Some((entry.key, entry.text.into_iter().map(|(c, _)| c).collect())),
            _ => None,
        });
        entries.collect()
    }

    #[test]
    fn a_line_is_read_as_java_reads_it() {
        for (line, key, text) in [
            ("a=b", "a", "b"),
            ("  a : b", "a", "b"),
            ("a b", "a", "b"),
            ("a\t=  b  ", "a", "b  "),
            ("a = = b", "a", "= b"),
            ("a", "a", ""),
            ("a\\ b\\=c\\:=d", "a b=c:", "d"),
            ("a=\\ b", "a", " b"),
            ("a=1\\\n   2\\\r\n\t3", "a", "123"),
            ("a=1\\\\\nb", "a", "1\\"),
            ("a=1\\\n#2", "a", "1#2"),
            ("a=1\\\n\n", "a", "1"),
            ("a=1\\", "a", "1"),
            ("a=\\t\\n\\q\\\\", "a", "\t\nq\\"),
            ("a=\\u00f1\\u00F1o", "a", "ñño"),
            ("a=\\ud83d\\ude00!", "a", "😀!"),
            ("a=\\ud83dx", "a", "\u{fffd}x"),
            ("\\u0061=b", "a", "b"),
        ] {
            let read = texts(read(line));
            assert_eq!(read[0], (key.to_owned(), text.to_owned()), "{line}");
        }
    }

    #[test]
    fn comments_and_empty_lines_are_kept_and_places_are_those_of_the_file() {
        let items = read("\n# One \\u00e9\n!two\n\n\n  key = \\u00e9x\n\n").unwrap();
        let entry = Entry {
            key: "key".to_owned(),
            place: (6, 3),
            text: vec![('é', (6, 9)), ('x', (6, 15))],
        };
        let comment = |text: &str| Item::Comment(text.to_owned());
        assert_eq!(
            items,
            [comment("One é"), comment("two"), Item::Blank, Item::Entry(entry)]
        );
        let refused = read("a=1\nb=\\u12").unwrap_err();
        assert_eq!((refused.line, refused.column), (2, 3));
    }

    #[test]
    fn bytes_are_utf_8_or_latin_1() {
        assert_eq!(decode(b"\xf1".to_vec(), true).unwrap(), "ñ");
        assert_eq!(decode("ñ".into(), true).unwrap(), "ñ");
        assert_eq!(decode("\u{feff}a".into(), true).unwrap(), "a");
        assert!(decode(b"\xf1".to_vec(), false).is_err());
        assert!(says_latin(
            b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><a>\xf1</a>"
        ));
        assert!(!says_latin(b"<?xml version=\"1.0\"?><a>iso-8859-1</a>"));
    }

    #[test]
    fn xml_is_read_with_its_references_and_sections() {
        let xml = "<?xml version=\"1.0\"?>\n<!DOCTYPE properties SYSTEM \"http://java.sun.com/dtd/properties.dtd\">\n\
                   <!-- License -->\n<properties>\n<comment>All</comment>\n<entry key=\"a.b\">1 &lt; &#x32; &amp; \
                   <![CDATA[<b>]]></entry>\n<entry\n key='c'>\n  long\n</entry><entry key=\"d\"/>\n</properties>\n";
        let expected = [("a.b", "1 < 2 & <b>"), ("c", "long"), ("d", "")];
        assert_eq!(
            texts(read_xml(xml)),
            expected.map(|(k, t)| (k.to_owned(), t.to_owned()))
        );
        assert_eq!(read_xml(xml).unwrap()[0], Item::Comment("License".to_owned()));
        for refused in [
            "<!DOCTYPE p [<!ENTITY a \"b\">]><properties/>",
            "<entry key=\"a\">&a;</entry>",
            "<entry key=\"a\"><b/></entry>",
            "<entry key=\"a\">b",
            "<entry>b</entry>",
            "<entry",
        ] {
            assert!(read_xml(refused).is_err(), "{refused}");
        }
    }
}
