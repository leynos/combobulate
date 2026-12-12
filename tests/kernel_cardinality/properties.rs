//! The oracle, permutation and negative-control properties.
//!
//! The oracle property compares the shipped body with the independent `u128`
//! model on generated shapes. The permutation property checks that a product
//! does not depend on the order of its extents, which is what stops a
//! row-major convention leaking into a cardinality rule. The count test proves
//! the generator draws every outcome class it claims, and the negative control
//! runs the same property against the multiply-before-zero defect and requires
//! it to fail.

use combobulate_kernel::cardinality::{CardinalityFailure, checked_cardinality_within};
use proptest::prelude::*;

use super::model::{
    disagreements,
    multiply_before_zero,
    observe,
    property_config,
    shape_and_limit,
};

proptest! {
    #![proptest_config(property_config())]

    /// The shipped body agrees with the independent `u128` oracle.
    #[test]
    fn the_kernel_agrees_with_the_independent_oracle(
        (shape, limit) in shape_and_limit()
    ) {
        prop_assert_eq!(
            checked_cardinality_within(&shape, limit),
            super::model::oracle(&shape, limit),
            "the shipped body must agree with the independent product"
        );
    }

    /// The product does not depend on the order of the extents.
    #[test]
    fn cardinality_is_permutation_invariant((shape, limit) in shape_and_limit()) {
        let mut reversed = shape.clone();
        reversed.reverse();
        prop_assert_eq!(
            checked_cardinality_within(&reversed, limit),
            checked_cardinality_within(&shape, limit),
            "reversing the extents must not change the count"
        );
    }
}

/// The property draws every class it claims to check.
#[test]
fn the_property_draws_every_outcome_class() {
    let counts = observe(checked_cardinality_within);
    assert!(
        counts.zero > 0,
        "the property must draw a shape holding a zero, got {}",
        counts.zero
    );
    assert!(
        counts.accepted > 0,
        "the property must draw an accepted count, got {}",
        counts.accepted
    );
    assert!(
        counts.refused > 0,
        "the property must draw a refused count, got {}",
        counts.refused
    );
    assert_eq!(
        disagreements(checked_cardinality_within),
        0,
        "the shipped body must not disagree with the independent oracle"
    );
}

/// The oracle property rejects the multiply-before-zero defect.
#[test]
fn the_oracle_property_rejects_the_seeded_defect() {
    assert!(
        disagreements(multiply_before_zero) > 0,
        "the oracle property must reject the multiply-before-zero defect"
    );
}

/// The negative control's own disagreement is the zero-first rule.
#[test]
fn the_seeded_defect_fails_exactly_where_zero_should_have_won() {
    let defect = multiply_before_zero(&[usize::MAX, usize::MAX, 0], usize::MAX);
    assert_eq!(
        defect,
        Err(CardinalityFailure::ExceedsLimit),
        "the defect must refuse the overflowing prefix"
    );
    assert_eq!(
        checked_cardinality_within(&[usize::MAX, usize::MAX, 0], usize::MAX),
        Ok(0),
        "the shipped body must let the zero extent win"
    );
}
