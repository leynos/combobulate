//! The feature file's scenarios, bound to the public query.
//!
//! The world holds the shape the `Given` steps build and the outcome the
//! `When` step asked for. Staging agreement is an `rstest` case in the
//! neighbouring module rather than a scenario, because a constant baked into a
//! step would observe nothing.

use combobulate::{Failure, cardinality};
use combobulate_test_macros::allow_fixture_expansion_lints;
use rstest_bdd_macros::{given, scenario, then, when};

/// The shape and outcome one scenario builds up.
#[derive(Debug, Default)]
struct World {
    /// The shape's extents.
    shape: Vec<usize>,
    /// The outcome the `When` step observed, if it ran.
    outcome: Option<Result<usize, Failure>>,
}

#[allow_fixture_expansion_lints]
#[rstest::fixture]
fn world() -> World { World::default() }

#[given("the shape []")]
fn scalar_shape(world: &mut World) { world.shape = Vec::new(); }

#[given("the shape [0]")]
fn empty_vector_shape(world: &mut World) { world.shape = vec![0]; }

#[given("the shape [4096, 4096]")]
fn matrix_shape(world: &mut World) { world.shape = vec![4096, 4096]; }

#[given("the shape [4294967296, 2147483648]")]
fn i64_boundary_shape(world: &mut World) { world.shape = vec![1 << 32, 1 << 31]; }

#[given("a shape whose first two extents are the largest machine integer")]
fn largest_prefix(world: &mut World) { world.shape = vec![usize::MAX, usize::MAX]; }

#[given("whose last extent is 0")]
fn zero_last_extent(world: &mut World) { world.shape.push(0); }

#[given("a shape whose extents are the largest machine integer and 2")]
fn overflowing_pair(world: &mut World) { world.shape = vec![usize::MAX, 2]; }

#[when("the consumer asks for its cardinality")]
fn asks_for_cardinality(world: &mut World) { world.outcome = Some(cardinality(&world.shape)); }

#[then("the cardinality is 1")]
fn cardinality_is_one(world: &World) {
    assert_eq!(
        world.outcome,
        Some(Ok(1)),
        "the scalar scenario must observe one cell"
    );
}

#[then("the cardinality is 0")]
fn cardinality_is_zero(world: &World) {
    assert_eq!(
        world.outcome,
        Some(Ok(0)),
        "the empty scenario must observe no cells"
    );
}

#[then("the cardinality is 16777216")]
fn cardinality_is_the_matrix_product(world: &World) {
    assert_eq!(
        world.outcome,
        Some(Ok(16_777_216)),
        "the matrix scenario must observe the product of its extents"
    );
}

#[then("the request fails with code \"CountTooLarge\"")]
fn request_fails_count_too_large(world: &World) {
    let Some(Err(failure)) = world.outcome else {
        panic!("the refusal scenario must observe a failure");
    };
    assert_eq!(
        failure.code(),
        "CountTooLarge",
        "the refusal must carry the registered code"
    );
}

/// Binds the scalar scenario.
#[scenario(
    path = "tests/features/cardinality.feature",
    name = "A scalar has one cell"
)]
fn a_scalar_has_one_cell(world: World) {
    assert!(
        world.outcome.is_some(),
        "the scenario must ask for the count"
    );
}

/// Binds the empty-vector scenario.
#[scenario(
    path = "tests/features/cardinality.feature",
    name = "An empty vector has no cells"
)]
fn an_empty_vector_has_no_cells(world: World) {
    assert!(
        world.outcome.is_some(),
        "the scenario must ask for the count"
    );
}

/// Binds the matrix scenario.
#[scenario(
    path = "tests/features/cardinality.feature",
    name = "A matrix has the product of its extents"
)]
fn a_matrix_has_the_product_of_its_extents(world: World) {
    assert!(
        world.outcome.is_some(),
        "the scenario must ask for the count"
    );
}

/// Binds the zero-extent scenario.
#[scenario(
    path = "tests/features/cardinality.feature",
    name = "A zero extent wins over an overflowing prefix"
)]
fn a_zero_extent_wins_over_an_overflowing_prefix(world: World) {
    assert!(
        world.outcome.is_some(),
        "the scenario must ask for the count"
    );
}

/// Binds the machine-integer refusal scenario.
#[scenario(
    path = "tests/features/cardinality.feature",
    name = "A count beyond the machine integer is refused"
)]
fn a_count_beyond_the_machine_integer_is_refused(world: World) {
    assert!(
        world.outcome.is_some(),
        "the scenario must ask for the count"
    );
}

/// Binds the I64 refusal scenario.
#[scenario(
    path = "tests/features/cardinality.feature",
    name = "A count beyond the I64 range is refused"
)]
fn a_count_beyond_the_i64_range_is_refused(world: World) {
    assert!(
        world.outcome.is_some(),
        "the scenario must ask for the count"
    );
}
