<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Rendering, transliteration, translation and paraphrase

A manual can have several titles, appear in several translations and use a
romanized place name in its index. These operations preserve different
things. Ask which content is presented, which form carries it and what
evidence relates that form to the original.

| Operation | Source and result | Where to state preservation |
|---|---|---|
| Rendering | Content and a form presenting it | `lang:renderingPreservation` |
| Transliteration | Surfaces in two orthographies under a named map | The rendering that applies the map |
| Translation | Source and target units across sign systems | The unit's `logic:Correspondence` |
| Paraphrase | Two forms within a sign system, with an explicit sameness claim | `lang:paraphrasePreservation` |

The [grounding contract](../../README.md) and [correspondence calculus](../../logic/design/LOGIC-CORRESPONDENCE.md)
define the shared vocabulary. An exact judgment needs an observation and
a domain. Record losses such as register, ambiguity or information absent
from the target. A quality score requires a scale, method and an attributable
observation about a particular unit.

## Rendering

On a `lang:Rendering` name the `lang:renderedContent`, `lang:renderingForm`,
`lang:renderingKind`, `lang:renderingConvention` and preservation judgment.
A convention specifies how the content is presented. The content keeps its
own identity. For example, two presentations of a
[mathematical expression](../../math/design/MATHEMATICS-EXPRESSIONS.md)
can differ in typeface and still present the same argument order. An
exchange of operands requires a new check.

## Transliteration

In the [multilingual manual](../../../core/language/examples/multilingual-document.ttl),
`ex:mapHepburn` binds a scheme to two orthographies of the same language.
The rendering relates `とうきょう` to `Tōkyō` and records
`logic:SoundUnderApproximation`. That judgment concerns this rendering.
A scheme name alone warrants no reconstruction of an arbitrary source spelling.
Both surfaces in this example are raw. Their pairing supplies no morphological
analysis. See [form identity](LANG-FORMS.md#identity-and-reuse).

## Translation

A `lang:TranslationUnit` names its `lang:translationSource`,
`lang:translationTarget`, `lang:translationMethod` and one
`lang:translationCorrespondence`. For a pairing between units,
`lang:translationOf` runs from target unit to source unit.
Describe a document-level `lang:Translation` through `lang:rollsUpFrom`.
Derive its judgment from the units, retaining gaps and residue.
Do not infer a translator, a reverse mapping or shared denotation
from the mere presence of paired strings.

Record a human, machine or compositional method when supported by the
evidence. An engine run needs its own [attribution](LANG-RUNTIME.md).
A catalog import provides a different kind of evidence.

## Catalog ownership and documentation output

The [translation producer](../../../../crates/pipeline/src/stages/lang_translation.rs)
uses the original source and target material. It measures normalization on
the supplied text and retains the original sequence. The translation and
glossary reuse the same surface identities.

| Catalog input | Method | What can be published |
|---|---|---|
| Present, non-fuzzy translation | `lang:methodCatalog` | Target text with `logic:ValidationOnly`. The pairing supplies no proof of semantic fidelity. |
| Empty translation | `lang:methodUntranslated` | A gap with unsupported preservation. The page displays the English source. |
| Fuzzy translation | `lang:methodUntranslated` | A gap marked by `lang:catalogFuzzy`. The page withholds the proposed translation and displays the source. |

Identify a slice catalog by its manifest owner. The mapping DSL has its
own registered ontology and two required sources,
[the vocabulary](../../../../dsl/mappings/vocabulary.ttl) and
[catalog families](../../../../dsl/mappings/catalog-families.ttl).
Retain the owner's identity and original catalog bytes. A partially
present registered owner is an error. A directory alone grants no
catalog authority.

The catalog inventory serves PO decoding, lint, import and export,
carrier translations, glossary derivation and reviewed coverage.
Operations can reuse a supplied `SliceCatalog`. PO-only operations need
owner metadata and registered DSL sources.

The [glossary producer](../../../../crates/pipeline/src/stages/lang_glossary.rs)
groups admitted pairs by ontology owner and language. `gmeow:glossarySlice`
names the actual owner, including the DSL ontology. Each entry links the
term and predicate to the source, translation, sense, lexical concept and
translation unit. A `lang:DeclaredTerminologyHomograph` identifies a genuine
sense distinction. Investigate divergent renderings of one concept through
`lang:GlossaryTermInconsistency`.

The [documentation rendering stage](../../../../crates/pipeline/src/stages/lang_docs_rendering.rs)
records the selected term pages. Selection uses the documentation model's
module terms, its named PathShape example exception and retained ownership.
Catalog-only units can appear in a glossary without generating a page.
A missing required catalog or page inventory is an error. A catalog's size
cannot establish complete translation of a documentation tree.

## Paraphrase

A `lang:Paraphrase` pairs `lang:paraphraseOf` with `lang:paraphraseForm`.
Set `lang:paraphraseSamenessKind` to the intended agreement, such as
`lang:sameDenotation`, `lang:sameSense` or `lang:sameForceAndContent`.
Two descriptions can identify one person while evoking different senses.
A question and an assertion about a closed door differ in force. Keep
those distinctions when evaluating [readings](LANG-MEANING.md).

## Model notation

A [GMN verbalization](LANG-GMN.md#generated-projections) pairs a model
expression with controlled language. A migration between dialect versions
must identify its source and target. A summary of prior claims is a new
claim with its own support. Each of these cases needs an explicit account
of what survives the crossing.
