//! The failures a contract can require, as an internal result type.
//!
//! Each evaluator returns `Result<Operand, ContractFailure>` so a contract's
//! error path is an ordinary value rather than a panic. [`crate::evaluate`]
//! turns one into the [`crate::Expectation`] the harness judges against.
//!
//! The code is a `&'static str` naming one of the registered codes. Using the
//! registered spelling as the value keeps the reference and the facade's
//! `Failure::code()` comparable as strings, which is exactly how the harness
//! compares them; a typo in a literal would be caught by the replay's
//! registered-code check rather than silently producing an unmatched code.

use crate::scalar::Operand;

/// A failure a contract requires, with the position it names when it names one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ContractFailure {
    /// The registered error code.
    pub(crate) code: &'static str,
    /// The position the contract names, when it names one.
    pub(crate) position: Option<usize>,
}

impl ContractFailure {
    /// A failure that names no position.
    pub(crate) const fn code(code: &'static str) -> Self {
        Self {
            code,
            position: None,
        }
    }
}

/// The result every contract evaluator returns.
pub(crate) type ContractResult = Result<Operand, ContractFailure>;

/// Convenience: a contract failure as an `Err`.
pub(crate) const fn failed(code: &'static str) -> ContractResult {
    Err(ContractFailure::code(code))
}
