//! SC-02's whole-cell aggregates, and SC-07's mean.
//!
//! One rule orders everything here: an identity fills an *empty* lane and is
//! never a seed. That is why the identity's dtype is checked on every path —
//! EX73 records `IdentityDtype` for a non-empty lane whose identity has the
//! wrong dtype — while the identity's *value* appears only when the lane is
//! empty.
//!
//! The null policy is applied before the emptiness test, so `sum` with
//! `skip_nulls` over `[null]` reaches the empty rule and returns the registered
//! zero (EX58), while `minimum` over the same lane reaches it and fails
//! `EmptyReduction` (EX59). Those two cases are why the order matters.

use crate::{
    binary,
    case::AggregateOp,
    failure::{ContractResult, failed},
    numeric,
    scalar::{BinaryOp, Dtype, Operand, Scalar},
};

/// The aggregate a case asks for, with its lane and modifiers.
pub(crate) struct Aggregate<'a> {
    /// Which aggregate to apply.
    pub(crate) op: AggregateOp,
    /// The lane to aggregate.
    pub(crate) input: &'a [Scalar],
    /// The dtype the lane is declared to hold.
    pub(crate) dtype: Dtype,
    /// The explicit identity recorded for an empty lane.
    pub(crate) identity: Option<Scalar>,
    /// Whether invalid cells are removed before reducing.
    pub(crate) skip_nulls: bool,
}

/// Evaluates one aggregate.
///
/// The empty lane, the mean and the reducing aggregates are decided from one
/// non-empty slice, so the "empty" and "mean" cases cannot be checked twice and
/// leave an arm no input can reach.
pub(crate) fn evaluate(aggregate: &Aggregate<'_>) -> ContractResult {
    check_identity_dtype(aggregate)?;
    let Some(values) = null_policy(aggregate.input, aggregate.skip_nulls) else {
        return Ok(Operand::Scalar(Scalar::Null));
    };
    let Some((last, rest)) = values.split_last() else {
        return empty_result(aggregate);
    };
    // The mean is not a right reduction of a binary operation: it sums and then
    // divides, so it is computed separately.
    reducer(aggregate.op).map_or_else(
        || Ok(mean(&values)),
        |reducer| reduce_with(reducer, *last, rest),
    )
}

/// The binary operation an aggregate reduces with.
const fn reducer(op: AggregateOp) -> Option<BinaryOp> {
    match op {
        AggregateOp::Sum => Some(BinaryOp::Add),
        AggregateOp::Product => Some(BinaryOp::Mul),
        AggregateOp::Any => Some(BinaryOp::Or),
        AggregateOp::All => Some(BinaryOp::And),
        AggregateOp::Minimum => Some(BinaryOp::Min),
        AggregateOp::Maximum => Some(BinaryOp::Max),
        AggregateOp::Mean => None,
    }
}

/// Requires the recorded identity to hold the aggregate's output dtype.
///
/// The check runs for every lane length, because SC-02 makes a wrong-dtype
/// identity a failure in its own right rather than only when it would be used.
fn check_identity_dtype(aggregate: &Aggregate<'_>) -> Result<(), crate::failure::ContractFailure> {
    let Some(identity) = aggregate.identity else {
        return Ok(());
    };
    // A mean's identity is the mean itself, which is an F64 whatever the lane
    // holds; every other aggregate's identity holds the lane's dtype.
    let expected = if aggregate.op == AggregateOp::Mean {
        Dtype::F64
    } else {
        aggregate.dtype
    };
    if identity.dtype() == Some(expected) {
        Ok(())
    } else {
        Err(crate::failure::ContractFailure::code("IdentityDtype"))
    }
}

/// Applies the aggregate's null policy.
///
/// `None` means a null was present and the policy propagates it, so the whole
/// aggregate is null. `Some` is the lane to reduce, possibly emptied by
/// `skip_nulls`.
fn null_policy(input: &[Scalar], skip_nulls: bool) -> Option<Vec<Scalar>> {
    if skip_nulls {
        return Some(
            input
                .iter()
                .copied()
                .filter(|value| !value.is_null())
                .collect(),
        );
    }
    if input.iter().any(|value| value.is_null()) {
        return None;
    }
    Some(input.to_vec())
}

/// The result an empty lane produces.
///
/// An explicit identity wins; otherwise a mean has none and fails
/// `EmptyMean`, and the aggregates without a registered identity fail
/// `EmptyReduction`.
fn empty_result(aggregate: &Aggregate<'_>) -> ContractResult {
    if let Some(identity) = aggregate.identity {
        return Ok(Operand::Scalar(identity));
    }
    match registered_identity(aggregate.op, aggregate.dtype) {
        Some(identity) => Ok(Operand::Scalar(identity)),
        None if aggregate.op == AggregateOp::Mean => failed("EmptyMean"),
        None => failed("EmptyReduction"),
    }
}

