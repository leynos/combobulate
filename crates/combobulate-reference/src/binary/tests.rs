//! The binary operations, against the rows that separate right from wrong.
//!
//! Each row names the plausible incorrect implementation it rejects: a checked
//! addition that wraps, a division that floors instead of truncating, a minimum
//! that returns the wrong signed zero, or a Kleene connective that lets a null
//! defeat the absorbing value.

use super::evaluate;
use crate::{
    failure::ContractFailure,
    numeric::{NEGATIVE_ZERO_BITS, ZERO_BITS, bits_of},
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
const NULL: Scalar = Scalar::Null;

#[test]
fn checked_addition_reports_an_overflow_without_wrapping() {
    assert_eq!(
        value(BinaryOp::Add, Scalar::I64(2), Scalar::I64(3)),
        Operand::Scalar(Scalar::I64(5))
    );
    assert_eq!(
        failure(BinaryOp::Add, Scalar::I64(i64::MAX), Scalar::I64(1)),
        ContractFailure::code("IntegerOverflow"),
        "a wrapping addition would answer i64::MIN instead of failing"
    );
    assert_eq!(
        failure(BinaryOp::Mul, Scalar::I64(i64::MIN), Scalar::I64(-1)),
        ContractFailure::code("IntegerOverflow")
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
        Operand::Scalar(Scalar::F64(bits_of(2.5)))
    );
    assert_eq!(
        value(BinaryOp::Div, Scalar::I64(1), Scalar::I64(0)),
        Operand::Scalar(Scalar::F64(bits_of(f64::INFINITY))),
        "SC-05 makes a zero divisor an infinity, not an error"
    );
    assert_eq!(
        value(BinaryOp::Div, Scalar::I64(-7), Scalar::I64(2)),
        Operand::Scalar(Scalar::F64(bits_of(-3.5)))
    );
}

#[test]
fn the_minimum_prefers_a_negative_zero() {
    assert_eq!(
        value(
            BinaryOp::Min,
            Scalar::F64(ZERO_BITS),
            Scalar::F64(NEGATIVE_ZERO_BITS)
        ),
        Operand::Scalar(Scalar::F64(NEGATIVE_ZERO_BITS)),
        "the zeros compare equal numerically, so the sign must decide"
    );
    assert_eq!(
        value(
            BinaryOp::Max,
            Scalar::F64(NEGATIVE_ZERO_BITS),
            Scalar::F64(ZERO_BITS)
        ),
        Operand::Scalar(Scalar::F64(ZERO_BITS)),
        "the maximum prefers the positive zero"
    );
}

#[test]
fn a_nan_propagates_through_min_and_max() {
    let nan = bits_of(f64::NAN);
    assert_eq!(
        value(BinaryOp::Min, Scalar::F64(nan), Scalar::F64(bits_of(1.0))),
        Operand::Scalar(Scalar::F64(nan)),
        "a minimum that ignored the NaN would answer 1.0"
    );
    assert_eq!(
        value(BinaryOp::Max, Scalar::F64(bits_of(1.0)), Scalar::F64(nan)),
        Operand::Scalar(Scalar::F64(nan))
    );
}

#[test]
fn a_null_outranks_a_nan_in_min_and_max() {
    assert_eq!(
        value(BinaryOp::Min, NULL, Scalar::F64(bits_of(f64::NAN))),
        Operand::Scalar(Scalar::Null),
        "SC-07 puts null before NaN, so the null decides"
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
        Operand::Scalar(Scalar::Null)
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
        Operand::Scalar(Scalar::F64(bits_of(3.0)))
    );
    assert_eq!(
        value(BinaryOp::Sub, Scalar::F64(two), Scalar::F64(one)),
        Operand::Scalar(Scalar::F64(bits_of(1.0)))
    );
    assert_eq!(
        value(BinaryOp::Mul, Scalar::F64(two), Scalar::F64(two)),
        Operand::Scalar(Scalar::F64(bits_of(4.0)))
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
fn true_division_converts_a_boolean_operand() {
    assert_eq!(
        value(BinaryOp::Div, Scalar::Bool(true), Scalar::I64(2)),
        Operand::Scalar(Scalar::F64(bits_of(0.5))),
        "SC-05 converts each operand before dividing, and a Bool converts exactly"
    );
    assert_eq!(
        value(BinaryOp::Div, Scalar::Bool(false), Scalar::I64(1)),
        Operand::Scalar(Scalar::F64(bits_of(0.0)))
    );
}

#[test]
fn integer_extremum_orders_numerically() {
    assert_eq!(
        value(BinaryOp::Min, Scalar::I64(3), Scalar::I64(-4)),
        Operand::Scalar(Scalar::I64(-4))
    );
    assert_eq!(
        value(BinaryOp::Max, Scalar::I64(3), Scalar::I64(-4)),
        Operand::Scalar(Scalar::I64(3))
    );
    assert_eq!(
        value(BinaryOp::Min, Scalar::I64(5), Scalar::I64(5)),
        Operand::Scalar(Scalar::I64(5)),
        "equal operands return the right operand under either operation"
    );
}

#[test]
fn boolean_extremum_orders_false_before_true() {
    assert_eq!(
        value(BinaryOp::Min, Scalar::Bool(false), Scalar::Bool(true)),
        Operand::Scalar(Scalar::Bool(false))
    );
    assert_eq!(
        value(BinaryOp::Max, Scalar::Bool(false), Scalar::Bool(true)),
        Operand::Scalar(Scalar::Bool(true))
    );
    assert_eq!(
        value(BinaryOp::Min, Scalar::Bool(true), Scalar::Bool(true)),
        Operand::Scalar(Scalar::Bool(true)),
        "equal booleans return the right operand"
    );
    assert_eq!(
        value(BinaryOp::Max, Scalar::Bool(false), Scalar::Bool(false)),
        Operand::Scalar(Scalar::Bool(false))
    );
}

#[test]
fn a_nan_in_either_position_propagates() {
    let nan = bits_of(f64::NAN);
    assert_eq!(
        value(BinaryOp::Min, Scalar::F64(bits_of(1.0)), Scalar::F64(nan)),
        Operand::Scalar(Scalar::F64(nan)),
        "a NaN on the right must propagate too"
    );
    assert_eq!(
        value(BinaryOp::Max, Scalar::F64(nan), Scalar::F64(bits_of(1.0))),
        Operand::Scalar(Scalar::F64(nan))
    );
}

#[test]
fn equal_signed_zeros_keep_the_rule_that_selected_them() {
    // Neither operand has the preferred sign when both are the same zero, so the
    // left operand is returned rather than a constructed one.
    assert_eq!(
        value(
            BinaryOp::Min,
            Scalar::F64(ZERO_BITS),
            Scalar::F64(ZERO_BITS)
        ),
        Operand::Scalar(Scalar::F64(ZERO_BITS))
    );
    assert_eq!(
        value(
            BinaryOp::Max,
            Scalar::F64(NEGATIVE_ZERO_BITS),
            Scalar::F64(NEGATIVE_ZERO_BITS)
        ),
        Operand::Scalar(Scalar::F64(NEGATIVE_ZERO_BITS))
    );
}

#[test]
fn extremum_orders_finite_values_both_ways() {
    assert_eq!(
        value(
            BinaryOp::Min,
            Scalar::F64(bits_of(2.0)),
            Scalar::F64(bits_of(1.0))
        ),
        Operand::Scalar(Scalar::F64(bits_of(1.0)))
    );
    assert_eq!(
        value(
            BinaryOp::Max,
            Scalar::F64(bits_of(1.0)),
            Scalar::F64(bits_of(2.0))
        ),
        Operand::Scalar(Scalar::F64(bits_of(2.0)))
    );
}

#[test]
fn integer_division_propagates_null_and_rejects_non_i64_operands() {
    for op in [BinaryOp::Idiv, BinaryOp::Rem] {
        assert_eq!(
            value(op, NULL, Scalar::I64(1)),
            Operand::Scalar(Scalar::Null),
            "{op:?} must propagate a null operand"
        );
        assert_eq!(
            failure(op, Scalar::I64(1), Scalar::F64(bits_of(2.0))),
            ContractFailure::code("DtypeMismatch"),
            "{op:?} is stated over I64 operands only"
        );
        assert_eq!(
            failure(op, Scalar::F64(bits_of(1.0)), Scalar::F64(bits_of(2.0))),
            ContractFailure::code("DtypeMismatch"),
            "two F64 operands are still not I64 operands"
        );
    }
}

#[test]
fn the_remainder_overflows_where_the_quotient_does() {
    assert_eq!(
        failure(BinaryOp::Rem, Scalar::I64(i64::MIN), Scalar::I64(-1)),
        ContractFailure::code("IntegerOverflow"),
        "a rem over i64::MIN / -1 overflows for the same reason the quotient does"
    );
}

#[test]
fn every_boolean_truth_table_row_is_reachable() {
    assert_eq!(
        value(BinaryOp::And, Scalar::Bool(true), Scalar::Bool(true)),
        Operand::Scalar(Scalar::Bool(true))
    );
    assert_eq!(
        value(BinaryOp::Or, Scalar::Bool(false), Scalar::Bool(false)),
        Operand::Scalar(Scalar::Bool(false))
    );
    assert_eq!(
        value(BinaryOp::Xor, Scalar::Bool(true), Scalar::Bool(false)),
        Operand::Scalar(Scalar::Bool(true))
    );
    assert_eq!(
        value(BinaryOp::Xor, Scalar::Bool(false), Scalar::Bool(false)),
        Operand::Scalar(Scalar::Bool(false))
    );
}

#[test]
fn a_non_boolean_logic_operand_is_a_dtype_mismatch() {
    for op in [BinaryOp::And, BinaryOp::Or, BinaryOp::Xor] {
        assert_eq!(
            failure(op, Scalar::I64(1), Scalar::Bool(true)),
            ContractFailure::code("DtypeMismatch"),
            "{op:?} takes boolean operands, and an I64 is not one"
        );
    }
}

#[test]
fn true_division_converts_an_f64_operand_unchanged() {
    assert_eq!(
        value(
            BinaryOp::Div,
            Scalar::F64(bits_of(3.0)),
            Scalar::F64(bits_of(1.5))
        ),
        Operand::Scalar(Scalar::F64(bits_of(2.0))),
        "an F64 operand already has the dtype the division works in"
    );
}

#[test]
fn extremum_rejects_operands_of_different_dtypes() {
    assert_eq!(
        failure(BinaryOp::Min, Scalar::I64(1), Scalar::F64(bits_of(2.0))),
        ContractFailure::code("DtypeMismatch"),
        "SC-07 orders two operands of one dtype, so a mixed pair has no answer"
    );
}

#[test]
fn the_larger_of_two_ordered_values_is_the_right_one() {
    assert_eq!(
        value(
            BinaryOp::Max,
            Scalar::F64(bits_of(1.0)),
            Scalar::F64(bits_of(2.0))
        ),
        Operand::Scalar(Scalar::F64(bits_of(2.0))),
        "a maximum whose left operand is smaller returns the right one"
    );
}

#[test]
fn a_null_operand_does_not_make_dtypes_disagree() {
    // A null short-circuits the dtype comparison, because the operation
    // propagates it rather than combining it with the other operand.
    assert!(
        super::same_dtype(Scalar::Null, Scalar::I64(1)),
        "a null and an I64 must not be reported as a dtype disagreement"
    );
    assert!(
        !super::same_dtype(Scalar::I64(1), Scalar::Bool(true)),
        "an I64 and a Bool are a dtype disagreement"
    );
}

#[test]
fn a_lane_result_cannot_be_accumulated_and_is_reported() {
    // A binary scalar operation answers with a scalar, so this arm is
    // defensive; the direct call is what keeps it from being unreachable code.
    assert_eq!(
        super::scalar_of(&Operand::I64s(vec![1])).expect_err("a lane is not a scalar"),
        ContractFailure::code("DtypeMismatch")
    );
    assert_eq!(
        super::scalar_of(&Operand::Scalar(Scalar::I64(4))).expect("a scalar projects to itself"),
        Scalar::I64(4)
    );
}
