//! SC-08's cell cardinality and SC-09's atomic commit.
//!
//! SC-08 says a typed cell is one logical element, so a frame's cardinality is
//! the product of its shape rather than of any component's extent; an axis is
//! checked against the frame's rank only. EX69 is the witness: a `[2, 3]` frame
//! holding `DVec3` cells has cardinality `6`, not `18`.
//!
//! SC-09 says a commit writes all of its output or none of it. EX70 fails before
//! the write and leaves the destination unchanged; EX71 succeeds and the
//! destination becomes the output. There is no partial state between them.

use crate::{
    failure::{ContractResult, failed},
    scalar::{Operand, Scalar},
};

/// Evaluates a frame's axis query, returning its cardinality.
///
/// The axis is checked against the frame's rank — the number of extents — and
/// never against a cell's own dimensions, which is the reading SC-08 rejects.
/// A negative axis is out of range rather than counted from the end, because the
/// contract admits only a non-negative axis below the rank.
pub(crate) fn batch_axis(shape: &[usize], axis: i64) -> ContractResult {
    let rank = i64::try_from(shape.len()).unwrap_or(i64::MAX);
    if axis < 0 || axis >= rank {
        return failed("AxisOutOfRange");
    }
    // A zero extent makes the product zero whatever the other extents are, so
    // the zero is decided before any multiplication. Folding in order would
    // overflow on `[usize::MAX, 2, 0]` and report `CountTooLarge` for a frame
    // whose cardinality is plainly zero.
    let cardinality = if shape.contains(&0) {
        Some(0_usize)
    } else {
        shape
            .iter()
            .try_fold(1_usize, |product, extent| product.checked_mul(*extent))
    };
    match cardinality.map(i64::try_from) {
        Some(Ok(value)) => Ok(Operand::Scalar(Scalar::I64(value))),
        // A frame whose extents overflow an I64 has no representable
        // cardinality. No golden case reaches it; reporting the contract's
        // count bound keeps the function total rather than wrapping silently.
        _ => failed("CountTooLarge"),
    }
}

/// Evaluates an all-or-nothing commit, returning the destination afterwards.
///
/// A failure before the commit leaves the destination exactly as it was, and a
/// success replaces it wholesale. The output is never partially copied, which is
/// why the failing path returns the destination rather than a prefix of the
/// output.
pub(crate) fn atomic_commit(
    destination: &[i64],
    output: &[i64],
    fail_at: Option<usize>,
) -> Operand {
    match fail_at {
        None => Operand::I64s(output.to_vec()),
        Some(_) => Operand::I64s(destination.to_vec()),
    }
}

#[cfg(test)]
mod tests {
    //! The structural branches the golden cases do not reach.
    //!
    //! SC-08's cardinality is the product of the frame's extents, so a frame
    //! whose product leaves the I64 range has no representable answer.

    use super::{atomic_commit, batch_axis};
    use crate::scalar::{Operand, Scalar};

    #[test]
    fn a_frame_whose_cardinality_overflows_is_refused() {
        assert_eq!(
            batch_axis(&[usize::MAX, 2], 0)
                .expect_err("the product has no representable cardinality")
                .code,
            "CountTooLarge",
            "the overflowing product has no representable cardinality"
        );
    }

    #[test]
    fn a_zero_extent_counts_zero_wherever_it_sits() {
        // The overflow in the other extents must not be reached: the frame's
        // cardinality is zero in both orders.
        for shape in [[usize::MAX, 2, 0], [0, usize::MAX, 2]] {
            assert_eq!(
                batch_axis(&shape, 0).expect("a zero extent makes the product zero"),
                Operand::Scalar(Scalar::I64(0)),
                "the extent order must not change a zero-cardinality frame"
            );
        }
    }

    #[test]
    fn a_rank_one_frame_counts_its_own_extent() {
        assert_eq!(
            batch_axis(&[4], 0).expect("one axis over one extent is in range"),
            Operand::Scalar(Scalar::I64(4)),
            "one axis over one extent is that extent"
        );
    }

    #[test]
    fn a_successful_commit_replaces_the_whole_destination() {
        assert_eq!(
            atomic_commit(&[1, 2, 3], &[7, 8], None),
            Operand::I64s(vec![7, 8]),
            "a successful commit publishes the output, not the destination"
        );
    }
}
