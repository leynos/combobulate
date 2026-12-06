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
/// assert!(
///     matches!(
///         verdict.judge(&Observed::error_at("IntegerOverflow", 1)),
///         Judgement::Agrees
///     ),
///     "the expected position is the one the route reported"
/// );
/// assert!(
///     matches!(
///         verdict.judge(&Observed::error_at("IntegerOverflow", 0)),
///         Judgement::ErrorMismatch { .. }
///     ),
///     "a different position must not agree"
/// );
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

#[cfg(test)]
mod tests {
    //! Rendering, over every observation and scalar shape.
    //!
    //! A report line is what a reader sees, so each variant has a pinned
    //! rendering. The scalar cases matter because a signed zero and a NaN carry
    //! no printable decimal that distinguishes them, which is why they render as
    //! their bit pattern.

    use super::Observed;
    use crate::scalar::{Operand, Scalar};

    #[test]
    fn a_failure_renders_its_code_and_optional_position() {
        assert_eq!(
            Observed::error("ShapeAgreement").to_string(),
            "ShapeAgreement",
            "a code without a position renders alone"
        );
        assert_eq!(
            Observed::error_at("IntegerOverflow", 7).to_string(),
            "IntegerOverflow at 7",
            "a position renders after the code"
        );
    }

    #[test]
    fn a_panic_renders_as_its_own_word() {
        assert_eq!(
            Observed::Panicked.to_string(),
            "panicked",
            "a panic renders as its own word"
        );
    }

    #[test]
    fn a_lane_renders_as_its_values() {
        assert_eq!(
            Observed::Value(Operand::I64s(vec![11, 22, 33])).to_string(),
            "[11, 22, 33]",
            "a lane renders its values"
        );
    }

    #[test]
    fn every_scalar_renders_distinguishably() {
        let cases = [
            (Scalar::Null, "null"),
            (Scalar::Bool(true), "Bool(true)"),
            (Scalar::Bool(false), "Bool(false)"),
            (Scalar::I64(-3), "I64(-3)"),
            (Scalar::F64(0), "F64(0x0000000000000000)"),
            (
                Scalar::F64(0x8000_0000_0000_0000),
                "F64(0x8000000000000000)",
            ),
        ];
        for (scalar, expected) in cases {
            assert_eq!(
                Observed::Value(Operand::Scalar(scalar)).to_string(),
                expected,
                "each scalar shape must render in a form that distinguishes it"
            );
        }
    }
}
