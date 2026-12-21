<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Languages, varieties and proficiency

A school describes a variety as a dialect. A community publishes teaching
materials under its own language name. A student reads those materials more
fluently than they speak. These are three different kinds of information.
Preserve the variety, the classifications and the student's assessments
independently.

Start with the [language identity position](../../../docs/POSITIONS/languages.md)
and the [core language guide](../../core/language/docs.md).
The [grounding contract](../../grounding/README.md) assigns sign systems and
their external representations to [language grounding](../../grounding/lang/docs.md).
The [extension module](module.ttl) describes languages in use.

## Recording disagreement

Use `gmeow:accordingTo` to identify whose classification is recorded.
In this fictional example, the two annotations assert two classifications
and give each its own standpoint. See
[RDF 1.2 Turtle, §2.11.1](https://www.w3.org/TR/2026/WD-rdf12-turtle-20261111/)<!-- cite:lang-ext-turtle -->
for how an annotation also asserts the underlying triple.

```turtle
@prefix ex: <https://example.org/languages/> .
@prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .

ex:school a gmeow:Standpoint .
ex:community a gmeow:Standpoint .
ex:harbour a gmeow:LanguageVariety ;
    gmeow:varietyKind gmeow:kindDialect
        {| gmeow:accordingTo ex:school |} ;
    gmeow:varietyKind gmeow:kindLanguage
        {| gmeow:accordingTo ex:community |} .
```

To retrieve the standpoint with the classification, match the reifier.
The [SPARQL 1.2 query draft, §4.3](https://www.w3.org/TR/2026/WD-sparql12-query-20261211/)<!-- cite:lang-ext-sparql -->
describes this pattern.

```sparql
PREFIX gmeow: <https://blackcatinformatics.ca/gmeow/>
PREFIX rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#>
SELECT ?variety ?kind ?standpoint WHERE {
  ?claim rdf:reifies <<( ?variety gmeow:varietyKind ?kind )>> ;
         gmeow:accordingTo ?standpoint .
}
```

A query over `gmeow:varietyKind` alone returns both kinds with no explanation
of their scope. To mention a claim without asserting its content, use a
triple term as the object of `rdf:reifies` without the corresponding base
assertion. The [standpoint slice](../../core/standpoint/docs.md) covers
attribution, validity intervals and withdrawal.

## Terms

### gmeow:LanguageVersion · gmeow:LanguageVariety · gmeow:versionLabel

A `gmeow:LanguageVersion` is a language in its own right. Give an identifiable
revision its own IRI. Name the lineage with `gmeow:versionOf` and the
predecessor with `gmeow:supersedes`. Use `gmeow:wasDerivedFrom` for source
material. A `gmeow:versionLabel` preserves a designation as supplied.
Do not sort the revisions by parsing the designation.

A `gmeow:LanguageVariety` can carry names, scripts, versions and multiple
classifications. Keep it distinct from `lang:LanguageVariety`, the grounding
class for a variety of a **sign system**. A project carrier can belong to
that grounding class without a claim about its social classification.

### gmeow:languageOrigin · gmeow:LanguageOrigin · gmeow:languageModality · gmeow:LanguageModality · gmeow:languageStatus · gmeow:LanguageStatus · gmeow:designGoal

Record origin, modality and status independently. A constructed language may
have written and signed modalities. Its design goal describes an aim.
An assessment of its current use needs evidence of use.

### gmeow:varietyKind · gmeow:LanguageVarietyKind · gmeow:varietyOf

Classify a variety through `gmeow:varietyKind`. Identify a proposed parent
language through `gmeow:varietyOf`. Scope disputed parentage just as
carefully as disputed classifications. A dialect claim supplies no unique
parent and no ranking of communities.

### lang:Orthography · lang:orthographyFor · lang:usesScript

Use an orthography per language and script binding. Multiple orthographies
can participate in the same text. Keep each binding available when
[transliterating a surface](../../grounding/lang/design/LANG-TRANSLATION.md).

### lang:Script · skos:notation

Where a code exists, carry it on the script as `skos:notation`. For example,
the [ISO 15924 code list](https://unicode.org/iso15924/iso15924-codes.html)<!-- cite:lang-ext-iso -->
distinguishes `Hani` (Han), `Hira` (Hiragana), `Kana` (Katakana) and
`Latn` (Latin). These codes alone say nothing about the role of each
script in a passage.

### gmeow:LanguageProficiency · gmeow:proficiencyAgent · gmeow:proficiencyLanguage · gmeow:proficiencyModality · gmeow:proficiencyLevel · gmeow:proficiencyScale · gmeow:proficiencyInterval · gmeow:levelScale

In the [proficiency example](examples/proficiency.ttl), the same person
has separate French reading and speaking assessments. One reports B2 and
the other A2 on the example's declared scale. Preserve both records. A
single score would lose the distinction between skills. Include the
interval when supplied and relate a level to its scale through
`gmeow:levelScale`. Comparing scores from different scales requires a
separate justification.

### gmeow:knowsLanguage · gmeow:nativeLanguage

Use these relations when the available information is simply knowledge of
a language or a native-language claim. Neither implies a score on any scale.

### gmeow:LanguageState · gmeow:stateLanguage · gmeow:stateStatusValue · gmeow:stateAuthority · gmeow:stateInterval

A state is an observation about a language over an interval. Record the
status and authority with the language and interval. A second assessment
can disagree about the same interval without creating a new version.
`gmeow:stateLanguage` specializes `gmeow:observedFeature` and
`gmeow:stateAuthority` specializes `gmeow:vantage`.

### gmeow:LanguageChangeEvent · gmeow:changeType · gmeow:LanguageChangeType · gmeow:affectedLanguage

Represent a change such as a spelling reform as an activity. Name the type
and each affected language. A merger can affect several languages. An
assessment of the result belongs on a state.

### gmeow:LanguageCreation

Record the activity that produces a language. Link the language to that
activity with `gmeow:wasGeneratedBy` and attribute its creation through
`gmeow:wasAttributedTo` where the evidence supports this.

## Transformation interfaces

The [callable signatures](mappings/callable-signatures.ttl) describe
romanization, transliteration, phonetic transcription and translation.
For example, `gmeow:fnTranslate` takes source text and a target language.
A generated FnO description states an interface. A particular translation
requires its own result, method and evidence. The [projection guide](../../grounding/lang/design/LANG-PROJECTIONS.md)
explains the difference between an authored correspondence and an export.
