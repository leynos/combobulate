//! Behavioural tests for the Makefile's outer Cargo and nested Act sequence.

use std::process::Command;

use camino::{Utf8Path, Utf8PathBuf};

#[path = "support/act_make_assertions.rs"]
mod assertions;
#[path = "support/act_make_contract_tests.rs"]
mod contract_tests;
#[path = "support/act_make_harness.rs"]
mod harness;
#[path = "support/act_make_records.rs"]
mod records;

use assertions::{
    assert_act_invocation_matches,
    assert_cargo_probe,
    assert_gate_preparation_invocation,
    assert_invocations_use_repository_directory,
    assert_outer_invocations_are_ordered,
    assert_preflight_invocation,
    assert_preparation_invocations,
    invocation_at,
    unwrap_test_result,
};
use harness::{ExecutorFailure, MakeHarness, MakeOptions};
use records::{EnvironmentValue, GitHubToken};

/// Token value supplied only to the controlled Act child process.
const ACT_TOKEN: &str = "controlled-act-token";
/// Runner image passed through the production Makefile option.
const RUNNER_IMAGE: &str = "controlled/ubuntu:act-test";
/// Commands recorded before the first test-bearing Cargo call.
///
/// The parse-time Nextest probe, the preflight, the three preparation fetches,
/// the gate build, and the test recipe's own success-gated fetch. Fixed by the
/// Make route, so a failure case that shifts it should fail here rather than
/// silently loosen the count.
const PREPARATION_INVOCATIONS: usize = 7;

/// The executor sequence a successful `make test` records without Act.
///
/// The probe and the six preparation commands, then one Nextest run and one
/// doctest run for each gate profile. Under DL-18 the two profiles are separate
/// Cargo invocations, so the test phase is four commands rather than two.
const OUTER_EXECUTORS: &[&str] = &[
    "cargo",
    "check-build-tools",
    "cargo",
    "cargo",
    "cargo",
    "python",
    "cargo",
    "cargo",
    "cargo",
    "cargo",
    "cargo",
];

/// Runs the normal outer tests without invoking Act when disabled.
#[test]
fn with_act_disabled_runs_only_outer_cargo_commands() {
    let harness = unwrap_test_result(MakeHarness::new(), "create the Make harness");
    let output = unwrap_test_result(
        harness.run_make_test(MakeOptions::default()),
        "run make test",
    );
    let invocations = unwrap_test_result(harness.invocations(), "read controlled invocations");

    assert!(output.status.success(), "make test WITH_ACT=0 must succeed");
    assert_eq!(
        invocations
            .iter()
            .map(|invocation| invocation.executable.as_str())
            .collect::<Vec<_>>(),
        OUTER_EXECUTORS,
        "WITH_ACT=0 must probe, prepare dependencies, preflight, build the gate, then run one \
         unit and one documentation suite per gate profile"
    );
    assert_cargo_probe(invocation_at(
        &invocations,
        0,
        "Cargo probe must be recorded",
    ));
    assert_preflight_invocation(invocation_at(
        &invocations,
        1,
        "build preflight must be recorded",
    ));
    assert_gate_preparation_invocation(invocation_at(
        &invocations,
        5,
        "the gate preparation must be recorded",
    ));
    assert_outer_invocations_are_ordered(
        invocations
            .get(2..)
            .expect("preparation, gate build, and both test commands must be recorded"),
    );
    assert_invocations_use_repository_directory(&invocations);
}

