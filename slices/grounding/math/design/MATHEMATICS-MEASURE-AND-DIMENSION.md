<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Mathematics — Measure, Integration, and Dimension

[Grounding](../../README.md) · [Mathematics](../docs.md) · [Logic](../../logic/docs.md) · [Language](../../lang/docs.md)

> The **measure-and-dimension charter** of the GMEOW Mathematics design set: measurable spaces,
> measures, integration, and — as a cross-cutting invariant — dimensional analysis and the
> quantity/unit/dimension grounding. Measure is the bedrock the probability layer stands on
> ([`MATHEMATICS-PROBABILITY.md`](MATHEMATICS-PROBABILITY.md)); dimension is the invariant that ties
> the units world to every equation and every distribution parameter. Its gates are in
> [`MATHEMATICS-CONFORMANCE.md`](MATHEMATICS-CONFORMANCE.md) and its anchors (QUDT, OM 2, D-SI, SI
> base dimensions) in [`MATHEMATICS-REFERENCES.md`](MATHEMATICS-REFERENCES.md).
>
> **Reading this charter.** The declarative present tense is normative: "X is" means a conforming
> realization implements X, established by the slice's canonical `module.ttl` axioms and `logic:Constraint` records, competency queries, and the
> projection loss ledger.

## Purpose

One measure can assign different masses to different measurable subsets. One dimension
can describe different kinds of quantity. Keep the measure and subset together, and
keep the quantity kind and unit when checking a dimensional calculation.

## Measurable spaces, measures, and integration

Core classes: `math:MeasurableSpace`, `math:SigmaAlgebra` (shared with the probability layer),
`math:MeasurableSet`, `math:Measure`, `math:LebesgueMeasure`, `math:CountingMeasure`,
`math:ProbabilityMeasure`, `math:MeasureEvaluation`, `math:MeasurableFunction`, `math:Integral`, and `math:IntegrationOperator`.

Core properties: `math:measurableSpaceOf`, `math:measureOn`, `math:totalMass`, `math:evaluatedMeasure`,
`math:measuredSubset`, `math:measureResult`, `math:integrand`, `math:integrationDomain`,
and `math:withRespectTo`.

