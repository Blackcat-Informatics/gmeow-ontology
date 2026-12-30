# GMEOW ontology toolchain - canonical task runner.
# Make is the task-oriented plan. Core logic lives in `gmeow-dev`, Rust crates,
# or focused scripts; this file names the workflows and their dependencies.

.DEFAULT_GOAL := help
SHELL := /bin/bash

# Maintainer extraction target. Override: make maint-extract TARGET=foaf
TARGET ?= foaf

# Override: make commit MESSAGE="feat: add foaf alignment"
MESSAGE ?= chore: synchronize checked-in artifacts
# The route runs a producing command through the authenticated producer build and every other
# command from an ordinary development build; the CLI classification decides which.
GMEOW_DEV ?= scripts/gmeow-dev-route

# Fail before the producer build when a generated input a gate reads is absent. The gate
# DAG (`make check`) materializes generated/ first and calls each target while it holds
# the host gate lock, so a target must not re-run the pipeline itself.
define require-generated
	@test -e "$(1)" || { echo "error: $(1) is missing; materialize generated/ first with: make check-sync SYNC_MODE=update" >&2; exit 1; }
endef
# The single producer's two selectors (see the `check-sync` target). ONE variable
# names the mode: `check` is read-only verification, `update` materializes. The
# default is deliberately read-only so a bare `make check-sync` can never mutate the
# tree by surprise; `make check` and every materializing caller pass update
# EXPLICITLY. `SYNC_OUTPUTS` selects the fanout scope; `generated` (the bundle + the
# committed tree) is the default because it is what the gate needs — `docs` and `all`
# are the wider, explicitly-selected profiles. The scope selects the pipeline's stages:
# the runtime-only exporters run under `all` only.
SYNC_MODE ?= check
SYNC_OUTPUTS ?= generated
# `SYNC_VERDICT` says what `check-sync` does with a pass that wrote every output without
# drift and whose diagnostics refuse it. `enforce` fails the target. `defer` is the gate
# runner's selection for its `sync` task: the target then reports materialization alone
# and `sync-verdict` fails the gate. The producer itself decides whether `defer` is
# honoured: only for the `generated` scope, and only when the gate runner that holds the
# host lock for this worktree started it. Anywhere else it fails the target.
SYNC_VERDICT ?= enforce
# `SYNC_PROFILE` selects the build profile. `ordinary` trains each dictionary at its
# declared point and, when the committed evidence no longer matches the resolved
# corpus, warns and records the stale evidence digest. `release` refuses that drift.
# It propagates through nested `make` invocations as a command-line variable.
SYNC_PROFILE ?= ordinary
SYNC_VERBOSE ?=
# Optional per-run timing sink for the producer (the report-only `perf-gate` lane
# sets it). It exists so that lane can measure the pipeline THROUGH the single
# producer target instead of opening a second `gmeow-dev sync` call site.
SYNC_TIMINGS_JSON ?=
CARGO_TARGET_DIR ?= target
SIGN_KEY ?=
PUBLIC_KEY ?= keys/gmeow-release-key.asc
GTS_OUT ?= dist/gmeow.gts
# Where `make console-assemble` writes the standalone <gmeow-console> tree. A SCRATCH
# base by design: `gmeow-dev console-assemble` REFUSES an --out equal to or inside
# `ontology-docs/` or `dist/gmeow-docs/`, because those have exactly one writer —
# `make check-sync SYNC_MODE=update SYNC_OUTPUTS=docs` — which reconciles them as
# whole trees.
CONSOLE_OUT ?= dist/console-smoke
# The vendored purrdf npm engine is RETIRED: the browser query engine is built in this
# repository as `crates/query-wasm` from the workspace `purrdf` pin, so there is no
# published tarball to bound and no lower bound to keep. See crates/docs/assets/query/.
PERF_DIR ?= dist/perf
# Exact arguments for the report-only paired resource sampler. The measured command
# follows `--`; see docs/rust-test-performance.md for the mandatory 3-5 sample protocol.
PERF_SAMPLE_ARGS ?=
# Exact arguments and sample paths for the report-only paired acceptance grader.
PERF_ACCEPT_ARGS ?=
# Named protocol/identity/cache arguments for scripts/ci-run-receipt.sh.
CI_RUN_RECEIPT_ARGS ?=
# Injected release timestamp for the signed evidence fold (§18 determinism): the
# HEAD commit's strict-ISO committer date — deterministic per release commit, and
# overridable (e.g. RELEASE_ISSUED_AT=2026-06-25T00:00:00Z) for reproducible rebuilds.
RELEASE_ISSUED_AT ?= $(shell git show -s --format=%cI HEAD)
# release-publish knobs (§18 step 7). RELEASE_TAG names the GitHub release;
# CROSSREF_USER/CROSSREF_PASS are the depositor's Crossref member credentials
# (supplied by the maintainer at publish time — never stored). Publishing and
# DOI submission are USER-driven steps; this repo never holds signing keys.
RELEASE_TAG ?=
CROSSREF_USER ?=
CROSSREF_PASS ?=
CROSSREF_DEPOSIT_URL ?= https://doi.crossref.org/servlet/deposit

# Optional cargo-nextest partition for sharded CI runs (e.g., count:1/2)
NEXTEST_PARTITION ?=
NEXTEST_PARTITION_ARG := $(if $(NEXTEST_PARTITION),--partition $(NEXTEST_PARTITION) --no-tests pass,)
# The Rust workspace is tested in full; every crate is a normal Rust test binary
# (no CPython extension cdylib remains).
RUST_TEST_WORKSPACE_ARGS := --workspace

# The wasm32 cross-build must be hermetic w.r.t. an ambient host RUSTFLAGS. Cargo gives
# the RUSTFLAGS env var precedence over `[target.wasm32-unknown-unknown].rustflags`, so a
# host-set hint (e.g. a local pyo3 `-L .../lib -lpython3.13 -Ctarget-cpu=native` link flag)
# leaks into the wasm target and breaks the link (`unable to find library -lpython3.13`,
# `'x86-64-v3' is not a recognized processor`). Strip it for every wasm cargo invocation so
# these targets build regardless of the caller's environment.
WASM_CARGO := env -u RUSTFLAGS -u CARGO_ENCODED_RUSTFLAGS cargo

# The pinned binaryen (wasm-opt) release, and the ONE place it is written down. CI installs
# exactly this via `make print-binaryen-ver` rather than repeating the literal, because the
# two drifted: CI provisioned a release predating `--enable-bulk-memory-opt`, so every
# wasm-opt rule died on an unknown option and took all four Node parity lanes with it —
# while the committed assets had been optimized locally by a newer binaryen.
#
# wasm-opt output is part of the shipped bytes the digest manifests pin, so "some wasm-opt"
# is not a build dependency; THIS wasm-opt is.
BINARYEN_VER := version_130
BINARYEN_NUM := $(patsubst version_%,%,$(BINARYEN_VER))
# Official version_130 x86_64-linux release asset SHA-256.
BINARYEN_LINUX_X64_SHA256 := 0a18362361ad05465118cd8eeb72edaeec89de6894bc283576ef4e07aa3babcc
# User-local install of the pinned release, written by `make binaryen-pinned`. Nothing here is
# system-wide, and the wasm rules put this directory first on PATH only inside their own recipes.
BINARYEN_DIR := $(HOME)/.local/share/gmeow/binaryen/$(BINARYEN_VER)
BINARYEN_BIN := $(BINARYEN_DIR)/bin

# Refuse to optimize with an unpinned binaryen. `command -v` alone proved only that A
# wasm-opt exists, which is how a version mismatch reached CI as an unknown-option error
# instead of a version error.
define REQUIRE_WASM_OPT
@PATH="$(BINARYEN_BIN):$$PATH" command -v wasm-opt >/dev/null 2>&1 || { echo "ERROR: wasm-opt (binaryen) not found — it is a REQUIRED wasm build dependency; run make binaryen-pinned to install $(BINARYEN_VER) into $(BINARYEN_DIR)"; exit 1; }
@have=$$(PATH="$(BINARYEN_BIN):$$PATH" wasm-opt --version 2>/dev/null | sed -n 's/^wasm-opt version \([0-9][0-9]*\).*/\1/p'); \
	[ -n "$$have" ] || { echo "ERROR: cannot read 'wasm-opt --version' — refusing to optimize with an unidentified binaryen"; exit 1; }; \
	[ "$$have" = "$(BINARYEN_NUM)" ] || { echo "ERROR: wasm-opt is binaryen $$have but the pin is $(BINARYEN_NUM) ($(BINARYEN_VER)) — wasm-opt output is part of the shipped bytes, so a different binaryen vendors different artifacts; install the pinned release"; exit 1; }
endef

# The six engine packages are built by ONE recipe. They were verbatim copies, and
# the copy-paste is what let a descriptor name a refresh target that did not exist. The
# rules stay explicit (a canned recipe, not a pattern rule) for two reasons: GNU make does
# not apply pattern rules to `.PHONY` targets, and `make help` awks this file's raw source
# for `^<target>:.*## `, so generated rules would vanish from the task plan.
#
# $(1) = engine short name; $(2) = extra wasm-opt features that engine's module needs.
define BUILD_WASM_PKG
@# The binaryen refusal comes FIRST: wasm-opt output is part of the shipped bytes, so a
@# wrong version invalidates this build — and checking it after the release wasm build and
@# wasm-bindgen meant paying for both before a string comparison rejected the result.
$(REQUIRE_WASM_OPT)
@# Release-build the cdylib, then run `wasm-bindgen` (pinned, matching the crate) to
@# emit the ESM `web`-target JS bindings + .d.ts + .wasm into js/pkg/.
$(WASM_CARGO) build -p gmeow-$(1)-wasm --target wasm32-unknown-unknown --release
PATH="$$HOME/.cargo/bin:$$PATH" wasm-bindgen \
	$(CARGO_TARGET_DIR)/wasm32-unknown-unknown/release/gmeow_$(subst -,_,$(1))_wasm.wasm \
	--out-dir crates/$(1)-wasm/js/pkg --target web
@# wasm-opt -Oz is a REQUIRED build step (roughly halves the artifact).
PATH="$(BINARYEN_BIN):$$PATH" wasm-opt -Oz --enable-bulk-memory --enable-bulk-memory-opt $(2) \
	-o crates/$(1)-wasm/js/pkg/gmeow_$(subst -,_,$(1))_wasm_bg.wasm \
	   crates/$(1)-wasm/js/pkg/gmeow_$(subst -,_,$(1))_wasm_bg.wasm
@echo "OK: gmeow-$(1)-wasm npm package built (crates/$(1)-wasm/js/, pkg/ generated)"
endef

# Copy a built package; $(2) is the asset's pkg/ layout for MCP, empty otherwise.
define COPY_WASM_ASSET
mkdir -p crates/docs/assets/$(1)/$(2)
cp crates/$(1)-wasm/js/pkg/gmeow_$(subst -,_,$(1))_wasm.js crates/docs/assets/$(1)/$(2)
cp crates/$(1)-wasm/js/pkg/gmeow_$(subst -,_,$(1))_wasm_bg.wasm crates/docs/assets/$(1)/$(2)
cp crates/$(1)-wasm/js/pkg/gmeow_$(subst -,_,$(1))_wasm.d.ts crates/docs/assets/$(1)/$(2)
cp crates/$(1)-wasm/js/pkg/gmeow_$(subst -,_,$(1))_wasm_bg.wasm.d.ts crates/docs/assets/$(1)/$(2)
endef

# Re-vendor one already parity-verified engine and pin its exact copied bytes.
define REVENDOR_WASM_ASSET
$(call COPY_WASM_ASSET,$(1),)
cargo run -p gmeow-docs --example refresh-vendored-asset -- $(1)
cargo test -p gmeow-docs --test $(1)_asset
@echo "OK: re-vendored gmeow-$(1)-wasm into crates/docs/assets/$(1)/ (DIGESTS.blake3 re-pinned)"
endef

# The committed .cargo/config.toml defaults LOCAL Rust/C builds to host-tuned
# codegen for synchronization/reasoning throughput. CI and release workflows append the
# portable x86-64-v3 Rust target-cpu and override the C/C++ flags explicitly.

# The enforced corpus-aggregate recall floor lives in Rust
# (scoreboards::ACCEPTANCE_MIN_RECALL_PCT — the single source of truth). Leave this
# EMPTY to enforce that native floor; set it only to OVERRIDE for a dev measurement
# (e.g. `make acceptance ACCEPTANCE_MIN_RECALL=0` to measure without a floor).
ACCEPTANCE_MIN_RECALL ?=
# PurRDF owns generic RDF/GTS/SHACL/SSSOM/statement-parser robustness.
FUZZ_TARGETS = logic query clif cgif xcl
FUZZ_TIME ?= 30
MUTANTS_ARGS ?=
CHECK_ARGS ?=
NEXTEST_VERSION := 0.9.137
NEXTEST_ARCHIVE ?= dist/nextest/ci.tar.zst
NEXTEST_ARCHIVE_RECEIPT ?= dist/nextest/receipt.json
NEXTEST_ARCHIVE_INPUT ?=
NEXTEST_ARCHIVE_REPLAY_ARGS = $(if $(NEXTEST_ARCHIVE_INPUT),--archive-file "$(NEXTEST_ARCHIVE_INPUT)" --workspace-remap "$(abspath .)",)
NEXTEST_SHARDS ?= 3
NEXTEST_FILTER ?=
NEXTEST_FILTER_ARG := $(if $(NEXTEST_FILTER),-E '$(NEXTEST_FILTER)',)
NEXTEST_JUNIT_INVENTORY ?= dist/nextest/junit-inventory
NEXTEST_PERF_SAMPLE ?= dist/nextest/perf-sample
NEXTEST_PERF_ACCEPT ?= dist/nextest/perf-accept
# mdBook is presentation-only LANE TOOLING: it is installed under the ignored local cache
# by `maint-mdbook-smoke`, never added to Cargo.toml/Cargo.lock, never linked by the
# pipeline, and never invoked by `make check` or `make heavy`.
MDBOOK_VERSION := 0.5.4
MDBOOK_TOOL_ROOT := $(abspath .cache/gmeow-tools/mdbook/$(MDBOOK_VERSION))
MDBOOK_BIN := $(MDBOOK_TOOL_ROOT)/bin/mdbook
# `b3sum` computes the lang source digest for `verify-lang-source-pin`. CI runner images do
# not ship it, so a CI lane that reaches the pin check installs exactly this release.
B3SUM_VERSION := 1.8.7
MDBOOK_SMOKE_OUT := $(abspath dist/mdbook-smoke)
# These consumers embed artifacts from the explicit producer, so a source-only
# prebuild cannot compile them before their exact prepared bytes exist.
RUST_PREBUILD_WORKSPACE_ARGS := --workspace --exclude gmeow-cli --exclude gmeow-lsp --exclude gmeow-gmn-wasm --exclude gmeow-validate-wasm
FIXTURE_TIMINGS_JSON ?=
SLICE_QUALITY_FORMAT ?= text
FIXTURE_TIMINGS_ARG := $(if $(FIXTURE_TIMINGS_JSON),--timings-json $(FIXTURE_TIMINGS_JSON),)
REASON_VERIFY_TIMINGS_JSON ?=
REASON_VERIFY_TIMINGS_ARG := $(if $(REASON_VERIFY_TIMINGS_JSON),--timings-json $(REASON_VERIFY_TIMINGS_JSON),)
BUNDLE_IMPORT_CACHE_ROOT ?= $(abspath .cache/gmeow-bundle-import)
# The root and exact source identity form one explicit PRODUCER-BOUND fixture selection.
# The explicit producer publishes it before tests; every exact-bundle consumer then loads
# the authenticated pack read-only. Synthetic and tamper cases deliberately miss the exact
# digest selector and continue through their small direct importer path.
BUNDLE_IMPORT_CACHE_ENV = GMEOW_BUNDLE_IMPORT_CACHE="$(BUNDLE_IMPORT_CACHE_ROOT)" GMEOW_BUNDLE_IMPORT_SOURCE_SHA256="$$(sha256sum generated/dist/gmeow.gts | cut -d ' ' -f1)"
BUNDLE_IMPORT_CACHE_ARGS = --bundle-import-cache-root "$(BUNDLE_IMPORT_CACHE_ROOT)" --expected-source-digest "$$(sha256sum generated/dist/gmeow.gts | cut -d ' ' -f1)"
TEST_FIXTURE_MANIFEST ?= $(abspath .cache/gmeow-sync/test-fixture-manifest-v2.json)
WASM_CODEBOOK_MANIFEST := $(abspath .cache/gmeow-sync/wasm-codebook-manifest-v2.json)
COMPILER_OWNER_MANIFEST := $(abspath .cache/gmeow-sync/compiler-owner-fixture-manifest-v2.json)
COMPILER_OWNER_FIXTURE_ENV = GMEOW_TEST_FIXTURE_MANIFEST="$(COMPILER_OWNER_MANIFEST)" GMEOW_TEST_FIXTURE_MANIFEST_SHA256="$$(sha256sum "$(COMPILER_OWNER_MANIFEST)" | cut -d ' ' -f1)"
DOCS_FIXTURE_MANIFEST := $(abspath .cache/gmeow-sync/docs-fixture-manifest-v2.json)
DOCS_FIXTURE_ENV = GMEOW_TEST_FIXTURE_MANIFEST="$(DOCS_FIXTURE_MANIFEST)" GMEOW_TEST_FIXTURE_MANIFEST_SHA256="$$(sha256sum "$(DOCS_FIXTURE_MANIFEST)" | cut -d ' ' -f1)"
# The selector is written only by the explicit producer. Each consumer receives its
# exact digest before process start, so a missing, stale, or test-mutated selector fails
# rather than causing a dependency walk or producer fallback.
TEST_FIXTURE_ENV = GMEOW_TEST_FIXTURE_MANIFEST="$(TEST_FIXTURE_MANIFEST)" GMEOW_TEST_FIXTURE_MANIFEST_SHA256="$$(sha256sum "$(TEST_FIXTURE_MANIFEST)" | cut -d ' ' -f1)"

# The CI-only breadth lane (`make heavy`). Every task here was lifted OFF `make check`
# because its runtime is dominated by breadth or by a repeat-for-confidence loop rather
# than by the change under test; each remains individually runnable by name.
HEAVY_TASKS := wasm-parity console-smoke acceptance bench-soak conformance-heavy medium-consumer-surface

# Real Make artifacts for expensive native build preparation. These replace
# environment sentinels: source timestamps decide when rebuilds are needed.
RUST_READY_STAMP := $(CARGO_TARGET_DIR)/.gmeow-rust-ready.stamp
RUST_INPUTS := Makefile Cargo.toml Cargo.lock .cargo/config.toml .config/nextest.toml rust-toolchain.toml $(shell find crates -type f \( -name Cargo.toml -o -name '*.rs' -o -name build.rs \) 2>/dev/null)
TEST_FIXTURE_TOOL ?= $(abspath scripts/gmeow-dev-route)

