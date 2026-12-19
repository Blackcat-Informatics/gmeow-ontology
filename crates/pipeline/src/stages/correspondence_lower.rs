// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The caller for the oxigraph-free correspondence lowerings.
//!
//! The SSSOM / FnO / EDOAL / SPARQL alignment artifacts are now produced by the
//! wasm-clean `gmeow-logic-compile` correspondence lowerings, not by the historical
//! oxigraph-coupled `gmeow-slice` emitters. This module is the file-reading edge: it
//! natively parses the DSL + ontology + metadata sources into `RdfDataset`s (via the
//! oxigraph-free `purrdf` codecs) and drives the four lowerings. EDOAL + SPARQL
//! lower from one shared get-leg model, so the historical `spec-drift` invariant is
//! gone by construction.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gmeow_logic_compile::ingest::DslView;
use gmeow_logic_compile::loss_ledger::LossLedger;
use gmeow_logic_compile::projections::correspondence::CorrespondenceProgram;
use gmeow_logic_compile::projections::correspondence_frontend::transpile_correspondences_indexed;
use gmeow_logic_compile::projections::{ProjectionResult, edoal, emotionml, fno, sparql, sssom};
use purrdf::dataset_view::{DatasetView, GraphMatch};
use purrdf::slice::{ArtifactRole, SliceCatalog};
use purrdf::{NativeRdfFormat, RdfDataset, RdfDatasetBuilder, TermRef, TermValue, parse_dataset};

use purrdf_lex::json::record::ToJson;

#[path = "correspondence_lower/json.rs"]
mod json;
mod statistics;

const GM_VERSION_FINGERPRINT: &str = "https://blackcatinformatics.ca/gmeow/versionFingerprint";
const GM_DATE_PUBLISHED: &str = "https://blackcatinformatics.ca/gmeow/datePublished";

/// The canonical schadenfreude derived-intensity observation whose geometry the worked
/// `<emotion>` envelope emits. This is a SHIPPED base-graph A-Box individual (it lives in
/// `slices/core/affect/module.ttl`, not `examples/`), so it rides the in-memory ontology
/// carrier the whole correspondence lane already folds — the projection reads it from the
/// carrier, never from disk. Its computed geometry is pinned in
/// `worked_envelope_projects_the_schadenfreude_example`, so any drift in its appraisal
/// vector or the metric Gram reds that test.
const SF_INTENSITY_IRI: &str = "https://blackcatinformatics.ca/gmeow/schadenfreudeIntensity";

pub(crate) const WORKED_ENVELOPE_CHANNEL: &str = "pipeline/affect-worked-envelope.json";

struct WorkedEnvelopeObservation {
    observation_present: bool,
    envelope: emotionml::WorkedEnvelope,
}

/// Observe the original affect module once, independently of the merged emission view.
pub(crate) fn record_worked_envelope(
    sources: &crate::stages::parse_sources::SourceCatalog,
    artifacts: &mut BTreeMap<String, Vec<u8>>,
) -> gmeow_errors::Result<()> {
    let original = sources.document("slices/core/affect/module.ttl")?;
    let observed = WorkedEnvelopeObservation {
        observation_present: original.term_id_by_iri(SF_INTENSITY_IRI).is_some(),
        envelope: compute_worked_envelope(original)?,
    };
    artifacts.insert(
        WORKED_ENVELOPE_CHANNEL.into(),
        purrdf_lex::json::write_compact(&observed.to_json()).into_bytes(),
    );
    Ok(())
}

