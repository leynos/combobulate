//! Execute the Kani mutation-control recipe against a controlled verifier.
//!
//! The recipe decides its own outcome from the verifier's exit status and the
//! message it printed: status 0 means the control passed (a failure), 124 or
//! 137 means the control timed out (a failure), and any other non-zero status
//! is a rejection only if the log carries the mutation's own assertion. Reading
//! the shell text proves none of that, so this test runs the real `make kani`
//! recipe with `KANI` and `UV` replaced by substitutes that report each
//! scenario. Nothing here invokes Kani or writes the tracked fixture.
//!
//! Filesystem access goes through a `cap_std` directory handle, matching the
//! repository's capability-based test policy; helpers return `Result` and the
//! test bodies unwrap them with a message.

use std::{
    error::Error,
    io,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

use camino::Utf8PathBuf;
use cap_std::{
    ambient_authority,
    fs::{Dir, Permissions, PermissionsExt},
};

/// The assertion the mutation control must fail on.
const EXPECTED_MESSAGE: &str = "the zero extent wins over an overflowing prefix";

/// The system path the child keeps so `make` finds its own shell and tools.
///
/// The substitutes are named by absolute path through `KANI=` and `UV=`, so
/// this path is not where they are found.
const SYSTEM_PATH: &str = "/usr/local/bin:/usr/bin:/bin";

/// Supplies unique fixture names when tests run concurrently.
static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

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
    parent: Dir,
    directory: Dir,
    name: String,
    path: Utf8PathBuf,
}

impl Fixture {
    /// Create the substitutes and every directory the recipe changes into.
    fn new() -> Result<Self, Box<dyn Error>> {
        let parent_path = Utf8PathBuf::from_path_buf(std::env::temp_dir())
            .map_err(|path| io::Error::other(format!("non-UTF-8 temp path: {}", path.display())))?;
        let parent = Dir::open_ambient_dir(&parent_path, ambient_authority())?;
        let name = format!(
            "combobulate-kani-control-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        );
        parent.create_dir(&name)?;
        let directory = parent.open_dir(&name)?;
        let fixture = Self {
            parent,
            directory,
            name: name.clone(),
            path: parent_path.join(&name),
        };
        fixture.prepare()?;
        Ok(fixture)
    }

    /// Populate the scratch tree with the two substitutes.
    fn prepare(&self) -> io::Result<()> {
        for directory in ["probe", "workspace/facade", "kernel", "mutation/src"] {
            self.directory.create_dir_all(directory)?;
        }
        // The target runs the probe, workspace and kernel subjects before the
        // mutation control; only the run inside the mutation directory carries
        // the verdict under test.
        write_script(
            &self.directory,
            "kani",
            concat!(
                "#!/bin/sh\n",
                "case \"$PWD\" in\n",
                "  */mutation*) printf '%s\\n' \"$KANI_MESSAGE\"; exit \"$KANI_STATUS\" ;;\n",
                "  *) exit 0 ;;\n",
                "esac\n"
            ),
        )?;
        // The derivation step writes its two outputs; a no-op there is enough
        // because this case exercises the recipe's classification, not the
        // derivation (which its own unit tests cover).
        write_script(
            &self.directory,
            "uv",
            concat!(
                "#!/bin/sh\n",
                // The gate helper asks for the cache directory first.
                "if [ \"$*\" = \"--no-config cache dir\" ]; then\n",
                "  printf '%s\\n' \"$(dirname \"$0\")/cache\"; exit 0\n",
                "fi\n",
                "for argument in \"$@\"; do\n",
                "  case \"$argument\" in\n",
                "    --output) next=output ;;\n",
                "    --harness-output) next=harness ;;\n",
                "    *)\n",
                "      if [ \"${next-}\" = output ]; then echo body > \"$argument\"; next= ;\n",
                "      elif [ \"${next-}\" = harness ]; then echo harness > \"$argument\"; ",
                "next= ; fi ;;\n",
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
    fn run(&self, verdict: Verdict) -> io::Result<Output> {
        // An inherited environment can change what `make` does: `MAKEFLAGS=-n`
        // would print the recipe instead of running the substitute it must
        // exercise. The child starts from an empty environment and gets only
        // what the recipe needs: `PATH` to find `make`'s shell and the
        // scenario values below.
        let mut command = Command::new("make");
        command
            .env_clear()
            .env("PATH", SYSTEM_PATH)
            .args(["-C", env!("CARGO_MANIFEST_DIR"), "kani"])
            .arg(format!("KANI={}", self.path.join("kani")))
            .arg(format!("UV={}", self.path.join("uv")))
            .arg(format!("KANI_PROBE_DIR={}", self.path.join("probe")))
            .arg(format!(
                "KANI_WORKSPACE_DIR={}",
                self.path.join("workspace")
            ))
            .arg(format!("KANI_KERNEL_DIR={}", self.path.join("kernel")))
            .arg(format!("KANI_MUTATION_DIR={}", self.path.join("mutation")))
            .arg("KANI_MUTATION_TIMEOUT=60")
            .env("KANI_STATUS", verdict.status().to_string())
            .env("KANI_MESSAGE", verdict.message());
        command.output()
    }
}

impl Drop for Fixture {
    /// Remove only this fixture's private scratch directory.
    fn drop(&mut self) { drop(self.parent.remove_dir_all(&self.name)); }
}

/// Write one executable substitute through a capability directory.
fn write_script(directory: &Dir, name: &str, body: &str) -> io::Result<()> {
    directory.write(name, body)?;
    directory.set_permissions(name, Permissions::from_mode(0o700))
}

/// Return the standard error text a command produced.
fn stderr(output: &Output) -> String { String::from_utf8_lossy(&output.stderr).into_owned() }

/// The recipe's own success line for a rejection it accepted.
fn asserts_accepted(output: &Output) -> bool {
    String::from_utf8_lossy(&output.stdout).contains("Kani mutation control rejected as intended")
}

/// Requires an unintended verifier success to fail the target.
#[test]
fn a_passing_verifier_fails_the_control() {
    let fixture = Fixture::new().expect("create the scratch fixture");
    let output = fixture.run(Verdict::Passed).expect("run the recipe");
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
    let fixture = Fixture::new().expect("create the scratch fixture");
    let output = fixture.run(Verdict::Rejected).expect("run the recipe");
    assert!(
        output.status.success(),
        "the intended rejection must pass, got: {}",
        stderr(&output)
    );
    assert!(
        asserts_accepted(&output),
        "the target must report the rejection it accepted"
    );
}

/// Requires a failure without the mutation's message to fail the target.
#[test]
fn a_failure_for_another_reason_fails_the_control() {
    let fixture = Fixture::new().expect("create the scratch fixture");
    let output = fixture.run(Verdict::WrongMessage).expect("run the recipe");
    assert!(
        !output.status.success(),
        "a failure that is not the mutation's own must fail the target"
    );
}

/// Requires both timeout statuses to fail the target as budget overruns.
#[test]
fn a_timed_out_control_fails_the_target() {
    for verdict in [Verdict::TimedOut, Verdict::Killed] {
        let fixture = Fixture::new().expect("create the scratch fixture");
        let output = fixture.run(verdict).expect("run the recipe");
        assert!(
            !output.status.success(),
            "status {} must fail the target as a budget overrun",
            verdict.status()
        );
        let message = stderr(&output);
        assert!(
            message.contains("exceeded 60s"),
            "the target must name the budget it exceeded, got: {message}"
        );
    }
}
