// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use purrdf::shapes::json_schema::{
    SchemaCompileRequest, SchemaCoverageStatus, SchemaSurfaceMode, compile_schema_relation,
};

use super::*;

fn property_schema<'a>(
    schema: &'a serde_json::Value,
    class: &str,
    property: &str,
) -> &'a serde_json::Value {
    let field = schema["$defs"][class]["properties"]
        .get(property)
        .expect("the class has the selected property");
    let Some(reference) = field.get("$ref") else {
        return field;
    };
    let pointer = reference
        .as_str()
        .and_then(|reference| reference.strip_prefix('#'))
        .expect("the property points to a local schema definition");
    schema
        .pointer(pointer)
        .expect("the property definition is present")
}

fn has_string_variant(schema: &serde_json::Value) -> bool {
    schema["type"] == "string"
        || schema["anyOf"]
            .as_array()
            .is_some_and(|variants| variants.iter().any(has_string_variant))
}

/// An invalid OWL projection retains the native parser code, location and cause.
#[test]
fn schema_ontology_preserves_native_parse_diagnostic() {
    let modules =
        purrdf::parse_dataset(b"", "text/turtle", None).expect("empty module graph parses");
    let malformed = b"\n<relative> <urn:predicate> <urn:object> .";
    let diag =
        schema_ontology(malformed, &modules).expect_err("a relative IRI requires a document base");
    assert_eq!(
        diag.code(),
        gmeow_errors::register_code("iri-relative-no-base")
    );
    assert_eq!(diag.inner().source_ctx.location.line, Some(2));
    assert!(diag.inner().source_ctx.location.column.is_some());
    assert!(diag.is::<purrdf_core::RdfDiagnostic>());
    assert_eq!(diag.inner().context[0].label, "parse OWL projection");
}

