//! What a route reported for one case, and how it stands against a verdict.
//!
//! A route either produced a value, refused before producing one, or panicked.
//! The three stay apart because the judgement treats them differently: a panic
//! never agrees, and a refusal is correct only when the contract asked for one.
//!
//! [`Verdict::judge`] is the whole comparison, and it is deliberately strict. An
//! observed error agrees only when it carries exactly the expected code and
//! position, so a route reporting two failures cannot pass on its first one. F64
//! values compare by bit pattern, so a signed zero or a NaN payload is never
//! hidden by a numeric comparison.

use core::fmt::{self, Display, Formatter};

use crate::scalar::{Operand, Scalar};

/// What a route reported for one case.
///
/// ```
/// use combobulate_reference::{Judgement, Observed, Operand, evaluate};
///
/// let case = combobulate_reference::Case::new(
///     "EX92".to_owned(),
///     "SC-12".to_owned(),
///     combobulate_reference::Operation::ElementwiseAdd {
///         lhs: vec![0, i64::MAX],
///         rhs: vec![0, 1],
///     },
/// );
/// let verdict = evaluate(&case);
/// assert!(matches!(
///     verdict.judge(&Observed::error_at("IntegerOverflow", 1)),
///     Judgement::Agrees
/// ));
/// assert!(matches!(
///     verdict.judge(&Observed::error_at("IntegerOverflow", 0)),
///     Judgement::ErrorMismatch { .. }
/// ));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Observed {
    /// The route produced a value.
    Value(Operand),
    /// The route reported a failure with this registered code, optionally
    /// naming the position it failed at.
    Error {
        /// The registered error code the route reported.
        code: String,
        /// The position the failure names, when the code carries one.
        position: Option<usize>,
    },
    /// The route panicked rather than reporting a value or a failure.
    Panicked,
}

impl Observed {
    /// An observed failure carrying `code` and no position.
    #[must_use]
    pub fn error(code: &str) -> Self {
        Self::Error {
            code: code.to_owned(),
            position: None,
        }
    }

    /// An observed failure carrying `code` and the position it names.
    #[must_use]
    pub fn error_at(code: &str, position: usize) -> Self {
        Self::Error {
            code: code.to_owned(),
            position: Some(position),
        }
    }
}

impl Display for Observed {
    /// Renders the observation for a report, e.g. `IntegerOverflow at 1`.
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Value(operand) => write_operand(formatter, operand),
            Self::Error { code, position } => match position {
                Some(index) => write!(formatter, "{code} at {index}"),
                None => formatter.write_str(code),
            },
            Self::Panicked => formatter.write_str("panicked"),
        }
    }
}

/// Renders one operand for a report, e.g. `[11, 22, 33]`.
pub(crate) fn write_operand(formatter: &mut Formatter<'_>, operand: &Operand) -> fmt::Result {
    match operand {
        Operand::Scalar(scalar) => write_scalar(formatter, *scalar),
        Operand::I64s(values) => write!(formatter, "{values:?}"),
    }
}

/// Renders one scalar for a report, e.g. `F64(0x8000000000000000)`.
fn write_scalar(formatter: &mut Formatter<'_>, scalar: Scalar) -> fmt::Result {
    match scalar {
        Scalar::Null => formatter.write_str("null"),
        Scalar::Bool(value) => write!(formatter, "Bool({value})"),
        Scalar::I64(value) => write!(formatter, "I64({value})"),
        Scalar::F64(bits) => write!(formatter, "F64(0x{bits:016x})"),
    }
}
