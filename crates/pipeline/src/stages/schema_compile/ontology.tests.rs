// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use purrdf::shapes::json_schema::{
    SchemaCompileRequest, SchemaCoverageStatus, SchemaSurfaceMode, compile_schema_relation,
};

use super::*;

/// Authored property domains constrain public record types while compiler-generated
/// restrictions retain their axioms and stay outside the public class catalog.
#[test]
fn schema_coverage_uses_authored_domains_and_excludes_internal_classes() {
    const RESTRICTION: &str = "https://blackcatinformatics.ca/logic/restriction/012345abcdef";
    const RANGE: &str = "https://blackcatinformatics.ca/logic/class-expression/012345abcdef";
    let owl = br#"
        @prefix g: <https://blackcatinformatics.ca/gmeow/> .
        @prefix owl: <http://www.w3.org/2002/07/owl#> .
        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
        @prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
        g:Dog a owl:Class .
        g:Person a owl:Class .
        g:companion a owl:ObjectProperty ;
            rdfs:range <https://blackcatinformatics.ca/logic/class-expression/012345abcdef> .
        <https://blackcatinformatics.ca/logic/class-expression/012345abcdef>
            a owl:Class ; owl:unionOf ( g:Dog g:Person ) .
        <https://blackcatinformatics.ca/logic/restriction/012345abcdef>
            a owl:Restriction ; owl:onProperty g:detached ; owl:someValuesFrom xsd:string .
    "#;
    let modules = purrdf::parse_dataset(
        br#"
        @prefix g: <https://blackcatinformatics.ca/gmeow/> .
        @prefix logic: <https://blackcatinformatics.ca/logic/> .
        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
        @prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
        g:dogName a logic:DatatypeProperty ; rdfs:domain g:Dog ; rdfs:range xsd:string .
        "#,
        "text/turtle",
        None,
    )
    .expect("authored module parses");
    let ontology =
        schema_ontology(owl, &modules).expect("schema input includes authored signatures");
    assert!(ontology.term_id_by_iri(RESTRICTION).is_none());
    assert!(ontology.term_id_by_iri(RANGE).is_none());
    let internal = ontology
        .term_id_by_iri(&format!("urn:gmeow:schema:{RESTRICTION}"))
        .expect("restriction retains its private identity");
    let on_property = ontology
        .term_id_by_iri(OWL_ON_PROPERTY)
        .expect("restriction predicate is retained");
    let property_iri = "https://blackcatinformatics.ca/gmeow/dogName";
    let property = ontology
        .term_id_by_iri("https://blackcatinformatics.ca/gmeow/detached")
        .expect("restriction property is retained");
    assert!(
        default_graph_pattern(&ontology, Some(internal), Some(on_property), Some(property))
            .next()
            .is_some()
    );

    let shapes = purrdf::shapes::shapes::Shapes::default();
    let namespaces = gmeow_ns::gmeow_json_schema_namespaces();
    let request = SchemaCompileRequest::new(
        &shapes,
        &namespaces,
        &ontology,
        SchemaSurfaceMode::OntologyComplete,
    );
    let coverage = request
        .sparse_coverage_report()
        .expect("derive coverage for the public record types")
        .expand();
    assert!(
        coverage
            .properties
            .iter()
            .any(|row| row.property_iri == "https://blackcatinformatics.ca/gmeow/detached")
    );
    let dog_name = coverage
        .properties
        .iter()
        .find(|row| row.property_iri == property_iri)
        .expect("property has coverage");
    let statuses: Vec<_> = dog_name
        .classes
        .iter()
        .map(|row| (row.class_iri.as_str(), row.status))
        .collect();
    assert_eq!(
        statuses,
        [
            (
                "https://blackcatinformatics.ca/gmeow/Dog",
                SchemaCoverageStatus::IncludedUnshaped
            ),
            (
                "https://blackcatinformatics.ca/gmeow/Person",
                SchemaCoverageStatus::ExcludedDomain
            ),
        ]
    );
    let compilation = compile_schema_relation(
        &request,
        &mut crate::canon_control::admitted(purrdf::CANON_CORPUS_POLICY, None),
    )
    .expect("compile an inline union range");
    let schema: serde_json::Value =
        serde_json::from_str(&compilation.compiled.schema_json).expect("compiled schema is JSON");
    let range = &schema["$defs"]["Dog"]["properties"]["gmeow:companion"];
    let range = range.to_string();
    assert!(range.contains(r##""$ref":"#/$defs/Dog""##));
    assert!(range.contains(r##""$ref":"#/$defs/Person""##));
}
