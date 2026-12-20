// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

use std::fs::OpenOptions;
use std::io::Write as _;

use gmeow_action_cache::ActionReceipt;
use gmeow_logic_compile::ir::{ContextualScope, LogicAxiom, LogicProgram};
use gmeow_logic_compile::projections::grounding_catalog::GroundingCatalog;
use purrdf::{PipelineBundle, RdfDatasetBuilder, RdfTerm, TermId, parse_dataset};

fn iri(b: &mut RdfDatasetBuilder, n: &str) -> TermId {
    b.intern_iri(&format!("http://example.org/{n}")).unwrap()
}

const GRAPH_IRI: &str = "http://example.org/graph";

fn test_context(stage_id: &str, salt: &str) -> StageKeyContext {
    StageKeyContext::new(stage_id, "test-v1", Vec::new(), Vec::new())
        .with_dimension("test-salt", salt)
}

/// Cache admission preserves the underlying I/O diagnostic when the store path is blocked.
#[test]
fn cache_open_preserves_io_cause() {
    use std::error::Error;

    let file = tempfile::NamedTempFile::new().expect("temporary file");
    let error = PipelineCache::open(file.path())
        .err()
        .expect("a file cannot serve as the cache directory");
    assert_eq!(error.code(), crate::error::CacheMismatch::register());
    let source = error
        .downcast_ref::<crate::error::CacheMismatch>()
        .and_then(Error::source)
        .expect("action-cache refusal is retained");
    assert!(
        source
            .source()
            .is_some_and(|cause| cause.is::<std::io::Error>())
    );
}

#[test]
fn prior_diagnostic_cache_revisions_are_misses_before_hydration() {
    for prior_version in [16, 17] {
        let dir = tempfile::tempdir().unwrap();
        let cache = PipelineCache::open(dir.path()).unwrap();
        let context = test_context("stage-diagnostics", "identity-revision");
        let product = StageProduct::from_artifacts(
            "stage-diagnostics",
            BTreeMap::from([(
                "diagnostics.json".to_owned(),
                b"old diagnostic identity".to_vec(),
            )]),
        )
        .expect("the stage carrier digests");
        let selection = full_selection(&product);
        let mut manifest = CachedBundle::from_product(&product, &selection).unwrap();
        manifest.version = prior_version;
        let bytes = bincode::serialize(&manifest).unwrap();
        let mut prior = context.action_context();
        prior.dimensions.insert(
            "pipeline-cache-version".to_owned(),
            prior_version.to_string(),
        );
        let mut receipt = StageReceipt::from_product(
            context.clone(),
            "stable",
            "persistent",
            &selection,
            &product,
            Some(gmeow_action_cache::bytes_digest(&bytes)),
            u64::try_from(bytes.len()).unwrap(),
        )
        .unwrap();
        receipt.action_key = prior.key().to_string();
        cache
            .store
            .publish(&prior, product.digest.clone(), receipt, &bytes)
            .unwrap();
        assert!(cache.store.get::<StageReceipt>(&prior).unwrap().is_some());
        assert_ne!(prior.key(), context.action_context().key());
        assert!(cache.get(&context).unwrap().is_none());
        assert!(cache.inspect_receipt(&context).unwrap().is_none());
        // A current publication still round-trips in the same store; the revision
        // boundary never suppresses legitimate warm diagnostic products.
        persist_test_product(&cache, &context, &product);
        assert_eq!(
            cache.get(&context).unwrap().unwrap().product.artifacts(),
            product.artifacts()
        );
        assert!(cache.store.get::<StageReceipt>(&prior).unwrap().is_some());
    }
}

fn diagnostic_test_product(
    producer: &str,
    encoded_producer: &str,
    nodes: &[gmeow_errors::DiagNode],
) -> StageProduct {
    let mut builder = RdfDatasetBuilder::new();
    let graph = builder
        .intern_iri(crate::stages::carrier::GRAPH_DIAGNOSTICS)
        .unwrap();
    builder.declare_named_graph(graph).unwrap();
    let bundle = crate::bundle::bundle_from_artifacts_over_with_rep_blob(
        builder.freeze().unwrap(),
        BTreeMap::new(),
        purrdf::provenance::DatasetProvenance::new(),
        crate::stages::carrier::REP_DIAG_NODES,
        "application/json",
        crate::node::encode_diag_nodes(encoded_producer, nodes),
    );
    StageProduct::from_bundle(producer, Arc::new(bundle)).expect("the stage carrier digests")
}

#[test]
fn diagnostic_contributions_survive_persistent_cache_and_warm_replay() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path()).unwrap();
    let stage = "stage-export-json-schema";
    for subjects in [vec![], vec!["urn:constraint:a", "urn:constraint:b"]] {
        let mut ledger = gmeow_errors::DiagLedger::new();
        for subject in &subjects {
            ledger.attach(
                &gmeow_errors::Diag::from_rdf_loss(purrdf::LossEntry {
                    code: "schema.unrepresentable".into(),
                    from: "shacl".into(),
                    to: "json-schema".into(),
                    note: "cross-node constraint is not representable".into(),
                    site: purrdf::loss::LossSite::Document {
                        path: Some("authored.ttl".into()),
                        line: None,
                        column: None,
                    },
                    subject: purrdf::loss::LossSubject::Term(purrdf::loss::LossTerm::Iri(
                        (*subject).into(),
                    )),
                    detail: Vec::new(),
                }),
                gmeow_errors::StageId::new(stage),
            );
        }
        let nodes: Vec<_> = ledger.emit_sorted().into_iter().cloned().collect();
        let product = diagnostic_test_product(stage, stage, &nodes);
        let context = test_context(stage, &format!("diagnostics-{}", subjects.len()));
        persist_test_product(&cache, &context, &product);
        let restored = cache.get(&context).unwrap().unwrap().product;
        assert_eq!(restored.digest, product.digest);
        assert_eq!(
            purrdf_lex::json::record::to_vec(&restored.diag_nodes()),
            purrdf_lex::json::record::to_vec(&nodes)
        );
        let mut replay = gmeow_errors::DiagLedger::new();
        replay.replay(restored.diag_nodes());
        assert_eq!(replay.len(), subjects.len());
        assert_eq!(replay.verdict(), ledger.verdict());
        assert_eq!(
            gmeow_errors::render::to_json(&replay.project_report("json-schema")).unwrap(),
            gmeow_errors::render::to_json(&ledger.project_report("json-schema")).unwrap(),
        );
    }
}

#[test]
#[should_panic(expected = "diagnostic contribution has the wrong producer")]
fn diagnostic_contribution_rejects_wrong_producer_even_when_empty() {
    assert_ne!(
        crate::node::encode_diag_nodes("stage-validate", &[]),
        crate::node::encode_diag_nodes("stage-export-json-schema", &[])
    );
    diagnostic_test_product("stage-validate", "stage-export-json-schema", &[]).diag_nodes();
}

#[test]
#[should_panic(expected = "missing its required diagnostics:nodes contribution")]
fn diagnostic_producer_rejects_absent_contribution() {
    StageProduct::from_artifacts("stage-export-json-schema", BTreeMap::new())
        .expect("the stage carrier digests")
        .diag_nodes();
}

#[test]
fn selected_dimension_is_a_first_class_action_key_input() {
    let base = StageKeyContext::new("stage", "test-v1", Vec::new(), Vec::new());
    assert_eq!(
        base.action_context().dimensions["pipeline-cache-version"],
        CACHE_VERSION.to_string(),
        "the product shape revision must move every pipeline action key",
    );
    let english = base.clone().with_dimension("language", "en");
    let french = base.clone().with_dimension("language", "fr");
    let docs = base.with_dimension("output", "docs");
    assert_ne!(stage_key(&english), stage_key(&french));
    assert_ne!(stage_key(&english), stage_key(&docs));
    assert_eq!(
        stage_key(&english),
        stage_key(
            &StageKeyContext::new("stage", "test-v1", vec![], vec![])
                .with_dimension("language", "en")
        ),
        "identical explicit feature selections must be cache-stable",
    );
}

#[test]
fn default_graph_commitment_covers_rdf12_reifiers_and_annotations() {
    fn product(with_annotation: bool) -> StageProduct {
        let mut builder = RdfDatasetBuilder::new();
        let reifier_term = RdfTerm::iri("http://example.org/reifier");
        let reifier = purrdf::RdfReifier::new(
            reifier_term.clone(),
            purrdf::RdfTriple::new(
                RdfTerm::iri("http://example.org/s"),
                "http://example.org/p",
                RdfTerm::iri("http://example.org/o"),
            ),
        );
        builder.push_owned_reifier(&reifier).unwrap();
        if with_annotation {
            builder
                .push_owned_annotation(&purrdf::RdfAnnotation::new(
                    reifier_term,
                    "http://example.org/confidence",
                    RdfTerm::iri("http://example.org/high"),
                ))
                .unwrap();
        }
        let dataset = builder
            .freeze()
            .expect("valid RDF 1.2 overlay-only dataset");
        StageProduct::from_bundle(
            "default-overlay",
            Arc::new(PipelineBundle::new(
                dataset,
                RdfLookaside::default(),
                Arc::new(ContentStore::new()),
                DatasetProvenance::new(),
            )),
        )
        .expect("the stage carrier digests")
    }

    let complete = default_graph_commitment(&product(true))
        .unwrap()
        .expect("overlay-only default graph is a committed lane");
    let reifier_only = default_graph_commitment(&product(false))
        .unwrap()
        .expect("default-graph reifier is a committed lane");
    assert_eq!(complete.structural_count, 2);
    assert_eq!(reifier_only.structural_count, 1);
    assert_ne!(complete.digest, reifier_only.digest);
}

/// A named receipt counts unique asserted quads in its own graph and gives
/// RDF statement metadata and absent graphs zero asserted quads.
#[test]
fn named_graph_receipts_count_only_their_asserted_quads() {
    let overlay = "http://example.org/overlay";
    let missing = "http://example.org/missing";
    let mut builder = RdfDatasetBuilder::new();
    let (s, p, o, graph) = (
        iri(&mut builder, "s"),
        iri(&mut builder, "p"),
        iri(&mut builder, "o"),
        iri(&mut builder, "graph"),
    );
    builder.push_quad(s, p, o, None).expect("default quad");
    for _ in 0..2 {
        builder.push_quad(s, p, o, Some(graph)).expect("named quad");
    }
    let reifier_term = RdfTerm::iri("http://example.org/reifier");
    let mut reifier = purrdf::RdfReifier::new(
        reifier_term.clone(),
        purrdf::RdfTriple::new(
            RdfTerm::iri("http://example.org/s"),
            "http://example.org/p",
            RdfTerm::iri("http://example.org/o"),
        ),
    );
    reifier.graph = Some(RdfTerm::iri(overlay));
    builder.push_owned_reifier(&reifier).expect("named reifier");
    let mut annotation = purrdf::RdfAnnotation::new(
        reifier_term,
        "http://example.org/evidence",
        RdfTerm::iri("http://example.org/source"),
    );
    annotation.graph = Some(RdfTerm::iri(overlay));
    builder
        .push_owned_annotation(&annotation)
        .expect("named annotation");
    let product = StageProduct::from_artifacts_over(
        "named-counts",
        builder.freeze().expect("valid named graphs"),
        BTreeMap::new(),
    )
    .expect("the carrier digests");
    let selection = ReceiptOutputSelection {
        graphs: [overlay, GRAPH_IRI, missing, GRAPH_IRI]
            .map(str::to_owned)
            .to_vec(),
        ..ReceiptOutputSelection::default()
    };
    let receipt = PipelineCache::receipt_only(
        &test_context("named-counts", "graph-structure"),
        "stable",
        "recompute",
        &selection,
        &product,
    )
    .expect("the named graph identities are admitted");
    assert_eq!(
        receipt
            .graphs
            .iter()
            .map(|record| (record.identity.as_str(), record.structural_count))
            .collect::<Vec<_>>(),
        [(GRAPH_IRI, 1), (missing, 0), (overlay, 0)],
    );
}

