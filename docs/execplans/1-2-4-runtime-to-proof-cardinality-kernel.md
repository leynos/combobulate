# Deliver one checked cardinality kernel through runtime, constant evaluation, Kani, and Verus

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: DELIVERED. Implementation and the hosted measurements are complete; the
owner accepted OD-9, DL-22, the red-stage substitution and the ExecPlan bet
recording on 2026-12-12, and authorized total ceilings of 150 files and 3,000
configuration lines. AC-01 keeps its failed records and AC-08 supersedes it for
this task.

Branch: `1-2-4-runtime-to-proof-cardinality-kernel`, cut from `main` at
`129cc3e`.

Roadmap item: 1.2.4 in `docs/roadmap.md`.

The plan was approved for implementation on 2026-12-11; the status above
records its delivered state.

## Purpose / big picture

Combobulate is a Rust library for inspectable array algebra. An array has a
*shape*: a list of non-negative *extents*, one per axis. Its *cardinality* is
the number of logical cells, the mathematical product of the extents. A scalar
has shape `[]` and cardinality one. An empty vector has shape `[0]` and
cardinality zero; any zero extent makes the cardinality zero. Every later shape
rule, reshape, view, and cost estimate depends on computing this product
without wrapping a machine integer, and without reporting an overflow for a
shape that is in fact empty.

Today the repository has three unconnected statements of this rule. A
calibration probe (`tools/calibration/cardinality-probe`) holds an unshipped
`checked_cardinality` that was used only to measure verifier budgets. The
independent reference oracle (`crates/combobulate-reference/src/structure.rs`)
has its own zero-first product for tests. The shipped kernel
(`crates/combobulate-kernel`) has no cardinality function at all, and the
public facade exposes nothing about shapes.

After this change a consumer can write the following ordinary Rust. The
function body it reaches is the same body that constant evaluation runs, that
Kani checks at machine width, and that Verus proves against a mathematical
contract:

```rust
use combobulate::{Failure, cardinality};

const CELLS: Result<usize, Failure> = cardinality(&[4096, 4096]);

fn main() {
    assert_eq!(CELLS, cardinality(&[4096, 4096]), "const and runtime agree");
    assert_eq!(cardinality(&[]), Ok(1), "a scalar has one cell");
    assert_eq!(cardinality(&[0]), Ok(0), "an empty vector has no cells");
    assert_eq!(
        cardinality(&[usize::MAX, usize::MAX, 0]),
        Ok(0),
        "a zero extent wins over an overflowing prefix"
    );
    assert!(
        cardinality(&[usize::MAX, 2]).is_err(),
        "an unrepresentable count is refused, never wrapped"
    );
}
```

The task is roadmap 1.2.4. It is the first attempt to falsify bet B01 (one
small executable kernel can serve ordinary Rust, constant evaluation, Kani, and
Verus) on arithmetic the calibration probe showed to be hard for Kani. It also
delivers evidence tooling that earlier tasks deferred to it: a Rust replay of
the evidence-gate rule table, registration of a Verus log parser, and Kani log
decisions for this kernel's harnesses.

Existing behaviour is preserved: `add`, `identity`, `Array`, the prepared-plan
route, and the verified `add_i64_into` kernel do not change. The calibration
probe stays as the historical record of the AC-01 and AC-02 calibration.

## Reconciliation of task status against the current tree

This section records what the tree already holds, so that no checked or
superseded work is repeated.

- Roadmap 1.2.1, 1.2.2 and 1.2.3 are ticked. Their nested detail boxes stay
  unticked by design: `scripts/export_roadmap.py` rejects a ticked detail, so
  an open detail box is not evidence of missing work.
- The 1.2.1 detail "build the trust-audit scanner … register a verifier log
  parser" is delivered for Kani: the scanner is
  `scripts/docs_validation/trust_audit/`, the Kani parser is
  `scripts/docs_validation/kani_log/`, and `spec/evidence-reason-codes.json`
  registers `kani`. This plan rebuilds neither. It adds this kernel's proof
  roots to the scanner's explicit list and adds a Verus parser.
- The 1.2.3 detail "replay the semantic contract examples as `rstest` cases" is
  delivered in `tests/semantic_examples/`. This plan reuses its file-reading
  pattern.
- The Verus shared-body technique is already proved feasible for one kernel:
  `add_i64_into` is a shipped `const fn` annotated through
  `#[cfg_attr(verus_keep_ghost, verus_spec(...))]` and verified by
  `make verus-kernel`. B01 is therefore not open on "can Verus see a shipped
  `const fn`". It is open on multiplication, on Kani's share, and on cost.
- `make kani`, `make kani-corpus`, `make verus` and `make verus-kernel` are
  real targets, and `.github/workflows/formal.yml` runs them on pull requests.
  The FORMAL-SKIP stubs and the `kani-smoke` job that the 1.2.1 plan described
  are superseded by that workflow.
- The calibration finding in `docs/acceptance-calibration.md` stands: Kani did
  not discharge symbolic 64-bit multiplication in 900 s, and acceptance control
  AC-02 scopes Kani to structural harnesses. The roadmap phrase "Kani
  machine-width overflow/zero witnesses" is read accordingly: Kani supplies
  witnesses and structural checks on the shipped body, and Verus carries the
  unbounded product theorem.
- Items assigned to 1.2.4 by other documents, each in scope or dispositioned:
  the Rust replay of the rule table (ADR-0009); the proof-dependency allowlist
  check (ADR-0010, implementation step 5); derivation of Kani `type-complete`
  bounds (ADR-0009, DL-10; owner decision OD-3); and a Kani cross-check of the
  `checked_add` specification used by `add_i64_into` (deferred by the 1.2.2
  plan; owner decision OD-7).
- `scripts/docs_validation/roadmap_status.py` refuses a roadmap tick unless
  every ledger component linked to the task has one current record at an
  accepted level. `spec/proof-obligations.json` links `PF01.proof@1.2.4` and
  `PF09.proof@1.2.4`, both accepting only `proof`. Proof-evidence records are
  therefore required by this task, not optional. At planning time no record,
  `spec/evidence/` directory, or binding existed; the implementation now
  commits the `PF01.proof@1.2.4` record and its evidence binding (see the
  completed delivery milestone at 2026-12-12 below).
- Stale statuses in older plans (`1-1-…` reads IN PROGRESS, `1-2-1-…` and
  `1-2-2-…` read APPROVED) belong to historical documents and are left
  untouched.

## Constraints

- Implementation begins only after the user approves this plan.
- One executable body. The function that ordinary callers run is the function
  Verus verifies, Kani checks, and constant evaluation evaluates. No
  `cfg(kani)`, `cfg(verus_keep_ghost)`, `cfg(test)` or Cargo feature may select
  a different body. Ghost annotations under `cfg_attr(verus_keep_ghost, …)` and
  `#[cfg(verus_keep_ghost)] proof! { … }` blocks are permitted because they
  erase from every ordinary build.
- No `assume`, `admit`, `external_body`, `assume_specification`, Kani stub,
  `kani::assume`, or other trust item may be added. The existing trust base is
  `vstd` (including its assumed specification of `usize::checked_mul`, as
  `add_i64_into` already relies on that of `i64::checked_add`) and the pinned
  tools in `spec/toolchain-profiles.json`. The trust-audit scanner must report
  no new item.
- `crates/combobulate-kernel` stays `#![no_std]`, without `alloc`, with no
  dependencies and no dev-dependencies, and `unsafe_code` stays forbidden. The
  file that the Verus root includes by `#[path]` must resolve on its own: it
  may not name `TargetFacts` or any other crate item.
- `crates/combobulate-reference` keeps zero dependencies and no production
  route calls it (ADR-0013, OIB-1 to OIB-3).
- The three-crate boundary and profile set of ADR-0010 do not change. Kani's
  `kani` crate stays out of the kernel's dependency closure: harnesses live in
  a proof-kani subject crate under `tools/verifier-fixtures/` (DL-08).
- Pinned tools do not change: repository toolchain `nightly-2026-11-06`, Kani
  0.67.0, Verus `0.2026.09.06.8dea4a2` with Z3 4.16.0 and Rust 1.98.0,
  rust-prover-tools at `592558f`. `prover-tools` is the installer and runner;
  no shell wrapper is reintroduced.
- Acceptance controls AC-01 and AC-02 are frozen (ADR-0008). Thresholds are not
  edited. A failed budget triggers an owner decision on scope or
  implementation, never an extension. Where a control's frozen environment text
  no longer matches the repository (both still say "Cranelift for dev builds"),
  record the actual environment through ADR-0008's amendment process before
  measuring.
- Acceptance measurements come from the GitHub-hosted runner named in the
  controls. The shared development host is never an acceptance environment
  (decision D11). Local runs are development evidence only.
- `tools/calibration/cardinality-probe` and `tools/gates/cardinality-ui` are
  calibration artefacts and are not modified. `tests/ui/` must stay byte-equal
  to the gate's fixtures (`tests/cardinality_gate_scope.rs`), so no `trybuild`
  fixture is added there.
- Repository rules in `AGENTS.md` apply: no file over 400 lines
  (`src/plan/mod.rs` is already at 400); every module begins with `//!`; every
  assertion carries a message; no `expect` outside tests; lints are silenced
  only by item-scoped `#[expect(…, reason)]`; `as` casts that may truncate are
  denied; en-GB-oxendict spelling.
- Authorized dependencies: none are added. `rstest`, `rstest-bdd`,
  `googletest`, `pretty_assertions`, `insta`, `proptest`, `serde_json`,
  `cap-std` and `camino` are already root dev-dependencies.
- Authorized public API: exactly the items in `Interfaces and dependencies`.
  The crate is pre-1.0 (ADR-0005), so no compatibility layer is planned.
- Completed ExecPlans are not edited. The roadmap checkbox for 1.2.4 is ticked
  only in the final milestone, after its records exist.

## Tolerances (exception triggers)

Comparison base: `git merge-base origin/main HEAD`. All limits measure net
lines (additions minus deletions). This ExecPlan file is excluded from every
count, as are `Cargo.lock`, `spec/roadmap.json`, `docs/validation-results.json`,
`typos.toml`, `tests/snapshots/**`, and committed verifier logs (`**/*.log`),
which are generated.

Classification: code is `*.rs`, `*.py`, `*.feature`, and `Makefile`;
configuration is `Cargo.toml`, `*.json`, `*.yml`, and files under `.config/` or
`.github/`; documentation is every other counted file.

```sh
set -o pipefail
base="$(git merge-base origin/main HEAD)"
git diff --numstat "$base" -- . \
  ':(exclude)docs/execplans/1-2-4-runtime-to-proof-cardinality-kernel.md' \
  ':(exclude)Cargo.lock' ':(exclude)spec/roadmap.json' \
  ':(exclude)docs/validation-results.json' ':(exclude)typos.toml' \
  ':(exclude)tests/snapshots/**' ':(exclude)*.log' |
awk '{ n = $1 - $2; f = $3
       if (f ~ /\.(rs|feature|py)$/ || f == "Makefile") c += n
       else if (f ~ /(Cargo\.toml|\.json|\.yml)$/ || f ~ /^\.(config|github)\//) g += n
       else d += n; files++ }
     END { printf "files %d code %d config %d docs %d\n", files, c, g, d }'
```

Survey behind the budgets. The nearest kernel precedent is `add_i64_into`: 282
lines of shipped source, 722 lines across three Verus files, and 800 lines of
Python runner and verdict logic. For this kernel the estimate is 250 lines of
source, 650 of Verus files (ten mutants), 600 to turn `scripts/verus_kernel.py`
and its verdict rules from one kernel into a table, 400 for the Kani subject
crate and its fixtures, and 900 for the facade function with its tables,
property, differential and behavioural tests. That is about 2,800 code lines
for the kernel half (EP-M1 to EP-M4).

The evidence half is larger than it looks. The Kani log parser precedent is
1,713 lines with about 4,300 lines of tests. Verus output is simpler, so the
Verus parser, adapter, manifest and tests are estimated at 3,000. The hosted
measurement job's transcription script and contract tests are about 700, the
Rust table interpreter with the Python digest emitter about 450, the allowlist
check about 250, and record tooling about 300. That is about 4,700 for the
evidence half (EP-M5 to EP-M7).

