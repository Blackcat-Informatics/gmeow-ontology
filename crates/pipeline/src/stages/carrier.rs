// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The structured multi-named-graph snapshot assembly (fold-parity gate).
//!
//! This re-cuts `src/gmeow_tools/gts_gen.py::build_snapshot_bytes` natively: the
//! committed `generated/dist/gmeow.gts` is NOT everything-in-the-default-graph —
//! it is a STRUCTURED snapshot whose default graph carries the AUTHORED ontology
//! only (`ontology/gmeow.ttl` + slice `module.ttl`, NO imports/mappings/reason),
//! with the import closure, self-description metadata, SSSOM alignment axioms,
//! the RDF 1.2 statement layer, the slice-analysis graph, the verify attestation,
//! and the documentation projection each riding their own named graph, plus the
//! RDF 1.2 reifier/annotation tables and the content-addressed blob channel.
//!
//! It assembles a [`purrdf::gts_compose::SnapshotBuilder`] directly, routing each
//! source into its named graph.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::node::{CachePolicy, Stage, StageInput, StageOutput, StageProduct, StageRunTiming};
use gmeow_gts_profile::GmeowGtsBlob;
use purrdf::RdfDatasetBuilder;
#[cfg(test)]
use purrdf::gts_compose::emit_gts;
use purrdf::gts_compose::{BlobRow, SnapshotBuilder};
use purrdf::provenance::DatasetProvenance;
use purrdf::{
    RdfLiteral, RdfQuad, RdfTerm, SerializeGraph, flat_rdf_quads_from_dataset, parse_dataset,
    serialize_dataset,
};
// The archive reps the `archive-blobs` stage owns. The presenter reads them ONLY to
// answer the superset gate's "which rep carries which committed `generated/` path"
// questions (`archive_rep_carries_generated` / `committed_path_for_archive_member`) —
// never to re-fold an archive, which is that stage's job alone.
use crate::stages::archive_blobs::{
    REP_AXIOMS, REP_LANG_PROJECTIONS, REP_MAPPINGS, REP_QUERIES, REP_SCHEMAS, REP_SHAPES,
    REP_STATEMENTS, is_lang_projection_member, is_statements_member,
};
// The compiled logic/DL projection listing the print-PDF renderer inlines — the SAME
// member list `axioms-archive` folds, so the two can never disagree about which
// projections a consumer sees.
#[cfg(test)]
#[cfg(feature = "print")]
use crate::stages::archive_blobs::AXIOM_FILES;

use gmeow_ns::GMEOW_NS;
use purrdf_lex::json::{
    Value as JsonValue,
    record::{DecodeError, FromJson, Record},
};

#[cfg(test)]
mod test_support;
#[cfg(test)]
use test_support::*;
#[cfg(test)]
pub(crate) use test_support::{ExampleSource, executable_docs_from_sources};

/// The committed logical path of the serialized GTS bundle — the single artifact
/// this stage produces and every fold-reading leaf (and the sink) consumes.
pub const SNAPSHOT_PATH: &str = "generated/dist/gmeow.gts";

/// Internal, content-addressed receipt for the selection-independent pass-1 snapshot
/// identities computed by the terminal sink. It rides the sink product's `pipeline/`
/// lane, so it is cached with the exact action but never reconciled into `generated/`
/// or shipped inside the bundle.
pub(crate) const PASS_ONE_RECEIPT_PATH: &str = "pipeline/gts-pass-one-receipt.json";

const PASS_ONE_RECEIPT_SCHEMA_VERSION: u32 = 1;
const PASS_ONE_RECEIPT_ALGORITHM: &str = "gts-pass-one-canonical-identities-v1";

#[derive(Debug, Clone, PartialEq, Eq)]
struct PassOneReceipt {
    schema_version: u32,
    algorithm: String,
    input_digest: String,
    snapshot_content_digest: String,
    stratum_digest: String,
}

::purrdf_lex::json_record!(impl ToJson for PassOneReceipt {
    "schema_version" => schema_version,
    "algorithm" => algorithm,
    "input_digest" => input_digest,
    "snapshot_content_digest" => snapshot_content_digest,
    "stratum_digest" => stratum_digest,
});

impl FromJson for PassOneReceipt {
    fn from_json(value: &JsonValue) -> Result<Self, DecodeError> {
        let mut fields = Record::new(value, "struct PassOneReceipt")?;
        Ok(Self {
            schema_version: fields.required_with("schema_version", |value| {
                gmeow_errors::json::read_unsigned(value, "u32 receipt schema version")
            })?,
            algorithm: fields.required("algorithm")?,
            input_digest: fields.required("input_digest")?,
            snapshot_content_digest: fields.required("snapshot_content_digest")?,
            stratum_digest: fields.required("stratum_digest")?,
        })
    }
}

/// One terminal emission plus the authenticated intermediary evidence a second
/// declared-medium emission may reuse.
pub struct SerializedCarrierSnapshot {
    /// Complete final bytes plus the exact native ingestion receipt.
    pub emission: gmeow_gts_profile::GmeowGtsEmission,
    /// Selection-independent canonical identities retained beside the terminal.
    pub pass_one_receipt: Vec<u8>,
    /// Report-only phase, structural-count, and Linux RSS observations.
    pub timings: Vec<StageRunTiming>,
}

/// The named-graph IRIs (mirror `config.GTS_GRAPH_*`).
const GRAPH_IMPORTS: &str = gmeow_logic::reasoning_graphs::GRAPH_IMPORTS;
const GRAPH_METADATA: &str = "https://blackcatinformatics.ca/gmeow/graph/metadata";
pub(crate) const GRAPH_ALIGNMENTS: &str = "https://blackcatinformatics.ca/gmeow/graph/alignments";
pub(crate) const GRAPH_STATEMENTS: &str = gmeow_logic::reasoning_graphs::GRAPH_STATEMENTS;
pub(crate) const GRAPH_VERIFY: &str = "https://blackcatinformatics.ca/gmeow/graph/verify";
const GRAPH_SLICE_ANALYSIS: &str = "https://blackcatinformatics.ca/gmeow/graph/slice-analysis";
/// The grounding seam registry: every `gmeow:Seam` individual authored in a grounding
/// slice's `manifest.ttl` — the CLOSED set of sanctioned cross-grounding reference
/// channels (docs/GROUNDING.md, "The seam registry") — re-projected LOSSLESSLY as its
/// own queryable named graph: each seam's `rdfs:label`(s), every `gmeow:seamDirection`
/// leg (with its `gmeow:seamFromSlice` / `gmeow:seamToSlice`), every
/// `gmeow:seamCarryingTerm`, and every `gmeow:seamOwningDoc`.
///
/// A slice `manifest.ttl` is NOT part of the composed fold (only `module.ttl` feeds it,
/// see `crate::stages::source_load`), so without this graph the registry would reach no
/// committed artifact at all — the governance data that gates every peered cross-grounding
/// crossing would exist only in the authored manifests and a git-ignored docs page. This
/// graph is what makes it ship: a repo-free consumer reconstructs the whole registry from
/// `gmeow.gts` alone.
///
/// Built at the parallel DAG root (`build_self_description_dataset_with_quality`, off the
/// SAME `SliceCatalog` that feeds `graph/slice-analysis`) and read back by the presenter
/// via `source_load_graph`. Excluded from the reasoned object-level EDB exactly like
/// `graph/correspondence-laws` (it asserts governance/policy data, not object-level
/// axioms — the reasoned EDB reads named graphs by IRI allowlist, see
/// `gmeow_logic::reasoning_graphs::is_object_level_named_graph`, so this one never
/// pollutes it).
pub(crate) const GRAPH_GROUNDING_SEAMS: &str =
    "https://blackcatinformatics.ca/gmeow/graph/grounding-seams";
/// The per-slice quality-assessment corpus: every slice scored against the
/// ontology-resident rubric, projected as `gmeow:QualityAssessment` observations (each
/// per-axis grade a scalar reading + a categorical tier, plus a roll-up meet tier) by
/// [`gmeow_slice_quality::assessment_nquads`]. Attached at the parallel DAG root
/// (`build_self_description_dataset`, a per-slice sweep over the authored slices — the
/// natural sibling of `graph/slice-analysis`) and read back by the presenter via
/// `source_load_graph`. Folded as its own queryable named graph so a repo-free consumer
/// reads every slice's quality grades straight out of `gmeow.gts` (the issue's headline
/// dogfooding deliverable). Excluded from the reasoned object-level EDB exactly like
/// `graph/slice-analysis` (it asserts a self-description corpus, not object-level axioms —
/// the reasoned EDB reads named graphs by IRI, so this one never pollutes it).
pub(crate) const GRAPH_QUALITY_ASSESSMENT: &str =
    "https://blackcatinformatics.ca/gmeow/graph/quality-assessment";
/// The committed on-disk projection of the quality-assessment corpus (PIPELINE_SPINE §5:
/// RDF travels as RDF, so the `gmeow:QualityAssessment` triples are reconstructible from
/// `gmeow.gts` as a flat `generated/` file, not only as a bundle-internal named graph).
/// Its `graph/fanout/<path>` reconstruction graph carries the SAME triples as
/// [`GRAPH_QUALITY_ASSESSMENT`]; the base graph serves the queryable bundle graph, the
/// fanout copy serves the superset gate / fanout writer (the correspondence-laws corpus
/// follows the same twin-graph pattern).
pub(crate) const QUALITY_ASSESSMENT_PATH: &str = "generated/quality/gmeow.quality-assessment.nt";
/// The per-slice authoring-packet corpus. DEFINED ONCE in
/// [`gmeow_bundle_view::graph_iris`] — the read side names this graph too, so
/// producer and reader share ONE constant and cannot drift to different IRIs.
pub(crate) use gmeow_bundle_view::graph_iris::GRAPH_AUTHORING_BRIEFS;
/// The committed on-disk projection of the authoring-packet corpus (PIPELINE_SPINE §5:
/// RDF travels as RDF, so the `gmeow:AuthoringPacket` triples are reconstructible from
/// `gmeow.gts` as a flat `generated/` file, not only as a bundle-internal named graph).
/// Its `graph/fanout/<path>` reconstruction graph carries the SAME triples as
/// [`GRAPH_AUTHORING_BRIEFS`]; the base graph serves the queryable bundle graph, the
/// fanout copy serves the superset gate / fanout writer (the quality-assessment corpus
/// follows the same twin-graph pattern).
pub(crate) const AUTHORING_BRIEFS_PATH: &str = "generated/briefs/authoring-packets.nt";
/// Internal byte-artifact lane member emitted by `stage-source-load`: the repo-wide
/// slice-quality diagnostics report rendered as self-contained HTML from the SAME scoring
/// pass that emits [`QUALITY_ASSESSMENT_PATH`]'s graph. It uses the `pipeline/` prefix so
/// update/check never treat it as a committed flat artifact; it exists only to let the
/// terminal snapshot embed the report in the ontology-docs archive.
pub(crate) const SLICE_QUALITY_REPORT_HTML_ARTIFACT: &str = "pipeline/slice-quality-report.html";
/// The documentation and diagnostics corpora graphs. DEFINED ONCE in
/// [`gmeow_bundle_view::graph_iris`] — both are addressed by the read side (the
/// bundle readers, the `graph/diagnostics` section, the MCP tool surface), so
/// producer and reader share ONE constant each.
pub(crate) use gmeow_bundle_view::graph_iris::{GRAPH_DIAGNOSTICS, GRAPH_DOCUMENTATION};
/// The advisory dual-projection's second wing (D4): the materialised
/// `gmeow:ComplianceAssessment` / `deonticRecommendation` claim graph
/// `stage-validate` emits alongside `graph/diagnostics`'s flat Note finding —
/// ONE `Advisory::project()` call, two carrier destinations. Single-producer
/// (only `stage-validate` writes it) and bundle-internal like the
/// `MATH_PRODUCER_GRAPHS`: no committed `generated/` byte artifact, so it
/// needs no reconstruction rep and stays OUT of the reasoned object-level EDB
/// (`assemble_object_level_edb` never selects it).
pub(crate) const GRAPH_NORM_CLAIMS: &str = "https://blackcatinformatics.ca/gmeow/graph/norm-claims";
/// The substrate SBOM projection: the reconciliation A-Box
/// (`graph/provenance`) projected through the compiled `spdx.rq` into pure SPDX —
/// one `spdx:Package` per engine/library, `spdx:versionInfo` from the reconciled pin,
/// and an `spdx:relationship … contains` per `gmeow:embeds` edge. `stage-mappings`
/// emits it (it already compiles `spdx.rq`), and the presenter folds it here so it
/// flattens into the shipped bundle's base graph — `gmeow project --profile spdx` then
/// returns the substrate packages. Single-producer and bundle-internal like
/// `graph/norm-claims`: no committed `generated/` byte artifact, so it needs no
/// reconstruction rep and stays OUT of the reasoned object-level EDB (`assemble_object_level_edb`
/// never selects it, and the pure-SPDX projection is a consumer view, not
/// an object-level axiom source).
pub(crate) const GRAPH_SUBSTRATE_SBOM: &str =
    "https://blackcatinformatics.ca/gmeow/graph/substrate-sbom";
/// The by-reference blob `representation` under which a diagnostics producer
/// (`stage-validate` / `stage-compile-logic` / `stage-reason`) carries its FORWARD-projected
/// `Vec<gmeow_errors::DiagNode>` (raw JSON) on its product bundle — the SINGLE source
/// the run-level `DiagLedger` folds. It rides the standard content-store + lookaside
/// blob lane, so the per-stage cache persists/replays it verbatim; a cache-hit product
/// re-serves the identical nodes. Re-exported from the reader-side definition in
/// [`crate::bundle_blobs`] so the producer and reader share ONE constant — the label
/// cannot drift (a drifted label would silently read back an empty node set).
pub(crate) use crate::bundle_blobs::REP_DIAG_NODES;
/// The archive `representation` under which the mdbook `src/` source tree rides as a bundle
/// blob (the `docs-book` archive). Re-exported from the reader-side definition in
/// [`crate::bundle_blobs`] so the producer and reader share ONE constant — the label cannot
/// drift (a drifted label would silently read back an empty archive).
#[cfg(test)]
pub(crate) use crate::bundle_blobs::REP_DOCS_BOOK;
/// The archive `representation` under which the print documentation projection (the
/// byte-reproducible `gmeow.pdf` + its deterministic `gmeow.typ` source) rides as a bundle
/// blob (the `docs-print` archive). Re-exported from the reader-side definition in
/// [`crate::bundle_blobs`] so the producer and reader share ONE constant.
#[cfg(test)]
#[cfg(feature = "print")]
pub(crate) use crate::bundle_blobs::REP_DOCS_PRINT;
/// The by-reference blob `representation` under which `stage-source-load` carries its
/// authored subject→source-position [`SpanIndex`](crate::ingest::SpanIndex) (raw JSON)
/// on its product bundle — the SINGLE source of the source spans the diagnostics
/// consumers (`stage-validate` / `stage-compile-logic`) lift onto their findings. It
/// rides the standard content-store + lookaside blob lane, so the per-stage cache
/// persists/replays it verbatim. It is STRIPPED from the source-load product once the
/// last span-table consumer has run (drop-after-last-consumer), so it never reaches the
/// carrier assembly and does NOT ship in `gmeow.gts`. Re-exported from the reader-side
/// definition in [`crate::bundle_blobs`] so the producer and reader share ONE constant.
pub(crate) use crate::bundle_blobs::REP_SPAN_TABLE;
/// The native↔external-corpus reasoning-divergence Findings, folded as their own
/// queryable named graph so a repo-free consumer reads every coverage divergence
/// (native-incomplete `DlGap` / native-disagrees `CorpusOnly`) against the W3C
/// published expected verdicts without re-grading the corpus. Sibling of
/// `graph/diagnostics` (correctness evidence, not validation/lint findings).
pub(crate) const GRAPH_CONFORMANCE: &str = "https://blackcatinformatics.ca/gmeow/graph/conformance";
/// The compiler's projection-report loss ledger, folded as its own queryable named
/// graph so a repo-free consumer reads every projection's preservation kind and
/// structural lossy drops without re-running the compiler.
pub(crate) const GRAPH_PROJECTION_LEDGER: &str =
    "https://blackcatinformatics.ca/gmeow/graph/projection-ledger";
/// The live `lang:TranslationUnit` corpus: every multilingual `.po` catalog pair typed
/// as a first-class crossing carrying a `logic:Correspondence` with an honestly-computed
/// preservation judgment (Principle 15 consumer wiring). Folded as its own queryable
/// named graph so a repo-free consumer reads what each translation loses against the
/// English canon without re-parsing the `.po` catalogs. Excluded from the reasoned
/// object-level EDB exactly like `graph/projection-ledger` (it asserts a
/// self-description corpus, not object-level axioms).
pub(crate) const GRAPH_LANG_TRANSLATION_CORPUS: &str =
    "https://blackcatinformatics.ca/gmeow/graph/lang-translation-corpus";
/// The per-slice terminology-glossary corpus: every reviewed `.po` catalog pair folded into
/// a `gmeow:Glossary` of `gmeow:GlossaryEntry` records (term, predicate, English source,
/// rendering, `gmeow:glossaryConcept` sense anchor, and the `gmeow:glossaryUnit` join to the
/// crossing's `lang:TranslationUnit`). Folded as its own queryable named graph so a repo-free
/// consumer reads a slice's agreed fr/zh terminology directly. Excluded from the reasoned
/// object-level EDB exactly like `graph/lang-translation-corpus` (a self-description view of
/// the catalogs, not object-level axioms).
pub(crate) const GRAPH_LANG_GLOSSARY_CORPUS: &str =
    "https://blackcatinformatics.ca/gmeow/graph/lang-glossary-corpus";
/// The total prose-lift corpus: every distinct `@x-gmeow-english` source literal interned
/// as a raw `lang:SurfaceForm` carrying its `logic:candidateSourceHash` and an exact
/// surface-round-trip `logic:Correspondence` (Gate 1: total prose lift). Folded as its own
/// queryable named graph so a repo-free consumer reaches every source-prose surface without
/// re-parsing the slice Turtle. Excluded from the reasoned object-level EDB exactly like
/// `graph/lang-translation-corpus` (it asserts a self-description corpus, not object-level
/// axioms).
pub(crate) const GRAPH_LANG_FORM_CORPUS: &str =
    "https://blackcatinformatics.ca/gmeow/graph/lang-form-corpus";
/// The `lang:` projection corpus: one `lang:ProjectionEmission` per (source, target) —
/// the honest per-emission preservation judgment of every lowering to an external
/// linguistic ecosystem (OntoLex-Lemon, CoNLL-U, EBNF, ABNF) plus the lifted `lang:Grammar`
/// structure it projects. Folded as its own queryable named graph so a repo-free consumer
/// reads what each projection loses without re-running the projection registry. Excluded
/// from the reasoned object-level EDB exactly like `graph/lang-form-corpus` (it asserts a
/// self-description corpus, not object-level axioms).
pub(crate) const GRAPH_LANG_PROJECTION_CORPUS: &str =
    "https://blackcatinformatics.ca/gmeow/graph/lang-projection-corpus";
/// The compositional-lowering corpus: the flagship quantified-SVO sentence "every cat chases a
/// mouse" lowered — one declared stage at a time — to its first-order
/// `lang:CompositionalLowering` formula `∀x(cat(x) → ∃y(mouse(y) ∧ chase(x, y)))`, each
/// `lang:LoweringStage` carrying its `logic:preservationKind`. Folded as its own queryable named
/// graph so a repo-free consumer reaches the compositional lowering without re-running the native
/// bridge. Excluded from the reasoned object-level EDB exactly like `graph/lang-projection-corpus`
/// (it asserts a self-description corpus, not object-level axioms — `assemble_object_level_edb`
/// never selects this named graph).
pub(crate) const GRAPH_LANG_LOWERING_CORPUS: &str =
    "https://blackcatinformatics.ca/gmeow/graph/lang-lowering-corpus";
/// The docs-rendering corpus: the `.po`-derived documentation language trees re-typed as
/// reified crossings — one `lang:Rendering` (`lang:renderingDocsPage`) per non-English page,
/// one `lang:Translation` per (page, language) pairing rolling up the page's live
/// `lang:TranslationUnit`s with a DERIVED document judgment, and the exec-docs English-only
/// asset boundary recorded as a declared `lang:translationGap`. Folded as its own queryable
/// named graph so a repo-free consumer reads what the documentation translation loses without
/// re-rendering the site. Excluded from the reasoned object-level EDB exactly like
/// `graph/lang-projection-corpus` (it asserts a self-description corpus, not object-level
/// axioms).
pub(crate) const GRAPH_LANG_DOCS_RENDERING_CORPUS: &str =
    "https://blackcatinformatics.ca/gmeow/graph/lang-docs-rendering-corpus";
/// The correspondence-laws corpus: every authored `logic:Correspondence` re-projected with
/// the EXECUTED lens-law discharge verdicts attached — one `logic:LawClaim`
/// (`logic:lawClaimed` / `logic:lawDischargeVerdict` / `logic:lawDischargeCondition`) per law
/// the correspondence's rung permits, discharged by running its OWN per-binding get/put
/// CONSTRUCT round-trip through the native engine. Folded as its own queryable
/// named graph so a repo-free consumer reads which alignments provably round-trip
/// (`ObligationDischarged`) without re-running the engine. Excluded from the reasoned
/// object-level EDB exactly like `graph/projection-ledger` (it asserts a self-description /
/// provenance corpus, not object-level axioms).
pub(crate) const GRAPH_CORRESPONDENCE_LAWS: &str =
    "https://blackcatinformatics.ca/gmeow/graph/correspondence-laws";
/// The committed on-disk projection of the correspondence-laws corpus (PIPELINE_SPINE §5:
/// RDF travels as RDF, so the discharged `logic:SectionLaw` claims are reconstructible from
/// `gmeow.gts` as a flat `generated/` file, not only as a bundle-internal named graph). Its
/// `graph/fanout/<path>` reconstruction graph carries the SAME triples as
/// `GRAPH_CORRESPONDENCE_LAWS`; the base graph serves the up-projection gates, the fanout copy
/// serves the superset gate / fanout writer (the diagnostics `.nq` follow the same twin-graph
/// pattern).
pub(crate) const CORRESPONDENCE_LAWS_PATH: &str = "generated/logic/gmeow.correspondence-laws.nt";
/// The authored default graph (root ontology + slice modules + translations + guide
/// anchors, NO imports) carried as a named graph on the `stage-source-load` product so
/// the presenter reads it instead of re-loading the sources. It is an INTERNAL transport
/// graph: the presenter re-roots it into the carrier's DEFAULT graph, so it never appears
/// as a named graph in the emitted bundle (never a committed-file reconstruction rep).
pub(crate) const GRAPH_AUTHORED_DEFAULT: &str =
    "https://blackcatinformatics.ca/gmeow/graph/authored-default";

/// The ten `math:` producer graphs, one per native producer entrypoint — five bound to the
/// flagship-acceptance manifest's `gmeow:FlagshipScenario` individuals (`e8-weyl`,
/// `additive-he`, `proof-ingest`, `r-lift`, `pca-residual`), plus
/// `probability-model` ([`gmeow_math::producers::probability_model_seam`]), the probability
/// layer's live `logic:probabilityModel` seam producer, and `pvalue-tri-slice`
/// ([`gmeow_math::producers::pvalue_tri_slice`]), the signature `lang:` → `logic:` → `math:`
/// p-value round-trip, and `clifford-12-13`
/// ([`gmeow_math::producers::clifford_twelve_thirteen`]), the exact positive-extension
/// calculation. `r-lift` / `onnx-lift` /
/// `proof-lift` ([`gmeow_math::producers::r_lift`], [`onnx_lift`](gmeow_math::producers::onnx_lift),
/// [`proof_lift`](gmeow_math::producers::proof_lift)) are the EXECUTABLE ingestion lifts, each
/// of which runs the shipped
/// `gmeow_math_lift` front-end over a real committed artifact embedded at compile time, so
/// `gmeow.gts` carries the output of the ACTUAL R / ONNX / TSTP parsers (`r-lift` IS the
/// `rBridge` flagship's producer, the other two are not; the manifest's "five, not adjectives"
/// depth-bar contract stays exactly five). The `stage-math-producers`
/// stage RUNS each `gmeow_math::producers::*` function and parses its deterministic `.turtle`
/// into the matching named graph here; the snapshot presenter reads each back via
/// `producer_graph` and folds it into `gmeow.gts` (Design A — the producer output ships in
/// the bundle, the shippable deliverable). Bundle-internal, like the `lang:` corpus graphs:
/// excluded from the reasoned object-level EDB (`assemble_object_level_edb` never selects them)
/// and NOT a `generated/` file, so they map to no committed path — the superset gate's orphan
/// sweep only considers `graph/fanout/…` / `graph/projections/…` reps. The array order pins
/// the producer→graph pairing shared by the stage and the presenter.
pub(crate) const MATH_PRODUCER_GRAPHS: [&str; 10] = [
    "https://blackcatinformatics.ca/gmeow/graph/math-producers/e8-weyl",
    "https://blackcatinformatics.ca/gmeow/graph/math-producers/additive-he",
    "https://blackcatinformatics.ca/gmeow/graph/math-producers/proof-ingest",
    "https://blackcatinformatics.ca/gmeow/graph/math-producers/pca-residual",
    "https://blackcatinformatics.ca/gmeow/graph/math-producers/probability-model",
    "https://blackcatinformatics.ca/gmeow/graph/math-producers/pvalue-tri-slice",
    "https://blackcatinformatics.ca/gmeow/graph/math-producers/clifford-12-13",
    "https://blackcatinformatics.ca/gmeow/graph/math-producers/r-lift",
    "https://blackcatinformatics.ca/gmeow/graph/math-producers/onnx-lift",
    "https://blackcatinformatics.ca/gmeow/graph/math-producers/proof-lift",
];
const REP_SHACL_SARIF: &str = "gmeow:report/shacl/sarif";
const REP_SHACL_FINDINGS: &str = "gmeow:report/shacl/findings";
/// The typed SHACL validation-shape sidecar's blob representation.
///
/// Its wire label IS the surface's repo-relative path — that is what the decode-side
/// media-type classifier and the REP_GENERATED archive both key on — but it is spelled
/// as a `REP_*` constant here because the blob channel's closed rep set is READ off
/// these constants (`crates/validate/tests/gts_medium_axis.rs`). Emitting the path
/// constant directly left these two reps invisible to that census, so the registry
/// gate could not see that they had no `gmeow:PayloadSchema` at all.
const REP_VALIDATION_SHACL: &str = "generated/shapes/validation-shapes.ttl";
/// The typed ShEx validation-shape sidecar's blob representation (see
/// [`REP_VALIDATION_SHACL`]).
const REP_VALIDATION_SHEX: &str = "generated/shapes/validation-shapes.shex";

// The rep label and the surface's logical path are ONE value with two names; a drift
// between them is a compile failure rather than a bundle whose sidecar rep no longer
// matches the path the classifier keys on.
const _: () = assert!(gmeow_gts_profile::const_str::const_str_eq(
    REP_VALIDATION_SHACL,
    crate::stages::compile_logic::VALIDATION_SHAPES_TTL_PATH
));
const _: () = assert!(gmeow_gts_profile::const_str::const_str_eq(
    REP_VALIDATION_SHEX,
    crate::stages::compile_logic::VALIDATION_SHAPES_SHEX_PATH
));

/// The media type carried on the typed SHACL validation-shape sidecar blob. The gts
/// decode side (`purrdf::gts::lookaside_from_graph` → `lookaside_kind_from_metadata`)
/// classifies a blob whose media type contains `shacl` into
/// [`purrdf::RdfLookasideKind::Shacl`], so a repo-free consumer reads the SHACL
/// validation surface under its typed kind without re-running the compiler. The bytes
/// are SHACL-in-Turtle; the `profile=shacl` parameter carries the domain hint the
/// classifier keys on while keeping the base type honest.
const VALIDATION_SHACL_MEDIA_TYPE: &str = "text/turtle;profile=shacl";
/// The media type carried on the typed ShEx validation-shape sidecar blob. Contains
/// `shex`, so the gts decode classifies the blob into
/// [`purrdf::RdfLookasideKind::Shex`] (`text/shex` is the ShExC compact-syntax type).
const VALIDATION_SHEX_MEDIA_TYPE: &str = "text/shex";

