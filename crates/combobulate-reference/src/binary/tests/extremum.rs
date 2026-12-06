//! SC-07's minimum and maximum, over the rows the golden cases pin and the
//! branches they do not reach.
//!
//! The NaN and signed-zero rules are what a naive "smaller of the two" gets
//! wrong, so each row here names the ordering it rejects.

use super::{NULL, failure, value};
use crate::{
    failure::ContractFailure,
    numeric::{NEGATIVE_ZERO_BITS, ZERO_BITS, bits_of},
    scalar::{BinaryOp, Operand, Scalar},
};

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
        Operand::Scalar(Scalar::F64(nan)),
        "a maximum propagates a NaN operand"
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
fn integer_extremum_orders_numerically() {
    assert_eq!(
        value(BinaryOp::Min, Scalar::I64(3), Scalar::I64(-4)),
        Operand::Scalar(Scalar::I64(-4)),
        "a minimum keeps the smaller integer"
    );
    assert_eq!(
        value(BinaryOp::Max, Scalar::I64(3), Scalar::I64(-4)),
        Operand::Scalar(Scalar::I64(3)),
        "a maximum keeps the larger integer"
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
        Operand::Scalar(Scalar::Bool(false)),
        "a minimum orders false before true"
    );
    assert_eq!(
        value(BinaryOp::Max, Scalar::Bool(false), Scalar::Bool(true)),
        Operand::Scalar(Scalar::Bool(true)),
        "a maximum orders true after false"
    );
    assert_eq!(
        value(BinaryOp::Min, Scalar::Bool(true), Scalar::Bool(true)),
        Operand::Scalar(Scalar::Bool(true)),
        "equal booleans return the right operand"
    );
    assert_eq!(
        value(BinaryOp::Max, Scalar::Bool(false), Scalar::Bool(false)),
        Operand::Scalar(Scalar::Bool(false)),
        "two equal booleans return that boolean"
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
        Operand::Scalar(Scalar::F64(nan)),
        "a NaN on the left still propagates"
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
        Operand::Scalar(Scalar::F64(ZERO_BITS)),
        "the minimum keeps the positive zero"
    );
    assert_eq!(
        value(
            BinaryOp::Max,
            Scalar::F64(NEGATIVE_ZERO_BITS),
            Scalar::F64(NEGATIVE_ZERO_BITS)
        ),
        Operand::Scalar(Scalar::F64(NEGATIVE_ZERO_BITS)),
        "the maximum keeps the negative zero"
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
        Operand::Scalar(Scalar::F64(bits_of(1.0))),
        "a minimum keeps the smaller binary64 value"
    );
    assert_eq!(
        value(
            BinaryOp::Max,
            Scalar::F64(bits_of(1.0)),
            Scalar::F64(bits_of(2.0))
        ),
        Operand::Scalar(Scalar::F64(bits_of(2.0))),
        "a maximum keeps the larger binary64 value"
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
        Operand::Scalar(Scalar::Bool(true)),
        "true and true is true"
    );
    assert_eq!(
        value(BinaryOp::Or, Scalar::Bool(false), Scalar::Bool(false)),
        Operand::Scalar(Scalar::Bool(false)),
        "false or false is false"
    );
    assert_eq!(
        value(BinaryOp::Xor, Scalar::Bool(true), Scalar::Bool(false)),
        Operand::Scalar(Scalar::Bool(true)),
        "a differing pair is an exclusive-or"
    );
    assert_eq!(
        value(BinaryOp::Xor, Scalar::Bool(false), Scalar::Bool(false)),
        Operand::Scalar(Scalar::Bool(false)),
        "equal operands are not an exclusive-or"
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
        crate::binary::same_dtype(Scalar::Null, Scalar::I64(1)),
        "a null and an I64 must not be reported as a dtype disagreement"
    );
    assert!(
        !crate::binary::same_dtype(Scalar::I64(1), Scalar::Bool(true)),
        "an I64 and a Bool are a dtype disagreement"
    );
}

#[test]
fn a_lane_result_cannot_be_accumulated_and_is_reported() {
    // A binary scalar operation answers with a scalar, so this arm is
    // defensive; the direct call is what keeps it from being unreachable code.
    assert_eq!(
        crate::binary::scalar_of(&Operand::I64s(vec![1])).expect_err("a lane is not a scalar"),
        ContractFailure::code("DtypeMismatch"),
        "a lane operand is not a scalar"
    );
    assert_eq!(
        crate::binary::scalar_of(&Operand::Scalar(Scalar::I64(4)))
            .expect("a scalar projects to itself"),
        Scalar::I64(4),
        "a scalar operand is returned unchanged"
    );
}
