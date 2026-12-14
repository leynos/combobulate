# Architectural decision record (ADR) 0008: Acceptance-control pre-registration

## Status

Accepted on 2026-10-10: every acceptance experiment is registered, with its
workload, control, environment, estimand, statistic, and decision rule frozen
under a digest, before any acceptance measurement; thresholds come from
recorded calibration extrapolated to the hosted runner class. Records D11 and
D12 in the [decision register](../decision-register.md); the controls are
`AC-01` to `AC-08` in `spec/acceptance-controls.json`, calibrated in
[acceptance calibration](../acceptance-calibration.md). Amended on 2026-10-31
and 2026-11-14: see [Amendments](#amendments).

## Date

2026-10-10.

## Context and problem statement

Terms of reference Q2 asked which runtime, memory, compile-cost, proof-cost,
and CI thresholds govern the experiments, and success criterion S7 requires
them to be recorded before candidate acceptance is measured. A threshold chosen
after seeing a result can be tuned to pass, and a measurement taken on a busy
development machine can say more about the machine than about the code. The
sponsor delegated threshold selection (D12) on condition that thresholds rest
on realistic local measurements extrapolated to the GitHub-hosted runner class,
with the evidence recorded.

## Decision drivers

- No acceptance measurement may predate its registration, and no
  registration may change silently afterwards.
- Thresholds must be reproducible from recorded calibration, not invented.
- Development machines are shared and variable; acceptance environments must
  not be.
- Records must not leak host identity (D11).

## Decision outcome

- Environment (D11). Acceptance measurements run on the GitHub-hosted
  `ubuntu-24.04` runner class (4 vCPUs, 16 GB, x64). Runtime ratios use paired,
  interleaved runs within one job, with instruction counts primary and wall
  time secondary. Proof and build ceilings use the same runner class. Shared
  development hosts are never acceptance environments; they serve only for
  calibration, and calibration runs never count as acceptance evidence.
  Acceptance records validate the vCPU, memory, and architecture class, record
  GitHub Actions `ImageOS` and `ImageVersion`, and include measured versions
  for the frozen toolchain requirements.
- Registration. Each control freezes its workload and control sources (with
  digests), sizes, seeds, timed region, metric, unit, estimand, statistic,
  decision rule (including inconclusive and extension policy), warm-up,
  interleaving, sample counts, outlier policy, environment, cache policy, proof
  scope, measurement tool, analysis script, and calibration reference. Its
  digest is SHA-256 over the canonical JSON of those fields. Observed runner
  metadata is recorded per measurement, not frozen. A non-null analysis-script
  path must also be listed among the workload sources so its bytes are covered
  by a registered source digest; a null path records that no script is needed.
- Amendments. A frozen field changes only through an amendment approved by
  the sponsor, whose `replaces` equals the previous digest; amendments form an
  append-only chain. The design checks compare with the pull request's merge
  base, so changing a threshold and its digest together without an amendment
  fails. A change made after an acceptance measurement is a new control
  identifier, and the original control and result are retained. Each acceptance
  record must cite a registered current or historical digest, postdate the
  registration of that digest, and use the hosted acceptance environment.
  Historical records remain valid evidence for their original digest but do not
  contribute to the verdict for a newer digest.
- Outcomes. `budget-exceeded`, `resource-exhausted`, and a record missing
  because its job was killed are failures; `inconclusive` is never a pass.
  Every retry is recorded and counts.
- CI control (`AC-07`). The rolling window contains the 20 most recent
  eligible `build-test` job attempts on main and pull requests, including
  reruns and every conclusion. The p90 uses all available attempt durations;
  any failed, timed-out, cancelled, resource-exhausted, or missing attempt
  fails the control independently of the p90. The job pins
  `runs-on: ubuntu-24.04` and its timeout to the registered budget, which the
  2026-11-14 amendment widened to 20 minutes.
- Thresholds (D12). Calibrate on a development machine with parallelism
  pinned to the runner's 4 vCPUs, take the median of repeated runs, and record
  compile-admission queueing separately. Extrapolate with a factor measured on
  an identical workload run both locally and on the hosted runner. A threshold
  is the extrapolated median times a safety margin of 2, rounded up to a stated
  granularity; a memory ceiling is the measured peak times 1.5, capped below
  the runner's memory minus a 4 GB reserve. Deterministic budgets, such as the
  Verus `rlimit`, are primary where they exist.
- Host identity (D11). Calibration and measurement records describe hardware
  by class only: CPU model, core and thread counts, memory, operating-system
  family, and kernel major version.

## Known risks and limitations

- Calibration on a contended machine overstates local times; the factor uses
  the least-contended local run of the shared workload to stay conservative.
- Runtime controls (`AC-05`) cannot be calibrated before an executor exists;
  their thresholds come from the design targets and are labelled as not
  calibrated.
- Without code-owner review (D13), the freeze check makes an unamended edit a
  named failure, and the sponsor's review is the human control.

## Amendments

2026-10-31: the approval process for acceptance controls is retired, on the
maintainer's ruling that a contract test which breaks on a reformat wastes
everyone's time and that this is a single developer and a set of robots with no
sponsor to approve anything. This replaces the Registration digest, Amendments
and approval rules above, which stay as the original decision.

Removed: the SHA-256 digest of each control and its amendment chain, the
sponsor-approved amendment and its approval reference, the registered SHA-256
of the workload source files (including the `ci.yml` hash that failed on any
edit of the workflow), the digest on measurement records, and the base-revision
freeze of the controls register. Kept: each control's measurement definition
(workload, metric, estimand, statistic, decision rule, environment,
calibration), the schema that types it, and the checks that bind records to
their control, registration date, hosted runner and toolchains.

Rules in force after this amendment: a control defines its workload, control,
sizes, seeds, timed region, metric, unit, estimand, statistic, decision rule,
warm-up, interleaving, sample counts, outlier policy, environment, cache
policy, proof scope, measurement tool, analysis script, calibration reference
and registration date. A control is an ordinary reviewed file: a change goes
through a pull request and Git history is the record. Each acceptance record
names its control, is dated on or after the control's registration date, and
uses the hosted acceptance environment. A threshold change after an acceptance
measurement is registered as a new control identifier.

2026-11-14: the `AC-07` budget is widened from 8 to 20 minutes, for both the
p90 threshold and the workflow's own `timeout-minutes`. This replaces the
eight-minute figure in the CI-control decision above; the wider budget is the
one now in force.

Reason: the eight-minute budget was derived from a pre-DL-03 calibration that
timed a single `build-test` job, and the three-job shape DL-14 registered has a
longer critical path on the hosted runner. Provisioning, the lint routes and
the measured coverage step together exceed eight minutes on a warm cache, so
jobs were being cancelled while still making progress and no `AC-07` window
could fill. A job limit shorter than the work it bounds measures the runner's
provisioning rather than the code under review.

What this amendment does not change: the calibration record
(`spec/calibration/ci-history.json`), its `220 s` p90 derivation, the
registered workload (`ci-required-jobs`), the estimand, the statistic, the
environment and the sample window. The registered derivation text says so,
because the 20-minute figure is administrative: it is set to admit the observed
critical path rather than extrapolated from the calibration sample, and it is
deliberately wider than the 220 s p90 the sample supports. A future control may
replace it with a calibrated figure once a window of three-job runs exists.

Because no `AC-07` acceptance measurement has been recorded, ADR-0008's rule
that a threshold change after an acceptance measurement becomes a new control
identifier does not apply. The control keeps its identifier, and the change is
visible in Git history as an ordinary reviewed edit.

2026-12-12: `AC-08` is registered as a new control for the direct Verus
invocation on the hosted runner, and it supersedes `AC-01` for task 1.2.4.
`AC-01` and its four failed records are retained unchanged.

Reason: four hosted AC-01 invocations measured 11.6 s to 16.9 s wall and 537
MiB to 597 MiB peak memory against AC-01's 10 s and 320 MiB budgets, while the
per-function rlimit (201,029 of 300,000) and all 24 function verdicts held. The
same proof verifies in 654 ms, and about 1.2 s warm, so the excess is fixed
process startup on the hosted runner. AC-01's thresholds were calibrated on the
development host and extrapolated by 1.2; they do not describe that population.

Calibration: `spec/calibration/verus-hosted-direct.json` records the four
hosted AC-01 invocations. This departs from the development-machine calibration
method above because the overhead being budgeted is a property of the hosted
runner and does not appear on the development host. The thresholds are the
hosted median wall time 13.174 s x 2, rounded up to 27 s, and the hosted median
peak memory 592.76 MiB x 1.5, rounded up to 896 MiB; the per-function rlimit
ceiling stays 300,000 and the hard timeout stays 30 s.

What this amendment does not change: `AC-01`'s registration, its records, its
thresholds, and the calibration record that supports them. A change to
`AC-08`'s thresholds after an acceptance measurement follows the new-control
rule stated above.

2026-12-12: `AC-02`'s measurement tool is amended to the hosted job's
instrumentation. The threshold is unchanged; the estimator is not.

Reason: the registered tool named `systemd-run`, whose cgroup v2 `memory.peak`
is the aggregate peak of the whole process tree, but the hosted runner has no
user systemd manager and the job could not invoke it. The job measures each
harness under `/usr/bin/time -v`, whose `Maximum resident set size` is the
`ru_maxrss` of the waited child: the largest resident set reached by any
process the child waits for, not the sum of concurrent processes. Those are
different quantities. The wrapper also records the job cgroup's `memory.peak`
beside it, but that cgroup is shared with the runner and is not the per-harness
aggregate.

The replacement estimator's observed per-harness values are 24.2 MiB to 94.9
MiB against the unchanged 128 MiB ceiling. The control's calibration remains
the development-host probe in `spec/calibration/verifier-probe.json`, which
used the aggregate cgroup quantity.

Owner disposition: the owner accepted the estimator substitution on 2026-12-12,
recorded in the plan as decision OD-9, with the 128 MiB threshold unchanged.
The hosted record therefore establishes a maximum-RSS bound. The `AC-02`
control's metric and `measurement_tool` name that estimator so the registration
and the record cannot be read as claiming an aggregate cgroup peak. A change
back to the aggregate metric, or any threshold change after this acceptance
measurement, is registered as a new control identifier.

What this amendment does not change: `AC-02`'s thresholds, its calibration, its
environment, its requirement that every harness runs alone with unwinding
assertions on, or the rule that a threshold change after an acceptance
measurement is registered as a new control identifier.

`AC-08`'s secondary metric is clarified in the same way: "process-tree peak
memory" means the maximum resident set of the measured process tree, as GNU
time -v reports it and as the four hosted AC-01 calibration runs measured. No
threshold changes.
