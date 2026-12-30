<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# The Gate and the Pipeline — Doctrine

> **Genre.** A doctrine document, not a style guide. Every principle below is
> stated as a rule, and every rule is followed by the **real defect in this
> repository** that produced it, cited by file, Make target and commit. A rule
> with no case does not belong here; a case with no rule is just history.
>
> **Audience.** Anyone who adds or changes a `make check` task, a `make heavy`
> lane, a pipeline stage, a nextest budget, a ratchet baseline, or a claim in
> help text about what a gate enforces.
>
> **Scope.** How the producer and the gate relate: who runs the pipeline, who
> grades its output, what a gate is allowed to assume, and when a gate is
> allowed to read a record instead of recomputing it.
>
> **Relation to [`docs/PIPELINE_SPINE.md`](./PIPELINE_SPINE.md).** That document
> is canonical for what happens *inside* a run — the in-memory carrier, the
> single `gmeow.gts` terminal, the superset law, and the post-pipeline fanout.
> This document is canonical for what happens *around* a run — how it is
> invoked, how it is scheduled, and how its outputs are graded. Neither
> restates the other. Where a rule here depends on a spine rule, it links to
> the section rather than paraphrasing it.

## 1. How to run the gate

| You want | Run | Notes |
| --- | --- | --- |
| To verify your work | `make check` | THE entry point. Its DAG runs the producer in update mode as its first node, then gates. One hold of the host-global lock. |
| Artifacts, no gate | `make check-sync SYNC_MODE=update` | Rarely what you want. Scope with `SYNC_OUTPUTS={generated,docs,all}`; authored output families select stage roots, followed by their complete producer closure. The current independent `stage-export-yaml-ld`, `stage-export-export` and `stage-export-okf` roots run under `all`. |
| Read-only drift verification | `make check-sync` | `SYNC_MODE=check` is the default, so a bare invocation can never mutate the tree. |
| The external docs fanout | `make check-sync SYNC_MODE=update SYNC_OUTPUTS=docs` | Adds the materialize-then-`build` ordering that scope alone needs. |
| A clean-clone bootstrap | `make install` | Builds only the producer, materializes, then builds the consumer CLIs. |
| To see the schedule | `cargo xtask check --explain` | A dry run. It prints the wave plan and returns **without** taking the host lock. |
| The breadth lanes | `make heavy` | CI-only. It refuses unless `CI=true` **and** a CI-vendor marker is set. Run one locally by name (`make wasm-parity`). |
| To regenerate | — | `make regen` refuses, unconditionally. See P1. |

`make check` materializes and then gates in the same run. There is never a
separate regeneration step to perform first; performing one runs the whole
pipeline twice and queues the machine behind you.

After taking its lock, `sync` checks the authored file references in slice test
specifications and flagship manifests before hashing inputs or starting the
pipeline. Competency queries and projection queries resolve from the checkout
root. Competency data and imports, conformance examples, structural witnesses,
and flagship examples resolve from their owning slice. A competency query must
also fall under a root included in the documentation cache key. The check reads
each declaring Turtle source and verifies that its targets are readable authored
files. It reports the declaring source, RDF subject, predicate, path, and required
base for each bad reference.

The PurRDF manifests constrain the version to major 6 and pin the official Git
repository. The root, fuzz and CLIF lockfiles resolve version `6.0.0` at revision
`438a0bf07b62b082e4623c0e851272e95d39afa8`. Every `purrdf*` requirement and
locked package must satisfy the major 3 floor (`PURRDF_MAJOR_FLOOR`).
JSON source-input macro expansion requires the exact `purrdf-lex` package owner.
Git dependencies must resolve to the declared commit in the official repository.
A registry dependency on `purrdf` or `purrdf-lex` is refused: no registry release
of major 6 is reviewed. Review the macro protocol in
[`crates/build-inputs/src/json_macros.rs`](../crates/build-inputs/src/json_macros.rs)
alongside normal dependency and consumer qualification when the revision moves.
`Cargo.lock` records the concrete version and the exact commit.
The detached
fuzz and CLIF workspaces commit their own lockfiles. `make maint-pin-purrdf`
resolves the authored dependency requirements in all three. The fuzz workspace resolves every
PurRDF package it selects to the same identity in the production lockfile.
Production-only components need not be linked into fuzzers; a fuzz-only component
or any version, source or checksum drift is rejected. `make fuzz-substrate-check` verifies that
agreement read-only before `make fuzz-smoke` starts. Browser engines retain
mandatory stamps and parity witnesses for the exact root-lockfile substrate.
`make maint-bump-purrdf VERSION=...` updates the root and fuzz lockfiles within the authored
requirements, then runs `make maint-refresh-wasm-assets`: prepare all six browser
engines and their stamps, run one full `make check` to produce and gate the current
bundle, and run all six Node parity lanes against it. This order avoids asking a
new validator to accept a stale bundle before its corrected producer can run.
`maint-prepare-wasm-assets` is only that workflow's explicit preparation boundary;
its digest records identify candidate bytes and do not claim parity acceptance.
Every verification step remains mandatory. Substrate provenance records manifest
requirements and resolved versions as separate claim dimensions.

The hosted `maint_wasm_refresh` maintenance profile separates image preparation
from bundle-dependent witnesses. Its `images` operation produces only the closed
browser-codebook stage closure, then builds all six engines and records the exact
Git revision beside each crate version. It returns candidate assets, the producer
receipt, selected codebook identity, tool identities and output digest for review.
It never qualifies those candidates as ordinary CI or parity evidence. After the
images and genuinely measured medium table are committed, its `witnesses`
operation produces the current bundle and authenticates its import before
refreshing native witnesses. Final PR qualification still runs the normal producer,
consumer and parity lanes over the reviewed committed bytes. A codebook-only
selector cannot satisfy the full test-fixture prefix.

Browser bootstrap writes its own
`.cache/gmeow-sync/wasm-codebook-manifest-v2.json`. Image preparation explicitly
selects that file; ordinary consumers continue to select the full
`test-fixture-manifest-v2.json`. Bootstrap publication never replaces or reads
the full selector. Both selections retain exact digest and action-receipt admission.
The ordinary fixture producer verifies this boundary by producing the bootstrap
after its full prefix, checking the original full-selector digest, and admitting
both selections read-only before any test runner starts.

The bootstrap selects `stage-native-codebook` and its original-source parser.
That complete stage owns the authenticated codebook at
`generated/projections/lang/gmn-codebook.cbor`. The archive stage reads that exact
artifact directly into the language projection family. Mappings never copies
the codebook into its independently cached contribution.
Mappings retains its mandatory SPDX substrate reconciliation. Browser bootstrap
therefore requires a codebook receipt, rather than a mappings receipt that also
depends on the shipped engines being replaced.

Compiler-owner qualification has a separate explicit producer:
`make produce-compiler-owner-test-fixtures`. It selects only `stage-compile-logic`
and its `stage-parse-sources` dependency through the authored production DAG, and
requires `pipeline/module-validation-fixtures.json`. Its independent selector is
`.cache/gmeow-sync/compiler-owner-fixture-manifest-v2.json`; publication preserves
the full finalized selector and warm candidate. The read-only
`make verify-compiler-owner-test-fixtures` authenticates the existing optimized
executable and its current checkout source inventory without building or repairing it.
It rebinds current raw inputs, implementation, toolchain, profile, features and exact
closure, then authenticates the cached compiler
product and required artifact commitment. The parser has receipt-only source-catalog
graph and typed-handle commitments; verification never rebuilds that catalog.

Run existing compiler-owner cases with
`make nextest-compiler-owner NEXTEST_FILTER='test(finance_grounding)'`. This runner
binds the separate selector and its exact digest and never invokes a producer. Test
binaries consume the selected producer identity across build profiles. Missing,
stale, incomplete or wrong-scope selections fail without searching another selector.
This scope qualifies generated owner profiles and retained callable inputs.
Consumers assembling a cross-module owner must select every required canonical record,
such as kernel determinacy seeds. They must not synthesize missing type evidence.
Registered slice-spec verdicts, main World reasoning, constraint-shapes export, whole-bundle
runtime and installed consumer acceptance retain their separate requirements; the full
fixture profile and normal gate still require their complete outputs.

Run `make produce-docs-test-fixtures` to build the full documentation fixture
family before bundle materialization. It uses the authenticated constraint
catalog and term manifest from their declared production closure, including
native reasoning. The docs model action binds both stage receipts and both
artifact digests alongside the authored inputs. The producer renders each
available language and the book, then publishes
`.cache/gmeow-sync/docs-fixture-manifest-v2.json` atomically.

`make verify-docs-test-fixtures` authenticates the producer, the current
catalog and authored inputs, and the selected model, language sites and book
read-only. `make nextest-docs-fixtures` binds the same selector and runs the
documentation goldens. The full test gate uses its combined selector.

### Producing and non-producing developer commands

