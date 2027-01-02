# `make fmt` and `make check-fmt` call mdtablefix directly. `--git` selects the
# Markdown files Git tracks and `--include-untracked` adds the untracked files
# Git does not ignore, so a new document is formatted before it is staged.
# Both modes need mdtablefix 0.6.1 or later; CI pins the version at its
# install-mdtablefix step.
MDTABLEFIX ?= mdtablefix
MDTABLEFIX_SELECT = --git --include-untracked
MDTABLEFIX_RULES = --wrap --renumber --breaks --ellipsis --fences

.PHONY: help all clean test test-profiles test-ui prepare-dependencies prepare-ui-gate act-validation act-contract-smoke whitaker-driver-integration build release package coverage \
  lint lint-clippy lint-whitaker lint-python docstring-coverage check-python-sources fmt check-fmt markdownlint spelling nixie \
  audit rust-audit install-build-tools check-build-tools check-coverage-tools

SHELL := bash

# The prover targets are declared first so `make install-kani` and friends read
# beside their version pins. Without an explicit default goal Make would adopt
# `install-kani`, turning a bare `make` into a tool installation, so pin the
# ordinary build instead.
.DEFAULT_GOAL := build


override PROVER_TOOLS_REF_FILE := tools/rust-prover-tools/REF
override PROVER_TOOLS_REF := $(shell awk '/^ref:/ { print $$2 }' $(PROVER_TOOLS_REF_FILE))
ifeq ($(shell printf '%s' '$(PROVER_TOOLS_REF)' | grep -Ec '^[0-9a-f]{40}$$'),0)
$(error PROVER_TOOLS_REF missing or malformed; expected "ref: <40-hex>" in $(PROVER_TOOLS_REF_FILE))
endif
# The shared rust-prover-tools package owns Kani, Verus and Z3 acquisition. CI
# installs them through the shared install-prover-tools action; `install-kani`
# and `install-verus` are the local equivalents. The package revision comes from
# the REF file and the releases from tools/kani/VERSION and tools/verus/VERSION.
PROVER_TOOLS ?= $(UV_GATE) tool --from git+https://github.com/leynos/rust-prover-tools@$(PROVER_TOOLS_REF) -- prover-tools
# The probe runs the prover tools from fixture directories, so the command it
# is handed names the helper absolutely.
PROVER_TOOLS_FROM_ANYWHERE = $(subst scripts/uv_gate.py,$(CURDIR)/scripts/uv_gate.py,$(PROVER_TOOLS))
# Kani drives `rustc` through its own bundled toolchain, so the repository's
# nightly flags and linker do not apply to it. Naming the front-end directly
# keeps `rustup` from installing the repository's own toolchain first.
KANI ?= cargo-kani
KANI_FLAGS ?=
KANI_PROBE_DIR := tools/calibration/cardinality-probe
KANI_WORKSPACE_DIR := tools/verifier-fixtures/kani-native-workspace
KANI_KERNEL_DIR := tools/verifier-fixtures/kani-kernel
KANI_MUTATION_DIR := tools/verifier-fixtures/kani-mutation
# The control must be cheap enough that a hung run is a failure, not a wait.
KANI_MUTATION_TIMEOUT ?= 60
# The solver Verus is told to use. It matches the shared action's default
# location, so a local `make install-verus` and a CI install agree.
VERUS_Z3_DIR ?= $(CURDIR)/.verus/z3
VERUS_Z3_PATH ?= $(VERUS_Z3_DIR)/z3
export VERUS_Z3_PATH
VERUS_PROOF_FILES ?= tools/calibration/cardinality-probe/verus/cardinality.rs

.PHONY: install-kani install-verus kani kani-corpus kani-full kani-identity verus verus-kernel \
	verus-identity-producer verus-identity

install-kani: ## Install the pinned Kani release
	$(PROVER_TOOLS) kani install --repo-root .

install-verus: ## Install the checksum-verified Verus release and its Z3
	$(PROVER_TOOLS) verus install --repo-root .
	$(PROVER_TOOLS) z3 install --repo-root . --install-dir '$(VERUS_Z3_DIR)' --cache-dir '$(VERUS_Z3_DIR)-cache'

# The kernel's own harnesses live in their own proof subject, which depends on
# the kernel by path and calls only its public functions (DL-08). The probe and
# the native-workspace fixture stay as the calibration and target-facts subjects.
kani: ## Run the cardinality probe's, native-workspace, kernel and mutation-control Kani harnesses
	cd $(KANI_PROBE_DIR) && $(KANI) kani $(KANI_FLAGS)
	cd $(KANI_WORKSPACE_DIR)/facade && $(KANI) kani $(KANI_FLAGS)
	cd $(KANI_KERNEL_DIR) && $(KANI) kani $(KANI_FLAGS)
	@$(UV_GATE) script -- scripts/kani_mutation.py --output $(KANI_MUTATION_DIR)/src/cardinality_mutated.rs --harness-output $(KANI_MUTATION_DIR)/src/overflow_witnesses.rs
	@cd $(KANI_MUTATION_DIR) && \
		out=$$(mktemp) && \
		status=0; \
		timeout --kill-after=5s $(KANI_MUTATION_TIMEOUT)s $(KANI) kani $(KANI_FLAGS) >"$$out" 2>&1 || status=$$?; \
		if [ "$$status" -eq 0 ]; then \
			cat "$$out"; echo "the Kani mutation control passed unexpectedly" >&2; rm -f "$$out"; exit 1; \
		fi; \
		if [ "$$status" -eq 124 ] || [ "$$status" -eq 137 ]; then \
			cat "$$out"; echo "the Kani mutation control exceeded $(KANI_MUTATION_TIMEOUT)s" >&2; rm -f "$$out"; exit 1; \
		fi; \
		if ! grep -F "the zero extent wins over an overflowing prefix" "$$out" >/dev/null; then \
			cat "$$out"; echo "the Kani mutation control failed without its own message" >&2; rm -f "$$out"; exit 1; \
		fi; \
		rm -f "$$out"; echo "Kani mutation control rejected as intended"

