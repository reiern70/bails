//! The parameters of a URL as `serde` reads and writes them: a field takes one value, or a list of them (#1384).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;

use serde::de::value::{MapDeserializer, SeqDeserializer};
use serde::de::{self, DeserializeOwned, DeserializeSeed, IntoDeserializer, Unexpected, Visitor};
use serde::ser::{self, Impossible, Serialize};
use serde::{Deserializer, Serializer, forward_to_deserialize_any};
use serde_urlencoded::ser::Error as WriteError;

/// Parameters written as the pairs of a URL.
#[derive(Clone, Default)]
pub(crate) struct Written {
    pub(crate) pairs: Vec<(String, String)>,
    /// The names of the parameters that are lists, those of the empty ones too.
    pub(crate) lists: Vec<String>,
}

impl Written {
    pub(crate) fn of(params: &(impl Serialize + ?Sized)) -> Result<Self, WriteError> {
        let mut written = Self::default();
        params.serialize(ParamsWriter(&mut written))?;
        Ok(written)
    }

    pub(crate) fn encoded(&self) -> String {
        form_urlencoded::Serializer::new(String::new())
            .extend_pairs(&self.pairs)
            .finish()
    }
}

/// The pairs `serde_urlencoded` writes for `pair`.
fn plain_pairs(pair: &(impl Serialize + ?Sized)) -> Result<Vec<(String, String)>, WriteError> {
    let encoded = serde_urlencoded::to_string([pair])?;
    Ok(form_urlencoded::parse(encoded.as_bytes()).into_owned().collect())
}

fn unsupported() -> WriteError {
    ser::Error::custom("unsupported value")
}

fn not_a_struct() -> WriteError {
    ser::Error::custom("the parameters are neither a struct nor a map")
}

macro_rules! refuse {
    ($error:ident: $($method:ident($($arg:ty),*) -> $ok:ty;)*) => {
        $(
            fn $method(self, $(_: $arg),*) -> Result<$ok, WriteError> {
                Err($error())
            }
        )*
    };
}

/// Writes the whole of the parameters.
struct ParamsWriter<'w>(&'w mut Written);

impl<'w> Serializer for ParamsWriter<'w> {
    type Ok = ();
    type Error = WriteError;
    type SerializeSeq = PairsWriter<'w>;
    type SerializeTuple = PairsWriter<'w>;
    type SerializeTupleStruct = Impossible<(), WriteError>;
    type SerializeTupleVariant = Impossible<(), WriteError>;
    type SerializeMap = FieldsWriter<'w>;
    type SerializeStruct = FieldsWriter<'w>;
    type SerializeStructVariant = Impossible<(), WriteError>;

    refuse! { not_a_struct:
        serialize_bool(bool) -> ();
        serialize_i8(i8) -> ();
        serialize_i16(i16) -> ();
        serialize_i32(i32) -> ();
        serialize_i64(i64) -> ();
        serialize_u8(u8) -> ();
        serialize_u16(u16) -> ();
        serialize_u32(u32) -> ();
        serialize_u64(u64) -> ();
        serialize_f32(f32) -> ();
        serialize_f64(f64) -> ();
        serialize_char(char) -> ();
        serialize_str(&str) -> ();
        serialize_bytes(&[u8]) -> ();
        serialize_unit_variant(&'static str, u32, &'static str) -> ();
        serialize_tuple_struct(&'static str, usize) -> Self::SerializeTupleStruct;
        serialize_tuple_variant(&'static str, u32, &'static str, usize) -> Self::SerializeTupleVariant;
        serialize_struct_variant(&'static str, u32, &'static str, usize) -> Self::SerializeStructVariant;
    }

    fn serialize_unit(self) -> Result<(), WriteError> {
        Ok(())
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<(), WriteError> {
        Ok(())
    }

    fn serialize_none(self) -> Result<(), WriteError> {
        Ok(())
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), WriteError> {
        value.serialize(self)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _name: &'static str, value: &T) -> Result<(), WriteError> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _value: &T,
    ) -> Result<(), WriteError> {
        Err(not_a_struct())
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<PairsWriter<'w>, WriteError> {
        Ok(PairsWriter(self.0))
    }

    fn serialize_tuple(self, _len: usize) -> Result<PairsWriter<'w>, WriteError> {
        Ok(PairsWriter(self.0))
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<FieldsWriter<'w>, WriteError> {
        Ok(FieldsWriter {
            written: self.0,
            key: String::new(),
        })
    }

    fn serialize_struct(self, _name: &'static str, _len: usize) -> Result<FieldsWriter<'w>, WriteError> {
        self.serialize_map(None)
    }
}

/// Writes parameters that are a sequence of pairs.
struct PairsWriter<'w>(&'w mut Written);

impl ser::SerializeSeq for PairsWriter<'_> {
    type Ok = ();
    type Error = WriteError;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, pair: &T) -> Result<(), WriteError> {
        self.0.pairs.extend(plain_pairs(pair)?);
        Ok(())
    }

    fn end(self) -> Result<(), WriteError> {
        Ok(())
    }
}

impl ser::SerializeTuple for PairsWriter<'_> {
    type Ok = ();
    type Error = WriteError;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, pair: &T) -> Result<(), WriteError> {
        ser::SerializeSeq::serialize_element(self, pair)
    }

    fn end(self) -> Result<(), WriteError> {
        Ok(())
    }
}

