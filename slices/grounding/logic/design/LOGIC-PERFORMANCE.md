<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Logic — Performance Doctrine

[Grounding](../../README.md) · [Logic](../docs.md) · [Math runtime](../../math/design/MATHEMATICS-RUNTIME.md) · [Language runtime](../../lang/design/LANG-RUNTIME.md)

> The **performance** member of the
> [GMEOW Logic document set](LOGIC.md#the-document-set). It defines how the native physical
> engine of [LOGIC-RUNTIME.md](LOGIC-RUNTIME.md) is made fast — the deterministic-performance
> contract, the data-shape and join doctrines, demand transformation, the incremental algebra,
> the chase-termination ladder, deterministic parallelism, provenance cost bounds, the
> grounding-layer computability seam, the Rust mechanical-sympathy standard, and the measurement
> regime. The semantics being accelerated are fixed by
> [LOGIC-SEMANTICS.md](LOGIC-SEMANTICS.md); nothing in this document may weaken them. The
> Rust-level engineering rules it specializes are in
> [`docs/RUST-OPTIMIZATION.md`](../../../../docs/RUST-OPTIMIZATION.md).

## The thesis

A change to query execution must preserve the declared semantics, deterministic
ordering, budget accounting and evidence. Evaluate an optimization against a
named workload, baseline and measurement. For repeated queries, distinguish
the initial build from reuse and invalidation. For a single run, distinguish
work avoided from elapsed time saved.

## Deterministic-performance doctrine

Determinism is not a tax on performance; it is a design input that selects *which* fast designs
are admissible.

- Determinism comes from **sorted emission at commit points** and **dense first-seen interned
  identifiers** — never from hasher choice, container iteration order, or scheduling accident.
  Hash-based structures are permitted anywhere on lookup paths precisely because no artifact,
  diagnostic, golden, or budget observation may depend on their order.
- The per-round sorted commit of the semi-naive loop is the **only reproducible counting point**:
  budgets are charged per committed derivation in committed order, and every optimization must
  preserve that observation point exactly. An optimization that makes budget charging
  order-dependent is wrong even if its fact set is identical.
- A performance-only change produces **byte-identical output**. A change that alters bytes is by
  definition a semantic change: it re-mints the engine's contract identity, invalidates
  downstream caches, and must update goldens and parity expectations explicitly (see
  [LOGIC-RUNTIME.md § Graph versioning and staleness](LOGIC-RUNTIME.md)).
- Derivation identity remains content-addressed and interner-independent: numeric runtime IDs
  never enter a derivation hash. Every representation change below preserves that seam.

## Data-shape doctrine

The engine's data plane is **dense, interned, columnar, and sorted**; strings exist only at the
ingestion, diagnostic, and serialization edges.

- **Every entity class the engine touches carries a typed dense ID**: terms, predicates, rules,
  rows, strata, worlds. Predicate names, rule IRIs, and other string-shaped keys are interned
  once at plan construction; the hot loops compare and hash machine words only. Niche-optimized
  non-zero representations keep optional IDs pointer-free, and phantom-typed newtypes make
  cross-class ID confusion unrepresentable.
- **Interning keys on structural value at the edge**, and structural identity — not display
  surface — is the dedup key. Rendering a term to text is a serialization concern; the interner
  is not a stringifier.
- **Facts live in flat columns, not per-fact heap allocations.** Argument tuples are offsets
  into shared arenas whose lifetimes follow the fixpoint's phase structure: allocate within a
  round, sort-commit, reset. Rows store IDs, never cloned term values; the postings that index
  them store dense row indexes.
- **Relations are maintained as sorted immutable batches with amortized merging** (the
  shared-arrangement discipline): a mutable tail absorbs the current round, and consolidation
  merges batches geometrically. Sorted batches make merge joins, galloping search, delta
  extraction, and byte-stable emission all fall out of one representation — and they are the
  common substrate the join and incrementality doctrines below both require.
- **Membership tests on the hot path are dense**: delta membership over row indexes is a bounded
  index test, not a hash probe of a composite key. Because row ids are minted densely in
  FactKey-sorted commit order, a semi-naive round's committed rows are always a contiguous row-id
  span, so the native engine specializes dense delta membership to a single `[lo, hi)` range
  compare — the round batch IS the delta, with no per-round bitset or arena round-trip. (The
  reference reduct engine retains the equivalent dense bitset; the range is its byte-identical
  contiguous-span specialization.)

## Join doctrine

Join execution is **hybrid by measurement, never ideological**.

- Start with a binary indexed plan. Order atoms by estimated selectivity
  and probe sorted batches. The choice is a local planning heuristic.
  Selectivity errors, skew and index construction can change the cost.
- For cyclic subplans, inspect the size of intermediate relations. A triangle
  join can generate many pairs that the final edge rejects. The
  [Leapfrog Triejoin bound, Theorem 4.2](https://arxiv.org/pdf/1210.0481)<!-- cite:logic-performance-leap -->
  includes a logarithmic factor for the stated families of full conjunctive
  queries. [Free Join, Definitions 3.5 and 4.2](https://arxiv.org/pdf/2301.10841)<!-- cite:logic-performance-freejoin -->
  gives a way to combine join strategies and construct trie indexes lazily.
  Neither result decides the fastest engine plan for a given workload.
- Join operators are **kernels over the columnar substrate**, monomorphized per scan mode,
  adornment, and arity, so the inner loops carry no per-tuple interpretive branching.

## Demand doctrine

For the supported fragment the engine propagates demand from the goal,
rewrites rules under the goal's binding pattern and evaluates the resulting
program using the stratified semi-naive fixed point.

- A demand with a more general binding pattern can serve a more specific
  request when the latter selects a subset of the former's answers.
  The [subsumptive tabling analysis](https://www3.cs.stonybrook.edu/~liu/papers/RuleQueryBeat-SIGMOD11.pdf)<!-- cite:logic-performance-magic -->
  compares time and space for particular Datalog methods and derives a
  bottom-up transformation matching the analyzed top-down time complexity.
  A performance comparison here must also measure the cost of irrelevant
  answers, scheme conversion and storage.
- Procedural control (cut and its relatives) is retired. Programs are rewritten
  declaratively at authoring time; the native engine rejects cut and never simulates
  control flow inside a fixpoint.
- Budgets transfer unchanged: the demand-transformed program is charged through the same
  committed-derivation counting point, so a backward query's budget semantics are identical to a
  forward materialization's.
- Query-scoped external relations are **bound-producing physical EDB operators**, not a scratch-
  graph materialization lane. The current SIPS binding, ordered-prefix limit, and total order are
  pushed into the provider at the relation atom's authored position; only returned rows that survive
  the ordinary joins enter the fixpoint. A complete validated batch may be reused within that query,
  but no provider cache or registration escapes into ambient process state. This retains one planner
  and one recursive semantics while avoiding the I/O, allocation, and later filtering of copying a
  candidate universe into RDF first.

## Incrementality doctrine

Conjecture testing, counterfactual construction and reasoning after slice
edits can make small changes to large, otherwise stable worlds.

- The target algebra uses [DBSP Z-sets, §4.1](https://arxiv.org/pdf/2203.16684)<!-- cite:logic-performance-dbsp -->.
  Integer weights allow a negative change to cancel a positive contribution.
  Consolidating signed deltas is a distinct operation from deciding whether a
  recursively supported conclusion still holds. Check the latter against
  evaluation from the updated input.
- Incrementality **rides the sorted-batch substrate**: a delta is just another batch with signed
  weights, consolidated by the same merge machinery. This is why the data-shape doctrine
  precedes it.
- The **contract identity remains the invalidation key**: an incremental result is only valid
  under an unchanged contract hash, rule-set hash, and solver version. Incrementality
  accelerates re-evaluation under a fixed contract; it never blurs cache identity.
- Declare each non-incremental stage. Reusing a ground program does not
  establish that the solver also reuses its conclusions.

The native implementation covers the fixed-contract, finite positive binary-Datalog fragment.
It stores the recursive inner-iteration history, differentiates every rule join by the same
telescoping product law, and settles signed insertions and retractions to the new least fixed
point. Ground IRI-or-literal conjecture candidates use an insert-only governed transaction;
literal objects remain typed opaque facts for the fixed class/property rule program and still
feed the literal-aware DL post-pass. Unbounded positive counterfactual branches fork a cached
base session and apply their functional-slot
`-1/+1` revision. Rule-program-changing conjectures, bounded retractions, and counterfactual
programs carrying NAF, builtins, or rule facts stay on named native fallbacks and appear in the
performance ledger. This boundary is an identity boundary too: the session pins the contract
hash, rendered rule-set hash, and native incremental-solver version.

The non-monotone sibling (`physical/incremental_grounding.rs`) keeps the ground-and-solve
boundary literal. It removes NAF literals to maintain the finite positive candidate universe
with the same recursive signed session, then differentiates every source rule's grounding join
with `new[..p] × delta[p] × old[p+1..]`. Fully-ground rule instances carry checked integer support
weights; only a `0 ↔ positive` crossing changes the active program. The exact solver slice is the
asserted EDB plus those active rules, so asserting a fact already present in the candidate
universe still invalidates the solver. Every head, NAF, and inequality variable must be bound by
a positive body atom; builtins, positive-body-free rules, and blank-node constants hard-fail at
this seam rather than silently falling back.

`IncrementalWellFoundedSession` and `IncrementalStableModelSession` cache the last answer only
when that complete slice is unchanged. A changed slice reruns the existing alternating-fixpoint
or cautious stable-model evaluator from scratch and emits a per-shot
`FlaggedNonIncremental` run row naming that fact. The
[DLV2 multi-shot study](https://www.cambridge.org/core/services/aop-cambridge-core/content/view/S1471068425000067)<!-- cite:logic-performance-dt -->
provides a comparison for retaining grounding state between shots.
The local evidence covers the named caches and reruns.

Loop forks share the immutable rule plan, fact arena, EDB, and cached inner-iteration histories
by reference; a branch installs new roots only when its signed transaction commits. The committed
`relational-core-mini/incremental-transitive-closure` cost lane prepares that base outside the
measurement boundary, then proves insert and retract closure fingerprints against clean native
rebuilds. Its deterministic observation is 13 charged incremental derivations versus 91 for the
clean rebuild, with `peak_live_bytes` 130246 versus 231822; these raw counts are projected into
`generated/bench/cost-ledger.md`. Wall-clock is not part of the claim.

The committed `relational-core-mini/incremental-wfs-grounding` lane makes the second boundary
equally falsifiable. It measures a signed ground-program insertion against a clean ground+WFS
rebuild, checks the full result fingerprint, retracts the batch back to the base fingerprint,
and records ground-rule commits, candidate probes, signed join rows, and exact peak-live bytes.
The deterministic observation is 1 active ground-rule commit versus 13 on rebuild, 28 candidate
probes versus 195, and `peak_live_bytes` 238187 versus 239714. The ledger also records
`solver_status = flagged-non-incremental` and `solver_reran = true`; the measured win is grounding
work only. Wall-clock remains advisory.

## Chase doctrine

Existential-rule execution keeps the restricted chase and grows by **certifying broader
termination classes**, never by weakening the refusal discipline.

- The restricted chase is **Datalog-first**. Within a stratum, witness-minting producers
  (existential rules and generative witness families) fire only in a round that follows a
  Datalog-only round with nothing left to add. Every existential trigger is therefore checked
  against the Datalog closure of what already exists, and an obligation that derived facts
  already satisfy is never minted: a restriction answered through an inverse property's back
  edge stops after one witness rather than minting forever. Witness producers read every row
  committed since they last gathered, however many Datalog-only rounds ran in between, so
  semi-naive evaluation loses no trigger. A stratum concludes blocked or complete only after
  its witness producers have had their round. The schedule mints a subset of the witnesses an
  interleaved schedule would, and stays deterministic. It is also the precondition for the
  restricted-chase certificates below, whose blocking arguments assume Datalog-first order.
- **Certificate order in GMEOW.** The implementation combines labels by
  their greatest lower bound. It treats joint and super-weak labels as
  incomparable, and likewise keeps the restricted joint label incomparable
  with super-weak and model-summarizing labels. This conservative combination
  rule does not certify a union of programs. Analyze that union separately.
- **Scope of the mathematical results.** In the
  [acyclicity comparison, §4.1.1](https://arxiv.org/pdf/1406.4110)<!-- cite:logic-performance-chase -->,
  Theorem 19 relates super-weak to model-summarizing acyclicity. The discussion
  and Example 20 show why super-weak acyclicity is strictly more general than
  joint acyclicity for the stated rule class. Check the treatment of equality
  before transferring the result. The local order of labels is not a theorem
  about inclusion of the mathematical classes.
- **Restricted chase.** The [restricted joint acyclicity analysis, §3](https://www.ijcai.org/proceedings/2017/0128.pdf)<!-- cite:logic-performance-rja -->
  uses blocking conditions specific to that procedure. GMEOW tests whether
  Datalog closure already satisfies a candidate head before introducing a
  witness. The schedule is part of the guarantee.
- **Admission.** The certifier reports the first established class in its
  check order. The model-summarizing check uses Datalog entailment on a
  critical instance. If certification fails, apply the [runtime admission
  rule](LOGIC-RUNTIME.md). Failure to certify termination is distinct from a
  proof of nontermination.
- Witness distinctness for counting existentials is carried **structurally** through the
  lowering — pairwise-inequality guards travel with the rule object, never through a text
  surface that cannot express them.

## Parallelism doctrine

Parallel execution must preserve the deterministic output and accounting contract.

- **World-level parallelism** stays: worlds are independent EDBs; results fold in sorted world
  order and reproduce the sequential bytes.
- **Within a world, parallelism follows the round structure**: within one semi-naive round, rule
  firings over disjoint delta partitions evaluate concurrently into thread-local buffers, and
  the round's single sorted commit merges them; since commit order is sorted rather than
  arrival-ordered, the merge erases scheduling nondeterminism by construction. Keyed sharding of
  the weighted-batch operators extends the same argument to the incremental circuits.
- **Budgeted execution parallelizes at round granularity**: a budget is charged against the
  round's committed, sorted derivation sequence, so the observation "budget exhausted after N
  committed derivations" is identical however many threads produced the round's candidates. A
  budget that would need intra-round arrival order is a design error.
- Parallelism never changes emitted bytes, ledger contents, or budget observations; a parallel
  path that cannot prove that equivalence stays sequential.

## Provenance doctrine

Provenance is bounded-cost and in-band, never an afterthought pass.

- **Record mode** carries a **minimal-proof-height annotation** per derived fact through the
  semi-naive loop — a single small integer per fact, maintained over the bounded
  `(N ∪ {∞}, min, max)` semiring with a checked one-level rule lift, so a firing is annotated
  `1 + max(body heights)` and alternatives select `min`. The selected annotation is carried on
  the native row/oracle provenance seam; asserted leaves carry height zero. A reusable lazy
  explanation index stores only row identity up front and reconstructs a proof by descending the
  selected antecedents of the queried fact. An unrelated malformed proof component is not
  traversed. Querying that component still fails. The
  [Soufflé provenance guide](https://souffle-lang.github.io/provenance)<!-- cite:logic-performance-prov2 -->
  explains the minimal-height recurrence and proof reconstruction.
- Avoid materializing every symbolic proof in a recursive program. Even a
  self-loop admits arbitrarily long derivations of a supported fact.
  Retain the declared annotation algebra and identify which questions it
  answers. A signed count alone cannot identify which source contributed.
  The checked provenance-semiring interface carries both representations.
  The Z carrier additionally exposes additive inverse, and the production incremental circuit
  routes weight sum, product, and retraction through it. Overflow is a hard diagnostic, never
  saturation or wrapping.
- **Caller-supplied score annotations use that same physical seam, not a post-hoc answer join.**
  `dispatch_query_annotated` and `materialize_program_annotated` accept an opaque
  `TupleAnnotationAlgebra`: `multiply` (`⊗`) combines the positive premises of one rule firing and
  `add` (`⊕`) combines alternative firings for the same tuple. The native planned join retains each
  direct contribution beside the combined answer, so a BM25/vector/name-similarity score arrives
  with its one-hop proof lineage; it does not lose the derivation that produced it. Magic demand
  predicates are unit-valued control tuples and are excluded from score products, preventing the
  demand transform from counting a scored prefix twice. This bounded direct-edge carrier is not an
  eagerly expanded provenance polynomial.
- **Provider annotations enter through the same algebra, with their meanings still explicit.** A
  provider descriptor must name the selected algebra identity and the dimension of its opaque
  element. Similarity, rank, distance, persistence, and epistemic confidence remain distinct even
  though all compose through the same checked `⊗`/`⊕` interface. Provider tuple sources remain in
  derivation lineage, and the query receipt records provider, artifact generation, model, request,
  response hash, contribution, and preservation. This is in-band provenance, not a later score join.
- **Algebraic deviations are admitted only by an explicit, structurally checked contract.** An
  exact contract warrants the ordinary semiring laws. A non-semiring algebra must name each
  violated law and the positive query classes for which the caller warrants a complete
  over-approximation; the engine classifies the actual IDB graph as acyclic or recursive and
  refuses an out-of-scope declaration. Annotation recursion must reach a deterministic fixed point
  within the declared round guard or hard-fail. Negation-as-failure and value-inventing existential
  heads currently have no declared score algebra and are typed refusals, never silent score erasure.
- The Record/Skip capability boundary is unchanged: Skip mode commits the identical fact set in
  the identical order under the identical budget, minus the annotations. Provenance remains a
  capability, not a correctness fork.

External-relation optimization claims use **structural evidence**: distinct provider calls, cache
hits, bound calls, delivered rows, and unique admitted rows. A fixture may prove that a bound call
delivers fewer rows than its equivalent all-tuples scratch representation; that is a deterministic
materialization reduction, not a fabricated wall-clock speedup. Timing claims still require the
benchmark/perf-ledger discipline below.

## Grounding-layer computability doctrine

The grounding slices (`math:`, `lang:`) are engine workloads, and their designs already fix the
seams; performance work honors them rather than inventing parallel machinery.

- **One shared content-addressed structured-term arena serves `logic:`, `lang:`, and `math:`.**
  Expression ASTs, lifted source forms, and proof objects are hash-consed term DAGs over the
  engine's arena substrate: alpha-normalized content keys give identical subexpressions one node
  and O(1) structural equality; the binder declaration/occurrence split makes α-equivalence a
  graph isomorphism and substitution capture-avoiding by construction. There is exactly one term
  representation — a lifted script that lowers into `logic:` terms is *already* in engine
  format, with nothing to convert at the reasoning boundary.
- **Heavy computation crosses the solver seam** as budgeted, provenance-bearing observations —
  matrix decompositions, samplers, proof checkers, and symbolic evaluators hand off across the
  solver profile and re-enter as vantage-held results. The classification core never inlines
  open-ended numeric or symbolic computation.
- **Reasoning-adjacent mathematics is a native moded-builtin family**, held to the same
  discipline as the integer builtins: exact rational arithmetic over numerator/denominator
  pairs, dimension-vector equality and homogeneity over the seven-dimensional SI basis, and
  bilinear-form norms and distances for prototype-style geometry. These are mode-constrained
  relations in the sideways-information-passing order, deterministic, budget-governed, and
  oracle-anchored — and their dense rational and vector columns are a sanctioned SIMD surface.
- **Normalization and simplification target the e-graph direction**: equality saturation over
  the same relational fixpoint engine (the Datalog/e-graph unification substrate) is the
  sanctioned route to normal forms and algebraic rewriting, keeping "keep it computable" inside
  the one engine rather than bolting on a symbolic system.
- **Reconstruction has a separate cost.** A
  [correspondence](LOGIC-CORRESPONDENCE.md) claiming source recovery must
  retain the required witness. Account for its storage and verification.
  A validation-only bridge has no such reconstruction guarantee.

## Rust mechanical-sympathy doctrine

The engine core is held to the same advanced-feature standard the carrier already meets; "plain
std Rust" is not a neutral default on a hot path, it is a measured cost.

- **Typed niche IDs** for every entity class (non-zero, phantom-branded); options over them are
  pointer-free.
- **Borrowed-key raw-entry probes** for every dedup and lookup structure — no owned-key clone
  per probe, ever. Fast fixed-seed hashers are permitted on lookup-only structures because
  determinism never derives from them; hash values are never persisted.
- **Phase-scoped arena allocation** matching the fixpoint's round/stratum structure:
  allocate-commit-reset, no per-tuple `malloc` traffic.
- **Const-generic kernels.** Specialize scan mode, adornment and arity.
  Dispatch once per relational operation. Compare total work, including plan
  construction, before attributing a speedup to this choice.
- **Dense bitsets** for round-local membership; **lending-iterator galloping cursors** over
  sorted batches instead of materialized per-stage solution vectors — the carrier's
  zero-allocation borrowed-iterator doctrine extended into the engine.
- **Type-state plan pipeline**: parsed → stratified → planned → executable as distinct types, so
  an unstratified or unplanned program is unrepresentable at the executor boundary.
- **Content-addressed owned plans**: the terminal executable owns its immutable rule IR behind an
  `Arc` and is cached under `(contract_hash, canonical_rule_hash, solver_version)` in a bounded
  LRU. The rule digest length-prefixes every execution-relevant term, atom, guard, builtin, and
  authored ordering; non-stratifiable results are negative-cached as declared gaps. Cache locking
  ends before evaluation, and eviction drops only the cache reference, never an in-flight plan.
  Both native forward materialization and demand-transformed backward evaluation consume this one
  executable type.
- **Flat binding frames**: every rule assigns variables stable authored-first-occurrence slots and
  lowers acyclic positive atoms into a deterministic binding-aware SIPS order, recording the
  guaranteed `Any`/subject/object/both index shape at each step, then selects one of four
  variable/constant operator shapes. Provenance sources are restored to authored body order after
  physical execution. Binary and certified-
  cyclic kernels read those slots directly and copy the interner's cached display surface only when
  first binding a slot; they do not interpret `EvalTerm` or search `(name, value)` pairs per tuple.
  The shared named solution form is reconstructed once after the positive join for builtin, NAF,
  head, and provenance semantics.
- **SIMD only on dense ID or rational/vector columns with a measured win**, per the standing
  optimization rules; layout for autovectorization first, explicit portable SIMD second.
- All of it under the standing order of operations: **data shape, ownership shape, dispatch
  shape first**; compiler-flag churn last, and never at the cost of the build-memory or
  debug-assertion constraints.

## Measurement doctrine

Measure work, memory and elapsed time separately. A fixed set of inputs
can support an exact comparison of derivation counts. Scheduling and host
contention can change elapsed time even when that count stays fixed.

- **Three measurement tiers, each with a fixed gate status.**
  - *Correctness (golden)* — a native verdict compared against the **published golden verdicts**
    of an external corpus is a deterministic set comparison and gates **on-gate**, with no oracle
    process required.
  - *Cost* — compare committed derivations and peak live bytes exactly.
    For total allocation bytes and counts use the separate one-sided bounds
    `fresh_bytes ≤ baseline_bytes × 1.01` and
    `fresh_count ≤ baseline_count + max(ceil(baseline_count × 0.01), 42)`.
    These bounds tolerate changes near the baseline. A verdict is
    deterministic for a given pair of measurements, but repeated allocation
    measurements may differ. A within-band result is `Agree`. Exceeding a
    bound yields a `CorpusOnly` cost-regression finding.
  - *Speed* — wall-clock and peak-RSS are **advisory evidence only, never a gate**: engine-vs-engine
    leaderboard rows over a named, version-pinned corpus.
- **Cost attribution.** Report the work vector keyed by
  `(rule, predicate, stratum)` alongside allocation and peak-live counters.
  A shared allocation can serve several derivations. Avoid inferring
  peak live memory by summing per-rule totals.
- **Plan reuse is measured as repeat evaluation, not a cache microbenchmark.** Every committed
  forward mini-corpus case runs two complete materializations over identical EDB and rules with
  parsing, EDB loading, and certification outside both measured regions. The cold run must report
  one plan build and nonzero planning units; the warm run must report a cache hit, the identical
  immutable executable, zero builds, and zero planning units. Closure digest, committed steps, and
  the full `(rule, predicate, stratum)` vector must match exactly, while allocation count and
  peak-live bytes must both strictly fall. These integer/boolean observations are projected into
  `generated/bench/cost-ledger.md`; wall-clock is absent from the claim.
- **Provenance overhead is measured Record-versus-Skip over the same warm plan.** After the
  cold/warm plan-cache evidence, every forward mini-corpus case performs a separate fair pair:
  one complete bounded-Record evaluation and one complete facts-only Skip evaluation. Both
  projections do the same fact-only hash/count post-work; Record alone reads its two annotation
  scalars.
  The fact-only closure hash and committed-step count must match exactly, Record must carry one
  height annotation per closure fact, and Skip carries zero. Per-mode peak-live bytes and the
  resulting Record overhead are exact drift-gated integers; total allocation-count deltas are
  retained as advisory corroboration under the allocator-noise doctrine. The committed table is
  `generated/bench/cost-ledger.md`; it contains no wall-clock percentage.
- **Report workload scope.** Name the corpus and admitted fragment, the two
  engines or plans, and whether the run includes setup and index construction.
  Agreement on selected cases supports correctness on those cases. A timing
  or work-count comparison needs its own measurements.
- **The reporting spine stays, but its gate is deterministic.** The committed baseline, the
  leaderboard, and the drift gate remain; the committed baseline is now the **integer-valued
  deterministic cost vector**, and the drift gate is a **content-addressed cost-regression finding
  in the divergence ledger** — an equal cost descriptor folds through as a non-blocking `Agree`
  corroboration, a divergent one as a **blocking `CorpusOnly` regression finding** carrying
  content-addressed identity, and the committed cost-ledger projection is additionally enforced by
  the strict-sync drift check; a cost regression is thus a ledger refutation / drift failure.
  Keep elapsed time, estimated cycles and cache figures as advisory evidence.
  A performance comparison names the corpus, versions, sample count and
  conditions on both sides.
- **Gap-zero is a soak-window claim, not a one-shot tally.** The `bench-soak` gate re-runs the
  deterministic native-vs-published agreement check over the committed mini corpora N times
  (window ≥ 2) and hard-fails unless EVERY run is gap-zero (`corpus_only == 0 && dl_gap == 0`) AND
  its divergence-ledger finding-graph blake3 is byte-identical across the whole window — a drifting
  fingerprint over a fixed corpus is itself a divergence finding. The committed
  `generated/bench/soak.md` record projects the invariant per-corpus finding-graph digest and is
  drift-gated by strict `sync`, so "ledger gap-zero over a soak window" is a checkable claim
  rather than a single sample.

An agreement claim is bounded by its measured inputs and window. Report a
timing separately from a comparison of deterministic counts.

## Perf ledger — recorded fragments

- **EL/Galen.** Agreement on small recursive programs establishes no timing
  or completion result at the scale of an entire ontology. Report whether a
  run reached its fixed point and identify any resource cutoff.
- **ChaseBench.** The corpus importer requires license evidence. A missing
  license blocks admission of the selected download. The fixed-arity
  positive-existential fragment also excludes default negation, arithmetic
  or comparison builtins, aggregates and Skolem functions. Locally authored
  scenarios with similar structure exercise the local fragment only.
- **Allocation.** The [measurement rules](#measurement-doctrine) specify a
  tolerance band for totals and exact comparison for peak live bytes. A
  within-band result does not establish identical allocation behavior.
