//! The URLs of style sheets: [`rewrite`] has those of a sheet's own files written with their hashes (#1813), and [`join`]
//! joins the sheets of a bundle into one (#182), so that each reads as it did on its own:
//!
//! - every relative URL of a `url()`, and the strings of an `image-set()` or a `src()`, is resolved against the sheet's
//!   own folder, without its `.` and `..` segments, and written relative to the bundle's folder, since the bundle may
//!   be served from another: `../widgets/fonts/a.woff2`. It stays relative, so it holds wherever `/_bails/` is, below
//!   an application's base path too (#199). One that climbs above `/_bails/`, and any URL with a backslash or a
//!   control character, are refused;
//! - a leading `@charset "utf-8";` is dropped, as the bundle is UTF-8; any other `@charset` is refused, and so are
//!   `@import`, which cannot follow the rules of the sheets before it, and `@namespace` in any sheet but the first;
//! - the comments that name a source map (`/*# sourceMappingURL=… */`, `/*# sourceURL=… */`) are dropped, since a map
//!   is of its sheet alone;
//! - each sheet must end where it started, outside any comment, string, block and parenthesis, so that it cannot take
//!   the sheets after it in.
//!
//! The scanner knows CSS' comments, strings, escapes, blocks and functions, and nothing of its properties: it copies the
//! rest as it is. A name of a function or of an at-rule spelled with an escape, as `\75 rl(…)` for `url(…)` or
//! `@\69 mport`, is refused, so none hides from these rules.

/// The path the assets are served below.
const RESOURCES_PATH: &str = "/_bails/";

/// The style sheets `sheets`, each its name below `/_bails/` and its content, joined in their order, a line apart, for
/// the bundle named `bundle` below `/_bails/`; or what is wrong with one of them.
///
/// # Errors
///
/// When a sheet cannot be joined, as one with an `@import`.
pub fn join(bundle: &str, sheets: &[(&str, &[u8])]) -> Result<Vec<u8>, String> {
    let bundle: Vec<&str> = folder_of(bundle)
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    let mut out = Vec::with_capacity(sheets.iter().map(|(_, bytes)| bytes.len() + 1).sum());
    for (index, (name, bytes)) in sheets.iter().enumerate() {
        let text = std::str::from_utf8(bytes).map_err(|_| format!("`{name}` is not UTF-8"))?;
        Sheet {
            bytes: text.as_bytes(),
            at: 0,
            how: How::Join {
                folder: folder_of(name),
                bundle: &bundle,
                first: index == 0,
            },
            out: &mut out,
        }
        .copy()
        .map_err(|problem| format!("`{name}` {problem}"))?;
        out.push(b'\n');
    }
    Ok(out)
}

/// `sheet` with its relative URLs, those of an `@import` too, as `url` writes them, or as they are when it gives `None`:
/// `url` is given the path, and the query and fragment after it are kept (#1813). A URL from the root, one with a scheme,
/// as `data:`, a fragment alone and the name of an `@namespace` stay as they are, and so does all else.
///
/// # Errors
///
/// What `url` fails with, or what keeps the URLs from being read, as a string that does not end.
pub fn rewrite(sheet: &str, url: &mut dyn FnMut(&str) -> Result<Option<String>, String>) -> Result<String, String> {
    let mut out = Vec::with_capacity(sheet.len());
    Sheet {
        bytes: sheet.as_bytes(),
        at: 0,
        how: How::Rewrite(url),
        out: &mut out,
    }
    .copy()?;
    Ok(String::from_utf8(out).expect("cut at ASCII bytes"))
}

/// The path of `file`, relative to the folder of the sheet at `sheet`, without its `.` and `..` segments but those it
/// starts with: `../img/a.svg` for `../../img/./a.svg` in `css/look.css`.
pub fn beside(sheet: &str, file: &str) -> String {
    let mut segments: Vec<&str> = folder_of(sheet).split('/').filter(|part| !part.is_empty()).collect();
    for segment in file.split('/') {
        match segment {
            "." => {}
            ".." if segments.last().is_some_and(|last| *last != "..") => {
                segments.pop();
            }
            segment => segments.push(segment),
        }
    }
    segments.join("/")
}

