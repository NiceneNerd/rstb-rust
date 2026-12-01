use std::{borrow::Borrow, collections::BTreeMap, io::Write};

use crate::parse::{
    check_decompressed_size, CRC_ENTRY_SIZE, HEADER_LEN, MAGIC_RSTB, MAGIC_YAZ0, NAME_FIELD_SIZE,
};
use crate::view::ResourceSizeTableRef;
use crate::*;

impl ResourceSizeTable {
    /// Reads an RSTB from a byte slice. Will automatically decompress yaz0
    /// data if the `yaz0` feature is enabled.
    ///
    /// Input beginning with `RSTB` is validated against its exact declared
    /// layout; nonempty input valid in both byte orders returns
    /// [`RstbError::AmbiguousEndian`]. Magic-less input is still accepted as a
    /// bare big-endian CRC table for compatibility, but is **deprecated** and
    /// will be removed in 2.0.
    pub fn from_binary<B: Borrow<[u8]>>(bytes: B) -> Result<Self> {
        let bytes = bytes.borrow();
        if bytes.starts_with(MAGIC_YAZ0) {
            let data = decompress_rstb(bytes)?;
            let view = ResourceSizeTableRef::parse(&data)?;
            return view.to_table();
        }
        if bytes.starts_with(MAGIC_RSTB) {
            let view = ResourceSizeTableRef::from_binary(bytes)?;
            return view.to_table();
        }
        parse_legacy_crc_table(bytes, Endian::Big)
    }

    /// Reads an RSTB from a byte slice with an explicit endianness.
    ///
    /// Skips automatic byte-order detection, so it also accepts tables that
    /// are valid in both byte orders.
    pub fn from_binary_with_endian(bytes: &[u8], endian: Endian) -> Result<Self> {
        if bytes.starts_with(MAGIC_YAZ0) {
            let data = decompress_rstb(bytes)?;
            let view = ResourceSizeTableRef::parse_with_endian(&data, endian)?;
            return view.to_table();
        }
        if bytes.starts_with(MAGIC_RSTB) {
            let view = ResourceSizeTableRef::from_binary_with_endian(bytes, endian)?;
            return view.to_table();
        }
        parse_legacy_crc_table(bytes, endian)
    }

    /// Writes the RSTB to a writer implementing `std::io::Write` with the
    /// specified endianness.
    pub fn write<W: Write>(&self, writer: &mut W, endian: Endian) -> std::io::Result<()> {
        write!(writer, "RSTB")?;
        write_u32(writer, self.crc_map.len() as u32, endian)?;
        write_u32(writer, self.name_map.len() as u32, endian)?;
        for (k, v) in &self.crc_map {
            write_u32(writer, k, endian)?;
            write_u32(writer, v, endian)?;
        }
        for (k, v) in &self.name_map {
            k.write(writer)?;
            write_u32(writer, v, endian)?;
        }
        Ok(())
    }

    /// Writes the RSTB to an in-memory buffer using the specified endianness.
    pub fn to_binary(&self, endian: Endian) -> Vec<u8> {
        let mut buf: Vec<u8> =
            Vec::with_capacity(12 + (self.crc_map.len() * 8) + (self.name_map.len() * 132));
        self.write(&mut buf, endian)
            .expect("Should write to in-memory buffer without error");
        buf
    }

    /// Writes the RSTB to an in-memory buffer using the specified endianness
    /// with yaz0 compression. **Note:** The yaz0 implementation used is
    /// actually really slow, so it's better to compress on your own if it
    /// suits your purpose.
    pub fn to_compressed_binary(&self, endian: Endian) -> Vec<u8> {
        let mut buf: Vec<u8> =
            Vec::with_capacity(12 + (self.crc_map.len() * 8) + (self.name_map.len() * 132));
        {
            let mut writer = std::io::BufWriter::new(&mut buf);
            yaz0::Yaz0Writer::new(&mut writer)
                .compress_and_write(&self.to_binary(endian), yaz0::CompressionLevel::Naive {
                    quality: 7,
                })
                .expect("Should be able to compress without error");
        }
        buf
    }