Only a command that produces needs the authenticated producer build. The developer CLI
classifies each command in one place (`requires_admission` in
`crates/gmeow-dev-cli/src/dev_producer.rs`), and `gmeow-dev producer-boundary -- <command>`
prints `producer` or `exempt` for it. `scripts/gmeow-dev-route`, the default `GMEOW_DEV` of
the Makefile, asks that question and runs a producing command through
`cargo xtask producer run --`. It runs every other command, such as `make crate-check` and
`make i18n-lint`, from an ordinary development build, so a static check never waits for the
optimized producer. No second list of commands exists.

A producing command run through a development binary still refuses at admission. An
argument list the CLI cannot parse is exempt, because parsing produces nothing and the
development binary reports the usage error.

The command is the same in every CI job. `make crate-check` runs the same way everywhere,
and so does every other target. The tool it runs is set per job. A job that already holds
the admitted producer binary sets `GMEOW_DEV` (producing and validation targets) and
`TEST_FIXTURE_TOOL` (read-only fixture verification) to `./dist/bin/gmeow-dev`. A job without
the binary takes the route. The jobs that set `GMEOW_DEV` are `maint-wasm-refresh`,
`fixture-prefix`, `fixture-complete`, `ontology-validate`, `ontology-generated`,
`ontology-reason`, `ontology-misc` and `heavy`. The jobs that set `TEST_FIXTURE_TOOL` are
`maint-wasm-refresh`, `fixture-prefix`, `fixture-complete`, `rust-archive`, `rust-static` and
`heavy`. No other job sets either variable. A job that holds the binary therefore never
compiles a second, debug binary for its checks; the debug build costs about 39 minutes on a
cold cache.

### Hosted CI jobs

The hosted workflow is `.github/workflows/ci.yml`. Its `quality` job is the verdict:
it succeeds only when every job it needs ran and succeeded, and it names each job
that did not run or did not succeed.

- `producer-build` builds the authenticated producer on every run.
- `generation` cold-materializes the generated product twice on a hosted runner. It
  runs on pushes to `main`, on the nightly schedule, and on pull requests labelled
  `generation`. A `pull_request` run reads the labels when it starts, and labelling
  alone starts no run, so the label applies from the next push. Its resource
  observations are uploaded as `generation-resources-*` artifacts; peak resident
  memory and wall time are read from those.
- Every other run that selects `quality` leaves `generation` unrun. The `quality` verdict then names the
  producer chain as not selected for the event and stays red. That is the intended
  result, not a job failure, and a selected `generation` that does not run still fails
  the verdict.
- `fixture-prefix` remains disabled on the hosted lane and is not a `quality` need.
  Its output feeds the `fixture-complete` chain and the `heavy` and `rust-static` jobs
  directly, so the Rust, heavy and consumer jobs that need it never run hosted. The
  `quality` verdict therefore stays red on every run that selects it, which is every
  run except the maintenance `workflow_dispatch` profiles, until that chain is hosted.
- The hosted lane does not run `make check`. The host gate is the authority for the
  sync and verify stages, and a hosted green verdict is not evidence for them.

### The build profile

`SYNC_PROFILE` selects the producer's build profile and passes it as
`gmeow-dev sync --profile <ordinary|release>`. It defaults to `ordinary` and
reaches nested `make` invocations as a command-line variable. The profile is chosen
explicitly, never inferred from the scope, the mode or the environment, and it is
folded into the cache key of every stage it affects.

`make release` and `make full-release` select `SYNC_PROFILE=release`;
`make release-sign-gts` compiles with `gmeow-dev compile-gts --profile release`; and
`make release-publish` runs `make verify-release`, whose
`verify-release-bundle --require-dictionary-evidence` refuses a bundle whose own
records do not show current dictionary evidence.

The profile changes one gate, the corpus-identity check on the committed dictionary
sweep evidence in `bench/medium-baseline.json`. The declared-point check runs under
both profiles: a declared cell absent from the committed grid, more than 1% above its
winner, or not below the no-dictionary baseline fails every build. When the table's
recorded corpus digest differs from the corpus the build resolved, an ordinary build
trains at the declared point, warns, and records the stale evidence on the shipped
realization; a release build refuses with `pipeline.medium.corpus-drift`. The cure in
both cases is `make maint-medium-sweep`, never an edited digest.

### Values derived from the canonical profile

Blank-node labels and canonical documents come from PurRDF's canonicalization
profile, and this repository persists values computed from them. The module
`crates/gts-profile/src/canon_profile.rs` pins PurRDF's default nested-refinement
labelling and line-sequence presentation alongside the explicit RDFC profile.
The snapshot stratum and coherence certificate use the flat RDFC presentation
recorded in their metadata. The term release authority uses the same flat
presentation for term definition digests. The GMN content digest uses the
RDFC overlay presentation defined by the GMN wire contract. For each substrate
upgrade, compare the affected values and regenerate them through the producer
listed below.

| Persisted value | Where it lives | Regenerated by |
| --- | --- | --- |
| Bundle hash, snapshot stratum digest, verification input digest, term definition digests, reasoner skolem IRIs for blank nodes, canonical labels in compiled projections | `gmeow.gts` and the `generated/` tree | `make check` |
| Term release authority digests | `metadata/releases/term-content-authority.json` | no producer re-blesses them; see below |
| Conformance projection goldens that print canonical labels | `conformance/logic/cases/**/expected/projections/` | `make maint-conformance-bless CASES="..."` |
| Browser engine images, which embed the linked canonicalizer, and their digest and substrate stamps | `crates/docs/assets/*/` | `make maint-bump-purrdf VERSION=...` |
| Snapshot goldens that carry term definition digests or semantic digests | `crates/docs/tests/snapshots/` | `make insta-review` |
| Corpus digests of the dictionaries trained on canonical graph text | `bench/medium-baseline.json` | `make maint-medium-sweep` |
| The pinned admission publication, whose label anchors and digests are compared with a freshly compiled one | `crates/logic-compile/src/tptp/fixtures/canon-publication-v1.json` | hand edit; the test reads it with `include_bytes!` and no producer writes it |
| Test literals that spell a canonical label or a skolem IRI | Rust test sources | hand edit |

The term release authority has no re-bless mode.
`make maint-refresh-term-release-authority` does not re-bless a digest: it appends the
current release to the changed versions of every term whose digest moved, so it
would record a definition change for each term the profile moved. It also refuses
to write while the authored ontology release equals the authority's release and
any term record has moved. A profile change that moves a term definition digest
therefore can enter the authority only at a release boundary and then as a recorded
definition change, and until then the generated term
manifest records each moved term as changed in the current release. Do not use that
target to settle a profile move.

The native reasoner witnesses record complete JSON responses. The reason
witness carries the closure and its GTS artifact. The conjecture witness
records the corroborated and refuted responses and their GTS artifacts.
Skolem IRIs in the closure bind the native contract hash, which includes
the linked PurRDF substrate identity. Refresh both witnesses when bumping
the substrate. `make maint-refresh-reason-witness` writes
`crates/reason-wasm/tests/WITNESS.reason.json` and `WITNESS.conjecture.json`.
`make maint-prepare-wasm-assets` and `make maint-refresh-reason-asset` copy the
reason witness into `crates/docs/assets/reason/`. The native and Node conjecture
parity tests read the conjecture witness directly from `crates/reason-wasm/tests/`.

A stored proof file or a bundle produced under another profile may not verify
against this one. `gmeow prove --check-proof` recomputes the canonical identity of
the OWL view and compares it with the identity the proof records for its input.
`gmeow medium verify` recomputes canonical RDF only for the strata digest of the
snapshot envelope of a self-describing bundle; its frame digests are BLAKE3 over
decoded bytes. A PACK header also embeds a SHA-256 of the canonical N-Quads of its
dataset, so a profile change that alters canonical bytes changes pack bytes; the
pack dictionary keeps the dataset's own blank-node labels, not canonical ones. A
version bump that leaves canonical bytes unchanged moves none of them. The medium
envelope and the coherence certificate record the profile and presentation they were
produced under. The medium envelope reader refuses an envelope whose recorded profile
differs from the one it implements, or that records none, before it compares any
digest; the MCP certificate reader refuses a certificate that records none, and does
not compare the recorded value. Values
held outside this repository that a profile change moves and `make check` cannot
regenerate include the genid IRIs written by `gmeow transpile`, the dev transpile
and OKF import, and so a profile change is also a release-note item.

## 2. The principles

### P1 — One producer, one run

**The rule.** Exactly one invocable target runs the regeneration pipeline:
`make check-sync`. Every other lane that needs artifacts — `install`, `build`,
`commit`, `release`, `full-release`, the Pages job, CI's cold materialization,
and the `sync` node of `CHECK_DAG` — drives *that* target. A second entry point
for the same work is not a convenience; it is a duplicate run.

**The case.** `make regen` was that second entry point (commit `a76168cc6`). It
ran the same pipeline `make check` runs, and because `gmeow-dev sync` takes the
same host-global gate lock as `cargo xtask check`, the documented
`make regen && make check` habit did not regenerate twice in parallel — the
second invocation *blocked on the first*, serialising a developer against
themselves and queueing every other worktree on the machine behind both. Three
code blocks in `AGENTS.md` literally documented the double run. A third
producer call site was found and closed in the same pass: `perf-gate` shelled
to the sync CLI directly, and now routes through `make check-sync` with
`SYNC_TIMINGS_JSON`.

