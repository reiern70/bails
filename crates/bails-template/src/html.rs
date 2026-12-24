//! A small HTML parser for templates.
//!
//! It reads tags, attributes, text, comments, doctypes, CDATA, void elements and the raw text of `<script>`, `<style>`,
//! `<textarea>` and `<title>`, keeping the byte offsets of everything so the template's static chunks can be copied as
//! they were written. In the text of `<title>` and `<textarea>` it reads `<bails:message>`s too, so a template can
//! write its title in the page's language. It is stricter than a browser: every element but the void ones must be closed explicitly and
//! in order, since the template macro must know where each element ends, and a comment must end where a browser ends
//! it (#322).

/// A parse error at a byte offset of the source.
#[derive(Debug, PartialEq, Eq)]
pub struct Error {
    /// The byte offset in the source.
    pub offset: usize,
    /// What is wrong.
    pub message: String,
}

impl Error {
    fn at(offset: usize, message: impl Into<String>) -> Self {
        Self {
            offset,
            message: message.into(),
        }
    }
}

/// A node of the parsed tree.
#[derive(Debug)]
pub enum Node {
    /// Text, comments, doctypes, CDATA: `source[start..end]`.
    Text {
        /// Where it starts.
        start: usize,
        /// Where it ends.
        end: usize,
    },
    /// An element.
    Element(Element),
}

/// An element, with the spans of its tags.
#[derive(Debug)]
pub struct Element {
    /// The name as written.
    pub name: String,
    /// The offset of the `<` of the start tag.
    pub start: usize,
    /// The offset just after the `>` of the start tag.
    pub start_tag_end: usize,
    /// The attributes, in the order written.
    pub attributes: Vec<Attribute>,
    /// Written `<x/>`.
    pub self_closing: bool,
    /// A void element, such as `<input>`, with no end tag.
    pub void: bool,
    /// What it holds.
    pub children: Vec<Node>,
    /// The span of the end tag, `</x>`; `None` for void and self-closing elements.
    pub end_tag: Option<(usize, usize)>,
}

/// An attribute, as written.
#[derive(Debug)]
pub struct Attribute {
    /// The name as written.
    pub name: String,
    /// The value between the quotes, or unquoted; `None` for an attribute without a value.
    pub value: Option<String>,
    /// Whether the value was written between single quotes.
    pub single_quoted: bool,
    /// The offset of its name.
    pub offset: usize,
    /// The offset just after it: after its value, or its name when it has none.
    pub end: usize,
}

impl Element {
    /// Whether the element is named `name`, compared without case.
    pub fn is(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }
}

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr",
];
const RAW_TEXT: &[&str] = &["script", "style", "textarea", "title"];
/// The raw text elements whose text is text, not code: the `<bails:message>`s in them are read.
const ESCAPABLE_RAW_TEXT: &[&str] = &["textarea", "title"];
const MESSAGE: &str = "bails:message";

fn is_one_of(name: &str, names: &[&str]) -> bool {
    names.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// The line and column, from 1, of a byte offset.
pub fn line_column(source: &str, offset: usize) -> (usize, usize) {
    let before = &source[..offset.min(source.len())];
    let line = before.matches('\n').count() + 1;
    let column = before
        .rfind('\n')
        .map_or(before, |at| &before[at + 1..])
        .chars()
        .count()
        + 1;
    (line, column)
}

/// Where the comment that starts at `at`, with `<!--`, ends: just after its `-->`. A comment a browser ends elsewhere
/// is refused (#322): `<!-->` and `<!--->`, which it ends at their `>`, and one holding `--!>`, which it ends there,
/// since the template would hold, as text a browser shows, what Bails reads as the comment's. One that is never closed
/// is refused too.
pub fn comment_end(source: &str, at: usize) -> Result<usize, Error> {
    let from = at + "<!--".len();
    let rest = &source[from..];
    if rest.starts_with('>') || rest.starts_with("->") {
        return Err(Error::at(
            at,
            "a browser ends a comment written `<!-->` or `<!--->` at its `>`: write an empty one `<!---->`",
        ));
    }
    let end = rest.find("-->");
    if let Some(bang) = rest.find("--!>").filter(|bang| end.is_none_or(|end| *bang < end)) {
        return Err(Error::at(
            from + bang,
            "a browser ends a comment at `--!>`, and shows what follows: end it with `-->`",
        ));
    }
    end.map(|end| from + end + "-->".len())
        .ok_or_else(|| Error::at(at, "the comment is never closed: no `-->`"))
}

/// The rules a template is read by (#1591).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Syntax {
    /// Those of HTML, whatever the file's extension, but for the ones of XML.
    Html,
    /// Those of XML, for a file named `.xml` or `.svg`.
    Xml,
}

impl Syntax {
    /// The rules for the file `name`: `feed.xml`, `templates/chart.svg`, `home.html`.
    pub fn of(name: &str) -> Self {
        match name.rsplit_once('.') {
            Some((_, extension)) if is_one_of(extension, &["xml", "svg"]) => Self::Xml,
            _ => Self::Html,
        }
    }
}

/// Parses a template of HTML into its top-level nodes.
pub fn parse(source: &str) -> Result<Vec<Node>, Error> {
    Parser::new(source, false).run()
}