fn full_selection(product: &StageProduct) -> ReceiptOutputSelection {
    ReceiptOutputSelection {
        graphs: product_graph_names(product),
        blob_representations: product
            .bundle()
            .lookaside()
            .blobs
            .iter()
            .filter_map(|record| record.representation.clone())
            .collect(),
        logical_artifacts: product
            .bundle()
            .lookaside()
            .resources
            .iter()
            .filter_map(|resource| resource.name.clone())
            .collect(),
        handles: product.bundle().handles().keys().cloned().collect(),
        default_graph: default_graph_commitment(product).unwrap(),
        provenance: provenance_commitment(product).unwrap(),
        content_store: content_store_commitment(product).unwrap(),
    }
}

fn product_graph_names(product: &StageProduct) -> Vec<String> {
    product
        .dataset()
        .owned_named_graphs()
        .filter_map(|term| match term {
            RdfTerm::Iri(iri) => Some(iri),
            _ => None,
        })
        .collect()
}

fn persist_test_product(
    cache: &PipelineCache,
    context: &StageKeyContext,
    product: &StageProduct,
) -> StageReceipt {
    cache
        .put(
            context,
            "stable",
            "persistent",
            &full_selection(product),
            product,
        )
        .unwrap()
}

fn rewrite_test_receipt(
    cache: &PipelineCache,
    action_key: &str,
    mutate: impl FnOnce(&mut ActionReceipt<StageReceipt>),
) {
    let path = cache.receipt_path(action_key);
    let envelope = purrdf_lex::json::record::read_document(&std::fs::read(&path).unwrap()).unwrap();
    let mut receipt: ActionReceipt<StageReceipt> = purrdf_lex::json::record::FromJson::from_json(
        envelope.as_object().unwrap().get("receipt").unwrap(),
    )
    .unwrap();
    mutate(&mut receipt);
    let envelope = purrdf_lex::json::Object::new()
        .with("receipt_digest", receipt.digest())
        .with(
            "receipt",
            purrdf_lex::json::record::ToJson::to_json(&receipt),
        );
    std::fs::write(path, purrdf_lex::json::record::to_vec(&envelope)).unwrap();
}

fn write_test_receipt(cache: &PipelineCache, receipt: StageReceipt) {
    let action_key = receipt.action_key.clone();
    rewrite_test_receipt(cache, &action_key, |common| {
        if let Some(digest) = &receipt.product_blob_digest {
            common.product_blob = BlobRef {
                digest: digest.clone(),
                bytes: receipt.product_blob_bytes,
            };
        }
        common.payload = receipt;
    });
}

/// A tiny but real [`LogicProgram`] whose canonical RDF-1.2 projection backs the
/// cache's `Logic` handle. The cache persists this complete typed value separately
/// because the governed graph projection is deliberately lossy.
fn sample_logic_program() -> LogicProgram {
    let ax = |s: &str, o: &str| {
        LogicAxiom::new(
            s,
            "http://www.w3.org/1999/02/22-rdf-syntax-ns#type",
            gmeow_logic_compile::ir::AtomicTerm::resource(o),
            false,
            ContextualScope::default(),
        )
        .expect("valid axiom")
    };
    LogicProgram::new(
        vec![
            ax(
                "https://blackcatinformatics.ca/gmeow/Animal",
                "https://blackcatinformatics.ca/logic/Kind",
            ),
            ax(
                "https://blackcatinformatics.ca/gmeow/Cat",
                "https://blackcatinformatics.ca/logic/Subkind",
            ),
        ],
        vec![],
        vec![],
        None,
    )
}

/// A non-trivial dataset: one default-graph quad plus the canonical RDF-1.2
/// projection of [`sample_logic_program`] folded into named graph [`GRAPH_IRI`]
/// (so the attached `Logic` handle has a real, re-derivable backing graph).
fn dataset_with_named_graph() -> Arc<purrdf::RdfDataset> {
    let arts = gmeow_logic_compile::projections::compile_program(&sample_logic_program(), |_| {
        Ok(Default::default())
    })
    .expect("compile sample program");
    let logic_ds = parse_dataset(
        arts.canonical_rdf12
            .clone()
            .into_text()
            .unwrap()
            .content
            .as_bytes(),
        "text/turtle",
        None,
    )
    .expect("parse canonical rdf12");

    let mut b = RdfDatasetBuilder::new();
    let (s, p, o) = (iri(&mut b, "s"), iri(&mut b, "p"), iri(&mut b, "o"));
    b.push_quad(s, p, o, None).unwrap(); // a default-graph quad
    // Fold every triple of the logic projection into the named graph GRAPH_IRI.
    let graph = RdfTerm::Iri(GRAPH_IRI.to_owned());
    for quad in logic_ds.owned_quads() {
        let mut routed = quad.clone();
        routed.graph_name = Some(graph.clone());
        b.push_owned_quad(&routed).unwrap();
    }
    b.freeze().expect("valid")
}

/// Build a richly populated bundle: dataset (≥1 named graph), a lookaside Blob
/// resource + matching blob, a populated provenance, and one attached handle.
fn rich_bundle() -> PipelineBundle<PipelineHandle> {
    let dataset = dataset_with_named_graph();

    // A byte-artifact-lane Blob resource + matching content-store blob.
    let mut blobs = ContentStore::new();
    let blob_digest = blobs.insert(b"artifact-bytes".to_vec());
    let mut lookaside = RdfLookaside::default();
    lookaside.resources.push(
        RdfLookasideResource::new(RdfLookasideKind::Blob)
            .with_name("generated/x.ttl")
            .with_digest(blob_digest.to_hex()),
    );

    // A populated provenance with a registered unit + an occurrence.
    let mut prov = DatasetProvenance::new();
    let unit = prov
        .register_unit("slices/core/epistemics", OriginKind::Source)
        .unwrap();
    let artifact = prov
        .register_artifact("slices/core/epistemics/epistemics.ttl")
        .unwrap();
    prov.record_occurrence(
        QuadHandle::from_index(0),
        unit,
        artifact,
        Some("epistemics.ttl:1".to_owned()),
    );

    let mut bundle = PipelineBundle::new(dataset, lookaside, Arc::new(blobs), prov);

    // Attach the REAL typed Logic handle (C6) over the named graph: the
    // payload is the compiled program, pinned to the canonical digest of its
    // backing `graph/logic` projection.
    let program = Arc::new(sample_logic_program());
    let pinned = bundle
        .graph_digest(
            GRAPH_IRI,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .unwrap();
    bundle
        .pin_handle(
            GRAPH_IRI,
            PipelineHandle::Logic(program),
            pinned,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .expect("pin handle over the named graph");
    bundle
}

/// A synthetic compiler publication with real source-attributed loss, causal
/// edges and both present/absent frame locations for the map-shaped codec.
fn report_publication() -> crate::bundle::CompiledLogicPublication {
    use crate::bundle::{CompiledLogicPublication, LogicReportInputs};
    use gmeow_logic_compile::ir::PreservationKind;
    use gmeow_logic_compile::loss_ledger::LossLedger;
    use gmeow_logic_compile::projections::report::{ProjectionReportRow, ReportHeader};
    let program = Arc::new(sample_logic_program());
    let mut loss = LossLedger::new();
    loss.record_projection_drops_attributed(
        "owl-dl",
        PreservationKind::SoundUnder,
        &["standpoint requires projection".into()],
        &[(
            "source-owned distinction".into(),
            Some("https://example.org/source-term".into()),
        )],
    );
    let mut nodes = loss.to_nodes();
    let actual = nodes
        .iter_mut()
        .find(|node| !node.antecedents.is_empty())
        .unwrap();
    actual.frames.push(gmeow_errors::SerFrame {
        message: "while projecting the selected source".into(),
        at: Some(gmeow_errors::SerLocation {
            file: "synthetic-source.ttl".into(),
            line: 17,
            column: 3,
        }),
    });
    actual.frames.push(gmeow_errors::SerFrame {
        message: "retained context without a location".into(),
        at: None,
    });
    let mut header = ReportHeader::of_program(&program);
    header.correspondence_count = 0;
    CompiledLogicPublication {
        program,
        report: LogicReportInputs {
            header,
            base_correspondence_count: 5,
            base_lawful_uplift_count: 3,
            projections: vec![ProjectionReportRow {
                target: "owl-dl".into(),
                is_rdf: true,
                preservation: PreservationKind::SoundUnder,
                complexity: "2NEXPTIME".into(),
            }],
            loss: LossLedger::from_nodes(nodes),
        },
    }
}

/// Publish the tiny report fixture through the same native handle commitment.
fn report_product(publication: crate::bundle::CompiledLogicPublication) -> StageProduct {
    let source = rich_bundle();
    let mut bundle = crate::bundle::bundle_from_artifacts_over(
        source.dataset_arc(),
        crate::bundle::bundle_artifacts(&source),
        source.provenance().clone(),
    );
    let pin = bundle
        .graph_digest(
            GRAPH_IRI,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .unwrap();
    bundle
        .pin_handle(
            GRAPH_IRI,
            PipelineHandle::CompiledLogic(Arc::new(publication)),
            pin,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .unwrap();
    StageProduct::from_bundle("stage-compile-logic", Arc::new(bundle))
        .expect("the stage carrier digests")
}

/// CBOR hydration retains the complete ledger and compact metadata; native
/// consumers share the program and report lifetime ends with the source product.
#[test]
fn cached_compiled_logic_preserves_report_metadata_and_complete_loss() {
    let publication = report_publication();
    let expected_nodes = publication.report.loss.to_nodes();
    let expected_header = publication.report.header;
    let expected_rows = publication.report.projections.clone();
    let program = Arc::clone(&publication.program);
    let product = report_product(publication);
    let handle = &product.bundle().handle(GRAPH_IRI).unwrap().payload;
    let PipelineHandle::CompiledLogic(shared) = handle else {
        panic!("compiled publication")
    };
    let weak = Arc::downgrade(shared);
    assert!(Arc::ptr_eq(handle.logic_program().unwrap(), &program));
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path()).unwrap();
    let context = test_context("stage-compile-logic", "native-report");
    let receipt = persist_test_product(&cache, &context, &product);
    let restored = cache.get(&context).unwrap().unwrap();
    assert_eq!(restored.receipt, receipt);
    assert_eq!(restored.product.digest, product.digest);
    assert_eq!(restored.product.artifacts(), product.artifacts());
    let PipelineHandle::CompiledLogic(rebuilt) =
        &restored.product.bundle().handle(GRAPH_IRI).unwrap().payload
    else {
        panic!("complete report publication")
    };
    assert_eq!(rebuilt.report.header, expected_header);
    assert_eq!(rebuilt.report.projections, expected_rows);
    assert_eq!(rebuilt.report.base_correspondence_count, 5);
    assert_eq!(rebuilt.report.base_lawful_uplift_count, 3);
    assert_eq!(rebuilt.report.loss.to_nodes(), expected_nodes);
    let released = product.into_carrier_released().unwrap();
    assert!(weak.upgrade().is_none());
    assert!(released.bundle().handles().is_empty());
    assert_eq!(released.artifacts(), restored.product.artifacts());
}

/// Metadata and loss mutations fail both the handle commitment and the enclosing
/// product commitment, even with unchanged graph bytes and valid CBOR encoding.
#[test]
fn cached_compiled_logic_rejects_report_metadata_and_loss_tampering() {
    for mutation in 0..8 {
        let product = report_product(report_publication());
        let mut cached = CachedBundle::from_product(&product, &full_selection(&product)).unwrap();
        let original = cached.handles[0].typed_payload.as_deref().unwrap();
        let mut changed: crate::bundle::CompiledLogicPublication =
            ciborium::de::from_reader(original).unwrap();
        match mutation {
            0 => changed.report.header.formula_count += 1,
            1 => changed.report.base_correspondence_count += 1,
            2 => changed.report.base_lawful_uplift_count += 1,
            3 => changed.report.projections[0].target.push_str("-changed"),
            4 => changed.report.projections[0]
                .complexity
                .push_str("-changed"),
            5 => {
                changed.report.projections[0].preservation =
                    gmeow_logic_compile::ir::PreservationKind::CompleteOver
            }
            6 => changed.report.projections[0].is_rdf = false,
            _ => {
                let mut nodes = changed.report.loss.to_nodes();
                let actual = nodes
                    .iter_mut()
                    .find(|node| !node.antecedents.is_empty())
                    .unwrap();
                actual.observations[0].message.push_str(" changed");
                actual.frames[0].message.push_str(" changed");
                changed.report.loss =
                    gmeow_logic_compile::loss_ledger::LossLedger::from_nodes(nodes);
            }
        }
        let changed = PipelineHandle::CompiledLogic(Arc::new(changed));
        cached.handles[0].typed_payload = Some(encode_handle(&changed).unwrap().into());
        let encoded = bincode::serialize(&cached).unwrap();
        let stale_handle: CachedBundle = bincode::deserialize(&encoded).unwrap();
        assert!(
            stale_handle
                .into_product()
                .unwrap_err()
                .is::<crate::error::CacheMismatch>()
        );
        cached.handles[0].payload_digest = handle_payload_digest(&changed);
        assert!(
            cached
                .into_product()
                .unwrap_err()
                .is::<crate::error::CacheMismatch>()
        );
    }
}

/// Missing or noncanonical byte envelopes cannot hydrate a native publication.
#[test]
fn native_publication_codecs_refuse_missing_truncated_and_trailing_payloads() {
    #[derive(Serialize)]
    struct ProgramOnly<'a> {
        program: &'a LogicProgram,
    }
    let publication = report_publication();
    let mut incomplete = Vec::new();
    ciborium::ser::into_writer(
        &ProgramOnly {
            program: &publication.program,
        },
        &mut incomplete,
    )
    .unwrap();
    assert!(rebuild_handle("compiled-logic", Some(&incomplete)).is_err());
    let handle = PipelineHandle::CompiledLogic(Arc::new(publication));
    let mut bytes = encode_handle(&handle).unwrap();
    assert!(rebuild_handle("compiled-logic", None).is_err());
    assert!(rebuild_handle("compiled-logic", Some(&bytes[..bytes.len() - 1])).is_err());
    bytes.push(0);
    assert!(rebuild_handle("compiled-logic", Some(&bytes)).is_err());

    let program = crate::stages::compile_logic::synthetic_affine_program();
    let ontology = parse_dataset(b"", "text/turtle", None).unwrap();
    let catalog = GroundingCatalog::from_program(
        program,
        &gmeow_logic_compile::ingest::DslView::new(&ontology),
        &[],
    )
    .unwrap();
    let mut malformed = catalog.program().clone();
    malformed.correspondences[0].source_endpoint = Some("urn:malformed:source".to_owned());
    malformed.correspondences[0].target_endpoint = None;
    // Bincode records use positional fields. Forge a complete envelope so native
    // admission, rather than a truncated-record failure, must refuse the half-pair.
    let malformed = bincode::serialize(&(
        malformed,
        BTreeMap::<(String, String), Vec<String>>::new(),
        BTreeMap::<String, String>::new(),
        catalog.identity(),
    ))
    .unwrap();
    let error = rebuild_handle("grounding-catalog", Some(&malformed))
        .expect_err("incomplete endpoints must refuse before content-key computation");
    assert!(
        error
            .to_string()
            .contains("endpoints must be present together")
    );
    let handle = PipelineHandle::GroundingCatalog(Arc::new(catalog));
    let mut bytes = encode_handle(&handle).unwrap();
    assert!(rebuild_handle("grounding-catalog", None).is_err());
    assert!(rebuild_handle("grounding-catalog", Some(&bytes[..bytes.len() - 1])).is_err());
    bytes.push(0);
    assert!(rebuild_handle("grounding-catalog", Some(&bytes)).is_err());
    bytes.truncate(bytes.len() - 1);
    *bytes.last_mut().unwrap() ^= 1;
    assert!(
        rebuild_handle("grounding-catalog", Some(&bytes)).is_err(),
        "derived native catalog identity must authenticate its payload"
    );
}

fn canon_hex(ds: &purrdf::RdfDataset) -> String {
    let canonical = purrdf::try_canonicalize(
        ds,
        &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
    )
    .expect("the fixture graph canonicalizes");
    ContentDigest::of(canonical.nquads().as_bytes()).to_hex()
}

#[test]
fn cached_bundle_structural_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path()).unwrap();

    let original = rich_bundle();
    let product = StageProduct::from_bundle("stage-rich", Arc::new(original.clone()))
        .expect("the stage carrier digests");
    let context = test_context("stage-rich", "structural-round-trip");
    persist_test_product(&cache, &context, &product);

    let got = cache.get(&context).unwrap().expect("cache hit");
    let recon = got.product.bundle();

    // dataset: canonical hash equal.
    assert_eq!(
        canon_hex(recon.dataset()),
        canon_hex(original.dataset()),
        "dataset canonical hash preserved"
    );

    // lookaside: every resource + blob record equal.
    assert_eq!(
        recon.lookaside(),
        original.lookaside(),
        "lookaside reconstructed field-for-field"
    );

    // blobs: every digest → bytes equal.
    assert_eq!(recon.blobs(), original.blobs(), "blob store preserved");

    // Native handles are restored completely and remain pin-valid.
    assert_eq!(
        recon.handles().len(),
        original.handles().len(),
        "handle count"
    );
    let entry = recon.handle(GRAPH_IRI).expect("handle re-attached");
    let PipelineHandle::Logic(reconstituted) = &entry.payload else {
        panic!("handle arm preserved (Logic)");
    };
    // The complete typed Logic handle (C6) survives serialization while remaining
    // pinned to its governed `graph/logic` projection.
    assert_eq!(
        reconstituted.canonical_key(),
        sample_logic_program().canonical_key(),
        "the cache preserved the Logic handle's program canonical-key-equal"
    );
    // The pinned digest matches the LIVE backing graph (pin_handle re-checked it).
    assert_eq!(
        entry.content_digest,
        recon
            .graph_digest(
                GRAPH_IRI,
                &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None)
            )
            .unwrap(),
        "handle pin matches the reconstituted graph"
    );
    let published_pin = purrdf::try_graph_digest_view(
        original.dataset(),
        GRAPH_IRI,
        &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
    )
    .expect("the published graph has a canonical line-sequence digest");
    assert_eq!(entry.content_digest.as_bytes(), published_pin.as_bytes());

    // provenance: public projection equal.
    assert_eq!(
        recon.provenance().public_projection(),
        original.provenance().public_projection(),
        "public provenance projection preserved"
    );

    // digest: bundle content fold equal.
    assert_eq!(
        recon
            .digest(&mut purrdf::CanonicalizationControl::new(
                purrdf::CANON_CORPUS_POLICY,
                None
            ))
            .expect("the restored carrier digests"),
        original
            .digest(&mut purrdf::CanonicalizationControl::new(
                purrdf::CANON_CORPUS_POLICY,
                None
            ))
            .expect("the original carrier digests"),
        "bundle digest preserved"
    );

    // byte-artifact lane: reproduced byte-for-byte.
    assert_eq!(
        got.product.artifacts(),
        product.artifacts(),
        "byte-artifact lane reproduced exactly"
    );
    // The product's cache-key digest is preserved too.
    assert_eq!(
        got.product.digest, product.digest,
        "stage-product digest preserved"
    );
}

