//! Execute the AC-02 measurement step against controlled substitutes.
//!
//! The step decides three things at the execution boundary: a 125 from the
//! measurement wrapper stops the loop before the next harness, an ordinary
//! failure continues, and the job time is written even when the step exits
//! early through a codegen failure. Reading the shell text proves none of
//! that, so these cases run the step's own script with `cargo-kani`, `uv` and
//! `python3` replaced by substitutes under a scratch working directory.

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use serde_yaml::Value;

const MEASUREMENTS: &str = include_str!("../.github/workflows/formal-measurements.yml");

/// The step whose loop these cases exercise.
const MEASURE_STEP: &str = "Measure each harness alone";

/// Walks a YAML document by key, reporting a missing level as `None`.
fn at<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().try_fold(value, |parent, key| parent.get(*key))
}

/// Returns the shell body of the AC-02 measurement step.
fn measure_script() -> Result<String, String> {
    let workflow: Value = serde_yaml::from_str(MEASUREMENTS)
        .map_err(|error| format!("formal-measurements.yml must parse: {error}"))?;
    let jobs = at(&workflow, &["jobs"])
        .and_then(Value::as_mapping)
        .ok_or("the workflow must declare jobs")?;
    jobs.values()
        .filter_map(|job| at(job, &["steps"]).and_then(Value::as_sequence))
        .find(|steps| {
            steps
                .iter()
                .any(|step| step.get("name").and_then(Value::as_str) == Some(MEASURE_STEP))
        })
        .and_then(|steps| {
            steps
                .iter()
                .find(|step| step.get("name").and_then(Value::as_str) == Some(MEASURE_STEP))
        })
        .and_then(|step| step.get("run").and_then(Value::as_str))
        .map(str::to_owned)
        .ok_or_else(|| format!("the step {MEASURE_STEP:?} must run a script"))
}

/// The statuses the wrapper substitute returns, one per harness in turn.
#[derive(Clone, Copy)]
enum Plan {
    /// Every harness verifies and the wrapper reports success.
    AllSucceed,
    /// The first harness exhausts a budget; the rest still succeed.
    OrdinaryFailure,
    /// The first harness reports an unconfirmed process-group cleanup.
    CleanupUnconfirmed,
    /// The first harness's codegen fails before it is measured.
    CodegenFails,
}

impl Plan {
    /// The statuses the wrapper returns, one per harness in loop order.
    fn statuses(self) -> [i32; 5] {
        match self {
            Self::AllSucceed | Self::CodegenFails => [0; 5],
            Self::OrdinaryFailure => [1, 0, 0, 0, 0],
            Self::CleanupUnconfirmed => [125, 0, 0, 0, 0],
        }
    }
}

/// A scratch tree with the substitutes and the directory the step changes into.
struct Fixture {
    root: PathBuf,
}

impl Fixture {
    /// Create the substitutes and an empty raw directory.
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "combobulate-ac02-loop-{}-{}",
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
        let root = &self.root;
        // The step runs from the Kani fixture directory, three levels below the
        // repository root, and names the raw directory as `../../../formal-raw`.
        // The scratch working directory has to have the same depth.
        fs::create_dir_all(root.join("bin"))?;
        fs::create_dir_all(root.join("work/a/b"))?;
        fs::create_dir_all(root.join("formal-raw"))?;
        fs::write(
            root.join("formal-raw/metadata.json"),
            "{\"image_os\": \"test\"}\n",
        )?;
        // `cargo-kani` fails here only when the case asks a codegen step to
        // fail; the measurement calls are never reached in that case.
        write_script(
            &root.join("bin/cargo-kani"),
            "#!/bin/sh\nexit \"${CARGOKANI_STATUS:-0}\"\n",
        )?;
        // The wrapper substitute records each call and returns the planned
        // status for its position in the loop.
        write_script(
            &root.join("bin/uv"),
            concat!(
                "#!/bin/sh\n",
                "printf '%s\\n' \"$*\" >> \"$CALLS\"\n",
                "index=$(wc -l < \"$CALLS\")\n",
                "status=$(sed -n \"${index}p\" \"$STATUS_FILE\")\n",
                "[ -n \"$status\" ] || status=0\n",
                "exit \"$status\"\n"
            ),
        )?;
        // The step's job-time recorder relies on python3; the real interpreter
        // is used directly so the substitute directory cannot shadow it.
        write_script(
            &root.join("bin/python3"),
            &format!("#!/bin/sh\nexec {} \"$@\"\n", which_python()),
        )?;
        Ok(())
    }

    /// Run the step script with the plan's statuses and a fresh call log.
    fn run(&self, plan: Plan) -> Output {
        let script = measure_script()
            .unwrap_or_else(|error| panic!("the measurement step is unreadable: {error}"));
        let statuses = plan
            .statuses()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        let status_file = self.root.join("status");
        let prepared = fs::write(&status_file, format!("{statuses}\n"))
            .and_then(|()| fs::write(self.root.join("calls"), ""));
        assert!(
            prepared.is_ok(),
            "the fixture must be writable: {prepared:?}"
        );
        let calls = self.root.join("calls");
        let codegen = matches!(plan, Plan::CodegenFails);
        let output = Command::new("bash")
            .arg("-c")
            .arg(&script)
            .current_dir(self.root.join("work/a/b"))
            .env(
                "PATH",
                format!("{}/bin:{}", self.root.display(), SYSTEM_PATH),
            )
            .env("CALLS", &calls)
            .env("STATUS_FILE", &status_file)
            .env("CARGOKANI_STATUS", if codegen { "1" } else { "0" })
            .output();
        assert!(output.is_ok(), "the step must be executable: {output:?}");
        output.unwrap_or_else(|_| unreachable!())
    }

    /// Return the number of measured calls the step made.
    fn calls(&self) -> usize {
        let text = fs::read_to_string(self.root.join("calls"));
        assert!(text.is_ok(), "the call log must be readable: {text:?}");
        text.map_or(0, |log| log.lines().count())
    }

    /// Return whether the step recorded a job time.
    fn records_job_time(&self) -> bool {
        let text = fs::read_to_string(self.root.join("formal-raw/metadata.json"));
        assert!(text.is_ok(), "the metadata must be readable: {text:?}");
        text.is_ok_and(|metadata| {
            serde_json::from_str::<serde_json::Value>(&metadata)
                .ok()
                .and_then(|document| {
                    document
                        .get("job_seconds")
                        .and_then(serde_json::Value::as_i64)
                })
                .is_some()
        })
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Best-effort cleanup: a leftover scratch directory must not turn a
        // passing test into a failure, and the name is unique per run.
        let _cleanup = fs::remove_dir_all(&self.root);
    }
}

