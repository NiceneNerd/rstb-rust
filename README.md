# BOTW resource size table (RSTB) library in Rust

[![crates.io](https://img.shields.io/crates/v/rstb)](https://crates.io/crates/rstb)
[![api](https://img.shields.io/badge/api-rustdoc-558b2f)](https://docs.rs/rstb/)
[![license](https://img.shields.io/crates/l/rstb)](https://spdx.org/licenses/GPL-3.0-or-later.html)

`rstb` reads, edits, and writes the resource size table from *The Legend of
Zelda: Breath of the Wild*. It supports Wii U and Switch tables, Yaz0
compression, JSON conversion, stock game data, and resource-size calculation.
The core reader also works without `std` or allocation.

## Basic usage

```rust
use rstb::{Endian, ResourceSizeTable};

fn main() -> rstb::Result<()> {
    let bytes = std::fs::read("ResourceSizeTable.product.rsizetable")?;
    let mut table = ResourceSizeTable::from_binary(&bytes)?;

    table.set("Map/MainField/A-1/A-1_Dynamic.mubin", 777)?;
    assert_eq!(
        table.get("Map/MainField/A-1/A-1_Dynamic.mubin"),
        Some(777)
    );

    // An exact-name entry is separate from the CRC entry for the same name.
    table.set_in_name_table("Actor/Physics/SwitchStepL.bphysics", 14800)?;

    #[cfg(feature = "json")]
    let json = table.to_text()?;

    let output = table.to_compressed_binary(Endian::Big)?;
    std::fs::write("ResourceSizeTable.product.srsizetable", output)?;
    Ok(())
}
```

Binary input must begin with `RSTB`, or with `Yaz0` when the `yaz0` feature is
enabled. `ResourceSizeTable::from_binary_with_endian` is available when byte
order should not be inferred. Nonempty input valid in both byte orders returns
`RstbError::AmbiguousEndian` rather than silently selecting an interpretation.

## Allocation-free reading

`ResourceSizeTableRef` borrows the input and does not allocate:

```rust
use rstb::view::ResourceSizeTableRef;

# fn example(bytes: &[u8]) -> rstb::Result<()> {
let table = ResourceSizeTableRef::from_binary(bytes)?;
assert!(table.get(0x1234_5678u32).is_none());

for (hash, size) in table.crc_entries() {
    // Inspect entries without building an owned table.
    let _ = (hash, size);
}
# Ok(())
# }
```

Use `ResourceSizeTableRef::from_yaz0` with a caller-provided output buffer for
compressed input. Call `to_table` when an owned, editable copy is needed. The
borrowed viewer does not scan for duplicate entries; `to_table` rejects them.

## Features

| Feature | Default | Purpose |
| --- | --- | --- |
| `std` | Yes | Standard-library support and file-based calculator functions |
| `alloc` | Through `std`/`calc` | Owned tables and binary output |
| `yaz0` | Yes | Yaz0 reading and writing through `roead` |
| `calc` | Yes | Exact calculations and estimates, including AIDEF-driven `baiprog` |
| `json` | No | Versioned JSON serialization and legacy JSON input |
| `botw-data` | No | Generated Wii U 1.5.0 and Switch 1.6.0 stock tables |

For a minimal owned-table build:

```sh
cargo build --no-default-features --features alloc
```

The read-only viewer needs no features. Generated stock and AIDEF data are
built by `build.rs`; JSON and YAML are not parsed at runtime.

## Calculator behavior

`calc*` functions return values only for supported calculations; unknown
extensions return `None`. `estimate*` functions use dedicated calculations when
available and heuristics for supported estimate-only types. Reasonable estimator
overshoots are intentional. Size-only calls use heuristics for complex types
because no bytes are available to parse.

Malformed input rejected by a dedicated AAMP/BYML parser returns `None` from
both APIs rather than falling back to a plausible heuristic. With `yaz0`
enabled, compressed resource bytes are decompressed before those parsers run.
Without `yaz0`, compressed complex resources that require parsing return
`None`; simple formulas may use the decompressed size promised by the header.

## JSON format

Version 2 output contains `version`, `crc_hashes`, `crc_names`, and
`name_table`. Known, unambiguous stock filenames are written to `crc_names`;
other CRC entries remain decimal hashes in `crc_hashes`. Ambiguous CRC
collisions are never assigned an arbitrary filename. The version 1
`crc_map`/`name_map` representation is still accepted as input. Duplicate keys
in nested maps and unknown top-level fields are rejected.

## Migrating from 1.x

**License change.** rstb 1.x was MIT; rstb 2.0 is GPL-3.0-or-later, matching its
`roead` 2.1.1 dependency. Any tool that distributes a binary linking rstb 2.0
must be GPL-compatible. If you need to stay on MIT terms, use the 1.x line (see
below) instead of upgrading.

### Fallible APIs

These changes are mechanical; the compiler will point at each call site.

| API | 1.x | 2.0 |
| --- | --- | --- |
| `set` | `()` | `Result<()>` |
| `set_in_name_table` | `()` | `Result<()>` |
| `set_from_slice`, `set_from_slice_with_estimate` | `()` | `Result<()>` |
| `to_binary` | `Vec<u8>` | `Result<Vec<u8>>` |
| `to_compressed_binary` | `Vec<u8>` | `Result<Vec<u8>>` |
| `write` | `std::io::Result<()>` | `Result<usize>` |
| `to_text`, `to_text_pretty` | `String` | `Result<String>` |
| `new_from_stock` | `Self` | `Result<Self>` |

### `FixedString` → `ResourceName`

The exported name key is now `ResourceName`, and `name_map` is keyed by it.
Names are validated on construction: valid UTF-8, non-empty, at most 127 bytes,
no NUL bytes. `ResourceName::new` and `TryFrom<&str>` return `Result`.

### Behavior changes the compiler will not catch

- **Lookup order.** 1.x checked the CRC table first, then the exact-name table.
  2.0 checks the exact-name table first, then the CRC table; `remove` follows
  the same order. This matters when a name has entries in both tables (CRC
  collisions such as `Actor/Physics/SwitchStepL.bphysics`). Audit code that
  mixes `set` and `set_in_name_table` on the same name.
- **Calculated setters.** On success, `set_from_slice*` updates an existing
  exact-name entry in place (1.x always wrote the CRC entry); otherwise it
  writes the CRC entry. On failure it removes **both** the exact-name and CRC
  entries (1.x performed a CRC-first `remove`).
- **Binary input.** 1.x accepted magic-less input as a bare CRC table; 2.0
  requires `RSTB` magic (or `Yaz0` with the `yaz0` feature).
- **Endian detection.** 1.x guessed byte order from a name-count heuristic,
  which could silently byte-swap entries. 2.0 validates the exact declared
  layout and returns `AmbiguousEndian` for nonempty input valid in both orders.
  Use `from_binary_with_endian` when byte order is known.
- **Calculator.** Unknown extensions return `None` from `calc*` (1.x returned a
  generic-formula value). Malformed input returns `None` instead of a heuristic
  estimate. Input shorter than 8 bytes returns `None` (1.x could panic).
  Yaz0-compressed resources are decompressed before dedicated parsers run when
  `yaz0` is enabled, and fail closed without it. Size-only and byte-based
  calculations now use identical rounding (an 8-byte big-endian SARC is 448 on
  both paths). Function names are unchanged.

### JSON format

`to_text` now writes version 2 (`version`, `crc_hashes`, `crc_names`,
`name_table`) instead of the legacy `crc_map`/`name_map` shape. Legacy input is
still accepted; duplicate map keys and unknown top-level fields are rejected.
This also affects **non-Rust consumers of rstb JSON files**: anything reading
the old shape must accept version 2 or keep using 1.x output. The table's serde
implementations are now manual (same traits, different output shape).

### Cargo.toml and toolchain

- Default features are `std`, `yaz0`, `calc` (1.x had no default features).
- `botw-data` no longer enables `json`; enable both if you use both.
- The standalone `yaz0` crate is gone; compression and decompression use
  `roead` 2.1.1's faster implementation.
- `roead`/`ryml` git dependencies are replaced by crates.io pins, and
  `include-flate` is gone (stock and AIDEF data are generated at build time).
- MSRV is 1.88 (was 1.80), edition 2024.

### Error variants

| 1.x | 2.0 |
| --- | --- |
| `InsufficientData` | `UnexpectedEnd` |
| `InsufficientNameData` | `UnexpectedNameEnd` |
| `BadMagic(String)` | `BadMagic([u8; 4])` |
| `MissingExtension` | removed (calculators return `None`) |
| `FeatureError(String)` | `FeatureError(&'static str)` |
| `Yaz0Error(yaz0::Error)` | `Yaz0Error(roead::Error)` |

New variants: `AmbiguousEndian`, `DuplicateCrc`, `DuplicateName`,
`OutputBufferTooSmall`, `OutputTooLarge`, `InvalidLayout`, `CompressedInput`,
`InvalidName`.

### New APIs worth knowing about

`ResourceSizeTableRef` (allocation-free borrowed reader, including
`from_yaz0` with a caller-provided output buffer), `from_binary_with_endian`,
and `write_to_slice`/`binary_len` for buffer-based writing.

### What did not change

`calc_from_*`/`estimate_from_*` names, `get`/`contains`/`iter`/`iter_mut`/
`len`/`is_empty`/`remove` signatures, `ResourceKey`, `Endian`, the stock table
contents (Wii U 1.5.0, Switch 1.6.0), and exact calculator values for supported
types.

### The 1.x maintenance line

rstb 1.1 (MIT) carries the non-breaking improvements: the panic fixes,
compressed-resource handling, rounding alignment, endian-detection fix, and
additive reader/writer APIs, without the API, JSON-format, or license changes.
The 1.x line receives bug fixes only; new development happens on 2.x.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
