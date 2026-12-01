//! H-4: the production route agrees with the reference over generated inputs.
//!
//! The golden cases are 75 fixed points; this property is the open space around
//! them. It generates pairs of I64 lanes biased towards the values that break a
//! checked addition — `i64::MIN`, `i64::MAX`, zero, small lengths — and requires
//! the production route's observation to agree with the reference, while every
//! executed case reports the sequential engine and the SC-12 kernel.
//!
//! A property that only ever generated easy inputs would pass without exercising
//! the paths that matter, so a companion check tallies the classifications a
//! sample reaches and requires each at least once: a success, a shape refusal, an
//! overflow at the first position, an interior one, a last one, and a case with
//! several overflowing positions.
//!
//! A seeded control runs the same comparison against the wrapping mutant route
//! and requires a disagreement, so a property that had stopped discriminating
//! fails its own control.

use combobulate_reference::{Case, Operation, RefFailure, elementwise_add, evaluate};
use proptest::prelude::*;

use super::{
    controls::wrapping_observation,
    route::{NativeSequential, Observation, RouteUnderTest},
};

/// One generated pair of operand lanes.
///
/// The generator is biased towards the boundary values and towards short lanes,
/// because those are where a checked addition's contract is decided; a uniform
/// `i64` draw almost never overflows.
fn lane_pair() -> impl Strategy<Value = (Vec<i64>, Vec<i64>)> {
    let length = 0_usize..=6;
    let value = prop_oneof![
        6 => Just(0_i64),
        1 => Just(i64::MIN),
        1 => Just(i64::MAX),
        2 => Just(-1_i64),
        2 => Just(1_i64),
        4 => any::<i64>(),
    ];
    (length.clone(), length).prop_flat_map(move |(left_len, right_len)| {
        let left_value = value.clone();
        let right_value = value.clone();
        (
            prop::collection::vec(left_value, left_len),
            prop::collection::vec(right_value, right_len),
        )
    })
}

/// Builds a reference case for one generated pair.
///
/// The identifier exists only for a failure message; the case never reaches the
/// document.
fn case_for(lhs: &[i64], rhs: &[i64]) -> Case {
    Case::new(
        format!("GEN[{lhs:?},{rhs:?}]"),
        "SC-12".to_owned(),
        Operation::ElementwiseAdd {
            lhs: lhs.to_vec(),
            rhs: rhs.to_vec(),
        },
    )
}

/// The classifications the tally counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Classification {
    /// The lanes agree and every sum fits.
    Success,
    /// The lanes disagree in length.
    Shape,
    /// The first position overflows.
    OverflowFirst,
    /// An interior position overflows and no earlier one does.
    OverflowInterior,
    /// Only the last position overflows.
    OverflowLast,
    /// More than one position overflows.
    OverflowSeveral,
}

/// Every classification the tally requires.
const REQUIRED: [Classification; 6] = [
    Classification::Success,
    Classification::Shape,
    Classification::OverflowFirst,
    Classification::OverflowInterior,
    Classification::OverflowLast,
    Classification::OverflowSeveral,
];

/// Classifies one operand pair by what the reference says about it.
fn classify(lhs: &[i64], rhs: &[i64]) -> Classification {
    match elementwise_add(lhs, rhs) {
        Ok(_) => Classification::Success,
        Err(RefFailure::Shape { .. }) => Classification::Shape,
        Err(RefFailure::Overflow { position }) => class_of(lhs, rhs, position),
    }
}