/// Runs outer Cargo commands before Act and checks every forwarded setting.
#[test]
fn with_act_enabled_runs_outer_tests_then_configured_act() {
    let harness = unwrap_test_result(MakeHarness::new(), "create the Make harness");
    let output = unwrap_test_result(
        harness.run_make_test(MakeOptions {
            with_act: true,
            caller_rustflags: Some("-C debuginfo=0"),
            ..MakeOptions::default()
        }),
        "run make test",
    );
    let invocations = unwrap_test_result(harness.invocations(), "read controlled invocations");
    let expected_common_directory = unwrap_test_result(
        git_common_directory(Utf8Path::new(env!("CARGO_MANIFEST_DIR"))),
        "resolve Git common directory",
    );

    assert!(output.status.success(), "make test WITH_ACT=1 must succeed");
    assert_eq!(
        invocations.len(),
        13,
        "recursive Make must replay preparation, the gate build, the test recipe's fetch, both \
         profile routes, and the probe before invoking Act"
    );
    assert_preparation_invocations(
        invocations
            .get(2..5)
            .expect("all dependency preparation calls must be recorded"),
    );
    assert_preflight_invocation(invocation_at(
        &invocations,
        1,
        "build preflight must be recorded",
    ));
    assert_outer_invocations_are_ordered(
        invocations.get(2..11).expect(
            "preparation, the gate build, and both profiles' test commands must be recorded",
        ),
    );
    assert_invocations_use_repository_directory(&invocations);
    assert_cargo_probe(invocation_at(
        &invocations,
        11,
        "recursive Make must repeat the Cargo probe",
    ));
    assert_act_invocation_matches(
        invocation_at(&invocations, 12, "Act invocation must be recorded"),
        &expected_common_directory,
    );
    assertions::assert_forwarded_environment(&invocations);
}

/// Proves caller flags distinguish unset and empty values in child records.
#[test]
fn command_records_distinguish_empty_and_unset_environment_values() {
    let harness = unwrap_test_result(MakeHarness::new(), "create the Make harness");
    let output = unwrap_test_result(
        harness.run_make_test(MakeOptions {
            caller_rustflags: Some(""),
            ..MakeOptions::default()
        }),
        "run make test",
    );
    let invocations = unwrap_test_result(harness.invocations(), "read controlled invocations");

    assert!(output.status.success(), "make test WITH_ACT=0 must succeed");
    assert_eq!(
        invocation_at(&invocations, 0, "Cargo probe must be recorded")
            .environment
            .get("CARGO_ENCODED_RUSTFLAGS"),
        Some(&EnvironmentValue::Unset),
        "an absent encoded-flags variable must remain distinguishable"
    );
    assert_eq!(
        invocation_at(&invocations, 1, "build preflight must be recorded")
            .environment
            .get("RUSTFLAGS"),
        Some(&EnvironmentValue::Empty),
        "unset and empty caller flags must remain distinguishable"
    );
    assert_eq!(
        invocation_at(&invocations, 1, "build preflight must be recorded").github_token,
        GitHubToken::Unset,
        "the preflight process must not receive a token"
    );
}

/// An inherited Make override must not narrow the default gate route.
///
/// A hosted job exports the single profile it was scheduled to measure, and the
/// Makefile honours it, so the recorded route would lose one profile's commands
/// — the failure hosted CI actually reported. The regression therefore injects
/// the profile the way a hosted job does, as an inherited Make override, and
/// requires the default two-profile route regardless.
#[test]
fn inherited_workflow_profile_does_not_narrow_the_gate_route() {
    let harness = unwrap_test_result(MakeHarness::new(), "create the Make harness");
    let output = unwrap_test_result(
        harness.run_make_test(MakeOptions {
            caller_makeflags: Some("-- GATE_PROFILE=polars-enabled"),
            ..MakeOptions::default()
        }),
        "run make test with the hosted profile exported",
    );
    let invocations = unwrap_test_result(harness.invocations(), "read controlled invocations");

    assert!(
        output.status.success(),
        "the default route must succeed with a hosted GATE_PROFILE override"
    );
    assert_eq!(
        invocations
            .iter()
            .map(|invocation| invocation.executable.as_str())
            .collect::<Vec<_>>(),
        OUTER_EXECUTORS,
        "an inherited GATE_PROFILE must not narrow the two-profile route"
    );
    assert_outer_invocations_are_ordered(
        invocations
            .get(2..)
            .expect("both profiles' commands must be recorded"),
    );
}

