//! Checked cardinality of a shape, bounded by the language's I64 count.
//!
//! The kernel computes the exact product of the extents; this facade function
//! applies the language's count bound (I64, language reference V034) and maps
//! a refusal to the public failure. It is a `const fn`, so a consumer can ask
//! for a shape's cardinality in a constant and the same body answers at run
//! time (technical design §18.1).
//!
//! A shape is a slice of non-negative extents. Rank zero (`[]`) is a scalar
//! with one cell, and `[0]` is an empty vector with none. A zero extent wins
//! over an overflowing prefix, so an empty frame is never reported as
//! unrepresentable. The function is a query on a shape, not a
//! `PreparedPlan` operation: it gains no `KernelId` or `Route`, and it opens no
//! product of its own — the kernel's `checked_cardinality_within` is the only
//! place extents are multiplied.

use combobulate_kernel::cardinality::{CardinalityFailure, checked_cardinality_within};

use crate::error::Failure;

/// The number of cells in a frame of shape `extents`, bounded by I64.
///
/// The count is the mathematical product of the extents. It is refused when
/// the product exceeds `i64::MAX`, even on a machine whose `usize` could hold
/// it, because the language's count is an I64 (language reference V034) and
/// the reference oracle refuses the same shapes.
///
/// # Errors
///
/// Returns [`Failure::CountTooLarge`] naming the shape's rank when the product
/// exceeds the I64 count bound or does not fit `usize`.
///
/// # Examples
///
/// ```
/// use combobulate::{Failure, cardinality};
///
/// const CELLS: Result<usize, Failure> = cardinality(&[4096, 4096]);
///
/// assert_eq!(CELLS, Ok(16_777_216), "the const evaluation agrees");
/// assert_eq!(cardinality(&[]), Ok(1), "a scalar has one cell");
/// assert_eq!(cardinality(&[0]), Ok(0), "an empty vector has no cells");
/// assert_eq!(
///     cardinality(&[usize::MAX, usize::MAX, 0]),
///     Ok(0),
///     "a zero extent wins over an overflowing prefix"
/// );
/// let failure = cardinality(&[usize::MAX, 2]).expect_err("the count exceeds I64");
/// assert_eq!(
///     failure.code(),
///     "CountTooLarge",
///     "the refusal must carry the registered CountTooLarge code"
/// );
/// match failure {
///     Failure::CountTooLarge { rank, .. } => {
///         assert_eq!(rank, 2, "the refusal names the shape's rank");
///     }
///     _ => panic!("an unrepresentable count must be CountTooLarge"),
/// }
/// ```
pub const fn cardinality(extents: &[usize]) -> Result<usize, Failure> {
    match checked_cardinality_within(extents, COUNT_LIMIT) {
        Ok(count) => Ok(count),
        Err(CardinalityFailure::ExceedsLimit) => Err(Failure::CountTooLarge {
            rank: extents.len(),
        }),
    }
}

/// The inclusive I64 count bound on a 64-bit target.
///
/// `i64::MAX` is `usize::MAX >> 1` there. The bound is selected by the target
/// width rather than by a run-time test, so a 64-bit build compiles only the
/// arm it can take and the untaken arm cannot appear as uncovered code.
#[cfg(target_pointer_width = "64")]
const COUNT_LIMIT: usize = usize::MAX >> 1;

/// The inclusive I64 count bound on a narrower target.
///
/// `i64::MAX` does not fit `usize` there, so the machine count is the smaller
/// bound. Verus admits only 32- and 64-bit `usize` widths (A2 of the 1.2.4
/// `ExecPlan`), so these are the two cases; no truncating cast is involved.
#[cfg(not(target_pointer_width = "64"))]
const COUNT_LIMIT: usize = usize::MAX;
