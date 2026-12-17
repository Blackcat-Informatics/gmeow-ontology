<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Standpoint — alignment & projection reference

The [position on disagreement](../../../docs/POSITIONS/standpoints.md)
explains why a correction and the original report can coexist. Follow
the [door example](examples/correction-and-disagreement.ttl) to distinguish
a challenge to a report from a correction or a withdrawal.

## Recording a position

Use `gmeow:accordingTo` for the standpoint, `gmeow:wasAttributedTo` or
`gmeow:mappedFrom` for the source, and `gmeow:confidence` for the assessment.
None determines either of the other two. The interval on the reported fact
(`gmeow:validFrom` and `gmeow:validUntil`) can predate the interval in
which a standpoint holds that position.

Use `gmeow:StandpointTenure` for the second interval. Its
`gmeow:tenureStandpoint` is the vantage and its `gmeow:tenurePosition`
identifies the position. The `gmeow:standpointClaim` link identifies the
claim observation. Closing a tenure records an end. Suppression on
withdrawal requires the holder's own act. See the
[claim lifecycle](../../../docs/claim-lifecycle.md).

When promoting a statement to `gmeow:StandpointClaim`, carry
`gmeow:accordingTo` into `gmeow:vantage` and `gmeow:standpointModality`
into `gmeow:claimModality`. Reverse those correspondences when flattening
a claim with a reified statement as its observed feature. An arbitrary
observed entity alone supplies no triple to flatten.

## Terms

| Term | Kind | Role |
|---|---|---|
| `gmeow:accordingTo` | `logic:AnnotationProperty` | the standpoint axis — *according to whom* a statement holds |
| `gmeow:standpointModality` | `logic:AnnotationProperty` | explicit five-value summary where a declared decomposition exists |
| `gmeow:Standpoint` | class (`logic:Kind`) | a named perspective/frame (often a bare `gmeow:Agent` instead) |
| `gmeow:sharpens` | transitive object property | the standpoint ⊆ / precisification order |
| `gmeow:madeWithinContextOf` | object property (no characteristic) | relates a standpoint that exists for reading works to the frame whose context its readings were made within — never a sharpening, so the subject does not become a case of the object |
| `gmeow:moreEntrenchedThan` | object property (irreflexive) | a ranker's dated, partial ordering of frames by entrenchment — never derived from `sharpens`, never closed across rankers |
| `gmeow:universalStandpoint` | individual | the frame that admits all precisifications |
| `gmeow:unspecifiedStandpoint` | individual | the default-of-silence frame for unindexed claims (unspecified, not universal) |
| `gmeow:StandpointTenure` | class (`logic:Situation`) | reified standpoint-time (a position held over an interval) |
| `gmeow:Scenario` | class (`logic:Kind`) | a hypothesized situation under consideration — a context that entertains a supposition without asserting it; one of the distinct typed contexts of the context algebra, distinct from `logic:PossibleWorld` and `gmeow:Standpoint` |
| `gmeow:State` | class (`logic:Kind`) | one state of affairs along a history — the position on a `logic:Path` that a `logic:Situation` realizes; succession between States is the typed relation `logic:temporallySucceeds`, distinct from `logic:Situation` (the reified state-of-affairs snapshot) |

## Term anchors

### gmeow:Standpoint · gmeow:sharpens

