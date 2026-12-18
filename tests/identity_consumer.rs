//! End-to-end proof that the identity consumer builds and runs without a verifier.
//!
//! `tools/verifier-fixtures/identity-consumer/` is a standalone binary crate,
//! outside the workspace, that depends on the verified producer by path with
//! default features disabled. This test builds and runs its ordinary profile,
//! checks the dependency graph contains only the consumer and the producer, and
//! checks the binary prints the second cell of the four-cell witness.

use std::{
    collections::BTreeSet,
    error::Error,
    path::{Path, PathBuf},
    process::Command,
};

#[path = "support/native_consumer_build.rs"]
mod build;

use build::binary_named;

/// Package-name prefixes that may never appear in the ordinary consumer graph.
const FORBIDDEN_PREFIXES: &[&str] = &["polars", "glam", "kani", "verus", "vstd"];

/// The fixture's binary target name.
const CONSUMER_BINARY: &str = "identity-consumer";

/// The fixture's manifest, resolved from the repository root Cargo sets.
fn fixture_manifest() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tools/verifier-fixtures/identity-consumer/Cargo.toml")
}

/// Builds a Cargo child with the caller's build selectors removed.
fn fixture_cargo(arguments: &[&str], target_dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO"));
    // Frozen before the arguments, so every nested command runs offline and
    // against the fixture's committed lockfile.
    command.arg("--frozen");
    command.args(arguments);
    command.current_dir(Path::new(env!("CARGO_MANIFEST_DIR")));
    command.env("CARGO_TARGET_DIR", target_dir);
    for name in ["RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_TARGET"] {
        command.env_remove(name);
    }
    command
}

/// Runs a command and returns its standard output on success.
fn run(mut command: Command, description: &str) -> Result<String, Box<dyn Error>> {
    let output = command.output()?;
    if !output.status.success() {
        return Err(format!(
            "{description} failed: {}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

/// What the fixture produced from one ordinary build.
struct Ordinary {
    /// The dependency graph the ordinary profile resolved.
    tree: String,
    /// The consumer binary's standard output.
    output: String,
    /// The build's standard error, checked for warnings.
    warnings: String,
}

/// Builds and runs the ordinary consumer in a private target directory.
fn build_and_run() -> Result<Ordinary, Box<dyn Error>> {
    let target_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("identity-consumer");
    let manifest = fixture_manifest()
        .to_str()
        .ok_or("the fixture manifest path is not UTF-8")?
        .to_owned();
    let build = fixture_cargo(
        &[
            "build",
            "--locked",
            "--message-format=json-render-diagnostics",
            "--manifest-path",
            &manifest,
        ],
        &target_dir,
    )
    .output()?;
    if !build.status.success() {
        return Err(format!(
            "building the ordinary identity consumer failed: {}\n{}",
            build.status,
            String::from_utf8_lossy(&build.stderr)
        )
        .into());
    }
    let build_stdout = String::from_utf8(build.stdout)?;
    let binary = binary_named(&build_stdout, CONSUMER_BINARY)?;
    let mut execute = Command::new(&binary);
    for name in ["RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_TARGET"] {
        execute.env_remove(name);
    }
    let executed = run(execute, "running the ordinary identity consumer")?;
    let tree = run(
        fixture_cargo(
            &[
                "tree",
                "--locked",
                "--offline",
                "--prefix",
                "none",
                "--manifest-path",
                &manifest,
            ],
            &target_dir,
        ),
        "reading the ordinary identity consumer's dependency graph",
    )?;
    let warnings = String::from_utf8_lossy(&build.stderr).into_owned();
    Ok(Ordinary {
        tree,
        output: executed.trim_end().to_owned(),
        warnings,
    })
}

/// Reports every forbidden package the ordinary graph reached.
fn forbidden_packages(tree: &str) -> BTreeSet<String> {
    tree.lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| {
            FORBIDDEN_PREFIXES
                .iter()
                .any(|prefix| name.starts_with(prefix))
        })
        .map(str::to_owned)
        .collect()
}

/// Runs the fallible build and reports its failure as a panic.
fn built() -> Ordinary {
    match build_and_run() {
        Ok(values) => values,
        Err(error) => panic!("the ordinary identity consumer must build and run: {error}"),
    }
}

/// The ordinary dependency graph carries only the consumer and the producer.
///
/// The graph is read from a fresh private target directory, so a host cache
/// cannot inject a package the manifest itself did not resolve.
#[test]
fn the_ordinary_consumer_graph_is_verifier_free() {
    let tree = built().tree;
    let reached = forbidden_packages(&tree);
    assert!(
        reached.is_empty(),
        "the ordinary identity consumer must reach no verifier or optional backend, reached \
         {reached:?}"
    );
    // Only package rows count; Cargo writes transient lock notices to
    // standard error, which the captured combined output may include.
    let packages: Vec<&str> = tree
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let name = parts.next()?;
            let version = parts.next()?;
            version
                .strip_prefix('v')
                .and_then(|rest| rest.chars().next())
                .is_some_and(|digit| digit.is_ascii_digit())
                .then_some(name)
        })
        .collect();
    assert_eq!(
        packages,
        vec!["identity-consumer", "combobulate-identity"],
        "the ordinary graph must contain exactly the consumer and the producer, got:\n{tree}"
    );
}

/// The consumer binary prints the witness's second cell.
///
/// The ordinary profile is what a downstream user builds; its assertions must
/// hold without any verifier in the graph.
#[test]
fn the_ordinary_consumer_prints_the_seeded_second_cell() {
    let ordinary = built();
    assert_eq!(
        ordinary.output, "-3",
        "the ordinary consumer must print its asserted second cell"
    );
    assert!(
        !ordinary.warnings.contains("warning:"),
        "the ordinary build must be warning-free, got:\n{}",
        ordinary.warnings
    );
}