binaryen-pinned: ## Fetch the pinned binaryen release into BINARYEN_DIR, verify its SHA-256 and confirm the version.
	@test -x "$(BINARYEN_BIN)/wasm-opt" || { \
		mkdir -p "$(BINARYEN_DIR)" && \
		curl -fsSL -o "$(BINARYEN_DIR)/binaryen.tar.gz" "https://github.com/WebAssembly/binaryen/releases/download/$(BINARYEN_VER)/binaryen-$(BINARYEN_VER)-x86_64-linux.tar.gz" && \
		echo "$(BINARYEN_LINUX_X64_SHA256)  $(BINARYEN_DIR)/binaryen.tar.gz" | sha256sum -c - && \
		tar -xzf "$(BINARYEN_DIR)/binaryen.tar.gz" -C "$(BINARYEN_DIR)" --strip-components=1; } || { echo "ERROR: could not install binaryen $(BINARYEN_VER) into $(BINARYEN_DIR)"; exit 1; }
	@PATH="$(BINARYEN_BIN):$$PATH" wasm-opt --version | grep -q 'version $(BINARYEN_NUM)' || { echo "ERROR: $(BINARYEN_BIN)/wasm-opt does not report binaryen $(BINARYEN_NUM)"; exit 1; }
	@echo "OK: binaryen $(BINARYEN_VER) at $(BINARYEN_BIN)/wasm-opt"

print-binaryen-ver: ## Print the pinned binaryen release tag (CI provisions exactly this).
	@echo "$(BINARYEN_VER)"

.PHONY: print-binaryen-linux-x64-sha256
print-binaryen-linux-x64-sha256: ## Print the pinned Linux x86_64 Binaryen archive digest.
	@echo "$(BINARYEN_LINUX_X64_SHA256)"

print-mdbook-ver: ## Print the pinned mdBook lane-tool version (Pages caches exactly this).
	@echo "$(MDBOOK_VERSION)"

print-b3sum-ver: ## Print the pinned b3sum release (CI installs exactly this for the pin check).
	@echo "$(B3SUM_VERSION)"

.PHONY: help print-binaryen-ver print-mdbook-ver print-b3sum-ver \
	install producer-build producer-verify producer-recipe producer-contract-test cli-build consumer-cli-build-materialized fmt lint check-lint lint-issue-refs i18n-lint \
	validate gts-frame-profile-gate medium-gate medium-consumer-surface reason verify reason-verify rust-prebuild rust-build rust-test rust-docs check heavy check-sync \
	regen fanout commit normalize build project release release-sign-gts full-release verify-release release-publish clean \
	mappings wikidata coverage acceptance crossref audit \
	constitution-check crate-check lint-alignment doc-lint rust-gate test-corpus-purity conformance-heavy produce-conformance-heavy-test-fixtures verify-conformance-heavy-test-fixtures produce-test-fixtures produce-producer-independent-test-fixtures produce-producer-bound-test-fixtures produce-bundle-import-test-fixture verify-test-fixtures verify-producer-independent-test-fixtures verify-producer-bound-test-fixtures verify-bundle-import-test-fixture nextest nextest-evidence-tools nextest-archive nextest-archive-verify doctests coherence-gate-teeth clippy carrier-purity wasm \
	wasm-parity validate-wasm-pkg validate-wasm-pkg-test reason-wasm-pkg reason-wasm-pkg-test gmn-wasm-pkg gmn-wasm-pkg-test query-wasm-pkg query-wasm-pkg-test \
	mcp-wasm-pkg mcp-wasm-pkg-test mcp-core-wasm-pkg mcp-core-wasm-pkg-test \
	console-test console console-smoke console-assemble npm-publish-dry npm-consumable \
	lsp-build lsp-release lsp-sarif diagnostics-rust-sarif \
	slicetest conformance conformance-report insta-review slice-quality slice-quality-gate \
	fuzz-smoke bench bench-compare bench-golden-gate bench-soak rust-coverage mutants compliance-report perf-gate perf-sample perf-accept perf-ci-receipt \
	maint-bump-purrdf maint-extract maint-refresh-target-axioms maint-refresh-validate-asset maint-refresh-reason-asset maint-refresh-reason-witness maint-refresh-describe-witness maint-refresh-reviewed-coverage-golden maint-conformance-bless maint-refresh-gmn-asset maint-refresh-query-asset maint-wikidata-live \
	maint-extract maint-refresh-target-axioms maint-refresh-mcp-witness maint-refresh-mcp-asset maint-refresh-mcp-core-asset maint-refresh-mcp-assets \
	maint-wikidata-live \
	maint-wikidata-coverage maint-wikidata-audit \
	maint-quality maint-evals-score \
	maint-compliance-report-full maint-bench-baseline maint-bench-instructions \
	maint-bench-engines maint-bench-cost-baseline maint-medium-sweep maint-refresh-term-release-authority \
	maint-medium-model-facing-diff maint-rust-heavy \
	maint-mdbook-smoke \
	maint-pydantic-conformance \
	maint-external-corpora maint-tptp-corpus \
	maint-chasebench-corpus maint-gmn-cost-matrix

##@ Core Workflows

help: ## Show the task plan.
	@awk 'BEGIN {FS = ":.*## "; print "GMEOW task plan"} \
		/^##@ / {printf "\n%s\n", substr($$0, 5); next} \
		/^[A-Za-z0-9_.-]+:.*## / {printf "  \033[36m%-28s\033[0m %s\n", $$1, $$2}' \
		$(MAKEFILE_LIST)

install: ## Bootstrap a clean clone source-first: build ONLY the producer, materialize generated/ via sync, then build the consumer CLIs that embed the bundle.
	$(MAKE) producer-build
	$(MAKE) check-sync SYNC_MODE=update SYNC_OUTPUTS=all
	$(MAKE) consumer-cli-build-materialized
	$(MAKE) lsp-release

fmt: ## Rewrite Rust formatting with cargo fmt.
	cargo fmt

lint-issue-refs: ## Reject tracker/reviewer provenance across authored prose and branch-added lines.
	./scripts/lint-issue-refs.sh

test-corpus-scanner: ## Verify the corpus-purity scanner with inert source fixtures.
	./scripts/test-corpus-producer-scanner.sh

test-corpus-purity: test-corpus-scanner ## Reject every direct or indirect corpus producer reachable from tests.
	./scripts/lint-test-corpus-producers.sh

lint: check-sync-prerequisite-test ## Run fast source hygiene and inert docs prerequisite controls.
	pre-commit run --all-files --show-diff-on-failure

# Clippy is deliberately not a commit hook: it is a compiled whole-workspace gate owned
# exactly once by the dedicated `clippy` node. Both lint targets therefore run the same
# fast source hygiene with no skip environment or hidden second Rust build.
# `check-lint` reads only the git-tracked tree (`/generated/` is gitignored in full),
# which is why the DAG starts it immediately rather than after `sync`.
check-lint: check-sync-prerequisite-test
	pre-commit run --all-files --show-diff-on-failure

validate: ## Validate syntax, term annotations, merged SHACL, central mapping/statement/test DSL SHACL, and slice manifests.
	$(GMEOW_DEV) validate

reason: ## Run the native Docker-free EL/DL reasoning authority.
	$(GMEOW_DEV) reason --mode native

verify: ## Run native reasoned-graph negative tests.
	$(GMEOW_DEV) verify --mode native

reason-verify: ## Run native reasoning + reasoned-graph verify with one closure, then the math slice's frozen moded-builtin answers.
	$(GMEOW_DEV) reason-verify $(REASON_VERIFY_TIMINGS_ARG)

rust-build: test-corpus-purity $(RUST_READY_STAMP) ## Compile Rust workspace test binaries without running them.

rust-prebuild: test-corpus-purity ## Compile producer-independent CI test units separately from the optimized corpus producer.
	cargo nextest run --no-run --profile ci $(RUST_PREBUILD_WORKSPACE_ARGS)

.PHONY: clippy-prebuild
clippy-prebuild: test-corpus-purity ## Diagnose producer-independent Rust targets before corpus production; the full clippy gate remains required.
	cargo clippy $(RUST_PREBUILD_WORKSPACE_ARGS) --all-targets --keep-going -- -D warnings

rust-test: nextest doctests ## Run the Rust workspace tests (including carrier/coherence proofs) and doctests.

gts-frame-profile-gate: ## Enforce zstd-rsyncable level 12 on every materialized GTS payload frame, and the declared medium each frame is primed with.
	$(GMEOW_DEV) gts-frame-profile generated/dist/gmeow.gts

medium-gate: ## Audit the whole medium axis of the materialized bundle: every frame decoded, every envelope re-derived, every dictionary paid for, and the declared reader contract matched.
	$(call require-generated,generated/dist/gmeow.gts)
	$(GMEOW_DEV) medium-gate generated/dist/gmeow.gts

medium-consumer-surface: test-corpus-purity ## HEAVY (CI-only lane, `make heavy`) the two CONSUMER-SURFACE medium suites over the authenticated producer-materialized bundle.
	@# Lifted off `make check` under P6 criterion 2 (docs/GATE-AND-PIPELINE.md): each of
	@# these suites drives a shipped CLI over the whole authenticated producer bundle in
	@# place. They never write a runtime store, copy the bundle, or create tampered corpus
	@# derivatives; launching the production DAG again inside a test adds no contract.
	@#
	@# What they prove is a CONSUMER-verb contract over shipped bytes; the axis's own
	@# shipped bundle's medium is whole — stays on `make check` in the read-only
	@# `medium_bundle` audit. The default nextest filter
	@# excludes exactly these two binaries, so `maint-heavy` is the profile that can see
	@# them.
	@# There is deliberately no local regeneration fallback. The exact generated bundle,
	@# bundle-import cache, and stage receipts must already exist; every loader fails closed
	@# on a miss or identity mismatch before any consumer assertion runs.
	$(TEST_FIXTURE_ENV) $(BUNDLE_IMPORT_CACHE_ENV) cargo nextest run $(NEXTEST_ARCHIVE_REPLAY_ARGS) --profile maint-heavy \
	  -E '(package(gmeow-cli) & binary(medium_cli)) | (package(gmeow-dev-cli) & binary(medium_gate))'

rust-docs: verify-wasm-codebook ## Build Rust API docs and fail on broken or redundant public rustdoc links.
	RUSTDOCFLAGS="-D rustdoc::broken_intra_doc_links -D rustdoc::redundant_explicit_links -A rustdoc::private_intra_doc_links" cargo doc --workspace --no-deps

lsp-build: lsp-release ## Build the gmeow-lsp binary.

lsp-release: ## Build the gmeow-lsp release binary and stage it into dist/bin/ without compiling unrelated test binaries.
	cargo build -p gmeow-lsp --release
	mkdir -p dist/bin
	cp $(CARGO_TARGET_DIR)/release/gmeow-lsp dist/bin/gmeow-lsp
	@echo "gmeow-lsp release binary staged at dist/bin/gmeow-lsp"

producer-build: ## Build and authenticate the O3/thin-LTO producer independently of test/debug builds.
	cargo xtask producer build

producer-verify: ## Authenticate the staged producer against the current build recipe without compiling it.
	cargo xtask producer verify

.PHONY: pipeline-scope-check
pipeline-scope-check: ## Compare the authored pipeline scope query with both executable build profiles without running stage bodies.
	$(GMEOW_DEV) pipeline-scope-check

.PHONY: pipeline-run-grade
pipeline-run-grade: ## Grade the reads the last pipeline run recorded against the pipeline slice's recorded-read constraints; reads the run record and never runs the pipeline.
	$(GMEOW_DEV) pipeline-run-grade --outputs $(SYNC_OUTPUTS) --profile $(SYNC_PROFILE)

producer-recipe: ## Print the resolved producer recipe digest for exact binary-cache admission.
	@cargo xtask producer recipe

producer-contract-test: ## Verify executable authentication and resolved build-policy rejection on synthetic inputs.
	cargo test --locked -p gmeow-action-cache executable::tests
	cargo test --locked -p xtask producer::tests

.PHONY: source-identity-test source-extraction-plan source-extraction-apply source-extraction-verify-format producer-source-extraction-plan producer-source-extraction-apply producer-source-extraction-verify-format
source-identity-test: ## Exercise source identity and extraction controls on inert synthetic trees; no corpus production.
	cargo test --locked -p gmeow-build-inputs --all-targets

source-extraction-plan: source-identity-test ## Write a read-only native-kernel test-extraction plan with exact body-preservation evidence.
	mkdir -p .cache/integration
	cargo run --locked -p gmeow-build-inputs --bin extract-tests -- native-plan . .cache/integration/native-extraction-sources.json .cache/integration/native-extraction-plan.json

source-extraction-apply: ## Apply the exact reviewed zero-blocker native test-extraction plan; changed source or plan refuses.
	cargo run --locked -p gmeow-build-inputs --bin extract-tests -- apply . .cache/integration/native-extraction-plan.json .cache/integration/native-extraction-preservation.json

source-extraction-verify-format: ## Verify every formatted parent and moved test against the reviewed native extraction plan.
	cargo run --locked -p gmeow-build-inputs --bin extract-tests -- verify-format . .cache/integration/native-extraction-plan.json .cache/integration/native-extraction-format-preservation.json

producer-source-extraction-plan: source-identity-test ## Plan test extraction from the exact selected producer/controller module closure without producing a corpus.
	mkdir -p .cache/integration
	cargo xtask producer source-selection > .cache/integration/producer-source-selection.json
	cargo run --locked -p gmeow-build-inputs --bin extract-tests -- selected-plan . .cache/integration/producer-source-selection.json .cache/integration/producer-extraction-plan.json

producer-source-extraction-apply: ## Apply the reviewed producer test-extraction plan, refusing any changed source or unresolved blocker.
	cargo run --locked -p gmeow-build-inputs --bin extract-tests -- apply . .cache/integration/producer-extraction-plan.json .cache/integration/producer-extraction-preservation.json

producer-source-extraction-verify-format: ## Verify formatted producer test moves against the exact reviewed extraction plan.
	cargo run --locked -p gmeow-build-inputs --bin extract-tests -- verify-format . .cache/integration/producer-extraction-plan.json .cache/integration/producer-extraction-format-preservation.json

cli-build: ## Build the portable self-contained gmeow (x86-64-v3) from a clean checkout: one producer run, then stage and self-verify dist/bin/gmeow and its receipt.
	cargo xtask cli build

# Internal edge for workflows that already completed the one producer run: the same
# forced portable compile, staging and identity verification as `cli-build`, without
# the producer step. It deliberately has no fallback: both embedded assets must exist
# (or be named by GMEOW_BUNDLE_PATH / GMEOW_CODEBOOK_PATH) and build.rs fails closed
# if either is absent or empty.
consumer-cli-build-materialized:
	cargo xtask cli build --skip-producer

lsp-sarif: lsp-release ## Emit SARIF from all .ttl files in the workspace root (report-only).
	$(CARGO_TARGET_DIR)/release/gmeow-lsp sarif --out $(CARGO_TARGET_DIR)/lsp-sarif --category rust $$(find . -maxdepth 5 -name '*.ttl' -not -path './target/*' -not -path './.venv/*' | head -20) || true
	@echo "SARIF written to $(CARGO_TARGET_DIR)/lsp-sarif/gmeow-feedback.sarif"

diagnostics-rust-sarif: ## Emit the user-facing rust diagnostics SARIF via gmeow-lsp.
	$(MAKE) lsp-release
	$(CARGO_TARGET_DIR)/release/gmeow-lsp sarif --out dist/diagnostics/rust --category rust ontology/gmeow.ttl $(shell find conformance -name '*.logic')

check: verify-lang-source-pin ## Synchronize generated outputs, then run the local gate DAG (every task, accurate dependencies). THE developer entry point: it materializes generated/ AND gates, in one host-locked run.
	SYNC_MODE=update cargo xtask check $(CHECK_ARGS)

heavy: ## CI-ONLY breadth lane: the soak / whole-corpus / cross-toolchain gates lifted off `make check`. Refuses to run outside CI.
	@# `make check` must fail fast and deterministically on THIS branch's own changes.
	@# The tasks below fail on breadth instead: a repeat-for-confidence soak, a
	@# whole-external-corpus recall and native class-diagnostic sweeps, and a release wasm build plus
	@# Node execution lanes that SKIP locally whenever the wasm32 target or node is
	@# absent. Running them per-commit costs every developer minutes of wall clock for a
	@# signal that does not track the edit under test, so they run once per PR in CI.
	@#
	@# The refusal checks CI *and* a CI-vendor marker, so a developer who happens to have
	@# exported CI=true cannot trip this lane by accident. There is no override flag: to
	@# run one of these locally, run it by NAME (`make wasm-parity`), which is explicit.
	@if [ "$${CI:-}" != "true" ] || { [ "$${GITHUB_ACTIONS:-}" != "true" ] && [ "$${GITLAB_CI:-}" != "true" ] && [ -z "$${BUILDKITE_BUILD_ID:-}" ]; }; then \
		echo "make heavy is CI-ONLY: it needs CI=true plus a CI-vendor marker"; \
		echo "  (GITHUB_ACTIONS=true, GITLAB_CI=true, or BUILDKITE_BUILD_ID set)."; \
		echo "  saw: CI=$${CI:-<unset>} GITHUB_ACTIONS=$${GITHUB_ACTIONS:-<unset>}"; \
		echo "  These lanes are breadth-dominated, not change-dominated, so they do not"; \
		echo "  belong on a per-commit gate. Run 'make check' locally; to exercise one of"; \
		echo "  these deliberately, invoke it by name: $(HEAVY_TASKS)."; \
		exit 1; \
	fi
	@for t in $(HEAVY_TASKS); do echo "== heavy: $$t =="; $(MAKE) $$t || exit 1; done
	@echo "heavy lane passed: $(HEAVY_TASKS)"

