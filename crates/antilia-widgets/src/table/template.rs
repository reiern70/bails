//! The templates of a table's cells, which the server fills for each row (#229): read once as the table renders, with
//! the elements that send a row's action found, then written for each row, its actions left out, disabled or linked,
//! and filled with its data.

use serde_json::Value;

/// The CSS class of the element of an action disabled on its row, as Advanced Widgets writes it.
pub(crate) const DISABLED_CLASS: &str = "ant-data-table-action-disabled";

/// The attribute of a check box that names the boolean field of the row it shows.
const CHECKED_FIELD: &str = "data-dt-checked";

/// The attribute of an action shown as plain text, with the value `text`, on a row it is hidden or disabled on.
pub(super) const UNAVAILABLE: &str = "data-dt-unavailable";

/// The suffix of the action a check box sends when it is unchecked, as Advanced Widgets names it.
pub(crate) const UNCHECKED_SUFFIX: &str = "_unchecked";

/// The elements that have no end tag.
pub(super) const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr",
];

/// A template of the cells of a column, read: its text, and the elements in it that send a row's action
/// (`data-dt-action`), whose attributes and content are written for each row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Template {
    pieces: Vec<Piece>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    /// Text and elements written as they are.
    Text(String),
    /// An element that sends a row's action.
    Action(Action),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Action {
    /// Its tag's name, in lower case.
    tag: String,
    /// The action it sends.
    action: String,
    /// Its attributes, as the template writes them.
    attributes: Vec<Attribute>,
    /// Whether its start tag ends with `/>`.
    self_closing: bool,
    /// What it holds, up to its end tag.
    content: Vec<Piece>,
    /// Its end tag, as written; empty for an element without one.
    end: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Attribute {
    /// Its name, in lower case.
    pub(super) name: String,
    /// Its value as written, with the quote around it (`'` or `"`, `"` for a value without one); `None` for an
    /// attribute without a value.
    pub(super) value: Option<(char, String)>,
}

impl Action {
    /// Whether a row it is unavailable on shows what it holds, without its tags.
    fn shown_as_text(&self) -> bool {
        self.attributes
            .iter()
            .find(|attribute| attribute.name == UNAVAILABLE)
            .and_then(|attribute| attribute.value.as_ref())
            .is_some_and(|(_, value)| value == "text")
    }
}

/// What a row tells a template's actions: which are left out of it, which are disabled on it and why, and the URL of
/// a link that sends one.
pub(crate) trait RowActionsOf {
    /// Whether `action` is left out of the row: its element is not written.
    fn hidden(&self, action: &str) -> bool;

    /// The reason `action` is disabled on the row, if it is: an empty text for none.
    fn disabled(&self, action: &str) -> Option<&str>;

    /// The URL an `<a>` that sends `action` follows without JavaScript; `None` for none, as in a table that is
    /// disabled.
    fn link(&self, action: &str) -> Option<String>;

    /// Whether the row's field at the dotted `path` is `true`.
    fn checked(&self, path: &str) -> bool;
}

impl Template {
    /// Reads `text`, a template's HTML.
    pub(crate) fn read(text: &str) -> Self {
        let tokens = tokens(text);
        Self {
            pieces: pieces(&tokens),
        }
    }

    /// Writes the template for a row whose actions `row` tells: its elements that send an action left out of it are
    /// not written; of those with `data-dt-unavailable="text"`, hidden or disabled, only what they hold is written;
    /// the others disabled take `aria-disabled="true"`, the class [`DISABLED_CLASS`] and, with a reason, it
    /// as `title` and `aria-description`; and an `<a>` takes the `href` of its link, or none when it is disabled. The
    /// values the table writes have their `{` written `&#123;`, so that the row's data never fills them.
    pub(crate) fn write(&self, row: &dyn RowActionsOf) -> String {
        let mut out = String::new();
        write_pieces(&self.pieces, row, &mut out);
        out
    }

    /// The actions its elements send.
    pub(super) fn actions(&self) -> Vec<&str> {
        let mut found = Vec::new();
        collect_actions(&self.pieces, &mut found);
        found
    }
}

fn collect_actions<'t>(pieces: &'t [Piece], found: &mut Vec<&'t str>) {
    for piece in pieces {
        if let Piece::Action(action) = piece {
            found.push(&action.action);
            collect_actions(&action.content, found);
        }
    }
}

fn write_pieces(pieces: &[Piece], row: &dyn RowActionsOf, out: &mut String) {
    for piece in pieces {
        match piece {
            Piece::Text(text) => out.push_str(text),
            Piece::Action(action) => write_action(action, row, out),
        }
    }
}