**The rule as implemented.** `make regen` is *poisoned*, not deprecated: the
recipe prints the replacements and exits 1, with no environment marker, no
`MAKELEVEL` escape and no override variable. An entry point that can be
re-entered by setting a variable is the same habit under a new spelling. The
replacement deliberately has no short attractive name — `check-sync` was
already the DAG's task target and CI's step name, and its help says you almost
never want it directly.

**The boundary of the rule.** `make slice-quality-gate` is deliberately *not*
poisoned, and the reason is recorded above the target in the `Makefile` so
nobody "fixes" it later. It runs no pipeline stage and takes no lock; it is a
pure enforcer of rubric binding, coat distinctiveness, the tier ratchet,
per-axis floors, residue ceilings and floor monotonicity, none of which exist
anywhere else. CI never runs `make check`, so its `slice-quality-gate` step is
the only place the ratchet runs on a pull request. Poisoning it would delete
enforcement, not duplication. **Poison a duplicate producer; never poison a
sole enforcer.**

### P2 — The host-global gate lock is a fairness queue, not an obstacle

**The rule.** At most one GMEOW gate runs on the host at a time, across every
user and every worktree. There is deliberately no override.

**Why there is no override.** A gate takes every CPU on the box by design, so
two concurrent gates are slower *in aggregate* than two serialised ones. Worse,
a CPU-starved gate goes red on **timing** rather than on **content**, which
teaches people to re-run reds instead of reading them. On a shared machine the
lock *is* the queue; an escape hatch is simply a way for one worktree to take
the host from everybody else.

**The case (the hatch).** An override env var, `GMEOW_TASK_HOST_LOCK`, existed
and was documented "for CI runners or tests that want a scoped lock instead of
the machine-wide one". CI does not run on the development box, and a CI runner
is single-tenant — it acquires this lock uncontended and needs no hatch. The
override's only live effect was letting one worktree take the host from thirty
colleagues. It was removed in commit `6bb22778d`.

**The case (the tmpfs).** The lock file lived at `/tmp/gmeow-task/…`. Both
`/tmp` and `/var/tmp` are world-writable and sticky, so both keep the lock as
ONE file for the whole host — but `/tmp` is a tmpfs on this platform, and a
tmpfs clear (or a `systemd-tmpfiles` age-out during a multi-hour run) deletes
the file out from under a **live holder**, after which a second gate creates a
fresh inode and both run. That is exactly the interference the lock exists to
prevent, and it was observed happening. It now lives at
`/var/tmp/gmeow-task/host-runner.lock`
(`crates/xtask/src/main.rs::host_lock_path`, kept byte-identical to
`crates/gmeow-dev-cli/src/dev_sync.rs::host_lock_path` so both agree) —
disk-backed, preserved across reboots, and outside every worktree, so neither
the checkout-reset daemon nor `git clean` can remove it.

**Reaping is narrow, and the narrowness is the point.** A leftover file whose
permissions deny `open(O_RDWR)` to everyone but its long-dead creator bricks the
gate host-wide, so `open_lock_file` unlinks a lock whose recorded owner pid is
readable **and** provably dead. A `WouldBlock` with a dead recorded pid is
**not** reaped: the kernel releases a dead process's `flock`, so that state
means a *live* process holds the lock and merely failed to rewrite its owner
record. Unlinking there would run two gates at once. An inode-identity check
after `try_lock` closes the swap window, with a bounded retry that refuses
rather than risk two concurrent gates.

**What is not a hatch.** `GMEOW_TASK_LOCK_ROOT` / `GMEOW_TASK_LOCK_TOKEN` are a
re-entrancy handshake: a `sync` invoked as a descendant of a gate that already
holds the lock, for the same canonical root and carrying the token its parent
set, skips re-locking. It cannot be used to start a second gate.
`cargo xtask check --explain`, `xtask list` and `xtask receipt create` take no
lock at all — a dry run that does no work has no business holding the machine's
one gate slot.

### P3 — The pipeline RECORDS; the gate GRADES

**The rule.** A pipeline stage produces and attaches a record. It never decides
whether the repository passes. Grading lives in the gate.

**The case.** `crates/pipeline/src/stages/validate.rs` runs whole-corpus SHACL
and returns `Ok(StageOutput { … })` regardless of what it found — the findings
become `generated/diagnostics/shacl.{json,sarif,html,nq}` and the carrier's
`graph/diagnostics`, and nothing in the stage turns a violation into a
failure. The grading happens in `gmeow-dev validate`
(`crates/gmeow-dev-cli/src/dev_validate.rs`) and `gmeow-dev slice-quality-gate`.

**Why the separation is load-bearing.** It is precisely what makes P4 — "read
the record instead of recomputing it" — legitimate rather than a producer
marking its own homework. If a stage graded, then a gate reading the stage's
record would be reading a verdict the producer chose. Because the stage only
records, the gate that reads it still applies every floor, ceiling and ratchet
itself. Keep the separation when adding stages: a stage that can fail the build
on *content* (as opposed to failing because it could not produce its output) has
taken the gate's job.

**The producer's own verdict is a gate task.** A pass can write every output without
drift and still be refused by its diagnostic ledger. `make check` separates the two
answers. Its `sync` task runs `make check-sync SYNC_VERDICT=defer` and passes when the
tree is materialized: it fails when a stage cannot produce its output or an artifact
drifts. Its `sync-verdict` task (`make sync-verdict`) passes only when the clean
synchronization manifest stands for the authored inputs on disk, and only a clean pass
writes that manifest. A refused pass therefore fails the gate through `sync-verdict`,
writes no manifest and no run record, and is run again by the next invocation, while
every task that reads `generated/` still runs and grades its own part of the tree. The
producer honours `SYNC_VERDICT=defer` only for the `generated` scope and only when the
owner record of the host gate lock names a gate runner of this worktree that is an
ancestor of the producer process; anywhere else the selection fails the target. The
runner selects it only under the `generated` scope, so a wider scope keeps the enforcing
verdict and never reaches its documentation seal on a refused tree. Every
synchronization that runs the pipeline withdraws the manifest of its selection first, so
a standing manifest is always of the last run of that selection. A refused tree is never accepted,
exported or signed.

**The recorded reads are graded in `logic:`.** The pipeline records what every stage body
read of every producer's product on the stage's receipt, outside the action key, and
publishes the run's receipts as RDF 1.2
(`.cache/gmeow-sync/pipeline-run-record-<scope>-v1.ttl`, written by the clean run that makes
the synchronization manifest). `gmeow-dev pipeline-run-grade` (`make pipeline-run-grade`, a
`make check` task after `sync-verdict`) grades that record with
`gmeow:UnreadDataflowEdgeConstraint` and `gmeow:DeadStageProductConstraint`, authored as
`logic:Constraint`s in `slices/core/pipeline/module.ttl` and run by the native engine over the
authored pipeline description and the record. It reads files and runs no pipeline pass. A
receipt whose reads were never recorded (a cache entry written before reads were recorded) is
stated as not recorded and is not graded. The Rust lane-level check in `crates/pipeline/src/reads.rs`
remains the enforcing check of every run; the two agree on every edge-level case, and the
seeded cases in `crates/pipeline/src/run_record.tests.rs` hold them to it.

### P4 — Do not recompute what the producer already recorded — but prove freshness first

**The rule.** A whole-corpus computation runs once per gate. A gate that needs
its result reads the record. A gate that reads a record **must refuse a stale or
unstamped one**, and refusing must be a hard failure — never a skip, never a
silent pass.

**The case.** Three whole-corpus computations ran twice per gate (commit
`1055d73c6`):

- the slice-quality sweep scored all 84 slices at the DAG root and all 84 again
  in the gate;
- `DocsModel::discover` costs about 12 s and was built three to four times per
  gate;
- merged SHACL ran a second full pass over the same authored corpus.

Each removal needed a prerequisite, and each prerequisite was a real defect
rather than a mere gap.

**Prerequisite 1 — the record was lossy.** The axis IRI, which is the key the
per-axis floor gate is indexed by, was never recorded: it appeared 2720 times in
the artifact, every one of them inside prose. `gmeow:qualityDimension` cannot
stand in — sixteen axes map to twelve dimensions — so `gmeow:assessmentAxis` was
authored as a first-class predicate in
`slices/core/slice-quality-rubric/module.ttl`, with a structural cell asserting
it is not aliased to the dimension. Scores were written through `{:.6}` while
the gate compares against a floor at `f64::EPSILON` tolerance — a rounding error
nine orders of magnitude larger than the comparator's — so a score below a floor
by less than 5e-7 rounded up and turned FAIL into PASS. Demonstrated on live
data: `axisGmn1Coverage` at 0.9999995 against a floor of 1.0 now fails and
previously passed. `crates/slice-quality/src/report.rs` now separates
`fmt_score` (display prose only, still `{:.6}`) from `exact_score` (the shortest
round-tripping `f64` lexical). See P9.

