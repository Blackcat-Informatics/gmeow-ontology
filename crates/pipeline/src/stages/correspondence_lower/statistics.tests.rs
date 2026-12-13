// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
use gmeow_logic_compile::projections::correspondence_frontend::transpile_correspondences_indexed;

/// Two physical grounding declarations may publish one semantic identity
/// in different mapping sets. Set headers count in neither grounding total.
#[test]
fn statistics_preserve_membership_when_correspondences_deduplicate() {
    let source = br#"
            @prefix gm: <https://blackcatinformatics.ca/gmeow/> .
            @prefix skos: <http://www.w3.org/2004/02/skos/core#> .
            @prefix logic: <https://blackcatinformatics.ca/logic/> .
            gm:Person skos:closeMatch gm:Agent {|
                a logic:GroundingCorrespondence ; gm:sssomFile "people.sssom.tsv" ;
                gm:justification <urn:curated> ; logic:morphismClass logic:AffineCorrespondence ;
                logic:morphismKind logic:InstitutionMorphism ; logic:preservationKind logic:ValidationOnly ;
                logic:sourceEndpoint gm:Person ; logic:targetEndpoint gm:Agent
            |} .
            gm:Person skos:closeMatch gm:Agent {|
                a logic:GroundingCorrespondence ; gm:sssomFile "agents.sssom.tsv" ;
                gm:justification <urn:curated> ; logic:morphismClass logic:AffineCorrespondence ;
                logic:morphismKind logic:InstitutionMorphism ; logic:preservationKind logic:ValidationOnly ;
                logic:sourceEndpoint gm:Person ; logic:targetEndpoint gm:Agent
            |} .
            gm:people a gm:MappingSet ; gm:sssomFile "people.sssom.tsv" .
            gm:peopleAlso a gm:MappingSet ; gm:sssomFile "people.sssom.tsv" .
            gm:agents a gm:MappingSet ; gm:sssomFile "agents.sssom.tsv" .
        "#;
    let dataset = purrdf::parse_dataset(source, "text/turtle", None).expect("valid mapping graph");
    let view = DslView::new(&dataset);
    let (program, analysis) = transpile_correspondences_indexed(&view, &view, &[]).unwrap();
    assert_eq!(program.correspondences.len(), 1);
    let rows = gmeow_logic_compile::projections::sssom::lower_sssom(
        &view,
        "test",
        "2026-01-01",
        &analysis,
    )
    .unwrap();
    assert_eq!(
        rows.sets.keys().map(String::as_str).collect::<Vec<_>>(),
        vec!["agents.sssom.tsv", "people.sssom.tsv"]
    );
    let originals = [OriginalMapping::new(
        "urn:owner",
        "people.ttl",
        source,
        dataset.clone(),
    )];
    let family = CatalogFamily {
        iri: "urn:family".into(),
        name: "people".into(),
        owners: vec!["urn:owner".into()],
        namespaces: vec!["https://blackcatinformatics.ca/gmeow/".into()],
        minimum: 1,
    };
    assert!(GroundingInventory::collect(&originals, &program, &[]).is_err());
    let inventory = GroundingInventory::collect(&originals, &program, &[family])
        .expect("the target has one family");
    let output = emit(&view, &analysis, &gmeow_ns::gmeow_slice_vocab(), inventory).unwrap();
    // Preserve the complete published document, including member order,
    // one-space indentation and its terminal newline.
    assert_eq!(
        output.as_bytes(),
        br#"{
 "cells_by_set": {
  "agents.sssom.tsv": 1,
  "people.sssom.tsv": 1
 },
 "equivalences": 2,
 "functions": 0,
 "grounding": {
  "declarations_by_file": {
   "people.ttl": 2
  },
  "correspondences": 1,
  "distinct_targets": 1,
  "by_family": {
   "people": {
    "ValidationOnly": 1
   }
  },
  "forward_bindings": 0
 },
 "mapping_sets": 2,
 "projections": 0
}
"#
    );
}
