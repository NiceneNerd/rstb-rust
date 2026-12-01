//! Binary reading and writing for RSTB files.
//!
//! Parsing is built on [`crate::view::ResourceSizeTableRef`], which borrows
//! the input and never allocates. The owned [`crate::ResourceSizeTable`]
//! collects entries into `BTreeMap`s for mutation.

use crate::{
    Endian, ResourceSizeTable, RstbError,
    parse::{CRC_ENTRY_SIZE, HEADER_LEN, MAGIC_RSTB, MAGIC_YAZ0, MAX_NAME_LEN, NAME_FIELD_SIZE},
    view::ResourceSizeTableRef,
};
#[cfg(feature = "alloc")]
use alloc::vec::Vec;

#[cfg(feature = "yaz0")]
use crate::parse::check_decompressed_size;

impl ResourceSizeTable {
    /// Reads an RSTB from a byte slice.
    ///
    /// Requires the `RSTB` magic. Yaz0-compressed input is automatically
    /// decompressed when the `yaz0` feature is enabled.
    pub fn from_binary<B: AsRef<[u8]>>(bytes: B) -> Result<Self, RstbError> {
        let bytes = bytes.as_ref();
        if bytes.starts_with(MAGIC_YAZ0) {
            #[cfg(feature = "yaz0")]
            {
                let promised = check_decompressed_size(bytes)?;
                let mut buf = alloc::vec![0; promised];
                roead::yaz0::decompress_into(bytes, &mut buf).map_err(RstbError::Yaz0Error)?;
                let view = ResourceSizeTableRef::parse(&buf)?;
                return view.to_table();
            }
            #[cfg(not(feature = "yaz0"))]
            return Err(RstbError::FeatureError("yaz0"));
        }
        let view = ResourceSizeTableRef::from_binary(bytes)?;
        view.to_table()
    }

    /// Reads an RSTB from a byte slice with an explicit endianness.
    pub fn from_binary_with_endian(bytes: &[u8], endian: Endian) -> Result<Self, RstbError> {
        if bytes.starts_with(MAGIC_YAZ0) {
            #[cfg(feature = "yaz0")]
            {
                let promised = check_decompressed_size(bytes)?;
                let mut buf = alloc::vec![0; promised];
                roead::yaz0::decompress_into(bytes, &mut buf).map_err(RstbError::Yaz0Error)?;
                let view = ResourceSizeTableRef::parse_with_endian(&buf, endian)?;
                return view.to_table();
            }
            #[cfg(not(feature = "yaz0"))]
            return Err(RstbError::FeatureError("yaz0"));
        }
        let view = ResourceSizeTableRef::from_binary_with_endian(bytes, endian)?;
        view.to_table()
    }

    /// Returns the number of bytes needed to serialize this table.
    pub fn binary_len(&self, _endian: Endian) -> Result<usize, RstbError> {
        let crc_count = self
            .crc_map
            .len()
            .try_into()
            .map_err(|_| RstbError::OutputTooLarge {
                size: self.crc_map.len(),
                limit: u32::MAX as usize,
            })?;
        let name_count = self
            .name_map
            .len()
            .try_into()
            .map_err(|_| RstbError::OutputTooLarge {
                size: self.name_map.len(),
                limit: u32::MAX as usize,
            })?;
        crate::parse::crc_table_len(crc_count, name_count)
    }

    /// Writes the RSTB into `output`, returning the number of bytes written.
    ///
    /// `output` must be at least [`binary_len`](Self::binary_len) bytes long.
    pub fn write_to_slice(&self, output: &mut [u8], endian: Endian) -> Result<usize, RstbError> {
        let needed = self.binary_len(endian)?;
        if output.len() < needed {
            return Err(RstbError::OutputBufferTooSmall {
                needed,
                actual: output.len(),
            });
        }

        // Magic
        output[0..4].copy_from_slice(MAGIC_RSTB);

        // Counts
        let crc_count = self.crc_map.len() as u32;
        let name_count = self.name_map.len() as u32;
        write_u32_at(output, 4, crc_count, endian)?;
        write_u32_at(output, 8, name_count, endian)?;

        // CRC entries
        let mut offset = HEADER_LEN;
        for (k, v) in &self.crc_map {
            write_u32_at(output, offset, *k, endian)?;
            write_u32_at(output, offset + 4, *v, endian)?;
            offset += CRC_ENTRY_SIZE;
        }

        // Name entries
        for (name, v) in &self.name_map {
            let field = &mut output[offset..offset + NAME_FIELD_SIZE];
            field.fill(0);
            let bytes = name.as_bytes();
            field[..bytes.len()].copy_from_slice(bytes);
            write_u32_at(field, MAX_NAME_LEN + 1, *v, endian)?;
            offset += NAME_FIELD_SIZE;
        }

        Ok(needed)
    }

