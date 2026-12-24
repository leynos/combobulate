//! Contracts for the hosted coverage backend and Act's development defaults.

/// Shared action-path and immutable-reference checks.
#[path = "support/action_ref.rs"]
mod action_ref;
/// Three-way setup-rust agreement across the hosted, coverage, and Act routes.
#[path = "support/coverage_setup_rust.rs"]
mod setup_rust;

use serde_yaml::Value;

const CI: &str = include_str!("../.github/workflows/ci.yml");
const MAIN: &str = include_str!("../.github/workflows/coverage-main.yml");
const ACT: &str = include_str!("../.github/workflows/act-validation.yml");

fn path<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().try_fold(value, |parent, key| parent.get(*key))
}

fn string<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    path(value, keys).and_then(Value::as_str)
}

fn parse_workflow(source: &str) -> Result<Value, serde_yaml::Error> {
    serde_yaml::from_str::<serde_yaml::Mapping>(source)?;
    serde_yaml::from_str(source)
}

/// Measured coverage needs lld without the development-only linker or frontend.
fn coverage_flags_are_isolated(flags: &str) -> bool {
    flags.contains("-fuse-ld=lld")
        && !flags.contains("-Zthreads=8")
        && !flags.contains("-fuse-ld=mold")
}

fn coverage_step_is_safe(step: &Value) -> bool {
    string(step, &["env", "CARGO_PROFILE_DEV_CODEGEN_BACKEND"]) == Some("llvm")
        && string(step, &["env", "RUSTFLAGS"]).is_some_and(coverage_flags_are_isolated)
}

/// Every job must set up Rust once, preserving Cargo's development defaults.
///
/// Both required profiles are built with Cargo's default backend, so only
/// measured coverage may select another backend, and it does so on its own step.
fn setup_problem(steps: &[Value]) -> Option<&'static str> {
    let setup = steps
        .iter()
        .filter(|step| string(step, &["name"]) == Some("Setup Rust"));
    if setup.count() != 1 {
        return Some("expected one Rust setup step");
    }
    if !steps.iter().any(|step| {
        string(step, &["name"]) == Some("Setup Rust")
            && string(step, &["with", "rustflags"]) == Some("")
    }) {
        return Some("Rust setup must preserve Cargo defaults");
    }
    None
}

/// A coverage step must measure the native-only profile on the LLVM backend.
fn coverage_step_problem(step: &Value) -> Option<&'static str> {
    if !coverage_step_is_safe(step) {
        return Some("coverage must use LLVM and lld without development flags");
    }
    // DL-03/DL-18: the pull-request lane and the `main` baseline must measure
    // the same features or the ratchet compares two different builds.
    if string(step, &["with", "with-default-features"]) != Some("false")
        || string(step, &["with", "features"]) != Some("")
    {
        return Some("coverage must name the native-only profile explicitly");
    }
    // The action's cargo cache restore runs after `make lint` (or
    // `make prepare-ui-gate`) fetched the locked workspaces. A restore-key
    // fallback from an older lockfile would replace the fresh sparse index
    // with stale metadata, so the job's `setup-rust` cache stays the sole
    // cargo-state owner and the action leaves its own caches off.
    if string(step, &["with", "cache-provider"]) != Some("external") {
        return Some("coverage must disable the action's cargo cache");
    }
    None
}

/// Returns the measured coverage step in the named job, if there is one.
fn coverage_step<'a>(document: &'a Value, job: &str) -> Option<&'a Value> {
    path(document, &["jobs", job, "steps"])
        .and_then(Value::as_sequence)
        .and_then(|steps| steps.iter().find(|step| is_coverage_step(step)))
}

/// Returns a copy of `step` with its `cache-provider` input set or removed.
fn with_cache_provider(step: &Value, provider: Option<&str>) -> Value {
    let mut mutated = step.clone();
    let Some(inputs) = mutated.get_mut("with").and_then(Value::as_mapping_mut) else {
        panic!("coverage step must declare inputs");
    };
    match provider {
        Some(value) => {
            inputs.insert(
                Value::String("cache-provider".to_owned()),
                Value::String(value.to_owned()),
            );
        }
        None => {
            inputs.remove("cache-provider");
        }
    }
    mutated
}

/// The action's own cargo cache must stay off so it cannot overwrite the
/// registry prepared by `make lint` or `make prepare-ui-gate`.
#[test]
fn hosted_coverage_rejects_an_action_owned_cargo_cache() {
    for (file, job, source) in [
        ("ci.yml", "build-test", CI),
        ("coverage-main.yml", "coverage-upload", MAIN),
    ] {
        let document = parse_workflow(source).expect("parse the hosted coverage workflow");
        let Some(coverage) = coverage_step(&document, job) else {
            panic!("{file} must contain a coverage step");
        };
        assert_eq!(
            coverage_step_problem(coverage),
            None,
            "{file} coverage step must satisfy the backend contract"
        );
        for replacement in [Some("github"), None] {
            let mutated = with_cache_provider(coverage, replacement);
            assert_eq!(
                coverage_step_problem(&mutated),
                Some("coverage must disable the action's cargo cache"),
                "{file} must reject an action-owned cargo cache: {replacement:?}"
            );
        }
    }
}

