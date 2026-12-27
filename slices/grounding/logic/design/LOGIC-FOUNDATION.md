<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Logic — Foundation Design Charter

[Grounding](../../README.md) · [Logic](../docs.md) · [Measurements](../../math/design/MATHEMATICS-MEASURE-AND-DIMENSION.md) · [Meaning](../../lang/design/LANG-MEANING.md)

The [semantics](LOGIC-SEMANTICS.md) define the meaning of a foundation term.
The [bridge catalog](LOGIC-BRIDGES.md) records how much of that meaning a target
retains. Read the two together before using a bridge as an inference rule.

## Thesis

A person may cease to be a student while remaining the same person. That
distinction between an identity criterion and a role motivates a practical
test for any external view. Can the view preserve the identity of the bearer,
the period of study and the circumstances in which the role applies?

GMEOW measures coverage of gUFO by term kind. A named row alone cannot prove
semantic equivalence. The [coverage inventory](LOGIC-BRIDGES.md#the-gufo-floor-is-measured-over-every-vendored-term)
identifies the precise scope. The [dependence model](#inherence-external-dependence-and-historical-dependence)
explains the judgments for `gufo:inheresIn` and `gufo:externallyDependsOn`.

## Criticism ledger

A review starts with the source's actual modeling options. State which one a
mapping uses and name the information needed to reconstruct the original.

### gUFO criticisms

The [gUFO 1.0.0 specification](https://nemo-ufes.github.io/gufo/)<!-- cite:logic-foundation-gufo -->
describes a lightweight implementation of UFO, including higher-order types,
several patterns for representing quality values and a limited treatment of
UFO-B. The comparison turns on which details a particular pattern carries.

| Source choice | Translation question | GMEOW design |
|---|---|---|
| A literal value or a reified quality value | Does the value need an independent identity or component structure? | Keep the relevant value links and make measurement context explicit. |
| A type used as an individual | Which statements hold of the type itself and which hold of its instances? | Represent application and identity supply by explicit relations. |
| An event and its participants | Does the consumer need to distinguish a changing state from the event? | Use a fluent with a declared frame and temporal scope. |
| Dependence on a bearer | Does the local subject meet the target's domain conditions? | Use a branch-specific bearer relation or withhold an unsupported edge. |

### OWL 2 criticisms

[OWL 2 Structural Specification, §11.2](https://www.w3.org/TR/owl2-syntax/)<!-- cite:logic-foundation-owlstruct -->
requires simple object property expressions in cardinality restrictions and
asymmetry axioms. A transitive property fails the simplicity condition. A design
that needs both a transitive parthood closure and a bound on immediate parts can
give the direct relation a separate name and constrain it independently. This
changes which pairs are counted. Record the choice when exporting the view.

[OWL 2 Direct Semantics, §2.2](https://www.w3.org/TR/owl2-direct-semantics/)<!-- cite:logic-foundation-owlsem -->
interprets classes and individuals through different functions. When one IRI
names both, a property asserted of the individual alone does not constrain
all instances of the class. State an explicit bridge if that inference matters.

## Greenfield feature map

1. **Statement metadata.** Keep the triple term, the reifying resource and the
   assertion distinct under the [statement semantics](LOGIC-SEMANTICS.md).
2. **Types as data.** The [HiLog paper](https://www3.cs.stonybrook.edu/~kifer/TechReports/hilog.pdf)<!-- cite:logic-foundation-hl -->
   illustrates higher-order syntax with first-order semantics. GMEOW uses an
   explicit relation such as `logic:suppliesIdentity` for a local type-level fact.
3. **Closure.** Use `logic:WorldBoundary` and `logic:closedUnder` to declare
   where absence can be evidence against a claim.
4. **Change.** A `logic:Fluent` describes a holding condition in a frame.
   A [transaction](LOGIC-TRANSACTION.md) relates successive states.
5. **Quantitative assessment.** Keep `logic:probability` and `logic:confidence`
   separate. A ranking by confidence cannot supply a missing probability model.
6. **Procedures.** Use the `logic:Builtin` registry within the
   `logic:ProceduralPrologProfile` preset.

## Typed and contextual mereology, and holons

A foundation that allows the full strength of OWL's barred combinations must also be far more careful
about *which* mereological axioms fire *where*. The single global parthood relation other
foundations assume — over which weak supplementation, extensionality, and transitivity hold
unconditionally — is itself one of the collapses `gmeow:logic` refuses.

**Parthood is profiled, not universal.** Weak supplementation (a whole with a proper part has another
part disjoint from the first) is a strong axiom that is true of *functional complexes* and
*quantities* but false of many legitimate wholes — singleton-membered collectives, abstract
aggregates, in-progress assemblies. `gmeow:logic` therefore scopes supplementation to a declared
**MereologyProfile**: the axiom holds *within* the profile a whole is declared under, never across
all parthood. And the prerequisites are defined first: **overlap** (sharing a part) and
**disjointness** (sharing none) are primitive notions that must be settled before supplementation can
be stated at all, so the axiom is never applied to wholes for which overlap is undefined.

**Holon-ness is contextual, not a unary type.** Whether an entity is a holon — simultaneously a whole
and a part — is never a bare property of the entity; it is a position it occupies in a particular
holarchy, under a particular context, over a particular interval, along a particular path. The
canonical construct is therefore a relational **HolonicPosition**(*entity, holarchy, context,
interval, path*). The familiar unary "holon" is a **projection** of that position, convenient and
lossy, exactly as the standpoint-modality view (below) is a projection of finer axes.

- **Levels are path-relative.** Holarchies are DAGs, not strict ladders, so an entity has no single
  global "level." A level is meaningful only relative to a path through the holarchy; two paths may
  place the same entity at different depths, and both are correct. The construct is concrete:
  `logic:holonicLevel` is a literal **read off a `logic:HolonicPosition`** (`rdfs:domain
  logic:HolonicPosition`), never an intrinsic attribute of the entity — because a position fixes one
  path, the level it carries is automatically per-path. The per-entity **min/max band** across an
  entity's positions is materialized as `logic:holonicLevelMin` / `logic:holonicLevelMax`, and the
  derived marker `logic:multiplyPositioned` (an entity occupying two or more distinct positions, by
  negation-of-equality over the position set) certifies that a non-trivial band exists — the positive
  companion to `logic:HolonicLevelIncoherence`. **Honest scope (ME9):** the foundation chase is
  all-IRI under `logic:StratifiedNAFProfile`, with no numeric comparison or aggregation, so it grounds
  only the band's *existence* (`logic:multiplyPositioned`); it can neither derive nor check that the
  band endpoints are the true extrema of the borne per-position levels — those endpoints are
  operator-asserted, not engine-verified. The single source remains the per-position `logic:holonicLevel`
  literals; the band is a materialized convenience. Because the native foundation evaluator hard-rejects
  non-IRI (literal) objects, the level literals and the band live OUTSIDE the foundation conformance
  world: the `holonic-band` case (below) proves the engine-verified path-relativity structure IRI-only,
  while the literal band is dogfooded as ABox data in `examples/holonic-band.ttl`.
- **Emergence is assessed, not asserted.** Emergence is an **EmergenceAssessment** relative to a
  declared *reduction theory* — the claim that a whole's property is not derivable from its parts
  *under that theory*. Failure to derive is **not** proof of irreducibility; the assessment records
  the theory it is relative to so a later, stronger theory can overturn it without contradiction.
  The construct is concrete: `logic:EmergenceAssessment` is reified with the role properties
  `logic:assessmentWhole`, `logic:assessmentProperty`, and `logic:assessmentReductionTheory`, and the
  engine *derives* its `logic:assessmentVerdict` — one of the three closed `logic:EmergenceVerdict`
  values `logic:Aggregate`, `logic:Emergent`, `logic:EmergenceUnknown`. A `logic:ReductionTheory`
  carries, via `logic:reductionBasis`, the property-values it treats as part-reducible, and entities
  carry property-values through `logic:bearsProperty`. The verdict is computed by five stratified
  rules — a derivation-grounded marker plus an OWL-projectable `logic:assessmentVerdict` for each of
  **Aggregate** and **Emergent**, and the single **EmergenceUnknown** projection: a whole-property is
  **Aggregate** when the declared theory's basis carries it *and* a proper
  part bears it (a genuine part-reconstruction); it is **Emergent** by negation-as-failure over that
  aggregate derivation *while the assessment still binds a declared theory* — so the verdict is
  theory-relative, never a bare "unflagged" default (the failure mode the foundation explicitly
  guards against); and it is **EmergenceUnknown** when the whole bears the property but the assessment
  declares no reduction theory, so the reducibility question cannot even be posed. Crucially, **no
  rule propagates `logic:bearsProperty` down `logic:properPartOf`**, so an emergent whole-property
  never reaches its parts and is never entailed by the parts' properties — non-inheritance is a
  structural guarantee of the rule set, demonstrated positively in the holonic-emergence conformance
  case (present `bearsProperty(whole, Pv)` + present `properPartOf(part, whole)` + visibly *omitted*
  `bearsProperty(part, Pv)`). The minimal case lands here; the full emergence corpus and the lossy OWL
  projection of the verdict accrete in C5.
- **Downward constraint is structured and non-transitive.** A whole may constrain its parts, but the
  constraint is a typed, directed relation that does **not** chain transitively by default; a
  constraint from level *n* onto level *n−1* says nothing automatic about level *n−2*. The construct is
  concrete and mirrors the emergence calculus above, but for governance flowing *down* rather than
  reducibility flowing *up*: `logic:DownwardConstraint` is reified with the role properties
  `logic:constraintWhole`, `logic:constraintTarget`, `logic:constraintState`, `logic:constraintRegime`,
  and `logic:constraintOverride`, and the engine *derives* its `logic:constraintVerdict` — one of the
  three closed `logic:ConstraintVerdict` values `logic:ConstraintBinding`, `logic:ConstraintOverridden`,
  `logic:ConstraintUnknown`. This is downward **constraint, never material causation**: the governing
  whole *bounds the permissible role/state* of a named proper part, it does not produce or compose the
  part. The constrained `logic:constraintState` is typically the part's functional role or
  `gmeow:Goal` set in the context of its super-whole (the teleology slice, linked via `rdfs:seeAlso`) —
  the downward face of holonic governance is precisely that a part's teleology is fixed relative to the
  holon it serves. Governance is **regime-relative**: a `logic:GovernanceRegime` carries, via
  `logic:activationBasis`, the constrained states it activates as binding, exactly as a
  `logic:ReductionTheory` carries its `logic:reductionBasis` — the same whole may bind a part's state
  under one regime and leave it unknown under another, and a binding can be quieted by a different
  regime without contradiction. The verdict is computed by five stratified rules in the same
  marker→projection shape as emergence: a constraint is **ConstraintOverridden** (the positive,
  derivation-grounded verdict) when it names an override and the target *bears* that declared token
  (`logic:bearsProperty`); it is **ConstraintBinding** by negation-as-failure over that override
  derivation *while the constraint still binds a declared regime whose basis activates the state* — so
  the verdict is regime-relative, never a bare "unconstrained" default; and it is
  **ConstraintUnknown** when the named target is a proper part of the whole but no regime activates the
  constrained state, so the binding question cannot even be posed (the first-class third value;
  failure-to-activate is not constraint). The override settles below the binding NAF (stratum 1 vs
  stratum 3), so an overridden constraint is never read as binding. Crucially — and this is the C3
  analogue of emergence's non-inheritance — **no rule cascades the constraint down
  `logic:properPartOf`**: every verdict rule is gated on an explicit `logic:constraintTarget`
  reification, so a constraint onto a part says nothing automatic about that part's own sub-parts.
  Non-transitivity is therefore a **structural guarantee robust by construction**, not incidental to
  the EDB-only treatment of `properPartOf`: even were the transitive closure of `properPartOf`
  materialized, no verdict could attach to an entity that no `logic:DownwardConstraint` names. It is
  demonstrated positively in the holonic-governance conformance case (a grandchild that is a transitive
  proper part of the governing whole, targeted by no constraint, carries *no* `logic:constraintVerdict`
  in the golden `materialized.nq`). The minimal case lands here; the full governance corpus and the
  lossy OWL projection of the verdict accrete in C5.
- **Autonomy and integration.** A holarchy may declare a profile requiring
  evidence for the part's ability to act independently and evidence for its
  integration into the whole. A bolt or file segment needs no such assessment.
  Both facets have equal standing under Principle 9. The profile represents
  a `logic:AgencyAssessment` with the role properties
  `logic:agencyHolon` and `logic:agencyProfile`, and the engine *derives* its `logic:agencyVerdict` —
  one of the four closed `logic:AgencyVerdict` values `logic:HolonIntegral`, `logic:AutonomyDeficient`,
  `logic:IntegrationDeficient`, `logic:AgencyUnknown`. Agency is **profile-relative**: a
  `logic:HolonicAgencyProfile` carries, via `logic:selfAssertiveBasis` and `logic:integrativeBasis`,
  the property-values that respectively evidence each tendency, exactly as a `logic:ReductionTheory`
  carries its `logic:reductionBasis` and a `logic:GovernanceRegime` its `logic:activationBasis`; an
  entity carries those values through `logic:bearsProperty`, dogfooding the same bearer relation the
  emergence calculus uses. The verdict is computed by six stratified rules in the same
  marker→projection shape: **two co-equal positive markers** settle first — `logic:selfAssertive`
  (the holon bears a self-assertive basis value) and `logic:integrative` (it bears an integrative
  basis value), built by identical rules so neither facet is privileged; a holon is **HolonIntegral**
  when *both* markers hold (the positive, derivation-grounded verdict); it is **AutonomyDeficient** —
  the first Koestlerian pathology, a "part" with no autonomy — by negation-as-failure over the
  self-assertive marker *while the integrative marker holds*, and symmetrically **IntegrationDeficient**
  — the second pathology, a "whole" refusing to integrate — by NAF over the integrative marker while
  the self-assertive marker holds; and it is **AgencyUnknown** when *neither* marker fires, so the
  integrity question has no positive footing. The two pathology rules are mirror images, settling in
  the same stratum, so the duality is genuinely co-equal rather than one tendency defaulting to the
  other. `AgencyUnknown` is the first-class fourth value (the C4 analogue of `EmergenceUnknown` /
  `ConstraintUnknown`): it subsumes the "cannot pose the question" case, firing both when the holon
  bears no basis value and when the profile declares no basis at all — failure-to-evidence is not
  integrity, and a basis-free profile is *unknown*, not deficient. Crucially, **every verdict rule
  re-binds `logic:agencyHolon` and `logic:agencyProfile`** as a well-formedness existence guard, so a
  malformed assessment (naming no holon, or no profile) provably receives *no* verdict — robustness by
  construction, the C4 analogue of C3's per-target gating. The minimal case lands here (dogfooding C1's
  holon kernel — the assessed holons are wired into a holarchy so `logic:isHolon` co-fires); the full
  agency corpus and the lossy OWL projection of the verdict accrete in C5.
- **C5 addendum — holonic conformance corpus, level-coherence rule, and OWL projection.**
  The seven holonic conformance cases now live under `conformance/logic/cases/holonic/`:
  `holarchy-closure`, `weak-supplementation`, `emergence`, `downward-constraint`,
  `holon-integrity`, `holonic-level`, and `holonic-band`. Every case is validated against a
  derivation-graph golden under the native solver, and the Rust test suite asserts golden
  quad-set parity for each single-world case. `holonic-band` (ME9) is the positive
  path-relativity proof: a holon occupying two `logic:HolonicPosition`s along two distinct
  `logic:positionPath`s on a genuine multi-parent DAG fires the engine-derived
  `logic:multiplyPositioned` (with `logic:isHolon` / `logic:hasHolonicPosition` and, because it
  occupies positions, NO `logic:HolonicLevelIncoherence`). It is IRI-only — the literal
  `logic:holonicLevel` values and the min/max band the all-IRI evaluator cannot hold are
  materialized as ABox data in `examples/holonic-band.ttl`.

  The **holonicLevel coherence rule is position-based**: because the foundation chase is
  all-IRI and `logic:holonicLevel` is a literal read off a `logic:HolonicPosition`, coherence
  is keyed on the IRI-valued canonical construct. A holon declared under a
  `logic:MereologyProfile` that occupies no `logic:HolonicPosition` is charged with
  `logic:HolonicLevelIncoherence` (profile-scoped); a holon outside any profile is
  never charged. **Non-conflation**: `logic:instanceOf` and `logic:orderedType` (the HiLog
  instantiation tower) do not supply a holonic position, so a profiled holon high in the
  instantiation tower but lacking a `logic:HolonicPosition` still fires the incoherence
  verdict — the tower and the position are orthogonal constructs.

  The **lossy OWL projection** (Principle 17 / Principle 4): `logic:Holon`,
  `logic:HolonicPosition`, and `logic:Holarchy` project to `owl:Class`;
  `logic:properPartOf` projects to `owl:ObjectProperty` with `owl:TransitiveProperty`. The
  strict-order characteristics (asymmetric + irreflexive), the five-place
  `logic:HolonicPosition` relation, and the WeakSupplementation axiom are **not** lowered —
  these losses are recorded in `projection-report.ttl`.

The position, path, reduction theory and profile answer different questions
about a holon. A view that exposes only membership loses those distinctions.

## Inherence, external dependence and historical dependence

GMEOW distinguishes three dependence relations. Each has a signature,
time and modal conditions, and an outward correspondence in
[`grounding-bridges.ttl`](../mappings/grounding-bridges.ttl). Ontological dependence is a crisp,
modal fact about what an individual requires in order to exist or to have come to be. It is never
the graded joint distribution a `logic:DependencyModel` expresses, and neither entails the other.

| Relation | Native home | Decision | Signature | Characteristics authored |
|---|---|---|---|---|
| Inherence | `gmeow:bearer` (observations) | Reused; no generic primitive | `gmeow:Quality` to `gmeow:Entity` | Functional |
| External dependence | `gmeow:commitmentBeneficiary` (teleology) | Reused; no primitive | `gmeow:Commitment` to `gmeow:Agent` | None beyond the existing party-distinctness axiom |
| Historical dependence | `logic:historicallyDependsOn` | New primitive | `logic:ConcreteIndividual` to `logic:ConcreteIndividual` | Transitive |

**Inherence.** A persistent quality exists only in its bearer, and the bearer never changes while
the quality exists, so the relation is functional and rigid. A generic inherence predicate is
deliberately absent: each aspect kind names its bearer with its own branch property, and the gUFO
view is generated from the cell. Inherence is not transitive (a bearer's bearer does not bear the
quality). It is also irreflexive and asymmetric, which the branch property does not additionally
carry. A dated observation, its value and the observer are all related to a quality without any of
them becoming its bearer.

**External dependence.** A commitment is a relator that mediates the committed agent, the
beneficiaries and the goal. The committed agent is the bearer of the duty, the beneficiary is the
external individual the duty depends on, and the founding agreement is related by `gmeow:foundedOn`
and is neither. External dependence here is not functional (several beneficiaries), not transitive
(a beneficiary's own duties are not this duty's dependencies), and irreflexive at the level of party
identity through the distinctness of bearer and beneficiary. A party to the founding agreement that
is neither bearer nor beneficiary is not depended on. `gmeow:foundedOn` keeps its agreement-specific
range. The gUFO edge is not emitted, because the gUFO domain is disjoint from the relator type that
a commitment has; the correspondence is judged unsupported and states that loss.

**Historical dependence.** No existing term distinguishes dependence on one's history from
provenance, derivation, temporal order or parthood, so `logic:historicallyDependsOn` is a primitive.
It is permanent: once it holds it holds at every later time, so a membership that ended by
resignation still depends historically on the appointment that began it. In the resignation
example, the appointment event and its minutes are separate from the closed membership interval.
It is transitive, not functional, and not asserted asymmetric or irreflexive, because an
instantaneous founding event coincides with the beginning of what it founds.
It entails no present state: no membership, no bearer and no occupied seat follows from it, and none
follows from a provenance link to the minutes of the appointment. The present state comes from the
interval-scoped relator.

**Correspondence judgments.** The inherence cell is a broad match to the gUFO relation and is
validation-only. The external-dependence cell is a broad match from `gmeow:commitmentBeneficiary`, a narrower native
relation than the gUFO relation, and its gUFO downprojection is unsupported for the reason above. The historical-dependence cell is a close match
with the transitive characteristic; its native claim is earned, and its gUFO preservation is
validation-only. Each cell holds in the unspecified standpoint, because the
alignment cell form carries no standpoint index.

## Factored claim modality

The earlier model gave a claim a single five-valued standpoint-modality (`unequivocal`,
`conceivable`, `refuted`, `probable`, `bullshit`). Those five values are real, but they are not a
single axis — they bundle several independent decisions into one token, which is precisely the
collapse the foundation exists to prevent. `gmeow:logic` **factors modality into orthogonal axes**,
each of which a claim selects independently:

- **Polarity** — affirm, deny, or suspend the propositional content.
- **Modal force** — necessary, actual, possible, or counterfactual (the alethic dimension).
- **Credence** — an agent's graded degree of belief in the content. Kept distinct from
  *confidence* (a source's or report's confidence in a statement), from *probability* (a quantity
  in a probabilistic model), and from *weight* (a solver ranking) — these are separate axes, not
  one.
- **Assertoric force** — assert, conjecture, assume, retract, or describe: the *act-level* commitment, not the
  content.
- **Truth-directedness** — truth-aimed, truth-indifferent, or strategic: whether the claim is even
  *trying* to track truth.
- **Support-status** — supported, defeated, or undetermined under the prevailing epistemic standard.

The single five-value standpoint-modality survives only as a **generated convenience view** over
these axes — the nearest named bundle, produced for surfaces that want one token, never the canonical
form. Two consequences fall out cleanly once the axes are separated:

- **Bullshit is truth-indifference, not a truth value.** It lives on the *truth-directedness* axis —
  a claim made with no regard for whether it is true — and is therefore orthogonal to whether it
  happens to be true, deniable, or refuted. Treating it as a fifth truth value (as the bundled
  modality had to) was the collapse.
- **Refutation is a standpoint's committed denial, not terminal truth.** It is *polarity = deny* held
  *with assertoric force* by a standpoint — a first-class, world-indexed claim that can itself be
  contested — never a global "this proposition is false" verdict.

## Proposition, claim token, attitude, and evaluation

The most consequential separation the foundation makes is among four things the word "claim"
routinely conflates. Keeping them apart is what lets one proposition be asserted by many sources, one
act express several propositions, and a retraction withdraw a token without erasing content.

- **Propositional content** — the *what* that is claimed: a truth-apt content, abstract, sourceless,
  and timeless. The same content can be entertained, asserted, denied, and feared by different agents
  at different times.
- **Claim / assertion act (claim token)** — a *particular* act of putting content forward, by an
  agent, at a time, under an assertoric force. A token is an event with provenance; it can be
  retracted, and its retraction is itself a recorded act that leaves the content untouched.
- **Held attitude (doxastic state / intentional mode)** — the standing relation of an agent to a
  content: believing, doubting, intending, hoping. An attitude need not be expressed by any token,
  and a token need not reflect the agent's true attitude — the gap between the held and the projected
  is exactly what the deception apparatus reads.
- **Evaluation** — a judgment *of* a content, token, or attitude against some standard: true/false,
  warranted/unwarranted, sincere/insincere. The evaluation is a separate claim with its own
  standpoint and provenance.

Because these are four constructs and not one, the relationships are many-to-many by construction: a
proposition is asserted by many tokens; a token may express several propositions; an attitude may
ground many tokens or none. The universal "observation" structure that earlier unified all reporting
becomes a **projected union view** over these four — a convenience surface, generated, never the
canonical record.

## Argumentation and epistemic standards

Claims do not stand alone; they support and attack one another, and "knowledge" and "justification"
are not the undifferentiated primitives informal usage treats them as. `gmeow:logic` gives both a
factored account.

**Arguments carry typed attacks.** An argument is content plus the relations it bears to other
arguments, and an attack is never generic — it names *what* it attacks:

- **undermine** — attack a premise (deny something the argument assumes);
- **undercut** — attack the warrant (grant the premises but deny that they support the conclusion);
- **rebut** — attack the conclusion directly (argue for its contrary).

Which arguments survive is decided under a **named acceptability semantics** (the Argumentation facet
of [LOGIC-CONTRACT.md](LOGIC-CONTRACT.md)), and **support accrues**: several independent supports for
a conclusion combine rather than counting once.

**Knowledge is locally factive.** Knowing-that is factive *relative to a world and an epistemic
standard*: knowing *P* in a world entails that *P* holds *in that world*, never that *P* holds
globally across all worlds. This keeps factivity honest in a paraconsistent, world-indexed setting —
an agent can know contested facts in its own world without the model claiming them everywhere.
**Non-factive knowledge-attribution** — "they take themselves to know" — is a *separate* claim about
an attitude, never collapsed into the factive relation.

**Justification is not one thing.** It splits into independent components a single word usually
hides:

- **available evidence** — what the agent has access to;
- **basing** — which evidence the belief is actually founded on (available ≠ used);
- **support under a standard** — how strongly the evidence warrants the content *relative to a named
  epistemic standard*;
- **adequacy** — whether that support meets the standard's threshold;
- **defeat** — whether a defeater has since undermined or undercut the support.

**Deductive steps are contract-local indefeasible.** A deductive inference is indefeasible *within a
contract* — granted its premises and the applicability of its rule, the conclusion cannot be defeated
— yet **premise-acceptance and rule-applicability remain defeasible**: the step is sound, but whether
you should have taken it is still open to challenge. **Inference-to-best-explanation preserves the
field**: ranked and tied hypotheses are carried with their ranking intact; the runner-up is never
auto-suppressed, so a later defeater of the leader can promote the next without re-deriving.

## Typed formalization governance

A foundation this expressive could turn every prose sentence into an axiom, and that is a hazard, not
a feature: an over-eager formalization asserts more than the design intends and contaminates the
reasoned core. `gmeow:logic` therefore governs the prose-to-axiom transition explicitly. A prose
constraint becomes a formal axiom **only** by passing through a **FormalizationCandidate** lifecycle,
in which the candidate is *typed by category* and reviewed before it is admitted as canonical. The
categories are themselves a precision instrument — they record what *kind* of force the prose was
meant to carry. They are an **eleven-member closed set** (`logic:FormalizationCategory`); each is a
distinct atomic kind, never collapsed (Principle 9), so that "necessary" and "sufficient" — and
"defeasible default" and "typicality" — are each their own category rather than a bundled pair:

- **equivalence-definition** — necessary-and-sufficient identity of a term;
- **necessary-condition** — a one-directional necessary condition;
- **sufficient-condition** — a one-directional sufficient condition;
- **integrity-constraint** — an integrity condition whose violation is a finding, not a derivation;
- **derivation-rule** — a productive rule whose head is entailed;
- **defeasible-default** — defeasible content that a more specific fact may override;
- **typicality** — generic, what-normally-holds content (distinct from a default's override force);
- **recommendation** — advisory, never enforced;
- **non-entailment-obligation** — a deliberate *non*-assertion (see below);
- **deliberate-overlap** — a mereological sharing fact deliberately admitted;
- **documentation-only** — prose that is explanatory and is *not* to be formalized at all.

A candidate additionally carries a **semantic-risk class** (`logic:SemanticRiskClass`, a closed
set) recording how far a wrong formalization would propagate: `core-contaminating` (a bad axiom
would corrupt the reasoned core), `projection-only` (the blast radius is confined to a lossy
projection surface), or `advisory` (no entailment consequence at all). The risk class is what makes
the reviewer gate proportionate — a `core-contaminating` candidate demands the strictest review, an
`advisory` one the lightest — and it is recorded explicitly rather than left implicit (the
refuse-to-collapse ethos applied to review effort).

Crucially, **deliberate non-assertions are first-class and executable.** A `NonEntailmentObligation`
records a conclusion the foundation must *never* draw. Because the canonical logic is semi-decidable,
however, "absence of a proof" is not generally decidable — claiming to have *proved* that the engine
does not derive a forbidden fact would be an overclaim. A non-entailment obligation is therefore
**conclusively discharged only when** one of the following conditions holds:

- the check runs within a **certified complete fragment** (e.g., a Datalog stratum or EL profile over
  which the chase terminates and is complete);
- a **finite closure** is available (the materialized derivation graph is complete and does not
  contain the forbidden predicate);
- a **syntactic dependency / reachability analysis** over the rule heads demonstrates that the
  forbidden predicate is unreachable — no rule head unifies with it, directly or through any chain
  of rule applications;
- a **conservative-extension** proof establishes that the added axioms cannot introduce the forbidden
  conclusion; or
- the obligation is **explicitly bounded** to a declared corpus or mutation-test space, and
  exhaustive checking within that bound is complete.

Outside these conditions the discharge result is **`unknown` / `not-discharged`**, never
"proved absent." The obligation remains active and is carried forward to the next evaluation cycle
or stronger fragment.

A rule head matching the forbidden predicate establishes only a possible producer. It does not
establish that the rule's premises hold, and cannot by itself justify `ObligationViolated`.
The discharge conditions above are alternative sufficient proofs: a certified complete finite
closure can discharge an obligation that syntactic analysis leaves unknown. An actual derived
counterexample in the selected context justifies violation. A requested but unimplemented discharge
condition remains a capability error, even when another condition is available.

The public selected-source prover uses the same world-bound assessment as
the verification gate. Its report links every admitted declaration and field
to its original source obligation. An unread field retains its source link
and diagnostic. An absence result requires coverage of the full selected
theory as well as the native discharge proof. A committed
derived witness retains its violation even if another selected obligation
remains undecided or has malformed fields. These outcomes contribute to
completion of the selected proof account. Refutation of the logical theory
still requires a supported contradiction.

Two standing examples:

- **intent must not be derived from structural deception** — the presence of a held/projected gap is
  *evidence*, never *entailment*, of deceptive intent; the foundation is obligated not to close that
  inference automatically. This obligation is enforced by **both**: (1) static taint and reachability
  analysis over rule heads, which verifies that no rule head chain can unify with the deceptive-intent
  predicate from structural-gap premises alone; and (2) adversarial conformance fixtures that
  actively attempt to produce the forbidden conclusion against the live rule set. Both checks must
  pass; either failure triggers an obligation violation.
- **counterpart must not become transitive** — cross-world counterpart identity must remain
  non-transitive; the foundation is obligated to block the chaining a careless rule would introduce.
  This is dischargeable by syntactic reachability over the counterpart rule heads.

A non-entailment obligation is not a comment that the axioms happen to respect a constraint; it is
an executable obligation the foundation is held to, with a declared discharge condition. The
*absence* of an inference is as machine-checked as its presence — within the stated fragment or
bound, and carried as `unknown` everywhere else.

This machinery **is** the foundation's guard against over-typing (Principle 9's refusal to
over-assert). A candidate whose formalization would entail a deliberately withheld conclusion —
one touching a `NonEntailmentObligation`'s forbidden predicate — is surfaced as
`logic:ObligationViolated` and returned to review, never silently asserted into the reasoned core
nor silently skipped. The review of an over-typing collision *is* the non-entailment-obligation
check (Arm A syntactic reachability over the rule heads, Arm B finite closure over the derived
edges), realized through the typed candidate lifecycle rather than as a separate advisory flag: the
category `CategoryNonEntailmentObligation` records the intent, the linked obligation names the
forbidden predicate, and the two arms enforce it.

The deliberate-non-assertion boundaries the foundation commits to are each recorded as a reviewed
candidate flagged `logic:candidateDeliberateNonAssertion`, so the whole set is enumerable rather
than tacit — queryable as one report over the accepted candidates regardless of their
`logic:candidateCategory` (the flag cuts across the category facet, so an integrity-constraint
boundary is enumerated alongside the obligations rather than lost among ordinary integrity
constraints). The four enforced boundaries each carry a caught-violation fixture that proves the
boundary holds against a live chase; the fifth — the deliberately-preserved overlap — carries a
positive coherence case and its countermodel instead, since an allow-by-design non-assertion has
no runtime violation to catch:

- **deceptive intent is attributed, never entailed**, and **cross-realm counterpart identity never
  becomes transitive** — two `CategoryNonEntailmentObligation` candidates, each carrying its
  standing `NonEntailmentObligation` (the forbidden predicate is `gmeow:deceptiveIntentClaim` /
  `gmeow:counterpartOf`), discharged by the two arms above;
- **a measured value is frame-relative and ill-formed without its reference frame** (Principle 11),
  and **an instance carries at most one ultimate Kind** (Principle 9) — two `CategoryIntegrityConstraint`
  candidates that wrap the measurement-frame and identity-overlap (`MixIden`) disciplines whose
  `logic:violation` materialises the finding;
- the **`SocialObject` ∩ `InformationObject` overlap is deliberately preserved** — a
  `CategoryDeliberateOverlap` candidate that records the reviewed decision *not* to assert disjointness.

The proposed notion of a standalone over-typing-review flag is subsumed by this lifecycle: the review
of an over-typing collision is the obligation or discipline check itself, surfaced through the typed
candidate, never a separate advisory property.

The lifecycle is a **closed four-state machine** (`logic:CandidateLifecycleState`):
`proposed` → `under-review` → `accepted` or `rejected`. An extraction — an LLM's most of all —
*always* enters at `proposed`; `accepted` (the canonical, axiom-bearing state) is reachable only
through `under-review` with a recorded reviewer decision, never directly. A candidate asserted as
`accepted` without that review is a checked governance violation, not a soft warning. Each obligation
check records a **discharge verdict** from a closed three-value set (`logic:DischargeVerdict`):
`discharged`, `unknown` (carried forward, never "proved absent"), or `violated`. Of the five
discharge conditions above, the foundation engine wires two — **syntactic reachability** over the
rule strata and **finite closure** over the materialized derivation graph — because those are the
conditions the two standing obligations rest on. The other three (certified-fragment,
conservative-extension, bounded-corpus) are named in the closed set but not yet engine-backed; an
obligation that declares one of them is a hard error ("no executable discharge path"), so an unwired
condition can never be mistaken for a silent pass.

### Candidate descriptions retain their source forms

`candidateExtractionProvenance` and `candidateScope` carry every supplied
literal description, including its datatype, language and RDF 1.2 direction.
Several attributed wordings can describe one extraction event or intended scope;
they do not create several events, reasoning contracts or formula identities.
Their canonical prose ranges and required paths admit plain strings,
`rdf:langString` and `rdf:dirLangString`, without a globally functional wording
slot. The source hash and reasoning-contract identity remain separate carriers.

The native producer retains its existing plain extraction description and exact
formula identity string. Selected promotion-candidate readback retains these
statements as typed source annotations in deterministic RDF-term order; it
refuses missing or non-prose selected carriers rather than substituting empty
text. An absent promotion link remains absent. Literal preservation does not
prove that an extraction occurred or grant reviewer approval (Principles 4, 9,
10 and 17).

## Conjecture and refutation

The typed-formalization surface above governs the *static* prose-to-axiom transition: a reviewer
asserts a candidate's positive and negative cases and adjudicates its promotion. The conjecture
library is that surface's **dynamic, testable specialization**. A `logic:Conjecture` is a
`logic:FormalizationCandidate` (`rdfs:subClassOf`), so it inherits the whole governance spine — all
eight universal carriers (source hash, extraction provenance, scope, reasoning contract, formalization
category, candidate lifecycle, projection behaviour, semantic risk) still apply. What *specialises* it
is one genuinely new axis: a conjecture's cases are **engine-produced**, not reviewer-asserted. That
axis is carried explicitly by `logic:verdictProvenance` over the closed
`logic:VerdictProvenanceKind` set (`VerdictEngineProduced` / `VerdictReviewerAsserted`), so an
engine-derived verdict and a hand-adjudicated one are never confused.

**Symmetric test.** A conjecture names a candidate formula (its `logic:conjectureFormula`, the
alpha-normalised content identity of the full first-order AST) and tests it symmetrically against its
**constructed strong negation** `¬φ` as two *independent* legs: a **support-for-`φ`** leg (the standpoint's
KB entails `φ` — the candidate is redundant given the KB) and a **support-for-`¬φ`** leg (the KB refutes
`φ`). The negation is genuinely constructed, not merely gestured at; for the `∀`-Horn case `φ = ∀x. body → head`
the negation `¬φ = ∃x. body ∧ ¬head` is existential and chase-inexpressible to *lower*, yet is decided
soundly **and** completely without lowering it, because `KB ∪ {φ} ⊨ ⊥ ⟺ KB ⊨ ¬φ`: asserting the rule
and detecting the `owl:Nothing` clash materialises the body-instance witness that forces the head false.
Because the two legs are independent, the four Belnap quadrants are all reachable — in particular a KB
that entails `φ` (the `φ` leg fires) *and* refutes it (the `¬φ` leg fires) yields the glut `Both`. That
co-support is a within-standpoint contradiction **localised to the candidate proposition** (the base
entails `φ` while its disjointness / negative-property axioms refute `φ`); it is a genuine, testable
refutation carrying a `logic:ContradictionWitness`. A base contradictory for reasons *unrelated* to the
candidate — one that neither entails `φ` nor genuinely refutes it — is a hard error instead: *ex falso*
would make every proposition both entailed and refuted, so no meaningful test can run against it.
Because the canonical logic is standpoint-relative, the verdict is **always scoped to a reified standpoint**
(`logic:conjectureStandpoint`, a required IRI). Standpoint scoping here is reification, never a named
graph, and it is load-bearing: Principle 9 refuses a global-false verdict, so a refutation is always
"the formula is refuted *from this standpoint*", never simpliciter.

**Two orthogonal lifecycles.** A conjecture carries two lifecycle axes that Principle 9 forbids
collapsing. The **governance** lifecycle it inherits (`logic:candidateLifecycle`:
proposed / under-review / accepted / rejected) records *who has adjudicated its promotion*. The
**epistemic** lifecycle (`logic:conjectureLifecycleState`: open / corroborated / refuted-in-standpoint /
withdrawn) records *what the test found*. A conjecture may be governance-accepted yet epistemically
open, or epistemically corroborated yet governance-proposed; the two never fuse into one status field.

**The Belnap-to-lifecycle-and-discharge projection.** The engine returns a Belnap truth value for the
formula from its standpoint; conclusiveness reuses the existing `logic:DischargeVerdict` value class
(carried as `logic:conjectureDischargeVerdict`) rather than minting a parallel notion. The projection
is total:

| Belnap origin | Epistemic lifecycle | Discharge verdict | Witness |
| --- | --- | --- | --- |
| Supported (true) | `ConjectureCorroborated` | `ObligationDischarged` | — |
| Opposed (false) | `ConjectureRefutedInStandpoint` | `ObligationDischarged` | **required** |
| Both (contradictory) | `ConjectureRefutedInStandpoint` | `ObligationDischarged` | **required** |
| Neither, conclusive | `ConjectureOpen` | `ObligationDischarged` | — |
| Undetermined / budget-exhausted | `ConjectureOpen` | `ObligationUnknown` | — |
| (author action) | `ConjectureWithdrawn` | — | — |

Two facts about the table are enforced, not merely documented. First, **a timeout is never a
refutation**: an undetermined or budget-exhausted run carries `ObligationUnknown` and *must* stay in
`ConjectureOpen` — a conjecture carrying `ObligationUnknown` in any other state is a hard error. The
"Neither, conclusive" row (a genuine independence proof inside a complete fragment) is distinguished
from it purely by the discharge verdict: same open state, `ObligationDischarged` vs `ObligationUnknown`.
Second, **a refutation must be replayable**: a `ConjectureRefutedInStandpoint` conjecture *must* name a
concrete `logic:ContradictionWitness` — the individual forced to `owl:Nothing`, the world it was found
in, and each jointly-inconsistent premise as a serialized triple. A refutation with no witness is an
unfalsifiable claim, not a refutation, and fails both the SHACL shape and the verify query. Withdrawal
is the one state that is never engine-produced: it is an author action, and a withdrawn conjecture
carries `VerdictReviewerAsserted`.

**Two symmetric promotion legs.** A conjecture that survives feeds forward, and so does one that dies.
A corroborated formula becomes eligible for the **positive** leg: `logic:conjecturePromotionCandidate`
points to a `logic:FormalizationCandidate` proposing to promote the formula to a canonical axiom —
still gated through the ordinary reviewer decision, because corroboration is provisional support, never
proof. A robustly refuted formula feeds the **symmetric anti-conjecture** leg:
`logic:antiConjectureObligationCandidate` points to a candidate `logic:NonEntailmentObligation`
forbidding the formula. A refuted formula is not merely discarded; it becomes a first-class commitment
that the foundation must never draw. The two legs mirror each other exactly under negation —
corroborated → axiom candidate, refuted → non-entailment candidate.

**Lakatos refinement.** A refutation need not end the inquiry. A weakened successor conjecture can link
back to its refuted predecessor through `logic:conjectureRefinedFrom` and forward to the witness it now
excludes through `logic:survivesCounterexample` — the "monster-barring" move, made auditable: the
corpus can show a refinement chain in which each successor demonstrably survives a counterexample that
killed its parent, rather than silently relabelling the claim.

**The bounded corpus pre-order.** Conjectures relate to one another through `logic:conjectureEntails`
(the formula φ entails the formula ψ). Its purpose is contrapositive propagation: if ψ is refuted and
φ entails ψ, then φ cannot stand and belongs on the re-test frontier. The relation is a pre-order *in
intent* (reflexive and transitive), and each edge is itself a conjecture test — that φ genuinely
entails ψ — not a bare assertion. This layer is **vocabulary plus the propagation competency
query**: the pre-order is carried edge by edge and queried directly, and its full transitive closure
over the corpus is not materialized as a stored relation — contrapositive propagation reasons over the
edges without the engine computing that closure as a persisted extension.

Corroboration rank and the [priority ordering for revision](LOGIC-SEMANTICS.md#deterministic-revision)
are independent. Surviving a challenge can strengthen the record for a
conjecture without changing which supports a counterfactual revision removes.

## The Ithkuil precision ethos

The [New Ithkuil comparison](LOGIC.md#design-influences-beyond-formal-logics--ithkuil)
motivates one local rule. Separate quantities that can vary independently.
For instance, the confidence of a reporter can change while a model's probability
estimate stays fixed. The four relevant predicates are
`logic:probability ≠ logic:confidence ≠ logic:weight ≠ logic:evidenceStrength` (the governing rules
are in
[LOGIC-SEMANTICS.md § Confidence, probability, weight, and evidence](LOGIC-SEMANTICS.md#confidence-probability-weight-and-evidence)).
It draws a second distinction the same way: **determinacy ≠ confidence** — whether a value is
ontically crisp, vague, fuzzy, probabilistic, or disputed is held separate from *how sure anyone is
about it*, exactly as Constitution **Principle 9** demands (`gmeow:Determinacy` versus
`gmeow:confidence`).

The ethos extends naturally outward, and the sections above are its application: factored claim
modality refuses to collapse six axes into one token; the proposition/token/attitude/evaluation split
refuses to collapse four constructs into "claim"; typed mereology refuses to collapse profile-local
supplementation into a universal axiom. Just as the quantitative axes refuse to collapse four numbers
into one, the foundation refuses to collapse **configuration / affiliation / perspective** into a
coarse grouping: mereology distinguishes the *collective*, the *count*, and the *quantity* readings
of a whole, and standpoint / vantage keep "from whose perspective" explicit rather than implied. The
single governing principle, stated for the charter:

> **Encode every distinction explicitly; refuse to collapse what is genuinely distinct.** Where two
> notions can come apart in any model the foundation must serve, they are two terms, not one.

Progressive disclosure under Principle 13 lets a consumer use a bundled view
such as the unary holon while retaining the distinctions in the underlying data.

## Graph-box organization

The annotation property `gmeow:graphBoxRole` describes a construct's role for
documentation, validation diagnostics and package consumers. Its values are
`gmeow:GraphBoxRole` resources. The standard roles include:

- **TBox** — the sort and type taxonomy: `logic:Kind`, `logic:SubKind`, `logic:Phase`, `logic:Role`,
  `logic:Category`, `logic:Mixin`, `logic:RoleMixin`, `logic:PhaseMixin`, and the
  endurant / perdurant / aspect / quality / mode spine.
- **ABox** — individuals plus their RDF 1.2 edge-property assertions (the native-edge-property
  feature, classified where it belongs).
- **RBox** — relation and property axioms: the `logic:properPartOf` characteristics (transitive,
  asymmetric, irreflexive), the profiled mereology relations, `logic:mediates`, and the rest of the
  relational discipline.
- **CBox** — statement context and assertion envelopes, including provenance,
  confidence, standpoint, temporal scope and disclosure metadata. A shape or
  diagnostic can carry this role when it concerns that assertion context.
- **ConfigBox** — runtime, package, profile, solver, service and transport
  configuration, distinct from the context of a particular assertion.

Roles are advisory, multivalued and open to future resource values. They do not
partition the ontology or confer logical class membership, ownership, imports,
graph routing or assertion authority. Preserve actual authored roles in consumers;
do not infer a missing role or force a construct into exactly one box. The native
carrier contract in [LOGIC-SEMANTICS.md](./LOGIC-SEMANTICS.md#triple-terms-reifiers-and-assertion)
recognizes descriptive default-graph resource annotations without turning them
into evidence or discarding their ordinary source rows.

## Scope and seams

This charter states the conceptual foundation; the mechanisms it names are made precise elsewhere in
the document set, and the boundary between *what the foundation declares* and *how the engine
realizes it* is deliberate rather than implied.

**The charter declares:**

- the normative design statement of the `gmeow:logic` foundation;
- the **gUFO-floor superset vocabulary** — the `logic:` foundational sorts and relations that cover
  the gUFO terms the measured floor reports as covered;
- the **feature primitives** of the greenfield map (`logic:WorldBoundary`, `logic:closedUnder`,
  `logic:Fluent`, `logic:Builtin`, the HiLog reification vocabulary, `logic:properPartOf` and its
  characteristics, the profiled mereology and `HolonicPosition` constructs, the factored claim-modality
  axes, the proposition/token/attitude/evaluation constructs, the typed-attack argumentation
  vocabulary, and the `FormalizationCandidate` / `NonEntailmentObligation` governance constructs) —
  declarations that add no axioms to the reasoned core until they pass the formalization lifecycle;
- the **gUFO ⊇ coverage discipline** — the standing requirement that every vendored gUFO term is
  measured by kind and judged on its native claim, and that every gap is listed by family in the coverage
  test. The
  `meta:gate-logic-gufo-superset` gate pins the measured judgments
  (`crates/pipeline/src/stages/conformance/corpus_tests/gufo_superset.rs`); a class-only count is not
  evidence for the properties. The temporary-situation role properties (`logic:concerns*`) and the
  qualified standing relations (`logic:standsIn` and its five sub-properties) are earned counterparts:
  the situation classes they connect are replaced by `logic:Fluent`, and the six properties gUFO states
  as functional carry `logic:functionalProperty`. Type categorization (`logic:categorizes`, with `logic:partitions` beneath it)
  and the derivation of comparative and material relationship types (`logic:isDerivedFrom`) are earned counterparts as well, as are the four quality-value links
  (`logic:hasQualityValue`, `logic:hasReifiedQualityValue`, `logic:hasAssociatedQualityValueType` and `logic:hasValueComponent`), the temporal boundaries and the event and participation
  relations. Refer to the [term inventory](LOGIC-BRIDGES.md#the-gufo-floor-is-measured-over-every-vendored-term)
  for the measured dispositions.

**Realized in the engine and the rest of the set:**

- **builtin execution** — the `logic:Builtin` registry runs;
- **scoped closed-world enforcement** — `logic:closedUnder` / `logic:WorldBoundary` enforced by the
  built-in closed-world lane co-resident with `logic:`;
- **discipline rule-authoring** — the OntoUML disciplines as authored `logic:` rules, whose
  operational lowering (rigidity as bounded world-quantification, identity supply as HiLog
  reification) is specified in
  [LOGIC-SEMANTICS.md § Operational semantics](LOGIC-SEMANTICS.md#operational-semantics-modality-and-identity-supply);
- **neuro-symbolic** integration and the **DOLCE / SUMO** bridge views.

The foundation declares its charter and vocabulary; the formal meaning of each mechanism is in
[LOGIC-SEMANTICS.md](LOGIC-SEMANTICS.md), the configuration of a reasoning request in
[LOGIC-CONTRACT.md](LOGIC-CONTRACT.md), the typed compilation target in [LOGIC-IR.md](LOGIC-IR.md),
and state-change semantics in [LOGIC-TRANSACTION.md](LOGIC-TRANSACTION.md).

## Foundation projection and discipline

UFO⁺ is authored canonically in `logic:`; the upper ontologies are generated, and they are not all
the same kind of projection.

For a **gUFO** view, check stereotype cardinality, identity overlap, anti-rigidity,
free-role integrity and relator mediation. A validation-only judgment records
which check the view supports. It supplies no license to infer the source from
the exported assertions.

**BFO, DOLCE, and SUMO** are generated alignment/bridge views, not truth-preserving projections,
unless a specific subfragment is certified as such in the loss ledger. They carry different
ontological commitments, and the maximal-source doctrine respects that rather than claiming a shared
foundation. A bridge view is labelled in [LOGIC-CONFORMANCE.md](LOGIC-CONFORMANCE.md) so no consumer
mistakes it for a sound projection.

### Disciplines as rules; cross-world rigidity; the witness obligation

The OntoUML disciplines are `logic:` rules, not external lint. The native evaluator derives
`logic:violation` facts reproducing, class-for-class, the offending sets the discipline checks
describe — five violation labels from four checks: `logic:StereotypeCardinality`, `logic:MixIden`,
`logic:FreeRole`, `logic:MixRig`, and `logic:RelComp`. The lowering certifies under
`logic:StratifiedNAFProfile`. The discipline checks are the regression specification of the lowering;
the lowering is the enforcement mechanism.

The [foundation cases](LOGIC-CONFORMANCE.md#the-two-orthogonal-correctness-axes)
use locally authored models to exercise selected externally defined patterns.
A clean control that triggers a discipline is a false positive on that control.
An applicable pattern without a matching finding identifies a coverage gap.
Agreement supplies evidence for the checked models and conditions. See the
[OntoUML mappings](../mappings/projections-ontouml.ttl) for stereotype links.

Profiled-mereology constraints are a *second* violation family, kept deliberately separate from the
OntoUML disciplines. Weak supplementation — a whole with a proper part has another proper part
disjoint from the first — is not a foundation-wide structural anti-pattern but an axiom that holds only
*within* a declared `logic:MereologyProfile` (see the typed-and-contextual-mereology-and-holons section
above). It is therefore a `logic:MereologyConstraint`, not a `logic:Discipline`, even though it is
emitted through the same uniform `logic:violation` predicate. Its lowering, also under
`logic:StratifiedNAFProfile`, is a three-step stratified Datalog chain over the asserted strict
parthood relation `logic:properPartOf`: `logic:overlaps` is derived positively (two entities that share
a proper part overlap, and a proper part overlaps its whole); `logic:disjoint` and the helper
`logic:hasDisjointCopart` are its negation-as-failure complements, range-restricted to co-parts of a
common whole so disjointness is only ever asserted where overlap is defined; and
`logic:violation logic:WeakSupplementation` fires for a whole that is supplementation-scoped (declared
under a profile via `logic:underMereologyProfile`) and has a proper part with no disjoint co-part. The
unary holon projection rides the same parthood relation: `logic:isHolon` is derived for any entity that
is simultaneously a proper part of some whole and itself a whole of some part — the lossy unary
projection of the relational `logic:HolonicPosition`. All these rules are inert on inputs that carry no
`logic:properPartOf` facts, so the OntoUML-discipline cases are unaffected.

Quality/quantity constraints are a further violation family, governing the stratification of a
`logic:Quality` into a frame-independent generic quality, the anti-rigid role it plays in a
bearer-context, and a frame-relative measured value — the YAMATO refinement adopted by-reference
(persistent quality identity, the generic-quality→quality-role ladder, and unit-independent true
quantity; `LOGIC-BRIDGES.md`). Like the mereology constraints they are
`logic:QualityConstraint` individuals emitted through the uniform `logic:violation` predicate, and
their lowerings certify under `logic:StratifiedNAFProfile`. Two are minted, each a single stratified
rule with a negation-as-failure complement. `logic:QualityRoleWithoutGeneric` fires for a quality
carrying a `logic:qualityRole` but no `logic:genericQuality` — a frame-relative value standing
without the frame-independent structure it refines (Principle 11 in role terms), the NAF complement
ranging over `logic:genericQuality`. `logic:MeasurementFrameMissing` fires for a measurement bearing a
`logic:unit` but no `logic:referenceFrame` — a value expressed in a unit without its frame, ill-formed
rather than merely under-specified (Principle 11), the NAF complement ranging over
`logic:referenceFrame`. Because the foundation chase is all-IRI (it carries no literal facts), the rule
keys on the IRI-valued `logic:unit` witness rather than the literal `logic:measuredValue` it qualifies —
the same move the holon coherence rule makes in keying on `logic:hasHolonicPosition` rather than the
literal `logic:holonicLevel`. The domain measurement predicates `gmeow:unit` and `gmeow:referenceFrame`
are sub-properties of `logic:unit` and `logic:referenceFrame`, so a domain measurement lifts into the
constraint's scope without the rule mentioning any `gmeow:` term — the same domain-grounding lift the
occurrent refinements use. Both rules are inert on inputs carrying no quality stratification, so existing cases
are unaffected.

Cross-world rigidity — the world-spanning universal quantifier that no ordinary in-world Datalog rule
expresses — is evaluated as a bounded closure pass over the finite materialized world set, emitting
`logic:rigidityViolation` quads in the world where rigidity persistence fails. Materialized worlds
alone never fire it: the pass judges a world only when typed accessibility records admit it from
the typing world (a direct epistemic record, or a chain of temporal succession records, each
asserted in the graph of its own subject), the individual still exists there, and the world
carries admissible evidence of the loss — an explicit `logic:notInstanceOf` assertion or a closed-world closure of the individual's type
statements that the world's reasoning contract declares. The same evidence is the only thing that
discharges an anti-rigidity witness. The full contract is
[LOGIC-SEMANTICS.md](LOGIC-SEMANTICS.md#admissible-evidence-for-a-cross-world-judgment).

Anti-rigidity's witness obligation — a world of existence where the instance lacks the type — belongs
to counterfactual construction in Stratum C; the `"anti_rigidity_policy"` profile field governs the
instance-level obligation facet. The operational semantics of the foundation are in
[LOGIC-SEMANTICS.md](LOGIC-SEMANTICS.md#operational-semantics-modality-and-identity-supply).
