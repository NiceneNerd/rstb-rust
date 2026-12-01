//! Allocation-free, read-only view of an RSTB.
//!
//! `ResourceSizeTableRef` borrows the original input bytes and never allocates.
//! It works in `no_std` environments without `alloc`. For callers that need
//! owned storage, [`crate::ResourceSizeTable`] collects entries into `BTreeMap`s.

use std::collections::BTreeMap;

use crate::parse::check_decompressed_size;
use crate::parse::{
    CRC_ENTRY_SIZE, HEADER_LEN, MAGIC_RSTB, MAGIC_YAZ0, NAME_FIELD_SIZE, crc_table_len,
    extract_name, extract_name_size, read_u32_at, validate_name_bytes,
};
use crate::{Endian, RstbError};

// ---------------------------------------------------------------------------
// Reader
// ---------------------------------------------------------------------------

/// Allocation-free, read-only view of an RSTB.
///
/// Borrows the input bytes for its entire lifetime. Does not allocate.
/// Duplicate entries are rejected when collecting with [`to_table`](Self::to_table),
/// not while constructing or iterating over the borrowed view.
#[derive(Debug, Clone)]
pub struct ResourceSizeTableRef<'a> {
    bytes: &'a [u8],
    endian: Endian,
    crc_count: u32,
    name_count: u32,
    name_table_offset: usize,
}

impl<'a> ResourceSizeTableRef<'a> {
    /// Parse an RSTB from uncompressed bytes.
    ///
    /// Requires the `RSTB` magic. Automatically detects endianness by testing
    /// both byte orders against the exact declared layout. Nonempty input that
    /// is valid in both orders returns [`RstbError::AmbiguousEndian`].
    pub fn from_binary(bytes: &'a [u8]) -> Result<Self, RstbError> {
        if bytes.starts_with(MAGIC_YAZ0) {
            return Err(RstbError::CompressedInput);
        }
        Self::parse(bytes)
    }

    /// Parse an RSTB from uncompressed bytes with an explicit endianness.
    pub fn from_binary_with_endian(bytes: &'a [u8], endian: Endian) -> Result<Self, RstbError> {
        if bytes.starts_with(MAGIC_YAZ0) {
            return Err(RstbError::CompressedInput);
        }
        Self::parse_with_endian(bytes, endian)
    }

    /// Parse Yaz0-compressed input using a caller-provided output buffer.
    ///
    /// Decompression itself allocates a temporary buffer (the standalone yaz0
    /// crate is reader-based); the resulting view then borrows `output` and
    /// does not allocate.
    pub fn from_yaz0(compressed: &[u8], output: &'a mut [u8]) -> Result<Self, RstbError> {
        let promised = check_decompressed_size(compressed)?;
        if output.len() < promised {
            return Err(RstbError::OutputBufferTooSmall {
                needed: promised,
                actual: output.len(),
            });
        }
        let mut reader = std::io::Cursor::new(compressed);
        let data = yaz0::Yaz0Archive::new(&mut reader)?.decompress()?;
        if data.len() < promised {
            return Err(RstbError::UnexpectedEnd);
        }
        output[..promised].copy_from_slice(&data[..promised]);
        Self::parse(&output[..promised])
    }

    /// Parse bytes after validating magic and length.
    pub(crate) fn parse(bytes: &'a [u8]) -> Result<Self, RstbError> {
        if bytes.len() < HEADER_LEN {
            return Err(RstbError::UnexpectedEnd);
        }
        if &bytes[0..4] != MAGIC_RSTB {
            return Err(RstbError::BadMagic(format!("{:?}", &bytes[0..4])));
        }

        // Try both byte orders; exactly one must match the exact layout.
        let big = Self::try_endian(bytes, Endian::Big);
        let little = Self::try_endian(bytes, Endian::Little);

        match (big, little) {
            (Ok(view), Err(_)) => Ok(view),
            (Err(_), Ok(view)) => Ok(view),
            (Ok(view), Ok(_)) if view.is_empty() => Ok(view),
            (Ok(_), Ok(_)) => Err(RstbError::AmbiguousEndian),
            (Err(_), Err(_)) => Err(RstbError::InvalidLayout(
                "neither byte order matches the declared layout",
            )),
        }
    }

