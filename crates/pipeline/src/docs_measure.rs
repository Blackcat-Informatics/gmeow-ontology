// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Measured, deterministic documentation-distribution sizing.
//!
//! [`measure_docs_designs`] renders every shipped documentation / serialization
//! format through the SAME production renderers `gmeow-dev sync` uses, frames
//! each rendered format through the single mandated GTS authorship profile
//! (`gmeow_gts_profile::emit_gmeow_gts`), and totals the real byte counts for
//! three candidate external-distribution designs:
//!
//! * **Design A** (external + manifest): every format written to disk as plain
//!   files, plus a small release-manifest allowance.
//! * **Design B** (sidecar `.gts`): a docs-only GTS snapshot carrying every
//!   format as a framed blob and no object-level ontology graph.
//! * **Design C** (opt-in embedded profile): an ANALYTICAL proxy — a real
//!   without-docs carrier snapshot (the same bytes `gmeow.gts` ships today)
//!   plus the L12-framed cost of adding every doc format to it. No shippable
//!   embed path exists (re-embedding docs in `gmeow.gts` is FORBIDDEN by
//!   project directive — PIPELINE_SPINE.md); Design C is a measured proxy for
//!   "what would it cost if we did", never a real carrier round-trip.
//!
//! The print format is the one exception to in-memory rendering: the pipeline links
//! no Typst engine, so the compiled `gmeow.pdf` is supplied by the caller as a
//! [`CompiledPrint`] (produced by the separate `docs-print-pdf` program). The
//! measurement renders `gmeow.typ` exactly as `gmeow-dev sync` writes it
//! ([`crate::print_source`]), requires the generated listings it reads to equal this
//! run's products, and refuses a PDF whose recorded input key is any other, so the print
//! row always describes the same revision as the other formats. The shipped print
//! source carries no reasoning verdict, so the measurement does not either. A missing print input is a hard failure, never a
//! measurement without the print format.
//!
//! Every byte count is MEASURED (not estimated): each format is actually
//! rendered (print: supplied and verified as above) and actually framed through the mandated zstd-rsyncable L12
//! profile, so re-running this module reproduces the same numbers as long as
//! the sources are unchanged (determinism — no timestamps, no HashMap
//! iteration order, sorted output).
//!
//! Obtaining a REAL without-docs `gmeow.gts` carrier (Design C) and the REAL
//! per-format upstream artifacts (the compiled axioms, the JSON Schema /
//! OpenAPI pair, the Pydantic model package, …) requires the full pipeline
//! DAG's non-docs stages to have actually run, because
//! `crate::stages::carrier::serialize_carrier_snapshot` fails closed on any
//! missing upstream artifact rather than falling back to a stale disk read
//! (the "stale-disk-fold" class every stage in this crate explicitly refuses
//! to reintroduce). Every product this module reads (the snapshot carrier and
//! the term-manifest, compile-logic, reason, docs-render, JSON-Schema,
//! references and Pydantic products) belongs to the committed output scope,
//! and it renders the OKF and YAML-LD measurements itself from the carrier, so
//! it runs that scope (`crate::run::spec_for_scope` with
//! `RunOutputScope::Committed`) rather than the whole DAG with its runtime-only
//! exporters. It runs it once, entirely in memory (`crate::scheduler::run`
//! with an uncached [`crate::scheduler::RunContext`]),
//! and reads every artifact it needs off the resulting in-memory
//! [`crate::node::StageProduct`] map — never off disk (the supplied PDF aside), never
//! re-derived by hand. Update-mode disk reconciliation is skipped entirely, so a
//! `docs-measure` run never writes to the working tree.

use std::collections::BTreeMap;
use std::path::Path;

use gmeow_errors::Diag;
use gmeow_gts_profile::GmeowGtsBlob;
use purrdf::RdfDataset;
use purrdf::gts_compose::SnapshotBuilder;

use crate::error::DocsMeasure as DocsMeasureError;
use crate::node::StageProduct;
use crate::stages::references::BIB_PATH;

fn err(message: impl Into<String>) -> Diag {
    Diag::of_kind(DocsMeasureError::new(message.into()))
}