/// A job either measures coverage once or not at all, and ordinary tests keep the default backend.
fn measured_coverage_problem(steps: &[Value]) -> Option<&'static str> {
    let coverage = steps
        .iter()
        .filter(|step| is_coverage_step(step))
        .collect::<Vec<_>>();
    if coverage.len() > 1 {
        return Some("expected at most one measured coverage step");
    }
    if let Some(problem) = coverage
        .first()
        .and_then(|step| coverage_step_problem(step))
    {
        return Some(problem);
    }
    if steps.iter().any(|step| {
        string(step, &["run"]) == Some("make test")
            && path(step, &["env", "CARGO_PROFILE_DEV_CODEGEN_BACKEND"]).is_some()
    }) {
        return Some("ordinary tests must not override the development backend");
    }
    None
}

/// Selects the measured coverage action by its shared-actions path.
fn is_coverage_step(step: &Value) -> bool {
    string(step, &["uses"]).is_some_and(|action| action.contains("/generate-coverage@"))
}

/// Explain a hosted job's first missing backend or setup requirement.
fn hosted_job_problem(job: &Value) -> Option<&'static str> {
    let Some(steps) = path(job, &["steps"]).and_then(Value::as_sequence) else {
        return Some("missing hosted job steps");
    };
    setup_problem(steps).or_else(|| measured_coverage_problem(steps))
}

#[test]
fn hosted_coverage_selects_llvm_and_excludes_development_flags() {
    for (file, source) in [("ci.yml", CI), ("coverage-main.yml", MAIN)] {
        let document = parse_workflow(source).expect("parse hosted workflow with unique keys");
        let jobs = path(&document, &["jobs"])
            .and_then(Value::as_mapping)
            .expect("read hosted workflow jobs");
        assert!(
            !jobs.is_empty(),
            "{file} must contain a hosted coverage job"
        );
        let measuring = jobs
            .values()
            .filter(|job| {
                path(job, &["steps"])
                    .and_then(Value::as_sequence)
                    .is_some_and(|steps| steps.iter().any(is_coverage_step))
            })
            .count();
        assert_eq!(
            measuring, 1,
            "{file} must measure coverage in exactly one job; a second measurement would split \
             the ratchet baseline"
        );
        for (name, job) in jobs {
            let problem = hosted_job_problem(job);
            assert!(
                problem.is_none(),
                "{file} job {name:?} backend route failed: {problem:?}"
            );
        }
    }
}

/// One job's step sequence, so an absent job fails rather than passing vacuously.
fn job_steps<'a>(document: &'a Value, job: &str) -> &'a [Value] {
    path(document, &["jobs", job, "steps"])
        .and_then(Value::as_sequence)
        .map_or_else(|| panic!("{job} must declare steps"), Vec::as_slice)
}

/// The Polars jobs must not measure coverage; the native-only job owns it.
#[test]
fn only_the_native_only_job_measures_coverage() {
    let document = parse_workflow(CI).expect("parse the hosted coverage fixture");
    for name in ["polars-lint", "polars-test"] {
        assert!(
            !job_steps(&document, name).iter().any(is_coverage_step),
            "{name} must not publish a second coverage measurement"
        );
        assert_eq!(
            string(&document, &["jobs", name, "env", "GATE_PROFILE"]),
            Some("polars-enabled"),
            "{name} must select the Polars-enabled profile"
        );
    }
    assert_eq!(
        string(&document, &["jobs", "build-test", "env", "GATE_PROFILE"]),
        Some("native-only"),
        "build-test must select the profile its coverage artefact measures"
    );
}

#[test]
fn hosted_coverage_rejects_inherited_dev_flags() {
    let document = parse_workflow(CI).expect("parse the hosted coverage fixture");
    let steps = path(&document, &["jobs", "build-test", "steps"])
        .and_then(Value::as_sequence)
        .expect("read CI's coverage route");
    let coverage = steps
        .iter()
        .find(|step| {
            string(step, &["uses"]).is_some_and(|action| action.contains("/generate-coverage@"))
        })
        .expect("find CI's coverage action");
    for flags in [
        "-D warnings -Zthreads=8 -C link-arg=-fuse-ld=lld",
        "-D warnings -C link-arg=-fuse-ld=mold",
        "-D warnings",
    ] {
        let mut mutated = coverage.clone();
        mutated
            .get_mut("env")
            .and_then(Value::as_mapping_mut)
            .expect("edit a coverage environment")
            .insert(
                Value::String("RUSTFLAGS".to_owned()),
                Value::String(flags.to_owned()),
            );
        assert!(
            !coverage_step_is_safe(&mutated),
            "a mutated hosted coverage flag set must fail isolation: {flags}"
        );
    }
}