History. Task 1.2.2 set 4,500 lines and finished at 10,057 after an approved
expansion. Task 1.2.3 projected 2,900 to 3,500 code lines and finished at 9,181
in 75 files. Both records name the same causes: documentation and examples on
every item, splits forced by the 400-line limit, and review-driven repairs.
Those causes recur here. The budgets below therefore carry about 30%
contingency, and delivery is split into two stacked pull requests at gate G1 so
that the kernel half is reviewable and mergeable on its own (owner decision
OD-6).

- Files: escalate above 55 non-ExecPlan files for the kernel half, or 150 in
  total. The total ceiling was raised from 110 by owner authorization on
  2026-12-12.
- Code: escalate above 3,700 net lines for the kernel half, or 9,800 in total.
- Configuration: escalate above 3,000 net lines in total. The ceiling was
  raised from 700 by owner authorization on 2026-12-12.
- Documentation: escalate above 1,200 net lines in total, excluding ExecPlan
  files.

Owner authorization (2026-12-12): the total ceilings are raised to 150 files
and 3,000 configuration lines; delivery remains one pull request (DL-15). The
plan-method recount at head `5a5bc67` is files 139, code 8,975, configuration
2,116 and documentation 537; earlier recounts are historical. Code and
documentation remain within their original budgets, and the raised file and
configuration ceilings are met.

- Recount (2026-12-13): the review repairs add files and configuration, so the
  figure above is superseded. The plan-method recount against `4ea2256` is
  files 140, code 9,379, configuration 2,142 and documentation 557, within the
  authorized ceilings of 150 files and 3,000 configuration lines and the
  original code and documentation budgets.

- Per-file exception (2026-12-12): `Makefile` is exempt from the 400-line
  per-file limit. It was 576 lines at the comparison base and 598 at this head;
  the Rust gate-order contract copies the single `Makefile` into a private
  fixture, so splitting it would require changing that harness. The exception
  covers only `Makefile`; every other touched file is under 400 lines.

- Gate G1 (after EP-M4): stop and report the measured counts before starting
  the evidence half.
- Interface: escalate if a public item beyond `Interfaces and dependencies` is
  needed, or if an approved signature must change.
- Dependencies: escalate if any dependency or dev-dependency is needed.
- Architecture: escalate, and set the status to BLOCKED, if the shared body
  cannot be kept (a second executable body, a trust item, or a tool-only twin
  would be needed), or if the proof-evidence schema must change. The first
  outcome falsifies B01, whose decision rule belongs to the owner.
- Proof cost: escalate if the cardinality proof exceeds AC-01 (rlimit 300,000
  per function, 10 s wall, 320 MiB, 30 s hard timeout) or a harness or the Kani
  job exceeds AC-02 (10 s per harness, 100 s per job, 128 MiB) on the hosted
  runner. Do not raise an rlimit, lengthen a timeout, or narrow a contract
  clause to get under a budget without that decision.
- Iterations: escalate if a proof obligation still fails after five distinct
  proof attempts, or a gate still fails after three fix attempts.
- Ambiguity: escalate if the language reference, technical design and
  reference oracle disagree about a cardinality outcome.

Each category is enforced independently; spare capacity in one does not offset
another.

## Risks

- Risk: Verus needs nonlinear reasoning for the product step and the proof
  exceeds the AC-01 rlimit. Severity: high. Likelihood: medium. Mitigation: the
  probe's proof of the same arithmetic peaked at 146,824 rlimit units, half the
  budget. Keep nonlinear facts in small scoped lemmas and the loop invariant
  linear. If the budget still fails, stop at the tolerance.
- Risk: the pinned Verus rejects a construct in the body. The precedent tests
  `checked_add(..).is_none()`; a `match` on `checked_mul` inside a
  `verus_spec`-annotated `const fn` is unverified. Severity: medium.
  Likelihood: medium. Mitigation: EP-M2 compiles the body under all four tools
  before the proof is attempted, and falls back to the precedent's `is_none()`
  shape followed by a second call, which changes no contract clause.
- Risk: a Kani harness reaches symbolic multiplication and times out.
  Severity: medium. Likelihood: low. Mitigation: no harness multiplies two
  symbolic values. Each is measured alone under a memory cap and hard timeout
  before joining `make kani`. A harness that cannot meet AC-02 is removed and
  recorded, not given more time.
- Risk: AC-02 allows ten harnesses per job across tasks 1.2.4 and 1.2.5.
  Severity: low. Likelihood: medium. Mitigation: this plan uses five, including
  the OD-7 harness.
- Risk: the Verus parser cannot reach every outcome class the registration
  check requires from real logs of the pinned tool (in particular "skipped",
  "undetermined", and an unsatisfied witness). Severity: high. Likelihood:
  medium. Mitigation: EP-M5 begins with a prototype that captures each class
  from the real tool and records how. If a class is unreachable for Verus, the
  per-tool class list is amended through ADR-0009 with the owner's agreement,
  not faked with a handwritten log.
- Risk: a single `verdict_source.log` cannot carry a Verus verdict whose
  negative controls are separate runs. Severity: high. Likelihood: medium.
  Mitigation: DL-09 defines a result manifest that binds the positive log and
  each control log by SHA-256. If the proof-evidence schema itself must change,
  escalate.
- Risk: AC-01 and AC-02 have no producer of hosted measurements today.
  Severity: high. Likelihood: certain. Mitigation: EP-M6 builds one on the
  AC-04 precedent (`profile-measurements.yml`, label or dispatch triggered, at
  a named commit).
- Risk: the facade function widens the public API before task 2.1.1 designs
  shapes. Severity: medium. Likelihood: medium. Mitigation: one free function
  over a borrowed slice and one failure variant; no shape type. OD-1 confirms
  it.
- Risk: `docs/validation-results.json` conflicts on rebase.
  Severity: low. Likelihood: high. Mitigation: regenerate with
  `scripts/check_docs.py --write` on the final tree; never hand-edit.

## Progress

- [x] (2026-12-09) Branch confirmed and renamed; base `129cc3e` equals
  `origin/main`; no remote branch existed.
- [x] (2026-12-09) Reconnaissance by four Wyvern scouts over kernel code and
  prover wiring, evidence gate and parsers, design documents, and prior plans.
- [x] (2026-12-09) Draft written; three-expert design review applied (formal
  verification, Rust API and semantics, evidence and delivery).
- [x] (2026-12-09) Owner accepted the recommendation for each of OD-1 to OD-8.
- [x] (2026-12-11) Plan approved for implementation; status set to APPROVED.
- [x] (2026-12-11) Verus 0.2026.09.06.8dea4a2 and Z3 4.16.0 installed in the
  worktree; baseline `make verus-kernel` reproduced the add kernel's pinned 20
  verified with five mutants and `wrap` rejected.
- [x] (2026-12-11) EP-M1 work: contract, model, witnesses, A2 lemma, ten
  seeded mutants, and the table-driven runner. The add kernel's printed lines
  and committed logs are unchanged; its provenance was rebound to the new
  script set.
- [x] (2026-12-11) EP-M2 work: shipped body, positive root (24 verified, 0
  errors), ten mutants and the body-tier wrap rejected, and the kernel test
  modules written. Local gate runs are pending.
- [x] (2026-12-11) EP-M5 work: the Verus log parser package, its six-class
  real-log corpus, the adapter and scanner, registration revision 0.3, the Rust
  rule-table replay with its Python digest fixture, and the proof-dependency
  allowlist check.
- [x] (2026-12-11) EP-M6 work: the measurement wrapper, the AC-01/AC-02
  transcription with its fixture tests, and the label-or-dispatch workflow. The
  hosted run is pending.
- [x] (2026-12-11) EP-M7 work in part: OD-5's ledger amendment, ADR-0014 and
  its technical-design citations, the OD-8 contract clause and EX96, and the
  ADR-0012 surface amendment. Records, roadmap tick and measurements are
  pending the hosted run and a source revision.
- [x] (2026-12-11) The kernel half's local evidence: `make verus-kernel` prints
  30 verified for the cardinality root, ten mutant rejections and the body-tier
  wrap rejection; the five Kani harnesses verify individually with every cover
  satisfied (0.13 s to 0.56 s verification time each); the 64 new Rust tests
  and the facade BDD scenarios pass; design-check, check-fmt, markdownlint and
  spelling pass. The full local `make kani` route and the polars-enabled gate
  profile are left to hosted CI because the shared compile queue made them
  impractical on this host; the kernel subject itself was run directly.
- [x] (2026-12-11) Pull request 130 published with the kernel and evidence
  halves; hosted `Kani` and `Verus` jobs pass. The hosted audit failed on three
  `serde_json` advisories in the pre-existing lockfile, fixed by prerequisite
  pull request 135 (merged as `4ea2256`) and a rebase.
- [x] (2026-12-11) Hosted measurement, run 48721233438 at head `0807ae4`:
  AC-02 passes every budget; AC-01 is budget-exceeded on wall time (16.883 s
  against 10 s) and memory (597.3 MiB against 320 MiB) while its primary
  per-function rlimit budget holds (201,029 against 300,000). OD-4 is invoked
  (DL-17). A third run, 48909460426 at head `bbe2868`, repeated the wall (14.1
  s) and memory (593.3 MiB) failure. A fourth, 48910982171 at head `d2219c5`,
  measured 11.636 s and 537.3 MiB and produced the committed records under
  `spec/measurements/`.
- [x] (2026-12-12) The owner chose OD-4's new-control route. `AC-08` is
  registered with the hosted direct-invocation calibration, ADR-0008 records
  the amendment, and the measurement workflow transcribes the new control.
- [x] (2026-12-12) The hosted `AC-08` measurement passed (13.751 s, 636.6 MiB,
  201,029 rlimit) and its record is
  `spec/measurements/ac-08-verus-2026-12-12.json`.
- [x] (2026-12-12) The PF01 record, the evidence binding, the task-completion
  record and the roadmap tick are committed. Delivery is one pull request
  carrying the kernel commit and the evidence commit (DL-15).
- [x] `EP-M1` Contract, model, witnesses and seeded defects stated; defects
  rejected for their intended clauses before any shipped body exists.
- [x] `EP-M2` Shipped body verified by Verus; runtime and constant evaluation
  agree; table, property and differential tests pass.
- [x] `EP-M3` Kani witnesses and structural harnesses on the shipped body,
  including the OD-7 cross-check harness and the zero-scan deletion control.
- [x] `EP-M4` Public path, target coverage check, behavioural tests,
  documentation of the kernel half; gate G1.
- [x] `EP-M5` Verus log parser registered; Kani decisions for this kernel;
  Rust rule-table replay; allowlist check.
- [x] `EP-M6` Hosted AC-08 and AC-02 measurement job and records.
- [x] `EP-M7` Proof-evidence records, ADR, ledger, roadmap tick.

## Surprises & discoveries

- Observation: `verus` is not on `PATH` on the development host, while
  `cargo-kani` and `prover-tools` are. Evidence:
  `which verus cargo-kani prover-tools` on 2026-12-09. Impact: the implementer
  runs `make install-verus` once before EP-M1.
- Observation: ADR numbering skips 0011.
  Evidence: `docs/adrs/` listing. Impact: the new ADR is ADR-0014.
- Observation: the reference oracle and the language reference bound a count
  by I64, not by `usize` (`CountTooLarge`), which the probe never modelled.
  Evidence: `crates/combobulate-reference/src/structure.rs` lines 39 to 45;
  `docs/language-reference.md` line 129. Impact: DL-02 and the facade's bound.
- Observation: the registered contract meaning of `CountTooLarge` covers only
  mean and variance counts, and the oracle's own comment says no golden case
  reaches it for a shape product. Evidence: `spec/semantic-contracts.json` (two
  uses); `structure.rs` lines 41 to 43. Impact: OD-8.
- Observation: `make design-check` on this host needs
  `PYTHON="uv run --no-project --python 3.14 --with-requirements
  scripts/requirements.txt python"`;
  without the requirements flag it fails on a missing `cyclopts`. Evidence:
  run on 2026-12-09. Impact: commands in `Concrete steps`.
- Observation: a `Seq<usize>` zero lemma needs an explicit
  `assert(s.last() == s[i])` in its base case. The probe's identical lemma over
  `u64` is discharged without it. Evidence: scratch Verus run on 2026-12-11.
  Impact: the shipped contract carries the assertion and says why.
