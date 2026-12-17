// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Contracts for the per-graph row attribution of the snapshot carrier.

use purrdf::{BlankScope, RdfDatasetBuilder};

use super::count_carrier_graph_rows;

/// INVARIANT: every row kind is attributed to the graph that holds it. Ordinary quads,
/// reifiers and annotations count per graph; a declared graph with no rows is listed with
/// zero counts; the default graph is keyed as `None`; and two blank-node graph names that
/// share a label stay two entries, because they are two admitted graph identities.
#[test]
fn graph_rows_count_each_row_kind_per_graph_including_declarations() {
    let mut builder = RdfDatasetBuilder::new();
    let subject = builder
        .intern_iri("urn:carrier:subject")
        .expect("IRI interns in a fresh builder");
    let relation = builder
        .intern_iri("urn:carrier:relation")
        .expect("IRI interns in a fresh builder");
    let object = builder
        .intern_iri("urn:carrier:object")
        .expect("IRI interns in a fresh builder");
    let claim = builder
        .intern_iri("urn:carrier:claim")
        .expect("IRI interns in a fresh builder");
    let statement = builder
        .intern_triple(subject, relation, object)
        .expect("triple term interns over interned parts");
    let standpoint = builder
        .intern_iri("urn:carrier:standpoint")
        .expect("IRI interns in a fresh builder");
    let context = builder
        .intern_iri("urn:carrier:context")
        .expect("IRI interns in a fresh builder");
    let populated = builder
        .intern_iri("urn:carrier:populated")
        .expect("IRI interns in a fresh builder");
    let declared = builder
        .intern_iri("urn:carrier:declared")
        .expect("IRI interns in a fresh builder");
    let first_scope = builder
        .intern_blank("scoped", BlankScope(1))
        .expect("blank node interns in its scope");
    let second_scope = builder
        .intern_blank("scoped", BlankScope(2))
        .expect("blank node interns in its scope");

    builder
        .push_quad(subject, relation, object, Some(populated))
        .expect("quad admits");
    builder
        .push_quad(object, relation, subject, Some(populated))
        .expect("quad admits");
    builder
        .push_reifier_in_graph(claim, statement, Some(populated))
        .expect("reifier admits");
    builder
        .push_annotation_in_graph(claim, standpoint, context, Some(populated))
        .expect("annotation admits");
    builder
        .push_quad(subject, relation, object, None)
        .expect("default-graph quad admits");
    builder
        .push_quad(subject, relation, object, Some(first_scope))
        .expect("quad admits");
    builder
        .push_quad(subject, relation, object, Some(second_scope))
        .expect("quad admits");
    builder
        .declare_named_graph(declared)
        .expect("declared graph admits");
    let dataset = builder.freeze().expect("freeze synthetic carrier");

    let table = count_carrier_graph_rows(&dataset);
    let counts = |graph| {
        let rows = table.get(&graph).copied().unwrap_or_default();
        (rows.quads, rows.reifiers, rows.annotations)
    };

    assert_eq!(counts(Some(populated)), (2, 1, 1));
    assert_eq!(counts(None), (1, 0, 0));
    assert_eq!(counts(Some(first_scope)), (1, 0, 0));
    assert_eq!(counts(Some(second_scope)), (1, 0, 0));
    assert!(
        table.contains_key(&Some(declared)),
        "a declared graph with no rows is listed"
    );
    assert_eq!(counts(Some(declared)), (0, 0, 0));
    assert_eq!(table.len(), 5, "one entry per distinct graph identity");
}
