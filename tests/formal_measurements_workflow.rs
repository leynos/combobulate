//! Contract for the hosted formal-measurement job's failure handling.
//!
//! A measurement whose process group could not be confirmed stopped leaves a
//! verifier running beside the next harness, so the times and memory recorded
//! after it describe a contaminated workload. The wrapper reports that state
//! with a status of its own, and the job must stop rather than continue the
//! loop. Ordinary verification failures must still continue, because their
//! records are the observations the job exists to produce. These cases read
//! the committed workflow so a later edit cannot quietly turn either rule
//! around.

use serde_yaml::Value;

const MEASUREMENTS: &str = include_str!("../.github/workflows/formal-measurements.yml");

/// The step that measures each AC-02 harness.
const MEASURE_STEP: &str = "Measure each harness alone";

/// The status the wrapper uses for an unconfirmed process-group cleanup.
const CLEANUP_FAILURE_STATUS: &str = "125";

/// Walks a YAML document by key, reporting a missing level as `None`.
fn at<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().try_fold(value, |parent, key| parent.get(*key))
}

/// Returns the steps of the job that declares the AC-02 measurement step.
fn measurement_steps(workflow: &Value) -> Result<&[Value], String> {
    let jobs = at(workflow, &["jobs"])
        .and_then(Value::as_mapping)
        .ok_or("the measurements workflow must declare jobs")?;
    jobs.values()
        .filter_map(|job| at(job, &["steps"]).and_then(Value::as_sequence))
        .find(|steps| {
            steps
                .iter()
                .any(|entry| entry.get("name").and_then(Value::as_str) == Some(MEASURE_STEP))
        })
        .map(Vec::as_slice)
        .ok_or_else(|| format!("a job must contain the step {MEASURE_STEP:?}"))
}

/// Returns the shell body of the AC-02 measurement step.
fn measure_script(workflow: &Value) -> Result<&str, String> {
    measurement_steps(workflow)?
        .iter()
        .find(|step| step.get("name").and_then(Value::as_str) == Some(MEASURE_STEP))
        .and_then(|step| step.get("run").and_then(Value::as_str))
        .ok_or_else(|| format!("the step {MEASURE_STEP:?} must run a script"))
}

/// Reports whether a line outside a statement carries no command.
///
/// Comments and blank lines between statements are prose, so they are skipped;
/// the same text inside a continued statement is part of the command.
fn is_skippable(line: &str) -> bool { line.is_empty() || line.starts_with('#') }

/// Returns the logical lines of a shell script that run, ignoring comments.
///
/// A command may continue over several physical lines with a trailing
/// backslash, so a statement is matched after those continuations are joined.
fn executed_lines(script: &str) -> Vec<String> {
    let mut joined: Vec<String> = Vec::new();
    let mut pending = String::new();
    for line in script.lines().map(str::trim) {
        if pending.is_empty() && is_skippable(line) {
            continue;
        }
        let continued = line.ends_with('\\');
        let text = line.trim_end_matches('\\').trim_end();
        pending.push_str(text);
        if continued {
            pending.push(' ');
            continue;
        }
        if !pending.is_empty() {
            joined.push(std::mem::take(&mut pending));
        }
    }
    if !pending.is_empty() {
        joined.push(pending);
    }
    joined
}

/// Requires the job to stop the loop on an unconfirmed cleanup.
#[test]
fn the_kani_loop_stops_when_cleanup_is_unconfirmed() -> Result<(), String> {
    let workflow: Value = serde_yaml::from_str(MEASUREMENTS)
        .map_err(|error| format!("formal-measurements.yml must parse: {error}"))?;
    let script = measure_script(&workflow)?;
    let lines = executed_lines(script);
    let guard = lines
        .iter()
        .position(|line| line.contains(&format!("-eq {CLEANUP_FAILURE_STATUS}")))
        .ok_or_else(|| {
            format!(
                concat!(
                    "the loop must test for the wrapper's cleanup-failure status ",
                    "{}"
                ),
                CLEANUP_FAILURE_STATUS
            )
        })?;
    let after_guard = lines
        .get(guard..)
        .ok_or("the guard line must be inside the script")?;
    // The branch runs from the guard to the loop's `fi`, so an unrelated
    // `exit 1` later in the step cannot satisfy the rule. The guard is the
    // `if [ ... -eq 125 ]`, so the body ends at its `fi`.
    let branch = after_guard
        .iter()
        .take_while(|line| *line != "fi")
        .cloned()
        .collect::<Vec<_>>();
    if !branch.iter().any(|line| line.starts_with("exit 1")) {
        return Err(
            "an unconfirmed cleanup must exit the step rather than measure the next harness"
                .to_owned(),
        );
    }
    Ok(())
}

/// Requires an ordinary verification failure to keep the loop going.
#[test]
fn an_ordinary_failure_does_not_stop_the_loop() -> Result<(), String> {
    let workflow: Value = serde_yaml::from_str(MEASUREMENTS)
        .map_err(|error| format!("formal-measurements.yml must parse: {error}"))?;
    let script = measure_script(&workflow)?;
    let lines = executed_lines(script);
    let measured = lines
        .iter()
        .find(|line| line.contains("measure_command.py"))
        .ok_or("the loop must invoke the measurement wrapper")?;
    if !measured.ends_with("|| status=$?") {
        return Err(format!(
            "the measured call must capture its status without aborting the step, got {measured:?}"
        ));
    }
    Ok(())
}

/// Requires the job time to be recorded on every exit path.
#[test]
fn an_interrupted_job_still_records_its_time() -> Result<(), String> {
    let workflow: Value = serde_yaml::from_str(MEASUREMENTS)
        .map_err(|error| format!("formal-measurements.yml must parse: {error}"))?;
    let script = measure_script(&workflow)?;
    let lines = executed_lines(script);
    let recorder = lines
        .iter()
        .find(|line| line.contains("record_job_time()"))
        .ok_or("the step must define a job-time recorder")?;
    if !recorder.starts_with("record_job_time()") {
        return Err(format!(
            "the job-time recorder must be a function, got {recorder:?}"
        ));
    }
    if !lines.iter().any(|line| line == "trap record_job_time EXIT") {
        return Err(concat!(
            "the step must install the recorder as an EXIT trap, or an ",
            "interrupted job leaves no job time"
        )
        .to_owned());
    }
    Ok(())
}
