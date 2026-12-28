# 1.2.6. Produce the pinned Polars capability probe and minimal engine report

Status: DRAFT. Owner approval required before implementation.

## Purpose / big picture

A maintainer should be able to run one Rust comparison and tell which engine
ran, whether every cell stayed in position, and which claims the evidence
supports. A build, a Python release, and an empty temporary directory each
leave different questions unanswered. The report must make those gaps visible
before any lowering can depend on them.

## Context and orientation

The planning base is `245aeb76606cecb7b5e23586053956c0ea2e3f42` on `main`.
Start with [contents](../contents.md) and
[repository layout](../repository-layout.md). The following findings apply
there.

- [Roadmap](../roadmap.md) 1.2.6 is open. Both dependencies are complete.
  Task 1.2.1 selected the workspace and profiles. The root manifest already has
  optional Rust Polars 0.55.2, defaults off, `lazy` on. The default facade
  enables macros and Polars. Check the actual lock and resolved feature graph
  on every run. Do not select a new version, repeat calibration or rebuild the
  trust scanner and log parsers from an older unchecked subtask.
- Task 1.2.2 supplies the ordinary native route in `src/expr/mod.rs` and
  `src/plan/mod.rs`. Follow `tests/ordinary_application/copies.rs`. Reuse the
  independence and wrong-result discipline of completed 1.2.3. The four-cell
  witness in `tools/verifier-fixtures/identity-consumer/src/main.rs` is useful
  input. Its separate proof binding cannot substitute for facade execution.
- Tasks 1.2.4 and 1.2.5 are checked. Preserve their cardinality and public
  consumer evidence. The unchecked example and rule replay subitems under 1.2.3
  and 1.2.4 are outside this task. Reuse existing checks where they apply
  without treating those subitems as prerequisites.
- The root test dependencies already cover fixtures, behaviour, assertions,
  snapshots, property tests and structured data. Prefer a private integration
  test under `tests/polars_probe.rs` with sibling modules in
  `tests/polars_probe/`. Keep the admission core free of backend imports.
  Survey existing evidence validators and verifier fixtures for reuse before
  extracting anything. No comparable sequence of approved budget increases was
  established from the indexed history.
