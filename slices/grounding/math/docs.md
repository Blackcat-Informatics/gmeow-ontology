<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Mathematics — the `math:` grounding layer

> **Slice:** `https://blackcatinformatics.ca/gmeow/slices/math` · **tier: core**
> The grounding vocabulary for mathematical references, expression ASTs, category-theoretic
> structure, quantities/dimensions, numbers, sets, functions, probability, and statistics. A peer of
> the `logic:` reasoning layer and `lang:` realization layer.

This slice is the home of **GMEOW Mathematics (`math:`)**. Its discipline is that mathematical
identity and structure are explicit: a local concept is distinct from its symbol, notation,
rendering, and external identifier; a computable expression is a typed AST with strict ordered
slots; category-theoretic objects are first-class; a dimensioned quantity and its numeric value have
one canonical authority; and numeric exactness is never implied by an approximate literal.

The grounding surface realized here includes:

- **References, expressions, and ACT** — concepts, symbols, notations, theories, contexts, and
  definitions; literal/symbol/variable/application/binding AST nodes; strict zero-based contiguous
  argument slots; and first-class categories, morphisms, functors, and natural transformations.
- **Quantities and dimensions** — the sole `math:Quantity` class and `math:quantityValue` property,
  exact-rational dimension vectors, homogeneity laws, and observation qualifiers applied from their
  owning slices without quantity aliases.

- **Number systems and exactness** — the containment tower ℕ ⊂ ℤ ⊂ ℚ ⊂ ℝ ⊂ ℂ
  (`math:NaturalNumber` … `math:ComplexNumber`), the algebraic/transcendental cross-cut, named
  constants (`math:MathematicalConstant`, with `math:pi`, `math:eulerNumber`,
  `math:eulerMascheroni`), and the exact/approximate seam (`math:ApproximateValue`,
  `math:approximates`, `math:approximationError`, `math:numericDatatype` subsuming IEEE-754
  `xsd:double`/`xsd:float`).
- **Arithmetic** — `math:ArithmeticOperation` and the named operations `math:Addition`,
  `math:Multiplication`, `math:Exponentiation` and their inverses, applied inside a
  `math:ApplicationExpression`.
- **Sets** — `math:Set` and its extensional (`math:FiniteSet`, `math:hasElement`) and intensional
  (`math:SetBuilderExpression`, `math:memberCondition`) forms, set operations
  (`math:SetOperation`, `math:Complement`, `math:PowerSet`, `math:CartesianProduct`), and cardinality
  (`math:Cardinality`, `math:cardinalityFinite`, `math:alephNull`, `math:continuum`).
- **Relations and functions** — `math:Relation`, `math:Function` with `math:domain`/`math:codomain`/
  `math:image`, the declared boolean bearers `math:isInjective`/`math:isSurjective`/`math:isBijective`
  (of which `math:InjectiveFunction`/`math:SurjectiveFunction`/`math:BijectiveFunction` are convenience
  projections), and `math:PartialFunction`, `math:FunctionSpace`, `math:functionComposition`,
  `math:inverseFunction`.

The object-layer parents and the reference, expression, proof/theory, probability, statistics, and
applied-category-theory surfaces are all authored in this grounding slice; the design files below
factor their contracts without creating separate semantic owners.

`math:MathConformanceFailure` and its subclasses classify situations that violate
mathematical obligations. The applicable canonical axioms and constraints can
associate a failure class through `gmeow:enforcesFailureClass`. A SHACL finding
carries that association when the generated source shape declares it.
The preservation-polarity vocabulary is reused verbatim from the `logic:` loss
ledger, and each named constant and number system is anchored to Wikidata
(with OEIS locators for the constants) as a native alignment cell.

## The design set

The normative design is a set of charters under [`design/`](./design/):

| Document | Genre | Realized state | Contents |
| --- | --- | --- | --- |
| [`design/MATHEMATICS.md`](./design/MATHEMATICS.md) | manifesto | realized | vision, doctrine, the grounding-layer posture |
| [`design/MATHEMATICS-EXTERNAL-CORPUS-CROSSWALK.md`](./design/MATHEMATICS-EXTERNAL-CORPUS-CROSSWALK.md) | coverage audit | realized | anonymized, mechanically gated dispositions for 95 topics from a private comparison corpus |
| [`design/MATHEMATICS-NUMBERS-AND-SETS.md`](./design/MATHEMATICS-NUMBERS-AND-SETS.md) | charter | realized | the bedrock: number systems and exactness, arithmetic, sets, relations and functions |
| [`design/MATHEMATICS-EXPRESSIONS.md`](./design/MATHEMATICS-EXPRESSIONS.md) | charter | realized (reference layer, typed AST, strict slot contiguity, ACT core, content-addressed `math:structuralKey` interning — realized on the ingest path via the shared term arena — and attributed normalization identity) | the mathematical core: the reference, expression-AST, object, ACT, and statement/proof layers |
| [`design/MATHEMATICS-MEASURE-AND-DIMENSION.md`](./design/MATHEMATICS-MEASURE-AND-DIMENSION.md) | charter | realized (incl. the native ℚ⁷ homogeneity gate) | measurable spaces, measures, integration, dimensional analysis, units |
| [`design/MATHEMATICS-ALGEBRA.md`](./design/MATHEMATICS-ALGEBRA.md) | charter | realized | the structure hierarchy, homomorphism laws, E8, exact Clifford algebras and extensions, homomorphic encryption, secret sharing |
| [`design/MATHEMATICS-ANALYSIS-AND-GEOMETRY.md`](./design/MATHEMATICS-ANALYSIS-AND-GEOMETRY.md) | charter | realized | calculus binders, computational topology, cellular sheaves and Hodge structure, Hamiltonian systems, manifolds |
| [`design/MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md`](./design/MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md) | charter | realized (exact-rational numeric core; general heavy computation design-only) | inner products, reduction/reconstruction, information measures, vector-symbolic operations, PCA, embeddings, tensor graphs, residual meaning |
| [`design/MATHEMATICS-PROBABILITY.md`](./design/MATHEMATICS-PROBABILITY.md) | charter | realized | probability spaces, random variables, distributions with mandatory parameterization, dependency models, the `logic:probabilityModel` seam |
| [`design/MATHEMATICS-STATISTICS.md`](./design/MATHEMATICS-STATISTICS.md) | charter | realized (external computational engines remain projections) | statistical models, estimation, inference, p-values, interval paradigms, diagnostics, and the process/result/claim split |
| [`design/MATHEMATICS-BRIDGES.md`](./design/MATHEMATICS-BRIDGES.md) | charter | realized — the ingest-run spine, the native unliftable gate, and all three executable front-ends (`gmeow math lift-r` / `lift-onnx` / `lift-proof`, also folded into the bundle as producers) | executable-artifact ingestion: R, ONNX, and proof-assistant lifts |
| [`design/MATHEMATICS-PROJECTIONS.md`](./design/MATHEMATICS-PROJECTIONS.md) | contract | the native codecs handle the declared MathML and OpenMath fragments and record losses at the profile boundary. Full document coverage lies outside those profiles | outbound lossy lowerings (MathML, OpenMath, Data Cube, STATO, QUDT) and inbound refusal contracts |
| [`design/MATHEMATICS-RUNTIME.md`](./design/MATHEMATICS-RUNTIME.md) | runtime | partially realized — exact Clifford kernel and producer shipped, the R/ONNX/proof ingestion front-ends lift real artifacts with content-addressed interning, and content-addressed expression interning (`math:structuralKey` / normalization identity) is realized; solver profiles remain design-only | ingestion as projection run backwards, expression interning, exact bounded calculation, the solver-profile handoff, acceptance gates |
| [`design/MATHEMATICS-CONFORMANCE.md`](./design/MATHEMATICS-CONFORMANCE.md) | enforcement | realized across the canonical structural, probability, statistics, and grounding-correspondence surfaces; codec-only rows remain pending | the gate matrix — each hard rule, its gate kind, and the `math:` failure class it raises |
| [`design/MATHEMATICS-REFERENCES.md`](./design/MATHEMATICS-REFERENCES.md) | references | realized (alignment lanes authored in `mappings/equivalences.ttl`) | the external-authority landscape (OpenMath, Wikidata, OEIS, DLMF, QUDT, xsd) and the anchoring posture |