# THE SINGLE PRODUCER. Exactly one Make target runs the regeneration pipeline, and
# this is it: the `check` DAG's root task (crates/xtask/src/main.rs CHECK_DAG),
# CI's cold-materialize + strict fixed-point steps, and every non-gate lane
# (install / build / release / release-publish / Pages) all drive THIS target.
# `cargo xtask cli build` (behind `make cli-build`) runs the identical producer
# command through the same runner (`cargo xtask producer run -- sync --mode update
# --outputs generated`) exactly once before compiling the consumer; it adds no
# second pipeline, and its `--skip-producer` form runs none.
# There is deliberately no second entry point — `gmeow-dev sync` takes the
# HOST-GLOBAL gate lock (dev_sync.rs::host_lock_path, the same file `cargo xtask
# check` locks), so a second invocable pipeline target does not merely repeat the
# work: the second run BLOCKS on the first, serialising a developer against
# themselves and against every other worktree on the machine. `make regen` was that
# second entry point; it now refuses (see below).
#
# generated/ is a gitignored local product, not a committed tree, so this is an
# INVERTED gate: it does not diff a fresh render against committed bytes, it
# PROJECTS the bundle fresh from source (an absent generated/ is a cache MISS,
# not a not-found error — see dev_sync.rs's manifest-hit check) and, in Check
# mode, proves that projection reproduces byte-identically on a second pass.
# `check` forces SYNC_MODE=update so this materializes the bundle+fanout from a
# clean clone before any downstream consumer-build task in the DAG runs; a
# standalone `make check-sync` (mode=check by default) treats a missing bundle as
# a hard-fail drift finding instead.
check-sync: ## The one pipeline producer: materialize (SYNC_MODE=update) or read-only verify (default) generated/ + the bundle. Scope with SYNC_OUTPUTS={generated,docs,all}, stream stages with SYNC_VERBOSE=1. You almost never want this directly — `make check` runs it for you and then gates.
	@# The docs-only fanout (`sync_docs`) REFERENCES the single `make build` output
	@# (dist/gmeow.jsonld / dist/gmeow.yamlld) instead of re-serializing it, so on a
	@# cold checkout that build output must exist before this pipeline's docs fanout
	@# runs. `SYNC_OUTPUTS=all` already orders this correctly in ONE pass (the pipeline
	@# run writes dist/gmeow.jsonld/.yamlld before sync_docs reads them); only the
	@# narrower `SYNC_OUTPUTS=docs` selection skips that pipeline-level dist/ write, so
	@# it alone needs an explicit materialize-then-build prerequisite here.
	@if [ "$(SYNC_OUTPUTS)" = "docs" ]; then \
		$(MAKE) check-sync SYNC_MODE=$(SYNC_MODE) SYNC_OUTPUTS=generated SYNC_VERBOSE=$(SYNC_VERBOSE) && \
		$(MAKE) build; \
	fi
	$(GMEOW_DEV) sync --mode $(SYNC_MODE) --outputs $(SYNC_OUTPUTS) --profile $(SYNC_PROFILE) --verdict $(SYNC_VERDICT) $(if $(filter 1 true yes on,$(strip $(SYNC_VERBOSE))),--verbose,) $(if $(strip $(SYNC_TIMINGS_JSON)),--timings-json $(SYNC_TIMINGS_JSON),)
	@# The docs scopes finish with the PDF compiler and the manifest seal, in the same mode:
	@# update writes gmeow.pdf and the manifest, check fails on a stale or missing one.
	@if [ "$(SYNC_OUTPUTS)" = "docs" ] || [ "$(SYNC_OUTPUTS)" = "all" ]; then \
		$(MAKE) docs-finish SYNC_MODE=$(SYNC_MODE); \
	fi

.PHONY: sync-verdict
sync-verdict: ## Fail unless a clean synchronization of the selected output and profile stands: reads the manifest only a clean pass writes and the authored inputs it is stamped with; never runs the pipeline.
	$(GMEOW_DEV) sync-verdict --outputs $(SYNC_OUTPUTS) --profile $(SYNC_PROFILE)

.PHONY: docs-finish
docs-finish: ## After a docs sync: compile gmeow.pdf from the synced gmeow.typ, then seal the docs release manifest (SYNC_MODE=check verifies both instead of writing).
	cargo run --release --locked -p docs-print --bin docs-print-pdf -- $(if $(filter update,$(SYNC_MODE)),,--check) dist/gmeow-docs/pdf/gmeow.typ generated/references/references.bib dist/gmeow-docs/pdf/gmeow.pdf
	$(GMEOW_DEV) docs-seal $(if $(filter update,$(SYNC_MODE)),,--check)

.PHONY: check-sync-prerequisite-test
check-sync-prerequisite-test: ## Verify docs prerequisite failure propagation using inert producer stubs.
	./scripts/test-check-sync-prerequisites.sh

i18n-lint: ## Reject malformed or mechanically corrupted committed translations.
	$(GMEOW_DEV) i18n lint

##@ Generated Artifacts And Outputs

regen: ## REFUSES — the pipeline has ONE producer. Run `make check` (materializes AND gates, one host-locked run) or, for artifacts without the gate, `make check-sync SYNC_MODE=update`.
	@# POISONED, not deprecated. `regen` ran the same pipeline `make check`'s DAG runs
	@# through `check-sync`, so the documented `make regen && make check` habit executed
	@# the whole pipeline TWICE — and because `gmeow-dev sync` takes the host-global gate
	@# lock, the second run did not even run concurrently: it blocked on the first, and
	@# queued every other worktree on the machine behind both.
	@#
	@# Nothing is lost. The work still happens, exactly once, in `check-sync`:
	@#   * verify your work        -> make check            (syncs in update mode, then gates)
	@#   * artifacts, no gate      -> make check-sync SYNC_MODE=update
	@#   * external docs fanout    -> make check-sync SYNC_MODE=update SYNC_OUTPUTS=docs
	@#   * clean-clone bootstrap   -> make install
	@#
	@# The refusal is UNCONDITIONAL: no env marker, no MAKELEVEL escape, no override
	@# variable. A hatch would just restore the double run under a longer name.
	@printf '%s\n' \
	  "make regen is REMOVED: the regeneration pipeline has exactly ONE producer target." \
	  "" \
	  "  'make regen' ran the same pipeline 'make check' runs through 'check-sync', and" \
	  "  'gmeow-dev sync' takes the HOST-GLOBAL gate lock — so 'make regen && make check'" \
	  "  did not regenerate twice in parallel, it queued the whole host behind itself." \
	  "" \
	  "Run instead:" \
	  "  make check                                       verify work (materializes, THEN gates)" \
	  "  make check-sync SYNC_MODE=update                 artifacts only, no gate" \
	  "  make check-sync SYNC_MODE=update SYNC_OUTPUTS=docs   external docs fanout" \
	  "  make install                                     clean-clone bootstrap" >&2
	@exit 1

fanout: ## Project the flat consumer tree back out of gmeow.gts (PIPELINE_SPINE §6).
	$(GMEOW_DEV) fanout

# MESSAGE and GMEOW_DEV reach the script through the ENVIRONMENT, never through
# recipe-text interpolation: `VAR="$(VAR)" cmd` has Make expand $(VAR) into the
# recipe's shell text BEFORE the shell parses it, so a MESSAGE carrying a double
# quote, a backtick, `$(...)`, or `;` breaks out of the quoting and executes.
# `export` hands the shell process the value directly, with no quoting round-trip,
# while preserving GMEOW_DEV's deliberate word-splitting inside the script.
commit: export GMEOW_DEV := $(GMEOW_DEV)
commit: export MESSAGE := $(MESSAGE)
commit: ## Synchronize artifacts, stage generator-owned outputs, and commit.
	@# Materialization is a recipe step, not a prerequisite: the single producer is
	@# read-only by default, and this lane needs it in update mode over every output
	@# family, which a prerequisite edge cannot express.
	$(MAKE) check-sync SYNC_MODE=update SYNC_OUTPUTS=all
	@scripts/commit-generated.sh

normalize: ## Rewrite authored ontology sources into canonical serialization.
	$(GMEOW_DEV) normalize

build: cli-build ## Build the Rust CLIs plus serializations and JSON-LD context into dist/.
	$(GMEOW_DEV) build

project: ## Project GMEOW data to schema.org/GeoSPARQL/vCard/FOAF/iCal/OWL-Time profiles.
	$(GMEOW_DEV) project

release: ## Materialize from source (update mode), native-reason, build, report, docs, and emit CrossRef deposit.
	# A release BUILDS the product from canonical sources — it must materialize, never
	# read-only check. generated/ is a git-ignored product, so a fresh release checkout
	# has no pre-materialized tree; force SYNC_MODE=update (mirroring how `check` forces
	# it) instead of the producer's read-only default, which would hard-fail the superset
	# gate ("no carrier representative") on the absent tree. Every output family is
	# materialized: a release ships the docs fanout and the runtime dist/ projections.
	$(MAKE) check-sync SYNC_MODE=update SYNC_OUTPUTS=all SYNC_PROFILE=release
	$(GMEOW_DEV) reason --mode native --merge
	$(MAKE) consumer-cli-build-materialized
	$(GMEOW_DEV) build
	$(MAKE) lsp-release
	$(MAKE) maint-compliance-report-full
	$(MAKE) crossref

release-sign-gts: ## Sign the regenerated GTS bundle for release packaging.
	@if [ -z "$(SIGN_KEY)" ]; then \
		echo "SIGN_KEY=/path/to/secret.asc is required"; exit 1; \
	fi
	$(GMEOW_DEV) compile-gts --profile release --sign-key "$(SIGN_KEY)" --public-key "$(PUBLIC_KEY)" --out "$(GTS_OUT)"

full-release: ## Signed release-as-evidence: gate + oracle lane + conformance + perf, folded + signed + DOI (§18).
	@if [ -z "$(SIGN_KEY)" ]; then \
		echo "SIGN_KEY=/path/to/secret.asc is required"; exit 1; \
	fi
	$(MAKE) check SYNC_PROFILE=release
	$(MAKE) conformance
	$(MAKE) conformance-report
	$(MAKE) bench-compare
	$(MAKE) maint-compliance-report-full
	$(GMEOW_DEV) release-bundle \
		--sign-key "$(SIGN_KEY)" --public-key "$(PUBLIC_KEY)" \
		--out "$(GTS_OUT)" --source generated/dist/gmeow.gts \
		--issued-at "$(RELEASE_ISSUED_AT)" \
		--evidence "generated/diagnostics/shacl.sarif:application/sarif+json:attestationTypeQualityReport:shacl:SHACL diagnostics SARIF" \
		--evidence "dist/compliance-report.ttl:text/turtle:attestationTypeQualityReport:compliance:Compliance report" \
		--evidence "generated/conformance/verdicts.json:application/json:attestationTypeConformanceVerdict:conformance:Logic conformance suite verdicts" \
		--evidence "bench/baseline.json:application/json:attestationTypeQualityReport:perf:Perf baseline"
	$(MAKE) verify-release
	$(MAKE) crossref
	@echo "full-release: signed evidence bundle written to $(GTS_OUT)"

verify-release: ## Consumer verification of a signed release bundle: signature + trust policy + attestation frames + current dictionary evidence (§18).
	@if [ ! -f "$(GTS_OUT)" ]; then \
		echo "no signed release bundle at $(GTS_OUT); run 'make full-release SIGN_KEY=...' first"; exit 1; \
	fi
	cargo run --release --locked -p gmeow-cli -- verify-release-bundle --require-dictionary-evidence --bundle "$(GTS_OUT)" $(if $(PUBLIC_KEY),--public-key "$(PUBLIC_KEY)",)
	@echo "verify-release: signature + trust policy + attestation frames + current dictionary evidence verified over $(GTS_OUT)"

release-publish: ## USER-driven publish of a verified signed bundle: content-addressed GitHub release + Crossref DOI deposit (§18 step 7).
	@if [ ! -f "$(GTS_OUT)" ]; then \
		echo "no signed release bundle at $(GTS_OUT); run 'make full-release SIGN_KEY=...' first"; exit 1; \
	fi
	@if [ -z "$(RELEASE_TAG)" ]; then \
		echo "RELEASE_TAG=vX.Y.Z is required (names the GitHub release)"; exit 1; \
	fi
	$(MAKE) verify-release
	$(MAKE) crossref
	$(MAKE) check-sync SYNC_MODE=update SYNC_OUTPUTS=docs SYNC_PROFILE=release
	$(GMEOW_DEV) docs-package --out dist/gmeow-docs.tar
	sha256sum "$(GTS_OUT)" "$(GTS_OUT).ingestion.cbor" > "$(GTS_OUT).sha256"
	@echo "release bundle native content heads (BLAKE3):"
	@# The staged binary from `make cli-build`; a non-clean inventory exits non-zero and stops the publish.
	@test -x dist/bin/gmeow || { echo "dist/bin/gmeow is missing; run 'make cli-build' first"; exit 1; }
	dist/bin/gmeow gts heads "$(GTS_OUT)"
	gh release create "$(RELEASE_TAG)" \
		"$(GTS_OUT)" "$(GTS_OUT).ingestion.cbor" "$(GTS_OUT).sha256" dist/crossref-deposit.xml \
		dist/gmeow-docs.tar dist/gmeow-docs.tar.blake3 \
		dist/gmeow-docs/manifest/docs-manifest.ttl dist/gmeow-docs.manifest.ttl.blake3 \
		--title "GMEOW $(RELEASE_TAG) — signed release-as-evidence bundle" \
		--notes "Signed, content-addressed release bundle (§18). Verify with \`make verify-release\` or \`gmeow gts verify gmeow.gts\`; download integrity via the .sha256 sidecar; native content address via \`gmeow gts heads gmeow.gts\`. The attached Crossref deposit is over the always-latest concept DOI (version-agnostic by design). The attached dist/gmeow-docs.tar is the external documentation distribution (site/mdbook/pdf/snippets/pydantic/okf/jsonld/yamlld), content-addressed by its .blake3 sidecar; dist/gmeow-docs/manifest/docs-manifest.ttl is the DCAT release manifest for those distributions, content-addressed by its own dist/gmeow-docs.manifest.ttl.blake3 sidecar (kept OUTSIDE the archived tree so re-packaging stays idempotent)."
	@if [ -n "$(CROSSREF_USER)" ] && [ -n "$(CROSSREF_PASS)" ]; then \
		echo "submitting Crossref deposit as $(CROSSREF_USER) ..."; \
		curl -fsS -F 'operation=doMDUpload' -F 'login_id=$(CROSSREF_USER)' \
			-F 'login_passwd=$(CROSSREF_PASS)' -F 'fname=@dist/crossref-deposit.xml' \
			"$(CROSSREF_DEPOSIT_URL)"; \
		echo "Crossref deposit submitted."; \
	else \
		echo "DOI registration PENDING: set CROSSREF_USER + CROSSREF_PASS to submit, or run:"; \
		echo "  curl -F operation=doMDUpload -F login_id=\$$CROSSREF_USER -F login_passwd=\$$CROSSREF_PASS -F fname=@dist/crossref-deposit.xml $(CROSSREF_DEPOSIT_URL)"; \
	fi
	@echo "release-publish: published $(RELEASE_TAG) ($(GTS_OUT) + .sha256 + crossref deposit + docs distribution tar/manifest + .blake3 sidecars)."

clean: ## Remove ephemeral build artifacts.
	rm -rf dist docs/_generated .stamps $(RUST_READY_STAMP)
	@echo "cleaned ephemeral artifacts"

##@ Project Gates

mappings: ## Build alignment axioms and VoID linksets from SSSOM mappings.
	$(GMEOW_DEV) mappings

wikidata: ## Validate Wikidata QID/PID syntax in mappings, offline.
	$(GMEOW_DEV) wikidata

coverage: ## Gate vendored entity-slice class and predicate coverage.
	$(GMEOW_DEV) coverage --gaps --min-class 0.92 --min-predicate 0.85

slice-quality: ## Score one slice against the slice-quality rubric (advisory). Usage: make slice-quality SLICE=slices/core/tags
	$(GMEOW_DEV) slice-quality $(if $(strip $(SLICE)),$(SLICE),--all) --format $(SLICE_QUALITY_FORMAT)

.PHONY: slice-quality-projection-debt
slice-quality-projection-debt: ## Report live repository projection residue and exact budget headroom.
	$(GMEOW_DEV) slice-quality-projection-debt

# NOT a producer, and deliberately NOT poisoned like `regen`. The 84-slice SCORING
# sweep this gate used to repeat now happens exactly once, inside the pipeline
# (`stage-source-load` -> `gmeow_slice_quality::assessment_artifacts_with_catalog`,
# projected to generated/quality/gmeow.quality-assessment.nt); this target LOADS that
# record — hard-failing unless its `gmeow:versionFingerprint` matches the authored
# sources on disk — and then runs the enforcement passes that exist nowhere else:
# rubric binding/completeness/stale-exemption, coat distinctiveness, the roll-up tier
# ratchet, the per-axis floors, residue ceilings, and floor monotonicity. It runs no
# pipeline stage and takes no host gate lock, `make check`'s DAG spawns THIS target,
# and CI's ontology-misc job is the only place the ratchet runs on a PR. Refusing it
# would delete enforcement, not duplication.
slice-quality-gate: ## Enforce the opt-in slice-quality tier ratchet (reads the recorded quality-assessment record; never re-scores).
	$(GMEOW_DEV) slice-quality-gate

slice-quality-seed-floors: ## Emit gmeow:AxisFloorCommitment TTL for live scores to seed a NEW axis's floors (one-shot). Usage: make slice-quality-seed-floors AXIS=axisShapeMigration (or ALL_AXES=1)
	$(GMEOW_DEV) slice-quality-seed-floors $(if $(strip $(AXIS)),--axis $(AXIS),)$(if $(strip $(ALL_AXES)),--all-axes,)

acceptance: ## HEAVY (CI-only lane, `make heavy`) full transpile-recall gate over every external RDF snapshot.
	$(GMEOW_DEV) acceptance $(if $(strip $(ACCEPTANCE_MIN_RECALL)),--min-recall $(ACCEPTANCE_MIN_RECALL),)

crossref: ## Generate the CrossRef DOI deposit XML.
	$(GMEOW_DEV) crossref

audit: ## Run claim audit gates over the worked fixture.
	$(GMEOW_DEV) audit tests/fixtures/coverage/hallucination-kg.ttl

constitution-check: ## Verify every constitutional principle has live enforcement.
	$(GMEOW_DEV) constitution-check

crate-check: ## Verify Rust crate layering and acyclic crate DAGs.
	$(GMEOW_DEV) crate-check

helpers-hygiene: ## Prove helpers-ledger.toml holds (one home per job, PurRDF's where it exists), duplication debt only shrinks, and no replaced dependency returns.
	cargo run -q --locked -p helper-census -- --self-test
	python3 scripts/check-shared-helpers.py --self-test
	python3 scripts/check-shared-helpers.py
	python3 scripts/check-banned-deps.py --self-test
	python3 scripts/check-banned-deps.py
	python3 scripts/check-hash-domains.py --self-test

lint-alignment: ## Lint SSSOM mappings for inverse and domain/range mismatches.
	$(GMEOW_DEV) lint-alignment

doc-lint: ## Lint ontology-docs for dangling links and coverage gaps.
	$(call require-generated,generated/catalog/constraint-catalog.nq)
	$(call require-generated,generated/catalog/term-content-manifest.nq)
	$(GMEOW_DEV) doc-lint

# The three Rust lanes are INDEPENDENT once `rust-build` has warmed the workspace: none
# reads another's output, so the `check` DAG schedules them as concurrent siblings.
# Carrier purity and coherence teeth live in the single nextest inventory/archive rather
# than spawning duplicate workspace builds. `rust-gate` remains the aggregate alias.
rust-gate: rust-build clippy nextest doctests ## Aggregate alias: the whole Rust surface; nextest owns carrier/coherence proofs from the shared inventory.
	@echo "rust-gate: clippy, nextest (including carrier/coherence), and doctests all passed"

produce-test-fixtures: ## Explicitly produce exact content-addressed corpus fixtures with the optimized producer before tests.
	@# This is a producer DAG stage, not test setup. No test target invokes it.
	$(BUNDLE_IMPORT_CACHE_ENV) $(GMEOW_DEV) test-fixtures produce --scope all $(BUNDLE_IMPORT_CACHE_ARGS) $(FIXTURE_TIMINGS_ARG)

produce-producer-independent-test-fixtures: ## Explicitly produce optimized DAG-stage fixtures before generated/ is available.
	$(GMEOW_DEV) test-fixtures produce --scope producer-independent $(FIXTURE_TIMINGS_ARG)

.PHONY: produce-wasm-codebook
produce-wasm-codebook: ## Produce only the authenticated browser codebook closure before rebuilding assets.
	$(GMEOW_DEV) test-fixtures produce --scope wasm-codebook $(FIXTURE_TIMINGS_ARG)