/// A fixed nominal allowance for the Design A release manifest (the DCAT catalog
/// instance + per-format checksums the external distribution ships alongside the
/// rendered trees — produced for real by `crate::docs_distribution`). The manifest
/// is KB-scale and negligible against every measured format (the smallest is
/// `pydantic` at ~2.6 MB), so this size comparison carries it as a single explicit,
/// greppable nominal constant rather than folding it silently into `design_a_bytes`
/// with no accounting; measuring the exact manifest bytes would not move the total.
const DESIGN_A_MANIFEST_ALLOWANCE_BYTES: u64 = 4096;

/// The compiled print document, supplied by the caller: the pipeline links no Typst
/// engine, so `gmeow.pdf` comes from the separate `docs-print-pdf` program.
///
/// `input_key` is the key over the input files the PDF was compiled from (Typst
/// source, bibliography, embedded fonts), as the compiler recorded it. A measurement
/// renders the same source and bibliography and refuses a PDF whose recorded key is
/// any other. The compiler identity is verified by `docs-print-pdf` alone.
#[derive(Debug, Clone)]
pub struct CompiledPrint {
    /// The bytes of `gmeow.pdf`.
    pub pdf: Vec<u8>,
    /// The key of the inputs the PDF was compiled from.
    pub input_key: String,
}

/// Refuse a print input that is not a real compiled document, before any pipeline
/// work: the print format is a mandatory row of every measurement.
fn check_compiled_print(print: &CompiledPrint) -> Result<(), Diag> {
    if !print.pdf.starts_with(b"%PDF") {
        return Err(err("the supplied gmeow.pdf is not a PDF document"));
    }
    if print.input_key.trim().is_empty() {
        return Err(err("the supplied gmeow.pdf has no recorded input key"));
    }
    Ok(())
}

/// One documentation or serialization format's measured footprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatMeasurement {
    /// The format's stable, lower-kebab name (`site`, `mdbook`, `print`,
    /// `snippets`, `pydantic`, `okf`, `yaml-ld`).
    pub format_name: String,
    /// The distribution family the format belongs to: `docs` for the
    /// executable-documentation fanout, `serialization` for the OKF /
    /// YAML-LD serialization-family projections.
    pub family: String,
    /// The sum of the format's rendered file bytes, exactly as they would be
    /// written to an external distribution tree (no archive/frame overhead).
    pub uncompressed_bytes: u64,
    /// The incremental byte cost of framing this format's rendered tree
    /// (packed as one deterministic USTAR archive, matching how every
    /// multi-file documentation projection already rides inside `gmeow.gts`)
    /// through the mandated zstd-rsyncable level-12 GTS profile: the size of
    /// a GTS snapshot carrying only this format's blob, minus the size of an
    /// otherwise-identical empty snapshot.
    pub l12_bytes: u64,
}

/// The measured byte totals for the three candidate external-distribution
/// designs, plus the per-format breakdown each design total is computed from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocsMeasurements {
    /// Every measured format, sorted by [`FormatMeasurement::format_name`].
    pub formats: Vec<FormatMeasurement>,
    /// Design A (external tree + manifest): Σ per-format uncompressed bytes
    /// + [`DESIGN_A_MANIFEST_ALLOWANCE_BYTES`].
    pub design_a_bytes: u64,
    /// Design B (sidecar `.gts`): the byte size of a docs-only GTS snapshot
    /// framing every format's blob together, with no object-level RDF graph.
    pub design_b_bytes: u64,
    /// Design C (opt-in embedded profile, an ANALYTICAL proxy — see the
    /// module doc comment): the real without-docs carrier snapshot size
    /// (`crate::stages::carrier::serialize_carrier_snapshot`) plus
    /// Σ per-format `l12_bytes`.
    pub design_c_bytes: u64,
    /// Output-bound native receipts for each measured framing, including the terminal.
    pub ingestion_receipts: Vec<Vec<u8>>,
}

