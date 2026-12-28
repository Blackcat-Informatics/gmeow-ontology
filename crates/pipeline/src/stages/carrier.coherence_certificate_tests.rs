// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
use crate::bundle::{PipelineHandle, bundle_from_artifacts_over};
use gmeow_logic::result_rdf::{GRAPH_REASONING, project_reasoning_dataset};
use purrdf::RdfTerm;
use std::sync::Arc;

/// Wrap a reasoned result as a `stage-reason` product carrying the typed Reasoning
/// handle pinned to `graph/reasoning` — the SAME shape `stage-reason` emits, which
/// `fold_coherence_certificate` reuses instead of reasoning a second time.
fn reason_product(result: &gmeow_logic::result::ReasoningResult) -> StageProduct {
    let (reasoning, native_receipt) =
        project_reasoning_dataset(result).expect("project the native result");
    let dataset = rooted_in_graph(&reasoning, GRAPH_REASONING)
        .expect("route the complete reasoning projection");
    let artifacts = native_receipt
        .map(|receipt| {
            (
                crate::stages::reason::NATIVE_RECEIPT_PATH.to_owned(),
                receipt
                    .into_owned_bytes()
                    .expect("initial publication owns its bytes"),
            )
        })
        .into_iter()
        .collect();
    let mut bundle = bundle_from_artifacts_over(dataset, artifacts, DatasetProvenance::new());
    let pinned = bundle
        .graph_digest(
            GRAPH_REASONING,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .expect("digest the reasoning graph");
    bundle
        .pin_handle(
            GRAPH_REASONING,
            PipelineHandle::Reasoning(Arc::new(result.clone())),
            pinned,
            &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
        )
        .expect("pin the typed reasoning handle");
    StageProduct::from_bundle("stage-reason", Arc::new(bundle)).expect("the stage carrier digests")
}

/// `fold_coherence_certificate` folds a `graph/attestations` coherence artifact over the
/// composed carrier, REUSING `stage-reason`'s single reasoning pass (never re-reasoning).
/// The streamed bundle hash equals the digest of the complete flat canonical document of
/// the pre-certificate composition, including independently scoped blank nodes with the
/// same spelling and native RDF 1.2 statement metadata, and reserved canonical vocabulary
/// is still refused.
#[test]
fn fold_attaches_a_coherence_artifact_to_graph_attestations() {
    // A tiny consistent EDB → a real reasoned result (no forbidden violation).
    let edb = concat!(
        "<http://example.org/A> <http://www.w3.org/2000/01/rdf-schema#subClassOf> ",
        "<http://example.org/B> <http://gmeow.example/w> .\n"
    );
    let reasoned = crate::stages::reason::reason_artifacts(edb.as_bytes()).expect("reason");
    let mut upstream: BTreeMap<String, StageProduct> = BTreeMap::new();
    upstream.insert("stage-reason".to_string(), reason_product(&reasoned.result));

    let sources = [
        parse_dataset(edb.as_bytes(), "application/n-quads", None).expect("parse the EDB"),
        parse_into_graph(
            br#"_:member <urn:test:label> "member"@en .
                <urn:test:claim> <http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies>
                    <<( _:member <urn:test:label> "member"@en )>> ;
                    <urn:test:source> <urn:test:evidence> ."#,
            "text/turtle",
            "urn:test:attributed",
        )
        .expect("parse attributed RDF 1.2 statements in their own scope"),
        parse_into_graph(
            b"_:member <urn:test:label> <urn:test:other> .",
            "text/turtle",
            "urn:test:neighbour",
        )
        .expect("parse an independently scoped blank node with the same spelling"),
    ];
    let parts = || {
        let mut parts = CarrierParts::new(&upstream);
        for dataset in &sources {
            parts.push_dataset(Arc::clone(dataset));
        }
        parts
    };
    let document = purrdf::rdfc12::try_canonicalize_flat_view(
        &parts().view().expect("compose the pre-certificate carrier"),
        purrdf::rdfc12::CanonHash::Sha256,
        &mut purrdf::CanonicalizationControl::new(purrdf::rdfc12::RDFC_V2_CORPUS_POLICY, None),
    )
    .expect("render the complete flat canonical document of the pre-certificate carrier");
    let expected_hash = purrdf::gts::writer::digest_string(document.nquads().as_bytes());
    let (folded, content) =
        fold_coherence_certificate(parts(), &upstream).expect("fold certificate");

    let attestations = folded
        .project_graph(Some(&purrdf::RdfTerm::iri(
            crate::stages::release::GRAPH_ATTESTATIONS,
        )))
        .expect("project the attestation graph");
    let rdf_type = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
    let coherence_typed = attestations.owned_quads().any(|q| {
        q.predicate == rdf_type && matches!(&q.object, RdfTerm::Iri(o) if o.contains("Coherence"))
    });
    assert!(
        coherence_typed,
        "the fold must attach a typed logic:Coherence* artifact to graph/attestations"
    );
    let has_bundle_hash = attestations.owned_quads().any(|q| {
        q.predicate == "https://blackcatinformatics.ca/logic/bundleHash"
            && matches!(&q.object, RdfTerm::Literal(l) if l.lexical_form == expected_hash)
    });
    assert!(
        has_bundle_hash,
        "the streamed bundle hash equals the digest of the complete flat canonical document"
    );

    // Deterministic: re-folding the same carrier + result is byte-identical.
    let (folded2, content2) = fold_coherence_certificate(parts(), &upstream).expect("fold again");
    assert_eq!(
        content, content2,
        "the content digests of the product identity are deterministic"
    );
    let nq1 = purrdf::try_canonicalize(
        folded.as_ref(),
        &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
    )
    .expect("canonicalize the first fold");
    let nq2 = purrdf::try_canonicalize(
        folded2.as_ref(),
        &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
    )
    .expect("canonicalize the second fold");
    assert_eq!(
        nq1.nquads(),
        nq2.nquads(),
        "the folded certificate is deterministic"
    );

    // The streamed digest keeps the canonicalization's reserved-vocabulary refusal.
    let mut refused = parts();
    let reserved = format!("{}reserved", purrdf::rdfc12::RESERVED_NAMESPACE);
    let invalid = format!("<{reserved}> <urn:test:label> <urn:test:other> .");
    refused.push_dataset(
        parse_dataset(invalid.as_bytes(), "application/n-quads", None)
            .expect("the native parser admits the reserved IRI for the canonicalization control"),
    );
    let error = fold_coherence_certificate(refused, &upstream)
        .expect_err("the certificate must refuse reserved canonical vocabulary");
    assert!(
        error.message().contains(&reserved),
        "the refusal names the reserved IRI: {error}"
    );
}

const HANDLE_GRAPH: &str = "urn:test:program";
const CERTIFICATE: &str = "<urn:test:cert> <urn:test:covers> \"all\" <urn:test:attestations> .\n";
const COMPOSITION: &str = "GRAPH <urn:test:program> {
    <urn:test:claim> <http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies>
        <<( _:left <urn:test:knows> _:right )>> ; <urn:test:source> _:left .
    _:left <urn:test:knows> _:right .
    _:right <urn:test:name> \"right\" . }";

/// Publish the composition and certificate as the snapshot stage does, with one typed
/// handle pinned to [`HANDLE_GRAPH`].
fn snapshot_product(
    composition: Arc<purrdf::RdfDataset>,
    certificate: &str,
    program: &str,
    amend: impl FnOnce(&mut purrdf::PipelineBundle<PipelineHandle>),
) -> gmeow_errors::Result<StageProduct> {
    let upstream = BTreeMap::new();
    let mut parts = CarrierParts::new(&upstream);
    parts.push_dataset(composition);
    let (hash, _) = flat_rdfc_digest(&parts.view()?, "the synthetic composition")?;
    parts.push_dataset(
        parse_dataset(certificate.as_bytes(), "application/n-quads", None)
            .expect("the synthetic certificate parses"),
    );
    let mut bundle = bundle_from_artifacts_over(
        parts.materialize()?,
        BTreeMap::new(),
        DatasetProvenance::new(),
    );
    let mut control = purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None);
    let pin = bundle.graph_digest(HANDLE_GRAPH, &mut control)?;
    let program = gmeow_logic_compile::ir::LogicProgram::new(
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Some(program.to_owned()),
    );
    bundle.pin_handle(
        HANDLE_GRAPH,
        PipelineHandle::Logic(Arc::new(program)),
        pin,
        &mut control,
    )?;
    amend(&mut bundle);
    StageProduct::from_snapshot(
        "stage-snapshot",
        SnapshotPreparation {
            bundle: Arc::new(bundle),
            content: CertifiedContent::new(hash, certificate),
        },
        &std::collections::BTreeSet::new(),
    )
}

