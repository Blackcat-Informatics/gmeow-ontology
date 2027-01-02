<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Testing

GMEOW's doctrine is "one canonical source, everything else a generated or
checked projection". Tests follow the same rule: a slice's behavioural tests
live in its `tests/` directory **as ontology data** in the test-DSL vocabulary
(`dsl/tests/vocabulary.ttl`). The explicit pre-test producer executes the complete
repository sweep as independently cached spec nodes and publishes an exact-input
aggregate receipt over their identities. Warm producers and test runners authenticate
that verdict without reconstructing the merged graph.
This keeps the checks inspectable and projectable like every other GMEOW term while
removing 143 repository-discovering cases and three flagship manifest cases from the nextest inventory.

Generic RDF 1.2 / RDF\* and SPARQL engine compliance is owned by PurRDF's own
test suite. GMEOW tests the ontology and its products: every repository query
test pins an expected result instead of merely proving that an upstream engine
can execute it. The native `logic:` reasoner is the single reasoning
authority; there is no live second reasoner on-gate. Engine-independent
coverage of GMEOW's native reasoning calculus is retained without running a
second engine, via the committed, frozen `dl_oracle_gold` corpus and the
native gap-zero DL⊇EL crosscheck ledger.

This document describes the test-DSL, the native harness, and — in detail — the
**competency-question reasoning model**, which is the one place the harness makes
a deliberate cost/fidelity trade-off.

## The two test layers

| Layer | Lives in | Runs under | Covers |
|---|---|---|---|
| Declarative slice validation | `slices/**/tests/*.ttl` | cache-keyed `gmeow-dev test-fixtures produce` action | structural invariants, competency questions, example conformance |
| Focused Rust tests | `crates/**/tests/*.rs`, inline unit modules | one authenticated nextest archive | synthetic engine laws and read-only product contracts that do not discover or produce the repository corpus |

The repetitive rdflib structural/competency tests now live entirely in the
declarative layer, executed by the native Rust engine at the explicit producer
boundary. Nothing is silently dropped: every structural invariant and competency
question contributes to an authenticated task receipt on every exact-input miss,
while unchanged specs are admitted individually by receipt alone. A change to one
slice therefore does not replay unrelated structural or conformance specs.

Corpus-backed Rust contracts also share process-local immutable state. The native MCP
module registers its named assertions behind one required runner and one maintained
exhaustive runner, so nextest restores the authenticated view once per lane instead of
once per assertion. Each contract still runs under its own name and panic boundary. The
required lane keeps focused synthetic verifier laws; the exhaustive whole-bundle overlay
proof remains in the maintained inventory because its runtime is determined by corpus
breadth, not by the changed code.

## The declarative test-DSL

A `tests/*.ttl` spec file holds instances of three cell types. The producer
discovers the three fixed names, runs every cell for each missing task node, and
binds their receipts into one cacheable all-specs verdict. Competency misses share
one isolated merged-store worker; structural and conformance misses execute in
memory-reclaiming children. No test executable has a discovery or producer entry
point.

### `gmeow:CompetencyQuestion` — `tests/competency.ttl`

A SPARQL ASK/SELECT plus its expected outcome. The query is inline
(`gmeow:cqQuery`) or referenced (`gmeow:cqQueryFile`, **repo-root-relative**).
An ASK pins `gmeow:cqExpectAsk`; a SELECT pins its rows by full enumeration
(`gmeow:cqExpectRow` + `gmeow:cqExactRows true`, the preferred maximal-fidelity
form), by an enumerated **subset** (`gmeow:cqExpectRow` with `cqExactRows`
omitted — a contains-check, for questions whose source asserted only that certain
rows are present), or, as an escape hatch, a coarse `gmeow:cqExpectRowCount`
(`0` pins an expected-empty result). The default input is the repository lane's selected ontology graph.

