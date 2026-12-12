//! The Kani mutation control for the cardinality kernel.
//!
//! This fixture copies the shipped three-step body with the zero scan deleted.
//! Its harness is the shipped `overflow_witnesses` concrete triple, so a Kani
//! run over this crate must reject the mutation with the harness's own
//! message. `make kani` treats that rejection as the expected outcome.
//!
//! The fixture is deliberately separate from `kani-kernel`: it must fail, and
//! a failing harness cannot live in the manifest of claims that must pass.

#[cfg(kani)]
mod verification {
    //! The copied body and the control harness.

    /// Why the copied cardinality was refused.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Failure {
        /// The product exceeds the limit or does not fit `usize`.
        ExceedsLimit,
    }

    /// The shipped body with the zero scan deleted.
    ///
    /// This is the deliberate defect the control checks: an overflowing
    /// prefix is refused even when a later extent is zero.
    fn mutated_cardinality(extents: &[usize], limit: usize) -> Result<usize, Failure> {
        let mut product = 1_usize;
        for &extent in extents {
            product = product.checked_mul(extent).ok_or(Failure::ExceedsLimit)?;
        }
        if product > limit {
            return Err(Failure::ExceedsLimit);
        }
        Ok(product)
    }

    /// The zero-wins triple from `overflow_witnesses` must fail here.
    ///
    /// The message is the contract with `make kani`: the mutation must be
    /// rejected for this reason, not for an unrelated harness error.
    #[kani::proof]
    #[kani::unwind(4)]
    fn zero_scan_deletion_is_rejected() {
        assert_eq!(
            mutated_cardinality(&[usize::MAX, usize::MAX, 0], usize::MAX),
            Ok(0),
            "a zero extent must win over an overflowing prefix"
        );
    }
}