- The
  [pinned collection source](https://docs.rs/crate/polars-lazy/0.55.2/source/src/frame/mod.rs)
  checks `POLARS_FORCE_STREAMING` and `POLARS_AUTO_STREAMING` even for an
  explicit in-memory request. Check the locked source and accessible public
  exports before relying on this dispatch. A plan description alone cannot
  witness execution.

## Conformance basis

Use the planning revision above for every local reference. Trace
[terms of reference](../terms-of-reference.md) §6 G1, G2, G6, G7 and G8 through
[technical design](../technical-design.md)
§§10, 17 and 19 and [context](../context.md) C-09. B05 needs positional engine
evidence (M2). B06 needs honest hook dispositions (M3). Both depend on M1
admission. GAP4 is resolved by D16 and
[ADR-0010](../adrs/adr-0010-workspace-crate-boundaries-and-build-profiles.md).
GAP8 remains open for unmeasured benefits. Use
[ADR-0009](../adrs/adr-0009-proof-first-policy-and-evidence-gate.md) for proof
status and trust, and [references](../references.md) for dated upstream leads.
Preserve the recorded refresh gap.

Use the [language reference](../language-reference.md) for cell semantics, the
[developers' guide](../developers-guide.md) for profiles and proof runners,
[fixture guidance](../rust-testing-with-rstest-fixtures.md) and
[dependency injection](../reliable-testing-in-rust-via-dependency-injection.md)
for tests, and the
[refactoring guide](../complexity-antipatterns-and-refactoring-strategies.md)
to keep parsing, policy and execution separate.

Use `execplans` to maintain this record, `codegraph-mcp` for exploration,
`rust-router` for Rust decisions, `kani` and `verus` for proof work and
`firecrawl-mcp` for upstream gaps. All four requested technical skills were
available. CodeGraph supplied the indexed tree evidence. Firecrawl retrieved
the versioned crate source when the rendered API build was unavailable.

## Constraints

Only this plan changes before approval. Preserve the roadmap checkbox. After
approval keep this an evidence fixture. No macro syntax, array API, production
executor, public backend types, general reference interpreter, feature
expansion, plugin, optimizer, benchmark, persistent report protocol, sandbox
service or release work. Leave lowering, hook adoption and operational spill
policy to 4.2.1–4.2.5. Do not reopen shared-kernel or consumer proofs. Do not
declare the phase gate passed from this report alone.

## Verification plan

### Abstract model and provisional obligations

Define a claim by ledger ID, operation, input domain, locked Rust package and
source, resolved features, target, requested and observed engine, ordering,
numeric, null and failure rules, registration, attribution and I/O policy. Two
observations with different keys cannot corroborate each other. Treat evidence
as a set of independently witnessed facts about one key. Define required facts
from the ledger refusal rule before collecting observations.

For each of PC01 through PC09 in
[the capability ledger](../../spec/backend-capabilities.json), report exactly
one disposition with a reason, evidence reference and remaining refusal. Use
the ledger's actual probe and refusal text as the checklist. Reject duplicate,
missing, unknown or mismatched IDs before any positive decision.

- **Documented** means an upstream statement alone, including Python-only
  leads. **Unsupported** requires positive evidence of an absent interface,
  excluded feature or incompatible semantics on this profile.
- **Tested** requires a successful pinned Rust observation for the entire
  stated claim, matching expectations and a discriminating negative control.
  Narrow observations belong alongside a broader inconclusive row.
  **Inconclusive** covers ambiguous, conflicting, stale, partial or failed
  measurements. A failed build never establishes absence on its own.

Separate status from permission. For a well-formed request the independent
oracle admits evidence exactly when every required fact has a matching positive
witness, the row is tested and no refusal applies. A strict request also needs
enforceable controls covering this operation and isolation scope. Neither a
process setting in a shared executor nor an observed lack of spills supplies
that fact. This decision describes evidence sufficiency only. No production
route becomes enabled.

Represent a normalized row as finite tags and flags. One flag corresponds to
one checked fact, never a caller-supplied “eligible” bit. Invalid raw inputs
must fail before conversion. Provisional proof obligations follow.

- **A (M1)**. For every representable row and request, executable acceptance
  implies all independently specified requirements, and a complete,
  uncontradicted witness is accepted. With fixed requirements and refusals,
  removing positive facts cannot create permission. Show this by following each
  policy case and relating each guard to its required fact. In particular a
  release-only record cannot satisfy the Rust witness. A synthetic fully scoped
  strict witness and its single missing control challenge vacuity.
- **D (M1)**. For one selected ID among nine, dispatch reads only the
  corresponding evidence or refuses. No other slot may rescue a refusal.
  Exercise each selected position with distinct sentinel facts, including first
  and last. Reject a mutant that consults a neighbouring successful row.
- **P (M2)**. For a dense rank-one array of shape `[n]`, cells have rank zero,
  shape `[]` and non-null signed I64 values. Identity preserves length, dtype
  and each pair `(i, x[i])` for `0 <= i < n`. The literal oracle for
  `[7, -3, 7, 0]` is `[(0, 7), (1, -3), (2, 7), (3, 0)]`. Also require typed
  `[0]` with no cells and `[1]` with one minimum I64. Neither is a scalar.
  Wrong rank, mismatched extent, null, cast, missing or repeated index,
  reordered result and engine failure must give distinct, inspectable failure
  reasons with the offending position where available. Never repair order,
  infer correspondence by name, or retry on native.
- **S (M3)**. A control observed in one process gives no evidence about
  another query's isolation. Record per-query, per-engine, process-global,
  external or unknown scope separately for each control. Global or unknown
  scope cannot discharge per-query strictness.

### Verification methods and trust

Use Verus for A on the same executable decision body used by Rust. Express the
independent requirements as membership in a specification set. Prove both
directions and weakening for arbitrary facts using case analysis and set
inclusion. No imported eligibility predicate as a premise. Use Kani for D over
the actual fixed dispatch with symbolic selector byte, all nine slot decisions
and both strictness states. Check invalid selectors too. Prefer direct indexing
after validation, retain unwinding checks and justify any loop bound from the
nine slots. Require satisfied covers for success, ordinary refusal, strict
denial, invalid input and selection of each slot.

Trust the pinned tools, platform process isolation, locked source dispatch and
truthful observation inputs conditionally. Test parsing, flag derivation,
proof-to-binary wiring, P and S through Rust. Neither verifier establishes
third-party behaviour, host cleanup or formatted output. Use no assumptions,
admissions, trusted bodies or mirrored proof-only implementations to bridge a
gap. Defer solver details until actual conditions exist.

## Plan of work and milestone acceptance

The commands below run from the root after approval. Targets prefixed
`make probe-` are proposed additions, with their contracts specified here. For
each milestone, first run the applicable existing baseline gates. Write the
failing case before its implementation, show the intended semantic failure,
then make it pass and refactor. Missing targets, setup failures, timeouts and
filtered suites do not count. Finish each milestone with the common gates below.

### M1. Admit evidence before running Polars

Read the ledger and freeze a reviewable nine-row requirements table from its
IDs, sources, probes and refusals. Compare with §19. Keep the table private to
the fixture and validate exact coverage independently of iteration order. Use
the existing test and verifier conventions to share the decision source with
dedicated targets. Do not link the Polars dependency into either proof. Record
any change to the proof boundary in the design before proceeding.

Run these checks in sequence.

```bash
make check-build-tools
cargo tree --locked -e features -i polars
cargo test --locked --no-default-features --test polars_probe admission
make probe-verus
make probe-kani
```

Expect the locked 0.55.2 lazy route and non-zero passing test counts. Use
`rstest` tables and `googletest` matchers for all dispositions, a positive
ordinary witness, strict denial, Python-only, stale target, wrong feature,
wrong engine, missing control and each malformed inventory. Use `proptest` for
permutations and single-row replacement against an independent keyed lookup.
Record seed, case count and class coverage, with named boundary examples so no
filtering can lose a class.

Wire the two new targets to the pinned runners following `make verus-kernel` and
`make kani`. Require named A proofs with zero errors and D harnesses with
every required cover satisfied. Record versions, target, solver, bounded
domain, trust audit, exact source revision and raw logs under ADR-0009. Check
the existing evidence parsers before assigning status. Temporarily remove the
Rust witness guard and misroute D separately. Require the relevant proof
failure and counterexample respectively, restore each mutation and rerun clean.
Stop before any backend observation on failure. This plateau leaves a verified
private decision with synthetic tests only.

### M2. Execute and distinguish both routes

Gate the backend module on `feature = "polars"`. Follow
[ADR-0013](../adrs/adr-0013-independent-reference-oracle-and-route-identity.md).
Construct the ordinary facade identity expression, prepare with
`NativeExecutor::sequential()`, capture `PreparedPlan::route()` and execute.
Compare against P independently of the test-only scalar reference crate. Do not
add Polars to that crate or implement a second native executor.

In a fresh child of the compiled test executable, construct an in-memory frame
with original ordinals, values and a sentinel column. Project ordinals and
aliased values, dropping the sentinel. Call
`LazyFrame::collect_with_engine(Engine::InMemory)` through the public crate.
Require a single collected frame, changed schema and actual rows. Capture the
call branch, request, resolved features, absence of both override variables and
successful return. Relate this trace to the locked source's single-sink
dispatch. Report the engine as established by this conditional evidence,
separately from any direct runtime telemetry. If the branch cannot be
distinguished, fail M2. Never substitute automatic collection or a label copied
from configuration.

Use a child-only environment allowlist at launch. Inject any configuration
lookup at the composition boundary. Run the exact child test via the current
test executable, with a unique completion record so zero matches fail. No
nested build, installation or download in tests. Bound each child to 30 seconds
including termination and reaping, reserving five for cleanup, and limit
captured streams to 1 MiB total. Kill and reap only owned children on overflow
or timeout. Use fresh private directories below `target/`, capability-relative
access and cleanup guards. Preserve failure and cleanup outcomes together.
Never change parent globals.

```bash
cargo test --locked --test polars_probe positional -- --nocapture
make probe-polars
```

The proposed second command runs the same locked default-profile Rust fixture
and emits the route comparison. Exercise both real routes end to end using
`rstest-bdd` scenarios in `tests/features/polars_probe.feature`. Cover P, the
projection schema and explicit refusal of automatic execution. Seed a swap of
rows zero and two after collection, leaving the equal values intact. Require
the ordinal check to fail. Also inject a native fallback with correct values, a
wrong value, missing completion, override marker and failed child. Require the
corresponding route, data or process error. Use `pretty_assertions` for ordered
diffs. Retain the successful trace and the controls. Stop if the public pin
cannot deliver an explicit engine.

### M3. Publish the evidence and its limits

Extend the same runner with a separate report command. For each ledger entry
record dated upstream evidence, exact Rust surface and attempted probe,
fixture, expectation, observation, status, control, scope and refusal. Exercise
each claimed capability. Check §19 opportunities against actual ledger entries,
including ordering, nested empty versus null, zero width, extension metadata,
coercion, dtype planning, deterministic callbacks, guarded failures and
physical attribution. Where a hook is unavailable, record the specific missing
contract. Never emulate it or promote a skipped test. Leave benefit comparisons
and adoption decisions open.

Inspect the pinned control surfaces for permission, location, quota, cleanup,
cancellation and error handling. For each available setting compare a clean
child with a separately configured child and a fresh clean repeat. Record
read-back, operation, engine, effects, exit and cleanup. Where possible vary
one query or engine inside the configured process to distinguish scopes. Use
only bounded, explicitly permitted scratch. No forced memory pressure. An
enforceability claim needs positive spill evidence plus an exercised denial or
quota failure under comparable conditions and documented scope. If unavailable,
leave strict and quota requests refused. Simulate cleanup, timeout and quota
failures at the owned boundary and label them synthetic.

```bash
cargo test --locked --test polars_probe report
make probe-polars-report
make probe-polars-report
```

Require nine unique dispositions in canonical order, successful M2 traces, S
observations and explicit limitations. Fail the command on malformed evidence,
missing mandatory execution, leaks or contradictions. A reasoned inconclusive
optional finding is valid. Compare normalized repeated reports. Use `insta` for
stable status and refusal variants with independent semantic checks. Omit
timestamps, paths and volatile host fields from snapshots only. Review diffs
before accepting. Keep raw logs with the run.

Write the reviewable result to `docs/polars-capability-report.md`, linked from
the contents and technical design. Retire stale “not run” statements only for
exercised claims, reconcile the ledger within its existing schema and preserve
historical provenance. Document private interfaces, proof bindings, refusal
rules and reuse limits in §§10, 17 and 19 and commands, flags, backend, linker
and isolation practice in the developers' guide. Follow the
[style guide](../documentation-style-guide.md). Reference a new ADR for a
substantive approved change. A consumer-visible change would require fresh
approval and [users' guide](../users-guide.md) updates. Mark only 1.2.6 done
after the evidence passes, then gate the final diff.

## Concrete steps and common gates

Run in Bash with a fresh log directory per candidate. Prefix each command above
with `record` in the same shell. Preserve both command and logging failures.
Capture expected failures separately and inspect their reason.

```bash
set -euo pipefail
logs=$(mktemp -d /tmp/combobulate-126.XXXXXX)
record() {
    local log
    log=$(mktemp "$logs/run.XXXXXX")
    printf '%q ' "$@" > "$log"
    printf '\n' >> "$log"
    "$@" 2>&1 | tee -a "$log"
}
record git rev-parse HEAD
record git status --short
record make fmt
record make check-fmt
record make lint
record make test
record make markdownlint
record make nixie
record git diff --check
```

Use the repository gate runner sequentially. Run formatting before final
evidence and repeat affected checks after edits. Expect zero exits, no warnings
or unreviewed changes. Formatting checks both Rust workspaces and Markdown.
Lint prepares dependencies and the UI binary, checks workflows, then runs
Rustdoc, Clippy, Whitaker and Python coverage of docstrings. Tests prepare the
UI binary and run workspace suites and doctests separately for native-only and
Polars-enabled profiles. Markdown lint includes spelling. The proof and host
commands are additional. Confirm the native graph remains free of Polars with
`cargo tree --locked --no-default-features -e normal`. Run `make test-profiles`
for the two single-feature build contracts.

At each boundary review the complete diff, bindings and assumptions against the
assigned obligations. Record candidate, command, status, logs and remaining
gaps. Commit and push gated checkpoints with the repository's CI skip marker
only between milestones. Require hosted build-test on milestone heads. Bind
published evidence to the exact tested source and distinguish any later
documentation-only commit.

## Tolerances (exception triggers)

Against the approved starting commit, use `git diff --cached --numstat "$base"`
after staging all intended files, with `base` set to that commit. Count
additions minus deletions by whole file, excluding only ExecPlans. Proposed
independent ceilings follow.

- Code including tests, verifier sources and Make logic: 1,600 net lines
  (500 admission and proof, 800 execution and tests, 300 contingency).
- Configuration including declarative manifests, lockfiles and ledger:
  250 net lines (180 expected, 70 contingency).
- Documentation including report and guides: 450 net lines (350 for nine
  findings and guidance, 100 contingency). Count test snapshots as code.

Keep code files within 400 lines. Stop before exceeding a ceiling, adding a
dependency, changing a pin, expanding privileges or weakening a proof. Record
options and consequences, mark BLOCKED and obtain owner approval. No category
can subsidize another.

## Risks

A mismatched lock or stale claim can invalidate downstream decisions. Check the
ledger and source bindings before reusing any observation.

## Idempotence and recovery

Feature unification or ambient settings can invalidate a trace. Discard stale
evidence and repeat from the affected milestone. Keep mutations in disposable
copies and retain failed logs. Revert dependent commits newest first without
rewriting history. Withdraw affected claims and reopen the roadmap item if
evidence is invalidated. Preserve unrelated work and never delete another
process's scratch. No owner-only host run is required. Only the owner approves
implementation, deviations or additional I/O authority.

## Progress

- [x] 2026-12-28 02:48 UTC. Confirmed branch, base and prerequisites.
- [x] 2026-12-28 02:48 UTC. Completed Wyvern and expert design review.
- [ ] Obtain explicit owner approval.
- [ ] M1. Establish admission and dispatch evidence.
- [ ] M2. Demonstrate forced execution and positional agreement.
- [ ] M3. Deliver all nine findings and reconcile documentation.

## Surprises & discoveries

CodeGraph indexed the design's PC01–PC09 inventory but returned no sections for
the JSON ledger. Validate exact per-ID mappings in M1 before probing. The
engine override paths make a fresh process necessary even for M2.

## Decision log

2026-12-28. Separate measured status from permission and use independent
ordinals. Review exposed two false positives, namely a successful query without
enforceable isolation and equal values hiding a permutation.

## Outcomes & retrospective

Planning only. No engine result, proof, spill guarantee or roadmap completion
is claimed. Record measured limitations and remaining work here at closure.

## Revision note

2026-12-28. Initial draft incorporates the review controls and isolates backend
execution from the proof of evidence admission.
