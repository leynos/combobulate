//! Checked cardinality of a frame shape.
//!
//! Technical design §4.2 states the rule this file ships: a scalar has shape
//! `[]` and one cell, an empty vector has shape `[0]` and zero cells, and any
//! zero extent makes the count zero. A product that does not fit `usize` — or
//! the caller's limit — is refused rather than wrapped.
//!
//! `checked_cardinality_within` is the only place in the shipped crates where
//! extents are multiplied. Later shape, reshape, view and cost code calls it,
//! or `checked_cardinality`, and never opens its own product. A new bound is a
//! new `limit` argument, not a new function body.
//!
//! The module is `core`-only and allocates nothing. The same source is the
//! Verus subject, so the body a caller executes is the body the proof is
//! about; the loop specifications therefore sit on the statements they govern
//! rather than in a separate proof file.

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
use super::contract::{
    c1,
    c2,
    c3,
    c4,
    c5,
    c6,
    lemma_product_monotone,
    lemma_product_step,
    lemma_zero_extent,
    product,
};

/// Why a cardinality was refused.
///
/// Every variant leaves the caller with nothing published, so a refusal can be
/// handled by falling back to a stricter limit or by reporting the shape.
///
/// ```
/// use combobulate_kernel::cardinality::{CardinalityFailure, checked_cardinality};
///
/// assert_eq!(
///     checked_cardinality(&[usize::MAX, 2]),
///     Err(CardinalityFailure::ExceedsLimit),
///     "an unrepresentable product is refused, never wrapped"
/// );
/// ```
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardinalityFailure {
    /// The mathematical product of the extents exceeds the limit.
    ExceedsLimit,
}

/// The exact product of `extents` when it does not exceed `limit`.
///
/// A zero extent is found first, before any multiplication, so an empty frame
/// such as `[0, usize::MAX]` is `Ok(0)` rather than an overflow. The remaining
/// extents are then multiplied left to right with checked arithmetic, and the
/// one comparison with `limit` happens after the loop. That comparison is
/// what refuses a scalar under a zero limit: the empty product is one, which
/// is greater than zero.
///
/// # Errors
///
/// Returns [`CardinalityFailure::ExceedsLimit`] when the mathematical product
/// exceeds `limit` or does not fit `usize`.
///
/// # Examples
///
/// ```
/// use combobulate_kernel::cardinality::checked_cardinality_within;
///
/// assert_eq!(
///     checked_cardinality_within(&[2, 3], 6),
///     Ok(6),
///     "a product equal to the limit fits"
/// );
/// assert_eq!(
///     checked_cardinality_within(&[2, 3], 5),
///     Err(combobulate_kernel::cardinality::CardinalityFailure::ExceedsLimit),
///     "a product above the limit is refused"
/// );
/// ```
#[cfg_attr(
    verus_keep_ghost,
    verus_verify,
    verus_spec(r =>
        ensures
            // C1: a zero extent makes the result zero, whatever the limit is.
            c1(extents@, limit, r),
            // C2: a published count is the exact product and fits the limit.
            c2(extents@, limit, r),
            // C3: a product that fits the limit is published.
            c3(extents@, limit, r),
            // C4: refusal happens exactly when the product exceeds the limit.
            c4(extents@, limit, r),
            // C5: every published count is within the limit.
            c5(extents@, limit, r),
            // C6: the scalar case is one cell when the limit admits it.
            c6(extents@, limit, r),
    )
)]
// The loop guards bound every index, and Verus discharges each bound as a
// verification obligation, so the indexing is total rather than unchecked.
#[expect(
    clippy::indexing_slicing,
    reason = "the loop guards bound every index and Verus discharges each bound"
)]
pub const fn checked_cardinality_within(
    extents: &[usize],
    limit: usize,
) -> Result<usize, CardinalityFailure> {
    // Pass 1: a zero extent wins over every later (or earlier) product. It
    // returns before any multiplication, so no intermediate can overflow.
    let mut scan = 0;
    #[cfg_attr(
        verus_keep_ghost,
        verus_spec(invariant
            scan <= extents.len(),
            forall|k: int| 0 <= k < scan ==> #[trigger] extents@[k] != 0,
            decreases extents.len() - scan,
        )
    )]
    while scan < extents.len() {
        if extents[scan] == 0 {
            // State the zero product for the solver: the invariant says every
            // earlier extent is non-zero, so this position is the witness.
            #[cfg(verus_keep_ghost)]
            proof! { lemma_zero_extent(extents@, scan as int); }
            return Ok(0);
        }
        scan += 1;
    }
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