/// What becomes of a style sheet being copied.
enum How<'a> {
    /// It is joined into a bundle.
    Join {
        /// The sheet's folder below `/_bails/`, without its last `/`: `widgets`, or empty.
        folder: &'a str,
        /// The segments of the bundle's folder below `/_bails/`, which the URLs are written relative to.
        bundle: &'a [&'a str],
        /// Whether it is the bundle's first.
        first: bool,
    },
    /// Its relative URLs are written as this says.
    Rewrite(&'a mut dyn FnMut(&str) -> Result<Option<String>, String>),
}

/// A style sheet being copied.
struct Sheet<'a> {
    bytes: &'a [u8],
    at: usize,
    how: How<'a>,
    out: &'a mut Vec<u8>,
}

impl<'a> Sheet<'a> {
    fn copy(mut self) -> Result<(), String> {
        let joins = matches!(self.how, How::Join { .. });
        if joins {
            self.skip_charset()?;
        } else if self.bytes.starts_with(BYTE_ORDER_MARK) {
            self.out.extend_from_slice(BYTE_ORDER_MARK);
            self.at = BYTE_ORDER_MARK.len();
        }
        let mut blocks = 0usize;
        // Right after an `@import`, whose string is a URL; and in an `@namespace`, whose name is none to fetch.
        let (mut import, mut namespace) = (false, false);
        // For each open parenthesis, whether its function takes URLs as strings: `image-set()`, `src()`.
        let mut functions: Vec<bool> = Vec::new();
        while let Some(&byte) = self.bytes.get(self.at) {
            let imports = import;
            if !byte.is_ascii_whitespace() && !self.bytes[self.at..].starts_with(b"/*") {
                import = false;
            }
            match byte {
                b'/' if self.bytes.get(self.at + 1) == Some(&b'*') => self.comment()?,
                b'"' | b'\'' => {
                    let start = self.at;
                    let value = self.string()?;
                    let url = match imports || functions.last() == Some(&true) {
                        true => self.written(value)?,
                        false => None,
                    };
                    match url {
                        Some(url) => {
                            let quote = byte as char;
                            self.out.extend_from_slice(format!("{quote}{url}{quote}").as_bytes());
                        }
                        None => self.out.extend_from_slice(&self.bytes[start..self.at]),
                    }
                }
                b'{' => {
                    blocks += 1;
                    self.push(byte);
                }
                b'}' => {
                    blocks = match blocks.checked_sub(1) {
                        None if joins => return Err("has a `}` that closes no block".into()),
                        left => left.unwrap_or(0),
                    };
                    self.push(byte);
                }
                b'(' => {
                    functions.push(false);
                    self.push(byte);
                }
                b')' => {
                    if functions.pop().is_none() && joins {
                        return Err("has a `)` that closes no parenthesis".into());
                    }
                    self.push(byte);
                }
                b'@' => {
                    let start = self.at;
                    self.at += 1;
                    let (name, escaped) = self.name();
                    if escaped {
                        return Err(format!("has an escaped at-rule name, `@{}`", name.escape_debug()));
                    }
                    match name.to_ascii_lowercase().as_str() {
                        "import" if !joins => import = true,
                        "namespace" if !joins => namespace = true,
                        "import" => {
                            return Err("has an `@import`: make the sheet it imports a part of the bundle".into());
                        }
                        "charset" if joins => return Err("has an `@charset` past its start".into()),
                        "namespace" if !matches!(self.how, How::Join { first: true, .. }) => {
                            return Err("has an `@namespace`, which only the bundle's first sheet may have".into());
                        }
                        _ => {}
                    }
                    self.out.extend_from_slice(&self.bytes[start..self.at]);
                }
                byte if starts_name(byte) || byte == b'\\' => {
                    let start = self.at;
                    let (name, escaped) = self.name();
                    if self.at == start {
                        // A backslash before a newline, or at the end: no escape.
                        self.push(byte);
                        continue;
                    }
                    if self.bytes.get(self.at) != Some(&b'(') {
                        self.out.extend_from_slice(&self.bytes[start..self.at]);
                        continue;
                    }
                    if escaped {
                        return Err(format!("has an escaped function name, `{}(`", name.escape_debug()));
                    }
                    let lower = name.to_ascii_lowercase();
                    if lower == "url" {
                        self.at += 1;
                        self.url(start, !namespace)?;
                    } else {
                        self.out.extend_from_slice(&self.bytes[start..self.at]);
                        self.push(b'(');
                        functions.push(matches!(lower.as_str(), "image-set" | "-webkit-image-set" | "src"));
                    }
                }
                _ => {
                    namespace &= byte != b';';
                    self.push(byte);
                }
            }
        }
        if !joins {
            return Ok(());
        }
        if blocks > 0 {
            return Err("ends inside a block".into());
        }
        if !functions.is_empty() {
            return Err("ends inside a parenthesis".into());
        }
        Ok(())
    }

