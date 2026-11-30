//! SC-03's truncating integer division and remainder.
//!
//! The contract states `idiv(a, b) = trunc(a / b)` and
//! `rem(a, b) = a - b * idiv(a, b)`, so the remainder takes the dividend's
//! sign. `b = 0` is a division by zero, and `i64::MIN / -1` leaves the I64
//! range and is an overflow.
//!
//! The quotient is formed by `checked_div` and `checked_rem`, which truncate
//! towards zero and return `None` exactly for the zero divisor and the one
//! overflowing quotient. That is why the divisor is checked first: the two
//! failures must stay distinguishable, and `None` alone does not say which.

use super::same_dtype;
use crate::{
    failure::{ContractResult, failed},
    scalar::{BinaryOp, Operand, Scalar},
};

/// Applies truncating division or remainder.
pub(super) fn evaluate(op: BinaryOp, lhs: Scalar, rhs: Scalar) -> ContractResult {
    if lhs.is_null() || rhs.is_null() {
        return Ok(Operand::Scalar(Scalar::Null));
    }
    if !same_dtype(lhs, rhs) {
        return failed("DtypeMismatch");
    }
    let (Scalar::I64(left), Scalar::I64(right)) = (lhs, rhs) else {
        // SC-03 is stated over I64 operands only.
        return failed("DtypeMismatch");
    };
    if right == 0 {
        return failed("DivisionByZero");
    }
    match op {
        BinaryOp::Idiv => quotient(left, right).map(|value| Operand::Scalar(Scalar::I64(value))),
        _ => remainder(left, right).map(|value| Operand::Scalar(Scalar::I64(value))),
    }
}

/// The truncating quotient, or the contract's overflow.
fn quotient(left: i64, right: i64) -> Result<i64, crate::failure::ContractFailure> {
    left.checked_div(right)
        .ok_or_else(|| crate::failure::ContractFailure::code("IntegerOverflow"))
}

/// The remainder, or the contract's overflow.
///
/// `checked_rem` returns `None` for the same cases `checked_div` does, so the
/// two stay consistent: whenever the quotient overflows, so does the
/// remainder, which is what `a - b * idiv(a, b)` implies.
fn remainder(left: i64, right: i64) -> Result<i64, crate::failure::ContractFailure> {
    left.checked_rem(right)
        .ok_or_else(|| crate::failure::ContractFailure::code("IntegerOverflow"))
}
