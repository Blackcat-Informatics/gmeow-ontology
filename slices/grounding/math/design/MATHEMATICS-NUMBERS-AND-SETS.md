<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Mathematics — Numbers, Sets, and Functions

[Grounding](../../README.md) · [Mathematics](../docs.md) · [Logic](../../logic/docs.md) · [Language](../../lang/docs.md)

> The **bedrock charter** of the GMEOW Mathematics design set: number systems and exactness,
> arithmetic, sets and their construction, and relations and functions. A grounding layer must be
> complete at the bottom before it reaches E8 or PCA, and this charter is that bottom — the objects
> every other charter quantifies, indexes, maps, and measures over. It builds on the object layer of
> [`MATHEMATICS-EXPRESSIONS.md`](MATHEMATICS-EXPRESSIONS.md); its gates are in
> [`MATHEMATICS-CONFORMANCE.md`](MATHEMATICS-CONFORMANCE.md) and its external anchors in
> [`MATHEMATICS-REFERENCES.md`](MATHEMATICS-REFERENCES.md).
>
> **Reading this charter.** The declarative present tense is normative: "X is" means a conforming
> realization implements X, established by the slice's canonical `module.ttl` axioms and `logic:Constraint` records, competency queries, and the
> projection loss ledger.

## Purpose

Numbers, sets, and functions are the primitives the rest of the grounding layer is built from. The
charter's single discipline is **exactness is explicit**: a number declares its system, and a separate
approximation records its target and error; a set states whether it is given extensionally or by a
defining condition; a function declares its domain and codomain. Nothing is left
to a bare RDF literal that silently loses which number system, which construction, or which map it
belongs to.

## Number systems and exactness

Core classes: `math:Number`, `math:NaturalNumber`, `math:Integer`, `math:RationalNumber`,
`math:RealNumber`, `math:ComplexNumber`, `math:AlgebraicNumber`, `math:TranscendentalNumber`,
`math:MathematicalConstant`, and `math:ApproximateValue`.

Core system individuals: the tower `math:naturalNumbers` ⊂ `math:integers` ⊂ `math:rationalNumbers`
⊂ `math:realNumbers` ⊂ `math:complexNumbers`, and — the reals with two signed poles adjoined —
`math:ExtendedRealLine`.

Core properties: `math:inNumberSystem`, `math:isExact`, `math:approximates`,
`math:approximationError`, `math:numericDatatype`, and `math:extendedRealValue`.

A `math:Number` declares its number system through `math:inNumberSystem`;
the containment tower is ℕ ⊂ ℤ ⊂ ℚ ⊂ ℝ ⊂ ℂ, with the algebraic/transcendental
distinction inside ℝ/ℂ. `math:RationalNumber` describes the abstract number,
while `math:RationalValue` carries a concrete integer pair. Exact finite decimal
`0.25` and pair `(1,4)` can denote the same value without identifying their RDF
resources. A decimal representation is not intrinsically an approximation.

π retains its exact `math:MathematicalConstant` identity and `math:isExact true`.
A separate `math:ApproximateValue` can carry a finite evaluation near `3.14159`,
link `math:approximates` to π and record a justified numeric absolute
`math:approximationError` bound. This carrier is separate from the exact number
and its literal. `math:numericDatatype` names the literal's actual datatype by
IRI, reusing `xsd:double` or `xsd:float` as described in
[`MATHEMATICS-REFERENCES.md`](MATHEMATICS-REFERENCES.md). A declared datatype or
displayed precision supplies no proof of the error bound. A bare
`math:quantityValue` also supplies no dimension, unit, basis or reference frame.

**Signed extended reals.** Some quantities run off the finite line: a limit diverging downward, an
infimum of a set with no lower bound, a σ-finite measure's infinite mass. The **signed extended real
line** `math:ExtendedRealLine` names ℝ̄ = ℝ ∪ {−∞, +∞} and adjoins two poles — `math:PositiveInfinity`
(an admitted value of `math:totalMass`) and `math:NegativeInfinity` — to
the reals. It is **grounded through the same number-system machinery**, not a parallel one:
`math:realNumbers math:subsystemOf math:ExtendedRealLine`, and each pole is a member through
`math:inNumberSystem math:ExtendedRealLine`. A pole is a *definite point* on ℝ̄, never a finite number,
an error or a NaN. Expressions such as ∞ − ∞ need a separate interpretation.
A **signed-extended-real slot**
carries `math:extendedRealValue` — an `rdf:Property` (like `math:totalMass`) whose range honestly spans
both a finite numeric literal *and* a pole individual — and its value is a finite real of either sign,
`math:PositiveInfinity`, or `math:NegativeInfinity`; anything else is a `math:MalformedExtendedReal`.

> **Hard rules.**
>
> - A `math:Number` declares its number system; an unsituated number is ill-formed.
> - An exact number and an approximation of it are distinct objects; a `math:ApproximateValue` names
>   what it approximates and its error, and is never conflated with the exact value.
> - A named constant (π, e, γ) is an exact `math:MathematicalConstant` individual with a Wikidata
>   QID and, where applicable, an OEIS/DLMF link — never a decimal literal.
> - A signed-extended-real slot (`math:extendedRealValue`) holds a finite number of either sign,
>   `math:PositiveInfinity`, or `math:NegativeInfinity`; a pole written as text or any other node is
>   a `math:MalformedExtendedReal`.