/// Parses a template of XML into its top-level nodes (#1591): one element, with comments, processing instructions, the
/// XML declaration and a `<!DOCTYPE>` around it.
///
/// It refuses what an XML reader would: an element left open, `<br>` too, names that differ in case, an attribute
/// without a quoted value, a `<` or a `&` that starts nothing, an entity that is not one of XML's five, and a character
/// XML has no place for. A `<!DOCTYPE>` that declares entities is refused too.
pub fn parse_xml(source: &str) -> Result<Vec<Node>, Error> {
    if let Some((at, c)) = source.char_indices().find(|(_, c)| !is_xml_char(*c)) {
        return Err(Error::at(
            at,
            format!("XML cannot hold the character U+{:04X}", u32::from(c)),
        ));
    }
    Parser::new(source, true).run()
}

/// Whether XML 1.0 can hold `c`, written as it is or as a reference.
pub fn is_xml_char(c: char) -> bool {
    !matches!(c, '\0'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x1f' | '\u{fffe}' | '\u{ffff}')
}

fn is_xml_name(name: &str) -> bool {
    let starts = |c: char| c.is_ascii_alphabetic() || c == '_' || c == ':' || (!c.is_ascii() && c.is_alphabetic());
    name.starts_with(starts)
        && name
            .chars()
            .all(|c| starts(c) || c.is_ascii_digit() || c == '-' || c == '.' || (!c.is_ascii() && c.is_alphanumeric()))
}

/// Whether `reference`, what is between a `&` and its `;`, is a character's or one of XML's five entities.
fn is_xml_reference(reference: &str) -> bool {
    let Some(number) = reference.strip_prefix('#') else {
        return ["amp", "lt", "gt", "quot", "apos"].contains(&reference);
    };
    let (digits, radix) = number.strip_prefix('x').map_or((number, 10), |hex| (hex, 16));
    digits.chars().all(|c| c.is_digit(radix))
        && u32::from_str_radix(digits, radix)
            .ok()
            .and_then(char::from_u32)
            .is_some_and(is_xml_char)
}

/// The start tags of `fragment`, a piece of a template that may open elements it does not close and close some it did
/// not open, as the static start of a body does (#437), in order, without children. Comments, declarations, CDATA,
/// attribute values and the raw text of `<script>`, `<style>`, `<textarea>` and `<title>` hide tags as [`parse`] reads
/// them; a raw-text element the fragment does not close holds the rest of it.
pub fn start_tags(fragment: &str) -> Result<Vec<Element>, Error> {
    let mut parser = Parser::new(fragment, false);
    let mut tags = Vec::new();
    while let Some(at) = fragment[parser.pos..].find('<').map(|at| parser.pos + at) {
        let rest = &fragment[at..];
        if rest.starts_with("<!--") {
            parser.pos = comment_end(fragment, at)?;
        } else if rest.starts_with("<![CDATA[") {
            parser.pos = parser.skip_past(at + 9, "]]>", at, "the CDATA section is never closed: no `]]>`")?;
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            parser.pos = parser.skip_past(at + 2, ">", at, "the declaration is never closed: no `>`")?;
        } else if parser.bytes.get(at + 1).is_some_and(u8::is_ascii_alphabetic) {
            let (name, attributes, self_closing) = parser.tag(at)?;
            let void = is_one_of(&name, VOID);
            let raw = !void && !self_closing && is_one_of(&name, RAW_TEXT);
            let start_tag_end = parser.pos;
            tags.push(Element {
                name,
                start: at,
                start_tag_end,
                attributes,
                self_closing,
                void,
                children: Vec::new(),
                end_tag: None,
            });
            if raw {
                let name = &tags[tags.len() - 1].name;
                match parser.raw_text_end(start_tag_end, name) {
                    Some(end) => parser.pos = end + 2,
                    None => break,
                }
            }
        } else {
            // An end tag, whose name and `>` hold no `<`, or a `<` that starts no tag.
            parser.pos = at + 1;
        }
    }
    Ok(tags)
}

struct Parser<'s> {
    source: &'s str,
    /// Whether the rules are those of XML (#1591).
    xml: bool,
    bytes: &'s [u8],
    pos: usize,
    text_start: usize,
    stack: Vec<Element>,
    roots: Vec<Node>,
}

impl<'s> Parser<'s> {
    fn new(source: &'s str, xml: bool) -> Self {
        Self {
            source,
            xml,
            bytes: source.as_bytes(),
            pos: 0,
            text_start: 0,
            stack: Vec::new(),
            roots: Vec::new(),
        }
    }

