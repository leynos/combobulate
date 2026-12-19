//! The compile-**pass** half of the facade and identity public contracts.
//!
//! `tests/non_exhaustive_contract.rs` builds this binary and requires it to
//! succeed. It is the evidence that a downstream caller can still use every
//! non-exhaustive type the way the documentation says: match with a wildcard or
//! `..`, read what a real run reported, and build the engine through its
//! constructor. A contract that had hardened into "unusable outside the crate"
//! would fail this file's own compilation.
//!
//! Its sibling `exhaustive.rs` states the other direction and is expected never
//! to build.

use combobulate::{Array, Dtype, Failure, NativeExecutor, Stage, add};
use combobulate_identity::{
    I64Vector, VectorLimit, checked_i64_vector, identity_i64, read_i64, total_i64_vector,
};

/// Names the [`Dtype`] a value holds, allowing for a variant added later.
fn describe_dtype(dtype: Dtype) -> &'static str {
    match dtype {
        Dtype::I64 => "i64",
        // The wildcard is what `#[non_exhaustive]` requires of a caller, and
        // writing it here is the behaviour the attribute exists to force.
        _ => "another dtype",
    }
}

/// Names the [`Stage`] a failure came from.
fn describe_stage(stage: Stage) -> &'static str {
    match stage {
        Stage::Preparation => "preparation",
        Stage::Execution => "execution",
        _ => "another stage",
    }
}

/// Reads a [`Failure`]'s code and its fields through the `..` pattern.
///
/// A struct-variant pattern is how a caller destructures a non-exhaustive
/// variant: naming every field would break when a later release adds one, so
/// `..` is the form that keeps compiling.
fn describe_failure(failure: Failure) -> String {
    match failure {
        Failure::ShapeAgreement { lhs_len, rhs_len, .. } => {
            format!("ShapeAgreement({lhs_len}, {rhs_len})")
        }
        Failure::IntegerOverflow { position, .. } => format!("IntegerOverflow({position})"),
        Failure::CountTooLarge { rank, .. } => format!("CountTooLarge({rank})"),
        _ => "another failure".to_owned(),
    }
}

/// Builds the engine the only two ways a caller may.
fn engines() -> (NativeExecutor, NativeExecutor) {
    (NativeExecutor::sequential(), NativeExecutor::default())
}

/// Matches a refusal while tolerating a variant a later release adds.
fn describe_refusal(limit: VectorLimit) -> &'static str {
    match limit {
        VectorLimit::ExceedsLimit => "exceeds-limit",
        _ => "another-refusal",
    }
}

/// Uses the identity producer through its public view and operations only.
fn identity_cells() -> Vec<i64> {
    let cells = [7_i64, -3, 7, 0];
    let admitted = checked_i64_vector(&cells, 4).expect("four cells fit four");
    let kept = identity_i64(admitted);
    let read: Option<i64> = read_i64(kept, 1);
    let total: I64Vector<'_> = total_i64_vector(&cells);
    assert_eq!(read, Some(-3), "identity keeps the second cell");
    assert_eq!(kept.as_slice(), &cells, "the view borrows the original cells");
    assert_eq!(total.get(3), Some(0), "the public getter reads the last cell");
    assert_eq!(
        describe_refusal(VectorLimit::ExceedsLimit),
        "exceeds-limit",
        "the refusal is still matchable with a wildcard"
    );
    kept.as_slice().to_vec()
}

fn main() {
    let engine = engines().0;
    let _ = identity_cells();
    let values = Array::from_i64(vec![1, 2, 3]);
    println!("dtype: {}", describe_dtype(values.dtype()));

    let error = add()
        .apply(&values.expr(), &Array::from_i64(vec![1, 2]).expr())
        .prepare(&engine)
        .expect_err("operands of different lengths cannot be prepared");
    let failures = error.failures().to_vec();
    println!(
        "stage: {}; failures: {}",
        describe_stage(error.stage()),
        failures.into_iter().map(describe_failure).collect::<Vec<String>>().join(", ")
    );
}
