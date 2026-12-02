//! SC-06's Kleene three-valued connectives.
//!
//! SC-06 fixes the two facts a two-valued implementation gets wrong:
//! `false and unknown` is `false`, and `true or unknown` is `true`. The null is
//! validity rather than a third truth value, so the absorbing operand decides
//! *before* the null is examined — which is why the absorbing check precedes the
//! null check here, in that order.
//!
//! `xor` has no absorbing value: it is unknown whenever either operand is.

use crate::{
    failure::{ContractResult, failed},
    scalar::{BinaryOp, Operand, Scalar},
};

/// Applies `and`, `or` or `xor`.
pub(super) fn evaluate(op: BinaryOp, lhs: Scalar, rhs: Scalar) -> ContractResult {
    if !is_boolean(lhs) || !is_boolean(rhs) {
        return failed("DtypeMismatch");
    }
    match op {
        BinaryOp::And => Ok(Operand::Scalar(kleene(lhs, rhs, false, |left, right| {
            left && right
        }))),
        BinaryOp::Or => Ok(Operand::Scalar(kleene(lhs, rhs, true, |left, right| {
            left || right
        }))),
        _ => Ok(Operand::Scalar(xor(lhs, rhs))),
    }
}

/// Whether `scalar` may be an operand of a three-valued connective.
///
/// A Bool is the operand type SC-06 names, and a null is the unknown value, so
/// both are admitted; an I64 or an F64 is neither and is a dtype mismatch.
const fn is_boolean(scalar: Scalar) -> bool { matches!(scalar, Scalar::Bool(_) | Scalar::Null) }

/// Applies a connective with an absorbing value.
///
/// The absorbing value is tested first: `false and unknown` is `false`, so the
/// null must not be allowed to decide the result.
fn kleene(lhs: Scalar, rhs: Scalar, absorbing: bool, table: fn(bool, bool) -> bool) -> Scalar {
    if lhs == Scalar::Bool(absorbing) || rhs == Scalar::Bool(absorbing) {
        return Scalar::Bool(absorbing);
    }
    match (lhs, rhs) {
        (Scalar::Bool(left), Scalar::Bool(right)) => Scalar::Bool(table(left, right)),
        _ => Scalar::Null,
    }
}

/// Applies exclusive or, which is unknown when either operand is.
const fn xor(lhs: Scalar, rhs: Scalar) -> Scalar {
    match (lhs, rhs) {
        (Scalar::Bool(left), Scalar::Bool(right)) => Scalar::Bool(left != right),
        _ => Scalar::Null,
    }
}
