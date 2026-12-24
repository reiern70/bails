//! The colors of a block of code in a language (#558), cut as the editor's module cuts them
//! (widgets/src/shared/code-highlight.ts), both checked by the fixture widgets/test/contracts/code-highlight.json.

/// The languages highlighted, as the class of a block of code names them.
pub const HIGHLIGHTED_LANGUAGES: [&str; 5] = ["java", "javascript", "typescript", "json", "markdown"];

const JAVA_KEYWORDS: &[&str] = &[
    "abstract",
    "assert",
    "boolean",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "class",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extends",
    "final",
    "finally",
    "float",
    "for",
    "goto",
    "if",
    "implements",
    "import",
    "instanceof",
    "int",
    "interface",
    "long",
    "native",
    "new",
    "package",
    "permits",
    "private",
    "protected",
    "public",
    "record",
    "return",
    "sealed",
    "short",
    "static",
    "strictfp",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "transient",
    "try",
    "var",
    "void",
    "volatile",
    "while",
    "yield",
];

const JS_KEYWORDS: &[&str] = &[
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "export",
    "extends",
    "finally",
    "for",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "let",
    "new",
    "return",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
];

const TS_KEYWORDS: &[&str] = &[
    "abstract",
    "any",
    "as",
    "asserts",
    "bigint",
    "boolean",
    "declare",
    "enum",
    "implements",
    "infer",
    "interface",
    "is",
    "keyof",
    "module",
    "namespace",
    "never",
    "number",
    "object",
    "override",
    "private",
    "protected",
    "public",
    "readonly",
    "satisfies",
    "string",
    "symbol",
    "type",
    "unique",
    "unknown",
];

const OPERATORS: &[u8] = b"+-*/%=<>!&|^~?:";

/// A piece of a text: its class, `""` for none, and its text.
pub type Piece = (&'static str, String);

#[derive(Default)]
struct Pieces(Vec<Piece>);

impl Pieces {
    fn push(&mut self, kind: &'static str, text: &str) {
        if text.is_empty() {
            return;
        }
        match self.0.last_mut() {
            Some(last) if last.0 == kind => last.1.push_str(text),
            _ => self.0.push((kind, text.to_owned())),
        }
    }
}

fn digit(byte: u8) -> bool {
    byte.is_ascii_digit()
}

fn letter(byte: u8) -> bool {
    byte.is_ascii_alphabetic()
}

/// A byte an identifier starts with: a letter, `_`, `$` or one of a character past ASCII.
fn identifier_start(byte: u8) -> bool {
    letter(byte) || byte == b'_' || byte == b'$' || byte > 0x7f
}

fn identifier_part(byte: u8) -> bool {
    identifier_start(byte) || digit(byte)
}

/// The length of the character at `at`, so that a piece never ends inside one.
fn char_len(text: &str, at: usize) -> usize {
    text[at..].chars().next().map_or(1, char::len_utf8)
}

fn find(bytes: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > bytes.len() {
        return None;
    }
    bytes[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|at| at + from)
}

/// Where a string quoted by `quote` from `from` ends: past its closing quote, the end of its line unless `lines`, or
/// the end.
fn string_end(bytes: &[u8], from: usize, quote: u8, lines: bool) -> usize {
    let mut at = from + 1;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            byte if byte == quote => return at + 1,
            b'\n' if !lines => return at,
            _ => at += 1,
        }
    }
    bytes.len()
}

fn line_end(bytes: &[u8], from: usize) -> usize {
    find(bytes, b"\n", from).unwrap_or(bytes.len())
}

