//! The places of a page's template where its head items are written (#1579): each marked as the page renders, and the
//! mark replaced by the items once they are known.

use std::fmt::Write as _;
use std::sync::OnceLock;

use crate::HtmlWriter;
use crate::state::random_bytes;

/// What every mark starts with: random, so that no HTML of the page's data can hold one.
fn mark() -> &'static str {
    static MARK: OnceLock<String> = OnceLock::new();
    MARK.get_or_init(|| {
        let mut mark = "<!--bails-".to_owned();
        for byte in random_bytes::<16>() {
            write!(mark, "{byte:02x}").expect("a String takes all");
        }
        mark.push(':');
        mark
    })
}

/// What every mark ends with.
const END: &str = "-->";

/// Writes the mark of the place `name`.
pub(crate) fn write_place(out: &mut HtmlWriter, name: Option<&str>) {
    out.push_raw(mark());
    out.push_raw(name.unwrap_or_default());
    out.push_raw(END);
}

/// The element of the place `name`, as an error names it.
pub(crate) fn place_shown(name: Option<&str>) -> String {
    match name {
        Some(name) => format!("<bails:head-items place=\"{name}\"/>"),
        None => "<bails:head-items/>".to_owned(),
    }
}

/// The places whose marks `html` holds, each with where it is; the name of that of the items without one is empty.
pub(super) fn marked(html: &str) -> Vec<(&str, usize)> {
    html.match_indices(mark())
        .filter_map(|(at, mark)| {
            let (name, _) = html[at + mark.len()..].split_once(END)?;
            Some((name, at))
        })
        .collect()
}

/// `html` with the items of `places` in the place of the mark of each, and without any other; with where the mark of
/// the items without a place was.
pub(super) fn fill(html: &str, places: &[(&str, String)]) -> (String, Option<usize>) {
    let added: usize = places.iter().map(|(_, items)| items.len()).sum();
    let mut out = String::with_capacity(html.len() + added);
    let mut main = None;
    let mut rest = html;
    while let Some((before, marked)) = rest.split_once(mark()) {
        out.push_str(before);
        let Some((name, after)) = marked.split_once(END) else {
            rest = marked;
            break;
        };
        if name.is_empty() {
            main = main.or(Some(out.len()));
        } else if let Some((_, items)) = places.iter().find(|(place, _)| *place == name) {
            out.push_str(items);
        }
        rest = after;
    }
    out.push_str(rest);
    (out, main)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marks_are_replaced_by_the_items_of_their_places() {
        let mut out = HtmlWriter::new();
        out.push_raw("<head>");
        write_place(&mut out, None);
        out.push_raw("<style></style></head>");
        write_place(&mut out, Some("a"));
        out.push_raw("<!--bails-:b-->");
        write_place(&mut out, Some("b"));
        out.push_raw("é");
        assert_eq!(
            marked(out.as_str()).iter().map(|(name, _)| *name).collect::<Vec<_>>(),
            ["", "a", "b"]
        );

        let (html, main) = fill(&out.into_string(), &[("a", "<i></i>".to_owned())]);

        assert_eq!(html, "<head><style></style></head><i></i><!--bails-:b-->é");
        assert_eq!(main, Some("<head>".len()));
    }

    #[test]
    fn html_without_marks_stays() {
        assert_eq!(fill("<p>x</p>", &[]), ("<p>x</p>".to_owned(), None));
    }
}
