//! Execute the Kani mutation-control recipe against a controlled verifier.
//!
//! The recipe decides its own outcome from the verifier's exit status and the
//! message it printed: status 0 means the control passed (a failure), 124 or
//! 137 means the control timed out (a failure), and any other non-zero status
//! is a rejection only if the log carries the mutation's own assertion. Reading
//! the shell text proves none of that, so this test runs the real `make kani`
//! recipe with `KANI` and `UV` replaced by substitutes that report each
//! scenario. Nothing here invokes Kani or writes the tracked fixture.

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};

/// The assertion the mutation control must fail on.
const EXPECTED_MESSAGE: &str = "the zero extent wins over an overflowing prefix";

/// One controlled verifier outcome.
#[derive(Clone, Copy)]
enum Verdict {
    /// The verifier reports success, so the control did not reject the mutant.
    Passed,
    /// The verifier reports the intended assertion failure.
    Rejected,
    /// The verifier fails without the mutation's message.
    WrongMessage,
    /// `timeout` reports the control exceeded its budget.
    TimedOut,
    /// The shell reports the control was killed by a signal.
    Killed,
}

impl Verdict {
    /// The status the substitute exits with.
    fn status(self) -> i32 {
        match self {
            Self::Passed => 0,
            Self::Rejected | Self::WrongMessage => 1,
            Self::TimedOut => 124,
            Self::Killed => 137,
        }
    }

    /// The line the substitute prints before exiting.
    fn message(self) -> &'static str {
        match self {
            Self::Rejected => EXPECTED_MESSAGE,
            Self::WrongMessage => "some other assertion failed",
            Self::Passed | Self::TimedOut | Self::Killed => "",
        }
    }
}

/// A scratch tree holding the substitutes and the directories the recipe uses.
struct Fixture {
    root: PathBuf,
}

impl Fixture {
    /// Create the substitutes and every directory the recipe changes into.
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "combobulate-kani-control-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        let fixture = Self { root };
        let prepared = fixture.prepare();
        assert!(
            prepared.is_ok(),
            "the scratch fixture must be created: {prepared:?}"
        );
        fixture
    }

    /// Populate the scratch tree, returning any setup error.
    fn prepare(&self) -> std::io::Result<()> {
        for directory in ["probe", "workspace/facade", "kernel", "mutation/src"] {
            fs::create_dir_all(self.root.join(directory))?;
        }
        // The target runs the probe, workspace and kernel subjects before the
        // mutation control; only the run inside the mutation directory carries
        // the verdict under test.
        write_script(
            &self.root.join("kani"),
            concat!(
                "#!/bin/sh\n",
                "case \"$PWD\" in\n",
                "  */mutation*) printf '%s\\n' \"$KANI_MESSAGE\"; exit \"$KANI_STATUS\" ;;\n",
                "  *) exit 0 ;;\n",
                "esac\n"
            ),
        )?;
        write_script(
            &self.root.join("uv"),
            concat!(
                "#!/bin/sh\n",
                "for argument in \"$@\"; do\n",
                "  case \"$argument\" in\n",
                "    --output) next=output ;;\n",
                "    --harness-output) next=harness ;;\n",
                "    *)\n",
                "      if [ \"${next-}\" = output ]; then echo body > \"$argument\"; next= ;\n",
                "      elif [ \"${next-}\" = harness ]; then echo harness > \"$argument\"; next= \
                 ; fi ;;\n",
                "  esac\n",
                "done\nexit 0\n"
            ),
        )
    }

    /// Run the real `kani` target with every directory redirected to scratch.
    ///
    /// The target names the probe and fixture directories with `:=`, which a
    /// command-line assignment overrides but an environment variable does not.
    /// Every path is therefore passed on the command line, so the recipe
    /// cannot read or write the tracked fixture.
    fn run(&self, verdict: Verdict) -> Output {
        let output = Command::new("make")
            .args(["-C", env!("CARGO_MANIFEST_DIR"), "kani"])
            .arg(format!("KANI={}", self.root.join("kani").display()))
            .arg(format!("UV={}", self.root.join("uv").display()))
            .arg(format!(
                "KANI_PROBE_DIR={}",
                self.root.join("probe").display()
            ))
            .arg(format!(
                "KANI_WORKSPACE_DIR={}",
                self.root.join("workspace").display()
            ))
            .arg(format!(
                "KANI_KERNEL_DIR={}",
                self.root.join("kernel").display()
            ))
            .arg(format!(
                "KANI_MUTATION_DIR={}",
                self.root.join("mutation").display()
            ))
            .arg("KANI_MUTATION_TIMEOUT=60")
            .env("KANI_STATUS", verdict.status().to_string())
            .env("KANI_MESSAGE", verdict.message())
            .output();
        assert!(output.is_ok(), "the recipe must be executable: {output:?}");
        output.unwrap_or_else(|_| unreachable!())
    }

    /// Return the standard error text the recipe produced.
    fn stderr(&self, output: &Output) -> String {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Best-effort cleanup: a leftover scratch directory must not turn a
        // passing test into a failure, and the name is unique per run.
        let _cleanup = fs::remove_dir_all(&self.root);
    }
}

/// Write one executable substitute.
fn write_script(path: &Path, body: &str) -> std::io::Result<()> {
    fs::write(path, body)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

/// The recipe's own success line for a rejection it accepted.
fn asserts_accepted(output: &Output) -> bool {
    String::from_utf8_lossy(&output.stdout).contains("Kani mutation control rejected as intended")
}

/// Requires an unintended verifier success to fail the target.
#[test]
fn a_passing_verifier_fails_the_control() {
    let fixture = Fixture::new();
    let output = fixture.run(Verdict::Passed);
    assert!(
        !output.status.success(),
        "a control that passed must fail the target, got success"
    );
    assert!(
        !asserts_accepted(&output),
        "the target must not claim a rejection it did not observe"
    );
}

/// Requires the intended rejection to pass the target.
#[test]
fn the_intended_rejection_passes_the_control() {
    let fixture = Fixture::new();
    let output = fixture.run(Verdict::Rejected);
    assert!(
        output.status.success(),
        "the intended rejection must pass, got: {}",
        fixture.stderr(&output)
    );
    assert!(
        asserts_accepted(&output),
        "the target must report the rejection it accepted"
    );
}

/// Requires a failure without the mutation's message to fail the target.
#[test]
fn a_failure_for_another_reason_fails_the_control() {
    let fixture = Fixture::new();
    let output = fixture.run(Verdict::WrongMessage);
    assert!(
        !output.status.success(),
        "a failure that is not the mutation's own must fail the target"
    );
}

/// Requires both timeout statuses to fail the target as budget overruns.
#[test]
fn a_timed_out_control_fails_the_target() {
    for verdict in [Verdict::TimedOut, Verdict::Killed] {
        let fixture = Fixture::new();
        let output = fixture.run(verdict);
        assert!(
            !output.status.success(),
            "status {} must fail the target as a budget overrun",
            verdict.status()
        );
        let stderr = fixture.stderr(&output);
        assert!(
            stderr.contains("exceeded 60s"),
            "the target must name the budget it exceeded, got: {stderr}"
        );
    }
}
