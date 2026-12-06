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
///
/// Each target has one function that names every source dtype, including the
/// null and the already-matching one. A short-circuit here would leave those
/// cases as arms no input could reach, and a reader could not then tell a
/// defensive arm from a forgotten one.
pub(crate) fn evaluate(value: Scalar, target: Dtype) -> ContractResult {
    match target {
        Dtype::Bool => to_bool(value),
        Dtype::F64 => Ok(to_f64(value)),
        Dtype::I64 => to_i64(value),
    }
}

/// Converts a scalar to Bool.
///
/// A Bool has no lossless inverse, so only a Bool or a null converts. SC-04
/// makes any numeric to Bool an `InvalidCast`.
const fn to_bool(value: Scalar) -> ContractResult {
    match value {
        Scalar::Null | Scalar::Bool(_) => Ok(Operand::Scalar(value)),
        Scalar::I64(_) | Scalar::F64(_) => failed("InvalidCast"),
    }
}

/// Converts a scalar to F64.
///
/// Bool to F64 is exact, and I64 to F64 rounds to nearest, ties to even, which
/// is what the contract states and what the platform conversion does. A null
/// converts to a null and an F64 to itself.
const fn to_f64(value: Scalar) -> Operand {
    match value {
        Scalar::Null | Scalar::F64(_) => Operand::Scalar(value),
        Scalar::Bool(flag) => Operand::Scalar(Scalar::F64(numeric::from_bool(flag))),
        Scalar::I64(number) => Operand::Scalar(Scalar::F64(numeric::from_i64(number))),
    }
}

/// Converts a scalar to I64.
fn to_i64(value: Scalar) -> ContractResult {
    match value {
        Scalar::Null | Scalar::I64(_) => Ok(Operand::Scalar(value)),
        Scalar::Bool(flag) => Ok(Operand::Scalar(Scalar::I64(i64::from(flag)))),
        Scalar::F64(bits) => from_f64(bits),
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

#[cfg(test)]
mod tests {
    //! The conversion branches the golden cases do not reach.
    //!
    //! SC-04 makes a same-dtype conversion and a null both return unchanged, and
    //! neither can fail. These rows pin that, and pin that a Bool reaches I64
    //! exactly.

    use super::evaluate;
    use crate::{
        numeric,
        scalar::{Dtype, Operand, Scalar},
    };

    #[test]
    fn a_null_converts_to_a_null() {
        for target in [Dtype::I64, Dtype::F64, Dtype::Bool] {
            assert_eq!(
                evaluate(Scalar::Null, target).expect("a null converts to a null"),
                Operand::Scalar(Scalar::Null),
                "a null to {target:?} cannot fail"
            );
        }
    }

    #[test]
    fn a_same_dtype_conversion_returns_the_value_unchanged() {
        let cases = [
            (Scalar::I64(7), Dtype::I64),
            (Scalar::Bool(true), Dtype::Bool),
            (Scalar::F64(numeric::NEGATIVE_ZERO_BITS), Dtype::F64),
        ];
        for (value, target) in cases {
            assert_eq!(
                evaluate(value, target).expect("a same-dtype conversion cannot fail"),
                Operand::Scalar(value),
                "converting {value:?} to its own dtype must preserve it exactly"
            );
        }
    }

    #[test]
    fn a_boolean_converts_to_one_or_zero() {
        assert_eq!(
            evaluate(Scalar::Bool(true), Dtype::I64).expect("a Bool converts to I64"),
            Operand::Scalar(Scalar::I64(1)),
            "a true converts to one"
        );
        assert_eq!(
            evaluate(Scalar::Bool(false), Dtype::I64).expect("a Bool converts to I64"),
            Operand::Scalar(Scalar::I64(0)),
            "a false converts to zero"
        );
    }

    #[test]
    fn an_i64_converts_to_an_exact_f64_where_it_can() {
        assert_eq!(
            evaluate(Scalar::I64(3), Dtype::F64).expect("3 is exactly representable"),
            Operand::Scalar(Scalar::F64(numeric::bits_of(3.0))),
            "an I64 converts exactly to binary64"
        );
    }
}
