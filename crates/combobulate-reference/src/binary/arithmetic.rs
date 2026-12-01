//! SC-04's checked I64 arithmetic and SC-05's true division.
//!
//! Addition, subtraction and multiplication are checked for I64 and IEEE 754
//! binary64 for F64. True division converts its operands to F64 first, which is
//! why it is stated separately: it is the one binary operation whose result
//! dtype differs from its operands' in the general case, and SC-05 says so.

use super::same_dtype;
use crate::{
    failure::{ContractResult, failed},
    numeric,
    scalar::{BinaryOp, Operand, Scalar},
};

/// Applies addition, subtraction or multiplication.
pub(super) fn evaluate(op: BinaryOp, lhs: Scalar, rhs: Scalar) -> ContractResult {
    if lhs.is_null() || rhs.is_null() {
        return Ok(crate::scalar::Operand::Scalar(Scalar::Null));
    }
    if !same_dtype(lhs, rhs) {
        return failed("DtypeMismatch");
    }
    match (lhs, rhs) {
        (Scalar::I64(left), Scalar::I64(right)) => integer(op, left, right),
        (Scalar::F64(left), Scalar::F64(right)) => Ok(crate::scalar::Operand::Scalar(Scalar::F64(
            float(op, left, right),
        ))),
        // SC-04 states arithmetic over I64 and F64, so a Bool operand has no
        // contract answer and is refused rather than coerced.
        _ => failed("DtypeMismatch"),
    }
}

/// Applies one checked I64 operation.
pub(super) const fn integer(op: BinaryOp, left: i64, right: i64) -> ContractResult {
    let result = match op {
        BinaryOp::Add => left.checked_add(right),
        BinaryOp::Sub => left.checked_sub(right),
        BinaryOp::Mul => left.checked_mul(right),
        _ => None,
    };
    match result {
        Some(value) => Ok(crate::scalar::Operand::Scalar(Scalar::I64(value))),
        // A binary scalar operation names no position: the elementwise
        // contract (SC-12) is the one whose `IntegerOverflow` carries one, and
        // EX36's recorded expectation is the bare code.
        None => failed("IntegerOverflow"),
    }
}

/// Applies one IEEE 754 binary64 operation.
fn float(op: BinaryOp, left: u64, right: u64) -> u64 {
    match op {
        BinaryOp::Add => numeric::add(left, right),
        BinaryOp::Sub => numeric::sub(left, right),
        _ => numeric::mul(left, right),
    }
}

/// SC-05: converts both operands to F64, then divides under IEEE 754.
///
/// The conversion SC-05 requires is I64 to F64, and SC-04 makes arithmetic on
/// two different dtypes a `DtypeMismatch` until an explicit cast is written. A
/// Boolean operand is therefore refused rather than converted: SC-04 names I64
/// and F64 as the arithmetic dtypes, and silently reading `true` as `1.0` would
/// be a coercion the contract does not state. A zero divisor yields a signed
/// infinity or NaN, never an error.
pub(super) fn divide(lhs: Scalar, rhs: Scalar) -> ContractResult {
    if lhs.is_null() || rhs.is_null() {
        return Ok(Operand::Scalar(Scalar::Null));
    }
    if !same_dtype(lhs, rhs) {
        return failed("DtypeMismatch");
    }
    if !matches!(lhs, Scalar::I64(_) | Scalar::F64(_)) {
        return failed("DtypeMismatch");
    }
    Ok(Operand::Scalar(Scalar::F64(numeric::div(
        numeric::as_f64_bits(lhs),
        numeric::as_f64_bits(rhs),
    ))))
}
