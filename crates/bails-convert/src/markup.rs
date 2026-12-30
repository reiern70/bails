//! The markup of one template: Wicket's tags and attributes replaced by Bails', and everything else kept as written.

use bails_template::assets;
use bails_template::html::{self, Attribute, Element, Error};
use bails_template::template::{CAPTION_TYPES, takes_no_text};

use crate::{Note, names};

/// The namespace of Wicket's tags and attributes, but for the version some templates end it with.
const NAMESPACE: &str = "wicket.apache.org";
/// The prefix of a template that declares none.
const PREFIX: &str = "wicket";
/// The elements whose text holds no tags; those of [`WITH_MESSAGES`] hold messages all the same.
const RAW_TEXT: &[&str] = &["script", "style", "textarea", "title"];
/// The elements without an end tag, whose `</input>` a browser passes over; it reads a `</br>` as a `<br>`.
const NO_END: &[&str] = &[
    "area", "base", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr",
];
const WITH_MESSAGES: &[&str] = &["textarea", "title"];

/// A template, converted.
#[derive(Debug)]
pub struct Converted {
    /// The template of Bails.
    pub html: String,
    /// What a person has to look at, in the order of the source.
    pub notes: Vec<Note>,
}

/// Whether `source` holds a tag or an attribute of Wicket.
pub fn has_wicket(source: &str) -> bool {
    source.contains(NAMESPACE) || source.contains("wicket:")
}

/// Converts the template `source`, whose `<wicket:extend>` extends `layout`, a path from the template's own folder.
///
/// # Errors
///
/// When its tags cannot be read, such as one that is never closed with `>`.
pub fn convert(source: &str, layout: Option<&str>) -> Result<Converted, Note> {
    let mut events = Vec::new();
    read(source, 0, &mut events).map_err(|e| note(source, e.offset, e.message))?;
    let mut converter = Converter {
        source,
        prefix: prefix(&events),
        layout,
        edits: Vec::new(),
        notes: Vec::new(),
        open: Vec::new(),
    };
    converter.run(&events);
    let Converter {
        mut edits, mut notes, ..
    } = converter;

    edits.sort_by_key(|edit| edit.start);
    let mut html = String::with_capacity(source.len());
    let mut from = 0;
    for edit in edits {
        html.push_str(&source[from..edit.start]);
        html.push_str(&edit.text);
        from = edit.end;
    }
    html.push_str(&source[from..]);
    notes.sort_by_key(|(offset, _)| *offset);
    let notes = notes.into_iter().map(|(offset, m)| note(source, offset, m)).collect();
    Ok(Converted { html, notes })
}

/// How many elements of `source` are open inside each other at most; why its tags cannot be read, if they cannot.
pub(crate) fn depth(source: &str) -> Result<usize, Note> {
    let mut events = Vec::new();
    read(source, 0, &mut events).map_err(|e| note(source, e.offset, e.message))?;
    let mut open = 0usize;
    let mut most = 0;
    for event in &events {
        match event {
            Event::Start(tag) if !tag.void && !tag.self_closing => {
                open += 1;
                most = most.max(open);
            }
            Event::End { .. } => open = open.saturating_sub(1),
            Event::Start(_) | Event::Code { .. } => {}
        }
    }
    Ok(most)
}

fn note(source: &str, offset: usize, message: String) -> Note {
    let (line, column) = html::line_column(source, offset);
    Note { line, column, message }
}

/// A tag, or the text of an element that holds code.
enum Event<'s> {
    Start(Element),
    End { name: &'s str, start: usize, end: usize },
    Code { text: &'s str, start: usize },
}

/// Reads the tags of `source`, which starts at `base` of the file, into `events`. An element may be left open, as
/// Wicket lets a `<p>` be.
fn read<'s>(source: &'s str, base: usize, events: &mut Vec<Event<'s>>) -> Result<(), Error> {
    let shift = |e: Error| Error {
        offset: e.offset + base,
        message: e.message,
    };
    let tags = html::start_tags(source).map_err(shift)?;
    let mut from = 0;
    for mut tag in tags {
        end_tags(source, from, tag.start, base, events).map_err(shift)?;
        from = tag.start_tag_end;
        let name = tag.name.to_ascii_lowercase();
        let raw = !tag.self_closing && RAW_TEXT.contains(&name.as_str());
        tag.start += base;
        tag.start_tag_end += base;
        for attribute in &mut tag.attributes {
            attribute.offset += base;
            attribute.end += base;
        }
        events.push(Event::Start(tag));
        if raw {
            let end = source[from..]
                .to_ascii_lowercase()
                .find(&format!("</{name}"))
                .map_or(source.len(), |at| from + at);
            let text = &source[from..end];
            if WITH_MESSAGES.contains(&name.as_str()) {
                read(text, base + from, events)?;
            } else {
                events.push(Event::Code {
                    text,
                    start: base + from,
                });
            }
            from = end;
        }
    }
    end_tags(source, from, source.len(), base, events).map_err(shift)
}

