//! The registered error codes a case's expectation may name.
//!
//! The list mirrors `error_codes` in `spec/semantic-contracts.json`. It is held
//! here rather than read from the file because OIB-3 forbids the reference from
//! including any file outside the crate: the boundary that keeps production code
//! out of the oracle keeps the specification out too. The decoder checks every
//! expectation against this list, and `tests/semantic_examples` checks the list
//! itself against the document, so the two cannot drift apart unnoticed.

/// Every error code the contracts register.
///
/// ```
/// use combobulate_reference::registered_error_codes;
///
/// assert!(
///     registered_error_codes().contains(&"IntegerOverflow"),
///     "SC-12's overflow code must be registered"
/// );
/// assert!(
///     !registered_error_codes().contains(&"NoSuchCode"),
///     "an unregistered code must not be accepted"
/// );
/// ```
#[must_use]
pub const fn registered_error_codes() -> &'static [&'static str] {
    &[
        "AxisOutOfRange",
        "CountTooLarge",
        "DivisionByZero",
        "DtypeMismatch",
        "EmptyMean",
        "EmptyReduction",
        "IdentityDtype",
        "InsufficientCount",
        "IntegerOverflow",
        "InvalidCast",
        "InvalidDegreesOfFreedom",
        "MacroSyntax",
        "NonFinite",
        "NonIntegral",
        "OutOfRange",
        "Propagated",
        "ShapeAgreement",
    ]
}

/// Whether `code` is one the contracts register.
///
/// ```
/// use combobulate_reference::is_registered_code;
///
/// assert!(
///     is_registered_code("ShapeAgreement"),
///     "a registered code is accepted"
/// );
/// assert!(
///     !is_registered_code("ShapeMismatch"),
///     "an unregistered code is refused"
/// );
/// ```
#[must_use]
pub fn is_registered_code(code: &str) -> bool { registered_error_codes().contains(&code) }
