//! IEEE 754 binary64 helpers the numeric contracts are stated in terms of.
//!
//! The workspace denies `float_arithmetic` and `lossy_float_literal` outright,
//! because a float operation in ordinary code is usually a mistake. Here it is
//! the contract: SC-04, SC-05, SC-07 and SC-11 each state an IEEE rule, so the
//! functions that perform one carry an item-scoped expectation citing the
//! contract that requires it. No crate-level allowance exists.
//!
//! Values cross this boundary as bit patterns, so a signed zero and a NaN
//! payload survive every helper. Comparisons that only ask about a bit pattern
//! stay integer operations; only genuinely numeric questions touch the float.

/// The bit pattern of positive zero.
pub(crate) const ZERO_BITS: u64 = 0x0000_0000_0000_0000;

/// The bit pattern of negative zero.
pub(crate) const NEGATIVE_ZERO_BITS: u64 = 0x8000_0000_0000_0000;

/// The sign bit of an IEEE 754 binary64 value.
const SIGN_MASK: u64 = 0x8000_0000_0000_0000;

/// The exponent field of an IEEE 754 binary64 value.
const EXPONENT_MASK: u64 = 0x7ff0_0000_0000_0000;

/// The significand field of an IEEE 754 binary64 value.
const SIGNIFICAND_MASK: u64 = 0x000f_ffff_ffff_ffff;

/// Whether `bits` is a NaN: an all-ones exponent and a non-zero significand.
#[must_use]
pub(crate) const fn is_nan(bits: u64) -> bool {
    bits & EXPONENT_MASK == EXPONENT_MASK && bits & SIGNIFICAND_MASK != 0
}

/// Whether `bits` is finite: an exponent that is not all ones.
#[must_use]
pub(crate) const fn is_finite(bits: u64) -> bool { bits & EXPONENT_MASK != EXPONENT_MASK }

/// Whether `bits` is either signed zero.
///
/// Both zeros compare equal to `0.0` numerically and are the same value to
/// every arithmetic rule, so the two patterns are asked about together.
#[must_use]
pub(crate) const fn is_zero(bits: u64) -> bool { bits & !SIGN_MASK == 0 }

/// The value `bits` denotes.
///
/// A bit-pattern to value conversion is exact in both directions, so no
/// precision-based expectation is needed (AXIOM-3).
#[must_use]
pub(crate) const fn value(bits: u64) -> f64 { f64::from_bits(bits) }

/// The bit pattern of `number`.
#[must_use]
pub(crate) const fn bits_of(number: f64) -> u64 { number.to_bits() }

/// Adds two F64 bit patterns under IEEE 754 binary64 (SC-04).
#[must_use]
#[expect(
    clippy::float_arithmetic,
    reason = "SC-04 states F64 arithmetic is IEEE 754 binary64; the operation is the contract"
)]
pub(crate) fn add(left: u64, right: u64) -> u64 { bits_of(value(left) + value(right)) }

/// Subtracts two F64 bit patterns under IEEE 754 binary64 (SC-04).
#[must_use]
#[expect(
    clippy::float_arithmetic,
    reason = "SC-04 states F64 arithmetic is IEEE 754 binary64; the operation is the contract"
)]
pub(crate) fn sub(left: u64, right: u64) -> u64 { bits_of(value(left) - value(right)) }

/// Multiplies two F64 bit patterns under IEEE 754 binary64 (SC-04).
#[must_use]
#[expect(
    clippy::float_arithmetic,
    reason = "SC-04 states F64 arithmetic is IEEE 754 binary64; the operation is the contract"
)]
pub(crate) fn mul(left: u64, right: u64) -> u64 { bits_of(value(left) * value(right)) }

/// Divides two F64 bit patterns under IEEE 754 binary64 (SC-05).
///
/// A zero divisor yields a signed infinity or NaN rather than an error, which
/// is exactly what the platform division does, so no special case is needed.
#[must_use]
#[expect(
    clippy::float_arithmetic,
    reason = "SC-05 states true division is IEEE 754 binary64 after conversion; a zero divisor \
              yields an infinity or NaN"
)]
pub(crate) fn div(left: u64, right: u64) -> u64 { bits_of(value(left) / value(right)) }