    /// Copies `byte` and moves past it.
    fn push(&mut self, byte: u8) {
        self.out.push(byte);
        self.at += 1;
    }

    /// Skips a byte order mark and a leading `@charset "utf-8";`, refusing any other.
    fn skip_charset(&mut self) -> Result<(), String> {
        if self.bytes.starts_with(BYTE_ORDER_MARK) {
            self.at = BYTE_ORDER_MARK.len();
        }
        let rest = &self.bytes[self.at..];
        let Some(rest) = rest.strip_prefix(b"@charset \"") else {
            return Ok(());
        };
        let end = rest
            .windows(2)
            .position(|pair| pair == b"\";")
            .ok_or("has an `@charset` that does not end")?;
        if !rest[..end].eq_ignore_ascii_case(b"utf-8") {
            return Err(format!(
                "is in `{}`, not UTF-8",
                String::from_utf8_lossy(&rest[..end]).escape_debug()
            ));
        }
        self.at += b"@charset \"".len() + end + 2;
        Ok(())
    }

    /// `url` as the copy writes it, or `None` when it stays as it is.
    fn written(&mut self, url: &str) -> Result<Option<String>, String> {
        match &mut self.how {
            How::Join { folder, bundle, .. } => resolve(url, folder, bundle).map(Some),
            How::Rewrite(write) => {
                if url.is_empty() || url.starts_with(['/', '#', '?']) || has_scheme(url) {
                    return Ok(None);
                }
                let (path, rest) = url.split_at(url.find(['?', '#']).unwrap_or(url.len()));
                Ok(write(path)?.map(|path| format!("{path}{rest}")))
            }
        }
    }

    /// Copies a comment, unless it names a source map and the sheet is joined.
    fn comment(&mut self) -> Result<(), String> {
        let start = self.at;
        let end = self.bytes[start + 2..]
            .windows(2)
            .position(|pair| pair == b"*/")
            .ok_or("ends inside a comment")?
            + start
            + 2;
        self.at = end + 2;
        let body = String::from_utf8_lossy(&self.bytes[start + 2..end]);
        let body = body.trim_start();
        let named = body
            .strip_prefix('#')
            .or_else(|| body.strip_prefix('@'))
            .is_some_and(|rest| {
                let rest = rest.trim_start();
                rest.starts_with("sourceMappingURL=") || rest.starts_with("sourceURL=")
            });
        if !named || matches!(self.how, How::Rewrite(_)) {
            self.out.extend_from_slice(&self.bytes[start..self.at]);
        }
        Ok(())
    }