/// Java, JavaScript or TypeScript: comments, strings, numbers, keywords, literals, types, annotations and operators.
fn c_like(text: &str, language: &str) -> Vec<Piece> {
    let java = language == "java";
    let keyword = |word: &str| {
        if java {
            JAVA_KEYWORDS.contains(&word)
        } else {
            JS_KEYWORDS.contains(&word) || (language == "typescript" && TS_KEYWORDS.contains(&word))
        }
    };
    let bytes = text.as_bytes();
    let at_or = |at: usize| bytes.get(at).copied().unwrap_or(0);
    let mut pieces = Pieces::default();
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        let next = at_or(at + 1);
        let mut end = at + 1;
        let mut kind = "";
        if byte == b'/' && next == b'/' {
            end = line_end(bytes, at);
            kind = "tok-comment";
        } else if byte == b'/' && next == b'*' {
            end = find(bytes, b"*/", at + 2).map_or(bytes.len(), |close| close + 2);
            kind = "tok-comment";
        } else if byte == b'"' || byte == b'\'' || (byte == b'`' && !java) {
            end = string_end(bytes, at, byte, byte == b'`');
            kind = "tok-string";
        } else if digit(byte) || (byte == b'.' && digit(next)) {
            while end < bytes.len() && (identifier_part(bytes[end]) || bytes[end] == b'.') {
                end += 1;
            }
            kind = "tok-number";
        } else if byte == b'@' && java && identifier_start(next) {
            end = at + 2;
            while end < bytes.len() && (identifier_part(bytes[end]) || bytes[end] == b'.') {
                end += 1;
            }
            kind = "tok-meta";
        } else if identifier_start(byte) {
            while end < bytes.len() && identifier_part(bytes[end]) {
                end += 1;
            }
            let word = &text[at..end];
            kind = if keyword(word) {
                "tok-keyword"
            } else if word == "true" || word == "false" {
                "tok-bool"
            } else if word == "null" || (word == "undefined" && !java) {
                "tok-atom"
            } else if byte.is_ascii_uppercase() {
                "tok-typeName"
            } else {
                ""
            };
        } else if OPERATORS.contains(&byte) {
            while end < bytes.len()
                && OPERATORS.contains(&bytes[end])
                && !(bytes[end] == b'/' && matches!(at_or(end + 1), b'/' | b'*'))
            {
                end += 1;
            }
            kind = "tok-operator";
        } else {
            end = at + char_len(text, at);
        }
        pieces.push(kind, &text[at..end]);
        at = end;
    }
    pieces.0
}

fn space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
}

/// JSON: the names of the members, strings, numbers and literals.
fn json(text: &str) -> Vec<Piece> {
    let bytes = text.as_bytes();
    let mut pieces = Pieces::default();
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        let mut end = at + 1;
        let mut kind = "";
        if byte == b'"' {
            end = string_end(bytes, at, b'"', false);
            let mut after = end;
            while after < bytes.len() && space(bytes[after]) {
                after += 1;
            }
            kind = if bytes.get(after) == Some(&b':') {
                "tok-propertyName"
            } else {
                "tok-string"
            };
        } else if digit(byte) || (byte == b'-' && bytes.get(at + 1).is_some_and(|next| digit(*next))) {
            while end < bytes.len() && (digit(bytes[end]) || b".eE+-".contains(&bytes[end])) {
                end += 1;
            }
            kind = "tok-number";
        } else if letter(byte) {
            while end < bytes.len() && letter(bytes[end]) {
                end += 1;
            }
            kind = match &text[at..end] {
                "true" | "false" => "tok-bool",
                "null" => "tok-atom",
                _ => "",
            };
        } else {
            end = at + char_len(text, at);
        }
        pieces.push(kind, &text[at..end]);
        at = end;
    }
    pieces.0
}

/// Where a span of Markdown opened by `mark` at `from` closes, past its mark, on its line.
fn closing(line: &[u8], from: usize, mark: &[u8]) -> Option<usize> {
    if from + mark.len() >= line.len() || space(line[from + mark.len()]) {
        return None;
    }
    find(line, mark, from + mark.len() + 1).map(|at| at + mark.len())
}

/// Where a text is next found in a line read from its start to its end: each part of the line is searched once, however
/// often it is asked.
#[derive(Default)]
struct Next(Option<Option<usize>>);

impl Next {
    /// Where `needle`, always the same, is first found in `line` from `from`, never before that of the last call.
    fn find(&mut self, line: &[u8], needle: &[u8], from: usize) -> Option<usize> {
        match self.0 {
            Some(None) => None,
            Some(Some(at)) if at >= from => Some(at),
            _ => {
                let found = find(line, needle, from);
                self.0 = Some(found);
                found
            }
        }
    }
}

