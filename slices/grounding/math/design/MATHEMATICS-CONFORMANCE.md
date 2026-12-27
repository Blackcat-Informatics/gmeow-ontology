<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Mathematics — Conformance and the Gate Matrix

[Grounding](../../README.md) · [Mathematics](../docs.md) · [Logic](../../logic/docs.md) · [Language](../../lang/docs.md)

Read each row as an obligation and the evidence needed to accept it. The
[module](../module.ttl) supplies the declarations, the [fixture registry](../tests/example-conformance.ttl)
binds examples to expected findings and the [competency registry](../tests/competency.ttl)
identifies questions. Distinguish the evidence of a particular producer run
from the design requirement. See also [logical conformance](../../logic/design/LOGIC-CONFORMANCE.md).

## The gate taxonomy

Each row names its primary check. More than one check can observe a defect.

- **Canonical axiom** — subsumption, disjointness and signatures interpreted by
  the native reasoner. OWL is a projection.
- **SHACL Core** — generated class, value, cardinality and datatype constraints.
  A qualified maximum limits the number of matching values. It does not require
  a value or rule out values of another type. For a required path, inspect its
  presence check independently. See [validation](../../logic/design/LOGIC-VALIDATION.md).
- **SHACL-SPARQL** — constraints that need a query (uniqueness across a set, cross-node
  cardinality-by-role, contiguity), authored as `logic:` rules and projected to
  `sh:SPARQLConstraint`.
- **source-lint** — a Rust source-level check over the slice TTL before folding (the discipline that
  catches string-only computable expressions and dangling references early).
- **Rust validator** — a native check for obligations that genuinely need specialized execution
  (normalization identity and kernel totality); slot contiguity is already a canonical
  `logic:Constraint` projected to SHACL-SPARQL.
- **competency query** — a `queries/competency/*.rq` that must return the expected answer on the
  slice examples; a competency failure is a coverage gap, not a data violation.
- **projection test** — an acceptance query over a generated lowering that fails if loss is
  unrecorded or preservation is mis-declared.

Subclasses of `math:MathConformanceFailure` classify failure situations.
Canonical logic axioms and constraints state the obligations. In the SHACL
projection, generated property shapes can carry a failure class IRI from
`gmeow:enforcesFailureClass`. The report bridge looks up that IRI by source
shape and records it on the finding. The finding also carries evidence such
as the component, focus node, path and value, so consumers can distinguish
different violations that share a class.

## The gate matrix

### Expression and mathematical-core rules

| Rule | Primary gate | Failure class |
|---|---|---|
| A computable expression is not represented only by a string literal | source-lint + SHACL-SPARQL | `math:StringOnlyComputableExpression` |
| An `ApplicationExpression` has exactly one operator | SHACL Core | `math:ApplicationOperatorCardinality` |
| Each `ArgumentSlot` has exactly one index and one expression | SHACL Core | `math:MalformedArgumentSlot` |
| Slot indexes are unique per application | SHACL-SPARQL (`math:ArgumentSlotIndexUniquenessConstraint`) | `math:DuplicateArgumentSlotIndex` |
| Slot indexes are non-negative, zero-based, and contiguous | canonical `logic:Constraint` → SHACL-SPARQL (`math:ArgumentSlotContiguityConstraint`), composed with the non-negative and uniqueness gates | `math:NonContiguousArgumentSlots` |
| Every variable occurrence is bound or explicitly declared free | SHACL-SPARQL | `math:UnscopedVariableOccurrence` |
| A node in an expression position carries a `math:` type the expression grammar recognizes — a mistyped class, a `math:MathematicalStatement`, or a bare `math:VariableOccurrence` in an expression slot is refused rather than degraded to an opaque leaf | Rust validator (native expression lowering; recognizing an authored node against the grammar is a graph traversal, not a flat relational join) | `math:UnrecognizedExpressionType` |
| A `math:NumberLiteral` carries its `math:literalValue` — a literal's whole content is its value, so without one the expression containing it has no computable structural identity | Rust validator (native expression lowering; the value is read during interning) | `math:NumberLiteralMissingValue` |
| The `math:argumentSlot` / `math:slotExpression` graph of an application or binding expression contains no cycle back through a node already being lowered | Rust validator (native graph-traversal cycle guard; cycle detection over an authored graph is not a flat relational join, so there is no SHACL/Datalog derivation) | `math:CyclicExpressionGraph` |
| Lowering an application or binding expression does not recurse past the native lowering's maximum supported expression-graph depth | Rust validator (native recursion-depth guard; the SAME "no flat relational join" reasoning as the cycle guard above) | `math:ExpressionDepthExceeded` |
| A free variable declares type/domain context | SHACL Core | `math:UntypedFreeVariable` |
| A `SymbolReference` resolves to exactly one local `math:MathematicalSymbol`; external identifiers align from that symbol | SHACL Core derived from the exact-one OWL restriction | `math:UnresolvedSymbolReference` |
| A `math:compilesToLogicFormula` edge goes from a propositional expression to a `logic:Formula` and carries a typed preservation judgment on the expression | SHACL-SPARQL: `math:LogicLoweringDenotationKindRequiredConstraint` and `math:LogicLoweringPreservationRequiredConstraint` require the companions, `math:LogicLoweringDeclaredConstraint` checks their values | `math:UndeclaredLogicLowering` |
| A theorem/lemma/… role is asserted under a theory context (not as unconditional truth) | SHACL-SPARQL | `math:UnscopedStatementRole` |
| A `FormalVerificationResult` is grounded as an observation with a vantage | SHACL-SPARQL (`math:FormalVerificationResultVantageGroundingConstraint`, a conditional-existence rule over the grounding observation and its vantage) | `math:UngroundedVerificationResult` |
| A `math:Theorem` or statement carrying `math:statementRole math:roleTheorem` has one named theory. An in-graph `math:Proof` targets that statement through `math:provesStatement`, or the statement declares a resource as its `math:externalWarrant` | Theory scope and `math:TheoremWarrantConstraint` | `math:UngroundedTheoremClaim` |
| Every `math:ArithmeticOperation` carries its signature — a `math:operatorDomain` and a `math:operatorCodomain`, each a `math:NumberSystem` (the required-exactly-one restriction targets the class, so all eight operators are framed) | SHACL Core target, with qualified upper bounds declared in [the module](../module.ttl) | `math:UnframedOperator` |
| A `math:ClosedFormFunction` names both its body (`math:definingExpression`) and its formal argument (`math:formalArgument`); its `math:functionParameter`s are unconstrained (0..n), and its `math:domain`/`math:codomain` come from the inherited `math:Function` gate | SHACL Core target, with qualified upper bounds declared in [the module](../module.ttl) | `math:UnboundClosedForm` |

### Normalization identity rules

