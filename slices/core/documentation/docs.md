<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Documentation as a graph

Which Markdown file supplies a page? What evidence supports a term’s description?
Use the [documentation vocabulary](./module.ttl) to answer both questions
by querying `https://blackcatinformatics.ca/gmeow/graph/documentation`.
The [manifest](./manifest.ttl) identifies the slice and its dependencies.

## From a page to its source

Each published Markdown file has a `gmeow:DocumentedDocument` record. Identify
the source by combining the IRI at `gmeow:documents` with `gmeow:docSourcePath`.
A path such as `docs.md` occurs in many slices.

- For Markdown discovered under a slice, the IRI identifies the slice and the
  path starts at its directory. The slice manifest has a separate
  `gmeow:DocumentedSlice` record even when its page includes `docs.md`.
- For shared Markdown, the IRI identifies a `gmeow:CreativeWork` at
  `https://blackcatinformatics.ca/gmeow/repo/{path}`. The path starts at the
  repository root. This includes the [grounding guide](../../grounding/README.md),
  the [positions index and essays](../../../docs/POSITIONS/README.md) and
  the [guide to the boxes](../../../docs/four-boxes.md).

| Published source | Subject of the record | `gmeow:docSourcePath` | `gmeow:docUrl` |
| --- | --- | --- | --- |
| [Mathematics](../../grounding/math/docs.md) | Mathematics slice | `docs.md` | `slices/math/` |
| [Expressions](../../grounding/math/design/MATHEMATICS-EXPRESSIONS.md) | Mathematics slice | `design/MATHEMATICS-EXPRESSIONS.md` | `slices/math/documents/design/MATHEMATICS-EXPRESSIONS/` |
| [Grounding](../../grounding/README.md) | Shared guide | `slices/grounding/README.md` | `grounding/` |
| [Standpoints](../../../docs/POSITIONS/standpoints.md) | Shared essay | `docs/POSITIONS/standpoints.md` | `positions/standpoints/` |

Source paths preserve case and use forward slashes. Use `gmeow:docUrl` for
navigation within the generated site. The first nonempty level-one Markdown
heading written with `#` supplies `gmeow:docTitle`. In its absence the generator
forms a title from the filename stem. Compare `gmeow:docRawDigest` with the
SHA-256 digest of the original file, including whitespace.

Write relative links to the authored files so GitHub and the generator can
resolve the same targets. For a shared page, join its work IRI directly to
`gmeow:citingEntity` in the citation ledger. For a slice page, first combine
the slice directory and source path to form the repository path of the citing
work. The [citation guide](../../../docs/CITATIONS.md) explains how to cite a
specific passage and supply a page’s references.

## Term pages and evidence

A `gmeow:DocumentedTerm` describes a term’s page. Follow `gmeow:documents` to
the term and `gmeow:docOwnerSlice` to its single owning slice. The ownership
link is an annotation even when its target is an ontology. Integrity constraints
require exactly one IRI as its value.

Each `gmeow:DocEvidence` records a claim with at least one `gmeow:docGroundedBy`
value. A value may be an IRI such as a competency question or a literal such as
a diagnostic code. The `gmeow:docEvidenceKind` value classifies evidence as
competency, diagnostics, fixture, loss or provenance. The
[versions slice](../versions/docs.md) owns the version and changelog terms.

Term pages and neighbourhood diagrams use named domain and range links from
the authored property signature. The reader selects `logic:domain` and
`logic:range` and uses the corresponding RDFS predicate when the canonical
predicate is absent. It lists each IRI endpoint once in sorted order and
reports a diagnostic when the two spellings give conflicting named endpoints.
Anonymous class and datatype expressions remain in the authored graph.

The [worked example](./examples/documented-term.ttl) documents
`gmeow:DocEvidence` itself. See the [grounding shape](./shapes.ttl),
[structural checks](./tests/structural.ttl) and
[competency questions](./tests/competency.ttl) for the rules behind the
[ownership query](./queries/competency/documented-term-owner.rq) and
[evidence query](./queries/competency/doc-evidence-grounded.rq).

## Literal language and direction

The natural-language fields `gmeow:docClaim`, `gmeow:conformanceRationale`, `gmeow:docSearchLabel`, `gmeow:docSearchDefinition`, `gmeow:docTitle`, `gmeow:docSearchAdvice` admit
plain text with unspecified language, language-tagged text, and RDF 1.2 directional
text. Supplied public or private-use language tags remain part of the literal.
The canonical value restrictions derive the validation view; they do not add a
closed-world requirement for an explicitly asserted subject type. A machine key,
source expression, or byte payload uses its own declared property and datatype.
See [literal policy](../../grounding/lang/design/LANG-FORMS.md#literal-language-and-direction) for the shared contract.

Conformance rationales retain every authored literal through the model cache,
RDF projection and MCP fixture records. Language tags, datatypes and base
directions remain attached to their original lexical forms. Multiple
conformance cells citing one specimen contribute all their rationales to its
documentation record. Their individual executable cells remain distinct.
Author each rationale on its named `gmeow:ExampleConformance` cell in the
slice's `tests/example-conformance.ttl`. To translate an undirected
`@x-gmeow-english` rationale, use the cell IRI and the full
`gmeow:conformanceRationale` predicate IRI separated by `|` as the catalog
context, and copy the exact English lexical form into `msgid`. The catalog
belongs to the same slice as the cell. The catalog language code and requested
locale match regardless of ASCII case.

HTML and Markdown fixture panels select the reviewed translation for the
requested language and use the original rationale when that translation is
absent or unreviewed. The documentation graph carries the authored literal
and all matching reviewed translations with their language tags. MCP fixture
records expose those values in a `rationales` array of complete literal records.
