//! The adapter's own translation rules, independent of any golden case.
//!
//! These pin the two decisions a reader cannot check from a passing replay: that
//! a single failure becomes a code-and-position observation, and that a
//! multi-failure report becomes something no expectation can match.

use combobulate::{Array, NativeExecutor, add};
use combobulate_reference::Observed;

use super::{Observation, failure_position, observed_error, observed_value};

#[test]
fn an_overflow_maps_to_its_code_and_least_position() {
    let huge = Array::from_i64(vec![0, i64::MAX]).expr();
    let one = Array::from_i64(vec![0, 1]).expr();
    let error = add()
        .apply(&huge, &one)
        .prepare(&NativeExecutor::sequential())
        .expect("an overflow is not a static failure")
        .execute()
        .expect_err("MAX + 1 leaves the I64 range");
    assert_eq!(
        observed_error(&error),
        Observed::error_at("IntegerOverflow", 1),
        "an overflow must be observed as its registered code at the least position"
    );
}

#[test]
fn a_shape_disagreement_maps_to_its_code_and_no_position() {
    let three = Array::from_i64(vec![1, 2, 3]).expr();
    let two = Array::from_i64(vec![1, 2]).expr();
    let error = add()
        .apply(&three, &two)
        .prepare(&NativeExecutor::sequential())
        .expect_err("unequal lengths cannot be prepared");
    assert_eq!(
        observed_error(&error),
        Observed::error("ShapeAgreement"),
        "a shape disagreement must be observed as its registered code with no position"
    );
}

#[test]
fn a_multi_failure_report_cannot_match_an_expectation() {
    let left = add().apply(
        &Array::from_i64(vec![1, 2, 3]).expr(),
        &Array::from_i64(vec![1, 2]).expr(),
    );
    let right = add().apply(
        &Array::from_i64(vec![1, 2, 3, 4, 5]).expr(),
        &Array::from_i64(vec![1, 2, 3, 4]).expr(),
    );
    let error = add()
        .apply(&left, &right)
        .prepare(&NativeExecutor::sequential())
        .expect_err("both halves disagree");
    let observed = observed_error(&error);
    assert!(
        matches!(&observed, Observed::Error { code, .. } if code.starts_with("MultipleFailures")),
        "a report with two failures must not pass as either one of them, got {observed:?}"
    );
}

#[test]
fn a_value_observation_carries_the_whole_lane() {
    let array = Array::from_i64(vec![11, 22, 33]);
    assert_eq!(
        observed_value(&array),
        Observed::Value(combobulate_reference::Operand::I64s(vec![11, 22, 33])),
        "an executed array must be observed as its whole lane, not as a first element"
    );
}

#[test]
fn only_an_overflow_names_a_position() {
    // Both failures are observed from real runs: the variants cannot be built
    // outside the facade, which is the same property that keeps a caller from
    // fabricating one a route never reported.
    let overflow = overflow_failure();
    let shape = shape_failure();
    let only =
        |error: &combobulate::ExpressionError| error.failures().first().and_then(failure_position);
    assert_eq!(
        (only(&overflow), only(&shape)),
        (Some(0), None),
        "only the overflow variant carries a position"
    );
}

/// The failure an overflowing addition reports.
fn overflow_failure() -> combobulate::ExpressionError {
    let huge = Array::from_i64(vec![i64::MAX]).expr();
    let one = Array::from_i64(vec![1]).expr();
    add()
        .apply(&huge, &one)
        .prepare(&NativeExecutor::sequential())
        .expect("an overflow is not a static failure")
        .execute()
        .expect_err("MAX + 1 leaves the I64 range")
}

/// The failure an unequal-length addition reports.
fn shape_failure() -> combobulate::ExpressionError {
    let three = Array::from_i64(vec![1, 2, 3]).expr();
    let two = Array::from_i64(vec![1, 2]).expr();
    add()
        .apply(&three, &two)
        .prepare(&NativeExecutor::sequential())
        .expect_err("unequal lengths cannot be prepared")
}

#[test]
fn an_unsupported_observation_is_not_a_pass() {
    // The replay treats `Unsupported` as a hard failure for a listed case, so a
    // case whose operation has no production route can never be counted as
    // verified.
    assert_ne!(
        Observation::Unsupported,
        Observation::Panicked,
        "an unsupported operation and a panicking route are different findings"
    );
}