**Prerequisite 2 — the cache key was incomplete.** A content-addressed
cross-process cache for the docs model already existed and only the test lane
used it, because its key missed two workspace path dependencies on the model
path — including `crates/ns`, which supplies the vocabulary deciding which
predicates `discover` reads. Rather than name the two, `cache_key` in
`crates/docs/src/fixture.rs` now folds `gmeow-docs`' full transitive path-dep
closure, and `live_manifest_closure_is_closed_and_reaches_the_model` re-derives
that closure from the live manifests and asserts it is transitively closed, so a
new path dependency reds instead of silently reopening the hole. A
`gmeow:cqQueryFile` resolving outside the hashed roots became an error rather
than an unhashed input. `doc-lint` went from 1m17s cold to 1.96s warm, output
byte-identical.

The cache has since been split along the crate boundary so that every model
consumer can reach it: the model envelope, the shared cache key, the shared
payload digest and the shared atomic writer live in
`crates/docs-model/src/fixture.rs`, and only the rendered-site / mdBook envelopes
remain in `crates/docs/src/fixture.rs`. The key is unchanged — its derived
implementation closure is still rooted at `crates/docs`, because the renderer's
bytes must move the key its site and book caches hang off, and `crates/docs`
depends on `crates/docs-model` so the model's own closure is a subset. The split
is what lets `gmeow-slice-quality`'s `DocMaturity` axis read the cache: an edge
from that crate to `gmeow-docs` would close a first-party cycle, because
`gmeow-docs` dev-depends on `gmeow-mcp` and `gmeow-mcp` depends on
`gmeow-slice-quality`, and the layering scan counts dev-dependencies.

The full fixture producer binds the model, every selected language render,
and the book action into the same SHA-256-selected manifest as pipeline and bundle
fixtures. Documentation consumers authenticate those exact contexts, receipts and
payloads through the shared bounded selector reader. They never hash the current
checkout to discover a replacement action. The producer still derives its key from
all current inputs and implementation dependencies, so a full gate admits current
corpus data; a separately built test or debugger consumes the producer-selected
identity. A missing selector field, changed receipt, wrong language or corrupt blob
fails without reconstruction. Render contexts carry the model producer identity,
so parallel rendering and later consumers do not repeatedly walk the input closure.

**Prerequisite 3 — the record could not prove it was current.** The naive claim
that the second merged-SHACL pass was a bit-for-bit repeat was wrong twice over.
`make validate` has no `sync` prerequisite, so its record can be arbitrarily
old; and its Phase 8 reads `generated/shapes` off disk while the stage
structurally never does, which made Phase 8 the only check that catches
`generated/shapes` drift. So the drift detection was preserved rather than lost:
the stage stamps a `shaclInputDigest` over the authored sources **and** the
effective union members
(`crates/pipeline/src/stages/validate.rs::shacl_input_digest`), and the gate
recomputes that digest from disk — deliberately reading `generated/shapes` to do
it — and hard-fails on absence, mismatch, or a record it cannot parse. A missing
record is never a skip. The two shape unions are now identical by construction
rather than by accident: the raw-text concatenation is deleted and both sides
use `load_shapes`. `make validate` now runs in about 2 s.

**The freshness rule, generalised.** `make slice-quality-gate` has no `sync`
prerequisite either, so the quality corpus carries a `gmeow:versionFingerprint`
over the same scored-source authority the pipeline's own cache key uses, and
`crates/slice-quality/src/read.rs::verify_fresh` recomputes it and refuses a
stale or unstamped record. The same module hard-fails on a grade set that does
not match the rubric, a tier off the ladder, or a missing roll-up — completeness
as well as freshness, because a truncated record must never be mistaken for a
passing one.

The grounding module's CLIF, CGIF and XCL round-trip observations also belong
to the compile producer. It borrows the catalog's native document, shares one
standalone compilation and canonical reference, and records each dialect's
parse and complete-IR comparison. The corpus test authenticates that exact
compile action and grades all three observations; it never embeds or recompiles
the source module. Synthetic codec tests continue to exercise local behavior.

The producer also records the grounding vocabulary's native type inventories and
preset facets from that retained document. One authenticated consumer grades all
thirteen named Rust/vocabulary alignment contracts, retaining every enum,
ordering and procedural-permission assertion. It reads one observation instead
of repeatedly opening the module or extracting Turtle declarations as text.
Malformed members and facet values are recorded as failures, never discarded.

The same boundary applies to standalone shape-migration checks. The compile
producer prepares each selected native module once, retains its diagnostics,
typed derived shapes and emitted SHACL, and records the selected counterexample
findings with their source-shape identities. Corpus tests authenticate those
outputs; synthetic input validation consumes the emitted shapes without
rederiving them. The affine example likewise has a complete typed producer
output, so fidelity checks consume its program and projection while cache and
carrier unit tests use fixed synthetic expectations.

Authored formula and projection examples follow the same rule. The producer
records each selected formula's diagnostics, selection count, actual native
rule shape and syntactic preservation. Those observations are diagnostic
products; they cannot admit execution or certify optimization rewrites. The
projection-case goldens consume seven already-produced terminal outputs per
case. RDF outputs retain their native datasets until terminal serialization,
without a Turtle serialization and reparse between compiler and observer.

The native conformance cases are explicit producer actions. Each action binds the
case's execution inputs, exact implementation/profile, and the selected shipped
rule library when used. Goldens are authenticated by the enclosing stage but do
not invalidate case execution: expectation edits reuse the existing observation.
Each completed result is published immediately into the bounded action store;
the stage also carries every selected result so child eviction cannot strand a
consumer. One authenticated test grades all selected results against the curated
goldens and reports every mismatch. Benchmark, oracle, divergence, and decided
lane ownership stays explicit. Tests cannot compile these authored cases or
load a rule library from an ambient checkout.

Operational failures propagate the live `Diag`, preserving its source chain and
context. At an observation's serialization boundary, a rejected operation becomes
a `RecordedDiag`: the lowered root and its complete causal closure, including grade,
standpoint, source coordinates, provenance and advice. It is diagnostic data, never
an executable proof or a reconstructed live error. Independent observation actions
cache completed observations, including explicit semantic refusals inside them;
initialization failures publish no action and are never retried automatically.
Source analyses likewise share successful immutable values without cloning or
flattening a live failure to cross a cache boundary.

Generic consistency cases and dedicated native-fragment verifiers share one
per-input native action. Its observation retains world counts, inconsistency
witnesses, unsatisfiable classes, construct coverage, gaps and identified boundary
findings. An execution failure has no semantic verdict; a timeout or panic must
never be converted into `incomplete`. The required producer includes the full
decided corpus and the named divergence witnesses. The registry observation reads
the same parsed grounding document as other source consumers.

Diagnostic rule evaluation follows the same producer boundary. Meta-rule fixtures,
the complete grade matrix and projected report cases reuse one admitted grounding
compilation with the separately admitted category wiring. Independent action keys
bind both source identities and the selected fixture; cache hits do not recompile
rules or prepare queries. Consumers preserve the exact root, cluster, trace, glut,
gate and report-enrichment assertions. These observations are diagnostic evidence,
never certificates authorizing a correspondence rewrite.

The exhaustive full-divergence and 152-case class-diagnostic sweeps use an explicit `conformance-heavy` fixture
scope. Run `make produce-conformance-heavy-test-fixtures` after producing the
required fixture selector, then `make conformance-heavy` (or the wider
`make maint-rust-heavy`). The producer extends that
selector with the exact exhaustive action receipt; the runner authenticates it
read-only and never launches production. Each native result is independently
cached, and the aggregate embeds every result. Divergence consistency runs serially
to avoid multiplying the native engine's live memory footprint; independent class
diagnostics use the producer's bounded worker pool. Missing, stale or corrupt
evidence fails closed. Ordinary required fixture production does not select this
breadth work.

Independent DL and numeric oracle checks, TPTP decisions, native proofs and their
terminal TSTP round trips are also producer observations. Input/setup failures
remain separate from semantic refusals. The DL oracle retains its exact
`reason_all` operation; the numeric oracle retains public procedural dispatch,
including its budget, preservation and completion-frontier evidence. TPTP parses
each selected source once for its independent DL and Horn operations. DL lowering
streams assertions into a validated world-scoped native dataset, which the
consistency engine borrows directly. RDF text is emitted only at an external
corpus-writing boundary. Serialized proof observations retain the exported steps
and their identities but cannot construct a checked proof or certify a rewrite.

The source catalog shares bounded standalone document compilations across the
compile-logic round trip, prepared operator rules, diagnostic programs, Common
Logic checks, and conformance rule-library consumer. Every consumer selects the
grounding module by its one canonical source IRI; an alias would create a second
lowering and is forbidden. Conformance starts that shared lowering concurrently
with the independent native-observation set, then all later consumers borrow the
same immutable result. A case's compiler and shape derivation use one native parse,
and its backward queries share one loaded world and one lazy native fact snapshot.
These are execution reuse boundaries; no cumulative carrier snapshot is serialized
for them.

