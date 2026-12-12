//! Handwritten rows, the cost-case replay, staging agreement and A2.
//!
//! Each row states its expected outcome by hand rather than deriving it, so a
//! changed zero-first rule, limit comparison or representability bound has to
//! contradict a written expectation. The cost cases are read from
//! `spec/cost-cases.json`, so the documentation example and the shipped body
//! cannot drift apart. The staging table computes every case in a `const`
//! initialiser, which is B01's constant-evaluation evidence.

use camino::Utf8Path;
use cap_std::{ambient_authority, fs_utf8::Dir};
use combobulate_kernel::cardinality::{
    CardinalityFailure,
    checked_cardinality,
    checked_cardinality_within,
};
use rstest::rstest;
use serde_json::Value;

use super::model::HALF;

/// Accepted counts, with the shape's own expectation written by hand.
#[rstest]
#[case::scalar(&[], Ok(1))]
#[case::empty_vector(&[0], Ok(0))]
#[case::zero_first(&[0, 2, 3], Ok(0))]
#[case::zero_middle(&[2, 0, 3], Ok(0))]
#[case::zero_last(&[2, 3, 0], Ok(0))]
#[case::matrix(&[4096, 4096], Ok(16_777_216))]
#[case::one_extent(&[7], Ok(7))]
#[case::largest_extent(&[usize::MAX], Ok(usize::MAX))]
#[case::largest_then_one(&[usize::MAX, 1], Ok(usize::MAX))]
#[case::half_width_pair(&[HALF, 2], Ok(HALF * 2))]
#[case::i64_boundary(&[usize::MAX >> 1], Ok(usize::MAX >> 1))]
#[case::zero_wins_over_overflow(&[usize::MAX, usize::MAX, 0], Ok(0))]
fn accepted_counts_are_exact(
    #[case] shape: &[usize],
    #[case] expected: Result<usize, CardinalityFailure>,
) {
    assert_eq!(
        checked_cardinality(shape),
        expected,
        "the shipped body must return the exact count for {shape:?}"
    );
}

/// Refused counts, each because its product does not fit `usize`.
#[rstest]
#[case::overflowing_pair(&[usize::MAX, 2])]
#[case::half_width_square(&[HALF, HALF])]
#[case::two_above_the_top(&[1 << (usize::BITS - 1), 2])]
#[case::three_large_extents(&[HALF, HALF, 2])]
fn unrepresentable_products_are_refused(#[case] shape: &[usize]) {
    assert_eq!(
        checked_cardinality(shape),
        Err(CardinalityFailure::ExceedsLimit),
        "an unrepresentable product must be refused, never wrapped: {shape:?}"
    );
}

/// The limit comparison is inclusive, and a zero limit still admits zero.
#[rstest]
#[case::equal(&[2, 3], 6, Ok(6))]
#[case::one_below(&[2, 3], 5, Err(CardinalityFailure::ExceedsLimit))]
#[case::one_above(&[2, 3], 7, Ok(6))]
#[case::scalar_under_zero(&[], 0, Err(CardinalityFailure::ExceedsLimit))]
#[case::empty_frame_under_zero(&[0], 0, Ok(0))]
#[case::zero_wins_under_zero(&[0, usize::MAX], 0, Ok(0))]
fn the_limit_decides_the_outcome(
    #[case] shape: &[usize],
    #[case] limit: usize,
    #[case] expected: Result<usize, CardinalityFailure>,
) {
    assert_eq!(
        checked_cardinality_within(shape, limit),
        expected,
        "the inclusive limit must decide the outcome for {shape:?} under {limit}"
    );
}

/// Reads one cost case from the committed table.
fn cost_case(id: &str) -> Value {
    let document: Value = serde_json::from_str(include_str!("../../spec/cost-cases.json"))
        .expect("the cost-case table must be valid JSON");
    document
        .get("cases")
        .expect("the table must hold a cases array")
        .as_array()
        .expect("the cases field must be an array")
        .iter()
        .find(|case| case.get("id").and_then(Value::as_str) == Some(id))
        .expect("the named cost case must exist")
        .clone()
}

