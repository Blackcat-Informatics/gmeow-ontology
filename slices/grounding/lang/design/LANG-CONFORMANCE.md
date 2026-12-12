<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Language conformance

This matrix maps design obligations to checks and failure classes. It
distinguishes a required outcome from an observed execution. A failure
class in the [module](../module.ttl), an example or a negative case
does not establish that a particular build rejected that case.

The [grounding contract](../../README.md) and the
[logic](../../logic/design/LOGIC-CONFORMANCE.md) and
[math](../../math/design/MATHEMATICS-CONFORMANCE.md) conformance guides
explain the peer obligations. Use the [language design index](../docs.md#the-design-set)
to find bounded examples for each topic.

## Reading the checks

A typed restriction states the permitted values. A closure makes absence
observable on a required path. Procedural `logic:Constraint` records
cover relationships between fields or nodes. SHACL and SHACL-SPARQL
in this matrix identify validation views. The [validation contract](../../logic/design/LOGIC-VALIDATION.md)
defines where rules are authored. Native checks compare structural keys,
complete inputs, losses and recovered outputs.

Inspect [registered cases](../tests/example-conformance.ttl) for the
expected results, [competency queries](../queries/competency/) for what
can be recovered and [counterexamples](../tests/counter-examples/) for
refusal boundaries. Some obligations describe a design constraint without
a separately registered failure case. Do not infer coverage from the row
count.

## The gate matrix

### Sign-system and form rules

| Rule | Check or design obligation | Failure class |
|---|---|---|
| A structural position requires a form node | `lang:SlotFormNodeKindConstraint` and related form checks | `lang:StringOnlyForm` |
| Every `lang:SurfaceForm` realizes a form or is typed `lang:UnanalyzedProse` (exactly one of the two) | `lang:SurfaceAnalysisStructureConstraint` | `lang:MisdeclaredAnalysis` |
| Every `lang:Form` names exactly one sign system | qualified restriction + `lang:formInSignSystemClosure` | `lang:UnsituatedForm` |
| A sign system must be identified by an individual | required sign system and value typing | `lang:UnsituatedForm` |
| Form-slot indexes are unique per composed form | `lang:FormSlotIndexUniquenessConstraint` | `lang:DuplicateSlotIndex` |
| Slot indexes are zero-based and contiguous (unconditional) | `lang:SlotContiguityConstraint` + Rust validator | `lang:NonContiguousSlots` |
| Morphological content is typed feature pairs, never an unparsed feature string | value typing + class-scoped closure | `lang:UntypedMorphology` |
| A surface used for hashing declares its material, script, normalization, and collation locale | `lang:SurfaceMaterialChoiceConstraint` + typed restriction and closure | `lang:UnhashableSurface` |
| A `lang:WordForm` names its lexeme | `lang:wordFormLexemeClosure` | `lang:OrphanWordForm` |
| A grammar names its sign system and a rule names its grammar | `lang:grammarSignSystemClosure` and `lang:grammarRuleOwnerClosure` | `lang:UnanchoredGrammar` |
| Form content keys are computed over structural information alone | [structural key](../../../../crates/lang-form/src/key.rs) | `lang:SurfaceLeakInContentKey` |
| Dependency edges stay within the analysis and are acyclic | `lang:DependencyLeavesAnalysisConstraint` and `lang:FormSlotAcyclicDependencyConstraint` | `lang:DanglingDependency` |
| Anchors name the source, endpoints and offset space | anchor field closures | `lang:UnanchoredOffset` |
| Each grapheme belongs to its script's repertoire | `lang:GraphemeRepertoireConstraint` | `lang:UngroundedGrapheme` |
| An analysis output cites a profile with a stage | `lang:ProfileAttributionConstraint` | `lang:UnattributedAnalysisProfile` |

### Meaning rules

| Rule | Check or design obligation | Failure class |
|---|---|---|
| Form, sense, and denotation-record kinds are disjoint | `lang:FregeDisjointnessAxiom` | `lang:FregeConflation` |
| A denotation names its form, target, kind, and context | value typing + class-scoped closure | `lang:UnderspecifiedDenotation` |
| A denotation attaches to a form, never to a surface form | `lang:DenotationNonSurfaceConstraint` | `lang:SurfaceLevelDenotation` |
| `lang:viaSense` is present where the head lexeme has multiple recorded senses | `lang:AmbiguousDenotationRoutingConstraint` | `lang:UnroutedAmbiguousDenotation` |
| A denotation kind matches its target's type (formula-kind → `logic:` formula, …) | `lang:DenotationKindMatchConstraint` | `lang:DenotationKindMismatch` |
| An interpretation *act* is a `gmeow:Activity`, never typed as an `Observation` | `lang:ActObservationDisjointnessAxiom` | `lang:ActObservationConflation` |
| A reading-correctness claim is an `Observation` with a vantage | `lang:ReadingClaimVantageConstraint` | `lang:UngroundedReadingClaim` |
| Choosing among coexisting readings requires an attributable observation | Rust validator + projection test | `lang:SilentDisambiguation` |
| An indexical denotation names its `lang:IndexicalAnchor` | `lang:IndexicalAnchoredConstraint` | `lang:UnanchoredIndexical` |
| Reading preference weights are confidences unless a `math:` probability frame is declared | `lang:ConfidenceModelConstraint` | `lang:ConfidenceAsProbability` (reused discipline) |
| A compositional lowering into `logic:` declares per-stage preservation | Rust validator | `lang:UndeclaredLoweringStage` |

### Rendering, transliteration, translation, and paraphrase rules

| Rule | Check or design obligation | Failure class |
|---|---|---|
| A rendering names its content, form, convention and preservation | value typing + class-scoped closure | `lang:UnderspecifiedRendering` |
| A rendering never substitutes for its content's identity | `lang:RenderingNotIdentityConstraint` | `lang:RenderingAsIdentity` |
| A translation unit names source, target, method and correspondence | value typing + class-scoped closure | `lang:UnderspecifiedTranslationUnit` |
| Unanalyzed string pairs preserve their status and limit their judgment | canonical unmarked-surface `logic:` constraints | `lang:UnmarkedSurfaceTranslation` |
| A translation names method (with activity provenance for machine output) | typed restriction and closure + `lang:MachineTranslationProvenanceConstraint` | `lang:UnattributedTranslation` |
| Document-level judgments are computed from unit judgments, never asserted over them | Rust validator | `lang:AssertedRollup` |
| An untranslatable unit declares its gap/residue rather than being dropped or padded | projection comparison | `lang:FabricatedEquivalence` |
| A paraphrase declares its sameness kind (denotation/sense/force+content) | qualified restriction + `lang:paraphraseSamenessClosure` | `lang:UndeclaredParaphraseKind` |
| A transliteration names source and target orthographies and its scheme | typed restriction and closure validation projection | `lang:UnanchoredTransliteration` |

### Projection rules

| Rule | Check or design obligation | Failure class |
|---|---|---|
| Every projection declares its unsupported constructs | projection test | `lang:UndeclaredUnsupportedConstruct` |
| Every projection declares a `logic:preservationKind` | projection test | `lang:MissingPreservationKind` |
| CoNLL-U emission preserves all selected readings separately | projection test | `lang:ProjectionSilentDisambiguation` |
| Lemon emission enumerates dropped epistemic structure | projection test | `lang:UnrecordedEpistemicLoss` |
| A declared-exact projection round-trips (section/retraction) on the corpus — EBNF/ABNF, GTS/Turtle grammar surfaces | projection test | `lang:ExactPreservationViolated` |
| No hand edit to a generated surface | generated output comparison | repository-standard drift failure |

### Ingestion rules

| Rule | Check or design obligation | Failure class |
|---|---|---|
| An ingester lifts fully or hard-fails with a typed diagnostic naming the construct | Rust validator | `lang:SilentIngestDrop` |
| Engine output enters as vantage-held readings, never unattributed structure | engine attribution contract | `lang:UnattributedEngineClaim` |
| Promotion from engine reading to slice assertion is an explicit provenance-carrying act | engine attribution contract | `lang:SilentPromotion` |
| A document-scale blob is referenced by its identifier and origin | Rust validator | `lang:InlineBlobPayload` |

### GMN dialect rules

The [GMN contract](LANG-GMN.md) supplies the labeled reader examples.
The [writer](../../../../crates/lang-bridge/src/gmn1_codec.rs) checks the
graph domain. The [projection checks](../../../../crates/pipeline/src/stages/lang_projection/gmn_gate.rs)
compare declared and recomputed identities. A graph constraint can detect
a missing field without demonstrating decoder behavior. Consult the
[vector manifest](../tests/gmn1-vectors/vector-manifest.ttl) for input and
expected-output pairs.

| Rule | Primary gate | Failure class |
|---|---|---|
| Each script glyph carries a canonical `U+XXXX` code-point spelling | SHACL Core + SHACL-SPARQL (`tests/counter-examples/gmn-noncanonical-codepoint.ttl`) | `lang:GmnNonCanonicalCodepoint` |
| Glyphs with colliding skeletons are refused in the same scope | SHACL-SPARQL (`tests/counter-examples/gmn-confusable-glyph.ttl`) | `lang:GmnConfusableGlyph` |
| A code-point sequence has an unambiguous reading in its declared scope | SHACL-SPARQL (`tests/counter-examples/gmn-glyph-collision.ttl`) | `lang:GmnGlyphCollision` |
| Each of the nine required envelope fields has one value | SHACL Core (`tests/counter-examples/gmn-envelope-missing-field.ttl`, `tests/counter-examples/gmn-envelope-dictionary-version-plural.ttl`) | `lang:GmnMissingEnvelopeField` |
| A dictionary alias identifies at most one covered term | SHACL-SPARQL (`tests/counter-examples/gmn-dictionary-alias-collision.ttl`) | `lang:GmnDictionaryAliasCollision` |
| Each ring declares one level and only declared compartment values | SHACL Core (`tests/counter-examples/gmn-ring-lattice-malformed.ttl`) | `lang:GmnRingLatticeMalformed` |
| A mnemomorphic migration requires an additive change and a window of at most one | SHACL-SPARQL (`tests/counter-examples/gmn-version-overclaim.ttl`) | `lang:GmnVersionOverclaim` |
| Every compaction names its sources and its holding vantage | SHACL Core (`tests/counter-examples/gmn-compaction-without-provenance.ttl`) | `lang:GmnCompactionWithoutProvenance` |
| No compaction correspondence stronger than `ValidationOnly` | SHACL-SPARQL (`tests/counter-examples/gmn-compaction-overclaim.ttl`) | `lang:GmnCompactionOverclaim` |
| Document tokens resolve against their declared codebook and references | Rust validator (`LANG-GMN.md`, the invalid-uncovered-term block) | `lang:GmnUncoveredTerm` |
| The writer refuses named graphs | Rust validator (the GMN writer's default-graph domain check) | `lang:GmnGraphOutOfDomain` |
| Claim keys follow `s p o v q st ev m ek`, with `bd it` on `@p` | Rust validator (`LANG-GMN.md`, the invalid-key-order block) | `lang:GmnNonCanonicalOrder` |
| A fraction has two digits and scientific notation is excluded | Rust validator (`LANG-GMN.md`, the invalid-number block) | `lang:GmnMalformedNumber` |
| No record before the `@gmn` header pins the dialect coordinates | Rust validator (`LANG-GMN.md`, the invalid-missing-header block) | `lang:GmnUndeclaredDialectVersion` |
| The envelope's declared codebook digest matches the recomputed root | Rust validator (the native GMN gate recomputing the codebook Merkle root) | `lang:GmnCodebookDigestMismatch` |
| Substituting the graph-derived `glyphToken` preserves the declared grammar determinism | Rust validator (the `grammars/gmn.ebnf` single replacement seam, then exact round-trip lift) | `lang:GmnNonDecodableGrammar` |
| A compaction preserves unresolved alternatives | Rust validator (`tests/counter-examples/gmn-compaction-silent-disambiguation.ttl`, native lint) | `lang:SilentDisambiguation` (reused discipline) |
| Every emitted feature value has a glyph, alias or named key | SHACL-SPARQL (`tests/counter-examples/gmn-undispositioned-feature-value.ttl`) | `lang:GmnUndispositionedTerm` |
| Every imported alias plane carries both its citation and its version | SHACL Core (`tests/counter-examples/gmn-plane-missing-version.ttl`) | `lang:GmnUnattributedPlane` |
| Every script glyph has a measured token cost | SHACL-SPARQL (`tests/counter-examples/gmn-uncosted-script-glyph.ttl`) | `lang:GmnUncostedScriptGlyph` |
| An export envelope binds its security ring | SHACL-SPARQL (`tests/counter-examples/gmn-export-crossing-no-ring.ttl`) | `lang:GmnUnringedExportCrossing` |
| The `@λ` tabular order follows `ID FORM LEMMA UPOS XPOS FEATS HEAD DEPREL DEPS MISC` | Projection test (`GMN_LANG_AST_COLUMNS` pinned to the `ConlluToken` serializer order) | — (drift is a build failure) |
| Every target with an executable graph-derived glyph binding has an explicit, evidence-backed `gmeow:GmnSymbolCandidate` disposition | slice-quality glyph-optimality axis (candidate population union executable registry targets) | `slice-quality.gmn-glyph-optimality.unaudited-executable-target` advisory |

Feature-value coverage and token resolution have different denominators.
The former ranges over `lang:FeatureValue` instances and the latter
over actual document tokens. Cost coverage ranges over the script's
graphemes. The glyph audit considers both explicit candidates and
executable targets, so an executable binding can lack a cost justification
even when it decodes. The [encoding policy](LANG-GMN.md#encoding-policy)
defines the comparison used for confusables.

One defect can have several consequences. The
[ringless export](../tests/counter-examples/gmn-export-crossing-no-ring.ttl)
lacks a required envelope field and also violates the export-specific
rule. Its expected classes are `lang:GmnMissingEnvelopeField` and
`lang:GmnUnringedExportCrossing`.

## Preservation and claim scope

Use the [common preservation vocabulary](../../logic/design/LOGIC-CORRESPONDENCE.md)
for [translations](LANG-TRANSLATION.md) and [projections](LANG-PROJECTIONS.md).
Identify residual losses on the unit. For example, preserving a denotation
can still lose register. A successful [byte comparison](LANG-RUNTIME.md)
alone cannot establish semantic equivalence.

The five [acceptance scenarios](../examples/flagship-acceptance.ttl)
declare `gmeow:structuralDischarge`. Their checks concern closed paths,
serialization and a missing sense route in the presence of multiple
senses. A failed structural check does not by itself entail a contradiction
under open-world reasoning. A reasoner-driven result needs evidence from
the reasoner on the selected inputs.
