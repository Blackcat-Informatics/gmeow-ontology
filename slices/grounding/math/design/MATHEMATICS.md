<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Mathematical identity, structure and interpretation

[Grounding](../../README.md) · [Mathematics](../docs.md) · [Logic](../../logic/docs.md) · [Language](../../lang/docs.md)

A reader sees *two is less than three*. A calculator receives two ordered arguments.
A reasoner receives a proposition. In the [worked comparison](../../lang/examples/shared-inequality.ttl)
the three descriptions meet at the same two numbers and relation. Each step records
what it preserves. Swapping the operands changes the proposition even if the display
uses the same words.

## The document set

| Document | Genre | Contents |
|---|---|---|
| [Expressions](MATHEMATICS-EXPRESSIONS.md) | mathematical core | symbols, typed syntax, binding, theory and verification records |
| [Probability](MATHEMATICS-PROBABILITY.md) | models | spaces, measures, distributions, dependency models and forecast inference |
| [Statistics](MATHEMATICS-STATISTICS.md) | inference | study design, estimands, procedures, results and their interpretation |
| [Projections](MATHEMATICS-PROJECTIONS.md) | contract | outbound profiles, alignment cells, loss and refusal |
| [Runtime](MATHEMATICS-RUNTIME.md) | execution | selected exact arithmetic, interning, ingestion and solver requirements |
| [Conformance](MATHEMATICS-CONFORMANCE.md) | verification | rule owners, fixtures, acceptance criteria and evidence limits |
| [References](MATHEMATICS-REFERENCES.md) | sources | external identifiers, scope of authority and digest definitions |
| [Topic crosswalk](MATHEMATICS-EXTERNAL-CORPUS-CROSSWALK.md) | coverage | 95 anonymized decisions and criteria for assessing them |
| [Numbers and sets](MATHEMATICS-NUMBERS-AND-SETS.md) | objects | number systems, exactness, arithmetic, intervals, functions and relations |
| [Measure and dimension](MATHEMATICS-MEASURE-AND-DIMENSION.md) | quantities | measures, integrals, homogeneity and quotient frames |
| [Algebra](MATHEMATICS-ALGEBRA.md) | structures | operations and laws, homomorphisms, E8, evaluation under encryption |
| [Analysis and geometry](MATHEMATICS-ANALYSIS-AND-GEOMETRY.md) | continuous structures | limits, analytic properties, topology, differential geometry and compactification |
| [Linear algebra and learning](MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md) | computation | vectors and bases, PCA, embeddings and tensor structure |
| [Ingestion bridges](MATHEMATICS-BRIDGES.md) | input | supported pieces of R, ONNX and proof artifacts, plus the refusal boundary |