/// All four alignment dialects' outputs, keyed by bare file name within each
/// generated directory.
pub struct CorrespondenceArtifacts {
    /// Checked role judgment for the protocol in the same source inventory.
    pub projection: gmeow_logic::correspondence_exec::protocol::Projection,
    /// Same-read governance declarations for the selected native source program.
    pub catalog_registry: crate::catalog_families::CatalogRegistry,
    /// Physical source proofs for the source-scoped native catalog families.
    pub native_kernel_evidence: Vec<crate::catalog_families::NativeKernelEvidence>,
    /// Canonical native catalog and property premises from this exact lowering.
    pub grounding_catalog: gmeow_logic_compile::projections::grounding_catalog::GroundingCatalog,
    /// Required DSL statistics emitted from the same admitted source analysis.
    pub dsl_stats: String,
    /// `<name>.sssom.tsv` → TSV.
    pub sssom: BTreeMap<String, String>,
    /// The single FnO catalog N-Triples text.
    pub fno: String,
    /// `<profile>.edoal.ttl` → Turtle.
    pub edoal: BTreeMap<String, String>,
    /// `<profile>.rq` → SPARQL CONSTRUCT.
    pub sparql: BTreeMap<String, String>,
    /// Required explicit forward/check products, never inferred from `.rq` files.
    pub projection_profiles: BTreeMap<
        String,
        gmeow_logic_compile::projections::profile_program::ProjectionProfileProgram,
    >,
    /// `<profile>.put.rq` → SPARQL CONSTRUCT (the inverse ingest leg). ml-schema authors
    /// the ingest-claim terms today, so the map carries one entry; the emitter is the sole
    /// authority for the set, so the write loop and parity gates derive their count from
    /// this map's length.
    pub sparql_put: BTreeMap<String, String>,
    /// The `gmeow-affect.emotionml.xml` document — the many-to-one EmotionML XML lowering
    /// of the affect category + dimension vocabularies. Its loss-ledger row (the collapse
    /// record) rides in `ledger` alongside the four alignment dialects.
    pub emotionml: String,
    /// The per-correspondence loss ledger aggregated across all four dialects — one
    /// `ProjectionResult` per correspondence per dialect that drops something. The
    /// mappings stage unions this with the logic projection rows and serializes the
    /// final `generated/logic/projection-report.ttl` (the loss ledger is the residue
    /// set, per LOGIC-CORRESPONDENCE.md).
    pub ledger: Vec<ProjectionResult>,
    /// The single loss store every dialect (SSSOM/FnO/EDOAL/SPARQL get+put) and the EmotionML
    /// emitter interned their per-correspondence drops into, unioned across all five (keyed by
    /// target focus). The mappings stage unions it with the compile-logic loss store so the
    /// FINAL projection report reads every row's residue back from ONE substrate ledger.
    pub loss: LossLedger,
    /// The typed `logic:Correspondence` set materialized from the SAME `dsl/mappings/`
    /// cells the four dialects lower: one node per native alignment
    /// cell and one per `gmeow:ProjectionMapping` per-profile binding. This is the carried
    /// program the mappings stage threads onto the bundle so `LogicProgram.correspondences`
    /// is no longer reconstructed ad hoc downstream. The four dialect
    /// lowerings CONSUME this materialized set's typed `(relation, morphism class, morphism
    /// kind)` for their overclaim gate / ledger path (via the by-natural-key lookup the
    /// transpiler builds alongside the program) instead of re-deriving the relation inline —
    /// the materialized set is the single source of truth. Required query artifacts render
    /// natively from the same typed binding legs used for execution.
    pub correspondences: CorrespondenceProgram,
    /// Native per-binding get/put programs shared with required query emission.
    /// Law execution consumes these exact legs, never a mixed profile union.
    pub sparql_legs: BTreeMap<String, sparql::MappingLegs>,
    /// Correspondence IRI to exact semantic binding key; alignment-only cells are absent.
    pub correspondence_bindings: BTreeMap<String, String>,
}

