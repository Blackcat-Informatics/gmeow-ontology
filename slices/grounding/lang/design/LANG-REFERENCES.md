<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Sources for language grounding

Use the source that answers the question being asked. An external
specification defines a target. A [mapping](../mappings/lexical-bridges.ttl)
states how far a local term reaches that target. A [projection](LANG-PROJECTIONS.md)
selects what a consumer receives. A [conformance result](LANG-CONFORMANCE.md)
adds evidence for an identified operation on particular inputs.

The [grounding contract](../../README.md) assigns the responsibility for
those judgments. The [citation ledger](../../../../metadata/references.ttl)
records the source, intent and locator for the citations on these pages.
A citation grants no permission to redistribute a vocabulary, treebank,
lexicon, font or model. Check the exact artifact and edition before reuse.

## Lexical structure and identifiers

* The [OntoLex community report](https://www.w3.org/2016/05/ontolex/)<!-- cite:lang-references-lex -->
  separates an entry's forms and senses. Compare the local
  [sense and denotation records](LANG-MEANING.md) before interpreting a
  lexical link as reference to an entity.
* [LexInfo 3.0](https://lexinfo.net/ontology/3.0/lexinfo)<!-- cite:lang-references-lexinfohtml -->
  declares `noun` and `verb` as parts of speech. These are the objects
  of selected local mappings. The mapping does not import the complete
  feature inventory.
* [Global WordNet Formats](https://globalwordnet.github.io/schemas/)<!-- cite:lang-references-gw -->
  gives separate identifiers to entries, senses and synsets. The
  [Collaborative Interlingual Index paper](https://aclanthology.org/2016.gwc-1.9/)<!-- cite:lang-references-ili -->
  explains the motivation for coordinating independently maintained
  wordnets. An index link is useful for alignment. It cannot adjudicate
  between two readings of an occurrence.
* [Wikidata's data model](https://www.wikidata.org/wiki/Wikidata:Lexicographical_data/Documentation)<!-- cite:lang-references-lexemes -->
  distinguishes lexeme identifiers, senses and forms. Check the level
  of each [identifier correspondence](../mappings/equivalences.ttl).
  For example, the [Glottolog English entry](https://glottolog.org/resource/languoid/id/stan1293)<!-- cite:lang-references-glottolog -->
  associates a Glottocode and an ISO code. The local mapping to that
  record is a close match.

## Languages, scripts and text

[Language codes and carriers](../../../core/language/docs.md) use a
registry for identifier scope and a project agreement for private use.
For a classification dispute, consult the
[languages extension](../../../extensions/languages/docs.md).
The [language identity position](../../../../docs/POSITIONS/languages.md)
explains why these operations differ.

Unicode's [Script and Script_Extensions properties](https://www.unicode.org/reports/tr24/tr24-39.html)<!-- cite:lang-references-ling -->
describe characters and their script associations. Some characters have
several associations. Use an orthography to relate a writing convention to
a language. Use the [form guide](LANG-FORMS.md) for normalization and
offsets, [regex guide](LANG-REGEX.md) for versioned folding and
segmentation, and [GMN encoding policy](LANG-GMN.md#encoding-policy)
for scoped glyph resolution.

## Annotation and interpretation

| Question | Primary source and local reading |
|---|---|
| What constitutes a token or empty node? | [CoNLL-U](LANG-RUNTIME.md#treebank-data) distinguishes the input document from the form view. |
| Which characters are addressed? | [NIF and Web Annotation](LANG-PROJECTIONS.md#stand-off-anchors) require attention to the source representation and offset unit. |
| Which parts of an analysis survive an export? | [TEI](LANG-PROJECTIONS.md#token-and-document-structure) and [AMR](LANG-PROJECTIONS.md#meaning-annotations) have distinct local target fragments. |
| Who supports a reading? | The [interpretation model](LANG-MEANING.md#interpretation-and-ambiguity) separates the activity, result and claim. |

## Grammars and symbols

The [language overview](LANG.md) identifies the specific analogy with
Grammatical Framework. The [grammar projection](LANG-PROJECTIONS.md#grammars-and-model-notation)
states which comparison is made after parsing and serialization. Consult
the [IPA and glossing sources](LANG-GMN.md#linguistic-symbols) for the
linguistic symbol inventory. Use the [math references](../../math/design/MATHEMATICS-REFERENCES.md)
and [logic references](../../logic/design/LOGIC-REFERENCES.md) for the
semantics of operators from the other two peers.

The scope of a primer, a symbol cost or a compression measurement is
fixed by the [GMN evaluation contract](LANG-GMN.md). Evidence about one
counter gives no general result for an arbitrary model.
