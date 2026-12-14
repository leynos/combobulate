//! Generated from the shipped Kani subject by scripts/kani_mutation.py.
//!
//! Do not edit: the derivation is the control. This file is rebuilt by
//! `make kani` and compiled only in the mutation fixture's Kani build.

use combobulate_kernel::cardinality::CardinalityFailure;
use super::mutated::mutated_cardinality;

    /// Concrete machine-width witnesses at the target width.
    ///
    /// These are the cases a wrapping or zero-late body would get wrong. They
    /// are concrete rather than symbolic because a symbolic product is outside
    /// AC-02's scope; the exact acceptance value is checked, not only the
    /// success flag.
    #[kani::proof]
    #[kani::unwind(4)]
    fn overflow_witnesses() {
        const HALF: usize = 1 << (usize::BITS >> 1);

        assert_eq!(
            mutated_cardinality(&[usize::MAX, 2]),
            Err(CardinalityFailure::ExceedsLimit),
            "the largest extent times two is refused"
        );
        assert_eq!(
            mutated_cardinality(&[HALF, HALF]),
            Err(CardinalityFailure::ExceedsLimit),
            "two half-width factors overflow the target"
        );
        assert_eq!(
            mutated_cardinality(&[HALF, HALF - 1]),
            Ok(HALF * (HALF - 1)),
            "that factor times one less is accepted with its exact value"
        );
        assert_eq!(
            mutated_cardinality(&[usize::MAX, usize::MAX, 0]),
            Ok(0),
            "the zero extent wins over an overflowing prefix"
        );
    }
