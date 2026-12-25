<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Observations — the universal claim relator

> **Slice:** `https://blackcatinformatics.ca/gmeow/slices/observations` · **tier: core**
> One reified structure for every measured, sensed, claimed, or asserted value in the graph.

Most vocabularies scatter their claim machinery: SOSA for sensor readings, CIDOC E13 for
attribute assignments, bespoke relators for names, rights, and identities. GMEOW collapses
them into **one** structure — `Observation ≡ Measurement ≡ Standpoint ≡ IdentityFacet ≡
NameUsage ≡ RightsStatement ≡ KinRelationship` (Principle 9: every vantage is a co-equal
facet; no frame is privileged). An observation is a reified `gufo:Relator` mediating a
**vantage** (who holds it), an **observedFeature** (what it is about), and an
**observationResult** (what was found). SOSA/SSN, PROV-O, and CIDOC E13 are aligned by
reference (Principle 5).

This slice is the **Claim** end of the claim spine (Source → Chunk → EvidenceSpan → Claim,
Principle 14): an LLM output, a sensor reading, and a census entry are all observations —
stored with a vantage, never adjudicated by rank. Dimensioned values use the grounding slice's
single `math:Quantity` authority. Observations qualifies that object with unit/frame,
determinacy, uncertainty, and provenance; it does not mint quantity aliases or a second value
property.

## The core relator

### gmeow:Observation

The universal claim construct: a `gufo:Kind` under `gufo:Relator`. EL-axiomatised to
mediate at least one vantage and one feature (open-world); the closed-world "exactly one"
cardinality is SHACL's concern (Principle 7). Competing observations of the same feature
coexist rather than collapse — disagreement is data.

### gmeow:vantage

The agent or standpoint the observation is made from — the reified counterpart of the
`gmeow:accordingTo` annotation axis. The flat↔reified pairing is documented, not
axiomatised: `accordingTo` is an annotation property (keeping the OWL 2 DL downcast clean,
Principles 2–3), so vantage ⊑ accordingTo is realised in the projection layer. Range is
`gmeow:Entity`: a vantage may be a bare agent or a first-class Standpoint. Non-functional —
joint observations are valid.

### gmeow:observedFeature

The feature of interest — deliberately `owl:Thing`-ranged, because anything can be
observed: a place, a person, a proposition, a quality value. Per-kind narrowing is SHACL's
job, not the open ontology's.

### gmeow:observationResult · gmeow:isResultOf

The individual-valued result (a coordinate set, an instant, a quantity) and its inverse — the
explicit provenance leg of the measurement bundle. Uniformly individual-valued: scalar literals
live on a `math:Quantity`, never directly on the observation. Non-functional: one
observation may yield results in several frames; one consensus result may flow from many
observations. A property chain (`isResultOf ∘ hasReferenceFrame ⊑ hasReferenceFrame`)
lets results inherit the observation's reference frame (Principle 11).

### gmeow:observationMethod · gmeow:observationType

*How* it was done versus *what kind* of act it was — both open value vocabularies
(individuals, never subclasses). Method is functional and constitutive: a different method
is a different observation. Type is non-functional: a calibrated reading can be both
measurement and derived inference. Seeds cover measurement, sensory, standpoint, derived,
simulation, identity, naming, rights, kinship, and streaming.

### gmeow:Measurement · gmeow:SensoryObservation · gmeow:StandpointClaim

The shared specialisation spine, declared here so every consumer slice (temporal, places,
sensory, standpoint) deepens the *same* parent. `StandpointClaim` is the assertion form:
vantage = the standpoint, observedFeature = the proposition, observationResult = the
modality (unequivocal, probable, conceivable, refuted) — the structure the deception and
falsehood doctrine builds on.

### gmeow:facetSubject · gmeow:facetVantage

The observation-spine bridge bridge idiom: domain relators (IdentityFacet, NameUsage, RightsStatement,
VersionMembership) plug their role properties into the core roles via `rdfs:subPropertyOf`
(`facetSubject ⊑ observedFeature`, `facetVantage ⊑ vantage`, likewise `usageNamer`,
`usageAppellation`, `statementAbout`, `membershipAuthority`). A generic consumer asks "all
observations about Alice" and gets her names, rights, identities, and coordinates without
knowing any domain vocabulary. When `gmeow:selfAsserted` is true, the facetVantage is the
person themselves — self-assertion is top authority (Principle 9).