/// Reads the end tags from `from` to `to`, where no start tag is.
fn end_tags<'s>(
    source: &'s str,
    mut from: usize,
    to: usize,
    base: usize,
    events: &mut Vec<Event<'s>>,
) -> Result<(), Error> {
    while let Some(at) = source[from..to].find('<').map(|at| from + at) {
        let rest = &source[at..to];
        if rest.starts_with("<!--") {
            from = html::comment_end(source, at)?;
        } else if rest.starts_with("<![CDATA[") {
            from = rest.find("]]>").map_or(to, |end| at + end + 3);
        } else if let Some(tag) = rest.strip_prefix("</") {
            let end = tag.find('>').map_or(to, |end| at + 2 + end + 1);
            let name = source[at + 2..end].trim_end_matches('>').trim();
            events.push(Event::End {
                name,
                start: base + at,
                end: base + end,
            });
            from = end;
        } else {
            from = at + 1;
        }
    }
    Ok(())
}

/// The prefix the template gives Wicket's namespace.
fn prefix(events: &[Event<'_>]) -> String {
    let declared = events.iter().find_map(|event| match event {
        Event::Start(tag) => tag.attributes.iter().find_map(namespace),
        _ => None,
    });
    declared.unwrap_or(PREFIX).to_ascii_lowercase()
}

/// The prefix `attribute` declares for Wicket's namespace.
fn namespace(attribute: &Attribute) -> Option<&str> {
    let prefix = attribute.name.strip_prefix("xmlns:")?;
    let wickets = attribute
        .value
        .as_deref()
        .is_some_and(|value| value.contains(NAMESPACE));
    (wickets || prefix.eq_ignore_ascii_case(PREFIX)).then_some(prefix)
}

struct Edit {
    start: usize,
    end: usize,
    text: String,
}

/// An element of Wicket whose end tag is still to come.
struct Open {
    /// Its name without the prefix.
    name: String,
    /// What its end tag becomes.
    end: String,
}

struct Converter<'s> {
    source: &'s str,
    prefix: String,
    layout: Option<&'s str>,
    edits: Vec<Edit>,
    notes: Vec<(usize, String)>,
    open: Vec<Open>,
}

