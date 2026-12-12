//! Replay the ADR-0009 admission rule table in Rust over every abstract state.
//!
//! The Python gate and this interpreter read the same data file. They are not
//! compared as two implementations: the Python gate emits one SHA-256 over the
//! ordered stream of `(state, level, sorted reasons)` for all 345,600 states,
//! and this replay must reproduce it. A digest over every field catches a
//! difference a histogram could let cancel.
//!
//! `model` parses the table and decides one state; `digest` enumerates the
//! product, hashes the canonical stream, and runs the negative controls that
//! require an altered table to move the digest. Nothing here reads the
//! production gate: the replay is of the committed rule data, which the table's
//! own Python test holds equal to the gate.

#[path = "evidence_gate/digest.rs"]
mod digest;
#[path = "evidence_gate/model.rs"]
mod model;
#[path = "evidence_gate/sha256.rs"]
mod sha256;