#[test]
fn cached_payloads_borrow_authenticated_input_without_changing_wire_bytes() {
    let product = StageProduct::from_bundle("stage-rich", Arc::new(rich_bundle()))
        .expect("the stage carrier digests");
    let publisher = CachedBundle::from_product(&product, &full_selection(&product)).unwrap();
    assert!(
        !publisher.blobs.is_empty(),
        "the fixture must exercise a blob"
    );
    for (digest, bytes) in product.raw_bundle().blobs().iter() {
        let published = &publisher.blobs[&digest.to_hex()];
        assert!(std::ptr::eq::<[u8]>(bytes.as_ref(), published.as_ref()));
    }
    let encoded = bincode::serialize(&publisher).unwrap();
    let owned: CachedBundle<Vec<u8>> = bincode::deserialize(&encoded).unwrap();
    assert_eq!(bincode::serialize(&owned).unwrap(), encoded);
    let borrowed: CachedBundle<&[u8]> = bincode::deserialize(&encoded).unwrap();
    let assert_borrowed = |bytes: &[u8]| {
        assert!(!bytes.is_empty(), "the fixture must exercise a payload");
        let start = encoded.as_ptr().addr();
        let end = start + encoded.len();
        assert!(bytes.as_ptr().addr() >= start);
        assert!(bytes.as_ptr().addr() + bytes.len() <= end);
    };
    assert_borrowed(borrowed.dataset_pack);
    for bytes in borrowed.blobs.values() {
        assert_borrowed(bytes);
    }
    for handle in &borrowed.handles {
        assert_borrowed(handle.typed_payload.unwrap());
    }
    assert_eq!(bincode::serialize(&borrowed).unwrap(), encoded);
    assert_eq!(borrowed.into_product().unwrap().digest, product.digest);
}

#[test]
fn exact_artifact_selection_returns_only_the_requested_payload() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path()).unwrap();
    let product = StageProduct::from_artifacts(
        "stage-select",
        BTreeMap::from([
            ("wanted.json".to_owned(), b"wanted".to_vec()),
            ("other.json".to_owned(), "other".repeat(16_384).into_bytes()),
        ]),
    )
    .expect("the stage carrier digests");
    let context = test_context("stage-select", "one-artifact");
    let receipt = persist_test_product(&cache, &context, &product);
    let hit = cache
        .get_artifact(&context, "wanted.json")
        .unwrap()
        .unwrap();
    assert_eq!(hit.receipt, receipt);
    assert_eq!(
        hit.artifacts,
        BTreeMap::from([("wanted.json".into(), b"wanted".to_vec())])
    );
    assert_eq!(
        hit.transferred_bytes, receipt.product_blob_bytes,
        "the complete product is still authenticated"
    );

    let error = cache.get_artifact(&context, "absent.json").unwrap_err();
    assert!(error.is::<crate::error::StageFailed>(), "{error}");
    assert!(
        cache
            .get_artifact(
                &test_context("stage-select", "absent-action"),
                "wanted.json"
            )
            .unwrap()
            .is_none()
    );
}

#[test]
fn selected_artifacts_share_authentication_and_fail_on_missing_members() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path()).unwrap();
    let product = StageProduct::from_artifacts(
        "stage-select",
        BTreeMap::from([
            ("first.json".to_owned(), b"first".to_vec()),
            ("second.json".to_owned(), b"second".to_vec()),
            (
                "unselected.json".to_owned(),
                "other".repeat(16_384).into_bytes(),
            ),
        ]),
    )
    .expect("the stage carrier digests");
    let context = test_context("stage-select", "several-artifacts");
    let receipt = persist_test_product(&cache, &context, &product);
    let hit = cache
        .get_selected_artifacts(&context, &["second.json", "first.json", "second.json"])
        .unwrap()
        .unwrap();
    assert_eq!(hit.receipt, receipt);
    assert_eq!(hit.transferred_bytes, receipt.product_blob_bytes);
    assert_eq!(
        hit.artifacts,
        BTreeMap::from([
            ("first.json".to_owned(), b"first".to_vec()),
            ("second.json".to_owned(), b"second".to_vec()),
        ])
    );
    let error = cache
        .get_selected_artifacts(&context, &["first.json", "absent.json"])
        .unwrap_err();
    assert!(error.is::<crate::error::StageFailed>(), "{error}");
    let empty = cache
        .get_selected_artifacts(&context, &[])
        .unwrap()
        .unwrap();
    assert_eq!(empty.receipt, receipt);
    assert!(empty.artifacts.is_empty());
}

