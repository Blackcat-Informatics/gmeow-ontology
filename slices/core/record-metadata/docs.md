<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Record metadata

This slice gives record stores a shared vocabulary for creation time, last
modification, local sequence order, fields chosen at run time and the artifacts
present in a record’s creation context. A catalogue entry, a message or an
annotation can use the same metadata without acquiring a domain-specific type.

## Preserve the time that was supplied

`recordedAt` locates creation of the record. `updatedAt` locates the last change
to the subject resource. Both accept standard `xsd:dateTime`, `xsd:date`,
`xsd:gYearMonth` and `xsd:gYear` literals. Keep the source datatype and its
actual timezone information. A month remains a month; it does not become a
midnight timestamp on the first day. An absent timezone remains absent.
These ranges introduce no new literal datatype or parsing convention.

`recordedDuring` and `updatedDuring` instead reference an established
`TimeInterval` or `NamedPeriod`. They preserve a period as an entity, independently
of any coarse literal. A vague phrase is not automatically a bounded named
period. Resolve its meaning with provenance before making that assertion.

Record creation differs from the event described, a witness asserting a claim,
a message being sent and a creative work being composed. Those clocks remain
separate. The safe `noteModifiedAt` and `dateModified` bridges expose the last
modification of the same resource through `updatedAt`.

## Keep order local

`entryOrdinal` is a zero-based `xsd:nonNegativeInteger`. Put it on an entry’s
occurrence node within its containing sequence. If two sequences order the same
content differently, give each sequence its own occurrences. The ordinal neither
identifies the content globally nor states importance. The email slice specializes
this property with its existing zero-based `participantOrdinal`.

## Treat run-time keys as content

Attach a `LabelledFacet` using `hasFacet`. Each facet has exactly one
`facetLabel`, preserving the source key as its supplied `xsd:string` or
`xsd:token`. Retain case, whitespace, punctuation and datatype. Do not convert
a verbatim string to token or normalize its source whitespace.

`facetLabelAsWritten` separately retains label wording supplied by the source.
It accepts an untagged string, a language string or a directional language
string, preserving the exact lexical form and any supplied language and
direction. Unspecified language or direction remains unspecified. Several
attributed wordings may coexist; no wording is required or preferred.
Keep the required `facetLabel` key or path separately. This relation neither
creates a normalized token key nor counts as `facetText` or `facetValue`
payload. It specializes the domain-free `lang:literalValue` carrier, preserving
the complete supplied literal without changing the existing key or payload
constraints (Principles 2, 4, 9 and 17).

A facet has at most one payload in total: `facetText` for text, `facetValue`
for a literal such as a number or boolean, or `facetStructuredValue` for a
structured value occurrence. Text retains supplied language and direction;
untagged source text remains an `xsd:string`. A label without a payload preserves
a present key with no content. It does not assert null or an empty value. Retain
an explicitly supplied empty string as a literal so it remains distinct from a
missing payload.

Flatten a producer’s run-time object into one facet per leaf and keep its relative
path label, such as `mood.tone` or `refs[]`. Such labels have no universal path
parser: delimiters and array notation retain the producer’s meaning. Repeated
labels remain separate occurrences, ordered by `entryOrdinal`. Name facet nodes
by position within their record; do not place run-time keys in predicates or IRI
fragments. Reviewed domain vocabulary remains preferable when its semantics fit.

A reviewer can add `facetConcept` links to existing GMEOW `Concept` nodes.
Several interpretations may coexist. Preserve the original label and use
statement metadata when the interpretation needs provenance or a standpoint
(Principles 9 and 10). The link interprets a label; it does not assert the truth
of the labelled content.

## Preserve payload structure and native terms

`StructuredValue` describes one payload occurrence. Choose exactly one branch:
a scalar with `structuredTerm`, a `StructuredMap`, a `StructuredSequence`, or an
explicit `StructuredNull`. An empty map or sequence keeps its type and has no
entries; null has its own type and no scalar or entries. An omitted payload
relation asserts none of these states.

`structuredTerm` carries the original RDF 1.2 term directly: IRI, blank node,
literal or triple term. It is an annotation property with no range or node-kind
restriction. Keep a literal's lexical form, datatype, language and direction.
The canonical integrity law admits at most one term by whole-term RDF identity,
so equal datatype values with different lexical forms remain distinct terms.

