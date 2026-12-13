<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Logic — Vision and Doctrine

[Grounding](../../README.md) · [Logic](../docs.md) · [Mathematical expressions](../../math/design/MATHEMATICS-EXPRESSIONS.md) · [Meaning](../../lang/design/LANG-MEANING.md) · [Why three peers?](../../../../docs/POSITIONS/grounding.md)

What can a consumer conclude from a statement? Start with its context, select a
[reasoning contract](LOGIC-CONTRACT.md), then ask what the chosen target preserves.
The [slice guide](../docs.md) maps that design to authored terms and examples.

## The document set

| Document | Genre | Contents |
|---|---|---|
| `LOGIC.md` (this) | manifesto | vision, doctrine, lineage |
| [Foundation](LOGIC-FOUNDATION.md) | charter | identity and dependence, the relationship to gUFO, factored distinctions and the graph boxes |
| [`LOGIC-CONTRACT.md`](LOGIC-CONTRACT.md) | configuration | the reasoning contract — the orthogonal facets a reasoning request selects; named profiles as presets; the compatibility matrix |
| [`LOGIC-IR.md`](LOGIC-IR.md) | intermediate representation | the typed, full first-order IR every source compiles into and every projection out of; the per-lowering preservation judgment; the three IR commitments (legalization, load-bearing annotations, the relational core) |
| [Correspondence calculus](LOGIC-CORRESPONDENCE.md) | alignment | directed laws, witnesses, target views and round trips |
| [Foundation bridges](LOGIC-BRIDGES.md) | catalog | commitments and preservation by vocabulary |
| [Why keep the complement?](correspondence/rationale.md) | rationale | the source information needed to reconstruct an export |
| [Blood pressure](correspondence/usecase_openehr_bloodpressure.md) and [task planning](correspondence/usecase_openehr_taskplan_rchops21.md) | worked examples | openEHR observation, prescription and enactment, with [fixtures](correspondence/fixtures/README.md) |
| [`LOGIC-SEMANTICS.md`](LOGIC-SEMANTICS.md) | formal semantics | the unified core, triple-term/assertion rules, the reasoning result, modality, the typed context algebra, decidability |
| [`LOGIC-TRANSACTION.md`](LOGIC-TRANSACTION.md) | state change | Transaction Logic — path semantics, serial conjunction, updates as supersession, the state-change facet |
| [Paths](LOGIC-PATHS.md) | traversal | named paths, parameter binding and bounded traversal, including SPARQL expansion and loss |
| [`LOGIC-SHACL-AF.md`](LOGIC-SHACL-AF.md) | computation surface | derivation/aggregation (map/reduce) authored as canonical `logic:` rules and **projected** to a SHACL-AF `sh:SPARQLRule` surface — computation added to the canon and emitted, never bolted onto SHACL; the projectable fragment, the declared exit loss, and the placement/purity rule |
| [`LOGIC-VALIDATION.md`](LOGIC-VALIDATION.md) | shape surface | closed-world data-shape validation authored as canonical `logic:` **validation shapes** and **projected** to a SHACL Core surface and a ShEx surface — shapes emitted from the canon, never hand-authored on the surface; the constraint peer of the SHACL-AF derivation surface, the per-target residue, and the shape half of the purity gate |
| [`LOGIC-RDFQUERY.md`](LOGIC-RDFQUERY.md) | query surface | RDFQuery framed as a front-end that parses **into** `logic:` (which already projects out to SPARQL/SHACL/N3/OWL), not a stack bolted onto SPARQL; P15-gated, language not committed, with the named first consumer |
| [`LOGIC-TELEOLOGY.md`](LOGIC-TELEOLOGY.md) | goal/action layer | goals, intentional modes, structured goal expressions, reified goal evaluation, action schemas, goal decomposition and conflict; the intention → plan → action → transaction-path chain |
| [`LOGIC-AGENTIC-MODALITY.md`](LOGIC-AGENTIC-MODALITY.md) | modal composition | the attributed evaluation context, the finite ground modal fragment over typed accessibility, the finite journal temporal operators, and the norm, intention and protocol commitments |
| [`LOGIC-ENACTMENT.md`](LOGIC-ENACTMENT.md) | enactment charter | the prescription → enactment → commitment kernel over `logic:Plan`: versioned prescriptions, journalled enactments, the seven lifecycle axes, the ⊑ₖ knowledge order over external-effect commitment, hierarchical refinement under a declared search fragment |
| [`LOGIC-COGNITION.md`](LOGIC-COGNITION.md) | cognitive assessment | the multidimensional cognitive-assessment construct — factored dimensions of reasoning quality, reliability, calibration, and metacognitive posture; reasoning quality over the inference modes; reliability over the typed reasoning result |
| [`LOGIC-RUNTIME.md`](LOGIC-RUNTIME.md) | runtime | solver architecture, the materialization–resolution seam, graph versioning, generated artifacts, CLI |
| [`LOGIC-SESSION.md`](LOGIC-SESSION.md) | operational façade | the stateful `ReasoningSession`: seven-axis identity, delta anchors, hash-linked journal, content-addressed checkpoints with replay restore |
| [`LOGIC-PERFORMANCE.md`](LOGIC-PERFORMANCE.md) | performance | how the native physical engine is made fast without weakening semantics — the deterministic-performance contract, data-shape/join/demand doctrines, the incremental algebra, the chase-termination ladder, deterministic parallelism, provenance cost bounds, the grounding-layer computability seam, the Rust mechanical-sympathy standard, and the measurement regime |
| [`LOGIC-CONFORMANCE.md`](LOGIC-CONFORMANCE.md) | contract | the conformance corpus and the loss-ledger preservation contract |
| [`LOGIC-META-SEMANTICS.md`](LOGIC-META-SEMANTICS.md) | meta-semantics | the projection doctrine turned inward; the catalog of orthogonal canonical axes against the simplified surfaces generated from them |
| [References](LOGIC-REFERENCES.md) | source guide | specifications, research, tools and the claims each supports |

