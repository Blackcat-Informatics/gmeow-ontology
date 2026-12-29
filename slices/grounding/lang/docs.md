<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Language grounding

A text can have several parses. Each parse may support several readings. Keeping
these apart lets a consumer quote the text, compare the parses or reason about
a particular reading without silently adopting one interpretation.

Start with the [grounding contract](../README.md). Language owns the sign system,
form, sense and act of interpretation. [Logic](../logic/docs.md) owns the
formula a reading can denote. [Mathematics](../math/docs.md) owns structures and
measurements such as the finite sets in the [regex example](design/LANG-REGEX.md).
See [language identity](../../../docs/POSITIONS/languages.md) for the rationale,
[core language](../../core/language/docs.md) for document fields and
[languages](../../extensions/languages/docs.md) for varieties and proficiency.

The [manifest](manifest.ttl) identifies this core slice. Its namespace is
`lang:` = `https://blackcatinformatics.ca/lang/`. The [module](module.ttl)
defines the terms and their logical constraints.

## The design set

Each row distinguishes a design commitment, a contract visible in source or a
bounded case with specified checks. A fixture identifies what a run can establish.
A successful run requires its own result for a named input and producer.

| Document | Realized state | Evidence |
|---| --- |---|
| [Language](design/LANG.md) | Design only | Design commitments and division of responsibilities under Principle 19. |
| [Forms](design/LANG-FORMS.md) | Built | The [source example](examples/forms-and-sign-systems.ttl) includes a sentence, a multiword token and competing analyses. |
| [Meaning](design/LANG-MEANING.md) | Built | The [quantified case](tests/conformance-fixtures/meaning-cats-chase-mice.ttl) fixes quantifier scope and argument order for one supported fragment. |
| [Translation](design/LANG-TRANSLATION.md) | Partial | Catalog records identify source and target surfaces, review status and gaps. Attribution requires separate evidence. |
| [GMN](design/LANG-GMN.md) | Built | The [codec](../../../crates/lang-bridge/src/gmn1_codec.rs) delimits the round-trip domain. Cost claims apply to the measured inputs and counter. |
| [Projections](design/LANG-PROJECTIONS.md) | Partial | The [bridges](../../../crates/lang-bridge/src/) define the supported target fragments and their losses. |
| [Runtime](design/LANG-RUNTIME.md) | Partial | Source contracts cover ingestion, form interning and attribution of engine output. |
| [Regex](design/LANG-REGEX.md) | Built | Exhaustive enumeration proves whole-string membership equality for [two finite alternatives](examples/regex-observations.ttl). Their first matches on `ab` differ. |
| [Conformance](design/LANG-CONFORMANCE.md) | Built | [Registered cases](tests/example-conformance.ttl) name acceptance and refusal boundaries. |
| [References](design/LANG-REFERENCES.md) | Built | [Authored mappings](mappings/equivalences.ttl) identify external correspondences and their scope. |

## Following a reading

In the [sentence example](examples/forms-and-sign-systems.ttl),
`ex:sentSurface` realizes `ex:sentCatsChaseMice`. From the composed form, follow
`lang:formSlot` in `lang:slotIndex` order to recover its constituents. To find what
it means in a given context, look up a `lang:Denotation` by `lang:denotedForm`
and `lang:denotationContext`. Follow `lang:denotationTarget` to the formula.
A type declaration on that target alone says nothing about its quantifiers.
The separate [quantified example](design/LANG-MEANING.md) supplies the structure
necessary to check those.

