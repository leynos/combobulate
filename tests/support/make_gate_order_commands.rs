//! Expected Make gate stages and the executor calls they must produce.

use std::process::Command;

use super::{probe::GateProbe, records::Invocation};

/// Expected command stages for the complete ordered Make target.
///
/// `all` runs `lint` and `test` as separate recursive Make invocations, so the
/// preparation stages appear twice. That is not redundancy to be removed: each
/// recursive Make is a fresh process with its own prerequisite graph, and the
/// second pair is what keeps `make test` self-sufficient when a developer runs
/// it alone.
///
/// Both invocations build the gate. `lint` gained `prepare-ui-gate` because the
/// hosted lane runs `make lint` and then the coverage action, which invokes
/// `cargo llvm-cov nextest` itself and never runs `make test`; without the
/// prerequisite a hosted runner reaches the root gate test with no prebuilt
/// binary.
///
/// `gate-formatting` follows `fmt` for the same reason: the gate is a separate
/// workspace, so the root `cargo fmt --all` cannot reach it and `check-fmt`
/// must run a second `cargo fmt --manifest-path` over it.
///
/// Under DL-18 every Clippy, Nextest, and doctest stage is per profile. Both
/// profiles run by default and each is its own Cargo invocation, so the stages
/// are named for the profile they exercise rather than repeated under one name:
/// a repeated stage would let an argument assertion compare one profile's
/// command against the other's record.
pub(super) const ALL_STAGES: &[&str] = &[
    "fmt",
    "gate-formatting",
    "markdown-formatting",
    "preflight",
    "prepare-dependencies",
    "prepare-ui-gate-dependencies",
    "prepare-identity-consumer-dependencies",
    "prepare-ui-gate",
    "preflight",
    "doc",
    "clippy-native-only",
    "clippy-polars-enabled",
    "preflight",
    "whitaker-native-only",
    "whitaker-polars-enabled",
    "interrogate",
    "preflight",
    "prepare-dependencies",
    "prepare-ui-gate-dependencies",
    "prepare-identity-consumer-dependencies",
    "prepare-ui-gate",
    // The test recipe's own success-gated fetch, which the classifier names as
    // the root fetch it repeats.
    "prepare-dependencies",
    "nextest-native-only",
    "doctest-native-only",
    "nextest-polars-enabled",
    "doctest-polars-enabled",
    "spelling",
];

