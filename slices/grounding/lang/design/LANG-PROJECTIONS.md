<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Language projections

A correspondence states what a mapping preserves. A projection emits a
particular document or graph. The [grounding contract](../../README.md)
assigns the correspondence to the slice that understands the target.
The [projection registry](../../../../crates/lang-bridge/src/registry.rs)
associates each emission with a correspondence and a loss record.
Inspect that record before admitting the output for a particular use.

## Grounding laws and generated views

The [lexical mappings](../mappings/lexical-bridges.ttl) cover selected OntoLex,
LexInfo, Global WordNet, NIF and Web Annotation terms. The
[identifier mappings](../mappings/equivalences.ttl) relate local individuals
to external authorities. These laws belong to `graph/correspondence-laws`
in `gmeow.gts` independently of which presentation formats are requested.
A close match between classes cannot establish an exact document round trip.

For each emission, state the preserved observation, list unsupported constructs
and identify any lost information. Exactness requires checking the declared
round trip on the admitted fragment. See the
[correspondence calculus](../../logic/design/LOGIC-CORRESPONDENCE.md)
and the [conformance matrix](LANG-CONFORMANCE.md).

## Selected literal projection contracts

`lang:literalValue` carries a complete RDF literal with lexical form,
datatype, language and direction as applicable. A domain property can
specialize the carrier while keeping its owner, domain and cardinality.
See [literal language and direction](LANG-FORMS.md#literal-language-and-direction)
for the narrower rules on natural-language fields.

The [named correspondence](../mappings/literal-value-bridge.ttl)
`lang:literalValueSchemaBridge` relates this carrier to
[Schema.org value](https://schema.org/value)<!-- cite:lang-projections-schema-value -->.
Its `logic:ValidationOnly` judgment warrants no equivalence between
numeric, textual and domain-specific meanings.

1. A mapping template chooses exactly one target mode, `gmeow:tPred` or
   `gmeow:tPredFromCorrespondence`. The latter selects the actual named
   correspondence. Admission binds its canonical content identity,
   original owned mapping artifact and exact source-property premises.
   The template subject and object must be the two variables of one
   admitted mandatory source atom.
2. [Template selection](../../../../crates/logic-compile/src/projections/selected_templates.rs)
   rejects an unresolved alias, conflicting modes, malformed witness or
   missing source specialization before lowering or classifying residue.
   A domain mapping cannot confer grounding authority by redeclaration.
3. The native correspondence graph retains each binding's realized source
   body and its selected dependencies. The typed `<profile>.projection.json`
   product derives its forward CONSTRUCT and required SELECT checks from
   that body. Transport reconstruction checks the independent binding
   premises, so editing the product and its check list together cannot
   remove an obligation. Content, catalog, binding and program identities
   bind the actual content and original sources. Use `.rq` files for
   inspection. They cannot replace the typed program.
4. All selected profiles preflight their matched subject and value rows on
   the same immutable input before any CONSTRUCT runs. An unbound,
   nonliteral or malformed value requires refusal of the operation.
   Valid values retain every RDF literal component. Installed consumers
   require the structural graph and exact bounded members of authenticated
   cell and query archives. A missing or duplicate required member fails.

[Authored execution cases](../../../../crates/pipeline/src/projection_execution/tests.rs)
describe the boundaries on controlled inputs. Generated-bundle, installed
consumer and repository-wide ratchet acceptance each require their own
authenticated inputs and results.

## Lexicons and sense inventories

The [OntoLex exporter](../../../../crates/lang-bridge/src/ontolex.rs)
projects a lexeme to a lexical entry, a word form to a form and a sense
to a lexical sense. Follow the distinctions in the
[OntoLex community report](https://www.w3.org/2016/05/ontolex/)<!-- cite:lang-projections-lex -->.

| Relationship | Property on an entry | Property on a sense |
|---|---|---|
| Link to a lexical concept | `ontolex:evokes` | `ontolex:isLexicalizedSenseOf` |
| Reference to an entity | `ontolex:denotes` | `ontolex:reference` |

The emitted view omits support for competing readings and the structure of
interpretation acts. A formula-valued denotation falls outside the exported
entity and class references. On import, an ambiguous entry-level reference
cannot choose a sense. See the [runtime contract](LANG-RUNTIME.md).

[Global WordNet Formats](https://globalwordnet.github.io/schemas/)<!-- cite:lang-projections-gw -->
distinguishes synset membership and a link to an interlingual index.
[Wikidata's lexicographical model](https://www.wikidata.org/wiki/Wikidata:Lexicographical_data/Documentation)<!-- cite:lang-projections-lexemes -->
distinguishes lexemes, senses and forms. Align the appropriate local
object. A lexical alignment supplies neither the referent of an occurrence
nor a logical subsumption axiom.

## Token and document structure

[CoNLL-U version 2](https://universaldependencies.org/format.html)<!-- cite:lang-projections-ud -->
defines ten tab-separated fields and distinct identifiers for words,
multiword ranges and empty nodes. The [forward projection](../../../../crates/lang-bridge/src/conllu.rs)
works per analysis. In the [ambiguous sentence](../examples/forms-and-sign-systems.ttl),
the noun and verb readings of *duck* have different dependencies.
Keep both. A missing part of speech remains unspecified. Importing an
existing document has a separate byte recovery contract.

The [TEI exporter](../../../../crates/lang-bridge/src/tei.rs) selects an
ordered word and analysis view. Its omissions include alternative readings,
denotations, support and preservation judgments. These are limits of this
export. [TEI P5, chapter 18](https://tei-c.org/release/doc/tei-p5-doc/en/html/AI.html)<!-- cite:lang-projections-tei -->
describes other ways to associate interpretations and linguistic analyses
with text.

## Meaning annotations

The [SemAF and AMR exporter](../../../../crates/lang-bridge/src/semaf.rs)
selects a coarse graph for a formula denotation and can label a communicative
act by force. The [AMR paper](https://aclanthology.org/W13-2322/)<!-- cite:lang-projections-amr -->
describes rooted, labeled graphs for sentence meaning. The local output
carries a bounded reading of the selected formula. It supplies no general
recovery of quantifier scope or guarantee of conformance to every SemAF
part. Other denotation kinds receive an unsupported judgment.

## Stand-off anchors

[NIF Core](https://raw.githubusercontent.com/NLP2RDF/ontologies/master/nif-core/nif-core.ttl)<!-- cite:lang-projections-nifsrc -->
relates a span to its context and boundary indices.
[Web Annotation, §4.2.5](https://www.w3.org/TR/annotation-model/)<!-- cite:lang-projections-oa -->
uses Unicode code points, with the start included and the end excluded.
Keep a reference to the exact source and normalization. Editing or
normalizing the text can move the selected span.

The [selector exporter](../../../../crates/lang-bridge/src/nif.rs)
copies numeric endpoints and adds `x-offset-space` to its Web Annotation
output. This field does not convert offsets. For standards-based position
selection, supply code-point offsets against the correct representation.
For example, a UTF-8 byte end of 2 just after *é* in *éx* would select both
characters if read as a code-point end. A byte or grapheme index needs a
separate conversion justified by the source text.

## Language tags

The [tag projection](../../../../crates/lang-bridge/src/bcp47.rs)
uses the parent system's notation, a script derived from the orthography
and a region or variant classified by the shape of the variety's notation.
It omits a script matching the parent's default. In the form example the
result is `fr-CA`. This procedure covers a restricted pattern. It cannot
validate every combination against the registry or uniquely identify a
variety. For syntax, validity and selection see
[RFC 5646](https://www.rfc-editor.org/rfc/rfc5646.txt)<!-- cite:lang-projections-rfc -->.

## Grammars and model notation

The [grammar bridge](../../../../crates/lang-bridge/src/grammar.rs)
handles selected EBNF and ABNF constructs. Compare the EBNF notation in
[XML, §6](https://www.w3.org/TR/xml/)<!-- cite:lang-projections-ebnf -->
with the rules and operators of [RFC 5234](https://www.rfc-editor.org/rfc/rfc5234.txt)<!-- cite:lang-projections-abnf -->.
The local round trip compares canonical grammar trees. It proves no
equivalence between arbitrary grammar languages.

The [GMN projection](LANG-GMN.md#generated-projections) publishes
versioned model-notation artifacts. The [translation guide](LANG-TRANSLATION.md)
describes catalog-based page renderings and controlled verbalizations.
