// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

/// The authored preflight resolves a competency query from the repository root.
#[test]
fn external_competency_query_uses_repository_root() {
    let directory = tempfile::tempdir().expect("synthetic repository");
    let root = directory.path().canonicalize().expect("repository root");
    for (name, _) in flagship_manifests() {
        let slice = root.join("slices/grounding").join(name);
        let manifest = flagship::manifest_file(&slice);
        std::fs::create_dir_all(slice.join("examples")).expect("flagship directory");
        std::fs::write(manifest, "").expect("manifest without path references");
    }

    let slice = root.join("slices/grounding/math");
    let query = "queries/competency/specialized-persistence-frames.rq";
    std::fs::create_dir_all(slice.join("queries/competency")).expect("query directory");
    std::fs::write(slice.join(query), "ASK {}").expect("slice query");
    std::fs::create_dir_all(slice.join("tests")).expect("spec directory");
    let source = slice.join("tests/competency.ttl");
    let write_spec = |value: &str| {
        std::fs::write(
            &source,
            format!(
                r#"@prefix g: <https://blackcatinformatics.ca/gmeow/> .
                @prefix ex: <https://blackcatinformatics.ca/gmeow/examples/math/tests/> .
                ex:cqSpecializedPersistenceFrames a g:CompetencyQuestion ;
                    g:cqQueryFile "{value}" ."#
            ),
        )
        .expect("competency declaration");
    };

    write_spec(query);
    let report = check_authored_source_paths(&root).expect("inspect the declarations");
    let [finding] = report.findings.as_slice() else {
        panic!("expected exactly one invalid path: {:?}", report.findings);
    };
    assert_eq!(
        finding
            .primary_location()
            .and_then(|location| location.path.as_deref()),
        source.to_str()
    );
    assert!(finding.message.contains("cqSpecializedPersistenceFrames"));
    assert!(finding.message.contains("gmeow:cqQueryFile"));
    assert!(finding.message.contains(query));
    assert!(finding.message.contains("repository-root-relative"));

    write_spec(&format!("slices/grounding/math/{query}"));
    let report = check_authored_source_paths(&root).expect("inspect the corrected declaration");
    assert!(report.ok(), "{:?}", report.findings);
}