/// Writes parameters that are a struct or a map.
struct FieldsWriter<'w> {
    written: &'w mut Written,
    key: String,
}

impl FieldsWriter<'_> {
    fn write<T: Serialize + ?Sized>(&mut self, name: &str, value: &T) -> Result<(), WriteError> {
        value.serialize(ValueWriter {
            written: self.written,
            name,
            in_list: false,
        })
    }
}

impl ser::SerializeStruct for FieldsWriter<'_> {
    type Ok = ();
    type Error = WriteError;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, name: &'static str, value: &T) -> Result<(), WriteError> {
        self.write(name, value)
    }

    fn end(self) -> Result<(), WriteError> {
        Ok(())
    }
}

impl ser::SerializeMap for FieldsWriter<'_> {
    type Ok = ();
    type Error = WriteError;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), WriteError> {
        self.key = plain_pairs(&(key, ""))?.pop().ok_or_else(unsupported)?.0;
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), WriteError> {
        let name = std::mem::take(&mut self.key);
        self.write(&name, value)
    }

    fn end(self) -> Result<(), WriteError> {
        Ok(())
    }
}

/// Writes the value of the parameter `name`, or one of its list.
struct ValueWriter<'w> {
    written: &'w mut Written,
    name: &'w str,
    in_list: bool,
}

macro_rules! write_plain {
    ($($method:ident($ty:ty))*) => {
        $(
            fn $method(self, value: $ty) -> Result<(), WriteError> {
                self.written.pairs.extend(plain_pairs(&(self.name, value))?);
                Ok(())
            }
        )*
    };
}

impl<'w> Serializer for ValueWriter<'w> {
    type Ok = ();
    type Error = WriteError;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Impossible<(), WriteError>;
    type SerializeTupleVariant = Impossible<(), WriteError>;
    type SerializeMap = Impossible<(), WriteError>;
    type SerializeStruct = Impossible<(), WriteError>;
    type SerializeStructVariant = Impossible<(), WriteError>;

    write_plain! {
        serialize_bool(bool)
        serialize_i8(i8) serialize_i16(i16) serialize_i32(i32) serialize_i64(i64) serialize_i128(i128)
        serialize_u8(u8) serialize_u16(u16) serialize_u32(u32) serialize_u64(u64) serialize_u128(u128)
        serialize_f32(f32) serialize_f64(f64)
        serialize_char(char)
    }

    refuse! { unsupported:
        serialize_unit() -> ();
        serialize_tuple_struct(&'static str, usize) -> Self::SerializeTupleStruct;
        serialize_tuple_variant(&'static str, u32, &'static str, usize) -> Self::SerializeTupleVariant;
        serialize_map(Option<usize>) -> Self::SerializeMap;
        serialize_struct(&'static str, usize) -> Self::SerializeStruct;
        serialize_struct_variant(&'static str, u32, &'static str, usize) -> Self::SerializeStructVariant;
    }

    fn serialize_str(self, value: &str) -> Result<(), WriteError> {
        self.written.pairs.push((self.name.to_owned(), value.to_owned()));
        Ok(())
    }

    fn serialize_bytes(self, value: &[u8]) -> Result<(), WriteError> {
        self.serialize_str(std::str::from_utf8(value).map_err(ser::Error::custom)?)
    }

    fn serialize_unit_struct(self, name: &'static str) -> Result<(), WriteError> {
        self.serialize_str(name)
    }

    fn serialize_unit_variant(self, _name: &'static str, _index: u32, variant: &'static str) -> Result<(), WriteError> {
        self.serialize_str(variant)
    }

    fn serialize_none(self) -> Result<(), WriteError> {
        Ok(())
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), WriteError> {
        value.serialize(self)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _name: &'static str, value: &T) -> Result<(), WriteError> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _value: &T,
    ) -> Result<(), WriteError> {
        Err(unsupported())
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Self, WriteError> {
        if self.in_list {
            return Err(unsupported());
        }
        self.written.lists.push(self.name.to_owned());
        Ok(self)
    }

    fn serialize_tuple(self, _len: usize) -> Result<Self, WriteError> {
        self.serialize_seq(None)
    }
}

impl ser::SerializeSeq for ValueWriter<'_> {
    type Ok = ();
    type Error = WriteError;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), WriteError> {
        value.serialize(ValueWriter {
            written: self.written,
            name: self.name,
            in_list: true,
        })
    }

    fn end(self) -> Result<(), WriteError> {
        Ok(())
    }
}

impl ser::SerializeTuple for ValueWriter<'_> {
    type Ok = ();
    type Error = WriteError;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), WriteError> {
        ser::SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<(), WriteError> {
        Ok(())
    }
}