impl Converter<'_> {
    fn run(&mut self, events: &[Event<'_>]) {
        self.drop_declaration();
        let mut at = 0;
        while let Some(event) = events.get(at) {
            at += 1;
            match event {
                Event::Start(tag) => match self.local(&tag.name) {
                    Some(name) => at = self.element(&name, tag, events, at),
                    None => {
                        self.plain(tag);
                        self.attributes(tag);
                    }
                },
                Event::End { name, start, end } => {
                    if NO_END.iter().any(|ends| ends.eq_ignore_ascii_case(name)) {
                        self.edit(*start, *end, "");
                    } else if let Some(name) = self.local(name)
                        && let Some(found) = self.open.iter().rposition(|open| open.name == name)
                    {
                        let open = self.open.remove(found);
                        self.edit(*start, *end, open.end);
                    }
                }
                Event::Code { text, start } => {
                    if let Some(found) = text.find(&format!("{}:", self.prefix)) {
                        self.note(
                            start + found,
                            "Bails reads no tag nor text inside a script or a style sheet: give the script its data in \
                             an attribute, as `data-…`",
                        );
                    }
                }
            }
        }
    }

    /// The name after Wicket's prefix, in lowercase, if `name` has it.
    fn local(&self, name: &str) -> Option<String> {
        let (prefix, local) = name.split_once(':')?;
        prefix
            .eq_ignore_ascii_case(&self.prefix)
            .then(|| local.to_ascii_lowercase())
    }

    fn edit(&mut self, start: usize, end: usize, text: impl Into<String>) {
        let text = text.into();
        self.edits.push(Edit { start, end, text });
    }

    fn note(&mut self, offset: usize, message: impl Into<String>) {
        self.notes.push((offset, message.into()));
    }

    /// Drops the XML declaration at the start: Wicket does not write it, and a browser that gets one before the
    /// doctype shows the page as those of the nineties.
    fn drop_declaration(&mut self) {
        let text = self.source.trim_start_matches('\u{feff}');
        if text.trim_start().starts_with("<?xml")
            && let Some(end) = self.source.find("?>")
        {
            let after = end + 2;
            let blank = self.source[after..].len() - self.source[after..].trim_start().len();
            self.edit(0, after + blank, "");
        }
    }

    /// Converts the element of Wicket `tag`, named `name` without its prefix; gives the event to go on with, which is
    /// `next` unless what the element holds goes.
    fn element(&mut self, name: &str, tag: &Element, events: &[Event<'_>], next: usize) -> usize {
        let renamed = match name {
            "panel" | "container" | "remove" | "border" | "head" | "enclosure" | "message" | "label" | "fragment"
            | "extend" | "body" | "child" => format!("bails:{name}"),
            "header-items" => "bails:head-items".to_owned(),
            "link" => {
                self.edit(tag.start, tag.start_tag_end, "");
                self.opened(tag, name, String::new());
                return next;
            }
            _ => {
                self.note(tag.start, format!("Bails has no <{}>: it is left as it was", tag.name));
                self.opened(tag, name, format!("</{}>", tag.name));
                self.attributes(tag);
                return next;
            }
        };
        if name == "panel" && self.drop_panel(tag, events, next) {
            return next;
        }
        if matches!(name, "body" | "child") && !tag.self_closing {
            return self.placeholder(name, tag, events, next);
        }
        self.edit(tag.start + 1, tag.start + 1 + tag.name.len(), renamed.as_str());
        let mut end = format!("</{renamed}>");
        match name {
            "extend" => {
                let layout = self.layout.filter(|layout| !layout.contains('"'));
                if layout.is_none() {
                    self.note(
                        tag.start,
                        "the layout is not known, as the class it extends was not found: write its file in `layout`",
                    );
                }
                let layout = layout.unwrap_or("layout.html");
                let at = tag.start + 1 + tag.name.len();
                self.edit(at, at, format!(" layout=\"{layout}\""));
                self.attributes(tag);
            }
            "fragment" => {
                for attribute in &tag.attributes {
                    if self.local(&attribute.name).as_deref() == Some("id") {
                        let id = self.id(attribute);
                        self.edit(attribute.offset, attribute.end, format!("name=\"{id}\""));
                    } else {
                        self.attribute(tag, attribute);
                    }
                }
            }
            "enclosure" => {
                for attribute in &tag.attributes {
                    if attribute.name.eq_ignore_ascii_case("child") {
                        self.path(attribute, "child");
                    } else {
                        self.attribute(tag, attribute);
                    }
                }
            }
            "message" => self.message(tag),
            "label" => {
                let key = tag.attributes.iter().find(|a| a.name.eq_ignore_ascii_case("key"));
                if let Some(attribute) = key {
                    let key = names::key(attribute.value.as_deref().unwrap_or(""));
                    self.remove(attribute);
                    let message = format!("<bails:message key=\"{key}\"/>");
                    if tag.self_closing {
                        self.edit(tag.start_tag_end - 2, tag.start_tag_end, format!(">{message}{end}"));
                    } else {
                        self.edit(tag.start_tag_end, tag.start_tag_end, format!("{message}<bails:remove>"));
                        end = format!("</bails:remove>{end}");
                    }
                }
                // One out of any label names its field itself: a label is written around it.
                let field = tag
                    .attributes
                    .iter()
                    .find(|a| a.name.eq_ignore_ascii_case("for") || self.local(&a.name).as_deref() == Some("for"));
                if let Some(attribute) = field {
                    let value = attribute.value.as_deref().unwrap_or("");
                    if let Some(path) = names::path(value) {
                        self.remove(attribute);
                        self.edit(tag.start, tag.start, format!("<label bails:for=\"{path}\">"));
                        if tag.self_closing {
                            self.edit(tag.start_tag_end, tag.start_tag_end, "</label>");
                        } else {
                            end.push_str("</label>");
                        }
                    } else {
                        self.note(
                            attribute.offset,
                            format!("`{value}` is no path from this level down: it is left as it was"),
                        );
                    }
                }
            }
            _ => self.attributes(tag),
        }
        self.opened(tag, name, end);
        next
    }

    fn opened(&mut self, tag: &Element, name: &str, end: String) {
        if !tag.self_closing {
            self.open.push(Open {
                name: name.to_owned(),
                end,
            });
        }
    }

    /// Drops the tags of the `<wicket:panel>` `tag` when the template extends another, outside of it: Wicket shows what
    /// `<wicket:extend>` holds alone, in the markup of the class it extends. Whether it did.
    fn drop_panel(&mut self, tag: &Element, events: &[Event<'_>], next: usize) -> bool {
        let extends = |event: &Event<'_>| matches!(event, Event::Start(tag) if self.local(&tag.name).as_deref() == Some("extend"));
        // One inside the `<wicket:extend>` may be what the component shows.
        if self.open.iter().any(|open| open.name == "extend") || !events.iter().any(extends) {
            return false;
        }
        let is_end = |event: &Event<'_>| matches!(event, Event::End { name, .. } if self.local(name).as_deref() == Some("panel"));
        let mut inside = events[next..].iter().take_while(|event| !is_end(event));
        if tag.self_closing || !inside.any(extends) {
            self.note(
                tag.start,
                "what this <wicket:panel> holds is not shown, as <wicket:extend> is beside it: take it out, or put it in \
                 what extends",
            );
        }
        self.edit(tag.start, tag.start_tag_end, "");
        self.opened(tag, "panel", String::new());
        true
    }

    /// Converts a `<wicket:body>` or a `<wicket:child>`, whose place takes the markup of others: what it holds is a
    /// preview, and goes.
    fn placeholder(&mut self, name: &str, tag: &Element, events: &[Event<'_>], next: usize) -> usize {
        let mut depth = 0usize;
        for (at, event) in events.iter().enumerate().skip(next) {
            match event {
                Event::Start(inner) if !inner.self_closing && self.local(&inner.name).as_deref() == Some(name) => {
                    depth += 1;
                }
                Event::End { name: ends, start, end } if self.local(ends).as_deref() == Some(name) => {
                    if depth > 0 {
                        depth -= 1;
                        continue;
                    }
                    if name == "child" && !self.source[tag.start_tag_end..*start].trim().is_empty() {
                        self.note(
                            tag.start,
                            "what <wicket:child> holds is dropped, as <bails:child/> holds nothing: a page that is \
                             the layout alone shows it in a template of its own",
                        );
                    }
                    self.edit(tag.start, *end, format!("<bails:{name}/>"));
                    return at + 1;
                }
                _ => {}
            }
        }
        self.edit(tag.start, tag.start_tag_end, format!("<bails:{name}/>"));
        next
    }

    fn message(&mut self, tag: &Element) {
        for attribute in &tag.attributes {
            if attribute.name.eq_ignore_ascii_case("key") {
                let key = names::key(attribute.value.as_deref().unwrap_or(""));
                self.edit(attribute.offset, attribute.end, format!("key=\"{key}\""));
            } else if attribute.name.eq_ignore_ascii_case("escape") {
                self.remove(attribute);
                if attribute.value.as_deref() == Some("false") {
                    self.note(
                        attribute.offset,
                        "a text of Bails never holds markup, so the tags in this one show as written: put them in the \
                         template",
                    );
                }
            } else {
                self.attribute(tag, attribute);
            }
        }
    }

    /// Notes what a plain element does that a page of Bails does not let it.
    fn plain(&mut self, tag: &Element) {
        let linked = self.open.iter().any(|open| open.name == "link");
        for attribute in &tag.attributes {
            let name = attribute.name.to_ascii_lowercase();
            let value = attribute.value.as_deref().unwrap_or("").trim();
            let code = name.len() > 2 && name.starts_with("on") && name.bytes().all(|b| b.is_ascii_alphabetic());
            let script = value
                .get(.."javascript:".len())
                .is_some_and(|scheme| scheme.eq_ignore_ascii_case("javascript:"));
            if code || script {
                self.note(
                    attribute.offset,
                    format!("a page of Bails runs no code in an attribute: move that of `{name}` to a script's file"),
                );
            } else if name == "style" {
                self.note(
                    attribute.offset,
                    "the Content-Security-Policy of Bails refuses a `style` in the markup: use a class",
                );
            } else if linked && (name == "href" || name == "src") && is_beside(value) {
                self.linked(tag, attribute, value);
            }
        }
    }

    /// Converts a file that `<wicket:link>` resolved to a `bails:asset` where Bails has one, and notes any other link.
    fn linked(&mut self, tag: &Element, attribute: &Attribute, value: &str) {
        if is_asset(tag, value) {
            self.edit(attribute.offset, attribute.end, format!("bails:asset=\"{value}\""));
            return;
        }
        let file = value.split(['?', '#']).next().unwrap_or(value);
        let class = file.rsplit('/').next().unwrap_or(file);
        let message = match class.strip_suffix(".html") {
            Some(class) => {
                let class = names::snake(class);
                let page = names::page(&class);
                format!(
                    "<wicket:link> linked `{value}` to its page: write `bails:page=\"{page}\"`, with the name the page \
                     is mounted by, or its URL"
                )
            }
            None => format!(
                "<wicket:link> resolved `{value}` from the class's folder: write its URL, or make the file an asset"
            ),
        };
        self.note(attribute.offset, message);
    }

    fn attributes(&mut self, tag: &Element) {
        for attribute in &tag.attributes {
            self.attribute(tag, attribute);
        }
    }

    fn attribute(&mut self, tag: &Element, attribute: &Attribute) {
        if namespace(attribute).is_some() {
            self.remove(attribute);
            return;
        }
        let Some(name) = self.local(&attribute.name) else {
            return;
        };
        match name.as_str() {
            "id" => {
                let id = self.id(attribute);
                self.edit(attribute.offset, attribute.end, format!("bails:id=\"{id}\""));
            }
            "for" => {
                if self.path(attribute, "bails:for") {
                    self.remove_written(tag, "for");
                }
            }
            "enclosure" => {
                if attribute.value.as_deref().is_none_or(str::is_empty) {
                    self.edit(attribute.offset, attribute.end, "bails:enclosure");
                } else {
                    self.path(attribute, "bails:enclosure");
                }
            }
            "message" => self.message_attributes(tag, attribute),
            _ => self.note(
                attribute.offset,
                format!("Bails has no `{}`: it is left as it was", attribute.name),
            ),
        }
    }

    /// Converts `wicket:message="title:search.title,alt:logo"`, but for the attributes that take no text.
    fn message_attributes(&mut self, tag: &Element, attribute: &Attribute) {
        let mut taken: Vec<String> = Vec::new();
        let mut left = Vec::new();
        for part in attribute.value.as_deref().unwrap_or("").split(',') {
            let Some((name, key)) = part.split_once(':') else {
                if !part.trim().is_empty() {
                    left.push(part.trim());
                    self.note(
                        attribute.offset,
                        format!("`{}` names no attribute and key", part.trim()),
                    );
                }
                continue;
            };
            let name = name.trim().to_ascii_lowercase();
            let refused = takes_no_text(&name).or_else(|| {
                (name == "value" && !is_caption(tag))
                    .then(|| "only the `value` of an <input> that is a button takes a text".to_owned())
            });
            if let Some(why) = refused {
                left.push(part.trim());
                self.note(attribute.offset, format!("{why}: `{}` is left as it was", part.trim()));
                continue;
            }
            self.remove_written(tag, &name);
            taken.push(format!("bails:message-{name}=\"{}\"", names::key(key.trim())));
        }
        if !left.is_empty() || taken.is_empty() {
            taken.push(format!("{}=\"{}\"", attribute.name, left.join(",")));
        }
        self.edit(attribute.offset, attribute.end, taken.join(" "));
    }

    /// The id `attribute` holds, in Bails, with a note when it changed: the Java code names it too.
    fn id(&mut self, attribute: &Attribute) -> String {
        let value = attribute.value.as_deref().unwrap_or("");
        let id = names::id(value);
        if id != value {
            self.note(attribute.offset, format!("the id `{value}` is `{id}` in Bails"));
        }
        id
    }

    /// Writes the path of ids of `attribute` as the attribute `name`; whether it could.
    fn path(&mut self, attribute: &Attribute, name: &str) -> bool {
        let value = attribute.value.as_deref().unwrap_or("");
        match names::path(value) {
            Some(path) => {
                self.edit(attribute.offset, attribute.end, format!("{name}=\"{path}\""));
                true
            }
            None => {
                self.note(
                    attribute.offset,
                    format!("`{value}` is no path from this level down: it is left as it was"),
                );
                false
            }
        }
    }

    /// Removes the attribute `name` that `tag` writes itself, which Wicket replaced.
    fn remove_written(&mut self, tag: &Element, name: &str) {
        if let Some(written) = tag.attributes.iter().find(|a| a.name.eq_ignore_ascii_case(name)) {
            self.remove(written);
        }
    }

    /// Removes `attribute`, with the white space before it.
    fn remove(&mut self, attribute: &Attribute) {
        let start = self.source[..attribute.offset].trim_end().len();
        if self
            .edits
            .iter()
            .all(|edit| edit.start != start || edit.end != attribute.end)
        {
            self.edit(start, attribute.end, "");
        }
    }
}

/// Whether `tag` is an `<input>` whose `value` is its caption.
fn is_caption(tag: &Element) -> bool {
    let kind = tag.attributes.iter().find(|a| a.name.eq_ignore_ascii_case("type"));
    let kind = kind.and_then(|kind| kind.value.as_deref()).unwrap_or("");
    tag.is("input") && CAPTION_TYPES.iter().any(|caption| caption.eq_ignore_ascii_case(kind))
}

/// Whether the file at `path`, next to the template, is one that `tag` names with `bails:asset`.
fn is_asset(tag: &Element, path: &str) -> bool {
    let content_type = path
        .rsplit_once('.')
        .and_then(|(_, extension)| assets::content_type(extension));
    let named = ["img", "source", "video", "audio", "track", "a"]
        .iter()
        .any(|name| tag.name.eq_ignore_ascii_case(name));
    named && content_type.is_some() && assets::path_problem(path).is_none()
}

/// Whether `url` is a path from the file it is in.
fn is_beside(url: &str) -> bool {
    let first = url.split('/').next().unwrap_or(url);
    !url.is_empty() && !url.starts_with(['/', '#', '?']) && !first.contains(':')
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The template of `source`, which the reader of `#[template]` takes, and its notes.
    fn converted(source: &str) -> (String, Vec<String>) {
        let converted = convert(source, Some("layout.html")).expect("it is read");
        if let Err(e) = bails_template::template::read(&converted.html, "t.html") {
            panic!("{}: {}", converted.html, e.message);
        }
        let notes = converted.notes.iter();
        let notes = notes
            .map(|n| format!("{}:{}: {}", n.line, n.column, n.message))
            .collect();
        (converted.html, notes)
    }

    fn quiet(source: &str, expected: &str) {
        let (html, notes) = converted(source);
        assert_eq!(html, expected);
        assert_eq!(notes, Vec::<String>::new(), "{source}");
    }

    fn noted(source: &str, expected: &str, note: &str) {
        let (html, notes) = converted(source);
        assert_eq!(html, expected);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains(note), "{notes:?}");
    }

    #[test]
    fn tags_and_ids_change_their_prefix_and_the_rest_stays() {
        quiet(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n<html xmlns:wicket=\"http://wicket.apache.org\" \
             lang='en'>\n<head><wicket:head><meta name=\"a\" content=\"b\"></wicket:head></head><body>\n<!-- \
             wicket:id=\"x\" --><wicket:panel><P wicket:id='name' class=a>Ana</P><wicket:container \
             wicket:id=\"rows\"/></wicket:panel></body></html>",
            "<!DOCTYPE html>\n<html lang='en'>\n<head><bails:head><meta name=\"a\" content=\"b\"></bails:head></head>\
             <body>\n<!-- wicket:id=\"x\" --><bails:panel><P bails:id=\"name\" class=a>Ana</P><bails:container \
             bails:id=\"rows\"/></bails:panel></body></html>",
        );
    }

    #[test]
    fn another_prefix_of_the_namespace_is_read() {
        quiet(
            r#"<w:panel xmlns:w="http://wicket.apache.org/dtds.data/wicket-xhtml1.4-strict.dtd"><b w:id="a"></b></w:panel>"#,
            r#"<bails:panel><b bails:id="a"></b></bails:panel>"#,
        );
    }

    #[test]
    fn layouts_borders_fragments_and_enclosures() {
        quiet(
            "<wicket:extend><b>x</b></wicket:extend>",
            "<bails:extend layout=\"layout.html\"><b>x</b></bails:extend>",
        );
        quiet(
            "<wicket:border><i><wicket:body>as <b>here</b></wicket:body></i></wicket:border>",
            "<bails:border><i><bails:body/></i></bails:border>",
        );
        noted(
            "<main><wicket:child><p>Welcome</p></wicket:child></main>",
            "<main><bails:child/></main>",
            "1:7: what <wicket:child> holds is dropped",
        );
        quiet(
            r#"<wicket:fragment wicket:id="edit"><b wicket:id="a"></b></wicket:fragment>"#,
            r#"<bails:fragment name="edit"><b bails:id="a"></b></bails:fragment>"#,
        );
        quiet(
            r#"<wicket:enclosure child="a:b"><p wicket:id="a"><b wicket:id="b"></b></p></wicket:enclosure><p wicket:enclosure=""><b wicket:id="c"></b></p>"#,
            r#"<bails:enclosure child="a:b"><p bails:id="a"><b bails:id="b"></b></p></bails:enclosure><p bails:enclosure><b bails:id="c"></b></p>"#,
        );
    }

    /// Wicket shows what `<wicket:extend>` holds in the markup of the class it extends, and nothing around it (#35).
    #[test]
    fn a_panel_that_extends_another_is_its_extend() {
        quiet(
            "<wicket:panel><i>Seen by a designer</i><wicket:extend><b>x</b></wicket:extend></wicket:panel>",
            "<i>Seen by a designer</i><bails:extend layout=\"layout.html\"><b>x</b></bails:extend>",
        );
        for source in [
            "<wicket:panel><i>y</i></wicket:panel><wicket:extend><b>x</b></wicket:extend>",
            "<wicket:extend><b>x</b></wicket:extend><wicket:panel><i>y</i></wicket:panel>",
        ] {
            let (html, notes) = converted(source);
            assert!(!html.contains("panel"), "{html}");
            assert!(notes.len() == 1 && notes[0].contains("is not shown"), "{notes:?}");
        }
        // Which of the two the component shows is not told here.
        let inside = "<wicket:extend>a<wicket:panel>b</wicket:panel></wicket:extend>";
        let converted = convert(inside, Some("layout.html")).unwrap();
        assert!(
            converted.html.contains("a<bails:panel>b</bails:panel>"),
            "{}",
            converted.html
        );
        let refused = crate::templates::refused(&converted.html, "t.html").unwrap();
        assert!(
            refused.message.contains("take the tags of the other out"),
            "{}",
            refused.message
        );
    }

    #[test]
    fn an_unknown_layout_is_noted() {
        let converted = convert("<wicket:extend></wicket:extend>", None).unwrap();
        assert_eq!(converted.html, "<bails:extend layout=\"layout.html\"></bails:extend>");
        assert!(converted.notes[0].message.contains("the layout is not known"));
    }

    #[test]
    fn texts_in_tags_titles_and_attributes() {
        quiet(
            r#"<title><wicket:message key="page.title">Shop</wicket:message></title><p><wicket:message key="a"/></p>"#,
            r#"<title><bails:message key="page-title">Shop</bails:message></title><p><bails:message key="a"/></p>"#,
        );
        quiet(
            r#"<input title="Old" wicket:message="title:search.title, placeholder:hint"><input type="submit" value="Go" wicket:message="value:go">"#,
            r#"<input bails:message-title="search-title" bails:message-placeholder="hint"><input type="submit" bails:message-value="go">"#,
        );
        noted(
            r#"<p><wicket:message key="a" escape="false"/></p>"#,
            r#"<p><bails:message key="a"/></p>"#,
            "never holds markup",
        );
    }

    #[test]
    fn an_end_tag_html_does_not_have_goes() {
        quiet(
            r#"<td><input wicket:id="a"></input></td>"#,
            r#"<td><input bails:id="a"></td>"#,
        );
    }

    #[test]
    fn labels_name_their_fields() {
        quiet(
            r#"<label for="x" wicket:for="name"><wicket:label key="a.b">N</wicket:label></label><input wicket:id="name">"#,
            r#"<label bails:for="name"><bails:label><bails:message key="a-b"/><bails:remove>N</bails:remove></bails:label></label><input bails:id="name">"#,
        );
        quiet(
            r#"<label wicket:for="name"><wicket:label key="a"/></label><input wicket:id="name">"#,
            r#"<label bails:for="name"><bails:label><bails:message key="a"/></bails:label></label><input bails:id="name">"#,
        );
    }

    /// `#[template]` takes a `<bails:label>` only inside a label, and without attributes (#35).
    #[test]
    fn a_label_out_of_any_label_gets_one_for_its_field() {
        quiet(
            r#"<input type="checkbox" wicket:id="check"/><wicket:label for="check"/>"#,
            r#"<input type="checkbox" bails:id="check"/><label bails:for="check"><bails:label/></label>"#,
        );
        quiet(
            r#"<wicket:label for="check" key="a.b">N</wicket:label><input wicket:id="check"><wicket:label for="check" key="c"/>"#,
            r#"<label bails:for="check"><bails:label><bails:message key="a-b"/><bails:remove>N</bails:remove></bails:label></label><input bails:id="check"><label bails:for="check"><bails:label><bails:message key="c"/></bails:label></label>"#,
        );
        let converted = convert(r#"<wicket:label for="..:x"/>"#, None).unwrap();
        assert_eq!(converted.html, r#"<bails:label for="..:x"/>"#);
        assert!(converted.notes[0].message.contains("no path from this level down"));
    }

    #[test]
    fn an_id_bails_does_not_take_changes_and_is_noted() {
        noted(
            r#"<b wicket:id="address.city"></b>"#,
            r#"<b bails:id="address-city"></b>"#,
            "1:4: the id `address.city` is `address-city` in Bails",
        );
    }

    #[test]
    fn links_lose_wicket_link_and_are_noted() {
        noted(
            r#"<wicket:link><a href="OrdersPage.html">O</a><a href="/x">X</a></wicket:link><a href="b.html">B</a>"#,
            r#"<a href="OrdersPage.html">O</a><a href="/x">X</a><a href="b.html">B</a>"#,
            "bails:page=\"orders\"",
        );
        noted(
            r#"<wicket:link><img src="../logo.png"></wicket:link>"#,
            r#"<img src="../logo.png">"#,
            "from the class's folder",
        );
        quiet(
            r#"<wicket:link><img alt="" src="img/logo.png"><a href="terms.pdf">T</a></wicket:link>"#,
            r#"<img alt="" bails:asset="img/logo.png"><a bails:asset="terms.pdf">T</a>"#,
        );
    }

    #[test]
    fn code_and_styles_in_attributes_are_noted() {
        for (html, note) in [
            (r#"<a onclick="go()">x</a>"#, "`onclick`"),
            (r#"<a href=" JavaScript:go()">x</a>"#, "`href`"),
            (r#"<a style="color: red">x</a>"#, "use a class"),
            (
                r#"<script>var a = "<wicket:message key='a'/>";</script>"#,
                "1:19: Bails reads no tag",
            ),
        ] {
            noted(html, html, note);
        }
        quiet("<a on=\"1\" href=\"/a:b\">é</a>", "<a on=\"1\" href=\"/a:b\">é</a>");
    }

    #[test]
    fn what_bails_lacks_is_left_and_noted() {
        for (source, message) in [
            ("<wicket:svg>x</wicket:svg>", "Bails has no <wicket:svg>"),
            (r#"<b wicket:new="x"></b>"#, "Bails has no `wicket:new`"),
            (r#"<b wicket:for="..:x"></b>"#, "no path from this level down"),
            (r#"<b wicket:message="href:x"></b>"#, "`href:x` is left"),
            (r#"<input wicket:message="value:x">"#, "`value:x` is left"),
        ] {
            let converted = convert(source, None).unwrap();
            assert_eq!(converted.html, source);
            assert_eq!(converted.notes.len(), 1);
            assert!(converted.notes[0].message.contains(message), "{:?}", converted.notes);
        }
    }

    #[test]
    fn a_tag_that_cannot_be_read_is_an_error_where_it_is() {
        let error = convert("<p>\n<b wicket:id=\"a\"", None).unwrap_err();
        assert_eq!((error.line, error.column), (2, 1));
        assert!(convert("<title><b a='</title>", None).is_err());
    }
}
