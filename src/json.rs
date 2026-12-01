//! JSON serialization and deserialization for RSTB tables.
//!
//! Version 2 keeps numeric CRC entries separate from CRC entries whose stock
//! filename is known. This avoids turning an ambiguous CRC collision into an
//! arbitrary filename. The original `crc_map`/`name_map` format remains
//! readable as legacy input.

use core::marker::PhantomData;

use alloc::collections::BTreeMap;
use alloc::string::String;

use serde::de::{Deserializer, Error as _, MapAccess, Visitor};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};

use crate::{CRC32, ResourceName, ResourceSizeTable, Result};

const JSON_VERSION: u8 = 2;

impl ResourceSizeTable {
    /// Generate a version 2 JSON representation of this RSTB.
    pub fn to_text(&self) -> Result<String> {
        serde_json::to_string(self).map_err(Into::into)
    }

    /// Generate a version 2 JSON representation of this RSTB, pretty-printed.
    pub fn to_text_pretty(&self) -> Result<String> {
        serde_json::to_string_pretty(self).map_err(Into::into)
    }

    /// Parse a version 2 or legacy JSON representation of an RSTB.
    pub fn from_text<S: AsRef<str>>(text: S) -> Result<Self> {
        serde_json::from_str(text.as_ref()).map_err(Into::into)
    }
}

#[derive(Serialize)]
struct JsonV2Ref<'a> {
    version: u8,
    /// CRC entries serialized as decimal hash keys.
    crc_hashes: BTreeMap<u32, u32>,
    /// CRC entries with one unambiguous known stock filename.
    crc_names: BTreeMap<&'a str, u32>,
    /// Entries stored in the RSTB's exact-name table.
    name_table: &'a BTreeMap<ResourceName, u32>,
}

impl Serialize for ResourceSizeTable {
    fn serialize<S>(&self, serializer: S) -> core::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut crc_hashes = BTreeMap::new();
        #[allow(unused_mut)]
        let mut crc_names = BTreeMap::new();

        for (&hash, &size) in &self.crc_map {
            #[cfg(feature = "botw-data")]
            if let Some(name) = crate::botw::stock_name_for_hash(hash) {
                crc_names.insert(name, size);
                continue;
            }
            crc_hashes.insert(hash, size);
        }

        JsonV2Ref {
            version: JSON_VERSION,
            crc_hashes,
            crc_names,
            name_table: &self.name_map,
        }
        .serialize(serializer)
    }
}

struct UniqueMap<K, V>(BTreeMap<K, V>);

struct UniqueMapVisitor<K, V>(PhantomData<(K, V)>);

impl<'de, K, V> Visitor<'de> for UniqueMapVisitor<K, V>
where
    K: Deserialize<'de> + Ord,
    V: Deserialize<'de>,
{
    type Value = UniqueMap<K, V>;

    fn expecting(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("a map with unique keys")
    }

    fn visit_map<A>(self, mut input: A) -> core::result::Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut values = BTreeMap::new();
        while let Some((key, value)) = input.next_entry::<K, V>()? {
            if values.insert(key, value).is_some() {
                return Err(A::Error::custom("duplicate map key"));
            }
        }
        Ok(UniqueMap(values))
    }
}

impl<'de, K, V> Deserialize<'de> for UniqueMap<K, V>
where
    K: Deserialize<'de> + Ord,
    V: Deserialize<'de>,
{
    fn deserialize<D>(deserializer: D) -> core::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_map(UniqueMapVisitor(PhantomData))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonRepresentation {
    #[serde(default)]
    version: Option<u8>,
    #[serde(default)]
    crc_hashes: Option<UniqueMap<u32, u32>>,
    #[serde(default)]
    crc_names: Option<UniqueMap<String, u32>>,
    #[serde(default)]
    name_table: Option<UniqueMap<ResourceName, u32>>,
    #[serde(default)]
    crc_map: Option<UniqueMap<String, u32>>,
    #[serde(default)]
    name_map: Option<UniqueMap<ResourceName, u32>>,
}

impl<'de> Deserialize<'de> for ResourceSizeTable {
    fn deserialize<D>(deserializer: D) -> core::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let json = JsonRepresentation::deserialize(deserializer)?;
        match json.version {
            Some(JSON_VERSION) => {
                if json.crc_map.is_some() || json.name_map.is_some() {
                    return Err(D::Error::custom(
                        "version 2 JSON cannot contain legacy crc_map or name_map fields",
                    ));
                }
                let mut table = ResourceSizeTable {
                    crc_map: json
                        .crc_hashes
                        .ok_or_else(|| D::Error::missing_field("crc_hashes"))?
                        .0,
                    name_map: json
                        .name_table
                        .ok_or_else(|| D::Error::missing_field("name_table"))?
                        .0,
                };
                let crc_names = json
                    .crc_names
                    .ok_or_else(|| D::Error::missing_field("crc_names"))?
                    .0;
                for (name, size) in crc_names {
                    let name = ResourceName::new(&name).map_err(D::Error::custom)?;
                    insert_crc(&mut table, name.crc(), size)?;
                }
                Ok(table)
            }
            Some(_) => Err(D::Error::custom("unsupported RSTB JSON version")),
            None => {
                if json.crc_hashes.is_some()
                    || json.crc_names.is_some()
                    || json.name_table.is_some()
                {
                    return Err(D::Error::custom("version 2 JSON is missing its version"));
                }
                let mut table = ResourceSizeTable {
                    crc_map: BTreeMap::new(),
                    name_map: json
                        .name_map
                        .ok_or_else(|| D::Error::missing_field("name_map"))?
                        .0,
                };
                let crc_map = json
                    .crc_map
                    .ok_or_else(|| D::Error::missing_field("crc_map"))?
                    .0;
                for (key, size) in crc_map {
                    let hash = match key.parse::<u32>() {
                        Ok(hash) => hash,
                        Err(_) => CRC32.checksum(key.as_bytes()),
                    };
                    insert_crc(&mut table, hash, size)?;
                }
                Ok(table)
            }
        }
    }
}

