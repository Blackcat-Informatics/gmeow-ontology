<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Logic — Validation as a Projection: the SHACL / ShEx shape surface

> The **shape-surface** chapter of the GMEOW Logic design set: how closed-world
> data-shape validation — the constraints others hand-author *in* SHACL or ShEx — is
> authored once as canonical `logic:` validation shapes and **projected** to a SHACL
> Core surface and a ShEx surface, never authored on the surface directly. It is the
> constraint peer of the derivation projection in
> [`LOGIC-SHACL-AF.md`](LOGIC-SHACL-AF.md): that document projects the productive subset
> (`derivation rule` → `sh:SPARQLRule`, *these derive*); this document projects the
> integrity subset (`validation shape` → `sh:NodeShape` / ShEx shape, *these validate*).
> Both obey the doctrine stated once in [`LOGIC.md`](LOGIC.md) and generalized in
> [`LOGIC-META-SEMANTICS.md`](LOGIC-META-SEMANTICS.md): every prior formalism — OWL,
> Datalog, N3, SPARQL, SHACL, **and ShEx** — is a generated lossy projection of the
> canon, so power is added to the canon and emitted to the surface.
>
> **Reading this document.** The declarative present tense is normative: "X is" means a
> conforming realization implements X, established by the loss ledger and the
> conformance corpus ([`LOGIC-CONFORMANCE.md`](LOGIC-CONFORMANCE.md)). It is not a claim
> that any implementation realizes more than the corpus demonstrates.

## The proposal this inverts

The default practice — and the practice a naive reading of the RDF stack invites — is
to **hand-author shapes on a validation surface**: write `sh:NodeShape` / `sh:PropertyShape`
in a `shapes.ttl`, or write ShEx shape expressions, and treat that surface file as the
place where the data contract lives. That is what most SHACL/ShEx tooling assumes, and
it is what a portion of GMEOW's own tree still does (the slice-resident `shapes.ttl`
files and the vocabulary-derived `gmeow.shex` export).

GMEOW's position is the exact inverse, and — as with the computation surface — it is not
a matter of taste. It follows from Constitution **Principle 17** (the logic is canonical;
OWL/Datalog/SHACL/SPARQL are projections of it), **Principle 4** (one canonical source;
everything else a generated lossy projection), and **Principle 12** (the expressivity
ceiling is set by the canon, not by a downstream surface). Hand-authoring shapes would:

- make a **validation surface** the home of the data contract, so the contract is capped
  at that surface's expressivity *at authoring time* — a shape that is really a full-FOL
  integrity condition can never be stated, and there is no honest account of what the
  surface could not say;
- create a **second source of truth** — a constraint no reasoner backs, that cannot be
  reasoned over (shape subsumption, redundancy, and contradiction between two shapes stay
  invisible), and that no loss ledger governs;
- leave two surfaces (SHACL and ShEx) free to **drift** from each other, because each is
  authored apart rather than lowered from one object — the same decoupled-asymmetry defect
  the correspondence calculus ([`LOGIC-CORRESPONDENCE.md`](LOGIC-CORRESPONDENCE.md)) removes
  from alignment.

So GMEOW does not author shapes on the SHACL or ShEx surface. It authors data-shape
conditions in `logic:` — where they are typed, reasoned over, standpoint-indexable, and
governed by the loss ledger — and **projects** a SHACL Core surface and a ShEx surface for
any consumer that wants the contract expressed in a standard shape language. Each
projection is generated, drift-gated, and carries a preservation judgment at the boundary.

## The canonical object: the `validation shape` node kind

[`LOGIC-IR.md`](LOGIC-IR.md) enumerates **`validation shape`** as a first-class IR node
kind — "a closed-world data-shape condition (the SHACL-shaped subset)" — held distinct
from the general **`constraint`** kind ("an integrity condition whose violation is a
finding, not a derivation") and from the **`derivation rule`** kind (the productive subset
the SHACL-AF surface projects). Keeping the three apart is exactly what stops a data-shape
check from being mistaken for a derivation, and a shape-expressible check from being
confused with the full-FOL integrity condition it may only *approximate*.