# Each run's decision, by the Kani log parser, must equal the one recorded for
# it; most of these harnesses fail on purpose, so an exit status says little.
kani-corpus: ## Run the Kani log corpus and check each run's recorded decision
	KANI='$(KANI)' $(UV_GATE) script -- scripts/check_kani_corpus.py

kani-full: kani kani-corpus ## Run every Kani proof route

verus: ## Run the Verus proofs and the wiring candidates on an installed Verus
	$(PROVER_TOOLS) verus run --repo-root . $(foreach file,$(VERUS_PROOF_FILES),--proof-file $(file)) --extra-arg=--crate-type=lib
	PROVER_TOOLS='$(PROVER_TOOLS_FROM_ANYWHERE)' $(UV_GATE) script -- scripts/verus_probe.py

# The kernel's own proof root and its seeded mutants. `verus` above keeps the
# wiring candidates warm; this target is the one that decides whether the
# shipped `add_i64_into` still satisfies SC-12, so formal.yml runs it too.
verus-kernel: ## Verify the shipped kernel against SC-12 and reject its mutants
	@PROVER_TOOLS='$(PROVER_TOOLS_FROM_ANYWHERE)' VERUS_Z3_PATH='$(VERUS_Z3_PATH)' \
		$(UV_GATE) script -- scripts/verus_kernel.py

# The identity crate is a verified package, so `cargo-verus` verifies the bodies
# it exports. This target proves the producer alone: it is the M1 step, and it
# must pass before a consumer's proof can mean anything.
IDENTITY_CRATE := crates/combobulate-identity
IDENTITY_CONSUMER := tools/verifier-fixtures/identity-consumer
CARGO_VERUS ?= $(CURDIR)/.verus/$(shell cat tools/verus/VERSION)/verus/cargo-verus
# A proof run builds into its own directory under `target/`. The plan requires a
# fresh directory per candidate, and a dedicated one also keeps a proof run from
# queueing behind an editor's `cargo check`, which holds the shared build lock.
IDENTITY_TARGET := $(CURDIR)/target/verus-identity
VERUS_IDENTITY_LOG_DIR ?= target/identity-proof-logs
KANI_IDENTITY_LOG_DIR ?= target/kani-identity-logs
# Verus sets its own toolchain and refuses to sit behind a compiler wrapper, so
# every proof run clears the variables this repository's build standard adds.
# `cargo-verus` finds its sibling `verus` binary on PATH, and a hosted runner
# does not have the release directory on PATH, so it is put first here.
IDENTITY_VERUS_DIR := $(dir $(CARGO_VERUS))
VERUS_CLEAN_ENV := env -u RUSTUP_TOOLCHAIN -u RUSTC_WRAPPER -u RUSTC_WORKSPACE_WRAPPER \
	-u CARGO_BUILD_TARGET VERUS_Z3_PATH='$(VERUS_Z3_PATH)' CARGO_TARGET_DIR='$(IDENTITY_TARGET)' \
	PATH='$(IDENTITY_VERUS_DIR):$(PATH)'

verus-identity-producer: ## Verify the identity crate's exported bodies and witnesses
	@$(VERUS_CLEAN_ENV) '$(CARGO_VERUS)' verus verify \
		--manifest-path $(IDENTITY_CRATE)/Cargo.toml --features verus

# Producer, consumer, artefact binding, ordinary profile and every mutation and
# rebuild control in one run. `scripts/verus_identity.py` owns the order and
# refuses to let a stale metadata file stand in for a rebuilt producer.
verus-identity: ## Prove the producer and its external consumer, then challenge the binding
	@PROVER_TOOLS='$(PROVER_TOOLS_FROM_ANYWHERE)' VERUS_Z3_PATH='$(VERUS_Z3_PATH)' \
		CARGO_VERUS='$(CARGO_VERUS)' \
		$(UV_GATE) script -- scripts/verus_identity.py --output '$(VERUS_IDENTITY_LOG_DIR)'

kani-identity: ## Run the identity proof subject's Kani harnesses and decide each
	KANI='$(KANI)' $(UV_GATE) script -- scripts/check_kani_identity.py --output '$(KANI_IDENTITY_LOG_DIR)'

TARGET ?= libcombobulate.rlib

