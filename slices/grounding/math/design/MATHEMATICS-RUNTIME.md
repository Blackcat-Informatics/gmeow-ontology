<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Mathematics — Runtime, Ingestion, and the Solver Seam

[Grounding](../../README.md) · [Mathematics](../docs.md) · [Logic](../../logic/docs.md) · [Language](../../lang/docs.md)

## Purpose

Use [expressions](MATHEMATICS-EXPRESSIONS.md) for mathematical objects,
[logic](../../logic/design/LOGIC-RUNTIME.md) for reasoning and
[observations](../../../core/observations/docs.md) for attributed results.
The exact scalar and Clifford calculations below have bounded domains.
The general solver section specifies design requirements. No solver handoff
follows from the availability of an arithmetic command.

## Selected exact scalar execution

`gmeow math evaluate SOURCE --subject ROOT --bind SYMBOL=QUANTITY ... --out RESULT`
selects `math-exact-decimal-v1`. This consumer command accepts a user's Turtle
file and runs outside a repository. The standalone input in
[`../examples/exact-scalar.ttl`](../examples/exact-scalar.ttl) can be evaluated as:

```sh
gmeow math evaluate exact-scalar.ttl --subject urn:scalar:quotient \
  --bind urn:scalar:dividend=urn:scalar:seven \
  --bind urn:scalar:divisor=urn:scalar:two --out result.gts
```

This profile admits named `math:ApplicationExpression` and `math:SymbolReference`
nodes, named `math:ArgumentSlot` cells with exactly the integer indexes 0 and 1,
and binary `math:Addition`, `math:Subtraction`, `math:Multiplication`, and
`math:Division`. Each referenced `math:MathematicalSymbol` must have exactly one
explicit command binding to an explicitly typed `math:Quantity` with exactly one
`math:hasDimension math:dimensionless` and one integer or decimal
`math:quantityValue`. Duplicate, missing and unused bindings fail. No dimension
is inferred from a missing declaration. Other dimensions, operators, blank nodes,
quoted objects and named source graphs are unsupported by this selected profile
and fail with an actionable diagnostic. Ordinary literal annotations are retained;
a numeric value or slot index cannot have language or direction metadata.

The command first admits the canonical AST through the existing structural
lowerer, then lowers the selected operation into the same native numeric Formula
execution used by the reasoning engine. PurRDF owns unbounded integer and decimal
arithmetic. The explicit `logic:rdfNumericExactDivide` relation selects its exact
no-rounding division policy; division by zero and a nonterminating decimal such
as 1/3 fail the entire operation. Float and double inputs fail rather than enter
IEEE arithmetic. Ordinary `logic:rdfNumericDivide` and symbolic application
semantics retain their existing behavior.

The result is a fresh content-addressed `math:Quantity`, its derived numeric
value and explicit dimensionless dimension, accompanied by the normal native
closure proofs and `logic:ReasoningResult` RDF projection. The output is a complete
binary GTS artifact containing the native execution receipt and the asserted and
inferred RDF closure. Retain that artifact when retaining independently verifiable
evidence; a text RDF conversion carries only the selected RDF projection.
The profile, selected
root, bindings, source AST edges and complete bound literal identities determine
the operation identity; original quantity/value/dimension and expression/slot
facts remain positive proof premises. An already asserted result identity is
rejected. Outputs are published only after complete native result validation;
errors leave an existing output untouched. This is an arithmetic result, not an
asserted observation or a financial metric. No currency compatibility, monetary
result typing, unit conversion, general dimension algebra, compound interest or
general solver handoff is claimed by this profile. Domain callers must admit
their own role/frame/basis contracts before using it and must supply their own
explicit observation context.

## Ingestion and canonical structure