    fn run(mut self) -> Result<Vec<Node>, Error> {
        while let Some(at) = self.source[self.pos..].find('<').map(|at| self.pos + at) {
            if self.xml {
                self.xml_text(self.pos, at)?;
            }
            self.pos = at;
            let rest = &self.source[at..];
            if self.xml && !rest.starts_with("</") {
                self.xml_markup(at)?;
            } else if rest.starts_with("<!--") {
                self.pos = comment_end(self.source, at)?;
            } else if rest.starts_with("<![CDATA[") {
                self.pos = self.skip_past(at + 9, "]]>", at, "the CDATA section is never closed: no `]]>`")?;
            } else if rest.starts_with("<!") || rest.starts_with("<?") {
                self.pos = self.skip_past(at + 2, ">", at, "the declaration is never closed: no `>`")?;
            } else if rest.starts_with("</") {
                self.end_tag(at)?;
            } else if self.bytes.get(at + 1).is_some_and(u8::is_ascii_alphabetic) {
                self.start_tag(at)?;
            } else {
                // A `<` that starts no tag is text, as in `a < b`.
                self.pos = at + 1;
            }
        }
        if self.xml {
            self.xml_text(self.pos, self.source.len())?;
        }
        self.pos = self.source.len();
        self.flush_text(self.source.len());
        if let Some(open) = self.stack.pop() {
            return Err(Error::at(open.start, format!("<{}> is never closed", open.name)));
        }
        if self.xml && !self.has_root() {
            return Err(Error::at(
                0,
                "an XML template holds one element, with all the others in it",
            ));
        }
        Ok(self.roots)
    }

    /// Reads what starts at `at` with a `<` that is no end tag's, by the rules of XML (#1591).
    fn xml_markup(&mut self, at: usize) -> Result<(), Error> {
        let rest = &self.source[at..];
        if rest.starts_with("<!--") {
            let from = at + "<!--".len();
            let end = self.skip_past(from, "-->", at, "the comment is never closed: no `-->`")?;
            // With the first `-` of its `-->`, since a comment ends in no `--->` either.
            if let Some(dashes) = self.source[from..end - "->".len()].find("--") {
                return Err(Error::at(from + dashes, "a comment in XML holds no `--`"));
            }
            self.pos = end;
        } else if rest.starts_with("<![CDATA[") {
            if self.stack.is_empty() {
                return Err(Error::at(at, "XML has no text outside its one element"));
            }
            self.pos = self.skip_past(at + 9, "]]>", at, "the CDATA section is never closed: no `]]>`")?;
        } else if rest.starts_with("<!DOCTYPE") {
            if self.has_root() || !self.stack.is_empty() {
                return Err(Error::at(at, "the <!DOCTYPE> goes before the element"));
            }
            self.pos = self.skip_past(at + 2, ">", at, "the declaration is never closed: no `>`")?;
            if self.source[at..self.pos].contains('[') {
                return Err(Error::at(
                    at,
                    "a <!DOCTYPE> in a template declares nothing of its own: no `[`",
                ));
            }
        } else if rest.starts_with("<!") {
            return Err(Error::at(
                at,
                "XML has only comments, CDATA sections and a <!DOCTYPE> that start with `<!`",
            ));
        } else if rest.starts_with("<?") {
            let end = self.skip_past(at + 2, "?>", at, "the processing instruction is never closed: no `?>`")?;
            let data = &self.source[at + 2..end - 2];
            let target = data.split(|c: char| c.is_ascii_whitespace()).next().unwrap_or("");
            if target.eq_ignore_ascii_case("xml") {
                if at > 0 || target != "xml" {
                    return Err(Error::at(
                        at,
                        "the XML declaration, `<?xml …?>`, goes at the very start of the file",
                    ));
                }
                self.xml_declaration(end - 2)?;
            } else if !is_xml_name(target) {
                return Err(Error::at(
                    at,
                    "a processing instruction starts with its name: `<?name …?>`",
                ));
            }
            self.pos = end;
        } else {
            if self.stack.is_empty() && self.has_root() {
                return Err(Error::at(
                    at,
                    "XML has one element with all the others in it: put a template of several in a <bails:panel>",
                ));
            }
            self.start_tag(at)?;
        }
        Ok(())
    }

    /// Checks the XML declaration at the start, whose `?>` is at `end`: of version 1.0 and in UTF-8, as Bails writes.
    fn xml_declaration(&mut self, end: usize) -> Result<(), Error> {
        self.pos = "<?xml".len();
        let mut names = Vec::new();
        loop {
            self.skip_whitespace();
            if self.pos >= end {
                break;
            }
            let attribute = self.attribute("?xml")?;
            let value = attribute.value.as_deref().unwrap_or("");
            let problem = match attribute.name.as_str() {
                "version" if value == "1.0" => None,
                "version" => Some("Bails writes XML 1.0: `version=\"1.0\"`"),
                "encoding" if value.eq_ignore_ascii_case("utf-8") => None,
                "encoding" => Some("Bails writes UTF-8: `encoding=\"UTF-8\"`"),
                "standalone" if value == "yes" || value == "no" => None,
                _ => Some("the XML declaration has a `version`, an `encoding` and a `standalone`, `yes` or `no`"),
            };
            if let Some(problem) = problem {
                return Err(Error::at(attribute.offset, problem));
            }
            names.push(attribute.name);
        }
        let place = |name: &String| {
            ["version", "encoding", "standalone"]
                .iter()
                .position(|known| known == name)
        };
        if names.first().and_then(place) != Some(0) || !names.is_sorted_by(|a, b| place(a) < place(b)) {
            return Err(Error::at(
                0,
                "the XML declaration starts with its `version`, then has its `encoding` and its `standalone`, once each, \
                 if any",
            ));
        }
        Ok(())
    }

