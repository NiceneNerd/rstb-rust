//! Shared binary parsing and validation for the RSTB format.
//!
//! Both [`crate::view::ResourceSizeTableRef`] and [`crate::ResourceSizeTable`]
//! use these functions so parsing rules stay consistent.

use crate::{Endian, RstbError};

/// Size of the RSTB header in bytes: magic (4) + CRC count (4) + name count (4).
pub const HEADER_LEN: usize = 12;

/// Size of each CRC table entry: CRC (4) + size (4).
pub const CRC_ENTRY_SIZE: usize = 8;

/// Size of each name-table field: 128-byte name + 4-byte size.
pub const NAME_FIELD_SIZE: usize = 132;

/// Maximum name payload length, leaving room for the NUL terminator in the
/// 128-byte on-disk field.
pub const MAX_NAME_LEN: usize = 127;

/// Magic bytes for an uncompressed RSTB.
pub const MAGIC_RSTB: &[u8; 4] = b"RSTB";

/// Magic bytes for Yaz0-compressed data.
pub const MAGIC_YAZ0: &[u8; 4] = b"Yaz0";

/// Read a u32 from `bytes` at `offset` using `endian`.
pub fn read_u32_at(bytes: &[u8], offset: usize, endian: Endian) -> Result<u32, RstbError> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or(RstbError::UnexpectedEnd)?;
    Ok(match endian {
        Endian::Big => u32::from_be_bytes(slice.try_into().map_err(|_| RstbError::UnexpectedEnd)?),
        Endian::Little => {
            u32::from_le_bytes(slice.try_into().map_err(|_| RstbError::UnexpectedEnd)?)
        }
    })
}

/// Calculate the expected total file length for given entry counts.
///
/// Returns an error if the calculation overflows.
pub fn crc_table_len(crc_count: u32, name_count: u32) -> Result<usize, RstbError> {
    let crc_bytes =
        crc_count
            .checked_mul(CRC_ENTRY_SIZE as u32)
            .ok_or(RstbError::OutputTooLarge {
                size: crc_count as usize,
                limit: 0,
            })?;
    let name_bytes =
        name_count
            .checked_mul(NAME_FIELD_SIZE as u32)
            .ok_or(RstbError::OutputTooLarge {
                size: name_count as usize,
                limit: 0,
            })?;
    let total = HEADER_LEN
        .checked_add(crc_bytes as usize)
        .and_then(|v| v.checked_add(name_bytes as usize))
        .ok_or(RstbError::OutputTooLarge {
            size: usize::MAX,
            limit: 0,
        })?;
    Ok(total)
}

/// Validate a 128-byte name field.
///
/// Returns `Ok(())` if the field contains a non-empty, NUL-terminated,
/// UTF-8 name of at most 127 bytes. Padding after the NUL is ignored.
pub fn validate_name_bytes(field: &[u8]) -> Result<(), RstbError> {
    if field.len() < NAME_FIELD_SIZE {
        return Err(RstbError::UnexpectedNameEnd);
    }
    let name_field = &field[..MAX_NAME_LEN + 1]; // 128 bytes
    let term = name_field
        .iter()
        .position(|&b| b == 0)
        .ok_or(RstbError::UnexpectedNameEnd)?;
    if term == 0 {
        return Err(RstbError::InvalidName("name is empty"));
    }
    if term > MAX_NAME_LEN {
        return Err(RstbError::InvalidName("name exceeds 127 bytes"));
    }
    core::str::from_utf8(&name_field[..term])
        .map_err(|_| RstbError::InvalidName("name is not valid UTF-8"))?;
    Ok(())
}

/// Extract the name payload from a 128-byte name field.
pub fn extract_name(field: &[u8]) -> Result<&str, RstbError> {
    validate_name_bytes(field)?;
    let term = field[..MAX_NAME_LEN + 1]
        .iter()
        .position(|&b| b == 0)
        .ok_or(RstbError::UnexpectedNameEnd)?;
    core::str::from_utf8(&field[..term]).map_err(|_| RstbError::InvalidName("name is not valid UTF-8"))
}

/// Extract the size value from a 128-byte name field.
pub fn extract_name_size(field: &[u8], endian: Endian) -> Result<u32, RstbError> {
    if field.len() < NAME_FIELD_SIZE {
        return Err(RstbError::UnexpectedNameEnd);
    }
    read_u32_at(field, MAX_NAME_LEN + 1, endian)
}

/// Maximum Yaz0 output size in bytes for an RSTB.
///
/// Prevents allocation-based denial of service from a hostile header.
pub const MAX_YAZ0_OUTPUT: usize = 64 * 1024 * 1024;

/// Validate the Yaz0 header and return the promised decompressed size.
pub fn check_decompressed_size(compressed: &[u8]) -> Result<usize, RstbError> {
    if compressed.len() < 8 {
        return Err(RstbError::UnexpectedEnd);
    }
    if !compressed.starts_with(MAGIC_YAZ0) {
        return Err(RstbError::InvalidLayout("not a Yaz0 header"));
    }
    let promised =
        u32::from_be_bytes(compressed[4..8].try_into().map_err(|_| RstbError::UnexpectedEnd)?)
            as usize;
    if promised > MAX_YAZ0_OUTPUT {
        return Err(RstbError::OutputTooLarge {
            size: promised,
            limit: MAX_YAZ0_OUTPUT,
        });
    }
    Ok(promised)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_table_len_matches_stock() {
        // Stock Wii U table: 67992 CRC entries, 6 name entries.
        let len = crc_table_len(67992, 6).unwrap();
        assert_eq!(len, 544740);
    }

    #[test]
    fn crc_table_len_overflow() {
        assert!(crc_table_len(u32::MAX, 0).is_err());
        assert!(crc_table_len(0, u32::MAX).is_err());
    }

    #[test]
    fn validate_name_empty_is_error() {
        let field = [0u8; NAME_FIELD_SIZE];
        assert!(validate_name_bytes(&field).is_err());
    }

    #[test]
    fn validate_name_valid() {
        let mut field = [0u8; NAME_FIELD_SIZE];
        let name = b"Test/Name.bxml";
        field[..name.len()].copy_from_slice(name);
        assert!(validate_name_bytes(&field).is_ok());
    }

    #[test]
    fn validate_name_rejects_invalid_utf8() {
        let mut field = [0u8; NAME_FIELD_SIZE];
        field[0] = 0xFF;
        assert!(matches!(
            validate_name_bytes(&field),
            Err(RstbError::InvalidName(_))
        ));
    }

    #[test]
    fn validate_name_too_long() {
        let mut field = [0u8; NAME_FIELD_SIZE];
        for b in &mut field[..MAX_NAME_LEN + 1] {
            *b = b'A';
        }
        assert!(validate_name_bytes(&field).is_err());
    }
}