/// Lower every alignment dialect from the sources under `root`, reading slice artifacts
/// from the SHARED in-memory `catalog` the mappings stage discovered ONCE (the same
/// instance the total prose-lift corpus draws its `@x-gmeow-english` universe from), so the
/// `slices/` tree is walked once per pipeline run — never re-scanned per consumer. `catalog`
/// is `None` only when there is no `slices/` tree (the DSL/ontology merges then fold just
/// `dsl/mappings/` + `ontology/gmeow.ttl`).
pub fn lower_all(
    root: &Path,
    catalog: Option<&SliceCatalog>,
    gates: &gmeow_logic::verify::PreparedReasonedGates,
) -> gmeow_errors::Result<CorrespondenceArtifacts> {
    let (onto, ownership, protocol) = merge_ontology(root, catalog)?;
    let onto_view = DslView::new(&onto);
    let (version, release_date) = read_self_metadata(root)?;

    // Materialize the typed logic:Correspondence set + its by-natural-key lookup from the
    // DSL cells FIRST: the lookup is the single source of truth the four
    // dialect lowerings CONSUME for their overclaim gate / ledger path, so it
    // must exist before they run. The dialects retain their authored relation token;
    // required SPARQL is a native rendering of the same legs consumed by execution.
    let owned_sources = match catalog {
        Some(catalog) => gmeow_validate::grounding_catalog::owned_sources(root, catalog),
        None => gmeow_validate::grounding_catalog::discover(root),
    }
    .map_err(|e| crate::error::parse_diag(e.to_string()))?;
    let catalog_registry = crate::catalog_families::load_catalog_registry(root)?;
    let (dsl, mut native_kernel_evidence, originals) =
        merge_dsl(root, catalog, &catalog_registry, &onto_view, &ownership)?;
    let dsl_view = DslView::new(&dsl);
    let (correspondences, lookup) =
        transpile_correspondences_indexed(&dsl_view, &onto_view, &owned_sources)
            .map_err(|e| crate::error::parse_diag(e.to_string()))?;
    crate::catalog_families::native_kernel::check_projection_alternatives(
        &catalog_registry,
        &ownership,
        &mut native_kernel_evidence,
        &lookup,
        &originals,
    )?;
    crate::catalog_families::native_kernel::reconcile(
        &catalog_registry,
        &ownership,
        &native_kernel_evidence,
        &correspondences,
    )?;

    let sssom = sssom::lower_sssom(&dsl_view, &version, &release_date, &lookup)
        .map_err(|e| crate::error::parse_diag(e.to_string()))?;
    let fno = fno::lower_fno(
        &dsl_view,
        &onto_view,
        &lookup,
        fno::CallableTargetTyping::CanonicalModules(&ownership),
    )
    .map_err(|e| crate::error::parse_diag(e.to_string()))?;
    let edoal = edoal::lower_edoal(&onto_view, &lookup)
        .map_err(|e| crate::error::parse_diag(e.to_string()))?;
    let sparql = sparql::lower_sparql(
        &onto_view,
        &lookup,
        gmeow_logic_compile::projections::get_leg::PROFILES,
    )
    .map_err(|e| crate::error::parse_diag(e.to_string()))?;
    let mut correspondences = correspondences
        .with_projection_bindings(sparql.bindings.clone())
        .and_then(|program| {
            program.with_projection_profiles(sparql.profiles.values().cloned().collect())
        })
        .map_err(|e| crate::error::parse_diag(e.to_string()))?;
    let protocol = protocol.ok_or_else(|| {
        crate::error::parse_diag("missing slices/grounding/logic/examples/protocol.ttl")
    })?;
    let projection = gmeow_logic::correspondence_exec::protocol::project_with_gates(
        &protocol,
        "http://example.org/protocol/delivery",
        "http://example.org/protocol/provider",
        gates,
    )?;
    let cell = projection.correspondence().ok_or_else(|| {
        crate::error::parse_diag(format!(
            "protocol projection failed: {:?}",
            projection.refusal()
        ))
    })?;
    if correspondences
        .correspondences
        .iter()
        .any(|prior| prior.iri == cell.iri)
    {
        return Err(crate::error::parse_diag(format!(
            "duplicate role correspondence <{}>",
            cell.iri
        )));
    }
    // Role judgments join the admitted catalog before law discharge, which
    // must preserve every identity and can change only the set of claims.
    correspondences.correspondences.push(cell.clone());
    correspondences
        .correspondences
        .sort_by(|a, b| a.iri.cmp(&b.iri));
    // Required catalog reconstruction proves that transported native support
    // still agrees with the actual canonical ontology used by this lowering.
    let grounding_catalog =
        gmeow_logic_compile::projections::grounding_catalog::GroundingCatalog::from_program(
            correspondences.clone(),
            &onto_view,
            &owned_sources,
        )
        .map_err(|e| crate::error::parse_diag(e.to_string()))?;

    // The EmotionML XML lowering enumerates the affect category (gmeow:EmotionType) and
    // dimension (gmeow:AppraisalDimension / gmeow:CoreAffectDimension) vocabularies straight
    // out of the merged ontology view — a many-to-one, lossy-by-construction emitter that
    // needs no external RDF namespace. Its collapse record joins the shared loss ledger.
    // The worked <emotion> envelope PROJECTS the canonical schadenfreude worked instance: its
    // overall intensity + per-dimension values are COMPUTED by gmeow-affect from the SHIPPED
    // base-graph A-Box (the same in-memory `onto` carrier the lane already folds) over
    // gmeow:coreAffectGram — never a fabricated constant and never a disk re-read. A missing
    // observation or a compute failure is a HARD FAIL here (no fallback literal).
    let worked =
        compute_worked_envelope(&onto).map_err(|e| crate::error::parse_diag(e.to_string()))?;
    let emotionml = emotionml::lower_emotionml(&onto_view, &worked);

    // Aggregate the per-correspondence ledger across all four dialects plus the EmotionML
    // collapse row. Each dialect already attributes its residue to the dropping (get) leg.
    let mut ledger: Vec<ProjectionResult> = Vec::new();
    ledger.extend(sssom.ledger);
    ledger.extend(fno.ledger);
    ledger.extend(edoal.ledger);
    ledger.extend(sparql.ledger);
    ledger.extend(emotionml.ledger);

    // Union every dialect's + the EmotionML emitter's loss store into ONE (content-addressed,
    // idempotent), so the mappings stage reads each correspondence row's residue back from a
    // single substrate ledger, byte-identically to a single fold.
    let mut loss = LossLedger::new();
    loss.union(&sssom.loss);
    loss.union(&fno.loss);
    loss.union(&edoal.loss);
    loss.union(&sparql.loss);
    loss.union(&emotionml.loss);

    let grounding = statistics::GroundingInventory::collect(
        &originals,
        &correspondences,
        &catalog_registry.families,
    )?;
    let dsl_stats = statistics::emit(
        &dsl_view,
        &lookup,
        &gmeow_ns::gmeow_slice_vocab(),
        grounding,
    )
    .map_err(|error| crate::error::parse_diag(error.to_string()))?;

    Ok(CorrespondenceArtifacts {
        projection,
        catalog_registry,
        native_kernel_evidence,
        grounding_catalog,
        dsl_stats,
        sssom: sssom.sets,
        fno: fno.catalog,
        edoal: edoal.alignments,
        sparql: sparql.queries,
        projection_profiles: sparql.profiles.clone(),
        // The inverse ingest leg rides on the same lowering; ml-schema authors the
        // ingest-claim terms today, so the map carries one entry now and grows automatically
        // as more slices author claims; the map is the sole authority for the `.put.rq` set.
        sparql_put: sparql.put_queries,
        emotionml: emotionml.document,
        ledger,
        loss,
        correspondences,
        // The per-binding native get/put legs + the corr→profile join key: the mappings stage
        // discharges each correspondence's OWN lens law from these (never the per-profile
        // UNION, which is the wrong unit).
        sparql_legs: sparql.legs,
        correspondence_bindings: lookup.binding_keys().clone(),
    })
}

