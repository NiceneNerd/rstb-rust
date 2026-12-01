//! Build script for rstb (1.x line).
//!
//! Generates static stock data from `data/switch.json` and `data/wiiu.json`
//! into `OUT_DIR`. AIDEF class tables are checked in as
//! `src/aidef_generated.rs` (produced by the 2.0 generator), so no YAML
//! parsing or ryml dependency is needed here.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

const CRC32: crc::Crc<u32> = crc::Crc::<u32>::new(&crc::CRC_32_ISO_HDLC);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let out_dir = PathBuf::from(env::var("OUT_DIR")?);

    if env::var("CARGO_FEATURE_BOTW_DATA").is_ok() {
        generate_stock_tables(&manifest_dir, &out_dir)?;
    }

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=data/switch.json");
    println!("cargo:rerun-if-changed=data/wiiu.json");

    Ok(())
}

fn escape_rust_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c if c.is_control() => out.extend(c.escape_unicode()),
            _ => out.push(c),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Stock table generation (botw-data feature)
// ---------------------------------------------------------------------------

fn generate_stock_tables(
    manifest_dir: &Path,
    out_dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let wiiu: Value =
        serde_json::from_str(&fs::read_to_string(manifest_dir.join("data/wiiu.json"))?)?;
    let switch: Value =
        serde_json::from_str(&fs::read_to_string(manifest_dir.join("data/switch.json"))?)?;

    // name -> (wiiu_crc_size, switch_crc_size, wiiu_named_size, switch_named_size)
    let mut names: BTreeMap<String, [Option<u32>; 4]> = BTreeMap::new();
    // hash -> (wiiu_size, switch_size) for numeric-only hash entries
    let mut numerics: BTreeMap<u32, [Option<u32>; 2]> = BTreeMap::new();
    // Per-platform CRC-table claims catch numeric/name conflicts while still
    // allowing intentional collisions between exact-name-table entries.
    let mut crc_claims: [BTreeMap<u32, String>; 2] = [BTreeMap::new(), BTreeMap::new()];

    for (platform, value) in [("wiiu", &wiiu), ("switch", &switch)] {
        let slot = match platform {
            "wiiu" => 0usize,
            _ => 1usize,
        };

        let crc_map = value
            .get("crc_map")
            .and_then(Value::as_object)
            .ok_or("wiiu/switch JSON missing crc_map object")?;
        let name_map = value
            .get("name_map")
            .and_then(Value::as_object)
            .ok_or("wiiu/switch JSON missing name_map object")?;

        for (key, val) in crc_map {
            let size = val
                .as_u64()
                .ok_or_else(|| format!("crc_map[{key}] is not an integer"))?;
            if size > u32::MAX as u64 {
                return Err(format!("crc_map[{key}] overflows u32").into());
            }
            let size = size as u32;
            let numeric_hash = if key.chars().all(|c| c.is_ascii_digit()) {
                Some(
                    key.parse::<u32>()
                        .map_err(|_| format!("bad numeric crc_map key {key}"))?,
                )
            } else {
                None
            };
            let hash = numeric_hash.unwrap_or_else(|| CRC32.checksum(key.as_bytes()));
            if let Some(previous) = crc_claims[slot].insert(hash, key.clone()) {
                return Err(format!(
                    "{platform} CRC hash {hash} is claimed by both {previous:?} and {key:?}"
                )
                .into());
            }
            if numeric_hash.is_some() {
                let entry = numerics.entry(hash).or_default();
                if entry[slot].is_some() {
                    return Err(format!("duplicate numeric hash {hash} for {platform}").into());
                }
                entry[slot] = Some(size);
            } else {
                let entry = names.entry(key.clone()).or_default();
                if entry[slot].is_some() {
                    return Err(format!("name {key:?} appears twice in {platform} crc_map").into());
                }
                entry[slot] = Some(size);
            }
        }

        for (name, val) in name_map {
            let size = val
                .as_u64()
                .ok_or_else(|| format!("name_map[{name}] is not an integer"))?;
            if size > u32::MAX as u64 {
                return Err(format!("name_map[{name}] overflows u32").into());
            }
            let named_slot = slot + 2;
            let entry = names.entry(name.clone()).or_default();
            if entry[named_slot].is_some() {
                return Err(format!("name {name:?} appears twice in {platform} name_map").into());
            }
            entry[named_slot] = Some(size as u32);
        }
    }

    let mut records: Vec<(String, u32, [Option<u32>; 4])> = names
        .into_iter()
        .map(|(name, slots)| {
            let hash = CRC32.checksum(name.as_bytes());
            (name, hash, slots)
        })
        .collect();
    records.sort_by(|a, b| (a.1, &a.0).cmp(&(b.1, &b.0)));

    let numeric_records: Vec<(u32, [Option<u32>; 2])> = numerics.into_iter().collect();

    for (slot, platform, expected_crc, expected_names) in [
        (0usize, "wiiu", 67_992usize, 6usize),
        (1usize, "switch", 65_816usize, 2usize),
    ] {
        let crc_count = records
            .iter()
            .filter(|(_, _, slots)| slots[slot].is_some())
            .count()
            + numeric_records
                .iter()
                .filter(|(_, slots)| slots[slot].is_some())
                .count();
        let name_count = records
            .iter()
            .filter(|(_, _, slots)| slots[slot + 2].is_some())
            .count();
        if crc_count != expected_crc || name_count != expected_names {
            return Err(format!(
                "{platform} stock counts are {crc_count} CRC/{name_count} names; expected {expected_crc} CRC/{expected_names} names"
            )
            .into());
        }
    }

    let mut rust = String::new();
    rust.push_str("// Generated by build.rs from data/switch.json and data/wiiu.json\n");
    rust.push_str("// @generated DO NOT EDIT\n\n");

    rust.push_str("/// One known real filename with its per-platform stock sizes.\n");
    rust.push_str("///\n");
    rust.push_str("/// `*_crc` is the size stored in the platform's CRC table for the hash of\n");
    rust.push_str("/// `name`; `*_named` is the size stored in the platform's explicit name\n");
    rust.push_str("/// table. `hash` is the CRC32 of `name`.\n");
    rust.push_str("#[derive(Debug, Clone, Copy)]\n");
    rust.push_str("pub struct StockName {\n");
    rust.push_str("    pub name: &'static str,\n");
    rust.push_str("    pub hash: u32,\n");
    rust.push_str("    pub wiiu_crc: Option<u32>,\n");
    rust.push_str("    pub switch_crc: Option<u32>,\n");
    rust.push_str("    pub wiiu_named: Option<u32>,\n");
    rust.push_str("    pub switch_named: Option<u32>,\n");
    rust.push_str("}\n\n");

    rust.push_str("/// A raw hash entry with no known filename.\n");
    rust.push_str("#[derive(Debug, Clone, Copy)]\n");
    rust.push_str("pub struct StockNumeric {\n");
    rust.push_str("    pub hash: u32,\n");
    rust.push_str("    pub wiiu: Option<u32>,\n");
    rust.push_str("    pub switch: Option<u32>,\n");
    rust.push_str("}\n\n");

    rust.push_str("/// All known real filenames across both stock tables, sorted by\n");
    rust.push_str("/// `(hash, name)`. Multiple entries may share a hash (CRC collisions).\n");
    rust.push_str("pub static STOCK_NAMES: &[StockName] = &[\n");
    for (name, hash, slots) in &records {
        rust.push_str("    StockName {\n");
        rust.push_str(&format!("        name: \"{}\",\n", escape_rust_str(name)));
        rust.push_str(&format!("        hash: {hash},\n"));
        rust.push_str(&format!("        wiiu_crc: {:?},\n", slots[0]));
        rust.push_str(&format!("        switch_crc: {:?},\n", slots[1]));
        rust.push_str(&format!("        wiiu_named: {:?},\n", slots[2]));
        rust.push_str(&format!("        switch_named: {:?},\n", slots[3]));
        rust.push_str("    },\n");
    }
    rust.push_str("];\n\n");

    rust.push_str("/// Raw hash entries with no known filename, sorted by hash.\n");
    rust.push_str("pub static STOCK_NUMERICS: &[StockNumeric] = &[\n");
    for (hash, slots) in &numeric_records {
        rust.push_str("    StockNumeric {\n");
        rust.push_str(&format!("        hash: {hash},\n"));
        rust.push_str(&format!("        wiiu: {:?},\n", slots[0]));
        rust.push_str(&format!("        switch: {:?},\n", slots[1]));
        rust.push_str("    },\n");
    }
    rust.push_str("];\n\n");

    // Collision-aware hash -> name lookup. A hash that belongs to two or more
    // known names (CRC collision) must NOT be mapped to an arbitrary one.
    rust.push_str("/// Look up the unique known filename for a CRC hash.\n");
    rust.push_str("///\n");
    rust.push_str("/// Returns `None` when the hash is unknown or belongs to multiple\n");
    rust.push_str("/// names (CRC collision), since mapping it to one would be arbitrary.\n");
    rust.push_str("pub fn stock_name_for_hash(hash: u32) -> Option<&'static str> {\n");
    rust.push_str("    let idx = STOCK_NAMES\n");
    rust.push_str("        .binary_search_by(|n| n.hash.cmp(&hash))\n");
    rust.push_str("        .ok()?;\n");
    rust.push_str("    let mut first = idx;\n");
    rust.push_str("    while first > 0 && STOCK_NAMES[first - 1].hash == hash {\n");
    rust.push_str("        first -= 1;\n");
    rust.push_str("    }\n");
    rust.push_str("    let mut found: Option<&'static str> = None;\n");
    rust.push_str("    let mut count = 0usize;\n");
    rust.push_str("    for entry in &STOCK_NAMES[first..] {\n");
    rust.push_str("        if entry.hash != hash {\n");
    rust.push_str("            break;\n");
    rust.push_str("        }\n");
    rust.push_str("        count += 1;\n");
    rust.push_str("        found = Some(entry.name);\n");
    rust.push_str("    }\n");
    rust.push_str("    if count == 1 { found } else { None }\n");
    rust.push_str("}\n");

    fs::write(out_dir.join("stock_generated.rs"), rust)?;

    Ok(())
}
