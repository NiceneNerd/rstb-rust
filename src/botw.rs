//! Stock BOTW data from generated tables.
//!
//! The generated module is produced by `build.rs` from `data/switch.json` and
//! `data/wiiu.json`. Nothing here parses JSON or YAML at runtime.

#[cfg(feature = "botw-data")]
include!(concat!(env!("OUT_DIR"), "/stock_generated.rs"));

#[cfg(feature = "botw-data")]
use crate::str::ResourceName;
#[cfg(feature = "botw-data")]
use crate::{Endian, ResourceSizeTable, RstbError};

#[cfg(feature = "botw-data")]
/// Expected stock CRC-table entry counts, for verification in debug builds.
const STOCK_CRC_COUNT_WIIU: usize = 67992;
#[cfg(feature = "botw-data")]
const STOCK_CRC_COUNT_SWITCH: usize = 65816;
#[cfg(feature = "botw-data")]
const STOCK_NAME_COUNT_WIIU: usize = 6;
#[cfg(feature = "botw-data")]
const STOCK_NAME_COUNT_SWITCH: usize = 2;

#[cfg(feature = "botw-data")]
impl ResourceSizeTable {
    /// Creates a new copy of a stock BOTW RSTB.
    ///
    /// [`Endian::Big`] returns the 1.5.0 Wii U table; [`Endian::Little`]
    /// returns the 1.6.0 Switch table.
    pub fn new_from_stock(endian: Endian) -> core::result::Result<Self, RstbError> {
        let mut table = ResourceSizeTable::default();

        for entry in STOCK_NAMES {
            let (crc_size, named_size) = match endian {
                Endian::Big => (entry.wiiu_crc, entry.wiiu_named),
                Endian::Little => (entry.switch_crc, entry.switch_named),
            };
            if let Some(size) = crc_size {
                table.crc_map.insert(entry.hash, size);
            }
            if let Some(size) = named_size {
                let name = ResourceName::new(entry.name)?;
                table.name_map.insert(name, size);
            }
        }

        for entry in STOCK_NUMERICS {
            let size = match endian {
                Endian::Big => entry.wiiu,
                Endian::Little => entry.switch,
            };
            if let Some(size) = size {
                table.crc_map.insert(entry.hash, size);
            }
        }

        let (expected_crc, expected_names) = match endian {
            Endian::Big => (STOCK_CRC_COUNT_WIIU, STOCK_NAME_COUNT_WIIU),
            Endian::Little => (STOCK_CRC_COUNT_SWITCH, STOCK_NAME_COUNT_SWITCH),
        };
        if cfg!(debug_assertions)
            && (table.crc_map.len() != expected_crc || table.name_map.len() != expected_names)
        {
            return Err(RstbError::InvalidLayout(
                "generated stock data does not match expected entry counts",
            ));
        }

        Ok(table)
    }
}

#[cfg(feature = "botw-data")]
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wiiu_stock_table_counts() {
        let table = ResourceSizeTable::new_from_stock(Endian::Big).unwrap();
        assert_eq!(table.crc_map.len(), 67992, "Wii U CRC entry count");
        assert_eq!(table.name_map.len(), 6, "Wii U name-table entry count");
        assert_eq!(
            table.get("Map/MainField/A-1/A-1_Dynamic.mubin"),
            Some(48800)
        );
    }

    #[test]
    fn switch_stock_table_counts() {
        let table = ResourceSizeTable::new_from_stock(Endian::Little).unwrap();
        assert_eq!(table.crc_map.len(), 65816, "Switch CRC entry count");
        assert_eq!(table.name_map.len(), 2, "Switch name-table entry count");
        assert_eq!(
            table.get("Map/MainField/A-1/A-1_Dynamic.mubin"),
            Some(48960)
        );
    }

    #[test]
    fn stock_tables_are_platform_specific() {
        let wiiu = ResourceSizeTable::new_from_stock(Endian::Big).unwrap();
        let switch = ResourceSizeTable::new_from_stock(Endian::Little).unwrap();
        // A Wii U-only size must not leak into the Switch table.
        assert_ne!(wiiu.crc_map.len(), switch.crc_map.len());
    }

    #[test]
    fn colliding_names_resolved_by_name_table() {
        // SwitchStepL.bphysics and TwnObj_HyruleCastleObject_StoneStatue_B_01.bphysics
        // share CRC 3650068843. Their sizes live only in the name tables.
        let wiiu = ResourceSizeTable::new_from_stock(Endian::Big).unwrap();
        assert_eq!(
            wiiu.get("Actor/Physics/SwitchStepL.bphysics"),
            Some(9652),
            "Wii U SwitchStepL via name table"
        );
        assert_eq!(
            wiiu.get("Actor/Physics/TwnObj_HyruleCastleObject_StoneStatue_B_01.bphysics"),
            Some(2800),
            "Wii U StoneStatue via name table"
        );
        // The raw hash must NOT resolve through the CRC table.
        assert_eq!(wiiu.get(3650068843u32), None);
        // The collision hash must not map to an arbitrary filename.
        assert_eq!(stock_name_for_hash(3650068843), None);
    }

    #[test]
    fn switch_named_entries_present() {
        let switch = ResourceSizeTable::new_from_stock(Endian::Little).unwrap();
        assert_eq!(
            switch.get("Actor/Physics/SwitchStepL.bphysics"),
            Some(14800)
        );
    }

    #[test]
    fn unambiguous_hash_lookup() {
        assert_eq!(
            stock_name_for_hash(crate::CRC32.checksum(b"Map/MainField/A-1/A-1_Dynamic.mubin")),
            Some("Map/MainField/A-1/A-1_Dynamic.mubin")
        );
    }
}