/// Names where an overflowing position sits within the lane.
fn class_of(lhs: &[i64], rhs: &[i64], position: usize) -> Classification {
    let mut overflowing = 0;
    for (&left, &right) in lhs.iter().zip(rhs) {
        if left.checked_add(right).is_none() {
            overflowing += 1;
        }
    }
    if overflowing > 1 {
        return Classification::OverflowSeveral;
    }
    if position == 0 {
        Classification::OverflowFirst
    } else if position + 1 == lhs.len() {
        Classification::OverflowLast
    } else {
        Classification::OverflowInterior
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// H-4: over generated pairs, the production route agrees with the reference.
    #[test]
    fn the_production_route_agrees_with_the_reference((lhs, rhs) in lane_pair()) {
        let case = case_for(&lhs, &rhs);
        let observation = NativeSequential.observe(&case);
        let observed = match &observation {
            Observation::Ran { route, observed } => {
                prop_assert_eq!(
                    route.to_string(),
                    "native.sequential [combobulate_kernel::elementwise_add::add_i64_into]",
                    "an executed addition must name the sequential engine and the SC-12 kernel"
                );
                observed
            }
            Observation::Refused { executor, observed } => {
                prop_assert_eq!(*executor, combobulate::NativeExecutor::sequential().id());
                observed
            }
            Observation::Unsupported => {
                return Err(TestCaseError::fail("elementwise_add must be supported"));
            }
            Observation::Panicked => {
                return Err(TestCaseError::fail(format!(
                    "the route panicked on {lhs:?} + {rhs:?}"
                )));
            }
        };
        prop_assert!(
            evaluate(&case).judge(observed).is_agreement(),
            "the route must agree with the reference on {lhs:?} + {rhs:?}: {:?}",
            observed
        );
    }
}

/// H-4 non-vacuity: the sampled lanes reach every classification.
///
/// This asserts over the *set* of outcomes a sample produced, which a per-case
/// property cannot see. The sample is fixed, so a reader can re-derive it; the
/// property above draws from the same biased generator.
#[test]
fn every_classification_is_reached() {
    let mut reached = std::collections::BTreeSet::new();
    for lhs in sample_lanes() {
        for rhs in sample_lanes() {
            reached.insert(classify(&lhs, &rhs));
        }
    }
    for classification in REQUIRED {
        assert!(
            reached.contains(&classification),
            "the sample must reach {classification:?}; reached {reached:?}"
        );
    }
}

/// H-4 non-vacuity: every sampled pair produces a value or a failure.
///
/// A route that returned neither would make the agreement property vacuous, so
/// this states the precondition the property relies on.
#[test]
fn every_sampled_pair_produces_an_observation() {
    for lhs in sample_lanes() {
        for rhs in sample_lanes() {
            let observation = NativeSequential.observe(&case_for(&lhs, &rhs));
            assert!(
                matches!(
                    observation,
                    Observation::Ran { .. } | Observation::Refused { .. }
                ),
                "{lhs:?} + {rhs:?} must produce a value or a failure, got {observation:?}"
            );
        }
    }
}

/// A small deterministic set of lanes covering every classification.
///
/// Each pair of these lanes is evaluated, so the sample reaches every branch the
/// property's generator does.
fn sample_lanes() -> Vec<Vec<i64>> {
    vec![
        Vec::new(),
        vec![0],
        vec![1, 2, 3],
        vec![i64::MAX],
        vec![0, i64::MAX],
        vec![0, i64::MAX, 0],
        vec![i64::MAX, i64::MAX],
        vec![i64::MIN],
        vec![0, i64::MIN],
        vec![0, 0, i64::MIN],
    ]
}

/// H-4 control: the same agreement check rejects the wrapping route.
///
/// Without this, an agreement property that had stopped comparing anything would
/// still pass. The control routes the sampled pairs through the wrapping defect
/// and requires at least one disagreement.
#[test]
fn the_agreement_property_rejects_the_wrapping_route() {
    let disagreements = sampled_pairs()
        .filter(|(lhs, rhs)| lhs.len() == rhs.len())
        .filter(|(lhs, rhs)| wrapping_disagrees(lhs, rhs))
        .count();
    assert!(
        disagreements > 0,
        "the wrapping route must disagree with the reference on at least one sampled pair, or the \
         agreement property measures nothing"
    );
}

/// Every ordered pair of the sample lanes.
fn sampled_pairs() -> impl Iterator<Item = (Vec<i64>, Vec<i64>)> {
    let lanes = sample_lanes();
    lanes
        .clone()
        .into_iter()
        .flat_map(move |lhs| lanes.clone().into_iter().map(move |rhs| (lhs.clone(), rhs)))
}

/// Whether the wrapping defect disagrees with the reference on one pair.
///
/// The decision is one named question so the caller can count it without
/// carrying the comparison inline.
fn wrapping_disagrees(lhs: &[i64], rhs: &[i64]) -> bool {
    let case = case_for(lhs, rhs);
    !evaluate(&case)
        .judge(&wrapping_observation(&case))
        .is_agreement()
}
