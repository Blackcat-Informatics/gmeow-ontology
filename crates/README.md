<!--
SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
SPDX-License-Identifier: AGPL-3.0-only
-->

# Rust Crate Source Map

The Rust workspace is the native implementation surface for GMEOW's ontology,
logic, validation, documentation, and pipeline paths. Use this map to decide
where source documentation belongs before opening a crate.

Directory names are short; package names are not. `crates/ns` publishes
`gmeow-ns`, `crates/mcp` publishes `gmeow-mcp`, and so on. The authority for a
package name is always the `name` key of that directory's `Cargo.toml` — this
map names packages, and a committed test keeps it honest.

Put high-level crate orientation in each crate's `README.md` where one exists,
public API contracts in `//!` module documentation, and non-obvious invariants
next to the code that enforces them.

## Layers

The RDF 1.2 kernel itself is **not** in this workspace. It lives in the sibling
`purrdf` package and is consumed through one exact-pinned umbrella dependency
(`purrdf` in the root `[workspace.dependencies]`), which owns the data model,
codecs, canonicalization, SHACL, SPARQL, the C ABI, and its own wasm build.
Crates here compose over it; none re-implements it.

| Area | Crates | Purpose |
| --- | --- | --- |
| Foundation values | `gmeow-action-cache`, `gmeow-ns`, `gmeow-errors`, `gmeow-license`, `gmeow-math`, `gmeow-term-arena`, `gmeow-toml-value` | One bounded receipt/blob/election authority, registered term namespaces, the diagnostics/error substrate, the vendoring-policy classifier, exact-rational geometry, and the one hash-consed, binder-aware, content-addressed structured-term arena — carrying no reasoning runtime, so any front-end can intern a term without linking the engine, and an owned, key-ordered TOML value tree over the PurRDF parser for manifests and authored policy files. |
| RDF transport and bundle access | `gmeow-transcode`, `gmeow-bundle-view`, `gmeow-bundle-import`, `gmeow-gts-profile` | Parse/serialize any RDF 1.2 codec through the frozen dataset IR with realized-loss accounting, read a materialized `gmeow.gts` bundle without the build executor, share one self-verifying graph-preserving native import across processes, and author one through the single mandated GTS door that declares the frame profile every payload frame must carry. |
| Logic engines | `gmeow-logic-compile`, `gmeow-logic`, `gmeow-conformance`, `gmeow-select-rows` | The pure parse→IR→project compiler, the world-indexed reasoning core, and the native conformance harness that gates both, and the row-at-a-time consumption of a prepared SPARQL SELECT through the native cursor. |
| Validation and slice authoring | `gmeow-validate`, `gmeow-slicetest`, `gmeow-slice-quality`, `gmeow-slice-brief`, `gmeow-test-batch-macros` | Tier-1 conformance plus the authoring dev gate, the slice-resident test-DSL harness, the per-slice quality rubric, authoring-packet assembly, and the test-only proc macro that batches corpus-backed cases into one process. |
| Build and release | `gmeow-pipeline`, `xtask`, `gmeow-build-inputs` | The dogfooded single-pass build DAG over an in-memory RDF dataflow, and the worktree-local orchestration of the developer gate, and the typed, fail-closed admission of production source selection and compiler inputs. |
| Documentation | `gmeow-docs`, `gmeow-docs-model`, `gmeow-docs-catalog`, `docs-print-source`, `docs-print` | The typed documentation model over the slice catalog, its renderer-free core, the distribution matrix and concept lattice read from the bundle, the deterministic Typst-source renderer (no Typst engine), and the PDF compiler with its `docs-print-pdf` program. |
| Command surfaces and services | `gmeow-cli-core`, `gmeow-cli`, `gmeow-dev-cli`, `gmeow-dev-support`, `gmeow-dev-slice-quality`, `gmeow-lsp`, `gmeow-mcp`, `gmeow-mcp-dev` | Shared console/reporter/exit-code foundation, the consumer command surface, the repo-maintenance command surface with its shared helpers and slice-quality command bodies, editor diagnostics and SARIF, the bundle-only MCP engine, and the repo-reading MCP dev tools. |
| wasm packaging | `gmeow-validate-wasm`, `gmeow-reason-wasm`, `gmeow-gmn-wasm`, `gmeow-query-wasm`, `gmeow-mcp-core-wasm`, `gmeow-mcp-wasm` | WebAssembly bindings for the repo-free validator, the reasoner, the GMN codec, the RDF 1.2 / SPARQL query engine behind the documentation playground, the lean MCP core image, and its demand-loaded reasoning segment. The documentation site dispatches to the first four modules by capability. The console widgets speak JSON-RPC to the two MCP modules. |
| browser host | `gmeow-browser-host` | Connects PurRDF's evaluator to the JavaScript clock and entropy at startup in the query, validation and MCP modules. |
| Domain corpora and modeling | `gmeow-affect`, `gmeow-affect-ingest`, `gmeow-foundation-corpus`, `gmeow-lang-bridge`, `gmeow-lang-form`, `gmeow-math-lift`, `gmeow-music` | Affect-intensity geometry and attributed classifier ingestion, the narrative foundation corpus importer, the linguistic bridge and form AST, the file-reading `math:` ingestion front-ends that lift R scripts, ONNX graphs, and TSTP derivations into the shipped `math:` codomain (kept out of the pure in-bundle producers), and the music-package toolchain. |
| Off-gate measurement | `gmeow-bench-engines`, `gmeow-bench-main`, `gmeow-cost-measure`, `gmeow-gmn-cost-matrix`, `gmeow-perf-evidence`, `helper-census` | Engine-vs-reference benchmarking, the shared entry point of the wall-clock benches, the harness-scoped counting allocator, the tokenizer cost matrix, and dependency-light CI timing/inventory evidence tools, and the dev-only structural helper census checked against the helpers ledger. Leaf crates — nothing ships depends on them. |

## Documentation Hot Spots

The densest directories currently merit per-directory or module-level
orientation:

| Path | Why it matters |
| --- | --- |
| [`pipeline/src/stages/`](pipeline/src/stages/README.md) | Each file is a production build-DAG stage with source/output ownership rules. |
| [`logic/src/`](logic/src/README.md) | Several reasoning engines, result contracts, and certifiers share one crate. |
| [`validate/src/`](validate/src/README.md) | Validation lints mix the wasm-clean repo-free core with repo-reading dev-gate modules. |
| [`logic-compile/src/projections/`](logic-compile/src/projections/README.md) | Projection targets encode explicit preservation and loss behavior. |

## Local Checks

Use Make targets from the repository root:

```bash
make rust-docs       # Build public Rust API docs; fail on broken/redundant links.
make rust-test       # Run nextest and doctests.
make crate-check     # Verify Rust crate layering and acyclic crate DAGs.
make wasm            # Build the wasm package lane.
```
