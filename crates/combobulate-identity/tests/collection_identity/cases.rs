//! Handwritten rows over the certified view, with independent expectations.
//!
//! Each expected slice is written out here rather than taken from the input, so
//! a route that returns a different order, a different multiplicity or a
//! different cell fails rather than agreeing with itself. The four-cell row
//! `[7, -3, 7, 0]` is the discriminating case: it is not palindromic, it has a
//! duplicate, and its second cell differs from its first and its third, so
//! reversal, sorting, de-duplication and reading the first cell twice are all
//! rejected.

use std::error::Error;

use combobulate_identity::{VectorLimit, checked_i64_vector, identity_i64, total_i64_vector};
use pretty_assertions::assert_eq;
use rstest::rstest;

/// The four-cell witness whose every wrong route changes the second cell.
const FOUR_CELLS: [i64; 4] = [7, -3, 7, 0];

/// The cell at index one of [`FOUR_CELLS`].
const FOUR_CELLS_SECOND: i64 = -3;

/// Admission agrees with the cell count, and the admitted view reports it.
///
/// The expected length is the literal the row states, not `values.len()`, so a
/// view that reported a different count than the row intends would fail.
#[rstest]
#[case::empty(&[], 0)]
#[case::singleton(&[42], 1)]
#[case::four_cells(&FOUR_CELLS, 4)]
#[case::extrema(&[i64::MIN], 1)]
fn checks_admission_against_the_cell_count(#[case] cells: &[i64], #[case] expected_len: usize) {
    let view = checked_i64_vector(cells, expected_len).expect("the row's own length admits it");
    assert_eq!(
        view.len(),
        expected_len,
        "the admitted view must report the row's cell count"
    );
    assert_eq!(
        view.is_empty(),
        expected_len == 0,
        "the empty row must report itself empty and no other"
    );
    assert_eq!(
        view.as_slice(),
        cells,
        "the view must present the row's cells unchanged"
    );
}

/// Identity returns an equal view whose cells are the operand's, in order.
///
/// The two-cell and four-cell rows carry distinct values at every position, and
/// the expected slices are the literals written beside them, so an operation
/// that shuffled or duplicated cells would disagree.
#[rstest]
#[case::empty(&[], &[])]
#[case::singleton(&[42], &[42])]
#[case::four_cells(&FOUR_CELLS, &[7, -3, 7, 0])]
#[case::extrema(&[i64::MIN, i64::MAX], &[i64::MIN, i64::MAX])]
fn identity_keeps_the_cells_in_order(#[case] cells: &[i64], #[case] expected: &[i64]) {
    let view = total_i64_vector(cells);
    let kept = identity_i64(view);
    assert_eq!(
        kept.as_slice(),
        expected,
        "identity must return the operand's cells, in order"
    );
    assert_eq!(
        kept.len(),
        expected.len(),
        "identity must not change the cell count"
    );
}

/// The four-cell witness distinguishes the operation from its look-alikes.
///
/// Reversal, sorting, de-duplication and "read the first cell twice" each
/// produce a slice that differs from the expected one at index one, so this row
/// is the one that would expose such a route. The assertion names the position
/// it read so a failure points at the read as well as the value.
#[test]
fn the_four_cell_witness_rejects_every_look_alike_route() {
    let kept = identity_i64(total_i64_vector(&FOUR_CELLS));
    let expected = [7_i64, -3, 7, 0];
    assert_eq!(
        kept.as_slice(),
        &expected,
        "the four-cell row must come back exactly as supplied"
    );
    let second = kept.get(1);
    assert_eq!(
        second,
        Some(FOUR_CELLS_SECOND),
        "index one must be the row's own second cell, not a neighbour's"
    );
    assert_ne!(
        second,
        kept.get(0),
        "index one must differ from index zero, or a first-cell read would pass"
    );
    assert_ne!(
        second,
        kept.get(2),
        "index one must differ from index two, or a shifted read would pass"
    );
}

/// Every in-range read returns the row's cell, and one past the end is absent.
#[test]
fn reads_follow_the_row_and_stop_at_its_end() {
    let view = total_i64_vector(&FOUR_CELLS);
    for (index, expected) in [7_i64, -3, 7, 0].into_iter().enumerate() {
        assert_eq!(
            view.get(index),
            Some(expected),
            "index {index} must read the row's own cell"
        );
    }
    assert_eq!(
        view.get(4),
        None,
        "a read one past the end must be absent, not a wrapped or default cell"
    );
    assert_eq!(
        view.get(usize::MAX),
        None,
        "a read far past the end must be absent rather than panic"
    );
}

/// A non-empty input keeps the caller's buffer: the view shares, it does not copy.
///
/// This is the V032 handle-sharing promise made observable. Comparing the slice
/// addresses while both are live is the observation: a deep copy would present a
/// different address, and an empty input is skipped because two empty slices may
/// legitimately share one address.
#[test]
fn identity_shares_a_non_empty_input_buffer() {
    let cells = FOUR_CELLS;
    let original = cells.as_ptr();
    let kept = identity_i64(total_i64_vector(&cells));
    assert_eq!(
        kept.as_slice().as_ptr(),
        original,
        "identity must share the input handle rather than copy its cells (V032)"
    );
}

/// A request for more cells than the limit admits is refused, with nothing published.
///
/// The rows pair a length with a limit one below it, so each is the tightest
/// refusal. `[42]` at limit zero and the four-cell row at three are the plan's
/// named witnesses; the empty row at zero is the boundary that must still
/// succeed, which the admission rows above already cover.
#[rstest]
#[case::singleton_below_zero(&[42], 0)]
#[case::four_cells_below_three(&FOUR_CELLS, 3)]
fn a_request_longer_than_its_limit_is_refused(#[case] cells: &[i64], #[case] limit: usize) {
    let refused = checked_i64_vector(cells, limit);
    // The view deliberately has no `PartialEq`: two views holding equal cells
    // are not the same handle, and V032's promise is about sharing, not about
    // structural equality. Comparing the result's error side is therefore the
    // comparison that says what this row means, and it also establishes that no
    // view was published.
    assert!(
        refused.is_err(),
        "a row longer than its limit must publish no view"
    );
    assert_eq!(
        refused.err(),
        Some(VectorLimit::ExceedsLimit),
        "the refusal must carry its own variant, not merely some error"
    );
}

/// Admitting a vector and propagating its refusal through `?`.
fn admit_or_propagate(cells: &[i64], limit: usize) -> Result<usize, Box<dyn Error>> {
    let view = checked_i64_vector(cells, limit)?;
    Ok(view.len())
}

/// The refusal behaves as a standard error for ordinary callers.
///
/// Callers can format it with `Display`, propagate it with `?` when their error
/// type implements `From<VectorLimit>`, and box it as `dyn Error` without a
/// local conversion or a new dependency.
#[test]
fn vector_limit_formats_and_propagates_as_a_standard_error() {
    let refused =
        checked_i64_vector(&FOUR_CELLS, 3).expect_err("four cells exceed a limit of three");
    assert_eq!(
        refused.to_string(),
        "the vector is longer than its limit",
        "Display must state the single refusal plainly"
    );
    let boxed: Box<dyn Error> = Box::new(refused);
    assert_eq!(
        boxed.to_string(),
        "the vector is longer than its limit",
        "the refusal must be usable through the standard Error object"
    );
    let propagated =
        admit_or_propagate(&FOUR_CELLS, 3).expect_err("four cells exceed a limit of three");
    assert_eq!(
        propagated.to_string(),
        "the vector is longer than its limit",
        "the `?` operator must convert the refusal to a boxed standard error"
    );
}
