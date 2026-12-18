# Repository layout

Combobulate uses the Rust development structure adapted from Peregrine Web pull
request 11. The facade, `#![no_std]` kernel, and procedural-macro crates now
exist, together with the `native-only` and `polars-enabled` build profiles the
facade features select. The facade carries a minimal array algebra — I64
vectors, `identity`, and elementwise `add`, with checked addition proved
against SC-12 in Verus, beside the checked cardinality query proved against its
C1-C6 contract — while the wider algebra and the `comb!` notation described in
the [technical design](technical-design.md) remain a delivery proposal.

## Paths and responsibilities

| Path                                               | Responsibility                                                                                          |
| -------------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| `src/lib.rs`                                       | Facade crate root; re-exports the public items and the gated Polars probe.                              |
| `src/profile.rs`                                   | `BuildProfile`, reporting compiled features and target facts.                                           |
| `src/array.rs`                                     | `Array` and `Dtype`: shared I64 storage and its constructors and accessors.                             |
| `src/expr/`                                        | Expression handles, `OperationId`, and the `identity` and `add` operations.                             |
| `src/plan/`                                        | `NativeExecutor`, `PreparedPlan`, and the linear schedule preparation walks.                            |
| `src/error/`                                       | `Stage`, `Failure`, and `ExpressionError`, the closed registered error-code set.                        |
| `src/cardinality.rs`                               | `cardinality`: the checked I64-bounded cell count of a shape.                                           |
| `src/polars_backend.rs`                            | Crate-private Polars module, compiled only under `cfg(feature = "polars")`.                             |
| `crates/combobulate-kernel/`                       | `#![no_std]` kernel crate that owns `TargetFacts` and the verified elementwise and cardinality kernels. |
| `crates/combobulate-kernel/verus/`                 | Verus roots: one positive proof, mutant suite and contract per kernel, plus the body-tier mutations.    |
| `crates/combobulate-identity/`                     | `#![no_std]` verified producer: the rank-one I64 view, its checked constructor, and V032 over it.       |
| `crates/combobulate-macros/`                       | `proc-macro` crate for the future `comb!` notation; it exports no macro yet.                            |
| `crates/combobulate-reference/`                    | Test-only independent evaluator for the semantic contracts; no dependency of any kind.                  |
| `tools/verifier-fixtures/identity-consumer/`       | Separate binary crate that proves through the producer's exported contracts, by path dependency.        |
| `tools/verifier-fixtures/identity-consumer/verus/` | Committed Verus evidence corpus: positive log, seeded control logs, controls and result manifest.       |
| `tools/verifier-fixtures/kani-identity/`           | Kani proof subject for the identity crate's public calls, with its own harness manifest.                |
| `tests/`                                           | Integration tests for build routes, workflow policy, Make commands, and shell preflights.               |
| `tests/semantic_examples.rs`                       | Replays the 76 golden cases against the reference and snapshots the route report.                       |
| `tests/support/`                                   | Private helpers owned by the corresponding integration test modules.                                    |
| `scripts/`                                         | Toolchain installation, build preflights, native Clang linker wrapper, and all Python scripts.          |
| `scripts/verus_kernel.py`                          | Pipeline that verifies each shipped kernel, rejects its mutants, and writes the records.                |
| `scripts/verus_kernel_table.py`                    | The kernel proof table: roots, mutants, pinned counts, clause alphabets and identities.                 |
| `scripts/verus_kernel_verdicts.py`                 | The log-reading rules that decide a positive, mutant, or body-mutant verdict.                           |
| `scripts/verus_kernel_record.py`                   | Writes one kernel's observations, source digests, identity and admission statement.                     |
| `scripts/verus_kernel_identity.py`                 | Composes the DL-14 identity tuple naming the operation a proof record is about.                         |
| `scripts/verus_identity.py`                        | Runs the identity producer and consumer proof pipeline, its artefact binding and every control.         |
| `scripts/verus_identity_controls.py`               | Verus wrapper, summaries, and the positive and negative consumer controls.                              |
| `scripts/verus_identity_artefacts.py`              | Binds imported producer `.rmeta` and `.vir`, source digests and tool evidence into the manifest.        |
| `scripts/verus_identity_mutations.py`              | Producer contract, identity, read and consumer route mutation controls on disposable copies.            |
| `scripts/verus_identity_ordinary.py`               | Runs the verifier-free consumer profile and records its graph and output.                               |
| `scripts/verus_identity_rebuild.py`                | Swapped-metadata, missing-metadata, missing-library and failed-rebuild controls.                        |
| `scripts/verus_identity_scratch.py`                | Disposable identity tree copies and paired diagnostic helpers.                                          |
| `scripts/kernel_record.py`                         | Structural digests for the record, and the log rewriting that keeps it reproducible.                    |
| `scripts/tests/`                                   | Python unittest and pytest suites, supporting helpers, and fixtures.                                    |
| `scripts/docs_validation/`                         | Documentation-model checker package.                                                                    |
| `scripts/docs_validation/trust_audit/`             | Trusted-item scanner behind the evidence gate and the trust-audit design check.                         |
| `scripts/docs_validation/kani_log/`                | Kani log parser behind the evidence gate's I/O shell, with a pure decision function.                    |
| `scripts/docs_validation/toolchain_profiles.py`    | Checker binding `spec/toolchain-profiles.json` to every site that asserts a pin.                        |
| `scripts/docs_validation/candidate_deferral.py`    | Checker refusing a roadmap tick that a deferred candidate ADR subject has outrun.                       |
| `scripts/requirements.txt`                         | Shared Python validation and test dependencies.                                                         |
| `.cargo/config.toml`                               | Development compiler/backend/linker defaults.                                                           |
| `.github/workflows/ci.yml`                         | Authoritative hosted Rust and build-contract gate.                                                      |
| `.github/workflows/design.yml`                     | Design-fixture and documentation-generator validation.                                                  |
| `.github/workflows/coverage-main.yml`              | Main-branch coverage publication and ratchet baseline.                                                  |
| `.github/workflows/act-validation.yml`             | Manually dispatched full Act compatibility check.                                                       |
| `.github/workflows/profile-measurements.yml`       | Hosted profile and build-budget measurements that feed the acceptance controls.                         |
| `.github/workflows/formal.yml`                     | Kani and Verus proofs, on pull requests that touch them and weekly.                                     |
| `.github/workflows/audit.yml`                      | Scheduled dependency audit.                                                                             |
| `.github/workflows/mutation-testing.yml`           | Scheduled shared Rust mutation workflow.                                                                |
| `.github/dependabot.yml`                           | Cargo and GitHub Actions dependency updates.                                                            |
| `.verus/`                                          | Verus release unpacked by `make install-verus`; Git-ignored, about 1.5 GB per worktree.                 |
| `docs/`                                            | Design, guides, reference material, and recorded decisions.                                             |
| `docs/contents.md`                                 | Canonical documentation index.                                                                          |
| `docs/adrs/`                                       | ADRs named `adr-nnnn-title-slug.md`; four-digit, zero-padded numbers.                                   |
| `docs/rfcs/`                                       | RFCs (none yet), named `rfc-nnnn-title-slug.md`; four-digit, zero-padded numbers.                       |
| `docs/execplans/`                                  | Execution plans for roadmap work, named after their branch.                                             |
| `spec/`                                            | Machine-readable language, roadmap, proof, cost, and backend contracts.                                 |
| `spec/decisions.json`                              | Decision register master, rendered into `docs/decision-register.md`.                                    |
| `spec/semantic-contracts.json`                     | Semantic contract records `SC-01` onward, with excluded names.                                          |
| `spec/macro-grammar.json`                          | The `comb!` precedence table and grammar corpus.                                                        |
| `spec/acceptance-controls.json`                    | Pre-registered acceptance controls `AC-01` onward.                                                      |
| `spec/calibration/`                                | Calibration measurement records behind the control thresholds.                                          |
| `spec/measurements/`                               | Acceptance measurement records; calibration evidence belongs in `spec/calibration/`.                    |
| `spec/exceptions.json`                             | Trusted-boundary exception register (D02).                                                              |
| `spec/evidence-reason-codes.json`                  | Evidence-gate levels, reason codes, and registered log parsers.                                         |
| `spec/task-completion.json`                        | Completion records for ticked roadmap tasks.                                                            |
| `tools/`                                           | Calibration probes, linker pins, and reviewed tool metadata.                                            |
| `tools/calibration/`                               | Standalone calibration probes; not workspace members.                                                   |
| `tools/kani/`                                      | Pinned Kani version used by the corpus routes.                                                          |
| `tools/verus/`                                     | Pinned Verus release markers and archive checksums.                                                     |
| `tools/rust-prover-tools/`                         | Pinned `rust-prover-tools` revision that installs and runs both verifiers.                              |
| `tools/verifier-fixtures/`                         | Non-member Kani corpus, Kani native-workspace and kernel subjects, and Verus wiring fixtures.           |
| `tools/verifier-fixtures/kani-kernel/`             | Kani proof subject that depends on the kernel and calls only its public bodies.                         |
| `tools/verifier-fixtures/verus-kernel/`            | Each kernel's proof record and one captured log per candidate; development artefacts only.              |
| `tools/probes/`                                    | Recorded toolchain and Polars capability observations, plus the Polars profile probe.                   |
| `tools/gates/`                                     | Standalone compile-fail gates; each is its own workspace with its own lockfile.                         |
| `tools/mold/`                                      | Pinned native linker version and archive digest.                                                        |
| `Cargo.toml`, `Cargo.lock`                         | Package metadata, dependencies, lint policy, and lockfile.                                              |
| `rust-toolchain.toml`                              | Pinned nightly and required components.                                                                 |
| `Makefile`                                         | Public build, test, lint, coverage, and documentation entrypoints.                                      |
| `AGENTS.md`                                        | Contributor and agent instructions.                                                                     |
| `clippy.toml`, `.rustfmt.toml`                     | Rust lint and formatting configuration.                                                                 |
| `.markdownlint-cli2.jsonc`                         | Markdown lint policy.                                                                                   |
| `typos.local.toml`, `typos.toml`                   | Local spelling overlay and generated dictionary configuration.                                          |
| `codecov.yml`                                      | Coverage service configuration.                                                                         |
| `README.md`, `LICENSE`                             | Project introduction and ISC licence.                                                                   |

