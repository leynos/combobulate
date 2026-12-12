//! The independent semantic-example runner.
//!
//! Combobulate records 76 golden cases in `spec/examples.json` and, until this
//! binary, only a Python documentation model evaluated them. Nothing showed that
//! the Rust library met those expectations. This suite closes that gap without
//! letting the library judge itself: it decodes each case into
//! `combobulate-reference`, an evaluator that shares no code with any route,
//! and compares the two under a judgement that refuses to pass on anything but
//! exact agreement.
//!
//! The submodules are `#[path]` children of this one binary so the decoder,
//! the harness, and the report are compiled once. Each owns one obligation:
//!
//! - [`scalar`] and [`decode`] read the document losslessly.
//! - [`replay`] lists the golden cases as `rstest` rows and judges each.
//! - [`report`] records, per case, what the production route did.
//!
//! The suite runs no subprocess, so it is not in nextest's `nested-cargo` group.

#[path = "semantic_examples/bdd.rs"]
mod bdd;
#[path = "semantic_examples/case_json.rs"]
mod case_json;
#[path = "semantic_examples/case_round_trip.rs"]
mod case_round_trip;
#[path = "semantic_examples/controls.rs"]
mod controls;
#[path = "semantic_examples/controls_negative.rs"]
mod controls_negative;
#[path = "semantic_examples/decode/mod.rs"]
mod decode;
#[path = "semantic_examples/differential.rs"]
mod differential;
#[path = "semantic_examples/replay.rs"]
mod replay;
#[path = "semantic_examples/report.rs"]
mod report;
#[path = "semantic_examples/round_trip.rs"]
mod round_trip;
#[path = "semantic_examples/route/mod.rs"]
mod route;
#[path = "semantic_examples/scalar.rs"]
mod scalar;
