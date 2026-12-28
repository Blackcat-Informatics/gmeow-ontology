// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

const OUTPUT: &str = "generated/logic/sample.nt";
const ORPHAN: &str = "generated/logic/unexpected.nt";

fn synthetic_bundle(object: &str) -> Vec<u8> {
    synthetic_bundle_with_archives(object, Vec::new())
}

fn synthetic_bundle_with_archives(
    object: &str,
    archives: Vec<gmeow_gts_profile::GmeowGtsBlob<'_>>,
) -> Vec<u8> {
    let trig = format!(
        r#"
        @prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .
        @prefix owl: <http://www.w3.org/2002/07/owl#> .
        @prefix dcterms: <http://purl.org/dc/terms/> .
        <https://blackcatinformatics.ca/gmeow> a owl:Ontology ;
            dcterms:title "GMEOW" ; owl:versionInfo "test" .
        gmeow:pipeline-build gmeow:expectsGeneratedOutput "{OUTPUT}" .
        gmeow:r1 a gmeow:FanoutExtraction ;
            gmeow:extractsPath "{OUTPUT}" ; gmeow:extractsMatch "exact" ;
            gmeow:extractsGraphFamily "rdf-fanout" ; gmeow:extractsForm "ntriples" .
        <https://blackcatinformatics.ca/gmeow/graph/fanout/logic/sample.nt> {{
            <urn:subject> <urn:predicate> <{object}> .
        }}
        "#
    );
    let dataset = purrdf::parse_dataset(trig.as_bytes(), "application/trig", None)
        .expect("parse synthetic fanout graph");
    let mut builder = purrdf::gts_compose::SnapshotBuilder::new();
    builder
        .add_dataset(dataset.as_ref())
        .expect("admit synthetic graph");
    // gmeow-test-input: synthetic-only
    gmeow_gts_profile::emit_gmeow_gts(
        builder,
        archives,
        Vec::new(),
        None,
        &gmeow_gts_profile::baseline_medium_plan(),
    )
    .expect("emit synthetic bundle")
    .bytes
}

/// A released output missing from the bundle stops fanout before any file mutation.
#[test]
fn update_refuses_absent_released_output_before_writing() {
    let work = tempfile::tempdir().expect("create isolated fanout root");
    let root = work.path();
    std::fs::create_dir_all(root.join("generated/dist")).expect("create terminal directory");
    std::fs::create_dir_all(root.join("generated/logic")).expect("create output directory");
    std::fs::write(root.join(GTS_PATH), synthetic_bundle("urn:original")).expect("write bundle");
    std::fs::write(root.join(ORPHAN), b"original bytes").expect("write existing output");

    let error = fanout_for_update(root, 1, &[ORPHAN.to_owned()])
        .err()
        .expect("an absent representative must refuse fanout");
    assert!(error.message().contains(ORPHAN), "{error}");
    assert!(!root.join(OUTPUT).exists());
    assert_eq!(
        std::fs::read(root.join(ORPHAN)).expect("existing output remains"),
        b"original bytes"
    );
}

/// The update sweep checks disk outputs and never certifies a replaced bundle
/// using the previous bundle's reconstruction.
#[test]
fn update_sweep_follows_the_current_bundle() {
    let work = tempfile::tempdir().expect("create isolated fanout root");
    let root = work.path();
    let bundle = root.join(GTS_PATH);
    std::fs::create_dir_all(root.join("generated/dist")).expect("create terminal directory");
    std::fs::write(&bundle, synthetic_bundle("urn:original")).expect("write initial bundle");

    let released = [OUTPUT.to_owned()];
    let (report, fanout) =
        fanout_for_update(root, 1, &released).expect("write original projection");
    assert_eq!(report.produced, 1);
    assert!(
        fanout
            .sweep_materialized_tree(root)
            .expect("sweep original")
            .is_clean()
    );

    let (_, fanout) = fanout_for_update(root, 1, &released).expect("retain original projection");
    std::fs::write(root.join(OUTPUT), b"drift").expect("change materialized file");
    let drift = fanout
        .sweep_materialized_tree(root)
        .expect("sweep modified tree");
    assert_eq!(drift.mismatch, [OUTPUT]);

    let (_, fanout) = fanout_for_update(root, 1, &released).expect("restore original projection");
    std::fs::rename(root.join(OUTPUT), root.join(ORPHAN)).expect("move materialized file");
    let drift = fanout
        .sweep_materialized_tree(root)
        .expect("sweep incomplete tree");
    assert_eq!(drift.missing, [OUTPUT]);
    assert_eq!(drift.orphan, [ORPHAN]);

    let (_, fanout) = fanout_for_update(root, 1, &released).expect("restore original projection");
    std::fs::write(&bundle, synthetic_bundle("urn:replacement")).expect("replace bundle");
    let drift = fanout
        .sweep_materialized_tree(root)
        .expect("sweep replacement");
    assert_eq!(drift.mismatch, [OUTPUT]);

    let (_, fanout) = fanout_for_update(root, 1, &released).expect("write replacement projection");
    std::fs::rename(&bundle, work.path().join("retired.gts")).expect("move the published bundle");
    let error = fanout
        .sweep_materialized_tree(root)
        .expect_err("an unreadable bundle must fail the sweep");
    assert!(
        error
            .downcast_ref::<crate::error::StageFailed>()
            .is_some_and(|failure| failure.cause.is_some())
    );
}

/// A released Python package file is written from the bundle's package archive with the
/// producer's bytes. A released package file the archive lacks stops fanout before any
/// file is written.
#[test]
fn update_restores_released_package_files_from_the_bundle() {
    const MEMBER: &str = "packages/python/gmeow_models/__init__.py";
    const ABSENT: &str = "packages/python/gmeow_models/absent.py";
    let work = tempfile::tempdir().expect("create isolated fanout root");
    let root = work.path();
    std::fs::create_dir_all(root.join("generated/dist")).expect("create terminal directory");
    let archive = purrdf::ustar::write_archive(&[(
        "gmeow_models/__init__.py".to_owned(),
        b"package bytes".to_vec(),
    )])
    .expect("write package archive");
    let bundle = synthetic_bundle_with_archives(
        "urn:original",
        vec![gmeow_gts_profile::GmeowGtsBlob {
            data: archive.into(),
            media_type: "application/x-tar".to_owned(),
            rep: crate::bundle_blobs::REP_MODELS_PYTHON.to_owned(),
        }],
    );
    std::fs::write(root.join(GTS_PATH), bundle).expect("write bundle");

    let error = fanout_for_update(root, 1, &[MEMBER.to_owned(), ABSENT.to_owned()])
        .err()
        .expect("an absent package file must refuse fanout");
    assert!(error.message().contains(ABSENT), "{error}");
    assert!(!root.join(OUTPUT).exists());
    assert!(!root.join(MEMBER).exists());

    let released = [OUTPUT.to_owned(), MEMBER.to_owned()];
    let (report, fanout) = fanout_for_update(root, 1, &released).expect("write outputs");
    assert_eq!(report.produced, 2);
    assert_eq!(
        std::fs::read(root.join(MEMBER)).expect("package file is written"),
        b"package bytes"
    );
    assert!(
        fanout
            .sweep_materialized_tree(root)
            .expect("sweep the generated tree")
            .is_clean()
    );
}