/// Why parameters do not convert.
#[derive(Debug)]
pub(crate) struct ReadError {
    message: String,
    cause: Cause,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Cause {
    /// This field has no value.
    Missing(&'static str),
    /// A field takes no text; the address and the length of the text it was given tell which one.
    Text(*const u8, usize),
    /// A field takes no list.
    List,
    Other,
}

thread_local! {
    /// Why values serde buffered were refused in the present read; serde discards the error of a flattened `Option`.
    static REFUSALS: RefCell<Vec<Cause>> = const { RefCell::new(Vec::new()) };
}

impl Cause {
    fn noted(self) -> Self {
        if self != Self::Other {
            REFUSALS.with_borrow_mut(|refusals| refusals.push(self));
        }
        self
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ReadError {}

impl de::Error for ReadError {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self {
            message: message.to_string(),
            cause: Cause::Other,
        }
    }

    fn invalid_type(unexpected: Unexpected<'_>, expected: &dyn de::Expected) -> Self {
        Self {
            message: format!("invalid type: {unexpected}, expected {expected}"),
            cause: match unexpected {
                Unexpected::Str(text) => Cause::Text(text.as_ptr(), text.len()),
                Unexpected::Seq => Cause::List,
                _ => Cause::Other,
            }
            .noted(),
        }
    }

    fn missing_field(field: &'static str) -> Self {
        Self {
            message: format!("missing field `{field}`"),
            cause: Cause::Missing(field).noted(),
        }
    }
}

/// How many times the form of a value is corrected: a flattened map of lists needs it once per name of the query.
const MOST_CORRECTIONS: usize = 128;

/// The parameters in `path`, the values of the path's segments, and `query`. `segments` names all the path's segments,
/// those without a value too.
pub(crate) fn read<T: DeserializeOwned>(
    path: &[(String, String)],
    query: &[(&str, &str)],
    segments: &[&str],
) -> Result<T, ReadError> {
    let mut entries: Vec<Entry<'_>> = path
        .iter()
        .map(|(name, value)| Entry::new(name, vec![value], Kind::Segment))
        .collect();
    let mut by_name: HashMap<&str, usize> = HashMap::new();
    for &(name, value) in query {
        let at = *by_name.entry(name).or_insert_with(|| {
            entries.push(Entry::new(name, Vec::new(), Kind::Query));
            entries.len() - 1
        });
        entries[at].values.push(value);
    }
    let pairs: Vec<(&str, &str)> = path
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .chain(query.iter().copied())
        .collect();
    // Only the field's type says whether it is a list, so one without a value is read again as an empty list, which a
    // field of one value refuses as missing. serde buffers the values of a flattened struct before it knows the types of
    // its fields, so those are read again too, in the next form, when a field refuses the one it was given.
    let mut corrected = None;
    let mut corrections = 0;
    let mut accepted = None;
    let mut settled = Vec::new();
    loop {
        let error = match read_entries(&pairs, &entries) {
            (Err(error), _) => error,
            (Ok(read), refusals) => {
                let changed = correct_discarded::<T>(
                    &pairs,
                    &mut entries,
                    segments,
                    &refusals,
                    &mut corrected,
                    &mut corrections,
                    &mut settled,
                );
                if !changed {
                    return Ok(read);
                }
                accepted = Some(read);
                continue;
            }
        };
        if let Some(read) = accepted {
            return Ok(read);
        }
        let at = match error.cause {
            Cause::Missing(field) => {
                let tried = entries
                    .iter()
                    .any(|entry| entry.name == field && entry.values.is_empty());
                if tried || segments.contains(&field) {
                    return Err(error);
                }
                corrected = Some(entries.len());
                entries.push(Entry {
                    form: Form::List,
                    ..Entry::new(field, Vec::new(), Kind::Query)
                });
                continue;
            }
            Cause::Text(start, len) => entries.iter().position(|entry| entry.holds(start, len)),
            // Whatever comes before the value last corrected was accepted, so that value is the list refused.
            Cause::List => corrected,
            Cause::Other => None,
        };
        let Some(at) = at else { return Err(error) };
        let entry = &mut entries[at];
        if entry.values.is_empty() {
            return Err(de::Error::custom(format!("missing field `{}`", entry.name)));
        }
        let Some(form) = entry.next_form(error.cause) else {
            return Err(error);
        };
        if corrections == MOST_CORRECTIONS {
            return Err(error);
        }
        entry.form = form;
        corrected = Some(at);
        corrections += 1;
    }
}

/// Reads the entries once, and tells why buffered values were refused, also where serde discarded the error.
fn read_entries<T: DeserializeOwned>(
    pairs: &[(&str, &str)],
    entries: &[Entry<'_>],
) -> (Result<T, ReadError>, Vec<Cause>) {
    REFUSALS.with_borrow_mut(Vec::clear);
    let read = T::deserialize(ParamsReader { pairs, entries });
    (read, REFUSALS.take())
}

/// Corrects the entry of one of the `refusals` of a read that succeeded, those of a struct flattened as an `Option`,
/// and tells whether to read again. `settled` names the parameters that no correction helps.
fn correct_discarded<'de, T: DeserializeOwned>(
    pairs: &[(&str, &str)],
    entries: &mut Vec<Entry<'de>>,
    segments: &[&str],
    refusals: &[Cause],
    corrected: &mut Option<usize>,
    corrections: &mut usize,
    settled: &mut Vec<&'de str>,
) -> bool {
    // A list refused is the value last corrected, so it comes before the others.
    if let Some(at) = corrected.filter(|_| refusals.contains(&Cause::List)) {
        if entries[at].values.is_empty() {
            settled.push(entries.remove(at).name);
            *corrected = None;
            return true;
        }
        if let Some(form) = entries[at].next_form(Cause::List) {
            entries[at].form = form;
            return true;
        }
    }
    for &cause in refusals {
        match cause {
            Cause::Missing(field) => {
                if settled.contains(&field)
                    || segments.contains(&field)
                    || entries.iter().any(|entry| entry.name == field)
                {
                    continue;
                }
                // The list is an empty one only in a struct that takes another value; without any, it is `None`.
                let taken = (0..entries.len()).any(|at| {
                    *corrections < MOST_CORRECTIONS && {
                        *corrections += 1;
                        let (read, refusals) = read_without::<T>(pairs, entries, at);
                        read && !refusals.contains(&cause)
                    }
                });
                if taken {
                    *corrected = Some(entries.len());
                    entries.push(Entry {
                        form: Form::List,
                        ..Entry::new(field, Vec::new(), Kind::Query)
                    });
                    return true;
                }
                settled.push(field);
            }
            Cause::Text(start, len) => {
                let Some(at) = entries.iter().position(|entry| entry.holds(start, len)) else {
                    continue;
                };
                let Some(form) = entries[at].next_form(cause) else {
                    continue;
                };
                if settled.contains(&entries[at].name) || *corrections >= MOST_CORRECTIONS {
                    continue;
                }
                *corrections += 1;
                // An untagged enum discards the errors of its variants too, but not when every one refuses the value.
                if read_without::<T>(pairs, entries, at).0 {
                    entries[at].form = form;
                    *corrected = Some(at);
                    return true;
                }
                settled.push(entries[at].name);
            }
            Cause::List | Cause::Other => {}
        }
    }
    false
}

/// Whether the parameters read with the entry `at` in a form that every field refuses, and the refusals then.
fn read_without<T: DeserializeOwned>(
    pairs: &[(&str, &str)],
    entries: &mut [Entry<'_>],
    at: usize,
) -> (bool, Vec<Cause>) {
    let form = std::mem::replace(&mut entries[at].form, Form::Refused);
    let (read, refusals) = read_entries::<T>(pairs, entries);
    entries[at].form = form;
    (read.is_ok(), refusals)
}

/// A parameter with all its values.
struct Entry<'de> {
    name: &'de str,
    values: Vec<&'de str>,
    kind: Kind,
    form: Form,
    /// Whether the field took one of the values rather than their list.
    read_as_one: Cell<bool>,
}

impl<'de> Entry<'de> {
    fn new(name: &'de str, values: Vec<&'de str>, kind: Kind) -> Self {
        Self {
            name,
            values,
            kind,
            form: Form::Text,
            read_as_one: Cell::new(false),
        }
    }

    /// Whether the text at `start` is one of the values, or stands for an empty one.
    fn holds(&self, start: *const u8, len: usize) -> bool {
        let is = |text: &str| std::ptr::eq(text.as_ptr(), start) && text.len() == len;
        is(empty_value(self.name)) || self.values.iter().any(|value| !value.is_empty() && is(value))
    }

    /// The form to buffer the values in once `cause` refused the present one.
    fn next_form(&self, cause: Cause) -> Option<Form> {
        match (self.form, cause) {
            (Form::Text, Cause::Text(..)) if self.kind == Kind::Segment => Some(Form::Parsed),
            (Form::Text, Cause::Text(..)) => Some(Form::List),
            (Form::List, Cause::Text(..)) => Some(Form::ParsedList),
            (Form::List, Cause::List) => Some(Form::Parsed),
            _ => None,
        }
    }
}

/// An empty text with an address of its own, which the empty values of a query need not have.
fn empty_value(name: &str) -> &str {
    &name[name.len()..]
}

/// What a value is given as when serde buffers it, without the type of its field.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Form {
    Text,
    List,
    /// A number or a boolean.
    Parsed,
    ParsedList,
    /// What no field takes.
    Refused,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// A segment of the path.
    Segment,
    /// The values of a name in the query.
    Query,
    /// As `Query`, for a field of a struct, which takes several values only as a list.
    Field,
    /// A name, or one value of a list.
    Single,
}

/// Reads the whole of the parameters. `()` and unit structs take whatever the query holds: a page without parameters
/// still opens with `?utm_source=…`.
#[derive(Clone, Copy)]
struct ParamsReader<'de> {
    pairs: &'de [(&'de str, &'de str)],
    entries: &'de [Entry<'de>],
}