/// The discharged-`logic:SectionLaw` cell IRIs computed directly from in-memory cell TTLs + the
/// ontology N-Triples — the string-fed twin of the mappings stage's
/// `discharge_correspondence_laws`
/// (crate::stages::mappings). It reuses the SAME `transpile_correspondences_indexed` +
/// [`sparql::lower_sparql`] + [`crate::correspondence_law::discharge_algebra_laws`] pipeline, so it yields
/// the identical bounded verdict set the bundle folds into `graph/correspondence-laws` — never a
/// second copy of the discharge algorithm.
///
/// This exists for callers that supply the projection cells and ontology, but not
/// the folded verdict graph, so they can recompute the SAME verdicts rather than
/// hard-failing for want of the folded set. The native `gmeow` / `gmeow-dev`
/// up-projection path consumes the FOLDED verdict from the bundle
/// ([`crate::projections::discharged_section_cells_from_bundle`]) instead.
pub fn discharged_section_cells_from_cells(
    projection_ttls: &[String],
    ontology_nt: &str,
    owned_sources: &[gmeow_logic_compile::projections::grounding_catalog::OwnedGroundingSource],
) -> gmeow_errors::Result<std::collections::BTreeSet<String>> {
    use gmeow_logic_compile::ir::{CorrespondenceLaw, DischargeVerdict};

    let up = |message: String| gmeow_errors::Diag::of_kind(crate::error::UpProjection { message });
    let mut dsl_b = RdfDatasetBuilder::new();
    for ttl in projection_ttls {
        let ds = parse_dataset(ttl.as_bytes(), NativeRdfFormat::Turtle.media_type(), None)
            .map_err(|e| up(format!("parse projection cell: {e}")))?;
        dsl_b.push_dataset(&ds)?;
    }
    let dsl = dsl_b.freeze().map_err(|e| up(e.to_string()))?;
    let onto = parse_dataset(ontology_nt.as_bytes(), "application/n-triples", None)
        .map_err(|e| up(format!("parse ontology: {e}")))?;
    let dsl_view = DslView::new(&dsl);
    let onto_view = DslView::new(&onto);
    let (correspondences, lookup) =
        transpile_correspondences_indexed(&dsl_view, &onto_view, owned_sources)
            .map_err(|e| up(e.to_string()))?;
    let sparql = sparql::lower_sparql(
        &onto_view,
        &lookup,
        gmeow_logic_compile::projections::get_leg::PROFILES,
    )
    .map_err(|e| up(e.to_string()))?;
    let bindings = lookup.binding_keys();

    let mut cells = std::collections::BTreeSet::new();
    for corr in &correspondences.correspondences {
        let (Some(binding_key), Some(cell_iri)) =
            (bindings.get(&corr.iri), corr.get_leg.as_deref())
        else {
            continue;
        };
        let legs = sparql.legs.get(binding_key).ok_or_else(|| {
            up(format!(
                "correspondence <{}> is missing its native binding legs",
                corr.iri
            ))
        })?;
        let Some(put) = &legs.put else {
            continue;
        };
        for claim in crate::correspondence_law::discharge_algebra_laws(
            legs.get.clone(),
            put.clone(),
            corr.morphism_class,
        )? {
            if claim.law == CorrespondenceLaw::SectionLaw
                && claim.verdict == DischargeVerdict::ObligationDischarged
            {
                cells.insert(cell_iri.to_owned());
            }
        }
    }
    Ok(cells)
}

