// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The recorded-read constraints grade a seeded run exactly as the Rust read check does.
//!
//! Each case builds the access records and receipts of a four-stage seeded pipeline through
//! the production receipt path ([`crate::reads::receipt_reads`]), publishes them with
//! [`run_record_turtle`], and grades them with [`grade`] against the authored constraints
//! of the pipeline slice. No corpus, fixture manifest or producer run is involved.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::*;
use crate::cache::{ReceiptReads, StageKeyContext};
use crate::node::{OutputFamily, SINK_CAPABILITY, Stage, StageInput, StageOutput, StageProduct};
use crate::reads::{EdgeAccess, Read, ReadSet, dead_product, mismatches, receipt_reads};

const DESCRIPTION: &str = include_str!("../../../slices/core/pipeline/module.ttl");
const ROOT: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const COMBINED: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const GMEOW: &str = "https://blackcatinformatics.ca/gmeow/";

/// The seeded pipeline: `source` feeds `mid` and `orphan`, and `mid` feeds `sink`.
const SEEDED_PIPELINE: &str = "
@prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .
@prefix logic: <https://blackcatinformatics.ca/logic/> .
gmeow:pipeline-build
    gmeow:hasStage gmeow:stage-seed-source , gmeow:stage-seed-mid ,
        gmeow:stage-seed-orphan , gmeow:stage-seed-sink ;
    logic:planFlowEdge gmeow:seed-edge-mid-source , gmeow:seed-edge-orphan-source ,
        gmeow:seed-edge-sink-mid .
gmeow:stage-seed-mid gmeow:dataflowConsumes gmeow:stage-seed-source .
gmeow:stage-seed-orphan gmeow:dataflowConsumes gmeow:stage-seed-source .
gmeow:stage-seed-sink gmeow:dataflowConsumes gmeow:stage-seed-mid ;
    gmeow:hasCapability gmeow:sinkCapability .
gmeow:seed-edge-mid-source a gmeow:BuildDataFlow ;
    gmeow:buildFlowFrom gmeow:stage-seed-source ; gmeow:buildFlowTo gmeow:stage-seed-mid .
gmeow:seed-edge-orphan-source a gmeow:BuildDataFlow ;
    gmeow:buildFlowFrom gmeow:stage-seed-source ; gmeow:buildFlowTo gmeow:stage-seed-orphan .
gmeow:seed-edge-sink-mid a gmeow:BuildDataFlow ;
    gmeow:buildFlowFrom gmeow:stage-seed-mid ; gmeow:buildFlowTo gmeow:stage-seed-sink .
";

/// One seeded stage: a name, whether it is a validation gate, and whether it is the sink.
struct SeedStage {
    id: String,
    gate: bool,
    capabilities: Vec<String>,
}

impl SeedStage {
    fn new(name: &str, gate: bool, sink: bool) -> Self {
        Self {
            id: format!("stage-seed-{name}"),
            gate,
            capabilities: if sink {
                vec![SINK_CAPABILITY.to_owned()]
            } else {
                Vec::new()
            },
        }
    }
}

impl Stage for SeedStage {
    fn id(&self) -> &str {
        &self.id
    }
    fn output_family(&self) -> OutputFamily {
        OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        &[]
    }
    fn capabilities(&self) -> &[String] {
        &self.capabilities
    }
    fn verdict_gate(&self) -> bool {
        self.gate
    }
    fn impl_version(&self) -> &str {
        "v1"
    }
    fn run(&self, _input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        Ok(StageOutput::new(StageProduct::new(self.id.clone(), "ok")))
    }
}

/// What one seeded run did.
struct Seed {
    /// Whether the sink stage read the product of `mid` through its declared edge.
    sink_reads_mid: bool,
    /// Whether `mid` ran and left a receipt in the run.
    mid_ran: bool,
    /// Whether the `orphan` stage is a validation gate, an exit the pipeline graph does not state.
    orphan_is_gate: bool,
    /// Whether the receipt of `orphan` records its reads.
    orphan_recorded: bool,
    /// What the sink's edge from `mid` declares.
    sink_declares: ReadSet,
}

impl Default for Seed {
    fn default() -> Self {
        Self {
            sink_reads_mid: true,
            mid_ran: true,
            orphan_is_gate: true,
            orphan_recorded: true,
            sink_declares: std::iter::once(Read::Dataset).collect(),
        }
    }
}

/// The Rust check's verdict and the published record of one seeded run.
struct Outcome {
    /// Lines of `mismatches` over every consumer's edges.
    rust_unread: Vec<String>,
    /// Lines of `dead_product` over every stage.
    rust_dead: Vec<String>,
    /// The Turtle record of the run.
    record: String,
}

