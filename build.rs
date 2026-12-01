//! Build script for rstb.
//!
//! Generates static stock data from `data/switch.json` and `data/wiiu.json`
//! into `OUT_DIR`, plus compact AIDEF class tables from `data/aidef.yml`.
//! The generated modules are included by `src/botw.rs` and `src/calc`.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

const CRC32: crc::Crc<u32> = crc::Crc::<u32>::new(&crc::CRC_32_ISO_HDLC);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let out_dir = PathBuf::from(env::var("OUT_DIR")?);

    let calc_enabled = env::var("CARGO_FEATURE_CALC").is_ok();
    let botw_data_enabled = env::var("CARGO_FEATURE_BOTW_DATA").is_ok();

    if calc_enabled {
        generate_aidef(&manifest_dir, &out_dir)?;
    }

    if botw_data_enabled {
        generate_stock_tables(&manifest_dir, &out_dir)?;
    }

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=data/aidef.yml");
    println!("cargo:rerun-if-changed=data/switch.json");
    println!("cargo:rerun-if-changed=data/wiiu.json");

    Ok(())
}

// ---------------------------------------------------------------------------
// AIDEF generation (calc feature)
// ---------------------------------------------------------------------------

/// The four AIDEF group names, in the order baiprog uses them.
/// The "Querys" spelling is intentional; it matches data/aidef.yml.
const AIDEF_GROUPS: [&str; 4] = ["AIs", "Actions", "Behaviors", "Querys"];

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