/// Run two independent in-memory productions of every format and grade their
/// deterministic sizes and accounting. The supplied PDF is one input to both and is
/// verified against the Typst source each production renders, so print determinism
/// is that of the source plus the PDF's recorded key. This explicit maintainer operation runs before any test
/// process; tests must never call it or construct a documentation corpus.
pub fn verify_docs_measurement_determinism(root: &Path, print: &CompiledPrint) -> Result<(), Diag> {
    let first = measure_docs_designs(root, print)?;
    let second = measure_docs_designs(root, print)?;
    if first != second {
        return Err(err("independent documentation measurements differ"));
    }
    if first.formats.is_empty() {
        return Err(err("documentation measurement has no formats"));
    }
    if first
        .formats
        .windows(2)
        .any(|pair| pair[0].format_name >= pair[1].format_name)
    {
        return Err(err("documentation format names must be sorted and unique"));
    }
    let raw_bytes: u64 = first
        .formats
        .iter()
        .map(|format| format.uncompressed_bytes)
        .sum();
    if first.design_a_bytes.checked_sub(raw_bytes) != Some(DESIGN_A_MANIFEST_ALLOWANCE_BYTES) {
        return Err(err(
            "documentation manifest allowance does not match the raw-byte totals",
        ));
    }
    Ok(())
}

/// Render every shipped documentation / serialization format through the real
/// production renderers, frame each through the mandated GTS profile, and
/// total the three external-distribution designs. See the module doc comment for
/// why this runs the committed-scope DAG once, in memory, with no disk writes.
pub fn measure_docs_designs(root: &Path, print: &CompiledPrint) -> Result<DocsMeasurements, Diag> {
    check_compiled_print(print)?;
    let jobs = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1);
    let products = run_pipeline_products(root, jobs)?;
    let carrier = crate::stages::carrier::snapshot_dataset(&products)
        .map_err(|e| err(format!("assemble the snapshot carrier: {e}")))?;

    let rendered = render_every_format(root, &products, carrier.as_ref(), print)?;

    let mut ingestion_receipts = Vec::new();
    let mut measured_size = |emission: gmeow_gts_profile::GmeowGtsEmission| -> Result<u64, Diag> {
        ingestion_receipts.push(emission.ingestion_receipt()?);
        Ok(emission.bytes.len() as u64)
    };
    let baseline_len = measured_size(
        gmeow_gts_profile::emit_gmeow_gts(
            SnapshotBuilder::new(),
            Vec::new(),
            Vec::new(),
            None,
            &gmeow_gts_profile::baseline_medium_plan(),
        )
        .map_err(|e| err(format!("frame the baseline (empty) GTS snapshot: {e}")))?,
    )?;

    let mut formats = Vec::with_capacity(rendered.len());
    let mut doc_blob_rows = Vec::with_capacity(rendered.len());
    let mut design_a_total = 0u64;
    for rendered_format in &rendered {
        let framed_len = measured_size(
            gmeow_gts_profile::emit_gmeow_gts(
                SnapshotBuilder::new(),
                vec![rendered_format.blob_row()],
                Vec::new(),
                None,
                &gmeow_gts_profile::baseline_medium_plan(),
            )
            .map_err(|e| {
                err(format!(
                    "frame the {} format's GTS blob: {e}",
                    rendered_format.format_name
                ))
            })?,
        )?;
        let l12_bytes = framed_len.saturating_sub(baseline_len);
        design_a_total += rendered_format.uncompressed_bytes;
        formats.push(FormatMeasurement {
            format_name: rendered_format.format_name.clone(),
            family: rendered_format.family.clone(),
            uncompressed_bytes: rendered_format.uncompressed_bytes,
            l12_bytes,
        });
        doc_blob_rows.push(rendered_format.blob_row());
    }
    formats.sort_by(|a, b| a.format_name.cmp(&b.format_name));

    let design_a_bytes = design_a_total + DESIGN_A_MANIFEST_ALLOWANCE_BYTES;

    let design_b_bytes = measured_size(
        gmeow_gts_profile::emit_gmeow_gts(
            SnapshotBuilder::new(),
            doc_blob_rows,
            Vec::new(),
            None,
            &gmeow_gts_profile::baseline_medium_plan(),
        )
        .map_err(|e| {
            err(format!(
                "frame the Design B docs-only sidecar snapshot: {e}"
            ))
        })?,
    )?;

    let without_docs = crate::stages::carrier::serialize_carrier_snapshot(
        root,
        &products,
        &carrier,
        &crate::medium::registry::MediumSelection::Authored,
    )
    .map_err(|e| err(format!("serialize the without-docs carrier snapshot: {e}")))?;
    let without_docs_bytes = measured_size(without_docs.emission)?;
    let l12_doc_sum: u64 = formats.iter().map(|f| f.l12_bytes).sum();
    let design_c_bytes = without_docs_bytes + l12_doc_sum;

    Ok(DocsMeasurements {
        formats,
        design_a_bytes,
        design_b_bytes,
        design_c_bytes,
        ingestion_receipts,
    })
}

