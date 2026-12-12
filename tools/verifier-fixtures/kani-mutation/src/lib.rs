//! The Kani mutation control for the cardinality kernel.
//!
//! This fixture is a copy of the kernel subject with one deliberate defect: its
//! body is generated from `crates/combobulate-kernel/src/cardinality.rs` by
//! `scripts/kani_mutation.py`, which deletes only the zero scan. The harness is
//! the shipped `overflow_witnesses` concrete triple, so a Kani run over this
//! crate must reject the mutation with the shipped harness's own message.
//! `make kani` derives the body, runs the fixture under a 60-second timeout and
//! treats that rejection as the expected outcome.
//!
//! The committed `zero_scan_deletion.log` is one labelled observation of that
//! rejection. It is not replayed by a gate; the re-runnable derivation and run
//! are the control.
//!
//! The fixture is deliberately separate from `kani-kernel`: it must fail, and a
//! failing harness cannot live in the manifest of claims that must pass.

#[cfg(kani)]
#[path = "cardinality_mutated.rs"]
mod mutated;

#[cfg(kani)]
#[path = "overflow_witnesses.rs"]
mod shipped;