/// The square root of an F64 bit pattern under IEEE 754 binary64 (SC-11).
#[must_use]
pub(crate) fn sqrt(operand: u64) -> u64 { bits_of(value(operand).sqrt()) }

/// Whether `left` is numerically less than `right`.
///
/// Only the ordering is asked about, so this is not the equality comparison
/// `float_cmp` exists to reject. A NaN operand makes the answer `false`, which
/// is the IEEE rule the callers rely on.
#[must_use]
pub(crate) fn is_less(left: u64, right: u64) -> bool { value(left) < value(right) }

/// Whether `left` is numerically greater than `right`.
#[must_use]
pub(crate) fn is_greater(left: u64, right: u64) -> bool { value(left) > value(right) }

/// Whether `bits` is finite and integral.
///
/// The test is `truncate` against the value itself, which is exact for a finite
/// binary64: an integral value has no fractional bits to lose.
#[must_use]
pub(crate) const fn is_integral(bits: u64) -> bool {
    let number = value(bits);
    number.is_finite() && number.trunc().to_bits() == bits
}

/// The I64 an integral F64 bit pattern denotes.
///
/// # Panics
///
/// Panics when `bits` is not an integral value in the I64 range. Every caller
/// checks [`is_finite`], [`is_integral`] and [`is_in_i64_range`] first, and the
/// contract's error codes are what make those checks necessary; reaching this
/// with an out-of-range value would be a defect in the caller rather than in
/// the contract.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "SC-04 converts an F64 that is already known integral and in range; the cast is \
              exact and the caller checks both conditions"
)]
pub(crate) const fn to_i64(bits: u64) -> i64 { value(bits) as i64 }

/// Whether an integral F64 bit pattern lies in `[-2^63, 2^63)`.
///
/// The upper bound is exclusive because `2^63` itself is out of range, and it is
/// representable exactly as an F64 while `i64::MAX` is not.
#[must_use]
pub(crate) fn is_in_i64_range(bits: u64) -> bool {
    let number = value(bits);
    (I64_MIN_AS_F64..I64_UPPER_AS_F64).contains(&number)
}

/// `-2^63` as an F64, which is exact: it is a power of two.
#[expect(
    clippy::lossy_float_literal,
    reason = "the literal is exactly representable as a binary64 power of two"
)]
const I64_MIN_AS_F64: f64 = -9_223_372_036_854_775_808.0;

/// `2^63` as an F64, which is exact: it is a power of two.
#[expect(
    clippy::lossy_float_literal,
    reason = "the literal is exactly representable as a binary64 power of two"
)]
const I64_UPPER_AS_F64: f64 = 9_223_372_036_854_775_808.0;

/// The F64 bit pattern an I64 converts to under SC-04.
///
/// The conversion rounds to nearest, ties to even, which is what the platform's
/// own cast does.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "SC-04 states I64 to F64 rounds to nearest, ties to even; the loss it names is the \
              contract"
)]
pub(crate) const fn from_i64(number: i64) -> u64 { bits_of(number as f64) }

/// The F64 bit pattern any scalar contributes to an F64 computation.
///
/// A null has no numeric value, so it contributes zero. Every caller has already
/// applied its contract's null policy and so never sees one, but the helper is
/// total so no caller needs an arm of its own for the case it cannot reach.
#[must_use]
pub(crate) const fn as_f64_bits(value: crate::scalar::Scalar) -> u64 {
    match value {
        crate::scalar::Scalar::Null => ZERO_BITS,
        crate::scalar::Scalar::Bool(flag) => from_bool(flag),
        crate::scalar::Scalar::I64(number) => from_i64(number),
        crate::scalar::Scalar::F64(bits) => bits,
    }
}