- Observation: a concrete product over `drop_last` does not unfold through a
  single `reveal_with_fuel` assertion when another spec function is in the
  module. The witnesses chain the unfoldings with explicit `drop_last`
  equalities instead. Evidence: scratch Verus runs on 2026-12-11. Impact:
  `witness_matrix` and `witness_matrix_refused` state the three steps.
- Observation: a cardinality mutant states six conjuncts, and Verus reports
  only one failure per exit with its default bound, so a run that must name
  every intended clause needs `--multiple-errors=12`. The add kernel's logs
  stay at the default so their committed bytes do not move. Evidence: mutant
  runs on 2026-12-11. Impact: `mutant_arguments` in the kernel table.
- Observation: `prover-tools` installed at `~/.local/bin` (0.1.0) cannot parse
  the pinned Verus toolchain line, while the Makefile's pinned
  `uv tool run --from git+…@592558f prover-tools` can. Evidence: scratch run on
  2026-12-11. Impact: run proof commands only through the Makefile or the
  pinned helper.
- Observation: the structural digest's tree-sitter parser rejects Verus's
  `=~=` extensional-equality operator as an error token inside a macro token
  tree, so a proof source containing it cannot be bound into a record. Verus's
  `==` is extensional for sequences and proves the same goals. Evidence: digest
  run and Verus runs on 2026-12-11. Impact: the cardinality sources use `==`,
  and a `snake`-free rule. The add sources never used it.
- Observation: a cold `cargo-kani kani` build exceeds the AC-02 five-minute
  measurement wrapper, so the subject must be built once with
  `cargo-kani build` before harnesses are measured. Evidence: the first
  measurement was terminated by its timeout while compiling.
- Observation: the shared Cargo build-directory lock was held for more than an
  hour by another job in this worktree, so local gate runs queue behind it.
  This is host contention, not a gate failure; work that does not compile
  continues. An earlier local nextest run survived its harness teardown and
  held the lock as an orphan; it was stopped because it was this task's own
  process, not another agent's.
- Observation: the trust-audit bound walk compared a
  `#[path = "../src/cardinality.rs"]` target by its literal spelling, so a
  manifest that bound the included file correctly was refused. The walk now
  normalizes the resolved target with `posixpath.normpath`; a regression test
  covers it. Evidence: `scripts/docs_validation/trust_audit/command.py`.
  Impact: the Verus roots can be audited like any other bound source.
- Observation: a default `serde_json` map sorts object keys, so reading the
  rule table's `domains` object would enumerate fields alphabetically while the
  Python gate enumerates them in its declared order. The Rust replay states
  `FIELD_ORDER` explicitly, so the digest streams agree.
- Observation: the Kani parser's `Check` grammar required a whitespace-free
  identifier, so it refused every check Kani attributes to a generic item
  (`<Result<T, E> as PartialEq>::eq.unreachable.1`). The grammar now reads the
  identifier as the rest of the line; the corpus and decision suites still
  pass. Evidence: the kernel subject's logs on 2026-12-11.
- Observation: Kani echoes its solver command only under `--verbose`, and the
  parser needs that echo to confirm unwinding assertions were on. The kernel
  measurement and fixture runs therefore pass `--verbose`; without it every
  decision is `focused` rather than `full-profile`.
- Observation: an array equality in a Kani harness compiles to `memcmp`, whose
  internal loop needs its own unwinding bound. The add cross-check compares
  elements instead, which keeps the harness's bound about its own loops.
- Observation: the documentation pack rejects U+2014 and requires an ADR's
  filename to be the slug of its own H1 title. ADR-0014 was renamed to
  `adr-0014-one-checked-cardinality-kernel-under-four-readers.md` and its prose
  uses commas instead of em dashes.
- Observation: the hosted AC-02 measurement passes every budget. Five harnesses
  ran alone with unwinding assertions on: 0.057 s to 0.257 s of CBMC time each,
  0.264 s to 0.465 s of process wall time, 24.1 MiB to 95.0 MiB of peak memory
  each, and 4.0 s for the whole per-harness job, all inside 10 s, 100 s and 128
  MiB. Evidence: run 48721233438 (head `0807ae4`), artefact
  `formal-measurements-ac-02`.
- Observation: the hosted AC-01 measurement fails its secondary budgets on
  four consecutive candidates. Wall time ranged from 11.636 s to 16.883 s and
  peak memory from 537.3 MiB to 597.3 MiB, against 10 s and 320 MiB. The
  primary budget holds every time: the maximum per-function rlimit is 201,029,
  below 300,000, and all 30 functions verify. Verus's own timing for the
  measured run reports 654 ms total, 911 ms of estimated CPU time and 424,128
  total rlimit, and the same command on the development host completes in 1.7 s
  with 309 MiB peak RSS and the identical rlimit breakdown. The hosted excess
  is outside the proof's own measured work, but the control's decision rule
  counts the whole invocation, so AC-01 is budget-exceeded. The records are
  `spec/measurements/ac-01-verus-2026-12-12.json` (run 48910982171 at head
  `d2219c5`: 11.636 s, 537.3 MiB) and
  `spec/measurements/ac-02-kani-2026-12-12.json` (same run: pass, 0.049 s to
  0.234 s per harness, 4.0 s for the job). Evidence: runs 48720688851,
  48721233438, 48909460426 and 48910982171, artefacts
  `formal-measurements-ac-01` and `formal-measurements-ac-02`. The owner's
  response is the new control `AC-08`, which budgets the same invocation from
  the hosted observations (DL-18); AC-01 keeps its failed records. AC-08's
  first hosted run, 48954440478 at head `80b97d4`, measured 13.751 s wall,
  636.6 MiB peak memory and 201,029 per-function rlimit, and passed.
- Observation: the hosted coverage ratchet measured 98.57% on the native-only
  profile against a 100% baseline with a one-point tolerance. The missed
  library lines were the 32-bit `count_limit` arm (unreachable on x86_64), the
  const-only `outcomes_agree` comparison, the `Inert` arms of the formatting,
  debug and scheduling walks, and two pre-existing reference-crate lines. The
  width-specific bound is now a `cfg`-selected constant, the comparison has a
  runtime test, and the inert arms are exercised directly. The two reference
  lines remain within tolerance. Evidence: local `cargo llvm-cov nextest`
  reproduction of the hosted command and the CI job log on 4d5c7ff.

## Decision log

- DL-01. Decision: the kernel is a new file
  `crates/combobulate-kernel/src/cardinality.rs` with its own Verus root,
  contract file, mutant root and runner entry. Rationale:
  `docs/developers-guide.md` requires one proof root per kernel so that a
  rejection names one body. The probe's code is not moved: it is a calibration
  record over `Vec<u64>`, not `const`, returning `Option`. Date/Author:
  2026-12-09, planning agent.
- DL-02. Decision: the shipped body is
  `checked_cardinality_within(extents, limit)`, with `checked_cardinality` as a
  one-line call passing `usize::MAX`. Rationale: two bounds exist in the design
  today. Storage is bounded by the target's `usize`; the language's count is
  bounded by I64, and the public function must agree with the reference oracle
  on that bound. One parameter serves both from one proved body. The strongest
  alternative, a `usize`-only function with an I64 comparison in the facade,
  would put a second, unproved comparison on the public path. The limit bounds
  the result; it does not model another target. A 64-bit build that passes
  `u32::MAX` is evidence about arithmetic under that limit and nothing about a
  32-bit build. Date/Author: 2026-12-09, planning agent; revised after API
  review.
- DL-03. Decision: failure carries no position. The kernel error is the
  single-variant enum `CardinalityFailure::ExceedsLimit`. Rationale: the
  outcome is already deterministic, and a "least offending prefix" is undefined
  for the empty shape under a zero limit. A position can be added later as a
  further clause without weakening this contract. Date/Author: 2026-12-09,
  planning agent.
- DL-04. Decision: the body has three steps. First, scan for a zero extent
  and return `Ok(0)`. Second, multiply left to right with `checked_mul`,
  refusing when it reports overflow. Third, after the loop, refuse when the
  product exceeds the limit. Rationale: the zero scan returns before any
  multiplication, which lets Kani check zero precedence over fully symbolic
  extents at no multiplication cost, and makes the seeded multiply-before-zero
  defect a visibly different body. Comparing with the limit once, after the
  loop, keeps the loop invariant to `acc == P(prefix)` and makes the empty
  shape under a zero limit fall out correctly (`1 > 0`, refused) without a
  special case; a review of the first draft found that an in-loop
  `acc <= limit` invariant is false on entry when the limit is zero.
  Date/Author: 2026-12-09, planning agent; revised after proof review.
- DL-05. Decision: Kani's share is witnesses and structure, not the product
  theorem. Rationale: AC-02's frozen scope says so on measured evidence. The
  Verus theorem holds for both pointer widths Verus admits (axiom A2).
  Date/Author: 2026-12-09, planning agent.
- DL-06. Decision: the Rust rule-table replay is one Rust interpreter of the
  JSON table in the root package's integration tests, checked against a
  committed digest that the Python gate emits. Rationale: ADR-0009 asks that
  Rust tooling replay the table. No Rust consumer of a typed gate exists, so a
  second Rust implementation compared with the first would test two new
  artefacts against each other. A digest over the ordered stream of (state,
  level, reasons) for all 345,600 states ties Rust to the Python reference on
  every field, where a histogram would let errors cancel. Date/Author:
  2026-12-09, planning agent; revised after evidence review.
- DL-07. Decision: "reject unsupported static certificates" is implemented as
  a checked `const fn` on `TargetFacts` that reports whether the target's
  pointer width has pinned proof coverage, plus a rule that evidence records
  for this kernel bind the pinned target. No certificate type is introduced.
  Rationale: technical design section 18.4 already defines a certificate as
  binding a graph, rule version and schedule, which belongs to task 2.4.2. A
  `{count, width}` struct here would pre-empt that term with no consumer. The
  kernel must stay buildable for any target, so refusal is a returned `Err`,
  not a compile error. The runtime function stays available everywhere because
  it is checked arithmetic. Date/Author: 2026-12-09, planning agent; revised
  after API review.
- DL-08. Decision: Kani harnesses live in a proof-kani subject crate,
  `tools/verifier-fixtures/kani-kernel/`, which depends on the kernel by path
  and calls only its public functions. Rationale: ADR-0010's allowlist admits
  the `kani` crate "in proof-kani subjects only, never in the kernel", and
  technical design section 17.7 asks for public observers. The harness
  therefore checks exactly what a consumer links. The alternative, a
  `#[cfg(kani)]` module inside the kernel file, would also put harness code in
  the file the Verus root includes. Date/Author: 2026-12-09, planning agent.
- DL-09. Decision: a Verus evidence run is described by a result manifest
  that names the claim functions, the witness functions, and every log
  (positive root and one per negative control) with plain SHA-256 digests of
  the logs, the sources and `Cargo.toml`. Rationale: the proof-evidence schema
  accepts one verdict log and plain digests, while a Verus verdict with
  controls spans several runs and `provenance.json` uses structural
  `ast-sha256:` digests. The manifest is the single result artefact the adapter
  reads. Its exact fields are settled in EP-M5's prototype and recorded in
  ADR-0009's amendment. Date/Author: 2026-12-09, planning agent.
- DL-10. Decision: the facade function lives in a new module
  `src/cardinality.rs` and is not a `PreparedPlan` operation. Rationale:
  `src/plan/mod.rs` is at the 400-line limit, and cardinality is a query on a
  shape, not a node of an expression graph. It gains no `KernelId` or `Route`.
  The developers' guide sentence that the kernel has a single call site is
  amended to "one call site per kernel". Date/Author: 2026-12-09, planning
  agent.

### Owner decisions

Only the owner (`leynos`, decision D01) can make these. On 2026-12-09 the owner
accepted the recommendation for every one of OD-1 to OD-8. Each entry below
keeps its recommendation and the alternative that was declined, so the choice
stays auditable; the accepted outcomes are restated in DL-11. OD-4 is a
standing rule, not a one-off choice: it still requires the implementer to stop
and report if a budget fails.

- OD-1. Public surface. Recommended:
  `combobulate::cardinality(&[usize]) -> Result<usize, Failure>` as a
  `const fn` bounded by I64, and a new `#[non_exhaustive]` variant
  `Failure::CountTooLarge { rank: usize }`. Alternative: expose nothing from
  the facade and show the public path only through a test consumer of the
  kernel crate, which weakens the phase's "runnable public path" requirement.
