<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Mathematics — Analysis, Topology, and Geometry

[Grounding](../../README.md) · [Mathematics](../docs.md) · [Logic](../../logic/docs.md) · [Language](../../lang/docs.md)

The [mathematics guide](../docs.md) identifies what the examples exercise.
This charter distinguishes definitions, declared laws, finite checks and claims
outside the selected reasoning profile. A `logic:SecondOrder` boundary describes
that representation. It gives no general impossibility theorem about alternative
first-order languages.

## Purpose

Calculus, topology, and geometry share one discipline in GMEOW: **the objects of the continuous are
structured, not evocative.** A derivative is an operator application, not the string "dy/dx"; a
manifold declares its dimension and structure kind, not merely the label "manifold"; a complement
names its ambient space and its complement-semantics. Ambiguity in the continuous is where silent
error hides, so this charter hard-fails on it.

## Calculus and analysis

Core classes: `math:Limit`, `math:LimitResult`, `math:LimitOutcome`, `math:Derivative`,
`math:PartialDerivative`, `math:DifferentialOperator`, `math:Integral` (from the measure charter),
`math:Series`, `math:Sequence`, `math:Convergence`, and `math:SpecialFunction`.

Core properties: `math:limitOf`, `math:limitPoint`, `math:hasLimitResult`, `math:limitOutcome`,
`math:limitResultValue`, `math:derivativeOf`, `math:withRespectToVariable`, `math:derivativeOrder`,
`math:seriesTerm`, `math:hasConvergence`, `math:convergesTo`, and `math:convergenceMode`.

Calculus expressions for `d/dx`, `∂`, `∫`, `∑`, and `lim` use `math:BindingExpression` to bind a
variable over an indexed body AST. Name the operation through `math:operator`
([`MATHEMATICS-EXPRESSIONS.md`](MATHEMATICS-EXPRESSIONS.md)). A `math:Derivative` names what it
differentiates, with respect to which variable, at which order; a `math:Limit` names its expression,
its limit point, and — where it matters — the direction/mode; a `math:Series` and `math:Sequence`
carry `math:Convergence` with its mode (pointwise, uniform, in-measure, …). Special-function correspondences include link-only **DLMF** chapter locators, supplied Wikidata
links, and a related OpenMath `transc1` dictionary-page link for the class; they do not supply
individual OpenMath symbol mappings or analytic evaluation.

The indexed `math:besselJ` and `math:besselY` resources are curried integer-order families: each
takes an order in `math:integers` and returns a member function. Their codomains are the all-map
`math:besselJMemberFunctionSpace` and `math:besselYMemberFunctionSpace`, respectively, each a
`math:FunctionSpace` and `math:SetBuilderExpression` with a realized membership condition and a
separately bound membership-equivalence law. J members map `math:realNumbers` to `math:realNumbers`;
Y members map the fully framed open interval `math:besselPositiveRealArguments`, (0,+∞), to
`math:realNumbers`. The family resources are `math:Function` maps; selected members are
`math:SpecialFunction` maps. Two applications of `math:functionValueRel` retain the order selection
and the selected member application as distinct steps. The conditional family-frame laws require
the member frame for an established integer-order selection and real output membership for an
established in-domain application. They do not establish existence or uniqueness of selections or
outputs, uniquely characterize Bessel analytic values, or implement evaluation. Intended totality
belongs to the existing `math:Function` meaning on each declared domain; the forward implications
are not proofs of that totality.

