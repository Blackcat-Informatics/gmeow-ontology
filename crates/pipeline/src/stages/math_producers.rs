// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Attach the computed mathematical graphs and the two slice-owned demonstrations.
//! Reuse the admitted examples dataset so the report and probability model preserve
//! the same identities, statement evidence and values as the authored corpus.
//! The seven parity fixtures are independent witnesses for computed graphs.

mod pair;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use purrdf::{RdfDataset, RdfDatasetBuilder, RdfTerm};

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
        5,
        "R lift",
        "slices/grounding/math/tests/fixtures/lifted-r.ttl",
    ),
    (
        6,
        "ONNX lift",
        "slices/grounding/math/tests/fixtures/lifted-onnx.ttl",
    ),
    (
        7,
        "proof lift",
        "slices/grounding/math/tests/fixtures/lifted-proof.ttl",
    ),
    (
        3,
        "exact PCA residual",
        "slices/grounding/math/tests/conformance-fixtures/pca-residual-lifted.ttl",
    ),
];

/// Pair each computed graph with its carrier destination.
fn producer_turtles() -> [(&'static str, String); 8] {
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

/// Follow the local individuals of a worked example from its public entry points.
/// A reified fact belongs to the selection even when its triple is unasserted.
fn select_example(
    examples: &RdfDataset,
    namespace: &str,
    roots: &[&str],
    destination: &str,
) -> gmeow_errors::Result<Arc<RdfDataset>> {
    let mut edges: HashMap<String, Vec<_>> = HashMap::new();
    for quad in examples.owned_quads() {
        if let RdfTerm::Iri(subject) = &quad.subject
            && subject.starts_with(namespace)
        {
            edges.entry(subject.clone()).or_default().push(quad);
        }
    }
    let graph = RdfTerm::iri(destination);
    let mut builder = RdfDatasetBuilder::new();
    let mut pending = Vec::new();
    for root in roots {
        let iri = format!("{namespace}{root}");
        if !edges.contains_key(&iri) {
            return Err(gmeow_errors::Diag::of_kind(crate::error::StageFailed {
                cause: None,
                stage: "stage-math-producers".to_owned(),
                message: format!("missing example root <{iri}> for <{destination}>"),
            }));
        }
        pending.push(iri);
    }
    let mut seen = HashSet::new();
    while let Some(iri) = pending.pop() {
        if !seen.insert(iri.clone()) {
            continue;
        }
        for mut quad in edges.remove(&iri).into_iter().flatten() {
            if let RdfTerm::Iri(object) = &quad.object
                && object.starts_with(namespace)
            {
                pending.push(object.clone());
            }
            quad.graph_name = Some(graph.clone());
            builder.push_owned_quad(&quad)?;
        }
    }
    for mut reifier in examples.owned_reifiers() {
        if matches!(&reifier.reifier, RdfTerm::Iri(iri) if seen.contains(iri)) {
            reifier.graph = Some(graph.clone());
            builder.push_owned_reifier(&reifier)?;
        }
    }
    for mut annotation in examples.owned_annotations() {
        if matches!(&annotation.reifier, RdfTerm::Iri(iri) if seen.contains(iri)) {
            annotation.graph = Some(graph.clone());
            builder.push_owned_annotation(&annotation)?;
        }
    }
    Ok(builder.freeze()?)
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
fn canonical_digest(
    flat: &purrdf::RdfDataset,
    label: &str,
) -> Result<impl Eq + use<>, gmeow_errors::Diag> {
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
        "math_producers.v12-slice-examples-pair"
    }
    fn input_files(&self, root: &Path) -> Result<Vec<PathBuf>, gmeow_errors::Diag> {
        // The computed producers are self-contained native functions whose bytes ride the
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
        let examples = source.dataset().project_graph(Some(&RdfTerm::iri(
            gmeow_logic::reasoning_graphs::GRAPH_EXAMPLES,
        )))?;
        pair::check(&examples)?;
        let mut graphs = vec![
            select_example(
                &examples,
                "https://blackcatinformatics.ca/gmeow/examples/math/",
                &["forecastWorld"],
                MATH_PRODUCER_GRAPHS[4],
            )?,
            select_example(
                &examples,
                "https://blackcatinformatics.ca/gmeow/examples/math/statistics/pvalue-tri-slice#",
                &[
                    "pvalueSurface",
                    "pvalueDenotation",
                    "pvalueAssertion",
                    "pvalueObservation",
                ],
                MATH_PRODUCER_GRAPHS[5],
            )?,
        ];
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
