# BOTW resource size table (RSTB) library in Rust

[![crates.io](https://img.shields.io/crates/v/rstb)](https://crates.io/crates/rstb)
[![api](https://img.shields.io/badge/api-rustdoc-558b2f)](https://docs.rs/rstb/)
[![license](https://img.shields.io/crates/l/rstb)](https://spdx.org/licenses/GPL-3.0-or-later.html)

A quick and easy library for manipulating the resource size table (RSTB)
from *The Legend of Zelda: Breath of the Wild* in Rust. Can edit an RSTB
directly or convert to and from a JSON representation.
Basic usage to manipulate an RSTB file:

```rust
use rstb::{ResourceSizeTable, Endian};
let buf: Vec<u8> = std::fs::read("test/ResourceSizeTable.product.rsizetable")?;
// Read RSTB from data, can automatically decompress if yaz0 compressed
// (requires `yaz0` feature)
let mut table: ResourceSizeTable = ResourceSizeTable::from_binary(buf)?;
// Set the size for a resource
table.set("Map/MainField/A-1/A-1_Dynamic.mubin", 777)?;
// Check the size
assert_eq!(
    table.get("Map/MainField/A-1/A-1_Dynamic.mubin").unwrap(),
    777
);
// Dump to JSON, if `json` feature enabled
#[cfg(feature = "json")]
{
    let json_table = table.to_text()?;
    // From JSON back to RSTB
    let new_table = ResourceSizeTable::from_text(&json_table)?;
}
// Write new binary copy, and we'll yaz0 compress it
#[cfg(feature = "yaz0")]
let out_buf: Vec<u8> = table.to_compressed_binary(Endian::Big)?;
```

## 2.0 changes

Version 2.0 is a new major version: the license is now GPL-3.0-or-later
(was MIT), the MSRV is 1.88 with edition 2024, and APIs that can fail now
return `Result`. The 1.x line continues on the `legacy` branch as rstb 1.1
(MIT), carrying the same fixes in non-breaking form.

### License

rstb 2.0 is GPL-3.0-or-later, matching its `roead` 2.1.1 dependency. Anything
distributing a binary that links rstb 2.0 must be GPL-compatible. To stay on
MIT terms, use the 1.x line instead.

### Fallible APIs

The compiler will point at each call site:

- `set`, `set_in_name_table`, `set_from_slice`, and
  `set_from_slice_with_estimate` return `Result<()>` instead of `()`.
- `to_binary` and `to_compressed_binary` return `Result<Vec<u8>>` instead of
  `Vec<u8>`; `write` returns `Result<usize>`.
- `to_text` and `to_text_pretty` return `Result<String>` instead of `String`;
  `new_from_stock` returns `Result<Self>`.

### Names

The exported name key is now `ResourceName` instead of `FixedString`, and
`name_map` is keyed by it. Names are validated on construction: valid UTF-8,
non-empty, at most 127 bytes, no NUL bytes. `ResourceName::new` and
`TryFrom<&str>` return `Result`.

### Behavior changes the compiler will not catch

- Lookup order: the exact-name table is checked first, then the CRC table
  (1.x checked the CRC table first); `remove` follows the same order. This
  matters for names present in both tables, e.g. CRC collisions such as
  `Actor/Physics/SwitchStepL.bphysics`.
- Calculated setters (`set_from_slice*`): on success an existing exact-name
  entry is updated in place, otherwise the CRC entry is written (1.x always
  wrote the CRC entry); on failure both entries are removed.
- Binary input must begin with `RSTB` (or `Yaz0` with the `yaz0` feature);
  1.x also accepted magic-less bare CRC tables.
- Endianness is validated against the exact declared layout. Nonempty input
  valid in both byte orders returns `RstbError::AmbiguousEndian` instead of
  silently byte-swapped entries (1.x used a count heuristic); use
  `from_binary_with_endian` when the byte order is known.
- Calculators: unknown extensions return `None` from `calc*` (1.x used a
  generic formula); malformed input returns `None` instead of a heuristic
  estimate; inputs shorter than 8 bytes return `None` instead of panicking;
  Yaz0-compressed resources are decompressed before dedicated parsers run;
  size-only and byte-based calculations use identical rounding. Function
  names are unchanged.

### JSON format

`to_text` writes version 2 (`version`, `crc_hashes`, `crc_names`,
`name_table`) instead of the legacy `crc_map`/`name_map` shape; legacy input
is still accepted. Duplicate map keys and unknown top-level fields are
rejected. Known stock filenames are written to `crc_names`; CRC-colliding
hashes stay numeric in `crc_hashes`. This also affects non-Rust consumers of
rstb JSON files.

### Dependencies, features, and toolchain

- Default features are now `std`, `yaz0`, and `calc`; `botw-data` no longer
  enables `json`.
- The standalone `yaz0` crate is gone; compression and decompression use
  `roead` 2.1.1. The `roead`/`ryml` git dependencies and `include-flate` are
  gone; stock and AIDEF data are generated at build time.
- MSRV is 1.88 (was 1.80); edition 2024 (was 2021).

### Error variants

- Renamed: `InsufficientData` → `UnexpectedEnd`, `InsufficientNameData` →
  `UnexpectedNameEnd`, `BadMagic(String)` → `BadMagic([u8; 4])`,
  `FeatureError(String)` → `FeatureError(&'static str)`,
  `Yaz0Error(yaz0::Error)` → `Yaz0Error(roead::Error)`. `MissingExtension` is
  removed; calculators return `None`.
- New: `AmbiguousEndian`, `DuplicateCrc`, `DuplicateName`,
  `OutputBufferTooSmall`, `OutputTooLarge`, `InvalidLayout`,
  `CompressedInput`, `InvalidName`.

### New APIs

- `view::ResourceSizeTableRef`: a borrowed, allocation-free reader with
  `crc_entries`/`name_entries` iterators, `to_table` (which rejects duplicate
  entries), and `from_yaz0` for caller-provided output buffers. The core
  reader works without `std` or allocation.
- `ResourceSizeTable::from_binary_with_endian`, `write_to_slice`, and
  `binary_len`.

### What did not change

`calc_from_*`/`estimate_from_*` names, `get`/`contains`/`iter`/`iter_mut`/
`len`/`is_empty`/`remove` signatures, `ResourceKey`, `Endian`, the stock
table contents (Wii U 1.5.0, Switch 1.6.0), and exact calculator values for
supported types.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