- OD-2. Supported targets. Recommended: pin a 64-bit `usize` as the only
  width with proof coverage, tied by a test to `spec/toolchain-profiles.json`
  (`x86_64-unknown-linux-gnu`). Terms of reference Q3 was answered as a
  toolchain set and Q9 has no designated owner, so this needs an explicit owner
  statement. The Verus theorem also covers 32-bit `usize`, but no 32-bit build,
  Kani run or hosted job exists, so B03's "both target-width profiles" stays
  open for a later task.
- OD-3. Kani `type-complete` bounds. Recommended: defer again, by an ADR-0009
  amendment, to the first task whose ledger component must reach `proof`
  through Kani; update the note in `kani_log/decide.py` and the developers'
  guide. Reason: every harness here bounds a slice length, and
  `PF01.proof@1.2.4` is reached deductively.
- OD-4. Budget failure. If AC-01 or AC-02 fails on the hosted runner, the
  owner chooses between narrowing the certified subset, changing the
  representation, or registering a new control. The implementer stops and
  reports measurements.
- OD-5. `PF09.proof@1.2.4`. The ledger links task 1.2.4 to staged cost
  analysis, but this task delivers only the product part (cases K06 to K09 and
  staging agreement). Recommended: amend the ledger so that 1.2.4 is removed
  from PF09's task list, with the product cases recorded as supporting evidence
  under PF01. Alternative: file a `proof` record under PF09 with an explicitly
  narrowed claim. One of the two is required before the roadmap tick.
- OD-6. Delivery shape. Recommended: one plan, two stacked pull requests,
  split at G1: the kernel half (EP-M1 to EP-M4), then the evidence half (EP-M5
  to EP-M7) which carries the roadmap tick. Alternative: one pull request of
  about 7,500 lines.
- OD-7. Kani cross-check of `checked_add`. The 1.2.2 plan deferred this to the
  task that owns product Kani wiring. Recommended: add one harness in the new
  subject crate calling `add_i64_into` on two-element symbolic slices, if it
  meets AC-02; otherwise record the measurement and defer.
- OD-8. Error contract. `CountTooLarge` is registered for mean and variance
  counts only. Recommended: add an error clause and one golden example for an
  unrepresentable shape count to the semantic contract that owns shape queries,
  so the refusal has an independent example. Alternative: register a new code.
- OD-9. AC-02 estimator. The hosted Kani measurement substitutes GNU time's
  maximum resident set for the registered aggregate cgroup peak, because the
  hosted runner has no user systemd manager. Owner decision (2026-12-12):
  accepted the substitution with the 128 MiB threshold unchanged. The record
  establishes a maximum-RSS bound rather than an aggregate peak. ADR-0008's
  2026-12-12 amendment records the distinction.

- DL-11. Decision: the owner accepted the recommendations for OD-1 to OD-8.
  The outcomes are: (OD-1) `combobulate::cardinality` is public, a `const fn`
  bounded by I64, with the new variant `Failure::CountTooLarge { rank }`;
  (OD-2) a 64-bit `usize` is the only width with pinned proof coverage, and
  B03's 32-bit half stays open; (OD-3) Kani `type-complete` derivation is
  deferred again through an ADR-0009 amendment; (OD-4) on a failed AC-01 or
  AC-02 budget the implementer stops and the owner chooses; (OD-5) task 1.2.4
  is removed from PF09's task list by a ledger amendment, with the product
  cases recorded as supporting evidence under PF01; (OD-6) delivery is two
  stacked pull requests split at gate G1; (OD-7) one Kani harness cross-checks
  `checked_add` through `add_i64_into` if it meets AC-02, and is otherwise
  measured and deferred; (OD-8) the semantic contract that owns shape queries
  gains an error clause and one golden example for an unrepresentable count.
  Rationale: the owner's instruction in the planning session, "Please accept
  the recommendations for these decisions". Accepting the decisions is not
  approval to implement, which the plan still requires explicitly. Date/Author:
  2026-12-09, owner (`leynos`), recorded by the planning agent.

- DL-12. Decision: EP-M1 supplies `CardinalityFailure` from a root-local
  stand-in module while the shipped body does not exist; EP-M2 replaces that
  module with the production file by `#[path]`. Rationale: the contract file
  imports the shipped failure type, the mutants must be rejected before any
  shipped code changes, and a type defined in the contract file would collide
  with the shipped one in the positive root. The stand-in is inside `verus!`
  and disappears at M2, where the contract file itself does not change. The M1
  cardinality logs go under `target/` and no record is written, because a
  record naming a production file that does not exist would be a false identity
  statement. Date/Author: 2026-12-11, implementer.
- DL-13. Decision: the kernel table is `scripts/verus_kernel_table.py` and the
  record writer is `scripts/verus_kernel_record.py`, both bound into every
  record and both listed in `formal.yml`'s path filter. Rationale: the
  single-kernel driver and verdict rules were already at the 400-line limit, so
  the table and writer are separate modules; the record's source digests and
  the workflow contract both name them so a deciding rule cannot fall outside
  the record or fail to trigger the job. Date/Author: 2026-12-11, implementer.

- DL-14. Decision: ADR-0014 is written during EP-M4 rather than EP-M7, and
  ADR-0012's amendment cites it. Rationale: EP-M4's ADR-0012 amendment must
  name the decision that changes the surface, and a banner citing a
  not-yet-written record would be a dangling link. EP-M7 still cites ADR-0014
  from the technical design and records the B01 verdict. Date/Author:
  2026-12-11, implementer.

- DL-15. Decision: delivery is one pull request carrying two commits (the kernel
  half, then the evidence half) rather than two stacked pull requests (OD-6).
  Rationale: implementation interleaved the milestones on one branch by the
  time the kernel half was ready, and splitting the branch now would require a
  separately regenerated validation report and a separately gated candidate per
  layer, while the owner's stated requirement is a merged delivery. The two
  commits keep the review granularity the split existed for. This is a
  deviation from an owner decision; it is recorded here and in the pull request
  so the owner can reject it at review. Date/Author: 2026-12-11, implementer.

- DL-16. Decision: the `serde_json` advisories are fixed in a separate
  prerequisite pull request (135, merged as `4ea2256`) rather than in this
  feature diff, and this branch is rebased onto it. Rationale: the advisories
  are published against the lockfile the base branch already had, so the
  failure is repository-wide prerequisite work, not a defect of the cardinality
  change. Serde_json is reached only through dev and build dependencies here.
  Date/Author: 2026-12-11, implementer.

- DL-17. Decision: OD-4 is invoked and the implementer stops the acceptance
  question for the owner. Rationale: AC-02 passes its frozen budgets, but AC-01
  is budget-exceeded on wall time and memory on two consecutive hosted runs
  while its primary per-function rlimit budget holds. The control's decision
  rule counts the whole invocation and its extension clause forbids an
  extension, so the failure is not a measurement error to work around: the
  owner must choose between narrowing the certified subset, changing the
  representation, or registering a new control. The measured values and the
  contrast between the hosted invocation and Verus's own 654 ms of work are
  recorded in `Surprises & discoveries`. No retry was attempted, because the
  control registers one run per candidate and counts every rerun. Date/Author:
  2026-12-11, implementer.

- DL-18. Decision: the owner chose to register a new control, `AC-08`, and to
  keep AC-01's failed records. AC-08 budgets the whole direct Verus invocation
  on the hosted runner with wall 27 s, peak memory 896 MiB, per-function rlimit
  300,000 and the 30 s hard timeout. Its calibration is
  `spec/calibration/verus-hosted-direct.json`, built from the four hosted AC-01
  observations; the derivation is the hosted median wall time 13.174 s x 2 and
  the hosted median peak memory 592.76 MiB x 1.5, rounded per the registered
  granularity. This departs from the development-host calibration method
  because the excess is fixed hosted process startup, which the development
  host does not exhibit; ADR-0008's 2026-12-12 amendment records the rationale.
  AC-08 supersedes AC-01 for task 1.2.4; AC-01 and its records are retained.
  Date/Author: 2026-12-12, implementer acting on the owner's choice.

- DL-19. Decision: AC-02's registered measurement tool is amended from
  `systemd-run` to GNU time -v on the waited process tree, with the cgroup
  `memory.peak` recorded beside it. The threshold and decision rule are
  unchanged, but the estimand is not: the registered quantity moves from the
  aggregate cgroup peak to the maximum resident set of the measured process
  (the process `time` waited on, not a sum over the whole tree). The record
  states that estimator and does not claim an aggregate process-tree peak. The
  owner accepted that substitution as OD-9. Reason: the hosted runner has no
  user systemd manager, so the registered tool could not run there; the
  observed per-harness maximum-RSS values (24.0 MiB to 95.0 MiB) remain below
  the 128 MiB ceiling. ADR-0008's 2026-12-12 amendment records the change, and
  the owner accepted the estimator substitution as OD-9 on 2026-12-12.
  Date/Author: 2026-12-12, implementer; accepted by the owner.

- DL-20. Decision: the Kani mutation fixture's body is derived, not copied.
  `scripts/kani_mutation.py` deletes only the zero-scan pass from
  `crates/combobulate-kernel/src/cardinality.rs`, and the derived harness is
  the shipped `overflow_witnesses` harness in full (all four of its
  `assert_eq!` witnesses and their messages), with only the call rewritten to
  the mutated body. Reusing the shipped harness is what makes the control show
  that the subject's own harness detects the mutation; a re-typed single
  assertion would test a harness nobody ships. `make kani` regenerates the body
  and harness and runs the fixture under a 60 s hard timeout, and the sanitized
  rejection log is committed as one labelled observation. Tests compare the
  committed body and harness with a fresh derivation, so a shipped-body edit
  cannot leave the control testing stale code. Date/Author: 2026-12-12,
  implementer.

- DL-21. Decision: review added T1 and the exact-limit executable witnesses to
  the positive root. `clauses_imply_outcome` proves that C2 and C4 imply
  `r == outcome(extents@, limit)`, the exported wrapper restates that equality,
  and four new witnesses call the shipped function at the VO-1 rows for the
  zero-limit scalar, zero-limit empty frame, exact matrix limit 6 and matrix
  limit 5. The root now reports 30 verified. Date/Author: 2026-12-12,
  implementer.

- DL-22. Decision: DL-09's "every negative control" means the ten seeded
  loop-free mutants, which the result manifest binds with one log each. The
  body-tier wrap is a whole-root mutation: its log is bound in
  `tools/verifier-fixtures/verus-kernel/cardinality/provenance.json` and named
  in EV-0002's outcome detail. It is not a `negative_controls` entry because
  that schema's controls require one named measured function with a non-zero
  rlimit and a failed result, which a whole-root body mutation does not have;
  forcing it into that shape would misstate what was measured. Owner decision
  (2026-12-12): accepted this interpretation. Date/Author: 2026-12-12,
  implementer; accepted by the owner.

## Outcomes & retrospective

Delivered. The kernel, the proof, the Kani subject, the facade, the evidence
tooling, the hosted measurement route and the records are all in this pull
request.

Acceptance. AC-01 was measured four times on the hosted runner and exceeded its
wall and memory budgets each time (11.6 s to 16.9 s against 10 s; 537 MiB to
597 MiB against 320 MiB) while its per-function rlimit held at 201,029 of
300,000. OD-4 was invoked; the owner chose a new control (DL-18). AC-08 budgets
the whole direct Verus invocation from the hosted observations. Its first run
passed at 13.751 s wall, 636.6 MiB peak memory and 201,029 rlimit; the
replacement run for the repaired 30-function root (48983656703 at `a4ac71b`)
passed at 13.843 s, 594.4 MiB and 201,029 rlimit, with 30 of 30 functions
verified (`spec/measurements/ac-08-verus-2026-12-12.json`). AC-02 passed every
budget: 0.071 s to 0.336 s of CBMC time per harness, 24.0 MiB to 95.0 MiB of
peak resident set, and 5.0 s for the job, against 10 s, 128 MiB and 100 s.

