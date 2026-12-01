use std::collections::BTreeMap;
use std::marker::PhantomData;

use serde::de::{Error as _, MapAccess, Visitor};
use serde::*;

#[cfg(feature = "botw-data")]
use crate::botw::stock_name_for_hash;
use crate::{FixedString, ResourceSizeTable, CRC32};

impl ResourceSizeTable {
    /// *Requires the `json` feature.*
    /// Generate a JSON string representation of this RSTB.
    pub fn to_text(&self) -> String {
        serde_json::to_string(self).expect("RSTB should serialize without error")
    }

    /// *Requires the `json` feature.*
    /// Generate a JSON string representation of this RSTB, pretty-printed.
    pub fn to_text_pretty(&self) -> String {
        serde_json::to_string_pretty(self).expect("RSTB should serialize without error")
    }

    /// *Requires the `json` feature.*
    /// Parse a JSON representation of an RSTB file.
    ///
    /// The legacy `crc_map`/`name_map` shape is unchanged, but duplicate keys
    /// are now rejected instead of silently keeping the last value.
    pub fn from_text<S: AsRef<str>>(text: S) -> crate::Result<Self> {
        serde_json::from_str(text.as_ref()).map_err(|e| e.into())
    }
}

#[cfg(feature = "botw-data")]
pub(crate) fn serialize<S>(tree: &BTreeMap<u32, u32>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    tree.iter()
        .map(|(k, v)| {
            (
                stock_name_for_hash(*k)
                    .map(str::to_owned)
                    .unwrap_or_else(|| k.to_string()),
                *v,
            )
        })
        .collect::<BTreeMap<String, u32>>()
        .serialize(serializer)
}

#[cfg(not(feature = "botw-data"))]
pub(crate) fn serialize<S>(tree: &BTreeMap<u32, u32>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    BTreeMap::<u32, u32>::serialize(tree, serializer)
}

/// A map deserializer that rejects duplicate keys instead of silently keeping
/// the last value.
struct UniqueMap<K, V>(BTreeMap<K, V>);

struct UniqueMapVisitor<K, V>(PhantomData<(K, V)>);

impl<'de, K, V> Visitor<'de> for UniqueMapVisitor<K, V>
where
    K: Deserialize<'de> + Ord,
    V: Deserialize<'de>,
{
    type Value = UniqueMap<K, V>;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a map with unique keys")
    }

    fn visit_map<A>(self, mut input: A) -> Result<Self::Value, A::Error>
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
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_map(UniqueMapVisitor(PhantomData))
    }
}

#[derive(Deserialize)]
struct JsonRepresentation {
    crc_map: UniqueMap<String, u32>,
    name_map: UniqueMap<String, u32>,
}

impl<'de> Deserialize<'de> for ResourceSizeTable {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let json = JsonRepresentation::deserialize(deserializer)?;
        let mut crc_map = BTreeMap::new();
        for (key, size) in json.crc_map.0 {
            let hash = match key.parse::<u32>() {
                Ok(hash) => hash,
                Err(_) => CRC32.checksum(key.as_bytes()),
            };
            if crc_map.insert(hash, size).is_some() {
                return Err(D::Error::custom("duplicate CRC entry after hashing filenames"));
            }
        }
        let mut name_map = BTreeMap::new();
        for (name, size) in json.name_map.0 {
            if name.is_empty() || name.len() > 128 {
                return Err(D::Error::custom("invalid RSTB name entry"));
            }
            name_map.insert(FixedString::new(&name), size);
        }
        Ok(ResourceSizeTable { crc_map, name_map })
    }
}

#[cfg(test)]
mod tests {
    use crate::{ResourceSizeTable, CRC32};

    #[cfg(feature = "botw-data")]
    #[test]
    fn text_roundtrip() {
        let json_rstb = crate::botw::WIIU_RSTB.to_text();
        let copy_rstb = crate::ResourceSizeTable::from_text(json_rstb).unwrap();
        assert_eq!(
            copy_rstb.get("Map/MainField/A-1/A-1_Dynamic.mubin"),
            Some(48800)
        )
    }

    #[test]
    fn duplicate_keys_are_rejected() {
        assert!(ResourceSizeTable::from_text(
            "{\"crc_map\":{\"1\":10,\"1\":20},\"name_map\":{}}"
        )
        .is_err());
        assert!(ResourceSizeTable::from_text(
            "{\"crc_map\":{},\"name_map\":{\"Actor/Foo.bxml\":10,\"Actor/Foo.bxml\":20}}"
        )
        .is_err());
    }

    #[test]
    fn ambiguous_legacy_names_are_rejected() {
        let name = "Actor/Foo.bxml";
        let hash = CRC32.checksum(name.as_bytes());
        let json = format!("{{\"crc_map\":{{\"{hash}\":1,\"{name}\":2}},\"name_map\":{{}}}}");
        assert!(ResourceSizeTable::from_text(&json).is_err());
    }

    #[test]
    fn valid_legacy_input_still_parses() {
        let name = "Actor/Foo.bxml";
        let json = format!("{{\"crc_map\":{{\"123\":456,\"{name}\":789}},\"name_map\":{{\"{name}\":999}}}}");
        let table = ResourceSizeTable::from_text(&json).unwrap();
        assert_eq!(table.get(123u32), Some(456));
        assert_eq!(table.get(CRC32.checksum(name.as_bytes())), Some(789));
        // 1.x lookup order is preserved: CRC table first, then exact names.
        assert_eq!(table.get(name), Some(789));
        assert_eq!(table.name_map.get(name), Some(&999));
    }
}
