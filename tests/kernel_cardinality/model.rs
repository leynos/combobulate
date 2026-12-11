//! The independent oracle, the generators and the negative-control defect.
//!
//! The oracle folds the extents with `u128` saturating multiplication and
//! converts once, so it shares no code with the kernel's `usize` loop. The
//! multiply-before-zero copy exists only as a negative control: the same
//! oracle property must reject it, which is what shows the property can fail.

use std::cell::RefCell;

use combobulate_kernel::cardinality::CardinalityFailure;
use proptest::{
    prelude::*,
    test_runner::{Config, TestRng, TestRunner},
};

/// Half the pointer width in cells, as an extent.
pub const HALF: usize = 1 << (usize::BITS >> 1);

/// The largest extent below `HALF`.
const HALF_BELOW: usize = HALF - 1;

/// The independent oracle: the model outcome for `shape` under `limit`.
///
/// The fold saturates rather than wraps, so a product beyond `u128` is refused
/// rather than mistaken for a smaller number. A later zero still annihilates a
/// saturated prefix, which is the zero-first rule stated arithmetically.
pub fn oracle(shape: &[usize], limit: usize) -> Result<usize, CardinalityFailure> {
    let product = shape.iter().fold(1_u128, |product, &extent| {
        product.saturating_mul(extent as u128)
    });
    match usize::try_from(product) {
        Ok(count) if count <= limit => Ok(count),
        _ => Err(CardinalityFailure::ExceedsLimit),
    }
}

/// The multiply-before-zero defect, kept only as a negative control.
///
/// A zero extent is remembered rather than returned on, so an overflowing
/// prefix is refused although the true product is zero. This is the defect the
/// roadmap requires the contract to exclude.
pub fn multiply_before_zero(shape: &[usize], limit: usize) -> Result<usize, CardinalityFailure> {
    let mut acc: usize = 1;
    let mut saw_zero = false;
    for &extent in shape {
        if extent == 0 {
            saw_zero = true;
            continue;
        }
        match acc.checked_mul(extent) {
            Some(next) => acc = next,
            None => return Err(CardinalityFailure::ExceedsLimit),
        }
    }
    if saw_zero {
        Ok(0)
    } else if acc > limit {
        Err(CardinalityFailure::ExceedsLimit)
    } else {
        Ok(acc)
    }
}

/// The outcomes a fixed-seed draw observed.
#[derive(Default)]
pub struct Counts {
    /// Shapes holding at least one zero.
    pub zero: usize,
    /// Shapes with no zero whose product fits the limit.
    pub accepted: usize,
    /// Shapes whose product does not fit the limit.
    pub refused: usize,
}

impl Counts {
    /// Record one drawn outcome.
    fn observe(&mut self, outcome: Result<usize, CardinalityFailure>) {
        match outcome {
            Ok(0) => self.zero += 1,
            Ok(_) => self.accepted += 1,
            Err(_) => self.refused += 1,
        }
    }
}

/// Extents drawn from the boundaries that decide the product.
fn extent() -> impl Strategy<Value = usize> {
    prop_oneof![
        Just(0_usize),
        Just(1_usize),
        2_usize..=1024,
        Just(HALF_BELOW),
        Just(HALF),
        Just(HALF + 1),
        Just(usize::MAX - 1),
        Just(usize::MAX),
    ]
}

/// A shape and a limit drawn near its true product.
///
/// The concrete multiply-before-zero disagreement is included as a case so the
/// negative control is guaranteed to see it.
pub fn shape_and_limit() -> impl Strategy<Value = (Vec<usize>, usize)> {
    prop_oneof![
        prop::collection::vec(extent(), 0..=4).prop_flat_map(|shape| {
            let product = shape.iter().fold(1_u128, |product, &extent| {
                product.saturating_mul(extent as u128)
            });
            let limits = prop_oneof![
                Just(0_usize),
                Just(usize::MAX),
                Just(usize::try_from(product.saturating_sub(1)).unwrap_or(usize::MAX)),
                Just(usize::try_from(product).unwrap_or(usize::MAX)),
                Just(usize::try_from(product.saturating_add(1)).unwrap_or(usize::MAX)),
            ];
            (Just(shape), limits)
        }),
        Just((vec![usize::MAX, usize::MAX, 0], usize::MAX)),
    ]
}

/// The configuration every property runs under.
pub fn property_config() -> Config {
    Config {
        cases: 256,
        failure_persistence: None,
        ..Config::default()
    }
}

/// Run `check` over a fixed-seed draw and report what it observed.
///
/// A fixed seed makes the counts reproducible, and the concrete
/// multiply-before-zero disagreement in the strategy makes the defective
/// copy's count certain rather than likely.
pub fn observe<Check>(check: Check) -> Counts
where
    Check: Fn(&[usize], usize) -> Result<usize, CardinalityFailure>,
{
    let config = property_config();
    let algorithm = config.rng_algorithm;
    let mut runner = TestRunner::new_with_rng(config, TestRng::deterministic_rng(algorithm));
    let drawn = RefCell::new(Counts::default());
    runner
        .run(&shape_and_limit(), |(shape, limit)| {
            drawn.borrow_mut().observe(check(&shape, limit));
            Ok(())
        })
        .expect("the strategy must not fail its own run");
    drawn.into_inner()
}

/// Count the inputs on which `check` disagrees with the oracle.
pub fn disagreements<Check>(check: Check) -> usize
where
    Check: Fn(&[usize], usize) -> Result<usize, CardinalityFailure>,
{
    let config = property_config();
    let algorithm = config.rng_algorithm;
    let mut runner = TestRunner::new_with_rng(config, TestRng::deterministic_rng(algorithm));
    let count = RefCell::new(0_usize);
    runner
        .run(&shape_and_limit(), |(shape, limit)| {
            if check(&shape, limit) != oracle(&shape, limit) {
                *count.borrow_mut() += 1;
            }
            Ok(())
        })
        .expect("the strategy must not fail its own run");
    count.into_inner()
}