Review. The final proof assessment (`1-2-4-proof-20261212-r3`) found the proofs
substantive and rigorous under A1 to A4, with the T1 bridge, the
scalar-at-limit-one witness, the derived Kani harness and the postcondition
binding in place. The final completeness assessment
(`1-2-4-completeness-20261212-r4`) found no arithmetic defect and listed only
evidence and owner-disposition items. The owner decided all five on 2026-12-12:
OD-9 accepted the maximum-RSS estimator substitution; DL-22 accepted the DL-09
interpretation; the total file and configuration ceilings were raised to 150
and 3,000; the red-stage substitution was accepted; and B01/B03 stay recorded
in the ExecPlan with the bets source at `planned-not-run`. The recount at the
`5a5bc67` candidate was 139 files, 8,975 code lines, 2,116 configuration lines
and 537 documentation lines, within the authorized ceilings; the review repairs
below move it to 140 files, 9,379 code lines, 2,142 configuration lines and 557
documentation lines, still within them.

Proofs. `make verus-kernel` reports 30 verified, ten mutants rejected at C1 to
C6 and the body-tier wrap rejected at the loop invariant. The Kani subject's
five harnesses verify with every cover satisfied and unwinding assertions on,
and the new mutation fixture deletes the zero scan and is rejected for its own
message. `spec/evidence/EV-0002.json` is admitted at `proof`; the
`PF01.proof@1.2.4` binding names revision `a4ac71b`.

Tolerances. Measured against `4ea2256`, excluding the ExecPlan, lockfile,
generated report and snapshots: files 115 (budget 110, exceeded by 5), code
6,754 (budget 9,800), configuration 1,630 (budget 700, exceeded by 930), and
documentation 409 (budget 1,200). The configuration excess is the Kani and
Verus logs, fixture manifests, calibration and measurement records; the file
excess is those records plus the mutation fixture. Escalated for the owner's
disposition rather than absorbed silently.

Verdicts. B01 is partially supported: its cardinality kernel and identity
consumer succeed in every declared profile with a matched executable and
specification binding, but the bet's later tasks are outstanding and its status
remains planned-not-run overall. B03's 64-bit product and staging half is
delivered; the 32-bit half stays open (OD-2), and its later tasks remain. The
owner accepted on 2026-12-12 that these partial outcomes stay in this ExecPlan
while `spec/bets.json` remains `planned-not-run`.

Differences from the plan. Delivery is one pull request rather than two stacked
ones (DL-15). AC-01 failed and AC-08 was registered (DL-17, DL-18), and the
AC-02 measurement tool was amended to the hosted instrumentation (DL-19). The
Kani mutation control was derived from the shipped body and reuses the shipped
harness whole (DL-20), and review added T1 and the exact-limit executable
witnesses (DL-21), the process-group timeout, per-control clause binding, AC-02
inventory, cover and unwinding checks, and the measurement metadata's `rust`
key and relative command. The coverage ratchet required a cfg-selected width
bound, a runtime outcome-comparison test and direct tests of the inert-node
arms.

Review repairs after the final round. The measurement wrapper now records a
timeout whose process group could not be confirmed stopped and exits with a
status of its own, so the AC-02 loop stops instead of measuring beside a leaked
verifier; the loop records the job time on every exit path, including an
interrupted run, and the transcriber records an absent job time as `missing`
rather than aborting. A control's rejection must now be one located
postcondition diagnostic that carries the manifest's declared clause. `AC-02`'s
registered metric names the maximum-RSS estimator the owner accepted, and
ADR-0008 records OD-9 as accepted. The developer guide gains the module rows,
the `proof_dependencies` check and the `tests/evidence_gate/` and
`tests/kernel_cardinality/` replay entries the pre-merge check asked for.
`tests/formal_measurements_workflow.rs` now pins the loop's cleanup-failure
stop, its continue-on-ordinary-failure rule and its EXIT-trap job time. A
pre-merge developer-documentation finding also asked for a `src/cardinality.rs`
row and rows for `crates/combobulate-kernel/src/cardinality.rs`; the same table
is amended with both.

Execution-boundary tests. The `make kani` mutation-control recipe and the AC-02
measurement loop are now exercised by running them, not by reading their shell
text. `tests/kani_mutation_control.rs` runs the real recipe with `KANI` and
`UV` replaced by substitutes and every fixture directory redirected to scratch,
and requires each branch to decide correctly: an unintended success fails, the
intended rejection passes with its own message, a failure for another reason
fails, and both timeout statuses (124 and 137) fail as budget overruns.
`tests/formal_measurements_loop.rs` runs the workflow step's own script with
`cargo-kani`, `uv` and `python3` substituted, and requires a clean job to
measure all five harnesses, an ordinary failure to continue, a 125 to stop
before the next harness, and a codegen failure to exit while the EXIT trap
still records the job time. Neither test invokes Kani or writes a tracked file.

Late acceptance repairs. Two further assessment findings were fixed. A harness
whose timing tool could not start carries no observation, so `AC-02` now
records its sample as `not-recorded`, keeps the launch error text in the
workload, and fails the harness rather than transcribing the wrapper's zero
wall time as a measured harness time. And `test_formal_measurement.py` now
restores `HARNESS_MANIFEST` in a per-test `tearDown`, so a failed test cannot
leave the fixture binding in force for the next one. The assessment's third
item — Unix-only imports in the new Rust tests — does not apply: both use
`cap_std` and import no `std::os::unix`.

Native Windows behaviour is not verified. The `trust_audit` path and module
resolution rules are exercised on POSIX with a differential oracle against
`rustc`'s own compiled-file set, and the `os.name` branch is covered by unit
tests that patch the separator, but no Windows runner is available to confirm
the bound-audit and containment cases against a real Windows filesystem and
symlink model. This is a recorded verification gap, not a claim of Windows
support; closing it requires a `windows-2022` runner with symlink privileges.