A map uses `hasFacet` and distinct `LabelledFacet` occurrences. Keep each supplied
key, including repeated keys. Existing literal payload channels remain available;
`facetStructuredValue` links a nested value, explicit null or resource scalar.
The three facet payload channels are mutually exclusive. `facetConcept` continues
to interpret the label and does not become a resource payload channel.

Map ordinals are optional: retain source order through `entryOrdinal` when given,
and do not invent order for an unordered map. A sequence uses `structuredItem`
and requires a nonnegative numeric ordinal position on each value occurrence.
For both containers, an entry has at most one numeric position and distinct
entries within the owner have different positions. Supplied lexical aliases of
the same numeric position remain valid. Distinct occurrence nodes retain
repeated values and keys; ordinal gaps do not manufacture missing items.

Opaque media can use a scalar occurrence with the original literal in
`structuredTerm` and existing `mediaType` and `charset` on that occurrence.
The role linking a holder to the occurrence determines which payload the media
metadata describes. This vocabulary supplies an RDF representation; it does not
convert opaque content, infer equivalence between representations or define a
serializer (Principles 2, 4 and 17).

## Identify context inputs without copying them

`contextIncluded` links a record to an information artifact that was present in
its creation context. `contextIncludedRelease` and `contextIncludedProjection`
retain the distinct input roles. Use a shared node for each release or projection,
with its own `contentDigest`. The existing algorithm-labelled digest contract
allows several digests on one artifact. No source bytes need be copied into the
record, and no new digest datatype is introduced.

A compiled projection has its own bytes and digest. Its presence does not imply
that its source release also reached the context. A release artifact can be typed
as a `Manifestation` when it embodies an edition or format of an `Expression`;
context artifacts in general are `InformationObject` instances.

Inclusion records exposure. It does not assert derivation, evidential grounding,
endorsement or actual use. Record any such stronger relationship separately when
there is evidence for it. The artifact’s digest identifies the input, while a
record’s own `contentDigest` identifies the record’s bytes.

The [cataloguing scene](examples/cataloguing.ttl) illustrates source precision,
position-named facets, typed and label-only fields, reviewed concepts and shared
context references. The [design rationale](design/RECORD-METADATA.md) explains the
canonical obligations and the bridges deliberately excluded.

## Retain an outside producer's record

Reception, authorship and truth remain separate. `ReceptionChannel` is an open
value vocabulary with conversation, tool answer, sensor feed, document read,
web fetch and component notice values. Put `receivedVia` on the record of one
holder's particular reception, or its attributed assertion reifier. Keep
independent receptions as independent occurrences even when their content is
the same. The single-channel law compares only that occurrence's channels; it
does not select a universal channel for a proposition or infer the holder from
its author. Existing statement standpoint and provenance retain that attribution.

`originatingTrace` and `originatingPacket` retain unresolved producer identifiers.
`evidenceReference` does the same for an unresolved evidence reference.
All three admit the supplied `xsd:string` or `xsd:token` through canonical
datatype unions. Keep the original lexical form and datatype, including case,
spacing and punctuation. Do not convert strings to tokens or normalize source
whitespace. Their producer namespace remains provenance.
Use actual source, trace, message or evidence links when those resources are
established; the literal reference neither invents a node nor proves resolution.

A `MalformedValue` is a rejected field occurrence, specializing `LabelledFacet`.
Attach it with `hasMalformedValue`, a specialization of `hasFacet`.
Its required `malformedField` specializes `facetLabel`; required `valueAsSent`
specializes `facetText`. The field admits `xsd:string` or explicitly supplied
`xsd:token`, retaining its datatype and spelling. The rejected representation remains a single
`xsd:string` preserving the chosen source characters. Apply the
existing type and subproperty closure when consuming the inherited facet
contracts. Repeated keys are distinct occurrences, named by source position.
The existing text/value exclusion prevents a simultaneous typed scalar payload.

The rejected representation is kept beside the record. It is never asserted on
the intended domain predicate as an invalid date, digest or code, and is never
silently repaired. Its refusal provenance records whose contract judgement is
being retained. The ontology does not execute an arbitrary producer contract or
authenticate that judgement. Exact characters do not certify source bytes,
transport escapes or a complete serialization; preserve a separate source
artifact when those are needed.

`evidenceAsWritten` keeps the writer's evidence wording, while
`durabilityReason` and `suppressionReason` specialize the existing nonfunctional
`description`. Text preserves supplied language and direction; unknown language
remains an untagged string. Several attributed reasons may coexist. The words
alone neither prove evidential support nor cause a durable write or suppression.

