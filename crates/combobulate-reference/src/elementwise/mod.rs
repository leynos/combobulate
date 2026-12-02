//! The reference meaning of SC-12: checked elementwise I64 addition.
//!
//! SC-12 states two facts. Equal-length operands add pointwise, and any position
//! whose sum leaves `[i64::MIN, i64::MAX]` is a failure naming the *least* such
//! position; unequal lengths are a shape disagreement settled before any value
//! is examined.
//!
//! # Algorithmic diversity
//!
//! The kernel this checks takes a different route: it scans with
//! `i64::checked_add` and then writes the sums in a second loop with plain `+`.
//! This module instead widens each pair to `i128`, where every I64 sum is
//! representable, and finds the least failing position with `Iterator::position`
//! before collecting. Neither the scan, the failure predicate, nor the
//! accumulation is shared with the code under test, which is the independence
//! TDD §14 requires rather than a stylistic preference.

/// Why a reference elementwise addition failed.
///
/// The lengths are carried for a shape disagreement because the facade's own
/// failure names them, and the harness compares the two; carrying them here
/// keeps the comparison exact rather than reconstructed from the inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefFailure {
    /// The operand lanes have different lengths.
    Shape {
        /// The left lane's length.
        lhs_len: usize,
        /// The right lane's length.
        rhs_len: usize,
    },
    /// The least position whose sum leaves the I64 range.
    Overflow {
        /// The least overflowing position.
        position: usize,
    },
}

impl RefFailure {
    /// The registered error code naming this failure.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Shape { .. } => "ShapeAgreement",
            Self::Overflow { .. } => "IntegerOverflow",
        }
    }

    /// The position this failure names, when it names one.
    ///
    /// A shape disagreement is settled before any value is examined, so it names
    /// no position; an overflow names the least failing one.
    #[must_use]
    pub const fn position(self) -> Option<usize> {
        match self {
            Self::Shape { .. } => None,
            Self::Overflow { position } => Some(position),
        }
    }
}

/// Adds two I64 lanes elementwise under SC-12.
///
/// The length check comes first, because SC-12 makes it a preparation failure:
/// it is settled before any value is examined, and it is reported as such.
///
/// ```
/// use combobulate_reference::elementwise_add;
///
/// assert_eq!(
///     elementwise_add(&[1, 2, 3], &[10, 20, 30]),
///     Ok(vec![11, 22, 33]),
///     "equal lengths add pointwise"
/// );
/// assert_eq!(
///     elementwise_add(&[i64::MAX], &[1]),
///     Err(combobulate_reference::RefFailure::Overflow { position: 0 }),
///     "the least overflowing position is the one reported"
/// );
/// ```
///
/// # Errors
///
/// Returns [`RefFailure::Shape`] when the lanes differ in length, and
/// [`RefFailure::Overflow`] naming the least position whose sum leaves the I64
/// range. Both are what the facade reports for the same inputs, so the harness
/// compares like with like.
pub fn elementwise_add(lhs: &[i64], rhs: &[i64]) -> Result<Vec<i64>, RefFailure> {
    if lhs.len() != rhs.len() {
        return Err(RefFailure::Shape {
            lhs_len: lhs.len(),
            rhs_len: rhs.len(),
        });
    }
    let overflow = lhs
        .iter()
        .zip(rhs)
        .position(|(&left, &right)| widened_sum(left, right).is_none());
    overflow.map_or_else(
        || {
            Ok(lhs
                .iter()
                .zip(rhs)
                .filter_map(|(&left, &right)| widened_sum(left, right))
                .collect())
        },
        |position| Err(RefFailure::Overflow { position }),
    )
}

/// The pair's sum computed in I128, or `None` when it leaves the I64 range.
///
/// Widening is what makes the range check exact: every two-I64 sum fits in an
/// I128, so the comparison against the I64 bounds cannot itself overflow, which
/// a checked I64 addition would have to guard against separately.
fn widened_sum(left: i64, right: i64) -> Option<i64> {
    let wide = i128::from(left) + i128::from(right);
    i64::try_from(wide).ok()
}

#[cfg(test)]
mod tests;
