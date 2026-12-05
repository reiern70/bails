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
}