fn generate_aidef(
    manifest_dir: &Path,
    out_dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let aidef_path = manifest_dir.join("data/aidef.yml");
    let aidef_text = fs::read_to_string(&aidef_path)?;

    let tree = ryml::parse::parse_tree(aidef_text.as_bytes())?;
    let root = tree.root();

    // Per group: BTreeMap<class_name, Vec<(param_name, param_type)>>.
    let mut groups: Vec<BTreeMap<String, Vec<(String, String)>>> = Vec::new();

    for group_name in &AIDEF_GROUPS {
        let group_id = find_map_child(&tree, root, group_name)
            .ok_or_else(|| format!("AIDEF root group '{group_name}' missing"))?;

        let mut classes: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        for class_id in tree.children(group_id) {
            let class_name = tree
                .key(class_id)
                .and_then(|k| std::str::from_utf8(k).ok())
                .ok_or_else(|| format!("AIDEF class without a name in group '{group_name}'"))?
                .to_owned();

            let mut params: Vec<(String, String)> = Vec::new();
            if let Some(sinst_id) = find_map_child(&tree, class_id, "StaticInstParams") {
                if !tree.is_seq(sinst_id) {
                    return Err(format!(
                        "AIDEF {group_name}/{class_name}: StaticInstParams is not a sequence"
                    )
                    .into());
                }
                for item_id in tree.children(sinst_id) {
                    let name = scalar_of_map_child(&tree, item_id, "Name")
                        .ok_or_else(|| {
                            format!(
                                "AIDEF {group_name}/{class_name}: StaticInstParams entry \
                                 without Name"
                            )
                        })?
                        .to_owned();
                    let ty = scalar_of_map_child(&tree, item_id, "Type")
                        .ok_or_else(|| {
                            format!(
                                "AIDEF {group_name}/{class_name}: StaticInstParams entry \
                                 without Type"
                            )
                        })?
                        .to_owned();
                    if !matches!(
                        ty.as_str(),
                        "Bool" | "UInt" | "Int" | "Float" | "String" | "Vec3" | "Tree"
                    ) {
                        return Err(format!(
                            "AIDEF {group_name}/{class_name}: unsupported parameter type {ty:?}"
                        )
                        .into());
                    }
                    params.push((name, ty));
                }
            }
            if classes.insert(class_name.clone(), params).is_some() {
                return Err(format!(
                    "AIDEF class {class_name:?} appears twice in {group_name}"
                )
                .into());
            }
        }
        groups.push(classes);
    }

    let mut rust = String::new();
    rust.push_str("// Generated by build.rs from data/aidef.yml\n");
    rust.push_str("// @generated DO NOT EDIT\n\n");

    rust.push_str("/// One static instance parameter definition.\n");
    rust.push_str("#[derive(Debug, Clone, Copy)]\n");
    rust.push_str("pub struct AidefParam {\n");
    rust.push_str("    pub name: &'static str,\n");
    rust.push_str("    pub ty: &'static str,\n");
    rust.push_str("}\n\n");

    rust.push_str("/// One AIDEF class definition.\n");
    rust.push_str("#[derive(Debug, Clone, Copy)]\n");
    rust.push_str("pub struct AidefClass {\n");
    rust.push_str("    pub name: &'static str,\n");
    rust.push_str("    pub params: &'static [AidefParam],\n");
    rust.push_str("}\n\n");

    for (idx, (group_name, classes)) in AIDEF_GROUPS.iter().zip(&groups).enumerate() {
        let group_const = AIDEF_GROUP_CONSTS[idx];
        rust.push_str(&format!(
            "/// AIDEF classes for the `{group_name}` group, sorted by class name.\n"
        ));
        rust.push_str(&format!("pub static {group_const}: &[AidefClass] = &[\n"));
        for (class_name, params) in classes {
            rust.push_str("    AidefClass {\n");
            rust.push_str(&format!(
                "        name: \"{}\",\n",
                escape_rust_str(class_name)
            ));
            if params.is_empty() {
                rust.push_str("        params: &[],\n");
            } else {
                rust.push_str("        params: &[\n");
                for (pname, ptype) in params {
                    rust.push_str(&format!(
                        "            AidefParam {{ name: \"{}\", ty: \"{}\" }},\n",
                        escape_rust_str(pname),
                        escape_rust_str(ptype)
                    ));
                }
                rust.push_str("        ],\n");
            }
            rust.push_str("    },\n");
        }
        rust.push_str("];\n\n");
    }

    // Lookup by (group index, class name) via binary search. Group indices
    // match baiprog's type names: 0 = AI, 1 = Action, 2 = Behavior, 3 = Query.
    rust.push_str("/// Look up a class's static instance parameters.\n");
    rust.push_str("///\n");
    rust.push_str(
        "/// `group` must be one of `\"AI\"`, `\"Action\"`, `\"Behavior\"`, `\"Query\"`.\n",
    );
    rust.push_str("pub fn aidef_find_class(group: &str, class_name: &str) -> Option<&'static [AidefParam]> {\n");
    rust.push_str("    let classes: &[AidefClass] = match group {\n");
    for (idx, group_name) in AIDEF_TYPE_NAMES.iter().enumerate() {
        let group_const = AIDEF_GROUP_CONSTS[idx];
        rust.push_str(&format!("        \"{group_name}\" => {group_const},\n"));
    }
    rust.push_str("        _ => return None,\n");
    rust.push_str("    };\n");
    rust.push_str("    classes\n");
    rust.push_str("        .binary_search_by(|c| c.name.cmp(class_name))\n");
    rust.push_str("        .ok()\n");
    rust.push_str("        .map(|i| classes[i].params)\n");
    rust.push_str("}\n");

    fs::write(out_dir.join("aidef_generated.rs"), rust)?;
    Ok(())
}

/// Type names baiprog passes, in the same order as [`AIDEF_GROUPS`].
const AIDEF_TYPE_NAMES: [&str; 4] = ["AI", "Action", "Behavior", "Query"];
const AIDEF_GROUP_CONSTS: [&str; 4] = ["AIDEF_AI", "AIDEF_ACTION", "AIDEF_BEHAVIOR", "AIDEF_QUERY"];

fn find_map_child(tree: &ryml::Tree, parent: ryml::NodeId, key: &str) -> Option<ryml::NodeId> {
    if !tree.is_map(parent) {
        return None;
    }
    tree.children(parent)
        .find(|child| tree.key(*child) == Some(key.as_bytes()))
}

fn scalar_of_map_child(tree: &ryml::Tree, parent: ryml::NodeId, key: &str) -> Option<String> {
    let child = find_map_child(tree, parent, key)?;
    let val = tree.val(child)?;
    std::str::from_utf8(val).ok().map(|s| s.to_owned())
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