/// Gather the by-reference blob channels from `upstream` and serialize the
/// ALREADY-ASSEMBLED `carrier` into the terminal `gmeow.gts` package — the SINGLE
/// serialization the terminal gts sink performs. The carrier is taken off the snapshot
/// product's bundle, never re-assembled (the razor: transform transport→form at most
/// once per pipeline).
///
/// The eleven TAR archives (REP_AXIOMS / REP_SCHEMAS / REP_SHAPES / REP_LANG_PROJECTIONS / …) are READ off the
/// `stage-archive-blobs` product, which folded them once mid-DAG; the presenter still
/// folds the channels only it can see — the lang surface blobs, the reasoning reports
/// from `stage-reason`, the opaque `generated/` fanout archive over THIS run's carrier,
/// the typed SHACL/ShEx validation sidecars, and the SHACL SARIF/findings from
/// `stage-validate`. Every missing artifact HARD-fails (no-optionality).
///
/// Documentation projections are deliberately NOT embedded: ontology-docs, mdbook,
/// print, OKF, JSON-LD and YAML-LD are external artifacts regenerated by
/// `make check-sync SYNC_MODE=update SYNC_OUTPUTS=docs`.
///
/// `selection` names WHICH declared medium the frames are written through, and this
/// is the ONLY door — the shipped emission is this function at
/// [`MediumSelection::Authored`](crate::medium::registry::MediumSelection::Authored),
/// and the counterfactual is the SAME function at a NAMED no-dictionary medium
/// (`gmeow:mediumProfileBaselineL12`,
/// [`MediumSelection::baseline_profile`](crate::medium::registry::MediumSelection::baseline_profile)).
/// A sibling entry point for the counterfactual would defeat the axis's central claim
/// — a zstd-compressed claim is the SAME claim — because the two emissions being
/// compared would then differ in the code that produced them as well as in the
/// medium. Reached this way they differ in priming and in nothing else, so their
/// decoded folds must agree everywhere the wire medium is not itself the subject.
/// The declared codec law is checked compositionally without rebuilding the corpus,
/// while the authored shipped bytes are audited read-only by `medium_bundle`.
///
/// The baseline selection is deliberately NOT an "unprimed mode": the plan still pins
/// every declared dictionary (the pack is the dictionary family's distribution
/// channel), and the medium it is written through is a first-class individual the
/// emitted envelopes name.
///
/// # Errors
/// Any missing upstream artifact, or a medium-axis declaration defect (including a
/// uniform selection naming an undeclared or dictionary-declaring medium).
pub fn serialize_carrier_snapshot(
    root: &Path,
    upstream: &BTreeMap<String, StageProduct>,
    carrier_handle: &std::sync::Arc<purrdf::RdfDataset>,
    selection: &crate::medium::registry::MediumSelection,
) -> Result<SerializedCarrierSnapshot, gmeow_errors::Diag> {
    let carrier: &purrdf::RdfDataset = carrier_handle;
    let started = std::time::Instant::now();
    let frames = snapshot_frames(root, upstream, carrier)?;
    let frame_count = frames.blobs.len() + frames.report_blobs.len();
    let frame_bytes = frames
        .blobs
        .iter()
        .chain(frames.report_blobs.iter())
        .map(|row| row.data.len())
        .sum();
    let mut timings = vec![sink_phase_timing(
        "assemble-frames",
        started.elapsed(),
        carrier,
        frame_count,
        frame_bytes,
        None,
        None,
    )];
    serialize_snapshot(
        carrier_handle,
        &frames.extra_graphs,
        frames.blobs,
        frames.report_blobs,
        upstream,
        selection,
        &mut timings,
    )
}

/// Build one report-only sink phase record. `live_scratch` names a representation
/// resident at the observation boundary; `released_scratch` names one processed and
/// dropped before the record. These observations never contribute to product identity.
///
/// The metadata carries structural counts only, because it is copied into the timings
/// JSON's deterministic work record. Resident memory at the same boundary goes to the
/// memory record instead, under [`SNAPSHOT_SERIALIZER`].
fn sink_phase_timing(
    phase: &str,
    elapsed: std::time::Duration,
    carrier: &purrdf::RdfDataset,
    frame_count: usize,
    frame_bytes: usize,
    live_scratch: Option<(&str, usize)>,
    released_scratch: Option<(&str, usize)>,
) -> StageRunTiming {
    crate::memory_record::phase(
        SNAPSHOT_SERIALIZER,
        phase,
        crate::memory_record::MemoryEvent::PhaseEnd,
    );
    let render = |scratch: Option<(&str, usize)>| {
        scratch
            .map(|(name, bytes)| format!("{name}:{bytes}"))
            .unwrap_or_else(|| "none:0".to_string())
    };
    StageRunTiming {
        phase: phase.to_string(),
        elapsed_ms: elapsed.as_millis(),
        metadata: Some(format!(
            "carrier_terms={};carrier_quads={};payload_frames={frame_count};\
             payload_frame_bytes={frame_bytes};live_scratch={};released_scratch={}",
            carrier.term_count(),
            carrier.quad_count(),
            render(live_scratch),
            render(released_scratch),
        )),
    }
}

/// The name the snapshot serializer's phase boundaries carry in the memory record. The
/// serializer is entered by the terminal sink and by the documentation measurement, so
/// the name is the serializer's own and not a stage id.
const SNAPSHOT_SERIALIZER: &str = "gts-snapshot-serializer";

/// Every payload-bearing BLOB frame this emission authors, plus the carrier-time
/// meta-level graphs that ride beside them — assembled ONCE, here, so "what frames
/// does this bundle carry" has a single answer.
///
/// It is a struct rather than three returns because the three are one decision: the
/// opaque archive's members and the manifest graph that DECLARES them are derived
/// from the same collected set, and separating them would let the bytes and the
/// declaration disagree about which paths the opaque lane carries.
pub struct SnapshotFrames<'a> {
    /// The by-reference archives, surface blobs, reasoning report, opaque fanout
    /// archive and typed validation sidecars.
    pub blobs: Vec<GmeowGtsBlob<'a>>,
    /// The SHACL diagnostics sidecars, which ride their own report lane.
    pub report_blobs: Vec<GmeowGtsBlob<'a>>,
    /// The carrier-time meta-level named graphs folded alongside the carrier: the
    /// opaque-fanout manifest and the distribution catalog.
    pub extra_graphs: Vec<std::sync::Arc<purrdf::RdfDataset>>,
}

impl SnapshotFrames<'_> {
    /// Every payload-bearing blob frame, in emission order — the population the
    /// medium's dictionary-effect measurement is taken over.
    ///
    /// The SNAPSHOT frame is deliberately absent: it is not a blob row at all, and it
    /// is the frame whose compressed length is a function of the payload that carries
    /// the measurement (see [`crate::medium::measure`]).
    #[must_use]
    pub fn payload_frames(&self) -> Vec<&GmeowGtsBlob<'_>> {
        self.blobs.iter().chain(self.report_blobs.iter()).collect()
    }
}

/// Assemble [`SnapshotFrames`] for a run's products — the shared authority behind
/// both the terminal emission and the off-gate medium sweep
/// (`make maint-medium-sweep`), which measures the dictionaries over exactly the
/// frames the terminal writes.
///
/// # Errors
/// Any missing upstream artifact (no-optionality: a frame this emission is supposed
/// to author and cannot is a hard fail, never a smaller bundle).
pub fn snapshot_frames<'a>(
    root: &Path,
    upstream: &'a BTreeMap<String, StageProduct>,
    carrier: &purrdf::RdfDataset,
) -> Result<SnapshotFrames<'a>, gmeow_errors::Diag> {
    // THIS run's by-reference TAR archives (mappings / cells / queries / tests /
    // schemas / shapes / axioms / models-python), folded ONCE by the dedicated
    // `stage-archive-blobs` producer and read back off its product here. The terminal
    // recomputes no view (PIPELINE_SPINE §4): the fold's own product-freshness rules
    // (every generated member sourced from an in-memory producer product, never a stale
    // committed file) live with the fold, in that stage. A missing product or archive
    // record HARD-fails there (no-optionality).
    let mut blobs = crate::stages::archive_blobs::archive_blobs_from_product(upstream)?;
    // Slice guides are documentation projections too. They remain canonical
    // source inputs for `make check-sync SYNC_MODE=update SYNC_OUTPUTS=docs`, but do not ride the logical bundle.
    // The document-scale surface blobs: every `@x-gmeow-english` source literal whose
    // byte-length crosses the document-scale threshold rides here by content-addressed
    // reference (the `lang:surfaceBlob "blake3:<hex>"` anchor the lang-form corpus emits),
    // so a document-scale surface never inlines payload bytes in the graph. Recomputed
    // from `root` exactly like the guide blobs (its own freshly-discovered catalog, so the
    // set stays a pure function of the sources); empty until a source literal crosses the
    // threshold.
    let lang_form_catalog = purrdf::slice::SliceCatalog::discover(
        &root.join("slices"),
        gmeow_ns::gmeow_slice_vocab(),
        &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
    )
    .map_err(|e| stage_err(&format!("lang-form slice catalog: {e}")))?;
    blobs.extend(
        crate::stages::lang_form::build_surface_blobs(Some(&lang_form_catalog))?
            .into_iter()
            .map(GmeowGtsBlob::from),
    );
    blobs.extend(build_reasoning_blobs(upstream)?);
    let native_receipt = upstream
        .get("stage-reason")
        .and_then(|product| product.artifact(crate::stages::reason::NATIVE_RECEIPT_PATH))
        .ok_or_else(|| stage_err("missing reason-stage native execution receipt"))?;
    // The released product retains only this explicitly declared byte artifact;
    // the sink does not retain or read the rich reasoning handle for its bytes.
    blobs.push(GmeowGtsBlob {
        data: native_receipt.into(),
        media_type: gmeow_logic::result_rdf::NATIVE_RECEIPT_MEDIA_TYPE.to_owned(),
        rep: gmeow_logic::result_rdf::NATIVE_RECEIPT_REPRESENTATION.to_owned(),
    });
    // The opaque-fanout archive: every non-RDF generated/ fanout output, recomputed from
    // THIS run's carrier (superset law — RDF rides as named graphs, not here). Collect the
    // member set ONCE and derive BOTH the archive blob AND the declared `opaque` fanout
    // rows from that exact set, so the blob bytes and the manifest rows can never disagree
    // about which paths the opaque lane carries.
    let opaque_members = collect_fanout_opaque_members(carrier, upstream)?;
    let opaque_manifest = build_fanout_opaque_manifest(opaque_members.keys())?;
    blobs.push(opaque_blob_from_members(opaque_members)?.into());
    // The typed Shacl/Shex validation-shape sidecars: the SAME validation surfaces the
    // REP_GENERATED archive carries (one source — `validation_shape_surfaces`), ALSO folded
    // as content-addressed blobs whose media type classifies each on decode into its typed
    // lookaside kind, so a repo-free consumer reads the validation surface under
    // RdfLookasideKind::Shacl / Shex without re-running the compiler (LOGIC-VALIDATION.md).
    blobs.extend(build_validation_shape_typed_blobs(upstream)?);

    let shacl_json = upstream
        .get("stage-validate")
        .and_then(|p| p.artifact(crate::stages::validate::SHACL_JSON_PATH))
        .ok_or_else(|| stage_err("missing validate-stage SHACL diagnostics JSON"))?;
    let shacl_sarif = upstream
        .get("stage-validate")
        .and_then(|p| p.artifact(crate::stages::validate::SHACL_SARIF_PATH))
        .ok_or_else(|| stage_err("missing validate-stage SHACL diagnostics SARIF"))?;
    let report_blobs = vec![
        GmeowGtsBlob {
            data: shacl_sarif.into(),
            media_type: "application/sarif+json".to_string(),
            rep: REP_SHACL_SARIF.to_string(),
        },
        GmeowGtsBlob {
            data: shacl_json.into(),
            media_type: "application/json".to_string(),
            rep: REP_SHACL_FINDINGS.to_string(),
        },
    ];
    // The canonical distribution catalog (AC2/AC6): a carrier-time,
    // clock-free, byte-stable meta-level graph declaring which documentation
    // distributions exist, their family, their consumer class, and their declared
    // capability loss — folded alongside the opaque-fanout manifest.
    let distribution_catalog = crate::stages::distribution_catalog::build_distribution_catalog()?;
    // The opaque-fanout manifest and the distribution catalog both ride as meta-level
    // named graphs alongside the assembled carrier, so the shipped bundle DECLARES its
    // opaque byte lane and its distribution catalog as data (read back by the superset
    // gate / catalog consumers) without entering object-level reasoning closure.
    Ok(SnapshotFrames {
        blobs,
        report_blobs,
        extra_graphs: vec![opaque_manifest, distribution_catalog],
    })
}

/// Assemble the FULL snapshot carrier: every named graph parsed into ONE native
/// `RdfDataset` and unioned once. The carried logic / relational-core / correspondence
/// / reasoning graphs ride in from the upstream producers' carriers (no re-derivation),
/// while only logic / relational-core enter the object-level reasoning EDB;
/// the snapshot-owned graphs (authored default, statement layer, imports, metadata,
/// alignments, slice-analysis, documentation, diagnostics, conformance,
/// projection-ledger, provenance) are parsed and re-rooted here. This carrier is the
/// single internal transport — it is BOTH serialized to gts and carried as the snapshot
/// product's bundle, so the snapshot is assembled ONCE.
/// Every authored source [`build_self_description_dataset`] reads, so the
/// `stage-source-load` cache busts when any of them changes (cache soundness — a stale
/// self-description graph would ship a stale bundle). Over-covers rather than under: the
/// authored ontology + modules + imports (base / provenance), the self-description
/// metadata, the slice manifests (slice-analysis), and the docs sources (translations +
/// guides folded into the authored default). The verify attestation is now produced by
/// `stage-reason` from that stage's existing closure, so source-load neither reads its
/// queries nor launches a second native chase. The
/// generated SSSOM alignments (`generated/mappings/`) are a produced artifact, not an
/// authored source, so they are covered by the producing stage's own cache, not here.
pub(crate) fn self_description_source_files(
    root: &Path,
) -> Result<Vec<PathBuf>, gmeow_errors::Diag> {
    let mut files = crate::stages::source_load::authored_files(root)?;
    files.extend(crate::stages::source_load::manifest_files(root)?);
    files.extend(crate::stages::docs_render::docs_source_files(root)?);
    let metadata = root.join("metadata").join("gmeow-self.ttl");
    if metadata.is_file() {
        files.push(metadata);
    }
    // The quality-assessment graph is built here by scoring every slice, so the cache must
    // bust when ANY scored input changes (rubric module, each slice's manifest / module /
    // examples / tests). `gmeow_slice_quality::scored_source_files` is the single authority
    // for what the scorer reads — sharing it keeps the cache key and the score set from
    // drifting (a stale scored input would ship a stale assessment in gmeow.gts).
    files.extend(gmeow_slice_quality::scored_source_files(root));
    // The substrate reconciliation A-Box folds into graph/provenance from build
    // INPUTS that are not authored ontology sources — the manifests, the lockfile, the
    // shipped SUBSTRATE.txt stamps, and the prose mention — so they must be declared here
    // or a stamp/pin change would leave a stale substrate A-Box in the bundle.
    // substrate_input_paths is the single authority for exactly those reads.
    files.extend(crate::stages::substrate_graph::substrate_input_paths(root));
    files.sort();
    files.dedup();
    Ok(files)
}

/// Build the self-description named graphs from the authored sources — the graphs the
/// presenter used to re-load and re-canonicalize on the serial snapshot node. The
/// `stage-source-load` stage attaches this to its product so the LOAD and CANONICALIZE
/// happen ONCE, at the parallel DAG root, and the presenter merely reads and folds them
/// (PIPELINE_SPINE §3.2/§4 — the terminal assembles nothing).
///
/// The returned dataset carries, each in its final named graph: the authored default
/// ([`GRAPH_AUTHORED_DEFAULT`], re-rooted into the carrier's default graph by the
/// presenter), the import closure ([`GRAPH_IMPORTS`]), self-description metadata
/// ([`GRAPH_METADATA`]), the slice-analysis graph ([`GRAPH_SLICE_ANALYSIS`]), and the
/// occurrence-based provenance projection
/// ([`crate::stages::provenance_graph::GRAPH_PROVENANCE`]). Byte-identical to the former
/// in-snapshot construction — the SAME loaders and canonicalizers, relocated verbatim.
///
/// The SSSOM alignment axioms ([`GRAPH_ALIGNMENTS`]) are NO LONGER built here: they are a
/// projection of the compiled SSSOM, so `stage-mappings` builds that graph from its fresh
/// product (via [`alignment_nquads_from_artifacts`]) and the presenter reads it back through
/// `producer_graph`; it remains outside object-level reasoning. Building it here would re-read the stale committed
/// `generated/mappings/*.sssom.tsv` off disk (the stale-disk-fold class).
/// Build the self-description named graphs with a caller-supplied slice-quality graph.
/// `stage-source-load` uses this after scoring once so the same pass can also publish the
/// diagnostics HTML; tests keep a wrapper that scores and calls this helper directly.
///
/// This publication uses explicitly selected authored/import partitions. The
/// compiler independently borrows the native catalog; no duplicate compile-input
/// graph is materialized, carried or cached here.
pub(crate) fn build_self_description_dataset_with_quality(
    root: &Path,
    sources: &crate::stages::source_load::ParsedAuthoredSources,
    quality_assessment: &str,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    let authored = load_authored_default(root, sources)?;
    let base = canonical_authored_base(&authored)?;

    let imports = load_imports(root, sources)?;
    let metadata = load_metadata(root)?;
    // The authored slice catalog is discovered ONCE and shared by both manifest-derived
    // graphs: the ownership/dependency analysis (graph/slice-analysis) and the grounding
    // seam registry (graph/grounding-seams).
    let catalog = discover_slice_catalog(root)?;
    let slice_analysis = build_slice_analysis(&catalog, &authored)?;
    // graph/grounding-seams — the authored `gmeow:Seam` registry, re-projected losslessly.
    // A `manifest.ttl` never enters the composed fold, so this graph is the ONLY way the
    // closed set of sanctioned cross-grounding channels reaches `gmeow.gts`.
    let grounding_seams = build_grounding_seams(&catalog)?;
    let provenance_nt = build_provenance_projection(sources)?;
    // graph/provenance also carries the substrate reconciliation A-Box: one
    // gmeow:SubstrateComponent per external engine/library, a gmeow:PinClaim per (site,
    // component, dimension) read from build INPUTS (manifests, lockfile, linked
    // constants, shipped SUBSTRATE.txt stamps, prose), a gmeow:ReconciledPin per
    // (component, dimension) whose sites agree, and gmeow:embeds edges. Rides the
    // existing graph/provenance (the dogfooded build-provenance graph) rather than
    // minting a new named graph; the authored PinAgreement/PinCoverage constraints
    // reason over it so drift surfaces as a gmeow:Finding.
    let substrate_nt = crate::stages::substrate_graph::build_substrate_projection(root)?;
    // graph/quality-assessment — every slice scored against the ontology-resident rubric,
    // projected as `gmeow:QualityAssessment` observations. A per-slice sweep over the
    // authored slices (the natural sibling of the slice-analysis graph), built ONCE here
    // and read back by the presenter via `source_load_graph`. The producer re-emits the
    // per-slice `graph/slice-quality` N-Quads; `parse_into_graph` re-roots them into the
    // carrier's `graph/quality-assessment` label.
    let datasets: Vec<std::sync::Arc<purrdf::RdfDataset>> = vec![
        rooted_in_graph(&base, GRAPH_AUTHORED_DEFAULT)?,
        rooted_in_graph(&imports, GRAPH_IMPORTS)?,
        parse_into_graph(&metadata, "application/n-quads", GRAPH_METADATA)?,
        parse_into_graph(&slice_analysis, "application/n-quads", GRAPH_SLICE_ANALYSIS)?,
        parse_into_graph(
            &grounding_seams,
            "application/n-quads",
            GRAPH_GROUNDING_SEAMS,
        )?,
        parse_into_graph(
            quality_assessment.as_bytes(),
            "application/n-quads",
            GRAPH_QUALITY_ASSESSMENT,
        )?,
        parse_into_graph(
            provenance_nt.as_bytes(),
            "application/n-triples",
            crate::stages::provenance_graph::GRAPH_PROVENANCE,
        )?,
        // The substrate reconciliation A-Box folds into the SAME
        // graph/provenance named graph — no new graph is minted.
        parse_into_graph(
            substrate_nt.as_bytes(),
            "application/n-triples",
            crate::stages::provenance_graph::GRAPH_PROVENANCE,
        )?,
    ];
    let refs: Vec<&purrdf::RdfDataset> = datasets.iter().map(|d| d.as_ref()).collect();
    Ok(std::sync::Arc::new(purrdf::RdfDataset::union(&refs)?))
}

/// The `stage-source-load` product's carrier dataset (the authored base default graph
/// plus the self-description named graphs it attaches). HARD-fails if the edge is missing.
fn source_load_dataset(
    upstream: &BTreeMap<String, StageProduct>,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    Ok(upstream
        .get("stage-source-load")
        .ok_or_else(|| {
            stage_err("missing stage-source-load product for the self-description graphs")
        })?
        .dataset_arc())
}

/// Read one self-description graph off the `stage-source-load` product, re-rooted into
/// `graph_iri` (the presenter's read half of [`build_self_description_dataset`]). The
/// producer attached it canonical and rooted; this is a pure projection — no load, no
/// canonicalize.
fn source_load_graph(
    upstream: &BTreeMap<String, StageProduct>,
    graph_iri: &str,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    rooted_in_graph(
        &source_load_dataset(upstream)?.project_graph(Some(&purrdf::RdfTerm::iri(graph_iri)))?,
        graph_iri,
    )
}

/// Shared canonical-axiom reader projection; the compiler owns the mapping.
pub use gmeow_logic_compile::projections::reader_view::with_owl_rdfs_projection;

/// Read a first-class carrier named graph off its PRODUCER's attached dataset, re-rooted
/// into `graph_iri` (PIPELINE_SPINE §4 — the presenter is a pure keyed fold: it projects
/// the producer's already-parsed named graph, never re-parses the producer's byte
/// artifact). The producer attached it via `parse_into_graph`; this is the read half —
/// no parse. A missing producer HARD-fails (no-optionality).
///
/// `pub(crate)` (not module-private) because `docs_render`'s carrier-lane digests
/// (e.g. the per-term projection-loss join, B2) read a producer's named graph the
/// same way `assemble_carrier` does — one read helper, not a duplicate.
pub(crate) fn producer_graph(
    upstream: &BTreeMap<String, StageProduct>,
    stage: &str,
    graph_iri: &str,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    let product = upstream.get(stage).ok_or_else(|| {
        stage_err(&format!(
            "missing {stage} product for the <{graph_iri}> graph"
        ))
    })?;
    rooted_in_graph(
        &product
            .dataset()
            .project_graph(Some(&purrdf::RdfTerm::iri(graph_iri)))?,
        graph_iri,
    )
}

/// Composition ceilings for the snapshot carrier. The composite retains handles to
/// upstream products that are already resident and copies no quad, reifier or annotation
/// row. It does build auxiliary alias and reverse term maps for every source after the
/// first (on the order of 256 bytes per term of that source), and
/// [`CarrierParts::materialize`] rebuilds the composite on each call. Those costs follow
/// the ontology's size, so a fixed ceiling here would refuse a larger ontology for no
/// reason rather than bound a resource.
const CARRIER_VIEW_LIMITS: purrdf::ViewLimits = purrdf::ViewLimits {
    max_sources: usize::MAX,
    max_terms: usize::MAX,
    max_rows: usize::MAX,
    max_payload_bytes: usize::MAX,
    max_auxiliary_bytes: usize::MAX,
};

/// Whether `dataset` holds `graph_iri` as a named graph (populated or declaration-only).
fn holds_named_graph(dataset: &purrdf::RdfDataset, graph_iri: &str) -> bool {
    dataset
        .term_id_by_iri(graph_iri)
        .is_some_and(|graph| dataset.has_named_graph(graph))
}

/// Check that the promised graph owns the entire native dataset.
pub(super) fn require_rooted_graph(
    dataset: &purrdf::RdfDataset,
    stage: &str,
    graph_iri: &str,
) -> gmeow_errors::Result<()> {
    let invalid = |message| {
        gmeow_errors::Diag::of_kind(crate::error::StageFailed {
            stage: stage.to_owned(),
            message,
            cause: None,
        })
    };
    let graph = dataset
        .term_id_by_iri(graph_iri)
        .filter(|&graph| dataset.named_graphs().eq(std::iter::once(graph)))
        .ok_or_else(|| invalid(format!("must declare only <{graph_iri}>")))?;
    if dataset.quads().any(|quad| quad.g != Some(graph))
        || dataset
            .reifiers_with_graph()
            .any(|(_, _, owner)| owner != Some(graph))
        || dataset
            .annotations_with_graph()
            .any(|(_, _, _, owner)| owner != Some(graph))
    {
        return Err(invalid(format!("contains RDF rows outside <{graph_iri}>")));
    }
    Ok(())
}

/// Number of ordinary quads `dataset` asserts in the named graph `graph_iri`.
fn graph_quad_count(dataset: &purrdf::RdfDataset, graph_iri: &str) -> usize {
    dataset.term_id_by_iri(graph_iri).map_or(0, |graph| {
        purrdf::DatasetView::quads_for_pattern(
            dataset,
            None,
            None,
            None,
            purrdf::GraphMatch::Named(graph),
        )
        .count()
    })
}

/// Record one carrier part's size, so a run names every graph's contribution.
fn log_carrier_part(source: &str, placed_in: &str, quads: usize) {
    tracing::info!(
        target: "pipeline_phase", stage = "stage-snapshot",
        source, graph = placed_in, quads,
        "carrier part"
    );
}

/// Whether `dataset` asserts at least one ordinary quad in the named graph `graph_iri`.
fn graph_has_quads(dataset: &purrdf::RdfDataset, graph_iri: &str) -> bool {
    dataset.term_id_by_iri(graph_iri).is_some_and(|graph| {
        purrdf::DatasetView::quads_for_pattern(
            dataset,
            None,
            None,
            None,
            purrdf::GraphMatch::Named(graph),
        )
        .next()
        .is_some()
    })
}

/// The snapshot carrier's parts, held as composite sources over the producers' resident
/// datasets.
///
/// Each part is one producer graph selected and placed into its carrier graph,
/// a producer dataset that already occupies its sole declared carrier graph, or
/// a dataset this stage built itself. Selection
/// carries a graph's quads, reifier declarations, annotations and declaration exactly as
/// `project_graph` selects them, and named placement moves the whole selected surface
/// into the destination graph and declares it even when empty, exactly as
/// [`rooted_in_graph`] does. Every source is standardized apart
/// (`purrdf::ScopeBinding::Independent`), as `RdfDataset::union` standardizes each
/// input apart. No row is copied until [`CarrierParts::materialize`], which composes the
/// sources afresh on every call and builds the one owned dataset its caller needs.
struct CarrierParts<'a> {
    upstream: &'a BTreeMap<String, StageProduct>,
    producers: BTreeMap<String, std::sync::Arc<purrdf::CompositeDatasetView>>,
    sources: Vec<purrdf::CompositeSource>,
}

impl<'a> CarrierParts<'a> {
    fn new(upstream: &'a BTreeMap<String, StageProduct>) -> Self {
        Self {
            upstream,
            producers: BTreeMap::new(),
            sources: Vec::new(),
        }
    }