fn receipt(stage: &SeedStage, reads: Option<ReceiptReads>) -> StageReceipt {
    let context = StageKeyContext::new(stage.id.clone(), "seed", vec![], vec![]);
    StageReceipt {
        schema_version: context.schema_version,
        action_key: crate::cache::stage_key(&context),
        context,
        stability: "stable".into(),
        cache_disposition: "persistent".into(),
        product_digest: "0".repeat(64),
        product_blob_digest: None,
        product_blob_bytes: 0,
        dataset_quads: 0,
        default_graph: None,
        provenance: None,
        content_store: None,
        graphs: vec![],
        blob_representations: vec![],
        logical_artifacts: vec![],
        typed_handles: vec![],
        reads,
    }
}

fn dataset_edge(consumer: &SeedStage, producer: &SeedStage, read: bool) -> Arc<EdgeAccess> {
    let edge = EdgeAccess::new(
        &consumer.id,
        &producer.id,
        std::iter::once(Read::Dataset).collect(),
    );
    if read {
        edge.record(Read::Dataset);
    }
    edge
}

fn run_seed(seed: &Seed) -> Outcome {
    let source = SeedStage::new("source", false, false);
    let mid = SeedStage::new("mid", false, false);
    let orphan = SeedStage::new("orphan", seed.orphan_is_gate, false);
    let sink = SeedStage::new("sink", false, true);
    let sink_edge = EdgeAccess::new(&sink.id, &mid.id, seed.sink_declares.clone());
    if seed.sink_reads_mid {
        sink_edge.record(Read::Dataset);
    }
    let edges: [(&SeedStage, Vec<Arc<EdgeAccess>>); 4] = [
        (&source, vec![]),
        (&mid, vec![dataset_edge(&mid, &source, true)]),
        (&orphan, vec![dataset_edge(&orphan, &source, true)]),
        (&sink, vec![sink_edge]),
    ];
    let declared_readers: BTreeSet<&str> = [source.id.as_str(), mid.id.as_str()].into();
    let mut rust_unread = Vec::new();
    let mut rust_dead = Vec::new();
    let mut receipts = Vec::new();
    for (stage, accesses) in &edges {
        if stage.id == mid.id && !seed.mid_ran {
            continue;
        }
        let product = StageProduct::new(stage.id.clone(), "ok");
        rust_unread.extend(mismatches(accesses));
        rust_dead.extend(dead_product(*stage, &product, &declared_readers).expect("lane lists"));
        let recorded = stage.id != orphan.id || seed.orphan_recorded;
        let reads =
            recorded.then(|| receipt_reads(*stage, &product, accesses).expect("lane lists"));
        receipts.push(receipt(stage, reads));
    }
    Outcome {
        rust_unread,
        rust_dead,
        record: run_record_turtle(&receipts, ROOT, COMBINED).expect("the seeded run publishes"),
    }
}

fn grade_seed(outcome: &Outcome) -> Vec<RecordFinding> {
    let description = format!("{DESCRIPTION}\n{SEEDED_PIPELINE}");
    grade(&description, &outcome.record).expect("the seeded run grades")
}

fn focus(finding: &RecordFinding) -> &str {
    finding.focus.strip_prefix(GMEOW).unwrap_or(&finding.focus)
}

/// A seeded run in which every edge is read and every product has a reader or an exit
/// passes the Rust check and both constraints.
#[test]
fn a_clean_seeded_run_passes_the_rust_check_and_the_constraints() {
    let outcome = run_seed(&Seed::default());
    assert!(outcome.rust_unread.is_empty(), "{:?}", outcome.rust_unread);
    assert!(outcome.rust_dead.is_empty(), "{:?}", outcome.rust_dead);
    assert_eq!(grade_seed(&outcome), vec![]);

    let identity = record_identity(&outcome.record).expect("the record is stamped");
    assert_eq!(identity.receipt_root, ROOT);
    assert_eq!(identity.combined_digest, COMBINED);
    assert_eq!(
        identity.stages,
        [
            "stage-seed-mid",
            "stage-seed-orphan",
            "stage-seed-sink",
            "stage-seed-source"
        ]
        .map(str::to_owned)
        .into()
    );
}

/// A record with no stamp is refused rather than read as an empty run.
#[test]
fn an_unstamped_record_has_no_identity() {
    let unstamped =
        "@prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .\ngmeow:r a gmeow:PipelineRun .\n";
    assert!(record_identity(unstamped).is_err());
}