A named perspective/frame within which claims are held true — a state's official
position, a community's usage, an editorial point of view — minted only when the
frame needs its own identity (often a bare `gmeow:Agent` suffices). The [Standpoint EL semantics, §2](https://www.ijcai.org/proceedings/2023/0363.pdf)<!-- cite:standpoint-sharpening -->
represent a standpoint by a set of possible interpretations called precisifications.
Sharpening means set inclusion. A statement true in every interpretation of
the broader frame also holds throughout the narrower one. The converse can fail.

GMEOW uses `sharpens` for this direction of refinement and
`universalStandpoint` for the universal frame. An unspecified standpoint
lies outside that ordering. The transitive property alone supplies neither
a ranking of sources nor a procedure for deciding modal entailment.

### gmeow:madeWithinContextOf

Relates a standpoint that exists for reading works to the frame whose context its
readings were made within. Two such standpoints may share a context without either
being a sharper case of the other, so it is not a subproperty of `sharpens` and entails
no `sharpens` edge. It is not transitive, symmetric or irreflexive: chaining would
rebuild a refinement-like order, the subject is the reader and the object the frame,
and a standpoint reading within its own context is a legitimate degenerate case. It is
not for a person who holds claims about other things as well; use `accordingTo` there.

### gmeow:moreEntrenchedThan

A strict partial order between standpoints that exists only as dated claims attributed
to the party who ranks them: every edge needs a reifier annotated with
`gmeow:accordingTo` (the ranker) and `gmeow:validFrom` (the instant from which the
ranking holds). A missing claim means the two frames are incomparable, never equal and
never lower. It is transitive within one ranker's live claims, which a canonical check
requires to be closed; it is not declared transitive or asymmetric globally, because that
would chain different rankers' claims into a ranking nobody made and would reject two
rankers who rank a pair in opposite directions (Principle 9). It is never derived from `sharpens`,
and it is a presentation aid, not a confidence or a truth value; the top of a ranker's
order is not a primary or preferred frame.

What the canonical checks enforce:

- `gmeow:moreEntrenchedThanIrreflexivity`: no standpoint is more entrenched than itself.
- `gmeow:moreEntrenchedThanAttributionConstraint`: an edge without a reifier carrying both
  `gmeow:accordingTo` and `gmeow:validFrom` is rejected.
- `gmeow:moreEntrenchedThanRankerOrderConstraint`: one ranker may not hold a pair in both
  directions at once. Two rankers may. The pair is exempt when one claim is linked to
  the other by `gmeow:succeedsClaim` or `gmeow:correctsClaim`, or when either claim is
  retracted with `gmeow:retractsClaim`.
- `gmeow:moreEntrenchedThanRankerClosureConstraint`: a ranker who holds a live claim
  ranking a over b and a live claim ranking b over c must also hold a live claim ranking
  a over c. A claim is live when it is the object of no `gmeow:succeedsClaim`, of no
  `gmeow:retractsClaim`, and of no `gmeow:correctsClaim` statement whose reifier names
  the same ranker with `gmeow:accordingTo`. The ranker is read from the annotation on the
  correction statement, not from the correcting claim: a correction statement that names
  another party leaves the claim live, whichever claim it is made from, because a
  correction does not supersede or suppress the claim it corrects. A premise that is
  superseded, retracted or corrected by a statement that names its own ranker does not
  oblige, and the concluding claim must itself be live.

Together these checks reject a cycle of any length among one ranker's live claims: the
closure forces a live claim from the first standpoint of the cycle to its last, and that
claim meets the claim closing the cycle as a reversed pair. `logic:transitiveReach` is not
used for this, because it follows one fixed property over asserted edges and cannot be
restricted to the reifiers that name one ranker.

What is not enforced: the checks read the record as it stands and compare no dates, so
they do not judge the order at an evaluation instant. A cycle among the claims selected
at an instant `t` below (for example among claims that were all in force before one of
them was superseded) is reported by the consumer. The checks apply to a claim whose
first standpoint is typed `gmeow:Standpoint`. Only the ranker's own acts count: the pair
check exempts two claims of one ranker when either succeeds or corrects the other through
a statement whose annotation names that ranker, or when an activity associated with that
ranker retracts either. The closure check counts a succession, a correction or a
retraction in the same way. A succession, correction or retraction by another party is
that party's statement about the ranking; it exempts nothing and ends no claim's
liveness.

A ranker who changes or withdraws a ranking keeps the earlier claim and uses the claim
lifecycle relations on the reifier of the ranking statement: `gmeow:succeedsClaim` for a
reversal or replacement (the earlier claim stays valid for its earlier interval),
`gmeow:correctsClaim` for a ranking made in error, and `gmeow:retractsClaim` for a
withdrawal, each annotated with the same ranker and an effective time. There is no
separate end instant for a ranking. Name the reifier of each ranking statement so these
relations can reach it; the constraints read only the ranker's own succession, correction
and retraction, so name the ranker on each annotation and on the retracting activity with
`gmeow:wasAssociatedWith`. A ranker's own correction of a ranking looks like this, with the ranker on
the annotation of the correction statement:

```turtle
ex:reviewedRanking gmeow:correctsClaim ex:mistakenRanking
    {| gmeow:accordingTo ex:editorialBoard ;
       gmeow:validFrom "2026-05-01T00:00:00Z"^^xsd:dateTime |} .
```

Which claims enter one ranker's order is fixed by a stated evaluation instant `t`. A
claim participates when it names the ranker with `gmeow:accordingTo` and carries a
`gmeow:validFrom` not later than `t`. Two uses differ on suppression:

- A displayed order leaves out any claim suppressed with `gmeow:displayable false`, since
  suppression is how a record its holder withdrew leaves display (Principle 10); it
  also leaves out a claim corrected by a correction statement that names the ranker with
  `gmeow:accordingTo`, a claim whose retraction has taken effect by `t`, and a claim
  whose successor has taken effect by `t`.
- A historical order at `t` gives the ranker's present account of what it ranked at
  `t`: it is read from the record as it now stands, so a correction the ranker makes
  later changes the account of earlier instants. It ignores
  `gmeow:displayable`, which is a display policy and not a truth judgment. It keeps a
  superseded claim for every `t` before its successor took effect and leaves it out from
  that instant on. It leaves out at every `t` a claim corrected by a correction statement
  that names the ranker, because the ranker then rejects the earlier validity of its own
  claim. A correction statement that names another party removes the claim from neither
  order: a correction does not supersede or suppress the claim it corrects. The corrected
  claim itself stays in the record either way. It keeps a retracted claim for every `t`
  before its retraction took effect and leaves it out from that instant on, because a
  retraction withdraws endorsement from then on and does not erase that the claim was
  made. A lifecycle relation takes effect at the earliest `gmeow:validFrom` on its own
  statement; one that carries no such date counts as in effect at every `t`.

In both uses the consumer closes the selected claims transitively, per ranker, and leaves
any pair still unordered incomparable. If the selected claims contain a cycle, the
ranker's ranking is inconsistent at `t`; a consumer reports it and does not pick a side.
Every case above is decided by the graph, the ranker, `t` and the use, so two consumers
given the same four select the same claims and derive the same order.

### gmeow:correctsClaim

The claim lifecycle accepts assertion-act tokens, claim-bearing records and RDF
reifiers without converting between them. `succeedsClaim` and `correctsClaim` have
universal `logic:Thing` domains and ranges; `retractsClaim` has an `Activity` domain
and a universal range. These universal bounds add no `gmeow:Entity` type to a
claim token and no `ClaimToken` or `Activity` type to a record or reifier. The
withdrawal subject still acquires its `Activity` type. The generic
supersession relation and its inverse keep the same universal bound.

A correction disputes the earlier account while preserving the evidence for it.
The two patterns below keep the original claim available.

| Case | Pattern | What is recorded |
|---|---|---|
| Two parties simply disagree; nothing is corrected. | A `gmeow:ClaimEvaluation` that `gmeow:evaluates` the claim | The evaluator's standpoint (`gmeow:accordingTo`) and the verdict it `gmeow:expresses`. Evaluations by other standpoints coexist. |
| A standpoint states, on a codified basis such as a checked record or a rule that decides between the two claims, that another claim is wrong. | `gmeow:correctsClaim` from the correcting claim to the corrected claim | The correcting standpoint (`gmeow:accordingTo`) and the effective time (`gmeow:validFrom`) on the relation. |

`gmeow:correctsClaim` is not a sub-property of `gmeow:supersedes`. A correction derives no
`gmeow:supersedes` and no `gmeow:supersededBy`, and it gives no reason to set
`gmeow:displayable false`: the corrected claim is retained unchanged and stays
retrievable beside its correction. No data sets `gmeow:displayable false` because a
claim is disputed, corrected or evaluated; what a particular reader sees of a disputed
claim is decided at projection. Principle 10 names the cases that do prompt suppression.
A claimed state that changed is `gmeow:succeedsClaim`, and a standpoint withdrawing its
own claim is `gmeow:retractsClaim`; neither is a dispute.

The suppression warning on a standpoint tenure (`gmeow:WithdrawnStandpointSuppressionConstraint`)
concerns a holder withdrawing its own position: it fires only for a tenure whose interval has
ended and whose held claim (`gmeow:standpointClaim`) is retracted by an activity that
`gmeow:wasAssociatedWith` the claim's own `gmeow:vantage`, which is the tenure's standpoint.
The retraction is read on the claim, the canonical encoding; a retraction with no stated
actor, or by another party, does not fire it. A tenure whose interval merely ended is not
reported, and a correction or dispute by another party never prompts a display flag.

```turtle
# Plain disagreement: the neighbour doubts the report and corrects nothing.
ex:neighbourDoubt a gmeow:ClaimEvaluation ;
    gmeow:evaluates   ex:blueClaim ;
    gmeow:accordingTo ex:neighbourView ;
    gmeow:expresses   ex:blueClaimUnwarranted .

# Correction: the inspector checked the paint record and says the report is wrong.
ex:redClaim gmeow:correctsClaim ex:blueClaim
    {| gmeow:accordingTo ex:inspectorView ;
       gmeow:validFrom "2026-04-02T09:00:00Z"^^xsd:dateTime |} .
```

The complete example is `examples/correction-and-disagreement.ttl`. Its competency
question in `tests/competency.ttl` asks for the claims of the inspector's correction and
receives both `ex:blueClaim` and `ex:redClaim`.

### gmeow:StandpointModality · gmeow:claimModality

The five values are `unequivocal`, `probable`, `conceivable`, `refuted` and
`bullshit`. The last expresses indifference to truth. An absent value
supplies no modal force. Use `claimModality` on a `StandpointClaim` and
`standpointModality` on an annotated statement. A set of independent axes
has a lossless summary only when it matches a declared decomposition.

### gmeow:StandpointTenure · gmeow:tenureStandpoint · gmeow:tenurePosition · gmeow:standpointClaim

The reified, time-scoped fact that a standpoint held a position over an interval —
recognition granted in 2008 and withdrawn in 2030 is an opened-then-closed tenure,
retained during ordinary revision (Principle 10). Separately authorized erasure follows the [claim lifecycle contract](../../../docs/claim-lifecycle.md). `tenureStandpoint` is the holding standpoint,
`tenurePosition` the standpoint-indexed claim it held, and `standpointClaim`
(functional) the one observation the tenure generates — the tenure being the
time-scoped fact, the claim its observation.

## SSSOM alignments

The [alignment cells](mappings/equivalences.ttl) generate
`generated/mappings/gmeow-standpoint.sssom.tsv` under Principle 5.

| GMEOW | Predicate | Target | Note |
|---|---|---|---|
| `gmeow:accordingTo` | `skos:relatedMatch` | `prov:wasAttributedTo` | standpoint ≠ source — a neutral source can record a partisan claim |
| `gmeow:StatementMetadata` | `skos:relatedMatch` | `np:Nanopublication` | a reified statement-with-provenance is a nanopublication minus the PID |
| `gmeow:StatementMetadata` | `skos:relatedMatch` | `crminf:I4_Proposition_Set` | the reified base triple is the proposition a belief is about |
| `gmeow:StandpointTenure` | `skos:relatedMatch` | `crminf:I2_Belief` | a temporal belief held over an interval (CRMinf I2 is itself temporal) |
| `gmeow:standpointModality` | `skos:relatedMatch` | `crminf:J5_holds_to_be` | the belief value (true/probable/possible/false) |
| `gmeow:StatementMetadata` | `skos:relatedMatch` | `wikibase:Statement` | GMEOW's reifier is Wikidata's statement node — but with no rank |
| `gmeow:accordingTo` | `skos:relatedMatch` | `wd:P3680` | Wikidata "statement supported by"; its inverse "disputed by" (P1310) is just another coexisting claim in GMEOW |
| `gmeow:StatementMetadata` | `skos:relatedMatch` | `schema:Claim` | GMEOW refuses ClaimReview's single-verdict false-credibility |
| `gmeow:StatementMetadata` | `skos:relatedMatch` | `prov:Entity` | a reified claim is a provenance entity attributed to its standpoint agent |
| `gmeow:Standpoint` | `skos:relatedMatch` | `prov:Agent` | a standpoint is often (not always) the agent that bears an attribution |
| `gmeow:StatementMetadata` | `skos:relatedMatch` | `oa:Annotation` | body = the quoted triple, target = its subject, creator = the standpoint |
| `gmeow:Standpoint` | `skos:relatedMatch` | `dul:Description` | a standpoint is a DnS Description — a perspective/conceptualization |
| `gmeow:StatementMetadata` | `skos:relatedMatch` | `dul:Situation` | the claim is the DnS Situation that satisfies the standpoint's Description |

These related matches identify points of contact. They establish no
equivalence between the full systems. A source rank does not authorize
a choice among standpoints in the canonical graph.

## Projection boundaries

Compare the [standpoint fixture](../../../tests/fixtures/coverage/standpoint.ttl)
with the [conformance cases](../../../crates/validate/tests/conformance_cases/conformance_standpoint.rs).
The following five queries under `generated/queries/` illustrate different
choices about denial, attribution and loss.

| Query | What the view carries | What to check |
| --- | --- | --- |
| `standpoint-owl2.rq` | An asserted axiom and a `standpointLabel` with a frame name. `Box` represents a settled claim and `Diamond` groups probable and conceivable claims. | A denial cannot be exported as an assertion of the denied axiom. The grouped label loses the distinction between likelihood and possibility. |
| `standpoint-crminf.rq` | An argumentation, a belief and a reference to its object. A `refuted` claim carries the belief value `false`. | Check that the denied proposition remains unasserted. A reference to an entity alone cannot recover a triple. |
| `standpoint-oa.rq` | An annotation connects a body, target and creator. | The creator identifies a frame in this view. The annotation alone cannot recover the full modality or confidence. |
| `standpoint-schema.rq` | A claim attributes text to a standpoint. For an entity input the text can be its IRI. | Denials are excluded. The text cannot establish a verdict about the claim. |
| `standpoint-prov.rq` | A qualified attribution connects a reified proposition to a standpoint agent. | A consumer cannot recover belief value or confidence from attribution alone. |

The [reified claim](../../../tests/fixtures/coverage/standpoint-claim-reified.ttl)
and [entity claim](../../../tests/fixtures/coverage/standpoint-claim-entity.ttl)
illustrate why the observed feature matters. Keep the source claim when
a consumer needs a distinction the selected profile loses.

## Verification

The [standpoint conformance cases](../../../crates/validate/tests/conformance_cases/conformance_standpoint.rs)
check coexistence, suppression and the representable outputs of the five
profiles. Inspect the [projection guide](../../../docs/projections.md)
for how to select a generated profile.
