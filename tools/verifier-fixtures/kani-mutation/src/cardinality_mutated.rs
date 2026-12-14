//! Generated from the shipped cardinality body by scripts/kani_mutation.py.
//!
//! Do not edit: the derivation is the control. This file is rebuilt by
//! `make kani` and compiled only in the mutation fixture's Kani build.

use combobulate_kernel::cardinality::CardinalityFailure;

pub const fn mutated_cardinality_within(
    extents: &[usize],
    limit: usize,
) -> Result<usize, CardinalityFailure> {
    // Pass 2: every extent is now known to be positive, so the product is
    // monotone in its prefixes and a checked overflow is already over every
    // limit. The counter is a fresh binding rather than a reset, because the
    // two loops count different things.
    let mut acc: usize = 1;
    let mut index = 0;
    #[cfg_attr(
        verus_keep_ghost,
        verus_spec(invariant
            index <= extents.len(),
            forall|k: int| 0 <= k < extents.len() ==> extents@[k] >= 1,
            acc as int == product(extents@.take(index as int)),
            decreases extents.len() - index,
        )
    )]
    while index < extents.len() {
        // The prefix product extends by exactly this extent.
        #[cfg(verus_keep_ghost)]
        proof! { lemma_product_step(extents@, index as int); }
        match acc.checked_mul(extents[index]) {
            Some(next) => {
                acc = next;
            }
            None => {
                // An overflowing product already exceeds every limit, so the
                // prefix lemma at this step is what licenses the refusal.
                #[cfg(verus_keep_ghost)]
                proof! { lemma_product_monotone(extents@, index as int + 1); }
                return Err(CardinalityFailure::ExceedsLimit);
            }
        }
        index += 1;
    }
    // The accumulator is now the whole product, so one comparison with the
    // limit decides the outcome. It is outside the loop because an in-loop
    // bound would be false on entry when the limit is zero.
    #[cfg(verus_keep_ghost)]
    proof! { assert(extents@.take(extents.len() as int) == extents@); }
    if acc > limit {
        Err(CardinalityFailure::ExceedsLimit)
    } else {
        Ok(acc)
    }
}

/// The whole-`usize` convenience call over the mutated body.
pub const fn mutated_cardinality(
    extents: &[usize],
) -> Result<usize, CardinalityFailure> {
    mutated_cardinality_within(extents, usize::MAX)
}
