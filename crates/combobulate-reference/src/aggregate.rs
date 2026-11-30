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
pub(crate) fn evaluate(aggregate: &Aggregate<'_>) -> ContractResult {
    check_identity_dtype(aggregate)?;
    let Some(values) = null_policy(aggregate.input, aggregate.skip_nulls) else {
        return Ok(Operand::Scalar(Scalar::Null));
    };
    if values.is_empty() {
        return empty_result(aggregate);
    }
    if aggregate.op == AggregateOp::Mean {
        return Ok(mean(&values));
    }
    reduce_with(aggregate.op, &values)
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
        // The mean is not a right reduction of a binary operation: it sums and
        // then divides, so it is computed separately.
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
/// A failure from one application is propagated unchanged: an overflow stays an
/// overflow and a dtype mismatch stays a dtype mismatch, rather than being
/// flattened into one code the contract did not ask for.
fn reduce_with(op: AggregateOp, values: &[Scalar]) -> ContractResult {
    let Some(reducer) = reducer(op) else {
        return failed("EmptyReduction");
    };
    let Some((last, rest)) = values.split_last() else {
        return failed("EmptyReduction");
    };
    let mut accumulator = *last;
    for value in rest.iter().rev() {
        accumulator = operand_scalar(&binary::evaluate(reducer, *value, accumulator)?)?;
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
        .map(|value| Scalar::F64(to_f64_bits(*value)))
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
fn right_sum(values: &[Scalar]) -> u64 {
    let mut accumulator = numeric::ZERO_BITS;
    let mut first = true;
    for value in values {
        let bits = to_f64_bits(*value);
        accumulator = if first {
            first = false;
            bits
        } else {
            numeric::add(bits, accumulator)
        };
    }
    accumulator
}

/// The F64 bit pattern a scalar contributes to a mean.
///
/// A null cannot reach here: the null policy has already run.
const fn to_f64_bits(value: Scalar) -> u64 {
    match value {
        Scalar::F64(bits) => bits,
        Scalar::I64(number) => numeric::from_i64(number),
        Scalar::Bool(flag) => numeric::from_bool(flag),
        Scalar::Null => numeric::ZERO_BITS,
    }
}

/// Unwraps a scalar operand, which every binary operation returns.
const fn operand_scalar(operand: &Operand) -> Result<Scalar, crate::failure::ContractFailure> {
    match operand {
        Operand::Scalar(value) => Ok(*value),
        Operand::I64s(_) => Err(crate::failure::ContractFailure::code("DtypeMismatch")),
    }
}