Both authored and lifted mathematical expressions use the same typed AST.
For example, the [R formula bridge](MATHEMATICS-BRIDGES.md) identifies model
terms and the [MathML and OpenMath codecs](MATHEMATICS-PROJECTIONS.md#executable-selection-and-codec-profiles)
admit explicit content fragments. In each case check the language, symbol
environment and supported fragment before assigning computable content.

Retain `math:parseSource` on the ingest run. A presentation-only record
can document how a formula looks. An unresolved symbol or unscoped variable
prevents the corresponding computable lift. Lifting and projection have
independent preservation judgments. To claim a round trip, give the
[recovery law and its witness](../../logic/design/LOGIC-CORRESPONDENCE.md#mnemomorphism).

> **Ingestion hard rules.**
>
> - No silent fallback from a structured expression to a string. A parse that cannot produce a
>   well-formed AST fails; it does not emit a string-valued placeholder.
> - Every lift records its `math:parseSource` and, where the source format is lossy relative to the
>   AST (or vice-versa), a preservation record in the loss ledger.
> - No optional parser backends. A required ingest format is present and correct or the build hard-
>   fails; there is no feature-gated "best effort" lifter.

## ABox density and content-addressed interning

An application with repeated subexpressions needs distinct argument positions.
It can reuse one representation of a repeated subtree within the interning
scope. Compute `math:structuralKey` from admitted expression structure.
Preserve each occurrence’s slot and the provenance of its source.

A declared `math:normalForm` can make a stronger claim than structural sharing.
The [normalization rules](MATHEMATICS-CONFORMANCE.md#normalization-identity-rules)
distinguish structural identity from equivalences that require an attributed
procedure. A reused node cannot justify a new mathematical equality.

The consequences for the runtime:

- Reuse named constants, distribution families, parameter roles and standard operators
  across analyses when their identities agree.
- Query access to dense ASTs relies on the property-path machinery `logic:` already projects
  ([logical paths](../../logic/design/LOGIC-PATHS.md)) — bounded-depth, named parametric paths over the
  slot/operand structure — rather than hand-unrolled joins.
- For a large referenced matrix or sample, carry its identity and origin. Check that the
  selected operation has access to the required payload before claiming a calculation.
  A `math:DatasetMatrix` description alone supplies no values.

## The solver seam — profiles, engines, and results as observations

A general solver profile must specify the selected operation, input serialization,
backend identity, solver parameters, supported domain and return contract. Record losses
on both legs. Preserve a solver's verdict as an attributed result, including any
numerical tolerances or proof obligations.

- **The result returns through the process/result/claim split.** The solver run is a
  `math:InferenceRun` (a `gmeow:Activity`); its output is a structured *result object* (a
  `math:Estimate`, posterior, or test statistic; a `math:FormalVerificationResult` for a discharged
  proof obligation); and the *held claim* is a `gmeow:Observation` with the engine as `gmeow:vantage`
  and `gmeow:wasGeneratedBy` the run. None is typed as another
  ([`MATHEMATICS-EXPRESSIONS.md`](MATHEMATICS-EXPRESSIONS.md),
  [`MATHEMATICS-STATISTICS.md`](MATHEMATICS-STATISTICS.md)). Keep observations
  distinct even if two engines return identical numbers.
- **Independent check.** When an engine checks a native routine, record disagreements with
  both inputs and both profiles. Resolve the discrepancy before claiming agreement.

## Implementation boundary

The parser, canonical validation, interning and loss accounting belong to Rust.
Expose the same interpretation through each selected interface. An unsupported
input or unavailable required backend must fail explicitly. An approximation
requires a declared policy and a record of its effect.

### Realized exact Clifford calculation

One bounded computation is already native rather than an external handoff. The public
`gmeow_math::clifford` module implements diagonal orthonormal `Cl(p,q)` with at most 64 generators,
`u64` basis-blade masks, exact checked rational coefficients, deterministic sparse multivectors,
geometric and exterior products, left contraction, grade projection, the three standard
involutions, and exact positive-extension embedding/split/join.

The eighth math producer invokes that same kernel for `Cl(12,0)`, `Cl(6,6)`, `Cl(13,0)`, and
`Cl(7,6)`. It emits exact dimensions, all generator squares, all distinct-generator
anticommutation witnesses, pseudoscalar squares, and both `8192 = 4096 + 4096` module splits into a
dedicated carrier graph. The ontology is the semantic frame and the Rust kernel is the calculation
authority; neither hand-authors the other's derived results. No E8 representation is emitted.

## Acceptance

The general runtime seam remains design-only until the slice's implementation gates pass. The exact
Clifford kernel and the explicitly selected exact scalar profile above are bounded implementations,
with their own acceptance evidence; they do not establish general runtime acceptance. Consistent
with the manifesto's posture, a conforming general realization is accepted only when:

1. A lift from at least one real ingest format (e.g. an R formula or a MathML content fragment)
   produces a well-formed, gate-passing AST, with `math:parseSource` retained and any loss
   recorded.
2. Content-addressed interning is demonstrable: identical normalized subexpressions resolve to one
   interned node, and the fact count grows with distinct structure, not textual repetition.
3. At least one solver profile round-trips: an AST serialized out to an external engine, computed,
   and returned as an `InferenceRun` / `FormalVerificationResult` observation with the engine as
   vantage.
4. Every unsupported ingest, projection, or solver contract hard-fails with a typed diagnostic
   rather than degrading silently.
5. Python-visible APIs, where added, are wrappers around Rust behavior rather than a separate
   semantics, and no generated artifact is hand-edited.

## Competency questions

The runtime seam is accepted only when it can answer these structurally:

1. From which ingest source (and at what fidelity) was this AST lifted, and what did the lift lose?
2. Which interned subexpression fragments does this analysis share with others, keyed by normal
   form?
3. Which external engine (vantage) computed this estimate or discharged this proof obligation, and
   under what provenance did the result re-enter as an observation?
4. Which solver handoffs, ingests, or projections recorded a loss, and of what polarity?