Add a slice-relative Turtle overlay with `gmeow:cqDataFile`. The producer loads it before
computing the selected closure. To isolate an external corpus, name it with
`gmeow:cqExternalCorpus` and supply exactly one data file. Each `gmeow:cqImportFile` names an
additional required Turtle file relative to the slice. Use distinct files inside the selected
repository. External cells have no implicit ontology, module or transitive import inputs.

A native cell (`gmeow:cqReasoning gmeow:reasoningLogic`) over the repository sources may name its
premise set with `gmeow:cqTheoryTerm`, repeated for each IRI. The premise set is the statements whose
subjects are those IRIs, closed over the blank nodes and triple-term components they reach, with the
reifier and annotation records of those statements. The closure also follows an IRI reached as an object
when that IRI is typed `logic:Formula`, so a named sub-formula of a law stays in the premise set. Other
reached IRIs are not expanded. The
native closure is computed over that set alone. An exact pin (`cqExactRows`, `cqExpectAsk false`,
`cqExpectRowCount`, or a result shape) is then exact over the named premise set, not over the
repository; a gap or unsupported construct inside it refuses the pin. A premise IRI that is the
subject of no statement fails the cell. A cell with no `cqTheoryTerm` reasons over the whole
native-reasoning source set. Its rationale states which of these it claims.

```turtle
ex:membership a gmeow:CompetencyQuestion ;
    gmeow:cqExternalCorpus <urn:example:taxonomy> ;
    gmeow:cqDataFile "tests/fixtures/instances.ttl" ;
    gmeow:cqImportFile "tests/fixtures/taxonomy.ttl" ;
    gmeow:cqReasoning gmeow:reasoningLogic ;
    gmeow:cqQuery "ASK { <urn:kitten> a <urn:Cat> }" ;
    gmeow:cqRationale "The supplied taxonomy entails the kitten's membership." ;
    gmeow:cqExpectAsk true .
```

Turtle contributes to the default logical world. On the external asserted and native lanes,
use a TriG `cqDataFile` to keep named observation worlds separate from the request graph.
The [goal fixture](../slices/grounding/logic/tests/fixtures/goal-request.trig) demonstrates
this selection. Each file has a distinct blank node scope. Native reasoning retains
the asserted graph, inferred rows and terminal goal receipts.

A skipped compiler cell, incomplete closure or unsupported construct prevents a proof of
absence, an exact row set or a count. A positive ASK or subset check may still demonstrate
a witness through joins, unions, paths and local filters. The receipt retains every gap.
Queries with negated existence, aggregation or a computed projection require complete coverage.
Each spec groups cells with the same corpus, data, imports and lane. The producer reuses the
immutable query graph for the group and retains prepared queries in the native engine's
bounded cache. The task receipt binds the selected source and query bytes, and records the
corpus, lane and coverage verdict for each successful question. A missing import fails the
operation. A changed source changes the action identity. Verification only authenticates
the selected verdict.

### `gmeow:StructuralAssertion` — `tests/structural.ttl`

A MUST / MUST-NOT (`gmeow:saPolarity`) triple pattern (`gmeow:saPattern`, a
SPARQL ASK) or SHACL shape (`gmeow:saShape`) over a slice's module graph, or the
module plus its `examples/` (`gmeow:saScope`, default `scopeModuleAndExamples`).
No reasoning — these constrain the asserted shape of the graph.

### `gmeow:ExampleConformance` — `tests/example-conformance.ttl`

Binds an example file (`gmeow:exampleFile`, **slice-relative**) to its expected
validation outcome (`gmeow:expectedOutcome` conforms/violates, with
`gmeow:expectedViolationCode` in the real `shacl.<ConstraintComponentLocalName>`
form). The harness validates the example against the slice module + shapes via
the native SHACL engine (`gmeow_validate`) and compares finding codes. This is
**slice-scoped** — an example that references cross-slice classes is validated in
full by `make validate`, not here. The one data-scope exception is the grounding
kernel: because `logic:`, `lang:`, and `math:` are co-foundational peers, each of
their conformance files sees all three grounding modules while enforcing only the
tested slice's shapes. This exposes peer-owned type witnesses without duplicating
their canonical declarations (Principles 4 and 19).

