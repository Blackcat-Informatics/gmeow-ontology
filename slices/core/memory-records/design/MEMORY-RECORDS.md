<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Memory ownership and source boundaries

The memory item remains the `ai` owner's observation role. Its prose field adds
literal content without deriving an information-object type for the remembered
claim. The lasting bank identity is a separate information object. Existing
coreference `versionOf` binds revisions to that identity, and `supersedes`
preserves replacement history. The bank's textless invariant applies to payload
fields, not to its human-readable label.

The audience value really specializes kernel `ProjectionContext`, whose existing
meaning is the who-axis of projection. Disclosure posture remains the independent
`DisclosurePolicy`. The annotation-property form of `bankTier` preserves a
claim-local audience; an annotation-to-object subproperty assertion would change
the OWL projection's typing and is not authored. Actual eligibility, access checks
and release decisions remain consumer computations.

`BankReview` and `CurationEpoch` are event classes specializing the real
provenance `Activity`, not endurant kinds. Review completion of the current
decision and complete reading of a revision are distinct facts: the activity can
record a crisp decision instant and still have `readToEnd false`. Several review
decisions may coexist. None is modeled as proof of subsequent mutation.

The existing `Summary` supplies source derivation semantics. A paraphrase anchor
belongs to the summarizer's text, so it is neither a quotation nor a separate
source extraction. Runtime-kept appraisals reuse `accordingTo` directly, just as
other information objects do. Their beneficiary, original word source and runtime
responsibility remain distinct; no default self-assertion is fabricated.

Historical curation is modeled only on the external source-evidence side of the
existing claim-lifecycle boundary. The event produces a successor artifact from
a predecessor; a documentary description is evidence about that event. These
directions justify the actual `wasGeneratedBy` and `wasDerivedFrom` obligations
on the successor, while forbidding a spurious documentary ancestry of the event.
Original artifact identity uses the sources owner's domain-free `contentDigest`.
Epoch-specific digest fields name other artifacts' bytes and therefore are not
subproperties of an Activity's `contentDigest`.

Canonical class-local value restrictions and closed required paths state selected
record contracts without changing generic memory items, summaries or activities
that do not use these new fields. Thirteen realized integrity formulas cover
language-bearing values, textless bank identity, bank revision prose, review
lineage, summary source evidence, runtime offering standpoint, source artifact
digests, digest agreement and lexical tags, and historical successor provenance.
Every outer guard has an actual class or predicate target; disjunctions are never
unsupported OR-only outer guards. No hand-authored shape, parser, hashing engine,
review framework or store executor is introduced.

These are semantic reuse claims, not asserted exact equivalences to an external
memory or review vocabulary. The canonical observation, audience, provenance,
source, event and coreference owners supply meaningful grounding without erasing
their distinctions (Principles 4, 5, 9, 11, 17 and 19).

## Trace-retention classification axis

MemoryRecords owns the retention-domain classification vocabulary and consumes
the Notes owner’s actual Annotation carrier. `TraceMarkClass` specializes
`logic:QualityValue`; its open members classify annotations rather than events
or source content. The optional, nonfunctional `traceMarkClass` role names
actual supplied values on an Annotation, without a preferred category or a
closed local taxonomy (Principles 4 and 9).

The single property-global closure validates supplied Annotation subjects and
TraceMarkClass values. No class-local requiredness, cardinality, functionality,
Constraint, generic annotation Kind or partially specified mark class is added.
Existing Annotation target and motivation obligations remain intact. The actual
curator and standpoint use existing provenance rather than an Observation
vantage; no target, motivation or body is manufactured to satisfy a parent
contract. The direct Notes dependency reflects this real formal reuse.

The high-friction correction value classifies a teller’s reading of an earlier
unsuccessful attempt followed by another attempt of the same tool and arguments
in an episode. It supplies no formal class or event type for that reading and
no rule that derives attempts, equality, chronology, truth or endorsement from
the value. Evidence and attribution remain on the actual source reading and
annotation. The category neither carries confidence nor executes retention.

The classification foundation is separate from packet identity and trace
finality. Existing record identifiers and ordinals do not supply a packet’s
digest algorithm, preimage or comparator. A finalized committed journal head,
distributed-ledger settlement and a trace watermark below a continuing packet
order are different contracts. No alias, generic protocol carrier or finality
claim is introduced by these classification terms (Principles 5, 11, 17 and 19).

## Complete mark and anchor source contract

TraceMark is the complete retention-domain specialization of Notes' Annotation,
with one actual InformationObject event record on the sole annotationTarget
role. It adds no second target predicate or synchronization constraint. The
existing target maximum and motivation contract remain inherited; local target
typing and requiredness express this specialization. The actual curator,
motivation and source attribution are mandatory source facts, never generated
from a category name, missing record, event label or Observation vantage.
An optional curator note is not raw trace content.

TraceMarkClass remains the existing open scheme. A TraceMark requires actual
supplied classification values locally without narrowing the general Annotation
role or adding a maximum. Local class names remain local identities rather than
new general seeds. The existing high-friction member is unchanged. Categories
describe the curator's reading, not EventTypes, truth, importance rank or
retention execution.

