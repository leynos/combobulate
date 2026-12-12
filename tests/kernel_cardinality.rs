//! Boundary rows, properties and staging evidence for checked cardinality.
//!
//! The kernel may take no dev-dependency, so its own tests are plain `#[test]`
//! functions using only `core`. The cases that read best as a table, the
//! property comparisons and the cost-case replay live here, in the root
//! package, where `rstest`, `proptest` and `serde_json` are available. Both
//! suites call the one shipped body; neither has a copy of it.
//!
//! `model` holds the independent `u128` oracle and the generators; `cases`
//! holds the handwritten rows, the cost-case replay, the staging table and the
//! A2 width check; `properties` runs the oracle, permutation and negative
//! control properties. The oracle shares no code with the kernel, so a defect
//! in the zero scan, the checked product or the limit comparison shows up as a
//! disagreement.

#[path = "kernel_cardinality/cases.rs"]
mod cases;
#[path = "kernel_cardinality/model.rs"]
mod model;
#[path = "kernel_cardinality/properties.rs"]
mod properties;
