//! The templates of a table's cells, which the server fills for each row (#229): read once as the table renders, with
//! the elements that send a row's action found, then written for each row, its actions left out, disabled or linked,
//! and filled with its data.

use serde_json::Value;

/// The CSS class of the element of an action disabled on its row, as Advanced Widgets writes it.
pub(crate) const DISABLED_CLASS: &str = "ant-data-table-action-disabled";

/// The attribute of a check box that names the boolean field of the row it shows.
const CHECKED_FIELD: &str = "data-dt-checked";

/// The suffix of the action a check box sends when it is unchecked, as Advanced Widgets names it.
pub(crate) const UNCHECKED_SUFFIX: &str = "_unchecked";

/// The elements that have no end tag.
const VOID: &[&str] = &[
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
struct Attribute {
    /// Its name, in lower case.
    name: String,
    /// Its value as written, with the quote around it (`'` or `"`, `"` for a value without one); `None` for an
    /// attribute without a value.
    value: Option<(char, String)>,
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
    /// not written; those disabled take `aria-disabled="true"`, the class [`DISABLED_CLASS`] and, with a reason, it
    /// as `title` and `aria-description`; and an `<a>` takes the `href` of its link, or none when it is disabled. The
    /// values the table writes have their `{` written `&#123;`, so that the row's data never fills them.
    pub(crate) fn write(&self, row: &dyn RowActionsOf) -> String {
        let mut out = String::new();
        write_pieces(&self.pieces, row, &mut out);
        out
    }

    /// The actions its elements send.
    #[cfg(test)]
    fn actions(&self) -> Vec<&str> {
        let mut found = Vec::new();
        collect_actions(&self.pieces, &mut found);
        found
    }
}

#[cfg(test)]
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
    if row.hidden(&element.action) {
        return;
    }
    let disabled = row.disabled(&element.action);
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
enum Token<'t> {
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
fn tokens(text: &str) -> Vec<Token<'_>> {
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

/// Fills `template` as Advanced Widgets' templates are filled: `{{path}}` is the value at the dotted `path` of `data`,
/// escaped, `{{{path}}}` the value as it is, a path that starts with `@` one of `meta`'s, as `{{@number}}`, and nothing
/// for a value that is not there or null.
pub(crate) fn fill(template: &str, data: &Value, meta: &Value) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(at) = rest.find("{{") {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        match placeholder(rest) {
            Some((path, raw, length)) => {
                let value = match path.strip_prefix('@') {
                    Some(path) => lookup(meta, path),
                    None => lookup(data, path),
                };
                if let Some(value) = value.filter(|value| !value.is_null()) {
                    let text = js_string(value);
                    if raw {
                        out.push_str(&text);
                    } else {
                        escape(&text, &mut out);
                    }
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
    out
}

/// The placeholder `text` starts with: its path, whether it is raw (`{{{ }}}`) and its length.
fn placeholder(text: &str) -> Option<(&str, bool, usize)> {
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

/// The value at the dotted `path` of `value`, as JavaScript reads `value.a.b`.
pub(crate) fn lookup<'v>(value: &'v Value, path: &str) -> Option<&'v Value> {
    path.split('.').try_fold(value, |value, name| match value {
        Value::Object(object) => object.get(name),
        Value::Array(items) => name.parse::<usize>().ok().and_then(|index| items.get(index)),
        _ => None,
    })
}

/// `value` as JavaScript's `String(value)` writes it.
fn js_string(value: &Value) -> String {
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
fn escape(text: &str, out: &mut String) {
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
