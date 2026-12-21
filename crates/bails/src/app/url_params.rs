//! The parameters of a URL as `serde` reads and writes them: a field takes one value, or a list of them (#1384).

use std::collections::HashMap;
use std::fmt;

use serde::de::value::{MapDeserializer, SeqDeserializer};
use serde::de::{self, DeserializeOwned, DeserializeSeed, IntoDeserializer, Visitor};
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
    /// The field that has no value.
    missing: Option<&'static str>,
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
            missing: None,
        }
    }

    fn missing_field(field: &'static str) -> Self {
        Self {
            message: format!("missing field `{field}`"),
            missing: Some(field),
        }
    }
}

/// The parameters in `path`, the values of the path's segments, and `query`. `segments` names all the path's segments,
/// those without a value too.
pub(crate) fn read<T: DeserializeOwned>(
    path: &[(String, String)],
    query: &[(&str, &str)],
    segments: &[&str],
) -> Result<T, ReadError> {
    let mut entries: Vec<Entry<'_>> = path
        .iter()
        .map(|(name, value)| Entry {
            name,
            values: vec![value],
            kind: Kind::Segment,
        })
        .collect();
    let mut by_name: HashMap<&str, usize> = HashMap::new();
    for &(name, value) in query {
        let at = *by_name.entry(name).or_insert_with(|| {
            entries.push(Entry {
                name,
                values: Vec::new(),
                kind: Kind::Query,
            });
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
    // field of one value refuses as missing.
    let mut empty: Vec<&'static str> = Vec::new();
    loop {
        let reader = ParamsReader {
            pairs: &pairs,
            entries: &entries,
            empty: &empty,
        };
        match T::deserialize(reader) {
            Err(ReadError {
                missing: Some(field), ..
            }) if !empty.contains(&field) && !segments.contains(&field) => empty.push(field),
            read => return read,
        }
    }
}

/// A parameter with all its values.
struct Entry<'de> {
    name: &'de str,
    values: Vec<&'de str>,
    kind: Kind,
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
    empty: &'de [&'static str],
}

impl<'de> ParamsReader<'de> {
    fn visit_entries<V: Visitor<'de>>(self, in_struct: bool, visitor: V) -> Result<V::Value, ReadError> {
        let given = self.entries.iter().map(|entry| {
            let value = Value {
                name: entry.name,
                values: &entry.values,
                kind: match entry.kind {
                    Kind::Query if in_struct => Kind::Field,
                    kind => kind,
                },
            };
            (Value::single(&entry.name), value)
        });
        let empty = self.empty.iter().map(|name| {
            let value = Value {
                name,
                values: &[],
                kind: Kind::Field,
            };
            (Value::single(name), value)
        });
        visitor.visit_map(MapDeserializer::new(given.chain(empty)))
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
}

impl<'de> Value<'de> {
    fn single(text: &'de &'de str) -> Self {
        Self {
            name: text,
            values: std::slice::from_ref(text),
            kind: Kind::Single,
        }
    }

    /// The value of a field that takes one; the last of several in a map, as when each is put into it in turn.
    fn text(&self) -> Result<&'de str, ReadError> {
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
            Kind::Single => self.deserialize_any(visitor),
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

    forward_to_deserialize_any! {
        char str string bytes byte_buf unit unit_struct tuple_struct map struct identifier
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
}