impl<'de> ParamsReader<'de> {
    fn visit_entries<V: Visitor<'de>>(self, in_struct: bool, visitor: V) -> Result<V::Value, ReadError> {
        visitor.visit_map(EntriesReader {
            left: self.entries.iter(),
            entry: None,
            in_struct,
        })
    }
}

/// Gives each entry once, and once more when it has several values and one was taken: a struct with a flattened one,
/// which reads as a map does, then refuses the duplicate, and a map keeps the last value.
struct EntriesReader<'de> {
    left: std::slice::Iter<'de, Entry<'de>>,
    entry: Option<(&'de Entry<'de>, bool)>,
    in_struct: bool,
}

impl<'de> de::MapAccess<'de> for EntriesReader<'de> {
    type Error = ReadError;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, ReadError> {
        self.entry = match self.entry {
            Some((entry, false)) if entry.values.len() > 1 && entry.read_as_one.get() => Some((entry, true)),
            _ => self.left.next().map(|entry| {
                entry.read_as_one.set(false);
                (entry, false)
            }),
        };
        match self.entry {
            Some((entry, _)) => seed.deserialize(Value::single(&entry.name)).map(Some),
            None => {
                // The refusals so far are of fields read from the URL itself, whose errors serde does not discard.
                REFUSALS.with_borrow_mut(Vec::clear);
                Ok(None)
            }
        }
    }

    fn next_value_seed<S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<S::Value, ReadError> {
        let (entry, _) = self
            .entry
            .ok_or_else(|| de::Error::custom("a value without its name"))?;
        seed.deserialize(Value {
            name: entry.name,
            values: &entry.values,
            kind: match entry.kind {
                Kind::Query if self.in_struct => Kind::Field,
                kind => kind,
            },
            form: entry.form,
            read_as_one: Some(&entry.read_as_one),
        })
    }
}