    fn producer_dataset(
        &self,
        stage: &str,
    ) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
        Ok(self
            .upstream
            .get(stage)
            .ok_or_else(|| stage_err(&format!("missing {stage} product for the snapshot carrier")))?
            .dataset_arc())
    }

    /// One producer's whole dataset as a single-source composite, built once per producer
    /// so every graph selected from it shares one view.
    fn producer_view(
        &mut self,
        stage: &str,
    ) -> Result<std::sync::Arc<purrdf::CompositeDatasetView>, gmeow_errors::Diag> {
        if let Some(view) = self.producers.get(stage) {
            return Ok(std::sync::Arc::clone(view));
        }
        let dataset = self.producer_dataset(stage)?;
        let view = std::sync::Arc::new(
            purrdf::CompositeDatasetView::new(vec![dataset], CARRIER_VIEW_LIMITS)
                .map_err(|e| stage_err(&format!("compose the {stage} carrier view: {e}")))?,
        );
        self.producers
            .insert(stage.to_owned(), std::sync::Arc::clone(&view));
        Ok(view)
    }

    /// Drop the cached per-producer selection views. Sources already pushed keep their own
    /// handles, so composition is unaffected.
    fn release_views(&mut self) {
        self.producers.clear();
    }

    /// Borrow a declared producer graph as a reusable source selection.
    fn select_graph_source(
        &mut self,
        stage: &str,
        graph_iri: &str,
    ) -> Result<purrdf::CompositeSource, gmeow_errors::Diag> {
        purrdf::CompositeSource::from_selection(
            self.producer_view(stage)?,
            [purrdf::TermValue::iri(graph_iri)],
            CARRIER_VIEW_LIMITS,
        )
        .map_err(|e| stage_err(&format!("select <{graph_iri}> off {stage}: {e}")))
    }

    fn place_graph_source(&mut self, source: purrdf::CompositeSource, placed_iri: &str) {
        self.sources
            .push(source.with_graph_placement(purrdf::GraphPlacement::Named(
                purrdf::TermValue::iri(placed_iri),
            )));
    }

    /// Select `graph_iri` off `stage`'s dataset and place it in `placed_iri`. A graph the
    /// producer does not hold contributes only the destination declaration, as the empty
    /// `project_graph` result re-rooted by [`rooted_in_graph`] did.
    fn push_graph_as(
        &mut self,
        stage: &str,
        graph_iri: &str,
        placed_iri: &str,
    ) -> Result<(), gmeow_errors::Diag> {
        let dataset = self.producer_dataset(stage)?;
        log_carrier_part(
            stage,
            placed_iri,
            graph_quad_count(dataset.as_ref(), graph_iri),
        );
        let source =
            if holds_named_graph(dataset.as_ref(), graph_iri) {
                self.select_graph_source(stage, graph_iri)?
            } else {
                purrdf::CompositeSource::new(RdfDatasetBuilder::new().freeze().map_err(|e| {
                    stage_err(&format!("freeze the empty <{placed_iri}> part: {e}"))
                })?)
            };
        self.place_graph_source(source, placed_iri);
        Ok(())
    }

    /// Select `graph_iri` off `stage`'s dataset into the carrier graph of the same name.
    fn push_graph(&mut self, stage: &str, graph_iri: &str) -> Result<(), gmeow_errors::Diag> {
        self.push_graph_as(stage, graph_iri, graph_iri)
    }

    /// Place a producer's entire single-graph dataset without building a selection index.
    fn push_rooted_graph(
        &mut self,
        stage: &str,
        graph_iri: &str,
    ) -> Result<(), gmeow_errors::Diag> {
        let dataset = self.producer_dataset(stage)?;
        require_rooted_graph(&dataset, stage, graph_iri)?;
        log_carrier_part(stage, graph_iri, dataset.quad_count());
        self.place_graph_source(purrdf::CompositeSource::new(dataset), graph_iri);
        Ok(())
    }

    /// Place every record of `dataset` into the carrier graph `placed_iri`.
    fn push_placed(&mut self, dataset: std::sync::Arc<purrdf::RdfDataset>, placed_iri: &str) {
        log_carrier_part("dataset", placed_iri, dataset.quad_count());
        self.place_graph_source(purrdf::CompositeSource::new(dataset), placed_iri);
    }

    /// Keep every record of `dataset` in the graph it already names.
    fn push_dataset(&mut self, dataset: std::sync::Arc<purrdf::RdfDataset>) {
        log_carrier_part("dataset", "(as carried)", dataset.quad_count());
        self.sources.push(purrdf::CompositeSource::new(dataset));
    }

    /// Parse `bytes` natively and place the parsed dataset into `graph_iri`.
    fn push_parsed(
        &mut self,
        bytes: &[u8],
        media_type: &str,
        graph_iri: &str,
    ) -> Result<(), gmeow_errors::Diag> {
        let parsed = parse_dataset(bytes, media_type, None)
            .map_err(|e| stage_err(&format!("parse <{graph_iri}>: {e}")))?;
        self.push_placed(parsed, graph_iri);
        Ok(())
    }

    /// Every part composed so far as one read-only view, with no row copied. It reads
    /// what [`Self::materialize`] would build from the same parts.
    fn view(&self) -> Result<purrdf::CompositeDatasetView, gmeow_errors::Diag> {
        purrdf::CompositeDatasetView::from_sources(self.sources.clone(), CARRIER_VIEW_LIMITS)
            .map_err(|e| stage_err(&format!("compose the snapshot carrier: {e}")))
    }

    /// Build the one owned dataset of every part composed so far.
    fn materialize(&self) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
        self.view()?
            .materialize()
            .map_err(|e| stage_err(&format!("materialize the snapshot carrier: {e}")))
    }
}

/// Certify the independently loaded report bytes and ledger before sharing the graph.
/// The report writer emits ordinary statements over IRIs and literals. Frozen rows
/// are distinct, so equal counts and indexed membership establish equality without
/// copying either graph's rows or term strings.
fn check_projection_report(
    bytes: &[u8],
    report_iri: &str,
    ledger: &purrdf::RdfDataset,
    ledger_graph: purrdf::TermId,
    ledger_rows: usize,
) -> Result<(), gmeow_errors::Diag> {
    let report = parse_dataset(bytes, "text/turtle", None)
        .map_err(|e| stage_err(&format!("parse <{report_iri}>: {e}")))?;
    if report.quad_count() != ledger_rows {
        return Err(stage_err(&format!(
            "projection report <{report_iri}> has {} rows, ledger <{GRAPH_PROJECTION_LEDGER}> has {ledger_rows}",
            report.quad_count()
        )));
    }
    if report.reifiers().next().is_some()
        || report.annotations().next().is_some()
        || ledger
            .reifiers_with_graph()
            .any(|(_, _, graph)| graph == Some(ledger_graph))
        || ledger
            .annotations_with_graph()
            .any(|(_, _, _, graph)| graph == Some(ledger_graph))
    {
        return Err(stage_err(&format!(
            "projection report <{report_iri}> and its native ledger require ordinary statements"
        )));
    }
    let lookup = |id| match report.resolve(id) {
        purrdf::TermRef::Iri(iri) => ledger.term_id_by_iri(iri),
        purrdf::TermRef::Literal {
            lexical,
            datatype,
            language,
            direction,
        } => {
            let purrdf::TermRef::Iri(datatype) = report.resolve(datatype) else {
                return None;
            };
            ledger.term_id_by_literal(lexical, datatype, language, direction)
        }
        purrdf::TermRef::Blank { .. } | purrdf::TermRef::Triple { .. } => None,
    };
    let matches = report.quads().all(|q| {
        let (Some(s), Some(p), Some(o)) = (lookup(q.s), lookup(q.p), lookup(q.o)) else {
            return false;
        };
        purrdf::DatasetView::quads_for_pattern(
            ledger,
            Some(s),
            Some(p),
            Some(o),
            purrdf::GraphMatch::Named(ledger_graph),
        )
        .next()
        .is_some()
    });
    if !matches {
        return Err(stage_err(&format!(
            "projection report <{report_iri}> differs from native ledger <{GRAPH_PROJECTION_LEDGER}>"
        )));
    }
    Ok(())
}

fn assemble_carrier(
    upstream: &BTreeMap<String, StageProduct>,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    // ── the self-description graphs ride in from stage-source-load's carrier ────
    // The presenter no longer loads or canonicalizes any source: the authored default,
    // imports, metadata, alignments, slice-analysis, and provenance
    // were all built ONCE at the parallel DAG root (`build_self_description_dataset`) and
    // are read here as pure selections. The authored default rides its own named graph;
    // projecting it with `project_graph` lands it back in the carrier's DEFAULT graph
    // (label dropped). That one projection also feeds the RDF-fanout attach class and the
    // gate-verdict rule below, so the authored default is projected once.
    let authored_default = std::sync::Arc::new(
        source_load_dataset(upstream)?
            .project_graph(Some(&purrdf::RdfTerm::iri(GRAPH_AUTHORED_DEFAULT)))?,
    );
    // The authored base and the RDF 1.2 statement layer are required content: an empty
    // one is a regressed read upstream, never a carrier to ship with empty graphs.
    if authored_default.quad_count() == 0 {
        return Err(stage_err(
            "the stage-source-load authored base graph is empty; the snapshot carrier \
             requires the authored ontology (check the slice module reads)",
        ));
    }
    let mut parts = CarrierParts::new(upstream);
    let statements = parts.producer_dataset("stage-statements")?;
    if statements.quad_count() == 0 {
        return Err(stage_err(
            "the stage-statements product carries an empty RDF 1.2 statement layer; the \
             snapshot carrier requires it (check the dsl/statements reads)",
        ));
    }
    // The OWL/RDFS reader projection is a GMEOW transform yielding a new dataset, so the
    // base is the one part this stage builds rather than selects.
    parts.push_dataset(with_owl_rdfs_projection(&authored_default)?);
    // ── the first-class carrier graphs ride in from their producers' datasets ───
    // Each is selected off the PRODUCER's attached named graph (a pure keyed fold), NOT
    // re-parsed from the producer's byte artifact (PIPELINE_SPINE §4 — the presenter
    // parses nothing). The statement layer is the producer's dataset (the parse of the
    // RDF-1.2 artifact, carried default-graph-only) placed WHOLE into graph/statements:
    // its reifier and annotation side-tables are standpoint-scoped, so every record moves
    // with the layer.
    parts.push_placed(statements, GRAPH_STATEMENTS);
    // The self-description graphs are selected (not re-loaded) off stage-source-load.
    parts.push_graph("stage-source-load", GRAPH_IMPORTS)?;
    parts.push_graph("stage-source-load", GRAPH_METADATA)?;
    // graph/alignments is a projection of the compiled SSSOM, so it rides off the
    // fresh stage-mappings product (not source-load's stale disk read).
    parts.push_graph("stage-mappings", GRAPH_ALIGNMENTS)?;
    parts.push_graph("stage-source-load", GRAPH_SLICE_ANALYSIS)?;
    // graph/grounding-seams — the authored `gmeow:Seam` registry (the closed set of
    // sanctioned cross-grounding reference channels), read off the stage-source-load
    // product's attached graph (a pure keyed fold, PIPELINE_SPINE §4). Bundle-internal
    // like graph/norm-claims: it carries no committed `generated/` file, so it maps to
    // no reconstruction rep, and it stays OUT of the reasoned object-level EDB.
    parts.push_graph("stage-source-load", GRAPH_GROUNDING_SEAMS)?;
    parts.push_graph("stage-verify-attestation", GRAPH_VERIFY)?;
    parts.push_graph(
        "stage-source-load",
        crate::stages::provenance_graph::GRAPH_PROVENANCE,
    )?;
    parts.push_rooted_graph("stage-docs-render", GRAPH_DOCUMENTATION)?;
    // graph/diagnostics ← SHACL diagnostics (stage-validate) ∪ logic-compile diagnostics
    // (stage-compile-logic) ∪ chase certificates (stage-reason) ∪ schema-export
    // diagnostics, each selected off its producer's attached graph.
    for stage in [
        "stage-validate",
        "stage-compile-logic",
        "stage-reason",
        "stage-export-json-schema",
    ] {
        parts.push_graph(stage, GRAPH_DIAGNOSTICS)?;
    }
    // graph/norm-claims — the advisory dual-projection's materialised
    // ComplianceAssessment claim graph (D4), read off stage-validate's attached
    // graph the same way graph/diagnostics is (a pure keyed fold).
    parts.push_graph("stage-validate", GRAPH_NORM_CLAIMS)?;
    // graph/substrate-sbom — the substrate reconciliation A-Box projected through the
    // compiled `spdx.rq`, read off stage-mappings' attached graph (a
    // pure keyed fold, PIPELINE_SPINE §4). It flattens into the bundle base graph so
    // `gmeow project --profile spdx` returns the substrate packages; bundle-internal,
    // so `assemble_object_level_edb` never selects it.
    parts.push_graph("stage-mappings", GRAPH_SUBSTRATE_SBOM)?;
    let mappings = upstream
        .get("stage-mappings")
        .ok_or_else(|| stage_err("missing stage-mappings product for projection graphs"))?;
    let ledger = mappings.dataset();
    let ledger_graph = ledger
        .term_id_by_iri(GRAPH_PROJECTION_LEDGER)
        .filter(|&graph| ledger.has_named_graph(graph))
        .ok_or_else(|| stage_err("missing projection ledger graph in stage-mappings"))?;
    let ledger_rows = graph_quad_count(ledger, GRAPH_PROJECTION_LEDGER);
    let ledger_source = parts.select_graph_source("stage-mappings", GRAPH_PROJECTION_LEDGER)?;
    log_carrier_part("stage-mappings", GRAPH_PROJECTION_LEDGER, ledger_rows);
    parts.place_graph_source(ledger_source.clone(), GRAPH_PROJECTION_LEDGER);
    for graph_iri in [
        GRAPH_LANG_TRANSLATION_CORPUS,
        GRAPH_LANG_FORM_CORPUS,
        GRAPH_LANG_PROJECTION_CORPUS,
        GRAPH_LANG_LOWERING_CORPUS,
        GRAPH_LANG_DOCS_RENDERING_CORPUS,
        GRAPH_LANG_GLOSSARY_CORPUS,
    ] {
        parts.push_graph("stage-mappings", graph_iri)?;
    }
    // graph/correspondence-laws and its on-disk projection: the SAME triples placed into
    // their `graph/fanout/<path>` reconstruction graph so the superset gate folds them to
    // `generated/logic/gmeow.correspondence-laws.nt` (PIPELINE_SPINE §5 — RDF travels as
    // RDF, so the discharged `logic:SectionLaw` claims land in `generated/` too). The base
    // `graph/correspondence-laws` copy still serves the up-projection gates (single corpus,
    // two reconstruction roles — the diagnostics `.nq` follow the same twin-graph pattern).
    parts.push_graph("stage-mappings", GRAPH_CORRESPONDENCE_LAWS)?;
    parts.push_graph_as(
        "stage-mappings",
        GRAPH_CORRESPONDENCE_LAWS,
        &crate::stages::superset::rdf_fanout_graph_iri(CORRESPONDENCE_LAWS_PATH)
            .ok_or_else(|| stage_err("correspondence-laws fanout path is not an RDF path"))?,
    )?;
    // graph/quality-assessment — the per-slice `gmeow:QualityAssessment` corpus, read off
    // the stage-source-load product's attached graph (a pure keyed fold, PIPELINE_SPINE §4;
    // it was scored + attached ONCE at the DAG root). The base graph ships as a queryable
    // bundle graph; its fanout twin places the SAME triples into their `graph/fanout/<path>`
    // reconstruction graph so the superset gate folds them to
    // `generated/quality/gmeow.quality-assessment.nt`.
    parts.push_graph("stage-source-load", GRAPH_QUALITY_ASSESSMENT)?;
    parts.push_graph_as(
        "stage-source-load",
        GRAPH_QUALITY_ASSESSMENT,
        &crate::stages::superset::rdf_fanout_graph_iri(QUALITY_ASSESSMENT_PATH)
            .ok_or_else(|| stage_err("quality-assessment fanout path is not an RDF path"))?,
    )?;
    // graph/authoring-briefs — the per-slice `gmeow:AuthoringPacket` corpus, read off the
    // DEDICATED stage-slice-brief producer's attached graph (a pure keyed fold,
    // PIPELINE_SPINE §4). Its fanout twin places the SAME triples into their
    // `graph/fanout/<path>` reconstruction graph so the superset gate folds them to
    // `generated/briefs/authoring-packets.nt`.
    parts.push_graph("stage-slice-brief", GRAPH_AUTHORING_BRIEFS)?;
    parts.push_graph_as(
        "stage-slice-brief",
        GRAPH_AUTHORING_BRIEFS,
        &crate::stages::superset::rdf_fanout_graph_iri(AUTHORING_BRIEFS_PATH)
            .ok_or_else(|| stage_err("authoring-briefs fanout path is not an RDF path"))?,
    )?;
    // graph/math-producers/<name> — the ten `math:` producers' (five flagship producers —
    // one of which, r_lift, IS an executable lift — the probability-model seam, p-value
    // tri-slice, and Clifford producers, and the ONNX / proof lifts) deterministic
    // RDF graphs, each selected off the `stage-math-producers` product's attached named
    // graph (a pure keyed fold, PIPELINE_SPINE §4) and folded into gmeow.gts (Design A —
    // the producer output ships in the bundle). Bundle-internal, like the `lang:` corpus
    // graphs: they carry no committed `generated/` file, so they map to no reconstruction
    // rep (no orphan), and `assemble_object_level_edb` never selects them.
    for graph_iri in MATH_PRODUCER_GRAPHS {
        parts.push_graph("stage-math-producers", graph_iri)?;
    }
    // graph/examples — EVERY slice's authored positive-demonstrator ABox corpus (every
    // slices/<group>/<slice>/examples/*.ttl file), read off the `stage-source-load`
    // product's attached named graph. UNLIKE the producer graphs above, this one IS
    // admitted to the object-level reasoning EDB (see `assemble_object_level_edb`), so it
    // ships here both as a queryable bundle graph AND as reasoned-closure input: every
    // reasoned-graph gate — the expression-identity gate
    // (`gmeow_logic::math_expression::check_math_expression_findings`) among them — has a
    // real witness to decide over the shipped bundle instead of running vacuously.
    parts.push_graph(
        "stage-source-load",
        gmeow_logic::reasoning_graphs::GRAPH_EXAMPLES,
    )?;
    // The three code-authored termination-class worlds are direct object-level EDB
    // inputs to stage-reason. Ship those exact worlds too: the repo-free
    // `snapshot_reasoning_edb` projection must reconstruct the byte-identical EDB the
    // producer reasoned over, including the 62 demonstrator quads.
    for world in termination_demonstrator_graphs()? {
        parts.push_dataset(world);
    }
    // Every compile-logic graph the bundle ships, including the meta-level correspondence
    // program and its digest-pinned handle backing graph.
    for graph_iri in crate::stages::compile_logic::CARRIER_GRAPHS {
        parts.push_graph("stage-compile-logic", graph_iri)?;
    }
    parts.push_graph("stage-reason", gmeow_logic::result_rdf::GRAPH_REASONING)?;
    // graph/goal-directed ← the native proof-carrying backward engine's checked answers +
    // proof derivations, read off the stage-goal-directed product's attached named graph and
    // folded into gmeow.gts (dual carriage, exactly like graph/reasoning). This is the fold
    // that makes the backward engine non-dark: without this explicit selection the stage's
    // graph would never reach the terminal bundle. Bundle-internal (no committed byte
    // artifact) and excluded from the object-level EDB.
    parts.push_graph(
        "stage-goal-directed",
        crate::stages::goal_directed::GRAPH_GOAL_DIRECTED,
    )?;
    // graph/gmn-training-corpus ← the rejection-sampled, proof-carrying GMN training corpus
    // (and its typed rejections), read off the stage-gmn-training-corpus product's attached
    // named graph and folded into gmeow.gts (dual carriage, exactly like graph/goal-directed).
    // Bundle-internal (no committed byte artifact), and `assemble_object_level_edb` never
    // selects it.
    parts.push_graph(
        "stage-gmn-training-corpus",
        crate::stages::gmn_training_corpus::GRAPH_GMN_TRAINING_CORPUS,
    )?;
    // graph/conformance is folded only when it asserts a quad (an all-agree corpus has none).
    if graph_has_quads(
        parts.producer_dataset("stage-conformance")?.as_ref(),
        GRAPH_CONFORMANCE,
    ) {
        parts.push_graph("stage-conformance", GRAPH_CONFORMANCE)?;
    }
    // graph/projections/<name>.edoal ← each committed EDOAL projection, one named
    // graph per file. EDOAL renders through the canonical-Turtle serializer, so the
    // fold of its named graph reproduces the committed bytes exactly (superset law).
    // The authored gmeow:fanoutExtracts inventory classifies the remaining
    // mappings RDF fanout members. The report has its own required read below.
    let rdf_fanout_classes =
        crate::stages::superset::RdfFanoutClasses::from_source(&authored_default)?;
    let mut mapping_artifacts = mappings.artifact_refs()?;
    let report_path = crate::stages::compile_logic::PROJECTION_REPORT_PATH;
    let report = mappings.artifact(report_path).ok_or_else(|| {
        stage_err(&format!(
            "missing {report_path} in stage-mappings for RDF fanout"
        ))
    })?;
    let report_iri = crate::stages::superset::rdf_fanout_graph_iri(report_path)
        .ok_or_else(|| stage_err(&format!("non-RDF projection report path: {report_path}")))?;
    // The required report read supplies the same sorted mapping slot as the bulk lane.
    mapping_artifacts.insert(report_path, report);
    for (path, bytes) in mapping_artifacts {
        if path == report_path {
            check_projection_report(bytes, &report_iri, ledger, ledger_graph, ledger_rows)?;
            log_carrier_part("stage-mappings", &report_iri, ledger_rows);
            parts.place_graph_source(ledger_source.clone(), &report_iri);
        } else if let Some(iri) = crate::stages::superset::edoal_projection_graph_iri(path) {
            parts.push_parsed(bytes, "text/turtle", &iri)?;
        } else if rdf_fanout_classes.contains(path)
            && let Some(iri) = crate::stages::superset::rdf_fanout_graph_iri(path)
        {
            // The non-EDOAL RDF projections (core-prefixes / functions.fno /
            // list-functions) emitted canonically by the mappings stage.
            parts.push_parsed(bytes, "text/turtle", &iri)?;
        }
    }
    // graph/fanout/<path> ← every other RDF generated/ file, one named graph per file,
    // recomputed from THIS run's source. Each producing stage emits the committed file
    // as the canonical fold of these triples, so the superset gate reconstructs them
    // byte-for-byte (PIPELINE_SPINE §5; RDF travels as RDF, never a blob).
    let fanout = crate::node::measure_stage_phase("stage-snapshot", "collect-rdf-fanout", || {
        rdf_fanout_members(upstream)
    })?;
    crate::node::measure_stage_phase(
        "stage-snapshot",
        "parse-rdf-fanout",
        || -> Result<(), gmeow_errors::Diag> {
            for (path, bytes) in fanout {
                let iri = crate::stages::superset::rdf_fanout_graph_iri(path).ok_or_else(|| {
                    stage_err(&format!("non-RDF path in rdf_fanout_members: {path}"))
                })?;
                let media_type = if path.ends_with(".nt") {
                    "application/n-triples"
                } else if path.ends_with(".nq") {
                    "application/n-quads"
                } else {
                    "text/turtle"
                };
                parts.push_parsed(bytes, media_type, &iri)?;
            }
            Ok(())
        },
    )?;
    // The gate-verdict query below reads the composed parts as a view, so no owned
    // carrier is built only to be queried and then rebuilt with the verdicts.
    let composed =
        crate::node::measure_stage_phase("stage-snapshot", "compose-carrier-view", || {
            parts.view()
        })?;

    // Reasoner-derived gate verdicts (logic:ruleGateFatalVerdict). The reason stage's
    // object-level EDB EXCLUDES the report graphs by construction, so reason_all never
    // materializes gmeow:findingGateVerdict for the shipped findings — an up-set finding
    // (Error / blocking category / Binding) rides the bundle missing its verdict and
    // gmeow:GateFatalUpsetShape fires under the authored-source `make validate` /
    // stage-validate SHACL pass. Run the AUTHORED rule (via the
    // native chase, never the Rust gate() morphism) over the COMPLETE composed bundle —
    // where every finding-bearing graph AND the rule + gmeow:categoryBlocking wiring are
    // assembled — and fold the derived verdicts into graph/diagnostics, so the shipped
    // gmeow.gts carries the ontology's entailment and the SHACL up-set shape agrees. The
    // rule + wiring are read from the authored stage-source-load base graph, never re-typed.
    let gate = crate::stages::gate_verdict::GateProgram::from_program(
        compiled_logic_program(upstream)?,
        &authored_default,
    )?
    .ok_or_else(|| stage_err("snapshot requires the authored findingGateVerdict rule"))?;
    let verdicts =
        crate::node::measure_stage_phase("stage-snapshot", "derive-finding-gate-verdicts", || {
            gate.derived_verdict_dataset(&composed, GRAPH_DIAGNOSTICS)
        })
        .map_err(|e| stage_err(&format!("derive gate verdicts over the bundle: {e}")))?;
    // The gate program, the authored default and the per-producer selection views have
    // served their purpose; release them before the carrier-sized phases below.
    drop(gate);
    drop(authored_default);
    drop(composed);
    parts.release_views();
    // Verdicts join the same ordered parts before coherence is assessed. The final
    // certified carrier is the only owned carrier this assembly materializes.
    if verdicts.quad_count() != 0 {
        parts.push_dataset(verdicts);
    }

    // Fold the SCOPED COHERENCE CERTIFICATE into the terminal bundle (graph/attestations),
    // so EVERY gmeow.gts carries a budget-free, proof-carrying coherence attestation the
    // consumer reads directly — never recomputed per call (R6). The certificate is
    // computed ONCE here, over the fully-composed carrier, reusing stage-reason's single
    // reasoning pass (no second reason) and the ONE `build_coherence_outcome` construction
    // the release lane also uses.
    fold_coherence_certificate(parts, upstream)
}

/// Parse the three code-authored termination-class worlds through one shared boundary.
/// Both the reason-stage EDB and the shipped snapshot call this helper, preventing the
/// producer and the repo-free EDB reconstruction from drifting apart again.
fn termination_demonstrator_graphs()
-> Result<Vec<std::sync::Arc<purrdf::RdfDataset>>, gmeow_errors::Diag> {
    gmeow_logic::termination_demonstrators::termination_ladder_demonstrators()
        .into_iter()
        .map(|(graph, turtle)| parse_into_graph(turtle.as_bytes(), "text/turtle", graph))
        .collect()
}

/// Log the size of an owned carrier after the phase that built it, so a run names the
/// phase in which resident memory grows.
fn log_carrier_size(phase: &str, carrier: &purrdf::RdfDataset) {
    let process = crate::memory_record::ProcessMemory::sample();
    tracing::info!(
        target: "pipeline_phase", stage = "stage-snapshot", phase,
        carrier_quads = carrier.quad_count(),
        carrier_terms = carrier.term_count(),
        rss_kib = process.rss_kib,
        peak_rss_kib = process.peak_rss_kib,
        "owned carrier size"
    );
}

/// Rows one named graph holds in the owned carrier.
#[derive(Default, Clone, Copy)]
struct CarrierGraphRows {
    quads: usize,
    reifiers: usize,
    annotations: usize,
}

/// Log the rows every graph of the owned carrier holds, one event per graph.
///
/// This reads the carrier the terminal serializes, so its table is the authoritative
/// attribution of the carrier's size: it counts rows after composition, including rows
/// contributed by parts that name no graph themselves (the OWL/RDFS base projection,
/// the termination demonstrator worlds, the gate verdicts and the coherence
/// certificate). Reifier and annotation rows are counted beside ordinary quads because
/// the flat canonical form serializes all three. A declared graph with no rows appears
/// with zero counts.
fn log_carrier_graph_table(carrier: &purrdf::RdfDataset) {
    if !tracing::enabled!(target: "pipeline_phase", tracing::Level::INFO) {
        return;
    }
    let mut named: Vec<(String, CarrierGraphRows)> = count_carrier_graph_rows(carrier)
        .into_iter()
        .map(|(graph, rows)| (carrier_graph_label(carrier, graph), rows))
        .collect();
    named.sort_by(|left, right| left.0.cmp(&right.0));
    let mut total = CarrierGraphRows::default();
    for (graph, rows) in &named {
        tracing::info!(
            target: "pipeline_phase", stage = "stage-snapshot", phase = "carrier-graph-table",
            graph = graph.as_str(),
            quads = rows.quads, reifiers = rows.reifiers, annotations = rows.annotations,
            "carrier graph rows"
        );
        total.quads += rows.quads;
        total.reifiers += rows.reifiers;
        total.annotations += rows.annotations;
    }
    tracing::info!(
        target: "pipeline_phase", stage = "stage-snapshot", phase = "carrier-graph-table",
        graphs = named.len(),
        quads = total.quads, reifiers = total.reifiers, annotations = total.annotations,
        carrier_quads = carrier.quad_count(),
        "carrier graph rows total"
    );
}

/// Count the rows each graph of the owned carrier holds, keyed by the graph's interned
/// identity (`None` is the default graph). A declared graph with no rows is present with
/// zero counts, and two distinct graph terms are two entries even when their labels match.
fn count_carrier_graph_rows(
    carrier: &purrdf::RdfDataset,
) -> BTreeMap<Option<purrdf::TermId>, CarrierGraphRows> {
    let mut table: BTreeMap<Option<purrdf::TermId>, CarrierGraphRows> = BTreeMap::new();
    for graph in carrier.named_graphs() {
        table.entry(Some(graph)).or_default();
    }
    for quad in carrier.quads() {
        table.entry(quad.g).or_default().quads += 1;
    }
    for (_, _, graph) in carrier.reifiers_with_graph() {
        table.entry(graph).or_default().reifiers += 1;
    }
    for (_, _, _, graph) in carrier.annotations_with_graph() {
        table.entry(graph).or_default().annotations += 1;
    }
    table
}

/// The display name of a graph: its IRI, or a fixed placeholder for the default graph and
/// for a graph name that is not an IRI.
fn carrier_graph_label(carrier: &purrdf::RdfDataset, graph: Option<purrdf::TermId>) -> String {
    const DEFAULT_GRAPH: &str = "(default graph)";
    const NON_IRI_GRAPH: &str = "(non-IRI graph)";
    match graph.map(|id| carrier.resolve(id)) {
        None => DEFAULT_GRAPH.to_owned(),
        Some(purrdf::TermRef::Iri(iri)) => iri.to_owned(),
        Some(_) => NON_IRI_GRAPH.to_owned(),
    }
}

/// The INJECTED issue timestamp the terminal coherence certificate carries. The
/// regenerate pipeline never samples a clock (the bundle must be byte-stable run to run —
/// the parity gate), so the certificate's `logic:checkIssuedAt` is pinned to the Unix
/// epoch, the SAME reproducible-build sentinel the packed-archive members zero their mtime
/// to. It is an injected constant, not a degraded fallback: a build-time coherence proof
/// over content-addressed bytes has no meaningful wall-clock instant.
const COHERENCE_ISSUED_AT: &str = "1970-01-01T00:00:00Z";