#[test]
fn exact_artifact_selection_rejects_corruption_in_an_unselected_payload() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path()).unwrap();
    let product = StageProduct::from_artifacts(
        "stage-select",
        BTreeMap::from([
            ("wanted.json".to_owned(), b"wanted".to_vec()),
            ("other.json".to_owned(), b"other".to_vec()),
        ]),
    )
    .expect("the stage carrier digests");
    let context = test_context("stage-select", "unselected-corruption");
    let mut receipt = persist_test_product(&cache, &context, &product);
    let original = std::fs::read(
        cache
            .store
            .root()
            .join("blobs")
            .join(receipt.product_blob_digest.as_ref().unwrap()),
    )
    .unwrap();
    let mut manifest: CachedBundle = bincode::deserialize(&original).unwrap();
    let other_digest = ContentDigest::of(b"other").to_hex();
    manifest.blobs.get_mut(&other_digest).unwrap()[0] ^= 0xff;

    // Authenticate the enclosing bytes so only the unselected artifact's
    // own commitment can detect this internally inconsistent product.
    let corrupted = bincode::serialize(&manifest).unwrap();
    let digest = ContentDigest::of(&corrupted).to_hex();
    std::fs::write(cache.store.root().join("blobs").join(&digest), &corrupted).unwrap();
    receipt.product_blob_digest = Some(digest);
    receipt.product_blob_bytes = u64::try_from(corrupted.len()).unwrap();
    write_test_receipt(&cache, receipt);
    let error = cache.get_artifact(&context, "wanted.json").unwrap_err();
    assert!(error.is::<crate::error::CacheMismatch>(), "{error}");
    let error = cache
        .get_selected_artifacts(&context, &["wanted.json", "wanted.json"])
        .unwrap_err();
    assert!(error.is::<crate::error::CacheMismatch>(), "{error}");
    let error = cache.get_selected_artifacts(&context, &[]).unwrap_err();
    assert!(error.is::<crate::error::CacheMismatch>(), "{error}");
}

#[test]
fn selective_artifact_hit_matches_full_hydration_and_receipt() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path()).unwrap();
    let product = StageProduct::from_bundle("stage-rich", Arc::new(rich_bundle()))
        .expect("the stage carrier digests");
    let context = test_context("stage-rich", "artifact-only-hit");
    let receipt = persist_test_product(&cache, &context, &product);

    assert_eq!(
        cache
            .inspect_receipt(&context)
            .expect("receipt inspection")
            .expect("receipt exists"),
        receipt
    );
    let selective = cache
        .get_artifacts(&context)
        .expect("selective lookup")
        .expect("selective hit");
    let full = cache.get(&context).expect("full lookup").expect("full hit");
    assert_eq!(selective.receipt, full.receipt);
    assert_eq!(selective.artifacts, full.product.artifacts());
    assert_eq!(
        selective.transferred_bytes, full.hydrated_bytes,
        "both paths authenticate the same complete product blob"
    );
}

#[test]
fn selective_artifact_hit_rejects_inner_digest_corruption() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path()).unwrap();
    let product = StageProduct::from_bundle("stage-rich", Arc::new(rich_bundle()))
        .expect("the stage carrier digests");
    let context = test_context("stage-rich", "artifact-inner-corruption");
    let mut receipt = persist_test_product(&cache, &context, &product);
    let original_blob = cache
        .store
        .root()
        .join("blobs")
        .join(receipt.product_blob_digest.as_ref().unwrap());
    let mut manifest: CachedBundle =
        bincode::deserialize(&std::fs::read(original_blob).unwrap()).unwrap();
    let artifact_digest = manifest.lookaside.resources[0]
        .content_digest
        .clone()
        .expect("artifact digest");
    manifest.blobs.get_mut(&artifact_digest).unwrap()[0] ^= 0xff;

    // Keep the enclosing product blob self-consistent so the selective reader must
    // reach and enforce the receipt's artifact-level digest, not merely the outer hash.
    let corrupted = bincode::serialize(&manifest).unwrap();
    let corrupted_digest = ContentDigest::of(&corrupted).to_hex();
    std::fs::write(
        cache.store.root().join("blobs").join(&corrupted_digest),
        &corrupted,
    )
    .unwrap();
    receipt.product_blob_digest = Some(corrupted_digest);
    receipt.product_blob_bytes = u64::try_from(corrupted.len()).unwrap();
    write_test_receipt(&cache, receipt);

    let error = cache
        .get_artifacts(&context)
        .expect_err("artifact digest mismatch must hard-fail");
    assert!(error.is::<crate::error::CacheMismatch>(), "{error}");
}

/// A forged payload can be internally well encoded and still contradict the
/// product identity the authenticated producer published.
#[test]
fn restored_typed_product_rejects_a_changed_payload_under_the_old_digest() {
    let product = StageProduct::from_bundle("stage-rich", Arc::new(rich_bundle()))
        .expect("the stage carrier digests");
    let mut manifest = CachedBundle::from_product(&product, &full_selection(&product)).unwrap();
    let handle = &mut manifest.handles[0];
    let mut program: LogicProgram =
        bincode::deserialize(handle.typed_payload.as_ref().unwrap()).unwrap();
    program.source_iri = Some("https://example.org/forged-source".into());
    handle.typed_payload = Some(bincode::serialize(&program).unwrap().into());
    handle.payload_digest = handle_payload_digest(&PipelineHandle::Logic(Arc::new(program)));
    let error = manifest
        .into_product()
        .expect_err("the whole-product commitment must be recomputed");
    assert!(error.is::<crate::error::CacheMismatch>(), "{error}");
}

/// Counts are a projection, so equal-length answers and unprojected row
/// contracts must still have different native commitments.
#[test]
fn reasoning_rows_and_declared_schema_change_native_identity() {
    use gmeow_logic::result::ResultPayload;
    use gmeow_logic::result_shape::{ColumnKind, ResultColumn, ResultShape, RowCardinality};
    let first = sample_reasoning_result(ResultPayload::Bindings(vec![BTreeMap::from([(
        "x".into(),
        "https://example.org/a".into(),
    )])]));
    let second = sample_reasoning_result(ResultPayload::Bindings(vec![BTreeMap::from([(
        "x".into(),
        "https://example.org/b".into(),
    )])]));
    let mut schema = first.clone();
    schema.row_schema = Some(ResultShape::new(
        vec![ResultColumn::required("x", ColumnKind::Iri)],
        RowCardinality::Contains,
    ));
    let projection = gmeow_logic::result_rdf::project_reasoning_result(&first)
        .expect("project the valid initial binding result");
    for changed in [second, schema] {
        assert_eq!(
            projection,
            gmeow_logic::result_rdf::project_reasoning_result(&changed)
                .expect("project the valid changed binding result")
        );
        assert_ne!(
            handle_payload_digest(&PipelineHandle::Reasoning(Arc::new(first.clone()))),
            handle_payload_digest(&PipelineHandle::Reasoning(Arc::new(changed))),
        );
    }
}

/// Residue boundaries and optional provenance cannot be flattened into an
/// ambiguous newline-delimited cache key.
#[test]
fn relational_residue_and_source_boundaries_change_native_identity() {
    use gmeow_logic_compile::relational_core::{RcResidue, RelationalCoreProgram};
    let first = RelationalCoreProgram {
        facts: Vec::new(),
        rules: Vec::new(),
        residue: vec![RcResidue {
            reason: "a\nb".into(),
        }],
        source_iri: None,
    };
    let mut second = first.clone();
    second.residue = vec![
        RcResidue { reason: "a".into() },
        RcResidue { reason: "b".into() },
    ];
    let mut source = first.clone();
    source.source_iri = Some(String::new());
    // Complete original bytes and both production digests were captured before
    // replacing the encoder; the fixture is never derived from the new writer.
    let check_reference = |case: &str, program: &RelationalCoreProgram| {
        let row = include_str!("fixtures/relational-core-cbor-v1.txt")
            .lines()
            .find(|row| row.split('|').next() == Some(case))
            .expect("the original identity reference includes this case");
        let fields: Vec<_> = row.split('|').collect();
        let [_, wire, typed, wrapped] = fields.as_slice() else {
            panic!("original identity reference must have four fields: {case}");
        };
        let mut bytes = Vec::new();
        program.write_cbor(&mut bytes).unwrap();
        assert_eq!(
            purrdf_hash::hex::encode(&bytes),
            *wire,
            "complete CBOR: {case}"
        );
        assert_eq!(
            purrdf_hash::hex::encode(purrdf_hash::blake3::hash(&bytes).as_bytes()),
            *typed,
            "original typed digest: {case}",
        );
        assert_eq!(
            handle_payload_digest(&PipelineHandle::RelationalCore(Arc::new(program.clone()))),
            *wrapped,
            "actual handle commitment: {case}",
        );
    };
    check_reference("original-none", &first);
    check_reference("split-residue", &second);
    check_reference("empty-source", &source);
    for changed in [second, source] {
        assert_ne!(
            first.content_key().unwrap(),
            changed.content_key().unwrap(),
            "native canonical identity retains residue and source boundaries"
        );
        assert_ne!(
            handle_payload_digest(&PipelineHandle::RelationalCore(Arc::new(first.clone()))),
            handle_payload_digest(&PipelineHandle::RelationalCore(Arc::new(changed))),
        );
    }

    use gmeow_logic_compile::relational_core::{
        NumericOperator, RcAtom, RcNumeric, RcRule, RcTerm,
    };
    use purrdf::{RdfLiteral, RdfTextDirection};

    let literal = |lexical: &str, datatype: Option<&str>, language: Option<&str>, direction| {
        RcTerm::Literal(RdfLiteral {
            lexical_form: lexical.to_owned(),
            datatype: datatype.map(str::to_owned),
            language: language.map(str::to_owned),
            direction,
        })
    };
    let atom = |subject: RcTerm, predicate: &str, object: RcTerm, negated| RcAtom {
        subject,
        predicate: predicate.to_owned(),
        object,
        negated,
    };
    let subject = RcTerm::Iri("urn:rc:subject".into());
    let facts = [
        literal("RDF λ\0𝄞", None, None, None),
        literal(
            "explicit string",
            Some("http://www.w3.org/2001/XMLSchema#string"),
            None,
            None,
        ),
        literal(
            "18446744073709551615",
            Some("http://www.w3.org/2001/XMLSchema#integer"),
            None,
            None,
        ),
        literal("bonjour", None, Some("fr"), None),
        literal("left", None, Some("en"), Some(RdfTextDirection::Ltr)),
        literal("right", None, Some("ar"), Some(RdfTextDirection::Rtl)),
    ]
    .into_iter()
    .map(|object| atom(subject.clone(), "urn:rc:value", object, false))
    .chain([atom(
        RcTerm::Blank("c14n0".into()),
        "urn:rc:denied",
        RcTerm::Iri("urn:rc:object".into()),
        true,
    )])
    .collect();
    let numeric = [
        NumericOperator::Add,
        NumericOperator::Subtract,
        NumericOperator::Multiply,
        NumericOperator::Divide,
        NumericOperator::ExactDivide,
        NumericOperator::Equal,
        NumericOperator::NotEqual,
        NumericOperator::Less,
        NumericOperator::LessOrEqual,
        NumericOperator::Greater,
        NumericOperator::GreaterOrEqual,
    ]
    .into_iter()
    .map(|operator| RcNumeric {
        operator,
        left: RcTerm::Var("?left".into()),
        right: literal(
            "2.50",
            Some("http://www.w3.org/2001/XMLSchema#decimal"),
            None,
            None,
        ),
        result: match operator {
            NumericOperator::Add
            | NumericOperator::Subtract
            | NumericOperator::Multiply
            | NumericOperator::Divide
            | NumericOperator::ExactDivide => Some(RcTerm::Var("?result".into())),
            _ => None,
        },
    })
    .collect();
    let rich = RelationalCoreProgram {
        facts,
        rules: vec![RcRule {
            head: atom(
                RcTerm::Var("?left".into()),
                "urn:rc:head",
                RcTerm::Var("?result".into()),
                false,
            ),
            head_conjuncts: vec![atom(
                RcTerm::Var("?result".into()),
                "urn:rc:witness",
                RcTerm::Var("?witness".into()),
                false,
            )],
            body: vec![
                atom(
                    RcTerm::Var("?left".into()),
                    "urn:rc:input",
                    RcTerm::Blank("c14n0".into()),
                    false,
                ),
                atom(
                    RcTerm::Var("?left".into()),
                    "urn:rc:blocked",
                    RcTerm::Iri("urn:rc:object".into()),
                    true,
                ),
            ],
            numeric,
            distinct_pairs: vec![("?left".into(), "?result".into())],
        }],
        residue: vec![
            RcResidue {
                reason: "first\nresidue".into(),
            },
            RcResidue {
                reason: "second λ".into(),
            },
        ],
        source_iri: Some("urn:rc:source".into()),
    };
    check_reference("rich-source", &rich);
    let mut no_source = rich.clone();
    no_source.source_iri = None;
    let mut empty_source = rich.clone();
    empty_source.source_iri = Some(String::new());
    let mut reordered = rich.clone();
    reordered.rules[0].body.reverse();
    let mut duplicated = rich.clone();
    let repeated = duplicated.rules[0].body[0].clone();
    duplicated.rules[0].body.push(repeated);
    for (case, changed) in [
        ("rich-none", no_source),
        ("rich-empty-source", empty_source),
        ("rich-reordered", reordered),
        ("rich-duplicated", duplicated),
    ] {
        assert_ne!(
            handle_payload_digest(&PipelineHandle::RelationalCore(Arc::new(rich.clone()))),
            handle_payload_digest(&PipelineHandle::RelationalCore(Arc::new(changed.clone()))),
            "typed relational payload retains source, recorded order and multiplicity: {case}",
        );
        check_reference(case, &changed);
    }
}