/// A line of Markdown out of a fence: code, strong and emphasized text, and links.
fn inline(line: &str, pieces: &mut Pieces) {
    let bytes = line.as_bytes();
    let (mut labels, mut targets) = (Next::default(), Next::default());
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        let (end, kind) = match byte {
            b'`' => (closing(bytes, at, b"`"), "tok-string"),
            b'*' | b'_' if bytes.get(at + 1) == Some(&byte) => (closing(bytes, at, &[byte, byte]), "tok-strong"),
            b'*' | b'_' => (closing(bytes, at, &[byte]), "tok-emphasis"),
            b'[' => (
                labels
                    .find(bytes, b"](", at + 1)
                    .and_then(|label| targets.find(bytes, b")", label + 2))
                    .map(|target| target + 1),
                "tok-string2",
            ),
            _ => (None, ""),
        };
        match end {
            Some(end) => {
                pieces.push(kind, &line[at..end]);
                at = end;
            }
            None => {
                let end = at + char_len(line, at);
                pieces.push("", &line[at..end]);
                at = end;
            }
        }
    }
}

/// The run of `byte` at the start of `text`.
fn run(text: &[u8], byte: u8) -> usize {
    text.iter().take_while(|each| **each == byte).count()
}

/// Up to three spaces at the start of a line, as Markdown indents a block.
fn indent(line: &[u8]) -> usize {
    run(line, b' ').min(3)
}

fn ends_mark(line: &[u8], at: usize) -> bool {
    line.get(at).is_none_or(|byte| matches!(byte, b' ' | b'\t'))
}

fn heading(line: &[u8]) -> bool {
    let start = indent(line);
    let hashes = run(&line[start..], b'#');
    (1..=6).contains(&hashes) && ends_mark(line, start + hashes)
}

/// The mark of an item of a list or of a quote at the start of a line, with its indent.
fn block_mark(line: &[u8]) -> usize {
    let start = indent(line);
    let end = match line.get(start) {
        Some(b'-' | b'*' | b'+' | b'>') => start + 1,
        Some(byte) if digit(*byte) => {
            let digits = line[start..].iter().take_while(|each| digit(**each)).count();
            if digits <= 9 && matches!(line.get(start + digits), Some(b'.' | b')')) {
                start + digits + 1
            } else {
                return 0;
            }
        }
        _ => return 0,
    };
    if ends_mark(line, end) { end } else { 0 }
}

/// The fence a line opens or closes, its run of backticks or tildes once trimmed.
fn fence_of(trimmed: &str) -> Option<&str> {
    let bytes = trimmed.as_bytes();
    let byte = *bytes.first()?;
    if byte != b'`' && byte != b'~' {
        return None;
    }
    let length = run(bytes, byte);
    (length >= 3).then(|| &trimmed[..length])
}

/// Markdown, line by line: headings, fenced code, the marks of lists and quotes, and the text's spans.
fn markdown(text: &str) -> Vec<Piece> {
    let mut pieces = Pieces::default();
    let mut fence: Option<&str> = None;
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            pieces.push(if fence.is_none() { "" } else { "tok-meta" }, "\n");
        }
        let trimmed = line.trim_start();
        let opens = fence_of(trimmed);
        if let Some(open) = fence {
            pieces.push("tok-meta", line);
            if let Some(close) = opens
                && close.as_bytes()[0] == open.as_bytes()[0]
                && close.len() >= open.len()
                && trimmed.trim() == close
            {
                fence = None;
            }
            continue;
        }
        if opens.is_some() {
            fence = opens;
            pieces.push("tok-meta", line);
            continue;
        }
        if heading(line.as_bytes()) {
            pieces.push("tok-heading", line);
            continue;
        }
        let mark = block_mark(line.as_bytes());
        pieces.push("tok-keyword", &line[..mark]);
        inline(&line[mark..], &mut pieces);
    }
    pieces.0
}

/// The pieces of `text` in `language`, one piece of no class if the language is not highlighted.
pub fn highlight(language: &str, text: &str) -> Vec<Piece> {
    match language {
        "java" | "javascript" | "typescript" => c_like(text, language),
        "json" => json(text),
        "markdown" => markdown(text),
        _ if text.is_empty() => Vec::new(),
        _ => vec![("", text.to_owned())],
    }
}

const BLOCK_START: &str = "<pre><code class=\"language-";
const BLOCK_END: &str = "</code></pre>";