## Streams and scalar results

### gmeow:Stream

A time-ordered observation sequence (stream-to-trajectory design) — `streamOf` exactly one tracked entity,
composed via `streamSample`, hosted on a `streamPlatform`, produced by a `streamSensor`
over a `streamInterval`. Ordering is implicit in sample timestamps, never an asserted list
(Principle 12); deriving a continuous trajectory from the stream is the solver's job.

### math:Quantity

The one canonical dimensioned-quantity construct. `math:hasDimension` situates the quantity and
`math:quantityValue` carries a concrete magnitude where measured. Observations adds
`gmeow:quantityUncertainty`, `gmeow:unit` / `gmeow:hasReferenceFrame`,
`gmeow:hasDeterminacy`, and `gmeow:isResultOf`. Temperatures, counts, probabilities, and masses
share that authority while retaining their domain-specific subclasses and qualifiers.

### YAMATO quality stratification — persistent Quality, generic→role ladder, true quantity

A measured value is the *frame-relative reading* of a *frame-independent quantity* of a
*persistent quality* (Principle 11). `gmeow:Quality` (⊑ `logic:Quality`) is the enduring
quality of a `gmeow:bearer` — a patient's systolic blood pressure — that persists while its
values change; dated `gmeow:Observation`s attach to it via `gmeow:observationOf` +
`gmeow:observedAt`, so its value-history is a first-class series rather than disconnected
results. The quality instantiates a generic quality (`logic:genericQuality` → a
`gmeow:GenericQuality` such as `gmeow:pressure`) and plays an anti-rigid quality-role
(`logic:qualityRole` over `logic:Role` — `height` is `length` in a body-context). The
reading carries `gmeow:trueQuantity` → a `gmeow:Magnitude` (the unit-independent magnitude,
dimension only) plus the frame-relative `math:quantityValue` + `gmeow:unit` +
`gmeow:hasReferenceFrame`. These ground onto the `logic:` foundation by sub-property, so a
value expressed in a unit with no frame is the native `logic:MeasurementFrameMissing`
violation and a role with no generic is `logic:QualityRoleWithoutGeneric`. Worked end-to-end
in `examples/blood-pressure.ttl`.

### gmeow:MonetaryAmount

Money is a shared abstract `math:Quantity` value object. `math:quantityValue`
carries its one exact decimal magnitude, and `math:hasDimension` is explicitly
`math:dimensionless`. `gmeow:currency` names one complete scalar currency
ReferenceFrame. Money is not an enduring Entity, and currency is not an eighth
SI dimension. The same physical dimension alone does not authorize a financial
operation across different currencies. Employment, aggregation and finance keep
the existing MonetaryAmount IRI and amount roles. Observation context belongs to
the observing claim; a mathematical amount does not itself become the observer.

## The evaluative-primitive vocabulary

Policy findings and reader-specific disclosure decisions are observations too.
`PolicyFinding` reuses the policy vantage, judged feature and explicit result;
`DisclosureDecision` adds `disclosureReader` and a `DisclosureOutcome` result.
See the [identity and disclosure guide](../../../docs/identity-and-disclosure.md)
for recording-only admission, signature separation and private decision records.

A `HandleResolution` is the same kind of observation for a resolver's two-direction check of
an account handle. It keeps the resolver as vantage, the reified handle claim, the
observation time, each fetched document (`resolvedDocument`, with its own version label and
digest) and an explicit `HandleCheckOutcome`. See the accounts guide for the identity model.

### gmeow:Assessment · gmeow:assessmentCriterion · gmeow:assessmentRubric · gmeow:assessmentTarget · gmeow:assessmentScoreValue

Promoted to core from the norms extension (Principle 16): scoring a target against a
criterion or rubric is a genuinely cross-domain need (the preference extension reuses it
too), not norms-domain-specific. `Assessment ⊑ Observation` — vantage = the judge, human or
model; two disagreeing judges are coexisting cells, no winner (Principle 9).
`assessmentCriterion` / `assessmentRubric` play the `observationMethod` ROLE but are
deliberately not its subproperties (observationMethod is functional with a QualityValue
range; Criterion and Rubric are Entities — the claimModality axiom pattern).

