//! SC-11's two-pass variance and standard deviation.
//!
//! The contract fixes the *algorithm*, not merely the formula: convert each
//! value to F64, compute the mean by an exact right-sum divided by the count,
//! right-sum the squared deviations from that mean, then divide by
//! `count - ddof`. A one-pass or merged algorithm gives a different answer for
//! EX74's near-equal large values, so the order is the evidence.
//!
//! The checks are ordered as SC-11 states them: `ddof` is validated before null
//! handling, the `2^53` count bound before the comparison with `ddof`, and the
//! `InsufficientCount` test last.

use crate::{
    failure::{ContractResult, failed},
    numeric,
    scalar::{Operand, Scalar},
};

/// The largest valid count whose conversion to F64 is exact.
pub(crate) const MEAN_COUNT_LIMIT: u64 = 1 << 53;

/// One dispersion case's operands and modifiers.
pub(crate) struct Dispersion<'a> {
    /// The lane to reduce.
    pub(crate) input: &'a [Scalar],
    /// The delta degrees of freedom.
    pub(crate) ddof: i64,
    /// Whether invalid cells are removed before reducing.
    pub(crate) skip_nulls: bool,
    /// Whether the result is the standard deviation rather than the variance.
    pub(crate) is_deviation: bool,
}

/// Evaluates a variance or a standard deviation.
pub(crate) fn evaluate(dispersion: &Dispersion<'_>) -> ContractResult {
    if dispersion.ddof < 0 {
        return failed("InvalidDegreesOfFreedom");
    }
    let Some(values) = null_policy(dispersion.input, dispersion.skip_nulls) else {
        return Ok(Operand::Scalar(Scalar::Null));
    };
    if values.iter().any(|value| !is_numeric(*value)) {
        return failed("DtypeMismatch");
    }
    let count = values.len();
    if count as u64 > MEAN_COUNT_LIMIT {
        return failed("CountTooLarge");
    }
    // `ddof` is non-negative here, so comparing the count against it cannot be
    // confused by a sign; SC-11 makes this the last check.
    if i64::try_from(count).unwrap_or(i64::MAX) <= dispersion.ddof {
        return failed("InsufficientCount");
    }
    let result = two_pass(&converted(&values), dispersion.ddof);
    Ok(Operand::Scalar(Scalar::F64(finish(
        result,
        dispersion.is_deviation,
    ))))
}

/// Applies the null policy, returning `None` when a null propagates.
fn null_policy(input: &[Scalar], skip_nulls: bool) -> Option<Vec<Scalar>> {
    if skip_nulls {
        return Some(
            input
                .iter()
                .copied()
                .filter(|value| !value.is_null())
                .collect(),
        );
    }
    if input.iter().any(|value| value.is_null()) {
        return None;
    }
    Some(input.to_vec())
}

/// Whether `value` is a number the statistic accepts.
const fn is_numeric(value: Scalar) -> bool { matches!(value, Scalar::I64(_) | Scalar::F64(_)) }

/// Converts the lane to F64 bit patterns.
fn converted(values: &[Scalar]) -> Vec<u64> {
    values
        .iter()
        .map(|value| numeric::as_f64_bits(*value))
        .collect()
}

/// Computes the variance by the two passes SC-11 prescribes.
///
/// The mean is formed from a right sum, then each deviation is squared and the
/// squares are right-summed. The division by `count - ddof` happens last, so the
/// intermediate sums are exactly what the contract names.
fn two_pass(values: &[u64], ddof: i64) -> u64 {
    let count = numeric::from_count(values.len());
    let mean = numeric::div(right_sum(values), count);
    let squared: Vec<u64> = values
        .iter()
        .map(|value| {
            let deviation = numeric::sub(*value, mean);
            numeric::mul(deviation, deviation)
        })
        .collect();
    let denominator = numeric::from_count(values.len().saturating_sub(to_usize(ddof)));
    numeric::div(right_sum(&squared), denominator)
}