    /// Checks the text from `start` to `end`, between two tags, by the rules of XML (#1591).
    fn xml_text(&self, start: usize, end: usize) -> Result<(), Error> {
        let text = &self.source[start..end];
        if self.stack.is_empty()
            && let Some(at) = text.find(|c: char| !c.is_ascii_whitespace())
        {
            return Err(Error::at(start + at, "XML has no text outside its one element"));
        }
        if let Some(at) = text.find("]]>") {
            return Err(Error::at(start + at, "text in XML holds no `]]>`: write `]]&gt;`"));
        }
        self.xml_references(start, end)
    }

    /// Checks that each `&` from `start` to `end` starts a reference XML knows.
    fn xml_references(&self, start: usize, end: usize) -> Result<(), Error> {
        for (at, _) in self.source[start..end].match_indices('&') {
            let rest = &self.source[start + at + 1..end];
            let reference = rest.split_once(';').map(|(reference, _)| reference);
            if !reference.is_some_and(is_xml_reference) {
                return Err(Error::at(
                    start + at,
                    "a `&` in XML starts `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;` or a character's number, as \
                     `&#160;`: write `&amp;` for the character itself",
                ));
            }
        }
        Ok(())
    }

    /// Whether an element at the top was read to its end.
    fn has_root(&self) -> bool {
        self.roots.iter().any(|node| matches!(node, Node::Element(_)))
    }

    fn skip_past(&self, from: usize, end: &str, start: usize, message: &str) -> Result<usize, Error> {
        self.source[from..]
            .find(end)
            .map(|at| from + at + end.len())
            .ok_or_else(|| Error::at(start, message))
    }

    fn flush_text(&mut self, end: usize) {
        if self.text_start < end {
            let text = Node::Text {
                start: self.text_start,
                end,
            };
            self.add(text);
        }
        self.text_start = end;
    }

    fn add(&mut self, node: Node) {
        match self.stack.last_mut() {
            Some(parent) => parent.children.push(node),
            None => self.roots.push(node),
        }
    }

