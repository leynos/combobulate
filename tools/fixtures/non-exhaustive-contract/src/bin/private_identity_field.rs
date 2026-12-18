//! A downstream read of [`I64Vector`]'s cell field must not compile.
//!
//! The cells are private to the producer: a consumer reads them through the
//! public methods or the exported proof view, never through representation.
//! `tests/non_exhaustive_contract.rs` requires this build to fail with E0616;
//! a successful build would mean the storage field had become public.
//!
//! The body is gated on a `cfg` the manifest declares and an ordinary build
//! never sets, so only the contract test compiles it.

#[cfg(nonexhaustive_contract)]
fn main() {
    use combobulate_identity::total_i64_vector;

    let cells = [7_i64, -3, 7, 0];
    let view = total_i64_vector(&cells);
    let _ = view.values;
}

#[cfg(not(nonexhaustive_contract))]
fn main() {}
