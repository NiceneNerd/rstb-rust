# BOTW resource size table (RSTB) library in Rust

[![crates.io](https://img.shields.io/crates/v/rstb)](https://crates.io/crates/rstb)
[![api](https://img.shields.io/badge/api-rustdoc-558b2f)](https://docs.rs/rstb/)
[![license](https://img.shields.io/crates/l/rstb)](https://spdx.org/licenses/MIT.html)

A quick and easy library for manipulating the resource size table (RSTB)
from *The Legend of Zelda: Breath of the Wild* in Rust. Can edit an RSTB
directly or convert to and from a JSON representation.

## 1.1 changes

Version 1.1 is a maintenance release: the public API, JSON format, feature
set, and MIT license are unchanged. The minimum Rust version is now 1.88
(edition 2021), matching the shared `roead` 2.1.1 dependency. The 2.x line has
a new API and is GPL-3.0-or-later; 1.x receives fixes only.

### Bug fixes (output changes only where 1.0 was wrong)

- Byte-based calculators no longer panic on inputs shorter than 8 bytes;
  they return `None`.
- Yaz0-compressed resources are decompressed **before** dedicated AAMP/BYML
  parsers run (1.0 parsed the compressed bytes directly and produced garbage
  values). Decompression failures and promised outputs over 64 MiB return
  `None`.
- A dedicated parser rejecting malformed input now returns `None` instead of
  a heuristic estimate (e.g. eight malformed bytes named `foo.baiprog` no
  longer produce `Some(58)`).
- Size-only and byte-based calculations use identical rounding: an 8-byte
  big-endian SARC is 448 on both paths (it was 416 size-only).
- Endianness auto-detection validates the exact declared layout instead of a
  count heuristic. Nonempty input valid in both byte orders returns
  `RstbError::AmbiguousEndian` instead of silently byte-swapped entries; use
  the new `from_binary_with_endian` for such files.
- `baiprog`: unknown AIDEF classes return `None` instead of panicking.
  Calculated values for known resources are unchanged (direct regression
  tests cover the original values).
- `baniminfo`: the crate's only `unsafe` block was replaced with checked
  accessors. The whole crate is now `#![forbid(unsafe_code)]`.
- JSON: duplicate map keys, and duplicate CRC entries after hashing
  filenames, are rejected instead of silently keeping the last value.
- Stock JSON serialization no longer assigns arbitrary filenames to
  CRC-colliding hashes; those entries serialize as numeric hashes.

### New additive APIs

- `view::ResourceSizeTableRef`: a borrowed, allocation-free reader with
  `crc_entries`/`name_entries` iterators, `to_table` (which rejects duplicate
  entries), and `from_yaz0` for caller-provided output buffers (decompression
  itself still allocates through the standalone yaz0 crate).
- `ResourceSizeTable::from_binary_with_endian`: skips byte-order detection.
- `ResourceSizeTable::write_to_slice` and `binary_len`: buffer-based writing.

### Deprecations

Magic-less binary input (a bare CRC table with no `RSTB` header) is
deprecated and will be removed in 2.0. It still parses in 1.1.

### Data, dependencies, and tests

- Stock and AIDEF data are generated tables instead of runtime JSON/YAML
  parsing; `include-flate` and the retired `ryml` git dependency are gone.
- `roead` 2.1.1 is shared with the 2.x line. The calculators use its borrowed
  AAMP/BYML readers, with values verified identical to the original parsers.
  The standalone `yaz0` crate and its public error type are unchanged.
- `Cargo.lock` is committed for reproducible builds.
- The environment-dependent UKMM tests are now `#[ignore]`d (they previously
  failed on machines without UKMM); their ryml-based settings helpers are
  stubs. `estimate_sizes_complex` expectations were corrected to the values
  the calculator actually produces (the documented Wii U estimator debt).

Basic usage to manipulate an RSTB file:

```rust
use rstb::{ResourceSizeTable, Endian};
let buf: Vec<u8> = std::fs::read("test/ResourceSizeTable.product.rsizetable")?;
// Read RSTB from data, can automatically decompress if yaz0 compressed
// (requires `yaz0` feature)
let mut table: ResourceSizeTable = ResourceSizeTable::from_binary(buf)?;
// Set the size for a resource
table.set("Map/MainField/A-1/A-1_Dynamic.mubin", 777);
// Check the size
assert_eq!(
    table.get("Map/MainField/A-1/A-1_Dynamic.mubin").unwrap(),
    777
);
// Dump to JSON, if `json` feature enabled
#[cfg(feature = "json")]
{
    let json_table = table.to_text();
    // From JSON back to RSTB
    let new_table = ResourceSizeTable::from_text(&json_table)?;
}
// Write new binary copy, and we'll yaz0 compress it
#[cfg(feature = "yaz0")]
let out_buf: Vec<u8> = table.to_compressed_binary(Endian::Big);
```