    /// Moves past a string, its quotes and escapes; its content, between the quotes, as written.
    fn string(&mut self) -> Result<&'a str, String> {
        let bytes = self.bytes;
        let quote = self.bytes[self.at];
        let start = self.at + 1;
        let mut at = start;
        loop {
            match self.bytes.get(at) {
                None => return Err("ends inside a string".into()),
                // An escape, a newline after it the string's continuation on the next line.
                Some(b'\\') if bytes.get(at + 1) == Some(&b'\r') && bytes.get(at + 2) == Some(&b'\n') => at += 3,
                Some(b'\\') => at += 2,
                Some(b'\n' | b'\r' | b'\x0c') => return Err("has a string that runs past its line".into()),
                Some(&byte) if byte == quote => break,
                Some(_) => at += 1,
            }
        }
        self.at = at + 1;
        // The bytes are a `str`'s, cut at ASCII quotes.
        Ok(std::str::from_utf8(&bytes[start..at]).expect("cut at ASCII bytes"))
    }

    /// Moves past a name: its letters, digits, `-`, `_`, characters other than ASCII, and escapes. The name as written,
    /// and whether it holds an escape.
    fn name(&mut self) -> (&'a str, bool) {
        let bytes = self.bytes;
        let start = self.at;
        let mut escaped = false;
        loop {
            match bytes.get(self.at) {
                Some(&byte) if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_') || byte >= 0x80 => {
                    self.at += 1;
                }
                Some(b'\\') if !matches!(bytes.get(self.at + 1), None | Some(b'\n' | b'\r' | b'\x0c')) => {
                    escaped = true;
                    self.at = escape_end(bytes, self.at);
                }
                _ => break,
            }
        }
        // The bytes are a `str`'s, cut before ASCII bytes or after whole characters.
        let name = std::str::from_utf8(&bytes[start..self.at]).expect("cut at character boundaries");
        (name, escaped)
    }

    /// Writes the `url()` that starts at `start`, whose `(` was just passed, its URL as the copy writes it when it is
    /// one to `fetch`.
    fn url(&mut self, start: usize, fetch: bool) -> Result<(), String> {
        self.skip_space();
        let (url, quote) = match self.bytes.get(self.at) {
            Some(&quote @ (b'"' | b'\'')) => (self.string()?.to_owned(), Some(quote as char)),
            _ => {
                let start = self.at;
                while let Some(&byte) = self.bytes.get(self.at) {
                    match byte {
                        b')' | b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' => break,
                        b'"' | b'\'' | b'(' => return Err("has a `url()` with a quote or a `(` unquoted".into()),
                        _ => self.at += 1,
                    }
                }
                let url = std::str::from_utf8(&self.bytes[start..self.at]).expect("cut at ASCII bytes");
                (url.to_owned(), None)
            }
        };
        self.skip_space();
        if self.bytes.get(self.at) != Some(&b')') {
            return Err(format!("has a `url({}` that does not end", url.escape_debug()));
        }
        self.at += 1;
        let url = match fetch {
            true => self.written(&url)?,
            false => None,
        };
        match (url, quote) {
            (Some(url), Some(quote)) => {
                self.out
                    .extend_from_slice(format!("url({quote}{url}{quote})").as_bytes());
            }
            (Some(url), None) => self.out.extend_from_slice(format!("url({url})").as_bytes()),
            (None, _) => self.out.extend_from_slice(&self.bytes[start..self.at]),
        }
        Ok(())
    }

    fn skip_space(&mut self) {
        while self
            .bytes
            .get(self.at)
            .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c'))
        {
            self.at += 1;
        }
    }
}

/// The end of the escape whose backslash is at `at` in `bytes`: up to six hexadecimal digits and the one space after
/// them, or else the whole character after the backslash, however many bytes it takes in UTF-8.
fn escape_end(bytes: &[u8], at: usize) -> usize {
    let mut end = at + 1;
    if bytes.get(end).is_some_and(u8::is_ascii_hexdigit) {
        while end < at + 7 && bytes.get(end).is_some_and(u8::is_ascii_hexdigit) {
            end += 1;
        }
        match bytes.get(end) {
            Some(b'\r') if bytes.get(end + 1) == Some(&b'\n') => end += 2,
            Some(b' ' | b'\t' | b'\n' | b'\r' | b'\x0c') => end += 1,
            _ => {}
        }
    } else {
        end += 1;
        while bytes.get(end).is_some_and(|byte| (0x80..0xc0).contains(byte)) {
            end += 1;
        }
    }
    end.min(bytes.len())
}