## Arithmetic

Core classes: `math:ArithmeticOperation` (a specialization of `math:Operation`), with
`math:Addition`, `math:Multiplication`, `math:Exponentiation`, and their inverses as operator
individuals.

Arithmetic expressions are `math:ApplicationExpression`s over these operators
([`MATHEMATICS-EXPRESSIONS.md`](MATHEMATICS-EXPRESSIONS.md)) — `2 + 2` is an application of the
addition operator to two `math:Integer` literal expressions, not the string `"2+2"` and not the
evaluated `4`. The [selected exact scalar profile](MATHEMATICS-RUNTIME.md#selected-exact-scalar-execution)
defines which applications the runtime evaluates.
Operators carry their algebraic laws by reference to the algebra charter (commutativity,
associativity, identity, inverse), so `+` over ℤ knows it is the operation of an abelian group
([algebra](MATHEMATICS-ALGEBRA.md)). Compare the operation symbols in
[arith1](https://openmath.org/cd/arith1.html)<!-- cite:math-omar-dictionary -->.

## Sets and their construction

Core classes: `math:Set` (from the object layer), `math:FiniteSet`, `math:SetBuilderExpression`,
`math:Membership`, `math:SetOperation`, `math:PowerSet`, `math:CartesianProduct`,
`math:Cardinality`, `math:Interval`, and `math:EndpointInclusion`.

Core properties: `math:hasElement`/`math:hasMember`, `math:memberCondition`, `math:subsetOf`,
`math:setOperationOn`, `math:hasCardinality`, `math:lowerEndpoint`, `math:upperEndpoint`,
`math:lowerInclusion`, and `math:upperInclusion`.

A set is either **extensional** (a `math:FiniteSet` enumerating its elements via `math:hasElement`)
or **intensional** (a `math:SetBuilderExpression` whose `math:memberCondition` is a `logic:`
formula the AST denotes into — `{ x ∈ ℝ | x² < 2 }`). The two are distinct and a set is never both
without a declared equality. Set operations (union, intersection, complement, difference) are
`math:SetOperation` applications; `math:PowerSet` and `math:CartesianProduct` are first-class
constructors; and `math:Cardinality` (finite, ℵ₀, 𝔠, …) is carried, not assumed. The external
anchor is the [set1](https://openmath.org/cd/set1.html)<!-- cite:math-omset-dictionary --> dictionary.

An extensional set can enumerate claim carriers with ordinary
`math:hasElement` assertions and an explicit `math:FiniteSet` declaration
via `logic:instanceOf` or `rdf:type` in the selected default graph. The membership relates the set to
the carrier resource and supplies no assertion authority for the carried statement.
See [the selected source-theory contract](../../logic/docs.md#selecting-a-source-theory).

> **Hard rule.** An intensional set names its member condition as a `logic:` formula (the
> denotation seam), never as an opaque string. A "complement" names its ambient set — an unqualified
> complement is ill-formed (the same discipline the geometry charter applies to subspace
> complements, [`MATHEMATICS-ANALYSIS-AND-GEOMETRY.md`](MATHEMATICS-ANALYSIS-AND-GEOMETRY.md)).

A distinguished intensional set is the **ordered interval** `math:Interval`: the set
`{ x ∈ ℝ | lower ⋚ x ⋚ upper }` of real points between two ordered
endpoints. Where a `math:SetBuilderExpression` names an arbitrary `logic:` condition, an interval is
the special case whose condition is fixed by its two endpoints and their order — so it names them
directly rather than through a formula: the lower end through `math:lowerEndpoint`, the upper through
`math:upperEndpoint`. Because an endpoint may be a finite real **or** an unbounded end, an endpoint is
a signed extended-real slot — a finite numeric literal for a bounded end, or a pole
(`math:PositiveInfinity`/`math:NegativeInfinity`) for an unbounded one — which is why `math:lowerEndpoint`
and `math:upperEndpoint` are honest `rdf:Property`s spanning literal and pole, exactly as `math:totalMass`
and `math:extendedRealValue` are.

Crucially, an interval names **both** its endpoint inclusions — whether each end is closed (a member,
the square bracket) or open (excluded, the round bracket) — through `math:lowerInclusion` and
`math:upperInclusion`, each a `math:EndpointInclusion` (`math:closedEndpoint` or `math:openEndpoint`,
an open value vocabulary). The inclusion distinguishes `[0, 1]` from `[0, 1)` and
`(0, 1)`. This profile requires an open endpoint at an infinite pole. Both poles
belong to ℝ̄ but neither belongs to these real intervals. Compare the four finite
endpoint conventions in [interval1](https://openmath.org/cd/interval1.html)<!-- cite:math-omint-dictionary -->.
A statistical [confidence interval](MATHEMATICS-STATISTICS.md) also carries
an inferential interpretation and coverage level.

> **Hard rule.** An interval names both endpoints **and** both endpoint inclusions — inclusion is
> never silently omitted, so which of `[0, 1]`, `[0, 1)`, or `(0, 1)` is meant is always data. An
> interval missing an endpoint or an inclusion is ill-formed (`math:UnderspecifiedInterval`).

## Relations and functions

Core classes: `math:Relation`, `math:Function` (from the object layer), `math:FunctionSpace`, with
`math:InjectiveFunction`, `math:SurjectiveFunction`, `math:BijectiveFunction`, and
`math:PartialFunction` as declared properties/subclasses.

Core properties: `math:domain`, `math:codomain`, `math:image`, `math:isInjective`,
`math:isSurjective`, `math:functionComposition` (with its order-bearing refinements
`math:compositionOuter`/`math:compositionInner`), and `math:inverseFunction`.

A `math:Function` declares its `math:domain` and `math:codomain` — a function without them is
ill-formed. Injectivity, surjectivity, and bijectivity are declared properties (checkable, not
assumed); composition is a first-class `math:functionComposition` (associative, matching the
category-theoretic morphism composition of the object layer). In general the order
matters. For `f(x) = x + 1` and `g(x) = 2x`, the two orders give `2x + 2` and
`2x + 1`. Other pairs commute. Record order in both cases. The
refinements `math:compositionOuter` (the function applied second) and `math:compositionInner`
(the function applied first) name which component is which, so the order is never lost, while the
order-agnostic super-property `math:functionComposition` still holds of either. A
`math:FunctionSpace` is the set
of functions between two objects, so higher-order constructions (an operator taking a function to a
function — a derivative, [`MATHEMATICS-ANALYSIS-AND-GEOMETRY.md`](MATHEMATICS-ANALYSIS-AND-GEOMETRY.md))
have a referent. A relation is a subset of a Cartesian product; a function is a relation with the
functional property declared. Compare [fns1](https://openmath.org/cd/fns1.html)<!-- cite:math-omfns-dictionary -->.

A `math:PiecewiseFunction` is the case-split generalization of the single-form `math:ClosedFormFunction`:
a `math:Function` given not by one expression but by a family of `math:FunctionPiece` parts, named through
`math:hasPiece` (≥ 1 — a piecewise function with no piece says nothing about what it computes and is
ill-formed, `math:UnderspecifiedPiecewiseFunction`). Each `math:FunctionPiece` names **exactly one**
sub-domain through `math:pieceDomain` (a fully-formed `math:Interval`, so the half-open cell `[0, 1)` is
distinguished from `[0, 1]`) and, where the piece has an explicit closed form, its behaviour through
`math:pieceExpression`. A piece may instead carry **qualitative** analytic behaviour — a
`math:hasMonotonicity` (one of the open `math:MonotonicityKind` vocabulary) or a `math:hasBound` over a
`math:boundOnInterval` — so the classic split `f(x) = {x² for x < 0; e⁻ˣ for x ≥ 0}` is data (two pieces
over two intervals), never prose. Because a piecewise function is still a `math:Function`, it inherits the
domain/codomain frame gate; the piece machinery adds only the missing-piece and exactly-one-piece-domain
obligations. The qualitative analytic properties a piece carries are backed by real first-order laws in
[`MATHEMATICS-ANALYSIS-AND-GEOMETRY.md`](MATHEMATICS-ANALYSIS-AND-GEOMETRY.md).

## A worked example — an exact rational and its approximation

```ttl
ex:oneThird
    a math:RationalNumber ;
    math:inNumberSystem math:rationalNumbers ;
    math:isExact true .

ex:oneThirdDecimal
    a math:ApproximateValue ;
    math:approximates ex:oneThird ;
    math:numericDatatype xsd:double ;
    math:quantityValue "0.3333333333333333"^^xsd:double ;   # note: math:Quantity would frame this in a measurement
    math:approximationError "0.000001"^^xsd:decimal .
```

The exact rational and its `double` approximation are two objects. The numeric
absolute bound is conservative for this one-third evaluation; it is neither a
relative percentage nor an error-resource identifier. Declaring the record
executes no calculation and does not prove the bound. The canonical obligations
and broader diagnostic annotations are described in the
[approximation and constant diagnostic guide](../docs.md#approximation-and-constant-diagnostic-findings).

## Shape and lint gates

Catalogued in [`MATHEMATICS-CONFORMANCE.md`](MATHEMATICS-CONFORMANCE.md) (extending the gate matrix):
a number declares its system; an approximation names what it approximates and its error; a set is
extensional or intensional (not silently both); an intensional set's condition is a `logic:` formula,
not a string; a function declares domain and codomain; a complement names its ambient set.

## Competency questions

1. What number system does this number belong to, and is it exact or an approximation of what?
2. Is this set given extensionally or by a defining condition, and what is that condition as a
   `logic:` formula?
3. What are the domain, codomain, and image of this function, and is it injective/surjective/
   bijective?
4. What is the cardinality of this set?
5. Which named constants (π, e, …) appear, and what are their Wikidata/OEIS/DLMF anchors?
