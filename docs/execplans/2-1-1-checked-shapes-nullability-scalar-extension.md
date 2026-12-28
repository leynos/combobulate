# 2.1.1 Check shapes, nullability, scalar extension and explicit broadcast

Status: DRAFT (awaiting explicit owner approval).

Branch: `2-1-1-checked-shapes-nullability-scalar-extension`.

Roadmap item: [2.1.1](../roadmap.md) under readable numeric pipelines.

## Purpose / big picture

A consumer can count cells today. After this change a consumer can also
validate the shape and validity of real values and ask which cells pair up
before performing any work. A two-row column and a three-element row fail
ordinary agreement. Explicit broadcast produces six pairs in a predictable
order. A null scalar stays null when extended. An impossible shape fails before
allocation or evaluation. These behaviours supply the V2 witnesses for bets B01
and B03 without claiming the whole numeric pipeline gate.

## Constraints

Only this living plan changes during planning. Keep the roadmap open. The owner
alone approves execution, any change to the proposed public contract, and
exceptions below. The action is to reply “Approve the 2.1.1 ExecPlan and
proceed”. Record that decision and change status to APPROVED before
implementation. Neither a draft pull request nor green checks grant approval.
No manual installation or privileged action is currently required of the owner.

Preserve existing constructors, errors, feature profiles, checked cost rules and
`comb!` notation. No alternative language, macro grammar, new numeric verb,
static admission change, cast, reduction, rank application, general indexing,
stride or byte calculation, views, segmented storage, axis-name alignment,
solver for symbolic dimensions, rendering or backend lowering. Keep unknowns
visible for residual checks. Do not select a scalar-only proof build to avoid
unsupported paths. Keep completed plans and accepted architecture decision
records (ADRs) intact. Limit code files to 400 lines.

## Context and orientation