    /// Returns the number of bytes needed to serialize this table.
    pub fn binary_len(&self, _endian: Endian) -> Result<usize> {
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
    pub fn write_to_slice(&self, output: &mut [u8], endian: Endian) -> Result<usize> {
        let needed = self.binary_len(endian)?;
        if output.len() < needed {
            return Err(RstbError::OutputBufferTooSmall {
                needed,
                actual: output.len(),
            });
        }

        output[0..4].copy_from_slice(MAGIC_RSTB);

        let crc_count = self.crc_map.len() as u32;
        let name_count = self.name_map.len() as u32;
        write_u32_at(output, 4, crc_count, endian)?;
        write_u32_at(output, 8, name_count, endian)?;

        let mut offset = HEADER_LEN;
        for (k, v) in &self.crc_map {
            write_u32_at(output, offset, *k, endian)?;
            write_u32_at(output, offset + 4, *v, endian)?;
            offset += CRC_ENTRY_SIZE;
        }

        for (name, v) in &self.name_map {
            let field = &mut output[offset..offset + NAME_FIELD_SIZE];
            field.fill(0);
            let bytes = name.as_bytes();
            field[..bytes.len()].copy_from_slice(bytes);
            write_u32_at(field, 128, *v, endian)?;
            offset += NAME_FIELD_SIZE;
        }

        Ok(needed)
    }
}

fn decompress_rstb(bytes: &[u8]) -> Result<Vec<u8>> {
    check_decompressed_size(bytes)?;
    let mut reader = std::io::Cursor::new(bytes);
    Ok(yaz0::Yaz0Archive::new(&mut reader)?.decompress()?)
}

/// Deprecated 1.0 behavior: magic-less input is a bare CRC table with no
/// header and no name table.
fn parse_legacy_crc_table(bytes: &[u8], endian: Endian) -> Result<ResourceSizeTable> {
    let crc_table_size = bytes.len() / 8;
    let mut crc_map = BTreeMap::new();
    for i in 0..crc_table_size {
        let offset = i * CRC_ENTRY_SIZE;
        let key = read_u32(&bytes[offset..offset + 4], endian)?;
        let value = read_u32(&bytes[offset + 4..offset + 8], endian)?;
        crc_map.insert(key, value);
    }
    Ok(ResourceSizeTable {
        crc_map,
        name_map: BTreeMap::new(),
    })
}

fn read_u32(slice: &[u8], endian: Endian) -> Result<u32> {
    Ok(match endian {
        Endian::Big => u32::from_be_bytes(slice[0..4].try_into()?),
        Endian::Little => u32::from_le_bytes(slice[0..4].try_into()?),
    })
}

fn write_u32<W: Write, U: Borrow<u32>>(
    writer: &mut W,
    value: U,
    endian: Endian,
) -> std::io::Result<()> {
    match endian {
        Endian::Big => writer.write(&value.borrow().to_be_bytes()),
        Endian::Little => writer.write(&value.borrow().to_le_bytes()),
    }?;
    Ok(())
}

fn write_u32_at(output: &mut [u8], offset: usize, value: u32, endian: Endian) -> Result<()> {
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
    use crate::{Endian, ResourceSizeTable, RstbError};

    #[test]
    fn parse_rstb() {
        let bytes = std::fs::read("test/ResourceSizeTable.product.rsizetable").unwrap();
        let rstb = ResourceSizeTable::from_binary(bytes).unwrap();
        assert_eq!(rstb.crc_map.len(), 67992);
        assert_eq!(rstb.get("Map/MainField/A-1/A-1_Dynamic.mubin"), Some(48800))
    }

    #[test]
    fn rstb_roundtrip() {
        let bytes = std::fs::read("test/ResourceSizeTable.product.rsizetable").unwrap();
        let rstb = ResourceSizeTable::from_binary(bytes.as_slice()).unwrap();
        let new_bytes = rstb.to_compressed_binary(crate::Endian::Big);
        assert_eq!(
            rstb,
            ResourceSizeTable::from_binary(new_bytes.as_slice()).unwrap()
        );
    }

    #[test]
    fn explicit_endian_and_buffer_writes() {
        let bytes = std::fs::read("test/ResourceSizeTable.product.rsizetable").unwrap();
        let table = ResourceSizeTable::from_binary_with_endian(&bytes, Endian::Big).unwrap();
        assert_eq!(table.crc_map.len(), 67992);

        let needed = table.binary_len(Endian::Big).unwrap();
        let mut buf = vec![0; needed];
        let written = table.write_to_slice(&mut buf, Endian::Big).unwrap();
        assert_eq!(written, needed);
        assert_eq!(buf, table.to_binary(Endian::Big));
    }

    #[test]
    fn legacy_magicless_input_still_accepted() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&1u32.to_be_bytes());
        bytes.extend_from_slice(&100u32.to_be_bytes());
        bytes.extend_from_slice(&2u32.to_be_bytes());
        bytes.extend_from_slice(&200u32.to_be_bytes());
        let table = ResourceSizeTable::from_binary(bytes.as_slice()).unwrap();
        assert_eq!(table.crc_map.len(), 2);
        assert_eq!(table.get(1u32), Some(100));
        assert_eq!(table.get(2u32), Some(200));
        assert!(table.name_map.is_empty());
    }

    #[test]
    fn short_and_bad_magic_inputs_are_errors_not_panics() {
        for len in 0..11usize {
            let bytes = vec![0x52; len];
            let result = std::panic::catch_unwind(|| ResourceSizeTable::from_binary(bytes.as_slice()));
            assert!(result.is_ok(), "length {len} must not panic");
        }
        let mut bytes = vec![0; 544740];
        bytes[0..4].copy_from_slice(b"XXXX");
        // The owned reader still accepts magic-less input as a legacy bare
        // CRC table; the validated borrowed view requires the magic.
        assert!(crate::view::ResourceSizeTableRef::from_binary(&bytes).is_err());
    }

    #[test]
    fn palindromic_nonempty_counts_are_ambiguous() {
        let count = 0x0001_0100u32;
        let mut bytes = vec![0; 12 + count as usize * 8];
        bytes[..4].copy_from_slice(b"RSTB");
        bytes[4..8].copy_from_slice(&count.to_le_bytes());
        bytes[8..12].copy_from_slice(&0u32.to_le_bytes());
        // Distinct CRC keys so collecting into an owned table cannot collide.
        for i in 0..count as usize {
            let offset = 12 + i * 8;
            bytes[offset..offset + 4].copy_from_slice(&(i as u32).to_le_bytes());
        }
        assert!(matches!(
            ResourceSizeTable::from_binary(bytes.as_slice()),
            Err(RstbError::AmbiguousEndian)
        ));
        let table = ResourceSizeTable::from_binary_with_endian(bytes.as_slice(), Endian::Little).unwrap();
        assert_eq!(table.len(), count as usize);
    }
}
