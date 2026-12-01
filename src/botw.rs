//! Stock BOTW data from generated tables.
//!
//! The generated module is produced by `build.rs` from `data/switch.json` and
//! `data/wiiu.json`. Nothing here parses JSON or YAML at runtime.

#[cfg(feature = "botw-data")]
include!(concat!(env!("OUT_DIR"), "/stock_generated.rs"));

#[cfg(feature = "botw-data")]
use std::sync::LazyLock;

#[cfg(feature = "botw-data")]
use crate::{Endian, FixedString, ResourceSizeTable};

#[cfg(feature = "botw-data")]
fn stock_table(endian: Endian) -> ResourceSizeTable {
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
            table.name_map.insert(FixedString::new(entry.name), size);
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
    table
}

#[cfg(feature = "botw-data")]
pub(crate) static SWITCH_RSTB: LazyLock<ResourceSizeTable> =
    LazyLock::new(|| stock_table(Endian::Little));
#[cfg(feature = "botw-data")]
pub(crate) static WIIU_RSTB: LazyLock<ResourceSizeTable> =
    LazyLock::new(|| stock_table(Endian::Big));

impl ResourceSizeTable {
    /// *Requires the `botw-data` feature.*
    /// Creates a new copy of a stock BOTW RSTB. Passing `Endian::Big` will
    /// return the RSTB from the 1.5.0 Wii U version, and passing
    /// `Endian::Little` will return the RSTB from the 1.6.0 Switch version.
    #[cfg(feature = "botw-data")]
    pub fn new_from_stock(endian: Endian) -> Self {
        match endian {
            Endian::Big => WIIU_RSTB.clone(),
            Endian::Little => SWITCH_RSTB.clone(),
        }
    }
}

#[cfg(all(test, feature = "botw-data"))]
mod tests {
    use crate::Endian;

    #[test]
    fn parse_resources() {
        assert!(!super::SWITCH_RSTB.is_empty());
        assert_eq!(
            super::SWITCH_RSTB.get("Map/MainField/A-1/A-1_Dynamic.mubin"),
            Some(48960)
        );
        assert!(!super::WIIU_RSTB.is_empty());
        assert_eq!(
            super::WIIU_RSTB.get("Map/MainField/A-1/A-1_Dynamic.mubin"),
            Some(48800)
        );
    }

    #[test]
    fn stock_counts_and_collisions() {
        let wiiu = super::stock_table(Endian::Big);
        assert_eq!(wiiu.crc_map.len(), 67992);
        assert_eq!(wiiu.name_map.len(), 6);
        let switch = super::stock_table(Endian::Little);
        assert_eq!(switch.crc_map.len(), 65816);
        assert_eq!(switch.name_map.len(), 2);
        // These two names share a CRC and must resolve through the name table.
        assert_eq!(
            wiiu.get("Actor/Physics/SwitchStepL.bphysics"),
            Some(9652)
        );
        assert_eq!(wiiu.get(3650068843u32), None);
        assert_eq!(super::stock_name_for_hash(3650068843), None);
    }
}