USER_WHITAKER := $(HOME)/.local/bin/whitaker
USER_BIN_PATH := $(HOME)/.cargo/bin:$(HOME)/.local/bin:$(HOME)/.bun/bin
CARGO ?= cargo
BUILD_JOBS ?=
BUILD_TOOLS_PREFIX ?= $(HOME)/.local
CHECK_BUILD_TOOLS ?= scripts/check-build-tools.sh
export BUILD_TOOLS_PREFIX
export PATH := $(BUILD_TOOLS_PREFIX)/bin:$(PATH)
POLONIUS_FLAGS ?=
RUST_FLAGS ?=
RUST_FLAGS := -D warnings $(RUST_FLAGS)
# The build standard: every `rustflags` source in `.cargo/config.toml` carries
# the parallel frontend, and the x86_64 GNU Linux source adds `mold`. Assigning `RUSTFLAGS`
# replaces those sources outright, so the gate targets restate the flags here.
# Development recipes add those flags to inherited RUSTFLAGS, including the CI
# setup-rust value. Coverage, release, and packaging take neither. The checked toolchain
# components come from rust-toolchain.toml. Native Cargo routes through the
# Clang wrapper, which puts pinned ld.mold first; coverage checks its lld linker.
DEV_THREADS_FLAGS ?= -Zthreads=8
BUILD_HOST_OS := $(shell uname -s)
# Only the native x86_64 GNU Linux route has a pinned mold linker.
BUILD_HOST_ARCH := $(shell uname -m)
BUILD_HOST_TRIPLE := $(shell rustup show 2>/dev/null | sed -n 's/^Default host: //p')
DEV_LINKER_FLAGS ?= $(if $(and $(filter Linux,$(BUILD_HOST_OS)),$(filter x86_64,$(BUILD_HOST_ARCH)),$(filter x86_64-unknown-linux-gnu,$(BUILD_HOST_TRIPLE))),-C link-arg=-fuse-ld=mold)
DEV_RUST_FLAGS ?= $(RUST_FLAGS) $(POLONIUS_FLAGS) $(DEV_THREADS_FLAGS) $(DEV_LINKER_FLAGS)
RELEASE_RUST_FLAGS ?= $(RUST_FLAGS) $(POLONIUS_FLAGS)
# The kernel and macro crates are unpublished (D05), so `cargo package` cannot
# resolve them from the registry on its own. Patch them to their workspace
# paths for this run: the packaged manifest still names versions, and
# verification still compiles the facade against the local members.
PACKAGE_FLAGS ?= -p combobulate \
	--config "patch.crates-io.combobulate-kernel.path='$(CURDIR)/crates/combobulate-kernel'" \
	--config "patch.crates-io.combobulate-macros.path='$(CURDIR)/crates/combobulate-macros'"
RUSTDOC_FLAGS ?=
RUSTDOC_FLAGS := --cfg docsrs -D warnings $(POLONIUS_FLAGS) $(RUSTDOC_FLAGS)
# DL-18: ordinary gates select a named feature profile rather than
# `--all-features`. `--all-features` would let a future verifier feature enter
# every route, and it never lints the `cfg(not(feature = "polars"))` code the
# native-only route exists to cover. Every profile runs locally by default;
# `GATE_PROFILE` selects one.
#
# Each profile is a separate Cargo invocation. Sharing one would let feature
# unification mask a profile: Polars pulls in dependencies that would then
# satisfy the native-only route's graph too, so the native-only route would
# stop proving that the facade builds without them.
#
# `native-only` and `polars-enabled` are the two profiles CI runs on every
# pull request, and `both` runs them. `macros-only` and `polars-only` are also
# accepted, so the two features Cargo can select independently are each built
# without the other: a build claiming one backend while compiled with the other
# passed every other route, because each of those turns both on or both off.
# They are not named by `both`, because the pull-request lane measures the two
# profiles AC-07 budgets and a cold Polars build in the same job would spend it.
GATE_PROFILE ?= both
GATE_PROFILES = $(strip $(if $(filter both,$(GATE_PROFILE)),native-only polars-enabled,\
	$(filter native-only polars-enabled macros-only polars-only,$(GATE_PROFILE))))
ifeq ($(GATE_PROFILES),)
$(error GATE_PROFILE must be one of native-only, polars-enabled, macros-only, \
	polars-only, or both; got '$(GATE_PROFILE)')
endif
# The per-profile flags are the only difference between the routes, so they are
# named once and reused by every gate below.
PROFILE_FLAGS_native-only := --no-default-features
PROFILE_FLAGS_polars-enabled :=
PROFILE_FLAGS_macros-only := --no-default-features --features macros
PROFILE_FLAGS_polars-only := --no-default-features --features polars
CARGO_FLAGS ?= --all-targets
TEST_FLAGS ?= $(CARGO_FLAGS)
TEST_CMD := $(if $(shell $(CARGO) nextest --version 2>/dev/null),nextest run,test)
# The cardinality compile-fail gate is its own workspace: `tools/` is excluded
# from the root workspace, so it carries its own manifest, lockfile, and target
# directory. `make prepare-dependencies` fetches it; the preparation and direct
# routes below share one script that records the built binary and runs it. The
# root suite reaches the same record through `tests/cardinality_probe_ui.rs`.
#
# The identity consumer is also its own workspace. Its proof profile pins `vstd`
# and its verifier dependencies, and Cargo resolves the whole lockfile even for
# the ordinary `--frozen` test build, so `make prepare-dependencies` fetches
# that workspace too before the offline fixture builds start.
UI_GATE_MANIFEST ?= tools/gates/cardinality-ui/Cargo.toml
UI_GATE_SCRIPT ?= scripts/cardinality_ui_gate.py
# The script composes RUSTFLAGS from these flags, so they are passed by value.
# An assigned RUSTFLAGS here would replace the caller's value instead.
UI_GATE_ENVIRONMENT = DEV_RUST_FLAGS="$(DEV_RUST_FLAGS)"
PYTHON ?= python3
WITH_ACT ?= 0
ACT ?= act
ACT_RUNNER_IMAGE ?= catthehacker/ubuntu:act-latest
ACT_GIT_COMMON_DIR := $(shell git rev-parse --path-format=absolute --git-common-dir)
ACT_GITHUB_TOKEN ?= $(or $(GITHUB_TOKEN),$(GH_TOKEN))
COVERAGE_LINKER_FLAGS ?= -fuse-ld=lld
COVERAGE_RUST_FLAGS ?= $(RUST_FLAGS) $(POLONIUS_FLAGS) -C link-arg=$(COVERAGE_LINKER_FLAGS)
# RUSTFLAGS displaces configured flags, while the dev profile backend needs its
# own override so coverage runs LLVM instrumentation instead of Cranelift.
MDLINT ?= markdownlint-cli2
NIXIE ?= nixie
TYPOS_CONFIG_BUILDER = uv tool run --python 3.14 --from \
	"git+https://github.com/leynos/typos-config-builder.git@v0.1.3" \
	typos-config-builder
