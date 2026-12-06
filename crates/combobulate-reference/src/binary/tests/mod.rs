//! The binary operations, against the rows that separate right from wrong.
//!
//! Each row names the plausible incorrect implementation it rejects: a checked
//! addition that wraps, a division that floors instead of truncating, a minimum
//! that returns the wrong signed zero, or a Kleene connective that lets a null
//! defeat the absorbing value.

use super::evaluate;
use crate::{
    failure::ContractFailure,
    numeric::bits_of,
    scalar::{BinaryOp, Operand, Scalar},
};

/// The operand a successful evaluation produced.
fn value(op: BinaryOp, lhs: Scalar, rhs: Scalar) -> Operand {
    evaluate(op, lhs, rhs).expect("the row must succeed")
}

/// The failure an evaluation reported.
fn failure(op: BinaryOp, lhs: Scalar, rhs: Scalar) -> ContractFailure {
    evaluate(op, lhs, rhs).expect_err("the row must fail")
}

/// A null scalar.
pub(super) const NULL: Scalar = Scalar::Null;

#[test]
fn checked_addition_reports_an_overflow_without_wrapping() {
    assert_eq!(
        value(BinaryOp::Add, Scalar::I64(2), Scalar::I64(3)),
        Operand::Scalar(Scalar::I64(5)),
        "matching integers add without wrapping"
    );
    assert_eq!(
        failure(BinaryOp::Add, Scalar::I64(i64::MAX), Scalar::I64(1)),
        ContractFailure::code("IntegerOverflow"),
        "a wrapping addition would answer i64::MIN instead of failing"
    );
    assert_eq!(
        failure(BinaryOp::Mul, Scalar::I64(i64::MIN), Scalar::I64(-1)),
        ContractFailure::code("IntegerOverflow"),
        "the multiplication leaves the I64 range"
    );
}

#[test]
fn a_null_operand_propagates_as_null() {
    for op in [BinaryOp::Add, BinaryOp::Sub, BinaryOp::Mul, BinaryOp::Div] {
        assert_eq!(
            value(op, NULL, Scalar::I64(1)),
            Operand::Scalar(Scalar::Null),
            "{op:?} must propagate a null rather than treating it as zero"
        );
    }
}

#[test]
fn mixed_arithmetic_dtypes_are_a_dtype_mismatch() {
    assert_eq!(
        failure(BinaryOp::Add, Scalar::I64(1), Scalar::F64(bits_of(2.0))),
        ContractFailure::code("DtypeMismatch"),
        "SC-04 requires an explicit cast before mixed arithmetic"
    );
}

#[test]
fn integer_division_truncates_towards_zero() {
    assert_eq!(
        value(BinaryOp::Idiv, Scalar::I64(-7), Scalar::I64(2)),
        Operand::Scalar(Scalar::I64(-3)),
        "floor division would answer -4"
    );
    assert_eq!(
        value(BinaryOp::Rem, Scalar::I64(-7), Scalar::I64(2)),
        Operand::Scalar(Scalar::I64(-1)),
        "the remainder takes the dividend's sign"
    );
}

#[test]
fn the_two_integer_division_failures_stay_distinguishable() {
    assert_eq!(
        failure(BinaryOp::Idiv, Scalar::I64(1), Scalar::I64(0)),
        ContractFailure::code("DivisionByZero"),
        "a zero divisor is not reported as an overflow"
    );
    assert_eq!(
        failure(BinaryOp::Idiv, Scalar::I64(i64::MIN), Scalar::I64(-1)),
        ContractFailure::code("IntegerOverflow"),
        "i64::MIN / -1 leaves the range rather than dividing by zero"
    );
}

#[test]
fn true_division_converts_and_never_errors_on_a_zero_divisor() {
    assert_eq!(
        value(BinaryOp::Div, Scalar::I64(5), Scalar::I64(2)),
        Operand::Scalar(Scalar::F64(bits_of(2.5))),
        "true division converts both operands to F64"
    );
    assert_eq!(
        value(BinaryOp::Div, Scalar::I64(1), Scalar::I64(0)),
        Operand::Scalar(Scalar::F64(bits_of(f64::INFINITY))),
        "SC-05 makes a zero divisor an infinity, not an error"
    );
    assert_eq!(
        value(BinaryOp::Div, Scalar::I64(-7), Scalar::I64(2)),
        Operand::Scalar(Scalar::F64(bits_of(-3.5))),
        "the quotient keeps the dividend's sign"
    );
}