/// Fold the scoped coherence certificate over the fully-composed carrier into its
/// `graph/attestations` named graph, reusing `stage-reason`'s single reasoning pass.
///
/// The certificate's bundle identity is the content digest of the composed carrier BEFORE
/// the certificate graph is added (the certificate cannot hash the bytes it becomes part
/// of — the same pre-fold-hash discipline the release lane uses). The
/// [`crate::stages::release::build_coherence_outcome`] construction is shared, fed the
/// reused reasoning result and this carrier's identity. A REFUSED outcome (a forbidden
/// integrity violation) HARD-FAILS: an incoherent bundle must never ship a coherence
/// artifact (no-optionality / fail-closed). A certificate or the strictly-weaker
/// attestation folds as `graph/attestations` — always present, so the consumer read tool
/// never needs a recompute path.
fn fold_coherence_certificate(
    mut parts: CarrierParts<'_>,
    upstream: &BTreeMap<String, StageProduct>,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    // Reuse stage-reason's single reasoning pass (the typed Reasoning handle), never a
    // second reason over the carrier — the razor (PIPELINE_SPINE §3.2): reason once.
    let reason = upstream
        .get("stage-reason")
        .ok_or_else(|| stage_err("missing stage-reason product for the coherence certificate"))?;
    let reason_entry = reason
        .handle(gmeow_logic::result_rdf::GRAPH_REASONING)
        .ok_or_else(|| stage_err("stage-reason product carries no Reasoning handle"))?;
    let crate::bundle::PipelineHandle::Reasoning(result) = &reason_entry.payload else {
        return Err(stage_err(
            "stage-reason handle for graph/reasoning is not the Reasoning arm",
        ));
    };
    let composed = crate::node::measure_stage_phase(
        "stage-snapshot",
        "compose-coherence-carrier-view",
        || parts.view(),
    )?;

    // Hash the flat RDFC document for the certificate without retaining the document.
    let (bundle_hash, canonical_bytes) = crate::node::measure_stage_phase(
        "stage-snapshot",
        "canonicalize-coherence-carrier",
        || flat_rdfc_digest(&composed, "the coherence carrier"),
    )?;
    tracing::info!(
        target: "pipeline_phase", stage = "stage-snapshot",
        retained_source_rows = composed.stats().retained_rows,
        canonical_bytes,
        "coherence input size"
    );

    // `build_coherence_outcome` renders the carrier's quads once per graph for the axiom
    // hashes; it holds only one graph's text at a time.
    let outcome =
        crate::node::measure_stage_phase("stage-snapshot", "assess-coherence-certificate", || {
            crate::stages::release::build_coherence_outcome(
                &composed,
                result.as_ref(),
                bundle_hash,
                COHERENCE_ISSUED_AT,
            )
        })?;
    tracing::info!(
        target: "pipeline_phase", stage = "stage-snapshot",
        "coherence outcome assessed; releasing the verdict-bearing carrier view next"
    );
    if outcome.is_refused() {
        return Err(stage_err(
            "coherence certificate: the assembled bundle carries a forbidden integrity \
             violation; an incoherent bundle must not ship a coherence artifact",
        ));
    }
    let nquads = outcome.to_nquads(crate::stages::release::GRAPH_ATTESTATIONS);
    // A non-refused outcome always serializes (a certificate or the weaker attestation);
    // an empty projection here would mean the gate above failed to catch a refusal.
    if nquads.is_empty() {
        return Err(stage_err(
            "coherence certificate: a non-refused outcome projected no quads (internal invariant)",
        ));
    }
    let cert = parse_dataset(nquads.as_bytes(), "application/n-quads", None)
        .map_err(|e| stage_err(&format!("parse coherence certificate quads: {e}")))?;
    // The certificate joins the same ordered composition it certifies. Release the
    // pre-certificate view before building the only owned carrier.
    drop(composed);
    parts.push_dataset(cert);
    let certified = crate::node::measure_stage_phase(
        "stage-snapshot",
        "materialize-certified-carrier",
        || parts.materialize(),
    )?;
    log_carrier_size("materialize-certified-carrier", &certified);
    log_carrier_graph_table(&certified);
    Ok(certified)
}

/// Borrow the remaining committed RDF artifacts through snapshot parsing.
/// The sorted map supplies one reconstruction graph per committed path.
fn rdf_fanout_members(
    upstream: &BTreeMap<String, StageProduct>,
) -> Result<BTreeMap<&str, &[u8]>, gmeow_errors::Diag> {
    let mut out = BTreeMap::new();
    for stage in [
        "stage-math-producers",
        "stage-export-profiles",
        "stage-export-research-objects",
        "stage-export-evals",
        "stage-export-glossary",
        "stage-export-skos-surface",
    ] {
        let producer = upstream.get(stage).ok_or_else(|| {
            stage_err(&format!("missing {stage} product for the fanout presenter"))
        })?;
        let artifacts = producer.artifact_refs()?;
        if stage == "stage-export-profiles" {
            // Every profile output must be accepted by the downstream RDF parser.
            out.extend(artifacts);
        } else {
            out.extend(
                artifacts
                    .into_iter()
                    .filter(|(path, _)| is_rdf_member(path)),
            );
        }
    }
    // gufo.ttl — the gUFO bridge projection, from the sink-consumed compile-logic
    // product (already emitted canonically).
    let gufo = upstream
        .get("stage-compile-logic")
        .and_then(|p| p.artifact(crate::stages::compile_logic::GUFO_PATH))
        .ok_or_else(|| stage_err("missing generated/foundation/gufo.ttl in stage-compile-logic"))?;
    out.insert(crate::stages::compile_logic::GUFO_PATH, gufo);

    // The relational-core and correspondence N-Triples programs from compile-logic.
    for (stage, path) in [
        (
            "stage-compile-logic",
            crate::stages::compile_logic::RELATIONAL_CORE_PATH,
        ),
        (
            "stage-compile-logic",
            crate::stages::compile_logic::CORRESPONDENCE_PATH,
        ),
        // diagnostics `.nq` — one named graph per file (validate SHACL ∪ compile-logic),
        // each re-rooted into its own fanout container; the gate restamps back to the
        // shared `graph/diagnostics` label on fold.
        ("stage-validate", crate::stages::validate::SHACL_RDF_PATH),
        (
            "stage-compile-logic",
            crate::stages::compile_logic::DIAG_RDF_PATH,
        ),
        // The generated constraint catalog `.nq` — its own fanout named graph,
        // reconstructed byte-for-byte by the superset gate.
        (
            "stage-constraint-catalog",
            crate::stages::constraint_catalog::CONSTRAINT_CATALOG_RDF_PATH,
        ),
        // The generated term content manifest `.nq` — its own fanout named graph,
        // reconstructed byte-for-byte by the superset gate.
        (
            "stage-term-manifest",
            crate::stages::term_manifest::TERM_MANIFEST_RDF_PATH,
        ),
    ] {
        let bytes = upstream
            .get(stage)
            .and_then(|p| p.artifact(path))
            .ok_or_else(|| stage_err(&format!("missing {path} in {stage} for RDF fanout")))?;
        out.insert(path, bytes);
    }
    Ok(out)
}

/// Assemble the OBJECT-LEVEL reasoned EDB: the authored default graph plus the
/// statement / import / logic / relational-core / example / demonstrator worlds, in the
/// EXACT graph layout [`assemble_carrier`] uses (so the reasoned closure's worlds
/// match the bundle's). The shipped `graph/correspondence` graph stays meta-level and
/// is deliberately absent: its source/target endpoints describe mappings rather than
/// ontology axioms.
///
/// The meta/report graphs (metadata, slice-analysis, verify, documentation,
/// diagnostics, conformance, projection-ledger, provenance) are EXCLUDED: they assert
/// no object-level axioms, so they contribute zero inferences — reasoning over the
/// full fold vs this projection is isomorphic up to renaming of the content-addressed
/// Skolem witnesses. Excluding them makes the closure (and its witness IRIs) a
/// function of the ontology alone, not of its self-description. This is the single
/// EDB the sole `stage-reason` pass reasons over; it depends on the
/// `stage-statements`, `stage-compile-logic` and `stage-source-load` products (the latter
/// supplying the authored / imports self-description graphs AND every slice's authored
/// positive-demonstrator ABox corpus — see
/// [`gmeow_logic::reasoning_graphs::GRAPH_EXAMPLES`]) — never on mapping/
/// correspondence projections or the snapshot, so reasoning need not wait on either.
/// `stage-reason` consumes exactly those three producers (see `run.rs`). Explicit
/// recorded-input consumers use this same assembly instead of copying its world
/// selection or invoking the pipeline to recreate a missing contribution.
///
/// # Errors
/// Rejects missing producer contributions, invalid native graphs and failed projections.
pub fn assemble_object_level_edb(
    upstream: &BTreeMap<String, StageProduct>,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    // The authored default and imports are read (not re-loaded) off stage-source-load —
    // the same self-description graphs the presenter folds — so the reasoned closure's
    // worlds match the bundle's by construction, with ONE load. Mapping and
    // correspondence graphs are shipped by the presenter but stay meta-level, so no
    // external endpoint IRI can be mistaken for an authored object-level construct.
    let base = with_owl_rdfs_projection(
        &source_load_dataset(upstream)?
            .project_graph(Some(&purrdf::RdfTerm::iri(GRAPH_AUTHORED_DEFAULT)))?,
    )?;
    let statements = upstream
        .get("stage-statements")
        .ok_or_else(|| stage_err("missing statements RDF 1.2 carrier"))?;

    let mut datasets: Vec<std::sync::Arc<purrdf::RdfDataset>> = vec![
        base,
        rooted_in_graph(statements.dataset(), GRAPH_STATEMENTS)?,
        source_load_graph(upstream, GRAPH_IMPORTS)?,
        // EVERY slice's positive-demonstrator ABox — the authored worked examples under
        // `slices/<group>/<slice>/examples/` — admitted to object-level reasoning so each
        // reasoned-graph gate has a real witness to decide over the shipped bundle.
        source_load_graph(upstream, gmeow_logic::reasoning_graphs::GRAPH_EXAMPLES)?,
    ];
    datasets.extend(compile_logic_object_graphs(upstream)?);
    // The termination-class ladder demonstrators: one general existential program per
    // broader chase-termination class, each rooted into its own reasoning world so its
    // per-world certificate ships into `gmeow.gts` (the reasoner dogfooding its full
    // termination-certification power into the deliverable).
    datasets.extend(termination_demonstrator_graphs()?);
    let refs: Vec<&purrdf::RdfDataset> = datasets.iter().map(|d| d.as_ref()).collect();
    // Exclude any inline `logic:GroundingCorrespondence` records (authored in an object-level
    // graph body) exactly as the snapshot twin `project_object_level_edb` does, so the shipped
    // reasoned closure and a consumer's fresh re-derivation cannot drift: a correspondence is
    // meta-level, re-projected into `graph/correspondence-laws`, never an object-level construct.
    let unioned = purrdf::RdfDataset::union(&refs)?;
    let unioned = gmeow_logic::reasoning_graphs::exclude_grounding_correspondences(&unioned)?;
    without_recovery_case_envelopes(unioned.as_ref())
}

/// Remove correspondence-owned recovery evidence from an otherwise object-level dataset —
/// a thin re-export of
/// [`gmeow_logic::reasoning_graphs::without_recovery_case_envelopes`], the SHARED
/// authority [`snapshot_reasoning_edb`] (via
/// [`gmeow_logic::reasoning_graphs::project_object_level_edb`]) and `crates/validate`'s
/// deep-semantic pass also delegate to.
fn without_recovery_case_envelopes(
    dataset: &purrdf::RdfDataset,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    gmeow_logic::reasoning_graphs::without_recovery_case_envelopes(dataset)
}

/// Project a shipped snapshot back to the exact object-level EDB admitted by
/// [`assemble_object_level_edb`]. The authored default graph remains default-world;
/// statement/import/logic/relational-core/examples worlds retain their graph
/// names. Every mapping, correspondence, report, documentation, and fanout graph is
/// excluded.
///
/// This is the single snapshot-reader boundary used by the maintainer reasoning CLI —
/// a thin re-export of [`gmeow_logic::reasoning_graphs::project_object_level_edb`], the
/// SHARED authority `crates/validate`'s `validate --deep` / `verify --deep` deep-
/// semantic pass also delegates to, so neither caller can silently drift from the
/// other's notion of "object-level". Keeping the boundary in `gmeow_logic` (rather than
/// duplicated here) prevents `--fresh`, `reason-verify`, and the CLI deep pass from
/// ever disagreeing about how much of the shipped ontology they reason over.
pub fn snapshot_reasoning_edb(
    snapshot: &purrdf::RdfDataset,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    gmeow_logic::reasoning_graphs::project_object_level_edb(snapshot)
}

#[path = "carrier.reasoning_edb_projection_tests.rs"]
#[cfg(test)]
mod reasoning_edb_projection_tests;

#[path = "carrier.graph_rows_tests.rs"]
#[cfg(test)]
mod graph_rows_tests;

/// Project the selected compile-logic named graphs off the stage product and re-root
/// each into its carrier graph. Only the strictly object-level reasoning subset is
/// selected here (the snapshot selects the complete shipped set through
/// [`CarrierParts`]); keeping that distinction explicit prevents the correspondence
/// meta-formula envelope from leaking into closure.
fn compile_logic_graphs(
    upstream: &BTreeMap<String, StageProduct>,
    graph_iris: &[&str],
) -> Result<Vec<std::sync::Arc<purrdf::RdfDataset>>, gmeow_errors::Diag> {
    let compile = upstream
        .get("stage-compile-logic")
        .ok_or_else(|| stage_err("missing stage-compile-logic product"))?;
    graph_iris
        .iter()
        .copied()
        .map(|iri| {
            rooted_in_graph(
                &compile
                    .dataset()
                    .project_graph(Some(&purrdf::RdfTerm::iri(iri)))?,
                iri,
            )
        })
        .collect()
}

/// Only the compile-logic graphs admitted to object-level reasoning.
fn compile_logic_object_graphs(
    upstream: &BTreeMap<String, StageProduct>,
) -> Result<Vec<std::sync::Arc<purrdf::RdfDataset>>, gmeow_errors::Diag> {
    compile_logic_graphs(upstream, &crate::stages::compile_logic::OBJECT_LEVEL_GRAPHS)
}

/// Serialize the fully-assembled carrier to the `dist`-profile `gmeow.gts` bytes: fold
/// the carrier into the snapshot frame (native ingestion), staple the JSON-LD-star /
/// OKF / caller blobs, and emit. The SOLE serialization of the snapshot.
///
/// # The medium's two-pass fixed point
///
/// The pack is dictionary-primed, so this is also the one point where the whole
/// frame set exists and every `gmeow:MediumEnvelope` can be sealed. The snapshot
/// envelope is SELF-REFERENTIAL — it lives in the very payload
/// `snapshot_content_id()` digests — so it is emitted in two DECLARED passes rather
/// than iterated to a fixed point (BLAKE3 is not a contraction; an iterate-until-
/// stable loop wanders instead of settling):
///
/// * **pass 1** folds the carrier, the caller's meta-level graphs and the medium
///   registry's realizations. Its canonical payload is the snapshot frame's own
///   in-band identity (`gmeow:contentDigest`), and its quad set IS the region
///   `gmeow:stratumPayloadExcludingMediumEnvelope` names, whose canonical
///   serialization gives `gmeow:strataDigest`;
/// * **pass 2** adds the sealed envelopes and emits.
///
/// Adding the envelopes cannot change either value — the first was taken before
/// they existed, the second is over a region that excludes them — so a third pass
/// over the pass-2 carrier reproduces the same bytes. Convergence is a theorem
/// here, not an experiment.
fn serialize_snapshot(
    carrier_handle: &std::sync::Arc<purrdf::RdfDataset>,
    extra_graphs: &[std::sync::Arc<purrdf::RdfDataset>],
    blobs: Vec<GmeowGtsBlob<'_>>,
    report_blobs: Vec<GmeowGtsBlob<'_>>,
    upstream: &BTreeMap<String, StageProduct>,
    selection: &crate::medium::registry::MediumSelection,
    timings: &mut Vec<StageRunTiming>,
) -> Result<SerializedCarrierSnapshot, gmeow_errors::Diag> {
    let carrier: &purrdf::RdfDataset = carrier_handle;
    use crate::stages::medium_dictionaries as medium;

    let registry = medium::registry_from_carrier(upstream)?;
    let trained = medium::trained_dictionaries(upstream)?;
    let realizations = medium::realization_quads(upstream)?;

    // ── pass 1: the envelope-free stratum ──
    let mut strata: Vec<std::sync::Arc<purrdf::RdfDataset>> = extra_graphs.to_vec();
    // The medium registry's realizations ride the shipped bundle like any other
    // meta-level graph: a consumer resolving a frame's Dictionary_ID back to the
    // authored gmeow:CompressionDictionary reads them out of graph/medium-registry.
    strata.push(std::sync::Arc::clone(&realizations));

    // ── the dictionary-effect measurement (graph/medium-measurement + its fanout
    //    twin) ──
    //
    // Taken HERE because this is the one point where the emission's whole BLOB frame
    // set exists, and folded into pass 1 because it must be inside the stratum the
    // snapshot envelope commits to. It measures the blob frames ONLY: the snapshot
    // frame's compressed length is a function of the very payload these numbers land
    // in, so including it would be circular in the one way the two-pass fixed point
    // cannot absorb. Adding the measurement changes the snapshot payload and NOTHING
    // about the blob frames, so the numbers stay a fixed point of their own emission.
    //
    // Every rep this emission actually authors is resolved here too, so the plan's
    // assignment is total over the frames `emit_gts` will write; an unregistered or
    // unassigned one is a HARD FAIL at this point rather than an unprimed frame on a
    // shipped artifact.
    let frames: Vec<_> = blobs.iter().chain(report_blobs.iter()).collect();
    let frame_count = frames.len();
    let frame_bytes = frames.iter().map(|row| row.data.len()).sum();
    let phase_started = std::time::Instant::now();
    let (measured_codec, measured_level) =
        crate::medium::measure::mandated_chain(&registry, &frames)?;
    let sample_counts = crate::medium::rdf::corpus_sample_counts(&registry, realizations.as_ref())?;
    let effects = crate::medium::measure::population_a(
        &registry,
        &frames,
        &trained,
        &sample_counts,
        &measured_codec,
        measured_level,
    )?;
    // The bundle publishes readings only over bytes IT WROTE. The runtime-store
    // population (`gmeow-memory-hot-v1`) is a CONSUMER's artifact whose records carry a
    // wall clock, so a per-build number would drift the committed projection on every
    // run and a bundle asserting it would be speaking about a file it never saw. Its
    // evidence is committed in `bench/medium-baseline.json`, and its LIVE gate — real
    // store files through the real write paths — is the whole-bundle medium test.
    //
    // The REFUSAL is deliberately NOT here. This function serializes the shipped bundle
    // AND every fixture-scale fold in the crate's own tests, and a fixture's frames are
    // a few hundred bytes: no dictionary of any size pays for itself over them, so a
    // refusal at this point would red on artifacts the criterion was never about. The
    // criterion is about the SHIPPED deliverable, and it is enforced in the two places
    // that can tell they are looking at one — `medium::sweep::check_dictionaries_pay_
    // _for_themselves` over the committed evidence (a build-time hard fail in
    // `stage-medium-dictionaries`) and `tests/medium_bundle.rs` over the whole DAG's
    // real output. What happens HERE is the honest thing an emitter can always do:
    // publish the measurement, whatever it says.
    let measurement_quads = crate::medium::measure::project(&registry, &effects)?;
    let measurement = purrdf::dataset_from_quads(&measurement_quads)
        .map_err(|e| stage_err(&format!("freeze the medium-measurement projection: {e}")))?;
    // The twin-graph pattern the correspondence-laws / quality-assessment /
    // authoring-briefs corpora already use: the base graph serves the queryable bundle
    // graph, and the SAME triples re-rooted into their `graph/fanout/<path>`
    // reconstruction graph serve the superset gate / fanout writer, which folds them to
    // `generated/medium/dictionary-effect.ttl` (RDF travels as RDF).
    let measurement_fanout = {
        let iri = crate::stages::superset::rdf_fanout_graph_iri(
            crate::medium::measure::MEDIUM_EFFECT_PATH,
        )
        .ok_or_else(|| stage_err("the dictionary-effect fanout path is not an RDF path"))?;
        rooted_in_graph(measurement.as_ref(), &iri)?
    };
    strata.push(measurement);
    strata.push(measurement_fanout);
    timings.push(sink_phase_timing(
        "measure-medium",
        phase_started.elapsed(),
        carrier,
        frame_count,
        frame_bytes,
        None,
        None,
    ));

    // Both identities describe pass one, before medium selection contributes envelopes.
    // The keyed receipt lets the same-carrier counterfactual reuse both digests.
    let pass_one_input_digest = pass_one_receipt_input_digest(upstream, carrier, &strata)?;
    let receipt_started = std::time::Instant::now();
    let (cached_content_digest, snapshot_strata_digest) =
        match reusable_pass_one_receipt(upstream, &pass_one_input_digest)? {
            Some(receipt) => {
                timings.push(sink_phase_timing(
                    "reuse-pass-one-receipt",
                    receipt_started.elapsed(),
                    carrier,
                    frame_count,
                    frame_bytes,
                    None,
                    None,
                ));
                (
                    Some(receipt.snapshot_content_digest),
                    receipt.stratum_digest,
                )
            }
            None => {
                let phase_started = std::time::Instant::now();
                // The end of this phase is recorded by its timing below; the start
                // is recorded here so the pair brackets canonical digest computation.
                crate::memory_record::phase(
                    SNAPSHOT_SERIALIZER,
                    "canonicalize-stratum",
                    crate::memory_record::MemoryEvent::PhaseStart,
                );
                let (stratum_digest, stratum_len) =
                    snapshot_stratum_digest(carrier_handle, &strata)?;
                tracing::info!(
                    target: "pipeline_phase",
                    stage = SNAPSHOT_SERIALIZER,
                    canonical_bytes = stratum_len,
                    "stratum digest completed"
                );
                timings.push(sink_phase_timing(
                    "canonicalize-stratum",
                    phase_started.elapsed(),
                    carrier,
                    frame_count,
                    frame_bytes,
                    None,
                    None,
                ));
                (None, stratum_digest)
            }
        };

    // Allocate the snapshot builder after the stratum digest has released its workspace.
    let phase_started = std::time::Instant::now();
    let mut builder = SnapshotBuilder::new();
    let _ingestion = builder
        .add_view(carrier)
        .map_err(|e| stage_err(&format!("fold carrier into snapshot: {e}")))?;
    for graph in &strata {
        let _ingestion = builder
            .add_view(graph.as_ref())
            .map_err(|e| stage_err(&format!("fold carrier-time named graph into snapshot: {e}")))?;
    }
    timings.push(sink_phase_timing(
        "build-snapshot",
        phase_started.elapsed(),
        carrier,
        frame_count,
        frame_bytes,
        None,
        None,
    ));

    let snapshot_content_digest = match cached_content_digest {
        Some(content_digest) => content_digest,
        None => {
            let phase_started = std::time::Instant::now();
            let content_digest = builder.snapshot_content_id();
            timings.push(sink_phase_timing(
                "fingerprint-snapshot",
                phase_started.elapsed(),
                carrier,
                frame_count,
                frame_bytes,
                None,
                None,
            ));
            content_digest
        }
    };

    let reps: std::collections::BTreeSet<String> =
        frames.iter().map(|row| row.rep.clone()).collect();
    let reps: Vec<String> = reps.into_iter().collect();
    let plan = registry.medium_plan_under(selection, &reps, &trained)?;

    // ── pass 2: the envelopes, projected from the facts every frame already carries ──
    let envelopes = medium::seal_bundle_envelopes(
        &registry,
        selection,
        &plan,
        &frames,
        &snapshot_content_digest,
        &snapshot_strata_digest,
    )?;
    let envelope_quads = medium::envelope_quads(&registry, &envelopes)?;
    let envelope_graph = purrdf::dataset_from_quads(&envelope_quads)
        .map_err(|e| stage_err(&format!("freeze the medium-envelope projection: {e}")))?;
    let _ingestion = builder
        .add_view(&envelope_graph)
        .map_err(|e| stage_err(&format!("fold the medium envelopes into snapshot: {e}")))?;

    // Consume the builder.  The profile extracts its owned wire payload and drops
    // these full interning tables before the writer canonicalizes/compresses the
    // snapshot; it also skips purrdf's redundant length-probe serialization because
    // this profile selects zstd-rsyncable explicitly, independent of payload size.
    let phase_started = std::time::Instant::now();
    let emission = gmeow_gts_profile::emit_gmeow_gts(builder, blobs, report_blobs, None, &plan)
        .map_err(|e| stage_err(&format!("emit_gts: {e}")))?;
    timings.push(sink_phase_timing(
        "emit-final-gts",
        phase_started.elapsed(),
        carrier,
        frame_count,
        frame_bytes,
        Some(("gts", emission.bytes.len())),
        None,
    ));
    let pass_one_receipt = purrdf_lex::json::record::to_vec(&PassOneReceipt {
        schema_version: PASS_ONE_RECEIPT_SCHEMA_VERSION,
        algorithm: PASS_ONE_RECEIPT_ALGORITHM.to_string(),
        input_digest: pass_one_input_digest,
        snapshot_content_digest,
        stratum_digest: snapshot_strata_digest,
    });
    Ok(SerializedCarrierSnapshot {
        emission,
        pass_one_receipt,
        timings: std::mem::take(timings),
    })
}

/// Content identity of the selection-independent pass-1 stratum.
///
/// The snapshot product digest names the exact whole carrier without serializing it a
/// second time. Pointer identity binds the caller's borrowed dataset to that product,
/// while each small carrier-time graph is canonicalized independently and framed by
/// source position. Equal keys therefore mean equal standardize-apart stratum inputs;
/// changes may cause a conservative miss but never a false hit.
fn pass_one_receipt_input_digest(
    upstream: &BTreeMap<String, StageProduct>,
    carrier: &purrdf::RdfDataset,
    extra_graphs: &[std::sync::Arc<purrdf::RdfDataset>],
) -> Result<String, gmeow_errors::Diag> {
    let snapshot = snapshot_product(upstream)?;
    if snapshot.carrier_released {
        return Err(stage_err(
            "cannot key a GTS pass-one receipt from a released stage-snapshot carrier",
        ));
    }
    if !std::ptr::eq(snapshot.dataset(), carrier) {
        return Err(stage_err(
            "the GTS serializer carrier is not the stage-snapshot product's exact dataset",
        ));
    }
    require_native_stratum_roles(carrier)?;

    let mut hasher = purrdf_hash::blake3::Hasher::new();
    hash_receipt_field(&mut hasher, PASS_ONE_RECEIPT_ALGORITHM.as_bytes());
    hash_receipt_field(&mut hasher, crate::cache::BUILD_FINGERPRINT.as_bytes());
    hash_receipt_field(&mut hasher, snapshot.digest.as_bytes());
    for (index, graph) in extra_graphs.iter().enumerate() {
        require_native_stratum_roles(graph.as_ref())?;
        hash_receipt_field(&mut hasher, &(index as u64).to_le_bytes());
        let canonical = purrdf::canonical_flat_nquads_with(
            graph.as_ref(),
            purrdf::rdfc12::CanonHash::Sha256,
            &mut purrdf::CanonicalizationControl::new(purrdf::rdfc12::RDFC_V2_CORPUS_POLICY, None),
        )
        .map_err(|e| {
            stage_err(&format!(
                "canonicalize GTS pass-one receipt input {index}: {e}"
            ))
        })?;
        hash_receipt_field(&mut hasher, canonical.nquads().as_bytes());
    }
    Ok(format!(
        "blake3:{}",
        purrdf_hash::hex::encode(hasher.finalize().as_bytes())
    ))
}

