//! SC-07's IEEE 754 binary min and max.
//!
//! SC-07 states four rules, in this order of precedence:
//!
//! 1. a null takes precedence, so a null operand yields null;
//! 2. a NaN propagates, and the result is one of the operands;
//! 3. `-0.0` is less than `+0.0`, so the choice between equal zeros is made by their signs rather
//!    than by their numeric equality;
//! 4. otherwise the ordinary numeric ordering decides.
//!
//! Rules 2 and 3 are what a naive "smaller of the two" gets wrong, and both are
//! exercised by EX60 to EX63.

use crate::{
    failure::{ContractResult, failed},
    numeric,
    scalar::{BinaryOp, Operand, Scalar},
};

/// Applies binary minimum or maximum.
pub(super) fn evaluate(op: BinaryOp, lhs: Scalar, rhs: Scalar) -> ContractResult {
    if lhs.is_null() || rhs.is_null() {
        return Ok(Operand::Scalar(Scalar::Null));
    }
    match (lhs, rhs) {
        (Scalar::F64(left), Scalar::F64(right)) => {
            Ok(Operand::Scalar(Scalar::F64(float(op, left, right))))
        }
        (Scalar::I64(left), Scalar::I64(right)) => {
            Ok(Operand::Scalar(Scalar::I64(integer(op, left, right))))
        }
        // A Bool is totally ordered by `false < true`, which is the only order
        // its two values admit. No golden case asks for it; the arm exists so
        // the operation is total rather than silently unsupported.
        (Scalar::Bool(left), Scalar::Bool(right)) => Ok(Operand::Scalar(Scalar::Bool(
            bool_extremum(op, left, right),
        ))),
        // Two different dtypes have no shared ordering, so the pair is
        // refused rather than compared under one operand's rules.
        _ => failed("DtypeMismatch"),
    }
}

/// The smaller or larger of two I64 values.
const fn integer(op: BinaryOp, left: i64, right: i64) -> i64 {
    match op {
        BinaryOp::Min if left < right => left,
        BinaryOp::Min => right,
        _ if left > right => left,
        _ => right,
    }
}

/// The smaller or larger of two booleans, under `false < true`.
const fn bool_extremum(op: BinaryOp, left: bool, right: bool) -> bool {
    match op {
        BinaryOp::Min if (left as u8) < (right as u8) => left,
        BinaryOp::Min => right,
        _ if (left as u8) > (right as u8) => left,
        _ => right,
    }
}

/// The IEEE minimum or maximum of two F64 bit patterns.
///
/// The checks are ordered exactly as SC-07 states them, so a NaN paired with a
/// zero is decided by the NaN rule rather than by the zero rule.
fn float(op: BinaryOp, left: u64, right: u64) -> u64 {
    if numeric::is_nan(left) {
        return left;
    }
    if numeric::is_nan(right) {
        return right;
    }
    if numeric::is_zero(left) && numeric::is_zero(right) {
        return signed_zero_extremum(op, left, right);
    }
    pick(op, left, right)
}

/// Chooses between two zeros by their signs, as SC-07 requires.
///
/// A minimum prefers a negative zero and a maximum a positive one, because
/// `-0.0 < +0.0`. When neither operand has the preferred sign both are the same
/// zero, and the left operand is returned so the rule is a choice rather than a
/// construction.
const fn signed_zero_extremum(op: BinaryOp, left: u64, right: u64) -> u64 {
    let preferred = match op {
        BinaryOp::Min => numeric::NEGATIVE_ZERO_BITS,
        _ => numeric::ZERO_BITS,
    };
    if left == preferred || right == preferred {
        preferred
    } else {
        left
    }
}

/// The numerically smaller or larger operand.
fn pick(op: BinaryOp, left: u64, right: u64) -> u64 {
    match op {
        BinaryOp::Min if numeric::is_less(left, right) => left,
        BinaryOp::Min => right,
        _ if numeric::is_greater(left, right) => left,
        _ => right,
    }
}