/// One rendered format with the packed bytes shared by its individual
/// measurement and the combined GTS emission.
struct RenderedFormat {
    format_name: String,
    family: String,
    /// Σ raw file bytes — the external-tree size (no archive overhead).
    uncompressed_bytes: u64,
    /// The format's tree packed as one deterministic USTAR archive, the same
    /// multi-file→single-blob convention every documentation projection
    /// already uses inside `gmeow.gts` (`crate::stages::carrier::archive_blob`).
    archive: Vec<u8>,
    /// The blob's stable representation label.
    rep: String,
}

impl RenderedFormat {
    fn blob_row(&self) -> GmeowGtsBlob<'_> {
        GmeowGtsBlob {
            data: self.archive.as_slice().into(),
            media_type: "application/x-tar".to_string(),
            rep: self.rep.clone(),
        }
    }
}

/// Run the full pipeline DAG once, entirely in memory, and render the seven
/// external-distribution formats (five `docs` family, two `serialization`
/// family) off its real in-memory products — never off disk. The print format
/// pairs the supplied PDF with the source rendered from those products.
fn render_every_format(
    root: &Path,
    products: &BTreeMap<String, StageProduct>,
    carrier: &RdfDataset,
    print: &CompiledPrint,
) -> Result<Vec<RenderedFormat>, Diag> {
    let model = build_docs_model(root, products)?;

    let known_term_iris: std::collections::BTreeSet<String> =
        model.terms.iter().map(|t| t.iri.clone()).collect();
    let term_entailments =
        crate::stages::carrier::term_entailments_from_upstream(products, &known_term_iris)?;
    let exec = gmeow_docs::ExecutableDocsData {
        term_entailments,
        ..Default::default()
    };

    let site = gmeow_docs::render_site_lang_exec(&model, gmeow_docs::i18n::ENGLISH, &exec)?.files;
    let mdbook =
        gmeow_docs::mdbook::render_book(&model, &gmeow_docs::ExecutableDocsData::default())?.files;
    let print_tree = print_tree(root, products, print)?;
    let snippets = source_snippets(&site)?;
    let pydantic = pydantic_docs_tree(products)?;

    let (title, version, terms) = crate::stages::export::collect_term_surface(carrier)
        .map_err(|e| err(format!("collect the OKF/serialization term surface: {e}")))?;
    let okf = crate::stages::okf::render_okf(&title, &version, &terms)
        .map_err(|e| err(format!("render the OKF bundle: {e}")))?;
    let yaml_ld = yaml_ld_tree(carrier)?;

    Ok(vec![
        rendered_format("site", "docs", &site)?,
        rendered_format("mdbook", "docs", &mdbook)?,
        rendered_format("print", "docs", &print_tree)?,
        rendered_format("snippets", "docs", &snippets)?,
        rendered_format("pydantic", "docs", &pydantic)?,
        rendered_format("okf", "serialization", &okf)?,
        rendered_format("yaml-ld", "serialization", &yaml_ld)?,
    ])
}