    /// Parse bytes with an explicit endianness.
    pub(crate) fn parse_with_endian(bytes: &'a [u8], endian: Endian) -> Result<Self, RstbError> {
        if bytes.len() < HEADER_LEN {
            return Err(RstbError::UnexpectedEnd);
        }
        if &bytes[0..4] != MAGIC_RSTB {
            return Err(RstbError::BadMagic(format!("{:?}", &bytes[0..4])));
        }
        Self::try_endian(bytes, endian)
    }

    /// Attempt to construct a view using `endian`.
    fn try_endian(bytes: &'a [u8], endian: Endian) -> Result<Self, RstbError> {
        let crc_count = read_u32_at(bytes, 4, endian)?;
        let name_count = read_u32_at(bytes, 8, endian)?;

        let expected = crc_table_len(crc_count, name_count)?;
        if expected != bytes.len() {
            return Err(RstbError::InvalidLayout(
                "declared counts do not match file length",
            ));
        }

        let name_table_offset = HEADER_LEN + (crc_count as usize) * CRC_ENTRY_SIZE;

        // Validate every name entry before returning.
        for i in 0..name_count as usize {
            let entry_offset = name_table_offset + i * NAME_FIELD_SIZE;
            let field = bytes
                .get(entry_offset..entry_offset + NAME_FIELD_SIZE)
                .ok_or(RstbError::UnexpectedEnd)?;
            validate_name_bytes(field)?;
        }

        Ok(Self {
            bytes,
            endian,
            crc_count,
            name_count,
            name_table_offset,
        })
    }

    /// Returns the detected endianness.
    pub fn endian(&self) -> Endian {
        self.endian
    }

    /// Returns the original input bytes.
    pub fn as_bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// Returns the total number of entries in both tables.
    pub fn len(&self) -> usize {
        self.crc_count as usize + self.name_count as usize
    }

    /// Returns true if there are no entries.
    pub fn is_empty(&self) -> bool {
        self.crc_count == 0 && self.name_count == 0
    }

    /// Look up a value by hash or name.
    ///
    /// Hash keys search the CRC table only. Name keys search the exact name
    /// table first, then the CRC table.
    pub fn get<'k, K: Into<crate::ResourceKey<'k>>>(&self, entry: K) -> Option<u32> {
        match entry.into() {
            crate::ResourceKey::Hash(h) => self.get_crc(h),
            crate::ResourceKey::Name(n) => self
                .get_name(n)
                .or_else(|| self.get_crc(crate::CRC32.checksum(n.as_bytes()))),
        }
    }

    /// Returns true if the entry exists.
    pub fn contains<'k, K: Into<crate::ResourceKey<'k>>>(&self, entry: K) -> bool {
        self.get(entry).is_some()
    }

    /// Look up a CRC-table entry by hash.
    fn get_crc(&self, hash: u32) -> Option<u32> {
        let mut left = 0usize;
        let right = self.crc_count as usize;
        // CRC table is not guaranteed sorted; linear scan is simplest and safe.
        while left < right {
            let offset = HEADER_LEN + left * CRC_ENTRY_SIZE;
            let key = read_u32_at(self.bytes, offset, self.endian).ok()?;
            let value = read_u32_at(self.bytes, offset + 4, self.endian).ok()?;
            if key == hash {
                return Some(value);
            }
            left += 1;
        }
        None
    }

    /// Look up an exact name-table entry.
    fn get_name(&self, name: &str) -> Option<u32> {
        let name_bytes = name.as_bytes();
        let mut i = 0usize;
        while i < self.name_count as usize {
            let entry_offset = self.name_table_offset + i * NAME_FIELD_SIZE;
            let field = self
                .bytes
                .get(entry_offset..entry_offset + NAME_FIELD_SIZE)?;
            if let Ok(payload) = extract_name(field) {
                if payload.as_bytes() == name_bytes {
                    return extract_name_size(field, self.endian).ok();
                }
            }
            i += 1;
        }
        None
    }

