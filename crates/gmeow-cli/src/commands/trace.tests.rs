// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

/// Reverse denotation links retain all readings in the initiating graph.
#[test]
fn readings_are_graph_local_and_keep_statement_evidence() {
    let data = purrdf::parse_dataset(
        br#"
        PREFIX l: <https://blackcatinformatics.ca/lang/>
        PREFIX rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#>
        <urn:a> {
            <urn:text> l:realizes <urn:form> .
            <urn:r1> l:denotedForm <urn:form> ; l:denotationTarget <urn:claim> .
            <urn:r2> l:denotedForm <urn:form> ; l:denotationTarget <urn:other> .
            <urn:evidence> rdf:reifies <<( <urn:claim> <urn:p> "test"@en )>> .
        }
        <urn:b> { <urn:hidden> l:denotedForm <urn:form> }
    "#,
        "application/trig",
        None,
    )
    .expect("scoped readings parse");
    let edges = collect(&data, "urn:text").expect("trace exists");
    assert_eq!(
        edges
            .iter()
            .filter(|row| row.predicate.ends_with("/denotationTarget"))
            .count(),
        2
    );
    assert!(edges.iter().any(|row| row.predicate == REIFIES));
    assert!(edges.iter().all(|row| row.graph
        == Some(Term::Iri {
            iri: "urn:a".into()
        })));
    assert!(collect(&data, "urn:missing").is_err());
}
