//! SC-01's exact association for reductions and folds.
//!
//! The contract fixes the grouping, not merely the operation: `reduce` is
//! `f(x1, f(x2, … f(xn-1, xn)))` and `fold_left` is
//! `f(… f(f(x1, x2), x3) …, xn)`. EX21 and EX22 are the pair that pins it —
//! `sub` over `[10, 3, 2]` is `9` right-associated and `5` left-associated, so a
//! model that reduced the other way would fail one of them.
//!
//! A singleton returns its element without applying `f`, which matters because
//! an application could fail where the element does not.

use crate::{
    binary,
    failure::{ContractResult, failed},
    scalar::{BinaryOp, Operand, Scalar},
};

/// Evaluates a right-associated reduction.
pub(crate) fn reduce(op: BinaryOp, input: &[Scalar]) -> ContractResult {
    let Some((last, rest)) = input.split_last() else {
        return failed("EmptyReduction");
    };
    let mut accumulator = *last;
    for value in rest.iter().rev() {
        accumulator = apply(op, *value, accumulator)?;
    }
    Ok(Operand::Scalar(accumulator))
}

/// Evaluates a left-associated fold.
pub(crate) fn fold_left(op: BinaryOp, input: &[Scalar]) -> ContractResult {
    let Some((first, rest)) = input.split_first() else {
        return failed("EmptyReduction");
    };
    let mut accumulator = *first;
    for value in rest {
        accumulator = apply(op, accumulator, *value)?;
    }
    Ok(Operand::Scalar(accumulator))
}

/// Applies the reducing operation once, keeping its scalar result.
///
/// The failure is propagated unchanged, so an overflow in one application is
/// reported as the contract's `IntegerOverflow` rather than as a grouping
/// error.
fn apply(
    op: BinaryOp,
    lhs: Scalar,
    rhs: Scalar,
) -> Result<Scalar, crate::failure::ContractFailure> {
    match binary::evaluate(op, lhs, rhs)? {
        Operand::Scalar(value) => Ok(value),
        Operand::I64s(_) => Err(crate::failure::ContractFailure::code("DtypeMismatch")),
    }
}
