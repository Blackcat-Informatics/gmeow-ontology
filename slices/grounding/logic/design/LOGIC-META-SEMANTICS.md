<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Logic — Typed Compositional Meta-Semantics

[Grounding](../../README.md) · [Logic](../docs.md) · [Mathematical projections](../../math/design/MATHEMATICS-PROJECTIONS.md) · [Language projections](../../lang/design/LANG-PROJECTIONS.md)

> The organizing move of the reasoning layer: apply GMEOW's own projection doctrine
> *inside* the reasoning framework. This document records the thesis and catalogs the
> orthogonal canonical axes against the simplified surfaces generated from them. It is
> a member of the GMEOW Logic design set (see [`LOGIC.md`](LOGIC.md)); each axis below
> is specified in full by the design-set document named in its row.

## The thesis

The risk to a growing reasoning layer is **not** insufficient expressivity. It is that
independently sophisticated features — stable-model, probabilistic, transactional,
paraconsistent, counterfactual, world-indexed — acquire *incompatible meanings when
combined*, because they are mostly **orthogonal semantic dimensions, not competing
settings on one axis**. Collapsing them onto a single knob (a `semantic_profile`
field, a five-value modality, a four-rung ladder) forces a false choice and hides the
combinations that have no defined meaning.

The move is the projection doctrine turned inward: make the canonical reasoning
representation **orthogonal and explicit**, and **generate** the convenient simplified
surface from it (Principle 17 / Principle 4). The same discipline the ontology applies
to OWL/SHACL/Datalog as lossy projections of `logic:`, applied to profiles, claims,
worlds, results, goals, cognition, and parthood.

Generate each convenience view from its declared axes. Reproducibility
requires that the same source and settings yield the same view. Recovering
the source from that view requires an additional [recovery law](LOGIC-CORRESPONDENCE.md#independent-law-domains-and-evidence).
Reject a requested combination whose semantics are undefined.

## The orthogonal axes ↔ generated surfaces

Each row names a canonical orthogonal representation, the simplified surface generated
from it, and the design-set document that specifies it.

| Axis (canonical form) | Generated lossy surface | Specified in |
|---|---|---|
| `logic:ReasoningContract` — composable facets selected independently | the named presets (`logic:ReasoningPreset`), expanded via `logic:expandsToFacet` | [`LOGIC-CONTRACT.md`](LOGIC-CONTRACT.md) |
| typed `logic:ReasoningResult` — input × evaluation × completeness × preservation × information (Belnap four-valued + two non-results) | a single coarse status / boolean answer | [`LOGIC-SEMANTICS.md`](LOGIC-SEMANTICS.md) |
| claim modality factored into six axes (polarity, modal force, credence, assertoric force, truth-directedness, support status) | the five-value `StandpointModality` (`unequivocal`/`probable`/`conceivable`/`refuted`/`bullshit`), each carrying its `gmeow:decomposesToAxis` bundle | [`LOGIC-FOUNDATION.md`](LOGIC-FOUNDATION.md) |
| separated `Proposition` / `ClaimToken` / `DoxasticState` / `ClaimEvaluation` | the `gmeow:StandpointClaim` (a `gmeow:Observation` relator) as the projected union view | [`LOGIC-SEMANTICS.md`](LOGIC-SEMANTICS.md) |
| typed context algebra — `PossibleWorld`/`EpistemicContext`/`Standpoint`/`Scenario`/`State`/`History-Path`/`ReferenceFrame`/`NarrativeFrame` + typed accessibility | unindexed → `UnspecifiedStandpoint` (the retired unindexed→universal default) | [`LOGIC-SEMANTICS.md`](LOGIC-SEMANTICS.md) |
| typed formalization governance — `FormalizationCandidate` lifecycle, per-category coverage, executable `NonEntailmentObligation` | a global coverage percentage | [`LOGIC-CONFORMANCE.md`](LOGIC-CONFORMANCE.md) |
| full-FOL typed IR — object/meta formulas, constraints, rules, queries, transaction programs, action schemas, validation shapes; explicit equality/UNA/Skolem/stratification | each lowering's preservation judgment (exact / under / over / validation-only / unsupported) | [`LOGIC-IR.md`](LOGIC-IR.md) |
| argumentation layer + epistemic standards — `Argument`/attack-kinds + `knowsThatIn` local factivity, reconciled defeater vocabulary | the flat `defeatedBy` / `hasDefeater` surfaces | [`LOGIC-SEMANTICS.md`](LOGIC-SEMANTICS.md) |
| typed/contextual mereology — overlap/disjointness, `MereologyProfile`-scoped supplementation, contextual `HolonicPosition`, structured `EmergenceAssessment` | the unary `Holon` and generic `properPartOf` | [`LOGIC-SEMANTICS.md`](LOGIC-SEMANTICS.md) |
| structured `GoalExpression` (atomic/conj/disj/achievement/maintenance/avoidance/optimization/conditional/deadline) + reified `GoalEvaluation` + action theory | the binary `satisfiedBy` | [`LOGIC-TELEOLOGY.md`](LOGIC-TELEOLOGY.md) |
| transaction-path execution consuming the action theory; State/History/Path vs Intention/Commitment vs causal account kept linked but never identified | the DAG profile of the canonical process model | [`LOGIC-TRANSACTION.md`](LOGIC-TRANSACTION.md) |
| reified multidimensional `CognitiveAssessment` (eight dimensions) | the four-rung `isAwareOf … hasMastered` ladder; `hasSkill→knowsAbout` as defeasible evidence | [`LOGIC-COGNITION.md`](LOGIC-COGNITION.md) |
| semantics-aware validator — eight-way finding taxonomy incl. *permitted* epistemic conflict; scoped, signed coherence certificate | "self-consistent under its own axioms" as a single bit | [`LOGIC-CONFORMANCE.md`](LOGIC-CONFORMANCE.md) |

## The outward face of the design

The same distinction applies to external views. The following classification
records four relationships with different evidence requirements.

| Relationship | Example | Required evidence |
|---|---|---|
| `isBuiltAtop` | [RDF 1.2 Concepts draft](https://www.w3.org/TR/rdf12-concepts/)<!-- cite:logic-meta-semantics-rdf --> | The [source representation](LOGIC-SEMANTICS.md#rdf-12-triple-terms-precisely) satisfies the selected graph model. |
| `isSupersetOf` | A selected OWL or RDFS fragment, or a named family of gUFO terms | State which expressions are admitted. Check [term coverage](LOGIC-BRIDGES.md#the-gufo-floor-is-measured-over-every-vendored-term) separately from semantic preservation. |
| `downProjectsLossilyTo` | SHACL or ShEx | Specify the [validation graph and constraints](LOGIC-VALIDATION.md) and disclose what the target leaves unchecked. |
| `derivesWith(mappings)` | SSSOM, EDOAL or FnO | Name the [mapping or callable signature](LOGIC-CORRESPONDENCE.md#one-mapping-and-its-views) needed in addition to the axioms. |

A single `subClassOf` edge can survive a conversion unchanged. A standpoint
restricting that edge can still be lost. Check the whole claim and its scope
before reporting `ExactPreservation`. A [bridge view](LOGIC-BRIDGES.md)
also needs an account of changed commitments.

## The doctrine made enforceable

Each axis has a declared domain and interaction rules. The
[compatibility checks](LOGIC-CONTRACT.md#feature-model-completeness--coverage)
range over the facets that participate in those rules. Exhaustive agreement
on that product does not cover an unmodeled facet or prove every evaluator's
behavior.
