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
mod verification {
    //! The control harness over the derived body.

    use super::mutated::mutated_cardinality;

    /// The zero-wins triple from `overflow_witnesses` must fail here.
    ///
    /// The message is the contract with `make kani`: the mutation must be
    /// rejected for this reason, not for an unrelated harness error.
    #[kani::proof]
    #[kani::unwind(4)]
    fn overflow_witnesses() {
        assert_eq!(
            mutated_cardinality(&[usize::MAX, usize::MAX, 0], usize::MAX),
            Ok(0),
            "the zero extent wins over an overflowing prefix"
        );
    }
}