/// Discover and fully attach the documentation model exactly as the in-DAG
/// `stage-docs-render` does (`crate::stages::docs_render::render_docs_graph`),
/// sourced ENTIRELY from THIS run's in-memory upstream products — never a
/// disk read of `generated/catalog/*.nq` or `generated/schemas/*.json`
/// (the stale-disk-fold class; those files do not exist at all until a prior
/// `make check` has materialized them, and this module never writes to disk).
/// The one on-disk-adjacent call, [`crate::stages::constraint_catalog::render_constraint_catalog`],
/// is a pure function of the AUTHORED sources (root ontology + slice
/// modules), not a read of the generated projection, so it needs no upstream
/// product and works on a cold tree.
fn build_docs_model(
    root: &Path,
    products: &BTreeMap<String, StageProduct>,
) -> Result<gmeow_docs::DocsModel, Diag> {
    let manifest_bytes = products
        .get("stage-term-manifest")
        .and_then(|p| p.artifact(crate::stages::term_manifest::TERM_MANIFEST_RDF_PATH))
        .ok_or_else(|| err("missing stage-term-manifest product for the documentation model"))?;
    let catalog_bytes = crate::stages::constraint_catalog::render_constraint_catalog(root)
        .map_err(|e| err(format!("render the constraint catalog: {e}")))?;
    let mut model = gmeow_docs::DocsModel::discover_with_manifest_and_catalog(
        root,
        manifest_bytes,
        &catalog_bytes,
    )
    .map_err(|e| err(format!("discover the documentation model: {e}")))?;

    // The post-DAG snapshot is this consumer's retained native owner; stage-reason
    // has passed its last consumer. Its exact typed result is already in the
    // snapshot, so no extra carrier retention or closure-byte transport is needed.
    let snapshot = products.get("stage-snapshot").ok_or_else(|| {
        err("missing retained stage-snapshot for the documentation reasoning verdict")
    })?;
    let verdict =
        crate::stages::docs_render::reasoning_verdict_from_product(snapshot, "stage-snapshot")?;
    model.attach_reasoning(verdict);

    let known_term_iris: std::collections::BTreeSet<String> =
        model.terms.iter().map(|t| t.iri.clone()).collect();
    let reports = crate::bundle::diagnostics_from_product(snapshot, "stage-snapshot")?;
    let diagnostics = crate::stages::docs_render::diagnostics_digest_from_reports(
        reports.report(crate::bundle::DiagnosticReportOwner::Validate)?,
        reports.report(crate::bundle::DiagnosticReportOwner::CompileLogic)?,
        &known_term_iris,
        &model.constraint_rules,
    );
    model.attach_diagnostics(diagnostics);

    let term_loss = crate::stages::docs_render::term_loss_digest_from_upstream(
        products,
        &model.shapes,
        &model.terms,
    )?;
    model.attach_term_loss(term_loss);

    let schema_digest =
        crate::stages::docs_render::schema_fragments_from_upstream(products, &model.terms)?;
    model.attach_schema_fragments(schema_digest);

    Ok(model)
}

/// Pack `tree` into one deterministic USTAR blob and total its raw bytes.
fn rendered_format(
    format_name: &str,
    family: &str,
    tree: &BTreeMap<String, Vec<u8>>,
) -> Result<RenderedFormat, Diag> {
    if tree.is_empty() {
        return Err(err(format!(
            "the {format_name} format rendered an empty tree — refusing to measure a format \
             with no real bytes (fail-closed)"
        )));
    }
    let uncompressed_bytes = tree.values().map(|bytes| bytes.len() as u64).sum();
    let members: Vec<(String, Vec<u8>)> = tree
        .iter()
        .map(|(path, bytes)| (path.clone(), bytes.clone()))
        .collect();
    let archive = purrdf::ustar::write_archive(&members)
        .map_err(|e| err(format!("tar the {format_name} format for GTS framing: {e}")))?;
    Ok(RenderedFormat {
        format_name: format_name.to_string(),
        family: family.to_string(),
        uncompressed_bytes,
        archive,
        rep: format!("docs-measure/{format_name}"),
    })
}