.PHONY: produce-compiler-owner-test-fixtures verify-compiler-owner-test-fixtures nextest-compiler-owner
produce-compiler-owner-test-fixtures: ## Explicitly produce only authenticated compiler-owned module fixtures.
	$(GMEOW_DEV) test-fixtures produce --scope compiler-owner $(FIXTURE_TIMINGS_ARG)

verify-compiler-owner-test-fixtures: ## Authenticate the compiler-owner closure and outputs against current inputs read-only.
	$(COMPILER_OWNER_FIXTURE_ENV) $(TEST_FIXTURE_TOOL) test-fixtures verify --scope compiler-owner

nextest-compiler-owner: test-corpus-purity verify-compiler-owner-test-fixtures ## Run an explicit NEXTEST_FILTER against compiler-owner fixtures without any producer path.
	@test -n "$(strip $(NEXTEST_FILTER))" || { echo "NEXTEST_FILTER is required for nextest-compiler-owner"; exit 2; }
	$(COMPILER_OWNER_FIXTURE_ENV) cargo nextest run --manifest-path $(CURDIR)/Cargo.toml --profile ci -p gmeow-pipeline --lib $(NEXTEST_FILTER_ARG) --no-tests=fail

.PHONY: produce-docs-test-fixtures verify-docs-test-fixtures nextest-docs-fixtures
produce-docs-test-fixtures: ## Produce the complete authenticated docs fixture selection before bundle materialization.
	$(GMEOW_DEV) test-fixtures produce --scope docs $(FIXTURE_TIMINGS_ARG)

verify-docs-test-fixtures: ## Authenticate the selected docs model, render actions and catalog artifacts read-only.
	$(DOCS_FIXTURE_ENV) $(TEST_FIXTURE_TOOL) test-fixtures verify --scope docs

nextest-docs-fixtures: test-corpus-purity ## Run the documentation goldens with the authenticated docs selector.
	export $(DOCS_FIXTURE_ENV) && \
	  $(TEST_FIXTURE_TOOL) test-fixtures verify --scope docs && \
	  cargo nextest run --manifest-path $(CURDIR)/Cargo.toml --profile ci \
	  -p gmeow-docs --test render_golden --test pydantic_rust_tabs_golden $(NEXTEST_FILTER_ARG) --no-tests=fail

produce-producer-bound-test-fixtures: ## Explicitly produce docs plus exact generated-bundle import fixtures before archive/test execution.
	$(BUNDLE_IMPORT_CACHE_ENV) $(GMEOW_DEV) test-fixtures produce --scope producer-bound $(BUNDLE_IMPORT_CACHE_ARGS) $(FIXTURE_TIMINGS_ARG)

produce-bundle-import-test-fixture: ## Explicitly produce only exact bundle-bound fixtures for focused consumer diagnosis.
	$(BUNDLE_IMPORT_CACHE_ENV) $(GMEOW_DEV) test-fixtures produce --scope bundle $(BUNDLE_IMPORT_CACHE_ARGS) $(FIXTURE_TIMINGS_ARG)

produce-conformance-heavy-test-fixtures: ## Explicitly produce exhaustive native divergence observations after the required fixture selector exists.
	$(GMEOW_DEV) test-fixtures produce --scope conformance-heavy $(FIXTURE_TIMINGS_ARG)

verify-conformance-heavy-test-fixtures: ## Authenticate the separately selected exhaustive divergence observations read-only.
	$(TEST_FIXTURE_ENV) $(TEST_FIXTURE_TOOL) test-fixtures verify --scope conformance-heavy

conformance-heavy: rust-build produce-conformance-heavy-test-fixtures verify-conformance-heavy-test-fixtures ## HEAVY (CI-only lane, `make heavy`) exhaustive native OWL-Full divergence and class-diagnostic corpus.
	$(TEST_FIXTURE_ENV) $(BUNDLE_IMPORT_CACHE_ENV) cargo nextest run --profile maint-heavy --run-ignored all \
	  -E 'package(gmeow-pipeline) & (test(stages::conformance::corpus_tests::full_divergence_gate::) | test(exhaustive_class_diagnostic_soundness_sweep))'

verify-test-fixtures: ## Authenticate all required test fixtures read-only; fail on every miss or identity mismatch.
	$(TEST_FIXTURE_ENV) $(BUNDLE_IMPORT_CACHE_ENV) $(TEST_FIXTURE_TOOL) test-fixtures verify --scope all $(BUNDLE_IMPORT_CACHE_ARGS)

verify-producer-independent-test-fixtures: ## Authenticate producer-selected DAG-stage fixtures read-only.
	$(TEST_FIXTURE_ENV) $(TEST_FIXTURE_TOOL) test-fixtures verify --scope producer-independent

.PHONY: verify-wasm-codebook
verify-wasm-codebook: ## Authenticate the exact producer-built browser codebook read-only.
	$(TEST_FIXTURE_ENV) $(TEST_FIXTURE_TOOL) test-fixtures verify --scope wasm-codebook

verify-producer-bound-test-fixtures: ## Authenticate docs and exact generated-bundle import fixtures read-only.
	$(TEST_FIXTURE_ENV) $(BUNDLE_IMPORT_CACHE_ENV) $(TEST_FIXTURE_TOOL) test-fixtures verify --scope producer-bound $(BUNDLE_IMPORT_CACHE_ARGS)

verify-bundle-import-test-fixture: ## Authenticate only the exact generated-bundle import fixture read-only.
	$(TEST_FIXTURE_ENV) $(BUNDLE_IMPORT_CACHE_ENV) $(TEST_FIXTURE_TOOL) test-fixtures verify --scope bundle $(BUNDLE_IMPORT_CACHE_ARGS)

nextest: rust-build verify-test-fixtures ## Run the Rust workspace test suite on the gate profile without any corpus producer path.
	$(TEST_FIXTURE_ENV) $(BUNDLE_IMPORT_CACHE_ENV) cargo nextest run --profile ci $(RUST_TEST_WORKSPACE_ARGS) $(NEXTEST_PARTITION_ARG) $(NEXTEST_FILTER_ARG)

.PHONY: nextest-synthetic test-corpus-scanner
nextest-synthetic: test-corpus-purity ## Run selected synthetic tests without a corpus. Run make maint-native-receipt-vectors before selecting native receipt reference cases.
	@test -n "$(strip $(NEXTEST_FILTER))" || { echo "NEXTEST_FILTER is required for nextest-synthetic"; exit 2; }
	@# This diagnostic selection uses the producer-independent workspace build graph.
	@# It grants no corpus access: selected corpus consumers fail in their authenticated
	@# loader even if the invoking shell carried credentials from a previous full run.
	unset GMEOW_TEST_FIXTURE_MANIFEST GMEOW_TEST_FIXTURE_MANIFEST_SHA256 && \
	  cargo nextest run --profile ci $(RUST_PREBUILD_WORKSPACE_ARGS) $(NEXTEST_FILTER_ARG) --no-tests=fail

nextest-evidence-tools: ## Build the exact report-only resource/JUnit tools shipped beside the test archive.
	mkdir -p $(dir $(NEXTEST_ARCHIVE))
	cargo build --profile test -p gmeow-perf-evidence --bins
	cp $(CARGO_TARGET_DIR)/debug/junit-inventory $(NEXTEST_JUNIT_INVENTORY)
	cp $(CARGO_TARGET_DIR)/debug/perf-sample $(NEXTEST_PERF_SAMPLE)
	cp $(CARGO_TARGET_DIR)/debug/perf-accept $(NEXTEST_PERF_ACCEPT)

nextest-archive: rust-build nextest-evidence-tools verify-test-fixtures ## Build one authenticated CI-profile nextest archive after read-only fixture verification.
	mkdir -p $(dir $(NEXTEST_ARCHIVE))
	cargo nextest archive --profile ci --workspace --archive-file $(NEXTEST_ARCHIVE)
	./scripts/nextest-archive-receipt.sh write $(NEXTEST_ARCHIVE) $(NEXTEST_ARCHIVE_RECEIPT) $(NEXTEST_SHARDS) $(NEXTEST_VERSION)

nextest-archive-verify: ## Verify an existing nextest archive receipt and exact slice partition coverage.
	./scripts/nextest-archive-receipt.sh verify $(NEXTEST_ARCHIVE) $(NEXTEST_ARCHIVE_RECEIPT) $(NEXTEST_SHARDS) $(NEXTEST_VERSION)

doctests: rust-build ## Run the Rust workspace doctests.
	cargo test --doc $(RUST_TEST_WORKSPACE_ARGS)

coherence-gate-teeth: rust-build verify-bundle-import-test-fixture ## Run the whole-ontology poisoned-witness and relator-mediation gate-teeth proofs.
	$(TEST_FIXTURE_ENV) $(BUNDLE_IMPORT_CACHE_ENV) cargo nextest run $(RUST_TEST_WORKSPACE_ARGS) --ignore-default-filter -E 'package(gmeow-logic) & test(/whole_bundle_.*gate/)'

clippy: rust-build ## Run cargo clippy on all Rust targets with warnings as errors.
	cargo clippy --all-targets -- -D warnings

carrier-purity: rust-build ## Prove the pipeline inter-stage carrier/transport path uses no oxigraph Store accumulation (C11).
	@# STRUCTURAL gate: the composed value rides the native RdfDataset/PipelineBundle
	@# carrier (RdfDataset::union), and `snapshot`'s named-graph assembly + the SOLE
	@# `emit_gts` byte emitter create no oxigraph `Store` to accumulate/union/round-trip
	@# the carried RDF. The test scans the carrier modules' PRODUCTION source for a
	@# reintroduced `Store::new()` / `store_from_dataset` / `dataset_from_store` and FAILS
	@# if one returns. The carrier's typed-literal value-space canonicalization is now
	@# NATIVE (gmeow_xsd::parse_by_iri + XsdValue::canonical_lexical), so there is NO
	@# sanctioned-exception residual — the former `canonicalize_quad_literals` transient
	@# `Store` is gone. Excludes source-file parsing / the DAG loader (ingestion, not
	@# transport). The bundled negative-arm unit test proves the detector flags a
	@# reintroduced accumulation.
	cargo nextest run -p gmeow-pipeline --test carrier_purity --ignore-default-filter
	@echo "OK: pipeline carrier/transport path is oxigraph-Store-free (native gmeow_xsd literal canon, no sanctioned residual)"


wasm: verify-wasm-codebook ## Prove gmeow's wasm-clean crates (logic-compile + Tier-1 validator + reasoner + GMN codec + MCP engine) build for wasm32.
	@# gmeow's own wasm-first crates MUST compile to wasm32 with a reasoning-runtime-free
	@# dep tree. The RDF/wasm query engine is gmeow's own `gmeow-query-wasm`, built from
	@# the workspace purrdf pin, so every engine this repo ships is proven here. The
	@# target's absence is a SKIP
	@# locally but a hard FAIL in CI, so the wasm-clean criterion is never silently
	@# unverified on the gating path.
	@if rustc --print target-list | grep -qx wasm32-unknown-unknown && rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown; then \
		echo "== compiler proof: gmeow-logic-compile (pure parse->IR->project) builds for wasm32 =="; \
		$(WASM_CARGO) build -p gmeow-logic-compile --target wasm32-unknown-unknown || { echo "FAIL: gmeow-logic-compile does not build for wasm32-unknown-unknown"; exit 1; }; \
		echo "== purity gate: no reasoning-runtime crate may appear in the gmeow-logic-compile wasm dep tree =="; \
		for forbidden in oxigraph oxrocksdb tokio pyo3; do \
			if $(WASM_CARGO) tree -p gmeow-logic-compile -e no-dev --target wasm32-unknown-unknown -i $$forbidden >/dev/null 2>&1; then \
				echo "FAIL: gmeow-logic-compile leaked $$forbidden into its wasm dependency tree:"; \
				$(WASM_CARGO) tree -p gmeow-logic-compile -e no-dev --target wasm32-unknown-unknown -i $$forbidden; \
				exit 1; \
			fi; \
		done; \
		echo "== validator proof: gmeow-validate (Tier-1 core) + gmeow-validate-wasm (Tier-1 SHACL + the GMN-1 codec validator) build for wasm32 =="; \
		: "Build the Tier-1 library surface; CI evidence tools have separate package ownership."; \
		$(WASM_CARGO) build -p gmeow-validate --lib --target wasm32-unknown-unknown || { echo "FAIL: gmeow-validate library does not build for wasm32-unknown-unknown"; exit 1; }; \
		: "gmeow-validate-wasm now also carries the GMN-1 validator (gmn_validate: gmn1_read against the embedded codebook). Its build pulls gmeow-lang-bridge's codec + dictionary; the codec path is reasoner-free and its tiktoken-rs glyph-cost analytics are cfg(not(wasm32))-gated off, so this same build proves the GMN path compiles wasm-clean."; \
		$(WASM_CARGO) build -p gmeow-validate-wasm --target wasm32-unknown-unknown || { echo "FAIL: gmeow-validate-wasm does not build for wasm32-unknown-unknown"; exit 1; }; \
		echo "== purity gate: no reasoner / native-only crate may appear in the validator wasm dep tree (incl. the GMN-1 codec path) =="; \
		: "rayon is intentionally NOT forbidden — it cross-compiles to wasm32 and degrades to sequential when threads are unavailable (wasm-safe data-parallelism, not a reasoner/native-only crate); purrdf's RDF/SHACL core uses it and the wasm build links cleanly"; \
		: "gmeow-logic is the native DL reasoning runtime — it must NEVER reach the GMN-1 (or Tier-1) wasm validator; tiktoken-rs is the native-only glyph-cost BPE vocabulary that gmn_validate does not use. Both are forbidden here so a future leak into the GMN path (e.g. an un-gated gmn_symbology import) hard-fails."; \
		for vpkg in gmeow-validate gmeow-validate-wasm; do \
			for forbidden in gmeow-logic oxigraph oxrocksdb tokio pyo3 ureq duckdb ring tiktoken-rs; do \
				if $(WASM_CARGO) tree -p $$vpkg -e no-dev --target wasm32-unknown-unknown 2>/dev/null | grep -qE "(^| )$$forbidden v[0-9]"; then \
					echo "FAIL: $$vpkg leaked $$forbidden into its wasm dependency tree:"; \
					$(WASM_CARGO) tree -p $$vpkg -e no-dev --target wasm32-unknown-unknown 2>/dev/null | grep -E "(^| )$$forbidden v[0-9]"; \
					exit 1; \
				fi; \
			done; \
		done; \
		echo "== reasoner proof: gmeow-reason-wasm (the native structured-DL chase) builds for wasm32 =="; \
		$(WASM_CARGO) build -p gmeow-reason-wasm --target wasm32-unknown-unknown || { echo "FAIL: gmeow-reason-wasm does not build for wasm32-unknown-unknown"; exit 1; }; \
		echo "== purity gate: no native-only crate may appear in the reasoner wasm dep tree (gmeow-logic + rayon ARE allowed — the reasoner runs serially on wasm) =="; \
		for forbidden in oxigraph oxrocksdb tokio pyo3 ureq duckdb ring nemo scryer; do \
			if $(WASM_CARGO) tree -p gmeow-reason-wasm -e no-dev --target wasm32-unknown-unknown 2>/dev/null | grep -qE "(^| )$$forbidden v[0-9]"; then \
				echo "FAIL: gmeow-reason-wasm leaked $$forbidden into its wasm dependency tree:"; \
				$(WASM_CARGO) tree -p gmeow-reason-wasm -e no-dev --target wasm32-unknown-unknown 2>/dev/null | grep -E "(^| )$$forbidden v[0-9]"; \
				exit 1; \
			fi; \
		done; \
		echo "== GMN codec proof: gmeow-gmn-wasm (GMN-0<->GMN-1 transcode) builds for wasm32 =="; \
		$(WASM_CARGO) build -p gmeow-gmn-wasm --target wasm32-unknown-unknown || { echo "FAIL: gmeow-gmn-wasm does not build for wasm32-unknown-unknown"; exit 1; }; \
		for forbidden in oxigraph oxrocksdb tokio pyo3 ureq duckdb ring; do \
			if $(WASM_CARGO) tree -p gmeow-gmn-wasm -e no-dev --target wasm32-unknown-unknown 2>/dev/null | grep -qE "(^| )$$forbidden v[0-9]"; then \
				echo "FAIL: gmeow-gmn-wasm leaked $$forbidden into its wasm dependency tree:"; \
				$(WASM_CARGO) tree -p gmeow-gmn-wasm -e no-dev --target wasm32-unknown-unknown 2>/dev/null | grep -E "(^| )$$forbidden v[0-9]"; \
				exit 1; \
			fi; \
		done; \
		echo "== query engine proof: gmeow-query-wasm (RDF 1.2 parse/serialize/SPARQL) builds for wasm32 =="; \
		$(WASM_CARGO) build -p gmeow-query-wasm --target wasm32-unknown-unknown || { echo "FAIL: gmeow-query-wasm does not build for wasm32-unknown-unknown"; exit 1; }; \
		: "The STRICTEST forbidden set: the playground engine is purrdf-only, so the native reasoning runtime (gmeow-logic) and the native-only glyph BPE (tiktoken-rs) are banned here as well as the socket/thread/DB crates."; \
		for forbidden in gmeow-logic oxigraph oxrocksdb tokio pyo3 ureq duckdb ring tiktoken-rs nemo scryer; do \
			if $(WASM_CARGO) tree -p gmeow-query-wasm -e no-dev --target wasm32-unknown-unknown 2>/dev/null | grep -qE "(^| )$$forbidden v[0-9]"; then \
				echo "FAIL: gmeow-query-wasm leaked $$forbidden into its wasm dependency tree:"; \
				$(WASM_CARGO) tree -p gmeow-query-wasm -e no-dev --target wasm32-unknown-unknown 2>/dev/null | grep -E "(^| )$$forbidden v[0-9]"; \
				exit 1; \
			fi; \
		done; \
		echo "OK: gmeow-logic-compile + the wasm Tier-1 validator + the wasm reasoner + the wasm GMN codec + the wasm query engine build for wasm32 (dep trees are native-runtime-free)"; \
		echo "== MCP engine proof: gmeow-mcp-wasm (the demand-loaded REASONING segment) builds for wasm32 =="; \
		$(WASM_CARGO) build -p gmeow-mcp-wasm --target wasm32-unknown-unknown || { echo "FAIL: gmeow-mcp-wasm does not build for wasm32-unknown-unknown"; exit 1; }; \
		echo "== purity gate: no native-only crate may appear in the MCP engine wasm dep tree (gmeow-logic + rayon ARE allowed — the engine reasons serially on wasm) =="; \
		: "tempfile is the NATIVE half of the mcp storage seam (atomic library appends). It does not cross-compile to wasm32, so it is cfg(not(target_arch = \"wasm32\"))-gated in crates/mcp; forbidding it here proves that gate holds and the browser backend is the one in play."; \
		: "gmeow-transcode / gmeow-docs-catalog are the two dependencies ONLY the core segment reaches, and tiktoken-rs is the ~1.7 MB cl100k vocabulary lang-bridge's glyph-cost feature carries. All three forbidden here is what makes this image a genuine DELTA rather than a superset of the core image — the exact regression that made the old heavy segment duplicate every core byte on disk."; \
		for forbidden in gmeow-transcode gmeow-docs-catalog tiktoken-rs oxigraph oxrocksdb tokio pyo3 ureq duckdb ring nemo scryer tempfile; do \
			if $(WASM_CARGO) tree -p gmeow-mcp-wasm -e no-dev --target wasm32-unknown-unknown 2>/dev/null | grep -qE "(^| )$$forbidden v[0-9]"; then \
				echo "FAIL: gmeow-mcp-wasm leaked $$forbidden into its wasm dependency tree:"; \
				$(WASM_CARGO) tree -p gmeow-mcp-wasm -e no-dev --target wasm32-unknown-unknown 2>/dev/null | grep -E "(^| )$$forbidden v[0-9]"; \
				exit 1; \
			fi; \
		done; \
		echo "== lean-core proof: gmeow-mcp-core-wasm (the SAME 38-tool surface, reasoning segment demand-loaded) builds for wasm32 =="; \
		$(WASM_CARGO) build -p gmeow-mcp-core-wasm --target wasm32-unknown-unknown || { echo "FAIL: gmeow-mcp-core-wasm does not build for wasm32-unknown-unknown"; exit 1; }; \
		echo "== segment gate: the reasoning segment must be ABSENT from the lean core's wasm dep tree =="; \
		: "This is the whole claim of the crate, so it is a dep-tree assertion rather than a comment. gmeow-logic (the DL reasoner) and gmeow-slice-quality (the rubric kernel over it) are what the first-load image exists to NOT carry; if either reappears the byte win is gone and the tiering is theatre. tiktoken-rs is forbidden on BOTH sides: no image may carry the cl100k vocabulary. The native-only forbidden set is checked too, exactly as for the reasoning segment."; \
		for forbidden in gmeow-logic gmeow-slice-quality tiktoken-rs oxigraph oxrocksdb tokio pyo3 ureq duckdb ring nemo scryer tempfile; do \
			if $(WASM_CARGO) tree -p gmeow-mcp-core-wasm -e no-dev --target wasm32-unknown-unknown 2>/dev/null | grep -qE "(^| )$$forbidden v[0-9]"; then \
				echo "FAIL: gmeow-mcp-core-wasm leaked $$forbidden into its wasm dependency tree:"; \
				$(WASM_CARGO) tree -p gmeow-mcp-core-wasm -e no-dev --target wasm32-unknown-unknown 2>/dev/null | grep -E "(^| )$$forbidden v[0-9]"; \
				exit 1; \
			fi; \
		done; \
		echo "OK: gmeow-logic-compile + the wasm Tier-1 validator + the wasm reasoner + the wasm GMN codec + the wasm MCP reasoning segment + its lean core build for wasm32 (dep trees are native-runtime-free; the two segments are DISJOINT and neither carries the cl100k vocabulary)"; \
	elif [ -n "$${CI:-}" ]; then \
		echo "FAIL: wasm32-unknown-unknown target absent in CI — gmeow's wasm-clean criterion cannot be verified; CI must install it"; exit 1; \
	else \
		echo "SKIP: wasm32-unknown-unknown target not installed (local only; CI hard-fails) — 'rustup target add wasm32-unknown-unknown' to enable the wasm-clean check"; \
	fi

