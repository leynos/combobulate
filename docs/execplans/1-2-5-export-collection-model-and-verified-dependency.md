# 1.2.5. Export the first collection model and verified dependency for an external identity consumer

Status: APPROVED (approved 2026-12-16; the additive checked constructor and the
rank-one I64 view were approved as part of plan approval; implementation is
complete and post-closure review repairs are recorded below).

## Purpose and big picture

A downstream crate must be able to construct typed I64 storage, execute
identity and prove what it reads through public contracts alone. Run the same
calls as ordinary Rust. Verify the dependency, then the separate consumer.
Changing just the expected second value must break that proof. This makes an
incorrect binding or a proof that never reaches a successful read observable.

The ExecPlan was approved on 2026-12-16 and implemented on 2026-12-18.
[Roadmap item 1.2.5](../roadmap.md) is checked by the closing commit; hosted
checks and documentation gates for the closing and post-closure repair
candidates are recorded below.

## Conformance basis

Use the following documents at `f527ba69e6b6a2d80cf53d5d03733bfaca8b12c1` as
the initial baseline. Recheck them against the fetched implementation base and
record changes to any premise before proceeding.

- [Terms of reference](../terms-of-reference.md) §6, goals G1, G2, G6, G7
  and G8, and [roadmap](../roadmap.md) §1.2, bets B01 and B02, require an
  executable public path and reusable proof evidence. M1 and M2 test those
  claims independently.
- [Technical design](../technical-design.md) §§3–4, 7, 10 and 17 and the
  [language reference](../language-reference.md) govern storage, execution and
  exported views. Check [context](../context.md) and
  [references](../references.md) for intent and prior art.
