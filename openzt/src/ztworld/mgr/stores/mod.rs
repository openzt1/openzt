//! Process-global Rust-owned backing stores replacing vanilla's static `BFWorldMgr`/`ZTWorldMgr`
//! containers.
//!
//! Each store keeps its vanilla-memory backend behind `cfg(feature = "reimplementation-tests")`
//! so live tests can run scenarios against both backends and compare return values and save bytes.
//! In non-test builds only the Rust store compiles in; vanilla's own static container stays empty
//! and inert, so vanilla's `atexit` destructor tears it down cleanly.

pub mod building_map;
pub mod counter_map;
pub mod entity_id_index;
pub mod gawk_scenery;
pub mod need_names;
pub mod object_lists;
pub mod type_index;
pub mod unlock_map;
