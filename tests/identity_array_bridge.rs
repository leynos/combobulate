//! The facade's array path and the certified identity view read the same cells.
//!
//! The producer crate is deliberately separate from the facade (ADR-0015), but
//! the plan requires the certified operation to meet the ordinary array route:
//! the same I64 storage drives both. This test builds an `Array`, collects it
//! through the facade's own `identity` expression, and also reads the same
//! buffer through the certified `I64Vector` and `identity_i64`. The two must
//! present identical cells, so a divergence between the ordinary route and the
//! verified one fails here.
//!
//! The bridge is the array's borrowed slice: `Array::as_i64_slice` is the public
//! safe boundary the plan names, and `checked_i64_vector` is the conversion into
//! the verified representation. Nothing here reads private representation.
//!
//! Boundary limit: the facade's `Unary::apply` clones the expression handle and
//! does not call `identity_i64`, so this test shows value agreement and shared
//! buffers; it does not attribute the producer's verified contract to the facade
//! executor. That wider boundary requires owner direction.

use combobulate::{Array, identity};
use combobulate_identity::{I64Vector, VectorLimit, checked_i64_vector, identity_i64, read_i64};
use pretty_assertions::assert_eq;

/// The cells both routes are driven with; not palindromic, with a repeat.
const CELLS: [i64; 4] = [7, -3, 7, 0];

/// The facade's identity route and the certified view present the same cells.
#[test]
fn the_array_route_and_the_certified_view_agree() {
    let array = Array::from_i64(CELLS.to_vec());
    let collected = array
        .expr()
        .then(&identity())
        .collect()
        .expect("an input-only expression cannot fail");
    let facade_cells = collected
        .as_i64_slice()
        .expect("the facade's only dtype is I64");

    let view = checked_i64_vector(
        array.as_i64_slice().expect("the array's buffer is I64"),
        array.len(),
    )
    .expect("the array's own length fits a limit of that length");
    let kept: I64Vector<'_> = identity_i64(view);

    assert_eq!(
        facade_cells,
        kept.as_slice(),
        "the ordinary identity route and the certified view must read one buffer"
    );
    assert_eq!(
        read_i64(kept, 1),
        Some(-3),
        "the certified read agrees with the second cell the facade collected"
    );
    assert_eq!(
        kept.as_slice().as_ptr(),
        array
            .as_i64_slice()
            .expect("the array's buffer is I64")
            .as_ptr(),
        "the certified view borrows the array's buffer rather than copying it (V032)"
    );
    assert_eq!(
        facade_cells.as_ptr(),
        array
            .as_i64_slice()
            .expect("the array's buffer is I64")
            .as_ptr(),
        "the collected facade result shares the input buffer rather than copying it"
    );
}

/// A bridge over an empty array agrees and publishes no cells.
#[test]
fn the_bridge_agrees_on_an_empty_array() {
    let array = Array::from_i64(Vec::new());
    let view = checked_i64_vector(
        array.as_i64_slice().expect("the array's buffer is I64"),
        array.len(),
    )
    .expect("an empty array fits a zero limit");
    assert_eq!(
        identity_i64(view).as_slice(),
        &[] as &[i64],
        "both routes present no cells for an empty array"
    );
}

/// A request beyond an explicit limit is refused by the same rule the facade uses.
#[test]
fn the_certified_limit_matches_the_array_length() {
    let array = Array::from_i64(CELLS.to_vec());
    assert_eq!(
        checked_i64_vector(array.as_i64_slice().expect("I64"), array.len() - 1).err(),
        Some(VectorLimit::ExceedsLimit),
        "a limit one below the array length refuses, as the plan's policy states"
    );
}
