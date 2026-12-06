//! The path of a component in the page's tree: `form:name`.
//!
//! Callbacks (#6), Ajax updates (#10), feedback messages (#9) and texts (#11) address a component by its path. A path
//! is the list of `bails:id`s from the page down to the component, joined by `:`. The page itself has the empty
//! path, the root. Since the tree lives for one request and has no parent pointers, the path is computed while
//! rendering ([`RenderContext::path`](crate::RenderContext::path)) and while dispatching an event.

use std::fmt;
use std::str::FromStr;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The path of a component: the `bails:id`s from the page down to it, joined by `:`.
///
/// Each segment is a non-empty run of ASCII letters, digits, `_` and `-`. Templates (#2) check their ids against that
/// at compile time; a list (#3) turns the keys of its items into such segments.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ComponentPath {
    // The segments joined by SEPARATOR; empty for the root.
    text: String,
}

/// A path or segment that breaks the rules of [`ComponentPath`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathError {
    text: String,
    problem: &'static str,
}

impl ComponentPath {
    /// The separator between segments.
    pub const SEPARATOR: char = ':';

    /// The prefix of [`markup_id`](Self::markup_id), which keeps the generated ids apart from the template's own.
    pub const MARKUP_ID_PREFIX: &'static str = "bails-";

    /// The path of the page itself.
    pub fn root() -> Self {
        Self::default()
    }

    /// Reads a path such as `form:name`; the empty text is the root.
    pub fn parse(text: &str) -> Result<Self, PathError> {
        if !text.is_empty() {
            for segment in text.split(Self::SEPARATOR) {
                check_segment(segment).map_err(|problem| PathError {
                    text: text.to_owned(),
                    problem,
                })?;
            }
        }
        Ok(Self { text: text.to_owned() })
    }

    /// Whether `id` can be one segment of a path.
    pub fn is_valid_segment(id: &str) -> bool {
        check_segment(id).is_ok()
    }

    /// The path of this component's child `id`.
    pub fn child(&self, id: &str) -> Result<Self, PathError> {
        let mut child = self.clone();
        child.push(id)?;
        Ok(child)
    }

    /// Goes down to the child `id`, in place; [`pop`](Self::pop) goes back up.
    pub fn push(&mut self, id: &str) -> Result<(), PathError> {
        check_segment(id).map_err(|problem| PathError {
            text: id.to_owned(),
            problem,
        })?;
        if !self.text.is_empty() {
            self.text.push(Self::SEPARATOR);
        }
        self.text.push_str(id);
        Ok(())
    }

    /// Goes up to the parent, in place, and returns the segment left behind; `None` at the root.
    pub fn pop(&mut self) -> Option<String> {
        if self.text.is_empty() {
            return None;
        }
        match self.text.rfind(Self::SEPARATOR) {
            Some(at) => {
                let last = self.text[at + 1..].to_owned();
                self.text.truncate(at);
                Some(last)
            }
            None => Some(std::mem::take(&mut self.text)),
        }
    }

    /// The parent's path; `None` for the root.
    pub fn parent(&self) -> Option<Self> {
        let mut parent = self.clone();
        parent.pop().map(|_| parent)
    }

    /// The last segment, the component's own `bails:id`; `None` for the root.
    pub fn id(&self) -> Option<&str> {
        self.segments().next_back()
    }

    /// The segments, from the page down; none for the root.
    pub fn segments(&self) -> impl DoubleEndedIterator<Item = &str> {
        self.text.split(Self::SEPARATOR).filter(|segment| !segment.is_empty())
    }

    /// The number of segments, how deep the component is; 0 for the root.
    pub fn depth(&self) -> usize {
        self.segments().count()
    }

    /// Whether this is the root, the page itself.
    pub fn is_root(&self) -> bool {
        self.text.is_empty()
    }

    /// Whether `ancestor` is this path or one of its ancestors, segment by segment: `form:name` is within `form`
    /// and within the root, but not within `for`.
    pub fn is_within(&self, ancestor: &ComponentPath) -> bool {
        ancestor.is_root()
            || self.text == ancestor.text
            || (self.text.starts_with(&ancestor.text) && self.text[ancestor.text.len()..].starts_with(Self::SEPARATOR))
    }

    /// This path and its ancestors, from here up to the root, in the order texts are looked up (#11).
    pub fn ancestors(&self) -> impl Iterator<Item = ComponentPath> {
        std::iter::successors(Some(self.clone()), ComponentPath::parent)
    }

    /// The path as text, `form:name`; empty for the root.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The HTML `id` of the component's element, for Ajax updates (#10): `bails-form:name`.
    ///
    /// It is the same for the same path in every request, so the browser's element and the server's update meet.
    pub fn markup_id(&self) -> String {
        // Made at its exact size, where `format!` would start empty and grow (#141).
        [Self::MARKUP_ID_PREFIX, &self.text].concat()
    }
}