/// Compute the EmotionML worked-`<emotion>` envelope's values by projecting the canonical
/// schadenfreude worked instance carried on the in-memory `onto` dataset (which already folds
/// the affect `module.ttl` — its metric Gram, axis indices, and the shipped schadenfreude
/// A-Box). It computes the metric-tensor geometry via `gmeow-affect` and maps its intensity +
/// per-axis unit-clamp values to the emitter's plain data. Every emitted number is COMPUTED —
/// the emitter is forbidden a hand-typed constant. A missing observation or a compute failure
/// is a HARD FAIL (`Err`), never a fallback literal.
fn compute_worked_envelope(onto: &RdfDataset) -> gmeow_errors::Result<emotionml::WorkedEnvelope> {
    let geometry = schadenfreude_geometry(onto)?;
    Ok(emotionml::WorkedEnvelope {
        intensity: geometry.intensity,
        dimensions: geometry
            .normalized
            .into_iter()
            .map(|axis| (axis.dimension, axis.value))
            .collect(),
    })
}

/// The schadenfreude affect-intensity geometry, computed over the in-memory ontology carrier
/// `onto` (the folded `ontology/gmeow.ttl` + every slice `module.ttl`, so it carries both the
/// metric Gram and the shipped schadenfreude appraisal vector). The native and GTS
/// consumer entries share the exact-rational compute function; the producer needs no
/// container serialization or parsing to access its already-admitted dataset.
fn schadenfreude_geometry(onto: &RdfDataset) -> gmeow_errors::Result<gmeow_affect::Geometry> {
    let transform =
        |message: String| gmeow_errors::Diag::of_kind(crate::error::Transform { message });
    gmeow_affect::geometry_from_dataset(onto, Some(SF_INTENSITY_IRI))
        .map_err(|e| transform(e.to_string()))?
        .into_iter()
        .next()
        .ok_or_else(|| {
            transform(format!(
                "no affect geometry computed for {SF_INTENSITY_IRI}"
            ))
        })
}