Source assertions follow the same boundary. The optimized producer records native
verification laws, original vocabulary inventories, example results and lint
diagnostics. Tests authenticate compact selected artifacts against the exact
parent stage receipt, including its product, producer and artifact digests. They
never reconstruct an original document from those observations or use a miss to
invoke a source compiler. Original document roles remain separate from the
asserted base; comparing an imported vocabulary or worked example does not admit
its statements into that base.

Browser GMN consumers embed the producer-built native codebook. The build verifies
the selected native-codebook receipt and exact codebook bytes before compiling either
wrapper. Static and browser CI download the required prefix producer artifact and
authenticate its exact selector before that admission. Only producers restore
cache candidates; a missing consumer artifact cannot trigger production. The two independent cold
generations and their byte-agreement check remain required.

The reasoning archive carries prepared verification laws together with the
matching reasoning report. Bundle readers authenticate the archive and select a
bounded member through the shared GTS profile reader. This removes implicit
source compilation from verification. Callers that already hold a retained GTS
graph reuse it; the graph-preserving event import currently requires a separate
archive read because its envelope exposes blob identities without their bodies.
That extra read must not be replaced by an importer that loses segment-local
blank-node scope.

### P5 — A dependency edge must name the read that forces it

**The rule.** A `make check` task depends on `sync` **if and only if** it reads
a `generated/` artifact, and every such edge carries a comment naming the exact
read. A task that reads only authored sources starts in wave 0, concurrently
with the producer. `sync-verdict` itself depends on `sync` for the manifest under
`.cache/gmeow-sync/manifests/`. Any other task depends on `sync-verdict` **if and only
if** it requires a record that only a clean pass writes; a read of the `generated/` tree
is an edge to `sync`, never to `sync-verdict`. `compliance-report` waits for every task. The doctrine is stated in the module documentation of
`crates/xtask/src/main.rs` and enforced by its `ROOT` / `AFTER_SYNC` /
`AFTER_SYNC_VERDICT` constants and their tests.

**The case (edges that bought nothing).** Every task depended on `sync` whether
or not it read `generated/` (commit `6bb22778d`). Three gate tasks were verified
to read authored sources only and now start in wave 0 alongside `sync` itself:
`check-lint` (pre-commit hygiene over the git-tracked tree, and `/generated/` is
gitignored in full, so no hook can see a generated artifact), `crate-check`
(scans `crates/`, `slices/`, `dsl/`) and `i18n-lint` (walks slices' `.po` files
and authored Turtle). A serial hop was removed in the same pass:
`coherence-gate-teeth` waited behind `reason-verify` for output it never
consumed. The honest result is stated rather than oversold — twelve of the
nineteen remaining tasks genuinely do read `generated/`, so this buys wave-0
concurrency without taking `sync` off the critical path.

**The case (a justification that was not true).** `slice-quality-gate`'s edge
was justified by `generated/governance/slice-quality-axis-floors.tsv`. That path
is only echoed as a human pointer inside a per-axis floor violation message and
is never read — the gate projects its floors from the ontology-resident rubric.
The real forcing read was found and recorded (commit `e6fcf7948`), and all ten
`AFTER_SYNC` justifications were re-checked against the code; the other nine were
accurate. **A justification that names a path appearing only in an error string
is a false claim about the build, and P11 applies to it.**

**Corollary.** Splitting a node that declares itself serial is part of the same
rule. The explicit fixture producer depends on `sync`. `rust-build` depends on the
fixture producer, because its `verify-wasm-codebook` prerequisite reads the selector
manifest that only the producer publishes; without that edge the build fails in every
tree that holds no manifest from an earlier run. nextest waits for both.
Clippy and doctests remain independent siblings, while carrier/coherence proofs
run inside the one nextest inventory. `rust-gate` survives as an aggregate alias
because `AGENTS.md` references it, but the gate no longer runs it, so nothing
executes twice.

**One whole-corpus task at a time.** `test-fixtures`, `nextest`, `medium-gate` and
`reason-verify` each hold a decoded copy of the whole corpus or bundle. Together their
peaks can exceed what the host has free, and its memory guard then ends the gate before
they report. The runner starts at most one of them at a time (`WHOLE_CORPUS` in
`crates/xtask/src/main.rs`). This is an order of execution and not an edge: when one
fails, the others still run and still give their own verdicts.

The fixture handoff is a selector, not a second traversal. The producer records
the exact action context and receipt for every test-consumed persistent leaf in
`.cache/gmeow-sync/test-fixture-manifest-v2.json`. The test runner pins that
file's SHA-256, and each loader opens the selected action directly. This matters
when a persistent leaf depends on a deliberately nonpersistent carrier stage:
trying to rediscover the leaf key from currently persistent dependency receipts
would either miss or pressure the runner to execute the DAG again. The recorded
context removes that work while preserving fail-closed receipt and blob checks.

Compiler corpus checks follow the same boundary. The optimized compile stage
records standalone module shapes, counterexample findings, Common Logic fidelity,
and selected projection bytes; the conformance stage records abductive ownership.
Retained native source documents preserve each standalone scope. Source catalog
commitments and explicit counterexample inputs authenticate the action. Tests
compare the authenticated records and existing goldens; they never compile a
repository module or regenerate its projection. Synthetic compiler inputs remain
ordinary unit tests.

The source-purity seal scans ignored worktree paths too and treats scanner failures
as failures. Alongside named producer calls, it follows authored source paths through
supported local bindings and helpers into construction calls. Its lexical analysis
is bounded: macro expansion, cross-file dispatch, and dynamic calls still need review.
Its inert regression fixtures exercise ignored sources, indirect flows, and missing
scanner tools without executing any represented producer.

Successful synchronization in update mode records its complete fixture dependency
closure in `.cache/gmeow-sync/stage-fixture-candidate-v2.json`. This reusable
receipt candidate is separate from the finalized selector: ordinary pipeline runs
cannot overwrite the selected bundle-import, docs or source-artifact actions, or invalidate a
selector digest already handed to a runner. The explicit pre-test producer
revalidates the candidate against the current DAG, inputs, and cached products,
then retains the selection in memory until every selected phase and any requested
telemetry have succeeded. It encodes the complete stage, source-artifact, bundle
and documentation selection once and publishes it through one final atomic replacement. A failed
phase leaves the previous runner selector intact; there is no interim stage-only
publication during the all-fixtures operation. The independent producer publishes
its intentional prefix at its own successful boundary, and the bound producer
extends that prefix only after its selected work succeeds. A missing
candidate causes explicit production; the finalized selector is never a candidate
fallback. Tests cannot build anything. Read-only synchronization records neither
file, and the two independent cold CI generations retain separate producer runs
and identities.

For development over synthetic inputs, `make nextest-synthetic
NEXTEST_FILTER='package(gmeow-logic) & test(obligations::)'` uses the same
producer-independent Cargo graph as `rust-prebuild`. The filter is mandatory
and an empty selection fails. This operation supplies no corpus credentials
and removes inherited selector credentials: selecting a corpus consumer fails
in its authenticated loader, without discovering or producing a replacement.
It does not produce a gate receipt or replace `make nextest` or any part of
`make check`; the required gate still runs its complete inventory against the
authenticated producer-selected corpus.

Artifact consumers borrow packed RDF, blob and typed-handle payloads from that
authenticated product buffer. The manifest has one binary schema for owned writes
and borrowed reads. A single-artifact request validates the complete artifact
inventory and copies only the requested bytes; corruption in an unselected artifact
still fails the read. The full product blob is read and authenticated, so this removes
payload copies and native reconstruction without claiming to remove that I/O.

The producer also exports selected compact source observations and stage artifacts
as bounded actions. The LinkML conformance case reads the authenticated
`stage-export-schemas` output `generated/schemas/gmeow.linkml.yaml`.
Each export binds its original stage action, receipt, product, implementation,
artifact digest and byte count. The runner verifies those origins against the
selected parent receipts before starting tests. Consumers open the exported action
read-only using the exact selector identity; they do not hydrate a carrier or
extract a missing observation. These source selections join the same final atomic
selector publication, and a failed phase cannot replace earlier bindings.

The selector also records the producer-profile bundle-import receipt and every
bundle-derived corpus-artifact action. Consumers compiled under the test profile
load those selected producer actions; they do not derive a false miss from their
own profile identity, and they never repair a miss by importing the corpus.
Documentation uses the same selector for the model, every language render, and
the book. Its consumers use the selected producer identity and exact receipts;
they never recalculate action keys from the consumer checkout. A shared bounded
reader authenticates the supplied selector digest before any domain reads its
fields. Missing credentials fail even when the requested product is cached.

Each bundle-derived artifact additionally binds the authenticated producer recipe,
covering its extraction code independently of the narrower dataset-import identity.
The producer authenticates each artifact before invoking its extraction callback;
a valid hit requires neither a bundle view nor dataset hydration. On misses, the
producer shares its native dataset, decoded archive bodies and shape selections.
The dataset from a cold import is retained for that work instead of being discarded
and restored immediately. Corrupt receipts or referenced bytes remain terminal.

