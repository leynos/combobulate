//! The certified rank-one I64 collection model.
//!
//! This crate is the first published collection model a downstream consumer can
//! prove through: [`I64Vector`] is an immutable, borrowed view over typed I64
//! cells, [`checked_i64_vector`] is the fallible constructor that refuses a
//! collection longer than the caller's inclusive limit, and [`identity_i64`]
//! is catalogue operation V032 over that view.
//!
//! The crate is `#![no_std]`: it owns no buffer, allocates nothing, and copies
//! no cell. A view borrows the caller's slice for its whole life, so the
//! identity operation returns that same slice rather than a copy — which is
//! what makes V032's "shares the input handle; no evaluation or copy" promise
//! observable at the type's own boundary.
//!
//! The executable bodies and their Verus specifications are one source. The
//! specifications are gated behind `cfg(verus_keep_ghost)`, so an ordinary
//! build compiles plain Rust and carries no verifier. Compiling the contracts
//! requires both the `verus` feature, which enables the optional `vstd`
//! dependency, and the `verus_keep_ghost` cfg supplied by the pinned Verus
//! build; enabling the feature alone compiles none of the specification
//! material. `crates/combobulate-identity` is therefore both the ordinary
//! library and the verified package.
//!
//! The module split follows the body/contract split the kernel uses: the
//! definitions and their contracts sit together in [`i64_vector`], and the
//! proof-only material — the exported view, the shape function, the general
//! preservation claim and the executable witnesses — sits in
//! `i64_vector_contract`, which an ordinary build does not compile.

#![no_std]
#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
extern crate vstd;

pub mod i64_vector;
#[cfg(verus_keep_ghost)]
pub mod i64_vector_contract;

pub use i64_vector::{
    I64Vector,
    VectorLimit,
    checked_i64_vector,
    identity_i64,
    read_i64,
    total_i64_vector,
};
// The exported proof interface. These names exist only when the pinned Verus
// build supplies `verus_keep_ghost` alongside the `verus` feature, so an
// ordinary build has no `vstd` to name them with. A consumer crate's proof
// imports them from here rather than from the private module, which is what
// makes them part of the public contract the plan asks for.
#[cfg(verus_keep_ghost)]
pub use i64_vector_contract::{lemma_shape, shape_of};
