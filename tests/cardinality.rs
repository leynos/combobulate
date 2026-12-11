//! The public cardinality query, exercised through the facade only.
//!
//! `bdd` binds `tests/features/cardinality.feature`; `facade` holds the
//! handwritten rows, the rendering snapshot, and the differential check
//! against the independent reference oracle. Both call `combobulate::cardinality`
//! and nothing below it, so the evidence is about the public boundary.

#[path = "cardinality/bdd.rs"]
mod bdd;
#[path = "cardinality/facade.rs"]
mod facade;
