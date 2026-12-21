// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use purrdf::{BlankScope, RdfLiteral, RdfTextDirection};

use super::*;

/// Compiler evidence keeps addressing the same terms and rows after ordered replay.
#[test]
fn compiler_source_pack_preserves_rdf_table_positions() {
    let mut builder = RdfDatasetBuilder::new();
    let subject = builder.intern_blank("b", BlankScope(7)).expect("blank");
    let object = builder.intern_blank("b", BlankScope(8)).expect("blank");
    let predicate = builder.intern_iri("urn:predicate").expect("predicate");
    let graph = builder.intern_iri("urn:graph").expect("graph");
    let empty = builder.intern_iri("urn:empty").expect("graph");
    builder.declare_named_graph(empty).expect("empty graph");
    builder
        .push_quad(subject, predicate, object, Some(graph))
        .expect("named statement");
    builder
        .push_quad(object, predicate, subject, None)
        .expect("default statement");
    let quoted = builder
        .intern_triple(subject, predicate, object)
        .expect("quoted term");
    let reifier = builder.intern_iri("urn:reifier").expect("reifier");
    builder
        .push_reifier_in_graph(reifier, quoted, Some(graph))
        .expect("native reifier");
    let literal = builder
        .intern_literal(RdfLiteral {
            lexical_form: "directional".into(),
            datatype: None,
            language: Some("ar".into()),
            direction: Some(RdfTextDirection::Rtl),
        })
        .expect("directional literal");
    builder
        .push_annotation_in_graph(reifier, predicate, literal, Some(graph))
        .expect("native annotation");
    let list = builder
        .intern_literal(RdfLiteral::typed(
            "[<urn:embedded-only>, _:embedded]",
            "http://w3id.org/awslabs/neptune/SPARQL-CDTs/List",
        ))
        .expect("composite literal");
    builder
        .push_quad(subject, predicate, list, None)
        .expect("composite statement");
    let rdf_type = builder
        .intern_iri(crate::graphutil::RDF_TYPE)
        .expect("rdf:type");
    let formula = builder
        .intern_iri("https://blackcatinformatics.ca/logic/Formula")
        .expect("formula type");
    builder
        .push_quad(subject, rdf_type, formula, None)
        .expect("structural occurrence");
    let input = builder.freeze().expect("mixed RDF source");
    let mut prepared = PreparedLogicSource::new(&input).expect("canonical source");
    prepared
        .record_document(
            super::super::SourceDocument {
                path: "source.trig".into(),
                content_digest: "synthetic-source-digest".into(),
                role: "synthetic-source".into(),
                base: None,
            },
            &input,
            Ok,
        )
        .expect("complete original document inventory");
    let original = prepared.dataset();
    let mut packed = OrderedSourcePack::capture(&prepared).expect("ordered pack");
    assert!(!packed.detached.is_empty());

    let index = packed
        .term_order
        .iter()
        .position(|&id| id != 0)
        .expect("packed term");
    let original_packed_id = packed.term_order[index];
    packed.term_order[index] = 0;
    assert!(packed.restore_dataset().is_err());
    packed.term_order[index] = u64::MAX;
    assert!(packed.restore_dataset().is_err());
    packed.term_order[index] = original_packed_id;
    let other = packed
        .term_order
        .iter()
        .position(|&id| id != 0 && id != original_packed_id)
        .expect("second packed term");
    let other_packed_id = packed.term_order[other];
    packed.term_order[other] = original_packed_id;
    assert!(packed.restore_dataset().is_err());
    packed.term_order[other] = other_packed_id;

    let restored_source = packed.restore().expect("restore exact source");
    let restored = restored_source.dataset();

    assert_eq!(restored.term_count(), original.term_count());
    for index in 0..u32::try_from(original.term_count()).expect("native term count") {
        let id = TermId::from_index(index).expect("existing native term");
        assert_eq!(restored.term_value(id), original.term_value(id));
    }
    assert!(restored.quads().eq(original.quads()));
    assert!(
        restored
            .reifiers_with_graph()
            .eq(original.reifiers_with_graph())
    );
    assert!(
        restored
            .annotations_with_graph()
            .eq(original.annotations_with_graph())
    );
    assert!(restored.named_graphs().eq(original.named_graphs()));

    assert!(!restored_source.identity().matches(&prepared.identity()));
    assert!(restored_source.source_term(subject).is_none());
    assert_eq!(restored_source.origins().len(), 1);
    let original_document = &prepared.origins()[0];
    let restored_document = &restored_source.origins()[0];
    assert_eq!(
        restored_document.document.path,
        original_document.document.path
    );
    assert!(!original_document.bindings.is_empty());
    assert_eq!(restored_document.bindings, original_document.bindings);
    assert_eq!(restored_document.statements, original_document.statements);
}
