//! The certified rank-one I64 view and its identity operation, as an executor.
//!
//! Every case here calls the crate's public names only. The rows use independent
//! expected slices rather than re-deriving them from the input, so a route that
//! reverses, sorts, drops duplicates or repeats a cell fails. The properties
//! compare against the untouched input, never against a production helper, and
//! the conformance module checks the crate's admission decision against the
//! kernel's cardinality answer for a rank-one shape.
//!
//! `cases` holds the handwritten rows, the pointer-sharing witness and the
//! refusal cases; `properties` runs the generated inputs and the seeded
//! route-mutation control; `conformance` binds this crate's limit rule to the
//! shipped cardinality kernel's.

#[path = "collection_identity/cases.rs"]
mod cases;
#[path = "collection_identity/conformance.rs"]
mod conformance;
#[path = "collection_identity/properties.rs"]
mod properties;
