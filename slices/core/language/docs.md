<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Language for documents and names

Use the [core language module](module.ttl) to identify the languages of a
document or name. The [language identity position](../../../docs/POSITIONS/languages.md)
explains why an individual can have several codes or none.
[Language grounding](../../grounding/lang/docs.md) owns sign systems, scripts,
forms and carriers. The [languages extension](../../extensions/languages/docs.md)
owns proficiency, versions and claims about classification.

## The classes

### gmeow:Language

A language is an information object and a `lang:SignSystem`. Give it a
stable IRI. Reuse a known individual when the identity agrees. For a
new language without an external code, mint the IRI and record the
available evidence. Keep endonyms and exonyms as separate appellations.

### lang:Script · lang:Orthography

Identify the script separately, then use `lang:orthographyFor` and
`lang:usesScript` on the orthography. This accommodates multiple writing
conventions for one language. See [systems and forms](../../grounding/lang/design/LANG-FORMS.md).
A script identifier alone does not tell a renderer the base direction of
a particular literal.

## The tag machinery

### gmeow:languageCode

Record a code on the language individual as a literal. A code can help
find candidates for reconciliation. To assert an external correspondence,
identify the authority, scope and evidence in a mapping. See the
[grounding contract](../../grounding/README.md) for ownership.

### lang:carrierTag

A private-use tag is meaningful by agreement under
[RFC 5646, §2.2.7](https://www.rfc-editor.org/rfc/rfc5646.txt)<!-- cite:lang-core-rfc -->.
GMEOW uses `lang:carrierTag` to identify the controlled varieties of
its authored prose. This supports a lookup from tag to variety,
orthography and script. A supplied tag on consumer data does not register
a new project carrier.

### lang:english · lang:mandarin · lang:french

The [grounding module](../../grounding/lang/module.ttl) defines the following
bindings. Use the language for the subject matter of a statement and the
carrier on the text in which it is expressed.

| Sign system | Controlled variety | Carrier tag |
|---|---|---|
| `lang:english` | `lang:gmeowEnglish` | `x-gmeow-english` |
| `lang:french` | `lang:gmeowFrench` | `x-gmeow-french` |
| `lang:mandarin` | `lang:gmeowMandarin` | `x-gmeow-mandarin` |

For example, the local notation `zh` on `lang:mandarin` cannot identify
Mandarin uniquely. The [IANA registry](https://www.iana.org/assignments/language-subtag-registry/language-subtag-registry)<!-- cite:lang-core-iana -->
lists `zh` for the Chinese macrolanguage and `cmn` for Mandarin Chinese.
Preserve the supplied tag and the intended language identity separately.

## Formal languages and transliteration

### lang:signSystemKind

Use `lang:formalLanguageKind` or `lang:programmingLanguageKind` where
appropriate. A source tree can have several languages. Its program text
remains source material even if it contains translatable comments.

### gmeow:transliterationScheme · gmeow:TransliterationScheme

An appellation can name the scheme behind its `gmeow:romanization` through
`gmeow:transliterationScheme`. To describe the operation, put the scheme on
a `lang:TransliterationMap` with `lang:transliterationScheme` and identify
the source and target orthographies. The [rendering guide](../../grounding/lang/design/LANG-TRANSLATION.md)
explains where to record the preservation judgment.

### gmeow:writtenInLanguage

The [multilingual manual](examples/multilingual-document.ttl) has two title
literals and two coequal document languages. This excerpt uses its prefixes.

```turtle
ex:japanese a gmeow:Language ;
    gmeow:languageCode "ja" .

ex:manual a gmeow:InformationObject ;
    gmeow:writtenInLanguage lang:english, ex:japanese .
```

A title's tag describes that literal. `gmeow:writtenInLanguage` relates
an information object to a language individual. Neither supplies all
the information in the other. For natural-language fields see the
[literal contract](../../grounding/lang/design/LANG-FORMS.md#literal-language-and-direction).
For comparison, [Schema.org inLanguage](https://schema.org/inLanguage)<!-- cite:lang-core-schema -->
admits both Language and Text. A text-only export cannot reconstruct the
document's language individuals without additional evidence.