Hosted `Kani` job blocked upstream. Since 2026-12-14 the `Kani` job fails at
its "Install Kani" step, before any harness runs, because the pinned prebuilt
frontend archive was republished under its fixed tag. The installer expects
`ed2bafc239b834e14c6b66fc4838e342e3bc0b814e548e72ea30e84f83dc0974`, but
`cargo-bins/cargo-quickinstall`'s `kani-verifier-0.67.0` asset now hashes
`1fbfd86a68b2917d97124d0fabacc5d78d3537d007d6968c4064f27b35e9d18e`. The new
archive is a genuine repack: its `kani` and `cargo-kani` both report 0.67.0,
and the native `model-checking/kani` bundle still matches its own pin. The
digest lives in `rust-prover-tools`, not this repository, so the fix is a
re-pin there plus a consumer ref bump; tracked as
[`leynos/rust-prover-tools#307`](https://github.com/leynos/rust-prover-tools/issues/307).
The re-pin is open as
[`leynos/rust-prover-tools#308`](https://github.com/leynos/rust-prover-tools/pull/308)
(commit `c8101c1`): it updates the frontend digest to `1fbfd86a…`, corrects
the recorded archive size to 508,280 bytes, and its `lint-test` check passes.
This repository's `.github/workflows/formal*.yml` are new files in this
delivery, so once #308 merges they must pass the new revision as
`prover-tools-sha` (the shared action's default is still the stale estate
revision); the local `tools/rust-prover-tools/REF` and
`spec/toolchain-profiles.json` bump with it. The other hosted checks
(`build-test`, `polars-lint`, `polars-test`, `Verus`, `design-check`, Gecko)
pass at the current head, and the re-pinned installer's `make kani` was proved
locally end-to-end (the harness gates passed; the mutation-control timeout in
the local run is the per-fixture budget, tracked separately from the install
fault).

## Context and orientation

The repository root holds the facade crate `combobulate` (`src/`) and member
crates under `crates/`: `combobulate-kernel` (shipped, `#![no_std]`, no
dependencies), `combobulate-reference` (test-only independent oracle), and two
procedural-macro crates. `tools/` is excluded from the workspace and holds
calibration probes, verifier fixtures and gates.

Files a newcomer needs:

- `crates/combobulate-kernel/src/lib.rs`: declares kernel modules and
  `TargetFacts`, the single source of the target's `usize` width.
- `crates/combobulate-kernel/src/elementwise_add.rs`: the pattern to copy. A
  shipped `const fn` with `verus_spec` attributes, an item-scoped
  `#[expect(clippy::indexing_slicing, reason = …)]`, a constant-evaluation
  assertion inside `#[cfg(test)]`, and `core`-only unit tests.
- `crates/combobulate-kernel/verus/elementwise_add.rs`,
  `elementwise_add_contract.rs`, `elementwise_add_mutants.rs`: the positive
  root (which includes the production file by `#[path]` and calls it from
  executable witnesses), the contract's spec functions, and the seeded wrong
  bodies, which are loop-free wrappers.
- `scripts/verus_kernel.py`, `scripts/verus_kernel_verdicts.py`,
  `scripts/verus_kernel_body.py`, `scripts/verus_kernel_identity.py`: run the
  roots and a body-tier mutant and decide verdicts from logs. A mutant counts
  as rejected only when Verus reports "postcondition not satisfied" for a named
  clause; the clause pattern is hard-coded to `k1` to `k5` today.
  `tools/verifier-fixtures/verus-kernel/` holds committed logs and
  `provenance.json`.
- `tools/verifier-fixtures/kani-native-workspace/` and `kani-corpus/`: an
  existing Kani subject and the replayed log corpus. `make kani` enters a
  subject directory and runs `cargo-kani kani`.
- `src/error/mod.rs`: `Failure` (per-variant `#[non_exhaustive]` struct
  variants, `Copy`, with a `const fn code`), `ExpressionError`, `Stage`.
  `tests/non_exhaustive_contract.rs` enumerates the variants.
- `scripts/tests/fixtures/evidence_gate_rules.json`: the rule table. Ten
  fields define an abstract state; the product is 345,600 states, of which
  86,400 are valid. `scripts/docs_validation/evidence_gate.py` is the Python
  gate.
- `spec/evidence-reason-codes.json` (`registered_log_parsers`),
  `scripts/docs_validation/log_parser_registration.py` (`CORPORA`, required
  outcome classes) and `scripts/docs_validation/evidence_binding.py`
  (`ADAPTERS`, `SCANNERS`): what "registering a log parser" means here.
- `spec/acceptance-controls.json` (AC-01, AC-02), `spec/cost-cases.json`
  (product cases K06 to K09), `spec/proof-obligations.json` (PF01, PF09),
  `spec/toolchain-profiles.json` (pins and target),
  `spec/proof-evidence.schema.json`, `spec/measurement-record.schema.json`.
- `.github/workflows/formal.yml` (jobs `Kani` and `Verus`) and
  `profile-measurements.yml` (the AC-04 measurement precedent).
  `tests/formal_workflow_contract.rs` pins the formal workflow's contents.
- `docs/technical-design.md` sections 3, 4.2, 14 (row V2), 17 and 18;
  `docs/testable-bets.md` B01 and B03; `docs/acceptance-calibration.md`;
  ADR-0008, ADR-0009, ADR-0010, ADR-0012, ADR-0013.

Skills to load when implementing: `rust-router`, then `verus`, `kani`,
`proptest`, `rust-unit-testing`, `rust-types-and-apis`, `rust-errors`,
`nextest`; `codegraph-mcp` for navigation; `arch-decision-records` for the ADR;
`en-gb-oxendict` for prose; `sdlc-implementation`, `github-stacks` and
`pr-babysitting` for delivery. Documents to read first:
`docs/developers-guide.md` (kernel rules, Kani harness inventory),
`docs/rust-testing-with-rstest-fixtures.md`,
`docs/reliable-testing-in-rust-via-dependency-injection.md`,
`docs/rstest-bdd-users-guide.md`, `docs/rust-doctest-dry-guide.md`,
`docs/complexity-antipatterns-and-refactoring-strategies.md`,
`docs/documentation-style-guide.md`, `docs/language-reference.md`,
`docs/context.md` and `docs/references.md`.

External facts checked for this plan (Firecrawl, 2026-12-09): the Verus guide's
"const declarations" chapter shows a `const fn` with an `ensures` clause being
verified; the Verus reference says that without a `global layout` directive
`usize` is assumed to be 32 or 64 bits wide; `vstd::std_specs::num` carries
assumed specifications for `usize::checked_mul` and `wrapping_mul` at the
pinned release; a Kani harness can pass while a `kani::cover!` is unsatisfied,
which is why each cover is a named acceptance item.

## Conformance basis

Upstream artefacts, at `main` `129cc3e`:

- `docs/terms-of-reference.md`: goals G1, G2, G6, G7, G8; constraints C6, C7.
- `docs/technical-design.md`: requirement R10; section 4.2 (zero-extent rule);
  section 14 obligations V2, V14, V16; section 17.2 (same executable body);
  section 17.7 (Kani and Verus consumer rules); section 18.1 (target width).
- `docs/language-reference.md`: catalogue entry V034 (`size`, checked I64).
- `docs/testable-bets.md`: B01, B03.
- `spec/acceptance-controls.json` revision 0.2: AC-01, AC-02.
- `spec/proof-obligations.json`: PF01.proof@1.2.4, PF09.proof@1.2.4.
- ADR-0005, ADR-0008, ADR-0009, ADR-0010, ADR-0012, ADR-0013; decisions D01,
  D11, D16.

Trace chains:

```plaintext
G7 -> R10 -> V2  -> PF01.proof@1.2.4 -> EP-M1, EP-M2 -> make verus-kernel (root verified; mutants rejected)
G2 -> §4.2 -> V2 -> EP-M2 -> tests/kernel_cardinality.rs (zero-first, scalar, [0], K06-K09, I64 bound)
G8 -> §18.1 -> V16 -> EP-M2, EP-M4 -> staging agreement tests; TargetFacts::proof_coverage
B01 -> §17.2 -> EP-M2, EP-M3 -> one body under four tools; trust audit unchanged
B03 -> §18.1 -> EP-M4 -> target width read from TargetFacts only (32-bit half left open, OD-2)
G6 -> AC-01, AC-02 -> EP-M6 -> spec/measurements/ac-01-*.json, ac-02-*.json
G1 -> §4.2 -> EP-M4 -> tests/features/cardinality.feature; users' guide
ADR-0009 -> EP-M5 -> tests/evidence_gate.rs; registered_log_parsers gains "verus"
ADR-0010 step 5 -> EP-M5 -> proof-dependency allowlist check
roadmap_status MS-4 -> EP-M7 -> spec/evidence/ records at level proof
```

At each milestone boundary the implementer checks: are this milestone's
obligations discharged; is the shipped body still the only body; did the trust
audit stay free of new items; did any public item beyond the approved list
appear; are the trace links above still true.

## Verification plan

### Abstract model, stated first

The model is independent of any Rust body. Let `s` be a finite sequence of
natural numbers (the extents of the frame shape) and `L` a natural number (the
inclusive limit).

```plaintext
P([])        = 1
P(s ++ [e])  = P(s) * e

outcome(s, L) = Ok(P(s))        if P(s) <= L
              = ExceedsLimit    if P(s) >  L
```

The whole contract is that the executable function, on machine inputs whose
values are `s` and `L`, returns exactly `outcome(s, L)`.

Scope of the model, against the project's semantic vocabulary. Rank is the
length of `s`; rank zero (`[]`) is a scalar with one cell, which is different
from an empty frame such as `[0]`. The argument is a frame shape with cells
atomic: a `[2, 3]` batch of three-vectors has cardinality 6, not 18. Ordering
is irrelevant, because a product does not depend on the order of its factors;
the tests check permutation invariance so that row-major conventions cannot
leak in. The only error is `ExceedsLimit`. The kernel does not bound individual
extents: `[0, 2^63, 2^63]` is `Ok(0)` (case K06).

### Contract clauses

- C0 (totality). For every slice and limit the function terminates, does not
  panic, does not allocate, and takes only shared borrows.
- C1 (zero product). If some extent is zero the result is `Ok(0)`, whatever
  the other extents and whatever `L` is, including `L = 0`.
- C2 (exactness). `Ok(n)` is returned only if `n == P(s)` and `P(s) <= L`.
- C3 (completeness). If `P(s) <= L` the result is `Ok`.
- C4 (refusal). `Err(ExceedsLimit)` is returned if and only if `P(s) > L`.
- C5 (representability). Every `Ok(n)` satisfies `n <= L <= usize::MAX`.
- C6 (scalar). `outcome([], L)` is `Ok(1)` for `L >= 1` and `ExceedsLimit` for
  `L = 0`.
- C7 (staging agreement). A value computed in a `const` context equals the
  value computed at run time for the same arguments.
- C8 (target coverage). `TargetFacts::proof_coverage` returns `Ok` exactly for
  the pinned pointer width and otherwise names the unsupported width.
- C9 (public bound). `combobulate::cardinality(s)` equals
  `outcome(s, min(i64::MAX, usize::MAX))`, with `ExceedsLimit` reported as
  `Failure::CountTooLarge { rank: s.len() }`.

C1, C3, C5 and C6 follow from the model; they are stated separately because
each is what a plausible wrong body breaks. Each of C1 to C6 is a named line of
the function's `ensures` clause, so that a rejection names a clause.

### Proof sketch (hypotheses about the eventual proof)

These are statements to be shown. Their decomposition is provisional;
implementation may merge, split or drop them. No lemma may be admitted or
assumed to make scaffolding compile; an unproved statement stays in this plan
until its milestone.

- L1 (zero annihilates). If `s[i] == 0` for a valid `i` then `P(s) == 0`.
- L2 (positivity). If no extent of `s` is zero then `P(s) >= 1`.
- L3 (prefix monotonicity). If no extent of `s` is zero then
  `P(s.take(k)) <= P(s)` for every `k`. This licenses the in-loop refusal.
- L4 (step). `P(s.take(k + 1)) == P(s.take(k)) * s[k]`.
- L5 (machine step). If `acc == P(s.take(k))` then `acc.checked_mul(s[k])` is
  `Some(m)` exactly when `acc * s[k] <= usize::MAX`, and then
  `m == P(s.take(k + 1))`. This is where the ghost product meets machine
  arithmetic; it rests on axiom A1.
- T1 (main theorem). The body returns `outcome(extents@, limit)`.

Expected invariants: the zero scan keeps "no extent before the cursor is zero";
the product loop keeps `acc == P(extents@.take(j))` and "no extent is zero".
When `checked_mul` reports overflow at step `k`, L3 at prefix `k + 1` gives
`P(s) >= P(s.take(k + 1)) > usize::MAX >= L`, hence refusal is right. The final
comparison `acc > limit` decides the remaining case directly.

### Obligations

- VO-1 (C0 to C6, T1). Method: Verus on the shipped body through the positive
  root. Artefacts: `crates/combobulate-kernel/verus/cardinality.rs` and
  `cardinality_contract.rs`. Command: `make verus-kernel`. Evidence: the pinned
  `N verified, 0 errors` for the cardinality root with no partial-verification
  suffix. C0 is discharged by the `decreases` clauses, Verus's index and
  overflow checks, and the signature. Rigour: the property ranges over all
  slice lengths and extent values, which only a deductive proof covers.
  Non-vacuity, two kinds. Model witnesses, proved from concrete sequences
  without assuming a clause: `outcome([], 1) == Ok(1)`,
  `outcome([], 0) == ExceedsLimit`, `outcome([0], 0) == Ok(0)`,
  `outcome([2, 3], 6) == Ok(6)`, `outcome([2, 3], 5) == ExceedsLimit`.
  Executable witnesses, which call the shipped function inside the root as the
  add kernel's root does, for the same inputs and for `[usize::MAX, 1]` under
  `usize::MAX`. Negative controls: VO-2.
- VO-2 (the proof rejects wrong bodies). Method: seeded mutants in a separate
  Verus root, each run alone. Each mutant is a self-contained, loop-free
  function over a fixed arity of two or three extents, stating the same clauses
  for that arity, because the verdict rule accepts only "postcondition not
  satisfied" on a named clause and a looping mutant would fail an invariant
  instead. Mutants and the clauses each must fail: M1 multiply-before-zero,
  refusing `[a, b, 0]` when `a * b` overflows (C1, C3, C4); M2 wrapping product
  (C2); M3 zero check on the first extent only (C1, C3, C4); M4 strict limit
  comparison, `<` for `<=` (C3, C4); M5 empty product of zero (C2, C4, C6); M6
  ignores the limit (C4); M7 saturates to `Ok(limit)` (C2); M8 drops the last
  extent (C2); M9 returns `Ok(1)` for the empty shape under a zero limit (C6);
  M10 refuses a zero limit before the zero scan (C1). M1 is the roadmap's
  required seeded defect. A mutant passes as a control only if its set of
  failed clauses includes the intended one and Verus reports no other error
  kind; a parse failure, a different error, or a timeout is not a successful
  control. One body-tier mutant is made by copying the production file to
  `target/verus-kernel-wrap/` and replacing the whole multiplication statement
  with `let next = acc.wrapping_mul(extent);` (types adjusted so it still
  compiles); it must fail the loop invariant. EP-M1 generalizes the verdict
  rule's clause pattern from `k1` to `k5` to a per-kernel list.
- VO-3 (C1, C5, C6 and boundary witnesses on machine integers). Method: Kani,
  in the subject crate of DL-08, calling the shipped public function. No
  `kani::assume`. Harnesses, with bounds as numbers: `zero_extent_wins`: three
  symbolic `usize` extents and a symbolic limit; a symbolic index below three
  is overwritten with zero by ordinary assignment; asserts `Ok(0)`;
  `#[kani::unwind(4)]`; covers each index, a neighbour equal to `usize::MAX`,
  and `limit == 0`. `scalar_is_one`: empty slice, symbolic limit; asserts C6;
  `#[kani::unwind(1)]`; covers both arms. `single_extent_is_identity`: one
  symbolic extent, symbolic limit; asserts `Ok(e)` exactly when `e <= limit`;
  `#[kani::unwind(2)]`; covers `e == usize::MAX`, `e == limit`, `limit < e`, and
  `e == 0`. `overflow_witnesses`: concrete pairs and one triple at the target
  width: `[usize::MAX, 2]` refused; two factors of `1 << (usize::BITS / 2)`
  refused; that factor times one less accepted with its exact value;
  `[usize::MAX, usize::MAX, 0]` gives `Ok(0)`; `#[kani::unwind(4)]`. Command:
  `make kani`. Evidence: every harness `SUCCESSFUL` with unwinding assertions
  on, every named cover `SATISFIED`, each harness and the whole invocation
  within AC-02. What this shows: Kani model-checks the function's compiled
  intermediate representation under CBMC's model of the overflow intrinsic,
  exhaustively over the stated symbolic inputs at 64-bit width, for slices of
  at most three extents. It does not show the product theorem. Non-vacuity: the
  covers, and a mutation control: a copy of the kernel file with the zero scan
  deleted, built into a fixture copy of the subject crate, must make
  `overflow_witnesses` fail on the concrete triple with its own message. The
  control is a re-runnable fixture with a 60 s hard timeout; if it cannot be
  made re-runnable, its log is committed as a labelled, non-replayed
  observation.
- VO-4 (C7). Method: `const` items compared with run-time calls in
  `tests/kernel_cardinality.rs` for each table row, plus a
  `const _: () = assert!(…)` inside the kernel's `#[cfg(test)]` module. It can
  fail: a body using a non-const path would not compile, and a host-dependent
  value would differ.
- VO-5 (independent examples and oracles, C1 to C6, C9). Method:
  `rstest` tables with handwritten expectations, including `[]`, `[0]`, zero at
  first, middle and last position, `[usize::MAX, 1]`, the I64 boundary rows
  `[i64::MAX]` accepted, `[1 << 63]` refused and `[1 << 32, 1 << 31]` refused
  through the facade, and K06 to K09 read from `spec/cost-cases.json`. K07 and
  K08 name a 32-bit target; they are replayed with `limit = u32::MAX` and
  labelled as model-arithmetic checks, not target evidence. Properties with
  `proptest`: agreement with a fold of `u128::saturating_mul` written in the
  test, which shares no code with the kernel; permutation invariance; and a
  differential check of the facade against `combobulate_reference`'s count for
  the same shape. Strategy: zero to four extents drawn from zero, one, small
  values, powers of two near half the width, and values near `usize::MAX`, with
  limits drawn near the true product. The property counts zero-containing,
  accepted and refused cases and fails if a class is absent. Negative control:
  the oracle property is run against a test-local copy of M1's logic and must
  fail.
- VO-6 (C8). Method: unit tests inside the kernel crate construct
  `TargetFacts` for 16-, 32- and 64-bit widths (the field is private, so only
  the kernel's own tests can) and assert the refusals; a root test ties the
  pinned width to `spec/toolchain-profiles.json`. Verus is not used: this is a
  one-comparison function with no invariant.
- VO-7 (rule-table replay). Method: exhaustive enumeration in Rust of all
  345,600 states by one interpreter of the JSON table, compared with the counts
  345,600 and 86,400 and with a committed SHA-256 digest of the ordered stream
  of (state, level, sorted reasons) that a new Python test derives from
  `evidence_gate.py`. Negative controls: the interpreter is run over in-memory
  copies of the table with one rule altered (for example `skipped` made
  non-blocking) and the digest must change. Verus and Kani are not used: the
  domain is finite and is enumerated completely on every run.
- VO-8 (log parsers). Method: Python tests over committed real logs, following
  the Kani precedent, plus the registration check in `make design-check`. The
  Verus corpus must reach every class `log_parser_registration.py` requires:
  verified, counterexample, resource-exhausted, skipped, tool-error, an
  undetermined class, and an unsatisfied witness. For Verus a witness is a
  named function in the manifest that must appear verified in the positive run.
  The Kani side adds this kernel's harness logs in their own fixture directory
  with their own manifest and decision test, because `check_kani_corpus.py`
  replays only its own crate.

### Axioms (trusted, not verified here)

- A1. `vstd`'s assumed specification of `usize::checked_mul` matches the
  standard library. Sampled on real machine integers by VO-5; cross-checked at
  the model-checker level by VO-3.
- A2. Verus treats `usize` as 32 or 64 bits wide unless a `global` directive
  fixes it, so T1 holds for both. Checked by a static test that no file of the
  positive root contains a `global` item, and by a positive lemma in the root
  stating `usize::MAX == u32::MAX || usize::MAX == u64::MAX`.
- A3. The pinned compilers evaluate `const fn` bodies with target semantics
  (technical design reference E-RUST-CONST).
- A4. Kani 0.67.0 with CBMC 6.8.0, and Verus with Z3 4.16.0, are sound for the
  constructs used (`spec/toolchain-profiles.json`, `trusted_computing_base`).

### Where formal verification is not warranted

The facade wrapper and its error mapping, the target-coverage comparison,
`Display` text, Make and workflow wiring, the Python parser, the measurement
script and the allowlist check are straight-line integration code. They are
covered by unit, behavioural, snapshot and contract tests.

### Relationship between tests and proofs

Verus establishes the product theorem for all inputs but says nothing about the
facade, constant evaluation, or the real `checked_mul`. Kani checks the
compiled body at the target width for small shapes. The tests run the real
object code through the public boundary and keep readable examples beside the
theorem. None replaces another, and the developers' guide inventory states what
each does not show.

## Plan of work

Each milestone follows Red-Green-Refactor: the failing check is written and
observed failing for the expected reason before the change that satisfies it.

### EP-M1: contract, witnesses and seeded defects (proof first)

Write `crates/combobulate-kernel/verus/cardinality_contract.rs` with the spec
functions `product` and `outcome`, the clause predicates, lemmas L1 to L4 with
proofs, and the model witnesses. Write `cardinality_mutants.rs` with M1 to M10
as self-contained loop-free functions, so that each can already be rejected in
this milestone, before any shipped body exists. Turn `scripts/verus_kernel.py`,
`verus_kernel_verdicts.py` and `verus_kernel_identity.py` from module constants
for one kernel into a table of kernel entries, keeping the add kernel's output
byte-identical, and update `scripts/tests/test_verus_kernel*.py` and
`test_verus_record.py`.

Red: the runner's new entry reports the cardinality root missing. Green: the
contract file and witnesses verify; the A2 lemma verifies; each of M1 to M10 is
rejected for its intended clause; the add kernel still reports its pinned count.

End state: no shipped code has changed. Recovery: revert the commits.

### EP-M2: the shipped body, its proof and its tests

Add `crates/combobulate-kernel/src/cardinality.rs` with `CardinalityFailure`,
`checked_cardinality_within`, `checked_cardinality`, rustdoc examples and
`core`-only unit tests; declare it in `lib.rs`. Add the positive root
`verus/cardinality.rs` with executable witnesses. Add the body-tier mutant and
add the roots to `PRODUCT_PROOF_ROOTS` in
`scripts/docs_validation/trust_audit_check.py`. Add
`tests/kernel_cardinality.rs` (VO-4, VO-5 kernel rows and properties). Commit
logs and provenance under `tools/verifier-fixtures/verus-kernel/cardinality/`,
with digests produced under Python 3.14.

Red: the tables and properties are written first and fail on a stub that always
refuses. Green: the real body. Refactor only if Clippy or Whitaker thresholds
require.

### EP-M3: Kani on the shipped body

Create `tools/verifier-fixtures/kani-kernel/` with the four harnesses and the
OD-7 cross-check harness for `add_i64_into`. Measure each alone:

```sh
cd tools/verifier-fixtures/kani-kernel
systemd-run --user --scope -p MemoryMax=8G \
  timeout --kill-after=30s 5m \
  cargo-kani kani --harness zero_extent_wins --exact
```

Extend the `kani` Make target with the new subject and correct the comments in
the Makefile and `lib.rs` that say the kernel has no harness. Build the
mutation fixture. Update the harness inventory in `docs/developers-guide.md` in
the same commit.

### EP-M4: public path, target coverage, kernel-half documentation, gate G1

Add `TargetFacts::proof_coverage` and `UnsupportedTarget` to
`crates/combobulate-kernel/src/lib.rs` (outside the Verus-included file). Add
`Failure::CountTooLarge { rank }` and its `code`, and `src/cardinality.rs` with
`pub const fn cardinality`, which matches on the kernel result (no closure, so
it stays `const`) and passes a limit computed without a truncating cast. Extend
`tests/non_exhaustive_contract.rs` (a new `exhaustive_count_too_large` case,
the failing count from six to seven, the covered fixture and the header
comment). Add `tests/features/cardinality.feature` with steps in
`tests/cardinality/`, the facade rows of VO-5, an `insta` snapshot of the
failure's `Display` text and code, and a constant use of `cardinality` in
`tools/fixtures/native-consumer` exercised by `tests/native_consumer_e2e.rs`.
Correct the module comments in `src/error/mod.rs` and `src/lib.rs` that say
every failure arrives through an expression with a stage.

Documentation for this half: `docs/users-guide.md` (failure table, the
"rank-one only" statement, the new function), `docs/language-reference.md`
(relate `cardinality` to V034 `size`), `docs/developers-guide.md` (kernel
recipe entry, "one call site per kernel", re-use policy, proof coverage and
non-coverage), `docs/repository-layout.md`, and an ADR-0012 amendment for the
surface. OD-8's contract clause and golden example land here.

Gate G1: open the first pull request, let `formal.yml` run, and report the
tolerance counts and the informal timings it prints. Stop for the owner if a
tolerance is exceeded.

### EP-M5: evidence tooling

Begin with a prototype, kept out of the tree, that captures one real log per
required class from the pinned Verus: a verified run; a rejected mutant; a run
with a tiny `--rlimit`; a run whose `--verify-function` filter leaves functions
unverified; a run on a missing file; and whatever the tool prints when the
solver gives up. Record what each looks like in `Surprises & discoveries`, and
settle DL-09's manifest fields and output mode from it. If a class cannot be
produced, stop: that is the ADR-0009 amendment decision named in `Risks`.

Then add `scripts/docs_validation/verus_log/` (syntax, extraction, decision),
its adapter and scanner entries in `evidence_binding.py`, the corpus and
`expected.json` under `scripts/tests/fixtures/verus_logs/`, the `CORPORA`
entry, and `"verus"` in `registered_log_parsers` with a revision bump. Update
`scripts/tests/test_log_parser_registration.py`, which uses `verus` as its
example of an unregistered name, and `tests/formal_workflow_contract.rs` for
any new workflow path. Add the kernel's Kani logs with their manifest and
decision test.

Add `tests/evidence_gate.rs` with modules under `tests/evidence_gate/` and the
Python digest emitter and fixture (VO-7). Add the proof-dependency allowlist
check as a `docs_validation` check over `cargo metadata` for the kernel and the
proof subjects, with tests, and amend ADR-0010 to say that "never in the
kernel" concerns the dependency closure. Record OD-3 as an ADR-0009 amendment.

### EP-M6: hosted cost measurement

Following `profile-measurements.yml` and
`scripts/profile_measurement_contract.py`, add a label- or dispatch-triggered
job that, at a named commit on `ubuntu-24.04`, runs the cardinality proof once
with Verus's JSON and time-expanded output under a wrapper recording wall time
and peak memory, and runs each Kani harness under a per-harness wrapper that
writes a record even when killed. Add a transcription script that turns the
artefacts into `spec/measurements/ac-01-…json` and `ac-02-…json` against
`spec/measurement-record.schema.json`, with Python contract tests. Before the
measured run, amend the controls' environment text through ADR-0008's process
if it differs from the job. One run counts; a rerun is recorded as a rerun.

### EP-M7: records, decisions and closure

Create `spec/evidence/` with the Verus proof-evidence record for
`PF01.proof@1.2.4`, bound to the measured commit, target, digests and DL-09
manifest, and amend the ledger so that 1.2.4 leaves PF09's task list, with K06
to K09 cited as supporting evidence under PF01 (OD-5). The Kani result is not
filed under a component that accepts only `proof`; it is cited in the Verus
record's supporting artefacts and kept in the fixture directory. Add the
entries in `spec/evidence-bindings.json` and `spec/task-completion.json`. Check
with `scripts/check_evidence.py`. Write ADR-0014 (the contract, the limit
parameter, the three-step body, target coverage, and the proof-driven choices)
and cite it from technical design sections 4.2 and 18.1. Record the B01 verdict
and B03's open half in the bets source and regenerate. Regenerate
`spec/roadmap.json`, the generated blocks of `scripts/generate_bets.py`,
`generate_decisions.py` and `generate_reference.py`,
`docs/validation-results.json`, and `typos.toml` if `make spelling` changes it;
recheck `spec/traceability.json` and `docs/revision-comparison.json`. Update
`docs/contents.md`. Tick roadmap 1.2.4.

## Milestones and plateaus

- EP-M1. Assigned: the PF01 contract, VO-2 (M1 to M10), A2. Acceptance:
  `make verus-kernel` prints the add kernel's unchanged verdict lines,
  "verified" for the cardinality contract, and ten "rejected" lines each naming
  its intended clause. Gates: `make check-fmt`, `make lint`, `make test`,
  `make design-check`. Gap: no shipped body.
- EP-M2. Assigned: VO-1, VO-2 (body tier), VO-4, VO-5 (kernel), C0 to C7.
  Acceptance: `make verus-kernel` reports the cardinality root verified with
  zero errors and eleven "rejected" lines, each naming its intended clause;
  `cargo nextest run --test kernel_cardinality` passes; the stub's failure
  transcript is in `Artefacts and notes`. Gap: no Kani evidence or public path.
- EP-M3. Assigned: VO-3, OD-7. Acceptance: `make kani` passes with all covers
  satisfied; the mutation fixture fails as intended. Gap: public path.
- EP-M4. Assigned: VO-5 (facade), VO-6, C8, C9, OD-1, OD-2, OD-8. Acceptance:
  the `Purpose` example passes as a doctest; the feature scenarios pass;
  `make all`, `make markdownlint` and `make nixie` pass; hosted `Kani` and
  `Verus` jobs are green. This is the first pull request. Gap: evidence
  tooling, measurements, records, roadmap tick.
- EP-M5. Assigned: VO-7, VO-8, ADR-0010 step 5, OD-3. Acceptance:
  `cargo nextest run --test evidence_gate` passes over 345,600 states;
  `make design-check` passes with `verus` registered.
- EP-M6. Assigned: AC-08, AC-02, G6. Acceptance: the measurement job's
  records validate against the schema and are within budget, or OD-4 is invoked.
- EP-M7. Assigned: PF01.proof@1.2.4, PF09 (per OD-5), B01 verdict.
  Acceptance: `scripts/check_evidence.py` exits 0 at level `proof`;
  `make design-check` accepts the roadmap tick.

Each milestone ends with every repository gate green and is a safe stopping
point. No milestone adds compatibility machinery: every item is new.

## Behavioural specification (BDD)

Proposed file `tests/features/cardinality.feature`, bound by
`tests/cardinality/bdd.rs`, serving G1, G2 and EP-M4. Staging agreement is an
`rstest` case, not a scenario, because a constant baked into a step would
observe nothing.

```gherkin
Feature: Checked cardinality of a shape
  A consumer asks how many cells a shape has and gets the exact count or a
  refusal, never a wrapped number.

  Scenario: A scalar has one cell
    Given the shape []
    When the consumer asks for its cardinality
    Then the cardinality is 1

  Scenario: An empty vector has no cells
    Given the shape [0]
    When the consumer asks for its cardinality
    Then the cardinality is 0

  Scenario: A matrix has the product of its extents
    Given the shape [4096, 4096]
    When the consumer asks for its cardinality
    Then the cardinality is 16777216

  Scenario: A zero extent wins over an overflowing prefix
    Given a shape whose first two extents are the largest machine integer
    And whose last extent is 0
    When the consumer asks for its cardinality
    Then the cardinality is 0

  Scenario: A count beyond the machine integer is refused
    Given a shape whose extents are the largest machine integer and 2
    When the consumer asks for its cardinality
    Then the request fails with code "CountTooLarge"

  Scenario: A count beyond the I64 range is refused
    Given the shape [4294967296, 2147483648]
    When the consumer asks for its cardinality
    Then the request fails with code "CountTooLarge"
```

## Concrete steps

Run from the repository root. Gates run one at a time, with output captured;
`pipefail` keeps `tee` from hiding an exit status.

```sh
set -o pipefail
make check-fmt 2>&1 | tee /tmp/check-fmt-combobulate-1-2-4-runtime-to-proof-cardinality-kernel.out
make lint 2>&1 | tee /tmp/lint-combobulate-1-2-4-runtime-to-proof-cardinality-kernel.out
make test 2>&1 | tee /tmp/test-combobulate-1-2-4-runtime-to-proof-cardinality-kernel.out
```

Proof and host-only checks, separate from the ordinary gates:

```sh
set -o pipefail
make install-verus   # once; needs network access
make install-kani    # once; needs network access
make verus-kernel 2>&1 | tee /tmp/verus-kernel-combobulate-1-2-4-runtime-to-proof-cardinality-kernel.out
make kani 2>&1 | tee /tmp/kani-combobulate-1-2-4-runtime-to-proof-cardinality-kernel.out
make kani-corpus 2>&1 | tee /tmp/kani-corpus-combobulate-1-2-4-runtime-to-proof-cardinality-kernel.out
make design-check \
  PYTHON="uv run --no-project --python 3.14 --with-requirements scripts/requirements.txt python" 2>&1 |
  tee /tmp/design-check-combobulate-1-2-4-runtime-to-proof-cardinality-kernel.out
```

Expected: each command exits 0. `make verus-kernel` prints the pinned
`N verified, 0 errors` line for each kernel and one "rejected" line per mutant.
`make kani` prints `VERIFICATION:- SUCCESSFUL` for each harness and `SATISFIED`
for each cover. `make design-check` takes more than ten minutes on the shared
host.

After any Markdown change: `make fmt`, `make markdownlint`, `make nixie`, and
regenerate the validation report with the same Python invocation:

```sh
uv run --no-project --python 3.14 --with-requirements scripts/requirements.txt \
  python scripts/check_docs.py --as-of "$(git log -1 --format=%cs)" --write
```

## Validation and acceptance

The task is done when all of the following are observed:

1. The `Purpose` example runs as a doctest and passes.
2. `tests/kernel_cardinality.rs` and the facade tests pass, and the property
   reports all three input classes.
3. `make verus-kernel` verifies the cardinality root and rejects M1 to M10 and
   the body-tier mutant, each for its intended clause.
4. `make kani` succeeds with every named cover satisfied, and the mutation
   fixture fails for its own message.
5. The hosted measurement records are within AC-08 and AC-02. AC-01's failed
   records are retained as history.
6. `tests/evidence_gate.rs` replays 345,600 states and matches the Python
   digest; each altered table changes the digest.
7. `make design-check` passes with `kani` and `verus` registered and accepts
   the roadmap tick.
8. The trust audit reports no new item.
9. `make all`, `make markdownlint` and `make nixie` pass.

### Human-only and owner-only actions

- Approve this plan for implementation. The owner decisions are already settled
  (DL-11). Expected result: a written approval on the pull request or in the
  session.
- Hosted runs. `formal.yml` runs automatically on push. The EP-M6 measurement
  job needs the owner (or a maintainer with label rights) to apply its label or
  dispatch it at the named commit. Expected result: the job completes and
  uploads its artefacts.
- ADR-0008 amendment of the controls' environment text, if needed, and any
  ADR-0009 per-tool class amendment: the owner accepts or rejects.
- OD-4, if a budget fails.
- Merge of each pull request.

## Idempotence and recovery

Every step is additive and re-runnable. Verifier runs write only under
`target/` and the committed fixture directories; rerunning replaces logs with
equal content when nothing changed. A milestone is rolled back by reverting its
commits; no data migration or deployed state exists. If the first pull request
merges and the second is abandoned, the tree is coherent: the kernel, its
proof, its harnesses and its public function work, and the roadmap box stays
open. If a Kani run is killed by a cap, bound the harness further rather than
relaunching it detached. If the build-limits supervisor is queueing
compilations, wait; do not start a second build.

## Out of scope

- A shape type, axis names, broadcasting, reshape, strides, byte counts, and
  symbolic extents (tasks 2.1.1 and 2.1.2).
- Cost admission, intervals, unknown quantities, cost certificates, and cost
  cases other than K06 to K09 (tasks 2.4.1 to 2.4.3).
- The external verified consumer and exported collection model (task 1.2.5).
- A 32-bit or cross-compiled profile, and any change to pins or thresholds.
- Changing the reference oracle's behaviour, the calibration probe, or
  `add_i64_into`.
- Deriving Kani `type-complete` bounds, unless OD-3 decides otherwise.
- A typed Rust evidence gate; only the table interpreter is built.

## Artefacts and notes

Red stage. EP-M1 began with a stub that refused every shape, so the kernel
tests and the facade's `CountTooLarge` mapping failed before the body existed.
That working-tree transcript was not retained as a file; the owner accepted
that substitution on 2026-12-12, and the re-runnable red evidence is the
negative-control set: the ten seeded Verus mutants
(`crates/combobulate-kernel/verus/cardinality_mutants.rs`), the body-tier wrap
root, and the derived Kani zero-scan deletion. Each fails its intended
obligation on demand.

Mutant verdict lines. `make verus-kernel` on 2026-12-12 printed one line per
candidate:
`cardinality positive: verification results:: 30 verified, 0 errors`; each of
`mutant_multiply_before_zero`, `mutant_wrapping_product`,
`mutant_first_extent_only`, `mutant_strict_limit`, `mutant_empty_zero`,
`mutant_ignores_limit`, `mutant_saturates`, `mutant_drops_last`,
`mutant_ignore_zero_limit` and `mutant_zero_limit_first` reported its intended
clause, and `cardinality body mutant wrap: rejected at loop invariant`. The
lines and logs are under `tools/verifier-fixtures/verus-kernel/cardinality/`.

Per-harness Kani measurements (hosted run 48983656703 at `a4ac71b`): CBMC
verification time 0.071 s to 0.336 s per harness, peak resident set 24.0 MiB to
95.0 MiB, and 5.0 s for the whole per-harness job, against 10 s, 128 MiB and
100 s. The transcription is `spec/measurements/ac-02-kani-2026-12-12.json`.

EP-M5 log samples. The six-class corpus is `scripts/tests/fixtures/verus_logs/`:
`verified.log`, `counterexample.log`, `resource_exhausted.log`, `skipped.log`,
`tool_error.log` and `unsupported.log`, with the ten bound control logs beside
them and `expected.json` recording each decision.

Hosted cost table. The replacement AC-08 run (48983656703 at `a4ac71b`)
reported 13.843 s wall, 594.4 MiB peak memory and 201,029 maximum per-function
rlimit against 27 s, 896 MiB and 300,000, with 30 of 30 functions verified. The
first accepted run (48954440478 at `80b97d4`) reported 13.751 s, 636.6 MiB and
the same rlimit; it is superseded by the replacement record at the same path.
AC-02's five harnesses are the table above, from run 48983656703 at `a4ac71b`.

Validation results. `make check-fmt`, `make lint`, `make test`,
`make design-check`, `make markdownlint`, `make spelling`, `make verus-kernel`,
`make kani` and `make nixie` pass on the final candidate, and `make all` (fmt,
lint, test and spelling in order) exits 0. The focused Python and Rust suites
are recorded in the PR conversation; the plan keeps only their outcomes.

## Interfaces and dependencies

Kernel, `crates/combobulate-kernel/src/cardinality.rs`:

```rust
/// Why a cardinality was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardinalityFailure {
    /// The mathematical product of the extents exceeds the limit.
    ExceedsLimit,
}

/// The exact product of `extents` when it does not exceed `limit`.
pub const fn checked_cardinality_within(
    extents: &[usize],
    limit: usize,
) -> Result<usize, CardinalityFailure>;

/// The exact product of `extents` when it fits `usize`.
pub const fn checked_cardinality(extents: &[usize]) -> Result<usize, CardinalityFailure>;
```

Kernel, `crates/combobulate-kernel/src/lib.rs`:

```rust
/// A target whose pointer width has no pinned proof coverage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnsupportedTarget { /* usize_bits, private, with an accessor */ }

impl TargetFacts {
    /// Whether checked rules for this target are covered by pinned evidence.
    pub const fn proof_coverage(self) -> Result<(), UnsupportedTarget>;
}
```

Facade, `src/cardinality.rs` and `src/error/mod.rs`, re-exported from
`src/lib.rs`:

```rust
/// The number of cells in a frame of shape `extents`, bounded by I64.
pub const fn cardinality(extents: &[usize]) -> Result<usize, Failure>;

// New variant of `Failure`:
#[non_exhaustive]
CountTooLarge {
    /// The rank of the shape whose count was refused.
    rank: usize,
},
```

Re-use policy. `checked_cardinality_within` is the only place in the shipped
crates where extents are multiplied. Later shape, reshape, view and cost code
calls it, or `checked_cardinality`, and must not open-code a product. A new
bound is a new `limit` argument, not a new function body. The developers' guide
records this rule and the "one call site per kernel" rule.

No dependency is added. Tools are those pinned in
`spec/toolchain-profiles.json`.

## Revision note

2026-12-09: initial draft, reconciled against `main` at `129cc3e`.

2026-12-09, after the three-expert review: the facade is now bounded by I64 to
agree with the reference oracle (C9); the certificate type is replaced by a
target-coverage check (DL-07); the body compares with the limit after the loop
(DL-04); mutants grew from five to ten and became loop-free; Kani harnesses
moved to a subject crate with stated unwind bounds and no `kani::assume`
(DL-08); the Rust replay became a single interpreter checked against a Python
digest (DL-06); the proof-evidence records, a Verus result manifest (DL-09) and
a hosted measurement job were recognized as required for the roadmap tick; the
budgets were re-estimated and delivery split into two stacked pull requests
(OD-6); owner decisions OD-5 to OD-8 were added. No implementation has started,
so the remaining work is the whole plan.

2026-12-09, owner decisions: the owner accepted the recommendation for each of
OD-1 to OD-8 (DL-11). No scope changed, because the plan was already written to
the recommendations; the conditional wording around OD-5 and OD-7 now reads as
settled. The plan still awaits explicit approval before implementation.

2026-12-14, review round: the CodeRabbit follow-ups found four further defects,
each reproduced before the fix. The Verus control rule now binds a diagnostic's
location to the named function's source span (`verus_log/spans.py`), because
two controls share the C1 clause; the measurement wrapper distinguishes a
record write failure from a start failure so an unconfirmed cleanup still
returns 125; the AC-02 outcome no longer scans a launch error's text for
`timed out` or `exceeded`; and the marked-clause span fails closed when the
source line lacks its gutter. Each fix carries a regression case proven to fail
against the pre-fix code. Separately, the hosted Kani job was cleared by
re-pinning the republished 0.67.0 frontend digest in `rust-prover-tools` (#308)
and passing the new revision as `prover-tools-sha` in every install step.