fn hash_receipt_field(hasher: &mut purrdf_hash::blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

/// Read the previous terminal's receipt when an out-of-band proof re-emits the exact
/// completed run under a second declared medium. Absence of the terminal product is a
/// normal first-emission miss. Once that product exists, however, its receipt is part
/// of the typed result: missing, malformed, stale, or non-canonical evidence is a hard
/// failure rather than an opportunistic recomputation that could hide corruption.
fn reusable_pass_one_receipt(
    upstream: &BTreeMap<String, StageProduct>,
    expected_input_digest: &str,
) -> Result<Option<PassOneReceipt>, gmeow_errors::Diag> {
    let Some(sink) = upstream.get("stage-gts-sink") else {
        return Ok(None);
    };
    let bytes = sink.artifact(PASS_ONE_RECEIPT_PATH).ok_or_else(|| {
        stage_err(&format!(
            "stage-gts-sink is present but its required `{PASS_ONE_RECEIPT_PATH}` receipt is missing"
        ))
    })?;
    let receipt: PassOneReceipt = purrdf_lex::json::record::from_slice(bytes)
        .map_err(|e| stage_err(&format!("parse `{PASS_ONE_RECEIPT_PATH}`: {e}")))?;
    if receipt.schema_version != PASS_ONE_RECEIPT_SCHEMA_VERSION {
        return Err(stage_err(&format!(
            "`{PASS_ONE_RECEIPT_PATH}` schema version {} does not equal required {}",
            receipt.schema_version, PASS_ONE_RECEIPT_SCHEMA_VERSION
        )));
    }
    if receipt.algorithm != PASS_ONE_RECEIPT_ALGORITHM {
        return Err(stage_err(&format!(
            "`{PASS_ONE_RECEIPT_PATH}` algorithm `{}` does not equal required `{PASS_ONE_RECEIPT_ALGORITHM}`",
            receipt.algorithm
        )));
    }
    if receipt.input_digest != expected_input_digest {
        return Err(stage_err(&format!(
            "`{PASS_ONE_RECEIPT_PATH}` input digest `{}` does not match current `{expected_input_digest}`",
            receipt.input_digest
        )));
    }
    if !crate::medium::is_canonical_digest(&receipt.snapshot_content_digest) {
        return Err(stage_err(&format!(
            "`{PASS_ONE_RECEIPT_PATH}` carries non-canonical snapshot content digest `{}`",
            receipt.snapshot_content_digest
        )));
    }
    if !crate::medium::is_canonical_digest(&receipt.stratum_digest) {
        return Err(stage_err(&format!(
            "`{PASS_ONE_RECEIPT_PATH}` carries non-canonical stratum digest `{}`",
            receipt.stratum_digest
        )));
    }
    Ok(Some(receipt))
}

/// The digest and byte length of the canonical pass-one stratum.
///
/// The digest streams the canonical document without retaining its text.
pub fn snapshot_stratum_digest(
    carrier: &std::sync::Arc<purrdf::RdfDataset>,
    extra_graphs: &[std::sync::Arc<purrdf::RdfDataset>],
) -> Result<(String, usize), gmeow_errors::Diag> {
    let stratum = compose_stratum(carrier, extra_graphs)?;
    let (digest, bytes) = flat_rdfc_digest(&stratum, "the pass-one stratum")?;
    let bytes = usize::try_from(bytes)
        .map_err(|_| stage_err("canonical stratum byte count exceeds the host size limit"))?;
    Ok((digest, bytes))
}

/// Compose the resident stratum sources with their blank-node scopes standardized apart.
fn compose_stratum(
    carrier: &std::sync::Arc<purrdf::RdfDataset>,
    extra_graphs: &[std::sync::Arc<purrdf::RdfDataset>],
) -> Result<purrdf::CompositeDatasetView, gmeow_errors::Diag> {
    let mut sources = Vec::with_capacity(1 + extra_graphs.len());
    sources.push(std::sync::Arc::clone(carrier));
    sources.extend(extra_graphs.iter().cloned());
    purrdf::CompositeDatasetView::new(sources, CARRIER_VIEW_LIMITS)
        .map_err(|e| stage_err(&format!("compose the pass-one stratum: {e}")))
}

fn flat_rdfc_digest<D: purrdf::FallibleDatasetView<Error = std::convert::Infallible>>(
    view: &D,
    name: &str,
) -> Result<(String, u64), gmeow_errors::Diag> {
    let measured = purrdf::rdfc12::try_flat_blake3_measured_view(
        view,
        purrdf::rdfc12::CanonHash::Sha256,
        &mut purrdf::CanonicalizationControl::new(purrdf::rdfc12::RDFC_V2_CORPUS_POLICY, None),
    )
    .map_err(|e| {
        let error = match e {
            purrdf::ViewCanonError::Refused(error) => error,
            purrdf::ViewCanonError::NotReady { error, .. } => match error {},
        };
        gmeow_errors::Diag::of_kind(crate::error::StageFailed::caused_by(
            "stage-gts-sink".to_string(),
            format!("canonicalize {name}: {error}"),
            error,
        ))
    })?;
    let digest = format!("blake3:{}", purrdf_hash::hex::encode(&measured.digest));
    Ok((digest, measured.bytes))
}

#[path = "carrier.stratum_canonical_tests.rs"]
#[cfg(test)]
mod stratum_canonical_tests;

/// Refuse ordinary rows that the RDFC overlay decoder would reinterpret.
fn require_native_stratum_roles(dataset: &purrdf::RdfDataset) -> Result<(), gmeow_errors::Diag> {
    use purrdf::{DatasetView, GraphMatch};

    let overlay_reifies = dataset.term_id_by_iri("urn:purrdf:rdfc:reifies");
    let overlay_annotations = dataset.term_id_by_iri("urn:purrdf:rdfc:annotation");
    if overlay_reifies.is_some_and(|predicate| {
        dataset
            .quads_for_pattern(None, Some(predicate), None, GraphMatch::Any)
            .next()
            .is_some()
    }) || overlay_annotations.is_some_and(|graph| {
        dataset
            .quads_for_pattern(None, None, None, GraphMatch::Named(graph))
            .next()
            .is_some()
    }) {
        return Err(stage_err(
            "snapshot payload contains an ordinary row in the reserved RDFC overlay spelling",
        ));
    }
    Ok(())
}

/// Recompute the snapshot stratum digest through a delta over the folded payload.
///
/// Remove only records whose subject is declared as a medium envelope in the
/// registry graph. The flat renderer reads all surviving RDF 1.2 roles from the view.
pub(crate) fn verify_snapshot_stratum_digest(
    payload: &std::sync::Arc<purrdf::RdfDataset>,
) -> Result<String, gmeow_errors::Diag> {
    use crate::medium::rdf::{envelope_subjects, registry_records};
    use purrdf::MutableDataset;
    use purrdf::ir::{QuadValues, RecordValues};

    let dataset = payload.as_ref();
    require_native_stratum_roles(dataset)?;
    let mut stratum = MutableDataset::new(std::sync::Arc::clone(payload));
    let envelopes = envelope_subjects(dataset);
    for (kind, row) in registry_records(dataset).filter(|(_, row)| envelopes.contains(&row.s)) {
        let record = RecordValues {
            kind,
            quad: QuadValues {
                s: dataset.term_value(row.s),
                p: dataset.term_value(row.p),
                o: dataset.term_value(row.o),
                g: row.g.map(|graph| dataset.term_value(graph)),
            },
        };
        if !stratum.remove_record(&record) {
            return Err(stage_err(
                "a selected medium-envelope record could not be removed",
            ));
        }
    }
    let view = stratum
        .snapshot_view_with_limits(CARRIER_VIEW_LIMITS)
        .map_err(|e| {
            stage_err(&format!(
                "snapshot the stratum without the medium envelopes: {e}"
            ))
        })?;
    flat_rdfc_digest(&view, "the published snapshot stratum").map(|(digest, _)| digest)
}

/// Parse `bytes` natively and re-root every quad into `graph_iri` (see
/// [`rooted_in_graph`]).
pub(crate) fn parse_into_graph(
    bytes: &[u8],
    media_type: &str,
    graph_iri: &str,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    let parsed = parse_dataset(bytes, media_type, None)
        .map_err(|e| stage_err(&format!("parse <{graph_iri}>: {e}")))?;
    rooted_in_graph(&parsed, graph_iri)
}

/// Borrow the upstream `stage-snapshot` product (or HARD-fail if a leaf forgot to
/// declare the consumes edge — fail-closed, no-optionality).
fn snapshot_product(
    upstream: &BTreeMap<String, StageProduct>,
) -> Result<&StageProduct, gmeow_errors::Diag> {
    upstream
        .get("stage-snapshot")
        .ok_or_else(|| stage_err("missing stage-snapshot product"))
}

/// THIS run's terminal carrier dataset, read DIRECTLY off the `stage-snapshot`
/// product's bundle. The single internal transport: every export leaf reads
/// the carrier here instead of re-parsing the `gmeow.gts` bytes — GTS is exit-only,
/// produced by the terminal writer (`gts_sink`), never an internal transport.
///
/// The returned `Arc<RdfDataset>` shares the immutable carrier (no copy, no re-parse);
/// the carrier already holds every named graph the snapshot folds (authored default,
/// statements, imports, metadata, alignments, slice-analysis, verify, documentation,
/// diagnostics, conformance, projection-ledger, provenance, logic, relational-core,
/// correspondence, reasoning).
///
/// A product whose carrier has been RELEASED
/// ([`StageProduct::carrier_released`](crate::node::StageProduct::carrier_released)) is a
/// HARD FAIL, never an empty dataset: reaching for a released carrier means reading past
/// the drop-after-last-consumer point, exactly as a post-drop `span_index()` read does.
/// Inside the DAG that cannot happen (the release runs only after the last declared
/// consumer); it is the guard for an out-of-band whole-run reader that took
/// [`CarrierRetention::DropAfterLastConsumer`](crate::scheduler::CarrierRetention) and
/// then reached for an intermediate carrier.
///
/// Public because the medium identity gate re-emits THIS carrier under a second declared
/// medium: the counterfactual has to be the SAME carrier, and reaching it any other way
/// would compare two builds rather than two encodings of one claim.
///
/// # Errors
/// The `stage-snapshot` product is missing.
pub fn snapshot_dataset(
    upstream: &BTreeMap<String, StageProduct>,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    let product = snapshot_product(upstream)?;
    if product.carrier_released {
        return Err(stage_err(
            "the stage-snapshot product's carrier was RELEASED at its \
             drop-after-last-consumer point; a reader of the terminal carrier must run \
             inside the DAG or select CarrierRetention::RetainAll",
        ));
    }
    Ok(product.dataset_arc())
}

// ── Blob channels the presenter itself folds ────────────────────────────────────
//
// The by-reference TAR archives that mirror the wheel-mode consumer loaders
// (`mappings-archive` / `cells-archive` / `queries-archive` / `tests-archive` /
// `schemas-archive` / `shapes-archive` / `axioms-archive` / `models-python`) are NO
// LONGER folded here: they are the product of the dedicated
// [`crate::stages::archive_blobs`] stage, which the sink consumes and reads back
// (so a mid-DAG consumer can select corpora over them without closing a cycle).
// The channels BELOW are the ones the presenter still folds from its own inputs:
// the opaque `generated/` fanout archive, the reasoning reports, and the
// documentation/serialization side archives.

/// tar of the OPAQUE (non-RDF) fanout files under `generated/` that no dedicated
/// rep already carries — the byte-exact members are recomputed from THIS run's
/// carrier (carrier-reading leaves) or source (source-reading leaves) inside the
/// snapshot and keyed repo-relative. RDF outputs (`.ttl`/`.nt`/`.nq`) are NEVER
/// here: they ride as named graphs so the superset law reconstructs them as folds.
pub(crate) const REP_GENERATED: &str = "generated-opaque-archive";

// REP_MAPPINGS / REP_QUERIES / REP_SCHEMAS are NOT declared here: they moved to
// `crate::stages::archive_blobs`, which owns every by-reference TAR rep, and are
// imported at the top of this module. A second local `const` would be a second
// authority for the same wire label.
// NOT HERE: `yaml-ld-archive`. Its writer used to be a `#[cfg(test)]` twin of this
// module's sink folds, so the production terminal authored no such frame and
// the dictionary selecting it primed nothing. It is now a real archive folded by
// [`crate::stages::archive_blobs`] (which owns every by-reference TAR rep) off
// `stage-statements`' rendered claim-corpus surface, and the sink READS it back with
// the other archive representations — one authority for archive membership, no inline sink fold.

/// The archive representation ids, from the crate that OWNS them: `gmeow-bundle-view`
/// addresses these blobs on the read side, and a second definition here would be a second
/// source of truth for a string the two sides have to agree on exactly.
pub(crate) use gmeow_bundle_view::bundle_blobs::REP_REASONING;

pub(crate) const ARCHIVE_MEDIA_TYPE: &str = "application/x-tar";

/// The full committed-path → bytes artifact map a producing `stage` attached to the
/// carrier. The presenter reads a leaf's rendered output off its product here rather
/// than re-rendering it from disk — the render happens ONCE, in the producing stage
/// (PIPELINE_SPINE §3.2 the transform-once razor; §4 the terminal recomputes no view).
/// A missing product HARD-fails (no-optionality): the stage MUST be declared upstream.
fn producer_artifacts(
    stage: &str,
    upstream: &BTreeMap<String, StageProduct>,
) -> Result<BTreeMap<String, Vec<u8>>, gmeow_errors::Diag> {
    Ok(upstream
        .get(stage)
        .ok_or_else(|| stage_err(&format!("missing {stage} product for the fanout presenter")))?
        .artifacts())
}

/// One byte-artifact `path` off a producing `stage`'s product (see [`producer_artifacts`]).
fn producer_artifact<'a>(
    stage: &str,
    path: &str,
    upstream: &'a BTreeMap<String, StageProduct>,
) -> Result<&'a [u8], gmeow_errors::Diag> {
    upstream
        .get(stage)
        .and_then(|p| p.artifact(path))
        .ok_or_else(|| {
            stage_err(&format!(
                "missing {path} in {stage} for the fanout presenter"
            ))
        })
}

/// Fold the opaque (non-RDF, not-already-carried) members of one leaf's output into
/// the fanout member map.
fn take_opaque(members: &mut BTreeMap<String, Cow<'_, [u8]>>, arts: BTreeMap<String, Vec<u8>>) {
    for (path, bytes) in arts {
        if !is_rdf_member(&path) && !is_internal_lane_path(&path) && !opaque_already_carried(&path)
        {
            members.insert(path, bytes.into());
        }
    }
}

/// The INTERNAL in-memory dataflow lane: artifacts that pass BETWEEN stages and are
/// never committed outputs (`crate::run`'s reconcile skips the whole prefix). The
/// trained dictionaries ride `pipeline/medium/`; the claim corpus's JSON-LD-star /
/// YAML-LD-star surface rides `pipeline/statements/` on its way into the
/// `yaml-ld-archive` frame [`crate::stages::archive_blobs`] folds.
///
/// [`REP_GENERATED`] exists to reconstruct COMMITTED files, so an internal artifact
/// must never reach it: it would key the superset gate's blob-member map on a path no
/// committed file backs (the reverse sweep's orphan class) while ALSO handing the same
/// bytes to a second, differently-primed frame. Refused here structurally rather than
/// by relying on no upstream sweep ever happening to include such a product.
fn is_internal_lane_path(path: &str) -> bool {
    path.starts_with(INTERNAL_LANE_PREFIX)
}

/// The internal-dataflow logical-path prefix (see [`is_internal_lane_path`]).
pub(crate) const INTERNAL_LANE_PREFIX: &str = "pipeline/";

/// Whether an archive blob `rep` can contain committed `generated/` reconstruction
/// targets, so the superset gate decodes it. Excludes the source archives
/// (cells/tests carry `dsl/`+`slices/`), the `reason/` reports, the per-slice
/// guides, and the large `ontology-docs`/`okf`/`yaml-ld` payloads — none back a
/// `generated/` file, and the docs/okf archives are large enough to trip the zstd
/// decode safety bound. One authority, consulted by the gate.
pub(crate) fn archive_rep_carries_generated(rep: &str) -> bool {
    matches!(
        rep,
        REP_MAPPINGS
            | REP_QUERIES
            | REP_SCHEMAS
            | REP_AXIOMS
            | REP_SHAPES
            | REP_LANG_PROJECTIONS
            | REP_STATEMENTS
            | REP_GENERATED
    )
}

/// The committed repo-relative path an archive member reconstructs — the inverse of
/// this stage's member-naming conventions, so the superset gate and the fanout
/// projection resolve a blob member to its `generated/` path without guessing. The
/// basename-keyed reps (`REP_MAPPINGS`/`REP_QUERIES`/`REP_SCHEMAS`, keyed by bare
/// filename in their single directory via `members_basename_from_artifacts`) get their directory
/// prefix restored here; the repo-relative reps (`REP_AXIOMS`/`REP_SHAPES`/
/// `REP_LANG_PROJECTIONS`/`REP_STATEMENTS`/`REP_GENERATED`, keyed by the committed path)
/// pass through unchanged. One authority:
/// carrier.rs owns both the forward member naming and this inverse. Returns `None`
/// for a rep that carries no committed `generated/` file (mirrors
/// [`archive_rep_carries_generated`]).
pub(crate) fn committed_path_for_archive_member(rep: &str, member: &str) -> Option<String> {
    match rep {
        REP_MAPPINGS => Some(format!("generated/mappings/{member}")),
        REP_QUERIES => Some(format!("generated/queries/{member}")),
        REP_SCHEMAS => Some(format!("generated/schemas/{member}")),
        // Already repo-relative (`generated/...` or source `shapes/`/`slices/`).
        REP_AXIOMS | REP_SHAPES | REP_LANG_PROJECTIONS | REP_STATEMENTS | REP_GENERATED => {
            Some(member.to_string())
        }
        _ => None,
    }
}

/// Whether `path` is an RDF text artifact (carried as a NAMED GRAPH, never a blob).
fn is_rdf_member(path: &str) -> bool {
    path.ends_with(".ttl") || path.ends_with(".nt") || path.ends_with(".nq")
}

/// Whether an opaque `generated/` file is already carried by another rep, so the
/// fanout archive must not double-carry it (keeps the superset reverse sweep clean).
fn opaque_already_carried(path: &str) -> bool {
    path.ends_with(".sssom.tsv")                        // REP_MAPPINGS
        || path.ends_with(".rq")                        // REP_QUERIES
        || path == "generated/schemas/gmeow.schema.json"  // REP_SCHEMAS
        || path == "generated/schemas/gmeow.openapi.json" // REP_SCHEMAS
        || path == "generated/schemas/card.schema.json"   // REP_SCHEMAS
        || path == "generated/schemas/validate-finding.schema.json" // REP_SCHEMAS
        || path == "generated/datalog/gmeow.dl" // REP_AXIOMS
        || is_lang_projection_member(path) // REP_LANG_PROJECTIONS
        || is_statements_member(path) // REP_STATEMENTS
}

#[path = "carrier.split_rep_tests.rs"]
#[cfg(test)]
mod split_rep_tests;

#[path = "carrier.claims_archive_rep_tests.rs"]
#[cfg(test)]
mod claims_archive_rep_tests;

/// The two generated validation-shape surfaces (SHACL Core Turtle + ShEx compact),
/// read ONCE off THIS run's `stage-compile-logic` product — the SINGLE source both the
/// `REP_GENERATED` archive fold (committed-file reconstruction) and the typed
/// `Shacl`/`Shex` consumer sidecars ([`build_validation_shape_typed_blobs`]) draw from,
/// so the two channels can never drift from one another or from the committed files.
/// Hard-fails if either surface is absent from the product (no-optionality, fail-closed).
fn validation_shape_surfaces(
    upstream: &BTreeMap<String, StageProduct>,
) -> Result<(&[u8], &[u8]), gmeow_errors::Diag> {
    let shacl = upstream
        .get("stage-compile-logic")
        .and_then(|p| p.artifact(crate::stages::compile_logic::VALIDATION_SHAPES_TTL_PATH))
        .ok_or_else(|| {
            stage_err("missing generated/shapes/validation-shapes.ttl in stage-compile-logic")
        })?;
    let shex = upstream
        .get("stage-compile-logic")
        .and_then(|p| p.artifact(crate::stages::compile_logic::VALIDATION_SHAPES_SHEX_PATH))
        .ok_or_else(|| {
            stage_err("missing generated/shapes/validation-shapes.shex in stage-compile-logic")
        })?;
    Ok((shacl, shex))
}

/// The typed `Shacl`/`Shex` consumer sidecars for the validation surface: the two
/// generated validation-shape surfaces carried as content-addressed blobs whose media
/// type classifies each on gts decode into its typed lookaside kind
/// ([`purrdf::RdfLookasideKind::Shacl`] / [`purrdf::RdfLookasideKind::Shex`], via
/// `purrdf::gts::lookaside_from_graph`), so a repo-free consumer reads the validation
/// surface under its typed kind without re-running the compiler (LOGIC-VALIDATION.md).
///
/// ADDITIVE: the SAME bytes also ride the `REP_GENERATED` archive (the committed-file
/// reconstruction the fanout/superset gate depends on); both channels draw from
/// [`validation_shape_surfaces`] (ONE source, no drift). The `rep` carries the committed
/// path so a consumer recovers the surface's logical path from the blob metadata. The
/// two blobs carry distinct reps, so the blob-frame sort in `emit_gts` is deterministic.
fn build_validation_shape_typed_blobs(
    upstream: &BTreeMap<String, StageProduct>,
) -> Result<Vec<GmeowGtsBlob<'_>>, gmeow_errors::Diag> {
    let (shacl, shex) = validation_shape_surfaces(upstream)?;
    Ok(vec![
        GmeowGtsBlob {
            data: shacl.into(),
            media_type: VALIDATION_SHACL_MEDIA_TYPE.to_string(),
            rep: REP_VALIDATION_SHACL.to_string(),
        },
        GmeowGtsBlob {
            data: shex.into(),
            media_type: VALIDATION_SHEX_MEDIA_TYPE.to_string(),
            rep: REP_VALIDATION_SHEX.to_string(),
        },
    ])
}

/// Archive the collected opaque `members` map into the deterministic [`REP_GENERATED`]
/// blob (sorted, byte-stable). Split from [`collect_fanout_opaque_members`] so the SAME
/// member set drives both the blob AND the emitted `opaque` fanout rows
/// ([`build_fanout_opaque_manifest`]) from one build-time computation — the rows and the
/// bytes can never disagree about which paths the opaque archive carries.
fn opaque_blob_from_members(
    members: BTreeMap<String, Cow<'_, [u8]>>,
) -> Result<BlobRow, gmeow_errors::Diag> {
    let members: Vec<_> = members.into_iter().collect();
    archive_blob(REP_GENERATED, &members)
}

/// Collect the byte-exact `generated/` opaque fanout members of the generated-fanout
/// archive [`REP_GENERATED`] (committed path → bytes) that ride as opaque byte projections
/// (as opposed to named-graph folds). Each rides in from a sink-consumed stage product —
/// either projected from THIS run's carrier dataset (lpg) or read off its producing export
/// leaf's product (the render ran once, in the leaf; the presenter never re-renders from
/// disk). Byte-decorated RDF reports whose committed form carries generated comments /
/// section markers ride here rather than as canonical graph folds. The bytes are
/// byte-identical to the committed files, which the superset gate proves; the member key
/// set is ALSO the source the `opaque` fanout rows are derived from
/// ([`build_fanout_opaque_manifest`]).
fn collect_fanout_opaque_members<'a>(
    carrier: &purrdf::RdfDataset,
    upstream: &'a BTreeMap<String, StageProduct>,
) -> Result<BTreeMap<String, Cow<'a, [u8]>>, gmeow_errors::Diag> {
    let mut members = BTreeMap::new();

    take_opaque(
        &mut members,
        producer_artifacts("stage-math-producers", upstream)?,
    );
    // carrier-reading leaves (project from THIS run's carrier dataset — §8 permits a
    // side format produced from the in-memory carrier, never from disk).
    take_opaque(
        &mut members,
        crate::stages::lpg::render_from_dataset(carrier)?,
    );
    // The generated developer-schema surfaces (LinkML/TypeScript/GraphQL + the
    // GraphQL name map): schemas moved from a carrier projection to a fresh
    // SHACL-shape-union compilation (the same source json-schema/pydantic compile
    // through), so it can no longer be re-derived from the in-memory carrier alone
    // — read off the stage-export-schemas product instead (rendered once, in the
    // leaf), like the other source-reading export leaves below.
    take_opaque(
        &mut members,
        producer_artifacts("stage-export-schemas", upstream)?,
    );

    // source-reading export leaves: read their ALREADY-rendered output off the producing
    // stage's product (the render ran once, in the leaf), never re-rendered from disk.
    take_opaque(
        &mut members,
        producer_artifacts("stage-export-references", upstream)?,
    );
    take_opaque(
        &mut members,
        producer_artifacts("stage-export-bench", upstream)?,
    );
    // The deterministic engine-cost ledger: projected once in stage-export-cost-ledger
    // from the committed cost baseline; read off its product, never re-rendered from disk.
    take_opaque(
        &mut members,
        producer_artifacts("stage-export-cost-ledger", upstream)?,
    );
    // The external-corpus agreement matrix: projected once in stage-export-agreement
    // from the single grade's attached tallies; read off its product, never re-rendered.
    take_opaque(
        &mut members,
        producer_artifacts("stage-export-agreement", upstream)?,
    );
    take_opaque(
        &mut members,
        producer_artifacts("stage-export-apache", upstream)?,
    );
    take_opaque(
        &mut members,
        producer_artifacts("stage-export-matrix", upstream)?,
    );
    // NOT HERE: `stage-export-glossary`'s three surfaces. The human-readable
    // `generated/catalog/glossary.md` table and the ISO-30042 `generated/projections/
    // glossary.tbx` termbase are still standalone byte projections a consumer reads as
    // files — but on the `lang:` family's OWN rep,
    // [`REP_LANG_PROJECTIONS`](crate::stages::archive_blobs::REP_LANG_PROJECTIONS),
    // folded by `stage-archive-blobs` off this same product. A rep is the unit a
    // `gmeow:CompressionDictionary` primes, and these two carry the natural-language term
    // inventory `gmeow-lang-ast-v1` is trained on, so leaving them in this archive primed
    // them with the core-tier dictionary instead. `opaque_already_carried` refuses both,
    // so a `take_opaque` over a product that happens to carry one cannot silently re-add
    // it here and double-carry the bytes. The third surface,
    // `generated/projections/glossary.vartrans.ttl`, is RDF and rides its RDF-fanout named
    // graph (collected above with the other RDF fanout members) — a named graph is never
    // de-folded into bytes to widen a dictionary's population.
    // The two slice-quality floor TSVs (P17 projection of the ontology-resident
    // gmeow:AxisFloorCommitment / gmeow:SliceTierFloor individuals): projected once in
    // stage-export-governance-floors from the rubric slice; read off its product, never
    // re-rendered from disk. Non-RDF, so they ride here as opaque byte members.
    take_opaque(
        &mut members,
        producer_artifacts("stage-export-governance-floors", upstream)?,
    );
    // The two projection-vocabulary ratchet TSVs (P17 projection of the ontology-resident
    // gmeow:ProjectionCeilingCommitment / gmeow:ProjectionVocabulary individuals):
    // projected once in stage-export-projection-ceilings from the rubric slice; read off
    // its product, never re-rendered from disk. Non-RDF, so they ride here as opaque
    // byte members.
    take_opaque(
        &mut members,
        producer_artifacts("stage-export-projection-ceilings", upstream)?,
    );

    // evals + research-objects: the OPAQUE members only (their `.ttl`/`.dcat.ttl` ride
    // as named graphs). Read off the producing leaf's product — byte-identical.
    take_opaque(
        &mut members,
        producer_artifacts("stage-export-evals", upstream)?,
    );
    take_opaque(
        &mut members,
        producer_artifacts("stage-export-research-objects", upstream)?,
    );

    // diagnostics sidecars (`.json`/`.sarif`/`.html`) ride in from the sink-consumed
    // validate + compile-logic products; the `.nq` graphs ride as named graphs.
    for (stage, path) in [
        ("stage-validate", crate::stages::validate::SHACL_JSON_PATH),
        ("stage-validate", crate::stages::validate::SHACL_SARIF_PATH),
        ("stage-validate", crate::stages::validate::SHACL_HTML_PATH),
        (
            "stage-compile-logic",
            crate::stages::compile_logic::DIAG_JSON_PATH,
        ),
        (
            "stage-compile-logic",
            crate::stages::compile_logic::DIAG_SARIF_PATH,
        ),
        (
            "stage-compile-logic",
            crate::stages::compile_logic::DIAG_HTML_PATH,
        ),
        (
            "stage-verify-attestation",
            crate::stages::verify_attestation::VERIFY_JSON_PATH,
        ),
    ] {
        let bytes = upstream
            .get(stage)
            .and_then(|p| p.artifact(path))
            .ok_or_else(|| stage_err(&format!("missing {path} in {stage} for fanout archive")))?;
        members.insert(path.to_string(), bytes.into());
    }

    // Byte-decorated RDF artifacts: these are valid RDF, but their committed files
    // intentionally include generated comments / section markers that are not graph
    // data and therefore cannot be recovered from a canonical named-graph fold.
    // Carry their committed byte projections here while the queryable semantics keep
    // riding the first-class statement / reasoning / metadata graph lanes.
    for (stage, path) in [
        ("stage-reason", crate::stages::reason::CLOSURE_PATH),
        ("stage-reason", crate::stages::reason::EXPLANATIONS_PATH),
        ("stage-reason", crate::stages::reason::LEDGER_PATH),
        ("stage-reason", crate::stages::reason::PERF_LEDGER_PATH),
    ] {
        let bytes = upstream
            .get(stage)
            .and_then(|p| p.artifact(path))
            .ok_or_else(|| {
                stage_err(&format!(
                    "missing byte-decorated RDF artifact {path} in {stage}"
                ))
            })?;
        members.insert(path.to_string(), bytes.into());
    }

    // NOT HERE: the statement-layer OWL + RDF-1.2 byte projections. They are still
    // byte-decorated (generated banners) and still cannot reconstruct from a canonical
    // named-graph fold, so they are still carried as committed byte projections — but on
    // their OWN rep, [`REP_STATEMENTS`](crate::stages::archive_blobs::REP_STATEMENTS),
    // folded by `stage-archive-blobs` off the same `stage-statements` product. A rep is
    // the unit a `gmeow:CompressionDictionary` primes, so leaving them in this archive
    // left the claim dictionary with nothing but the ~9 KB `yaml-ld-archive` to prime.
    // Measured over both reps it still did not pay and was retired, so they ride the
    // dictionary-less medium. Nothing that was a graph becomes bytes: the queryable
    // statement semantics
    // keep riding `graph/statements`. `opaque_already_carried` refuses both paths, so
    // they can never double-carry.
    // metadata (void.ttl + dcat.ttl) — byte-decorated, carried as byte projections; read
    // off the stage-export-metadata product (rendered once from the same snapshot carrier).
    members.extend(
        producer_artifacts("stage-export-metadata", upstream)?
            .into_iter()
            .map(|(path, bytes)| (path, bytes.into())),
    );
    members.insert(
        crate::stages::yaml_ld::PRESERVATION_PATH.to_string(),
        crate::stages::yaml_ld::preservation_ledger()
            .into_bytes()
            .into(),
    );

    // loss matrices: deterministic, code-derived (verified by tests, not stage-built),
    // recomputed verbatim — the committed files equal the function output exactly.
    members.insert(
        "generated/rdf-loss-matrix.json".to_string(),
        purrdf::loss_matrix_json().into_bytes().into(),
    );
    members.insert(
        "generated/transcode-loss-matrix.json".to_string(),
        crate::transcode::transcode_loss_matrix_json()
            .into_bytes()
            .into(),
    );
    members.insert(
        "generated/transcode-matrix.json".to_string(),
        crate::transcode::transcode_matrix_json()
            .into_bytes()
            .into(),
    );

    // n3 rides in from the sink-consumed stage-compile-logic product (no recompute).
    let n3 = upstream
        .get("stage-compile-logic")
        .and_then(|p| p.artifact(crate::stages::compile_logic::N3_PATH))
        .ok_or_else(|| stage_err("missing generated/n3/gmeow.n3 in stage-compile-logic"))?;
    members.insert(crate::stages::compile_logic::N3_PATH.to_string(), n3.into());

    // CLIF rides in from the sink-consumed stage-compile-logic product. It is a
    // non-RDF text projection whose committed form carries generated `;;` comments and
    // `;; ===` section markers, so it cannot reconstruct from a canonical named-graph
    // fold; it is carried here as a committed byte projection (byte-identical to the file).
    let clif = upstream
        .get("stage-compile-logic")
        .and_then(|p| p.artifact(crate::stages::compile_logic::CLIF_PATH))
        .ok_or_else(|| stage_err("missing generated/cl/gmeow.clif in stage-compile-logic"))?;
    members.insert(
        crate::stages::compile_logic::CLIF_PATH.to_string(),
        clif.into(),
    );

    // CGIF (the conceptual-graph dialect) rides in from the same sink-consumed
    // stage-compile-logic product. It is a non-RDF text projection whose committed form carries
    // generated `/* … */` comments and section markers, so it cannot reconstruct from a
    // canonical named-graph fold; it is carried here as a committed byte projection.
    let cgif = upstream
        .get("stage-compile-logic")
        .and_then(|p| p.artifact(crate::stages::compile_logic::CGIF_PATH))
        .ok_or_else(|| stage_err("missing generated/cl/gmeow.cgif in stage-compile-logic"))?;
    members.insert(
        crate::stages::compile_logic::CGIF_PATH.to_string(),
        cgif.into(),
    );

    // XCL (the XML dialect) rides in from the same sink-consumed stage-compile-logic
    // product. It is a non-RDF text projection whose committed form carries an XML
    // declaration and generated `<!-- … -->` comments, so it cannot reconstruct from a
    // canonical named-graph fold; it is carried here as a committed byte projection.
    let xcl = upstream
        .get("stage-compile-logic")
        .and_then(|p| p.artifact(crate::stages::compile_logic::XCL_PATH))
        .ok_or_else(|| stage_err("missing generated/cl/gmeow.xcl in stage-compile-logic"))?;
    members.insert(
        crate::stages::compile_logic::XCL_PATH.to_string(),
        xcl.into(),
    );

    // The SHACL-AF rule (computation) surface rides in from the same sink-consumed
    // compile-logic product (byte-decorated Turtle with a GENERATED banner — not a plain
    // canonical fold), as a committed byte projection.
    let shacl_af = upstream
        .get("stage-compile-logic")
        .and_then(|p| p.artifact(crate::stages::compile_logic::SHACL_AF_PATH))
        .ok_or_else(|| {
            stage_err("missing generated/shacl-af/gmeow.shacl-af.ttl in stage-compile-logic")
        })?;
    members.insert(
        crate::stages::compile_logic::SHACL_AF_PATH.to_string(),
        shacl_af.into(),
    );

    // The validation-shape surfaces (SHACL Core + ShEx) — the OPT/ADL constraint axis lifted
    // to logic:ValidationShape and projected — ride in from the same compile-logic product,
    // read through [`validation_shape_surfaces`] so these archive members and the typed
    // Shacl/Shex consumer sidecars ([`build_validation_shape_typed_blobs`]) share ONE source.
    let (validation_shacl, validation_shex) = validation_shape_surfaces(upstream)?;
    members.insert(
        crate::stages::compile_logic::VALIDATION_SHAPES_TTL_PATH.to_string(),
        validation_shacl.into(),
    );
    members.insert(
        crate::stages::compile_logic::VALIDATION_SHAPES_SHEX_PATH.to_string(),
        validation_shex.into(),
    );

    // context.jsonld + dsl-stats ride in from the sink-consumed stage-mappings product
    // (rendered once by that stage), never recomputed here.
    members.insert(
        crate::stages::mappings::JSONLD_CONTEXT_PATH.to_string(),
        producer_artifact(
            "stage-mappings",
            crate::stages::mappings::JSONLD_CONTEXT_PATH,
            upstream,
        )?
        .into(),
    );
    members.insert(
        crate::stages::mappings::DSL_STATS_PATH.to_string(),
        producer_artifact(
            "stage-mappings",
            crate::stages::mappings::DSL_STATS_PATH,
            upstream,
        )?
        .into(),
    );

    // The EmotionML XML projection of the affect vocabulary rides in from the sink-consumed
    // stage-mappings product (rendered once by that stage). It is a non-RDF (XML) projection,
    // so it cannot reconstruct from a canonical named-graph fold; carried here as a committed
    // byte projection so a single regenerate folds the fresh document into gmeow.gts (never a
    // stale disk read — the committed file is not flushed until phase 1 returns).
    members.insert(
        crate::stages::mappings::EMOTIONML_PATH.to_string(),
        producer_artifact(
            "stage-mappings",
            crate::stages::mappings::EMOTIONML_PATH,
            upstream,
        )?
        .into(),
    );

    // NOT HERE: the `lang:` projection deliverables under `generated/projections/lang/`.
    // They are still STANDALONE external-format files a consumer reads (the EBNF/ABNF/GBNF
    // grammars, the TEI XML, the Web-Annotation JSON-LD, AND the RDF side formats — a NIF
    // `.nt` stand-off annotation, the `bcp47-tags.ttl` tag set), and none of them
    // reconstructs from a canonical named-graph fold, so they are still carried as committed
    // byte projections — but on their OWN rep,
    // [`REP_LANG_PROJECTIONS`](crate::stages::archive_blobs::REP_LANG_PROJECTIONS), folded by
    // `stage-archive-blobs` off the same `stage-mappings` product. A rep is the unit a
    // `gmeow:CompressionDictionary` primes, and these external-format deliverables are a
    // family a consumer extracts on its own rather than part of the general archive.
    // `opaque_already_carried` refuses the prefix, so a future `take_opaque` over a product
    // that happens to carry one cannot silently re-add it here and double-carry the bytes.

    Ok(members)
}

