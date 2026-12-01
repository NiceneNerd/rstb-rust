//! A quick and easy library for manipulating the resource size table (RSTB)
//! from *The Legend of Zelda: Breath of the Wild* in Rust. Can edit an RSTB
//! directly or convert to and from a JSON representation.
//!
//! Basic usage to manipulate an RSTB file:
//! ```rust
//! # fn main() -> rstb::Result<()> {
//! use rstb::{Endian, ResourceSizeTable};
//! let buf: Vec<u8> = std::fs::read("test/ResourceSizeTable.product.rsizetable")?;
//! // Read RSTB from data, can automatically decompress if yaz0 compressed
//! // (requires `yaz0` feature)
//! let mut table: ResourceSizeTable = ResourceSizeTable::from_binary(buf)?;
//! // Set the size for a resource
//! table.set("Map/MainField/A-1/A-1_Dynamic.mubin", 777)?;
//! // Check the size
//! assert_eq!(
//!     table.get("Map/MainField/A-1/A-1_Dynamic.mubin").unwrap(),
//!     777
//! );
//! // Dump to JSON, if `json` feature enabled
//! #[cfg(feature = "json")]
//! {
//!     let json_table = table.to_text()?;
//!     // From JSON back to RSTB
//!     let new_table = ResourceSizeTable::from_text(&json_table)?;
//! }
//! // Write new binary copy, and we'll yaz0 compress it
//! #[cfg(feature = "yaz0")]
//! let out_buf: Vec<u8> = table.to_compressed_binary(Endian::Big)?;
//! # Ok(())
//! # }
//! ```
//!
//! There are three important optional features: `yaz0`, `json`, and `botw-data`.
//! - **`yaz0`**: Enables parsing yaz0 compressed RSTB files automatically and
//!   the method [`ResourceSizeTable::to_compressed_binary()`]. Compression uses
//!   roead's yaz0 implementation.
//! - **`json`**: Enables serializing/deserializing an RSTB file as JSON, using the
//!   [`to_text()`](ResourceSizeTable::to_text()) and
//!   [`from_text()`](ResourceSizeTable::from_text()) methods on [`ResourceSizeTable`].
//! - **`botw-data`**: Enables access to actual RSTB data from BOTW. This will enable filename
//!   serialization in the [`to_text()`](ResourceSizeTable::to_text()) method if `json` is enabled,
//!   and more importantly enables the [`new_from_stock()`](ResourceSizeTable::new_from_stock)
//!   method to create a copy of the original BOTW RSTB (1.5.0 Wii U or 1.6.0 Switch).
#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(feature = "calc")]
mod aidef;
#[cfg(feature = "alloc")]
mod bin;
#[cfg(feature = "botw-data")]
mod botw;
#[cfg(feature = "calc")]
pub mod calc;
#[cfg(feature = "json")]
mod json;
mod parse;
mod str;
pub mod view;

#[cfg(feature = "alloc")]
use alloc::collections::BTreeMap;

use thiserror::Error;

pub use crate::str::ResourceName;

pub type Result<T> = core::result::Result<T, RstbError>;

/// CRC32 instance matching the standard ISO-HDLC polynomial used by RSTB.
pub(crate) const CRC32: crc::Crc<u32> = crc::Crc::<u32>::new(&crc::CRC_32_ISO_HDLC);

/// An enum representing RSTB endianness. Note that it also serves as shorthand
/// for Wii U (`Big`) or Switch (`Little`) more broadly. So if you are
/// performing an RSTB value calculation or generating a stock RSTB, always use
/// `Endian::Big` for Wii U and `Endian::Little` for Switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endian {
    Big,
    Little,
}

/// An enum representing the possible keys into an RSTB, whether as CRC hashes
/// or resource names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ResourceKey<'a> {
    Name(&'a str),
    Hash(u32),
}

impl<'a> From<&'a str> for ResourceKey<'a> {
    fn from(name: &'a str) -> Self {
        Self::Name(name)
    }
}

impl From<u32> for ResourceKey<'_> {
    fn from(hash: u32) -> Self {
        Self::Hash(hash)
    }
}