fn write_action(element: &Action, row: &dyn RowActionsOf, out: &mut String) {
    let hidden = row.hidden(&element.action);
    let disabled = row.disabled(&element.action);
    if (hidden || disabled.is_some()) && element.shown_as_text() {
        write_pieces(&element.content, row, out);
        return;
    }
    if hidden {
        return;
    }
    let reason = disabled.filter(|reason| !reason.is_empty());
    let link = element.tag == "a";
    let input = element.tag == "input";
    let check = element
        .attributes
        .iter()
        .find(|attribute| input && attribute.name == CHECKED_FIELD)
        .and_then(|attribute| attribute.value.as_ref());
    out.push('<');
    out.push_str(&element.tag);
    let mut classed = false;
    for attribute in &element.attributes {
        let name = attribute.name.as_str();
        let replaced = (link && name == "href")
            || (disabled.is_some() && name == "aria-disabled")
            || (input && disabled.is_some() && name == "disabled")
            || (check.is_some() && matches!(name, "checked" | "data-dt-action-unchecked"))
            || (reason.is_some() && matches!(name, "title" | "aria-description"));
        if replaced {
            continue;
        }
        out.push(' ');
        out.push_str(name);
        if let Some((quote, value)) = &attribute.value {
            out.push('=');
            out.push(*quote);
            out.push_str(value);
            if name == "class" && disabled.is_some() {
                classed = true;
                out.push(' ');
                out.push_str(DISABLED_CLASS);
            }
            out.push(*quote);
        } else if name == "class" && disabled.is_some() {
            classed = true;
            out.push_str("=\"");
            out.push_str(DISABLED_CLASS);
            out.push('"');
        }
    }
    if let Some((_, field)) = check {
        let unchecked = format!("{}{UNCHECKED_SUFFIX}", element.action);
        push_attribute(out, "data-dt-action-unchecked", &unchecked);
        if row.checked(field) {
            out.push_str(" checked");
        }
    }
    if let Some(reason) = disabled {
        if input {
            out.push_str(" disabled");
        }
        if !classed {
            push_attribute(out, "class", DISABLED_CLASS);
        }
        push_attribute(out, "aria-disabled", "true");
        if !reason.is_empty() {
            push_attribute(out, "title", reason);
            push_attribute(out, "aria-description", reason);
        }
    } else if link && let Some(url) = row.link(&element.action) {
        push_attribute(out, "href", &url);
    }
    out.push_str(if element.self_closing { "/>" } else { ">" });
    write_pieces(&element.content, row, out);
    out.push_str(&element.end);
}

/// Writes the attribute `name` with `value`, escaped, its `{` too.
fn push_attribute(out: &mut String, name: &str, value: &str) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    for c in value.chars() {
        match c {
            '{' => out.push_str("&#123;"),
            c => escape_char(c, out),
        }
    }
    out.push('"');
}

/// A part of a template's HTML.
#[derive(Debug)]
pub(super) enum Token<'t> {
    Text(&'t str),
    Start {
        raw: &'t str,
        tag: String,
        attributes: Vec<Attribute>,
        self_closing: bool,
    },
    End {
        raw: &'t str,
        tag: String,
    },
}

/// The parts of `text`: its tags, start and end, and what is between them. A comment, a `<` that starts no tag, and a
/// tag that does not end are text.
pub(super) fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut at = 0;
    let mut text_from = 0;
    while let Some(found) = text[at..].find('<') {
        let start = at + found;
        let rest = &text[start..];
        let read = if rest.starts_with("<!--") {
            rest.find("-->").map(|end| (start + end + 3, None))
        } else {
            tag(rest).map(|(length, token)| (start + length, Some(token)))
        };
        match read {
            Some((end, token)) => {
                if let Some(token) = token {
                    if text_from < start {
                        tokens.push(Token::Text(&text[text_from..start]));
                    }
                    tokens.push(token);
                    text_from = end;
                }
                at = end;
            }
            None => at = start + 1,
        }
    }
    if text_from < text.len() {
        tokens.push(Token::Text(&text[text_from..]));
    }
    tokens
}