`math:normalForm` stays a plain edge from an expression to its declared normal form; the attributed
reason FOR that edge is the mediating `math:NormalizationDeclaration`, naming the source
(`math:normalizes`), the target (`math:normalizesTo` — the SAME object the `math:normalForm` edge
names), the `math:NormalizationStrength` the claim is held at, and, for a claim coarser than
structural, the `math:NormalizationProcedure` that licenses it. "These formulas are the same" is an
inferential act, not a lexical fact, so the gates below enforce that a normal-form claim is always
declared, that every declaration commits to a named strength (rather than silently discharging the
whole contract for free), that a structural-strength claim is checked directly against the computed
`math:structuralKey` digests, and that a coarser claim is attributed to a vantage and a procedure.
The structural-key digest itself is a computed projection of an expression's AST — never an
independently authored value — so it may drift from its own recomputation, leak surface-stratum
material into an identity computation that must stay structural, or be claimed for an expression the
grammar rejects — or, before any of that is even decided, the authored `math:structuralKey` usage
itself might not be a well-formed singleton literal in the first place; the four Rust-validator rows
below are the SAME architectural shape as `math:MalformedDimension` / `math:NonPositiveDefiniteNorm` /
`math:AsymmetricGramMatrix` (a plain Rust computation over the frozen reasoned graph, never a
divergent second source), so none of them carries a backing `logic:Constraint`.

| Rule | Primary gate | Failure class |
|---|---|---|
| Every `math:normalForm` edge from a source expression to a target expression has a `math:NormalizationDeclaration` naming that same pair (`math:normalizes` the source, `math:normalizesTo` the target) — a normal-form claim is never a bare edge | SHACL-SPARQL (`math:UndeclaredNormalFormConstraint`, a closed-world conditional-existence rule) | `math:UndeclaredNormalForm` |
| A `math:NormalizationDeclaration` names exactly one `math:normalizationStrength` | SHACL Core: a class-scoped closed-world entry requires a value of any type, and a maximum qualified on `logic:Thing` allows only one | `math:UndeclaredNormalizationStrength` |
| A `math:NormalizationDeclaration`'s `math:normalizationStrength` names one of the four closed `math:NormalizationStrength` rungs — the WHICH-FOUR half the count restriction above cannot see, since counting reaches exactly one value and stops. Tested by IRI membership rather than by the value's asserted type, so it decides identically in the shipped bundle and in a consumer's graph that merely cites a rung | SHACL-SPARQL (`math:NormalizationStrengthValueConstraint`'s `logic:termIn` formula in `module.ttl`) | `math:UndeclaredNormalizationStrength` |
| A `math:NormalizationDeclaration` held at `math:structuralNormalization` has a `math:normalizes` source and a `math:normalizesTo` target whose `math:structuralKey` digests agree (and neither is missing) — structural identity is decided directly against the computed digests, never asserted on faith | SHACL-SPARQL (`math:FalseStructuralNormalizationClaimConstraint`, a closed-world digest-equality rule) | `math:FalseStructuralNormalizationClaim` |
| A `math:NormalizationDeclaration` held at any strength coarser than `math:structuralNormalization` carries a `math:normalizationProcedure`, is named by a `gmeow:Observation` (via `gmeow:observationResult`) that itself carries a `gmeow:vantage`, and carries a `logic:preservationKind` — a coarser-than-structural equivalence is a claim held by a vantage, attributed to a procedure, and preservation-judged, never asserted for free | SHACL-SPARQL (`math:UnattributedNormalizationConstraint`, a closed-world conditional-existence rule) | `math:UnattributedNormalization` |
| A `math:MathematicalExpression`'s `math:structuralKey` usage, when asserted, is a well-formed singleton literal — never two or more asserted values (of any kind), nor a single non-literal value, either of which can never be safely read as "the first value found" without silently masking a contradictory or ill-typed second value | Rust validator | `math:MalformedStructuralKey` |
| A `math:MathematicalExpression`'s authored `math:structuralKey` equals the digest recomputed from its own structure by the `math:` expression lowering — the key is a computed projection of the expression's α-equivalence class identity, never an independently authored value | Rust validator | `math:StructuralKeyDrift` |
| A `math:NormalizationDeclaration`'s structural-identity computation is not contaminated by surface-stratum material — the declaration itself, its `math:normalizes` source, or its `math:normalizesTo` target carries no `math:rendersAs` edge crossing into the computation | Rust validator | `math:SurfaceLeakInNormalForm` |
| A `math:MathematicalExpression` carries an authored `math:structuralKey` only when the `math:` expression lowering accepts its own AST as well-formed — a structural-identity claim cannot be made for an expression the grammar itself rejects | Rust validator | `math:StructuralKeyOnRejectedExpression` |

### Numbers-and-sets rules

| Rule | Primary gate | Failure class |
|---|---|---|
| A `math:Number` declares the number system it belongs to | SHACL Core | `math:UnsituatedNumber` |
| Exact integer, rational and dimensioned division rejects a zero divisor | Native numeric cross-check, `BuiltinError::ZeroDivisor` | `math:ZeroDivisor` |
| Checked integer arithmetic and exact rational normalization report values outside the selected carrier | Native numeric cross-check, `BuiltinError::Overflow` | `math:Overflow` |
| A `math:ApproximateValue` names the exact number it approximates and its error | SHACL Core | `math:ExactApproximateConflation` |
| A named constant is an exact individual, not a decimal literal | SHACL Core | `math:ConstantAsDecimalLiteral` |
| A signed-extended-real slot holds a finite number (either sign), `math:PositiveInfinity`, or `math:NegativeInfinity` | SHACL-SPARQL (`math:ExtendedRealValueConstraint`, a finite-numeric-or-one-of-two-poles disjunction) | `math:MalformedExtendedReal` |
| An intensional set's member condition denotes a `logic:` formula, not a string | SHACL-SPARQL (`math:SetBuilderMemberConditionNodeKindConstraint`, the `logic:` node-kind gate) | `math:StringOnlyMemberCondition` |
| A complement names its ambient space and its complement-semantics | SHACL Core | `math:UnqualifiedComplement` |
| A set is extensional or intensional, not silently both | SHACL-SPARQL | `math:AmbiguousSetExtent` |
| A `math:Interval` names both endpoints and both endpoint inclusions (inclusion is never silently omitted) | SHACL Core: a class-scoped closed-world entry requires each endpoint, a qualified lower bound requires each inclusion, and an upper bound limits each to one value | `math:UnderspecifiedInterval` |
| A `math:Function` declares its domain and codomain | SHACL Core | `math:UnframedFunction` |
| A `math:PiecewiseFunction` declares at least one `math:hasPiece`, and every `math:FunctionPiece` names exactly one `math:pieceDomain` (a `math:Interval`) | SHACL Core target, with qualified upper bounds declared in [the module](../module.ttl) | `math:UnderspecifiedPiecewiseFunction` |

### Algebra rules