/// Represents an error when serializing or deserializing an RSTB
#[derive(Debug, Error)]
pub enum RstbError {
    #[error("Bad RSTB magic: {0:?}, expected \"RSTB\"")]
    BadMagic([u8; 4]),
    #[error("Unexpected end of data")]
    UnexpectedEnd,
    #[error("Unexpected end of data when reading name entry")]
    UnexpectedNameEnd,
    #[error("Invalid name entry")]
    InvalidName(#[from] crate::str::NameError),
    #[error("Invalid RSTB JSON: {0}")]
    #[cfg(feature = "json")]
    InvalidJson(#[from] serde_json::Error),
    #[error("I/O error: {0}")]
    #[cfg(feature = "std")]
    IOError(#[from] std::io::Error),
    #[error("Error compressing RSTB: {0}")]
    #[cfg(feature = "yaz0")]
    Yaz0Error(#[from] roead::Error),
    #[error("Needed feature {0} not enabled")]
    FeatureError(&'static str),
    #[error("Compressed input requires the `yaz0` feature")]
    CompressedInput,
    #[error("Output buffer too small: needed {needed} bytes, got {actual}")]
    OutputBufferTooSmall { needed: usize, actual: usize },
    #[error("Output too large: {size} bytes exceeds {limit} byte limit")]
    OutputTooLarge { size: usize, limit: usize },
    #[error("RSTB layout invalid: {0}")]
    InvalidLayout(&'static str),
    #[error("Byte order ambiguous: provide Endian explicitly")]
    AmbiguousEndian,
    #[error("Duplicate CRC entry: {0}")]
    DuplicateCrc(u32),
    #[error("Duplicate name entry with CRC: {0}")]
    DuplicateName(u32),
}

/// Represents a *Breath of the Wild* resource size table
#[cfg(feature = "alloc")]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ResourceSizeTable {
    pub crc_map: BTreeMap<u32, u32>,
    pub name_map: BTreeMap<ResourceName, u32>,
}

#[cfg(feature = "alloc")]
impl ResourceSizeTable {
    /// Returns true if the RSTB contains a size value for the specified hash or resource name.
    /// Name keys check the exact name table first, then the CRC table.
    /// Hash keys check the CRC table only.
    pub fn contains<'k, K: Into<ResourceKey<'k>>>(&self, entry: K) -> bool {
        match entry.into() {
            ResourceKey::Hash(h) => self.crc_map.contains_key(&h),
            ResourceKey::Name(n) => {
                // If the name cannot be validated, it cannot exist in the exact name table.
                ResourceName::new(n).is_ok_and(|name| self.name_map.contains_key(&name))
                    || self.crc_map.contains_key(&CRC32.checksum(n.as_bytes()))
            }
        }
    }

    /// Returns the RSTB value for the specified hash or resource name if present.
    /// Name keys check the exact name table first, then the CRC table.
    /// Hash keys check the CRC table only.
    pub fn get<'k, K: Into<ResourceKey<'k>>>(&self, entry: K) -> Option<u32> {
        match entry.into() {
            ResourceKey::Hash(h) => self.crc_map.get(&h).copied(),
            ResourceKey::Name(n) => ResourceName::new(n)
                .ok()
                .and_then(|name| self.name_map.get(&name).copied())
                .or_else(|| self.crc_map.get(&CRC32.checksum(n.as_bytes())).copied()),
        }
    }

    /// Sets the RSTB value for the specified hash or resource name in the CRC table.
    /// Name keys write to the CRC table using the name's CRC hash.
    pub fn set<'k, K: Into<ResourceKey<'k>>>(&mut self, entry: K, value: u32) -> Result<()> {
        match entry.into() {
            ResourceKey::Hash(h) => {
                self.crc_map.insert(h, value);
                Ok(())
            }
            ResourceKey::Name(n) => {
                let name = ResourceName::new(n)?;
                self.crc_map.insert(name.crc(), value);
                Ok(())
            }
        }
    }

    /// Sets the RSTB value for the specified resource name in the exact name table.
    /// Does not touch the CRC table; use [`set`](Self::set) for CRC entries.
    pub fn set_in_name_table(&mut self, name: &str, value: u32) -> Result<()> {
        let name = ResourceName::new(name)?;
        self.name_map.insert(name, value);
        Ok(())
    }

    /// Sets the RSTB value for the specified resource name by calculating it
    /// from its data as a byte slice. If the new value cannot be determined,
    /// removes both the exact-name and CRC entries for the resource.
    #[cfg(feature = "calc")]
    pub fn set_from_slice<S: AsRef<str>, B: AsRef<[u8]>>(
        &mut self,
        entry: S,
        data: B,
        endian: Endian,
    ) -> Result<()> {
        let name = entry.as_ref();
        let value = calc::calc_from_slice_and_name(data.as_ref(), name, endian);
        self.set_calculated(name, value)
    }

    /// Sets the RSTB value for the specified resource name by calculating it
    /// from its data as a byte slice. If the new value cannot be determined,
    /// removes both the exact-name and CRC entries for the resource. Applies estimated values
    /// for supported AAMP and BFRES files if applicable.
    #[cfg(feature = "calc")]
    pub fn set_from_slice_with_estimate<S: AsRef<str>, B: AsRef<[u8]>>(
        &mut self,
        entry: S,
        data: B,
        endian: Endian,
    ) -> Result<()> {
        let name = entry.as_ref();
        let value = calc::estimate_from_slice_and_name(data.as_ref(), name, endian);
        self.set_calculated(name, value)
    }

    #[cfg(feature = "calc")]
    fn set_calculated(&mut self, name: &str, value: Option<u32>) -> Result<()> {
        match value {
            Some(value) => {
                let resource_name = ResourceName::new(name)?;
                if let Some(current) = self.name_map.get_mut(&resource_name) {
                    *current = value;
                } else {
                    self.crc_map.insert(resource_name.crc(), value);
                }
            }
            None => {
                if let Ok(resource_name) = ResourceName::new(name) {
                    self.name_map.remove(&resource_name);
                }
                self.crc_map.remove(&CRC32.checksum(name.as_bytes()));
            }
        }
        Ok(())
    }

    /// Returns the number of entries in the RSTB, including both the CRC and name tables.
    pub fn len(&self) -> usize {
        self.crc_map.len() + self.name_map.len()
    }

    /// Returns true if there are no entries in the RSTB, in either the CRC or name table.
    pub fn is_empty(&self) -> bool {
        self.crc_map.is_empty() && self.name_map.is_empty()
    }

    /// Gets an interator over all RSTB entries across both the CRC and name tables.
    pub fn iter(&self) -> impl Iterator<Item = (ResourceKey<'_>, &u32)> {
        self.crc_map
            .iter()
            .map(|(k, v)| (ResourceKey::Hash(*k), v))
            .chain(
                self.name_map
                    .iter()
                    .map(|(k, v)| (ResourceKey::Name(k.as_str()), v)),
            )
    }

    /// Gets a mutable interator over all RSTB entries across both the CRC and name tables.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (ResourceKey<'_>, &mut u32)> {
        self.crc_map
            .iter_mut()
            .map(|(k, v)| (ResourceKey::Hash(*k), v))
            .chain(
                self.name_map
                    .iter_mut()
                    .map(|(k, v)| (ResourceKey::Name(k.as_str()), v)),
            )
    }

    /// Removes an entry from the RSTB.
    /// Hash keys remove from the CRC table only.
    /// Name keys remove from the exact name table if present, otherwise from the CRC table.
    /// Returns the old value if the entry already exists.
    pub fn remove<'k, K: Into<ResourceKey<'k>>>(&mut self, entry: K) -> Option<u32> {
        match entry.into() {
            ResourceKey::Hash(h) => self.crc_map.remove(&h),
            ResourceKey::Name(n) => {
                if let Ok(name) = ResourceName::new(n)
                    && self.name_map.contains_key(&name)
                {
                    return self.name_map.remove(&name);
                }
                let hash = CRC32.checksum(n.as_bytes());
                self.crc_map.remove(&hash)
            }
        }
    }
}

#[cfg(all(test, feature = "alloc"))]
mod tests {
    use super::*;

    #[test]
    fn exact_name_takes_precedence_and_preserves_crc() {
        let name = "Actor/Foo.bxml";
        let hash = CRC32.checksum(name.as_bytes());
        let mut table = ResourceSizeTable::default();
        table.set(name, 100).unwrap();
        table.set_in_name_table(name, 200).unwrap();

        assert_eq!(table.get(name), Some(200));
        assert_eq!(table.get(hash), Some(100));
        assert_eq!(table.crc_map.get(&hash), Some(&100));
        assert_eq!(table.name_map.get(name), Some(&200));
    }

    #[cfg(feature = "calc")]
    #[test]
    fn calculated_setters_update_visible_entries_and_clear_failures() {
        let name = "Actor/Foo.sarc";
        let hash = CRC32.checksum(name.as_bytes());

        for estimate in [false, true] {
            let mut table = ResourceSizeTable::default();
            table.set(name, 100).unwrap();
            table.set_in_name_table(name, 200).unwrap();
            if estimate {
                table
                    .set_from_slice_with_estimate(name, [0; 8], Endian::Big)
                    .unwrap();
            } else {
                table.set_from_slice(name, [0; 8], Endian::Big).unwrap();
            }
            assert_eq!(table.get(name), Some(448));
            assert_eq!(table.get(hash), Some(100));

            let mut table = ResourceSizeTable::default();
            table.set(name, 100).unwrap();
            table.set_in_name_table(name, 200).unwrap();
            if estimate {
                table
                    .set_from_slice_with_estimate(name, [0; 7], Endian::Big)
                    .unwrap();
            } else {
                table.set_from_slice(name, [0; 7], Endian::Big).unwrap();
            }
            assert_eq!(table.get(name), None);
            assert_eq!(table.get(hash), None);
        }
    }
}