fn parse_turtle(bytes: &[u8], context: &str) -> gmeow_errors::Result<Arc<RdfDataset>> {
    parse_dataset(bytes, NativeRdfFormat::Turtle.media_type(), None)
        .map_err(|e| crate::error::parse_diag(format!("{context}: {e}")))
}

fn collect_ttl_files(dir: &Path, out: &mut Vec<PathBuf>) -> gmeow_errors::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir).map_err(|error| crate::error::io_diag(&error))? {
        let path = entry.map_err(|error| crate::error::io_diag(&error))?.path();
        if path.is_dir() {
            collect_ttl_files(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("ttl") {
            out.push(path);
        }
    }
    Ok(())
}

fn slice_artifacts<'a>(
    catalog: Option<&'a SliceCatalog>,
    role: &ArtifactRole,
) -> Vec<(PathBuf, &'a str, &'a [u8])> {
    let Some(catalog) = catalog else {
        return Vec::new();
    };
    // Borrow the artifact bytes (no clone): the catalog outlives this merge.
    let mut artifacts = Vec::new();
    for record in catalog.records() {
        for artifact in &record.artifacts {
            if artifact.role == *role {
                artifacts.push((
                    record.slice_dir.join(&artifact.logical_path),
                    record.manifest.slice_iri.as_str(),
                    artifact.content.as_slice(),
                ));
            }
        }
    }
    artifacts.sort_by(|a, c| a.0.cmp(&c.0));
    artifacts
}

/// The DSL source set (functions + cells): the sorted `dsl/mappings/**/*.ttl` tree,
/// then the sorted slice `Mapping` artifacts — the same order the historical store
/// loaded them, so collisions resolve identically.
fn merge_dsl(
    root: &Path,
    catalog: Option<&SliceCatalog>,
    registry: &crate::catalog_families::CatalogRegistry,
    ontology: &DslView<'_>,
    ownership: &crate::catalog_families::native_kernel::SourceOwnership,
) -> gmeow_errors::Result<(
    Arc<RdfDataset>,
    Vec<crate::catalog_families::NativeKernelEvidence>,
    Vec<crate::catalog_families::native_kernel::OriginalMapping>,
)> {
    let mut b = RdfDatasetBuilder::new();
    let mut evidence = Vec::new();
    let mut originals = Vec::new();
    let mut files = Vec::new();
    collect_ttl_files(&root.join("dsl").join("mappings"), &mut files)?;
    files.sort();
    for path in &files {
        let bytes = std::fs::read(path).map_err(|error| crate::error::io_diag(&error))?;
        let ds = parse_turtle(&bytes, &path.display().to_string())?;
        let relative = path
            .strip_prefix(root)
            .map_err(|error| crate::error::parse_diag(error.to_string()))?;
        let original = crate::catalog_families::native_kernel::OriginalMapping::new(
            "",
            &relative.to_string_lossy(),
            &bytes,
            ds.clone(),
        );
        evidence.extend(crate::catalog_families::native_kernel::admit_source(
            registry, ontology, ownership, &original,
        )?);
        b.push_dataset(&ds)?;
        originals.push(original);
    }
    for (path, owner, bytes) in slice_artifacts(catalog, &ArtifactRole::Mapping) {
        let relative = path
            .strip_prefix(root)
            .map_err(|error| crate::error::parse_diag(error.to_string()))?;
        let ds = parse_turtle(bytes, &path.display().to_string())?;
        let original = crate::catalog_families::native_kernel::OriginalMapping::new(
            owner,
            &relative.to_string_lossy(),
            bytes,
            ds.clone(),
        );
        evidence.extend(crate::catalog_families::native_kernel::admit_source(
            registry, ontology, ownership, &original,
        )?);
        b.push_dataset(&ds)?;
        originals.push(original);
    }
    evidence.sort();
    Ok((
        b.freeze()
            .map_err(|e| crate::error::parse_diag(e.to_string()))?,
        evidence,
        originals,
    ))
}

