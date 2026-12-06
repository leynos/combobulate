//! The independent reference evaluator for the semantic contracts.
//!
//! Combobulate's evidence problem is that a test which asks the library what a
//! program means, and then asks the library whether it got the answer right,
//! proves nothing. This crate is the other side of that comparison: a second
//! implementation of the contracts in `spec/semantic-contracts.json`, written
//! from the contract text, against which the production routes are measured.
//!
//! # The independence boundary
//!
//! Four rules make independence a compiler and metadata fact rather than a
//! review convention (OIB-1 to OIB-4, ADR-0013):
//!
//! - OIB-1: this crate declares no dependency of any kind — normal, build or dev — for any target,
//!   and has no build script.
//! - OIB-2: the only dependency edge naming it comes from the root package with kind `dev`. No
//!   shipped crate can reach it.
//! - OIB-3: its sources contain no `include!`, `include_str!`, `include_bytes!`, `#[path]` or
//!   `env!`, so no file outside the crate can enter it at compile time.
//! - OIB-4: a [`Verdict`] can only be produced by [`evaluate`]. Its fields are private, it has no
//!   public constructor, and nothing converts into it, so the harness cannot build an expected
//!   value out of a route's output.
//!
//! Together these mean a fault in an optimized body cannot also appear in the
//! expected value. They do not establish that the reference is *correct*; that
//! is the golden cases' job, and the reference is measured against them.
//!
//! # Algorithmic diversity
//!
//! Where a production route uses a technique, this crate uses a different one,
//! and it never calls, includes, or copies a function body from `src/` or
//! `crates/combobulate-kernel/`. Types and schemas may be shared; execution may
//! not. For SC-12 the kernel scans with `i64::checked_add` and then writes with
//! plain `+`, while [`elementwise_add`] widens to `i128` and finds the least
//! failing position with `Iterator::position`.
//!
//! # Scope
//!
//! Every contract the golden cases exercise is ported: SC-01 to SC-09, SC-11
//! and SC-12. SC-10's corpus is the `comb!` grammar rather than a case list, so
//! it has no arm here and no case to evaluate.

#![forbid(unsafe_code)]

mod aggregate;
mod binary;
mod case;
mod cast;
mod elementwise;
mod evaluate;
mod failure;
mod numeric;
mod observed;
mod reduce;
mod registry;
mod scalar;
mod statistics;
mod structure;
mod verdict;

pub use case::{AggregateOp, Case, Operation};
pub use elementwise::{RefFailure, elementwise_add};
pub use evaluate::evaluate;
pub use observed::Observed;
pub use registry::{is_registered_code, registered_error_codes};
pub use scalar::{BinaryOp, Dtype, Operand, Scalar};
pub use verdict::{Judgement, Verdict};