/// The tag `text` starts with, and its length; `None` when it starts no tag.
fn tag(text: &str) -> Option<(usize, Token<'_>)> {
    let (end_tag, after) = match text.strip_prefix("</") {
        Some(after) => (true, after),
        None => (false, text.strip_prefix('<')?),
    };
    if !after.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let name_length = after
        .find(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
        .unwrap_or(after.len());
    let tag = after[..name_length].to_ascii_lowercase();
    let mut at = text.len() - after.len() + name_length;
    let mut attributes = Vec::new();
    loop {
        let rest = &text[at..];
        let trimmed = rest.trim_start();
        at += rest.len() - trimmed.len();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(after) = trimmed.strip_prefix("/>") {
            let length = text.len() - after.len();
            let raw = &text[..length];
            return Some((
                length,
                if end_tag {
                    Token::End { raw, tag }
                } else {
                    Token::Start {
                        raw,
                        tag,
                        attributes,
                        self_closing: true,
                    }
                },
            ));
        }
        if let Some(after) = trimmed.strip_prefix('>') {
            let length = text.len() - after.len();
            let raw = &text[..length];
            return Some((
                length,
                if end_tag {
                    Token::End { raw, tag }
                } else {
                    Token::Start {
                        raw,
                        tag,
                        attributes,
                        self_closing: false,
                    }
                },
            ));
        }
        if trimmed.starts_with('/') {
            at += 1;
            continue;
        }
        let name_length = trimmed
            .find(|c: char| c.is_ascii_whitespace() || matches!(c, '=' | '>' | '/'))
            .unwrap_or(trimmed.len());
        let name = trimmed[..name_length].to_ascii_lowercase();
        at += name_length;
        let rest = &text[at..];
        let after_spaces = rest.trim_start();
        let value = match after_spaces.strip_prefix('=') {
            Some(value_text) => {
                let value_start = value_text.trim_start();
                at += rest.len() - value_start.len();
                match value_start.chars().next() {
                    Some(quote @ ('"' | '\'')) => {
                        let inner = &value_start[1..];
                        let end = inner.find(quote)?;
                        at += 1 + end + 1;
                        Some((quote, inner[..end].to_owned()))
                    }
                    Some(_) => {
                        let end = value_start
                            .find(|c: char| c.is_ascii_whitespace() || c == '>')
                            .unwrap_or(value_start.len());
                        at += end;
                        Some(('"', value_start[..end].to_owned()))
                    }
                    None => return None,
                }
            }
            None => None,
        };
        attributes.push(Attribute { name, value });
    }
}

/// The pieces of `tokens`: the elements with `data-dt-action` apart, with what they hold.
fn pieces(tokens: &[Token<'_>]) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut at = 0;
    while at < tokens.len() {
        match &tokens[at] {
            Token::Text(raw) | Token::End { raw, .. } => text.push_str(raw),
            Token::Start {
                raw,
                tag,
                attributes,
                self_closing,
            } => {
                let action = attributes
                    .iter()
                    .find(|attribute| attribute.name == "data-dt-action")
                    .and_then(|attribute| attribute.value.as_ref())
                    .map(|(_, value)| value.clone());
                let Some(action) = action else {
                    text.push_str(raw);
                    at += 1;
                    continue;
                };
                if !text.is_empty() {
                    out.push(Piece::Text(std::mem::take(&mut text)));
                }
                let (content, end, next) = if *self_closing || VOID.contains(&tag.as_str()) {
                    (Vec::new(), String::new(), at + 1)
                } else {
                    let (close, end) = closing(tokens, at + 1, tag);
                    let next = close.map_or(tokens.len(), |close| close + 1);
                    (pieces(&tokens[at + 1..close.unwrap_or(tokens.len())]), end, next)
                };
                out.push(Piece::Action(Action {
                    tag: tag.clone(),
                    action,
                    attributes: attributes.clone(),
                    self_closing: *self_closing,
                    content,
                    end,
                }));
                at = next;
                continue;
            }
        }
        at += 1;
    }
    if !text.is_empty() {
        out.push(Piece::Text(text));
    }
    out
}

/// Where the element `tag` that starts before `from` ends: the place of its end tag among `tokens`, and the tag as
/// written; `None` and nothing when it does not end, as the element then holds the rest of the template.
fn closing(tokens: &[Token<'_>], from: usize, tag: &str) -> (Option<usize>, String) {
    let mut depth = 0usize;
    for (at, token) in tokens.iter().enumerate().skip(from) {
        match token {
            Token::Start {
                tag: other,
                self_closing: false,
                ..
            } if other == tag => depth += 1,
            Token::End { tag: other, raw } if other == tag => {
                if depth == 0 {
                    return (Some(at), (*raw).to_owned());
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    (None, String::new())
}

/// The attribute of an element naming the path of the row's value it takes as a class.
pub(super) const CLASS_FIELD: &str = "data-dt-class";

/// The most characters of the clipboard's text a row fills, as Advanced Widgets cuts its texts.
pub(super) const TEXT_MOST: usize = 1000;

/// Fills `template` as Advanced Widgets' templates are filled: `{{path}}` is the value at the dotted `path` of `data`,
/// escaped, `{{{path}}}` the value as it is, a path that starts with `@` one of `meta`'s, as `{{@number}}`, and nothing
/// for a value that is not there or null. Nothing in a `<template>` is filled; a filled `href` is kept only as a
/// `mailto:` or `tel:` link or one relative to the page; a class takes a row's value, of a placeholder or of the path
/// `data-dt-class` names, only as a plain token; and the clipboard's `data-antilia-copy` is cut as Advanced Widgets
/// cuts its texts.
pub(crate) fn fill(template: &str, data: &Value, meta: &Value) -> String {
    let mut out = String::with_capacity(template.len());
    if !template.contains("{{") && !template.contains(CLASS_FIELD) {
        out.push_str(template);
        return out;
    }
    let mut kept = 0usize;
    for token in tokens(template) {
        match token {
            Token::Text(text) if kept == 0 => fill_text(text, data, meta, &mut out),
            Token::Text(raw) => out.push_str(raw),
            Token::End { raw, tag } => {
                if tag == "template" {
                    kept = kept.saturating_sub(1);
                }
                out.push_str(raw);
            }
            Token::Start {
                raw,
                tag,
                attributes,
                self_closing,
            } => {
                if kept > 0 {
                    out.push_str(raw);
                } else if attributes.iter().any(is_checked) {
                    fill_tag(&tag, &attributes, self_closing, data, meta, &mut out);
                } else {
                    fill_text(raw, data, meta, &mut out);
                }
                if tag == "template" && !self_closing {
                    kept += 1;
                }
            }
        }
    }
    out
}

/// The paths of a row's values that `template` takes as [`fill`] and a check box fill it, each as written with its field's
/// name first; those of `meta` are left out.
pub(super) fn paths(template: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut kept = 0usize;
    for token in tokens(template) {
        let (raw, fields) = match &token {
            Token::End { tag, .. } => {
                kept = kept.saturating_sub(usize::from(tag == "template"));
                continue;
            }
            Token::Text(raw) => (*raw, &[][..]),
            Token::Start { raw, attributes, .. } => (*raw, &attributes[..]),
        };
        if kept == 0 {
            let mut rest = raw;
            while let Some(at) = rest.find("{{") {
                rest = &rest[at..];
                let length = placeholder(rest).map_or(1, |(path, _, length)| {
                    found.push(path);
                    length
                });
                rest = &rest[length..];
            }
            for attribute in fields {
                if matches!(attribute.name.as_str(), CLASS_FIELD | CHECKED_FIELD)
                    && let Some((_, path)) = &attribute.value
                    && let Some(at) = raw.find(path.as_str())
                {
                    found.push(&raw[at..at + path.len()]);
                }
            }
        }
        if matches!(&token, Token::Start { tag, self_closing: false, .. } if tag == "template") {
            kept += 1;
        }
    }
    found.retain(|path| !path.is_empty() && !path.starts_with('@'));
    found
}

/// Whether the tag of `attribute` is written anew as it is filled: a filled `href`, `class` or `data-antilia-copy`, or
/// `data-dt-class`.
fn is_checked(attribute: &Attribute) -> bool {
    let filled = attribute.value.as_ref().is_some_and(|(_, value)| value.contains("{{"));
    attribute.name == CLASS_FIELD
        || (filled && matches!(attribute.name.as_str(), "href" | "class" | "data-antilia-copy"))
}

/// Writes the start tag `tag` with its `attributes` filled, as [`fill`] says.
fn fill_tag(tag: &str, attributes: &[Attribute], self_closing: bool, data: &Value, meta: &Value, out: &mut String) {
    let added = attributes
        .iter()
        .find(|attribute| attribute.name == CLASS_FIELD)
        .and_then(|attribute| attribute.value.as_ref())
        .and_then(|(_, path)| value_at(path, data, meta))
        .and_then(class_of);
    let mut classed = false;
    out.push('<');
    out.push_str(tag);
    for attribute in attributes {
        let name = attribute.name.as_str();
        let Some((quote, value)) = &attribute.value else {
            out.push(' ');
            out.push_str(name);
            continue;
        };
        let mut filled = String::new();
        let placeholders = value.contains("{{");
        match name {
            "href" if placeholders => {
                fill_text(value, data, meta, &mut filled);
                match decoded(&filled).filter(|url| is_link(url)) {
                    Some(url) => {
                        filled.clear();
                        escape(&url, &mut filled);
                    }
                    None => continue,
                }
            }
            "data-antilia-copy" if placeholders => {
                fill_text(value, data, meta, &mut filled);
                if let Some(text) = decoded(&filled) {
                    filled.clear();
                    escape(&text.chars().take(TEXT_MOST).collect::<String>(), &mut filled);
                }
            }
            "class" if placeholders || added.is_some() => {
                classed = true;
                let mut classes = String::new();
                fill_with(value, data, meta, &mut classes, |value, _, out| {
                    if let Some(class) = class_of(value) {
                        out.push_str(&class);
                    }
                });
                if let Some(added) = &added {
                    classes.push(' ');
                    classes.push_str(added);
                }
                filled = classes.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
                if filled.is_empty() {
                    continue;
                }
            }
            _ => fill_text(value, data, meta, &mut filled),
        }
        out.push(' ');
        out.push_str(name);
        out.push('=');
        out.push(*quote);
        out.push_str(&filled);
        out.push(*quote);
    }
    if !classed && let Some(added) = added {
        push_attribute(out, "class", &added);
    }
    out.push_str(if self_closing { "/>" } else { ">" });
}

/// Fills the placeholders of `template` into `out`, escaped but for `{{{path}}}`.
fn fill_text(template: &str, data: &Value, meta: &Value, out: &mut String) {
    fill_with(template, data, meta, out, |value, raw, out| {
        let text = js_string(value);
        if raw {
            out.push_str(&text);
        } else {
            escape(&text, out);
        }
    });
}

/// Writes `template` into `out` with each placeholder's value, not null, written by `put`, told whether it is raw.
fn fill_with(template: &str, data: &Value, meta: &Value, out: &mut String, put: impl Fn(&Value, bool, &mut String)) {
    let mut rest = template;
    while let Some(at) = rest.find("{{") {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        match placeholder(rest) {
            Some((path, raw, length)) => {
                if let Some(value) = value_at(path, data, meta) {
                    put(value, raw, out);
                }
                rest = &rest[length..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
}

/// The value at `path` of the row, of `meta` for a path that starts with `@`; `None` for none or null.
fn value_at<'v>(path: &str, data: &'v Value, meta: &'v Value) -> Option<&'v Value> {
    match path.strip_prefix('@') {
        Some(path) => lookup(meta, path),
        None => lookup(data, path),
    }
    .filter(|value| !value.is_null())
}

/// `value` as a class: a text, or a boolean as one, of a letter then up to 63 letters, digits, `-` and `_`.
fn class_of(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Bool(value) => value.to_string(),
        _ => return None,
    };
    let mut chars = text.chars();
    let plain = text.len() <= 64
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    plain.then_some(text)
}

/// Whether the link `url` a row filled is kept: a `mailto:` or `tel:` link, or one relative to the page, which the
/// browser resolves to its origin; the server knows no origin, so it leaves out an absolute URL of its own too.
pub(super) fn is_link(url: &str) -> bool {
    let bare: String = url.chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect();
    let bare = bare.trim_start_matches(|c: char| c <= ' ');
    let scheme = bare
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))
        .filter(|end| *end > 0 && bare[*end..].starts_with(':') && bare.starts_with(|c: char| c.is_ascii_alphabetic()));
    match scheme {
        Some(end) => bare[..end].eq_ignore_ascii_case("mailto") || bare[..end].eq_ignore_ascii_case("tel"),
        None => {
            let mut chars = bare.chars();
            !bare.is_empty() && !(matches!(chars.next(), Some('/' | '\\')) && matches!(chars.next(), Some('/' | '\\')))
        }
    }
}

/// `text`, an attribute's value as HTML writes it, with its character references read; `None` for a named one other
/// than those of `&`, `<`, `>`, `"` and `'`, which is not read.
pub(super) fn decoded(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let named = rest
            .split(';')
            .next()
            .filter(|_| rest.contains(';'))
            .unwrap_or_default();
        let read = match named {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => match named.strip_prefix('#') {
                Some(number) => Some(
                    match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok(),
                        None => number.parse().ok(),
                    }
                    .and_then(char::from_u32)?,
                ),
                None => None,
            },
        };
        match read {
            Some(c) => {
                out.push(c);
                rest = &rest[named.len() + 1..];
            }
            None if rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '#') => return None,
            None => out.push('&'),
        }
    }
    out.push_str(rest);
    Some(out)
}

/// The placeholder `text` starts with: its path, whether it is raw (`{{{ }}}`) and its length.
pub(super) fn placeholder(text: &str) -> Option<(&str, bool, usize)> {
    [("{{{", "}}}", true), ("{{", "}}", false)]
        .into_iter()
        .find_map(|(open, close, raw)| {
            let inner = text.strip_prefix(open)?;
            let start = inner.len() - inner.trim_start().len();
            let after = &inner[start..];
            let at = usize::from(after.starts_with('@'));
            let length = after[at..]
                .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.')))
                .unwrap_or(after.len() - at);
            if length == 0 {
                return None;
            }
            let path = &after[..at + length];
            let tail = &after[at + length..];
            let spaces = tail.len() - tail.trim_start().len();
            tail[spaces..].starts_with(close).then(|| {
                let used = open.len() + start + path.len() + spaces + close.len();
                (path, raw, used)
            })
        })
}

/// `template` with each placeholder of `from` a placeholder of `to`, raw as it was.
pub(super) fn renamed(template: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(at) = rest.find("{{") {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let length = match placeholder(rest) {
            Some((path, raw, length)) if path == from => {
                let (open, close) = if raw { ("{{{", "}}}") } else { ("{{", "}}") };
                out.push_str(open);
                out.push_str(to);
                out.push_str(close);
                length
            }
            other => {
                let length = other.map_or(1, |(_, _, length)| length);
                out.push_str(&rest[..length]);
                length
            }
        };
        rest = &rest[length..];
    }
    out.push_str(rest);
    out
}

/// The value at the dotted `path` of `value`, as JavaScript reads `value.a.b`.
pub(crate) fn lookup<'v>(value: &'v Value, path: &str) -> Option<&'v Value> {
    path.split('.').try_fold(value, |value, name| match value {
        Value::Object(object) => object.get(name),
        Value::Array(items) => name.parse::<usize>().ok().and_then(|index| items.get(index)),
        _ => None,
    })
}

/// `value` as JavaScript's `String(value)` writes it.
pub(super) fn js_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(value) => value.to_string(),
        Value::Number(number) => match (number.as_i64(), number.as_u64(), number.as_f64()) {
            (Some(number), _, _) => number.to_string(),
            (_, Some(number), _) => number.to_string(),
            (_, _, Some(number)) if number.fract() == 0.0 && number.abs() < 1e21 => format!("{number:.0}"),
            _ => number.to_string(),
        },
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .map(|item| if item.is_null() { String::new() } else { js_string(item) })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// Writes `text` into `out` escaped.
pub(super) fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        escape_char(c, out);
    }
}

fn escape_char(c: char, out: &mut String) {
    match c {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        '\'' => out.push_str("&#39;"),
        c => out.push(c),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_paths_of_a_template_are_those_of_the_row_it_fills() {
        let template = "<a href=\"?id={{id}}\" data-dt-class=\"kind\">{{{ name.first }}} {{@number}} {{}}</a>\
                        <input data-dt-checked=done><template>{{kept}}</template>{{last}}";
        assert_eq!(paths(template), ["id", "kind", "name.first", "done", "last"]);
    }

    #[test]
    fn a_placeholder_is_renamed_and_no_other() {
        assert_eq!(
            renamed(
                "{{{name}}} {{ name }} <b title=\"{{name}}\">{{names}}</b> {{",
                "name",
                "$shown.name"
            ),
            "{{{$shown.name}}} {{$shown.name}} <b title=\"{{$shown.name}}\">{{names}}</b> {{"
        );
    }

    /// A row whose actions are as the test says.
    struct Row {
        hidden: &'static [&'static str],
        disabled: &'static [(&'static str, &'static str)],
        links: bool,
    }

    impl RowActionsOf for Row {
        fn checked(&self, path: &str) -> bool {
            path == "done"
        }

        fn hidden(&self, action: &str) -> bool {
            self.hidden.contains(&action)
        }

        fn disabled(&self, action: &str) -> Option<&str> {
            self.disabled
                .iter()
                .find(|(disabled, _)| *disabled == action)
                .map(|(_, reason)| *reason)
        }

        fn link(&self, action: &str) -> Option<String> {
            self.links.then(|| format!("/?e=t.action-{action}&k={{x}}"))
        }
    }

    const PLAIN: Row = Row {
        hidden: &[],
        disabled: &[],
        links: true,
    };

    #[test]
    fn a_template_without_actions_is_written_as_it_is() {
        let text = "<b class=\"x\">{{name}}</b> <!-- <a data-dt-action=\"no\"> --> a < b";
        assert_eq!(Template::read(text).write(&PLAIN), text);
        assert!(Template::read(text).actions().is_empty());
    }

    #[test]
    fn a_link_takes_the_url_of_its_action_with_its_braces_written_apart() {
        let template = Template::read("<a href=\"#\" class='btn' data-dt-action=\"pay\">Pay {{name}}</a>!");
        assert_eq!(template.actions(), ["pay"]);
        assert_eq!(
            template.write(&PLAIN),
            "<a class='btn' data-dt-action=\"pay\" href=\"/?e=t.action-pay&amp;k=&#123;x}\">Pay {{name}}</a>!"
        );
        let disabled_table = Row { links: false, ..PLAIN };
        assert_eq!(
            template.write(&disabled_table),
            "<a class='btn' data-dt-action=\"pay\">Pay {{name}}</a>!"
        );
    }

    #[test]
    fn an_unavailable_action_shown_as_text_keeps_what_it_holds() {
        let template = Template::read(
            "<a data-dt-action=\"edit\" data-dt-unavailable=\"text\">{{name}} <i data-dt-action=\"pay\">Pay</i></a>\
             <a data-dt-action=\"drop\" data-dt-unavailable=\"text\">Drop</a>\
             <a data-dt-action=\"drop\" data-dt-unavailable=\"other\">Gone</a>.",
        );
        let hidden = Row {
            hidden: &["edit", "drop", "pay"],
            ..PLAIN
        };
        assert_eq!(template.write(&hidden), "{{name}} Drop.");
        let disabled = Row {
            hidden: &["drop"],
            disabled: &[("edit", "Not yours")],
            links: false,
        };
        assert_eq!(
            template.write(&disabled),
            "{{name}} <i data-dt-action=\"pay\">Pay</i>Drop."
        );
        let available = Row { links: false, ..PLAIN };
        assert!(
            template
                .write(&available)
                .starts_with("<a data-dt-action=\"edit\" data-dt-unavailable=\"text\">{{name}} <i")
        );
    }

    #[test]
    fn an_action_left_out_goes_with_what_it_holds() {
        let template =
            Template::read("<div><button data-dt-action=\"x\"><b>X</b><button>in</button></button><br/>|</div>");
        let row = Row {
            hidden: &["x"],
            ..PLAIN
        };
        assert_eq!(template.write(&row), "<div><br/>|</div>");
        let template = Template::read("<input type=checkbox data-dt-action=x>after");
        assert_eq!(template.write(&row), "after", "a void element has no end tag");
        let template = Template::read("<span data-dt-action=\"x\">never ends");
        assert_eq!(template.write(&row), "");
    }

    #[test]
    fn a_disabled_action_says_why_in_place_of_its_title() {
        let template =
            Template::read("<button type=\"button\" class=\"b\" title=\"Pay\" data-dt-action=\"pay\">P</button>");
        let row = Row {
            disabled: &[("pay", "Paid <already> {{x}}")],
            ..PLAIN
        };
        assert_eq!(
            template.write(&row),
            "<button type=\"button\" class=\"b ant-data-table-action-disabled\" data-dt-action=\"pay\" \
             aria-disabled=\"true\" title=\"Paid &lt;already&gt; &#123;&#123;x}}\" \
             aria-description=\"Paid &lt;already&gt; &#123;&#123;x}}\">P</button>"
        );
        let row = Row {
            disabled: &[("pay", "")],
            ..PLAIN
        };
        let template = Template::read("<a data-dt-action=pay title=Pay>P</a>");
        assert_eq!(
            template.write(&row),
            "<a data-dt-action=\"pay\" title=\"Pay\" class=\"ant-data-table-action-disabled\" \
             aria-disabled=\"true\">P</a>",
            "no reason, no link: its title stays"
        );
    }

    #[test]
    fn templates_fill_as_advanced_widgets_fills_them() {
        let data = json!({"name": "<Ana>", "html": "<i>x</i>", "n": 3.0, "list": [1, null, "b"], "o": {"a": {"b": 7}}});
        let meta = json!({"number": 12, "key": "a\"b"});
        assert_eq!(
            fill(
                "{{name}}|{{{html}}}|{{ n }}|{{list}}|{{o.a.b}}|{{o}}|{{@number}}|{{@key}}|{{none}}|{{ bad x}}|{",
                &data,
                &meta
            ),
            "&lt;Ana&gt;|<i>x</i>|3|1,,b|7|[object Object]|12|a&quot;b||{{ bad x}}|{"
        );
        assert_eq!(fill("{{{name}}", &data, &meta), "{&lt;Ana&gt;");
        assert_eq!(fill("[{{o.x.y}}] {{}} {{@}}", &data, &meta), "[] {{}} {{@}}");
        assert_eq!(fill("no placeholders", &data, &meta), "no placeholders");
    }

    #[test]
    fn a_filled_link_is_kept_only_as_mailto_tel_or_relative_to_the_page() {
        let meta = json!({"key": "1"});
        let link = |url: Value| {
            fill(
                "<a class='x' href=\"{{url}}\" title=\"{{url}}\">a</a>",
                &json!({ "url": url }),
                &meta,
            )
        };
        for kept in [
            "mailto:ana@example.com?subject=Hi",
            "MailTo:a",
            " tel:+1 555",
            "/people/1?a=1&b=2#c",
            "people/1",
            "?a=b",
            "#top",
            "1:2",
        ] {
            let escaped = kept.replace('&', "&amp;");
            assert_eq!(
                link(json!(kept)),
                format!("<a class='x' href=\"{escaped}\" title=\"{escaped}\">a</a>"),
                "{kept}"
            );
        }
        for dropped in [
            "javascript:alert(1)",
            " JavaScript:x",
            "java\tscript:x",
            "\u{0}javascript:x",
            "data:text/html,x",
            "https://elsewhere.example/x",
            "http://localhost/x",
            "//elsewhere.example/x",
            "/\\elsewhere.example",
            "\\\\elsewhere.example",
            "/\t/elsewhere.example",
            "\n//elsewhere.example",
            "",
        ] {
            assert!(!link(json!(dropped)).contains("href"), "{dropped}");
        }
        assert!(!link(Value::Null).contains("href"));
        assert_eq!(link(json!(7)), "<a class='x' href=\"7\" title=\"7\">a</a>");
        let data = json!({"email": "a@b.c", "url": "/x\"y<z>"});
        assert_eq!(
            fill(
                "<a href='mailto:{{email}}'>m</a><a href={{{url}}}>u</a><a href=\"&#106;avascript:{{email}}\">j</a>\
                  <a href=\"java&Tab;script:{{email}}\">t</a><a href=\"/q?a=1&amp;b={{email}}\">q</a><a href=\"/x\">l</a>",
                &data,
                &meta
            ),
            "<a href='mailto:a@b.c'>m</a><a href=\"/x&quot;y&lt;z&gt;\">u</a><a>j</a><a>t</a>\
             <a href=\"/q?a=1&amp;b=a@b.c\">q</a><a href=\"/x\">l</a>"
        );
    }

    #[test]
    fn a_class_takes_a_rows_value_only_as_a_plain_token() {
        let meta = json!({"key": "k1", "number": 3});
        let classes = |value: Value| {
            fill(
                "<b class=\"tag {{v}}\" data-dt-class=\"v\">{{v}}</b>",
                &json!({ "v": value }),
                &meta,
            )
        };
        assert_eq!(
            classes(json!("vip")),
            "<b class=\"tag vip vip\" data-dt-class=\"v\">vip</b>"
        );
        let long = format!("a{}", "b".repeat(63));
        assert!(classes(json!(long)).starts_with(&format!("<b class=\"tag {long} {long}\"")));
        assert_eq!(
            classes(json!(true)),
            "<b class=\"tag true true\" data-dt-class=\"v\">true</b>"
        );
        for plain_not in [
            json!(format!("a{}", "b".repeat(64))),
            json!("two words"),
            json!("2nd"),
            json!("-a"),
            json!("a\"b"),
            json!(""),
            json!(7),
            json!(["vip"]),
            json!({"a": 1}),
            Value::Null,
        ] {
            assert!(
                classes(plain_not.clone()).starts_with("<b class=\"tag\" data-dt-class=\"v\">"),
                "{plain_not}"
            );
        }
        assert_eq!(
            fill(
                "<td data-dt-class=\"@key\"><i data-dt-class='o.v'>x</i><u class='{{bad}}' data-dt-class=none></u></td>",
                &json!({"o": {"v": "on"}, "bad": "a b"}),
                &meta
            ),
            "<td data-dt-class=\"@key\" class=\"k1\"><i data-dt-class='o.v' class=\"on\">x</i><u data-dt-class=\"none\"></u></td>"
        );
    }

    #[test]
    fn the_clipboards_text_is_cut_and_nothing_in_a_template_is_filled() {
        let long = format!("<b>{}", "é".repeat(TEXT_MOST));
        let marks = "<template data-x=\"1\"><span data-dt-class=\"v\" title=\"{{v}}\">{{v}}</span><template>{{v}}</template>\
                     {{v}}</template>";
        assert_eq!(
            fill(
                &format!("<span data-antilia-copy=\"Call {{{{v}}}}\">{{{{v}}}}{marks}{{{{v}}}}</span>"),
                &json!({ "v": long }),
                &Value::Null
            ),
            format!(
                "<span data-antilia-copy=\"Call &lt;b&gt;{}\">&lt;b&gt;{}{marks}&lt;b&gt;{}</span>",
                "é".repeat(TEXT_MOST - 8),
                "é".repeat(TEXT_MOST),
                "é".repeat(TEXT_MOST)
            )
        );
    }

    #[test]
    fn a_check_box_is_checked_from_the_row_and_disabled_with_its_action() {
        let template = Template::read("<input type=checkbox data-dt-action=x data-dt-checked=done checked>");
        let written = template.write(&PLAIN);
        assert_eq!(
            written,
            "<input type=\"checkbox\" data-dt-action=\"x\" data-dt-checked=\"done\" \
             data-dt-action-unchecked=\"x_unchecked\" checked>"
        );
        let template = Template::read("<input type=checkbox data-dt-action=x data-dt-checked=open checked>");
        assert!(!template.write(&PLAIN).contains(" checked>"));
    }
}