validate-wasm-pkg: verify-wasm-codebook ## Build the gmeow-validate-wasm npm/ESM package (release wasm + wasm-bindgen web bindings).
	$(call BUILD_WASM_PKG,validate,--enable-nontrapping-float-to-int)

validate-wasm-pkg-test: validate-wasm-pkg ## Build the validator npm package and run its Node real-execution round-trip lane.
	@# The RDF/SPARQL query engine has its OWN lane (`query-wasm-pkg-test`); this
	@# lane proves the Tier-1 validator wasm package specifically — by
	@# validating a real dataset against the committed gmeow.gts through the wasm-bindgen
	@# bindings just built above.
	cd crates/validate-wasm/js && node --test tests/*.test.mjs
	@echo "OK: gmeow-validate-wasm Node round-trip lane passed"

reason-wasm-pkg: ## Build the gmeow-reason-wasm npm/ESM package (release wasm + wasm-bindgen web bindings).
	$(call BUILD_WASM_PKG,reason,)

.PHONY: maint-native-receipt-vectors
maint-native-receipt-vectors: ## Refresh strict native receipt references with the authenticated producer; tests only read them.
	$(GMEOW_DEV) native-receipt-vectors

maint-refresh-reason-witness: ## Refresh both verified native reasoner attestations consumed read-only by parity tests.
	cargo run -p gmeow-reason-wasm --example refresh-witness-reason

maint-refresh-reason-asset: ## Refresh both native witnesses, prove Node parity, then re-vendor the reasoner and its BLAKE3 manifest.
	$(MAKE) maint-refresh-reason-witness
	$(MAKE) reason-wasm-pkg
	cd crates/reason-wasm/js && node --test tests/*.test.mjs
	@echo "OK: gmeow-reason-wasm Node native↔wasm parity witness lane passed"
	cp crates/reason-wasm/tests/WITNESS.reason.json crates/reason-wasm/tests/WITNESS.reason.gts crates/docs/assets/reason/
	$(call REVENDOR_WASM_ASSET,reason,REASON)

reason-wasm-pkg-test: reason-wasm-pkg ## Build the reasoner npm package and run its Node native↔wasm parity witness lane.
	cd crates/reason-wasm/js && node --test tests/*.test.mjs
	@echo "OK: gmeow-reason-wasm Node native↔wasm parity witness lane passed"

gmn-wasm-pkg: verify-wasm-codebook ## Build the gmeow-gmn-wasm npm/ESM package (release wasm + wasm-bindgen web bindings).
	$(call BUILD_WASM_PKG,gmn,)

maint-refresh-gmn-asset: gmn-wasm-pkg-test ## Re-vendor the gmeow-gmn-wasm engine into crates/docs/assets/gmn/ and re-pin its BLAKE3 manifest (only after the Node native↔wasm parity lane passes).
	$(call REVENDOR_WASM_ASSET,gmn,GMN)

gmn-wasm-pkg-test: gmn-wasm-pkg ## Build the GMN codec npm package and run its Node native↔wasm parity witness lane.
	cd crates/gmn-wasm/js && node --test tests/*.test.mjs
	@echo "OK: gmeow-gmn-wasm Node native↔wasm parity witness lane passed"

query-wasm-pkg: ## Build the gmeow-query-wasm npm/ESM package (release wasm + wasm-bindgen web bindings).
	$(call BUILD_WASM_PKG,query,--enable-nontrapping-float-to-int --enable-sign-ext)

maint-refresh-query-asset: query-wasm-pkg ## Prove the fresh query package, re-vendor it, then verify the shipped engine and its BLAKE3 manifest.
	@# The old asset manifest can be stale after an interrupted refresh. Prove the
	@# freshly built package before copying, then check the shipped bytes only after
	@# their manifest is refreshed. Both Node inventories remain mandatory.
	cd crates/query-wasm/js && node --test tests/witness.test.mjs
	$(call REVENDOR_WASM_ASSET,query,QUERY)
	cd crates/query-wasm/js && node --test tests/shipped.test.mjs

query-wasm-pkg-test: query-wasm-pkg ## Build the query engine npm package and run its Node native↔wasm parity witness lane.
	cd crates/query-wasm/js && node --test tests/*.test.mjs
	@echo "OK: gmeow-query-wasm Node native↔wasm parity witness lane passed"

.PHONY: maint-prepare-wasm-assets maint-refresh-wasm-assets maint-refresh-validate-witness maint-refresh-wasm-witnesses verify-vendored-wasm-assets verify-lang-source-pin
verify-lang-source-pin: ## Fail in seconds when the codebook source pin differs from the authored lang source digest.
	@command -v b3sum >/dev/null || { echo "verify-lang-source-pin: b3sum is required on PATH" >&2; exit 1; }
	@pin=$$(sed -n 's/^pub const SOURCE_BLAKE3: &str = "\([0-9a-f]\{64\}\)";$$/\1/p' crates/lang-bridge/src/gmn1_codec/native.rs); \
	test -n "$$pin" || { echo "verify-lang-source-pin: SOURCE_BLAKE3 is not found in native.rs" >&2; exit 1; }; \
	actual=$$(b3sum --no-names slices/grounding/lang/module.ttl); \
	test "$$pin" = "$$actual" || { echo "verify-lang-source-pin: SOURCE_BLAKE3 ($$pin) differs from slices/grounding/lang/module.ttl ($$actual); update the pin in native.rs" >&2; exit 1; }

maint-refresh-validate-witness: ## Refresh the native validation attestation from the existing bundle; review the diff, then run native and Node parity.
	cargo run -p gmeow-validate --example refresh-witness-validation

maint-prepare-wasm-assets: verify-lang-source-pin ## Prepare all six browser assets and stamps; verification remains mandatory through maint-refresh-wasm-assets.
	@# Build inputs must exist before the optimized producer can reconcile their
	@# substrate identities. Parity consumers run after that producer, never against
	@# an obsolete bundle which the new substrate may correctly reject.
	$(MAKE) produce-wasm-codebook
	$(MAKE) query-wasm-pkg validate-wasm-pkg reason-wasm-pkg gmn-wasm-pkg mcp-wasm-pkg mcp-core-wasm-pkg TEST_FIXTURE_MANIFEST="$(WASM_CODEBOOK_MANIFEST)"
	$(MAKE) maint-refresh-reason-witness
	$(call COPY_WASM_ASSET,query,)
	$(call COPY_WASM_ASSET,validate,)
	$(call COPY_WASM_ASSET,reason,)
	$(call COPY_WASM_ASSET,gmn,)
	$(call COPY_WASM_ASSET,mcp,pkg/)
	$(call COPY_WASM_ASSET,mcp-core,pkg/)
	cp crates/mcp-wasm/js/index.mjs crates/docs/assets/mcp/index.mjs
	cp crates/mcp-wasm/tests/WITNESS.mcp.json crates/docs/assets/mcp/WITNESS.mcp.json
	cp crates/mcp-core-wasm/js/index.mjs crates/docs/assets/mcp-core/index.mjs
	cp crates/mcp-core-wasm/tests/WITNESS.core-deferral.json crates/docs/assets/mcp-core/WITNESS.core-deferral.json
	cp crates/reason-wasm/tests/WITNESS.reason.json crates/reason-wasm/tests/WITNESS.reason.gts crates/docs/assets/reason/
	@# Refresh all metadata in one process, after every embedded asset has changed.
	cargo run -p gmeow-docs --example refresh-vendored-asset -- all
	@echo "Prepared assets only; the full gate and six parity lanes are still required."

verify-vendored-wasm-assets: ## Verify committed file digests, witness structure and exact substrate identities without producing a corpus.
	cargo test --locked -p gmeow-docs --test query_asset --test validate_asset --test reason_asset --test gmn_asset --test mcp_asset --test attestation_gate

maint-refresh-wasm-witnesses: producer-verify verify-bundle-import-test-fixture verify-vendored-wasm-assets ## Refresh native witnesses from the authenticated current bundle after assets are rebuilt.
	$(MAKE) maint-refresh-mcp-witness maint-refresh-validate-witness maint-refresh-describe-witness
	cp crates/mcp-wasm/tests/WITNESS.mcp.json crates/docs/assets/mcp/WITNESS.mcp.json
	cp crates/mcp/tests/witness/describe.nt crates/docs/assets/query/WITNESS.describe.nt
	cargo run -p gmeow-docs --example refresh-vendored-asset -- all
	$(MAKE) verify-vendored-wasm-assets

maint-wasm-target-check: ## Type-check every browser engine crate for wasm32 before any wasm build starts.
	$(WASM_CARGO) check --locked --target wasm32-unknown-unknown -p gmeow-query-wasm -p gmeow-validate-wasm -p gmeow-reason-wasm -p gmeow-gmn-wasm -p gmeow-mcp-wasm -p gmeow-mcp-core-wasm

maint-refresh-wasm-assets: binaryen-pinned maint-wasm-target-check ## Prepare all browser assets, produce and gate once, then verify every Node parity lane against that bundle.
	$(MAKE) maint-prepare-wasm-assets
	$(MAKE) check
	@set -eu; for engine in query validate reason gmn mcp mcp-core; do \
		( cd "crates/$$engine-wasm/js" && node --test tests/*.test.mjs ); \
	done
	@echo "OK: all six browser assets passed the full gate and Node parity."

# Every PurRDF package the workspace manifest declares; all of them lock to one release.
PURRDF_PACKAGES := $(shell sed -n 's/^\(purrdf[a-z0-9-]*\) = .*/\1/p' Cargo.toml)

.PHONY: maint-pin-purrdf
maint-pin-purrdf: ## Resolve the authored PurRDF dependency requirements in all three committed workspace locks; qualification is separate.
	cargo update $(addprefix -p ,$(PURRDF_PACKAGES))
	cargo update --manifest-path fuzz/Cargo.toml -p purrdf
	cargo update --manifest-path validations/common-logic-fol/clif2tptp/Cargo.toml -p purrdf

maint-bump-purrdf: ## Select VERSION within the declared PurRDF requirements, update all three locks, and gate every wasm engine.
	@test -n "$(VERSION)" || { echo "ERROR: VERSION is required, e.g. make maint-bump-purrdf VERSION=3.0.0"; exit 1; }
	@# Requirements stay authored in the manifests. The committed lockfiles select
	@# exact releases; every statically linked browser engine must be rebuilt too.
	@# The native substrate refuses mixed PurRDF versions, so every package the
	@# workspace declares is selected, including those outside the facade's graph.
	@set -e; for package in $(PURRDF_PACKAGES); do cargo update -p "$$package" --precise $(VERSION); done
	cargo update --manifest-path fuzz/Cargo.toml -p purrdf --precise $(VERSION)
	cargo update --manifest-path validations/common-logic-fol/clif2tptp/Cargo.toml -p purrdf --precise $(VERSION)
	$(MAKE) maint-refresh-wasm-assets
	@# Every engine must stamp the selected substrate AND carry current digests.
	@# Each explicit refresh updates only its own files. The MCP digest inventories
	@# include SUBSTRATE.txt, so that stamp is written before the final digest record.
	@for e in query validate reason gmn mcp mcp-core; do \
		grep -qF 'purrdf $(VERSION);' "crates/docs/assets/$$e/SUBSTRATE.txt" \
			|| { echo "FAIL: crates/docs/assets/$$e/SUBSTRATE.txt does not stamp purrdf $(VERSION) after re-vendoring"; exit 1; }; \
	done
	$(MAKE) fuzz-substrate-check
	@echo "OK: purrdf selected at $(VERSION); both locks, the full gate, and all six wasm parity lanes passed."

mcp-wasm-pkg: ## Build the gmeow-mcp-wasm npm/ESM package (release wasm + wasm-bindgen web bindings).
	@# Both MCP segments use saturating float conversions from their transcode paths.
	$(call BUILD_WASM_PKG,mcp,--enable-nontrapping-float-to-int)
maint-refresh-mcp-witness: ## Refresh the deterministic native MCP response attestation consumed read-only by native/wasm parity tests.
	cargo run -p gmeow-mcp-wasm --example refresh-witness-mcp

maint-refresh-mcp-asset: maint-refresh-mcp-assets ## Refresh mcp and mcp-core together and verify their complete joint contract.

maint-refresh-mcp-core-asset: maint-refresh-mcp-assets ## Refresh mcp-core and mcp together and verify their complete joint contract.