## The gates

Each bedrock hard rule is authored as an EL-safe axiom or `logic:Constraint` in
[`module.ttl`](./module.ttl), projected to the applicable validation surface, and demonstrated by a
positive fixture and a negative counter-example under the native slicetest harness:

| Rule | Shape | Failure class |
| --- | --- | --- |
| A number declares exactly one number system | Generated `math:Number-shape` | `math:UnsituatedNumber` |
| An approximation names what it approximates and its error | `math:ApproximateValueShape` | `math:ExactApproximateConflation` |
| A named constant is an exact individual, not a decimal | `math:MathematicalConstantShape` | `math:ConstantAsDecimalLiteral` |
| An intensional condition denotes a `logic:` formula | `math:IntensionalSetShape` | `math:StringOnlyMemberCondition` |
| A complement names its ambient set | `math:ComplementShape` | `math:UnqualifiedComplement` |
| A set is extensional or intensional, not both | `math:SetExtentShape` | `math:AmbiguousSetExtent` |
| A function declares its domain and codomain | `math:FunctionFramingShape` | `math:UnframedFunction` |

The bedrock competency questions in [`queries/competency/`](./queries/competency/) demonstrate that
the term surface answers, over the fixtures, what number system a number is in and whether it is
exact, whether a set is extensional or intensional and its condition, a function's
domain/codomain/image and its injectivity/surjectivity/bijectivity, a set's cardinality, and which
named constants appear with their external anchors. Further questions in the same registry exercise
every realized charter, including the cross-corpus coverage frames described below.

### Project a pair and recover its discarded coordinate

The [pair example](examples/pair-lens.ttl) projects both `(1, 2)` and `(1, 3)`
to `1`. GetPut, PutGet and PutPut hold for the two sampled sources and
updates to `4` and `5`. The projection alone cannot distinguish the sources.
An augmented view retains the second coordinate as a complement. This is
the domain of the section claim checked by the math producer. The
[competency query](../../../queries/competency/pair-lens.rq) joins the
arrows and their bounded law records to the worked values.

## Number-system findings

The [canonical module](./module.ttl) gives `math:Number` a qualified minimum of
one `math:NumberSystem` on `math:inNumberSystem`, qualified maxima of one over
`logic:Thing` and `math:NumberSystem`, an all-values restriction to
`math:NumberSystem`, and a closed required-path entry. Together these checks
require one system declaration for a number. The restrictions apply to
`math:Number`. The property's domain and range are described in prose.

Use `math:RationalNumber` to classify a number and `math:rationalNumbers` as its
declared system. The signed extended real line is also a `math:NumberSystem`
individual. System containment uses `math:subsystemOf`. RDF datatypes describe
literals, and a number's membership in a chosen system needs mathematical
justification. Record exactness independently of any approximate carrier.
The general number-system checks govern the system link, while
`math:MathematicalConstant` has its own boolean and true-value obligations.

`math:MathConformanceFailure` and `math:UnsituatedNumber` have canonical
`logic:Situation` grounding. `math:Number` and `math:NumberSystem` have
`logic:AbstractIndividualType` grounding. The generated property shapes carry
`math:Number`'s failure-class association, which the SHACL report bridge
resolves by source-shape identity. A missing link, target-type violation or
count violation can share `math:UnsituatedNumber`. Inspect the component, path,
value and source shape to decide how to repair a specific finding.

The [owned correspondences](./mappings/equivalences.ttl) declare Wikidata close
matches for the named system individuals. Their
`logic:AffineCorrespondence`, `logic:InstitutionMorphism` and
`logic:ValidationOnly` judgments apply to those individuals and their external
targets. The failure classes and individual number objects have separate roles.

## Approximation and constant diagnostic findings

`math:ExactApproximateConflation` and `math:ConstantAsDecimalLiteral` retain
their canonical `logic:Situation` grounding. `math:ApproximateValue` and
`math:MathematicalConstant` retain `logic:AbstractIndividualType` grounding.
The described failure situation and the validation finding that cites its
class are separate roles; a finding does not imply a newly minted failure node.