- A `logic:` **validation shape** targets a class (or a value-keyed selection) and states,
  per constrained path, the closed-world cardinality, kind, datatype, value-set, pattern,
  language, and node-shape conditions its focus nodes must satisfy — the closed-world
  reading that [`LOGIC-SEMANTICS.md`](LOGIC-SEMANTICS.md) declares co-resident with
  open-world classification. Its violation is a **finding**, not a derived triple.
- A general **`constraint`** node that exceeds the closed-world shape subset — a full-FOL
  integrity condition, a standpoint- or world-indexed constraint, a paraconsistent
  contradiction witness — is **not** a validation shape. Only its shape-expressible
  under-approximation lowers to a shape; the residue is carried in the canon and flagged
  (below). This is the exact analogue of the SHACL-AF rule surface, where a full-FOL rule
  body is carried and only its stratified-Horn fragment projects.

The frontend stays ergonomic and slice-local — an author does not hand-write the canonical
form. The reasoned, law-bearing validation shape is what the *compiler produces* from that
frontend, the same language/IR separation the correspondence calculus uses
([`LOGIC-CORRESPONDENCE.md`](LOGIC-CORRESPONDENCE.md) §"Frontend syntax versus canonical
form"). What this buys, that a hand-authored shape cannot: the shape is **reasoned over**
(subsumption, redundancy, and contradiction between shapes become inferences, not review);
it is **content-addressed** (so it dedups and rides compactly in `gmeow.gts`); it is
**standpoint-indexable** (a shape may hold under one standpoint and not another, rather than
silently universal); and it is **governed by the loss ledger** (so every shape surface
carries an honest preservation judgment and the purity gate can red the build).

## The two shape projections

A `logic:` validation shape projects to two target dialects. There is **one** shape
lowering, reused, so the two surfaces cannot drift from each other — exactly as OWL-DL and
OWL-EL cannot drift from one `LogicProgram`, and as SSSOM and EDOAL cannot drift from one
correspondence leg.

### SHACL Core

The validation shape's target becomes the shape's `sh:targetClass` (or an
`sh:SPARQLTarget` when the trigger is value-keyed); each constrained path becomes an
`sh:PropertyShape` carrying the cardinality / `sh:class` / `sh:datatype` / `sh:nodeKind` /
`sh:in` / `sh:pattern` / `sh:minLength` / `sh:languageIn` / logical-combinator conditions
the shape declares. GMEOW's RDF-1.2 statement-layer extension (`sh:reifierShape` /
`sh:reificationRequired`, already implemented in the native engine) is one more component
the shape node can carry — so the projected surface validates reified statements a
standard-SHACL surface cannot even name.

