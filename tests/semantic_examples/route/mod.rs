//! The production adapter: what the library does with one golden case.
//!
//! The adapter is the boundary between a case and the library, and it is
//! deliberately literal. It builds the expression the case describes through the
//! public API, prepares it, takes the route *from the plan it is about to run*,
//! and executes. A refusal keeps the engine that refused and names no kernel,
//! because no plan exists to ask.
//!
//! Three rules make the observation honest:
//!
//! - The route comes from [`combobulate::PreparedPlan::route`], never from a label the adapter
//!   writes, so a substituted executor cannot pass (V15).
//! - A failure is mapped by [`combobulate::Failure::code`] and its fields, never by its rendered
//!   sentence, so the observation carries the code a caller matches on.
//! - The whole call runs under `catch_unwind`, because the test profile checks integer overflow: a
//!   seeded fault can panic in the kernel's write loop, and a panic must be reported as
//!   [`Observation::Panicked`] rather than as agreement.

use std::panic::{AssertUnwindSafe, catch_unwind};

use combobulate::{Array, ExecutorId, ExpressionError, Failure, NativeExecutor, Route, add};
use combobulate_reference::{Case, Judgement, Observed, Operand, Operation};

/// The error code a report with more than one failure is observed under.
///
/// It is deliberately not a registered code, so it can never match an
/// expectation: a route that reported two failures must not pass on its first
/// one. The count is appended so a report names what it actually saw.
const MULTIPLE_FAILURES: &str = "MultipleFailures";

/// What one route did with one case.
///
/// The four shapes are the plan's abstract observation model, kept as an enum
/// rather than derived from a pair of options: an unsupported operation has no
/// engine to blame, a refusal names one, and an executed case names the whole
/// route.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Observation {
    /// The route has no implementation for this operation yet.
    Unsupported,
    /// The expression was refused before a plan existed, by this engine.
    Refused {
        /// The engine that refused it.
        executor: ExecutorId,
        /// What it reported.
        observed: Observed,
    },
    /// A plan was prepared and executed.
    Ran {
        /// The route the library reported for the plan it ran.
        route: Route,
        /// What the execution reported.
        observed: Observed,
    },
    /// The route panicked rather than reporting a value or a failure.
    Panicked,
}

/// The route an adapter claims it will take for one case.
///
/// It is a value rather than a rendered string so the executor and the kernels
/// are compared separately: a route that ran the right engine through the wrong
/// kernel is a different defect from one that ran a different engine, and the
/// diagnostic should say which happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Declared {
    /// The engine the adapter expects to run the case.
    pub(crate) executor: ExecutorId,
    /// The kernel bodies it expects the plan's steps to dispatch to, in
    /// first-use order. A case refused at preparation has none.
    pub(crate) kernels: Vec<combobulate::KernelId>,
}

impl Declared {
    /// A declaration of `executor` and `kernels`.
    pub(crate) fn new(executor: ExecutorId, kernels: Vec<combobulate::KernelId>) -> Self {
        Self { executor, kernels }
    }

    /// The rendered form a report and a diagnostic use.
    pub(crate) fn describe(&self) -> String { render(self.executor, &self.kernels) }
}

/// Renders an executor and its kernels the way [`combobulate::Route`] does.
///
/// The harness renders a declaration through the same shape the library uses, so
/// a control can build a declaration the library could never report and the
/// mismatch diagnostic still reads consistently.
pub(crate) fn render(executor: ExecutorId, kernels: &[combobulate::KernelId]) -> String {
    if kernels.is_empty() {
        return executor.to_string();
    }
    let symbols: Vec<&str> = kernels.iter().map(|kernel| kernel.symbol()).collect();
    format!("{executor} [{}]", symbols.join(", "))
}

/// Compares an observation's reported identity with the adapter's declaration.
///
/// `None` means the identity matched, or the observation has no identity to
/// compare (an unsupported operation). `Some` is the mismatch the report records,
/// which is never a pass: a comparison of a route against a different route
/// proves nothing about the declared one (NC-3).
pub(crate) fn route_mismatch(declared: &Declared, observation: &Observation) -> Option<Judgement> {
    let reported = match observation {
        Observation::Ran { route, .. } => route.to_string(),
        Observation::Refused { executor, .. } => executor.to_string(),
        Observation::Unsupported | Observation::Panicked => return None,
    };
    let expected = declared.describe();
    if reported == expected {
        None
    } else {
        Some(Judgement::RouteMismatch {
            declared: expected,
            reported,
        })
    }
}

