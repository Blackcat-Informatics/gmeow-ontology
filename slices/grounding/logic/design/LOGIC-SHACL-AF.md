<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Logic — Computation as a Projection: the SHACL-AF map/reduce surface

[Grounding](../../README.md) · [Logic](../docs.md) · [Mathematical projections](../../math/design/MATHEMATICS-PROJECTIONS.md) · [Language projections](../../lang/design/LANG-PROJECTIONS.md)

A supplier reports the amounts of three invoices. A derivation rule can add
their total to a report. A [validation shape](LOGIC-VALIDATION.md) can require
the report to contain one total. Only the first operation computes a value.

GMEOW authors derivation rules in `logic:` and projects supported rules to
`sh:SPARQLRule`. The [SHACL Advanced Features Working Group Note, §§8.4 and 8.6](https://www.w3.org/TR/shacl-af/)<!-- cite:logic-shacl-af-shaclaf -->
defines SPARQL rules and an execution procedure for one iteration, including
when other rules can see inferred triples. It leaves repeated execution to
implementations. A consumer requiring a fixed point must specify the iteration
policy, rule order and termination conditions.

For example, a sum computed before all invoices are visible can differ from
the final sum. Adding the final total does not remove an earlier total from
the graph. Share the graph snapshot and complete the inputs to an aggregate
before comparing the projected result with native evaluation.

## What "map" and "reduce" are in the canon

The canon does not gain a new "map/reduce" construct; it already has the two halves.

- **Map** is a `logic:` **derivation rule**: for every binding of its body it derives
  its head. A least-model evaluation of a rule over a graph *is* a map over the matched
  subgraphs — this is exactly what the native materializer and the Datalog/N3
  projections already do with `program.rules`. No new vocabulary is minted for it.
- **Reduce** is **aggregation**: a derivation whose head is a function (count, sum,
  extremum) of a *group* of body bindings. The relational-core dialect's declared
  shape is `Datalog± + stratified ¬ + aggregation + existentials`
  ([`LOGIC-RUNTIME.md`](LOGIC-RUNTIME.md)); aggregation is a body form, not a separate
  paradigm, and it stays in the canon where a reasoner can evaluate it.

In the [production pipeline](../../../../docs/PIPELINE_SPINE.md), one
stage can prepare a projection of a rule for an external consumer. That
consumer's execution protocol is a separate choice.

## The SHACL-AF projection

For the supported fragment, project a `logic:` derivation rule to a
shape with a SHACL-AF rule. Keep the `sh:sparql` validation condition
separate.

- The rule's matched class (or a `sh:SPARQLTarget` when the trigger is value-keyed)
  becomes the shape's target.
- The rule body + head become an `sh:rule` of kind `sh:SPARQLRule` carrying an
  `sh:construct`: the SPARQL `CONSTRUCT { head } WHERE { body }` lowering of the rule.
  Check its [intermediate representation](LOGIC-IR.md) against the
  permitted body, head, context and binding scope of the target.
- A rule's `logic:distinctBody` guard compares RDF term identity. Its two ordered
  variable arguments lower to `FILTER(!sameTerm(?A, ?B))`, preserving distinctions
  between RDF literals that have equal numeric values but different RDF terms.
- A **reduce** rule requires a grouped binding for the aggregate before the
  `CONSTRUCT` template can use the value. The grouping key and multiplicity
  of input bindings are part of the comparison.

The projection is **not** the inverse of constraint validation and never re-expresses a
`logic:` constraint as a rule: derivation and constraint are kept apart on the SHACL
surface exactly as they are in the canon. The constraint half — the closed-world
data-shape validation the result/frame projections emit as `sh:sparql`, and the
`logic:` **validation shape** node kind it generalizes — is the subject of its peer
document, [`LOGIC-VALIDATION.md`](LOGIC-VALIDATION.md), which projects that node kind to a
SHACL Core surface and a ShEx surface under the same emit-only, ledgered, purity-gated
doctrine this document applies to rules.

### Where the loss is

The SHACL-AF surface is an **execution dialect of a fixed fragment**, so the projection
declares its preservation in the loss ledger
([`LOGIC-CONFORMANCE.md`](LOGIC-CONFORMANCE.md), `target_meta`), never silently:

- A `SoundUnderApproximation` judgment requires every emitted triple to follow
  from the canonical rule under the same bindings, graph visibility and
  aggregation policy. For stratified guards, complete the lower strata first.
- Quantifier structures outside the supported fragment, value invention and
  contextual guards need explicit dispositions. Omitting an entire unsupported
  rule and omitting its restrictive guard have different consequences. The
  latter can add spurious conclusions and invalidate the soundness judgment.
- Record each unsupported case in the loss ledger. A successful export by
  itself establishes neither convergence nor completeness.

The asymmetry is stated, not hidden, in the LOGIC-PATHS sense: the canon authors the
rule; the SHACL-AF surface is **emit-only** today — there is no parse-back from
`sh:SPARQLRule` into a `logic:` rule, because the canon, not SHACL, is the authoring
ground (Principle 4). A reader must not infer a round-trip the doctrine deliberately
does not provide.

## Verified by construction, and the placement rule

The emitted SHACL-AF surface is a generated artifact under `generated/`, regenerated by
the single-pass pipeline and proven drift-free by strict `sync` (Principle 7): the
committed bytes equal the bytes the projector produces, or the build is red. It rides
the in-memory carrier into `gmeow.gts`, so a repo-free consumer reads the computation
surface without re-running the compiler (maximal information flow).

The placement rule is the **Hybrid convention** the foundation already uses: computation
is authored as `logic:` rules; a SHACL-AF computational construct (`sh:rule` /
`sh:SPARQLRule`) that appears anywhere in the authored sources (`slices/`, `dsl/`)
rather than under `generated/` is either a hand-authored second source of truth — which
is forbidden — or it carries a `logic:formalizes` back-reference naming the `logic:`
source it is the projection of. The static seal that enforces this is part of the
computation-projection-purity gate in [`governance/constitution.ttl`](../../../../governance/constitution.ttl).

## A named consumer (P15)

A projection earns its existence by a consumer (Principle 15). The SHACL-AF rule surface
serves a consumer that already runs a SHACL-AF engine — a validation/derivation
toolchain that wants GMEOW's derivations expressed as standard SHACL rules it can
execute in place, rather than adopting the `logic:` runtime. For that consumer the
surface is the point of contact; for GMEOW it remains a projection, peer to the
OWL/Datalog/gUFO projections, never a second source of truth.

## Where this sits

| Concern | Document |
|---|---|
| The projection doctrine these surfaces obey | [`LOGIC.md`](LOGIC.md), [`LOGIC-FOUNDATION.md`](LOGIC-FOUNDATION.md), [`LOGIC-META-SEMANTICS.md`](LOGIC-META-SEMANTICS.md) |
| The typed IR a rule compiles through, and the one rule lowering reused here | [`LOGIC-IR.md`](LOGIC-IR.md) |
| The loss ledger and preservation kinds | [`LOGIC-CONFORMANCE.md`](LOGIC-CONFORMANCE.md) |
| The relational-core dialect (Datalog± + stratified ¬ + aggregation) and the runtime | [`LOGIC-RUNTIME.md`](LOGIC-RUNTIME.md) |
| The query-surface sibling of this computation surface | [`LOGIC-RDFQUERY.md`](LOGIC-RDFQUERY.md) |
| The traversal and alignment projections that obey the same rule | [`LOGIC-PATHS.md`](LOGIC-PATHS.md), [`LOGIC-CORRESPONDENCE.md`](LOGIC-CORRESPONDENCE.md) |

The vocabulary the rules are authored in is in [`../module.ttl`](../module.ttl); the
generated SHACL-AF rule surface is a projection of those rules, written by the pipeline
and proven drift-free by the generated-artifact gate.
