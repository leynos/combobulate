//! The facade's handwritten rows, rendering and differential check.
//!
//! The rows state the public outcome by hand, including the I64 boundary the
//! kernel alone does not observe. The snapshot pins the refusal's rendering and
//! code, which is what a consumer sees. The differential check asks the
//! independent reference oracle the same question through its `BatchAxis`
//! operation and requires agreement, for the shapes whose rank admits an axis.

use combobulate::{Failure, cardinality};
use combobulate_reference::{Case, Judgement, Observed, Operand, Operation, Scalar, evaluate};
use proptest::prelude::*;
use rstest::rstest;

// The I64-boundary rows below name counts above `i64::MAX`, which only a
// 64-bit `usize` can represent. The repository's pinned target is 64-bit
// (OD-2); a 32-bit build states that this evidence does not apply rather than
// silently reinterpreting the rows.
const _: () = assert!(
    usize::BITS == 64,
    "the I64-boundary cardinality rows are 64-bit target evidence"
);

/// One facade outcome under the language's I64 count bound.
#[rstest]
#[case::scalar(&[], Some(1))]
#[case::empty_vector(&[0], Some(0))]
#[case::matrix(&[4096, 4096], Some(16_777_216))]
#[case::zero_wins_over_overflow(&[usize::MAX, usize::MAX, 0], Some(0))]
#[case::i64_maximum(&[usize::MAX >> 1], Some(usize::MAX >> 1))]
#[case::largest_fitting_pair(&[usize::MAX >> 1, 1], Some(usize::MAX >> 1))]
#[case::i64_maximum_plus_one(&[1 << 63], None)]
#[case::i64_power_pair(&[1 << 32, 1 << 31], None)]
#[case::machine_overflow(&[usize::MAX, 2], None)]
fn the_public_count_is_bounded_by_i64(#[case] shape: &[usize], #[case] expected: Option<usize>) {
    match expected {
        Some(count) => assert_eq!(
            cardinality(shape),
            Ok(count),
            "the facade must publish the exact count for {shape:?}"
        ),
        None => {
            let failure = cardinality(shape).expect_err("the count exceeds the I64 bound");
            assert_eq!(
                failure.code(),
                "CountTooLarge",
                "the refusal must carry the registered code"
            );
            // The variant is `#[non_exhaustive]`, so an external consumer
            // destructures it with `..` and reads the rank it published.
            match failure {
                Failure::CountTooLarge { rank, .. } => {
                    assert_eq!(rank, shape.len(), "the refusal must name the shape's rank")
                }
                _ => panic!("an unrepresentable count must be CountTooLarge"),
            }
        }
    }
}

/// The refusal renders its code and rank in the order a reader needs.
///
/// The snapshot is the stable boundary a consumer sees: the registered code
/// and the rendered sentence. It is paired with the equality above, so a
/// contract change has to move both.
#[test]
fn the_refusal_renders_its_code_and_rank() {
    let failure = cardinality(&[usize::MAX, 2]).expect_err("the count exceeds the I64 bound");
    let rendered = format!("code: {}\n{failure}", failure.code());
    insta::with_settings!({ snapshot_path => "../snapshots" }, {
        insta::assert_snapshot!("cardinality_count_too_large", rendered);
    });
}

/// The outcome the independent reference oracle requires for `shape`.
///
/// The reference's `BatchAxis` operation also checks an axis, so it can only
/// speak for a shape with at least one extent; the scalar shape has no axis to
/// name and is covered by the handwritten rows instead.
fn reference_agrees(shape: &[usize]) -> bool {
    let case = Case::new(
        "EX-T".to_owned(),
        "SC-08".to_owned(),
        Operation::BatchAxis {
            shape: shape.to_vec(),
            axis: 0,
        },
    );
    let observed = match cardinality(shape) {
        Ok(count) => Observed::Value(Operand::Scalar(Scalar::I64(
            i64::try_from(count).expect("the facade's published count fits I64"),
        ))),
        Err(failure) => Observed::error(failure.code()),
    };
    evaluate(&case).judge(&observed) == Judgement::Agrees
}

/// The facade agrees with the reference on the cases with a named axis.
#[rstest]
#[case::matrix(&[2, 3])]
#[case::empty_frame(&[0, 2])]
#[case::zero_wins(&[usize::MAX, usize::MAX, 0])]
#[case::machine_overflow(&[usize::MAX, 2])]
#[case::i64_power_pair(&[1 << 32, 1 << 31])]
#[case::i64_maximum(&[usize::MAX >> 1])]
#[case::i64_maximum_plus_one(&[1 << 63])]
fn the_facade_and_the_reference_agree(#[case] shape: &[usize]) {
    assert!(
        reference_agrees(shape),
        "the facade must agree with the independent reference on {shape:?}"
    );
}

/// Non-empty shapes drawn from the boundaries that decide the count.
fn non_empty_shape() -> impl Strategy<Value = Vec<usize>> {
    let extent = prop_oneof![
        Just(0_usize),
        Just(1_usize),
        2_usize..=4096,
        Just((1 << 31) - 1),
        Just(1 << 31),
        Just(1 << 32),
        Just(usize::MAX),
    ];
    prop::collection::vec(extent, 1..=4)
}

proptest! {
    /// The reference and the facade agree over generated non-empty shapes.
    #[test]
    fn the_reference_agrees_on_generated_shapes(shape in non_empty_shape()) {
        prop_assert!(
            reference_agrees(&shape),
            "the facade must agree with the reference on {:?}",
            shape
        );
    }
}
