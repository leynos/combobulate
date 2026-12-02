//! What the contracts require of a case, and how an observation is judged.
//!
//! A [`Verdict`] is the *expected* side of every comparison the harness makes.
//! It carries a private expectation and has no public constructor, so only
//! [`crate::evaluate`] can produce one (OIB-4). The harness therefore cannot
//! build an "expected" value from a route's output, which is what stops a
//! shared faulty body from becoming the oracle by accident.
//!
//! Evaluation is exhaustive: every operation a case can name has a verdict, and
//! that verdict always states either the value the contract requires or the
//! failure it requires. There is no "not evaluated" outcome that could pass by
//! default.

use core::fmt::{self, Display, Formatter};

use crate::{
    observed::{Observed, write_operand},
    scalar::Operand,
};

/// What a contract requires a case to produce.
///
/// Private to the crate: the only way a caller meets one is through a
/// [`Verdict`], and the only way a verdict is made is [`crate::evaluate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Expectation {
    /// The case's contract requires this value.
    Value(Operand),
    /// The case's contract requires this failure.
    Error {
        /// The registered error code the contract requires.
        code: String,
        /// The position the contract requires, when it names one.
        position: Option<usize>,
    },
}

/// The contract's requirement for one case.
///
/// The type is opaque, as OIB-4 requires: it is met by evaluating a case, never
/// by constructing one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// What the contract requires.
    expectation: Expectation,
}

impl Verdict {
    /// Wraps the requirement a contract states for a case.
    ///
    /// Crate-private on purpose: this is the constructor OIB-4 keeps out of the
    /// public surface.
    pub(crate) const fn new(expectation: Expectation) -> Self { Self { expectation } }

    /// Compares what a route reported with what the contract requires.
    ///
    /// An observed failure agrees only when its code *and* its position both
    /// match, so a route reporting two failures cannot pass on its first one.
    ///
    /// ```
    /// use combobulate_reference::{Case, Judgement, Observed, Operand, Operation, evaluate};
    ///
    /// let case = Case::new(
    ///     "EX90".to_owned(),
    ///     "SC-12".to_owned(),
    ///     Operation::ElementwiseAdd {
    ///         lhs: Vec::new(),
    ///         rhs: Vec::new(),
    ///     },
    /// );
    /// let verdict = evaluate(&case);
    /// assert!(
    ///     matches!(
    ///         verdict.judge(&Observed::Value(Operand::I64s(Vec::new()))),
    ///         Judgement::Agrees
    ///     ),
    ///     "two empty lanes sum to the empty lane, so the judgement must agree"
    /// );
    /// assert!(
    ///     matches!(verdict.judge(&Observed::Panicked), Judgement::Panicked),
    ///     "a panic is never an agreement, whatever the contract requires"
    /// );
    /// ```
    #[must_use]
    pub fn judge(&self, observed: &Observed) -> Judgement {
        match (&self.expectation, observed) {
            (_, Observed::Panicked) => Judgement::Panicked,
            (Expectation::Value(expected), Observed::Value(actual)) => {
                value_judgement(expected, actual)
            }
            (Expectation::Value(expected), Observed::Error { code, position }) => {
                Judgement::ErrorWhereValueExpected {
                    expected: expected.clone(),
                    code: code.clone(),
                    position: *position,
                }
            }
            (Expectation::Error { code, position }, Observed::Value(actual)) => {
                Judgement::ValueWhereErrorExpected {
                    expected_code: code.clone(),
                    expected_position: *position,
                    actual: actual.clone(),
                }
            }
            (
                Expectation::Error { code, position },
                Observed::Error {
                    code: actual_code,
                    position: actual_position,
                },
            ) => error_judgement(
                (code.as_str(), *position),
                (actual_code.as_str(), *actual_position),
            ),
        }
    }
}

/// Judges two values against one another, by exact equality of representation.
fn value_judgement(expected: &Operand, actual: &Operand) -> Judgement {
    if expected == actual {
        Judgement::Agrees
    } else {
        Judgement::ValueMismatch {
            expected: expected.clone(),
            actual: actual.clone(),
        }
    }
}

/// Judges two reported failures against one another.
///
/// Code and position must both match. The position comparison is an ordinary
/// `Option` comparison, so an expectation without a position agrees only with an
/// observation that also carries none.
fn error_judgement(
    (expected_code, expected_position): (&str, Option<usize>),
    (actual_code, actual_position): (&str, Option<usize>),
) -> Judgement {
    if expected_code == actual_code && expected_position == actual_position {
        Judgement::Agrees
    } else {
        Judgement::ErrorMismatch {
            expected_code: expected_code.to_owned(),
            expected_position,
            actual_code: actual_code.to_owned(),
            actual_position,
        }
    }
}