    /// Writes the RSTB to a `std::io::Write` implementor.
    #[cfg(feature = "std")]
    pub fn write<W: std::io::Write>(
        &self,
        writer: &mut W,
        endian: Endian,
    ) -> Result<usize, RstbError> {
        let needed = self.binary_len(endian)?;
        let mut buf = alloc::vec![0; needed];
        let written = self.write_to_slice(&mut buf, endian)?;
        debug_assert_eq!(written, needed);
        writer.write_all(&buf).map_err(RstbError::IOError)?;
        Ok(written)
    }

    /// Writes the RSTB to an in-memory buffer.
    #[cfg(feature = "alloc")]
    pub fn to_binary(&self, endian: Endian) -> Result<Vec<u8>, RstbError> {
        let needed = self.binary_len(endian)?;
        let mut buf = alloc::vec![0; needed];
        self.write_to_slice(&mut buf, endian)?;
        Ok(buf)
    }

    /// Writes the RSTB to an in-memory buffer with Yaz0 compression.
    #[cfg(all(feature = "alloc", feature = "yaz0"))]
    pub fn to_compressed_binary(&self, endian: Endian) -> Result<Vec<u8>, RstbError> {
        let binary = self.to_binary(endian)?;
        let bound = roead::yaz0::compress_bound(binary.len()).ok_or(RstbError::OutputTooLarge {
            size: binary.len(),
            limit: usize::MAX,
        })?;
        let mut scratch_storage = alloc::vec![0; roead::yaz0::COMPRESS_SCRATCH_U32_LEN];
        let scratch = roead::yaz0::CompressScratch::new(&mut scratch_storage)
            .map_err(|_| RstbError::Yaz0Error(roead::Error::InvalidData("scratch")))?;
        let mut out = alloc::vec![0; bound];
        let len =
            roead::yaz0::compress_into(&binary, &mut out, scratch).map_err(RstbError::Yaz0Error)?;
        out.truncate(len);
        Ok(out)
    }
}

fn write_u32_at(
    output: &mut [u8],
    offset: usize,
    value: u32,
    endian: Endian,
) -> Result<(), RstbError> {
    let len = output.len();
    let slice = output
        .get_mut(offset..offset + 4)
        .ok_or(RstbError::OutputBufferTooSmall {
            needed: offset + 4,
            actual: len,
        })?;
    match endian {
        Endian::Big => slice.copy_from_slice(&value.to_be_bytes()),
        Endian::Little => slice.copy_from_slice(&value.to_le_bytes()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_stock_table() {
        let bytes = std::fs::read("test/ResourceSizeTable.product.rsizetable").unwrap();
        let table = ResourceSizeTable::from_binary(bytes.as_slice()).unwrap();
        assert_eq!(table.crc_map.len(), 67992);
        assert_eq!(
            table.get("Map/MainField/A-1/A-1_Dynamic.mubin").unwrap(),
            48800
        );
    }

    #[test]
    fn roundtrip() {
        let bytes = std::fs::read("test/ResourceSizeTable.product.rsizetable").unwrap();
        let table = ResourceSizeTable::from_binary(bytes.as_slice()).unwrap();
        let written = table.to_binary(Endian::Big).unwrap();
        let table2 = ResourceSizeTable::from_binary(written.as_slice()).unwrap();
        assert_eq!(table, table2);
    }

    #[test]
    fn reject_short_input() {
        for len in 0..11usize {
            let mut bytes = Vec::with_capacity(len);
            bytes.resize(len, 0);
            let result = ResourceSizeTable::from_binary(bytes);
            assert!(result.is_err(), "length {len} should fail");
        }
    }

    #[test]
    fn reject_bad_magic() {
        let mut bytes = Vec::with_capacity(544740);
        bytes.resize(544740, 0);
        bytes[0..4].copy_from_slice(b"XXXX");
        let result = ResourceSizeTable::from_binary(bytes);
        assert!(result.is_err());
    }

    #[test]
    fn explicit_endian() {
        let bytes = std::fs::read("test/ResourceSizeTable.product.rsizetable").unwrap();
        let table = ResourceSizeTable::from_binary_with_endian(&bytes, Endian::Big).unwrap();
        assert_eq!(table.crc_map.len(), 67992);
    }

    #[test]
    fn empty_table_roundtrip() {
        let table = ResourceSizeTable::default();
        let bytes = table.to_binary(Endian::Big).unwrap();
        assert_eq!(
            ResourceSizeTable::from_binary(bytes.as_slice()).unwrap(),
            table
        );
    }

    #[test]
    fn write_to_slice_matches_to_binary() {
        let bytes = std::fs::read("test/ResourceSizeTable.product.rsizetable").unwrap();
        let table = ResourceSizeTable::from_binary(bytes.as_slice()).unwrap();
        let direct = table.to_binary(Endian::Big).unwrap();
        let needed = table.binary_len(Endian::Big).unwrap();
        let mut buf = alloc::vec![0; needed];
        let written = table.write_to_slice(&mut buf, Endian::Big).unwrap();
        assert_eq!(written, needed);
        assert_eq!(buf, direct);
    }
}
