// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The `math_producers` stage: fold the ten `math:` producers' output into the carrier
//! (Design A).
//!
//! Each flagship-acceptance scenario in
//! `slices/grounding/math/examples/flagship-acceptance.ttl` names a native producer entrypoint
//! (`gmeow:demonstratedByProducer`). Those entrypoints are five deterministic functions in
//! [`gmeow_math::producers`]; four build a byte-deterministic RDF graph fragment (Turtle) from
//! constants + formatted exact integers/rationals, and the fifth — the `rBridge` flagship's
//! [`gmeow_math::producers::r_lift`] — RUNS the shipped R front-end over a real committed
//! script. [`gmeow_math::producers::probability_model_seam`] folds the same way but
//! is NOT bound to a flagship scenario — it exists solely to carry the probability layer's
//! live `logic:probabilityModel` A-box crossing triple inside `gmeow.gts`.
//! [`gmeow_math::producers::pvalue_tri_slice`], likewise non-flagship, carries the signature
//! `lang:` → `logic:` → `math:` p-value round-trip inside `gmeow.gts`, and
//! [`gmeow_math::producers::clifford_twelve_thirteen`] calculates both
//! exact `Cl(12)` → `Cl(13)` positive extensions without changing the five-flagship contract.
//! [`gmeow_math::producers::r_lift`], [`onnx_lift`](gmeow_math::producers::onnx_lift), and
//! [`proof_lift`](gmeow_math::producers::proof_lift) are the EXECUTABLE ingestion lifts:
//! each runs the shipped `gmeow_math_lift` front-end (the same entrypoint the `gmeow` CLI
//! calls) over a real committed artifact embedded in the binary at compile time, so the
//! bundle carries the output of the actual R / ONNX / TSTP parsers rather than a hand-written
//! imitation of them. Only `r_lift` is flagship-bound; the manifest stays at exactly five.
//!
//! This stage RUNS all ten and parses each producer's `.turtle` into its own named carrier
//! graph ([`crate::stages::carrier::MATH_PRODUCER_GRAPHS`], in producer order). The snapshot
//! presenter reads those graphs back via `producer_graph` and folds them into `gmeow.gts`, so
//! the producer output ships in the bundle — the shippable deliverable, maximal dogfooding —
//! rather than living only behind a test-side equality gate.
//!
//! The emitted graph content comes ONLY from the producers: no hand-typed fallback, clock, or
//! randomness (the producers are pure), so those graphs are byte-deterministic. The stage reads
//! seven committed producer fixtures only as parity witnesses and hard-fails unless each is
//! graph-isomorphic to its named producer output; fixture bytes never enter the emitted graph.
//! The three lift sources themselves remain `include_str!` / `include_bytes!` compile-time
//! embeddings — those bytes ride the binary, never the machine that ran the build, and every IRI
//! they mint is a content digest of those bytes.
//! A producer/parse failure is a HARD FAIL — propagated, never swallowed (no-optionality).
//!
//! The ten attached producer graphs are computed. Target projections additionally consume
//! explicit requests from the source product, mappings, and a declared unit reference. The authored
//! `examples/*.ttl` ABox of every slice — the math slice's included — is loaded by
//! `stage-source-load` into [`gmeow_logic::reasoning_graphs::GRAPH_EXAMPLES`], where an
//! authored corpus belongs: with the loader that reads the slices, for every slice at once,
//! rather than as one grounding slice's special case bolted onto a producer stage.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use purrdf::RdfDataset;

use crate::node::{Stage, StageInput, StageOutput, StageProduct, measure_stage_phase};
use crate::stages::carrier::{MATH_PRODUCER_GRAPHS, parse_into_graph};

/// The committed producer fixtures paired with the exact producer result index they
/// witness. This parity is enforced by the production stage itself; no test is
/// permitted to call a producer to regenerate a comparison graph.
const PRODUCER_PARITY_FIXTURES: [(usize, &str, &str); 7] = [
    (
        0,
        "E8 Weyl",
        "slices/grounding/math/tests/conformance-fixtures/e8-weyl-produced.ttl",
    ),
    (
        1,
        "additive homomorphic encryption",
        "slices/grounding/math/tests/conformance-fixtures/he-scheme-produced.ttl",
    ),
    (
        2,
        "proof ingest",
        "slices/grounding/math/tests/conformance-fixtures/verification-result-produced.ttl",
    ),
    (
        7,
        "R lift",
        "slices/grounding/math/tests/fixtures/lifted-r.ttl",
    ),
    (
        8,
        "ONNX lift",
        "slices/grounding/math/tests/fixtures/lifted-onnx.ttl",
    ),
    (
        9,
        "proof lift",
        "slices/grounding/math/tests/fixtures/lifted-proof.ttl",
    ),
    (
        3,
        "exact PCA residual",
        "slices/grounding/math/tests/conformance-fixtures/pca-residual-lifted.ttl",
    ),
];