/// How an observation stands against the contract's requirement.
///
/// [`Judgement::Agrees`] is the only passing outcome. Every other variant names
/// what disagreed, so a failing case reports the defect rather than merely
/// failing, and so a control can assert the *kind* of failure it caused.
///
/// [`Judgement::RouteMismatch`] is produced by the harness's route comparison
/// rather than by [`Verdict::judge`]; it lives in this vocabulary so a report
/// has one set of names for every reason a case can fail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Judgement {
    /// The observation is exactly what the contract requires.
    Agrees,
    /// Both sides produced a value, and they differ.
    ValueMismatch {
        /// The value the contract requires.
        expected: Operand,
        /// The value the route produced.
        actual: Operand,
    },
    /// The contract requires a value and the route reported a failure.
    ErrorWhereValueExpected {
        /// The value the contract requires.
        expected: Operand,
        /// The code the route reported instead of a value.
        code: String,
        /// The position the route's failure named, if any.
        position: Option<usize>,
    },
    /// The contract requires a failure and the route produced a value.
    ValueWhereErrorExpected {
        /// The code the contract requires.
        expected_code: String,
        /// The position the contract requires, if any.
        expected_position: Option<usize>,
        /// The value the route produced instead of the required failure.
        actual: Operand,
    },
    /// Both sides reported a failure, and the code or position differs.
    ErrorMismatch {
        /// The code the contract requires.
        expected_code: String,
        /// The position the contract requires, if any.
        expected_position: Option<usize>,
        /// The code the route reported.
        actual_code: String,
        /// The position the route's failure named, if any.
        actual_position: Option<usize>,
    },
    /// The route panicked instead of reporting a value or a failure.
    ///
    /// A panic is never an agreement, even when the contract requires a
    /// failure: the contract requires a *reported* failure, and a panic carries
    /// no code a caller could match on.
    Panicked,
    /// The route reported a different identity from the one the harness declared
    /// for it, so the comparison proves nothing about the declared route.
    RouteMismatch {
        /// The route the adapter declared it would take.
        declared: String,
        /// The route the library reported for the plan it ran.
        reported: String,
    },
}

impl Judgement {
    /// Whether this judgement is an agreement.
    #[must_use]
    pub const fn is_agreement(&self) -> bool { matches!(self, Self::Agrees) }
}

impl Display for Judgement {
    /// Names the judgement as a report states it.
    ///
    /// Each variant that carries evidence renders through its own helper, so a
    /// reader can see one reason per function rather than one long match with
    /// several interleaved write calls.
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Agrees => formatter.write_str("agrees"),
            Self::ValueMismatch { expected, actual } => {
                write_value_mismatch(formatter, expected, actual)
            }
            Self::ErrorWhereValueExpected {
                expected,
                code,
                position,
            } => write_error_where_value(formatter, expected, code, *position),
            Self::ValueWhereErrorExpected {
                expected_code,
                expected_position,
                actual,
            } => {
                write!(
                    formatter,
                    "ValueWhereErrorExpected: expected {expected_code}"
                )?;
                write_position(formatter, *expected_position)?;
                formatter.write_str(", got ")?;
                write_operand(formatter, actual)
            }
            Self::ErrorMismatch {
                expected_code,
                expected_position,
                actual_code,
                actual_position,
            } => write_error_mismatch(
                formatter,
                (expected_code, *expected_position),
                (actual_code, *actual_position),
            ),
            Self::Panicked => formatter.write_str("Panicked"),
            Self::RouteMismatch { declared, reported } => {
                write!(
                    formatter,
                    "RouteMismatch: declared {declared}, reported {reported}"
                )
            }
        }
    }
}

/// Renders a case where both sides produced a value.
fn write_value_mismatch(
    formatter: &mut Formatter<'_>,
    expected: &Operand,
    actual: &Operand,
) -> fmt::Result {
    formatter.write_str("ValueMismatch: expected ")?;
    write_operand(formatter, expected)?;
    formatter.write_str(", got ")?;
    write_operand(formatter, actual)
}

/// Renders a case where the route failed but the contract required a value.
fn write_error_where_value(
    formatter: &mut Formatter<'_>,
    expected: &Operand,
    code: &str,
    position: Option<usize>,
) -> fmt::Result {
    formatter.write_str("ErrorWhereValueExpected: expected ")?;
    write_operand(formatter, expected)?;
    write!(formatter, ", got {code}")?;
    write_position(formatter, position)
}

/// Renders a case where both sides failed but the failures differ.
fn write_error_mismatch(
    formatter: &mut Formatter<'_>,
    (expected_code, expected_position): (&str, Option<usize>),
    (actual_code, actual_position): (&str, Option<usize>),
) -> fmt::Result {
    write!(formatter, "ErrorMismatch: expected {expected_code}")?;
    write_position(formatter, expected_position)?;
    write!(formatter, ", got {actual_code}")?;
    write_position(formatter, actual_position)
}

/// Appends ` at N` when a failure names a position.
fn write_position(formatter: &mut Formatter<'_>, position: Option<usize>) -> fmt::Result {
    position.map_or(Ok(()), |index| write!(formatter, " at {index}"))
}

#[cfg(test)]
mod tests;