WHITAKER ?= $(or $(shell command -v whitaker 2>/dev/null),$(wildcard $(USER_WHITAKER)),whitaker)

build: target/debug/$(TARGET) ## Build debug binary
release: ## Build the production release artefact with LLVM and the platform linker
	$(PRODUCTION_ENV) $(CARGO) build $(BUILD_JOBS) --release

package: ## Build and verify a publishable Cargo package with LLVM
	$(PRODUCTION_ENV) $(CARGO) package --locked $(PACKAGE_FLAGS)

all: ## Perform every commit gate sequentially, even with make -j
	+$(MAKE) check-fmt
	+$(MAKE) lint
	+$(MAKE) test
	+$(MAKE) spelling

clean: ## Remove build artefacts
	$(CARGO) clean
	rm -f .typos-oxendict-base.json .typos-oxendict-base.toml

BUILD_STANDARD_ENV = RUSTFLAGS="$${RUSTFLAGS:+$$RUSTFLAGS }$(DEV_RUST_FLAGS)"

test: prepare-ui-gate ## Run tests with warnings treated as errors
	@# `prepare-dependencies` has already fetched; this line is instant on a warm
	@# cache and states the success-gated fetch where the test recipe itself shows it.
	@$(BUILD_STANDARD_ENV) $(CARGO) fetch --locked
	@set -euo pipefail; for profile in $(GATE_PROFILES); do \
		printf '\n== test profile: %s ==\n' "$$profile"; \
		case "$$profile" in \
			native-only) flags="$(PROFILE_FLAGS_native-only)" ;; \
			polars-enabled) flags="$(PROFILE_FLAGS_polars-enabled)" ;; \
			macros-only) flags="$(PROFILE_FLAGS_macros-only)" ;; \
			polars-only) flags="$(PROFILE_FLAGS_polars-only)" ;; \
		esac; \
		$(BUILD_STANDARD_ENV) $(CARGO) $(TEST_CMD) $(TEST_FLAGS) $$flags $(BUILD_JOBS); \
		$(BUILD_STANDARD_ENV) RUSTDOCFLAGS="$(RUSTDOC_FLAGS)" \
			$(CARGO) test --doc --workspace $$flags; \
	done
	if [ "$(WITH_ACT)" = "1" ]; then $(MAKE) act-validation; fi

# The two single-feature isolation profiles are absent from `both` by design,
# so no ordinary route builds them: `native-only` selects neither feature and
# `polars-enabled` selects both, and a swap of the two flags satisfies both.
# `tests/build_profiles.rs` therefore gates one module on each exact feature
# pair, and those modules exist only inside these two profiles. This target is
# the route that reaches them, so a required pull-request gate can run them.
#
# It runs one integration-test target rather than the whole suite. Running
# `make test` per isolation profile costs two further compilations of the
# workspace and the cardinality gate's nested `trybuild` build, which a hosted
# job under AC-07's eight-minute budget cannot absorb. The isolation claim is
# about `BuildProfile::current()`, and `build_profiles` is the only target that
# asserts it.
#
# `GATE_PROFILE` is deliberately ignored: this is a two-profile comparison, and
# narrowing it to one would leave the other module unbuilt — exactly the defect
# the target exists to catch.
ISOLATION_PROFILES = macros-only polars-only

test-profiles: ## Run the build-profile isolation tests under each single-feature profile
	@set -euo pipefail; for profile in $(ISOLATION_PROFILES); do \
		printf '\n== isolation profile: %s ==\n' "$$profile"; \
		case "$$profile" in \
			macros-only) flags="$(PROFILE_FLAGS_macros-only)" ;; \
			polars-only) flags="$(PROFILE_FLAGS_polars-only)" ;; \
		esac; \
		$(BUILD_STANDARD_ENV) $(CARGO) $(TEST_CMD) --test build_profiles $$flags $(BUILD_JOBS); \
	done