impl<'de> Deserializer<'de> for ParamsReader<'de> {
    type Error = ReadError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        self.visit_entries(false, visitor)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        self.visit_entries(true, visitor)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        let pairs = self
            .pairs
            .iter()
            .map(|(name, value)| (Value::single(name), Value::single(value)));
        visitor.visit_seq(MapDeserializer::new(pairs))
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        visitor.visit_unit()
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(self, _name: &'static str, visitor: V) -> Result<V::Value, ReadError> {
        visitor.visit_unit()
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option newtype_struct tuple
        tuple_struct map enum identifier ignored_any
    }
}

/// The values of the parameter `name`.
#[derive(Clone, Copy)]
struct Value<'de> {
    name: &'de str,
    values: &'de [&'de str],
    kind: Kind,
    form: Form,
    read_as_one: Option<&'de Cell<bool>>,
}

impl<'de> Value<'de> {
    fn single(text: &'de &'de str) -> Self {
        Self {
            name: text,
            values: std::slice::from_ref(text),
            kind: Kind::Single,
            form: Form::Text,
            read_as_one: None,
        }
    }

    /// The value of a field that takes one; the last of several in a map, as when each is put into it in turn.
    fn text(&self) -> Result<&'de str, ReadError> {
        if let Some(read_as_one) = self.read_as_one {
            read_as_one.set(true);
        }
        match self.values {
            [] => Err(de::Error::custom(format!("missing field `{}`", self.name))),
            [_, _, ..] if self.kind == Kind::Field => {
                Err(de::Error::custom(format!("duplicate field `{}`", self.name)))
            }
            [.., last] => Ok(last),
        }
    }
}

impl<'de> IntoDeserializer<'de, ReadError> for Value<'de> {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self {
        self
    }
}

macro_rules! read_parsed {
    ($($method:ident $visit:ident)*) => {
        $(
            fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
                visitor.$visit(self.text()?.parse().map_err(de::Error::custom)?)
            }
        )*
    };
}

impl<'de> Deserializer<'de> for Value<'de> {
    type Error = ReadError;

    read_parsed! {
        deserialize_bool visit_bool
        deserialize_i8 visit_i8 deserialize_i16 visit_i16 deserialize_i32 visit_i32 deserialize_i64 visit_i64
        deserialize_i128 visit_i128
        deserialize_u8 visit_u8 deserialize_u16 visit_u16 deserialize_u32 visit_u32 deserialize_u64 visit_u64
        deserialize_u128 visit_u128
        deserialize_f32 visit_f32 deserialize_f64 visit_f64
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        match self.form {
            Form::Text => match self.text()? {
                "" if self.kind != Kind::Single => visitor.visit_borrowed_str(empty_value(self.name)),
                text => visitor.visit_borrowed_str(text),
            },
            Form::Parsed => Parsed(self.text()?).deserialize_any(visitor),
            Form::List => visitor.visit_seq(SeqDeserializer::new(self.values.iter().map(Value::single))),
            Form::Refused => visitor.visit_map(MapDeserializer::new(std::iter::empty::<(Value<'de>, Value<'de>)>())),
            Form::ParsedList => visitor.visit_seq(SeqDeserializer::new(self.values.iter().map(|text| Parsed(text)))),
        }
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        visitor.visit_borrowed_str(self.text()?)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        match self.kind {
            Kind::Single => self.deserialize_str(visitor),
            Kind::Segment => Err(de::Error::custom(format!(
                "`{}` is a list, and a segment of the path holds one value",
                self.name
            ))),
            Kind::Query | Kind::Field => {
                let mut values = SeqDeserializer::new(self.values.iter().map(Value::single));
                let read = visitor.visit_seq(&mut values)?;
                values.end()?;
                Ok(read)
            }
        }
    }

    fn deserialize_tuple<V: Visitor<'de>>(self, _len: usize, visitor: V) -> Result<V::Value, ReadError> {
        self.deserialize_seq(visitor)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        visitor.visit_enum(Variant(self.text()?))
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        visitor.visit_unit()
    }

    fn deserialize_char<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        self.deserialize_str(visitor)
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        self.deserialize_str(visitor)
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        self.deserialize_str(visitor)
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        self.deserialize_str(visitor)
    }

    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        self.deserialize_str(visitor)
    }

    forward_to_deserialize_any! { unit unit_struct tuple_struct map struct }
}

