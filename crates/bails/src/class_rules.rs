//! Classes a component adds to the elements the templates inside it write (#1202).

use std::fmt;

use crate::RenderContext;
use crate::html::escape;

/// Classes added to the elements of the templates inside a component by the classes those have (#1202): a dialog that
/// [gives](crate::Component::provide) them dresses the `class="modal-dialog-header"` its template writes as the look
/// of the page says, also in an Ajax update of a part of it. The nearest rules given are the ones that count.
#[derive(Clone, Copy)]
pub struct ClassRules {
    classes: &'static [&'static str],
    added: fn(&RenderContext<'_>, &str) -> String,
}

impl ClassRules {
    /// Rules that give an element with one of `classes` those `added` gives for it, separated by spaces, but the ones
    /// it has.
    pub fn new(classes: &'static [&'static str], added: fn(&RenderContext<'_>, &str) -> String) -> Self {
        Self { classes, added }
    }

    /// The classes, escaped, to add to an element whose `class` is `value`, escaped; `None` for none.
    pub(crate) fn added_to(&self, cx: &RenderContext<'_>, value: &str) -> Option<String> {
        let mut words: Vec<String> = Vec::new();
        for class in value
            .split_ascii_whitespace()
            .filter(|class| self.classes.contains(class))
        {
            for word in (self.added)(cx, class).split_ascii_whitespace().map(escape) {
                if !words.contains(&word) && !value.split_ascii_whitespace().any(|own| own == word) {
                    words.push(word);
                }
            }
        }
        (!words.is_empty()).then(|| words.join(" "))
    }

    /// The static HTML `html` with the classes added to its start tags; `None` when it stays as it is. It starts in a
    /// start tag when `in_tag`, and may end in one.
    pub(crate) fn dress(&self, cx: &RenderContext<'_>, html: &str, in_tag: bool) -> Option<String> {
        if !self.classes.iter().any(|class| html.contains(class)) {
            return None;
        }
        let mut out = String::with_capacity(html.len() + 64);
        let mut copied = 0;
        for (start, end) in class_values(html, in_tag) {
            let quoted = html[start..end].starts_with(['"', '\'']);
            let value = if quoted {
                &html[start + 1..end - 1]
            } else {
                &html[start..end]
            };
            if let Some(added) = self.added_to(cx, value) {
                let quote = if quoted { &html[start..=start] } else { "\"" };
                out.push_str(&html[copied..start]);
                for part in [quote, value, " ", &added, quote] {
                    out.push_str(part);
                }
                copied = end;
            }
        }
        (copied > 0).then(|| {
            out.push_str(&html[copied..]);
            out
        })
    }
}

impl fmt::Debug for ClassRules {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClassRules")
            .field("classes", &self.classes)
            .finish_non_exhaustive()
    }
}

/// Where the values of the `class` attributes of the start tags of `html` are, with their quotes: not those in its
/// comments, its texts and its raw texts.
fn class_values(html: &str, in_tag: bool) -> Vec<(usize, usize)> {
    let bytes = html.as_bytes();
    let find = |from: usize, end: &str| html[from..].find(end).map_or(html.len(), |at| from + at + end.len());
    let mut values = Vec::new();
    let mut at = 0;
    let mut tag = in_tag.then_some("");
    loop {
        let Some(name) = tag.take() else {
            let Some(open) = html[at..].find('<').map(|open| at + open) else {
                return values;
            };
            at = open + 1;
            if html[open..].starts_with("<!--") {
                at = find(open + 4, "-->");
            } else if bytes.get(at).is_some_and(u8::is_ascii_alphabetic) {
                let end = html[at..]
                    .find(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
                    .map_or(html.len(), |end| at + end);
                tag = Some(&html[at..end]);
                at = end;
            }
            continue;
        };
        // The attributes, up to the `>`.
        loop {
            while bytes
                .get(at)
                .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b'/')
            {
                at += 1;
            }
            match bytes.get(at) {
                None => return values,
                Some(b'>') => break,
                Some(_) => {}
            }
            let start = at;
            at += 1;
            while bytes
                .get(at)
                .is_some_and(|byte| !byte.is_ascii_whitespace() && !matches!(byte, b'=' | b'>' | b'/'))
            {
                at += 1;
            }
            let attribute = &html[start..at];
            let mut equals = at;
            while bytes.get(equals).is_some_and(u8::is_ascii_whitespace) {
                equals += 1;
            }
            if bytes.get(equals) != Some(&b'=') {
                continue;
            }
            at = equals + 1;
            while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
                at += 1;
            }
            let value = at;
            match bytes.get(at) {
                Some(quote @ (b'"' | b'\'')) => {
                    let Some(end) = bytes[at + 1..].iter().position(|byte| byte == quote) else {
                        return values;
                    };
                    at += end + 2;
                }
                _ => {
                    while bytes
                        .get(at)
                        .is_some_and(|byte| !byte.is_ascii_whitespace() && *byte != b'>')
                    {
                        at += 1;
                    }
                }
            }
            if attribute.eq_ignore_ascii_case("class") && at > value {
                values.push((value, at));
            }
        }
        at += 1;
        if let Some(raw) = ["script", "style", "textarea", "title"]
            .into_iter()
            .find(|raw| name.eq_ignore_ascii_case(raw))
        {
            let end = format!("</{raw}");
            at = html[at..]
                .to_ascii_lowercase()
                .find(&end)
                .map_or(html.len(), |found| at + found);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::class_values;

    fn values(html: &str, in_tag: bool) -> Vec<&str> {
        class_values(html, in_tag)
            .into_iter()
            .map(|(start, end)| &html[start..end])
            .collect()
    }

    #[test]
    fn the_classes_of_start_tags_are_found_and_no_others() {
        assert_eq!(
            values(
                "<!-- <p class=\"no\"> --><div id=x class=\"a b\"><p CLASS = 'c'>class=\"no\" 1 < 2</p>\
                 <br class=d><i data-class=\"no\" title='<b class=\"no\">' class=\"é\"/><textarea class=\"e\">\
                 <p class=\"no\"></TEXTAREA><b hidden class=\"f\"",
                false
            ),
            ["\"a b\"", "'c'", "d", "\"é\"", "\"e\"", "\"f\""]
        );
        assert_eq!(values(" class=\"a\">class=\"no\"", true), ["\"a\""]);
        assert_eq!(values("class=\"no\">", false), [""; 0]);
        assert_eq!(values("<p class=\"open", false), [""; 0]);
    }
}