The source event placement is traceMarkAt, not eventTime or recordedAt. One
original temporal literal and one actual complete TemporalFrame are required
per coherent mark. Preserve source precision, lexical identity and timezone;
do not inherit an Events UTC default, invent a clock/calendar/instant or claim
a conversion. The domain-open hasReferenceFrame spine introduces no Event or
Observation typing. Its actual Places owner and Temporal's actual TemporalFrame
owner retain complete frame obligations. The new direct dependencies name both
owners instead of copying frame laws.

Each coherent TraceAnchor retains one original xsd:hexBinary anchorPacket and
one actual anchorSourceProfile declaration. Source interpretation identifies
the full digest construction and exact packet byte-preimage convention as well
as selected episode/round meanings. The plain InformationObject profile is
descriptive source evidence, not a generic hash framework, synthetic algorithm
identity or executable profile. Source admission requires its actual applicable
content; graph typing alone cannot authenticate that content. Missing or invalid
interpretation fails the selected normalized role while raw evidence remains
under its actual meaning.

The original packet literal is not retyped to the mathematically distinct
algorithm-digest datatypes. Width does not choose an algorithm. No contentDigest
superproperty would be sound: this literal denotes supplied packet bytes, not
the anchor descriptor's bytes. A packet artifact is not created from a hash,
and no key, equivalence, verified bytes, source adapter or recorder join follows.

Episode and round evidence uses existing scalar StructuredValue occurrences
and exact structuredTerm, including unresolved resource identifiers and typed
literal ordinals. No Activity endpoint, string coercion, numeric datatype or
ordinal base is guessed. Require atomic scalar witnesses only; existing
whole-term uniqueness and branch exclusivity remain with RecordMetadata. The
new direct RecordMetadata dependency reflects this actual reuse, without a new
scalar class or duplicated integrity law.

The packet-status contract uses three independent realized Formula trees.
The presence tree has two atomic existential alternatives: actual anchor or
explicit supplied flag. The false-flag tree positively binds mark and flag,
compares Boolean value with termEqual, and requires an atomic anchor witness.
The affirmative tree positively binds mark and flag, compares Boolean value,
and prohibits atomic anchor existence. These trees preserve each individual
true/1 and false/0 alias without rewriting the original literal. Local maximum
one on the original flag does not claim simultaneous-alias coexistence.
No mixed presence/inner-universal conjunction or joined affirmative existential
is introduced. The scalar tree's two independently positive role guards retain
scoped UNION violations under ordinary negative projection. No component filter
or new native failure-marker lane is selected.

Direct all-values restrictions, class-local required closure and qualified
maxima express the remaining source contract. Only the seven new roles receive
new property-global endpoint closure. Existing generic annotation, curator,
frame, structured-term and classification properties are not globally narrowed.
Several supplied curators, classifications and anchors remain allowed. Optional
flag/episode/round absence stays valid subject to the explicit packet-status
laws; no missing value becomes false, zero, null or a default identifier.

The mark/anchor unit is independent of the ordered packet inventory, the
time-then-digest ordering prescription, monotonic finality, producer committed
frontiers and explicit give-up of lost marks before advancement. Distributed
ledger settlement, vault loss coordinates and historical curation artifacts
retain their existing meanings. A source declaration does not execute trace
retention or deletion and cannot establish a complete producer inventory or
absence proof. No finality, native execution or consumer-adoption claim is
introduced (Principles 4, 7, 9, 11, 12, 17 and 19).

## Recorded packet evidence reuses the anchor spine

TracePacketLedger is an actual InformationObject ledger record, with actual
observed-packet membership through tracePacket. It does not require a snapshot,
commit boundary, complete history, source profile or invented empty inventory.
Membership stays nonfunctional and optional on ledger records. Actual source
evidence determines which descriptors were recorded; digest or time agreement
alone creates no member or packet resource.

TracePacket specializes the existing TraceAnchor descriptor, inheriting the
original hexBinary digest, required actual per-anchor source profile and optional
exact episode/round scalar roles. Existing scalar branch and whole-term laws
remain with their owners. No duplicate anchor law, hash construction, ledger
profile or packet identity mechanism is selected. A ledger must not acquire
anchorSourceProfile and its anchor/digest obligations merely by listing packets.

The original source ordering-time value is tracePacketAt. The property domain
is TraceAnchor so that an actual key time does not imply observed TracePacket
membership. Only recorded TracePacket locally requires exactly one original
temporal-union value and one actual complete TemporalFrame. Literal maximum
one qualifies onDataRange with the actual temporal union, not onClass Thing.
Frame maximum one counts object endpoints while its typed all-values sibling
requires TemporalFrame. The existing temporal/reference-frame profile remains
authoritative; no default clock, UTC, rounding or calendar reinterpretation is
introduced. Event placement, mark placement and transaction time remain distinct.

The new surface is two classes and two properties with five direct restrictions,
two class-local required-path closures and two new-property endpoint closures.
It adds no Formula, Constraint, failure marker, generator, fixture or runtime
order implementation. Existing direct dependencies already name all owners;
no manifest or cross-slice seam changes are needed.