Native MCP bundle contracts share one required process and one maintainer process.
The conversion, distribution, glyph-legend, segment-routing and explorer-witness
modules register their named contracts with the same runner as the tool suite.
Each contract constructs its own server configuration while the selected immutable
snapshot, imported dataset and view indexes are shared. Feature gates remain part
of registration, every panic is reported by contract name, and explicit ignored
or expected-panic tests retain libtest semantics. The explorer witness compares
an independent direct renderer with the public query route over that one dataset.

Corpus production uses the dedicated `pipeline` Cargo profile: O3, full LTO,
one codegen unit, no incremental compilation or debug information, and workspace
debug assertions and overflow checks enabled. Dependency runtime checks retain
their existing policy. Native C/C++ runtime dependencies use O3 too.
`make producer-build` resolves and checks Cargo's actual runtime units and flags,
then stages the executable with a receipt binding its recipe and SHA-256.
The recipe includes the compiler, CPU features, dependency closure, and embedded
authored inputs. Its full digest is embedded in the executable. Artifact build
identities bind the resolved compilation policy and their own implementation
closure, so unrelated CLI edits do not invalidate their products. A stale recipe
rebuilds; malformed receipts or substituted bytes fail.

Local Make producer commands establish this executable before invoking it. CI
transfers the same executable and receipt to its producer jobs. Each production
entry checks its embedded identity, executable bytes, and source freshness.
`cli-build` retains this producer when building the consumer. Test/debug binaries
stay separate, and fixture verification never invokes the builder.

Grounding GMN judgments also belong to the producer. Each selected module or
example has an independent action keyed by its source and the selected language
dictionary. Modules reuse the native source catalog; examples remain separate
documents outside its assertion scope. One codec round trip supplies whole-model
equality, canonical claim partitions and re-encoding evidence. Reconciliation
and corpus tests read those observations. The scheduler retains only explicitly
selected report bytes for post-run readers and releases the source carriers;
missing selected stages or reports fail closed. Execution telemetry belongs to
the observation stage, while reconciliation timings identify report grading.
These source-specific observations never authorize unrestricted rewrites.

The source catalog owns one native language context shared by GMN observations,
projection and training-corpus production. Dictionary membership is resolved once
and reused by the glyph compiler; the resulting dictionary, codebook identity,
operator label index and ring lattice stay in memory until their declared
consumers finish. The mapping and training stages declare this catalog dependency
in both the Rust and RDF DAGs. Selected dictionary tests consume recorded alias,
version-window, claim-inversion, sigil and scope judgments, without recompiling the
dictionary. The independent confusable-glyph audit computes skeletons from raw
producer-selected source coordinates, separately from registry validation. Record
and slot policy tests use a tiny synthetic dictionary; their expected authored
aliases remain checked against the producer's selected dictionary.

Native refutation corpus execution also belongs to the producer. The complete
isolated case-split sweep covers both W3C full corpora; only explicitly selected
cases also request full consistency reasoning. Two fixed witness cases retain
independent repeated kernel certificates for determinism. Each operation has its
own action identity and reuses completed observations independently. Sibling
misses share one lazy native parse of their exact source, which is released when
that source task finishes; warm hits need no dataset hydration. Compact exports
bind every observation to its parent receipt. Tests compare the complete source
inventory, published verdicts, witness bytes and named capability boundaries
without parsing or executing the corpus. None of these bounded observations
authorizes an unrestricted optimization rewrite.

### P6 — Local gate versus CI-only `heavy`

**The rule that decides it.** A task stays on `make check` if it fails **fast**
and **deterministically** on *this branch's own changes*. It moves to
`make heavy` if any of these hold:

1. it is a soak or repeat-for-confidence loop;
2. its runtime is set by corpus breadth rather than by the edit under test;
3. it SKIPs locally — critical-path occupancy with no local signal.

**The case.** Three lanes moved first (commit `6bb22778d`). `bench-soak` is a
repeat-for-confidence window (criterion 1). `acceptance` globs every external
coverage fixture and round-trips each (criterion 2). `wasm-parity` builds five
crates for `wasm32` in release plus `wasm-bindgen`, `wasm-opt` and four Node
suites, and SKIPs outright when the target or `node` is absent — frequently a
no-op occupying the critical path on a developer's gate (criterion 3), while
hard-failing in CI so the parity criterion is never silently unverified on the
gating path.

`medium-consumer-surface` joined them later, and it is the sharpest illustration
of criterion 2 *within one axis*. The former `medium_identity_gate` emitted the
whole carrier under a second medium from inside a test; it was removed because a
test may never rebuild the corpus. Its useful contract is now split between the
read-only `medium_bundle` audit of the ONE producer-authenticated deliverable and
the GMEOW registry, strategy-dispatch, and authored medium-plan checks. Generic
codec round trips, block boundaries, dictionary mismatch and training determinism
belong to PurRDF's own suite; GMEOW does not repeat that corpus. The two
breadth-heavy consumer suites — `medium_cli` and `medium_gate` — remain in the
CI-only `medium-consumer-surface` lane. No test launches another producer, and
bounded codec examples never authorize unrestricted correspondence rewrites.

The ownership boundary also applies to OntoUML: a format or output check already
owned by PurRDF must not be duplicated here. GMEOW retains checks for its own
importer and lowering, selected worlds, correspondence semantics, provenance,
loss evidence and native discipline judgments.

`console-smoke` joined them after the 41-case browser/package sweep repeatedly
dominated the local critical path: it boots the assembled deployment, executes the
whole read surface, perturbs deployment trees, exercises offline installation, and
packs and installs the real npm artifact. That is breadth by construction (criterion
2), not a focused verdict about the current edit. The focused DOM-free `console-test`
still runs on `make check` against the shipped wasm and synchronized bundle; the full
browser sweep is its own parallel heavy-matrix branch of the hosted workflow. That branch
does not run hosted until the `fixture-prefix` chain is hosted (see "Hosted CI jobs").

`conformance-heavy` owns the complete OWL-Full divergence and class-diagnostic
inventories. The ordinary producer retains the complete positive five-case class
proof frontier plus the two source-admission cases; the 147 negative breadth
controls run in their own heavy matrix branch of the hosted workflow, once the
`fixture-prefix` chain is hosted. A pipeline edit therefore
cannot turn the local synchronization critical path into a 152-case reasoner sweep,
while the exhaustive soundness contract remains required and read-only at test time.

**The refusal.** `make heavy` requires `CI=true` **and** a CI-vendor marker
(`GITHUB_ACTIONS`, `GITLAB_CI`, or `BUILDKITE_BUILD_ID`), so a developer who
happens to have exported `CI` cannot trip it by accident. There is no override
flag: to run one of these deliberately, invoke it by name.

**Moving a task must keep its hosted branch wired in, and that is verified.**
`the_heavy_lane_is_wired_into_ci_and_the_aggregate` in
`crates/gmeow-dev-cli/tests/make_gate_contract.rs` checks these things mechanically:
the `Makefile`'s `HEAVY_TASKS` is exactly the contract's set; the `heavy` recipe
hard-fails when `CI` is unset or false and actually runs every member; `ci.yml`
expands the `CI_HEAVY_MATRIX_TASKS` members as matrix branches, and no single-line
`run: make` step invokes `make heavy` or any of those members; the standalone medium job names
`medium-consumer-surface`; and the aggregate quality gate's `needs:` list includes the
`heavy` job. Whether a hosted branch runs is a separate fact, stated in "Hosted CI jobs".
A scheduling decision that silently dropped a branch from the workflow would red
this test.

### P7 — A test that reds on machine load is a broken test, not a flaky one

**The rule.** A test whose verdict depends on how busy the machine is teaches
people to re-run reds instead of reading them — the very failure the host lock
(P2) exists to prevent. Whole-corpus proofs get the backstop their peers have.

**The case.** The full gate ran 18 of 19 tasks green and `nextest` failed on
exactly one test, by **timeout** rather than by content (commit `bab6aa35c`).
The OBI planned-process bridge proof (`gmeow-pipeline`, binary
`obi_planned_process_projection`) drives both producer legs — the typed
correspondence frontend and the SSSOM lowering — over the real corpus and
measures about 118 s uncontended. `.config/nextest.toml`'s default group is
`slow-timeout = 60s, terminate-after = 2`, i.e. a 120 s kill, so it passed at
118 s on a quiet box and timed out under load **in the same run** where sibling
whole-corpus proofs ran 300 to 585 s and passed — because those carry the 300 s
backstop and this one never got one. It now carries the same override. Verified
in isolation: 98.7 s, passes.

**The honest distinction.** This is a *misconfiguration* fix: the assertions are
untouched and only the time the test is allowed changes, and the test was
already proven to pass on content. Re-thresholding a budget to make a genuine
content failure stop reporting is not this, and is never permitted. Before
extending a budget, prove the test passes uncontended; if it does not, the
budget is not the problem.

### P8 — A gate that cannot fail is worse than none

**The rule.** From the caller's side, a gate that ran and found nothing is
indistinguishable from a gate that could not find anything. Prove teeth by
**breaking the input and watching it red**, through the production entry point —
not by calling the checking function directly.