/// The identity SC-02 registers for an aggregate, or `None` when it has none.
fn registered_identity(op: AggregateOp, dtype: Dtype) -> Option<Scalar> {
    match (op, dtype) {
        (AggregateOp::Sum | AggregateOp::Product, Dtype::I64) => {
            Some(Scalar::I64(i64::from(op != AggregateOp::Sum)))
        }
        (AggregateOp::Sum, Dtype::F64) => Some(Scalar::F64(numeric::ZERO_BITS)),
        (AggregateOp::Product, Dtype::F64) => Some(Scalar::F64(numeric::from_bool(true))),
        (AggregateOp::Any, _) => Some(Scalar::Bool(false)),
        (AggregateOp::All, _) => Some(Scalar::Bool(true)),
        // Minimum, maximum and mean have no registered identity; SC-02 says so
        // explicitly.
        _ => None,
    }
}

/// Reduces a non-empty lane with the aggregate's binary operation, right
/// associated.
///
/// The lane arrives as its last element plus the rest, so the function cannot be
/// called on an empty lane and needs no failure arm for one. A failure from a
/// single application is propagated unchanged: an overflow stays an overflow and
/// a dtype mismatch stays a dtype mismatch, rather than being flattened into one
/// code the contract did not ask for.
fn reduce_with(reducer: BinaryOp, last: Scalar, rest: &[Scalar]) -> ContractResult {
    let mut accumulator = last;
    for value in rest.iter().rev() {
        accumulator = binary::scalar_of(&binary::evaluate(reducer, *value, accumulator)?)?;
    }
    Ok(Operand::Scalar(accumulator))
}

/// SC-07's mean: convert each value to F64, right-sum, then divide by the
/// count.
///
/// The count is converted once and is exact because SC-07 bounds it at `2^53`.
fn mean(values: &[Scalar]) -> Operand {
    let converted: Vec<Scalar> = values
        .iter()
        .map(|value| Scalar::F64(numeric::as_f64_bits(*value)))
        .collect();
    let sum = right_sum(&converted);
    let count = numeric::from_count(values.len());
    Operand::Scalar(Scalar::F64(numeric::div(sum, count)))
}

/// The right-associated sum of F64 values, as a bit pattern.
///
/// `right_sum` is stated separately from the aggregate path because the mean
/// performs the sum over converted values and must not round-trip through the
/// generic reducer.
///
/// The lane is walked from its last element backwards, because SC-07 and SC-11
/// state a *right* sum. Walking forwards would group the additions to the left,
/// which IEEE rounding distinguishes: `[1e16, -1e16, 1.0]` sums to `0.0` on the
/// right and to `1.0` on the left.
fn right_sum(values: &[Scalar]) -> u64 {
    let mut accumulator = numeric::ZERO_BITS;
    let mut first = true;
    for value in values.iter().rev() {
        let bits = numeric::as_f64_bits(*value);
        accumulator = if first {
            first = false;
            bits
        } else {
            numeric::add(bits, accumulator)
        };
    }
    accumulator
}

#[cfg(test)]
mod tests {
    //! The aggregate branches the golden cases do not reach.
    //!
    //! SC-02 registers an identity per aggregate, and the golden cases pin only
    //! some of them. These rows cover the rest: the product's two identities,
    //! `any` and `all` over a non-empty lane, a mean over I64 values, and the
    //! maximum, which no recorded case reduces with.

    use super::{Aggregate, evaluate};
    use crate::{
        case::AggregateOp,
        scalar::{Dtype, Operand, Scalar},
    };

    /// Evaluates one aggregate of I64 values with no identity and no skip.
    fn of(op: AggregateOp, values: &[i64]) -> Result<Operand, crate::failure::ContractFailure> {
        evaluate(&Aggregate {
            op,
            input: &values.iter().copied().map(Scalar::I64).collect::<Vec<_>>(),
            dtype: Dtype::I64,
            identity: None,
            skip_nulls: false,
        })
    }

    #[test]
    fn a_product_reduces_with_multiplication() {
        assert_eq!(
            of(AggregateOp::Product, &[2, 3, 4]).expect("the product fits"),
            Operand::Scalar(Scalar::I64(24)),
            "the product multiplies the lane rather than summing it"
        );
    }

    #[test]
    fn a_maximum_reduces_with_the_maximum_operation() {
        assert_eq!(
            of(AggregateOp::Maximum, &[2, 9, 4]).expect("a maximum over I64 values is defined"),
            Operand::Scalar(Scalar::I64(9)),
            "the maximum keeps the largest element, not the last"
        );
    }

