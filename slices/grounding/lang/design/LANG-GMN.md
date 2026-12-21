<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Model Notation

GMN gives a model a compact way to express a graph. A reader needs the
matching dictionary and glyph table as well as the text. The useful question
is what can be recovered given those inputs. A shorter record can preserve
the same graph. A shorter summary usually says something different.

The [grounding contract](../../README.md) assigns the notation to language.
The [logic slice](../../logic/docs.md) owns the meaning of the logical
operators it expresses. The [math slice](../../math/docs.md) owns the
mathematical objects and quantities used in the notation and its evaluation.

## The dialect ladder

| Level | Identity | Preservation obligation |
|---|---|---|
| GMN-0 | `gmeow:gmnNormalForm` | Full-IRI RDF model used for canonical comparison. |
| GMN-1 | `gmeow:gmnModelNotation` | Reconstruct the admitted GMN-0 model with the pinned codebook. |
| GMN-2 | `gmeow:gmnCompacted` | Keep the sources and identify the new summary claim and its losses. |

A dialect specifies the content and what an inverse must recover. A codec
defines a way to represent it. An exact judgment on admitted GMN-1 records
says nothing about terms outside the dictionary, graphs outside the domain
or information deliberately omitted from a GMN-2 compaction.

### Per-claim inversion

The [codec](../../../../crates/lang-bridge/src/gmn1_codec.rs) compares models
through RDF 1.2 canonicalization. The [witness implementation](../../../../crates/lang-bridge/src/gmn1_witness.rs)
distinguishes three checks.

1. Write and read the whole model. Partition both canonical results by
   subject and compare the matching groups. A *claim* for this comparison
   is one canonical subject group. There is no presumption that it coincides
   with one sentence or one authored record.
2. Re-encode the decoded canonical writer output and compare bytes. This
   idempotence requirement concerns the writer's chosen representation.
   A differently formatted input or a tabular batch need not survive
   reformatting byte for byte.
3. Check a claim in isolation only when it has no blank nodes or shares
   none with other claims. The standalone report distinguishes those cases
   from skipped groups. A blank node shared across groups needs the whole
   graph for comparison.

## The rate–fidelity contract

The current codebook binds the script, reference inventory, aliases and
scoped operators to versions. `gmeow:gmnDeclaredRate` states an expected
cost. A measurement must name its input, dictionary and counting method.
The preservation judgment belongs to the correspondence between levels.
A favorable measurement cannot discharge the inverse obligation.

The [metrics implementation](../../../../crates/lang-bridge/src/gmn_metrics.rs)
compares `ceil(GMN ASCII bytes / 4) + GMN non-ASCII bytes` against
`ceil(Turtle characters / 4)`. The first quantity must be strictly smaller
for this comparison to succeed. The two expressions define a local model
of byte fallback. They provide no general bound for a tokenizer's vocabulary,
merge rules or behavior on an unseen corpus. Comparisons for a deployed
model need measurements using its actual tokenizer.

## The sigil table