#[test]
fn cached_bundle_binary_encoding_avoids_json_byte_array_expansion() {
    let payload = vec![0xff; 4096];
    let mut blobs = BTreeMap::new();
    blobs.insert("blob-digest".to_owned(), payload.clone());
    let manifest = CachedBundle {
        version: CACHE_VERSION,
        stage_id: "compact-cache-regression".to_owned(),
        digest: "product-digest".to_owned(),
        dataset_pack: payload.clone(),
        lookaside: CachedLookaside::default(),
        blobs,
        provenance: Vec::new(),
        handles: vec![CachedHandle {
            graph: "http://example.org/graph".to_owned(),
            arm: "logic".to_owned(),
            payload_digest: "payload-digest".to_owned(),
            typed_payload: Some(payload.clone()),
        }],
    };

    let binary = bincode::serialize(&manifest).expect("serialize compact cache manifest");
    let json = serde_json::to_vec(&manifest).expect("serialize comparison manifest");
    assert!(
        binary.len() * 3 < json.len(),
        "byte lanes must stay compact: binary={} JSON={}",
        binary.len(),
        json.len()
    );

    let decoded: CachedBundle =
        bincode::deserialize(&binary).expect("deserialize compact cache manifest");
    assert_eq!(decoded.dataset_pack, manifest.dataset_pack);
    assert_eq!(decoded.blobs, manifest.blobs);
    assert_eq!(decoded.handles[0].graph, manifest.handles[0].graph);
    assert_eq!(decoded.handles[0].arm, manifest.handles[0].arm);
}

#[test]
fn persistent_unit_rejects_unselected_cumulative_lanes() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path()).unwrap();
    let product = StageProduct::from_bundle("stage-rich", Arc::new(rich_bundle()))
        .expect("the stage carrier digests");
    let context = test_context("stage-rich", "bounded-delta");

    let mut missing_graph = full_selection(&product);
    missing_graph.graphs.clear();
    let err = cache
        .put(&context, "stable", "persistent", &missing_graph, &product)
        .expect_err("an unselected graph is cumulative carrier residue");
    assert!(err.is::<crate::error::StageFailed>(), "got {err:?}");

    let mut missing_artifact = full_selection(&product);
    missing_artifact.logical_artifacts.clear();
    let err = cache
        .put(
            &context,
            "stable",
            "persistent",
            &missing_artifact,
            &product,
        )
        .expect_err("an unselected artifact is cumulative carrier residue");
    assert!(err.is::<crate::error::StageFailed>(), "got {err:?}");

    let mut missing_default_graph = full_selection(&product);
    missing_default_graph.default_graph = None;
    let err = cache
        .put(
            &context,
            "stable",
            "persistent",
            &missing_default_graph,
            &product,
        )
        .expect_err("an uncommitted default graph is cumulative carrier residue");
    assert!(err.is::<crate::error::StageFailed>(), "got {err:?}");

    let mut missing_provenance = full_selection(&product);
    missing_provenance.provenance = None;
    let err = cache
        .put(
            &context,
            "stable",
            "persistent",
            &missing_provenance,
            &product,
        )
        .expect_err("uncommitted provenance is cumulative carrier residue");
    assert!(err.is::<crate::error::StageFailed>(), "got {err:?}");

    let mut missing_content_store = full_selection(&product);
    missing_content_store.content_store = None;
    let err = cache
        .put(
            &context,
            "stable",
            "persistent",
            &missing_content_store,
            &product,
        )
        .expect_err("an uncommitted content store is cumulative carrier residue");
    assert!(err.is::<crate::error::StageFailed>(), "got {err:?}");

    assert_eq!(cache.len(), 0, "a rejected unit publishes no receipt");
}

#[test]
fn content_store_commitment_rejects_orphans_missing_bytes_and_length_drift() {
    fn product(lookaside: RdfLookaside, blobs: ContentStore, salt: &str) -> StageProduct {
        let dataset = parse_dataset(b"", "application/n-quads", None).unwrap();
        StageProduct::from_bundle(
            format!("content-store-{salt}"),
            Arc::new(PipelineBundle::new(
                dataset,
                lookaside,
                Arc::new(blobs),
                DatasetProvenance::new(),
            )),
        )
        .expect("the stage carrier digests")
    }

    let mut orphan_store = ContentStore::new();
    orphan_store.insert(b"orphan".to_vec());
    assert!(
        content_store_commitment(&product(RdfLookaside::default(), orphan_store, "orphan",))
            .is_err()
    );

    let missing_digest = ContentDigest::of(b"missing").to_hex();
    let mut missing_lookaside = RdfLookaside::default();
    missing_lookaside.resources.push(
        RdfLookasideResource::new(RdfLookasideKind::Blob)
            .with_name("generated/missing.bin")
            .with_digest(missing_digest),
    );
    assert!(
        content_store_commitment(&product(missing_lookaside, ContentStore::new(), "missing",))
            .is_err()
    );

    let mut length_store = ContentStore::new();
    let length_digest = length_store.insert(b"bytes".to_vec());
    let mut length_lookaside = RdfLookaside::default();
    length_lookaside.blobs.push(RdfBlobRecord {
        digest: length_digest.to_hex(),
        media_type: Some("application/octet-stream".to_string()),
        representation: Some("test:length-drift".to_string()),
        decoded_len: Some(99),
        metadata: BTreeMap::new(),
        origin: None,
    });
    assert!(content_store_commitment(&product(length_lookaside, length_store, "length",)).is_err());
}

#[test]
fn tampered_handle_manifest_hard_fails_on_reload() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path()).unwrap();

    let product = StageProduct::from_bundle("stage-rich", Arc::new(rich_bundle()))
        .expect("the stage carrier digests");
    let context = test_context("stage-rich", "tampered-handle");
    let mut receipt = persist_test_product(&cache, &context, &product);

    // Tamper the persisted handle arm while keeping the packed dataset intact.
    // An unknown arm must HARD-FAIL rather than silently dropping the handle.
    let blobs_dir = cache.store.root().join("blobs");
    let blob_path = std::fs::read_dir(&blobs_dir)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let bytes = std::fs::read(&blob_path).unwrap();
    let mut manifest: CachedBundle = bincode::deserialize(&bytes).unwrap();
    manifest.handles[0].arm = "not-a-pipeline-handle".to_owned();
    // Re-serialize + re-file under the NEW content digest (and re-point the receipt),
    // so the blob still self-verifies and we exercise the handle re-pin path.
    let new_bytes = bincode::serialize(&manifest).unwrap();
    let new_hex = ContentDigest::of(&new_bytes).to_hex();
    std::fs::write(blobs_dir.join(&new_hex), &new_bytes).unwrap();
    let new_bytes_len = u64::try_from(new_bytes.len()).unwrap();
    receipt.product_blob_digest = Some(new_hex.clone());
    receipt.product_blob_bytes = new_bytes_len;
    rewrite_test_receipt(&cache, &stage_key(&context), |common| {
        common.product_blob = BlobRef {
            digest: new_hex,
            bytes: new_bytes_len,
        };
        common.payload = receipt;
    });
    let reopened = PipelineCache::open(dir.path()).unwrap();

    let err = reopened
        .get(&context)
        .expect_err("a stale/dropped handle must hard-fail");
    assert!(
        err.is::<crate::error::Decode>(),
        "tampered handle manifest hard-fails, got {err:?}"
    );
}

#[test]
fn tampered_provenance_quad_key_hard_fails_on_reload() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path()).unwrap();
    let product = StageProduct::from_bundle("stage-rich", Arc::new(rich_bundle()))
        .expect("the stage carrier digests");
    let context = test_context("stage-rich", "tampered-provenance");
    let mut receipt = persist_test_product(&cache, &context, &product);

    let original_blob = cache
        .store
        .root()
        .join("blobs")
        .join(receipt.product_blob_digest.as_ref().unwrap());
    let mut manifest: CachedBundle =
        bincode::deserialize(&std::fs::read(original_blob).unwrap()).unwrap();
    manifest.provenance[0].quad_key = "absent-asserted-quad".to_string();
    let forged = bincode::serialize(&manifest).unwrap();
    let forged_digest = ContentDigest::of(&forged).to_hex();
    std::fs::write(
        cache.store.root().join("blobs").join(&forged_digest),
        &forged,
    )
    .unwrap();
    let forged_bytes = u64::try_from(forged.len()).unwrap();
    receipt.product_blob_digest = Some(forged_digest.clone());
    receipt.product_blob_bytes = forged_bytes;
    rewrite_test_receipt(&cache, &stage_key(&context), |common| {
        common.product_blob = BlobRef {
            digest: forged_digest,
            bytes: forged_bytes,
        };
        common.payload = receipt;
    });

    let error = cache
        .get(&context)
        .expect_err("an unresolvable stable provenance key must hard-fail");
    assert!(error.is::<crate::error::CacheMismatch>(), "{error:?}");
}

#[test]
fn receipt_is_cold_warm_identical_and_structurally_complete() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path()).unwrap();
    let product = StageProduct::from_bundle("stage-rich", Arc::new(rich_bundle()))
        .expect("the stage carrier digests");
    let context = test_context("stage-rich", "receipt-parity");
    let selection = full_selection(&product);
    let cold = persist_test_product(&cache, &context, &product);
    let buffered = bincode::serialize(&CachedBundle::from_product(&product, &selection).unwrap())
        .expect("the legacy encoder renders the same product");
    let blob = cold.product_blob_digest.as_deref().unwrap();
    assert_eq!(
        std::fs::read(cache.store.blob_path(blob)).unwrap(),
        buffered
    );
    let warm = cache.get(&context).unwrap().expect("cache hit");
    assert_eq!(cold, warm.receipt);
    assert_eq!(cold.digest(), warm.receipt.digest());
    assert_eq!(cold.graphs.len(), 1);
    assert_eq!(cold.typed_handles.len(), 1);
    assert_eq!(cold.logical_artifacts.len(), 1);
    PipelineCache::validate_hit_receipt(&context, "stable", "persistent", &selection, &warm)
        .unwrap();

    // A self-consistent envelope that silently drops an output row is still
    // structurally invalid against the live stage declaration/product.
    let mut incomplete = cold;
    incomplete.graphs.clear();
    write_test_receipt(&cache, incomplete);
    let hit = cache.get(&context).unwrap().expect("blob remains readable");
    assert!(
        PipelineCache::validate_hit_receipt(&context, "stable", "persistent", &selection, &hit,)
            .unwrap_err()
            .is::<crate::error::CacheMismatch>()
    );
}