/// The F64 bit pattern a boolean converts to under SC-04.
#[must_use]
pub(crate) const fn from_bool(flag: bool) -> u64 { if flag { bits_of(1.0) } else { ZERO_BITS } }

/// The F64 bit pattern an unsigned integer converts to, exactly.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "SC-07 bounds a mean count at 2^53, where every integer is exactly representable"
)]
pub(crate) const fn from_count(count: usize) -> u64 { bits_of(count as f64) }

#[cfg(test)]
mod tests {
    //! The helpers, against the bit patterns the contracts distinguish.

    use super::{
        I64_MIN_AS_F64,
        I64_UPPER_AS_F64,
        NEGATIVE_ZERO_BITS,
        ZERO_BITS,
        add,
        as_f64_bits,
        bits_of,
        from_bool,
        from_i64,
        is_finite,
        is_in_i64_range,
        is_integral,
        is_nan,
        is_zero,
        value,
    };

    #[test]
    fn zeros_and_signs_are_distinguished() {
        assert!(
            is_zero(ZERO_BITS) && is_zero(NEGATIVE_ZERO_BITS),
            "both signed zeros are zero"
        );
        assert_ne!(
            ZERO_BITS, NEGATIVE_ZERO_BITS,
            "the signed zeros have different bit patterns"
        );
    }

    #[test]
    fn specials_are_recognized() {
        let nan = bits_of(f64::NAN);
        let infinity = bits_of(f64::INFINITY);
        let one = bits_of(1.0);
        assert!(is_nan(nan) && !is_finite(nan), "a NaN is not finite");
        assert!(
            !is_nan(infinity) && !is_finite(infinity),
            "an infinity is not a NaN"
        );
        assert!(
            is_finite(one) && !is_nan(one),
            "1.0 is finite and not a NaN"
        );
    }

    #[test]
    fn integrality_matches_the_contract() {
        assert!(!is_integral(bits_of(1.5)), "1.5 is not an integer");
        assert!(is_integral(bits_of(-0.0)), "-0.0 is the integer zero");
        assert!(
            is_integral(bits_of(3.0)),
            "a whole binary64 value is integral"
        );
        assert!(
            !is_integral(bits_of(f64::INFINITY)),
            "an infinity is not integral"
        );
    }

    #[test]
    fn the_i64_range_is_half_open() {
        assert!(
            is_in_i64_range(bits_of(I64_MIN_AS_F64)),
            "the lower bound itself is in range"
        );
        assert!(
            !is_in_i64_range(bits_of(I64_UPPER_AS_F64)),
            "2^63 is out of range, which is why the upper bound is exclusive"
        );
    }

    #[test]
    fn any_scalar_contributes_an_f64_bit_pattern() {
        use crate::scalar::Scalar;
        let cases = [
            (Scalar::Null, ZERO_BITS),
            (Scalar::Bool(true), bits_of(1.0)),
            (Scalar::Bool(false), ZERO_BITS),
            (Scalar::I64(2), bits_of(2.0)),
            (Scalar::F64(bits_of(-1.5)), bits_of(-1.5)),
        ];
        for (scalar, expected) in cases {
            assert_eq!(
                as_f64_bits(scalar),
                expected,
                "{scalar:?} must contribute the F64 bit pattern the contract states"
            );
        }
    }

    #[test]
    fn conversions_round_trip_where_they_must() {
        assert_eq!(
            from_i64(7),
            bits_of(7.0),
            "the conversion preserves the value"
        );
        assert_eq!(from_bool(true), bits_of(1.0), "a true converts to one");
        assert_eq!(from_bool(false), ZERO_BITS, "a false converts to zero");
        assert_eq!(
            value(add(bits_of(1.0), bits_of(2.0))),
            3.0,
            "adding the bit patterns yields the sum"
        );
        assert_eq!(
            from_i64(9_007_199_254_740_993),
            bits_of(9_007_199_254_740_992.0),
            "an I64 past 2^53 rounds to even, which SC-04 requires"
        );
    }
}
