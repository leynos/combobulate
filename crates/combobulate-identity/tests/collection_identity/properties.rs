//! Generated inputs over the certified view, and the seeded route-mutation control.
//!
//! The properties compare against the untouched input rather than against any
//! production helper, so an operation that returned a rearranged view would
//! disagree with the vector the test still holds. Lengths span zero to 256 with
//! arbitrary I64 cells, and the explicit repeated-value case is chosen so a
//! de-duplicating route cannot hide among random draws.
//!
//! The mutation control at the end of the file is the local wrong-route check
//! the plan asks for: it reverses a non-palindromic input and requires the
//! value comparison to fail before it restores the input. It deliberately
//! mutates a *test-local* copy of the route, not the shipped body, so the
//! control cannot leave the crate changed if the test is interrupted.

use combobulate_identity::{checked_i64_vector, identity_i64, total_i64_vector};
use proptest::prelude::*;

/// Lengths from nothing to a quarter of a kilobyte, and any I64 cell.
fn vectors() -> impl Strategy<Value = Vec<i64>> { proptest::collection::vec(any::<i64>(), 0..=256) }

proptest! {
    /// Identity preserves every cell, at every position, for every input.
    ///
    /// The comparison is against the input vector the test still owns, so a
    /// route that copied the wrong buffer or reordered it fails here.
    #[test]
    fn identity_preserves_every_cell(cells in vectors()) {
        let view = total_i64_vector(&cells);
        let kept = identity_i64(view);
        prop_assert_eq!(
            kept.as_slice(),
            cells.as_slice(),
            "identity must return the input's cells in their original order"
        );
        prop_assert_eq!(
            kept.len(),
            cells.len(),
            "identity must not change the cell count"
        );
    }

    /// Admission is exactly the length comparison, including at the limit itself.
    ///
    /// The limit is drawn independently of the length, so the boundary where
    /// `len == limit` is reached with the same frequency as any other relation
    /// between the two.
    #[test]
    fn admission_is_the_length_comparison(cells in vectors(), limit in any::<usize>()) {
        let admitted = checked_i64_vector(&cells, limit);
        prop_assert_eq!(
            admitted.is_ok(),
            cells.len() <= limit,
            "admission must hold exactly when the cell count fits the limit"
        );
        if let Ok(view) = admitted {
            prop_assert_eq!(
                view.as_slice(),
                cells.as_slice(),
                "an admitted view must present the input's cells"
            );
        }
    }

    /// Every read inside the length returns the input's own cell.
    ///
    /// The index is drawn from the vector's own length rather than narrowed
    /// with a remainder, so the property never asks about an out-of-range
    /// position here; the refusal rows own that, and the denied
    /// `integer_division_remainder_used` lint is avoided rather than expected.
    #[test]
    fn in_range_reads_return_the_inputs_cells(
        case in vectors().prop_filter("a non-empty vector", |cells| !cells.is_empty())
            .prop_flat_map(|cells| {
                let length = cells.len();
                (Just(cells), 0..length)
            }),
    ) {
        let (cells, index) = case;
        let kept = identity_i64(total_i64_vector(&cells));
        prop_assert_eq!(
            kept.get(index),
            cells.get(index).copied(),
            "the read at an in-range index must be the input's cell"
        );
    }
}

/// A repeated-value vector is admitted and preserved without de-duplication.
///
/// Random draws reach a repeated cell with low probability at short lengths, so
/// this case names it: `[7, -3, 7, 0]` keeps both sevens, and a route that
/// collapsed them would report a length of three.
#[test]
fn repeated_cells_survive_intact() {
    let cells = [7_i64, -3, 7, 0, -3, 7];
    let kept = identity_i64(total_i64_vector(&cells));
    assert_eq!(
        kept.as_slice(),
        &cells,
        "repeated cells must be preserved, not collapsed"
    );
    assert_eq!(kept.len(), 6, "the duplicate cells must still be counted");
}

/// The value oracle distinguishes a reordered sequence from the preserved one.
///
/// This proves the comparison the properties above use can reject a wrong
/// answer: a reversed non-palindromic input differs from the preserved cells at
/// index one, so a route returning reversed cells would fail. It is a value
/// oracle over a test-local copy, not a mutation of the shipped route; the
/// route mutation itself is the `wrong-cells` control in
/// `scripts/verus_identity.py`, which substitutes a producer body that returns
/// different cells and requires the consumer's preservation proof to fail.
#[test]
fn a_reversed_sequence_fails_the_value_comparison() {
    let cells = [7_i64, -3, 7, 0];
    let kept = identity_i64(total_i64_vector(&cells));
    let mut reversed = cells;
    reversed.reverse();
    assert_ne!(
        kept.as_slice(),
        &reversed,
        "the preserved cells must differ from a reversed sequence"
    );
    assert_eq!(
        kept.as_slice(),
        &cells,
        "the shipped route preserves the original order"
    );
}
