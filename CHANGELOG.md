# Changelog

Releases before 2.0.0 are reconstructed from crates.io publish dates and
`Cargo.toml` git history; no tags exist for this crate.

## [1.1.0] - 2026-12-01 (legacy branch; not yet on crates.io)

Non-breaking maintenance release: MIT, MSRV 1.88, edition 2021.

Bug fixes:
- panic guards on <8-byte inputs (return `None`)
- Yaz0-compressed resources decompressed before dedicated parsers (64 MiB cap)
- dedicated parsers failing malformed input return `None` instead of heuristics
- endian auto-detection validates the exact declared layout and returns
  `AmbiguousEndian` instead of silently byte-swapping
- baiprog unknown AIDEF classes return `None` instead of panicking
- baniminfo `unsafe` block removed; crate is `forbid(unsafe_code)`
- JSON duplicate map keys rejected; stock JSON no longer assigns arbitrary
  filenames to CRC-colliding hashes

Additive APIs:
- `view::ResourceSizeTableRef` (borrowed reader with `crc_entries`/
  `name_entries` iterators, `to_table`, `from_yaz0`)
- `ResourceSizeTable::from_binary_with_endian`
- `ResourceSizeTable::write_to_slice` / `binary_len`

Data and dependencies:
- `roead` 2.1.1 shared with the 2.x line; AIDEF tables checked in
- stock and AIDEF data generated at build time; `include-flate` and `ryml`
  gone; `Cargo.lock` committed

Magic-less binary input deprecated (removed in 2.0).

## [1.0.0] - 2024-07-29
- MSRV set to 1.80 (edition 2021).

## [0.9.0] - 2024-07-08
- Dependency updates and clippy fixes.

## [0.8.1] - 2023-05-22
- roead dependency update.

## [0.8.0] - 2023-05-22
- Prevent panics in complex calculations.
- Compress stock JSON data.

## [0.7.0] - 2023-05-17
- Support Rust 1.71 (nightly + stable).

## [0.6.0] - 2023-02-22
- Clippy cleanup, dependency updates, compressed data.

## [0.5.0] - 2023-02-15
- roead update; fixed damage parameter values.

## [0.4.2] - 2022-12-21
- roead dependency update.

## [0.4.1] - 2022-12-21
- Added `bassetting` estimate.

## [0.4.0] - 2022-12-02
- Major calculator work: baiprog calculator (whole-game tested), ASList
  formula, pointer-type generics, estimation formulas, tex bfres infallible
  calculations, bdrop/bxml overhead fixes, RSTB endianness determination fix,
  `bdmgparam` extra buffer removed, new `hksc`/`hknm2` types, unwrap removal,
  extensive tests.

## [0.3.2] - 2021-11-10
- Calculation fixes; estimation formulas.

## [0.3.1] - 2021-11-02
- Docs and metadata updates.

## [0.3.0] - 2021-11-02
- First release in the current repository history: RSTB read/edit, JSON
  conversion, resource-size calculators (simple and complex via factory
  table), stock Wii U/Switch data, Yaz0 support.

## [0.2.2] - 2021-05-14
- `json` module made public; typed `Error` enum retained.

## [0.2.1] - 2021-05-14
- Replaced `Box<dyn Error>` with a typed `Error` enum
  (ParseError, InvalidExtError, InvalidFilenameError, JsonError, Yaz0Error,
  IOError); added `string_from_hash`.

## [0.2.0] - 2021-05-13
- Dependency upgrades (binread 2.1.1, yaz0 0.3.0, serde 1.0.126).

## [0.1.5] - 2021-05-12
- Dependency bumps: yaz0 0.3.0, binread 2.1.1, indexmap 1.6.2,
  csv 1.1.6, serde 1.0.126.

## [0.1.4] - 2021-05-12
- Version bump only.

## [0.1.3] - 2020-11-24
- Dependency bumps (binread 1.4.1, cached 0.20.0, serde 1.0.117,
  indexmap 1.6.0).

## [0.1.2] - 2020-11-24
- Refactored `calc` into a module; added `guess_size`,
  `guess_bfres_value_from_file`, `guess_bfres_value_from_size` (BFRES
  estimation); added `.baiprog`, `.smubin`, `.Tex` types.

## [0.1.1] - 2020-06-19
- Version bump only.

## [0.1.0] - 2020-06-16
- Initial release: RSTB read/edit, JSON conversion, basic size calculators
  (simple and complex via factory table), Yaz0 auto-decompression;
  edition 2018.

## [2.0.0] - 2026-12-01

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