| Rule | Primary gate | Failure class |
|---|---|---|
| An algebraic structure declares its underlying set, operation, and axioms | SHACL Core | `math:IncompleteAlgebraicStructure` |
| A ring declares the distributivity law tying its two operations together | SHACL Core | `math:NonDistributiveRing` |
| A homomorphism declares its preserved operation and preservation law | SHACL Core | `math:UnderspecifiedHomomorphism` |
| A `math:GroupAction` declares exactly one typed `math:Group` actor through `math:actingGroup` | SHACL Core derived from canonical GroupAction all-values, closed-path and maximum-qualified-cardinality restrictions (`math:GroupAction-shape`) | `math:MalformedGroupActionActor` |
| A preservation law denotes a `logic:` formula, not a string | SHACL-SPARQL (`math:PreservationLawNodeKindConstraint`, a path node-kind rule projected as a SPARQL-AF constraint) | `math:StringOnlyPreservationLaw` |
| A Lie group declares its root system; a Weyl reflection group declares its required typed root-system anchor | SHACL Core | `math:IncompleteLieStructure` |
| A root system declares its Cartan matrix, Weyl group, and rank | SHACL Core | `math:IncompleteLieStructure` |
| A full automorphism group is anchored to the structure whose complete automorphisms it collects | SHACL Core | `math:UnanchoredAutomorphismGroup` |
| A homomorphic-encryption scheme declares its homomorphic operation, hardness assumption, and noise model | SHACL Core | `math:UnderspecifiedEncryptionScheme` |
| The E8 root-system invariants (240 roots, rank 8, Weyl order 696,729,600) are the pinned answer | competency query | a mistyped invariant fails the exact-match competency gate |
| A root system claiming the E8 fingerprint (240 roots, rank 8) declares the true Weyl order 696,729,600 | SHACL-SPARQL | `math:WrongE8WeylOrder` |
| A `math:CliffordAlgebra` declares its scalar field, signature, basis, grading, exact dimension, pseudoscalar square, involution, basis blade, carrier, product, and axioms | SHACL Core derived from canonical restrictions | `math:IncompleteCliffordAlgebra` |
| A `math:CliffordExtension` names its base algebra, extended algebra, and extension generator | SHACL Core derived from canonical restrictions | `math:IncompleteCliffordExtension` |
| A `math:CliffordModuleDecomposition` names both summands and carries a true exact split/join witness | SHACL Core derived from canonical restrictions + native producer test | `math:IncompleteCliffordExtension` |

The Weyl root anchor is authored as canonical `logic:subClassOf` restrictions on
`math:hasRootSystem`: an `allValuesFrom math:RootSystem` restriction with an anonymous
`logic:ClosureEntry` selecting `logic:ClosedWorldClosure` for that class-local required path.
The entry by itself derives `sh:minCount 1` and the restriction derives
`sh:class math:RootSystem`, without an existential root witness in the reasoned core.
It has no maximum root cardinality and preserves the inherited group frame. A Weyl group is not
universally a full `math:AutomorphismGroup`; E8 explicitly carries both types and both anchors.
The full automorphism-group restriction, closure policy and failure remain independent.

