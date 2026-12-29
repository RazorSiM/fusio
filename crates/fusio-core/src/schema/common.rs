//! What the Fusio files share: their version, ordered names, short forms and number checks.

use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::value::MapAccessDeserializer;
use serde::de::{Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The version of the Fusio file formats this library reads and writes.
pub const SCHEMA_VERSION: u32 = 1;

/// A file's `schema_version`: always [`SCHEMA_VERSION`], any other number is refused.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SchemaVersion;

impl Serialize for SchemaVersion {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u32(SCHEMA_VERSION)
    }
}

impl<'de> Deserialize<'de> for SchemaVersion {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match u32::deserialize(deserializer)? {
            SCHEMA_VERSION => Ok(Self),
            other => Err(D::Error::custom(format!(
                "version {other}: this Fusio reads version {SCHEMA_VERSION}"
            ))),
        }
    }
}

impl JsonSchema for SchemaVersion {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "SchemaVersion".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "The version of the file format.",
            "type": "integer",
            "const": SCHEMA_VERSION,
        })
    }
}

/// Named entries in the order the file lists them, each name once. A JSON object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameMap<T>(Vec<(String, T)>);

impl<T> NameMap<T> {
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&T> {
        self.iter()
            .find_map(|(key, value)| (key == name).then_some(value))
    }

    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// Add an entry at the end, or replace the one of that name where it is.
    pub fn insert(&mut self, name: impl Into<String>, value: T) {
        let name = name.into();
        match self.0.iter_mut().find(|(key, _)| *key == name) {
            Some((_, old)) => *old = value,
            None => self.0.push((name, value)),
        }
    }

    #[must_use]
    pub fn get_mut(&mut self, name: &str) -> Option<&mut T> {
        let mut entries = self.0.iter_mut();
        entries.find_map(|(key, value)| (key == name).then_some(value))
    }

    /// Take an entry out. The others keep their order.
    pub fn remove(&mut self, name: &str) -> Option<T> {
        let place = self.0.iter().position(|(key, _)| key == name)?;
        Some(self.0.remove(place).1)
    }

    /// Give an entry another name, where it is. Whether that was possible: it is not if there is no
    /// such entry, or if another one has the new name.
    pub fn rename(&mut self, name: &str, new: impl Into<String>) -> bool {
        let new = new.into();
        if new != name && self.contains(&new) {
            return false;
        }
        let entry = self.0.iter_mut().find(|(key, _)| key == name);
        entry.map(|(key, _)| *key = new).is_some()
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&str, &T)> {
        self.0.iter().map(|(name, value)| (name.as_str(), value))
    }

    pub fn iter_mut(&mut self) -> impl ExactSizeIterator<Item = (&str, &mut T)> {
        let entries = self.0.iter_mut();
        entries.map(|(name, value)| (name.as_str(), value))
    }

    pub fn names(&self) -> impl ExactSizeIterator<Item = &str> {
        self.0.iter().map(|(name, _)| name.as_str())
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<T> Default for NameMap<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<N: Into<String>, T> FromIterator<(N, T)> for NameMap<T> {
    fn from_iter<I: IntoIterator<Item = (N, T)>>(entries: I) -> Self {
        let mut map = Self::default();
        for (name, value) in entries {
            map.insert(name, value);
        }
        map
    }
}

impl<T> IntoIterator for NameMap<T> {
    type Item = (String, T);
    type IntoIter = std::vec::IntoIter<(String, T)>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<T: Serialize> Serialize for NameMap<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.iter())
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for NameMap<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Entries<T>(PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for Entries<T> {
            type Value = NameMap<T>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object of named entries")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries = NameMap::default();
                while let Some(name) = map.next_key::<String>()? {
                    if entries.contains(&name) {
                        return Err(A::Error::custom(format!("'{name}' is there twice")));
                    }
                    entries.0.push((name, map.next_value()?));
                }
                Ok(entries)
            }
        }

        deserializer.deserialize_map(Entries(PhantomData))
    }
}

impl<T: JsonSchema> JsonSchema for NameMap<T> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        format!("NameMap_of_{}", T::schema_name()).into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "additionalProperties": generator.subschema_for::<T>(),
        })
    }
}

/// Read a value written either in full, as an object, or in short, as a string.
///
/// An untagged enum would do it too, but buffers the value, and so loses the path of a problem
/// inside it and what the problem was.
pub fn string_or_object<'de, D, Short, Full, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    Short: Deserialize<'de> + Into<T>,
    Full: Deserialize<'de> + Into<T>,
{
    struct Forms<Short, Full, T>(PhantomData<(Short, Full, T)>);

    impl<'de, Short, Full, T> Visitor<'de> for Forms<Short, Full, T>
    where
        Short: Deserialize<'de> + Into<T>,
        Full: Deserialize<'de> + Into<T>,
    {
        type Value = T;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a string or an object")
        }

        fn visit_str<E: Error>(self, text: &str) -> Result<T, E> {
            Short::deserialize(serde::de::value::StrDeserializer::new(text)).map(Into::into)
        }

        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<T, A::Error> {
            Full::deserialize(MapAccessDeserializer::new(map)).map(Into::into)
        }
    }

    deserializer.deserialize_any(Forms::<Short, Full, T>(PhantomData))
}

/// For `skip_serializing_if`: what a file need not say.
pub fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// For `skip_serializing_if`, on a size that is 1 unless the file says otherwise.
pub fn is_one<T: From<u8> + PartialEq>(value: &T) -> bool {
    *value == T::from(1)
}

pub const fn one() -> f64 {
    1.0
}

pub fn positive<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    let value = f64::deserialize(deserializer)?;
    if value > 0.0 {
        Ok(value)
    } else {
        Err(D::Error::custom(format!("{value} is not more than 0")))
    }
}

pub fn some_positive<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<f64>, D::Error> {
    positive(deserializer).map(Some)
}

pub fn at_least_one<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    let names = Vec::deserialize(deserializer)?;
    if names.is_empty() {
        return Err(D::Error::custom("the list is empty: it needs at least one"));
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_change_where_they_are() {
        let mut map: NameMap<i32> = [("a", 1), ("b", 2), ("c", 3)].into_iter().collect();
        assert!(map.rename("b", "d") && map.rename("d", "d"));
        assert!(!map.rename("a", "c") && !map.rename("x", "y"));
        *map.get_mut("d").unwrap() += 5;
        assert_eq!(map.remove("a"), Some(1));
        assert_eq!(map.remove("a"), None);
        assert_eq!(map.iter().collect::<Vec<_>>(), [("d", &7), ("c", &3)]);
    }
}