# Every Rust command a development route runs must compose the caller's
# RUSTFLAGS with the standard flags, and only an assignment does that: without
# one, Cargo falls back to `.cargo/config.toml` and silently drops the caller's
# flags. The acquisition step below compiles nothing, so its commands carry no
# assignment either way; the checks in `tests/build_standard_contract.rs` read
# `make -n` output and fail on a bare Cargo command in a development route, so
# any new command here needs the assignment too.
#
# Acquisition happens before any test body runs, and its failure names the
# manifest and the likely cause: a cold cache, an unreachable registry, or a
# lockfile that needs updating. `--locked` is deliberate, so a stale lockfile
# fails here rather than silently resolving new versions.
#
# A plain `cargo fetch` covers every target. `--target` takes a triple, not
# `all`, and Cargo resolves the entire lockfile graph for `fetch` regardless of
# the host, which is what the boundary checks' `cargo tree --target all` needs.
#
# `lint` runs this too, and that is not redundant. The hosted lane runs
# `make lint` before the coverage action and never runs `make test`, so this is
# the only place a hosted runner can populate the cache before the boundary
# tests execute inside the coverage action.
prepare-dependencies: check-build-tools ## Acquire locked dependencies before any test body runs
	@if ! $(BUILD_STANDARD_ENV) $(CARGO) fetch --locked; then \
		printf '\n%s\n\n' \
			"make prepare-dependencies could not acquire the workspace's dependencies." \
			"Run it directly to read the full error. The workspace boundary checks fetch" \
			"nothing themselves, so a cold or offline cache and a lockfile that needs" \
			"regenerating all fail there instead, as an unrelated-looking test failure." >&2; \
		exit 1; \
	fi
	@if ! $(BUILD_STANDARD_ENV) $(CARGO) fetch --locked --manifest-path '$(UI_GATE_MANIFEST)'; then \
		printf '\n%s\n\n' \
			"make prepare-dependencies could not acquire $(UI_GATE_MANIFEST)." \
			"Run it directly to read the full error. That package is its own workspace," \
			"so the workspace fetch above does not cover it." >&2; \
		exit 1; \
	fi
	@if ! $(BUILD_STANDARD_ENV) $(CARGO) fetch --locked --manifest-path '$(IDENTITY_CONSUMER)/Cargo.toml'; then \
		printf '\n%s\n\n' \
			"make prepare-dependencies could not acquire $(IDENTITY_CONSUMER)/Cargo.toml." \
			"Run it directly to read the full error. That package is its own workspace," \
			"and its proof profile's locked registry packages must be present for the" \
			"offline ordinary fixture build, so the root fetch does not cover it." >&2; \
		exit 1; \
	fi

# The gate lives in its own workspace so its nested `trybuild` build inherits
# only the probe and `trybuild`. Running it from the root package would merge
# every root dependency and dev-dependency into that generated crate; this
# route keeps the diagnostic contract without making the nested build pay for
# the root package's graph.
#
# `prepare-ui-gate` chains onto `prepare-dependencies` rather than sitting
# beside it as a second prerequisite of `test`. Under `make -j` independent
# prerequisites run in parallel, and measurement showed the gate build then
# sometimes starting before the fetches that populate its own workspace: a
# build racing the acquisition it needs.
#
# `make test` builds the gate's test binary here, before any test body runs, so
# `tests/cardinality_probe_ui.rs` only has to read and run it. Building inside
# that test body is what the incident did: a nested Cargo build, of a generated
# crate that inherited the root package's whole dev-dependency graph, under no
# deadline of its own. The build keeps `--no-run` so preparation cannot pass
# because the gate happened to pass on a previous run.
#
# The script records the executable Cargo reports rather than leaving the test
# to search the build directory. Cargo chooses its own output directory, so an
# inherited `CARGO_TARGET_DIR` would put the binary where a search never looks,
# and a newest-mtime search binds the run to whatever was written last. The
# script also removes those redirecting variables, so preparation and the run
# that follows it agree on one build.
prepare-ui-gate: prepare-dependencies ## Build the cardinality gate's test binary
	$(UI_GATE_ENVIRONMENT) $(PYTHON) $(UI_GATE_SCRIPT) prepare

# The direct route for a developer who wants only the gate. It builds through
# the same recipe and then runs the recorded binary under GNU `timeout`, because
# no nextest sits behind it; the root test is bounded by nextest when it runs under it.
test-ui: prepare-ui-gate ## Run the cardinality compile-fail gate outside the root workspace
	$(UI_GATE_ENVIRONMENT) $(PYTHON) $(UI_GATE_SCRIPT) run

act-validation: ## Run the CI workflow through Act after outer Cargo tests pass
	@GITHUB_TOKEN="$(ACT_GITHUB_TOKEN)" $(ACT) pull_request --bind \
		--container-options "--volume $(ACT_GIT_COMMON_DIR):$(ACT_GIT_COMMON_DIR):ro" \
		--secret GITHUB_TOKEN \
		--env ACT=true \
		--platform "ubuntu-24.04=$(ACT_RUNNER_IMAGE)" \
		--workflows .github/workflows/ci.yml --job build-test

act-contract-smoke: check-build-tools ## Check Act step routing with local action and command fixtures
	RUSTFLAGS="$${RUSTFLAGS:+$$RUSTFLAGS }$(DEV_RUST_FLAGS)" $(CARGO) test --test act_workflow smoke::real_act_runs_derived_workflow_and_propagates_failure -- --ignored --exact