/// The ontology source set (`rdfs:range` / suppression vocabulary / language tags):
/// `ontology/gmeow.ttl`, then the sorted slice `Module` artifacts.
fn merge_ontology(
    root: &Path,
    catalog: Option<&SliceCatalog>,
) -> gmeow_errors::Result<(
    Arc<RdfDataset>,
    crate::catalog_families::native_kernel::SourceOwnership,
    Option<Arc<RdfDataset>>,
)> {
    let mut b = RdfDatasetBuilder::new();
    let mut ownership = crate::catalog_families::native_kernel::SourceOwnership::default();
    let onto = root.join("ontology").join("gmeow.ttl");
    if onto.is_file() {
        let bytes = std::fs::read(&onto).map_err(|error| crate::error::io_diag(&error))?;
        let ds = parse_turtle(&bytes, "ontology/gmeow.ttl")?;
        ownership.record_module(
            "https://blackcatinformatics.ca/gmeow",
            "ontology/gmeow.ttl",
            &bytes,
            &ds,
        );
        b.push_dataset(&ds)?;
    }
    for (path, owner, bytes) in slice_artifacts(catalog, &ArtifactRole::Module) {
        let relative = path
            .strip_prefix(root)
            .map_err(|error| crate::error::parse_diag(error.to_string()))?;
        let ds = parse_turtle(bytes, &path.display().to_string())?;
        ownership.record_module(owner, &relative.to_string_lossy(), bytes, &ds);
        b.push_dataset(&ds)?;
    }
    let mut protocol = None;
    for (path, owner, bytes) in slice_artifacts(catalog, &ArtifactRole::Example) {
        if !crate::catalog_families::native_kernel::kernel_owner(owner) {
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .map_err(|error| crate::error::parse_diag(error.to_string()))?;
        let ds = parse_turtle(bytes, &path.display().to_string())?;
        ownership.record_example(owner, &relative.to_string_lossy(), bytes, &ds)?;
        if relative == Path::new("slices/grounding/logic/examples/protocol.ttl")
            && protocol.replace(ds).is_some()
        {
            return Err(crate::error::parse_diag(
                "duplicate role projection input".to_owned(),
            ));
        }
    }
    Ok((
        b.freeze()
            .map_err(|e| crate::error::parse_diag(e.to_string()))?,
        ownership,
        protocol,
    ))
}

/// Read `(version, release_date)` from `metadata/gmeow-self.ttl` (the Manifestation is
/// the subject of `gmeow:versionFingerprint`; its `gmeow:datePublished` is the date).
fn read_self_metadata(root: &Path) -> gmeow_errors::Result<(String, String)> {
    let bytes = std::fs::read(root.join("metadata").join("gmeow-self.ttl"))
        .map_err(|error| crate::error::io_diag(&error))?;
    let ds = parse_turtle(&bytes, "metadata/gmeow-self.ttl")?;
    let vfp = ds
        .as_ref()
        .term_id_by_value(&TermValue::Iri(GM_VERSION_FINGERPRINT.to_owned()))
        .ok_or_else(|| {
            crate::error::parse_diag(
                "gmeow-self.ttl: no gmeow:versionFingerprint predicate".to_owned(),
            )
        })?;
    let manifestation = ds
        .quads_for_pattern(None, Some(vfp), None, GraphMatch::Default)
        .next()
        .ok_or_else(|| {
            crate::error::parse_diag(
                "gmeow-self.ttl: no manifestation with versionFingerprint".to_owned(),
            )
        })?
        .s;
    let subject_iri = match ds.as_ref().resolve(manifestation) {
        TermRef::Iri(iri) => iri.to_owned(),
        _ => {
            return Err(crate::error::parse_diag(
                "gmeow-self.ttl: versionFingerprint subject is not an IRI".to_owned(),
            ));
        }
    };
    let view = DslView::new(&ds);
    let version = view
        .object_literal(&subject_iri, GM_VERSION_FINGERPRINT)
        .ok_or_else(|| {
            crate::error::parse_diag("gmeow-self.ttl: missing versionFingerprint".to_owned())
        })?;
    let release_date = view
        .object_literal(&subject_iri, GM_DATE_PUBLISHED)
        .ok_or_else(|| {
            crate::error::parse_diag("gmeow-self.ttl: missing datePublished".to_owned())
        })?;
    Ok((version, release_date))
}

#[path = "correspondence_lower.tests.rs"]
#[cfg(test)]
mod tests;
