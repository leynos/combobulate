//! Which engine, and which kernel bodies, a prepared plan actually uses.
//!
//! A differential test that compares two implementations is only evidence if it
//! knows *which* implementation each side is. A harness that labelled its own
//! routes could compare a fallback against itself and report agreement; taking
//! the label from the library removes that possibility (TDD §14, V15).
//!
//! The route is derived from the schedule that will run, not from a table
//! beside it: [`PreparedPlan::route`] reads the same `steps` that
//! [`PreparedPlan::execute`] hands to the engine, and [`kernel_of`] is an
//! exhaustive match over the step kinds, so a new step cannot be added without
//! the route learning about it.
//!
//! This is deliberately a small observation, not an explanation. E006's
//! `.explain()` will add per-step detail; what is here is the part a harness
//! needs to know which body it is measuring.

use core::fmt::{self, Display, Formatter};

use crate::{expr::OperationId, plan::Step};

/// Which engine prepared, refused or ran a plan.
///
/// The names are stable labels rather than `Debug` output: a report, a
/// snapshot, and a test all read the same string, so a renamed variant cannot
/// silently change what a record says ran.
///
/// ```
/// use combobulate::{ExecutorId, NativeExecutor};
///
/// assert_eq!(
///     NativeExecutor::sequential().id(),
///     ExecutorId::NativeSequential,
///     "the only engine this release has"
/// );
/// assert_eq!(
///     ExecutorId::NativeSequential.name(),
///     "native.sequential",
///     "the label is stable across releases"
/// );
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExecutorId {
    /// The engine that evaluates a schedule step by step, in order.
    NativeSequential,
}

impl ExecutorId {
    /// The stable label this engine is reported under.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::NativeSequential => "native.sequential",
        }
    }
}

impl Display for ExecutorId {
    /// Renders the engine's stable label, e.g. `native.sequential`.
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result { formatter.write_str(self.name()) }
}

/// One kernel body a plan's steps dispatch to.
///
/// The symbol is the kernel function's crate path, which is the identity the
/// Verus provenance record binds (V14): a route report and the proof record
/// name the same body, so a report cannot claim a verified kernel the
/// executable does not call. It may change before 1.0, which is why it is
/// exposed as a string the caller reads rather than parsed.
///
/// ```
/// use combobulate::KernelId;
///
/// let symbol = KernelId::add().symbol();
/// assert_eq!(
///     symbol, "combobulate_kernel::elementwise_add::add_i64_into",
///     "an addition step names the verified kernel it dispatches to"
/// );
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KernelId {
    /// The operation whose steps this body implements.
    operation: OperationId,
    /// The crate path of the kernel function.
    symbol: &'static str,
}

impl KernelId {
    /// The body the catalogue's `add` entry dispatches to.
    ///
    /// It is a `const` beside [`crate::plan::dispatch_add`] so the two cannot
    /// name different functions without failing the unit test that compares
    /// this symbol with the Verus provenance record.
    pub(crate) const ADD: Self = Self {
        operation: OperationId::ADD,
        symbol: "combobulate_kernel::elementwise_add::add_i64_into",
    };

    /// The verified elementwise addition kernel.
    #[must_use]
    pub const fn add() -> Self { Self::ADD }

    /// The operation whose steps this body implements.
    #[must_use]
    pub const fn operation(self) -> OperationId { self.operation }

    /// The crate path of the kernel function.
    #[must_use]
    pub const fn symbol(self) -> &'static str { self.symbol }
}

impl Display for KernelId {
    /// Renders the kernel's symbol, e.g. `combobulate_kernel::…::add_i64_into`.
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result { formatter.write_str(self.symbol) }
}

/// The route a prepared plan takes.
///
/// It names the engine that will run the plan and the distinct kernel bodies
/// its steps dispatch to, in first-use order. An input-only plan has no kernel,
/// which is a fact about the plan rather than a missing answer.
///
/// ```
/// use combobulate::{Array, NativeExecutor, add};
///
/// let xs = Array::from_i64(vec![1, 2, 3]).expr();
/// let plan = add()
///     .apply(&xs, &xs)
///     .prepare(&NativeExecutor::sequential())
///     .expect("equal shapes agree");
/// let route = plan.route();
/// assert_eq!(route.executor().name(), "native.sequential");
/// assert_eq!(
///     route.kernels().len(),
///     1,
///     "one addition step dispatches to one kernel body"
/// );
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    /// The engine that prepared and will run the plan.
    executor: ExecutorId,
    /// The distinct kernel bodies, in first-use order.
    kernels: Box<[KernelId]>,
}

impl Route {
    /// The engine that prepared and will run the plan.
    #[must_use]
    pub const fn executor(&self) -> ExecutorId { self.executor }

    /// The distinct kernel bodies the plan's steps dispatch to.
    ///
    /// They appear in first-use order without duplicates, so a plan with two
    /// additions reports one kernel and a plan with none reports an empty
    /// slice.
    #[must_use]
    pub fn kernels(&self) -> &[KernelId] { &self.kernels }
}

impl Display for Route {
    /// Renders the executor and its kernels, e.g. `native.sequential [k1, k2]`.
    ///
    /// A route with no kernel renders as the executor alone, because an empty
    /// pair of brackets would suggest a kernel it does not have.
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.executor.name())?;
        if self.kernels.is_empty() {
            return Ok(());
        }
        formatter.write_str(" [")?;
        for (index, kernel) in self.kernels.iter().enumerate() {
            if index > 0 {
                formatter.write_str(", ")?;
            }
            formatter.write_str(kernel.symbol())?;
        }
        formatter.write_str("]")
    }
}

/// Builds the route a plan with these steps takes on `executor`.
///
/// The kernels are collected in first-use order without duplicates by
/// [`kernel_of`], so this is the one place the schedule becomes a route.
pub(super) fn route_of(executor: ExecutorId, steps: &[Step]) -> Route {
    let mut kernels: Vec<KernelId> = Vec::new();
    for kernel in steps.iter().filter_map(kernel_of) {
        if !kernels.contains(&kernel) {
            kernels.push(kernel);
        }
    }
    Route {
        executor,
        kernels: kernels.into_boxed_slice(),
    }
}

/// The kernel body one step dispatches to, if it dispatches to any.
///
/// The match is exhaustive over [`Step`], and it sits beside the engine's own
/// `run` match so a new step variant must be given a kernel here at the same
/// time as it is given an execution there. No machine check proves the two
/// agree (AXIOM-6); their proximity and the route unit tests are what keep them
/// in step.
pub(super) const fn kernel_of(step: &Step) -> Option<KernelId> {
    match step {
        Step::Input(_) => None,
        Step::Add { .. } => Some(KernelId::ADD),
    }
}

#[cfg(test)]
mod tests;
