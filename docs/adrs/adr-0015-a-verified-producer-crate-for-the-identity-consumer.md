# Architectural decision record (ADR) 0015: A verified producer crate for the identity consumer

## Status

Accepted on 2026-12-16, with the task 1.2.5 ExecPlan. Amended on 2026-12-17,
2026-12-19 and 2026-12-24 to widen and tighten the evidence and control set and
correct the build requirements; see [Amendments](#amendments).

## Date

2026-12-16.

## Context

Technical design §17.3 requires every proof-capable public collection to expose
a specification view independent of its storage, and §17.7 requires a tested
verified-dependency profile using `cargo verus`: a separate crate that imports
only public API and public specifications, with proof support that never
replaces the shipped executor. Task 1.2.5 is the first attempt to satisfy that
for a collection model rather than for a single arithmetic kernel.

Three facts constrained the shape.

First, `cargo-verus` verifies the crates in one build set that opt in through
`[package.metadata.verus] verify = true`, and it verifies a dependency before
the crate that names it. The kernel under `crates/combobulate-kernel` is not
such a package: its proof roots include its source file through `#[path]`, and
its evidence is produced by `make verus-kernel` rather than by a consumer's
build. Making the kernel a verified cargo package would change the 1.2.4 proof
controls and the AC-08 measurement subject, which is outside task 1.2.5.

Second, Verus refuses to use a function or a constant declared outside its own
`verus!` block or marked `external`. That is not a limitation to work around:
it is what makes an exported contract meaningful. A consumer can only rely on a
specification that the verifier compiled into the producer's crate, so a
method's unverified body cannot masquerade as a specified operation.

Third, the crate an ordinary caller links and the crate the proof is about must
be one source. Splitting them would reintroduce the refinement gap ADR-0014
rejected for the cardinality kernel.

## Decision

### 1. A separate producer crate owns the certified view

`crates/combobulate-identity` exports the rank-one I64 view (`I64Vector`), its
fallible constructor (`checked_i64_vector`), the certified read (`read_i64`),
and V032 (`identity_i64`). It is `#![no_std]`, owns no buffer, and copies no
cell. It depends on nothing in the workspace, so its role is producer rather
than consumer, and the facade does not re-export it: a downstream crate names
it directly, which is what makes the consumer external.

### 2. The crate is its own verified package

The producer sets `[package.metadata.verus] verify = true` and gates its `vstd`
dependency and its specification material behind a `verus` feature. An ordinary
build compiles plain Rust with no verifier; `cargo-verus` with
`--features verus` compiles the same bodies with their contracts. There is no
second executable definition: the attribute on a function is the only
difference between the two builds, and the specification erases from the
ordinary one.

The crate deliberately does not call
`combobulate_kernel::cardinality::checked_cardinality_within`. Verus cannot
import a contract from a crate it does not verify, and making the kernel a
verified package is out of scope. The producer instead states the rank-one form
of the same rule (one extent is its own product, compared against an inclusive
limit), and an executable conformance test requires the two rules to agree on
every generated length. The rule is the kernel's rule; only its statement is
local.

### 3. Certified operations are free functions, not inherent methods

`read_i64` and `identity_i64` are free functions so their contracts travel into
a consumer crate; `I64Vector::get` and `I64Vector::as_slice` are inherent
methods for ordinary callers. This is a direct consequence of the second fact
above: a method declared outside a `verus!` block is ignored by the verifier,
so a consumer that called it would have no specification to rely on. The two
forms share a body shape, and an integration test exercises both against the
same expected slices.

### 4. The exported view is the contract, not the fields

The contract clauses mention `r->Ok_0@`, `view@`, and the length, never a
field. Verus rejects a field projection on a value whose fields are private
outside the defining crate, and the fields must stay private: a consumer that
needed `values.len()` to state its obligation would be relying on
representation rather than on the model §17.3 requires. `shape_of` and
`lemma_shape` export the rank-one shape as a specification function, so a
consumer states the shape without opening the type.

### 5. The consumer proves; it does not restate

`tools/verifier-fixtures/identity-consumer` is a separate binary crate that
depends on the producer by path. Its proof calls the producer's operations and
asserts what their contracts entitle it to conclude. It may not restate a
producer postcondition as its own `ensures` clause, because Verus reports
"cannot call function with mode exec", and it carries no local replacement
specification. The positive proof establishes success before reading an index,
then the bound, then the value, which is the shape §17.7 asks for.

### 6. The binding is challenged by three controls

`make verus-identity` runs, in order: the positive proof, a negative control
that changes exactly one expected value in a scratch copy and requires one
consumer error at that line, the restored positive proof, and a
changed-producer control that weakens the identity contract and requires the
consumer's proof to fail. A cached producer prints no summary, so every step
forces the producer to re-verify; without that, a positive run would report
only the consumer and say nothing about the producer's bodies. The Kani subject
`tools/verifier-fixtures/kani-identity` checks the same public calls over a
bounded symbolic domain and includes its own concrete wrong-value control.

## Alternatives considered

- **Make the kernel a verified cargo package.** Rejected: it would change the
  1.2.4 proof roots, mutants, and the AC-08 measurement command, and the task
  scope excludes that. The conformance test binds the producer's rule to the
  kernel instead.
- **Inherent methods with a `verus!`-declared companion specification.**
  Rejected as the public route: Verus does not compose an inherent method's
  contract into a consumer's proof, so a consumer would need a local assert or
  an `assume_specification`, which §17.7 forbids as a stand-in.
- **Re-export the producer through the facade.** Rejected: the facade's closure
  would then carry a verified package, and the task's whole point is that a
  *separate* crate imports only public API and proves the result.
- **State the contract through public accessors.** Rejected: an accessor's
  contract is itself unverified when the accessor is a method, and a clause
  naming a field is rejected on a private-field type.
- **A companion proof package as §17.7 permits.** Rejected for this task: the
  consumer's own crate is the stronger arrangement, because it proves the
  verification metadata travelled with the producer rather than with a package
  that could restate the producer's contract.

## Amendments

### 2026-12-17: the binding is challenged by fourteen steps

The original decision above stands: a separate verified producer, a separate
proving consumer, and a set of controls that challenge the metadata binding.
Section 6 described three controls; review of the implementation widened the
`make verus-identity` pipeline to fourteen ordered steps so each risk is
exercised against disposable copies rather than asserted from one summary:

1. **Positive** and the **artefact binding**: the actual produced `.rmeta` and
   sibling `.vir`, the consumer's actual `--extern` imports, both crates'
   source digests, the lockfile, revision, target, tool versions and flags are
   bound in `identity-artefacts.json`, published only after validation.
2. **Ordinary profile**: the same consumer builds and runs without a verifier,
   over a graph of only the consumer and producer, recording
   `identity-ordinary.json`.
3. **Negative, restored positive, changed-producer, identity-preservation and
   wrong-cells**: each substitution must fail at the named diagnostic line,
   with the expected summary counts, in a temporary copy.
4. **Route reversal**: the ordinary consumer's route is reversed in a copy; the
   value mismatch must fail, and restoring the copy must print `-3` again.
5. **Swapped metadata, missing metadata, missing library and failed rebuild**:
   a changed producer's `.vir` paired with fresh positive `.rmeta` must fail
   the consumer's exact assertions; a deleted `.vir` must refuse before any
   consumer verification; deleted artefacts must force a clean rebuild; and a
   broken producer must fail its rebuild with the old outputs present and no
   verification summary.
6. **Final positive**: the tracked pair verifies cleanly again.

The Kani control rule is likewise stricter: a control must fail exactly its
declared check and nothing else (no second own failure, called-routine failure,
unwinding report, timeout or unsupported construct), and the identity checker
requires that sole disposition. The facade bridge test remains a same-buffer
agreement check; attributing the verified contract to the facade's
`Unary::apply` route is outside this amendment and awaits owner direction.

### 2026-12-19: preflight refusal, compiler provenance and retained logs

The 2026-12-17 amendment's points 5 and 6 are tightened in response to the
production review:

1. **Preflight refusal on the normal route.** The guarded consumer route
   `verify_bound_manifest` owns `ArtefactBinding` and `preflight_refusal`: it
   refuses a missing producer library or metadata, or a digest that differs
   from the bound pair, before cargo-verus is invoked. The positive step builds
   and binds the producer pair it just emitted, then verifies the consumer
   through that same route with the consumer source refreshed, so the guard is
   exercised on every positive run. `missing_library` and `swapped_metadata`
   perturb a positive pair and call that route; they replace the earlier
   clean-rebuild and consumer-assertion substitutions, which did not establish
   refusal before verification. The metadata-deletion control still requires
   cargo-verus to refuse before any verification summary, and the
   failed-rebuild control still requires the producer rebuild to fail with the
   old outputs present and no summary.
2. **Compiler provenance.** The artefact manifest records the `rustc` and
   `cargo` reported by the toolchain named in Verus's sibling `version.json`
   through `rustup run`, not the host `cargo -vV` release.
3. **Positive verdict.** A positive run must end with the producer's 12 and the
   consumer's 6 clean obligations; two arbitrary clean summaries no longer
   suffice.
4. **Raw logs and statuses.** The Verus pipeline writes `identity-status.json`
   beside its per-step logs, and the Kani checker writes one raw log and
   `.status.json` per harness. Both identity jobs upload these directories as
   workflow artefacts even when a step fails.
5. **Observation boundary.** The module documentation names `read_i64` as the
   certified read and keeps the inherent `len`, `get` and `as_slice` methods as
   ordinary-Rust accessors with no exported contract.

### 2026-12-24: build requirements and evidence strictness

This amendment corrects the build description and records the strictness
repairs from the formal review. The original decision stands.

1. **Feature and cfg requirements.** `--features verus` enables only the
   optional `vstd` dependency. The specification material compiles only when
   the pinned Verus build also supplies `cfg(verus_keep_ghost)`, so enabling
   the feature in an ordinary build compiles none of the contracts.
2. **Standard error traits.** `VectorLimit` implements `Display` and
   `core::error::Error`, keeping the producer `#![no_std]` and its ordinary
   dependency graph unchanged.
3. **Selected-tool provenance.** The artefact manifest records the Verus
   version from the selected installation's `version.json`, compares it with
   `tools/verus/VERSION`, rejects a mismatch, and clears `CARGO_BUILD_TARGET`
   alongside the verifier's toolchain and wrapper variables.
4. **Retained control evidence.** Every rebuild control retains the available
   positive setup build and, for `swapped_metadata`, the changed-producer
   build, beside its final invocation before any early return.
5. **Kani startup failures and CLI.** A missing Kani executable is caught at
   the orchestration boundary, retained as a `tool-error` status with the
   configured path and remediation, and does not prevent the harness summary;
   the checker uses Cyclopts with `INPUT_OUTPUT` support and still accepts
   `--output`.
