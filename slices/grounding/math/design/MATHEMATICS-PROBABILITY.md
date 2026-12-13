<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Mathematics — The Probability Layer

[Grounding](../../README.md) · [Mathematics](../docs.md) · [Logic](../../logic/docs.md) · [Language](../../lang/docs.md)

> The **probability charter** of the GMEOW Mathematics design set: probability spaces, events,
> measures, random variables, distributions and their mandatory parameterization, the dependency
> models a probabilistic reasoning request points at, and the formal lowering into the `logic:`
> probability-model requirement. It makes precise the manifesto's thesis
> ([`MATHEMATICS.md`](MATHEMATICS.md)) that a probability is not a confidence score. It builds on the
> expression and object layers ([`MATHEMATICS-EXPRESSIONS.md`](MATHEMATICS-EXPRESSIONS.md)) and feeds
> the statistics layer ([`MATHEMATICS-STATISTICS.md`](MATHEMATICS-STATISTICS.md)); its gates are
> catalogued in [`MATHEMATICS-CONFORMANCE.md`](MATHEMATICS-CONFORMANCE.md) and its lossy lowerings in
> [`MATHEMATICS-PROJECTIONS.md`](MATHEMATICS-PROJECTIONS.md).
>
> **Reading this charter.** The declarative present tense is normative: "X is" means a conforming
> realization implements X, established by the slice's canonical `module.ttl` axioms and `logic:Constraint` records, competency queries, and the
> projection loss ledger.

## Purpose

The probability layer models probability-domain **objects**. It does **not** redefine probabilistic
reasoning semantics. `logic:` owns `logic:ProbabilityModel`, `logic:probabilityModel`,
`logic:FullIndependence`, `logic:DependencyModel`, `logic:JointOutcome`, `logic:jointProbability`,
and the hard distinction between probability, confidence, solver weight, and evidential support
([logical semantics](../../logic/design/LOGIC-SEMANTICS.md)). The mathematics slice names the probability spaces,
σ-algebras, events, measures, random variables, distributions, parameterizations, and dependency
models those reasoning semantics operate over, and it declares the lowering between the two (§ The
`logic:` seam).

## The probability space

Core classes: `math:ProbabilitySpace`, `math:SampleSpace`, `math:SigmaAlgebra`,
`math:ProbabilityEvent`, and `math:ProbabilityMeasure`.

Core properties: `math:sampleSpace`, `math:eventSigmaAlgebra`, `math:probabilityMeasure`,
`math:eventInSpace`, and `math:probabilityOfEvent`.