/// The print format's tree: the supplied `gmeow.pdf` beside the `gmeow.typ` that
/// `gmeow-dev sync` writes, rendered by the same [`crate::print_source`] functions so
/// the two are byte-identical for one checkout. The generated axiom listings and
/// bibliography that source reads from disk must equal this run's in-memory products,
/// so the print row can never come from an older generated tree than the other
/// formats; and the PDF must record the input key of exactly that source.
fn print_tree(
    root: &Path,
    products: &BTreeMap<String, StageProduct>,
    print: &CompiledPrint,
) -> Result<BTreeMap<String, Vec<u8>>, Diag> {
    let compile_logic = products
        .get("stage-compile-logic")
        .ok_or_else(|| err("missing stage-compile-logic product for the print renderer"))?;
    for rel in crate::print_source::AXIOM_FILES {
        let in_memory = compile_logic.artifact(rel).ok_or_else(|| {
            err(format!(
                "missing axiom artifact {rel} for the print renderer"
            ))
        })?;
        check_generated_matches(root, rel, in_memory)?;
    }
    let bib = products
        .get("stage-export-references")
        .and_then(|p| p.artifact(BIB_PATH))
        .ok_or_else(|| {
            err("missing stage-export-references bibliography for the print renderer")
        })?;
    check_generated_matches(root, BIB_PATH, bib)?;

    // The schema digest comes from this run's product, as every other format's digest
    // does; the committed `generated/schemas` files are not read here.
    let mut model = gmeow_docs::DocsModel::discover(root).map_err(|e| {
        Diag::of_kind(DocsMeasureError::caused_by(
            "discover the documentation model".to_owned(),
            e,
        ))
    })?;
    let schema_digest =
        crate::stages::docs_render::schema_fragments_from_upstream(products, &model.terms)?;
    model.attach_schema_fragments(schema_digest);
    let source = crate::print_source::render_print_source(root, &model)?;
    let typ = source.typ.into_bytes();
    let rendered = docs_print_source::input_key(&typ, &source.bib);
    if print.input_key.trim() != rendered {
        return Err(err(format!(
            "the supplied gmeow.pdf was compiled from inputs keyed {}, not from the current \
             gmeow.typ and bibliography ({rendered}); regenerate it with `make check-sync \
             SYNC_MODE=update SYNC_OUTPUTS=docs`",
            print.input_key.trim()
        )));
    }
    Ok(BTreeMap::from([
        ("gmeow.pdf".to_string(), print.pdf.clone()),
        ("gmeow.typ".to_string(), typ),
    ]))
}

/// Fail unless the generated file `rel` under `root` holds exactly `in_memory`.
fn check_generated_matches(root: &Path, rel: &str, in_memory: &[u8]) -> Result<(), Diag> {
    let on_disk = std::fs::read(root.join(rel)).map_err(|e| {
        Diag::of_kind(DocsMeasureError::caused_by(
            format!("cannot read generated {rel} for the print source"),
            e,
        ))
    })?;
    if on_disk != in_memory {
        return Err(err(format!(
            "generated {rel} differs from this run's product; the print source would come \
             from an older generated tree. Run `make check-sync SYNC_MODE=update`"
        )));
    }
    Ok(())
}

/// The README written at the root of the `--format snippets` export tree.
/// Mirrors `dev_project::SNIPPETS_README` verbatim (fixed text, deterministic
/// from source) — duplicated rather than shared because the constant lives in
/// the downstream `gmeow-dev-cli` crate, which depends on this one, not the
/// reverse.
const SNIPPETS_README: &str = "\
# GMEOW documentation snippets

This directory is the **offline, agent-ingestible projection** of the GMEOW bundle
documentation. It contains one prompt-ready Markdown card per vocabulary term at
`terms/<slug>.md`. Each card is self-contained plain Markdown (metadata,
definition, and usage advice) with no site chrome and no cross-page links, so it
can be dropped straight into a prompt or a retrieval index without further
rendering.

## How to consume it

- Read a single term card directly: `terms/<slug>.md`, where `<slug>` is the
  lower-cased local name of the term.
- Ingest the whole corpus: concatenate or index every `terms/*.md` file; the set
  is complete (one card per documented term) and deterministically named.
- Regenerate the corpus from canonical sources with
  `gmeow-dev sync --mode update --outputs docs`.

The cards here are the same per-term surface the published documentation renders;
this projection simply flattens them for offline agent use.
";