#[test]
fn receipt_and_blob_corruption_matrix_hard_fails() {
    // Truncated receipt.
    let truncated = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(truncated.path()).unwrap();
    let product = StageProduct::new("stage", "digest");
    let context = test_context("stage", "truncated");
    persist_test_product(&cache, &context, &product);
    std::fs::write(cache.receipt_path(&stage_key(&context)), b"{").unwrap();
    assert!(
        cache
            .get(&context)
            .unwrap_err()
            .is::<crate::error::CacheMismatch>()
    );

    // Referenced missing blob.
    let missing = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(missing.path()).unwrap();
    let context = test_context("stage", "missing-blob");
    let receipt = persist_test_product(&cache, &context, &product);
    std::fs::remove_file(
        cache
            .store
            .root()
            .join("blobs")
            .join(receipt.product_blob_digest.unwrap()),
    )
    .unwrap();
    assert!(
        cache
            .get(&context)
            .unwrap_err()
            .is::<crate::error::CacheMismatch>()
    );

    // Receipt copied under a different action key.
    let wrong = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(wrong.path()).unwrap();
    let first = test_context("stage", "first-key");
    persist_test_product(&cache, &first, &product);
    let second = test_context("stage", "second-key");
    std::fs::copy(
        cache.receipt_path(&stage_key(&first)),
        cache.receipt_path(&stage_key(&second)),
    )
    .unwrap();
    assert!(
        cache
            .get(&second)
            .unwrap_err()
            .is::<crate::error::CacheMismatch>()
    );

    // Oversized receipt root: sparse growth proves the bound without allocating
    // the forged size. The reader rejects it before JSON allocation/parsing.
    let oversized_receipt = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(oversized_receipt.path()).unwrap();
    let context = test_context("stage", "oversized-receipt");
    persist_test_product(&cache, &context, &product);
    OpenOptions::new()
        .write(true)
        .open(cache.receipt_path(&stage_key(&context)))
        .unwrap()
        .set_len(MAX_RECEIPT_BYTES + 1)
        .unwrap();
    assert!(
        cache
            .get(&context)
            .unwrap_err()
            .is::<crate::error::CacheMismatch>()
    );

    // Oversized referenced blob: the same sparse-file attack is rejected before
    // hydration, even though the immutable receipt still names a small product.
    let oversized_blob = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(oversized_blob.path()).unwrap();
    let context = test_context("stage", "oversized-blob");
    let receipt = persist_test_product(&cache, &context, &product);
    let blob = cache
        .store
        .root()
        .join("blobs")
        .join(receipt.product_blob_digest.unwrap());
    OpenOptions::new()
        .write(true)
        .open(blob)
        .unwrap()
        .set_len(MAX_ENTRY_BYTES + 1)
        .unwrap();
    assert!(
        cache
            .get(&context)
            .unwrap_err()
            .is::<crate::error::CacheMismatch>()
    );
}