#[test]
fn act_setup_preserves_cargo_defaults() {
    assert_eq!(
        setup_rust::holds(CI, MAIN, ACT),
        Ok(()),
        "the committed setup-rust routes must satisfy the three-way contract"
    );
}

/// A one-sided or floating setup-rust change must fail the three-way contract.
#[test]
fn setup_rust_mutations_break_the_three_way_contract() {
    let reference = "1".repeat(40);
    let hosted = setup_rust::repoint(CI, &reference);
    let coverage = setup_rust::repoint(MAIN, &reference);
    let manual = setup_rust::repoint(ACT, &reference);
    let floating = setup_rust::repoint(ACT, "main");
    let overridden = ACT.replace("rustflags: ''", "rustflags: '-C target-cpu=native'");
    assert_eq!(
        setup_rust::holds(&hosted, &coverage, &manual),
        Ok(()),
        "a coordinated setup-rust bump must preserve the contract"
    );
    for (reason, changed_ci, changed_main, changed_act) in [
        ("hosted setup-rust moved alone", hosted.as_str(), MAIN, ACT),
        (
            "coverage setup-rust moved alone",
            CI,
            coverage.as_str(),
            ACT,
        ),
        ("manual setup-rust moved alone", CI, MAIN, manual.as_str()),
        ("manual setup-rust is floating", CI, MAIN, floating.as_str()),
        (
            "manual rustflags input overridden",
            CI,
            MAIN,
            overridden.as_str(),
        ),
    ] {
        assert!(
            setup_rust::holds(changed_ci, changed_main, changed_act).is_err(),
            "contract must detect {reason}"
        );
    }
    assert_ne!(hosted, CI, "hosted mutation must change source");
    assert_ne!(coverage, MAIN, "coverage mutation must change source");
    assert_ne!(manual, ACT, "manual mutation must change source");
    assert_ne!(floating, ACT, "floating mutation must change source");
    assert_ne!(
        overridden, ACT,
        "rustflags mutation must change the manual workflow"
    );
}

/// The cache write mode that permits a save, and the one that forbids it.
const WRITE_MODE: &str = "${{ github.ref == 'refs/heads/main' && 'READ_WRITE' || 'READ_ONLY' }}";

/// `coverage-main.yml` may save only from `main`, including on dispatch.
///
/// The workflow declares `workflow_dispatch` beside its main-only push filter,
/// and a dispatch may select any branch. An earlier revision set `READ_WRITE`
/// outright on the reasoning that the workflow ran only on pushes to `main`,
/// which its own trigger list contradicted. The mode is therefore tested from
/// the ref: `main` writes, and every other ref reads without saving.
#[test]
fn coverage_main_saves_only_from_main() {
    let document = parse_workflow(MAIN).expect("parse the coverage workflow");
    assert_eq!(
        string(
            &document,
            &["jobs", "coverage-upload", "env", "SCCACHE_GHA_RW_MODE"]
        ),
        Some(WRITE_MODE),
        "coverage-main.yml must select its cache mode from the ref, so a dispatch from a branch \
         cannot save"
    );
}

/// A dropped, unconditional, or event-keyed mode must each fail the contract.
#[test]
fn coverage_main_cache_mutations_break_the_contract() {
    for (reason, mutated) in [
        (
            "cache write mode dropped",
            MAIN.replace(&format!("      SCCACHE_GHA_RW_MODE: {WRITE_MODE}\n"), ""),
        ),
        (
            "cache writes unconditionally",
            MAIN.replace(WRITE_MODE, "READ_WRITE"),
        ),
        (
            // The round-2 spelling: a dispatch reports its own event name, so
            // this test makes every dispatch read-only, `main` included.
            "cache mode keyed on the event",
            MAIN.replace(
                "github.ref == 'refs/heads/main'",
                "github.event_name == 'push'",
            ),
        ),
    ] {
        assert_ne!(mutated, MAIN, "mutation must change source: {reason}");
        assert!(
            !coverage_main_saves_from_main_only(&mutated),
            "contract must detect {reason}"
        );
    }
}

/// Re-checks the mode condition after a mutation, without re-reading the file.
fn coverage_main_saves_from_main_only(source: &str) -> bool {
    parse_workflow(source)
        .ok()
        .and_then(|document| {
            string(
                &document,
                &["jobs", "coverage-upload", "env", "SCCACHE_GHA_RW_MODE"],
            )
            .map(str::to_owned)
        })
        .as_deref()
        == Some(WRITE_MODE)
}