    #[test]
    fn an_empty_product_is_one_and_an_empty_sum_is_zero() {
        assert_eq!(
            of(AggregateOp::Product, &[]).expect("the registered identity applies"),
            Operand::Scalar(Scalar::I64(1))
        );
        assert_eq!(
            of(AggregateOp::Sum, &[]).expect("the registered identity applies"),
            Operand::Scalar(Scalar::I64(0))
        );
    }

    #[test]
    fn any_and_all_reduce_over_a_non_empty_boolean_lane() {
        let aggregate = |op: AggregateOp, values: &[bool]| {
            evaluate(&Aggregate {
                op,
                input: &values.iter().copied().map(Scalar::Bool).collect::<Vec<_>>(),
                dtype: Dtype::Bool,
                identity: None,
                skip_nulls: false,
            })
        };
        assert_eq!(
            aggregate(AggregateOp::Any, &[false, true]).expect("any reduces"),
            Operand::Scalar(Scalar::Bool(true))
        );
        assert_eq!(
            aggregate(AggregateOp::All, &[true, false]).expect("all reduces"),
            Operand::Scalar(Scalar::Bool(false))
        );
        assert_eq!(
            aggregate(AggregateOp::Any, &[]).expect("the registered identity applies"),
            Operand::Scalar(Scalar::Bool(false))
        );
        assert_eq!(
            aggregate(AggregateOp::All, &[]).expect("the registered identity applies"),
            Operand::Scalar(Scalar::Bool(true))
        );
    }

    #[test]
    fn an_empty_f64_product_is_one() {
        assert_eq!(
            evaluate(&Aggregate {
                op: AggregateOp::Product,
                input: &[],
                dtype: Dtype::F64,
                identity: None,
                skip_nulls: false,
            })
            .expect("the registered identity applies"),
            Operand::Scalar(Scalar::F64(crate::numeric::from_bool(true))),
            "an empty F64 product is 1.0, not 1"
        );
    }

    #[test]
    fn a_mean_sums_from_the_right_so_rounding_matches_the_contract() {
        // 1e16 + (-1e16 + 1.0) is 0.0; the left grouping (1e16 + -1e16) + 1.0
        // is 1.0, and a mean of 1/3 instead of 0 is the visible difference.
        let input = [
            Scalar::F64(crate::numeric::bits_of(1e16)),
            Scalar::F64(crate::numeric::bits_of(-1e16)),
            Scalar::F64(crate::numeric::bits_of(1.0)),
        ];
        assert_eq!(
            evaluate(&Aggregate {
                op: AggregateOp::Mean,
                input: &input,
                dtype: Dtype::F64,
                identity: None,
                skip_nulls: false,
            })
            .expect("the mean of a finite lane is finite"),
            Operand::Scalar(Scalar::F64(crate::numeric::bits_of(0.0))),
            "SC-07 states a right sum, and the two groupings differ here"
        );
    }

    #[test]
    fn a_mean_over_i64_values_converts_before_dividing() {
        assert_eq!(
            of(AggregateOp::Mean, &[1, 2, 4]).expect("the mean is exact here"),
            Operand::Scalar(Scalar::F64(crate::numeric::bits_of(7.0 / 3.0))),
            "the mean sums in F64 and divides by the count"
        );
    }

    #[test]
    fn a_mean_over_booleans_converts_each_value() {
        let input = [Scalar::Bool(true), Scalar::Bool(false)];
        assert_eq!(
            evaluate(&Aggregate {
                op: AggregateOp::Mean,
                input: &input,
                dtype: Dtype::Bool,
                identity: None,
                skip_nulls: false,
            })
            .expect("a mean over booleans is defined by conversion"),
            Operand::Scalar(Scalar::F64(crate::numeric::bits_of(0.5)))
        );
    }

    #[test]
    fn a_mean_whose_identity_is_an_f64_is_accepted_whatever_the_lane_dtype() {
        // SC-02 checks the identity against the output dtype, and a mean's
        // output is always F64.
        assert_eq!(
            evaluate(&Aggregate {
                op: AggregateOp::Mean,
                input: &[],
                dtype: Dtype::I64,
                identity: Some(Scalar::F64(crate::numeric::bits_of(9.0))),
                skip_nulls: false,
            })
            .expect("an F64 identity matches the mean's output dtype"),
            Operand::Scalar(Scalar::F64(crate::numeric::bits_of(9.0)))
        );
    }

    #[test]
    fn an_identity_of_the_lane_dtype_is_accepted_for_the_other_aggregates() {
        assert_eq!(
            evaluate(&Aggregate {
                op: AggregateOp::Sum,
                input: &[],
                dtype: Dtype::I64,
                identity: Some(Scalar::I64(5)),
                skip_nulls: false,
            })
            .expect("an I64 identity matches an I64 sum"),
            Operand::Scalar(Scalar::I64(5))
        );
    }
}