## Competency-question reasoning (the D+C model)

Competency questions ask what the ontology can answer ("what kinds of agent does
GMEOW model?"). The honest version of that question is what GMEOW **entails**,
not merely what is written down (CONSTITUTION Principle 7/8). But full
materialized reasoning is expensive, so the harness offers a tiered opt-in rather
than paying the maximum cost for every question.

### The lanes

`gmeow:cqReasoning` selects the entailment lane (a `gmeow:ReasoningProfile`);
omitting it means `gmeow:reasoningNone`.

- **`gmeow:reasoningNone` (default) — the asserted merged graph.**
  No materialization. SPARQL property paths (`rdfs:subClassOf*`,
  `rdfs:subPropertyOf*`) still compute transitive closure *at query time*, so a
  "what kinds of X?" question written with a path operator is answered correctly
  with a sub-second graph build. Both of the epistemics exemplars use this lane:
  `agents.rq` uses `rdfs:subClassOf*`, and the 48 contribution roles are directly
  typed, so neither needs materialized entailment.

- **`gmeow:reasoningRdfs` — the merged graph closed under RDFS.**
  Opt in when the answer depends on entailment a property path can't express:
  domain/range typing (`rdfs2`/`rdfs3`), `rdf:type` propagation up the class
  hierarchy (`rdfs9`), and subclass/subproperty/property propagation
  (`rdfs5`/`rdfs7`/`rdfs11`). The native SPARQL engine applies the CONSTRUCT rules to a
  fixed point after projecting the selected canonical axioms to the RDFS view.

- **`gmeow:reasoningLogic`** compiles the selected canonical program and evaluates it against
  the same input. Repository questions use the registered law and rule sources in
  [stores.rs](../crates/slicetest/src/stores.rs). An external question uses its own inputs.
  The producer retains the execution's information state, uncovered constructs and gap codes.
  An incomplete native closure cannot establish a negative ASK or an expected empty result.

### The OWL 2 RL entailment harness (`crates/logic/tests/ontology_entailments.rs`)

Genuine OWL 2 RL entailment tests — property chains, `owl:equivalentClass`
classification, sub-class/sub-property subsumptions, EL consistency — live in a
separate native Rust harness, **not** the slice-test DSL. `scoped_closure(slices,
abox)` parses just the relevant slice `module.ttl` files, injects a tiny test
A-Box, and runs `gmeow_logic::reason::rl_closure` over that small input. Scoping is
load-bearing: the chase is superlinear in fact count, so a one-/few-module closure
runs in ~1–90 s where the full-ontology chase takes minutes. This is the native
twin of the old `gmeow_tools` `_materialize(module, *abox)` pytest pattern (the
reasoning cluster the ~45-min `python` lane was dominated by, now migrated to native Rust).
The harness runs at the natural nextest CPU width via
`cargo nextest run -p gmeow-logic`; the suite has no fixed test-group cap.

### Choose the observation

An asserted-graph ASK establishes whether the selected sources contain a match. Use a
reasoned lane to check derivability. An absent match on a completed closure establishes
non-derivation within that lane alone. It supplies no proof of explicit negation.

## Running the tests

```sh
make check                 # one entry: materialize, produce/cache fixtures, then gate
make verify-test-fixtures  # read-only authentication; never executes a producer
make slicetest             # focused synthetic engine tests after read-only verification
make rust-test             # the authenticated Rust workspace suite
```

The explicit producer automatically discovers the three fixed spec filenames —
`tests/competency.ttl`, `tests/structural.ttl`, and `tests/example-conformance.ttl`
— under any slice, so a new slice's declarative specs change the action key with no
registry edit. Other filenames under `tests/` (e.g. `tests/counter-examples/*.ttl`,
referenced only via `gmeow:exampleFile`) are deliberately not auto-executed.