/// A buffered value given as the number or the boolean its text reads as, or as the text.
struct Parsed<'de>(&'de str);

impl<'de> IntoDeserializer<'de, ReadError> for Parsed<'de> {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self {
        self
    }
}

impl<'de> Deserializer<'de> for Parsed<'de> {
    type Error = ReadError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        if let Ok(value) = self.0.parse() {
            visitor.visit_u64(value)
        } else if let Ok(value) = self.0.parse() {
            visitor.visit_i64(value)
        } else if let Ok(value) = self.0.parse() {
            visitor.visit_f64(value)
        } else if let Ok(value) = self.0.parse() {
            visitor.visit_bool(value)
        } else {
            visitor.visit_borrowed_str(self.0)
        }
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option unit unit_struct
        newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
}

/// The name of a variant without data, the only kind a parameter holds.
struct Variant<'de>(&'de str);

fn not_a_unit_variant() -> ReadError {
    de::Error::custom("expected unit variant")
}

impl<'de> de::EnumAccess<'de> for Variant<'de> {
    type Error = ReadError;
    type Variant = Self;

    fn variant_seed<S: DeserializeSeed<'de>>(self, seed: S) -> Result<(S::Value, Self), ReadError> {
        let name: de::value::BorrowedStrDeserializer<'de, ReadError> = de::value::BorrowedStrDeserializer::new(self.0);
        Ok((seed.deserialize(name)?, self))
    }
}