/// The exact product of `extents` when it fits `usize`.
///
/// This is the whole-`usize` bound. A caller that needs the language's I64
/// count bound passes `i64::MAX` to [`checked_cardinality_within`] instead.
///
/// # Errors
///
/// Returns [`CardinalityFailure::ExceedsLimit`] when the mathematical product
/// does not fit `usize`.
///
/// # Examples
///
/// ```
/// use combobulate_kernel::cardinality::checked_cardinality;
///
/// assert_eq!(checked_cardinality(&[]), Ok(1), "a scalar has one cell");
/// assert_eq!(checked_cardinality(&[0]), Ok(0), "an empty vector has none");
/// assert_eq!(
///     checked_cardinality(&[usize::MAX, usize::MAX, 0]),
///     Ok(0),
///     "a zero extent wins over an overflowing prefix"
/// );
/// ```
#[cfg_attr(
    verus_keep_ghost,
    verus_verify,
    verus_spec(r =>
        ensures
            c1(extents@, usize::MAX, r),
            c2(extents@, usize::MAX, r),
            c3(extents@, usize::MAX, r),
            c4(extents@, usize::MAX, r),
            c5(extents@, usize::MAX, r),
            c6(extents@, usize::MAX, r),
    )
)]
pub const fn checked_cardinality(extents: &[usize]) -> Result<usize, CardinalityFailure> {
    checked_cardinality_within(extents, usize::MAX)
}

#[cfg(test)]
mod tests {
    //! Checks the shipped object code, not the specification.
    //!
    //! These are plain `#[test]` functions using only `core`, because the
    //! kernel may take no dev-dependency. The parameterized rows and the
    //! properties live in the root package's `tests/kernel_cardinality.rs`.

    use super::{CardinalityFailure, checked_cardinality, checked_cardinality_within};

    #[test]
    fn a_scalar_has_one_cell() {
        assert_eq!(
            checked_cardinality(&[]),
            Ok(1),
            "the empty shape is one cell, not zero"
        );
    }

    #[test]
    fn an_empty_vector_has_no_cells() {
        assert_eq!(
            checked_cardinality(&[0]),
            Ok(0),
            "a zero extent makes the count zero"
        );
    }

    #[test]
    fn a_zero_extent_wins_wherever_it_sits() {
        for shape in [[0, 2, 3], [2, 0, 3], [2, 3, 0]] {
            assert_eq!(
                checked_cardinality(&shape),
                Ok(0),
                "a zero extent anywhere makes the count zero: {shape:?}"
            );
        }
    }

    #[test]
    fn a_zero_extent_wins_over_an_overflowing_prefix() {
        assert_eq!(
            checked_cardinality(&[usize::MAX, usize::MAX, 0]),
            Ok(0),
            "the zero is found before any multiplication can overflow"
        );
    }

    #[test]
    fn a_product_that_fits_is_published_exactly() {
        assert_eq!(
            checked_cardinality(&[4096, 4096]),
            Ok(16_777_216),
            "the count is the mathematical product of the extents"
        );
        assert_eq!(
            checked_cardinality(&[usize::MAX]),
            Ok(usize::MAX),
            "a single extent is its own product"
        );
    }

    #[test]
    fn an_unrepresentable_product_is_refused() {
        assert_eq!(
            checked_cardinality(&[usize::MAX, 2]),
            Err(CardinalityFailure::ExceedsLimit),
            "an overflowing product is refused, never wrapped"
        );
    }

