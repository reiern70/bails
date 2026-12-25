//! The path of a component in the page's tree: `form:name`.
//!
//! Callbacks (#6), Ajax updates (#10), feedback messages (#9) and texts (#11) address a component by its path. A path
//! is the list of `bails:id`s from the page down to the component, joined by `:`. The page itself has the empty
//! path, the root. Since the tree lives for one request and has no parent pointers, the path is computed while
//! rendering ([`RenderContext::path`](crate::RenderContext::path)) and while dispatching an event.

use std::any::{Any, TypeId};
use std::collections::HashMap;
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

    /// The path a walk made, `text`, not checked again.
    pub(crate) fn walked(text: &str) -> Self {
        Self { text: text.to_owned() }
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

    /// Goes back up to the path it was when [`as_str`](Self::as_str) was `len` bytes long, in place, keeping what it
    /// holds for the next [`push`](Self::push): a walk of a tree goes down and up without making a path per component
    /// (#842).
    pub(crate) fn truncate(&mut self, len: usize) {
        self.text.truncate(len);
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

    /// The path of the component around this one that has it in its child `id`, the nearest of several (#1748): of
    /// `page:editor:form:apply`, `page:editor` for `form`. `None` when no segment is `id`.
    pub fn around(&self, id: &str) -> Option<Self> {
        self.ancestors().find(|path| path.id() == Some(id))?.parent()
    }

    /// The path of its ancestor at `depth`, as text; the whole path when it is not as deep.
    pub(crate) fn prefix(&self, depth: usize) -> &str {
        if depth == 0 {
            return "";
        }
        match self.text.match_indices(Self::SEPARATOR).nth(depth - 1) {
            Some((at, _)) => &self.text[..at],
            None => &self.text,
        }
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

/// Whether `value` shows as `segment`: `value.to_string() == segment` without the string (#237), how
/// [`key_search`] compares a key it cannot compare directly.
///
/// The value's `Display` writes into a [`fmt::Write`] that checks each piece against what is left of the segment and
/// fails at the first piece that differs from it or runs past its end, which ends the `Display`, as `write!` passes
/// the error on. A value that shows as less than the segment is no match either.
fn shows_as(value: &impl fmt::Display, segment: &str) -> bool {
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

/// How a list or a table finds the row of a path's segment among its keys (#294): made once for the search, it tells of
/// each key whether its text is the segment, `key.to_string() == segment`, and formats only the keys it cannot compare
/// directly.
///
/// - A key of a primitive integer type is compared as a number with the segment, read once as a number of the key's
///   type, and only when it is written as that type writes its numbers ([`is_canonical_decimal`]): a segment written
///   otherwise, `+1`, `01` or `-0`, or out of the type's range, is no number's text, and no key matches it.
/// - A `String` or `&str` key is compared as text.
/// - Any other key goes through its `Display`, with [`shows_as`].
///
/// The segment comes from the request, whose path may be forged, and the rule is the text's: no row is found that the
/// keys' texts would not find, and none they would find is missed.
pub(crate) fn key_search<K: fmt::Display + Any>(segment: &str) -> impl Fn(&K) -> bool {
    let search = Search::of::<K>(segment);
    move |key| search.finds(key)
}

/// The items whose keys' texts, as `key` writes them, are `segments`, each of which comes once, in the segments' order:
/// for each the first such item, or `None`. It goes over the items once, however many the segments are, so a list finds
/// the rows an answer updates with it (#1012): see [`Component::find_children`](crate::Component::find_children).
pub fn find_each<T>(
    segments: &[&str],
    items: impl IntoIterator<Item = T>,
    key: impl Fn(&T) -> String,
) -> Vec<Option<T>> {
    let mut missing: HashMap<&str, usize> = segments
        .iter()
        .enumerate()
        .map(|(at, segment)| (*segment, at))
        .collect();
    let mut found: Vec<Option<T>> = segments.iter().map(|_| None).collect();
    for item in items {
        if missing.is_empty() {
            break;
        }
        if let Some(at) = missing.remove(key(&item).as_str()) {
            found[at] = Some(item);
        }
    }
    found
}

/// What a [`key_search`] compares each key with, chosen once by the type of the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Search<'s> {
    /// Keys of a primitive integer type, and the number of that type whose text is the segment: `None` when no number
    /// of it shows as the segment, so that no key matches.
    Integer(Option<Integer>),
    /// `String` or `&str` keys, and the segment.
    Text(&'s str),
    /// Keys of any other type, and the segment their `Display` must write.
    Shown(&'s str),
}

impl<'s> Search<'s> {
    fn of<K: Any>(segment: &'s str) -> Self {
        if let Some(number) = Integer::read::<K>(segment) {
            Search::Integer(number)
        } else if TypeId::of::<K>() == TypeId::of::<String>() || TypeId::of::<K>() == TypeId::of::<&'static str>() {
            Search::Text(segment)
        } else {
            Search::Shown(segment)
        }
    }

    fn finds<K: fmt::Display + Any>(self, key: &K) -> bool {
        match self {
            Search::Integer(None) => false,
            Search::Integer(Some(number)) => Integer::of(key) == Some(number),
            Search::Text(segment) => text(key) == Some(segment),
            Search::Shown(segment) => shows_as(key, segment),
        }
    }
}

/// A number of any primitive integer type, widened without loss, so that numbers of one type compare as they would.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Integer {
    Signed(i128),
    Unsigned(u128),
}

/// [`Integer::read`] and [`Integer::of`] for each primitive integer type. Each type is told by its `TypeId`, which is
/// known when the code of a key's type is compiled, so that a search of `usize` keys keeps only the `usize` branch.
macro_rules! integers {
    ($($kind:ident: $($type:ty),+;)+) => {
        impl Integer {
            /// When `K` is a primitive integer type, the number of that type whose text is `segment`, if any;
            /// `None` for any other type.
            fn read<K: Any>(segment: &str) -> Option<Option<Self>> {
                $($(
                    if TypeId::of::<K>() == TypeId::of::<$type>() {
                        // Rust reads `+1` and `01` as 1 too, which show as `1`: only the text a number shows as is
                        // read.
                        let number = is_canonical_decimal(segment).then(|| segment.parse::<$type>().ok()).flatten();
                        return Some(number.map(|number| Self::$kind(number as _)));
                    }
                )+)+
                None
            }

            /// The number `key` is, when it is of a primitive integer type.
            fn of<K: Any>(key: &K) -> Option<Self> {
                let key: &dyn Any = key;
                $($(
                    if let Some(&number) = key.downcast_ref::<$type>() {
                        return Some(Self::$kind(number as _));
                    }
                )+)+
                None
            }
        }
    };
}

integers! {
    Signed: i8, i16, i32, i64, i128, isize;
    Unsigned: u8, u16, u32, u64, u128, usize;
}

/// The text `key` is, when it is a `String` or a `&str`.
fn text<K: Any>(key: &K) -> Option<&str> {
    let key: &dyn Any = key;
    match key.downcast_ref::<String>() {
        Some(text) => Some(text),
        None => key.downcast_ref::<&'static str>().copied(),
    }
}

/// Whether `segment` is written as a primitive integer type writes its numbers: an optional `-`, then ASCII digits
/// without a leading zero, so `0` but never `-0`, `00` nor `+0`. Every number shows as one such text and each such
/// text, in the range of a type, is the text of one number of it.
fn is_canonical_decimal(segment: &str) -> bool {
    let digits = segment.strip_prefix('-').unwrap_or(segment);
    match digits.as_bytes() {
        [b'0'] => digits.len() == segment.len(),
        [b'1'..=b'9', rest @ ..] => rest.iter().all(u8::is_ascii_digit),
        _ => false,
    }
}

impl fmt::Display for ComponentPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// The path as text, so [`EventContext::add_path`](crate::EventContext::add_path) takes a path or its text.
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
    fn the_component_around_is_the_parent_of_the_nearest_child_of_that_id() {
        let deep = path("form:editor:form:rows:value");
        assert_eq!(deep.around("form"), Some(path("form:editor")));
        assert_eq!(deep.around("value"), Some(path("form:editor:form:rows")));
        assert_eq!(path("form:apply").around("form"), Some(ComponentPath::root()));
        assert_eq!(deep.around("for"), None);
        assert_eq!(ComponentPath::root().around("form"), None);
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

    /// Asserts that a key search finds each of `keys` exactly when its text is the segment, for each of `segments`:
    /// no key that `to_string()` would not find, and none that it would find missed.
    fn agrees_with_text<K: fmt::Display + Any>(keys: &[K], segments: impl IntoIterator<Item = impl AsRef<str>>) {
        let texts: Vec<String> = keys.iter().map(ToString::to_string).collect();
        for segment in segments {
            let segment = segment.as_ref();
            let finds = key_search::<K>(segment);
            for (key, text) in keys.iter().zip(&texts) {
                assert_eq!(
                    finds(key),
                    text == segment,
                    "the {} key {text} and the segment {segment:?}",
                    std::any::type_name::<K>()
                );
            }
        }
    }

    /// The decimal text one more than `digits`, ASCII digits: `999` gives `1000`.
    fn plus_one(digits: &str) -> String {
        let mut bytes = digits.as_bytes().to_vec();
        for byte in bytes.iter_mut().rev() {
            if *byte == b'9' {
                *byte = b'0';
            } else {
                *byte += 1;
                return String::from_utf8(bytes).unwrap();
            }
        }
        bytes.insert(0, b'1');
        String::from_utf8(bytes).unwrap()
    }

    /// The decimal text one less than `digits`, ASCII digits above 0: `1000` gives `999`.
    fn minus_one(digits: &str) -> String {
        let mut bytes = digits.as_bytes().to_vec();
        for byte in bytes.iter_mut().rev() {
            if *byte == b'0' {
                *byte = b'9';
            } else {
                *byte -= 1;
                break;
            }
        }
        let text = String::from_utf8(bytes).unwrap();
        match text.trim_start_matches('0') {
            "" => "0".to_owned(),
            rest => rest.to_owned(),
        }
    }

    /// The texts of numbers at the edges of every primitive integer type and of the powers of ten, with the number
    /// before and after each, as `-`, so past each type's range: what is turned into keys of each type, and into
    /// segments forged from them.
    fn edge_texts() -> Vec<String> {
        let mut magnitudes = vec!["0".to_owned(), "1".to_owned(), "2".to_owned()];
        macro_rules! limits {
            ($($type:ty),+) => {
                $(
                    magnitudes.push(<$type>::MAX.to_string());
                    magnitudes.push(<$type>::MIN.to_string().trim_start_matches('-').to_owned());
                )+
            };
        }
        limits!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);
        for zeros in [1, 2, 3, 9, 18, 19, 38] {
            magnitudes.push(format!("1{}", "0".repeat(zeros)));
        }
        let mut texts = std::collections::BTreeSet::new();
        for magnitude in magnitudes {
            for digits in [minus_one(&magnitude), magnitude.clone(), plus_one(&magnitude)] {
                if digits != "0" {
                    texts.insert(format!("-{digits}"));
                }
                texts.insert(digits);
            }
        }
        texts.into_iter().collect()
    }

    /// Segments forged from the text of a number: written as Rust's `parse` also reads it, `+1`, `01`, `-0`, with
    /// other digits than ASCII, with a character more or less, and so on.
    fn forged(text: &str) -> Vec<String> {
        let digits = text.strip_prefix('-').unwrap_or(text);
        let wide = |zero: u32| -> String {
            text.chars()
                .map(|c| c.to_digit(10).map_or(c, |d| char::from_u32(zero + d).unwrap()))
                .collect()
        };
        let mut segments = vec![
            text.to_owned(),
            format!("+{text}"),
            format!("+{digits}"),
            format!("-{text}"),
            format!("0{text}"),
            format!("0{digits}"),
            format!("-0{digits}"),
            format!("00{digits}"),
            format!("{text}0"),
            format!(" {text}"),
            format!("{text} "),
            format!("{text}\n"),
            format!("{text}_"),
            format!("{text}a"),
            format!("{text}.0"),
            format!("{text}e0"),
            text[1..].to_owned(),
            text[..text.len() - 1].to_owned(),
            digits.to_owned(),
            format!("-{}", plus_one(digits)),
            plus_one(digits),
            // Arabic-Indic and fullwidth digits, which are digits to Unicode but not to `parse`.
            wide(0x660),
            wide(0xff10),
        ];
        if digits != "0" {
            segments.push(minus_one(digits));
            segments.push(format!("-{}", minus_one(digits)));
        }
        segments
    }

    /// Segments that are no number, or almost one.
    const ODD_SEGMENTS: [&str; 26] = [
        "", "-", "+", "--1", "-+1", "+-1", "++1", "0x1", "0b1", "0o1", "1_000", "1e3", "1.0", "0", "-0", "+0", "00",
        "-00", "\u{660}", "\u{661}", "-\u{661}", "\u{ff11}", "\u{b2}", "\u{2160}", "\u{0}1", "1\u{0}",
    ];

    /// The keys of each primitive integer type that the edge texts are, and every segment forged from them, from the
    /// edge texts and the odd segments: each is found as its text would be.
    #[test]
    fn an_integer_key_is_found_exactly_when_its_text_is_the_segment() {
        let texts = edge_texts();
        macro_rules! check {
            ($($type:ty),+) => {
                $(
                    let keys: Vec<$type> = texts.iter().filter_map(|text| text.parse().ok()).collect();
                    assert!(keys.contains(&<$type>::MIN) && keys.contains(&<$type>::MAX) && keys.contains(&0));
                    let segments = keys
                        .iter()
                        .flat_map(|key| forged(&key.to_string()))
                        .chain(texts.iter().cloned())
                        .chain(ODD_SEGMENTS.iter().map(|&odd| odd.to_owned()));
                    agrees_with_text(&keys, segments);
                )+
            };
        }
        check!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);
    }

    /// Every key of `i8` and of `u8` against every text of up to four characters of signs, digits, a letter, a space
    /// and an Arabic-Indic one.
    #[test]
    fn every_byte_key_is_found_exactly_when_its_text_is_the_segment() {
        const CHARACTERS: [char; 11] = ['-', '+', '0', '1', '2', '5', '8', '9', 'a', ' ', '\u{661}'];
        let mut segments = vec![String::new()];
        let mut last = segments.clone();
        for _ in 0..4 {
            last = last
                .iter()
                .flat_map(|segment| CHARACTERS.iter().map(move |c| format!("{segment}{c}")))
                .collect();
            segments.extend(last.iter().cloned());
        }
        for key in i8::MIN..=i8::MAX {
            segments.extend(forged(&key.to_string()));
        }
        for key in u8::MIN..=u8::MAX {
            segments.extend(forged(&key.to_string()));
        }

        agrees_with_text(&(i8::MIN..=i8::MAX).collect::<Vec<_>>(), &segments);
        agrees_with_text(&(u8::MIN..=u8::MAX).collect::<Vec<_>>(), &segments);
    }

    /// Random keys of each primitive integer type, from a fixed seed, each against the segments forged from its text,
    /// and the numbers next to it and those Rust's `parse` reads from them.
    #[test]
    fn random_integer_keys_are_found_exactly_when_their_text_is_the_segment() {
        // xorshift64*, enough to spread the keys over each type's range.
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = move || {
            seed ^= seed >> 12;
            seed ^= seed << 25;
            seed ^= seed >> 27;
            seed.wrapping_mul(0x2545_f491_4f6c_dd1d)
        };
        macro_rules! check {
            ($($type:ty),+) => {
                $(
                    for _ in 0..300 {
                        let wide = (u128::from(next()) << 64) | u128::from(next());
                        // As many digits as the type's numbers have, or fewer, so short numbers come too.
                        let key = (wide >> (next() % 128)) as $type;
                        let segments = forged(&key.to_string());
                        let mut keys = vec![key, key.wrapping_add(1), key.wrapping_sub(1), 0];
                        keys.extend(segments.iter().filter_map(|segment| segment.trim().parse::<$type>().ok()));
                        agrees_with_text(&keys, &segments);
                    }
                )+
            };
        }
        check!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);
    }

    #[test]
    fn find_each_gives_the_first_item_of_each_segment_in_the_segments_order() {
        let rows = [(1, "a"), (2, "b"), (3, "c"), (2, "d")];

        let found = find_each(&["3", "02", "2"], rows, |(key, _)| key.to_string());

        assert_eq!(found, [Some((3, "c")), None, Some((2, "b"))]);
    }

    #[test]
    fn a_key_search_compares_integers_and_texts_directly_and_formats_any_other_key() {
        assert_eq!(Search::of::<u32>("42"), Search::Integer(Some(Integer::Unsigned(42))));
        assert_eq!(Search::of::<usize>("0"), Search::Integer(Some(Integer::Unsigned(0))));
        assert_eq!(Search::of::<i8>("-128"), Search::Integer(Some(Integer::Signed(-128))));
        assert_eq!(
            Search::of::<i128>(&i128::MIN.to_string()),
            Search::Integer(Some(Integer::Signed(i128::MIN)))
        );
        assert_eq!(
            Search::of::<u128>(&u128::MAX.to_string()),
            Search::Integer(Some(Integer::Unsigned(u128::MAX)))
        );
        for no_number in ["+1", "01", "-0", "00", "", "-", "1 ", "\u{661}", "256", "-1"] {
            assert_eq!(Search::of::<u8>(no_number), Search::Integer(None), "{no_number:?}");
        }
        assert_eq!(Search::of::<String>("row-7"), Search::Text("row-7"));
        assert_eq!(Search::of::<&'static str>("row-7"), Search::Text("row-7"));
        assert_eq!(Search::of::<char>("7"), Search::Shown("7"));
        assert_eq!(Search::of::<std::num::NonZeroU32>("7"), Search::Shown("7"));
        assert_eq!(Search::of::<Pieces<'static>>("row-7"), Search::Shown("row-7"));
    }

    #[test]
    fn a_text_key_is_found_exactly_when_it_is_the_segment() {
        let keys = [
            "row-7", "row-78", "row", "", "año", "e\u{301}", "\u{e9}", "07", "+7", "7",
        ];
        let segments = keys
            .iter()
            .flat_map(|key| {
                [
                    key.to_string(),
                    format!("{key}-"),
                    format!(" {key}"),
                    key.to_uppercase(),
                ]
            })
            .chain(["ro", "row-", "a\u{f1}o", "ano", "\u{e9}"].map(String::from));
        let segments: Vec<String> = segments.collect();

        agrees_with_text(&keys, &segments);
        agrees_with_text(&keys.map(String::from), &segments);
        assert!(key_search::<String>("row-7")(&"row-7".to_owned()));
        assert!(!key_search::<&'static str>("row-7")(&"row-78"));
    }

    #[test]
    fn any_other_key_is_found_through_its_display() {
        agrees_with_text(&['7', 'a', '-'], ["7", "a", "-", "07", "", "77"]);
        let pieces = [Pieces::new(&["row", "-", "7"]), Pieces::new(&["row", "-7", "8"])];
        assert!(key_search::<Pieces<'static>>("row-7")(&pieces[0]));
        assert!(!key_search::<Pieces<'static>>("row-7")(&pieces[1]));
        assert!(key_search::<Pieces<'static>>("row-78")(&pieces[1]));
        assert!(!key_search::<Pieces<'static>>("row-")(&pieces[0]));
    }

    #[test]
    fn a_canonical_decimal_is_written_as_integers_write_their_numbers() {
        for canonical in [
            "0",
            "1",
            "-1",
            "10",
            "-10",
            "9",
            "1234567890",
            "-340282366920938463463374607431768211456",
        ] {
            assert!(is_canonical_decimal(canonical), "{canonical}");
        }
        for not in [
            "", "-", "+", "-0", "+0", "00", "01", "-01", "+1", "--1", " 1", "1 ", "1a", "\u{661}", "1\u{661}",
        ] {
            assert!(!is_canonical_decimal(not), "{not:?}");
        }
    }
}
