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
    fn new() -> std::io::Result<Self> {
        let root = std::env::temp_dir().join(format!(
            "combobulate-ac02-loop-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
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
        let python = which_python()?;
        write_script(
            &root.join("bin/python3"),
            &format!("#!/bin/sh\nexec {python} \"$@\"\n"),
        )?;
        Ok(Self { root })
    }

    /// Run the step script with the plan's statuses and a fresh call log.
    fn run(&self, plan: Plan) -> std::io::Result<Output> {
        let script = measure_script().map_err(|error| {
            std::io::Error::other(format!("the measurement step is unreadable: {error}"))
        })?;
        let statuses = plan
            .statuses()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        let status_file = self.root.join("status");
        fs::write(&status_file, format!("{statuses}\n"))?;
        let calls = self.root.join("calls");
        fs::write(&calls, "")?;
        let codegen = matches!(plan, Plan::CodegenFails);
        Command::new("bash")
            .arg("-c")
            .arg(&script)
            .current_dir(self.root.join("work/a/b"))
            .env("PATH", format!("{}/bin:{}", self.root.display(), path()))
            .env("CALLS", &calls)
            .env("STATUS_FILE", &status_file)
            .env("CARGOKANI_STATUS", if codegen { "1" } else { "0" })
            .output()
    }

    /// Return the number of measured calls the step made.
    fn calls(&self) -> std::io::Result<usize> {
        Ok(fs::read_to_string(self.root.join("calls"))?.lines().count())
    }

    /// Return the recorded job time field, if the step wrote one.
    fn job_seconds(&self) -> std::io::Result<Option<i64>> {
        let text = fs::read_to_string(self.root.join("formal-raw/metadata.json"))?;
        Ok(serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|document| {
                document
                    .get("job_seconds")
                    .and_then(serde_json::Value::as_i64)
            }))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.root); }
}

/// The current search path, so the substitutes can still find core utilities.
fn path() -> String { std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_owned()) }

/// Find the real Python interpreter before the substitutes are on `PATH`.
fn which_python() -> std::io::Result<String> {
    let output = Command::new("/usr/bin/env")
        .args(["python3", "-c", "import sys; print(sys.executable)"])
        .output()?;
    if !output.status.success() {
        return Err(std::io::Error::other("no python3 interpreter is available"));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Write one executable substitute.
fn write_script(path: &Path, body: &str) -> std::io::Result<()> {
    fs::write(path, body)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

/// Requires every harness to be measured when none fails.
#[test]
fn a_clean_job_measures_every_harness() -> Result<(), String> {
    let fixture = Fixture::new().map_err(|error| format!("fixture: {error}"))?;
    let output = fixture
        .run(Plan::AllSucceed)
        .map_err(|error| format!("step: {error}"))?;
    assert!(
        output.status.success(),
        "a clean run must succeed, got: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fixture.calls().map_err(|error| error.to_string())?,
        5,
        "every harness must be measured once"
    );
    assert!(
        fixture
            .job_seconds()
            .map_err(|error| error.to_string())?
            .is_some(),
        "the job time must be recorded on success"
    );
    Ok(())
}

/// Requires an ordinary failure to keep measuring the rest.
#[test]
fn an_ordinary_failure_keeps_measuring() -> Result<(), String> {
    let fixture = Fixture::new().map_err(|error| format!("fixture: {error}"))?;
    let output = fixture
        .run(Plan::OrdinaryFailure)
        .map_err(|error| format!("step: {error}"))?;
    assert!(
        output.status.success(),
        "an ordinary verification failure must not stop the step"
    );
    assert_eq!(
        fixture.calls().map_err(|error| error.to_string())?,
        5,
        "the remaining harnesses must still be measured"
    );
    Ok(())
}

/// Requires an unconfirmed cleanup to stop before the next harness.
#[test]
fn an_unconfirmed_cleanup_stops_the_loop() -> Result<(), String> {
    let fixture = Fixture::new().map_err(|error| format!("fixture: {error}"))?;
    let output = fixture
        .run(Plan::CleanupUnconfirmed)
        .map_err(|error| format!("step: {error}"))?;
    assert!(
        !output.status.success(),
        "an unconfirmed cleanup must fail the step"
    );
    assert_eq!(
        fixture.calls().map_err(|error| error.to_string())?,
        1,
        "no harness may be measured beside a leaked verifier"
    );
    assert!(
        fixture
            .job_seconds()
            .map_err(|error| error.to_string())?
            .is_some(),
        "an early exit must still record the job time"
    );
    Ok(())
}

/// Requires a codegen failure to stop the step and still record the job time.
#[test]
fn a_codegen_failure_still_records_the_job_time() -> Result<(), String> {
    let fixture = Fixture::new().map_err(|error| format!("fixture: {error}"))?;
    let output = fixture
        .run(Plan::CodegenFails)
        .map_err(|error| format!("step: {error}"))?;
    assert!(
        !output.status.success(),
        "a codegen failure must fail the step rather than skip the harness"
    );
    assert_eq!(
        fixture.calls().map_err(|error| error.to_string())?,
        0,
        "a harness whose codegen failed must not be measured"
    );
    assert!(
        fixture
            .job_seconds()
            .map_err(|error| error.to_string())?
            .is_some(),
        "the EXIT trap must record the job time on every path"
    );
    Ok(())
}
