# Acceptance calibration

This report records how the pre-registered acceptance controls `AC-01` to
`AC-08` in `spec/acceptance-controls.json` got their thresholds. Threshold
selection (decision D12) normally rests on realistic measurements on the
development machine, extrapolated to the GitHub-hosted runner class (4 vCPUs,
16 GB, x64), with the evidence recorded. `AC-08` is the exception: its budget
describes the fixed process startup of the direct invocation on the hosted
runner, which the development host does not exhibit, so it is calibrated from
hosted observations and ADR-0008's 2026-12-12 amendment records why. `AC-07`'s
threshold came from the single `build-test` job that predated DL-03; DL-14
widened its workload to every required pull-request job without changing the
threshold, and the window restarts empty on the new CI shape.
[ADR-0008](adrs/adr-0008-acceptance-control-pre-registration.md) states the
protocol. Calibration runs are not acceptance evidence. `AC-01` has four hosted
acceptance records, all budget-exceeded, and `AC-02` has a passing hosted
record; `AC-08` is registered on the hosted direct-invocation calibration below
after the owner chose a new control (ADR-0008's 2026-12-12 amendment).

## Environments

Machine records live in `spec/calibration/`. Following decision D11, they name
hardware by class only.

| Record                         | Hardware class                                                            | Purpose                                 |
| ------------------------------ | ------------------------------------------------------------------------- | --------------------------------------- |
| `shared-workloads-local.json`  | Shared development host: AMD Ryzen 9 3900, 12 cores, 24 threads           | Local half of the extrapolation factor  |
| `shared-workloads-runner.json` | GitHub-hosted runner, `ubuntu-24.04` image 20261004.327                   | Hosted half of the extrapolation factor |
| `verifier-probe.json`          | Shared development host                                                   | Verus and Kani costs (`AC-01`, `AC-02`) |
| `verus-hosted-direct.json`     | GitHub-hosted runner, `ubuntu-24.04` image 20261129.29.1                  | Hosted direct-invocation cost (`AC-08`) |
| `builds.json`                  | Shared development host                                                   | Build costs (`AC-04`; informs `AC-03`)  |
| `ci-history.json`              | GitHub-hosted runners, last 20 `build-test` attempts regardless of result | Pre-DL-03 CI critical path (`AC-07`)    |

_Table 1: Calibration records._

The development host was shared with other agents throughout: its load average
ranged from about 20 to 41 on 24 threads, and all four compile-admission slots
were usually held. Local wall times are therefore noisy and, if anything,
inflated; the method below is designed so that noise loosens thresholds rather
than tightening them.

## Method

1. Toolchains. Rust nightly-2026-08-27 with the repository's Cranelift dev
   profile; Verus 0.2026.09.06.8dea4a2 (Rust 1.98.0) with Z3 4.16.0; Kani
   0.67.0 (CBMC with CaDiCaL); Python 3.14; Polars 0.55.2 with the `lazy`
   feature, no longer provisional: task 1.2.1 pinned it in the facade manifest
   and in `spec/toolchain-profiles.json` under ADR-0010, so the calibration
   measured the release the gate now builds rather than a candidate.
2. Probe. `tools/calibration/cardinality-probe/` is a standalone crate, outside
   the repository package and workspace, with a checked cardinality function
   (zero extent first, then checked multiplication), a Verus proof of its full
   specification, and Kani harnesses with `cover!` statements. It is a
   calibration probe, not the shipped kernel, which task 1.2.4 owns.
3. Repetition. Five runs per build workload, reporting the median. Verus and
   Kani runs execute under `systemd-run --user`, which reports the process
   tree's peak memory from cgroup v2.
4. Parallelism. Builds run with four jobs to match the runner's four vCPUs.
   Compilations pass through the host's compile-admission queue; no waiting
   line was captured, but other builds still contended for the CPU. The final
   two Polars cold runs used a fresh Cargo target directory and
   `SCCACHE_RECACHE=1` through the managed cache wrapper so each compiler
   result was recomputed under the same admission queue.
5. CI history. Select the 20 most recent eligible workflow runs by run start
   time from the `Design contracts` and `CI` workflows on `main` and pull
   requests. Enumerate every rerun separately and do not filter by conclusion.
   Record each run's longest required pull-request job, excluding queue time,
   and that job's conclusion. Failed, timed-out, cancelled, and missing jobs
   remain in the window. For `AC-07`, any such job fails its run independently
   of the duration percentile, and an acceptance record therefore carries each
   required job's own conclusion in `required_job_conclusions`: the longest
   job's conclusion alone cannot state whether a shorter job failed. That map
   must name every job the workflow declares, not merely one of them; the
   checker compares it with the workflow's own required set and refuses a
   record that omits a job, since an unlisted failure would otherwise read as a
   success. A required job the run never created is recorded with the value
   `missing`, which is the schema's own and not one of GitHub's conclusions:
   omitting its key is a malformed record, and writing a conclusion nobody
   observed would misreport the run. Recording `missing` fails AC-07 on its
   own, independently of the duration percentile. The record in
   `spec/calibration/ci-history.json` predates DL-14 and samples the single
   `build-test` job instead, which is why its workload is registered as
   `ci-build-test`.
6. Extrapolation factor. The same workload ran on both machines: the design
   checks' `unittest` and pytest suites at commit 398d2f6. Hosted to local
   median ratios were 0.92 (`unittest`: 28.4 s against 30.9 s) and 1.17
   (pytest: 3.73 s against 3.19 s). The factor is the larger, rounded up to
   1.2. This replaces a published processor benchmark, because the hosted
   runner's CPU model is not recorded.
7. Thresholds. Each time threshold is the local median times the factor
   times a safety margin of 2, rounded up to a stated granularity. Each memory
   ceiling is the measured peak times 1.5, rounded up to a multiple of 64 MiB
   and capped at 12 GiB (16 GB less a 4 GB reserve). The `AC-02` per-job budget
   allows ten harnesses, the expected harness count for tasks 1.2.4 and 1.2.5,
   not the two harnesses of the probe. The Verus `rlimit` is deterministic, so
   it is the primary proof budget and needs no factor.

## Results and thresholds

| Control | Measurement (median)                                                                                                        | Threshold                                                                                        |
| ------- | --------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| `AC-01` | Verus: 1.64 s wall; max per-function rlimit 146,824; peak 201.8 MiB                                                         | rlimit 300,000 per function; 10 s wall (30 s hard timeout); 320 MiB                              |
| `AC-02` | Kani structural harnesses: 0.28 s and 1.01 s; peak 54.0 MiB                                                                 | 10 s per harness; 100 s per job; 128 MiB                                                         |
| `AC-08` | Verus direct invocation on the hosted runner: median 13.174 s wall; max per-function rlimit 201,029; median peak 592.76 MiB | rlimit 300,000 per function; 27 s wall (30 s hard timeout); 896 MiB                              |
| `AC-03` | Not calibrated: static admission does not exist yet                                                                         | One-sided 95% upper bound of the rebuild ratio at most 1.25 (design target)                      |
| `AC-04` | Cold builds: native 2.02 s, proof-capable 4.08 s, Polars 163.21 s median across five runs (60–381.84 s)                     | Polars cold 10 minutes, frozen before the final two runs; every other profile and phase 1 minute |
| `AC-05` | Not calibrated: no executor exists                                                                                          | Upper bound of each runtime ratio at most 1.5 (design target)                                    |
| `AC-06` | Not calibrated: a correctness bound                                                                                         | No tracked peak above its admitted bound; no untracked allocation                                |
| `AC-07` | Pre-DL-03 `build-test` p90 over 20 attempts: 220 s (workload `ci-build-test`)                                               | Every required job succeeds; longest required-job p90 within 20 minutes; timeout is 20 minutes   |

_Table 2: Calibrated measurements and registered thresholds._

The `AC-02` probe used `systemd-run --user`, which reports the process tree's
aggregate peak. The hosted acceptance job substitutes GNU time's maximum
resident set; ADR-0008's 2026-12-12 amendment records the difference, and the
owner accepted the substitution as OD-9 on 2026-12-12 with the 128 MiB
threshold unchanged. The hosted record therefore establishes a maximum-RSS
bound rather than an aggregate peak.

## Findings

- Verus proves the probe's unbounded specification in under 2 s, and its
  `rlimit` was identical in every run. A seeded mutant that returns `Some(1)`
  for a zero extent fails with "postcondition not satisfied".
- The hosted AC-01 record contradicted the local extrapolation: four runs
  measured 11.6 s to 16.9 s wall and 537 MiB to 597 MiB peak memory while the
  per-function rlimit stayed at 201,029. Verus's own timing for the same
  invocation is 654 ms, so the excess is fixed process startup on the hosted
  runner rather than proof work. `AC-08` therefore calibrates from the hosted
  observations instead of the development host; its wall and memory budgets
  follow the registered derivation in ADR-0008's 2026-12-12 amendment.
- Kani cannot discharge symbolic 64-bit multiplication on this host within a
  useful budget. A harness asserting the exact product of three full-width
  extents was stopped after 900 s, and one with extents below 2^16 after 18 min
  46 s (18 min 27 s of CPU, 154.5 MiB), both without a verdict. Both were
  removed from the probe. `AC-02` therefore scopes Kani to structural
  harnesses; multiplication belongs to Verus under `AC-01`, and a harness that
  needs symbolic multiplication needs its own calibration. Task 1.2.4 should
  plan its proofs accordingly.
- Polars dominates build cost: a cold Polars-enabled build took 60 to 382 s
  locally across five runs, while every other profile built in seconds. The
  additional cold runs took 60 and 62.24 s. The registered 10-minute ceiling
  remains unchanged and is above the slowest observed run.
- The calibration snapshot contains 20 eligible `build-test` attempts, all
  successful, with a nearest-rank p90 of 220 s. The `Design contracts` snapshot
  retains one failed attempt in its 20-attempt window; success status is not
  used to choose the sample. That window predates DL-03, so its per-job samples
  are not per-run longest-job samples and cannot be re-read as one. DL-14
  therefore registers the amended workload as `ci-required-jobs`. The new
  window starts empty when the three-job shape lands, and `AC-07` reports
  `inconclusive` until 20 runs have completed.
- The `AC-07` budget was widened from 8 to 20 minutes on 2026-11-14. The
  eight-minute figure was never met once the three-job shape landed: hosted
  `build-test` runs need longer than that for their provisioning, lint and
  coverage steps even with a warm cache, so jobs were being cancelled while
  still making progress. The widening changes only the decision rule's
  thresholds; the calibration sample, its `220 s` p90 derivation and the
  registered workload are untouched, and ADR-0008's amendment notes that the
  new figure is administrative rather than extrapolated.

## Reproduction

From `tools/calibration/cardinality-probe/`, with `VERUS_Z3_PATH` naming a Z3
4.16.0 binary:

```bash
verus verus/cardinality.rs --num-threads 4 --time-expanded --output-json
cargo kani --harness verification::zero_extent_short_circuits --exact
CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR=target/cal-polars cargo build --features polars
```

For a cold Polars run while the managed sccache wrapper is active, use a new
empty Cargo target directory and force sccache to recompute compiler results:

```bash
SCCACHE_RECACHE=1 CARGO_BUILD_JOBS=4 \
  CARGO_TARGET_DIR=target/cal-polars-cold-1 cargo build --features polars
```

Wrap each command in `systemd-run --user --wait --pipe --collect` to obtain its
peak memory. Start the CI history collection with this unfiltered inventory:

```bash
gh run list --workflow ci.yml --limit 100
```

Then enumerate every workflow run attempt and its jobs through the Actions REST
API. Select the 20 most recently started eligible workflow runs without a
conclusion filter, and take each run's longest required job. `recorded_on` for
acceptance evidence is the measurement date, not the date when the record is
committed. Record new calibration under `spec/calibration/` with the
measurement-record schema, and change a threshold only with a calibration
record that supports the new value.