> **Reading this design set.** The declarative present tense is normative: "X is" means a conforming
> realization implements X, established by the conformance corpus
> ([`LOGIC-CONFORMANCE.md`](LOGIC-CONFORMANCE.md)). It is not a claim that any particular
> implementation already realizes X except as the corpus demonstrates.

## The thesis

A record says that a witness reported a payment. Does the record establish that the
payment took place? In the [RDF 1.2 model](LOGIC-SEMANTICS.md), the payment triple
can occur as a term inside a statement about the report. That use alone does not
assert the payment. The [RDF 1.2 Concepts draft, §§1.5 and 3.6](https://www.w3.org/TR/rdf12-concepts/)<!-- cite:logic-logic-rdf -->
defines this distinction. GMEOW adds a separate decision about which reports count
as evidence for which conclusion under a given standpoint.

This is why the source of a rule lives in `logic:`. A view may carry the payment,
the attribution or both. It must identify any dropped condition. A consumer who
can only inspect reported payments must be able to distinguish that result from a
list of verified payments. [Conformance](LOGIC-CONFORMANCE.md) defines the
evidence required for a preservation claim.

Some procedures can search without a finite bound. A consumer that requires a
terminating answer selects an appropriate fragment and checks its conditions.
[Decidability and termination](LOGIC-SEMANTICS.md#turing-completeness-decidability-and-termination)
separates this guarantee from an execution budget.

A reasoning request is a typed, compositional **reasoning contract** over orthogonal facets —
consequence relation, negation kind, closure assumption, context indexing, state-change mode,
uncertainty handling, and so on. Named profiles are presets: bundles of facet values that the
compiler expands before evaluation, never indivisible alternatives. The contract model is canonical
rather than any small fixed set of profiles, because the orthogonal dimensions compose in
combinations no fixed list can fully anticipate. The full definition of the facets, presets,
and compatibility matrix is in [LOGIC-CONTRACT.md](LOGIC-CONTRACT.md).

This is the same doctrine GMEOW already applies everywhere else:

- author once in the canonical model;
- generate weaker views for legacy or surface consumers;
- make loss explicit and machine-readable;
- gate every generated artifact for drift;
- never let a compatibility format become a second source of truth.

`logic:` applies that doctrine to logic itself, and to the foundational ontology.

## Why This Exists

The same graph supports different questions. An [inference](LOGIC-VALIDATION.md#inference-and-validation)
can establish that some payment recipient exists. A [validation](LOGIC-VALIDATION.md)
can still report that the submitted record omits a recipient. A [transaction](LOGIC-TRANSACTION.md)
can correct the recipient while retaining the earlier report for an authorized audit.
Recording the question, its inputs and its scope lets these results coexist.

## Lineage and Supersession

A comparison is meaningful at the level of a construct and its semantics. Use the
following boundaries when choosing a view.

| Source | What a reviewer checks |
|---|---|
| [OWL 2 Profiles, §§2–5](https://www.w3.org/TR/owl2-profiles/)<!-- cite:logic-logic-owlprofile --> | Which profile admits the expression? Which reasoning problem and complexity measure does the claim concern? |
| [SWRL Member Submission, §2](https://www.w3.org/submissions/SWRL/)<!-- cite:logic-logic-swrl --> | A rule consists of an antecedent and consequent. Identify any additional safety restriction imposed by the evaluator. |
| [N3 Team Submission, Formulae](https://www.w3.org/TeamSubmission/n3/)<!-- cite:logic-logic-n3 --> | A formula can quote a graph with multiple statements and scoped variables. Mapping each triple individually needs a way to retain the grouping and scope. |
| [ISO/IEC 24707:2018](https://www.iso.org/standard/66249.html)<!-- cite:35cf3ae20aad3156 --> | This identifies the Common Logic target family. State which input and output dialects a [conformance case](LOGIC-CONFORMANCE.md) actually exercises. |
| [SHACL rules](LOGIC-SHACL-AF.md) and [validation](LOGIC-VALIDATION.md) | Distinguish producing triples from checking the supplied data graph. |
| [Foundation](LOGIC-FOUNDATION.md) | Separate alignment of stereotype labels from preservation of identity and dependence conditions. |

### Design influences beyond formal logics — Ithkuil

New Ithkuil gives two useful examples of how to separate distinctions.
[Configuration, §3.1](https://ithkuil.net/newithkuil_03_morphology.htm)<!-- cite:logic-logic-ith1 -->
concerns the arrangement or grouping of referents.
[Validation, §6.1.2](https://ithkuil.net/newithkuil_06_more_verbs.htm)<!-- cite:logic-logic-ith3 -->
marks the evidential basis of an assertion and applies to the assertive illocution.
These grammatical categories suggest design questions. They do not establish that
axes in an ontology are independent.

For example, a report can concern a single payment or a series of payments.
Changing what was reported leaves its status as a report intact. A compact notation
may encode those distinctions separately. The [GMN design](../../lang/design/LANG-GMN.md)
specifies the meaning and cost of its own markers.

## OWL, gUFO, and the upper ontologies as projections

RDF 1.2 supplies the graph model. The [view catalog](LOGIC-META-SEMANTICS.md#the-outward-face-of-the-design)
groups targets by purpose. The [foundation design](LOGIC-FOUNDATION.md#foundation-projection-and-discipline)
defines the intended relationship to gUFO. The [foundation bridges](LOGIC-BRIDGES.md)
record distinct commitments for other targets. Sharing a lineage does not prove
that a particular translation is exact.

A [correspondence](LOGIC-CORRESPONDENCE.md#one-mapping-and-its-views) identifies
the source and target, direction, preserved observations and remaining information.
The test for reconstruction compares a source with the result of applying both
legs of the mapping, under the equivalence declared for that source.

## Constitutional Alignment

`logic:` is the project's own doctrine applied to logic and to its foundation. The CONSTITUTION
requires a maximal canonical model, maximal linking, explicit and gated projection, and no
compatibility format promoted above the canonical source. The statement layer already realizes this
for facts; `logic:` realizes it for axioms, rules, and the upper ontology. OWL, Datalog, SHACL,
Prolog, N3, SPARQL, and gUFO take their correct places as documented, reproducible, lossy
projections — never second sources of truth.

## End State

The design requires an explicit reasoning contract, a native evaluation path,
and an account of every exported view. An exact result names its fragment, a
lossy result identifies residue, and a bridge names any changed commitments.
The [runtime](LOGIC-RUNTIME.md) describes execution. The
[slice guide](../docs.md) identifies evidence for realized behavior.

### The goal/action and cognitive-assessment layers

Two further layers complete the design. The **goal-and-action layer**
([LOGIC-TELEOLOGY.md](LOGIC-TELEOLOGY.md)) carries structured goal expressions, reified goal
evaluation, and action schemas, and binds the intention → plan → action → transaction-path chain:
the transaction layer handles the state-change mechanics, and the goal-and-action layer carries the
goal structure that motivates and evaluates those transactions. The **cognitive-assessment layer**
([LOGIC-COGNITION.md](LOGIC-COGNITION.md)) carries a contextual, factored assessment construct —
subject granularity, task, evaluator, evidence, scale, interval, and independent dimensions — in
place of a single ordinal competence score, which cannot represent cognitive competence across
contexts.