`assessmentTarget` (⊑ `observedFeature` — the observation-spine bridge idiom) and
`assessmentScoreValue` (the datatype twin of `observationResult`) are core-owned here too.
They were briefly left behind in norms on the premise that they were "not reused outside
it"; that premise was false — the preference extension's hard-versus-soft competency query
reads `assessmentTarget`, and an extension may not reach into a sibling extension
(Principle 16). Their domain is this slice's `Assessment`, their superproperty is this
slice's `observedFeature`, and `Assessment`'s own `howToUse` mandates them, so the whole
property cluster belongs together in core. Their schema.org review-cluster alignments moved
with them into `mappings/equivalences.ttl`.

### gmeow:Criterion · gmeow:Condition · gmeow:EvaluationVerdict · gmeow:Rubric

The remaining evaluative primitives, likewise promoted from norms: `Criterion` (one
evaluative axis of a rubric, with named poles), `Condition` (a describable circumstance
whose canonical form is prose, never executed — Principle 12), `EvaluationVerdict` (the
closed held/not-held/undetermined trichotomy, seeded by `verdictHeld` /
`verdictNotHeld` / `verdictUndetermined`), and `Rubric` (a reified evaluation framework,
`⊑ SocialObject`). The norms extension additionally declares `Rubric rdfs:subClassOf Norm`
— a norms→observations bridge axiom (extension depending on core is legal; the reverse is
not, which is exactly why these primitives live here rather than in norms). Domain-specific
machinery that reuses these primitives (`ConditionGroup`, `ConditionExpression`,
`CriterionPole`, `ScoreAnchor`, `ScoreScale`, `ComplianceAssessment`, …) stays in norms.

## Solver boundary & alignment

Aggregation, calibration, consensus derivation, trajectory reconstruction, and
inter-frame conversion are computations, never assertions (Principle 12): the slice
records co-existing observations; the solver layer ranks, fuses, or projects them per
consumer policy. Suppressing a contested observation is projection-time filtering, never
erasure (Principle 10).

## Refinement readings

`gmeow:Refinement` is an `Observation` made by a named, versioned process
interpreting source records to produce an evidence-derived reading of one actual
feature of interest. `observedFeature` names that feature, which can be a source
record or its interpreted referent; `vantage` names the actual process version.
Retain actual source records separately through `wasDerivedFrom` and any supplied
input scope. A source-focused reading can keep its source record as the feature;
a being-focused reading keeps the being as the feature without adding another
observedFeature. Sources remain unchanged. New findings live in separate
observation records, reachable through the existing `observationResult`. A selected
referent can also be an individual-valued result. When a reading mints an entity,
retain its derivation from the refinement with `wasDerivedFrom`; do not manufacture
an identity independent of the observation that introduced it.

Use `refinementOutcome` for the reading axis:

| Value | Meaning |
| --- | --- |
| `refinementResolved` | One sufficiently supported reading was selected for this task. |
| `refinementBestGuess` | One reading was selected provisionally. |
| `refinementAmbiguous` | Several candidates remain, with none selected. |
| `refinementUnresolved` | This completed process produced no reading in its recorded scope. |

These values describe the reading, not world `Determinacy`, evidential
`SupportStatus`, truth or calibrated probability. Missing outcome data does not
mean unresolved. A changed process version or source revision gets a new
refinement; competing vantages coexist rather than overwrite each other.

`refinementCandidate` lists unselected alternatives. It is deliberately separate
from `candidateHypothesis`, whose `InferenceCommitment` domain would mistype an
ordinary refinement. It is not a subproperty of `observationResult`: listing a
candidate does not select it. A propositional candidate can be an Observation
using RDF 1.2 `rdf:reifies`; naming that record does not assert its quoted content.
An unresolved reading needs no fabricated result node.

Best-guess status is sufficient for a qualitative outcome; it has no default
numeric score. If a consumer records numerical belief, keep the existing typed
roles: `credence` belongs on a `DoxasticState`, `claimCredence` on a
`StandpointClaim`, and statement-level `confidence` qualifies a particular claim.
Do not put `credence` directly on a Refinement and accidentally type it as a
belief state. Nor does a high confidence turn a process result into source truth.