/// The right-associated sum of F64 bit patterns.
///
/// A singleton passes through, which is what makes `sum([-0.0])` a negative
/// zero rather than a positive one.
///
/// The lane is walked backwards for the same reason as the mean's sum: SC-11
/// states a right sum, and IEEE rounding distinguishes the two groupings.
fn right_sum(values: &[u64]) -> u64 {
    let mut accumulator = numeric::ZERO_BITS;
    let mut first = true;
    for value in values.iter().rev() {
        accumulator = if first {
            first = false;
            *value
        } else {
            numeric::add(*value, accumulator)
        };
    }
    accumulator
}

/// The standard deviation of a computed variance, when one is asked for.
fn finish(variance: u64, is_deviation: bool) -> u64 {
    if is_deviation {
        numeric::sqrt(variance)
    } else {
        variance
    }
}

/// A validated non-negative `ddof` as a `usize`.
///
/// The count has already been checked to exceed `ddof`, so the conversion cannot
/// lose a meaningful value; the fallback keeps the function total without a
/// panic path.
fn to_usize(ddof: i64) -> usize { usize::try_from(ddof).unwrap_or(usize::MAX) }

/// SC-07's bound on an exactly representable mean count.
///
/// It returns a boolean rather than a statistic: the contract admits a count of
/// `2^53` and rejects `2^53 + 1`, so the case's expectation is `true` or
/// `CountTooLarge`.
pub(crate) fn mean_count(count: i64) -> ContractResult {
    if u64::try_from(count).is_ok_and(|value| value <= MEAN_COUNT_LIMIT) {
        Ok(Operand::Scalar(Scalar::Bool(true)))
    } else {
        failed("CountTooLarge")
    }
}

#[cfg(test)]
mod tests {
    //! The dispersion branches the golden cases do not reach.
    //!
    //! SC-11 rejects a non-numeric element before it counts anything, and that
    //! is the one branch the recorded cases leave open.

    use super::{Dispersion, evaluate};
    use crate::scalar::{Operand, Scalar};

    #[test]
    fn a_non_numeric_element_is_a_dtype_mismatch() {
        let result = evaluate(&Dispersion {
            input: &[Scalar::Bool(true)],
            ddof: 0,
            skip_nulls: false,
            is_deviation: false,
        });
        assert_eq!(
            result.expect_err("a boolean is not a numeric element").code,
            "DtypeMismatch",
            "a Bool element is not a numeric element"
        );
    }

    #[test]
    fn a_variance_sums_from_the_right_so_rounding_matches_the_contract() {
        // The lane's mean is 1/3 under either grouping, but the squared
        // deviations 7.111…, 1.777… and 1.777… sum to `0x400c71c71c71c71c`
        // from the right and to `0x400c71c71c71c71d` from the left, so this
        // row rejects a forward walk. The `[1e16, -1e16, 1.0]` lane does not:
        // its variance is identical either way, which is why that lane is used
        // for the mean regression rather than here.
        let input = [
            Scalar::F64(crate::numeric::bits_of(3.0)),
            Scalar::F64(crate::numeric::bits_of(-1.0)),
            Scalar::F64(crate::numeric::bits_of(-1.0)),
        ];
        assert_eq!(
            evaluate(&Dispersion {
                input: &input,
                ddof: 0,
                skip_nulls: false,
                is_deviation: false,
            })
            .expect("a finite lane has a finite variance"),
            Operand::Scalar(Scalar::F64(0x400c_71c7_1c71_c71c)),
            "SC-11 states a right sum for the deviations as well as the mean"
        );
    }

    #[test]
    fn a_null_lane_propagates_before_any_statistic_is_computed() {
        assert_eq!(
            evaluate(&Dispersion {
                input: &[Scalar::I64(1), Scalar::Null],
                ddof: 0,
                skip_nulls: false,
                is_deviation: true,
            })
            .expect("a propagated null is not a failure"),
            Operand::Scalar(Scalar::Null),
            "a null propagates before any statistic is computed"
        );
    }
}