fn trig(text: &str) -> Arc<purrdf::RdfDataset> {
    parse_dataset(text.as_bytes(), "application/trig", None).expect("the synthetic TriG parses")
}

/// The reifier `urn:test:claim` with one `urn:test:source` row in the chosen role.
fn claim_with_source(annotated: bool) -> RdfDatasetBuilder {
    let mut builder = RdfDatasetBuilder::new();
    let [graph, claim, source, a, p, b] = [
        HANDLE_GRAPH,
        "urn:test:claim",
        "urn:test:source",
        "urn:test:a",
        "urn:test:p",
        "urn:test:b",
    ]
    .map(|iri| builder.intern_iri(iri).expect("intern a synthetic IRI"));
    let statement = builder.intern_triple(a, p, b).expect("intern the claim");
    builder
        .push_reifier_in_graph(claim, statement, Some(graph))
        .expect("bind the claim");
    if annotated {
        builder.push_annotation_in_graph(claim, source, a, Some(graph))
    } else {
        builder.push_quad(claim, source, a, Some(graph))
    }
    .expect("state the source");
    builder
}

/// The snapshot product identity ignores blank-node labels and moves with every part of
/// the carrier it binds: a quad, a certificate row, a typed handle, an empty named graph
/// and the role of a reifier's statement. Computing it canonicalizes no whole dataset.
#[test]
fn the_snapshot_product_identity_binds_the_carrier_without_canonicalizing_it() {
    let publish = |composition: Arc<purrdf::RdfDataset>, certificate: &str, program: &str| {
        let product = snapshot_product(composition, certificate, program, |_| {})
            .expect("publish the synthetic snapshot");
        assert_eq!(
            product.raw_bundle().digest_work().dataset_canonicalizations,
            0
        );
        product.digest
    };
    let base = publish(trig(COMPOSITION), CERTIFICATE, "program");
    let relabelled = COMPOSITION
        .replace("_:left", "_:z")
        .replace("_:right", "_:a");
    assert_eq!(base, publish(trig(&relabelled), CERTIFICATE, "program"));

    let mut declared = RdfDatasetBuilder::new();
    declared
        .push_dataset(&trig(COMPOSITION))
        .expect("copy the composition");
    let empty = declared
        .intern_iri("urn:test:empty")
        .expect("intern the empty graph");
    declared
        .declare_named_graph(empty)
        .expect("declare the empty graph");
    let changed = [
        publish(
            trig(&COMPOSITION.replace("\"right\"", "\"other\"")),
            CERTIFICATE,
            "program",
        ),
        publish(
            trig(COMPOSITION),
            &CERTIFICATE.replace("all", "some"),
            "program",
        ),
        publish(trig(COMPOSITION), CERTIFICATE, "another program"),
        publish(
            declared.freeze().expect("freeze the declaration"),
            CERTIFICATE,
            "program",
        ),
    ];
    for digest in &changed {
        assert_ne!(&base, digest);
    }

    let [annotation, ordinary] = [true, false].map(|annotated| {
        let claim = claim_with_source(annotated)
            .freeze()
            .expect("freeze the claim");
        publish(claim, CERTIFICATE, "program")
    });
    assert_ne!(annotation, ordinary);
}