whitaker-driver-integration: ## Check cold then warm Dylint driver construction
	@set -euo pipefail; mkdir -p target; \
		cache_dir="$$(mktemp -d "$(CURDIR)/target/whitaker-driver.XXXXXX")"; \
		trap 'rm -rf "$$cache_dir"' EXIT; \
		DYLINT_DRIVER_PATH="$$cache_dir" $(MAKE) lint-whitaker; \
		DYLINT_DRIVER_PATH="$$cache_dir" $(MAKE) lint-whitaker

target/debug/$(TARGET): check-build-tools ## Build debug binary
	RUSTFLAGS="$${RUSTFLAGS:+$$RUSTFLAGS }$(DEV_RUST_FLAGS)" $(CARGO) build $(BUILD_JOBS)

# Cargo packages the repository config and verifies with the dev profile. Both
# profiles therefore select LLVM; the native linker override bypasses the
# development wrapper even for release host/build-script units. An inherited
# encoded flags value would outrank RUSTFLAGS, so remove it explicitly.
PRODUCTION_ENV = env -u CARGO_ENCODED_RUSTFLAGS CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=clang CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm CARGO_PROFILE_RELEASE_CODEGEN_BACKEND=llvm RUSTFLAGS="$(RELEASE_RUST_FLAGS)"

# `prepare-ui-gate` is a prerequisite, not a trailing recipe line. `llvm-cov`
# runs the workspace suite, and the root `cardinality_probe_ui` test now finds a
# prebuilt gate binary rather than compiling one; without the prerequisite a
# clean tree would fail that test before the trailing `test-ui` ever ran. Making
# it a prerequisite also means the gate is no longer run twice, since the root
# test already executes it under the coverage run.
coverage: check-coverage-tools prepare-ui-gate ## Generate lcov coverage with lld for llvm-tools compatibility
	@echo "coverage linker flags: $(COVERAGE_LINKER_FLAGS)"
	CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=clang \
		CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm \
		RUSTFLAGS="$(COVERAGE_RUST_FLAGS)" \
		CFLAGS="$(COVERAGE_LINKER_FLAGS)" \
		LDFLAGS="$(COVERAGE_LINKER_FLAGS)" \
		$(CARGO) llvm-cov --lcov --output-path lcov.info $(TEST_FLAGS)

# Preparation is here, not only on `test`. The hosted lane runs `make lint`
# and then the coverage action, which runs `cargo llvm-cov nextest` itself; it
# never runs `make test`. Without `prepare-dependencies` a hosted runner
# reaches the workspace-boundary tests with whatever the action's own install
# steps happened to cache, and the offline `cargo tree` checks fail there with
# an unrelated-looking HTTP refusal. Without `prepare-ui-gate` the root
# `cardinality_probe_ui` test finds no prebuilt gate binary and fails the lane.
# Both must therefore run before the coverage action, and `make lint` is the
# only Make target the hosted lane runs first.
lint: prepare-dependencies prepare-ui-gate yamllint actionlint ## Run rustdoc, Clippy, Whitaker, and Python docstring coverage sequentially
	+$(MAKE) lint-clippy
	+$(MAKE) lint-whitaker
	+$(MAKE) lint-python

# DL-18: each gate profile is its own Cargo invocation. Sharing one invocation
# would let feature unification mask a profile: a dependency enabled by the
# Polars route would silently satisfy the native-only route's graph too.
#
# The profiles run in one shell loop rather than through recursive `$(MAKE)`.
# Make expands `TEST_CMD`'s `$(shell cargo nextest --version)` once per process,
# so a recursive route would probe Nextest again for every profile, and that
# probe is a Cargo call the route contracts count. The loop also keeps one
# `lint` or `test` run to a single shell, so a caller's exported flags reach
# every profile unchanged.
#
# `lint-whitaker` below follows the same rule. Whitaker shells out to `cargo
# check` and forwards every argument after `--`, so it type-checks whatever
# feature selection those arguments name. Running it once with no profile flags
# would check only the default features, which is exactly the Polars-enabled
# profile: the `cfg(not(feature = "polars"))` code the native-only profile
# exists to cover would never reach a lint, and a Whitaker finding that lives
# only there would go unreported. Rustdoc runs once, because it documents the
# default feature set rather than checking conditional compilation.
#
# Both route contracts change with it: Whitaker appears twice in the stage order
# (`whitaker-native-only`, `whitaker-polars-enabled`) and its argv carries the
# profile's flags after `--`.
#
# `--all-features` could never reach the native-only profile's
# `cfg(not(feature = "polars"))` code, and a plain default-feature run repeats
# only what the Polars-enabled profile checks, so each profile is its own
# invocation.
lint-clippy: check-build-tools ## Run rustdoc, then Clippy for every gate profile
	RUSTDOCFLAGS="$(RUSTDOC_FLAGS)" RUSTFLAGS="$${RUSTFLAGS:+$$RUSTFLAGS }$(DEV_RUST_FLAGS)" $(CARGO) doc --no-deps
	@set -euo pipefail; for profile in $(GATE_PROFILES); do \
		printf '\n== lint profile: %s ==\n' "$$profile"; \
		case "$$profile" in \
			native-only) flags="$(PROFILE_FLAGS_native-only)" ;; \
			polars-enabled) flags="$(PROFILE_FLAGS_polars-enabled)" ;; \
			macros-only) flags="$(PROFILE_FLAGS_macros-only)" ;; \
			polars-only) flags="$(PROFILE_FLAGS_polars-only)" ;; \
		esac; \
		RUSTFLAGS="$${RUSTFLAGS:+$$RUSTFLAGS }$(DEV_RUST_FLAGS)" \
			$(CARGO) clippy $(CARGO_FLAGS) $$flags -- $(RUST_FLAGS); \
	done