/// An inherited `WITH_ACT` value must not override the command-line setting.
#[test]
fn explicit_workflow_test_setting_prevents_nested_act_recursion() {
    let harness = unwrap_test_result(MakeHarness::new(), "create the Make harness");
    let output = unwrap_test_result(
        harness.run_make_test(MakeOptions {
            caller_with_act: Some("1"),
            ..MakeOptions::default()
        }),
        "run make test with the workflow environment",
    );
    let invocations = unwrap_test_result(harness.invocations(), "read controlled invocations");

    assert!(
        output.status.success(),
        "explicit WITH_ACT=0 must win over the caller"
    );
    assert_eq!(
        invocations
            .iter()
            .map(|invocation| invocation.executable.as_str())
            .collect::<Vec<_>>(),
        OUTER_EXECUTORS,
        "workflow test execution must not start Act recursively"
    );
    assert_outer_invocations_are_ordered(
        invocations
            .get(2..)
            .expect("both repository Cargo commands must be recorded"),
    );
    assert_eq!(
        invocation_at(&invocations, 1, "build preflight must be recorded")
            .environment
            .get("WITH_ACT"),
        Some(&EnvironmentValue::Value("0".to_owned())),
        "the command-line value must reach subprocesses after overriding the caller"
    );
}

/// Proves a failure in any outer Cargo phase prevents Act from running.
///
/// The harness numbers only test-bearing Cargo calls, so 1 and 2 are the
/// native-only profile's Nextest and doctest commands and 3 and 4 are the
/// Polars-enabled profile's. All four sit after the whole preparation phase, so
/// the recorded count is the preparation prefix plus the failure whichever one
/// it is; the assertion that earns its keep is that no `act` was ever started,
/// which also proves the loop stops at the first failing profile.
#[test]
fn failed_outer_cargo_commands_prevent_act() {
    for failed_invocation in [1, 2, 3, 4] {
        let harness = unwrap_test_result(MakeHarness::new(), "create the Make harness");
        let output = unwrap_test_result(
            harness.run_make_test(MakeOptions {
                with_act: true,
                fail_cargo_invocation: Some(failed_invocation),
                ..MakeOptions::default()
            }),
            "run make test with a controlled failure",
        );
        let invocations = unwrap_test_result(harness.invocations(), "read controlled invocations");

        assert!(
            !output.status.success(),
            "a failed outer Cargo command must fail make"
        );
        assert_eq!(
            invocations.len(),
            PREPARATION_INVOCATIONS + failed_invocation,
            "Act must not run after outer Cargo invocation {failed_invocation} fails"
        );
        assert!(
            invocations
                .iter()
                .all(|invocation| invocation.executable != "act"),
            "only Cargo and preflight commands may be recorded before the failure"
        );
    }
}

/// Proves an Act failure propagates through both Make recipes.
#[test]
fn failed_act_command_fails_make_test() {
    let harness = unwrap_test_result(MakeHarness::new(), "create the Make harness");
    let output = unwrap_test_result(
        harness.run_make_test(MakeOptions {
            with_act: true,
            failure: Some(ExecutorFailure::Act),
            ..MakeOptions::default()
        }),
        "run make test with a controlled Act failure",
    );
    let invocations = unwrap_test_result(harness.invocations(), "read controlled invocations");

    assert!(
        !output.status.success(),
        "a failed Act command must fail make test"
    );
    assert_eq!(
        invocations
            .last()
            .map(|invocation| invocation.executable.as_str()),
        Some("act"),
        "the controlled failure must occur in the Act invocation"
    );
}

/// Resolves Git's common directory from the tested checkout.
fn git_common_directory(repository: &Utf8Path) -> std::io::Result<Utf8PathBuf> {
    let output = Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .current_dir(repository)
        .output()?;
    if !output.status.success() {
        return Err(std::io::Error::other(format!(
            "git could not resolve its common directory: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    let common_directory = String::from_utf8(output.stdout)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    Ok(Utf8PathBuf::from(common_directory.trim()))
}