**The case (an empty marker set).** `enactment_gate_markers` returned
`Ok(Vec::new())` from both arms, and `compiled_rules()` was
`OnceLock::get_or_init(Vec::new)` — the gate compiled zero laws (commit
`af50775f2`). The observed-not-derived guard, which enforces the enactment
kernel's hardest safety law (the engine may describe, validate and certify
external-effect records but never **derive** one), ran `reject_banned_heads`
over that provably-empty vector: had the shipped reasoner derived a
`logic:EffectAttempt` or a `logic:ExternalEffectReceipt`, `verify()` would have
returned a clean report (commit `903572138`). Five `#[cfg(test)]` unit tests
called the guard function directly and stayed green throughout, which is exactly
how a guard with no input ships.

**How the teeth were proved.** `verify()` now runs `reject_banned_heads` over
`derived_rows` — the derived, non-EDB edges of the reasoned closure
(`crates/logic/src/verify.rs`) — so an asserted effect record written down by a
dispatching organ still reaches the kernel as a legitimate observation.
`crates/logic/tests/enactment_observed_not_derived.rs` drives the production
`verify()` entry point and never `reject_banned_heads` directly; the banned head
is not injected into a private row-set, it is **derived** by the shipped EL
type-propagation rule from ordinary asserted RDFS, which is the shape a real
regression would take. Both red cases were confirmed against the pre-fix wiring.
Controls pin the guard's narrowness so it cannot pass by refusing everything —
the old prefix-based subject test condemned `logic:ActionableFrontier` and
`logic:FrontierEntry`, which the kernel exists to derive.

**Residue is load-bearing, not decorative.** The lowering into violation rules
is a total function into rules ⊕ flagged residue, and `reject_unenforced_laws`
hard-fails when a constraint that carries a `gmeow:enforcesFailureClass` fails to
lower — such a law is then enforced by nothing. The census is pinned by a test:
45 authored `logic:Constraint`s, 25 lower into 56 rules, 20 decline (every one
for `no-enforces-failure-class`), and all 23 enactment-kernel laws are in the 25.

**The case (an allowlist with no premise).** `example_sweep`'s `NON_CONFORMANT`
allowlist excluded 100% of an issue's worked examples — all eight — on the
stated premise that they are "conformant in the merged bundle (`make validate`
passes)". That premise was false: `make validate` does not validate examples at
all, because the pipeline's authored-file set is the root ontology plus
`slices/**/module.ttl` plus `imports/`, and `examples/` is absent. Those entries
asserted something no gate had ever checked. Each example is now validated
unioned with its module's TBox, and the allowlist fell from 117 to 35 entries —
81 of the 82 removed were already passing (commit `023fbee8a`). The union did
not disable the check it was accused of dodging, and that too was proven by
breaking the input: corrupting a value still raises `sh:class`, and removing a
required property still raises `sh:MinCount`.

### P9 — A record must round-trip losslessly before anything reads it

**The rule.** Before a gate is allowed to read a projected record instead of
recomputing, every field it will read must be recoverable **exactly**, and a
test must pin the round trip.

**The case.** See P4, prerequisite 1: scores were projected through `{:.6}` and
read back against an `f64::EPSILON` comparator, so a floor breach smaller than
5e-7 silently flipped FAIL to PASS. The lexical form is now the shortest
round-tripping `f64` rendering — plain decimal, never scientific notation, so it
is a legal `xsd:decimal`, with `0.0` rendering `0` and `1.0` rendering `1`
exactly. `crate::report::tests::recorded_grades_round_trip_exactly` pins it, and
the reader in `crates/slice-quality/src/read.rs` states losslessness,
completeness and freshness as three enforced properties rather than three
assumptions. Rounding for **prose** is still correct and still uses `{:.6}`;
what is forbidden is a rounded value on the machine-read path.

### P10 — Ratchets move DOWN only

**The rule.** A ratchet baseline records debt. Blessing a risen baseline is
raising the gate to match the debt, which converts a burn-down ledger into a
record of surrender. Pay the coverage; do not re-bless upward. An increase is
legitimate only when an explicit forensic correction removes previously credited
invalid evidence, and then it is inspected and recorded, never concealed.

**Where the ratchets live.** The documentation coverage ratchet is the insta
snapshot in
`crates/docs/tests/lint_regression.rs::coverage_ratchet_baseline_is_recorded`
(per-code `docs/missing-*` warning counts). The slice-quality ratchets are the
tier ratchet, the per-axis committed floors, the residue ceilings, and the
monotonicity checks diffed against the `origin/main` merge base
(`gate::tier_floor_monotonicity`, `gate::axis_floor_monotonicity`,
`gate::projection_ceiling_monotonicity`).

**The case.** The full gate ran 18 of 19 tasks green and `nextest` failed on
snapshots because **one** newly minted term — `gmeow:assessmentAxis`, introduced
by the de-duplication work in P4 — carried no documentation coat, so seven
coverage axes each wanted to rise by exactly one (commit `a48aa53ab`). The
baseline was not blessed upward. The coverage was paid, and every axis ended at
or below its committed value: four back to baseline and three *lower*, because
the new artifacts also reached neighbouring terms.

**Corollary.** Any minted term needs its full documentation coat — label,
definition, scope note, example, `howToUse`, translations, fixtures, competency
roster — or it raises the ratchet. Budget the coat with the term, not after it.

### P11 — Claims in help text, comments and rationales are gates too

**The rule.** A sentence that asserts a gate enforces something is a claim about
the build. If it is false, it is a defect of the same kind as a broken assertion,
because a reader stops looking. Fix the claim or fix the code; never leave the
claim.

**The case (a live enforcement claim naming a dead target).** Four gates in
`governance/constitution.ttl` asserted their enforcement via
`meta:makeTarget "regen"` — and `meta:makeTarget` is itself defined as a target
that "must exist in the Makefile, be reachable from a gate-aggregate lane". Those
claims would have kept passing `constitution-check` while pointing at a target
that now refuses. All four were migrated to `check-sync` and re-verified in
commit `a76168cc6`.

**The case (a rationale justified by deleted vocabulary).** About 37 grounding
correspondences carried alignment confidences whose justifications had been
preserved verbatim through an earlier re-key, so they argued from terms deleted
in commit `820383b89`: `logic:Plan` to `pplan:Plan` at 0.85 was defended by
"GMEOW Procedure is broader"; `logic:Enactment` to `pplan:Activity` by "GMEOW
Execution is the event that enacts a Procedure". A reader could not check any of
those judgments. Commit `311ca56fe` re-argued each from the live `logic:` term's
own definition, changing no predicate and no confidence, and recording residual
divergence as a structured `lossyDrop` rather than quietly downgrading a
predicate the soundness snapshot pins.

**The case (a conformance claim the harness could not falsify).** A conformance
cell asserted "exactly one finding, from this law" while the branch's own passing
test proved the same report carried two. The claim could not fail, because the
harness only checked that the expected finding was **present**.
`gmeow:expectedSoleFinding` (`crates/slicetest/src/dsl.rs`,
`crates/slicetest/src/exec.rs`) makes exhaustiveness checkable, per source shape
rather than per result row — several rows of one law are one law speaking; a
second shape is a second law. It bit during rollout and caught a new fixture
tripping a second slice's law.

**The second cut (a check that could not fail on most of its adopters).** The
first cut made the pinned `gmeow:expectedSourceShape` OPTIONAL, and let an
unpinned cell fall back to "no OTHER shape raised a finding carrying the expected
code". On a generic component that reading asserts almost nothing:
`shacl.MinCountConstraintComponent` and `shacl.SPARQLConstraintComponent` are each
raised by dozens of shapes, so every violating shape answered "yes, I am one of
them" and the intruder set came back empty. 151 of the 175 declaring cells were
unpinned, and the branch's own mutation test only exercised the PINNED path, so
nothing measured the fallback. Measuring it found 30 declaring cells that were
tripping two or three distinct laws and passing anyway. The pin is therefore
REQUIRED: soleness is a claim about WHICH law is the only one, an unnamed law
cannot carry it, and a declared claim whose strength silently depends on an absent
sibling property is the degradation the no-optionality rule forbids. An unpinned
`gmeow:expectedSoleFinding` is now a hard cell-configuration failure in `exec.rs`
and a violation of `shapes/test-dsl-shapes.ttl`, and
`an_unpinned_sole_finding_claim_is_a_hard_failure` reds against the old fallback.