fn check_segment(segment: &str) -> Result<(), &'static str> {
    if segment.is_empty() {
        Err("a segment is empty")
    } else if !segment
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        Err("a segment holds a character other than ASCII letters, digits, '_' and '-'")
    } else {
        Ok(())
    }
}

/// Whether `value` shows as `segment`: `value.to_string() == segment` without the string (#237), how a list or a
/// table finds the row of a path's segment among its keys.
///
/// The value's `Display` writes into a [`fmt::Write`] that checks each piece against what is left of the segment and
/// fails at the first piece that differs from it or runs past its end, which ends the `Display`, as `write!` passes
/// the error on. A value that shows as less than the segment is no match either.
pub(crate) fn shows_as(value: &impl fmt::Display, segment: &str) -> bool {
    use fmt::Write as _;

    // What is left of the segment to match; `None` once a piece did not, so that a `Display` that goes on writing
    // after an error cannot match with its later pieces.
    struct Rest<'a>(Option<&'a [u8]>);

    impl fmt::Write for Rest<'_> {
        fn write_str(&mut self, piece: &str) -> fmt::Result {
            match self.0.and_then(|rest| rest.strip_prefix(piece.as_bytes())) {
                Some(rest) => {
                    self.0 = Some(rest);
                    Ok(())
                }
                None => {
                    self.0 = None;
                    Err(fmt::Error)
                }
            }
        }
    }

    let mut rest = Rest(Some(segment.as_bytes()));
    write!(rest, "{value}").is_ok() && rest.0.is_some_and(<[u8]>::is_empty)
}

impl fmt::Display for ComponentPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// The path as text, so [`EventContext::add`](crate::EventContext::add) takes a path or its text.
impl AsRef<str> for ComponentPath {
    fn as_ref(&self) -> &str {
        &self.text
    }
}

impl FromStr for ComponentPath {
    type Err = PathError;

    fn from_str(text: &str) -> Result<Self, PathError> {
        Self::parse(text)
    }
}

/// A path is stored as its text, `form:name`, as feedback messages keep it with a version of the page's state (#9).
impl Serialize for ComponentPath {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.text)
    }
}

/// A path is read from its text, which must follow the rules of a path.
impl<'de> Deserialize<'de> for ComponentPath {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).map_err(D::Error::custom)
    }
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid component path `{}`: {}", self.text, self.problem)
    }
}