Read the charters as design requirements. The [slice guide](../docs.md#the-design-set)
distinguishes vocabulary, bounded checks and executable fragments. A competency query that
finds a formula in a fixture establishes its presence. A proof needs its own evidence.

## The thesis

Keep the information needed to interpret a result. An estimate needs a target, estimator,
sample and assumptions. A formula needs ordered arguments and a binding context. A
probability needs a model and an event. A projection declares which of these it carries
and which the recipient cannot recover from that particular output.

## The grounding layers

The [shared contract](../../README.md) assigns ownership across the three peers.

| Question | Owner | In the worked comparison |
|---|---|---|
| Which quantities and operation? | [Mathematical expressions](MATHEMATICS-EXPRESSIONS.md) | The exact integers 2 and 3 occupy slots 0 and 1 of an application of `math:lessThanRel`. |
| Which proposition can enter a derivation? | [Logical semantics](../../logic/design/LOGIC-SEMANTICS.md) | `math:compilesToLogicFormula` names the ordered comparison with its preservation claim. |
| How is it expressed and understood? | [Language](../../lang/design/LANG.md) | An English sentence denotes that proposition. The [GMN](../../lang/design/LANG-GMN.md) and MathML renderings refer to the mathematical expression. |

The [correspondence calculus](../../logic/design/LOGIC-CORRESPONDENCE.md)
classifies the transfer between named endpoints. Its [rationale](../../logic/design/correspondence/rationale.md)
explains the use of categories and maps. The mathematical referents include `math:Category`,
`math:Functor` and `math:NaturalTransformation`. Ownership of a target can cross a subject
boundary. For example, [logic owns the SUMO bridge](../../logic/design/LOGIC-BRIDGES.md)
and names the math-owned quantity on its source side.

The symmetry is made concrete in the namespace. The grounding layer's terms live in the **`math:`**
namespace (`https://blackcatinformatics.ca/math/`), peer to **`logic:`**
(`https://blackcatinformatics.ca/logic/`) — the grounding layers each own a namespace, distinct
from the general `gmeow:` ontology namespace the domain slices share. Terms this layer *borrows* from
other slices keep their home namespace — the `observations` spine (`gmeow:Observation`,
`gmeow:vantage`, and measurement qualifiers over the math-owned `math:Quantity`),
`provenance`/`events` (`gmeow:Activity`, `gmeow:wasGeneratedBy`),
and the alignment vocabulary (native `skos:*Match` alignment cells) — and the slice is still *declared* with the
`gmeow:` slice-manifest vocabulary (`gmeow:Slice`, `gmeow:sliceTier`, `gmeow:sliceDependsOn`). A
worked example therefore mixes all three namespaces on purpose: a `math:` object *held via* a
`gmeow:Observation` and *denoting into* a `logic:` formula is the grounding-layer composition made
visible.

## Position within GMEOW

Consider a reported p-value of 0.03. A receiving system needs the test, null model,
data, sampling assumptions and interpretation of the tail. The [statistics contract](MATHEMATICS-STATISTICS.md)
supplies that structure. A confidence rating from a source and a solver weight have
separate roles in [reasoning](../../logic/design/LOGIC-SEMANTICS.md). Neither supplies
the [probability model](MATHEMATICS-PROBABILITY.md) that a probabilistic calculation needs.

Logic owns formal reasoning semantics, including `logic:ProbabilityModel`,
`logic:probabilityModel` and `logic:ProbabilisticFramework`. The
[weather example](MATHEMATICS-PROBABILITY.md#exact-forecast-inference)
shows how a request selects a concrete mathematical model. A missing model
gives no license to assume independence.

Use `math:Quantity` with `math:quantityValue` for a dimensioned result.
Observation qualifiers name the unit, reference frame, determinacy, uncertainty
and provenance. A statistical estimate identifies the estimand and procedure.
A separate observation records the vantage from which the result is held.

## Slice placement, tier, and manifest

The [manifest](../manifest.ttl) declares the core tier and two distinct relationships.
`gmeow:sliceCoFoundationalWith` names logic and language as peers.
`gmeow:sliceDependsOn` names logic, kernel, observations, places, standpoint and provenance.
Use the latter for the dependency graph. A rendering can combine `math:ExpressionRendering`
and `lang:Rendering` in an example without changing that list.

An [observation](../../../core/observations/docs.md) supplies a vantage and qualifiers for
the quantity. A [projection](MATHEMATICS-PROJECTIONS.md) may retain only its magnitude and
unit. The [source register](MATHEMATICS-REFERENCES.md) separates the external authority for
a symbol or identifier from the local interpretation of its use.

## The canonical layer model

The slice is one ontology unit factored into coherent internal regions. The manifesto names the
regions; the sibling charters make each precise.

- **Mathematical reference layer** — named concepts, symbols, notations, theories, and contexts,
  with authority alignments to external vocabularies. External identifiers name alignments; the
  GMEOW term is identity. Detailed in [`MATHEMATICS-EXPRESSIONS.md`](MATHEMATICS-EXPRESSIONS.md).
- **Expression AST layer** — literals, symbol references, variables, application, binding, and
  indexed argument slots; formula identity independent of rendering. Detailed in
  [`MATHEMATICS-EXPRESSIONS.md`](MATHEMATICS-EXPRESSIONS.md).
- **Object and structure layer** — numbers, sets, tuples, vectors, matrices, tensors, functions,
  relations, operations, sequences, spaces (metric, topological, measure, vector), algebraic
  structures (group, ring, field), graphs, and category-theoretic objects (category, morphism,
  functor, natural transformation), modeled at a useful ontological granularity rather than as a
  theorem prover encoded in OWL. Detailed in [`MATHEMATICS-EXPRESSIONS.md`](MATHEMATICS-EXPRESSIONS.md).
- **Statement/proof/theory layer** — axioms, theorems, lemmas, corollaries, conjectures,
  definitions, proofs, proof steps, proof methods, formal-verification results, and
  counterexamples. A theorem label is not a truth bit: a theorem claim is held from a vantage,
  under a theory and context, with a proof or external warrant, and a proof checker's success is
  itself an observation/verification claim with provenance. Detailed in
  [`MATHEMATICS-EXPRESSIONS.md`](MATHEMATICS-EXPRESSIONS.md).
- **Probability layer** — probability spaces, sample spaces, σ-algebras, events, measures,
  conditional probability, independence, random variables, distributions, families,
  parameterizations, moments, dependency models, and the Bayesian prior/likelihood/posterior chain.
  Detailed in [`MATHEMATICS-PROBABILITY.md`](MATHEMATICS-PROBABILITY.md).
- **Statistics layer** — populations, sampling frames, samples, observation units, variables,
  dataset matrices, models, formulas, assumptions, estimators, statistics, estimates, fitted
  models, inference runs, hypotheses, tests, p-values, confidence and credible intervals, effect
  sizes, predictions, residuals, diagnostics, experimental designs, randomization, and missingness
  mechanisms. Detailed in [`MATHEMATICS-STATISTICS.md`](MATHEMATICS-STATISTICS.md).
- **Projection and alignment surfaces** — selected MathML and OpenMath codecs and
  correspondences including RDF Data Cube, STATO, QUDT and Wikidata. Detailed in
  [`MATHEMATICS-PROJECTIONS.md`](MATHEMATICS-PROJECTIONS.md).

## The doctrine — hard fails and the loss ledger

Use the [conformance matrix](MATHEMATICS-CONFORMANCE.md) to locate each requirement.
A claimed execution profile must reject unsupported input before returning a result.

- **Formulas are ASTs; renderings are projections.** A computable expression is never represented
  only by a string literal. A string is a rendering of an AST or explicitly non-computable prose.
- **Probability is framed.** A probability lies in `[0, 1]` and names its model.
  Odds and log-odds require explicit transforms and domains. A source confidence alone
  gives no probability.
- **Distributions are parameterized.** A distribution names a family and a parameterization;
  required parameter roles are present exactly once; silent default parameterizations are forbidden;
  reparameterization is a declared transform.
- **Statistical results are provenance-heavy.** A statistical number without a method, data
  provenance, and interpretation frame is at most an uninterpreted scalar. An estimate references
  its estimand and/or estimated parameter plus its estimator; a p-value references its hypothesis, test, test statistic
  or procedure, and data/model context; a confidence interval and a credible interval are distinct
  result kinds and are never collapsed.
- **Frequentist and Bayesian outputs are peers.** Neither family is privileged; each has its own
  first-class result kinds and required frames.
- **Every lossy projection is recorded.** Any projection that drops assumptions, parameterization,
  dependency structure, expression binding, or provenance emits a machine-readable
  preservation/loss record in the loss ledger, in the same discipline `logic:` applies to OWL,
  Datalog, SHACL, and the correspondence lowerings.

The loss ledger is the mathematical instance of the project-wide preservation contract: "GMEOW
projects faithfully to vocabulary V" is a checkable claim with a recorded polarity, not a slogan.

## Flagship competency questions

The [scenario records](../examples/flagship-acceptance.ttl) bind each question to a
worked example, competency query, producer, counterexample and failure class. See the
[guide](../docs.md#the-flagship-acceptance-manifest--the-depth-bar-as-a-typed-contract)
for the evidence each check supplies.

1. Which reflections generate the [E8 action](MATHEMATICS-ALGEBRA.md), and which
   additional claim identifies that group with all root-system automorphisms?
2. For a selected circuit, how does evaluating ciphertexts relate to applying the
   [corresponding plaintext operation](MATHEMATICS-ALGEBRA.md)?
3. Which dependencies and verification observations support a
   [proof process](MATHEMATICS-BRIDGES.md)?
4. Which terms in a supported [R formula](MATHEMATICS-BRIDGES.md) lift into a model,
   and where must ingestion refuse an unsupported expression?
5. Which [tensor shapes, weights and operations](MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md)
   describe the model, and which claims about its behavior require separate evidence?
