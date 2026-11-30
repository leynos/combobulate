//! SC-04's checked I64 arithmetic and SC-05's true division.
//!
//! Addition, subtraction and multiplication are checked for I64 and IEEE 754
//! binary64 for F64. True division converts its operands to F64 first, which is
//! why it is stated separately: it is the one binary operation whose result
//! dtype differs from its operands' in the general case, and SC-05 says so.

use super::{is_arithmetic_dtype, same_dtype};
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
    if !(is_arithmetic_dtype(lhs) && is_arithmetic_dtype(rhs)) {
        return failed("DtypeMismatch");
    }
    match (lhs, rhs) {
        (Scalar::I64(left), Scalar::I64(right)) => integer(op, left, right),
        (Scalar::F64(left), Scalar::F64(right)) => Ok(crate::scalar::Operand::Scalar(Scalar::F64(
            float(op, left, right),
        ))),
        _ => failed("DtypeMismatch"),
    }
}

/// Applies one checked I64 operation.
const fn integer(op: BinaryOp, left: i64, right: i64) -> ContractResult {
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
/// The conversion is what SC-05 requires before the division, so a mixed-dtype
/// pair is not a `DtypeMismatch` here: the contract says each operand is first
/// rounded to F64, which is a defined conversion rather than an implicit
/// promotion. A zero divisor yields a signed infinity or NaN, never an error.
pub(super) fn divide(lhs: Scalar, rhs: Scalar) -> Operand {
    if lhs.is_null() || rhs.is_null() {
        return Operand::Scalar(Scalar::Null);
    }
    let left = to_f64_bits(lhs);
    let right = to_f64_bits(rhs);
    Operand::Scalar(Scalar::F64(numeric::div(left, right)))
}

/// The F64 bit pattern a scalar converts to for SC-05.
///
/// A Bool is not an arithmetic operand under SC-04, and SC-05 speaks of
/// converting "each operand"; a Bool has an exact conversion to 0.0 or 1.0, so
/// it is converted rather than refused.
const fn to_f64_bits(scalar: Scalar) -> u64 {
    match scalar {
        Scalar::Bool(flag) => numeric::from_bool(flag),
        Scalar::I64(number) => numeric::from_i64(number),
        Scalar::F64(bits) => bits,
        // Unreachable: the caller returns early for a null.
        Scalar::Null => numeric::ZERO_BITS,
    }
}