#[test]
fn concurrent_publication_is_atomic_and_nondeterminism_fails() {
    use std::sync::Barrier;

    fn race(
        root: PathBuf,
        context: StageKeyContext,
        product: StageProduct,
        barrier: Arc<Barrier>,
    ) -> Result<StageReceipt, gmeow_errors::Diag> {
        let cache = PipelineCache::open(root).unwrap();
        barrier.wait();
        cache.put(
            &context,
            "stable",
            "persistent",
            &ReceiptOutputSelection::default(),
            &product,
        )
    }

    let dir = tempfile::tempdir().unwrap();
    let context = test_context("stage", "same-key");
    let barrier = Arc::new(Barrier::new(2));
    let left = {
        let root = dir.path().to_path_buf();
        let context = context.clone();
        let barrier = Arc::clone(&barrier);
        std::thread::spawn(move || race(root, context, StageProduct::new("stage", "left"), barrier))
    };
    let right = {
        let root = dir.path().to_path_buf();
        let context = context.clone();
        let barrier = Arc::clone(&barrier);
        std::thread::spawn(move || {
            race(root, context, StageProduct::new("stage", "right"), barrier)
        })
    };
    let outcomes = [left.join().unwrap(), right.join().unwrap()];
    assert_eq!(outcomes.iter().filter(|result| result.is_ok()).count(), 1);
    assert_eq!(
        outcomes
            .iter()
            .filter(|result| {
                result
                    .as_ref()
                    .is_err_and(|error| error.is::<crate::error::CacheMismatch>())
            })
            .count(),
        1,
        "same action key with different output is nondeterminism"
    );
    assert_eq!(PipelineCache::open(dir.path()).unwrap().len(), 1);

    // Different keys can concurrently publish identical bytes under one blob address.
    let dir = tempfile::tempdir().unwrap();
    let barrier = Arc::new(Barrier::new(2));
    let handles: Vec<_> = ["left", "right"]
        .into_iter()
        .map(|salt| {
            let root = dir.path().to_path_buf();
            let context = test_context("stage", salt);
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                race(root, context, StageProduct::new("stage", "shared"), barrier)
            })
        })
        .collect();
    let receipts: Vec<_> = handles
        .into_iter()
        .map(|handle| handle.join().unwrap().unwrap())
        .collect();
    assert_eq!(
        receipts[0].product_blob_digest,
        receipts[1].product_blob_digest
    );
    let cache = PipelineCache::open(dir.path()).unwrap();
    assert_eq!(cache.len(), 2);
    assert_eq!(
        std::fs::read_dir(cache.store.root().join("blobs"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn fixture_coordinator_elects_exactly_one_thread_builder() {
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let root = tempfile::tempdir().unwrap();
    let context = test_context("fixture-stage", "one-builder");
    let starts = Arc::new(Barrier::new(2));
    let builds = Arc::new(AtomicUsize::new(0));
    let mut workers = Vec::new();
    for _ in 0..2 {
        let root = root.path().to_path_buf();
        let context = context.clone();
        let starts = Arc::clone(&starts);
        let builds = Arc::clone(&builds);
        workers.push(std::thread::spawn(move || {
            let coordinator = FixtureCoordinator::open(&root).unwrap();
            starts.wait();
            coordinator
                .get_or_build(
                    &context,
                    "stable",
                    "persistent",
                    |_| Ok(ReceiptOutputSelection::default()),
                    || {
                        builds.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(25));
                        Ok(StageProduct::new("fixture-stage", "fixture-digest"))
                    },
                )
                .unwrap()
        }));
    }
    let outcomes: Vec<FixtureOutcome> = workers
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .collect();
    assert_eq!(builds.load(Ordering::SeqCst), 1);
    assert_eq!(outcomes.iter().filter(|outcome| outcome.built).count(), 1);
    assert_eq!(outcomes[0].receipt, outcomes[1].receipt);
    assert_eq!(outcomes[0].product.digest, outcomes[1].product.digest);
}

#[test]
fn fixture_coordinator_preserves_the_producer_diagnostic_kind() {
    let root = tempfile::tempdir().unwrap();
    let context = test_context("fixture-failure", "typed-error");
    let coordinator = FixtureCoordinator::open(root.path()).unwrap();
    let error = coordinator
        .get_or_build(
            &context,
            "stable",
            "persistent",
            |_| Ok(ReceiptOutputSelection::default()),
            || {
                Err(gmeow_errors::Diag::of_kind(crate::error::StageFailed {
                    cause: None,
                    stage: "fixture-failure".to_string(),
                    message: "intentional producer refusal".to_string(),
                }))
            },
        )
        .expect_err("a producer refusal must escape the cache coordinator");
    assert!(error.is::<crate::error::StageFailed>(), "{error}");
    assert!(!error.is::<crate::error::CacheMismatch>(), "{error}");
}

const FIXTURE_PROCESS_ROOT: &str = "GMEOW_FIXTURE_PROCESS_TEST_ROOT";

#[test]
fn fixture_coordinator_process_worker() {
    let Ok(root) = std::env::var(FIXTURE_PROCESS_ROOT) else {
        return;
    };
    let root = PathBuf::from(root);
    let context = test_context("fixture-process-stage", "one-process-builder");
    let coordinator = FixtureCoordinator::open(&root).unwrap();
    let outcome = coordinator
        .get_or_build(
            &context,
            "stable",
            "persistent",
            |_| Ok(ReceiptOutputSelection::default()),
            || {
                let mut marker = OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(root.join("builder.marker"))?;
                writeln!(marker, "{}", std::process::id())?;
                marker.sync_all()?;
                std::thread::sleep(std::time::Duration::from_millis(150));
                Ok(StageProduct::new(
                    "fixture-process-stage",
                    "fixture-process-digest",
                ))
            },
        )
        .unwrap();
    println!("fixture-process-built={}", outcome.built);
}

#[test]
fn fixture_coordinator_elects_exactly_one_builder_across_processes() {
    use std::process::{Command, Stdio};

    let root = tempfile::tempdir().unwrap();
    let executable = std::env::current_exe().unwrap();
    let spawn = || {
        Command::new(&executable)
            .arg("--exact")
            .arg("cache::tests::fixture_coordinator_process_worker")
            .arg("--nocapture")
            .arg("--test-threads=1")
            .env(FIXTURE_PROCESS_ROOT, root.path())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let left = spawn();
    let right = spawn();
    let outputs = [
        left.wait_with_output().unwrap(),
        right.wait_with_output().unwrap(),
    ];
    for output in &outputs {
        assert!(
            output.status.success(),
            "fixture worker failed: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
    }
    let stdout = outputs
        .iter()
        .map(|output| String::from_utf8_lossy(&output.stdout))
        .collect::<Vec<_>>();
    assert_eq!(
        stdout
            .iter()
            .filter(|text| text.contains("fixture-process-built=true"))
            .count(),
        1,
        "exactly one OS process must execute the fixture producer: {stdout:?}",
    );
    assert_eq!(
        stdout
            .iter()
            .filter(|text| text.contains("fixture-process-built=false"))
            .count(),
        1,
        "the losing OS process must hydrate the elected product: {stdout:?}",
    );
    assert!(root.path().join("builder.marker").is_file());
}

#[test]
fn bounded_store_evicts_only_unreachable_entries_and_ignores_crash_temps() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path())
        .unwrap()
        .with_limits(1, 1024 * 1024);
    let first = test_context("stage", "first");
    let second = test_context("stage", "second");
    persist_test_product(&cache, &first, &StageProduct::new("stage", "first"));
    std::fs::write(
        cache
            .store
            .root()
            .join("receipts")
            .join(".pipeline-cache-crash.tmp"),
        b"partial",
    )
    .unwrap();
    persist_test_product(&cache, &second, &StageProduct::new("stage", "second"));
    assert_eq!(cache.len(), 1);
    assert!(cache.get(&first).unwrap().is_none());
    assert!(cache.get(&second).unwrap().is_some());
    assert!(
        !cache
            .store
            .root()
            .join("receipts")
            .join(".pipeline-cache-crash.tmp")
            .exists()
    );
    assert_eq!(
        std::fs::read_dir(cache.store.root().join("blobs"))
            .unwrap()
            .count(),
        1
    );

    let tiny = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(tiny.path()).unwrap().with_limits(1, 1);
    assert!(
        cache
            .put(
                &test_context("stage", "too-large"),
                "stable",
                "persistent",
                &ReceiptOutputSelection::default(),
                &StageProduct::new("stage", "digest"),
            )
            .unwrap_err()
            .is::<crate::error::StageFailed>()
    );
    assert!(cache.is_empty());
}

/// A `ReasoningResult` whose `graph/reasoning` projection backs a cache handle, so
/// the cache's re-derivation (`parse_reasoning_graph`) reconstructs a faithful
/// verdict-and-provenance result (C7).
fn sample_reasoning_result(
    payload: gmeow_logic::result::ResultPayload,
) -> gmeow_logic::result::ReasoningResult {
    use gmeow_logic::result::{
        CompletenessStatus, EvaluationStatus, InformationState, InputStatus, PreservationClaim,
        ReasoningResult, ResultProvenance,
    };
    // projection_class mirrors the result's `preservation` axis in every real
    // construction; the parser reconstructs it from that axis, so the fixture sets
    // them equal (an inconsistent fixture would test a state no real result holds).
    let mut prov = ResultProvenance::native("contract:cache-test", "http://example.org/world/w");
    prov.projection_class = PreservationClaim::exact();
    // A complete counterfactual or probabilistic result names its evaluator's fragment.
    prov.certified_fragment = match &payload {
        gmeow_logic::result::ResultPayload::Bindings(_) => {
            Some(gmeow_logic::counterfactual::FRAGMENT.to_owned())
        }
        gmeow_logic::result::ResultPayload::Marginals(_) => {
            Some(gmeow_logic::probabilistic::FRAGMENT.to_owned())
        }
        _ => None,
    };
    ReasoningResult::new(
        InputStatus::Valid,
        EvaluationStatus::Completed,
        CompletenessStatus::CompleteForFragment,
        PreservationClaim::exact(),
        InformationState::Supported,
        prov,
        payload,
    )
}

/// A bundle whose dataset carries a `graph/reasoning` named graph (the projection
/// of [`sample_reasoning_result`]) with a typed Reasoning handle pinned to it.
fn reasoning_bundle() -> PipelineBundle<PipelineHandle> {
    let result = sample_reasoning_result(gmeow_logic::result::ResultPayload::Empty);
    let (parsed, _receipt) = gmeow_logic::result_rdf::project_reasoning_dataset(&result).unwrap();
    reasoning_bundle_with_result(result, &parsed)
}

fn reasoning_bundle_with_result(
    result: gmeow_logic::result::ReasoningResult,
    parsed: &purrdf::RdfDataset,
) -> PipelineBundle<PipelineHandle> {
    let graph_iri = gmeow_logic::result_rdf::GRAPH_REASONING;
    let mut b = RdfDatasetBuilder::new();
    let term = RdfTerm::Iri(graph_iri.to_owned());
    for quad in parsed.owned_quads() {
        let mut routed = quad.clone();
        routed.graph_name = Some(term.clone());
        b.push_owned_quad(&routed).unwrap();
    }
    let dataset = b.freeze().expect("freeze");
    let mut bundle = PipelineBundle::new(
        dataset,
        RdfLookaside::default(),
        Arc::new(ContentStore::new()),
        DatasetProvenance::new(),
    );
    let pinned = bundle
        .graph_digest(
            graph_iri,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .unwrap();
    bundle
        .pin_handle(
            graph_iri,
            PipelineHandle::Reasoning(Arc::new(result)),
            pinned,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .expect("pin Reasoning handle");
    bundle
}

#[test]
fn cached_reasoning_preserves_full_answers_and_schema() {
    use gmeow_logic::probabilistic::ProbBinding;
    use gmeow_logic::reason::el::InferredAxiom;
    use gmeow_logic::result::ResultPayload;
    use gmeow_logic::result_shape::{ColumnKind, ResultColumn, ResultShape, RowCardinality};

    let asserted = InferredAxiom {
        subject: "https://example.org/a".into(),
        predicate: "http://www.w3.org/2000/01/rdf-schema#subClassOf".into(),
        object: purrdf::TermValue::iri("https://example.org/b"),
        world: "http://example.org/world/w".into(),
        is_edb: true,
        rule_name: None,
        premises: Vec::new(),
        modal_evaluation: None,
    };
    let mut derived = asserted.clone();
    derived.object = purrdf::TermValue::iri("https://example.org/c");
    derived.is_edb = false;
    derived.rule_name = Some("rule:subclass-transitive".into());
    derived.premises.push((
        asserted.subject.clone(),
        asserted.predicate.clone(),
        gmeow_logic::provenance::term_display(&asserted.object),
    ));
    let bindings = BTreeMap::from([("x".into(), "https://example.org/a".into())]);
    let payloads = [
        ResultPayload::Bindings(vec![bindings.clone()]),
        ResultPayload::Marginals(vec![ProbBinding {
            vars: bindings,
            probability: gmeow_math::Probability::try_from(
                gmeow_math::ExactRational::parse_decimal("7e-80").expect("exact decimal"),
            )
            .expect("valid probability"),
        }]),
        ResultPayload::Inferred(vec![asserted, derived]),
    ];
    for (i, payload) in payloads.into_iter().enumerate() {
        let dir = tempfile::tempdir().unwrap();
        let cache = PipelineCache::open(dir.path()).unwrap();
        let mut result = sample_reasoning_result(payload);
        result.row_schema = Some(ResultShape::new(
            vec![ResultColumn::required("x", ColumnKind::Iri)],
            RowCardinality::Contains,
        ));
        let (graph, _receipt) =
            gmeow_logic::result_rdf::project_reasoning_dataset(&result).unwrap();
        let product = StageProduct::from_bundle(
            "stage-reason",
            Arc::new(reasoning_bundle_with_result(result.clone(), &graph)),
        )
        .expect("the stage carrier digests");
        let context = test_context("stage-reason", &format!("full-reasoning-{i}"));
        persist_test_product(&cache, &context, &product);
        let restored = cache.get(&context).unwrap().unwrap();
        let entry = restored
            .product
            .bundle()
            .handle(gmeow_logic::result_rdf::GRAPH_REASONING)
            .unwrap();
        let PipelineHandle::Reasoning(actual) = &entry.payload else {
            panic!("reasoning arm retained")
        };
        assert_eq!(
            actual.as_ref(),
            &result,
            "every native field survives persistence"
        );
        assert_eq!(restored.product.digest, product.digest);
    }
}

#[test]
fn cached_reasoning_refuses_malformed_governed_summary() {
    let result = sample_reasoning_result(gmeow_logic::result::ResultPayload::Empty);
    let (graph, _receipt) = gmeow_logic::result_rdf::project_reasoning_dataset(&result).unwrap();
    let string = |value: &str| {
        RdfTerm::Literal(purrdf::RdfLiteral::typed(
            value,
            "http://www.w3.org/2001/XMLSchema#string",
        ))
    };
    let number = RdfTerm::Literal(purrdf::RdfLiteral::typed(
        "99",
        "http://www.w3.org/2001/XMLSchema#integer",
    ));
    let cases = [
        ("resultPayloadKind", None, false),
        ("resultPayloadKind", Some(string("unknown")), false),
        ("resultPayloadKind", Some(string("bindings")), true),
        ("resultPayloadCount", None, false),
        ("resultPayloadCount", Some(number.clone()), false),
        ("resultPayloadCount", Some(number), true),
        (
            "resultInput",
            Some(RdfTerm::Iri("https://example.org/unknown-axis".into())),
            false,
        ),
        ("resultContractHash", Some(string("forged-contract")), false),
    ];
    for (local, replacement, keep_original) in cases {
        let predicate = format!("https://blackcatinformatics.ca/logic/{local}");
        let mut builder = RdfDatasetBuilder::new();
        let mut changed = false;
        for mut quad in graph.owned_quads() {
            if quad.predicate == predicate {
                changed = true;
                if keep_original {
                    builder.push_owned_quad(&quad).unwrap();
                }
                let Some(value) = &replacement else { continue };
                quad.object = value.clone();
            }
            builder.push_owned_quad(&quad).unwrap();
        }
        assert!(changed, "the mutation must reach its declared field");
        let altered = builder.freeze().unwrap();
        let product = StageProduct::from_bundle(
            "stage-reason",
            Arc::new(reasoning_bundle_with_result(result.clone(), &altered)),
        )
        .expect("the stage carrier digests");
        let dir = tempfile::tempdir().unwrap();
        let cache = PipelineCache::open(dir.path()).unwrap();
        let error = cache
            .put(
                &test_context("stage-reason", "malformed-summary"),
                "stable",
                "persistent",
                &full_selection(&product),
                &product,
            )
            .expect_err("a graph pin cannot authorize a malformed governed summary");
        assert!(error.message().contains("projection binding"), "{error}");
    }
}

/// Cache hydration retains honest no-native results and complete native products;
/// a native product cannot hydrate after its required binary receipt is removed.
#[test]
fn cached_reasoning_handle_re_derives_the_result() {
    use std::sync::Arc;
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path()).unwrap();

    let original = reasoning_bundle();
    let product = StageProduct::from_bundle("stage-reason", Arc::new(original.clone()))
        .expect("the stage carrier digests");
    let context = test_context("stage-reason", "reasoning-round-trip");
    let cold = persist_test_product(&cache, &context, &product);
    assert!(
        cold.provenance.is_none(),
        "fixture has no RDF provenance rows"
    );

    let got = cache.get(&context).unwrap().expect("cache hit");
    let recon = got.product.bundle();
    assert_eq!(got.receipt, cold, "warm receipt preserved");
    assert!(recon.provenance().public_projection().is_empty());

    let graph_iri = gmeow_logic::result_rdf::GRAPH_REASONING;
    let entry = recon
        .handle(graph_iri)
        .expect("Reasoning handle re-attached");
    let PipelineHandle::Reasoning(result) = &entry.payload else {
        panic!("the restored handle arm is Reasoning");
    };
    // The verdict-and-provenance result round-trips faithfully (axes + provenance).
    assert_eq!(
        result.as_ref(),
        &sample_reasoning_result(gmeow_logic::result::ResultPayload::Empty),
        "the cache preserved the complete native Reasoning result"
    );
    // The pin matches the reconstituted backing graph.
    assert_eq!(
        entry.content_digest,
        recon
            .graph_digest(
                graph_iri,
                &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None)
            )
            .unwrap()
    );
    // The bundle content fold round-trips.
    assert_eq!(
        recon
            .digest(&mut purrdf::CanonicalizationControl::new(
                purrdf::CANON_CORPUS_POLICY,
                None
            ))
            .expect("the restored carrier digests"),
        original
            .digest(&mut purrdf::CanonicalizationControl::new(
                purrdf::CANON_CORPUS_POLICY,
                None
            ))
            .expect("the original carrier digests"),
        "bundle digest preserved"
    );

    // gmeow-test-input: synthetic-only
    let native = crate::stages::reason::reason_product(
        br#"
<urn:cache:a> <http://www.w3.org/2000/01/rdf-schema#subClassOf> <urn:cache:b> <urn:cache:world> .
<urn:cache:b> <http://www.w3.org/2000/01/rdf-schema#subClassOf> <urn:cache:c> <urn:cache:world> .
"#,
    )
    .expect("the tiny caller-owned theory produces the real native reasoning product");
    let native_entry = native
        .bundle()
        .handle(graph_iri)
        .expect("original native handle");
    let PipelineHandle::Reasoning(expected) = &native_entry.payload else {
        panic!("the production reason stage owns its typed reasoning result");
    };
    let _native_execution = expected
        .native_execution()
        .expect("the actual tiny reason product carries original native execution evidence");
    let receipt_path = crate::stages::reason::NATIVE_RECEIPT_PATH;
    let receipt_bytes = native
        .artifact(receipt_path)
        .expect("the native receipt is a required product artifact");
    let context = test_context("stage-reason", "native-binary-receipt-round-trip");
    persist_test_product(&cache, &context, &native);
    let restored = cache
        .get(&context)
        .unwrap()
        .expect("native product cache hit");
    let restored_entry = restored
        .product
        .bundle()
        .handle(graph_iri)
        .expect("hydrated native handle");
    let PipelineHandle::Reasoning(actual) = &restored_entry.payload else {
        panic!("native hydration retains the reasoning handle arm");
    };
    assert_eq!(
        actual.as_ref(),
        expected.as_ref(),
        "the complete original rich native result survives hydration"
    );
    assert_eq!(
        restored.product.artifact(receipt_path),
        Some(receipt_bytes),
        "the exact original receipt bytes survive hydration"
    );
    assert!(
        gmeow_logic::result_rdf::ResultProjection::reasoning(actual).is_err(),
        "a cache hit restores exact receipt reuse, not original receipt mint authority"
    );

    // gmeow-test-input: synthetic-only
    let other = crate::stages::reason::reason_product(
        b"<urn:cache:other> <urn:cache:predicate> <urn:cache:value> <urn:cache:world> .\n",
    )
    .expect("a distinct tiny caller-owned theory produces an independently valid receipt");
    let other_bytes = other
        .artifact(receipt_path)
        .expect("the other real native receipt");
    let other_address = gmeow_logic::result_rdf::NativeReceiptAddress::of_bytes(other_bytes);
    let other_receipt =
        gmeow_logic::result_rdf::NativeReceiptRef::admit(&other_address, other_bytes)
            .expect("the independently published receipt has its correct address");
    let Err(error) = gmeow_logic::result_rdf::ResultProjection::reasoning_with_receipt(
        expected,
        Some(other_receipt),
    ) else {
        panic!("another valid execution receipt cannot authorize this original rich result");
    };
    assert!(
        error
            .message()
            .contains("differs from the complete execution or assessment"),
        "{error}"
    );

    let mut missing = CachedBundle::from_product(&native, &full_selection(&native)).unwrap();
    missing
        .blobs
        .remove(&ContentDigest::of(receipt_bytes).to_hex())
        .expect("remove the exact producer-selected native receipt payload");
    let error = missing
        .into_product()
        .expect_err("native hydration requires its published receipt artifact");
    assert!(
        error
            .message()
            .contains("required binary receipt publication"),
        "{error}"
    );
}

/// A bundle whose dataset carries a `graph/relational-core` named graph (the
/// projection of a lowered Horn program) with a typed RelationalCore handle pinned
/// to it (C8).
fn relational_core_bundle() -> (
    PipelineBundle<PipelineHandle>,
    gmeow_logic_compile::relational_core::RelationalCoreProgram,
) {
    use gmeow_logic_compile::ir::{ContextualScope, LogicAxiom, LogicProgram, LogicRule};
    use gmeow_logic_compile::relational_core::{lower_program, project_relational_core};
    use std::sync::Arc;
    let sc = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
    let ax = |s: &str, o: &str| {
        LogicAxiom::new(
            s,
            sc,
            gmeow_logic_compile::ir::AtomicTerm::resource(o),
            false,
            ContextualScope::default(),
        )
        .expect("axiom")
    };
    let rule = LogicRule::new(
        ax("?x", "?z"),
        vec![ax("?x", "?y"), ax("?y", "?z")],
        vec![],
        ContextualScope::default(),
    );
    let program = LogicProgram::new(
        vec![ax(
            "https://blackcatinformatics.ca/gmeow/Cat",
            "https://blackcatinformatics.ca/gmeow/Animal",
        )],
        vec![rule],
        vec![],
        None,
    );
    let lowered = lower_program(&program);
    let projection = project_relational_core(&lowered).unwrap();
    let parsed = parse_dataset(projection.as_bytes(), "application/n-triples", None)
        .expect("parse projection");
    let graph_iri = crate::stages::compile_logic::GRAPH_RELATIONAL_CORE;
    let mut b = RdfDatasetBuilder::new();
    let term = RdfTerm::Iri(graph_iri.to_owned());
    for quad in parsed.owned_quads() {
        let mut routed = quad.clone();
        routed.graph_name = Some(term.clone());
        b.push_owned_quad(&routed).unwrap();
    }
    let dataset = b.freeze().expect("freeze");
    let mut bundle = PipelineBundle::new(
        dataset,
        RdfLookaside::default(),
        Arc::new(ContentStore::new()),
        DatasetProvenance::new(),
    );
    let pinned = bundle
        .graph_digest(
            graph_iri,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .unwrap();
    bundle
        .pin_handle(
            graph_iri,
            PipelineHandle::RelationalCore(Arc::new(lowered.clone())),
            pinned,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .expect("pin RelationalCore handle");
    (bundle, lowered)
}

#[test]
fn cached_relational_core_refuses_changed_body_order_even_when_semantically_equal() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path()).unwrap();
    let (mut bundle, mut program) = relational_core_bundle();
    let semantic_key = program.content_key().unwrap();
    program.rules[0].body.reverse();
    assert_eq!(program.content_key().unwrap(), semantic_key);
    let graph_iri = crate::stages::compile_logic::GRAPH_RELATIONAL_CORE;
    let digest = bundle
        .graph_digest(
            graph_iri,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .unwrap();
    bundle
        .pin_handle(
            graph_iri,
            PipelineHandle::RelationalCore(Arc::new(program)),
            digest,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .unwrap();
    let product = StageProduct::from_bundle("stage-compile-logic", Arc::new(bundle))
        .expect("the stage carrier digests");
    let context = test_context("stage-compile-logic", "changed-relational-body-order");
    let error = cache
        .put(
            &context,
            "stable",
            "persistent",
            &full_selection(&product),
            &product,
        )
        .expect_err("cache binding must preserve recorded execution order");
    assert!(error.is::<crate::error::Decode>(), "{error}");
    assert!(cache.get(&context).unwrap().is_none());
}

#[test]
fn cached_relational_core_handle_re_derives_the_dialect() {
    use std::sync::Arc;
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path()).unwrap();

    let (original, lowered) = relational_core_bundle();
    let product = StageProduct::from_bundle("stage-compile-logic", Arc::new(original.clone()))
        .expect("the stage carrier digests");
    let context = test_context("stage-compile-logic", "relational-round-trip");
    persist_test_product(&cache, &context, &product);

    let got = cache.get(&context).unwrap().expect("cache hit");
    let recon = got.product.bundle();

    let graph_iri = crate::stages::compile_logic::GRAPH_RELATIONAL_CORE;
    let entry = recon
        .handle(graph_iri)
        .expect("RelationalCore handle re-attached");
    let PipelineHandle::RelationalCore(program) = &entry.payload else {
        panic!("the restored handle arm is RelationalCore");
    };
    // The typed dialect round-trips faithfully (content-key-equal).
    assert_eq!(
        program.content_key().unwrap(),
        lowered.content_key().unwrap(),
        "the cache preserved the complete native RelationalCore program"
    );
    // The pin matches the reconstituted backing graph.
    assert_eq!(
        entry.content_digest,
        recon
            .graph_digest(
                graph_iri,
                &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None)
            )
            .unwrap()
    );
    // The bundle content fold round-trips.
    assert_eq!(
        recon
            .digest(&mut purrdf::CanonicalizationControl::new(
                purrdf::CANON_CORPUS_POLICY,
                None
            ))
            .expect("the restored carrier digests"),
        original
            .digest(&mut purrdf::CanonicalizationControl::new(
                purrdf::CANON_CORPUS_POLICY,
                None
            ))
            .expect("the original carrier digests"),
        "bundle digest preserved"
    );
}

/// A bundle whose dataset carries a `graph/correspondence` named graph (the §14
/// affine-triangle worked example) with a typed Correspondence handle pinned to it
/// (C10).
fn correspondence_bundle() -> (
    PipelineBundle<PipelineHandle>,
    gmeow_logic_compile::projections::correspondence::CorrespondenceProgram,
) {
    use gmeow_logic_compile::projections::correspondence::project_correspondence;
    use std::sync::Arc;
    let mut program = crate::stages::compile_logic::synthetic_affine_program();
    program.correspondences[0] = program.correspondences[0]
        .clone()
        .with_lens("https://example.org/lens")
        .expect("an absolute named lens");
    let projection = project_correspondence(&program).unwrap();
    let parsed = parse_dataset(projection.as_bytes(), "application/n-triples", None)
        .expect("parse projection");
    let graph_iri = crate::stages::compile_logic::GRAPH_CORRESPONDENCE;
    let mut b = RdfDatasetBuilder::new();
    let term = RdfTerm::Iri(graph_iri.to_owned());
    for quad in parsed.owned_quads() {
        let mut routed = quad.clone();
        routed.graph_name = Some(term.clone());
        b.push_owned_quad(&routed).unwrap();
    }
    let dataset = b.freeze().expect("freeze");
    let mut bundle = PipelineBundle::new(
        dataset,
        RdfLookaside::default(),
        Arc::new(ContentStore::new()),
        DatasetProvenance::new(),
    );
    let pinned = bundle
        .graph_digest(
            graph_iri,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .unwrap();
    bundle
        .pin_handle(
            graph_iri,
            PipelineHandle::Correspondence(Arc::new(program.clone())),
            pinned,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .expect("pin Correspondence handle");
    (bundle, program)
}

#[test]
fn cached_correspondence_publications_refuse_a_changed_standpoint() {
    for grounding in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let cache = PipelineCache::open(dir.path()).unwrap();
        let (mut bundle, mut program) = correspondence_bundle();
        let graph_iri = crate::stages::compile_logic::GRAPH_CORRESPONDENCE;
        let backing_digest = bundle
            .graph_digest(
                graph_iri,
                &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
            )
            .unwrap();
        program.correspondences[0].according_to = Some("https://example.org/other-observer".into());
        let handle = if grounding {
            let ontology = parse_dataset(b"", "text/turtle", None).unwrap();
            let catalog = GroundingCatalog::from_program(
                program,
                &gmeow_logic_compile::ingest::DslView::new(&ontology),
                &[],
            )
            .unwrap();
            PipelineHandle::GroundingCatalog(Arc::new(catalog))
        } else {
            PipelineHandle::Correspondence(Arc::new(program))
        };
        bundle
            .pin_handle(
                graph_iri,
                handle,
                backing_digest,
                &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
            )
            .expect("graph bytes still match; the cache must also admit the semantic payload");
        let product = StageProduct::from_bundle("stage-compile-logic", Arc::new(bundle))
            .expect("the stage carrier digests");
        let context = test_context("stage-compile-logic", "changed-correspondence-standpoint");
        let error = cache
            .put(
                &context,
                "stable",
                "persistent",
                &full_selection(&product),
                &product,
            )
            .expect_err("a different standpoint must be refused before cache publication");
        assert!(error.is::<crate::error::Decode>(), "{error}");
        assert!(
            cache.get(&context).unwrap().is_none(),
            "no invalid action receipt may be published"
        );
    }
}

/// Complete correspondence payloads and their governed graph pins survive
/// native cache hydration without repeating the projection reader.
#[test]
fn cached_correspondence_handle_re_derives_the_program() {
    use std::sync::Arc;
    let dir = tempfile::tempdir().unwrap();
    let cache = PipelineCache::open(dir.path()).unwrap();

    let (original, program) = correspondence_bundle();
    let product = StageProduct::from_bundle("stage-compile-logic", Arc::new(original.clone()))
        .expect("the stage carrier digests");
    let context = test_context("stage-compile-logic", "correspondence-round-trip");
    persist_test_product(&cache, &context, &product);

    let got = cache.get(&context).unwrap().expect("cache hit");
    let recon = got.product.bundle();

    let graph_iri = crate::stages::compile_logic::GRAPH_CORRESPONDENCE;
    let entry = recon
        .handle(graph_iri)
        .expect("Correspondence handle re-attached");
    let PipelineHandle::Correspondence(re_derived) = &entry.payload else {
        panic!("the restored handle arm is Correspondence");
    };
    assert_eq!(
        re_derived.content_key(),
        program.content_key(),
        "the cache preserved the complete native Correspondence program"
    );
    assert_eq!(
        entry.content_digest,
        recon
            .graph_digest(
                graph_iri,
                &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None)
            )
            .unwrap()
    );
    assert_eq!(
        recon
            .digest(&mut purrdf::CanonicalizationControl::new(
                purrdf::CANON_CORPUS_POLICY,
                None
            ))
            .expect("the restored carrier digests"),
        original
            .digest(&mut purrdf::CanonicalizationControl::new(
                purrdf::CANON_CORPUS_POLICY,
                None
            ))
            .expect("the original carrier digests"),
        "bundle digest preserved"
    );
}

/// A receipt without recorded reads serializes without a `reads` member, so a receipt written
/// before reads were recorded keeps its bytes and its digest; a receipt with reads carries
/// them through both the JSON codec and serde unchanged.
#[test]
fn recorded_reads_are_omitted_when_absent_and_survive_the_codec_when_present() {
    use purrdf_lex::json::record::{FromJson, ToJson};

    let context = test_context("stage-reads", "codec");
    let mut receipt = StageReceipt {
        schema_version: context.schema_version,
        action_key: stage_key(&context),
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
        reads: None,
    };
    let without = receipt.digest();
    assert!(
        !serde_json::to_string(&receipt)
            .unwrap()
            .contains("\"reads\":")
    );
    let value = receipt.to_json();
    assert!(value.as_object().unwrap().get("reads").is_none());
    assert_eq!(StageReceipt::from_json(&value).unwrap(), receipt);

    receipt.reads = Some(ReceiptReads {
        edges: vec![ReceiptEdgeReads {
            producer: "stage-a".into(),
            lanes: vec!["dataset".into()],
        }],
        holds_exit: true,
    });
    assert_ne!(
        receipt.digest(),
        without,
        "recorded reads are part of the receipt"
    );
    let value = receipt.to_json();
    assert_eq!(StageReceipt::from_json(&value).unwrap(), receipt);
    let serde_round: StageReceipt =
        serde_json::from_str(&serde_json::to_string(&receipt).unwrap()).unwrap();
    assert_eq!(serde_round, receipt);
}