/// The system search path the substitutes need for core utilities.
///
/// A fixed path avoids reading the ambient environment in the test: the
/// substitutes call only standard tools, and the repository's toolchain is
/// addressed by absolute path where it is needed.
const SYSTEM_PATH: &str = "/usr/local/bin:/usr/bin:/bin";

/// Find the real Python interpreter before the substitutes are on `PATH`.
fn which_python() -> String {
    let output = Command::new("/usr/bin/env")
        .args(["python3", "-c", "import sys; print(sys.executable)"])
        .output();
    assert!(
        output.as_ref().is_ok_and(|done| done.status.success()),
        "a python3 interpreter is required: {output:?}"
    );
    output.map_or_else(
        |_| unreachable!(),
        |done| String::from_utf8_lossy(&done.stdout).trim().to_owned(),
    )
}

/// Write one executable substitute.
fn write_script(path: &Path, body: &str) -> std::io::Result<()> {
    fs::write(path, body)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

/// Requires every harness to be measured when none fails.
#[test]
fn a_clean_job_measures_every_harness() {
    let fixture = Fixture::new();
    let output = fixture.run(Plan::AllSucceed);
    assert!(
        output.status.success(),
        "a clean run must succeed, got: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fixture.calls(), 5, "every harness must be measured once");
    assert!(
        fixture.records_job_time(),
        "the job time must be recorded on success"
    );
}

/// Requires an ordinary failure to keep measuring the rest.
#[test]
fn an_ordinary_failure_keeps_measuring() {
    let fixture = Fixture::new();
    let output = fixture.run(Plan::OrdinaryFailure);
    assert!(
        output.status.success(),
        "an ordinary verification failure must not stop the step"
    );
    assert_eq!(
        fixture.calls(),
        5,
        "the remaining harnesses must still be measured"
    );
}

/// Requires an unconfirmed cleanup to stop before the next harness.
#[test]
fn an_unconfirmed_cleanup_stops_the_loop() {
    let fixture = Fixture::new();
    let output = fixture.run(Plan::CleanupUnconfirmed);
    assert!(
        !output.status.success(),
        "an unconfirmed cleanup must fail the step"
    );
    assert_eq!(
        fixture.calls(),
        1,
        "no harness may be measured beside a leaked verifier"
    );
    assert!(
        fixture.records_job_time(),
        "an early exit must still record the job time"
    );
}

/// Requires a codegen failure to stop the step and still record the job time.
#[test]
fn a_codegen_failure_still_records_the_job_time() {
    let fixture = Fixture::new();
    let output = fixture.run(Plan::CodegenFails);
    assert!(
        !output.status.success(),
        "a codegen failure must fail the step rather than skip the harness"
    );
    assert_eq!(
        fixture.calls(),
        0,
        "a harness whose codegen failed must not be measured"
    );
    assert!(
        fixture.records_job_time(),
        "the EXIT trap must record the job time on every path"
    );
}