    fn name_end(&self, from: usize) -> usize {
        self.source[from..]
            .find(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>' || c == '<')
            .map_or(self.source.len(), |at| from + at)
    }

    fn skip_whitespace(&mut self) {
        while self.bytes.get(self.pos).is_some_and(u8::is_ascii_whitespace) {
            self.pos += 1;
        }
    }

    fn end_tag(&mut self, at: usize) -> Result<(), Error> {
        let name_start = at + 2;
        let name_end = self.name_end(name_start);
        let name = &self.source[name_start..name_end];
        if name.is_empty() {
            return Err(Error::at(at, "an end tag without a name"));
        }
        self.pos = name_end;
        self.skip_whitespace();
        if self.bytes.get(self.pos) != Some(&b'>') {
            return Err(Error::at(at, format!("the end tag </{name}> is not closed with `>`")));
        }
        self.pos += 1;
        self.flush_text(at);
        let Some(mut open) = self.stack.pop() else {
            return Err(Error::at(at, format!("</{name}> closes no element")));
        };
        let closes = if self.xml { open.name == name } else { open.is(name) };
        if !closes {
            let (line, column) = line_column(self.source, open.start);
            return Err(Error::at(
                at,
                format!(
                    "</{name}> closes <{}> of line {line}, column {column}: close it first",
                    open.name
                ),
            ));
        }
        open.end_tag = Some((at, self.pos));
        self.text_start = self.pos;
        self.add(Node::Element(open));
        Ok(())
    }

    fn start_tag(&mut self, at: usize) -> Result<(), Error> {
        let (name, attributes, self_closing) = self.tag(at)?;
        self.flush_text(at);
        let void = !self.xml && is_one_of(&name, VOID);
        let mut element = Element {
            name,
            start: at,
            start_tag_end: self.pos,
            attributes,
            self_closing,
            void,
            children: Vec::new(),
            end_tag: None,
        };
        self.text_start = self.pos;
        if void || self_closing {
            self.add(Node::Element(element));
        } else if !self.xml && is_one_of(&element.name, RAW_TEXT) {
            let content_start = self.pos;
            let end = self
                .raw_text_end(content_start, &element.name)
                .ok_or_else(|| Error::at(at, format!("<{}> is never closed", element.name)))?;
            if is_one_of(&element.name, ESCAPABLE_RAW_TEXT) {
                element.children = self.escapable_raw_text(content_start, end)?;
            } else if content_start < end {
                element.children.push(Node::Text {
                    start: content_start,
                    end,
                });
            }
            self.text_start = end;
            self.pos = end;
            self.stack.push(element);
            self.end_tag(end)?;
        } else {
            self.stack.push(element);
        }
        Ok(())
    }

    /// Reads a start tag at `at`, up to its `>`: its name, its attributes and whether it is written `<x/>`.
    fn tag(&mut self, at: usize) -> Result<(String, Vec<Attribute>, bool), Error> {
        let name_end = self.name_end(at + 1);
        let name = self.source[at + 1..name_end].to_owned();
        if self.xml && !is_xml_name(&name) {
            return Err(Error::at(
                at,
                "a `<` in XML starts a tag with a name: write `&lt;` for the character itself",
            ));
        }
        self.pos = name_end;
        let mut attributes: Vec<Attribute> = Vec::new();
        let self_closing = loop {
            let before = self.pos;
            self.skip_whitespace();
            match self.bytes.get(self.pos) {
                None | Some(b'<') => {
                    return Err(Error::at(at, format!("the start tag <{name}> is not closed with `>`")));
                }
                Some(b'>') => {
                    self.pos += 1;
                    break false;
                }
                Some(b'/') if self.bytes.get(self.pos + 1) == Some(&b'>') => {
                    self.pos += 2;
                    break true;
                }
                Some(b'/') => return Err(Error::at(self.pos, format!("a stray `/` in the start tag <{name}>"))),
                Some(_) => {
                    if self.xml && self.pos == before {
                        return Err(Error::at(
                            self.pos,
                            format!("the attributes of <{name}> need a space between them"),
                        ));
                    }
                    let attribute = self.attribute(&name)?;
                    let twice = |a: &Attribute| match self.xml {
                        true => a.name == attribute.name,
                        false => a.name.eq_ignore_ascii_case(&attribute.name),
                    };
                    if attributes.iter().any(twice) {
                        return Err(Error::at(
                            attribute.offset,
                            format!("the attribute `{}` appears twice in <{name}>", attribute.name),
                        ));
                    }
                    attributes.push(attribute);
                }
            }
        };
        Ok((name, attributes, self_closing))
    }

    /// The nodes of the text of a `<title>` or a `<textarea>`, from `start` to `end`: the `<bails:message>`s, each
    /// with its text, and the text around them.
    fn escapable_raw_text(&mut self, start: usize, end: usize) -> Result<Vec<Node>, Error> {
        let lower = self.source[..end].to_ascii_lowercase();
        let open = format!("<{MESSAGE}");
        let close = format!("</{MESSAGE}");
        let mut nodes = Vec::new();
        let mut text_start = start;
        let mut search = start;
        while let Some(at) = lower[search..].find(&open).map(|at| search + at) {
            let after = lower.as_bytes().get(at + open.len());
            if !after.is_some_and(|b| b.is_ascii_whitespace() || *b == b'/' || *b == b'>') {
                search = at + 1;
                continue;
            }
            if text_start < at {
                nodes.push(Node::Text {
                    start: text_start,
                    end: at,
                });
            }
            let (name, attributes, self_closing) = self.tag(at)?;
            if self.pos > end {
                return Err(Error::at(at, format!("the start tag <{name}> is not closed with `>`")));
            }
            let mut element = Element {
                name,
                start: at,
                start_tag_end: self.pos,
                attributes,
                self_closing,
                void: false,
                children: Vec::new(),
                end_tag: None,
            };
            if !self_closing {
                let content_start = self.pos;
                let end_tag = lower[content_start..]
                    .find(&close)
                    .map(|found| content_start + found)
                    .ok_or_else(|| Error::at(at, format!("<{}> is never closed", element.name)))?;
                if content_start < end_tag {
                    element.children.push(Node::Text {
                        start: content_start,
                        end: end_tag,
                    });
                }
                self.pos = end_tag + close.len();
                self.skip_whitespace();
                if self.pos >= end || self.bytes.get(self.pos) != Some(&b'>') {
                    return Err(Error::at(
                        end_tag,
                        format!("the end tag </{}> is not closed with `>`", element.name),
                    ));
                }
                self.pos += 1;
                element.end_tag = Some((end_tag, self.pos));
            }
            nodes.push(Node::Element(element));
            text_start = self.pos;
            search = self.pos;
        }
        if text_start < end {
            nodes.push(Node::Text { start: text_start, end });
        }
        Ok(nodes)
    }

    /// Where the end tag of a raw-text element starts: the first `</name` followed by whitespace, `/` or `>`.
    fn raw_text_end(&self, from: usize, name: &str) -> Option<usize> {
        let lower = self.source[from..].to_ascii_lowercase();
        let needle = format!("</{}", name.to_ascii_lowercase());
        let mut search = 0;
        while let Some(at) = lower[search..].find(&needle).map(|at| search + at) {
            let after = lower.as_bytes().get(at + needle.len());
            if after.is_none_or(|b| b.is_ascii_whitespace() || *b == b'/' || *b == b'>') {
                return Some(from + at);
            }
            search = at + 1;
        }
        None
    }

    fn attribute(&mut self, tag: &str) -> Result<Attribute, Error> {
        let offset = self.pos;
        let name_end = self.source[offset..]
            .find(|c: char| c.is_ascii_whitespace() || matches!(c, '=' | '>' | '/' | '<' | '"' | '\''))
            .map_or(self.source.len(), |at| offset + at);
        if name_end == offset {
            let c = self.source[offset..].chars().next().unwrap_or(' ');
            return Err(Error::at(
                offset,
                format!("an unexpected `{c}` in the start tag <{tag}>"),
            ));
        }
        let name = self.source[offset..name_end].to_owned();
        if self.xml && !is_xml_name(&name) {
            return Err(Error::at(
                offset,
                format!("`{name}` in <{tag}> is no attribute's name in XML"),
            ));
        }
        self.pos = name_end;
        self.skip_whitespace();
        if self.bytes.get(self.pos) != Some(&b'=') {
            if self.xml {
                return Err(Error::at(
                    offset,
                    format!("the attribute `{name}` in <{tag}> needs a value in XML: `{name}=\"\"`"),
                ));
            }
            return Ok(Attribute {
                name,
                value: None,
                single_quoted: false,
                offset,
                end: name_end,
            });
        }
        self.pos += 1;
        self.skip_whitespace();
        let (value, single_quoted) = match self.bytes.get(self.pos) {
            Some(quote @ (b'"' | b'\'')) => {
                let quote = *quote as char;
                let value_start = self.pos + 1;
                let value_end = self.source[value_start..]
                    .find(quote)
                    .map(|at| value_start + at)
                    .ok_or_else(|| {
                        Error::at(
                            offset,
                            format!("the value of `{name}` in <{tag}> is never closed with {quote}"),
                        )
                    })?;
                if self.xml {
                    if let Some(at) = self.source[value_start..value_end].find('<') {
                        return Err(Error::at(
                            value_start + at,
                            format!("the value of `{name}` in <{tag}> holds a `<`: write `&lt;`"),
                        ));
                    }
                    self.xml_references(value_start, value_end)?;
                }
                self.pos = value_end + 1;
                (self.source[value_start..value_end].to_owned(), quote == '\'')
            }
            _ if self.xml => {
                return Err(Error::at(
                    offset,
                    format!("the value of `{name}` in <{tag}> needs quotes in XML"),
                ));
            }
            _ => {
                let value_start = self.pos;
                let value_end = self.source[value_start..]
                    .find(|c: char| c.is_ascii_whitespace() || c == '>')
                    .map_or(self.source.len(), |at| value_start + at);
                if value_end == value_start {
                    return Err(Error::at(
                        offset,
                        format!("the attribute `{name}` in <{tag}> has `=` but no value"),
                    ));
                }
                self.pos = value_end;
                (self.source[value_start..value_end].to_owned(), false)
            }
        };
        Ok(Attribute {
            name,
            value: Some(value),
            single_quoted,
            offset,
            end: self.pos,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(source: &str) -> (usize, usize, String) {
        let error = parse(source).expect_err("the source should be refused");
        let (line, column) = line_column(source, error.offset);
        (line, column, error.message)
    }

    fn element(nodes: &[Node], index: usize) -> &Element {
        match &nodes[index] {
            Node::Element(element) => element,
            Node::Text { .. } => panic!("node {index} is text"),
        }
    }

    #[test]
    fn elements_attributes_and_text_are_read_with_their_spans() {
        let source = r#"<p class="a" hidden data-x='1 "2"' n=3>Hi <b>there</b></p>"#;
        let nodes = parse(source).unwrap();

        assert_eq!(nodes.len(), 1);
        let p = element(&nodes, 0);
        assert_eq!(p.name, "p");
        let attributes: Vec<_> = p
            .attributes
            .iter()
            .map(|a| (a.name.as_str(), a.value.as_deref()))
            .collect();
        assert_eq!(
            attributes,
            [
                ("class", Some("a")),
                ("hidden", None),
                ("data-x", Some("1 \"2\"")),
                ("n", Some("3"))
            ]
        );
        assert!(p.attributes[2].single_quoted);
        assert_eq!(
            &source[p.start..p.start_tag_end],
            r#"<p class="a" hidden data-x='1 "2"' n=3>"#
        );
        let (end_start, end_end) = p.end_tag.unwrap();
        assert_eq!(&source[end_start..end_end], "</p>");
        assert_eq!(p.children.len(), 2);
        assert_eq!(element(&p.children, 1).name, "b");
    }

    #[test]
    fn void_and_self_closing_elements_need_no_end_tag() {
        let nodes = parse(r#"<div><input name="a"><br/><svg><path d="M0"/></svg></div>"#).unwrap();
        let div = element(&nodes, 0);

        assert!(element(&div.children, 0).void);
        assert!(element(&div.children, 1).self_closing);
        let svg = element(&div.children, 2);
        assert!(element(&svg.children, 0).self_closing);
    }

    #[test]
    fn comments_doctypes_cdata_and_raw_text_hide_tags() {
        let source = "<!DOCTYPE html><!-- <b> --><script>if (a < b && c > d) { x = '</div>'; }</script>\
                      <style>p > b {}</style><textarea><b></textarea><![CDATA[<i>]]> a < b";
        let nodes = parse(source).unwrap();

        let names: Vec<_> = nodes
            .iter()
            .filter_map(|node| match node {
                Node::Element(element) => Some(element.name.as_str()),
                Node::Text { .. } => None,
            })
            .collect();
        assert_eq!(names, ["script", "style", "textarea"]);
    }

    #[test]
    fn messages_are_read_in_titles_and_text_areas_but_not_in_scripts() {
        let source = "<title>Shop · <BAILS:MESSAGE key=\"title\">Orders <b></BAILS:MESSAGE ></title>\
                      <textarea><bails:message key=\"t\"/><bails:messages></textarea>\
                      <script>'<bails:message key=\"x\"/>'</script>";
        let nodes = parse(source).unwrap();

        let title = element(&nodes, 0);
        assert_eq!(title.children.len(), 2);
        let message = element(&title.children, 1);
        assert!(message.is("bails:message"));
        assert_eq!(message.attributes[0].value.as_deref(), Some("title"));
        let Node::Text { start, end } = message.children[0] else {
            panic!("the message holds text");
        };
        assert_eq!(&source[start..end], "Orders <b>");
        let (start, end) = message.end_tag.unwrap();
        assert_eq!(&source[start..end], "</BAILS:MESSAGE >");
        let textarea = element(&nodes, 1);
        assert!(element(&textarea.children, 0).self_closing);
        assert!(
            matches!(textarea.children[1], Node::Text { .. }),
            "<bails:messages> is text"
        );
        let script = element(&nodes, 2);
        assert!(matches!(script.children[..], [Node::Text { .. }]));
    }

    #[test]
    fn a_broken_message_in_a_title_is_refused() {
        assert_eq!(
            error("<title><bails:message key=\"a\">x</title>").2,
            "<bails:message> is never closed"
        );
        assert_eq!(
            error("<title><bails:message key=\"a></title>\"></title>").2,
            "the start tag <bails:message> is not closed with `>`"
        );
        assert_eq!(
            error("<title><bails:message key=\"a\">x</bails:message</title>").2,
            "the end tag </bails:message> is not closed with `>`"
        );
    }

    #[test]
    fn tag_names_match_without_case() {
        assert!(parse("<DIV><Span>x</SPAN></div>").is_ok());
    }

    #[test]
    fn an_unclosed_element_is_refused_where_it_opens() {
        assert_eq!(
            error("<div>\n  <p>text\n</div>").2,
            "</div> closes <p> of line 2, column 3: close it first"
        );
        assert_eq!(
            error("<div>\n  <p>text</p>"),
            (1, 1, "<div> is never closed".to_owned())
        );
    }

    #[test]
    fn an_end_tag_without_a_start_tag_is_refused() {
        assert_eq!(error("<p></p>\n</div>"), (2, 1, "</div> closes no element".to_owned()));
    }

    #[test]
    fn broken_tags_are_refused() {
        assert_eq!(
            error("<p class=\"a>text</p>").2,
            "the value of `class` in <p> is never closed with \""
        );
        assert_eq!(
            error("<p class=>x</p>").2,
            "the attribute `class` in <p> has `=` but no value"
        );
        assert_eq!(
            error("<p class=\"a\" class=\"b\">x</p>").2,
            "the attribute `class` appears twice in <p>"
        );
        assert_eq!(error("<p\n<b>").2, "the start tag <p> is not closed with `>`");
        assert_eq!(error("<!-- open").2, "the comment is never closed: no `-->`");
        assert_eq!(error("<script>x").2, "<script> is never closed");
        assert_eq!(error("</>").2, "an end tag without a name");
    }

    #[test]
    fn a_comment_a_browser_ends_elsewhere_is_refused() {
        let empty = "a browser ends a comment written `<!-->` or `<!--->` at its `>`: write an empty one `<!---->`";
        assert_eq!(error("<p>a</p>\n  <!-->b<p>c</p>-->"), (2, 3, empty.to_owned()));
        assert_eq!(error("<!--->b-->").2, empty);
        let bang = "a browser ends a comment at `--!>`, and shows what follows: end it with `-->`";
        assert_eq!(error("<!-- a --!> <b>x</b> -->"), (1, 8, bang.to_owned()));
        assert_eq!(error("<!-- a --!>").2, bang);
        assert_eq!(error("<!--> -->").2, empty);

        // An empty comment, dashes, a `--!>` after the comment's end, and one inside raw text, are read as a browser
        // reads them.
        for source in [
            "<!---->",
            "<!------>",
            "<!-- a --->",
            "<!-- a -- b <!-- c -->",
            "<!-- a --> --!>",
            "<script>'<!-->'; '--!>'</script>",
            "<p title=\"<!-->\">x</p>",
        ] {
            assert!(parse(source).is_ok(), "{source}");
        }
        let source = "<!-- a --->b";
        let nodes = parse(source).unwrap();
        let Node::Text { start, end } = nodes[0] else {
            panic!("a comment is text");
        };
        assert_eq!(comment_end(source, start), Ok(source.len() - 1));
        assert_eq!(&source[start..end], source);
    }

    #[test]
    fn the_start_tags_of_a_fragment_are_read_without_their_elements_closed() {
        let source = "</p><div class=\"a\"><h2 id='t' class=\"b c\">Hi <b>x</b></h2><!-- <i class=\"b\"> -->\
                      <input value='<h2 class=\"b\">'><textarea><h3 class=\"b\"></textarea><script>'<h4>'</script>\
                      <p>a < b";
        let tags = start_tags(source).unwrap();

        let names: Vec<_> = tags.iter().map(|tag| tag.name.as_str()).collect();
        assert_eq!(names, ["div", "h2", "b", "input", "textarea", "script", "p"]);
        let h2 = &tags[1];
        assert_eq!(&source[h2.start..h2.start_tag_end], "<h2 id='t' class=\"b c\">");
        assert_eq!(h2.attributes[0].value.as_deref(), Some("t"));
        assert!(tags[3].void);
        assert_eq!(tags[3].attributes[0].value.as_deref(), Some("<h2 class=\"b\">"));

        // A raw-text element left open holds the rest.
        let tags = start_tags("<div><textarea><h2 class=\"b\">").unwrap();
        assert_eq!(
            tags.iter().map(|tag| tag.name.as_str()).collect::<Vec<_>>(),
            ["div", "textarea"]
        );
        assert_eq!(
            start_tags("<p class=\"a>").unwrap_err().message,
            "the value of `class` in <p> is never closed with \""
        );
        assert_eq!(
            start_tags("<!-- open").unwrap_err().message,
            "the comment is never closed: no `-->`"
        );
    }

    #[test]
    fn lines_and_columns_count_from_one() {
        assert_eq!(line_column("ab\ncd", 0), (1, 1));
        assert_eq!(line_column("ab\ncd", 4), (2, 2));
        assert_eq!(line_column("ñb\ncd", 2), (1, 2));
    }

    #[test]
    fn a_file_is_read_as_xml_by_its_extension() {
        for name in ["feed.xml", "templates/chart.SVG", "feed.es.xml"] {
            assert_eq!(Syntax::of(name), Syntax::Xml, "{name}");
        }
        for name in ["home.html", "xml", "feed.xml.html"] {
            assert_eq!(Syntax::of(name), Syntax::Html, "{name}");
        }
    }

    #[test]
    fn xml_has_no_void_elements_nor_raw_text() {
        let source = "<?xml version=\"1.0\" encoding='utf-8'?>\n<?xml-stylesheet href=\"a.css\"?>\n<!DOCTYPE rss>\n\
                      <rss><link>https://a.example/?a=1&amp;b=&#xA0;</link><title><b/></title><Link/>\
                      <![CDATA[a < b & c]]><!-- a > b --></rss>\n";

        let nodes = parse_xml(source).unwrap();

        let rss = element(&nodes, 1);
        assert_eq!(rss.name, "rss");
        let link = element(&rss.children, 0);
        assert!(!link.void && link.end_tag.is_some());
        assert_eq!(element(&element(&rss.children, 1).children, 0).name, "b");
        assert!(element(&rss.children, 2).self_closing);
    }

    #[test]
    fn what_an_xml_reader_refuses_is_refused() {
        for (source, line, column, message) in [
            ("<a><br></a>", 1, 8, "</a> closes <br>"),
            ("<a></A>", 1, 4, "</A> closes <a>"),
            ("<a b></a>", 1, 4, "needs a value in XML"),
            ("<a b=c/>", 1, 4, "needs quotes in XML"),
            ("<a b='1'c='2'/>", 1, 9, "need a space between them"),
            ("<a b='1' b='2'/>", 1, 10, "appears twice"),
            ("<a b='x<y'/>", 1, 8, "write `&lt;`"),
            ("<a b='x&y'/>", 1, 8, "write `&amp;`"),
            ("<a>x&nbsp;</a>", 1, 5, "`&#160;`"),
            ("<a>&#0;</a>", 1, 4, "write `&amp;`"),
            ("<a>&#+65;</a>", 1, 4, "write `&amp;`"),
            ("<a>1 < 2</a>", 1, 6, "write `&lt;`"),
            ("<a>]]></a>", 1, 4, "`]]&gt;`"),
            ("<a>\u{1}</a>", 1, 4, "U+0001"),
            ("<a><!-- a -- b --></a>", 1, 11, "holds no `--`"),
            ("<a><!-- a ---></a>", 1, 11, "holds no `--`"),
            ("<a/>\n<b/>", 2, 1, "one element"),
            ("<a/>text", 1, 5, "no text outside"),
            ("<!-- nothing -->", 1, 1, "holds one element"),
            ("\n<?xml version='1.0'?><a/>", 2, 1, "at the very start"),
            ("<?xml version='1.1'?><a/>", 1, 7, "XML 1.0"),
            ("<?xml version='1.0' encoding='latin1'?><a/>", 1, 21, "UTF-8"),
            ("<?xml encoding='utf-8'?><a/>", 1, 1, "starts with its `version`"),
            ("<?xml version='1.0' version='1.0'?><a/>", 1, 1, "once each"),
            ("<!DOCTYPE a [<!ENTITY x 'y'>]><a/>", 1, 1, "declares nothing"),
            ("<a><!DOCTYPE a></a>", 1, 4, "goes before"),
        ] {
            let error = parse_xml(source).expect_err(source);
            assert_eq!(
                line_column(source, error.offset),
                (line, column),
                "{source}: {}",
                error.message
            );
            assert!(error.message.contains(message), "{source}: {}", error.message);
        }
    }

    #[test]
    fn attributes_that_differ_in_case_are_two_in_xml() {
        assert_eq!(element(&parse_xml("<a b='1' B='2'/>").unwrap(), 0).attributes.len(), 2);
    }
}