The planning base is `origin/main` at
`245aeb76606cecb7b5e23586053956c0ea2e3f42` (identity consumer, #147). Start at
[contents](../contents.md) and [repository layout](../repository-layout.md).
The kernel in `crates/combobulate-kernel/src/cardinality.rs` already owns
`checked_cardinality`, `checked_cardinality_within` and `CardinalityFailure`.
Follow the wrapper in `src/cardinality.rs`, the scalar and empty kernel tests,
`tests/cardinality/bdd.rs` and the separate cardinality compile-fail gate. Keep
`Array::from_i64` rank one even for one element. Reuse the external identity
conformance pattern in
`crates/combobulate-identity/tests/collection_identity/conformance.rs`. That
consumer establishes a narrower contract than general shape agreement.

## Conformance basis

Use the base revision above for all linked documents. Map
[terms of reference §6](../terms-of-reference.md) goals G1, G2, G4, G7 and G8
through [roadmap §2.1](../roadmap.md) to M1–M3 below.
[Technical design](../technical-design.md) §§4–5 govern visible shape and
agreement, §6.1 governs validity, and §§14 and 17 guide verification and public
boundaries. Check the [language reference](../language-reference.md) including
V018–V023 for predicate semantics. Consult [context](../context.md) and
[references](../references.md) for rationale. An analogy to another array
language cannot authorize implicit broadcasting.

Use the [developers' guide](../developers-guide.md) for project conventions.
Follow the [fixture guide](../rust-testing-with-rstest-fixtures.md) for setup.
Consult the
[injection guide](../reliable-testing-in-rust-via-dependency-injection.md) for
pure inputs. Apply the
[refactoring guidance](../complexity-antipatterns-and-refactoring-strategies.md)
to keep responsibilities small. Follow the
[documentation style guide](../documentation-style-guide.md). Keep this plan
current using `execplans`. Use `codegraph-mcp` for exploration, `rust-router`
and `rust-verification` to choose techniques, `verus` and `kani` for proof work
and `firecrawl-mcp` for external tooling gaps.

## Verification plan

### Abstract model and independent examples

A concrete visible shape S is an ordered finite sequence of natural extents.
Rank is its length. Cell-internal coordinates are excluded. Here one cell holds
one signed 64-bit integer (I64) with a separate validity bit. A scalar has one
coordinate, the empty tuple. An empty axis gives no coordinates. Logical order
is lexicographic with the last axis varying fastest. Define C(S) as the number
of tuples with each coordinate below its extent. The machine bound M is
`usize::MAX`. Shape admissibility requires representable extents and C(S) at
most M. Storage and allocation limits remain separate.

Ordinary agreement requires equality or a rank-zero operand, with the
non-scalar shape prevailing. For explicit `broadcast(f)`, align trailing axes,
treating missing leading axes as ones. Each pair must be equal or contain one.
The result takes the common extent or the other extent when one is singleton.
Validate every axis even if one is empty. Project a result tuple by dropping
padding and taking zero on singleton axes, retaining the other coordinates.
Projection to a scalar always gives the empty tuple. These examples are
hand-derived oracles for both operand orders.

- `[]` has rank zero and count one. `[0]` has rank one and count zero.
  `[1]` is a vector. `[]` with `[0]` yields `[0]` with no cell reads.
- `[M,2,0]` and every permutation count zero. `[M,1]` counts M.
  `[M,2]` overflows. Use metadata alone for extreme sizes.
- `[2,3]` with `[2,3]` retains both axes. `[3]` with `[2,3]` fails by
  default and explicitly gives `[2,3]`. `[2]` with `[2,3]` fails either way.
  Equal totals `[2,3]` and `[3,2]` never imply agreement.
- `[0]` with `[1]` explicitly gives `[0]`. Reject `[0]` with `[2]` and
  `[0,2]` with `[1,3]` even explicitly. Broadcasting `[M,1]` and `[1,2]`
  overflows only at the output.
- `[2,1]` holding `[10,20]` and `[1,3]` holding `[1,2,3]` fail by default.
  Explicit `[2,3]` pairs are `(10,1),(10,2),(10,3),(20,1),(20,2),(20,3)`. With
  validity `10` and `101` (one means valid), strict pair validity is `101000`.
  Invalid payloads are unobservable. A scalar with validity `0` extended over
  three cells gives `000`. An absent mask means non-nullable. A present
  all-valid or empty mask retains nullable capability. Require exactly C(S)
  payloads and, when present, exactly C(S) bits. Reject short and surplus
  inputs, including a bit on an empty vector.

Null is validity metadata independent of numeric value, including any future
NaN. For strict operations output capability is the disjunction of input
capabilities and validity is the conjunction at projected coordinates.
Comparisons propagate unknown. Operation-specific policies such as three-valued
Boolean logic remain with their operations.

### Invariants and provisional lemmas

M1 must establish these statements in Verus from the tuple definition and axis
relation for arbitrary finite ranks. No new axioms. Trust the pinned verifier,
its reviewed standard library contracts and solver. Inventory transitive trust,
termination and machine conversions. Forbid assumptions, admissions, external
proof bodies, unchecked casts and weakened claims.

1. Decomposing tuples by the first axis yields the product of extents with
   empty product one. A zero anywhere annihilates it. For positive factors each
   prefix product is bounded by the total. Thus a zero scan followed by checked
   multiplication returns the exact count iff it fits and reports overflow iff
   it exceeds M. Relate each machine extent and each successful intermediate
   value to its natural value in order.
2. Prove the inference algorithm succeeds exactly for compatible inputs
   with representable output, and distinguishes incompatibility from overflow.
   Derive uniqueness, symmetry of shape, preservation of axis order and maximum
   rank from per-axis choices. Ordinary success implies identical explicit
   shape. Prove rejection from a conflicting axis independently of the
   existence of output tuples.
3. For each admitted tuple prove both projections are in bounds, reproduce
   unchanged coordinates and exchange under operand swap. Derive scalar reuse
   and preservation of equal shapes. Supply concrete witnesses for each outcome
   above to guard against empty premises.

These are semantic obligations. Choose induction, triggers and auxiliary lemmas
only when verification conditions are known. Verify the executable kernel
directly where supported. If the runner separates model and Rust, prove the
algorithm refines the relation, document the remaining translation gap and
exercise that exact production path in M2 and M3. Source identity and sampled
tests alone cannot prove equivalence. Use conventional tests for mask plumbing,
error rendering, facade conversions and feature wiring.

[unwind]: https://model-checking.github.io/kani/reference/attributes.html

## Interfaces and dependencies

The following names are proposals for approval. First trace the existing
facade, kernel, reference operands, failure conversions and callers with
CodeGraph. Reuse equivalents. Keep the kernel pure and expose additive fallible
operations through the existing library root.

- `Shape::new(&[usize])` validates ordered extents and caches the checked
  count. Expose rank, extents and count. Keep construction private behind
  validation. `agree(&Shape, &Shape)` and `broadcast(&Shape, &Shape)` return a
  checked agreement or typed failure. Expose the result shape and how each axis
  maps to each operand (absent, repeated or retained). The public consumer can
  reconstruct pairs without private indexing.
- Add a checked shaped I64 input route alongside `Array::from_i64`, taking
  extents, values and optional Boolean validity. Preserve the existing dense
  route and its observers. Keep invalid payloads inaccessible on the new route,
  for example through a distinct checked binding over the existing array with
  private fields and a logical iterator of optional cells. Expose shape and
  declared nullability. Avoid parallel storage. Reference tests apply the
  agreement to these inputs. No general view API.
- Validate the left binding then the right, each in count, payload length,
  validity length order. With valid inputs report ordinary non-scalar mismatch
  or the first conflicting explicit axis from the left (zero-based result axis,
  both extents), then output count overflow. Carry expected and actual lengths,
  operand context where available and existing cardinality causes. No panic,
  truncation, partial result or cell evaluation on failure. An empty output
  still has a schema.

Use existing dependencies first. Authorize `googletest` and `pretty_assertions`
as development dependencies with caret requirements. Use `rstest`, `rstest-bdd`,
`proptest` and, for stable diagnostic variants, `insta`. Check workspace
versions and lockfiles before adding anything. No new runtime dependency or
published crate. Keep fixtures local unless two callers need them. Record the
kernel's ownership, allowed facade and reference callers, and fixture reuse
rules in the developers' guide.

## Plan of work and acceptance

After approval, verify the baseline and run the applicable clean checks below
before edits. For every milestone start with a failing example or proof
obligation, confirm its intended failure, make the smallest change that passes
and refactor under the same checks. Keep failing experiments local. Each
milestone ends with its named evidence and the common gates. Update this record
at each checkpoint with timestamps and results.

### M1. Establish the mathematical contract

Write the tuple relation, concrete witnesses and theorem statements before
executable changes. Inspect the cardinality proof inventory behind
`scripts/verus_kernel.py`. Reuse applicable verified results and discharge the
remaining obligations above in the same verification route. Extend the proof
selection and its contract tests so missing files, stale outputs, a dropped
theorem or a silently skipped feature fail closed. Keep calibration separate.
Record the representation and trust boundary in the technical design. Run
`run m1-kernel make verus-kernel` with the full selection, including the new
proofs, and `run m1-calibration make verus`. Require non-empty expected proof
counts, zero errors and reviewed trust, using `--no-cheating` where supported
by the pin. Temporarily replace singleton selection with maximum in the
verified algorithm. The zero/one witness must break verification. Restore and
repeat cleanly before M2.

### M2. Check the shipped machinery

Add kernel `rstest` tables from the examples and a small independent oracle
that enumerates tuples and compatible axis choices. Extend the existing count
path only where a failing case demonstrates a gap. Implement checked agreement
and projection metadata, then bind the real code into
`tools/verifier-fixtures/kani-kernel`. Use the existing pinned runner,
inventory and mutation infrastructure. No copied checker. Add harnesses behind
`cfg(kani)` and document the following proposed bounds.

- `shape_count` covers lengths 0 through 3 with extents from
  `{0,1,2,M/2,M/2+1,M}`. Compare every outcome with an independent oracle that
  detects zeros first and checks the remaining budget by division. Add a
  two-axis harness with one unrestricted `usize` and partner 2 for the exact
  threshold. Cover both sides, zero in each position, scalar, positive success,
  overflow and overflow before a later zero.
- `shape_agreement` covers independent ranks 0 through 2, extents
  `{0,1,2,3}` and both modes. Assert complete results including failures. Cover
  equality, both scalar directions, left and right singleton, incompatible
  empty, ordinary rejection and trailing padding. Add concrete output overflow
  and zero-output witnesses using M. Start with unwind 4 per loop and keep
  unwinding assertions enabled. Check the actual target width, loop bounds and
  reachable library loops.

Run `run m2-verus make verus-kernel`, `run m2-smoke make kani` and
`run m2-full make kani-full`. Require every named harness selected, every
required cover `SATISFIED` and no failed or unsupported obligations. Keep the
existing expected mutation rejection distinct from clean checks. Measure peak
memory and wall time before widening. Use the
[Kani attribute reference][unwind] for the scope of unwinding. Record bounded
evidence separately from M1.

### M3. Demonstrate the public contract and close V2

Extend the route checks in `tests/semantic_examples/differential.rs` and
`tests/semantic_examples/report.rs`. Use the language reference §8 ordinary
addition failure and explicit `[8,3]` broadcast as independent shape
expectations. Require the report to identify distinct production and reference
routes. Reject a substituted reference route. Run
`run m3-routes cargo test the_production_route_agrees_with_the_reference` and
require the named test to execute and pass. Limit new comparisons to shape and
validity where the arithmetic verb remains deferred.

Add `tests/shape_agreement.rs` with a public-only consumer and
`tests/features/shape_agreement.feature` with `rstest-bdd` scenarios for
ordinary scalar reuse, explicit column/row pairing, null scalar, zero reads for
empty results, bad lengths and incompatible non-scalars. Bind scenarios in the
integration target. Drive the facade and reference pairing with the same
examples. Check exact order, swapped operands, multiple conflicts, error
priority, all-valid nullable inputs and invariance under changes to masked
payloads. Use `googletest` matchers for error variants and `pretty_assertions`
for ordered results with diagnostic messages. Pair focused `insta` snapshots of
stable public diagnostic variants with field assertions. Review every diff and
exclude paths and payloads.

Generate ranks 0 through 5 and extents 0 through 4 with `proptest`. Compare
both modes against the independent enumeration, including incompatible pairs,
projection bounds, symmetry and cardinality. Retain shrunk regressions. Run
`run m3-public cargo test --test shape_agreement` and require non-zero
scenario, property and consumer counts. Verify the old consumer with
`run m3-identity make verus-identity` and `run m3-bounds make kani-identity`.
Repeat M1 and M2 checks on the final candidate. No new syntax or compile-time
rejection is proposed. Retain the existing compile-fail gate.

Seed one production fault at a time in a disposable copy of the clean
candidate. Return prefix overflow before examining a later zero, use maximum
for singleton broadcast, then skip conflicts after an empty axis. For each run
`run fault-kani make kani` and
`run fault-public cargo test --test shape_agreement` with unique log labels.
Require a counterexample and public assertion for the corresponding `[M,2,0]`,
`[0]` versus `[1]`, or `[0,2]` versus `[1,3]` witness. Capture the patch and
failure location. A build error, unrelated failure, timeout or absent test is
inconclusive. Restore each patch before the next and repeat both clean commands
on the unchanged candidate.

Update [users' guide](../users-guide.md) with runnable examples, errors,
compatibility and maintained translations. Update component architecture,
technical design and developers' guide with interfaces, proof limits, harness
inventory, reuse and commands. Record substantive changes in a linked ADR
following the style guide. Reconcile all upstream decisions before closure.
Mark only 2.1.1 complete once all accepted evidence exists, then validate the
final diff and record the result here.

## Concrete steps and common gates

Run from the repository root in Bash. Give every invocation a distinct label,
including repeats. Save logs outside the tree. Capture a failed control in an
explicit conditional and inspect its log before continuing.

```bash
set -euo pipefail
logs=$(mktemp -d /tmp/combobulate-211.XXXXXXXX)
run() {
    local label=$1
    shift
    "$@" 2>&1 | tee "$logs/$label.log"
}
run format make fmt
run formatting make check-fmt
run lint make lint
run tests make test
run markdown make markdownlint
run diagrams make nixie
run whitespace git diff --check
run staged git diff --cached --check
```

Use the repository's `scrutineer` for sequential gates. For planning only run
the formatting, Markdown, diagram and whitespace checks. For each
implementation milestone run all commands above. Expect zero exit and no
unintended formatting changes. Formatting checks both Rust workspaces and
Markdown. Lint prepares dependencies and the user interface gate, checks
Rustdoc, Clippy, Whitaker and Python. Tests prepare the gate, run workspace
tests and doctests for native-only and Polars-enabled profiles. Markdown
includes spelling. Warm nested builds before timed tests and keep them offline.
Preserve compiler admission and shared caches.

Proof runs need a provisioned host with pinned tools and solver. Check
`make check-build-tools`, the repository pins and installed proof versions
before starting. Run proofs separately from ordinary gates. Record commit,
working diff, configuration, target, tool versions, selected claims, logs,
covers and mutation outcomes in the execution record or pull request. A queued
build or skipped job is incomplete. Check the hosted `build-test` and
applicable formal jobs on the published revision. No manual Act run or release
is required.

## Tolerances (exception triggers)

The survey above spans the kernel, facade, reference path, verifier fixtures,
runner contracts and public consumers. The
[1.2.5 record](1-2-5-export-collection-model-and-verified-dependency.md)
reports original churn ceilings of 1,600 code, 800 configuration and 400
documentation lines across 24, 8 and 8 files. Actuals reached 7,781/57, 617/18
and 729/9 respectively. No separate numerical amendment was found. Proof
integration and evidence tooling warrant explicit contingency here. That
history grants no increase during execution.

Proposed cumulative ceilings include contingency. Allow 4,000 code lines plus
1,500 for proof binding and controls across at most 50 files, 600 configuration
lines plus 300 for dependency resolution across 16 files, and 600 documentation
lines plus 300 for inventories and translations across 12 files. Reusing the
existing runner and avoiding a new consumer crate should contain the work.
Before each commit stage all intended files and use
`git diff --cached --numstat 245aeb7`. Count additions plus deletions
independently by category, once per path. Exclude all ExecPlans from lines and
files. Count Rust, tests, fixtures, proofs, scripts, Make and mixed executable
files as code, declarative settings, manifests and lockfiles as configuration,
and remaining prose as documentation. Include generated changes. Recalculate
against the accepted base if it moves.

Before exceeding any limit, changing compatibility, widening trust, weakening a
witness or adding another representation, stop and log the evidence,
alternatives and trade-offs for owner decision. Escalate an unresolved
prerequisite or design conflict before dependent work.

## Risks

A branch can appear green while only calibration ran. Check named proof and
harness inventories against fresh evidence. A symbolic search may exhaust
resources. Split independent cases and retain concrete boundary witnesses.
Record inconclusive checks and seek approval for a changed claim. An empty
result can hide incompatible axes. Test shape validation independently of
iteration. Preserve checked dimensions even when layout arithmetic would need
separate validation.

## Idempotence and recovery

Commit and push each gated checkpoint. End intermediate checkpoint bodies with
`[skip ci]` and omit it at milestone completion. Preserve the last green
revision and logs. Apply controls only to an isolated candidate, reverse the
exact patch and compare the resulting diff before reuse. On failure preserve
the failing seed and restore only owned edits. Revert published changes with a
new gated commit in reverse dependency order. Never rewrite shared history. The
planning commit can be reverted alone.

## Progress

- [x] 2026-12-28 02:37 UTC. Confirmed clean branch, base and selected task.
- [x] 2026-12-28 02:45 UTC. Drafted the contract and applied consumer
  and formal methods review.
- [ ] Owner approval recorded.
- [ ] M1 mathematical evidence accepted.
- [ ] M2 production checks accepted.
- [ ] M3 public evidence, documentation and roadmap closure accepted.

## Surprises & discoveries

The roadmap overview understates delivered work. Base ancestry confirms the
independent semantic-example runner and route identification (1.2.3, PR #117),
shared checked cardinality including constant evaluation (1.2.4, PR #130) and
external identity consumer (1.2.5, PR #147). Treat all three as prerequisites
already delivered. Preserve their controls. Do not reopen them or wait for a
Polars probe. CodeGraph's workspace refresh timed out. Targeted results
established the open task and design rules but did not expose every
prerequisite checkbox or all supporting guide sections. Recheck those
references before execution.

## Decision log

- 2026-12-28. Keep literal construction, queries and transformations in
  2.1.2, dynamic obligations and binding in 2.1.3, and checked views in 2.1.4.
  This slice checks supplied concrete dimensions only.
- 2026-12-28. Consumer review separated declared nullability from actual
  invalid cells. Formal review added incompatible empty axes and output
  overflow from valid inputs. Both affect the public failure contract.

## Outcomes & retrospective

Planning only. No implementation, proof success or V2 acceptance is claimed.
Record actual scope, residual limits and lessons at each milestone.

## Revision note

The initial draft incorporates both reviews and the prerequisite history. All
execution and roadmap closure await explicit approval.