Qualified cardinality restrictions over a structurally identical value set share
one `sh:qualifiedValueShape`: lower bounds combine by maximum and upper bounds by
minimum. Conflicting bounds stay conflicting. Restrictions over different value
sets produce separate property shapes on the same path, each carrying the owning
law's failure class, severity and message. Ordinary value, total-cardinality and
reifier constraints occur once. This layout preserves the conjunction of the
canonical restrictions and satisfies the target's
[single qualified-shape parameter rule](https://www.w3.org/TR/shacl/#QualifiedValueShapeConstraintComponent).
It changes no canonical constraint, provenance or loss record. The bound
intersection follows from cardinality arithmetic on the identical set; finite
test examples do not authorize it or a rewrite across different qualifying sets.

### ShEx

The **same** validation shape projects to a ShEx shape expression: the target becomes the
shape's node selector, each path becomes a triple constraint with its cardinality and value
set (`NodeKind`, datatype, value-set, and XSD facets). ShEx is a **strictly narrower**
surface than SHACL Core — it has no SPARQL-based constraint form, no cross-node comparison,
and a thinner facet vocabulary — so its preservation claim is weaker and its residue set
larger, and both are declared, never inferred by the reader. The existing `gmeow.shex`
export, today derived structurally from the vocabulary fold, is subsumed by this projection:
its shapes become lowerings of the authored validation shapes, not an independent
structural downcast of property domains and ranges.

## Where the loss is

Each shape surface is a **validation dialect of a fixed fragment**, so each projection
declares its preservation in the loss ledger
([`LOGIC-CONFORMANCE.md`](LOGIC-CONFORMANCE.md), `target_meta`), never silently — reusing
the preservation-polarity vocabulary verbatim rather than inventing a parallel loss system:

- Within the closed-world shape fragment each surface can express, the projection is
  faithful for the validation query class: the surface flags exactly the focus nodes the
  canonical shape flags. The applicable polarity is `logic:ValidationOnly` for that class
  (a shape surface validates; it does not entail), sharpening to
  `logic:SoundUnderApproximation` for any conjunct the surface can only partially enforce.
- **Full-FOL integrity conditions** (genuine quantifier/connective trees), **standpoint- /
  world- / time-indexed** constraints, **paraconsistent** contradiction witnesses, and any
  cross-node condition **ShEx** in particular cannot state, have no faithful shape form.
  They are **carried and flagged** in the canonical layer (lossless under the canonical
  RDF-1.2 projection, reachable for checking through the relational-core lowering of
  [`LOGIC-RUNTIME.md`](LOGIC-RUNTIME.md)), and recorded as ledgered drops on the affected
  target — never dropped in silence.
- The two targets carry **different** residue sets against the same canonical shape: a
  condition that survives to SHACL Core may be a `logic:unsupported` drop for ShEx. The
  ledger records the polarities and the unsupported-construct set per target, so "this
  contract holds in SHACL but degrades in ShEx" is a machine-readable fact, not a footnote.

The asymmetry is stated, not hidden: the canon authors the shape; both shape surfaces are
**emit-only** — there is no parse-back from `sh:NodeShape` or a ShEx expression into a
`logic:` validation shape, because the canon, not the surface, is the authoring ground
(Principle 4). A reader must not infer a round-trip the doctrine deliberately does not
provide.

## Deriving the fragment from slice axioms

The validation shapes are not hand-authored: they are **derived** from the constraint-bearing
axioms slices already carry in `logic:` — `logic:domain`/`logic:range`, restrictions using
`logic:someValuesFrom`/`logic:allValuesFrom`/`logic:hasValue`, qualified cardinality with an
explicit `logic:onClass` or `logic:onDataRange`, and
`logic:disjointWith`/`logic:oneOf`/`logic:AllDisjointClasses`. Property characteristics use
`logic:PropertyCharacteristicAssertion` records with `logic:characterizes` and
`logic:characteristicSort`, including `logic:functionalProperty` and
`logic:inverseFunctionalProperty`. OWL/RDFS spellings are generated views or legacy
equivalence inputs, never declarations to add to slice sources. Authored restrictions must
remain inside the native reasoner's supported fragment, as described in the
[migration guide](../../../../docs/MIGRATING-SHAPES-TO-LOGIC.md).
A literal-pinned **forbidden value** is a `logic:ForbiddenPatternConstraint`
with a literal `logic:forbiddenValue`. Shape derivation lowers it to
`sh:not [ sh:hasValue v ]` on the target class shape. IRI-pinned and unpinned
records use procedural validation. The selected source prover uses the same
authored integrity formula for the positive denial described in
[the semantics contract](LOGIC-SEMANTICS.md#selected-positive-denials).
A bounded **numeric range** is a `logic:ValueRangeConstraint` with inclusive
literal bounds, lowered to `sh:minInclusive` and `sh:maxInclusive`. These
records supply both the validation condition and its source identity.

**Dataset-derive, not typed-IR lift.** The derivation reads the **merged authored dataset**
directly (the root ontology plus every slice module, closed under the same fold the pipeline
builds) and lowers each canonical constraint axiom to a `ValidationShapeIr`. It reads the
`logic:` restriction, closure and characteristic records before materializing their OWL/RDFS
views; it does not require those generated views as another input authority. This keeps the
derivation consistent with the rest of the pipeline (every generated artifact is a projection
of the same fold). An author adds a constraint in the slice's `logic:` declarations, never by
hand-authoring an OWL/RDFS or shape surface.

**Derive-all by default, with a closure opt-out.** Every eligible axiom derives a shape by
default (MAXIMAL UTILITY). A property or class may decline the closed-world reading with a single
authored signal — a `logic:ClosureEntry` binding its `logic:closureKey` to
`logic:closureValue logic:OpenWorldClosure` — reusing the existing closure-map vocabulary
verbatim (no new shape DSL). An absent annotation means "derive".

**The domain/range exception: open-world by default.** `logic:domain` and `logic:range` are the
one construct that inverts the default. They are open-world **inference** axioms: they *entail*
the subject's / object's type, they do not *require* that type to be asserted. Read closed-world
as an `sh:targetSubjectsOf`/`sh:targetObjectsOf` + `sh:class` obligation, they over-claim on any
graph that legitimately relies on the entailment rather than restating the type standalone — so a
naive derive-all makes the shape surface reject the ontology's own illustrative instance data. A
domain/range validation shape is therefore derived **only** when the property is explicitly opted
**in** with a `logic:closureValue logic:ClosedWorldClosure` closure entry — the exact inverse
polarity of the opt-out, using the same closure vocabulary. Genuinely closed-world constraints
(cardinality, value restrictions, functional / inverse-functional, disjointness) are real
obligations, not inference axioms, and stay derive-all: a node carrying two disjoint types or a
second value on a functional property is a genuine violation, not an un-asserted entailment.

**Required-path projection without existential witnesses.** A `logic:someValuesFrom` restriction
`K ⊑ ∃P.C` remains an open-world existential in the logical core. Its validation projection is
therefore only the conservative value-typing under-approximation: a bare `sh:class` obligation,
vacuously satisfied when the path is absent. It never projects `sh:minCount` by itself.

A genuinely closed-world required path is authored as a `logic:allValuesFrom` value constraint plus
an explicit `logic:ClosureEntry` carrying `logic:onClass K`, `logic:closureKey P`, and
`logic:closureValue logic:ClosedWorldClosure`. That class/property pair is the canonical authority
for adding `sh:minCount 1`. Keeping requiredness out of `logic:someValuesFrom` prevents the native
reasoner from minting existential witnesses into the shipped closure while preserving the exact
closed-world validation obligation. A closure entry without `logic:onClass` may still opt a
property's `logic:domain`/`logic:range` projection in globally, but it cannot make a path required for
every class that uses the property.

**The statement-layer reifier obligation (`sh:reifierShape` / `sh:reificationRequired`).** One
closed-world condition has **no ordinary-OWL antecedent**: "every `K`→`P`→value assertion must be
reified, and the reifier of that statement must conform to shape `C`." OWL cannot say it, and
minting a hand-authored shape predicate for it would reintroduce the parallel shape vocabulary this
layer forbids. The schema-obligation reader currently recognizes existing classic RDF records:
a reifier `?r` (`a rdf:Statement`) typed with a GMEOW class `C`, with `rdf:subject K`,
`rdf:predicate P`, and `rdf:object O`. This reader is separate from the native rule-atom
grammar. Native RDF 1.2 quotations travel losslessly through the reifier/annotation layer
to `gmeow.gts`; transport does not require classic reification. The derivation lowers the
recognized schema record to a property shape on path `P` (targeting
`K`) carrying `sh:reifierShape {C}-shape` + `sh:reificationRequired true`. Two rules make it
well-formed: (1) `K`, `P`, and `C` must all be GMEOW-owned (the same dogfooding guard every family
applies); and (2) `C` must be a **constrained** GMEOW class so FAMILY 1 independently derives the
`{C}-shape` node the `sh:reifierShape` reference resolves to — an untyped or unconstrained reifier
would dangle the reference, so it is not an obligation. Unlike the other families the reifier
component is a **property-shape** condition (it is
keyed to the path's statement): the native SHACL 1.2 engine reads `sh:reifierShape` /
`sh:reificationRequired` only from a single forward-predicate property shape, so they emit inside the
`sh:property [ … ]` block, never on the node shape. ShEx Core has no statement layer, so the
condition is carried in the loss ledger as ShEx residue (the SHACL surface emits it faithfully).

**An obligation declaration is not a focus node.** The declaration needs its type `C` to name the
reifier shape, and that type makes it an instance of `C` and of every ancestor of `C`. It is schema
metadata, not a reifier occurrence, so the shape derived for `C`, and the shape derived for each
named ancestor of `C`, does not select it. The exclusion is by identity: each such shape carries the
sorted IRIs of the declarations recognized for its class and lowers its target to a
`sh:SPARQLTarget` that selects the same instances `sh:targetClass` selects, minus exactly those
IRIs. No other node is excluded. A record written in the same classic form as a declaration, or a
native `rdf:reifies` reifier, is validated like any other instance of the class, so a required path
missing on it is still a violation. Because a shape can exclude a node only by naming it, a
blank-node obligation declaration is refused at derivation with a diagnostic naming its subject
class and predicate. ShEx has no target form for the exclusion, so it is carried as ShEx residue.

## Verified by construction, and the placement rule

The emitted shape surfaces are generated artifacts, regenerated by the single-pass pipeline
and proven drift-free by strict `sync` (Principle 7): the materialized RDF shape graphs are
graph-isomorphic to the projector's output, or the build is red. They ride the in-memory carrier into
`gmeow.gts` through the typed shape lookaside (the `Shacl` / `Shex` sidecar kinds the RDF
core already distinguishes), so a repo-free consumer reads the validation surface without
re-running the compiler (maximal information flow).

The placement rule is the **Hybrid convention** the foundation and the computation surface
already use, now extended from derivation to constraint: a validation-shape construct
(`sh:NodeShape` / `sh:PropertyShape`, or a ShEx shape expression) that appears anywhere in
the authored sources (`slices/`, `shapes/`, `dsl/`, `governance/`) rather than under the generated tree is
either a hand-authored second source of truth — which is **forbidden** — or it carries a
`logic:formalizes` back-reference naming the `logic:` validation shape it is the projection
of. The unified projection-purity gate in
[`governance/constitution.ttl`](../../../../governance/constitution.ttl)
(`meta:gate-projection-shape-purity`, `check_projection_purity`) checks both computation
(`sh:rule` / `sh:SPARQLRule`) and validation (`sh:NodeShape` / `sh:PropertyShape` and ShEx)
through the same source inventory and backing index. A backing reference admits a legacy
surface to this seal; it does not itself prove parity with the canonical projector or
authorize deleting the golden oracle.

The **`sh:sparql` procedural-constraint signature** of the open-world FOL axioms
(irreflexivity, acyclicity, relatum-distinctness) remains part of this same seal: each
is authored once in `logic:` (a `logic:PropertyCharacteristicAssertion` /
`logic:RelatumDistinctnessAssertion` / named `logic:AllDisjointClasses`), reasoned over by the
native coherence gate, and projected to `sh:SPARQLConstraint` node shapes in
`generated/shapes/constraint-shapes.ttl`; the seal red-fails on an authored `sh:select`
re-encoding one of those axiom signatures without a `logic:formalizes` back-reference. The
declarative `sh:PropertyShape` closed-world checks (cardinality, datatype, node-kind,
value-set) and the ShEx surface are sealed as well. Legacy surfaces retire under
equivalence-before-deletion ([`LOGIC-CONFORMANCE.md`](LOGIC-CONFORMANCE.md)): the current
committed shapes are the golden oracle the projector must reproduce before those authored
versions are deleted. SPARQL/cross-node constraints have no ShEx form — ShEx has no
SPARQL-based constraint — so the FOL-axiom fragment is SHACL-only, recorded as a `logic:unsupported`
ShEx drop in the loss ledger.

## A named consumer (P15)

A projection earns its existence by a consumer (Principle 15). The **SHACL Core** shape
surface serves a consumer running a SHACL validator — a data-ingestion or conformance
toolchain that wants GMEOW's data contracts as standard shapes it can enforce in place. The
**ShEx** surface serves the ShEx-validator ecosystem (notably the Wikidata / EntitySchema
lineage), which will not adopt SHACL and wants the same contracts as shape expressions. For
each consumer the surface is the point of contact; for GMEOW both remain projections, peer
to the OWL/Datalog/gUFO and SHACL-AF projections, never a second source of truth.

## Relationship to the correspondence calculus

The shape surface and the correspondence calculus meet at the **validation law**. A
`logic:Correspondence` that claims to project GMEOW into an external target
([`LOGIC-CORRESPONDENCE.md`](LOGIC-CORRESPONDENCE.md), the OpenEHR "replacement" laws)
asserts that the down-projected view *validates standalone* against the target's model —
`π_target(d(g)) ⊨ shapes`. That validation is discharged by a validation shape projected to
the target's own shape surface. So the shape projection is not only a standalone consumer
surface; it is the executable form of a correspondence's validation law — one more place the
loss ledger, not a slogan, decides whether "GMEOW subsumes V" holds.

## Where this sits

| Concern | Document |
|---|---|
| The projection doctrine these surfaces obey | [`LOGIC.md`](LOGIC.md), [`LOGIC-FOUNDATION.md`](LOGIC-FOUNDATION.md), [`LOGIC-META-SEMANTICS.md`](LOGIC-META-SEMANTICS.md) |
| The typed IR and the `validation shape` / `constraint` node kinds this projects | [`LOGIC-IR.md`](LOGIC-IR.md) |
| The closed-world / open-world co-residence the shape reading assumes | [`LOGIC-SEMANTICS.md`](LOGIC-SEMANTICS.md) |
| The derivation peer of this constraint surface (the *other* half of SHACL) | [`LOGIC-SHACL-AF.md`](LOGIC-SHACL-AF.md) |
| The loss ledger, preservation kinds, and equivalence-before-deletion migration | [`LOGIC-CONFORMANCE.md`](LOGIC-CONFORMANCE.md) |
| The relational-core lowering that checks constraints beyond the shape fragment | [`LOGIC-RUNTIME.md`](LOGIC-RUNTIME.md) |
| The correspondence whose validation law this surface discharges | [`LOGIC-CORRESPONDENCE.md`](LOGIC-CORRESPONDENCE.md) |

The vocabulary the shapes are authored in is in [`../module.ttl`](../module.ttl); the
generated SHACL and ShEx surfaces are projections of those validation shapes, written by the
pipeline and proven drift-free by the generated-artifact gate.

## Bound RDF component identity

`logic:termSameComponent` is a bound integrity filter with four ordered
arguments: left RDF term, left selector IRI, right RDF term, right selector IRI.
The closed `logic:TermComponent` vocabulary supplies `componentWhole`,
`componentDatatype`, `componentTripleSubject`, `componentTriplePredicate` and
`componentTripleObject`.
Selectors are exact constant IRIs; every variable operand must already be bound
by a positive stored relation. The predicate produces no new RDF value or
binding. Bad arity, unknown or variable selectors, sequence markers and compound
function operands refuse lowering. Before rendering an identity-containing
constraint, the projection runs the same branch and scope binding admission as
the native violation-body lowering, without requiring or inventing a failure
class. Consequently COALESCE totalizes unavailable components of bound RDF
values; it cannot hide an unsafe variable binding. Unsupported native formula lanes refuse or
record loss; the intrinsic never becomes an asserted relation or n-ary reifier.

Whole-term comparison uses RDF term identity, preserving blank-node scope,
literal lexical form, datatype, language and direction, and recursive quoted
triple structure. Datatype selection reads the original literal's datatype IRI;
quoted selectors read the native triple tuple rather than a statement reifier.
An unavailable component makes the predicate false. An unbound operand is a
program-refusing gap, including under negation. These are distinct outcomes.
`termEqual` remains SPARQL value equality and `distinctBody` retains its existing
RDF-term inequality semantics.

The SPARQL projection composes `sameTerm` with `DATATYPE`, `SUBJECT`,
`PREDICATE` or `OBJECT`, using the whole term unchanged for `componentWhole`. It first
forms `COALESCE(sameTerm(componentLeft, componentRight), false)` and applies
negation outside that complete boolean. The negated form is therefore
`!COALESCE(sameTerm(componentLeft, componentRight), false)`; moving negation
inside COALESCE would give the wrong result for an unavailable component.
RDF 1.2 Concepts supplies the RDF term and quoted-triple identity authority;
SPARQL supplies the target function behavior. This composes one bound predicate
without asserting equivalence between an ontology relation and a SPARQL function
or claiming arbitrary expression execution (Principles 17 and 19). The precise
source references are in [LOGIC-REFERENCES.md](LOGIC-REFERENCES.md).

The native evaluator borrows both original `TermValue` operands and compares
components without rendering or reparsing them. Positive and negated guard
literals and supported consequent patterns share one typed test. Its recorded
truth is the violation body's required truth, so it bypasses the older
dimension-consequent inversion. Plan identity includes both complete operands,
both selectors and polarity. Regex syntax and execution are unchanged.

## Positive existential integrity joins

Only a law whose integrity carries `termSameComponent` selects this native
joined-support profile. Its consequent may require a positive existential
conjunction whose only free variable is the law's focus. The conjunction reads
existing binary source relations and may test already-bound operands with
`termSameComponent`. It neither creates a domain witness nor binds an output
through a component accessor. An existential ending in one atom retains the
existing lowering. Nonidentity laws retain their prior native lowering residue
and their existing SPARQL-supported source fragment; they are not subjected to
this profile's extra projection admission.

The joined profile requires the focus to be bound by a positive stored relation
inside the witness pattern. Every variable operand of a component comparison
must also have a positive stored binding there. The only permitted correlation
with the enclosing law is the focus itself. Wider correlation is refused with
`existential-support-requires-focus-only-correlation`. Existential binder names
must be fresh throughout the selected law: every existential, including an
enclosing guard, is checked against all source names outside its own subtree,
including enclosing and sibling binders and variable occurrences. Reused or
shadowing names are refused with
`existential-support-requires-fresh-binder-names`. This narrow naming boundary
keeps the existing SPARQL existential projection faithful while the native
collector retains its capture-avoiding renaming. Negated component tests are
boolean filters; negated stored patterns, disjunctions, universal alternation,
other intrinsic operations and nonbinary stored atoms are outside this joined
profile. Support-pattern admission uses the existing interpreted-relation
classifier also used by the Datalog projection. A value-set filter, selection
marker or other unsupported intrinsic therefore cannot become a stored binary
join. These refusals are explicit lowering residue, never weaker success.

The native lowering creates a private positive support rule for the admitted
join. Its head records satisfaction for the original focus and source law;
it does not mint an RDF witness. The final violation rule probes absence of
that satisfaction row using the existing stratified negation machinery. The
private predicate identity is derived from the framed source law IRI, formula
position and complete typed pattern key. The public failure-class marker and
`violatedLaw` provenance remain those of the authored law.

Support rules have their own prepared inventory and are excluded from final
marker counts and violation-head collision checks. Both inventories contribute
their read predicates to source promotion and run in one ordinary native
stratified execution. Input assertions and preexisting derived closure rows
using the reserved support predicate namespace are refused before promotion,
so a counterfeit satisfaction fact cannot suppress an obligation. Support rows
exist only inside that transient execution and are not published as violations.

SPARQL continues to render the admitted existential as a correlated
`FILTER NOT EXISTS` over the positive join and bound filters. Before rendering,
it uses the same focus, operand and binder admission as native lowering,
without requiring or fabricating a failure class. This adds no general
expression evaluator, endpoint index, new Formula syntax or alternate engine
(Principles 4, 17 and 19).

## Bound finite numeric greater-than comparison

`logic:termGreater` is a bound integrity predicate with exactly two ordered
operands. It compares the first finite RDF numeric literal's value with the
second through the existing scalar numeric comparison. Variable operands must
already be bound by positive stored relations; explicit literal constants need
no binding. It neither creates a value nor binds an output, and it never
becomes a stored relation. No domain or range declaration turns its literal
operands into mathematical Quantity resources.

The native integrity path preserves each original RDF term while admitting its
value through the shared finite-numeric reader. Malformed, nonnumeric,
unsupported or nonfinite operands make the comparison false. An unbound
operand is a binding failure; it does not request a relation lookup or weaker
numeric interpretation. Integer comparison remains exact rather than passing
through a floating-point rendering. RDF term identity and lexical ordering
are separate operations.

The procedural projection lowers the comparison to `>` and its logical
negation to `<=`. SPARQL has other typed comparison domains, so this is not a
claim of identical unrestricted semantics for every RDF datatype. A law that
needs a finite numeric profile carries explicit admission alongside the bound
comparison. For a positive gram count, the selected law combines finite
numeric admission, exact integer-family datatype-component identity and
strict positivity; every supplied magnitude is checked.

This predicate is distinct from the typed `rdfNumericGreater` instruction in
positive ordinary-rule antecedents. Its declaration describes the existing
integrity-comparison path and adds no new evaluator, arithmetic producer,
comparison sibling or grounding seam (Principles 4, 12, 17 and 19).
Ordinary constraints without an authored failure-class binding retain their
generated procedural-validation role; this declaration does not select native
violation-marker production or establish runtime qualification.

## Bound typed order comparisons over time and digests

`logic:termTypedLess`, `logic:termTypedAtMost` and `logic:termTypedEqual` are
bound integrity predicates with exactly two ordered operands. They are one
predicate per relation, following the convention of `logic:termEqual`,
`logic:termDistinct` and `logic:termGreater`; a single operator-parameterized
predicate would not match that convention.

The supported value families are frozen here and nowhere else:

- the built-in time family: `xsd:dateTime` and `xsd:dateTimeStamp`;
- the digest family: the datatypes a caller declares in an explicit digest
  profile, each with a fixed-length lexical form. A digest profile may not
  replace a built-in time datatype.

Two time values that both carry a timezone compare by instant. A time value
with a timezone against one without is a refusal, not a comparison. Two digest
values compare only within one declared digest datatype. Any other pair is a
refusal.

Each predicate keeps the original operands in comparison order. Its truth is
decided, or refused with the original operands, in both polarities: a refused
comparison is never true, and its negation is also a refusal. A refusal is
never coerced into a comparison of lexical forms, numeric values or RDF term
identity. The native integrity path preserves the same original terms that the
bound numeric comparison preserves.

Formula position: integrity Formulas only. The predicates never create a value,
never bind an output and never become a stored relation. A law that compares
frame, profile or algorithm compatibility states that premise separately; these
predicates do not establish it.

Target policy: the procedural projection lowers each predicate to the
projection's own typed comparison only where the target expresses the same
value families and refusal behaviour. Where it does not, the projection records
the predicate as loss in the loss ledger and refuses to emit a weaker
comparison. The numeric integrity comparison (`logic:termGreater`) is never
used for time or digest operands.

Lowering to the native evaluator is Rust work owned by the compiler. It maps
each predicate to PurRDF's literal comparison with the caller's declared digest
profile. This design section states the contract that lowering must satisfy;
it does not claim that lowering exists.