maint-refresh-mcp-assets: ## Rebuild and verify both MCP segments, then publish both before their joint asset gate.
	@# The two segments are one selected capability. Verify the native witness and
	@# real demand loader first; publish both sources before grading their agreement.
	$(MAKE) maint-refresh-mcp-witness
	$(MAKE) mcp-core-wasm-pkg-test
	cd crates/mcp-wasm/js && node --test tests/*.test.mjs
	@echo "OK: gmeow-mcp-wasm Node native↔wasm parity witness lane passed"
	@# The re-pin drives the SHARED vendored-wasm-asset harness through the `MCP_ASSET`
	@# descriptor (`gmeow_docs::vendored_asset`). The vendored set is a TREE, not a flat
	@# list: `index.mjs` imports `./pkg/<mod>.js`, so the wasm-bindgen output keeps its
	@# `pkg/` subpath and the emitted site layout is the package layout.
	@# WITNESS.mcp.json rides along because the attestation must describe THESE bytes —
	@# `attestation_status` refuses a witness whose digests no longer match the shipped blob.
	$(call COPY_WASM_ASSET,mcp,pkg/)
	cp crates/mcp-wasm/js/index.mjs                        crates/docs/assets/mcp/index.mjs
	cp crates/mcp-wasm/tests/WITNESS.mcp.json              crates/docs/assets/mcp/WITNESS.mcp.json
	$(call COPY_WASM_ASSET,mcp-core,pkg/)
	cp crates/mcp-core-wasm/js/index.mjs                             crates/docs/assets/mcp-core/index.mjs
	cp crates/mcp-core-wasm/tests/WITNESS.core-deferral.json         crates/docs/assets/mcp-core/WITNESS.core-deferral.json
	cargo run -p gmeow-docs --example refresh-vendored-asset -- mcp
	cargo run -p gmeow-docs --example refresh-vendored-asset -- mcp-core
	cargo test -p gmeow-docs --test mcp_asset
	@echo "OK: both MCP segments re-vendored and their joint asset contract verified"

mcp-wasm-pkg-test: mcp-wasm-pkg ## Build the MCP engine npm package and run its Node native↔wasm parity witness lane.
	cd crates/mcp-wasm/js && node --test tests/*.test.mjs
	@echo "OK: gmeow-mcp-wasm Node native↔wasm parity witness lane passed"
mcp-core-wasm-pkg: ## Build the gmeow-mcp-core-wasm npm/ESM package (the LEAN first-load engine: release wasm + wasm-bindgen web bindings).
	$(call BUILD_WASM_PKG,mcp-core,--enable-nontrapping-float-to-int)
mcp-core-wasm-pkg-test: mcp-core-wasm-pkg mcp-wasm-pkg ## Build the lean core npm package and run its Node parity + demand-load lane.
	@# Depends on BOTH packages: the lane does not merely assert the deferral signal, it
	@# executes the demand loader against the REAL reasoning segment (`gmeow-mcp-wasm`) and
	@# asserts the replayed frame's answer is byte-identical to sending it to the full
	@# engine directly. A stubbed segment would prove nothing about re-dispatch.
	cd crates/mcp-core-wasm/js && node --test tests/*.test.mjs
	@echo "OK: gmeow-mcp-core-wasm Node parity + demand-load lane passed"
console-test: ## Run the standalone console's DOM-free acceptance lane against the shipped wasm engine.
	@# The named acceptance assertions. They drive the SHIPPED `crates/docs/assets/mcp-core/`
	@# image over the SHIPPED `generated/dist/gmeow.gts` — no browser, no mocks. It HARD-FAILS
	@# everywhere, CI and local alike: a locally-green `make check` that skipped this lane is
	@# how a broken console shipped, so "node is not installed" is a missing dependency to
	@# install, never permission to leave the console's derived surface unverified.
	@# `crates/docs/assets/tests/` rides the same lane: it proves the shipped client-side
	@# BLAKE3 (`assets/blake3.mjs`) against the published reference vectors AND against the
	@# Rust `blake3` crate's own output (the committed `DIGESTS.blake3` manifests). Every
	@# integrity check the browser performs is that function, so a JS/Rust disagreement
	@# would silently turn asset verification into asset rejection.
	@command -v node >/dev/null 2>&1 || { \
		echo "FAIL: node is not installed — the console acceptance lane cannot run and is not skippable."; \
		echo "      Install Node (>=18) and re-run \`make console-test\`."; exit 1; }
	( cd crates/docs/assets && node --test tests/*.test.mjs )
	( cd crates/docs/assets/console && node --test tests/*.test.mjs )
	@echo "OK: the standalone console's DOM-free acceptance lane passed"
console: ## Assemble the standalone <gmeow-console> tree into $(CONSOLE_OUT) — the tree `console-smoke` drives.
	@# `write_site` RECONCILES: it writes what the producer emits and removes everything
	@# under $(CONSOLE_OUT) that the producer did not emit, so assembling over a previous
	@# tree yields exactly this build. That is the one mechanism — there is no `rm -rf`
	@# here doing the same job a second time, which also means every run of this target
	@# exercises the reconciliation the deployed artifact depends on. (Before it existed,
	@# the dev-only `smoke/` scaffolding went on being served out of a stale tree long after
	@# it had been removed from the producer's shell file set.)
	@#
	@# The producer prunes only inside the tree it was asked to write, so the pre-flight
	@# below is what keeps a mistyped CONSOLE_OUT from being reconciled: an existing
	@# directory that is not a previously assembled console tree is refused outright.
	@set -e; \
	if [ -z "$(CONSOLE_OUT)" ]; then \
		echo "FAIL: CONSOLE_OUT is empty — \`make console\` assembles into it and has no default to fall back on."; \
		echo "      Re-run with CONSOLE_OUT=<dir> (the pinned default is dist/console-smoke)."; exit 1; \
	fi; \
	if [ -e "$(CONSOLE_OUT)" ] && [ ! -f "$(CONSOLE_OUT)/console/index.html" ]; then \
		echo "FAIL: CONSOLE_OUT=$(CONSOLE_OUT) exists but is not a previously assembled console tree"; \
		echo "      (no console/index.html). Refusing to reconcile it. Choose a scratch --out."; exit 1; \
	fi
	@# `gmeow-dev console-assemble` REFUSES an --out inside ontology-docs/ or
	@# dist/gmeow-docs/ (one writer: `make check-sync SYNC_MODE=update
	@# SYNC_OUTPUTS=docs`), which is why
	@# CONSOLE_OUT defaults to a scratch base.
	$(GMEOW_DEV) console-assemble --out $(CONSOLE_OUT)
console-smoke: console ## HEAVY (CI-only lane, `make heavy`) drive the assembled console's whole browser/package breadth sweep.
	@# The browser surface IS the deliverable, and this is the only lane that executes it.
	@# It serves $(CONSOLE_OUT) over plain static HTTP with NO COOP/COEP — exactly what
	@# GitHub Pages provides — and drives /console/ in headless Chromium: the derived pane
	@# set, every read tool through the assembled worker, RDF-1.2 through every target, the
	@# single-threaded contract, the measured page load and pre-cache ceiling, and the REAL `npm pack`
	@# tarball installed into a scratch project and booted the way the shipped README says.
	@#
	@# Its runtime is set by breadth — 41 browser cases spanning the whole read surface,
	@# offline installation, package installation, and perturbed deployment trees — so it
	@# lives in `make heavy` as its own CI matrix branch of the hosted workflow. It remains
	@# directly runnable by name and HARD-FAILS when invoked without its dependencies; the
	@# two commands that install them are named below, verbatim.
	@command -v node >/dev/null 2>&1 || { \
		echo "FAIL: node is not installed — the console browser smoke lane cannot run and is not skippable."; \
		echo "      Install Node (>=18), then:"; \
		echo "        npm ci --prefix crates/docs/assets/console/smoke"; \
		echo "        npx playwright install --with-deps chromium"; exit 1; }
	@test -d crates/docs/assets/console/smoke/node_modules/@playwright/test || { \
		echo "FAIL: the pinned Playwright runner is not installed. Run:"; \
		echo "        npm ci --prefix crates/docs/assets/console/smoke"; exit 1; }
	@( cd crates/docs/assets/console/smoke && node --input-type=module -e \
		'import { chromium } from "@playwright/test"; import { accessSync, constants } from "node:fs"; accessSync(chromium.executablePath(), constants.X_OK);' \
		) >/dev/null 2>&1 || { \
		echo "FAIL: the pinned Chromium build Playwright drives is not installed. Run:"; \
		echo "        npx playwright install --with-deps chromium"; exit 1; }
	@# Through the lane's own `smoke` script, so the runner invocation is spelled once — in
	@# the manifest that pins the runner.
	( cd crates/docs/assets/console/smoke && CONSOLE_OUT="$(CONSOLE_OUT)" npm run --silent smoke )
	@echo "OK: the standalone console's browser smoke lane passed against $(CONSOLE_OUT)"
npm-publish-dry: ## Network-safe `npm publish --dry-run` over every package this repo publishes.
	@# The package set is DISCOVERED from the shipped bytes (`scripts/npm-package-dirs.mjs`
	@# lists every non-private, non-Marketplace package.json), never restated here — the
	@# names authority is the manifests themselves.
	@#
	@# `--dry-run` is what makes this network-safe AND on-gate-able: npm resolves the
	@# tarball locally, prints the exact `files` set it would upload, and performs NO
	@# registry request and NO authentication. It is the same code path a real publish
	@# takes right up to the upload, so a manifest that would fail to pack fails HERE.
	@#
	@# The wasm engine packages declare their `pkg/…` bindings in `files`; those are the
	@# `*-wasm-pkg` build output, so run this after `make wasm-parity` (or any `*-pkg`
	@# lane) if you want the tarball listing to include them.
	@set -e; \
	node scripts/npm-package-dirs.mjs | while read -r dir; do \
		echo "== npm publish --dry-run $$dir =="; \
		( cd "$$dir" && npm publish --dry-run --access public ); \
	done
	@echo "OK: every published package packs cleanly (dry run; no registry contact)"
npm-consumable: ## Prove every published package is CONSUMABLE: pack -> install the tarball into a temp project -> run the witness against the INSTALLED package.
	@# Not a re-run of the in-tree lanes: the driver `npm pack`s the real tarball from the
	@# real `files` set, `npm install`s it into a throwaway project so the package resolves
	@# BY NAME through node_modules, and then instantiates the wasm out of the INSTALLED
	@# bytes to perform a real operation — several of them against the SAME committed
	@# attestations the parity lanes assert byte-identity to. A published package with no
	@# witness is a hard failure, never a skip.
	@#
	@# Requires the wasm engine packages to have been built (`make wasm-parity` or the
	@# individual `*-wasm-pkg` lanes): a tarball missing its `pkg/` bindings cannot be
	@# imported, which is exactly the consumability failure this lane exists to catch.
	node scripts/npm-consumability.mjs
console-assemble: console ## Assemble the standalone <gmeow-console> tree for local preview (the `console` target, under its long name).
wasm-parity: ## HEAVY (CI-only lane, `make heavy`) "native≡wasm" proof: wasm32 build purity + the six Node lanes that RUN the shipped wasm and assert byte-identity to native.
	@# `wasm` proves the crates BUILD for wasm32 + dep purity; the six `*-pkg-test`
	@# lanes RUN the shipped wasm — the site's four (validate/reason/gmn/query) and the
	@# console's two (mcp/mcp-core) — and assert
	@# byte-identity to the native engine — the "every gmeow surface proven native≡wasm"
	@# contract. The mcp-core lane additionally proves the TIERED contract end to end: the
	@# deferral signal is byte-pinned, and the demand loader re-dispatches the identical
	@# frame to the real reasoning segment for an answer identical to the full engine's.
	@# Digest records bind the exact candidate bytes. Coordinated preparation writes
	@# them before bundle-dependent parity; this lane must execute all six Node package
	@# suites before quality qualification passes. CI also runs console acceptance
	@# against the committed MCP assets and current bundle.
	@#
	@# HEAVY, not per-commit: this release-builds SIX engine crates for wasm32 (the
	@# four the site dispatches to, plus the console's two MCP segments), runs
	@# wasm-bindgen + wasm-opt over each, and then six Node suites. Its cost is set by
	@# that breadth, not by the edit under test — and locally it SKIPs outright whenever
	@# the wasm32 target or node is absent, so on a developer's gate it was frequently a
	@# no-op occupying the critical path. In CI it hard-fails: the parity criterion is
	@# never silently unverified on the gating path.
	@if rustc --print target-list | grep -qx wasm32-unknown-unknown && rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown && command -v node >/dev/null 2>&1; then \
		$(MAKE) wasm validate-wasm-pkg-test reason-wasm-pkg-test gmn-wasm-pkg-test query-wasm-pkg-test mcp-wasm-pkg-test mcp-core-wasm-pkg-test; \
	elif [ -n "$${CI:-}" ]; then \
		echo "FAIL: wasm32-unknown-unknown target or node absent in CI — the native≡wasm parity witnesses cannot run; CI must install both"; exit 1; \
	else \
		echo "SKIP: wasm32-unknown-unknown target or node not installed (local only; CI hard-fails) — 'rustup target add wasm32-unknown-unknown' + install node to run the native≡wasm parity lanes"; \
	fi

maint-rust-heavy: rust-build verify-test-fixtures verify-conformance-heavy-test-fixtures ## Run the Rust suite INCLUDING the off-gate heavy and #[ignore]d tests, with corpus fixtures strictly read-only.
	@# `--run-ignored all` is what makes this the lane that "heavy lane only" refers to.
	@# `#[ignore]` is a libtest attribute, invisible to every nextest filter expression, so
	@# the profile's `default-filter` cannot readmit an ignored test no matter how broad it
	@# is. The flag must be HERE and not in `.config/nextest.toml`: `run-ignored` is not a
	@# profile key, and nextest answers one with a warning and then ignores it.
	$(TEST_FIXTURE_ENV) $(BUNDLE_IMPORT_CACHE_ENV) cargo nextest run --profile maint-heavy --run-ignored all $(NEXTEST_PARTITION_ARG)

maint-lang-corpus-sweeps: rust-build ## Round-trip a real UD treebank and OntoLex lexicon. Requires GMEOW_UD_TREEBANK and GMEOW_ONTOLEX_LEXICON; no corpus data ships with the repo.
	@# The only lane for the two lang-bridge bulk sweeps. They are `#[ignore]`d and are
	@# excluded by name from `maint-heavy`, because they hard-fail without external corpora
	@# that deliberately do not ship: a UD treebank would import CC BY-SA content and a bulk
	@# lexicon would import third-party lexical content. That hard failure is the designed
	@# behaviour — an honest off-gate failure, never a silent skip — so it must not be billed
	@# to a maintainer who has no local checkout. Point both variables at one and run this.
	@if [ -z "$(GMEOW_UD_TREEBANK)" ] || [ -z "$(GMEOW_ONTOLEX_LEXICON)" ]; then \
		echo "maint-lang-corpus-sweeps needs both corpora, which do not ship with the repo:"; \
		echo "  GMEOW_UD_TREEBANK=/path/to/xx.conllu       (a Universal Dependencies file)"; \
		echo "  GMEOW_ONTOLEX_LEXICON=/path/to/lexicon.ttl (an OntoLex-Lemon Turtle file)"; \
		echo "Point both at a local checkout and re-run."; \
		exit 1; \
	fi
	cargo nextest run --run-ignored all -p gmeow-lang-bridge \
	  -E 'test(maint_conllu_treebank_sweep) | test(maint_lexicon_extract_sweep)'

maint-docs-measure-determinism: ## Verify two independent in-memory documentation productions and their size accounting (the print PDF is read from dist/ and checked against the source) with the admitted O3/thin-LTO producer.
	@# The measurement takes the PDF as recorded, so the PDF compiler verifies it first:
	@# `docs-finish SYNC_MODE=check` runs docs-print-pdf --check (record compiler digest, input key, PDF digest; the compiler itself is not admitted).
	$(MAKE) docs-finish SYNC_MODE=check
	$(GMEOW_DEV) docs-measure-verify

slicetest: rust-build verify-producer-bound-test-fixtures ## Run focused synthetic checks for the slice engine; declarative repository specs are already covered by the authenticated producer verdict.
	$(TEST_FIXTURE_ENV) $(BUNDLE_IMPORT_CACHE_ENV) cargo nextest run -p gmeow-slicetest $(NEXTEST_PARTITION_ARG)
	cargo test --doc -p gmeow-slicetest

conformance: ## Grade authenticated native conformance results and run focused conformance machinery checks.
	$(MAKE) nextest NEXTEST_FILTER='package(gmeow-conformance) | (package(gmeow-pipeline) & test(stages::conformance::))'

conformance-report: ## Materialize the logic conformance suite verdicts as a foldable release artifact (§18).
	cargo run -p gmeow-conformance --bin conformance-report -- --out generated/conformance/verdicts.json

insta-review: rust-build verify-test-fixtures ## Regenerate intentional insta snapshot goldens, then verify determinism.
	$(TEST_FIXTURE_ENV) $(BUNDLE_IMPORT_CACHE_ENV) INSTA_UPDATE=always cargo nextest run $(NEXTEST_PARTITION_ARG)
	$(TEST_FIXTURE_ENV) $(BUNDLE_IMPORT_CACHE_ENV) INSTA_UPDATE=no cargo nextest run $(NEXTEST_PARTITION_ARG)

##@ CI And Report-Only Work

.PHONY: fuzz-lock-check fuzz-substrate-check
fuzz-lock-check: ## Resolve the standalone fuzz workspace against its committed lock, without updating it.
	@# fuzz/ is its own workspace over path crates of this one, so any change to
	@# their dependency edges moves the resolution that fuzz/Cargo.lock records.
	@# A stale lock is repaired with the same command without `--locked`.
	cargo metadata --locked --manifest-path fuzz/Cargo.toml --format-version 1 > /dev/null

fuzz-substrate-check: fuzz-lock-check ## Verify identical committed PurRDF resolutions for production and fuzzing, without updating them.
	cargo run --locked --quiet -p gmeow-substrate --bin gmeow-substrate-check -- .

fuzz-smoke: fuzz-substrate-check ## Run bounded coverage-guided fuzz smoke tests for each format frontend.
	@for t in $(FUZZ_TARGETS); do \
	  echo "== fuzz $$t ($(FUZZ_TIME)s) =="; \
	  mkdir -p fuzz/corpus/$$t; \
	  cargo fuzz run $$t fuzz/corpus/$$t fuzz/seeds/$$t -- -max_total_time=$(FUZZ_TIME) || exit 1; \
	done

# Keep the benchmark and scoreboard store together even when Cargo uses a separate build cache.
bench bench-class-evidence bench-compare maint-bench-baseline: export THIN_RUST_BENCH_HOME := $(or $(THIN_RUST_BENCH_HOME),$(CURDIR)/target/thin-rust-bench)

bench: ## Run wall-clock and instruction-count benchmarks with host-tuned codegen.
	cargo bench -p gmeow-logic -p gmeow-validate

.PHONY: bench-class-evidence bench-class-evidence-build
bench-class-evidence-build: ## Compile the class-evidence benchmark without running measurements.
	cargo bench -p gmeow-logic --bench reason --no-run

CLASS_EVIDENCE_FILTER ?= class_restrictions
bench-class-evidence: ## Measure native class evidence; CLASS_EVIDENCE_FILTER selects names by substring.
	cargo bench -p gmeow-logic --bench reason -- '$(CLASS_EVIDENCE_FILTER)'

.PHONY: bench-recorded-class-consistency check-recorded-class-consistency
check-recorded-class-consistency: ## Type-check the explicit recorded-input benchmark without running it.
	cargo check -p gmeow-pipeline --example recorded-class-consistency

bench-recorded-class-consistency: ## Consume verified recorded pipeline inputs; select a world or list, without producing corpus.
	cargo run --profile bench -p gmeow-pipeline --example recorded-class-consistency -- "$(RECORDED_CLASS_CACHE_REPO)" "$(RECORDED_CLASS_SOURCE_RECEIPT)" "$(RECORDED_CLASS_STATEMENTS_RECEIPT)" "$(RECORDED_CLASS_COMPILE_RECEIPT)" "$(RECORDED_CLASS_WORLD)"

bench-compare: ## Report-only perf scoreboard: live wall-clock run vs committed bench/baseline.json.
	@cargo run -q -p gmeow-pipeline --bin bench-compare

bench-golden-gate: ## On-gate native-vs-golden agreement gate: run the native engine over the committed mini corpora and hard-fail on any golden divergence (no live oracle — cheap).
	cargo run -q -p gmeow-bench-engines -- --check-golden

bench-soak: ## HEAVY (CI-only lane, `make heavy`) divergence-ledger soak window: run the deterministic native-vs-golden check 3× and require gap-zero with a byte-identical digest (no live oracle).
	cargo run -q -p gmeow-bench-engines -- --soak 3

perf-gate: ## Report-only timings for validate, generated drift, reason, and verify.
	mkdir -p $(PERF_DIR)
	$(GMEOW_DEV) validate --timings --timings-json $(PERF_DIR)/validate.json
	$(MAKE) check-sync SYNC_MODE=check SYNC_TIMINGS_JSON=$(PERF_DIR)/sync.json
	$(GMEOW_DEV) reason-verify --timings-json $(PERF_DIR)/reason-verify.json
	cargo run -q -p gmeow-pipeline --bin perf-gate-merge -- $(PERF_DIR)
	@echo "perf gate timings written to $(PERF_DIR)/gate-timings.json"

perf-sample: ## Record one exact paired wall/CPU/RSS/I/O sample (PERF_SAMPLE_ARGS required).
	cargo run -q -p gmeow-perf-evidence --bin perf-sample -- $(PERF_SAMPLE_ARGS)

perf-accept: ## Report paired cold/warm/partial samples with explicitly selected timing targets.
	cargo run -q -p gmeow-perf-evidence --bin perf-accept -- $(PERF_ACCEPT_ARGS)

perf-ci-receipt: ## Capture one successful Actions run's actual job graph and critical path.
	./scripts/ci-run-receipt.sh $(CI_RUN_RECEIPT_ARGS)

rust-coverage: rust-build verify-test-fixtures ## Generate report-only Rust region coverage.
	$(TEST_FIXTURE_ENV) $(BUNDLE_IMPORT_CACHE_ENV) cargo llvm-cov nextest --workspace --include-ffi --lcov --output-path lcov.info
	cargo llvm-cov report --html

mutants: ## Run report-only cargo-mutants over the configured scope.
	cargo mutants $(MUTANTS_ARGS)

compliance-report: ## Emit dist/compliance-report.ttl from already-passing gates.
	$(GMEOW_DEV) compliance-report --from-passing-check

##@ Maintainer Tasks

PYDANTIC_CONFORMANCE_DIR ?= $(CURDIR)/.stage/pydantic-conformance

maint-pydantic-conformance: ## Import the produced gmeow_models wheel and check version, model_json_schema() agreement and term metadata (off-gate; refuses when the package is absent or stale, never produces it).
	python3 -I packages/python/tests/conformance.py --preflight
	rm -rf "$(PYDANTIC_CONFORMANCE_DIR)"
	uv build --wheel --out-dir "$(PYDANTIC_CONFORMANCE_DIR)" packages/python
	uv run --isolated --no-project --with pydantic --with "$(PYDANTIC_CONFORMANCE_DIR)"/gmeow_ontology-*.whl python -I packages/python/tests/conformance.py

maint-mdbook-smoke: ## Build and audit the emitted interactive mdBook with pinned off-gate mdBook lane tooling.
	$(MAKE) check-sync SYNC_MODE=update SYNC_OUTPUTS=docs
	@set -euo pipefail; \
		have=""; \
		if [ -x "$(MDBOOK_BIN)" ]; then \
			have="$$("$(MDBOOK_BIN)" --version 2>/dev/null | sed -n 's/^mdbook v\{0,1\}\([^ ]*\).*$$/\1/p' || true)"; \
		fi; \
		if [ "$$have" != "$(MDBOOK_VERSION)" ]; then \
			cargo install mdbook --version "=$(MDBOOK_VERSION)" --locked --force \
				--no-default-features --features search --root "$(MDBOOK_TOOL_ROOT)"; \
		fi; \
		have="$$("$(MDBOOK_BIN)" --version 2>/dev/null | sed -n 's/^mdbook v\{0,1\}\([^ ]*\).*$$/\1/p' || true)"; \
		[ "$$have" = "$(MDBOOK_VERSION)" ] || { \
			echo "ERROR: pinned mdBook $(MDBOOK_VERSION) was not obtained at $(MDBOOK_BIN) (reported '$$have')"; \
			exit 1; \
		}; \
		rm -rf -- "$(MDBOOK_SMOKE_OUT)"; \
		"$(MDBOOK_BIN)" build "$(abspath dist/gmeow-docs/mdbook)" --dest-dir "$(MDBOOK_SMOKE_OUT)"; \
		cargo run -q -p gmeow-docs --example mdbook-smoke -- \
			"$(abspath dist/gmeow-docs/mdbook)" "$(MDBOOK_SMOKE_OUT)"

maint-extract: ## Run import/extract policy for TARGET.
	$(GMEOW_DEV) extract --target $(TARGET)

maint-refresh-target-axioms: ## Re-vendor minimal target-axiom snapshots.
	$(GMEOW_DEV) refresh-target-axioms --target all

maint-conformance-bless: ## Refresh the expected outputs of the named conformance cases (CASES="<id-or-path> ..."); read the diff before committing.
	@test -n "$(strip $(CASES))" || { echo "CASES is required for maint-conformance-bless"; exit 2; }
	$(GMEOW_DEV) conformance-bless $(CASES)

maint-refresh-reviewed-coverage-golden: ## Refresh the deterministic reviewed-translation coverage golden from all live slice catalogs.
	cargo run -p gmeow-docs-model --example refresh-reviewed-coverage-golden

maint-refresh-describe-witness: ## Refresh the verified explorer description attestation using O3/thin LTO.
	cargo run --profile pipeline -p gmeow-mcp --example refresh-witness-describe

maint-refresh-validate-asset: validate-wasm-pkg-test ## Re-vendor the gmeow-validate-wasm engine into crates/docs/assets/validate/ and re-pin its BLAKE3 manifest (only after the Node native↔wasm parity lane passes).
	$(call REVENDOR_WASM_ASSET,validate,VALIDATE)

maint-wikidata-live: ## Verify Wikidata identifiers resolve over the network.
	$(GMEOW_DEV) wikidata --existence

maint-wikidata-coverage: ## Report Wikidata mapping coverage by domain.
	$(GMEOW_DEV) wikidata-coverage

maint-wikidata-audit: ## Audit fixtures and modules for Wikidata misuse.
	$(GMEOW_DEV) wikidata --fixtures

maint-quality: ## Run OOPS! network pitfall scan.
	$(GMEOW_DEV) quality

maint-evals-score: ## Score committed model emissions against the eval contract.
	$(GMEOW_DEV) evals score

maint-compliance-report-full: ## Run in-process gates and emit dist/compliance-report.ttl.
	$(GMEOW_DEV) compliance-report

maint-bench-baseline: ## (maintainer) Refresh bench/baseline.json from a fresh wall-clock run.
	$(MAKE) bench
	cargo run -q -p gmeow-pipeline --bin bench-compare -- --emit-baseline > bench/baseline.json
	@echo "wrote bench/baseline.json ($$(wc -c < bench/baseline.json) bytes) — regenerate + commit"

maint-bench-instructions: ## (maintainer) Deterministic retired-instruction counts for the engines via Gungraun under Valgrind (off-gate corroboration; NOT wired into `make check`).
	@# Gungraun measures RETIRED INSTRUCTIONS under Valgrind Callgrind — a
	@# machine-independent, run-to-run stable metric that corroborates the on-gate
	@# steps+alloc+peak-live cost gate. It is off-gate because it needs Valgrind and
	@# the out-of-tree runner; per the measurement doctrine, instruction-count is
	@# CORROBORATION, not the gate. HARD FAIL (no silent skip) if either tool is
	@# absent — the version below MUST match the gungraun dev-dep in
	@# crates/logic/Cargo.toml and crates/validate/Cargo.toml.
	@command -v valgrind >/dev/null 2>&1 || { \
	  echo "ERROR: valgrind not found — it is REQUIRED for maint-bench-instructions (gungraun drives Valgrind Callgrind)."; \
	  echo "  Install it, e.g.: Arch: 'sudo pacman -S valgrind'; Debian/Ubuntu: 'sudo apt-get install valgrind'; Fedora: 'sudo dnf install valgrind'."; \
	  exit 1; }
	@command -v gungraun-runner >/dev/null 2>&1 || { \
	  echo "ERROR: gungraun-runner not found — it is REQUIRED for maint-bench-instructions and must match the pinned gungraun dev-dep."; \
	  echo "  Install it with: cargo install gungraun-runner --version 0.19.4"; \
	  exit 1; }
	@# Gungraun stores measurements in the Cargo target directory under
	@# gungraun/<package>/<benchmark>/; each benchmark retains its own history.
	@# Give Valgrind line tables to symbolize WITHOUT touching the committed
	@# no-debug-symbol profiles: override strip/debug for THIS invocation only via
	@# env, so DWARF is not persisted into the checked-in bench profile.
	@# Build PORTABLY via the .cargo/bench-portable.toml fragment (x86-64-v3 Rust
	@# target-cpu + C/C++ flags), overriding the committed host-tuned
	@# -Ctarget-cpu=native / -march=native for THESE invocations only:
	@# retired-instruction counts must be MACHINE-INDEPENDENT (a host-tuned build
	@# defeats the whole point), and a host AVX-512 build makes Valgrind SIGILL on
	@# newer CPUs. Same portable floor the CI/release workflows use.
	CARGO_PROFILE_BENCH_STRIP=none CARGO_PROFILE_BENCH_DEBUG=line-tables-only \
	  cargo --config .cargo/bench-portable.toml bench -p gmeow-logic --bench engines_instructions
	@# The whole-ontology-union conformance cost-partition: setup S vs per-twin scan
	@# V, in retired instructions. Grounds the off-gate decision deterministically.
	CARGO_PROFILE_BENCH_STRIP=none CARGO_PROFILE_BENCH_DEBUG=line-tables-only \
	  cargo --config .cargo/bench-portable.toml bench -p gmeow-validate --bench conformance_union_cost_instructions
	@# The allocation half of the same partition (bytes / alloc count / peak-live).
	@# Needs NO Valgrind — the counts are host-independent — so it always runs.
	cargo bench -p gmeow-validate --bench conformance_union_cost_alloc

maint-bench-engines: ## (maintainer) Native benchmark over the committed mini corpora: emit deterministic cost/agreement + report-only wall/RSS evidence.
	@# The `bench-engines` harness drives every committed mini bench case through the
	@# native engine and compares it to hand-derived forward/existential goldens or
	@# captured SLD answer digests for backward cases, in-process with a fresh EDB
	@# per case. Offline: no network, no Valgrind.
	@#
	@# It produces TWO strictly-separated outputs: (2a) a gate-eligible cost/agreement
	@# artifact (integer cost vectors, consumed_steps, derived_count, deterministic
	@# peak-live bytes, verdict tokens, and the band-gated total-allocation scalars;
	@# NO wall-clock / peak-RSS), and (2b) a REPORT-ONLY advisory table on stderr
	@# carrying non-deterministic wall/RSS.
	@#
	@# R1 pool-quiesce: `main` pins the process-GLOBAL Rayon pool to a single thread
	@# (`ThreadPoolBuilder::new().num_threads(1).build_global()`) before any measured
	@# engine case — good hygiene that makes peak-live-bytes rock-solid. After every
	@# allocation-measured case, a dedicated local four-worker pool runs the permanent
	@# rule-parallel fixture and records scheduler-independent candidate-row work,
	@# merge-buffer bounds, full output/provenance parity, and budget-cut parity. It
	@# records no wall-time claim. The TOTAL allocation
	@# bytes/count still carry a small irreducible transient (rayon/allocator scratch,
	@# ~0.008% on the most-recursive case, proven by differing back-to-back in-process
	@# measures), so they use the documented one-sided tolerance bands; peak
	@# simultaneously-live bytes nets that scratch to zero and remains exact in (2a).
	@#
	@# Replay assertion: the second run uses the harness's OWN `--check-cost` contract.
	@# Every deterministic descriptor field (including peak-live) must match exactly;
	@# alloc_bytes must remain inside its one-sided 1% band; alloc_count uses the greater
	@# of 1% and the measured 42-allocation quantized floor. A raw whole-
	@# artifact diff would contradict the documented allocation-jitter contract.
	@set -e; \
	  tmpdir="$$(mktemp -d)"; \
	  trap 'rm -rf "$$tmpdir"' EXIT; \
	  echo "→ bench-engines run 1 (artifact + advisory table on stderr)"; \
	  cargo run -q -p gmeow-bench-engines --bin bench-engines -- --emit-cost "$$tmpdir/cost-1.json"; \
	  echo "→ bench-engines run 2 (exact-descriptor + allocation-band replay)"; \
	  if ! cargo run -q -p gmeow-bench-engines --bin bench-engines -- --check-cost "$$tmpdir/cost-1.json" >"$$tmpdir/replay.log" 2>&1; then \
	    cat "$$tmpdir/replay.log"; \
	    echo "ERROR: replay diverged in an exact descriptor or breached the allocation tolerance band."; \
	    exit 1; \
	  fi; \
	  echo "✓ deterministic descriptors are byte-identical and total allocations remain in band ($$(wc -c < "$$tmpdir/cost-1.json")-byte artifact)"

.PHONY: maint-cl-ingest-fixture
maint-cl-ingest-fixture: ## (maintainer) Produce the committed CLIF ingestion fixture from its canonical logic source with O3/thin LTO.
	CFLAGS=-O3 CXXFLAGS=-O3 cargo run --locked --profile pipeline -p gmeow-logic-compile --example cl_ingest_fixture -- \
	  conformance/logic/cl-ingest/sample-kb.logic.ttl conformance/logic/cl-ingest/sample-kb.clif \
	  https://example.org/cl-ingest/genealogy/kb

maint-medium-sweep: ## (maintainer) Refresh bench/medium-baseline.json — the full dictionary strategy x target-length sweep plus the global codec x level sweep.
	@# The SINGLE producer of the committed dictionary winner table. It runs the
	@# committed-scope DAG (the stages `sync --outputs generated` runs) once, then
	@# for every MEASURABLE declared dictionary grid-searches (strategy x target
	@# length) over the same corpus the build trains from, scoring
	@# each cell by the TWO-PART CODE (the frames it primes, encoded through the cell's
	@# dictionary, PLUS that dictionary's own in-band bytes) against the declared
	@# no-dictionary gmeow:mediumProfileBaselineL12 code for the same frames. It also
	@# prices the global (codec x level) grid so the mandated zstd-rsyncable @ 12 chain
	@# is evidence rather than assertion.
	@#
	@# Mirrors maint-bench-baseline / maint-bench-cost-baseline: a deliberate,
	@# hand-committed refresh, never auto-drift. `stage-medium-dictionaries` trains each dictionary at its
	@# DECLARED point and grades that point against this table's grid, so the shipped
	@# dictionaries stay a deterministic function of the repository instead of a per-build
	@# search.
	@# A refresh is not required for every corpus edit: the stage trains at the DECLARED
	@# point, a declaration within the near-tie margin of the winner is accepted, and an
	@# ordinary build whose corpus digest no longer matches the table warns and records the
	@# stale evidence. A release build refuses that drift, so refresh before releasing.
	@#
	@# It exits NON-ZERO on the one declared stop-and-ask condition — a dictionary does
	@# not pay for itself at its best cell (retiring a shipped dictionary orphans every
	@# artifact already primed with it). The artifact is written FIRST: the evidence is
	@# the point. That the mandated chain is not the codec grid's SIZE argmin is RECORDED
	@# rather than a stop: the question was raised once and answered (the chain is kept —
	@# see bench/README.md), and re-raising it every refresh would make the lane fail
	@# forever.
	@# The explicit sweep excludes its dictionary-table consumer and GTS sink.
	@# It therefore needs no declaration-derived seed or preexisting bundle.
	$(GMEOW_DEV) medium-sweep --out bench/medium-baseline.json
	@echo "wrote bench/medium-baseline.json ($$(wc -c < bench/medium-baseline.json) bytes) — regenerate + commit bench/medium-baseline.json and generated/medium/dictionary-effect.ttl"

maint-refresh-term-release-authority: ## (maintainer) Advance the computed term-changelog authority at an accepted release boundary.
	@# This is the ONLY ordinary producer of the tracked previous-release authority.
	@# It first renders the current manifest against the old authority, then proves
	@# that promoting that result is a fixed point. Ordinary sync only consumes the
	@# tracked evidence and can never advance semantic history from ignored generated/.
	$(GMEOW_DEV) term-release-authority

maint-medium-model-facing-diff: ## (maintainer) Cross-branch ZERO-MODEL-FACING-CHANGE proof: regenerate the merge-base commit in its OWN temp worktree with its OWN toolchain, then byte-compare the GMN-dialect artifact set (generated/projections/lang ebnf|gbnf|lark dirs, the whole gmn1/ pack, token-metrics.ttl, the glyph tables) against this branch's regenerated tree.
	@# WHAT IT COMPARES, exactly: the set of paths the declared GMN-dialect predicate
	@# (crates/pipeline/src/gmn_dialect.rs) selects out of each tree's materialized
	@# generated/ directory — the EBNF / GBNF / Lark grammar surfaces, the whole versioned
	@# GMN-1 pack, gmn1/v*/token-metrics.ttl and the glyph tables for operator symbols — first as SETS
	@# (an artifact that appeared or vanished is a model-facing change) and then BYTE FOR
	@# BYTE. Two predicate clauses are DECLARED to resolve to zero paths and are documented
	@# in that module rather than silently absent: `abnf/**` (no authored grammar is inside
	@# the ABNF-expressible fragment, so that target emits a SoundUnder record and no
	@# artifact) and the GMN-1 primer (in memory, materialized only into the dist/llms.txt
	@# blobs — frozen instead by the llms-shape freeze in tests/model_facing_invariance.rs).
	@#
	@# WHY IT IS A maint- LANE AND NOT AN ON-GATE TEST: the merge base carries ZERO medium
	@# axis, so this branch's test binary cannot run there, and building the base workspace
	@# inside an on-gate test would put a second (and much slower) compile of a DIFFERENT
	@# commit inside `make check`. The base tree is regenerated ENTIRELY by its own
	@# checkout — its own Makefile, its own rust-toolchain, its own Cargo.lock. This
	@# branch's sources are never overlaid onto it; the only thing that crosses the
	@# boundary is the read-only path predicate (`gmn-dialect-paths`), because classifying
	@# the two trees with two different predicates would compare nothing.
	@#
	@# HOW TO RUN IT:
	@#     make check-sync SYNC_MODE=update    # materialize THIS branch's generated/ tree
	@#     make maint-medium-model-facing-diff  # regenerate the base and diff
	@# It needs `origin/main` fetched (it resolves `git merge-base HEAD origin/main`) and
	@# enough disk for a second full checkout + target dir. Exits non-zero on ANY set or
	@# byte difference; prints the offending paths.
	@set -eu; \
	  base="$$(git merge-base HEAD origin/main)"; \
	  echo "merge base: $$base"; \
	  test -d generated/projections/lang || { \
	    echo "ERROR: this branch's generated/ tree is not materialized — run 'make check-sync SYNC_MODE=update' first."; \
	    echo "       Comparing an unmaterialized tree would report every artifact as unchanged"; \
	    echo "       by comparing nothing."; \
	    exit 1; \
	  }; \
	  cargo build -q -p gmeow-pipeline --bin gmn-dialect-paths; \
	  lister="$$(cargo metadata --format-version 1 --no-deps -q | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')/debug/gmn-dialect-paths"; \
	  test -x "$$lister" || { echo "ERROR: could not locate the gmn-dialect-paths binary at $$lister"; exit 1; }; \
	  tmpdir="$$(mktemp -d)"; \
	  trap 'git worktree remove --force "$$tmpdir/base" >/dev/null 2>&1 || true; rm -rf "$$tmpdir"' EXIT; \
	  git worktree add --detach "$$tmpdir/base" "$$base" >/dev/null; \
	  echo "regenerating the merge base in $$tmpdir/base with ITS OWN toolchain…"; \
	  $(MAKE) -C "$$tmpdir/base" check-sync SYNC_MODE=update; \
	  "$$lister" "$$tmpdir/base" > "$$tmpdir/base.paths"; \
	  "$$lister" . > "$$tmpdir/head.paths"; \
	  if ! diff -u "$$tmpdir/base.paths" "$$tmpdir/head.paths" > "$$tmpdir/paths.diff"; then \
	    echo "ERROR: the GMN-dialect artifact SET changed between the merge base and this branch:"; \
	    cat "$$tmpdir/paths.diff"; \
	    exit 1; \
	  fi; \
	  moved=0; \
	  while IFS= read -r path; do \
	    if ! cmp -s "$$tmpdir/base/$$path" "./$$path"; then \
	      echo "MOVED: $$path"; \
	      moved=$$((moved + 1)); \
	    fi; \
	  done < "$$tmpdir/head.paths"; \
	  if [ "$$moved" -ne 0 ]; then \
	    echo "ERROR: $$moved GMN-dialect artifact(s) differ between the merge base and this"; \
	    echo "       branch. The medium axis re-CODES the bundle's bytes; it may not change"; \
	    echo "       what a model reads."; \
	    exit 1; \
	  fi; \
	  echo "✓ $$(wc -l < "$$tmpdir/head.paths") GMN-dialect artifact(s) byte-identical across the merge base and this branch"

