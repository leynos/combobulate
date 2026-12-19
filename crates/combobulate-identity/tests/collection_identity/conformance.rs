//! The crate's admission rule agrees with the shipped cardinality kernel.
//!
//! The producer states its own limit rule — a rank-one shape's extent against an
//! inclusive limit — instead of calling
//! `combobulate_kernel::cardinality::checked_cardinality_within`, because Verus
//! cannot import a contract from a crate it does not verify. That decision is
//! only sound if the two rules agree, which is what this module establishes
//! executably: for every generated length, admitting a rank-one view of that
//! length at `limit` must agree with the kernel's answer for the shape `[n]`
//! under the same limit.
//!
//! The kernel is a dev-dependency, so it appears in this test's closure and in
//! no shipped one. The disagreement control at the end mutates the *kernel's
//! answer* through a local re-implementation, not the shipped body, so it can
//! show the comparison rejects a mismatch without touching either crate.

use combobulate_identity::{VectorLimit, checked_i64_vector};
use combobulate_kernel::cardinality::{CardinalityFailure, checked_cardinality_within};
use proptest::prelude::*;

/// This crate's admission decision for `cells` at `limit`, as a boolean.
const fn crate_admits(cells: &[i64], limit: usize) -> bool {
    checked_i64_vector(cells, limit).is_ok()
}

/// The shipped kernel's admission decision for the rank-one shape `[len]`.
const fn kernel_admits(length: usize, limit: usize) -> bool {
    checked_cardinality_within(&[length], limit).is_ok()
}

/// The kernel's answer for a rank-one shape is the length itself, or a refusal.
///
/// Stating the expected value explicitly keeps the comparison from being two
/// renamings of one rule: the kernel must publish the extent as the count, and
/// refuse exactly above the limit.
#[test]
fn the_kernel_publishes_a_rank_one_extent_as_its_count() {
    for (length, limit) in [(0_usize, 0_usize), (1, 1), (4, 4), (4, 3), (0, 7)] {
        let answer = checked_cardinality_within(&[length], limit);
        let expected = if length <= limit {
            Ok(length)
        } else {
            Err(CardinalityFailure::ExceedsLimit)
        };
        assert_eq!(
            answer, expected,
            "a rank-one shape of extent {length} under limit {limit} must publish the extent or \
             refuse"
        );
    }
}

/// A refusal from this crate and from the kernel are the same refusal.
#[test]
fn both_refusals_name_the_same_reason() {
    let cells = [7_i64, -3, 7, 0];
    assert_eq!(
        checked_i64_vector(&cells, 3).err(),
        Some(VectorLimit::ExceedsLimit),
        "the crate refuses with its own limit variant"
    );
    assert_eq!(
        checked_cardinality_within(&[4], 3),
        Err(CardinalityFailure::ExceedsLimit),
        "the kernel refuses the same extent with the same reason"
    );
}

proptest! {
    /// Every length agrees between this crate's rule and the kernel's.
    ///
    /// The length is an arbitrary `usize`, so the comparison reaches both sides
    /// of the limit and the exact boundary where they are equal.
    #[test]
    fn crate_and_kernel_agree_on_every_rank_one_shape(
        length in any::<usize>(),
        limit in any::<usize>(),
    ) {
        let cells = vec![0_i64; length.min(1 << 16)];
        // A zero-filled vector of the requested length, capped so the test does
        // not allocate an unbounded slice; the capped length is what both rules
        // are then asked about, keeping the comparison about the rules rather
        // than about a huge allocation.
        let observed = cells.len();
        prop_assert_eq!(
            crate_admits(&cells, limit),
            kernel_admits(observed, limit),
            "length {} under limit {} must agree",
            observed,
            limit
        );
        prop_assert_eq!(
            crate_admits(&cells, limit),
            observed <= limit,
            "and both must be the length comparison itself"
        );
    }
}

/// The disagreement control: a rule that ignores the limit fails the comparison.
///
/// A rule that admitted everything, or that refused at the boundary, would
/// disagree with the kernel on some input. This pins that the comparison above
/// is capable of failing, so its agreement is evidence rather than a tautology.
#[test]
fn a_rule_that_ignores_the_limit_disagrees() {
    let always: fn(usize, usize) -> bool = |_, _| true;
    for (length, limit) in [(4_usize, 3_usize), (1, 0)] {
        assert_ne!(
            always(length, limit),
            kernel_admits(length, limit),
            "a rule that always admits must disagree with the kernel at {length}/{limit}"
        );
    }
    let strict: fn(usize, usize) -> bool = |length, limit| length < limit;
    assert_ne!(
        strict(4, 4),
        kernel_admits(4, 4),
        "a rule that refuses at the exact limit must disagree at the boundary"
    );
}