impl std::error::Error for PathError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> ComponentPath {
        ComponentPath::parse(text).unwrap()
    }

    #[test]
    fn a_path_is_read_and_written_as_its_segments_joined_by_colons() {
        let p = path("form:address:street");

        assert_eq!(p.segments().collect::<Vec<_>>(), ["form", "address", "street"]);
        assert_eq!(p.depth(), 3);
        assert_eq!(p.id(), Some("street"));
        assert_eq!(p.to_string(), "form:address:street");
        assert_eq!("form:address:street".parse::<ComponentPath>().unwrap(), p);
    }

    #[test]
    fn a_path_is_stored_as_its_text_and_read_back_only_when_valid() {
        let json = serde_json::to_string(&path("form:name")).unwrap();

        assert_eq!(json, r#""form:name""#);
        assert_eq!(serde_json::from_str::<ComponentPath>(&json).unwrap(), path("form:name"));
        assert!(serde_json::from_str::<ComponentPath>(r#""form::name""#).is_err());
    }

    #[test]
    fn the_empty_text_is_the_root() {
        let root = path("");

        assert!(root.is_root());
        assert_eq!(root, ComponentPath::root());
        assert_eq!(root.depth(), 0);
        assert_eq!(root.id(), None);
        assert_eq!(root.parent(), None);
    }

    #[test]
    fn segments_hold_only_letters_digits_underscores_and_hyphens() {
        assert!(ComponentPath::parse("rows:item-3:first_name").is_ok());
        assert!(ComponentPath::is_valid_segment("A-z_09"));

        for bad in [
            "form:",
            ":form",
            "form::name",
            "form:na me",
            "form:näme",
            "form.name",
            "form:<b>",
        ] {
            assert!(ComponentPath::parse(bad).is_err(), "{bad} should be refused");
        }
        assert!(ComponentPath::root().child("").is_err());
        assert!(ComponentPath::root().child("a:b").is_err());
    }

    #[test]
    fn errors_name_the_path_and_the_problem() {
        let error = ComponentPath::parse("form::name").unwrap_err();

        assert_eq!(
            error.to_string(),
            "invalid component path `form::name`: a segment is empty"
        );
    }

    #[test]
    fn push_and_pop_walk_down_and_up() {
        let mut p = ComponentPath::root();
        p.push("form").unwrap();
        p.push("name").unwrap();
        assert_eq!(p, path("form:name"));

        assert_eq!(p.pop().as_deref(), Some("name"));
        assert_eq!(p, path("form"));
        assert_eq!(p.pop().as_deref(), Some("form"));
        assert!(p.is_root());
        assert_eq!(p.pop(), None);
    }

    #[test]
    fn child_and_parent_are_opposites() {
        let form = path("form");
        let name = form.child("name").unwrap();

        assert_eq!(name, path("form:name"));
        assert_eq!(name.parent(), Some(form));
        assert_eq!(ComponentPath::root().child("form").unwrap(), path("form"));
    }

    #[test]
    fn a_path_is_within_itself_its_ancestors_and_the_root_only() {
        let name = path("form:name");

        assert!(name.is_within(&name));
        assert!(name.is_within(&path("form")));
        assert!(name.is_within(&ComponentPath::root()));
        assert!(!name.is_within(&path("for")));
        assert!(!name.is_within(&path("form:name:first")));
        assert!(!path("formx").is_within(&path("form")));
    }

    #[test]
    fn ancestors_go_from_the_component_up_to_the_root() {
        let found: Vec<String> = path("page:form:name").ancestors().map(|p| p.to_string()).collect();

        assert_eq!(found, ["page:form:name", "page:form", "page", ""]);
    }

    #[test]
    fn the_markup_id_is_the_path_with_a_prefix() {
        assert_eq!(path("form:name").markup_id(), "bails-form:name");
        assert_eq!(path("rows:7:name").markup_id(), path("rows:7:name").markup_id());
    }

    /// A value whose `Display` writes `pieces` one after the other and counts them in `written`; with `ignore`, it
    /// goes on after a piece fails and answers `Ok`, as a careless `Display` may.
    struct Pieces<'a> {
        pieces: &'a [&'a str],
        written: std::cell::Cell<usize>,
        ignore: bool,
    }

    impl<'a> Pieces<'a> {
        fn new(pieces: &'a [&'a str]) -> Self {
            Self {
                pieces,
                written: std::cell::Cell::new(0),
                ignore: false,
            }
        }

        fn ignoring_errors(pieces: &'a [&'a str]) -> Self {
            Self {
                ignore: true,
                ..Self::new(pieces)
            }
        }
    }

    impl fmt::Display for Pieces<'_> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            for piece in self.pieces {
                self.written.set(self.written.get() + 1);
                let result = f.write_str(piece);
                if !self.ignore {
                    result?;
                }
            }
            Ok(())
        }
    }

    #[test]
    fn a_value_shows_as_a_segment_when_its_text_is_the_segment() {
        assert!(shows_as(&42, "42"));
        assert!(shows_as(&"row-7", "row-7"));
        assert!(shows_as(&-3_i64, "-3"));
        assert!(shows_as(&"", ""));
        assert!(!shows_as(&42, "43"));
        assert!(!shows_as(&42, "24"));
        assert!(!shows_as(&"Row", "row"));
    }

    #[test]
    fn a_value_that_shows_as_a_prefix_of_the_segment_or_as_more_is_no_match() {
        assert!(!shows_as(&4, "42"));
        assert!(!shows_as(&"", "42"));
        assert!(!shows_as(&421, "42"));
        assert!(!shows_as(&42, ""));
        assert!(!shows_as(&"row-7-", "row-7"));
    }

    #[test]
    fn a_value_written_in_pieces_is_matched_piece_by_piece() {
        assert!(shows_as(&Pieces::new(&["row", "-", "7"]), "row-7"));
        assert!(shows_as(&Pieces::new(&["row", "", "-7"]), "row-7"));
        assert!(shows_as(&format_args!("{}-{}", "row", 7), "row-7"));
        assert!(!shows_as(&Pieces::new(&["row", "-", "7"]), "row-"));
        assert!(!shows_as(&Pieces::new(&["row", "-", "7"]), "row-78"));
        assert!(!shows_as(&Pieces::new(&["row", "-7"]), "row_7"));
    }

    #[test]
    fn the_match_stops_at_the_first_piece_that_differs_or_runs_past_the_end() {
        let differs = Pieces::new(&["row", "_", "7", "8"]);
        assert!(!shows_as(&differs, "row-78"));
        assert_eq!(differs.written.get(), 2);

        let longer = Pieces::new(&["row", "-78", "9"]);
        assert!(!shows_as(&longer, "row-7"));
        assert_eq!(longer.written.get(), 2);
    }

    #[test]
    fn a_display_that_goes_on_after_a_failed_piece_cannot_match_with_its_later_pieces() {
        let careless = Pieces::ignoring_errors(&["x", "row"]);
        assert!(!shows_as(&careless, "row"));
        assert_eq!(careless.written.get(), 2);

        assert!(shows_as(&Pieces::ignoring_errors(&["ro", "w"]), "row"));
    }

    #[test]
    fn non_ascii_text_is_compared_byte_for_byte() {
        assert!(shows_as(&"año", "año"));
        assert!(shows_as(&Pieces::new(&["a", "ñ", "o"]), "año"));
        assert!(!shows_as(&"año", "ano"));
        assert!(!shows_as(&"ano", "año"));
        assert!(!shows_as(&"añ", "año"));
        // The same letter, composed and decomposed, is not the same text: no Unicode normalization.
        assert!(!shows_as(&"e\u{301}", "\u{e9}"));
    }
}