The time-then-digest comparison mechanism and the order laws that need it are
not part of this evidence unit; the finality declarations below do not
author them. No reported order pair tuples or blanket source
commit-history/completeness prerequisites are added to this evidence unit.
Current numeric integrity comparison must not be used as a temporal or digest
comparator; PurRDF owns the existing typed value mechanisms and any actual
GMEOW exposure/projection verification remains explicit. Structural membership
does not execute recording, joining, retention or deletion and establishes no
consumer adoption (Principles 4, 7, 9, 11, 12, 17 and 19).

## Source-reported feed-position metadata

The optional, nonfunctional `tracePacketPosition` specializes the existing
TraceAnchor descriptor with one source-reported role, ranging over
`xsd:nonNegativeInteger`. Every supplied literal keeps its complete datatype
and lexical identity. Its interpretation belongs to the actual per-anchor
`anchorSourceProfile`, including any numbering origin and whether zero is
permitted. Datatype membership alone neither supplies nor overrides that
source convention. Several attributable values may coexist; omission is
unstated rather than zero or a source-generated default.

The existing TraceAnchor digest and applicable-profile obligations remain
inherited. No profile, packet artifact, recorded membership, clock or ordinal
is fabricated to complete a descriptor. Keep exact-statement source, declaring
perspective and recorder. No new class, constraint, requiredness, maximum,
closure, dependency, numbering law or comparator is added. Packet time and
digest interpretation retain their owners; producer frontiers, finality and
lost-mark accounting remain separate from this metadata-retention seam.
These declarations perform no recording, comparison, retention or deletion
and establish no native execution or consumer adoption (Principles 2, 4, 7,
11, 12 and 17).

## Finality declarations without an order law

Three records concern when the marking of a ledger of recorded packets is
final: TraceWatermark, TraceMarkFrontier and TraceMarksGivenUp. Each is an
InformationObject sub-kind that says what a recorder or producer declared and
nothing more. Each requires its declarer through wasAttributedTo, in the form
the mark uses: an all-values restriction over Agent and a class-local
closed-world entry. The declarer is not the producer the declaration belongs to,
although one agent may be both.

A watermark and a frontier share two required roles, traceFinalityLedger
(ranging over TracePacketLedger) and traceFinalityProducer (ranging over Agent).
Their union domain also admits the give-up, where both roles are optional. A
watermark declares that marking is final for every packet of its ledger at or
below its cut: no mark will name such a packet. It belongs to the producer it
names, and it must not pass any applicable late-producer frontier. A frontier is
the committed point of a producer that marks events later. It declares no
ledger-wide finality and makes no packet eligible for discard; what it adds
beyond a watermark is a bound that the watermark must not pass. A watermark adds watermarkPacket over TracePacket, so its cut carries the
packet's ordering time and frame; a frontier adds frontierPoint over
TraceAnchor, so its committed point is a packet key that need not be a recorded
ledger member. A give-up requires givenUpReason, a literal that keeps the
producer's wording rather than a coded category, and may name the packets
through givenUpPacket over TraceAnchor. Requiredness is a
class-local closed-world entry, with an all-values restriction that types the
value, the form the mark and recorded packet use. The six roles each receive property-global endpoint
closure.

Single-valued cut and point are two validation constraints over term
distinctness, not functional axioms. In the OWL projection a functional axiom
would make a second value the same individual as the first, and the declaration
should be reported instead. A third constraint requires a watermark's ledger to
list its cut packet through tracePacket: a join of the watermark, its ledger and
its cut that checks listing only, and does not check that the ledger lists every
packet it observed. None of the three constraints compares a time or a
digest. A structural assertion rejects any constraint on a finality role or
class that uses a relation other than the type test, the finality roles, the
ledger-membership link (tracePacket) and term distinctness, and others reject
sub-property, inverse, chain, rule-body and non-constraint formula use of the
roles, so nothing is derived from a declaration. Another rejects any worked
watermark whose ledger does not list its cut. Each of those bans carries a
fail-witness fixture that supplies the banned pattern, so the ban is shown to
match.

Deferred laws, and why. Four laws are not authored: that the ledger's order is
time then digest; that a watermark is inclusive and never moves backward; that
every applicable late-producer frontier is respected before a watermark
advances; and that lost marks are given up before a watermark passes their
packet. Each needs a typed comparison of temporal values and of binary digests
as a bound integrity relation. The existing numeric comparison handles finite
numbers only, and relabeling it would compare lexical or numeric forms instead
of times and digests; a formula that cannot be evaluated is not a law. Until
that comparison exists, the terms and their notes say that the order is
recorded, not checked. Consequently nothing verifies that one watermark is at or above another, that a
watermark stays at or below every applicable late-producer frontier or that a
give-up came first. Listing of the cut packet in its ledger is not among the
deferred laws: it is a plain join that needs no comparison, so it is authored
here.

Conditional discard eligibility is preserved as prose on the watermark: an
unmarked packet at or below the cut that is old enough under the recorder's own
policy is eligible only on those conditions. No role records the policy's
verdict, a recording or a deletion, so no execution is claimed (Principles 4, 7,
9, 11, 12, 17 and 19).
