//! SC-04's explicit dtype conversion.
//!
//! The conversion is total over the dtypes the contract names, and its failure
//! codes are stated in the order a reader would check them:
//!
//! - converting to the same dtype returns the value unchanged, and a null converts to a null, so
//!   neither can fail;
//! - any numeric to Bool is an `InvalidCast`, because there is no lossless mapping from three
//!   values' worth of integers onto two;
//! - an F64 to I64 must be finite (`NonFinite`), integral (`NonIntegral`) and in `[-2^63, 2^63)`
//!   (`OutOfRange`), in that order.
//!
//! EX39 and EX40 are the pair that pins the range: `2^63` is out and `-2^63` is
//! in, so the interval is half-open and a symmetric comparison would be wrong.

use crate::{
    failure::{ContractResult, failed},
    numeric,
    scalar::{Dtype, Operand, Scalar},
};

/// Converts `value` to `target` under SC-04.
pub(crate) fn evaluate(value: Scalar, target: Dtype) -> ContractResult {
    if value.is_null() || value.dtype() == Some(target) {
        return Ok(Operand::Scalar(value));
    }
    match target {
        Dtype::Bool => failed("InvalidCast"),
        Dtype::F64 => to_f64(value),
        Dtype::I64 => to_i64(value),
    }
}

/// Converts a Bool or an I64 to F64.
///
/// Bool to F64 is exact, and I64 to F64 rounds to nearest, ties to even, which
/// is what the contract states and what the platform conversion does.
const fn to_f64(value: Scalar) -> ContractResult {
    match value {
        Scalar::Bool(flag) => Ok(Operand::Scalar(Scalar::F64(numeric::from_bool(flag)))),
        Scalar::I64(number) => Ok(Operand::Scalar(Scalar::F64(numeric::from_i64(number)))),
        // Unreachable: a same-dtype conversion and a null both return early.
        _ => failed("DtypeMismatch"),
    }
}

/// Converts a Bool or an F64 to I64.
fn to_i64(value: Scalar) -> ContractResult {
    match value {
        Scalar::Bool(flag) => Ok(Operand::Scalar(Scalar::I64(i64::from(flag)))),
        Scalar::F64(bits) => from_f64(bits),
        // Unreachable: a same-dtype conversion and a null both return early.
        _ => failed("DtypeMismatch"),
    }
}

/// Converts an F64 bit pattern to I64, or reports why it cannot.
///
/// The three checks are ordered as SC-04 lists them, and each names its own
/// code: a NaN is `NonFinite` rather than `NonIntegral`, which is what makes
/// the two answers distinguishable to a caller.
fn from_f64(bits: u64) -> ContractResult {
    if !numeric::is_finite(bits) {
        return failed("NonFinite");
    }
    if !numeric::is_integral(bits) {
        return failed("NonIntegral");
    }
    if !numeric::is_in_i64_range(bits) {
        return failed("OutOfRange");
    }
    // -0.0 is integral and in range, and converts to the I64 zero, which EX41
    // records.
    Ok(Operand::Scalar(Scalar::I64(numeric::to_i64(bits))))
}
