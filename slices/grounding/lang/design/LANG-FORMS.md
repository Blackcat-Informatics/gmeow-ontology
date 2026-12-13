<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Sign systems and the form tree

A library holds a scan, a transcription and a parse of a sentence. A
correction to the transcription may change a byte offset while the parse
remains valid. To decide what can be reused, distinguish the system of signs,
the material surface, the structural form and the evidence connecting them.
The [language overview](LANG.md) places this distinction in the
[grounding contract](../../README.md).

## The sign system

A `lang:SignSystem` has its own IRI. Classify it by `lang:signSystemKind`
and `lang:modality`. These answer different questions. A formal notation
and a natural language can both be written. A signed language can have a
written transcription. The [language position](../../../../docs/POSITIONS/languages.md)
explains why registry coverage has no bearing on admission.

A `lang:Script` identifies a repertoire of graphemes. A `lang:Orthography`
relates a system through `lang:orthographyFor` to a script through
`lang:usesScript`. A `lang:LanguageVariety` relates to a parent system through
`lang:varietyOf`. Keep the variety, its writing conventions and its projected
tag distinct. See the [core language guide](../../../core/language/docs.md)
for the corresponding document fields and the [extension guide](../../../extensions/languages/docs.md)
for attributed classifications.

## Literal language and direction

Use a literal for supplied text. [RDF 1.2 Concepts, §3.4](https://www.w3.org/TR/2026/CRD-rdf12-concepts-20261116/)<!-- cite:lang-forms-rdf -->
specifies the components of language-tagged and directional language-tagged
strings. In GMEOW, the following values say different things.

| Value | Datatype | Information preserved |
|---|---|---|
| `"text"` | `xsd:string` | Language unspecified. Do not infer it from the characters or default it to English. |
| `"text"@en` | `rdf:langString` | Supplied public language tag. |
| `"text"@x-gmeow-english` | `rdf:langString` | The project's private-use carrier for authored English. |
| `"نص"@ar--rtl` | `rdf:dirLangString` | Supplied language and right-to-left base direction. |

A private-use tag depends on a shared agreement under
[RFC 5646, §2.2.7 and 4.6](https://www.rfc-editor.org/rfc/rfc5646.txt)<!-- cite:lang-forms-rfc -->.
GMEOW retains its carrier tags in canonical prose. Keep consumer-supplied
public tags and directions on their original values. Language restrictions
on a vector family still apply. An unspecified language grants no permission
to choose one for embedding.

For a word property with a declared domain, use `rdfs:Literal` as its range
and constrain values with a class-scoped `logic:allValuesFrom` over the
three datatypes above. Preserve domain inference. Validation of wording
does not require an explicit subject type in addition to that inference.
Where a field has no declared domain, use the same explicit datatype
union as its range and give validation an explicit closed reading.
Follow the [logic validation contract](../../logic/design/LOGIC-VALIDATION.md).

A key, path, identifier, source expression or byte payload uses its own
property and datatype. Do not make code translatable merely because it
is carried in a string. The [selected literal projection contract](LANG-PROJECTIONS.md#selected-literal-projection-contracts)
covers the broader carrier that preserves any admitted RDF literal.

## The form tree

Each `lang:Form` names one `lang:inSignSystem`. A mixed-language sentence can
name the matrix system on the composition and another system on an embedded
constituent. A grammar or rule can license a form without owning it.

| Level | What to record |
|---|---|
| Surface | `lang:SurfaceForm` carries text or other declared material and an analysis level. Record `lang:UnanalyzedProse` when only raw prose is available. |
| Signs | A `lang:Grapheme` belongs to a script's repertoire. A `lang:Phone` records a speech sound. |
| Morphology | Distinguish a `lang:Morpheme` from a `lang:Morph` realizing it through `lang:allomorphOf`. Use typed `lang:MorphFeature` keys and values. |
| Lexicon | A `lang:WordForm` can be an inflection of a `lang:Lexeme`. Attach [senses](LANG-MEANING.md) separately. |
| Tokenization | One `lang:OrthographicWord` can span multiple `lang:SyntacticWord` individuals, as *du* spans *de* and *le* in the example. |
| Composition | A `lang:ComposedForm` has indexed `lang:FormSlot` constituents. A `lang:CovertForm` can occupy a structural position without a surface realization. |

Declare the level reached, from raw through segmentation, tokenization,
morphological analysis and parsing. A `lang:SurfaceAnchor` names the source,
offset space and endpoints. Preserve the script, encoding, normalization
and collation locale of the surface. For example, NFC can carry *é* as
U+00E9 while NFD carries U+0065 U+0301. These are canonically equivalent
under [Unicode normalization, §1.2](https://www.unicode.org/reports/tr15/tr15-57.html)<!-- cite:lang-forms-uax15 -->.
They occupy different numbers of code points. Recomputing offsets on a
normalized copy without mapping them back can select the wrong text.

## A worked example

In [the form example](../examples/forms-and-sign-systems.ttl) the surface
is the subject of `lang:realizes`. This excerpt uses the example's prefixes.

```turtle
ex:sentSurface lang:realizes ex:sentCatsChaseMice .
ex:sentCatsChaseMice lang:formHead ex:wfChase ;
    lang:formSlot ex:slotS0, ex:slotS1, ex:slotS2 .
ex:slotS0 lang:slotIndex 0 ;
    lang:slotForm ex:wfCats ;
    lang:slotRole lang:subjectRole ;
    lang:dependsOn ex:slotS1 .
ex:wfCats lang:inflectionOf ex:lexCat ;
    lang:morphFeature ex:featPlur .
ex:featPlur lang:featureKey lang:featNumber ;
    lang:featureValue lang:valPlur .
```

The plural feature can project to `Number=Plur` in
[Universal Dependencies](https://universaldependencies.org/u/feat/Number.html)<!-- cite:lang-forms-udfeat -->.
Slot indices are unique within the composition and contiguous from zero in
canonical order. Dependency edges are acyclic and stay in their analysis.
The example also gives *I saw her duck* two analyses. Filter by
`lang:inAnalysis` before following the head edges. For partial reports
without slots, see [reported token syntax](../docs.md#reported-token-syntax).

## Identity and reuse

The [form key](../../../../crates/lang-form/src/key.rs) tags each structural
kind and includes the sign system. Features and their values are sorted.
Slot keys include the index, role, dependency relation, head index and
constituent key. Orthographic spans retain their sequence. Length prefixes
separate adjacent values, and absence differs from a present empty value.
A fixed-width identifier is derived from that structural key. Material
properties of a realization have their own identity.

See [runtime interning](LANG-RUNTIME.md), [canonicalization profiles](../docs.md#canonicalization-and-analyzer-profiles)
and the [conformance matrix](LANG-CONFORMANCE.md) for reuse and failure
conditions.