# Discover Python sources from Git so hidden workflow/action paths and new
# repository areas are included without maintaining a second source manifest.
PYTHON_TARGETS_FROM_GIT := $(if $(filter undefined,$(origin PYTHON_TARGETS)),1,0)
PYTHON_TARGETS ?=
INTERROGATE_VERSION ?= 1.7.0
# Every uv call goes through the vendored helper, which cleans the environment,
# uses the global uv cache, runs offline first and goes online at most once. See
# https://github.com/leynos/shared-actions/tree/main/uv_gate for the contract.
# Called directly: typos-config-builder at a release tag, which the spelling
# baseline requires.
UV_GATE ?= python3 scripts/uv_gate.py
UV ?= uv
# The helper finds uv on PATH, so a caller's UV=/path/to/uv is honoured by putting
# that uv's directory first on PATH for every recipe.
export PATH := $(if $(findstring /,$(UV)),$(patsubst %/,%,$(dir $(UV))):)$(PATH)
ifeq ($(PYTHON_TARGETS_FROM_GIT),1)
check-python-sources:
	$(eval PYTHON_TARGETS := $(shell git ls-files --cached --others --exclude-standard '*.py' '*.pyi'))
	$(if $(filter 0,$(.SHELLSTATUS)),,$(error Error: git ls-files failed while discovering Python sources for PYTHON_TARGETS))
	$(if $(strip $(PYTHON_TARGETS)),,$(error Error: PYTHON_TARGETS is empty after source selection))
	@:
else
check-python-sources:
	$(if $(strip $(PYTHON_TARGETS)),,$(error Error: PYTHON_TARGETS is empty after source selection))
	@:
endif

lint-python: ## Require complete Interrogate coverage for all Python sources
	+$(MAKE) docstring-coverage

docstring-coverage: check-python-sources ## Check docstrings in tracked and untracked Python files
	$(UV_GATE) tool --python 3.14 --from interrogate==$(INTERROGATE_VERSION) -- interrogate --fail-under 100 $(PYTHON_TARGETS)


WHITAKER_CLEAN_ENV = env -u RUSTFLAGS -u CARGO_ENCODED_RUSTFLAGS \
	-u CARGO_PROFILE_DEV_CODEGEN_BACKEND -u CARGO_BUILD_TARGET \
	-u CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER \
	-u CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS -u CFLAGS -u LDFLAGS

# Whitaker is named by library, not discovered with `--all`. The rolling lint
# release may publish a crate both on its own and inside `whitaker_suite`; in
# that state `--all` loads both copies, which register each shared lint twice
# and abort rustc with "duplicate specification of lint ...". Naming the suite
# explicitly loads one library that already bundles every lint crate, so the
# checked lint set is unchanged.
lint-whitaker: ## Run Whitaker with clean driver inputs and repository Cargo defaults
	@$(WHITAKER_CLEAN_ENV) $(CHECK_BUILD_TOOLS)
	@echo "Whitaker binary: $(WHITAKER)"
	@set -euo pipefail; for profile in $(GATE_PROFILES); do \
		printf '\n== Whitaker profile: %s ==\n' "$$profile"; \
		case "$$profile" in \
			native-only) flags="$(PROFILE_FLAGS_native-only)" ;; \
			polars-enabled) flags="$(PROFILE_FLAGS_polars-enabled)" ;; \
			macros-only) flags="$(PROFILE_FLAGS_macros-only)" ;; \
			polars-only) flags="$(PROFILE_FLAGS_polars-only)" ;; \
		esac; \
		$(WHITAKER_CLEAN_ENV) PATH="$(USER_BIN_PATH):$(PATH)" \
			DYLINT_RUSTFLAGS="$(RUST_FLAGS) $(POLONIUS_FLAGS)" \
			$(WHITAKER) --lib whitaker_suite --fail-on-no-libraries -- $(CARGO_FLAGS) $$flags; \
	done

# Type-checks each gate profile in its own invocation, for the same reason the
# lint and test gates do: one default-feature run never reaches the
# `cfg(not(feature = "polars"))` code the native-only route exists to cover.
typecheck: check-build-tools ## Type-check every gate profile without building
	@set -euo pipefail; for profile in $(GATE_PROFILES); do \
		printf '\n== typecheck profile: %s ==\n' "$$profile"; \
		case "$$profile" in \
			native-only) flags="$(PROFILE_FLAGS_native-only)" ;; \
			polars-enabled) flags="$(PROFILE_FLAGS_polars-enabled)" ;; \
			macros-only) flags="$(PROFILE_FLAGS_macros-only)" ;; \
			polars-only) flags="$(PROFILE_FLAGS_polars-only)" ;; \
		esac; \
		RUSTFLAGS="$${RUSTFLAGS:+$$RUSTFLAGS }$(DEV_RUST_FLAGS)" \
			$(CARGO) check $(CARGO_FLAGS) $$flags; \
	done

install-build-tools: ## Install pinned `mold` and the repository toolchain
	@scripts/install-build-tools.sh