A probability space consists of a sample space Ω (`math:sampleSpace`), an
event σ-algebra ℱ (`math:eventSigmaAlgebra`) and a probability measure P
(`math:probabilityMeasure`). The [probability of an event](#probability-value-representation)
is a framed value. Require P(Ω) = 1, P(∅) = 0 and countable additivity on disjoint events.
See [Probability: Theory and Examples](https://services.math.duke.edu/~rtd/PTE/PTE5_011119.pdf)<!-- cite:math-probability-space -->.

A `math:ProbabilityEvent` names a measurable subset of outcomes. The link
`math:eventInSpace` situates it in the space with that event σ-algebra.
The [module](../module.ttl) separates this sense of event from `logic:Event`,
an occurrence in time. A forecast's set of rainy outcomes and the occurrence
of rain on a particular afternoon have different identities.

### Symbolic and generative spaces

A σ-algebra is rarely extensionally enumerable, so the space components may be **symbolic or
generative** rather than listed: `math:GeneratedSampleSpace` / `math:SymbolicSampleSpace`,
`math:BorelSigmaAlgebra` / `math:PowerSetSigmaAlgebra` / `math:ProductSigmaAlgebra`, and a
`math:MeasureDefinitionExpression` (an AST from the expression layer) that *defines* the measure
rather than tabulating it.

> **Gate (revised).** A `math:ProbabilitySpace` has a sample-space object, a σ-algebra object, and
> a measure object. Those objects **may be symbolic or generative**, but none may be **absent**. The
> gate requires presence and structural completeness, never impossible enumeration.

## Conditioning and independence

Core classes: `math:ConditionalProbability`, `math:IndependenceAssertion`, and
`math:ConditionalIndependenceAssertion`.

Core properties: `math:conditionalOn`, `math:independenceSubject`, `math:independentOf`,
`math:independentGiven`, `math:mutuallyIndependentSet`, and `math:independenceHoldsInModel`.

Conditional probability names *both* the event and the conditioning event or context
(`math:conditionalOn`). For an event B with P(B) > 0 the ratio
`P(A | B) = P(A ∩ B) / P(B)` defines the conditional event probability.
At P(B) = 0 that ratio is undefined. A conditional distribution given a random
variable needs its own version and conditioning context.

Independence is modeled explicitly and in three distinguishable states, because a reasoning engine
behaves very differently across them and must never infer marginal or conditional independence
from silence:

- **Marginal independence** — a marginal claim recorded as a `math:IndependenceAssertion` with
  `math:independenceSubject` and
  `math:independentOf` (or `math:mutuallyIndependentSet` for a joint set).
- **Conditional independence** — a `math:ConditionalIndependenceAssertion` adding
  `math:independentGiven` naming the conditioning set: *A ⫫ B | C*.
- **Not modeled** — the absence of any assertion, which is a real, distinct state and never read as
  independence.

Independence is a **modeler's claim from a vantage**, not a fact of the graph: an independence
assertion is standpoint-scoped (held by whoever asserted the model) and names the model it holds in
(`math:independenceHoldsInModel`), so "who claimed these independent, and in which model" is always
answerable.

## Random variables, distributions, and moments

Core classes: `math:RandomVariable`, `math:Distribution`, `math:DistributionFamily`,
`math:DistributionParameterization`, `math:DistributionParameter`,
`math:DistributionParameterRole`, `math:DistributionSupport`, `math:Moment`,
`math:ExpectedValue`, `math:Variance`, `math:Covariance`, and `math:Correlation`.

Core properties: `math:randomVariableDomain`, `math:randomVariableCodomain`,
`math:hasDistribution`, `math:distributionFamily`, `math:distributionParameterization`,
`math:hasDistributionParameter`, `math:parameterQuantity`, `math:parameterExpression`,
`math:parameterRole`, `math:hasSupport`, and `math:hasMoment`.

A random variable is a measurable map with a declared domain and codomain
(`math:randomVariableDomain`/`math:randomVariableCodomain`) and a probability-space or distribution
context. A distribution carries a support (`math:hasSupport`) and may have supplied,
mathematically well-defined moment or summary results (`math:hasMoment`, specialized as
`math:ExpectedValue`, `math:Variance`, `math:Covariance`, `math:Correlation`); those results are
quantity-valued objects, not literals. Their existence is not guaranteed for every distribution.

**Dimensional constraints are carried, not assumed.** A random variable over height and its
distribution's location parameter share height units; a variance parameter carries squared units; a
correlation is dimensionless. These dimensional relations are stated (via the observations spine's
reference frames and `math:quantityDimension` on parameter roles) so a mis-dimensioned parameter is
a caught error, not a silent one.

### Mandatory, correctly-factored parameterization

Distribution parameterization is **explicit and mandatory for a parametric law**, because many
families have several conventional forms and a bare family label silently hides which one is meant.
The canonical declaration guard is triggered by supplied `math:hasDistributionParameter` links;
a record with none does not thereby establish mathematical nonparametricity or complete
specification. For example, [R’s gamma distribution interface](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/GammaDist.html)<!-- cite:math-gamma-parameters -->
allows a rate or its reciprocal scale. Assigning the same positive number to
both roles generally changes the law. Use these four properties.

- `math:hasDistributionParameter` — Distribution → `math:DistributionParameter`.
- `math:parameterQuantity` — `math:DistributionParameter` → `math:Quantity` (a numeric parameter).
- `math:parameterExpression` — `math:DistributionParameter` → `math:MathematicalExpression` (a
  symbolic parameter).
- `math:parameterRole` — `math:DistributionParameter` → `math:DistributionParameterRole`.

Roles are **scoped by the parameterization**, so "scale" cannot silently mean standard deviation,
variance, rate, or precision across families:

```ttl
ex:normalMeanStddevParameterization
    a math:DistributionParameterization ;
    math:requiresParameterRole ex:normalMeanRole , ex:normalStddevRole .

ex:normalStddevRole
    a math:DistributionParameterRole ;
    math:roleWithinParameterization ex:normalMeanStddevParameterization ;
    math:requiresPositiveValue true ;
    math:quantityDimension ex:sameDimensionAsRandomVariable .

ex:normalDist1
    a math:Distribution ;
    math:distributionFamily math:normalDistributionFamily ;
    math:distributionParameterization ex:normalMeanStddevParameterization ;
    math:hasSupport math:realLineSupport ;
    math:hasDistributionParameter ex:normalMu , ex:normalSigma .

ex:normalMu
    a math:DistributionParameter ;
    math:parameterRole ex:normalMeanRole ;
    math:parameterQuantity ex:muQuantity .

ex:normalSigma
    a math:DistributionParameter ;
    math:parameterRole ex:normalStddevRole ;
    math:parameterQuantity ex:sigmaQuantity .
```

> **Hard-fail rules.**
>
> - A `math:Distribution` without a `math:DistributionFamily` is ill-formed.
> - A parametric `math:Distribution` without a `math:DistributionParameterization` is ill-formed.
> - A parameterization declares its required roles (`math:requiresParameterRole`).
> - A distribution supplies each required role exactly once (`math:parameterRole`), and each
>   parameter's quantity satisfies the role's positivity and dimension constraints.
> - Silent default parameterizations are forbidden.
> - Reparameterization is a **declared transform** (a `math:MathematicalExpression`), not a string
>   rewrite — the normal-by-variance form links to the normal-by-stddev form through an explicit
>   σ = √(σ²) transform, not by re-labelling.

## Probability value representation

Exact values retain their `math:RationalValue` numerator/denominator carrier.
`math:RationalProbabilityRangeConstraint` checks the unit interval with integer
sign comparisons: for positive denominators, zero ≤ numerator ≤ denominator;
for negative denominators, denominator ≤ numerator ≤ zero. Both signs are legal.
The existing rational owner rejects zero denominators and incomplete or mistyped
pairs. The same law projects to validation and native failure markers, without
division, decimal approximation or narrowing an integer to a machine word.
Rational exactness metadata, when supplied, is one boolean value; consumers
selecting an explicit exact branch can require true.

A probability value is a quantity/result object, never a bare literal, and a `math:ProbabilityValue`
is **always** in `[0, 1]`. Odds and log-odds are *not* probabilities; they are probability-scale
transforms and are modeled as their own kinds:

```text
math:ProbabilityValue          # always in [0,1]
math:OddsValue                 # finite odds [0, ∞), for 0 ≤ p < 1
math:LogOddsValue              # finite natural-log odds (-∞, ∞), for 0 < p < 1
math:ProbabilityScaleTransform # describes a scale change; declares its probability-side value
math:transformsToProbabilityValue
```

This keeps the `[0,1]` gate a genuine hard fail while still supporting lawful scales, and it prevents
the downstream bug where a consumer sees `math:ProbabilityValue` and (correctly) assumes a closed
unit interval, only to be handed a log-odds.

```ttl
ex:pRainTomorrow
    a math:Quantity , math:ProbabilityValue ;
    math:quantityValue "0.72"^^xsd:decimal ;
    math:hasDimension math:dimensionless ;
    gmeow:hasReferenceFrame ex:weatherForecastProbabilityFrame ;
    gmeow:isResultOf ex:forecastRun2026_07_03 .

ex:forecastRainEvent
    a math:ProbabilityEvent ;
    math:eventInSpace ex:tomorrowWeatherProbabilitySpace .

ex:forecastProbabilityObservation
    a gmeow:Observation ;
    gmeow:vantage ex:weatherModelV17 ;
    gmeow:observedFeature ex:forecastRainEvent ;
    gmeow:observationResult ex:pRainTomorrow ;
    gmeow:observationType gmeow:observationTypeDerived .
```

> **Gates.**
>
> - A `math:ProbabilityValue` lies in `[0, 1]`; odds/log-odds are `math:OddsValue`/
>   `math:LogOddsValue`, disjoint from `math:ProbabilityValue`.
> - Probability values name their probability frame or model.
> - Probability values are **never** inferred from confidence unless an explicit mapping is
>   declared — the `logic:` probability/confidence boundary is enforced here, not eroded.

## Dependency models and the `logic:` seam

Core classes: `math:FullIndependenceModel`, `math:JointProbabilityTable`,
`math:BayesianNetwork`, `math:FactorGraph`, `math:MarkovKernel`, `math:StochasticProcess`,
`math:PriorDistribution`, `math:LikelihoodFunction`, and `math:PosteriorDistribution`.

Core properties: `math:hasPrior`, `math:hasLikelihood`, `math:hasPosterior`, and
`math:dependencyGraph`.

The probability layer exposes objects that lower into the `logic:` probability-model requirement.
The lowering is a formal, preservation-judged map — not the soft "satisfy or project into" of a
first draft — so the implementation does not invent the seam ad hoc:

| Mathematics object | `logic:` target | Exact? | Required completeness gate |
|---|---|---|---|
| `math:FullIndependenceModel` | `logic:FullIndependence` | conditional on preserving the declared product model | complete named scope; declared mutual-independence assumption and marginal laws |
| `math:JointProbabilityTable` | `logic:DependencyModel` + `logic:JointOutcome` set | conditional | disjoint exhaustive outcome assignments; nonnegative masses summing to one; preserved table |
| `math:BayesianNetwork` | `logic:DependencyModel` (WMC factorization) | conditional | DAG; complete compatible conditional laws (CPTs for finite discrete variables); supported target representation |
| `math:FactorGraph` | `logic:DependencyModel` (weighted factor product) | conditional | finite nonnegative measurable factors; finite strictly positive normalizer over the declared base measure; preserved normalization semantics |
| `math:MarkovKernel` | `logic:GenericDependence` (stochastic transition) | conditional | declared measurable domain/codomain; probability measure at every source point; measurability in that point; preserved transition law |
| approximate model | bounded approximate result | no | explicit approximation/loss policy |

`math:StochasticProcess` describes an indexed random-variable family on a common probability
space; its class has no `math:probabilityModelLowering` declaration in the model-family table.
Generic processes need not be Markov, and their type alone supplies neither a transition-kernel
link nor an executed realization or supported `logic:` lowering.

The exactness column describes the obligations behind the declared `logic:preservationKind`
([`MATHEMATICS-CONFORMANCE.md`](MATHEMATICS-CONFORMANCE.md)). Class-level exactness declarations
record the intended family lowering, not a proof for every instance. The selected model and target
must satisfy their completeness and preservation obligations. An explicitly unnormalized factor
representation can be exact when it defines a valid law and retains its normalization semantics.
Invalid or unsupported models report incomplete, unsupported or not-evaluated; they do not
automatically become valid lossy models. A supported approximate lowering requires an explicit
validated approximation policy and a loss account.

The current native dependency checks inspect declared lowering links, graph and kernel endpoint
presence, named table-row presence and readable exact mass sums. They do not establish general
DAG or conditional-law completeness, kernel totality, exhaustive assignments or factor normalization.
The class-level lowering query exposes declarations, and the worked scene names graph and endpoint
resources without supplying complete edge, conditional-law or transition inventories. These are
structural declarations.

### Exact forecast inference

The [weather example](../examples/probability.ttl) supplies one executable
forecast. The math producer follows `forecastWorld` into its named
`graph/math-producers/probability-model` graph. It loads this graph as the
evaluation world, including the two `rdf:reifies` statements, and requires a
single `logic:probabilityModel` link to `rainSprinklerJoint`. The native query
explicitly selects that table and both facts. The answer must retain the
table IRI, its `math:JointProbabilityTable` class and a content digest.

The [native evaluator](../../logic/design/LOGIC-SEMANTICS.md#marginals-by-weighted-model-counting)
computes rain at `1/2`, sprinkler operation at `7/10` and their conjunction at
`3/10`. A second execution uses the same rules and the two computed marginals
with explicit full independence. Both individual marginals must stay unchanged
and the conjunction must be `7/20`. The producer
rejects an ambiguous selection, incomplete support, a failed evaluation or a
different exact result. The network and factor graph declarations in the
example supply no substitute for this table.

### Bayesian updates and diagnostics

The Bayesian update chain is first-class: `math:PriorDistribution`, `math:LikelihoodFunction`, and
`math:PosteriorDistribution` carry distinct roles linked by
`math:hasPrior`/`math:hasLikelihood`/`math:hasPosterior`. A likelihood holds observed data fixed while
the parameter varies and uses the model's mass or density relative to its stated observation measure;
it is not a distribution over that parameter. In the ordinary likelihood construction, the posterior
reweights the prior and requires finite strictly positive normalizing evidence. Missing or invalid
evidence does not license a default posterior. A posterior from one update may serve as a later
prior; role distinctions do not impose resource inequality across updates.

Preserve the actual prior, likelihood, data and model context supplied by the source. The worked
scene names these roles but supplies no realized likelihood expression, structured observed-data
link, parameter values or executed update. Where sampling is declared, `math:PosteriorSample`,
`math:MCMCRun` (a `gmeow:Activity`) and the chain diagnostics `math:ChainDiagnostic`,
`math:EffectiveSampleSize`, `math:RHat` and `math:DivergenceDiagnostic` record sampling roles and
evidence. Record which diagnostic and estimator were used. Traditional and
rank-normalized R-hat can behave differently for chains with unequal variances.
See the [diagnostic study](https://arxiv.org/pdf/1903.08008)<!-- cite:math-mcmc-diagnostics -->.
A diagnostic declaration alone cannot certify inference quality.

> A probabilistic reasoning request that references probabilistic facts points at an explicit
> probability-model object with a declared `logic:` lowering. If the model is absent, structurally
> incomplete, or its lowering undeclared, the engine reports unsupported / not-evaluated rather than
> assuming independence.

## Shape and lint gates

The probability gates are catalogued with their gate kinds and failure classes in
[`MATHEMATICS-CONFORMANCE.md`](MATHEMATICS-CONFORMANCE.md). In summary: probability values in
`[0, 1]` (odds/log-odds disjoint); values not inferred from confidence; probability spaces
structurally complete (symbolic allowed); random variables scoped with dimensions; distributions
carry family and parameterization with each required role supplied exactly once under its
constraints; conditional and conditional-independence assertions name their conditioning set;
dependency-model declarations structurally complete; and every reasoning-facing model declaring its
`logic:` lowering.

## Competency questions

The probability layer is accepted only when it can answer these structurally:

1. What probability space does this probability value belong to, and is its σ-algebra extensional or
   symbolic?
2. What event (set of outcomes, not occurrence) is this probability about?
3. What random variable and distribution underlie this statement, and are their dimensions
   consistent?
4. Which distribution parameterization is being used, and which role does each parameter fill?
5. Are two events asserted independent, conditionally independent (given what), or not modeled — and
   who asserted it, in which model?
6. What explicit probability model is available for a given probabilistic reasoning request, and
   what is its `logic:` lowering and preservation?
7. Which claims attempted to use confidence as probability without an explicit declared mapping?
