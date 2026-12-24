//! A downstream struct-literal construction of [`I64Vector`] must not compile.
//!
//! The fields are private to the producer, so a consumer cannot build the view
//! by naming its representation; it constructs one through the public checked
//! or total constructor. `tests/non_exhaustive_contract.rs` requires this
//! build to fail with E0451; a successful build would mean the representation
//! had become constructible outside the crate.
//!
//! The body is gated on a `cfg` the manifest declares and an ordinary build
//! never sets, so only the contract test compiles it.

#[cfg(nonexhaustive_contract)]
fn main() {
    use combobulate_identity::I64Vector;

    let _ = I64Vector { values: &[] };
}

#[cfg(not(nonexhaustive_contract))]
fn main() {}
