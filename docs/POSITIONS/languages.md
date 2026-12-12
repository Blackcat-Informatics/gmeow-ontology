<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Who gets to call it a language?

Imagine a community publishing a dictionary for the first time. Its members
have a name for the language, two ways of writing it and recordings of older
usage. They have no registry code. What should the catalog put in its
language field?

**A community can describe its language without waiting for a registry.**
GMEOW gives the language an identifier and attaches codes as independently
sourced alignments. If a registry later assigns a code, the dictionary,
recordings and names keep their existing links.

## What a tag does well

Tags are useful for exchanging text and choosing a rendering.
[RFC 5646 §§ 2.2.7 and 4.6](https://www.rfc-editor.org/rfc/rfc5646#section-2.2.7)<!-- cite:position-languages -->
allows a tag composed entirely of private-use subtags. It also explains why
private meanings depend on agreement among participants. Two archives can
legitimately use the same private tag for different things.

A durable identifier lets the archives ask a separate question. Are they
describing the same language, a related variety, or different versions?
That judgment requires evidence. Neither matching tags nor differing tags
settle it on their own.

## One language, several ways to write it

In the [multilingual manual](../../slices/core/language/examples/multilingual-document.ttl),
the document has two languages. Its Japanese material can be represented in
kana and Latin script. A change of script changes the rendering. A reader
can follow the transliteration and inspect its loss judgment without
counting an additional language.

The same modelling choice lets signed, constructed and machine-created
languages enter a catalog. Record their provenance and the basis for an
identification. Registration confers no higher status on one of them.

## The cost of independence

Two communities may mint identifiers for overlapping varieties. Reconciling
them takes work, and some exchange formats can carry only a tag. Keep the
original identity and state what the export preserves. GMEOW's internal
authoring tags are a private agreement. They carry no authority over the
languages they help render.

See [language identity](../../slices/core/language/docs.md),
[language varieties and lineage](../../slices/extensions/languages/docs.md),
[forms and scripts](../../slices/grounding/lang/design/LANG-FORMS.md) and
[Principle 9](../../CONSTITUTION.md). [All positions](README.md).