/// Run the ten producers in the pinned [`MATH_PRODUCER_GRAPHS`] order and pair each with its
/// target graph IRI. The order is the SINGLE source of the producer→graph mapping shared with
/// the snapshot presenter (both index into `MATH_PRODUCER_GRAPHS`).
fn producer_turtles() -> [(&'static str, String); 10] {
    [
        (
            MATH_PRODUCER_GRAPHS[0],
            gmeow_math::producers::e8_weyl_order().turtle,
        ),
        (
            MATH_PRODUCER_GRAPHS[1],
            gmeow_math::producers::additive_he_demo().turtle,
        ),
        (
            MATH_PRODUCER_GRAPHS[2],
            gmeow_math::producers::proof_ingest().turtle,
        ),
        (
            MATH_PRODUCER_GRAPHS[3],
            gmeow_math::producers::exact_pca_residual().turtle,
        ),
        (
            MATH_PRODUCER_GRAPHS[4],
            gmeow_math::producers::probability_model_seam().turtle,
        ),
        (
            MATH_PRODUCER_GRAPHS[5],
            gmeow_math::producers::pvalue_tri_slice().turtle,
        ),
        (
            MATH_PRODUCER_GRAPHS[6],
            gmeow_math::producers::clifford_twelve_thirteen().turtle,
        ),
        (
            MATH_PRODUCER_GRAPHS[7],
            gmeow_math::producers::r_lift().turtle,
        ),
        (
            MATH_PRODUCER_GRAPHS[8],
            gmeow_math::producers::onnx_lift().turtle,
        ),
        (
            MATH_PRODUCER_GRAPHS[9],
            gmeow_math::producers::proof_lift().turtle,
        ),
    ]
}

/// Parse Turtle and freeze its flat quad stream, the input both canonical forms read.
fn flat_dataset(
    bytes: &[u8],
    label: &str,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, gmeow_errors::Diag> {
    let parsed = purrdf::parse_dataset(bytes, "text/turtle", None).map_err(|error| {
        gmeow_errors::Diag::of_kind(crate::error::StageFailed {
            cause: None,
            stage: "stage-math-producers".to_owned(),
            message: format!("cannot parse {label} Turtle for producer parity: {error}"),
        })
    })?;
    let quads = purrdf::flat_rdf_quads_from_dataset(&parsed);
    purrdf::flat_dataset_from_quads(&quads).map_err(|error| {
        gmeow_errors::Diag::of_kind(crate::error::StageFailed {
            cause: None,
            stage: "stage-math-producers".to_owned(),
            message: format!("cannot freeze {label} graph for producer parity: {error}"),
        })
    })
}

fn canonicalization_failure(label: &str, error: impl std::fmt::Display) -> gmeow_errors::Diag {
    gmeow_errors::Diag::of_kind(crate::error::StageFailed {
        cause: None,
        stage: "stage-math-producers".to_owned(),
        message: format!("cannot canonicalize {label} graph for producer parity: {error}"),
    })
}

/// The digest of the canonical line sequence; no document is built.
fn canonical_digest(flat: &purrdf::RdfDataset, label: &str) -> Result<impl Eq, gmeow_errors::Diag> {
    purrdf::try_canonical_digest_view(
        flat,
        &mut crate::canon_control::admitted(purrdf::CANON_CORPUS_POLICY, None),
    )
    .map_err(|error| canonicalization_failure(label, error))
}

/// The canonical document, built only to describe a parity mismatch line by line.
fn canonical_document(
    flat: &purrdf::RdfDataset,
    label: &str,
) -> Result<String, gmeow_errors::Diag> {
    let canonical = purrdf::try_canonicalize(
        flat,
        &mut crate::canon_control::admitted(purrdf::CANON_CORPUS_POLICY, None),
    )
    .map_err(|error| canonicalization_failure(label, error))?;
    Ok(canonical.nquads().to_owned())
}

/// Retain the graph already computed by a failing parity check, never a stage product.
fn producer_parity_mismatch_message(
    label: &str,
    graph_iri: &str,
    relative_path: &str,
    fixture_graph: &str,
    producer_graph: &str,
) -> String {
    let expected_lines: std::collections::BTreeSet<_> = fixture_graph.lines().collect();
    let actual_lines: std::collections::BTreeSet<_> = producer_graph.lines().collect();
    let expected_only: Vec<_> = expected_lines.difference(&actual_lines).copied().collect();
    let actual_only: Vec<_> = actual_lines.difference(&expected_lines).copied().collect();
    let mut message = format!(
        "{label} producer output is not graph-isomorphic to producer fixture {relative_path}\n\
         producer graph: {graph_iri}\n\
         expected canonical graph: bytes={} quads={}\n\
         actual canonical graph: bytes={} quads={}\n\
         BEGIN ACTUAL CANONICAL N-QUADS bytes={} quads={}\n",
        fixture_graph.len(),
        fixture_graph.lines().count(),
        producer_graph.len(),
        producer_graph.lines().count(),
        producer_graph.len(),
        producer_graph.lines().count(),
    );
    message.push_str(producer_graph);
    if !producer_graph.is_empty() && !producer_graph.ends_with('\n') {
        // A framing separator is outside the byte-counted graph payload.
        message.push('\n');
    }
    message.push_str("END ACTUAL CANONICAL N-QUADS\n");
    message.push_str("Canonical-line differences below are textual; blank-node relabeling may contribute differences.\n");
    for (kind, lines) in [
        ("EXPECTED-ONLY", expected_only),
        ("ACTUAL-ONLY", actual_only),
    ] {
        message.push_str(&format!(
            "BEGIN TEXTUAL {kind} CANONICAL LINES count={}\n",
            lines.len()
        ));
        for line in lines {
            message.push_str(line);
            message.push('\n');
        }
        message.push_str(&format!("END TEXTUAL {kind} CANONICAL LINES\n"));
    }
    message
}

fn enforce_producer_fixture_parity(
    root: &Path,
    produced: &[(&str, String)],
) -> Result<(), gmeow_errors::Diag> {
    for (producer_index, label, relative_path) in PRODUCER_PARITY_FIXTURES {
        let fixture_path = root.join(relative_path);
        let fixture = std::fs::read(&fixture_path).map_err(|error| {
            gmeow_errors::Diag::of_kind(crate::error::StageFailed {
                cause: None,
                stage: "stage-math-producers".to_owned(),
                message: format!(
                    "cannot read {label} producer fixture {}: {error}",
                    fixture_path.display()
                ),
            })
        })?;
        let fixture_flat = flat_dataset(&fixture, relative_path)?;
        let producer_flat = flat_dataset(produced[producer_index].1.as_bytes(), label)?;
        if canonical_digest(&fixture_flat, relative_path)?
            != canonical_digest(&producer_flat, label)?
        {
            let fixture_graph = canonical_document(&fixture_flat, relative_path)?;
            let producer_graph = canonical_document(&producer_flat, label)?;
            return Err(gmeow_errors::Diag::of_kind(crate::error::StageFailed {
                cause: None,
                stage: "stage-math-producers".to_owned(),
                message: producer_parity_mismatch_message(
                    label,
                    produced[producer_index].0,
                    relative_path,
                    &fixture_graph,
                    &producer_graph,
                ),
            }));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "math_producers.tests.rs"]
mod tests;

/// Compute the ten producer graphs and the explicitly requested target projections.
/// Projection inputs come from declared source and mapping products.
pub struct MathProducersStage {
    consumes: Vec<String>,
}

impl MathProducersStage {
    /// Construct the stage with its source and correspondence dependencies.
    pub fn new() -> Self {
        Self {
            consumes: vec!["stage-mappings".to_owned(), "stage-source-load".to_owned()],
        }
    }
}

impl Default for MathProducersStage {
    fn default() -> Self {
        Self::new()
    }
}

impl Stage for MathProducersStage {
    fn id(&self) -> &str {
        "stage-math-producers"
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        &self.consumes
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
    fn impl_version(&self) -> &str {
        // v1: fold the five math flagship producers' graphs into the carrier.
        // v2: additionally fold the probability-model seam producer's graph (a sixth,
        // non-flagship producer carrying the live logic:probabilityModel crossing triple).
        // v3: additionally fold the p-value tri-slice producer's graph (a seventh,
        // non-flagship producer carrying the signature lang: -> logic: -> math: round-trip).
        // v4: additionally fold the exact Cl(12) -> Cl(13) producer's graph (an eighth,
        // non-flagship producer carrying both positive-extension calculations).
        // v5: additionally fold the three EXECUTABLE lift producers' graphs (r_lift,
        // onnx_lift, proof_lift) — the shipped gmeow_math_lift front-ends run over real
        // committed artifacts embedded at compile time.
        // v6: RETIRE the r_bridge_lift graph (graph/math-producers/r-bridge). That producer
        // parsed nothing — it pushed a fixed Turtle string — and r_lift, which runs the real
        // R front-end over a committed script and emits a strictly richer math:RIngestRun,
        // fully subsumes it. Ten graphs now, and the rBridge flagship names r_lift.
        // v7: RELEASE the examples-corpus read. An authored `examples/*.ttl` ABox is source,
        // not a computed producer graph, and admitting only the math slice's made every other
        // slice's demonstrators unreachable from the bundle. `stage-source-load` now loads
        // EVERY slice's corpus into graph/examples; this stage is once more purely the ten
        // native producers, with no disk read contributing to emitted graph content.
        // v8: move the five flagship producer≡fixture parity laws out of a corpus-producing
        // test and into this explicit producer boundary. The fixtures are read only as
        // witnesses and never contribute output bytes.
        // v9: retain ONNX/proof lift drift coverage at the same explicit boundary after
        // deleting the last producer-running test. Seven fixture laws now share the one
        // already-required producer execution.
        "math_producers.v10-target-projections"
    }
    fn input_files(&self, root: &Path) -> Result<Vec<PathBuf>, gmeow_errors::Diag> {
        // The ten producers are self-contained native functions whose bytes ride the
        // workspace-source BUILD_FINGERPRINT (any code change to `crates/math` yields fresh
        // cache keys), including the three lifts' `include_str!` / `include_bytes!`
        // compile-time embeddings. They need no additional input file. The seven committed producer fixtures are
        // explicit comparison witnesses, so they enter the stage action key directly.
        let mut paths: Vec<PathBuf> = PRODUCER_PARITY_FIXTURES
            .iter()
            .map(|(_, _, relative_path)| root.join(relative_path))
            .collect();
        paths.push(root.join("slices/grounding/math/projections/unit-reference.ttl"));
        paths.extend(
            gmeow_math::projection::COMPETENCY_QUERIES
                .iter()
                .map(|(name, _)| {
                    root.join("slices/grounding/math/queries/competency")
                        .join(name)
                }),
        );
        Ok(paths)
    }
    fn run(&self, input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        // Parse each producer's deterministic Turtle into its own named carrier graph and
        // fold them into one frozen dataset the snapshot presenter folds into the bundle. A
        // producer/parse failure is a HARD FAIL — propagated, never swallowed
        // (no-optionality).
        let source = input.upstream.get("stage-source-load").ok_or_else(|| {
            gmeow_errors::Diag::of_kind(crate::error::StageFailed {
                cause: None,
                stage: self.id().to_owned(),
                message: "missing declared source product for math projection requests".to_owned(),
            })
        })?;
        let reference = purrdf::parse_dataset(
            &std::fs::read(
                input
                    .root
                    .join("slices/grounding/math/projections/unit-reference.ttl"),
            )?,
            "text/turtle",
            None,
        )?;
        let mappings = input.upstream.get("stage-mappings").ok_or_else(|| {
            gmeow_errors::Diag::of_kind(crate::error::StageFailed {
                cause: None,
                stage: self.id().to_owned(),
                message: "missing declared correspondence product for mathematical projections"
                    .to_owned(),
            })
        })?;
        let alignments = mappings
            .dataset()
            .project_graph(Some(&purrdf::RdfTerm::iri(
                crate::stages::carrier::GRAPH_ALIGNMENTS,
            )))?;
        let mut artifacts = measure_stage_phase(self.id(), "math-project-requests", || {
            gmeow_math::projection::project_requests(source.dataset(), &reference, &alignments)
        })?;
        drop(alignments);
        drop(reference);
        if artifacts.is_empty() {
            return Err(gmeow_errors::Diag::of_kind(crate::error::StageFailed {
                cause: None,
                stage: self.id().to_owned(),
                message: "no authored mathematical projection request was selected".to_owned(),
            }));
        }
        for (name, query) in gmeow_math::projection::COMPETENCY_QUERIES {
            artifacts.insert(
                format!("generated/queries/math-{name}"),
                query.as_bytes().to_vec(),
            );
        }
        let turtles = measure_stage_phase(self.id(), "math-native-producers", producer_turtles);
        measure_stage_phase(self.id(), "math-producer-parity", || {
            enforce_producer_fixture_parity(input.root, &turtles)
        })?;
        let mut graphs: Vec<Arc<RdfDataset>> = Vec::with_capacity(turtles.len());
        for (graph_iri, turtle) in &turtles {
            graphs.push(parse_into_graph(
                turtle.as_bytes(),
                "text/turtle",
                graph_iri,
            )?);
        }
        let refs: Vec<&RdfDataset> = graphs.iter().map(|g| g.as_ref()).collect();
        let dataset = Arc::new(RdfDataset::union(&refs)?);
        Ok(StageOutput::new(StageProduct::from_artifacts_over(
            self.id(),
            dataset,
            artifacts,
        )?))
    }
}