/// A declared edge its consumer never read fails the Rust check and
/// `UnreadDataflowEdgeConstraint`, whose finding names the edge, with its message. The edge
/// is unread whether or not its producer left a receipt in the run.
#[test]
fn an_unread_edge_fails_both_checks_and_the_finding_names_the_edge() {
    for mid_ran in [true, false] {
        let outcome = run_seed(&Seed {
            sink_reads_mid: false,
            mid_ran,
            ..Seed::default()
        });
        assert_eq!(outcome.rust_unread.len(), 1, "{:?}", outcome.rust_unread);
        assert!(
            outcome.rust_unread[0]
                .contains("stage-seed-sink declares it reads the dataset of stage-seed-mid")
        );
        assert!(outcome.rust_dead.is_empty());

        let findings = grade_seed(&outcome);
        assert_eq!(findings.len(), 1, "mid ran: {mid_ran}: {findings:?}");
        assert_eq!(focus(&findings[0]), "seed-edge-sink-mid");
        assert_eq!(
            findings[0].constraint,
            format!("{GMEOW}UnreadDataflowEdgeConstraint")
        );
        assert_eq!(
            findings[0].failure_class,
            format!("{GMEOW}UnreadDataflowEdge")
        );
        assert!(findings[0].message.contains("has no recorded read"));
    }
}

/// A product that nothing reads and that leaves the pipeline by no exit fails the Rust
/// check and `DeadStageProductConstraint`, whose finding names the receipt of that stage.
#[test]
fn a_dead_product_fails_both_checks_and_the_finding_names_the_product() {
    let outcome = run_seed(&Seed {
        orphan_is_gate: false,
        ..Seed::default()
    });
    assert!(outcome.rust_unread.is_empty(), "{:?}", outcome.rust_unread);
    assert_eq!(outcome.rust_dead.len(), 1, "{:?}", outcome.rust_dead);
    assert!(outcome.rust_dead[0].contains("stage-seed-orphan is a dead product"));

    let findings = grade_seed(&outcome);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(
        focus(&findings[0]),
        format!("pipeline-run-{ROOT}-stage-seed-orphan")
    );
    assert_eq!(
        findings[0].constraint,
        format!("{GMEOW}DeadStageProductConstraint")
    );
    assert!(findings[0].message.contains("is dead"));
}

/// An edge that declares identity only has no lane to read: the Rust check never calls it
/// unread, and the record states the identity read, so the constraint agrees.
#[test]
fn an_identity_only_edge_is_never_unread() {
    let outcome = run_seed(&Seed {
        sink_reads_mid: false,
        sink_declares: std::iter::once(Read::Identity).collect(),
        ..Seed::default()
    });
    assert!(outcome.rust_unread.is_empty(), "{:?}", outcome.rust_unread);
    assert!(
        outcome
            .record
            .contains("{| gmeow:flowReadsLane gmeow:laneIdentity |}")
    );
    assert_eq!(grade_seed(&outcome), vec![]);
}

/// A receipt whose reads were not recorded is stated as not recorded and is never graded:
/// the product it would otherwise leave dead raises no finding, and the record does not
/// pass it off as a stage that read nothing.
#[test]
fn a_receipt_without_recorded_reads_is_reported_as_such_and_not_graded() {
    let outcome = run_seed(&Seed {
        orphan_is_gate: false,
        orphan_recorded: false,
        ..Seed::default()
    });
    assert_eq!(
        outcome.rust_dead.len(),
        1,
        "the Rust check sees the live run"
    );
    assert!(outcome.record.contains(&format!(
        "pipeline-run-{ROOT}-stage-seed-orphan\n    a gmeow:StageReceipt ;"
    )));
    assert!(outcome.record.contains("gmeow:receiptReadsRecorded false"));
    assert_eq!(grade_seed(&outcome), vec![]);
}

/// Every lane spelling a receipt stores is published as an RDF 1.2 annotation with the
/// predicate the authored edge declares it with, and parses.
#[test]
fn every_recorded_lane_is_published_as_an_annotation() {
    let lanes = [
        Read::Carrier,
        Read::Dataset,
        Read::Handle("https://example.org/graph/a".into()),
        Read::BlobRep("spans:table".into()),
        Read::Artifact("pipeline/a.json".into()),
        Read::AllArtifacts,
        Read::Identity,
    ];
    let producer = SeedStage::new("source", false, false);
    let consumer = SeedStage::new("mid", false, false);
    let edge = EdgeAccess::new(&consumer.id, &producer.id, lanes.iter().cloned().collect());
    for lane in &lanes {
        edge.record(lane.clone());
    }
    let product = StageProduct::new(consumer.id.clone(), "ok");
    let reads = receipt_reads(&consumer, &product, &[edge]).expect("lane lists");
    let record = run_record_turtle(
        &[receipt(&producer, None), receipt(&consumer, Some(reads))],
        ROOT,
        COMBINED,
    )
    .expect("the record publishes");
    for lane in &lanes {
        assert!(record.contains(&lane.turtle()), "{lane}: {record}");
    }
    purrdf::parse_dataset(record.as_bytes(), "text/turtle", None)
        .expect("the record is Turtle 1.2");
}