impl<'de> de::VariantAccess<'de> for Variant<'de> {
    type Error = ReadError;

    fn unit_variant(self) -> Result<(), ReadError> {
        Ok(())
    }

    fn newtype_variant_seed<S: DeserializeSeed<'de>>(self, _seed: S) -> Result<S::Value, ReadError> {
        Err(not_a_unit_variant())
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, _visitor: V) -> Result<V::Value, ReadError> {
        Err(not_a_unit_variant())
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        _visitor: V,
    ) -> Result<V::Value, ReadError> {
        Err(not_a_unit_variant())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use serde::{Deserialize, Serialize};

    use super::*;

    #[derive(Debug, Default, PartialEq, Clone, Copy, Serialize, Deserialize)]
    #[serde(rename_all = "lowercase")]
    enum Color {
        #[default]
        Red,
        Blue,
    }

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Filter {
        color: Vec<Color>,
        #[serde(rename = "size")]
        sizes: BTreeSet<u8>,
        price: Option<Vec<f64>>,
        q: Option<String>,
    }

    fn read_query<T: DeserializeOwned>(query: &str) -> Result<T, String> {
        let pairs: Vec<(String, String)> = form_urlencoded::parse(query.as_bytes()).into_owned().collect();
        let pairs: Vec<(&str, &str)> = pairs.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect();
        read(&[], &pairs, &[]).map_err(|error| error.to_string())
    }

    fn write(params: &impl Serialize) -> String {
        Written::of(params).unwrap().encoded()
    }

    #[test]
    fn a_list_takes_every_value_in_order_and_writes_them_back() {
        let query = "color=blue&color=red&color=blue&size=4&size=7&price=1.5&q=a+b";
        let filter: Filter = read_query(query).unwrap();
        assert_eq!(
            filter,
            Filter {
                color: vec![Color::Blue, Color::Red, Color::Blue],
                sizes: BTreeSet::from([4, 7]),
                price: Some(vec![1.5]),
                q: Some("a b".to_owned()),
            }
        );
        assert_eq!(write(&filter), query);

        let apart: Filter = read_query("color=blue&q=x&color=red").unwrap();
        assert_eq!(apart.color, [Color::Blue, Color::Red]);
        assert_eq!(read_query::<Filter>("color=red").unwrap().color, [Color::Red]);
    }

    #[test]
    fn a_list_without_values_is_empty_or_its_default() {
        assert_eq!(read_query::<Filter>("").unwrap(), Filter::default());
        assert_eq!(write(&Filter::default()), "");

        #[derive(Debug, PartialEq, Deserialize)]
        struct Defaults {
            #[serde(default = "both")]
            color: Vec<Color>,
            #[serde(default)]
            page: u32,
        }
        fn both() -> Vec<Color> {
            vec![Color::Red, Color::Blue]
        }
        let defaults: Defaults = read_query("").unwrap();
        assert_eq!((defaults.color, defaults.page), (both(), 0));
    }

    #[test]
    fn a_field_of_one_value_is_refused_without_it_and_with_several() {
        #[derive(Debug, Deserialize)]
        #[allow(dead_code)]
        struct Paged {
            tag: Vec<String>,
            page: u32,
        }
        assert_eq!(read_query::<Paged>("tag=a").unwrap_err(), "missing field `page`");
        assert_eq!(
            read_query::<Paged>("page=1&page=2").unwrap_err(),
            "duplicate field `page`"
        );
        assert!(read_query::<Paged>("page=many").is_err());
        assert!(read_query::<Paged>("page=1&other=1&other=2").is_ok());
        assert!(read_query::<Filter>("size=4&size=x").is_err());
    }

    #[test]
    fn an_array_takes_as_many_values_as_it_has() {
        #[derive(Debug, PartialEq, Serialize, Deserialize)]
        struct Range {
            between: [u32; 2],
        }
        let range: Range = read_query("between=1&between=9").unwrap();
        assert_eq!(range, Range { between: [1, 9] });
        assert_eq!(write(&range), "between=1&between=9");
        assert!(read_query::<Range>("between=1").is_err());
        assert!(read_query::<Range>("between=1&between=2&between=3").is_err());
    }

    #[test]
    fn maps_and_pairs_hold_several_values_too() {
        let query = "a=1&b=2&a=3";
        let lists: BTreeMap<String, Vec<u8>> = read_query(query).unwrap();
        assert_eq!(lists, BTreeMap::from([("a".into(), vec![1, 3]), ("b".into(), vec![2])]));
        assert_eq!(write(&lists), "a=1&a=3&b=2");

        let last: BTreeMap<String, String> = read_query(query).unwrap();
        assert_eq!(last["a"], "3");

        let pairs: Vec<(String, String)> = read_query(query).unwrap();
        assert_eq!(write(&pairs), query);
    }

    #[test]
    fn a_list_of_lists_is_neither_written_nor_read() {
        let nested = BTreeMap::from([("a", vec![vec![1]])]);
        assert!(Written::of(&nested).is_err());
        assert!(read_query::<BTreeMap<String, Vec<Vec<u8>>>>("a=1").is_err());
    }

    #[test]
    fn a_flattened_struct_leaves_the_lists_beside_it() {
        #[derive(Debug, PartialEq, Serialize, Deserialize)]
        struct Outer {
            tag: Vec<String>,
            #[serde(flatten)]
            inner: Inner,
        }
        #[derive(Debug, PartialEq, Serialize, Deserialize)]
        struct Inner {
            q: String,
        }
        let outer: Outer = read_query("tag=a&q=x&tag=b").unwrap();
        assert_eq!(outer.tag, ["a", "b"]);
        assert_eq!(write(&outer), "tag=a&tag=b&q=x");
        assert_eq!(read_query::<Outer>("q=x").unwrap().tag, [""; 0]);
        assert!(read_query::<Outer>("tag=a").is_err());
    }

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Flattened {
        page: u32,
        #[serde(flatten)]
        filter: Filter,
        #[serde(flatten)]
        more: More,
    }

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct More {
        tag: Vec<String>,
        between: Option<[i32; 2]>,
        open: Option<bool>,
        limit: Option<u8>,
    }

    #[test]
    fn a_flattened_struct_takes_lists_and_numbers() {
        let query = "page=2&color=blue&color=red&size=4&size=7&price=2.5&price=1.5&q=5&tag=7&tag=&between=-1&between=9\
                     &open=true&limit=3";
        let read: Flattened = read_query(query).unwrap();
        assert_eq!(
            read,
            Flattened {
                page: 2,
                filter: Filter {
                    color: vec![Color::Blue, Color::Red],
                    sizes: BTreeSet::from([4, 7]),
                    price: Some(vec![2.5, 1.5]),
                    q: Some("5".to_owned()),
                },
                more: More {
                    tag: vec!["7".to_owned(), String::new()],
                    between: Some([-1, 9]),
                    open: Some(true),
                    limit: Some(3),
                },
            }
        );
        assert_eq!(write(&read), query);
        let one: Flattened = read_query("page=2&tag=&size=4").unwrap();
        assert_eq!(
            (one.more.tag, one.filter.sizes),
            (vec![String::new()], BTreeSet::from([4]))
        );
    }

    #[test]
    fn a_flattened_list_without_values_is_empty() {
        let read: Flattened = read_query("page=2").unwrap();
        assert_eq!(
            read,
            Flattened {
                page: 2,
                ..Flattened::default()
            }
        );
    }

    #[test]
    fn a_struct_with_a_flattened_one_refuses_what_a_plain_one_does() {
        #[derive(Debug, Deserialize)]
        #[allow(dead_code)]
        struct Outer {
            page: u32,
            #[serde(flatten)]
            inner: Inner,
        }
        #[derive(Debug, Deserialize)]
        #[allow(dead_code)]
        struct Inner {
            q: String,
            limit: Option<u8>,
            size: Vec<u8>,
        }
        let refused = |query: &str| read_query::<Outer>(query).unwrap_err();
        assert_eq!(refused("page=1&page=2&q=a"), "duplicate field `page`");
        assert_eq!(refused("page=1&q=a&q=b"), "duplicate field `q`");
        assert_eq!(refused("page=1&q=a&limit=1&limit=2"), "duplicate field `limit`");
        assert_eq!(refused("page=1"), "missing field `q`");
        assert_eq!(refused("q=a"), "missing field `page`");
        for query in ["limit=x", "limit=", "limit=300", "size=x", "size=1&size=x", "size=-1"] {
            refused(&format!("page=1&q=a&{query}"));
        }
        assert!(read_query::<Outer>("page=1&q=a&other=1&other=2").is_ok());
    }

    #[test]
    fn a_flattened_map_holds_the_last_value_or_the_list() {
        #[derive(Debug, Deserialize)]
        struct Outer<T> {
            page: u32,
            #[serde(flatten)]
            rest: BTreeMap<String, T>,
        }
        let last: Outer<String> = read_query("page=1&a=1&b=2&a=3").unwrap();
        assert_eq!(
            (last.page, last.rest["a"].as_str(), last.rest["b"].as_str()),
            (1, "3", "2")
        );
        let lists: Outer<Vec<u8>> = read_query("page=1&a=1&b=2&a=3").unwrap();
        assert_eq!(
            lists.rest,
            BTreeMap::from([("a".into(), vec![1, 3]), ("b".into(), vec![2])])
        );

        let many: String = (0..=MOST_CORRECTIONS).map(|n| format!("&n{n}=a")).collect();
        assert!(read_query::<Outer<String>>(&format!("page=1{many}")).is_ok());
        assert!(read_query::<Outer<Vec<String>>>(&format!("page=1{many}")).is_err());
    }

    #[test]
    fn a_segment_of_the_path_is_a_number_in_a_flattened_struct_and_no_list() {
        #[derive(Debug, Deserialize)]
        struct Outer<T> {
            #[serde(flatten)]
            inner: Inner<T>,
        }
        #[derive(Debug, Deserialize)]
        struct Inner<T> {
            id: T,
        }
        let path = [("id".to_owned(), "7".to_owned())];
        assert_eq!(read::<Outer<u32>>(&path, &[], &["id"]).unwrap().inner.id, 7);
        assert_eq!(read::<Outer<String>>(&path, &[], &["id"]).unwrap().inner.id, "7");
        assert!(read::<Outer<Vec<u32>>>(&path, &[], &["id"]).is_err());
        assert!(read::<Outer<Vec<String>>>(&path, &[], &["id"]).is_err());
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Optional {
        page: Option<u32>,
        #[serde(flatten)]
        range: Option<Range>,
        #[serde(flatten)]
        tags: Option<Tags>,
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Range {
        from: i32,
        open: bool,
        size: Vec<u8>,
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Tags {
        tag: Vec<String>,
        limit: Option<u8>,
    }

    #[test]
    fn a_flattened_option_of_a_struct_takes_lists_and_numbers() {
        let range = |size: &[u8]| {
            Some(Range {
                from: -3,
                open: true,
                size: size.to_vec(),
            })
        };
        let tags = |tag: &[&str], limit| {
            Some(Tags {
                tag: tag.iter().map(|&tag| tag.to_owned()).collect(),
                limit,
            })
        };
        for (query, range, tags) in [
            (
                "page=2&from=-3&open=true&size=4&size=7&tag=a&tag=5&limit=3",
                range(&[4, 7]),
                tags(&["a", "5"], Some(3)),
            ),
            ("page=2&from=-3&open=true&size=4", range(&[4]), None),
            ("page=2&from=-3&open=true", range(&[]), None),
            ("page=2&tag=", None, tags(&[""], None)),
            ("page=2&limit=3", None, tags(&[], Some(3))),
            ("page=2", None, None),
        ] {
            let read: Optional = read_query(query).unwrap();
            assert_eq!((&read.range, &read.tags), (&range, &tags), "{query}");
            assert_eq!(write(&read), query);
        }
    }

    #[test]
    fn a_flattened_option_of_a_struct_that_refuses_a_value_is_none() {
        for query in [
            "from=x&open=true&size=4&tag=a&limit=3",
            "open=true&size=4&tag=a&limit=3",
            "from=1&open=true&size=x&tag=a&limit=3",
            "from=1&from=2&open=true&tag=a&limit=3",
        ] {
            let read: Optional = read_query(query).unwrap();
            assert_eq!(read.range, None, "{query}");
            assert_eq!(read.tags.unwrap().limit, Some(3), "{query}");
        }
        assert!(read_query::<Optional>("page=x&from=1&open=true").is_err());

        let many: String = (0..=2 * MOST_CORRECTIONS).map(|n| format!("&n{n}=a")).collect();
        assert!(read_query::<Optional>(&format!("page=1{many}")).is_ok());
    }

    #[test]
    fn a_flattened_option_takes_the_segments_of_the_path() {
        #[derive(Debug, Deserialize)]
        struct Outer<T> {
            #[serde(flatten)]
            inner: Option<Inner<T>>,
        }
        #[derive(Debug, Deserialize)]
        struct Inner<T> {
            id: T,
        }
        let path = [("id".to_owned(), "7".to_owned())];
        assert_eq!(read::<Outer<u32>>(&path, &[], &["id"]).unwrap().inner.unwrap().id, 7);
        assert!(read::<Outer<Vec<u32>>>(&path, &[], &["id"]).unwrap().inner.is_none());
        assert!(read::<Outer<Vec<u32>>>(&[], &[], &["id"]).unwrap().inner.is_none());
    }

    #[test]
    fn a_flattened_untagged_enum_keeps_the_variant_that_took_the_text() {
        #[derive(Debug, Deserialize)]
        struct Outer {
            #[serde(flatten)]
            by: By,
        }
        #[derive(Debug, PartialEq, Deserialize)]
        #[serde(untagged)]
        enum By {
            Tags { tag: Vec<String> },
            Id { id: u32 },
            Name { id: String },
        }
        let path = [("id".to_owned(), "7".to_owned())];
        let name = By::Name { id: "7".to_owned() };
        assert_eq!(read::<Outer>(&path, &[], &["id"]).unwrap().by, name);
        assert_eq!(read_query::<Outer>("id=7").unwrap().by, name);
    }
}