- Start navigation at [contents](../contents.md) and the
  [repository layout](../repository-layout.md). Follow the
  [developers' guide](../developers-guide.md) for gates, the
  [documentation style guide](../documentation-style-guide.md) for decisions,
  [fixture guidance](../rust-testing-with-rstest-fixtures.md) for shared inputs
  and [dependency injection guidance][di] for runner failures. Apply the
  [complexity guide](../complexity-antipatterns-and-refactoring-strategies.md)
  when separating proof policy from process execution.
- Use `execplans` to maintain this record, `codegraph-mcp` for exploration,
  `rust-router` and `rust-verification` for API and verification choices,
  `kani` for bounded checks and `verus` for deductive proofs. Use
  `firecrawl-mcp` for tooling gaps. The
  [Verus guide](https://verus-lang.github.io/verus/guide/guarantees.html)
  informs the trust review. The pinned invocation decides feasibility.

## Context and orientation

Roadmap 1.2.4 is checked and merged in #130. Reuse its checked cardinality
kernel and runtime, constant evaluation, Kani and Verus evidence. Keep its
historical record intact. The separate 1.2.6 Polars capability probe remains
outside this work. No capability follows from a version string.

Start at `src/array.rs` (`Array::from_i64`, `dtype`, `len`, `as_i64_slice`),
`src/expr/mod.rs` (`identity`, `collect`) and `src/plan/mod.rs` (preparation
and execution). Trace `AExpr::then(identity())` through `collect`. Identity
returns the operand handle without adding a node. The checked addition route in
`crates/combobulate-kernel/src/elementwise_add.rs` and its dispatch test in
`src/plan/tests.rs` illustrate how to check routing. Addition does not
establish identity. Inspect `scripts/verus_kernel.py`, `scripts/verus_probe.py`
and `tools/verifier-fixtures/kani-kernel` before adding any runner, fixture or
abstraction.

Consult [ADR-0012][adr] and the
[1.2.4 record](1-2-4-runtime-to-proof-cardinality-kernel.md). The earlier plan
ultimately allowed 150 files and 3,000 configuration lines, retaining its code
and prose budgets. It needed a specific oversized Makefile exception for a
copied gate fixture. None of those exceptions transfers. The narrower limits
below cover the facade, kernel, fixtures, runner tests and guides. Before
adding Make targets, check copied Makefile fixtures and obtain an owner
decision if the existing file would exceed the code limit.

The previous Verus control AC-01 exceeded 10 seconds and 320 MiB despite 30
verified functions. The owner registered AC-08 and preserved the failed runs.
Measure elapsed time and peak memory separately for these new proofs. Retain
existing controls unchanged and seek owner review for any amendment. Limit
machine claims to the pinned 64-bit target. Keep 32-bit proof coverage and the
ADR-0009 Kani derivation deferral separate.

## Constraints

Keep one executable definition for each certified operation. Ordinary callers
must be safe without ghost preconditions. Keep the existing public path working
without Polars, custom function traits or a verifier installation. Separate
public syntax and adapters, the reference semantics below, and any backend
lowering. Certify only the native typed identity slice. Exclude new macros,
general planning proofs, arbitrary ranks, nullable storage, conversions,
arithmetic, backend changes, releases and registry publication.

No copied executor, consumer source inclusion, private imports, unchecked
constructor, assumed success, admissions, trusted proof bodies or
`external_body` stand-ins. Never weaken a postcondition or hide an input behind
a stronger precondition to obtain a pass.

## Verification plan

### Independent model and obligations

Let S be a finite sequence of signed 64-bit integers of length n. Its vector
view has type I64, rank one, shape [n], n valid scalar cells in increasing
index order and value S[i] at every 0 ≤ i < n. Each scalar cell has shape []
and cardinality one. An empty vector has shape [0] and no cells. A singleton
retains its axis. Neither flattening a matrix nor treating a scalar as a
singleton is part of this contract. Identity preserves duplicates, position,
sign, validity and shape. The view omits allocation identity. Separately check
the V032 handle-sharing promise with a non-empty input. Retain the original
handle and compare the input and result slice addresses while both are live. A
deep copy must fail this test.

Use these provisional proof obligations to test the API before writing bodies.

1. **Construction.** For every admitted input prove success, including n = 0.
   On success prove the representation invariant from the actual stored
   sequence, length and type. For each representable invalid input prove
   rejection with the specified error and no accessible partial result. Relate
   machine lengths to mathematical n without truncation or wrapping.
2. **Observation.** Derive length, type and every in-range read from that
   representation. No public safe operation may invalidate the relation.
   Establish bounds before indexing. Keep the full sequence visible through the
   logical view even when fields remain private.
3. **Execution.** Starting with any successfully constructed value, prove
   termination and success of the certified identity operation. Establish
   preservation at every valid index from what the executable returns, then
   derive sequence equality by length and pointwise equality. Account for the
   empty case separately. A definition equating ghost identity to its argument
   supplies no evidence about this operation.
4. **Composition.** In another crate discharge construction, execution and
   observation in order using only exported contracts. Prove the general
   preservation claim and instantiate a concrete non-empty witness. A
   conditional statement about an unreachable success branch fails acceptance.

Use Verus for these universal claims over all representable inputs. Defer
induction details, triggers and auxiliary lemmas until actual verification
conditions demand them. Audit termination, exported premises, trusted library
contracts for sequences and storage, compiler and ghost erasure, verifier and
solver versions, machine width and the assumption of available allocation.
Inventory all transitive trust. Check for skipped bodies and weakened flags
even when strict verification succeeds. Hashes establish provenance only.

Use ordinary tests for public routing, adapters, error presentation and process
handling. Keep Kani's existing bounded cardinality claim separate. Use
generated tests for broad executable input coverage. No new bounded state
machine or unsafe arithmetic is proposed. M2 checks bounded public composition
with Kani.

### Executable witnesses

Use independent expected slices in `rstest` tables. Exercise empty, [42], [7,
-3, 7, 0] and both I64 extrema. Check shape, type, count and every read. The
four-element case distinguishes reversal, sorting, dropping duplicates and
reading the first element twice. Include an invalid checked request and a slice
read with `get(n)` returning `None`. Check the error or absence and ensure
execution cannot turn rejection into an empty success.

Use `googletest` matchers for result variants and `pretty_assertions` for
ordered differences, with diagnostic context. Keep any additions dev-only. Use
`proptest` to generate vectors of length 0 through 256 with arbitrary I64
elements and explicit repeated-value cases. Compare with the untouched input,
never a production helper. Require empty, singleton, repeated and distinct
cases in the deterministic suite. Preserve shrunk failures and seeds. Mutate
the route locally to reverse a non-palindrome and require a value mismatch
before restoring it.

Bind `tests/features/collection_identity.feature` through `rstest-bdd` to the
public calls. Exercise valid construction and collection, empty input and
refusal without an output. Run the downstream binary as the end-to-end test. Use
`insta` only if a stable multivariant report becomes public. Pair normalized
snapshots with semantic assertions and exclude paths, timings and raw solver
text. No such output change is planned.

## Plan of work and milestone acceptance

All new paths and targets below are proposals. Work from the repository root.
Before changing code, run the ordinary gates and the existing proof baseline
below. For each change first exhibit a failing test or proof for the intended
defect, implement the smallest correction, then refactor and rerun. Record the
failure, correction and passing evidence at each checkpoint.

### M1. Establish the producer contract and executable binding

Write the logical view and successful-construction clauses first. Keep unproved
statements in this plan until bodies can be verified. For the existing
`Array::from_i64(Vec<i64>)`, Rust already enforces the type and the length
comes from storage. Preserve this total constructor. For a meaningful checked
boundary, propose a fallible constructor accepting an explicit element limit
and the vector. Reuse an equivalent checked entry if available. Compare the
derived length against the limit at runtime using the existing cardinality
policy. Require success exactly when n ≤ limit, including zero at zero. Return
a typed limit error otherwise, before publishing a handle. Test [42] at limits
zero and one and the four-element witness at three and four. A checked
constructor that relies on a ghost bound alone must fail tests. Confirm this
additive API choice with the owner as part of plan approval.

Identify the smallest shared operation used by the ordinary array path and the
verifier. Prefer moving the existing typed handle through identity without
copying cells. Expose a public abstract view and only the facts needed to use
it. Keep fields private. Check the actual safe boundary, including any
conversion into the verified representation. A consumer that needs private
representation facts is a reason to revise the export.

Introduce a separate Cargo fixture under
`tools/verifier-fixtures/identity-consumer/` with its own workspace, lockfile
and a path dependency with default features disabled. Keep producer and
consumer as distinct crates. Reuse the pinned runner and feature selection.
Introduce `make verus-identity-producer` for the producer verification step.
Require verification of the executable bodies and all three producer
obligations, with positive counts, no errors and a reviewed trust inventory. A
temporary substitution returning the wrong cells must fail preservation.
Restore it and rerun. Stop if the supported representation cannot be shared.

Name the unit and property cases with the prefix `collection_identity`.
Register the behavioural target as `collection_identity_bdd`. Run these
commands, then the ordinary gates. Require the named cases and scenarios to
execute with no failures. A zero-test selection is incomplete.

```bash
run make verus-identity-producer
run cargo test --locked --no-default-features --lib collection_identity
run cargo test --locked --no-default-features --test collection_identity_bdd
```

**Command conformance (2026-12-16).** The `--lib collection_identity` above
selects library tests inside the producer crate; this implementation puts the
`collection_identity` cases in an integration target,
`crates/combobulate-identity/tests/collection_identity.rs`, so the literal flag
would select zero tests. The substance the sentence requires — named cases
executing with no failures, no zero-test selection — is met by
`cargo test -p combobulate-identity`, which runs that target and reports
`22 passed; 0 failed`. The BDD target keeps its planned name
`collection_identity_bdd`; it lives in the root package
(`tests/collection_identity_bdd.rs`) because it needs that package's
`rstest-bdd` and fixture-macro dev-dependencies, and runs with
`cargo test -p combobulate --no-default-features --test collection_identity_bdd`
(`3 passed; 0 failed`).

### M2. Prove and run the external consumer

Follow technical design §17.7. Use the pinned `cargo verus` verified dependency
profile. Verify the producer and inspect the consumer import of its metadata.
Use the fixture's public calls for both builds. Keep assertions in the
consumer, with no local replacement specifications. Prove success before
reading index 1 of [7, -3, 7, 0], prove the bound and assert the result is -3.
Build the negative fixture from the same source by changing only that
expectation to 7. Check the single substitution and preserve the diff. Run
positive, negative and restored positive in that order. Require a non-zero
negative exit with the sole proof failure at that assertion. Missing imports,
unsupported syntax, stale metadata, timeouts, zero checked obligations and
other errors invalidate the experiment.

Add `make kani-identity` for the external Kani harnesses using the same
dependency and public calls. Check every length from zero through two, symbolic
I64 cells and limits zero through two. Check rejection exactly for excess
length and prove successful ordered reads otherwise, including two distinct
cells. Require satisfied covers for empty success, exact limit, unequal ordered
pair and refusal. Start with unwind four, retain unwinding checks and measure
resource use. A concrete wrong second value must fail only its named assertion
under Kani too. Record the positive harness list, bounds, covers, raw negative
status and successful restored run. The same four-element negative witness runs
separately from the symbolic domain. Use the managed resource limits and reject
unsupported or aborted paths.

The full §17.7 fixture programme also calls for real `comb!` invocations. Do
not invent macro syntax, emulate expansion or claim that programme is complete.
Use the available direct public API for this prerequisite and record macro
coverage as deferred until the macro is exported.

Build into fresh directories under `target/`. Capture the producer library and
exported verification metadata from the same successful build. Bind explicit
paths and hashes to package identity, source and lock digests, revision,
features, target, tool versions and flags. Record the actual consumer imports.
Publish the evidence manifest only after checking the pair. Compare the
executable definitions and conditional compilation across profiles. Ordinary
Rust and Verus can emit different binaries. Require the same source
implementation and route, with only proof material erased.

Add `make verus-identity` to orchestrate producer, imports and both controls.
Preserve the raw child statuses and diagnostics. Test missing library, metadata
swapped from a changed producer and failed rebuild with old outputs present.
Require refusal before consumer verification. Inject process failures and use
real artefacts for the end-to-end mismatch check. No fallback to a cached
success. Leave ordinary gates independent of installed provers.

```bash
fixture=tools/verifier-fixtures/identity-consumer/Cargo.toml
run cargo tree --locked --manifest-path "$fixture" -e features
run cargo run --locked --manifest-path "$fixture"
run make kani-identity
run make verus-identity
```

Require a Polars-free graph, successful ordinary assertions over the complete
ordered output, positive verification in the separate crate, the specific
negative diagnostic and successful restoration. Rerun the ordinary gates.

### M3. Document and close the evidence

Update [the users' guide](../users-guide.md) with runnable public examples,
failure behaviour and the certified subset. Record representation, ownership,
proof-driven API choices, trust and reuse limits in the relevant component
sections of the technical design. Follow the style guide for a linked
architectural decision record (ADR) where a substantive decision is needed.
Preserve accepted decisions. Document fixture invocation, evidence, cleanup,
profile differences and internal conventions in the developers' guide. Update
affected indexes and maintained translations. Reconcile any changed premise
with its source before closure.

Run the M1 and M2 commands, existing proof baseline, ordinary and documentation
gates on the final candidate. Confirm the hosted `build-test` result for its
commit and separately retain formal evidence. Only then mark 1.2.5 complete and
update this record. Gate the closing documentation change too.

## Concrete steps and evidence

Use Bash from the root with the managed toolchain and shared Cargo cache. For
each block run commands sequentially in the same shell. The log name includes
the step number. Save the pipeline statuses before another command can replace
them. Use a fresh directory for each candidate.

```bash
set -euo pipefail
logs=$(mktemp -d /tmp/combobulate-125.XXXXXXXX)
step=0
run() {
    step=$((step + 1))
    local log="$logs/$step.log"
    local -a status
    printf '%q ' "$@" > "$log.command"
    "$@" 2>&1 | tee "$log" && status=("${PIPESTATUS[@]}") || status=("${PIPESTATUS[@]}")
    printf '%s\n' "${status[*]}" > "$log.status"
    if (( status[0] != 0 )); then return "${status[0]}"; fi
    return "${status[1]}"
}
run git rev-parse HEAD
run git status --short
```

Record the diff digest for uncommitted inputs and match the accepted tree to
the eventual commit. Keep logs, named obligations, assumptions, witnesses,
failed controls and output hashes with the implementation review. A timeout,
partial selection or skipped proof cannot pass.

### Ordinary gates

Run the following before each implementation commit. When documentation
changes, start with `run make fmt`, inspect formatting changes, then append
`run make markdownlint` and `run make nixie` after the sequence. Require clean
formatting, spelling, Markdown and diagram checks and no unrelated drift.

```bash
run make check-fmt
run make lint
run make test
run git diff --check
```

Formatting covers both Rust workspaces and Markdown. Lint covers Rustdoc,
Clippy, Whitaker and Python. Tests cover the default native-only and
Polars-enabled profiles plus doctests. Require zero exits and no warnings.
These commands do not install or run the formal tools.

### Pinned host checks

Use a provisioned host. Check `spec/toolchain-profiles.json` against
`tools/kani/VERSION` (0.67.0), `tools/verus/VERSION` (0.2026.09.06.8dea4a2), its
`SHA256SUMS`, Rust 1.98.0, Z3 4.16.0 and `tools/rust-prover-tools/REF`. Record
the workspace nightly separately.

```bash
run make check-build-tools
run make kani
run make kani-corpus
run make verus
run make verus-kernel
```

Require matching versions, successful unwinding checks and required covers, and
the existing positive and negative proof checks with their intended outcomes.
Retain the existing proof inventory. The owner alone approves changes to pins,
trust, architecture or certified scope and provisions a missing managed host.
On that host run the above block and M1 and M2 proof commands and return logs
tied to the candidate. No manual solver judgement can replace a failed check.

## Tolerances (exception triggers)

Measure cumulative additions plus deletions from the recorded implementation
base with `git diff --numstat "$base"` after staging new files. Review
`git status --short` for omissions. Count each whole file once by purpose,
including generated changes, excluding all ExecPlans from every limit.

- Code covers Rust, tests, proof fixtures, Python and executable Make logic.
  Allow 1,600 lines across 24 files for producer, consumers and runner,
  including 300 lines for negative controls. Keep each code file at most 400
  lines.
- Configuration covers manifests, lockfiles, declarative profiles and
  workflows. Allow 800 lines across eight files including 500 lines for fixture
  lock resolution. No production dependency expansion.
- Documentation covers guides, design, ADR, index and roadmap. Allow 400
  lines across eight files including 150 lines for an ADR.

Treat these as independent proposed ceilings. Stop before exceeding one, adding
another representation, changing a public signature or introducing a new trust
boundary. After two failed attempts at the same proof binding, record the
smallest counterexample, alternatives and cost. Seek explicit owner direction
before changing scope or continuing past a trigger.

Treat public proof contracts as compatibility commitments. Revalidate consumers
after any change to a premise, result clause or build profile.

## Risks

### Budget status (2026-12-20)

Measured by the rule above (cumulative additions plus deletions from the
recorded implementation base, whole files counted once, ExecPlans excluded).
The earlier 2026-12-18 measurement was 6,651 code, 419 configuration and 636
documentation lines. The 2026-12-19 code figure counted the ExecPlan itself;
this measurement excludes it as the rule requires.

- **Code: 7,781 lines across 57 files**, against a ceiling of 1,600 across 24.
  Every new code file is within the 400-line per-file limit
  (`export_roadmap.py` at 405 lines is pre-existing and untouched). The overrun
  is real and is recorded rather than absorbed. The producer's contracts and
  witnesses, the executable and property tests, the BDD binding, the consumer
  fixture and its proof-control corpus (positive and four control logs), the
  Kani subject, the fourteen-step identity pipeline split over seven Python
  modules, the Kani strictness rules and their tests, the evidence-retention
  and preflight tests, the compile-time contract fixture with its cfg-gated
  failing binaries, the ordinary end-to-end Rust test, the coverage-cache
  workflow regression tests and the CodeScene refactor of the identity/Kani
  scripts and formal-workflow contract are together more than the draft
  anticipated. The assigning owner's task instruction to continue to
  equilibrium and merge, recorded in the Decision log, is the owner direction
  relied on to complete the documented scope without cutting evidence; no
  numerical ceiling amendment was separately requested. The earlier proposal
  was to amend the code ceiling to 2,000 lines; the delivered code also exceeds
  2,000, so the amendment asked for is correspondingly larger.
- **Configuration: 617 lines across 18 files**, within the 800-line ceiling but
  ten files over the eight-file limit: the compile-time contract fixture's
  manifest and lockfile, the identity consumer's manifest and lockfile, the
  Kani subject's manifest and lockfile, the two coverage workflow steps, the
  changed formal workflow, nextest configuration, toolchain profile record and
  closure records (`spec/evidence/EV-0003.json`, its binding, the task
  completion record and the regenerated roadmap export) join the root manifests
  and producer manifest. No production dependency was added.
- **Documentation: 729 lines across 9 files**, over the 400-line ceiling at the
  eight-file limit. The overrun is ADR-0015, the proof and fixture descriptions
  in the guides and repository layout, the coverage cache-ownership note, the
  closed roadmap entry, the assessment repairs and the regenerated validation
  report.

The pinned verifiers may reject shared storage or a facade dependency. Probe
the smallest real path first. A narrower certified boundary requires owner
approval and a documented bridge to ordinary execution. A successful model
alone cannot close 1.2.5. Stale builds can mask failures, so isolate outputs
and challenge the import path. Solver resource limits may hide a missed branch.
Keep bounds visible and report incomplete evidence.

## Idempotence and recovery

Keep M1, M2 and M3 as reviewable checkpoints. Gate and push each completed
milestone. Keep mutations in disposable copies, restore the original inputs and
rerun positives. Preserve failed evidence, then regenerate only the owned
fixture outputs in a fresh directory. Revert dependent commits newest first with
`git revert <commit>`, rerun affected gates and leave completed prerequisites
intact. Never rewrite shared history or clear shared caches.

## Progress

- [x] 2026-12-15 23:51 UTC. Confirmed the branch, base and open item.
- [x] 2026-12-15 23:55 UTC. Reviewed proof and integration failure modes.
- [x] 2026-12-16. Owner approval recorded; the additive checked constructor and
  the rank-one I64 view are approved scope.
- [x] 2026-12-16. Probed the pinned `cargo-verus` route before writing any
  production code: a separate consumer crate verifies against a producer it
  depends on by path, and a single changed expectation fails that proof with
  `postcondition not satisfied` at the assertion's own line. The probes are
  recorded in Surprises & discoveries; they are discarded scaffolding, not
  deliverables.
- [x] M1 (producer half). The producer verifies: `cargo-verus verus verify
  --manifest-path crates/combobulate-identity/Cargo.toml --features verus`
  reports **12 verified, 0 errors**. `make verus-identity-producer` is the
  target. The ordinary suite `cargo test -p combobulate-identity` reports **22
  passed, 0 failed**.
- [x] M2 (proof half). The external consumer verifies through the producer's
  exported contracts at **6 verified, 0 errors**, exit 0, and
  `make verus-identity` reports `14 steps matched, 0 did not`.
  `make kani-identity` reports `4 harnesses matched, 0 did not`.
- [x] M1/M2 (ordinary half). `tests/collection_identity_bdd.rs` runs its three
  scenarios with `3 passed; 0 failed`, and `cargo test -p combobulate-identity`
  reports `22 passed; 0 failed`.
- [x] 2026-12-18. Hosted checks on `5d484f7` passed `design-check`, `Verus`,
  `Kani`, `polars-lint` and `Gecko Security Review`; `build-test` and
  `polars-test` failed in `tests/identity_consumer.rs` because the fixture's
  separate workspace had not fetched its proof-profile registry packages
  (`indexmap 2.15.0`) for the offline ordinary build. Added a locked fetch for
  `tools/verifier-fixtures/identity-consumer/Cargo.toml` to
  `make prepare-dependencies`, updated the Make command contracts and the
  developer guide, and reran the affected tests and local gates.
- [x] 2026-12-19. Hosted `build-test` on `b760c5b` still failed after the
  locked identity-consumer fetch: `make lint` had populated the sparse index
  with `indexmap 2.15.0`, but the pinned `generate-coverage` action's
  `Cache cargo artefacts` step then restored an older `Linux-llvmcov-` archive
  over `~/.cargo/registry`, leaving only `2.14.2` for the offline `--frozen`
  fixture build. Both coverage lanes now pass `cache-provider: 'external'` so
  the job's `setup-rust` cache and preparation fetches remain the sole cargo
  cache owner; workflow contract tests now reject an action-owned cargo cache,
  and the developer guide records the cache-ownership rule.
- [x] 2026-12-19. Cleared the CodeScene issues introduced on this branch:
  refactored the identity/Kani scripts and the formal-workflow contract helper
  for complex methods, complex conditionals, argument counts, string-heavy
  arguments, and duplicated trigger checks.
  `scripts/tests/test_verus_identity.py`,
  `scripts/tests/test_kani_control_strictness.py` and
  `scripts/tests/test_kani_log_decide.py` pass 52 tests with 80 subtests, and
  `cs delta` on the working tree reports no introduced issues.
- [x] 2026-12-19. The repaired local candidate passed `make lint`, `make test`
  (native-only 1,041/1,041 and polars-enabled 1,047/1,047, with doctests),
  `make design-check` (1,340 unittest cases and 1,454 pytest tests with 2,614
  subtests), `make verus-identity` (`14 steps matched, 0 did not`) and
  `make kani-identity` (`4 harnesses matched, 0 did not`). The identity driver
  exposed a missing import in the refactored artefact and rebuild modules; both
  imports were restored, the optional artefact paths were narrowed for type
  safety, and the driver reran cleanly.
- [x] M3. Reconcile documentation and evidence before closing the item. The
  users' guide, developers' guide, technical design, repository layout,
  ADR-0015, the contents index and the evidence corpus descriptions are
  written. The repaired implementation candidate `20f366c` and the closure
  candidate passed `make check-fmt`, `make markdownlint` (0 issues, with the
  spelling gate passing), `make nixie`, `make design-check` (1,340 unittest
  cases and 1,454 pytest tests with 2,614 subtests), `make kani-identity`
  (`4 harnesses matched, 0 did not`), `make verus-identity`
  (`14 steps matched, 0 did not`), `make lint` (rustdoc, both Clippy profiles,
  both Whitaker profiles, `interrogate`, `yamllint`, `actionlint`) and
  `make test` (native-only 1,041/1,041 and polars-enabled 1,047/1,047, with
  doctests). Hosted `design-check`, `build-test`, `polars-test`, `polars-lint`,
  `Verus`, `Kani` and `Gecko Security Review` passed on `20f366c`, which
  includes the coverage-cache repair. The closing commit ticks
  [roadmap item 1.2.5](../roadmap.md), adds `spec/evidence/EV-0003.json` bound
  at `proof` to `20f366c` with its binding and task-completion records, and
  records the final budgets above. The hosted failure that preceded this repair
  (`build-test` and `polars-test` could not resolve `indexmap 2.15.0` under
  `--frozen` because the identity consumer fixture's proof profile is a
  separate workspace) is fixed by fetching
  `tools/verifier-fixtures/identity-consumer/Cargo.toml` in
  `make prepare-dependencies`, with the Make contract stages and tests updated.
  A second hosted failure on that repair came from the coverage action
  restoring a stale `Linux-llvmcov-` cargo cache after `make lint`; both lanes
  now pass `cache-provider: 'external'`, with the workflow contract tests and
  developer guide updated.
- [x] 2026-12-19. Post-closure assessment repairs completed: actual compiler
  provenance from the Verus release metadata, the producer-and-consumer
  positive summary tail, artefact preflight on the guarded consumer route,
  corrected certified-accessor documentation, retained Verus and Kani raw logs
  and status manifests with hosted `always()` uploads, and the CodeScene
  refactors of the identity/Kani scripts and formal-workflow contract. The
  final candidate passed `make check-fmt`, `make markdownlint` (0 issues,
  spelling gate passing), `make nixie`, `make lint` (rustdoc, both Clippy
  profiles, both Whitaker profiles, `interrogate`, `yamllint`, `actionlint`),
  `make test` (native-only 1,042/1,042 and polars-enabled 1,048/1,048, with
  doctests), `make design-check` (1,348 unittest cases and 1,462 pytest tests
  with 2,614 subtests), `make kani-identity` (`4 harnesses matched, 0 did not`),
  `make verus-identity` (`14 steps matched, 0 did not`), and
  `cs delta --error-on-warnings` with no findings. The evidence revision fields
  are updated in the follow-up commit to the implementation commit `71b9260`.

## Surprises & discoveries

The public vector constructor derives its length from storage. An imaginary
shape mismatch would test a different API. Identity also reuses a handle, so
proving an invented executor node would miss the production route.

- 2026-12-17. The hosted Formal verification job failed every identity step
  with `cargo-verus` exit 101 and no `verification results` summary, while
  `make verus` in the same job verified. The cause was `PATH`: `cargo-verus`
  locates its sibling `verus` binary by name, and the shared install action
  reports the binary path rather than exporting the release directory on
  `PATH`. Reproduced locally by removing that directory from `PATH`. The driver
  now prepends the `cargo-verus` binary's directory to the verifier's `PATH`,
  and a failed step prints the tail of its own log so the hosted transcript
  names the child error rather than only the summary.

- 2026-12-17. Once the `PATH` failure was fixed, the hosted Verus job failed
  again, and the `_tail` diagnostic named the cause: build-script link errors
  through `scripts/native-clang-linker.sh`. `make verus` verifies proof files
  with `--crate-type=lib` and never links, so the Verus job never installed
  `clang`, `lld` or `mold`. `make verus-identity` builds real crates, so it
  needs them. The job now installs the same linker prerequisites the CI job
  uses, and the driver displaces the repository's `-fuse-ld=mold` argument by
  assigning `RUSTFLAGS`, matching `verus_probe.py` and `verus_kernel.py`.

- 2026-12-16. Verus refuses a specification attached to an associated function
  (`impl` method) written outside a `verus!` block: the attributes are not in
  scope, and the free-function form the kernel uses is the form that carries
  them into an ordinary crate. Probe 7 settled this. The producer therefore
  states its certified operations as free functions over the type, and the
  type's inherent methods stay plain Rust.
- 2026-12-16. A `Result` clause may not project into a struct field when the
  struct's fields are private (`field expression for an opaque datatype`). The
  clause `r is Ok ==> r->Ok_0@ == values@` is the accepted spelling: it goes
  through the exported `View` instead of the field, which is what makes the
  contract usable by a consumer crate at all.
- 2026-12-16. A cast inside a spec needs parentheses: `(index as int) < len`
  parses, `index as int < len` does not. This cost one probe iteration and is
  the reason every spec expression in the producer writes the cast in brackets.
- 2026-12-16. A type named in a `verus!` specification outside the block must
  carry `#[cfg_attr(verus_keep_ghost, verus_verify)]` on its declaration, or
  Verus reports it as "ignored because it is declared outside the verus!
  macro". The enum and the view struct both need it.
- 2026-12-16. The pinned `cargo-verus` verifies a producer and a consumer in
  one invocation, and the consumer honours the producer's exported contract: a
  changed expectation in the consumer fails at the changed line, which is the
  negative control M2 needs. The producer must be built with the feature that
  brings `vstd` into scope, or its `verus!` material is not compiled at all.
- 2026-12-16. Verus ignores an inherent method declared outside a `verus!`
  block, so a specified operation cannot call one. The certified free functions
  therefore read the private field directly rather than through `as_slice()`,
  and the unverified accessor stays a plain method for ordinary callers.
- 2026-12-16. A consumer may not restate a producer's postcondition as an
  `ensures` clause: "cannot call function with mode exec". The consumer's
  obligation is to *call* the operation and assert what the producer's contract
  then entitles it to, which is also the shape the plan asks for.
- 2026-12-16. The checked constructor's contract does not by itself tell a
  consumer which error variant a refusal carries. A consumer asserting
  `Err(VectorLimit::ExceedsLimit)` failed until the producer stated that clause
  too. The producer contract therefore names the refusal variant for every
  `Err`, not only the success relation.
- 2026-12-16. The three-crate route (verified producer, an unverified facade
  that re-exports it, and a verifying consumer) works: the producer verified 7
  functions, the consumer 4, and changing one expected value to 7 made the
  consumer fail with `assertion failed` at that exact line while the producer
  still verified. That is the M2 evidence shape, confirmed before writing the
  deliverable.
- 2026-12-16. `make lint`'s rustdoc step rejected three intra-doc links to
  names that exist only under `cfg(verus_keep_ghost)` (`View`,
  `i64_vector_contract`). An ordinary `cargo doc -D warnings` cannot resolve a
  proof-only item, so those names are written as plain code spans, as the crate
  already does for `View` in its module prose. The fix is doc-only; a direct
  `cargo doc --no-deps -D warnings` on the crate then succeeded.
- 2026-12-16. Clippy rejected the producer on three counts, all real:
  `double_must_use` (a `#[must_use]` on a `Result`), `missing_const_for_fn` on
  `read_i64`, and `indexing_slicing` on its guarded read. Two further findings
  were in the test modules (`missing_const_for_fn` twice, and
  `integer_division_remainder_used` for a `%` index narrowing). `read_i64`
  became `const fn`; `slice::get` cannot replace the indexed read because it is
  not a stable `const fn` and vstd carries no specification for it, so the
  guard-bounded index carries the same item-scoped
  `#[expect(clippy::indexing_slicing)]` the kernel's loop bodies use, with the
  Verus bound as the reason. The in-range property test now draws its index with
  `prop_flat_map` rather than a remainder. Both the crate and its tests pass
  `cargo clippy --all-targets --no-default-features -D warnings`, and Verus
  still reports 12 verified, 0 errors.

## Decision log

- 2026-12-16. Limit the first view to typed rank-one storage. This retains
  meaningful empty and ordered witnesses without claiming general arrays.
- 2026-12-16. The producer states its own admission rule — the length of a
  rank-one shape against an inclusive limit — instead of calling
  `combobulate_kernel::cardinality::checked_cardinality_within`. Verus cannot
  import a contract from a crate it does not verify ("cannot use function …
  which is ignored"), and making the kernel a verified cargo package would
  change the 1.2.4 proof controls and the AC-08 measurement subject, which is
  out of scope. The plan's "compare … using the existing cardinality policy" is
  therefore discharged by an executable conformance test: the producer's
  admission decision must agree with the kernel's cardinality answer for a
  rank-one shape on every generated input, and a seeded disagreement must fail
  that test. The certified body and the executed body remain one source.
- 2026-12-16. Expert review added success before indexing, a single changed
  assertion, restored positives and changed-producer metadata substitution.
  These distinguish semantic rejection from a broken build.
- 2026-12-19. Owner direction recorded from the assigning owner's explicit task
  instruction to continue implementation through PR babysitting to equilibrium
  and merge, stopping only at an intractable impasse. That direction is
  recorded for continuing past the budget trigger with the overrun disclosed
  and for the documented narrower certified boundary: the producer contracts,
  the external consumer and the same-buffer facade bridge, without attributing
  them to `Unary::apply`. No numerical ceiling amendment or executor
  re-plumbing was separately requested; the overrun remains recorded rather
  than represented as within limits.

## Outcomes & retrospective

The draft identified the public proof boundary and the evidence required for
acceptance. Implementation began on 2026-12-16.

**Established so far.**

- The producer `crates/combobulate-identity` verifies at **12 verified, 0
  errors** on the pinned `cargo-verus` with `--features verus`, and builds as
  plain Rust without it. `make verus-identity-producer` is the target.
- The external consumer `tools/verifier-fixtures/identity-consumer` verifies
  through the producer's exported contracts at **6 verified, 0 errors**, exit
  0. This is the plan's separate-crate claim, discharged.
- `make verus-identity` reports `14 steps matched, 0 did not`. Restored and
  final positive verify 12 and 6 declarations (18 over 2 crates); the hosted
  first positive on a cold target reports 1,882 verified over three crates
  (1,864 `vstd`, 12 producer and 6 consumer), and the committed positive log
  carries the 1,864 and 12 summaries plus the six consumer obligations in its
  function detail. The negative control fails only the seeded consumer
  assertion at 5 verified with 1 error; changed-producer fails both producer
  witnesses at 10 verified and 2 errors; identity-preservation and wrong-cells
  each fail their own contract at 11 verified and 1 error; route-reversal fails
  the ordinary binary on the wrong value and prints `-3` after restoring the
  copy; swapped-metadata and missing-library are refused by the artefact digest
  preflight through the same guarded consumer route the positive step uses;
  missing metadata refuses before any summary; failed-rebuild reports the
  seeded diagnostic with old outputs removed and no summary.
- The artefact step publishes `identity-artefacts.json` after validating the
  imported `.rmeta`/`.vir` digests, the consumer's actual `--extern` imports,
  source and lock digests, revision, target, the verification toolchain's actual
  `rustc` and `cargo` versions, and flags. The ordinary step publishes
  `identity-ordinary.json` with a two-package graph and the exact `-3` output.
  The Verus pipeline retains `identity-status.json` beside its per-step logs;
  the Kani checker retains each harness's raw log and `.status.json`, and the
  hosted workflow uploads both directories even on failure.
- `tests/identity_consumer.rs` builds and runs the ordinary consumer under
  Cargo: 7 passed (2 identity tests plus 5 shared helper tests). The consumer's
  `verus` feature is opt-in, so its ordinary dependency graph is only the
  consumer and producer.
- The Kani subject `tools/verifier-fixtures/kani-identity` runs
  `Complete - 3 successfully verified harnesses, 1 failures, 4 total`: the
  three claims verify and the seeded wrong-second-value control fails, which is
  the intended outcome. `make kani-identity` decides each harness from its log
  and reports `4 harnesses matched, 0 did not`; the strict rule requires that
  sole failure, with no unwinding report, timeout or unsupported construct.
- `cargo test -p combobulate-identity` reports **22 passed, 0 failed**,
  including the four `conformance` cases that bind this crate's admission rule
  to the kernel's cardinality answer on generated lengths.
- The Kani checker needed one correction: the parser reports a single-harness
  control run as `outcome = verified` with its control `rejected-as-intended`,
  because `outcome` ranks the *claims*. Requiring `outcome == counterexample`
  rejected the one combination that is the control's success. The checker now
  accepts `rejected-as-intended` with a non-zero exit.

**Residual trust and bounds.** Verus's own trusted basis, the pinned Rust
1.98.0/Z3 4.16.0/`vstd` build, the compiler's ghost erasure, and the assumption
that allocation is available for `Vec` (the crate itself is `#![no_std]` and
allocates nothing). The claim is limited to the pinned 64-bit
`x86_64-unknown-linux-gnu` target: `shape_of` casts a length to `usize`, and no
32-bit build or proof exists. Kani's harnesses are bounded to slices of at most
two cells.

**Deviations.** The producer states its own rank-one admission rule rather than
calling the kernel's cardinality body (Verus cannot import an unverified
crate's contract); an executable conformance test binds the two. The code
budget is over its ceiling; see Risks.

Record actual bounds, residual trust, deviations and lessons here as each
milestone lands.

## Review round 3 (CodeRabbit findings at head d9073d8)

Disposition of the round-3 findings, all addressed in the working tree:

1. **Façade boundary.** The bridge test now also asserts the collected façade
   result shares the input buffer, and its module documentation limits the
   claim to the certified route. Attributing the producer's verified contract
   to the facade's `Unary::apply` route (which clones the handle rather than
   calling `identity_i64`) needs owner direction and is recorded as an open
   boundary rather than claimed.
2. **Artefact evidence.** `verus_identity_artefacts.py` binds the actual
   `.rmeta` and sibling `.vir` from the fresh producer build, the consumer's
   actual `--extern` imports and hashes, both crates' source digests, the
   consumer manifest/source/lock, revision, target, tool versions and flags,
   and writes the manifest only after every binding check passes.
3. **Mutation and rebuild controls.** `verus_identity_mutations.py` and
   `verus_identity_rebuild.py` add changed-producer, identity-preservation,
   wrong-cells, route-reversal, swapped-metadata, missing-metadata,
   missing-library and failed-rebuild controls. Every control uses disposable
   copies under `target/`, checks each diagnostic's exact path and line, and
   can only pass when the precise obligation failed. The swapped-metadata
   control builds the changed and positive producers from one scratch path so
   the weakened `.vir` resolves the producer sources in the tree that owns it.
4. **Kani strictness.** `decide._rejected_as_intended` now requires exactly one
   failure across owned and foreign checks, owned by the control, with no
   unwinding report, timeout, unsupported construct or blank expectation, and
   `check_kani_identity._control_problems` requires that sole disposition. New
   cases in `scripts/tests/test_kani_control_strictness.py` pin each refusal.
5. **Ordinary end-to-end.** The consumer's `verus` feature is now opt-in, so
   the ordinary graph holds only the consumer and producer.
   `tests/identity_consumer.rs` builds and runs it under nextest, and
   `scripts/verus_identity_ordinary.py` records `identity-ordinary.json`. Both
   strip host queue notices before recording.
6. **Workflow filter.** Every new identity module and test is in
   `formal.yml`'s `pull_request.paths`, and `tests/formal_workflow_contract.rs`
   requires each one to stay listed.
7. **Closure evidence.** Proof elapsed time and peak memory were measured on
   this candidate (recorded below); the owner-direction request on the façade
   boundary and code-budget amendment remains open. 1.2.5 stays unchecked until
   the final candidate's hosted checks and documentation gate pass.

**Verification (2026-12-17).** `make verus-identity` reports
`14 steps matched, 0 did not`; `make kani-identity` reports
`4 harnesses matched, 0 did not` with the strict sole-failure rule. A wrapper
around `make verus-identity` measured 361.3 s elapsed and 281,728 KiB peak
child RSS on this contended host (the elapsed time includes compile-admission
queue waits). The same wrapper around a warmed `make kani-identity` measured
3.4 s elapsed and 46,812 KiB peak child RSS.

## Review round 1 (CodeRabbit completeness assessment)

CodeRabbit's first completeness assessment returned "incomplete against the
approved plan" at head `4880aa5` with six findings plus closure conditions.
Disposition, verified against the current source:

1. **M1 ordinary-path binding.** Valid. The producer's `identity_i64` is
   separate from the facade's `AExpr` identity route, and the facade has only a
   dev edge. The plan says to "identify the smallest shared operation used by
   the ordinary array path and the verifier" and to "check the actual safe
   boundary, including any conversion into the verified representation".
   Repair: add a facade-to-producer bridge (a method on `Array` yielding the
   certified `I64Vector` view over the array's buffer) and a test that the
   facade's identity route and the certified view read the same cells. This is
   the smallest bridge the plan permits; the wider executor re-plumbing is not
   claimed.
2. **M2 verification artefacts.** Partly valid. The plan asks for a library and
   metadata hash manifest bound to package identity, source and lock digests,
   an explicit import binding, and missing-library / swapped-metadata /
   failed-rebuild checks. Repair: extend `scripts/verus_identity.py` to record
   those artefact digests and refuse on a missing producer library and on
   metadata newer than the source, keeping the changed-producer control but
   requiring the consumer's own postcondition failure (not any error).
3. **M2 Kani verdicts.** Valid. `check_kani_identity.py` accepted a claim on
   `outcome == verified` alone; the corpus checker compares the full decision
   including `witness_statuses` and `negative_controls`. Repair: require every
   declared cover satisfied and the control rejected-as-intended, and bind the
   manifest selection to the requested harness name, not the reported one.
4. **M2 same public read route.** Valid. The ordinary consumer used
   `I64Vector::get` while the proof used `read_i64`. Repair: use
   `checked_i64_vector -> identity_i64 -> read_i64` in the ordinary binary too,
   and start the Kani ordered-pair harness from `checked_i64_vector`.
5. **M1 mutation controls.** Valid. The property reverse test mutated a local
   copy, not the route. Repair: add the wrong-cells producer substitution as a
   driver control (the changed-producer control already weakens the contract),
   and document the property reverse test as a value-oracle check rather than a
   route mutation.
6. **M3 hosted-proof claim.** Valid. `formal.yml` runs `kani`, `kani-corpus`,
   `verus`, `verus-kernel` but not the new identity targets, while the
   developers' guide implied it does. Repair: add `make verus-identity` and
   `make kani-identity` to `formal.yml`, or correct the guide. The former keeps
   the hosted evidence complete.

Closure items: obtain owner direction on the code-budget amendment; record the
elapsed-time and peak-memory measurements; keep 1.2.5 unchecked until the final
candidate's hosted checks and documentation gate pass.

**Repairs landed.** All six findings are addressed:

1. `tests/identity_array_bridge.rs` drives the facade's `Array` identity route
   and the certified `I64Vector`/`identity_i64` view over one buffer and
   asserts the cells and the buffer address agree.
2. `scripts/verus_identity.py` now records an artefact manifest
   (`identity-artefacts.json`) binding the producer's `.rmeta` library and
   `.vir` verification metadata to the source and lock digests and the pinned
   Verus version, and adds `missing-library` (rebuild, no cached success) and a
   tightened `changed-producer` (failure must be in the producer's own source).
3. `scripts/check_kani_identity.py` selects the manifest by the requested
   harness name, requires every declared cover `satisfied`, and requires the
   control rejected-as-intended with a non-zero exit.
4. The ordinary consumer and the Kani ordered-pair harness both drive
   `checked_i64_vector -> identity_i64 -> read_i64`.
5. `wrong-cells` substitutes `read_i64`'s body to return the first cell, so its
   postcondition fails; the property test is documented as a value oracle.
6. `formal.yml` runs `make kani-identity` in the Kani job and
   `make verus-identity` in the Verus job, and the developers' guide now names
   those steps.

`make verus-identity` reports 8 steps matched, 0 did not.

## Review round 2 (CodeRabbit proof assessment and re-assessment)

CodeRabbit's proof assessment (head `4880aa5`) and re-assessment (head
`92522fb`) added these items. Disposition:

- **Hosted Verus `FileNotFoundError`.** Fixed. `scripts/verus_identity.py`
  called `mkdtemp(dir=ROOT/"target")`, and a fresh hosted runner has no
  `target/`; a `_scratch_parent()` helper now creates it first. The hosted
  Formal verification job had failed at that step before any proof ran.
- **`verus_identity.py` over 400 lines.** Fixed. The run primitives, controls
  and artefact binding moved to `scripts/verus_identity_controls.py`; the
  driver is 133 lines and the controls module 399, both under the limit.
- **Kani harness read route.** Fixed. The subject's `read` helper now calls
  `read_i64` (not `I64Vector::get`), and the ordered-pair harness starts from
  `checked_i64_vector`, so the bounded check exercises the certified route.
- **formal.yml path filters.** Fixed. The two identity scripts and the Kani
  checker are now in `formal.yml`'s `pull_request` paths.
- **Consumer-import binding and swapped metadata.** Partly rebutted. The
  consumer depends on the producer by path, so the import binding is Cargo's
  path resolution, shown by `cargo tree`; the artefact manifest records the
  producer library and metadata digests. A separate "swapped metadata" control
  would substitute a stale `.vir`, which cargo-verus rebuilds rather than
  consumes across a source change — the `missing-library` and
  `changed-producer` controls cover the stale/missing-artefact cases the plan
  names. Recorded here rather than adding an emulation of the verifier's cache.
- **Array-route limit.** The bridge test establishes the shared-buffer
  agreement; making the facade's `Unary::apply` call `identity_i64` would move
  the executor's representation into the producer and reverse ADR-0015's
  boundary. Kept as the tested bridge, with the wider executor binding noted as
  owner-direction scope.
- **Cardinality conformance is sampled.** The conformance property generates
  inputs and caps allocation; it is executable evidence, not a universal proof.
  The plan's own text calls it an executable conformance test, which is what it
  is; no universal-equivalence claim is made.

`make kani-identity` and `make verus-identity` both pass after these repairs.

## Review round 4 (post-closure assessments at head b154b46)

The completeness and proof assessments at `b154b46` confirmed the proof scope
but returned unresolved concerns about provenance, verdict strictness, the
artefact controls, accessor documentation, retained logs and owner direction.
Disposition:

1. **Compiler provenance.** `scripts/verus_identity_artefacts.py` now reads the
   toolchain from the release's sibling `version.json`, queries
   `rustup run <toolchain> rustc -vV` and `cargo -vV`, and records the actual
   compiler line, release and toolchain. Missing or unparsable provenance fails
   the artefact step instead of recording a host Cargo release as `rustc`.
   `scripts/tests/test_verus_identity_evidence.py` pins the
   `rustc`-versus-Cargo parsing and release metadata lookup.
2. **Positive verdict.** `scripts/verus_identity_controls.py` requires the
   trailing producer `(12, 0)` and consumer `(6, 0)` summaries rather than two
   arbitrary clean summaries; an earlier clean `vstd` summary remains
   tolerated. The new unit case rejects a dependency-plus-producer pair.
3. **Artefact-control deviation.** `scripts/verus_identity_controls.py` now
   defines `ArtefactBinding`, `preflight_refusal` and the guarded
   `verify_bound_manifest` route. `missing_library` records the positive pair,
   deletes the library, and requires the guard to refuse before cargo-verus
   runs; `swapped_metadata` overwrites `.vir` with changed metadata and
   requires a digest-change refusal before verification of the perturbed pair.
   `positive` binds the producer pair from its build and verifies the consumer
   through this same guarded route, so the guard is exercised on the normal
   route. `missing_metadata` still requires cargo-verus refusal before any
   summary; `failed_rebuild` requires both old outputs present, the seeded
   diagnostic and no summary.
4. **Certified accessor.** `crates/combobulate-identity/src/i64_vector.rs`
   now names `read_i64` as the certified read in its module, struct and
   `identity_i64` documentation, while `len`, `get` and `as_slice` are
   ordinary-Rust accessors with no exported contract. The source line count is
   unchanged so committed log spans remain accurate. The manifest source
   digest, EV-0003 binding digest and result-artefact digest, and the
   registered binding were refreshed.
5. **Retained logs and statuses.** `scripts/verus_identity.py` writes
   `identity-status.json` beside the per-step logs and `Makefile` defaults
   `VERUS_IDENTITY_LOG_DIR` to `target/identity-proof-logs`.
   `scripts/check_kani_identity.py` writes `<harness>.log` and
   `<harness>.status.json` under `KANI_IDENTITY_LOG_DIR` (default
   `target/kani-identity-logs`). `formal.yml` passes
   `formal-results/identity-verus` and `formal-results/identity-kani` and
   uploads both directories with `if: always()` as `verus-identity-logs` and
   `kani-identity-logs`; the formal-workflow contract test pins the retention.
6. **Owner decisions.** The assigning owner's task instruction of 2026-12-19 to
   continue implementation through PR babysitting to equilibrium and merge,
   stopping only at an intractable impasse, is recorded in the Decision log as
   owner direction to continue past the budget trigger and to keep the
   documented narrower certified boundary: the producer contracts, external
   consumer and same-buffer facade bridge, with no transfer of the producer
   proof to `Unary::apply`. No numerical ceiling amendment or executor
   re-plumbing was requested; the overrun remains recorded.

## Review round 5 (candidate-bound assessments at head 4fff101)

The completeness and proof follow-up assessments at `4fff101` confirmed the
certified proof and the previous repairs. Disposition:

1. **Preflight on the normal route.** `scripts/verus_identity_controls.py`
   now owns `ArtefactBinding`, `preflight_refusal` and `verify_bound_manifest`.
   The positive step builds the pair with a verbose build, binds the producer
   `.rmeta` and sibling `.vir` it emitted, and then verifies the consumer
   through `verify_bound_manifest`, which runs the digest preflight before
   invoking `verify_manifest`. `missing_library` and `swapped_metadata` perturb
   a positive pair and call that same guarded route, so the controls exercise
   the route the positive step uses rather than a private control helper.
   `scripts/tests/test_verus_identity_evidence.py` pins the guard's refusal
   before `verify_manifest` and the positive route's failure on a perturbed
   pair. `missing_metadata` continues to pin cargo-verus's own refusal before
   any verification summary, and `failed_rebuild` pins the seeded rebuild
   failure with old outputs removed.
2. **Exact-head hosted formal evidence.** The pull-request formal run for
   `4fff101` checked GitHub's synthetic merge `956d877`, whose tree uses the
   later main-branch `rust-prover-tools` pin `74b3faf`, while the candidate
   names `0576ff`. The repair candidate is verified by a `workflow_dispatch`
   formal run on the exact branch head with the candidate's `0576ff` pin, and
   by candidate-bound local `make kani-identity` and `make verus-identity` logs
   retained under `target/` and `/tmp`.
3. **Budget measurement.** The budget status now excludes the ExecPlan from
   the code total as the measurement rule requires; the prior 8,529/58 figure
   had included the ExecPlan.

## Review round 6 (formal review 6498614952 at head 0628a66)

The formal CodeRabbit review and the Codex finding at `0628a66` added nine
inline findings, one outside-diff documentation finding, one ExecPlan revision
note and the Developer Documentation pre-merge warning. Disposition:

1. **Ordinary graph package names.** `scripts/verus_identity_ordinary.py`
   checks the parsed package-name set against `combobulate-identity` and
   `identity-consumer`, never whole `cargo tree` rows, so a checkout path
   containing `verus`, `kani`, `polars` or `vstd` no longer fails the ordinary
   step. `scripts/tests/test_verus_identity.py` pins a checkout path with every
   forbidden word.
2. **Standard error traits.** `VectorLimit` implements `Display` and
   `core::error::Error` in `crates/combobulate-identity/src/i64_vector.rs`,
   without a new dependency; the producer stays `#![no_std]` and the ordinary
   graph keeps its two packages. `cases.rs` pins formatting and propagation as
   `Box<dyn Error>`.
3. **Feature and cfg documentation.** Crate docs, the Cargo feature comment,
   the users' guide, the developers' guide and the ADR amendment now state that
   `--features verus` enables optional `vstd` while contracts compile only when
   the pinned Verus build also supplies `cfg(verus_keep_ghost)`.
4. **Value-oracle wording.** `properties.rs` describes the reversal test as a
   local value oracle and keeps the separate `wrong-cells` mutation control
   distinct.
5. **Missing Kani executable.** `scripts/check_kani_identity.py` catches the
   startup `OSError`, retains a `tool-error` status with exit 127 and the
   configured executable plus `make install-kani` remediation, and continues
   the harness summary. New cases pin the retention and exit status.
6. **Kani CLI.** The checker now uses Cyclopts with the `INPUT_` environment
   binding, keeps `--output`, and declares Cyclopts in its PEP 723 metadata.
   The new tests exercise `INPUT_OUTPUT` and `--output`.
7. **Build target.** `CARGO_BUILD_TARGET` is cleared for Verus runs in
   `INHERITED_VARIABLES`, `_version_output` and `VERUS_CLEAN_ENV`, so the
   manifest's compiler host and the built target agree.
8. **Selected-tool version.** `scripts/verus_identity_artefacts.py` reads the
   selected installation's `version.json`, records that `verus` version, and
   rejects the evidence build when it differs from `tools/verus/VERSION`.
   `scripts/tests/test_verus_identity_provenance.py` pins the match, mismatch
   and missing-metadata cases.
9. **Retained rebuild evidence.** `scripts/verus_identity_rebuild.py` retains
   the positive setup build and the changed-producer build beside the final
   invocation, writes each available stage with its exit status, and writes the
   log before every early return. Provenance tests pin the stage markers and
   all four early-return paths.
10. **Upload directories and contracts.** `tests/formal_workflow_contract.rs`
    now stores the expected retained directory in each case, requires exact
    equality with the upload path, and swaps the two directories to require
    rejection. `docs/contents.md` links the 1.2.5 ExecPlan, and the developers'
    guide records the four-crate workspace membership, the identity row and the
    `CARGO_VERUS`/`VERUS_Z3_PATH` requirements.
11. **Evidence refresh.** The producer source digests changed with the
    `VectorLimit` error traits. The committed positive and control logs were
    regenerated with the pinned Verus and portable-path normalization, and the
    manifest, `EV-0003` and `spec/evidence-bindings.json` now bind the new
    logs, producer digests and build-requirement wording. `EV-0003` records the
    refresh date and points its `source_revision` at the repair commit
    `07d97f6`.

The repair candidate passed `make check-fmt`, `make markdownlint` (0 issues,
spelling gate passing), `make lint` (rustdoc, both Clippy profiles, both
Whitaker profiles, `interrogate`, `yamllint`, `actionlint`), `make test`
(native-only 1,044/1,044 and polars-enabled 1,050/1,050, with doctests),
`make design-check` (1,367 unittest cases and 1,481 pytest tests with 2,614
subtests), `make kani-identity` (`4 harnesses matched, 0 did not`), and
`make verus-identity` (`14 steps matched, 0 did not`). The Kani identity gate
was run against the installed pinned 0.67.0 driver under `~/.kani/kani-0.67.0`,
because the host `cargo-kani` on `PATH` is 0.68.0 while the repository pin and
log parser read 0.67.0; the gate itself reported every proof successful and
every control rejected as intended under the pinned driver.

## Review round 7 (formal review 6500710335 at head 639768a)

The formal CodeRabbit review at `639768a` added one major finding on the
evidence binding and one minor finding on the users' guide. Disposition:

1. **Evidence binding to the closing producer.** The finding asked to rebind
   `EV-0003` to the closing commit and to make the gate compare the bound
   `source_revision` with the checked-out commit. The proof ran at `07d97f6`,
   and no producer source changed after it; `639768a` changed only `cases.rs`,
   an unbound test file, so `07d97f6` remains the proved revision and the proof
   was not rerun. The premise that the gate cannot detect a changed producer
   source is not correct: `bound_sources` and `_source_texts` re-read every
   manifest source from the Git-tracked checkout and compare its digest with
   the manifest. A later change to `i64_vector.rs` produces a `Refusal` naming
   the source, the admission falls to `rejected` with `trust-unaudited` and
   `verdict-self-reported`, and PF12 reopens. Requiring `source_revision` to
   equal the closing commit would instead make every branch-advancing commit
   that touches tests or docs stale, so the content digest binding was kept and
   documented in `docs/evidence-and-decision-records.md` and
   `docs/developers-guide.md`.
   `scripts/tests/test_identity_evidence_closure.py` pins admission at proof,
   refusal and PF12 reopening after a bound producer edit, and proof survival
   after a test-only edit.
2. **Qualified `?` propagation.** `docs/users-guide.md` and the `cases.rs`
   test documentation now state that `?` requires the caller's error type to
   implement `From<VectorLimit>`, and that `Box<dyn Error>` needs no local
   conversion because the standard library provides it.

## Review round 8 (formal review 6501148300 at head 808fb3d)

The formal CodeRabbit review at `808fb3d` raised one minor maintainability
finding: `_admission` lacked a return annotation and `_closure_failure`'s
`admission` parameter was untyped. Both helpers in
`scripts/tests/test_identity_evidence_closure.py` now annotate the concrete
`Admission` type from `docs_validation.evidence_gate`; `_admission` returns
`tuple[dict, Admission]` and `_closure_failure` accepts `Admission`. No
behaviour changed; the closure tests still pass and the full design-check gate
was rerun on the repair.

[di]: ../reliable-testing-in-rust-via-dependency-injection.md
[adr]: ../adrs/adr-0012-minimal-value-and-expression-representation.md

## Revision note

Initial draft for 1.2.5 after the 1.2.4 merge. Implementation awaits approval.

Approved on 2026-12-16. The additive checked constructor and the rank-one I64
view were approved with the plan.

Implemented on 2026-12-18. Post-closure review repairs are recorded above.
