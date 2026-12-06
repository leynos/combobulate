//! OIB-4 as a compile-time contract: a `Verdict` cannot be forged.
//!
//! The reference oracle is only independent while the expected side of every
//! comparison can come from nowhere but [`combobulate_reference::evaluate`]. A
//! harness that could build its own `Verdict` could make the route and the
//! expectation agree by construction, which is exactly the failure the oracle
//! exists to prevent.
//!
//! That guarantee is a property of Rust's privacy rules, so the only test that
//! observes it is a program which tries to break it and must fail to compile.
//! `tools/fixtures/reference-verdict-ui` is that program: it calls the crate's
//! own constructor. Its build failure, and the specific diagnostic it fails
//! with, are the evidence.
//!
//! The fixture lives in its own workspace because a `trybuild` case run from
//! this package would copy the whole root dev-dependency graph into a nested
//! build, which is the shape of the `[>8160s]` incident
//! `tests/cardinality_probe_ui.rs` records. The reference crate declares no
//! dependency at all, so this fixture's nested build compiles one small crate.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

/// The fixture whose build must fail, relative to the repository root.
const FORGING_FIXTURE: &str = "tools/fixtures/reference-verdict-ui";

/// The compiler's code for a call to a private associated function.
///
/// Requiring this exact code keeps an unrelated failure — a lost dependency, a
/// renamed type — from being read as a working privacy boundary. `E0624` is
/// "associated function is private", which is the OIB-4 claim and nothing else.
const PRIVATE_FUNCTION: &str = "E0624";

/// The fixture's manifest, resolved from the repository root Cargo sets.
fn fixture_manifest() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(FORGING_FIXTURE)
        .join("Cargo.toml")
}

/// Builds the forging fixture, returning its status and rendered diagnostics.
///
/// `CARGO_TARGET_DIR` is redirected into nextest's per-test temporary directory
/// so the fixture never writes into either workspace's `target/`, and the
/// caller's build selectors are removed so the fixture's result depends on its
/// own manifest rather than on how the suite was invoked. `--locked` makes a
/// stale fixture lockfile fail here rather than silently re-resolving, and
/// `--offline` keeps the check hermetic: the fixture's only dependency is a
/// path, so a network fetch would mean something had gone wrong.
fn build_forging_fixture() -> std::io::Result<std::process::Output> {
    let target_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("reference-verdict-ui");
    let mut command = Command::new(env!("CARGO"));
    command
        .args([
            "build",
            "--locked",
            "--offline",
            "--message-format=short",
            "--manifest-path",
        ])
        .arg(fixture_manifest())
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("CARGO_TARGET_DIR", target_dir);
    for name in ["RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_TARGET"] {
        command.env_remove(name);
    }
    command.output()
}

/// OIB-4: a program outside the crate cannot construct a `Verdict`.
#[test]
fn a_verdict_cannot_be_constructed_outside_the_reference_crate() {
    let output = build_forging_fixture().expect("the forging fixture's Cargo child must start");
    let diagnostics = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        !output.status.success(),
        concat!(
            "the fixture must not build, because a `Verdict` built outside the crate would let ",
            "a harness agree with itself.\nA successful build means the constructor is public ",
            "and OIB-4 no longer holds.\ndiagnostics:\n{}"
        ),
        diagnostics
    );
    assert!(
        diagnostics.contains(PRIVATE_FUNCTION) && diagnostics.contains("private"),
        "the build must fail because the constructor is private, not for some unrelated \
         reason.\ndiagnostics:\n{diagnostics}"
    );
}

/// The fixture is really in the tree, so a missing directory is not read as a
/// passing absence.
#[test]
fn the_forging_fixture_manifest_is_in_the_tree() {
    assert!(
        fixture_manifest().is_file(),
        "the forging fixture must exist at {FORGING_FIXTURE}, or the check above passes for the \
         wrong reason"
    );
}
