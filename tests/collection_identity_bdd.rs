//! `tests/features/collection_identity.feature`, bound to the public calls.
//!
//! The scenarios exercise the certified rank-one I64 view a downstream consumer
//! imports: a non-empty view admitted at its exact limit and read through
//! identity, an empty view admitted at a zero limit, and a request longer than
//! its limit refused with nothing published.
//!
//! The world holds the cells a `Given` step names, the limit it asks for, and
//! what the `When` step observed. Each `Then` step asserts against a value
//! written beside its scenario, so the binding exercises the public boundary
//! rather than restating it. The `bdd` module is `#[path]`-included from this
//! root so the root package's dev-dependencies — `rstest-bdd` and the fixture
//! lint suppressor — are the ones it builds with.

#[path = "collection_identity/bdd.rs"]
mod bdd;
