//! The single entry point that turns a case into the contract's requirement.
//!
//! [`evaluate`] is the only function that can produce a [`Verdict`] (OIB-4), and
//! OIB-3 keeps it from reading the specification at run time. It is therefore
//! the reference's whole public meaning: every operation a case can name has one
//! arm here, and the verdict always states either the required value or the
//! required failure.
//!
//! The dispatcher is exhaustive over [`Operation`], so a new operation variant
//! cannot be added without this match demanding an arm. No arm can leave the
//! expectation unstated: there is no `NotEvaluated` verdict to fall back on.

use crate::{
    aggregate::{self, Aggregate},
    binary,
    case::{Case, Operation},
    cast,
    elementwise,
    failure::ContractFailure,
    reduce,
    scalar::Operand,
    statistics::{self, Dispersion},
    structure,
    verdict::{Expectation, Verdict},
};

/// The contract's requirement for one golden case.
///
/// ```
/// use combobulate_reference::{Case, Judgement, Observed, Operand, Operation, evaluate};
///
/// let supported = Case::new(
///     "EX89".to_owned(),
///     "SC-12".to_owned(),
///     Operation::ElementwiseAdd {
///         lhs: vec![1, 2, 3],
///         rhs: vec![10, 20, 30],
///     },
/// );
/// assert!(
///     matches!(
///         evaluate(&supported).judge(&Observed::Value(Operand::I64s(vec![11, 22, 33]))),
///         Judgement::Agrees
///     ),
///     "the pointwise sum is the value the contract requires"
/// );
/// assert!(
///     matches!(
///         evaluate(&supported).judge(&Observed::Panicked),
///         Judgement::Panicked
///     ),
///     "a panic is never an agreement"
/// );
/// ```
#[must_use]
pub fn evaluate(case: &Case) -> Verdict {
    match case.operation() {
        Operation::ElementwiseAdd { lhs, rhs } => evaluate_elementwise_add(lhs, rhs),
        Operation::Binary { op, lhs, rhs } => from_result(binary::evaluate(*op, *lhs, *rhs)),
        Operation::Reduce { op, input } => from_result(reduce::reduce(*op, input)),
        Operation::FoldLeft { op, input } => from_result(reduce::fold_left(*op, input)),
        Operation::Aggregate {
            op,
            input,
            dtype,
            identity,
            skip_nulls,
        } => from_result(aggregate::evaluate(&Aggregate {
            op: *op,
            input,
            dtype: *dtype,
            identity: *identity,
            skip_nulls: *skip_nulls,
        })),
        Operation::Cast { value, target } => from_result(cast::evaluate(*value, *target)),
        Operation::Dispersion {
            is_deviation,
            input,
            ddof,
            skip_nulls,
        } => from_result(statistics::evaluate(&Dispersion {
            input,
            ddof: *ddof,
            skip_nulls: *skip_nulls,
            is_deviation: *is_deviation,
        })),
        Operation::MeanCount { count } => from_result(statistics::mean_count(*count)),
        Operation::BatchAxis { shape, axis } => from_result(structure::batch_axis(shape, *axis)),
        Operation::AtomicCommit {
            destination,
            output,
            fail_at,
        } => Verdict::new(Expectation::Value(structure::atomic_commit(
            destination,
            output,
            *fail_at,
        ))),
    }
}

/// Turns a contract result into the expectation it states.
fn from_result(result: Result<Operand, ContractFailure>) -> Verdict {
    match result {
        Ok(operand) => Verdict::new(Expectation::Value(operand)),
        Err(failure) => Verdict::new(Expectation::Error {
            code: failure.code.to_owned(),
            position: failure.position,
        }),
    }
}

/// SC-12's requirement for one pair of operand lanes.
///
/// The reference's failure is turned into the expectation the facade reports for
/// the same inputs: the registered code, and the position when the code names
/// one. That translation is the comparison's whole substance, so it is stated in
/// one place rather than spread across the harness.
fn evaluate_elementwise_add(lhs: &[i64], rhs: &[i64]) -> Verdict {
    from_result(
        elementwise::elementwise_add(lhs, rhs)
            .map(Operand::I64s)
            .map_err(|failure| ContractFailure {
                code: failure.code(),
                position: failure.position(),
            }),
    )
}
