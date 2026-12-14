//! Execute the AC-02 measurement step against controlled substitutes.
//!
//! The step decides three things at the execution boundary: a 125 from the
//! measurement wrapper stops the loop before the next harness, an ordinary
//! failure continues, and the job time is written even when the step exits
//! early through a codegen failure. Reading the shell text proves none of
//! that, so these cases run the step's own script with `cargo-kani`, `uv` and
//! `python3` replaced by substitutes under a scratch working directory.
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
use serde_yaml::Value;

const MEASUREMENTS: &str = include_str!("../.github/workflows/formal-measurements.yml");

/// The step whose loop these cases exercise.
const MEASURE_STEP: &str = "Measure each harness alone";

/// The system search path the substitutes need for core utilities.
const SYSTEM_PATH: &str = "/usr/local/bin:/usr/bin:/bin";

/// Supplies unique fixture names when tests run concurrently.
static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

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

/// A scratch tree with the substitutes and the directories the step uses.
struct Fixture {
    parent: Dir,
    directory: Dir,
    name: String,
    path: Utf8PathBuf,
}

impl Fixture {
    /// Create the substitutes and an empty raw directory.
    fn new() -> Result<Self, Box<dyn Error>> {
        let parent_path = Utf8PathBuf::from_path_buf(std::env::temp_dir())
            .map_err(|path| io::Error::other(format!("non-UTF-8 temp path: {}", path.display())))?;
        let parent = Dir::open_ambient_dir(&parent_path, ambient_authority())?;
        let name = format!(
            "combobulate-ac02-loop-{}-{}",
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

    /// Populate the scratch tree with the substitutes and raw directory.
    fn prepare(&self) -> io::Result<()> {
        // The step runs three levels below the repository root and names the
        // raw directory as `../../../formal-raw`, so the working directory has
        // the same depth.
        self.directory.create_dir_all("bin")?;
        self.directory.create_dir_all("work/a/b")?;
        self.directory.create_dir_all("formal-raw")?;
        self.directory
            .write("formal-raw/metadata.json", "{\"image_os\": \"test\"}\n")?;
        let bin = self.directory.open_dir("bin")?;
        // `cargo-kani` fails here only when a case asks a codegen step to fail.
        write_script(
            &bin,
            "cargo-kani",
            "#!/bin/sh\nexit \"${CARGOKANI_STATUS:-0}\"\n",
        )?;
        // The wrapper substitute records each call and returns the planned
        // status for its position in the loop.
        write_script(
            &bin,
            "uv",
            concat!(
                "#!/bin/sh\n",
                "printf '%s\\n' \"$*\" >> \"$CALLS\"\n",
                "index=$(wc -l < \"$CALLS\")\n",
                "status=$(sed -n \"${index}p\" \"$STATUS_FILE\")\n",
                "[ -n \"$status\" ] || status=0\n",
                "exit \"$status\"\n"
            ),
        )?;
        // The step's recorder relies on python3; the real interpreter is used
        // directly so the substitute directory cannot shadow it.
        let python = which_python()?;
        write_script(
            &bin,
            "python3",
            &format!("#!/bin/sh\nexec {python} \"$@\"\n"),
        )
    }

    /// Run the step script with the plan's statuses and a fresh call log.
    fn run(&self, plan: Plan) -> Result<Output, Box<dyn Error>> {
        let script = measure_script()?;
        self.directory.write("status", status_lines(plan))?;
        self.directory.write("calls", "")?;
        let codegen = matches!(plan, Plan::CodegenFails);
        Ok(Command::new("bash")
            .arg("-c")
            .arg(&script)
            .current_dir(self.path.join("work/a/b"))
            .env("PATH", format!("{}/bin:{}", self.path, SYSTEM_PATH))
            .env("CALLS", self.path.join("calls"))
            .env("STATUS_FILE", self.path.join("status"))
            .env("CARGOKANI_STATUS", if codegen { "1" } else { "0" })
            .output()?)
    }

    /// Return the number of measured calls the step made.
    fn calls(&self) -> io::Result<usize> {
        Ok(text(&self.directory.read("calls")?)?.lines().count())
    }

    /// Return whether the step recorded a job time.
    fn records_job_time(&self) -> io::Result<bool> {
        let metadata = text(&self.directory.read("formal-raw/metadata.json")?)?;
        let document: serde_json::Value = serde_json::from_str(&metadata)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        Ok(document
            .get("job_seconds")
            .and_then(serde_json::Value::as_i64)
            .is_some())
    }
}

impl Drop for Fixture {
    /// Remove only this fixture's private scratch directory.
    fn drop(&mut self) { drop(self.parent.remove_dir_all(&self.name)); }
}

/// Render the plan's per-harness statuses as one newline-separated file body.
fn status_lines(plan: Plan) -> String {
    let mut body = String::new();
    for status in plan.statuses() {
        body.push_str(&status.to_string());
        body.push('\n');
    }
    body
}

/// Decode captured bytes as UTF-8 text, reporting invalid data explicitly.
fn text(bytes: &[u8]) -> io::Result<String> {
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// Find the real Python interpreter before the substitutes are on `PATH`.
fn which_python() -> io::Result<String> {
    let output = Command::new("/usr/bin/env")
        .args(["python3", "-c", "import sys; print(sys.executable)"])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other("no python3 interpreter is available"));
    }
    text(&output.stdout).map(|value| value.trim().to_owned())
}

/// Write one executable substitute through a capability directory.
fn write_script(directory: &Dir, name: &str, body: &str) -> io::Result<()> {
    directory.write(name, body)?;
    directory.set_permissions(name, Permissions::from_mode(0o700))
}

/// Requires every harness to be measured when none fails.
#[test]
fn a_clean_job_measures_every_harness() {
    let fixture = Fixture::new().expect("create the scratch fixture");
    let output = fixture.run(Plan::AllSucceed).expect("run the step");
    assert!(
        output.status.success(),
        "a clean run must succeed, got: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fixture.calls().expect("read the call log"),
        5,
        "every harness must be measured once"
    );
    assert!(
        fixture.records_job_time().expect("read the metadata"),
        "the job time must be recorded on success"
    );
}

/// Requires an ordinary failure to keep measuring the rest.
#[test]
fn an_ordinary_failure_keeps_measuring() {
    let fixture = Fixture::new().expect("create the scratch fixture");
    let output = fixture.run(Plan::OrdinaryFailure).expect("run the step");
    assert!(
        output.status.success(),
        "an ordinary verification failure must not stop the step"
    );
    assert_eq!(
        fixture.calls().expect("read the call log"),
        5,
        "the remaining harnesses must still be measured"
    );
}

/// Requires an unconfirmed cleanup to stop before the next harness.
#[test]
fn an_unconfirmed_cleanup_stops_the_loop() {
    let fixture = Fixture::new().expect("create the scratch fixture");
    let output = fixture.run(Plan::CleanupUnconfirmed).expect("run the step");
    assert!(
        !output.status.success(),
        "an unconfirmed cleanup must fail the step"
    );
    assert_eq!(
        fixture.calls().expect("read the call log"),
        1,
        "no harness may be measured beside a leaked verifier"
    );
    assert!(
        fixture.records_job_time().expect("read the metadata"),
        "an early exit must still record the job time"
    );
}

/// Requires a codegen failure to stop the step and still record the job time.
#[test]
fn a_codegen_failure_still_records_the_job_time() {
    let fixture = Fixture::new().expect("create the scratch fixture");
    let output = fixture.run(Plan::CodegenFails).expect("run the step");
    assert!(
        !output.status.success(),
        "a codegen failure must fail the step rather than skip the harness"
    );
    assert_eq!(
        fixture.calls().expect("read the call log"),
        0,
        "a harness whose codegen failed must not be measured"
    );
    assert!(
        fixture.records_job_time().expect("read the metadata"),
        "the EXIT trap must record the job time on every path"
    );
}