For a dependency tree, restrict the slots and edges to one `lang:Analysis`.
The two parses of *I saw her duck* share the surface. Counting all their slots
as one tree would mix incompatible head assignments. Use a
[reported token](#reported-token-syntax) when the supplied information is partial.

## Canonicalization and analyzer profiles

A surface declares its script, encoding, normalization and collation locale.
A `lang:CanonicalizationProfile` records these choices through `lang:profileScript`,
`lang:profileEncoding`, `lang:profileNormalization` and `lang:profileCollation`.
Their separate domains keep the profile distinct from a surface.

A `lang:AnalyzerProfile` adds ordered `lang:ProfileStage` records through
`lang:hasStage`. Record the `lang:stageKind` (segmentation, normalization,
stemming or phonetic processing), `lang:stageOrder`, `lang:stageImplementation`,
`lang:stageVersion` and `lang:stageDigest`. Change the profile version when
the implementation or frame changes. Direct comparison requires the same
profile IRI and `lang:profileVersion`. Across profiles, declare a correspondence.

`lang:analyzedUnderProfile` identifies the processing conditions of a surface
or analysis output. An interpretation act identifies who produced a reading.
Retain both when both apply. For an `lang:AnalysisOutput`,
`lang:ProfileAttributionConstraint` requires a profile with at least one stage.
The failure class is `lang:UnattributedAnalysisProfile`. The
[competency questions](tests/competency.ttl) include profile attribution.

## Literal language and direction

Use the [literal contract](design/LANG-FORMS.md#literal-language-and-direction)
for natural-language fields such as `gmeow:glossarySource` and
`gmeow:glossaryTranslation`. The [selected literal projection contract](design/LANG-PROJECTIONS.md#selected-literal-projection-contracts)
explains how a domain property can reuse the carrier.

## Reported token syntax

A `lang:TokenParseReport` records supplied syntax for one token within one
`lang:Analysis`. Use a distinct report per analysis even when the values agree.
Each report has one `lang:parseInAnalysis` and at most one value for each
of the following optional fields.

| Property | Supplied value |
| --- | --- |
| `lang:reportedDependencyLabel` | Exact dependency code as `xsd:string`, without an inferred FormRole or Universal Dependencies alignment. |
| `lang:reportedHeadText` | Complete head-word string literal, including supplied language and direction, without creating a head token or slot. |
| `lang:reportedSentenceIndex` | Reported integer sentence index in the analysis input, without an assumed origin or sentence convention. |

All three fields specialize `lang:literalValue`. Local maxima constrain the
report. They imply no global functionality. The report carries no structural
slot identity, denotation, analyzer profile or evidence of an execution.
Use `lang:FormSlot` for structural constituents and `lang:inAnalysis` for
their membership in a parse.

## Physical layouts and encoding rules

A `lang:SerializationLayout` arranges the bytes of one serialization form. The form says what is
written, and the layout says where each part is. `lang:layoutParts` lists the parts in written
order. `lang:traversalParts` lists them in reading order where the two differ.

| Question about a part | Term |
| --- | --- |
| How often does it occur? | `lang:minimumOccurs`, `lang:maximumOccurs`; no maximum means no bound |
| Where does it end? | `lang:partExtent`, with a length, a stating part or a terminator |
| Is its terminator part of its value? | `lang:extentTerminatedRetained` if so, `lang:extentTerminated` if not |
| Within what is the order of its occurrences significant? | `lang:orderScope` |
| Within what does its name or key identify an occurrence? | `lang:identityScope` |
| What does a reader do with it? | `lang:partDisposition`: read, skip or refuse |

`lang:unmatchedDisposition` gives the treatment of a member that no part describes.

A `lang:EncodingRule` covers one part and one role, such as values or levels. It separates the
encodings a reader accepts (`lang:admitsEncoding`) from those a writer produces
(`lang:emitsEncoding`). An emitted encoding is also an admitted one. `lang:whenEncoding` limits a
rule to a context, such as pages that use a dictionary. A publisher names its own encodings and
roles; this slice lists none.

The [framed record example](examples/physical-layout.ttl) reads its index before its records. The
[competency questions](tests/competency.ttl) cover part treatment, reading order and encodings by
role. The interchange slice binds a layout to a format revision and its operations.