/// Authored property domains constrain public record types while compiler-generated
/// expressions remain distinct from source blanks and outside the public class catalog.
#[test]
fn schema_coverage_uses_authored_domains_and_excludes_internal_classes() {
    const RESTRICTION: &str = "https://blackcatinformatics.ca/logic/restriction/012345abcdef";
    const RANGE: &str = "https://blackcatinformatics.ca/logic/class-expression/012345abcdef";
    const RANGE_LABEL: &str = "logic-class-expression-012345abcdef";
    let scoped = purrdf_core::blank_label::encode_blank_label(
        RANGE_LABEL,
        BlankScope(1),
        purrdf_core::blank_label::LabelAlphabet::BlankNodeLabel,
    );
    let owl = format!(
        r#"
        @prefix g: <https://blackcatinformatics.ca/gmeow/> .
        @prefix owl: <http://www.w3.org/2002/07/owl#> .
        @prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
        @prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
        g:Dog a owl:Class .
        g:Person a owl:Class .
        g:companion a owl:ObjectProperty ;
            rdfs:range <https://blackcatinformatics.ca/logic/class-expression/012345abcdef> .
        <https://blackcatinformatics.ca/logic/class-expression/012345abcdef>
            a owl:Class ; owl:unionOf _:{scoped} .
        _:{scoped} rdf:first g:Dog ; rdf:rest ( g:Person ) .
        <https://blackcatinformatics.ca/logic/restriction/012345abcdef>
            a owl:Restriction ; owl:onProperty g:detached ; owl:someValuesFrom xsd:string .
    "#
    );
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
    let ontology = schema_ontology(owl.as_bytes(), &modules)
        .expect("schema input includes authored signatures and scoped OWL blanks");
    assert!(ontology.term_id_by_iri(RESTRICTION).is_none());
    assert!(ontology.term_id_by_iri(RANGE).is_none());
    let source_head = ontology
        .term_id_by_blank(RANGE_LABEL, BlankScope(1))
        .expect("source list head keeps its blank identity");
    let companion = ontology
        .term_id_by_iri("https://blackcatinformatics.ca/gmeow/companion")
        .expect("source companion property is retained");
    let range_predicate = ontology
        .term_id_by_iri(RDFS_RANGE)
        .expect("range predicate");
    let projected_range =
        default_graph_pattern(&ontology, Some(companion), Some(range_predicate), None)
            .next()
            .expect("companion keeps its range")
            .o;
    assert!(matches!(
        ontology.resolve(projected_range),
        TermRef::Blank { .. }
    ));
    assert_ne!(source_head, projected_range);
    let union = ontology
        .term_id_by_iri("http://www.w3.org/2002/07/owl#unionOf")
        .expect("range union predicate is retained");
    assert!(
        default_graph_pattern(
            &ontology,
            Some(projected_range),
            Some(union),
            Some(source_head)
        )
        .next()
        .is_some()
    );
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
    let range = property_schema(&schema, "Dog", "gmeow:companion").to_string();
    assert!(range.contains(r##""$ref":"#/$defs/Dog""##));
    assert!(range.contains(r##""$ref":"#/$defs/Person""##));
}

/// A named datatype union retains its literal alternatives and stays out of the class catalog.
#[test]
fn schema_ontology_preserves_named_datatype_definition() {
    const DATATYPE: &str = "https://blackcatinformatics.ca/logic/class-expression/91ce445d838e";
    let owl = br#"
        @prefix g: <https://blackcatinformatics.ca/gmeow/> .
        @prefix owl: <http://www.w3.org/2002/07/owl#> .
        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
        @prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
        g:TreePathOccurrence a owl:Class .
        g:repositoryPath a owl:DatatypeProperty ;
            rdfs:domain g:TreePathOccurrence ;
            rdfs:range <https://blackcatinformatics.ca/logic/class-expression/91ce445d838e> .
        <https://blackcatinformatics.ca/logic/class-expression/91ce445d838e> a rdfs:Datatype ;
            owl:equivalentClass [
                a rdfs:Datatype ; owl:unionOf ( xsd:hexBinary xsd:string g:SourceDigest )
            ] .
    "#;
    let modules = purrdf::parse_dataset(
        br#"
            @prefix g: <https://blackcatinformatics.ca/gmeow/> .
            @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
            g:SourceDigest a rdfs:Datatype .
        "#,
        "text/turtle",
        None,
    )
    .expect("authored datatype graph parses");
    let ontology = schema_ontology(owl, &modules).expect("schema input preserves the definition");
    let shapes = purrdf::shapes::shapes::Shapes::default();
    let namespaces = gmeow_ns::gmeow_json_schema_namespaces();
    let request = SchemaCompileRequest::new(
        &shapes,
        &namespaces,
        &ontology,
        SchemaSurfaceMode::OntologyComplete,
    );
    let compilation = compile_schema_relation(
        &request,
        &mut crate::canon_control::admitted(purrdf::CANON_CORPUS_POLICY, None),
    )
    .expect("schema compilation accepts the named datatype definition");
    let coverage = request
        .sparse_coverage_report()
        .expect("derive ontology class coverage");
    assert!(
        coverage
            .classes()
            .iter()
            .all(|class| class.class_iri != DATATYPE
                && class.class_iri != "https://blackcatinformatics.ca/gmeow/SourceDigest"),
        "datatype names must stay out of the carrier class catalog"
    );
    let signature = DslView::new(&ontology)
        .named_property_signature("https://blackcatinformatics.ca/gmeow/repositoryPath")
        .expect("the path property has a consistent signature");
    assert_eq!(signature.range, [DATATYPE]);
    let schema: serde_json::Value =
        serde_json::from_str(&compilation.compiled.schema_json).expect("compiled schema is JSON");
    let range = property_schema(&schema, "TreePathOccurrence", "gmeow:repositoryPath");
    assert!(has_string_variant(range), "{range:#}");
    let range_json = range.to_string();
    for datatype in ["xsd:hexBinary", "gmeow:SourceDigest"] {
        assert!(
            range_json.contains(&format!(r#""@type":{{"const":"{datatype}"}}"#)),
            "{range:#}"
        );
    }
}

/// A named signature collection lowers as a class list while its nominal view keeps its values.
#[test]
fn legacy_signature_lowers_a_named_class_list_shared_with_a_nominal() {
    let owl = br#"
        @prefix g: <https://blackcatinformatics.ca/gmeow/> .
        @prefix logic: <https://blackcatinformatics.ca/logic/> .
        @prefix owl: <http://www.w3.org/2002/07/owl#> .
        @prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
        g:Dog a owl:Class .
        g:Person a owl:Class ; rdfs:subClassOf owl:Thing .
        <urn:nominal> a owl:Class ; owl:oneOf <urn:head> .
        <urn:head> rdf:first g:Dog ; rdf:rest <urn:tail> .
        <urn:tail> rdf:first logic:Thing ; rdf:rest rdf:nil .
    "#;
    let modules = purrdf::parse_dataset(
        br#"
        @prefix g: <https://blackcatinformatics.ca/gmeow/> .
        @prefix logic: <https://blackcatinformatics.ca/logic/> .
        @prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
        @prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
        g:displayName a logic:DatatypeProperty ;
            rdfs:domain [ a logic:Class ; logic:unionOf <urn:head> ] ;
            rdfs:range xsd:string .
        <urn:head> rdf:first g:Dog ; rdf:rest <urn:tail> .
        <urn:tail> rdf:first logic:Thing ; rdf:rest rdf:nil .
        "#,
        "text/turtle",
        None,
    )
    .expect("named signature collection parses");
    let ontology = schema_ontology(owl, &modules).expect("signature collection lowers");
    let nominal_head = ontology
        .term_id_by_iri("urn:head")
        .expect("nominal retains its authored list identity");
    let nominal_members =
        purrdf::DatasetView::rdf_list_strict(ontology.as_ref(), nominal_head, GraphMatch::Default)
            .expect("the nominal member list remains complete");
    assert_eq!(
        ontology.resolve(nominal_members[1]),
        TermRef::Iri("https://blackcatinformatics.ca/logic/Thing")
    );
    let property = ontology
        .term_id_by_iri("https://blackcatinformatics.ca/gmeow/displayName")
        .expect("the copied signature contains its property");
    let domain = ontology
        .term_id_by_iri(RDFS_DOMAIN)
        .expect("domain predicate");
    let union = ontology
        .term_id_by_iri("http://www.w3.org/2002/07/owl#unionOf")
        .expect("union predicate");
    let domain_node = default_graph_pattern(&ontology, Some(property), Some(domain), None)
        .next()
        .expect("the authored domain is copied")
        .o;
    let class_head = default_graph_pattern(&ontology, Some(domain_node), Some(union), None)
        .next()
        .expect("the copied domain keeps its union")
        .o;
    let class_members =
        purrdf::DatasetView::rdf_list_strict(ontology.as_ref(), class_head, GraphMatch::Default)
            .expect("the copied union list is complete");
    assert_eq!(
        ontology.resolve(class_members[1]),
        TermRef::Iri("http://www.w3.org/2002/07/owl#Thing")
    );

    let shapes = purrdf::shapes::shapes::Shapes::default();
    let namespaces = gmeow_ns::gmeow_json_schema_namespaces();
    let request = SchemaCompileRequest::new(
        &shapes,
        &namespaces,
        &ontology,
        SchemaSurfaceMode::OntologyComplete,
    );
    let compilation = compile_schema_relation(
        &request,
        &mut crate::canon_control::admitted(purrdf::CANON_CORPUS_POLICY, None),
    )
    .expect("compile a named union domain");
    let schema: serde_json::Value =
        serde_json::from_str(&compilation.compiled.schema_json).expect("compiled schema is JSON");
    assert!(schema["$defs"]["Person"]["properties"]["gmeow:displayName"].is_object());
}

/// A canonical `logic:domain` union stays the one domain that the OWL projection
/// states: the schema ontology adds no named domain for a member of the union.
#[test]
fn schema_ontology_keeps_a_canonical_union_as_one_domain() {
    let owl = br"
        @prefix g: <https://blackcatinformatics.ca/gmeow/> .
        @prefix owl: <http://www.w3.org/2002/07/owl#> .
        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
        g:Dog a owl:Class .
        g:Person a owl:Class .
        g:caption a owl:DatatypeProperty ;
            rdfs:domain <https://blackcatinformatics.ca/logic/class-expression/012345abcdef> .
        <https://blackcatinformatics.ca/logic/class-expression/012345abcdef>
            a owl:Class ; owl:unionOf ( g:Dog g:Person ) .
    ";
    let modules = purrdf::parse_dataset(
        br"
        @prefix g: <https://blackcatinformatics.ca/gmeow/> .
        @prefix logic: <https://blackcatinformatics.ca/logic/> .
        g:caption a logic:DatatypeProperty ; logic:domain [ logic:unionOf ( g:Dog g:Person ) ] .
        ",
        "text/turtle",
        None,
    )
    .expect("canonical union domain parses");
    let ontology = schema_ontology(owl, &modules).expect("canonical union domain lowers");
    let caption = ontology
        .term_id_by_iri("https://blackcatinformatics.ca/gmeow/caption")
        .expect("the property is retained");
    let domain = ontology
        .term_id_by_iri(RDFS_DOMAIN)
        .expect("domain predicate");
    let domains: Vec<_> = default_graph_pattern(&ontology, Some(caption), Some(domain), None)
        .map(|quad| ontology.resolve(quad.o))
        .collect();
    assert!(
        matches!(domains[..], [TermRef::Blank { .. }]),
        "one union domain: {domains:?}"
    );
}

/// The schema ontology builds over properties that state a property-restriction domain.
/// A canonical `logic:domain` restriction, the form the kernel slice authors for
/// `gmeow:hasGranularity`, names no class, so it adds no named domain. A property that states two restrictions in the legacy `rdfs:domain` spelling
/// keeps both of its authored expressions as blank-node domains.
#[test]
fn schema_ontology_admits_the_repository_restriction_domains() {
    let kernel = r#"
        @prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .
        @prefix logic: <https://blackcatinformatics.ca/logic/> .
        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
        gmeow:GranularityLevel a logic:Class .
        gmeow:hasGranularity a logic:ObjectProperty ;
            rdfs:range gmeow:GranularityLevel ;
            logic:domain [ a logic:Restriction ; logic:onProperty gmeow:hasGranularity ;
                logic:allValuesFrom gmeow:GranularityLevel ] .
        [ a logic:ClosureEntry ;
            logic:closureKey "https://blackcatinformatics.ca/gmeow/hasGranularity" ;
            logic:closureValue logic:ClosedWorldClosure ] .
    "#;
    let legacy = r"
        @prefix ex: <http://example.org/> .
        @prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .
        @prefix logic: <https://blackcatinformatics.ca/logic/> .
        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
        gmeow:lowersTo a logic:ObjectProperty ;
            rdfs:domain
                [ a logic:Restriction ; logic:onProperty ex:kind ; logic:someValuesFrom logic:Thing ] ,
                [ a logic:Restriction ; logic:onProperty ex:judgment ; logic:someValuesFrom logic:Thing ] .
    ";
    let modules = format!("{kernel}\n{legacy}");
    let modules = purrdf::parse_dataset(modules.as_bytes(), "text/turtle", None)
        .expect("the restriction-domain fixtures parse");
    let ontology = match schema_ontology(b"", &modules) {
        Ok(ontology) => ontology,
        Err(refusal) => panic!("the repository's restriction domains are admitted: {refusal}"),
    };
    let domain = ontology
        .term_id_by_iri(RDFS_DOMAIN)
        .expect("signatures carry domain triples");
    let lowering = ontology
        .term_id_by_iri("https://blackcatinformatics.ca/gmeow/lowersTo")
        .expect("the legacy property is retained");
    let expressions = default_graph_pattern(&ontology, Some(lowering), Some(domain), None)
        .filter(|quad| matches!(ontology.resolve(quad.o), TermRef::Blank { .. }))
        .count();
    assert_eq!(expressions, 2, "both authored restriction domains are kept");
}