For an independent domain check, [DLMF §10.2(ii)](https://dlmf.nist.gov/10.2)<!-- cite:math-bessel-domain -->
distinguishes the principal branches of the Bessel functions and the exceptional
integer orders. A chapter-level match cannot choose a branch.

Records typed `math:Series` or `math:Sequence` require a supplied `math:Convergence` record
linked through `math:hasConvergence`, naming its target and mode. This mandatory frame restricts admitted source records; it does
not prove that every mathematical sequence or series converges. An unknown or divergent case
without a supported convergence assertion does not meet this contract: retain the unresolved input
and report the missing supported frame rather than inventing a target or mode, removing its source
type, or dropping the input.

Where a limit's **evaluated result** matters — not just the limit expression, but *what it runs to* —
a `math:Limit` carries a structured `math:LimitResult` through `math:hasLimitResult`. The result is a
first-class object, never a bare literal: it names its `math:limitOutcome` (one of the four
`math:LimitOutcome` individuals `math:convergesFinitely`, `math:divergesToPositiveInfinity`,
`math:divergesToNegativeInfinity`, `math:divergesWithoutLimit`) and, where the outcome has one, its
`math:limitResultValue`. The value **agrees with the outcome** by construction: a convergent result
carries a finite literal; a result diverging to a pole carries `math:PositiveInfinity` or
`math:NegativeInfinity` (the same signed extended-real points an
`math:extendedRealValue` ranges over, which is why `math:limitResultValue` is an honest `rdf:Property`
spanning literal and pole); a result diverging without a limit — an oscillating `sin(1/x)` at `0` —
carries no value at all, because there is no point of `ℝ̄` to name. The result is **optional** on a
limit (a limit may still carry only its expression, point, and mode), but once stated it says which of
convergence or the three modes of divergence the limit is, so `lim = ∞` is never a silent overload of a
finite value. A result missing its outcome, or carrying a value that disagrees with it, is ill-formed
(`math:UnderspecifiedLimitResult`). This is where a grounding layer
becomes analysis: differential operators act on function spaces
([`MATHEMATICS-NUMBERS-AND-SETS.md`](MATHEMATICS-NUMBERS-AND-SETS.md)), and integration is the measure
charter's operator.

The **qualitative analytic properties** a function or a `math:FunctionPiece`
([`MATHEMATICS-NUMBERS-AND-SETS.md`](MATHEMATICS-NUMBERS-AND-SETS.md)) carries — its monotonicity,
non-affinity, convexity, and boundedness — are each backed by a **real first-order `logic:Formula`
defining law**, exactly as continuity and connectedness are, and never by a bare flag. Monotonicity is an
open vocabulary of `math:MonotonicityKind` individuals (`math:strictlyIncreasing`, `math:strictlyDecreasing`,
`math:nonIncreasing`, `math:nonDecreasing`, `math:constant`), each resolving through `math:definingLaw` to a
law over the reified real/value signature: `math:strictMonotonicityLaw` states `x < y ⇒ f(x) > f(y)`,
`math:strictIncreaseLaw` its order-preserving mirror, and the weak/constant laws their `≥`/`≤`/`=`
counterparts. The remaining analytic properties are an open `math:AnalyticProperty` vocabulary a function
declares through `math:hasAnalyticProperty`: `math:nonAffinity` is backed by `math:nonAffinityLaw`, which
**existentially witnesses** a collinearity failure (three graph points, one over an interior point of a
chord, off the line) using `logic:exists`/`logic:not` exactly as `math:connectednessLaw` does;
`math:boundedness` is backed by `math:boundednessLaw` — the near-zero plateau's defining **value** property
`|f(x)| ≤ ε` over a declared `math:boundOnInterval`, distinct from measure dominance over an integral.
For a convex domain the full convexity inequality is
`f(λx + (1−λ)y) ≤ λf(x) + (1−λ)f(y)` for every real λ in [0, 1].
See [Convex Optimization, §3.1.1](https://web.stanford.edu/~boyd/cvxbook/bv_cvxbook.pdf)<!-- cite:math-convexity -->.
Quantifying over individual real weights is first-order in a language with
the relevant field operations and function. The [authored law](../module.ttl)
`math:convexityLaw` uses `math:midpointRel` for the midpoint case.
Iterating it covers dyadic weights. Extending the inequality to all weights
by taking limits requires a regularity argument, for instance continuity on
the segment. A relation name alone does not supply its arithmetic semantics.

**Smoothness** means continuous derivatives of all orders. Real analyticity
also requires local agreement with a convergent power series. For example,
extending exp(−1/x²) by zero at zero yields a smooth function with every
derivative zero there, yet the function is positive away from zero. Compare
[mathlib’s differentiability parameters](https://leanprover-community.github.io/mathlib4_docs/Mathlib/Analysis/Calculus/ContDiff/Defs.html)<!-- cite:math-smoothness -->.
`math:smoothness` points to `math:smoothnessBoundary` via `math:definingLaw`.
It carries `logic:Unsupported` in this profile. Each monotonicity or analytic
property requires a law or an explicit boundary (`math:UnbackedAnalyticProperty`).

## Topology

Core classes: `math:TopologicalSpace` (from the object layer), `math:OpenSet`, `math:ClosedSet`,
`math:Neighbourhood`, `math:ContinuousMap`, `math:Homeomorphism`, `math:CompactSpace`,
`math:ConnectedSpace`, `math:Homotopy`, and `math:HomologyGroup`.

Core properties: `math:hasOpenSet`, `math:isContinuous`, `math:separationAxiom`, `math:isCompact`,
`math:isConnected`, and `math:homotopyEquivalentTo`.

A `math:TopologicalSpace` is given by its open sets (or a basis); continuity is a declared property of
a map (preimages of open sets are open), not an assumption; connectedness and the T0–T4 separation
axioms are first-class and each backed by a real first-order `logic:Formula` defining law
(`math:connectednessLaw`, `math:t0SeparationLaw` … `math:normalitySeparationLaw`), mirroring
`math:continuityLaw`. Compactness requires a finite subcover of each open cover.
The selected signature records that obligation as `math:compactnessBoundary`.
The [algebra charter](MATHEMATICS-ALGEBRA.md) supplies the abelian group
structure of `math:HomologyGroup`.

### Graded cells and incidence

Beneath every complex, filtration, and cellular sheaf sits the graded cell. A `math:Cell` is one
building block of a `math:CellComplex` — a 0-cell vertex, a 1-cell edge, a 2-cell face — and it carries
its grade *n* through the single canonical `math:cellDimension` (a `math:NaturalNumber`; "grade" is a
label synonym, never a second `math:grade` property). A cell whose dimension is left implicit is
ill-formed (`math:IncompleteCell`), because an undimensioned cell cannot sit in the graded boundary
chain. Cells relate through two distinct surfaces. `math:incidentTo` is the **unsigned** codimension-1
face relation (Cell → Cell) that the boundary operator runs over; it is the load-bearing relation for the
boundary-square-zero law (∂∘∂ = 0), which a downstream constraint predicates over it. The
**signed** boundary coefficient is reified as a `math:CellIncidence`, which names its coface
(`math:incidenceCoface`), its codimension-1 face (`math:incidenceFace`), and the exact orientation sign
±1 (`math:incidenceSign`, an `xsd:integer`, never a decimal) — one inspectable entry of the signed
incidence matrix. A `math:CellIncidence` missing any of the three is ill-formed
(`math:UnorientedIncidence`). Orientation itself is the open `math:CellOrientation` vocabulary
(`math:positivelyOriented`, `math:negativelyOriented`), attached to a cell through `math:orientation`
as a separate vocabulary. A cell's orientation differs from the numeric
`math:incidenceSign`. This surface covers the **presence** of the boundary signs; their **coherence**
— that composing incidences makes the twice-applied boundary vanish — is a separate law, not this frame.
The worked triangle in `examples/graded-cell-complex.ttl` demonstrates the whole surface as the oriented
2-simplex whose boundary is ∂(faceABC) = +edgeAB + edgeBC − edgeAC.

### Chain and cochain complexes — the square-zero laws and their adjunction

The signed incidence surface carries the boundary *data*; on top of it sit the boundary *elements* and
the ∂∘∂ = 0 / δ∘δ = 0 *coherence* laws. A `math:Chain` is a graded signed combination of same-dimension
cells (naming its `math:ChainComplex` through `math:chainOf`); a `math:Cycle` (⊑ `math:Chain`) is a chain
in the kernel of ∂, a `math:Boundary` (⊑ `math:Chain`) a chain in its image. Because ∂∘∂ = 0 every
boundary is a cycle, and the `math:HomologyGroup` is the quotient **H = Z/B** — the cycles modulo the
boundaries. The dual, degree-raising side mints `math:Cochain` / `math:Cocycle` / `math:Coboundary` and a
`math:CochainComplex` (naming its `math:cochainCoboundary`, else `math:IncompleteCochainComplex`).

**The square-zero law is enforced in two genuinely distinct layers, and the split is an honest
mathematical distinction, not a scope dodge.**

- **The regular/simplicial reasoning-form law.** `math:boundarySquareZeroLaw` is a first-order
  `logic:Formula` (a sibling of `math:filtrationMonotonicityLaw`) stating the **combinatorial diamond with
  a fixed-point-free involution**: for every codimension-2 pair (coface *c*, far-face *a*) reached through
  two intermediate faces *b*, *b′* whose incidence-sign products are opposite (`math:oppositeIncidenceProductRel`),
  those faces are a **cancelling pair** (`math:cancellingPairRel`). In a simplex,
  removing two vertices leaves exactly two choices for which vertex to remove
  first. `math:coboundarySquareZeroLaw` is the
  degree-raising transpose (over `math:cofaceRel`, deriving `math:coCancellingPairRel`). Both are
  Horn-derivable, so the native `gmeow:reasoningLogic` competency lane *fires* them over the worked triangle
  in `examples/chain-complex.ttl` and reads back the derived cancelling pair — the law is a live entailment
  consumer, not prose. The regular/simplicial enforcement is the cross-node ∀→∃ constraint
  `math:BoundarySquareZeroConstraint` (scoped to `math:SimplicialComplex`) /
  `math:CoboundarySquareZeroConstraint` (scoped to `math:CochainComplex`): every codim-2 composition path
  must have a distinct partner face, else `math:BrokenBoundarySquareZero` / `math:BrokenCoboundarySquareZero`.
  This constraint is the **combinatorial** completeness check over the unsigned `math:incidentTo` relation
  and deliberately does **not** read `math:incidenceSign`: a plain `logic:Constraint` lowers to a
  triple-pattern `sh:SPARQLConstraint` that cannot compute a sign product, so an `oppositeProduct` atom here
  would be a vacuous always-satisfied pattern. Under the induced orientation the diamond lemma makes the two
  faces' ±1 coefficients cancel automatically, so partner-completeness **is** ∂∘∂ = 0 there; the explicit
  signed arithmetic (required the moment a complex carries reified `math:CellIncidence` records, simplicial or
  not) is owned entirely by `math:GeneralBoundarySquareZeroConstraint` below, whose `onClass math:Cell` scope
  also covers signed simplicial complexes. The two layers compose: a signed simplicial diamond that is
  combinatorially complete yet sign-non-cancelling passes this constraint but is caught by the general SUM = 0
  constraint (`tests/counter-examples/simplicial-signed-noncancelling-diamond.ttl`).

- **Signed sums over a supplied graph.** For each coface c and codimension-two
  face a, sum `[c:b]·[b:a]` over intermediate cells b. Merely finding an opposite
  sign for each contribution fails on the multiset {+1,+1,−1}. The
  `math:GeneralBoundarySquareZeroConstraint` join groups the two-leg products
  by c and a, and rejects a nonzero sum. This checks the supplied incidences.
  It cannot establish that none were omitted.

  For a general CW complex the coefficients can be arbitrary integer degrees.
  A single sign per incidence cannot encode them all. See
  [Algebraic Topology, §§2.2 and 3.1](https://pi.math.cornell.edu/~hatcher/AT/AT.pdf)<!-- cite:math-cellular-coefficients -->.
  The sign profile therefore needs an independent argument for coverage of a
  particular cell decomposition.
- **Construction beyond the supplied graph.** `math:cellBoundarySumBoundary`
  records the profile limit on the universal sum law. The slice also distinguishes
  the relation `z₁ ~ z₂ ⇔ z₁ − z₂ ∈ B` in `math:homologyQuotientLaw` from
  constructing Z/B with well-defined group operations (`math:homologyQuotientBoundary`).

**The adjunction.** `math:boundaryCoboundaryAdjunctionLaw` states δ = ∂\* — the coboundary matrix is the
transpose of the boundary matrix, so a boundary `math:CellIncidence` and its `math:adjointIncidence`
transpose carry **equal** signs; `math:BoundaryCoboundaryAdjunctionConstraint` fires
`math:BrokenBoundaryCoboundaryAdjunction` when they disagree. The transpose
describes the dual map in dual bases. Identifying that matrix with a Hilbert-space
adjoint requires compatible inner products and, over ℂ, conjugation.

For a finite complex with constant field coefficients, degree-k cohomology is
naturally dual to degree-k homology. Their finite dimensions agree. Treat
`math:constantSheafRecoversHomologyLaw` and `math:recoversHomology` as
degree-matched comparisons, without identifying chains with cochains. The
[filled triangle](../tests/conformance-fixtures/chain-complex-square-zero-complete.ttl)
has a boundary cycle that bounds the face. Its class is zero in H₁ and H¹
also vanishes.

### Persistent homology — filtrations, lifetimes, and stability

Core classes: `math:CellComplex`, `math:SimplicialComplex`, `math:VietorisRipsComplex`,
`math:CechComplex`, `math:AlphaComplex`, `math:Filtration`, `math:FiltrationStage`,
`math:PersistentHomology`, `math:PersistenceDiagram`, `math:PersistenceBarcode`,
`math:PersistenceLandscape`, `math:BettiSummary`, `math:MapperConstruction`,
`math:MultiparameterPersistence`, `math:ZigzagPersistence`, and `math:PersistenceLifetime`. The
persistence **objects** (distinct from the activities above) are `math:MultiparameterFiltration`,
`math:PersistenceModule`, `math:PersistenceMorphism`, `math:ZigzagDiagram`, and the open
`math:ArrowDirection` vocabulary.

Core properties: `math:hasFiltrationStage`, `math:filtrationThreshold`, `math:stageStructure`, `math:topologicalCarrier`,
`math:filtrationIndexKind`, `math:filtrationAmbient`, `math:overFiltration`, `math:persistenceFeature`,
`math:bornAt`, and `math:diesAt`; for the persistence objects, `math:filtrationIndexPoset`,
`math:multiIndex`, `math:moduleIndex`, `math:structureMap`, `math:morphismSource`,
`math:morphismTarget`, `math:zigzagArrow`, and `math:arrowDirection`.

A `math:Filtration` is a monotone family indexed by a real-valued threshold.
Each stage pairs a `math:filtrationThreshold` with its `math:stageStructure`,
a `math:TopologicalSpace`. A space can disclose at most one set of points
through `math:topologicalCarrier`. Given a `math:thresholdOrderRel` fact
recording ε₁ ≤ ε₂ between the stages' thresholds,
`math:filtrationMonotonicityLaw` binds both carriers and entails
`math:subsetOf` from the first set to the second. This is non-strict set
inclusion. Topology and simplicial face incidence are separate data.

`math:FiltrationStageCarrierConstraint` checks for a `math:Set` carrier on
each supplied stage structure of a declared scalar `math:Filtration`.
The shared stage frame requires an index and a structure. Multiparameter
filtrations use that frame without a carrier obligation. The
[calibrated persistence fixture](../tests/conformance-fixtures/persistence-calibrated-embedding.ttl)
declares four spaces and an inclusion chain between their point sets.

A `math:PersistenceLifetime` records a birth–death interval for a topological
feature. It requires exactly one filtration (`math:overFiltration`), feature
(`math:persistenceFeature`), birth threshold (`math:bornAt`) and death value
(`math:diesAt`). Its persistence is death − birth for finite endpoints. An
essential interval uses `math:PositiveInfinity` as its death. Survival through
the last observed stage of a truncated run leaves essentiality undetermined.

The [bottleneck stability theorem](https://doi.org/10.1007/s00454-006-1276-5)<!-- cite:math-persistence-stability -->
concerns two continuous tame real-valued functions f and g on the same
triangulable space. In a common degree the bottleneck distance between their
diagrams is at most ‖f − g‖∞. The slice names the theorem
`math:bottleneckStabilityTheorem` under `math:computationalTopologyTheory`.

For a matched pair of finite intervals whose endpoints differ by at most δ,
the triangle inequality bounds the difference of their lengths by 2δ.
A match to the diagonal need not identify a surviving feature. The theorem
alone supplies no Wasserstein bound, signal classification or probability of
semantic truth. A [confidence claim](MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md)
requires a separate interpretation policy and evidence.

`math:PersistentHomology` is the shared class for the analysis activities.
Each activity names its mathematical input through `math:analysisInput`.
`math:ScalarPersistentHomology` names exactly one scalar filtration through
`math:overFiltration` and reports at least one persistence diagram through
`math:analysisOutput`. A persistence lifetime also uses `math:overFiltration`
to name its scalar filtration.

#### Multiparameter and zigzag persistence — the OBJECTS, distinct from the ACTIVITIES

`math:MultiparameterPersistence` names one `math:MultiparameterFiltration`
as input and at least one `math:PersistenceModule` as output.
`math:ZigzagPersistence` names one `math:ZigzagDiagram` as input and at least
one `math:PersistenceBarcode` as output. Both are specializations of
`math:PersistentHomology`. Each uses the same input and output predicates as
the scalar activity, with the requirements of its own index structure.

The mathematical objects each activity uses have separate frames:

- **`math:MultiparameterFiltration`** (`⊑ math:MathematicalObject`) — a filtration indexed by a
  **poset of dimension ≥ 2** (`math:filtrationIndexPoset`), not a single real line. It reuses the
  existing `math:FiltrationStage` / `math:hasFiltrationStage`, but each stage carries a
  `math:multiIndex` — a `math:Vector` of coordinates in the parameter poset — **rather than** the
  single real `math:filtrationThreshold` a one-parameter stage carries.
- **`math:PersistenceModule`** (`⊑ math:MathematicalObject , math:Functor`) — the **algebraic**
  object: the functor *P*: (index poset as a category) → Vect, naming its index through
  `math:moduleIndex` and its comparable-pair transition maps through `math:structureMap`. It reuses
  the shipped `math:Functor` grounding (**L1 reuse** — a persistence module *is* a functor on its
  index poset), so no parallel category-theory structure is minted. It is held
  `owl:disjointWith math:PersistenceLifetime`: the whole functor versus one feature's decorated bar.
- **`math:PersistenceMorphism`** (`⊑ math:Morphism`) — a map of persistence modules,
  naming both endpoints through `math:morphismSource` / `math:morphismTarget`.
- **`math:ZigzagDiagram`** (`⊑ math:MathematicalObject`) — a sequence whose structure maps
  (`math:zigzagArrow`) may point forward or backward, each declaring its `math:arrowDirection` over
  the open `math:ArrowDirection` vocabulary (`math:forwardArrow` / `math:backwardArrow`), minted like
  `math:CellOrientation`.

The declared frames and index evidence have separate checks.

- `math:CollapsedMultiparameterFiltration` addresses stages lacking a
  `math:multiIndex`. `math:DegenerateZigzagDiagram` addresses a missing
  `math:backwardArrow` in the selected profile.
- For two or more declared stages, `math:MultiparameterFunctionalDependenceConstraint`
  requires one pair of coordinate positions with a fixed-coordinate witness
  in each direction. A stage pair holding the first position fixed and varying
  the second refutes dependence in that direction. A possibly different
  stage pair must hold the second position fixed while varying the first.
  The check compares position indices by integer value and component values
  by node identity. Failure raises
  `math:DiagonalDegenerateFiltration`.

The [grid example](../examples/multiparameter-filtration-grid-complete.ttl)
includes a stage at (2, 2), integer position indices with different lexical
forms, and a filtration with an extra coordinate that duplicates an earlier
one. Both filtrations supply a qualifying pair of positions.
A single declared stage supplies no cross-stage evidence. When a witness is
missing from a sample, more stages may supply it.
`math:multiparameterDependenceBoundary` records the limit.

`math:IncompleteMultiparameterFiltration`, `math:IncompletePersistenceModule`
and `math:IncompletePersistenceMorphism` identify missing frames. The disjointness
of module and lifetime addresses a separate error (`math:PersistenceModuleLifetimeConflation`).

[The Theory of Multidimensional Persistence](https://doi.org/10.1007/s00454-009-9176-0)<!-- cite:math-multiparameter-invariants -->
establishes the limitation on a barcode-like complete discrete invariant in the
multidimensional setting it studies. Its completeness result for the rank
invariant concerns one dimension. The GMEOW boundary
`math:multiparameterInvariantBoundary` does not rule out finite presentations
of particular modules or useful summaries for restricted families.

### Cellular sheaves and Hodge structure

A `math:CellularSheaf` declares its base `math:CellComplex`, its `math:SheafStalk`s, and the
`math:SheafRestrictionMap`s transporting data along incidences; sections, cohomology, sheaf
Laplacians, and Hodge decomposition are separate reusable structures. `math:HodgeDecomposition`
names harmonic, exact, and coexact components rather than treating those readings as intrinsic
labels on a vector. A sheaf without a base, stalk, or restriction map is structurally incomplete.

For the finite-dimensional setting, use the cellular sheaf, global section
and Hodge decomposition in
[Toward a Spectral Theory of Cellular Sheaves](https://arxiv.org/pdf/1808.01513)<!-- cite:math-cellular-sheaves -->.
Specify the inner products needed to form adjoints. In the real unweighted
case take the oriented cell basis to be orthonormal.

- `math:CombinatorialLaplacian` records the carrier complex, degree k,
  upper and lower boundary operators for `Lₖ = ∂ₖ₊₁∂ₖ₊₁* + ∂ₖ*∂ₖ`.
  Missing roles give `math:IncompleteCombinatorialLaplacian`.
- `math:SheafLaplacian` uses the sheaf coboundary and its adjoint. Constant
  one-dimensional stalks, identity restrictions and compatible bases recover
  the ordinary combinatorial calculation.
- `math:HodgeLaplacian` names the broader construction. In the finite
  Hilbert complex, the harmonic space represents cohomology. In the constant
  real case its dimension gives the corresponding Betti number.

#### Global versus local sections — the H¹ gluing obstruction

Sections carry a scope. A `math:GlobalSection` is a section over the **entire** base
(`math:sectionRegion` = the sheaf's `math:sheafBaseComplex`) whose stalk values restrict
**consistently** along every `math:SheafRestrictionMap` — it is an element of the degree-zero
sheaf cohomology H⁰(X; F). A `math:LocalSection` is a section over a **proper subcomplex** only;
it is the local datum whose compatibility with its neighbours gluing must reconcile. Both name
their carrier through `math:overSheaf` and their region through `math:sectionRegion`, so
global-versus-local scope is inspectable rather than implied.

For a cover, compatible local sections agree on overlaps and glue uniquely.
A mismatch refutes compatibility of the supplied values. It need not give
a nonzero H¹ class. Indeed, differences of a specified family of additive
local sections form a Čech coboundary. A claim of a nontrivial obstruction
requires the relevant lifting problem, a cocycle and evidence that its
class survives modulo coboundaries. A `math:GluingObstruction` link names
the sheaf concerned. The two checks below address the supplied data.

- `math:MisscopedSectionConstraint` (a cross-node equality, lowered to a SHACL `sh:sparql`
  constraint) forbids conflating the two scopes — a section typed `math:GlobalSection` whose
  `math:sectionRegion` is a proper subcomplex rather than the whole base is misscoped
  (`math:MisscopedSection`).
- `math:SectionGluingConsistencyConstraint` (a **per-restriction-map** equality in the style of
  `math:BoundaryCoboundaryAdjunctionConstraint`, never an aggregation) makes the H¹ obstruction
  bite at the correct cellular-sheaf semantics — **restriction(sourceValue) = targetValue**, not raw
  equality of the two endpoint stalk values. A `math:SheafRestrictionMap`'s transport ACTION is
  reified per declared value through `math:RestrictionImage` (`math:imageSourceValue` /
  `math:imageTargetValue`, named from the map through `math:restrictionImage`), exactly as
  `math:CellIncidence` reifies one signed boundary coefficient. The constraint applies the map to the
  exact integer `math:stalkValue` at its `math:sourceObject` stalk — by joining against the matching
  `math:RestrictionImage` — and requires the resulting transported value to agree with the
  `math:stalkValue` at its `math:targetObject` stalk. Raw source/target agreement is only the
  IDENTITY-map special case (a `math:ConstantSheaf`'s restriction maps); a non-identity map (a scale,
  a sign flip, a projection) legitimately sends its source to a different value, and the corrected
  check verifies that transported value against the target rather than the untransported source. A
  single map whose transported value disagrees with the declared target witnesses that the local data
  are incompatible (`math:SectionGluingInconsistency`). With missing stalk values
  or no matching `math:RestrictionImage`, the comparison has no witness.
  Absence of a reported mismatch then gives no proof that a section exists.

The frame gates keep the surface honest: a global section must name its `math:overSheaf` and
`math:sectionRegion` (`math:IncompleteGlobalSection`), a local section must anchor to a sheaf that
declares actual stalk/restriction semantics (`math:IncompleteSheafSection`) so bare "the sections
disagree" claims are unauthorable, and an obstruction must name the sheaf it obstructs
(`math:UnanchoredGluingObstruction`). Even a verified global section is a
mathematical result. A claim about the source domain needs separate evidence.

### Connections and holonomy

In the [discrete example](../examples/holonomy.ttl), a `math:Connection`
names its base through `math:connectionOn` or the more specific
`math:connectionOfSheaf`. A `math:ParallelTransport` names its connection
and a path. A `math:Holonomy` names a loop and a connection. Check each
map's direction, source and target before forming the composite. A sheaf
restriction can be noninvertible. Traversing an incidence in reverse therefore
requires additional transport data.

The `math:FlatConnection` record requires a `math:transportCochain` typed as
a `math:Cocycle`. This is a local modeling convention. It cannot by itself
establish geometric flatness or evaluate the loop composite. Missing bases,
paths or loop frames correspond to `math:IncompleteConnection`,
`math:IncompleteParallelTransport` and `math:IncompleteHolonomy`.

The geometric case distinguishes restricted holonomy from transport around
arbitrary loops. See [Holonomy groups in riemannian geometry](https://arxiv.org/pdf/1206.3170)<!-- cite:math-geometric-holonomy -->.
A flat connection can have nontrivial holonomy on a noncontractible loop.
For instance, identify the ends of a trivial line bundle over an interval by
a sign reversal. Constant local transport around the resulting circle returns
a vector with opposite sign. A nonidentity loop alone cannot establish nonzero
curvature. `math:holonomyCurvatureBoundary` records the unsupported general
curvature calculation.

### Hamiltonian systems

A `math:HamiltonianSystem` is framed by exactly one smooth state space, symplectic form,
Hamiltonian function, and generated flow. These roles are explicit because a scalar field or flow
alone does not determine the symplectic dynamical system. The frame is mathematical; a physical
interpretation of the Hamiltonian remains a downstream, vantage-bearing claim.

## Differential geometry and manifolds

Core classes: `math:Manifold`, `math:SmoothManifold`, `math:ComplexManifold`,
`math:RiemannianManifold`, `math:LorentzianManifold`, `math:Chart`, `math:Atlas`,
`math:CoordinateMap`, `math:TangentSpace`, `math:TensorField`, `math:MetricTensor`, and
`math:Complement`.

Core properties: `math:manifoldDimension`, `math:manifoldStructureKind`, `math:hasChart`,
`math:chartDomain`, `math:coordinateMap`, `math:targetCoordinateSpace`, `math:metricTensor`,
`math:tensorFieldOn`, `math:ambientSpace`, and `math:complementSemantics`.

A `math:Manifold` declares its **dimension** and its **structure kind** (topological, smooth, complex,
Riemannian, Lorentzian) — a manifold without both is ill-formed. A `math:Chart` names its domain,
coordinate map, and target coordinate space; a `math:Atlas` is a covering family of charts. A
`math:MetricTensor` (Riemannian or **Lorentzian**) is a `math:TensorField`; the Lorentzian metric is
the math object a physics slice needs for spacetime, and it stays here on the **math** side of the
boundary.

> **Hard rule — named complements.** A `math:Complement` names its `math:ambientSpace` and its
> `math:complementSemantics` (set-theoretic, orthogonal, complex-linear, topological, or
> quotient/cokernel). "The complement of X" without an ambient space and a complement-semantics is
> ill-formed — the flagship-adjacent KG example's "complex complement" is exactly this hazard, and
> the gate forbids it (`math:UnqualifiedComplement`,
> [`MATHEMATICS-CONFORMANCE.md`](MATHEMATICS-CONFORMANCE.md)). The orthogonal-complement case is
> realized in [`MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md`](MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md).

### Conformal geometry and compactification

Core classes: `math:Compactification`, `math:ConformalCompactification`, and `math:BoundaryAtInfinity`.

Core properties: `math:originalSpace`, `math:compactifyingMap`, `math:compactifiedSpace`,
`math:boundaryAtInfinity`, and `math:conformalFactor`.

A compactification embeds the original space as a dense subspace of a compact
space. This topological definition needs no metric. Boundedness alone does
not imply compactness, as the open unit interval illustrates. Compare the
[one-point compactification](https://leanprover-community.github.io/mathlib4_docs/Mathlib/Topology/Compactification/OnePoint/Basic.html)<!-- cite:math-dense-embedding -->.
The `math:BoundaryAtInfinity` record describes the added points. The embedding
`r ↦ r/(1+r)` maps [0,∞) onto [0,1), whose closure in [0,1] adds the point 1.

For the conformal profile, state the relation between the metrics explicitly.
With convention `g̃ = Ω²g` on the interior, require Ω positive there and
zero at the added conformal boundary. Establish extension and regularity
independently. A coordinate change to a bounded interval alone proves none
of these conditions. A physical interpretation needs its own frame.

> **Hard rule — the four compactification roles.** A `math:Compactification` names its
> `math:originalSpace`, its `math:compactifyingMap`, its `math:compactifiedSpace`, and its
> `math:boundaryAtInfinity`; a `math:ConformalCompactification` additionally names its
> `math:conformalFactor`. "The compactification of X" without all four roles (or a conformal one
> without its rescaling factor) is ill-formed — the gate forbids it
> (`math:UnderspecifiedCompactification`,
> [`MATHEMATICS-CONFORMANCE.md`](MATHEMATICS-CONFORMANCE.md)), mirroring `math:UnderspecifiedManifold`
> and `math:UnderspecifiedChart`.

## The math/physics boundary

Manifolds, charts, tensor fields, and Lorentzian metrics are **mathematics** and stay in this slice.
**Spacetime, physical reference frames, worldlines, proper time, and the SR/GR regimes** are
**physics** — a downstream physics slice authors them, consuming this charter's manifolds and metrics
(the only referenceable frame standard is IVOA STC, an align-by-reference target,
[`MATHEMATICS-REFERENCES.md`](MATHEMATICS-REFERENCES.md)). This keeps the boundary as clean as the
`logic:`/`observations` boundaries the manifesto draws.

## A worked example — a chart on a Lorentzian manifold

```ttl
ex:minkowski
    a math:LorentzianManifold ;
    math:manifoldDimension 4 ;
    math:manifoldStructureKind math:lorentzianStructure ;
    math:hasChart ex:inertialChart ;
    math:metricTensor ex:minkowskiMetric .

ex:inertialChart
    a math:Chart ;
    math:chartDomain ex:inertialRegion ;
    math:coordinateMap ex:inertialCoordinateFn ;
    math:targetCoordinateSpace ex:realFourSpace .

ex:inertialRegion a math:OpenSet .

ex:inertialCoordinateFn a math:CoordinateMap ;
    math:domain ex:inertialRegion ;
    math:codomain ex:realFourSpace .

ex:realFourSpace a math:Set ;
    math:spaceDimension 4 .
```

This excerpt records the existing declaration frame: a manifold with dimension and structure kind,
an open chart domain, a coordinate map with its domain and codomain, and a target coordinate space
with matching dimension. The complete [authored example](../examples/analysis-and-geometry.ttl)
includes the metric tensor, signature and other records omitted here. These declarations do not
by themselves prove a homeomorphism, atlas coverage or transition regularity. A chart may cover
a whole manifold when that domain is open in the manifold’s own topology; this excerpt uses the
separately named open region.

## Worked scenes — a signed radial field on a compactified Lorentzian 2-plane

The [qualitative scene](../examples/signed-radial-field-qualitative.ttl)
and the [closed form](../examples/signed-radial-field-closed-form.ttl)
describe the same intended behavior on 0 < x < 1. Four interval pieces
carry a decreasing field, a bound in the second band, divergent endpoint
limits and four subset masses. Being largest by measure is distinct from
being near zero in value.

The second scene records the AST for `T(x) = A·x⁻ᵖ − B·(1−x)⁻ᑫ + C`.
For positive A, B, p and q and finite C, both terms of the derivative
`−Ap·x^(−p−1) − Bq·(1−x)^(−q−1)` are negative. The endpoints have limits
+∞ and −∞ respectively. These deductions use the parameter assumptions.
A plateau bound, the largest band by measure and a conformal extension
each need independent data.

These are authored competency examples, not `gmeow:FlagshipScenario` registrations.
Their structural assertions, competency questions and example-conformance cells
test equation-free sufficiency and explicit expression linkage. They do not claim
a native producer that computes a radial solution or verifies its analytic limits.
The five executable flagship scenarios retain their separate producer-bound
acceptance contract; registering these scenes would require such a computation
and a corresponding hard-rule counter-example first.

## Shape and lint gates

Catalogued in [`MATHEMATICS-CONFORMANCE.md`](MATHEMATICS-CONFORMANCE.md): a derivative/limit/series
names what it is of and its variable/mode; continuity/compactness/connectedness are declared, not
assumed; a manifold declares dimension and structure kind; a chart names domain, coordinate map, and
target space; and a complement names its ambient space and complement-semantics.

## Competency questions

1. What does this derivative differentiate, with respect to which variable and at what order?
2. In what mode does this series/sequence converge, and to what?
3. What are the open sets (or basis) of this space, and is the map continuous/compact/connected?
4. What is this manifold's dimension and structure kind, and what charts cover it?
5. For this complement, what is the ambient space and the complement-semantics?
6. For this compactification, what are its original space, compactifying map, compactified space,
   boundary at infinity, and (if conformal) conformal factor?