fn insert_crc<E: serde::de::Error>(
    table: &mut ResourceSizeTable,
    hash: u32,
    size: u32,
) -> core::result::Result<(), E> {
    if table.crc_map.insert(hash, size).is_some() {
        return Err(E::custom("duplicate CRC entry after hashing filenames"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v2_roundtrip_preserves_both_tables() {
        let mut table = ResourceSizeTable::default();
        table.set(0x0102_0304u32, 123).unwrap();
        table.set_in_name_table("Actor/Foo.bxml", 456).unwrap();

        let json = table.to_text().unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["version"], 2);
        assert!(value.get("crc_hashes").is_some());
        assert!(value.get("crc_names").is_some());
        assert!(value.get("name_table").is_some());
        assert_eq!(ResourceSizeTable::from_text(&json).unwrap(), table);
    }

    #[test]
    fn legacy_roundtrip_and_name_precedence() {
        let name = "Actor/Foo.bxml";
        let legacy = alloc::format!(
            "{{\"crc_map\":{{\"123\":456,\"{name}\":789}},\"name_map\":{{\"{name}\":999}}}}"
        );
        let table = ResourceSizeTable::from_text(&legacy).unwrap();
        assert_eq!(table.get(123u32), Some(456));
        assert_eq!(table.get(CRC32.checksum(name.as_bytes())), Some(789));
        assert_eq!(table.get(name), Some(999));

        let v2 = table.to_text().unwrap();
        assert_eq!(ResourceSizeTable::from_text(&v2).unwrap(), table);
    }

    #[test]
    fn ambiguous_legacy_names_are_rejected() {
        let name = "Actor/Foo.bxml";
        let hash = CRC32.checksum(name.as_bytes());
        let json =
            alloc::format!("{{\"crc_map\":{{\"{hash}\":1,\"{name}\":2}},\"name_map\":{{}}}}");
        assert!(ResourceSizeTable::from_text(&json).is_err());
    }

    #[test]
    fn unsupported_versions_are_rejected() {
        let v3 = "{\"version\":3,\"crc_hashes\":{},\"crc_names\":{},\"name_table\":{}}";
        let versioned_legacy = "{\"version\":1,\"crc_map\":{},\"name_map\":{}}";
        assert!(ResourceSizeTable::from_text(v3).is_err());
        assert!(ResourceSizeTable::from_text(versioned_legacy).is_err());
    }

    #[test]
    fn duplicate_map_keys_are_rejected() {
        let cases = [
            "{\"crc_map\":{\"1\":10,\"1\":20},\"name_map\":{}}",
            "{\"crc_map\":{},\"name_map\":{\"Actor/Foo.bxml\":10,\"Actor/Foo.bxml\":20}}",
            "{\"version\":2,\"crc_hashes\":{\"1\":10,\"1\":20},\"crc_names\":{},\"name_table\":{}}",
            "{\"version\":2,\"crc_hashes\":{},\"crc_names\":{\"Actor/Foo.bxml\":10,\"Actor/Foo.bxml\":20},\"name_table\":{}}",
            "{\"version\":2,\"crc_hashes\":{},\"crc_names\":{},\"name_table\":{\"Actor/Foo.bxml\":10,\"Actor/Foo.bxml\":20}}",
        ];
        for json in cases {
            assert!(
                ResourceSizeTable::from_text(json).is_err(),
                "duplicate keys should be rejected: {json}"
            );
        }
    }

    #[test]
    fn unknown_top_level_fields_are_rejected() {
        let json = "{\"version\":2,\"crc_hashs\":{},\"crc_hashes\":{},\"crc_names\":{},\"name_table\":{}}";
        assert!(ResourceSizeTable::from_text(json).is_err());
    }

    #[test]
    fn invalid_names_are_rejected() {
        let json = "{\"version\":2,\"crc_hashes\":{},\"crc_names\":{},\"name_table\":{\"\":1}}";
        assert!(ResourceSizeTable::from_text(json).is_err());
    }

    #[cfg(feature = "botw-data")]
    #[test]
    fn stock_text_roundtrip() {
        let table = ResourceSizeTable::new_from_stock(crate::Endian::Big).unwrap();
        let json = table.to_text().unwrap();
        let copy = ResourceSizeTable::from_text(&json).unwrap();
        assert_eq!(copy, table);
        assert_eq!(copy.get("Map/MainField/A-1/A-1_Dynamic.mubin"), Some(48800));
    }
}