#[test]
fn kleene_logic_lets_the_absorbing_value_beat_unknown() {
    assert_eq!(
        value(BinaryOp::And, Scalar::Bool(false), NULL),
        Operand::Scalar(Scalar::Bool(false)),
        "false and unknown is false"
    );
    assert_eq!(
        value(BinaryOp::And, Scalar::Bool(true), NULL),
        Operand::Scalar(Scalar::Null),
        "true and unknown is unknown"
    );
    assert_eq!(
        value(BinaryOp::Or, Scalar::Bool(true), NULL),
        Operand::Scalar(Scalar::Bool(true)),
        "true or unknown is true"
    );
    assert_eq!(
        value(BinaryOp::Or, Scalar::Bool(false), NULL),
        Operand::Scalar(Scalar::Null),
        "a null propagates through a boolean connective"
    );
    assert_eq!(
        value(BinaryOp::Xor, Scalar::Bool(true), NULL),
        Operand::Scalar(Scalar::Null),
        "xor has no absorbing value, so an unknown operand makes it unknown"
    );
}

#[test]
fn f64_arithmetic_is_ieee_at_every_operation() {
    let one = bits_of(1.0);
    let two = bits_of(2.0);
    assert_eq!(
        value(BinaryOp::Add, Scalar::F64(one), Scalar::F64(two)),
        Operand::Scalar(Scalar::F64(bits_of(3.0))),
        "binary64 addition yields the exact sum"
    );
    assert_eq!(
        value(BinaryOp::Sub, Scalar::F64(two), Scalar::F64(one)),
        Operand::Scalar(Scalar::F64(bits_of(1.0))),
        "binary64 subtraction yields the exact difference"
    );
    assert_eq!(
        value(BinaryOp::Mul, Scalar::F64(two), Scalar::F64(two)),
        Operand::Scalar(Scalar::F64(bits_of(4.0))),
        "binary64 multiplication yields the exact product"
    );
    assert_eq!(
        value(
            BinaryOp::Add,
            Scalar::F64(bits_of(f64::INFINITY)),
            Scalar::F64(bits_of(1.0))
        ),
        Operand::Scalar(Scalar::F64(bits_of(f64::INFINITY))),
        "an infinity absorbs a finite addend under IEEE arithmetic"
    );
}

#[test]
fn arithmetic_on_booleans_is_a_dtype_mismatch() {
    // SC-04 states arithmetic over I64 and F64. A Bool is neither, so the
    // reference refuses rather than inventing a coercion.
    for op in [BinaryOp::Add, BinaryOp::Sub, BinaryOp::Mul] {
        assert_eq!(
            failure(op, Scalar::Bool(true), Scalar::Bool(true)),
            ContractFailure::code("DtypeMismatch"),
            "{op:?} has no contract answer for two booleans"
        );
    }
}

#[test]
fn true_division_refuses_a_boolean_but_promotes_a_mixed_numeric_pair() {
    // The language reference exempts true division from the cast rule that
    // SC-04 applies to mixed I64/F64 arithmetic: V004 converts both numeric
    // operands to F64 itself. A Boolean is still not a numeric operand.
    assert_eq!(
        failure(BinaryOp::Div, Scalar::Bool(true), Scalar::I64(2)),
        ContractFailure::code("DtypeMismatch"),
        "a Boolean is not a numeric operand of true division"
    );
    assert_eq!(
        value(BinaryOp::Div, Scalar::I64(1), Scalar::F64(bits_of(2.0))),
        Operand::Scalar(Scalar::F64(bits_of(0.5))),
        "a mixed numeric pair is converted to F64 before dividing"
    );
}

mod extremum;

#[test]
fn only_the_three_checked_operations_are_computed_by_the_integer_helper() {
    // The dispatcher routes division, extremum and logic to their own modules,
    // so no result is produced here for them. The direct call states that,
    // rather than leaving the arm to be inferred from the routing.
    assert_eq!(
        crate::binary::arithmetic::integer(BinaryOp::Div, 7, 2)
            .expect_err("true division is not a checked I64 operation")
            .code,
        "IntegerOverflow",
        "the integer helper reports division as unsupported"
    );
    assert_eq!(
        crate::binary::arithmetic::integer(BinaryOp::Add, 2, 3).expect("2 + 3 fits"),
        Operand::Scalar(Scalar::I64(5)),
        "the helper still performs the operations it owns"
    );
}