**What the honest count is.** 238 cells across nine slices made the prose claim
"and NO other finding". Every violates cell in those slices now pins its law by
IRI (258 pins, up from 42). 145 cells declare and ENFORCE soleness — 92 in
`math:`, 36 in `logic:`, 10 in `lang:`, 7 in `semantic-topology`; the 30
declarations that were measured false are withdrawn. Of the 238 prose claims, 93
were measured false and that prose is deleted, replaced by an enumeration of what
the report actually carries. The causes are structural, not
sloppy fixtures, and worth naming because each is a separate piece of debt:
a partially migrated slice shipping a residual hand-authored `shapes.ttl`
alongside the derived projection of the same axioms (`concepts:`, `learning:`,
`diagnostics:`, `model-serving:`, much of `lang:`); one rule authored BOTH as an
EL-safe OWL restriction and as a `logic:Constraint` (19 `math:` cells); a class
shape and its superclass's shape both reporting one missing member; and a
cross-slice typing gap — an ordinary slice's conformance run loads only its own
module, so a `logic:preservationKind` value typed in the `logic:` module is
invisible and its qualified restriction reds (all 29 `core/preference` cells, on
two ABox individuals in `preference/module.ttl` that no fixture touches, and 4 in
`semantic-topology`). Each of those becomes sole-declarable when its cause is
retired; the rationales say so per cell.

**The open case, stated rather than hidden.** `make validate`'s help still reads
"Validate syntax, term annotations, SHACL, and DSL SHACL", but
`crates/gmeow-dev-cli/src/dev_validate.rs` never populates
`mapping_shapes_ttl` / `statement_shapes_ttl` / `test_dsl_shapes_ttl`, so phases
11-13 in `crates/validate/src/validate_all.rs` return `Ok(None)` and the DSL
SHACL pass does not run under that target. This is a filed, tracked gap and is
listed here as the live instance of the rule, not as a fixed one. Do not repeat
the help text's claim in new documentation.

### P12 — Prefer a generated lowering to a core rewrite

**The rule.** When a reasoner cannot see something, first ask whether one edge
can be **lowered** into the shape it already reads. A lowering keeps the
canonical form authoritative (Principle 17 — canon → views, exactly as SSSOM,
EDOAL and FnO do), leaves the codec, the fact-surface shape, the join keys and
provenance minting untouched, and states what it does not preserve. A core
rewrite does none of that and cannot be reviewed edge by edge.

**The case.** RDF 1.2 statement metadata was outside the reasoner: three shipped
examples carried attributions the rule set was never run over. The reasoner
already saw the reifier node and its ordinary annotations; the one thing it
could not see was the **object** of `rdf:reifies`, because that object is a
triple term and the fact surface carries IRIs, blank nodes and literals. Rather
than change `term_codec`, the EDB shape or the join keys, that single edge is
decomposed into three ordinary joinable edges —
`logic:reifiedStatementSubject` / `…Predicate` / `…Object` — in
`crates/logic-compile/src/statement_lowering.rs`. The authored dataset is never
mutated; no triple term is ever encoded, because it is decomposed before the
codec sees one (commit `8aca67364`).

**It is not decorative.** A rule now derives that a recommendation is CONTESTED
when two co-equal vantages take opposing stances on the same statement — a rule
whose two halves shared **no variable** before the lowering, so it could not even
have been written — and it fires on the shipped example through the CLI.

**A lowering applies wherever its edges are read.** A `logic:Constraint` whose
formula joins an attribution to the statement it is about is enforced through
its derived SHACL, and that SHACL reads the same three edges. When only the
reasoning world was lowered, every validation view lacked them: a correctly
attributed RDF 1.2 ranking drew a false violation, and a ranker holding both
directions drew none. The lowering therefore lives in the compiler crate, below
both the reasoner and the wasm-clean validator, and `validation_view` is the one
constructor through which these SHACL validations build their data view:
`gmeow validate` and its LSP and MCP twins, the dev authoring gate,
`stage-validate` and the pipeline's fixture validation, the slice conformance
cells and the slice-brief exemplar gate. A new validation of authored or user
data goes through it too. The view is validation input only; it never reaches
the user's data, a bundle or a fanned-out artifact.

**The boundary is narrow and true.** `logic:rdf12-nested-triple-term` names
exactly two residues: a statement whose own subject or object is itself a triple
term (nothing is emitted for it, and it is returned in
`StatementLowering::nested` so the residue is named rather than flattened into a
malformed IRI), and the statement's identity **as a term** — a rule may join on
the components and may not quantify over the statement itself. The boundary is
mirrored in `gmeow_logic::reason::refute::retained_boundaries`. The CLI warning
raises only on that residue instead of on the whole surface, and a validation
report names each unlowered statement as a
`validate.nested-triple-term-not-lowered` warning (a slice conformance cell
refuses to claim conformance over one), because a constraint over the components
cannot match it and its silence is not conformance. **A lowering
whose `logic:expressivenessBoundary` is broader than its actual residue is a
false claim (P11); one with no boundary record at all is worse.**

## 3. Checklist — adding a `make check` task

1. **Does it belong on `check` at all?** Apply P6. Soak loop, breadth-set
   runtime, or SKIPs locally → `make heavy`, plus a `make_gate_contract.rs`
   entry proving its hosted branch is wired into the heavy aggregate.
2. **Name the read.** If it depends on `sync`, put it in `AFTER_SYNC` with a
   comment naming the **exact** `generated/` path and the function that reads it.
   If it reads only authored sources, it is `ROOT` and starts in wave 0. Verify
   by reading the code, not the existing comment (P5).
3. **Does it recompute a whole-corpus result the pipeline already produced?** If
   so, read the record — but only after proving losslessness (P9), key
   completeness, and freshness with a stamp the gate recomputes and hard-fails
   on (P4). No stamp means no reading.
4. **Prove it can fail.** Break its input and watch it red, through the target a
   developer actually runs (P8). A green suite that only calls the checking
   function directly proves nothing.
5. **Budget it honestly.** If it is a whole-corpus proof, give it the same
   `.config/nextest.toml` backstop its peers have, and record the uncontended
   measurement in the override comment (P7).
6. **Do not add a second producer.** If it needs artifacts, depend on `sync`;
   never shell to `gmeow-dev sync` or add a new materializing target (P1).
7. **Check every claim you write.** Help text, the `AFTER_SYNC` comment, and any
   `meta:makeTarget` in `governance/constitution.ttl` must name targets that
   exist and behaviour that happens (P11).

## 4. Checklist — adding a pipeline stage

1. **Read [`docs/PIPELINE_SPINE.md`](./PIPELINE_SPINE.md) first.** The stage
   contract (§3), the single terminal (§4), the superset law (§5) and the fanout
   (§6) are canonical and are not restated here.
2. **Record; do not grade.** Attach your product to the carrier and return `Ok`.
   Failing the build on content is the gate's job (P3).
3. **Stamp what a gate will read.** If any gate will consume your record instead
   of recomputing, emit a freshness witness over the exact input authority — a
   digest over the files you consumed (`shaclInputDigest`) or a fingerprint over
   the scored source set (`gmeow:versionFingerprint`) — and make the projection
   lossless for every field a reader needs (P4, P9).
4. **Declare the edge in two places, and declare what it reads.** A stage's
   dependency lives in `Stage::consumes()` and in `gmeow:dataflowConsumes` in
   `slices/core/pipeline/module.ttl`; `bind` refuses a stage whose implementation
   and description disagree. The slice also holds one `gmeow:BuildDataFlow`
   individual per dependency edge, and each must declare what the consumer reads
   of the producer's product (`gmeow:flowReadsLane`, `gmeow:flowReadsHandle`,
   `gmeow:flowReadsBlobRep` or `gmeow:flowReadsArtifact`; `gmeow:laneIdentity`
   when it reads nothing). A run refuses an edge that declares no read, and fails
   a stage whose recorded reads differ from its declaration. Those declarations
   also decide what is kept alive for the consumer, so an edge written without
   them does not run. `gmeow-dev pipeline-reads --out <file>` writes the
   declarations a tree's stage bodies need, except that an internal `pipeline/`
   artifact a stage reaches only through the whole artifact lane is not
   discovered (the whole-lane accessors return only committed artifacts and the
   internal ones the edge already names) and must be named by hand. Reads are compared only for a stage
   that executes: a stage served from the stage cache is not compared, so a
   changed declaration is not checked until a cache miss runs the stage.
5. **Prefer a lowering to a core change.** If the blocker is that a downstream
   engine cannot see one edge, lower that edge and record a narrow
   `logic:expressivenessBoundary` naming only what is genuinely not preserved
   (P12).
6. **Transform once.** The razor (spine §3.2) and P4 are the same rule seen from
   the two ends: compute a closure, projection or rendering a single time and let
   consumers read the attached result.

## 5. Grounding

| This doctrine | Canon |
| --- | --- |
| One producer; a second entry point is a duplicate run | Principle 4 (one canonical source) applied to the build's invocation |
| The pipeline records; the gate grades | [`docs/PIPELINE_SPINE.md`](./PIPELINE_SPINE.md) §3 (stage contract) |
| Transform once; read the record, do not recompute | [`docs/PIPELINE_SPINE.md`](./PIPELINE_SPINE.md) §3.2 (the razor) |
| A stale or unstamped record is a hard failure, never a skip | Low/no-optionality, hard-fail stance |
| A gate that cannot fail is worse than none | Principle 7 (verified by construction) |
| Ratchets move down only | The standing burn-down discipline; `CONSTITUTION.md` |
| A lowering, with an honest boundary, over a core rewrite | Principle 17 (canon → generated views) |
| False claims in help text and rationales are defects | Principle 1 (every claim checkable) |