/// Content the snapshot identity cannot bind is a typed refusal, never a weaker identity:
/// a stored artifact, an empty graph with a blank name, and ordinary quads that the flat
/// document cannot tell from reifier bindings or annotations.
#[test]
fn the_snapshot_product_identity_refuses_content_it_cannot_bind() {
    let refuse = |composition: Arc<purrdf::RdfDataset>, reason: &str| {
        let error = snapshot_product(composition, CERTIFICATE, "program", |_| {})
            .expect_err("the identity must refuse the carrier");
        assert_eq!(error.code(), crate::error::CarrierDigest::register());
        assert!(error.message().contains(reason), "{error}");
    };

    let error = snapshot_product(trig(COMPOSITION), CERTIFICATE, "program", |bundle| {
        *bundle = bundle_from_artifacts_over(
            bundle.dataset_arc(),
            BTreeMap::from([("generated/stray.txt".to_owned(), b"stray".to_vec())]),
            DatasetProvenance::new(),
        );
    })
    .expect_err("the identity must refuse a sidecar");
    assert_eq!(error.code(), crate::error::CarrierDigest::register());

    let mut unnamed = claim_with_source(true);
    let graph = unnamed
        .intern_blank("empty", purrdf::BlankScope::DEFAULT)
        .expect("intern the blank graph name");
    unnamed
        .declare_named_graph(graph)
        .expect("declare the blank graph");
    refuse(
        unnamed.freeze().expect("freeze the blank graph"),
        "an empty graph named by a blank node",
    );

    let mut both = claim_with_source(true);
    let [graph, claim, source, other] = [
        HANDLE_GRAPH,
        "urn:test:claim",
        "urn:test:source",
        "urn:test:other",
    ]
    .map(|iri| both.intern_iri(iri).expect("intern a synthetic IRI"));
    both.push_quad(claim, source, other, Some(graph))
        .expect("state a second source");
    refuse(
        both.freeze().expect("freeze both roles"),
        "both as annotations and as ordinary quads",
    );

    let mut spelled = claim_with_source(false);
    let [graph, claim, reifies, s, p, o] = [
        HANDLE_GRAPH,
        "urn:test:claim",
        "http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies",
        "urn:test:b",
        "urn:test:p",
        "urn:test:a",
    ]
    .map(|iri| spelled.intern_iri(iri).expect("intern a synthetic IRI"));
    let statement = spelled
        .intern_triple(s, p, o)
        .expect("intern a triple term");
    spelled
        .push_quad(claim, reifies, statement, Some(graph))
        .expect("spell a binding as a quad");
    refuse(
        spelled.freeze().expect("freeze the spelled binding"),
        "an ordinary quad that spells a reifier binding",
    );
}