/// A route under test, declared and observed.
///
/// A control adapter implements this to supply a route the harness can measure;
/// the production adapter is [`NativeSequential`].
pub(crate) trait RouteUnderTest {
    /// The route this adapter claims it will take for `case`.
    fn declared(&self, case: &Case) -> Declared;

    /// What the route does with `case`.
    fn observe(&self, case: &Case) -> Observation;
}

/// The production route: the facade's native sequential engine.
pub(crate) struct NativeSequential;

impl RouteUnderTest for NativeSequential {
    /// The route the facade's `add` step is declared to take.
    ///
    /// A length disagreement is refused at preparation, so it declares the
    /// engine and no kernel; a case that can be prepared declares the one kernel
    /// the addition dispatches to.
    fn declared(&self, case: &Case) -> Declared {
        let executor = NativeExecutor::sequential().id();
        // Only an addition that prepares selects a kernel; a length
        // disagreement is refused before the schedule exists, and no other
        // operation has a route.
        let kernels = match case.operation() {
            Operation::ElementwiseAdd { lhs, rhs } if lhs.len() == rhs.len() => {
                vec![combobulate::KernelId::add()]
            }
            _ => Vec::new(),
        };
        Declared::new(executor, kernels)
    }

    fn observe(&self, case: &Case) -> Observation {
        match case.operation() {
            Operation::ElementwiseAdd { lhs, rhs } => observe_elementwise_add(lhs, rhs),
            // The facade has no route for this operation yet, so there is
            // nothing to observe. It is not a pass: the replay counts an
            // unsupported case as "reference only".
            _ => Observation::Unsupported,
        }
    }
}

/// Replays one SC-12 case through the public path.
fn observe_elementwise_add(lhs: &[i64], rhs: &[i64]) -> Observation {
    let engine = NativeExecutor::sequential();
    catch_unwind(AssertUnwindSafe(|| {
        let left = Array::from_i64(lhs.to_vec()).expr();
        let right = Array::from_i64(rhs.to_vec()).expr();
        match add().apply(&left, &right).prepare(&engine) {
            Ok(plan) => {
                let route = plan.route();
                let observed = plan.execute().map_or_else(
                    |error| observed_error(&error),
                    |array| observed_value(&array),
                );
                Observation::Ran { route, observed }
            }
            Err(error) => Observation::Refused {
                executor: engine.id(),
                observed: observed_error(&error),
            },
        }
    }))
    .unwrap_or(Observation::Panicked)
}

/// Maps a successful execution to the operand it produced.
fn observed_value(array: &Array) -> Observed {
    let values = array.as_i64_slice().map_or_else(Vec::new, <[i64]>::to_vec);
    Observed::Value(Operand::I64s(values))
}

/// Maps an `ExpressionError` to the observation the reference judges.
///
/// The code comes from [`Failure::code`], which is the stable string a caller
/// matches on, and the position from the variant's field. A rendered sentence is
/// never parsed.
///
/// An error holding more than one failure is observed under
/// [`MULTIPLE_FAILURES`], which is not a registered code, so it can never agree
/// with an expectation.
fn observed_error(error: &ExpressionError) -> Observed {
    let failures = error.failures();
    match failures {
        [single] => Observed::Error {
            code: single.code().to_owned(),
            position: failure_position(single),
        },
        _ => Observed::Error {
            code: format!("{MULTIPLE_FAILURES}({})", failures.len()),
            position: None,
        },
    }
}

/// The position a failure names, when its code carries one.
///
/// The wildcard arm is required because [`Failure`] is `#[non_exhaustive]`. A
/// failure shape this release does not know carries no position in the
/// observation, which makes it unable to agree with any expectation that names
/// one — the safe direction, because a guessed position could match by accident.
fn failure_position(failure: &Failure) -> Option<usize> {
    match failure {
        Failure::IntegerOverflow { position, .. } => Some(*position),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