    #[test]
    fn a_zero_limit_refuses_the_scalar_but_admits_the_empty_frame() {
        assert_eq!(
            checked_cardinality_within(&[], 0),
            Err(CardinalityFailure::ExceedsLimit),
            "the scalar has one cell, which a zero limit does not admit"
        );
        assert_eq!(
            checked_cardinality_within(&[0], 0),
            Ok(0),
            "the empty frame has zero cells, which a zero limit admits"
        );
    }

    #[test]
    fn the_limit_admits_equality_and_refuses_the_next_count() {
        assert_eq!(
            checked_cardinality_within(&[2, 3], 6),
            Ok(6),
            "a product equal to the limit fits"
        );
        assert_eq!(
            checked_cardinality_within(&[2, 3], 5),
            Err(CardinalityFailure::ExceedsLimit),
            "a product one above the limit is refused"
        );
    }

    // B01 requires one body to agree at runtime, in `const` and under Verus.
    // The runtime cases above and the Verus root cover the other two; this is
    // the const-evaluation evidence, and it is a compile-time constant rather
    // than a test body so an expression the const evaluator rejects would fail
    // the build rather than a run.
    const CONST_CASES: [(&[usize], Result<usize, CardinalityFailure>); 5] = [
        (&[], Ok(1)),
        (&[0], Ok(0)),
        (&[4096, 4096], Ok(16_777_216)),
        (&[usize::MAX, usize::MAX, 0], Ok(0)),
        (&[usize::MAX, 2], Err(CardinalityFailure::ExceedsLimit)),
    ];

    /// Whether two outcomes publish the same result.
    ///
    /// `Result::eq` is not `const`, so the staging check compares the variants
    /// itself. A refusal carries no payload, so any two refusals agree.
    const fn outcomes_agree(
        actual: Result<usize, CardinalityFailure>,
        expected: Result<usize, CardinalityFailure>,
    ) -> bool {
        match (actual, expected) {
            (Ok(left), Ok(right)) => left == right,
            (Err(_), Err(_)) => true,
            _ => false,
        }
    }

    /// The const evaluation agrees with the expected outcome for every case.
    const CONST_CASES_ARE_STAGED: () = {
        assert!(
            outcomes_agree(checked_cardinality(&[]), Ok(1)),
            "a scalar is one cell in const context"
        );
        assert!(
            outcomes_agree(checked_cardinality(&[0]), Ok(0)),
            "an empty vector is zero cells in const context"
        );
        assert!(
            outcomes_agree(checked_cardinality(&[4096, 4096]), Ok(16_777_216)),
            "a matrix is the product of its extents in const context"
        );
        assert!(
            outcomes_agree(checked_cardinality(&[usize::MAX, usize::MAX, 0]), Ok(0)),
            "a zero extent wins over an overflowing prefix in const context"
        );
        assert!(
            outcomes_agree(
                checked_cardinality(&[usize::MAX, 2]),
                Err(CardinalityFailure::ExceedsLimit)
            ),
            "an unrepresentable product is refused in const context"
        );
    };

    #[test]
    fn the_const_evaluation_agrees_with_the_runtime_one() {
        // Forcing the constant to be evaluated is what makes the assertion at
        // compile time observable from a test that can fail.
        let () = CONST_CASES_ARE_STAGED;
        for (shape, expected) in CONST_CASES {
            assert_eq!(
                checked_cardinality(shape),
                expected,
                "the runtime call must reproduce the const outcome for {shape:?}"
            );
        }
    }

    #[test]
    fn the_outcome_comparison_agrees_only_on_equal_results() {
        assert!(outcomes_agree(Ok(1), Ok(1)), "two equal counts must agree");
        assert!(
            !outcomes_agree(Ok(1), Ok(2)),
            "different counts must disagree"
        );
        assert!(
            outcomes_agree(
                Err(CardinalityFailure::ExceedsLimit),
                Err(CardinalityFailure::ExceedsLimit)
            ),
            "two refusals must agree"
        );
        assert!(
            !outcomes_agree(Ok(1), Err(CardinalityFailure::ExceedsLimit)),
            "a count and a refusal must disagree"
        );
    }
}