A measurable space pairs a set with a σ-algebra. A measure assigns nonnegative
extended-real values to members of that σ-algebra, vanishes on the empty set
and adds countably over disjoint measurable sets. A probability measure has
total mass one. See [Probability: Theory and Examples, §1.1](https://services.math.duke.edu/~rtd/PTE/PTE5_011119.pdf)<!-- cite:math-measure-definition -->.
Represent the space by `math:MeasurableSpace`, the measure by `math:Measure`
and the argument of an evaluation by `math:MeasurableSet`.
`math:Integral` is a first-class object — an application of an `math:IntegrationOperator` (a binder over
the integration variable, so `∫` is a `math:BindingExpression`, [`MATHEMATICS-EXPRESSIONS.md`](MATHEMATICS-EXPRESSIONS.md))
naming its integrand, domain, and the measure it integrates against (`math:withRespectTo`). Lebesgue
and counting measures unify continuous and discrete cases; expectation
([`MATHEMATICS-PROBABILITY.md`](MATHEMATICS-PROBABILITY.md)) is an integral against a probability
measure.

> **μ(A) as a reified evaluation.** `math:totalMass` is the measure of the *whole* space, μ(X) — a
> single edge on the `math:Measure`. To speak of the mass of a *named* subset A ⊆ X, GMEOW reifies the
> evaluation μ(A) as a `math:MeasureEvaluation`: it names the measure (`math:evaluatedMeasure`), the
> subset (`math:measuredSubset`, a `math:MeasurableSet`), and the resulting mass (`math:measureResult`,
> a finite non-negative number or `math:PositiveInfinity`, **never** `math:NegativeInfinity` — a measure
> is non-negative). Compare two events under the same probability measure by keeping
> that measure fixed and varying the event. Comparing area and volume instead uses
> different measures, e.g. planar Lebesgue measure λ₂(B²) and spatial Lebesgue
> measure λ₃(B³). The results have different dimensions. An evaluation
> that omits any of the three roles is ill-formed (`math:UnderspecifiedMeasureEvaluation`); a result of
> `math:NegativeInfinity` is a non-negativity violation caught by the `logic:` gate
> `math:MeasureResultNonNegativeConstraint`.
>
> This frame records a supplied μ(A); it does not calculate the mass. Classifying a measure or
> evaluation and naming its roles do not prove countable additivity, establish that A belongs to the
> named measure's σ-algebra, or provide a numerical evaluator. The measure and evaluation
> restrictions, the presence constraints (`math:MeasureTotalMassRequiredConstraint`,
> `math:MeasureResultRequiredConstraint`) and the value constraints are the validation sources; this
> guidance adds no class-local required closure or claim of native/projection parity. Results use finite non-negative numeric
> literals or the named `math:PositiveInfinity`, rather than floating `INF` or `NaN`.

<!-- -->

> **The probability bridge.** A `math:ProbabilityMeasure` **is** a `math:Measure` with
> `math:totalMass` 1 over a probability space; the probability layer specializes this charter, it
> does not duplicate it. Density and mass functions are `math:MeasurableFunction`s;
> `math:ExpectedValue` is an `math:Integral` against the measure.

## Dimension — the cross-cutting invariant

Core classes: `math:Dimension`, `math:BaseDimension`, `math:DerivedDimension`, `math:Dimensionless`,
and `math:DimensionalExpression`.

Core properties: `math:hasDimension`, `math:dimensionVector`, `math:baseDimensionExponent`, and
`math:commensurableWith`.

A `math:Dimension` is a vector over the seven SI base dimensions (length, mass, time, current,
temperature, amount, luminous intensity) via `math:dimensionVector`; a `math:DerivedDimension` (e.g.
velocity = L·T⁻¹, energy = M·L²·T⁻²) is a product recorded by `math:baseDimensionExponent`. Quantities
carry `math:hasDimension`. A comparison by `math:commensurableWith` uses dimension vectors.
Matching vectors alone cannot identify a quantity kind, unit conversion or reference frame.
For example, energy and torque share M·L²·T⁻². See the
[SI Brochure, 9th edition](https://www.bipm.org/documents/20126/41483022/SI-Brochure-9.pdf)<!-- cite:math-si-dimensions -->.
The [quantity mappings](../mappings/quantity-bridges.ttl) state the relevant external matches.

### Ratio quantities and quotient frames

`math:RatioQuantity` uses the existing quantity magnitude and dimension, with one
`math:QuotientReferenceFrame` retaining a `math:numeratorFrame` and a
`math:denominatorFrame`. Both are explicit ordinary reference frames. The
composition preserves unit context that a physical dimension vector alone cannot
identify: currency per counted unit remains distinct from a currency amount and
from a ratio using a different counted unit. `math:numerator` and
`math:denominator` continue to describe the integer representation of
`math:RationalValue`; they are not frame components.

The quotient retains the ordinary complete reference-frame profile. Its generic
form does not impose finance-specific scalar, currency or counted-asset choices.
It declares composition without computing a scale, converting a currency,
identifying distinct frames or proving general quotient algebra. The
[finance guide](../../../extensions/finance/docs.md) applies this form to exact
unit-price multiplication with an explicit scalar selection and identity checks.

The [QUDT FactorUnit model](https://qudt.org/schema/qudt/FactorUnit)<!-- cite:math-quotient-frame-factors --> supplies a
partial external reference for unit/exponent components of derived units. A
factor component is not identical to a complete quotient reference frame; no
equivalence is asserted. The existing math-owned Quantity correspondence retains
the broader QUDT quantity/value bridge.

Canonical restrictions and closed required paths require the ratio's frame and
both quotient components. Missing, conflicting or incorrectly typed context is
`math:IncompleteRatioFrame`. The registered `ratio-quantity-framed` control and
its missing-frame and missing-denominator variants cover this structural contract
without asserting an arithmetic result.

### Dimensional homogeneity as a gate

Apply the following design rules where quantities, frames and dimensions are declared.

> **Gate — `math:DimensionalInhomogeneity`.** Both sides of an equation share a dimension; the
> operands of an addition share a dimension; a distribution's location parameter shares the random
> variable's dimension and its variance parameter carries the squared dimension
> ([`MATHEMATICS-PROBABILITY.md`](MATHEMATICS-PROBABILITY.md)); a physical law's terms are homogeneous.
> A correlation, a probability, and an angle are `math:Dimensionless`. A dimensionally inhomogeneous
> expression is ill-formed — this is the no-optionality posture applied to dimensions.

The [conformance matrix](MATHEMATICS-CONFORMANCE.md#measure-and-dimension-rules)
specifies the bounded checks. A dimensionally consistent sensor reading can still be
miscalibrated. Preserve measurement uncertainty and attribution as
[observation qualifiers](../../../core/observations/docs.md).

## A worked example — an integral against a measure, dimensioned

In the [worked integral](../examples/measure-and-dimension.ttl), an energy density
has dimension M·L⁻¹·T⁻² and volume measure has dimension L³. Adding exponents
gives M·L²·T⁻² for the integral. Replacing the volume measure by a normalized
probability measure changes that calculation. Its dimensionless mass would
leave the density dimension unchanged.

## Shape and lint gates

Catalogued in [`MATHEMATICS-CONFORMANCE.md`](MATHEMATICS-CONFORMANCE.md): a measure declares its
measurable space and total mass; a probability measure is a measure of mass one; an integral names
integrand, domain and measure. `math:DimensionalInhomogeneity` reports a mismatch
on an admitted comparison. A missing operand or unexamined expression does not prove
dimensional compatibility.

## Competency questions

1. What measurable space and total mass does this measure have, and is it a probability measure?
2. What does this integral integrate, over what domain, against what measure?
3. What is the dimension vector of this quantity, and what is it commensurable with?
4. Which expressions or parameterizations fail dimensional homogeneity?
5. Which unit (QUDT/OM/D-SI) realizes this dimension for this quantity?