/// Whether a name may start with `byte`.
fn starts_name(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || matches!(byte, b'-' | b'_') || byte >= 0x80
}

/// The folder of `name`, a path below `/_bails/`, without its last `/`: `widgets` for `widgets/look.css`, or empty.
fn folder_of(name: &str) -> &str {
    name.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// `url`, from a sheet in `folder` below `/_bails/`, as the bundle in the folder of segments `bundle` writes it: a
/// relative URL resolved against `folder`, without `.` and `..` segments, and relative to `bundle`; any other as it
/// is.
fn resolve(url: &str, folder: &str, bundle: &[&str]) -> Result<String, String> {
    if url.bytes().any(|byte| byte < b' ' || byte == 0x7f || byte == b'\\') {
        return Err(format!(
            "has the URL `{}`, with a backslash or a control character",
            url.escape_debug()
        ));
    }
    if url.is_empty() || url.starts_with(['/', '#']) || has_scheme(url) {
        return Ok(url.to_owned());
    }
    let end = url.find(['?', '#']).unwrap_or(url.len());
    let (path, rest) = url.split_at(end);
    let mut segments: Vec<&str> = folder.split('/').filter(|segment| !segment.is_empty()).collect();
    let count = path.split('/').count();
    for (index, segment) in path.split('/').enumerate() {
        let last = index + 1 == count;
        if is_dot(segment) {
            if last {
                segments.push("");
            }
        } else if is_dot_dot(segment) {
            if segments.pop().is_none() {
                return Err(format!("has the URL `{url}`, which climbs above {RESOURCES_PATH}"));
            }
            if last {
                segments.push("");
            }
        } else {
            segments.push(segment);
        }
    }
    Ok(format!("{}{rest}", relative(&segments, bundle)))
}

/// The path of `target`, the segments of a path below `/_bails/`, its last a file's name or empty for a folder,
/// relative to the folder of segments `from`: `../widgets/a.woff2` for `widgets/a.woff2` from `site`. Never empty, and
/// never with a `:` in its first segment, which would read as a scheme: `./` then.
fn relative(target: &[&str], from: &[&str]) -> String {
    let folders = &target[..target.len().saturating_sub(1)];
    let common = folders.iter().zip(from).take_while(|(a, b)| a == b).count();
    let mut path = "../".repeat(from.len() - common);
    path.push_str(&target[common..].join("/"));
    if path.is_empty() || path.split('/').next().is_some_and(|first| first.contains(':')) {
        path.insert_str(0, "./");
    }
    path
}

/// Whether `url` starts with a scheme, as `https:` or `data:`.
fn has_scheme(url: &str) -> bool {
    let mut bytes = url.bytes();
    if !bytes.next().is_some_and(|byte| byte.is_ascii_alphabetic()) {
        return false;
    }
    for byte in bytes {
        match byte {
            b':' => return true,
            byte if byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.') => {}
            _ => return false,
        }
    }
    false
}

/// Whether `segment` is `.`, as browsers read it: `%2e` too.
fn is_dot(segment: &str) -> bool {
    segment == "." || segment.eq_ignore_ascii_case("%2e")
}

/// Whether `segment` is `..`, as browsers read it: `.%2e`, `%2e.` and `%2e%2e` too.
fn is_dot_dot(segment: &str) -> bool {
    ["..", ".%2e", "%2e.", "%2e%2e"]
        .iter()
        .any(|dots| segment.eq_ignore_ascii_case(dots))
}

/// The byte order mark of UTF-8.
const BYTE_ORDER_MARK: &[u8] = b"\xEF\xBB\xBF";

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` with each relative URL in `<>`.
    fn marked(text: &str) -> String {
        rewrite(text, &mut |path| Ok(Some(format!("<{path}>")))).unwrap()
    }

    #[test]
    fn the_relative_urls_of_a_sheet_are_rewritten_and_nothing_else() {
        for (text, written) in [
            ("a { b: url(x.png) }", "a { b: url(<x.png>) }"),
            ("a { b: url( 'i/x.svg?v=1#f' ) }", "a { b: url('<i/x.svg>?v=1#f') }"),
            (
                "a { b: image-set(\"x.png\" type(\"image/png\") 1x) }",
                "a { b: image-set(\"<x.png>\" type(\"image/png\") 1x) }",
            ),
            (
                "@import \"a.css\" screen; @import /* b */ url(b.css) layer(x);",
                "@import \"<a.css>\" screen; @import /* b */ url(<b.css>) layer(x);",
            ),
        ] {
            assert_eq!(marked(text), written);
        }
        for same in [
            "\u{feff}@charset \"utf-8\"; @namespace svg url(svg); /*# sourceMappingURL=a.css.map */",
            "@import url( /a.css ); @import 'https://example.com/a.css' supports(content: 'x');",
            "a { b: url( data:image/svg+xml,%3Csvg/%3E ), url(#mask), url(//cdn.example/x.png), url(\"\"); content: 'x.png' }",
            // What a browser forgives.
            "a { b: calc(1px } } ) c {",
        ] {
            assert_eq!(marked(same), same);
        }
        assert_eq!(
            marked("@namespace a url(x); b { c: url(y) }"),
            "@namespace a url(x); b { c: url(<y>) }"
        );
        assert_eq!(rewrite("a { b: url(x) }", &mut |_| Err("no".into())), Err("no".into()));
    }

    #[test]
    fn a_file_is_found_beside_its_sheet() {
        assert_eq!(beside("look.css", "./a.svg"), "a.svg");
        assert_eq!(beside("css/look.css", "../img/./a.svg"), "img/a.svg");
        assert_eq!(beside("css/look.css", "../../img/a.svg"), "../img/a.svg");
        assert_eq!(beside("look.css", "../../a.svg"), "../../a.svg");
        assert_eq!(beside("../look.css", "../a.svg"), "../../a.svg");
    }

    fn joined(sheets: &[(&str, &str)]) -> Result<String, String> {
        let sheets: Vec<(&str, &[u8])> = sheets.iter().map(|(name, text)| (*name, text.as_bytes())).collect();
        join("site/all.css", &sheets).map(|bytes| String::from_utf8(bytes).unwrap())
    }

    fn one(name: &str, text: &str) -> Result<String, String> {
        joined(&[(name, text)]).map(|text| text.strip_suffix('\n').unwrap().to_owned())
    }

    #[test]
    fn sheets_are_joined_in_their_order_a_line_apart() {
        assert_eq!(
            joined(&[("a.css", "a { color: red }"), ("b.css", "b { color: blue }")]).unwrap(),
            "a { color: red }\nb { color: blue }\n"
        );
    }

    #[test]
    fn relative_urls_become_relative_to_the_bundle_in_every_form() {
        assert_eq!(
            one(
                "widgets/look.css",
                "@font-face { src: url(fonts/a.woff2) format(\"woff2\"), url( 'fonts/b.woff' ) }\n\
                 a { background: URL(\"img/x.svg#icon\") }\n\
                 b { background: image-set(\"x.png\" 1x, url(y.png) 2x) }\n\
                 c { background: -webkit-image-set('z.png' 1x) }"
            )
            .unwrap(),
            "@font-face { src: url(../widgets/fonts/a.woff2) format(\"woff2\"), url('../widgets/fonts/b.woff') }\n\
             a { background: url(\"../widgets/img/x.svg#icon\") }\n\
             b { background: image-set(\"../widgets/x.png\" 1x, url(../widgets/y.png) 2x) }\n\
             c { background: -webkit-image-set('../widgets/z.png' 1x) }"
        );
    }

    #[test]
    fn other_urls_and_strings_stay_as_they_are() {
        let text = "a::before { content: \"url(x.png)\"; background: url(data:image/png;base64,AAAA) }\n\
                    b { background: url(https://example.com/x.png), url(/site/y.png), url(//cdn.example/z.png) }\n\
                    c { mask: url(#mask); font-family: 'image-set' }\n\
                    /* url(old.png) */ d { background: myurl(1) }";
        assert_eq!(one("widgets/look.css", text).unwrap(), text);
    }

    #[test]
    fn dot_segments_are_removed_and_none_climbs_above_the_root() {
        assert_eq!(
            one("widgets/sub/look.css", "a { b: url(./x/../y/./z.png?v=1#f) }").unwrap(),
            "a { b: url(../widgets/sub/y/z.png?v=1#f) }"
        );
        assert_eq!(
            one("widgets/look.css", "a { b: url(../shared/x.png) }").unwrap(),
            "a { b: url(../shared/x.png) }"
        );
        assert_eq!(
            one("widgets/look.css", "a { b: url(%2E%2e/x.png) }").unwrap(),
            "a { b: url(../x.png) }"
        );
        assert_eq!(one("look.css", "a { b: url(x/..) }").unwrap(), "a { b: url(../) }");

        for climbing in ["../../x.png", "../%2e%2e/x.png", "a/../../../x.png"] {
            let problem = one("widgets/look.css", &format!("a {{ b: url({climbing}) }}")).unwrap_err();
            assert!(problem.contains("climbs above /_bails/"), "{problem}");
        }
        let problem = one("look.css", "a { b: image-set('../x.png' 1x) }").unwrap_err();
        assert!(problem.contains("climbs above"), "{problem}");
    }

    #[test]
    fn a_url_is_relative_to_the_bundles_folder_wherever_it_is() {
        let sheet: &[u8] = b"a { b: url(fonts/a.woff2) }";
        let as_in = |bundle: &str, name: &str| {
            String::from_utf8(join(bundle, &[(name, sheet)]).unwrap())
                .unwrap()
                .trim_end()
                .to_owned()
        };
        assert_eq!(
            as_in("widgets/all.css", "widgets/look.css"),
            "a { b: url(fonts/a.woff2) }"
        );
        assert_eq!(
            as_in("all.css", "widgets/look.css"),
            "a { b: url(widgets/fonts/a.woff2) }"
        );
        assert_eq!(
            as_in("site/css/all.css", "widgets/look.css"),
            "a { b: url(../../widgets/fonts/a.woff2) }"
        );
        assert_eq!(
            as_in("widgets/fonts/all.css", "widgets/look.css"),
            "a { b: url(a.woff2) }"
        );
        assert_eq!(
            as_in("widgets/sub/all.css", "widgets/look.css"),
            "a { b: url(../fonts/a.woff2) }"
        );
        assert_eq!(as_in("site/all.css", "look.css"), "a { b: url(../fonts/a.woff2) }");
        // A folder is never written empty, and a first segment with a `:` never reads as a scheme.
        let folder: &[u8] = b"a { b: url(./) } c { d: url(x/a:b.png) }";
        let written = String::from_utf8(join("widgets/all.css", &[("widgets/look.css", folder)]).unwrap()).unwrap();
        assert_eq!(written.trim_end(), "a { b: url(./) } c { d: url(x/a:b.png) }");
        let colon: &[u8] = b"a { b: url(../site/a:b.png) }";
        let written = String::from_utf8(join("site/all.css", &[("widgets/look.css", colon)]).unwrap()).unwrap();
        assert_eq!(written.trim_end(), "a { b: url(./a:b.png) }");
    }

    #[test]
    fn a_url_with_a_backslash_or_a_control_character_is_refused() {
        for url in [
            "url(a\\)b.png)",
            "url('a\\'b.png')",
            "url('a\u{1}b.png')",
            "url(\"a\u{7f}\")",
        ] {
            let problem = one("look.css", &format!("a {{ b: {url} }}")).unwrap_err();
            assert!(
                problem.contains("with a backslash or a control character"),
                "{url}: {problem}"
            );
        }
    }

    #[test]
    fn a_leading_utf8_charset_is_dropped_and_any_other_refused() {
        assert_eq!(
            joined(&[("a.css", "a {}"), ("b.css", "\u{feff}@charset \"UTF-8\";\nb {}")]).unwrap(),
            "a {}\n\nb {}\n"
        );
        assert!(
            one("a.css", "@charset \"iso-8859-15\";")
                .unwrap_err()
                .contains("not UTF-8")
        );
        assert!(
            one("a.css", "a {} @charset \"utf-8\";")
                .unwrap_err()
                .contains("past its start")
        );
    }

    #[test]
    fn imports_and_namespaces_past_the_first_sheet_are_refused() {
        assert!(one("a.css", "@import url(b.css);").unwrap_err().contains("@import"));
        assert!(one("a.css", "@IMPORT 'b.css';").unwrap_err().contains("@import"));
        assert!(
            joined(&[
                ("a.css", "@namespace svg url(http://www.w3.org/2000/svg);"),
                ("b.css", "")
            ])
            .is_ok()
        );
        let problem = joined(&[("a.css", ""), ("b.css", "@namespace svg url(x);")]).unwrap_err();
        assert!(problem.starts_with("`b.css` has an `@namespace`"), "{problem}");
    }

    #[test]
    fn source_map_comments_are_dropped() {
        assert_eq!(
            one(
                "a.css",
                "a {} /* keep */\n/*# sourceMappingURL=a.css.map */\n/*@ sourceURL=a.css */"
            )
            .unwrap(),
            "a {} /* keep */\n\n"
        );
    }

    #[test]
    fn a_sheet_must_end_where_it_started() {
        for (text, problem) in [
            ("a { color: red", "ends inside a block"),
            ("a { b: c } }", "closes no block"),
            ("/* a", "ends inside a comment"),
            ("a { content: \"b }", "ends inside a string"),
            ("a { content: \"b\n\" }", "runs past its line"),
            ("a { b: calc(1px + 2px }", "ends inside a parenthesis"),
            ("a { b: url(x.png }", "does not end"),
            ("a { b: url(x\"y) }", "unquoted"),
        ] {
            let found = one("a.css", text).unwrap_err();
            assert!(found.contains(problem), "{text:?}: {found}");
        }
    }

    #[test]
    fn escapes_hide_what_they_escape() {
        for text in [
            ".a\\{ { content: \"\\\"}\" } .b\\(c {}",
            ".a\\é{}",
            ".a\\\u{1F600}b, .c\\31 23 {}",
            ".md\\:flex:is(.x) {} .w-\\[calc\\(100\\%-2rem\\)\\] {}",
            "a { content: \"b\\\r\nc\" }",
            "a {}\\",
            "a {}\\\n",
        ] {
            assert_eq!(one("a.css", text).unwrap(), text, "{text:?}");
        }
    }

    #[test]
    fn a_function_or_an_at_rule_named_with_an_escape_is_refused() {
        for text in [
            "a { b: \\75 rl(img.png) }",
            "a { b: u\\rl(img.png) }",
            "a { b: image-s\\65 t('x.png' 1x) }",
        ] {
            let problem = one("widgets/a.css", text).unwrap_err();
            assert!(problem.contains("has an escaped function name"), "{text:?}: {problem}");
        }
        for text in [
            "@\\69mport url(b.css);",
            "@\\69 mport 'b.css';",
            "@n\\amespace x url(y);",
        ] {
            let problem = one("a.css", text).unwrap_err();
            assert!(problem.contains("has an escaped at-rule name"), "{text:?}: {problem}");
        }
    }

    #[test]
    fn a_sheet_that_is_not_utf8_is_refused() {
        assert_eq!(
            join("all.css", &[("a.css", b"a { b: \xff }")]).unwrap_err(),
            "`a.css` is not UTF-8"
        );
    }
}