/// The stage, executor, and arguments every Make run must record, in order.
///
/// Kept out of the assertion function so the table stays readable: the
/// expectations are data, and the function that walks them is three lines.
const EXPECTED_COMMANDS: [(&str, &str, &[&str]); 19] = [
    (
        "prepare-dependencies",
        "probe-cargo",
        &["fetch", "--locked"],
    ),
    (
        "prepare-ui-gate-dependencies",
        "probe-cargo",
        &[
            "fetch",
            "--locked",
            "--manifest-path",
            "tools/gates/cardinality-ui/Cargo.toml",
        ],
    ),
    (
        "prepare-identity-consumer-dependencies",
        "probe-cargo",
        &[
            "fetch",
            "--locked",
            "--manifest-path",
            "tools/verifier-fixtures/identity-consumer/Cargo.toml",
        ],
    ),
    ("fmt", "probe-cargo", &["fmt", "--all", "--", "--check"]),
    (
        "gate-formatting",
        "probe-cargo",
        &[
            "fmt",
            "--manifest-path",
            "tools/gates/cardinality-ui/Cargo.toml",
            "--all",
            "--",
            "--check",
        ],
    ),
    (
        "markdown-formatting",
        "probe-mdtablefix",
        &[
            "--check",
            "--git",
            "--include-untracked",
            "--wrap",
            "--renumber",
            "--breaks",
            "--ellipsis",
            "--fences",
        ],
    ),
    ("preflight", "probe-check", &[]),
    ("doc", "probe-cargo", &["doc", "--no-deps"]),
    (
        "clippy-native-only",
        "probe-cargo",
        &[
            "clippy",
            "--all-targets",
            "--no-default-features",
            "--",
            "-D",
            "warnings",
        ],
    ),
    (
        "clippy-polars-enabled",
        "probe-cargo",
        &["clippy", "--all-targets", "--", "-D", "warnings"],
    ),
    (
        "whitaker-native-only",
        "probe-whitaker",
        &[
            "--lib",
            "whitaker_suite",
            "--fail-on-no-libraries",
            "--",
            "--all-targets",
            "--no-default-features",
        ],
    ),
    (
        "whitaker-polars-enabled",
        "probe-whitaker",
        &[
            "--lib",
            "whitaker_suite",
            "--fail-on-no-libraries",
            "--",
            "--all-targets",
        ],
    ),
    (
        "prepare-ui-gate",
        "probe-python",
        &["scripts/cardinality_ui_gate.py", "prepare"],
    ),
    (
        "nextest-version-probe",
        "probe-cargo",
        &["nextest", "--version"],
    ),
    (
        "nextest-native-only",
        "probe-cargo",
        &["nextest", "run", "--all-targets", "--no-default-features"],
    ),
    (
        "doctest-native-only",
        "probe-cargo",
        &["test", "--doc", "--workspace", "--no-default-features"],
    ),
    (
        "nextest-polars-enabled",
        "probe-cargo",
        &["nextest", "run", "--all-targets"],
    ),
    (
        "doctest-polars-enabled",
        "probe-cargo",
        &["test", "--doc", "--workspace"],
    ),
    ("spelling", "probe-spelling", &["gate"]),
];

/// Checks the real Make target and confirms every selected executor call.
pub(super) fn assert_all_commands(
    invocations: &[Invocation],
) -> Result<(), Box<dyn std::error::Error>> {
    for (stage, executable, arguments) in EXPECTED_COMMANDS {
        GateProbe::assert_command(invocations, stage, executable, arguments);
    }
    assert_interrogate_command(invocations, 1)
}

/// Confirms Interrogate receives its pinned command and Git's complete Python inventory.
pub(super) fn assert_interrogate_command(
    invocations: &[Invocation],
    expected_count: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let interrogate_invocations = invocations
        .iter()
        .filter(|invocation| invocation.stage == "interrogate")
        .collect::<Vec<_>>();
    if interrogate_invocations.len() != expected_count {
        return Err(format!(
            "each lint run must record {expected_count} Interrogate invocation(s); found {}",
            interrogate_invocations.len()
        )
        .into());
    }

    let python_sources = python_sources_from_git()?;
    let expected_arguments = [
        "tool",
        "run",
        "--python",
        "3.14",
        "--from",
        "interrogate==1.7.0",
        "interrogate",
        "--fail-under",
        "100",
    ]
    .into_iter()
    .chain(python_sources.iter().map(String::as_str))
    .collect::<Vec<_>>();
    GateProbe::assert_command(invocations, "interrogate", "probe-uv", &expected_arguments);
    Ok(())
}

/// Reads the tracked and non-ignored untracked Python paths selected by Make.
fn python_sources_from_git() -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let observed = Command::new("git")
        .args([
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            "*.py",
            "*.pyi",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()?;
    if !observed.status.success() {
        return Err(format!(
            "Git must enumerate the Python sources used by the Make contract; exited with {}: {}",
            observed.status,
            String::from_utf8_lossy(&observed.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(observed.stdout)?
        .lines()
        .map(str::to_owned)
        .collect())
}

/// Returns the composite stages through the selected failure boundary.
pub(super) fn expected_stages_through(failure: &str) -> Vec<String> {
    ALL_STAGES
        .iter()
        .take_while(|stage| **stage != failure)
        .copied()
        .chain(std::iter::once(failure))
        .map(str::to_owned)
        .collect()
}
