// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use purrdf::{BlankScope, RdfDatasetBuilder, RdfTerm};

use super::world_scoped;
use gmeow_logic::reason::rl::DEFAULT_WORLD;

#[test]
fn competency_world_keeps_attributed_claims_and_their_shared_native_subject() {
    let mut builder = RdfDatasetBuilder::new();
    let member = builder.intern_blank("member", BlankScope(7)).unwrap();
    let object = builder.intern_blank("member", BlankScope(9)).unwrap();
    let relation = builder
        .intern_iri("https://blackcatinformatics.ca/math/hasPart")
        .unwrap();
    let claim = builder.intern_blank("claim", BlankScope(7)).unwrap();
    let old = builder.intern_iri("urn:competency:source-world").unwrap();
    let according_to = builder
        .intern_iri("https://blackcatinformatics.ca/gmeow/accordingTo")
        .unwrap();
    builder.push_quad(member, relation, object, None).unwrap();
    let triple = builder.intern_triple(member, relation, object).unwrap();
    builder
        .push_reifier_in_graph(claim, triple, Some(old))
        .unwrap();
    builder
        .push_annotation_in_graph(claim, according_to, old, Some(old))
        .unwrap();
    let empty = builder
        .intern_iri("urn:competency:empty-source-world")
        .unwrap();
    builder.declare_named_graph(empty).unwrap();
    let source = builder.freeze().unwrap();
    let original = source.owned_quads().next().unwrap();
    let input = world_scoped(&source).expect("independent evidence worlds");
    assert_eq!(input.source_assertion_count(DEFAULT_WORLD), Some(1));
    assert_eq!(
        input.source_assertion_count("urn:competency:source-world"),
        Some(2)
    );
    assert_eq!(
        input.source_assertion_count("urn:competency:empty-source-world"),
        Some(0)
    );
    let reifier = source.owned_reifiers().next().expect("named reifier");
    let annotation = source.owned_annotations().next().expect("named annotation");
    assert_eq!(reifier.statement.subject, original.subject);
    assert_eq!(reifier.statement.object, original.object);
    assert_ne!(original.subject, original.object);
    assert_eq!(annotation.reifier, reifier.reifier);
    assert_eq!(
        annotation.graph,
        Some(RdfTerm::iri("urn:competency:source-world"))
    );
    assert_eq!(reifier.graph, annotation.graph);
    assert_eq!(source.owned_quads().next().unwrap(), original);
}

#[test]
fn competency_empty_graph_stays_distinct_from_the_default_world() {
    let mut builder = RdfDatasetBuilder::new();
    let old = builder
        .intern_iri("urn:competency:empty-source-world")
        .unwrap();
    builder.declare_named_graph(old).unwrap();
    let source = builder.freeze().unwrap();
    let input = world_scoped(&source).expect("empty named graph and default graph");
    assert_eq!(input.source_assertion_count(DEFAULT_WORLD), Some(0));
    assert_eq!(
        input.source_assertion_count("urn:competency:empty-source-world"),
        Some(0)
    );
    assert_eq!(input.source_contexts().len(), 2);
}
