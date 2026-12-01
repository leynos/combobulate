//! The binary scalar operations, evaluated from the contract text.
//!
//! The dispatch is exhaustive over [`BinaryOp`], and each family has one home:
//! [`arithmetic`] for SC-04's checked I64 and IEEE F64 addition, subtraction and
//! multiplication, [`integer`] for SC-03's truncating division and remainder,
//! [`extremum`] for SC-07's IEEE minimum and maximum, and [`logic`] for SC-06's
//! three-valued connectives.
//!
//! Every operation propagates a null operand as null — the contracts call that
//! "null operands propagate null" — except SC-06's `and` and `or`, whose
//! absorbing value is decided before the null is examined.

mod arithmetic;
mod extremum;
mod integer;
mod logic;
#[cfg(test)]
mod tests;

use crate::{
    failure::{ContractFailure, ContractResult},
    scalar::{BinaryOp, Dtype, Operand, Scalar},
};

/// Applies one binary operation to two scalars.
pub(crate) fn evaluate(op: BinaryOp, lhs: Scalar, rhs: Scalar) -> ContractResult {
    match op {
        BinaryOp::And | BinaryOp::Or | BinaryOp::Xor => logic::evaluate(op, lhs, rhs),
        BinaryOp::Div => Ok(arithmetic::divide(lhs, rhs)),
        BinaryOp::Idiv | BinaryOp::Rem => integer::evaluate(op, lhs, rhs),
        BinaryOp::Min | BinaryOp::Max => extremum::evaluate(op, lhs, rhs),
        BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul => arithmetic::evaluate(op, lhs, rhs),
    }
}

/// Projects a binary result back to the scalar a reduction accumulates.
///
/// A binary scalar operation always answers with a scalar, so a lane result
/// cannot occur. The helper is still total, so an aggregate or a reduction needs
/// no arm of its own for a shape it cannot meet.
pub(crate) const fn scalar_of(operand: &Operand) -> Result<Scalar, ContractFailure> {
    match operand {
        Operand::Scalar(value) => Ok(*value),
        Operand::I64s(_) => Err(ContractFailure::code("DtypeMismatch")),
    }
}

/// Reports whether two non-null scalars share a dtype, or neither is null.
///
/// SC-04 makes mixed-dtype arithmetic a `DtypeMismatch`. A null short-circuits
/// the rule, because the operation propagates it rather than combining it.
pub(crate) fn same_dtype(lhs: Scalar, rhs: Scalar) -> bool {
    match (lhs.dtype(), rhs.dtype()) {
        (Some(left), Some(right)) => left == right,
        _ => true,
    }
}

/// Whether `scalar` is one of the arithmetic dtypes SC-04 names.
///
/// SC-04 states arithmetic over I64 and F64. A Bool is neither, so an
/// arithmetic operation on one has no contract answer; the reference reports
/// `DtypeMismatch` rather than inventing a coercion the text does not state.
pub(crate) const fn is_arithmetic_dtype(scalar: Scalar) -> bool {
    matches!(scalar.dtype(), Some(Dtype::I64 | Dtype::F64))
}