/// The limit a cost case's declared target width models.
///
/// A 32-bit case is replayed here as a product under `u32::MAX`, because this
/// repository has one 64-bit target; it is a model-arithmetic check, not
/// evidence about a 32-bit build.
fn case_limit(case: &Value) -> usize {
    let bits = case
        .get("target_bits")
        .expect("a cost case must declare its target width")
        .as_u64()
        .expect("a target width is a non-negative integer");
    if bits == 32 {
        usize::try_from(u32::MAX).expect("a 32-bit limit fits usize")
    } else {
        assert_eq!(
            usize::BITS,
            64,
            "a 64-bit cost case needs a 64-bit target to replay its extents"
        );
        usize::MAX
    }
}

/// The outcome a cost case's `expected` field names.
enum Expectation {
    /// The case publishes this exact count.
    Count(usize),
    /// The case's product does not fit the modelled target.
    Overflow,
}

/// Read a cost case's expectation.
fn case_expected(case: &Value) -> Expectation {
    match case
        .get("expected")
        .expect("a cost case must declare its expectation")
    {
        Value::String(word) => {
            assert_eq!(
                word.as_str(),
                "overflow",
                "a textual expectation is the word \"overflow\""
            );
            Expectation::Overflow
        }
        Value::Number(number) => Expectation::Count(
            usize::try_from(
                number
                    .as_u64()
                    .expect("an expected count is a non-negative integer"),
            )
            .expect("an expected count fits usize"),
        ),
        other => {
            panic!("a cost case expectation is a count or \"overflow\", got {other}")
        }
    }
}

/// The product cost cases K06 to K09 replay against the shipped body.
#[rstest]
#[case::k06("K06")]
#[case::k07("K07")]
#[case::k08("K08")]
#[case::k09("K09")]
fn product_cost_cases_replay(#[case] id: &str) {
    let case = cost_case(id);
    let shape: Vec<usize> = case
        .get("shape")
        .expect("a product case must hold a shape array")
        .as_array()
        .expect("the shape field must be an array")
        .iter()
        .map(|extent| {
            usize::try_from(
                extent
                    .as_u64()
                    .expect("a product extent is a non-negative integer"),
            )
            .expect("a product extent fits this target")
        })
        .collect();
    let expected = match case_expected(&case) {
        Expectation::Count(count) => Ok(count),
        Expectation::Overflow => Err(CardinalityFailure::ExceedsLimit),
    };

    assert_eq!(
        checked_cardinality_within(&shape, case_limit(&case)),
        expected,
        "cost case {id} must replay under its declared target width"
    );
}

/// The shipped body's `const` outcomes agree with its run-time outcomes.
///
/// Each element is computed in a `const` initialiser, so a body the const
/// evaluator rejects fails the build rather than this run.
const STAGED_CASES: [(&[usize], Result<usize, CardinalityFailure>); 5] = [
    (&[], checked_cardinality(&[])),
    (&[0], checked_cardinality(&[0])),
    (&[4096, 4096], checked_cardinality(&[4096, 4096])),
    (
        &[usize::MAX, usize::MAX, 0],
        checked_cardinality(&[usize::MAX, usize::MAX, 0]),
    ),
    (&[usize::MAX, 2], checked_cardinality(&[usize::MAX, 2])),
];

#[test]
fn the_const_outcomes_agree_with_the_runtime_ones() {
    for (shape, staged) in STAGED_CASES {
        assert_eq!(
            checked_cardinality(shape),
            staged,
            "the const and runtime outcomes must agree for {shape:?}"
        );
    }
}

/// The positive root must not fix the width with a `global` directive (A2).
///
/// A `global size_of usize` item would turn the product theorem into a claim
/// about one pointer width. The static check reads the two files the positive
/// root compiles.
#[test]
fn the_positive_root_states_no_global_width() {
    let root = Dir::open_ambient_dir(
        Utf8Path::new(env!("CARGO_MANIFEST_DIR")),
        ambient_authority(),
    )
    .expect("the repository root must be openable");
    for relative in [
        "crates/combobulate-kernel/verus/cardinality.rs",
        "crates/combobulate-kernel/verus/cardinality_contract.rs",
    ] {
        let text = root
            .read_to_string(relative)
            .expect("the positive root must be readable");
        assert!(
            !text
                .lines()
                .any(|line| line.trim_start().starts_with("global ")),
            concat!(
                "the positive root must not fix the width with a `global` item: ",
                "the proof is about both pointer widths Verus admits"
            )
        );
    }
}