A record-initial sigil identifies the role. The ten ordinary roles are
`gmeow:GmnSigilRole` individuals with a `gmeow:gmnSigilGlyph`.
The grammar also admits [repair records](#in-band-repair).

| Sigil | Role individual | Record carries |
|---|---|---|
| `@c` | `gmeow:gmnSigilClaim` | an asserted claim |
| `@e` | `gmeow:gmnSigilEvidence` | evidence for or against a claim |
| `@s` | `gmeow:gmnSigilStandpoint` | a standpoint scoping claims to a vantage |
| `@p` | `gmeow:gmnSigilProcess` | an activity or process description |
| `@π` | `gmeow:gmnSigilProof` | a proof or derivation |
| `@d` | `gmeow:gmnSigilDefeater` | a defeater of another record's claim |
| `@m` | `gmeow:gmnSigilModal` | a modal qualification |
| `@μ` | `gmeow:gmnSigilMath` | mathematical content |
| `@λ` | `gmeow:gmnSigilLangAst` | a `lang:` form-AST fragment |
| `@ℒ` | `gmeow:gmnSigilLogic` | `logic:` content — a formula, a rule, a type |

At the beginning of a record `@μ` selects the mathematical role.
Inside a record, the reading of a symbol such as μ depends on its binding
in that scope. Applying the same principle to π and λ allows a proof or
form record to refer to symbols without opening another record.

## Record form, tabular form, and canonical order

The [grammar template](../grammars/gmn.ebnf) defines the syntax. The
in-band header pins the schema major, alias dictionary and glyph-table
version before any record. Read the examples under these coordinates.

```text
@gmn{v: 1, aliases: dict-v3, glyphs: 2}
```

Record fields appear in the order `s p o v q st ev m ek` for the ordinary
claim form. They specify subject, predicate, object, literal value,
confidence, standpoint, evidence, modality and method. Omit absent keys.

```text
@gmn{v: 1, aliases: dict-v3, glyphs: 2}
@c{s: gate1, p: hasState, o: doorGate1, v: open, q: 0.95, st: sensorCrew, ev: e12}
```

### Qualifier slots

| Key | Content | Boundaries |
|---|---|---|
| `m` | A `gmeow:ModalForce` via `gmeow:claimModalForce` | A single modal value, distinct from the `@m` record for structured content. It carries no deontic judgment. |
| `ek` | A `gmeow:ObservationMethod` via `gmeow:observationMethod` | How evidence was produced. `st` identifies a standpoint and `ev` identifies evidence. |
| `bd` | A `logic:OccurrentBoundary` via `logic:occurrentBoundary` | On `@p`, identifies an open or closed boundary. It supplies no internal process phase. |
| `it` | A `gmeow:EventSeries` via `gmeow:occurrenceOfSeries` | On `@p`, references the series. Omission supplies no assertion of series membership. |

The following pair includes a possible claim with an instrumental method
and an open process with a series reference.

```text
@gmn{v: 1, aliases: dict-v3, glyphs: 2}
@c{s: gate1, p: hasState, o: doorGate1, v: open, q: 0.95, st: sensorCrew, ev: e12, m: poss, ek: inst}
@p{s: gate1, p: cycling, o: doorGate1, st: sensorCrew, bd: open, it: cycleSeries1}
```

Use a named key when the canonical distinction already exists. A compact
marker needs evidence of measured cost reduction against the full term
under the chosen counter, or a named ambiguity it removes with examples
that distinguish the accepted and refused cases.

### Tabular batches

A `@claims` batch declares the columns once. Each row supplies one value
per declared column in that order.

```text
@gmn{v: 1, aliases: dict-v3, glyphs: 2}
@claims[s p o q]
gate1 locatedIn yardNorth 0.95
gate2 locatedIn yardSouth 0.88
```

For a morphosyntactic table under the `@λ` role, use
`ID FORM LEMMA UPOS XPOS FEATS HEAD DEPREL DEPS MISC` in the order
specified by [CoNLL-U version 2](https://universaldependencies.org/format.html)<!-- cite:lang-gmn-ud -->.
The [CoNLL-U bridge](../../../../crates/lang-bridge/src/conllu.rs) owns
the token representation.

A value can be a reference token, a number, a list or a triple term. Free
text travels by reference. Preserve the reference table with the document.
An identifier standing in for a full IRI or literal cannot recover it on
its own. Bind aliases through the pinned dictionary and refuse unresolved
tokens. Numeric fractions have two digits. Scientific
notation is outside the grammar. The writer chooses a deterministic order
and spelling. Validate input even when it came from a constrained decoder.

### Refusal examples

These labeled blocks identify specific reader failures. The grammar
decodability and graph domain refusals need different inputs.

INVALID — `lang:GmnNonCanonicalOrder` (wrong key order: the confidence precedes the subject):

```text
@gmn{v: 1, aliases: dict-v3, glyphs: 2}
@c{q: 0.95, s: gate1, p: hasState, o: doorGate1}
```

INVALID — `lang:GmnMalformedNumber` (scientific notation; a three-fractional-digit confidence):

```text
@gmn{v: 1, aliases: dict-v3, glyphs: 2}
@c{s: gate1, p: hasState, o: doorGate1, q: 9.5e-1}
@c{s: gate2, p: hasState, o: doorGate2, q: 0.951}
```

INVALID — `lang:GmnUndeclaredDialectVersion` (no `@gmn` header before the first record):

```text
@c{s: gate1, p: hasState, o: doorGate1, q: 0.95}
```

INVALID — `lang:GmnUncoveredTerm` (grammar-valid tokens that the pinned dictionary `dict-v3`
does not mint and no named-key ruling covers — undecodable, never guessable):

```text
@gmn{v: 1, aliases: dict-v3, glyphs: 2}
@c{s: zx9, p: quuxes, o: gate1, q: 0.50}
```

## In-band repair

A rejection can be communicated using `@err`. Use `@patch` to restate fields
of an identified record and `@retract` to withdraw it. Each is a new
record about a prior record.

```text
@gmn{v: 1, aliases: dict-v3, glyphs: 2}
@err{id: c42, class: GmnMalformedNumber}
@patch{id: c42, q: 0.95}
@retract{id: c17}
```

`gmeow:GmnErr`, `gmeow:GmnPatch` and `gmeow:GmnRetract` use
`gmeow:gmnRepairId` to identify the target. An error carries a
`gmeow:gmnRepairClass`. A patch also carries the restated payload.
Preserve the original alongside its corrections and their standpoints.
The [frozen vectors](../tests/gmn1-vectors/vector-manifest.ttl) supply
complete writer outputs for byte comparison.

## RDF 1.2 triple terms and the default-graph domain

A triple term in object position uses `( s p o )` in GMN. Compare the
[triple term input](../tests/gmn1-vectors/triple-term-object.in.ttl) and
[writer output](../tests/gmn1-vectors/triple-term-object.gmn).
Reifiers remain separate from the triple term. Under
[RDF 1.2 Concepts, §3.6](https://www.w3.org/TR/2026/CRD-rdf12-concepts-20261116/)<!-- cite:lang-gmn-rdf -->
mentioning a triple term does not assert the triple. A codec must preserve
that difference and retain the literal components.

The writer's admitted domain is the default graph. A named graph requires
`lang:GmnGraphOutOfDomain`. Never flatten its contents to obtain an
encodable input. An unrepresentable term raises `lang:GmnUncoveredTerm`.
Preserve source spelling. A noncanonical lexical form that the writer
cannot admit requires refusal, because normalization can change RDF term
identity.

## Generated projections

The [registry](../../../../crates/lang-bridge/src/registry.rs) and
[projection stage](../../../../crates/pipeline/src/stages/lang_projection.rs)
derive the dialect major from the graph and render the grammar with the
resolved glyph inventory. Under `generated/projections/lang/`, let
`V` denote `gmn1/v<major>/`. The major belongs to the dialect lineage.
Dictionary and glyph versions also matter for decoding.

| Product | Relative path | Intended use |
|---|---|---|
| EBNF and ABNF | `ebnf/gmn.ebnf` and `abnf/gmn.abnf` | Inspect the grammar in the two supported notations. |
| GBNF and Lark | `V/gbnf/gmn.gbnf` and `V/lark/gmn.lark` | Constrain generation or parse the admitted grammar fragment. |
| Token metrics | `V/token-metrics.ttl` | Inspect the seven measured quantities and the byte-fallback comparison. |
| Verbalizations | `V/verbalizations.ttl` | Link operator forms to controlled-language expressions through [translation units](LANG-TRANSLATION.md). |

A grammar target can report blocking constructs. Inspect its loss record
before relying on a view. Grammar acceptance alone cannot resolve a
dictionary token or check a denotation.

The [primer](../../../../crates/docs-model/src/gmn1_primer.rs) draws on
the sigils, operators and examples for `llms.txt`, `llms-full.txt` and
the MCP resource `gmeow://ontology/gmn1-primer`.
The [MCP tools](../../../../crates/mcp/src/surface.rs) expose
`gmn_validate`, `gmn_expand` and `gmn_explain`.
The [server guide](../../../../docs/mcp-server.md) describes operations.
The [training corpus](../../../../crates/pipeline/src/stages/carrier.rs)
and typed rejections belong to `graph/gmn-training-corpus` in the bundle.
A primer and training examples do not establish performance on
[held-out tasks](../examples/gmn-heldout-emission-tasks.ttl).

## Encoding policy

Use UTF-8 and one NFC code-point sequence per glyph. Compare code points
under the declared [surface frame](LANG-FORMS.md). The executable registry
resolves a binding by sigil, surface, fixity and arity. A bare token must
resolve unambiguously. Check for a conflicting target and for distinct
glyphs with the same skeleton in a sigil scope.

[Unicode Security Mechanisms, §4](https://www.unicode.org/reports/tr39/tr39-32.html)<!-- cite:lang-gmn-uts39 -->
defines confusability through skeleton equality. The codec uses its
pinned `unicode_security` implementation. This check covers a class of
collisions within scope. It gives no guarantee about the appearance of
every pair of glyphs in every font.

### Linguistic symbols

The [IPA chart](https://www.internationalphoneticassociation.org/content/ipa-chart)<!-- cite:lang-gmn-ipa -->
supplies the phonetic inventory reference. The
[Leipzig Glossing Rules](https://www.eva.mpg.de/lingua/resources/glossing-rules.php)<!-- cite:lang-gmn-lgr -->
describe gloss alignment, segmentation and abbreviations. Cite the edition
and source of an imported plane in `lang:GmnImportedPlane`. Import a
feature abbreviation as an alias for a local feature value. A segmentation
mark serves a different function from a feature value.

The script repertoire and feature inventory determine coverage. Record a
disposition for each relevant `lang:FeatureValue`. Record
`gmeow:gmnGlyphTokenCost` on each script grapheme.
The [glyph counter](../../../../crates/lang-bridge/src/gmn_symbology.rs)
uses ordinary encoding with the embedded `cl100k_base` tokenizer.
This is a separate measurement from the corpus-level byte-fallback
comparison. Use measured costs and
explicit scope to choose between an established symbol and a meaningful
named key. For example, the codebook can keep `den` for denotation when the
two brackets of `⟦·⟧` together cost more under the chosen counter.

### Mathematical and logical symbols

A `gmeow:GmnSymbolCandidate` records a proposed rendering and its
`gmeow:gmnCandidateTarget`. The executable denotation names the target
through `lang:denotationTarget`. A named fallback uses
`gmeow:gmnDictionaryEntryTerm`. Candidate, denotation and alias therefore
answer different questions. Each points to the owning peer's term.

In the [module](../module.ttl), π denotes `math:pi`. The composition sign
∘ presents a more difficult case. The math scope uses the executable key
`compose` for `math:functionComposition`. The logic scope uses `after`
for `logic:compose`. The sign can be shared for display. The
[cross-plane correspondence](../mappings/lexical-bridges.ttl)
`gmeow:eqLangGmnComposeCoherence` declares only `logic:RelatedMatch` with
`logic:ValidationOnly` preservation. This rules out inferring equivalence
from the shared sign.

At the record level, `gmeow:eqLangGmnMathNotationAst` targets the
[mathematical expression](../../math/design/MATHEMATICS-EXPRESSIONS.md#mathematical-notation-and-interpretation)
and `gmeow:eqLangGmnLogicNotationAst` targets a `logic:Formula`. Both
declare `logic:SoundUnderApproximation`. Their proposed directions are
parse and render. The RDF codec round trip alone cannot prove either
notation correspondence exact.

The [grounding glyph example](../examples/gmn-grounding-glyphs.ttl)
uses `logic:subClassOf`. Its external RDFS reading requires the
[logic correspondence](../../logic/design/LOGIC-CORRESPONDENCE.md).

## Decodability and versioning

Check the rendered grammar as a grammar object. A parse-table conflict
requires `lang:GmnNonDecodableGrammar`. A successful parse does not
establish that the selected codebook covers every term.
Keep schema, dictionary and glyph-table changes independently visible.
The `gmeow:gmnDialectVersions` lineage declares `gmeow:gmnAcceptWindow`
of one prior major. The writer emits the current major. A crossing from
a prior major needs a judged migration with `gmeow:gmnMigratesFrom` and
`gmeow:gmnMigratesTo`. A claim of `logic:mnemomorphic` recovery requires
an additive change. See
[the migration example](../examples/gmn-migration.ttl).
Reject undeclared versions and incompatible coordinates.

## The envelope contract

A `gmeow:GmnEnvelope` identifies the serialization, its origin and the
judgment on the crossing. Missing required fields raise
`lang:GmnMissingEnvelopeField`.

| Field | Vocabulary | Carries |
|---|---|---|
| schema version | `gmeow:gmnSchemaVersion` | the grammar/record-shape major |
| dictionary version | `gmeow:gmnDictionaryVersion` | the alias table the names resolve through |
| glyph-table version | `gmeow:gmnGlyphTableVersion` | the projected glyph/codepoint table |
| security ring | `gmeow:gmnSecurityRing` | declared admission boundary |
| standpoint | `gmeow:accordingTo` | the asserting standpoint |
| generating activity | `gmeow:wasGeneratedBy` | the emission run's provenance |
| content digest | `gmeow:contentDigest` | digest of the canonical model |
| preservation | `gmeow:gmnEnvelopeCorrespondence` | correspondence judging recovery of the normal form |
| codebook digest | `gmeow:gmnCodebookDigest` | identity of the decoder inputs |

### Digest domains

The [digest implementation](../../../../crates/lang-bridge/src/gmn1_digest.rs)
uses BLAKE3 for three separate identities.

* **Content** covers the canonical RDF 1.2 model before the envelope is
  added. Two surface encodings that recover the same model can share it.
  The helper returns `blake3:` followed by lowercase hex. In the
  [envelope example](../examples/gmn-dialect.ttl) the typed
  `gmeow:blake3_256Digest` literal holds the hex alone.
* **Codebook** covers eight parts in order. These are `dialect-version`,
  `dictionary-version`, `glyph-table-version`, `codebook-references`,
  `script-graphemes`, `dictionary-aliases`, `glyph-table` and
  `glyph-fallback-table`. The declared rate is separate. Alias rows pair
  term and alias. Glyph rows carry sigil, surface, fixity, arity and term.
  Use U+001F between fields. Normalize each row to NFC, sort the rows,
  join with LF and hash those bytes to produce lowercase leaf hex.
  Fold each part label, U+001F, leaf hex and a final LF in the given part
  order. Hash the concatenation and prefix its hex with `blake3:`.
  A mismatch with the declaration raises `lang:GmnCodebookDigestMismatch`.
* **Conformance pack** covers the tagged codebook digest, the authored
  grammar template, the executable sigil table and the bytes of GBNF,
  Lark, metrics and verbalizations in that order. An absent view in this
  fold has the empty-byte leaf. Its presence or absence still matters for
  the selected projection contract.

A digest comparison needs the expected value from an identified source.
Matching a declared digest alone supplies no evidence of who issued it.

## Ring coordinates and admission

Each `gmeow:GmnSecurityRing` has one `gmeow:gmnRingLevel` and zero or more
`gmeow:gmnRingCompartment` values. Derive `gmeow:gmnRingWithin(X,Y)` exactly
when the level of X dominates that of Y and the compartment set of X
contains every compartment of Y. Author coordinates. The rules
`gmeow:ruleGmnRingWithinDerive` and `gmeow:ruleGmnRingCompartmentGap`
supply the relation. The [consumer](../../../../crates/lang-bridge/src/gmn_consume.rs)
evaluates the same condition from the coordinates.

For content in X and destination Y, require equality or X within Y.
In the [worked example](../examples/gmn-ring-consume.ttl), a destination
requiring two compartments excludes same-level content with an empty
compartment set. A destination at that level requiring none admits both.
This direction of containment is significant.

With reflexive and transitive level dominance, the relation on ring
individuals is a preorder. Two distinct IRIs with identical coordinates
can each be within the other. Antisymmetry on those IRIs does not follow.
Nor does an arbitrary inventory of declared rings necessarily contain a
least upper bound and a greatest lower bound for each pair.

## GMN-2 compaction

A summary is a new claim with a standpoint and confidence. Keep all
compacted source claims reachable through `gmeow:gmnCompacts`. Require a
`logic:ValidationOnly` judgment for the compaction. Preserve unresolved
alternatives or make the decision among them explicit. Compression of a
single claim that admits exact recovery belongs to the GMN-1 contract.

## Conformance

Consult the [failure matrix](LANG-CONFORMANCE.md#gmn-dialect-rules)
for the scope of each refusal, the [runtime guide](LANG-RUNTIME.md)
for ingestion and the [projection guide](LANG-PROJECTIONS.md) for loss
reporting. A registered case states an obligation. A result requires a
specific run and input identity.

### The frozen conformance-vector corpus

The [vector manifest](../tests/gmn1-vectors/vector-manifest.ttl)
pairs admitted default-graph inputs with frozen writer outputs. Compare
writer bytes, per-claim recovery and idempotence separately. Negative
codec and envelope cases identify the expected refusal class. Use
`gmeow gmn verify` to check the vectors against the selected implementation.
Agreement with the vectors covers those cases and the pinned codebook and
pack identities. It does not establish equivalence on arbitrary inputs.
