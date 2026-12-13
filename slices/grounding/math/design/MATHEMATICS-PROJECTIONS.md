<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Mathematics — The Projection and Alignment Contract

[Grounding](../../README.md) · [Mathematics](../docs.md) · [Logic](../../logic/docs.md) · [Language](../../lang/docs.md)

## Purpose

Use a [grounding correspondence](../../logic/design/LOGIC-CORRESPONDENCE.md)
to identify a target term and the exact claim made about it. Use an
[executable codec profile](#executable-selection-and-codec-profiles) to transform a
particular artifact. To compare the two, start with the
[shared inequality](../../lang/examples/shared-inequality.ttl). A rendering and
a projection request can refer to one expression while making distinct claims about
the output. The [language projection contract](../../lang/design/LANG-PROJECTIONS.md)
governs language-specific representations.

## Shipped grounding laws versus projections

The [identity and symbol catalog](../mappings/equivalences.ttl),
[quantity bridges](../mappings/quantity-bridges.ttl),
[statistical bridges](../mappings/statistical-bridges.ttl) and
[logic-owned SUMO quantity bridge](../../logic/design/LOGIC-CORRESPONDENCE.md#the-quantity-boundary--a-peer-owned-source-endpoint)
supply `logic:GroundingCorrespondence` records for the shipped
`graph/correspondence-laws` graph. The quantity catalog owns the direct Schema.org,
SOSA, OM 1.8, IVOA ObsCore, LOINC and QUDT bridges for `math:Quantity` and
`math:quantityValue`; downstream observation slices retain their domain roles
and qualifiers but do not re-author those terms. The observation-facing rows
still fan out into `gmeow-observations.sssom.tsv` as a generated consumer-output
grouping; that derived grouping does not transfer canonical ownership out of
`math:`. The statistical catalog covers
RDF Data Cube, STATO, OBCS, SIO, and OBI terms and is validation-only; no target
TBox enters the mathematical closure. The OBI data-transformation row is deliberately only
`skos:relatedMatch`. The [OBI data transformation entry](https://www.ebi.ac.uk/ols4/api/ontologies/obi/terms?obo_id=OBI:0200000)<!-- cite:math-obi-transformation -->
requires an executed process, whereas
`math:DataTransformation` may denote a mathematical transformation specification.
That single OBI row is also the catalog's one off-owner cell: OBI's backbone is a
planned-process upper ontology, so its catalog owner is `logic:`, and the row is
bounded by a projection ceiling of exactly one that may only fall. `math:` never
authors a second OBI alignment — a new OBI target is authored on the `logic:` owner
surface and consumed from there.

A cube document, MathML tree or OpenMath payload has its own loss judgment.
A term correspondence cannot stand in for a document projection.

## The canonical/consumer table

Losses describe the selected GMEOW outputs. Another application may carry more
information through a different profile. The final row gives a requirement for
simplified interfaces, independent of codec availability.

| Consumer | GMEOW canonical source | Projection loss |
|---|---|---|
| MathML | Expression AST + notation/rendering context | provenance, theory context, binding metadata, semantic type constraints |
| OpenMath-like content | Expression AST + symbol references | GMEOW claim/provenance/standpoint frame |
| RDF Data Cube | Statistical result/model/data structures | model assumptions, proof/provenance, inference method, parameterization detail |
| STATO-style export | Statistical method/test/model references | GMEOW expression/probability/dependency detail |
| QUDT | Quantity/unit/dimension references | claim/provenance/result context |
| JSON / Pydantic / Python surface | Typed GMEOW DTOs | must expose the loss ledger when simplified |

The rule that governs every row:

> **Any projection that drops assumptions, parameterization, dependency structure, expression
> binding, or provenance emits a machine-readable preservation/loss record.**

## Alignment is by reference, not import

The RDF 1.2 alignment cell records a `skos:*Match` relation, its justification,
both endpoints and the declared morphism and preservation judgment. A related
match gives no authority to substitute terms. Even an exact match between
concepts does not prove that encoding and decoding an entire document recovers
its source. See [independent law domains and evidence](../../logic/design/LOGIC-CORRESPONDENCE.md#independent-law-domains-and-evidence).

OpenMath targets use content-dictionary symbol IRIs. For example, the
[arith1 dictionary](https://openmath.org/cd/arith1.html)<!-- cite:math-arithmetic-symbol -->
identifies `http://www.openmath.org/cd/arith1#plus`. A dictionary page cannot
stand in for a specific symbol. A page-level `skos:relatedMatch` remains only where the GMEOW
class spans several symbols and no unique symbol target is honest (`math:Interval`
and `math:SpecialFunction`).

## Per-target contracts

### QUDT — units and quantity kinds

Use the [QUDT quantity kind definition](https://qudt.org/schema/qudt/QuantityKind)<!-- cite:math-qudt-quantity-kind -->
when interpreting an external unit. The [dimension contract](MATHEMATICS-MEASURE-AND-DIMENSION.md)
explains why compatible dimensions alone cannot establish a common quantity kind.
The quantity profile omits the surrounding observation and provenance.

### STATO / OBCS — statistical methods

The [STATO description](https://www.ebi.ac.uk/ols4/api/ontologies/stato)<!-- cite:math-stato-scope -->
and the [OBCS entry](https://obofoundry.org/ontology/obcs.html)<!-- cite:math-obcs-scope -->
locate the two statistical vocabularies. Check each method against its actual
alignment row. A STATO identifier alone carries no GMEOW fitting procedure,
probability frame or dependency assumptions.

### RDF Data Cube / SDMX / DDI — statistical cubes

The [RDF Data Cube vocabulary](https://www.w3.org/TR/vocab-data-cube/)<!-- cite:math-cube-structure -->
defines dimensions, measures, attributes and their use in dataset observations.
The matrix profile exports a selected structure and cells. Record omitted
assumptions, proof, provenance, inference method and parameterization in the ledger.
SDMX and DDI are comparison targets here, with no implicit codec selection.

### MathML — notation

An incoming presentation without computable content remains a rendering.
The [expression AST](MATHEMATICS-EXPRESSIONS.md) supplies operator identities
and ordered operands for content projection. The profile below refuses
binders and retains no complete theory or provenance context.

### OpenMath / OMDoc / MMT — symbols and theories

The OpenMath profile uses explicit dictionary correspondences. The content
export omits the GMEOW claim, provenance and standpoint frame. OMDoc and MMT
are candidates for theory references, outside this codec profile.

### ProbOnto / Distributome — distribution catalogs

Use a candidate catalog entry to locate a family or transform. Supply an explicit
[parameterization](MATHEMATICS-PROBABILITY.md) even when a source package has a default.

### Wikidata — named-concept identity

Wikidata QIDs are authority links for named mathematical concepts, theorems, distributions,
constants, and structures where identifiers exist. Wikidata is an authority link, not a definition
source; the GMEOW term remains the definition and the local source of truth.

## The loss ledger

Every lossy transformation produces a machine-readable preservation/loss record. The ledger is the
mathematical instance of the project-wide preservation contract, and it **reuses the existing
`logic:` preservation vocabulary verbatim** rather than minting near-synonyms — so mathematics loss
is queryable in the same ledger as the OWL, Datalog, SHACL, and correspondence lowerings. Each
projection declares its unsupported constructs and a `logic:preservationKind`:

| Design-set prose | Canonical `logic:` term |
|---|---|
| "exact" | `logic:ExactPreservation` |
| "sound, completeness not guaranteed" | `logic:SoundUnderApproximation` |
| "complete, soundness not guaranteed" | `logic:CompleteOverApproximation` |
| "validation only" | `logic:ValidationOnly` |
| "unsupported" | `logic:Unsupported` |
| "lossy with named drops" | a non-exact preservation with enumerated `unsupportedConstruct` entries — **not** a distinct polarity |

A mathematics projection is therefore a `logic:Correspondence` lowering carrying a
`logic:preservationKind` and, where lossy, its unsupported constructs, exactly as the correspondence
calculus specifies ([correspondence calculus](../../logic/design/LOGIC-CORRESPONDENCE.md)). The full rule→gate→failure
mapping is in [`MATHEMATICS-CONFORMANCE.md`](MATHEMATICS-CONFORMANCE.md).

## Inbound contracts — lifting external artifacts

Use `gmeow math lift` for the [selected codecs](#executable-selection-and-codec-profiles).
The input determines the available evidence. Record missing context and reject
inputs that cannot support the requested interpretation.

| Target | Ingest result | Refusal condition |
|---|---|---|
| MathML presentation | `math:ExpressionRendering` only for presentation without computable content | no AST identity claim when content semantics are missing |
| MathML content | AST draft with `math:parseSource` provenance | unsupported binders/operators |
| OpenMath | symbol-aligned AST draft | unresolved content-dictionary symbol |
| RDF Data Cube | statistical-dataset draft | lost model/provenance marked, not silently filled |
| STATO | method/test alignment draft | insufficient expression semantics to anchor the method |
| QUDT | unit/dimension links | unclassified unit or incompatible dimension |

The asymmetry is intentional: an outbound projection *may* drop structure (recording the loss); an
inbound lift may **not** invent structure. A MathML presentation string that cannot be
unambiguously parsed becomes a rendering, never a fabricated AST — the same no-silent-fallback
posture the runtime charter enforces on ingestion.

## Projection gates

The [conformance matrix](MATHEMATICS-CONFORMANCE.md#projection-rules) identifies these checks.

- Every projection declares its unsupported constructs.
- Every projection declares its preservation polarity.
- No projection silently converts confidence to probability.
- No projection silently drops distribution parameterization.
- No projection silently flattens an expression AST to a string without recording the loss.

## Competency questions

The projection layer is accepted only when it can answer these structurally:

1. What projection loss occurs when a given statistical result is exported to RDF Data Cube?
2. Which constructs of a given expression are unsupported by its MathML projection?
3. What is the preservation polarity of a given external alignment, and by which
   `logic:Correspondence` is it carried?
4. Which projections, if any, dropped distribution parameterization or converted confidence to
   probability — and are those drops recorded in the loss ledger?

## Executable selection and codec profiles

`math:ProjectionRequest` selects one source and one codec through
`math:projectionSource` and `math:projectionTargetName`. The mathematical producer
reads these requests from its declared source product. A request is not a loss
record: execution creates a separate content-bound `math:ProjectionRecord` for
its actual result. Failed requests return no partial artifact map.

The installed consumer takes explicit files:

```bash
gmeow math project source.ttl --subject urn:example:rendering --to mathml \
  --reference references.ttl --out expression.mml --ledger expression-loss.ttl
gmeow math lift expression.mml --from mathml --subject urn:example:document \
  --reference references.ttl --out expression-draft.ttl
```

These commands use no checkout, generated file, fixture selector or producer.
Project outputs require writable parent directories. The mandatory ledger is
published before the target, conflicting destinations fail, and the command
checks that publishing the artifact preserved the ledger. Input diagnostics name
the failing file and the invoked operation.
References explicitly supply canonical symbol correspondences and classified
unit metadata. The producer's small QUDT reference input is a codec input; it is
not an imported QUDT TBox and does not enter canonical reasoning. Native dimension
identity and QUDT dimension-vector identity remain separate. A unit's classification
must bind both; a conflicting quantity dimension is refused. An inbound quantity
also needs its reference frame explicitly supplied in the reference context.
No frame is inferred from a unit name.

The content-expression profile carries numeric leaves pointing to `math:Number`
objects, resolved symbols, explicit free-variable declarations and contiguous
indexed applications. Each number declares its number system and exactness; a
bare RDF literal is not a `math:literalValue`. A number additionally classified
as `math:RationalValue` supplies its exact integer numerator and denominator.
Other named exact numbers project by identity, requiring an explicit content
dictionary correspondence for OpenMath. Labels never supply a magnitude.
Inbound numeric tokens create these situated number objects; decimals use exact
rational pairs rather than floating approximations. Inexact numbers, binders
and unresolved operators are explicit refusals. MathML emission reads
the `ExpressionRendering` seam; a presentation-only inbound artifact records a
rendering of its retained source without claiming an expression AST.

The QUDT profile retains the complete numeric RDF literal and unit/vector links.
The Data Cube matrix profile emits a dataset, structure definition and indexed
observations with separate exact numerator and denominator measures. It never
rounds a rational cell into a decimal. STATO projection requires an existing
canonical statistical expression anchor and an explicit class correspondence;
its external class view does not reconstruct assumptions, probability or proof.
The selected statistical profile remains explicit: a model uses `modelFormula`,
a statistic uses `definingExpression`, and a hypothesis test uses `testStatistic`
whose statistic has a defining expression. A target class never licenses an
unrelated native profile.

OpenMath output can use an explicitly declared close symbol correspondence,
recording that boundary as a loss. Inbound external dictionary symbols require
an unambiguous exact correspondence; close output alignment alone does not
license reconstruction of native identity.
OpenMath integers use canonical decimal output. The inbound decimal-integer
profile ignores XML whitespace between digits and rejects a leading plus sign;
hexadecimal integer notation is outside this selected profile and fails explicitly.
Free declaration IRIs use reversible byte encoding as legal OpenMath variable
names, with the native identity named in the loss ledger. Content dictionary,
symbol and variable names are checked by the shared native XML name validator.

Every output carries a `ValidationOnly` projection judgment and named omitted
source constructs. This is distinct from the structural rendering contract and
never claims a whole-source logical section. Inbound artifacts retain their
original bytes through the existing ingestion witness and enumerate missing
source context. A confidence value is never silently read as probability, and
model parameterization is never manufactured.
Each emitted projection record is also the `logic:Correspondence` carrying its
preservation judgment and source/target endpoints. The four registered queries
in `queries/competency/projection-*.rq` inspect actual loss ledgers for omitted
constructs, expression losses, preservation carriers and sensitive losses.
Their exact authored bytes ship in the existing consumer query archive as
`math-projection-*.rq`.

RDF targets and the combined loss ledger travel as named RDF fanout graphs under
`generated/projections/math/`. XML artifacts travel through the existing opaque
artifact channel. Both are reconstructed from the shipped bundle; neither is
hand-edited or used as pipeline transport.

The XML codec profiles follow [MathML content markup](https://www.w3.org/TR/MathML/chapter4-d.html)<!-- cite:mathml-content-profile -->
and the [OpenMath 2 standard](https://openmath.org/standard/om20-2019-07-01/omstd20.html)<!-- cite:openmath-content-profile -->.
The small unit reference records the [QUDT metre classification](https://qudt.org/vocab/unit/M)<!-- cite:qudt-metre-codec-reference -->.