Put a suppression reason on the explicit RDF 1.2 reifier of the particular
`displayable false` assertion. Its binding law uses the existing lowered
statement subject, predicate and object. Validation therefore consumes completed
statement-metadata lowering; it does not invent source component facts, execute
display policy or authenticate a writer. Quoting a statement alone does not
assert it.

The false-object comparison uses boolean value equality, so a supplied
`"0"^^xsd:boolean` remains admissible without rewriting its lexical form.

Unresolved tag wording belongs to [tags](../tags/docs.md), a note's unresolved
purpose wording to [notes](../notes/docs.md), and encoded byte size to
[sources](../sources/docs.md). [Held records](../ai/docs.md#records-held-among-prose)
reuse the existing AI-owned code-point span properties without a reverse
dependency from record metadata to AI.
The [ordinary intake scene](../ai/examples/record-intake.ttl) brings all seven surfaces
together as source declarations, without claiming execution.

## Stated reasons on records and claims

statedRationale preserves a source's verbatim reason on an event, information
record or exact statement reifier. It has no domain and no description
superproperty, so an Event is not turned into an enduring Entity merely to
retain its reason. Untagged strings, supplied language and RDF 1.2 base
direction remain intact; no language or explanation is guessed.

Several attributed reasons can coexist. Keep the actual writer and standpoint
on their exact native statements when supplied. A reason is not a computed
cause or independently verified fact. resolutionRationale specializes this
relation for an AttentionResolution and keeps that narrower domain.
Its inferred general edge is not a new assertion by the source; no mandatory
reifier is demanded for an inferred edge.

The [ordinary operation account](../agency-records/examples/stated-reasons-and-operation-reports.ttl)
keeps a record's rationale, an event's rationale and the source's competing
operation reports separate.

## Content left out of a record on purpose

leavesOut relates a record to a LeftOutContent note for each piece of content that its
writer saw and did not store. leftOutReason gives the reason. The open values are
leftOutReasonPossiblePassword and leftOutReasonCookieValue. leftOutCharacterCount and
leftOutByteCount give the length, each in the unit its name states. For example, a
text of 12 characters was left out because it may be a password.

Never store the content, a part of it or a digest of it on the note. Leave out the
length too when it must stay hidden. A missing reason or length is unknown, and a
record without a note says nothing about whether anything was left out.

This differs from withholding stored content from a reader, which DisclosureOutcome
describes, and from hiding a stored statement, whose reason suppressionReason keeps.
The [left-out content scene](examples/content-left-out.ttl) shows a password, a cookie
value and a piece without a stated reason.

## Producer-supplied structure names

structureName retains the exact record-type tag supplied for a StructuredMap
occurrence. Preserve its supplied xsd:string or xsd:token literal, including
lexical form and datatype; do not normalize whitespace or infer token typing.
The tag does not identify a schema or RDF class and does not install a parser
or validator. It is independent of the map's field labels and is not a scalar
variant tag. Missing names remain missing.

For example, a supplied map can carry
ex:detail gmeow:structureName "PendingInput" while its hasFacet entries retain
their own facetLabel and typed or nested payloads. The
[query-context account](../query-context/docs.md#row-reasons-and-scoped-loss-observations)
shows nested maps, supplied record tags and native field values on a loss detail.

## Preserve a raw reception-channel code

`receivedViaCode` retains the producer's exact channel spelling as `xsd:string`
or an explicitly supplied `xsd:token`. It follows the same holder-specific
subject contract as `receivedVia`, while remaining a separate literal field.
Its global supplied-value closure checks the declared datatype union; it
does not classify a code, normalize whitespace, infer token typing or install
an arbitrary producer-code validator.

Put the code on one actual reception record, ordinarily the hearing Activity
when using AgencyRecords. Different holders or independent receptions use
separate records even when they share Message content. A Message subject is
appropriate only with independent evidence that its identity already denotes
one holder-specific reception. Message typing and source authorship are
insufficient. If that scope is unknown, do not put the code on globally shared
content or invent a holder-specific record merely to place the value.

Raw code and classified `receivedVia` may coexist when each is independently
supplied. Neither determines the other, and the existing classified-channel
law does not turn the raw field into a functional property. Missing metadata
has no default. There is no IRI-valued code field, subproperty bridge to
`receivedVia`, automatic vocabulary membership or proof of delivery, truth,
trust or holder isolation (Principles 4, 9 and 17).
