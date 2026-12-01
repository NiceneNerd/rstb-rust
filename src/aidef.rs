//! Static AIDEF class tables, generated from `data/aidef.yml` by the 2.0
//! `build.rs` generator (including its type/duplicate guards) and checked in
//! for the 1.x line. This avoids any runtime YAML parsing and keeps the 1.x
//! build free of the ryml dependency. `data/aidef.yml` has not changed in
//! years; if it ever does, regenerate with the 2.0 build script.

include!("aidef_generated.rs");
