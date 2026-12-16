//! The feature file's three scenarios, bound to the identity crate's public names.
//!
//! The world stores the cells a `Given` step names and the limit, then whatever
//! the `When` step observed. Every `Then` step asserts a value written beside
//! its scenario rather than re-deriving it from the input.
//!
//! The admitted view borrows for `'static`, so the world holds a leaked slice:
//! a world outlives every step's borrow, so it could not hand out a view
//! referring into its own cells. Leaking the handful a scenario names keeps the
//! view genuinely borrowed and released with the test process.

use combobulate_identity::{I64Vector, VectorLimit, checked_i64_vector, identity_i64};
use combobulate_test_macros::allow_fixture_expansion_lints;
use rstest_bdd_macros::{given, scenario, then, when};

/// The cells one scenario supplies, the limit it asks for, and what it observed.
#[derive(Debug, Default)]
struct World {
    /// The cells the `Given` step named.
    cells: Vec<i64>,
    /// The inclusive limit the `Given` step named.
    limit: usize,
    /// The admitted-and-identified view, when the `When` step produced one.
    admitted: Option<I64Vector<'static>>,
    /// The refusal, when the `When` step observed one.
    refused: Option<VectorLimit>,
}

/// Returns a `'static` slice holding `cells`.
fn leaked(cells: &[i64]) -> &'static [i64] { Box::leak(cells.to_vec().into_boxed_slice()) }

#[allow_fixture_expansion_lints]
#[rstest::fixture]
fn world() -> World { World::default() }

#[given("the cells [7, -3, 7, 0] and the limit 4")]
fn four_cells_at_four(world: &mut World) {
    world.cells = vec![7, -3, 7, 0];
    world.limit = 4;
}

#[given("the cells [] and the limit 0")]
fn empty_cells_at_zero(world: &mut World) {
    world.cells = Vec::new();
    world.limit = 0;
}

#[given("the cells [7, -3, 7, 0] and the limit 3")]
fn four_cells_at_three(world: &mut World) {
    world.cells = vec![7, -3, 7, 0];
    world.limit = 3;
}

#[when("the consumer admits the cells and applies identity")]
fn admits_and_identifies(world: &mut World) {
    let cells = leaked(&world.cells);
    let view = checked_i64_vector(cells, world.limit).expect("this scenario's limit admits");
    world.admitted = Some(identity_i64(view));
}

#[when("the consumer asks for an admission")]
fn asks_for_an_admission(world: &mut World) {
    let cells = leaked(&world.cells);
    world.refused = checked_i64_vector(cells, world.limit).err();
}

#[then("the view holds 4 cells")]
fn view_holds_four(world: &World) {
    let view = world
        .admitted
        .expect("the `When` step must have admitted a view");
    assert_eq!(
        view.len(),
        4,
        "the four-cell scenario must report four cells"
    );
}

#[then("the second cell is -3")]
fn second_cell_is_minus_three(world: &World) {
    let view = world
        .admitted
        .expect("the `When` step must have admitted a view");
    assert_eq!(
        view.get(1),
        Some(-3),
        "identity must keep the second cell at index one"
    );
}

#[then("the view holds 0 cells")]
fn view_holds_none(world: &World) {
    let view = world
        .admitted
        .expect("the `When` step must have admitted a view");
    assert_eq!(view.len(), 0, "the empty scenario must report no cells");
}

#[then("the view is empty")]
fn view_is_empty(world: &World) {
    let view = world
        .admitted
        .expect("the `When` step must have admitted a view");
    assert!(
        view.is_empty(),
        "the empty scenario must report itself empty"
    );
}

#[then("the request is refused by the limit")]
fn refused_by_the_limit(world: &World) {
    assert_eq!(
        world.refused,
        Some(VectorLimit::ExceedsLimit),
        "a request longer than its limit must be refused with the limit failure"
    );
}

#[then("no view is published")]
fn nothing_is_published(world: &World) {
    assert!(
        world.admitted.is_none(),
        "a refused request must publish no view"
    );
}

/// Binds the four-cell scenario.
#[scenario(
    path = "tests/features/collection_identity.feature",
    name = "A four-cell view is admitted at its own limit"
)]
fn a_four_cell_view_is_admitted(world: World) {
    assert!(
        world.admitted.is_some(),
        "the four-cell scenario must have admitted a view"
    );
}

/// Binds the empty scenario.
#[scenario(
    path = "tests/features/collection_identity.feature",
    name = "An empty view is admitted at a zero limit"
)]
fn an_empty_view_is_admitted(world: World) {
    assert!(
        world.admitted.is_some(),
        "the empty scenario must have admitted a view"
    );
}

/// Binds the refusal scenario.
#[scenario(
    path = "tests/features/collection_identity.feature",
    name = "A view longer than its limit is refused"
)]
fn a_long_view_is_refused(world: World) {
    assert!(
        world.refused.is_some(),
        "the refusal scenario must have observed a refusal"
    );
}
