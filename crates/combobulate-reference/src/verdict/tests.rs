//! Judging and rendering, over every pair the vocabulary distinguishes.
//!
//! These are plain `#[test]` functions because the crate declares no
//! dependency, so no test framework is available to it (OIB-1). Each case
//! names the judgement it requires, so a verdict that stopped distinguishing
//! two reasons fails here rather than in a replay row that only says
//! "disagreed".

use super::{Judgement, Verdict};
use crate::{
    case::{Case, Operation},
    observed::Observed,
    scalar::{Operand, Scalar},
};

/// The verdict for one operand lane, evaluated under SC-12.
///
/// Both cases this module needs are an elementwise addition, so one builder
/// takes the lane and the identifier rather than two functions repeating the
/// same construction.
fn verdict_for(id: &str, lhs: Vec<i64>, rhs: Vec<i64>) -> Verdict {
    crate::evaluate(&Case::new(
        id.to_owned(),
        "SC-12".to_owned(),
        Operation::ElementwiseAdd { lhs, rhs },
    ))
}

/// A case whose contract requires a lane of sums.
fn value_case() -> Verdict { verdict_for("GEN-value", vec![1], vec![2]) }

/// A case whose contract requires an overflow at position 0.
fn error_case() -> Verdict { verdict_for("GEN-error", vec![i64::MAX], vec![1]) }

#[test]
fn a_value_expectation_rejects_a_reported_failure() {
    let judged = value_case().judge(&Observed::error_at("IntegerOverflow", 3));
    assert_eq!(
        judged,
        Judgement::ErrorWhereValueExpected {
            expected: Operand::I64s(vec![3]),
            code: "IntegerOverflow".to_owned(),
            position: Some(3),
        },
        "a value expectation must report the failure it met instead of a value"
    );
}

#[test]
fn an_error_expectation_rejects_a_reported_value() {
    let judged = error_case().judge(&Observed::Value(Operand::I64s(vec![0])));
    assert_eq!(
        judged,
        Judgement::ValueWhereErrorExpected {
            expected_code: "IntegerOverflow".to_owned(),
            expected_position: Some(0),
            actual: Operand::I64s(vec![0]),
        },
        "an error expectation must report the value it met instead of a failure"
    );
}

#[test]
fn two_failures_differing_in_position_do_not_agree() {
    let judged = error_case().judge(&Observed::error_at("IntegerOverflow", 1));
    assert_eq!(
        judged,
        Judgement::ErrorMismatch {
            expected_code: "IntegerOverflow".to_owned(),
            expected_position: Some(0),
            actual_code: "IntegerOverflow".to_owned(),
            actual_position: Some(1),
        },
        "the same code at a different position is a different failure"
    );
}

#[test]
fn two_failures_differing_in_code_do_not_agree() {
    let judged = error_case().judge(&Observed::error_at("ShapeAgreement", 0));
    assert!(
        matches!(
            judged,
            Judgement::ErrorMismatch { ref actual_code, .. } if actual_code == "ShapeAgreement"
        ),
        "the actual code must be reported unchanged, got {judged:?}"
    );
}

#[test]
fn a_failure_without_a_position_does_not_agree_with_one_that_has_it() {
    let judged = error_case().judge(&Observed::error("IntegerOverflow"));
    assert!(
        matches!(
            judged,
            Judgement::ErrorMismatch {
                expected_position: Some(0),
                actual_position: None,
                ..
            }
        ),
        "an absent position is not the expected position, got {judged:?}"
    );
}

#[test]
fn a_panic_is_never_an_agreement() {
    assert_eq!(
        value_case().judge(&Observed::Panicked),
        Judgement::Panicked,
        "a panic carries no code a caller could match, even when a failure was required"
    );
    assert!(
        !Judgement::Panicked.is_agreement(),
        "a panic must never count as a passing judgement"
    );
}

#[test]
fn every_judgement_renders_its_reason() {
    let cases = [
        (Judgement::Agrees, "agrees"),
        (
            Judgement::ValueMismatch {
                expected: Operand::I64s(vec![1]),
                actual: Operand::I64s(vec![2]),
            },
            "ValueMismatch: expected [1], got [2]",
        ),
        (
            Judgement::ErrorWhereValueExpected {
                expected: Operand::Scalar(Scalar::Null),
                code: "Overflow".to_owned(),
                position: None,
            },
            "ErrorWhereValueExpected: expected null, got Overflow",
        ),
        (
            Judgement::ErrorWhereValueExpected {
                expected: Operand::Scalar(Scalar::Bool(true)),
                code: "Overflow".to_owned(),
                position: Some(2),
            },
            "ErrorWhereValueExpected: expected Bool(true), got Overflow at 2",
        ),
        (
            Judgement::ValueWhereErrorExpected {
                expected_code: "IntegerOverflow".to_owned(),
                expected_position: None,
                actual: Operand::Scalar(Scalar::F64(0x8000_0000_0000_0000)),
            },
            "ValueWhereErrorExpected: expected IntegerOverflow, got F64(0x8000000000000000)",
        ),
        (
            Judgement::ErrorMismatch {
                expected_code: "A".to_owned(),
                expected_position: Some(1),
                actual_code: "B".to_owned(),
                actual_position: None,
            },
            "ErrorMismatch: expected A at 1, got B",
        ),
        (Judgement::Panicked, "Panicked"),
        (
            Judgement::RouteMismatch {
                declared: "d".to_owned(),
                reported: "r".to_owned(),
            },
            "RouteMismatch: declared d, reported r",
        ),
    ];
    for (judgement, expected) in cases {
        assert_eq!(
            judgement.to_string(),
            expected,
            "the rendered judgement must state its reason"
        );
    }
}

#[test]
fn only_an_agreement_is_an_agreement() {
    assert!(
        Judgement::Agrees.is_agreement(),
        "an agreement is the one passing judgement"
    );
    assert!(
        !Judgement::Panicked.is_agreement(),
        "a panic is not an agreement even when a failure was required"
    );
}