maint-bench-cost-baseline: ## (maintainer) Refresh bench/cost-baseline.json from a fresh native run (offline; the drift-gated cost-ledger source).
	@# The SINGLE producer of the committed deterministic cost/agreement baseline:
	@# `gmeow-bench-engines --emit-cost` over the committed mini corpora (offline; no
	@# `--corpus-dir`, so external corpora are NOT included). Mirrors
	@# `maint-bench-baseline`: a deliberate, hand-committed refresh — never auto-drift.
	@# The deterministic part of the artifact (integer cost vectors, consumed_steps,
	@# derived counts, peak-live bytes, verdict-agreement tokens, the four-worker
	@# structural evidence record, and the per-corpus divergence-ledger tally) is a pure
	@# function of engine version + corpus. The two
	@# TOTAL-allocation scalars (alloc_bytes / alloc_count) are NOT byte-reproducible
	@# (allocation counts move in a measured 14-allocation quantum across a 42-count
	@# span on small cases), so instead of a raw two-run byte-diff
	@# the fresh baseline is re-verified with the harness's OWN band-aware `--check-cost`:
	@# it hard-fails on ANY exact-descriptor divergence AND on an alloc total outside the
	@# one-sided tolerance band, so a passing self-check proves the deterministic part is
	@# byte-identical and the alloc totals are within band. `generated/bench/cost-ledger.md`
	@# is the drift-gated projection (the `stage-export-cost-ledger` leaf), regenerated +
	@# committed alongside.
	@set -e; \
	  replay_log="$$(mktemp)"; \
	  trap 'rm -f "$$replay_log"' EXIT; \
	  cargo run -q -p gmeow-bench-engines --bin bench-engines -- --emit-cost bench/cost-baseline.json; \
	  if ! cargo run -q -p gmeow-bench-engines --bin bench-engines -- --check-cost bench/cost-baseline.json >"$$replay_log" 2>&1; then \
	    cat "$$replay_log"; \
	    echo "ERROR: a fresh run diverged from the just-written bench/cost-baseline.json (exact descriptor drift, or an alloc total outside the tolerance band)."; \
	    exit 1; \
	  fi; \
	  echo "wrote bench/cost-baseline.json ($$(wc -c < bench/cost-baseline.json) bytes; deterministic part byte-identical + alloc totals within band on the self-check) — regenerate + commit generated/bench/cost-ledger.md"

