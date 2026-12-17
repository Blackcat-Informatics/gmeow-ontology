<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Logic — References

[Grounding](../../README.md) · [Logic](../docs.md) · [Math sources](../../math/design/MATHEMATICS-REFERENCES.md) · [Language sources](../../lang/design/LANG-REFERENCES.md)

Use this guide to find the authority behind a boundary in the
[logic design](LOGIC.md#the-document-set). A specification defines a target.
A research result applies under its stated hypotheses. A GMEOW mapping or
conformance case supplies the evidence for what this project preserves.

## Relationship to the citation ledger

[Citation records](../../../../docs/CITATIONS.md) connect each page to the
source and locator supporting its claim. A reference to a specification
identifies a view or a comparison. It does not certify a local implementation.

## Standards and specifications (`intentBridgedByReference`)

| Authority | Question to take to it |
|---|---|
| [RDF 1.2 Concepts draft](https://www.w3.org/TR/rdf12-concepts/)<!-- cite:2300f177c42e7c9c --> | When does a triple occur as a term? What does the selected conformance level admit? |
| [OWL 2 Document Overview](https://www.w3.org/TR/owl2-overview/)<!-- cite:41eda32348eb4366 --> and [Profiles](https://www.w3.org/TR/owl2-profiles/)<!-- cite:logic-references-owlprofile --> | Which profile and reasoning task bound the claim? |
| [SHACL Recommendation](https://www.w3.org/TR/shacl/)<!-- cite:8c25f54d7f19bb43 --> | What graph and focus nodes does a constraint check? |
| [SPARQL 1.1 Query](https://www.w3.org/TR/sparql11-query/)<!-- cite:78ca1ac71943cbab --> | Which paths and graph constructions can a view express directly? |
| [SWRL Member Submission](https://www.w3.org/submissions/SWRL/)<!-- cite:e47c2eb308fffcc3 --> and [RIF Overview, Working Group Note](https://www.w3.org/TR/rif-overview/)<!-- cite:8237f92be4c4b4b3 --> | Which rule syntax or interchange dialect is under discussion? |
| [ISO/IEC 24707:2018](https://www.iso.org/standard/66249.html)<!-- cite:a5041cfe0b2f933c --> | Which edition identifies the Common Logic target? See [conformance](LOGIC-CONFORMANCE.md) for local dialect scope. |

## Foundational ontologies (`intentBridgedByReference`; cited as source for UFO⁺)

The [gUFO specification](https://nemo-ufes.github.io/gufo/)<!-- cite:6aee7901c5dda740 -->
documents type distinctions and modeling patterns. The
[OntoUML specification](https://ontouml.readthedocs.io/)<!-- cite:4db6f6e23f263c97 -->
organizes the modeling language by theory, classes and relationships.
The [foundation design](LOGIC-FOUNDATION.md) explains the local commitments
that a translation must preserve or qualify.

### Realized grounding disposition

The survey has a concrete, fail-closed disposition; “listed here” is not an
implicit promise to add a mapping later.

| Family | Realized disposition |
|---|---|
| gUFO, BFO 2020, OBO/RO, SUMO, OWL/RDFS, SHACL Core/AF | Shipped `logic:GroundingCorrespondence` catalogs in `mappings/grounding-bridges.ttl` |
| DUL, IAO, OBI, PATO, YAMATO 2021-08-08, OpenCyc 2012-05-10 | Shipped commitment-shifting, validation-only bridge catalog in `mappings/foundation-bridges.ttl`; target axioms remain by-reference |
| P-Plan, PROV-O, schema.org HowTo/Recipe, OPMW, BPMN, BSPL, WS-CDL, RO-Crate Workflow-Run, Airflow/CWL/WDL/Temporal/Nextflow, openEHR Task Planning | The [process bridge catalog](../mappings/plan-enactment-bridges.ttl) records validation-only correspondences for plans, actions, messages and enactments. Each row states what the external surface omits. |
| OntoUML | Shipped executable, single-binding grounding correspondences in `mappings/projections-ontouml.ttl` |
| Sequence Ontology (`SO_`) and Emotion Ontology (`MFOEM_`) | Citation and domain-lineage only here; neither has a foundation-term identity warrant, so no synthetic `logic:` bridge is asserted |

The [bridge catalog](LOGIC-BRIDGES.md) gives the target releases, identifiers
and preservation policy. Check its named endpoints before using a row.

## Foundational theory (`intentCitesAsDataSource`)

| Design question | Primary result and scope |
|---|---|
| [Revision](LOGIC-SEMANTICS.md) | [Partial meet contraction and revision](https://doi.org/10.2307/2274239)<!-- cite:logic-references-agm --> supplies a model of theory change. A local tie-break or disclosure policy needs its own justification. |
| [Information status](LOGIC-SEMANTICS.md) | [Four-valued logic](https://doi.org/10.1007/978-94-010-1161-7_2)<!-- cite:logic-references-belnap --> separates truth and information orderings. GMEOW records evaluation status separately. |
| [State change](LOGIC-TRANSACTION.md) | [Transaction Logic Programming](https://www3.cs.stonybrook.edu/~kifer/TechReports/transaction-logic.pdf)<!-- cite:logic-references-tl --> distinguishes hypothetical and committed changes. |
| [Rule evaluation](LOGIC-RUNTIME.md) | [Stable model semantics](https://www.cs.utexas.edu/~vl/papers/stable.pdf)<!-- cite:logic-references-stable --> defines a condition on models. An evaluation strategy must state which models it returns. |
| [Termination](LOGIC-PERFORMANCE.md) | [Acyclicity notions for existential rules](https://arxiv.org/pdf/1406.4110)<!-- cite:logic-references-chase --> compares sufficient conditions for the specified chase. |
| [Planning](LOGIC-ENACTMENT.md) | [Complexity results for HTN planning](https://www.cs.umd.edu/~nau/papers/erol1996complexity.pdf)<!-- cite:logic-references-htn --> distinguishes restrictions on methods from restrictions on the whole task network. |
| [Scoring](LOGIC-COGNITION.md) | [Proper scoring rules](https://sites.stat.washington.edu/raftery/Research/PDF/Gneiting2007jasa.pdf)<!-- cite:logic-references-scores --> defines scores for assessing forecasts against outcomes. |
| [Correspondence](LOGIC-CORRESPONDENCE.md) | [Bidirectional tree transformations](https://www.cis.upenn.edu/~bcpierce/papers/lenses-toplas-final.pdf)<!-- cite:logic-references-lens --> supplies the round-trip laws. Check the domain and any extra law separately. |

## Engines and tools (`intentBridgedByReference`)

- [Soufflé](https://souffle-lang.github.io/)<!-- cite:1c46816569c25f62 --> and its [provenance documentation](https://souffle-lang.github.io/provenance)<!-- cite:logic-references-prov2 -->
  give a concrete example of Datalog evaluation and proof explanation.
- [Cwm](https://www.w3.org/2000/10/swap/doc/cwm.html)<!-- cite:835bd8349e5f5d9f --> illustrates forward reasoning over rules expressed in N3.
- [WebAssembly](https://webassembly.org/)<!-- cite:75f555ae726e0ff8 --> identifies a portable execution target.
- [MLIR dialect conversion](https://mlir.llvm.org/docs/DialectConversion/)<!-- cite:logic-references-mlir --> and the
  [LLVM language reference](https://llvm.org/docs/LangRef.html)<!-- cite:logic-references-llvm --> provide comparison points for
  [legalization and annotations](LOGIC-IR.md).

## Design influence (`intentCitesAsDataSource`)

The [Grammar of New Ithkuil](https://ithkuil.net/)<!-- cite:90f490f889fe21d1 -->
motivates the [comparison of grammatical distinctions](LOGIC.md#design-influences-beyond-formal-logics--ithkuil).
The analogy supplies no claim about the usability of a language.

## Bound component identity authorities

- [RDF 1.2 Concepts draft, §§3.3–3.6](https://www.w3.org/TR/rdf12-concepts/)<!-- cite:logic-component-rdf-identity -->
  defines the identities of RDF terms. Preserve blank-node scope and distinguish
  the triple term from a resource that reifies it.
- [SPARQL 1.1, §17.4](https://www.w3.org/TR/sparql11-query/)<!-- cite:logic-component-sparql-identity -->
  supplies `sameTerm`, `DATATYPE` and `COALESCE`. Selecting false on
  a failed component lookup is a policy of the local projection.
- [SPARQL 1.2 Working Draft, §§17.4.6.2–4](https://www.w3.org/TR/sparql12-query/)<!-- cite:logic-component-sparql-triple-components -->
  specifies `SUBJECT`, `PREDICATE` and `OBJECT`. They return an original
  component of a triple term and signal an error for other inputs.

The canonical bound component predicate composes these operations. No external
vocabulary equivalence, unrestricted native FOL execution, datatype coercion or
regex capability follows from these references.