/// The text of HTML that holds no tag, its characters read back from their references; `None` for a tag or a
/// reference other than those a cleaning writes.
fn unescaped(html: &str) -> Option<String> {
    let mut text = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find(['&', '<']) {
        text.push_str(&rest[..at]);
        rest = &rest[at..];
        if rest.starts_with('<') {
            return None;
        }
        let end = rest.bytes().take(11).position(|byte| byte == b';')?;
        let char = match &rest[1..end] {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            "nbsp" => '\u{a0}',
            number => {
                let code = match number.strip_prefix("#x").or_else(|| number.strip_prefix("#X")) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => number.strip_prefix('#')?.parse().ok()?,
                };
                char::from_u32(code)?
            }
        };
        text.push(char);
        rest = &rest[end + 1..];
    }
    text.push_str(rest);
    Some(text)
}

fn escape(text: &str, out: &mut String) {
    for char in text.chars() {
        match char {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(char),
        }
    }
}

/// `html` with the blocks of code in a language highlighted, `<pre><code class="language-java">`, each piece of a
/// class in a `<span>` of it; a block of another language, or holding a tag, as it was.
pub fn highlight_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len() * 2);
    let mut rest = html;
    let (mut quotes, mut ends) = (Next::default(), Next::default());
    while let Some(start) = rest.find(BLOCK_START) {
        let after = start + BLOCK_START.len();
        out.push_str(&rest[..after]);
        rest = &rest[after..];
        let from = html.len() - rest.len();
        // without one after this block, there is none after the next
        let Some(quote) = quotes.find(html.as_bytes(), b"\">", from).map(|at| at - from) else {
            break;
        };
        let language = &rest[..quote];
        let Some(end) = ends
            .find(html.as_bytes(), BLOCK_END.as_bytes(), from)
            .map(|at| at - from)
        else {
            break;
        };
        let code = (quote < end && HIGHLIGHTED_LANGUAGES.contains(&language))
            .then(|| unescaped(&rest[quote + 2..end]))
            .flatten();
        let Some(code) = code else {
            continue;
        };
        out.push_str(&rest[..quote + 2]);
        for (kind, text) in highlight(language, &code) {
            if kind.is_empty() {
                escape(&text, &mut out);
            } else {
                out.push_str("<span class=\"");
                out.push_str(kind);
                out.push_str("\">");
                escape(&text, &mut out);
                out.push_str("</span>");
            }
        }
        out.push_str(BLOCK_END);
        rest = &rest[end + BLOCK_END.len()..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The spans of links of `line`, each looked for from its own start.
    fn links(line: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut at = 0;
        while at < line.len() {
            let end = line[at..].starts_with('[').then(|| {
                let label = line[at + 1..].find("](")? + at + 1;
                Some(line[label + 2..].find(')')? + label + 3)
            });
            if let Some(end) = end.flatten() {
                found.push(line[at..end].to_owned());
                at = end;
            } else {
                at += 1;
            }
        }
        found
    }

    #[test]
    fn finds_the_links_of_a_line_as_each_looked_for_alone() {
        let parts = ["[", "](", ")", "a", "]"];
        for number in 0..parts.len().pow(7) {
            let line: String = (0..7)
                .map(|at| parts[number / parts.len().pow(at) % parts.len()])
                .collect();
            let shown: String = highlight("markdown", &line)
                .into_iter()
                .filter(|(kind, _)| *kind == "tok-string2")
                .map(|(_, text)| text)
                .collect();
            assert_eq!(shown, links(&line).concat(), "{line}");
        }
    }

    #[test]
    fn searches_each_part_of_a_text_once() {
        // each start searching the rest anew, a million of them take minutes at the least
        let started = std::time::Instant::now();
        for piece in ["[", "[](", "[a", "`a ", "*[", "**["] {
            let text = piece.repeat(1_000_000);
            assert_eq!(
                highlight("markdown", &text)
                    .iter()
                    .map(|(_, text)| text.len())
                    .sum::<usize>(),
                text.len()
            );
        }
        for piece in [
            BLOCK_START,
            "<pre><code class=\"language-java\">",
            "<pre><code class=\"language-java\">&",
        ] {
            let html = piece.repeat(100_000);
            assert_eq!(highlight_html(&html), html);
            let closed = html + BLOCK_END;
            assert!(highlight_html(&closed).starts_with(piece));
        }
        assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
    }
}
