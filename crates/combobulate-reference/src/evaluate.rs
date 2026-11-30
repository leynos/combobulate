//! The single entry point that turns a case into the contract's requirement.
//!
//! [`evaluate`] is the only function that can produce a [`Verdict`] (OIB-4), and
//! OIB-3 keeps it from reading the specification at run time. It is therefore
//! the reference's whole public meaning: every contract this crate ports has one
//! arm here, and every contract it does not port falls to
//! [`Verdict::not_evaluated`] rather than to a guess.
//!
//! The dispatcher is deliberately exhaustive over [`Operation`]: a new operation
//! variant cannot be added without this match demanding an arm, so a family
//! cannot be left unsupported by omission. Only SC-12 is ported so far; the
//! remaining arms return a not-evaluated verdict and their golden cases are
//! *pending* in the replay, never counted as passing.

use crate::{
    case::{Case, Operation},
    elementwise::elementwise_add,
    scalar::Operand,
    verdict::{Expectation, Verdict},
};

/// The contract's requirement for one golden case.
///
/// ```
/// use combobulate_reference::{Case, Judgement, Observed, Operation, evaluate};
///
/// let supported = Case::new(
///     "EX89".to_owned(),
///     "SC-12".to_owned(),
///     Operation::ElementwiseAdd {
///         lhs: vec![1, 2, 3],
///         rhs: vec![10, 20, 30],
///     },
/// );
/// let unsupported = Case::new(
///     "EX21".to_owned(),
///     "SC-01".to_owned(),
///     Operation::Reduce {
///         op: combobulate_reference::BinaryOp::Sub,
///         input: Vec::new(),
///     },
/// );
/// assert!(evaluate(&supported).is_evaluated(), "SC-12 is ported");
/// assert!(!evaluate(&unsupported).is_evaluated(), "SC-01 is not");
/// assert!(matches!(
///     evaluate(&unsupported).judge(&Observed::Panicked),
///     Judgement::NotEvaluated
/// ));
/// ```
#[must_use]
pub fn evaluate(case: &Case) -> Verdict {
    match case.operation() {
        Operation::ElementwiseAdd { lhs, rhs } => evaluate_elementwise_add(lhs, rhs),
        Operation::Binary { .. }
        | Operation::Reduce { .. }
        | Operation::FoldLeft { .. }
        | Operation::Aggregate { .. }
        | Operation::Cast { .. }
        | Operation::Dispersion { .. }
        | Operation::MeanCount { .. }
        | Operation::BatchAxis { .. }
        | Operation::AtomicCommit { .. } => Verdict::not_evaluated(),
    }
}

/// SC-12's requirement for one pair of operand lanes.
///
/// The reference's failure is turned into the expectation the facade will report
/// for the same inputs: the registered code, and the position when the code
/// names one. That translation is the comparison's whole substance, so it is
/// stated in one place rather than spread across the harness.
fn evaluate_elementwise_add(lhs: &[i64], rhs: &[i64]) -> Verdict {
    match elementwise_add(lhs, rhs) {
        Ok(sums) => Verdict::new(Expectation::Value(Operand::I64s(sums))),
        Err(failure) => Verdict::new(Expectation::Error {
            code: failure.code().to_owned(),
            position: failure.position(),
        }),
    }
}