/// Derive the `--format snippets` export tree from the rendered site's term
/// cards — mirrors `dev_project::source_snippets` exactly.
fn source_snippets(site: &BTreeMap<String, Vec<u8>>) -> Result<BTreeMap<String, Vec<u8>>, Diag> {
    let mut snippets = site
        .iter()
        .filter_map(|(path, bytes)| {
            let rest = path.strip_prefix("terms/")?;
            let slug = rest.strip_suffix("/card.md")?;
            Some((format!("terms/{slug}.md"), bytes.clone()))
        })
        .collect::<BTreeMap<_, _>>();
    if snippets.is_empty() {
        return Err(err(
            "source documentation render produced no term-card snippets",
        ));
    }
    snippets.insert("README.md".to_string(), SNIPPETS_README.as_bytes().to_vec());
    Ok(snippets)
}

/// The rendered Pydantic model package — THIS run's in-memory
/// `stage-export-pydantic` product artifacts, never a disk read (that
/// producer's committed-tree sibling, `pydantic::render_models_python_package`,
/// is documented as "the standalone `make check-sync SYNC_MODE=update SYNC_OUTPUTS=docs` entry" that
/// requires an already-materialized `generated/shapes` tree; this module has
/// the fresher, in-memory bytes already, from the same run that fed Design C).
fn pydantic_docs_tree(
    products: &BTreeMap<String, StageProduct>,
) -> Result<BTreeMap<String, Vec<u8>>, Diag> {
    let product = products
        .get("stage-export-pydantic")
        .ok_or_else(|| err("missing stage-export-pydantic product for the pydantic docs format"))?;
    Ok(product.artifacts())
}

/// The WHOLE-CARRIER JSON-LD-star + YAML-LD-star serialization-family tree, keyed by
/// the `dist/` basenames `make build` writes.
///
/// Deliberately NOT the bundle's `yaml-ld-archive` frame, which carries the CLAIM
/// CORPUS's projection under different member names
/// ([`crate::bundle_blobs::YAMLLD_JSONLD_MEMBER`]): this module measures the
/// distribution family a consumer downloads, and that family is the whole carrier.
fn yaml_ld_tree(carrier: &RdfDataset) -> Result<BTreeMap<String, Vec<u8>>, Diag> {
    let jsonld = crate::stages::yaml_ld::serialize_graph(carrier)
        .map_err(|e| err(format!("serialize the JSON-LD-star document: {e}")))?;
    let yamlld = crate::stages::yaml_ld::serialize_graph_yaml(carrier, None)
        .map_err(|e| err(format!("serialize the YAML-LD-star document: {e}")))?;
    Ok(BTreeMap::from([
        ("gmeow.jsonld".to_string(), jsonld.into_bytes()),
        ("gmeow.yamlld".to_string(), yamlld.into_bytes()),
    ]))
}

/// Run the committed-output-scope DAG once, entirely in memory. It selects
/// stages the way `crate::run::run_full_scoped_with_progress` does for the
/// committed scope, but opens an uncached context (no per-stage cache I/O) and
/// performs no post-run disk reconciliation, so it never writes to the tree.
fn run_pipeline_products(root: &Path, jobs: usize) -> Result<BTreeMap<String, StageProduct>, Diag> {
    let registry = crate::registry::default_registry();
    let spec = crate::run::spec_for_scope(
        crate::run::full_spec(),
        crate::run::RunOutputScope::Committed,
        &registry,
    )?;
    let graph = spec.validate()?;
    let bound = crate::loader::bind(&spec, &graph, &registry)?;
    let mut ctx = crate::scheduler::RunContext::open_uncached(root, jobs);
    // After the DAG this module reads two carriers: the snapshot dataset, and the
    // stage-reason Reasoning handle the term entailments come from. Keep those two
    // intermediates while releasing every other dead carrier at its declared frontier.
    ctx.carrier_retention = crate::scheduler::CarrierRetention::DropAfterLastConsumer;
    ctx.retain_carriers(["stage-reason", "stage-snapshot"]);
    let result = crate::scheduler::run(&graph, &bound, &mut ctx)?;
    Ok(result.products)
}

#[path = "docs_measure.tests.rs"]
#[cfg(test)]
mod tests;
