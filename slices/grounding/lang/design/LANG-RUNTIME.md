<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Language ingestion and runtime

The [bridge interface](../../../../crates/lang-bridge/src/bridge.rs)
returns structural forms, material surfaces, a correspondence, ledger
entries and their associated losses. An ingestion diagnostic identifies
the offending construct and its failure class. Every bridge has an
admission boundary. An outbound [projection](LANG-PROJECTIONS.md)
does not imply an inverse for arbitrary target documents.

## Plain text

The [plain-text bridge](../../../../crates/lang-bridge/src/plain_text.rs)
decodes UTF-8 to one raw surface. Empty or whitespace-only text remains
valid. Invalid UTF-8 yields the `NonUtf8Surface` diagnostic. Keep the original bytes
for the surface comparison and determine normalization from the supplied
string. The bridge uses `Zyyy` for its unspecified script and `und` for
collation. These are local defaults for absent context. They do not add
a language tag to a literal.

The [prose producer](../../../../crates/pipeline/src/stages/lang_form.rs)
selects distinct `@x-gmeow-english` literals from the Turtle artifacts
in the source slice catalog. Carrier lookup supplies the script context.
The extraction domain excludes the PO catalogs handled by
[translation](LANG-TRANSLATION.md). A coverage result on this domain
says nothing about other strings or whether their meanings are known.

## Treebank data

[CoNLL-U version 2](https://universaldependencies.org/format.html)<!-- cite:lang-runtime-ud -->
defines ten columns, comment lines and blank sentence separators.
The [treebank bridge](../../../../crates/lang-bridge/src/conllu.rs) exposes
two distinct representations.

* `ConlluDoc` retains the source columns, comments and separators.
  Its byte comparison assumes admitted inputs with LF endings and a final
  blank line per sentence. Preserve column spelling and feature order.
* The [form tree](LANG-FORMS.md) selects words, lemmas, universal parts of
  speech, typed features and dependency edges. Comments, the original
  MISC field, source-specific parts of speech, enhanced dependencies,
  multiword ranges and empty nodes cannot in general be reconstructed
  from that tree alone.

For example, two documents can produce the same form while differing
in a comment. To recover either original, keep its document representation.
Generating CoNLL-U from an analysis is a separate operation with its own
[losses](LANG-PROJECTIONS.md#token-and-document-structure).

## Lexicons, grammars and model notation

The [OntoLex bridge](../../../../crates/lang-bridge/src/ontolex.rs)
attributes imported senses to the source lexicon. Retain two sources when
they disagree. With multiple senses, a bare entry-level reference that
cannot be assigned to a sense is an error. The [meaning guide](LANG-MEANING.md)
describes the corresponding local distinctions.

A [grammar import](../../../../crates/lang-bridge/src/grammar.rs)
produces a grammar object. Canonicalization sorts rules, flattens nested
sequences and alternatives, removes redundant groups and normalizes
supported repetition forms. Compare the canonical trees before and after
serialization. This checks the grammar representation. It does not
validate every document in the language that grammar describes.

A [GMN reader](LANG-GMN.md) needs the matching dictionary, glyph registry
and references. The header selects the coordinates. A well-formed record
with an unresolved token still fails. Preserve that diagnostic with the
input and distinguish a decoded assertion from a proof of its content.

## Content-addressed form interning

The [interner](../../../../crates/lang-form/src/intern.rs) stores one form
per [structural key](LANG-FORMS.md#identity-and-reuse). Keep surface identity
and source provenance separately. A repeated constituent can share
structure across sentences. Its occurrences can still have distinct
anchors and interpretations. A document-scale blob reference needs its
origin to identify the material it names.

## The external-engine handoff

The [engine registry](../../../../crates/lang-bridge/src/engine.rs)
identifies an engine by name. Record its version and check whether it
can provide provenance. A selected engine that is missing or cannot
attribute a required claim triggers a refusal.

An engine run produces an interpretation act and candidate readings.
The corpus emitter records their vantage. It does not resolve competing
readings or supply them as asserted facts to the reasoner. Promotion
requires an explicit act with its own provenance. For comparable analysis
outputs also pin the [analyzer profile](../docs.md#canonicalization-and-analyzer-profiles).

## Evidence boundaries

Consult the [grounding contract](../../README.md) for ownership and the
[conformance matrix](LANG-CONFORMANCE.md) for named failures. A surface
round trip, a canonical grammar comparison, a compositional
[formula lowering](../../../../crates/pipeline/src/stages/lang_lowering.rs)
and an attributed reading establish different observations.
For reproducibility, compare the graph and emitted documents on the same
inputs and versions. An expected result in a fixture is a specification of
the comparison. It supplies no result for a different run.
