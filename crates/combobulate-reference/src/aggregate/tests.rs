//! The aggregate branches the golden cases do not reach.
//!
//! SC-02 registers an identity per aggregate, and the golden cases pin only
//! some of them. These rows cover the rest: the product's two identities,
//! `any` and `all` over a non-empty lane, a mean over I64 values, and the
//! maximum, which no recorded case reduces with.

use super::{Aggregate, evaluate};
use crate::{
    case::AggregateOp,
    scalar::{Dtype, Operand, Scalar},
};

/// Evaluates one aggregate of I64 values with no identity and no skip.
fn of(op: AggregateOp, values: &[i64]) -> Result<Operand, crate::failure::ContractFailure> {
    evaluate(&Aggregate {
        op,
        input: &values.iter().copied().map(Scalar::I64).collect::<Vec<_>>(),
        dtype: Dtype::I64,
        identity: None,
        skip_nulls: false,
    })
}

#[test]
fn a_product_reduces_with_multiplication() {
    assert_eq!(
        of(AggregateOp::Product, &[2, 3, 4]).expect("the product fits"),
        Operand::Scalar(Scalar::I64(24)),
        "the product multiplies the lane rather than summing it"
    );
}

#[test]
fn a_maximum_reduces_with_the_maximum_operation() {
    assert_eq!(
        of(AggregateOp::Maximum, &[2, 9, 4]).expect("a maximum over I64 values is defined"),
        Operand::Scalar(Scalar::I64(9)),
        "the maximum keeps the largest element, not the last"
    );
}

#[test]
fn an_empty_product_is_one_and_an_empty_sum_is_zero() {
    assert_eq!(
        of(AggregateOp::Product, &[]).expect("the registered identity applies"),
        Operand::Scalar(Scalar::I64(1)),
        "the empty product is the registered one"
    );
    assert_eq!(
        of(AggregateOp::Sum, &[]).expect("the registered identity applies"),
        Operand::Scalar(Scalar::I64(0)),
        "the empty sum is the registered zero"
    );
}

#[test]
fn any_and_all_reduce_over_a_non_empty_boolean_lane() {
    let aggregate = |op: AggregateOp, values: &[bool]| {
        evaluate(&Aggregate {
            op,
            input: &values.iter().copied().map(Scalar::Bool).collect::<Vec<_>>(),
            dtype: Dtype::Bool,
            identity: None,
            skip_nulls: false,
        })
    };
    assert_eq!(
        aggregate(AggregateOp::Any, &[false, true]).expect("any reduces"),
        Operand::Scalar(Scalar::Bool(true)),
        "any is true when one value is true"
    );
    assert_eq!(
        aggregate(AggregateOp::All, &[true, false]).expect("all reduces"),
        Operand::Scalar(Scalar::Bool(false)),
        "all is false when one value is false"
    );
    assert_eq!(
        aggregate(AggregateOp::Any, &[]).expect("the registered identity applies"),
        Operand::Scalar(Scalar::Bool(false)),
        "an empty any is the registered false"
    );
    assert_eq!(
        aggregate(AggregateOp::All, &[]).expect("the registered identity applies"),
        Operand::Scalar(Scalar::Bool(true)),
        "an empty all is the registered true"
    );
}

#[test]
fn an_empty_f64_product_is_one() {
    assert_eq!(
        evaluate(&Aggregate {
            op: AggregateOp::Product,
            input: &[],
            dtype: Dtype::F64,
            identity: None,
            skip_nulls: false,
        })
        .expect("the registered identity applies"),
        Operand::Scalar(Scalar::F64(crate::numeric::from_bool(true))),
        "an empty F64 product is 1.0, not 1"
    );
}

#[test]
fn a_mean_sums_from_the_right_so_rounding_matches_the_contract() {
    // 1e16 + (-1e16 + 1.0) is 0.0; the left grouping (1e16 + -1e16) + 1.0
    // is 1.0, and a mean of 1/3 instead of 0 is the visible difference.
    let input = [
        Scalar::F64(crate::numeric::bits_of(1e16)),
        Scalar::F64(crate::numeric::bits_of(-1e16)),
        Scalar::F64(crate::numeric::bits_of(1.0)),
    ];
    assert_eq!(
        evaluate(&Aggregate {
            op: AggregateOp::Mean,
            input: &input,
            dtype: Dtype::F64,
            identity: None,
            skip_nulls: false,
        })
        .expect("the mean of a finite lane is finite"),
        Operand::Scalar(Scalar::F64(crate::numeric::bits_of(0.0))),
        "SC-07 states a right sum, and the two groupings differ here"
    );
}

#[test]
fn a_mean_over_i64_values_converts_before_dividing() {
    assert_eq!(
        of(AggregateOp::Mean, &[1, 2, 4]).expect("the mean is exact here"),
        Operand::Scalar(Scalar::F64(crate::numeric::bits_of(7.0 / 3.0))),
        "the mean sums in F64 and divides by the count"
    );
}

#[test]
fn a_mean_over_booleans_is_a_dtype_mismatch_without_a_cast() {
    let input = [Scalar::Bool(true), Scalar::Bool(false)];
    assert_eq!(
        evaluate(&Aggregate {
            op: AggregateOp::Mean,
            input: &input,
            dtype: Dtype::Bool,
            identity: None,
            skip_nulls: false,
        })
        .expect_err("V064's mean is numeric, and Bool counting needs a cast"),
        crate::failure::ContractFailure::code("DtypeMismatch"),
        "an uncast Bool lane must not be read as one and zero"
    );
    // The permitted path is an I64 lane, which a prior `cast(I64)` produces;
    // the I64 mean rows in this module cover it.
}

#[test]
fn a_mean_whose_identity_is_an_f64_is_accepted_whatever_the_lane_dtype() {
    // SC-02 checks the identity against the output dtype, and a mean's
    // output is always F64.
    assert_eq!(
        evaluate(&Aggregate {
            op: AggregateOp::Mean,
            input: &[],
            dtype: Dtype::I64,
            identity: Some(Scalar::F64(crate::numeric::bits_of(9.0))),
            skip_nulls: false,
        })
        .expect("an F64 identity matches the mean's output dtype"),
        Operand::Scalar(Scalar::F64(crate::numeric::bits_of(9.0))),
        "a mean's identity is checked against its F64 output dtype"
    );
}

#[test]
fn an_identity_of_the_lane_dtype_is_accepted_for_the_other_aggregates() {
    assert_eq!(
        evaluate(&Aggregate {
            op: AggregateOp::Sum,
            input: &[],
            dtype: Dtype::I64,
            identity: Some(Scalar::I64(5)),
            skip_nulls: false,
        })
        .expect("an I64 identity matches an I64 sum"),
        Operand::Scalar(Scalar::I64(5)),
        "an identity of the lane's dtype fills an empty sum"
    );
}