/// The meta-level named graph carrying the emitted `opaque` fanout rows (one
/// `gmeow:FanoutExtraction` per [`REP_GENERATED`] archive member). Deliberately NOT an
/// object-level EDB graph (`gmeow_logic::reasoning_graphs::is_object_level_named_graph`
/// returns false for it) so the ~hundred build-time rows never enter reasoning closure and
/// so a fresh reason-verify over the shipped snapshot stays byte-aligned with stage-reason;
/// the superset gate finds the rows regardless of graph label because `read_fanout_rules`
/// scans every quad. Distinct from the `graph/fanout/` reconstruction namespace (no
/// trailing `/fanout/` segment), so the superset reverse sweep never mistakes it for a
/// reconstruction graph.
pub(crate) const GRAPH_FANOUT_OPAQUE_MANIFEST: &str =
    "https://blackcatinformatics.ca/gmeow/graph/fanout-opaque-manifest";

/// The meta-level named graph carrying the canonical distribution catalog (AC2/AC6):
/// WHICH documentation distributions exist, their FAMILY, their
/// CONSUMER class, and (for the doc-render family) their declared capability LOSS. See
/// [`crate::stages::distribution_catalog`]. NOT in
/// `gmeow_logic::reasoning_graphs::OBJECT_LEVEL_NAMED_GRAPHS`, so — like
/// [`GRAPH_FANOUT_OPAQUE_MANIFEST`] — it stays out of the object-level reasoning EDB.
///
/// Defined ONCE in [`gmeow_bundle_view::graph_iris`] — the read side names this graph too
/// (`gmeow_docs_catalog`'s distribution-matrix and concept-lattice readers), so the
/// assembler and the readers can never drift to different IRIs. Re-exported here at its
/// original `pub(crate)` visibility, exactly as [`GRAPH_DOCUMENTATION`] and friends are.
pub(crate) use gmeow_bundle_view::graph_iris::GRAPH_DISTRIBUTION_CATALOG;

/// The subject-IRI namespace of an emitted opaque fanout row: `…/fanout-opaque/<path>`.
/// The committed path is already unique, so the identity mapping is collision-free by
/// construction. Slashes/dots in the tail are legal IRI characters and (as the constraint
/// catalog's `…/rule/<slug>` subjects prove) pass the whole-bundle lint/SHACL flatten.
const FANOUT_OPAQUE_SUBJECT_NS: &str = "https://blackcatinformatics.ca/gmeow/fanout-opaque/";

/// Emit one `gmeow:FanoutExtraction` row per opaque archive member into the meta-level
/// [`GRAPH_FANOUT_OPAQUE_MANIFEST`] graph, so the opaque byte lane is DECLARED as data (the
/// superset gate reads these back through `read_fanout_rules` and bijection-checks them
/// against the archive members). Derived from the EXACT member key set of
/// [`collect_fanout_opaque_members`] — one build-time computation feeds both the blob and
/// these rows — and emitted in sorted (deterministic) order.
///
/// Each row mirrors the proven generated-aBox skeleton (constraint-catalog / diagnostics
/// findings): `rdf:type` + `rdfs:label` + `rdfs:isDefinedBy <graph>` + `gmeow:graphBoxRole
/// gmeow:boxABox`, which the whole-bundle structural lint accepts as an assertional
/// (graph-provenanced) individual without a `skos:definition`, plus the four fanout facets
/// (`extractsPath`/`extractsMatch "exact"`/`extractsGraphFamily "opaque"`/`extractsForm
/// "blob"`).
fn build_fanout_opaque_manifest<'a>(
    member_paths: impl Iterator<Item = &'a String>,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    use std::fmt::Write;

    const GMEOW: &str = "https://blackcatinformatics.ca/gmeow/";
    const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
    const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
    const RDFS_IS_DEFINED_BY: &str = "http://www.w3.org/2000/01/rdf-schema#isDefinedBy";

    // BTreeSet → deterministic (sorted) emission order regardless of the caller's order.
    // Emitted as N-Triples; parse_into_graph re-roots every triple into the manifest graph.
    // Scoped to `generated/` EXACTLY as the superset gate scopes the opaque archive members
    // it bijection-checks against these rows (a non-`generated/` archive member is dropped
    // by the reconstruction sweep, so a row for it would claim no member) — symmetric by
    // construction.
    let paths: std::collections::BTreeSet<&String> = member_paths
        .filter(|p| p.starts_with("generated/"))
        .collect();
    let mut out = String::new();
    for path in paths {
        let subject = format!("{FANOUT_OPAQUE_SUBJECT_NS}{path}");
        let triple_iri = |out: &mut String, p: &str, o: &str| {
            writeln!(out, "<{subject}> <{p}> <{o}> .").expect("write to String");
        };
        let triple_str = |out: &mut String, p: &str, lit: &str| {
            writeln!(out, "<{subject}> <{p}> \"{}\" .", nquads_escape(lit))
                .expect("write to String");
        };
        triple_iri(&mut out, RDF_TYPE, &format!("{GMEOW}FanoutExtraction"));
        triple_iri(&mut out, RDFS_IS_DEFINED_BY, GRAPH_FANOUT_OPAQUE_MANIFEST);
        triple_iri(
            &mut out,
            &format!("{GMEOW}graphBoxRole"),
            &format!("{GMEOW}boxABox"),
        );
        triple_str(&mut out, RDFS_LABEL, &format!("fanout opaque {path}"));
        triple_str(&mut out, &format!("{GMEOW}extractsPath"), path);
        triple_str(&mut out, &format!("{GMEOW}extractsMatch"), "exact");
        triple_str(&mut out, &format!("{GMEOW}extractsGraphFamily"), "opaque");
        triple_str(&mut out, &format!("{GMEOW}extractsForm"), "blob");
    }
    parse_into_graph(
        out.as_bytes(),
        "application/n-triples",
        GRAPH_FANOUT_OPAQUE_MANIFEST,
    )
}

/// Minimal N-Quads/N-Triples literal escaping for the opaque-manifest emitter (the paths
/// contain no control characters, but escape defensively for byte-stable output).
fn nquads_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// The prepared inputs, in archive order, as bundle member, stage, and artifact.
/// The sink's artifact edges retain these inputs through scheduling.
const PREPARED_REASONING_MEMBERS: [(&str, &str, &str); 3] = [
    (
        gmeow_logic::operator_rules::PREPARED_OPERATOR_MEMBER,
        "stage-conformance",
        gmeow_logic::operator_rules::PREPARED_OPERATOR_CHANNEL,
    ),
    (
        gmeow_logic_compile::action_policy::BUNDLE_MEMBER,
        "stage-conformance",
        gmeow_logic_compile::action_policy::SOURCE_ARTIFACT,
    ),
    (
        gmeow_bundle_view::bundle_blobs::REASONED_GATES_MEMBER,
        "stage-verify-attestation",
        gmeow_logic::verify::PREPARED_GATES_CHANNEL,
    ),
];

/// Ship the exact stage products for reports, runtime inputs, and proof admission.
/// Runtime readers select the small prepared archive independently of the evidence.
fn build_reasoning_blobs(
    upstream: &BTreeMap<String, StageProduct>,
) -> Result<[GmeowGtsBlob<'_>; 4], gmeow_errors::Diag> {
    let get = |stage: &str, artifact: &str| {
        upstream
            .get(stage)
            .and_then(|product| product.artifact(artifact))
            .ok_or_else(|| {
                stage_err(&format!(
                    "missing {stage} reasoning artifact {artifact}; the sink edge to \
                     {stage} must declare gmeow:flowReadsArtifact for this input"
                ))
            })
    };
    let prepared_members = PREPARED_REASONING_MEMBERS
        .into_iter()
        .map(|(member, stage, artifact)| Ok((member, get(stage, artifact)?)))
        .collect::<gmeow_errors::Result<Vec<_>>>()?;
    let prepared = archive_blob(
        gmeow_gts_profile::archive::PREPARED_REASONING_REP,
        &prepared_members,
    )?;
    // These bundle-relative report names address the stage-reason product.
    let reports = archive_blob(
        REP_REASONING,
        &[
            (
                "reason/reasoning-explanations.rdf12.ttl",
                get("stage-reason", crate::stages::reason::EXPLANATIONS_PATH)?,
            ),
            (
                "reason/dl-el-crosscheck-report.ttl",
                get("stage-reason", crate::stages::reason::LEDGER_PATH)?,
            ),
            (
                "reason/perf-ledger.ttl",
                get("stage-reason", crate::stages::reason::PERF_LEDGER_PATH)?,
            ),
        ],
    )?;
    let canon = GmeowGtsBlob {
        data: get(
            "stage-compile-logic",
            gmeow_logic_compile::tptp::CANON_ADMISSION_CHANNEL,
        )?
        .into(),
        media_type: "application/json".to_owned(),
        rep: gmeow_gts_profile::archive::CANON_ADMISSION_REP.to_owned(),
    };
    let native_canon = GmeowGtsBlob {
        data: get(
            "stage-compile-logic",
            gmeow_logic::reason::prepared_canon::CHANNEL,
        )?
        .into(),
        media_type: gmeow_gts_profile::archive::PREPARED_CANON_MEDIA_TYPE.to_owned(),
        rep: gmeow_gts_profile::archive::PREPARED_CANON_REP.to_owned(),
    };
    Ok([reports.into(), prepared.into(), canon, native_canon])
}

/// Match documented IRIs in a native RDF 1.2 value without serializing it.
fn collect_native_term_matches(
    value: &purrdf::TermValue,
    terms: &std::collections::BTreeSet<String>,
    matched: &mut std::collections::BTreeSet<String>,
) {
    let mut pending = vec![value];
    while let Some(value) = pending.pop() {
        match value {
            purrdf::TermValue::Iri(iri) if terms.contains(iri) => {
                matched.insert(iri.clone());
            }
            purrdf::TermValue::Triple { s, p, o } => {
                pending.extend([s.as_ref(), p.as_ref(), o.as_ref()])
            }
            _ => {}
        }
    }
}

/// Project term panels from the authenticated native result, retaining source worlds.
/// Explanation Turtle is an outward artifact and is never reparsed as pipeline input.
pub(crate) fn term_entailments_from_upstream(
    upstream: &BTreeMap<String, StageProduct>,
    term_iris: &std::collections::BTreeSet<String>,
) -> Result<BTreeMap<String, Vec<gmeow_docs::Entailment>>, gmeow_errors::Diag> {
    use gmeow_logic::reason::dl::EmptyClassAssertion;

    // Documentation runs before snapshot assembly and already retains this native
    // carrier for its verdict. No extra dependency or lifetime extension is needed.
    use crate::stages::docs_render::reasoning_verdict_error;
    let reason = upstream.get("stage-reason").ok_or_else(|| {
        reasoning_verdict_error("missing stage-reason product for term entailments".into())
    })?;
    let result = crate::stages::docs_render::reasoning_result_from_product(reason, "stage-reason")?;
    let mut entailments: BTreeMap<String, Vec<gmeow_docs::Entailment>> = BTreeMap::new();
    for axiom in result.inferred().iter().filter(|axiom| !axiom.is_edb) {
        let raw_rule = axiom
            .rule_name
            .as_deref()
            .filter(|rule| !rule.is_empty())
            .ok_or_else(|| {
                reasoning_verdict_error(
                    "a native inferred term entailment has no firing rule".into(),
                )
            })?;
        let mut matched = std::collections::BTreeSet::new();
        for iri in [&axiom.subject, &axiom.predicate] {
            if term_iris.contains(iri) {
                matched.insert(iri.clone());
            }
        }
        collect_native_term_matches(&axiom.object, term_iris, &mut matched);
        let modal_premises = axiom
            .modal_evaluation
            .as_ref()
            .map(|evidence| evidence.positive_premises());
        let source_premises: Vec<(&str, &str, &str, &str)> = match &modal_premises {
            Some(premises) => premises
                .iter()
                .map(|p| {
                    (
                        p.context.as_str(),
                        p.subject.as_str(),
                        p.predicate.as_str(),
                        p.object.as_str(),
                    )
                })
                .collect(),
            None => axiom
                .premises
                .iter()
                .map(|(s, p, o)| (axiom.world.as_str(), s.as_str(), p.as_str(), o.as_str()))
                .collect(),
        };
        let mut premises = Vec::with_capacity(source_premises.len());
        for (world, subject, predicate, object) in source_premises {
            // The native premise object is already its canonical display value;
            // compare its resource spelling directly rather than parsing RDF.
            let object_iri = object
                .strip_prefix('<')
                .and_then(|o| o.strip_suffix('>'))
                .unwrap_or(object);
            for iri in [subject, predicate, object_iri] {
                if term_iris.contains(iri) {
                    matched.insert(iri.to_owned());
                }
            }
            premises.push(format!(
                "[{}] {} {} {}",
                compact_iri(world),
                compact_iri(subject),
                compact_iri(predicate),
                object
            ));
        }
        if matched.is_empty() {
            continue;
        }
        premises.sort();
        premises.dedup();
        let proves_unsatisfiability = axiom
            .object
            .as_iri()
            .and_then(|iri| EmptyClassAssertion::classify(&axiom.predicate, iri))
            == Some(EmptyClassAssertion::Subsumption);
        let object = axiom
            .object
            .as_iri()
            .map(compact_iri)
            .unwrap_or_else(|| gmeow_logic::provenance::term_display(&axiom.object));
        let entailment = gmeow_docs::Entailment {
            rule: compact_iri(&gmeow_logic::explain::canonical_rule_iri(raw_rule)),
            conclusion: format!(
                "[{}] {} {} {}",
                compact_iri(&axiom.world),
                compact_iri(&axiom.subject),
                compact_iri(&axiom.predicate),
                object
            ),
            premises,
            proves_term_unsatisfiable: false,
        };
        for iri in matched {
            let proves_term_unsatisfiable = proves_unsatisfiability && iri == axiom.subject;
            entailments
                .entry(iri)
                .or_default()
                .push(gmeow_docs::Entailment {
                    proves_term_unsatisfiable,
                    ..entailment.clone()
                });
        }
    }
    for entries in entailments.values_mut() {
        entries.sort_by(|a, b| {
            a.conclusion
                .cmp(&b.conclusion)
                .then_with(|| a.rule.cmp(&b.rule))
                .then_with(|| a.premises.cmp(&b.premises))
        });
        entries.dedup();
    }
    Ok(entailments)
}

// The canonical prefix registry (generated from the ontology's prefix config,
// longest-namespace-first). Shared verbatim with the LPG/JSON-LD projections rather
// than hand-maintaining a second, divergent table for the try-it display lines: the
// ONE table lives in the read-side leaf, which is the projections' heaviest consumer.
use gmeow_bundle_view::lpg_prefixes::PREFIXES_BY_LEN;

/// A compact CURIE for a full IRI, or `<iri>` when no known prefix matches. Drawing
/// from the full canonical registry means every external ontology GMEOW links to
/// compacts on the try-it surface, not just the handful of core namespaces.
fn compact_iri(iri: &str) -> String {
    // `PREFIXES_BY_LEN` is longest-namespace-first, so the first namespace the IRI
    // starts with is the most specific prefix.
    for (prefix, ns) in PREFIXES_BY_LEN {
        if let Some(local) = iri.strip_prefix(ns) {
            // Only compact when the local part is a simple name (no slash), so a
            // nested-path IRI is never mangled into a misleading CURIE.
            if !local.contains('/') {
                return format!("{prefix}:{local}");
            }
        }
    }
    format!("<{iri}>")
}