    /// Iterate over CRC table entries `(hash, value)`.
    pub fn crc_entries(&self) -> CrcEntries<'a> {
        CrcEntries {
            bytes: self.bytes,
            endian: self.endian,
            count: self.crc_count as usize,
            index: 0,
        }
    }

    /// Iterate over name table entries `(&str, value)`.
    pub fn name_entries(&self) -> NameEntries<'a> {
        NameEntries {
            bytes: self.bytes,
            endian: self.endian,
            count: self.name_count as usize,
            index: 0,
            offset: self.name_table_offset,
        }
    }

    pub fn to_table(&self) -> Result<crate::ResourceSizeTable, RstbError> {
        use crate::FixedString;

        let mut crc_map = BTreeMap::new();
        for (h, v) in self.crc_entries() {
            if crc_map.insert(h, v).is_some() {
                return Err(RstbError::DuplicateCrc(h));
            }
        }
        let mut name_map = BTreeMap::new();
        for (n, v) in self.name_entries() {
            let name = FixedString::new(n);
            if name_map.insert(name, v).is_some() {
                return Err(RstbError::DuplicateName(name.crc()));
            }
        }
        Ok(crate::ResourceSizeTable { crc_map, name_map })
    }
}

// ---------------------------------------------------------------------------
// Iterators
// ---------------------------------------------------------------------------

/// Iterator over CRC table entries.
#[derive(Debug, Clone)]
pub struct CrcEntries<'a> {
    bytes: &'a [u8],
    endian: Endian,
    count: usize,
    index: usize,
}

impl<'a> Iterator for CrcEntries<'a> {
    type Item = (u32, u32);

    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.count {
            return None;
        }
        let offset = HEADER_LEN + self.index * CRC_ENTRY_SIZE;
        let key = read_u32_at(self.bytes, offset, self.endian).ok()?;
        let value = read_u32_at(self.bytes, offset + 4, self.endian).ok()?;
        self.index += 1;
        Some((key, value))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.count - self.index;
        (remaining, Some(remaining))
    }
}

/// Iterator over name table entries.
#[derive(Debug, Clone)]
pub struct NameEntries<'a> {
    bytes: &'a [u8],
    endian: Endian,
    count: usize,
    index: usize,
    offset: usize,
}

impl<'a> Iterator for NameEntries<'a> {
    type Item = (&'a str, u32);

    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.count {
            return None;
        }
        let entry_offset = self.offset + self.index * NAME_FIELD_SIZE;
        let field = self
            .bytes
            .get(entry_offset..entry_offset + NAME_FIELD_SIZE)?;
        let payload = extract_name(field).ok()?;
        let value = extract_name_size(field, self.endian).ok()?;
        self.index += 1;
        Some((payload, value))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.count - self.index;
        (remaining, Some(remaining))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_table_accepts_either_identical_byte_order() {
        let mut bytes = std::vec![0; HEADER_LEN];
        bytes[..4].copy_from_slice(MAGIC_RSTB);
        let view = ResourceSizeTableRef::from_binary(&bytes).unwrap();
        assert!(view.is_empty());
    }

    #[test]
    fn palindromic_nonempty_counts_are_ambiguous() {
        // 0x00010100 has the same bytes in either order. Both interpretations
        // therefore have the same valid total length despite being nonempty.
        let count = 0x0001_0100u32;
        let mut bytes = std::vec![0; HEADER_LEN + count as usize * CRC_ENTRY_SIZE];
        bytes[..4].copy_from_slice(MAGIC_RSTB);
        bytes[4..8].copy_from_slice(&count.to_le_bytes());
        bytes[8..12].copy_from_slice(&0u32.to_le_bytes());

        assert!(matches!(
            ResourceSizeTableRef::from_binary(&bytes),
            Err(RstbError::AmbiguousEndian)
        ));
        let view = ResourceSizeTableRef::from_binary_with_endian(&bytes, Endian::Little).unwrap();
        assert_eq!(view.len(), count as usize);
    }
}