## Ownership boundaries

Keep the facade crate root under `src/`, and keep kernel and macro
implementation under `crates/`. Keep integration tests under `tests/`; support
modules serve their named suite and must not become a generic validation
framework. Toolchain scripts belong to the root build workflow. The kernel owns
`TargetFacts`; the macro crate must not construct it, and the facade exposes
only derived values through `BuildProfile`. The kernel is reached from the
facade through one crate-private dispatch function and never reaches back, so
no facade type appears in a kernel signature. The
[developer guide](developers-guide.md#workspace-layout-and-module-ownership)
states the re-use policy for each module in the table above, and
[Product Verus proofs](developers-guide.md#product-verus-proofs) states what a
kernel must carry before it may be called verified.

`docs/roadmap.md` is canonical: edit it directly (preferably with `mapsplice`
for structural changes), then run `scripts/export_roadmap.py` to refresh its
derived JSON view, `spec/roadmap.json`. The remaining design generators consume
`spec/` and own the generated reference and bets in `docs/`; change the source
specification before regenerating those documents. Validation reports describe
documentation models and must not assert proof discharge or runtime capability
eligibility.

Keep durable requirements and decisions under `docs/`, and update
[contents](contents.md) when adding, removing, or renaming documents. Prefer
Make targets for contributor entrypoints. Keep workflow automation under
`.github/workflows/`. Exclude build outputs, local environments, and editor
state from commits.