/// Every `*.<ext>` directly under `dir`, sorted by path (empty if the dir is absent).
pub(crate) fn list_files(dir: &Path, ext: &str) -> Result<Vec<PathBuf>, gmeow_errors::Diag> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(stage_err(&format!("read_dir {}: {e}", dir.display()))),
    };
    let dot = format!(".{ext}");
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|e| stage_err(&format!("read_dir entry under {}: {e}", dir.display())))?
            .path();
        if path.is_file() && path.to_string_lossy().ends_with(&dot) {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// Every `slices/<group>/<name>/<sub>/*.ttl` (non-recursive past `<sub>/`), sorted.
pub(crate) fn slice_files(root: &Path, sub: &str) -> Result<Vec<PathBuf>, gmeow_errors::Diag> {
    let slices = root.join("slices");
    let mut out: Vec<PathBuf> = Vec::new();
    let groups = match std::fs::read_dir(&slices) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(stage_err(&format!("read_dir {}: {e}", slices.display()))),
    };
    for group in groups {
        let gpath = group
            .map_err(|e| stage_err(&format!("slices group: {e}")))?
            .path();
        if !gpath.is_dir() {
            continue;
        }
        let names = std::fs::read_dir(&gpath)
            .map_err(|e| stage_err(&format!("read_dir {}: {e}", gpath.display())))?;
        for name in names {
            let npath = name
                .map_err(|e| stage_err(&format!("slices name: {e}")))?
                .path();
            if npath.is_dir() {
                out.extend(list_files(&npath.join(sub), "ttl")?);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Every `slices/<group>/<name>/<file>` (a single well-known FILE directly under
/// each slice dir, e.g. `shapes.ttl`), sorted. Unlike [`slice_files`] — which globs
/// a `<sub>/*.ttl` *directory* — this targets one named file per slice. Mirrors the
/// shacl crate's private `shape_union::slice_shape_files` walk (re-implemented here
/// because it is not `pub`, the same way [`slice_files`] duplicates a walk). A read
/// error HARD-FAILS so a slice subtree is never silently dropped.
pub(crate) fn slice_named_files(
    root: &Path,
    file: &str,
) -> Result<Vec<PathBuf>, gmeow_errors::Diag> {
    let slices = root.join("slices");
    let mut out: Vec<PathBuf> = Vec::new();
    let groups = match std::fs::read_dir(&slices) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(stage_err(&format!("read_dir {}: {e}", slices.display()))),
    };
    for group in groups {
        let gpath = group
            .map_err(|e| stage_err(&format!("slices group: {e}")))?
            .path();
        if !gpath.is_dir() {
            continue;
        }
        let names = std::fs::read_dir(&gpath)
            .map_err(|e| stage_err(&format!("read_dir {}: {e}", gpath.display())))?;
        for name in names {
            let npath = name
                .map_err(|e| stage_err(&format!("slices name: {e}")))?
                .path();
            if npath.is_dir() {
                let candidate = npath.join(file);
                if candidate.is_file() {
                    out.push(candidate);
                }
            }
        }
    }
    out.sort();
    Ok(out)
}

/// `(repo-relative-path, bytes)` members — the path under `root` (cells / tests).
pub(crate) fn members_relpath(
    root: &Path,
    files: &[PathBuf],
) -> Result<Vec<(String, Vec<u8>)>, gmeow_errors::Diag> {
    let mut out: Vec<(String, Vec<u8>)> = Vec::with_capacity(files.len());
    for p in files {
        let rel = p
            .strip_prefix(root)
            .map_err(|_| stage_err(&format!("path {} not under root", p.display())))?
            .to_string_lossy()
            .replace('\\', "/");
        let data =
            std::fs::read(p).map_err(|e| stage_err(&format!("read {}: {e}", p.display())))?;
        out.push((rel, data));
    }
    Ok(out)
}

/// One archive blob: a deterministic USTAR tar over `members`, tagged with `rep`.
pub(crate) fn archive_blob(
    rep: &str,
    members: &[(impl AsRef<str>, impl AsRef<[u8]>)],
) -> Result<BlobRow, gmeow_errors::Diag> {
    Ok(BlobRow {
        data: purrdf::ustar::write_archive_borrowed(
            members
                .iter()
                .map(|(name, bytes)| (name.as_ref(), bytes.as_ref())),
        )
        .map_err(|cause| {
            gmeow_errors::Diag::of_kind(gmeow_gts_profile::error::NativeArchive {
                cause: std::sync::Arc::new(cause),
            })
        })?,
        media_type: ARCHIVE_MEDIA_TYPE.to_string(),
        rep: rep.to_string(),
    })
}

// ── Stage impl ───────────────────────────────────────────────────────────────────

/// The `stage-snapshot` Transform stage: assembles the fully-accumulated
/// multi-named-graph `dist` carrier as an in-memory value and attaches it to its
/// product — it serializes NOTHING (no bytes on the product). The split from the
/// sink lets every fold-reading export leaf consume THIS run's freshly-assembled
/// carrier rather than re-reading the committed file from disk; the sole
/// [`crate::stages::gts_sink::GtsSinkStage`] then presents that carrier as the
/// `generated/dist/gmeow.gts` bytes — the single serialization boundary (the
/// narrow-waist invariant: one Sink, the sole byte writer).
pub struct SnapshotStage {
    consumes: Vec<String>,
}

impl SnapshotStage {
    /// Construct the snapshot stage. It reads the RDF 1.2 statement layer
    /// (`stage-statements`) and the documentation projection (`stage-docs-render`)
    /// products to assemble the structured snapshot, plus `stage-reason` for the
    /// reasoned-closure wiring.
    pub fn new() -> Self {
        Self {
            consumes: vec![
                // The logic compiler's in-memory product: the projection-report loss
                // ledger folds into the bundle as its own named graph and the compile
                // findings union into the diagnostics graph (no disk re-read).
                "stage-compile-logic".to_string(),
                // The external-corpus divergence Findings (graph/conformance):
                // the conformance stage grades the committed corpus's native frozen
                // verdict against the published external verdict and emits the
                // divergences as a gmeow:Finding N-Quads product folded here.
                "stage-conformance".to_string(),
                // The generated constraint catalog `.nq`, folded as the
                // graph/fanout/catalog/constraint-catalog.nq named graph.
                "stage-constraint-catalog".to_string(),
                "stage-docs-render".to_string(),
                // The RDF fanout members ride in from their producing export leaves (the
                // render ran once, in the leaf): profiles / evals scores.ttl / glossary
                // vartrans.ttl / research-object graphs. `rdf_fanout_members` reads them off
                // these products.
                "stage-export-evals".to_string(),
                "stage-export-glossary".to_string(),
                "stage-export-profiles".to_string(),
                "stage-export-research-objects".to_string(),
                // The generated SKOS concept-scheme surface (generated/skos/gmeow-skos.ttl),
                // folded as its own graph/fanout/skos named graph by rdf_fanout_members.
                "stage-export-skos-surface".to_string(),
                // The mappings product carries the FINAL projection-report loss ledger
                // (logic rows ∪ correspondence rows), folded into graph/projection-ledger.
                "stage-mappings".to_string(),
                // The ten math producer graphs (five flagship producers — the R one being
                // the executable r_lift — plus the probability-model seam, p-value
                // tri-slice, Clifford, and the ONNX / proof lift producers), folded
                // into gmeow.gts as their own bundle-internal named graphs (Design A — the
                // producer output ships).
                "stage-math-producers".to_string(),
                // The per-slice authoring-packet corpus (graph/authoring-briefs), folded
                // into gmeow.gts and its fanout twin generated/briefs/authoring-packets.nt.
                "stage-slice-brief".to_string(),
                // The SHACL→JSON-Schema export leaf: its in-memory product
                // carries THIS run's freshly-emitted gmeow.schema.json / .openapi.json
                // bytes, which `build_archive_blobs` folds into the `schemas-archive`
                // blob. Without this edge the snapshot would re-read the (previous-run)
                // committed schema from disk and lag a regenerate behind (the bytes
                // are only flushed to disk AFTER phase 1 returns — run.rs:242-254).
                "stage-export-json-schema".to_string(),
                // The certified GMN training corpus (graph/gmn-training-corpus), folded into
                // gmeow.gts (bundle-internal, dual carriage exactly like graph/goal-directed).
                "stage-gmn-training-corpus".to_string(),
                // The native proof-carrying backward engine's checked answers + proof
                // derivations, folded into the graph/goal-directed named graph of gmeow.gts.
                "stage-goal-directed".to_string(),
                "stage-reason".to_string(),
                // The source self-description graphs (authored default / imports /
                // metadata / alignments / slice-analysis / provenance) are attached by
                // stage-source-load. The presenter reads them without reloading sources.
                "stage-source-load".to_string(),
                "stage-statements".to_string(),
                // The generated term content manifest `.nq`, folded as the
                // graph/fanout/catalog/term-content-manifest.nq named graph.
                "stage-term-manifest".to_string(),
                "stage-validate".to_string(),
                // The dedicated bounded transform evaluates graph/verify against
                // stage-reason's typed result without constructing another closure.
                "stage-verify-attestation".to_string(),
            ],
        }
    }
}

impl Default for SnapshotStage {
    fn default() -> Self {
        Self::new()
    }
}

impl Stage for SnapshotStage {
    fn id(&self) -> &str {
        "stage-snapshot"
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        &self.consumes
    }
    fn cache_policy(&self) -> CachePolicy {
        // Snapshot is a cumulative carrier boundary. Restoring its packed cache
        // requires hydrating the entire aggregate dataset and all typed handles,
        // which measured slower than assembling it from live upstream products.
        // The sync-level manifest owns the zero-work warm path instead.
        CachePolicy::Recompute
    }
    /// The named graphs this stage attaches to the carrier (its delta), from the
    /// single Rust-side attach table; mirrored by the slice module.ttl gmeow:attachesGraph
    /// declarations and verified against the run-time delta by the scheduler.
    fn attaches_graphs(&self) -> &[String] {
        crate::stages::attach::graphs(self.id())
    }
    /// The blob-representation lanes this stage attaches (its delta), from the single
    /// Rust-side attach table; mirrored by gmeow:attachesBlobRep and run-time-verified.
    fn attaches_blob_reps(&self) -> &[String] {
        crate::stages::attach::blob_reps(self.id())
    }
    /// Bind the complete snapshot contract, including required canon admission evidence.
    fn impl_version(&self) -> &str {
        "snapshot.v43-reuse-rooted-documentation"
    }
    fn input_files(&self, root: &Path) -> Result<Vec<PathBuf>, gmeow_errors::Diag> {
        let mut files = Vec::new();
        // REP_SHAPES folds the AUTHORED shape surface (`shapes/*.ttl` +
        // `slices/<g>/<n>/shapes.ttl`) off disk in `build_archive_blobs` (authored
        // sources, allowed) — declare them so an authored-shape edit busts this stage and
        // the sink re-folds the bundle (cache soundness). The GENERATED shape members
        // (validation/result/frame/constraint-shapes) are NO LONGER read from disk: the
        // sink product-sources them from the consumed export-leaf + compile-logic products,
        // whose digests already cover a shape-source edit, so `generated/shapes` is no
        // longer declared here (the stale-disk-fold class this change retires). Likewise
        // REP_AXIOMS is sourced from the `stage-compile-logic` product, so the AXIOM_FILES
        // are not declared here either.
        files.extend(list_files(&root.join("shapes"), "ttl")?);
        files.extend(slice_named_files(root, "shapes.ttl")?);
        files.sort();
        files.dedup();
        Ok(files)
    }
    fn run(&self, input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        // Assemble the terminal carrier ONCE — the single native RdfDataset that every
        // export leaf (N-Quads/TriG/JSON-LD/OKF/LPG/metadata/logic AND the gts export)
        // reads off this product's bundle. NOTHING is serialized here: GTS is exit-only,
        // presented as bytes by the sole terminal writer (`gts_sink::GtsSinkStage`),
        // never by this stage — the snapshot product carries the carrier, no byte lane.
        let bundle = self.prepare_snapshot_before_digest(input)?;
        // Return free pages from assembly before hashing and from hashing before publication.
        crate::memory_record::keep(crate::scheduler::reclaim_allocator_slack(
            self.id(),
            Some("publish-native-handles"),
        ));
        let product = StageProduct::from_bundle(self.id(), bundle)?;
        crate::memory_record::keep(crate::scheduler::reclaim_allocator_slack(
            self.id(),
            Some("digest-stage-product"),
        ));
        Ok(StageOutput::new(product))
    }

    fn prepare_snapshot_before_digest(
        &self,
        input: StageInput<'_>,
    ) -> gmeow_errors::Result<std::sync::Arc<purrdf::PipelineBundle<crate::bundle::PipelineHandle>>>
    {
        let carrier = crate::node::measure_stage_phase(self.id(), "assemble-carrier", || {
            assemble_carrier(input.upstream)
        })?;
        let bundle = crate::node::measure_stage_phase(self.id(), "publish-native-handles", || {
            build_snapshot_bundle(carrier, input.upstream)
        })?;
        Ok(std::sync::Arc::new(bundle))
    }
}

/// Borrow the admitted compiler result shared by carrier construction and handle publication.
pub(crate) fn compiled_logic_program(
    upstream: &BTreeMap<String, StageProduct>,
) -> Result<&std::sync::Arc<gmeow_logic_compile::ir::LogicProgram>, gmeow_errors::Diag> {
    let compile = upstream
        .get("stage-compile-logic")
        .ok_or_else(|| stage_err("missing stage-compile-logic product for the Logic handle"))?;
    let entry = compile
        .handle(crate::stages::compile_logic::GRAPH_LOGIC)
        .ok_or_else(|| stage_err("stage-compile-logic product carries no Logic handle"))?;
    let program = entry.payload.logic_program().ok_or_else(|| {
        stage_err("stage-compile-logic handle for graph/logic carries no compiled program")
    })?;
    Ok(program)
}

/// Build the snapshot product bundle: the fully-assembled carrier dataset — this stage
/// attaches NO byte artifacts (the sole terminal `gts_sink` serializes the carrier to
/// `gmeow.gts`) — whose `graph/logic` and `graph/reasoning` named graphs are the
/// canonical program and reasoning projections, with their native handles
/// re-pinned to the assembled graphs. Relational and correspondence programs keep
/// their own handles; diagnostics share both original producers' final reports.
///
/// Each handle's payload is taken from its upstream product's handle (never
/// re-compiled / re-run); the backing graph is re-derived from the SAME projection the
/// snapshot folded, so each pinned digest is a pure function of that projection alone.
/// A missing handle or a digest mismatch HARD-fails (no-optionality, fail-closed).
fn build_snapshot_bundle(
    carrier: std::sync::Arc<purrdf::RdfDataset>,
    upstream: &BTreeMap<String, StageProduct>,
) -> Result<purrdf::PipelineBundle<crate::bundle::PipelineHandle>, gmeow_errors::Diag> {
    // Borrow both complete report publications while their producers are live.
    // Only these Arcs survive with the snapshot after source-carrier release.
    let diagnostics = crate::bundle::snapshot_diagnostics(upstream)?;
    // ── the Logic handle payload + its backing graph/logic projection ────────────
    let compile = upstream
        .get("stage-compile-logic")
        .ok_or_else(|| stage_err("missing stage-compile-logic product for the Logic handle"))?;
    let program = std::sync::Arc::clone(compiled_logic_program(upstream)?);

    // ── the RelationalCore handle payload + its backing graph/relational-core ─────
    let rc_entry = compile
        .handle(crate::stages::compile_logic::GRAPH_RELATIONAL_CORE)
        .ok_or_else(|| stage_err("stage-compile-logic product carries no RelationalCore handle"))?;
    let crate::bundle::PipelineHandle::RelationalCore(rc_program) = &rc_entry.payload else {
        return Err(stage_err(
            "stage-compile-logic handle for graph/relational-core is not the RelationalCore arm",
        ));
    };
    let rc_program = rc_program.clone();

    // ── the Correspondence handle payload + its backing graph/correspondence ──────
    let corr_entry = compile
        .handle(crate::stages::compile_logic::GRAPH_CORRESPONDENCE)
        .ok_or_else(|| stage_err("stage-compile-logic product carries no Correspondence handle"))?;
    let crate::bundle::PipelineHandle::Correspondence(corr_program) = &corr_entry.payload else {
        return Err(stage_err(
            "stage-compile-logic handle for graph/correspondence is not the Correspondence arm",
        ));
    };
    let corr_program = corr_program.clone();

    // ── the Reasoning handle payload + its backing graph/reasoning projection ─────
    let reason = upstream
        .get("stage-reason")
        .ok_or_else(|| stage_err("missing stage-reason product for the Reasoning handle"))?;
    let reason_entry = reason
        .handle(gmeow_logic::result_rdf::GRAPH_REASONING)
        .ok_or_else(|| stage_err("stage-reason product carries no Reasoning handle"))?;
    let crate::bundle::PipelineHandle::Reasoning(result) = &reason_entry.payload else {
        return Err(stage_err(
            "stage-reason handle for graph/reasoning is not the Reasoning arm",
        ));
    };
    let result = result.clone();

    // The bundle's dataset IS the assembled snapshot carrier (the whole snapshot, the same
    // value serialized to gmeow.gts) — never a second, partial assembly. The carried
    // graph/logic + relational-core + correspondence + reasoning are already folded into
    // it, so each typed handle re-pins to ITS graph in the carrier (digest hard-checked).
    // The snapshot product carries the carrier ALONE — no byte artifacts (only the
    // terminal `gts_sink` emits bytes), so the artifact map is empty by construction.
    let mut bundle = crate::bundle::bundle_from_artifacts_over(
        carrier,
        BTreeMap::new(),
        DatasetProvenance::new(),
    );
    crate::bundle::pin_diagnostics(&mut bundle, "stage-snapshot", diagnostics)?;
    let pinned_logic =
        crate::node::measure_stage_phase("stage-snapshot", "digest-logic-handle", || {
            bundle.graph_digest(
                crate::stages::compile_logic::GRAPH_LOGIC,
                &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
            )
        })?;
    bundle
        .pin_handle(
            crate::stages::compile_logic::GRAPH_LOGIC,
            crate::bundle::PipelineHandle::Logic(program),
            pinned_logic,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .map_err(|e| stage_err(&format!("re-pin Logic handle on snapshot product: {e}")))?;
    let pinned_reasoning =
        crate::node::measure_stage_phase("stage-snapshot", "digest-reasoning-handle", || {
            bundle.graph_digest(
                gmeow_logic::result_rdf::GRAPH_REASONING,
                &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
            )
        })?;
    bundle
        .pin_handle(
            gmeow_logic::result_rdf::GRAPH_REASONING,
            crate::bundle::PipelineHandle::Reasoning(result),
            pinned_reasoning,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .map_err(|e| stage_err(&format!("re-pin Reasoning handle on snapshot product: {e}")))?;
    let pinned_rc =
        crate::node::measure_stage_phase("stage-snapshot", "digest-relational-handle", || {
            bundle.graph_digest(
                crate::stages::compile_logic::GRAPH_RELATIONAL_CORE,
                &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
            )
        })?;
    bundle
        .pin_handle(
            crate::stages::compile_logic::GRAPH_RELATIONAL_CORE,
            crate::bundle::PipelineHandle::RelationalCore(rc_program),
            pinned_rc,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .map_err(|e| {
            stage_err(&format!(
                "re-pin RelationalCore handle on snapshot product: {e}"
            ))
        })?;
    let pinned_corr =
        crate::node::measure_stage_phase("stage-snapshot", "digest-correspondence-handle", || {
            bundle.graph_digest(
                crate::stages::compile_logic::GRAPH_CORRESPONDENCE,
                &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
            )
        })?;
    bundle
        .pin_handle(
            crate::stages::compile_logic::GRAPH_CORRESPONDENCE,
            crate::bundle::PipelineHandle::Correspondence(corr_program),
            pinned_corr,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .map_err(|e| {
            stage_err(&format!(
                "re-pin Correspondence handle on snapshot product: {e}"
            ))
        })?;
    Ok(bundle)
}

/// Build the per-quad provenance sidecar for the authored base graph, GATE it
/// (every authored quad must carry ≥1 occurrence — an unattributed quad is a HARD
/// FAIL, no-optionality), and project its PUBLIC projection into the deterministic
/// `graph/provenance` N-Triples. Only public unit names/IRIs + kinds +
/// artifact paths reach the projection — NO runtime `UnitId` / `ArtifactId` /
/// `OriginSetId` (S0.5). The fixed carrier-lane manifest + the realized process
/// vocab (`logic:Plan` / `logic:ActionSchema` / `logic:Enactment`) round it out.
fn build_provenance_projection(
    sources: &crate::stages::source_load::ParsedAuthoredSources,
) -> Result<String, gmeow_errors::Diag> {
    let (prov, expected) = crate::stages::source_load::attributed_parsed_provenance(sources)?;
    // The hard-fail gate: every authored quad has ≥1 stage-origin occurrence and every
    // occurrence references a registered unit + artifact. A violation aborts the build.
    purrdf::provenance::check_provenance(&prov, &expected).map_err(|errors| {
        stage_err(&format!(
            "provenance gate: {} authored quad(s) unattributed or mis-attributed: {}",
            errors.len(),
            errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("; ")
        ))
    })?;
    Ok(crate::stages::provenance_graph::project_provenance_graph(
        &prov.public_projection(),
    ))
}

/// Route the complete selected RDF surface into the carrier graph `graph_iri`.
/// Ordinary quads, reifier declarations and statement annotations all acquire
/// that graph, preserving their terms, within-input blank identities and ordinary
/// quad locations. The destination is declared even when the selected input has
/// no rows; source graph declarations collapse into that destination.
///
/// This is explicit graph placement, not a merge preserving source worlds. A
/// carrier subgraph extracted with [`RdfDataset::project_graph`](purrdf::RdfDataset::project_graph)
/// returns with its complete statement layer in its original carrier graph,
/// never in the authored default graph. Changing placement changes RDF graph
/// ownership and its commitments; it does not promise unchanged dataset bytes.
pub(crate) fn rooted_in_graph(
    src: &purrdf::RdfDataset,
    graph_iri: &str,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    use purrdf::{RdfDatasetBuilder, RdfTerm};
    let graph = RdfTerm::Iri(graph_iri.to_owned());
    let mut builder = RdfDatasetBuilder::new();
    let destination = builder.intern_iri(graph_iri)?;
    builder.declare_named_graph(destination)?;
    for mut quad in src.owned_quads() {
        quad.graph_name = Some(graph.clone());
        builder.push_owned_quad(&quad)?;
    }
    for mut reifier in src.owned_reifiers() {
        reifier.graph = Some(graph.clone());
        builder.push_owned_reifier(&reifier)?;
    }
    for mut annotation in src.owned_annotations() {
        annotation.graph = Some(graph.clone());
        builder.push_owned_annotation(&annotation)?;
    }
    builder
        .freeze()
        .map_err(|e| stage_err(&format!("re-root carrier graph <{graph_iri}>: {e}")))
}

#[cfg(test)]
#[path = "carrier_rooting_tests.rs"]
mod rooted_graph_tests;

// ── default graph (authored ontology, NO imports) ───────────────────────────────

/// The localizable predicates shared with `gmeow-docs` i18n compilation: the
/// vocabulary surface a slice `.po` catalog may translate. Single authority in
/// `gmeow-validate`; imported here so the carrier and the i18n/Check-2 surfaces
/// cannot drift.
use gmeow_validate::localizable::LOCALIZABLE_PREDICATES;

/// Load `ontology/gmeow.ttl` + every slice `module.ttl` into one store, merge the
/// slice `.po` translations onto its localizable literals, and return canonical
/// N-Quads. This is `load_merged_graph(include_imports=False)` followed by
/// `merge_terms(graph, po_paths)` — the committed default graph is multilingual.
fn load_authored_default(
    root: &Path,
    sources: &crate::stages::source_load::ParsedAuthoredSources,
) -> Result<Vec<u8>, gmeow_errors::Diag> {
    // The required root belongs to this exact parsed selection. Do not reread a
    // document after its dataset and source identity have already been admitted.
    if !sources
        .sources()
        .iter()
        .any(|source| matches!(source.kind, purrdf::provenance::OriginKind::RootOntology))
    {
        return Err(stage_err(
            "authored default graph requires ontology/gmeow.ttl",
        ));
    }
    let base = sources.authored_dataset()?;

    // The merged default graph as a flat native quad list (the union's standardized
    // blank labels), onto which multilingual translations are folded natively.
    // Documentation guide digests are external projection metadata and do not enter
    // the logical bundle.
    let mut quads = flat_rdf_quads_from_dataset(&base);
    merge_translations(root, &mut quads)?;

    let dataset = purrdf::dataset_from_quads(&quads)
        .map_err(|e| stage_err(&format!("authored default graph freeze: {e}")))?;
    dataset_to_nquads(&dataset)
}

/// Merge the slice `.po` translations into the default-graph quad list, mirroring
/// `merge_terms`: for every base-graph localizable literal `(iri, predicate)`, add a
/// translated literal `(iri, predicate, "msgstr"@<internal-tag>)` for each language
/// that translates it. The translation index + the BCP-47 → `x-gmeow-*` tag map come
/// from the native `gmeow_docs::Translations` (the same catalog the docs render).
///
/// The scan is over the pre-translation base quads (a snapshot taken before any
/// additions), so a translated literal is never itself re-scanned — matching the
/// original `quads_for_pattern` view of the base store.
fn merge_translations(root: &Path, quads: &mut Vec<RdfQuad>) -> Result<(), gmeow_errors::Diag> {
    let catalog = purrdf::slice::SliceCatalog::discover(
        &root.join("slices"),
        gmeow_ns::gmeow_slice_vocab(),
        &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
    )
    .map_err(|e| stage_err(&format!("slice catalog: {e}")))?;
    let translation_sources = gmeow_docs::ontology_catalogs::for_repository(root, &catalog)?;
    let translations =
        gmeow_docs::Translations::from_ontology_catalogs(&catalog, &translation_sources)?;
    let langs: Vec<String> = translations.languages().to_vec();
    if langs.is_empty() {
        return Ok(());
    }
    let localizable: std::collections::BTreeSet<&str> =
        LOCALIZABLE_PREDICATES.iter().copied().collect();

    // The base-graph localizable literals: `(subject_iri, predicate_iri)` whose object
    // is a literal (the allowed-keys set of merge_terms). Scanned over the base quads
    // only; additions are appended afterwards.
    let mut additions: Vec<RdfQuad> = Vec::new();
    for quad in quads.iter() {
        let pred = quad.predicate.as_str();
        if !localizable.contains(pred) {
            continue;
        }
        let RdfTerm::Iri(subject) = &quad.subject else {
            continue;
        };
        let RdfTerm::Literal(english) = &quad.object else {
            continue;
        };
        for lang in &langs {
            if let Some(msgstr) = translations.lookup(subject, pred, &english.lexical_form, lang) {
                let tag = translations.internal_tag(lang);
                additions.push(RdfQuad::new(
                    RdfTerm::iri(subject.clone()),
                    pred.to_owned(),
                    RdfTerm::literal(RdfLiteral::language_tagged(msgstr, tag)),
                ));
            }
        }
    }
    quads.extend(additions);
    Ok(())
}

// ── imports (graph/imports) ─────────────────────────────────────────────────────

fn load_imports(
    root: &Path,
    sources: &crate::stages::source_load::ParsedAuthoredSources,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    // The selected imports directory remains required, including when empty.
    if !std::fs::metadata(root.join("imports"))?.is_dir() {
        return Err(stage_err("imports source is not a directory"));
    }
    let imports = sources.imports_dataset()?;
    normalize_dataset_xsd(imports.as_ref())
}

// ── metadata (graph/metadata) ───────────────────────────────────────────────────

fn load_metadata(root: &Path) -> Result<Vec<u8>, gmeow_errors::Diag> {
    let path = root.join("metadata").join("gmeow-self.ttl");
    turtle_to_nquads(&std::fs::read(&path)?)
}

// ── slice-analysis (graph/slice-analysis) ───────────────────────────────────────

/// Discover the authored slice catalog ONCE per self-description build. Both
/// [`build_slice_analysis`] and [`build_grounding_seams`] read it (the ownership
/// report and the seam registry are two projections of the same authored manifests),
/// so discovering it here keeps the manifest parse a transform-once step
/// (PIPELINE_SPINE §3.2) instead of one parse per derived graph.
fn discover_slice_catalog(root: &Path) -> Result<purrdf::slice::SliceCatalog, gmeow_errors::Diag> {
    let slices_dir = root.join("slices");
    purrdf::slice::SliceCatalog::discover(
        &slices_dir,
        gmeow_ns::gmeow_slice_vocab(),
        &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
    )
    .map_err(|e| stage_err(&format!("slice catalog discover: {e}")))
}

/// Build the `gmeow:graph/slice-analysis` graph via the native ownership
/// analyzer — the Rust twin of `gts_gen.build_slice_analysis_graph`. The analyzer
/// reads AUTHORED slices only; `authored_nq` (the authored base graph as text)
/// feeds the emitter's self-attestation guard.
fn build_slice_analysis(
    catalog: &purrdf::slice::SliceCatalog,
    authored_nq: &[u8],
) -> Result<Vec<u8>, gmeow_errors::Diag> {
    use purrdf::slice::{
        OwnershipAnalyzer, OwnershipStatus, ToolchainContext, emit_analysis_graph,
    };

    let report = OwnershipAnalyzer::new(catalog)
        .analyze()
        .map_err(|e| stage_err(&format!("ownership analysis: {e}")))?;

    // tier map + every authored artifact raw digest (mirror PyOwnershipAnalyzer).
    let mut tier_of: std::collections::HashMap<purrdf::slice::SliceIri, u8> =
        std::collections::HashMap::new();
    let mut raw_digests: Vec<String> = Vec::new();
    for record in catalog.records() {
        tier_of.insert(
            record.manifest.slice_iri.clone(),
            tier_priority(record.manifest.tier.as_ref()),
        );
        for artifact in &record.artifacts {
            raw_digests.push(artifact.raw_digest.clone());
        }
    }
    raw_digests.sort_unstable();
    let digests: Vec<&str> = raw_digests.iter().map(String::as_str).collect();

    let term_count_of = |slice: &purrdf::slice::SliceIri| -> usize {
        report
            .ownership
            .values()
            .filter(|o| {
                matches!(o.status, OwnershipStatus::Validated) && &o.declared_owner == slice
            })
            .count()
    };
    let tier_lookup =
        |slice: &purrdf::slice::SliceIri| -> u8 { tier_of.get(slice).copied().unwrap_or(2) };

    let version = ontology_version(authored_nq)?;
    let toolchain = ToolchainContext::new(&version, "dist");
    // The self-attestation guard rejects the analysis graph being fed as its own INPUT
    // (a mention of graph/slice-analysis as CONTENT). The pipeline slice's
    // gmeow:attachesGraph declarations name every carrier graph a stage attaches —
    // including graph/slice-analysis — as a benign object of a declaration triple, not as
    // analysis-graph content. Drop exactly those declaration QUADS (matched on the parsed
    // PREDICATE term, not a text substring) from the guard text so a legitimate attach
    // declaration does not false-trigger the guard while a real content mention of the
    // string elsewhere (a literal, a comment, a non-predicate position) is preserved
    // faithfully; the guard's real purpose (catching the analysis graph re-consumed as
    // input) is intact, and the analysis itself reads `report.edges` + digests, never
    // this text.
    let attaches_graph_pred = format!("{GMEOW_NS}attachesGraph");
    let authored_text: String = parse_nq(authored_nq)?
        .iter()
        .filter(|quad| quad.predicate != attaches_graph_pred)
        .map(|quad| format!("{} <{}> {} .", quad.subject, quad.predicate, quad.object))
        .collect::<Vec<_>>()
        .join("\n");
    let mut graph = emit_analysis_graph(
        &gmeow_ns::gmeow_slice_vocab(),
        &report.edges,
        &authored_text,
        &digests,
        &toolchain,
        tier_lookup,
        term_count_of,
    )
    .map_err(|e| stage_err(&format!("slice-analysis emit: {e}")))?;

    // Peerage+seam coverage verdict: `gmeow_validate::slice_peerage::classify` joins
    // every undeclared semantic dependency edge in `report` to the grounding-peerage
    // relation + seam registry read off `catalog` and computes, among other things,
    // exactly which crossings ride a registered seam (`PeerageClassification::crossings`).
    // That verdict already gates `make validate`; ship it as DATA too (maximal
    // information flow / dogfooding — see `gmeow:crossingCoverage` in
    // `slices/vocabulary.ttl`) rather than discarding it once the gate has run. A
    // classification failure here is the same internal-invariant HARD FAIL
    // `classify` documents (a diagnostic/edge join that cannot total) — propagate it,
    // never swallow it.
    let classification = gmeow_validate::slice_peerage::classify(&report, catalog)?;
    graph
        .turtle_body
        .push_str(&crossing_coverage_turtle(&classification.crossings));

    // The emitter returns a Turtle body; normalize to N-Quads natively so the builder
    // ingests it the same way as every other named-graph source.
    turtle_to_nquads(graph.turtle_body.as_bytes())
}

// ── grounding seams (graph/grounding-seams) ─────────────────────────────────────

/// Build the [`GRAPH_GROUNDING_SEAMS`] graph: the authored `gmeow:Seam` registry,
/// re-projected losslessly as shippable RDF.
///
/// The seam records come from `gmeow_validate::slice_peerage::seam_registry` — the SAME
/// catalog-scoped reader `classify` uses for the `make validate` peerage gate and the R7
/// seam-registry drift gate. One reader, so the gate and the shipped data can never
/// disagree about what the registry says (a second parser here would be exactly the
/// forbidden second source of truth).
fn build_grounding_seams(
    catalog: &purrdf::slice::SliceCatalog,
) -> Result<Vec<u8>, gmeow_errors::Diag> {
    let seams = gmeow_validate::slice_peerage::seam_registry(catalog)?;
    turtle_to_nquads(grounding_seams_turtle(&seams).as_bytes())
}

/// Deterministic Turtle for the grounding seam registry: one `gmeow:Seam` block per
/// authored seam, carrying every `rdfs:label` (with its language tag), every
/// `gmeow:seamDirection` leg as a blank node with its `gmeow:seamFromSlice` /
/// `gmeow:seamToSlice`, every `gmeow:seamCarryingTerm`, and every `gmeow:seamOwningDoc` —
/// the WHOLE registry, so a bundle-only consumer reconstructs it without the repository.
///
/// **Determinism.** Seams are sorted by IRI and every multi-valued field is sorted before
/// emission, and the direction legs' blank-node labels are `_:seamdir{i}` assigned from
/// the globally sorted `(seam IRI, from, to)` key — mirroring `crossing_coverage_turtle`'s
/// `_:cov{i}` and `emit_analysis_graph`'s `_:dep{i}` conventions. Same input ⇒ identical
/// bytes, whatever order the catalog yielded its records in.
///
/// Every triple uses a FULL IRI (never a `@prefix`-relative CURIE) so the body needs no
/// prefix block and is safe to concatenate. Returns the empty string for an empty registry
/// (no-optionality: absence of data is absence of output, never a placeholder record).
fn grounding_seams_turtle(seams: &[gmeow_validate::slice_peerage::SeamRecord]) -> String {
    use std::fmt::Write;

    /// `rdfs:label` as a full IRI (the emitted body declares no prefixes).
    const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";

    // Sorted by the WHOLE record (`SeamRecord`'s derived `Ord` leads with the seam IRI), so
    // the block order is a function of the authored data alone. `dedup` removes only EXACT
    // duplicates: two distinct records that happen to share an IRI (a seam registered in
    // two grounding manifests) both emit, and the parser unions them — nothing is dropped.
    let mut sorted: Vec<&gmeow_validate::slice_peerage::SeamRecord> = seams.iter().collect();
    sorted.sort();
    sorted.dedup();

    // Every direction leg, keyed globally by `(seam IRI, from, to)` and sorted BEFORE index
    // assignment, so each leg's `_:seamdir{i}` label is a pure function of the authored data
    // rather than of iteration order (`crossing_coverage_turtle`'s `_:cov{i}` convention).
    let mut legs: Vec<(&str, &str, &str)> = Vec::new();
    for seam in &sorted {
        for (from, to) in &seam.directions {
            legs.push((seam.iri.as_str(), from.as_str(), to.as_str()));
        }
    }
    legs.sort_unstable();
    legs.dedup();
    let leg_label = |leg: (&str, &str, &str)| -> String {
        let idx = legs
            .binary_search(&leg)
            .expect("every emitted direction leg is in the globally sorted leg table");
        format!("_:seamdir{idx}")
    };

    let mut body = String::new();
    for seam in &sorted {
        // The seam's predicate-object list, assembled as a Vec so the ` ;` separators and the
        // final ` .` terminator are structural — never a branch on which fields are present.
        let mut pairs: Vec<String> = vec![format!("a <{GMEOW_NS}Seam>")];
        for (value, language) in &seam.labels {
            let literal = match language {
                Some(tag) => format!("\"{}\"@{tag}", escape_turtle_literal(value)),
                None => format!("\"{}\"", escape_turtle_literal(value)),
            };
            pairs.push(format!("<{RDFS_LABEL}> {literal}"));
        }
        for (from, to) in &seam.directions {
            pairs.push(format!(
                "<{GMEOW_NS}seamDirection> {}",
                leg_label((seam.iri.as_str(), from.as_str(), to.as_str()))
            ));
        }
        for term in &seam.carrying_term_iris {
            pairs.push(format!("<{GMEOW_NS}seamCarryingTerm> <{term}>"));
        }
        for doc in &seam.owning_docs {
            pairs.push(format!(
                "<{GMEOW_NS}seamOwningDoc> \"{}\"",
                escape_turtle_literal(doc)
            ));
        }
        writeln!(body, "<{}>", seam.iri).unwrap();
        writeln!(body, "    {} .", pairs.join(" ;\n    ")).unwrap();
        writeln!(body).unwrap();
    }
    // The direction legs themselves, one blank-node block each, emitted in the same globally
    // sorted order their labels were assigned from.
    for leg in &legs {
        let (_, from, to) = *leg;
        writeln!(body, "{}", leg_label(*leg)).unwrap();
        writeln!(body, "    <{GMEOW_NS}seamFromSlice> <{from}> ;").unwrap();
        writeln!(body, "    <{GMEOW_NS}seamToSlice> <{to}> .").unwrap();
        writeln!(body).unwrap();
    }
    body
}

/// Escape a string to a valid Turtle quoted-literal body (without the surrounding
/// quotes). Mirrors `term_manifest::escape_literal`.
fn escape_turtle_literal(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

#[path = "carrier.grounding_seams_turtle_tests.rs"]
#[cfg(test)]
mod grounding_seams_turtle_tests;

/// Deterministic Turtle for the shipped `gmeow:crossingCoverage` verdict: one
/// record per covered peered crossing (`from`, `to`, covering seam, covered term),
/// using a stable `_:cov{i}` blank-node label per record — mirroring
/// `emit_analysis_graph`'s own `_:dep{i}` convention. Records are sorted by
/// `(from, to, seam, term)` BEFORE index assignment, so the emitted bytes never
/// depend on `PeerageClassification::crossings`' incoming (HashMap-adjacent
/// iteration) order. Every triple uses a FULL IRI (never a `@prefix`-relative
/// CURIE) so the snippet is safe to concatenate onto `AnalysisGraph::turtle_body`
/// verbatim regardless of that body's own prefix declarations. Returns the empty
/// string for no covered crossings (no-optionality: absence of data is absence of
/// output, never an empty placeholder record).
fn crossing_coverage_turtle(covered: &[gmeow_validate::slice_peerage::CrossingCoverage]) -> String {
    use std::fmt::Write;

    let mut records: Vec<(&str, &str, &str, &str)> = covered
        .iter()
        .map(|c| {
            (
                c.from_slice.as_str(),
                c.to_slice.as_str(),
                c.seam_iri.as_str(),
                c.term.as_str(),
            )
        })
        .collect();
    records.sort_unstable();
    records.dedup();

    let mut body = String::new();
    for (i, (from, to, seam, term)) in records.iter().enumerate() {
        writeln!(body, "_:cov{i}").unwrap();
        writeln!(body, "    a <{GMEOW_NS}crossingCoverage> ;").unwrap();
        writeln!(body, "    <{GMEOW_NS}coveredEdgeFrom> <{from}> ;").unwrap();
        writeln!(body, "    <{GMEOW_NS}coveredEdgeTo> <{to}> ;").unwrap();
        writeln!(body, "    <{GMEOW_NS}coveringSeam> <{seam}> ;").unwrap();
        writeln!(body, "    <{GMEOW_NS}coveredTerm> <{term}> .").unwrap();
        writeln!(body).unwrap();
    }
    body
}

#[path = "carrier.crossing_coverage_turtle_tests.rs"]
#[cfg(test)]
mod crossing_coverage_turtle_tests;

fn tier_priority(tier: Option<&purrdf::slice::SliceTier>) -> u8 {
    use purrdf::slice::SliceTier;
    match tier {
        Some(SliceTier::Core) => 0,
        Some(SliceTier::Extension) => 1,
        Some(SliceTier::Domain) | Some(SliceTier::Unknown(_)) | None => 2,
    }
}

/// The authored ontology `owl:versionInfo` (a hard requirement — never defaulted).
fn ontology_version(authored_nq: &[u8]) -> Result<String, gmeow_errors::Diag> {
    let onto = GMEOW_NS.trim_end_matches('/');
    let version_info = "http://www.w3.org/2002/07/owl#versionInfo";
    for quad in parse_nq(authored_nq)? {
        if let RdfTerm::Iri(subject) = &quad.subject
            && subject == onto
            && quad.predicate.as_str() == version_info
            && let RdfTerm::Literal(l) = &quad.object
        {
            return Ok(l.lexical_form.clone());
        }
    }
    Err(stage_err(&format!(
        "authored ontology {GMEOW_NS} has no owl:versionInfo"
    )))
}

// ── alignments (graph/alignments) ───────────────────────────────────────────────

/// Build the SSSOM alignment-axiom graph: one `(subject, predicate, object)`
/// triple per SSSOM data row with CURIEs expanded through the per-file
/// `# curie_map:` header, deduplicated. Sourced from THIS run's `stage-mappings`
/// product artifacts (`generated/mappings/*.sssom.tsv`), NOT the committed disk files:
/// the alignment graph is a projection of the freshly-compiled SSSOM, so reading disk
/// here would carry the last-committed mappings forever (the stale-disk-fold class).
/// The mappings stage builds `graph/alignments` from this helper and unions it into its
/// product; the presenter and the reasoning EDB read it back via `producer_graph`.
pub(crate) fn alignment_nquads_from_artifacts(
    artifacts: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<u8>, gmeow_errors::Diag> {
    // BTreeMap iterates by key (repo-relative path), so the `generated/mappings/*.sssom.tsv`
    // are visited in the same sorted order the former disk `read_dir(...).sort()` produced.
    let mut quads: Vec<RdfQuad> = Vec::new();
    for (path, bytes) in artifacts {
        if !(path.starts_with("generated/mappings/") && path.ends_with(".sssom.tsv")) {
            continue;
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|e| stage_err(&format!("sssom {path} is not utf-8: {e}")))?;
        for (s, p, o) in alignment_rows(text)? {
            quads.push(RdfQuad::new(RdfTerm::iri(s), p, RdfTerm::iri(o)));
        }
    }
    let dataset = purrdf::dataset_from_quads(&quads)
        .map_err(|e| stage_err(&format!("alignment graph freeze: {e}")))?;
    dataset_to_nquads(&dataset)
}

/// Parse one SSSOM TSV into `(subject_iri, predicate_iri, object_iri)` rows,
/// expanding CURIEs through the file's `# curie_map:` header block.
fn alignment_rows(text: &str) -> Result<Vec<(String, String, String)>, gmeow_errors::Diag> {
    let mut curie_map: BTreeMap<String, String> = BTreeMap::new();
    let mut in_curie_map = false;
    let mut header: Option<Vec<String>> = None;
    let mut rows: Vec<(String, String, String)> = Vec::new();

    for line in text.lines() {
        if let Some(rest) = line.strip_prefix('#') {
            let trimmed = rest.trim();
            if trimmed == "curie_map:" {
                in_curie_map = true;
                continue;
            }
            if in_curie_map {
                // `#   prefix: namespace` — two leading spaces then `prefix: ns`.
                if let Some((prefix, ns)) = trimmed.split_once(':') {
                    // Only treat as a curie-map entry if it looks like `name: uri`.
                    let prefix = prefix.trim();
                    let ns = ns.trim();
                    if !prefix.is_empty() && (ns.contains("://") || ns.starts_with("urn:")) {
                        curie_map.insert(prefix.to_string(), ns.to_string());
                        continue;
                    }
                }
                // A non-curie header line ends the curie_map block.
                in_curie_map = false;
            }
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<String> = line.split('\t').map(str::to_string).collect();
        if header.is_none() {
            header = Some(cols);
            continue;
        }
        let head = header.as_ref().unwrap();
        let get = |name: &str| -> Option<&str> {
            head.iter()
                .position(|h| h == name)
                .and_then(|i| cols.get(i).map(String::as_str))
        };
        let (Some(s), Some(p), Some(o)) =
            (get("subject_id"), get("predicate_id"), get("object_id"))
        else {
            continue;
        };
        if s.is_empty() || p.is_empty() || o.is_empty() {
            continue;
        }
        rows.push((
            expand_curie(s, &curie_map)?,
            expand_curie(p, &curie_map)?,
            expand_curie(o, &curie_map)?,
        ));
    }
    Ok(rows)
}

/// Expand a `prefix:local` CURIE through `curie_map` (an already-absolute IRI
/// passes through). Mirrors `mappings.expand_curie`.
fn expand_curie(
    curie: &str,
    curie_map: &BTreeMap<String, String>,
) -> Result<String, gmeow_errors::Diag> {
    if curie.starts_with("http://") || curie.starts_with("https://") || curie.starts_with("urn:") {
        return Ok(curie.to_string());
    }
    if let Some((prefix, local)) = curie.split_once(':')
        && let Some(ns) = curie_map.get(prefix)
    {
        return Ok(format!("{ns}{local}"));
    }
    Err(stage_err(&format!("unresolvable CURIE {curie:?}")))
}

// ── small helpers ───────────────────────────────────────────────────────────────

/// Canonicalize the authored graph and restore its complete native statement layer
/// before checking the snapshot writer's ordinary-quad representability boundary.
fn canonical_authored_base(
    authored: &[u8],
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    let authored_canon = canonicalize_nq(authored, "base")?;
    let base = parse_dataset(authored_canon.as_bytes(), "application/n-quads", None)
        .map_err(|error| stage_err(&format!("base parse: {error}")))?;
    reject_base_quoted_triples(&base, "<default>")?;
    Ok(base)
}

/// Native reifier bindings carry their quotation in the statement table. Only
/// ordinary quads reach the snapshot's plain term slots; quotes there still fail
/// closed. Flattening the binding table for this check would reject valid RDF 1.2.
fn reject_base_quoted_triples(
    dataset: &purrdf::RdfDataset,
    graph_name: &str,
) -> Result<(), gmeow_errors::Diag> {
    if let Some(quad) = dataset.owned_quads().find(|quad| {
        matches!(&quad.subject, RdfTerm::Triple(_)) || matches!(&quad.object, RdfTerm::Triple(_))
    }) {
        return Err(stage_err(&format!(
            "graph {graph_name} carries a quoted-triple (<<>>) term that the base-quad fold \
             would not represent; the RDF-1.2 statement layer must ride the reifier/annotation \
             tables, not a base quad: {quad:?}"
        )));
    }
    Ok(())
}

/// Canonicalize a graph's blank-node labels under RDFC-1.0, returning N-Quads.
/// Mirrors `compile_gts`'s `to_canonical_graph` before each `add_graph`.
fn canonicalize_nq(nq_bytes: &[u8], _scope: &str) -> Result<String, gmeow_errors::Diag> {
    // Native full RDFC-1.0, replacing oxrdf `Dataset::canonicalize`.
    // `canonical_flat_nquads` parses → flattens the RDF 1.2 statement overlay → RDFC-1.0
    // canonicalizes, byte-identical to the prior oxigraph `canonicalize_quads` flat path
    // (conformant SHA-256 RDFC-1.0, identical blank labeling). The returned N-Quads lines
    // are already `.`-terminated and bytewise-sorted.
    let dataset = parse_dataset(nq_bytes, "application/n-quads", None)
        .map_err(|e| stage_err(&format!("canonicalize parse: {e}")))?;
    purrdf::canonical_flat_nquads(
        &dataset,
        &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
    )
    .map(|canonical| canonical.nquads().to_owned())
    .map_err(|e| stage_err(&format!("canonicalize: {e}")))
}

fn parse_nq(bytes: &[u8]) -> Result<Vec<RdfQuad>, gmeow_errors::Diag> {
    parse_rdf(bytes, "application/n-quads")
}

/// Parse RDF text of `media_type` into a flat native quad list via the native codecs.
/// The IR fold + [`flat_rdf_quads_from_dataset`] un-fold are exact inverses (set-equal
/// to the original parse), so the RDF 1.2 statement layer's `rdf:reifies`/annotation
/// rows are re-materialized for `add_rdf12`'s own fold.
fn parse_rdf(bytes: &[u8], media_type: &str) -> Result<Vec<RdfQuad>, gmeow_errors::Diag> {
    let dataset =
        parse_dataset(bytes, media_type, None).map_err(|e| stage_err(&format!("parse: {e}")))?;
    Ok(flat_rdf_quads_from_dataset(&dataset))
}

/// Parse one Turtle source's bytes into a frozen [`RdfDataset`] via the native
/// codec. The IR fold standardizes blank labels per-dataset, so each parse is an
/// independent blank-node scope — [`RdfDataset::union`] keeps those scopes disjoint.
fn parse_turtle_dataset(
    bytes: &[u8],
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    parse_dataset(bytes, "text/turtle", None).map_err(|e| stage_err(&format!("parse: {e}")))
}

/// Serialize a frozen [`RdfDataset`] to N-Quads, the same byte form every named-graph
/// source flows through before [`add_named`] re-canonicalizes it. Fully native: no
/// oxigraph `Store`, no oxigraph quad detour.
///
/// CRITICAL: the typed-literal lexical forms are canonicalized to the W3C-canonical XSD
/// mapping (`0.90` → `0.9`, `1.0` → `1.0`, `415.0` → `415.0`, `+00:00` → `Z`) via
/// [`purrdf::xsd::parse_by_iri`] + [`purrdf::xsd::XsdValue::canonical_lexical`]. The native
/// codecs PRESERVE raw lexical forms on a faithful round-trip, so without this normalize
/// the committed canonical bundle (and every artifact re-derived from it) would drift.
/// Byte-compatibility with oxigraph's literal value-space is NOT a goal — correct native
/// XSD-canonical output is. The canonicalization recurses into quoted-triple (RDF 1.2)
/// objects, and a malformed typed literal HARD-fails (no-optionality).
///
/// The mapped quads / reifier bindings / annotations are re-interned through a fresh
/// [`purrdf::RdfDatasetBuilder`] (carrying the full RDF 1.2 statement layer), so the
/// whole pass stays on the native kernel — no transient oxigraph `Store`.
fn dataset_to_nquads(dataset: &purrdf::RdfDataset) -> Result<Vec<u8>, gmeow_errors::Diag> {
    let normalized = normalize_dataset_xsd(dataset)?;
    serialize_dataset(
        normalized.as_ref(),
        "application/n-quads",
        SerializeGraph::Dataset,
    )
    .map_err(|e| stage_err(&format!("serialize: {e}")))
}

/// Apply the required XSD lexical transform and malformed-value refusal before
/// either native graph publication or byte serialization. Transport selection
/// must never skip normalization or weaken its source-stage checks.
fn normalize_dataset_xsd(
    dataset: &purrdf::RdfDataset,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    let mut builder = purrdf::RdfDatasetBuilder::new();
    for quad in dataset.owned_quads() {
        builder.push_owned_quad(&canonicalize_quad_xsd(quad)?)?;
    }
    for reifier in dataset.owned_reifiers() {
        builder.push_owned_reifier(&canonicalize_reifier_xsd(reifier)?)?;
    }
    for annotation in dataset.owned_annotations() {
        builder.push_owned_annotation(&canonicalize_annotation_xsd(annotation)?)?;
    }
    builder
        .freeze()
        .map_err(|e| stage_err(&format!("literal-canonical freeze: {e}")))
}

/// Canonicalize every typed-literal lexical form in an owned [`purrdf::RdfQuad`] to
/// the W3C XSD canonical mapping via gmeow-xsd, recursing into quoted-triple terms.
fn canonicalize_quad_xsd(mut quad: purrdf::RdfQuad) -> Result<purrdf::RdfQuad, gmeow_errors::Diag> {
    canonicalize_term_xsd(&mut quad.subject)?;
    canonicalize_term_xsd(&mut quad.object)?;
    if let Some(graph_name) = quad.graph_name.as_mut() {
        canonicalize_term_xsd(graph_name)?;
    }
    Ok(quad)
}

/// As [`canonicalize_quad_xsd`] for an owned RDF 1.2 reifier binding.
fn canonicalize_reifier_xsd(
    mut reifier: purrdf::RdfReifier,
) -> Result<purrdf::RdfReifier, gmeow_errors::Diag> {
    canonicalize_triple_xsd(&mut reifier.statement)?;
    canonicalize_term_xsd(&mut reifier.reifier)?;
    Ok(reifier)
}

/// As [`canonicalize_quad_xsd`] for an owned RDF 1.2 statement annotation.
fn canonicalize_annotation_xsd(
    mut annotation: purrdf::RdfAnnotation,
) -> Result<purrdf::RdfAnnotation, gmeow_errors::Diag> {
    canonicalize_term_xsd(&mut annotation.reifier)?;
    canonicalize_term_xsd(&mut annotation.object)?;
    Ok(annotation)
}

/// Recurse a single owned [`purrdf::RdfTriple`], canonicalizing its term literals.
fn canonicalize_triple_xsd(triple: &mut purrdf::RdfTriple) -> Result<(), gmeow_errors::Diag> {
    canonicalize_term_xsd(&mut triple.subject)?;
    canonicalize_term_xsd(&mut triple.object)?;
    Ok(())
}

/// Canonicalize a single owned [`purrdf::RdfTerm`] in place: a typed literal with a
/// recognized XSD datatype is rewritten to its W3C-canonical lexical form, a
/// quoted-triple term recurses, and every other term (IRI, blank node, language-tagged
/// literal, `xsd:string`/unrecognized-datatype literal) is left VERBATIM.
///
/// A malformed lexical for a RECOGNIZED XSD datatype HARD-fails (`Err` from
/// `parse_by_iri`): an authored ontology should never carry one, so surface it
/// (no-optionality) rather than silently passing it through.
fn canonicalize_term_xsd(term: &mut purrdf::RdfTerm) -> Result<(), gmeow_errors::Diag> {
    match term {
        purrdf::RdfTerm::Literal(literal) => {
            // A language tag (rdf:langString) has no numeric value space — verbatim.
            if literal.language.is_some() {
                return Ok(());
            }
            if let Some(datatype_iri) = literal.datatype.as_deref() {
                match purrdf::xsd::parse_by_iri(&literal.lexical_form, datatype_iri) {
                    // Recognized XSD datatype → rewrite to the canonical lexical form.
                    Ok(Some(value)) => literal.lexical_form = value.canonical_lexical(),
                    // Unrecognized datatype IRI → leave the lexical form VERBATIM.
                    Ok(None) => {}
                    // Malformed lexical for a recognized XSD datatype → HARD-fail.
                    Err(e) => {
                        return Err(stage_err(&format!(
                            "malformed typed literal {:?}^^<{datatype_iri}> in the authored ontology: {e:?}",
                            literal.lexical_form
                        )));
                    }
                }
            }
            // A literal with no datatype (xsd:string) has no numeric value space —
            // verbatim.
            Ok(())
        }
        purrdf::RdfTerm::Triple(triple) => canonicalize_triple_xsd(triple),
        purrdf::RdfTerm::Iri(_) | purrdf::RdfTerm::BlankNode(_) => Ok(()),
    }
}

/// Parse a single Turtle source and serialize it straight to N-Quads (no `Store`).
/// The native equivalent of the old `Store::new()+ingest_turtle+store_to_nquads`
/// trio for single-file named-graph sources (metadata, slice-analysis).
pub(crate) fn turtle_to_nquads(bytes: &[u8]) -> Result<Vec<u8>, gmeow_errors::Diag> {
    dataset_to_nquads(parse_turtle_dataset(bytes)?.as_ref())
}

fn stage_err(message: &str) -> gmeow_errors::Diag {
    gmeow_errors::Diag::of_kind(crate::error::StageFailed {
        cause: None,
        stage: "stage-gts-sink".to_string(),
        message: message.to_string(),
    })
}

#[path = "carrier.xsd_canon_tests.rs"]
#[cfg(test)]
mod xsd_canon_tests;

#[path = "carrier.ustar_tests.rs"]
#[cfg(test)]
mod ustar_tests;

#[path = "carrier.conformance_fold_tests.rs"]
#[cfg(test)]
mod conformance_fold_tests;

#[path = "carrier.validation_shape_typed_lookaside_tests.rs"]
#[cfg(test)]
mod validation_shape_typed_lookaside_tests;

#[path = "carrier.logic_graph_golden_tests.rs"]
#[cfg(test)]
mod logic_graph_golden_tests;

#[path = "carrier.native_assembly_tests.rs"]
#[cfg(test)]
mod native_assembly_tests;

#[path = "carrier.docs_try_it_golden.rs"]
/// Semantic golden over the executable "try it" docs core
/// ([`executable_docs_from_sources`]). This surface is otherwise UNGUARDED — the
/// superset gate excludes `REP_ONTOLOGY_DOCS`, and the fold gates compare RDF quads, not
/// the dangling docs blob — so a change to WHICH inferences are attributed to WHICH
/// example (e.g. from a future incremental-reasoning path replacing the full-union pass)
/// could pass every default gate. This test pins the *semantic content* over a fixed
/// fixture: the per-example asserted-vs-inferred attribution, the cross-example bucket,
/// and the playground asset — each Skolem/blank-normalized so it survives a witness-IRI
/// shift while still catching an attribution divergence.
#[cfg(test)]
mod docs_try_it_golden;

#[path = "carrier.term_entailments_tests.rs"]
#[cfg(test)]
mod term_entailments_tests;

#[path = "carrier.quality_assessment_tests.rs"]
#[cfg(test)]
mod quality_assessment_tests;

#[path = "carrier.coherence_certificate_tests.rs"]
#[cfg(test)]
mod coherence_certificate_tests;

#[path = "carrier.fanout_opaque_manifest_tests.rs"]
#[cfg(test)]
mod fanout_opaque_manifest_tests;

/// Lift ONLY the chase-invented witness-derivation subgraph out of a `graph/diagnostics`
/// projection and route each lifted quad into `into` (the reasoning graph). A Skolem null
/// the reasoned closure already carries as an object can then be decomposed into its firing
/// rule + existential ordinal + frontier binding. Content-addressed skolem IRIs are lifted
/// 1:1 (never normalized), so a playground query can pin an exact null. Only the
/// `gmeow:InventedWitness` typings and their minting head-quad reifiers cross over —
/// `graph/diagnostics` findings stay out. `owned_quads()` iterates deterministically, so the
/// lifted set is byte-stable; an empty diagnostics graph / empty witness set adds nothing.
pub(crate) fn lift_witness_subgraph(
    diag: &purrdf::RdfDataset,
    into: &RdfTerm,
    builder: &mut RdfDatasetBuilder,
) -> gmeow_errors::Result<()> {
    use std::collections::BTreeSet;
    const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
    const RDF_OBJECT: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#object";
    let invented_witness = format!("{GMEOW_NS}InventedWitness");
    // (1) The witness IRI set W: every subject typed `gmeow:InventedWitness`.
    let mut witnesses: BTreeSet<String> = BTreeSet::new();
    for q in diag.owned_quads() {
        if q.predicate == RDF_TYPE
            && let RdfTerm::Iri(s) = &q.subject
            && let RdfTerm::Iri(o) = &q.object
            && *o == invented_witness
        {
            witnesses.insert(s.clone());
        }
    }
    if witnesses.is_empty() {
        return Ok(());
    }
    // (3) The reifier IRI set R: every subject `r` with `(r, rdf:object, w)`, w ∈ W.
    let mut reifiers: BTreeSet<String> = BTreeSet::new();
    for q in diag.owned_quads() {
        if q.predicate == RDF_OBJECT
            && let RdfTerm::Iri(r) = &q.subject
            && let RdfTerm::Iri(o) = &q.object
            && witnesses.contains(o)
        {
            reifiers.insert(r.clone());
        }
    }
    // (2) + (4) Every quad whose subject ∈ W ∪ R, routed into `into`.
    for q in diag.owned_quads() {
        if let RdfTerm::Iri(s) = &q.subject
            && (witnesses.contains(s) || reifiers.contains(s))
        {
            let mut routed = q.clone();
            routed.graph_name = Some(into.clone());
            builder.push_owned_quad(&routed)?;
        }
    }
    Ok(())
}

/// Build the offline SPARQL-playground TriG asset from a committed GTS bundle's OWN named
/// graphs — the production surface `gmeow-dev sync --mode update --outputs docs` ships. It projects the bundle's
/// `graph/documentation` (routed back into the documentation graph), its reasoned
/// `graph/reasoning` closure (routed into the reasoning graph), and the chase-invented-null
/// witness subgraph lifted out of `graph/diagnostics` into the reasoning graph (findings stay
/// out). Deterministic; an empty diagnostics/witness set adds nothing.
pub fn playground_trig_from_bundle(
    bundle: &purrdf::RdfDataset,
) -> Result<Vec<u8>, gmeow_errors::Diag> {
    let dataset = playground_dataset_from_bundle(bundle)?;
    serialize_dataset(&dataset, "application/trig", SerializeGraph::Dataset)
        .map_err(|e| stage_err(&format!("serialize playground TriG: {e}")))
}

/// Select both complete graph roles from one identity space. In particular, a
/// blank shared by documentation and reasoning remains shared. Borrowed graph
/// slots are filtered before allocating owned rows; no projected/rerooted
/// intermediate datasets are needed for these two roles. Required empty roles
/// remain declared, and unrelated graph declarations do not enter the asset.
fn playground_dataset_from_bundle(
    bundle: &purrdf::RdfDataset,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    let mut pg = RdfDatasetBuilder::new();
    let roles = [
        GRAPH_DOCUMENTATION,
        gmeow_logic::result_rdf::GRAPH_REASONING,
    ];
    let selected: Vec<_> = roles
        .iter()
        .filter_map(|graph| bundle.term_id_by_iri(graph))
        .collect();
    for role in roles {
        let graph = pg.intern_iri(role)?;
        pg.declare_named_graph(graph)?;
    }
    let owns = |graph: Option<purrdf::TermId>| graph.is_some_and(|g| selected.contains(&g));
    for (index, quad) in bundle.quads().enumerate() {
        if owns(quad.g) {
            pg.push_owned_quad(&bundle.to_owned_quad(index, quad))?;
        }
    }
    for (reifier, statement, graph) in bundle.reifiers_with_graph() {
        if owns(graph) {
            pg.push_owned_reifier(&bundle.to_owned_reifier(reifier, statement, graph))?;
        }
    }
    for (reifier, predicate, object, graph) in bundle.annotations_with_graph() {
        if owns(graph) {
            pg.push_owned_annotation(
                &bundle.to_owned_annotation(reifier, predicate, object, graph),
            )?;
        }
    }
    // The chase-invented witness-derivation subgraph, lifted from `graph/diagnostics` into
    // the reasoning graph so the "explain a witness" affordance can decompose an exact null.
    let diag_graph = bundle.project_graph(Some(&purrdf::RdfTerm::iri(GRAPH_DIAGNOSTICS)))?;
    let reasoning_iri = RdfTerm::Iri(gmeow_logic::result_rdf::GRAPH_REASONING.to_owned());
    lift_witness_subgraph(&diag_graph, &reasoning_iri, &mut pg)?;

    pg.freeze()
        .map_err(|e| stage_err(&format!("freeze playground dataset: {e}")))
}

#[cfg(test)]
#[path = "carrier_playground_routing_tests.rs"]
mod playground_routing_tests;
