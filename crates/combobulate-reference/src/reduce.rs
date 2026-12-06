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
    failure::{ContractFailure as Failure, ContractResult, failed},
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
fn apply(op: BinaryOp, lhs: Scalar, rhs: Scalar) -> Result<Scalar, Failure> {
    binary::scalar_of(&binary::evaluate(op, lhs, rhs)?)
}

#[cfg(test)]
mod tests {
    //! The grouping the golden cases pin, plus the branches they do not reach.
    //!
    //! SC-01 fixes the association, so a fold and a reduce over the same lane
    //! must differ for a non-associative operation. The remaining rows cover a
    //! null operand and an overflow inside one application.

    use super::{fold_left, reduce};
    use crate::scalar::{BinaryOp, Operand, Scalar};

    #[test]
    fn a_fold_associates_to_the_left() {
        let input = [Scalar::I64(10), Scalar::I64(3), Scalar::I64(2)];
        assert_eq!(
            fold_left(BinaryOp::Sub, &input).expect("the subtraction fits"),
            Operand::Scalar(Scalar::I64(5)),
            "(10 - 3) - 2 is 5, where a right fold would answer 9"
        );
    }

    #[test]
    fn a_fold_over_one_value_returns_it_without_applying_the_operation() {
        assert_eq!(
            fold_left(BinaryOp::Sub, &[Scalar::I64(7)]).expect("a singleton cannot fail"),
            Operand::Scalar(Scalar::I64(7)),
            "a singleton fold returns its element"
        );
        assert_eq!(
            reduce(BinaryOp::Sub, &[Scalar::I64(7)]).expect("a singleton cannot fail"),
            Operand::Scalar(Scalar::I64(7)),
            "a singleton reduce returns its element"
        );
    }

    #[test]
    fn an_overflow_in_one_application_is_propagated_unchanged() {
        let input = [Scalar::I64(i64::MAX), Scalar::I64(1)];
        for result in [
            fold_left(BinaryOp::Add, &input),
            reduce(BinaryOp::Add, &input),
        ] {
            assert_eq!(
                result.expect_err("MAX + 1 leaves the I64 range").code,
                "IntegerOverflow",
                "a reducing step reports the contract's own overflow code"
            );
        }
    }

    #[test]
    fn a_null_operand_propagates_through_a_reduction() {
        assert_eq!(
            reduce(BinaryOp::Add, &[Scalar::I64(1), Scalar::Null]).expect("a null propagates"),
            Operand::Scalar(Scalar::Null),
            "a null propagates before reducing"
        );
        assert_eq!(
            fold_left(BinaryOp::Add, &[Scalar::Null, Scalar::I64(1)]).expect("a null propagates"),
            Operand::Scalar(Scalar::Null),
            "a leading null propagates"
        );
    }
}
