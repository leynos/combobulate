//! H-4: the production route agrees with the reference over generated inputs.
//!
//! The golden cases are 76 fixed points; this property is the open space around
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

use combobulate_reference::{Case, Observed, Operation, RefFailure, elementwise_add, evaluate};
use proptest::{
    prelude::*,
    test_runner::{RngSeed, TestRunner},
};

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
    // The boundary values carry heavy weight because a uniform `i64` draw
    // almost never overflows, and two overflowing positions in one lane are
    // rarer still. The tally below requires that shape, so the generator has to
    // produce it often enough for a 256-case run to reach it.
    let value = prop_oneof![
        4 => Just(0_i64),
        5 => Just(i64::MIN),
        5 => Just(i64::MAX),
        2 => Just(-1_i64),
        2 => Just(1_i64),
        3 => any::<i64>(),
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

/// The outcome of running the agreement property over one generated run.
#[derive(Default)]
struct Run {
    /// How many pairs the run drew.
    drawn: usize,
    /// How many of them agreed with the reference.
    agreed: usize,
    /// The classifications the run reached.
    reached: std::collections::BTreeSet<Classification>,
    /// The first pair that disagreed, if any.
    disagreement: Option<String>,
}

/// Runs the agreement property over `cases` generated pairs, tallying them.
///
/// The whole protocol runs inside one `TestRunner`, so the tally is taken from
/// the pairs the generator actually drew rather than from a separate sample. The
/// same function serves the production route and each mutant, which is what makes
/// a control measure the property the production run measures. A fixed seed makes
/// a failure reproducible.
fn run_agreement(route: &dyn Fn(&Case) -> Observation, cases: u32, seed: u64) -> Run {
    let config = ProptestConfig {
        cases,
        rng_seed: RngSeed::Fixed(seed),
        ..ProptestConfig::default()
    };
    let mut runner = TestRunner::new(config);
    let run = std::cell::RefCell::new(Run::default());
    // `TestRunner::run` takes an `Fn`, because proptest may replay a shrunk
    // failure, so the tally is recorded through a cell.
    let outcome = runner.run(&lane_pair(), |(lhs, rhs)| {
        let mut state = run.borrow_mut();
        state.drawn += 1;
        state.reached.insert(classify(&lhs, &rhs));
        let case = case_for(&lhs, &rhs);
        let observation = route(&case);
        // The route is checked on every executed observation, not on a separate
        // sample: a plan that silently changed engine or kernel must fail here.
        if let Some(wrong) = wrong_route(&observation, lhs.as_slice(), rhs.as_slice()) {
            state.disagreement.get_or_insert(wrong);
            return Err(TestCaseError::fail("the route was not the expected one"));
        }
        let observed = observed_of(&observation);
        if evaluate(&case).judge(&observed).is_agreement() {
            state.agreed += 1;
            Ok(())
        } else {
            state
                .disagreement
                .get_or_insert_with(|| format!("{lhs:?} + {rhs:?} -> {observed:?}"));
            Err(TestCaseError::fail(
                "the route disagreed with the reference",
            ))
        }
    });
    if let Err(error) = outcome {
        run.borrow_mut()
            .disagreement
            .get_or_insert_with(|| error.to_string());
    }
    run.into_inner()
}

/// Reports an executed observation whose route is not the expected one.
fn wrong_route(observation: &Observation, lhs: &[i64], rhs: &[i64]) -> Option<String> {
    let Observation::Ran { route, .. } = observation else {
        return None;
    };
    (route.to_string() != EXPECTED_ROUTE)
        .then(|| format!("{lhs:?} + {rhs:?} ran on {route}, not {EXPECTED_ROUTE}"))
}

/// The route an executed addition must report.
const EXPECTED_ROUTE: &str =
    "native.sequential [combobulate_kernel::elementwise_add::add_i64_into]";

/// The production route's observation, as a function of the case.
fn production(case: &Case) -> Observation { NativeSequential.observe(case) }

/// The observation a route produced, for judging.
fn observed_of(observation: &Observation) -> Observed {
    match observation {
        Observation::Ran { observed, .. } | Observation::Refused { observed, .. } => {
            observed.clone()
        }
        Observation::Unsupported | Observation::Panicked => Observed::Panicked,
    }
}

/// H-4: over one generated run, the production route agrees with the reference.
///
/// The tally is taken from the pairs the run actually drew, not from a separate
/// fixed sample, so the evidence for "the generator reaches every
/// classification" is the evidence for the agreement itself.
#[test]
fn the_production_route_agrees_with_the_reference() {
    let run = run_agreement(&production, 256, 0x5eed_1234);
    assert_eq!(
        run.disagreement, None,
        "every generated pair must agree with the reference"
    );
    assert_eq!(
        (run.drawn, run.agreed),
        (256, 256),
        "the run must draw and agree on every case it was asked for"
    );
    for classification in REQUIRED {
        assert!(
            run.reached.contains(&classification),
            "the generated run must reach {classification:?}; reached {:?}",
            run.reached
        );
    }
}

/// H-4 non-vacuity: an executed case names the engine and the SC-12 kernel.
#[test]
fn every_generated_execution_names_the_verified_kernel() {
    for lhs in sample_lanes() {
        for rhs in sample_lanes() {
            let case = case_for(&lhs, &rhs);
            let observation = NativeSequential.observe(&case);
            let Observation::Ran { route, .. } = &observation else {
                continue;
            };
            assert_eq!(
                route.to_string(),
                "native.sequential [combobulate_kernel::elementwise_add::add_i64_into]",
                "{lhs:?} + {rhs:?} must name the sequential engine and the SC-12 kernel"
            );
        }
    }
}

/// H-4 control: the same property rejects the wrapping route.
///
/// The control runs the identical loop over the identical generated pairs, so a
/// property that had stopped discriminating fails its own control.
#[test]
fn the_agreement_property_rejects_the_wrapping_route() {
    // The mutant keeps the real route and substitutes only the value, so the
    // control measures the agreement property rather than the route check.
    let wrapping = |case: &Case| match NativeSequential.observe(case) {
        Observation::Ran { route, .. } => Observation::Ran {
            route,
            observed: wrapping_observation(case),
        },
        other => other,
    };
    let run = run_agreement(&wrapping, 256, 0x5eed_1234);
    assert!(
        run.disagreement.is_some(),
        "the wrapping route must disagree with the reference on at least one generated pair, or \
         the agreement property measures nothing"
    );
    // The run stops at the first disagreement and then replays shrunk
    // candidates, so the draw count is not the configured case count. What
    // matters is that the property noticed a wrong answer at all.
    assert!(run.drawn > 0, "the control must draw at least one pair");
}

/// A fixed set of lanes covering every classification, used by the kernel row.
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