The [worked readings](examples/refinement-readings.ttl) show all four outcomes,
versioned process identities, unasserted candidate statements, source-bound
mention offsets and a chunk that also serves as a narrative segment.

## Dependencies

Depends on `kernel`, `entities`, `events`, `names`, `places`, and `temporal`. Consumed by
every slice that measures, claims, or senses anything — which is to say, by every slice;
the AI claim layer (GraphRAG provenance design) is its flagship consumer.

## Encounters and simulated-world witnessing

`Encounter` specializes `Observation`. Its `observedFeature` is the meeting Event,
whose participants, `eventTime` and `eventLocation` answer who met whom, when and
where. The observation retains its own `vantage`. `encounteredIn` identifies the
conversation or message node, separately from the event. For first-meeting recall,
filter events by the encountered participant and order their explicit event times;
this finds the first recorded meeting, not proof that no earlier meeting occurred.

`witnessedLocus` specializes `locatedAt` for an Observation and ranges over Location.
It records where witnessing happened; an observed event can occur elsewhere.
A simulated place is still a Location. Bind `hasReferenceFrame` on both the
observation and its place to the same virtual-world frame rather than treating the
place as geographic. `witnessedAtHead` is the immutable `xsd:token` state identifier
within that environment frame. The frame and token together select the witnessed
state; equal token spellings in different worlds do not identify one state. This
is not a generic digest or a mutable latest alias. A standalone environment-state
class is unnecessary for this consumer pattern; richer state entities can be
recorded as the observed feature without changing the head token contract.

See [encounters and worlds](examples/encounters-and-worlds.ttl) for two meetings
and two virtual worlds sharing a head spelling. Generic observation queries still
follow vantage and observedFeature; the spatial specialization does not replace
the event's participants or location.

### gmeow:measurementMetric

Use measurementMetric to name the metric, formula or weighting whose value a Measurement reports. Keep observedFeature for the actual target, vantage for the observer, observationMethod for the constitutive protocol, and observationResult for the individual-valued result. A scalar result remains a math:Quantity.

The metric role retains the supplied IRI. It does not type that resource as an InformationObject, Function, Measure or Quantity, and supplies no formula, unit, scale or execution claim. The role is optional and non-functional; the IRI constraint checks every supplied value without requiring a metric on every Measurement.

Preserve any supplied label as its original RDF literal, including its actual language tag and direction. Do not add a label or infer a language or direction where none was supplied. Equal labels provide no identity-merge rule.

In the fictional example below, two readings share their target, observer and protocol while retaining their separate metric IRIs and Quantity results. Both labels are deliberately plain literals in this invented graph. The dimensionless results are supplied fictional context, not a default or an inference from a metric IRI or label. Retain actual reported frames, scales, units and provenance through their existing roles. These supplied results are example records, not verified executions.

```turtle
@prefix ex: <https://example.org/measurement/> .
@prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .
@prefix math: <https://blackcatinformatics.ca/math/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .

ex:target a gmeow:InformationObject .
ex:observer a gmeow:Agent .
ex:protocol a gmeow:ObservationMethod .

ex:metricA rdfs:label "Example metric" .
ex:metricB rdfs:label "Example metric" .

ex:readingA
    a gmeow:Measurement ;
    gmeow:observedFeature ex:target ;
    gmeow:vantage ex:observer ;
    gmeow:observationMethod ex:protocol ;
    gmeow:measurementMetric ex:metricA ;
    gmeow:observationResult ex:resultA .

ex:readingB
    a gmeow:Measurement ;
    gmeow:observedFeature ex:target ;
    gmeow:vantage ex:observer ;
    gmeow:observationMethod ex:protocol ;
    gmeow:measurementMetric ex:metricB ;
    gmeow:observationResult ex:resultB .

ex:resultA
    a math:Quantity ;
    math:hasDimension math:dimensionless ;
    math:quantityValue 3.0 .

ex:resultB
    a math:Quantity ;
    math:hasDimension math:dimensionless ;
    math:quantityValue 5.0 .
```