The [algebra charter](MATHEMATICS-ALGEBRA.md) gives the context for the
formula and action records. Keep declared formulas, example-level consequences
and [projection losses](MATHEMATICS-PROJECTIONS.md#the-loss-ledger) separate.

### Measure-and-dimension rules

| Rule | Primary gate | Failure class |
|---|---|---|
| A `math:Measure` declares its measurable space and total mass (a non-negative number or `math:PositiveInfinity`) | SHACL Core for the space and for exactly one mass, whose presence a class-scoped closed-world entry requires; SHACL-SPARQL for the value of the mass (`math:MeasureTotalMassValueConstraint`) | `math:IncompleteMeasure` |
| A `math:ProbabilityMeasure` has total mass one | SHACL Core | `math:ProbabilityMeasureMassViolation` |
| A `math:MeasureEvaluation` names all three of its evaluated measure, measured subset, and result (so μ(A) is comparable, not a display string) | SHACL Core for exactly one of each; a class-scoped closed-world entry requires the result | `math:UnderspecifiedMeasureEvaluation` |
| A `math:MeasureEvaluation`'s `math:measureResult` is non-negative — a finite non-negative number or `math:PositiveInfinity`, never `math:NegativeInfinity` (a measure is non-negative) | SHACL-SPARQL (`math:MeasureResultNonNegativeConstraint`, the `logic:` finite-numeric and non-negativity formula) | `math:UnderspecifiedMeasureEvaluation` |
| A `math:Integral` names its integrand, domain, and the measure it integrates against | SHACL Core | `math:IncompleteIntegral` |
| Every `math:Quantity` carries a `math:Dimension` | SHACL Core | `math:UndimensionedQuantity` |
| A `math:RatioQuantity` has one `math:QuotientReferenceFrame`, whose numerator and denominator components are each one typed reference frame | SHACL Core derived from canonical all-values restrictions, closed required paths and qualified maxima; registered generic frame controls | `math:IncompleteRatioFrame` |
| A `math:DerivedDimension` declares a non-empty exponent structure, each cell raising a `math:BaseDimension` to an exact-rational power, and a `math:DimensionalExpression` combines at least two operands | SHACL Core | `math:MalformedDimension` |
| An expression is dimensionally homogeneous — a `math:DimensionalExpression`'s operands share one dimension, and a `math:Integral`'s declared result dimension equals its integrand's dimension combined with its measure's — computed from the exact-rational ℚ⁷ exponent vectors | Rust validator (the exact executable lowering of the `logic:` laws `math:dimensionalHomogeneityLaw` / `math:integralDimensionCompositionLaw`) | `math:DimensionalInhomogeneity` |
| An authored `math:dimensionVector` string matches the canonical render of the structured exponents (a computed projection, never a divergent second source) | Rust validator | `math:MalformedDimension` |

A dimension vector has seven rational exponents. Multiplication of quantities
adds their exponent vectors. The [module](../module.ttl) expresses equal-dimension
requirements with `math:dimensionalHomogeneityLaw` and the integral composition
rule with `math:integralDimensionCompositionLaw`. The corresponding constraints
are `math:DimensionalHomogeneityConstraint` and
`math:IntegralDimensionCompositionConstraint`. The native lowering uses
the reasoned graph and exact exponent arithmetic to report
`math:DimensionalInhomogeneity`. A malformed exponent such as a zero
denominator has its own failure class.

For the finite real Gram calculation, distinguish source completeness from
[the numeric consumer's symmetric fill](MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md#inner-products-and-defining-forms).
Read the following checks under the selected carrier limits.

| Rule | Primary gate | Failure class |
|---|---|---|
| A `math:RationalValue` declares a non-zero `math:denominator` — `p/0` is not a rational value | SHACL-SPARQL (`math:RationalValueDenominatorNonZeroConstraint`, the `logic:` forbidden-value gate) | `math:ZeroDenominator` |
| A real Gram matrix has matching values at transposed positions | `math:GramMatrixSymmetryConstraint` and the native comparison of explicit transpose entries | `math:AsymmetricGramMatrix` |
| The real symmetric form inducing the norm, or a Gram matrix claimed positive definite, has strictly positive LDLᵀ pivots | Native exact-rational calculation for admitted inputs. Check the declarations separately with `math:NormPositiveDefiniteConstraint` and `math:GramPositiveDefiniteConstraint`. | `math:NonPositiveDefiniteNorm` |

### Analysis-and-geometry rules

The [analysis charter](MATHEMATICS-ANALYSIS-AND-GEOMETRY.md) distinguishes the
existence of a declaration from satisfaction of its law. For example,
`math:convexityLaw` expresses a midpoint inequality in the chosen signature.
Its presence cannot establish the inequality at all real weights.
`math:compactnessBoundary` and `math:smoothnessBoundary` mark unsupported
obligations in this profile. Smoothness and analyticity remain distinct.

| Rule | Primary gate | Failure class |
|---|---|---|
| Each `math:ArgumentSlot` has exactly one index and one expression | SHACL Core | `math:MalformedArgumentSlot` |
| Slot indexes are unique within one application/binder | SHACL-SPARQL | `math:DuplicateArgumentSlotIndex` |
| Slot indexes form the strict zero-based contiguous sequence 0..n−1 | canonical `logic:Constraint` → SHACL-SPARQL | `math:NonContiguousArgumentSlots` |
| Each `math:SymbolReference` resolves to exactly one local `math:MathematicalSymbol` | SHACL Core | `math:UnresolvedSymbolReference` |
| A `math:VariableOccurrence` resolves to a declaration (bound or explicitly free) | SHACL Core | `math:UnscopedVariableOccurrence` |
| A binder binds a variable over a body | SHACL Core | `math:MalformedBindingExpression` |
| Formula lowering requires `math:denotesProposition`, a `logic:Formula` target and a declared `logic:PreservationKind` | SHACL-SPARQL: `math:LogicLoweringDenotationKindRequiredConstraint` and `math:LogicLoweringPreservationRequiredConstraint` require the companions, `math:LogicLoweringDeclaredConstraint` checks their values | `math:UndeclaredLogicLowering` |
| A `math:Derivative` names what it differentiates, its variable, and its order | SHACL Core | `math:UnderspecifiedDerivative` |
| A `math:Limit` names its expression and its limit point (mode optional) | SHACL Core | `math:UnderspecifiedLimit` |
| A `math:Series`/`math:Sequence` carries a `math:Convergence` naming what it converges to and the mode | SHACL Core | `math:UnderspecifiedConvergence` |
| A `math:LimitResult` names its `math:limitOutcome`, and its `math:limitResultValue` agrees with that outcome (a finite value for `math:convergesFinitely`; `math:PositiveInfinity`/`math:NegativeInfinity` for the divergent poles; none for `math:divergesWithoutLimit`) | SHACL Core (missing outcome — paired exact-one restrictions on `math:limitOutcome` in `module.ttl`); SHACL-SPARQL (`math:LimitResultOutcomeValueConstraint`, the outcome↔value agreement) | `math:UnderspecifiedLimitResult` |
| Continuity/connectedness/separation(T0–T4) are declared, not assumed — each backed by a first-order `logic:Formula` law; compactness backed by a `logic:SecondOrder` boundary record | SHACL Core (backed by `math:continuityLaw`/`math:connectednessLaw`/the separation laws; `math:compactnessBoundary`) | `math:UndeclaredTopologicalProperty` |
| Every `math:AnalyticProperty` resolves through `math:definingLaw` to a real first-order `logic:Formula` (`math:nonAffinityLaw`, `math:convexityLaw`, `math:boundednessLaw`) or an honest `logic:SecondOrder` boundary record (`math:smoothnessBoundary`) — a monotonicity/analytic claim is never a bare flag | SHACL-SPARQL (`math:AnalyticPropertyBackedConstraint`, a class-guarded existence of `math:definingLaw`) | `math:UnbackedAnalyticProperty` |
| A `math:Manifold` declares its dimension and its structure kind | SHACL Core | `math:UnderspecifiedManifold` |
| A `math:Chart` names its domain, coordinate map, and target coordinate space | SHACL Core | `math:UnderspecifiedChart` |
| A chart's target space (and a tangent space) has the same dimension as its manifold | SHACL-SPARQL | `math:DimensionMismatch` |
| A `math:MetricSignature`'s `p + q` equals the manifold's dimension, and its `(p, q)` split agrees with the structure kind (Riemannian ⇒ `q = 0`; Lorentzian ⇒ exactly one timelike) | SHACL-SPARQL | `math:DimensionMismatch` |
| A `math:Compactification` names all four roles (original space, compactifying map, compactified space, boundary at infinity); a `math:ConformalCompactification` additionally names its conformal factor | SHACL Core target, with qualified upper bounds declared in [the module](../module.ttl) | `math:UnderspecifiedCompactification` |
| **A `math:Complement` names its ambient space and its complement-semantics** | SHACL Core | `math:UnqualifiedComplement` |
| A `math:PersistentHomology` activity names a mathematical input. A `math:ScalarPersistentHomology` activity also names one scalar filtration and a persistence-diagram output. | SHACL Core derived from canonical restrictions | `math:IncompletePersistentHomologyAnalysis` |
| `math:MultiparameterPersistence` names one multiparameter filtration as input and a persistence module as output. `math:ZigzagPersistence` names one zigzag diagram as input and a barcode as output. | SHACL Core derived from canonical restrictions | `math:IncompletePersistentHomologyAnalysis` |
| A `math:HamiltonianSystem` names its smooth state space, symplectic form, Hamiltonian function, and generated flow | SHACL Core derived from canonical restrictions | `math:IncompleteHamiltonianSystem` |
| A `math:CellularSheaf` names its base complex, at least one stalk, and at least one restriction map | SHACL Core derived from canonical restrictions | `math:IncompleteCellularSheaf` |
| A `math:Connection` names what it is a connection ON — a `math:CellularSheaf` (`math:connectionOfSheaf`) or an `math:Atlas`/bundle (`math:connectionOn`) | SHACL Core derived from canonical restrictions | `math:IncompleteConnection` |
| A `math:ParallelTransport` names both its `math:transportConnection` (the rule) and its `math:transportAlong` (the path) | SHACL Core derived from canonical restrictions | `math:IncompleteParallelTransport` |
| A `math:Holonomy` names both its `math:holonomyLoop` (the closed loop) and its `math:holonomyOf` (the connection whose transport it composes) | SHACL Core derived from canonical restrictions | `math:IncompleteHolonomy` |
| A `math:Cell` declares its `math:cellDimension` — an undimensioned cell cannot sit in a `math:CellComplex`'s graded boundary chain | SHACL Core | `math:IncompleteCell` |
| A `math:CellIncidence` names its `math:incidenceCoface`, `math:incidenceFace`, and `math:incidenceSign` — all three are constitutive of a signed boundary coefficient | SHACL Core | `math:UnorientedIncidence` |
| A supplied codimension-two path has its other intermediate face in the simplicial check. Supplied signed incidences have zero two-step sum per endpoint pair. | SHACL-SPARQL (`math:BoundarySquareZeroConstraint` / `math:GeneralBoundarySquareZeroConstraint`) | `math:BrokenBoundarySquareZero` |
| The coboundary partner check finds a second intermediate coface on the declared path | SHACL-SPARQL (`math:CoboundarySquareZeroConstraint`) | `math:BrokenCoboundarySquareZero` |
| The boundary/coboundary adjunction δ = ∂* holds — a boundary `math:CellIncidence` and its `math:adjointIncidence` transpose carry agreeing ±1 signs | SHACL-SPARQL (`math:BoundaryCoboundaryAdjunctionConstraint`) | `math:BrokenBoundaryCoboundaryAdjunction` |
| A `math:CochainComplex` names its `math:cochainCoboundary` — the `math:CoboundaryOperator` whose degree-plus-one maps assemble it | SHACL Core | `math:IncompleteCochainComplex` |
| A `math:Coboundary` names its `math:coboundaryOf` — the `math:CoboundaryOperator` it is an image under (c = δd) | SHACL Core | `math:IncompleteCoboundary` |
| A `math:Chain` names its `math:chainOf` — the `math:ChainComplex` it is a graded element of | SHACL Core | `math:UngroundedChain` |
| A `math:Cycle` names its `math:cycleOf` — the `math:ChainComplex` whose kernel of ∂ it lies in | SHACL Core | `math:UngroundedCycle` |
| A `math:GlobalSection` names its frame — its `math:overSheaf` carrier and its `math:sectionRegion` | SHACL Core derived from canonical restrictions | `math:IncompleteGlobalSection` |
| A `math:GlobalSection`'s `math:sectionRegion` equals the whole `math:sheafBaseComplex` of its `math:overSheaf`, never a proper subcomplex — a section typed global is not silently scoped local | SHACL-SPARQL (`math:MisscopedSectionConstraint`, a cross-node equality rule) | `math:MisscopedSection` |
| A `math:StalkAssignment` declares exactly one stalk and one integer. Each section gives the same integer in every assignment to a given stalk. | SHACL Core and SHACL-SPARQL (`math:StalkAssignmentConsistencyConstraint`) | `math:MalformedStalkAssignment` |
| A declared restriction image of a global section's source assignment agrees with the target assignment of the same section | SHACL-SPARQL (`math:SectionGluingConsistencyConstraint`) | `math:SectionGluingInconsistency` |
| A `math:RestrictionImage` names both its `math:imageSourceValue` and its `math:imageTargetValue` — the pair the map realizes for one declared source value | SHACL Core | `math:IncompleteRestrictionImage` |
| A `math:LocalSection` anchors to genuine stalk-and-restriction semantics — its `math:overSheaf` carrier and its `math:sectionRegion` | SHACL Core derived from canonical restrictions | `math:IncompleteSheafSection` |
| A `math:GluingObstruction` names its `math:obstructionOf` sheaf — an H¹ obstruction is defined only relative to the sheaf whose local-to-global lifting it obstructs | SHACL Core | `math:UnanchoredGluingObstruction` |
| A Hodge decomposition names its signal, its exact/coexact/harmonic components, its boundary operator, its carrier sheaf, its exact reconstruction residual, and its three pairwise-orthogonality inner products | SHACL Core derived from canonical restrictions | `math:IncompleteHodgeDecomposition` |
| A `math:CombinatorialLaplacian` names its `math:CellComplex`, its `math:laplacianDegree`, and both its `math:upperBoundaryOperator` and `math:lowerBoundaryOperator` | SHACL Core derived from canonical restrictions | `math:IncompleteCombinatorialLaplacian` |
| A Mapper construction names its source metric space, filter (lens) function, cover of the filter codomain, per-element clustering rule, and output nerve complex | SHACL Core derived from canonical restrictions | `math:IncompleteMapperConstruction` |

The named-complement rule requires
`math:ambientSpace` and `math:complementSemantics` (set-theoretic, orthogonal,
complex-linear, topological, or quotient/cokernel) — "the complement of X" without
an ambient space and a named semantics is ill-formed. A `math:HomologyGroup` is a
`math:AbelianGroup`, so it inherits the algebra structure gate (`underlyingSet`,
`structureOperation`, `satisfiesAxiom`); a homology-group individual that is not a
fully-framed abelian group raises `math:IncompleteAlgebraicStructure`, not a
topology failure.

### Linear-algebra-and-learning rules

A decomposition or embedding declares its inputs, policy and outputs. Assign
an interpretation to an observation with a vantage. See the
[learning charter](MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md) for the distinction
between a well-formed record and a numerical result.

| Rule | Primary gate | Failure class |
|---|---|---|
| A `math:OrthogonalComplement` names its ambient space and complement-semantics (inherited from `math:Complement`) and additionally the inner product defining it (`math:definedByInnerProduct`) | SHACL Core | `math:UnqualifiedOrthogonalComplement` |
| A `math:PCAAnalysis` declares its input, centering and scaling policy, covariance operator, eigensolver, and its component / loading / score / explained-variance / residual outputs | SHACL Core | `math:IncompletePCAAnalysis` |
| **The meaning of a residual, component, or latent dimension is a `math:ResidualInterpretationClaim` — a `gmeow:Observation` with a `gmeow:vantage` and a result — never a property (no direct meaning property is minted)** | SHACL Core | `math:ResidualMeaningAsProperty` |
| A `math:Embedding` names its source, target space, function, and model | SHACL Core | `math:UnderspecifiedEmbedding` |
| A `math:DimensionalReduction` names its input, exact non-negative target dimension, and embedding output | SHACL Core derived from canonical restrictions | `math:IncompleteDimensionalityReductionAnalysis` |
| A `math:TensorComputationGraph` declares its computation nodes, which are `math:ApplicationExpression`s reusing the argument-slot AST (so the inherited slot-uniqueness/well-formedness gates bite) | SHACL Core (`math:TensorComputationGraphShape`) + inherited SHACL-SPARQL (`math:SlotIndexUniquenessShape`) | `math:MalformedTensorComputationGraph` / `math:DuplicateArgumentSlotIndex` |
| A `math:WeightTensor` names the `math:ParameterSpace` it lives in | SHACL Core | `math:UnframedWeightTensor` |
| A `math:Filtration` declares at least one stage. A `math:FiltrationStage` names its structure and an index. | SHACL Core and SHACL-SPARQL (`math:StageIndexPresenceConstraint`) | `math:UnderspecifiedFiltration` |
| Each supplied stage structure of a declared scalar `math:Filtration` names a `math:Set` through `math:topologicalCarrier`. | SHACL-SPARQL (`math:FiltrationStageCarrierConstraint`) | `math:UnderspecifiedFiltration` |
| A `math:TopologicalSpace` discloses at most one `math:topologicalCarrier`. | SHACL Core | `shacl.MaxCountConstraintComponent` |
| A `math:PersistenceLifetime` names its `math:overFiltration`, its `math:persistenceFeature`, its `math:bornAt`, and its `math:diesAt` — a finite `math:Quantity` or `math:PositiveInfinity` for an essential feature, never omitted | SHACL Core | `math:UnderspecifiedPersistenceLifetime` |
| A `math:StabilityCalibrationRecord` names its `math:calibrationEvidence`, its `math:credenceDerivationKind`, and its `math:stabilityGuarantee` — the persistence-derived credence is warranted, not a heuristic | SHACL Core | `math:UngroundedStabilityCalibration` |
| A vector-symbolic operation names the `math:VectorSpace` it composes in, the `math:Basis` fixing its coordinates, its operand vectors, its capacity descriptor, and its recovery-loss (fidelity) contract | SHACL Core derived from canonical restrictions | `math:IncompleteVectorSymbolicOperation` |
| A `math:MultiparameterFiltration` names its `math:filtrationIndexPoset` and at least one `math:hasFiltrationStage` | SHACL Core derived from canonical restrictions | `math:IncompleteMultiparameterFiltration` |
| A `math:MultiparameterFiltration`'s stages carry a genuine `math:multiIndex`, not only a single real `math:filtrationThreshold` — a nominally multi-parameter filtration must not silently degrade to the one-parameter case | SHACL-SPARQL (`math:CollapsedMultiparameterFiltrationConstraint`) | `math:CollapsedMultiparameterFiltration` |
| With at least two declared stages, one pair of coordinate positions has a fixed-coordinate witness in each direction. Each witness is a pair of stages that share a value node at one position and differ at the other. | SHACL-SPARQL (`math:MultiparameterFunctionalDependenceConstraint`) | `math:DiagonalDegenerateFiltration` |
| A `math:PersistenceModule` names its `math:moduleIndex` (the index poset) and at least one `math:structureMap` (a comparable-pair transition map) | SHACL Core derived from canonical restrictions | `math:IncompletePersistenceModule` |
| A `math:PersistenceMorphism` names both its `math:morphismSource` and its `math:morphismTarget` | SHACL Core derived from canonical restrictions | `math:IncompletePersistenceMorphism` |
| A `math:ZigzagDiagram` declares at least one `math:backwardArrow` — a zigzag with only forward arrows has collapsed to ordinary forward-only persistence | SHACL-SPARQL (`math:DegenerateZigzagDiagramConstraint`) | `math:DegenerateZigzagDiagram` |
| A `math:PersistenceModule` and a `math:PersistenceLifetime` are never the same individual — the whole algebraic functor is not the birth–death interval of a single feature | SHACL-SPARQL (paired shape over the directly-asserted `logic:disjointWith`, `math:PersistenceModuleLifetimeConflationShape`) | `math:PersistenceModuleLifetimeConflation` |

The residual-meaning rule is the charter's distinguished gate: because no direct
"meaning" property is minted, the only way to state what a residual or latent
dimension means is a `math:ResidualInterpretationClaim`, which this gate then forces
to carry its `gmeow:vantage` and result — semantic meaning read off geometry is
inference from a standpoint (Principle 9), so the property-form of meaning is
unauthorable by construction. The tensor-computation-graph rule reuses the
expression AST wholesale rather than minting a parallel structure: a graph node *is*
a `math:ApplicationExpression`, so a node with duplicate argument-slot indexes trips
the same `math:SlotIndexUniquenessShape` that guards every application and binder.
`math:PCAAnalysis` is a `gmeow:Activity` (the analysis process), its components and
residuals are result objects, and the interpretation is the held claim — the
process / result / claim separation, realized across the `math:` and `gmeow:` layers.

### Probability rules

| Rule | Primary gate | Failure class |
|---|---|---|
| A `ProbabilityValue` lies in `[0, 1]` | SHACL Core (range) + Rust numeric check | `math:ProbabilityOutOfBounds` |
| Odds/log-odds are modeled as scale transforms, not as `ProbabilityValue` | canonical axiom (disjointness) projected to SHACL Core (`math:ProbabilityScaleConflationShape`, a directly-asserted disjointness — `math:OddsValue`/`math:LogOddsValue` and `math:ProbabilityValue` share no disjoint ancestor, so the disjointness is asserted directly on the pair and the paired shape surfaces it as `sh:not [ sh:class ]`) | `math:ProbabilityScaleConflation` |
| A probability value names its probability frame/model | SHACL-SPARQL (`math:ProbabilityValueFramedConstraint`, an at-least-one choice-group over `gmeow:hasReferenceFrame`/`logic:probabilityModel`) | `math:UnframedProbabilityValue` |
| A probability value is not inferred from confidence without a declared mapping | source-lint + SHACL-SPARQL | `math:ConfidenceAsProbability` |
| A `ProbabilitySpace` has sample-space, σ-algebra, and measure objects (possibly symbolic) | SHACL Core | `math:IncompleteProbabilitySpace` |
| A `RandomVariable` has domain/codomain and a space or distribution context | SHACL Core | `math:UnscopedRandomVariable` |
| A `Distribution` has a family and a parameterization | SHACL Core | `math:MissingDistributionParameterization` |
| Each required parameter role is supplied exactly once | SHACL-SPARQL | `math:DistributionParameterRoleCardinality` |
| Parameter quantities satisfy the role's dimensional/positivity constraints | Rust validator | `math:DistributionParameterConstraint` |
| A conditional/conditional-independence assertion names its conditioning set | SHACL Core | `math:UnconditionedAssertion` |
| A probability-model lowering into `logic:` is declared for a reasoning-facing model | Rust validator | `math:MissingProbabilityModelLowering` |
| A dependency-model declaration supplies its required graph/kernel links and at least one named table outcome; these presence checks do not establish general DAG, conditional-law, factor or kernel completeness | Rust validator (missing graph or kernel links on directly exact instances route to `math:ExactPreservationViolated`) | `math:IncompleteDependencyModel` |
| A `math:ProbabilityEvent` (a measurable set of outcomes) is never also typed a `logic:Event` (an occurrent) — the measure-theoretic set-of-outcomes and the occurrence are distinct | SHACL Core (paired shape over the directly-asserted `logic:disjointWith`) | `math:ProbabilityEventOccurrentConflation` |
| An information measure declares the operands and any logarithm base and information unit required by its class | SHACL Core derived from canonical restrictions | `math:IncompleteInformationMeasure` |

### Statistics rules

| Rule | Primary gate | Failure class |
|---|---|---|
| An `Estimate` references its estimand and/or estimated parameter, and its estimator | SHACL-SPARQL for the target (`math:EstimateTargetConstraint`, an at-least-one choice-group over `math:estimatesEstimand`/`math:estimatedParameter`); SHACL Core for the estimator | `math:UnderspecifiedEstimate` |
| A `FittedModel` references data and a model specification | SHACL Core | `math:UnfittedModel` |
| A `PValue` references a test, null hypothesis, test statistic, null distribution, and tail/sidedness | SHACL-SPARQL | `math:IllFramedPValue` |
| A `ConfidenceInterval` has lower/upper bounds and a confidence level | SHACL Core | `math:IncompleteConfidenceInterval` |
| A `CredibleInterval` has a posterior context and a credible mass | SHACL Core | `math:IncompleteCredibleInterval` |
| Confidence and credible intervals are not interchanged | canonical axiom (disjointness) projected to SHACL-SPARQL (`math:IntervalKindConflationShape` — the disjointness is ENTAILED through the disjoint `math:FrequentistResult`/`math:BayesianResult` paradigm parents rather than asserted directly on the pair, so the paired shape needs the reasoned closure and is a SPARQL-AF constraint) | `math:IntervalKindConflation` |
| An `EffectSize` identifies its contrast, scale, and frame | SHACL Core | `math:UnframedEffectSize` |
| A `ModelDiagnostic` identifies the fitted model and the diagnostic method | SHACL Core | `math:UnanchoredDiagnostic` |
| A missingness mechanism is explicit where an analysis depends on it | SHACL-SPARQL | `math:ImplicitMissingness` |
| A statistical `math:CalibrationDiagnostic` is disjoint from a topological `math:StabilityCalibrationRecord` | SHACL Core derived from `logic:disjointWith` | `math:CalibrationSenseConflation` |

### Process/result/claim separation

| Rule | Primary gate | Failure class |
|---|---|---|
| An inference/analysis *process* is a `gmeow:Activity`, not typed as an `Observation` | canonical axiom (disjointness) | `math:ProcessObservationConflation` |
| A held statistical/probabilistic *result claim* is an `Observation` with a vantage | Rust validator (a cross-node obligation over `gmeow:Observation`/`gmeow:observationResult`/`gmeow:vantage`, none of which is `math:`-specific, so it carries no `generated/`-dependent SHACL twin) | `math:UngroundedResultClaim` |
| The structured *result object* (estimate, p-value, posterior) is neither the process nor the claim | canonical axiom | `math:ResultRoleConflation` |

### Projection rules

| Rule | Primary gate | Failure class |
|---|---|---|
| Every projection declares its unsupported constructs | Rust validator (`check_math_undeclared_unsupported_construct`, over authored `math:ProjectionRecord` individuals) | `math:UndeclaredUnsupportedConstruct` |
| Every projection declares a `logic:preservationKind` | Rust validator (`check_math_missing_preservation_kind`, over authored `math:ProjectionRecord` individuals) | `math:MissingPreservationKind` |
| No projection silently converts confidence to probability | Rust validator (`check_math_projection_confidence_as_probability`) | `math:ProjectionConfidenceAsProbability` |
| No projection silently drops distribution parameterization | Rust validator (`check_math_projection_dropped_parameterization`) | `math:ProjectionDroppedParameterization` |
| No projection flattens an expression AST to a string without recording loss | Rust validator (`check_math_unrecorded_projection_loss`) | `math:UnrecordedProjectionLoss` |
| A projection record cannot claim exactness while declaring dropped constructs or a conflicting preservation kind | Rust validator (`check_math_exact_projection_overclaim`, over `math:ProjectionRecord` individuals) | `math:ExactPreservationViolated` |
| A readable nonempty joint table has a unit mass sum; a directly exact network/factor graph/kernel supplies required graph or endpoint links | Rust validator (`check_math_probability_invariants`; exact-rational summation and structural-link checks, not general mathematical completeness or instance preservation proof; unreadable or overflowing table audits remain unqualified) | `math:ExactPreservationViolated` |

The [authored examples](../examples/projection-loss-ledger.ttl) illustrate checks
on recorded loss. The [executable profiles](MATHEMATICS-PROJECTIONS.md#executable-selection-and-codec-profiles)
derive a separate record for an actual request. Validating a supplied record
cannot demonstrate that a particular codec identified every omitted construct.

### Bridges / ingestion rules

The [bridge contract](MATHEMATICS-BRIDGES.md#the-shared-bridge-contract) covers
R, ONNX and proof ingestion. In a correspondence with GMEOW as source and the external
artifact as view, a lift occupies the `put` leg. A run record supplies evidence
about that operation. Establish recovery independently using the
[mnemomorphism law](../../logic/design/LOGIC-CORRESPONDENCE.md#mnemomorphism).

| Rule | Primary gate | Failure class |
|---|---|---|
| A bridge run is a `gmeow:Activity` (the executed `put`-leg occurrence, not an Observation) | canonical axiom (subclass) + structural | (structural assertion) |
| A bridge run retains a `logic:loadBearing` `math:parseSource` witness and carries the process-layer in-band witness (`logic:instantiatesSchema` / `logic:instantiatesPlan`) | SHACL Core | `math:UngroundedIngestRun` |
| A bridge's lift is lawful — its residue is carried in the `logic:mnemomorphic` witness or enumerated `unsupported`; an unsupported or silently-partial drop hard-fails | Rust validator | `math:UnliftableIngest` |
| A proof QED result object is grounded *by* an observation with a vantage (result ≠ claim) | SHACL-SPARQL (`math:FormalVerificationResultVantageGroundingConstraint`, a conditional-existence rule over the grounding observation and its vantage) | `math:UngroundedVerificationResult` |
| A `math:FittedModel` references data (`math:fittedToData`) and a model specification (`math:modelFormula`) | SHACL Core | `math:UnfittedModel` |
| A bridge run's `math:parseSource` witness HOLDS its source — verbatim (`math:retainedSource`) or by reference (`math:sourceDigest`) | SHACL-SPARQL (`math:IngestSourceHeldConstraint`) | `math:UnreadableIngestSource` |
| A `math:RIngestRun`'s witness retains its script VERBATIM — an R script is text, never blob-scale | SHACL-SPARQL (`math:RIngestSourceRetainedConstraint`) | `math:MalformedRScript` |
| A `math:ProofIngestRun`'s witness retains its derivation VERBATIM — TSTP is text | SHACL-SPARQL (`math:ProofIngestSourceRetainedConstraint`) | `math:MalformedTSTPDerivation` |
| A `math:ONNXIngestRun`'s witness NAMES the model it decoded (`math:sourceDigest`) — the model is blob-scale binary held by reference | SHACL-SPARQL (`math:ONNXIngestSourceIdentifiedConstraint`) | `math:MalformedONNXWireFormat` |
| Every `math:ArgumentSlot` of a `math:ModelFormula` carries a `math:slotExpression` — an indexed slot with no expression is a formula the lift never structured | SHACL-SPARQL (`math:ModelFormulaSlotExpressionConstraint`) | `math:UnliftableRComputation` |
| A `math:TensorComputationGraph` names the model it is the architecture OF (`math:architectureOf`) | SHACL-SPARQL (`math:TensorGraphArchitectureConstraint`) | `math:UnliftableTensorGraph` |
| A `math:ProofDependencyGraph` names the `math:Proof` it underlies (`math:dependencyGraphOf`) | SHACL-SPARQL (`math:ProofDependencyGraphAnchoredConstraint`) | `math:IllFoundedProofDerivation` |

A claimed exact recovery must identify the witness, its use and the recovered
source distinctions. Reporting a loss records the limit of the transfer.
An explicit loss cannot discharge an exact recovery claim.

The last seven rows are the **ingestion-refusal residues**, and they are gated one step later than
they are raised. Their classes name what a front-end refuses in Rust, below the graph
(`crates/math-lift/src/error.rs`): bytes that are not UTF-8 before any grammar runs, R or TSTP text
the grammar rejects, `.onnx` bytes that are not well-formed protobuf, a decoded model or derivation
with no image in `math:`. No counter-example TTL can carry malformed protobuf or invalid UTF-8, so
none of them is dischargeable by a graph fixture at the point of refusal. Each is therefore gated on
the **residue the same defect leaves when a run is emitted anyway** — a witness holding nothing, a
text run that cannot show its text, a binary run that names no digest, a formula slot with no
expression, a forward pass that is the architecture of nothing, a DAG that underlies nothing. Every
one is a `logic:Constraint` over a `logic:Formula` AST and so projects to SHACL-SPARQL. The
dialect-scoped rows are deliberately narrower than the shared one: an R or TSTP run discharges the
general hold-your-source obligation with a digest and still fails its own verbatim-retention rule,
which is what lets each counter-example isolate a single class.

### Flagship acceptance-manifest rules

The layer's five flagship acceptance scenarios (the depth bar of [`MATHEMATICS.md`](MATHEMATICS.md))
are themselves a typed, gated object, not prose. Each is reified as a `gmeow:FlagshipScenario`
(authored in `examples/flagship-acceptance.ttl`) binding the scenario to the five artifacts that
realize and enforce it: its worked example (`gmeow:demonstratedByExample`), its competency question
(`gmeow:demonstratedByCompetency`), the native producer that emits it (`gmeow:demonstratedByProducer`),
its guarding counter-example (`gmeow:guardedByCounterExample`), and the named failure class its gate
raises (the shared `gmeow:enforcesFailureClass`). The acceptance bar is thereby a contract — a scenario
that does not wire all five to a real conformance failure is `math:UnwiredFlagshipScenario`.

| Rule | Primary gate | Failure class |
|---|---|---|
| A `gmeow:FlagshipScenario` binds its example, competency, producer, counter-example, and a failure class that IS a `math:MathConformanceFailure` subclass | shared `gmeow:FlagshipScenarioShape` (SHACL Core) + thin `math:FlagshipScenarioShape` (SHACL-SPARQL) | `math:UnwiredFlagshipScenario` |
| The five canonical flagship scenarios are all present and fully wired | structural (`ex:saFlagshipCoverage`) | (structural assertion) |
| Each flagship's competency reference resolves to a registered green (`cqExpectRow`) competency question with an existing query file, and its example/counter-example files exist | explicit cached slice-spec producer verdict | (authenticated action) |
| Each counter-example raises exactly its failure class and each worked example is clean | explicit cached slice-spec producer verdict | (authenticated action) |
| Each native producer emits its authenticated graph and every pinned fixture agrees | `stage-math-producers` plus read-only `conformance_math_producers` | (producer receipt + authenticated consumer) |

A [scenario](../examples/flagship-acceptance.ttl) refers to the separate
[competency registry](../tests/competency.ttl). Checking the reference requires
both datasets. Checking the query answer additionally requires executing the query
against the selected input.

## Preservation vocabulary

Use the [projection loss ledger](MATHEMATICS-PROJECTIONS.md#the-loss-ledger)
and the [logical correspondence contract](../../logic/design/LOGIC-CORRESPONDENCE.md)
for polarity and recovery claims.

## The conformance corpus

Require both a well-formed example and a negative control for a claimed rejection.
Inspect [competency queries](../queries/competency/) for their actual conditions
and [counterexamples](../tests/counter-examples/) for the defect each isolates.
The absence of an expected row is different from an emitted conformance failure.

The matrix above is discharged by execution, not by reading: the explicit cached slice-spec
producer registers the declarative conformance cells, resolves each cell's tier to the channel that
actually fires it (native lint, generated SHACL, reasoned closure, projection, or canonical axiom), and
executes that channel against the counter-example corpus. It publishes one authenticated verdict
covering the exact source identities; tests verify that verdict read-only and cannot invoke the sweep.
The producer fails on a phantom failure class, an unregistered negative fixture, or a channel whose
observed finding does not match its declared isolation contract. This keeps the charter coupled to
the ontology without a second corpus execution inside the test suite.

"Raises **exactly** the named failure class" is a claim about isolation, and isolation is asserted
by a different authority: `tests/example-conformance.ttl` binds each counter-example to a
`gmeow:expectedFailureClass`, and the slicetest runner requires that class to be the ONLY one any
channel raises over that fixture. The two authorities read one corpus, so they are joined:
`example-conformance.ttl` is the fixture **registry**, and a file under `tests/counter-examples/`
that no cell binds — or a cell binding a file that is not there, or binding one as *conforming* — is
a hard gap in the authenticated slice-spec producer. Without that join a fixture could be credited for completeness
by one authority while the other never executed it, and the sentence above would be unfalsifiable
for exactly the fixtures nobody had registered.

The isolation runner executes four channels, because four decide `math:` failure classes: the
generated SHACL surface, the native expression-identity gate, the native structural lint (the
arithmetic and cross-node-join tier — probability bounds, distribution parameters,
dependency-model completeness, exact-preservation mass, the projection loss ledger), and the
reasoner-derived measure-and-dimension gate (`math:DimensionalInhomogeneity`, decided by exact ℚ⁷
exponent arithmetic). A rule whose channel the runner cannot see is a rule whose counter-example
cannot be celled at all.

## What conformance does not claim

Conformance establishes that the *ontology source and its projections* satisfy their gates. It does
**not** claim that any mathematical statement is *true*, that any distribution is *well-specified for
its domain*, or that any statistical result is *correct* — those are claims held from vantages under
theories and analysis plans, exactly as the manifesto requires. The gate matrix enforces
*well-formedness and preservation*, never mathematical or empirical truth.