The existing [canonical module](./module.ttl) gives `math:ApproximateValue`
minimum, all-values and qualified-maximum target restrictions that require
one `math:Number` through `math:approximates`. Its error restriction requires
at least one `math:approximationError` in the decimal/double/float union.
That group has no error maximum or all-values restriction, and no
`math:quantityValue` or `math:numericDatatype` restriction. It supplies no proof
of finiteness, non-negative error, numerical bound validity, datatype/value
agreement or inequality between target and approximation resources. Retain
those intended authoring requirements separately from what the constraints
actually establish. The [numbers charter](./design/MATHEMATICS-NUMBERS-AND-SETS.md#number-systems-and-exactness)
distinguishes abstract numbers, pair carriers and separate approximation objects.

`math:MathematicalConstant` has an existing boolean minimum for `math:isExact`,
typed `logic:hasValue true` and a qualified maximum of zero for direct
`math:quantityValue` values in `rdfs:Literal`. The prohibition covers literal
values beyond the `xsd:decimal` datatype. Preserve the constant's exact
identity; place a justified evaluation and numeric absolute bound on a
separate approximation. A datatype or displayed precision does not prove that
bound, and a numeric value alone supplies no dimension, unit, basis or frame.

The two class-level `gmeow:enforcesFailureClass` annotations are copied to
generated property shapes, and the report bridge resolves classes by source
shape. Thus `math:ExactApproximateConflation` can accompany target-type/count
or missing-bound findings, while `math:ConstantAsDecimalLiteral` also labels
the constant's exactness findings. Neither class alone identifies a particular
component or proves a raw literal or resource conflation. Inspect the actual
component, path, value and source shape, then repair that obligation. The
canonical source is `logic:`; SHACL is its generated validation view.

The two negative conformance cells select class isolation when
`expectedFailureClass` is present: the executor requires a matching-class
finding and rejects findings of every other class across its channels. That
branch does not additionally enforce the declared component/source-shape
fields or require exactly one finding. The fixture headers describe this
source contract without asserting an executed verdict.

The [selected exact scalar runtime](./design/MATHEMATICS-RUNTIME.md#selected-exact-scalar-execution)
accepts dimensionless Quantity integer/decimal bindings and refuses float/double
inputs and nonterminating exact division. It does not qualify these
approximation records or their error bounds. The rational reader and decimal
square-root output have their separate
[native limits](./design/MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md#rational-carriers-validation-and-native-limits).
The exact constants' [Wikidata identity laws and OEIS digit locators](./mappings/equivalences.ttl)
retain `logic:SoundUnderApproximation` and `logic:ValidationOnly` judgments,
respectively. Their ownership stays with the exact constants; neither the
approximation nor the diagnostic classes inherit those laws, and the links
certify no numerical bound.

## Algebra — structures, symmetry, and homomorphisms

The algebra charter ([`design/MATHEMATICS-ALGEBRA.md`](./design/MATHEMATICS-ALGEBRA.md)) deepens the
object layer with four regions, on one discipline: **a structure declares its operations and laws, and
a map between structures declares what it preserves.** `math:` expresses; `logic:` owns reasoning —
every axiom and preservation law is a real `logic:Formula` first-order AST, not an opaque string. The
canonical `logic:` layer carries these formulas exactly (`logic:ExactPreservation`) and the reasoner
consumes the full quantifier tree; their lowering to the evaluable Datalog/relational engine is
recorded as `logic:SoundUnderApproximation` in the logic projection report
(`generated/logic/projection-report.ttl`), because the flagship laws are n-ary (the ternary
`op(x,y,z)` predication) and the binary evaluable core carries the extra arity as flagged unsupported
residue. The laws are thus preserved and reasoned over faithfully in the canonical layer; entailment
over their n-ary predication is a relational-core capability, not an algebra-slice concern.

- **The algebraic-structure hierarchy** — `math:AlgebraicStructure` ⊐ `math:Magma` ⊐ `math:Semigroup`
  ⊐ `math:Monoid` ⊐ `math:Group` ⊐ `math:AbelianGroup`; `math:Ring` ⊐ `math:CommutativeRing` ⊐
  `math:Field`; `math:Module` ⊐ `math:VectorSpace`; `math:PolynomialRing`, `math:Ideal` — each naming
  its `math:underlyingSet`, `math:structureOperation`, and the axioms it `math:satisfiesAxiom`. The
  reusable axiom library ([`examples/algebra-axioms.ttl`](./examples/algebra-axioms.ttl)) authors
  associativity, commutativity, identity, inverse, and distributivity as `logic:Formula` ASTs.
- **Structure-preserving maps** — `math:Homomorphism` (⊑ `math:Morphism`) with `math:GroupHomomorphism`,
  `math:RingHomomorphism`, `math:Isomorphism`, `math:Automorphism`, and `math:AutomorphismGroup` (⊑
  `math:Group`), carrying `math:preservedOperation`, `math:kernel`, and a `math:preservationLaw`; the
  first-isomorphism triple (`math:Quotient`, `math:normalSubgroupOf`). The determinant example authors
  `det(A·B) = det(A)·det(B)` as a `logic:Formula`, with `GL₂/SL₂ ≅ ℝ*`.
- **Lie theory and the E8 flagship** — `math:LieGroup`, `math:LieAlgebra`, `math:RootSystem`,
  `math:CartanMatrix`, `math:DynkinDiagram`, `math:WeylGroup` (⊑ `math:Group`), `math:Lattice`,
  `math:GroupRepresentation`, and `math:GroupAction` with `math:actingGroup`/`math:actsOn`. The E8 example declares 240 roots,
  rank 8, and a Weyl group of order 696,729,600 explicitly also typed `math:AutomorphismGroup`, acting
  on the roots. Generic Weyl groups retain their typed `math:hasRootSystem` anchor under class-local
  closure, without an existential minimum. E8 separately declares `math:automorphismGroupOf` for its
  full-automorphism role; that role does not apply to every Weyl group. An exact-match competency
  question checks its fixed E8 fixture. The canonical `math:E8WeylOrderConstraint` has a generated
  validation view that rejects a supplied incorrect Weyl order for the E8 fingerprint (240 roots,
  rank 8).
  Each GroupAction declares exactly one typed Group actor through `math:actingGroup`, with
  class-local required-path closure and a maximum count derived into `math:GroupAction-shape`.
  Missing, wrongly typed or multiple actor declarations raise `math:MalformedGroupActionActor`
  on the conformance reader view; this is distinct from native open-world type/equality inference.
  `exa:e8WeylAction` explicitly names `exa:e8Weyl`, retaining the roots, operation, both law links
  and compatibility witness. The existing native competency query requires those exact links and
  the derived equality. A different genuine Group can satisfy the generic actor rule without
  becoming the actor of this named E8 descriptor. Neither the actor edge nor that witness proves
  identity action, faithfulness or a constructed complete E8 root action.
  The actor is also checked as data, apart from the validation view. `examples/a2-acting-groups.ttl`
  records three actions on the six A2 roots — by the full automorphism group (order 12), by the Weyl
  group (order 6) and by its rotation subgroup (order 3) — so one target has three actors and the
  A2 Weyl group is not the full automorphism group. Two asserted competency questions return the
  declared actor: `cqE8ActingGroup` over `e8-symmetry.ttl` and `cqActingGroupsOnRootSystem` over the
  A2 example. Structural assertions over the module and its examples require the E8 record link
  for link and ban a missing, repeated or non-Group actor, a descriptor typed as a group, a
  different actor on `exa:e8WeylAction`, and a dropped law link; at module scope they ban a
  characteristic, a global domain or range, and any axiom or rule that would derive
  `math:actingGroup`. Each ban has a fail-witness fixture under `tests/counter-examples/`.
- **Homomorphic encryption (flagship 2) and secret sharing** — `math:HomomorphicEncryptionScheme` (a
  `math:RingHomomorphism`) with `math:homomorphicOver`, `math:securityAssumption` (LWE/RLWE), and
  `math:noiseModel`; encrypt/evaluate/decrypt as `gmeow:Activity` processes. `Dec(E(a) ⊗ E(b)) = a ⊕ b`
  is a `logic:Formula` over the declared ring structure — the purest exercise of the one-way
  `math:` → `logic:` bridge. Shamir secret sharing reuses the field / polynomial-ring machinery.
- **Clifford structure and exact extension calculation** — `math:QuadraticSpace`,
  `math:QuadraticForm`, `math:GradedAlgebra`, `math:ExteriorAlgebra`, and
  `math:CliffordAlgebra`; blades, multivectors, geometric/exterior/contraction products and the
  standard involutions; and `math:CliffordExtension` with an explicit module decomposition and
  split/join witness. The native exact kernel and eighth producer calculate `Cl(12,0)`, `Cl(6,6)`,
  `Cl(13,0)`, and `Cl(7,6)`. Equal dimensions create no E8 relationship: any such relationship must
  arrive through a declared faithful representation and equivariant map.

Algebra also **dogfoods** GMEOW: `math:Lattice math:formalizes gmeow:tuningSystemJustIntonation` (a
prime-limit just-intonation tuning is a free abelian lattice), the one-way `math:formalizes` bridge
(Principle 19) making algebra grounding for the ontology. The algebra classes align to Wikidata
(`skos:exactMatch`, QIDs curl-validated) and to Lean **mathlib** by reference (a new
`gmeow-mathlib.sssom.tsv` lane, `skos:relatedMatch`, URLs curl-validated).

The algebra gates:

| Rule | Shape | Failure class |
| --- | --- | --- |
| A structure declares its carrier, operation, and axioms | `math:AlgebraicStructureShape` | `math:IncompleteAlgebraicStructure` |
| A homomorphism declares its preserved operation and law | `math:HomomorphismShape` | `math:UnderspecifiedHomomorphism` |
| A GroupAction declares exactly one typed Group actor | `math:GroupAction-shape` (derived SHACL Core) | `math:MalformedGroupActionActor` |
| A preservation law denotes a `logic:` formula, not a string | `math:PreservationLawShape` | `math:StringOnlyPreservationLaw` |
| A Lie group declares its root system | `math:LieStructureShape` | `math:IncompleteLieStructure` |
| A root system declares its Cartan matrix, Weyl group, and rank | `math:RootSystemShape` | `math:IncompleteLieStructure` |
| An automorphism group is anchored to the structure it is the symmetry of | `math:AutomorphismGroupShape` | `math:UnanchoredAutomorphismGroup` |
| A root system claiming the E8 fingerprint declares the true Weyl order | `math:E8WeylOrderShape` (SHACL-SPARQL) | `math:WrongE8WeylOrder` |
| An HE scheme declares its homomorphic operation, hardness, and noise | `math:HomomorphicEncryptionSchemeShape` | `math:UnderspecifiedEncryptionScheme` |
| A ring declares the distributivity law tying its two operations together | `math:RingDistributivityShape` | `math:NonDistributiveRing` |

## Analysis, topology & geometry — the continuous

The analysis-and-geometry charter ([`design/MATHEMATICS-ANALYSIS-AND-GEOMETRY.md`](./design/MATHEMATICS-ANALYSIS-AND-GEOMETRY.md))
brings the objects of the continuous under the same discipline as the rest of `math:`: **the continuous
is structured, not evocative.** A derivative is a binder over the expression AST, not the string "dy/dx";
a manifold declares its dimension and structure kind, not merely the label "manifold"; a complement
names its ambient space and its complement-semantics. It also lands the subset of the mathematical-core
binder AST its operators consume, using the canonical reserved names (no near-synonyms).

- **The binder AST** — `math:BindingExpression` over the indexed argument-slot AST (`math:ArgumentSlot`,
  `math:slotIndex`, `math:slotExpression`, `math:operator`), the declaration/occurrence split
  (`math:VariableDeclaration`, `math:VariableOccurrence`, `math:boundVariable`, `math:bindsOccurrence`,
  `math:declaredVariable`) that makes nested and shadowed binders checkable, and the denotation seam
  (`math:denotationKind` + `math:compilesToLogicTerm`/`Formula`/`Type`) that lowers an expression into
  `logic:` with a recorded preservation — so the mathematical surface never silently becomes a logical
  assertion. `math:Integral` (from the measure charter) becomes a binding expression, unifying ∫ with
  d/dx, ∂, ∑, and lim under one binding form.
- **Calculus and analysis** — `math:Derivative`, `math:PartialDerivative`, `math:DifferentialOperator`,
  `math:Limit`, `math:Series`, `math:Sequence`, `math:Convergence`, and `math:SpecialFunction` (Γ, ζ,
  Bessel, erf as first-class individuals aligned to DLMF and OpenMath). A derivative names what it
  differentiates, its variable, and its order; a series carries a `math:Convergence` with its mode
  (pointwise, uniform, absolute, in-measure, …) — "it converges" is meaningless without the mode.
- **Topology** — `math:TopologicalSpace`, `math:OpenSet`, `math:ContinuousMap` (⊑ `math:Morphism`),
  `math:Homeomorphism`, `math:CompactSpace`, `math:ConnectedSpace`, `math:Homotopy`, and
  `math:HomologyGroup` (⊑ `math:AbelianGroup`, so it carries the full algebra frame). Continuity,
  compactness, and connectedness are declared, not assumed; the defining law that the preimage of an
  open set is open is authored as a first-order `logic:Formula` (`math:continuityLaw`).
- **Computational topology** — cell, simplicial, and chain complexes with boundary/coboundary
  operators; Vietoris–Rips, Čech, and alpha complexes; persistent, zigzag, and multiparameter
  homology; diagrams, barcodes, landscapes, Betti summaries, and Mapper. A
  `math:PersistentHomology` activity must name its analysis input, filtration, and result.
- **Cellular sheaves and Hodge structure** — stalks, restriction maps, sections, cohomology,
  sheaf/Hodge Laplacians, and exact/coexact/harmonic decomposition are explicit objects over a
  declared base complex. The sheaf and its local-to-global structure cannot be reduced to labels.
- **Hamiltonian dynamics** — scalar/vector fields, flows, symplectic forms, Hamiltonian functions,
  flows, and systems. A `math:HamiltonianSystem` declares its state space, symplectic form,
  Hamiltonian function, and generated flow; application-specific landscape readings remain
  evidence-bearing observations.
- **Differential geometry** — the manifold tower `math:Manifold` ⊐ `math:SmoothManifold` ⊐
  `math:ComplexManifold`/`math:RiemannianManifold`/`math:LorentzianManifold`, with `math:Chart`,
  `math:Atlas` (carrying transition maps φᵢ∘φⱼ⁻¹ through the landed function composition),
  `math:CoordinateMap`, `math:TangentSpace`, `math:TensorField`, and `math:MetricTensor` with a
  structured `math:MetricSignature` (p, q). The **Lorentzian** metric is the math object a physics slice
  needs for spacetime, and it stays here on the math side of the boundary — spacetime, worldlines, and
  the SR/GR regimes are physics.
- **Conformal geometry and compactification** — `math:Compactification` (the structured record naming
  four roles: `math:originalSpace`, `math:compactifyingMap`, `math:compactifiedSpace`, and
  `math:boundaryAtInfinity`), its conformal (Penrose-style) specialization
  `math:ConformalCompactification` (additionally carrying a `math:conformalFactor` Ω), and
  `math:BoundaryAtInfinity` (the ideal points at infinity). The conformal case is the general home for
  embedding a `math:LorentzianManifold`'s radial infinity as a finite boundary; the metric and its
  rescaling stay math-side.

The distinguished hard rule is the **named complement**: a `math:Complement` names its `math:ambientSpace`
and its `math:complementSemantics` (set-theoretic, orthogonal, complex-linear, topological, or
quotient/cokernel), generalizing the bedrock set-theoretic complement — an unqualified complement is
ill-formed. A chart's target space and a tangent space must share the manifold's dimension, a
SHACL-SPARQL gate (`math:DimensionMismatch`) that is the analysis-geometry analogue of dimensional
homogeneity.

| Rule | Shape | Failure class |
|---|---|---|
| A derivative names what it differentiates, its variable, and order | `math:DerivativeShape` | `math:UnderspecifiedDerivative` |
| A limit names its expression and its limit point | `math:LimitShape` | `math:UnderspecifiedLimit` |
| A series carries a convergence naming its mode | `math:SeriesShape` / `math:ConvergenceShape` | `math:UnderspecifiedConvergence` |
| Continuity/compactness/connectedness are declared, not assumed | `math:ContinuousMapShape` / `math:CompactSpaceShape` / `math:ConnectedSpaceShape` | `math:UndeclaredTopologicalProperty` |
| A manifold declares its dimension and structure kind | `math:ManifoldShape` | `math:UnderspecifiedManifold` |
| A chart names its domain, coordinate map, and target space | `math:ChartShape` | `math:UnderspecifiedChart` |
| A chart's/tangent space's dimension matches its manifold | `math:ChartDimensionShape` / `math:TangentSpaceDimensionShape` (SHACL-SPARQL) | `math:DimensionMismatch` |
| A compactification names all four roles (+ a conformal one its conformal factor) | `math:CompactificationShape` / `math:ConformalCompactificationShape` | `math:UnderspecifiedCompactification` |
| A complement names its ambient space and complement-semantics | `math:ComplementShape` | `math:UnqualifiedComplement` |
| An argument slot has exactly one index and expression; indexes are unique, non-negative, zero-based, and contiguous | derived `math:ArgumentSlotShape` / `math:SlotIndexUniquenessShape` / `math:ArgumentSlotContiguityConstraint` | `math:MalformedArgumentSlot` / `math:DuplicateArgumentSlotIndex` / `math:NonContiguousArgumentSlots` |
| A symbol-reference AST leaf resolves to exactly one local mathematical symbol | derived exact-one SymbolReference shape | `math:UnresolvedSymbolReference` |
| A variable occurrence resolves to a declaration | `math:VariableOccurrenceShape` | `math:UnscopedVariableOccurrence` |

## Linear algebra, learning & representation — the operational objects of AI

The linear-algebra-and-learning charter ([`design/MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md`](./design/MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md))
turns the algebraic and geometric primitives into the operational objects of data and AI: **a
decomposition or embedding declares its inputs, its policy, and its outputs — and any *meaning* read
off a residual or a latent dimension is a claim from a vantage, never a property of the vector.** It is
the most author-heavy charter (the survey found almost no external ontology for decompositions, latent
spaces, or representation geometry) and it carries two flagships.

`math:RationalValue` is the concrete integer-pair carrier, separate from the
abstract `math:RationalNumber` and the `math:rationalNumbers` system. Its
`math:numerator` and nonzero `math:denominator` preserve an exact ratio; zero
numerators, negative denominators and unreduced pairs are allowed. Equal rational
values do not identify their RDF resources. Exact decimal `0.25` can denote the
same value as `(1,4)`; an approximation depends on the represented target and
rounding, not on decimal spelling alone. The datatype authority is
[XML Schema 1.1 Part 2](https://www.w3.org/TR/2012/REC-xmlschema11-2-20120405/),
sections 3.3.3 and 3.4.13.

The [rational-carrier contract](./design/MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md#rational-carriers-validation-and-native-limits)
distinguishes class-local integer/closure obligations, the canonical forbidden-zero
constraint and the broader generated `math:ZeroDenominator` report annotation.
Retain component, path, value and source-shape evidence; a report class alone
does not identify the defect. The native pair reader has separate `i128` limits
and does not independently validate datatype, multiplicity or class membership.
Exact rational quadratic-form arithmetic and fixed-precision decimal norm output
are separate representation boundaries. None of these declarations executes a
calculation or supplies an execution certificate.

`math:Basis` describes an algebraic basis, with unique finitely supported
coefficients indexed by its elements. `math:hasBasis` records the basis chosen for
a space or algebra carrier; `math:inBasis` names the context of a vector or Gram
matrix's coordinates. Preserve the correspondence from coordinate positions to
basis elements separately. A type, label or basis link supplies no element order
and executes no change of coordinates.

The exact Gram producer names `p:covBasis` without enumerating its elements or
their order. The Clifford producer names a carrier `BladeBasis` separately from
its indexed grade-one generators: the finite real `Cl(p,q)` carrier has dimension
`2^(p+q)`, while the generating quadratic space has dimension `p+q`. These roles
remain distinct from a complete basis inventory or a proof of independence and
spanning. The [basis identity and coordinate-order contract](./design/MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md#basis-identity-and-coordinate-order)
also scopes orthonormal eigenbasis claims to their actual mathematical setting.

`math:InnerProductSpace` carries a justified real symmetric positive-definite
bilinear form or a complex positive-definite Hermitian sesquilinear form.
`math:HermitianInnerProduct` retains the complex argument convention; it is
not complex bilinear. Keep the roles of space, carrier, field, basis and form separate.
Zero, finite and infinite dimension are allowed; completeness needs separate
Hilbert-space justification. Zero-vector angles are undefined and complex
angles need their actual convention.

`math:innerProduct` records the space-to-form role with a prose-only signature.
`math:definedByInnerProduct` records the complement-to-form role, with an
existing OrthogonalComplement-local generic resource min/max/all-values profile
and closure. Neither link proves the form laws or computes a complement.
The [inner-product contract](./design/MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md#inner-products-and-defining-forms)
explains form-dependent orthogonality and the actual finite real rational
numeric path: constructor shape checking, caller symmetry/positivity conditions
and explicit LDL certification. Fixed-precision decimal square-root output
and floating `acos` angle output have separate approximation boundaries.

The existing InnerProductSpace exact match to
[Wikidata Q214159](https://www.wikidata.org/wiki/Q214159) carries
`logic:WellBehavedLens`, `logic:InstitutionMorphism` and
`logic:SoundUnderApproximation` preservation. It grounds the concept without
proving an individual form or certifying executed complex numerical geometry.

`math:Eigendecomposition` describes eigenvalue and nonzero eigenvector data for a
declared operator, space and scalar field. The finite-dimensional factorization
`A = QΛQ⁻¹` requires a complete eigenbasis and invertible `Q`, with corresponding
column and diagonal order; `A` itself may be singular. Preserve source association,
order and multiplicity evidence separately: unordered `math:eigenvalue` and
`math:eigenvector` links supply neither eigenpair pairing nor completeness. The
[eigenvalue and eigenvector contract](./design/MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md#eigenvalue-and-eigenvector-associations)
distinguishes zero eigenvalues, nonzero vectors, algebraic and geometric
multiplicities, normalization and scalar-field assumptions.

The registered eigen grounding is a `skos:closeMatch` to Wikidata `wd:Q190524`
with `logic:AffineCorrespondence`, `logic:InstitutionMorphism` and
`logic:ValidationOnly` preservation. It relates concepts without identifying the
decomposition with the target or supplying an OpenMath eigen correspondence.
The exact Gram/PCA producer emits an eigensolver descriptor and PCA roles, with
no eigenvalue/eigenvector result triples. Neither those records nor the grounding
certifies numerical execution of an eigendecomposition.

`math:SingularValueDecomposition` uses the finite real/complex inner-product
factorization `A = UΣV*` in supplied orthonormal coordinates. The
[singular-value contract](./design/MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md#singular-value-factors-dimensions-and-multiplicities)
states explicit full, thin and rank-compact factor dimensions and zero treatment,
separately from rank-truncated approximations and numerical tolerance policies.
Exact rank counts positive singular-value occurrences with multiplicity, not
distinct positive values or RDF resources. Unordered `math:singularValue` links
supply neither occurrence counts nor factor order or completeness.

The registered SVD `skos:exactMatch` to Wikidata `wd:Q420904` carries
`logic:WellBehavedLens`, `logic:InstitutionMorphism` and
`logic:SoundUnderApproximation` preservation. It supplies no numerical factors
or execution certificate. The source scene and PCA fixtures name solver
descriptors; the exact Gram/PCA producer emits no singular-value result triples.

`math:LinearMap` preserves linear combinations between vector spaces over the
same field. Retain their algebraic structures separately from the carrier sets
of the inherited `math:Function` frame, and preserve distinct ordered source
and target basis roles for any matrix representation. The
[linear-map and rank contract](./design/MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md#linear-maps-and-finite-rank-values)
distinguishes image dimension from ambient dimension, finite rank from infinite
or unknown rank, and exact rank from numerical policies. `math:rankValue`
records a supplied finite nonnegative integer; omission is not zero, and the
annotation supplies no rank computation or executed specialized validation.

The registered LinearMap grounding is `skos:exactMatch` to Wikidata `wd:Q207643`
with `logic:WellBehavedLens`, `logic:InstitutionMorphism` and
`logic:SoundUnderApproximation` preservation. This concept relation proves no
individual map's linearity, image or rank.

`math:Subspace` describes a vector subspace W of V over the same field F:
W contains zero and is closed under induced addition and multiplication by
every scalar in F. The zero subspace, the whole space, and finite or infinite
dimension are allowed. `math:subspaceOf` retains each justified ambient
relationship, including W to itself, without choosing a preferred ambient.
Keep the algebraic structures, their carrier sets and their scalar field
separate. The existing descriptive `math:scalarField` relation does not impose
a required field edge or a universal `math:Field` target.

The [subspace contract](./design/MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md#subspaces-and-ambient-structure)
distinguishes linear-map images from arbitrary nonlinear embedding images,
and residual data from residual subspaces. Orthogonal complements also need
the ambient inner product; algebraic subspaces need not be topologically closed.
The current `math:subspaceOf` source states its domain and range only in prose,
without native typing, cardinality, inclusion, transitivity or closure rules.
An asserted type, ambient link or retrieved competency answer supplies no
subspace computation or proof of closure.

The existing Subspace `skos:exactMatch` to
[Wikidata Q728435](https://www.wikidata.org/wiki/Q728435), linear subspace,
carries `logic:WellBehavedLens`, `logic:InstitutionMorphism` and
`logic:SoundUnderApproximation` preservation. It grounds the concept without
certifying an individual subspace or an executed construction. The ordinary
example asserts an ambient link but no embedding-image identity or closure
proof. The exact Gram/PCA producer retains `p:residualSubspace` as
`math:MathematicalObject`; its name does not establish a verified subspace.

`math:CovarianceOperator` describes centered second moments under supplied field,
inner-product and moment assumptions. The
[covariance contract](./design/MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md#covariance-operators-and-declared-analysis-operands)
distinguishes population and empirical covariance, conjugate-transpose and sample
orientation conventions, centering/scaling and normalization evidence, and
positive semidefiniteness from positive definiteness. Singular or zero covariance
is valid; a missing operator is not zero covariance.

`math:covarianceOperator` records the analysis-to-operator role. The current
generic source minimum and closure do not establish exact-one or typed-target
enforcement, covariance construction or a numerical spectral result. The fixed
Gram/PCA producer supplies role records without observed-sample construction.
The conservative `skos:closeMatch` to
[Wikidata Q5178900](https://www.wikidata.org/wiki/Q5178900) carries
`logic:AffineCorrespondence`, `logic:InstitutionMorphism` and
`logic:ValidationOnly` preservation; conceptual overlap supplies no executable
algorithm or analytic equivalence.

`math:PrincipalComponent` names a direction, `math:LoadingVector` its feature
coefficients, and `math:ScoreVector` one sample's coordinates across retained
components. The [PCA-output contract](./design/MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md#directions-loading-coefficients-and-sample-scores)
distinguishes GMEOW's direction convention from the score-variable usage in
[Jolliffe and Cadima's review](https://doi.org/10.1098/rsta.2015.0202), section
2(a), equation 2.1 and the adjacent terminology and matrix-product discussion.
With prepared real Euclidean observation rows `X` and ordered loading columns
`A`, `T = X A` has sample score tuples in rows and one component's scores
across samples in each column. Preserve both orientations and their actual
sample, feature and component associations.

Keep preprocessing, basis, field, inner product and normalization explicit.
Coefficient loadings are not automatically correlation-scaled loadings, biplot
markers, factor-analysis loadings or importance values. The review's section
2(c)(i), equations 2.7 and 2.8, describes standardization and the correlation
normalization. Correlation needs nonzero feature and component-score variances;
a zero eigenvalue leaves the corresponding score correlation undefined.
Zero coefficient entries, zero score tuples and negative real scores remain
valid. Zero feature scale licenses no implicit division or fabricated result.
Repeated eigenvalues, sign/phase choices and truncated families establish no
preferred basis, complete input recovery or intrinsic semantic importance.

`math:principalComponent`, `math:loadingVector` and `math:scoreVector` link
the analysis to their separate supplied output resources. Their prose-only
signatures and PCA-local generic `logic:Thing` minimum/all-values/closure
profiles supply no dedicated maxima, target-type proofs, coordinate dimensions,
numeric calculations or output pairings. The ordinary example and exact
Gram/PCA producer publish descriptors without computed PCA direction, loading
or score payloads. The current competency query independently joins component
and variance roles; it neither retrieves loadings/scores nor ranks variance.

The native `math:PrincipalComponent skos:relatedMatch` to
[Wikidata Q3555174](https://www.wikidata.org/wiki/Q3555174), eigenvector,
carries `logic:AffineCorrespondence`, `logic:InstitutionMorphism` and
`logic:ValidationOnly` preservation. The generic target omits the local
PCA/covariance specialization. This conceptual relation supplies neither
identity nor a coordinate conversion or execution certificate. It supplies no
loading/score correspondence; PCAAnalysis has its separate method grounding.

`math:ExplainedVariance` names a normalized per-component share. For a supplied
positive-semidefinite covariance with positive finite total variance `t`, the
ratio is its component eigenvalue divided by `t`, the covariance trace. A zero
eigenvalue can give ratio zero when `t` is positive; zero total variance makes
the normalization undefined. Missing data, a supplied zero ratio and an
undefined ratio remain distinct. The formula is grounded in
[Jolliffe and Cadima's PCA review](https://doi.org/10.1098/rsta.2015.0202),
section 2(a), equation 2.6.

The [explained-variance contract](./design/MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md#explained-variance-shares-and-declared-results)
separates shares, variance amounts, singular values and cumulative retained
variance. Preserve actual component association, order, occurrence and analysis
context. A sum of one can omit zero-variance components and proves no complete
basis or semantic importance.

`math:explainedVarianceRatio` links the analysis to a result resource, rather
than a numeric literal. Its current generic PCA-local presence/all-values/closure
profile supplies no dedicated maximum, target-type proof or numeric denominator
check. The ordinary example and exact Gram/PCA producer publish descriptors
without ratio values. The competency query joins component and variance roles
independently; its rows do not establish their numeric association.

The conservative `skos:relatedMatch` to
[Wikidata Q2510752](https://www.wikidata.org/wiki/Q2510752), Explained variation,
carries `logic:AffineCorrespondence`, `logic:InstitutionMorphism` and
`logic:ValidationOnly` preservation. It retains broader conceptual context
without identifying every modelling measure with the canonical PCA ratio,
providing a conversion or certifying numerical execution.

- **Inner-product spaces and decompositions** — `math:InnerProductSpace`, `math:HermitianInnerProduct`,
  `math:Subspace`, `math:OrthogonalComplement` (⊑ `math:Complement`, so it realizes the geometry
  charter's complement contract — ambient space, orthogonal semantics, and now `math:definedByInnerProduct`),
  `math:Basis`, `math:LinearMap`, `math:Rank`, `math:Eigendecomposition`, `math:SingularValueDecomposition`,
  and `math:CovarianceOperator`. Decompositions are first-class objects with declared operands and outputs.
- **PCA and the KG-projection flagship** — `math:PCAAnalysis` (a `gmeow:Activity`), `math:PrincipalComponent`,
  `math:LoadingVector`, `math:ScoreVector`, `math:ExplainedVariance`, `math:ProjectionResidual`, and
  `math:ResidualInterpretationClaim`. A PCA names its input, centering/scaling policy, covariance operator,
  eigensolver, and its component/loading/score/variance/residual outputs. The flagship declares a knowledge
  graph embedding and a separately asserted subspace, its inner-product-defined orthogonal complement,
  PCA operands and residual outputs. The embedding alone does not establish that subspace or turn residual
  data into a subspace. The *meaning* of a component is a `math:ResidualInterpretationClaim`: a
  `gmeow:Observation` with a `gmeow:vantage`, never a property (no direct meaning property is minted, so the
  property-form is unauthorable).
- **Learning, embeddings, and latent spaces** — `math:LearnedModel`, `math:LossFunction`,
  `math:OptimizationProblem`, `math:Embedding`, `math:KnowledgeGraphEmbedding`, `math:LatentSpace`, and
  `math:EmbeddingDimension`. An embedding names its source, target space, function, and model.
- **Reduction, information, and vector-symbolic structure** — `math:DimensionalReduction` with
  UMAP/Isomap, spectral initialization, ordered reduction paths, reconstruction maps, and target
  dimensions; entropy, cross-entropy, mutual information, KL divergence, Fisher information, and
  surprisal; and framed vector binding, bundling, and unbinding. These are mathematical structures
  and analyses, while implementation policy and semantic interpretation remain profiles or claims.
- **An AI describing its own structure** — `math:TensorComputationGraph`, `math:NeuralLayer`,
  `math:WeightTensor`, `math:ActivationFunction`, `math:AttentionOperation`, and `math:ParameterSpace`. A
  neural network's forward pass **is** a `math:TensorComputationGraph` — a `math:ApplicationExpression` over
  tensor operators reusing the expression AST wholesale, whose weights are tensors in a declared
  `math:ParameterSpace`. Its reflection ("these dimensions encode X") is carried at the `logic:` metalevel
  (`logic:MetaLevelFormula`), self-reference without paradox across the grounding layers — the dogfooding apex.

The distinguished hard rule is **residual meaning as an observation, not a property**: semantic meaning read
off geometry is inference from a standpoint (Principle 9).

| Rule | Shape | Failure class |
|---|---|---|
| An orthogonal complement names its defining inner product | `math:OrthogonalComplementShape` | `math:UnqualifiedOrthogonalComplement` |
| A PCA names its inputs, policy, and outputs | `math:PCAAnalysisShape` | `math:IncompletePCAAnalysis` |
| A residual/latent meaning is a vantage-held observation, not a property | `math:ResidualInterpretationClaimShape` | `math:ResidualMeaningAsProperty` |
| An embedding names its source, target, function, and model | `math:EmbeddingShape` | `math:UnderspecifiedEmbedding` |
| A tensor computation graph declares its (AST-reusing) computation nodes | `math:TensorComputationGraphShape` / `math:SlotIndexUniquenessShape` | `math:MalformedTensorComputationGraph` / `math:DuplicateArgumentSlotIndex` |
| A weight tensor names its parameter space | `math:WeightTensorShape` | `math:UnframedWeightTensor` |

## Anonymized external-corpus coverage

[`design/MATHEMATICS-EXTERNAL-CORPUS-CROSSWALK.md`](./design/MATHEMATICS-EXTERNAL-CORPUS-CROSSWALK.md)
is the public, anonymized audit of a private comparison snapshot. Its 95 unique topics each receive
exactly one reviewed disposition: `REUSE`, `COMPOSE`, `EXTEND`, `MINT`, or `PROFILE`. The ledger is
pinned to the GMEOW base revision, names only reusable public mathematics, and deliberately excludes
the source project's identity, paths, revision, and local vocabulary.

Five positive fixtures and six minimal counterexamples exercise the newly shared frames for
persistent homology, dimensional reduction, Hamiltonian systems, cellular sheaves, and Clifford
algebras/extensions. Their competency queries prove the required structure is retrievable. The exact
Clifford producer is additional runtime evidence, not a sixth flagship: the repository's five
flagship acceptance scenarios remain unchanged.

The crosswalk is a coverage decision ledger, not an imported ontology or dependency. Rows marked
`PROFILE` stay downstream because they select workflows, storage, security, agent behavior, or
domain interpretations. Mathematical coincidences, topological readings, and representation claims
remain framed, provenance-bearing claims; they never become intrinsic ontology axioms by appearing
in the comparison corpus.

## The flagship acceptance manifest — the depth bar as a typed contract

The layer's depth is defined by five flagship acceptance scenarios — the symmetry groups of E8, how
homomorphic encryption works, complex proofs as process, a universal R → `math:` bridge, and an AI
describing its own structure. Each has a worked example, a competency question that pins it, and a
counter-example that proves its gate bites. The acceptance bar *itself* is reified as a typed,
queryable object rather than left as prose: a `gmeow:FlagshipScenario` (authored in
[`examples/flagship-acceptance.ttl`](./examples/flagship-acceptance.ttl)) binds each scenario to the
five artifacts that realize and enforce it —

- `gmeow:demonstratedByExample` → the worked, self-contained fixture under `tests/conformance-fixtures/`,
- `gmeow:demonstratedByCompetency` → the `gmeow:CompetencyQuestion` that pins it,
- `gmeow:demonstratedByProducer` → the native producer entrypoint (`math::producers::*`) that emits it,
- `gmeow:guardedByCounterExample` → the minimal violation under `tests/counter-examples/`,
- `gmeow:enforcesFailureClass` → the `math:MathConformanceFailure` subclass its gate raises.

The wiring is gated on three static surfaces (the module/examples vs. `tests/` dataset split forces
the split) **plus execution**: the shared `gmeow:FlagshipScenarioShape` (SHACL cardinality, producer
now required) and the thin slice `math:FlagshipScenarioShape` (failure-range) with `ex:saFlagshipCoverage`
(structural) prove the five are present and fully linked to a real failure class. The explicit cached
slice-spec producer resolves every competency reference into `tests/competency.ttl`, verifies the
registered green (`cqExpectRow`) question and query file, and executes the declared positive and
negative cells. The production `stage-math-producers` runs the native producers once and graph-compares
their seven pinned fixtures; read-only authenticated-bundle conformance covers all ten emitted producer
graphs. A scenario that is not fully wired is the typed failure `math:UnwiredFlagshipScenario` — the
depth bar cannot silently regress, and no test rebuilds the corpus to prove it.

| Rule | Gate | Failure class |
| --- | --- | --- |
| A flagship scenario binds all five artifacts (incl. a native producer) to a real conformance-failure subclass | `gmeow:FlagshipScenarioShape` (shared SHACL) | `gmeow:UnwiredFlagshipScenario` |
| The five canonical scenarios are all present and fully wired | `ex:saFlagshipCoverage` (structural) | — |
| Each competency reference is a registered, green question with an existing query file | cached slice-spec producer verdict | — |
| Each counter-example raises exactly its class and each worked example is clean | cached slice-spec producer verdict | — |
| Each native producer emits its authenticated graph and every pinned fixture agrees | `stage-math-producers` plus read-only `conformance_math_producers` | — |

### Tensor type descriptors and admitted values

`math:expressionValueSpace` explicitly interprets an ExpressionType descriptor as
the Set of mathematical values it admits. The descriptor and Set remain separate
objects. A tensor value space reflects its structured element format and shape
in the declared symbolic context; it is distinct from the natural-number domain
of an extent and the parameter-vector space of a trained model. The seam is
optional for general types, and does not read or validate tensor payload members.

ONNX input and initializer free declarations name that Set as `variableDomain`.
Equal structural types share their descriptor and value space in one lift. A
source input type or initializer header establishes the authoritative leaf
domain; compatible later annotations retain their own type metadata without
replacing it. Conflicting element formats, known ranks, concrete extents or
symbolic equalities among annotations of the same expression are refused.
These are local source-metadata checks, not whole-graph shape inference or
operator-schema execution. Unknown rank and unstated extents may be
compatibly refined; the original declaration keeps its admitted domain.
Legacy input declarations repeating initializer names are checked after the
header establishes the identity and domain.

Shape and type identities use tagged, byte-length-framed structural keys,
including axis count and a separate unknown-rank tag. Rendered labels are not
identity: symbolic `3` differs from concrete 3, symbolic `?` differs from an
unstated extent, and delimiters inside symbol names cannot change the axis family.
These repairs preserve typed metadata independently of display spelling and
payload omission.

## Tensor shape and axis integrity

The canonical tensor profile declares one nonnegative integer `tensorRank`
per `TensorShape` and one nonnegative integer `axisIndex` per `TensorAxis`.
The datatype unions admit the base and derived XSD integer types; separate
`ValueRangeConstraint` laws reject negative values. Decimal, floating-point,
string and malformed integer literals do not satisfy the integer-family profile.

The supplied rank equals the count of distinct `shapeAxis` nodes. Each index
is less than its own parent shape's rank, and numeric indices are unique within
that parent. With nonnegative integer positions, these conditions imply exactly
the contiguous family zero through rank minus one. Independent shapes can each
use axis zero. Equality compares numeric values, so alternate integer lexical
forms or datatypes do not create distinct positions.

The count law uses the existing `AggregateConstraint` COUNT/DISTINCT satellite.
Its projection has no group for a shape with no axis rows; the separate
positive-rank presence law covers that empty-group case. Explicit rank zero
with no axes is a scalar. Rank zero with an axis violates the index bound;
a shape with no declared rank is incomplete. An absent `tensorShape` remains
an unknown shape, not an inferred scalar.

An axis has at most one concrete nonnegative integer `axisExtent`, at most
one `symbolicExtent` naming a `FreeVariableDeclaration`, or neither.
Concrete and symbolic declarations cannot coexist. A disclosed zero length is
a concrete extent; an unstated length has neither property. Symbolic declarations
retain their existing typed `variableDomain` obligation; the example uses
`math:naturalNumbers` for an unresolved counting length. This does not assign
that domain to arbitrary tensor values or expression declarations.

Shape disclosure remains optional on `WeightTensor` and `ExpressionType`.
The object maxima name their actual `TensorShape` filler, and the symbolic
extent maximum names `FreeVariableDeclaration`. No new global functionality,
shape engine, counting builtin or authored validation surface is introduced.

See [the ordinary shape declarations](examples/tensor-shapes.ttl) and
[the design contract](design/MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md#declared-tensor-shape-consistency).
These laws describe source consistency; they do not load tensor payloads,
execute operators, prove symbolic dimensions equal or establish whole-graph
shape inference. Native, produced and installed-consumer acceptance requires
its own actual evidence; no such execution is claimed by these declarations.

Each law has a control in the slice tests. One conforming fixture,
[tensor-shape-consistent.ttl](tests/conformance-fixtures/tensor-shape-consistent.ttl),
satisfies all eight laws, and eight counter-examples under
`tests/counter-examples/` each break one law while keeping the others:
a negative rank, a negative index, a negative extent, a rank that disagrees
with the number of axes, a positive rank with no axis, an index equal to the
rank, an index used by two axes of one shape, and an axis with both extent
forms. Each conformance cell names the shape its law projects to. The cells
for the three bounds name the class shape and make no claim that it is the
only reporter, because a bound is also carried by its own constraint shape.
Two structural assertions pin the parameters and concluding comparisons of
the laws themselves.

## Algorithm-tagged digest literals

`gmeow:blake3_256Digest` names the plain unkeyed BLAKE3 hash mode with its
32-byte default output. `gmeow:sha256Digest` names SHA-256 from NIST FIPS 180-4.
Each value retains its algorithm identity and the ordered 32 digest bytes;
the lexical form is exactly 64 lowercase hexadecimal digits, with no prefix,
whitespace or language tag. The reference to `math:Sequence` records the
ordered nature of the bytes; these datatype resources are not themselves
sequence instances or function objects.

RDF literal term equality preserves both the exact lexical form and datatype
IRI. Use `sameTerm` for that comparison: equal hexadecimal spellings with
different algorithm datatype IRIs remain distinct terms. Neither datatype is
an alias of `xsd:string`, `xsd:hexBinary` or the other algorithm datatype
(Principles 2, 4 and 17).

The input is the exact supplied byte sequence. A scheme identifier or a digest
of a canonical model must retain that meaning rather than be relabeled as a
digest of different artifact bytes. An actual input may contain domain-tag
bytes; the datatype does not prohibit input byte patterns. BLAKE3 keyed hashing,
key derivation and other output lengths are separate operations. SHA-512/256,
truncations and HMAC results are not SHA-256 digest values of the original input.

These declarations define the values and lexical contracts without installing
parsers, computing hashes or verifying artifacts. Native RDF transport can
retain the literals opaquely. They do not claim intrinsic native datatype
admission, custom value-space equality or executed lexical validation. The
existing `contentDigest` contract and its producer representations are unchanged.
The authoritative sources and precise specification sections are listed in
[the mathematics references](design/MATHEMATICS-REFERENCES.md#algorithm-tagged-digest-datatypes).

### Preserve supplied MD5 identity

`gmeow:md5Digest` retains MD5 identity and its ordered 16 output bytes.
Its lexical form is exactly 32 lowercase hexadecimal digits, without a prefix,
whitespace or language tag. The input is the exact supplied byte sequence;
actual domain-tag bytes remain part of that input. Separate algorithm datatypes
retain their own identities, even when they describe the same artifact.

RFC 1321, published in April 1992, defines the algorithm and output order.
It is informational and does not specify an Internet standard. This datatype
supplies no cryptographic security or verification claim, parser, hash executor
or custom value-equality implementation. The existing RDF term-identity and
`math:Sequence` reference contracts apply. The declaration does not change
`contentDigest` ranges or migrate a producer or reader (Principles 2, 4 and 17).