check-build-tools: ## Check pinned development build prerequisites
	@case " $(CARGO_FLAGS) $(TEST_FLAGS) $(BUILD_JOBS) " in *" --target "*|*" --target="*) \
		echo "build-tools: --target is outside the supported native Make build" >&2; exit 1;; \
	esac; $(CHECK_BUILD_TOOLS)

check-coverage-tools: ## Check coverage linker prerequisites
	@case " $(TEST_FLAGS) " in *" --target "*|*" --target="*) \
		echo "build-tools: --target is outside the supported native Make coverage" >&2; exit 1;; \
	esac; $(CHECK_BUILD_TOOLS) --coverage

fmt: ## Format Rust and Markdown sources
	$(CARGO) fmt --all
	$(CARGO) fmt --manifest-path $(UI_GATE_MANIFEST) --all
	$(MDTABLEFIX) --in-place $(MDTABLEFIX_SELECT) $(MDTABLEFIX_RULES)
	$(MDLINT) --fix "**/*.md"

check-fmt: ## Verify formatting
	$(CARGO) fmt --all -- --check
	# The gate is its own workspace, so the root `cargo fmt --all` cannot reach it.
	$(CARGO) fmt --manifest-path $(UI_GATE_MANIFEST) --all -- --check
	$(MDTABLEFIX) --check $(MDTABLEFIX_SELECT) $(MDTABLEFIX_RULES)

markdownlint: ## Lint Markdown files
	$(MDLINT) '**/*.md'
	+$(MAKE) spelling
spelling: ## Enforce en-GB-oxendict spelling in Markdown prose
	@if ! git rev-parse --is-inside-work-tree >/dev/null 2>&1; then \
		echo "make spelling needs a Git repository: the gate enumerates tracked files with git ls-files. Run: git init && git add -A" >&2; \
		exit 1; \
	fi
	@if [ -z "$$(git ls-files)" ]; then \
		echo "make spelling found no tracked files: the gate enumerates tracked files with git ls-files. Run: git add -A" >&2; \
		exit 1; \
	fi
# The managed session injects GitHub URL rewrites through an identity helper.
# The public pinned tool and local git ls-files input need no injected config.
	env -u GIT_CONFIG_COUNT $(TYPOS_CONFIG_BUILDER) gate

nixie: ## Validate Mermaid diagrams
	$(NIXIE) --no-sandbox

audit: rust-audit ## Audit dependencies for known vulnerabilities

rust-audit: ## Audit the Rust workspace for known vulnerabilities
	set -eo pipefail; \
	manifest_list=$$(mktemp); \
	trap 'rm -f "$$manifest_list"' EXIT; \
	printf "Audit metadata phase: deriving workspace manifests\n"; \
	$(CARGO) metadata --no-deps --format-version 1 | python3 -c 'import json, sys; metadata = json.load(sys.stdin); members = set(metadata["workspace_members"]); print(metadata["workspace_root"]); [print(package["manifest_path"]) for package in metadata["packages"] if package["id"] in members]' > "$$manifest_list"; \
	workspace_root=$$(sed -n '1p' "$$manifest_list"); \
	audit_flags=(); \
	for advisory in $$CARGO_AUDIT_IGNORES; do \
		audit_flags+=(--ignore "$$advisory"); \
	done; \
	printf "Auditing Rust workspace %s\n" "$$workspace_root"; \
	sed -n '2,$$p' "$$manifest_list" | while IFS= read -r manifest; do \
		manifest_dir=$$(dirname "$$manifest"); \
		printf "Workspace Rust manifest %s\n" "$$manifest_dir/Cargo.toml"; \
	done; \
	printf "Audit execution phase: running cargo audit\n"; \
	printf "Audit failures may indicate RustSec advisories, cargo metadata errors, or documented ignores that need CARGO_AUDIT_IGNORES entries.\n"; \
	(cd "$$workspace_root" && $(CARGO) audit "$${audit_flags[@]}")

help: ## Show available targets
	@grep -E '^[a-zA-Z_-]+:.*?##' $(MAKEFILE_LIST) | \
	awk 'BEGIN {FS=":"; printf "Available targets:\n"} {printf "  %-20s %s\n", $$1, $$2}'

# Date-dependent design checks use the HEAD commit date, never the wall clock.
AS_OF ?= $(shell git log -1 --format=%cs)
# Set BASE_REV (for example to the merge base) to reject edits to frozen registers.
BASE_REV ?=
.PHONY: design-check

design-check: ## Validate design documents, fixtures, and generator contracts
	$(PYTHON) scripts/check_docs.py --as-of $(AS_OF) $(if $(BASE_REV),--base-rev $(BASE_REV))
	$(PYTHON) -m unittest discover -s scripts/tests
	$(PYTHON) -m pytest -q scripts/tests

YAMLLINT ?= yamllint
ACTIONLINT ?= actionlint

.PHONY: yamllint actionlint

# yamllint reads `.yamllint.yml`, which extends `.yamllint-estate.yml`, and
# resolves that path against the current directory, so run it from the root.
yamllint: SHELL := bash
yamllint: .SHELLFLAGS := -eo pipefail -c
yamllint: ## Lint every tracked YAML file strictly
	git ls-files -z '*.yml' '*.yaml' | xargs -0 -r $(YAMLLINT) --strict --

actionlint: ## Lint the GitHub Actions workflows (and their shell scripts when ShellCheck is on PATH)
	$(ACTIONLINT)