# The bounded ORE subset cap: the ORE 2015 sample corpus is ~725 MB / 1920
# ontologies. Grading all of them is intractable for a maint lane, so we cap to
# the first ORE_GRADE_CAP ontologies of the EL-consistency task (the profile whose
# fragment the native DL consistency path is closest to deciding). Override on the
# command line (`make maint-external-corpora ORE_GRADE_CAP=50`) to widen the sweep.
ORE_GRADE_CAP ?= 12

maint-external-corpora: ## Grade the native reasoner against the full Lane-B external corpora (W3C OWL 2 suite + ORE 2015) over the network; record divergences as a gmeow:Finding graph.
	mkdir -p .tmp/w3c-owl2 generated/conformance
	curl -sSL https://www.w3.org/2009/11/owl-test/all.rdf -o .tmp/w3c-owl2/all.rdf
	cargo run -p gmeow-conformance --bin ingest-external -- --grade-suite .tmp/w3c-owl2/all.rdf w3c-owl2-full generated/conformance/divergence-w3c-owl2-full.nq
	# ── W3C OWL 2 EL profile suite (reproducible EL grade) ───────────────────
	# Grades only the EL-profile subset so the EL divergence numbers (DlGap /
	# CorpusOnly counts) have a committed, deterministic reproduction command.
	# The soundness gate hard-fails on any CorpusOnly row (wrong decided answer)
	# and on any DlGap outside the committed quarantine baseline.
	curl -sSL https://www.w3.org/2009/11/owl-test/profile-EL.rdf -o .tmp/w3c-owl2/profile-EL.rdf
	cargo run -p gmeow-conformance --bin ingest-external -- --grade-suite .tmp/w3c-owl2/profile-EL.rdf w3c-owl2-el-full generated/conformance/divergence-w3c-owl2-el-full.nq
	# ── ORE 2015 Reasoner Competition Corpus (Zenodo DOI 10.5281/zenodo.18578) ──
	# LICENSE: the corpus is licensed for reasoner-BENCHMARKING use ONLY — NOT
	# redistribution ("the open access extends only to this purpose; all individual
	# ontologies retain their own license restrictions; removal-on-request"). So we
	# DOWNLOAD it for benchmarking (license-compliant) and grade in a scratch temp
	# dir; NOTHING ORE is ever vendored/committed (.tmp + generated/conformance are
	# gitignored). The grade hard-fails on any fetch/extract/soundness error.
	bash -euo pipefail -c '\
	  cap=$(ORE_GRADE_CAP); \
	  zip=.tmp/ore2015/ore2015_sample.zip; \
	  sub=.tmp/ore2015/subset; \
	  mkdir -p .tmp/ore2015 "$$sub"; \
	  rm -f "$$sub"/*.owl; \
	  if [ ! -s "$$zip" ]; then \
	    curl -sSL -o "$$zip" "https://zenodo.org/api/records/18578/files/ore2015_sample.zip/content"; \
	  fi; \
	  unzip -o -q -j "$$zip" "pool_sample/el/consistency/fileorder.txt" -d .tmp/ore2015; \
	  files=$$(head -n "$$cap" .tmp/ore2015/fileorder.txt | tr -d "\r" | sed "s#^#pool_sample/files/#"); \
	  unzip -o -q -j "$$zip" $$files -d "$$sub"; \
	  test -n "$$(ls -A "$$sub"/*.owl 2>/dev/null)" || { echo "ORE extract produced no ontologies"; exit 1; }; \
	  cargo run -p gmeow-conformance --bin ingest-external -- --grade-ore "$$sub" ore2015-el-consistency generated/conformance/divergence-ore2015-el.nq; \
	'
	@echo "external-corpora grading complete; divergences in generated/conformance/divergence-w3c-owl2-full.nq + divergence-ore2015-el.nq"

# The scratch dir the Lane-B TPTP grade reads `*.p` problems from. Populate it from
# a local TPTP distribution checkout, or set TPTP_SUBSET_URL to a tarball of a
# decidable subset. Defaults to a gitignored scratch dir (never committed).
TPTP_PROBLEMS_DIR ?= .tmp/tptp
TPTP_SUBSET_URL ?=

maint-tptp-corpus: ## Grade the native FOL path against a live/local TPTP subset (Lane-B, per-problem licensed, NEVER vendored); record divergences as a gmeow:Finding graph.
	# `.tmp` holds the fetched subset tarball; create it explicitly so an overridden
	# TPTP_PROBLEMS_DIR (pointing outside `.tmp`) does not leave `curl -o .tmp/...` without a parent.
	mkdir -p .tmp $(TPTP_PROBLEMS_DIR) generated/conformance
	# TPTP problems carry PER-PROBLEM licenses and are NEVER vendored/committed
	# ($(TPTP_PROBLEMS_DIR) is a gitignored scratch dir). This lane parses the real
	# FOF/CNF bodies, applies the FOL-negation reduction, lowers the EL/DL fragment,
	# and grades the native decision against each problem's `% SZS status` / `% Status`
	# ground truth. A problem outside the native fragment is recorded as an honest
	# DlGap `gmeow:Finding` (never a silent pass). It is the documented path from the
	# tiny committed Lane-A `tptp-mini` corpus to the full distribution.
	bash -euo pipefail -c '\
	  dir="$(TPTP_PROBLEMS_DIR)"; url="$(TPTP_SUBSET_URL)"; \
	  if [ -n "$$url" ] && [ -z "$$(ls -A "$$dir"/*.p 2>/dev/null)" ]; then \
	    echo "fetching TPTP subset tarball $$url"; \
	    curl -sSL "$$url" -o .tmp/tptp-subset.tgz; \
	    tar -xzf .tmp/tptp-subset.tgz -C "$$dir" --strip-components=1 || tar -xzf .tmp/tptp-subset.tgz -C "$$dir"; \
	  fi; \
	  test -n "$$(find "$$dir" -name "*.p" -print -quit 2>/dev/null)" || { \
	    echo "no TPTP *.p problems under $$dir."; \
	    echo "populate it from a local TPTP checkout (cp \$$TPTP_HOME/Problems/SYN/*.p $$dir/),"; \
	    echo "or run: make maint-tptp-corpus TPTP_SUBSET_URL=<tarball-of-decidable-problems>"; \
	    exit 1; }; \
	  cargo run -p gmeow-conformance --bin ingest-external -- --grade-tptp "$$dir" tptp-live generated/conformance/divergence-tptp.nq; \
	'
	@echo "TPTP Lane-B grading complete; divergences in generated/conformance/divergence-tptp.nq"

# The scratch dir the Lane-B OntoUML grade reads catalog models from (ontology.ttl /
# model.ttl). Populate it from a local `ontouml-models` checkout, or set
# ONTOUML_SUBSET_URL to a tarball of a catalog subset. Defaults to a gitignored
# scratch dir (never committed).
ONTOUML_MODELS_DIR ?= .tmp/ontouml
ONTOUML_SUBSET_URL ?=

maint-ontouml-corpus: ## Grade the native foundation disciplines against a live/local FAIR OntoUML/UFO catalog subset (Lane-B, CC BY-SA — NEVER vendored); record divergences as a gmeow:Finding graph.
	# `.tmp` holds the fetched subset tarball; create it explicitly so an overridden
	# ONTOUML_MODELS_DIR (pointing outside `.tmp`) does not leave `curl -o .tmp/...` without a parent.
	mkdir -p .tmp $(ONTOUML_MODELS_DIR) generated/conformance
	# The FAIR OntoUML/UFO catalog is CC BY-SA 4.0 (ReferenceOnly under the native
	# license policy) and is NEVER vendored/committed ($(ONTOUML_MODELS_DIR) is a
	# gitignored scratch dir). This lane parses the real OntoUML metamodel models,
	# lowers the endurant-sortal + relator fragment onto the native foundation
	# disciplines, audits each model's own license from its metadata, and records every
	# fired discipline (a presumed-clean model that trips a discipline) or capability
	# gap as a gmeow:Finding. It is the documented path from the tiny committed Lane-A
	# `ontouml-mini` corpus to the full catalog.
	bash -euo pipefail -c '\
	  dir="$(ONTOUML_MODELS_DIR)"; url="$(ONTOUML_SUBSET_URL)"; \
	  if [ -n "$$url" ] && [ -z "$$(find "$$dir" \( -name "ontology.ttl" -o -name "model.ttl" \) -print -quit 2>/dev/null)" ]; then \
	    echo "fetching OntoUML catalog subset tarball $$url"; \
	    curl -sSL "$$url" -o .tmp/ontouml-subset.tgz; \
	    tar -xzf .tmp/ontouml-subset.tgz -C "$$dir" --strip-components=1 || tar -xzf .tmp/ontouml-subset.tgz -C "$$dir"; \
	  fi; \
	  test -n "$$(find "$$dir" \( -name "ontology.ttl" -o -name "model.ttl" \) -print -quit 2>/dev/null)" || { \
	    echo "no OntoUML models (ontology.ttl/model.ttl) under $$dir."; \
	    echo "populate it from a local ontouml-models checkout (git clone https://github.com/OntoUML/ontouml-models $$dir),"; \
	    echo "or run: make maint-ontouml-corpus ONTOUML_SUBSET_URL=<tarball-of-catalog-models>"; \
	    exit 1; }; \
	  cargo run -p gmeow-conformance --bin ingest-external -- --grade-ontouml "$$dir" ontouml-live generated/conformance/divergence-ontouml.nq; \
	'
	@echo "OntoUML Lane-B grading complete; divergences in generated/conformance/divergence-ontouml.nq"

# ── dbunibas/chasebench (NO LICENSE -> ReferenceOnly -> refused) ──────────────────
# The upstream ChaseBench distribution ships NO license file (verified: GitHub reports
# no license), so gmeow_license::policy_for_license classifies it ReferenceOnly: it may
# be REFERENCED but never vendored or converted. This lane FETCHES it, CHECKS the
# license, and HARD-FAILS. This is the honest no-optionality behavior: the lane
# exists, fetches, checks, and refuses.
CHASEBENCH_URL ?= https://github.com/dbunibas/chasebench/archive/refs/heads/master.tar.gz

maint-chasebench-corpus: ## (maintainer) Fetch dbunibas/chasebench, check its license, and HARD-FAIL (no license -> ReferenceOnly; NEVER in `make check`).
	mkdir -p .tmp/chasebench
	bash -euo pipefail -c '\
	  url="$(CHASEBENCH_URL)"; tgz=.tmp/chasebench/src.tar.gz; \
	  echo "-> fetching dbunibas/chasebench from $$url"; \
	  if curl -fsSL "$$url" -o "$$tgz"; then \
	    rm -rf .tmp/chasebench/chasebench-*; \
	    tar -xzf "$$tgz" -C .tmp/chasebench/ || true; \
	    root=$$(find .tmp/chasebench -maxdepth 1 -type d -name "chasebench-*" | head -1); \
	    if [ -n "$$root" ] && find "$$root" -maxdepth 1 \( -iname "license*" -o -iname "copying*" \) | grep -q .; then \
	      echo "UNEXPECTED: dbunibas/chasebench now ships a license file — re-audit it through"; \
	      echo "gmeow_license::policy_for_license before enabling conversion."; \
	      exit 1; \
	    fi; \
	    echo "-> fetched; confirmed NO license file is present in the upstream tree."; \
	  else \
	    echo "-> fetch failed (network unreachable or ref moved); the license status is unchanged."; \
	  fi; \
	  echo ""; \
	  echo "HARD FAIL: dbunibas/chasebench ships NO license. Under gmeow_license::policy_for_license"; \
	  echo "  an unlicensed corpus is ReferenceOnly — it CANNOT be vendored or converted into a"; \
	  echo "  runnable bench corpus."; \
	  echo "remediation: obtain an explicitly licensed upstream corpus before adding any runnable conversion."; \
	  exit 1; \
	'

# The token-cost-matrix fetch sources. o200k/cl100k are embedded (tiktoken-rs) and Qwen is
# vendored (Apache-2.0, blake3-pinned in-repo). Llama (Meta Llama 3 Community License) and
# Gemma (Gemma Terms of Use) are AGPL-INCOMPATIBLE restricted licenses, so — exactly like
# maint-tptp-corpus / maint-ontouml-corpus — their tokenizer.json assets are FETCHED here at
# maint-time into the git-ignored .tmp/, blake3-verified against the committed pins, used
# in-process, and NEVER committed. Defaults point at ungated faithful re-hosts of Meta's /
# Google's exact tokenizers (identical bytes => identical pin). To fetch from the canonical
# GATED repos (meta-llama / google) instead, override the URL and export HF_TOKEN (the fetched
# bytes must still match the pinned blake3, or the lane HARD-FAILS).
LLAMA_TOKENIZER_URL ?= https://huggingface.co/NousResearch/Meta-Llama-3-8B/resolve/main/tokenizer.json
GEMMA_TOKENIZER_URL ?= https://huggingface.co/unsloth/gemma-2-2b/resolve/main/tokenizer.json

maint-gmn-cost-matrix: ## (maintainer) Full five-family GMN token-cost matrix over the emitted GMN/Turtle/JSON-LD grounding serializations; flags byte-fragmenting glyphs per vocab. OFF-gate (INFORMS; never in `make check`).
	@# Runs the five mandated tokenizer families (o200k_base + cl100k_base embedded via
	@# tiktoken-rs; Qwen vendored + blake3-pinned; Llama + Gemma fetched-at-maint-time) over the
	@# SAME emitted GMN / Turtle / JSON-LD serializations of the grounding corpus the on-gate
	@# byte-fallback estimator gates, and writes dist/bench/gmn-token-cost-matrix.md.
	@# NOT a `make check` (CHECK_DAG) target: it INFORMS the S2-S4 glyph/tokenizer co-design; the
	@# on-gate teeth remain `compute_token_metrics`. HARD-FAILS if ANY of the five families cannot
	@# be fetched/verified (no silent three-family degrade), and re-checks byte-identity across two
	@# runs like maint-bench-cost-baseline.
	@#
	@# Llama/Gemma license note: their licenses are non-free and AGPL-incompatible, so the assets
	@# are NEVER committed — fetched here, verified, and discarded, mirroring the repo's other
	@# restricted-license Lane-B corpora. See crates/gmn-cost-matrix/assets/vocab/PROVENANCE.md.
	bash -euo pipefail -c '\
	  dir=.tmp/gmn-cost-matrix; mkdir -p "$$dir"; \
	  if [ -n "$${HF_TOKEN:-}" ]; then AUTH=(-H "Authorization: Bearer $$HF_TOKEN"); else AUTH=(); fi; \
	  echo "-> fetching Llama tokenizer.json ($(LLAMA_TOKENIZER_URL))"; \
	  curl -fsSL $${AUTH[@]+"$${AUTH[@]}"} "$(LLAMA_TOKENIZER_URL)" -o "$$dir/llama.json" || { \
	    echo "ERROR: Llama tokenizer.json fetch failed. Override LLAMA_TOKENIZER_URL or (for the"; \
	    echo "  gated meta-llama repo) export HF_TOKEN. The five families are mandatory — no partial matrix."; \
	    exit 1; }; \
	  echo "-> fetching Gemma tokenizer.json ($(GEMMA_TOKENIZER_URL))"; \
	  curl -fsSL $${AUTH[@]+"$${AUTH[@]}"} "$(GEMMA_TOKENIZER_URL)" -o "$$dir/gemma.json" || { \
	    echo "ERROR: Gemma tokenizer.json fetch failed. Gemma is gated:manual on google/gemma-2-2b —"; \
	    echo "  accept its license and export HF_TOKEN, or override GEMMA_TOKENIZER_URL to an authorized"; \
	    echo "  source. The five families are mandatory — no partial matrix."; \
	    exit 1; }; \
	  echo "-> running the full five-family matrix (blake3-verifies each fetched asset)"; \
	  cargo run -q -p gmeow-gmn-cost-matrix --bin gmn-cost-matrix -- --llama "$$dir/llama.json" --gemma "$$dir/gemma.json"; \
	  echo "-> determinism re-check (second run must be byte-identical)"; \
	  cargo run -q -p gmeow-gmn-cost-matrix --bin gmn-cost-matrix -- --llama "$$dir/llama.json" --gemma "$$dir/gemma.json" --out "$$dir/recheck.md"; \
	  if ! diff -q dist/bench/gmn-token-cost-matrix.md "$$dir/recheck.md" >/dev/null; then \
	    echo "ERROR: the token-cost matrix drifted between two runs — non-deterministic render."; exit 1; fi; \
	  echo "✓ wrote dist/bench/gmn-token-cost-matrix.md (five families, byte-identical across two runs)"; \
	'

$(RUST_READY_STAMP): $(RUST_INPUTS) generated/projections/lang/gmn-codebook.cbor | verify-wasm-codebook
	@mkdir -p $(dir $@)
	@# Match the exact nextest profile consumed by the required suite and CI archive. A
	@# default-profile prebuild is a different inventory and makes both consumers rebuild.
	cargo nextest run --no-run --profile ci $(RUST_TEST_WORKSPACE_ARGS) $(NEXTEST_PARTITION_ARG)
	@# Test compilation cannot replace or create the optimized corpus producer.
	@touch $@
